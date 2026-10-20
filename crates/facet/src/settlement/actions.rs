//! One validation path for every action, whoever proposes it: routines,
//! reasoning proposals, the player and group roles (council votes).
//!
//! An action checks its actor (alive, present, entitled), its references
//! (things the actor actually holds, people actually here), and its
//! prerequisites (stock, an open ballot) against live state, then commits
//! through the reducer. An LLM describing an action does none of this; only
//! a validated action changes anything.

use super::economy::*;
use super::events::*;
use super::groups::*;
use super::ids::*;
use super::knowledge::*;
use super::relationships::{Cause, Effect};
use super::routine::PRICE;
use super::sim::*;
use super::world::*;

/// How close (m) two people must be to talk, trade or hand things over.
pub const REACH: f32 = 6.0;

impl Sim {
    pub fn near(&self, a: AgentId, b: AgentId) -> bool {
        match (self.agents.get(&a), self.agents.get(&b)) {
            (Some(x), Some(y)) => dist(x.pos, y.pos) <= REACH,
            _ => false,
        }
    }

    fn present(&self, b: AgentId) -> Result<&Agent, String> {
        match self.agents.get(&b) {
            None => Err("no such person".into()),
            Some(a) if !a.alive() => Err(format!("{} is gone", a.name)),
            Some(a) if a.away => Err(format!("{} is away", a.name)),
            Some(a) => Ok(a),
        }
    }

