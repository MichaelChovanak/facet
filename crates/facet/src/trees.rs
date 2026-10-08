//! Procedural low-poly trees, scattered over the generator's ground and
//! streamed in square regions around the `StreamAnchor`.
//!
//! - broadleaf trees on grass, pines taking over with altitude, palms on the
//!   beaches; forests come in noise patches with clearings between them
//! - every tree is grown from its own seed (no two alike), but a region's
//!   trees are merged into one flat-shaded mesh: a forest is a few draw calls
//! - trunks are solid: each becomes a [`Post`] in `Terrain::posts`, which
//!   capsule collision (the player) and creature movement respect
//!
//! Placement is a pure function of (seed, region), like terrain generation,
//! so regions are dropped when the anchor walks away and regrown identically.
//! Trees root on the generator's pristine ground: digging the earth out from
//! under one leaves it standing.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

use crate::generate::Generator;
use crate::lowpoly::{MeshBuilder, Rng};
use crate::palette::mat;
use crate::query::{POST_REGION, Post, post_region};
use crate::terrain::{StreamAnchor, Terrain, TerrainMaterial, TerrainSet};

#[derive(Resource, Clone)]
pub struct TreeConfig {
    pub seed: u32,
    /// Trees load this far (m) from the anchor (the fog hides the edge).
    pub view_distance: f32,
    /// Scales every tree's chance to grow (0 = no trees).
    pub density: f32,
    /// (center xz, radius): no tree grows inside these (spawns, arenas).
    pub clearings: Vec<(Vec2, f32)>,
    /// No tree roots below this height (m): set it above the water line.
    pub shore: f32,
}

impl Default for TreeConfig {
    fn default() -> Self {
        Self { seed: 0, view_distance: 220.0, density: 1.0, clearings: Vec::new(), shore: 0.0 }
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
}

/// Regions are the same squares posts are bucketed in.
const REGION: f32 = POST_REGION;
/// One candidate tree per cell this many meters across (jittered within it).
const CELL: f32 = REGION / 6.0;
/// Steepest ground (rise over run) a tree roots on: terrace risers stay bare.
const MAX_SLOPE: f32 = 0.6;
/// Chance of a palm per cell along the coast, even outside the forests.
const PALM_CHANCE: f32 = 0.2;
/// Regions grown at once on the task pool.
const MAX_TASKS: usize = 8;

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
        let n = (REGION / CELL) as i32;
        let mut out = Vec::new();
        for cz in 0..n {
            for cx in 0..n {
                let cell = region * n + IVec2::new(cx, cz);
                let mut rng = Rng(cell_seed(self.seed, cell));
                let x = (cell.x as f32 + rng.range(0.15, 0.85)) * CELL;
                let z = (cell.y as f32 + rng.range(0.15, 0.85)) * CELL;
                let (roll, pick, seed) = (rng.f(), rng.f(), rng.next());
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
                    out.push(Plant { species, root: Vec3::new(x, low - 0.08, z), seed, light });
                }
            }
        }
        out
    }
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

// ── Growing ─────────────────────────────────────────────────────────────────

const BARK: Color = Color::srgb(0.40, 0.29, 0.20);
const PINE_BARK: Color = Color::srgb(0.38, 0.24, 0.17);
const PALM_BARK: [Color; 2] = [Color::srgb(0.62, 0.51, 0.36), Color::srgb(0.53, 0.42, 0.29)];
const LEAVES: [Color; 5] = [
    Color::srgb(0.36, 0.58, 0.22),
    Color::srgb(0.42, 0.62, 0.24),
    Color::srgb(0.30, 0.52, 0.21),
    Color::srgb(0.48, 0.63, 0.25),
    Color::srgb(0.52, 0.60, 0.22),
];
const NEEDLES: [Color; 3] = [Color::srgb(0.17, 0.39, 0.25), Color::srgb(0.20, 0.43, 0.26), Color::srgb(0.15, 0.35, 0.24)];
const FRONDS: [Color; 2] = [Color::srgb(0.33, 0.58, 0.20), Color::srgb(0.40, 0.62, 0.22)];
const COCONUT: Color = Color::srgb(0.42, 0.36, 0.18);

