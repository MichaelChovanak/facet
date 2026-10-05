//! World generators: fill a chunk's density samples from its coordinates.
//! Generation is a pure function of (seed, chunk), so pristine chunks can be
//! thrown away and rebuilt identically. Only edited chunks are kept in memory.

use bevy::math::{IVec3, Vec3};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin, RidgedMulti};

use crate::field::*;
use crate::palette::mat;

pub trait Generator: Send + Sync + 'static {
    fn generate(&self, chunk: IVec3) -> ChunkData;
}

/// Rolling hills, terraced ridges, beaches at sea level (y = 0) and worm
/// caves. All units are voxels.
pub struct Hills {
    continent: Fbm<Perlin>,
    hills: Fbm<Perlin>,
    ridges: RidgedMulti<Perlin>,
    cave_a: Perlin,
    cave_b: Perlin,
}

/// Caves are only carved this many voxels below the surface.
const CAVE_DEPTH: f32 = 40.0;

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

    /// Surface height (voxels) of the column at (x, z).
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

    fn cave(&self, p: Vec3) -> f32 {
        let q = [p.x as f64 * 0.028, p.y as f64 * 0.04, p.z as f64 * 0.028];
        let a = self.cave_a.get(q) as f32;
        let b = self.cave_b.get(q) as f32;
        // Tunnels run where both noises cross zero; scale to ~voxel distance.
        ((a * a + b * b).sqrt() - 0.085) * 30.0
    }
}

impl Generator for Hills {
    fn generate(&self, chunk: IVec3) -> ChunkData {
        let origin = chunk_origin(chunk);
        let mut heights = [0.0f32; SAMPLES * SAMPLES];
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for lz in 0..SAMPLES {
            for lx in 0..SAMPLES {
                let h = self.height((origin.x + lx as i32) as f32, (origin.z + lz as i32) as f32);
                heights[lx + lz * SAMPLES] = h;
                lo = lo.min(h);
                hi = hi.max(h);
            }
        }
        let y0 = origin.y as f32;
        let y1 = y0 + CHUNK as f32;
        if y0 > hi + DENSITY_RANGE {
            return ChunkData::air();
        }
        if y1 < lo - CAVE_DEPTH - DENSITY_RANGE {
            return ChunkData::Uniform { density: i8::MAX, material: mat::STONE };
        }

        let mut dense = Dense { density: vec![0; SAMPLES3], material: vec![AIR; SAMPLES3] };
        for ly in 0..SAMPLES {
            let y = y0 + ly as f32;
            for lz in 0..SAMPLES {
                for lx in 0..SAMPLES {
                    let h = heights[lx + lz * SAMPLES];
                    let depth = h - y;
                    let mut d = depth;
                    if depth > -DENSITY_RANGE && depth < CAVE_DEPTH {
                        let p = Vec3::new((origin.x + lx as i32) as f32, y, (origin.z + lz as i32) as f32);
                        d = d.min(self.cave(p));
                    }
                    let i = sample_index(IVec3::new(lx as i32, ly as i32, lz as i32));
                    dense.density[i] = quantize(d);
                    dense.material[i] = if depth > 4.0 {
                        mat::STONE
                    } else if h < 2.5 {
                        mat::SAND
                    } else if h > 72.0 {
                        mat::SNOW
                    } else {
                        mat::SOIL
                    };
                }
            }
        }
        ChunkData::Dense(Box::new(dense)).compact()
    }
}

/// Flat ground at `height`: handy for tests and building playgrounds.
pub struct Flat {
    pub height: f32,
}

impl Generator for Flat {
    fn generate(&self, chunk: IVec3) -> ChunkData {
        let origin = chunk_origin(chunk);
        let mut data = ChunkData::air();
        for ly in 0..SAMPLES as i32 {
            let d = quantize(self.height - (origin.y + ly) as f32);
            for lz in 0..SAMPLES as i32 {
                for lx in 0..SAMPLES as i32 {
                    data.set(IVec3::new(lx, ly, lz), d, if d > 0 { mat::SOIL } else { AIR });
                }
            }
        }
        data.compact()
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
