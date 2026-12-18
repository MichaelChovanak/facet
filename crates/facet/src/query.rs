//! Reading and writing the terrain from gameplay: sculpting, raycasts and
//! capsule collision.
//!
//! FLOATING PIECES: after every carve, each solid piece next to the cut is
//! flood-filled through face-sharing samples (what the mesher draws as
//! joined), ignoring slivers too thin to hold anything. A piece that never
//! reaches natural
//! ground (soil, stone, sand, snow) is floating: a felled treetop, the top of
//! a wall cut through. It is removed from the field and queued on
//! `Terrain::debris` for effects (see `debris`), and the box it fell from is
//! swept again for crumbs only it held up. A flood that reaches ground,
//! unloaded terrain or [`MAX_PIECE`] samples counts as anchored.

use std::collections::VecDeque;

use bevy::platform::collections::HashSet;
use bevy::prelude::*;

use crate::field::*;
use crate::palette::mat;
use crate::slash::{Groove, Slash};
use crate::terrain::Terrain;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Brush {
    /// Union the shape into the terrain with this material.
    Add(MaterialId),
    /// Carve the shape out.
    Remove,
    /// Recolor existing surface inside the shape without changing its form.
    Paint(MaterialId),
    /// Add a stone: like `Add`, but it becomes its own stone (its samples
    /// are tagged with a stone id). Stones keep their rounded edges, so where
    /// two meet there's a natural notch that ambient occlusion darkens.
    Block { material: MaterialId },
}

/// A brush volume in world space (meters).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Sphere { center: Vec3, radius: f32 },
    /// An oriented box; `half` = half its edge lengths.
    Box { center: Vec3, half: Vec3, rotation: Quat },
    /// Sword or claw marks laid along a struck surface.
    Slash(Slash),
    /// A stretch of the groove a slash ploughs along a surface.
    Groove(Groove),
}

impl Shape {
    /// An upright cube of edge `size` sitting at `center`, turned about the
    /// vertical axis so one flat face points toward `facing`.
    pub fn cube_facing(center: Vec3, size: f32, facing: Vec3) -> Self {
        let to = (facing - center).with_y(0.0);
        let yaw = if to.length_squared() > 1e-6 { to.x.atan2(to.z) } else { 0.0 };
        Shape::Box { center, half: Vec3::splat(size * 0.5), rotation: Quat::from_rotation_y(yaw) }
    }

    pub fn center(&self) -> Vec3 {
        match *self {
            Shape::Sphere { center, .. } | Shape::Box { center, .. } => center,
            Shape::Slash(s) => s.origin,
            Shape::Groove(g) => g.center(),
        }
    }

    /// An axis-aligned box (world min, max) containing the whole shape.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        match *self {
            Shape::Box { center, half, rotation } => {
                let m = bevy::math::Mat3::from_quat(rotation);
                let ext = m.x_axis.abs() * half.x + m.y_axis.abs() * half.y + m.z_axis.abs() * half.z;
                (center - ext, center + ext)
            }
            Shape::Groove(g) => {
                let size = g.half_width[0].max(g.half_width[1]).max(g.depth[0]).max(g.depth[1]);
                (g.a.min(g.b) - size, g.a.max(g.b) + size)
            }
            _ => {
                let r = self.bound_radius();
                (self.center() - r, self.center() + r)
            }
        }
    }

    /// About how thick the shape is (its smallest half-extent): how far a
    /// material's `give` grows or shrinks it.
    pub fn thickness(&self) -> f32 {
        match *self {
            Shape::Sphere { radius, .. } => radius,
            Shape::Box { half, .. } => half.min_element(),
            Shape::Slash(s) => (s.width * 0.5).min(s.depth),
            Shape::Groove(g) => g.half_width[0].max(g.half_width[1]).min(g.depth[0].max(g.depth[1])),
        }
    }

    /// Radius of a sphere that contains the whole shape.
    pub fn bound_radius(&self) -> f32 {
        match *self {
            Shape::Sphere { radius, .. } => radius,
            Shape::Box { half, .. } => half.length(),
            Shape::Slash(s) => s.bound_radius(),
            Shape::Groove(g) => g.bound_radius(),
        }
    }

    /// Signed distance from `p` to the shape's surface (negative inside).
    pub fn distance(&self, p: Vec3) -> f32 {
        match *self {
            Shape::Sphere { center, radius } => p.distance(center) - radius,
            Shape::Box { center, half, rotation } => {
                let q = (rotation.inverse() * (p - center)).abs() - half;
                q.max(Vec3::ZERO).length() + q.max_element().min(0.0)
            }
            Shape::Slash(s) => s.distance(p),
            Shape::Groove(g) => g.distance(p),
        }
    }

    /// Does the shape overlap a capsule (segment `a`–`b`, `radius`)?
    pub fn overlaps_capsule(&self, a: Vec3, b: Vec3, radius: f32) -> bool {
        // Sample the core segment; plenty for brush-sized shapes.
        (0..=8).any(|i| self.distance(a.lerp(b, i as f32 / 8.0)) < radius)
    }
}