/// Grow one tree into `b` with its root at `root` (mesh space), reaching
/// toward `light` (mostly up, leaning toward open sky). Its trunks are
/// pushed onto `posts` (same space).
pub fn grow(b: &mut MeshBuilder, species: Species, root: Vec3, seed: u32, light: Vec3, posts: &mut Vec<Post>) {
    let mut rng = Rng(seed | 1);
    rng.next();
    match species {
        Species::Broadleaf => broadleaf(b, root, &mut rng, light, posts),
        Species::Pine => pine(b, root, &mut rng, light, posts),
        Species::Palm => palm(b, root, &mut rng, light, posts),
    }
}

/// How hard every limb bends toward the light per segment.
const TROPISM: f32 = 0.22;
/// How far each limb segment wanders off its course at random.
const WANDER: f32 = 0.3;

/// A deciduous tree grown as a branching system: a trunk that wanders up
/// toward the light, then forks again and again into limbs that each bend
/// back toward the light, ending in clumps of leaves. Some split into twin
/// trunks right at the ground.
fn broadleaf(b: &mut MeshBuilder, root: Vec3, rng: &mut Rng, light: Vec3, posts: &mut Vec<Post>) {
    let bark = shade(BARK, rng.range(0.9, 1.1));
    let leaves = shade(rng.pick(&LEAVES), rng.range(0.93, 1.07));
    let r0 = rng.range(0.28, 0.4);
    let mut tree = Branching { b, rng, light, bark, clumps: Vec::new() };

    // Root flare: buttresses sloping into the ground.
    let spin = tree.rng.range(0.0, TAU);
    for i in 0..5 {
        let a = spin + i as f32 * TAU / 5.0 + tree.rng.range(-0.3, 0.3);
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        tree.b.prism(root + Vec3::Y * 0.7 + out * r0 * 0.3, root + out * (r0 + 0.5) - Vec3::Y * 0.2, r0 * 0.5, 0.05, 4, 1.0, bark);
    }
    let lean = tree.wander(Vec3::Y, 0.25);
    let up = (lean + light * 0.6).normalize();
    let trunk = tree.rng.range(3.2, 4.6);
    if tree.rng.f() < 0.25 {
        // Twin trunks: two stems parting just above the ground.
        let side = tree.wander(Vec3::Y, 1.0).with_y(0.0).normalize_or(Vec3::X);
        tree.b.prism(root - Vec3::Y * 0.4, root + up * 0.8, r0, r0 * 0.9, 7, 1.0, bark);
        for s in [1.0, -1.0] {
            let dir = (up + side * s * tree.rng.range(0.3, 0.5)).normalize();
            let fork = tree.limb(root + up * 0.6, dir, trunk * 0.9, r0 * 0.72, 3);
            posts.push(Post { a: root + up * 0.6, b: fork, radius: r0 * 0.72 });
        }
        posts.push(Post { a: root - Vec3::Y * 0.4, b: root + up * 0.8, radius: r0 });
    } else {
        tree.b.prism(root - Vec3::Y * 0.4, root, r0, r0, 7, 1.0, bark);
        let fork = tree.limb(root, up, trunk, r0, 3);
        posts.push(Post { a: root - Vec3::Y * 0.4, b: fork, radius: r0 * 0.9 });
    }

    // Leaves: lower clumps sit in the crown's shade, top ones catch the sun.
    let Branching { b, rng, clumps, .. } = tree;
    let (lo, hi) = clumps.iter().fold((f32::MAX, f32::MIN), |(lo, hi), (c, _)| (lo.min(c.y), hi.max(c.y)));
    for (center, r) in clumps {
        let t = (center.y - lo) / (hi - lo).max(0.1);
        let color = shade(leaves, 0.82 + 0.2 * t + rng.range(-0.04, 0.04));
        let s = rng.next();
        b.blob(center, Vec3::new(r * rng.range(0.9, 1.1), r * 0.75, r * rng.range(0.9, 1.1)), 0.2, s, color, |_| true);
    }
}

