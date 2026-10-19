//! The playable village: Ashgrove, six households of four, three councillors
//! and two guards among them, four traders from Brackwater, and the player.
//! Plus synthetic logical populations (households of four) for the headless
//! benchmarks.
//!
//! Families don't share identical dispositions: each person varies round
//! a household tendency. Nobody's eventual view of the fire is set here;
//! only who stands where, who knows whom, and how they weigh things.

use facet::settlement::economy::Good;
use facet::settlement::groups::GroupKind;
use facet::settlement::ids::*;
use facet::settlement::scenario::*;
use facet::settlement::world::{AgentKind, Disposition, LocationKind, Role};

/// Which truth the fire hides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Accident,
    Arson,
    FalseAccusation,
}

impl Case {
    pub fn parse(s: &str) -> Option<Case> {
        match s {
            "accident" => Some(Case::Accident),
            "arson" => Some(Case::Arson),
            "false-accusation" | "false" => Some(Case::FalseAccusation),
            _ => None,
        }
    }
}

// Location indices.
pub const PLAZA: usize = 0;
pub const COUNCIL: usize = 1;
pub const MARKET: usize = 2;
pub const GRANARY: usize = 3;
pub const WORKSHOP: usize = 4;
pub const CAMP: usize = 5;
pub const FIELDS: usize = 6;
pub const WOODLOT: usize = 7;
pub const HOMES: [usize; 6] = [8, 9, 10, 11, 12, 13];
pub const AWAY: usize = 14;
pub const SOUTH: usize = 15;

// Group indices.
pub const TOWN: usize = 6;
pub const COUNCIL_G: usize = 7;
pub const BRACKWATER: usize = 8;
pub const WATCH: usize = 9;

// People (indices into `agents`), for fixtures and tests.
pub const HILDE: usize = 0;
pub const ALDO: usize = 1;
pub const WREN: usize = 2;
pub const CORWIN: usize = 4;
pub const AGNES: usize = 7;
pub const BRAM: usize = 8;
pub const ILSA: usize = 9;
pub const NELL: usize = 11;
pub const ROWAN: usize = 12;
pub const MAUD: usize = 15;
pub const SABINE: usize = 16;
pub const IVO: usize = 18;
pub const EDRIC: usize = 20;
pub const TAMSIN: usize = 24;
pub const OSWIN: usize = 25;
pub const MARTA: usize = 26;
pub const GIDEON: usize = 27;
pub const PLAYER: usize = 28;

/// Where the settlement sits relative to the player's spawn (the world
/// origin): straight ahead (-Z).
pub fn locations() -> Vec<LocationSpec> {
    let l = |name: &str, kind, x: f32, z: f32, radius: f32| LocationSpec { name: name.into(), kind, pos: [x, z], radius };
    vec![
        l("plaza", LocationKind::Junction, 0.0, -30.0, 4.0),
        l("meeting stones", LocationKind::Council, 7.0, -33.0, 5.0),
        l("market", LocationKind::Market, -12.0, -42.0, 7.0),
        l("granary", LocationKind::Granary, -26.0, -52.0, 6.0),
        l("workshop", LocationKind::Workshop, 16.0, -46.0, 6.0),
        l("traders' camp", LocationKind::Arrival, 0.0, -80.0, 7.0),
        l("fields", LocationKind::Fields, -46.0, -72.0, 10.0),
        l("woodlot", LocationKind::Woodlot, 42.0, -72.0, 10.0),
        l("Miller house", LocationKind::Home, -34.0, -34.0, 4.0),
        l("Thatcher house", LocationKind::Home, -22.0, -16.0, 4.0),
        l("Fenwick house", LocationKind::Home, -6.0, -10.0, 4.0),
        l("Ashby house", LocationKind::Home, 12.0, -12.0, 4.0),
        l("Kestrel house", LocationKind::Home, 28.0, -22.0, 4.0),
        l("Holloway house", LocationKind::Home, 34.0, -38.0, 4.0),
        l("away (visiting Brindle)", LocationKind::Away, 0.0, -400.0, 4.0),
        l("south road", LocationKind::Junction, 0.0, -58.0, 4.0),
    ]
}

