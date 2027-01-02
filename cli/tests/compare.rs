//! `compare` against stand-ins for processes: what it asks, and how it reads the
//! counts. What real processes count is tested in atto-source.llvm.
#![cfg(unix)]
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{channel, Receiver};

struct Fakes {
    dir: PathBuf,
    sockets: Vec<String>,
    heard: Vec<Receiver<String>>,
}

/// Each process has `start` as its cohort lines until a comparison runs, and then one
/// more of `counts` at each look.
fn fakes(test: &str, each: &[(&'static str, &'static [&'static str])]) -> Fakes {
    let dir = PathBuf::from(format!("/tmp/atto-compare-{test}-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut found = Fakes { dir, sockets: Vec::new(), heard: Vec::new() };
    for (at, (start, counts)) in each.iter().copied().enumerate() {
        let path = found.dir.join(format!("s{at}"));
        let listener = UnixListener::bind(&path).unwrap();
        let (say, heard) = channel();
        found.sockets.push(path.to_str().unwrap().into());
        found.heard.push(heard);
        std::thread::spawn(move || {
            let mut looks = None;
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let body = match line.split('\t').nth(1).unwrap().trim() {
                    "inspect" => {
                        let now = looks.map_or("", |n: usize| counts[n.min(counts.len() - 1)]);
                        looks = looks.map(|n| n + 1);
                        format!("{start}{now}")
                    }
                    "issue" => "operation\t7:1\n".into(),
                    "compare" => {
                        looks = Some(0);
                        say.send(line).unwrap();
                        "ran\t1\n".into()
                    }
                    other => panic!("unexpected request {other}"),
                };
                write!(stream, "atto-deploy-control/1\t0\tOK\n{body}end\n").unwrap();
            }
        });
    }
    found
}

impl Fakes {
    fn compare(&self, more: &[&str]) -> (Option<i32>, String, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_atto-deploy"));
        command.args(["compare", "--cohort", "c", "--samples", "5"]).args(more);
        for socket in &self.sockets {
            command.args(["--socket", socket]);
        }
        let out = command.output().unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
    }
    fn asked(&self) -> Vec<String> {
        self.heard.iter().flat_map(|each| each.try_iter().collect::<Vec<_>>()).collect()
    }
}
impl Drop for Fakes {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).unwrap();
    }
}

const STAGED: &str = "compare\t1\ncohort\tc\nepoch\t3\ncandidate_bps\t0\nstable\thost\ncandidate\tb\n";
const HALF: &str = "comparison\t2/5\ncomparison_same\t2\ncomparison_state\t0\ncomparison_messages\t0\ncomparison_failed\t0\ncomparison_repaired\t0\ncomparison_left_out\t1\n";
const SAME: &str = "comparison\t5/5\ncomparison_same\t5\ncomparison_state\t0\ncomparison_messages\t0\ncomparison_failed\t0\ncomparison_repaired\t0\ncomparison_left_out\t1\n";
const OTHER: &str = "comparison\t5/5\ncomparison_same\t2\ncomparison_state\t2\ncomparison_messages\t0\ncomparison_failed\t1\ncomparison_repaired\t0\ncomparison_left_out\t0\ncomparison_field\ttotal\n";

#[test]
fn the_same_behavior_is_a_success() {
    let one = fakes("same", &[(STAGED, &[HALF, SAME])]);
    let (code, said, told) = one.compare(&["--every", "10"]);
    assert_eq!(code, Some(0), "{said}{told}");
    assert_eq!(said, "status\tOK\ncompared\t5/5\nsame\t5\nstate\t0\nmessages\t0\nfailed\t0\nrepaired\t0\nleft_out\t1\n");
    assert!(told.contains("2 of 5 messages") && told.contains("still staged"), "{told}");
    assert_eq!(one.asked(), ["atto-deploy-control/1\tcompare\tc\t7\t1\t3\t5\t10\n"]);
}

#[test]
fn a_difference_in_one_process_is_found() {
    let two = fakes("different", &[(STAGED, &[SAME]), (STAGED, &[HALF, OTHER])]);
    let (code, said, told) = two.compare(&[]);
    assert_eq!(code, Some(1), "{said}{told}");
    let all = said.split("all\t2\n").nth(1).unwrap();
    assert_eq!(all, "status\tDIFFERENT\ncompared\t10/10\nsame\t7\nstate\t2\nmessages\t0\nfailed\t1\nrepaired\t0\nleft_out\t1\nfield\ttotal\n");
    assert_eq!(two.asked().len(), 2);
}

#[test]
fn too_few_messages_are_no_success() {
    let (code, said, told) = fakes("few", &[(STAGED, &[HALF])]).compare(&["--wait", "1"]);
    assert_eq!(code, Some(1), "{said}{told}");
    assert!(said.starts_with("status\tTOO_FEW\ncompared\t2/5\n") && told.contains("too few messages"), "{said}{told}");
}

/// Nothing is asked of any process if one of them cannot do it.
#[test]
fn what_cannot_be_compared_is_refused() {
    for (test, start, why) in [
        ("old", "cohort\tc\nepoch\t3\ncandidate_bps\t0\nstable\thost\ncandidate\tb\n", "newer runtime"),
        ("none", "compare\t1\ncohort\tc\nepoch\t3\ncandidate_bps\t0\nstable\thost\ncandidate\tnone\n", "no staged version"),
        ("moved", "compare\t1\ncohort\tc\nepoch\t3\ncandidate_bps\t100\nstable\thost\ncandidate\tb\n", "already"),
        ("canary", "compare\t1\ncohort\tc\nepoch\t3\ncandidate_bps\t0\nstable\thost\ncandidate\tb\ncanary\trunning\n", "canary"),
        ("apart", "compare\t1\ncohort\tc\nepoch\t3\ncandidate_bps\t0\nstable\thost\ncandidate\tz\n", "different"),
    ] {
        let two = fakes(test, &[(STAGED, &[SAME]), (start, &[SAME])]);
        let (code, said, told) = two.compare(&[]);
        assert_eq!((code, said.as_str()), (Some(2), ""), "{test}: {told}");
        assert!(told.contains(why), "{test}: {told}");
        assert!(two.asked().is_empty(), "{test}");
    }
}

#[test]
fn a_comparison_that_someone_ends_is_reported() {
    let (code, _, told) = fakes("ended", &[(STAGED, &[HALF, ""])]).compare(&[]);
    assert_eq!(code, Some(2), "{told}");
    assert!(told.contains("ended by another change"), "{told}");
}
