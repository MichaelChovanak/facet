//! Developer inspector projections: plain text built from social state.
//!
//! The agent view answers what a person knows, where they learned it, what
//! they believe, why each belief changed, and how it bears on what they do
//! next. The group view shows reach, distributions (unaware separately),
//! public versus private, official policy, households and trade. The truth
//! view is separate and labeled privileged; nothing here feeds a context.

use std::fmt::Write;

use super::economy::*;
use super::groups::*;
use super::ids::*;
use super::knowledge::*;
use super::relationships::Target;
use super::sim::Sim;
use super::world::*;

fn short(sim: &Sim, a: AgentId) -> String {
    sim.name(a).split(' ').next().unwrap_or("?").to_string()
}

/// Developer text for a proposition (true names).
pub fn prop_label(sim: &Sim, p: &Prop) -> String {
    match *p {
        Prop::FireOccurred { .. } => "the granary burned".into(),
        Prop::Present { who, .. } => format!("{} was at the fire", short(sim, who)),
        Prop::Caused { who, .. } => format!("{} started the fire", short(sim, who)),
        Prop::Deliberate { .. } => "the fire was set on purpose".into(),
        Prop::BelongsTo { who, group } => format!("{} belongs to {}", short(sim, who), sim.groups.get(&group).map_or("?", |g| g.name.as_str())),
        Prop::TestimonyFalse { claim } => format!("{}'s claim {claim} was false", short(sim, sim.claims[&claim].issuer)),
        Prop::GroupDangerous { group } => format!("{} folk are dangerous", sim.groups.get(&group).map_or("?", |g| g.name.as_str())),
        Prop::EscortInForce => "the escort rule is in force".into(),
    }
}

/// Is a belief worth showing (not just a faint alibi about a bystander)?
fn notable(p: &Prop, conf: f32) -> bool {
    !matches!(p, Prop::Present { .. } | Prop::Caused { .. }) || conf >= 0.15
}

