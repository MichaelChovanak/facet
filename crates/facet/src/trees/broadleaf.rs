//! Broadleaf trees grown year by year from a seedling (art/subjects/
//! warm-broadleaf, art/subjects/broadleaf-ages).
//!
//! A leader climbs from the ground, wandering and bending toward the light,
//! and keeps climbing for the tree's whole life: the trunk. Above a clear
//! stretch it puts out a branch most years, round it by the golden angle,
//! each with its own vigor, so branches of every age and size come off the
//! one trunk: old heavy ones low down, young slim ones near the top, and a
//! few that died back to stubs. Every branch forks into thinner shoots that
//! crowd each other out. Thickness follows the pipe model (a branch is as
//! thick as everything it carries), so older trees get stout trunks and
//! heavy limbs on their own. Shoots too thin for the field to hold are
//! twigs: the leaves gather round them in bushy lobes that run together
//! into one crown, so the crown is where the branches are.

use super::*;

/// Shoots carrying fewer tips than this are twigs: leaves, not wood. (Wood
/// is drawn at least `MIN_LIMB` thick, however thin the pipe model makes it.)
const WOOD: f32 = 3.0;
/// Pipe-model exponent: a branch's radius^E is the sum of its children's
/// (2 = area preserving; higher makes limbs thicker relative to the trunk).
const PIPE: f32 = 2.4;
/// Thinnest wood drawn (m, radius): a little over `MIN_LIMB`, which a
/// slanting limb could thin out between samples into separate beads.
const MIN_WOOD: f32 = 0.3;
/// Share of its growth the trunk climbs clear before it branches.
const CLEAR: f32 = 0.18;
/// The bare middle of the crown's lower half, as a share of its reach.
const HOLLOW: f32 = 0.45;

/// Height (m) a broadleaf reaches by `age` years: ~9 m at 40 (the art
/// reference), still growing but slower and slower after that.
pub fn height_at(age: f32) -> f32 {
    9.0 * (1.0 - (-age / 30.0).exp()) / (1.0 - (-40.0f32 / 30.0).exp())
}

/// Trunk radius (m) at the base by `age`: ~0.45 at 40, ~0.65 at 90.
fn trunk_at(age: f32) -> f32 {
    (0.45 * (height_at(age) / 9.0).powf(1.5)).max(MIN_LIMB)
}

struct Node {
    pos: Vec3,
    /// `usize::MAX` for the seed at the root.
    parent: usize,
}

struct Bud {
    node: usize,
    dir: Vec3,
    vigor: f32,
    /// 0 for the trunk's leader, 1 for branches off it, then 2, 3...
    order: u8,
    /// Steps since it sprouted (young shoots aren't crowded out yet).
    age: u32,
}

