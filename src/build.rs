//! Compile one `.atto` actor into an image that a running process can load.
//!
//! Uses the LLVM backend's compiler for the IR and clang for the machine code.
//! The digest is computed from the bytes that were just linked, so it is what a
//! build record would say, not a claim about somebody else's file.

use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Toolchain {
    /// `oreslang-llvmc`
    pub compiler: OsString,
    /// A clang that reads the compiler's LLVM IR.
    pub clang: OsString,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    pub image: PathBuf,
    pub sha256: String,
    /// The actor's state layout, for checking the next version against it.
    pub manifest: PathBuf,
}

/// Build `source` into `out`, which must exist. Files are named after the source
/// and the digest, so versions do not overwrite each other. With `upgrade_from`,
/// the manifest of the version in use, the compiler refuses a state layout that
/// cannot take over its actors.
pub fn build(source: &Path, out: &Path, upgrade_from: Option<&Path>, tools: &Toolchain) -> Result<Built, String> {
    let stem = source.file_stem().and_then(|s| s.to_str()).ok_or("the source file has no usable name")?;
    let out = fs::canonicalize(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let source = fs::canonicalize(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let old = upgrade_from.map(|p| fs::canonicalize(p).map_err(|e| format!("{}: {e}", p.display()))).transpose()?;
    // Fixed names inside a new directory: linkers write the output's name into
    // the image, and the same source must give the same digest.
    let work = out.join(format!(".{stem}-{}", std::process::id()));
    fs::create_dir(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let result = build_in(&work, &source, old.as_deref(), tools).and_then(|sha256| {
        let named = |extension: &str| out.join(format!("{stem}-{}.{extension}", &sha256[..12]));
        let built = Built { image: named("so"), manifest: named("manifest"), sha256: sha256.clone() };
        let keep = |from: &str, to: &Path| fs::rename(work.join(from), to).map_err(|e| format!("{}: {e}", to.display()));
        keep(MANIFEST, &built.manifest)?;
        keep(IMAGE, &built.image)?;
        Ok(built)
    });
    let _ = fs::remove_dir_all(&work);
    result
}

const IR: &str = "actor.ll";
const MANIFEST: &str = "actor.manifest";
const IMAGE: &str = "actor.so";

fn build_in(work: &Path, source: &Path, upgrade_from: Option<&Path>, tools: &Toolchain) -> Result<String, String> {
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
    run(link.args(["-x", "ir", IR, "-o", IMAGE]), "clang")?;

    let bytes = fs::read(work.join(IMAGE)).map_err(|e| format!("clang wrote no image: {e}"))?;
    Ok(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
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
