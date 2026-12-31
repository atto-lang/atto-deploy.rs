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
    for verb in ["inspect", "stage", "traffic", "canary", "rollback", "promote", "abort", "receipt"] {
        let out = run(&[verb, "--help"]);
        assert!(out.status.success(), "{verb}");
        assert_eq!(out.stdout, help.stdout, "{verb}");
    }
    let version = run(&["--version"]);
    assert!(version.status.success());
    assert_eq!(String::from_utf8_lossy(&version.stdout).trim(), concat!("atto-deploy ", env!("CARGO_PKG_VERSION")));
}
