//! Phase 3: the settlement is playable without inference (A02, A05, A09).
//! The player acts through the same `Input::Act` path the UI buttons use.

use std::collections::{BTreeMap, BTreeSet};

use facet::settlement::economy::*;
use facet::settlement::events::*;
use facet::settlement::ids::*;
use facet::settlement::knowledge::*;
use facet::settlement::sim::*;
use facet::settlement::world::*;

use super::scenario::*;
use super::tests::{run_until, village_sim};
use super::tests_knowledge::id;

/// Walk the player over to someone (the engine would sample this position).
fn go_to(sim: &mut Sim, who: AgentId) {
    let p = sim.player.unwrap();
    let at = sim.agent(who).pos;
    sim.apply(Input::Tick { positions: vec![(p, [(at[0] * 10.0) as i32 + 5, (at[1] * 10.0) as i32])] });
    // (The tick may have moved them on; stand next to where they are now.)
    let at = sim.agent(who).pos;
    sim.agents.get_mut(&p).unwrap().pos = [at[0] + 0.5, at[1]];
}

fn go_to_place(sim: &mut Sim, place: usize) {
    let p = sim.player.unwrap();
    let l = sim.places[place];
    let at = sim.graph.pos(l);
    sim.agents.get_mut(&p).unwrap().pos = at;
    sim.agents.get_mut(&p).unwrap().node = l;
}

fn act(sim: &mut Sim, action: Action) -> Applied {
    let p = sim.player.unwrap();
    sim.apply(Input::Act { actor: p, action, source: Source::Player, key: None })
}

#[test]
fn a_player_spends_a_day_trades_keeps_a_promise_and_investigates_the_fire() {
    let mut sim = village_sim(Case::Accident);
    let me = sim.player.unwrap();
    let (tamsin, nell, aldo, hilde) = (id(&sim, TAMSIN), id(&sim, NELL), id(&sim, ALDO), id(&sim, HILDE));
    let mut activities: BTreeMap<AgentId, BTreeSet<Activity>> = BTreeMap::new();
    let mut step = |sim: &mut Sim, t: SimTime| {
        while sim.now < t {
            sim.apply(Input::Tick { positions: vec![] });
            for a in sim.agents.values() {
                activities.entry(a.id).or_default().insert(a.intent.activity);
            }
        }
    };
    // Morning: buy grain from Tamsin's cart.
    step(&mut sim, SimTime::at(1, 10, 0));
    go_to(&mut sim, tamsin);
    let before = (sim.ledger.balance(Owner::Agent(me), Good::Coins), sim.ledger.balance(Owner::Agent(me), Good::Grain));
    let r = act(&mut sim, Action::OfferTrade { to: tamsin, give: (Good::Coins, 6), get: (Good::Grain, 3) });
    assert!(r.rejected.is_none(), "{:?}", r.rejected);
    let after = (sim.ledger.balance(Owner::Agent(me), Good::Coins), sim.ledger.balance(Owner::Agent(me), Good::Grain));
    assert_eq!(after, (before.0 - 6, before.1 + 3), "the trade went through");
    // Promise the Millers grain, then keep it.
    go_to(&mut sim, hilde);
    let r = act(&mut sim, Action::MakePromise { to: hilde, good: Good::Grain, qty: 3, deadline: SimTime::at(2, 12, 0) });
    assert!(r.rejected.is_none(), "{:?}", r.rejected);
    let promise = *sim.commitments.keys().last().unwrap();
    let r = act(&mut sim, Action::FulfillPromise { commitment: promise });
    assert!(r.rejected.is_none(), "{:?}", r.rejected);
    assert!(matches!(sim.commitments[&promise].status, CommitmentStatus::Fulfilled { .. }));
    let thanks = sim.rels.get(hilde, facet::settlement::relationships::Target::Agent(me)).unwrap();
    assert!(thanks.honesty > 0.55, "keeping a promise earns trust");
    // Don't wait for day two: start the fire now.
    let r = sim.apply(Input::Dev(Dev::TriggerFire));
    assert!(r.rejected.is_none());
    let fire = sim.fire.event.unwrap();
    step(&mut sim, SimTime::at(1, 11, 0));
    // Search the granary once the flames are out.
    go_to_place(&mut sim, GRANARY);
    act(&mut sim, Action::Investigate);
    let found: Vec<EvidenceId> = sim.held[&me].iter().filter_map(|h| if let Item::Evidence(e) = h.item { Some(e) } else { None }).filter(|e| sim.evidence[e].kind == EvidenceKind::Physical).collect();
    let lantern = found.iter().copied().find(|e| matches!(sim.evidence[e].content, Observation::Found { trace: Trace::SmashedLantern { .. }, .. })).expect("the smashed lantern is there to find");
    // Interview a witness.
    go_to(&mut sim, nell);
    let held = sim.held[&me].len();
    let r = act(&mut sim, Action::AskTestimony { of: nell });
    assert!(r.rejected.is_none());
    assert!(sim.held[&me].len() > held, "Nell told the player what she saw");
    assert!(r.changes.iter().any(|c| matches!(c, Change::Speech { speaker, .. } if *speaker == nell)), "in words, too");
    // Present the lantern to a councillor: it bears on their beliefs.
    go_to(&mut sim, aldo);
    let r = act(&mut sim, Action::ShareClaim { to: aldo, item: Item::Evidence(lantern) });
    assert!(r.rejected.is_none(), "{:?}", r.rejected);
    let x = sim.held[&aldo].iter().find(|h| h.item == Item::Evidence(lantern)).expect("Aldo holds it now");
    assert!(matches!(x.route, facet::settlement::beliefs::Route::Shown { by } if by == me));
    let deliberate = sim.confidence(aldo, &Prop::Deliberate { event: fire }).unwrap();
    assert!(deliberate < 0.25, "a smashed lantern looks like an accident: {deliberate}");
    // Presenting something you don't hold is refused.
    let foreign = sim.evidence.keys().copied().find(|e| !sim.holds(me, Item::Evidence(*e))).unwrap();
    assert!(act(&mut sim, Action::ShareClaim { to: aldo, item: Item::Evidence(foreign) }).rejected.is_some());
    // The rest of the day: everyone goes about their life.
    step(&mut sim, SimTime::at(2, 7, 0));
    for a in sim.agents.values().filter(|a| a.kind == AgentKind::Resident && a.alive()) {
        let did = &activities[&a.id];
        assert!(did.len() >= 3, "{} did only {did:?}", a.name);
        assert!(did.contains(&Activity::Rest) && did.contains(&Activity::Eat), "{} rested and ate: {did:?}", a.name);
    }
    assert!(sim.goods_conserved(), "goods are conserved across every trade and meal");
    assert!(sim.trade.completed >= 2);
}

