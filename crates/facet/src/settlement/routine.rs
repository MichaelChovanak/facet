//! Everyday life without any model call: needs, a small utility selector,
//! travel along the waypoint graph, work that makes goods, meals that eat
//! them, market trade and escorts.
//!
//! Social information feeds the utility inputs (fear of a trader, an
//! escort duty, a household short of grain) whether or not anyone has
//! reasoning budget.

use super::economy::*;
use super::events::*;
use super::groups::GroupKind;
use super::ids::*;
use super::knowledge::*;
use super::relationships::{Cause, Effect};
use super::sim::*;
use super::world::*;

/// Need rates per simulated hour.
const HUNGER_RATE: f32 = 0.07;
const FATIGUE_RATE: f32 = 0.045;
const SOCIAL_RATE: f32 = 0.05;

/// Grain a meal eats; the price of a unit of grain or firewood (coins).
pub const MEAL: i64 = 1;
pub const PRICE: i64 = 2;
/// Grain a household buys at once.
pub const BUY: i64 = 3;

impl Sim {
    /// The owner whose stock a person eats from and trades with.
    pub fn purse(&self, a: AgentId) -> Owner {
        self.agents.get(&a).and_then(|a| a.household).map_or(Owner::Agent(a), Owner::Group)
    }

    pub fn town_owner(&self) -> Option<Owner> {
        self.town.map(Owner::Group)
    }

    /// Needs now, integrated over the time since the current intent began.
    pub fn needs_now(&self, a: &Agent) -> Needs {
        let h = self.now.since(a.intent.since).max(0) as f32 / HOUR as f32;
        let mut n = a.needs;
        n.hunger = (n.hunger + HUNGER_RATE * h).min(1.0);
        match a.intent.activity {
            Activity::Rest => n.fatigue = (n.fatigue - 0.16 * h).max(0.0),
            Activity::Socialize | Activity::Council => n.social = (n.social - 0.3 * h).max(0.0),
            _ => n.fatigue = (n.fatigue + FATIGUE_RATE * h).min(1.0),
        }
        if !matches!(a.intent.activity, Activity::Socialize | Activity::Council) {
            n.social = (n.social + SOCIAL_RATE * h).min(1.0);
        }
        n
    }

    fn in_hazard(&self, a: &Agent) -> Option<&Hazard> {
        self.hazards.iter().find(|h| dist(h.center, a.pos) <= h.radius)
    }

    /// The current errand for someone, if one covers now.
    fn errand(&self, a: AgentId) -> Option<(LocationId, SimTime, String)> {
        self.errands.get(&a)?.iter().find(|(_, from, until, _)| *from <= self.now && self.now < *until).map(|(l, _, u, n)| (*l, *u, n.clone()))
    }

    /// How willing `buyer` is to trade with `trader`: direct experience
    /// and group reputation are separate inputs.
    pub fn willingness(&self, buyer: AgentId, trader: AgentId) -> f32 {
        let r = self.edge(buyer, trader);
        let suspicion = self.beliefs.get(&buyer).map_or(0.0, |b| b.iter().filter(|(p, _)| matches!(p, Prop::Caused { who, .. } if *who == trader)).map(|(_, b)| b.confidence).fold(0.0, f32::max));
        let group_fear = self
            .groups
            .values()
            .filter(|g| g.kind == GroupKind::NeighbourTown && g.member_at(trader, self.now))
            .map(|g| self.confidence(buyer, &Prop::GroupDangerous { group: g.id }).unwrap_or(0.0))
            .fold(0.0, f32::max);
        let short = (self.ledger.balance(self.purse(buyer), Good::Grain) < 4) as i32 as f32;
        0.6 + 0.35 * r.affection + 0.15 * r.familiarity - 0.9 * suspicion - 0.45 * group_fear - 0.3 * r.fear + 0.25 * short
    }

    // ── Choosing what to do ─────────────────────────────────────────────