/// A piece of the world that came loose and was removed: where each of its
/// samples was (world) and what it was made of.
#[derive(Clone, Debug, Default)]
pub struct Debris {
    pub samples: Vec<(Vec3, MaterialId)>,
    /// Who broke it off (`Terrain::sculptor` when it came loose).
    pub by: Option<Entity>,
}

/// Pieces bigger than this many samples (~1500 m³ at 0.25 m voxels) count as
/// anchored, which bounds the cost of a check.
pub const MAX_PIECE: usize = 100_000;

/// Samples sharing a face. The mesher's (Bourke) table draws solid samples
/// that only meet at an edge or corner as separate blobs, so these are the
/// only neighbours a piece is visibly joined to.
const NEIGHBORS: [IVec3; 6] = [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z];
/// Samples this solid or less (density, quantized) are a sliver: drawn only
/// a few centimeters thick, too thin to hold anything up. ~0.1 voxels.
pub const SLIVER: i8 = 6;
/// Samples sharing a marching cube (face, edge or corner): the reach of the
/// loose cleanup around a piece that falls.
const TOUCHING: [IVec3; 26] = {
    let mut out = [IVec3::ZERO; 26];
    let (mut i, mut n) = (0, 0);
    while i < 27 {
        if i != 13 {
            out[n] = IVec3::new(i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1);
            n += 1;
        }
        i += 1;
    }
    out
};
/// How many samples out from a falling piece its slivers are gathered.
const FRINGE_DEPTH: usize = 2;
/// Around a piece that fell, look this many samples further for crumbs it
/// leaves behind (bits only it held up).
const CRUMB_MARGIN: i32 = 3;

#[derive(Clone, Copy, Debug)]
pub struct RayHit {
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f32,
}

