//! Marching cubes → flat-shaded, per-triangle-colored mesh.
//!
//! Every triangle gets its own three vertices (no sharing), so normals are per
//! face and lighting reads as hard facets: the low-poly look. Color is per
//! face too: the material of the cube's solid corners, using its "top" color
//! when the face points up and its "side" color otherwise.

use bevy::math::{IVec3, Vec3};

use crate::field::*;
use crate::palette::Palette;
use crate::tables::TRI_TABLE;

/// Corner offsets in cell space (matches the table's corner numbering).
const CORNERS: [IVec3; 8] = [
    IVec3::new(0, 0, 0),
    IVec3::new(1, 0, 0),
    IVec3::new(1, 1, 0),
    IVec3::new(0, 1, 0),
    IVec3::new(0, 0, 1),
    IVec3::new(1, 0, 1),
    IVec3::new(1, 1, 1),
    IVec3::new(0, 1, 1),
];

const EDGES: [(usize, usize); 12] = [
    (0, 1), (1, 2), (2, 3), (3, 0),
    (4, 5), (5, 6), (6, 7), (7, 4),
    (0, 4), (1, 5), (2, 6), (3, 7),
];

#[derive(Clone, Copy)]
pub struct MeshSettings {
    /// Voxel edge length in world units.
    pub voxel_size: f32,
    /// 1.0 = vertices sit on the true interpolated surface; 0.0 = every
    /// vertex snaps to its edge midpoint (chunkier, more stylized facets).
    pub interpolation: f32,
}

#[derive(Default)]
pub struct ChunkMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 4]>,
    /// World-space triangles (same as the render mesh) for collision.
    pub triangles: Vec<[Vec3; 3]>,
}

impl ChunkMesh {
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }
}

pub fn mesh_chunk(data: &ChunkData, chunk: IVec3, palette: &Palette, settings: MeshSettings) -> ChunkMesh {
    let mut out = ChunkMesh::default();
    if !data.has_surface() {
        return out;
    }
    let origin = chunk_origin(chunk).as_vec3();
    let s = settings.voxel_size;

    let mut vals = [0.0f32; 8];
    let mut mats = [0u8; 8];
    let mut edge_pts = [Vec3::ZERO; 12];
    for y in 0..CHUNK {
        for z in 0..CHUNK {
            for x in 0..CHUNK {
                let cell = IVec3::new(x, y, z);
                let mut case = 0usize;
                for (i, c) in CORNERS.iter().enumerate() {
                    let (d, m) = data.get(cell + *c);
                    vals[i] = d as f32;
                    mats[i] = m;
                    if d > 0 {
                        case |= 1 << i;
                    }
                }
                if case == 0 || case == 255 {
                    continue;
                }

                for (e, &(a, b)) in EDGES.iter().enumerate() {
                    let (va, vb) = (vals[a], vals[b]);
                    if (va > 0.0) == (vb > 0.0) {
                        continue;
                    }
                    let t = (va / (va - vb)).clamp(0.0, 1.0);
                    let t = 0.5 + (t - 0.5) * settings.interpolation;
                    let pa = (cell + CORNERS[a]).as_vec3();
                    let pb = (cell + CORNERS[b]).as_vec3();
                    edge_pts[e] = (origin + pa.lerp(pb, t)) * s;
                }

                // Density gradient points into the solid; faces must point away.
                let grad = Vec3::new(
                    vals[1] + vals[2] + vals[5] + vals[6] - vals[0] - vals[3] - vals[4] - vals[7],
                    vals[2] + vals[3] + vals[6] + vals[7] - vals[0] - vals[1] - vals[4] - vals[5],
                    vals[4] + vals[5] + vals[6] + vals[7] - vals[0] - vals[1] - vals[2] - vals[3],
                );
                let material = majority_solid(&mats, case);
                let look = palette.look(material);

                let tri = &TRI_TABLE[case];
                let mut i = 0;
                while i < 16 && tri[i] >= 0 {
                    let a = edge_pts[tri[i] as usize];
                    let mut b = edge_pts[tri[i + 1] as usize];
                    let mut c = edge_pts[tri[i + 2] as usize];
                    i += 3;
                    let mut n = (b - a).cross(c - a);
                    if n.length_squared() < 1e-12 {
                        continue; // degenerate sliver
                    }
                    if n.dot(grad) > 0.0 {
                        std::mem::swap(&mut b, &mut c);
                        n = -n;
                    }
                    let n = n.normalize();
                    let base = if n.y > palette.top_threshold { look.top } else { look.side };
                    let jitter = 1.0 + palette.facet_jitter * hash_signed((a + b + c) / 3.0);
                    let lin = base.to_linear();
                    let color = [lin.red * jitter, lin.green * jitter, lin.blue * jitter, 1.0];

                    for p in [a, b, c] {
                        out.positions.push(p.to_array());
                        out.normals.push(n.to_array());
                        out.colors.push(color);
                    }
                    out.triangles.push([a, b, c]);
                }
            }
        }
    }
    out
}

/// The most common material among the cube's solid corners.
fn majority_solid(mats: &[u8; 8], case: usize) -> u8 {
    let mut best = (0u8, 0u8);
    for i in 0..8 {
        if case & (1 << i) == 0 || mats[i] == AIR {
            continue;
        }
        let count = (0..8).filter(|&j| case & (1 << j) != 0 && mats[j] == mats[i]).count() as u8;
        if count > best.1 {
            best = (mats[i], count);
        }
    }
    if best.1 == 0 { crate::palette::mat::STONE } else { best.0 }
}

/// Deterministic per-position value in [-1, 1].
fn hash_signed(p: Vec3) -> f32 {
    let q = (p * 7.31).floor().as_ivec3();
    let mut h = (q.x as u32).wrapping_mul(0x8da6_b343)
        ^ (q.y as u32).wrapping_mul(0xd816_3841)
        ^ (q.z as u32).wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 32767.5 - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::{Flat, Generator};

    #[test]
    fn flat_ground_faces_up() {
        let data = Flat { height: 10.5 }.generate(IVec3::ZERO, 1.0);
        let mesh = mesh_chunk(&data, IVec3::ZERO, &Palette::default(), MeshSettings { voxel_size: 1.0, interpolation: 1.0 });
        assert!(!mesh.is_empty());
        for n in &mesh.normals {
            assert!(n[1] > 0.99, "normal {n:?} should point up");
        }
        for p in &mesh.positions {
            assert!((p[1] - 10.5).abs() < 0.02, "vertex {p:?} off the surface");
        }
    }

    #[test]
    fn air_chunk_is_empty() {
        let mesh = mesh_chunk(&ChunkData::air(), IVec3::ZERO, &Palette::default(), MeshSettings { voxel_size: 1.0, interpolation: 1.0 });
        assert!(mesh.is_empty());
    }
}
