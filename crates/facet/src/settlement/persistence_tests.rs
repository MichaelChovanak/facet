//! Phase 6: durable sessions, saves, replay, backpressure (A10).

use std::path::PathBuf;

use super::economy::Good;
use super::events::*;
use super::groups::{PolicyKind, Proposal};
use super::ids::*;
use super::persistence::*;
use super::plugin::Settlement;
use super::reasoning::budget::{Ledger, SavedLedger};
use super::sim::*;
use super::tests::{KEEPER, PLAYER, TRADER, beside, tiny, until};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("facet-settlement-tests-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn empty_ledger() -> SavedLedger {
    Ledger::default().save(0, Some(1))
}

/// Run a settlement through a script of inputs the way the game does
/// (`Settlement::apply` for everything), with a reasoning proposal and
/// player actions mixed in.
fn play(s: &mut Settlement) {
    let me = s.sim.roster[PLAYER];
    let trader = s.sim.roster[TRADER];
    for i in 0..900 {
        s.apply(Input::Tick { positions: vec![] });
        if i == 100 {
            beside(&mut s.sim, me, trader);
            let p = s.sim.agent(me).pos;
            s.apply(Input::Tick { positions: vec![(me, [(p[0] * 10.0) as i32, (p[1] * 10.0) as i32])] });
            s.apply(Input::Act { actor: me, action: Action::OfferTrade { to: trader, give: (Good::Coins, 4), get: (Good::Grain, 2) }, source: Source::Player, key: Some("buy".into()) });
            s.apply(Input::Act { actor: me, action: Action::Speak { to: trader, words: "Seen anything odd?".into() }, source: Source::Player, key: Some("say".into()) });
            // The trader's reply, as a provider would have proposed it.
            let job = s.sim.jobs.values().last().unwrap().clone();
            let c = super::context::build(&s.sim, &job, &Default::default()).unwrap();
            let p = ProposalIn { job: job.id, actor: job.actor, kind: job.kind, topic: job.topic, versions: c.versions, allowed: c.allowed, response: Response { speech: Some("Only smoke.".into()), ..Default::default() }, provider: "mock".into(), model: "mock-1".into(), input_hash: c.hash };
            s.apply(Input::Proposal(Box::new(p)));
        }
        if i == 300 {
            s.apply(Input::Dev(Dev::TriggerFire));
        }
    }
}

#[test]
fn a_session_is_durable_and_replays_to_the_same_checkpoints_without_a_provider() {
    let d = dir("replay");
    let path = d.join("session.sqlite");
    let mut s = Settlement::new(Sim::new(&tiny(), SimConfig::default()));
    s.sim.config.movement = Movement::Simulated;
    s.checkpoint_every = 60;
    s.store = Box::new(SqliteStore::open(&path, 4096, vec![("seed".into(), "3".into())], FailAfter(None)).unwrap());
    s.begin_session().unwrap();
    play(&mut s);
    s.state_checkpoint();
    let live_hash = format!("{:016x}", s.sim.state_hash());
    // Wait for the writer to acknowledge everything.
    let t0 = std::time::Instant::now();
    while s.store.pending() > 0 {
        s.flowing();
        assert!(t0.elapsed().as_secs() < 20, "writer stuck");
        std::thread::yield_now();
    }
    assert!(s.store.acknowledged().0 > 0);
    assert!(s.store_errors.is_empty(), "{:?}", s.store_errors);
    // Finished, the database file alone is the whole recording.
    s.store.finish(std::time::Duration::from_secs(20)).unwrap();
    let copy = d.join("copied.sqlite");
    std::fs::copy(&path, &copy).unwrap();
    let rec = read_recording(&copy).unwrap();
    assert_eq!(rec.txs.len() as u64, s.committed);
    let (replayed, report) = replay(&rec);
    assert!(report.checkpoints >= 15, "{report:?}");
    assert_eq!(report.matched, report.checkpoints, "every checkpoint matches: {:?}", report.mismatches);
    assert!(report.mismatches.is_empty());
    assert_eq!(report.provider_calls, 0);
    assert_eq!(report.proposals, 1, "the recorded reply was re-applied, not re-requested");
    assert_eq!(report.final_hash, live_hash);
    // Effects happened once: one trade, one gift-free ledger, same relationships.
    assert_eq!(replayed.trade, s.sim.trade);
    assert_eq!(replayed.ledger.txs.len(), s.sim.ledger.txs.len());
    assert_eq!(replayed.rels.log.len(), s.sim.rels.log.len());
    // And replay does notice when something differs: drop one player action.
    let mut tampered = read_recording(&copy).unwrap();
    let i = tampered.txs.iter().position(|(_, _, inp)| matches!(inp, Input::Act { .. })).unwrap();
    tampered.txs[i].2 = Input::Positions(vec![]);
    let (_, bad) = replay(&tampered);
    assert!(!bad.mismatches.is_empty(), "a changed input is caught at the next checkpoint");
}

