//! World generators: fill a chunk's density samples from its coordinates.
//! Generation is a pure function of (seed, chunk, voxel size), so pristine
//! chunks can be thrown away and rebuilt identically. Only edited chunks are
//! kept in memory.
//!
//! Generators think in METERS so the world keeps its shape and scale at any
//! voxel size; only the triangle density changes.

use bevy::math::{IVec3, Vec3};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin, RidgedMulti};

use crate::field::*;
use crate::palette::mat;

pub trait Generator: Send + Sync + 'static {
    /// Fill one chunk. `voxel` is the voxel edge in meters; densities are
    /// written in voxel units (meters / voxel).
    fn generate(&self, chunk: IVec3, voxel: f32) -> ChunkData;

    /// Where scenery (trees) may root at world (x, z): the pristine surface
    /// height (m) and its material, or `None` for nowhere (water, cave
    /// mouths, or a generator that grows no scenery).
    fn ground(&self, _x: f32, _z: f32) -> Option<(f32, MaterialId)> {
        None
    }
}

/// Rolling hills, terraced ridges, beaches at sea level (y = 0) and worm
/// caves. All units are meters.
pub struct Hills {
    continent: Fbm<Perlin>,
    hills: Fbm<Perlin>,
    ridges: RidgedMulti<Perlin>,
    cave_a: Perlin,
    cave_b: Perlin,
}

/// Caves are only carved this many meters below the surface.
pub(crate) const CAVE_DEPTH: f32 = 40.0;
/// Thinnest cave roof (m) at full detail; coarser levels need 2.5 voxels.
pub(crate) const MIN_ROOF: f32 = 1.0;

impl Hills {
    pub fn new(seed: u32) -> Self {
        Self {
            continent: Fbm::<Perlin>::new(seed).set_octaves(4).set_frequency(0.0025),
            hills: Fbm::<Perlin>::new(seed.wrapping_add(1)).set_octaves(4).set_frequency(0.012),
            ridges: RidgedMulti::<Perlin>::new(seed.wrapping_add(2)).set_octaves(4).set_frequency(0.005),
            cave_a: Perlin::new(seed.wrapping_add(3)),
            cave_b: Perlin::new(seed.wrapping_add(4)),
        }
    }

    /// Surface height (meters) of the column at world (x, z).
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let p = [x as f64, z as f64];
        let continent = self.continent.get(p) as f32; // ~[-1, 1]
        let base = 6.0 + continent * 22.0;
        let hills = self.hills.get(p) as f32 * 9.0;
        // Mountains rise where the continent is high.
        let mask = smoothstep(0.05, 0.55, continent);
        let ridge = (self.ridges.get(p) as f32 * 0.5 + 0.5).max(0.0);
        let mountain = ridge * ridge * 75.0 * mask;
        // Terraces read as flat-topped facets once meshed: very low-poly.
        terrace(base + hills + mountain, 7.0, 0.65)
    }

    /// Signed distance-ish (m, positive inside) at `p` in a column whose
    /// surface is at `h`: the ground, minus the caves. Near the surface a
    /// tunnel widens steeply by however much its roof falls short of `roof`,
    /// so a roof thinner than that is carved away (a clean cave mouth) and
    /// a thicker one keeps a clear surface.
    pub(crate) fn density(&self, p: Vec3, h: f32, roof: f32, range: f32) -> f32 {
        let depth = h - p.y;
        if depth <= -range || depth >= CAVE_DEPTH {
            return depth;
        }
        let mut cave = self.cave(p);
        if depth < roof {
            // The noise isn't a distance: scale it to one (by its slope) so
            // the roof is measured in meters.
            let e = 0.05;
            let grad = Vec3::new(self.cave(p + Vec3::X * e), self.cave(p + Vec3::Y * e), self.cave(p + Vec3::Z * e)) - Vec3::splat(cave);
            cave /= (grad.length() / e).max(0.25);
            cave -= 3.0 * (roof - depth);
        }
        depth.min(cave)
    }

    pub(crate) fn cave(&self, p: Vec3) -> f32 {
        let q = [p.x as f64 * 0.028, p.y as f64 * 0.04, p.z as f64 * 0.028];
        let a = self.cave_a.get(q) as f32;
        let b = self.cave_b.get(q) as f32;
        // Tunnels run where both noises cross zero; scale to ~meters.
        ((a * a + b * b).sqrt() - 0.085) * 30.0
    }
}

