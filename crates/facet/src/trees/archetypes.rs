//! The living world's plants, drawn from five archetypes (flora R26, D16):
//! Grass, Flower, Bush, Tree and Vine. Each has its own grower, and the
//! plant's shape Dials steer it, so Species that evolve apart look apart:
//!
//! - `crown` picks the shape within the archetype (a Tree is a spire of
//!   stacked cones, a round dome of branches, a flat-topped umbrella or a
//!   column with a rosette of fronds; a Bush a spiky rosette, a mound or a
//!   fern; a Flower's head a flat disc, a globe or a spike);
//! - `branching` sets how many branches, blades, fronds, stalks or strands;
//! - `droop` bends them from upswept to weeping (a drooping dome hangs
//!   curtains, a drooping flower nods);
//! - `leaf` scales the leaf clumps; the colours (hue, wax shade, bark,
//!   bloom) are materials picked by `living`.
//!
//! Everything is built from the same parts as the other trees (limbs,
//! lumpy blobs, cones), at the plant's drawn height, never thinner than the
//! field can hold.

use super::*;

/// Which grower draws a living plant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Archetype {
    Grass,
    Flower,
    Bush,
    Tree,
    Vine,
}

/// Thinnest blob radius (m) worth drawing: smaller ones break into specks.
const MIN_BLOB: f32 = 0.3;
/// Shortest cone drawn (m).
const MIN_CONE: f32 = 0.6;
/// Furthest (m) a crown spreads from its trunk: inside `REACH`.
const SPREAD: f32 = REACH - 1.0;

/// Grow a living plant's parts from its look.
pub fn grow(parts: &mut Vec<Part>, plant: &Plant, l: &Look) {
    let mut rng = Rng(plant.seed.wrapping_mul(0x9e37_79b9) | 1);
    rng.next();
    let start = parts.len();
    let root = plant.root;
    match l.archetype {
        Archetype::Grass => grass(parts, root, &mut rng, l),
        Archetype::Flower => flower(parts, root, &mut rng, l),
        Archetype::Bush => bush(parts, root, &mut rng, l),
        Archetype::Tree => tree(parts, root, &mut rng, l),
        Archetype::Vine => vine(parts, root, &mut rng, l),
    }
    if matches!(l.archetype, Archetype::Bush | Archetype::Tree | Archetype::Vine) {
        fruit(parts, start, &mut rng, l);
    }
}

fn blob(parts: &mut Vec<Part>, center: Vec3, radii: Vec3, material: MaterialId) {
    parts.push(Part::new(Form::Blob { center, radii: radii.max(Vec3::splat(MIN_BLOB)) }, material));
}

/// A cone, at least `MIN_CONE` long (a shorter one turns inside out: its
/// rounding takes more than its length).
fn cone(parts: &mut Vec<Part>, base: Vec3, apex: Vec3, radius: f32, material: MaterialId) {
    let axis = apex - base;
    let apex = base + axis.normalize_or(Vec3::Y) * axis.length().max(MIN_CONE);
    parts.push(Part::new(Form::Cone { base, apex, radius: radius.max(MIN_LIMB + 0.05) }, material));
}

/// A curved stem through `n` + 1 points of `at` (0..1), tapering from
/// `r0` to `r1`.
fn stem(parts: &mut Vec<Part>, at: impl Fn(f32) -> Vec3, n: usize, r0: f32, r1: f32, material: MaterialId) {
    for i in 0..n {
        let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        limb(parts, at(t0), at(t1), r0 + (r1 - r0) * t0, r0 + (r1 - r0) * t1, material);
    }
}

/// Count from a Dial: `lo` at 0, `hi` at 1.
fn count(dial: f32, lo: u32, hi: u32) -> u32 {
    lo + ((hi - lo) as f32 * dial.clamp(0.0, 1.0)).round() as u32
}

/// A horizontal unit vector at angle `a`.
fn flat(a: f32) -> Vec3 {
    Vec3::new(a.cos(), 0.0, a.sin())
}

