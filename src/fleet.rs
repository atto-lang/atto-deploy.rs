//! What one change means for several processes that run the same cohort.
//!
//! Every process keeps its own routing, so a change is several changes and can
//! stop halfway. Running the same change again must then finish it: a process
//! that is already where the change leads is left alone.

use crate::control::{Change, DrainPolicy, Reply};

/// One cohort of one process, from its `inspect` reply. `None` means that the
/// process does not know, because its host changed the routing itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub epoch: u64,
    pub bps: Option<u32>,
    pub stable: Option<String>,
    pub candidate: Option<Option<String>>,
    /// An automatic canary owns the routing.
    pub canary: bool,
    /// The constructor argument that chooses the candidate's actors, or 0.
    pub key_argument: u64,
    /// The process can choose actors by a constructor argument.
    pub knows_keys: bool,
    /// What the candidate was staged with.
    pub drain: DrainPolicy,
    /// The process can take a drain policy for one deploy.
    pub knows_drain: bool,
    /// How many keys the process trusts for this cohort. 0: it checks no signatures.
    pub trusted_keys: u64,
    /// The process can run a staged version on copies of its messages.
    pub compares: bool,
    /// The process can go back to the state that it kept from before an upgrade.
    pub restores: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Run,
    Already,
}

impl View {
    pub fn read(inventory: &Reply, cohort: &str) -> Result<Self, String> {
        let fields = inventory.cohort(cohort).ok_or_else(|| format!("no cohort named '{cohort}'"))?;
        let get = |key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        let image = |key: &str| get(key).filter(|v| *v != "unknown").map(str::to_string);
        Ok(Self {
            epoch: get("epoch").and_then(|v| v.parse().ok()).ok_or("the process did not report a routing epoch")?,
            bps: get("candidate_bps").and_then(|v| v.parse().ok()),
            stable: image("stable"),
            candidate: image("candidate").map(|v| (v != "none").then_some(v)),
            canary: matches!(get("canary"), Some("running" | "rolling-back")),
            key_argument: match get("key") {
                None => 0,
                Some(key) => key.strip_prefix("argument:").and_then(|n| n.parse().ok()).ok_or("the process chooses actors in a way that this command does not know")?,
            },
            knows_keys: inventory.get("rollout_key") == Some("1"),
            drain: match get("drain") {
                None => DrainPolicy::Process,
                Some(policy) => DrainPolicy::parse(policy).ok_or("the process has a drain policy that this command does not know")?,
            },
            knows_drain: inventory.get("drain_policy") == Some("1"),
            trusted_keys: get("trusted_keys").map_or(Ok(0), str::parse).map_err(|_| "the process did not say how many keys it trusts")?,
            compares: inventory.get("compare") == Some("1"),
            restores: inventory.get("restore") == Some("1"),
        })
    }

    fn cannot_compare(&self) -> Option<&'static str> {
        match self {
            Self { compares: false, .. } => Some("this process cannot compare versions; build it with a newer runtime"),
            Self { canary: true, .. } => Some("an automatic canary is running"),
            Self { candidate: Some(Some(_)), bps: Some(0), .. } => None,
            Self { candidate: Some(Some(_)), .. } => Some("actors run the new version already"),
            _ => Some("there is no staged version to compare with"),
        }
    }

    /// Why this process cannot take the change at all.
    pub fn refuses(&self, change: &Change) -> Option<String> {
        if matches!(change, Change::Compare { .. }) {
            return self.cannot_compare().map(str::to_string);
        }
        if matches!(change, Change::Restore { .. }) && self.canary {
            return Some("a canary is running; end it with rollback first, and then repeat this with --lose-changes".into());
        }
        if matches!(change, Change::Restore { .. }) && !self.restores {
            return Some("this process cannot go back to the state from before an upgrade by request; build it with a newer runtime, or use rollback without --lose-changes".into());
        }
        let Change::Stage { key_argument, drain, signature, .. } = change else { return None };
        if self.trusted_keys > 0 && signature.is_none() {
            return Some("this process takes only signed images; give --sign-with or --signature".into());
        }
        if *key_argument > 0 && !self.knows_keys {
            return Some("this process cannot choose actors by --key-argument; build it with a newer runtime".into());
        }
        (*drain != DrainPolicy::Process && !self.knows_drain)
            .then(|| "this process cannot take a --drain-policy; start it with --actor-drain-policy, or build it with a newer runtime".into())
    }
}

