//! Reading and writing the terrain from gameplay: sculpting, raycasts and
//! capsule collision.

use bevy::prelude::*;

use crate::field::*;
use crate::terrain::Terrain;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Brush {
    /// Union the shape into the terrain with this material.
    Add(MaterialId),
    /// Carve the shape out.
    Remove,
    /// Recolor existing surface inside the shape without changing its form.
    Paint(MaterialId),
    /// Add a masonry block: like `Add`, but the block is stone number
    /// `stone` (1..=255; give neighbours different numbers), and wherever it
    /// presses against existing `bonds` masonry a joint is recorded that
    /// renders as a thin mortar line.
    Block { material: MaterialId, stone: u8, bonds: &'static [MaterialId] },
}

/// A brush volume in world space (meters).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Sphere { center: Vec3, radius: f32 },
    /// An oriented box; `half` = half its edge lengths.
    Box { center: Vec3, half: Vec3, rotation: Quat },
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
        }
    }

    /// Radius of a sphere that contains the whole shape.
    pub fn bound_radius(&self) -> f32 {
        match *self {
            Shape::Sphere { radius, .. } => radius,
            Shape::Box { half, .. } => half.length(),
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
        }
    }

    /// Visit each surface patch of the shape as seen from `p`:
    /// `(signed distance to its plane, closest point on it, outward normal,
    /// how far p lies beyond its edges)`. A sphere is one curved patch.
    pub fn for_each_face(&self, p: Vec3, mut f: impl FnMut(f32, Vec3, Vec3, f32)) {
        match *self {
            Shape::Sphere { center, radius } => {
                let dir = (p - center).normalize_or(Vec3::Y);
                f(p.distance(center) - radius, center + dir * radius, dir, 0.0);
            }
            Shape::Box { center, half, rotation } => {
                let l = rotation.inverse() * (p - center);
                for k in 0..3 {
                    for sign in [-1.0f32, 1.0] {
                        let plane = sign * l[k] - half[k];
                        let mut proj = l.clamp(-half, half);
                        proj[k] = sign * half[k];
                        let mut overshoot = 0.0f32;
                        for j in (0..3).filter(|&j| j != k) {
                            overshoot = overshoot.max(l[j].abs() - half[j]);
                        }
                        let mut axis = Vec3::ZERO;
                        axis[k] = sign;
                        f(plane, center + rotation * proj, rotation * axis, overshoot);
                    }
                }
            }
        }
    }

    /// Does the shape overlap a capsule (segment `a`–`b`, `radius`)?
    pub fn overlaps_capsule(&self, a: Vec3, b: Vec3, radius: f32) -> bool {
        // Sample the core segment; plenty for brush-sized shapes.
        (0..=8).any(|i| self.distance(a.lerp(b, i as f32 / 8.0)) < radius)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RayHit {
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f32,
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
    pub fn sculpt(&mut self, shape: Shape, brush: Brush) -> bool {
        let s = self.voxel_size();
        let c = shape.center() / s;
        let reach = shape.bound_radius() / s + DENSITY_RANGE.max(SEAM_RANGE) + 1.0;
        let min = (c - reach).floor().as_ivec3();
        let max = (c + reach).ceil().as_ivec3();
        if !self.is_loaded(min, max) {
            return false;
        }
        // Pass 1 reads only the terrain as it was before this edit (joint
        // detection looks at what the new block presses against); pass 2 writes.
        let mut writes = Vec::new();
        for y in min.y..=max.y {
            for z in min.z..=max.z {
                for x in min.x..=max.x {
                    let g = IVec3::new(x, y, z);
                    let Some((q, m)) = self.sample(g) else { continue };
                    let world = g.as_vec3() * s;
                    let dist = shape.distance(world); // meters, <0 inside
                    let inside = -dist / s; // voxels, >0 inside
                    let d = dequantize(q);
                    let (nd, nm) = match brush {
                        // Only recolor samples the shape actually covers; neighbours outside
                        // it keep their material so color doesn't bleed onto the ground.
                        Brush::Add(mat) | Brush::Block { material: mat, .. } => {
                            (d.max(inside), if inside > 0.0 { mat } else { m })
                        }
                        Brush::Remove => (d.min(-inside), m),
                        Brush::Paint(mat) => (d, if inside > 0.0 && m != AIR { mat } else { m }),
                    };
                    let joint = match brush {
                        Brush::Block { stone, bonds, .. } => self.joint_update(&shape, world, dist, g, stone, bonds),
                        // A plain fill isn't masonry: it erases stone identity.
                        Brush::Add(_) if dist < 0.0 => Some(NO_JOINT),
                        _ => None,
                    };
                    writes.push((g, quantize(nd), nm, joint));
                }
            }
        }
        for (g, nq, nm, joint) in writes {
            if self.sample(g) != Some((nq, nm)) {
                self.set_sample(g, nq, nm);
            }
            if let Some(joint) = joint {
                self.set_joint(g, joint);
            }
        }
        true
    }

    /// New joint info for sample `g` when masonry block `stone` is placed, or
    /// None to leave it. A joint is a face of the new block with masonry
    /// (`bonds`) right outside it. Each face is checked on its own: the
    /// nearest face is often one open to the air (near a wall's front), and
    /// the joint must still be found there, where it's visible.
    fn joint_update(&self, shape: &Shape, world: Vec3, dist: f32, g: IVec3, stone: u8, bonds: &[MaterialId]) -> Option<Joint> {
        let s = self.voxel_size();
        let band = SEAM_RANGE * s;
        let old = self.joint(g).unwrap_or(NO_JOINT);
        if dist >= 0.0 && (dist >= band || old.stone == 0) {
            return None; // outside: only existing stones near the block care
        }
        let mut best: Option<f32> = None;
        shape.for_each_face(world, |plane, point, normal, overshoot| {
            let d = plane.abs();
            if d >= band || overshoot > 0.5 * s || best.is_some_and(|b| b <= d) {
                return;
            }
            let probe = point + normal * (0.5 * s);
            if self.density(probe) > 0.0 && self.solid_material_near(probe).is_some_and(|m| bonds.contains(&m)) {
                best = Some(d);
            }
        });
        let best = best.map(|d| d / s);
        if dist < 0.0 {
            // Inside the new block: the space now belongs to this stone.
            Some(Joint::new(stone, best))
        } else {
            // In an existing stone the block touches: keep its nearest joint.
            let b = best?;
            old.distance().is_none_or(|o| b < o).then(|| Joint::new(old.stone, Some(b)))
        }
    }

    /// Material of the densest solid sample around a world point.
    fn solid_material_near(&self, world: Vec3) -> Option<MaterialId> {
        let g = (world / self.voxel_size()).floor().as_ivec3();
        let mut best: Option<(i8, MaterialId)> = None;
        for i in 0..8 {
            let o = IVec3::new(i & 1, (i >> 1) & 1, (i >> 2) & 1);
            if let Some((q, m)) = self.sample(g + o) {
                if q > 0 && best.is_none_or(|(bq, _)| q > bq) {
                    best = Some((q, m));
                }
            }
        }
        best.map(|(_, m)| m)
    }

    /// Trilinear density at a world point (voxel units; >0 solid). Unloaded = air.
    pub fn density(&self, world: Vec3) -> f32 {
        let p = world / self.voxel_size();
        let g = p.floor();
        let f = p - g;
        let g = g.as_ivec3();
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

    /// All surfaces a capsule (segment `a`–`b`, `radius`) penetrates, tested
    /// against the exact render triangles.
    pub fn capsule_contacts(&self, a: Vec3, b: Vec3, radius: f32, out: &mut Vec<Contact>) {
        out.clear();
        let lo = a.min(b) - radius;
        let hi = a.max(b) + radius;
        let (c0, c1) = (self.chunk_at(lo), self.chunk_at(hi));
        for cy in c0.y..=c1.y {
            for cz in c0.z..=c1.z {
                for cx in c0.x..=c1.x {
                    let Some(tris) = self.colliders.get(&IVec3::new(cx, cy, cz)) else { continue };
                    for t in tris.iter() {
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
                }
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
    fn capsule_above_triangle_hits_with_up_normal() {
        let tri = [Vec3::new(-5.0, 0.0, -5.0), Vec3::new(0.0, 0.0, 5.0), Vec3::new(5.0, 0.0, -5.0)];
        let (ps, pt) = closest_segment_triangle(Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.0, 1.5, 0.0), &tri);
        assert!((ps - Vec3::new(0.0, 0.3, 0.0)).length() < 1e-4);
        assert!(pt.y.abs() < 1e-4);
    }
}

#[cfg(test)]
mod joint_tests {
    use std::sync::Arc;

    use super::*;
    use crate::generate::Flat;
    use crate::mesher::{MeshSettings, mesh_chunk};
    use crate::palette::{Palette, mat};

    const BONDS: &[MaterialId] = &[mat::BRICK];

    fn brick(stone: u8) -> Brush {
        Brush::Block { material: mat::BRICK, stone, bonds: BONDS }
    }

    fn world() -> Terrain {
        let mut t = Terrain::new(Arc::new(Flat { height: 4.0 }), MeshSettings { voxel_size: 0.5, interpolation: 1.0 });
        for z in -1..=0 {
            for y in -1..=1 {
                for x in -1..=0 {
                    t.load_now(IVec3::new(x, y, z), &Palette::default());
                }
            }
        }
        t
    }

    /// (area of mortar faces, area of all faces) in a chunk's mesh.
    fn grout_area(t: &Terrain, c: IVec3) -> (f32, f32) {
        let palette = Palette::default();
        let mesh = mesh_chunk(&t.chunks[&c].data, c, &palette, t.settings);
        let g = palette.grout.to_linear();
        let (mut grout, mut total) = (0.0, 0.0);
        for (tri, col) in mesh.positions.chunks(3).zip(mesh.colors.chunks(3)) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(tri[i]));
            let area = (b - a).cross(c - a).length() * 0.5;
            total += area;
            // Grout color (allowing for per-facet jitter).
            if (col[0][0] / g.red - col[0][1] / g.green).abs() < 0.02 && (col[0][0] / g.red - col[0][2] / g.blue).abs() < 0.02 {
                grout += area;
            }
        }
        (grout, total)
    }

    #[test]
    fn a_lone_block_has_no_joints_but_touching_blocks_do() {
        let mut t = world();
        let size = 1.5;
        let cube = |x: f32| Shape::Box { center: Vec3::new(x, 4.0 + size * 0.45, -3.0), half: Vec3::splat(size / 2.0), rotation: Quat::IDENTITY };
        let c = IVec3::new(-1, 0, -1);

        assert!(t.sculpt(cube(-5.0), brick(1)));
        assert_eq!(grout_area(&t, c).0, 0.0, "nothing to join against yet (ground isn't masonry)");

        assert!(t.sculpt(cube(-5.0 + size * 0.95), brick(2)));
        let (grout, total) = grout_area(&t, c);
        assert!(grout > 0.0, "the touching pair should show a mortar line");
        // A thin line: front, back and top crossings of a ~0.12 m joint over
        // ~1.5 m of block height, a few percent of the visible area at most.
        assert!(grout / total < 0.06, "mortar should be a thin line, got {:.1}% of the surface", 100.0 * grout / total);
    }
}
