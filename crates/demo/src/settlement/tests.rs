//! Acceptance tests against the Ashgrove scenario (headless: the same
//! reducer the game runs, with simulated movement).

use facet::settlement::events::*;
use facet::settlement::ids::*;
use facet::settlement::knowledge::*;
use facet::settlement::sim::*;
use facet::settlement::world::*;

use super::scenario::*;

pub fn run_until(sim: &mut Sim, t: SimTime) -> Vec<Change> {
    let mut out = Vec::new();
    while sim.now < t {
        out.extend(sim.apply(Input::Tick { positions: vec![] }).changes);
    }
    out
}

pub fn village_sim(case: Case) -> Sim {
    Sim::new(&village(case, 7), SimConfig::default())
}

#[test]
fn smoke_two_days() {
    let mut sim = village_sim(Case::Accident);
    let t0 = std::time::Instant::now();
    run_until(&mut sim, SimTime::at(2, 20, 0));
    let fire = sim.fire.event.expect("the fire happened");
    let aware = sim.agents.values().filter(|a| sim.confidence(a.id, &Prop::FireOccurred { event: fire }).is_some_and(|c| c > 0.5)).count();
    println!("{:?} elapsed; ticks {}; journal {}; exposures {}; revisions {}; aware {aware}; trades {:?}; policies {}", t0.elapsed(), sim.tick, sim.journal.len(), sim.exposures.len(), sim.revisions.len(), sim.trade, sim.policies.len());
    for a in sim.agents.values().take(29) {
        println!("{:16} {:?} at {} {:?}", a.name, a.intent.activity, sim.graph.name(a.node), a.pos);
    }
    assert!(sim.goods_conserved());
}

pub fn dump(sim: &Sim) {
    let fire = sim.fire.event.unwrap();
    for a in sim.agents.values() {
        let mut line = format!("{:16}", a.name);
        if let Some(bs) = sim.beliefs.get(&a.id) {
            for (p, b) in bs {
                let tag = match p {
                    Prop::FireOccurred { .. } => "fire".to_string(),
                    Prop::Caused { who, .. } => format!("caused({})", sim.name(*who).split(' ').next().unwrap()),
                    Prop::Deliberate { .. } => "delib".into(),
                    Prop::TestimonyFalse { claim } => format!("lie({})", sim.name(sim.claims[claim].issuer).split(' ').next().unwrap()),
                    Prop::GroupDangerous { .. } => "brackDanger".into(),
                    Prop::EscortInForce => "escort".into(),
                    Prop::Present { who, .. } => format!("present({})", sim.name(*who).split(' ').next().unwrap()),
                    _ => continue,
                };
                line += &format!(" {tag}={:.2}", b.confidence);
            }
        }
        println!("{line}");
    }
    for b in sim.ballots.values() {
        println!("ballot {:?}", b);
    }
    for g in sim.groups.values().filter(|g| g.kind == facet::settlement::groups::GroupKind::Household) {
        use facet::settlement::economy::*;
        let o = Owner::Group(g.id);
        println!("{:20} grain {} wood {} coins {}", g.name, sim.ledger.balance(o, Good::Grain), sim.ledger.balance(o, Good::Firewood), sim.ledger.balance(o, Good::Coins));
    }
    println!("town grain {}", sim.ledger.balance(facet::settlement::economy::Owner::Group(sim.town.unwrap()), facet::settlement::economy::Good::Grain));
    for g in sim.agents.values().filter(|a| a.has(Role::Councillor)) {
        println!("concern {} = {:.2}", g.name, sim.concern(g.id));
    }
    let _ = fire;
}

/// Prints everyone's beliefs per fixture (`--ignored --nocapture`).
#[test]
#[ignore]
fn diag_cases() {
    for case in [Case::Accident, Case::Arson, Case::FalseAccusation] {
        let mut sim = village_sim(case);
        run_until(&mut sim, SimTime::at(3, 12, 0));
        println!("==== {case:?}: trades {:?}", sim.trade);
        dump(&sim);
    }
}