/// One chunk's part of a `sculpt`: apply the brush to its local samples
/// `l0..=l1`. Material carved away from the samples this chunk owns (its
/// interior, so each is counted once) goes on `carved`; samples it makes
/// solid are counted on `filled`. A carve reaches `thick` × (`give` − 1)
/// further into soft materials and less far into dense ones (less so the
/// more `bite` the blow has). Returns whether
/// anything changed.
#[allow(clippy::too_many_arguments)]
fn sculpt_chunk(data: &mut std::sync::Arc<ChunkData>, origin: IVec3, l0: IVec3, l1: IVec3, shape: &Shape, brush: Brush, stone: StoneId, s: f32, thick: f32, bite: f32, carved: &mut Vec<(Vec3, MaterialId)>, filled: &mut usize) -> bool {
    const EMPTIEST: i8 = -127;
    // Nothing in an all-air chunk can be carved further or painted.
    if let ChunkData::Uniform { density, material: AIR } = **data
        && density <= EMPTIEST
        && matches!(brush, Brush::Remove | Brush::Paint(_))
    {
        return false;
    }
    let mut changed = false;
    for y in l0.y..=l1.y {
        for z in l0.z..=l1.z {
            for x in l0.x..=l1.x {
                let l = IVec3::new(x, y, z);
                let (q, m) = data.get(l);
                match brush {
                    Brush::Remove if q <= EMPTIEST => continue,
                    Brush::Paint(_) if m == AIR => continue,
                    _ => {}
                }
                let world = (origin + l).as_vec3() * s;
                let mut dist = shape.distance(world); // meters, <0 inside
                if brush == Brush::Remove {
                    dist -= thick * (mat::give_to(m, bite) - 1.0);
                }
                let inside = -dist / s; // voxels, >0 inside
                let d = dequantize(q);
                let (nd, nm) = match brush {
                    // Only recolor samples the shape actually covers; neighbours outside
                    // it keep their material so color doesn't bleed onto the ground.
                    Brush::Add(mat) | Brush::Block { material: mat } => (d.max(inside), if inside > 0.0 { mat } else { m }),
                    Brush::Remove => (d.min(-inside), m),
                    Brush::Paint(mat) => (d, if inside > 0.0 && m != AIR { mat } else { m }),
                };
                let nq = quantize(nd);
                if (nq, nm) != (q, m) {
                    let home = l.cmplt(IVec3::splat(CHUNK)).all();
                    if home && q > 0 && nq <= 0 && m != AIR {
                        carved.push((world, m));
                    }
                    if home && q <= 0 && nq > 0 {
                        *filled += 1;
                    }
                    std::sync::Arc::make_mut(data).set(l, nq, nm);
                    changed = true;
                }
                // Space the shape covers becomes this stone (or, for a plain
                // fill, stops being masonry).
                if matches!(brush, Brush::Block { .. } | Brush::Add(_)) && dist < 0.0 && data.stone(l) != stone {
                    std::sync::Arc::make_mut(data).set_stone(l, stone);
                    changed = true;
                }
            }
        }
    }
    changed
}

#[derive(Clone, Copy, Debug)]
pub struct Contact {
    /// Unit vector pushing the capsule out of the surface.
    pub normal: Vec3,
    pub depth: f32,
}

impl Terrain {
    /// Apply a brush over a shape. Returns false (and changes nothing) if
    /// part of the shape is in unloaded terrain.
    ///
    /// Works chunk by chunk over the shape's bounds (every chunk holding a
    /// copy of a sample there edits its own copy the same way, big edits on
    /// all cores), skipping what the brush can't change without evaluating
    /// the shape: air that's already as empty as it gets, for a carve.
    pub fn sculpt(&mut self, shape: Shape, brush: Brush) -> bool {
        let _t = crate::profile::scope("sculpt");
        self.filled = 0;
        if self.locked {
            return false;
        }
        let s = self.voxel_size();
        let (lo, hi) = shape.bounds();
        let (thick, bite) = (shape.thickness(), self.bite);
        // A carve reaches further into soft stuff.
        let give = if brush == Brush::Remove { thick * (mat::MAX_GIVE - 1.0) / s } else { 0.0 };
        let pad = DENSITY_RANGE + 1.0 + give;
        let min = (lo / s - pad).floor().as_ivec3();
        let max = (hi / s + pad).ceil().as_ivec3();
        if !self.is_loaded(min, max) {
            return false;
        }
        let stone = match brush {
            Brush::Block { .. } => self.new_stone(),
            _ => NO_STONE,
        };
        // A chunk stores local samples 0..=CHUNK, so the one below a box edge
        // can hold a copy too.
        let (c0, c1) = (chunk_of(min - IVec3::ONE), chunk_of(max));
        let mut jobs: Vec<(IVec3, &mut crate::terrain::Slot, IVec3, IVec3)> = self
            .chunks
            .iter_mut()
            .filter(|(c, _)| c.cmpge(c0).all() && c.cmple(c1).all())
            .filter_map(|(&c, slot)| {
                let origin = chunk_origin(c);
                let (l0, l1) = ((min - origin).max(IVec3::ZERO), (max - origin).min(IVec3::splat(CHUNK)));
                (!l0.cmpgt(l1).any()).then_some((c, slot, l0, l1))
            })
            .collect();
        let run = |(c, slot, l0, l1): &mut (IVec3, &mut crate::terrain::Slot, IVec3, IVec3)| {
            let (mut carved, mut filled) = (Vec::new(), 0);
            let changed = sculpt_chunk(&mut slot.data, chunk_origin(*c), *l0, *l1, &shape, brush, stone, s, thick, bite, &mut carved, &mut filled);
            (*c, changed, carved, filled)
        };
        // Big edits (a strong slash's groove) spread over the cores, a chunk each.
        let volume = (max - min + IVec3::ONE).as_vec3().element_product();
        let results: Vec<(IVec3, bool, Vec<(Vec3, MaterialId)>, usize)> = if jobs.len() > 1 && volume > 40_000.0 {
            let pool = bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
            pool.scope(|scope| {
                for job in jobs.iter_mut() {
                    scope.spawn(async move { run(job) });
                }
            })
        } else {
            jobs.iter_mut().map(run).collect()
        };
        drop(jobs);
        let mut carved = Vec::new();
        for (c, changed, mut cut, filled) in results {
            carved.append(&mut cut);
            self.filled += filled;
            if changed && let Some(slot) = self.chunks.get_mut(&c) {
                slot.edited = true;
                slot.version = self.next_version;
                self.next_version += 1;
                self.dirty.insert(c);
            }
        }
        if !carved.is_empty() {
            self.carved.push(Debris { samples: carved, by: self.sculptor });
        }
        if brush == Brush::Remove {
            let _t = crate::profile::scope("sculpt: floating");
            self.drop_floating(min, max);
        }
        true
    }