/// Fruit on the outside of random leaf clumps, toward the sky.
fn fruit(parts: &mut Vec<Part>, start: usize, rng: &mut Rng, l: &Look) {
    let foliage: Vec<(Vec3, f32)> = parts[start..].iter().filter(|p| p.material == l.leaves).map(Part::bounding_sphere).collect();
    if foliage.is_empty() || l.fruits == 0 {
        return;
    }
    for _ in 0..l.fruits {
        let (c, r) = foliage[(rng.next() as usize) % foliage.len()];
        let dir = (flat(rng.range(0.0, TAU)) + Vec3::Y * rng.range(-0.3, 0.6)).normalize();
        blob(parts, c + dir * (r * 0.85), Vec3::splat(l.fruit_size), l.bloom);
    }
}

// ── Grass ───────────────────────────────────────────────────────────────────

/// A tuft: a few blades fanning out round one spot, arcing over when drooped, some
/// tipped with a seed head when the plant bears seed.
fn grass(parts: &mut Vec<Part>, root: Vec3, rng: &mut Rng, l: &Look) {
    let h = l.height.max(MIN_CONE);
    let blades = count(l.branching, 2, 5);
    let az0 = rng.range(0.0, TAU);
    for i in 0..blades {
        // Blades rise apart (the field fills the space between close ones).
        let a = az0 + i as f32 * TAU / blades as f32 + rng.range(-0.3, 0.3);
        let splay = 0.35 + 0.8 * l.droop * rng.range(0.6, 1.0);
        let len = h * rng.range(0.8, 1.1);
        let base = root + flat(a) * rng.range(0.25, 0.45);
        let apex = base + (flat(a) * splay + Vec3::Y).normalize() * len;
        cone(parts, base, apex, 0.24 + 0.1 * l.leaf, l.leaves);
        if i < l.fruits {
            blob(parts, apex, Vec3::new(0.3, 0.4, 0.3), l.bloom);
        }
    }
}

// ── Flowers ─────────────────────────────────────────────────────────────────

/// Leaves round the base, then stalks each topped by a head: a flat disc,
/// a globe or a spike (`crown`), nodding over on a drooping plant.
fn flower(parts: &mut Vec<Part>, root: Vec3, rng: &mut Rng, l: &Look) {
    let h = l.height.max(0.5);
    let az0 = rng.range(0.0, TAU);
    let rosette = count(l.leaf, 2, 4);
    for i in 0..rosette {
        let a = az0 + i as f32 * TAU / rosette as f32;
        let r = 0.3 + 0.15 * l.leaf;
        blob(parts, root + flat(a) * (r + 0.1) + Vec3::Y * 0.2, Vec3::new(r, 0.3, r), l.leaves);
    }
    let stalks = count(l.branching, 1, 4);
    let size = 0.8 + 0.5 * l.leaf;
    for i in 0..stalks {
        let a = az0 + (i as f32 + 0.5) * TAU / stalks as f32;
        let base = root + flat(a) * if stalks == 1 { 0.0 } else { 0.3 };
        let top_h = h * rng.range(0.8, 1.0);
        let nod = (l.droop - 0.5).max(0.0) * 2.0;
        // Climbs, then (nodding) bends over to one side.
        let out = flat(a + rng.range(-0.5, 0.5));
        let at = |t: f32| base + Vec3::Y * top_h * (t - nod * 0.35 * t * t) + out * nod * top_h * 0.45 * t * t;
        stem(parts, at, 3, 0.24, 0.24, l.leaves);
        let tip = at(1.0);
        let down = if nod > 0.3 { -Vec3::Y * 0.3 * size } else { Vec3::ZERO };
        match l.crown {
            c if c < 0.33 => blob(parts, tip + down, Vec3::new(0.45, 0.3, 0.45) * size, l.bloom),
            c if c < 0.66 => blob(parts, tip + down, Vec3::splat(0.38 * size), l.bloom),
            _ => {
                let dir = if nod > 0.3 { (out - Vec3::Y).normalize() } else { Vec3::Y };
                cone(parts, tip - dir * 0.2, tip + dir * h * 0.45 * size, 0.36 * size, l.bloom);
            }
        }
    }
}

