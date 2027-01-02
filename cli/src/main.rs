//! `atto-deploy`: change the code of live actors and tenants in running Atto processes.

use std::process::ExitCode;

const USAGE: &str = "\
atto-deploy: change the code of live actors and tenants in running Atto processes

Usage:
  atto-deploy build    --source FILE [--compiler NAME] [--out DIR]
  atto-deploy changed  --socket PATH --source FILE
  atto-deploy changed  --from FILE --source FILE
  atto-deploy plan     --from FILE --source FILE
  atto-deploy release  --socket PATH --from FILE --source FILE [--steps LIST --samples N]
  atto-deploy inspect  --socket PATH [--summary]
  atto-deploy stage    --socket PATH --cohort NAME --source FILE
  atto-deploy stage    --socket PATH --cohort NAME --image FILE --sha256 HEX
  atto-deploy compare  --socket PATH --cohort NAME --samples N [--every K]
  atto-deploy traffic  --socket PATH --cohort NAME --percent N
  atto-deploy canary   --socket PATH --cohort NAME --steps LIST --samples N --step-timeout SECS
  atto-deploy rollback --socket PATH --cohort NAME
  atto-deploy promote  --socket PATH --cohort NAME
  atto-deploy abort    --socket PATH --cohort NAME
  atto-deploy receipt  --socket PATH --cohort NAME --operation ID
  atto-deploy keygen   --out FILE --name NAME
  atto-deploy sign     --key FILE --cohort NAME --sha256 HEX

  build     compile an .atto actor and print the image, its digest and the
            manifest of its state layout
  changed   print which actor types of a program with general actors differ from
            what the processes run, or from an older source with --from. Counts
            functions and constants that several types share. Changes nothing.
            `main` is the rest of the program, which only an ordinary release
            can replace
  plan      print the steps in which the changed types can switch from the version
            in --from to the one in --source, so that no message reaches a type
            that cannot read it. Changes nothing. Exit status 1 if there is no
            such order
  release   take these steps in the processes, each until no actor is left that
            finishes old work. Checks first that they run --from. If a step does
            not end within --step-timeout (default: 120), its type gets the old
            version back. Run it again to go on, or swap --from and --source to
            go back. With --steps and --samples each type starts with a canary,
            where one failure takes its new version back and ends the release
  stage     load a new version next to the current one; it gets no traffic yet
  compare   run the staged version on copies of N messages that the actors handle
            anyway, and say how often it ended with another state, sent other
            messages or failed. No actor changes, and nothing that the copies do
            is seen anywhere. With --source it builds and stages the version
            first. The version stays staged. Exit status 1 if there was a
            difference, or there were too few messages within --wait (default: 120)
  traffic   run the new version for N percent of the cohort's actors (0-100, up
            to two decimals)
  canary    let the process raise the traffic by itself, promote the new version
            after the last step, or roll it back. Waits for the result. With
            --source it builds and stages the version first. In several
            processes it decides once for all of them: see below
  rollback  the same as traffic --percent 0. Also stops a running canary, which
            drops the new version. An actor keeps what it did since: its state is
            converted back. With --lose-changes N it gets exactly the state from
            before the upgrade instead, if no actor has changed its state more
            than N times since. Otherwise nothing changes
  promote   make the new version the current one; needs 100 percent. Warns if
            the process would not run it again after a restart
  abort     drop the new version; needs 0 percent
  receipt   show what an earlier operation did
  keygen    write a new private key that signs images, and print the line with its
            public key. A process that reads this line from a file of trusted keys
            takes only images that are signed with one of them
  sign      print the signature of an image for one cohort, to be used elsewhere
            with --signature

Options:
  --socket PATH    control socket of the process (default: $ATTO_DEPLOY_SOCKET).
                   Repeat it to change several processes
  --socket HOST:/PATH   the same on another machine, through ssh (or the program
                   in $ATTO_DEPLOY_SSH). Log in as the user that runs the process,
                   with a key: ssh is not allowed to ask for a password
  --service NAME   instead of --socket: all processes that were started with
                   `--actor-control-service NAME` by this user, on this machine
  --host HOST      with --service: those on HOST instead, through ssh. Repeat it
                   for several machines
  --expect N       with --service: refuse unless exactly N processes are found
  --source FILE    build this .atto file. Needs the LLVM compiler ($ATTOLANG_LLVMC,
                   default: oreslang-llvmc) and a clang that reads its output
                   ($CLANG, default: clang)
  --compiler NAME  build a program with general actors, for a process that was
                   itself compiled by the same one. Of the first two, either will do:
                     atto-llvm       ($ATTO_LLVM, default: atto-llvm)
                     atto-cranelift  ($ATTO_CRANELIFT, default: attoc-cranelift)
                     atto-java       ($ATTO_JAVA, default: atto-java)
                     atto-net        ($ATTO_NET, default: oresnet)
  --out DIR        keep the built files there (build: default is this directory;
                   otherwise they are removed after the process has loaded them)
  --upgrade-from MANIFEST   manifest of the version in use: refuse to build a
                   version whose state layout cannot take over from it. Not
                   with --compiler: the process checks that in `stage`
  --sha256 HEX     expected digest of FILE. Take it from your build record, not
                   from FILE itself
  --summary        for `inspect`: only which version of each actor type runs in
                   which process, one line per version
  --runtime HEX    for `changed`: the digest of the runtime that a new release would
                   have. The processes are compared with it. For LLVM and
                   Cranelift programs scripts/runtime-code.sh of atto-source.llvm
                   prints it
  --sign-with FILE   sign the image for this cohort with this private key. For
                   `stage`, and for `canary` with --source. `inspect` shows
                   `trusted_keys` for a cohort that needs it
  --signature HEX  the same with a signature that was made before. For `stage`
                   with --image
  --key-argument NAME|N   choose the actors that try the new version by this argument
                   of their constructor, such as customer: actors with the same
                   value move together, in every process. It is an int or a String.
                   `inspect` lists them as `arguments`; N is the position, from 1.
                   Without it each actor is chosen by itself. For `stage`, and
                   for `canary` with --source
  --drain-policy P   what happens to an actor that is still busy with old work when
                   the process's time for that (--actor-drain-ms) is over:
                     roll-back  it keeps its old code
                     cancel     its receives are cancelled, mail that only the old
                                code can read is lost, and it changes
                   It holds for all moves of this version, also back. Without it
                   the process does what it was started with. For `stage`, and for
                   `canary` with --source
  --epoch N        refuse the change unless the cohort is at routing epoch N
                   (default: the epoch read just before the change)
  --steps LIST     percentages, rising and ending in 100, such as 1,10,50,100
  --samples N      good messages the new version must handle in each step, in
                   each process. For `compare`: how many messages to compare, in
                   each process
  --every K        for `compare`: take only one message in K (default: 1)
  --step-timeout SECS   roll back if a step takes longer
  --failures N     failures allowed over the whole canary, in all processes
                   together (default: 0)
  --wait SECS      stop waiting after this long; the canary goes on (0: do not
                   wait. Default: wait for the result)
  --timeout SECS   wait this long for each login and each reply (default: 30)

Output is one key<TAB>value per line.

Exit status:
  0  done
  1  the process refused; the first line says how, and a `reason` line, if
     there is one, why. For canary also: the new version was not promoted
  2  bad arguments, or the process could not be reached; nothing changed
  3  no reply: the change may have run. Use `receipt` with the printed ID
  4  several processes: some have the change and some do not

