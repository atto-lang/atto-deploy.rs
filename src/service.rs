//! Find the processes of a service by its name.
//!
//! There is no registry. A process started for a service keeps its control socket
//! in a directory that only its user can enter, `DIR/SERVICE/PID.sock`, and this
//! lists that directory, on this machine or through SSH.

use crate::ssh;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const FOUND: &str = "atto-deploy-found\t";
const DENIED: &str = "atto-deploy-denied";
const END: &str = "atto-deploy-end";
/// Fixed text, like the other remote command: the name and the directory are read
/// from the input. Sockets in a directory of another user could be anyone's.
const LIST: &str = r#"sh -c 'IFS= read -r s; IFS= read -r d; [ -n "$d" ] || d=${ATTO_DEPLOY_DIR:-/tmp/atto-deploy-$(id -u)}; if [ -d "$d/$s" ]; then if [ -O "$d" ] && [ -O "$d/$s" ]; then for f in "$d/$s"/*.sock; do if [ -S "$f" ]; then printf "atto-deploy-found\t%s\n" "$f"; fi; done; else echo atto-deploy-denied; fi; fi; echo atto-deploy-end'"#;

/// The rule of the runtime: `a-z`, `0-9`, `.`, `_` and `-`, starting with a letter
/// or digit, at most 48 bytes.
pub fn is_name(text: &str) -> bool {
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    text.len() <= 48 && text.bytes().next().is_some_and(plain) && text.bytes().all(|b| plain(b) || b"._-".contains(&b))
}

/// The sockets of a service on `host`, or on this machine, as targets for
/// [`Client::to`](crate::control::Client::to). `directory` replaces the one that
/// the machine itself would use.
pub fn find(host: Option<&str>, service: &str, directory: &str, timeout: Duration) -> Result<Vec<String>, String> {
    if !is_name(service) {
        return Err(format!("'{service}' is not a service name"));
    }
    if directory.contains('\n') || !(directory.is_empty() || directory.starts_with('/')) {
        return Err("ATTO_DEPLOY_DIR is not an absolute path".into());
    }
    let mut command = match host {
        Some(host) => {
            if ssh::split(&format!("{host}:/s")) != Some((host, "/s")) {
                return Err(format!("'{host}' is not the name of a machine"));
            }
            let mut ssh = ssh::command(timeout);
            ssh.args(["--", host, LIST]);
            ssh
        }
        None => {
            let mut shell = Command::new("/bin/sh");
            shell.args(["-c", LIST]);
            shell
        }
    };
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| format!("cannot run ssh: {e}"))?;
    // If it has ended already, reading says so.
    let _ = child.stdin.take().expect("piped").write_all(format!("{service}\n{directory}\n").as_bytes());
    let (send, lines) = channel();
    let output = child.stdout.take().expect("piped");
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let deadline = Instant::now() + timeout;
    let mut found = Vec::new();
    let result = loop {
        // A login script may print other lines.
        match lines.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) if line == END => break Ok(found),
            Ok(line) if line == DENIED => break Err(format!("the directory of service '{service}' belongs to another user")),
            Ok(line) => found.extend(line.strip_prefix(FOUND).map(|path| match host {
                Some(host) => format!("{host}:{path}"),
                None => path.to_string(),
            })),
            Err(_) => break Err("the processes could not be listed".to_string()),
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_rule_of_the_runtime() {
        for name in ["pricing", "acme-httpd", "7.2_a", &"a".repeat(48)] {
            assert!(is_name(name), "{name}");
        }
        for name in ["", ".", "..", "-a", "_a", "Pricing", "a/b", "a b", "a\n", "ä", &"a".repeat(49)] {
            assert!(!is_name(name), "{name}");
        }
    }

    #[test]
    fn a_machine_name_cannot_pass_for_a_path() {
        for host in ["", "a/b", "web1:/x", "/"] {
            assert!(find(Some(host), "a", "", Duration::from_secs(1)).unwrap_err().contains("not the name of a machine"), "{host}");
        }
        assert!(find(None, "a", "relative", Duration::from_secs(1)).is_err());
    }
}
