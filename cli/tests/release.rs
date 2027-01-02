//! `release` with stand-ins for the compiler and for processes, which remember what
//! they run. Real processes take part in atto-source.llvm's tests.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::{fs::PermissionsExt, net::UnixListener};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

/// One actor type in a process. A version is the text of its source, which is also its image.
#[derive(Clone, Default)]
struct Cohort {
    epoch: u64,
    bps: u64,
    stable: Option<(String, String)>,
    candidate: Option<(String, String)>,
    /// How often `inspect` still shows old work after the actors got the candidate.
    drains: u64,
    left: u64,
    canary: Option<Canary>,
    /// The step in which a canary finds a failure.
    fails_in: usize,
}

#[derive(Clone)]
struct Canary {
    phase: &'static str,
    step: usize,
    steps: usize,
}

impl Cohort {
    fn begin(&mut self, step: usize, steps: usize) {
        let failed = step == self.fails_in;
        self.canary = Some(Canary { phase: if failed { "rolled-back" } else { "running" }, step, steps });
        if failed {
            self.candidate = None;
        }
        self.left = if step == steps && !failed { self.drains } else { 0 };
    }
}

struct State {
    started: String,
    cohorts: BTreeMap<String, Cohort>,
    sequence: u64,
    /// Does not know canaries that a command holds.
    old_runtime: bool,
    /// The changes that ran, as `VERB COHORT`.
    ran: Vec<String>,
}

fn code(source: &str, who: &str) -> String {
    let start = if who == "main" { "main\t".to_string() } else { format!("actor\t{who}\t") };
    source.lines().find_map(|l| l.strip_prefix(start.as_str())).unwrap_or_else(|| panic!("no code of {who}")).to_string()
}

impl State {
    fn answer(&mut self, request: &str) -> String {
        let fields: Vec<&str> = request.trim_end().split('\t').collect();
        let (verb, name) = (fields[1], fields.get(2).copied().unwrap_or(""));
        if verb == "inspect" {
            let held = if self.old_runtime { "" } else { "held_canary\t1\n" };
            let mut text = format!("pid\t7\ndrain_policy\t1\n{held}main_code\t{}\n", code(&self.started, "main"));
            for (name, c) in &mut self.cohorts {
                let digest = |v: &Option<(String, String)>, none: &str| v.as_ref().map_or(none.to_string(), |v| v.0.clone());
                let runs = c.stable.as_ref().map_or(&self.started, |v| &v.1);
                text += &format!("cohort\t{name}\nactor_type\t{name}\nepoch\t{}\ncandidate_bps\t{}\ncandidate_unhealthy\t0\ndraining\t{}\n", c.epoch, c.bps, c.left);
                text += &format!("stable\t{}\ncandidate\t{}\nstable_code\t{}\n", digest(&c.stable, "host"), digest(&c.candidate, "none"), code(runs, name));
                if let Some(k) = &c.canary {
                    let (running, failures) = (u8::from(k.phase == "running"), u8::from(k.phase == "rolled-back"));
                    text += &format!("canary\t{}\ncanary_step\t{}/{}\ncanary_samples\t5\ncanary_failures\t{failures}\ncanary_waiting\t{running}\n", k.phase, k.step, k.steps);
                }
                c.left = c.left.saturating_sub(1);
            }
            return format!("0\tOK\n{text}");
        }
        let c = self.cohorts.get_mut(name).unwrap();
        if verb == "issue" {
            self.sequence += 1;
            return format!("0\tOK\noperation\t7:{}\n", self.sequence);
        }
        // The one change that holds at any epoch.
        assert!(verb == "canary-cancel" || fields[5].trim_end() == c.epoch.to_string(), "{request}");
        let busy = match verb {
            "stage" => {
                assert!(c.candidate.is_none());
                c.candidate = Some((fields[6].into(), fs::read_to_string(fields[7]).unwrap()));
                c.canary = None;
                false
            }
            "traffic" => {
                c.bps = fields[6].parse().unwrap();
                c.left = if c.bps == 0 { 2 } else { c.drains };
                false
            }
            "promote" => {
                assert_eq!((c.bps, c.left), (10_000, 0), "promoted before the old work had ended");
                (c.stable, c.bps) = (c.candidate.take(), 0);
                false
            }
            "canary-start" => {
                assert!(c.candidate.is_some() && c.bps == 0 && fields[7].trim_end() == "5,9000,0,held", "{request}");
                c.begin(1, fields[6].split(',').count());
                false
            }
            "canary-continue" => {
                let k = c.canary.clone().unwrap();
                assert_eq!(k.phase, "running");
                if k.step < k.steps {
                    c.begin(k.step + 1, k.steps);
                } else {
                    assert_eq!(c.left, 0, "promoted before the old work had ended");
                    c.stable = c.candidate.take();
                    c.canary = Some(Canary { phase: "promoted", ..k });
                }
                false
            }
            "canary-cancel" => {
                c.canary.as_mut().unwrap().phase = "rolled-back";
                (c.candidate, c.left) = (None, 0);
                false
            }
            "abort" if c.left > 0 => {
                c.left -= 1;
                true
            }
            "abort" => {
                assert_eq!(c.bps, 0);
                c.candidate = None;
                false
            }
            other => panic!("unexpected request {other}"),
        };
        if busy {
            return "9\tBUSY\n".into();
        }
        c.epoch += 1;
        self.ran.push(format!("{verb} {name}"));
        "0\tOK\nran\t1\n".into()
    }
}

