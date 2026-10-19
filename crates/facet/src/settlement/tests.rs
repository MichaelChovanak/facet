//! Engine-level invariants on a tiny scenario (the village's acceptance
//! tests live in the demo crate).

use bevy::prelude::*;

use super::economy::*;
use super::events::*;
use super::groups::GroupKind;
use super::ids::*;
use super::plugin::*;
use super::scenario::*;
use super::sim::*;
use super::world::*;

pub(crate) const KEEPER: usize = 0;
pub(crate) const ELDER: usize = 3;
pub(crate) const TRADER: usize = 4;
pub(crate) const PLAYER: usize = 5;

/// Six people round a plaza: three councillors (one keeps the granary), an
/// elder who goes away for an hour, a visiting trader and the player.
pub(crate) fn tiny() -> ScenarioSpec {
    let l = |name: &str, kind, x: f32, z: f32, radius: f32| LocationSpec { name: name.into(), kind, pos: [x, z], radius };
    let locations = vec![
        l("plaza", LocationKind::Junction, 0.0, 0.0, 3.0),
        l("home", LocationKind::Home, 12.0, 0.0, 4.0),
        l("market", LocationKind::Market, 0.0, 14.0, 6.0),
        l("granary", LocationKind::Granary, -14.0, 14.0, 5.0),
        l("stones", LocationKind::Council, 6.0, 6.0, 4.0),
        l("camp", LocationKind::Arrival, 0.0, 34.0, 5.0),
        l("away", LocationKind::Away, 0.0, 400.0, 3.0),
    ];
    let edges = vec![(0, 1), (0, 2), (2, 3), (0, 4), (2, 5)];
    let groups = vec![
        GroupSpec { name: "the house".into(), kind: GroupKind::Household },
        GroupSpec { name: "Town".into(), kind: GroupKind::Town },
        GroupSpec { name: "Council".into(), kind: GroupKind::Council },
        GroupSpec { name: "Elsewhere".into(), kind: GroupKind::NeighbourTown },
    ];
    let resident = |name: &str, work: usize, roles: Vec<Role>, councillor: bool| AgentSpec {
        name: name.into(),
        kind: AgentKind::Resident,
        descriptor: name.to_lowercase(),
        household: Some(0),
        home: 1,
        work,
        roles,
        disposition: Disposition::default(),
        groups: if councillor { vec![0, 1, 2] } else { vec![0, 1] },
        official_of: if councillor { vec![2] } else { vec![] },
    };
    let agents = vec![
        resident("Kara Keep", 3, vec![Role::GranaryKeeper, Role::Councillor], true),
        resident("Fen Farm", 2, vec![Role::Farmer, Role::Councillor], true),
        resident("Cal Craft", 2, vec![Role::Crafter, Role::Councillor], true),
        resident("Eda Elder", 1, vec![Role::Elder], false),
        AgentSpec { name: "Tor Trader".into(), kind: AgentKind::Visitor, descriptor: "the trader".into(), household: None, home: 5, work: 2, roles: vec![Role::Trader], disposition: Disposition::default(), groups: vec![3], official_of: vec![] },
        AgentSpec { name: "You".into(), kind: AgentKind::Player, descriptor: "a traveller".into(), household: None, home: 0, work: 0, roles: vec![], disposition: Disposition::default(), groups: vec![], official_of: vec![] },
    ];
    ScenarioSpec {
        name: "tiny".into(),
        seed: 3,
        start: SimTime::at(1, 7, 0),
        locations,
        edges,
        groups,
        agents,
        relationships: vec![],
        stock: vec![
            (OwnerSpec::Group(1), Good::Grain, 40),
            (OwnerSpec::Group(1), Good::Coins, 20),
            (OwnerSpec::Group(0), Good::Grain, 6),
            (OwnerSpec::Group(0), Good::Coins, 10),
            (OwnerSpec::Agent(TRADER), Good::Grain, 20),
            (OwnerSpec::Agent(PLAYER), Good::Coins, 10),
            (OwnerSpec::Agent(PLAYER), Good::Grain, 6),
        ],
        errands: vec![Errand { agent: KEEPER, place: 3, from: SimTime::at(1, 9, 30), until: SimTime::at(1, 10, 30), note: "stores".into() }],
        trips: vec![Trip { agent: ELDER, leave: SimTime::at(1, 8, 0), back: SimTime::at(1, 9, 0) }],
        fire: Some(FireSpec { place: 3, at: SimTime::at(1, 10, 0), fixture: Fixture::Accident { actor: KEEPER }, loss: 0.5, alarm_at: 4 }),
        council_hour: 18,
    }
}