pub fn agent_view(sim: &Sim, a: AgentId, max_items: usize) -> String {
    let Some(agent) = sim.agents.get(&a) else { return "nobody".into() };
    let mut s = String::new();
    let house = agent.household.and_then(|h| sim.groups.get(&h)).map_or("-".to_string(), |g| g.name.clone());
    let _ = writeln!(s, "{} [{}] — {} — {} — {:?}", agent.name, a, if agent.roles.is_empty() { "-".into() } else { agent.role_label() }, house, agent.life);
    let i = &agent.intent;
    let _ = writeln!(s, "Doing: {} at {} ({} → {}){}", i.activity.name(), sim.graph.name(i.place), i.since.label(), i.until.label(), if agent.away { " [away]" } else { "" });
    if !i.scores.is_empty() {
        let top: Vec<String> = i.scores.iter().map(|(k, v)| format!("{} {:.2}", k.name(), v)).collect();
        let _ = writeln!(s, "  chosen by utility: {} — {}", top.join(", "), i.note);
    }
    let n = sim.needs_now(agent);
    let _ = writeln!(s, "Needs: hunger {:.2} fatigue {:.2} social {:.2}", n.hunger, n.fatigue, n.social);
    let groups: Vec<String> = sim.groups_of(a).iter().map(|g| sim.groups[g].name.clone()).collect();
    let _ = writeln!(s, "Groups: {}", groups.join(", "));
    // Next-action influences.
    let traders: Vec<String> = sim.agents.values().filter(|t| t.kind == AgentKind::Visitor && t.active() && t.id != a).map(|t| format!("{} {:.2}", short(sim, t.id), sim.willingness(a, t.id))).collect();
    if agent.kind == AgentKind::Resident && !traders.is_empty() {
        let _ = writeln!(s, "Willing to trade with: {}", traders.join(", "));
    }
    if agent.has(Role::Councillor) {
        let _ = writeln!(s, "Council concern (wants the escort rule): {:.2}", sim.concern(a));
    }
    let jobs: Vec<String> = sim.jobs.values().filter(|j| j.actor == a).map(|j| format!("{} {} {:?}", j.id, j.kind.name(), j.topic)).collect();
    if !jobs.is_empty() {
        let _ = writeln!(s, "Reasoning requested: {}", jobs.join("; "));
    }

    let held = sim.held.get(&a).cloned().unwrap_or_default();
    let _ = writeln!(s, "\nKNOWS ({} items; newest first):", held.len());
    for h in held.iter().rev().take(max_items) {
        let x = &sim.exposures[&h.exposure];
        let from = match (x.speaker, x.institution) {
            (Some(sp), Some(g)) => format!(" from {} for {}", short(sim, sp), sim.groups[&g].name),
            (Some(sp), None) => format!(" from {}", short(sim, sp)),
            _ => String::new(),
        };
        let _ = writeln!(s, "  [{} {:?}{} {}] {} (root {:?})", x.id, x.channel, from, x.at.label(), sim.item_text(a, h.item), h.family);
    }

    let _ = writeln!(s, "\nBELIEVES (private):");
    if let Some(bs) = sim.beliefs.get(&a) {
        for (p, b) in bs.iter().filter(|(p, b)| notable(p, b.confidence)) {
            let _ = writeln!(s, "  {}: {:.2} (prior {:.1}, pressure {:.2})", prop_label(sim, p), b.confidence, b.prior, b.pressure);
            for c in &b.contributions {
                let xs: Vec<String> = c.exposures.iter().map(|x| x.to_string()).collect();
                let _ = writeln!(s, "     {:+.2} {:?} \"{}\" via {}", c.value, c.family, c.rule, xs.join(","));
            }
            for f in &b.discounted {
                let _ = writeln!(s, "     (discounted, believed false: {f:?})");
            }
            // The revision chain, latest last.
            let mut chain = Vec::new();
            let mut r = b.revision;
            while let Some(id) = r {
                let Some(rev) = sim.revisions.iter().rev().find(|x| x.id == id) else { break };
                chain.push(format!("{}:{}→{:.2} ({:?})", rev.id, rev.before.map_or("unaware".to_string(), |v| format!("{v:.2}")), rev.after, rev.reason));
                r = rev.previous;
                if chain.len() >= 4 {
                    chain.push("…".into());
                    break;
                }
            }
            chain.reverse();
            let _ = writeln!(s, "     history: {}", chain.join(" → "));
            let said: Vec<String> = sim.publics.iter().filter(|q| q.speaker == a && q.prop == *p).map(|q| format!("{}{:?}@{}", if q.support > 0 { "+" } else { "-" }, q.audience, q.at.label())).collect();
            if !said.is_empty() {
                let _ = writeln!(s, "     said publicly: {}", said.join(", "));
            }
        }
    }

    let _ = writeln!(s, "\nRELATIONSHIPS (directed, {}'s view):", short(sim, a));
    for r in sim.rels.edges.values().filter(|r| r.subject == a) {
        let Target::Agent(t) = r.target else { continue };
        if r.support.is_empty() && r.familiarity < 0.5 && r.affection.abs() < 0.3 {
            continue;
        }
        let effects: Vec<String> = r.support.iter().rev().take(4).map(|i| {
            let e = &sim.rels.log[*i];
            format!("{}{:?}", if e.undo { "undo " } else { "" }, e.key.effect)
        }).collect();
        let _ = writeln!(s, "  → {}: honesty {:.2} competence {:.2} affection {:+.2} fear {:.2} familiarity {:.2} {}", short(sim, t), r.honesty, r.competence, r.affection, r.fear, r.familiarity, if effects.is_empty() { String::new() } else { format!("[{}]", effects.join(", ")) });
    }

    let cs: Vec<&Commitment> = sim.commitments.values().filter(|c| c.promiser == a || c.promisee == a).collect();
    if !cs.is_empty() {
        let _ = writeln!(s, "\nCOMMITMENTS:");
        for c in cs {
            let _ = writeln!(s, "  {} {} → {}: {} {} by {} ({}/{} delivered) {:?}", c.id, short(sim, c.promiser), short(sim, c.promisee), c.qty, c.good.name(), c.deadline.label(), c.delivered, c.qty, c.status);
        }
    }
    s
}

