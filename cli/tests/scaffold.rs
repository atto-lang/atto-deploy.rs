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
        &["plan", "--from", "/nonexistent.atto"],
        &["plan", "--from", "/nonexistent.atto", "--source", "/nonexistent.atto"],
        &["plan", "--from", "/x.atto", "--source", "/x.atto", "--socket", "/s"],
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
        &["build", "--source", "/x.atto", "--compiler", "gcc"],
        &["stage", "--socket", "/s", "--cohort", "c", "--image", "/bin/sh", "--sha256", &sha, "--compiler", "atto-llvm"],
        &["canary", "--cohort", "c", "--steps", "10,50", "--samples", "5", "--step-timeout", "9"],
        &["canary", "--cohort", "c", "--steps", "50,10,100", "--samples", "5", "--step-timeout", "9"],
        &["canary", "--cohort", "c", "--steps", "10,100", "--samples", "0", "--step-timeout", "9"],
        &["canary", "--cohort", "c", "--steps", "10,100", "--samples", "5", "--step-timeout", "9", "--socket", "/a", "--socket", "/b"],
        &["stage", "--socket", "/nonexistent/s", "--cohort", "c", "--image", "/bin/sh", "--sha256", "12"],
        &["compare", "--cohort", "c", "--samples", "5"],
        &["compare", "--cohort", "c", "--samples", "0", "--socket", "/nonexistent/s"],
        &["compare", "--cohort", "c", "--samples", "5", "--every", "0", "--socket", "/nonexistent/s"],
        &["compare", "--cohort", "c", "--samples", "5", "--drain-policy", "cancel", "--socket", "/nonexistent/s"],
        &["changed", "--source", "/nonexistent.atto"],
        &["release", "--socket", "/nonexistent/s", "--source", "/nonexistent.atto"],
        &["release", "--socket", "/nonexistent/s", "--from", "/nonexistent.atto", "--source", "/nonexistent.atto"],
        &["release", "--from", "/x.atto", "--source", "/x.atto"],
        &["changed", "--from", "/nonexistent.atto", "--source", "/nonexistent.atto", "--socket", "/s"],
        &["keygen", "--out", "/nonexistent/k", "--name", "ann"],
        &["keygen", "--out", "/nonexistent/k", "--name", "two words"],
        &["sign", "--key", "/nonexistent/k", "--cohort", "c", "--sha256", &sha],
        &["stage", "--socket", "/nonexistent/s", "--cohort", "c", "--image", "/bin/sh", "--sha256", &sha, "--signature", "AB"],
        &["stage", "--socket", "/nonexistent/s", "--cohort", "c", "--image", "/bin/sh", "--sha256", &sha, "--sign-with", "/bin/sh"],
        &["canary", "--cohort", "c", "--steps", "100", "--samples", "5", "--step-timeout", "9", "--sign-with", "/k"],
        &["inspect", "--service", "Pricing"],
        &["inspect", "--service", "../x"],
        &["inspect", "--service", "no-such-service-in-tests"],
        &["inspect", "--service", "a", "--socket", "/s"],
        &["inspect", "--service", "a", "--host", "b/c"],
        &["inspect", "--service", "a", "--host", "b", "--host", "b"],
        &["inspect", "--socket", "/s", "--host", "b"],
        &["inspect", "--socket", "/s", "--expect", "1"],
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
    for verb in ["build", "changed", "plan", "release", "inspect", "stage", "traffic", "canary", "rollback", "promote", "abort", "receipt", "keygen", "sign"] {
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

/// Stand-ins again; atto-source.llvm's `tests/atto_deploy_general_actors_v1.mjs`
/// deploys what the real compilers build.
#[cfg(unix)]
#[test]
fn both_compilers_build_general_actors() {
    use std::{fs, os::unix::fs::PermissionsExt, path::Path};
    let dir = std::env::temp_dir().join(format!("atto-deploy-general-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let script = |name: &str, body: &str| {
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\nset -e\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    };
    let llvm = script("llvm", r#"[ "$1 $3" = "--emit-nominal-llvm-v1 -o" ]; cat "$2" >"$4""#);
    let cranelift = script("cranelift", r#"[ "$1" = emit-hosted-nominal-object-v1 ]; cat "$2""#);
    // Takes the last file it is given, whether it compiles or links.
    let clang = script("clang", r#"while [ "$1" != -o ]; do in="$1"; shift; done; cat "$in" >"$2""#);
    let (crew, none, out) = (dir.join("crew.atto"), dir.join("none.atto"), dir.join("out"));
    let tables = "oreslang_source_mail_actor_count_v1 oreslang_source_mail_actor_table_v1 atto_source_mail_contract_table_v1";
    fs::write(&crew, tables).unwrap();
    fs::write(&none, "no actors").unwrap();
    fs::create_dir(&out).unwrap();
    let build = |source: &Path, extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_atto-deploy"))
            .args(["build", "--source", source.to_str().unwrap(), "--out", out.to_str().unwrap()])
            .args(extra)
            .env("ATTO_LLVM", &llvm)
            .env("ATTO_CRANELIFT", &cranelift)
            .env("CLANG", &clang)
            .output()
            .unwrap()
    };
    for name in ["atto-llvm", "atto-cranelift"] {
        let refused = build(&none, &["--compiler", name]);
        assert_eq!(refused.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&refused.stderr).contains("has no general actors"));
        let refused = build(&crew, &["--compiler", name, "--upgrade-from", none.to_str().unwrap()]);
        assert_eq!(refused.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&refused.stderr).contains("not for general actors"));
        assert_eq!(fs::read_dir(&out).unwrap().count(), 0);

        let done = build(&crew, &["--compiler", name]);
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        let reply = String::from_utf8(done.stdout).unwrap();
        assert!(reply.contains("sha256\t") && !reply.contains("manifest"), "{reply}");
        let image = reply.lines().find_map(|line| line.strip_prefix("image\t")).unwrap();
        assert_eq!(fs::read_to_string(image).unwrap(), tables);
        assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
        fs::remove_file(image).unwrap();
    }
    fs::remove_dir_all(dir).unwrap();
}

/// A stand-in for the compiler, which prints the file.
#[cfg(unix)]
#[test]
fn plan_orders_what_changed() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = std::env::temp_dir().join(format!("atto-plan-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let compiler = dir.join("llvm");
    fs::write(&compiler, "#!/bin/sh\nset -e\n[ \"$1\" = --print-actor-code-v1 ]\ncat \"$2\"\n").unwrap();
    fs::set_permissions(&compiler, fs::Permissions::from_mode(0o700)).unwrap();
    // `main` and the types, each with one character for its code, and then who takes and sends what.
    let program = |name: &str, code: &[(&str, char)], rest: &[&str]| {
        let mut text = String::new();
        for (who, byte) in code {
            let digest = byte.to_string().repeat(64);
            text += &if *who == "main" { format!("main\t{digest}\n") } else { format!("actor\t{who}\t{digest}\n") };
        }
        text.extend(rest.iter().map(|line| line.replace(' ', "\t") + "\n"));
        let path = dir.join(name);
        fs::write(&path, text).unwrap();
        path.to_str().unwrap().to_string()
    };
    let plan = |old: &str, new: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_atto-deploy")).args(["plan", "--from", old, "--source", new]).env("ATTO_LLVM", &compiler).output().unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
    };
    let old = program(
        "old",
        &[("main", '0'), ("Cart", 'a'), ("Payment", 'b'), ("Log", 'c')],
        &["takes Cart int", "takes Payment M{Pay{}}", "takes Log int", "sends - Cart int", "sends Cart Payment M{Pay{}}"],
    );
    let old = {
        // An enum has a space in its name, which is no tab.
        let text = fs::read_to_string(&old).unwrap().replace("M{", "enum M{");
        fs::write(&old, text).unwrap();
        old
    };
    let text = fs::read_to_string(&old).unwrap();
    let version = |name: &str, changes: &[(&str, &str)]| {
        let text = changes.iter().fold(text.clone(), |text, (from, to)| {
            assert!(text.contains(from), "{from}");
            text.replace(from, to)
        });
        let path = dir.join(name);
        fs::write(&path, text).unwrap();
        path.to_str().unwrap().to_string()
    };
    let digest = |byte: char| byte.to_string().repeat(64);
    let (a, b, d, e) = (digest('a'), digest('b'), digest('d'), digest('e'));
    let more = version("more", &[("M{Pay{}}", "M{Pay{},Refund{}}"), (&a, &d), (&b, &e)]);
    let because = "because\tPayment before Cart: the old Payment cannot read M.Refund, which the new Cart sends\n";
    assert_eq!(plan(&old, &more), (Some(0), format!("status\tOK\nstep\tPayment\nstep\tCart\n{because}"), String::new()));
    // The way back is the other way round.
    assert!(plan(&more, &old).1.starts_with("status\tOK\nstep\tCart\nstep\tPayment\nbecause\tCart before Payment: "));
    assert_eq!(plan(&old, &old), (Some(0), "status\tOK\n".into(), String::new()));

    // `main` keeps sending what the new version no longer takes.
    let other = version("other", &[("takes\tCart\tint", "takes\tCart\tString"), ("sends\t-\tCart\tint", "sends\t-\tCart\tString"), (&a, &d), (&digest('0'), &digest('1'))]);
    let (code, text, error) = plan(&old, &other);
    let why = "the new Cart cannot read int, sent by code outside the actors, which keeps its old code";
    assert_eq!((code, text), (Some(1), format!("status\tNO_ORDER\nreason\t{why}\n")));
    assert!(error.contains(why), "{error}");

    // Without the messages there is no order, rather than any order.
    let silent = program("silent", &[("main", '0'), ("Cart", 'a')], &[]);
    let (code, text, error) = plan(&silent, &silent);
    assert_eq!((code, text.as_str()), (Some(2), ""));
    assert!(error.contains("does not say what Cart receives"), "{error}");
    fs::remove_dir_all(dir).unwrap();
}

/// Stand-ins for the compiler, which prints the file, and for processes.
#[cfg(unix)]
#[test]
fn a_source_is_compared_with_what_processes_run() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};
    use std::{fs, path::Path};
    let dir = std::path::PathBuf::from(format!("/tmp/atto-changed-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let script = |name: &str, verb: &str| {
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\nset -e\n[ \"$#\" = 2 ]; [ \"$1\" = {verb} ]\ncat \"$2\"\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    };
    let (llvm, cranelift) = (script("llvm", "--print-actor-code-v1"), script("cranelift", "print-actor-code-v1"));
    let hex = |byte: char| byte.to_string().repeat(64);
    let source = |name: &str, cart: char, main: char| {
        let path = dir.join(name);
        fs::write(&path, format!("main\t{}\nactor\tCart\t{}\nactor\tLog\t{}\n", hex(main), hex(cart), hex('b'))).unwrap();
        path
    };
    let process = |name: &str, reply: String| {
        let path = dir.join(name);
        let listener = UnixListener::bind(&path).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap()).read_line(&mut line).unwrap();
                assert_eq!(line, "atto-deploy-control/1\tinspect\n");
                write!(stream, "atto-deploy-control/1\t0\tOK\npid\t7\n{reply}end\n").unwrap();
            }
        });
        path
    };
    let cohort = |name: &str, code: char| format!("cohort\t{name}\nactor_type\t{name}\nstable\thost\ncandidate\tnone\nstable_code\t{}\n", hex(code));
    let (v1, v2) = (source("v1.atto", 'a', '0'), source("v2.atto", 'c', '0'));
    let both = process("both", format!("runtime_code\t{}\nmain_code\t{}\n{}{}", hex('5'), hex('0'), cohort("Cart", 'a'), cohort("Log", 'b')));
    let newer = process("newer", format!("main_code\t{}\n{}{}", hex('0'), cohort("Cart", 'c'), cohort("Log", 'b')));
    let foreign = process("foreign", format!("main_code\t{}\n{}{}", hex('1'), cohort("Cart", 'd'), cohort("Log", 'e')));
    let older = process("older", "cohort\tCart\nactor_type\tCart\nstable\thost\ncohort\tLog\nactor_type\tLog\nstable\thost\n".into());
    let changed = |source: &Path, more: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_atto-deploy"))
            .args(["changed", "--source", source.to_str().unwrap()])
            .args(more)
            .env("ATTO_LLVM", &llvm)
            .env("ATTO_CRANELIFT", &cranelift)
            .env_remove("ATTO_DEPLOY_SOCKET")
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
    };
    let reply = |cart: &str, log: &str, main: &str| format!("status\tOK\n{cart}\tCart\n{log}\tLog\nmain\t{main}\n");
    let [both, newer, older, old] = [&both, &newer, &older, &v1].map(|path| path.to_str().unwrap());

    assert_eq!(changed(&v1, &["--socket", both]), (Some(0), reply("unchanged", "unchanged", "unchanged"), String::new()));
    assert_eq!(changed(&v2, &["--socket", both]), (Some(0), reply("changed", "unchanged", "unchanged"), String::new()));
    assert_eq!(changed(&v2, &["--from", old, "--compiler", "atto-cranelift"]), (Some(0), reply("changed", "unchanged", "unchanged"), String::new()));
    assert_eq!(changed(&v2, &["--socket", both, "--socket", newer]).1, reply("changed", "unchanged", "unchanged"));
    assert_eq!(changed(&v2, &["--socket", newer]).1, reply("unchanged", "unchanged", "unchanged"));
    let (code, text, warning) = changed(&source("v3.atto", 'a', '1'), &["--socket", both]);
    assert_eq!((code, text), (Some(0), reply("unchanged", "unchanged", "changed")));
    assert!(warning.contains("ordinary release"), "{warning}");
    assert!(!warning.contains("all code differs"), "{warning}");
    // Two sources go through one compiler, so only a process can be from another one.
    let (code, text, warning) = changed(&v1, &["--socket", foreign.to_str().unwrap()]);
    assert_eq!((code, text), (Some(0), reply("changed", "changed", "changed")));
    assert!(warning.contains("another version of the compiler"), "{warning}");
    // An older runtime does not tell, so nothing is called unchanged.
    let (code, text, warning) = changed(&v1, &["--socket", older]);
    assert_eq!((code, text), (Some(0), reply("changed", "changed", "changed")));
    assert!(warning.contains("does not tell what code it runs for Cart, Log"), "{warning}");
    assert!(!warning.contains("all code differs"), "{warning}");
    // A new runtime needs an ordinary release. A process that does not tell counts as outdated.
    let (same, other) = (hex('5'), hex('6'));
    let all = reply("unchanged", "unchanged", "unchanged");
    assert_eq!(changed(&v1, &["--socket", both, "--runtime", &same]), (Some(0), format!("{all}runtime\tunchanged\n"), String::new()));
    assert_eq!(changed(&v1, &["--socket", both, "--runtime", &other]).1, format!("{all}runtime\tchanged\n"));
    let (_, text, warning) = changed(&v2, &["--socket", both, "--socket", newer, "--runtime", &same]);
    assert!(text.ends_with("runtime\tchanged\n") && warning.contains("newer does not tell which runtime"), "{text}{warning}");
    for refused in [&[][..], &["--from", old, "--runtime", &same], &["--socket", both, "--runtime", "55"], &["--from", old, "--service", "shop"], &["--socket", "/nonexistent/s"], &["--socket", both, "--cohort", "Cart"]] {
        let (code, text, _) = changed(&v1, refused);
        assert_eq!((code, text.as_str()), (Some(2), ""), "{refused:?}");
    }
    fs::remove_dir_all(dir).unwrap();
}