    /// Remove every solid piece touching the box `min..=max` (global samples)
    /// that no longer connects to natural ground, queueing each on
    /// `debris`. Returns how many pieces fell.
    pub fn drop_floating(&mut self, min: IVec3, max: IVec3) -> usize {
        let mut anchored = HashSet::<IVec3>::default();
        let mut dropped = 0;
        // Every box a piece fell from is swept again: whatever only that
        // piece held up (a crumb of leaves, a twig) falls with it.
        let mut boxes = vec![(min, max)];
        while let Some((min, max)) = boxes.pop() {
            dropped += self.drop_floating_in(min, max, &mut anchored, &mut boxes);
        }
        dropped
    }

    fn drop_floating_in(&mut self, min: IVec3, max: IVec3, anchored: &mut HashSet<IVec3>, boxes: &mut Vec<(IVec3, IVec3)>) -> usize {
        let mut dropped = 0;
        for g in self.loose_candidates(min, max) {
            if anchored.contains(&g) {
                continue;
            }
            // (An earlier piece may have taken it.)
            match self.sample(g) {
                Some((q, m)) if q > SLIVER && !mat::is_ground(m) => {}
                _ => continue,
            }
            match self.flood_piece(g) {
                Ok(piece) => {
                    let s = self.voxel_size();
                    let (lo, hi) = piece.iter().fold((g, g), |(lo, hi), (p, _)| (lo.min(*p), hi.max(*p)));
                    boxes.push((lo - CRUMB_MARGIN, hi + CRUMB_MARGIN));
                    for &(p, m) in &piece {
                        self.set_sample(p, quantize(-1.0), m);
                    }
                    self.debris.push(Debris { samples: piece.into_iter().map(|(p, m)| (p.as_vec3() * s, m)).collect(), by: self.sculptor });
                    dropped += 1;
                }
                Err(seen) => anchored.extend(seen),
            }
        }
        dropped
    }

