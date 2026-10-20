//! Phase 5: budgets, queue, failure paths, and proposal validation.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::budget::*;
use super::mock::*;
use super::*;
use crate::settlement::clock::{ManualClock, RealClock};
use crate::settlement::context::{self, BuiltContext, ContextBudget, Decline};
use crate::settlement::economy::Good;
use crate::settlement::events::*;
use crate::settlement::ids::*;
use crate::settlement::knowledge::Topic;
use crate::settlement::sim::*;
use crate::settlement::tests::{PLAYER, TRADER, beside, tiny, until};

fn job(id: u32, actor: u32, kind: JobKind) -> JobRequest {
    let topic = match kind {
        JobKind::Dialogue => JobTopic::Conversation { with: AgentId(999) },
        JobKind::Decision => JobTopic::Policy,
        JobKind::Reflection => JobTopic::Reflect { topic: Topic::Fire },
    };
    JobRequest { id: JobId(id), actor: AgentId(actor), kind, topic, created: SimTime(0), seq: Seq(0), consequence: 0.5, urgency: 0.5, novelty: 0.5 }
}

fn ctx(estimate: u32) -> BuiltContext {
    BuiltContext { system: "s".into(), user: "{}".into(), allowed: vec![], versions: vec![], estimate, sections: vec![], dropped: 0, hash: 1 }
}

fn fixed(estimate: u32) -> impl FnMut(&JobRequest) -> Result<BuiltContext, Decline> {
    move |_| Ok(ctx(estimate))
}

fn long_deadlines() -> BudgetConfig {
    BudgetConfig { dialogue_deadline_ms: 3_600_000, background_deadline_ms: 3_600_000, actor_cooldown_ms: 0, ..BudgetConfig::default() }
}

/// Every window ending at `t` respects the caps.
fn check_window(s: &Scheduler, t: u64) {
    let (by, n, tin, tout) = s.window(t);
    let c = &s.config;
    assert!(n <= c.total, "{n} calls in the window ending {t}");
    for k in 0..3 {
        assert!(by[k] <= c.class_limits[k], "class {k}: {} at {t}", by[k]);
    }
    assert!(tin <= c.window_input && tout <= c.window_output, "tokens {tin}/{tout} at {t}");
    assert!(s.in_flight() <= c.max_in_flight as usize);
}

#[test]
fn rolling_limits_hold_exactly_at_the_minute_boundary() {
    let clock = ManualClock::new(0);
    let mut p = MockProvider::new(Arc::new(clock.clone()), 0);
    let mut s = Scheduler::new(long_deadlines(), 1);
    let mut n = 0;
    for kind in [JobKind::Dialogue, JobKind::Decision, JobKind::Reflection] {
        for _ in 0..20 {
            n += 1;
            s.enqueue(job(n, n, kind), 0);
        }
    }
    let mut t = 0;
    let mut times = Vec::new();
    while t <= 130_000 {
        clock.set(t);
        let before = s.ledger.next_dispatch;
        s.dispatch(t, &mut p, false, &mut fixed(900));
        times.extend(std::iter::repeat_n(t, (s.ledger.next_dispatch - before) as usize));
        s.poll(t, &mut p);
        check_window(&s, t);
        if t == 59_999 {
            assert_eq!(s.window(t).0, [6, 4, 2], "the first minute: exactly the class allowances");
        }
        t += 1 + (t % 7);
    }
    // At 60.000 s the t=0 dispatches leave the window and more go out.
    let at = |lo: u64, hi: u64| times.iter().filter(|x| **x >= lo && **x < hi).count();
    assert_eq!(at(0, 60_000), 12);
    assert!(at(60_000, 60_100) > 0, "capacity returns at the boundary, not before");
    assert_eq!(s.telemetry.dispatched.iter().sum::<u64>() as usize, times.len());
}

#[test]
fn every_retry_is_a_counted_dispatch() {
    let clock = ManualClock::new(0);
    let mut p = ScriptedProvider::new(Arc::new(clock.clone()), vec![Behaviour::Transient(10), Behaviour::Transient(10)]);
    let mut s = Scheduler::new(long_deadlines(), 1);
    for i in 1..=3 {
        s.enqueue(job(i, i, JobKind::Decision), 0);
    }
    for t in (0..200_000).step_by(50) {
        clock.set(t);
        s.dispatch(t, &mut p, false, &mut fixed(500));
        s.poll(t, &mut p);
        check_window(&s, t);
    }
    // Three jobs, each tried twice (one retry), each attempt a dispatch.
    assert_eq!(p.started.len(), 6);
    assert_eq!(s.ledger.next_dispatch, 6);
    assert_eq!(s.telemetry.dispatched[1], 6);
    assert_eq!(s.telemetry.retries, 3);
    assert_eq!(s.telemetry.failed, 3, "no third attempt");
    assert!(p.started.iter().all(|r| r.attempt <= 1));
    // Dialogue failures are not retried.
    let mut s2 = Scheduler::new(long_deadlines(), 1);
    let mut p2 = ScriptedProvider::new(Arc::new(clock.clone()), vec![Behaviour::Transient(10)]);
    clock.set(0);
    s2.enqueue(job(1, 1, JobKind::Dialogue), 0);
    for t in (0..10_000).step_by(50) {
        clock.set(t);
        s2.dispatch(t, &mut p2, false, &mut fixed(500));
        s2.poll(t, &mut p2);
    }
    assert_eq!(p2.started.len(), 1);
}