/// A branching tree in progress: limbs go into the mesh, leaf clumps are
/// collected and drawn last (shaded by height).
struct Branching<'a> {
    b: &'a mut MeshBuilder,
    rng: &'a mut Rng,
    light: Vec3,
    bark: Color,
    clumps: Vec<(Vec3, f32)>,
}

impl Branching<'_> {
    /// `dir` turned a random amount (up to `amount`) to a random side.
    fn wander(&mut self, dir: Vec3, amount: f32) -> Vec3 {
        let (u, v) = dir.any_orthonormal_pair();
        let a = self.rng.range(0.0, TAU);
        (dir + (u * a.cos() + v * a.sin()) * self.rng.range(0.0, amount)).normalize()
    }

    /// One limb from `start` heading `dir`: a few segments that wander and
    /// bend toward the light, tapering, then forking into 2-3 thinner limbs
    /// (`depth` more times) or ending in a clump of leaves. Returns where the
    /// limb ends (its fork).
    fn limb(&mut self, start: Vec3, dir: Vec3, len: f32, radius: f32, depth: u32) -> Vec3 {
        let segments = 3;
        let tip = radius * 0.7;
        let (mut p, mut d) = (start, dir);
        for i in 0..segments {
            let (t0, t1) = (i as f32 / segments as f32, (i + 1) as f32 / segments as f32);
            d = (self.wander(d, WANDER) + self.light * TROPISM).normalize();
            let next = p + d * len / segments as f32;
            let sides = if radius > 0.15 { 7 } else { 5 };
            self.b.prism(p, next, radius + (tip - radius) * t0, radius + (tip - radius) * t1, sides, 1.0, self.bark);
            p = next;
        }
        if depth == 0 || tip < 0.04 {
            self.clumps.push((p + d * 0.4, self.rng.range(1.35, 1.85)));
            return p;
        }
        // Fork: children fan out around the limb's axis, then curve back up.
        let k = if depth >= 2 && self.rng.f() < 0.3 { 3 } else { 2 };
        let (u, v) = d.any_orthonormal_pair();
        let az = self.rng.range(0.0, TAU);
        for j in 0..k {
            let a = az + j as f32 * TAU / k as f32 + self.rng.range(-0.4, 0.4);
            let spread = self.rng.range(0.45, 0.85);
            let child = (d * spread.cos() + (u * a.cos() + v * a.sin()) * spread.sin()).normalize();
            let r = tip * (1.0 / k as f32).sqrt() * self.rng.range(0.95, 1.1);
            let l = len * self.rng.range(0.6, 0.78);
            self.limb(p, child, l, r, depth - 1);
        }
        // Fill the crown's middle so it doesn't read as a ring of clumps
        // on bare sticks.
        if depth <= 2 {
            let r = if depth == 1 { self.rng.range(1.3, 1.7) } else { self.rng.range(1.1, 1.5) };
            self.clumps.push((p + d * 0.5, r));
        }
        p
    }
}

/// A conifer: a tall trunk that curves gently toward the light under
/// stacked, drooping cones of needles.
fn pine(b: &mut MeshBuilder, root: Vec3, rng: &mut Rng, light: Vec3, posts: &mut Vec<Post>) {
    let height = rng.range(10.0, 16.0);
    let r0 = rng.range(0.22, 0.32);
    let bark = shade(PINE_BARK, rng.range(0.9, 1.1));
    let needles = shade(rng.pick(&NEEDLES), rng.range(0.92, 1.08));
    let lean = light.with_y(0.0) * 0.5 + Vec3::new(rng.range(-0.06, 0.06), 0.0, rng.range(-0.06, 0.06));
    let at = |t: f32| root + Vec3::Y * height * t + lean * height * t * t * 0.5;
    let segments = 4;
    for i in 0..segments {
        let (t0, t1) = (i as f32 / segments as f32, (i + 1) as f32 / segments as f32);
        let from = if i == 0 { at(t0) - Vec3::Y * 0.4 } else { at(t0) };
        b.prism(from, at(t1 * 0.95), r0 * (1.0 - 0.85 * t0), r0 * (1.0 - 0.85 * t1), 6, 1.0, bark);
    }

    let tiers = 5 + rng.next() % 4;
    let skirt = rng.range(2.2, 3.0) * (height / 13.0).sqrt();
    let base = height * rng.range(0.2, 0.28);
    let step = (height - base) / tiers as f32;
    for i in 0..tiers {
        let t = i as f32 / tiers as f32;
        let y = base + step * i as f32 * 0.92;
        let apex = if i + 1 == tiers { height } else { y + step * 1.9 };
        let r = skirt * (1.0 - t * 0.8) * rng.range(0.9, 1.08);
        // Lighter toward the sunlit top.
        cone(b, at(y / height), at(apex / height), r, 9, 0.3 * r, rng, shade(needles, 0.88 + 0.22 * t));
    }
    posts.push(Post { a: root - Vec3::Y * 0.4, b: at(base / height), radius: r0 });
}