/// The change as this process takes it. One that checks no signatures refuses
/// them, so that nobody believes they were checked. True if one was left out.
pub fn fitted(change: &Change, view: &View) -> (Change, bool) {
    let mut change = change.clone();
    let left_out = match &mut change {
        Change::Stage { signature, .. } if view.trusted_keys == 0 => signature.take().is_some(),
        _ => false,
    };
    (change, left_out)
}

/// The position, counted from 1, of the constructor argument called `name`, from
/// the `inspect` reply of each process. Names are resolved here and not in the
/// process, so every process is told the same position or none is asked.
pub fn argument_position(name: &str, cohort: &str, inventories: &[Reply]) -> Result<u64, String> {
    let mut agreed = None;
    for inventory in inventories {
        let fields = inventory.cohort(cohort).ok_or_else(|| format!("no cohort named '{cohort}'"))?;
        let arguments = fields.iter().find(|(key, _)| key == "arguments").map(|(_, list)| list.as_str());
        let arguments = arguments.ok_or("this process does not tell the names of constructor arguments; give the position, such as --key-argument 1, or build it with a newer compiler")?;
        let found = arguments.split(',').filter_map(|each| each.split_once(':')).zip(1..).find(|((each, _), _)| *each == name);
        let Some(((_, kind), position)) = found else {
            return Err(format!("the constructor of '{cohort}' has no argument '{name}'; its arguments: {arguments}"));
        };
        if !["int", "String"].contains(&kind) {
            return Err(format!("argument '{name}' of '{cohort}' is neither an int nor a String"));
        }
        if *agreed.get_or_insert(position) != position {
            return Err(format!("argument '{name}' of '{cohort}' has different positions in these processes"));
        }
    }
    agreed.ok_or_else(|| "no process".into())
}

/// Going back must not wait for agreement between the processes.
pub fn is_rollback(change: &Change) -> bool {
    matches!(change, Change::Traffic { bps: 0 })
}