pub(crate) fn tick(sim: &mut Sim) -> Applied {
    sim.apply(Input::Tick { positions: vec![] })
}

/// Put `a` right beside `b` (as the engine's sampled positions would).
pub(crate) fn beside(sim: &mut Sim, a: AgentId, b: AgentId) {
    let p = sim.agent(b).pos;
    sim.agents.get_mut(&a).unwrap().pos = [p[0] + 0.5, p[1]];
}

pub(crate) fn until(sim: &mut Sim, t: SimTime) {
    while sim.now < t {
        tick(sim);
    }
}

/// A fixed script of inputs: ticks, player actions, a dev fire, a blow and
/// a death.
fn script(sim: &mut Sim) -> Vec<Applied> {
    let p = sim.roster[PLAYER];
    let trader = sim.roster[TRADER];
    let elder = sim.roster[ELDER];
    let mut out = Vec::new();
    for i in 0..400 {
        out.push(tick(sim));
        if i == 50 {
            // Stand the player next to the trader and buy.
            beside(sim, p, trader);
            out.push(sim.apply(Input::Act { actor: p, action: Action::OfferTrade { to: trader, give: (Good::Coins, 4), get: (Good::Grain, 2) }, source: Source::Player, key: Some("buy-1".into()) }));
        }
        if i == 120 {
            out.push(sim.apply(Input::Dev(Dev::TriggerFire)));
        }
        if i == 200 {
            out.push(sim.apply(Input::Attack { attacker: Some(p), target: elder, damage: 30.0 }));
            out.push(sim.apply(Input::Death { agent: elder, pos: [120, 0], by: Some(p) }));
        }
    }
    out
}

#[test]
fn the_same_inputs_give_the_same_state_and_journal() {
    let mut a = Sim::new(&tiny(), SimConfig::default());
    let mut b = Sim::new(&tiny(), SimConfig::default());
    let ra = script(&mut a);
    let rb = script(&mut b);
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(serde_json::to_string(&a.journal).unwrap(), serde_json::to_string(&b.journal).unwrap());
    assert_eq!(ra, rb, "every change, in order");
    // Sequence numbers are strictly increasing through the journal.
    assert!(a.journal.windows(2).all(|w| w[0].seq < w[1].seq));
    // A different seed gives a different history (the streams matter).
    let mut spec = tiny();
    spec.seed = 4;
    let mut c = Sim::new(&spec, SimConfig::default());
    script(&mut c);
    assert_ne!(a.state_hash(), c.state_hash());
}

#[test]
fn duplicate_receipts_have_no_duplicate_effects() {
    let mut s = Sim::new(&tiny(), SimConfig::default());
    until(&mut s, SimTime::at(1, 8, 0));
    let (p, keeper) = (s.roster[PLAYER], s.roster[KEEPER]);
    beside(&mut s, p, keeper);
    let house = Owner::Group(s.agent(keeper).household.unwrap());
    let before = s.ledger.balance(house, Good::Grain);
    let give = || Input::Act { actor: p, action: Action::Give { to: keeper, good: Good::Grain, qty: 2 }, source: Source::Player, key: Some("gift-7".into()) };
    let first = s.apply(give());
    let second = s.apply(give());
    assert!(first.rejected.is_none());
    assert_eq!(second.rejected.as_deref(), Some("duplicate receipt"));
    assert_eq!(s.ledger.balance(house, Good::Grain), before + 2, "one gift, not two");
    // The same trade can't settle twice either (ledger idempotency key).
    let trader = s.roster[TRADER];
    let o = s.new_offer(p, trader, (Good::Coins, 2), (Good::Grain, 1));
    let legs = vec![Leg { from: Owner::Agent(p), to: Owner::Agent(trader), good: Good::Coins, qty: 2 }];
    let key = format!("offer:{o}");
    assert!(s.ledger.commit(TxId(900), TxKind::Trade, legs.clone(), key.clone(), vec![], s.now, Seq(1)).is_ok());
    assert_eq!(s.ledger.commit(TxId(901), TxKind::Trade, legs, key, vec![], s.now, Seq(2)).unwrap_err(), TxError::Duplicate);
    assert!(s.goods_conserved());
}