impl Generator for Hills {
    fn generate(&self, chunk: IVec3, voxel: f32) -> ChunkData {
        let origin = chunk_origin(chunk).as_vec3() * voxel;
        let range = DENSITY_RANGE * voxel;
        let mut heights = [0.0f32; SAMPLES * SAMPLES];
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for lz in 0..SAMPLES {
            for lx in 0..SAMPLES {
                let h = self.height(origin.x + lx as f32 * voxel, origin.z + lz as f32 * voxel);
                heights[lx + lz * SAMPLES] = h;
                lo = lo.min(h);
                hi = hi.max(h);
            }
        }
        // A cave's roof is at least this thick (m), or it isn't there at all:
        // anything thinner would mesh into a lace of holes and spikes.
        let roof = (2.5 * voxel).max(MIN_ROOF);
        let y0 = origin.y;
        let y1 = y0 + CHUNK as f32 * voxel;
        if y0 > hi + range {
            return ChunkData::air();
        }
        if y1 < lo - CAVE_DEPTH - range {
            return ChunkData::Uniform { density: i8::MAX, material: mat::STONE };
        }

        let mut dense = Dense::new(vec![0; SAMPLES3], vec![AIR; SAMPLES3]);
        for ly in 0..SAMPLES {
            let y = y0 + ly as f32 * voxel;
            for lz in 0..SAMPLES {
                for lx in 0..SAMPLES {
                    let h = heights[lx + lz * SAMPLES];
                    let depth = h - y;
                    let p = Vec3::new(origin.x + lx as f32 * voxel, y, origin.z + lz as f32 * voxel);
                    let mut d = self.density(p, h, roof, range);
                    // A solid sample with air right above and below is a
                    // sheet the grid can't hold (it would mesh into a lace of
                    // specks and spikes): air. Only samples near a surface
                    // can be one. A pure function of position, so chunks
                    // sharing a sample agree.
                    let solid = |d: f32| quantize(d / voxel) > 0;
                    if solid(d) && d < 3.0 * voxel && !solid(self.density(p + Vec3::Y * voxel, h, roof, range)) && !solid(self.density(p - Vec3::Y * voxel, h, roof, range)) {
                        d = -0.1 * voxel;
                    }
                    let i = sample_index(IVec3::new(lx as i32, ly as i32, lz as i32));
                    dense.density[i] = quantize(d / voxel);
                    dense.material[i] = if depth > 4.0 { mat::STONE } else { surface_material(h) };
                }
            }
        }
        ChunkData::Dense(Box::new(dense)).compact()
    }

    fn ground(&self, x: f32, z: f32) -> Option<(f32, MaterialId)> {
        let h = self.height(x, z);
        // Under the sea, or where a cave opens near the surface.
        if h < 0.5 || self.cave(Vec3::new(x, h - 0.6, z)) < 1.0 {
            return None;
        }
        Some((h, surface_material(h)))
    }
}

/// The material of the top few meters of a column whose surface is at `h`.
pub(crate) fn surface_material(h: f32) -> MaterialId {
    if h < 2.5 {
        mat::SAND
    } else if h > 72.0 {
        mat::SNOW
    } else {
        mat::SOIL
    }
}

/// Flat ground at `height` meters: handy for tests and building playgrounds.
pub struct Flat {
    pub height: f32,
}

impl Generator for Flat {
    fn generate(&self, chunk: IVec3, voxel: f32) -> ChunkData {
        let origin = chunk_origin(chunk);
        let mut data = ChunkData::air();
        for ly in 0..SAMPLES as i32 {
            let d = quantize((self.height - (origin.y + ly) as f32 * voxel) / voxel);
            for lz in 0..SAMPLES as i32 {
                for lx in 0..SAMPLES as i32 {
                    data.set(IVec3::new(lx, ly, lz), d, if d > 0 { mat::SOIL } else { AIR });
                }
            }
        }
        data.compact()
    }