#[test]
fn a_burst_of_a_thousand_requests_stays_inside_every_cap() {
    let clock = ManualClock::new(0);
    let mut p = MockProvider::new(Arc::new(clock.clone()), 1_500);
    let mut s = Scheduler::new(BudgetConfig { actor_cooldown_ms: 0, ..BudgetConfig::default() }, 1);
    for i in 0..1000u32 {
        let kind = [JobKind::Dialogue, JobKind::Decision, JobKind::Reflection][(i % 3) as usize];
        s.enqueue(job(i + 1, i % 40, kind), 0);
        assert!(s.queue_len() <= 128);
    }
    assert!(s.telemetry.dropped + s.telemetry.superseded >= 872);
    let mut max_bg = 0;
    for t in (0..600_000).step_by(250) {
        clock.set(t);
        s.dispatch(t, &mut p, false, &mut fixed(1_900));
        s.poll(t, &mut p);
        check_window(&s, t);
        max_bg = max_bg.max(s.ledger.entries.iter().filter(|e| e.holds_slot() && e.kind.background()).count());
    }
    assert!(max_bg <= 1, "background never takes the dialogue slot");
    let dispatched: u64 = s.telemetry.dispatched.iter().sum();
    assert!(dispatched <= 12 * 10 + 12, "at most twelve a minute: {dispatched}");
    // 1,900-token inputs: the 24,000-token window allows twelve.
    assert!(s.ledger.entries.iter().all(|e| e.reserved_out == 200 && e.reserved_in <= 2_000));
}

#[test]
fn an_input_underestimate_is_a_fault_that_blocks_dispatch_until_resolved() {
    let clock = ManualClock::new(0);
    let mut p = ScriptedProvider::new(Arc::new(clock.clone()), vec![Behaviour::Overcount(5), Behaviour::Answer(5)]);
    let mut s = Scheduler::new(long_deadlines(), 1);
    s.enqueue(job(1, 1, JobKind::Dialogue), 0);
    s.enqueue(job(2, 2, JobKind::Dialogue), 0);
    clock.set(0);
    s.dispatch(0, &mut p, false, &mut fixed(300));
    assert_eq!(p.started.len(), 2);
    s.enqueue(job(3, 3, JobKind::Dialogue), 0);
    clock.set(10);
    s.poll(10, &mut p);
    assert!(s.ledger.fault.is_some(), "the provider counted more than was reserved");
    s.dispatch(10, &mut p, false, &mut fixed(300));
    assert_eq!(p.started.len(), 2, "blocked while the fault stands");
    s.resolve_fault();
    s.dispatch(20, &mut p, false, &mut fixed(300));
    assert_eq!(p.started.len(), 3);
}

#[test]
fn a_timeout_frees_the_turn_but_keeps_the_slot_and_reservation_until_settled() {
    let clock = ManualClock::new(0);
    let mut p = ScriptedProvider::new(Arc::new(clock.clone()), vec![Behaviour::Hang, Behaviour::Answer(70_000)]);
    let mut s = Scheduler::new(BudgetConfig::default(), 1);
    s.enqueue(job(1, 1, JobKind::Decision), 0);
    s.dispatch(0, &mut p, false, &mut fixed(800));
    s.enqueue(job(2, 2, JobKind::Dialogue), 0);
    s.dispatch(0, &mut p, false, &mut fixed(800));
    assert_eq!(s.in_flight(), 2);
    // The dialogue's 15 s deadline passes first.
    clock.set(15_001);
    let f = s.poll(15_001, &mut p);
    assert!(f.is_empty());
    assert_eq!(s.statuses[&JobId(2)], JobStatus::Expired);
    assert_eq!(p.cancelled.len(), 1);
    assert_eq!(s.in_flight(), 2, "cancelled, but billing unknown: the slot is still held");
    assert_eq!(s.window(15_001).2, 1_600, "both reservations still charged");
    // Its late answer is discarded (no retry of an expired turn), usage reconciled.
    clock.set(70_000);
    let f = s.poll(70_000, &mut p);
    assert!(matches!(f.as_slice(), [Finished::Late { job: JobId(2), .. }]));
    assert_eq!(s.in_flight(), 1);
    // The hung decision times out at 60 s and is settled in full at 120 s.
    clock.set(60_001);
    s.poll(60_001, &mut p);
    assert_eq!(s.statuses[&JobId(1)], JobStatus::Expired);
    clock.set(120_001);
    s.poll(120_001, &mut p);
    assert_eq!(s.in_flight(), 0);
    let e = s.ledger.entries.iter().find(|e| e.job == JobId(1)).unwrap();
    assert_eq!(e.state, EntryState::Settled);
    assert_eq!(e.charged(), (800, 200), "charged the full reservation");
}

