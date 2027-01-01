//! Reach a process on another machine through an SSH login on it.
//!
//! One `ssh` child forwards a local socket to the process's control socket and
//! runs a small shell loop that stores uploaded images. Nothing is installed on
//! the other machine and nothing listens on its network. The loop ends, and
//! removes what was uploaded, when its input closes, so also if we are killed.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const READY: &str = "atto-deploy-session\t";
/// Fixed text: nothing from the caller is ever put into a remote shell command.
const REMOTE: &str = r#"sh -c 'umask 077; d=$(mktemp -d "${TMPDIR:-/tmp}/atto-deploy.XXXXXX"); printf "atto-deploy-session\t%s\t%s\n" "$(uname -sm)" "$d"
while [ -n "$d" ] && read -r n; do head -c "$n" >"$d/image" && echo stored || break; done
if [ -n "$d" ]; then rm -f "$d/image"; rmdir "$d"; else cat >/dev/null; fi'"#;

/// Runs `"$@"` and then removes the forwarded socket and its directory `$0`, also
/// if we are interrupted or killed. ssh ends in those cases because its input
/// closes.
const LOCAL: &str = r#"trap "" INT HUP; "$@"; rm -f "$0/s"; rmdir "$0""#;

/// `HOST:/absolute/path`, where HOST is anything `ssh` accepts.
pub fn split(target: &str) -> Option<(&str, &str)> {
    let colon = target.find(":/")?;
    let (host, path) = (&target[..colon], &target[colon + 1..]);
    (!host.is_empty() && !host.contains('/')).then_some((host, path))
}

/// The program that logs in, for the shell that starts it or to be run itself.
fn program() -> std::ffi::OsString {
    std::env::var_os("ATTO_DEPLOY_SSH").unwrap_or_else(|| "ssh".into())
}

fn options(command: &mut Command, timeout: Duration) {
    command
        // Never wait for a password. An own connection, so that it ends with us.
        .args(["-T", "-o", "BatchMode=yes", "-o", "ControlMaster=no", "-o", "ControlPath=none"])
        .args(["-o", "ForwardAgent=no", "-o", "ForwardX11=no", "-o", "ExitOnForwardFailure=yes"])
        .args(["-o", "ServerAliveInterval=5", "-o", "ServerAliveCountMax=3"])
        .arg(format!("-oConnectTimeout={}", timeout.as_secs().max(1)));
}

/// An `ssh` that forwards nothing. The caller adds `--`, the host and a command.
pub(crate) fn command(timeout: Duration) -> Command {
    let mut ssh = Command::new(program());
    options(&mut ssh, timeout);
    ssh
}

pub struct Session {
    child: Mutex<Child>,
    pipe: Mutex<(Option<ChildStdin>, Receiver<String>)>,
    /// Private directory that holds our end of the forwarded socket.
    local: PathBuf,
    /// Where the other machine puts uploads. Empty if it has no room for them.
    remote: String,
    /// `uname -sm` of the other machine.
    pub platform: String,
}

impl Session {
    pub fn open(host: &str, path: &str, timeout: Duration) -> Result<Self, String> {
        // ssh gives these a meaning inside a forwarding.
        if path.contains([':', '%', '$', '\\']) || path.contains(char::is_control) {
            return Err("the socket path contains a character that ssh cannot forward".into());
        }
        let local = private_dir()?;
        let mut forward = local.join("s").into_os_string();
        forward.push(":");
        forward.push(path);
        let mut shell = Command::new("/bin/sh");
        shell.args(["-c", LOCAL]).args([local.as_os_str(), &program()]);
        options(&mut shell, timeout);
        let started = shell
            .arg("-L")
            .arg(forward)
            .args(["--", host, REMOTE])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn();
        let mut child = started.map_err(|e| {
            let _ = std::fs::remove_dir(&local);
            format!("cannot run /bin/sh: {e}")
        })?;
        let (stdin, stdout) = (child.stdin.take(), child.stdout.take().expect("piped"));
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        // From here on, dropping it ends the child.
        let mut session = Self {
            child: Mutex::new(child),
            pipe: Mutex::new((stdin, lines)),
            local,
            remote: String::new(),
            platform: String::new(),
        };
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            // A login script may print something first.
            let line = session.pipe.get_mut().unwrap().1.recv_timeout(left).map_err(|_| "ssh could not log in".to_string())?;
            if let Some((platform, dir)) = line.strip_prefix(READY).and_then(|l| l.split_once('\t')) {
                session.platform = platform.to_string();
                session.remote = dir.to_string();
                return Ok(session);
            }
        }
    }

    pub fn socket(&self) -> PathBuf {
        self.local.join("s")
    }

    pub fn alive(&self) -> bool {
        matches!(self.child.lock().unwrap().try_wait(), Ok(None))
    }

    /// Copy a file over. It is readable by the login user only and disappears
    /// with the session.
    pub fn upload(&self, file: &Path) -> Result<PathBuf, String> {
        let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        if self.remote.is_empty() {
            return Err("the other machine could not make a temporary directory".into());
        }
        let mut pipe = self.pipe.lock().unwrap();
        let Some(stdin) = &mut pipe.0 else { return Err("the session has ended".into()) };
        let sent = writeln!(stdin, "{}", bytes.len()).and_then(|()| stdin.write_all(&bytes)).and_then(|()| stdin.flush());
        // ssh gives up on a dead connection by itself, which ends this wait.
        match (sent, pipe.1.recv()) {
            (Ok(()), Ok(line)) if line == "stored" => Ok(Path::new(&self.remote).join("image")),
            _ => Err("the image could not be copied to the other machine".into()),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.pipe.get_mut().unwrap().0 = None;
        // An ssh that is still logging in ends by its own timeout, and the shell
        // around it cleans up then. Killing the shell would prevent that.
        let deadline = Instant::now() + Duration::from_secs(2);
        while self.alive() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn private_dir() -> Result<PathBuf, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let name = format!("atto-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let mut dir = std::env::temp_dir().join(&name);
    // ssh binds a longer temporary name first, and socket paths are short.
    if dir.as_os_str().len() > 80 {
        dir = Path::new("/tmp").join(&name);
    }
    std::fs::DirBuilder::new().mode(0o700).create(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_is_remote_only_with_a_host_and_an_absolute_path() {
        assert_eq!(split("web1:/run/a.sock"), Some(("web1", "/run/a.sock")));
        assert_eq!(split("me@web1:/a:/b"), Some(("me@web1", "/a:/b")));
        assert_eq!(split("::1:/a"), Some(("::1", "/a")));
        for local in ["/run/a.sock", "a.sock", "./web1:/a", "/x:/a", "web1:a", ":/a", ""] {
            assert_eq!(split(local), None, "{local}");
        }
    }

    #[test]
    fn paths_that_ssh_would_change_are_refused() {
        for path in ["/a:/b", "/%h", "/${HOME}", "/a\\b", "/a\nb"] {
            let Err(m) = Session::open("h", path, Duration::from_secs(1)) else { panic!("{path}") };
            assert!(m.contains("cannot forward"), "{m}");
        }
    }
}