/// Stand-ins for two processes. Both pass the only step, and then one fails just
/// before it is released. Real timing cannot be made to do that on purpose; what
/// real processes do is tested in atto-source.llvm.
#[cfg(unix)]
#[test]
fn a_canary_that_ends_differently_in_two_processes_is_reported() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;
    let dir = std::path::PathBuf::from(format!("/tmp/atto-mixed-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let fake = |name: &str, end: &'static str| {
        let path = dir.join(name);
        let listener = UnixListener::bind(&path).unwrap();
        let (heard, requests) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut phase, mut sequence) = ("", 0);
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let verb = line.split('\t').nth(1).unwrap().trim().to_string();
                let body = match verb.as_str() {
                    "inspect" => {
                        let canary = match phase {
                            "" => String::new(),
                            p => format!("canary\t{p}\ncanary_step\t1/1\ncanary_samples\t5\ncanary_failures\t0\ncanary_waiting\t{}\n", u8::from(p == "running")),
                        };
                        format!("held_canary\t1\ncohort\tc\nepoch\t3\ncandidate_bps\t0\nstable\thost\ncandidate\tb\n{canary}")
                    }
                    "issue" => {
                        sequence += 1;
                        format!("operation\t7:{sequence}\n")
                    }
                    "canary-start" => {
                        phase = "running";
                        "ran\t1\n".into()
                    }
                    "canary-continue" => {
                        phase = end;
                        "ran\t1\n".into()
                    }
                    other => panic!("unexpected request {other}"),
                };
                if verb != "inspect" && verb != "issue" {
                    heard.send(line).unwrap();
                }
                write!(stream, "atto-deploy-control/1\t0\tOK\n{body}end\n").unwrap();
            }
        });
        (path, requests)
    };
    let (good, bad) = (fake("a", "promoted"), fake("b", "rolled-back"));
    let (a, b) = (good.0.to_str().unwrap(), bad.0.to_str().unwrap());
    let out = run(&["canary", "--cohort", "c", "--steps", "100", "--samples", "5", "--step-timeout", "9", "--socket", a, "--socket", b]);
    std::fs::remove_dir_all(&dir).unwrap();
    let (said, told) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert_eq!(out.status.code(), Some(4), "{said}{told}");
    assert!(said.contains(&format!("process\t{a}\noutcome\tpromoted\n")) && said.contains(&format!("process\t{b}\noutcome\trolled-back\n")), "{said}");
    assert!(told.contains("1 of 2 processes") && told.contains("different versions"), "{told}");
    for requests in [good.1, bad.1] {
        let heard: Vec<String> = requests.try_iter().collect();
        assert_eq!(heard, ["atto-deploy-control/1\tcanary-start\tc\t7\t1\t3\t10000\t5,9000,0,held\n", "atto-deploy-control/1\tcanary-continue\tc\t7\t2\t3\n"]);
    }
}

