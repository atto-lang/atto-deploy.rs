//! What one change means for several processes that run the same cohort.
//!
//! Every process keeps its own routing, so a change is several changes and can
//! stop halfway. Running the same change again must then finish it: a process
//! that is already where the change leads is left alone.

use crate::control::{Change, Reply};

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
        })
    }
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
    if matches!(change, Change::Canary { .. } | Change::CancelCanary) {
        // Each process would decide alone, and they could end up apart.
        return Err("an automatic canary takes one process".into());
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
        Change::Canary { .. } | Change::CancelCanary => unreachable!("refused above"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Step::{Already, Run};

    fn view(stable: &str, candidate: &str, bps: u32) -> View {
        let candidate = (!candidate.is_empty()).then(|| candidate.to_string());
        View { epoch: 1, bps: Some(bps), stable: Some(stable.into()), candidate: Some(candidate), canary: false }
    }
    fn stage(sha: &str) -> Change {
        Change::Stage { sha256: sha.into(), image: "/i".into() }
    }
    const LOST: View = View { epoch: 1, bps: None, stable: None, candidate: None, canary: false };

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
    }

    #[test]
    fn reads_an_inventory() {
        let text = |body: &str| Reply::parse(&format!("atto-deploy-control/1\t0\tOK\ncohort\tc\nepoch\t4\n{body}end\n")).unwrap();
        let got = View::read(&text("candidate_bps\t0\nstable\thost\ncandidate\tnone\n"), "c").unwrap();
        assert_eq!(got, View { epoch: 4, ..view("host", "", 0) });
        let got = View::read(&text("candidate_bps\tunknown\nstable\tunknown\ncandidate\tunknown\n"), "c").unwrap();
        assert_eq!(got, View { epoch: 4, ..LOST });
        assert!(View::read(&text(""), "other").is_err());
    }
}
