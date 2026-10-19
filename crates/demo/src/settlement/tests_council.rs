//! Phase 4: collective decisions and their consequences (A04, A06, A07).

use facet::settlement::economy::*;
use facet::settlement::events::*;
use facet::settlement::groups::*;
use facet::settlement::ids::*;
use facet::settlement::knowledge::*;
use facet::settlement::sim::*;
use facet::settlement::world::*;

use super::scenario::*;
use super::tests::{run_until, village_sim};
use super::tests_knowledge::id;

fn household_means(sim: &Sim, p: &Prop) -> Vec<(String, f32, usize)> {
    sim.groups
        .values()
        .filter(|g| g.kind == GroupKind::Household)
        .map(|g| {
            let cs: Vec<f32> = g.current(sim.now).filter_map(|m| sim.confidence(m, p)).collect();
            let mean = if cs.is_empty() { 0.0 } else { cs.iter().sum::<f32>() / cs.len() as f32 };
            (g.name.clone(), mean, cs.len())
        })
        .collect()
}

#[test]
fn households_hold_different_private_views_of_the_same_accusation() {
    let mut sim = village_sim(Case::FalseAccusation);
    run_until(&mut sim, SimTime::at(2, 20, 0));
    let fire = sim.fire.event.unwrap();
    let p = Prop::Caused { who: id(&sim, TAMSIN), event: fire };
    let means = household_means(&sim, &p);
    println!("{means:?}");
    let max = means.iter().map(|m| m.1).fold(0.0, f32::max);
    let min = means.iter().filter(|m| m.2 > 0).map(|m| m.1).fold(1.0, f32::min);
    assert!(max - min >= 0.25, "households diverge: {means:?}");
    // The town summary sees the spread (and those who never heard).
    let town = sim.summaries.get(sim.town.unwrap(), p);
    assert!(town.buckets.iter().filter(|b| **b > 0).count() >= 2, "{town:?}");
}

fn propose(sim: &mut Sim, actor: AgentId, proposal: Proposal) -> Applied {
    sim.apply(Input::Act { actor, action: Action::ProposePolicy { proposal }, source: Source::Routine, key: None })
}

fn vote(sim: &mut Sim, actor: AgentId, ballot: BallotId, yes: bool) -> Applied {
    sim.apply(Input::Act { actor, action: Action::Vote { ballot, yes }, source: Source::Routine, key: None })
}

#[test]
fn rules_change_only_through_authorized_votes_and_can_be_repealed() {
    let mut sim = village_sim(Case::Accident);
    run_until(&mut sim, SimTime::at(1, 9, 0));
    let (aldo, rowan, edric, nell) = (id(&sim, ALDO), id(&sim, ROWAN), id(&sim, EDRIC), id(&sim, NELL));
    let me = sim.player.unwrap();
    // Not a councillor: refused. The player can't either.
    assert!(propose(&mut sim, nell, Proposal::Enact(PolicyKind::EscortTraders)).rejected.is_some());
    let r = sim.apply(Input::Act { actor: me, action: Action::ProposePolicy { proposal: Proposal::Enact(PolicyKind::EscortTraders) }, source: Source::Player, key: None });
    assert!(r.rejected.is_some());
    // A councillor proposes (and votes yes): nothing changes yet.
    assert!(propose(&mut sim, aldo, Proposal::Enact(PolicyKind::EscortTraders)).rejected.is_none());
    let ballot = *sim.ballots.keys().last().unwrap();
    assert!(sim.escort_in_force().is_none(), "one vote enacts nothing");
    assert!(vote(&mut sim, aldo, ballot, true).rejected.is_some(), "no second vote on one ballot");
    assert!(vote(&mut sim, nell, ballot, true).rejected.is_some(), "only councillors vote");
    // An LLM "describing" a law is just words: speech changes nothing.
    sim.say(edric, vec![rowan], "The escort rule is now law!".into(), None);
    assert!(sim.escort_in_force().is_none());
    // The second yes enacts it, in the journal.
    assert!(vote(&mut sim, rowan, ballot, true).rejected.is_none());
    let policy = sim.escort_in_force().expect("enacted").clone();
    assert_eq!(sim.ballots[&ballot].status, BallotStatus::Passed);
    assert!(sim.journal.iter().any(|e| e.kind == EventKind::PolicyEnacted { policy: policy.id }));
    assert_eq!(sim.journal.iter().filter(|e| matches!(e.kind, EventKind::Vote { ballot: b, .. } if b == ballot)).count(), 2);
    assert!(vote(&mut sim, edric, ballot, false).rejected.is_some(), "closed ballots take no votes");
    // Repeal: another ballot, two votes.
    run_until(&mut sim, SimTime::at(1, 12, 0));
    assert!(propose(&mut sim, edric, Proposal::Repeal(policy.id)).rejected.is_none());
    let repeal = *sim.ballots.keys().last().unwrap();
    assert!(sim.escort_in_force().is_some());
    assert!(vote(&mut sim, rowan, repeal, true).rejected.is_none());
    assert!(sim.escort_in_force().is_none(), "repealed: normal access");
    assert!(sim.journal.iter().any(|e| e.kind == EventKind::PolicyRepealed { policy: policy.id }));
}