#[test]
fn a_dialogue_slot_stays_free_while_background_work_waits() {
    let clock = ManualClock::new(0);
    let mut p = ScriptedProvider::new(Arc::new(clock.clone()), vec![Behaviour::Hang]);
    let mut s = Scheduler::new(BudgetConfig::default(), 1);
    for i in 1..=10 {
        s.enqueue(job(i, i, JobKind::Reflection), 0);
    }
    s.dispatch(0, &mut p, false, &mut fixed(500));
    assert_eq!(s.in_flight(), 1, "one background request at a time");
    s.enqueue(job(50, 50, JobKind::Dialogue), 10);
    s.dispatch(10, &mut p, false, &mut fixed(500));
    assert_eq!(p.started.last().unwrap().job, JobId(50), "the player's conversation goes straight out");
}

#[test]
fn equally_ranked_people_share_dispatches_fairly() {
    let clock = ManualClock::new(0);
    let mut p = MockProvider::new(Arc::new(clock.clone()), 200);
    let mut s = Scheduler::new(BudgetConfig::default(), 1);
    let mut next = 0;
    let mut open: BTreeMap<u32, JobId> = BTreeMap::new();
    for t in (0..900_000).step_by(100) {
        clock.set(t);
        // Ten people, each always wanting to talk.
        for a in 1..=10u32 {
            let busy = open.get(&a).is_some_and(|j| matches!(s.statuses.get(j), Some(JobStatus::Queued | JobStatus::Thinking)));
            if !busy {
                next += 1;
                s.enqueue(job(next, a, JobKind::Dialogue), t);
                open.insert(a, JobId(next));
            }
        }
        s.dispatch(t, &mut p, false, &mut fixed(400));
        s.poll(t, &mut p);
    }
    let counts: Vec<u32> = (1..=10).map(|a| *s.telemetry.per_actor.get(&AgentId(a)).unwrap_or(&0)).collect();
    let (lo, hi) = (counts.iter().min().unwrap(), counts.iter().max().unwrap());
    println!("per person: {counts:?}");
    assert!(hi - lo <= 2, "fair rotation: {counts:?}");
    assert!(*lo > 0);
}

#[test]
fn newer_requests_supersede_and_pause_stops_dispatch() {
    let clock = ManualClock::new(0);
    let mut p = MockProvider::new(Arc::new(clock.clone()), 0);
    let mut s = Scheduler::new(BudgetConfig::default(), 1);
    s.enqueue(job(1, 7, JobKind::Dialogue), 0);
    s.enqueue(job(2, 7, JobKind::Dialogue), 1);
    assert_eq!(s.statuses[&JobId(1)], JobStatus::Superseded);
    assert_eq!(s.queue_len(), 1);
    s.dispatch(2, &mut p, true, &mut fixed(400));
    assert_eq!(s.in_flight(), 0, "paused: nothing goes out");
    s.dispatch(3, &mut p, false, &mut fixed(400));
    assert_eq!(s.in_flight(), 1);
}

#[test]
fn the_spending_ledger_survives_a_restart_conservatively() {
    let clock = ManualClock::new(0);
    let mut p = MockProvider::new(Arc::new(clock.clone()), 0);
    let mut s = Scheduler::new(BudgetConfig { actor_cooldown_ms: 0, ..BudgetConfig::default() }, 1);
    for i in 1..=12 {
        s.enqueue(job(i, i, JobKind::Dialogue), 0);
    }
    for t in 0..40 {
        clock.set(t * 10);
        s.dispatch(t * 10, &mut p, false, &mut fixed(400));
        s.poll(t * 10, &mut p);
    }
    assert_eq!(s.window(400).1, 6, "dialogue allowance used");
    let saved = s.ledger.save(400, Some(1_000_000));
    // Restarted 10 s later by the wall clock (the process clock restarts at 0).
    let restored = Ledger::restore(&saved, 0, Some(1_010_000), 60_000);
    let mut s2 = Scheduler::new(BudgetConfig::default(), 1);
    s2.ledger = restored;
    assert_eq!(s2.window(0).1, 6, "still spent after restart");
    // Wall clock unknown or gone backwards: counted as spent just now.
    let s3 = Ledger::restore(&saved, 0, None, 60_000);
    assert!(s3.entries.iter().all(|e| e.at_ms == 0));
    let s4 = Ledger::restore(&saved, 0, Some(900_000), 60_000);
    assert!(s4.entries.iter().all(|e| e.at_ms == 0));
    // A full minute later by the wall clock, it's free again.
    let s5 = Ledger::restore(&saved, 0, Some(1_061_000), 60_000);
    let mut s6 = Scheduler::new(BudgetConfig::default(), 1);
    s6.ledger = s5;
    assert_eq!(s6.window(0).1, 0);
}

// ── Validation in the reducer ────────────────────────────────────────────

fn proposal_for(sim: &Sim, j: &JobRequest, response: Response) -> Box<ProposalIn> {
    let c = context::build(sim, j, &ContextBudget::default()).expect("context");
    Box::new(ProposalIn { job: j.id, actor: j.actor, kind: j.kind, topic: j.topic, versions: c.versions, allowed: c.allowed, response, provider: "test".into(), model: "t".into(), input_hash: c.hash })
}

fn last_job(sim: &Sim) -> JobRequest {
    sim.jobs.values().last().unwrap().clone()
}