/// A beach palm: a ringed trunk curving out toward the open sky, topped
/// with drooping fronds around a few coconuts.
fn palm(b: &mut MeshBuilder, root: Vec3, rng: &mut Rng, light: Vec3, posts: &mut Vec<Post>) {
    let height = rng.range(6.0, 9.0);
    let az = rng.range(0.0, TAU);
    let toward = (light.with_y(0.0) * 3.0 + Vec3::new(az.cos(), 0.0, az.sin())).normalize_or(Vec3::X);
    let lean = toward * rng.range(1.0, 2.6);
    let at = |t: f32| root + Vec3::Y * height * t + lean * t * t;
    let radius = |t: f32| 0.24 - 0.09 * t;
    let segments = 9;
    for i in 0..segments {
        let (t0, t1) = (i as f32 / segments as f32, (i + 1) as f32 / segments as f32);
        let from = if i == 0 { at(t0) - Vec3::Y * 0.4 } else { at(t0) };
        // Each segment narrows toward its top: the trunk reads as stacked rings.
        b.prism(from, at(t1), radius(t0), radius(t1) * 0.82, 6, 1.0, PALM_BARK[i % 2]);
    }
    let crown = at(1.0);
    for i in 0..3 {
        let a = i as f32 * TAU / 3.0 + rng.range(-0.3, 0.3);
        let s = rng.next();
        b.blob(crown + Vec3::new(a.cos(), 0.0, a.sin()) * 0.16 - Vec3::Y * 0.15, Vec3::splat(0.15), 0.15, s, COCONUT, |_| true);
    }

    let fronds = 8 + rng.next() % 3;
    let az0 = rng.range(0.0, TAU);
    let color = rng.pick(&FRONDS);
    for k in 0..fronds {
        let a = az0 + k as f32 * TAU / fronds as f32 + rng.range(-0.25, 0.25);
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let side = out.cross(Vec3::Y);
        let (len, lift) = (rng.range(2.8, 3.8), rng.range(0.35, 0.8));
        // Rises a little, then arcs over and droops.
        let spine = |s: f32| crown + out * len * s + Vec3::Y * len * (lift * s - (lift + 0.6) * s * s);
        let width = |s: f32| 0.6 * (PI * s).sin().powf(0.6) * (1.0 - 0.3 * s);
        let n = 6;
        let mut prev: Option<[Vec3; 3]> = None;
        for i in 0..=n {
            let s = i as f32 / n as f32;
            let (c, w) = (spine(s), width(s));
            // Leaflets fold down from the spine in a shallow V.
            let row = [c + side * w - Vec3::Y * w * 0.45, c, c - side * w - Vec3::Y * w * 0.45];
            if let Some(p) = prev {
                let tint = shade(color, 0.9 + 0.2 * s);
                sheet(b, p[0], p[1], row[1], row[0], tint);
                sheet(b, p[1], p[2], row[2], row[1], tint);
            }
            prev = Some(row);
        }
    }
    posts.push(Post { a: root - Vec3::Y * 0.4, b: at(0.4), radius: 0.24 });
}