/// Decide for each process, or refuse the change for all of them.
pub fn plan(change: &Change, views: &[View]) -> Result<Vec<Step>, String> {
    if is_rollback(change) {
        let already = |v: &View| v.bps == Some(0) && !v.canary;
        return Ok(views.iter().map(|v| if already(v) { Step::Already } else { Step::Run }).collect());
    }
    if matches!(change, Change::Canary { held: false, .. } | Change::CancelCanary | Change::ContinueCanary) {
        // Each process would decide alone, and they could end up apart.
        return Err("only a held canary can run in several processes".into());
    }
    if let Some(why) = views.iter().find_map(|v| v.refuses(change)) {
        return Err(why);
    }
    if views.iter().any(|v| v.canary) {
        return Err("an automatic canary is running; wait for it, or stop it with rollback".into());
    }
    let mut known = Vec::new();
    for v in views {
        match (&v.stable, &v.candidate, v.bps) {
            (Some(stable), Some(candidate), Some(bps)) => known.push((stable, candidate.as_ref(), bps)),
            _ => return Err("a process does not know its own routing, because its host changed it".into()),
        }
    }
    let mut candidates: Vec<&String> = known.iter().filter_map(|k| k.1).collect();
    candidates.sort();
    candidates.dedup();
    if candidates.len() > 1 {
        return Err("the processes have different new versions staged".into());
    }
    // With other keys, the same share would reach other customers. Dropping the
    // version is the way out, so that stays possible.
    let mut keys: Vec<u64> = views.iter().filter(|v| matches!(v.candidate, Some(Some(_)))).map(|v| v.key_argument).collect();
    if let Change::Stage { key_argument, .. } = change {
        keys.push(*key_argument);
    }
    keys.dedup();
    if keys.len() > 1 && !matches!(change, Change::Abort) {
        return Err("the new version is staged with another --key-argument; abort it first".into());
    }
    // Otherwise actors would lose work in some processes only.
    let mut drains: Vec<DrainPolicy> = views.iter().filter(|v| matches!(v.candidate, Some(Some(_)))).map(|v| v.drain).collect();
    if let Change::Stage { drain, .. } = change {
        drains.push(*drain);
    }
    drains.dedup();
    if drains.len() > 1 && !matches!(change, Change::Abort) {
        return Err("the new version is staged with another --drain-policy; abort it first".into());
    }
    let candidate = candidates.first().copied();
    // A process that was already promoted runs the others' candidate.
    let promoted = |k: &(&String, Option<&String>, u32)| k.1.is_none() && Some(k.0) == candidate;
    let promoting = matches!(change, Change::Promote);
    let mut stables = known.iter().filter(|k| !(promoting && promoted(k))).map(|k| k.0);
    let first = stables.next();
    if stables.any(|s| Some(s) != first) {
        return Err("the processes run different current versions".into());
    }
    let step = |already: bool| if already { Step::Already } else { Step::Run };
    match change {
        // Also after the version was dropped: an actor keeps its earlier state for a while.
        Change::Compare { .. } | Change::Restore { .. } => Ok(vec![Step::Run; views.len()]),
        Change::Stage { sha256, .. } => {
            if candidate.is_some_and(|c| c != sha256) {
                return Err("another new version is already staged".into());
            }
            Ok(known.iter().map(|k| step(k.1.is_some())).collect())
        }
        Change::Traffic { bps } => {
            if candidate.is_none() || known.iter().any(|k| k.1.is_none()) {
                return Err("the new version is not staged in every process".into());
            }
            Ok(known.iter().map(|k| step(k.2 == *bps)).collect())
        }
        Change::Promote => {
            if candidate.is_none() {
                return Err("no process has a new version staged".into());
            }
            if known.iter().any(|k| k.1.is_none() && !promoted(k)) {
                return Err("the new version is not staged in every process".into());
            }
            if known.iter().any(|k| k.1.is_some() && k.2 != 10_000) {
                return Err("the new version does not have 100 percent in every process".into());
            }
            Ok(known.iter().map(|k| step(k.1.is_none())).collect())
        }
        Change::Abort => {
            if known.iter().any(|k| k.2 != 0) {
                return Err("the new version still has traffic; run rollback first".into());
            }
            Ok(known.iter().map(|k| step(k.1.is_none())).collect())
        }
        Change::Canary { .. } => {
            if candidate.is_none() || known.iter().any(|k| k.1.is_none()) {
                return Err("the new version is not staged in every process".into());
            }
            if known.iter().any(|k| k.2 != 0) {
                return Err("the new version already has traffic; run rollback first".into());
            }
            Ok(vec![Step::Run; known.len()])
        }
        Change::CancelCanary | Change::ContinueCanary => unreachable!("refused above"),
    }
}

/// What one process says about a canary that is moved together with others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub epoch: u64,
    /// `running`, `rolling-back`, `promoted`, `rolled-back` or `halted`.
    pub phase: String,
    /// Counted from 1.
    pub step: u32,
    /// The step has passed here.
    pub waiting: bool,
    pub failures: u64,
}

impl Progress {
    /// `None`: the process has no canary of this cohort (any more).
    pub fn read(inventory: &Reply, cohort: &str) -> Option<Self> {
        let fields = inventory.cohort(cohort)?;
        let get = |key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        Some(Self {
            epoch: get("epoch")?.parse().ok()?,
            phase: get("canary")?.to_string(),
            step: get("canary_step")?.split('/').next()?.parse().ok()?,
            waiting: get("canary_waiting") == Some("1"),
            failures: get("canary_failures")?.parse().ok()?,
        })
    }
    pub fn promoted(&self) -> bool {
        self.phase == "promoted"
    }
    /// The process is done with its canary, one way or the other.
    pub fn over(&self) -> bool {
        !matches!(self.phase.as_str(), "running" | "rolling-back")
    }
}

/// What to do next with canaries that run in several processes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// Release these, in the order of the processes. Perhaps none.
    Release(Vec<bool>),
    /// Take the new version back everywhere.
    Stop(String),
    Promoted,
}

