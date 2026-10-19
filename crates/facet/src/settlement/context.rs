//! The one context builder. Mock and live providers both receive exactly
//! what this returns; nothing else about the world reaches them.
//!
//! It reads only what the person holds: their exposures (and the evidence
//! and claims those delivered), their beliefs and why, their own
//! relationships, public positions they actually heard, the town's public
//! rule, their own commitments, offers and conversations. It never reads the
//! journal, hidden truth, other people's private beliefs, or anything
//! they haven't been exposed to. Records are named by per-context handles
//! (`I3`, `P2`, `B1`), never by global IDs.
//!
//! The serialized request is budgeted by section (instructions 500, state
//! 300, conversation 400, evidence 500, people and policy 300; 2000 in all,
//! framing included). Optional history is trimmed first; if the critical
//! part (the task, constraints and permitted actions) can't fit, the job is
//! declined rather than silently dropping a constraint.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::economy::*;
use super::events::*;
use super::groups::*;
use super::ids::*;
use super::knowledge::*;
use super::relationships::Target;
use super::sim::Sim;
use super::world::*;

/// Section allocations and the token estimate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContextBudget {
    pub total: u32,
    pub instructions: u32,
    pub state: u32,
    pub conversation: u32,
    pub evidence: u32,
    pub people: u32,
    /// The conservative estimate: at most this many bytes per token...
    pub bytes_per_token: f32,
    /// ...plus this much for message framing and the schema wrapper.
    pub framing: u32,
}

impl Default for ContextBudget {
    fn default() -> Self {
        Self { total: 2000, instructions: 500, state: 300, conversation: 400, evidence: 500, people: 300, bytes_per_token: 3.0, framing: 40 }
    }
}

