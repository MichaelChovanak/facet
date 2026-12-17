//! Flora (`docs/design/ecosystem/systems/flora.md`): every plant on the
//! Living map, stepped once a Year.
//!
//! - The Forms are archetypes (D16): Grass, Flower, Bush, Tree, Vine.
//!   Flowers, Bushes, Trees and Vines are [`Plant`]s, at most one rooted per
//!   Column (R2); grass is a Sward per Column, kept as per-Column arrays (R3).
//!   A Vine climbs the tallest Tree next to it (R29).
//! - The canopy is four strata per Column, each the sum over the crowns in
//!   it of −ln(1 − density), so the Light let through is e^−sum and a
//!   plant's own crown can be taken out exactly (R6).
//! - [`Flora::year`] runs flora R23's order: measure (vigor from Light,
//!   Water, Soil, Warmth), grow, die, fire, seed, then rebuild the canopy,
//!   write Litter, Cover and Shade into the Ground and fill the Patches.
//!   The caller runs the Ground's own Year after it.
//! - Species bookkeeping (counts every Year; centres and splits every
//!   `species_check` Years while evolving) uses `genome`.
//! - A mate (genome R4) is found by up to `MATE_TRIES` random picks among
//!   the plants of nearby `mate_range` buckets; if none is of the mother's
//!   Species and in range, she selfs. Each mother picks one mate a Year.
//!
//! Everything is single-threaded and draws from one seeded generator in a
//! fixed order, so the same seed and tuning give the same plants.

use crate::genome::{self, Book, Dial, PLANT_DIALS, PlantGenome};
use crate::ground::{Ground, Kind, Stack};
use crate::rng::Rng;
use crate::tuning::{FormRow, Tuning};

/// The five Forms, the archetypes Species evolve from (flora R1, D16).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Form {
    Grass = 0,
    Flower,
    Bush,
    Tree,
    Vine,
}

pub const FORMS: usize = 5;

impl Form {
    pub const ALL: [Form; FORMS] = [Form::Grass, Form::Flower, Form::Bush, Form::Tree, Form::Vine];

    pub fn from_u8(v: u8) -> Form {
        Self::ALL.get(v as usize).copied().unwrap_or(Form::Grass)
    }

    pub fn name(self) -> &'static str {
        match self {
            Form::Grass => "Grass",
            Form::Flower => "Flower",
            Form::Bush => "Bush",
            Form::Tree => "Tree",
            Form::Vine => "Vine",
        }
    }

    /// The word that ends its Species' names (genome R10).
    pub fn word(self) -> &'static str {
        match self {
            Form::Grass => "grass",
            Form::Flower => "flower",
            Form::Bush => "bush",
            Form::Tree => "tree",
            Form::Vine => "vine",
        }
    }

    /// A single rooted Plant (every Form but Grass, which is a Sward).
    pub fn single(self) -> bool {
        self != Form::Grass
    }
}

/// No Species / no plant.
pub const NONE: u32 = u32::MAX;

/// The factors of a plant's vigor (flora R5), in this order.
pub const FACTORS: [&str; 4] = ["Light", "Water", "Soil", "Warmth"];

/// One shrub or tree (flora R4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plant {
    /// Unique for the run, never reused (seeds its drawn shape).
    pub id: u64,
    pub form: Form,
    pub col: u32,
    pub species: u32,
    pub dials: PlantGenome,
    pub age: f32,
    pub height: f32,
    /// Years in a row under `hard_vigor`.
    pub hard: u16,
    pub vigor: f32,
    pub factors: [f32; 4],
    /// Share of its leaf grazed this Year (flora R24).
    pub grazed: f32,
}

/// What other systems read of a Column's plants (flora R25).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Patch {
    /// Leaf (kg) of each Form over the Column at or under `graze_height`.
    pub leaf_low: [f32; FORMS],
    /// Leaf (kg) of each Form above `graze_height`.
    pub leaf_high: [f32; FORMS],
    /// Wood (kg) of the woody Plant rooted here.
    pub wood: f32,
    /// Height of the tallest crown over the Column (m), 0 with none.
    pub canopy: f32,
    /// The Species with the most leaf over the Column, or `NONE`.
    pub species: u32,
}

/// A plant's needs and looks from its Form's row and its Dials (genome:
/// Plant Dials).
#[derive(Clone, Copy, Debug)]
pub struct Traits {
    pub max_height: f32,
    pub mature: f32,
    pub light_need: f32,
    pub water_need: f32,
    pub warmth_width: f32,
    pub growth: f32,
    pub seed_mult: f32,
    pub range_mult: f32,
    pub reserve: f32,
    pub density: f32,
}

pub fn traits(row: &FormRow, d: &PlantGenome, t: &Tuning) -> Traits {
    let g = &t.greening.genome;
    let (st, leaf, wax, seed) = (d[Dial::Stature as usize], d[Dial::Leaf as usize], d[Dial::Wax as usize], d[Dial::Seed as usize]);
    let size = g.stature_min + st * (1.0 - g.stature_min) * 2.0;
    Traits {
        max_height: row.max_height * size,
        mature: row.mature_years * size,
        light_need: (row.light_need * (1.0 - g.leaf_shade * leaf)).max(1e-3),
        water_need: (row.water_need * (1.0 + g.stature_water * st + g.leaf_water * leaf) * (1.0 - g.wax_water * wax)).max(1e-3),
        warmth_width: (row.warmth_width * (1.0 + g.leaf_warmth * (0.5 - leaf))).max(0.1),
        growth: row.growth * (1.0 - g.wax_growth * wax),
        seed_mult: (1.0 + g.seed_count_spread * (0.5 - seed) * 2.0).max(0.0),
        range_mult: 1.5 - seed,
        reserve: g.seed_reserve * seed,
        density: (row.crown_density * (0.5 + leaf)).clamp(0.0, 0.95),
    }
}

/// The stratum (0..4) a crown or plant of this height is in (flora R6).
pub fn stratum(t: &Tuning, height: f32) -> usize {
    t.greening.flora.strata.iter().take_while(|s| height >= **s).count()
}

/// Can a plant root in this Column (flora R8)?
pub fn habitable(g: &Ground, c: usize) -> bool {
    !g.water_kind[c].is_water() && g.stack[c].top() != Kind::Snow
}

/// The Soil factor (flora R8) for a plant with these needs.
pub fn soil_factor(g: &Ground, c: usize, row: &FormRow, t: &Tuning) -> f32 {
    let depth = row.root_depth.max(1e-3);
    let (mut filled, mut fert) = (0.0f32, 0.0f32);
    for (k, th) in g.stack[c].layers().rev() {
        if filled >= depth {
            break;
        }
        if k == Kind::Snow {
            continue;
        }
        if k == Kind::Bedrock {
            // Its weathered top (decision D15): a little poor soil.
            let f = &t.greening.flora;
            let take = f.rock_soil.min(depth - filled);
            if take > 0.0 {
                filled += take;
                fert += take * f.rock_fertility;
            }
            break;
        }
        let take = th.min(depth - filled);
        filled += take;
        fert += take * t.shaping.layers.get(k).fertility;
    }
    if filled <= 0.0 {
        return 0.0;
    }
    let fert = fert / filled;
    (filled / depth).min(1.0) * (fert / row.fertility_need.max(1e-3)).min(1.0)
}

