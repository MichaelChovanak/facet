//! `--settlement-headless`: the settlement without rendering. The same
//! reducer, scheduler, context builder and providers as the game; movement
//! is the reducer's coarse stepping instead of engine bodies. For logical
//! population benchmarks and unattended recordings.
//!
//! - `--settlement-population N` (24: the Ashgrove village; any other
//!   number: a synthetic town of N residents in households of four, plus
//!   the four visitors, on a coarse map)
//! - `--settlement-bench-seconds S` (60): real seconds to run
//! - `--settlement-bench-fast`: run steps as fast as possible instead of at
//!   the configured rate (reasoning budgets still run on real time, so the
//!   share of people who get model reasoning falls)
//! - `--settlement-provider mock|off|local|live`, `--settlement-mock-latency MS`,
//!   `--settlement-model NAME`
//! - `--settlement-bench-out FILE`: also write the report as JSON
//! - `--settlement-fire-at S`: start the fire S real seconds in
//! - `--settlement-chatter S`: every S real seconds the player walks up to
//!   the next resident in turn and asks them something in free text (a
//!   dialogue job: player-facing reasoning load)
//! - `--settlement-memory`: don't record to SQLite
//! - `--settlement-replay PATH`: instead, replay a recording through the
//!   reducer (no provider), print the checkpoint report, exit 0 if every
//!   checkpoint matched
//!
//! What this measures is a reduced simulation: the same rules for every
//! person, but coarse movement and a global reasoning allowance of twelve
//! calls a minute however many people there are. A large run is a test of
//! the rules' cost, not a town of individually deliberating citizens.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use facet::settlement::context;
use facet::settlement::events::{Change, Input};
use facet::settlement::persistence::{FailAfter, SqliteStore};
use facet::settlement::plugin::Settlement;
use facet::settlement::reasoning::budget::Finished;
use facet::settlement::reasoning::runtime::Mode;
use facet::settlement::sim::{Movement, Sim};
use facet::settlement::world::AgentKind;
use serde_json::json;

use super::{Options, arg, config, flag, reasoning, scenario};

fn pct(v: &mut [f32], q: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[((v.len() - 1) as f32 * q).round() as usize]
}

fn working_set_mb() -> Option<f64> {
    let pid = std::process::id();
    let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &format!("(Get-Process -Id {pid}).WorkingSet64")]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().ok().map(|b| b / 1048576.0)
}