#[test]
fn deaths_are_attributable_tombstones_and_end_dealings() {
    let mut s = Sim::new(&tiny(), SimConfig::default());
    until(&mut s, SimTime::at(1, 10, 30));
    let (p, keeper) = (s.roster[PLAYER], s.roster[KEEPER]);
    let held_before = s.held.get(&keeper).map_or(0, |h| h.len());
    assert!(held_before > 0, "the keeper saw the fire");
    // A promise to the keeper, then the keeper dies by the player's hand.
    beside(&mut s, p, keeper);
    let r = s.apply(Input::Act { actor: p, action: Action::MakePromise { to: keeper, good: Good::Grain, qty: 3, deadline: SimTime::at(2, 12, 0) }, source: Source::Player, key: None });
    assert!(r.rejected.is_none(), "{:?}", r.rejected);
    s.apply(Input::Death { agent: keeper, pos: [-140, 140], by: Some(p) });
    let a = s.agent(keeper);
    assert!(matches!(a.life, Life::Dead { by: Some(by), .. } if by == p));
    let death = s.journal.iter().rev().find(|e| e.kind == EventKind::Death).unwrap();
    assert_eq!(death.actors, vec![p, keeper], "the killer and the dead, by persistent ID");
    assert_eq!(s.held.get(&keeper).map_or(0, |h| h.len()), held_before, "history stays");
    assert!(s.commitments.values().all(|c| c.promisee != keeper || matches!(c.status, CommitmentStatus::Suspended { .. })));
    // The dead can't be dealt with, and don't come back.
    let r = s.apply(Input::Act { actor: p, action: Action::Give { to: keeper, good: Good::Grain, qty: 1 }, source: Source::Player, key: None });
    assert!(r.rejected.is_some());
    let r = s.apply(Input::Death { agent: keeper, pos: [0, 0], by: None });
    assert_eq!(r.changes.iter().filter(|c| matches!(c, Change::Event(e) if e.kind == EventKind::Death)).count(), 0, "one death only");
}

fn count_kind(s: &Sim, f: impl Fn(&EventKind) -> bool) -> usize {
    s.journal.iter().filter(|e| f(&e.kind)).count()
}

#[test]
fn accelerated_time_runs_each_due_transition_once_and_never_skips() {
    let run = |step: i64, due_cap: usize| {
        let config = SimConfig { step, due_per_step: due_cap, ..SimConfig::default() };
        let mut s = Sim::new(&tiny(), config);
        let mut max_backlog = 0;
        while s.now < SimTime::at(3, 8, 0) {
            tick(&mut s);
            max_backlog = max_backlog.max(s.metrics.due_backlog);
        }
        // Let anything still waiting drain.
        for _ in 0..200 {
            tick(&mut s);
        }
        let rations = s.ledger.txs.iter().filter(|t| t.kind == TxKind::Ration).count();
        (count_kind(&s, |k| *k == EventKind::Fire), rations, count_kind(&s, |k| *k == EventKind::Alarm), max_backlog, s.metrics.due_backlog)
    };
    let normal = run(10 * SECOND, 64);
    let fast = run(5 * MINUTE, 64);
    let capped = run(5 * MINUTE, 1);
    for r in [normal, fast, capped] {
        assert_eq!((r.0, r.1, r.2), (1, 3, 1), "fire, three days of rations, one alarm: {r:?}");
        assert_eq!(r.4, 0, "nothing left waiting");
    }
    assert!(capped.3 > 0, "a capped step reports a backlog instead of skipping");
}

#[test]
fn snapshots_round_trip_ids_order_and_future() {
    let mut a = Sim::new(&tiny(), SimConfig::default());
    script(&mut a);
    let json = serde_json::to_string(&a).unwrap();
    let mut b: Sim = serde_json::from_str(&json).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(a.ids, b.ids);
    assert_eq!(a.journal.iter().map(|e| (e.id, e.seq)).collect::<Vec<_>>(), b.journal.iter().map(|e| (e.id, e.seq)).collect::<Vec<_>>());
    for _ in 0..500 {
        tick(&mut a);
        tick(&mut b);
    }
    assert_eq!(a.state_hash(), b.state_hash(), "the restored world runs on identically");
}

// ── Bevy binding ─────────────────────────────────────────────────────────

