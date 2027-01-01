//! Checks that no crash or power cut, at any moment, makes a program lose the version that it was promoted to.
//! See docs/STORE_CRASH_CHECK.md.

mod disk;
mod trace;

use atto_deploy_core::control::{Client, Reply};
use disk::{Disk, Files};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::{atomic::{AtomicUsize, Ordering}, Mutex};
use std::time::{Duration, Instant};
use trace::Event;

const USAGE: &str = "\
usage:
  atto-deploy-crash record --store DIR --trace FILE -- PROGRAM [ARGUMENT...]
      runs PROGRAM and writes down what it does to the files in DIR
  atto-deploy-crash check --before DIR --trace FILE --after DIR --cohort NAME
                          [--jobs N] [--start-timeout SECONDS] [--ignore-flush N]
                          -- PROGRAM [ARGUMENT...]
      starts PROGRAM on everything that a crash could have left. {store} and
      {socket} in its arguments are replaced. BEFORE and AFTER are copies of the
      store (cp -Rp) from before the start and after the end of the recorded run.
      --ignore-flush takes the Nth flush of the run to do nothing, to see whether it matters.
exit: 0 good, 1 a version was lost, 2 the check could not be made";

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match run(&words) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(why) => {
            eprintln!("atto-deploy-crash: {why}");
            ExitCode::from(2)
        }
    }
}

fn run(words: &[String]) -> Result<bool, String> {
    let split = words.iter().position(|w| w == "--").ok_or(USAGE)?;
    let (mine, program) = (&words[..split], &words[split + 1..]);
    let (verb, mut rest) = mine.split_first().ok_or(USAGE)?;
    if program.is_empty() {
        return Err(USAGE.into());
    }
    let mut options = BTreeMap::new();
    while let Some((key, tail)) = rest.split_first() {
        let (key, (value, tail)) = match key.split_once('=') {
            Some((key, value)) => (key, (value, tail)),
            None => (key.as_str(), tail.split_first().map(|(value, tail)| (value.as_str(), tail)).ok_or(USAGE)?),
        };
        let known: &[&str] = match verb.as_str() {
            "record" => &["--store", "--trace"],
            "check" => &["--before", "--trace", "--after", "--cohort", "--jobs", "--start-timeout", "--ignore-flush"],
            _ => &[],
        };
        if !known.contains(&key) || options.insert(key, value).is_some() {
            return Err(USAGE.into());
        }
        rest = tail;
    }
    let need = |key: &str| options.get(key).copied().ok_or(USAGE.to_string());
    let number = |key: &str, default: u64| match options.get(key) {
        Some(text) => text.parse().ok().filter(|n| *n > 0).ok_or(format!("{key} needs a number above 0")),
        None => Ok(default),
    };
    match verb.as_str() {
        "record" => Err(record(need("--store")?, need("--trace")?, program)),
        "check" => check(&Check {
            before: need("--before")?.into(),
            trace: need("--trace")?.into(),
            after: need("--after")?.into(),
            cohort: need("--cohort")?,
            jobs: number("--jobs", 8)? as usize,
            start_timeout: Duration::from_secs(number("--start-timeout", 60)?),
            ignored_flush: options.contains_key("--ignore-flush").then(|| number("--ignore-flush", 1)).transpose()?.map(|n| n as usize),
            program,
        }),
        _ => Err(USAGE.into()),
    }
}

/// Becomes the program, so that its process ID is this one. Returns only if that fails.
fn record(store: &str, trace: &str, program: &[String]) -> String {
    let load = if cfg!(target_os = "macos") { "DYLD_INSERT_LIBRARIES" } else { "LD_PRELOAD" };
    let failure = Command::new(&program[0])
        .args(&program[1..])
        .env(load, env!("TRACE_LIBRARY"))
        .env("ATTO_TRACE_STORE", store)
        .env("ATTO_TRACE_OUT", trace)
        .exec();
    format!("cannot run {}: {failure}", program[0])
}