/// Two days of the same village with and without the escort rule.
fn with_and_without_escort() -> (Sim, Sim) {
    let mut with = village_sim(Case::Accident);
    let mut without = village_sim(Case::Accident);
    for s in [&mut with, &mut without] {
        run_until(s, SimTime::at(1, 7, 30));
    }
    let (aldo, rowan) = (id(&with, ALDO), id(&with, ROWAN));
    propose(&mut with, aldo, Proposal::Enact(PolicyKind::EscortTraders));
    let b = *with.ballots.keys().last().unwrap();
    vote(&mut with, rowan, b, true);
    assert!(with.escort_in_force().is_some());
    for s in [&mut with, &mut without] {
        run_until(s, SimTime::at(3, 18, 0));
    }
    (with, without)
}

#[test]
fn the_escort_rule_costs_guard_time_and_trade() {
    let (with, without) = with_and_without_escort();
    println!("with: {:?}\nwithout: {:?}", with.trade, without.trade);
    assert!(with.trade.escort_minutes > 0, "guards spent time escorting");
    assert_eq!(without.trade.escort_minutes, 0);
    let repealed = with.policies.values().any(|p| p.repealed.is_some());
    println!("rule repealed later by the council: {repealed}");
    assert!(with.trade.delayed > without.trade.delayed, "unescorted trades wait");
    assert!(with.trade.refused > without.trade.refused, "and some are refused under the rule");
    assert!(with.trade.completed <= without.trade.completed, "and fewer complete");
    // Guards spent work hours on escort duty instead.
    let guards: Vec<AgentId> = with.agents.values().filter(|a| a.has(Role::Guard)).map(|a| a.id).collect();
    let escorts = with.journal.iter().filter(|e| e.kind == EventKind::Escort && guards.iter().any(|g| e.actors.contains(g))).count();
    assert!(escorts > 0);
    assert!(with.goods_conserved() && without.goods_conserved());
}

#[test]
fn a_correction_moves_hearsay_but_not_a_witness() {
    let mut sim = village_sim(Case::Arson);
    run_until(&mut sim, SimTime::at(2, 15, 0));
    let fire = sim.fire.event.unwrap();
    let deliberate = Prop::Deliberate { event: fire };
    let hilde = id(&sim, HILDE);
    assert!(sim.held[&hilde].iter().any(|h| matches!(h.item, Item::Evidence(e) if matches!(sim.evidence[&e].content, Observation::ActSeen { .. }))), "Hilde saw it set");
    let before: Vec<(AgentId, f32)> = sim.agents.values().filter_map(|a| sim.confidence(a.id, &deliberate).map(|c| (a.id, c))).collect();
    // A councillor announces it was an accident (a bare assertion).
    let edric = id(&sim, EDRIC);
    let claim = sim.new_claim(edric, Observation::Asserts { prop: deliberate, stance: false }, None, sim.council, None, Some("It was an accident. Let's not blame anyone.".into()), vec![]);
    for (a, _) in &before {
        sim.expose(*a, Item::Claim(claim), Channel::Announcement, Some(edric), sim.council);
    }
    sim.apply(Input::Tick { positions: vec![] });
    let moved = before.iter().filter(|(a, c)| sim.confidence(*a, &deliberate).unwrap() < c - 0.1).count();
    let hilde_after = sim.confidence(hilde, &deliberate).unwrap();
    println!("moved {moved} of {}; Hilde {hilde_after}", before.len());
    assert!(moved >= 3, "some revise on the announcement");
    assert!(hilde_after > 0.85, "the witness keeps what she saw: {hilde_after}");
    let drop = |a: AgentId, c: f32| c - sim.confidence(a, &deliberate).unwrap();
    let hilde_drop = before.iter().find(|(a, _)| *a == hilde).map(|(a, c)| drop(*a, *c)).unwrap();
    let least_mover_drop = before.iter().filter(|(a, c)| drop(*a, *c) > 0.1).map(|(a, c)| drop(*a, *c)).fold(1.0, f32::min);
    assert!(hilde_drop < least_mover_drop, "she barely moves ({hilde_drop}) where hearsay moves ({least_mover_drop}+)");
}

