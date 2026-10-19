//! Phase 2: knowledge boundaries, provenance, and the exact contexts a
//! model would receive (A03, A04, A05, A11).

use std::collections::BTreeSet;

use facet::settlement::beliefs::Held;
use facet::settlement::context::{self, ContextBudget};
use facet::settlement::events::*;
use facet::settlement::groups::Audience;
use facet::settlement::ids::*;
use facet::settlement::knowledge::*;
use facet::settlement::relationships::{Effect, Target};
use facet::settlement::sim::*;
use facet::settlement::world::*;

use super::scenario::*;
use super::tests::{run_until, village_sim};

pub fn id(sim: &Sim, index: usize) -> AgentId {
    sim.roster[index]
}

pub fn reflect_job(sim: &Sim, a: AgentId) -> JobRequest {
    JobRequest { id: JobId(9999), actor: a, kind: JobKind::Reflection, topic: JobTopic::Reflect { topic: Topic::Fire }, created: sim.now, seq: Seq(0), consequence: 0.5, urgency: 0.1, novelty: 0.5 }
}

pub fn context_of(sim: &Sim, a: AgentId) -> String {
    match context::build(sim, &reflect_job(sim, a), &ContextBudget::default()) {
        Ok(c) => format!("{}\n{}", c.system, c.user),
        Err(e) => format!("declined: {e:?}"),
    }
}

fn fire_items(sim: &Sim, a: AgentId) -> Vec<&Held> {
    let fire = sim.fire.event.unwrap();
    sim.held
        .get(&a)
        .into_iter()
        .flatten()
        .filter(|h| {
            let c = match h.item {
                Item::Evidence(e) => sim.evidence[&e].content,
                Item::Claim(c) => sim.claims[&c].content,
            };
            c.event() == Some(fire)
        })
        .collect()
}

#[test]
fn an_absent_resident_learns_of_the_fire_only_through_a_valid_delivery() {
    let mut sim = village_sim(Case::Accident);
    let maud = id(&sim, MAUD);
    run_until(&mut sim, SimTime::at(2, 20, 0));
    let fire = sim.fire.event.unwrap();
    assert!(sim.agent(maud).away);
    assert!(fire_items(&sim, maud).is_empty(), "nothing reached her while away");
    assert!(sim.confidence(maud, &Prop::FireOccurred { event: fire }).is_none(), "she can't believe or deny what she never heard");
    let ctx = context_of(&sim, maud);
    assert!(ctx.starts_with("declined"), "away: no context at all ({ctx})");
    // Back home, she hears it from someone.
    run_until(&mut sim, SimTime::at(3, 14, 0));
    let items = fire_items(&sim, maud);
    assert!(!items.is_empty(), "by afternoon someone has told her");
    for h in &items {
        let x = &sim.exposures[&h.exposure];
        assert!(x.at >= SimTime::at(3, 9, 0), "delivered after her return");
        assert!(x.speaker.is_some() && matches!(x.channel, Channel::Conversation | Channel::Messenger | Channel::Announcement), "told by someone: {x:?}");
    }
    let ctx = context_of(&sim, maud);
    assert!(ctx.contains("granary"), "now her context has it");
}

#[test]
fn a_witness_knows_more_than_someone_who_heard_the_announcement() {
    let mut sim = village_sim(Case::Accident);
    run_until(&mut sim, SimTime::at(2, 12, 40));
    let hilde = id(&sim, HILDE);
    // Someone who heard the alarm announced (and at most saw smoke from afar).
    let hearer = sim
        .agents
        .values()
        .map(|a| a.id)
        .find(|a| {
            let items = fire_items(&sim, *a);
            items.iter().any(|h| matches!(sim.exposures[&h.exposure].channel, Channel::Announcement | Channel::Messenger))
                && items.iter().all(|h| match h.item {
                    Item::Evidence(e) => matches!(sim.evidence[&e].content, Observation::FireSeen { sight: Sight::Smoke, .. } | Observation::PersonSeen { at_scene: false, .. }),
                    Item::Claim(c) => matches!(sim.claims[&c].content, Observation::FireSeen { .. }),
                })
        })
        .expect("someone heard the announcement without seeing the scene");
    let seen_people = |a: AgentId| fire_items(&sim, a).iter().filter(|h| matches!(h.item, Item::Evidence(e) if matches!(sim.evidence[&e].content, Observation::PersonSeen { at_scene: true, .. }))).count();
    assert!(seen_people(hilde) > 0, "the witness saw who was at the granary");
    assert_eq!(seen_people(hearer), 0, "the announcement said only that it burned");
    let fire = sim.fire.event.unwrap();
    assert!(sim.confidence(hearer, &Prop::FireOccurred { event: fire }).unwrap() > 0.5);
    for p in [Prop::Caused { who: id(&sim, TAMSIN), event: fire }, Prop::Present { who: id(&sim, TAMSIN), event: fire }] {
        assert!(sim.confidence(hearer, &p).is_none(), "{p:?}: the hearer has nothing about causes");
    }
}

