//! The density field: the single source of truth for terrain shape.
//!
//! Space is a grid of *samples* (one per voxel corner). Positive density =
//! solid, negative = air, and the surface is the zero crossing. Density is
//! roughly a signed distance in voxels, clamped to ±`DENSITY_RANGE` and
//! quantized to `i8`.
//!
//! The grid is cut into cubic chunks of `CHUNK` cells. Each chunk stores
//! `CHUNK + 1` samples per axis, so it duplicates the border samples it
//! shares with its +x/+y/+z neighbours. That way every chunk can be meshed on
//! its own with no neighbour lookups. Writes have to keep the copies in sync
//! (see [`crate::Terrain::set_sample`]).

use bevy::math::IVec3;

/// Cells per chunk edge.
pub const CHUNK: i32 = 32;
/// Samples per chunk edge (cells + 1 shared border).
pub const SAMPLES: usize = CHUNK as usize + 1;
pub const SAMPLES3: usize = SAMPLES * SAMPLES * SAMPLES;

/// Density is clamped to ±this many voxels before quantizing.
pub const DENSITY_RANGE: f32 = 2.0;

/// Material ids. 0 is reserved for air; the rest index the [`crate::Palette`].
pub type MaterialId = u8;
pub const AIR: MaterialId = 0;

pub fn quantize(d: f32) -> i8 {
    ((d / DENSITY_RANGE).clamp(-1.0, 1.0) * 127.0).round() as i8
}

pub fn dequantize(q: i8) -> f32 {
    q as f32 / 127.0 * DENSITY_RANGE
}

/// Masonry joints. Each sample of a placed block remembers which stone it
/// belongs to (`stone` 1..=255; 0 = not masonry) and its distance in voxels
/// to that stone's nearest joint with another stone. The mesher draws mortar
/// where two stones' distances meet, so lines are as thin as you like,
/// independent of voxel size. Distances are tracked out to `SEAM_RANGE`.
pub const SEAM_RANGE: f32 = 2.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Joint {
    pub stone: u8,
    /// Quantized distance; 255 = no joint within range.
    pub dist: u8,
}

pub const NO_JOINT: Joint = Joint { stone: 0, dist: 255 };

impl Joint {
    pub fn new(stone: u8, distance: Option<f32>) -> Self {
        let dist = distance.map_or(255, |d| ((d / SEAM_RANGE).clamp(0.0, 1.0) * 254.0).round() as u8);
        Self { stone, dist }
    }

    /// Distance (voxels) to this stone's nearest joint, if within range.
    pub fn distance(self) -> Option<f32> {
        (self.dist != 255).then(|| self.dist as f32 / 254.0 * SEAM_RANGE)
    }
}

/// The samples of one chunk. Chunks that sit entirely in air or entirely
/// inside rock collapse to `Uniform` and cost almost nothing to store.
#[derive(Clone)]
pub enum ChunkData {
    Uniform { density: i8, material: MaterialId },
    Dense(Box<Dense>),
}

#[derive(Clone)]
pub struct Dense {
    pub density: Vec<i8>,
    pub material: Vec<MaterialId>,
    /// Allocated the first time a masonry block touches this chunk.
    pub joints: Option<Vec<Joint>>,
}

impl Dense {
    pub fn new(density: Vec<i8>, material: Vec<MaterialId>) -> Self {
        Self { density, material, joints: None }
    }
}

#[inline]
pub fn sample_index(l: IVec3) -> usize {
    (l.x as usize) + (l.z as usize) * SAMPLES + (l.y as usize) * SAMPLES * SAMPLES
}

impl ChunkData {
    pub fn air() -> Self {
        ChunkData::Uniform { density: i8::MIN + 1, material: AIR }
    }

    #[inline]
    pub fn get(&self, l: IVec3) -> (i8, MaterialId) {
        match self {
            ChunkData::Uniform { density, material } => (*density, *material),
            ChunkData::Dense(d) => {
                let i = sample_index(l);
                (d.density[i], d.material[i])
            }
        }
    }

    pub fn set(&mut self, l: IVec3, density: i8, material: MaterialId) {
        if let ChunkData::Uniform { density: ud, material: um } = *self {
            if ud == density && um == material {
                return;
            }
            self.promote();
        }
        if let ChunkData::Dense(d) = self {
            let i = sample_index(l);
            d.density[i] = density;
            d.material[i] = material;
        }
    }

    fn promote(&mut self) {
        if let ChunkData::Uniform { density, material } = *self {
            *self = ChunkData::Dense(Box::new(Dense::new(vec![density; SAMPLES3], vec![material; SAMPLES3])));
        }
    }

    #[inline]
    pub fn joint(&self, l: IVec3) -> Joint {
        match self {
            ChunkData::Dense(d) => d.joints.as_ref().map_or(NO_JOINT, |j| j[sample_index(l)]),
            ChunkData::Uniform { .. } => NO_JOINT,
        }
    }

    pub fn set_joint(&mut self, l: IVec3, joint: Joint) {
        if self.joint(l) == joint {
            return;
        }
        self.promote();
        if let ChunkData::Dense(d) = self {
            d.joints.get_or_insert_with(|| vec![NO_JOINT; SAMPLES3])[sample_index(l)] = joint;
        }
    }

    /// True if the zero surface can pass through this chunk.
    pub fn has_surface(&self) -> bool {
        match self {
            ChunkData::Uniform { .. } => false,
            ChunkData::Dense(d) => {
                let solid = d.density[0] > 0;
                d.density.iter().any(|&v| (v > 0) != solid)
            }
        }
    }

    /// Collapse back to `Uniform` if every sample is identical.
    pub fn compact(self) -> Self {
        if let ChunkData::Dense(d) = &self {
            let (d0, m0) = (d.density[0], d.material[0]);
            let no_seams = d.joints.as_ref().is_none_or(|j| j.iter().all(|&v| v == NO_JOINT));
            if no_seams && d.density.iter().all(|&v| v == d0) && d.material.iter().all(|&m| m == m0) {
                return ChunkData::Uniform { density: d0, material: m0 };
            }
        }
        self
    }
}

/// The chunk that owns a global sample as its *interior* (local 0..CHUNK).
pub fn chunk_of(g: IVec3) -> IVec3 {
    g.div_euclid(IVec3::splat(CHUNK))
}

/// The global sample at a chunk's local (0,0,0).
pub fn chunk_origin(c: IVec3) -> IVec3 {
    c * CHUNK
}
