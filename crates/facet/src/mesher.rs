//! Marching cubes → flat-shaded, per-triangle-colored mesh.
//!
//! Every triangle gets its own three vertices (no sharing), so normals are per
//! face and lighting reads as hard facets: the low-poly look. Color is per
//! face too: the material of the cube's solid corners, using its "top" color
//! when the face points up and its "side" color otherwise.
//!
//! Each facet also gets baked ambient occlusion: the density field is
//! sampled in a cone just outside it, and enclosed facets (crevices, the
//! notches where placed stones meet, cave walls) are darkened. Still one
//! flat color per facet.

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
    let mut corner_stones = [NO_STONE; 8];
    let mut edge_pts = [Vec3::ZERO; 12];
    let mut edge_stones = [NO_STONE; 12];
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
                    // The table winds faces toward its corners that are set
                    // (our solid): reversed, every face points out to the air.
                    let (ea, eb, ec) = (tri[i] as usize, tri[i + 2] as usize, tri[i + 1] as usize);
                    i += 3;
                    let a = edge_pts[ea];
                    let n = (edge_pts[eb] - a).cross(edge_pts[ec] - a);
                    if n.length_squared() < 1e-12 {
                        continue; // degenerate sliver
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
                    let stone = owners.iter().copied().find(|&s| s != NO_STONE).unwrap_or(NO_STONE);
                    // Natural terrain varies per facet; a placed stone is one even color.
                    let tint = if stone == NO_STONE || seam_with_ground {
                        1.0 + palette.facet_jitter * hash_signed((a + b + c) / 3.0)
                    } else {
                        1.0 + palette.stone_jitter * hash_stone(stone)
                    };
                    let centroid = (a + b + c) / (3.0 * s) - origin;
                    let ao = occlusion(data, centroid, n, palette.ao_radius / s);
                    let k = tint * (1.0 - palette.ao_strength * ao);
                    let color = [lin.red * k, lin.green * k, lin.blue * k, 1.0];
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

/// Marching cubes over any density function (positive = inside), sampled
/// on a `dims` grid of `cell`-sized cubes starting at `min`. Returns
/// outward-wound triangles. Used for small live shapes like slimes.
pub fn march(field: impl Fn(Vec3) -> f32, min: Vec3, dims: bevy::math::UVec3, cell: f32) -> Vec<[Vec3; 3]> {
    let (nx, ny, nz) = (dims.x as usize + 1, dims.y as usize + 1, dims.z as usize + 1);
    let idx = |x: usize, y: usize, z: usize| x + nx * (y + ny * z);
    let mut vals = vec![0.0f32; nx * ny * nz];
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                vals[idx(x, y, z)] = field(min + Vec3::new(x as f32, y as f32, z as f32) * cell);
            }
        }
    }
    let mut out = Vec::new();
    let mut v = [0.0f32; 8];
    let mut edge_pts = [Vec3::ZERO; 12];
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let mut case = 0usize;
                for (i, c) in CORNERS.iter().enumerate() {
                    v[i] = vals[idx(x + c.x as usize, y + c.y as usize, z + c.z as usize)];
                    if v[i] > 0.0 {
                        case |= 1 << i;
                    }
                }
                if case == 0 || case == 255 {
                    continue;
                }
                let cell_min = min + Vec3::new(x as f32, y as f32, z as f32) * cell;
                for (e, &(a, b)) in EDGES.iter().enumerate() {
                    if (v[a] > 0.0) != (v[b] > 0.0) {
                        let t = (v[a] / (v[a] - v[b])).clamp(0.0, 1.0);
                        edge_pts[e] = cell_min + CORNERS[a].as_vec3().lerp(CORNERS[b].as_vec3(), t) * cell;
                    }
                }
                let tri = &TRI_TABLE[case];
                let mut i = 0;
                while i < 16 && tri[i] >= 0 {
                    // Reversed table winding faces out (see `mesh_chunk`).
                    let (a, b, c) = (edge_pts[tri[i] as usize], edge_pts[tri[i + 2] as usize], edge_pts[tri[i + 1] as usize]);
                    i += 3;
                    let n = (b - a).cross(c - a);
                    if n.length_squared() < 1e-14 {
                        continue;
                    }
                    out.push([a, b, c]);
                }
            }
        }
    }
    out
}

/// Baked ambient occlusion for a facet at `p` (chunk-local voxel coords)
/// facing `n`: how much of a cone just outside it is solid. 0 = open sky,
/// 1 = fully enclosed. `radius` is in voxels. Samples beyond the chunk's
/// border clamp to it (fine at this small radius).
fn occlusion(data: &ChunkData, p: Vec3, n: Vec3, radius: f32) -> f32 {
    if !matches!(data, ChunkData::Dense(_)) {
        return 0.0;
    }
    let (t1, t2) = n.any_orthonormal_pair();
    // Straight out, plus four directions tilted 60° (a wide cone catches walls
    // rising beside the facet).
    let tilt = |t: Vec3| n * 0.5 + t * 0.866;
    let dirs = [n, tilt(t1), tilt(-t1), tilt(t2), tilt(-t2)];
    let mut occ = 0.0;
    for dir in dirs {
        for reach in [0.45, 1.0] {
            // A sample counts as fully solid once it's half a voxel inside.
            occ += (density_at(data, p + dir * radius * reach) * 2.0).clamp(0.0, 1.0);
        }
    }
    // Ease in: a little enclosure already reads as a recess.
    (occ / 10.0).sqrt()
}

