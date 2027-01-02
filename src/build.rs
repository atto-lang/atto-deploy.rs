//! Compile one `.atto` actor into an image that a running process can load.
//!
//! An Atto compiler does the code; clang links it, except for Java and .NET.
//! The digest is computed from the bytes that were just linked, so it is what a
//! build record would say, not a claim about somebody else's file.

use crate::changes::Code;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Which compiler `Toolchain::compiler` is. A program loads only images of the
/// kind of actors it was compiled with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `oreslang-llvmc`: one contained actor.
    Contained,
    /// `atto-llvm`: a program with general actors.
    Llvm,
    /// The Cranelift compiler, for the same programs as `Llvm`. Their images
    /// run in programs of either compiler.
    Cranelift,
    /// The direct compiler of atto-source.java. Each actor has an image of its own,
    /// which runs on any machine with the same version of Java programs.
    Java,
    /// The compiler of atto-source.net. Its images run on any machine whose process has
    /// the same version of the Atto runtime.
    Net,
}

impl Kind {
    fn extension(self) -> &'static str {
        match self {
            Kind::Java => "image",
            Kind::Net => "dll",
            Kind::Contained | Kind::Llvm | Kind::Cranelift => "so",
        }
    }
}

pub struct Toolchain {
    pub kind: Kind,
    pub compiler: OsString,
    /// Links the image, unless the compiler is Java or .NET. Must be able to read the compiler's LLVM IR, if it writes that.
    pub clang: OsString,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    pub image: PathBuf,
    pub sha256: String,
    /// The actor's state layout, for checking the next version against it. For
    /// general actors the image itself has it.
    pub manifest: Option<PathBuf>,
}