// ── Bushes ──────────────────────────────────────────────────────────────────

/// A bush: a spiky rosette of leaves, a mound of leaf clumps on short
/// stems, or a fern of arching fronds (`crown`).
fn bush(parts: &mut Vec<Part>, root: Vec3, rng: &mut Rng, l: &Look) {
    let h = l.height.max(0.8);
    let az0 = rng.range(0.0, TAU);
    match l.crown {
        c if c < 0.33 => {
            let spikes = count(l.branching, 6, 16);
            for i in 0..spikes {
                let a = az0 + i as f32 * 2.4;
                let splay = 0.25 + 1.1 * l.droop * rng.range(0.5, 1.0) + 0.4 * (i as f32 / spikes as f32);
                let dir = (flat(a) * splay + Vec3::Y).normalize();
                cone(parts, root + Vec3::Y * 0.1, root + dir * h * rng.range(0.75, 1.1), 0.3 + 0.12 * l.leaf, l.leaves);
            }
        }
        c if c < 0.66 => {
            let clumps = count(l.branching, 2, 7);
            let r = (0.3 + 0.28 * h) * l.leaf;
            let flatten = 1.0 - 0.4 * l.droop;
            blob(parts, root + Vec3::Y * h * 0.5, Vec3::new(r * 1.2, h * 0.5 * flatten, r * 1.2), l.leaves);
            for i in 0..clumps {
                let a = az0 + i as f32 * 2.4;
                let tip = root + flat(a) * h * rng.range(0.25, 0.45) + Vec3::Y * h * rng.range(0.4, 0.7) * flatten;
                limb(parts, root, tip, 0.24, 0.24, l.bark);
                blob(parts, tip, Vec3::new(r, r * flatten, r), l.leaves);
            }
        }
        _ => {
            let fronds = count(l.branching, 5, 13);
            let reach = h * 0.8 * l.leaf;
            for i in 0..fronds {
                let a = az0 + i as f32 * TAU / fronds as f32 + rng.range(-0.2, 0.2);
                // Rises to `peak` at `b` of its length, then arcs over (a
                // drooping fern peaks sooner and its tips reach the ground).
                let peak = h * (1.0 - 0.3 * l.droop) * rng.range(0.85, 1.0);
                let b = 0.75 - 0.3 * l.droop;
                let out = flat(a);
                let at = |s: f32| root + out * reach * s + Vec3::Y * (peak * s * (2.0 * b - s) / (b * b)).max(0.2);
                stem(parts, at, 4, 0.27, 0.24, l.leaves);
            }
        }
    }
}

// ── Trees ───────────────────────────────────────────────────────────────────

