//! Which version of each actor type runs in which process, one line per version.

use crate::control::Reply;

/// What a process says that it runs, in a form that can be compared.
#[derive(Clone, PartialEq, Eq)]
enum Version {
    /// What the compiler calls the code. Equal for a built-in and an uploaded version.
    Code(String),
    /// The digest of an uploaded image, if the process does not know its code.
    Image(String),
    /// Built in, or being changed right now. Two of these may differ.
    Unknown,
    /// The process has no such type.
    Missing,
}

impl Version {
    fn of(fields: &[(String, String)], code: &str, image: &str) -> Self {
        let get = |key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
        match (get(code), get(image)) {
            (Some(code), _) => Self::Code(code),
            (None, Some(image)) if !["host", "unknown", "none"].contains(&image.as_str()) => Self::Image(image),
            _ => Self::Unknown,
        }
    }

    fn text(&self) -> String {
        let short = |digest: &str| digest.chars().take(12).collect::<String>();
        match self {
            Self::Code(digest) => short(digest),
            Self::Image(digest) => format!("image:{}", short(digest)),
            Self::Unknown => "unknown".into(),
            Self::Missing => "missing".into(),
        }
    }
}

/// Equal versions together, in the order in which they are first seen.
fn groups<'a, V: PartialEq>(found: impl Iterator<Item = (&'a str, V)>) -> Vec<(V, Vec<&'a str>)> {
    let mut groups: Vec<(V, Vec<&str>)> = Vec::new();
    for (socket, version) in found {
        match groups.iter_mut().find(|(v, _)| *v == version) {
            Some((_, sockets)) => sockets.push(socket),
            None => groups.push((version, vec![socket])),
        }
    }
    groups
}

/// `VERDICT<TAB>NAME<TAB>VERSION<TAB>N of M`, then the processes if they are not all.
/// A line `candidate` has the version's share of the traffic before the count.
pub fn versions(found: &[(&str, &Reply)]) -> String {
    let all = found.len();
    let mut text = String::new();
    let mut line = |start: String, sockets: &[&str]| {
        text += &format!("{start}\t{} of {all}", sockets.len());
        if sockets.len() < all {
            text += &format!("\t{}", sockets.join(" "));
        }
        text.push('\n');
    };
    let mut stable = |name: &str, found: Vec<(&str, Version)>| {
        let groups = groups(found.into_iter());
        let verdict = match &groups[..] {
            [(Version::Unknown, _)] => "unknown",
            [_] => "same",
            _ => "differs",
        };
        for (version, sockets) in &groups {
            line(format!("{verdict}\t{name}\t{}", version.text()), sockets);
        }
    };
    for (name, key) in [("runtime", "runtime_code"), ("main", "main_code")] {
        if found.iter().any(|(_, reply)| reply.get(key).is_some()) {
            let code = |reply: &Reply| reply.get(key).map_or(Version::Unknown, |code| Version::Code(code.into()));
            stable(name, found.iter().map(|(socket, reply)| (*socket, code(reply))).collect());
        }
    }
    let mut names: Vec<&str> = Vec::new();
    for (key, value) in found.iter().flat_map(|(_, reply)| &reply.fields) {
        if key == "cohort" && !names.contains(&value.as_str()) {
            names.push(value);
        }
    }
    for name in &names {
        let version = |reply: &Reply| reply.cohort(name).map_or(Version::Missing, |fields| Version::of(fields, "stable_code", "stable"));
        stable(name, found.iter().map(|(socket, reply)| (*socket, version(reply))).collect());
    }
    for name in &names {
        let candidates = found.iter().filter_map(|(socket, reply)| {
            let fields = reply.cohort(name)?;
            let get = |key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
            if matches!(get("candidate"), None | Some("none" | "unknown")) {
                return None;
            }
            let share = get("candidate_bps").and_then(|bps| bps.parse::<u32>().ok());
            let share = share.map_or("unknown".into(), |bps| format!("{}.{:02}%", bps / 100, bps % 100));
            Some((*socket, (Version::of(fields, "candidate_code", "candidate"), share)))
        });
        for ((version, share), sockets) in groups(candidates) {
            line(format!("candidate\t{name}\t{}\t{share}", version.text()), &sockets);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(text: &str) -> Reply {
        let fields = text.lines().map(|line| line.split_once('\t').unwrap()).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Reply { code: 0, status: "OK".into(), fields }
    }
    fn of(processes: &[&str]) -> String {
        let replies: Vec<Reply> = processes.iter().map(|text| reply(text)).collect();
        let sockets = ["a", "b", "c"];
        versions(&sockets.into_iter().zip(&replies).collect::<Vec<_>>())
    }

    #[test]
    fn the_odd_process_is_named() {
        let old = "main_code\t0123456789abcdef\ncohort\tCart\nstable\thost\nstable_code\taaaaaaaaaaaaaaaa\ncohort\tLog\nstable\thost\nstable_code\tcc";
        // The same code, once built in and once uploaded.
        let uploaded = old.replacen("stable\thost", "stable\tdddd", 1);
        assert_eq!(of(&[old, &uploaded]), "same\tmain\t0123456789ab\t2 of 2\nsame\tCart\taaaaaaaaaaaa\t2 of 2\nsame\tLog\tcc\t2 of 2\n");
        let new = old.replace("aaaaaaaaaaaaaaaa", "bb");
        let text = of(&[old, &new, old]);
        assert!(text.contains("differs\tCart\taaaaaaaaaaaa\t2 of 3\ta c\ndiffers\tCart\tbb\t1 of 3\tb\nsame\tLog\tcc\t3 of 3\n"), "{text}");
    }

    #[test]
    fn what_is_not_known_is_never_the_same() {
        let host = "cohort\tc\nstable\thost";
        assert_eq!(of(&[host, host]), "unknown\tc\tunknown\t2 of 2\n");
        // While it changes, a process does not say what it runs.
        assert_eq!(of(&["cohort\tc\nstable\taa", "cohort\tc\nstable\tunknown"]), "differs\tc\timage:aa\t1 of 2\ta\ndiffers\tc\tunknown\t1 of 2\tb\n");
        assert_eq!(of(&["cohort\tc\nstable\taa", "pid\t1"]), "differs\tc\timage:aa\t1 of 2\ta\ndiffers\tc\tmissing\t1 of 2\tb\n");
        assert_eq!(of(&["runtime_code\tee\nmain_code\taa", "runtime_code\tee\nmain_code\taa"]), "same\truntime\tee\t2 of 2\nsame\tmain\taa\t2 of 2\n");
        assert_eq!(of(&["main_code\taa", "pid\t1"]), "differs\tmain\taa\t1 of 2\ta\ndiffers\tmain\tunknown\t1 of 2\tb\n");
    }

    #[test]
    fn a_candidate_is_shown_with_its_share() {
        let at = |bps| format!("cohort\tc\ncandidate_bps\t{bps}\nstable\taa\ncandidate\tbb\ncandidate_code\tdd");
        let none = "cohort\tc\ncandidate_bps\t0\nstable\taa\ncandidate\tnone";
        assert_eq!(
            of(&[&at("1005"), &at("10000"), none]),
            "same\tc\timage:aa\t3 of 3\ncandidate\tc\tdd\t10.05%\t1 of 3\ta\ncandidate\tc\tdd\t100.00%\t1 of 3\tb\n"
        );
    }
}