impl ContextBudget {
    pub fn tokens(&self, bytes: usize) -> u32 {
        (bytes as f32 / self.bytes_per_token).ceil() as u32
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuiltContext {
    /// Instructions and the response contract.
    pub system: String,
    /// The person's context, as JSON.
    pub user: String,
    pub allowed: Vec<(String, Ref)>,
    pub versions: Vec<(String, u64)>,
    /// Conservative input tokens for the complete request.
    pub estimate: u32,
    /// Estimated tokens per section.
    pub sections: Vec<(String, u32)>,
    /// Optional items left out to fit.
    pub dropped: u32,
    pub hash: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Decline {
    /// The person is dead, gone or away.
    Unavailable,
    /// The job no longer applies (ballot closed, offer gone).
    Stale(String),
    /// The critical part alone exceeds the input ceiling.
    TooLarge { needed: u32, ceiling: u32 },
}

pub const INSTRUCTIONS: &str = "You voice one person in a small settlement simulation. CONTEXT is everything this person knows: speak and decide only from it. Never invent events, people, places or evidence; if they don't know something, they say so. Their beliefs come with confidence and the items for and against; they may stay unsure.\nReply with ONE JSON object and nothing else:\n{\"speech\": string or null (at most two sentences, in character, plain words),\n \"action\": null, or one object copied from CONTEXT.actions with its fields filled from the options listed there,\n \"cites\": [handles of the items your words rely on],\n \"memory\": [at most 2 of {\"kind\": \"summary\" or \"interpretation\", \"text\": string, \"cites\": [handles]}]}\nIn a conversation, always answer in speech. In CONTEXT.actions, \"a|b|c\" means put exactly one of a, b or c; \"1-6\" means one whole number from 1 to 6; \"true|false\" means the JSON value true or false. Use only handles that appear in CONTEXT, and only in \"action\", \"cites\" and memory \"cites\": in speech and memory text, call people by name. Keep the whole reply under 120 words.";

pub const REFLECTION_NOTE: &str = "\nThis is a quiet moment of reflection: \"action\" must be null and \"speech\" null; write memory only.";

/// Words for a disposition (the person's own temperament).
fn temperament(d: &Disposition) -> String {
    let mut w = Vec::new();
    w.push(if d.skepticism > 0.65 { "wants to see for themselves" } else if d.skepticism < 0.35 { "takes people at their word" } else { "weighs what they hear" });
    w.push(if d.authority > 0.65 { "defers to the council" } else if d.authority < 0.35 { "thinks for themselves" } else { "respects the council" });
    w.push(if d.outsiders > 0.4 { "wary of outsiders" } else if d.outsiders < -0.3 { "welcoming to strangers" } else { "even-handed with strangers" });
    w.push(if d.candor > 0.75 { "frank" } else if d.candor < 0.4 { "guarded, keeps things to themselves" } else { "careful with words" });
    w.join(", ")
}

fn words(level: f32) -> &'static str {
    match level {
        l if l < 0.2 => "low",
        l if l < 0.5 => "some",
        l if l < 0.8 => "high",
        _ => "very high",
    }
}

struct Handles {
    next: BTreeMap<char, u32>,
    by_ref: Vec<(String, Ref)>,
}

impl Handles {
    fn get(&mut self, r: Ref) -> String {
        if let Some((h, _)) = self.by_ref.iter().find(|(_, x)| *x == r) {
            return h.clone();
        }
        let p = match r {
            Ref::Item(_) => 'I',
            Ref::Agent(_) => 'P',
            Ref::Offer(_) => 'O',
            Ref::Ballot(_) => 'B',
            Ref::Commitment(_) => 'C',
            Ref::Location(_) => 'L',
        };
        let n = self.next.entry(p).or_insert(0);
        *n += 1;
        let h = format!("{p}{n}");
        self.by_ref.push((h.clone(), r));
        h
    }
}

/// What the person is asked to do, and the permitted actions.
fn task(sim: &Sim, job: &JobRequest, h: &mut Handles, versions: &mut Vec<(String, u64)>) -> Result<(String, Vec<Value>, Vec<String>), Decline> {
    let me = job.actor;
    let mut constraints = Vec::new();
    let mut actions = Vec::new();
    let purse = sim.purse(me);
    let stock = |g: Good| sim.ledger.balance(purse, g);
    versions.push((format!("alive:{me}"), sim.version(&format!("alive:{me}"))));
    let text = match job.topic {
        JobTopic::Conversation { with } => {
            let other = sim.agents.get(&with).filter(|a| a.active()).ok_or(Decline::Stale("partner gone".into()))?;
            let p = h.get(Ref::Agent(with));
            let (a, b) = if me < with { (me, with) } else { (with, me) };
            let key = format!("conv:{a}:{b}");
            versions.push((key.clone(), sim.version(&key)));
            versions.push((format!("alive:{with}"), sim.version(&format!("alive:{with}"))));
            constraints.push(format!("You hold {} grain, {} firewood and {} coins.", stock(Good::Grain), stock(Good::Firewood), stock(Good::Coins)));
            let items: Vec<String> = sim.shareable(me).into_iter().take(6).map(|(_, i)| h.get(Ref::Item(i))).collect();
            if !items.is_empty() {
                actions.push(json!({"kind": "ShareClaim", "item": items.join("|"), "to": p}));
            }
            actions.push(json!({"kind": "OfferTrade", "to": p, "give": "grain|firewood|coins", "give_qty": "1-6", "get": "grain|firewood|coins", "get_qty": "1-6"}));
            // (Asked of the player, it would only be a question: the model
            // asks in its own words instead.)
            if Some(with) != sim.player {
                actions.push(json!({"kind": "AskTestimony", "of": p}));
            }
            actions.push(json!({"kind": "None"}));
            let _ = other;
            format!("Reply to {} ({p}), who is talking with you.", sim.called(me, with))
        }
        JobTopic::Vote { ballot } => {
            let b = sim.ballots.get(&ballot).filter(|b| b.status == BallotStatus::Open).ok_or(Decline::Stale("ballot closed".into()))?;
            if b.votes.contains_key(&me) {
                return Err(Decline::Stale("already voted".into()));
            }
            let bh = h.get(Ref::Ballot(ballot));
            versions.push((format!("ballot:{ballot}"), sim.version(&format!("ballot:{ballot}"))));
            let what = match b.proposal {
                Proposal::Enact(k) => format!("enact the rule that {}", k.name()),
                Proposal::Repeal(_) => "repeal the escort rule and return to normal visitor access".to_string(),
            };
            constraints.push(format!("Ballot {bh} is open until {}; two yes votes carry it. You have not voted yet.", b.closes.label()));
            constraints.push(format!("Votes so far: {} yes, {} no.", b.votes.values().filter(|v| **v).count(), b.votes.values().filter(|v| !**v).count()));
            actions.push(json!({"kind": "Vote", "ballot": bh, "yes": "true|false"}));
            format!("You sit on the council. Decide your vote on {bh}: {what}.")
        }
        JobTopic::Policy => {
            let council = sim.council.ok_or(Decline::Stale("no council".into()))?;
            if !sim.official(me, council) {
                return Err(Decline::Stale("not a councillor".into()));
            }
            versions.push(("policy".into(), sim.version("policy")));
            let rule = sim.escort_in_force();
            actions.push(json!({"kind": "ProposePolicy", "proposal": if rule.is_some() { "repeal-escort" } else { "enact-escort" }}));
            actions.push(json!({"kind": "None"}));
            "You sit on the council, which meets now. Decide whether to put a proposal to a vote.".to_string()
        }
        JobTopic::Trade { offer } => {
            let o = sim.offers.get(&offer).filter(|o| matches!(o.status, OfferStatus::Open | OfferStatus::Delayed) && o.to == me).ok_or(Decline::Stale("offer gone".into()))?;
            let oh = h.get(Ref::Offer(offer));
            let from = h.get(Ref::Agent(o.from));
            versions.push((format!("stock:{purse:?}"), sim.version(&format!("stock:{purse:?}"))));
            constraints.push(format!("You hold {} grain, {} firewood and {} coins.", stock(Good::Grain), stock(Good::Firewood), stock(Good::Coins)));
            constraints.push(format!("Offer {oh} from {from}: they give {} {}, they want {} {}.", o.give.1, o.give.0.name(), o.get.1, o.get.0.name()));
            actions.push(json!({"kind": "AcceptTrade", "offer": oh}));
            actions.push(json!({"kind": "RefuseTrade", "offer": oh}));
            format!("Answer the trade offer {oh}.")
        }
        JobTopic::Reflect { .. } => "Take stock of what you know about the granary fire and the people involved.".to_string(),
    };
    // Promises bearing on what one can do.
    for c in sim.commitments.values().filter(|c| c.status == CommitmentStatus::Open && (c.promiser == me || c.promisee == me)) {
        let ch = h.get(Ref::Commitment(c.id));
        let other = if c.promiser == me { c.promisee } else { c.promiser };
        let ph = h.get(Ref::Agent(other));
        constraints.push(if c.promiser == me {
            format!("You promised {} {} to {} ({ph}) by {} ({ch}); {} delivered.", c.qty, c.good.name(), sim.called(me, other), c.deadline.label(), c.delivered)
        } else {
            format!("{} ({ph}) promised you {} {} by {} ({ch}); {} delivered.", sim.called(me, other), c.qty, c.good.name(), c.deadline.label(), c.delivered)
        });
    }
    Ok((text, actions, constraints))
}

/// Rank held items for a topic: who's involved, topic, importance, recency.
fn ranked(sim: &Sim, me: AgentId, involved: &BTreeSet<AgentId>) -> Vec<(f32, Item)> {
    let mut out = Vec::new();
    for h in sim.held.get(&me).into_iter().flatten() {
        let content = match h.item {
            Item::Evidence(e) => sim.evidence[&e].content,
            Item::Claim(c) => sim.claims[&c].content,
        };
        let people = content.people();
        let direct = if people.iter().any(|p| involved.contains(p)) { 1.0 } else { 0.0 };
        let importance = h.base.iter().map(|b| b.1.abs()).fold(0.0, f32::max) / 4.0;
        let age = sim.now.since(sim.exposures[&h.exposure].at) as f32 / HOUR as f32;
        out.push((direct + 0.5 + importance + 1.0 / (1.0 + age / 6.0), h.item));
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    out
}

/// Build the context for a job, or decline it.
pub fn build(sim: &Sim, job: &JobRequest, budget: &ContextBudget) -> Result<BuiltContext, Decline> {
    let me = job.actor;
    let agent = sim.agents.get(&me).filter(|a| a.active()).ok_or(Decline::Unavailable)?;
    let mut h = Handles { next: BTreeMap::new(), by_ref: Vec::new() };
    let mut versions = Vec::new();
    let mut dropped = 0;
    let (task_text, actions, constraints) = task(sim, job, &mut h, &mut versions)?;
    let system = if job.kind == JobKind::Reflection { format!("{INSTRUCTIONS}{REFLECTION_NOTE}") } else { INSTRUCTIONS.to_string() };
    let house = agent.household.and_then(|g| sim.groups.get(&g)).map(|g| g.name.clone());
    let n = sim.needs_now(agent);
    let state = json!({
        "you": {"name": agent.name, "role": if agent.kind == AgentKind::Visitor { "visiting trader".to_string() } else { agent.role_label() }, "household": house, "temperament": temperament(&agent.disposition)},
        "now": {"time": sim.now.label(), "place": sim.graph.name(agent.node), "doing": agent.intent.activity.name(), "hunger": words(n.hunger), "tiredness": words(n.fatigue)},
    });
    // Critical: the task, constraints and actions must all fit.
    let critical = json!({"task": task_text, "constraints": constraints, "actions": actions});
    let critical_bytes = critical.to_string().len() + state.to_string().len();
    let instructions_tokens = budget.tokens(system.len());
    let critical_tokens = budget.tokens(critical_bytes);
    let ceiling = budget.total.saturating_sub(budget.framing);
    if instructions_tokens + critical_tokens > ceiling {
        return Err(Decline::TooLarge { needed: instructions_tokens + critical_tokens + budget.framing, ceiling: budget.total });
    }

    // Conversation (latest turns that fit).
    let mut conversation: Vec<Value> = Vec::new();
    if let JobTopic::Conversation { with } = job.topic
        && let Some(c) = sim.conversation(me, with)
    {
        let mut used = 0;
        for t in c.turns.iter().rev() {
            let who = if t.speaker == me { "you".to_string() } else { format!("{} ({})", sim.called(me, t.speaker), h.get(Ref::Agent(t.speaker))) };
            let v = json!({"who": who, "said": t.text});
            let cost = budget.tokens(v.to_string().len() + 1);
            if used + cost > budget.conversation {
                dropped += 1;
                continue;
            }
            used += cost;
            conversation.push(v);
        }
        conversation.reverse();
    }

    // Evidence and beliefs.
    let mut involved: BTreeSet<AgentId> = BTreeSet::new();
    if let JobTopic::Conversation { with } = job.topic {
        involved.insert(with);
    }
    let fire_related = |p: &Prop| matches!(p.topic(), Topic::Fire | Topic::Outsiders);
    let mut beliefs_v: Vec<(f32, Value)> = Vec::new();
    let mut must: Vec<Item> = Vec::new();
    if let Some(bs) = sim.beliefs.get(&me) {
        for (p, b) in bs.iter().filter(|(p, b)| fire_related(p) && (b.confidence >= 0.2 || matches!(p, Prop::FireOccurred { .. } | Prop::Deliberate { .. })) && !matches!(p, Prop::Present { .. })) {
            let to_items = |positive: bool| -> Vec<Item> {
                let mut items: Vec<Item> = Vec::new();
                for c in b.contributions.iter().filter(|c| (c.value > 0.0) == positive) {
                    for x in &c.exposures {
                        if let Some(e) = sim.exposures.get(x)
                            && !items.contains(&e.item)
                        {
                            items.push(e.item);
                        }
                    }
                }
                items
            };
            let (pro, con) = (to_items(true), to_items(false));
            // A disputed belief keeps its best evidence on both sides.
            if !pro.is_empty() && !con.is_empty() {
                must.push(pro[0]);
                must.push(con[0]);
            }
            if let Some(s) = p.subject() {
                involved.insert(s);
            }
            let weight = (b.confidence - 0.5).abs() + if pro.is_empty() || con.is_empty() { 0.0 } else { 0.5 };
            beliefs_v.push((weight, json!({"about": sim.prop_text(me, p), "confidence": (b.confidence * 100.0).round() / 100.0, "for": pro.iter().take(3).map(|i| h.get(Ref::Item(*i))).collect::<Vec<_>>(), "against": con.iter().take(3).map(|i| h.get(Ref::Item(*i))).collect::<Vec<_>>()})));
        }
    }
    beliefs_v.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut knowledge: Vec<Value> = Vec::new();
    let mut used = 0;
    let item_v = |item: Item, h: &mut Handles| -> Value {
        let x = sim.held[&me].iter().find(|x| x.item == item).map(|x| &sim.exposures[&x.exposure]);
        let source = match x.and_then(|x| x.speaker) {
            Some(s) => format!("told by {} ({})", sim.called(me, s), h.get(Ref::Agent(s))),
            None => "your own eyes".to_string(),
        };
        json!({"id": h.get(Ref::Item(item)), "what": sim.item_text(me, item), "source": source, "when": x.map_or(String::new(), |x| x.at.label())})
    };
    let mut included: BTreeSet<Item> = BTreeSet::new();
    let order: Vec<Item> = must.iter().copied().chain(ranked(sim, me, &involved).into_iter().map(|(_, i)| i)).collect();
    for item in order {
        if included.contains(&item) {
            continue;
        }
        let v = item_v(item, &mut h);
        let cost = budget.tokens(v.to_string().len() + 1);
        if used + cost > budget.evidence * 3 / 5 {
            dropped += 1;
            continue;
        }
        used += cost;
        included.insert(item);
        knowledge.push(v);
    }
    // Remembered episodes: by who was involved, topic, place, importance
    // and recency (reflections included, with what they rest on).
    let mut memories: Vec<Value> = Vec::new();
    if let Some(eps) = sim.episodes.get(&me) {
        let here = agent.node;
        let mut scored: Vec<(f32, &Episode)> = eps
            .iter()
            .map(|e| {
                let who = if e.people.iter().any(|p| involved.contains(p)) { 1.0 } else { 0.0 };
                let topic = if e.topic == Topic::Fire { 0.5 } else { 0.0 };
                let place = if e.place == here { 0.2 } else { 0.0 };
                let age = sim.now.since(e.to) as f32 / HOUR as f32;
                (who + topic + place + e.importance + 1.0 / (1.0 + age / 12.0), e)
            })
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.id.cmp(&b.1.id)));
        for (_, e) in scored.into_iter().take(4) {
            let v = json!({"when": e.from.label(), "where": sim.graph.name(e.place), "memory": e.summary});
            let cost = budget.tokens(v.to_string().len() + 1);
            if used + cost > budget.evidence * 4 / 5 {
                dropped += 1;
                continue;
            }
            used += cost;
            memories.push(v);
        }
    }
    let mut beliefs: Vec<Value> = Vec::new();
    for (_, v) in beliefs_v {
        let cost = budget.tokens(v.to_string().len() + 1);
        if used + cost > budget.evidence {
            dropped += 1;
            continue;
        }
        used += cost;
        beliefs.push(v);
    }

    // People: their own view of those involved, and what they heard said.
    let mut people: Vec<Value> = Vec::new();
    let mut used = 0;
    let mut mentioned: Vec<AgentId> = h.by_ref.iter().filter_map(|(_, r)| if let Ref::Agent(a) = r { Some(*a) } else { None }).collect();
    mentioned.extend(involved.iter().copied().filter(|a| *a != me));
    mentioned.dedup();
    for who in mentioned.iter().copied().filter(|a| *a != me) {
        let r = sim.edge(me, who);
        let heard: Vec<String> = sim.publics.iter().filter(|q| q.speaker == who && q.heard_by.contains(&me)).rev().take(2).map(|q| format!("{} {}", if q.support > 0 { "says" } else { "denies" }, sim.prop_text(me, &q.prop))).collect();
        let v = json!({"id": h.get(Ref::Agent(who)), "name": sim.called(me, who), "trust_their_word": words(r.honesty), "fondness": (r.affection * 100.0).round() / 100.0, "fear": words(r.fear), "said_in_your_hearing": heard});
        let cost = budget.tokens(v.to_string().len() + 1);
        if used + cost > budget.people * 4 / 5 {
            dropped += 1;
            continue;
        }
        used += cost;
        people.push(v);
    }
    // The public rule (and only public council business).
    let policy = match sim.escort_in_force() {
        Some(p) => format!("Council rule since {}: {}.", p.enacted.label(), p.kind.name()),
        None => "Council rule: normal visitor access.".to_string(),
    };
    let _ = Target::Agent(me);

    let user = json!({
        "task": task_text,
        "you": state["you"],
        "now": state["now"],
        "constraints": constraints,
        "conversation": conversation,
        "knowledge": knowledge,
        "memories": memories,
        "beliefs": beliefs,
        "people": people,
        "policy": policy,
        "actions": actions,
    })
    .to_string();
    let sections = vec![
        ("instructions".to_string(), instructions_tokens),
        ("state+task".to_string(), critical_tokens),
        ("conversation".to_string(), budget.tokens(serde_json::to_string(&conversation).unwrap().len())),
        ("evidence+memories+beliefs".to_string(), budget.tokens(serde_json::to_string(&knowledge).unwrap().len() + serde_json::to_string(&memories).unwrap().len() + serde_json::to_string(&beliefs).unwrap().len())),
        ("people+policy".to_string(), budget.tokens(serde_json::to_string(&people).unwrap().len() + policy.len())),
    ];
    let estimate = budget.tokens(system.len() + user.len()) + budget.framing;
    if estimate > budget.total {
        return Err(Decline::TooLarge { needed: estimate, ceiling: budget.total });
    }
    let hash = fnv64(format!("{system}\n{user}").as_bytes());
    Ok(BuiltContext { system, user, allowed: h.by_ref, versions, estimate, sections, dropped, hash })
}