    fn ground(&self, _x: f32, _z: f32) -> Option<(f32, MaterialId)> {
        Some((self.height, mat::SOIL))
    }
}

/// A long mountain valley running up -Z from the origin (the way you face
/// at the spawn): a gently rolling floor about `2 x VALLEY_HALF_WIDTH` m
/// across, winding left and right ([`valley_center`]), between rock walls
/// too steep to walk up (~70 degrees) that rise to ridges 35-55 m above the
/// floor, and on up more gently behind. No caves. Trees grow on the floor
/// and up on the ridges, not on the walls.
pub struct Valley {
    floor: Fbm<Perlin>,
    walls: Fbm<Perlin>,
    rock: Fbm<Perlin>,
    ridges: RidgedMulti<Perlin>,
}

/// Half the valley floor's width (m), give or take a few.
pub const VALLEY_HALF_WIDTH: f32 = 16.0;
/// The valley floor's height (m), give or take a meter or two: high enough
/// for broadleaf and pine (palms grow near the shore).
pub const VALLEY_FLOOR: f32 = 18.0;
/// Above this (m) the mountains are snow.
const VALLEY_SNOW: f32 = 66.0;
/// How steeply the walls rise from the floor (m up per m across: ~70 degrees).
const WALL_SLOPE: f32 = 2.7;

/// The x (m) of the valley floor's middle at `z`: it winds gently either
/// way (0 at the origin).
pub fn valley_center(z: f32) -> f32 {
    18.0 * (z * 0.011).sin() + 7.0 * ((z * 0.029 + 1.3).sin() - 1.3f32.sin())
}

impl Valley {
    pub fn new(seed: u32) -> Self {
        Self {
            floor: Fbm::<Perlin>::new(seed).set_octaves(3).set_frequency(0.03),
            walls: Fbm::<Perlin>::new(seed.wrapping_add(1)).set_octaves(3).set_frequency(0.02),
            rock: Fbm::<Perlin>::new(seed.wrapping_add(2)).set_octaves(2).set_frequency(0.12),
            ridges: RidgedMulti::<Perlin>::new(seed.wrapping_add(3)).set_octaves(3).set_frequency(0.008),
        }
    }

    /// How far into a wall (m) world (x, z) lies: negative on the floor,
    /// and the ridge height there.
    fn into_wall(&self, x: f32, z: f32) -> (f32, f32) {
        let off = x - valley_center(z);
        // Each side's edge wanders on its own.
        let side = if off < 0.0 { -7.0 } else { 7.0 };
        let half = VALLEY_HALF_WIDTH + 4.0 * self.walls.get([z as f64, side]) as f32;
        let ridge = 35.0 + 20.0 * (self.ridges.get([x as f64, z as f64]) as f32 * 0.5 + 0.5).clamp(0.0, 1.0);
        (off.abs() - half, ridge)
    }

    /// Surface height (m) of the column at world (x, z).
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let (t, ridge) = self.into_wall(x, z);
        let floor = VALLEY_FLOOR + 1.5 * self.floor.get([x as f64, z as f64]) as f32 + smoothstep(-6.0, 0.0, t);
        if t <= 0.0 {
            return floor;
        }
        // A cliff rising at WALL_SLOPE all the way up to a rounded lip at the
        // ridge (a soft min over a few meters), then on up gently behind it;
        // broken up by rock facets.
        let k = 3.0;
        let cliff = -k * ((-t * WALL_SLOPE / k).exp() + (-ridge / k).exp()).ln();
        let behind = (0.25 * (t - ridge / WALL_SLOPE)).clamp(0.0, 30.0);
        let rough = 1.5 * self.rock.get([x as f64, z as f64]) as f32 * smoothstep(0.0, 3.0, t);
        floor + cliff + behind + rough
    }
}