#[test]
fn ten_retellings_make_one_contribution_and_one_reputation_penalty() {
    let mut sim = village_sim(Case::FalseAccusation);
    run_until(&mut sim, SimTime::at(2, 13, 5));
    let claim = sim.privileged_truth().false_claim.expect("the accusation was made");
    let tamsin = id(&sim, TAMSIN);
    let fire = sim.fire.event.unwrap();
    // Someone who wasn't at the market, told the same accusation by ten people.
    let corwin = id(&sim, CORWIN);
    // (Not anyone who knows better: the culprit, or someone who saw Corwin
    // elsewhere; they would rightly discount the story.)
    let knows_better = |a: AgentId| {
        a == id(&sim, HILDE)
            || sim.held.get(&a).into_iter().flatten().any(|h| matches!(h.item, Item::Evidence(e) if matches!(sim.evidence[&e].content, Observation::PersonSeen { who, .. } if who == corwin)))
    };
    let listener = sim.agents.values().find(|a| a.kind == AgentKind::Resident && a.active() && !sim.holds(a.id, Item::Claim(claim)) && a.id != corwin && !knows_better(a.id)).unwrap().id;
    let tellers: Vec<AgentId> = sim.agents.values().filter(|a| a.kind == AgentKind::Resident && a.id != listener).map(|a| a.id).take(10).collect();
    for t in &tellers {
        sim.expose(listener, Item::Claim(claim), Channel::Conversation, Some(*t), None);
        sim.apply(Input::Tick { positions: vec![] });
    }
    let b = &sim.beliefs[&listener][&Prop::Caused { who: tamsin, event: fire }];
    let from_root: Vec<_> = b.contributions.iter().filter(|c| c.family == Family::Claim(claim)).collect();
    assert_eq!(from_root.len(), 1, "one root, one contribution: {:?}", b.contributions);
    assert!(from_root[0].exposures.len() >= 10, "every retelling is kept on record");
    let penalties = sim.rels.log.iter().filter(|e| e.key.subject == listener && e.key.target == Target::Agent(tamsin) && e.key.effect == Effect::Suspects && !e.undo).count();
    assert!(penalties <= 1, "at most one suspicion penalty, not ten ({penalties})");
    // Repetition is pressure, not evidence.
    assert!(b.pressure > 0.5, "pressure {}", b.pressure);
}

