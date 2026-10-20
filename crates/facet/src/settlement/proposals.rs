//! Validating a reasoning response before anything happens.
//!
//! A response only proposes. The whole reply is refused if: the job isn't
//! one the reducer asked for or is already settled (completion is
//! idempotent); the actor is gone; a dependency the context was built on
//! changed (a newer turn, a death, a closed ballot, a settled trade make it
//! stale); or, in conversation, the other person is no longer there to
//! hear it.
//!
//! Otherwise each part stands or falls on its own, and every part refused
//! is recorded with its reason: a handle the context never offered is
//! dropped (and nothing is done with it); an action goes through the same
//! `act` validation as any routine or player action and, if refused, is
//! dropped while the words are still said; a memory must cite something
//! the person holds; a reflection keeps only its memories. Handles the
//! model put in its speech are replaced by the words the speaker would
//! use. If nothing valid is left, the reply is refused. Shared items keep
//! their own provenance root.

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
        // Stale: anything the context depended on changed.
        for (key, v) in &p.versions {
            if self.version(key) != *v {
                return Err(format!("stale: {key} changed since the context was built"));
            }
        }
        let partner = match p.topic {
            JobTopic::Conversation { with } => Some(with),
            _ => None,
        };
        if let Some(with) = partner
            && !(self.agents.get(&with).is_some_and(|a| a.active()) && self.near(p.actor, with))
        {
            return Err("too far away: the other person has gone".into());
        }
        let r = &p.response;
        let mut dropped: Vec<String> = r.unparsed.clone();
        // A handle, or text holding exactly one offered handle as a word
        // (a model copying "the traveller (P1)" from the context means P1).
        let lookup = |h: &str| {
            p.allowed.iter().find(|(k, _)| k == h).map(|(_, r)| *r).or_else(|| {
                let mut found = h.split(|c: char| !c.is_ascii_alphanumeric()).filter_map(|w| p.allowed.iter().find(|(k, _)| k == w)).map(|(_, r)| *r);
                let first = found.next()?;
                found.all(|r| r == first).then_some(first)
            })
        };

        let mut speech = r.speech.clone();
        let mut proposed = r.action.clone().unwrap_or(ProposedAction::None);
        if p.kind == JobKind::Reflection {
            if speech.take().is_some() {
                dropped.push("speech (a reflection is private)".into());
            }
            if proposed != ProposedAction::None {
                dropped.push("an action (a reflection cannot act)".into());
                proposed = ProposedAction::None;
            }
        }
        if let Some(w) = &speech
            && w.chars().count() > MAX_SPEECH
        {
            // Keep whole sentences within the limit.
            let cut: String = w.chars().take(MAX_SPEECH).collect();
            let end = cut.rfind(['.', '!', '?']).map_or(cut.len(), |i| i + 1);
            speech = Some(cut[..end].to_string());
            dropped.push("the end of an overlong speech".into());
        }
        for c in r.cites.iter().filter(|c| lookup(c).is_none()) {
            dropped.push(format!("reference {c} (not offered)"));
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
        let mut listed_rest: Vec<String> = Vec::new();
        let action: Result<Option<Action>, String> = (|| {
            Ok(match proposed.clone() {
                ProposedAction::None => None,
                ProposedAction::ShareClaim { item, to } => {
                    // A list copied from the options ("I1|I3"): the first
                    // offered item is shared, the rest noted as refused.
                    let mut listed = item.split(['|', ',', ' ']).filter(|h| !h.is_empty());
                    let first = listed.find_map(|h| match lookup(h) {
                        Some(Ref::Item(i)) => Some((h.to_string(), i)),
                        _ => None,
                    });
                    match first {
                        Some((h, i)) => {
                            if h != item {
                                listed_rest.push(format!("the rest of the list {item} (one item at a time, {h} shared)"));
                            }
                            Some(Action::ShareClaim { to: agent(&to)?, item: i })
                        }
                        None => return Err(format!("{item} is not an item offered to you")),
                    }
                }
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
            })
        })();
        dropped.append(&mut listed_rest);
        let mut action = match action {
            Ok(a) => a,
            Err(why) => {
                dropped.push(format!("an action ({why})"));
                None
            }
        };
        if job.kind == JobKind::Dialogue && action.as_ref().is_some_and(|a| !matches!(a, Action::ShareClaim { .. } | Action::OfferTrade { .. } | Action::AskTestimony { .. } | Action::MakePromise { .. })) {
            dropped.push("an action (not available in conversation)".into());
            action = None;
        }
        // Not offered when talking with the player (they answer for themselves).
        if job.kind == JobKind::Dialogue && matches!(action, Some(Action::AskTestimony { of }) if Some(of) == self.player) {
            dropped.push("an action (asking the player for testimony is not offered: ask in words)".into());
            action = None;
        }
        // Trade is offered only when the talk is about trade.
        if let (Some(Action::OfferTrade { .. }), Some(with)) = (&action, partner)
            && job.kind == JobKind::Dialogue
            && !super::context::trade_talk(self, p.actor, with)
        {
            dropped.push("an action (a trade offer, but nobody spoke of trade)".into());
            action = None;
        }

        // Memories must rest on what the person actually holds.
        let mut memories = Vec::new();
        for (n, m) in r.memory.iter().enumerate() {
            if n >= 2 {
                dropped.push("a memory (at most two)".into());
                continue;
            }
            if m.kind != "summary" && m.kind != "interpretation" {
                dropped.push(format!("a memory (unknown kind {})", m.kind));
                continue;
            }
            let sources: Vec<Item> = m.cites.iter().filter_map(|c| match lookup(c) {
                Some(Ref::Item(i)) if self.holds(p.actor, i) => Some(i),
                _ => None,
            }).collect();
            if sources.is_empty() {
                dropped.push("a memory (it cites nothing the person holds)".into());
                continue;
            }
            memories.push((m.text.chars().take(300).collect::<String>(), sources));
        }

        // Act (or, if the rules refuse, say the words without it).
        let mut acted = false;
        if let Some(a) = action {
            self.quiet_share = matches!(a, Action::ShareClaim { .. }) && speech.is_some();
            let done = self.act(p.actor, a, Source::Reasoning(p.job));
            self.quiet_share = false;
            match done {
                Ok(()) => acted = true,
                Err(why) => dropped.push(format!("an action ({why})")),
            }
        }
        // A deliberate "do nothing" (no parts, nothing refused) is a valid
        // answer; a reply whose every part was refused is not.
        if !acted && speech.is_none() && memories.is_empty() && !dropped.is_empty() {
            return Err(dropped.join("; "));
        }
        let speech = speech.map(|w| self.handles_to_words(p.actor, partner, &w, &p.allowed));
        // Settled: no second completion.
        self.jobs.remove(&p.job);
        self.jobs_done.insert(p.job);
        if let Some(words) = &speech {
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
        let partly = if dropped.is_empty() { String::new() } else { format!("; partly, refused: {}", dropped.join("; ")) };
        self.event(EventKind::Reasoned { job: p.job }, vec![p.actor], Some(place), &format!("{} reasoning accepted ({} {}, input {:016x}){partly}", p.kind.name(), p.provider, p.model, p.input_hash), None, None);
        Ok(())
    }

    /// Replace context handles a model put in its speech ("P1", "I3") with
    /// what the speaker would say: the listener is "you" (or, addressed by
    /// handle, left out), other people by the name or look the speaker
    /// knows them by, things as "that". Other words are untouched.
    pub fn handles_to_words(&self, me: AgentId, listener: Option<AgentId>, words: &str, allowed: &[(String, Ref)]) -> String {
        const LISTENER: char = '\u{1}';
        let mut out = String::with_capacity(words.len());
        let mut token = String::new();
        let flush = |token: &mut String, out: &mut String| {
            let is_handle = token.len() >= 2 && token.starts_with(|c: char| c.is_ascii_uppercase()) && token[1..].chars().all(|c| c.is_ascii_digit());
            match allowed.iter().find(|(h, _)| is_handle && h == token).map(|(_, r)| *r) {
                Some(Ref::Agent(a)) if Some(a) == listener => out.push(LISTENER),
                Some(Ref::Agent(a)) => out.push_str(&self.called(me, a)),
                Some(Ref::Ballot(_)) => out.push_str("the vote"),
                Some(Ref::Offer(_)) => out.push_str("the offer"),
                Some(Ref::Commitment(_)) => out.push_str("the promise"),
                Some(Ref::Location(l)) => out.push_str(self.graph.name(l)),
                Some(Ref::Item(_)) => out.push_str("that"),
                None => out.push_str(token),
            }
            token.clear();
        };
        for c in words.chars() {
            if c.is_ascii_alphanumeric() {
                token.push(c);
            } else {
                flush(&mut token, &mut out);
                out.push(c);
            }
        }
        flush(&mut token, &mut out);
        if !out.contains(LISTENER) {
            return out;
        }
        // "..., P1?" and "P1, ..." address the listener: drop the address.
        let l = LISTENER.to_string();
        let mut out = out.replace(&format!(", {l}"), "").replace(&format!("{l}, "), "").replace(&l, "you");
        if let Some(first) = out.chars().next()
            && first.is_lowercase()
            && !words.starts_with(first)
        {
            out = first.to_uppercase().collect::<String>() + &out[first.len_utf8()..];
        }
        out
    }
}
