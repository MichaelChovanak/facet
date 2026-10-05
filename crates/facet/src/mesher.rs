//! Marching cubes → flat-shaded, per-triangle-colored mesh.
//!
//! Every triangle gets its own three vertices (no sharing), so normals are per
//! face and lighting reads as hard facets: the low-poly look. Color is per
//! face too: the material of the cube's solid corners, using its "top" color
//! when the face points up and its "side" color otherwise.
//!
//! Masonry joints: where a triangle spans two stones, each vertex gets its
//! stone's distance to the joint (negated for the "other" stone), and the
//! triangle is split along the +/- grout-width iso-lines. Crisp mortar lines,
//! as thin as you like, still flat-colored polygons.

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
    let mut joints = [NO_JOINT; 8];
    let mut edge_pts = [Vec3::ZERO; 12];
    let mut edge_joints = [NO_JOINT; 12];
    let grout = palette.grout.to_linear();
    // Grout half-width in the joint field's units (voxels).
    let gw = palette.grout_half_width / s;
    for y in 0..CHUNK {
        for z in 0..CHUNK {
            for x in 0..CHUNK {
                let cell = IVec3::new(x, y, z);
                let mut case = 0usize;
                for (i, c) in CORNERS.iter().enumerate() {
                    let (d, m) = data.get(cell + *c);
                    vals[i] = d as f32;
                    mats[i] = m;
                    joints[i] = data.joint(cell + *c);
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
                    // The vertex belongs to the stone on its solid side.
                    edge_joints[e] = if va > 0.0 { joints[a] } else { joints[b] };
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
                    let (ea, mut eb, mut ec) = (tri[i] as usize, tri[i + 1] as usize, tri[i + 2] as usize);
                    i += 3;
                    let a = edge_pts[ea];
                    let mut n = (edge_pts[eb] - a).cross(edge_pts[ec] - a);
                    if n.length_squared() < 1e-12 {
                        continue; // degenerate sliver
                    }
                    if n.dot(grad) > 0.0 {
                        std::mem::swap(&mut eb, &mut ec);
                        n = -n;
                    }
                    let (b, c) = (edge_pts[eb], edge_pts[ec]);
                    let n = n.normalize();
                    let base = if n.y > palette.top_threshold { look.top } else { look.side };
                    let jitter = 1.0 + palette.facet_jitter * hash_signed((a + b + c) / 3.0);
                    let lin = base.to_linear();
                    let color = [lin.red * jitter, lin.green * jitter, lin.blue * jitter, 1.0];

                    let grout_color = [grout.red * jitter, grout.green * jitter, grout.blue * jitter, 1.0];
                    let mut emit = |p: Vec3, col: [f32; 4]| {
                        out.positions.push(p.to_array());
                        out.normals.push(n.to_array());
                        out.colors.push(col);
                    };
                    match joint_values([edge_joints[ea], edge_joints[eb], edge_joints[ec]]) {
                        // No joint near this triangle: one plain facet.
                        None => {
                            for p in [a, b, c] {
                                emit(p, color);
                            }
                        }
                        // Cut into stone | mortar | stone bands along the joint.
                        Some(v) => {
                            let poly = [(a, v[0]), (b, v[1]), (c, v[2])];
                            let (stone_lo, rest) = split_poly(&poly, -gw);
                            let (mortar, stone_hi) = split_poly(&rest, gw);
                            for (piece, col) in [(stone_lo, color), (mortar, grout_color), (stone_hi, color)] {
                                for k in 1..piece.len().saturating_sub(1) {
                                    for p in [piece[0].0, piece[k].0, piece[k + 1].0] {
                                        emit(p, col);
                                    }
                                }
                            }
                        }
                    }
                    out.triangles.push([a, b, c]);
                }
            }
        }
    }
    out
}

/// For a triangle spanning two stones: signed distance to the joint at each
/// vertex (positive on the first stone's side). None = one stone only.
fn joint_values(j: [Joint; 3]) -> Option<[f32; 3]> {
    let r = j.iter().find(|x| x.stone != 0)?.stone;
    if j.iter().all(|x| x.stone == r || x.stone == 0) {
        return None;
    }
    Some(j.map(|x| {
        let d = x.distance().unwrap_or(SEAM_RANGE);
        if x.stone == r || x.stone == 0 { d } else { -d }
    }))
}

type Poly = Vec<(Vec3, f32)>;

/// Split a convex polygon (points with a scalar each) at `value = k`:
/// returns the parts below and above. Winding is preserved.
fn split_poly(poly: &[(Vec3, f32)], k: f32) -> (Poly, Poly) {
    let (mut lo, mut hi) = (Vec::new(), Vec::new());
    for i in 0..poly.len() {
        let (p, a) = poly[i];
        let (q, b) = poly[(i + 1) % poly.len()];
        if a < k { lo.push((p, a)) } else { hi.push((p, a)) }
        if (a < k) != (b < k) {
            let t = (k - a) / (b - a);
            let x = (p.lerp(q, t), k);
            lo.push(x);
            hi.push(x);
        }
    }
    (lo, hi)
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
