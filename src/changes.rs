//! Which actor types of a program a new version of its source changes.
//!
//! The compiler gives the code of each actor type a digest. It covers all that
//! the code can reach: its own functions, shared ones, constants, and the
//! descriptions of its state and messages. A program and its images carry the
//! same digests, so a source can be compared with another source or with what a
//! process runs.
//!
//! A digest that is not known counts as changed, never as unchanged.

use crate::control::Reply;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Changed,
    Unchanged,
    Added,
    Removed,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Changes {
    /// In the order of the new version, then those that it no longer has.
    pub actors: Vec<(String, State)>,
    /// The code outside the actors. A running process keeps the one it was
    /// started with.
    pub main: State,
}

/// The digests of one version. `None`: not known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    pub main: Option<String>,
    pub actors: Vec<(String, Option<String>)>,
}

impl Changes {
    /// Nothing that both versions have is the same. A person rarely changes all
    /// of a program, but another version of the compiler can.
    pub fn everything(&self) -> bool {
        let both: Vec<_> = self.actors.iter().filter(|a| matches!(a.1, State::Changed | State::Unchanged)).collect();
        self.main == State::Changed && both.len() > 1 && both.iter().all(|a| a.1 == State::Changed)
    }
}

fn digest(text: &str) -> Option<String> {
    (text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then(|| text.to_string())
}

impl Code {
    /// What the compiler prints: `main<TAB>DIGEST`, and `actor<TAB>NAME<TAB>DIGEST` for each type.
    /// Lines of other kinds are left alone.
    pub fn of_source(output: &str) -> Result<Self, String> {
        let strange = |line: &str| format!("this tool cannot read the compiler's output: {}", line.chars().take(80).collect::<String>());
        let (mut main, mut actors) = (None, Vec::new());
        for line in output.lines() {
            match line.split('\t').collect::<Vec<_>>()[..] {
                ["main", value] if main.is_none() => main = Some(digest(value).ok_or_else(|| strange(line))?),
                ["actor", name, value] if !name.is_empty() && actors.iter().all(|(n, _)| n != name) => {
                    actors.push((name.to_string(), Some(digest(value).ok_or_else(|| strange(line))?)));
                }
                ["main" | "actor", ..] => return Err(strange(line)),
                _ => {} // a later compiler says more
            }
        }
        if main.is_none() || actors.is_empty() {
            return Err("the compiler named no actor types".into());
        }
        Ok(Self { main, actors })
    }

    /// What a process runs, from its `inspect` reply. Candidates do not count.
    pub fn running(inventory: &Reply) -> Self {
        let mut actors: Vec<(String, Option<String>)> = Vec::new();
        for (key, value) in &inventory.fields {
            match key.as_str() {
                "actor_type" => actors.push((value.clone(), None)),
                "stable_code" => {
                    if let Some((_, code)) = actors.last_mut() {
                        *code = digest(value);
                    }
                }
                _ => {}
            }
        }
        Self { main: inventory.get("main_code").and_then(digest), actors }
    }

    /// The types whose code is not known.
    pub fn unknown(&self) -> Vec<&str> {
        self.actors.iter().filter(|(_, code)| code.is_none()).map(|(name, _)| name.as_str()).collect()
    }
}

/// What `new` changes in all of `old`, such as several processes. What differs
/// between those counts as changed.
pub fn compare(old: &[Code], new: &Code) -> Changes {
    let same = |a: &Option<String>, b: &Option<String>| if a.is_some() && a == b { State::Unchanged } else { State::Changed };
    let all = |states: Vec<State>| match states.first() {
        Some(first) if states.iter().all(|s| s == first) => *first,
        _ => State::Changed,
    };
    let find = |code: &Code, name: &str| code.actors.iter().find(|(n, _)| n == name).map(|(_, digest)| digest.clone());
    let mut actors: Vec<_> = new
        .actors
        .iter()
        .map(|(name, digest)| (name.clone(), all(old.iter().map(|o| find(o, name).map_or(State::Added, |before| same(&before, digest))).collect())))
        .collect();
    for (name, _) in old.iter().flat_map(|o| &o.actors) {
        if actors.iter().all(|(n, _)| n != name) {
            actors.push((name.clone(), State::Removed));
        }
    }
    Changes { actors, main: all(old.iter().map(|o| same(&o.main, &new.main)).collect()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(byte: char) -> String {
        byte.to_string().repeat(64)
    }
    fn source(actors: &[(&str, char)], main: char) -> Code {
        let lines: String = actors.iter().map(|(name, byte)| format!("actor\t{name}\t{}\n", hex(*byte))).collect();
        Code::of_source(&format!("main\t{}\n{lines}", hex(main))).unwrap()
    }
    fn process(text: &str) -> Code {
        let fields = text.lines().map(|line| line.split_once('\t').unwrap()).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Code::running(&Reply { code: 0, status: "OK".into(), fields })
    }
    fn names(old: &[Code], new: &Code) -> String {
        let found = compare(old, new);
        let mut text: Vec<_> = found.actors.iter().map(|(name, state)| format!("{name} {state:?}")).collect();
        text.push(format!("main {:?}", found.main));
        text.join(", ")
    }

    #[test]
    fn a_change_of_everything_is_noticed() {
        let old = [source(&[("Cart", 'a'), ("Log", 'b')], '0')];
        let everything = |new: &[(&str, char)], main| compare(&old, &source(new, main)).everything();
        assert!(everything(&[("Cart", 'c'), ("Log", 'd')], '1'));
        assert!(everything(&[("Cart", 'c'), ("Log", 'd'), ("More", 'e')], '1'));
        assert!(!everything(&[("Cart", 'c'), ("Log", 'd')], '0'));
        assert!(!everything(&[("Cart", 'c'), ("Log", 'b')], '1'));
        // One type and `main` is an ordinary change.
        assert!(!everything(&[("Cart", 'c')], '1'));
    }

    #[test]
    fn types_are_compared_by_name() {
        let old = [source(&[("Cart", 'a'), ("Log", 'b')], '0')];
        assert_eq!(names(&old, &old[0]), "Cart Unchanged, Log Unchanged, main Unchanged");
        assert_eq!(names(&old, &source(&[("More", 'a'), ("Cart", 'c')], '1')), "More Added, Cart Changed, Log Removed, main Changed");
    }

    #[test]
    fn a_process_is_compared_by_what_is_stable_in_it() {
        let new = source(&[("Cart", 'a'), ("Log", 'b')], '0');
        let one = |cart: char| {
            process(&format!(
                "pid\t7\nmain_code\t{}\ncohort\tCart\nactor_type\tCart\nstable\thost\ncandidate\tnone\nstable_code\t{}\ncohort\tLog\nactor_type\tLog\nstable_code\t{}\ncandidate_code\t{}",
                hex('0'), hex(cart), hex('b'), hex('d')
            ))
        };
        assert_eq!(names(&[one('a')], &new), "Cart Unchanged, Log Unchanged, main Unchanged");
        assert_eq!(names(&[one('c')], &new), "Cart Changed, Log Unchanged, main Unchanged");
        // Changed in one process is changed.
        assert_eq!(names(&[one('a'), one('c')], &new), "Cart Changed, Log Unchanged, main Unchanged");
        assert_eq!(names(&[one('a'), source(&[("Cart", 'a')], '0')], &new), "Cart Unchanged, Log Changed, main Unchanged");
    }

    #[test]
    fn what_is_not_known_is_never_unchanged() {
        let new = source(&[("Cart", 'a'), ("Log", 'b')], '0');
        let old = process(&format!("cohort\tCart\nactor_type\tCart\ncohort\tLog\nactor_type\tLog\nstable_code\t{}", hex('b')));
        assert_eq!(names(std::slice::from_ref(&old), &new), "Cart Changed, Log Unchanged, main Changed");
        assert_eq!(old.unknown(), ["Cart"]);
        let damaged = process(&format!("main_code\t0\ncohort\tCart\nactor_type\tCart\nstable_code\t{}", hex('A')));
        assert_eq!(names(std::slice::from_ref(&damaged), &new), "Cart Changed, Log Added, main Changed");
        assert_eq!(names(std::slice::from_ref(&damaged), &damaged), "Cart Changed, main Changed");
        assert_eq!(names(&[], &new), "Cart Changed, Log Changed, main Changed");
    }

    #[test]
    fn strange_compiler_output_is_an_error() {
        let (main, cart) = (format!("main\t{}\n", hex('0')), format!("actor\tCart\t{}\n", hex('a')));
        assert_eq!(Code::of_source(&format!("{main}{cart}")), Code::of_source(&format!("{main}sends\tCart\tLog\tint\n{cart}")));
        for bad in [String::new(), main.clone(), cart.clone(), format!("{main}{main}{cart}"), format!("{main}{cart}{cart}"), format!("{main}{cart}actor\tLog\n"), format!("{main}actor\tCart\tabc\n"), format!("{main}actor\t\t{}\n", hex('a'))] {
            assert!(Code::of_source(&bad).is_err(), "{bad}");
        }
    }
}
