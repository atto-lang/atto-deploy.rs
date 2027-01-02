//! One request per connection over a Unix socket, with safe resending.

use crate::ssh::{self, Session};
use std::fmt;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PROTOCOL: &str = "atto-deploy-control/1";
const MAX_REPLY: u64 = 1 << 20;
/// The largest request the endpoint reads, including the newline.
const MAX_REQUEST: usize = 4096;

/// An operation ID issued by the process. It names one change, once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperationId {
    pub namespace: u64,
    pub sequence: u64,
}

impl fmt::Display for OperationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.namespace, self.sequence)
    }
}

impl FromStr for OperationId {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        s.split_once(':')
            .and_then(|(n, q)| Some(Self { namespace: n.parse().ok()?, sequence: q.parse().ok()? }))
            .ok_or_else(|| format!("'{s}' is not an operation ID (expected NAMESPACE:SEQUENCE)"))
    }
}

#[derive(Debug)]
pub enum Error {
    /// The request never reached the process, so nothing changed.
    NotSent(String),
    /// The request may have run, and no reply says so.
    NoReply(String),
    /// The reply does not follow the protocol.
    BadReply(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSent(m) => write!(f, "nothing was sent: {m}"),
            Self::NoReply(m) => write!(f, "no reply: {m}"),
            Self::BadReply(m) => write!(f, "unexpected reply: {m}"),
        }
    }
}

/// A parsed reply: the status and its `key<TAB>value` lines in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub code: u32,
    pub status: String,
    pub fields: Vec<(String, String)>,
}

impl Reply {
    pub fn ok(&self) -> bool {
        self.code == 0
    }

    /// The first value of `key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// The fields of one cohort of an `inspect` reply.
    pub fn cohort(&self, name: &str) -> Option<&[(String, String)]> {
        let start = self.fields.iter().position(|(k, v)| k == "cohort" && v == name)?;
        let rest = &self.fields[start + 1..];
        let end = rest.iter().position(|(k, _)| k == "cohort").unwrap_or(rest.len());
        Some(&rest[..end])
    }

    pub fn parse(text: &str) -> Result<Self, Error> {
        let bad = |m: &str| Error::BadReply(m.to_string());
        let body = text.strip_suffix("end\n").ok_or_else(|| bad("it was cut short"))?;
        let mut lines = body.lines();
        let head: Vec<&str> = lines.next().unwrap_or_default().split('\t').collect();
        let [PROTOCOL, code, status] = head[..] else {
            return Err(bad("it does not speak atto-deploy-control/1"));
        };
        let code = code.parse().map_err(|_| bad("the status is not a number"))?;
        let fields = lines
            .map(|l| l.split_once('\t').map(|(k, v)| (k.to_string(), v.to_string())))
            .collect::<Option<_>>()
            .ok_or_else(|| bad("a line has no value"))?;
        Ok(Self { code, status: status.to_string(), fields })
    }
}

/// What happens to an actor whose old receives or old mail do not end in time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrainPolicy {
    /// As the process was started.
    #[default]
    Process,
    /// It keeps its old code.
    RollBack,
    /// It gives them up, and then changes.
    Cancel,
}

impl DrainPolicy {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "roll-back" => Some(Self::RollBack),
            "cancel" => Some(Self::Cancel),
            _ => None,
        }
    }
}

/// A change to one cohort.
#[derive(Clone, Debug)]
pub enum Change {
    /// `key_argument` names the constructor argument, counted from 1, that
    /// decides which actors try the version: actors with equal values move
    /// together. 0: each actor is chosen by itself.
    /// `signature` is for processes that take only signed images.
    Stage { sha256: String, image: PathBuf, key_argument: u64, drain: DrainPolicy, signature: Option<String> },
    Traffic { bps: u32 },
    Promote,
    Abort,
    /// The process raises traffic through `steps_bps` by itself, and promotes
    /// or rolls back. Each step needs `samples` good messages within `step_ms`.
    /// With `held` it waits for `ContinueCanary` after each step, and rolls back
    /// if that does not come within `step_ms`.
    Canary { steps_bps: Vec<u32>, samples: u64, step_ms: u64, failures: u64, held: bool },
    /// Let a held canary go on from the step that has the given epoch.
    ContinueCanary,
    /// Stop the running canary and drop its version.
    CancelCanary,
    /// Run the staged version on copies of `receives` messages, one in `every`, and
    /// count how often it behaves differently. No actor changes.
    Compare { receives: u64, every: u64 },
    /// Every actor goes back to the current version, and to exactly the state that it
    /// had before the upgrade. If one of them would lose more than `lose` changes that
    /// it has made since, none goes back.
    Restore { lose: u64 },
}

