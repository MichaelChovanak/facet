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
        let rings = rings.max(1);
        let tube = Tube { a, b, squash, radius, bulges };
        let (u, v) = tube.frame();
        let ring_at = |t: f32| -> Vec<Vec3> {
            (0..sides)
                .map(|i| {
                    let th = i as f32 / sides as f32 * std::f32::consts::TAU;
                    tube.point(t, u * th.cos() + v * th.sin())
                })
                .collect()
        };
        let ts: Vec<f32> = (0..=rings).map(|i| i as f32 / rings as f32).collect();
        let all: Vec<Vec<Vec3>> = ts.iter().map(|&t| ring_at(t)).collect();
        let n = sides as usize;
        for k in 0..rings as usize {
            let (r0, r1) = (&all[k], &all[k + 1]);
            let mid = a.lerp(b, (ts[k] + ts[k + 1]) * 0.5);
            let col = color((ts[k] + ts[k + 1]) * 0.5);
            for i in 0..n {
                let j = (i + 1) % n;
                self.tri(r0[i], r0[j], r1[j], mid, col);
                self.tri(r0[i], r1[j], r1[i], mid, col);
            }
        }
        // Caps.
        let (first, last) = (&all[0], &all[rings as usize]);
        for i in 0..n {
            let j = (i + 1) % n;
            self.tri(a, first[i], first[j], a.lerp(b, 0.5), color(0.0));
            self.tri(b, last[j], last[i], a.lerp(b, 0.5), color(1.0));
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
        items[((self.next() >> 8) as u64 * items.len() as u64 >> 24) as usize]
    }
}
