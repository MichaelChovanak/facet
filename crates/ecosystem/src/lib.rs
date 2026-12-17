//! The living ecosystem's simulation (`docs/design/ecosystem/`): a plain
//! library with no rendering, so it runs headless, in tests and in a CLI
//! (decision C4). facet's `living` module draws what it holds.
//!
//! Slice 0 is the Ground and the first Epochs; slice 1 adds Flora, Genome
//! and the Greening:
//!
//! - `tuning`    every number, from `assets/ecosystem/tuning.ron`
//! - `ground`    the Column grid: Layers, water, and every per-Column field
//! - `landform`  the Landform Epoch: Columns filled from a terrain function
//! - `water`     routing (priority-flood), Seasons of water, Rivers, Lakes, Moisture
//! - `erosion`   running-water erosion and deposition, slumping
//! - `soil`      Litter to Humus to Topsoil
//! - `light`     Light and Warmth
//! - `flora`     every plant: Swards and woody Plants, vigor, growth, seeds, fire (slice 1)
//! - `greening`  the Greening Epoch: founders, Years of Flora, Settled, its Snapshot
//! - `genome`    Dials, inheritance, Mutation, Species splitting and names (slice 1)
//! - `rng`       a seeded random generator
//! - `epochs`    the World history: Landform, Shaping, Greening, Present
//! - `snapshot`  saved Shaping results, reused when the key matches
//! - `maps`      PNG maps of every field and an HTML page of every Epoch
//! - `stats`     measures of a Ground and the slice 0 checks
//!
//! Everything is deterministic: the same seed and tuning give the same
//! bytes (the only threads, in `light`, split independent Columns).

pub mod epochs;
pub mod erosion;
pub mod flora;
pub mod genome;
pub mod greening;
pub mod ground;
pub mod landform;
pub mod light;
pub mod maps;
pub mod rng;
pub mod snapshot;
pub mod soil;
pub mod stats;
pub mod tuning;
pub mod water;

pub use epochs::{Epoch, Present, Source, World, world};
pub use flora::{Flora, Form};
pub use ground::{Ground, Kind, WaterKind};
pub use landform::Surface;
pub use tuning::Tuning;