impl Change {
    /// `uploaded` is where the process finds the image, if not at its own path.
    fn line(&self, cohort: &str, id: OperationId, epoch: u64, uploaded: Option<&Path>) -> Result<String, Error> {
        let (verb, rest) = match self {
            Self::Stage { sha256, image, key_argument, drain, signature } => {
                let image = uploaded.unwrap_or(image);
                let image = image.to_str().ok_or_else(|| Error::NotSent("the image path is not UTF-8".into()))?;
                // The path must not pass for another field.
                if image.contains('\t') {
                    return Err(Error::NotSent("the image path contains a tab".into()));
                }
                let key = if *key_argument > 0 { format!("\targument:{key_argument}") } else { String::new() };
                let drain = match drain {
                    DrainPolicy::Process => "",
                    DrainPolicy::RollBack => "\tdrain:roll-back",
                    DrainPolicy::Cancel => "\tdrain:cancel",
                };
                let signature = signature.as_ref().map(|s| format!("\tsignature:{s}")).unwrap_or_default();
                ("stage", format!("\t{sha256}\t{image}{key}{drain}{signature}"))
            }
            Self::Traffic { bps } => ("traffic", format!("\t{bps}")),
            Self::Promote => ("promote", String::new()),
            Self::Abort => ("abort", String::new()),
            Self::Canary { steps_bps, samples, step_ms, failures, held } => {
                let steps: Vec<_> = steps_bps.iter().map(u32::to_string).collect();
                ("canary-start", format!("\t{}\t{samples},{step_ms},{failures}{}", steps.join(","), if *held { ",held" } else { "" }))
            }
            Self::ContinueCanary => ("canary-continue", String::new()),
            Self::Compare { receives, every } => ("compare", format!("\t{receives}\t{every}")),
            Self::Restore { lose } => ("restore", format!("\t{lose}")),
            // It always applies, so it carries no epoch.
            Self::CancelCanary => return Ok(format!("canary-cancel\t{cohort}\t{}\t{}", id.namespace, id.sequence)),
        };
        Ok(format!("{verb}\t{cohort}\t{}\t{}\t{epoch}{rest}", id.namespace, id.sequence))
    }
}

/// The other machine of a client. Logged in at the first request, and again if
/// the connection was lost.
struct Remote {
    host: String,
    path: String,
    session: Mutex<Option<Arc<Session>>>,
}

pub struct Client {
    socket: PathBuf,
    remote: Option<Remote>,
    timeout: Duration,
}

impl Client {
    pub fn new(socket: impl AsRef<Path>, timeout: Duration) -> Self {
        Self { socket: socket.as_ref().to_path_buf(), remote: None, timeout }
    }

    /// `target` is a socket on this machine, or `HOST:/path` on another.
    pub fn to(target: &str, timeout: Duration) -> Self {
        let remote = ssh::split(target).map(|(host, path)| Remote {
            host: host.to_string(),
            path: path.to_string(),
            session: Mutex::new(None),
        });
        Self { remote, ..Self::new(target, timeout) }
    }

    fn session(&self) -> Result<Option<Arc<Session>>, Error> {
        let Some(remote) = &self.remote else { return Ok(None) };
        let mut current = remote.session.lock().unwrap();
        if !current.as_ref().is_some_and(|s| s.alive()) {
            *current = None;
            let opened = Session::open(&remote.host, &remote.path, self.timeout);
            *current = Some(Arc::new(opened.map_err(|m| Error::NotSent(format!("{}: {m}", remote.host)))?));
        }
        Ok(current.clone())
    }

    /// `uname -sm` of the other machine, or `None` for a process on this one.
    pub fn platform(&self) -> Result<Option<String>, Error> {
        Ok(self.session()?.map(|s| s.platform.clone()))
    }