/// Trilinear density (voxels) at chunk-local voxel coordinates (clamped to
/// the chunk).
pub(crate) fn density_at(data: &ChunkData, p: Vec3) -> f32 {
    let p = p.clamp(Vec3::ZERO, Vec3::splat(CHUNK as f32 - 0.001));
    let g = p.floor();
    let f = p - g;
    let g = g.as_ivec3();
    let at = |x, y, z| dequantize(data.get(g + IVec3::new(x, y, z)).0);
    let x00 = at(0, 0, 0) + (at(1, 0, 0) - at(0, 0, 0)) * f.x;
    let x10 = at(0, 1, 0) + (at(1, 1, 0) - at(0, 1, 0)) * f.x;
    let x01 = at(0, 0, 1) + (at(1, 0, 1) - at(0, 0, 1)) * f.x;
    let x11 = at(0, 1, 1) + (at(1, 1, 1) - at(0, 1, 1)) * f.x;
    let y0 = x00 + (x10 - x00) * f.y;
    let y1 = x01 + (x11 - x01) * f.y;
    y0 + (y1 - y0) * f.z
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
    fn open_ground_is_unshaded_but_a_crevice_is_darker() {
        use crate::query::{Brush, Shape};
        use crate::terrain::Terrain;
        use bevy::math::Vec3Swizzles;
        use std::sync::Arc;
        let palette = Palette::default();
        let mut t = Terrain::new(Arc::new(Flat { height: 4.0 }), MeshSettings { voxel_size: 0.5, interpolation: 1.0 });
        for z in -1..=0 {
            for y in -1..=1 {
                for x in -1..=0 {
                    t.load_now(IVec3::new(x, y, z), &palette);
                }
            }
        }
        // A block standing on the ground makes a crevice along its base.
        let block = Shape::Box { center: Vec3::new(-8.0, 4.6, -8.0), half: Vec3::splat(0.8), rotation: bevy::math::Quat::IDENTITY };
        assert!(t.sculpt(block, Brush::Block { material: crate::palette::mat::STONE }));
        let c = IVec3::new(-1, 0, -1);
        let mesh = mesh_chunk(&t.chunks[&c].data, c, &palette, t.settings);
        let grass = palette.look(crate::palette::mat::SOIL).top.to_linear().green;
        let (mut open, mut crevice) = (f32::MAX, f32::MAX);
        for (tri, col) in mesh.positions.chunks(3).zip(mesh.colors.chunks(3)) {
            let m = (Vec3::from(tri[0]) + Vec3::from(tri[1]) + Vec3::from(tri[2])) / 3.0;
            if (m.y - 4.0).abs() > 0.05 {
                continue; // ground facets only
            }
            // Brightness relative to the grass color, ignoring facet jitter.
            let b = col[0][1] / grass;
            let from_block = (m.xz() - bevy::math::Vec2::new(-8.0, -8.0)).abs().max_element();
            if from_block > 4.0 { open = open.min(b) } else if from_block < 1.2 { crevice = crevice.min(b) }
        }
        assert!(open > 0.9, "open ground shouldn't be occluded (darkest {open})");
        eprintln!("ao: open {open:.2}, crevice {crevice:.2}");
        assert!(crevice < 0.75, "ground at the block's base should be shaded (darkest {crevice})");
    }

    /// Every face points out of the solid, even in ambiguous cells (thin
    /// limbs, saddles, specks): an inside-out face is culled and leaves a
    /// see-through hole. Each vertex sits on a grid edge between a solid and
    /// an air sample, and a face must point toward the air ends.
    #[test]
    fn every_face_points_out_of_the_solid() {
        let palette = Palette::default();
        let settings = MeshSettings { voxel_size: 0.25, interpolation: 1.0 };
        // Noise: every sample random, so every ambiguous case comes up.
        // (Never exactly 0: a vertex on a corner has no edge to judge by.)
        let mut rng = crate::lowpoly::Rng(12345);
        let mut noise = ChunkData::air();
        for y in 0..SAMPLES as i32 {
            for z in 0..SAMPLES as i32 {
                for x in 0..SAMPLES as i32 {
                    let d = rng.range(1.0, 120.0) as i8 * if rng.f() < 0.5 { -1 } else { 1 };
                    noise.set(IVec3::new(x, y, z), d, if d > 0 { crate::palette::mat::STONE } else { AIR });
                }
            }
        }
        let c = IVec3::new(-1, 2, 3);
        let mesh = mesh_chunk(&noise, c, &palette, settings);
        assert!(mesh.triangles.len() > 10_000);
        let origin = chunk_origin(c).as_vec3();
        let mut inverted = 0;
        for t in &mesh.triangles {
            let n = (t[1] - t[0]).cross(t[2] - t[0]);
            let mut votes = 0;
            for p in t {
                let g = *p / settings.voxel_size - origin;
                let Some(axis) = (0..3).find(|&i| (g[i] - g[i].round()).abs() > 1e-3) else { continue };
                let mut lo = g.round().as_ivec3();
                lo[axis] = g[axis].floor() as i32;
                let mut hi = lo;
                hi[axis] += 1;
                let to_air = if noise.get(lo).0 > 0 { hi - lo } else { lo - hi };
                votes += if n.dot(to_air.as_vec3()) > 0.0 { 1 } else { -1 };
            }
            if votes <= 0 {
                inverted += 1;
            }
        }
        assert_eq!(inverted, 0, "{inverted} of {} faces point into the solid", mesh.triangles.len());
    }

    #[test]
    fn air_chunk_is_empty() {
        let mesh = mesh_chunk(&ChunkData::air(), IVec3::ZERO, &Palette::default(), MeshSettings { voxel_size: 1.0, interpolation: 1.0 });
        assert!(mesh.is_empty());
    }
}