#[test]
fn contrary_evidence_revises_beliefs_and_keeps_the_history() {
    let mut sim = village_sim(Case::FalseAccusation);
    run_until(&mut sim, SimTime::at(2, 13, 5));
    let claim = sim.privileged_truth().false_claim.unwrap();
    let (tamsin, corwin, ilsa) = (id(&sim, TAMSIN), id(&sim, CORWIN), id(&sim, ILSA));
    let fire = sim.fire.event.unwrap();
    let caused = Prop::Caused { who: tamsin, event: fire };
    // Someone who heard the accusation and leans toward believing it.
    let believer = sim
        .agents
        .values()
        .filter(|a| a.kind == AgentKind::Resident && a.id != corwin)
        .map(|a| a.id)
        .filter(|a| sim.holds(*a, Item::Claim(claim)))
        .max_by(|a, b| sim.confidence(*a, &caused).unwrap_or(0.0).total_cmp(&sim.confidence(*b, &caused).unwrap_or(0.0)))
        .expect("someone heard it");
    let before = sim.confidence(believer, &caused).unwrap();
    assert!(before > 0.35, "the accusation moved them: {before}");
    let before_rev = sim.beliefs[&believer][&caused].revision.unwrap();
    let exposures_before = sim.held[&believer].len();
    // Two coworkers' own observations: Corwin was at the workshop when it
    // started (independent roots).
    let ivo = id(&sim, IVO);
    let mut alibis = 0;
    for w in [ilsa, ivo] {
        let alibi = sim.held[&w].iter().find_map(|h| match h.item {
            Item::Evidence(e) if matches!(sim.evidence[&e].content, Observation::PersonSeen { who, at_scene: false, .. } if who == corwin) => Some(e),
            _ => None,
        });
        if let Some(alibi) = alibi {
            let told = sim.testimony_for(w, alibi);
            sim.expose(believer, Item::Claim(told), Channel::Conversation, Some(w), None);
            sim.apply(Input::Tick { positions: vec![] });
            alibis += 1;
        }
    }
    assert_eq!(alibis, 2, "both coworkers saw Corwin at the workshop");
    let lie = sim.confidence(believer, &Prop::TestimonyFalse { claim }).unwrap();
    let after = sim.confidence(believer, &caused).unwrap();
    assert!(lie > 0.6, "the story doesn't fit: {lie}");
    assert!(after < before - 0.15, "suspicion falls: {before} -> {after}");
    let b = &sim.beliefs[&believer][&caused];
    assert!(b.discounted.contains(&Family::Claim(claim)), "the discredited account is marked, not deleted");
    assert_eq!(sim.held[&believer].len(), exposures_before + 2, "no exposure deleted");
    // The revision chain leads back through the earlier state.
    let mut r = b.revision;
    let mut chain = Vec::new();
    while let Some(x) = r {
        let rev = sim.revisions.iter().find(|v| v.id == x).unwrap();
        chain.push(rev.clone());
        r = rev.previous;
    }
    assert!(chain.iter().any(|v| v.id == before_rev), "the earlier revision is still there");
    // Trust in the liar fell for this person, once.
    let lies = sim.rels.log.iter().filter(|e| e.key.subject == believer && e.key.target == Target::Agent(corwin) && e.key.effect == Effect::LieExposed && !e.undo).count();
    assert_eq!(lies, 1);
}

#[test]
fn independent_witnesses_add_up_where_retellings_do_not() {
    let mut sim = village_sim(Case::Arson);
    run_until(&mut sim, SimTime::at(2, 12, 1));
    let fire = sim.fire.event.unwrap();
    let oswin = id(&sim, OSWIN);
    let caused = Prop::Caused { who: oswin, event: fire };
    let roots: Vec<EvidenceId> = sim.evidence.values().filter(|e| matches!(e.content, Observation::PersonSeen { who, at_scene: true, .. } | Observation::ActSeen { who, .. } if who == oswin)).map(|e| e.id).collect();
    assert!(!roots.is_empty());
    let listener = id(&sim, EDRIC);
    let mut owners = Vec::new();
    let mut confidences = vec![sim.confidence(listener, &caused).unwrap_or(0.0)];
    for e in &roots {
        if let Visibility::Witness(w) = sim.evidence[e].visibility
            && !owners.contains(&w)
            && w != listener
        {
            owners.push(w);
            let c = sim.testimony_for(w, *e);
            sim.expose(listener, Item::Claim(c), Channel::Conversation, Some(w), None);
            sim.apply(Input::Tick { positions: vec![] });
            confidences.push(sim.confidence(listener, &caused).unwrap_or(0.0));
        }
        if owners.len() == 2 {
            break;
        }
    }
    let b = &sim.beliefs[&listener][&caused];
    let families: BTreeSet<Family> = b.contributions.iter().map(|c| c.family).collect();
    assert!(families.len() >= owners.len(), "each witness is their own root");
    assert!(confidences.windows(2).all(|w| w[1] >= w[0]), "{confidences:?}");
    assert!(confidences.last().unwrap() > confidences.first().unwrap());
}

