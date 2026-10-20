//! The council: a daily meeting, proposals, votes, enactment and repeal.
//!
//! Councillors may get reasoning jobs to decide; whatever decides, each
//! proposal and vote is an authorized action through `act` and lands in the
//! journal (mock mode included). A ballot passes on its second yes and
//! fails at its close (or on a second no). Enacting announces the policy at
//! the meeting point and by messenger; attendees then take public
//! positions on the stated rationale, which may differ from what they
//! privately believe.

use super::economy::*;
use super::events::*;
use super::groups::*;
use super::ids::*;
use super::knowledge::*;
use super::sim::*;
use super::world::*;
use super::events::JobKind;
use super::events::JobTopic;

impl Sim {
    /// How much a councillor wants the escort rule (0..1): suspicion of
    /// visitors and of their town, and the granary's loss. From their own
    /// beliefs only.
    pub fn concern(&self, a: AgentId) -> f32 {
        let Some(b) = self.beliefs.get(&a) else { return 0.0 };
        let visitor = |w: AgentId| self.agents.get(&w).is_some_and(|x| x.kind == AgentKind::Visitor);
        let mut suspicion: f32 = 0.0;
        for (p, s) in b {
            if let Prop::Caused { who, event } = p
                && visitor(*who)
            {
                let deliberate = b.get(&Prop::Deliberate { event: *event }).map_or(0.3, |d| d.confidence);
                suspicion = suspicion.max(s.confidence * (0.5 + 0.5 * deliberate));
            }
        }
        let danger = b.iter().filter(|(p, _)| matches!(p, Prop::GroupDangerous { .. })).map(|(_, s)| s.confidence).fold(0.0, f32::max);
        let loss = if self.fire.grain_lost > 0 { 0.1 } else { 0.0 };
        let d = self.agents[&a].disposition;
        (0.7 * suspicion + 0.4 * danger + loss + 0.15 * d.outsiders.max(0.0)).min(1.0)
    }

    /// The daily meeting: councillors weigh whether to propose a change.
    pub(crate) fn council_meeting(&mut self) {
        self.schedule(self.now.plus(DAY), Due::Council);
        let Some(council) = self.council else { return };
        let members: Vec<AgentId> = self.groups[&council].officials.iter().copied().filter(|a| self.agents[a].active()).collect();
        if members.is_empty() || self.ballots.values().any(|b| b.status == BallotStatus::Open) {
            return;
        }
        // Each councillor may weigh it with reasoning; if none proposes in
        // twenty minutes, the rule below decides.
        for o in &members {
            self.request(*o, JobKind::Decision, JobTopic::Policy, 0.8, 0.6, 0.5);
        }
        self.schedule(self.now.plus(20 * MINUTE), Due::CouncilFallback { since: self.now });
    }

    /// No reasoned proposal came: the most concerned councillor decides by rule.
    pub(crate) fn council_fallback(&mut self, since: SimTime) {
        let Some(council) = self.council else { return };
        if self.ballots.values().any(|b| b.status == BallotStatus::Open || b.opened >= since) {
            return;
        }
        let members: Vec<AgentId> = self.groups[&council].officials.iter().copied().filter(|a| self.agents[a].active()).collect();
        if members.is_empty() {
            return;
        }
        let in_force = self.escort_in_force().map(|p| p.id);
        // The most moved councillor proposes (ties to the lower ID).
        let mut ranked: Vec<(f32, AgentId)> = members.iter().map(|a| (self.concern(*a), *a)).collect();
        ranked.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
        let proposal = match in_force {
            None if ranked[0].0 >= 0.45 => Some((ranked[0].1, Proposal::Enact(PolicyKind::EscortTraders))),
            Some(p) => {
                let calm = ranked.last().unwrap();
                let losses = self.trade.refused + self.trade.delayed;
                (calm.0 < 0.3 && losses >= 3).then_some((calm.1, Proposal::Repeal(p)))
            }
            _ => None,
        };
        if let Some((proposer, proposal)) = proposal {
            let _ = self.act(proposer, Action::ProposePolicy { proposal }, Source::Routine);
        }
    }

    /// The fallback vote: what a councillor's own beliefs and temper say.
    pub fn rule_vote(&self, a: AgentId, ballot: BallotId) -> bool {
        let b = &self.ballots[&ballot];
        let c = self.concern(a);
        let friends = self.agents.values().filter(|t| t.kind == AgentKind::Visitor && t.active()).map(|t| self.edge(a, t.id).affection).fold(0.0, f32::max);
        match b.proposal {
            Proposal::Enact(_) => c - 0.3 * friends + 0.1 * self.agents[&a].disposition.authority >= 0.42,
            Proposal::Repeal(_) => c - 0.2 * friends < 0.35,
        }
    }

    /// The ballot closes: anyone who hasn't voted votes by rule (an actual
    /// vote action), then it passes or fails.
    pub(crate) fn close_ballot(&mut self, id: BallotId) {
        let Some(b) = self.ballots.get(&id).cloned() else { return };
        if b.status != BallotStatus::Open {
            return;
        }
        let officials = self.groups[&b.group].officials.clone();
        for o in officials {
            if self.ballots[&id].status != BallotStatus::Open {
                break;
            }
            if !self.ballots[&id].votes.contains_key(&o) && self.agents[&o].active() {
                let yes = self.rule_vote(o, id);
                let _ = self.act(o, Action::Vote { ballot: id, yes }, Source::Routine);
            }
        }
        if self.ballots[&id].status == BallotStatus::Open {
            self.fail(id);
        }
    }