#[test]
fn saves_restore_the_world_at_pre_fire_post_fire_post_policy_and_mid_job_points() {
    let d = dir("saves");
    let mut s = Settlement::new(Sim::new(&tiny(), SimConfig::default()));
    s.sim.config.movement = Movement::Simulated;
    let me = s.sim.roster[PLAYER];
    let check = |s: &mut Settlement, name: &str| {
        let path = d.join(format!("{name}.facetsave"));
        let hash = s.sim.state_hash();
        s.request_save(path.clone(), empty_ledger(), Some(1_000), false).unwrap();
        assert!(!s.flowing() || s.saving.is_none());
        s.flowing();
        assert!(s.saving.is_none(), "saved: {}", s.persistence_status);
        let loaded = read_save(&path).unwrap();
        assert_eq!(loaded.sim.state_hash(), hash, "{name}: identical state");
        loaded
    };
    until(&mut s.sim, SimTime::at(1, 9, 0));
    let pre = check(&mut s, "pre-fire");
    assert!(pre.sim.fire.event.is_none());
    s.apply(Input::Dev(Dev::TriggerFire));
    until(&mut s.sim, SimTime::at(1, 11, 0));
    let post = check(&mut s, "post-fire");
    assert!(post.sim.fire.event.is_some() && post.sim.fire.grain_lost > 0);
    let knowledge: usize = post.sim.held.values().map(|h| h.len()).sum();
    assert!(knowledge > 0);
    let (a, b) = (s.sim.roster[KEEPER], s.sim.roster[1]);
    s.apply(Input::Act { actor: a, action: Action::ProposePolicy { proposal: Proposal::Enact(PolicyKind::EscortTraders) }, source: Source::Routine, key: None });
    let ballot = *s.sim.ballots.keys().last().unwrap();
    s.apply(Input::Act { actor: b, action: Action::Vote { ballot, yes: true }, source: Source::Routine, key: None });
    // A promise in force, and a reasoning job in flight.
    beside(&mut s.sim, me, a);
    s.apply(Input::Act { actor: me, action: Action::MakePromise { to: a, good: Good::Grain, qty: 2, deadline: SimTime::at(2, 9, 0) }, source: Source::Player, key: None });
    s.apply(Input::Act { actor: me, action: Action::Speak { to: a, words: "Hello".into() }, source: Source::Player, key: None });
    let pending = s.sim.jobs.len();
    assert!(pending > 0);
    let mut mid = check(&mut s, "post-policy-mid-job");
    assert!(mid.sim.escort_in_force().is_some(), "the policy survives");
    assert_eq!(mid.sim.commitments.len(), s.sim.commitments.len());
    assert_eq!(mid.sim.ids, s.sim.ids, "ID counters survive");
    // Loading expires what was in flight; nothing re-executes.
    assert_eq!(mid.sim.resume_after_load(), pending);
    assert!(mid.sim.jobs.is_empty());
    let job = *mid.sim.jobs_done.iter().last().unwrap();
    let late = ProposalIn { job, actor: a, kind: JobKind::Dialogue, topic: JobTopic::Conversation { with: me }, versions: vec![], allowed: vec![], response: Response::default(), provider: "mock".into(), model: "m".into(), input_hash: 0 };
    assert!(mid.sim.apply(Input::Proposal(Box::new(late))).rejected.is_some());
    // An existing save isn't replaced without saying so.
    let again = s.request_save(d.join("pre-fire.facetsave"), empty_ledger(), None, false);
    assert!(again.is_err());
}