pub(super) fn broadleaf(parts: &mut Vec<Part>, root: Vec3, rng: &mut Rng, light: Vec3, age: f32) {
    let age = age.clamp(3.0, 150.0);
    let height = height_at(age);
    // Shifts the whole crown toward darker or lighter leaves.
    let tint = rng.range(-0.4, 0.5);

    // ── Grow the skeleton, one flush of shoots per step (in step units,
    // scaled to meters afterwards) ──
    let steps = (age.sqrt() * 2.2).round().clamp(4.0, 28.0) as usize;
    // The trunk climbs clear for its first stretch, then branches.
    let clear = ((steps as f32 * CLEAR).round() as usize).max(1);
    let lean = (wander(rng, Vec3::Y, 0.15) + light * 0.4).normalize();
    let mut nodes = vec![Node { pos: Vec3::ZERO, parent: usize::MAX }];
    let mut buds = vec![Bud { node: 0, dir: lean, vigor: 1.0, order: 0, age: 0 }];
    let mut az = rng.range(0.0, TAU);
    for k in 0..steps {
        let step = 0.92f32.powi(k as i32);
        let mut born = Vec::new();
        for bud in buds.iter_mut() {
            // The leader climbs; branches reach out, then turn up to the light.
            let (tropism, wobble) = if bud.order == 0 { (0.45, 0.12) } else { (0.05, 0.2) };
            bud.dir = (wander(rng, bud.dir, wobble) + light * tropism).normalize();
            let pos = nodes[bud.node].pos + bud.dir * step * bud.vigor;
            nodes.push(Node { pos, parent: bud.node });
            bud.node = nodes.len() - 1;
            bud.age += 1;
            if k < clear {
                continue;
            }
            // The trunk puts out a branch most steps (now and then two);
            // branches fork as long as they're vigorous.
            let (chance, tries) = if bud.order == 0 { (0.8, 1 + (rng.f() < 0.25) as usize) } else { (0.42 * bud.vigor, 1) };
            for _ in 0..tries {
                if rng.f() >= chance {
                    continue;
                }
                az += 2.4 + rng.range(-0.3, 0.3);
                let (u, v) = bud.dir.any_orthonormal_pair();
                let spread = if bud.order == 0 { rng.range(1.1, 1.45) } else { rng.range(0.45, 0.75) };
                let dir = (bud.dir * spread.cos() + (u * az.cos() + v * az.sin()) * spread.sin()).normalize();
                // Each branch its own strength: some grow into heavy limbs,
                // some stay slim.
                let vigor = bud.vigor * if bud.order == 0 { rng.range(0.75, 1.05) } else { rng.range(0.6, 0.8) };
                // Its first shoot right away, so it starts clear of its parent.
                let start = nodes[bud.node].pos + dir * step * vigor * 0.6;
                nodes.push(Node { pos: start, parent: bud.node });
                born.push(Bud { node: nodes.len() - 1, dir, vigor, order: bud.order + 1, age: 0 });
            }
            // The leader tires as the crown fills out (a broadleaf's top
            // rounds off instead of spiring), and now and then a branch dies
            // back to a stub.
            bud.vigor *= if bud.order == 0 {
                0.9
            } else if rng.f() < 0.04 {
                0.0
            } else {
                0.97
            };
        }
        buds.extend(born);
        // Shoots crowd each other out: the strongest keep their room (new
        // ones get a couple of steps to grow away from their parent first;
        // the leader always keeps going).
        buds.sort_by(|a, b| (b.order == 0).cmp(&(a.order == 0)).then(b.vigor.total_cmp(&a.vigor)));
        let mut kept: Vec<Bud> = Vec::new();
        for bud in buds {
            let p = nodes[bud.node].pos;
            let room = |k: &Bud| k.age < 2 || bud.age < 2 || nodes[k.node].pos.distance(p) > 0.5 * step;
            if bud.vigor > 0.15 && kept.len() < 48 && (bud.order == 0 || kept.iter().all(room)) {
                kept.push(bud);
            }
        }
        buds = kept;
    }

    // ── Thickness: the pipe model, from the tips down ──
    let n = nodes.len();
    let mut pipe = vec![0.0f32; n];
    for i in (1..n).rev() {
        if pipe[i] == 0.0 {
            pipe[i] = 1.0; // a tip
        }
        pipe[nodes[i].parent] += pipe[i];
    }
    let trunk = trunk_at(age);
    let unit = trunk / pipe[0].powf(1.0 / PIPE);
    // Radius of the shoot ending at node i (the root: the trunk's base).
    let radius: Vec<f32> = pipe.iter().map(|p| p.powf(1.0 / PIPE) * unit).collect();

    // ── To meters: the top of the wood sits inside the top lobe ──
    let lobe = (0.95 + age / 120.0).min(1.7);
    let top = nodes.iter().map(|n| n.pos.y).fold(0.0, f32::max).max(1.0);
    let scale = (height - lobe * 1.2) / top;
    let at = |i: usize| root + nodes[i].pos * scale;

    // Root flare: buttresses spreading wide and sinking into the ground.
    let roots = 5 + rng.next() % 2;
    let spin = rng.range(0.0, TAU);
    for i in 0..roots {
        let a = spin + i as f32 * TAU / roots as f32 + rng.range(-0.3, 0.3);
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let reach = rng.range(0.55, 0.9) * (trunk / 0.45).sqrt();
        limb(parts, root + Vec3::Y * trunk * 2.8 + out * trunk * 0.2, root + out * (trunk + reach) - Vec3::Y * 0.25, trunk * 0.65, 0.1, mat::BARK);
    }
    limb(parts, root - Vec3::Y * 0.5, root, trunk, trunk, mat::BARK);

    // Wood: every shoot thick enough to hold.
    for i in 1..n {
        if pipe[i] >= WOOD {
            let p = nodes[i].parent;
            let rb = radius[i].max(MIN_WOOD);
            let ra = radius[p].min(radius[i] * 1.15).max(rb);
            parts.push(Part::new(Form::Limb { a: at(p), b: at(i), ra, rb }, mat::BARK));
        }
    }

    // ── Leaves: twigs gathered into lobes ──
    struct Lobe {
        center: Vec3,
        r: f32,
        /// The wood its twigs grow from.
        from: usize,
        members: u32,
    }
    // Deep inside the crown, low down, it's too dark for leaves: the
    // branches show there, coming off the trunk.
    let twigs = || (1..n).filter(|&i| pipe[i] < WOOD);
    let reach = twigs().map(|i| nodes[i].pos.xz().length()).fold(0.0, f32::max);
    let (low, high) = twigs().fold((f32::MAX, f32::MIN), |(lo, hi), i| (lo.min(nodes[i].pos.y), hi.max(nodes[i].pos.y)));
    let shaded = |i: usize| {
        let p = nodes[i].pos;
        p.xz().length() < reach * HOLLOW && p.y < low + (high - low) * 0.55
    };
    let mut lobes: Vec<Lobe> = Vec::new();
    for i in twigs() {
        if shaded(i) {
            continue;
        }
        let p = at(i);
        if let Some(l) = lobes.iter_mut().find(|l| l.center.distance(p) < lobe * 0.8) {
            l.members += 1;
            l.center += (p - l.center) / l.members as f32;
            l.r = l.r.max(lobe + 0.4 * l.center.distance(p)).min(lobe * 1.3);
        } else {
            // The nearest wood down the twig's own branch.
            let mut w = nodes[i].parent;
            while w != 0 && pipe[w] < WOOD {
                w = nodes[w].parent;
            }
            lobes.push(Lobe { center: p, r: lobe, from: w, members: 1 });
        }
    }
    // Lower lobes sit in the crown's shade, top ones catch the sun.
    let (lo, hi) = lobes.iter().fold((f32::MAX, f32::MIN), |(lo, hi), l| (lo.min(l.center.y), hi.max(l.center.y)));
    for l in &lobes {
        // A lobe sits a little above its twigs (never down on the ground),
        // hung on a twig from its wood.
        let mut center = l.center + Vec3::Y * l.r * 0.15;
        center.y = center.y.max(root.y + l.r + 1.0);
        parts.push(Part::new(Form::Limb { a: at(l.from), b: center, ra: MIN_WOOD, rb: MIN_WOOD }, mat::BARK));
        let t = (l.center.y - lo) / (hi - lo).max(0.1);
        bush(parts, center, l.r, center - root, t * 2.0 + tint, rng);
    }
}