/// A step is over when it has passed in every process. This looks only at where
/// the processes are now, so a release that was lost is simply sent again.
pub fn next(seen: &[Progress], allowed_failures: u64) -> Next {
    if seen.iter().all(Progress::promoted) {
        return Next::Promoted;
    }
    if let Some(p) = seen.iter().find(|p| p.phase != "running" && !p.promoted()) {
        return Next::Stop(format!("a process took the new version back in step {}", p.step));
    }
    let failures = seen.iter().fold(0u64, |sum, p| sum.saturating_add(p.failures));
    if failures > allowed_failures {
        return Next::Stop(format!("{failures} failures in all processes together"));
    }
    let passed = |step: u32| seen.iter().all(|p| p.promoted() || p.step > step || (p.step == step && p.waiting));
    Next::Release(seen.iter().map(|p| !p.promoted() && p.waiting && passed(p.step)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use Step::{Already, Run};

    fn view(stable: &str, candidate: &str, bps: u32) -> View {
        let candidate = (!candidate.is_empty()).then(|| candidate.to_string());
        View { epoch: 1, bps: Some(bps), stable: Some(stable.into()), candidate: Some(candidate), canary: false, key_argument: 0, knows_keys: true, drain: DrainPolicy::Process, knows_drain: true, trusted_keys: 0, compares: true, restores: true }
    }
    fn stage(sha: &str) -> Change {
        Change::Stage { sha256: sha.into(), image: "/i".into(), key_argument: 0, drain: DrainPolicy::Process, signature: None }
    }
    const LOST: View = View { epoch: 1, bps: None, stable: None, candidate: None, canary: false, key_argument: 0, knows_keys: true, drain: DrainPolicy::Process, knows_drain: true, trusted_keys: 0, compares: true, restores: true };

    #[test]
    fn all_processes_choose_by_the_same_key() {
        let keyed = |key_argument| View { key_argument, ..view("a", "b", 0) };
        let stage = |key_argument| Change::Stage { sha256: "b".into(), image: "/i".into(), key_argument, drain: DrainPolicy::Process, signature: None };
        assert_eq!(plan(&stage(1), &[keyed(1), view("a", "", 0)]).unwrap(), [Already, Run]);
        for (change, views) in [
            (stage(1), [keyed(2), view("a", "", 0)]),
            (stage(0), [keyed(1), view("a", "", 0)]),
            (stage(1), [view("a", "", 0), View { knows_keys: false, ..view("a", "", 0) }]),
            (Change::Traffic { bps: 1 }, [keyed(1), keyed(0)]),
            (Change::Traffic { bps: 1 }, [keyed(1), keyed(2)]),
            (held(), [keyed(1), keyed(2)]),
        ] {
            assert!(plan(&change, &views).is_err(), "{change:?} {views:?}");
        }
        assert_eq!(plan(&Change::Abort, &[keyed(1), keyed(2)]).unwrap(), [Run, Run]);
        assert_eq!(plan(&Change::Traffic { bps: 0 }, &[View { bps: Some(5), ..keyed(1) }, keyed(2)]).unwrap(), [Run, Already]);
    }

    #[test]
    fn all_processes_treat_late_actors_the_same() {
        use DrainPolicy::{Cancel, Process, RollBack};
        let staged = |drain| View { drain, ..view("a", "b", 0) };
        let stage = |drain| Change::Stage { sha256: "b".into(), image: "/i".into(), key_argument: 0, drain, signature: None };
        let old = View { knows_drain: false, ..view("a", "", 0) };
        assert_eq!(plan(&stage(Cancel), &[staged(Cancel), view("a", "", 0)]).unwrap(), [Already, Run]);
        assert_eq!(plan(&stage(Process), &[view("a", "", 0), old.clone()]).unwrap(), [Run, Run]);
        for (change, views) in [
            (stage(Cancel), [staged(RollBack), view("a", "", 0)]),
            (stage(Process), [staged(Cancel), view("a", "", 0)]),
            (stage(Cancel), [view("a", "", 0), old.clone()]),
            (stage(RollBack), [view("a", "", 0), old]),
            (Change::Traffic { bps: 1 }, [staged(Cancel), staged(Process)]),
            (held(), [staged(Cancel), staged(RollBack)]),
        ] {
            assert!(plan(&change, &views).is_err(), "{change:?} {views:?}");
        }
        assert_eq!(plan(&Change::Abort, &[staged(Cancel), staged(Process)]).unwrap(), [Run, Run]);
        assert_eq!(plan(&Change::Traffic { bps: 0 }, &[View { bps: Some(5), ..staged(Cancel) }, staged(Process)]).unwrap(), [Run, Already]);
    }

    #[test]
    fn a_name_becomes_one_position_in_every_process() {
        let told = |lines: &str| Reply::parse(&format!("atto-deploy-control/1\t0\tOK\ncohort\tother\narguments\tx:int\ncohort\tc\n{lines}end\n")).unwrap();
        let two = told("arguments\tcustomer:String,number:int,list:other\n");
        let find = |name: &str, processes: &[Reply]| argument_position(name, "c", processes);
        assert_eq!(find("customer", &[two.clone(), two.clone()]), Ok(1));
        assert_eq!(find("number", &[two.clone(), told("arguments\tid:int,number:int\n")]), Ok(2));
        for (name, processes) in [
            ("x", vec![two.clone()]),
            ("list", vec![two.clone()]),
            ("Customer", vec![two.clone()]),
            ("none", vec![told("arguments\tnone\n")]),
            ("customer", vec![two.clone(), told("")]),
            ("customer", vec![two.clone(), told("arguments\tnumber:int,customer:String\n")]),
            ("customer", vec![]),
        ] {
            assert!(find(name, &processes).is_err(), "{name} {processes:?}");
        }
        assert!(argument_position("customer", "d", &[two]).is_err());
    }

    #[test]
    fn a_half_finished_change_is_finished_by_running_it_again() {
        let half = [view("a", "b", 0), view("a", "", 0)];
        assert_eq!(plan(&stage("b"), &half).unwrap(), [Already, Run]);
        assert_eq!(plan(&Change::Abort, &half).unwrap(), [Run, Already]);
        let half = [view("a", "b", 1000), view("a", "b", 0)];
        assert_eq!(plan(&Change::Traffic { bps: 1000 }, &half).unwrap(), [Already, Run]);
        let half = [view("b", "", 0), view("a", "b", 10_000)];
        assert_eq!(plan(&Change::Promote, &half).unwrap(), [Already, Run]);
    }

    #[test]
    fn processes_that_disagree_are_refused() {
        for (change, views) in [
            (stage("c"), [view("a", "b", 0), view("a", "", 0)]),
            (stage("c"), [view("a", "", 0), view("b", "", 0)]),
            (Change::Traffic { bps: 1 }, [view("a", "b", 0), view("a", "c", 0)]),
            (Change::Traffic { bps: 1 }, [view("a", "b", 0), view("a", "", 0)]),
            (Change::Traffic { bps: 1 }, [view("b", "", 0), view("a", "b", 10_000)]),
            (Change::Promote, [view("a", "b", 10_000), view("a", "b", 5000)]),
            (Change::Promote, [view("a", "b", 10_000), view("a", "", 0)]),
            (Change::Promote, [view("a", "b", 10_000), view("c", "b", 10_000)]),
            (Change::Promote, [view("a", "", 0), view("a", "", 0)]),
            (Change::Abort, [view("a", "b", 0), view("a", "b", 100)]),
            (Change::Promote, [view("a", "b", 10_000), LOST]),
        ] {
            assert!(plan(&change, &views).is_err(), "{change:?} {views:?}");
        }
    }

    #[test]
    fn rollback_needs_no_agreement() {
        let views = [view("a", "b", 1000), view("x", "y", 10_000), view("a", "", 0), LOST];
        assert_eq!(plan(&Change::Traffic { bps: 0 }, &views).unwrap(), [Run, Run, Already, Run]);
    }

    #[test]
    fn a_running_canary_yields_only_to_rollback() {
        let views = [View { canary: true, ..view("a", "b", 0) }, view("a", "b", 0)];
        assert!(plan(&Change::Abort, &views).is_err());
        assert_eq!(plan(&Change::Traffic { bps: 0 }, &views).unwrap(), [Run, Already]);
        assert!(plan(&Change::Restore { lose: 9 }, &views).is_err());
        // One that has the version no more may still have the state from before it.
        assert_eq!(plan(&Change::Restore { lose: 9 }, &[view("a", "b", 1000), view("a", "", 0)]).unwrap(), [Run, Run]);
    }

    #[test]
    fn reads_an_inventory() {
        let text = |body: &str| Reply::parse(&format!("atto-deploy-control/1\t0\tOK\nrollout_key\t1\ndrain_policy\t1\ncompare\t1\nrestore\t1\ncohort\tc\nepoch\t4\n{body}end\n")).unwrap();
        let got = View::read(&text("candidate_bps\t0\nstable\thost\ncandidate\tnone\n"), "c").unwrap();
        assert_eq!(got, View { epoch: 4, ..view("host", "", 0) });
        let got = View::read(&text("candidate_bps\tunknown\nstable\tunknown\ncandidate\tunknown\n"), "c").unwrap();
        assert_eq!(got, View { epoch: 4, ..LOST });
        let keyed = |key: &str| View::read(&text(&format!("candidate_bps\t0\nstable\ta\ncandidate\tb\nkey\t{key}\n")), "c");
        assert_eq!(keyed("argument:2").unwrap(), View { epoch: 4, key_argument: 2, ..view("a", "b", 0) });
        assert!(keyed("name:customer").is_err());
        let drains = |policy: &str| View::read(&text(&format!("candidate_bps\t0\nstable\ta\ncandidate\tb\ndrain\t{policy}\n")), "c");
        assert_eq!(drains("cancel").unwrap(), View { epoch: 4, drain: DrainPolicy::Cancel, ..view("a", "b", 0) });
        assert!(drains("wait").is_err());
        assert!(View::read(&text(""), "other").is_err());
        let older = Reply::parse("atto-deploy-control/1\t0\tOK\ncohort\tc\nepoch\t4\nend\n").unwrap();
        let older = View::read(&older, "c").unwrap();
        assert!(!older.knows_keys && !older.knows_drain);
        assert!(older.refuses(&Change::Restore { lose: 1 }).is_some() && older.refuses(&Change::Traffic { bps: 0 }).is_none());
    }

    fn held() -> Change {
        Change::Canary { steps_bps: vec![10_000], samples: 1, step_ms: 1, failures: 0, held: true }
    }

    #[test]
    fn a_canary_of_several_processes_needs_the_same_versions_and_no_traffic() {
        assert_eq!(plan(&held(), &[view("a", "b", 0), view("a", "b", 0)]).unwrap(), [Run, Run]);
        for views in [
            [view("a", "b", 0), view("a", "", 0)],
            [view("a", "b", 0), view("a", "c", 0)],
            [view("a", "b", 0), view("c", "b", 0)],
            [view("a", "b", 0), view("a", "b", 100)],
            [view("a", "b", 0), View { canary: true, ..view("a", "b", 0) }],
            [view("a", "", 0), view("a", "", 0)],
            [view("a", "b", 0), LOST],
        ] {
            assert!(plan(&held(), &views).is_err(), "{views:?}");
        }
    }

    fn at(step: u32, waiting: bool) -> Progress {
        Progress { epoch: 1, phase: "running".into(), step, waiting, failures: 0 }
    }
    fn phase(name: &str) -> Progress {
        Progress { phase: name.into(), ..at(3, false) }
    }

    #[test]
    fn a_step_ends_when_it_has_passed_everywhere() {
        assert_eq!(next(&[at(1, true), at(1, false)], 0), Next::Release(vec![false, false]));
        assert_eq!(next(&[at(1, true), at(1, true)], 0), Next::Release(vec![true, true]));
        // The second release was lost: only that process gets it again.
        assert_eq!(next(&[at(2, false), at(1, true)], 0), Next::Release(vec![false, true]));
        assert_eq!(next(&[at(2, true), at(1, true)], 0), Next::Release(vec![false, true]));
        assert_eq!(next(&[phase("promoted"), at(3, true)], 0), Next::Release(vec![false, true]));
        assert_eq!(next(&[phase("promoted"), at(3, false)], 0), Next::Release(vec![false, false]));
        assert_eq!(next(&[phase("promoted"), phase("promoted")], 0), Next::Promoted);
    }

    #[test]
    fn one_bad_process_stops_all_of_them() {
        for end in ["rolled-back", "rolling-back", "halted"] {
            assert!(matches!(next(&[at(1, true), phase(end)], 9), Next::Stop(_)), "{end}");
            assert!(matches!(next(&[phase("promoted"), phase(end)], 9), Next::Stop(_)), "{end}");
        }
        // Failures count together, although each process knows only its own.
        let one = Progress { failures: 1, ..at(1, true) };
        assert_eq!(next(&[one.clone(), one.clone()], 2), Next::Release(vec![true, true]));
        assert!(matches!(next(&[one.clone(), one], 1), Next::Stop(_)));
    }
}