/// The water a plant finds at Column `c`: its Moisture, or the rain it
/// drinks as it falls, whichever is more (flora R7, decision D15).
pub fn wetness(g: &Ground, c: usize, t: &Tuning) -> f32 {
    let rain = t.greening.flora.rain_water * g.rain[c] / t.shaping.rain_mean.max(1e-6);
    g.moisture[c].max(rain)
}

/// A Plant's crown radius (flora R4); a Vine's stays a small disc at its
/// root however high it climbs (R29).
pub fn crown_radius(row: &FormRow, p: &Plant) -> f32 {
    let h = if p.form == Form::Vine { p.height.min(row.max_height) } else { p.height };
    row.crown_ratio * h
}

pub fn warmth_factor(warmth: f32, row: &FormRow, tr: &Traits) -> f32 {
    let x = (warmth - row.warmth_opt) / tr.warmth_width;
    (-x * x).exp()
}

/// Leaf mass (kg) a crown or full Sward puts over one Column.
fn leaf_per_column(row: &FormRow, cell: f32) -> f32 {
    row.leaf_mass * cell * cell
}

/// Up to this many random picks look for a mate (module docs).
const MATE_TRIES: usize = 8;

/// The parts of a Year, as `phase_seconds` times them.
pub const PHASES: [&str; 6] = ["measure", "grow, die, fire", "seed", "canopy", "Litter", "Species"];

/// One Year's events, for reports.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct YearStats {
    pub sprouts: u32,
    pub deaths: u32,
    pub fires: u32,
    pub burned: u32,
    pub splits: u32,
    /// Seeds thrown.
    pub seeds: u32,
}

/// Every plant on the Living map.
#[derive(Clone)]
pub struct Flora {
    pub seed: u32,
    /// Years run.
    pub year: u32,
    /// Mutation and splitting on (the Greening) or off (the Present).
    pub evolve: bool,
    pub plants: Vec<Plant>,
    pub next_id: u64,
    pub sward_species: Vec<u32>,
    pub sward_dials: Vec<PlantGenome>,
    pub sward_cover: Vec<f32>,
    pub sward_vigor: Vec<f32>,
    pub book: Book,
    pub patches: Vec<Patch>,
    /// Members of each Species (by id) as of the last Year.
    pub members: Vec<u32>,
    pub last: YearStats,
    /// Wall time (s) of each part of the Years run so far, in `PHASES` order.
    pub phase_seconds: [f32; 6],
    /// Per Column: the canopy's −ln transmission per stratum.
    strata: Vec<[f32; 4]>,
    /// Per Column: summed water need of everything over it.
    demand: Vec<f32>,
    /// Per Column: the index of the Plant rooted there, or `NONE`.
    root: Vec<u32>,
    /// Per Column: Litter to drop this Year (m).
    litter: Vec<f32>,
    /// Per Column: `habitable`, as of the start of this Year.
    land: Vec<bool>,
    rng: Rng,
}

impl Flora {
    /// A bare map (no plants yet).
    pub fn new(g: &Ground, seed: u32) -> Self {
        let len = g.len();
        Self {
            seed,
            year: 0,
            evolve: true,
            plants: Vec::new(),
            next_id: 0,
            sward_species: vec![NONE; len],
            sward_dials: vec![[0.5; PLANT_DIALS]; len],
            sward_cover: vec![0.0; len],
            sward_vigor: vec![0.0; len],
            book: Book::default(),
            patches: vec![Patch::default(); len],
            members: Vec::new(),
            last: YearStats::default(),
            phase_seconds: [0.0; 6],
            strata: vec![[0.0; 4]; len],
            demand: vec![0.0; len],
            root: vec![NONE; len],
            litter: vec![0.0; len],
            land: (0..len).map(|c| habitable(g, c)).collect(),
            rng: Rng::stream(seed, 0x666c_6f72_6100_0000),
        }
    }

    /// The Plant rooted in Column `c`.
    pub fn plant_at(&self, c: usize) -> Option<&Plant> {
        self.root.get(c).filter(|i| **i != NONE).map(|i| &self.plants[*i as usize])
    }

    /// Flora R22 (D14): the founders on a bare map, then the canopy. Each
    /// authored variant of each Form is its own founder Species, and its
    /// founders carry its Dial vector plus a spread up to `founder_spread`.
    pub fn found(&mut self, g: &mut Ground, t: &Tuning) {
        let f = &t.greening.flora;
        for form in Form::ALL {
            let row = *t.greening.form(form);
            for variant in t.greening.variants(form) {
                let species = self.book.add(self.seed, form as u8, form.word(), None, self.year, variant.to_vec());
                for _ in 0..f.founders_per_variant {
                    let dials: PlantGenome = std::array::from_fn(|i| (variant[i] + self.rng.range(-f.founder_spread, f.founder_spread)).clamp(0.0, 1.0));
                    let tr = traits(&row, &dials, t);
                    for _ in 0..f.founder_tries.max(1) {
                        let c = self.rng.below(g.len());
                        if !habitable(g, c) || (form.single() && self.root[c] != NONE) || (!form.single() && self.sward_species[c] != NONE) {
                            continue;
                        }
                        let v = self.seedling_vigor(g, c, form, &row, &tr, t).0;
                        if v >= f.founder_vigor {
                            self.sprout(c, form, species, dials, v, t);
                            break;
                        }
                    }
                }
            }
        }
        self.canopy(g, t);
        self.count();
    }

    fn sprout(&mut self, c: usize, form: Form, species: u32, dials: PlantGenome, v: f32, t: &Tuning) {
        if form.single() {
            self.root[c] = self.plants.len() as u32;
            self.plants.push(Plant { id: self.next_id, form, col: c as u32, species, dials, age: 0.0, height: t.greening.flora.sprout_height, hard: 0, vigor: v, factors: [v; 4], grazed: 0.0 });
            self.next_id += 1;
        } else {
            self.sward_species[c] = species;
            self.sward_dials[c] = dials;
            self.sward_cover[c] = t.greening.flora.grass_start;
            self.sward_vigor[c] = v;
        }
    }

    /// Light reaching the ground stratum of Column `c` (0..1 of base Light).
    fn ground_light(&self, g: &Ground, c: usize) -> f32 {
        let s = &self.strata[c];
        g.light[c] * (-(s[1] + s[2] + s[3]) - 0.5 * s[0]).exp()
    }

    fn water_at(&self, g: &Ground, c: usize, need: f32, supply: f32, t: &Tuning) -> f32 {
        let share = (supply / self.demand[c].max(1e-6)).min(1.0);
        (wetness(g, c, t) / need * share).min(1.0)
    }

