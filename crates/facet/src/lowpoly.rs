//! A tiny toolkit for building flat-shaded, per-face-colored meshes from
//! faceted primitives (tapered prisms, boxes, jittered blobs). Matches the
//! terrain's look: every triangle has its own normal and one color.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;

#[derive(Default)]
pub struct MeshBuilder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
}

impl MeshBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    /// Scale everything built so far by `s` per axis (about the origin),
    /// keeping the normals true to the stretched faces.
    pub fn stretch(&mut self, s: Vec3) {
        for p in &mut self.positions {
            *p = (Vec3::from_array(*p) * s).to_array();
        }
        for n in &mut self.normals {
            *n = (Vec3::from_array(*n) / s).normalize_or_zero().to_array();
        }
    }

    /// One flat triangle, wound so it faces away from `inside`.
    pub fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, inside: Vec3, color: Color) {
        let mut n = (b - a).cross(c - a);
        if n.length_squared() < 1e-12 {
            return;
        }
        let (b, c) = if n.dot((a + b + c) / 3.0 - inside) < 0.0 {
            n = -n;
            (c, b)
        } else {
            (b, c)
        };
        let n = n.normalize();
        let lin = color.to_linear();
        // A touch of per-facet variation, like the terrain.
        let k = 1.0 + 0.05 * hash((a + b + c) / 3.0);
        let col = [lin.red * k, lin.green * k, lin.blue * k, lin.alpha];
        for p in [a, b, c] {
            self.positions.push(p.to_array());
            self.normals.push(n.to_array());
            self.colors.push(col);
        }
    }

    /// A tapered prism from `a` (radius `ra`) to `b` (radius `rb`) with
    /// `sides` flat faces and capped ends. `squash` scales the cross-section
    /// along the second axis (e.g. 0.7 for a flattened torso).
    pub fn prism(&mut self, a: Vec3, b: Vec3, ra: f32, rb: f32, sides: u32, squash: f32, color: Color) {
        let axis = (b - a).normalize_or(Vec3::Y);
        // Keep the cross-section's "wide" axis horizontal (x) when possible.
        let u = if axis.dot(Vec3::X).abs() < 0.9 { (Vec3::X - axis * axis.dot(Vec3::X)).normalize() } else { axis.any_orthonormal_vector() };
        let v = axis.cross(u) * squash;
        let ring = |c: Vec3, r: f32| -> Vec<Vec3> {
            (0..sides)
                .map(|i| {
                    let t = i as f32 / sides as f32 * std::f32::consts::TAU;
                    c + (u * t.cos() + v * t.sin()) * r
                })
                .collect()
        };
        let (ra_ring, rb_ring) = (ring(a, ra), ring(b, rb));
        let mid = (a + b) * 0.5;
        for i in 0..sides as usize {
            let j = (i + 1) % sides as usize;
            self.tri(ra_ring[i], ra_ring[j], rb_ring[j], mid, color);
            self.tri(ra_ring[i], rb_ring[j], rb_ring[i], mid, color);
            self.tri(a, ra_ring[i], ra_ring[j], mid, color);
            self.tri(b, rb_ring[j], rb_ring[i], mid, color);
        }
    }

    /// An axis-aligned box.
    pub fn cuboid(&mut self, center: Vec3, half: Vec3, color: Color) {
        let c = |x: f32, y: f32, z: f32| center + half * Vec3::new(x, y, z);
        let faces = [
            [c(-1., -1., 1.), c(1., -1., 1.), c(1., 1., 1.), c(-1., 1., 1.)],
            [c(1., -1., -1.), c(-1., -1., -1.), c(-1., 1., -1.), c(1., 1., -1.)],
            [c(1., -1., 1.), c(1., -1., -1.), c(1., 1., -1.), c(1., 1., 1.)],
            [c(-1., -1., -1.), c(-1., -1., 1.), c(-1., 1., 1.), c(-1., 1., -1.)],
            [c(-1., 1., 1.), c(1., 1., 1.), c(1., 1., -1.), c(-1., 1., -1.)],
            [c(-1., -1., -1.), c(1., -1., -1.), c(1., -1., 1.), c(-1., -1., 1.)],
        ];
        for [p0, p1, p2, p3] in faces {
            self.tri(p0, p1, p2, center, color);
            self.tri(p0, p2, p3, center, color);
        }
    }

    /// A faceted blob: an icosphere (80 faces) with radii `radius` per axis,
    /// vertices jittered by `jitter` (fraction) for an organic, hand-cut look.
    /// `keep` filters faces by their center (e.g. only the top for a hair cap).
    pub fn blob(&mut self, center: Vec3, radius: Vec3, jitter: f32, seed: u32, color: Color, keep: impl Fn(Vec3) -> bool) {
        let (verts, faces) = icosphere();
        let pts: Vec<Vec3> = verts
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let j = 1.0 + jitter * hash(*v * 13.1 + Vec3::splat(seed as f32 * 0.37 + i as f32 * 0.011));
                center + *v * radius * j
            })
            .collect();
        for [a, b, c] in faces {
            let unit = (verts[a] + verts[b] + verts[c]) / 3.0;
            if keep(unit) {
                self.tri(pts[a], pts[b], pts[c], center, color);
            }
        }
    }

    /// A muscled tube: one continuous surface from `a` to `b` whose
    /// cross-section follows the `radius` profile (pairs of (t, r), t = 0 at
    /// `a` .. 1 at `b`, linearly interpolated), squashed front-to-back by
    /// `squash`, and swollen by each [`Bulge`]. Muscles blend into each other
    /// with no creases, unlike overlapping blobs. `color` picks each band's
    /// color by its t (for sleeves, wristbands, boots).
    #[allow(clippy::too_many_arguments)]
    pub fn limb(&mut self, a: Vec3, b: Vec3, rings: u32, sides: u32, squash: f32, radius: &[(f32, f32)], bulges: &[Bulge], color: impl Fn(f32) -> Color) {
        self.limb_painted(a, b, rings, sides, squash, radius, bulges, |t, _| color(t));
    }

    /// A [`limb`](Self::limb) colored face by face: `color(t, out)` gets
    /// the face's t and which way it faces across the tube (model space,
    /// unit), so one side can differ: a pale belly, a striped back.
    #[allow(clippy::too_many_arguments)]
    pub fn limb_painted(&mut self, a: Vec3, b: Vec3, rings: u32, sides: u32, squash: f32, radius: &[(f32, f32)], bulges: &[Bulge], color: impl Fn(f32, Vec3) -> Color) {
        let rings = rings.max(1);
        let tube = Tube { a, b, squash, radius, bulges };
        let (u, v) = tube.frame();
        let ts: Vec<f32> = (0..=rings).map(|i| i as f32 / rings as f32).collect();
        let all: Vec<Vec<Vec3>> = ts.iter().map(|&t| (0..sides).map(|i| tube.point(t, around(u, v, i, sides))).collect()).collect();
        let centers: Vec<Vec3> = ts.iter().map(|&t| a.lerp(b, t)).collect();
        self.skin(&all, &centers, &ts, &|_| (u, v), &color);
    }

    /// A tube along a smooth curve through `path` (at least two points; a
    /// Catmull-Rom spline, so it passes through each): the same faceted
    /// rings as a [`limb`](Self::limb), but bending, for tails and horns.
    /// The `radius` profile runs by length along it (t = 0 at the first
    /// point .. 1 at the last); the cross-section stays square to the curve,
    /// its u axis horizontal at the start where it can be and `squash`
    /// scaling the other. `color(t, out)` as for
    /// [`limb_painted`](Self::limb_painted).
    pub fn sweep(&mut self, path: &[Vec3], rings: u32, sides: u32, squash: f32, radius: &[(f32, f32)], color: impl Fn(f32, Vec3) -> Color) {
        if path.len() < 2 {
            return;
        }
        let rings = rings.max(1) as usize;
        // Points along the curve, evenly by spline parameter, then t by
        // length.
        let centers: Vec<Vec3> = (0..=rings).map(|k| spline_point(path, k as f32 / rings as f32)).collect();
        let mut ts = vec![0.0f32];
        for k in 1..=rings {
            ts.push(ts[k - 1] + centers[k].distance(centers[k - 1]));
        }
        let length = ts[rings].max(1e-6);
        ts.iter_mut().for_each(|t| *t /= length);
        // Frames carried along the curve with as little twist as possible.
        let tangent = |k: usize| (centers[(k + 1).min(rings)] - centers[k.saturating_sub(1)]).normalize_or(Vec3::Y);
        let first = tangent(0);
        let u0 = if first.dot(Vec3::X).abs() < 0.9 { (Vec3::X - first * first.dot(Vec3::X)).normalize() } else { first.any_orthonormal_vector() };
        let mut frames = vec![(u0, first.cross(u0))];
        for k in 1..=rings {
            let turn = Quat::from_rotation_arc(tangent(k - 1), tangent(k));
            let u = turn * frames[k - 1].0;
            frames.push((u, tangent(k).cross(u)));
        }
        let all: Vec<Vec<Vec3>> = (0..=rings)
            .map(|k| {
                let (u, v) = frames[k];
                let r = profile(radius, ts[k]);
                (0..sides)
                    .map(|i| {
                        let th = i as f32 / sides as f32 * std::f32::consts::TAU;
                        centers[k] + u * th.cos() * r + v * th.sin() * r * squash
                    })
                    .collect()
            })
            .collect();
        self.skin(&all, &centers, &ts, &|k| frames[k], &color);
    }

    /// Faces between successive rings (`sides` points each, around their
    /// `centers`), and caps at both ends. `frame(k)` is ring k's
    /// cross-section axes (for telling `color` which way a face faces).
    fn skin(&mut self, all: &[Vec<Vec3>], centers: &[Vec3], ts: &[f32], frame: &dyn Fn(usize) -> (Vec3, Vec3), color: &dyn Fn(f32, Vec3) -> Color) {
        let n = all[0].len();
        let rings = all.len() - 1;
        for k in 0..rings {
            let (r0, r1) = (&all[k], &all[k + 1]);
            let mid = (centers[k] + centers[k + 1]) * 0.5;
            let t = (ts[k] + ts[k + 1]) * 0.5;
            let (fu, fv) = frame(k);
            for i in 0..n {
                let j = (i + 1) % n;
                // Facing: halfway round between its two edges.
                let out = around(fu, fv, 2 * i as u32 + 1, 2 * n as u32);
                let col = color(t, out);
                self.tri(r0[i], r0[j], r1[j], mid, col);
                self.tri(r0[i], r1[j], r1[i], mid, col);
            }
        }
        let (first, last) = (&all[0], &all[rings]);
        let (a, b) = (centers[0], centers[rings]);
        let axis = (b - a).normalize_or(Vec3::Y);
        // (Each cap faces away from its neighbouring ring.)
        let (inside_a, inside_b) = (centers[1].lerp(a, 0.5), centers[rings - 1].lerp(b, 0.5));
        for i in 0..n {
            let j = (i + 1) % n;
            self.tri(a, first[i], first[j], inside_a, color(0.0, -axis));
            self.tri(b, last[j], last[i], inside_b, color(1.0, axis));
        }
    }

    /// A faceted solid between two outlines (same point count, going around
    /// the same way), capped at both ends: crisp planes for hard-edged forms
    /// like a jaw. Best for roughly convex outlines.
    pub fn band(&mut self, bottom: &[Vec3], top: &[Vec3], color: Color) {
        let n = bottom.len().min(top.len());
        if n < 3 {
            return;
        }
        let center = (bottom.iter().chain(top.iter()).copied().sum::<Vec3>()) / (2 * n) as f32;
        let (cb, ct) = (bottom[..n].iter().copied().sum::<Vec3>() / n as f32, top[..n].iter().copied().sum::<Vec3>() / n as f32);
        for i in 0..n {
            let j = (i + 1) % n;
            self.tri(bottom[i], bottom[j], top[j], center, color);
            self.tri(bottom[i], top[j], top[i], center, color);
            self.tri(cb, bottom[i], bottom[j], center, color);
            self.tri(ct, top[i], top[j], center, color);
        }
    }

    pub fn build(self) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh
    }
}