/// Thinnest puff (m, radius) the field draws as a round lump, not a speck.
const MIN_PUFF: f32 = 0.38;

/// A lobe of leaves as a bush: a squat core with smaller puffs domed over
/// its top and outer side, all within `r` of `center`. `out` points away from the trunk; `light`
/// is the lobe's height in the crown, 0 (shaded) to 2 (sunlit).
fn bush(parts: &mut Vec<Part>, center: Vec3, r: f32, out: Vec3, light: f32, rng: &mut Rng) {
    let out = Vec3::new(out.x, 0.0, out.z).normalize_or(Vec3::X);
    let shade = |lift: f32, rng: &mut Rng| (light + lift + rng.range(-0.4, 0.4)).round().clamp(0.0, 2.0) as usize;
    // The core: flat-bottomed, a little low, where the twigs meet.
    let core = Vec3::new(r * rng.range(0.66, 0.74), r * rng.range(0.52, 0.6), r * rng.range(0.66, 0.74));
    parts.push(Part::new(Form::Blob { center: center - Vec3::Y * r * 0.12, radii: core }, mat::LEAVES[shade(-0.5, rng)]));
    // The puffs: more on a bigger lobe, round the top and toward the light
    // outside the crown.
    let count = (2.0 + r * 3.0).round().clamp(3.0, 7.0) as usize;
    let spin = rng.range(0.0, TAU);
    for k in 0..count {
        let a = spin + k as f32 * TAU / count as f32 + rng.range(-0.4, 0.4);
        let (s, c) = a.sin_cos();
        let side = Vec3::new(c, 0.0, s);
        let rise = rng.range(0.25, 0.85);
        let dir = (side * (1.0 - rise * rise).sqrt() + Vec3::Y * rise + out * 0.35).normalize();
        let pr = (r * rng.range(0.42, 0.55)).max(MIN_PUFF).min(r * 0.8);
        let at = center + dir * (r - pr) * rng.range(0.85, 1.0);
        let radii = Vec3::new(pr, pr * rng.range(0.85, 0.95), pr);
        parts.push(Part::new(Form::Blob { center: at, radii }, mat::LEAVES[shade(dir.y, rng)]));
    }
    // One on top to round the dome off.
    let pr = (r * 0.5).max(MIN_PUFF).min(r * 0.8);
    let top = center + (Vec3::Y + out * 0.2).normalize() * (r - pr) * 0.9;
    parts.push(Part::new(Form::Blob { center: top, radii: Vec3::splat(pr) }, mat::LEAVES[shade(1.0, rng)]));
}
