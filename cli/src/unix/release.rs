//! `release`: bring a new version of a program to running processes, one step of its plan
//! after the other.
//!
//! Everything that can be checked is checked before the first change. A step stages
//! the version, gives it all actors of the type, waits until they have changed, and only
//! then promotes it. With `--steps` a canary gives it the actors, and the last step of the
//! canary waits for the same before the processes promote. Until the promotion it can be taken back, and that is what happens
//! if the actors do not change in time. After a stop between two steps every message can
//! still be read, which is what the plan is for.

use super::*;
use atto_deploy_core::release::{standing, unsettled};
use std::time::Instant;

const ALL: Change = Change::Traffic { bps: 10_000 };
const NONE: Change = Change::Traffic { bps: 0 };

fn refuse<T>(why: String) -> Result<T, Failure> {
    Err(Failure::NoAction(why))
}

/// The result of `change_all`, where 0 means that all processes have the change.
fn all(result: Result<Reply, Failure>) -> Result<(), Failure> {
    match result {
        Ok(_) | Err(Failure::Several(0)) => Ok(()),
        Err(e) => Err(e),
    }
}

pub(super) fn release(options: &Options, clients: &Clients, timeout: Duration) -> Result<Reply, Failure> {
    let limit = match options.number("--step-timeout")?.unwrap_or(120) {
        n @ 1..=86_400 => Duration::from_secs(n),
        _ => return refuse("--step-timeout needs 1 to 86400 seconds".into()),
    };
    let canary = match (options.0.contains_key("--steps"), options.0.contains_key("--samples")) {
        (false, false) => None,
        (false, true) => return refuse("--samples belongs to a canary; give --steps too".into()),
        (true, _) => {
            let (steps_bps, samples) = (canary_steps(options)?, positive(options, "--samples")?);
            // A failure can be an actor that could not change, and then the order of the plan does not hold.
            Some(Change::Canary { steps_bps, samples, step_ms: limit.as_secs() * 1000, failures: 0, held: true })
        }
    };
    let (drain, signer) = (drain_policy(options)?, signing_key(options, "--sign-with")?);
    let versions = Versions::read(options)?;
    let plan = versions.plan()?;
    if let Some(step) = plan.steps.iter().find(|s| s.actors.len() > 1) {
        let names = step.actors.join(", ");
        return refuse(format!("{names} can only switch together, which this command cannot do. Make two releases: in the first they receive the new messages, in the second they send them"));
    }

    // Where each process is. From here on `actors` has one name for each step.
    let actors: Vec<&str> = plan.steps.iter().map(|s| s.actors[0].as_str()).collect();
    let mut behind = Vec::new();
    for ((socket, _), reply) in clients.iter().zip(at_once(clients, |client| accept(client.inspect()?))) {
        let named = |why: String| Failure::NoAction(format!("{socket}: {why}"));
        let reply = reply.map_err(|e| if let Failure::NoAction(m) = e { named(m) } else { e })?;
        if canary.is_some() && reply.get("held_canary") != Some("1") {
            return Err(named("this process cannot take part in a canary that a release runs; build it with a newer runtime, or leave out --steps".into()));
        }
        let done = standing(&Code::running(&reply), &versions.old_code, &versions.new_code, &plan.steps).map_err(|m| named(format!("this process {m}")))?;
        for (at, actor) in actors.iter().enumerate() {
            let view = View::read(&reply, actor).map_err(named)?;
            let stage = Change::Stage { sha256: String::new(), image: PathBuf::new(), key_argument: 0, drain, signature: signer.as_ref().map(|_| String::new()) };
            if let Some(why) = view.refuses(&stage) {
                return Err(named(why));
            }
            if view.canary {
                return Err(named(format!("an automatic canary of {actor} is running; wait for it, or stop it with rollback")));
            }
            // An interrupted release leaves one behind in the step where it stopped. `change_all` compares it.
            if at != done && view.candidate != Some(None) {
                return Err(named(format!("a version of {actor} is staged already; promote it, or `rollback` and `abort` it first")));
            }
            let left = unsettled(&reply, actor).map_err(|m| named(format!("this process {m}")))?;
            if left.is_some() && at != done {
                return Err(named(format!("actors of {actor} are still changing to an earlier version; try again later")));
            }
        }
        behind.push(done);
    }
    if behind.iter().all(|done| *done == actors.len()) {
        eprintln!("nothing to do: every process has this version");
        return Ok(Reply { code: 0, status: "OK".into(), fields: Vec::new() });
    }
    versions.warn();

    same_platform(options, clients)?;
    let scratch = Scratch::new()?;
    let options = options.with_compiler();
    // One image has all actors, except for Java. All are built before the first change.
    let mut images: Vec<Built> = Vec::new();
    for actor in actors.iter().take(if options.java() { actors.len() } else { 1 }) {
        let built = build_source(&options, &scratch.0, Some(actor))?;
        eprintln!("built {}", built.sha256);
        images.push(built);
    }

    for (at, (step, actor)) in plan.steps.iter().zip(&actors).enumerate() {
        let built = images.get(at).unwrap_or(&images[0]);
        let sockets: Vec<&str> = clients.iter().zip(&behind).filter(|(_, done)| **done <= at).map(|((socket, _), _)| *socket).collect();
        if sockets.is_empty() {
            continue;
        }
        let waiting: Vec<_> = sockets.iter().map(|s| (*s, Client::to(s, timeout))).collect();
        println!("step\t{actor}");
        eprintln!("step {} of {}: {actor}", at + 1, actors.len());
        if let Some(why) = &step.no_canary {
            let once = if canary.is_some() { "no canary for this type, it changes at once: " } else { "" };
            eprintln!("warning: {once}while its actors change, {why}. Such messages are refused");
        }
        let signature = signer.as_ref().map(|key| key.sign(&built.sha256, actor));
        let stage = Change::Stage { sha256: built.sha256.clone(), image: built.image.clone(), key_argument: 0, drain, signature };
        let refused = |e| match e {
            Failure::NoAction(m) => m,
            _ => "not every process took the new version".into(),
        };
        let staged = all(change_all(&waiting, actor, &stage, true)).map_err(refused);
        if let Some(canary) = canary.as_ref().filter(|_| step.no_canary.is_none()) {
            let ended = staged.and_then(|()| match canary_together(&waiting, actor, canary, true) {
                Ok(_) | Err(Failure::Several(0)) => Ok(None),
                // Nobody has it. A canary that did not start leaves the version staged.
                Err(Failure::Several(1)) => Err(format!("the canary of {actor} did not pass")),
                Err(Failure::NoAction(m)) => Err(m),
                Err(other) => Ok(Some(other)),
            });
            match ended {
                Ok(None) => continue,
                Ok(Some(e)) => {
                    eprintln!("not every process promoted the new {actor}. Run the same command again to go on");
                    return Err(e);
                }
                Err(why) => {
                    eprintln!("{why}; the release stops");
                    let clean = take_back(&waiting, actor);
                    return Err(stopped(at, &actors, clean));
                }
            }
        }
        let moved = staged.and_then(|()| all(change_all(&waiting, actor, &ALL, true)).map_err(refused));
        if let Err(why) = moved.and_then(|()| settle(&waiting, actor, limit)) {
            eprintln!("{why}; taking the new {actor} back");
            let clean = take_back(&waiting, actor);
            return Err(stopped(at, &actors, clean));
        }
        if let Err(e) = all(change_all(&waiting, actor, &Change::Promote, true)) {
            if let Failure::NoAction(m) | Failure::Unknown(m) = &e {
                eprintln!("{m}");
            }
            eprintln!("the new {actor} has all actors, but is not promoted everywhere. Run the same command again to go on");
            return Err(Failure::Several(4));
        }
    }
    let fields = actors.iter().map(|name| ("released".to_string(), name.to_string())).collect();
    Ok(Reply { code: 0, status: "OK".into(), fields })
}