/// A cone of needles: a jittered, drooping rim of `sides` points up to the
/// apex, with a hollow underside rising back toward the trunk.
#[allow(clippy::too_many_arguments)]
fn cone(b: &mut MeshBuilder, base: Vec3, apex: Vec3, radius: f32, sides: u32, droop: f32, rng: &mut Rng, color: Color) {
    let phase = rng.range(0.0, TAU);
    let rim: Vec<Vec3> = (0..sides)
        .map(|i| {
            let a = phase + (i as f32 + rng.range(-0.25, 0.25)) * TAU / sides as f32;
            base + Vec3::new(a.cos(), 0.0, a.sin()) * radius * rng.range(0.85, 1.1) - Vec3::Y * rng.range(0.0, droop)
        })
        .collect();
    let len = apex.y - base.y;
    let under = base + Vec3::Y * len * 0.2;
    let inside = base + Vec3::Y * len * 0.35;
    let below = shade(color, 0.7);
    for i in 0..rim.len() {
        let j = (i + 1) % rim.len();
        b.tri(rim[i], rim[j], apex, inside, color);
        b.tri(rim[i], rim[j], under, apex, below);
    }
}

/// A two-sided quad (fronds are thin sheets seen from both sides).
fn sheet(b: &mut MeshBuilder, p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, color: Color) {
    let center = (p0 + p1 + p2 + p3) / 4.0;
    let Some(n) = (p2 - p0).cross(p3 - p1).try_normalize() else { return };
    let under = shade(color, 0.8);
    for (inside, col) in [(center - n * 0.01, color), (center + n * 0.01, under)] {
        b.tri(p0, p1, p2, inside, col);
        b.tri(p0, p2, p3, inside, col);
    }
}

fn shade(c: Color, k: f32) -> Color {
    let s = c.to_srgba();
    Color::srgb((s.red * k).min(1.0), (s.green * k).min(1.0), (s.blue * k).min(1.0))
}

// ── Streaming ───────────────────────────────────────────────────────────────

/// A grown region: its merged mesh (none if treeless) and trunks (world).
pub struct Grove {
    pub mesh: Option<Mesh>,
    pub posts: Vec<Post>,
    pub trees: usize,
}

/// The world-space corner of a region.
fn region_origin(region: IVec2) -> Vec3 {
    Vec3::new(region.x as f32 * REGION, 0.0, region.y as f32 * REGION)
}

/// Grow every tree in a region into one mesh (mesh space = region origin).
pub fn grow_region(generator: &dyn Generator, scatter: &Scatter, region: IVec2, config: &TreeConfig) -> Grove {
    let origin = region_origin(region);
    let plants = scatter.plants(generator, region, config);
    let mut b = MeshBuilder::new();
    let mut posts = Vec::new();
    for p in &plants {
        grow(&mut b, p.species, p.root - origin, p.seed, p.light, &mut posts);
    }
    for post in &mut posts {
        post.a += origin;
        post.b += origin;
    }
    Grove { mesh: (!b.is_empty()).then(|| b.build()), posts, trees: plants.len() }
}

/// Horizontal distance from `p` to the nearest point of a region.
fn region_distance(region: IVec2, p: Vec3) -> f32 {
    let lo = region.as_vec2() * REGION;
    let d = (lo - p.xz()).max(p.xz() - (lo + REGION)).max(Vec2::ZERO);
    d.length()
}

#[derive(Resource, Default)]
struct Groves {
    anchor: Option<IVec2>,
    /// Grown regions, with their entity (none when treeless).
    loaded: HashMap<IVec2, Option<Entity>>,
    growing: HashMap<IVec2, Task<Grove>>,
    /// Regions to grow, nearest last (popped first).
    queue: Vec<IVec2>,
}

#[derive(Resource, Clone)]
struct SharedScatter(Arc<Scatter>);

/// A region's merged trees.
#[derive(Component)]
pub struct TreeRegion(pub IVec2);

pub struct TreePlugin {
    pub config: TreeConfig,
}

impl Plugin for TreePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.config.clone())
            .insert_resource(SharedScatter(Arc::new(Scatter::new(self.config.seed))))
            .init_resource::<Groves>()
            .add_systems(Update, (stream_trees, finish_trees).chain().after(TerrainSet));
    }
}