/// The shape of a [`MeshBuilder::limb`], for finding points on its surface
/// (e.g. to place eyes on a sculpted face).
#[derive(Clone, Copy)]
pub struct Tube<'a> {
    pub a: Vec3,
    pub b: Vec3,
    pub squash: f32,
    pub radius: &'a [(f32, f32)],
    pub bulges: &'a [Bulge],
}

impl Tube<'_> {
    fn axis(&self) -> Vec3 {
        (self.b - self.a).normalize_or(Vec3::Y)
    }

    /// Cross-section frame: u horizontal (x) when possible; v (the squashed
    /// axis) is the other one, front/back for an upright limb.
    fn frame(&self) -> (Vec3, Vec3) {
        let axis = self.axis();
        let u = if axis.dot(Vec3::X).abs() < 0.9 { (Vec3::X - axis * axis.dot(Vec3::X)).normalize() } else { axis.any_orthonormal_vector() };
        (u, axis.cross(u))
    }

    /// The surface point at `t` along the tube, in direction `dir` across it.
    pub fn point(&self, t: f32, dir: Vec3) -> Vec3 {
        let axis = self.axis();
        let (u, v) = self.frame();
        let th = dir.dot(v).atan2(dir.dot(u));
        let (cos, sin) = (th.cos(), th.sin());
        let r = profile(self.radius, t);
        let swell: f32 = self.bulges.iter().map(|m| m.at(t, u * cos + v * sin, axis)).sum();
        self.a.lerp(self.b, t) + u * cos * (r + swell) + v * sin * (r * self.squash + swell)
    }
}