Several processes:
  Nothing changes unless all of them answer and run the same versions. They are
  then changed one at a time, up to the first failure. Run the same command
  again to finish: processes that already have the change are skipped.
  `rollback` is different. It goes to all of them at once, and one that fails
  does not hold up the others.
  `canary` starts in all of them. A step ends when it has passed in every process,
  and a failure in one takes the new version back from all. This command must
  keep running: if it stops, every process goes back by itself when its step
  runs out of time. Exit status 4 means that one failed while the last step was
  being promoted, so they run different versions.

Services:
  Every machine must answer and have at least one process of the service, and the
  processes found are then changed as above. If another one has started by the time
  the change is done, exit status 4 says so; run the command again. `rollback`
  does not wait for a machine that cannot be asked, and then ends with status 4.
  `inspect` shows the others and ends with status 2.
  Processes are found in $ATTO_DEPLOY_DIR, or /tmp/atto-deploy-UID without it.

Tenants:
  A process that runs tenants in VMs can offer the program that they run as a
  cohort. `inspect` then says `member_kind tenant`. A tenant switches as a whole,
  and --percent and --steps count tenants. Use --image with the lowered library;
  --source, --key-argument and --drain-policy are not for tenants.

Planning is separate: see `atto deploy plan` in the atto launcher.";

#[cfg(unix)]
fn main() -> ExitCode {
    unix::main()
}

#[cfg(not(unix))]
fn main() -> ExitCode {
    eprintln!("atto-deploy needs Unix sockets; no action taken.");
    ExitCode::from(2)
}

#[cfg(unix)]
mod unix {
    mod comparison;
    mod release;

    use super::USAGE;
    use atto_deploy_core::build::{build, code, describe, Built, Kind, Toolchain};
    use atto_deploy_core::changes::{compare, Changes, Code, State};
    use atto_deploy_core::control::{Change, Client, DrainPolicy, Error, OperationId, Reply};
    use atto_deploy_core::fleet::{argument_position, fitted, is_rollback, next, plan, Next, Progress, Step, View};
    use atto_deploy_core::plan::{self, Messages, Plan};
    use atto_deploy_core::service;
    use atto_deploy_core::sign::{is_signature, Key as SigningKey};
    use atto_deploy_core::versions::versions;
    use std::collections::{BTreeMap, BTreeSet};
    use std::ffi::OsString;
    use std::os::unix::fs::DirBuilderExt;
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use std::sync::Mutex;
    use std::time::Duration;

    const RESENDS: u32 = 3;
    const VERBS: [&str; 15] = ["keygen", "sign", "build", "changed", "plan", "release", "inspect", "stage", "compare", "traffic", "canary", "rollback", "promote", "abort", "receipt"];

    enum Failure {
        /// Bad arguments or an unreachable process: nothing changed.
        NoAction(String),
        Refused(Reply),
        Unknown(String),
        /// Several processes were asked; each result is already printed.
        Several(u8),
    }

    impl From<Error> for Failure {
        fn from(e: Error) -> Self {
            Self::NoAction(e.to_string())
        }
    }