#[test]
fn private_stances_reach_others_only_as_public_positions_they_heard() {
    let mut sim = village_sim(Case::FalseAccusation);
    run_until(&mut sim, SimTime::at(2, 16, 0));
    let ids: Vec<AgentId> = sim.agents.values().filter(|a| a.active() && a.kind != AgentKind::Player).map(|a| a.id).collect();
    for b in ids {
        let Ok(c) = context::build(&sim, &reflect_job(&sim, b), &ContextBudget::default()) else { continue };
        let v: serde_json::Value = serde_json::from_str(&c.user).unwrap();
        let own: usize = sim.beliefs.get(&b).map_or(0, |x| x.len());
        assert!(v["beliefs"].as_array().unwrap().len() <= own, "only their own beliefs");
        for p in v["people"].as_array().unwrap() {
            assert!(p.get("confidence").is_none(), "no one else's private confidence");
            let handle = p["id"].as_str().unwrap();
            let Some(Ref::Agent(who)) = c.allowed.iter().find(|(h, _)| h == handle).map(|(_, r)| *r) else { panic!("person handle") };
            let heard = sim.publics.iter().filter(|q| q.speaker == who && q.heard_by.contains(&b)).count();
            let shown = p["said_in_your_hearing"].as_array().unwrap().len();
            assert!(shown <= heard, "{shown} positions shown, {heard} heard");
        }
    }
    assert!(sim.publics.iter().all(|q| !q.heard_by.is_empty() || matches!(q.audience, Audience::Council(_))));
}

#[test]
fn hidden_truth_never_changes_an_uninformed_persons_context() {
    // The same world until 12:40 on day 2; the truths differ (both
    // accidents, but one hides a coming false accusation).
    let mut a = village_sim(Case::Accident);
    let mut b = village_sim(Case::FalseAccusation);
    run_until(&mut a, SimTime::at(2, 12, 40));
    run_until(&mut b, SimTime::at(2, 12, 40));
    assert_ne!(a.privileged_truth(), b.privileged_truth());
    for x in a.agents.keys() {
        assert_eq!(context_of(&a, *x), context_of(&b, *x), "context of {} differs", a.name(*x));
    }
    // Randomized changes to the hidden fields themselves (cause, intent,
    // labels, the privileged event record) change no context either.
    let mut s = Stream::new(99, "hidden");
    for _ in 0..5 {
        let mut v: serde_json::Value = serde_json::to_value(&a).unwrap();
        let cause = a.roster[s.below(28)].0;
        v["truth"]["cause"] = serde_json::json!(cause);
        v["truth"]["deliberate"] = serde_json::json!(s.chance(0.5));
        v["truth"]["note"] = serde_json::json!(format!("hidden {}", s.next_u64()));
        v["truth"]["fixture"] = serde_json::json!(format!("fixture-{}", s.next_u64()));
        for e in v["journal"].as_array_mut().unwrap() {
            if !e["privileged"].is_null() {
                e["privileged"]["cause"] = serde_json::json!(cause);
                e["privileged"]["fixture"] = serde_json::json!("secret");
            }
        }
        let c: Sim = serde_json::from_value(v).unwrap();
        assert_ne!(c.privileged_truth(), a.privileged_truth());
        for x in a.agents.keys() {
            assert_eq!(context_of(&a, *x), context_of(&c, *x));
        }
    }
    // And no context ever names a fixture or the truth's note.
    run_until(&mut b, SimTime::at(3, 12, 0));
    for x in b.agents.keys() {
        let ctx = context_of(&b, *x).to_lowercase();
        for leak in ["fixture", "false-accusation", "privileged", "knowingly", "handling accident"] {
            assert!(!ctx.contains(leak), "{leak} leaked into {}'s context", b.name(*x));
        }
    }
}

#[test]
fn the_inspector_explains_a_belief_through_its_evidence() {
    let mut sim = village_sim(Case::FalseAccusation);
    run_until(&mut sim, SimTime::at(2, 16, 0));
    let hilde = id(&sim, HILDE);
    let view = facet::settlement::inspect::agent_view(&sim, hilde, 20);
    for needle in ["KNOWS", "BELIEVES", "history:", "via x", "RELATIONSHIPS", "Doing:", "chosen by utility"] {
        assert!(view.contains(needle), "agent view lacks {needle}:\n{view}");
    }
    let town = facet::settlement::inspect::group_view(&sim, sim.town.unwrap());
    for needle in ["Official policy", "unaware", "By household", "Trade:", "Granary:"] {
        assert!(town.contains(needle), "town view lacks {needle}:\n{town}");
    }
    let truth = facet::settlement::inspect::truth_view(&sim);
    assert!(truth.contains("PRIVILEGED") && truth.contains("false-accusation"));
}