    /// The vigor (and factors) a seedling of `form` would have in Column `c`,
    /// with its seed's reserve (flora R18, R22).
    pub fn seedling_vigor(&self, g: &Ground, c: usize, form: Form, row: &FormRow, tr: &Traits, t: &Tuning) -> (f32, [f32; 4]) {
        if !habitable(g, c) {
            return (0.0, [0.0; 4]);
        }
        let light = (self.ground_light(g, c) / tr.light_need + if form.single() { tr.reserve } else { 0.0 }).min(1.0);
        let water = self.water_at(g, c, tr.water_need, t.greening.flora.water_supply, t);
        let soil = (soil_factor(g, c, row, t) + if form.single() { tr.reserve } else { 0.0 }).min(1.0);
        let warmth = warmth_factor(g.warmth[c], row, tr);
        let f = [light, water, soil, warmth];
        (f.iter().copied().fold(1.0, f32::min), f)
    }

    /// The Columns under a crown of `radius` m rooted at `c` (always `c`).
    fn crown(g: &Ground, c: usize, radius: f32, mut f: impl FnMut(usize)) {
        let r = radius / g.cell;
        let k = r.floor() as isize;
        let (x, z) = g.xz(c);
        for dz in -k..=k {
            for dx in -k..=k {
                if (dx * dx + dz * dz) as f32 > r * r && (dx, dz) != (0, 0) {
                    continue;
                }
                let (nx, nz) = (x as isize + dx, z as isize + dz);
                if nx < 0 || nz < 0 || nx >= g.n as isize || nz >= g.n as isize {
                    continue;
                }
                f(nx as usize + nz as usize * g.n);
            }
        }
    }

    /// Leaf Litter of every living plant onto the Columns under it (flora R13).
    fn leaf_litter(&mut self, g: &Ground, t: &Tuning) {
        let f = &t.greening.flora;
        for p in &self.plants {
            let row = t.greening.form(p.form);
            let litter = &mut self.litter;
            Self::crown(g, p.col as usize, crown_radius(row, p), |c| litter[c] += f.leaf_litter);
        }
        for c in 0..g.len() {
            if self.sward_species[c] != NONE {
                self.litter[c] += f.leaf_litter * self.sward_cover[c];
            }
        }
    }

    /// Rebuild what is derived from the plants (the canopy, Cover, Shade,
    /// Patches and Species counts), after loading them.
    pub fn refresh(&mut self, g: &mut Ground, t: &Tuning) {
        self.root.iter_mut().for_each(|r| *r = NONE);
        for (i, p) in self.plants.iter().enumerate() {
            self.root[p.col as usize] = i as u32;
        }
        self.canopy(g, t);
        self.count();
    }

    /// Rebuild the strata, water demand and Patches, and the Ground's Cover
    /// and Shade (flora R6, R7, R14, R15, R25).
    fn canopy(&mut self, g: &mut Ground, t: &Tuning) {
        let f = &t.greening.flora;
        let gr = &t.greening;
        self.strata.fill([0.0; 4]);
        self.demand.iter_mut().for_each(|d| *d = 0.0);
        let mut best = vec![0.0f32; g.len()];
        for p in &mut self.patches {
            *p = Patch { species: NONE, ..Patch::default() };
        }
        let cell = g.cell;
        for p in &self.plants {
            let row = gr.form(p.form);
            let tr = traits(row, &p.dials, t);
            let s = stratum(t, p.height);
            let o = -(1.0 - tr.density).ln();
            let leaf = leaf_per_column(row, cell) * (1.0 - p.grazed).max(0.0);
            let low = p.height <= f.graze_height;
            let (strata, demand, patches) = (&mut self.strata, &mut self.demand, &mut self.patches);
            Self::crown(g, p.col as usize, crown_radius(row, p), |c| {
                strata[c][s] += o;
                demand[c] += tr.water_need;
                let pa = &mut patches[c];
                if low { pa.leaf_low[p.form as usize] += leaf } else { pa.leaf_high[p.form as usize] += leaf }
                pa.canopy = pa.canopy.max(p.height);
                if leaf > best[c] || (leaf == best[c] && pa.species == NONE) {
                    best[c] = leaf;
                    pa.species = p.species;
                }
            });
            patches[p.col as usize].wood = row.wood_mass * p.height.powi(3);
        }
        let grass = *gr.form(Form::Grass);
        for c in 0..g.len() {
            let sp = self.sward_species[c];
            let cover = self.sward_cover[c];
            if sp != NONE {
                let tr = traits(&grass, &self.sward_dials[c], t);
                self.demand[c] += tr.water_need * cover;
                let leaf = leaf_per_column(&grass, cell) * cover;
                self.patches[c].leaf_low[0] += leaf;
                if leaf > best[c] {
                    best[c] = leaf;
                    self.patches[c].species = sp;
                }
            }
            let s = &self.strata[c];
            let crowned = s[1] + s[2] + s[3] > 0.0;
            g.cover[c] = 1.0 - (1.0 - if sp != NONE { cover } else { 0.0 }) * (1.0 - if crowned { f.root_cover } else { 0.0 });
            g.shade[c] = 1.0 - (-(s[1] + s[2] + s[3])).exp();
        }
    }

    /// Measure every plant's vigor (flora R5 to R9).
    fn measure(&mut self, g: &Ground, t: &Tuning) {
        let gr = &t.greening;
        let supply = gr.flora.water_supply;
        let me = &*self;
        // Every plant reads the canopy and writes only itself, so the plants
        // are measured in parallel and the results written after.
        let woody = par_map(self.plants.len(), |i| {
            let p = me.plants[i];
            let c = p.col as usize;
            let row = gr.form(p.form);
            let tr = traits(row, &p.dials, t);
            if !habitable(g, c) {
                return (0.0, [0.0; 4]);
            }
            let s = stratum(t, p.height);
            let st = &me.strata[c];
            let own = -(1.0 - tr.density).ln();
            let above: f32 = st[s + 1..].iter().sum();
            let same = (st[s] - own).max(0.0);
            let light = (g.light[c] * (-above - 0.5 * same).exp() / tr.light_need).min(1.0);
            let (mut water, mut n) = (0.0, 0);
            Self::crown(g, c, crown_radius(row, &p), |k| {
                water += me.water_at(g, k, tr.water_need, supply, t);
                n += 1;
            });
            let water = water / n.max(1) as f32;
            let soil = soil_factor(g, c, row, t);
            let warmth = warmth_factor(g.warmth[c], row, &tr);
            let f = [light, water, soil, warmth];
            (f.iter().copied().fold(1.0, f32::min) * (1.0 - p.grazed.min(1.0)), f)
        });
        let grass = *gr.form(Form::Grass);
        let swards = par_map(g.len(), |c| {
            if me.sward_species[c] == NONE {
                return me.sward_vigor[c];
            }
            let tr = traits(&grass, &me.sward_dials[c], t);
            me.seedling_vigor(g, c, Form::Grass, &grass, &tr, t).0
        });
        for (p, (v, f)) in self.plants.iter_mut().zip(woody) {
            p.vigor = v;
            p.factors = f;
        }
        self.sward_vigor = swards;
    }

    /// Mark a plant dead and drop its wood as Litter (flora R13).
    fn kill(&mut self, i: usize, g: &Ground, t: &Tuning, dead: &mut [bool]) {
        if dead[i] {
            return;
        }
        dead[i] = true;
        let p = self.plants[i];
        let row = t.greening.form(p.form);
        let wood = t.greening.flora.deadwood_litter * p.height;
        let litter = &mut self.litter;
        Self::crown(g, p.col as usize, crown_radius(row, &p), |c| litter[c] += wood);
    }