struct Shop {
    dir: PathBuf,
    processes: BTreeMap<&'static str, Arc<Mutex<State>>>,
}

impl Shop {
    fn new(test: &str) -> Self {
        let dir = PathBuf::from(format!("/tmp/atto-release-{test}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let script = |name: &str, body: &str| {
            fs::write(dir.join(name), format!("#!/bin/sh\nset -e\n{body}\n")).unwrap();
            fs::set_permissions(dir.join(name), fs::Permissions::from_mode(0o700)).unwrap();
        };
        // Prints the source, or writes it with the names that an image must have.
        let tables = "oreslang_source_mail_actor_count_v1 oreslang_source_mail_actor_table_v1 atto_source_mail_contract_table_v1";
        script("llvm", &format!("case \"$1\" in --print-actor-code-v1) cat \"$2\";; --emit-nominal-llvm-v1) {{ cat \"$2\"; echo {tables}; }} >\"$4\";; *) exit 9;; esac"));
        script("clang", r#"while [ "$1" != -o ]; do in="$1"; shift; done; cat "$in" >"$2""#);
        // Its image names the one actor that it is for.
        script("java", "case \"$1\" in print-actor-code-v1) cat \"$2\";; build-actor-image-v1) echo digest; { cat \"$2\"; echo \"only $3\"; } >\"$4\";; *) exit 9;; esac");
        script("net", "case \"$1 $#\" in 'print-actor-code-v1 2') cat \"$2\";; 'build-actor-image-v1 3') echo digest; { cat \"$2\"; echo net; } >\"$3\";; *) exit 9;; esac");
        Self { dir, processes: BTreeMap::new() }
    }

    /// `codes` has one character for the code of `main`, Cart, Payment and Log. `order` is
    /// the message type that Cart sends to Payment.
    fn version(&self, name: &str, codes: &str, order: &str) -> String {
        let code: Vec<String> = codes.chars().map(|c| c.to_string().repeat(64)).collect();
        let text = format!(
            "main\t{}\nactor\tCart\t{}\nactor\tPayment\t{}\nactor\tLog\t{}\ntakes\tCart\tint\ntakes\tPayment\t{order}\ntakes\tLog\tint\nsends\t-\tCart\tint\nsends\tCart\tPayment\t{order}\n",
            code[0], code[1], code[2], code[3]
        );
        fs::write(self.dir.join(name), &text).unwrap();
        text
    }

    /// Cart and Payment change, and Payment can receive more.
    fn two_versions(&self) -> String {
        self.version("v2", "0cdb", "enum M{Pay{},Refund{}}");
        self.version("v1", "0abb", "enum M{Pay{}}")
    }

    fn start(&mut self, name: &'static str, source: &str) {
        let cohorts = ["Cart", "Payment", "Log"].map(|n| (n.to_string(), Cohort { epoch: 1, ..Cohort::default() })).into();
        let state = Arc::new(Mutex::new(State { started: source.into(), cohorts, sequence: 0, old_runtime: false, ran: Vec::new() }));
        let listener = UnixListener::bind(self.dir.join(name)).unwrap();
        self.processes.insert(name, state.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let answer = state.lock().unwrap().answer(&line);
                writeln!(stream, "atto-deploy-control/1\t{answer}end").unwrap();
            }
        });
    }