#[test]
fn a_failing_writer_keeps_the_last_good_save_and_says_so() {
    let d = dir("failure");
    let good = d.join("good.facetsave");
    let mut s = Settlement::new(Sim::new(&tiny(), SimConfig::default()));
    s.sim.config.movement = Movement::Simulated;
    s.store = Box::new(SqliteStore::open(&d.join("session.sqlite"), 1024, vec![], FailAfter(Some(40))).unwrap());
    s.begin_session().unwrap();
    for _ in 0..5 {
        s.apply(Input::Tick { positions: vec![] });
    }
    s.request_save(good.clone(), empty_ledger(), None, false).unwrap();
    let t0 = std::time::Instant::now();
    while s.saving.is_some() {
        s.flowing();
        assert!(t0.elapsed().as_secs() < 20);
    }
    assert!(s.persistence_status.starts_with("Saved"), "{}", s.persistence_status);
    let before = read_save(&good).unwrap().sim.state_hash();
    // Now the writer dies; a second save to the same path fails.
    for _ in 0..60 {
        s.apply(Input::Tick { positions: vec![] });
    }
    let r = s.request_save(good.clone(), empty_ledger(), None, true);
    let t0 = std::time::Instant::now();
    while s.saving.is_some() && t0.elapsed().as_secs() < 10 {
        s.flowing();
    }
    assert!(r.is_err() || s.persistence_status.contains("FAILED"), "{}", s.persistence_status);
    assert!(!s.store_errors.is_empty());
    assert_eq!(read_save(&good).unwrap().sim.state_hash(), before, "the last good save is untouched");
}

/// A store that holds back until opened, then takes everything.
#[derive(Default)]
struct Gate {
    open: std::sync::Arc<std::sync::atomic::AtomicBool>,
    taken: std::sync::Arc<std::sync::Mutex<Vec<u64>>>,
}

impl Store for Gate {
    fn append(&mut self, tx: Committed) -> Result<(), Refused> {
        if !self.open.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(Refused { error: StoreError::Backpressure, tx });
        }
        self.taken.lock().unwrap().push(tx.n);
        Ok(())
    }
    fn control(&mut self, _c: Control) -> Result<(), StoreError> {
        Ok(())
    }
    fn acknowledged(&self) -> Seq {
        Seq(0)
    }
    fn pending(&self) -> usize {
        0
    }
    fn poll(&mut self) -> Vec<StoreEvent> {
        vec![]
    }
}

#[test]
fn backpressure_stops_production_without_losing_or_reordering_anything() {
    let gate = Gate::default();
    let (open, taken) = (gate.open.clone(), gate.taken.clone());
    let mut s = Settlement::new(Sim::new(&tiny(), SimConfig::default()));
    s.store = Box::new(gate);
    open.store(true, std::sync::atomic::Ordering::SeqCst);
    s.apply(Input::Tick { positions: vec![] });
    open.store(false, std::sync::atomic::Ordering::SeqCst);
    s.apply(Input::Tick { positions: vec![] });
    assert!(s.backpressure, "the store is full: production stops");
    assert!(!s.flowing(), "and stays stopped while it is");
    let tick = s.sim.tick;
    // (The plugin's drive applies nothing while not flowing.)
    open.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(s.flowing(), "drained: production resumes");
    s.apply(Input::Tick { positions: vec![] });
    assert_eq!(*taken.lock().unwrap(), vec![1, 2, 3], "nothing lost, nothing reordered");
    assert_eq!(s.sim.tick, tick + 1);
}

#[test]
fn unsupported_or_corrupt_saves_are_refused_clearly() {
    let d = dir("versions");
    let p = d.join("future.facetsave");
    write_save(&p, "{}", &[("save_schema".into(), "99".into())]).unwrap();
    let e = read_save(&p).unwrap_err();
    assert!(e.contains("unsupported save version 99"), "{e}");
    let q = d.join("garbage.facetsave");
    write_save(&q, "not json", &[]).unwrap();
    assert!(read_save(&q).unwrap_err().contains("corrupt"));
    let r = d.join("nothing.facetsave");
    std::fs::write(&r, b"definitely not sqlite").unwrap();
    assert!(read_save(&r).is_err());
}
