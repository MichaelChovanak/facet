//! Procedural trees, grown right into the terrain's density field.
//!
//! [`Forest`] wraps any [`Generator`]: it generates the ground, then writes
//! every tree overlapping the chunk into the same samples (union, like
//! `Brush::Add`), in its own materials (`mat::BARK`, `mat::LEAVES`, ...).
//! Trees are therefore terrain: the same mesher draws them, the same
//! collision stands you on them, and swords, digging and building carve them
//! like any hillside. Chop through a trunk and the top no longer touches the
//! ground: `query`'s floating-piece check removes it and `debris` blows it
//! into particles.
//!
//! - broadleaf trees on grass, pines taking over with altitude, palms on the
//!   beaches and coastal grass; forests come in noise patches with clearings
//! - every tree is grown from its own seed (no two alike) as a set of
//!   [`Part`]s: tapered limbs, lumpy leaf clumps and cones of needles
//! - placement is a pure function of (seed, region), so pristine chunks
//!   regenerate identically, trees included
//! - the living world's plants (`TreeConfig::planted`) are drawn instead by
//!   their archetype's grower (`archetypes`: grass, flower, bush, tree,
//!   vine), shaped by their Dials; grass and vines never crowd out a plant
//!
//! Limbs are kept at least `MIN_LIMB` (and ~half a voxel at coarse levels of
//! detail) thick so the field can hold them.

use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

use crate::field::*;
use crate::generate::Generator;
use crate::lowpoly::Rng;
use crate::palette::mat;
use crate::query::SLIVER;

mod archetypes;
mod broadleaf;
pub use archetypes::Archetype;
pub use broadleaf::height_at;

#[derive(Clone)]
pub struct TreeConfig {
    pub seed: u32,
    /// Scales every tree's chance to grow (0 = no trees).
    pub density: f32,
    /// (center xz, radius): no tree grows inside these (spawns, arenas).
    pub clearings: Vec<(Vec2, f32)>,
    /// No tree roots below this height (m): set it above the water line.
    pub shore: f32,
    /// (species, xz, seed, age in years): when any are given, exactly these
    /// trees grow and no others (for looking at a tree design side by side).
    pub specimens: Vec<(Species, Vec2, u32, f32)>,
    /// When set, the trees of each region come from here instead of the
    /// noise patches (the living world's plants, `living`).
    pub planted: Option<Planted>,
    /// Regions whose trees changed since they were grown: the Forest drops
    /// them (and the parts of their neighbours) from its cache before it
    /// next generates, so a remeshed chunk shows the new trees.
    pub stale: Option<Arc<Mutex<Vec<IVec2>>>>,
}

/// The trees rooted in one region, from outside the Forest.
pub type Planted = Arc<dyn Fn(IVec2) -> Vec<Plant> + Send + Sync>;

impl Default for TreeConfig {
    fn default() -> Self {
        Self { seed: 0, density: 1.0, clearings: Vec::new(), shore: 0.0, specimens: Vec::new(), planted: None, stale: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Species {
    Broadleaf,
    Pine,
    Palm,
}

/// One tree to grow: where its trunk meets the ground, and its seed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plant {
    pub species: Species,
    pub root: Vec3,
    pub seed: u32,
    /// Where it reaches: mostly up, leaning out toward open sky (away from
    /// the thick of the forest, so edge trees lean into clearings).
    pub light: Vec3,
    /// Years grown (broadleaves: 40 is the ~9 m mature tree).
    pub age: f32,
    /// How a living-world plant shows its Dials (flora R26); `None` for the
    /// noise-placed trees, grown as they always were.
    pub look: Option<Look>,
}

/// A living plant's looks (flora R26, D16): its archetype's grower draws
/// it at `height`, shaped by its `crown`, `branching` and `droop` Dials
/// (0..1), its leaf clumps scaled by `leaf`, in its leaf, bark and bloom
/// materials, with `fruits` fruits of `fruit_size` m. A climbing Vine
/// carries its `host` tree's root and drawn height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub archetype: Archetype,
    pub height: f32,
    pub leaf: f32,
    pub crown: f32,
    pub branching: f32,
    pub droop: f32,
    pub leaves: MaterialId,
    pub bark: MaterialId,
    pub bloom: MaterialId,
    pub fruits: u32,
    pub fruit_size: f32,
    pub host: Option<(Vec3, f32)>,
}

/// One candidate tree per cell this many meters across (jittered within it).
const CELL: f32 = REGION / 6.0;
/// Steepest ground (rise over run) a tree roots on: terrace risers stay bare.
const MAX_SLOPE: f32 = 0.6;
/// Chance of a palm per cell along the coast, even outside the forests.
const PALM_CHANCE: f32 = 0.2;

/// Decides where trees grow: forest patches, which species, which spots.
pub struct Scatter {
    forest: Fbm<Perlin>,
    pines: Perlin,
    seed: u32,
}

impl Scatter {
    pub fn new(seed: u32) -> Self {
        Self {
            forest: Fbm::<Perlin>::new(seed.wrapping_add(101)).set_octaves(3).set_frequency(0.011),
            pines: Perlin::new(seed.wrapping_add(102)),
            seed,
        }
    }

    /// How wooded the land is at (x, z): ~[-1, 1], forests where high.
    pub fn forest(&self, x: f32, z: f32) -> f32 {
        self.forest.get([x as f64, z as f64]) as f32
    }