    pub(crate) fn reconsider(&mut self, id: AgentId) {
        let Some(a) = self.agents.get(&id).cloned() else { return };
        if !a.alive() || a.away || a.kind == AgentKind::Player {
            return;
        }
        // Finish what they were doing.
        let needs = self.needs_now(&a);
        self.finish(&a);
        let a = self.agents[&id].clone();
        if a.travel.is_some() && self.in_hazard(&a).is_none() && self.errand(id).is_none_or(|(p, _, _)| a.travel.as_ref().is_some_and(|t| t.goal == p)) {
            // Still on the way: look again shortly.
            let until = self.now.plus(10 * MINUTE);
            let ag = self.agents.get_mut(&id).unwrap();
            ag.needs = needs;
            ag.intent.until = until;
            self.schedule(until, Due::Reconsider(id));
            return;
        }
        let hour = self.now.hour_of_day();
        let jitter = self.streams.routine.range(-0.05, 0.05);
        let mut scores: Vec<(Activity, f32, LocationId, i64, String)> = Vec::new();
        let at = |h: f32, from: f32, to: f32| if h >= from && h < to { 1.0 } else { 0.0 };
        let market = self.graph.first_of(LocationKind::Market).unwrap_or(a.home);
        let council_pt = self.graph.first_of(LocationKind::Council).unwrap_or(a.home);
        let granary = self.graph.first_of(LocationKind::Granary).unwrap_or(a.home);
        if let Some(h) = self.in_hazard(&a) {
            let away = if dist(self.graph.pos(a.home), h.center) > h.radius * 2.0 { a.home } else { council_pt };
            scores.push((Activity::Flee, 3.0, away, 20 * MINUTE, "immediate danger: fire".into()));
        }
        if let Some((place, until, note)) = self.errand(id) {
            scores.push((Activity::Work, 2.0, place, until.since(self.now).max(MINUTE), note));
        }
        let night = at(hour, 21.5, 24.0) + at(hour, 0.0, 6.0);
        scores.push((Activity::Rest, needs.fatigue * 1.2 + night * 1.4, a.home, if night > 0.0 { 2 * HOUR } else { HOUR }, "tired".into()));
        let meal = at(hour, 7.0, 8.0) + at(hour, 12.0, 13.0) + at(hour, 18.5, 19.5);
        scores.push((Activity::Eat, needs.hunger * 1.4 + meal * 0.5, if at(hour, 12.0, 13.0) > 0.0 { market } else { a.home }, 30 * MINUTE, "hungry".into()));
        let work_hours = at(hour, 8.0, 12.0) + at(hour, 13.0, 17.0);
        if a.kind == AgentKind::Visitor {
            scores.push((Activity::Work, 0.95 * at(hour, 8.5, 17.0), market, HOUR, "trading at the market".into()));
        } else if !a.has(Role::Elder) {
            scores.push((Activity::Work, 0.9 * work_hours * (1.0 - 0.5 * needs.fatigue), a.work, HOUR, format!("{} work", a.role_label())));
        }
        if a.kind == AgentKind::Resident {
            let purse = self.purse(id);
            let short = self.ledger.balance(purse, Good::Grain) < 6 || self.ledger.balance(purse, Good::Firewood) < 3 || self.ledger.balance(purse, Good::Firewood) > 8;
            let traders_here = self.traders_at(market).len();
            let afternoon = at(hour, 15.0, 17.5);
            let want = if short { 0.75 } else { 0.15 } * afternoon * if traders_here > 0 { 1.0 } else { 0.3 };
            scores.push((Activity::Trade, want, market, 45 * MINUTE, if short { "household short of goods".into() } else { "browsing".into() }));
            let evening = at(hour, 19.0, 21.5);
            scores.push((Activity::Socialize, needs.social * 0.8 + evening * 0.45, if self.streams.routine.chance(0.5) { market } else { council_pt }, HOUR, "company".into()));
            // A fire not yet looked into draws the watch and the curious.
            if let Some(fire) = self.fire.event {
                let knows = self.confidence(id, &Prop::FireOccurred { event: fire }).is_some_and(|c| c > 0.6);
                let searched = self.receipts.contains(&format!("investigated:{id}:{}", self.now.day()));
                let curious = if a.has(Role::Guard) { 1.3 } else { 0.25 * (1.0 - a.disposition.authority) };
                if knows && !searched && self.now.since(self.journal_time(fire)) > 30 * MINUTE {
                    scores.push((Activity::Investigate, curious, granary, 20 * MINUTE, "look into the fire".into()));
                }
            }
            if a.has(Role::Councillor) {
                scores.push((Activity::Council, 2.2 * at(hour, self.council_hour as f32 - 0.25, self.council_hour as f32 + 1.0), council_pt, 30 * MINUTE, "council meeting".into()));
            }
            if a.has(Role::Guard) && self.escort_in_force().is_some() {
                let waiting = self.traders_at(market).into_iter().any(|t| !self.escorts.iter().any(|e| e.trader == t));
                scores.push((Activity::Escort, if waiting { 1.5 } else { 0.0 } * at(hour, 8.5, 17.0), market, HOUR, "the escort rule".into()));
            }
        }
        scores.iter_mut().for_each(|s| s.1 += jitter * self.streams.routine.f());
        scores.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0)));
        let (activity, _, place, minutes, note) = scores[0].clone();
        let top: Vec<(Activity, f32)> = scores.iter().take(4).map(|s| (s.0, (s.1 * 100.0).round() / 100.0)).collect();
        let until = self.now.plus(minutes);
        let agent = self.agents.get_mut(&id).unwrap();
        agent.needs = needs;
        agent.intent = Intent { activity, place, since: self.now, until, scores: top, note };
        let intent = agent.intent.clone();
        self.push(Change::Intent { agent: id, intent });
        self.schedule(until, Due::Reconsider(id));
        if self.agents[&id].node != place || dist(self.agents[&id].pos, self.graph.pos(place)) > self.graph.locations[&place].radius {
            self.go(id, place, activity);
        } else {
            self.begin(id);
        }
    }

    fn journal_time(&self, e: EventId) -> SimTime {
        // (The fire's time is kept with it; other events are looked up.)
        match &self.fire.snapshot {
            Some(f) if f.fire == e => f.at,
            _ => self.journal.iter().rev().find(|x| x.id == e).map_or(self.now, |x| x.at),
        }
    }

    pub fn traders_at(&self, place: LocationId) -> Vec<AgentId> {
        let p = self.graph.pos(place);
        let r = self.graph.locations[&place].radius;
        self.visitors.iter().filter_map(|v| self.agents.get(v)).filter(|a| a.active() && a.travel.is_none() && dist(a.pos, p) <= r).map(|a| a.id).collect()
    }

    /// Start walking to `place`, or report it unreachable.
    pub fn go(&mut self, id: AgentId, place: LocationId, then: Activity) {
        let from = self.agents[&id].node;
        match self.graph.route(from, place, self.now) {
            Some(route) => {
                let next = if route.len() > 1 { 1 } else { 0 };
                let a = self.agents.get_mut(&id).unwrap();
                a.travel = Some(Travel { route, next, goal: place, then, started: self.now });
                self.moving.insert(id);
                self.left(id, from);
            }
            None => {
                self.metrics.path_failures += 1;
                self.event(EventKind::Unreachable { goal: place }, vec![id], Some(from), "no open route", None, None);
                let a = self.agents.get_mut(&id).unwrap();
                a.travel = None;
                a.intent.activity = Activity::Idle;
                a.intent.note = format!("couldn't reach {}", self.graph.name(place));
                let until = self.now.plus(10 * MINUTE);
                a.intent.until = until;
                self.schedule(until, Due::Reconsider(id));
            }
        }
    }

    /// Simulated movement: step everyone walking.
    pub(crate) fn walk(&mut self, dt: i64) {
        let speed = self.config.walk_speed * dt as f32 / 1000.0;
        let walkers: Vec<AgentId> = self.moving.iter().copied().collect();
        for id in walkers {
            let Some(a) = self.agents.get(&id) else { continue };
            let Some(t) = &a.travel else {
                self.moving.remove(&id);
                continue;
            };
            if !a.active() {
                continue;
            }
            let node = t.route[t.next];
            let target = self.slot(id, node, t.next + 1 == t.route.len());
            let d = dist(a.pos, target);
            if d <= speed {
                self.agents.get_mut(&id).unwrap().pos = target;
                self.arrived(id, node);
            } else {
                let k = speed / d;
                let a = self.agents.get_mut(&id).unwrap();
                a.pos = [a.pos[0] + (target[0] - a.pos[0]) * k, a.pos[1] + (target[1] - a.pos[1]) * k];
            }
        }
    }

    /// Where a person stands at a place: their own spot round its center,
    /// so a crowd doesn't stack up (waypoints in passing use the center).
    pub fn slot(&self, id: AgentId, node: LocationId, last: bool) -> [f32; 2] {
        let l = &self.graph.locations[&node];
        if !last || l.kind == LocationKind::Junction {
            return l.pos;
        }
        let a = (id.0 as f32 * 2.399_963).rem_euclid(std::f32::consts::TAU);
        let r = (l.radius * 0.6).min(0.9 + (id.0 % 5) as f32 * 0.5);
        [l.pos[0] + a.cos() * r, l.pos[1] + a.sin() * r]
    }

    /// A waypoint reached (simulated, or reported by the engine).
    pub(crate) fn arrived(&mut self, id: AgentId, node: LocationId) {
        let Some(a) = self.agents.get(&id) else { return };
        let Some(t) = a.travel.clone() else { return };
        // Only the waypoint actually being walked to counts.
        if t.route.get(t.next) != Some(&node) {
            return;
        }
        let a = self.agents.get_mut(&id).unwrap();
        a.node = node;
        if t.next + 1 < t.route.len() {
            a.travel.as_mut().unwrap().next += 1;
            return;
        }
        a.travel = None;
        a.intent.since = self.now;
        self.moving.remove(&id);
        self.visits.entry(node).or_default().push((id, self.now, None));
        self.begin(id);
    }

    /// The engine found a segment blocked: invalidate it and go round.
    pub(crate) fn blocked(&mut self, id: AgentId, from: LocationId, to: LocationId) {
        let Some(a) = self.agents.get(&id) else { return };
        let Some(t) = a.travel.clone() else { return };
        self.metrics.path_failures += 1;
        self.graph.block(from, to, self.now.plus(HOUR));
        self.event(EventKind::RouteBlocked { from, to }, vec![id], Some(from), "segment blocked", None, None);
        let at = if t.route.get(t.next) == Some(&to) { from } else { self.agents[&id].node };
        self.agents.get_mut(&id).unwrap().node = at;
        self.agents.get_mut(&id).unwrap().travel = None;
        self.moving.remove(&id);
        self.go(id, t.goal, t.then);
    }

    /// Someone left a place (for "who was here before the fire").
    fn left(&mut self, id: AgentId, place: LocationId) {
        let now = self.now;
        if let Some(v) = self.visits.get_mut(&place) {
            for (who, _, left) in v.iter_mut().rev() {
                if *who == id && left.is_none() {
                    *left = Some(now);
                    break;
                }
            }
            // Keep the last two hours (pruned only when the log grows long).
            if v.len() > 256 {
                v.retain(|(_, _, left)| left.is_none_or(|l| now.since(l) < 2 * HOUR));
            }
        }
    }

    /// The intended activity starts where it happens.
    pub(crate) fn begin(&mut self, id: AgentId) {
        let a = self.agents[&id].clone();
        self.agents.get_mut(&id).unwrap().intent.since = self.now;
        self.log_day(id, a.node, a.intent.activity);
        match a.intent.activity {
            Activity::Trade => self.market_trade(id),
            Activity::Investigate => {
                let _ = self.act(id, Action::Investigate, Source::Routine);
            }
            Activity::Escort => self.start_escort(id),
            Activity::Eat => self.eat(id),
            _ => {}
        }
    }

    /// Note what someone is doing where, for their own account of the day
    /// (today's entries only, the last dozen).
    fn log_day(&mut self, id: AgentId, place: LocationId, activity: Activity) {
        if matches!(activity, Activity::Travel | Activity::Flee | Activity::Away | Activity::Idle) {
            return;
        }
        let now = self.now;
        let log = self.day_log.entry(id).or_default();
        log.retain(|(t, _, _)| t.day() == now.day());
        if log.last().is_some_and(|(_, p, a)| *p == place && *a == activity) {
            return;
        }
        if log.len() >= 12 {
            log.remove(0);
        }
        log.push((now, place, activity));
    }

    /// Effects of the activity that's ending.
    fn finish(&mut self, a: &Agent) {
        let hours = self.now.since(a.intent.since).max(0) as f32 / HOUR as f32;
        let here = a.travel.is_none() && a.node == a.intent.place;
        match a.intent.activity {
            Activity::Work if here && hours > 0.05 => self.work_done(a.id, hours),
            Activity::Escort => {
                let minutes = (hours * 60.0).round() as i64;
                if self.escorts.iter().any(|e| e.guard == a.id) {
                    self.trade.escort_minutes += minutes;
                }
                self.escorts.retain(|e| e.guard != a.id);
            }
            _ => {}
        }
    }

    /// Goods from a completed stretch of work (only if they were there).
    fn work_done(&mut self, id: AgentId, hours: f32) {
        let a = self.agents[&id].clone();
        let purse = self.purse(id);
        let mut legs = Vec::new();
        let n = |rate: f32| (hours * rate).round() as i64;
        let town = self.town_owner();
        for r in &a.roles {
            match r {
                Role::Farmer => {
                    if let Some(t) = town
                        && n(0.6) > 0
                    {
                        legs.push(Leg { from: Owner::World, to: t, good: Good::Grain, qty: n(0.6) });
                    }
                    if n(0.12) > 0 {
                        legs.push(Leg { from: Owner::World, to: purse, good: Good::Grain, qty: n(0.12) });
                    }
                    if n(0.25) > 0 {
                        legs.push(Leg { from: Owner::World, to: purse, good: Good::Coins, qty: n(0.25) });
                    }
                }
                Role::Woodcutter if n(1.0) > 0 => {
                    legs.push(Leg { from: Owner::World, to: purse, good: Good::Firewood, qty: n(1.0) });
                    if n(0.25) > 0 {
                        legs.push(Leg { from: Owner::World, to: purse, good: Good::Coins, qty: n(0.25) });
                    }
                }
                Role::Crafter if n(1.0) > 0 => legs.push(Leg { from: Owner::World, to: purse, good: Good::Coins, qty: n(1.0) }),
                Role::Vendor | Role::Herbalist if n(0.5) > 0 => legs.push(Leg { from: Owner::World, to: purse, good: Good::Coins, qty: n(0.5) }),
                // Paid by the town.
                Role::Guard | Role::GranaryKeeper | Role::Messenger => {
                    let wage = n(if a.has(Role::Messenger) { 0.5 } else { 1.0 });
                    if let Some(t) = town
                        && wage > 0
                        && self.ledger.balance(t, Good::Coins) >= wage
                    {
                        legs.push(Leg { from: t, to: purse, good: Good::Coins, qty: wage });
                    }
                }
                _ => {}
            }
        }
        if legs.is_empty() {
            return;
        }
        let (tx, seq) = (self.ids.tx(), self.ids.seq());
        let key = format!("work:{id}:{}", self.now.0);
        if let Ok(t) = self.ledger.commit(tx, TxKind::Work, legs, key, vec![id], self.now, seq) {
            let t = t.clone();
            self.push(Change::Tx(t));
            self.bump_version(format!("stock:{purse:?}"));
        }
    }

    /// Meals: the evening meal eats a unit of the household's grain (a
    /// day's bread); the others come out of what's already baked.
    pub(crate) fn eat(&mut self, id: AgentId) {
        if self.now.hour_of_day() < 17.0 {
            let a = self.agents.get_mut(&id).unwrap();
            a.needs.hunger = (a.needs.hunger - 0.5).max(0.0);
            return;
        }
        let purse = self.purse(id);
        let (tx, seq) = (self.ids.tx(), self.ids.seq());
        let key = format!("eat:{id}:{}", self.now.0);
        match self.ledger.commit(tx, TxKind::Eat, vec![Leg { from: purse, to: Owner::Consumed, good: Good::Grain, qty: MEAL }], key, vec![id], self.now, seq) {
            Ok(t) => {
                let t = t.clone();
                self.push(Change::Tx(t));
                self.bump_version(format!("stock:{purse:?}"));
                let a = self.agents.get_mut(&id).unwrap();
                a.needs.hunger = (a.needs.hunger - 0.6).max(0.0);
            }
            Err(_) => {
                // Nothing to eat: still hungry, and it's remembered.
                self.episode(id, Topic::Trade, vec![], vec![], vec![], "Went hungry: no grain at home.".into(), 0.4);
            }
        }
    }

    /// The granary keeper hands out the morning rations (and each home
    /// burns a little firewood).
    pub(crate) fn rations(&mut self) {
        self.schedule(self.now.plus(DAY), Due::Rations);
        let Some(town) = self.town_owner() else { return };
        let keeper = self.agents.values().find(|a| a.has(Role::GranaryKeeper) && a.alive()).map(|a| a.id);
        let homes: Vec<_> = self.groups.values().filter(|g| g.kind == GroupKind::Household).map(|g| g.id).collect();
        if homes.is_empty() {
            return;
        }
        // Full rations while the granary holds four days of them; less
        // as it empties (the fire's loss bites here).
        let stock = self.ledger.balance(town, Good::Grain);
        let each = (stock / (homes.len() as i64 * 4)).min(3);
        let mut legs = Vec::new();
        for h in &homes {
            if each > 0 && keeper.is_some() {
                legs.push(Leg { from: town, to: Owner::Group(*h), good: Good::Grain, qty: each });
            }
            let wood = self.ledger.balance(Owner::Group(*h), Good::Firewood).min(2);
            if wood > 0 {
                legs.push(Leg { from: Owner::Group(*h), to: Owner::Consumed, good: Good::Firewood, qty: wood });
            }
        }
        // The Brackwater wagon restocks the traders' carts each morning.
        let traders: Vec<AgentId> = self.agents.values().filter(|a| a.kind == AgentKind::Visitor && a.active()).map(|a| a.id).collect();
        let mut wagon = Vec::new();
        for t in traders {
            for g in [Good::Grain, Good::Firewood] {
                if self.ledger.balance(Owner::Agent(t), g) > 0 && self.ledger.balance(Owner::Agent(t), g) < 30 {
                    wagon.push(Leg { from: Owner::World, to: Owner::Agent(t), good: g, qty: 10 });
                }
            }
        }
        if !wagon.is_empty() {
            let (tx, seq) = (self.ids.tx(), self.ids.seq());
            if let Ok(t) = self.ledger.commit(tx, TxKind::Stock, wagon, format!("wagon:{}", self.now.day()), vec![], self.now, seq) {
                let t = t.clone();
                self.push(Change::Tx(t));
            }
        }
        if legs.is_empty() {
            return;
        }
        let (tx, seq) = (self.ids.tx(), self.ids.seq());
        if let Ok(t) = self.ledger.commit(tx, TxKind::Ration, legs, format!("rations:{}", self.now.day()), keeper.into_iter().collect(), self.now, seq) {
            let t = t.clone();
            self.push(Change::Tx(t));
            for h in homes {
                self.bump_version(format!("stock:{:?}", Owner::Group(h)));
            }
        }
    }

    // ── Market trade and escorts ────────────────────────────────────────

    /// A resident at the market looks for a trader with what the household
    /// lacks.
    fn market_trade(&mut self, id: AgentId) {
        let purse = self.purse(id);
        // Buy what the household is short of, or sell its surplus firewood.
        let (sell, good, qty) = if self.ledger.balance(purse, Good::Grain) < 6 {
            (false, Good::Grain, BUY)
        } else if self.ledger.balance(purse, Good::Firewood) < 3 {
            (false, Good::Firewood, 3)
        } else if self.ledger.balance(purse, Good::Firewood) > 8 {
            (true, Good::Firewood, 3)
        } else {
            return;
        };
        let market = self.agents[&id].node;
        let mut traders: Vec<AgentId> = self
            .traders_at(market)
            .into_iter()
            .filter(|t| if sell { self.ledger.balance(Owner::Agent(*t), Good::Coins) >= qty * (PRICE - 1) } else { self.ledger.balance(Owner::Agent(*t), good) >= qty })
            .collect();
        if traders.is_empty() {
            return;
        }
        traders.sort_by(|a, b| self.willingness(id, *b).total_cmp(&self.willingness(id, *a)).then(a.cmp(b)));
        let trader = traders[0];
        // Can the household pay at all? (Not an attempt if not.)
        if !sell && self.ledger.balance(purse, Good::Coins) < qty * PRICE {
            return;
        }
        self.trade.attempted += 1;
        if self.willingness(id, trader) < 0.35 {
            // Declined on suspicion: counted as a refusal, felt by the trader.
            self.trade.refused += 1;
            let e = self.event(EventKind::TradeRefused { offer: OfferId(0) }, vec![id, trader], Some(market), "declined to deal with them", None, None);
            self.effect(trader, id, Effect::TradeRefused, Cause::Event(e));
            return;
        }
        let offer = if sell {
            // Traders buy firewood a little under what they sell it for.
            self.new_offer(id, trader, (good, qty), (Good::Coins, qty * (PRICE - 1)))
        } else {
            let price = qty * PRICE;
            if self.ledger.balance(purse, Good::Coins) < price {
                return;
            }
            self.new_offer(id, trader, (Good::Coins, price), (good, qty))
        };
        self.settle_offer(offer, Source::Routine);
    }

    pub(crate) fn new_offer(&mut self, from: AgentId, to: AgentId, give: (Good, i64), get: (Good, i64)) -> OfferId {
        let id = self.ids.offer();
        let o = Offer { id, from, to, give, get, at: self.now, expires: self.now.plus(2 * HOUR), status: OfferStatus::Open };
        self.offers.insert(id, o.clone());
        self.push(Change::Offer(o));
        self.event(EventKind::TradeOffered { offer: id }, vec![from, to], Some(self.agents[&from].node), "offered a trade", None, None);
        id
    }

    /// Is this trade blocked by the escort rule right now?
    pub fn needs_escort(&self, a: AgentId, b: AgentId) -> bool {
        let Some(_) = self.escort_in_force() else { return false };
        let trader = [a, b].into_iter().find(|x| self.agents.get(x).is_some_and(|x| x.kind == AgentKind::Visitor));
        let Some(trader) = trader else { return false };
        let resident = if trader == a { b } else { a };
        let place = self.agents[&trader].node;
        let kind = self.graph.locations[&place].kind;
        if !matches!(kind, LocationKind::Market | LocationKind::Granary) {
            return false;
        }
        if self.escorts.iter().any(|e| e.trader == trader && self.agents[&e.guard].active() && self.agents[&e.guard].node == place) {
            return false;
        }
        // Personal exceptions: a guard waves through a trader they know
        // well, or one a resident vouches for.
        let guard_friend = self.agents.values().any(|g| g.has(Role::Guard) && g.active() && g.node == place && self.edge(g.id, trader).affection >= 0.3);
        let vouched = self.edge(resident, trader).affection >= 0.45;
        !(guard_friend || vouched)
    }

    /// Accept an offer: one idempotent transaction checking both people,
    /// proximity, ownership, quantities and balances.
    pub(crate) fn settle_offer(&mut self, offer: OfferId, source: Source) {
        let Some(o) = self.offers.get(&offer).cloned() else { return };
        if !matches!(o.status, OfferStatus::Open | OfferStatus::Delayed) {
            return;
        }
        if self.needs_escort(o.from, o.to) {
            if o.status == OfferStatus::Open {
                self.trade.delayed += 1;
                self.offers.get_mut(&offer).unwrap().status = OfferStatus::Delayed;
                self.event(EventKind::TradeDelayed { offer }, vec![o.from, o.to], Some(self.agents[&o.from].node), "waiting for an escort", None, None);
                self.schedule(self.now.plus(20 * MINUTE), Due::OfferCheck(offer));
            }
            return;
        }
        match self.trade_tx(&o, source) {
            Ok(tx) => {
                self.offers.get_mut(&offer).unwrap().status = OfferStatus::Accepted(tx);
                let o2 = self.offers[&offer].clone();
                self.push(Change::Offer(o2));
                self.trade.completed += 1;
                self.trade.volume += o.give.1 + o.get.1;
                *self.trade.by_day.entry(self.now.day()).or_default() += 1;
                let e = self.event(EventKind::Trade { tx }, vec![o.from, o.to], Some(self.agents[&o.from].node), "traded", None, None);
                self.effect(o.from, o.to, Effect::TradeCompleted, Cause::Tx(tx));
                self.effect(o.to, o.from, Effect::TradeCompleted, Cause::Tx(tx));
                for p in [o.from, o.to] {
                    let other = if p == o.from { o.to } else { o.from };
                    let s = format!("Traded {} {} for {} {} with {}.", o.give.1, o.give.0.name(), o.get.1, o.get.0.name(), self.called(p, other));
                    self.episode(p, Topic::Trade, vec![other], vec![e], vec![], s, 0.3);
                }
                self.fulfil_promises(o.from, o.to, o.give, tx);
                self.fulfil_promises(o.to, o.from, o.get, tx);
            }
            Err(reason) => {
                self.offers.get_mut(&offer).unwrap().status = OfferStatus::Refused;
                self.trade.refused += 1;
                self.event(EventKind::TradeRefused { offer }, vec![o.from, o.to], Some(self.agents[&o.from].node), &reason, None, None);
            }
        }
    }

    fn trade_tx(&mut self, o: &Offer, _source: Source) -> Result<TxId, String> {
        let (a, b) = (&self.agents[&o.from], &self.agents[&o.to]);
        if !a.active() || !b.active() {
            return Err("a party is not here".into());
        }
        if dist(a.pos, b.pos) > 8.0 && a.node != b.node {
            return Err("too far apart".into());
        }
        let (pa, pb) = (self.purse(o.from), self.purse(o.to));
        let legs = vec![Leg { from: pa, to: pb, good: o.give.0, qty: o.give.1 }, Leg { from: pb, to: pa, good: o.get.0, qty: o.get.1 }];
        let (tx, seq) = (self.ids.tx(), self.ids.seq());
        match self.ledger.commit(tx, TxKind::Trade, legs, format!("offer:{}", o.id), vec![o.from, o.to], self.now, seq) {
            Ok(t) => {
                let t = t.clone();
                self.push(Change::Tx(t));
                self.bump_version(format!("stock:{pa:?}"));
                self.bump_version(format!("stock:{pb:?}"));
                Ok(tx)
            }
            Err(TxError::Duplicate) => Err("already settled".into()),
            Err(e) => Err(format!("{e:?}")),
        }
    }

    pub(crate) fn offer_check(&mut self, offer: OfferId) {
        let Some(o) = self.offers.get(&offer).cloned() else { return };
        if o.status != OfferStatus::Delayed {
            return;
        }
        if !self.needs_escort(o.from, o.to) {
            self.settle_offer(offer, Source::Routine);
        } else if self.now.since(o.at) >= HOUR {
            self.offers.get_mut(&offer).unwrap().status = OfferStatus::Refused;
            self.trade.refused += 1;
            self.event(EventKind::TradeRefused { offer }, vec![o.from, o.to], Some(self.agents[&o.from].node), "no escort came: refused under the escort rule", None, None);
        } else {
            self.schedule(self.now.plus(20 * MINUTE), Due::OfferCheck(offer));
        }
    }

    fn start_escort(&mut self, guard: AgentId) {
        let place = self.agents[&guard].node;
        let free = self.traders_at(place).into_iter().find(|t| !self.escorts.iter().any(|e| e.trader == *t));
        if let Some(trader) = free {
            self.escorts.push(Escort { guard, trader, since: self.now });
            let e = self.event(EventKind::Escort, vec![guard, trader], Some(place), "escorting under the escort rule", None, None);
            self.effect(trader, guard, Effect::Escorted, Cause::Event(e));
            // Waiting trades with this trader go ahead.
            let waiting: Vec<OfferId> = self.offers.values().filter(|o| o.status == OfferStatus::Delayed && (o.from == trader || o.to == trader)).map(|o| o.id).collect();
            for o in waiting {
                self.settle_offer(o, Source::Routine);
            }
        }
    }

    // ── Comings and goings ──────────────────────────────────────────────

    pub(crate) fn leave(&mut self, id: AgentId) {
        let Some(a) = self.agents.get_mut(&id) else { return };
        if !a.alive() {
            return;
        }
        a.away = true;
        a.travel = None;
        a.intent.activity = Activity::Away;
        a.intent.note = "visiting elsewhere".into();
        let node = a.node;
        self.moving.remove(&id);
        self.event(EventKind::Departed, vec![id], Some(node), "left town for a while", None, None);
    }

    pub(crate) fn come_back(&mut self, id: AgentId) {
        let arrival = self.graph.first_of(LocationKind::Arrival);
        let Some(a) = self.agents.get_mut(&id) else { return };
        if !a.alive() {
            return;
        }
        a.away = false;
        if let Some(l) = arrival {
            a.node = l;
            a.pos = self.graph.pos(l);
        }
        self.event(EventKind::Returned, vec![id], arrival, "came back to town", None, None);
        self.schedule(self.now, Due::Wake(id));
    }

    /// A visitor leaves for good: open dealings are resolved or suspended.
    pub(crate) fn depart(&mut self, id: AgentId) {
        let Some(a) = self.agents.get_mut(&id) else { return };
        if !a.alive() {
            return;
        }
        a.life = Life::Departed { at: self.now };
        a.travel = None;
        let node = a.node;
        self.moving.remove(&id);
        let e = self.event(EventKind::Departed, vec![id], Some(node), "left the settlement", None, None);
        self.end_dealings(id, e);
    }

    pub(crate) fn attacked(&mut self, attacker: Option<AgentId>, target: AgentId, damage: f32) {
        if !self.agents.contains_key(&target) {
            return;
        }
        let place = self.agents[&target].node;
        let e = self.event(EventKind::Attack { damage }, attacker.into_iter().chain([target]).collect(), Some(place), "struck", None, None);
        if let Some(by) = attacker {
            self.effect(target, by, Effect::Attacked, Cause::Event(e));
            let s = format!("Was struck by {}.", self.called(target, by));
            self.episode(target, Topic::Smalltalk, vec![by], vec![e], vec![], s, 0.8);
        }
    }

    pub(crate) fn died(&mut self, id: AgentId, pos: [f32; 2], by: Option<AgentId>) {
        let Some(a) = self.agents.get_mut(&id) else { return };
        if !a.alive() {
            return;
        }
        a.life = Life::Dead { at: self.now, by };
        a.pos = pos;
        a.travel = None;
        let node = a.node;
        self.moving.remove(&id);
        let e = self.event(EventKind::Death, by.into_iter().chain([id]).collect(), Some(node), "died", None, None);
        self.end_dealings(id, e);
    }

    /// Death or departure: memberships end, offers lapse, promises are
    /// suspended, escorts stop. History stays.
    fn end_dealings(&mut self, id: AgentId, e: EventId) {
        self.bump_version(format!("alive:{id}"));
        self.day_log.remove(&id);
        let now = self.now;
        let groups = self.groups_of(id);
        for g in groups {
            self.summaries.on_leave(id, g);
            for m in self.groups.get_mut(&g).unwrap().members.iter_mut().filter(|m| m.agent == id && m.until.is_none()) {
                m.until = Some(now);
            }
            if let Some(gs) = self.member_of.get_mut(&id) {
                gs.retain(|x| *x != g);
            }
        }
        for o in self.offers.values_mut().filter(|o| (o.from == id || o.to == id) && matches!(o.status, OfferStatus::Open | OfferStatus::Delayed)) {
            o.status = OfferStatus::Expired;
            self.trade.expired += 1;
        }
        let open: Vec<CommitmentId> = self.commitments.values().filter(|c| (c.promiser == id || c.promisee == id) && c.status == CommitmentStatus::Open).map(|c| c.id).collect();
        for c in open {
            let cm = self.commitments.get_mut(&c).unwrap();
            cm.status = CommitmentStatus::Suspended { at: now };
            cm.resolved = Some(e);
            let cm = cm.clone();
            let (p, q) = (cm.promiser, cm.promisee);
            self.push(Change::Commitment(cm));
            self.event(EventKind::PromiseSuspended { commitment: c }, vec![p, q], None, "suspended: a party is gone", Some(e), None);
        }
        self.escorts.retain(|x| x.guard != id && x.trader != id);
    }
}