    fn release(&self, from: &str, to: &str, more: &[&str]) -> (Option<i32>, String) {
        let path = |name: &str| self.dir.join(name);
        let mut command = Command::new(env!("CARGO_BIN_EXE_atto-deploy"));
        command.arg("release").arg("--from").arg(path(from)).arg("--source").arg(path(to)).args(more);
        for name in self.processes.keys() {
            command.arg("--socket").arg(path(name));
        }
        let out = command.env("ATTO_LLVM", path("llvm")).env("ATTO_JAVA", path("java")).env("ATTO_NET", path("net")).env("CLANG", path("clang")).output().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
    }

    /// What ran in a process since the last look.
    fn ran(&self, name: &str) -> Vec<String> {
        std::mem::take(&mut self.processes[name].lock().unwrap().ran)
    }

    fn set(&self, name: &str, actor: &str, change: impl Fn(&mut Cohort)) {
        change(self.processes[name].lock().unwrap().cohorts.get_mut(actor).unwrap());
    }

    fn candidates(&self, name: &str) -> usize {
        self.processes[name].lock().unwrap().cohorts.values().filter(|c| c.candidate.is_some()).count()
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(Path::new(&self.dir));
    }
}

fn step(actor: &str) -> [String; 3] {
    ["stage", "traffic", "promote"].map(|verb| format!("{verb} {actor}"))
}

#[test]
fn a_release_goes_step_by_step_and_back() {
    let mut shop = Shop::new("there");
    let v1 = shop.two_versions();
    shop.start("a", &v1);
    shop.start("b", &v1);
    shop.set("b", "Payment", |c| c.drains = 3);
    let (code, text) = shop.release("v1", "v2", &[]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("released\tPayment\nreleased\tCart\n"), "{text}");
    for name in ["a", "b"] {
        assert_eq!(shop.ran(name), [step("Payment"), step("Cart")].concat());
    }
    let (code, text) = shop.release("v1", "v2", &[]);
    assert!(code == Some(0) && text.contains("nothing to do"), "{text}");
    let (code, text) = shop.release("v2", "v1", &[]);
    assert_eq!(code, Some(0), "{text}");
    for name in ["a", "b"] {
        assert_eq!(shop.ran(name), [step("Cart"), step("Payment")].concat());
    }
}

const CANARY: [&str; 6] = ["--steps", "10,100", "--samples", "5", "--step-timeout", "9"];

fn with_canary(actor: &str) -> [String; 4] {
    ["stage", "canary-start", "canary-continue", "canary-continue"].map(|verb| format!("{verb} {actor}"))
}

#[test]
fn each_type_starts_with_a_canary() {
    let mut shop = Shop::new("canary");
    let v1 = shop.two_versions();
    shop.start("a", &v1);
    shop.start("b", &v1);
    // The stand-in refuses a promotion before this work has ended.
    shop.set("b", "Payment", |c| c.drains = 4);
    let (code, text) = shop.release("v1", "v2", &CANARY);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("waiting: ") && text.contains("still finish old work"), "{text}");
    assert!(text.contains("released\tPayment\nreleased\tCart\n"), "{text}");
    for name in ["a", "b"] {
        assert_eq!(shop.ran(name), [with_canary("Payment"), with_canary("Cart")].concat());
    }
    let (code, text) = shop.release("v1", "v2", &CANARY);
    assert!(code == Some(0) && text.contains("nothing to do"), "{text}");
}