fn binding_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(Assets::<Mesh>::default())
        .insert_resource(crate::human::HumanAssets {
            material: Handle::default(),
            fog: Handle::default(),
            mote: Handle::default(),
            sword: Handle::default(),
            spear: Handle::default(),
            branch_sword: Handle::default(),
            branch_spear: Handle::default(),
        })
        .add_message::<crate::combat::CombatHit>()
        .add_message::<crate::stats::Died>()
        .insert_resource(Settlement::new(Sim::new(&tiny(), SimConfig::default())))
        .add_plugins(SettlementPlugin);
    app
}

fn bodies_of(app: &mut App, agent: AgentId) -> Vec<Entity> {
    let mut q = app.world_mut().query::<(Entity, &SettlementBody)>();
    q.iter(app.world()).filter(|(_, b)| b.agent == agent).map(|(e, _)| e).collect()
}

#[test]
fn a_person_who_leaves_and_returns_gets_a_new_body_and_keeps_their_identity() {
    let mut app = binding_app();
    app.update();
    let elder = app.world().resource::<Settlement>().sim.roster[ELDER];
    let first = bodies_of(&mut app, elder);
    assert_eq!(first.len(), 1);
    // Away: the body goes.
    let mut s = app.world_mut().resource_mut::<Settlement>();
    until(&mut s.sim, SimTime::at(1, 8, 5));
    app.update();
    app.update();
    assert!(bodies_of(&mut app, elder).is_empty());
    assert!(app.world().get_entity(first[0]).is_err());
    // Back: a new body, the same person and history.
    let mut s = app.world_mut().resource_mut::<Settlement>();
    until(&mut s.sim, SimTime::at(1, 9, 5));
    app.update();
    let second = bodies_of(&mut app, elder);
    assert_eq!(second.len(), 1);
    assert_ne!(second[0], first[0], "a new runtime binding");
    let s = app.world().resource::<Settlement>();
    assert_eq!(s.bodies[&elder], second[0]);
    assert!(s.sim.journal.iter().any(|e| e.kind == EventKind::Returned && e.actors == vec![elder]));
}

/// Stands in for `human::fall_apart`: despawns the dead in PostUpdate.
fn despawn_dead(mut commands: Commands, mut died: MessageReader<crate::stats::Died>) {
    for d in died.read() {
        commands.entity(d.entity).despawn();
    }
}

#[test]
fn a_death_is_captured_with_its_persistent_ids_before_the_body_despawns() {
    let mut app = binding_app();
    app.add_systems(PostUpdate, despawn_dead.after(super::plugin::capture_combat));
    app.update();
    let (keeper, player) = {
        let s = app.world().resource::<Settlement>();
        (s.sim.roster[KEEPER], s.sim.roster[PLAYER])
    };
    // The player gets a body (as `bind_player` does for the camera rig).
    let player_body = app.world_mut().spawn(SettlementBody { agent: player }).id();
    app.world_mut().resource_mut::<Settlement>().bodies.insert(player, player_body);
    let body = bodies_of(&mut app, keeper)[0];
    let hit = crate::combat::CombatHit { target: body, dir: Vec3::X, point: Vec3::ZERO, from: Vec3::ZERO, damage: 200.0, crit: false, technique: false, by: Some(player_body) };
    app.world_mut().write_message(hit);
    app.world_mut().write_message(crate::stats::Died { entity: body, at: Vec3::new(1.0, 0.0, 2.0), hit });
    app.update();
    assert!(app.world().get_entity(body).is_err(), "the body is gone");
    app.update();
    let s = app.world().resource::<Settlement>();
    assert!(matches!(s.sim.agent(keeper).life, Life::Dead { by: Some(b), .. } if b == player));
    let attack = s.sim.journal.iter().find(|e| matches!(e.kind, EventKind::Attack { .. })).unwrap();
    assert_eq!(attack.actors, vec![player, keeper]);
    // No new body for the dead.
    drop(s);
    app.update();
    assert!(bodies_of(&mut app, keeper).is_empty());
}

fn stepped_app() -> App {
    let mut app = binding_app();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)));
    app
}