/// What still keeps a type from the end of its step in this process, for the operator.
pub(super) fn unfinished(reply: &Reply, actor: &str) -> Option<String> {
    match unsettled(reply, actor) {
        Ok(None) => None,
        Ok(Some(u)) if u.unhealthy > 0 => Some(format!("{} still finish old work, {} did not change or failed", u.draining, u.unhealthy)),
        Ok(Some(u)) => Some(format!("{} still finish old work", u.draining)),
        Err(m) => Some(format!("this process {m}")),
    }
}

/// Waits until every actor of the type has changed in every process.
fn settle(clients: &Clients, actor: &str, limit: Duration) -> Result<(), String> {
    let (started, mut shown) = (Instant::now(), String::new());
    loop {
        let mut left = Vec::new();
        for ((socket, _), answer) in clients.iter().zip(at_once(clients, Client::inspect)) {
            match answer {
                Ok(reply) => left.extend(unfinished(&reply, actor).map(|m| format!("{socket}: {m}"))),
                Err(e) => left.push(format!("{socket} does not answer: {e}")),
            }
        }
        if left.is_empty() {
            return Ok(());
        }
        let now = left.join("; ");
        if started.elapsed() >= limit {
            return Err(format!("not over after {} seconds: {now}", limit.as_secs()));
        }
        if now != shown {
            eprintln!("waiting: {now}");
            shown = now;
        }
        std::thread::sleep(Duration::from_millis(if started.elapsed().as_secs() < 2 { 50 } else { 500 }));
    }
}

/// Moves the actors back and drops the version, where it was staged. False if that did
/// not work everywhere. A version whose state cannot go back stays, for an operator to decide.
fn take_back(clients: &Clients, actor: &str) -> bool {
    let results = at_once(clients, |client| -> Result<(), Failure> {
        for attempt in 0.. {
            let seen = view(client, actor)?;
            if seen.candidate == Some(None) {
                break;
            }
            let change = if seen.bps == Some(0) { &Change::Abort } else { &NONE };
            match apply(client, actor, seen.epoch, change) {
                Ok(_) => {}
                // `abort` waits for the actors that the rollback moves.
                Err(Failure::Refused(reply)) if reply.status == "BUSY" && attempt < 60 => std::thread::sleep(Duration::from_millis(500)),
                Err(e) => return Err(e),
            }
        }
        Ok(())
    });
    for ((socket, _), result) in clients.iter().zip(&results) {
        if let Err(e) = result {
            eprintln!("{socket}: the new {actor} is still staged: {}", say(e));
        }
    }
    results.iter().all(Result::is_ok)
}

/// What an operator has to know after a stop in step `at`.
fn stopped(at: usize, actors: &[&str], clean: bool) -> Failure {
    let (done, left) = actors.split_at(at);
    if clean {
        eprintln!("{} kept the old version", left.join(", "));
    }
    if !done.is_empty() {
        eprintln!(
            "{} have the new version. All messages can be read in this state. Run the same command again to go on, or swap --from and --source to go back",
            done.join(", ")
        );
    }
    Failure::Several(if clean && done.is_empty() { 1 } else { 4 })
}