    pub fn act(&mut self, actor: AgentId, action: Action, source: Source) -> Result<(), String> {
        let me = self.present(actor)?.clone();
        let is_player = Some(actor) == self.player;
        if (source == Source::Player) != is_player && source != Source::Dev {
            return Err("the actor does not match the action's source".into());
        }
        match action {
            Action::Travel { to } => {
                if !self.graph.locations.contains_key(&to) {
                    return Err("no such place".into());
                }
                self.go(actor, to, Activity::Idle);
            }
            Action::Work | Action::Rest => {}
            Action::Eat => self.eat(actor),
            Action::Speak { to, words } => {
                self.present(to)?;
                if !self.near(actor, to) {
                    return Err("too far away to talk".into());
                }
                let words: String = words.chars().take(400).collect();
                if is_player && !self.talks.contains_key(&to) {
                    let start = self.conversation(actor, to).map_or(0, |c| c.turns.len());
                    self.talks.insert(to, start);
                }
                self.say(actor, vec![to], words.clone(), None);
                self.converse(actor, to, words);
                if is_player {
                    self.request(to, JobKind::Dialogue, JobTopic::Conversation { with: actor }, 0.5, 1.0, 0.6);
                }
            }
            Action::ShareClaim { to, item } => {
                self.present(to)?;
                if !self.near(actor, to) {
                    return Err("too far away".into());
                }
                if !self.can_share(actor, item) {
                    return Err("the actor does not hold that".into());
                }
                self.share(actor, to, item, if is_player { Channel::Player } else { Channel::Conversation });
            }
            Action::OfferTrade { to, give, get } => {
                self.present(to)?;
                if !self.near(actor, to) {
                    return Err("too far away to trade".into());
                }
                if give.1 <= 0 || get.1 <= 0 {
                    return Err("bad quantity".into());
                }
                if self.ledger.balance(self.purse(actor), give.0) < give.1 {
                    return Err(format!("not enough {}", give.0.name()));
                }
                self.trade.attempted += 1;
                let offer = self.new_offer(actor, to, give, get);
                if Some(to) != self.player {
                    self.answer_offer(to, offer);
                }
            }
            Action::AcceptTrade { offer } => {
                let o = self.offers.get(&offer).cloned().ok_or("no such offer")?;
                if o.to != actor {
                    return Err("the offer is not to the actor".into());
                }
                if !matches!(o.status, OfferStatus::Open | OfferStatus::Delayed) {
                    return Err("the offer is no longer open".into());
                }
                self.present(o.from)?;
                self.settle_offer(offer, source);
            }
            Action::RefuseTrade { offer } => {
                let o = self.offers.get(&offer).cloned().ok_or("no such offer")?;
                if o.to != actor || o.status != OfferStatus::Open {
                    return Err("not an open offer to the actor".into());
                }
                self.offers.get_mut(&offer).unwrap().status = OfferStatus::Refused;
                self.trade.refused += 1;
                let e = self.event(EventKind::TradeRefused { offer }, vec![o.from, actor], Some(me.node), "refused the offer", None, None);
                self.effect(o.from, actor, Effect::TradeRefused, Cause::Event(e));
            }
            Action::MakePromise { to, good, qty, deadline } => {
                self.present(to)?;
                if !self.near(actor, to) {
                    return Err("too far away".into());
                }
                if qty <= 0 || deadline <= self.now {
                    return Err("a promise needs a quantity and a future deadline".into());
                }
                let id = self.ids.commitment();
                let e = self.event(EventKind::Promise { commitment: id }, vec![actor, to], Some(me.node), &format!("promised {qty} {}", good.name()), None, None);
                let c = Commitment { id, promiser: actor, promisee: to, good, qty, delivered: 0, deadline, status: CommitmentStatus::Open, created: e, resolved: None };
                self.commitments.insert(id, c.clone());
                self.push(Change::Commitment(c));
                self.schedule(deadline, Due::Deadline(id));
                self.effect(to, actor, Effect::PromiseMade, Cause::Commitment(id));
                let s = format!("{} promised {qty} {} by {}.", self.called(to, actor), good.name(), deadline.label());
                self.episode(to, Topic::Trade, vec![actor], vec![e], vec![], s, 0.6);
            }
            Action::Give { to, good, qty } => {
                self.present(to)?;
                if !self.near(actor, to) {
                    return Err("too far away".into());
                }
                self.give(actor, to, good, qty)?;
            }
            Action::FulfillPromise { commitment } => {
                let c = self.commitments.get(&commitment).cloned().ok_or("no such promise")?;
                if c.promiser != actor || c.status != CommitmentStatus::Open {
                    return Err("not an open promise of the actor's".into());
                }
                self.present(c.promisee)?;
                if !self.near(actor, c.promisee) {
                    return Err("too far away".into());
                }
                self.give(actor, c.promisee, c.good, c.qty - c.delivered)?;
            }
            Action::Investigate => self.investigate(actor),
            Action::AskTestimony { of } => {
                self.present(of)?;
                if !self.near(actor, of) {
                    return Err("too far away".into());
                }
                if Some(of) == self.player {
                    // Nobody answers for the player: the question is put to
                    // them, and they reply (or show something) themselves.
                    let q = "What did you see of the fire?".to_string();
                    self.say(actor, vec![of], q.clone(), None);
                    self.converse(actor, of, q);
                } else {
                    self.testify(of, actor);
                }
            }
            Action::ProposePolicy { proposal } => {
                self.propose(actor, proposal)?;
            }
            Action::Vote { ballot, yes } => self.vote(actor, ballot, yes)?,
        }
        Ok(())
    }

    /// Can `a` share this item? They hold it, or issued it.
    pub fn can_share(&self, a: AgentId, item: Item) -> bool {
        self.holds(a, item) || matches!(item, Item::Claim(c) if self.claims.get(&c).is_some_and(|c| c.issuer == a))
    }