pub fn edges() -> Vec<(usize, usize)> {
    vec![
        (PLAZA, COUNCIL),
        (PLAZA, MARKET),
        (MARKET, GRANARY),
        (PLAZA, WORKSHOP),
        (PLAZA, SOUTH),
        (SOUTH, CAMP),
        (SOUTH, MARKET),
        (SOUTH, WORKSHOP),
        (GRANARY, FIELDS),
        (SOUTH, FIELDS),
        (WORKSHOP, WOODLOT),
        (SOUTH, WOODLOT),
        (HOMES[0], MARKET),
        (HOMES[0], PLAZA),
        (HOMES[1], PLAZA),
        (HOMES[2], PLAZA),
        (HOMES[3], PLAZA),
        (HOMES[4], PLAZA),
        (HOMES[5], COUNCIL),
        (HOMES[5], WORKSHOP),
        (COUNCIL, WORKSHOP),
    ]
}

fn d(skepticism: f32, authority: f32, outsiders: f32, candor: f32, generalize: f32) -> Disposition {
    Disposition { skepticism, authority, outsiders, candor, generalize }
}

/// The village, with the fire's truth set by `case`.
pub fn village(case: Case, seed: u64) -> ScenarioSpec {
    use Role::*;
    let groups = vec![
        GroupSpec { name: "Miller household".into(), kind: GroupKind::Household },
        GroupSpec { name: "Thatcher household".into(), kind: GroupKind::Household },
        GroupSpec { name: "Fenwick household".into(), kind: GroupKind::Household },
        GroupSpec { name: "Ashby household".into(), kind: GroupKind::Household },
        GroupSpec { name: "Kestrel household".into(), kind: GroupKind::Household },
        GroupSpec { name: "Holloway household".into(), kind: GroupKind::Household },
        GroupSpec { name: "Ashgrove".into(), kind: GroupKind::Town },
        GroupSpec { name: "Ashgrove council".into(), kind: GroupKind::Council },
        GroupSpec { name: "Brackwater".into(), kind: GroupKind::NeighbourTown },
        GroupSpec { name: "the watch".into(), kind: GroupKind::Watch },
    ];
    // (name, household, roles, work, disposition, descriptor)
    #[rustfmt::skip]
    let residents: [(&str, usize, &[Role], usize, Disposition, &str); 24] = [
        ("Hilde Miller", 0, &[GranaryKeeper], GRANARY, d(0.5, 0.5, 0.2, 0.55, 0.3), "a broad woman with flour on her apron"),
        ("Aldo Miller", 0, &[Farmer, Councillor], FIELDS, d(0.45, 0.6, 0.35, 0.7, 0.45), "a weathered farmer in a straw hat"),
        ("Wren Miller", 0, &[Farmer], FIELDS, d(0.4, 0.4, 0.1, 0.9, 0.2), "a lanky young farmhand"),
        ("Berta Miller", 0, &[Elder], HOMES[0], d(0.6, 0.7, 0.5, 0.8, 0.5), "a stooped old woman with a cane"),
        ("Corwin Thatcher", 1, &[Crafter], WORKSHOP, d(0.3, 0.4, 0.8, 0.3, 0.7), "a wiry man with ink-stained hands"),
        ("Mabel Thatcher", 1, &[Farmer], FIELDS, d(0.35, 0.6, 0.6, 0.7, 0.6), "a sturdy farmer with a red kerchief"),
        ("Pip Thatcher", 1, &[Woodcutter], WOODLOT, d(0.5, 0.4, 0.3, 0.8, 0.3), "a freckled woodcutter"),
        ("Agnes Thatcher", 1, &[Vendor], MARKET, d(0.4, 0.5, 0.65, 0.6, 0.6), "a sharp-eyed stallholder"),
        ("Bram Fenwick", 2, &[Guard], PLAZA, d(0.8, 0.6, 0.1, 0.8, 0.15), "a tall guard with a spear"),
        ("Ilsa Fenwick", 2, &[Crafter], WORKSHOP, d(0.85, 0.3, -0.1, 0.85, 0.1), "a careful joiner"),
        ("Tobin Fenwick", 2, &[Farmer], FIELDS, d(0.75, 0.5, 0.0, 0.75, 0.2), "a quiet farmer"),
        ("Nell Fenwick", 2, &[Vendor], MARKET, d(0.7, 0.4, -0.2, 0.85, 0.15), "a cheerful baker at the market"),
        ("Rowan Ashby", 3, &[Crafter, Councillor], WORKSHOP, d(0.5, 0.85, 0.2, 0.65, 0.4), "a grey-bearded carpenter"),
        ("Greta Ashby", 3, &[Farmer], FIELDS, d(0.4, 0.8, 0.3, 0.6, 0.45), "a farmer with a long braid"),
        ("Lio Ashby", 3, &[Woodcutter], WOODLOT, d(0.45, 0.75, 0.25, 0.7, 0.35), "a broad-shouldered woodcutter"),
        ("Maud Ashby", 3, &[Herbalist], FIELDS, d(0.6, 0.7, 0.2, 0.75, 0.3), "a herbalist with a satchel of roots"),
        ("Sabine Kestrel", 4, &[Guard], CAMP, d(0.55, 0.75, 0.45, 0.7, 0.4), "a stern guard with a short sword"),
        ("Doran Kestrel", 4, &[Farmer], FIELDS, d(0.5, 0.5, 0.4, 0.7, 0.4), "a red-faced farmer"),
        ("Ivo Kestrel", 4, &[Crafter], WORKSHOP, d(0.6, 0.45, 0.15, 0.8, 0.25), "a young smith"),
        ("Juna Kestrel", 4, &[Vendor], MARKET, d(0.45, 0.6, 0.35, 0.65, 0.4), "a cook at the market"),
        ("Edric Holloway", 5, &[Elder, Councillor], COUNCIL, d(0.6, 0.5, -0.6, 0.8, 0.1), "a white-haired elder"),
        ("Petra Holloway", 5, &[Farmer], FIELDS, d(0.55, 0.45, -0.4, 0.75, 0.15), "a farmer in a blue smock"),
        ("Finn Holloway", 5, &[Woodcutter], WOODLOT, d(0.5, 0.4, -0.3, 0.8, 0.2), "a cheerful woodcutter"),
        ("Tess Holloway", 5, &[Messenger], COUNCIL, d(0.5, 0.5, -0.2, 0.85, 0.2), "a quick-footed girl who runs messages"),
    ];
    let mut agents = Vec::new();
    for (name, house, roles, work, disposition, descriptor) in residents {
        let mut gs = vec![house, TOWN];
        if roles.contains(&Councillor) {
            gs.push(COUNCIL_G);
        }
        if roles.contains(&Guard) {
            gs.push(WATCH);
        }
        agents.push(AgentSpec {
            name: name.into(),
            kind: AgentKind::Resident,
            descriptor: descriptor.into(),
            household: Some(house),
            home: HOMES[house],
            work,
            roles: roles.to_vec(),
            disposition,
            groups: gs,
            official_of: if roles.contains(&Councillor) { vec![COUNCIL_G] } else { vec![] },
        });
    }
    #[rustfmt::skip]
    let visitors = [
        ("Tamsin Vale", "the grain trader with the red cart", d(0.5, 0.4, 0.2, 0.8, 0.2)),
        ("Oswin Crane", "the lamp-oil seller in a green hood", d(0.4, 0.3, 0.5, 0.3, 0.5)),
        ("Marta Reed", "the firewood trader in a grey shawl", d(0.5, 0.5, 0.2, 0.75, 0.3)),
        ("Gideon Hale", "the cloth merchant with a feathered hat", d(0.55, 0.5, 0.3, 0.7, 0.3)),
    ];
    for (name, descriptor, disposition) in visitors {
        agents.push(AgentSpec { name: name.into(), kind: AgentKind::Visitor, descriptor: descriptor.into(), household: None, home: CAMP, work: MARKET, roles: vec![Role::Trader], disposition, groups: vec![BRACKWATER], official_of: vec![] });
    }
    agents.push(AgentSpec { name: "You".into(), kind: AgentKind::Player, descriptor: "a traveller with a dusty pack".into(), household: None, home: PLAZA, work: PLAZA, roles: vec![], disposition: Disposition::default(), groups: vec![], official_of: vec![] });

    let mut relationships = Vec::new();
    let rel = |from, to, honesty, competence, affection, familiarity| RelSpec { from, to, honesty, competence, affection, familiarity };
    // Household ties.
    for h in 0..6 {
        for a in h * 4..h * 4 + 4 {
            for b in h * 4..h * 4 + 4 {
                if a != b {
                    relationships.push(rel(a, b, 0.82, 0.62, 0.6, 0.95));
                }
            }
        }
    }
    // Workplace contacts (residents sharing a work place, other households).
    for a in 0..24 {
        for b in 0..24 {
            if a != b && agents[a].work == agents[b].work && agents[a].household != agents[b].household {
                relationships.push(rel(a, b, 0.62, 0.6, 0.2, 0.7));
            }
        }
    }
    // Friendships and the council.
    for (a, b, aff) in [(NELL, AGNES, 0.35), (BRAM, SABINE, 0.4), (ALDO, ROWAN, 0.3), (ROWAN, EDRIC, 0.35), (ALDO, EDRIC, 0.25), (CORWIN, 6, 0.2), (ILSA, IVO, 0.3), (HILDE, NELL, 0.3), (WREN, 22, 0.4)] {
        relationships.push(rel(a, b, 0.7, 0.6, aff, 0.8));
        relationships.push(rel(b, a, 0.7, 0.6, aff, 0.8));
    }
    // The traders' established contacts (both directions, not symmetric).
    for (t, r, to_r, to_t) in [(TAMSIN, EDRIC, 0.55, 0.6), (TAMSIN, NELL, 0.35, 0.4), (TAMSIN, HILDE, 0.25, 0.2), (OSWIN, HILDE, 0.15, 0.1), (MARTA, 6, 0.3, 0.3), (MARTA, 22, 0.35, 0.4), (MARTA, 14, 0.25, 0.25), (GIDEON, AGNES, 0.3, 0.2), (GIDEON, 19, 0.25, 0.3)] {
        relationships.push(rel(t, r, 0.65, 0.6, to_r, 0.7));
        relationships.push(rel(r, t, 0.6, 0.6, to_t, 0.6));
    }
    for a in TAMSIN..=GIDEON {
        for b in TAMSIN..=GIDEON {
            if a != b {
                relationships.push(rel(a, b, 0.7, 0.6, 0.3, 0.9));
            }
        }
    }

    let mut stock = vec![(OwnerSpec::Group(TOWN), Good::Grain, 120), (OwnerSpec::Group(TOWN), Good::Coins, 80)];
    for h in 0..6 {
        stock.extend([(OwnerSpec::Group(h), Good::Grain, 8), (OwnerSpec::Group(h), Good::Firewood, 3), (OwnerSpec::Group(h), Good::Coins, 14)]);
    }
    stock.extend([
        (OwnerSpec::Agent(TAMSIN), Good::Grain, 45),
        (OwnerSpec::Agent(TAMSIN), Good::Coins, 10),
        (OwnerSpec::Agent(OSWIN), Good::Coins, 20),
        (OwnerSpec::Agent(OSWIN), Good::Firewood, 6),
        (OwnerSpec::Agent(MARTA), Good::Firewood, 40),
        (OwnerSpec::Agent(MARTA), Good::Coins, 6),
        (OwnerSpec::Agent(GIDEON), Good::Grain, 20),
        (OwnerSpec::Agent(GIDEON), Good::Coins, 30),
        (OwnerSpec::Agent(PLAYER), Good::Coins, 24),
    ]);

    let t = |day, h, m| SimTime::at(day, h, m);
    let errand = |agent, place, from, until, note: &str| Errand { agent, place, from, until, note: note.into() };
    let mut errands = vec![
        errand(TAMSIN, GRANARY, t(2, 11, 35), t(2, 11, 52), "delivering grain to the granary"),
        errand(TAMSIN, MARKET, t(2, 11, 52), t(2, 13, 0), "back at her cart"),
        errand(HILDE, GRANARY, t(2, 10, 30), t(2, 12, 20), "checking the stores"),
        errand(CORWIN, WORKSHOP, t(2, 10, 30), t(2, 12, 30), "a rush job at the bench"),
        errand(ILSA, WORKSHOP, t(2, 10, 30), t(2, 12, 30), "a rush job at the bench"),
        errand(NELL, MARKET, t(2, 11, 0), t(2, 13, 30), "the lunch crowd"),
        errand(BRAM, PLAZA, t(2, 11, 30), t(2, 12, 30), "on watch at the plaza"),
        errand(SABINE, CAMP, t(2, 11, 0), t(2, 12, 30), "watching the camp"),
    ];
    if case == Case::Arson {
        errands.push(errand(OSWIN, GRANARY, t(2, 11, 50), t(2, 12, 5), "selling lamp oil at the granary"));
    }
    if case == Case::FalseAccusation {
        errands.push(errand(CORWIN, MARKET, t(2, 12, 45), t(2, 13, 30), "holding forth at the market"));
    }
    let fixture = match case {
        Case::Accident => Fixture::Accident { actor: HILDE },
        Case::Arson => Fixture::Arson { arsonist: OSWIN },
        Case::FalseAccusation => Fixture::FalseAccusation { actor: HILDE, liar: CORWIN, accused: TAMSIN, after: 60, place: MARKET },
    };
    ScenarioSpec {
        name: format!("ashgrove-{}", fixture.name()),
        seed,
        start: t(1, 7, 0),
        locations: locations(),
        edges: edges(),
        groups,
        agents,
        relationships,
        stock,
        errands,
        trips: vec![Trip { agent: MAUD, leave: t(2, 6, 0), back: t(3, 9, 0) }],
        fire: Some(FireSpec { place: GRANARY, at: t(2, 12, 0), fixture, loss: 0.6, alarm_at: COUNCIL }),
        council_hour: 18,
    }
}

