use std::process::Command;

#[test]
fn unsupported_operations_fail_closed() {
    for args in [vec![], vec!["plan"], vec!["apply"], vec!["unknown"], vec!["--help", "apply"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_atto-deploy")).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("no action taken"));
    }
}

#[test]
fn help_and_version_are_explicit() {
    let help = Command::new(env!("CARGO_BIN_EXE_atto-deploy")).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("unavailable"));
    let version = Command::new(env!("CARGO_BIN_EXE_atto-deploy")).arg("--version").output().unwrap();
    assert!(version.status.success());
    assert_eq!(String::from_utf8_lossy(&version.stdout).trim(), concat!("atto-deploy ", env!("CARGO_PKG_VERSION")));
}