    /// Hand over goods: one gift transaction, then any promise it keeps.
    pub(crate) fn give(&mut self, from: AgentId, to: AgentId, good: Good, qty: i64) -> Result<(), String> {
        if qty <= 0 {
            return Err("bad quantity".into());
        }
        let (pa, pb) = (self.purse(from), self.purse(to));
        let (tx, seq) = (self.ids.tx(), self.ids.seq());
        let key = format!("gift:{from}:{to}:{}:{}", self.now.0, seq.0);
        let t = self.ledger.commit(tx, TxKind::Gift, vec![Leg { from: pa, to: pb, good, qty }], key, vec![from, to], self.now, seq).map_err(|e| format!("{e:?}"))?.clone();
        self.push(Change::Tx(t));
        self.bump_version(format!("stock:{pa:?}"));
        self.bump_version(format!("stock:{pb:?}"));
        let e = self.event(EventKind::Gift { tx }, vec![from, to], Some(self.agents[&from].node), &format!("gave {qty} {}", good.name()), None, None);
        let s = format!("{} gave {qty} {}.", self.called(to, from), good.name());
        self.episode(to, Topic::Trade, vec![from], vec![e], vec![], s, 0.5);
        self.fulfil_promises(from, to, (good, qty), tx);
        Ok(())
    }

    /// Goods `giver` handed to `receiver` count toward their open promises
    /// (to the receiver or the receiver's household).
    pub(crate) fn fulfil_promises(&mut self, giver: AgentId, receiver: AgentId, (good, qty): (Good, i64), tx: TxId) {
        let house = self.agents.get(&receiver).and_then(|a| a.household);
        let open: Vec<CommitmentId> = self
            .commitments
            .values()
            .filter(|c| c.status == CommitmentStatus::Open && c.promiser == giver && c.good == good)
            .filter(|c| c.promisee == receiver || (house.is_some() && self.agents.get(&c.promisee).and_then(|p| p.household) == house))
            .map(|c| c.id)
            .collect();
        let mut left = qty;
        for id in open {
            if left <= 0 {
                break;
            }
            let c = self.commitments.get_mut(&id).unwrap();
            let used = left.min(c.qty - c.delivered);
            c.delivered += used;
            left -= used;
            if c.delivered >= c.qty {
                c.status = CommitmentStatus::Fulfilled { tx };
                let (p, q) = (c.promiser, c.promisee);
                let e = self.event(EventKind::PromiseFulfilled { commitment: id }, vec![p, q], None, "kept their promise", None, None);
                self.commitments.get_mut(&id).unwrap().resolved = Some(e);
                let c = self.commitments[&id].clone();
                self.push(Change::Commitment(c));
                self.effect(q, p, Effect::PromiseFulfilled, Cause::Commitment(id));
                let s = format!("{} kept their promise.", self.called(q, p));
                self.episode(q, Topic::Trade, vec![p], vec![e], vec![], s, 0.7);
            }
        }
    }

    /// A promise's deadline came: kept already, or broken now.
    pub(crate) fn deadline(&mut self, id: CommitmentId) {
        let Some(c) = self.commitments.get(&id).cloned() else { return };
        if c.status != CommitmentStatus::Open {
            return;
        }
        self.commitments.get_mut(&id).unwrap().status = CommitmentStatus::Breached { at: self.now };
        let e = self.event(EventKind::PromiseBroken { commitment: id }, vec![c.promiser, c.promisee], None, "the promise was not kept", None, None);
        self.commitments.get_mut(&id).unwrap().resolved = Some(e);
        let c2 = self.commitments[&id].clone();
        self.push(Change::Commitment(c2));
        self.effect(c.promisee, c.promiser, Effect::PromiseBroken, Cause::Commitment(id));
        let s = format!("{} broke their promise.", self.called(c.promisee, c.promiser));
        self.episode(c.promisee, Topic::Trade, vec![c.promiser], vec![e], vec![], s, 0.7);
    }