#[test]
fn stale_or_unauthorized_proposals_are_refused() {
    let mut sim = Sim::new(&tiny(), SimConfig::default());
    until(&mut sim, SimTime::at(1, 9, 30));
    let (me, trader) = (sim.roster[PLAYER], sim.roster[TRADER]);
    beside(&mut sim, me, trader);
    let say = |sim: &mut Sim, w: &str| sim.apply(Input::Act { actor: me, action: Action::Speak { to: trader, words: w.into() }, source: Source::Player, key: None });
    say(&mut sim, "Hello there.");
    let j1 = last_job(&sim);
    let p1 = proposal_for(&sim, &j1, Response { speech: Some("Hello.".into()), ..Default::default() });
    // The player speaks again before the reply lands: the old reply is stale.
    say(&mut sim, "Did you see the fire?");
    let r = sim.apply(Input::Proposal(p1));
    assert!(r.rejected.as_deref().is_some_and(|x| x.contains("stale")), "{:?}", r.rejected);
    // A fresh one goes through, once.
    let j2 = last_job(&sim);
    let p2 = proposal_for(&sim, &j2, Response { speech: Some("No, I was at my cart.".into()), ..Default::default() });
    assert!(sim.apply(Input::Proposal(p2.clone())).rejected.is_none());
    assert!(sim.apply(Input::Proposal(p2)).rejected.as_deref() == Some("job already completed"));
    // A handle the context never offered: refused (and recorded), while
    // the words themselves are still said.
    say(&mut sim, "Tell me.");
    let j3 = last_job(&sim);
    let p3 = proposal_for(&sim, &j3, Response { speech: Some("Look.".into()), cites: vec!["I99".into()], ..Default::default() });
    let r = sim.apply(Input::Proposal(p3));
    assert!(r.rejected.is_none(), "{:?}", r.rejected);
    assert!(sim.journal.last().unwrap().outcome.contains("reference I99 (not offered)"));
    // Nothing but an unoffered reference: nothing valid left, refused.
    say(&mut sim, "And?");
    let j3b = last_job(&sim);
    let p3b = proposal_for(&sim, &j3b, Response { cites: vec!["I99".into()], ..Default::default() });
    assert!(sim.apply(Input::Proposal(p3b)).rejected.unwrap().contains("not offered"));
    // An action on behalf of someone else's item.
    say(&mut sim, "Show me.");
    let j4 = last_job(&sim);
    let p4 = proposal_for(&sim, &j4, Response { action: Some(ProposedAction::ShareClaim { item: "I1".into(), to: "P1".into() }), ..Default::default() });
    assert!(sim.apply(Input::Proposal(p4)).rejected.is_some());
    // A reply for someone who has since died.
    say(&mut sim, "Wait!");
    let j5 = last_job(&sim);
    let p5 = proposal_for(&sim, &j5, Response { speech: Some("...".into()), ..Default::default() });
    sim.apply(Input::Death { agent: trader, pos: [0, 0], by: None });
    assert!(sim.apply(Input::Proposal(p5)).rejected.is_some());
}

#[test]
fn a_reply_keeps_its_valid_parts_and_records_the_refused_ones() {
    let mut sim = Sim::new(&tiny(), SimConfig::default());
    until(&mut sim, SimTime::at(1, 9, 30));
    let (me, trader) = (sim.roster[PLAYER], sim.roster[TRADER]);
    beside(&mut sim, me, trader);
    let say = |sim: &mut Sim, w: &str| sim.apply(Input::Act { actor: me, action: Action::Speak { to: trader, words: w.into() }, source: Source::Player, key: None });
    let last_words = |sim: &Sim| sim.conversation(me, trader).unwrap().turns.last().map(|t| (t.speaker, t.text.clone())).unwrap();
    // As played: good words, a memory citing a word that isn't a handle.
    say(&mut sim, "What is your name?");
    let j = last_job(&sim);
    let episodes = sim.episodes.get(&trader).map_or(0, |e| e.len());
    let reply = Response { speech: Some("What brings you here?".into()), memory: vec![MemoryProposal { kind: "summary".into(), text: "A polite stranger.".into(), cites: vec!["policy".into()] }], ..Default::default() };
    let r = sim.apply(Input::Proposal(proposal_for(&sim, &j, reply)));
    assert!(r.rejected.is_none(), "{:?}", r.rejected);
    assert_eq!(last_words(&sim), (trader, "What brings you here?".to_string()), "the words are said");
    assert_eq!(sim.episodes.get(&trader).map_or(0, |e| e.len()), episodes, "the ungrounded memory is not kept");
    assert!(sim.journal.last().unwrap().outcome.contains("cites nothing the person holds"));
    // Handles in speech become words: the listener addressed by handle is
    // dropped from the address.
    say(&mut sim, "Hello?");
    let j = last_job(&sim);
    let c = context::build(&sim, &j, &ContextBudget::default()).unwrap();
    let ph = c.allowed.iter().find(|(_, r)| *r == Ref::Agent(me)).unwrap().0.clone();
    let reply = Response { speech: Some(format!("What brings you to town today, {ph}? {ph}, I asked you.")), ..Default::default() };
    assert!(sim.apply(Input::Proposal(proposal_for(&sim, &j, reply))).rejected.is_none());
    assert_eq!(last_words(&sim).1, "What brings you to town today? I asked you.");
    // An action the rules refuse (more coins than they hold): the action
    // is dropped, the words still said, no coins move.
    say(&mut sim, "Trade?");
    let j = last_job(&sim);
    let coins = sim.ledger.balance(crate::settlement::economy::Owner::Agent(trader), Good::Coins);
    let reply = Response { speech: Some("I'll pay well.".into()), action: Some(ProposedAction::OfferTrade { to: ph.clone(), give: "coins".into(), give_qty: 6, get: "grain".into(), get_qty: 1 }), ..Default::default() };
    if coins > 0 {
        sim.give(trader, me, Good::Coins, coins).unwrap();
    }
    let r = sim.apply(Input::Proposal(proposal_for(&sim, &j, reply)));
    assert!(r.rejected.is_none(), "{:?}", r.rejected);
    assert_eq!(last_words(&sim).1, "I'll pay well.");
    assert!(sim.offers.values().all(|o| o.from != trader), "no offer was made");
    assert!(sim.journal.last().unwrap().outcome.contains("an action ("));
    // Out of earshot: the whole reply is refused.
    say(&mut sim, "Bye.");
    let j = last_job(&sim);
    let reply = proposal_for(&sim, &j, Response { speech: Some("Farewell.".into()), ..Default::default() });
    let far = sim.agents[&me].pos;
    sim.agents.get_mut(&me).unwrap().pos = [far[0] + 200.0, far[1]];
    assert!(sim.apply(Input::Proposal(reply)).rejected.unwrap().contains("too far away"));
}