    /// Samples in the box that could belong to a floating piece: solid (past
    /// a sliver) and not ground. Scans each chunk's own samples directly;
    /// chunks of nothing but air or ground are skipped whole.
    fn loose_candidates(&self, min: IVec3, max: IVec3) -> Vec<IVec3> {
        let loose = |q: i8, m: MaterialId| q > SLIVER && !mat::is_ground(m);
        let mut out = Vec::new();
        let (c0, c1) = (chunk_of(min), chunk_of(max));
        for cy in c0.y..=c1.y {
            for cz in c0.z..=c1.z {
                for cx in c0.x..=c1.x {
                    let c = IVec3::new(cx, cy, cz);
                    let Some(slot) = self.chunks.get(&c) else { continue };
                    if let ChunkData::Uniform { density, material } = *slot.data
                        && !loose(density, material)
                    {
                        continue;
                    }
                    // This chunk's own samples (its interior) in the box.
                    let origin = chunk_origin(c);
                    let (l0, l1) = ((min - origin).max(IVec3::ZERO), (max - origin).min(IVec3::splat(CHUNK - 1)));
                    for y in l0.y..=l1.y {
                        for z in l0.z..=l1.z {
                            for x in l0.x..=l1.x {
                                let l = IVec3::new(x, y, z);
                                let (q, m) = slot.data.get(l);
                                if loose(q, m) {
                                    out.push(origin + l);
                                }
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// The solid piece holding `start`: all its samples, or `Err` with what
    /// was visited once it proved anchored.
    ///
    /// One chunk lookup covers all the neighbours of an interior sample.
    /// At a boundary, consult the actual owners so unloaded stays unloaded.
    fn neighbours(&self, g: IVec3) -> impl Fn(IVec3) -> Option<(i8, MaterialId)> + '_ {
        let c = chunk_of(g);
        let l = g - chunk_origin(c);
        let local = if l.min_element() > 0 && l.max_element() < CHUNK - 1 {
            self.chunks.get(&c)
        } else {
            None
        };
        move |d| match local {
            Some(slot) => Some(slot.data.get(l + d)),
            None => self.sample(g + d),
        }
    }

    /// Two tiers: whether it floats is decided strictly (only face-sharing
    /// samples thicker than a sliver connect, as drawn), but what goes with
    /// it is gathered loosely (every sliver touching it, even at a corner).
    fn flood_piece(&self, start: IVec3) -> Result<Vec<(IVec3, MaterialId)>, HashSet<IVec3>> {
        let mut seen = HashSet::<IVec3>::default();
        seen.insert(start);
        let mut queue = VecDeque::from([start]);
        let mut piece = Vec::new();
        while let Some(g) = queue.pop_front() {
            let at = self.neighbours(g);
            let Some((_, m)) = at(IVec3::ZERO) else { return Err(seen) };
            if mat::is_ground(m) || piece.len() >= MAX_PIECE {
                return Err(seen);
            }
            piece.push((g, m));
            for d in NEIGHBORS {
                let n = g + d;
                if !seen.insert(n) {
                    continue;
                }
                match at(d) {
                    // Unloaded: can't tell, so assume it's held up.
                    None => return Err(seen),
                    Some((q, _)) if q > SLIVER => queue.push_back(n),
                    _ => {}
                }
            }
        }
        // Floating, decided strictly. Now clean up loosely: the slivers
        // around the piece's surface touching it (or each other) at a face,
        // edge or corner go with it, or they'd stay drawn as a ghost outline.
        // (Its own record: the strict flood marked the slivers it looked at
        // and passed over as seen.)
        // The strict interior cannot be a sliver, so only deduplicate the
        // fringe. Walk each layer in the output vector in discovery order.
        let mut taken = HashSet::<IVec3>::default();
        let mut start = 0;
        for _ in 0..FRINGE_DEPTH {
            let end = piece.len();
            for i in start..end {
                let g = piece[i].0;
                let at = self.neighbours(g);
                for d in TOUCHING {
                    let n = g + d;
                    if let Some((q, m)) = at(d)
                        && q > 0
                        && q <= SLIVER
                        && !mat::is_ground(m)
                        && taken.insert(n)
                    {
                        piece.push((n, m));
                    }
                }
            }
            start = end;
        }
        Ok(piece)
    }

    /// The material of the sample nearest a world point (`None` if unloaded).
    pub fn material_at(&self, world: Vec3) -> Option<MaterialId> {
        self.sample((world / self.voxel_size()).round().as_ivec3()).map(|(_, m)| m)
    }

    /// Trilinear density at a world point (voxel units; >0 solid). Unloaded = air.
    pub fn density(&self, world: Vec3) -> f32 {
        let p = world / self.voxel_size();
        let g = p.floor();
        let f = p - g;
        let g = g.as_ivec3();
        // Away from a chunk boundary all eight corners have a single
        // owner. Reuse the mesher's trilinear read for this common case.
        let c = chunk_of(g);
        let l = g - chunk_origin(c);
        if l.max_element() < CHUNK - 1 {
            return match self.chunks.get(&c).map(|slot| &*slot.data) {
                Some(ChunkData::Dense(d)) => crate::mesher::interpolate(&d.density, l, f),
                Some(ChunkData::Uniform { density, .. }) => dequantize(*density),
                None => -DENSITY_RANGE,
            };
        }
        let at = |dx, dy, dz| self.sample(g + IVec3::new(dx, dy, dz)).map_or(-DENSITY_RANGE, |(q, _)| dequantize(q));
        let x00 = at(0, 0, 0) + (at(1, 0, 0) - at(0, 0, 0)) * f.x;
        let x10 = at(0, 1, 0) + (at(1, 1, 0) - at(0, 1, 0)) * f.x;
        let x01 = at(0, 0, 1) + (at(1, 0, 1) - at(0, 0, 1)) * f.x;
        let x11 = at(0, 1, 1) + (at(1, 1, 1) - at(0, 1, 1)) * f.x;
        let y0 = x00 + (x10 - x00) * f.y;
        let y1 = x01 + (x11 - x01) * f.y;
        y0 + (y1 - y0) * f.z
    }

    /// Outward surface normal at a world point (from the density gradient).
    pub fn normal(&self, world: Vec3) -> Vec3 {
        let h = self.voxel_size() * 0.5;
        let g = Vec3::new(
            self.density(world + Vec3::X * h) - self.density(world - Vec3::X * h),
            self.density(world + Vec3::Y * h) - self.density(world - Vec3::Y * h),
            self.density(world + Vec3::Z * h) - self.density(world - Vec3::Z * h),
        );
        (-g).normalize_or(Vec3::Y)
    }

    /// March a ray through the density field; first air→solid crossing wins.
    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_distance: f32) -> Option<RayHit> {
        let dir = dir.normalize_or_zero();
        let step = self.voxel_size() * 0.2;
        let mut prev_t = 0.0;
        let mut prev_solid = self.density(origin) > 0.0;
        let mut t = step;
        while t <= max_distance {
            let solid = self.density(origin + dir * t) > 0.0;
            if solid && !prev_solid {
                // Refine the crossing by bisection.
                let (mut lo, mut hi) = (prev_t, t);
                for _ in 0..10 {
                    let mid = (lo + hi) * 0.5;
                    if self.density(origin + dir * mid) > 0.0 { hi = mid } else { lo = mid }
                }
                let point = origin + dir * hi;
                return Some(RayHit { point, normal: self.normal(point), distance: hi });
            }
            prev_solid = solid;
            prev_t = t;
            t += step;
        }
        None
    }

    /// Pick the closest independent surface along the ray. Callers can cap
    /// the distance at the first terrain hit to keep buried surfaces hidden.
    pub fn raycast_object(&self, origin: Vec3, dir: Vec3, mut limit: f32) -> Option<(Entity, Vec3)> {
        let dir = dir.try_normalize()?;
        let end = origin + dir * limit;
        let mut hit = None;
        for (&id, object) in &self.object_colliders {
            if object.min.cmpgt(origin.max(end)).any() || object.max.cmplt(origin.min(end)).any() { continue; }
            for tri in &object.triangles {
                let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
                let denom = dir.dot(n);
                if denom.abs() < 1e-10 { continue; }
                let t = (tri[0] - origin).dot(n) / denom;
                if t >= 0. && t < limit && point_in_triangle(origin + t * dir, tri, n) {
                    limit = t;
                    hit = Some((id, origin + t * dir));
                }
            }
        }
        hit
    }

    /// All surfaces a capsule (segment `a`–`b`, `radius`) penetrates, tested
    /// against the exact render triangles.
    pub fn capsule_contacts(&self, a: Vec3, b: Vec3, radius: f32, out: &mut Vec<Contact>) {
        out.clear();
        let lo = a.min(b) - radius;
        let hi = a.max(b) + radius;
        let (c0, c1) = (self.chunk_at(lo), self.chunk_at(hi));
        let mut check = |tris: &[[Vec3; 3]]| {
            for t in tris {
                let tlo = t[0].min(t[1]).min(t[2]);
                let thi = t[0].max(t[1]).max(t[2]);
                if tlo.cmpgt(hi).any() || thi.cmplt(lo).any() {
                    continue;
                }
                let (ps, pt) = closest_segment_triangle(a, b, t);
                let delta = ps - pt;
                let dist = delta.length();
                if dist >= radius {
                    continue;
                }
                let face = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
                let normal = if dist > 1e-5 { delta / dist } else { face };
                // Ignore back-face hits (capsule already behind the surface).
                if normal.dot(face) < -0.1 {
                    continue;
                }
                out.push(Contact { normal, depth: radius - dist });
            }
        };
        for cy in c0.y..=c1.y {
            for cz in c0.z..=c1.z {
                for cx in c0.x..=c1.x {
                    if let Some(tris) = self.colliders.get(&IVec3::new(cx, cy, cz)) {
                        check(tris);
                    }
                }
            }
        }
        for object in self.object_colliders.values() {
            if !object.min.cmpgt(hi).any() && !object.max.cmplt(lo).any() {
                check(&object.triangles);
            }
        }
    }
}

/// Closest points between segment pq and a triangle: (on segment, on triangle).
fn closest_segment_triangle(p: Vec3, q: Vec3, t: &[Vec3; 3]) -> (Vec3, Vec3) {
    // Segment crossing the triangle's interior → distance 0.
    let n = (t[1] - t[0]).cross(t[2] - t[0]);
    let (dp, dq) = ((p - t[0]).dot(n), (q - t[0]).dot(n));
    if dp * dq < 0.0 {
        let x = p + (q - p) * (dp / (dp - dq));
        if point_in_triangle(x, t, n) {
            return (x, x);
        }
    }
    let mut best = (p, closest_point_triangle(p, t));
    let mut best_d = best.0.distance_squared(best.1);
    let mut consider = |ps: Vec3, pt: Vec3| {
        let d = ps.distance_squared(pt);
        if d < best_d {
            best_d = d;
            best = (ps, pt);
        }
    };
    consider(q, closest_point_triangle(q, t));
    for i in 0..3 {
        let (s, e) = closest_segment_segment(p, q, t[i], t[(i + 1) % 3]);
        consider(s, e);
    }
    best
}

fn point_in_triangle(x: Vec3, t: &[Vec3; 3], n: Vec3) -> bool {
    (0..3).all(|i| (t[(i + 1) % 3] - t[i]).cross(x - t[i]).dot(n) >= 0.0)
}

/// Ericson, Real-Time Collision Detection §5.1.5.
fn closest_point_triangle(p: Vec3, t: &[Vec3; 3]) -> Vec3 {
    let (a, b, c) = (t[0], t[1], t[2]);
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

/// Shortest distance between segments `p1q1` and `p2q2`, and the closest
/// point on the second one.
pub fn segment_distance(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (f32, Vec3) {
    let (a, b) = closest_segment_segment(p1, q1, p2, q2);
    (a.distance(b), b)
}

/// Ericson §5.1.9: closest points between segments p1q1 and p2q2.
fn closest_segment_segment(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (Vec3, Vec3) {
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    const EPS: f32 = 1e-8;
    let (s, t);
    if a <= EPS && e <= EPS {
        return (p1, p2);
    }
    if a <= EPS {
        s = 0.0;
        t = (f / e).clamp(0.0, 1.0);
    } else {
        let c = d1.dot(r);
        if e <= EPS {
            t = 0.0;
            s = (-c / a).clamp(0.0, 1.0);
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s0 = if denom != 0.0 { ((b * f - c * e) / denom).clamp(0.0, 1.0) } else { 0.0 };
            let mut t0 = (b * s0 + f) / e;
            if t0 < 0.0 {
                t0 = 0.0;
                s0 = (-c / a).clamp(0.0, 1.0);
            } else if t0 > 1.0 {
                t0 = 1.0;
                s0 = ((b - c) / a).clamp(0.0, 1.0);
            }
            s = s0;
            t = t0;
        }
    }
    (p1 + d1 * s, p2 + d2 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_keep_unloaded_neighbours_empty_and_use_their_owners_after_loading() {
        let mut t = Terrain::new(std::sync::Arc::new(crate::generate::Flat { height: 3.0 }),
            crate::MeshSettings { voxel_size: 0.125, interpolation: 1.0 });
        let p = crate::Palette::default();
        let left = IVec3::NEG_X;
        t.load_now(left, &p);
        let edge = IVec3::new(-1, 4, 4);
        let world = (edge.as_vec3() + Vec3::X * 0.75) * t.voxel_size();
        assert!(t.neighbours(edge)(IVec3::X).is_none());
        assert_eq!(t.density(world), -1.0);
        t.load_now(IVec3::ZERO, &p);
        assert_eq!(t.density(world), DENSITY_RANGE);
        for g in [edge, edge - IVec3::X, IVec3::new(0, 4, 4)] {
            for d in TOUCHING {
                assert_eq!(t.neighbours(g)(d), t.sample(g + d));
            }
        }
        t.set_sample(IVec3::new(1, 4, 4), -127, AIR);
        assert_eq!(t.density(Vec3::new(0.75, 4.0, 4.0) * t.voxel_size()), -1.0);
    }

    #[test]
    fn capsule_above_triangle_hits_with_up_normal() {
        let tri = [Vec3::new(-5.0, 0.0, -5.0), Vec3::new(0.0, 0.0, 5.0), Vec3::new(5.0, 0.0, -5.0)];
        let (ps, pt) = closest_segment_triangle(Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.0, 1.5, 0.0), &tri);
        assert!((ps - Vec3::new(0.0, 0.3, 0.0)).length() < 1e-4);
        assert!(pt.y.abs() < 1e-4);
    }

    /// Carve the same sphere into flat ground made of `m` (painted over the
    /// soil): how many samples it breaks.
    fn broken_by_a_blow(m: MaterialId, radius: f32) -> usize {
        use crate::generate::Flat;
        use crate::mesher::MeshSettings;
        let palette = crate::palette::Palette::default();
        let mut terrain = Terrain::new(std::sync::Arc::new(Flat { height: 0.0 }), MeshSettings { voxel_size: 0.25, interpolation: 1.0 });
        for z in -1..=0 {
            for y in -1..=0 {
                for x in -1..=0 {
                    terrain.load_now(IVec3::new(x, y, z), &palette);
                }
            }
        }
        assert!(terrain.sculpt(Shape::Box { center: Vec3::ZERO, half: Vec3::splat(2.5), rotation: Quat::IDENTITY }, Brush::Paint(m)));
        terrain.carved.clear();
        assert!(terrain.sculpt(Shape::Sphere { center: Vec3::new(0.1, 0.0, 0.1), radius }, Brush::Remove));
        terrain.carved.iter().map(|d| d.samples.len()).sum()
    }

    #[test]
    fn dense_ground_stands_up_to_a_blow_that_soft_ground_gives_way_to() {
        for radius in [0.8, 1.4] {
            let (leaves, wood, soil, stone) =
                (broken_by_a_blow(mat::LEAVES[1], radius), broken_by_a_blow(mat::WOOD, radius), broken_by_a_blow(mat::SOIL, radius), broken_by_a_blow(mat::STONE, radius));
            assert!(leaves > wood && wood > soil && soil > stone && stone > 0, "r {radius}: leaves {leaves} wood {wood} soil {soil} stone {stone}");
            // About the cube of the give: stone a quarter of soil, leaves ~5x.
            assert!((stone as f32) < 0.45 * soil as f32 && (leaves as f32) > 3.0 * soil as f32, "r {radius}: {leaves} {soil} {stone}");
        }
        // A light blow barely marks stone.
        assert!(broken_by_a_blow(mat::STONE, 0.2) <= 2);
    }
}
