//! In which order a new version of a program reaches its actor types.
//!
//! Types that send each other changed messages cannot switch in any order: a
//! sender must not get ahead of a receiver that cannot read its new messages, and
//! a receiver must not get ahead of a sender whose old messages it no longer
//! reads. This works the order out from the messages of both versions, as
//! atto-spec `proposals/actor-release-plan-v1.md` describes it (RP1 and so on).

use std::collections::{BTreeMap, BTreeSet};

/// Who sends in code outside the actors. That code never switches.
pub const MAIN: &str = "-";

/// What one version of a program says about its messages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Messages {
    /// For each actor type, the message types that it takes.
    pub takes: BTreeMap<String, BTreeSet<String>>,
    /// Who sends, to whom, and which type.
    pub sends: BTreeSet<(String, String, String)>,
    /// Who can start actors of which type.
    pub starts: BTreeSet<(String, String)>,
}

impl Messages {
    /// Lines of the compiler, tab-separated: `actor A`, `takes A TYPE`, `sends A B TYPE`
    /// and `starts A B`. Others are not for this module.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut found = Self::default();
        for line in text.lines() {
            match line.split('\t').collect::<Vec<_>>()[..] {
                ["actor", actor, ..] => {
                    found.takes.entry(actor.into()).or_default();
                }
                ["takes", actor, message] => {
                    found.takes.entry(actor.into()).or_default().insert(message.into());
                }
                ["sends", from, to, message] => {
                    found.sends.insert((from.into(), to.into(), message.into()));
                }
                ["starts", from, to] => {
                    found.starts.insert((from.into(), to.into()));
                }
                ["takes" | "sends" | "starts", ..] => return Err(format!("this tool cannot read the compiler's line '{line}'")),
                _ => {}
            }
        }
        if found.takes.is_empty() {
            return Err("it has no general actors".into());
        }
        // Every type takes something. Without this, an older compiler would look like a
        // program in which nobody sends anything.
        if let Some(name) = found.takes.iter().find(|t| t.1.is_empty()).map(|t| t.0) {
            return Err(format!("the compiler does not say what {name} receives; `plan` needs a newer one"));
        }
        let unknown = |name: &String| name != MAIN && !found.takes.contains_key(name);
        let named = found.sends.iter().flat_map(|(a, b, _)| [a, b]).chain(found.starts.iter().flat_map(|(a, b)| [a, b]));
        if let Some(name) = named.into_iter().find(|name| unknown(name)) {
            return Err(format!("it names an actor type {name} that it does not describe"));
        }
        Ok(found)
    }

    fn sent<'a>(&'a self, from: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.sends.iter().filter(move |s| s.0 == from).map(|s| (s.1.as_str(), s.2.as_str()))
    }

    /// The first part of what `from` sends to `to` that `to` cannot read in `reader`.
    fn unreadable(&self, from: &str, to: &str, reader: &Self) -> Option<String> {
        let takes = reader.takes.get(to);
        self.sent(from).filter(|sent| sent.0 == to).find_map(|(_, message)| {
            let mut best = None;
            for taken in takes.into_iter().flatten() {
                best = Some(missing(message, taken)?); // `?`: this one reads all of it
            }
            Some(best.unwrap_or_else(|| name(message).into()))
        })
    }
}

/// The name of a message type, without its content.
fn name(message: &str) -> &str {
    message.split('{').next().unwrap_or(message).trim_start_matches("enum ").trim_start_matches("class ")
}

/// What of `message` a receiver of `taken` cannot read. As the runtime decides it: two
/// versions of an enum share the cases with the same name and payload, and any other type
/// is the same as a whole or not at all.
fn missing(message: &str, taken: &str) -> Option<String> {
    if message == taken {
        return None;
    }
    let (Some(sent), Some(read)) = (cases(message), cases(taken)) else { return Some(name(message).into()) };
    if name(message) != name(taken) {
        return Some(name(message).into());
    }
    let case = sent.into_iter().find(|case| !read.contains(case))?;
    Some(format!("{}.{}", name(message), name(case)))
}

