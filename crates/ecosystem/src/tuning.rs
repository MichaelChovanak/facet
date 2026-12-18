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
    pub greening_years_min: f32,
    pub species_settle: f32,
    pub share_settle: f32,
    pub greening_ground_years: f32,
    pub life_erosion_scale: f32,
    pub litter_to_humus: f32,
    pub humus_to_topsoil: f32,
    /// The Flora rules' numbers (flora R1 to R25).
    pub flora: FloraTuning,
    /// The Genome rules' numbers (genome R1 to R10, plant Dials).
    pub genome: GenomeTuning,
}

/// One Form's row of the Forms table (flora R1).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormRow {
    pub max_height: f32,
    pub crown_ratio: f32,
    pub crown_density: f32,
    pub max_age: f32,
    pub mature_years: f32,
    pub growth: f32,
    pub light_need: f32,
    pub water_need: f32,
    pub fertility_need: f32,
    pub root_depth: f32,
    pub warmth_opt: f32,
    pub warmth_width: f32,
    pub seed_count: f32,
    pub seed_range: f32,
    /// kg of leaf per m2 of crown (or of full Sward).
    pub leaf_mass: f32,
    /// kg of wood per m3 of height cubed.
    pub wood_mass: f32,
}

/// The Forms table: one row per Form.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Forms {
    pub grass: FormRow,
    pub flower: FormRow,
    pub bush: FormRow,
    pub tree: FormRow,
    pub vine: FormRow,
}

/// The founder variants of each Form (flora R22, D14): authored Plant Dial
/// vectors (stature, leaf, wax, seed, bloom, hue, crown, branching, droop,
/// bark), each 0..1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variants {
    pub grass: Vec<[f32; 10]>,
    pub flower: Vec<[f32; 10]>,
    pub bush: Vec<[f32; 10]>,
    pub tree: Vec<[f32; 10]>,
    pub vine: Vec<[f32; 10]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloraTuning {
    pub forms: Forms,
    /// Share of a Column's rain (over `rain_mean`) a plant drinks as it
    /// falls, whatever the soil holds (flora R7, decision D15).
    pub rain_water: f32,
    /// Top of the Bedrock (m) that counts as poor loose soil for roots, and
    /// its fertility (flora R8, decision D15).
    pub rock_soil: f32,
    pub rock_fertility: f32,
    /// A climbing Vine reaches this share of its host's height (flora R29).
    pub vine_reach: f32,
    /// Tops of the lower three strata (m); above the last is the fourth.
    pub strata: [f32; 3],
    pub water_supply: f32,
    pub grass_growth: f32,
    pub grass_dieback: f32,
    pub grass_min_cover: f32,
    pub grass_seeds: f32,
    pub grass_start: f32,
    pub hard_vigor: f32,
    pub hard_years: u32,
    pub base_mortality: f32,
    pub seedling_height: f32,
    pub seedling_mortality: f32,
    pub sprout_height: f32,
    pub establish: f32,
    pub far_seeds: f32,
    pub far_range: f32,
    pub leaf_litter: f32,
    pub deadwood_litter: f32,
    pub root_cover: f32,
    pub fire_rate: f32,
    pub fire_dryness: f32,
    pub fire_spread: f32,
    pub fire_kill: f32,
    pub fire_kill_tall: f32,
    pub fire_tall: f32,
    pub graze_height: f32,
    /// The authored starting palette (D14): each Form's founder variants,
    /// each a Dial vector that becomes its own founder Species.
    pub variants: Variants,
    pub founders_per_variant: u32,
    pub founder_vigor: f32,
    pub founder_tries: u32,
    pub founder_spread: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenomeTuning {
    pub mate_range: f32,
    pub mutation_rate: f32,
    pub mutation_size: f32,
    pub species_check: u32,
    pub split_rounds: u32,
    pub species_distance: f32,
    pub min_species_pop: u32,
    pub stature_min: f32,
    pub stature_water: f32,
    pub leaf_shade: f32,
    pub leaf_water: f32,
    pub leaf_warmth: f32,
    pub wax_water: f32,
    pub wax_growth: f32,
    pub seed_reserve: f32,
    pub seed_count_spread: f32,
}

/// Placeholder plant looks (genome: Plant Dials, flora R26 to R28), sRGB
/// 0..1: `tones` leaf colours per Form from green to waxy blue-grey, and
/// `bloom_hues` flower and fruit colours.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlantColors {
    /// Leaf colours along the `hue` Dial, evenly spaced from 0 to 1 and
    /// blended between (D16).
    pub leaves: Vec<Rgb>,
    /// The waxy grey-blue the `wax` Dial shades leaves toward, and how far
    /// at `wax` 1.
    pub waxy: Rgb,
    pub wax_blend: f32,
    /// Flower and fruit colours along the `bloom` Dial, and bark along
    /// `bark` (spaced and blended like `leaves`).
    pub bloom: Vec<Rgb>,
    pub bark: Vec<Rgb>,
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
    pub plant_colors: PlantColors,
    /// Heights a Plant is drawn at, from a seedling to its maximum (flora R27).
    pub drawn_sizes: u32,
    /// How a Plant's Dials are drawn (flora R26): leaf clump scale at
    /// `leaf` 0 and 1, fruits on a mature crown at `seed` 0 and 1, and their
    /// size (m) at `seed` 0 and 1.
    pub look_leaf: (f32, f32),
    pub look_fruits: (f32, f32),
    pub look_fruit_size: (f32, f32),
    /// A Sward shows as grass once its cover reaches this (flora R28).
    pub grass_shown: f32,
    /// Share of shown grass Columns that also grow a tuft (flora R28).
    pub grass_tufts: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checks {
    pub shaping_target: f32,
    pub headless_target: f32,
    pub min_species_target: u32,
    pub min_born_species: u32,
}

/// Which Epoch's Snapshot a key is for (each includes the ones before).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Through {
    Landform,
    Shaping,
    Greening,
}