/// A tree: a trunk and one of four crowns (`crown`): a spire of stacked
/// cones, a round dome of branches with leaf clumps (hanging curtains when
/// it droops), a flat-topped umbrella over buttress roots, or a column with
/// a rosette of fronds.
fn tree(parts: &mut Vec<Part>, root: Vec3, rng: &mut Rng, l: &Look) {
    let h = l.height.max(1.5);
    let trunk = (0.1 + 0.022 * h).max(MIN_LIMB);
    let lean = Vec3::new(rng.range(-0.04, 0.04), 0.0, rng.range(-0.04, 0.04));
    let at = |t: f32| root + Vec3::Y * h * t + lean * h * t * t;
    let k = l.leaf;
    let clump = ((0.6 + 0.09 * h) * k).min(2.6);
    let az0 = rng.range(0.0, TAU);
    match l.crown {
        c if c < 0.25 => {
            // Spire: cones stacked up the trunk, starting higher the
            // rounder the crown, wider the more it droops.
            stem(parts, |t| at(t * 0.97) - Vec3::Y * 0.5 * (1.0 - t), 4, trunk, trunk * 0.3, l.bark);
            let tiers = count(l.branching, 3, 9);
            let base = 0.12 + 0.6 * c;
            let skirt = (h * (0.16 + 0.12 * l.droop) * k).clamp(0.6, SPREAD);
            let step = (1.0 - base) / tiers as f32;
            for i in 0..tiers {
                let t = i as f32 / tiers as f32;
                let y = base + step * i as f32 * 0.92;
                let apex = if i + 1 == tiers { 1.0 } else { (y + step * 1.9).min(1.0) };
                cone(parts, at(y), at(apex), skirt * (1.0 - t * 0.8) * rng.range(0.9, 1.08), l.leaves);
            }
        }
        c if c < 0.55 => {
            // Dome: branches round the upper trunk, each ending in clumps.
            let clear = 0.3 + 0.2 * (c - 0.25) / 0.3;
            stem(parts, |t| at(t * 0.8) - Vec3::Y * 0.5 * (1.0 - t), 3, trunk, trunk * 0.5, l.bark);
            let branches = count(l.branching, 3, 9);
            let reach = (h * 0.32).clamp(0.8, SPREAD - clump);
            let rise = 0.9 - 1.2 * l.droop;
            for i in 0..branches {
                let t = clear + (0.78 - clear) * i as f32 / branches as f32;
                let from = at(t);
                let dir = (flat(az0 + i as f32 * 2.4) + Vec3::Y * rise).normalize();
                let end = from + dir * reach * rng.range(0.75, 1.1);
                limb(parts, from, end, trunk * 0.55, MIN_LIMB, l.bark);
                blob(parts, end, Vec3::new(clump, clump * 0.8, clump), l.leaves);
                if l.droop > 0.6 {
                    // Weeping: curtains of leaf hang from the branch end.
                    let drop = h * 0.4 * l.droop;
                    for j in 0..3 {
                        let side = flat(rng.range(0.0, TAU)) * clump * 0.7;
                        let top = end + side;
                        let bottom = top.with_y((top.y - drop * rng.range(0.6, 1.0)).max(root.y + 0.8));
                        limb(parts, top, bottom, 0.28, 0.26, l.leaves);
                        if j == 0 {
                            blob(parts, bottom, Vec3::splat(0.4), l.leaves);
                        }
                    }
                }
            }
            blob(parts, at(0.85), Vec3::new(clump * 1.3, clump, clump * 1.3), l.leaves);
        }
        c if c < 0.8 => {
            // Umbrella: a tall bare trunk, limbs spreading almost flat
            // under a wide flat-topped canopy; buttresses on big trees.
            let top = 0.72 + 0.12 * (c - 0.55) / 0.25;
            stem(parts, |t| at(t * top) - Vec3::Y * 0.5 * (1.0 - t), 4, trunk, trunk * 0.6, l.bark);
            let branches = count(l.branching, 3, 8);
            let reach = (h * 0.4).clamp(1.0, SPREAD - clump * 1.5);
            let crown_y = at(top);
            for i in 0..branches {
                let dir = (flat(az0 + i as f32 * TAU / branches as f32) + Vec3::Y * (0.45 - 0.5 * l.droop)).normalize();
                let end = crown_y + dir * reach * rng.range(0.7, 1.0);
                limb(parts, crown_y - Vec3::Y * 0.3, end, trunk * 0.5, MIN_LIMB, l.bark);
                blob(parts, end + Vec3::Y * 0.3, Vec3::new(clump * 1.4, clump * 0.5, clump * 1.4), l.leaves);
            }
            blob(parts, crown_y + Vec3::Y * 0.6, Vec3::new(clump * 1.5, clump * 0.55, clump * 1.5), l.leaves);
            if h > 12.0 {
                for i in 0..count(l.branching, 3, 5) {
                    let out = flat(az0 + 0.5 + i as f32 * TAU / 4.0);
                    limb(parts, root + Vec3::Y * h * 0.1, root + out * (1.0 + 0.06 * h) - Vec3::Y * 0.2, trunk * 0.6, MIN_LIMB, l.bark);
                }
            }
        }
        _ => {
            // Column: a slim trunk to the top, crowned by a rosette of
            // fronds that rise and arc over (droop: hang).
            stem(parts, |t| at(t) - Vec3::Y * 0.5 * (1.0 - t), 5, trunk * 0.8, trunk * 0.6, l.bark);
            let crown = at(1.0);
            let fronds = count(l.branching, 6, 14);
            let len = ((1.5 + 0.18 * h) * k).clamp(1.5, SPREAD);
            for i in 0..fronds {
                let a = az0 + i as f32 * TAU / fronds as f32 + rng.range(-0.2, 0.2);
                let (out, lift) = (flat(a), 0.9 - 0.9 * l.droop + rng.range(-0.15, 0.15));
                let spine = |s: f32| crown + out * len * s + Vec3::Y * len * (lift * s - (lift + 0.6) * s * s);
                stem(parts, spine, 5, 0.3, 0.24, l.leaves);
            }
            blob(parts, crown, Vec3::splat(0.4 + 0.2 * k), l.leaves);
        }
    }
}