    /// Grow, age and die (flora R10 to R12).
    fn grow_and_die(&mut self, g: &Ground, t: &Tuning, dead: &mut [bool]) {
        let f = &t.greening.flora;
        for i in 0..self.plants.len() {
            // A Vine's height is its host's to give (R29).
            let cap = if self.plants[i].form == Form::Vine { Some(self.vine_cap(g, self.plants[i].col as usize, t)) } else { None };
            let p = &mut self.plants[i];
            let row = t.greening.form(p.form);
            let tr = traits(row, &p.dials, t);
            p.age += 1.0;
            p.hard = if p.vigor < f.hard_vigor { p.hard.saturating_add(1) } else { 0 };
            p.height = match cap {
                Some(cap) => (p.height + tr.growth * p.vigor).min(cap),
                None => (p.height + tr.growth * p.vigor).min(tr.max_height.max(p.height)),
            };
            let seedling = p.height < f.seedling_height;
            let (age, hard, vigor, grazed) = (p.age, p.hard, p.vigor, p.grazed);
            p.grazed = 0.0;
            let die = age > row.max_age
                || hard as u32 >= f.hard_years
                || !habitable(g, p.col as usize)
                || (seedling && grazed >= 1.0)
                || self.rng.chance(f.base_mortality)
                || (seedling && self.rng.chance((1.0 - vigor) * f.seedling_mortality));
            if die {
                self.kill(i, g, t, dead);
            }
        }
        let grass = t.greening.form(Form::Grass);
        let _ = grass;
        for c in 0..g.len() {
            if self.sward_species[c] == NONE {
                continue;
            }
            let v = self.sward_vigor[c];
            let cov = &mut self.sward_cover[c];
            *cov += f.grass_growth * v * (1.0 - *cov) - f.grass_dieback * (1.0 - v) * *cov;
            if *cov < f.grass_min_cover || !habitable(g, c) {
                self.sward_species[c] = NONE;
                self.sward_cover[c] = 0.0;
            }
        }
    }

    /// The tallest Tree rooted in Column `c` or one of its 8 neighbours,
    /// if any (a Vine's host, R29).
    pub fn host(&self, g: &Ground, c: usize) -> Option<&Plant> {
        let (x, z) = g.xz(c);
        let mut best: Option<&Plant> = None;
        for dz in -1..=1isize {
            for dx in -1..=1isize {
                let (nx, nz) = (x as isize + dx, z as isize + dz);
                if nx < 0 || nz < 0 || nx >= g.n as isize || nz >= g.n as isize {
                    continue;
                }
                if let Some(p) = self.plant_at(nx as usize + nz as usize * g.n)
                    && p.form == Form::Tree
                    && best.is_none_or(|b| p.height > b.height)
                {
                    best = Some(p);
                }
            }
        }
        best
    }

    /// How tall a Vine rooted at `c` may be (R29): `vine_reach` of its
    /// host's height, or its row's `max_height` as a creeper.
    fn vine_cap(&self, g: &Ground, c: usize, t: &Tuning) -> f32 {
        let creeper = t.greening.form(Form::Vine).max_height;
        self.host(g, c).map_or(creeper, |h| (h.height * t.greening.flora.vine_reach).max(creeper))
    }

    /// Fire (flora R20).
    fn fire(&mut self, g: &mut Ground, t: &Tuning, dead: &mut [bool]) {
        let f = &t.greening.flora;
        let land = self.land.iter().filter(|l| **l).count();
        let km2 = land as f32 * g.cell * g.cell / 1e6;
        let fires = self.rng.poisson(f.fire_rate * km2);
        let dryness = |g: &Ground, c: usize| (1.0 - wetness(g, c, t) / f.fire_dryness.max(1e-6)).max(0.0);
        let mut seen = vec![false; 0];
        for _ in 0..fires {
            let mut start = None;
            for _ in 0..20 {
                let c = self.rng.below(g.len());
                if habitable(g, c) {
                    start = Some(c);
                    break;
                }
            }
            let Some(start) = start else { continue };
            if seen.is_empty() {
                seen = vec![false; g.len()];
            }
            let fuel = |fl: &Flora, g: &Ground, c: usize| fl.sward_species[c] != NONE || fl.strata[c].iter().any(|s| *s > 0.0) || g.stack[c].top() == Kind::Litter;
            if dryness(g, start) <= 0.0 || !fuel(self, g, start) {
                continue;
            }
            self.last.fires += 1;
            let mut stack = vec![start];
            seen[start] = true;
            let mut touched = vec![start];
            while let Some(c) = stack.pop() {
                self.burn(c, g, t, dead);
                let nbs: Vec<usize> = g.neighbours(c).map(|(k, _)| k).collect();
                for k in nbs {
                    if seen[k] || !habitable(g, k) || !fuel(self, g, k) {
                        continue;
                    }
                    let d = dryness(g, k);
                    if d > 0.0 && self.rng.chance(f.fire_spread * d) {
                        seen[k] = true;
                        touched.push(k);
                        stack.push(k);
                    }
                }
            }
            for c in touched {
                seen[c] = false;
            }
        }
    }

    fn burn(&mut self, c: usize, g: &mut Ground, t: &Tuning, dead: &mut [bool]) {
        let f = &t.greening.flora;
        self.last.burned += 1;
        // The Litter becomes ash in the Topsoil, so the ground stays put (O40).
        let s = &mut g.stack[c];
        if s.top() == Kind::Litter {
            let i = s.n as usize - 1;
            s.kind[i] = Kind::Topsoil as u8;
        }
        if self.sward_species[c] != NONE {
            self.sward_cover[c] = self.sward_cover[c].min(f.grass_start);
        }
        let r = self.root[c];
        if r != NONE {
            let p = self.plants[r as usize];
            let kill = if p.height > f.fire_tall { f.fire_kill_tall } else { f.fire_kill };
            if self.rng.chance(kill) {
                self.kill(r as usize, g, t, dead);
            }
        }
    }

    /// A mate for the mother at Column `c` of `species` (genome R4).
    fn mate(&self, rng: &mut Rng, g: &Ground, c: usize, species: u32, woody: bool, t: &Tuning, buckets: &Buckets) -> Option<PlantGenome> {
        let range = t.greening.genome.mate_range;
        let (x, z) = g.world(c);
        for _ in 0..MATE_TRIES {
            if woody {
                let list = buckets.near(x, z, rng.below(9));
                if list.is_empty() {
                    continue;
                }
                let j = list[rng.below(list.len())] as usize;
                let m = &self.plants[j];
                if m.species != species || m.col as usize == c {
                    continue;
                }
                let (mx, mz) = g.world(m.col as usize);
                if (mx - x).powi(2) + (mz - z).powi(2) <= range * range {
                    return Some(m.dials);
                }
            } else {
                let a = rng.range(0.0, std::f32::consts::TAU);
                let r = range * rng.f32().sqrt();
                if let Some(k) = g.column_at(x + a.cos() * r, z + a.sin() * r)
                    && k != c
                    && self.sward_species[k] == species
                {
                    return Some(self.sward_dials[k]);
                }
            }
        }
        None
    }