    /// An NPC answers a trade offer by rule: a fair price, a trader they
    /// will deal with, and goods to hand.
    fn answer_offer(&mut self, npc: AgentId, offer: OfferId) {
        let o = self.offers[&offer].clone();
        let have = self.ledger.balance(self.purse(npc), o.get.0) >= o.get.1;
        let value = |g: Good, q: i64| if g == Good::Coins { q } else { q * PRICE };
        let fair = value(o.give.0, o.give.1) >= value(o.get.0, o.get.1);
        let willing = self.willingness(npc, o.from) >= 0.35;
        if have && fair && willing {
            self.settle_offer(offer, Source::Routine);
        } else {
            self.offers.get_mut(&offer).unwrap().status = OfferStatus::Refused;
            self.trade.refused += 1;
            let why = if !have { "doesn't have the goods" } else if !fair { "the price is too low" } else { "won't deal with you" };
            let e = self.event(EventKind::TradeRefused { offer }, vec![o.from, npc], Some(self.agents[&npc].node), why, None, None);
            self.effect(o.from, npc, Effect::TradeRefused, Cause::Event(e));
            self.say(npc, vec![o.from], format!("No deal: {why}."), None);
        }
    }

    // ── Council ─────────────────────────────────────────────────────────

    /// Authority at the moment of acting: an official of the group now.
    pub fn official(&self, a: AgentId, group: GroupId) -> bool {
        self.groups.get(&group).is_some_and(|g| g.officials.contains(&a) && g.member_at(a, self.now))
    }

    pub(crate) fn propose(&mut self, actor: AgentId, proposal: Proposal) -> Result<BallotId, String> {
        let council = self.council.ok_or("no council")?;
        if !self.official(actor, council) {
            return Err("only a councillor may propose".into());
        }
        if self.ballots.values().any(|b| b.status == BallotStatus::Open) {
            return Err("a ballot is already open".into());
        }
        match proposal {
            Proposal::Enact(kind) => {
                if self.policies.values().any(|p| p.kind == kind && p.in_force(self.now)) {
                    return Err("already in force".into());
                }
            }
            Proposal::Repeal(p) => {
                if !self.policies.get(&p).is_some_and(|p| p.in_force(self.now)) {
                    return Err("nothing in force to repeal".into());
                }
            }
        }
        let id = self.ids.ballot();
        let place = self.agents[&actor].node;
        let e = self.event(EventKind::Proposal { ballot: id }, vec![actor], Some(place), &format!("{proposal:?}"), None, None);
        let b = Ballot { id, group: council, proposal, proposer: actor, opened: self.now, closes: self.now.plus(40 * MINUTE), votes: Default::default(), status: BallotStatus::Open, event: e };
        self.ballots.insert(id, b.clone());
        self.push(Change::Ballot(b.clone()));
        self.bump_version(format!("ballot:{id}"));
        self.schedule(b.closes, Due::CloseBallot(id));
        // The proposer votes for it; the others decide.
        self.vote(actor, id, true)?;
        let officials = self.groups[&council].officials.clone();
        for o in officials {
            if o != actor && self.agents[&o].active() {
                self.request(o, JobKind::Decision, JobTopic::Vote { ballot: id }, 0.9, 0.7, 0.8);
            }
        }
        Ok(id)
    }

    pub(crate) fn vote(&mut self, actor: AgentId, ballot: BallotId, yes: bool) -> Result<(), String> {
        let b = self.ballots.get(&ballot).cloned().ok_or("no such ballot")?;
        if b.status != BallotStatus::Open {
            return Err("the ballot is closed".into());
        }
        if !self.official(actor, b.group) {
            return Err("only a councillor may vote".into());
        }
        if b.votes.contains_key(&actor) {
            return Err("already voted on this ballot".into());
        }
        self.ballots.get_mut(&ballot).unwrap().votes.insert(actor, yes);
        self.bump_version(format!("ballot:{ballot}"));
        let place = self.agents[&actor].node;
        self.event(EventKind::Vote { ballot, yes }, vec![actor], Some(place), if yes { "voted for" } else { "voted against" }, Some(b.event), None);
        let b = self.ballots[&ballot].clone();
        self.push(Change::Ballot(b.clone()));
        if b.votes.values().filter(|v| **v).count() >= 2 {
            self.pass(ballot);
        } else if b.votes.values().filter(|v| !**v).count() >= 2 {
            self.fail(ballot);
        }
        Ok(())
    }
}