struct Check<'a> {
    before: PathBuf,
    trace: PathBuf,
    after: PathBuf,
    cohort: &'a str,
    jobs: usize,
    start_timeout: Duration,
    ignored_flush: Option<usize>,
    program: &'a [String],
}

/// A directory that a crash could leave, and the versions that may run after it.
struct State {
    files: Vec<(String, Vec<u8>)>,
    allowed: BTreeSet<String>,
    /// The last entry of the trace before the crash, and how many of the crashes leave this.
    at: usize,
    crashes: usize,
}

/// What a reply says about the cohort: the version it runs and the one that the next start runs.
fn promise(reply: &str, cohort: &str) -> Result<Option<(Option<String>, String)>, String> {
    let reply = Reply::parse(reply).map_err(|e| e.to_string())?;
    let sections = reply.fields.iter().any(|(key, _)| key == "cohort");
    let fields = match (sections, reply.cohort(cohort)) {
        (_, Some(fields)) => fields,
        (true, None) => return Ok(None),
        (false, None) => &reply.fields[..],
    };
    let get = |key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    Ok(get("after_restart").map(|next| (get("stable"), next)))
}

fn read_store(path: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let why = |e: std::io::Error| format!("cannot read {}: {e}", path.display());
    let mut files = Vec::new();
    for entry in fs::read_dir(path).map_err(why)? {
        let entry = entry.map_err(why)?;
        let name = entry.file_name().into_string().map_err(|_| "a file name is not UTF-8")?;
        files.push((name, fs::read(entry.path()).map_err(why)?));
    }
    Ok(files)
}

/// Every state that a crash could leave. The same files with the same promises are one state.
fn states(check: &Check) -> Result<(Vec<State>, usize, usize), String> {
    let bytes = fs::read(&check.trace).map_err(|e| format!("cannot read {}: {e}", check.trace.display()))?;
    let events = trace::parse(&bytes)?;
    let before = read_store(&check.before)?;
    let promises: Vec<Option<(Option<String>, String)>> = events
        .iter()
        .map(|event| if let Event::Reply(text) = event { promise(text, check.cohort) } else { Ok(None) })
        .collect::<Result<_, _>>()?;
    let (stable, next) = promises.iter().flatten().next().ok_or("no reply in the trace tells about the cohort")?.clone();
    // The program was started on a version that an earlier run promised.
    let mut last = BTreeSet::from([stable.unwrap_or_else(|| next.clone()), next]);
    let mut disk = Disk::new(before, check.ignored_flush);
    let mut found: BTreeMap<([u8; 32], BTreeSet<String>), State> = BTreeMap::new();
    let mut crashes = 0;
    for at in 0..=events.len() {
        let mut allowed = last.clone();
        // A change that is going on may have happened or not.
        allowed.extend(promises[at..].iter().flatten().next().map(|(_, next)| next.clone()));
        for files in disk.after_power_cut()? {
            crashes += 1;
            let key = (digest(&files), allowed.clone());
            found
                .entry(key)
                .and_modify(|state| state.crashes += 1)
                .or_insert_with(|| State {
                    files: files.iter().map(|(name, content)| (name.clone(), content.to_vec())).collect(),
                    allowed: allowed.clone(),
                    at,
                    crashes: 1,
                });
        }
        if let Some(event) = events.get(at) {
            disk.apply(event)?;
            if let Some((_, next)) = &promises[at] {
                last = BTreeSet::from([next.clone()]);
            }
        }
    }
    let real: BTreeMap<String, Vec<u8>> = read_store(&check.after)?.into_iter().collect();
    let seen: BTreeMap<String, Vec<u8>> = disk.now().into_iter().map(|(name, c)| (name, c.to_vec())).collect();
    if real != seen {
        let names = |files: &BTreeMap<String, Vec<u8>>| files.iter().map(|(n, c)| format!("{n} ({})", c.len())).collect::<Vec<_>>().join(", ");
        return Err(format!("the trace is not complete: it ends with [{}], but the store holds [{}]", names(&seen), names(&real)));
    }
    let mut all: Vec<State> = found.into_values().collect();
    all.sort_by_key(|state| state.at);
    if check.ignored_flush > Some(disk.flushes) {
        return Err(format!("there are only {} flushes", disk.flushes));
    }
    Ok((all, crashes, disk.flushes))
}