    /// Where a seed from Column `c` lands (flora R16), if on the map.
    fn throw(&self, rng: &mut Rng, g: &Ground, c: usize, range: f32, t: &Tuning) -> Option<usize> {
        let f = &t.greening.flora;
        let r = if rng.chance(f.far_seeds) { f.far_range } else { range };
        // Uniform in the disc (by rejection: no trigonometry).
        let (dx, dz) = loop {
            let (a, b) = (rng.f32() * 2.0 - 1.0, rng.f32() * 2.0 - 1.0);
            if a * a + b * b <= 1.0 {
                break (a, b);
            }
        };
        let (x, z) = g.world(c);
        g.column_at(x + dx * r, z + dz * r)
    }

    /// The most vigor any seedling of `form` could have in Column `c`,
    /// whatever its Dials: a cheap bound to turn most seeds away before
    /// their Genome is made (the chances are unchanged).
    /// (`floor`: a bound under it is as good as any; Light is checked first.)
    fn vigor_bound(&self, g: &Ground, c: usize, row: &FormRow, woody: bool, floor: f32, t: &Tuning) -> f32 {
        let gt = &t.greening.genome;
        let reserve = if woody { gt.seed_reserve } else { 0.0 };
        let light = (self.ground_light(g, c) / (row.light_need * (1.0 - gt.leaf_shade)).max(1e-3) + reserve).min(1.0);
        if light < floor {
            return light;
        }
        let need = (row.water_need * (1.0 - gt.wax_water)).max(1e-3);
        let water = self.water_at(g, c, need, t.greening.flora.water_supply, t);
        let soil = soil_factor(g, c, row, t) + reserve;
        light.min(water).min(soil).min(1.0)
    }

    /// The sprouts one woody mother's seeds would make this Year (flora R16
    /// to R18), against the map as it stood when seeding began. Each seed
    /// draws its chance first; one that couldn't take even at the best
    /// vigor possible there is turned away before its Genome or mate is
    /// made (the chances are unchanged).
    fn woody_seeds(&self, i: usize, g: &Ground, t: &Tuning, buckets: &Buckets, out: &mut Vec<Sprout>) -> u32 {
        let gr = &t.greening;
        let f = &gr.flora;
        let p = self.plants[i];
        let row = *gr.form(p.form);
        let tr = traits(&row, &p.dials, t);
        if p.age < tr.mature {
            return 0;
        }
        let mut rng = Rng::stream(self.seed, (self.year as u64) << 40 ^ p.id);
        let n = rng.round(row.seed_count * tr.seed_mult * p.vigor);
        let mut mate: Option<Option<PlantGenome>> = None;
        for _ in 0..n {
            let Some(c) = self.throw(&mut rng, g, p.col as usize, row.seed_range * tr.range_mult, t) else { continue };
            if self.root[c] != NONE || !self.land[c] {
                continue;
            }
            let u = rng.f32();
            let need = u / f.establish.max(1e-6);
            if need >= 1.0 || need >= self.vigor_bound(g, c, &row, true, need, t) {
                continue;
            }
            let m = match mate {
                Some(m) => m,
                None => *mate.insert(self.mate(&mut rng, g, p.col as usize, p.species, true, t, buckets)),
            };
            let dials = genome::inherit(&p.dials, m.as_ref(), self.evolve, &gr.genome, &mut rng);
            let (v, _) = self.seedling_vigor(g, c, p.form, &row, &traits(&row, &dials, t), t);
            if u < f.establish * v {
                out.push(Sprout { c: c as u32, form: p.form, species: p.species, dials, v, resident: NONE });
            }
        }
        n
    }

    /// The same for the Sward of Column `c` (flora R16, R17, R19).
    fn grass_seeds(&self, c: usize, g: &Ground, t: &Tuning, out: &mut Vec<Sprout>) -> u32 {
        let gr = &t.greening;
        let f = &gr.flora;
        let sp = self.sward_species[c];
        let cover = self.sward_cover[c];
        if sp == NONE || cover <= 0.5 {
            return 0;
        }
        let grass = *gr.form(Form::Grass);
        let mother = self.sward_dials[c];
        let tr = traits(&grass, &mother, t);
        let mut rng = Rng::stream(self.seed, (self.year as u64) << 40 ^ (1 << 39) ^ c as u64);
        let n = rng.round(f.grass_seeds * cover * tr.seed_mult);
        let mut mate: Option<Option<PlantGenome>> = None;
        let none = Buckets::empty();
        for _ in 0..n {
            let Some(k) = self.throw(&mut rng, g, c, grass.seed_range * tr.range_mult, t) else { continue };
            let resident = self.sward_species[k];
            if resident == sp || !self.land[k] {
                continue;
            }
            let u = rng.f32();
            let floor = if resident == NONE { 0.0 } else { self.sward_vigor[k] };
            let need = u / f.establish.max(1e-6) + floor;
            if need >= 1.0 || need >= self.vigor_bound(g, k, &grass, false, need, t) {
                continue;
            }
            let m = match mate {
                Some(m) => m,
                None => *mate.insert(self.mate(&mut rng, g, c, sp, false, t, &none)),
            };
            let dials = genome::inherit(&mother, m.as_ref(), self.evolve, &gr.genome, &mut rng);
            let (v, _) = self.seedling_vigor(g, k, Form::Grass, &grass, &traits(&grass, &dials, t), t);
            if u < f.establish * (v - floor) {
                out.push(Sprout { c: k as u32, form: Form::Grass, species: sp, dials, v, resident });
            }
        }
        n
    }

    /// Seeds and sprouts (flora R16 to R19). Mothers throw their seeds on
    /// all cores, each from its own generator (seeded by the world seed,
    /// the Year and the mother), against the map as it stood; then the
    /// sprouts are planted in a fixed order, the first to a Column taking
    /// it (flora edge cases). Same seed, same plants, on any machine.
    fn seed(&mut self, g: &Ground, t: &Tuning) {
        let buckets = Buckets::new(g, &self.plants, t.greening.genome.mate_range);
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
        let this = &*self;
        let run = |len: usize, f: &(dyn Fn(usize, &mut Vec<Sprout>) -> u32 + Sync)| -> (Vec<Sprout>, u32) {
            let chunk = len.div_ceil(threads).max(1);
            let parts: Vec<(Vec<Sprout>, u32)> = std::thread::scope(|s| {
                let handles: Vec<_> = (0..len).step_by(chunk).map(|start| s.spawn(move || {
                    let mut out = Vec::new();
                    let mut seeds = 0;
                    for i in start..(start + chunk).min(len) {
                        seeds += f(i, &mut out);
                    }
                    (out, seeds)
                })).collect();
                handles.into_iter().map(|h| h.join().expect("a seeding thread")).collect()
            });
            let seeds = parts.iter().map(|p| p.1).sum();
            (parts.into_iter().flat_map(|p| p.0).collect(), seeds)
        };
        let (woody, a) = run(this.plants.len(), &|i, out| this.woody_seeds(i, g, t, &buckets, out));
        let (grass, b) = run(g.len(), &|c, out| this.grass_seeds(c, g, t, out));
        self.last.seeds += a + b;
        for s in woody {
            if self.root[s.c as usize] == NONE {
                self.sprout(s.c as usize, s.form, s.species, s.dials, s.v, t);
                self.last.sprouts += 1;
            }
        }
        for s in grass {
            let k = s.c as usize;
            if self.sward_species[k] != s.resident {
                continue;
            }
            let cover = if s.resident == NONE { t.greening.flora.grass_start } else { self.sward_cover[k] };
            self.sprout(k, Form::Grass, s.species, s.dials, s.v, t);
            self.sward_cover[k] = cover;
            self.last.sprouts += 1;
        }
    }

