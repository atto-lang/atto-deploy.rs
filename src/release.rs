//! How far a process is in a release, from the code that it says it runs.
//!
//! A release replaces actor types in the order of a plan. It can stop between two
//! steps, and then the same command goes on. So nothing is remembered: what each
//! process runs decides.

use crate::changes::Code;
use crate::control::Reply;
use crate::plan::Step;

fn find<'a>(code: &'a Code, name: &str) -> Option<&'a Option<String>> {
    code.actors.iter().find(|(n, _)| n == name).map(|(_, digest)| digest)
}

/// How many steps of the release from `old` to `new` this process has behind it. An
/// error if it runs something else, because then nobody has checked the order for it.
pub fn standing(running: &Code, old: &Code, new: &Code, steps: &[Step]) -> Result<usize, String> {
    let has = |name: &str| -> Result<(bool, bool), String> {
        let code = find(running, name).ok_or_else(|| format!("has no actor type {name}"))?;
        let code = code.as_ref().ok_or_else(|| format!("does not tell what code it runs for {name}; build it with a newer compiler"))?;
        let is = |version: &Code| find(version, name).is_some_and(|d| d.as_ref() == Some(code));
        Ok((is(old), is(new)))
    };
    let main = running.main.as_ref().ok_or("does not tell what code it runs outside the actors; build it with a newer compiler")?;
    // Started with the new program: it has all of it.
    let started_new = Some(main) == new.main.as_ref() && new.actors.iter().all(|(name, _)| has(name).is_ok_and(|h| h.1));
    if started_new {
        return Ok(steps.len());
    }
    if Some(main) != old.main.as_ref() {
        return Err("runs other code outside the actors than the version in --from".into());
    }
    for (name, _) in &old.actors {
        if has(name)? == (false, false) {
            return Err(format!("runs neither of the two versions of {name}"));
        }
    }
    let switched = |step: &Step| -> Result<bool, String> {
        let news: Vec<bool> = step.actors.iter().map(|name| has(name).map(|h| h.1)).collect::<Result<_, _>>()?;
        match news.iter().filter(|n| **n).count() {
            0 => Ok(false),
            n if n == news.len() => Ok(true),
            _ => Err(format!("has the new version of only some of {}, which belong together", step.actors.join(", "))),
        }
    };
    let states: Vec<bool> = steps.iter().map(switched).collect::<Result<_, _>>()?;
    let behind = states.iter().take_while(|done| **done).count();
    if let Some(late) = states.iter().skip(behind).position(|done| *done) {
        let (late, missing) = (&steps[behind + late].actors, &steps[behind].actors);
        return Err(format!("already has the new {}, but not the new {}, which comes first", late.join(", "), missing.join(", ")));
    }
    Ok(behind)
}

/// What still stands between an actor type and the end of its step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsettled {
    /// Actors that finish work of the code they had before.
    pub draining: u64,
    /// Actors that could not change to the new version, or failed on it.
    pub unhealthy: u64,
}

/// `Ok(None)`: every actor of the type has the code that it was given, and no old work is left.
pub fn unsettled(inventory: &Reply, actor: &str) -> Result<Option<Unsettled>, String> {
    let fields = inventory.cohort(actor).ok_or_else(|| format!("has no actor type {actor}"))?;
    let number = |key: &str| {
        let value = fields.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.parse().ok());
        value.ok_or_else(|| format!("does not tell `{key}` for {actor}, so nobody knows when its old work has ended"))
    };
    let found = Unsettled { draining: number("draining")?, unhealthy: number("candidate_unhealthy")? };
    Ok((found != Unsettled { draining: 0, unhealthy: 0 }).then_some(found))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(text: &str) -> Code {
        let digest = |c: &str| (c != "?").then(|| c.repeat(64));
        let mut words = text.split(' ').map(|w| w.split_once('=').unwrap());
        let main = digest(words.next().unwrap().1);
        Code { main, actors: words.map(|(name, c)| (name.to_string(), digest(c))).collect() }
    }
    fn steps(text: &str) -> Vec<Step> {
        text.split(' ').map(|s| Step { actors: s.split('+').map(str::to_string).collect(), no_canary: None }).collect()
    }

    #[test]
    fn what_a_process_runs_tells_how_far_it_is() {
        let (old, new) = (code("main=0 A=a B=b C=c D=d"), code("main=0 A=1 B=2 C=3 D=d"));
        let at = |running: &str| standing(&code(running), &old, &new, &steps("B A C"));
        assert_eq!(at("main=0 A=a B=b C=c D=d"), Ok(0));
        assert_eq!(at("main=0 A=a B=2 C=c D=d"), Ok(1));
        assert_eq!(at("main=0 A=1 B=2 C=c D=d"), Ok(2));
        assert_eq!(at("main=0 A=1 B=2 C=3 D=d"), Ok(3));
        for (running, why) in [
            ("main=0 A=1 B=b C=c D=d", "already has the new A, but not the new B, which comes first"),
            ("main=0 A=a B=b C=c D=e", "runs neither of the two versions of D"),
            ("main=0 A=a B=b C=c", "has no actor type D"),
            ("main=0 A=a B=? C=c D=d", "does not tell what code it runs for B"),
            ("main=? A=a B=b C=c D=d", "does not tell what code it runs outside the actors"),
            ("main=9 A=a B=b C=c D=d", "runs other code outside the actors"),
        ] {
            let found = at(running).unwrap_err();
            assert!(found.contains(why), "{running}: {found}");
        }
    }

    #[test]
    fn a_process_of_the_new_program_needs_nothing() {
        let (old, new) = (code("main=0 A=a B=b"), code("main=1 A=1 B=b New=n"));
        let at = |running: &str| standing(&code(running), &old, &new, &steps("A"));
        assert_eq!(at("main=1 A=1 B=b New=n"), Ok(1));
        // The code outside the actors stays the old one in a process that was upgraded.
        assert_eq!(at("main=0 A=1 B=b"), Ok(1));
        assert!(at("main=1 A=a B=b New=n").is_err());
    }

    #[test]
    fn types_that_belong_together_are_never_halfway() {
        let (old, new) = (code("main=0 A=a B=b"), code("main=0 A=1 B=2"));
        let at = |running: &str| standing(&code(running), &old, &new, &steps("A+B"));
        assert_eq!((at("main=0 A=a B=b"), at("main=0 A=1 B=2")), (Ok(0), Ok(1)));
        assert!(at("main=0 A=1 B=b").unwrap_err().contains("only some of A, B"));
    }

    #[test]
    fn a_step_is_over_when_no_old_work_is_left() {
        let reply = |text: &str| Reply { code: 0, status: "OK".into(), fields: text.lines().map(|l| l.split_once(' ').unwrap()).map(|(k, v)| (k.into(), v.into())).collect() };
        let look = |draining: u64, unhealthy: u64| unsettled(&reply(&format!("cohort A\ncandidate_unhealthy {unhealthy}\ndraining {draining}\ncohort B\ncandidate_unhealthy 9\ndraining 9")), "A");
        assert_eq!(look(0, 0), Ok(None));
        assert_eq!(look(2, 0), Ok(Some(Unsettled { draining: 2, unhealthy: 0 })));
        assert_eq!(look(0, 1), Ok(Some(Unsettled { draining: 0, unhealthy: 1 })));
        assert!(unsettled(&reply("cohort A\ncandidate_unhealthy 0"), "A").is_err());
        assert!(unsettled(&reply("cohort B\ndraining 0"), "A").is_err());
    }
}