/// One muscle on a [`MeshBuilder::limb`]: a swell over part of its length,
/// facing one way around it.
#[derive(Clone, Copy, Debug)]
pub struct Bulge {
    /// Span along the limb (t, 0..1) where it rises, peaks and falls.
    pub start: f32,
    pub peak: f32,
    pub end: f32,
    /// Which way it faces (model space; only the part across the limb counts).
    pub dir: Vec3,
    /// Half-width around the limb (radians).
    pub spread: f32,
    /// How far it swells out at its peak (m).
    pub height: f32,
}

impl Bulge {
    pub fn new(span: (f32, f32, f32), dir: Vec3, spread: f32, height: f32) -> Self {
        Self { start: span.0, peak: span.1, end: span.2, dir, spread, height }
    }

    /// Swell at `t` along the limb, in cross-section direction `dir`.
    fn at(&self, t: f32, dir: Vec3, axis: Vec3) -> f32 {
        if t <= self.start || t >= self.end {
            return 0.0;
        }
        let s = if t < self.peak {
            smooth((t - self.start) / (self.peak - self.start).max(1e-4))
        } else {
            smooth((self.end - t) / (self.end - self.peak).max(1e-4))
        };
        let face = (self.dir - axis * self.dir.dot(axis)).normalize_or_zero();
        let angle = dir.dot(face).clamp(-1.0, 1.0).acos();
        if angle >= self.spread {
            return 0.0;
        }
        let around = (angle / self.spread * std::f32::consts::FRAC_PI_2).cos();
        self.height * s * around * around
    }
}