// ── Vines ───────────────────────────────────────────────────────────────────

/// A vine: with a host tree, it spirals up the host's trunk in leafy
/// coils and hangs strands from the top; with none, it creeps over the
/// ground in leafy runners.
fn vine(parts: &mut Vec<Part>, root: Vec3, rng: &mut Rng, l: &Look) {
    let clump = (0.35 + 0.15 * l.leaf).max(MIN_BLOB);
    let Some((host, host_h)) = l.host else {
        let runners = count(l.branching, 2, 5);
        let az0 = rng.range(0.0, TAU);
        for i in 0..runners {
            let mut dir = flat(az0 + i as f32 * TAU / runners as f32);
            let mut p = root + Vec3::Y * 0.3;
            for _ in 0..count(l.leaf, 2, 4) {
                dir = (dir + flat(rng.range(0.0, TAU)) * 0.4).normalize();
                let q = p + dir * rng.range(0.7, 1.1);
                limb(parts, p, q, 0.26, 0.24, l.leaves);
                blob(parts, q, Vec3::new(clump, clump * 0.7, clump), l.leaves);
                p = q;
            }
        }
        return;
    };
    let top = l.height.min(host_h * 0.95).max(1.0);
    let axis = Vec2::new(host.x, host.z);
    let to_me = Vec2::new(root.x, root.z) - axis;
    let a0 = to_me.y.atan2(to_me.x);
    let ring = 0.45 + 0.022 * host_h;
    let turns = top / 4.0;
    let coil = |t: f32| {
        let a = a0 + t * turns * TAU;
        Vec3::new(axis.x + a.cos() * ring, host.y + top * t, axis.y + a.sin() * ring)
    };
    limb(parts, root + Vec3::Y * 0.2, coil(0.0), 0.26, 0.26, l.bark);
    let n = ((top / 0.8).ceil() as usize).max(2);
    stem(parts, coil, n, 0.26, 0.24, l.bark);
    let leaves = ((top / 1.6) as usize).max(1);
    for i in 1..=leaves {
        let p = coil(i as f32 / leaves as f32);
        let out = (p - Vec3::new(axis.x, p.y, axis.y)).normalize_or(Vec3::X);
        blob(parts, p + out * 0.25, Vec3::new(clump, clump * 0.8, clump), l.leaves);
    }
    // Strands hang from the top of the climb, a little out from the trunk
    // (under any crown, beside a spire's).
    let strands = count(l.branching, 3, 8);
    for _ in 0..strands {
        let from = Vec3::new(axis.x, host.y + top - rng.range(0.0, 1.5), axis.y) + flat(rng.range(0.0, TAU)) * (ring + rng.range(0.4, 1.6));
        let drop = top * rng.range(0.15, 0.35) * (0.5 + l.droop);
        let to = from.with_y((from.y - drop).max(host.y + 1.0));
        limb(parts, from, to, 0.27, 0.25, l.leaves);
        blob(parts, to, Vec3::splat(clump * 0.9), l.leaves);
    }
}