#[test]
fn nobody_answers_for_the_player() {
    let mut sim = Sim::new(&tiny(), SimConfig::default());
    until(&mut sim, SimTime::at(1, 10, 30));
    let (me, keeper) = (sim.roster[PLAYER], sim.roster[crate::settlement::tests::KEEPER]);
    beside(&mut sim, me, keeper);
    sim.apply(Input::Act { actor: me, action: Action::Speak { to: keeper, words: "How are you?".into() }, source: Source::Player, key: None });
    // The player knows something they could share.
    let keeper_items: Vec<_> = sim.shareable(keeper).into_iter().map(|(_, i)| i).collect();
    sim.apply(Input::Act { actor: keeper, action: Action::ShareClaim { to: me, item: keeper_items[0] }, source: Source::Dev, key: None });
    let j = last_job(&sim);
    let c = context::build(&sim, &j, &ContextBudget::default()).unwrap();
    assert!(!c.user.contains("AskTestimony"), "not offered when talking with the player");
    // Even if a reply asks anyway: the keeper asks aloud, the player says
    // nothing and shares nothing.
    let ph = c.allowed.iter().find(|(_, r)| *r == Ref::Agent(me)).unwrap().0.clone();
    let reply = proposal_for(&sim, &j, Response { action: Some(ProposedAction::AskTestimony { of: ph }), ..Default::default() });
    let r = sim.apply(Input::Proposal(reply));
    assert!(r.rejected.is_some(), "not offered, so refused: {:?}", r.changes.len());
    sim.apply(Input::Act { actor: keeper, action: Action::AskTestimony { of: me }, source: Source::Dev, key: None });
    let turns = &sim.conversation(me, keeper).unwrap().turns;
    assert!(turns.iter().all(|t| t.speaker != me || t.text == "How are you?"), "only the player's own words: {turns:?}");
    assert_eq!(turns.last().unwrap().speaker, keeper);
    assert!(sim.exposures.values().all(|e| e.speaker != Some(me)), "the player shared nothing");
}

#[test]
fn small_talk_sees_the_player_by_their_look_and_the_persons_own_day() {
    let mut sim = Sim::new(&tiny(), SimConfig::default());
    until(&mut sim, SimTime::at(1, 10, 30));
    let (me, keeper) = (sim.roster[PLAYER], sim.roster[crate::settlement::tests::KEEPER]);
    beside(&mut sim, me, keeper);
    sim.apply(Input::Act { actor: me, action: Action::Speak { to: keeper, words: "How has your day been?".into() }, source: Source::Player, key: None });
    let c = context::build(&sim, &last_job(&sim), &ContextBudget::default()).unwrap();
    let ctx: serde_json::Value = serde_json::from_str(&c.user).unwrap();
    // "You" is the interface's word for the player, never the world's.
    assert!(!c.user.contains("\"name\":\"You\"") && !c.user.contains("You (P"), "{}", c.user);
    assert!(ctx["task"].as_str().unwrap().contains("traveller (P1), who just said to you: \"How has your day been?\""), "{}", ctx["task"]);
    assert_eq!(ctx["people"][0]["name"], sim.called(keeper, me));
    assert!(sim.called(keeper, me).ends_with("traveller"));
    // Their own day, household and work: something true for small talk.
    let today = ctx["you"]["today"].as_array().unwrap();
    assert!(!today.is_empty() && today.iter().all(|t| t.as_str().unwrap().contains(" at ")), "{today:?}");
    assert_eq!(ctx["you"]["work"], "granary");
    assert!(ctx["you"]["lives_with"].as_array().unwrap().iter().any(|n| n == "Eda Elder"));
    // Nobody spoke of trade: no offer to make, and one made anyway is
    // dropped while the words stand.
    assert!(ctx["actions"].as_array().unwrap().iter().all(|a| a["kind"] != "OfferTrade"));
    let ph = c.allowed.iter().find(|(_, r)| *r == Ref::Agent(me)).unwrap().0.clone();
    let pushy = Response { speech: Some("Busy. Grain?".into()), action: Some(ProposedAction::OfferTrade { to: ph.clone(), give: "grain".into(), give_qty: 2, get: "coins".into(), get_qty: 4 }), ..Default::default() };
    let r = sim.apply(Input::Proposal(proposal_for(&sim, &last_job(&sim), pushy)));
    assert!(r.rejected.is_none(), "{:?}", r.rejected);
    assert!(sim.journal.last().unwrap().outcome.contains("nobody spoke of trade"));
    assert!(sim.offers.values().all(|o| o.from != keeper));
}

