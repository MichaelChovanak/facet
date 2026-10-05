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

    pub fn build(self) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh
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