/// A stand-in for ssh that links the "forwarded" socket and runs the remote
/// command here. The real one runs in atto-source.llvm's gate, where both ends
/// share a file system, so only this test sees which path the process is given.
#[cfg(unix)]
#[test]
fn a_process_on_another_machine_loads_the_uploaded_copy() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};
    use std::{fs, path::Path};
    let dir = std::path::PathBuf::from(format!("/tmp/atto-far-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let (socket, image, ssh) = (dir.join("ctl"), dir.join("v2.so"), dir.join("ssh"));
    // Longer than a pipe holds, with bytes that a shell would mangle.
    let bytes: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    fs::write(&image, &bytes).unwrap();
    let script = r#"#!/bin/sh
while [ "$1" != -L ]; do shift; done
ln -s "${2#*:}" "${2%%:*}"
[ "$3 $4" = "-- web1" ] || exit 9
echo "Welcome to web1"
exec sh -c "$5"
"#;
    fs::write(&ssh, script).unwrap();
    fs::set_permissions(&ssh, fs::Permissions::from_mode(0o700)).unwrap();

    let listener = UnixListener::bind(&socket).unwrap();
    let process = std::thread::spawn(move || {
        let mut loaded = None;
        while loaded.is_none() {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap()).read_line(&mut line).unwrap();
            let fields: Vec<&str> = line.trim_end().split('\t').collect();
            let reply = match fields[1] {
                "inspect" => "cohort\tc\nepoch\t4\n",
                "issue" => "operation\t9:1\n",
                "stage" => {
                    let mode = fs::metadata(fields[7]).unwrap().permissions().mode() & 0o777;
                    loaded = Some((fields[7].to_string(), mode, fs::read(fields[7]).unwrap()));
                    "ran\t1\n"
                }
                other => panic!("{other}"),
            };
            write!(stream, "atto-deploy-control/1\t0\tOK\n{reply}end\n").unwrap();
        }
        loaded.unwrap()
    });
    let out = Command::new(env!("CARGO_BIN_EXE_atto-deploy"))
        .args(["stage", "--cohort", "c", "--sha256", &"0".repeat(64), "--image", image.to_str().unwrap()])
        .args(["--socket", &format!("web1:{}", socket.display())])
        .env("ATTO_DEPLOY_SSH", &ssh)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let (path, mode, copy) = process.join().unwrap();
    assert_ne!(Path::new(&path), image);
    assert!(copy == bytes, "the copy differs");
    assert_eq!(mode, 0o600);
    assert!(!Path::new(&path).parent().unwrap().exists(), "{path} was left behind");
    fs::remove_dir_all(dir).unwrap();
}

