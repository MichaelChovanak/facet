//! Every number of the living ecosystem, loaded from a data file
//! (`assets/ecosystem/tuning.ron`) that the game reloads when it changes.
//! Nothing in the simulation is a scattered constant: a value is a field
//! here, named as in `docs/design/ecosystem/tuning.md`.
//!
//! The file is split by Epoch: each value sits in the section of the first
//! Epoch it changes. A Snapshot is keyed by the hash of its Epoch's section
//! and every earlier one ([`Tuning::key`]), so editing a Present value
//! reuses the Shaping (epochs R4).

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ground::Kind;

/// The tuning file shipped with the game, compiled in as the default.
pub const DEFAULT_RON: &str = include_str!("../../../assets/ecosystem/tuning.ron");

/// Where the tuning file lives in the repo.
pub fn default_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/ecosystem/tuning.ron")
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tuning {
    pub landform: Landform,
    pub shaping: Shaping,
    pub greening: Greening,
    pub present: Present,
    pub checks: Checks,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Landform {
    pub living_map_size: f32,
    pub cell_size: f32,
    pub soil_depth_flat: f32,
    pub soil_slope_limit: f32,
    pub snow_line: f32,
    pub topsoil_share: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerProps {
    pub fertility: f32,
    /// Water capacity: meters of water a meter of this Layer holds.
    pub capacity: f32,
    pub erodibility: f32,
}

/// The Layer table (Ground R3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layers {
    pub bedrock: LayerProps,
    pub subsoil: LayerProps,
    pub topsoil: LayerProps,
    pub humus: LayerProps,
    pub litter: LayerProps,
    pub sand: LayerProps,
    pub gravel: LayerProps,
    pub snow: LayerProps,
}

impl Layers {
    pub fn get(&self, kind: Kind) -> &LayerProps {
        match kind {
            Kind::Bedrock => &self.bedrock,
            Kind::Subsoil => &self.subsoil,
            Kind::Topsoil => &self.topsoil,
            Kind::Humus => &self.humus,
            Kind::Litter => &self.litter,
            Kind::Sand => &self.sand,
            Kind::Gravel => &self.gravel,
            Kind::Snow => &self.snow,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shaping {
    pub layers: Layers,
    pub rain_mean: f32,
    pub rain_spread: f32,
    pub stream_threshold: f32,
    pub river_threshold: f32,
    pub lake_min_depth: f32,
    pub shore_range: f32,
    pub evaporation: f32,
    pub carry_rate: f32,
    pub bedrock_erodibility: f32,
    pub talus_angle: f32,
    pub carve_depth: f32,
    pub carve_grade: f32,
    pub shaping_step: f32,
    pub shaping_years_max: f32,
    pub shaping_settle: f32,
    pub settle_window: usize,
    pub cover_protection: f32,
    pub sea_warmth: f32,
    pub lapse_rate: f32,
    pub warmth_noise: f32,
    pub warmth_noise_scale: f32,
    pub min_layer: f32,
}

impl Shaping {
    /// A Layer kind's erodibility: the table's, but Bedrock's is
    /// `bedrock_erodibility` (the design names it twice; the edge-case
    /// name wins).
    pub fn erodibility(&self, kind: Kind) -> f32 {
        match kind {
            Kind::Bedrock => self.bedrock_erodibility,
            k => self.layers.get(k).erodibility,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Greening {
    pub greening_step: f32,
    pub greening_years_max: f32,
    pub species_settle: f32,
    pub life_erosion_scale: f32,
    pub litter_to_humus: f32,
    pub humus_to_topsoil: f32,
}

pub type Rgb = (f32, f32, f32);

/// Placeholder looks of the Layers facet has no material for yet: (top, side).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Colors {
    pub subsoil: (Rgb, Rgb),
    pub humus: (Rgb, Rgb),
    pub litter: (Rgb, Rgb),
    pub gravel: (Rgb, Rgb),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Present {
    pub sun_azimuth: f32,
    pub sun_elevation: f32,
    pub horizon_range: f32,
    pub relight_change: f32,
    pub light_direct_share: f32,
    pub remesh_budget: usize,
    pub river_depth: f32,
    pub edge_blend: f32,
    pub brush_litter: f32,
    pub brush_radius: f32,
    pub colors: Colors,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checks {
    pub shaping_target: f32,
    pub headless_target: f32,
}

/// Which Epoch's Snapshot a key is for (each includes the ones before).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Through {
    Landform,
    Shaping,
}

impl Tuning {
    pub fn parse(text: &str) -> Result<Self, String> {
        ron::from_str(text).map_err(|e| e.to_string())
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The tuning compiled into the build (the shipped file).
    pub fn shipped() -> Self {
        Self::parse(DEFAULT_RON).expect("the shipped tuning file parses")
    }

    /// A stable hash of the sections up to and including `through`: equal
    /// keys mean that Epoch's Snapshot still holds (epochs R4).
    pub fn key(&self, through: Through) -> u64 {
        let mut h = Fnv::new();
        h.write(ron::to_string(&self.landform).expect("tuning serializes").as_bytes());
        if through >= Through::Shaping {
            h.write(ron::to_string(&self.shaping).expect("tuning serializes").as_bytes());
        }
        h.finish()
    }
}

impl Default for Tuning {
    fn default() -> Self {
        Self::shipped()
    }
}

/// FNV-1a: a hash that is the same on every build and machine (std's
/// hasher makes no such promise), for Snapshot keys.
pub struct Fnv(u64);

impl Fnv {
    pub fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    pub fn finish(&self) -> u64 {
        self.0
    }
}

impl Default for Fnv {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_file_parses_and_matches_the_design_defaults() {
        let t = Tuning::shipped();
        assert_eq!(t.landform.living_map_size, 2048.0);
        assert_eq!(t.shaping.shaping_step, 10.0);
        assert_eq!(t.shaping.layers.humus.capacity, 0.6);
        assert_eq!(t.checks.shaping_target, 60.0);
    }

    #[test]
    fn a_present_value_leaves_the_shaping_key_alone() {
        let a = Tuning::shipped();
        let mut b = a.clone();
        b.present.horizon_range += 10.0;
        b.greening.litter_to_humus += 0.1;
        assert_eq!(a.key(Through::Shaping), b.key(Through::Shaping));
        b.shaping.carry_rate *= 2.0;
        assert_ne!(a.key(Through::Shaping), b.key(Through::Shaping));
        assert_eq!(a.key(Through::Landform), b.key(Through::Landform));
    }
}