    pub(crate) fn fail(&mut self, id: BallotId) {
        let b = self.ballots.get_mut(&id).unwrap();
        b.status = BallotStatus::Failed;
        let (event, group) = (b.event, b.group);
        let b = b.clone();
        self.push(Change::Ballot(b));
        self.bump_version(format!("ballot:{id}"));
        let place = self.graph.first_of(LocationKind::Council);
        self.event(EventKind::BallotFailed { ballot: id }, vec![], place, "the proposal failed", Some(event), None);
        let _ = group;
    }

    /// Two yes votes: enact (or repeal), announce, and take public stances.
    pub(crate) fn pass(&mut self, id: BallotId) {
        let b = self.ballots.get_mut(&id).unwrap();
        b.status = BallotStatus::Passed;
        let b = b.clone();
        self.push(Change::Ballot(b.clone()));
        self.bump_version(format!("ballot:{id}"));
        let place = self.graph.first_of(LocationKind::Council);
        let (stance, e) = match b.proposal {
            Proposal::Enact(kind) => {
                let pid = self.ids.policy();
                let e = self.event(EventKind::PolicyEnacted { policy: pid }, b.votes.keys().copied().collect(), place, kind.name(), Some(b.event), None);
                let p = Policy { id: pid, group: b.group, kind, ballot: id, enacted: self.now, enact_event: e, effective: self.now, repealed: None, enforcement: "guards escort visiting traders at the market and granary; unescorted trades wait, then are refused".into() };
                self.policies.insert(pid, p.clone());
                self.push(Change::Policy(p));
                (true, e)
            }
            Proposal::Repeal(pid) => {
                let e = self.event(EventKind::PolicyRepealed { policy: pid }, b.votes.keys().copied().collect(), place, "normal visitor access restored", Some(b.event), None);
                let p = self.policies.get_mut(&pid).unwrap();
                p.repealed = Some((self.now, id, e));
                let p = p.clone();
                self.push(Change::Policy(p));
                self.escorts.clear();
                (false, e)
            }
        };
        self.bump_version("policy".into());
        // The announcement: from the proposer, for the council.
        let announcer = b.proposer;
        let claim = self.new_claim(announcer, Observation::Asserts { prop: Prop::EscortInForce, stance }, None, Some(b.group), None, Some(if stance { "By the council's vote: visiting traders are to be escorted near the granary.".into() } else { "By the council's vote: visitors may trade freely again.".into() }), vec![]);
        if let Some(t) = self.town {
            self.groups.get_mut(&t).unwrap().feed.push(FeedItem { at: self.now, item: Item::Claim(claim), issuer: announcer, event: e });
        }
        self.announce(claim, announcer, Some(b.group), e);
        // The stated rationale: danger from the neighbouring town. People
        // at the meeting take a public stance on it.
        if stance && let Some(g) = self.groups.values().find(|g| g.kind == GroupKind::NeighbourTown).map(|g| g.id) {
            let prop = Prop::GroupDangerous { group: g };
            self.public(announcer, prop, 1, Audience::Council(b.group), self.at_place(place), e);
            let gathered = self.at_place(place);
            for a in gathered.clone() {
                if a == announcer || self.agents[&a].kind != AgentKind::Resident {
                    continue;
                }
                let private = self.confidence(a, &prop).unwrap_or(0.0);
                let d = self.agents[&a].disposition;
                let support = if private >= 0.5 || (d.authority >= 0.6 && d.candor < 0.8) {
                    1
                } else if private < 0.3 && d.candor >= 0.6 {
                    -1
                } else {
                    0
                };
                if support != 0 {
                    self.public(a, prop, support, Audience::Gathering(place.unwrap()), gathered.clone(), e);
                }
            }
        }
    }

    /// Everyone standing at a place.
    pub fn at_place(&self, place: Option<LocationId>) -> Vec<AgentId> {
        let Some(place) = place else { return vec![] };
        let p = self.graph.pos(place);
        let r = self.graph.locations[&place].radius + 6.0;
        self.agents.values().filter(|a| a.active() && dist(a.pos, p) <= r).map(|a| a.id).collect()
    }

    /// Deliver an announcement to everyone at the meeting point now, then
    /// send a messenger round the homes.
    pub(crate) fn announce(&mut self, claim: ClaimId, by: AgentId, institution: Option<GroupId>, event: EventId) {
        let place = self.graph.first_of(LocationKind::Council);
        // (Not to the speaker: nobody hears their own announcement as news.)
        for a in self.at_place(place).into_iter().filter(|a| *a != by) {
            self.expose(a, Item::Claim(claim), Channel::Announcement, Some(by), institution);
        }
        let messenger = self.agents.values().find(|a| a.has(Role::Messenger) && a.active()).or_else(|| self.agents.values().find(|a| a.has(Role::Guard) && a.active())).map(|a| a.id).unwrap_or(by);
        let homes: Vec<LocationId> = self.graph.locations.values().filter(|l| l.kind == LocationKind::Home).map(|l| l.id).collect();
        for (i, home) in homes.into_iter().enumerate() {
            self.schedule(self.now.plus((20 + 15 * i as i64) * MINUTE), Due::Messenger { claim, by: messenger, home, event });
        }
    }

    /// The messenger at one home: whoever is in hears it; whoever is out
    /// doesn't (they learn later, from someone, or never).
    pub(crate) fn messenger(&mut self, claim: ClaimId, by: AgentId, home: LocationId, _event: EventId) {
        if !self.agents.get(&by).is_some_and(|a| a.active()) {
            return;
        }
        let institution = self.claims[&claim].institution;
        for a in self.at_place(Some(home)).into_iter().filter(|a| *a != by) {
            self.expose(a, Item::Claim(claim), Channel::Messenger, Some(by), institution);
        }
    }

    /// Check the ledger and books stay consistent (debug aid for tests).
    pub fn goods_conserved(&self) -> bool {
        Good::ALL.iter().all(|g| self.ledger.net(*g) == 0)
    }
}