/// Direction `i` of `sides` round a cross-section with axes `u`, `v`.
fn around(u: Vec3, v: Vec3, i: u32, sides: u32) -> Vec3 {
    let th = i as f32 / sides as f32 * std::f32::consts::TAU;
    u * th.cos() + v * th.sin()
}

/// The point `s` (0..1) of the way along the Catmull-Rom spline through
/// `path` that [`MeshBuilder::sweep`] follows (each span between two
/// points taking an equal share of `s`).
pub fn spline_point(path: &[Vec3], s: f32) -> Vec3 {
    let spans = path.len() - 1;
    let x = s.clamp(0.0, 1.0) * spans as f32;
    let i = (x.floor() as usize).min(spans - 1);
    let f = x - i as f32;
    let at = |k: isize| path[k.clamp(0, spans as isize) as usize];
    let (p0, p1, p2, p3) = (at(i as isize - 1), at(i as isize), at(i as isize + 1), at(i as isize + 2));
    let (f2, f3) = (f * f, f * f * f);
    0.5 * (2.0 * p1 + (p2 - p0) * f + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * f2 + (3.0 * p1 - p0 - 3.0 * p2 + p3) * f3)
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Piecewise-linear radius profile.
fn profile(points: &[(f32, f32)], t: f32) -> f32 {
    match points {
        [] => 0.0,
        [(_, r)] => *r,
        _ => {
            if t <= points[0].0 {
                return points[0].1;
            }
            for w in points.windows(2) {
                let ((t0, r0), (t1, r1)) = (w[0], w[1]);
                if t <= t1 {
                    return r0 + (r1 - r0) * ((t - t0) / (t1 - t0).max(1e-6));
                }
            }
            points[points.len() - 1].1
        }
    }
}

/// Unit icosphere subdivided once: 42 vertices, 80 faces.
fn icosphere() -> (Vec<Vec3>, Vec<[usize; 3]>) {
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let mut v: Vec<Vec3> = [
        (-1., t, 0.), (1., t, 0.), (-1., -t, 0.), (1., -t, 0.),
        (0., -1., t), (0., 1., t), (0., -1., -t), (0., 1., -t),
        (t, 0., -1.), (t, 0., 1.), (-t, 0., -1.), (-t, 0., 1.),
    ]
    .iter()
    .map(|&(x, y, z)| Vec3::new(x, y, z).normalize())
    .collect();
    let base: [[usize; 3]; 20] = [
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    let mut cache = std::collections::HashMap::new();
    let mut mid = |a: usize, b: usize, v: &mut Vec<Vec3>| -> usize {
        *cache.entry((a.min(b), a.max(b))).or_insert_with(|| {
            v.push(((v[a] + v[b]) * 0.5).normalize());
            v.len() - 1
        })
    };
    let mut faces = Vec::new();
    for [a, b, c] in base {
        let (ab, bc, ca) = (mid(a, b, &mut v), mid(b, c, &mut v), mid(c, a, &mut v));
        faces.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
    }
    (v, faces)
}

/// Deterministic value in [-1, 1].
pub fn hash(p: Vec3) -> f32 {
    let q = (p * 17.31).floor().as_ivec3();
    let mut h = (q.x as u32).wrapping_mul(0x8da6_b343) ^ (q.y as u32).wrapping_mul(0xd816_3841) ^ (q.z as u32).wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 32767.5 - 1.0
}

/// Small deterministic RNG for picking looks and wander targets.
#[derive(Clone, Copy, Debug)]
pub struct Rng(pub u32);

/// (Never zero: xorshift would stay there.)
impl Default for Rng {
    fn default() -> Self {
        Rng(0x9e37_79b9)
    }
}

impl Rng {
    pub fn next(&mut self) -> u32 {
        // xorshift32
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// Uniform in [0, 1).
    pub fn f(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1u32 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f()
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        // High bits: xorshift's low bits are poorly mixed.
        items[(((self.next() >> 8) as u64 * items.len() as u64) >> 24) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every face of a bent sweep faces away from the curve it's swept
    /// along (none turned inward at the bends, the ends capped outward).
    #[test]
    fn sweep_faces_point_out() {
        let path = [Vec3::ZERO, Vec3::new(0.0, -0.1, 0.4), Vec3::new(0.2, -0.5, 0.8), Vec3::new(0.3, -0.9, 0.9)];
        let mut b = MeshBuilder::new();
        b.sweep(&path, 16, 7, 0.8, &[(0.0, 0.1), (1.0, 0.02)], |_, _| Color::WHITE);
        let samples: Vec<Vec3> = (0..=400).map(|k| spline_point(&path, k as f32 / 400.0)).collect();
        assert!(!b.positions.is_empty());
        for (k, tri) in b.positions.chunks(3).enumerate() {
            let [a, p, q] = [tri[0], tri[1], tri[2]].map(Vec3::from_array);
            let center = (a + p + q) / 3.0;
            let near = samples.iter().copied().min_by(|x, y| x.distance(center).total_cmp(&y.distance(center))).unwrap();
            let n = Vec3::from_array(b.normals[3 * k]);
            // (A cap's center sits on the curve: it faces along it, outward.)
            let ends = [path[0], path[3]];
            if ends.iter().any(|e| e.distance(near) < 1e-3) && center.distance(near) < 0.12 {
                continue;
            }
            assert!(n.dot(center - near) > 0.0, "face {k} at {center} faces in");
        }
    }

    /// A painted limb tells its faces apart by which way they face.
    #[test]
    fn limb_paints_by_facing() {
        let (front, back) = (Color::srgb(1.0, 0.0, 0.0), Color::srgb(0.0, 0.0, 1.0));
        let mut b = MeshBuilder::new();
        b.limb_painted(Vec3::ZERO, Vec3::Y, 2, 8, 1.0, &[(0.0, 0.1)], &[], |_, out| if out.z < 0.0 { front } else { back });
        for (k, tri) in b.positions.chunks(3).enumerate() {
            let center = tri.iter().map(|p| Vec3::from_array(*p)).sum::<Vec3>() / 3.0;
            let n = Vec3::from_array(b.normals[3 * k]);
            if n.y.abs() > 0.9 {
                continue; // caps
            }
            let red = b.colors[3 * k][0] > b.colors[3 * k][2];
            assert_eq!(red, center.z < 0.0, "face at {center}");
        }
    }
}