fn stream_trees(
    mut commands: Commands,
    mut terrain: ResMut<Terrain>,
    mut groves: ResMut<Groves>,
    config: Res<TreeConfig>,
    scatter: Res<SharedScatter>,
    anchors: Query<&GlobalTransform, With<StreamAnchor>>,
) {
    let Some(anchor) = anchors.iter().next() else { return };
    let anchor = anchor.translation();
    let center = post_region(anchor);
    if groves.anchor != Some(center) {
        groves.anchor = Some(center);
        // Drop regions well past the edge (a margin so walking along a
        // boundary doesn't churn).
        let far: Vec<IVec2> = groves.loaded.keys().copied().filter(|r| region_distance(*r, anchor) > config.view_distance + REGION).collect();
        for r in far {
            if let Some(Some(e)) = groves.loaded.remove(&r) {
                commands.entity(e).despawn();
            }
            terrain.posts.remove(&r);
        }
        let reach = (config.view_distance / REGION).ceil() as i32 + 1;
        let mut queue: Vec<IVec2> = (-reach..=reach)
            .flat_map(|z| (-reach..=reach).map(move |x| center + IVec2::new(x, z)))
            .filter(|r| region_distance(*r, anchor) <= config.view_distance)
            .filter(|r| !groves.loaded.contains_key(r) && !groves.growing.contains_key(r))
            .collect();
        queue.sort_by(|a, b| region_distance(*b, anchor).total_cmp(&region_distance(*a, anchor)));
        groves.queue = queue;
    }

    let pool = AsyncComputeTaskPool::get();
    while groves.growing.len() < MAX_TASKS {
        let Some(r) = groves.queue.pop() else { break };
        if groves.loaded.contains_key(&r) || groves.growing.contains_key(&r) {
            continue;
        }
        let (generator, scatter, config) = (terrain.generator.clone(), scatter.0.clone(), config.clone());
        groves.growing.insert(r, pool.spawn(async move { grow_region(&*generator, &scatter, r, &config) }));
    }
}