/// Stand-ins for the processes of a service, here and behind a stand-in for ssh.
#[cfg(unix)]
#[test]
fn a_service_is_all_its_processes() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};
    use std::{fs, path::PathBuf};
    let dir = PathBuf::from(format!("/tmp/atto-service-test-{}", std::process::id()));
    let (here, ssh) = (dir.join("shop"), dir.join("ssh"));
    fs::create_dir_all(&here).unwrap();
    fs::create_dir(dir.join("other")).unwrap();
    // Forwards a socket, or only runs the command. Nobody can log in to "gone".
    let script = r#"#!/bin/sh
while [ "$1" != -L ] && [ "$1" != -- ]; do shift; done
if [ "$1" = -L ]; then ln -s "${2#*:}" "${2%%:*}"; shift 2; fi
[ "$2" != gone ] || exit 255
echo "Welcome to $2"
exec sh -c "$3"
"#;
    fs::write(&ssh, script).unwrap();
    fs::set_permissions(&ssh, fs::Permissions::from_mode(0o700)).unwrap();
    // A process that moves to the share it is told. `late` appears when it does.
    fn process(path: PathBuf, late: Option<PathBuf>) {
        let listener = UnixListener::bind(&path).unwrap();
        std::thread::spawn(move || {
            let (mut bps, mut late) = ("0".to_string(), late);
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let fields: Vec<&str> = line.trim_end().split('\t').collect();
                let body = match fields[1] {
                    "inspect" => format!("cohort\tc\nepoch\t4\ncandidate_bps\t{bps}\nstable\thost\ncandidate\tb\n"),
                    "issue" => "operation\t9:1\n".into(),
                    "traffic" => {
                        bps = fields[6].to_string();
                        if let Some(path) = late.take() {
                            process(path, None);
                        }
                        "ran\t1\n".into()
                    }
                    other => panic!("{other}"),
                };
                write!(stream, "atto-deploy-control/1\t0\tOK\n{body}end\n").unwrap();
            }
        });
    }
    process(here.join("11.sock"), None);
    process(here.join("12.sock"), Some(here.join("13.sock")));
    process(dir.join("other/14.sock"), None);
    fs::write(here.join("15.sock"), "not a socket").unwrap();
    let call = |code: i32, args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_atto-deploy"))
            .args(args)
            .args(["--service", "shop"])
            .env("ATTO_DEPLOY_DIR", &dir)
            .env("ATTO_DEPLOY_SOCKET", "/nonexistent/s")
            .env("ATTO_DEPLOY_SSH", &ssh)
            .output()
            .unwrap();
        let text = String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(code), "{args:?}\n{text}");
        text
    };
    let traffic = |percent| ["traffic", "--cohort", "c", "--percent", percent];
    let all = call(0, &["inspect"]);
    assert!(all.matches("process\t").count() == 2 && !all.contains("14.sock"), "{all}");

    let short = call(0, &["inspect", "--summary"]);
    assert!(short.starts_with("unknown\tc\tunknown\t2 of 2\ncandidate\tc\timage:b\t0.00%\t2 of 2\nfound 2"), "{short}");
    assert!(call(2, &["inspect", "--summary", "--summary"]).contains("given twice"));
    assert!(call(2, &[&traffic("10")[..], &["--summary"]].concat()).contains("does not take '--summary'"));

    // Too few processes: nothing is changed.
    assert!(call(2, &[&traffic("10")[..], &["--expect", "3"]].concat()).contains("2 processes of service 'shop' found, not 3"));
    assert!(!call(0, &["inspect", "--expect", "2"]).contains("candidate_bps\t1000"));

    // One starts while the others are changed. The command says so, and the next run reaches it.
    let late = call(4, &traffic("10"));
    assert!(late.contains("2 of 2 processes") && late.contains("13.sock\noutcome\tnot tried"), "{late}");
    let again = call(0, &traffic("10"));
    assert!(again.contains("3 of 3 processes") && again.matches("outcome\talready").count() == 2, "{again}");

    // On other machines. One that cannot be asked stops a change, but not a rollback.
    let far = call(0, &["inspect", "--host", "web1"]);
    assert!(far.contains(&format!("process\tweb1:{}/11.sock", here.display())), "{far}");
    let gone = ["--host", "gone", "--host", "web1"];
    assert!(call(2, &[&traffic("20")[..], &gone].concat()).contains("gone: the processes could not be listed"));
    let seen = call(2, &[&["inspect"][..], &gone].concat());
    let some = call(2, &[&["inspect", "--summary"][..], &gone].concat());
    assert!(some.contains("3 of 3") && some.contains("incomplete: gone"), "{some}");
    assert!(seen.matches("process\t").count() == 3 && seen.contains("incomplete: gone"), "{seen}");
    let back = call(4, &[&["rollback", "--cohort", "c"][..], &gone].concat());
    assert!(back.contains("3 of 3 processes") && back.contains("not rolled back: gone"), "{back}");
    assert_eq!(call(0, &["inspect"]).matches("candidate_bps\t0").count(), 3);
    fs::remove_dir_all(&dir).unwrap();
}