fn digest(files: &Files) -> [u8; 32] {
    let mut hash = Sha256::new();
    for (name, content) in files {
        hash.update(format!("{} {} {name}", name.len(), content.len()));
        hash.update(content.as_slice());
    }
    hash.finalize().into()
}

fn check(check: &Check) -> Result<bool, String> {
    let (all, crashes, flushes) = states(check)?;
    let work = PathBuf::from(format!("/tmp/atto-crash-{}", std::process::id())); // socket paths are short
    fs::DirBuilder::new().mode(0o700).create(&work).map_err(|e| format!("cannot make {}: {e}", work.display()))?;
    let (next, wrong) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..check.jobs.min(all.len()) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(state) = all.get(i) else { break };
                let outcome = start(check, state, &work.join(i.to_string()));
                if !matches!(&outcome, Ok(version) if state.allowed.contains(version)) {
                    wrong.lock().unwrap().push((i, outcome));
                }
            });
        }
    });
    let _ = fs::remove_dir_all(&work);
    let mut wrong = wrong.into_inner().unwrap();
    wrong.sort_by_key(|(i, _)| *i);
    for (i, outcome) in wrong.iter().take(10) {
        let state = &all[*i];
        let files: Vec<String> = state.files.iter().map(|(name, content)| format!("{name} ({} bytes)", content.len())).collect();
        eprintln!("LOST after entry {} of the trace: {}", state.at, match outcome {
            Ok(version) => format!("it starts on {version}"),
            Err(why) => why.clone(),
        });
        eprintln!("  instead of {}", state.allowed.iter().cloned().collect::<Vec<_>>().join(" or "));
        eprintln!("  with {}", files.join(", "));
    }
    println!("flushes\t{flushes}\ncrashes\t{crashes}\nstates\t{}\nlost\t{}", all.len(), wrong.len());
    Ok(wrong.is_empty())
}

/// Starts the program on a copy of `state` and returns the version that it runs.
fn start(check: &Check, state: &State, at: &Path) -> Result<String, String> {
    let text = |e: std::io::Error| format!("the check itself failed: {e}");
    let (store, socket, log) = (at.join("store"), at.join("s"), at.join("log"));
    fs::DirBuilder::new().mode(0o700).recursive(true).create(&store).map_err(text)?;
    for (name, content) in &state.files {
        let path = store.join(name);
        let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(text)?;
        std::io::Write::write_all(&mut file, content).map_err(text)?;
    }
    let words: Vec<String> = check
        .program
        .iter()
        .map(|w| w.replace("{store}", store.to_str().unwrap()).replace("{socket}", socket.to_str().unwrap()))
        .collect();
    let errors = fs::File::create(&log).map_err(text)?;
    let mut child = Command::new(&words[0])
        .args(&words[1..])
        .stdin(Stdio::piped()) // stays open: many programs end with their input
        .stdout(Stdio::null())
        .stderr(errors)
        .spawn()
        .map_err(|e| format!("cannot run {}: {e}", words[0]))?;
    let (client, began) = (Client::new(&socket, Duration::from_secs(10)), Instant::now());
    let version = loop {
        if let Ok(Some(status)) = child.try_wait() {
            let log = fs::read_to_string(&log).unwrap_or_default();
            break Err(format!("it does not start ({status}) {}", log.lines().last().unwrap_or_default()));
        }
        if let Ok(reply) = client.inspect() {
            let fields = reply.cohort(check.cohort);
            if let Some((_, version)) = fields.and_then(|f| f.iter().find(|(key, _)| key == "stable")) {
                break Ok(version.clone());
            }
        }
        if began.elapsed() > check.start_timeout {
            break Err("it does not answer".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let _ = child.kill();
    let _ = child.wait();
    let _ = fs::remove_dir_all(at);
    version
}