    /// Drop this Year's Litter into the Ground: it takes the place of the
    /// highest mineral Layer, or of Bedrock (flora R13, decisions O40).
    fn drop_litter(&mut self, g: &mut Ground) {
        for c in 0..g.len() {
            let l = std::mem::take(&mut self.litter[c]);
            if l <= 0.0 || g.water_kind[c].is_water() {
                continue;
            }
            let s = &mut g.stack[c];
            let rest = take_mineral(s, l);
            g.bedrock[c] -= rest;
            g.stack[c].push(Kind::Litter, l);
        }
    }

    /// Count every Species' members; mark the ones that died out.
    fn count(&mut self) {
        let mut m = vec![0u32; self.book.species.len()];
        for p in &self.plants {
            m[p.species as usize] += 1;
        }
        for &s in &self.sward_species {
            if s != NONE {
                m[s as usize] += 1;
            }
        }
        for (s, &n) in self.book.species.iter_mut().zip(&m) {
            s.members = n;
            if n == 0 && s.died_year.is_none() {
                s.died_year = Some(self.year);
            }
        }
        self.members = m;
    }

    /// Centres and splits (genome R7, R8), every `species_check` Years.
    fn speciate(&mut self, t: &Tuning) {
        let gt = &t.greening.genome;
        let n = self.book.species.len();
        for id in 0..n as u32 {
            if !self.book.species[id as usize].alive() {
                continue;
            }
            let form = Form::from_u8(self.book.species[id as usize].kind);
            let idx: Vec<usize> = if form.single() {
                (0..self.plants.len()).filter(|&i| self.plants[i].species == id).collect()
            } else {
                (0..self.sward_species.len()).filter(|&c| self.sward_species[c] == id).collect()
            };
            let genomes: Vec<PlantGenome> = idx.iter().map(|&i| if form.single() { self.plants[i].dials } else { self.sward_dials[i] }).collect();
            self.book.species[id as usize].centre = genome::centre(genomes.iter().copied()).to_vec();
            self.book.species[id as usize].gap = genome::two_means(&genomes, gt.split_rounds).1;
            if !self.evolve {
                continue;
            }
            let Some(side) = genome::split(&genomes, gt) else { continue };
            let look = genome::centre(genomes.iter().zip(&side).filter(|(_, s)| **s).map(|(g, _)| *g)).to_vec();
            let new = self.book.add(self.seed, form as u8, form.word(), Some(id), self.year, look);
            for (&i, &s) in idx.iter().zip(&side) {
                if s {
                    if form.single() {
                        self.plants[i].species = new;
                    } else {
                        self.sward_species[i] = new;
                    }
                }
            }
            self.last.splits += 1;
        }
    }

    /// One Year of Flora (flora R23), up to the Ground's own Year.
    pub fn year(&mut self, g: &mut Ground, t: &Tuning) {
        self.last = YearStats::default();
        let mut clock = std::time::Instant::now();
        let mut lap = |k: usize, f: &mut [f32; 6]| {
            f[k] += clock.elapsed().as_secs_f32();
            clock = std::time::Instant::now();
        };
        let mut times = self.phase_seconds;
        for c in 0..g.len() {
            self.land[c] = habitable(g, c);
        }
        self.measure(g, t);
        lap(0, &mut times);
        let mut dead = vec![false; self.plants.len()];
        self.grow_and_die(g, t, &mut dead);
        self.fire(g, t, &mut dead);
        self.last.deaths = dead.iter().filter(|d| **d).count() as u32;
        let mut k = 0;
        self.plants.retain(|_| {
            k += 1;
            !dead[k - 1]
        });
        self.root.iter_mut().for_each(|r| *r = NONE);
        for (i, p) in self.plants.iter().enumerate() {
            self.root[p.col as usize] = i as u32;
        }
        lap(1, &mut times);
        self.seed(g, t);
        lap(2, &mut times);
        self.canopy(g, t);
        lap(3, &mut times);
        self.leaf_litter(g, t);
        self.drop_litter(g);
        lap(4, &mut times);
        self.year += 1;
        let check = t.greening.genome.species_check.max(1);
        if self.year.is_multiple_of(check) {
            self.speciate(t);
        }
        self.count();
        lap(5, &mut times);
        self.phase_seconds = times;
    }

    /// Flora R24: graze up to `kg` of `form`'s leaf from Column `c` (at or
    /// under `graze_height`). Returns the kg eaten.
    pub fn graze(&mut self, g: &Ground, t: &Tuning, c: usize, form: Form, kg: f32) -> f32 {
        if kg <= 0.0 || c >= g.len() {
            return 0.0;
        }
        let row = *t.greening.form(form);
        let per = leaf_per_column(&row, g.cell);
        if !form.single() {
            if self.sward_species[c] == NONE || per <= 0.0 {
                return 0.0;
            }
            let have = per * self.sward_cover[c];
            let eat = kg.min(have);
            self.sward_cover[c] -= eat / per;
            if self.sward_cover[c] < t.greening.flora.grass_min_cover {
                self.sward_species[c] = NONE;
                self.sward_cover[c] = 0.0;
            }
            return eat;
        }
        // Woody Plants of the Form within reach whose crowns cover `c`.
        let reach = row.max_height * 2.0 * row.crown_ratio;
        let mut under = Vec::new();
        let (x, z) = g.world(c);
        Self::crown(g, c, reach, |k| {
            let r = self.root[k];
            if r == NONE {
                return;
            }
            let p = &self.plants[r as usize];
            if p.form != form || p.height > t.greening.flora.graze_height {
                return;
            }
            let (px, pz) = g.world(k);
            let cr = crown_radius(&row, p).max(g.cell * 0.5);
            if (px - x).powi(2) + (pz - z).powi(2) <= cr * cr || k == c {
                under.push(r as usize);
            }
        });
        let mut eaten = 0.0;
        for i in under {
            let p = &mut self.plants[i];
            let left = per * (1.0 - p.grazed).max(0.0);
            let eat = (kg - eaten).min(left);
            if eat <= 0.0 {
                break;
            }
            p.grazed += eat / per;
            eaten += eat;
        }
        eaten
    }