#[test]
fn immediate_danger_overrides_a_pending_conversation() {
    let mut app = stepped_app();
    app.add_systems(Update, crate::human::flee.before(SettlementSet::Steer));
    app.update();
    let keeper = app.world().resource::<Settlement>().sim.roster[KEEPER];
    let body = bodies_of(&mut app, keeper)[0];
    app.world_mut().resource_mut::<Settlement>().engaged = Some(keeper);
    app.update();
    let here = app.world().get::<Transform>(body).unwrap().translation;
    assert_eq!(app.world().get::<crate::creature::Creature>(body).unwrap().chase, Some(here), "talking: stands still");
    // Danger from the east: the engine's flee runs the body, conversation or not.
    app.world_mut().entity_mut(body).insert(crate::human::Flee { from: here + Vec3::X, left: 3.0 });
    app.update();
    let chase = app.world().get::<crate::creature::Creature>(body).unwrap().chase.unwrap();
    assert!(chase.x < here.x - 1.0, "running west, away from it: {chase} from {here}");
}

#[test]
fn a_body_that_cannot_progress_reports_its_segment_blocked_and_never_arrives() {
    let mut app = stepped_app();
    app.update();
    let (elder, camp) = {
        let s = app.world().resource::<Settlement>();
        (s.sim.roster[KEEPER], s.sim.places[5])
    };
    // Send the keeper to the camp; no creature movement runs, so the body
    // stays put (a wall, in effect).
    app.world_mut().resource_mut::<Settlement>().sim.go(elder, camp, Activity::Work);
    for _ in 0..120 {
        app.update();
    }
    let s = app.world().resource::<Settlement>();
    assert!(s.sim.journal.iter().any(|e| matches!(e.kind, EventKind::RouteBlocked { .. }) && e.actors == vec![elder]), "the stuck segment was reported");
    assert_ne!(s.sim.agent(elder).node, camp, "never recorded as arrived");
    assert!(!s.sim.journal.iter().any(|e| e.kind == EventKind::Arrived && e.actors == vec![elder]));
}

#[test]
fn a_hung_provider_never_stalls_routines_or_flight() {
    use super::clock::ManualClock;
    use super::reasoning::mock::{Behaviour, ScriptedProvider};
    use super::reasoning::runtime::{Mode, Reasoning, ReasoningPlugin};
    use std::sync::Arc;
    let mut app = stepped_app();
    let clock = ManualClock::new(0);
    app.insert_resource(Reasoning {
        scheduler: super::reasoning::Scheduler::new(super::reasoning::BudgetConfig::default(), 1),
        provider: Box::new(ScriptedProvider::new(Arc::new(clock.clone()), vec![Behaviour::Hang])),
        clock: Arc::new(clock.clone()),
        budget: super::context::ContextBudget::default(),
        mode: Mode::Dispatch,
        outcomes: vec![],
    })
    .add_plugins(ReasoningPlugin)
    .add_systems(Update, crate::human::flee.before(SettlementSet::Steer));
    app.update();
    // The player asks the trader something: a dialogue job that will hang.
    let (me, trader, keeper) = {
        let s = app.world().resource::<Settlement>();
        (s.sim.roster[PLAYER], s.sim.roster[TRADER], s.sim.roster[KEEPER])
    };
    {
        let mut s = app.world_mut().resource_mut::<Settlement>();
        beside(&mut s.sim, me, trader);
        s.inbox.push_back(Input::Act { actor: me, action: Action::Speak { to: trader, words: "Did you see the fire?".into() }, source: Source::Player, key: None });
    }
    let start = app.world().resource::<Settlement>().sim.tick;
    let intents_before: Vec<Activity> = app.world().resource::<Settlement>().sim.agents.values().map(|a| a.intent.activity).collect();
    for i in 0..300 {
        clock.advance(100);
        app.update();
        if i == 150 {
            let body = bodies_of(&mut app, keeper)[0];
            let here = app.world().get::<Transform>(body).unwrap().translation;
            app.world_mut().entity_mut(body).insert(crate::human::Flee { from: here + Vec3::X, left: 3.0 });
        }
    }
    let s = app.world().resource::<Settlement>();
    let r = app.world().resource::<Reasoning>();
    assert!(r.scheduler.telemetry.dispatched[0] >= 1, "the dialogue went out");
    assert!(r.scheduler.telemetry.timeouts >= 1, "and timed out (no reply ever came)");
    assert!(s.sim.tick > start + 100, "the settlement kept stepping: {} -> {}", start, s.sim.tick);
    let intents_after: Vec<Activity> = s.sim.agents.values().map(|a| a.intent.activity).collect();
    assert_ne!(intents_before, intents_after, "routines moved on");
    let body = s.bodies[&keeper];
    let chase = app.world().get::<crate::creature::Creature>(body).unwrap().chase;
    assert!(chase.is_some(), "fleeing still steers the body");
}