#[test]
fn memories_are_asked_for_only_with_something_to_rest_on_and_the_rules_remember_the_talk() {
    let mut sim = Sim::new(&tiny(), SimConfig::default());
    until(&mut sim, SimTime::at(1, 8, 30));
    let (me, keeper) = (sim.roster[PLAYER], sim.roster[crate::settlement::tests::KEEPER]);
    beside(&mut sim, me, keeper);
    let say = |sim: &mut Sim, w: &str| sim.apply(Input::Act { actor: me, action: Action::Speak { to: keeper, words: w.into() }, source: Source::Player, key: None });
    // Before the fire: nothing held to cite, so no memory field at all.
    say(&mut sim, "Seen any monsters today?");
    let c = context::build(&sim, &last_job(&sim), &ContextBudget::default()).unwrap();
    assert!(!c.allowed.iter().any(|(_, r)| matches!(r, Ref::Item(_))));
    assert!(!c.system.contains("memory"), "{}", c.system);
    assert_eq!(context::instructions(true), context::INSTRUCTIONS);
    let r = sim.apply(Input::Proposal(proposal_for(&sim, &last_job(&sim), Response { speech: Some("None, thank the stars.".into()), ..Default::default() })));
    assert!(r.rejected.is_none(), "{:?}", r.rejected);
    say(&mut sim, "Good. Take care.");
    // While the player stands there, the talk goes on; once they walk
    // away, the keeper remembers it in the rules' words.
    let before = sim.episodes.get(&keeper).map_or(0, |e| e.len());
    crate::settlement::tests::tick(&mut sim);
    assert_eq!(sim.episodes.get(&keeper).map_or(0, |e| e.len()), before);
    let p = sim.agent(me).pos;
    sim.agents.get_mut(&me).unwrap().pos = [p[0] + 300.0, p[1]];
    crate::settlement::tests::tick(&mut sim);
    let eps = &sim.episodes[&keeper];
    assert_eq!(eps.len(), before + 1, "one memory of the talk");
    let m = eps.last().unwrap();
    assert_eq!(m.people, vec![me]);
    assert!(m.summary.starts_with("Talked with the traveller at the "), "{}", m.summary);
    assert!(m.summary.contains("\"Seen any monsters today?\", \"Good. Take care.\""), "{}", m.summary);
    assert!(!m.summary.contains("thank the stars"), "only the player's own words: {}", m.summary);
    assert!(sim.talks.is_empty());
    // Meeting again, it's among what the keeper remembers of them.
    beside(&mut sim, me, keeper);
    say(&mut sim, "Hello again.");
    let c = context::build(&sim, &last_job(&sim), &ContextBudget::default()).unwrap();
    let ctx: serde_json::Value = serde_json::from_str(&c.user).unwrap();
    assert!(ctx["memories"].as_array().unwrap().iter().any(|e| e["memory"].as_str().unwrap().starts_with("Talked with the traveller")), "{}", ctx["memories"]);
    // After the fire the keeper holds what she saw: memories are asked for.
    until(&mut sim, SimTime::at(1, 10, 30));
    beside(&mut sim, me, keeper);
    say(&mut sim, "What happened?");
    let c = context::build(&sim, &last_job(&sim), &ContextBudget::default()).unwrap();
    assert!(c.system.contains("\"memory\""));
}

#[test]
fn trade_talk_offers_ready_made_fair_trades() {
    let mut sim = Sim::new(&tiny(), SimConfig::default());
    until(&mut sim, SimTime::at(1, 10, 30));
    let (me, keeper) = (sim.roster[PLAYER], sim.roster[crate::settlement::tests::KEEPER]);
    beside(&mut sim, me, keeper);
    sim.apply(Input::Act { actor: me, action: Action::Speak { to: keeper, words: "Could I buy some grain?".into() }, source: Source::Player, key: None });
    let j = last_job(&sim);
    let c = context::build(&sim, &j, &ContextBudget::default()).unwrap();
    let ctx: serde_json::Value = serde_json::from_str(&c.user).unwrap();
    let offers: Vec<&serde_json::Value> = ctx["actions"].as_array().unwrap().iter().filter(|a| a["kind"] == "OfferTrade").collect();
    assert!(!offers.is_empty(), "{}", c.user);
    for o in &offers {
        // Filled in, and fair at the market price.
        let value = |g: &serde_json::Value, q: &serde_json::Value| q.as_i64().unwrap() * if g == "coins" { 1 } else { crate::settlement::routine::PRICE };
        assert_eq!(value(&o["give"], &o["give_qty"]), value(&o["get"], &o["get_qty"]), "{o}");
    }
    // The model copies the partner as written in the conversation: still P1.
    let o = offers[0];
    let reply = Response {
        speech: Some("Here.".into()),
        action: Some(ProposedAction::OfferTrade { to: format!("{} (P1)", sim.called(keeper, me)), give: o["give"].as_str().unwrap().into(), give_qty: o["give_qty"].as_i64().unwrap(), get: o["get"].as_str().unwrap().into(), get_qty: o["get_qty"].as_i64().unwrap() }),
        ..Default::default()
    };
    let r = sim.apply(Input::Proposal(proposal_for(&sim, &j, reply)));
    assert!(r.rejected.is_none(), "{:?}", r.rejected);
    assert!(sim.offers.values().any(|o| o.from == keeper && o.to == me), "{}", sim.journal.last().unwrap().outcome);
}