#[test]
fn a_canary_that_fails_ends_the_release() {
    let mut shop = Shop::new("fails");
    let v1 = shop.two_versions();
    shop.start("a", &v1);
    shop.start("b", &v1);
    shop.set("b", "Payment", |c| c.fails_in = 1);
    let (code, text) = shop.release("v1", "v2", &CANARY);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("the canary of Payment did not pass") && text.contains("Payment, Cart kept the old version"), "{text}");
    shop.set("b", "Payment", |c| c.fails_in = 0);
    shop.set("a", "Cart", |c| c.fails_in = 2);
    for name in ["a", "b"] {
        assert!(shop.ran(name).iter().all(|r| r.ends_with("Payment")));
        assert_eq!(shop.candidates(name), 0);
    }
    let (code, text) = shop.release("v1", "v2", &CANARY);
    assert_eq!(code, Some(4), "{text}");
    assert!(text.contains("Cart kept the old version") && text.contains("Payment have the new version"), "{text}");
    assert_eq!(shop.candidates("a") + shop.candidates("b"), 0);
    // It goes on with the type that failed.
    shop.set("a", "Cart", |c| c.fails_in = 0);
    shop.ran("a");
    shop.ran("b");
    let (code, text) = shop.release("v1", "v2", &CANARY);
    assert_eq!(code, Some(0), "{text}");
    for name in ["a", "b"] {
        assert_eq!(shop.ran(name), with_canary("Cart"));
    }
}

#[test]
fn each_step_of_a_java_program_has_its_own_image() {
    let mut shop = Shop::new("java");
    let v1 = shop.two_versions();
    shop.start("a", &v1);
    // No clang is needed.
    fs::remove_file(shop.dir.join("clang")).unwrap();
    let (code, text) = shop.release("v1", "v2", &["--compiler", "atto-java"]);
    assert_eq!(code, Some(0), "{text}");
    assert_eq!(shop.ran("a"), [step("Payment"), step("Cart")].concat());
    for actor in ["Payment", "Cart"] {
        let image = shop.processes["a"].lock().unwrap().cohorts[actor].stable.clone().unwrap().1;
        assert!(image.ends_with(&format!("only {actor}\n")), "{image}");
    }
    // A build that fails for a later step stops everything.
    fs::write(shop.dir.join("java"), "#!/bin/sh\ncase \"$1 $3\" in print*) cat \"$2\";; *Cart) cat \"$2\" >\"$4\";; *) echo broken >&2; exit 1;; esac\n").unwrap();
    let (code, text) = shop.release("v2", "v1", &["--compiler", "atto-java"]);
    assert!(code == Some(2) && text.contains("broken"), "{text}");
    assert!(shop.ran("a").is_empty());
}

#[test]
fn a_net_program_is_released_with_one_image() {
    let mut shop = Shop::new("net");
    let v1 = shop.two_versions();
    shop.start("a", &v1);
    fs::remove_file(shop.dir.join("clang")).unwrap();
    let (code, text) = shop.release("v1", "v2", &["--compiler", "atto-net"]);
    assert_eq!(code, Some(0), "{text}");
    assert_eq!(text.matches("built ").count(), 1, "{text}");
    assert_eq!(shop.ran("a"), [step("Payment"), step("Cart")].concat());
    let image = shop.processes["a"].lock().unwrap().cohorts["Cart"].stable.clone().unwrap().1;
    assert!(image.ends_with("net\n"), "{image}");
}

#[test]
fn a_step_that_does_not_end_is_taken_back_and_can_be_repeated() {
    let mut shop = Shop::new("late");
    let v1 = shop.two_versions();
    shop.start("a", &v1);
    shop.start("b", &v1);
    shop.set("b", "Cart", |c| c.drains = u64::MAX);
    let (code, text) = shop.release("v1", "v2", &["--step-timeout", "1"]);
    assert_eq!(code, Some(4), "{text}");
    assert!(text.contains("not over after 1 seconds") && text.contains("Cart kept the old version") && text.contains("Payment have the new version"), "{text}");
    for name in ["a", "b"] {
        let back = ["stage Cart", "traffic Cart", "traffic Cart", "abort Cart"].map(String::from);
        assert_eq!(shop.ran(name), [step("Payment").to_vec(), back.to_vec()].concat());
        assert_eq!(shop.candidates(name), 0);
    }
    // The same command goes on where it stopped.
    shop.set("b", "Cart", |c| c.drains = 0);
    let (code, text) = shop.release("v1", "v2", &[]);
    assert_eq!(code, Some(0), "{text}");
    for name in ["a", "b"] {
        assert_eq!(shop.ran(name), step("Cart"));
    }
}