    /// Land share (0..1) of each Species' dominance in the Patches.
    pub fn shares(&self, g: &Ground) -> Vec<f32> {
        let mut n = vec![0u32; self.book.species.len()];
        let mut land = 0u32;
        for c in 0..g.len() {
            if !habitable(g, c) {
                continue;
            }
            land += 1;
            let s = self.patches[c].species;
            if s != NONE {
                n[s as usize] += 1;
            }
        }
        n.iter().map(|&k| k as f32 / land.max(1) as f32).collect()
    }

    /// Living plants of each Form (Swards count once each).
    pub fn per_form(&self) -> [u32; FORMS] {
        let mut out = [0; FORMS];
        for p in &self.plants {
            out[p.form as usize] += 1;
        }
        out[0] = self.sward_species.iter().filter(|s| **s != NONE).count() as u32;
        out
    }

    /// What a plant at Column `c` is, in words (flora: Observer input).
    pub fn describe(&self, c: usize) -> String {
        let mut out = String::new();
        let species = |id: u32| {
            let chain: Vec<String> = self.book.ancestry(id).iter().filter_map(|a| self.book.get(*a)).map(|s| s.name.clone()).collect();
            chain.join(" < ")
        };
        let words = |d: &PlantGenome| Dial::ALL.iter().filter(|k| **k != Dial::Bloom).map(|k| k.describe(d[*k as usize])).collect::<Vec<_>>().join(", ");
        if let Some(p) = self.plant_at(c) {
            let (i, lim) = p.factors.iter().enumerate().fold((0, 2.0), |b, (i, v)| if *v < b.1 { (i, *v) } else { b });
            let _ = lim;
            out += &format!("{} {}: {} Years, {:.1} m, vigor {:.2} (limited by {}); {}\n", p.form.name(), species(p.species), p.age as u32, p.height, p.vigor, FACTORS[i], words(&p.dials));
        }
        if self.sward_species[c] != NONE {
            out += &format!("Grass {}: cover {:.2}, vigor {:.2}; {}\n", species(self.sward_species[c]), self.sward_cover[c], self.sward_vigor[c], words(&self.sward_dials[c]));
        }
        let pa = &self.patches[c];
        if pa.canopy > 0.0 {
            out += &format!("canopy {:.1} m over this Column\n", pa.canopy);
        }
        out
    }
}

/// Take `amount` m from the highest mineral Layers (Topsoil, Subsoil, Sand,
/// Gravel), top down; returns what they couldn't give.
fn take_mineral(s: &mut Stack, mut amount: f32) -> f32 {
    let mut i = s.n as usize;
    while amount > 0.0 && i > 0 {
        i -= 1;
        let k = Kind::from_u8(s.kind[i]);
        if !matches!(k, Kind::Topsoil | Kind::Subsoil | Kind::Sand | Kind::Gravel) {
            continue;
        }
        let t = s.thick[i].min(amount);
        s.thick[i] -= t;
        amount -= t;
        if s.thick[i] <= 0.0 {
            let n = s.n as usize;
            s.kind.copy_within(i + 1..n, i);
            s.thick.copy_within(i + 1..n, i);
            s.n -= 1;
        }
    }
    amount
}

/// A seed that would sprout, waiting to be planted (`Flora::seed`).
struct Sprout {
    c: u32,
    form: Form,
    species: u32,
    dials: PlantGenome,
    v: f32,
    /// The Sward it would take over (`NONE` for an empty Column).
    resident: u32,
}

/// Plants bucketed by position, `size` m squares, for mate searches.
struct Buckets {
    size: f32,
    origin: f32,
    per_side: usize,
    lists: Vec<Vec<u32>>,
}

impl Buckets {
    /// No buckets (grass finds its mates without them).
    fn empty() -> Self {
        Self { size: 1.0, origin: 0.0, per_side: 0, lists: Vec::new() }
    }

    fn new(g: &Ground, plants: &[Plant], size: f32) -> Self {
        let size = size.max(g.cell);
        let per_side = ((g.n as f32 * g.cell) / size).ceil().max(1.0) as usize;
        let mut lists = vec![Vec::new(); per_side * per_side];
        let origin = g.origin;
        let b = |v: f32| (((v - origin) / size).floor().max(0.0) as usize).min(per_side - 1);
        for (i, p) in plants.iter().enumerate() {
            let (x, z) = g.world(p.col as usize);
            lists[b(x) + b(z) * per_side].push(i as u32);
        }
        Self { size, origin, per_side, lists }
    }

    /// The list of neighbour bucket `k` (0..9) around world (x, z).
    fn near(&self, x: f32, z: f32, k: usize) -> &[u32] {
        let bx = ((x - self.origin) / self.size).floor() as isize + (k % 3) as isize - 1;
        let bz = ((z - self.origin) / self.size).floor() as isize + (k / 3) as isize - 1;
        let n = self.per_side as isize;
        if bx < 0 || bz < 0 || bx >= n || bz >= n {
            return &[];
        }
        &self.lists[bx as usize + bz as usize * self.per_side]
    }
}