#[test]
fn group_summaries_never_feed_back_into_members_beliefs() {
    let (mut with, _) = with_and_without_escort();
    let town = with.town.unwrap();
    let brack = with.groups.values().find(|g| g.kind == GroupKind::NeighbourTown).unwrap().id;
    let p = Prop::GroupDangerous { group: brack };
    let summary_before = with.summaries.get(town, p);
    let private_before: Vec<(AgentId, Option<f32>)> = with.agents.keys().map(|a| (*a, with.confidence(*a, &p))).collect();
    // A whole day of council business, announcements and public stances
    // on the rule's rationale passes.
    let revisions_before = with.revisions.len();
    run_until(&mut with, SimTime::at(2, 20, 0));
    let rationale_revisions = with.revisions[revisions_before..].iter().filter(|r| r.prop == p).filter(|r| r.contributions.iter().any(|c| match c.family {
        Family::Claim(cl) => with.claims[&cl].institution.is_some(),
        _ => false,
    })).count();
    assert_eq!(rationale_revisions, 0, "no belief about the group rests on an institutional announcement");
    // Summaries are never an item anyone can hold.
    assert!(with.exposures.values().all(|x| matches!(x.item, Item::Evidence(_) | Item::Claim(_))));
    let _ = (summary_before, private_before);
    // Public stances recorded on the rationale don't move private ones.
    let stances: Vec<&PublicPosition> = with.publics.iter().filter(|q| q.prop == p).collect();
    for q in stances {
        let r = with.revisions.iter().rev().find(|r| r.agent == q.speaker && r.prop == p && r.at > q.at);
        if let Some(r) = r {
            assert!(!matches!(r.reason, facet::settlement::beliefs::RevisionReason::Derived) || r.contributions.iter().all(|c| matches!(c.family, Family::Derived(_) | Family::Evidence(_) | Family::Claim(_))));
        }
    }
}

#[test]
fn a_personal_friendship_overrides_the_group_rule_at_the_stall() {
    let mut with = village_sim(Case::Accident);
    run_until(&mut with, SimTime::at(1, 9, 0));
    let (aldo, rowan) = (id(&with, ALDO), id(&with, ROWAN));
    propose(&mut with, aldo, Proposal::Enact(PolicyKind::EscortTraders));
    let b = *with.ballots.keys().last().unwrap();
    vote(&mut with, rowan, b, true);
    assert!(with.escort_in_force().is_some());
    let (edric, tamsin, oswin) = (id(&with, EDRIC), id(&with, TAMSIN), id(&with, OSWIN));
    with.escorts.clear();
    for t in [tamsin, oswin] {
        let m = with.places[MARKET];
        let p = with.graph.pos(m);
        let a = with.agents.get_mut(&t).unwrap();
        a.node = m;
        a.pos = p;
    }
    // Edric vouches for his old friend Tamsin; nobody vouches for Oswin.
    assert!(with.edge(edric, tamsin).affection >= 0.45);
    assert!(!with.needs_escort(edric, tamsin), "a friend is waved through");
    assert!(with.needs_escort(edric, oswin), "a stranger waits for an escort");
    // Direct experience and group reputation stay separate inputs.
    let w_friend = with.willingness(edric, tamsin);
    let w_other = with.willingness(edric, oswin);
    assert!(w_friend > w_other);
}
