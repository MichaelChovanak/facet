//! Places, the waypoint graph between them, and the people who walk it.
//!
//! The graph is small and hand-laid by the scenario. Each edge is walked by
//! the engine's ground-following `Creature` movement (rendered mode) or by
//! the reducer's own coarse stepping (headless mode). A blocked edge is
//! invalidated for a while and routes go around it; a destination with no
//! open route is reported unreachable, never "arrived".

use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use serde::{Deserialize, Serialize};

use super::ids::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LocationKind {
    Home,
    Granary,
    Market,
    Council,
    Workshop,
    Arrival,
    Fields,
    Woodlot,
    /// A crossing on the waypoint graph.
    Junction,
    /// Off the map (a resident visiting elsewhere): not walkable.
    Away,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Location {
    pub id: LocationId,
    pub name: String,
    pub kind: LocationKind,
    /// Ground position (x, z), meters.
    pub pos: [f32; 2],
    /// How far from `pos` still counts as being here (m).
    pub radius: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub len: f32,
    /// Invalidated (a blocked segment) until then.
    pub blocked_until: Option<SimTime>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Graph {
    pub locations: BTreeMap<LocationId, Location>,
    /// Undirected: stored once per pair as (lo, hi).
    #[serde(with = "crate::settlement::ids::pairs")]
    pub edges: BTreeMap<(LocationId, LocationId), Edge>,
    /// Neighbours of each place (both directions).
    pub adj: BTreeMap<LocationId, Vec<LocationId>>,
    /// Latest time any segment stays invalidated (routes are cached while
    /// none is).
    #[serde(default)]
    pub blocked_until: Option<SimTime>,
    #[serde(skip)]
    cache: RouteCache,
}

/// Shortest routes already found (valid while no segment is blocked).
#[derive(Default)]
struct RouteCache(std::sync::Mutex<BTreeMap<(LocationId, LocationId), Option<Vec<LocationId>>>>);

impl Clone for RouteCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}
impl PartialEq for RouteCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl std::fmt::Debug for RouteCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RouteCache")
    }
}

pub fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn key(a: LocationId, b: LocationId) -> (LocationId, LocationId) {
    if a < b { (a, b) } else { (b, a) }
}

#[derive(PartialEq)]
struct Visit(f32, LocationId);
impl Eq for Visit {}
impl PartialOrd for Visit {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Visit {
    // Min-heap on distance; ties broken by id for determinism.
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        o.0.total_cmp(&self.0).then_with(|| o.1.cmp(&self.1))
    }
}

impl Graph {
    pub fn add(&mut self, loc: Location) {
        self.locations.insert(loc.id, loc);
    }

    pub fn connect(&mut self, a: LocationId, b: LocationId) {
        let len = dist(self.locations[&a].pos, self.locations[&b].pos);
        if self.edges.insert(key(a, b), Edge { len, blocked_until: None }).is_none() {
            self.adj.entry(a).or_default().push(b);
            self.adj.entry(b).or_default().push(a);
        }
    }

    pub fn pos(&self, l: LocationId) -> [f32; 2] {
        self.locations[&l].pos
    }

    pub fn name(&self, l: LocationId) -> &str {
        self.locations.get(&l).map_or("somewhere", |l| l.name.as_str())
    }

    pub fn first_of(&self, kind: LocationKind) -> Option<LocationId> {
        self.locations.values().find(|l| l.kind == kind).map(|l| l.id)
    }

    pub fn open(&self, a: LocationId, b: LocationId, now: SimTime) -> bool {
        self.edges.get(&key(a, b)).is_some_and(|e| e.blocked_until.is_none_or(|t| t <= now))
    }

    /// Invalidate the segment a..b until `until`.
    pub fn block(&mut self, a: LocationId, b: LocationId, until: SimTime) {
        if let Some(e) = self.edges.get_mut(&key(a, b)) {
            e.blocked_until = Some(until);
            self.blocked_until = Some(self.blocked_until.map_or(until, |t| t.max(until)));
            self.cache.0.lock().unwrap().clear();
        }
    }