    fn call(&self, request: &str) -> Result<Reply, Error> {
        let line = format!("{PROTOCOL}\t{request}\n");
        let tabs = |s: &str| s.matches('\t').count();
        if line.len() > MAX_REQUEST || line.matches('\n').count() != 1 || line.contains('\0') || tabs(&line) > 10 {
            return Err(Error::NotSent("an argument is too long or contains a tab, newline or NUL".into()));
        }
        let not_sent = |e: std::io::Error| Error::NotSent(format!("{}: {e}", self.socket.display()));
        let session = self.session()?;
        let socket = session.map_or_else(|| self.socket.clone(), |s| s.socket());
        // Through ssh this succeeds even if nobody listens at the other end. The
        // missing reply then counts as "may have run", which is the safe side.
        let mut stream = UnixStream::connect(socket).map_err(not_sent)?;
        stream.set_read_timeout(Some(self.timeout)).map_err(not_sent)?;
        stream.set_write_timeout(Some(self.timeout)).map_err(not_sent)?;
        // From here on the process may have read the request.
        let no_reply = |e: std::io::Error| Error::NoReply(e.to_string());
        stream.write_all(line.as_bytes()).map_err(no_reply)?;
        let mut text = String::new();
        stream.take(MAX_REPLY).read_to_string(&mut text).map_err(no_reply)?;
        if !text.ends_with("end\n") {
            return Err(Error::NoReply("the connection closed early".into()));
        }
        Reply::parse(&text)
    }

    pub fn inspect(&self) -> Result<Reply, Error> {
        self.call("inspect")
    }

    pub fn issue(&self, cohort: &str) -> Result<Result<OperationId, Reply>, Error> {
        let reply = self.call(&format!("issue\t{cohort}"))?;
        if !reply.ok() {
            return Ok(Err(reply));
        }
        let id = reply.get("operation").unwrap_or_default().parse().map_err(Error::BadReply)?;
        Ok(Ok(id))
    }

    pub fn receipt(&self, cohort: &str, id: OperationId) -> Result<Reply, Error> {
        self.call(&format!("receipt\t{cohort}\t{}\t{}", id.namespace, id.sequence))
    }