impl Generator for Valley {
    fn generate(&self, chunk: IVec3, voxel: f32) -> ChunkData {
        let origin = chunk_origin(chunk).as_vec3() * voxel;
        let range = DENSITY_RANGE * voxel;
        let mut columns = [(0.0f32, false); SAMPLES * SAMPLES];
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for lz in 0..SAMPLES {
            for lx in 0..SAMPLES {
                let (x, z) = (origin.x + lx as f32 * voxel, origin.z + lz as f32 * voxel);
                let h = self.height(x, z);
                columns[lx + lz * SAMPLES] = (h, self.into_wall(x, z).0 > 0.0);
                lo = lo.min(h);
                hi = hi.max(h);
            }
        }
        let y0 = origin.y;
        if y0 > hi + range {
            return ChunkData::air();
        }
        if y0 + (CHUNK as f32) * voxel < lo - range {
            return ChunkData::Uniform { density: i8::MAX, material: mat::STONE };
        }
        let mut dense = Dense::new(vec![0; SAMPLES3], vec![AIR; SAMPLES3]);
        for ly in 0..SAMPLES {
            let y = y0 + ly as f32 * voxel;
            for lz in 0..SAMPLES {
                for lx in 0..SAMPLES {
                    let (h, wall) = columns[lx + lz * SAMPLES];
                    let depth = h - y;
                    let i = sample_index(IVec3::new(lx as i32, ly as i32, lz as i32));
                    dense.density[i] = quantize(depth / voxel);
                    dense.material[i] = if h > VALLEY_SNOW {
                        mat::SNOW
                    } else if wall || depth > 4.0 {
                        mat::STONE
                    } else {
                        mat::SOIL
                    };
                }
            }
        }
        ChunkData::Dense(Box::new(dense)).compact()
    }

