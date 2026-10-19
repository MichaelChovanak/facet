//! Validating a reasoning response before anything happens.
//!
//! A response only proposes. In order: the job must be one the reducer
//! asked for and hasn't settled (completion is idempotent); the actor must
//! be alive and present; the schema bounds hold (speech length, at most two
//! memory proposals, no action or speech in reflection); every handle it
//! uses must be one its context offered; the dependencies the context was
//! built on must be unchanged (a newer turn, a death, a closed ballot, a
//! settled trade make it stale); then the action goes through the same
//! `act` validation as any routine or player action. Only then do its
//! speech (attributed words) and memories (summaries citing what the
//! person holds) land. Shared items keep their own provenance root.

use super::economy::Good;
use super::events::*;
use super::groups::*;
use super::ids::*;
use super::knowledge::*;
use super::sim::*;

/// Speech longer than this is refused (two sentences, generously).
pub const MAX_SPEECH: usize = 600;

impl Sim {
    pub(crate) fn proposal(&mut self, p: ProposalIn) -> Result<(), String> {
        if self.jobs_done.contains(&p.job) {
            return Err("job already completed".into());
        }
        let job = self.jobs.get(&p.job).cloned().ok_or("unknown job")?;
        if job.actor != p.actor || job.kind != p.kind || job.topic != p.topic {
            return Err("the response doesn't match its job".into());
        }
        let actor = self.agents.get(&p.actor).ok_or("no such person")?;
        if !actor.active() {
            return Err("the person is gone".into());
        }
        let r = &p.response;
        if r.memory.len() > 2 {
            return Err("more than two memory proposals".into());
        }
        if r.speech.as_ref().is_some_and(|s| s.chars().count() > MAX_SPEECH) {
            return Err("speech too long".into());
        }
        if p.kind == JobKind::Reflection && (r.action.as_ref().is_some_and(|a| *a != ProposedAction::None) || r.speech.is_some()) {
            return Err("a reflection cannot act or speak".into());
        }
        let lookup = |h: &str| p.allowed.iter().find(|(k, _)| k == h).map(|(_, r)| *r);
        for c in r.cites.iter().chain(r.memory.iter().flat_map(|m| m.cites.iter())) {
            if lookup(c).is_none() {
                return Err(format!("reference {c} was not offered"));
            }
        }
        // Stale: anything the context depended on changed.
        for (key, v) in &p.versions {
            if self.version(key) != *v {
                return Err(format!("stale: {key} changed since the context was built"));
            }
        }
        // The action, through the ordinary path.
        let agent = |h: &str| match lookup(h) {
            Some(Ref::Agent(a)) => Ok(a),
            _ => Err(format!("{h} is not a person offered to you")),
        };
        let good = |s: &str| match s {
            "grain" => Ok(Good::Grain),
            "firewood" => Ok(Good::Firewood),
            "coins" => Ok(Good::Coins),
            other => Err(format!("unknown good {other}")),
        };
        let action = match r.action.clone().unwrap_or(ProposedAction::None) {
            ProposedAction::None => None,
            ProposedAction::ShareClaim { item, to } => match lookup(&item) {
                Some(Ref::Item(i)) => Some(Action::ShareClaim { to: agent(&to)?, item: i }),
                _ => return Err(format!("{item} is not an item offered to you")),
            },
            ProposedAction::AcceptTrade { offer } => match lookup(&offer) {
                Some(Ref::Offer(o)) => Some(Action::AcceptTrade { offer: o }),
                _ => return Err(format!("{offer} is not an offer")),
            },
            ProposedAction::RefuseTrade { offer } => match lookup(&offer) {
                Some(Ref::Offer(o)) => Some(Action::RefuseTrade { offer: o }),
                _ => return Err(format!("{offer} is not an offer")),
            },
            ProposedAction::OfferTrade { to, give, give_qty, get, get_qty } => {
                if !(1..=6).contains(&give_qty) || !(1..=6).contains(&get_qty) {
                    return Err("trade quantities out of range".into());
                }
                Some(Action::OfferTrade { to: agent(&to)?, give: (good(&give)?, give_qty), get: (good(&get)?, get_qty) })
            }
            ProposedAction::MakePromise { to, good: g, qty, hours } => {
                if !(1..=6).contains(&qty) || !(1..=48).contains(&hours) {
                    return Err("promise out of range".into());
                }
                Some(Action::MakePromise { to: agent(&to)?, good: good(&g)?, qty, deadline: self.now.plus(hours * HOUR) })
            }
            ProposedAction::Vote { ballot, yes } => match lookup(&ballot) {
                Some(Ref::Ballot(b)) => Some(Action::Vote { ballot: b, yes }),
                _ => return Err(format!("{ballot} is not a ballot")),
            },
            ProposedAction::ProposePolicy { proposal } => {
                let p2 = match (proposal.as_str(), self.escort_in_force()) {
                    ("enact-escort", None) => Proposal::Enact(PolicyKind::EscortTraders),
                    ("repeal-escort", Some(pol)) => Proposal::Repeal(pol.id),
                    _ => return Err(format!("proposal {proposal} doesn't apply")),
                };
                Some(Action::ProposePolicy { proposal: p2 })
            }
            ProposedAction::Investigate => Some(Action::Investigate),
            ProposedAction::AskTestimony { of } => Some(Action::AskTestimony { of: agent(&of)? }),
        };
        // Memories must rest on what the person actually holds.
        let mut memories = Vec::new();
        for m in &r.memory {
            if m.kind != "summary" && m.kind != "interpretation" {
                return Err(format!("unknown memory kind {}", m.kind));
            }
            let sources: Vec<Item> = m.cites.iter().filter_map(|c| match lookup(c) {
                Some(Ref::Item(i)) if self.holds(p.actor, i) => Some(i),
                _ => None,
            }).collect();
            if sources.is_empty() {
                return Err("a memory must cite something the person holds".into());
            }
            memories.push((m.text.chars().take(300).collect::<String>(), sources));
        }
        if job.kind == JobKind::Dialogue && action.as_ref().is_some_and(|a| !matches!(a, Action::ShareClaim { .. } | Action::OfferTrade { .. } | Action::AskTestimony { .. } | Action::MakePromise { .. })) {
            return Err("that action isn't available in conversation".into());
        }
        if let Some(a) = action {
            self.quiet_share = matches!(a, Action::ShareClaim { .. }) && r.speech.is_some();
            let done = self.act(p.actor, a, Source::Reasoning(p.job));
            self.quiet_share = false;
            done?;
        }
        // Settled: no second completion.
        self.jobs.remove(&p.job);
        self.jobs_done.insert(p.job);
        if let Some(words) = &r.speech {
            let to: Vec<AgentId> = match p.topic {
                JobTopic::Conversation { with } => vec![with],
                _ => self.at_place(Some(self.agents[&p.actor].node)).into_iter().filter(|a| *a != p.actor).collect(),
            };
            self.say(p.actor, to.clone(), words.clone(), Some(p.job));
            if let JobTopic::Conversation { with } = p.topic {
                self.converse(p.actor, with, words.clone());
            }
        }
        for (text, sources) in memories {
            let owner = p.actor;
            let id = self.ids.episode();
            let place = self.agents[&owner].node;
            let e = Episode {
                id,
                owner,
                from: self.now,
                to: self.now,
                place,
                topic: Topic::Fire,
                people: vec![],
                events: vec![],
                exposures: vec![],
                summary: text,
                importance: 0.5,
                commitments: vec![],
                reflected: Some(Reflected { provider: p.provider.clone(), model: p.model.clone(), job: p.job, sources }),
            };
            self.episodes.entry(owner).or_default().push(e.clone());
            self.push(Change::Episode(e));
        }
        let place = self.agents[&p.actor].node;
        self.event(EventKind::Reasoned { job: p.job }, vec![p.actor], Some(place), &format!("{} reasoning accepted ({} {}, input {:016x})", p.kind.name(), p.provider, p.model, p.input_hash), None, None);
        Ok(())
    }
}