#[test]
fn a_release_that_was_killed_goes_on() {
    let mut shop = Shop::new("killed");
    let v1 = shop.two_versions();
    shop.start("a", &v1);
    shop.start("b", &v1);
    // `b` stops with the version of the first step in use but not promoted. `a` has nothing yet.
    shop.set("b", "Payment", |c| c.drains = u64::MAX);
    let mut child = {
        let path = |name: &str| shop.dir.join(name);
        let mut command = Command::new(env!("CARGO_BIN_EXE_atto-deploy"));
        command.arg("release").arg("--from").arg(path("v1")).arg("--source").arg(path("v2")).arg("--socket").arg(path("b"));
        command.env("ATTO_LLVM", path("llvm")).env("CLANG", path("clang")).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap()
    };
    while !shop.processes["b"].lock().unwrap().ran.iter().any(|r| r == "traffic Payment") {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    shop.set("b", "Payment", |c| (c.drains, c.left) = (0, 0));
    let (code, text) = shop.release("v1", "v2", &[]);
    assert_eq!(code, Some(0), "{text}");
    for name in ["a", "b"] {
        assert_eq!(shop.ran(name), [step("Payment"), step("Cart")].concat());
    }
}

#[test]
fn nothing_changes_unless_every_process_fits() {
    let mut shop = Shop::new("refused");
    let v1 = shop.two_versions();
    let other = shop.version("other", "0ebb", "enum M{Pay{}}");
    shop.version("main", "1abb", "enum M{Pay{}}");
    shop.start("a", &v1);
    let refused = |shop: &Shop, from: &str, to: &str, more: &[&str], why: &str| {
        let (code, text) = shop.release(from, to, more);
        assert_eq!(code, Some(2), "{text}");
        assert!(text.contains(why) && text.contains("no action taken"), "{text}");
        assert!(shop.processes.keys().all(|name| shop.ran(name).is_empty()), "{text}");
    };
    refused(&shop, "main", "v2", &[], "runs other code outside the actors");
    refused(&shop, "v1", "v2", &["--step-timeout", "0"], "--step-timeout needs");
    refused(&shop, "v1", "v2", &["--samples", "5"], "--samples belongs to a canary");
    refused(&shop, "v1", "v2", &["--steps", "10,100"], "--samples is required");
    refused(&shop, "v1", "v2", &["--steps", "10,50", "--samples", "5"], "--steps needs");
    shop.processes["a"].lock().unwrap().old_runtime = true;
    refused(&shop, "v1", "v2", &CANARY, "cannot take part in a canary");
    shop.processes["a"].lock().unwrap().old_runtime = false;
    shop.set("a", "Cart", |c| c.candidate = Some(("f".repeat(64), other.clone())));
    refused(&shop, "v1", "v2", &[], "a version of Cart is staged already");
    shop.set("a", "Cart", |c| c.candidate = None);
    shop.set("a", "Cart", |c| c.left = 1);
    refused(&shop, "v1", "v2", &[], "actors of Cart are still changing");
    shop.start("b", &other);
    refused(&shop, "v1", "v2", &[], "runs neither of the two versions of Cart");
}

#[test]
fn types_that_must_switch_together_are_refused_before_anything_changes() {
    let mut shop = Shop::new("joint");
    let with = |text: &str, more: &str| format!("{text}sends\tPayment\tCart\t{more}\n").replace("takes\tCart\tint", &format!("takes\tCart\t{more}")).replace("sends\t-\tCart\tint\n", "");
    let v1 = with(&shop.two_versions(), "enum R{A{}}");
    let v2 = with(&fs::read_to_string(shop.dir.join("v2")).unwrap(), "enum R{A{},B{}}");
    fs::write(shop.dir.join("v1"), &v1).unwrap();
    fs::write(shop.dir.join("v2"), v2).unwrap();
    shop.start("a", &v1);
    let (code, text) = shop.release("v1", "v2", &[]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("Cart, Payment can only switch together"), "{text}");
    assert!(shop.ran("a").is_empty());
}