/// `f` of every index below `n`, worked out on every core; the same
/// result as a plain map, in the same order.
fn par_map<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, |t| t.get()).min(16);
    if threads <= 1 || n < 4096 {
        return (0..n).map(f).collect();
    }
    let size = n.div_ceil(threads);
    let f = &f;
    std::thread::scope(|scope| {
        let parts: Vec<_> = (0..threads).map(|k| scope.spawn(move || (k * size..((k + 1) * size).min(n)).map(f).collect::<Vec<T>>())).collect();
        parts.into_iter().flat_map(|h| h.join().expect("a measuring thread")).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::landform::{Surface, landform};

    /// A small flat map: deep soil, wet, warm.
    fn flat(size: f32) -> (Tuning, Ground) {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = size;
        let mut g = landform(&t, 1, -100.0, &|_, _| (10.0, Surface::Soil));
        for c in 0..g.len() {
            g.moisture[c] = 0.8;
            g.light[c] = 0.8;
            g.warmth[c] = 17.0;
        }
        (t, g)
    }

    fn tree(f: &mut Flora, g: &Ground, t: &Tuning, c: usize, height: f32) -> u32 {
        let sp = if f.book.species.is_empty() { f.book.add(1, Form::Tree as u8, "tree", None, 0, vec![0.5; PLANT_DIALS]) } else { 0 };
        f.sprout(c, Form::Tree, sp, [0.5; PLANT_DIALS], 1.0, t);
        let i = f.root[c] as usize;
        f.plants[i].height = height;
        f.plants[i].age = 50.0;
        let _ = g;
        sp
    }

    #[test]
    fn a_crown_shades_the_ground_under_it_and_not_beside_it() {
        let (t, mut g) = flat(64.0);
        let mut f = Flora::new(&g, 1);
        let c = g.index(16, 16);
        tree(&mut f, &g, &t, c, 12.0);
        f.canopy(&mut g, &t);
        assert!(g.shade[c] > 0.5, "shade {}", g.shade[c]);
        assert!(g.shade[g.index(16, 17)] > 0.5, "2 m off, inside a 3.6 m crown");
        assert_eq!(g.shade[g.index(16, 24)], 0.0);
        assert!(g.cover[c] >= t.greening.flora.root_cover);
    }

    #[test]
    fn a_seedling_under_a_crown_gets_less_light_than_in_the_open() {
        let (t, mut g) = flat(64.0);
        let mut f = Flora::new(&g, 1);
        let c = g.index(16, 16);
        tree(&mut f, &g, &t, c, 12.0);
        f.canopy(&mut g, &t);
        let row = *t.greening.form(Form::Bush);
        let tr = traits(&row, &[0.5; PLANT_DIALS], &t);
        let under = f.seedling_vigor(&g, g.index(17, 16), Form::Bush, &row, &tr, &t).1[0];
        let open = f.seedling_vigor(&g, g.index(5, 5), Form::Bush, &row, &tr, &t).1[0];
        // (A seed's reserve lifts the seedling's Light factor.)
        assert!(under < open * 0.85, "under {under}, open {open}");
    }

    #[test]
    fn a_tree_alone_is_not_shaded_by_its_own_crown() {
        let (t, mut g) = flat(64.0);
        let mut f = Flora::new(&g, 1);
        let c = g.index(16, 16);
        tree(&mut f, &g, &t, c, 12.0);
        f.canopy(&mut g, &t);
        f.measure(&g, &t);
        assert_eq!(f.plants[0].factors[0], 1.0);
    }

    #[test]
    fn thin_soil_suits_a_bush_better_than_a_tree() {
        let (t, mut g) = flat(16.0);
        let c = g.index(3, 3);
        let s = &mut g.stack[c];
        *s = Stack::default();
        s.push(Kind::Subsoil, 0.2);
        s.push(Kind::Topsoil, 0.15);
        g.restack(c);
        let (tree, bush) = (t.greening.form(Form::Tree), t.greening.form(Form::Bush));
        assert!(soil_factor(&g, c, bush, &t) > soil_factor(&g, c, tree, &t) + 0.2);
    }

    #[test]
    fn litter_takes_the_place_of_topsoil_so_the_ground_stays_put() {
        let (t, mut g) = flat(16.0);
        let mut f = Flora::new(&g, 1);
        let c = g.index(3, 3);
        let h = g.height[c];
        f.litter[c] = 0.01;
        f.drop_litter(&mut g);
        assert_eq!(g.stack[c].top(), Kind::Litter);
        g.restack(c);
        assert!((g.height[c] - h).abs() < 1e-5);
        let _ = t;
    }

    #[test]
    fn a_planted_meadow_spreads_and_trees_grow_taller() {
        let (t, mut g) = flat(128.0);
        let mut f = Flora::new(&g, 3);
        f.found(&mut g, &t);
        let start = f.per_form();
        assert!(start.iter().all(|n| *n > 0), "every Form has founders: {start:?}");
        let h0: f32 = f.plants.iter().filter(|p| p.form == Form::Tree).map(|p| p.height).fold(0.0, f32::max);
        for _ in 0..30 {
            f.year(&mut g, &t);
        }
        let end = f.per_form();
        assert!(end[0] > start[0] * 5, "grass spread: {start:?} -> {end:?}");
        let h1: f32 = f.plants.iter().map(|p| p.height).fold(0.0, f32::max);
        assert!(h1 > h0 + 3.0, "{h0} -> {h1}");
    }

    #[test]
    fn the_same_seed_grows_the_same_plants() {
        let run = || {
            let (t, mut g) = flat(96.0);
            let mut f = Flora::new(&g, 9);
            f.found(&mut g, &t);
            for _ in 0..20 {
                f.year(&mut g, &t);
            }
            (f.plants.iter().map(|p| (p.col, p.height.to_bits(), p.dials.map(f32::to_bits))).collect::<Vec<_>>(), f.sward_cover.iter().map(|v| v.to_bits()).collect::<Vec<_>>())
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn grazing_eats_grass_and_takes_no_more_than_is_there() {
        let (t, mut g) = flat(16.0);
        let mut f = Flora::new(&g, 1);
        let c = g.index(3, 3);
        let sp = f.book.add(1, 0, "grass", None, 0, vec![0.5; PLANT_DIALS]);
        f.sprout(c, Form::Grass, sp, [0.5; PLANT_DIALS], 1.0, &t);
        f.sward_cover[c] = 1.0;
        let all = t.greening.form(Form::Grass).leaf_mass * g.cell * g.cell;
        let eaten = f.graze(&g, &t, c, Form::Grass, all * 0.25);
        assert!((eaten - all * 0.25).abs() < 1e-4);
        assert!((f.sward_cover[c] - 0.75).abs() < 1e-4);
        assert!(f.graze(&g, &t, c, Form::Grass, 100.0) <= all * 0.75 + 1e-4);
        f.canopy(&mut g, &t);
        assert_eq!(f.patches[c].leaf_low[0], 0.0);
    }

    #[test]
    fn a_dry_meadow_burns_and_a_wet_one_does_not() {
        let (mut t, mut g) = flat(64.0);
        t.greening.flora.fire_rate = 2000.0;
        let mut f = Flora::new(&g, 1);
        let sp = f.book.add(1, 0, "grass", None, 0, vec![0.5; PLANT_DIALS]);
        for c in 0..g.len() {
            f.sprout(c, Form::Grass, sp, [0.5; PLANT_DIALS], 1.0, &t);
            f.sward_cover[c] = 1.0;
        }
        f.canopy(&mut g, &t);
        let mut dead = Vec::new();
        f.fire(&mut g, &t, &mut dead);
        assert_eq!(f.last.burned, 0, "wet (Moisture 0.8)");
        // Dry: little stored water and little rain to drink (D15).
        g.moisture.iter_mut().for_each(|m| *m = 0.05);
        g.rain.iter_mut().for_each(|r| *r = 0.05);
        f.fire(&mut g, &t, &mut dead);
        assert!(f.last.burned > 50, "burned {}", f.last.burned);
        assert!(f.sward_cover.iter().any(|c| *c <= t.greening.flora.grass_start));
    }

    #[test]
    fn a_vine_climbs_the_tree_beside_it_and_creeps_without_one() {
        let (t, mut g) = flat(64.0);
        let mut f = Flora::new(&g, 1);
        tree(&mut f, &g, &t, g.index(16, 16), 15.0);
        let vs = f.book.add(1, Form::Vine as u8, "vine", None, 0, vec![0.5; PLANT_DIALS]);
        let (climber, creeper) = (g.index(17, 16), g.index(28, 28));
        for c in [climber, creeper] {
            f.sprout(c, Form::Vine, vs, [0.5; PLANT_DIALS], 1.0, &t);
        }
        for _ in 0..30 {
            f.canopy(&mut g, &t);
            f.measure(&g, &t);
            for p in &mut f.plants {
                p.vigor = 1.0;
            }
            let mut dead = vec![false; f.plants.len()];
            f.rng = Rng::new(5);
            f.grow_and_die(&g, &t, &mut dead);
        }
        let h = |c: usize| f.plant_at(c).map_or(0.0, |p| p.height);
        assert!(h(climber) > 10.0, "climbed to {}", h(climber));
        assert!(h(creeper) <= t.greening.form(Form::Vine).max_height + 1e-4, "crept at {}", h(creeper));
    }
}