/// Build `source` into `out`, which must exist. Files are named after the source
/// and the digest, so versions do not overwrite each other. With `upgrade_from`,
/// the manifest of the version in use, the compiler refuses a state layout that
/// cannot take over its actors. `actor` is for Java only: the actor type that the
/// image is for. Other images have all actors of the source.
pub fn build(source: &Path, out: &Path, actor: Option<&str>, upgrade_from: Option<&Path>, tools: &Toolchain) -> Result<Built, String> {
    if tools.kind == Kind::Java && actor.is_none() {
        return Err("an image of a Java program has one actor type: name it with --cohort".into());
    }
    if upgrade_from.is_some() && tools.kind != Kind::Contained {
        return Err("--upgrade-from is not for general actors: the process compares their state when the version is staged".into());
    }
    let stem = source.file_stem().and_then(|s| s.to_str()).ok_or("the source file has no usable name")?;
    let out = fs::canonicalize(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let source = fs::canonicalize(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let old = upgrade_from.map(|p| fs::canonicalize(p).map_err(|e| format!("{}: {e}", p.display()))).transpose()?;
    // Fixed names inside a new directory: linkers write the output's name into
    // the image, and the same source must give the same digest.
    let work = out.join(format!(".{stem}-{}", std::process::id()));
    fs::create_dir(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let result = build_in(&work, &source, actor, old.as_deref(), tools).and_then(|sha256| {
        let named = |extension: &str| out.join(format!("{stem}-{}.{extension}", &sha256[..12]));
        let built = Built { image: named(tools.kind.extension()), manifest: (tools.kind == Kind::Contained).then(|| named("manifest")), sha256: sha256.clone() };
        let keep = |from: &str, to: &Path| fs::rename(work.join(from), to).map_err(|e| format!("{}: {e}", to.display()));
        if let Some(manifest) = &built.manifest {
            keep(MANIFEST, manifest)?;
        }
        keep(IMAGE, &built.image)?;
        Ok(built)
    });
    let _ = fs::remove_dir_all(&work);
    result
}

const IR: &str = "actor.ll";
const MANIFEST: &str = "actor.manifest";
const OBJECT: &str = "actor.o";
const IMAGE: &str = "actor.so";

/// What a program with general actors tells the process that loads it.
const GENERAL_ACTORS: [&str; 3] =
    ["oreslang_source_mail_actor_count_v1", "oreslang_source_mail_actor_table_v1", "atto_source_mail_contract_table_v1"];

fn build_in(work: &Path, source: &Path, actor: Option<&str>, upgrade_from: Option<&Path>, tools: &Toolchain) -> Result<String, String> {
    match tools.kind {
        Kind::Contained => contained(work, source, upgrade_from, tools)?,
        Kind::Llvm | Kind::Cranelift => general(work, source, tools)?,
        Kind::Java | Kind::Net => {
            let mut compile = Command::new(&tools.compiler);
            compile.arg("build-actor-image-v1").arg(source);
            if tools.kind == Kind::Java {
                compile.arg(actor.unwrap_or_default());
            }
            compile.arg(work.join(IMAGE));
            // It prints the digest, which is computed here too.
            run(compile.stdout(Stdio::null()), "the compiler")?;
        }
    }
    let bytes = fs::read(work.join(IMAGE)).map_err(|e| format!("the build wrote no image: {e}"))?;
    if matches!(tools.kind, Kind::Llvm | Kind::Cranelift) {
        let has = |name: &&str| bytes.windows(name.len()).any(|part| part == name.as_bytes());
        if !GENERAL_ACTORS.iter().all(has) {
            return Err(format!("{} has no general actors to load", source.display()));
        }
    }
    Ok(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

fn contained(work: &Path, source: &Path, upgrade_from: Option<&Path>, tools: &Toolchain) -> Result<(), String> {
    let mut compile = Command::new(&tools.compiler);
    compile.arg("--target=host").arg(joined("--actor-state-manifest=", &work.join(MANIFEST)));
    if let Some(old) = upgrade_from {
        compile.arg(joined("--upgrade-from=", old));
    }
    let ir = fs::File::create(work.join(IR)).map_err(|e| format!("{}: {e}", work.display()))?;
    run(compile.arg(source).stdout(ir), "the compiler")?;

    let mut link = Command::new(&tools.clang);
    link.current_dir(work).args(["-O2", "-fPIC", "-shared", "-Wno-override-module"]);
    // The runtime's functions are in the process that loads the image.
    #[cfg(target_vendor = "apple")]
    link.args(["-undefined", "dynamic_lookup"]);
    #[cfg(not(target_vendor = "apple"))]
    link.args(["-Wl,-Bsymbolic", "-Wl,--unresolved-symbols=ignore-all"]);
    run(link.args(["-x", "ir", IR, "-o", IMAGE]), "clang")
}

/// The digest of each actor type's code in a program with general actors.
pub fn code(source: &Path, kind: Kind, compiler: &OsString) -> Result<Code, String> {
    Code::of_source(&describe(source, kind, compiler)?)
}

/// What the compiler says about the actor types of a program: `changes` and `plan` read it.
pub fn describe(source: &Path, kind: Kind, compiler: &OsString) -> Result<String, String> {
    let verb = match kind {
        Kind::Contained => return Err("only programs with general actors have code digests".into()),
        Kind::Llvm => "--print-actor-code-v1",
        Kind::Cranelift | Kind::Java | Kind::Net => "print-actor-code-v1",
    };
    let output = Command::new(compiler).arg(verb).arg(source).output().map_err(|e| format!("cannot run {}: {e}", compiler.to_string_lossy()))?;
    if !output.status.success() {
        return Err(format!("the compiler failed for {}:\n{}", source.display(), String::from_utf8_lossy(&output.stderr).trim()));
    }
    String::from_utf8(output.stdout).map_err(|_| "the compiler printed something that is not text".into())
}

/// The same steps as atto-source.llvm's `scripts/build-actor-image.sh`.
fn general(work: &Path, source: &Path, tools: &Toolchain) -> Result<(), String> {
    let mut compile = Command::new(&tools.compiler);
    if tools.kind == Kind::Cranelift {
        let object = fs::File::create(work.join(OBJECT)).map_err(|e| format!("{}: {e}", work.display()))?;
        run(compile.arg("emit-hosted-nominal-object-v1").arg(source).stdout(object), "the compiler")?;
    } else {
        run(compile.arg("--emit-nominal-llvm-v1").arg(source).arg("-o").arg(work.join(IR)), "the compiler")?;
        let mut assemble = Command::new(&tools.clang);
        assemble.current_dir(work).args(["-O2", "-fPIC", "-Wno-override-module", "-c", "-x", "ir", IR, "-o", OBJECT]);
        run(&mut assemble, "clang")?;
    }
    let mut link = Command::new(&tools.clang);
    link.current_dir(work);
    #[cfg(target_vendor = "apple")]
    link.args(["-bundle", "-undefined", "dynamic_lookup"]);
    // Without -Bsymbolic the image's own calls would reach the program's code.
    #[cfg(not(target_vendor = "apple"))]
    link.args(["-shared", "-Wl,-Bsymbolic", "-Wl,-z,now"]);
    run(link.args([OBJECT, "-o", IMAGE]), "clang")
}

fn joined(option: &str, path: &Path) -> OsString {
    let mut argument = OsString::from(option);
    argument.push(path);
    argument
}

/// The tool's own messages go to stderr.
fn run(command: &mut Command, name: &str) -> Result<(), String> {
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{name} failed ({status})")),
        Err(e) => Err(format!("cannot run {name} ({}): {e}", command.get_program().to_string_lossy())),
    }
}