    /// Send one change. If the reply is lost, send the identical request again
    /// under the same ID: the process runs it at most once and answers with the
    /// first result.
    pub fn change(
        &self,
        cohort: &str,
        id: OperationId,
        epoch: u64,
        change: &Change,
        resends: u32,
    ) -> Result<Reply, Error> {
        // Held until the end: the uploaded file goes away with its session.
        let session = self.session()?;
        let uploaded = match (&session, change) {
            (Some(s), Change::Stage { image, .. }) => Some(s.upload(image).map_err(Error::NotSent)?),
            _ => None,
        };
        let line = change.line(cohort, id, epoch, uploaded.as_deref())?;
        let mut maybe_ran = None;
        for _ in 0..=resends {
            match self.call(&line) {
                Err(Error::NoReply(m)) => maybe_ran = Some(m),
                // An earlier attempt may have run, so "not sent" no longer
                // means that nothing changed.
                Err(Error::NotSent(m)) if maybe_ran.is_some() => maybe_ran = Some(m),
                other => return other,
            }
        }
        Err(Error::NoReply(maybe_ran.unwrap_or_default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::UnixListener;
    use std::thread;

    const OK: &str = "atto-deploy-control/1\t0\tOK\nran\t1\nend\n";
    const ID: OperationId = OperationId { namespace: 9, sequence: 4 };

    /// Serve one connection per entry; `None` reads the request and hangs up.
    fn serve(name: &str, replies: Vec<Option<&'static str>>) -> (PathBuf, thread::JoinHandle<Vec<String>>) {
        let path = std::env::temp_dir().join(format!("atto-deploy-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let socket = path.clone();
        let seen = thread::spawn(move || {
            let seen = replies
                .into_iter()
                .map(|reply| {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut line = String::new();
                    BufReader::new(stream.try_clone().unwrap()).read_line(&mut line).unwrap();
                    if let Some(reply) = reply {
                        stream.write_all(reply.as_bytes()).unwrap();
                    }
                    line
                })
                .collect();
            std::fs::remove_file(&path).unwrap();
            seen
        });
        (socket, seen)
    }

    #[test]
    fn resends_the_identical_request_after_a_lost_or_cut_reply() {
        let cut = "atto-deploy-control/1\t0\tOK\nran\t1\n";
        let (socket, seen) = serve("lost", vec![None, Some(cut), Some(OK)]);
        let client = Client::new(&socket, Duration::from_secs(5));
        let reply = client.change("counter", ID, 7, &Change::Traffic { bps: 100 }, 3).unwrap();
        assert!(reply.ok());
        let seen = seen.join().unwrap();
        assert_eq!(seen[0], "atto-deploy-control/1\ttraffic\tcounter\t9\t4\t7\t100\n");
        assert!(seen.iter().all(|line| *line == seen[0]));
    }

    #[test]
    fn a_process_that_dies_after_the_first_send_is_not_reported_as_unchanged() {
        let (socket, seen) = serve("died", vec![None]);
        let client = Client::new(&socket, Duration::from_secs(5));
        let result = client.change("counter", ID, 7, &Change::Promote, 3);
        assert!(matches!(result, Err(Error::NoReply(_))));
        seen.join().unwrap();
    }

    #[test]
    fn a_missing_process_means_nothing_was_sent() {
        let client = Client::new("/nonexistent/atto.sock", Duration::from_secs(1));
        assert!(matches!(client.change("c", ID, 1, &Change::Abort, 3), Err(Error::NotSent(_))));
    }

    #[test]
    fn canary_requests_match_the_wire_format() {
        let start = |held| Change::Canary { steps_bps: vec![100, 10_000], samples: 20, step_ms: 60_000, failures: 0, held };
        assert_eq!(start(false).line("c", ID, 7, None).unwrap(), "canary-start\tc\t9\t4\t7\t100,10000\t20,60000,0");
        assert_eq!(start(true).line("c", ID, 7, None).unwrap(), "canary-start\tc\t9\t4\t7\t100,10000\t20,60000,0,held");
        assert_eq!(Change::ContinueCanary.line("c", ID, 7, None).unwrap(), "canary-continue\tc\t9\t4\t7");
        assert_eq!(Change::Compare { receives: 50, every: 10 }.line("c", ID, 7, None).unwrap(), "compare\tc\t9\t4\t7\t50\t10");
        assert_eq!(Change::CancelCanary.line("c", ID, 7, None).unwrap(), "canary-cancel\tc\t9\t4");
    }

    #[test]
    fn stage_requests_match_the_wire_format() {
        let stage = |key_argument, drain| Change::Stage { sha256: "ab".into(), image: "/i".into(), key_argument, drain, signature: None };
        for (change, options) in [
            (stage(0, DrainPolicy::Process), ""),
            (stage(2, DrainPolicy::Process), "\targument:2"),
            (stage(0, DrainPolicy::RollBack), "\tdrain:roll-back"),
            (stage(2, DrainPolicy::Cancel), "\targument:2\tdrain:cancel"),
        ] {
            assert_eq!(change.line("c", ID, 7, None).unwrap(), format!("stage\tc\t9\t4\t7\tab\t/i{options}"));
        }
    }

    #[test]
    fn the_longest_request_is_sent() {
        let (socket, seen) = serve("longest", vec![Some(OK)]);
        let change = Change::Stage { sha256: "ab".into(), image: "/i".into(), key_argument: 2, drain: DrainPolicy::Cancel, signature: Some("cd".into()) };
        assert!(Client::new(&socket, Duration::from_secs(5)).change("c", ID, 7, &change, 0).unwrap().ok());
        assert_eq!(seen.join().unwrap(), ["atto-deploy-control/1\tstage\tc\t9\t4\t7\tab\t/i\targument:2\tdrain:cancel\tsignature:cd\n"]);
    }

    #[test]
    fn arguments_cannot_add_fields_or_lines() {
        let client = Client::new("/nonexistent/atto.sock", Duration::from_secs(1));
        for image in ["/a\tb", "/a\nb", "/a\0b"] {
            let change = Change::Stage { sha256: "0".repeat(64), image: image.into(), key_argument: 0, drain: DrainPolicy::Process, signature: None };
            let Err(Error::NotSent(m)) = client.change("c", ID, 1, &change, 0) else { panic!("{image:?}") };
            assert!(m.contains("tab"), "{m}");
        }
    }

    #[test]
    fn splits_inspect_by_cohort() {
        let text = "atto-deploy-control/1\t0\tOK\npid\t5\ncohort\ta\nepoch\t1\ncohort\tb\nepoch\t2\nend\n";
        let reply = Reply::parse(text).unwrap();
        assert_eq!(reply.cohort("a").unwrap(), [("epoch".to_string(), "1".to_string())]);
        assert_eq!(reply.cohort("b").unwrap(), [("epoch".to_string(), "2".to_string())]);
        assert!(reply.cohort("c").is_none());
        assert!(matches!(Reply::parse("HTTP/1.1 200\nend\n"), Err(Error::BadReply(_))));
    }
}
