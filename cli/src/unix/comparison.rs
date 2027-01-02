//! `compare`: run a staged version on copies of the messages that the processes
//! handle anyway, and say how often it behaved differently. No actor runs the new
//! version, and nothing that it does leaves its copy.

use super::*;
use std::collections::BTreeSet;
use std::time::Instant;

/// What can come of one receive, in the order of the output. All but the first are differences.
const RESULTS: [&str; 5] = ["same", "state", "messages", "failed", "repaired"];

#[derive(Clone, Default)]
struct Counts {
    compared: u64,
    wanted: u64,
    results: [u64; 5],
    left_out: u64,
    fields: BTreeSet<String>,
}

impl Counts {
    /// From the lines of the cohort. `None`: there is no comparison.
    fn read(reply: &Reply) -> Option<Self> {
        let number = |key: &str| reply.get(&format!("comparison_{key}")).and_then(|n| n.parse().ok());
        let (compared, wanted) = reply.get("comparison")?.split_once('/')?;
        let mut results = [0; 5];
        for (count, name) in results.iter_mut().zip(RESULTS) {
            *count = number(name)?;
        }
        Some(Self {
            compared: compared.parse().ok()?,
            wanted: wanted.parse().ok()?,
            results,
            left_out: number("left_out")?,
            fields: reply.get("comparison_field").map(str::to_string).into_iter().collect(),
        })
    }
    fn add(mut self, other: &Self) -> Self {
        self.compared += other.compared;
        self.wanted += other.wanted;
        self.left_out += other.left_out;
        self.results.iter_mut().zip(other.results).for_each(|(sum, n)| *sum += n);
        self.fields.extend(other.fields.iter().cloned());
        self
    }
    fn reply(&self, status: &str) -> Reply {
        let mut fields = vec![("compared".to_string(), format!("{}/{}", self.compared, self.wanted))];
        fields.extend(RESULTS.iter().zip(self.results).map(|(name, n)| (name.to_string(), n.to_string())));
        fields.push(("left_out".into(), self.left_out.to_string()));
        fields.extend(self.fields.iter().map(|name| ("field".to_string(), name.clone())));
        Reply { code: u32::from(status != "OK"), status: status.into(), fields }
    }
}

pub(super) fn compare(options: &Options, clients: &Clients, change: &Change) -> Result<Reply, Failure> {
    let cohort = options.need("--cohort")?;
    let limit = match options.number("--wait")?.unwrap_or(120) {
        n @ 1..=86_400 => Duration::from_secs(n),
        _ => return Err(Failure::NoAction("--wait needs 1 to 86400 seconds".into())),
    };
    let named = |socket: &str, e: Failure| match e {
        Failure::NoAction(m) => Failure::NoAction(format!("{socket}: {m}")),
        other => other,
    };
    let mut views = Vec::new();
    for ((socket, _), seen) in clients.iter().zip(at_once(clients, |client| view(client, cohort))) {
        views.push(seen.map_err(|e| named(socket, e))?);
    }
    plan(change, &views).map_err(Failure::NoAction)?;
    for ((socket, client), seen) in clients.iter().zip(&views) {
        apply(client, cohort, seen.epoch, change).map_err(|e| named(socket, e))?;
    }

    let start = Instant::now();
    let mut shown = 0;
    loop {
        let mut each = Vec::new();
        for ((socket, _), reply) in clients.iter().zip(at_once(clients, |client| accept(client.inspect()?))) {
            let reply = reply.map_err(|e| named(socket, e))?;
            let fields = reply.cohort(cohort).unwrap_or_default().to_vec();
            let counts = Counts::read(&Reply { fields, ..reply });
            each.push(counts.ok_or_else(|| Failure::NoAction(format!("{socket}: the comparison was ended by another change of '{cohort}'")))?);
        }
        let all = each.iter().fold(Counts::default(), Counts::add);
        let over = all.compared == all.wanted;
        if !over && start.elapsed() < limit {
            if all.compared != shown {
                eprintln!("{} of {} messages compared", all.compared, all.wanted);
                shown = all.compared;
            }
            std::thread::sleep(Duration::from_millis(500));
            continue;
        }
        if clients.len() > 1 {
            for ((socket, _), counts) in clients.iter().zip(&each) {
                println!("process\t{socket}");
                print(&counts.reply("OK"));
            }
            println!("all\t{}", clients.len());
        }
        if !over {
            eprintln!("too few messages in {} s; the comparison goes on in the process, and `inspect` shows it", limit.as_secs());
        }
        eprintln!("the version is still staged: go on with `canary` or `traffic`, or drop it with `abort`");
        let status = match all.results[1..].iter().any(|n| *n > 0) {
            true => "DIFFERENT",
            false if !over => "TOO_FEW",
            false => return Ok(all.reply("OK")),
        };
        print(&all.reply(status));
        return Err(Failure::Several(1));
    }
}