/// A synthetic logical population for benchmarks: `residents` (rounded to
/// households of four) round the same kind of places, plus the four
/// visitors. Same rules, coarse layout: homes on rings round the plaza.
pub fn synthetic(residents: usize, seed: u64) -> ScenarioSpec {
    let mut spec = village(Case::Accident, seed);
    let households = residents.div_ceil(4).max(6);
    let base_locs: Vec<LocationSpec> = spec.locations.iter().take(8).cloned().collect();
    let mut locations = base_locs;
    locations.push(spec.locations[AWAY].clone());
    locations.push(spec.locations[SOUTH].clone());
    let (away, south) = (8, 9);
    let mut edges: Vec<(usize, usize)> = edges().into_iter().filter(|(a, b)| *a < 8 && *b < 8).collect();
    edges.extend([(PLAZA, south), (south, CAMP), (south, MARKET), (south, WORKSHOP), (south, FIELDS), (south, WOODLOT)]);
    // Ring junctions so homes don't all hang off the plaza.
    let rings = 8;
    let mut ring_nodes = Vec::new();
    for k in 0..rings {
        let a = k as f32 / rings as f32 * std::f32::consts::TAU;
        locations.push(LocationSpec { name: format!("lane {k}"), kind: LocationKind::Junction, pos: [a.cos() * 60.0, -40.0 + a.sin() * 60.0], radius: 4.0 });
        let id = locations.len() - 1;
        edges.push((PLAZA, id));
        ring_nodes.push(id);
    }
    let mut groups: Vec<GroupSpec> = (0..households).map(|h| GroupSpec { name: format!("household {h}"), kind: GroupKind::Household }).collect();
    let town = groups.len();
    groups.push(GroupSpec { name: "Ashgrove".into(), kind: GroupKind::Town });
    let council = groups.len();
    groups.push(GroupSpec { name: "Ashgrove council".into(), kind: GroupKind::Council });
    let brack = groups.len();
    groups.push(GroupSpec { name: "Brackwater".into(), kind: GroupKind::NeighbourTown });
    let mut agents = Vec::new();
    let mut s = Stream::new(seed, "synthetic");
    let works = [FIELDS, FIELDS, WORKSHOP, WOODLOT, MARKET, GRANARY];
    for h in 0..households {
        let a = h as f32 * 2.399_963;
        let r = 70.0 + (h / 40) as f32 * 9.0;
        locations.push(LocationSpec { name: format!("home {h}"), kind: LocationKind::Home, pos: [a.cos() * r, -40.0 + a.sin() * r], radius: 4.0 });
        let home = locations.len() - 1;
        edges.push((home, ring_nodes[h % rings]));
        for m in 0..4 {
            let i = h * 4 + m;
            if i >= residents.max(24) {
                break;
            }
            let mut roles = vec![match works[(i + h) % works.len()] {
                FIELDS => Role::Farmer,
                WORKSHOP => Role::Crafter,
                WOODLOT => Role::Woodcutter,
                MARKET => Role::Vendor,
                _ => Role::GranaryKeeper,
            }];
            let mut gs = vec![h, town];
            let councillor = i == 1 || i == 13 || i == 21;
            if councillor {
                roles.push(Role::Councillor);
                gs.push(council);
            }
            if i % 12 == 8 {
                roles = vec![Role::Guard];
            }
            if i == 23 {
                roles = vec![Role::Messenger];
            }
            let work = match roles[0] {
                Role::Farmer => FIELDS,
                Role::Crafter => WORKSHOP,
                Role::Woodcutter => WOODLOT,
                Role::Vendor => MARKET,
                Role::GranaryKeeper => GRANARY,
                _ => PLAZA,
            };
            let disp = d(s.range(0.2, 0.9), s.range(0.2, 0.9), s.range(-0.6, 0.8), s.range(0.3, 0.95), s.range(0.0, 0.7));
            agents.push(AgentSpec { name: format!("resident {i}"), kind: AgentKind::Resident, descriptor: format!("resident {i}"), household: Some(h), home, work, roles, disposition: disp, groups: gs, official_of: if councillor { vec![council] } else { vec![] } });
        }
    }
    let n = agents.len();
    for (i, v) in spec.agents.iter().filter(|a| a.kind == AgentKind::Visitor).enumerate() {
        let mut v = v.clone();
        v.groups = vec![brack];
        let _ = i;
        agents.push(v);
    }
    // The player (for scripted conversation load).
    if let Some(p) = spec.agents.iter().find(|a| a.kind == AgentKind::Player) {
        let mut p = p.clone();
        p.home = PLAZA;
        p.work = PLAZA;
        agents.push(p);
    }
    let mut relationships = Vec::new();
    for h in 0..households {
        for a in h * 4..(h * 4 + 4).min(n) {
            for b in h * 4..(h * 4 + 4).min(n) {
                if a != b {
                    relationships.push(RelSpec { from: a, to: b, honesty: 0.8, competence: 0.6, affection: 0.6, familiarity: 0.95 });
                }
            }
        }
        // A couple of neighbours each.
        for k in 1..=2 {
            let (a, b) = (h * 4, ((h + k) % households) * 4);
            if a < n && b < n {
                relationships.push(RelSpec { from: a, to: b, honesty: 0.65, competence: 0.6, affection: 0.2, familiarity: 0.6 });
                relationships.push(RelSpec { from: b, to: a, honesty: 0.65, competence: 0.6, affection: 0.2, familiarity: 0.6 });
            }
        }
    }
    let visitor0 = n;
    let mut stock = vec![(OwnerSpec::Group(town), Good::Grain, 20 * households as i64), (OwnerSpec::Group(town), Good::Coins, 15 * households as i64)];
    for h in 0..households {
        stock.extend([(OwnerSpec::Group(h), Good::Grain, 8), (OwnerSpec::Group(h), Good::Firewood, 3), (OwnerSpec::Group(h), Good::Coins, 14)]);
    }
    for v in 0..4 {
        stock.push((OwnerSpec::Agent(visitor0 + v), Good::Grain, 10 * households as i64));
        stock.push((OwnerSpec::Agent(visitor0 + v), Good::Firewood, 10 * households as i64));
    }
    let keeper = agents.iter().position(|a| a.roles.contains(&Role::GranaryKeeper)).unwrap_or(0);
    spec.name = format!("synthetic-{n}");
    spec.locations = locations;
    spec.edges = edges;
    spec.groups = groups;
    spec.agents = agents;
    spec.relationships = relationships;
    spec.stock = stock;
    spec.errands = vec![
        Errand { agent: visitor0, place: GRANARY, from: SimTime::at(2, 11, 35), until: SimTime::at(2, 11, 52), note: "delivering grain".into() },
        Errand { agent: keeper, place: GRANARY, from: SimTime::at(2, 10, 30), until: SimTime::at(2, 12, 20), note: "checking the stores".into() },
    ];
    spec.trips = vec![Trip { agent: 3, leave: SimTime::at(1, 9, 0), back: SimTime::at(3, 9, 0) }];
    spec.fire = Some(FireSpec { place: GRANARY, at: SimTime::at(1, 12, 0), fixture: Fixture::Accident { actor: keeper }, loss: 0.6, alarm_at: COUNCIL });
    let _ = away;
    spec
}