fn finish_trees(
    mut commands: Commands,
    mut terrain: ResMut<Terrain>,
    mut groves: ResMut<Groves>,
    mut meshes: ResMut<Assets<Mesh>>,
    material: Option<Res<TerrainMaterial>>,
    config: Res<TreeConfig>,
    anchors: Query<&GlobalTransform, With<StreamAnchor>>,
) {
    let Some(material) = material else { return };
    let anchor = anchors.iter().next().map(|a| a.translation());
    let mut done = Vec::new();
    for (r, task) in groves.growing.iter_mut() {
        if let Some(grove) = block_on(poll_once(task)) {
            done.push((*r, grove));
        }
    }
    for (r, grove) in done {
        groves.growing.remove(&r);
        // Walked away while it grew.
        if anchor.is_some_and(|a| region_distance(r, a) > config.view_distance + REGION) {
            continue;
        }
        let entity = grove.mesh.map(|mesh| {
            commands
                .spawn((
                    Name::new(format!("trees {r}")),
                    TreeRegion(r),
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(material.0.clone()),
                    Transform::from_translation(region_origin(r)),
                ))
                .id()
        });
        if !grove.posts.is_empty() {
            terrain.posts.insert(r, Arc::new(grove.posts));
        }
        groves.loaded.insert(r, entity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::{Flat, Hills};
    use crate::mesher::MeshSettings;
    use crate::query::Contact;

    #[test]
    fn regions_regrow_identically() {
        let (g, scatter, config) = (Hills::new(7), Scatter::new(7), TreeConfig::default());
        let mut total = 0;
        for r in [IVec2::new(0, 0), IVec2::new(-3, 2), IVec2::new(5, -4)] {
            let a = scatter.plants(&g, r, &config);
            assert_eq!(a, scatter.plants(&g, r, &config));
            total += a.len();
        }
        assert!(total > 0, "no trees at all");
    }

    #[test]
    fn trees_root_on_dry_gentle_ground_inside_their_region() {
        let (g, scatter, config) = (Hills::new(7), Scatter::new(7), TreeConfig::default());
        for z in -4..4 {
            for x in -4..4 {
                let r = IVec2::new(x, z);
                for p in scatter.plants(&g, r, &config) {
                    assert_eq!(post_region(p.root), r);
                    let (h, m) = g.ground(p.root.x, p.root.z).expect("rooted on nothing");
                    assert!(h > 0.4, "{p:?} under water");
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
    fn clearings_stay_clear() {
        let (g, scatter) = (Hills::new(7), Scatter::new(7));
        let config = TreeConfig { clearings: vec![(Vec2::ZERO, 20.0)], density: 10.0, ..default() };
        for z in -2..2 {
            for x in -2..2 {
                for p in scatter.plants(&g, IVec2::new(x, z), &config) {
                    assert!(p.root.xz().length() >= 20.0, "{p:?} in the clearing");
                }
            }
        }
    }

    #[test]
    fn every_species_grows_a_mesh_and_a_trunk() {
        for (i, species) in [Species::Broadleaf, Species::Pine, Species::Palm].into_iter().enumerate() {
            for seed in 0..20 {
                let mut b = MeshBuilder::new();
                let root = Vec3::new(1.0, 2.0, 3.0);
                let mut posts = Vec::new();
                grow(&mut b, species, root, seed * 31 + i as u32, Vec3::Y, &mut posts);
                assert!(!b.is_empty());
                assert!(!posts.is_empty());
                for post in posts {
                    assert!(post.a.y < root.y + 1.0 && post.b.y > root.y + 0.5, "{species:?}: {post:?}");
                    assert!(post.radius > 0.1);
                }
            }
        }
    }

    #[test]
    fn trunks_block_the_player_capsule() {
        let mut terrain = Terrain::new(Arc::new(Flat { height: 0.0 }), MeshSettings { voxel_size: 0.25, interpolation: 1.0 });
        let post = Post { a: Vec3::new(1.0, -0.4, 1.0), b: Vec3::new(1.0, 2.5, 1.0), radius: 0.2 };
        terrain.posts.insert(post_region(post.a), Arc::new(vec![post]));
        // A capsule brushing the trunk from -x is pushed back toward -x.
        let mut out: Vec<Contact> = Vec::new();
        terrain.capsule_contacts(Vec3::new(0.6, 0.4, 1.0), Vec3::new(0.6, 1.5, 1.0), 0.3, &mut out);
        let c = out.iter().max_by(|a, b| a.depth.total_cmp(&b.depth)).expect("no contact");
        assert!((c.depth - 0.1).abs() < 1e-4 && c.normal.x < -0.99, "{:?} {}", c.normal, c.depth);
        // Creatures slide around it.
        let p = terrain.clear_of_posts(Vec3::new(1.1, 0.0, 1.0), 0.3, 1.6);
        assert!((p.xz() - Vec2::new(1.0, 1.0)).length() >= 0.5 - 1e-4, "{p}");
        // Far away: nothing.
        terrain.capsule_contacts(Vec3::new(5.0, 0.4, 1.0), Vec3::new(5.0, 1.5, 1.0), 0.3, &mut out);
        assert!(out.is_empty());
    }

    /// `cargo test --release -p facet tree_census -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn tree_census() {
        let (g, scatter) = (Hills::new(7), Scatter::new(7));
        let config = TreeConfig { shore: 1.5, ..default() };
        let reach = (config.view_distance / REGION).ceil() as i32;
        let (mut trees, mut tris, mut regions) = (0, 0, 0);
        let mut species = [0; 3];
        for z in -reach..=reach {
            for x in -reach..=reach {
                let r = IVec2::new(x, z);
                if region_distance(r, Vec3::ZERO) > config.view_distance {
                    continue;
                }
                for p in scatter.plants(&g, r, &config) {
                    species[p.species as usize] += 1;
                }
                let grove = grow_region(&g, &scatter, r, &config);
                regions += 1;
                trees += grove.trees;
                tris += grove.mesh.map_or(0, |m| m.count_vertices() / 3);
            }
        }
        println!("{regions} regions, {trees} trees (broadleaf, pine, palm: {species:?}), {:.2}M triangles", tris as f32 / 1e6);
    }
}