/// The cases of an enum, such as `Refund{amount:int;}`.
fn cases(message: &str) -> Option<Vec<&str>> {
    let body = message.strip_prefix("enum ")?.split_once('{')?.1.strip_suffix('}')?;
    let (mut found, mut depth, mut from) = (Vec::new(), 0usize, 0);
    for (at, c) in body.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                found.push(&body[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    found.push(&body[from..]);
    (depth == 0).then_some(found)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// These switch together (RP5). Usually it is one.
    pub actors: Vec<String>,
    /// Why some actors of these types cannot try the new version while others run the old
    /// one: they send each other messages that one of the versions cannot read (RP10).
    pub no_canary: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub steps: Vec<Step>,
    /// Why one type comes before another, or together with it.
    pub reasons: Vec<String>,
}

/// The order for the types in `switching`, or why there is none. What else a program
/// has keeps its old code: `main`, and types that the release leaves out.
pub fn plan(old: &Messages, new: &Messages, switching: &BTreeSet<String>) -> Result<Plan, String> {
    for name in switching {
        if !old.takes.contains_key(name) || !new.takes.contains_key(name) {
            return Err(format!("{name} is not in both versions, so it cannot switch"));
        }
    }
    // (a, b): a must switch before b.
    let mut before: BTreeMap<(&str, &str), String> = BTreeMap::new();
    let stays = |who: &str| if who == MAIN { "code outside the actors, which keeps".to_string() } else { format!("{who}, which keeps") };

    // What the old version sends, until its sender switches or for good (question 1).
    let pairs = |messages: &Messages| -> BTreeSet<(String, String)> { messages.sends.iter().map(|s| (s.0.clone(), s.1.clone())).collect() };
    let old_pairs = pairs(old);
    for (from, to) in &old_pairs {
        if from == to || !switching.contains(to) {
            continue;
        }
        let Some(what) = old.unreadable(from, to, new) else { continue };
        if !switching.contains(from) {
            return Err(format!("the new {to} cannot read {what}, sent by {} its old code", stays(from)));
        }
        before.insert((switching.get(from).unwrap(), switching.get(to).unwrap()), format!("the new {to} cannot read {what}, which the old {from} sends"));
    }

    // What the new version sends, from the moment that its sender is there (question 2). A
    // type that is new arrives with each type that can start it.
    let new_pairs = pairs(new);
    for (from, to) in &new_pairs {
        if from == to || !old.takes.contains_key(to) {
            continue;
        }
        let Some(what) = new.unreadable(from, to, old) else { continue };
        let arrives: Vec<&String> = if old.takes.contains_key(from) {
            switching.get(from).into_iter().collect()
        } else {
            starters(new, from).iter().filter_map(|name| switching.get(name)).collect()
        };
        for with in arrives {
            if with == to {
                continue; // it starts them itself, and then it is new already
            }
            let sender = if with == from { format!("the new {from} sends") } else { format!("{from} sends, started by the new {with}") };
            let Some(to) = switching.get(to) else {
                return Err(format!("{to} keeps its old code and cannot read {what}, which {sender}"));
            };
            before.entry((to, with)).or_insert_with(|| format!("the old {to} cannot read {what}, which {sender}"));
        }
    }

    let steps = groups(switching, &before).into_iter().map(|actors| Step { no_canary: mixed(old, new, &actors), actors }).collect();
    let reasons = before.iter().map(|((first, then), why)| {
        let order = if before.contains_key(&(then, first)) { "together with" } else { "before" };
        format!("{first} {order} {then}: {why}")
    });
    Ok(Plan { steps, reasons: reasons.collect() })
}

/// Every type that can start `name`, also through types that are new themselves.
fn starters(new: &Messages, name: &str) -> BTreeSet<String> {
    let (mut found, mut open) = (BTreeSet::new(), vec![name.to_string()]);
    while let Some(next) = open.pop() {
        for (from, _) in new.starts.iter().filter(|s| s.1 == next) {
            if found.insert(from.clone()) {
                open.push(from.clone());
            }
        }
    }
    found
}

/// What stands against running both versions of these types side by side. Types that are
/// new, and that one of these can start, count as part of its new version.
fn mixed(old: &Messages, new: &Messages, actors: &[String]) -> Option<String> {
    let arriving = new.takes.keys().filter(|name| !old.takes.contains_key(*name) && starters(new, name).iter().any(|by| actors.contains(by)));
    for from in arriving {
        for to in actors {
            if let Some(what) = new.unreadable(from, to, old) {
                return Some(format!("the old {to} cannot read {what}, which the new {from} sends"));
            }
        }
    }
    for from in actors {
        for to in actors {
            if let Some(what) = old.unreadable(from, to, new) {
                return Some(format!("the new {to} cannot read {what}, which the old {from} sends"));
            }
            if let Some(what) = new.unreadable(from, to, old) {
                return Some(format!("the old {to} cannot read {what}, which the new {from} sends"));
            }
        }
    }
    None
}

/// Types on a cycle are one group. Where the order is open, names decide (RP1).
fn groups(switching: &BTreeSet<String>, before: &BTreeMap<(&str, &str), String>) -> Vec<Vec<String>> {
    let reach = |from: &str| -> BTreeSet<&str> {
        let (mut found, mut open) = (BTreeSet::new(), vec![from.to_string()]);
        while let Some(next) = open.pop() {
            for (_, then) in before.keys().filter(|edge| edge.0 == next) {
                if found.insert(*then) {
                    open.push(then.to_string());
                }
            }
        }
        found
    };
    let after: BTreeMap<&str, BTreeSet<&str>> = switching.iter().map(|name| (name.as_str(), reach(name))).collect();
    let together = |a: &str, b: &str| a == b || after[a].contains(b) && after[b].contains(a);
    let mut left: BTreeSet<&str> = switching.iter().map(String::as_str).collect();
    let mut steps = Vec::new();
    while !left.is_empty() {
        // The first by name that waits for nobody outside its group. There is one, since groups have no cycle.
        let ready = |name: &&&str| left.iter().all(|other| !after[*other].contains(**name) || together(other, name));
        let first = *left.iter().find(ready).expect("groups have no cycle");
        let group: Vec<String> = left.iter().filter(|name| together(first, name)).map(|name| name.to_string()).collect();
        left.retain(|name| !group.iter().any(|g| g == name));
        steps.push(group);
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(lines: &[&str]) -> Messages {
        Messages::parse(&lines.join("\n").replace(' ', "\t").replace('_', " ")).unwrap()
    }

    fn names(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    fn shown(old: &Messages, new: &Messages, switching: &[&str]) -> String {
        match plan(old, new, &names(switching)) {
            Ok(plan) => plan.steps.iter().map(|s| s.actors.join("+")).collect::<Vec<_>>().join(" "),
            Err(why) => why,
        }
    }

    /// The example of the proposal.
    fn shop() -> (Messages, Messages) {
        let old = program(&[
            "takes Cart enum_Receipt{Paid{},Pending{}}", "takes Payment enum_PaymentRequest{Pay{amount:int;}}", "takes Ledger int",
            "sends Cart Payment enum_PaymentRequest{Pay{amount:int;}}", "sends Payment Ledger int",
        ]);
        let new = program(&[
            "takes Cart enum_Receipt{Paid{},Pending{}}", "takes Payment enum_PaymentRequest{Refund{amount:int;},Pay{amount:int;}}", "takes Ledger int",
            "sends Cart Payment enum_PaymentRequest{Refund{amount:int;},Pay{amount:int;}}", "sends Payment Ledger int",
        ]);
        (old, new)
    }

    #[test]
    fn a_receiver_that_reads_more_goes_first_and_last_on_the_way_back() {
        let (old, new) = shop();
        let there = plan(&old, &new, &names(&["Cart", "Payment"])).unwrap();
        assert_eq!(there.steps.iter().map(|s| s.actors.join("+")).collect::<Vec<_>>(), ["Payment", "Cart"]);
        assert_eq!(there.reasons, ["Payment before Cart: the old Payment cannot read PaymentRequest.Refund, which the new Cart sends"]);
        assert!(there.steps.iter().all(|s| s.no_canary.is_none()));
        assert_eq!(shown(&new, &old, &["Cart", "Payment"]), "Cart Payment");
        // Nothing says more about these, so their names decide.
        assert_eq!(shown(&old, &old, &["Payment", "Ledger", "Cart"]), "Cart Ledger Payment");
    }

    #[test]
    fn types_in_a_circle_switch_together() {
        let old = program(&["takes A enum_M{X{}}", "takes B enum_N{X{}}", "takes C int", "sends A B enum_N{X{}}", "sends B A enum_M{X{}}"]);
        let new = program(&["takes A enum_M{X{},Y{}}", "takes B enum_N{X{},Y{}}", "takes C int", "sends A B enum_N{X{},Y{}}", "sends B A enum_M{X{},Y{}}"]);
        let found = plan(&old, &new, &names(&["A", "B", "C"])).unwrap();
        assert_eq!(found.steps.iter().map(|s| s.actors.join("+")).collect::<Vec<_>>(), ["A+B", "C"]);
        assert_eq!(found.steps[0].no_canary.as_deref(), Some("the old B cannot read N.Y, which the new A sends"));
        assert!(found.reasons[0].starts_with("A together with B: "));
        // One type that sends to itself is one step, and has no canary.
        let (old, new) = (program(&["takes A enum_M{X{}}", "sends A A enum_M{X{}}"]), program(&["takes A enum_M{Y{}}", "sends A A enum_M{Y{}}"]));
        let found = plan(&old, &new, &names(&["A"])).unwrap();
        assert!(found.steps[0].no_canary.is_some() && found.reasons.is_empty());
    }

    #[test]
    fn what_cannot_switch_is_named() {
        let old = program(&["takes A enum_M{X{},Y{}}", "takes B int", "sends - A enum_M{X{},Y{}}", "sends B A enum_M{X{},Y{}}"]);
        let new = program(&["takes A enum_M{X{}}", "takes B int", "sends - A enum_M{X{}}", "sends B A enum_M{X{}}"]);
        let main = "the new A cannot read M.Y, sent by code outside the actors, which keeps its old code";
        assert_eq!(shown(&old, &new, &["A", "B"]), main);
        let quiet = |m: &Messages| Messages { sends: m.sends.iter().filter(|s| s.0 != MAIN).cloned().collect(), ..m.clone() };
        assert_eq!(shown(&quiet(&old), &quiet(&new), &["A", "B"]), "B A");
        assert_eq!(shown(&quiet(&old), &quiet(&new), &["A"]), "the new A cannot read M.Y, sent by B, which keeps its old code");
        assert_eq!(shown(&quiet(&new), &quiet(&old), &["B"]), "A keeps its old code and cannot read M.Y, which the new B sends");
        assert_eq!(shown(&old, &new, &["C"]), "C is not in both versions, so it cannot switch");
    }

    #[test]
    fn a_new_type_arrives_with_those_that_start_it() {
        let old = program(&["takes A int", "takes Z enum_M{X{}}", "starts A Z"]);
        let new = program(&["takes A int", "takes Z enum_M{X{},Y{}}", "takes New int", "takes Newer int", "starts A New", "starts New Newer", "sends Newer Z enum_M{X{},Y{}}"]);
        let found = plan(&old, &new, &names(&["A", "Z"])).unwrap();
        assert_eq!(found.steps.iter().map(|s| s.actors.join("+")).collect::<Vec<_>>(), ["Z", "A"]);
        assert_eq!(found.reasons, ["Z before A: the old Z cannot read M.Y, which Newer sends, started by the new A"]);
        // Nobody that switches starts it, so it does not come.
        let apart = Messages { starts: BTreeSet::new(), ..new.clone() };
        assert_eq!(shown(&old, &apart, &["A", "Z"]), "A Z");
        // Z starts it itself. Then the new one of it and an old Z could meet in a canary.
        let own = Messages { starts: [("Z".into(), "New".into()), ("New".into(), "Newer".into())].into(), ..new };
        let found = plan(&old, &own, &names(&["A", "Z"])).unwrap();
        assert_eq!(found.steps.iter().map(|s| s.no_canary.is_some()).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn a_message_is_read_as_the_runtime_reads_it() {
        for (sent, taken, want) in [
            ("int", "int", None),
            ("int", "String", Some("int")),
            ("enum M{A{},B{x:int;}}", "enum M{B{x:int;},C{},A{}}", None),
            ("enum M{A{},B{x:int;}}", "enum M{A{},B{x:String;}}", Some("M.B")),
            ("enum M{A{}}", "enum shop.M{A{}}", Some("M")),
            // A case is the same only if the types in it are.
            ("enum M{A{x:enum N{P{},Q{}};}}", "enum M{A{x:enum N{P{}};}}", Some("M.A")),
            ("class C{val x:int;}", "class C{val x:int;val y:int;}", Some("C")),
        ] {
            assert_eq!(missing(sent, taken).as_deref(), want, "{sent} to {taken}");
        }
    }

    #[test]
    fn lines_that_cannot_be_read_are_errors() {
        for bad in ["", "actor\tA\t12", "actor\tA\ntakes\tB\tint", "sends\tA\tB", "takes\tA\tint\nsends\tA\tB\tint", "takes\tA\tint\nstarts\tB\tA", "takes\tA"] {
            assert!(Messages::parse(bad).is_err(), "{bad}");
        }
        assert!(Messages::parse("main\t12\nactor\tA\t34\ntakes\tA\tint\nsends\t-\tA\tint").is_ok());
    }

    /// Every program here has one enum for each receiver, as the set of its cases.
    struct Case {
        /// What each type takes, and what each sender sends to each receiver: old, then new.
        takes: [[u8; 4]; 2],
        sends: [[[u8; 4]; 5]; 2],
        switching: [bool; 4],
    }
    const WHO: [&str; 5] = ["A", "B", "C", "D", MAIN];

    impl Case {
        fn messages(&self, version: usize) -> Messages {
            let text = |to: usize, cases: u8| {
                let cases: Vec<_> = (0..3).filter(|c| cases >> c & 1 == 1).map(|c| format!("K{c}{{}}")).collect();
                format!("enum M{to}{{{}}}", cases.join(","))
            };
            let mut found = Messages::default();
            for (to, name) in WHO.iter().enumerate().take(4) {
                found.takes.insert(name.to_string(), [text(to, self.takes[version][to])].into());
                for (from, sender) in WHO.iter().enumerate() {
                    let sent = self.sends[version][from][to];
                    if sent != 0 {
                        found.sends.insert((sender.to_string(), name.to_string(), text(to, sent)));
                    }
                }
            }
            found
        }

        /// Whether everybody can read everything while exactly these have the new code.
        fn safe(&self, switched: u8) -> bool {
            let version = |who: usize| usize::from(who < 4 && switched >> who & 1 == 1);
            (0..5).all(|from| (0..4).all(|to| from == to || self.sends[version(from)][from][to] & !self.takes[version(to)][to] == 0))
        }
    }

    /// Against all mixtures of versions that could come up.
    #[test]
    fn no_plan_is_wrong_and_none_is_coarser_than_it_has_to_be() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut random = move |below: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 16) % below
        };
        let (mut plans, mut refused, mut joint, mut ordered) = (0, 0, 0, 0);
        for _ in 0..60_000 {
            let mut case = Case { takes: [[0; 4]; 2], sends: [[[0; 4]; 5]; 2], switching: [false; 4] };
            for switching in &mut case.switching {
                *switching = random(6) != 0;
            }
            for to in 0..4 {
                for version in 0..2 {
                    case.takes[version][to] = if version == 1 && !case.switching[to] { case.takes[0][to] } else { 1 + random(7) as u8 };
                    for from in 0..5 {
                        // Within one version, a receiver reads all that is sent to it.
                        let fixed = version == 1 && (from == 4 || !case.switching[from]);
                        case.sends[version][from][to] = if fixed {
                            case.sends[0][from][to]
                        } else if random(3) == 0 { random(8) as u8 & case.takes[version][to] } else { 0 };
                    }
                }
            }
            let all = (0..4).filter(|i| case.switching[*i]).fold(0u8, |set, i| set | 1 << i);
            let (old, new) = (case.messages(0), case.messages(1));
            let switching: BTreeSet<String> = (0..4).filter(|i| case.switching[*i]).map(|i| WHO[i].to_string()).collect();
            let found = plan(&old, &new, &switching);
            assert_eq!(found.is_ok(), case.safe(all), "{old:?} {new:?} {switching:?} {found:?}");
            let Ok(found) = found else {
                refused += 1;
                continue;
            };
            plans += 1;
            let sets: Vec<u8> = found.steps.iter().map(|s| s.actors.iter().map(|a| 1 << WHO.iter().position(|w| w == a).unwrap()).sum()).collect();
            let mut switched = 0;
            for set in &sets {
                assert!(switched & set == 0);
                switched |= set;
                assert!(case.safe(switched), "{old:?} {new:?} {found:?}");
            }
            assert_eq!(switched, all);
            // No mixture that is safe has only a part of a group.
            for mixture in (0..16u8).filter(|m| m & !all == 0 && case.safe(*m)) {
                assert!(sets.iter().all(|set| mixture & set == 0 || mixture & set == *set), "{old:?} {new:?} {found:?}");
            }
            joint += usize::from(sets.iter().any(|set| set.count_ones() > 1));
            ordered += usize::from(!found.reasons.is_empty());
        }
        assert!(plans > 2_000 && refused > 2_000 && joint > 200 && ordered > 2_000, "{plans} {refused} {joint} {ordered}");
    }
}
