use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_atto-deploy")).args(args).env_remove("ATTO_DEPLOY_SOCKET").output().unwrap()
}

#[test]
fn bad_requests_fail_closed() {
    let sha = "0".repeat(64);
    for args in [
        &[][..],
        &["plan"],
        &["apply"],
        &["--help", "apply"],
        &["apply", "--help"],
        &["promote", "--cohort", "c", "--help"],
        &["inspect"],
        &["promote", "--socket", "/nonexistent/s"],
        &["promote", "--socket", "/nonexistent/s", "--cohort", "c"],
        &["promote", "--socket", "/nonexistent/s", "--cohort", "c", "--percent", "5"],
        &["promote", "--socket", "/nonexistent/s", "--cohort", "c", "--cohort", "d"],
        &["traffic", "--socket", "/nonexistent/s", "--cohort", "c", "--percent", "101"],
        &["stage", "--socket", "/nonexistent/s", "--cohort", "c", "--image", "/bin/sh"],
        &["canary", "--cohort", "c", "--steps", "10,100", "--samples", "5"],
        &["build"],
        &["build", "--source", "/nonexistent.atto", "--socket", "/s"],
        &["stage", "--socket", "/s", "--cohort", "c", "--source", "/x.atto", "--sha256", &sha],
        &["stage", "--socket", "/s", "--cohort", "c", "--image", "/bin/sh", "--sha256", &sha, "--out", "/tmp"],
        &["canary", "--cohort", "c", "--steps", "10,50", "--samples", "5", "--step-timeout", "9"],
        &["canary", "--cohort", "c", "--steps", "50,10,100", "--samples", "5", "--step-timeout", "9"],
        &["canary", "--cohort", "c", "--steps", "10,100", "--samples", "0", "--step-timeout", "9"],
        &["canary", "--cohort", "c", "--steps", "10,100", "--samples", "5", "--step-timeout", "9", "--socket", "/a", "--socket", "/b"],
        &["stage", "--socket", "/nonexistent/s", "--cohort", "c", "--image", "/bin/sh", "--sha256", "12"],
        &["stage", "--socket", "/nonexistent/s", "--cohort", "c", "--image", "/nonexistent/i", "--sha256", &sha],
    ] {
        let out = run(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("no action taken"), "{args:?}");
    }
}

#[test]
fn help_and_version_are_explicit() {
    let help = run(&["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("Exit status"));
    for verb in ["build", "inspect", "stage", "traffic", "canary", "rollback", "promote", "abort", "receipt"] {
        let out = run(&[verb, "--help"]);
        assert!(out.status.success(), "{verb}");
        assert_eq!(out.stdout, help.stdout, "{verb}");
    }
    let version = run(&["--version"]);
    assert!(version.status.success());
    assert_eq!(String::from_utf8_lossy(&version.stdout).trim(), concat!("atto-deploy ", env!("CARGO_PKG_VERSION")));
}

/// Stand-ins for the compiler and clang; the real ones run in atto-source.llvm's
/// `scripts/test-atto-deploy-control-v1.sh`.
#[cfg(unix)]
#[test]
fn build_names_files_by_digest_and_leaves_nothing_after_a_failure() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = std::env::temp_dir().join(format!("atto-deploy-build-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let script = |name: &str, body: &str| {
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    };
    let compiler = script(
        "llvmc",
        r#"for a; do case "$a" in --actor-state-manifest=*) echo layout >"${a#*=}";; --upgrade-from=*bad) echo "field total" >&2; exit 1;; esac; done; echo IR"#,
    );
    let clang = script("clang", r#"while [ "$1" != -o ]; do in="$1"; shift; done; cat "$in" >"$2""#);
    let (source, out) = (dir.join("pricing.atto"), dir.join("out"));
    fs::write(&source, "").unwrap();
    fs::create_dir(&out).unwrap();
    let build = |extra: &[&str], clang: &std::path::Path| {
        Command::new(env!("CARGO_BIN_EXE_atto-deploy"))
            .args(["build", "--source", source.to_str().unwrap(), "--out", out.to_str().unwrap()])
            .args(extra)
            .env("ATTOLANG_LLVMC", &compiler)
            .env("CLANG", clang)
            .output()
            .unwrap()
    };
    let files = || {
        let mut names: Vec<_> = fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };

    let (good, bad) = (dir.join("good"), dir.join("bad"));
    fs::write(&good, "").unwrap();
    fs::write(&bad, "").unwrap();
    let refused = build(&["--upgrade-from", bad.to_str().unwrap()], &clang);
    assert_eq!(refused.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("field total"));
    assert_eq!(build(&[], &dir.join("missing")).status.code(), Some(2));
    assert!(files().is_empty(), "{:?}", files());

    let done = build(&["--upgrade-from", good.to_str().unwrap()], &clang);
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    // sha256 of "IR\n"
    let sha = "dc63f7ae082017b9dec2b9c1315f85c1d2bf1bbb1dfd550cf7d2eea48188e0ad";
    assert!(String::from_utf8_lossy(&done.stdout).contains(&format!("sha256\t{sha}\n")));
    assert_eq!(files(), [format!("pricing-{}.manifest", &sha[..12]), format!("pricing-{}.so", &sha[..12])]);
    fs::remove_dir_all(dir).unwrap();
}