/// A stand-in for a process that runs tenants: the command counts tenants
/// and passes on why something was refused.
#[cfg(unix)]
#[test]
fn a_cohort_of_tenants_is_shown_as_tenants() {
    use std::{io::*, os::unix::net::UnixListener};
    let path = std::env::temp_dir().join(format!("atto-deploy-tenants-test-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || {
        let mut looks = 0;
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap()).read_line(&mut line).unwrap();
            let verb = line.split('\t').nth(1).unwrap().trim();
            let (status, body) = match verb {
                "inspect" => {
                    looks += 1;
                    let canary = match looks {
                        1 => "",
                        2 => "canary\trunning\ncanary_step\t1/2\n",
                        _ => "canary\trolled-back\ncanary_step\t1/2\ncanary_samples\t4\ncanary_failures\t1\n",
                    };
                    ("0\tOK", format!("held_canary\t1\ncohort\tc\nmember_kind\ttenant\nepoch\t3\ncandidate_bps\t0\nmembers\t7\non_candidate\t2\nstable\thost\ncandidate\tb\n{canary}"))
                }
                "issue" => ("0\tOK", "operation\t7:1\n".into()),
                "stage" => ("4\tBUSY", "reason\tanother version is staged\nran\t1\n".into()),
                _ => ("0\tOK", "ran\t1\n".into()),
            };
            write!(stream, "atto-deploy-control/1\t{status}\n{body}end\n").unwrap();
        }
    });
    let socket = path.to_str().unwrap();
    let canary = ["canary", "--cohort", "c", "--steps", "10,100", "--samples", "5", "--step-timeout", "9", "--socket", socket];
    let out = run(&canary);
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(said.contains("step 1/2, 2 of 7 tenants"), "{said}");
    let image = std::env::current_exe().unwrap();
    let out = run(&["stage", "--cohort", "c", "--image", image.to_str().unwrap(), "--sha256", &"0".repeat(64), "--socket", socket]);
    assert_eq!(out.status.code(), Some(1));
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(said.contains("refused: BUSY (another version is staged)"), "{said}");
    std::fs::remove_file(&path).unwrap();
}