#[test]
fn a_copied_option_list_shares_the_first_item_only() {
    let mut sim = Sim::new(&tiny(), SimConfig::default());
    until(&mut sim, SimTime::at(1, 10, 30));
    let (me, keeper) = (sim.roster[PLAYER], sim.roster[crate::settlement::tests::KEEPER]);
    beside(&mut sim, me, keeper);
    sim.apply(Input::Act { actor: me, action: Action::Speak { to: keeper, words: "What happened?".into() }, source: Source::Player, key: None });
    let j = last_job(&sim);
    let c = context::build(&sim, &j, &ContextBudget::default()).unwrap();
    let ctx: serde_json::Value = serde_json::from_str(&c.user).unwrap();
    let share = ctx["actions"].as_array().unwrap().iter().find(|a| a["kind"] == "ShareClaim").expect("something to share").clone();
    let list = share["item"].as_str().unwrap().to_string();
    let first = list.split('|').next().unwrap().to_string();
    let ph = c.allowed.iter().find(|(_, r)| *r == Ref::Agent(me)).unwrap().0.clone();
    let reply = Response { speech: Some("Here is what I know.".into()), action: Some(ProposedAction::ShareClaim { item: list.clone(), to: ph }), ..Default::default() };
    let r = sim.apply(Input::Proposal(proposal_for(&sim, &j, reply)));
    assert!(r.rejected.is_none(), "{:?}", r.rejected);
    let shared: Vec<crate::settlement::knowledge::Item> = r.changes.iter().filter_map(|c| match c {
        Change::Exposure(e) if e.recipient == me && e.speaker == Some(keeper) => Some(e.item),
        _ => None,
    }).collect();
    assert_eq!(shared.len(), 1, "one item shared: {shared:?}");
    assert!(list.contains('|'), "the keeper has several things to share: {list}");
    assert!(sim.journal.last().unwrap().outcome.contains(&format!("{first} shared")));
}