    /// The trees of one region (pure: same inputs, same trees).
    pub fn plants(&self, generator: &dyn Generator, region: IVec2, config: &TreeConfig) -> Vec<Plant> {
        if let Some(planted) = &config.planted {
            return planted(region);
        }
        if !config.specimens.is_empty() {
            return config
                .specimens
                .iter()
                .filter(|(_, at, _, _)| region_of(Vec3::new(at.x, 0.0, at.y)) == region)
                .filter_map(|&(species, at, seed, age)| {
                    let (h, _) = generator.ground(at.x, at.y)?;
                    Some(Plant { species, root: Vec3::new(at.x, h - 0.08, at.y), seed, light: Vec3::Y, age, look: None })
                })
                .collect();
        }
        let n = (REGION / CELL) as i32;
        let mut out = Vec::new();
        for cz in 0..n {
            for cx in 0..n {
                let cell = region * n + IVec2::new(cx, cz);
                let mut rng = Rng(cell_seed(self.seed, cell));
                let x = (cell.x as f32 + rng.range(0.15, 0.85)) * CELL;
                let z = (cell.y as f32 + rng.range(0.15, 0.85)) * CELL;
                let (roll, pick, seed) = (rng.f(), rng.f(), rng.next());
                let age = age_of(rng.f(), rng.f());
                if config.clearings.iter().any(|(c, r)| c.distance(Vec2::new(x, z)) < *r) {
                    continue;
                }
                let Some((h, material)) = generator.ground(x, z).filter(|(h, _)| *h >= config.shore) else { continue };
                let forest = self.forest(x, z);
                let (species, chance) = match material {
                    // Palms line the beaches, a few even outside the forests.
                    mat::SAND => (Species::Palm, PALM_CHANCE + 0.25 * smoothstep(0.0, 0.4, forest)),
                    mat::SOIL => {
                        // Pines take over with altitude, in groves lower down.
                        let pine = smoothstep(16.0, 42.0, h) + 0.5 * self.pines.get([x as f64 * 0.02, z as f64 * 0.02]) as f32;
                        // Palms fringe the coast, giving way to grass trees inland.
                        let palm = 1.0 - smoothstep(config.shore + 2.0, config.shore + 6.0, h);
                        let species = if pick < palm {
                            Species::Palm
                        } else if pick < palm + (1.0 - palm) * pine {
                            Species::Pine
                        } else {
                            Species::Broadleaf
                        };
                        // Lone trees in the open; woods where the noise is high;
                        // thinning out toward the snow line.
                        let chance = if species == Species::Palm {
                            PALM_CHANCE + 0.25 * smoothstep(0.0, 0.4, forest)
                        } else {
                            (0.03 + 0.6 * smoothstep(-0.05, 0.35, forest)) * (1.0 - smoothstep(56.0, 72.0, h))
                        };
                        (species, chance)
                    }
                    _ => continue,
                };
                if roll >= chance * config.density {
                    continue;
                }
                // Footing: flat enough, and sunk to the lowest ground under
                // the trunk so it never floats on a slope.
                let mut low = h;
                let mut ok = true;
                for (dx, dz) in [(0.8, 0.0), (-0.8, 0.0), (0.0, 0.8), (0.0, -0.8)] {
                    match generator.ground(x + dx, z + dz) {
                        Some((g, _)) if (g - h).abs() <= MAX_SLOPE * 0.8 => low = low.min(g),
                        _ => ok = false,
                    }
                }
                if ok {
                    // Lean down the forest's density slope, toward the open.
                    let e = 3.0;
                    let slope = Vec2::new(self.forest(x + e, z) - self.forest(x - e, z), self.forest(x, z + e) - self.forest(x, z - e)) / (2.0 * e);
                    let open = -slope.normalize_or_zero() * (slope.length() / 0.012).min(1.0) * 0.45;
                    let light = Vec3::new(open.x, 1.0, open.y).normalize();
                    out.push(Plant { species, root: Vec3::new(x, low - 0.08, z), seed, light, age, look: None });
                }
            }
        }
        out
    }
}

/// A tree's age from two rolls: a few young ones, mostly mature, some old.
/// (Ancient trees aren't scattered yet.)
fn age_of(class: f32, within: f32) -> f32 {
    let (lo, hi) = if class < 0.15 {
        (10.0, 22.0)
    } else if class < 0.8 {
        (28.0, 55.0)
    } else {
        (65.0, 110.0)
    };
    lo + (hi - lo) * within
}

fn cell_seed(seed: u32, cell: IVec2) -> u32 {
    let mut h = seed.wrapping_mul(0x9e37_79b9) ^ (cell.x as u32).wrapping_mul(0x85eb_ca6b) ^ (cell.y as u32).wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h | 1
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The region (x, z) holding a point.
pub fn region_of(p: Vec3) -> IVec2 {
    (p.xz() / REGION).floor().as_ivec2()
}

// ── Parts ───────────────────────────────────────────────────────────────────

/// Thinnest limb the field is asked to hold (m): thinner ones would break
/// up into beads between samples.
const MIN_LIMB: f32 = 0.24;
/// How lumpy leaf clumps are (m): just enough to read as hand-cut, so each
/// clump stays one round lobe of the crown.
const LUMPS: f32 = 0.14;

#[derive(Clone, Copy, Debug)]
pub enum Form {
    /// A tapered capsule from `a` (radius `ra`) to `b` (radius `rb`).
    Limb { a: Vec3, b: Vec3, ra: f32, rb: f32 },
    /// A lumpy ellipsoid of foliage.
    Blob { center: Vec3, radii: Vec3 },
    /// A solid cone of needles from a round `base` up to the `apex`.
    Cone { base: Vec3, apex: Vec3, radius: f32 },
}

/// One solid piece of a tree, in world space, with its material and bounds.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub form: Form,
    pub material: MaterialId,
    pub lo: Vec3,
    pub hi: Vec3,
}

impl Part {
    pub fn new(form: Form, material: MaterialId) -> Self {
        let (lo, hi) = match form {
            Form::Limb { a, b, ra, rb } => (a.min(b) - ra.max(rb), a.max(b) + ra.max(rb)),
            Form::Blob { center, radii } => (center - radii - LUMPS, center + radii + LUMPS),
            Form::Cone { base, apex, radius } => (base.min(apex) - Vec3::splat(radius), base.max(apex) + Vec3::splat(radius)),
        };
        Self { form, material, lo, hi }
    }

    /// A sphere holding the whole part (at full detail).
    pub fn bounding_sphere(&self) -> (Vec3, f32) {
        match self.form {
            Form::Limb { a, b, ra, rb } => ((a + b) * 0.5, a.distance(b) * 0.5 + ra.max(rb).max(MIN_LIMB)),
            Form::Blob { center, radii } => (center, radii.max_element() + LUMPS),
            Form::Cone { base, apex, radius } => ((base + apex) * 0.5, (base.distance(apex) * 0.5).hypot(radius)),
        }
    }