/// Two processes: one takes only signed images, the other checks no signatures.
#[cfg(unix)]
#[test]
fn an_image_is_signed_for_the_processes_that_check_it() {
    use std::{io::*, os::unix::net::UnixListener};
    let dir = std::path::PathBuf::from(format!("/tmp/atto-sign-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let fake = |name: &str, keys: &'static str| {
        let path = dir.join(name);
        let listener = UnixListener::bind(&path).unwrap();
        let (heard, requests) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap()).read_line(&mut line).unwrap();
                let body = match line.split('\t').nth(1).unwrap().trim() {
                    "inspect" => format!("cohort\tCart\nepoch\t3\n{keys}candidate_bps\t0\nstable\thost\ncandidate\tnone\n"),
                    "issue" => "operation\t7:1\n".into(),
                    _ => {
                        heard.send(line).unwrap();
                        "ran\t1\n".into()
                    }
                };
                write!(stream, "atto-deploy-control/1\t0\tOK\n{body}end\n").unwrap();
            }
        });
        (path.to_str().unwrap().to_string(), requests)
    };
    let (strict, open) = (fake("a", "trusted_keys\t1\n"), fake("b", ""));
    let key = dir.join("key.pem");
    let key = key.to_str().unwrap();
    let text = |out: &[u8]| String::from_utf8_lossy(out).into_owned();
    let trusted = text(&run(&["keygen", "--out", key, "--name", "ann"]).stdout);
    let public = trusted.trim().rsplit(' ').nth(1).unwrap();
    let sha = "ab".repeat(32);
    let signed = text(&run(&["sign", "--key", key, "--cohort", "Cart", "--sha256", &sha]).stdout);
    let signature = signed.trim().rsplit('\t').next().unwrap();
    assert!(atto_deploy_core::sign::verify(public, &sha, "Cart", signature), "{trusted}{signed}");

    let stage = ["stage", "--cohort", "Cart", "--image", key, "--sha256", &sha, "--socket", &strict.0];
    let out = run(&stage);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("takes only signed images"), "{}", text(&out.stderr));
    assert_eq!(strict.1.try_iter().count(), 0, "it was sent without a signature");

    let end = format!("\tsignature:{signature}\n");
    for given in [["--signature", signature], ["--sign-with", key]] {
        let out = run(&[&stage[..], &given[..]].concat());
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        let heard: Vec<String> = strict.1.try_iter().collect();
        assert!(heard.len() == 1 && heard[0].ends_with(&end), "{heard:?}");
    }
    let out = run(&[&stage[..], &["--sign-with", key, "--socket", &open.0]].concat());
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains(&format!("warning: {} trusts no keys", open.0)), "{}", text(&out.stderr));
    let heard: Vec<String> = strict.1.try_iter().chain(open.1.try_iter()).collect();
    assert!(heard.len() == 2 && heard[0].ends_with(&end) && !heard[1].contains("signature:"), "{heard:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}