#[test]
fn the_fire_changes_stock_and_knowledge_exactly_once() {
    let mut sim = village_sim(Case::Arson);
    run_until(&mut sim, SimTime::at(1, 9, 0));
    let town = Owner::Group(sim.town.unwrap());
    let grain = sim.ledger.balance(town, Good::Grain);
    assert!(sim.apply(Input::Dev(Dev::TriggerFire)).rejected.is_none());
    let after = sim.ledger.balance(town, Good::Grain);
    assert!(after < grain, "the granary lost grain");
    let seen = sim.evidence.values().filter(|e| matches!(e.content, Observation::FireSeen { .. })).count();
    // A second trigger, and the scheduled noon fire on day two, do nothing.
    assert!(sim.apply(Input::Dev(Dev::TriggerFire)).rejected.is_some());
    run_until(&mut sim, SimTime::at(2, 13, 0));
    assert_eq!(sim.journal.iter().filter(|e| e.kind == EventKind::Fire).count(), 1);
    assert_eq!(sim.ledger.txs.iter().filter(|t| t.kind == TxKind::Fire).count(), 1);
    assert_eq!(sim.evidence.values().filter(|e| matches!(e.content, Observation::FireSeen { .. })).count(), seen, "nobody perceives it twice");
    assert!(sim.goods_conserved());
}

#[test]
fn an_unreachable_destination_is_reported_never_arrived() {
    let mut sim = village_sim(Case::Accident);
    run_until(&mut sim, SimTime::at(1, 8, 0));
    let granary = sim.places[GRANARY];
    let market = sim.places[MARKET];
    let fields = sim.places[FIELDS];
    let south = sim.places[SOUTH];
    // Cut every way into the granary.
    for (a, b) in [(market, granary), (granary, fields)] {
        sim.graph.block(a, b, SimTime::at(9, 0, 0));
    }
    let _ = south;
    let hilde = id(&sim, HILDE);
    sim.go(hilde, granary, Activity::Work);
    let a = sim.agent(hilde);
    assert!(a.travel.is_none(), "no route: not travelling");
    assert!(sim.journal.iter().any(|e| matches!(e.kind, EventKind::Unreachable { goal } if goal == granary) && e.actors == vec![hilde]));
    // A false arrival (a waypoint not being walked to) is ignored.
    sim.apply(Input::Arrived { agent: hilde, node: granary });
    assert_ne!(sim.agent(hilde).node, granary);
}