    /// Signed distance (m, negative inside). Limbs are thickened to at least
    /// `min_r`.
    /// Exact only within `near` of the surface (beyond, the field clamps).
    pub fn distance(&self, p: Vec3, min_r: f32, near: f32, lumps: &Perlin) -> f32 {
        match self.form {
            Form::Limb { a, b, ra, rb } => {
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
                p.distance(a + ab * t) - (ra + (rb - ra) * t).max(min_r)
            }
            Form::Blob { center, radii } => {
                let smooth = (((p - center) / radii).length() - 1.0) * radii.min_element();
                if smooth.abs() > LUMPS + near {
                    return smooth;
                }
                let q = p * 0.9;
                smooth + LUMPS * lumps.get([q.x as f64, q.y as f64, q.z as f64]) as f32
            }
            Form::Cone { base, apex, radius } => {
                // Rounded off by ROUND (a smaller cone, grown back out), so
                // its rim is a bead the field can hold, not a knife edge
                // that breaks into specks.
                const ROUND: f32 = 0.2;
                let axis = apex - base;
                let up = axis / axis.length();
                let (base, height, radius) = (base + up * ROUND, axis.length() - 2.0 * ROUND, radius - ROUND);
                let v = p - base;
                let h = v.dot(up);
                let out = (v - up * h).length();
                // True distance to the cross-section (a triangle: the base
                // from the axis to the rim, the slant from the rim to the
                // apex), so the rounding takes the rim's edge off.
                let q = Vec2::new(out, h);
                let to = |a: Vec2, b: Vec2| {
                    let t = ((q - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
                    q.distance(a + (b - a) * t)
                };
                let edge = to(Vec2::ZERO, Vec2::new(radius, 0.0)).min(to(Vec2::new(radius, 0.0), Vec2::new(0.0, height)));
                let inside = h > 0.0 && out < radius * (1.0 - h / height);
                let cone = if inside { -edge } else { edge };
                // Never thinner than a limb, so the tip doesn't break into
                // specks between samples.
                let core = (out - min_r).max(-h).max(h - height);
                cone.min(core) - ROUND
            }
        }
    }
}

fn limb(parts: &mut Vec<Part>, a: Vec3, b: Vec3, ra: f32, rb: f32, material: MaterialId) {
    parts.push(Part::new(Form::Limb { a, b, ra, rb }, material));
}

// ── Growing ─────────────────────────────────────────────────────────────────

/// Grow one tree's parts with its root at `root`, reaching toward `light`
/// (mostly up, leaning toward open sky).
pub fn grow(parts: &mut Vec<Part>, species: Species, root: Vec3, seed: u32, light: Vec3, age: f32) {
    let mut rng = Rng(seed | 1);
    rng.next();
    match species {
        Species::Broadleaf => broadleaf::broadleaf(parts, root, &mut rng, light, age),
        Species::Pine => pine(parts, root, &mut rng, light),
        Species::Palm => palm(parts, root, &mut rng, light),
    }
}

/// Grow one plant: a noise-placed tree by its species' grower (`grow`), a
/// living plant by its archetype's (`archetypes`).
pub fn grow_plant(parts: &mut Vec<Part>, plant: &Plant) {
    match &plant.look {
        Some(look) => archetypes::grow(parts, plant, look),
        None => grow(parts, plant.species, plant.root, plant.seed, plant.light, plant.age),
    }
}

/// `dir` turned a random amount (up to `amount`) to a random side.
fn wander(rng: &mut Rng, dir: Vec3, amount: f32) -> Vec3 {
    let (u, v) = dir.any_orthonormal_pair();
    let a = rng.range(0.0, TAU);
    (dir + (u * a.cos() + v * a.sin()) * rng.range(0.0, amount)).normalize()
}

/// A conifer: a tall trunk that curves gently toward the light under
/// stacked cones of needles.
fn pine(parts: &mut Vec<Part>, root: Vec3, rng: &mut Rng, light: Vec3) {
    let height = rng.range(10.0, 16.0);
    let r0 = rng.range(0.24, 0.34);
    let lean = light.with_y(0.0) * 0.5 + Vec3::new(rng.range(-0.06, 0.06), 0.0, rng.range(-0.06, 0.06));
    let at = |t: f32| root + Vec3::Y * height * t + lean * height * t * t * 0.5;
    let segments = 4;
    for i in 0..segments {
        let (t0, t1) = (i as f32 / segments as f32, (i + 1) as f32 / segments as f32);
        let from = if i == 0 { at(t0) - Vec3::Y * 0.5 } else { at(t0) };
        limb(parts, from, at(t1 * 0.95), r0 * (1.0 - 0.85 * t0), r0 * (1.0 - 0.85 * t1), mat::BARK);
    }

    let tiers = 5 + rng.next() % 4;
    let skirt = rng.range(2.2, 3.0) * (height / 13.0).sqrt();
    let base = height * rng.range(0.2, 0.28);
    let step = (height - base) / tiers as f32;
    for i in 0..tiers {
        let t = i as f32 / tiers as f32;
        let y = base + step * i as f32 * 0.92;
        let apex = if i + 1 == tiers { height } else { y + step * 1.9 };
        let radius = skirt * (1.0 - t * 0.8) * rng.range(0.9, 1.08);
        parts.push(Part::new(Form::Cone { base: at(y / height), apex: at(apex / height), radius }, mat::NEEDLES));
    }
}

/// A beach palm: a trunk curving out toward the open sky, topped with
/// drooping fronds around a few coconuts.
fn palm(parts: &mut Vec<Part>, root: Vec3, rng: &mut Rng, light: Vec3) {
    let height = rng.range(6.0, 9.0);
    let az = rng.range(0.0, TAU);
    let toward = (light.with_y(0.0) * 3.0 + Vec3::new(az.cos(), 0.0, az.sin())).normalize_or(Vec3::X);
    let lean = toward * rng.range(1.0, 2.6);
    let at = |t: f32| root + Vec3::Y * height * t + lean * t * t;
    let radius = |t: f32| 0.26 - 0.08 * t;
    let segments = 6;
    for i in 0..segments {
        let (t0, t1) = (i as f32 / segments as f32, (i + 1) as f32 / segments as f32);
        let from = if i == 0 { at(t0) - Vec3::Y * 0.5 } else { at(t0) };
        limb(parts, from, at(t1), radius(t0), radius(t1), mat::PALM_BARK);
    }
    let crown = at(1.0);
    for i in 0..3 {
        let a = i as f32 * TAU / 3.0 + rng.range(-0.3, 0.3);
        let at = crown + Vec3::new(a.cos(), 0.0, a.sin()) * 0.2 - Vec3::Y * 0.2;
        parts.push(Part::new(Form::Blob { center: at, radii: Vec3::splat(0.2) }, mat::BARK));
    }

    let fronds = 8 + rng.next() % 3;
    let az0 = rng.range(0.0, TAU);
    for k in 0..fronds {
        let a = az0 + k as f32 * TAU / fronds as f32 + rng.range(-0.25, 0.25);
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let (len, lift) = (rng.range(2.8, 3.8), rng.range(0.35, 0.8));
        // Rises a little, then arcs over and droops.
        let spine = |s: f32| crown + out * len * s + Vec3::Y * len * (lift * s - (lift + 0.6) * s * s);
        let n = 5;
        for i in 0..n {
            let (s0, s1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            limb(parts, spine(s0), spine(s1), 0.24 - 0.08 * s0, 0.24 - 0.08 * s1, mat::FRONDS);
        }
    }
}

// ── The forest generator ────────────────────────────────────────────────────

/// Trees are placed by (seed, region) in squares this many meters across.
pub const REGION: f32 = 32.0;
/// How far (m) a tree's parts can reach horizontally from its root.
pub const REACH: f32 = 10.0;
/// Regions kept around (generation asks for the same regions over and over,
/// once per chunk in each column).
const CACHE_LIMIT: usize = 4096;
/// Closest two trees may come (m): enough empty samples between them that
/// their surfaces never merge, so each tree is its own piece of the field.
const GAP: f32 = 0.6;

/// A candidate tree, grown: its parts and a cover of bounding spheres used
/// to keep trees apart.
struct Grown {
    plant: Plant,
    parts: Vec<Part>,
    spheres: Vec<(Vec3, f32)>,
    lo: Vec3,
    hi: Vec3,
}

impl Grown {
    fn new(plant: Plant) -> Self {
        let mut parts = Vec::new();
        grow_plant(&mut parts, &plant);
        let spheres = parts.iter().map(Part::bounding_sphere).collect();
        let lo = parts.iter().fold(Vec3::MAX, |lo, p| lo.min(p.lo));
        let hi = parts.iter().fold(Vec3::MIN, |hi, p| hi.max(p.hi));
        Self { plant, parts, spheres, lo, hi }
    }

    /// Do two trees come within `GAP` of each other anywhere?
    fn touches(&self, other: &Grown) -> bool {
        if (self.lo - GAP).cmpgt(other.hi).any() || (self.hi + GAP).cmplt(other.lo).any() {
            return false;
        }
        self.spheres.iter().any(|(a, ra)| other.spheres.iter().any(|(b, rb)| a.distance_squared(*b) < (ra + rb + GAP).powi(2)))
    }

    /// Which of two touching trees grows: a fixed order (by seed), so every
    /// region makes the same call.
    /// (Living plants: the taller one, so a canopy tree hides the
    /// seedlings under it, not the other way round.)
    fn outranks(&self, other: &Grown) -> bool {
        let h = |g: &Grown| g.plant.look.map_or(0, |l| l.height.to_bits());
        (h(self), self.plant.seed, self.plant.root.x.to_bits()) > (h(other), other.plant.seed, other.plant.root.x.to_bits())
    }
}

impl Grown {
    /// Grass and Vines grow whatever they touch: a tuft under a crown, a
    /// vine up its host (flora R28, R29). They neither block nor are blocked.
    fn yields(&self) -> bool {
        self.plant.look.is_some_and(|l| matches!(l.archetype, Archetype::Grass | Archetype::Vine))
    }
}

#[derive(Default)]
struct Cache {
    /// Every tree that could grow in a region.
    candidates: HashMap<IVec2, Arc<Vec<Grown>>>,
    /// The parts of the trees that do (in no one's way).
    parts: HashMap<IVec2, Arc<Vec<Part>>>,
}

/// Wraps a generator and grows trees on its ground (see the module docs).
pub struct Forest<G> {
    inner: G,
    scatter: Scatter,
    config: TreeConfig,
    lumps: Perlin,
    cache: Mutex<Cache>,
}

impl<G: Generator> Forest<G> {
    pub fn new(inner: G, config: TreeConfig) -> Self {
        Self {
            scatter: Scatter::new(config.seed),
            lumps: Perlin::new(config.seed.wrapping_add(103)),
            inner,
            config,
            cache: Mutex::new(Cache::default()),
        }
    }

    /// Drop regions whose trees changed (`TreeConfig::stale`) from the
    /// cache: their candidates, and the parts of every region they reach.
    fn forget_stale(&self) {
        let Some(stale) = &self.config.stale else { return };
        let regions = std::mem::take(&mut *stale.lock().unwrap());
        if regions.is_empty() {
            return;
        }
        let mut cache = self.cache.lock().unwrap();
        for r in regions {
            cache.candidates.remove(&r);
            for z in -1..=1 {
                for x in -1..=1 {
                    cache.parts.remove(&(r + IVec2::new(x, z)));
                }
            }
        }
    }

    fn candidates(&self, region: IVec2) -> Arc<Vec<Grown>> {
        if let Some(c) = self.cache.lock().unwrap().candidates.get(&region) {
            return c.clone();
        }
        let grown = Arc::new(self.scatter.plants(&self.inner, region, &self.config).into_iter().map(Grown::new).collect::<Vec<_>>());
        let mut cache = self.cache.lock().unwrap();
        if cache.candidates.len() >= CACHE_LIMIT {
            cache.candidates.clear();
        }
        cache.candidates.insert(region, grown.clone());
        grown
    }

    /// The candidates of a region and its 8 neighbours (the region itself is
    /// [4]): every tree that could reach into it.
    fn neighbourhood(&self, region: IVec2) -> Vec<Arc<Vec<Grown>>> {
        let mut near = Vec::new();
        for z in -1..=1 {
            for x in -1..=1 {
                near.push(self.candidates(region + IVec2::new(x, z)));
            }
        }
        near
    }

    /// Where trees root in a region (only those that grow).
    pub fn plants(&self, region: IVec2) -> Vec<Plant> {
        self.growing(region, |g| g.plant)
    }

    /// The trees that grow in a region: every candidate that doesn't touch a
    /// higher-ranked candidate. Ranking against all candidates (grown or not)
    /// keeps this local: a region only looks at its neighbours, and every
    /// region agrees.
    /// A climbing vine grows only while its host tree does (so it never
    /// coils round empty air); its host may root in the next region over.
    fn growing<T>(&self, region: IVec2, f: impl Fn(&Grown) -> T) -> Vec<T> {
        let near = self.neighbourhood(region);
        near[4].iter().filter(|a| Self::clear(a, &near) && self.host_grows(a, &near)).map(f).collect()
    }

    /// Does no higher-ranked candidate in `near` crowd `a` out?
    fn clear(a: &Grown, near: &[Arc<Vec<Grown>>]) -> bool {
        a.yields() || !near.iter().flat_map(|c| c.iter()).any(|b| !std::ptr::eq(a, b) && !b.yields() && b.outranks(a) && b.touches(a))
    }

    fn host_grows(&self, a: &Grown, near: &[Arc<Vec<Grown>>]) -> bool {
        let Some((at, _)) = a.plant.look.and_then(|l| l.host) else { return true };
        let Some(host) = near.iter().flat_map(|c| c.iter()).find(|b| (b.plant.root.xz() - at.xz()).length_squared() < 0.01 && !b.yields()) else { return false };
        Self::clear(host, &self.neighbourhood(region_of(host.plant.root)))
    }

    /// Every part of every tree growing in a region (world space).
    pub fn parts(&self, region: IVec2) -> Arc<Vec<Part>> {
        if let Some(parts) = self.cache.lock().unwrap().parts.get(&region) {
            return parts.clone();
        }
        let parts = Arc::new(self.growing(region, |g| g.parts.clone()).concat());
        let mut cache = self.cache.lock().unwrap();
        if cache.parts.len() >= CACHE_LIMIT {
            cache.parts.clear();
        }
        cache.parts.insert(region, parts.clone());
        parts
    }
}

impl<G: Generator> Generator for Forest<G> {
    fn generate(&self, chunk: IVec3, voxel: f32) -> ChunkData {
        self.forget_stale();
        let mut data = self.inner.generate(chunk, voxel);
        let origin = chunk_origin(chunk).as_vec3() * voxel;
        let min_r = MIN_LIMB.max(voxel * 0.75);
        let margin = DENSITY_RANGE * voxel + min_r;
        // The trees are rasterized one sample past the chunk on every side,
        // so each sample's neighbours are known (see `isolated`).
        let grid_origin = origin - Vec3::splat(voxel);
        let (lo, hi) = (grid_origin - margin, grid_origin + (GRID - 1) as f32 * voxel + margin);
        let (r0, r1) = (region_of(lo - REACH), region_of(hi + REACH));
        let mut grid: Option<Vec<(i8, MaterialId)>> = None;
        for rz in r0.y..=r1.y {
            for rx in r0.x..=r1.x {
                for part in self.parts(IVec2::new(rx, rz)).iter() {
                    if part.lo.cmple(hi).all() && part.hi.cmpge(lo).all() {
                        let grid = grid.get_or_insert_with(|| vec![(i8::MIN, AIR); GRID * GRID * GRID]);
                        rasterize(grid, grid_origin, voxel, part, min_r, margin, &self.lumps);
                    }
                }
            }
        }
        let Some(grid) = grid else { return data };
        for y in 0..SAMPLES as i32 {
            for z in 0..SAMPLES as i32 {
                for x in 0..SAMPLES as i32 {
                    let l = IVec3::new(x, y, z);
                    let (q, m) = grid[grid_index(l + 1)];
                    if q > data.get(l).0 && !(q > 0 && isolated(&grid, l + 1)) {
                        data.set(l, q, m);
                    }
                }
            }
        }
        data.compact()
    }

    fn ground(&self, x: f32, z: f32) -> Option<(f32, MaterialId)> {
        self.inner.ground(x, z)
    }
}

/// Samples per side of the grid trees are rasterized into: the chunk's,
/// plus one more on each side.
const GRID: usize = SAMPLES + 2;

fn grid_index(g: IVec3) -> usize {
    g.x as usize + g.z as usize * GRID + g.y as usize * GRID * GRID
}

/// A solid tree sample with no face neighbour more than a sliver: it would
/// be drawn as a speck floating free of its tree (where a thin rim or limb
/// slips between samples), so it isn't written at all. Only the trees decide
/// this, so the chunks sharing a border sample always agree.
fn isolated(grid: &[(i8, MaterialId)], g: IVec3) -> bool {
    const FACES: [IVec3; 6] = [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z];
    FACES.iter().all(|d| {
        let n = g + *d;
        n.cmplt(IVec3::ZERO).any() || n.cmpge(IVec3::splat(GRID as i32)).any() || grid[grid_index(n)].0 <= SLIVER
    })
}

/// Union one part into the grid (where it's denser, it wins).
fn rasterize(grid: &mut [(i8, MaterialId)], origin: Vec3, voxel: f32, part: &Part, min_r: f32, margin: f32, lumps: &Perlin) {
    let lo = ((part.lo - margin - origin) / voxel).ceil().as_ivec3().max(IVec3::ZERO);
    let hi = ((part.hi + margin - origin) / voxel).floor().as_ivec3().min(IVec3::splat(GRID as i32 - 1));
    for y in lo.y..=hi.y {
        for z in lo.z..=hi.z {
            for x in lo.x..=hi.x {
                let l = IVec3::new(x, y, z);
                let cell = &mut grid[grid_index(l)];
                if cell.0 == i8::MAX {
                    continue;
                }
                // The box includes extra room for thickened limbs. Blob
                // noise can only affect samples within the density band
                // plus its own amplitude (accounted for by distance).
                let q = quantize(-part.distance(origin + l.as_vec3() * voxel, min_r, DENSITY_RANGE * voxel, lumps) / voxel);
                if q > cell.0 {
                    *cell = (q, part.material);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::{Flat, Hills};
    use crate::mesher::MeshSettings;
    use crate::palette::Palette;
    use crate::query::{Brush, Shape};
    use crate::terrain::Terrain;

    /// A living plant's look with these shape Dials.
    fn living(archetype: Archetype, height: f32, crown: f32, branching: f32, droop: f32) -> Look {
        let (leaves, bark, bloom) = (mat::plant_leaf(3, 0), mat::PLANT_BARK, mat::PLANT_BLOOM);
        Look { archetype, height, leaf: 1.3, crown, branching, droop, leaves, bark, bloom, fruits: 4, fruit_size: 0.3, host: None }
    }

    #[test]
    fn every_archetype_grows_within_reach_of_its_root_and_up_to_its_height() {
        let root = Vec3::new(5.0, 2.0, -3.0);
        for (archetype, height) in [(Archetype::Grass, 0.8), (Archetype::Flower, 1.2), (Archetype::Bush, 3.5), (Archetype::Tree, 30.0), (Archetype::Tree, 3.0), (Archetype::Vine, 0.6)] {
            for crown in [0.0, 0.3, 0.6, 0.9] {
                for (branching, droop) in [(0.0, 0.0), (1.0, 1.0)] {
                    let look = living(archetype, height, crown, branching, droop);
                    let mut parts = Vec::new();
                    grow_plant(&mut parts, &Plant { species: Species::Broadleaf, root, seed: 7, light: Vec3::Y, age: 40.0, look: Some(look) });
                    assert!(!parts.is_empty(), "{look:?}");
                    for p in &parts {
                        let out = (p.lo - root).abs().max((p.hi - root).abs());
                        assert!(out.x <= REACH && out.z <= REACH, "{look:?} reaches {out}");
                    }
                    let top = parts.iter().fold(f32::MIN, |t, p| t.max(p.hi.y)) - root.y;
                    assert!(top > height * 0.6 && top < height * 1.6 + 1.0, "{look:?} tops out at {top}");
                    let lumps = Perlin::new(1);
                    let above = root + Vec3::new(0.3, top + 1.0, 0.2);
                    assert!(parts.iter().all(|p| p.distance(above, MIN_LIMB, 1.0, &lumps) > 0.0), "{look:?} is solid above its top");
                }
            }
        }
    }

    #[test]
    fn a_vine_coils_up_its_host_and_a_tree_crown_shape_changes_its_outline() {
        let root = Vec3::ZERO;
        let mut look = living(Archetype::Vine, 12.0, 0.5, 0.5, 0.5);
        look.host = Some((Vec3::new(2.0, 0.0, 0.0), 14.0));
        let mut parts = Vec::new();
        grow_plant(&mut parts, &Plant { species: Species::Broadleaf, root, seed: 3, light: Vec3::Y, age: 40.0, look: Some(look) });
        let top = parts.iter().fold(f32::MIN, |t, p| t.max(p.hi.y));
        assert!(top > 10.0, "climbed to {top}");
        // Spire, dome, umbrella, column: different widths at mid height.
        let widths: Vec<f32> = [0.1, 0.4, 0.7, 0.9]
            .iter()
            .map(|&crown| {
                let mut parts = Vec::new();
                grow_plant(&mut parts, &Plant { species: Species::Broadleaf, root, seed: 3, light: Vec3::Y, age: 40.0, look: Some(living(Archetype::Tree, 15.0, crown, 0.5, 0.3)) });
                let (lo, hi) = parts.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p.lo), hi.max(p.hi)));
                (hi.x - lo.x).max(hi.z - lo.z) / (hi.y - lo.y)
            })
            .collect();
        for i in 0..widths.len() {
            for j in 0..i {
                assert!((widths[i] - widths[j]).abs() > 0.05, "crowns {j} and {i} have the same outline: {widths:?}");
            }
        }
    }

    #[test]
    fn regions_regrow_identically() {
        let forest = Forest::new(Hills::new(7), TreeConfig { seed: 7, ..default() });
        let mut total = 0;
        for r in [IVec2::new(0, 0), IVec2::new(-3, 2), IVec2::new(5, -4)] {
            let a = forest.plants(r);
            assert_eq!(a, forest.plants(r));
            total += a.len();
        }
        assert!(total > 0, "no trees at all");
    }

    #[test]
    fn trees_root_on_dry_gentle_ground_inside_their_region() {
        let config = TreeConfig { seed: 7, shore: 1.5, ..default() };
        let forest = Forest::new(Hills::new(7), config.clone());
        for z in -4..4 {
            for x in -4..4 {
                let r = IVec2::new(x, z);
                for p in forest.plants(r) {
                    assert_eq!(region_of(p.root), r);
                    let (h, m) = forest.ground(p.root.x, p.root.z).expect("rooted on nothing");
                    assert!(h >= config.shore, "{p:?} under water");
                    assert!(p.root.y <= h, "{p:?} floats above {h}");
                    if m == mat::SAND {
                        assert_eq!(p.species, Species::Palm, "{p:?} on sand");
                    }
                    if p.species == Species::Palm {
                        assert!(h < config.shore + 6.0, "{p:?}: a palm far from the shore");
                    }
                }
            }
        }
    }

    #[test]
    fn neighbouring_trees_never_touch() {
        let forest = Forest::new(Hills::new(7), TreeConfig { seed: 7, density: 3.0, ..default() });
        let mut trees = Vec::new();
        for z in -3..1 {
            for x in -3..1 {
                trees.extend(forest.plants(IVec2::new(x, z)).into_iter().map(Grown::new));
            }
        }
        assert!(trees.len() > 50, "only {} trees", trees.len());
        for (i, a) in trees.iter().enumerate() {
            for b in &trees[i + 1..] {
                assert!(!a.touches(b), "{:?} touches {:?}", a.plant.root, b.plant.root);
            }
        }
    }

    #[test]
    fn clearings_stay_clear() {
        let config = TreeConfig { seed: 7, clearings: vec![(Vec2::ZERO, 20.0)], density: 10.0, ..default() };
        let forest = Forest::new(Hills::new(7), config);
        for z in -2..2 {
            for x in -2..2 {
                for p in forest.plants(IVec2::new(x, z)) {
                    assert!(p.root.xz().length() >= 20.0, "{p:?} in the clearing");
                }
            }
        }
    }

    #[test]
    fn every_species_grows_a_rooted_tree_of_tree_materials() {
        let lumps = Perlin::new(1);
        for (i, species) in [Species::Broadleaf, Species::Pine, Species::Palm].into_iter().enumerate() {
            for seed in 0..20 {
                let mut parts = Vec::new();
                let root = Vec3::new(1.0, 2.0, 3.0);
                grow(&mut parts, species, root, seed * 31 + i as u32, Vec3::Y, 40.0);
                assert!(parts.len() > 5, "{species:?}");
                assert!(parts.iter().all(|p| mat::is_tree(p.material)));
                // Something solid runs from below the ground up the trunk.
                assert!(parts.iter().any(|p| p.distance(root - Vec3::Y * 0.3, MIN_LIMB, 1.0, &lumps) < 0.0), "{species:?} not rooted");
                assert!(parts.iter().any(|p| p.distance(root + Vec3::Y * 0.4, MIN_LIMB, 1.0, &lumps) < 0.0), "{species:?} no trunk");
                let top = parts.iter().map(|p| p.hi.y).fold(f32::MIN, f32::max);
                assert!(top > root.y + 5.0, "{species:?} only {} tall", top - root.y);
            }
        }
    }

    #[test]
    fn the_forest_writes_trunks_into_the_field() {
        let forest = Forest::new(Hills::new(7), TreeConfig { seed: 7, ..default() });
        let voxel = 0.25;
        let mut checked = 0;
        for x in -3..3 {
            for p in forest.plants(IVec2::new(x, 0)) {
                let g = ((p.root + Vec3::Y * 0.25) / voxel).round().as_ivec3();
                let c = chunk_of(g);
                let (q, m) = forest.generate(c, voxel).get(g - chunk_origin(c));
                assert!(q > 0 && (mat::is_tree(m) || mat::is_ground(m)), "{p:?}: {q} {m}");
                // A little higher it's surely trunk.
                let g = ((p.root + Vec3::Y * 0.6) / voxel).round().as_ivec3();
                let c = chunk_of(g);
                let (q, m) = forest.generate(c, voxel).get(g - chunk_origin(c));
                assert!(q > 0 && mat::is_tree(m), "{p:?}: no trunk ({q} {m})");
                checked += 1;
            }
        }
        assert!(checked > 0);
    }

    /// A flat world, fully loaded around the origin (0.25 m voxels).
    fn flat_world(ground: f32) -> Terrain {
        let palette = Palette::default();
        let mut terrain = Terrain::new(Arc::new(Flat { height: ground }), MeshSettings { voxel_size: 0.25, interpolation: 1.0 });
        for z in -1..=0 {
            for y in -1..=0 {
                for x in -1..=0 {
                    terrain.load_now(IVec3::new(x, y, z), &palette);
                }
            }
        }
        terrain
    }

    #[test]
    fn chopping_through_a_trunk_drops_the_top_as_debris() {
        let ground = 2.0;
        let mut terrain = flat_world(ground);
        // A trunk standing in the ground.
        let trunk = Shape::Box { center: Vec3::new(-4.0, ground + 1.5, -4.0), half: Vec3::new(0.35, 2.0, 0.35), rotation: Quat::IDENTITY };
        assert!(terrain.sculpt(trunk, Brush::Add(mat::BARK)));
        // A notch halfway through: still standing.
        let notch = |x: f32| Shape::Box { center: Vec3::new(x, ground + 1.5, -4.0), half: Vec3::new(0.32, 0.25, 0.6), rotation: Quat::IDENTITY };
        assert!(terrain.sculpt(notch(-4.3), Brush::Remove));
        assert!(terrain.debris.is_empty(), "a notch felled it");
        // Through: the top falls.
        assert!(terrain.sculpt(notch(-3.7), Brush::Remove));
        assert_eq!(terrain.debris.len(), 1);
        let piece = &terrain.debris[0].samples;
        assert!(piece.len() > 50);
        assert!(piece.iter().all(|(p, m)| p.y > ground + 1.5 && *m == mat::BARK));
        assert!(terrain.density(Vec3::new(-4.0, ground + 2.8, -4.0)) < 0.0, "the top is gone");
        assert!(terrain.density(Vec3::new(-4.0, ground + 0.6, -4.0)) > 0.0, "the stump stays");
        // Digging plain ground drops nothing.
        assert!(terrain.sculpt(Shape::Sphere { center: Vec3::new(3.0, ground, 3.0), radius: 1.0 }, Brush::Remove));
        assert_eq!(terrain.debris.len(), 1);
    }

    #[test]
    fn felled_trees_leave_nothing_floating() {
        let palette = Palette::default();
        let settings = MeshSettings { voxel_size: 0.25, interpolation: 1.0 };
        let mut terrain = Terrain::new(Arc::new(Forest::new(Hills::new(7), TreeConfig { seed: 7, ..default() })), settings);
        let forest = Forest::new(Hills::new(7), TreeConfig { seed: 7, ..default() });
        let mut felled = 0;
        let mut leftovers = Vec::new();
        for region in [IVec2::new(-2, -3), IVec2::new(-1, -3), IVec2::new(-4, -6), IVec2::new(3, 4), IVec2::new(-5, -6)] {
            for plant in forest.plants(region).into_iter().take(6) {
                let tree = Grown::new(plant);
                let (lo, hi) = ((tree.lo / 0.25).floor().as_ivec3() - 4, (tree.hi / 0.25).ceil().as_ivec3() + 4);
                let (c0, c1) = (chunk_of(lo) - 1, chunk_of(hi) + 1);
                for y in c0.y..=c1.y {
                    for z in c0.z..=c1.z {
                        for x in c0.x..=c1.x {
                            terrain.load_now(IVec3::new(x, y, z), &palette);
                        }
                    }
                }
                // Specks already loose in an untouched tree (or a neighbour)
                // aren't the felling's doing.
                terrain.drop_floating(lo, hi);
                let before = terrain.debris.len();
                let cut = Shape::Box { center: plant.root + Vec3::Y * 1.2, half: Vec3::new(1.2, 0.3, 1.2), rotation: Quat::IDENTITY };
                assert!(terrain.sculpt(cut, Brush::Remove));
                if terrain.debris.len() > before {
                    felled += 1;
                    // Nothing of the tree may stay drawn above the cut, not
                    // even a sliver at its old surface.
                    let lumps = Perlin::new(7u32.wrapping_add(103));
                    let mut ghosts = 0;
                    for y in lo.y..=hi.y {
                        for z in lo.z..=hi.z {
                            for x in lo.x..=hi.x {
                                let g = IVec3::new(x, y, z);
                                let p = g.as_vec3() * 0.25;
                                if p.y < plant.root.y + 1.6 {
                                    continue;
                                }
                                let Some((q, m)) = terrain.sample(g) else { continue };
                                if q > 0 && mat::is_tree(m) && tree.parts.iter().any(|part| part.distance(p, MIN_LIMB, 1.0, &lumps) < 0.2) {
                                    ghosts += 1;
                                }
                            }
                        }
                    }
                    if ghosts > 0 {
                        leftovers.push((plant.species, plant.root, ghosts));
                    }
                }
                // Sweep the whole tree: nothing loose may be left.
                let left = terrain.drop_floating(lo, hi);
                if left > 0 {
                    leftovers.push((plant.species, plant.root, left));
                }
            }
        }
        assert!(felled >= 10, "only {felled} felled");
        assert!(leftovers.is_empty(), "left behind (species, root, pieces or ghost samples): {leftovers:?}");
    }

    /// Untouched trees are all one piece: no limb or leaf comes out of
    /// generation already floating.
    #[test]
    fn untouched_trees_have_no_loose_pieces() {
        let palette = Palette::default();
        let settings = MeshSettings { voxel_size: 0.25, interpolation: 1.0 };
        let mut terrain = Terrain::new(Arc::new(Forest::new(Hills::new(7), TreeConfig { seed: 7, ..default() })), settings);
        let forest = Forest::new(Hills::new(7), TreeConfig { seed: 7, ..default() });
        let (mut trees, mut loose) = (0, 0);
        for z in -6..-2 {
            for x in -3..1 {
                for plant in forest.plants(IVec2::new(x, z)).into_iter().take(3) {
                    let tree = Grown::new(plant);
                    let (lo, hi) = ((tree.lo / 0.25).floor().as_ivec3() - 4, (tree.hi / 0.25).ceil().as_ivec3() + 4);
                    let (c0, c1) = (chunk_of(lo) - 1, chunk_of(hi) + 1);
                    for y in c0.y..=c1.y {
                        for z in c0.z..=c1.z {
                            for x in c0.x..=c1.x {
                                terrain.load_now(IVec3::new(x, y, z), &palette);
                            }
                        }
                    }
                    trees += 1;
                    loose += terrain.drop_floating(lo, hi);
                }
            }
        }
        assert!(trees > 20);
        let found: Vec<_> = terrain.debris.iter().map(|d| (d.samples.len(), d.samples[0])).collect();
        assert_eq!(loose, 0, "{trees} trees, loose pieces (size, first sample): {found:?}");
    }

    /// Triangles in a full view, by level of detail, with and without trees.
    /// `cargo test --release -p facet view_triangles -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn view_triangles() {
        let palette = Palette::default();
        let config = crate::terrain::TerrainConfig::default();
        let forest = Forest::new(Hills::new(7), TreeConfig { seed: 7, shore: 1.5, ..default() });
        let hills = Hills::new(7);
        let anchor = Vec3::new(-44.0, 15.0, -84.0);
        let keys = crate::terrain::layout(anchor, 0.25, &config);
        for (name, g) in [("hills", &hills as &dyn Generator), ("forest", &forest as &dyn Generator)] {
            let mut by_lod = [0usize; 4];
            let t = std::time::Instant::now();
            for k in &keys {
                let voxel = 0.25 * (1 << k.lod) as f32;
                let d = g.generate(k.pos, voxel);
                by_lod[k.lod as usize] += crate::mesher::mesh_chunk(&d, k.pos, &palette, MeshSettings { voxel_size: voxel, interpolation: 1.0 }).triangles.len();
            }
            println!("{name}: triangles by lod {by_lod:?} = {:.2}M ({:?})", by_lod.iter().sum::<usize>() as f32 / 1e6, t.elapsed());
        }
    }

    /// `cargo test --release -p facet tree_perf -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn tree_perf() {
        use std::time::Instant;
        let palette = Palette::default();
        let settings = MeshSettings { voxel_size: 0.25, interpolation: 1.0 };
        let forest = Forest::new(Hills::new(7), TreeConfig { seed: 7, ..default() });
        let hills = Hills::new(7);
        // A wooded patch: chunks around a tree.
        let tree = forest.plants(IVec2::new(-2, -3))[0];
        let center = chunk_of((tree.root / 0.25).as_ivec3());
        for (name, g) in [("hills", &hills as &dyn Generator), ("forest", &forest as &dyn Generator)] {
            let (mut gen_t, mut mesh_t, mut tris, mut n) = (0.0, 0.0, 0, 0);
            for y in -1..=2 {
                for z in -2..=2 {
                    for x in -2..=2 {
                        let c = center + IVec3::new(x, y, z);
                        let t = Instant::now();
                        let d = g.generate(c, 0.25);
                        gen_t += t.elapsed().as_secs_f32();
                        let t = Instant::now();
                        tris += crate::mesher::mesh_chunk(&d, c, &palette, settings).triangles.len();
                        mesh_t += t.elapsed().as_secs_f32();
                        n += 1;
                    }
                }
            }
            println!("{name}: {n} chunks, gen {:.2} ms/chunk, mesh {:.2} ms/chunk, {} tris/chunk", gen_t * 1e3 / n as f32, mesh_t * 1e3 / n as f32, tris / n);
        }
        // Cutting: a slash low on the trunk, and one up in the crown.
        let mut terrain = Terrain::new(Arc::new(Forest::new(Hills::new(7), TreeConfig { seed: 7, ..default() })), settings);
        for y in -1..=2 {
            for z in -2..=2 {
                for x in -2..=2 {
                    terrain.load_now(center + IVec3::new(x, y, z), &palette);
                }
            }
        }
        for (name, at) in [("trunk", tree.root + Vec3::Y * 1.0), ("crown", tree.root + Vec3::Y * 7.0)] {
            let t = Instant::now();
            terrain.sculpt(Shape::Sphere { center: at, radius: 0.3 }, Brush::Remove);
            println!("cut {name}: {:.2} ms", t.elapsed().as_secs_f32() * 1e3);
        }
    }

    /// A 3x3 bark column standing in the ground, cut through at `layer`
    /// (sample height) except for what `keep` puts back there.
    fn column(keep: impl Fn(&mut Terrain, IVec3)) -> Terrain {
        let mut terrain = flat_world(2.0);
        let (layer, base) = (14, IVec3::new(8, 0, 8));
        for y in 6..=24 {
            for z in 0..3 {
                for x in 0..3 {
                    terrain.set_sample(base + IVec3::new(x, y, z), quantize(2.0), mat::BARK);
                }
            }
        }
        for z in 0..3 {
            for x in 0..3 {
                terrain.set_sample(base + IVec3::new(x, layer, z), quantize(-1.0), mat::BARK);
            }
        }
        keep(&mut terrain, base + IVec3::new(1, layer, 1));
        terrain.drop_floating(base + IVec3::new(-1, layer - 1, -1), base + IVec3::new(3, layer + 1, 3));
        terrain
    }

    #[test]
    fn a_tree_falls_once_it_visibly_parts() {
        // Cut clean through: falls.
        assert_eq!(column(|_, _| {}).debris.len(), 1);
        // A full sample left in the cut: a visible neck, so it stands.
        assert_eq!(column(|t, g| t.set_sample(g, quantize(2.0), mat::BARK)).debris.len(), 0);
        // A sliver of a sample: drawn a few cm thick, it can't hold the tree.
        let t = column(|t, g| t.set_sample(g, 5, mat::BARK));
        assert_eq!(t.debris.len(), 1);
        assert!(t.debris[0].samples.len() > 9 * 9, "the top fell");
        // A full sample in the cut that only meets the trunk above and below
        // at its edges: drawn as a separate blob, so the tree falls.
        let t = column(|t, g| {
            t.set_sample(g, quantize(2.0), mat::BARK);
            t.set_sample(g + IVec3::Y, quantize(-1.0), mat::BARK);
            t.set_sample(g - IVec3::Y, quantize(-1.0), mat::BARK);
        });
        assert!(!t.debris.is_empty(), "held up by an edge contact");
    }

    #[test]
    #[ignore]
    fn tree_materials() {
        use crate::field::{ChunkData, SAMPLES3};
        let forest = Forest::new(Hills::new(7), TreeConfig { seed: 7, shore: 1.5, ..default() });
        let mut trees = 0;
        for z in -2..2 { for x in -2..2 { trees += forest.plants(IVec2::new(x, z)).len(); } }
        let (mut wood, mut leaves) = (0usize, 0usize);
        for z in -8..8 { for x in -8..8 { for y in -3..8 {
            if let ChunkData::Dense(d) = forest.generate(IVec3::new(x, y, z), 0.25) {
                for i in 0..SAMPLES3 {
                    if d.density[i] > 0 {
                        let m = d.material[i];
                        if matches!(m, mat::WOOD | mat::BARK | mat::PALM_BARK) { wood += 1 } else if mat::is_tree(m) { leaves += 1 }
                    }
                }
            }
        } } }
        let (w, l) = (wood as f32 / trees.max(1) as f32, leaves as f32 / trees.max(1) as f32);
        eprintln!("{trees} trees: per tree {w:.0} wood samples ({:.0} Wood), {l:.0} leaf samples ({:.0} Leaves)", w * mat::yield_of(mat::BARK), l * mat::yield_of(mat::LEAVES[0]));
    }

    /// Each species' size against its art brief (art/subjects/*/notes.md):
    /// height, crown width and the clear trunk under the crown (broadleaves
    /// by age).
    /// `cargo test -p facet tree_dimensions -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn tree_dimensions() {
        let kinds = [(Species::Broadleaf, 5.0), (Species::Broadleaf, 15.0), (Species::Broadleaf, 40.0), (Species::Broadleaf, 90.0), (Species::Pine, 40.0), (Species::Palm, 40.0)];
        for (species, age) in kinds {
            let (mut height, mut width, mut clear, mut trunk, mut n) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), 0);
            for seed in 1..=40 {
                let mut parts = Vec::new();
                grow(&mut parts, species, Vec3::ZERO, seed, Vec3::Y, age);
                let lo = parts.iter().fold(Vec3::MAX, |lo, p| lo.min(p.lo));
                let hi = parts.iter().fold(Vec3::MIN, |hi, p| hi.max(p.hi));
                height.push(hi.y);
                width.push((hi.x - lo.x).max(hi.z - lo.z));
                let leaves = parts.iter().filter(|p| !matches!(p.material, mat::BARK | mat::PALM_BARK));
                clear.push(leaves.map(|p| p.lo.y).fold(f32::MAX, f32::min));
                trunk.push(parts.iter().filter_map(|p| match p.form { Form::Limb { a, b, ra, .. } if a.y < 0.0 && b.y >= -0.01 && a.x == b.x => Some(ra * 2.0), _ => None }).fold(0.0, f32::max));
                n += parts.len();
            }
            let stat = |v: &[f32]| format!("{:.1}..{:.1} (mean {:.1})", v.iter().copied().fold(f32::MAX, f32::min), v.iter().copied().fold(f32::MIN, f32::max), v.iter().sum::<f32>() / v.len() as f32);
            println!("{species:?} age {age}: height {} m, width {} m, crown from {} m, trunk {} m, {} parts/tree", stat(&height), stat(&width), stat(&clear), stat(&trunk), n / 40);
        }
    }

    /// `cargo test --release -p facet tree_census -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn tree_census() {
        let forest = Forest::new(Hills::new(7), TreeConfig { seed: 7, shore: 1.5, ..default() });
        let mut species = [0; 3];
        let mut parts = 0;
        let t = std::time::Instant::now();
        for z in -7..7 {
            for x in -7..7 {
                for p in forest.plants(IVec2::new(x, z)) {
                    species[p.species as usize] += 1;
                }
                parts += forest.parts(IVec2::new(x, z)).len();
            }
        }
        println!("trees (broadleaf, pine, palm) {species:?}, {parts} parts in {:?}", t.elapsed());
        // Some trees to look at (for screenshots).
        for p in forest.plants(IVec2::new(-2, -3)).iter().take(4) {
            println!("{:?} at {:.1}", p.species, p.root);
        }
        // Cost of a chunk full of trees.
        let t = std::time::Instant::now();
        let mut n = 0;
        for x in -8..8 {
            for y in 0..4 {
                forest.generate(IVec3::new(x, y, -12), 0.25);
                n += 1;
            }
        }
        println!("{:?} per chunk", t.elapsed() / n);
    }
}