    fn neighbours(&self, l: LocationId) -> impl Iterator<Item = (LocationId, &Edge)> + '_ {
        self.adj.get(&l).into_iter().flatten().map(move |n| (*n, &self.edges[&key(l, *n)]))
    }

    /// Shortest open route `from`..=`to` (both included), or None when the
    /// destination can't be reached.
    pub fn route(&self, from: LocationId, to: LocationId, now: SimTime) -> Option<Vec<LocationId>> {
        let cacheable = self.blocked_until.is_none_or(|t| t <= now);
        if cacheable && let Some(r) = self.cache.0.lock().unwrap().get(&(from, to)) {
            return r.clone();
        }
        let r = self.search(from, to, now);
        if cacheable {
            self.cache.0.lock().unwrap().insert((from, to), r.clone());
        }
        r
    }

    fn search(&self, from: LocationId, to: LocationId, now: SimTime) -> Option<Vec<LocationId>> {
        if from == to {
            return Some(vec![from]);
        }
        let walkable = |l: LocationId| self.locations.get(&l).is_some_and(|l| l.kind != LocationKind::Away);
        if !walkable(from) || !walkable(to) {
            return None;
        }
        let mut best: BTreeMap<LocationId, (f32, Option<LocationId>)> = BTreeMap::new();
        let mut done = BTreeSet::new();
        let mut heap = BinaryHeap::new();
        best.insert(from, (0.0, None));
        heap.push(Visit(0.0, from));
        while let Some(Visit(d, l)) = heap.pop() {
            if !done.insert(l) {
                continue;
            }
            if l == to {
                break;
            }
            for (n, e) in self.neighbours(l) {
                if !walkable(n) || e.blocked_until.is_some_and(|t| t > now) {
                    continue;
                }
                let nd = d + e.len;
                if best.get(&n).is_none_or(|(bd, _)| nd < *bd) {
                    best.insert(n, (nd, Some(l)));
                    heap.push(Visit(nd, n));
                }
            }
        }
        best.get(&to)?;
        let mut path = vec![to];
        let mut at = to;
        while let Some((_, Some(prev))) = best.get(&at) {
            path.push(*prev);
            at = *prev;
        }
        path.reverse();
        Some(path)
    }

    /// The location whose area contains `p`, if any (nearest first).
    pub fn at_pos(&self, p: [f32; 2]) -> Option<LocationId> {
        self.locations
            .values()
            .filter(|l| l.kind != LocationKind::Away && dist(l.pos, p) <= l.radius)
            .min_by(|a, b| dist(a.pos, p).total_cmp(&dist(b.pos, p)).then(a.id.cmp(&b.id)))
            .map(|l| l.id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AgentKind {
    Resident,
    Visitor,
    Player,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Role {
    Councillor,
    Guard,
    GranaryKeeper,
    Farmer,
    Woodcutter,
    Crafter,
    Vendor,
    Herbalist,
    Elder,
    Messenger,
    Trader,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Councillor => "councillor",
            Role::Guard => "guard",
            Role::GranaryKeeper => "granary keeper",
            Role::Farmer => "farmer",
            Role::Woodcutter => "woodcutter",
            Role::Crafter => "crafter",
            Role::Vendor => "market vendor",
            Role::Herbalist => "herbalist",
            Role::Elder => "elder",
            Role::Messenger => "messenger",
            Role::Trader => "trader",
        }
    }
}

/// Seeded attitudes. All in 0..1 except `outsiders` (-1 welcoming .. 1
/// distrustful). These are game-mechanic weights, not psychology.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Disposition {
    /// How much hearsay is discounted against direct evidence.
    pub skepticism: f32,
    /// Deference to officials: public conformity, obeying rules.
    pub authority: f32,
    pub outsiders: f32,
    /// Says what they believe (low: conceals, may lie when motivated).
    pub candor: f32,
    /// Readiness to generalize from one member to a group.
    pub generalize: f32,
}

impl Default for Disposition {
    fn default() -> Self {
        Self { skepticism: 0.5, authority: 0.5, outsiders: 0.0, candor: 0.7, generalize: 0.3 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Life {
    Alive,
    /// A tombstone: history stays, the person no longer acts.
    Dead { at: SimTime, by: Option<AgentId> },
    /// Left the settlement (a visitor going home).
    Departed { at: SimTime },
}

/// 0 satisfied .. 1 urgent. Integrated over simulation time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Needs {
    pub hunger: f32,
    pub fatigue: f32,
    pub social: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Activity {
    Rest,
    Eat,
    Work,
    Travel,
    Trade,
    Socialize,
    /// Immediate danger: the engine's flee runs the body.
    Flee,
    Investigate,
    Council,
    Escort,
    Away,
    Idle,
}

impl Activity {
    pub fn name(self) -> &'static str {
        match self {
            Activity::Rest => "resting",
            Activity::Eat => "eating",
            Activity::Work => "working",
            Activity::Travel => "travelling",
            Activity::Trade => "trading",
            Activity::Socialize => "socializing",
            Activity::Flee => "fleeing danger",
            Activity::Investigate => "investigating",
            Activity::Council => "at the council",
            Activity::Escort => "escorting a trader",
            Activity::Away => "away from town",
            Activity::Idle => "idle",
        }
    }
}

/// What a person is doing and why (the utility inputs that chose it).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Intent {
    pub activity: Activity,
    /// Where it happens.
    pub place: LocationId,
    pub since: SimTime,
    /// Reconsider then.
    pub until: SimTime,
    /// Top utility scores when chosen: (activity, score), best first.
    pub scores: Vec<(Activity, f32)>,
    pub note: String,
}

/// Walking a route: `route[next]` is the waypoint being walked to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Travel {
    pub route: Vec<LocationId>,
    pub next: usize,
    pub goal: LocationId,
    /// The activity waiting at the goal.
    pub then: Activity,
    pub started: SimTime,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    pub id: AgentId,
    pub name: String,
    pub kind: AgentKind,
    /// How a stranger would describe them ("the trader with the red cart").
    pub descriptor: String,
    pub household: Option<GroupId>,
    pub home: LocationId,
    pub work: LocationId,
    pub roles: Vec<Role>,
    pub disposition: Disposition,
    pub life: Life,
    pub needs: Needs,
    /// Last waypoint reached, and the ground position (x, z).
    pub node: LocationId,
    pub pos: [f32; 2],
    pub travel: Option<Travel>,
    pub intent: Intent,
    pub last_contact: Option<SimTime>,
    /// Off the map (no body, no perception, no contacts).
    pub away: bool,
}