impl Greening {
    /// The Forms table's row for `form`.
    pub fn form(&self, form: crate::flora::Form) -> &FormRow {
        use crate::flora::Form;
        let f = &self.flora.forms;
        match form {
            Form::Grass => &f.grass,
            Form::Flower => &f.flower,
            Form::Bush => &f.bush,
            Form::Tree => &f.tree,
            Form::Vine => &f.vine,
        }
    }

    /// The authored founder variants of `form` (flora R22, D14).
    pub fn variants(&self, form: crate::flora::Form) -> &[[f32; 10]] {
        use crate::flora::Form;
        let v = &self.flora.variants;
        match form {
            Form::Grass => &v.grass,
            Form::Flower => &v.flower,
            Form::Bush => &v.bush,
            Form::Tree => &v.tree,
            Form::Vine => &v.vine,
        }
    }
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
        if through >= Through::Greening {
            h.write(ron::to_string(&self.greening).expect("tuning serializes").as_bytes());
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
        assert_eq!(t.greening.flora.forms.tree.max_height, 20.0);
        assert_eq!(t.greening.genome.species_distance, 0.2);
        assert_eq!(t.greening.variants(crate::flora::Form::Tree).len(), 6);
    }

    #[test]
    fn a_present_value_leaves_the_shaping_key_alone() {
        let a = Tuning::shipped();
        let mut b = a.clone();
        b.present.horizon_range += 10.0;
        b.greening.litter_to_humus += 0.1;
        assert_eq!(a.key(Through::Shaping), b.key(Through::Shaping));
        assert_ne!(a.key(Through::Greening), b.key(Through::Greening));
        b.shaping.carry_rate *= 2.0;
        assert_ne!(a.key(Through::Shaping), b.key(Through::Shaping));
        assert_eq!(a.key(Through::Landform), b.key(Through::Landform));
    }
}