    fn ground(&self, x: f32, z: f32) -> Option<(f32, MaterialId)> {
        let (t, ridge) = self.into_wall(x, z);
        // On the floor, or up behind the ridge (not on the cliff).
        (t < -1.5 || t > 2.0 * ridge / WALL_SLOPE).then(|| {
            let h = self.height(x, z);
            (h, if h > VALLEY_SNOW { mat::SNOW } else { mat::SOIL })
        })
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Pull heights toward steps of `step`; `strength` 0 = off, 1 = hard steps.
fn terrace(h: f32, step: f32, strength: f32) -> f32 {
    let k = (h / step).floor();
    let f = h / step - k;
    // Steep riser between flat treads.
    let shaped = smoothstep(0.35, 0.65, f);
    let stepped = (k + shaped) * step;
    h + (stepped - h) * strength
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No cave leaves a roof too thin for the grid to hold: a sheet one
    /// sample thick meshes into a lace of holes (looking into the cave) and
    /// spikes. Roofs are either thick or broken open into a clean mouth.
    #[test]
    fn caves_leave_no_paper_thin_roofs() {
        let g = Hills::new(7);
        for voxel in [0.25f32, 1.0] {
            let (mut columns, mut caves, mut thin) = (0, 0, Vec::new());
            let r = if voxel < 0.5 { 3 } else { 2 };
            for cz in -r..r {
                for cx in -r..r {
                    // The column's samples top down, through a stack of chunks.
                    let stack: Vec<ChunkData> = (-4..6).rev().map(|cy| g.generate(IVec3::new(cx, cy, cz), voxel)).collect();
                    for lz in 0..CHUNK {
                        for lx in 0..CHUNK {
                            columns += 1;
                            let column = stack.iter().flat_map(|d| (0..CHUNK).rev().map(move |ly| d.get(IVec3::new(lx, ly, lz)).0 > 0));
                            // Solid runs from the top: the first is the roof of whatever lies below.
                            let runs: Vec<(bool, usize)> = column.fold(Vec::new(), |mut runs: Vec<(bool, usize)>, s| {
                                match runs.last_mut() {
                                    Some((k, n)) if *k == s => *n += 1,
                                    _ => runs.push((s, 1)),
                                }
                                runs
                            });
                            // air, roof, air (a cave) ...
                            if let [(false, _), (true, roof), (false, _), ..] = runs[..] {
                                caves += 1;
                                if roof < 2 {
                                    thin.push(((cx * CHUNK + lx) as f32 * voxel, (cz * CHUNK + lz) as f32 * voxel));
                                }
                            }
                        }
                    }
                }
            }
            eprintln!("voxel {voxel}: {columns} columns, {caves} under a roof, {} paper-thin", thin.len());
            assert!(thin.is_empty(), "voxel {voxel}: {} paper-thin cave roofs, e.g. at {:?}", thin.len(), &thin[..thin.len().min(5)]);
        }
    }

    /// The valley: a floor you can walk along up -Z, and walls either side
    /// too steep to walk up (the player walks slopes with normal.y > 0.6).
    #[test]
    fn the_valley_is_walkable_along_and_walled_in_either_side() {
        let v = Valley::new(7);
        let slope = |x: f32, z: f32| {
            let e = 0.25;
            let g = Vec3::new(v.height(x + e, z) - v.height(x - e, z), 0.0, v.height(x, z + e) - v.height(x, z - e)) / (2.0 * e);
            Vec3::new(-g.x, 1.0, -g.z).normalize().y
        };
        assert!(valley_center(0.0).abs() < 1e-4, "the spawn is mid-valley");
        for k in 0..200 {
            let z = -5.0 * k as f32;
            let c = valley_center(z);
            // Mid-floor: low, gentle, above the water.
            let h = v.height(c, z);
            assert!((h - VALLEY_FLOOR).abs() < 4.0, "floor at z {z}: {h}");
            assert!(slope(c, z) > 0.8, "floor too steep at z {z}");
            // Either side: walls rise far above it, and steeply.
            for side in [-1.0, 1.0] {
                let top = v.height(c + side * 45.0, z);
                assert!(top > h + 25.0, "wall at z {z} side {side}: only {top}");
                let (mut steep, mut wall) = (0, 0);
                for d in 0..60 {
                    let x = c + side * (14.0 + d as f32 * 0.5);
                    if v.into_wall(x, z).0 > 1.0 && v.height(x, z) < h + 25.0 {
                        wall += 1;
                        steep += (slope(x, z) < 0.6) as usize;
                    }
                }
                assert!(wall > 0 && steep * 10 >= wall * 9, "z {z} side {side}: only {steep} of {wall} wall samples too steep to walk");
            }
        }
    }

    /// `cargo test --release -p facet census -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn census() {
        let g = Hills::new(7);
        for voxel in [1.0f32, 0.5] {
            let span = CHUNK as f32 * voxel;
            let r = (256.0 / span).ceil() as i32;
            let (y0, y1) = ((-96.0 / span).floor() as i32, (160.0 / span).ceil() as i32);
            let (mut uniform, mut dense, mut surface, mut no_surface_dense, mut tris) = (0, 0, 0, 0, 0usize);
            let palette = crate::palette::Palette::default();
            let settings = crate::mesher::MeshSettings { voxel_size: voxel, interpolation: 1.0 };
            for z in -r..=r {
                for x in -r..=r {
                    if x * x + z * z > r * r {
                        continue;
                    }
                    for y in y0..=y1 {
                        let c = IVec3::new(x, y, z);
                        let d = g.generate(c, voxel);
                        tris += crate::mesher::mesh_chunk(&d, c, &palette, settings).triangles.len();
                        match &d {
                            ChunkData::Uniform { .. } => uniform += 1,
                            ChunkData::Dense(_) => {
                                dense += 1;
                                if d.has_surface() { surface += 1 } else { no_surface_dense += 1 }
                            }
                        }
                    }
                }
            }
            println!("voxel {voxel}: uniform {uniform}, dense {dense} ({surface} with surface, {no_surface_dense} without) = {} MB dense; {:.1}M triangles",
                dense * SAMPLES3 * 2 / (1 << 20), tris as f32 / 1e6);
        }
    }
}