pub fn group_view(sim: &Sim, g: GroupId) -> String {
    let Some(group) = sim.groups.get(&g) else { return "no group".into() };
    let mut s = String::new();
    let members: Vec<AgentId> = group.current(sim.now).collect();
    let _ = writeln!(s, "{} [{}] {:?} — {} current members", group.name, g, group.kind, members.len());
    let _ = writeln!(s, "Official policy: {}", match sim.escort_in_force() {
        Some(p) => format!("ESCORT RULE in force since {} (ballot {}): {}", p.enacted.label(), p.ballot, p.enforcement),
        None => "normal visitor access".into(),
    });
    for b in sim.ballots.values() {
        let votes: Vec<String> = b.votes.iter().map(|(a, v)| format!("{} {}", short(sim, *a), if *v { "yes" } else { "no" })).collect();
        let _ = writeln!(s, "  ballot {} {:?} by {} at {}: {:?} [{}]", b.id, b.proposal, short(sim, b.proposer), b.opened.label(), b.status, votes.join(", "));
    }
    if !group.feed.is_empty() {
        let _ = writeln!(s, "Feed:");
        for f in group.feed.iter().rev().take(5) {
            let text = match f.item {
                Item::Claim(c) => sim.claims[&c].words.clone().unwrap_or_else(|| prop_label(sim, &match sim.claims[&c].content { Observation::Asserts { prop, .. } => prop, _ => Prop::FireOccurred { event: f.event } })),
                Item::Evidence(e) => format!("evidence {e}"),
            };
            let _ = writeln!(s, "  {} {}: {}", f.at.label(), short(sim, f.issuer), text);
        }
    }
    // Distributions for the fire's main propositions.
    let mut props: Vec<Prop> = Vec::new();
    if let Some(fire) = sim.fire.event {
        props.push(Prop::FireOccurred { event: fire });
        props.push(Prop::Deliberate { event: fire });
        for t in sim.agents.values().filter(|a| a.kind == AgentKind::Visitor) {
            props.push(Prop::Caused { who: t.id, event: fire });
        }
        if let Some(c) = sim.truth_free_suspect() {
            props.push(Prop::Caused { who: c, event: fire });
        }
    }
    for ng in sim.groups.values().filter(|x| x.kind == GroupKind::NeighbourTown) {
        props.push(Prop::GroupDangerous { group: ng.id });
    }
    for c in sim.claims.values().filter(|c| c.witnessed.is_some() && c.cites.is_none()) {
        props.push(Prop::TestimonyFalse { claim: c.id });
    }
    props.dedup();
    let _ = writeln!(s, "Private confidence (aware members by band 0-.2/.2-.4/.4-.6/.6-.8/.8-1; unaware separately; public +/-):");
    for p in &props {
        let sum = sim.summaries.get(g, *p);
        let unaware = members.len() as i64 - sum.aware() as i64;
        let _ = writeln!(s, "  {:42} unaware {:2} | {:?} | public +{} -{}", prop_label(sim, p), unaware.max(0), sum.buckets, sum.public_support, sum.public_oppose);
    }
    // Households compared.
    if group.kind == GroupKind::Town {
        let _ = writeln!(s, "By household (mean private confidence among aware; aware/members):");
        for h in sim.groups.values().filter(|x| x.kind == GroupKind::Household) {
            let hm: Vec<AgentId> = h.current(sim.now).collect();
            let mut row = format!("  {:20}", h.name);
            for p in props.iter().take(4) {
                let cs: Vec<f32> = hm.iter().filter_map(|m| sim.confidence(*m, p)).collect();
                let mean = if cs.is_empty() { f32::NAN } else { cs.iter().sum::<f32>() / cs.len() as f32 };
                let _ = write!(row, " | {}: {:.2} ({}/{})", prop_label(sim, p).split(' ').take(3).collect::<Vec<_>>().join(" "), mean, cs.len(), hm.len());
            }
            let o = Owner::Group(h.id);
            let _ = write!(row, " | grain {} wood {} coins {}", sim.ledger.balance(o, Good::Grain), sim.ledger.balance(o, Good::Firewood), sim.ledger.balance(o, Good::Coins));
            let _ = writeln!(s, "{row}");
        }
        // Public conformity: said yes while privately doubting.
        let mut conform = 0;
        let mut dissent = 0;
        for q in &sim.publics {
            if let Prop::GroupDangerous { .. } = q.prop {
                let private = sim.confidence(q.speaker, &q.prop).unwrap_or(0.0);
                if q.support > 0 && private < 0.5 {
                    conform += 1;
                }
                if q.support < 0 {
                    dissent += 1;
                }
            }
        }
        let _ = writeln!(s, "Public assent while privately doubting (group danger): {conform}; open dissent: {dissent}");
        let t = &sim.trade;
        let _ = writeln!(s, "Trade: attempted {} completed {} delayed {} refused {} expired {}; volume {}; escort time {} min; completed by day {:?}", t.attempted, t.completed, t.delayed, t.refused, t.expired, t.volume, t.escort_minutes, t.by_day);
        if let Some(town) = sim.town {
            let _ = writeln!(s, "Granary: {} grain (lost to fire: {})", sim.ledger.balance(Owner::Group(town), Good::Grain), sim.fire.grain_lost);
        }
    }
    s
}

/// PRIVILEGED: the hidden truth, for debugging only.
pub fn truth_view(sim: &Sim) -> String {
    let t = sim.privileged_truth();
    let mut s = String::from("=== PRIVILEGED TRUTH (developer only; never in any context) ===\n");
    let _ = writeln!(s, "fixture: {} — {}", t.fixture, t.note);
    let _ = writeln!(s, "cause: {}  deliberate: {}", t.cause.map_or("-".into(), |c| sim.name(c).to_string()), t.deliberate);
    if let Some(l) = t.liar {
        let _ = writeln!(s, "liar: {} accusing {} (claim {:?})", sim.name(l), t.accused.map_or("-", |a| sim.name(a)), t.false_claim);
    }
    for e in sim.journal.iter().filter(|e| e.privileged.is_some()) {
        let _ = writeln!(s, "event {} at {}: {:?} — {:?}", e.id, e.at.label(), e.kind, e.privileged);
    }
    s
}

impl Sim {
    /// The local most often suspected (for the group view's rows): picked
    /// from beliefs only, never from the truth.
    pub fn truth_free_suspect(&self) -> Option<AgentId> {
        let fire = self.fire.event?;
        let mut best: Option<(f32, AgentId)> = None;
        for bs in self.beliefs.values() {
            for (p, b) in bs {
                if let Prop::Caused { who, event } = p
                    && *event == fire
                    && self.agents[who].kind == AgentKind::Resident
                    && best.is_none_or(|(v, _)| b.confidence > v)
                {
                    best = Some((b.confidence, *who));
                }
            }
        }
        best.map(|(_, a)| a)
    }
}