pub fn run(o: &Options) {
    // --settlement-replay PATH: verify a recording and stop.
    if let Some(path) = &o.replay {
        let rec = facet::settlement::persistence::read_recording(path).unwrap_or_else(|e| {
            eprintln!("can't replay {}: {e}", path.display());
            std::process::exit(2)
        });
        let t = Instant::now();
        let (sim, report) = facet::settlement::persistence::replay(&rec);
        println!("{}", serde_json::to_string_pretty(&json!({"recording": path.display().to_string(), "replay_ms": t.elapsed().as_millis() as u64, "sim_time_end": sim.now.label(), "report": report})).unwrap());
        std::process::exit(if report.mismatches.is_empty() && report.matched == report.checkpoints { 0 } else { 1 });
    }
    let n: usize = arg("--settlement-population").unwrap_or(24);
    let secs: f32 = arg("--settlement-bench-seconds").unwrap_or(60.0);
    let fast = flag("--settlement-bench-fast");
    let spec = if n == 24 { scenario::village(o.case, o.seed) } else { scenario::synthetic(n, o.seed) };
    let mut cfg = config(o);
    // Contacts scale with the population (each person at most one an hour).
    let residents = spec.agents.iter().filter(|a| a.kind == AgentKind::Resident).count();
    cfg.contacts_per_step = (residents as f32 * cfg.step as f32 / cfg.contact_interval as f32 * 1.5).ceil().max(6.0) as usize;
    cfg.due_per_step = cfg.due_per_step.max(residents / 10);
    let build_t = Instant::now();
    let mut s = Settlement::new(Sim::new(&spec, cfg));
    s.sim.config.movement = Movement::Simulated;
    let build_ms = build_t.elapsed().as_secs_f32() * 1e3;
    let db = o.data.join("bench").join(format!("bench-{}-{}-{}.sqlite", spec.name, if fast { "fast" } else { "paced" }, std::process::id()));
    if !o.memory_only {
        match SqliteStore::open(&db, 8192, vec![("scenario".into(), spec.name.clone())], FailAfter(None)) {
            Ok(store) => s.store = Box::new(store),
            Err(e) => eprintln!("no recording: {e}"),
        }
        let _ = s.begin_session();
    }
    let mut r = reasoning(o, None);
    let mem0 = working_set_mb();
    let state0 = serde_json::to_vec(&s.sim).map(|v| v.len()).unwrap_or(0);
    println!("HEADLESS {} : {} residents + {} others, {} households; built in {build_ms:.0} ms; {} s {}; provider {}", spec.name, residents, s.sim.agents.len() - residents, s.sim.groups.values().filter(|g| g.kind == facet::settlement::groups::GroupKind::Household).count(), secs, if fast { "as fast as possible" } else { "paced at the configured rate" }, r.status_line());
    let frame = Duration::from_micros(16_667);
    let step = s.sim.config.step as f64;
    let rate = s.sim.config.rate() as f64;
    let start = Instant::now();
    let mut next = start;
    let mut frame_ms: Vec<f32> = Vec::new();
    let mut tick_ms: Vec<f32> = Vec::new();
    let mut lag_ms: Vec<f32> = Vec::new();
    let mut max_backlog = 0usize;
    let mut max_store_pending = 0usize;
    let mut max_queue_age = 0u64;
    let mut overruns = 0u64;
    let mut carry = 0.0f64;
    let mut last = Instant::now();
    let mut events = 0u64;
    let mut changes_n = 0u64;
    let fire_at: Option<f32> = arg("--settlement-fire-at");
    let mut fired = false;
    let chatter: Option<f32> = arg("--settlement-chatter");
    let mut next_chat = chatter.unwrap_or(f32::MAX);
    let mut chat_turn = 0usize;
    let questions = ["What did you see at the granary?", "Who do you think started the fire?", "Have you heard anything about the traders?", "Is there grain to spare?"];
    while start.elapsed().as_secs_f32() < secs {
        let el = start.elapsed().as_secs_f32();
        if !fired && fire_at.is_some_and(|t| el >= t) {
            fired = true;
            s.apply(Input::Dev(facet::settlement::events::Dev::TriggerFire));
        }
        if let (Some(every), Some(me)) = (chatter, s.sim.player)
            && el >= next_chat
        {
            next_chat += every;
            let people: Vec<_> = s.sim.agents.values().filter(|a| a.kind == AgentKind::Resident && a.active()).map(|a| (a.id, a.pos)).collect();
            if !people.is_empty() {
                let (who, p) = people[chat_turn % people.len()];
                let q = questions[chat_turn % questions.len()];
                chat_turn += 1;
                s.apply(Input::Positions(vec![(me, [(p[0] * 10.0) as i32 + 5, (p[1] * 10.0) as i32])]));
                let applied = s.apply(Input::Act { actor: me, action: facet::settlement::events::Action::Speak { to: who, words: q.into() }, source: facet::settlement::events::Source::Player, key: Some(format!("chat-{chat_turn}")) });
                for c in &applied.changes {
                    if let Change::Job(j) = c
                        && r.mode == Mode::Dispatch
                    {
                        r.scheduler.enqueue(j.clone(), r.now());
                    }
                }
            }
        }
        let now = Instant::now();
        let dt = now - last;
        last = now;
        let work = Instant::now();
        carry += if fast { step } else { dt.as_secs_f64() * rate * 1000.0 };
        let mut proposals: Vec<Input> = Vec::new();
        let mut ran = 0;
        while carry >= step && s.flowing() {
            let t = Instant::now();
            let applied = s.apply(Input::Tick { positions: vec![] });
            tick_ms.push(t.elapsed().as_secs_f32() * 1e3);
            carry -= step;
            ran += 1;
            changes_n += applied.changes.len() as u64;
            for c in &applied.changes {
                match c {
                    Change::Job(j) if r.mode == Mode::Dispatch => r.scheduler.enqueue(j.clone(), r.now()),
                    Change::Event(_) => events += 1,
                    _ => {}
                }
            }
            lag_ms.push(s.sim.metrics.due_lag as f32);
            max_backlog = max_backlog.max(s.sim.metrics.due_backlog);
            if !fast && work.elapsed() > Duration::from_millis(2) {
                break;
            }
        }
        if ran == 1 && work.elapsed() > Duration::from_millis(2) {
            overruns += 1;
        }
        // Reasoning: the same scheduler and context builder as the game.
        if r.mode == Mode::Dispatch && r.unavailable.is_none() {
            let now_ms = r.now();
            let budget = r.budget.clone();
            let sim = &s.sim;
            let rr = &mut r;
            rr.scheduler.dispatch(now_ms, rr.provider.as_mut(), false, &mut |job| {
                if !sim.jobs.contains_key(&job.id) {
                    return Err(context::Decline::Stale("settled".into()));
                }
                context::build(sim, job, &budget)
            });
            for f in rr.scheduler.poll(now_ms, rr.provider.as_mut()) {
                if let Finished::Proposal(p) = f {
                    proposals.push(Input::Proposal(p));
                }
            }
            max_queue_age = max_queue_age.max(rr.scheduler.oldest_queued_ms(now_ms));
        }
        for p in proposals {
            let applied = s.apply(p);
            for c in &applied.changes {
                match c {
                    Change::Rejected { job: Some(j), reason, .. } => r.scheduler.note_rejected(*j, reason),
                    Change::Job(j) if r.mode == Mode::Dispatch => r.scheduler.enqueue(j.clone(), r.now()),
                    _ => {}
                }
            }
        }
        frame_ms.push(work.elapsed().as_secs_f32() * 1e3);
        max_store_pending = max_store_pending.max(s.store.pending());
        if !fast {
            next += frame;
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else {
                next = now;
            }
        }
    }
    let real = start.elapsed().as_secs_f32();
    // A full state checkpoint, then let the writer finish and fold its log
    // into the file.
    s.state_checkpoint();
    if let Err(e) = s.store.finish(Duration::from_secs(60)) {
        eprintln!("recording may be incomplete: {e}");
    }
    let mem1 = working_set_mb();
    let state1 = serde_json::to_vec(&s.sim).map(|v| v.len()).unwrap_or(0);
    let db_mb = ["", "-wal"].iter().map(|x| std::fs::metadata(format!("{}{x}", db.display())).map_or(0, |m| m.len())).sum::<u64>() as f64 / 1048576.0;
    let reasoned: BTreeSet<_> = r.scheduler.telemetry.per_actor.keys().copied().collect();
    let population = s.sim.agents.values().filter(|a| a.kind != AgentKind::Player).count();
    let m = &s.sim.metrics;
    let t = &r.scheduler.telemetry;
    let sim_hours = s.sim.tick as f32 * step as f32 / 3.6e6;
    // Replies accepted with some parts refused, and those parts' reasons.
    let partly = s.sim.journal.iter().filter(|e| matches!(e.kind, facet::settlement::events::EventKind::Reasoned { .. })).filter_map(|e| e.outcome.split_once("; partly, refused: ").map(|(_, why)| why.to_string())).fold((0u32, std::collections::BTreeMap::<String, u32>::new()), |(n, mut m), why| {
        for part in why.split("; ") {
            *m.entry(part.to_string()).or_default() += 1;
        }
        (n + 1, m)
    });
    let report = json!({
        "scenario": spec.name,
        "population": population,
        "residents": residents,
        "mode": if fast { "fast" } else { "paced" },
        "provider": r.status_line(),
        "real_seconds": real,
        "simulated_hours": sim_hours,
        "sim_time_end": s.sim.now.label(),
        "steps": s.sim.tick,
        "steps_owed_at_end": (carry / step) as u64,
        "fire_happened": s.sim.fire.event.is_some(),
        "frame_work_ms": {"p50": pct(&mut frame_ms.clone(), 0.5), "p95": pct(&mut frame_ms.clone(), 0.95), "p99": pct(&mut frame_ms.clone(), 0.99), "max": pct(&mut frame_ms.clone(), 1.0)},
        "step_ms": {"p50": pct(&mut tick_ms.clone(), 0.5), "p95": pct(&mut tick_ms.clone(), 0.95), "p99": pct(&mut tick_ms.clone(), 0.99), "max": pct(&mut tick_ms.clone(), 1.0)},
        "slice_overruns": overruns,
        "events_per_real_second": events as f32 / real,
        "changes_per_real_second": changes_n as f32 / real,
        "exposures": m.exposures, "revisions": m.revisions, "contacts": m.contacts, "contacts_deferred": m.contacts_deferred,
        "due_lag_ms_sim": {"p95": pct(&mut lag_ms.clone(), 0.95), "max": pct(&mut lag_ms.clone(), 1.0)},
        "max_due_backlog": max_backlog,
        "slowest_step": format!("{} {:.1} ms: {}", m.slowest_step.0.label(), m.slowest_step.1, m.slowest_step.2),
        "slow_units": m.slow_units.iter().map(|(t, w, ms)| format!("{} {w} {ms:.1} ms", t.label())).collect::<Vec<_>>(),
        "persistence": {"db_mb": db_mb, "max_writer_pending": max_store_pending, "acknowledged_seq": s.store.acknowledged().0, "errors": s.store_errors.len()},
        "memory": {"working_set_mb_start": mem0, "working_set_mb_end": mem1, "state_json_mb_start": state0 as f64 / 1048576.0, "state_json_mb_end": state1 as f64 / 1048576.0, "journal": s.sim.journal.len(), "revisions_kept": s.sim.revisions.len()},
        "reasoning": {
            "dispatched": t.dispatched, "completed": t.completed, "rejected": t.rejected, "rejection_reasons": r.scheduler.statuses.values().filter_map(|x| if let facet::settlement::reasoning::budget::JobStatus::Rejected(why) = x { Some(why.clone()) } else { None }).fold(std::collections::BTreeMap::<String, u32>::new(), |mut m, why| { *m.entry(why).or_default() += 1; m }), "failed": t.failed, "timeouts": t.timeouts, "dropped": t.dropped, "superseded": t.superseded, "expired_in_queue": t.expired_queued,
            "max_queue": t.max_queue, "max_queue_age_ms": max_queue_age, "reserved_in": t.reserved_in, "actual_in": t.actual_in, "actual_out": t.actual_out, "peak_input_share": t.peak_input_share, "budget_fault": r.scheduler.ledger.fault.clone(),
            "accepted_partly": partly.0, "parts_refused": partly.1,
            "latency_ms_p50": r.scheduler.latency(0.5), "latency_ms_p95": r.scheduler.latency(0.95),
            "people_reasoned": reasoned.len(), "fraction_of_population": reasoned.len() as f32 / population.max(1) as f32,
            "calls_per_minute": (t.dispatched.iter().sum::<u64>() as f32) / (real / 60.0),
        },
        "trade": {"attempted": s.sim.trade.attempted, "completed": s.sim.trade.completed, "delayed": s.sim.trade.delayed, "refused": s.sim.trade.refused},
        "policies": s.sim.policies.len(),
        "fidelity": "reduced simulation: identical rules per person, coarse (reducer-stepped) movement, no bodies or rendering, one global reasoning allowance of 12 calls a minute shared by everyone; language is generated only for the people the scheduler dispatched (see fraction_of_population)",
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    if let Some(out) = arg::<String>("--settlement-bench-out") {
        if let Some(dir) = std::path::Path::new(&out).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        std::fs::write(&out, serde_json::to_string_pretty(&report).unwrap()).expect("write report");
    }
    if !o.memory_only {
        println!("recording: {}", db.display());
    }
}