impl Agent {
    pub fn alive(&self) -> bool {
        matches!(self.life, Life::Alive)
    }
    /// Present in the settlement and able to act.
    pub fn active(&self) -> bool {
        self.alive() && !self.away
    }
    pub fn has(&self, r: Role) -> bool {
        self.roles.contains(&r)
    }
    pub fn role_label(&self) -> String {
        self.roles.iter().map(|r| r.name()).collect::<Vec<_>>().join(", ")
    }
}

/// A uniform grid over agent positions: perception and contacts look at
/// nearby cells instead of every pair of people.
#[derive(Clone, Debug, Default)]
pub struct Buckets {
    pub cell: f32,
    cells: BTreeMap<(i32, i32), Vec<AgentId>>,
}

impl Buckets {
    pub fn build<'a>(cell: f32, agents: impl Iterator<Item = &'a Agent>) -> Self {
        let mut b = Buckets { cell, cells: BTreeMap::new() };
        for a in agents.filter(|a| a.active()) {
            b.cells.entry(b.key(a.pos)).or_default().push(a.id);
        }
        b
    }
    /// From positions as they were at some moment (a snapshot).
    pub fn from_points(cell: f32, points: impl Iterator<Item = (AgentId, [f32; 2])>) -> Self {
        let mut b = Buckets { cell, cells: BTreeMap::new() };
        for (id, p) in points {
            b.cells.entry(b.key(p)).or_default().push(id);
        }
        b
    }

    fn key(&self, p: [f32; 2]) -> (i32, i32) {
        ((p[0] / self.cell).floor() as i32, (p[1] / self.cell).floor() as i32)
    }
    /// Everyone in cells overlapping the square of half-size `r` round `p`
    /// (callers check the exact distance).
    pub fn near(&self, p: [f32; 2], r: f32) -> Vec<AgentId> {
        let (x0, z0) = self.key([p[0] - r, p[1] - r]);
        let (x1, z1) = self.key([p[0] + r, p[1] + r]);
        let mut out = Vec::new();
        for x in x0..=x1 {
            for z in z0..=z1 {
                if let Some(v) = self.cells.get(&(x, z)) {
                    out.extend_from_slice(v);
                }
            }
        }
        out.sort();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loc(id: u32, x: f32, z: f32) -> Location {
        Location { id: LocationId(id), name: format!("l{id}"), kind: LocationKind::Junction, pos: [x, z], radius: 2.0 }
    }

    #[test]
    fn routes_go_round_a_blocked_segment_or_report_unreachable() {
        let mut g = Graph::default();
        for (i, x, z) in [(1, 0.0, 0.0), (2, 10.0, 0.0), (3, 20.0, 0.0), (4, 10.0, 10.0)] {
            g.add(loc(i, x, z));
        }
        let l = LocationId;
        g.connect(l(1), l(2));
        g.connect(l(2), l(3));
        g.connect(l(1), l(4));
        g.connect(l(4), l(3));
        let now = SimTime(0);
        assert_eq!(g.route(l(1), l(3), now), Some(vec![l(1), l(2), l(3)]));
        g.block(l(2), l(3), SimTime(1000));
        assert_eq!(g.route(l(1), l(3), now), Some(vec![l(1), l(4), l(3)]));
        g.block(l(4), l(3), SimTime(1000));
        assert_eq!(g.route(l(1), l(3), now), None, "no open route: unreachable");
        // The invalidation expires.
        assert!(g.route(l(1), l(3), SimTime(1000)).is_some());
    }
}