    pub fn main() -> ExitCode {
        let args: Result<Vec<String>, _> = std::env::args_os().skip(1).map(|a| a.into_string()).collect();
        let Ok(args) = args else {
            eprintln!("an argument is not UTF-8; no action taken.");
            return ExitCode::from(2);
        };
        match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["--help" | "-h"] => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            // `atto deploy stage --help` arrives here as `stage --help`.
            [verb, "--help" | "-h"] if VERBS.contains(&verb) => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            ["--version"] => {
                println!("atto-deploy {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            _ => {}
        }
        match run(&args) {
            Ok(reply) => {
                print(&reply);
                ExitCode::SUCCESS
            }
            Err(Failure::Refused(reply)) => {
                print(&reply);
                eprintln!("refused: {}", refusal(&reply));
                ExitCode::from(1)
            }
            Err(Failure::NoAction(m)) => {
                eprintln!("{m}; no action taken. See atto-deploy --help.");
                ExitCode::from(2)
            }
            Err(Failure::Unknown(m)) => {
                eprintln!("{m}");
                ExitCode::from(3)
            }
            Err(Failure::Several(code)) => ExitCode::from(code),
        }
    }

    fn print(reply: &Reply) {
        println!("status\t{}", reply.status);
        for (key, value) in &reply.fields {
            println!("{key}\t{value}");
        }
        if reply.ok() && reply.get("kind") == Some("promote") {
            if let Some(warning) = restart_warning(reply) {
                eprintln!("{warning}");
            }
        }
    }

    /// A process may promote a version without keeping it for its next start.
    fn restart_warning(reply: &Reply) -> Option<String> {
        let next = match reply.get("after_restart")? {
            next if Some(next) == reply.get("stable") => return None,
            "host" => "the version it was built with",
            other => other,
        };
        Some(format!("warning: promoted, but after a restart this process would run {next}"))
    }

    /// One command can promote many types, and this is about the process.
    fn warn_once(socket: &str, promoted: &Reply) {
        static WARNED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
        if let Some(warning) = restart_warning(promoted) {
            if WARNED.lock().expect("no panic while it is held").insert(socket.into()) {
                eprintln!("{socket}: {warning}");
            }
        }
    }

    fn accept(reply: Reply) -> Result<Reply, Failure> {
        if reply.ok() { Ok(reply) } else { Err(Failure::Refused(reply)) }
    }

    /// Hundredths of a percent, read digit by digit so that nothing is rounded.
    pub fn basis_points(text: &str) -> Option<u32> {
        let (whole, part) = text.split_once('.').unwrap_or((text, "0"));
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if !digits(whole) || !digits(part) || part.len() > 2 || whole.len() > 3 {
            return None;
        }
        let hundredths: u32 = format!("{part:0<2}").parse().ok()?;
        let bps = whole.parse::<u32>().ok()? * 100 + hundredths;
        (bps <= 10_000).then_some(bps)
    }

    /// The options that are given once, the sockets and the hosts.
    struct Options(BTreeMap<String, String>, Vec<String>, Vec<String>);

    impl Options {
        fn parse(verb: &str, args: &[String]) -> Result<Self, String> {
            let extra: &[&str] = match verb {
                "keygen" => &["--out", "--name"],
                "sign" => &["--key", "--cohort", "--sha256"],
                "build" => &["--source", "--compiler", "--cohort", "--out", "--upgrade-from"],
                "changed" => &["--from", "--source", "--compiler", "--runtime"],
                "plan" => &["--from", "--source", "--compiler"],
                "release" => &["--from", "--source", "--compiler", "--drain-policy", "--sign-with", "--steps", "--samples", "--step-timeout"],
                "inspect" => &["--summary"],
                "stage" => &["--cohort", "--epoch", "--key-argument", "--drain-policy", "--sign-with", "--signature", "--image", "--sha256", "--source", "--compiler", "--out", "--upgrade-from"],
                "compare" => &["--cohort", "--key-argument", "--drain-policy", "--sign-with", "--samples", "--every", "--wait", "--source", "--compiler", "--out", "--upgrade-from"],
                "traffic" => &["--cohort", "--epoch", "--percent"],
                "canary" => &["--cohort", "--epoch", "--key-argument", "--drain-policy", "--sign-with", "--steps", "--samples", "--step-timeout", "--failures", "--wait", "--source", "--compiler", "--out", "--upgrade-from"],
                "rollback" => &["--cohort", "--epoch", "--lose-changes"],
                "promote" | "abort" => &["--cohort", "--epoch"],
                "receipt" => &["--cohort", "--operation"],
                _ => return Err(format!("unknown command '{verb}'")),
            };
            let mut found = BTreeMap::new();
            let (mut sockets, mut hosts) = (Vec::new(), Vec::new());
            let mut args = args.iter();
            while let Some(name) = args.next() {
                let general = !["build", "plan", "keygen", "sign"].contains(&verb) && ["--socket", "--service", "--host", "--expect", "--timeout"].contains(&name.as_str());
                if !general && !extra.contains(&name.as_str()) {
                    return Err(format!("'{verb}' does not take '{name}'"));
                }
                if name == "--summary" {
                    if found.insert(name.clone(), String::new()).is_some() {
                        return Err(format!("{name} is given twice"));
                    }
                    continue;
                }
                let value = args.next().ok_or_else(|| format!("{name} needs a value"))?;
                let list = match name.as_str() {
                    "--socket" => Some(&mut sockets),
                    "--host" => Some(&mut hosts),
                    _ => None,
                };
                if let Some(list) = list {
                    if list.contains(value) {
                        return Err(format!("{value} is given twice"));
                    }
                    list.push(value.clone());
                } else if found.insert(name.clone(), value.clone()).is_some() {
                    return Err(format!("{name} is given twice"));
                }
            }
            if found.contains_key("--service") && !sockets.is_empty() {
                return Err("give --service or --socket, not both".into());
            }
            if !found.contains_key("--service") && (!hosts.is_empty() || found.contains_key("--expect")) {
                return Err("--host and --expect need --service".into());
            }
            Ok(Self(found, sockets, hosts))
        }

        /// With the compiler of `plan`, for a build of the same program.
        fn with_compiler(&self) -> Self {
            let mut named = self.0.clone();
            named.entry("--compiler".into()).or_insert_with(|| "atto-llvm".into());
            Self(named, Vec::new(), Vec::new())
        }

        fn java(&self) -> bool {
            self.0.get("--compiler").is_some_and(|name| name == "atto-java")
        }

        /// Whether the image also runs on machines of another kind.
        fn portable(&self) -> bool {
            self.java() || self.0.get("--compiler").is_some_and(|name| name == "atto-net")
        }

        fn need(&self, name: &str) -> Result<&str, Failure> {
            self.0.get(name).map(String::as_str).ok_or_else(|| Failure::NoAction(format!("{name} is required")))
        }

        fn number(&self, name: &str) -> Result<Option<u64>, Failure> {
            let parse = |v: &String| v.parse().map_err(|_| Failure::NoAction(format!("{name} needs a whole number")));
            self.0.get(name).map(parse).transpose()
        }
    }

    /// The constructor argument that chooses the candidate's actors.
    enum Key {
        Position(u64),
        Name(String),
    }

    impl Key {
        fn read(options: &Options) -> Result<Option<Self>, Failure> {
            let Some(given) = options.0.get("--key-argument") else { return Ok(None) };
            if !given.starts_with(|c: char| c.is_alphabetic() || c == '_') {
                return match options.number("--key-argument") {
                    Ok(Some(0)) => Err(Failure::NoAction("--key-argument counts from 1".into())),
                    Ok(position) => Ok(position.map(Self::Position)),
                    Err(_) => Err(Failure::NoAction("--key-argument needs the name of a constructor argument, or its position".into())),
                };
            }
            Ok(Some(Self::Name(given.clone())))
        }

        /// Every process must give the name the same position.
        fn position(&self, clients: &Clients, cohort: &str) -> Result<u64, Failure> {
            let name = match self {
                Self::Position(n) => return Ok(*n),
                Self::Name(name) => name,
            };
            let mut inventories = Vec::new();
            for ((socket, _), reply) in clients.iter().zip(at_once(clients, |client| accept(client.inspect()?))) {
                inventories.push(reply.inspect_err(|_| eprintln!("{socket}: cannot read the constructor arguments"))?);
            }
            argument_position(name, cohort, &inventories).map_err(Failure::NoAction)
        }
    }

    fn drain_policy(options: &Options) -> Result<DrainPolicy, Failure> {
        let Some(given) = options.0.get("--drain-policy") else { return Ok(DrainPolicy::Process) };
        DrainPolicy::parse(given).ok_or_else(|| Failure::NoAction("--drain-policy is roll-back or cancel".into()))
    }

    fn digest(options: &Options) -> Result<String, Failure> {
        let sha256 = options.need("--sha256")?.to_ascii_lowercase();
        if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Failure::NoAction("--sha256 needs 64 hexadecimal digits".into()));
        }
        Ok(sha256)
    }

    fn line(key: &str, value: String) -> Reply {
        Reply { code: 0, status: "OK".into(), fields: vec![(key.into(), value)] }
    }

    fn keygen(options: &Options) -> Result<Reply, Failure> {
        let name = options.need("--name")?;
        if name.is_empty() || name.contains(|c: char| c.is_whitespace() || c.is_control()) {
            return Err(Failure::NoAction("--name is one word, such as release-2027".into()));
        }
        let key = SigningKey::create(Path::new(options.need("--out")?)).map_err(Failure::NoAction)?;
        eprintln!("keep the private key out of repositories, and put the trusted line in the file that the process reads");
        Ok(line("trusted", key.trusted_line(name)))
    }

    /// Who allows this image, if the operator says so.
    fn signature(options: &Options, key: Option<&SigningKey>, sha256: &str) -> Result<Option<String>, Failure> {
        match (key, options.0.get("--signature")) {
            (Some(_), Some(_)) => Err(Failure::NoAction("give --sign-with or --signature, not both".into())),
            (Some(key), None) => Ok(Some(key.sign(sha256, options.need("--cohort")?))),
            (None, Some(given)) if !is_signature(given) => Err(Failure::NoAction("--signature needs 128 lower-case hexadecimal digits".into())),
            (None, given) => Ok(given.cloned()),
        }
    }

    fn signing_key(options: &Options, name: &str) -> Result<Option<SigningKey>, Failure> {
        options.0.get(name).map(|path| SigningKey::read(Path::new(path)).map_err(Failure::NoAction)).transpose()
    }

    /// The change for one process. It says so if that process checks no signatures.
    fn fit(change: &Change, seen: &View, socket: &str) -> Change {
        let (change, left_out) = fitted(change, seen);
        if left_out {
            eprintln!("warning: {socket} trusts no keys, so the signature is not sent and nobody checks it there");
        }
        change
    }

    fn count(processes: usize) -> String {
        format!("{processes} process{}", if processes == 1 { "" } else { "es" })
    }

    /// The processes of a service, and what kept others from being found.
    fn find_service(options: &Options, name: &str, timeout: Duration) -> Result<(Vec<String>, Vec<String>), Failure> {
        let directory = std::env::var("ATTO_DEPLOY_DIR").unwrap_or_default();
        let places: Vec<_> = if options.2.is_empty() { vec![None] } else { options.2.iter().map(|h| Some(h.as_str())).collect() };
        let answers: Vec<_> = std::thread::scope(|scope| {
            let directory = &directory;
            let asked: Vec<_> = places.iter().map(|host| scope.spawn(move || service::find(*host, name, directory, timeout))).collect();
            asked.into_iter().map(|a| a.join().expect("a request thread panicked")).collect()
        });
        let (mut sockets, mut missed) = (Vec::new(), Vec::new());
        for (host, answer) in places.iter().zip(answers) {
            let place = host.unwrap_or("this machine");
            match answer {
                Ok(found) if found.is_empty() => missed.push(format!("no process of service '{name}' on {place}")),
                Ok(found) => sockets.extend(found),
                Err(m) => missed.push(format!("{place}: {m}")),
            }
        }
        if let Some(n) = options.number("--expect")?.filter(|n| *n != sockets.len() as u64) {
            missed.push(format!("{} of service '{name}' found, not {n}", count(sockets.len())));
        }
        Ok((sockets, missed))
    }

    /// Look again after a change: a process that started in the meantime is not
    /// among those that have it.
    fn started_since(options: &Options, name: &str, timeout: Duration, known: &[String]) -> Result<bool, Failure> {
        let (now, missed) = find_service(options, name, timeout)?;
        for m in &missed {
            eprintln!("could not look for processes that started meanwhile: {m}");
        }
        let new: Vec<_> = now.iter().filter(|socket| !known.contains(socket)).collect();
        for socket in &new {
            println!("process\t{socket}\noutcome\tnot tried");
            eprintln!("{socket} started while the others were changed; run the command again");
        }
        Ok(!new.is_empty())
    }

    /// A private directory for a build that nobody asked to keep.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Result<Self, Failure> {
            let path = std::env::temp_dir().join(format!("atto-deploy-build-{}", std::process::id()));
            let made = std::fs::DirBuilder::new().mode(0o700).create(&path);
            made.map(|()| Self(path.clone())).map_err(|e| Failure::NoAction(format!("{}: {e}", path.display())))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tool(name: &str, default: &str) -> OsString {
        std::env::var_os(name).unwrap_or_else(|| default.into())
    }

    /// The digests of `--source`, compared with another source or with what runs.
    fn changed(options: &Options, clients: Option<&Clients>) -> Result<Reply, Failure> {
        let (kind, compiler) = compiler(options)?;
        let runtime = options.0.get("--runtime").map(|given| given.to_ascii_lowercase());
        if runtime.as_ref().is_some_and(|given| given.len() != 64 || !given.bytes().all(|b| b.is_ascii_hexdigit())) {
            return Err(Failure::NoAction("--runtime needs 64 hexadecimal digits".into()));
        }
        if runtime.is_some() && clients.is_none() {
            return Err(Failure::NoAction("--runtime is compared with processes, and --from names a source".into()));
        }
        let mut old_runtime = false;
        let read = |file: &str| code(Path::new(file), kind, &compiler).map_err(Failure::NoAction);
        let old = match clients {
            None => vec![read(options.need("--from")?)?],
            Some(clients) => {
                let mut running = Vec::new();
                for ((socket, _), reply) in clients.iter().zip(at_once(clients, |client| accept(client.inspect()?))) {
                    let reply = reply.inspect_err(|_| eprintln!("{socket}: cannot read what it runs"))?;
                    if let Some(wanted) = &runtime {
                        let has = reply.get("runtime_code");
                        if has.is_none() {
                            eprintln!("warning: {socket} does not tell which runtime it has; that counts as changed");
                        }
                        old_runtime |= has != Some(wanted);
                    }
                    let found = Code::running(&reply);
                    let unknown = found.unknown();
                    if !unknown.is_empty() {
                        eprintln!("warning: {socket} does not tell what code it runs for {}; that counts as changed", unknown.join(", "));
                    }
                    running.push(found);
                }
                running
            }
        };
        let found = compare(&old, &read(options.need("--source")?)?);
        let word = |state| match state {
            State::Changed => "changed",
            State::Unchanged => "unchanged",
            State::Added => "added",
            State::Removed => "removed",
        };
        let mut fields: Vec<_> = found.actors.iter().map(|(name, state)| (word(*state).to_string(), name.clone())).collect();
        fields.push(("main".into(), word(found.main).into()));
        if runtime.is_some() {
            fields.push(("runtime".into(), word(if old_runtime { State::Changed } else { State::Unchanged }).into()));
        }
        let known = old.iter().all(|o| o.main.is_some() && o.unknown().is_empty());
        // One compiler read both sources, if there are two.
        if clients.is_some() && known && found.everything() {
            eprintln!("warning: all code differs. If you did not change that much, another version of the compiler built the running one; compare two sources with --from then");
        }
        if found.main == State::Changed && old.iter().all(|o| o.main.is_some()) {
            eprintln!("warning: code outside the actors differs too; running processes keep the old one until an ordinary release");
        }
        Ok(Reply { code: 0, status: "OK".into(), fields })
    }

    /// Two versions of a program, as the compiler describes them.
    struct Versions {
        old: Messages,
        new: Messages,
        old_code: Code,
        new_code: Code,
        changes: Changes,
    }

    impl Versions {
        fn read(options: &Options) -> Result<Self, Failure> {
            let (kind, compiler) = compiler(options)?;
            let read = |name: &str| {
                let file = options.need(name)?;
                let text = describe(Path::new(file), kind, &compiler).map_err(Failure::NoAction)?;
                let both = Code::of_source(&text).and_then(|code| Ok((code, Messages::parse(&text)?)));
                both.map_err(|e| Failure::NoAction(format!("{file}: {e}")))
            };
            let ((old_code, old), (new_code, new)) = (read("--from")?, read("--source")?);
            let changes = compare(std::slice::from_ref(&old_code), &new_code);
            Ok(Self { old, new, old_code, new_code, changes })
        }

        fn named(&self, wanted: State) -> impl Iterator<Item = String> + '_ {
            self.changes.actors.iter().filter(move |a| a.1 == wanted).map(|a| a.0.clone())
        }

        /// The steps in which the changed types can switch.
        fn plan(&self) -> Result<Plan, Failure> {
            let found = plan::plan(&self.old, &self.new, &self.named(State::Changed).collect());
            found.map_err(|why| Failure::Refused(Reply { code: 1, status: "NO_ORDER".into(), fields: vec![("reason".into(), why)] }))
        }

        fn warn(&self) {
            if self.changes.main == State::Changed {
                eprintln!("warning: code outside the actors differs too. The steps count on the old one, which processes keep until an ordinary release");
            }
        }
    }

    fn order(options: &Options) -> Result<Reply, Failure> {
        let versions = Versions::read(options)?;
        let plan = versions.plan()?;
        let mut fields: Vec<(String, String)> = Vec::new();
        for step in plan.steps {
            fields.push(("step".into(), step.actors.join(",")));
            fields.extend(step.no_canary.map(|why| ("no_canary".into(), why)));
        }
        fields.extend(plan.reasons.into_iter().map(|why| ("because".into(), why)));
        fields.extend(versions.named(State::Added).map(|name| ("added".into(), name)));
        fields.extend(versions.named(State::Removed).map(|name| ("removed".into(), name)));
        versions.warn();
        Ok(Reply { code: 0, status: "OK".into(), fields })
    }

    /// The compiler of programs with general actors.
    fn compiler(options: &Options) -> Result<(Kind, OsString), Failure> {
        match options.0.get("--compiler").map(String::as_str) {
            None | Some("atto-llvm") => Ok((Kind::Llvm, tool("ATTO_LLVM", "atto-llvm"))),
            Some("atto-cranelift") => Ok((Kind::Cranelift, tool("ATTO_CRANELIFT", "attoc-cranelift"))),
            Some("atto-java") => Ok((Kind::Java, tool("ATTO_JAVA", "atto-java"))),
            Some("atto-net") => Ok((Kind::Net, tool("ATTO_NET", "oresnet"))),
            Some(other) => Err(Failure::NoAction(format!("--compiler is atto-llvm, atto-cranelift, atto-java or atto-net, not '{other}'"))),
        }
    }

    /// `actor` is the type that the version is for. Only a Java image depends on it.
    fn build_source(options: &Options, out: &Path, actor: Option<&str>) -> Result<Built, Failure> {
        let (kind, compiler) = match options.0.get("--compiler").map(String::as_str) {
            None => (Kind::Contained, tool("ATTOLANG_LLVMC", "oreslang-llvmc")),
            Some(_) => compiler(options)?,
        };
        let tools = Toolchain { kind, compiler, clang: tool("CLANG", "clang") };
        let old = options.0.get("--upgrade-from").map(Path::new);
        build(Path::new(options.need("--source")?), out, actor, old, &tools).map_err(Failure::NoAction)
    }

    fn built_reply(built: &Built) -> Reply {
        let line = |key: &str, value: String| (key.to_string(), value);
        let mut fields = vec![
            line("image", built.image.display().to_string()),
            line("sha256", built.sha256.clone()),
        ];
        fields.extend(built.manifest.as_ref().map(|path| line("manifest", path.display().to_string())));
        Reply { code: 0, status: "OK".into(), fields }
    }

    /// The shares of a canary, in basis points.
    fn canary_steps(options: &Options) -> Result<Vec<u32>, Failure> {
        let steps: Option<Vec<u32>> = options.need("--steps")?.split(',').map(basis_points).collect();
        let rising = |s: &Vec<u32>| s[0] > 0 && s.windows(2).all(|w| w[0] < w[1]) && s.last() == Some(&10_000);
        steps
            .filter(|s| s.len() <= 16 && rising(s))
            .ok_or_else(|| Failure::NoAction("--steps needs up to 16 rising percentages that end in 100, such as 1,10,50,100".into()))
    }

    fn positive(options: &Options, name: &str) -> Result<u64, Failure> {
        match options.number(name)? {
            Some(n) if n > 0 && n <= u64::from(u32::MAX) => Ok(n),
            Some(_) => Err(Failure::NoAction(format!("{name} is out of range"))),
            None => Err(Failure::NoAction(format!("{name} is required"))),
        }
    }

    fn run(args: &[String]) -> Result<Reply, Failure> {
        let (verb, rest) = args.split_first().ok_or_else(|| Failure::NoAction("no command".into()))?;
        let options = Options::parse(verb, rest).map_err(Failure::NoAction)?;
        let out = options.0.get("--out").map(PathBuf::from);
        if verb == "build" {
            let actor = options.0.get("--cohort").map(String::as_str);
            if actor.is_some() && !options.java() {
                return Err(Failure::NoAction("'build' takes --cohort only with --compiler atto-java: other images have all actors".into()));
            }
            return Ok(built_reply(&build_source(&options, &out.unwrap_or_else(|| ".".into()), actor)?));
        }
        if verb == "changed" && options.0.contains_key("--from") {
            if !options.1.is_empty() || options.0.contains_key("--service") {
                return Err(Failure::NoAction("compare with --from, or with processes, not both".into()));
            }
            return changed(&options, None);
        }
        if verb == "plan" {
            return order(&options);
        }
        if verb == "keygen" {
            return keygen(&options);
        }
        if verb == "sign" {
            let key = signing_key(&options, "--key")?.ok_or_else(|| Failure::NoAction("--key is required".into()))?;
            return Ok(line("signature", key.sign(&digest(&options)?, options.need("--cohort")?)));
        }
        let from_source = options.0.contains_key("--source");
        if !from_source && ["--out", "--upgrade-from", "--compiler"].iter().any(|name| options.0.contains_key(*name)) {
            return Err(Failure::NoAction("--out, --upgrade-from and --compiler need --source".into()));
        }
        let key = Key::read(&options)?;
        let drain = drain_policy(&options)?;
        let signer = signing_key(&options, "--sign-with")?;
        if ["canary", "compare"].contains(&verb.as_str()) && !from_source {
            if let Some(name) = ["--key-argument", "--drain-policy", "--sign-with"].iter().find(|name| options.0.contains_key(**name)) {
                return Err(Failure::NoAction(format!("the version is already staged; give {name} to `stage`")));
            }
        }
        let change = match verb.as_str() {
            "stage" if from_source => {
                if options.0.contains_key("--image") || options.0.contains_key("--sha256") {
                    return Err(Failure::NoAction("give --source, or --image with --sha256".into()));
                }
                if options.0.contains_key("--signature") {
                    return Err(Failure::NoAction("--signature belongs to an image that exists; use --sign-with with --source".into()));
                }
                None
            }
            "stage" => {
                let sha256 = digest(&options)?;
                let image = options.need("--image")?;
                // The process has its own working directory.
                let image = std::fs::canonicalize(image).map_err(|e| Failure::NoAction(format!("{image}: {e}")))?;
                let signature = signature(&options, signer.as_ref(), &sha256)?;
                Some(Change::Stage { sha256, image, key_argument: 0, drain, signature }) // the key is set below, when the processes are known
            }
            "traffic" => {
                let bps = basis_points(options.need("--percent")?);
                let bps = bps.ok_or_else(|| Failure::NoAction("--percent needs 0 to 100, with at most two decimals".into()))?;
                Some(Change::Traffic { bps })
            }
            "canary" => {
                Some(Change::Canary {
                    steps_bps: canary_steps(&options)?,
                    samples: positive(&options, "--samples")?,
                    step_ms: positive(&options, "--step-timeout")? * 1000,
                    failures: options.number("--failures")?.unwrap_or(0).min(u64::from(u32::MAX)),
                    held: false, // set below, when the processes are known
                })
            }
            "compare" => Some(Change::Compare {
                receives: positive(&options, "--samples")?,
                every: if options.0.contains_key("--every") { positive(&options, "--every")? } else { 1 },
            }),
            "rollback" => Some(match options.number("--lose-changes")? {
                Some(lose) => Change::Restore { lose },
                None => Change::Traffic { bps: 0 },
            }),
            "promote" => Some(Change::Promote),
            "abort" => Some(Change::Abort),
            _ => None,
        };
        let timeout = options.number("--timeout")?.unwrap_or(30);
        if !(1..=3600).contains(&timeout) {
            return Err(Failure::NoAction("--timeout needs 1 to 3600 seconds".into()));
        }
        let timeout = Duration::from_secs(timeout);
        let Some(name) = options.0.get("--service") else {
            return act(verb, &options, change, key, out, options.1.clone(), timeout);
        };
        let (found, missed) = find_service(&options, name, timeout)?;
        if found.is_empty() || (!["rollback", "inspect"].contains(&verb.as_str()) && !missed.is_empty()) {
            return Err(Failure::NoAction(missed.join("; ")));
        }
        eprintln!("found {} of service '{name}'", count(found.len()));
        let result = act(verb, &options, change, key, out, found.clone(), timeout);
        for m in &missed {
            eprintln!("{}: {m}", if verb == "inspect" { "incomplete" } else { "not rolled back" });
        }
        if verb == "inspect" {
            return if missed.is_empty() { result } else { Err(Failure::Several(2)) };
        }
        let moves = ["stage", "traffic", "canary", "promote", "release"].contains(&verb.as_str());
        let done = matches!(result, Ok(_) | Err(Failure::Several(0)));
        let incomplete = !missed.is_empty() || (moves && done && started_since(&options, name, timeout, &found)?);
        if !(done && incomplete) {
            return result;
        }
        if let Ok(reply) = result {
            print(&reply);
        }
        Err(Failure::Several(4))
    }

    fn act(
        verb: &str,
        options: &Options,
        change: Option<Change>,
        key: Option<Key>,
        out: Option<PathBuf>,
        mut sockets: Vec<String>,
        timeout: Duration,
    ) -> Result<Reply, Failure> {
        let from_source = options.0.contains_key("--source");
        if sockets.is_empty() {
            sockets.push(std::env::var("ATTO_DEPLOY_SOCKET").map_err(|_| Failure::NoAction("--socket is required".into()))?);
        }
        let fleet = sockets.len() > 1;
        if fleet && verb == "canary" && options.0.contains_key("--wait") {
            return Err(Failure::NoAction("--wait takes one --socket: a canary in several processes needs this command".into()));
        }
        let clients: Vec<_> = sockets.iter().map(|s| (s.as_str(), Client::to(s, timeout))).collect();
        if verb == "changed" {
            return changed(options, Some(&clients));
        }
        if verb == "release" {
            return release::release(options, &clients, timeout);
        }
        // Kept until the process has loaded its own copy.
        let mut scratch = None;
        let mut change = change;
        if let Some(Change::Canary { held, .. }) = &mut change {
            *held = fleet;
        }
        let position = || match &key {
            None => Ok(0),
            Some(key) => key.position(&clients, options.need("--cohort")?),
        };
        // Before a build, which takes long.
        let resolved = position()?;
        if let Some(Change::Stage { key_argument, .. }) = &mut change {
            *key_argument = resolved;
        }
        if from_source {
            let actor = options.need("--cohort")?;
            same_platform(options, &clients)?;
            let out = match out {
                Some(out) => out,
                None => scratch.insert(Scratch::new()?).0.clone(),
            };
            let built = build_source(options, &out, Some(actor))?;
            eprintln!("built {}", built.sha256);
            // Another version may have been promoted during the build.
            let key_argument = position()?;
            let signature = signature(options, signing_key(options, "--sign-with")?.as_ref(), &built.sha256)?;
            let stage = Change::Stage { signature, sha256: built.sha256, image: built.image, key_argument, drain: drain_policy(options)? };
            if ["canary", "compare"].contains(&verb) {
                if fleet {
                    match several(&clients, options.need("--cohort")?, &stage) {
                        Err(Failure::Several(0)) => {}
                        other => return other,
                    }
                } else {
                    one(&clients[0].1, "stage", options, Some(&stage))?;
                }
                eprintln!("staged; if the {verb} does not start, `abort` drops the new version");
            } else {
                change = Some(stage);
            }
        }
        if let ("compare", Some(change)) = (verb, &change) {
            return comparison::compare(options, &clients, change);
        }
        let by_name = options.0.contains_key("--service");
        if options.0.contains_key("--summary") {
            return summarize(&clients);
        }
        if by_name && verb == "inspect" {
            return inspect_all(&clients);
        }
        if let [(socket, client)] = &clients[..] {
            if by_name {
                println!("process\t{socket}");
            }
            return one(client, verb, options, change.as_ref());
        }
        let Some(change) = change else {
            if verb == "inspect" {
                return inspect_all(&clients);
            }
            return Err(Failure::NoAction(format!("'{verb}' takes one --socket")));
        };
        if options.0.contains_key("--epoch") {
            return Err(Failure::NoAction("--epoch belongs to one process, so it takes one --socket".into()));
        }
        if matches!(change, Change::Canary { .. }) {
            return canary_together(&clients, options.need("--cohort")?, &change, false);
        }
        several(&clients, options.need("--cohort")?, &change)
    }

    /// One canary in several processes. Each of them counts its own evidence and
    /// waits after a step; this command releases the step when all have passed
    /// it. Without this command every process rolls back by itself.
    ///
    /// With `settled`, as in a release, the last step also needs every actor to have changed, in all
    /// processes. An actor that is still busy with old work does not fail a canary, but
    /// after the promotion it could no longer be taken back.
    fn canary_together(clients: &Clients, cohort: &str, change: &Change, settled: bool) -> Result<Reply, Failure> {
        let Change::Canary { steps_bps, step_ms, failures, .. } = change else { unreachable!("the caller checked") };
        let named = |socket: &str, e: Failure| match e {
            Failure::NoAction(m) => Failure::NoAction(format!("{socket}: {m}")),
            other => other,
        };
        let mut views = Vec::new();
        for ((socket, _), seen) in clients.iter().zip(at_once(clients, Client::inspect)) {
            let reply = seen.map_err(Failure::from).and_then(accept).map_err(|e| named(socket, e))?;
            if reply.get("held_canary") != Some("1") {
                return Err(Failure::NoAction(format!("{socket}: this process cannot take part in a canary with others; build it with a newer runtime")));
            }
            views.push(View::read(&reply, cohort).map_err(|m| Failure::NoAction(format!("{socket}: {m}")))?);
        }
        plan(change, &views).map_err(Failure::NoAction)?;
        eprintln!("if this command stops, every process takes the new version back within {} seconds", step_ms.div_ceil(1000));
        let epochs: BTreeMap<_, _> = clients.iter().zip(&views).map(|((socket, _), v)| (*socket, v.epoch)).collect();
        let started = at_once_named(clients, |socket, client| apply(client, cohort, epochs[socket], change));
        let mut why = None;
        for ((socket, _), result) in clients.iter().zip(started) {
            if let Err(e) = result {
                why.get_or_insert(format!("the canary did not start in {socket}: {}", say(&e)));
            }
        }
        let mut shown = String::new();
        let mut silent = 0;
        while why.is_none() {
            let (mut seen, mut lost) = (Vec::new(), None);
            let mut busy = Vec::new();
            for ((socket, _), answer) in clients.iter().zip(at_once(clients, Client::inspect)) {
                match answer {
                    Ok(reply) => match Progress::read(&reply, cohort) {
                        Some(progress) => {
                            if settled && progress.step as usize == steps_bps.len() {
                                busy.extend(release::unfinished(&reply, cohort).map(|m| format!("{socket}: {m}")));
                            }
                            seen.push(progress);
                        }
                        None => why = Some(format!("{socket} has no canary any more")),
                    },
                    Err(e) => lost = Some(format!("{socket} does not answer: {e}")),
                }
            }
            if why.is_some() {
                break;
            }
            if let Some(m) = lost {
                silent += 1;
                if silent == 3 {
                    why = Some(m);
                }
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
            silent = 0;
            let passed = seen.iter().filter(|p| p.waiting || p.promoted()).count();
            let mut now = format!("step {}, passed in {passed} of {} processes", seen.iter().map(|p| p.step).min().unwrap_or(0), seen.len());
            if passed == seen.len() && !busy.is_empty() {
                now += &format!("; waiting: {}", busy.join("; "));
            }
            if now != shown {
                eprintln!("{now}");
                shown = now;
            }
            match next(&seen, *failures) {
                Next::Promoted => break,
                Next::Stop(m) => why = Some(m),
                // A process that waits too long rolls back by itself.
                Next::Release(_) if !busy.is_empty() => std::thread::sleep(Duration::from_millis(200)),
                Next::Release(which) => {
                    let wanted: BTreeMap<_, _> = clients.iter().zip(&seen).zip(which).filter(|(_, go)| *go).map(|((c, p), _)| (c.0, p.epoch)).collect();
                    // Whatever goes wrong here shows in the next round.
                    at_once_named(clients, |socket, client| wanted.get(socket).map(|epoch| release(client, cohort, *epoch)));
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
        }
        if let Some(why) = &why {
            eprintln!("{why}; taking the new version back everywhere");
            at_once(clients, |client| match client.inspect().ok().as_ref().and_then(|r| Progress::read(r, cohort)) {
                Some(p) if !p.over() => drop(apply(client, cohort, p.epoch, &Change::CancelCanary)),
                _ => {}
            });
        }
        summary(clients, cohort, settled)
    }

    /// A release needs no line on the screen and no resending.
    fn release(client: &Client, cohort: &str, epoch: u64) {
        if let Ok(Ok(id)) = client.issue(cohort) {
            let _ = client.change(cohort, id, epoch, &Change::ContinueCanary, 0);
        }
    }

    /// How a canary ended in each process, once it has ended. With `brief`, a process
    /// that promoted the version is not described.
    fn summary(clients: &Clients, cohort: &str, brief: bool) -> Result<Reply, Failure> {
        let ended = |client: &Client| {
            for _ in 0..50 {
                match client.inspect() {
                    Ok(reply) if Progress::read(&reply, cohort).is_none_or(|p| p.over()) => return Some(reply),
                    Ok(_) => std::thread::sleep(Duration::from_millis(200)),
                    Err(_) => std::thread::sleep(Duration::from_secs(1)),
                }
            }
            None
        };
        let (mut promoted, mut unknown) = (0, 0);
        for ((socket, _), reply) in clients.iter().zip(at_once(clients, ended)) {
            println!("process\t{socket}");
            let Some(reply) = reply else {
                println!("outcome\tunknown");
                unknown += 1;
                continue;
            };
            let phase = Progress::read(&reply, cohort).map_or("none".to_string(), |p| p.phase);
            println!("outcome\t{phase}");
            promoted += usize::from(phase == "promoted");
            let reply = Reply { fields: reply.cohort(cohort).unwrap_or_default().to_vec(), ..reply };
            if !brief || phase != "promoted" {
                print(&reply);
            }
            if phase == "promoted" {
                warn_once(socket, &reply);
            }
        }
        eprintln!("{promoted} of {} processes promoted the new version", clients.len());
        if promoted > 0 && promoted < clients.len() {
            eprintln!("they run different versions now; deploy one of the two again where it is missing");
        }
        Err(Failure::Several(match promoted {
            n if n == clients.len() => 0,
            _ if unknown > 0 => 3,
            0 => 1,
            _ => 4,
        }))
    }

    fn refusal(reply: &Reply) -> String {
        match reply.get("reason") {
            Some(why) => format!("{} ({why})", reply.status),
            None => reply.status.clone(),
        }
    }

    fn say(e: &Failure) -> String {
        match e {
            Failure::NoAction(m) | Failure::Unknown(m) => m.clone(),
            Failure::Refused(reply) => refusal(reply),
            Failure::Several(_) => unreachable!("one process gives one result"),
        }
    }

    /// The compiler builds for this machine only, unless it is Java or .NET.
    fn same_platform(options: &Options, clients: &Clients) -> Result<(), Failure> {
        if options.portable() {
            return Ok(());
        }
        let here = std::process::Command::new("uname").arg("-sm").output();
        let here = here.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        for ((socket, _), there) in clients.iter().zip(at_once(clients, Client::platform)) {
            if let Some(there) = there?.filter(|there| *there != here) {
                return Err(Failure::NoAction(format!(
                    "{socket} runs on {there} and this machine is {here}; build the version on {there} and use --image"
                )));
            }
        }
        Ok(())
    }

    /// Ask all processes at once; the answers keep their order.
    fn at_once<T: Send>(clients: &Clients, ask: impl Fn(&Client) -> T + Sync) -> Vec<T> {
        at_once_named(clients, |_, client| ask(client))
    }

    fn at_once_named<T: Send>(clients: &Clients, ask: impl Fn(&str, &Client) -> T + Sync) -> Vec<T> {
        std::thread::scope(|scope| {
            let ask = &ask;
            let running: Vec<_> = clients.iter().map(|(socket, client)| scope.spawn(move || ask(socket, client))).collect();
            running.into_iter().map(|r| r.join().expect("a request thread panicked")).collect()
        })
    }

    fn one(client: &Client, verb: &str, options: &Options, change: Option<&Change>) -> Result<Reply, Failure> {
        if verb == "inspect" {
            return accept(client.inspect()?);
        }
        let cohort = options.need("--cohort")?;
        let Some(change) = change else {
            let id: OperationId = options.need("--operation")?.parse().map_err(Failure::NoAction)?;
            return accept(client.receipt(cohort, id)?);
        };
        let given = options.number("--epoch")?;
        let mut epoch = given;
        let mut change = change.clone();
        if given.is_none() || is_rollback(&change) || matches!(change, Change::Stage { .. }) {
            let seen = view(client, cohort)?;
            if is_rollback(&change) && seen.canary && given.is_none_or(|g| g == seen.epoch) {
                return apply(client, cohort, seen.epoch, &Change::CancelCanary);
            }
            if let Some(why) = seen.refuses(&change) {
                return Err(Failure::NoAction(why));
            }
            change = fit(&change, &seen, "this process");
            epoch = given.or(Some(seen.epoch));
        }
        let started = apply(client, cohort, epoch.expect("set above"), &change)?;
        match (&change, options.number("--wait")?) {
            (Change::Canary { .. }, Some(0)) => Ok(started),
            (Change::Canary { .. }, limit) => watch(client, cohort, limit.map(Duration::from_secs)),
            _ => Ok(started),
        }
    }

    /// Follow a canary to its end. The process runs it; this only looks.
    fn watch(client: &Client, cohort: &str, limit: Option<Duration>) -> Result<Reply, Failure> {
        eprintln!("the canary runs in the process and goes on if this command stops; `rollback` ends it");
        let start = std::time::Instant::now();
        let (mut shown, mut silent) = (String::new(), 0);
        let lost = |why: &str| Failure::Unknown(format!("{why}. Check: atto-deploy inspect"));
        loop {
            let reply = match client.inspect() {
                Ok(reply) if reply.ok() => reply,
                Ok(reply) => return Err(Failure::Refused(reply)),
                Err(e) if silent == 3 => return Err(lost(&format!("lost the process during the canary: {e}"))),
                Err(_) => {
                    silent += 1;
                    std::thread::sleep(Duration::from_secs(1));
                    continue;
                }
            };
            silent = 0;
            let fields = reply.cohort(cohort).ok_or_else(|| lost("the cohort is gone"))?.to_vec();
            let reply = Reply { fields, ..reply };
            let get = |key| reply.get(key).unwrap_or("?");
            let members = reply.get("member_kind").unwrap_or("actor");
            let now = format!("step {}, {} of {} {members}s", get("canary_step"), get("on_candidate"), get("members"));
            match reply.get("canary") {
                Some("running" | "rolling-back") if now != shown => {
                    eprintln!("{now}");
                    shown = now;
                }
                Some("running" | "rolling-back") => {}
                Some("promoted") => {
                    if let Some(warning) = restart_warning(&reply) {
                        eprintln!("{warning}");
                    }
                    return Ok(reply);
                }
                Some(end) => {
                    eprintln!("{end} in step {}: {} failures, {} good messages", get("canary_step"), get("canary_failures"), get("canary_samples"));
                    let status = format!("CANARY_{}", end.to_uppercase().replace('-', "_"));
                    return Err(Failure::Refused(Reply { status, ..reply }));
                }
                None => return Err(lost("someone else has staged another version since")),
            }
            if limit.is_some_and(|l| start.elapsed() >= l) {
                return Err(lost("the canary is still running"));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn apply(client: &Client, cohort: &str, epoch: u64, change: &Change) -> Result<Reply, Failure> {
        let id = client.issue(cohort)?.map_err(Failure::Refused)?;
        // Printed before the change, so it is known even if this process dies.
        eprintln!("operation {id}");
        match client.change(cohort, id, epoch, change, RESENDS) {
            Ok(reply) => accept(reply),
            Err(Error::NotSent(m)) => Err(Failure::NoAction(m)),
            Err(e) => Err(Failure::Unknown(format!(
                "{e}. The change may have run. Check: atto-deploy receipt --cohort {cohort} --operation {id}"
            ))),
        }
    }

    fn view(client: &Client, cohort: &str) -> Result<View, Failure> {
        View::read(&accept(client.inspect()?)?, cohort).map_err(Failure::NoAction)
    }

    type Clients<'a> = [(&'a str, Client)];

    /// Processes that do not answer are left out of the counts and named on stderr.
    fn summarize(clients: &Clients) -> Result<Reply, Failure> {
        let mut found = Vec::new();
        for ((socket, _), answer) in clients.iter().zip(at_once(clients, |client| accept(client.inspect()?))) {
            match answer {
                Ok(reply) => found.push((*socket, reply)),
                Err(Failure::Refused(reply)) => eprintln!("{socket}: {}", reply.status),
                Err(Failure::NoAction(m) | Failure::Unknown(m)) => eprintln!("{socket}: {m}"),
                Err(Failure::Several(_)) => unreachable!("one process was asked"),
            }
        }
        print!("{}", versions(&found.iter().map(|(socket, reply)| (*socket, reply)).collect::<Vec<_>>()));
        Err(Failure::Several(if found.len() < clients.len() { 2 } else { 0 }))
    }

    fn inspect_all(clients: &Clients) -> Result<Reply, Failure> {
        let mut missing = false;
        for ((socket, _), answer) in clients.iter().zip(at_once(clients, Client::inspect)) {
            println!("process\t{socket}");
            match answer {
                Ok(reply) => print(&reply),
                Err(e) => {
                    println!("outcome\tunreachable");
                    eprintln!("{socket}: {e}");
                    missing = true;
                }
            }
        }
        Err(Failure::Several(if missing { 2 } else { 0 }))
    }

    /// Prints one process's result. True if it now has the change.
    fn report(socket: &str, result: &Result<Option<Reply>, Failure>) -> bool {
        println!("process\t{socket}");
        match result {
            Ok(None) => println!("outcome\talready"),
            Ok(Some(reply)) => {
                println!("outcome\tdone");
                print(reply);
            }
            Err(Failure::Refused(reply)) => {
                println!("outcome\trefused");
                print(reply);
            }
            Err(Failure::Unknown(m)) => {
                println!("outcome\tunknown");
                eprintln!("{socket}: {m} --socket {socket}");
            }
            Err(Failure::NoAction(m)) => {
                println!("outcome\tnot changed");
                eprintln!("{socket}: {m}");
            }
            Err(Failure::Several(_)) => unreachable!("one process gives one result"),
        }
        result.is_ok()
    }

    fn several(clients: &Clients, cohort: &str, change: &Change) -> Result<Reply, Failure> {
        change_all(clients, cohort, change, false)
    }

    /// With `brief`, a process that has the change is not described.
    fn change_all(clients: &Clients, cohort: &str, change: &Change, brief: bool) -> Result<Reply, Failure> {
        let results = if is_rollback(change) {
            // At once, so that a process that hangs delays only itself.
            at_once(clients, |client| {
                let seen = view(client, cohort)?;
                match plan(change, std::slice::from_ref(&seen)).map_err(Failure::NoAction)?[0] {
                    Step::Already => Ok(None),
                    Step::Run if seen.canary => apply(client, cohort, seen.epoch, &Change::CancelCanary).map(Some),
                    Step::Run => apply(client, cohort, seen.epoch, change).map(Some),
                }
            })
        } else {
            let mut views = Vec::new();
            for ((socket, _), seen) in clients.iter().zip(at_once(clients, |client| view(client, cohort))) {
                views.push(seen.map_err(|e| match e {
                    Failure::NoAction(m) => Failure::NoAction(format!("{socket}: {m}")),
                    other => other,
                })?);
            }
            let steps = plan(change, &views).map_err(Failure::NoAction)?;
            let mut results = Vec::new();
            for (((socket, client), seen), step) in clients.iter().zip(&views).zip(steps) {
                results.push(match step {
                    Step::Already => Ok(None),
                    Step::Run => apply(client, cohort, seen.epoch, &fit(change, seen, socket)).map(Some),
                });
                if results.last().is_some_and(Result::is_err) {
                    break;
                }
            }
            results
        };
        let mut have = 0;
        for ((socket, _), result) in clients.iter().zip(&results) {
            if let (true, Ok(reply)) = (brief, result) {
                have += 1;
                if let (Change::Promote, Some(reply)) = (change, reply) {
                    warn_once(socket, reply);
                }
                continue;
            }
            have += usize::from(report(socket, result));
        }
        for (socket, _) in &clients[results.len()..] {
            println!("process\t{socket}\noutcome\tnot tried");
        }
        if !brief || have < clients.len() {
            eprintln!("{have} of {} processes have the change", clients.len());
        }
        let unknown = results.iter().any(|r| matches!(r, Err(Failure::Unknown(_))));
        let refused = results.iter().any(|r| matches!(r, Err(Failure::Refused(_))));
        Err(Failure::Several(match have {
            n if n == clients.len() => 0,
            _ if unknown => 3,
            0 if refused => 1,
            0 => 2,
            _ => 4,
        }))
    }

    #[cfg(test)]
    mod tests {
        use super::{basis_points, restart_warning};
        use atto_deploy_core::control::Reply;

        #[test]
        fn a_promotion_that_a_restart_would_lose_gives_a_warning() {
            let warning = |fields: &str| {
                let text = format!("atto-deploy-control/1\t0\tOK\nkind\tpromote\n{fields}end\n");
                restart_warning(&Reply::parse(&text).unwrap())
            };
            assert_eq!(warning("stable\tb\nafter_restart\tb\n"), None);
            assert_eq!(warning(""), None); // an older process does not say
            assert!(warning("stable\tb\nafter_restart\thost\n").unwrap().ends_with("the version it was built with"));
            assert!(warning("stable\tb\nafter_restart\ta\n").unwrap().ends_with("would run a"));
        }

        #[test]
        fn percentages_are_exact() {
            for (text, bps) in [("0", 0), ("1", 100), ("0.01", 1), ("0.5", 50), ("12.34", 1234), ("100", 10_000), ("100.00", 10_000)] {
                assert_eq!(basis_points(text), Some(bps), "{text}");
            }
            for text in ["", ".", "1.", ".5", "-1", "+1", "100.01", "101", "0.001", "1e2", "NaN", "1%"] {
                assert_eq!(basis_points(text), None, "{text}");
            }
        }
    }
}
