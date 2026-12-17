//! The living ecosystem's simulation (`docs/design/ecosystem/`): a plain
//! library with no rendering, so it runs headless, in tests and in a CLI
//! (decision C4). facet's `living` module draws what it holds.
//!
//! Slice 0 is the Ground and the first Epochs:
//!
//! - `tuning`    every number, from `assets/ecosystem/tuning.ron`
//! - `ground`    the Column grid: Layers, water, and every per-Column field
//! - `landform`  the Landform Epoch: Columns filled from a terrain function
//! - `water`     routing (priority-flood), Seasons of water, Rivers, Lakes, Moisture
//! - `erosion`   running-water erosion and deposition, slumping
//! - `soil`      Litter to Humus to Topsoil
//! - `light`     Light and Warmth
//! - `epochs`    the World history: Landform, Shaping, Present
//! - `snapshot`  saved Shaping results, reused when the key matches
//! - `maps`      PNG maps of every field and an HTML page of every Epoch
//! - `stats`     measures of a Ground and the slice 0 checks
//!
//! Everything is deterministic: the same seed and tuning give the same
//! bytes (the only threads, in `light`, split independent Columns).

pub mod epochs;
pub mod erosion;
pub mod ground;
pub mod landform;
pub mod light;
pub mod maps;
pub mod snapshot;
pub mod soil;
pub mod stats;
pub mod tuning;
pub mod water;

pub use epochs::{Epoch, Present, Source, World, world};
pub use ground::{Ground, Kind, WaterKind};
pub use landform::Surface;
pub use tuning::Tuning;