#[test]
fn the_parser_keeps_what_it_can_read() {
    // Repeated keys keep the last; booleans and numbers written as text
    // are read; an unreadable action is noted, the words kept.
    let r = budget::parse_response(r#"Sure. {"speech": "Aye.", "action": {"kind": "AskTestimony", "of": "P1", "of": "P2"}, "cites": ["I1", 3]}"#).unwrap();
    assert_eq!(r.speech.as_deref(), Some("Aye."));
    assert_eq!(r.action, Some(ProposedAction::AskTestimony { of: "P2".into() }));
    assert_eq!(r.cites, vec!["I1".to_string()]);
    let r = budget::parse_response(r#"{"speech": null, "action": {"kind": "Vote", "ballot": "B1", "yes": "false"}}"#).unwrap();
    assert_eq!(r.action, Some(ProposedAction::Vote { ballot: "B1".into(), yes: false }));
    let r = budget::parse_response(r#"{"speech": "Two grain.", "action": {"kind": "OfferTrade", "to": "P1", "give": "grain", "give_qty": "1-6", "get": "coins", "get_qty": "2"}, "memory": [{"text": "no kind"}]}"#).unwrap();
    assert_eq!(r.speech.as_deref(), Some("Two grain."));
    assert!(r.action.is_none());
    assert_eq!(r.unparsed.len(), 2, "{:?}", r.unparsed);
    let r = budget::parse_response(r#"{"speech": "Hm.", "action": "None"}"#).unwrap();
    assert!(r.action.is_none() && r.unparsed.is_empty(), "\"None\" as text is no action");
    assert!(budget::parse_response("I don't know.").is_err());
}

#[test]
fn a_late_trade_answer_cannot_trade_twice() {
    let mut sim = Sim::new(&tiny(), SimConfig::default());
    until(&mut sim, SimTime::at(1, 9, 30));
    let (me, trader) = (sim.roster[PLAYER], sim.roster[TRADER]);
    beside(&mut sim, me, trader);
    // The player offers; the trader's reasoning is asked to answer.
    let o = sim.new_offer(me, trader, (Good::Coins, 4), (Good::Grain, 2));
    let j = sim.request(trader, JobKind::Decision, JobTopic::Trade { offer: o }, 0.6, 0.6, 0.5);
    let job = sim.jobs[&j].clone();
    let p = proposal_for(&sim, &job, Response { action: Some(ProposedAction::AcceptTrade { offer: "O1".into() }), ..Default::default() });
    // Meanwhile the offer is settled by rule.
    sim.settle_offer(o, Source::Routine);
    let grain = sim.ledger.balance(crate::settlement::economy::Owner::Agent(me), Good::Grain);
    let r = sim.apply(Input::Proposal(p));
    assert!(r.rejected.is_some(), "the stale acceptance is refused");
    assert_eq!(sim.ledger.balance(crate::settlement::economy::Owner::Agent(me), Good::Grain), grain, "no second transfer");
}

#[test]
fn reflections_cannot_act_and_memories_must_rest_on_what_is_held() {
    let mut sim = Sim::new(&tiny(), SimConfig::default());
    until(&mut sim, SimTime::at(1, 10, 30));
    let keeper = sim.roster[crate::settlement::tests::KEEPER];
    let j = sim.request(keeper, JobKind::Reflection, JobTopic::Reflect { topic: Topic::Fire }, 0.3, 0.1, 0.5);
    let job = sim.jobs[&j].clone();
    let acting = proposal_for(&sim, &job, Response { action: Some(ProposedAction::Investigate), ..Default::default() });
    assert!(sim.apply(Input::Proposal(acting)).rejected.unwrap().contains("reflection"));
    // Speaking in a reflection: the words are dropped, a grounded memory kept.
    let j = sim.request(keeper, JobKind::Reflection, JobTopic::Reflect { topic: Topic::Fire }, 0.3, 0.1, 0.5);
    let job = sim.jobs[&j].clone();
    let c = context::build(&sim, &job, &ContextBudget::default()).unwrap();
    let item = c.allowed.iter().find(|(h, _)| h.starts_with('I')).unwrap().0.clone();
    let before = sim.episodes.get(&keeper).map_or(0, |e| e.len());
    let speaking = proposal_for(&sim, &job, Response { speech: Some("I'll tell everyone!".into()), memory: vec![MemoryProposal { kind: "summary".into(), text: "The granary burned.".into(), cites: vec![item] }], ..Default::default() });
    assert!(sim.apply(Input::Proposal(speaking)).rejected.is_none());
    assert_eq!(sim.episodes[&keeper].len(), before + 1);
    assert!(sim.journal.last().unwrap().outcome.contains("a reflection is private"));
    let j = sim.request(keeper, JobKind::Reflection, JobTopic::Reflect { topic: Topic::Fire }, 0.3, 0.1, 0.5);
    let job = sim.jobs[&j].clone();
    let invented = proposal_for(&sim, &job, Response { memory: vec![MemoryProposal { kind: "summary".into(), text: "I saw a dragon do it.".into(), cites: vec![] }], ..Default::default() });
    assert!(sim.apply(Input::Proposal(invented)).rejected.is_some());
    // A grounded one is stored with its sources and model.
    let j = sim.request(keeper, JobKind::Reflection, JobTopic::Reflect { topic: Topic::Fire }, 0.3, 0.1, 0.5);
    let job = sim.jobs[&j].clone();
    let c = context::build(&sim, &job, &ContextBudget::default()).unwrap();
    let item = c.allowed.iter().find(|(h, _)| h.starts_with('I')).unwrap().0.clone();
    let grounded = Box::new(ProposalIn { job: job.id, actor: keeper, kind: job.kind, topic: job.topic, versions: c.versions, allowed: c.allowed, response: Response { memory: vec![MemoryProposal { kind: "summary".into(), text: "The granary burned.".into(), cites: vec![item] }], ..Default::default() }, provider: "mock".into(), model: "mock-1".into(), input_hash: c.hash });
    assert!(sim.apply(Input::Proposal(grounded)).rejected.is_none());
    let ep = sim.episodes[&keeper].last().unwrap();
    assert!(ep.reflected.as_ref().is_some_and(|r| r.model == "mock-1" && !r.sources.is_empty()));
}

#[test]
fn the_mock_decides_from_the_request_alone() {
    let mut sim = Sim::new(&tiny(), SimConfig::default());
    until(&mut sim, SimTime::at(1, 10, 30));
    let keeper = sim.roster[crate::settlement::tests::KEEPER];
    let j = sim.request(keeper, JobKind::Reflection, JobTopic::Reflect { topic: Topic::Fire }, 0.3, 0.1, 0.5);
    let job = sim.jobs[&j].clone();
    let c = context::build(&sim, &job, &ContextBudget::default()).unwrap();
    let req = ProviderRequest { dispatch: DispatchId(1), job: j, attempt: 0, system: c.system.clone(), user: c.user.clone(), max_output: 200, reserved_input: c.estimate, seed: 42, timeout_ms: 15_000 };
    let a = respond(&req);
    assert_eq!(a, respond(&req), "deterministic for the same request");
    assert!(mock_tokens(&a) <= 200, "inside the output ceiling");
    assert!(budget::parse_response(&a).is_ok());
    // A real dispatch through the scheduler, validated by the reducer.
    let clock = ManualClock::new(0);
    let mut p = MockProvider::new(Arc::new(clock.clone()), 0);
    let mut s = Scheduler::new(BudgetConfig::default(), 1);
    s.enqueue(job.clone(), 0);
    s.dispatch(0, &mut p, false, &mut |jr| context::build(&sim, jr, &ContextBudget::default()));
    let out = s.poll(0, &mut p);
    let Some(Finished::Proposal(prop)) = out.into_iter().next() else { panic!("a proposal") };
    let r = sim.apply(Input::Proposal(prop));
    assert!(r.rejected.is_none(), "{:?}", r.rejected);
    let _: Arc<dyn RealClock> = Arc::new(clock);
}
