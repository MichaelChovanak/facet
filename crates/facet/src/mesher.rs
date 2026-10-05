//! Marching cubes → flat-shaded, per-triangle-colored mesh.
//!
//! Every triangle gets its own three vertices (no sharing), so normals are per
//! face and lighting reads as hard facets: the low-poly look. Color is per
//! face too: the material of the cube's solid corners, using its "top" color
//! when the face points up and its "side" color otherwise.
//!
//! Masonry joints: each masonry triangle is divided exactly by which nearby
//! stone each point is closest to (using the stones' shapes), and a strip
//! along every boundary becomes mortar. Straight, crisp joints of any width,
//! T-junctions and corners included, still flat-colored polygons.

use bevy::math::{IVec3, Vec3};

use crate::field::*;
use crate::palette::Palette;
use crate::query::Shape;
use crate::terrain::Stones;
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

pub fn mesh_chunk(data: &ChunkData, chunk: IVec3, palette: &Palette, settings: MeshSettings, stones: &Stones) -> ChunkMesh {
    let mut out = ChunkMesh::default();
    if !data.has_surface() {
        return out;
    }
    let origin = chunk_origin(chunk).as_vec3();
    let s = settings.voxel_size;

    let mut vals = [0.0f32; 8];
    let mut mats = [0u8; 8];
    let mut corner_stones = [NO_STONE; 8];
    let mut edge_pts = [Vec3::ZERO; 12];
    let mut edge_stones = [NO_STONE; 12];
    let grout = palette.grout.to_linear();
    let gw = palette.grout_half_width;
    for y in 0..CHUNK {
        for z in 0..CHUNK {
            for x in 0..CHUNK {
                let cell = IVec3::new(x, y, z);
                let mut case = 0usize;
                for (i, c) in CORNERS.iter().enumerate() {
                    let (d, m) = data.get(cell + *c);
                    vals[i] = d as f32;
                    mats[i] = m;
                    corner_stones[i] = data.stone(cell + *c);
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
                    edge_stones[e] = if va > 0.0 { corner_stones[a] } else { corner_stones[b] };
                }

                // Stones near this cell (from a ring of samples around it), so
                // joints are found even when they fall between this cell's
                // corners.
                let near = if corner_stones.iter().any(|&s| s != NO_STONE) {
                    nearby_stones(data, cell, stones)
                } else {
                    Vec::new()
                };

                // Density gradient points into the solid; faces must point away.
                let grad = Vec3::new(
                    vals[1] + vals[2] + vals[5] + vals[6] - vals[0] - vals[3] - vals[4] - vals[7],
                    vals[2] + vals[3] + vals[6] + vals[7] - vals[0] - vals[1] - vals[4] - vals[5],
                    vals[4] + vals[5] + vals[6] + vals[7] - vals[0] - vals[1] - vals[2] - vals[3],
                );
                let material = majority_solid(&mats, case);
                let look = palette.look(material);
                // Where a placed block meets natural ground, the seam facets take
                // the ground's colors so walls rise cleanly out of the terrain.
                let mut ground_case = 0;
                for i in 0..8 {
                    if case & (1 << i) != 0 && corner_stones[i] == NO_STONE {
                        ground_case |= 1 << i;
                    }
                }
                let ground_look = (ground_case != 0).then(|| palette.look(majority_solid(&mats, ground_case)));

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
                    let owners = [edge_stones[ea], edge_stones[eb], edge_stones[ec]];
                    let seam_with_ground = owners.iter().any(|&s| s == NO_STONE) && owners.iter().any(|&s| s != NO_STONE);
                    let look = match ground_look {
                        Some(g) if seam_with_ground => g,
                        _ => look,
                    };
                    let base = if n.y > palette.top_threshold { look.top } else { look.side };
                    let lin = base.to_linear();
                    let facet = palette.facet_jitter * hash_signed((a + b + c) / 3.0);
                    // Natural terrain varies per facet; a masonry stone is one even color.
                    let shade = |stone: StoneId| {
                        let k = 1.0 + if stone == 0 { facet } else { palette.stone_jitter * hash_stone(stone) };
                        [lin.red * k, lin.green * k, lin.blue * k, 1.0]
                    };
                    let grout_color = [grout.red, grout.green, grout.blue, 1.0];
                    let mut emit = |p: Vec3, col: [f32; 4]| {
                        out.positions.push(p.to_array());
                        out.normals.push(n.to_array());
                        out.colors.push(col);
                    };
                    if near.len() < 2 || owners.iter().any(|&s| s == NO_STONE) {
                        // Plain terrain, a single stone, or where a block meets the
                        // ground: one facet (mortar only runs between stones).
                        let color = shade(owners.iter().copied().find(|&s| s != NO_STONE).unwrap_or(NO_STONE));
                        for p in [a, b, c] {
                            emit(p, color);
                        }
                    } else {
                        // Joint distances bend at stone corners, so cut the triangle
                        // into 16 and evaluate each exactly: corners stay square.
                        for sub in subdivide([a, b, c], 2) {
                            for (piece, stone) in masonry_pieces(sub, &near, gw) {
                                let col = stone.map_or(grout_color, &shade);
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

/// Most stones considered around one cell (corners rarely touch more).
const MAX_NEAR: usize = 6;

/// Distinct stones owning samples in a 4x4x4 ring around `cell`.
fn nearby_stones<'a>(data: &ChunkData, cell: IVec3, stones: &'a Stones) -> Vec<(StoneId, &'a Shape)> {
    let mut out: Vec<(StoneId, &Shape)> = Vec::new();
    for dz in -1..=2 {
        for dy in -1..=2 {
            for dx in -1..=2 {
                let l = cell + IVec3::new(dx, dy, dz);
                if l.cmplt(IVec3::ZERO).any() || l.cmpgt(IVec3::splat(CHUNK)).any() {
                    continue;
                }
                let id = data.stone(l);
                if id != NO_STONE && out.len() < MAX_NEAR && !out.iter().any(|(s, _)| *s == id) {
                    if let Some(shape) = stones.get(&id) {
                        out.push((id, shape));
                    }
                }
            }
        }
    }
    out
}

/// Split a triangle into 4^depth by edge midpoints (winding preserved).
fn subdivide(t: [Vec3; 3], depth: u32) -> Vec<[Vec3; 3]> {
    if depth == 0 {
        return vec![t];
    }
    let [a, b, c] = t;
    let (ab, bc, ca) = ((a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5);
    [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]].into_iter().flat_map(|s| subdivide(s, depth - 1)).collect()
}

/// A convex polygon whose points carry their distance to each nearby stone.
type MPoly = Vec<(Vec3, [f32; MAX_NEAR])>;

/// Split a convex polygon where `f` (a linear function of the per-point
/// distances) crosses zero: returns (f < 0, f >= 0). Winding is preserved.
fn split_by(poly: &[(Vec3, [f32; MAX_NEAR])], f: impl Fn(&[f32; MAX_NEAR]) -> f32) -> (MPoly, MPoly) {
    let (mut lo, mut hi) = (Vec::new(), Vec::new());
    for i in 0..poly.len() {
        let (p, dp) = poly[i];
        let (q, dq) = poly[(i + 1) % poly.len()];
        let (a, b) = (f(&dp), f(&dq));
        if a < 0.0 { lo.push((p, dp)) } else { hi.push((p, dp)) }
        if (a < 0.0) != (b < 0.0) {
            let t = a / (a - b);
            let mut d = [0.0; MAX_NEAR];
            for k in 0..MAX_NEAR {
                d[k] = dp[k] + (dq[k] - dp[k]) * t;
            }
            let x = (p.lerp(q, t), d);
            lo.push(x);
            hi.push(x);
        }
    }
    (lo, hi)
}

/// Divide a triangle among nearby stones: each point goes to the stone it's
/// closest to, and points within `gw` of being equally close to another
/// stone become mortar (None). Returns convex pieces.
fn masonry_pieces(tri: [Vec3; 3], near: &[(StoneId, &Shape)], gw: f32) -> Vec<(MPoly, Option<StoneId>)> {
    let n = near.len();
    let poly: MPoly = tri
        .iter()
        .map(|&p| {
            let mut d = [f32::MAX; MAX_NEAR];
            for (k, (_, shape)) in near.iter().enumerate() {
                d[k] = shape.joint_distance(p);
            }
            (p, d)
        })
        .collect();
    let mut pieces = Vec::new();
    for x in 0..n {
        // This stone's region: at least as close to x as to every other stone.
        let mut region = poly.clone();
        for y in (0..n).filter(|&y| y != x) {
            region = split_by(&region, |d| d[y] - d[x]).1;
            if region.len() < 3 {
                break;
            }
        }
        if region.len() < 3 {
            continue;
        }
        // Peel off a mortar strip along each boundary of the region.
        let mut stone = region;
        for y in (0..n).filter(|&y| y != x) {
            let (mortar, rest) = split_by(&stone, |d| d[y] - d[x] - gw);
            if mortar.len() >= 3 {
                pieces.push((mortar, None));
            }
            stone = rest;
            if stone.len() < 3 {
                break;
            }
        }
        if stone.len() >= 3 {
            pieces.push((stone, Some(near[x].0)));
        }
    }
    pieces
}

/// Deterministic per-stone value in [-1, 1].
fn hash_stone(stone: StoneId) -> f32 {
    let h = (stone as u32).wrapping_mul(0x9e37_79b9) >> 16;
    (h & 0xffff) as f32 / 32767.5 - 1.0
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
        let mesh = mesh_chunk(&data, IVec3::ZERO, &Palette::default(), MeshSettings { voxel_size: 1.0, interpolation: 1.0 }, &Stones::default());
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
        let mesh = mesh_chunk(&ChunkData::air(), IVec3::ZERO, &Palette::default(), MeshSettings { voxel_size: 1.0, interpolation: 1.0 }, &Stones::default());
        assert!(mesh.is_empty());
    }
}
