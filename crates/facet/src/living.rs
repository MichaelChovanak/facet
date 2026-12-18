//! The living ecosystem in the world (`docs/design/ecosystem/`): the
//! `ecosystem` crate simulates the Ground headless; this module turns its
//! Columns into voxels and draws what it holds.
//!
//! - [`Living`] is the generator (Ground R4): inside the Living map, every
//!   sample below the shaped ground height is solid, with the material of
//!   the Layer at that depth (Topsoil, Subsoil, Bedrock... in their own
//!   colors, so a dig shows them). A Layer thinner than a voxel only colors
//!   the surface sample. There are no caves (decision D12). Outside
//!   the map it is plain `Hills`; over `edge_blend` m inside the edge the
//!   shaped ground blends back into it, so there is no seam.
//! - [`LivingPlugin`] runs the Present (Seasons of water and soil, on a
//!   worker thread), draws Rivers and Lakes as water surfaces at their own
//!   heights (tiles of Columns, rebuilt when their water changes and shown
//!   only within the terrain's view distance; see `water_mesh`), drapes a
//!   field overlay over the ground, regenerates chunks whose surface Layer
//!   changed (at most `remesh_budget` a frame, Ground R21), and reloads the
//!   tuning file when it changes on disk. The demo's `living_ui` holds the
//!   keys and the HUD.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};


use ecosystem::flora::{NONE, traits};
use ecosystem::genome::Dial;
use ecosystem::{Flora, Form as PlantForm, Ground, Kind, Surface, Tuning};
use std::sync::Mutex;

use crate::field::*;
use crate::generate::{Generator, Hills, surface_material};
use crate::palette::mat;
use crate::trees::{self, Look, Planted};

pub use ecosystem;

/// The Snapshot key's name for terrain made by [`Hills`] (bump it if
/// `Hills::height` ever changes, so old Shapings aren't reused).
pub const HILLS_SOURCE: &str = "facet::Hills v1";

/// The facet material a Layer kind is drawn with.
pub fn material(kind: Kind) -> MaterialId {
    match kind {
        Kind::Bedrock => mat::STONE,
        Kind::Subsoil => mat::SUBSOIL,
        Kind::Topsoil => mat::SOIL,
        Kind::Humus => mat::HUMUS,
        Kind::Litter => mat::LITTER,
        Kind::Sand => mat::SAND,
        Kind::Gravel => mat::GRAVEL,
        Kind::Snow => mat::SNOW,
    }
}

/// `Hills` as the Landform's terrain: its height, and beach where it
/// would lay sand.
pub fn hills_terrain(hills: &Hills) -> impl Fn(f32, f32) -> (f32, Surface) + Sync + '_ {
    move |x, z| {
        let h = hills.height(x, z);
        (h, if surface_material(h) == mat::SAND { Surface::Beach } else { Surface::Soil })
    }
}

/// Where the snapshots go unless told otherwise: the workspace's `target/`.
pub fn default_cache() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/living"))
}

/// Run the World history for `seed` on `Hills` up to the Present's start.
pub fn history(seed: u32, tuning: &Tuning, sea_level: f32, cache: Option<&std::path::Path>, on_step: impl FnMut(&Ground, u32, f32)) -> ecosystem::World {
    let hills = Hills::new(seed);
    let terrain = hills_terrain(&hills);
    let source = ecosystem::Source { name: HILLS_SOURCE, terrain: &terrain };
    ecosystem::world(seed, tuning, sea_level, &source, cache, on_step)
}

/// The generator: `Hills`, with the Living map's shaped Ground inside it.
pub struct Living {
    hills: Hills,
    seed: u32,
    pub ground: Arc<RwLock<Ground>>,
    /// The plants, once the Greening has grown them (none before it).
    pub flora: Option<Arc<RwLock<Flora>>>,
    /// The tuning the plants and grass are drawn by (kept current on reload).
    pub looks: Arc<RwLock<Tuning>>,
    /// Tree regions whose plants changed, for the `Forest` to drop.
    pub stale: Arc<Mutex<Vec<IVec2>>>,
    /// Width (m) of the band inside the map's edge where it blends into Hills.
    pub edge_blend: f32,
}

impl Living {
    pub fn new(seed: u32, ground: Arc<RwLock<Ground>>, edge_blend: f32) -> Self {
        Self { hills: Hills::new(seed), seed, ground, flora: None, looks: Arc::new(RwLock::new(Tuning::shipped())), stale: Arc::default(), edge_blend }
    }

    /// The same Living map with plants on it, drawn by `looks`.
    pub fn with_flora(mut self, flora: Arc<RwLock<Flora>>, looks: Arc<RwLock<Tuning>>) -> Self {
        self.flora = Some(flora);
        self.looks = looks;
        self
    }

    /// The woody plants of the Living map for the `Forest` (`TreeConfig::planted`).
    pub fn planter(&self) -> Planted {
        let me = Living { hills: Hills::new(self.seed), seed: self.seed, ground: self.ground.clone(), flora: self.flora.clone(), looks: self.looks.clone(), stale: self.stale.clone(), edge_blend: self.edge_blend };
        Arc::new(move |region| me.planted(region))
    }

    /// The plants rooted in one tree region as the archetype growers draw
    /// them (flora R26 to R29, D16): its single Plants, Vines with their
    /// host, and a grass tuft on a share of its grass Columns.
    pub fn planted(&self, region: IVec2) -> Vec<trees::Plant> {
        let Some(flora) = &self.flora else { return Vec::new() };
        let g = self.ground.read().unwrap();
        let f = flora.read().unwrap();
        let t = self.looks.read().unwrap();
        let mut out = Vec::new();
        let plant = |x: f32, z: f32, seed: u32, look: Look| {
            let h = self.surface(&g, x, z).0;
            trees::Plant { species: trees::Species::Broadleaf, root: Vec3::new(x, h - 0.15, z), seed, light: Vec3::Y, age: 40.0, look: Some(look) }
        };
        for c in region_columns(&g, region) {
            if let Some((mut look, host)) = drawn_plant(&g, &f, &t, c) {
                if let Some(h) = host {
                    let (x, z) = g.world(h);
                    look.host = Some((Vec3::new(x, self.surface(&g, x, z).0, z), host_height(&f, &t, h)));
                }
                let (x, z) = g.world(c);
                out.push(plant(x, z, f.plant_at(c).map_or(0, |p| p.id as u32), look));
            }
            if let Some((look, at)) = tuft(&g, &f, &t, c) {
                let (x, z) = g.world(c);
                out.push(plant(x + at.x, z + at.y, tuft_hash(c, 1), look));
            }
        }
        out
    }

    /// How much of the Living map's ground shows at (x, z): 1 inside, 0
    /// outside, smooth across the edge band.
    fn weight(&self, g: &Ground, x: f32, z: f32) -> f32 {
        let (lo, hi) = g.extent();
        let d = (x - lo).min(hi - x).min(z - lo).min(hi - z);
        if d <= 0.0 {
            return 0.0;
        }
        let t = (d / self.edge_blend.max(1e-3)).min(1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Surface height at (x, z), and the Column whose Layers it shows.
    fn surface(&self, g: &Ground, x: f32, z: f32) -> (f32, Option<usize>) {
        let w = self.weight(g, x, z);
        let hills = if w < 1.0 { self.hills.height(x, z) } else { 0.0 };
        if w <= 0.0 {
            return (hills, None);
        }
        let living = g.sample(&g.height, x, z);
        (hills + (living - hills) * w, g.column_at(x, z))
    }

    /// The surface height at (x, z) (for placing things on the ground).
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let g = self.ground.read().unwrap();
        self.surface(&g, x, z).0
    }
}

impl Living {
    /// The materials, top down, of a pit dug `depth` m into the generated
    /// voxels at (x, z) (each listed once per run of it).
    pub fn dig(&self, x: f32, z: f32, depth: f32, voxel: f32) -> Vec<MaterialId> {
        let h = self.height(x, z);
        let mut seen = Vec::new();
        let mut y = h - voxel * 0.5;
        while y > h - depth {
            let g = (Vec3::new(x, y, z) / voxel).floor().as_ivec3();
            let c = chunk_of(g);
            let (d, m) = self.generate(c, voxel).get(g - chunk_origin(c));
            if d > 0 && seen.last() != Some(&m) {
                seen.push(m);
            }
            y -= voxel;
        }
        seen
    }
}

impl Generator for Living {
    fn generate(&self, chunk: IVec3, voxel: f32) -> ChunkData {
        let g = self.ground.read().unwrap();
        let origin = chunk_origin(chunk).as_vec3() * voxel;
        let range = DENSITY_RANGE * voxel;
        let span = CHUNK as f32 * voxel;
        let y0 = origin.y;
        let y1 = y0 + span;
        // Inside the unblended map, bilinear heights lie between the
        // supporting Columns. Reject entire air/rock chunks with a handful
        // of reads instead of interpolating all 33 x 33 sample positions.
        let (min, max) = g.extent();
        let edge = self.edge_blend.max(1e-3);
        if span <= g.cell * 8.0 && origin.x.min(origin.z) >= min + edge && origin.x.max(origin.z) + span <= max - edge {
            let bounds = |start: f32| {
                let lo = ((start - g.origin) / g.cell).floor() as usize;
                let hi = ((start + span - g.origin) / g.cell).ceil() as usize;
                lo..=hi.min(g.n - 1)
            };
            let mut low = f32::MAX;
            let mut high = f32::MIN;
            for z in bounds(origin.z) {
                for x in bounds(origin.x) {
                    let h = g.height[g.index(x, z)];
                    low = low.min(h);
                    high = high.max(h);
                }
            }
            // Keep a guard voxel for roundoff at exact grid boundaries.
            if y0 > high + range + voxel {
                return ChunkData::air();
            }
            if y1 < low - range - voxel {
                return ChunkData::Uniform { density: i8::MAX, material: mat::STONE };
            }
        }
        let mut heights = [0.0f32; SAMPLES * SAMPLES];
        let mut columns = [None; SAMPLES * SAMPLES];
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for lz in 0..SAMPLES {
            for lx in 0..SAMPLES {
                let (h, c) = self.surface(&g, origin.x + lx as f32 * voxel, origin.z + lz as f32 * voxel);
                heights[lx + lz * SAMPLES] = h;
                columns[lx + lz * SAMPLES] = c;
                lo = lo.min(h);
                hi = hi.max(h);
            }
        }
        if y0 > hi + range {
            return ChunkData::air();
        }
        if y1 < lo - range {
            return ChunkData::Uniform { density: i8::MAX, material: mat::STONE };
        }
        let flora = self.flora.as_ref().map(|f| f.read().unwrap());
        let looks = self.looks.read().unwrap();
        let tops = columns.map(|c| c.map_or(AIR, |c| surface_look(&g, flora.as_deref(), &looks, c)));
        let mut dense = Dense::new(vec![0; SAMPLES3], vec![AIR; SAMPLES3]);
        for ly in 0..SAMPLES {
            let y = y0 + ly as f32 * voxel;
            for lz in 0..SAMPLES {
                for lx in 0..SAMPLES {
                    let k = lx + lz * SAMPLES;
                    let h = heights[k];
                    let depth = h - y;
                    let i = sample_index(IVec3::new(lx as i32, ly as i32, lz as i32));
                    dense.density[i] = quantize(depth / voxel);
                    dense.material[i] = match columns[k] {
                        // The surface sample shows the top Layer, however thin.
                        Some(_) if depth < voxel => tops[k],
                        Some(c) => material(g.stack[c].kind_at_depth(depth)),
                        None if depth > 4.0 => mat::STONE,
                        None => surface_material(h),
                    };
                }
            }
        }
        ChunkData::Dense(Box::new(dense)).compact()
    }

    fn ground(&self, x: f32, z: f32) -> Option<(f32, MaterialId)> {
        let g = self.ground.read().unwrap();
        let (h, c) = self.surface(&g, x, z);
        if let Some(c) = c {
            // Nothing roots in water; the Greening (slice 1) plants the rest.
            if g.water_kind[c] != ecosystem::WaterKind::None {
                return None;
            }
            let flora = self.flora.as_ref().map(|f| f.read().unwrap());
            return Some((h, surface_look(&g, flora.as_deref(), &self.looks.read().unwrap(), c)));
        }
        if h < 0.5 {
            return None;
        }
        Some((h, surface_material(h)))
    }
}

/// The material a Column's surface sample shows: its top Layer, or, once
/// plants grow, its Sward's grass tinted by its `hue`, and bare soil where
/// Topsoil has no grass shown (flora R28).
pub fn surface_look(g: &Ground, flora: Option<&Flora>, t: &Tuning, c: usize) -> MaterialId {
    let top = g.stack[c].top();
    let Some(f) = flora else { return material(top) };
    if g.water_kind[c] != ecosystem::WaterKind::None {
        return material(top);
    }
    if grass_shown(f, t, c) {
        return mat::GRASS_TINT + hue(f.sward_dials[c][Dial::Hue as usize]) as MaterialId;
    }
    match top {
        Kind::Topsoil => mat::BARE_SOIL,
        k => material(k),
    }
}

fn grass_shown(f: &Flora, t: &Tuning, c: usize) -> bool {
    f.sward_species[c] != NONE && f.sward_cover[c] >= t.present.grass_shown
}

/// Which of `n` steps a Dial value (0..1) falls in.
fn step_of(dial: f32, n: usize) -> usize {
    ((dial * n as f32) as usize).min(n - 1)
}

/// The leaf hue for a `hue` Dial value (D16).
fn hue(dial: f32) -> usize {
    step_of(dial, mat::LEAF_HUES)
}

/// The archetype a Form is drawn as.
fn archetype(form: PlantForm) -> trees::Archetype {
    match form {
        PlantForm::Grass => trees::Archetype::Grass,
        PlantForm::Flower => trees::Archetype::Flower,
        PlantForm::Bush => trees::Archetype::Bush,
        PlantForm::Tree => trees::Archetype::Tree,
        PlantForm::Vine => trees::Archetype::Vine,
    }
}

/// How a plant of `form` with these Dials and drawn `height` looks: its
/// archetype's shape Dials and its materials (flora R26, D16).
fn look_for(form: PlantForm, d: &ecosystem::genome::PlantGenome, height: f32, fruits: u32, t: &Tuning) -> Look {
    let dial = |k: Dial| d[k as usize];
    let lerp = |(a, b): (f32, f32), x: f32| a + (b - a) * x;
    let p = &t.present;
    Look {
        archetype: archetype(form),
        height,
        leaf: lerp(p.look_leaf, dial(Dial::Leaf)),
        crown: dial(Dial::Crown),
        branching: dial(Dial::Branching),
        droop: dial(Dial::Droop),
        leaves: mat::plant_leaf(hue(dial(Dial::Hue)), step_of(dial(Dial::Wax), mat::LEAF_SHADES)),
        bark: mat::PLANT_BARK + step_of(dial(Dial::Bark), mat::BARKS) as MaterialId,
        bloom: mat::PLANT_BLOOM + step_of(dial(Dial::Bloom), mat::BLOOMS) as MaterialId,
        fruits,
        fruit_size: lerp(p.look_fruit_size, dial(Dial::Seed)),
        host: None,
    }
}

/// How a Plant is drawn, or `None` while it is too small to show (flora
/// R26, R27): its height in `drawn_sizes` steps from the smallest drawn to
/// its maximum (a climbing Vine: in whole meters).
pub fn look_of(p: &ecosystem::flora::Plant, t: &Tuning) -> Option<Look> {
    let tr = traits(t.greening.form(p.form), &p.dials, t);
    // Small Forms (grass, flowers) show from half their full height.
    let low = t.greening.flora.seedling_height.min(tr.max_height * 0.5);
    if p.height < low {
        return None;
    }
    let height = if p.height > tr.max_height {
        p.height.floor().max(low)
    } else {
        let n = t.present.drawn_sizes.max(2) as f32 - 1.0;
        let span = (tr.max_height - low).max(1e-3);
        low + span * (((p.height - low) / span).clamp(0.0, 1.0) * n).round() / n
    };
    let fruits = if p.age >= tr.mature { lerp(t.present.look_fruits, p.dials[Dial::Seed as usize]).round().max(0.0) as u32 } else { 0 };
    Some(look_for(p.form, &p.dials, height, fruits, t))
}

fn lerp((a, b): (f32, f32), x: f32) -> f32 {
    a + (b - a) * x
}

/// The look of Column `c`'s Plant, if drawn, and for a Vine the Column of
/// the Tree it climbs (flora R29).
fn drawn_plant(g: &Ground, f: &Flora, t: &Tuning, c: usize) -> Option<(Look, Option<usize>)> {
    let p = f.plant_at(c)?;
    let look = look_of(p, t)?;
    let host = if p.form == PlantForm::Vine { f.host(g, c).filter(|h| look_of(h, t).is_some()).map(|h| h.col as usize) } else { None };
    Some((look, host))
}

/// A host Tree's drawn height.
fn host_height(f: &Flora, t: &Tuning, c: usize) -> f32 {
    f.plant_at(c).and_then(|p| look_of(p, t)).map_or(0.0, |l| l.height)
}

/// A hash of Column `c` in 0..1, one per `salt`.
fn tuft_unit(c: usize, salt: u32) -> f32 {
    (tuft_hash(c, salt) >> 8) as f32 / (1u32 << 24) as f32
}

fn tuft_hash(c: usize, salt: u32) -> u32 {
    let mut h = (c as u32 ^ salt.wrapping_mul(0x85eb_ca6b)).wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^ (h >> 12)
}

/// The grass tuft on Column `c`, if it has one (flora R28): on a share
/// `grass_tufts` of its shown grass Columns, at its Sward's full height,
/// shaped by its Dials, jittered within the Column (the offset returned).
fn tuft(g: &Ground, f: &Flora, t: &Tuning, c: usize) -> Option<(Look, Vec2)> {
    if g.water_kind[c] != ecosystem::WaterKind::None || !grass_shown(f, t, c) || tuft_unit(c, 2) >= t.present.grass_tufts {
        return None;
    }
    let d = &f.sward_dials[c];
    let tr = traits(t.greening.form(PlantForm::Grass), d, t);
    let height = ((tr.max_height * 4.0).round() / 4.0).max(0.6);
    let fruits = (lerp(t.present.look_fruits, d[Dial::Seed as usize]) * 0.25).round() as u32;
    let jitter = (Vec2::new(tuft_unit(c, 3), tuft_unit(c, 4)) - 0.5) * g.cell * 0.6;
    Some((look_for(PlantForm::Grass, d, height, fruits, t), jitter))
}

/// Every founder variant of the tuning (flora R22, D14), each as a mature
/// plant at its full height, set out on flat ground at `ground` m in one
/// row per Form, `ahead` m in front of the origin: the plant gallery
/// (`--plant-gallery`), for judging how distinct the archetypes and their
/// variants look. Each comes with `extra` more of its kind, their shape
/// Dials jittered by `spread`, as a Species drifts.
pub fn gallery(t: &Tuning, ground: f32, ahead: f32, extra: u32, spread: f32) -> Vec<trees::Plant> {
    let mut out = Vec::new();
    let mut z = -ahead;
    let mut seed = 1u32;
    for form in [PlantForm::Grass, PlantForm::Flower, PlantForm::Bush, PlantForm::Vine, PlantForm::Tree] {
        let row = t.greening.form(form);
        let variants = t.greening.variants(form);
        let mut tallest = 0.0f32;
        let mut x = 0.0;
        let mut plants = Vec::new();
        for v in variants {
            for k in 0..=extra {
                seed += 1;
                let mut d = *v;
                for (i, dial) in d.iter_mut().enumerate().skip(Dial::Hue as usize) {
                    *dial = (*dial + (tuft_unit(seed as usize, i as u32) - 0.5) * 2.0 * spread * (k > 0) as u32 as f32).clamp(0.0, 1.0);
                }
                let tr = traits(row, &d, t);
                let height = if form == PlantForm::Vine { 10.0 } else { tr.max_height };
                tallest = tallest.max(height);
                let mut look = look_for(form, &d, height, lerp(t.present.look_fruits, d[Dial::Seed as usize]).round() as u32, t);
                let width = match form {
                    PlantForm::Tree => (height * 0.8).clamp(4.0, 18.0),
                    PlantForm::Vine => 14.0,
                    _ => (height * 1.6).max(1.6),
                };
                x += width * 0.5;
                let root = Vec3::new(x, ground - 0.15, z);
                if form == PlantForm::Vine {
                    // On a plain round-crowned host Tree beside it.
                    let host = root + Vec3::new(1.5, 0.0, 0.0);
                    look.host = Some((host, 11.0));
                    let mut tree = look_for(PlantForm::Tree, &[0.5; ecosystem::genome::PLANT_DIALS], 11.0, 0, t);
                    tree.crown = 0.35;
                    seed += 1;
                    plants.push(trees::Plant { species: trees::Species::Broadleaf, root: host, seed, light: Vec3::Y, age: 40.0, look: Some(tree) });
                }
                plants.push(trees::Plant { species: trees::Species::Broadleaf, root, seed, light: Vec3::Y, age: 40.0, look: Some(look) });
                x += width * 0.5;
            }
            x += 2.0;
        }
        // Each row centred on x = 0.
        for p in &mut plants {
            p.root.x -= x * 0.5;
            if let Some(look) = &mut p.look
                && let Some((host, _)) = &mut look.host
            {
                host.x -= x * 0.5;
            }
        }
        out.extend(plants);
        z -= match form {
            PlantForm::Tree => 20.0,
            PlantForm::Vine => 16.0,
            _ => 4.0 + tallest * 2.0,
        };
    }
    out
}

/// The Columns whose centres lie in a tree region.
fn region_columns(g: &Ground, region: IVec2) -> impl Iterator<Item = usize> + '_ {
    let r = trees::REGION;
    let span = |a: i32| {
        let lo = ((a as f32 * r - g.origin) / g.cell).ceil().max(0.0) as usize;
        let hi = (((a + 1) as f32 * r - g.origin) / g.cell).ceil().clamp(0.0, g.n as f32) as usize;
        lo..hi.max(lo)
    };
    let (xs, zs) = (span(region.x), span(region.y));
    zs.flat_map(move |z| xs.clone().map(move |x| g.index(x, z)))
}

/// What each tree region draws, hashed: its plants' drawn looks and its
/// Columns' surface materials. Regions are numbered from the map's corner,
/// `side` to a row; a changed hash means the region's chunks need redoing.
fn drawn_hashes(g: &Ground, f: &Flora, t: &Tuning) -> (IVec2, usize, Vec<u64>) {
    let r = trees::REGION;
    let (lo, hi) = g.extent();
    let r0 = IVec2::splat((lo / r).floor() as i32);
    let side = ((hi / r).floor() as i32 - r0.x + 1) as usize;
    let mut hashes = vec![0u64; side * side];
    for (k, h) in hashes.iter_mut().enumerate() {
        let region = r0 + IVec2::new((k % side) as i32, (k / side) as i32);
        let mut fnv = ecosystem::tuning::Fnv::new();
        for c in region_columns(g, region) {
            fnv.write(&[surface_look(g, Some(f), t, c)]);
            if let Some((look, host)) = drawn_plant(g, f, t, c) {
                fnv.write(&f.plant_at(c).map_or(0, |p| p.id).to_le_bytes());
                fnv.write(&look.height.to_le_bytes());
                fnv.write(&[look.fruits as u8]);
                if let Some(h) = host {
                    fnv.write(&host_height(f, t, h).to_le_bytes());
                }
            }
            if let Some((look, _)) = tuft(g, f, t, c) {
                fnv.write(&look.height.to_le_bytes());
                fnv.write(&[look.leaves, look.bloom, look.fruits as u8, (look.crown * 8.0) as u8, (look.branching * 8.0) as u8, (look.droop * 8.0) as u8]);
            }
        }
        *h = fnv.finish();
    }
    (r0, side, hashes)
}

// ---------------------------------------------------------------------------
// The plugin: the Present, water surfaces, overlays, tuning reload.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use bevy::platform::collections::{HashMap, HashSet};
use std::collections::VecDeque;

use ecosystem::epochs::{Epoch, Present};
use ecosystem::maps::{Field, FloraField, Scales};
use ecosystem::WaterKind;

use crate::palette::Palette;
use crate::terrain::{Terrain, TerrainSet};

/// Columns per side of one water or overlay tile.
const TILE: usize = 16;

/// A tile of drawn water or overlay: its corners (x, z), in m.
#[derive(Component)]
struct Tile(Vec2, Vec2);

/// Tile bounds in m.
fn tile_bounds(g: &Ground, tx: usize, tz: usize) -> Tile {
    let (x0, z0) = g.world(g.index(tx * TILE, tz * TILE));
    let span = TILE as f32 * g.cell;
    Tile(Vec2::new(x0, z0) - g.cell * 0.5, Vec2::new(x0, z0) - g.cell * 0.5 + span)
}

/// Show only the tiles wholly inside the terrain's view distance: past it
/// there is no ground under them, and they'd float.
fn clip_tiles(config: Res<crate::TerrainConfig>, anchors: Query<&GlobalTransform, With<crate::StreamAnchor>>, mut tiles: Query<(&Tile, &mut Visibility)>) {
    let Some(a) = anchors.iter().next() else { return };
    let p = a.translation().xz();
    let r = config.view_distance;
    for (t, mut vis) in &mut tiles {
        let far = Vec2::new((p.x - t.0.x).abs().max((p.x - t.1.x).abs()), (p.y - t.0.y).abs().max((p.y - t.1.y).abs()));
        let want = if far.length() <= r { Visibility::Inherited } else { Visibility::Hidden };
        vis.set_if_neq(want);
    }
}
/// How far above the ground the overlay is draped (m).
const DRAPE: f32 = 0.3;

/// A field draped over the ground: one of the Ground's, or a plant map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    Ground(Field),
    Flora(FloraField),
}

impl Overlay {
    pub fn name(self) -> &'static str {
        match self {
            Overlay::Ground(f) => f.file(),
            Overlay::Flora(f) => f.file(),
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Field::parse(s).map(Overlay::Ground).or_else(|| FloraField::parse(s).map(Overlay::Flora))
    }
}

/// Everything `LivingPlugin` needs, prepared before the app starts.
pub struct LivingSetup {
    pub seed: u32,
    pub sea_level: f32,
    pub tuning: Tuning,
    /// The tuning file to watch for changes.
    pub tuning_path: PathBuf,
    /// Where Shaping Snapshots are kept.
    pub cache: Option<PathBuf>,
    /// Which Epoch's result the world opens on: Landform (unshaped),
    /// Shaping (bare shaped ground; the Present runs water and soil),
    /// Greening (the grown plants, the Present paused) or Present (the
    /// default: the grown plants, with the Present running).
    pub epoch: Epoch,
    /// The Ground shared with the [`Living`] generator.
    pub ground: Arc<RwLock<Ground>>,
    /// The plants (from the Greening on), shared with the generator.
    pub flora: Option<Arc<RwLock<Flora>>>,
    /// The generator's copy of the tuning, for drawing plants and grass.
    pub looks: Arc<RwLock<Tuning>>,
    /// Tree regions whose plants changed (the `Forest`'s `TreeConfig::stale`).
    pub stale: Arc<Mutex<Vec<IVec2>>>,
    /// The Landform's heights, for the height-change overlay.
    pub landform: Ground,
    pub overlay: Option<Overlay>,
    /// Seasons per second of game time.
    pub speed: f32,
}

/// The living world, as the game holds it.
#[derive(Resource)]
pub struct LivingWorld {
    pub seed: u32,
    pub sea_level: f32,
    pub tuning: Tuning,
    pub tuning_path: PathBuf,
    pub cache: Option<PathBuf>,
    pub epoch: Epoch,
    pub ground: Arc<RwLock<Ground>>,
    pub flora: Option<Arc<RwLock<Flora>>>,
    pub looks: Arc<RwLock<Tuning>>,
    pub stale: Arc<Mutex<Vec<IVec2>>>,
    pub landform: Ground,
    pub scales: Scales,
    /// The field draped over the ground, if any.
    pub overlay: Option<Overlay>,
    /// Seasons per second; the clock stands still while `paused`.
    pub speed: f32,
    pub paused: bool,
    /// Seasons run in the Present so far.
    pub seasons: u64,
    /// A note for the HUD (a reload, an error), with seconds left to show it.
    pub note: Option<(String, f32)>,
    present: Option<Present>,
    stepping: Option<Task<(Present, Vec<usize>, bool, Vec<IVec2>)>>,
    rebuilding: Option<Task<Result<Rebuilt, String>>>,
    owed: f32,
    remesh: VecDeque<(i32, i32)>,
    queued: HashSet<(i32, i32)>,
    changed_columns: HashSet<usize>,
    changed_regions: HashSet<IVec2>,
    water_dirty: bool,
    overlay_dirty: bool,
    water_tiles: HashMap<(usize, usize), (Entity, u64)>,
    overlay_tiles: Vec<Entity>,
    tuning_mtime: Option<std::time::SystemTime>,
    tuning_check: f32,
}

/// A World history rerun after a tuning change: the World, and its
/// Greening (Ground and plants) when the world has plants.
type Rebuilt = (ecosystem::World, Option<(Ground, Flora)>, Tuning);

impl LivingWorld {
    /// Year and Season of the Present.
    pub fn when(&self) -> (u64, &'static str) {
        let s = self.seasons;
        (s / ecosystem::epochs::SEASONS_PER_YEAR, ["Spring", "Summer", "Autumn", "Winter"][(s % ecosystem::epochs::SEASONS_PER_YEAR) as usize])
    }

    /// The Column under world (x, z), described (see `stats::describe`).
    pub fn inspect(&self, x: f32, z: f32) -> Option<String> {
        let g = self.ground.read().unwrap();
        let i = g.column_at(x, z)?;
        let mut s = ecosystem::stats::describe(&g, i);
        if let Some(f) = &self.flora {
            s += "\n";
            s += &f.read().unwrap().describe(i);
        }
        Some(s)
    }

    /// Mark every tree region of the map stale and queue every loaded chunk
    /// for a remesh (new plant looks, a new world).
    fn redraw_all(&mut self, terrain: &Terrain) {
        {
            let g = self.ground.read().unwrap();
            let (lo, hi) = g.extent();
            let (r0, r1) = ((lo / trees::REGION).floor() as i32 - 1, (hi / trees::REGION).floor() as i32 + 1);
            let mut stale = self.stale.lock().unwrap();
            for z in r0..=r1 {
                for x in r0..=r1 {
                    stale.push(IVec2::new(x, z));
                }
            }
        }
        for c in terrain.chunks.keys() {
            self.queue_remesh((c.x, c.z));
        }
    }

    /// Only loaded chunks need refreshing. Changes outside the view are
    /// already reflected in the generator when those chunks first load.
    fn queue_loaded(&mut self, terrain: &Terrain) {
        if self.changed_columns.is_empty() && self.changed_regions.is_empty() {
            return;
        }
        let span = CHUNK as f32 * terrain.voxel_size();
        let loaded: HashSet<_> = terrain.chunks.keys().map(|c| (c.x, c.z)).collect();
        let ground = self.ground.clone();
        let g = ground.read().unwrap();
        for (x, z) in loaded {
            let origin = Vec2::new(x as f32, z as f32) * span;
            if needs_refresh(&g, origin, span, &self.changed_columns, &self.changed_regions) {
                self.queue_remesh((x, z));
            }
        }
        self.changed_columns.clear();
        self.changed_regions.clear();
    }

    /// The test brush: drop `brush_litter` m of Litter on the Columns within
    /// `brush_radius` of (x, z), to watch it become Humus over the Years.
    pub fn drop_litter(&mut self, x: f32, z: f32) -> usize {
        let (amount, radius) = (self.tuning.present.brush_litter, self.tuning.present.brush_radius);
        let mut touched = Vec::new();
        {
            let mut g = self.ground.write().unwrap();
            let r = (radius / g.cell).ceil() as i32;
            let Some(c) = g.column_at(x, z) else { return 0 };
            let (cx, cz) = g.xz(c);
            for dz in -r..=r {
                for dx in -r..=r {
                    let (nx, nz) = (cx as i32 + dx, cz as i32 + dz);
                    if nx < 0 || nz < 0 || nx >= g.n as i32 || nz >= g.n as i32 || ((dx * dx + dz * dz) as f32).sqrt() * g.cell > radius {
                        continue;
                    }
                    let i = g.index(nx as usize, nz as usize);
                    if g.water_kind[i] != WaterKind::None {
                        continue;
                    }
                    // (Heights stay frozen in the Present: the Litter is too
                    // thin to be geometry, it only colors the ground.)
                    g.stack[i].push(Kind::Litter, amount);
                    touched.push(i);
                }
            }
        }
        self.changed_columns.extend(touched.iter().copied());
        self.overlay_dirty = true;
        touched.len()
    }

    fn queue_remesh(&mut self, key: (i32, i32)) {
        if self.queued.insert(key) {
            self.remesh.push_back(key);
        }
    }
}

/// Include both copies of a sample at a shared chunk boundary. The nearest
/// Ground Column supplies a sample's material, and nearby regions can put
/// branches in the chunk even if their roots lie outside it.
fn needs_refresh(g: &Ground, origin: Vec2, span: f32, columns: &HashSet<usize>, regions: &HashSet<IVec2>) -> bool {
    if !regions.is_empty() {
        let lo = ((origin - trees::REACH) / trees::REGION).floor().as_ivec2();
        let hi = ((origin + span + trees::REACH) / trees::REGION).floor().as_ivec2();
        if (lo.y..=hi.y).any(|z| (lo.x..=hi.x).any(|x| regions.contains(&IVec2::new(x, z)))) {
            return true;
        }
    }
    if columns.is_empty() {
        return false;
    }
    let col = |p: Vec2| ((p - g.origin) / g.cell).round().as_ivec2();
    let lo = col(origin).max(IVec2::ZERO);
    let hi = col(origin + span).min(IVec2::splat(g.n as i32 - 1));
    (lo.y..=hi.y).any(|z| (lo.x..=hi.x).any(|x| columns.contains(&g.index(x as usize, z as usize))))
}

pub struct LivingPlugin {
    setup: std::sync::Mutex<Option<LivingSetup>>,
}

impl LivingPlugin {
    pub fn new(setup: LivingSetup) -> Self {
        Self { setup: std::sync::Mutex::new(Some(setup)) }
    }
}

impl Plugin for LivingPlugin {
    fn build(&self, app: &mut App) {
        let s = self.setup.lock().unwrap().take().expect("LivingPlugin is built once");
        let paused = s.epoch == Epoch::Greening;
        let present = (s.epoch >= Epoch::Shaping).then(|| {
            let mut g = s.ground.write().unwrap();
            Present::new(&mut g, &s.tuning, s.seed)
        });
        if s.epoch < Epoch::Shaping {
            let mut g = s.ground.write().unwrap();
            ecosystem::epochs::derive(&mut g, &s.tuning, s.seed);
        }
        let scales = Scales::for_run(&s.landform, &s.tuning);
        let mtime = std::fs::metadata(&s.tuning_path).and_then(|m| m.modified()).ok();
        app.insert_resource(LivingWorld {
            seed: s.seed,
            sea_level: s.sea_level,
            tuning: s.tuning,
            tuning_path: s.tuning_path,
            cache: s.cache,
            epoch: s.epoch,
            ground: s.ground,
            flora: s.flora,
            looks: s.looks,
            stale: s.stale,
            landform: s.landform,
            scales,
            overlay: s.overlay,
            speed: s.speed,
            paused,
            seasons: 0,
            note: None,
            present,
            stepping: None,
            rebuilding: None,
            owed: 0.0,
            remesh: VecDeque::new(),
            queued: HashSet::default(),
            changed_columns: HashSet::default(),
            changed_regions: HashSet::default(),
            water_dirty: true,
            overlay_dirty: true,
            water_tiles: HashMap::default(),
            overlay_tiles: Vec::new(),
            tuning_mtime: mtime,
            tuning_check: 0.0,
        })
        .init_resource::<LivingAssets>()
        .add_systems(Startup, apply_colors)
        .add_systems(Update, (reload_tuning, finish_rebuild, run_present, remesh, draw_water, draw_overlay, clip_tiles).chain().after(TerrainSet));
    }
}

#[derive(Resource)]
struct LivingAssets {
    water: Handle<StandardMaterial>,
    overlay: Handle<StandardMaterial>,
}

impl FromWorld for LivingAssets {
    fn from_world(world: &mut World) -> Self {
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        Self {
            water: materials.add(StandardMaterial {
                base_color: Color::srgba(0.22, 0.52, 0.72, 0.78),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.25,
                ..default()
            }),
            overlay: materials.add(StandardMaterial { base_color: Color::WHITE, unlit: true, alpha_mode: AlphaMode::Blend, ..default() }),
        }
    }
}

fn rgb(c: ecosystem::tuning::Rgb) -> Color {
    Color::srgb(c.0, c.1, c.2)
}

/// The Layer looks from the tuning file (Ground R3).
fn apply_colors(living: Res<LivingWorld>, mut palette: ResMut<Palette>) {
    set_colors(&living.tuning, &mut palette);
}

/// Set the Layer and plant colours of the palette from tuning (Ground R3,
/// flora R26, R28).
pub fn set_colors(t: &Tuning, palette: &mut Palette) {
    let c = &t.present.colors;
    let mut set = |m: MaterialId, top: Color, side: Color| {
        if let Some(look) = palette.looks.get_mut(m as usize) {
            look.top = top;
            look.side = side;
        }
    };
    for (m, (top, side)) in [(mat::SUBSOIL, c.subsoil), (mat::HUMUS, c.humus), (mat::LITTER, c.litter), (mat::GRAVEL, c.gravel)] {
        set(m, rgb(top), rgb(side));
    }
    let p = &t.present.plant_colors;
    let scaled = |c: Color, k: f32| {
        let c = c.to_srgba();
        Color::srgb(c.red * k, c.green * k, c.blue * k)
    };
    for h in 0..mat::LEAF_HUES {
        let leaf = along(&p.leaves, h, mat::LEAF_HUES);
        for s in 0..mat::LEAF_SHADES {
            let w = p.wax_blend * s as f32 / (mat::LEAF_SHADES - 1) as f32;
            let c = leaf.mix(&rgb(p.waxy), w);
            set(mat::plant_leaf(h, s), c, scaled(c, 0.85));
        }
        // Grass over soil: the blade colour on top, soil down the sides.
        let soil = rgb(c.subsoil.0);
        let grass = scaled(leaf, 1.08);
        set(mat::GRASS_TINT + h as MaterialId, grass, grass.mix(&soil, 0.5));
    }
    for k in 0..mat::BLOOMS {
        let b = along(&p.bloom, k, mat::BLOOMS);
        set(mat::PLANT_BLOOM + k as MaterialId, b, scaled(b, 0.85));
    }
    for k in 0..mat::BARKS {
        let b = along(&p.bark, k, mat::BARKS);
        set(mat::PLANT_BARK + k as MaterialId, b, scaled(b, 0.85));
    }
}

/// Step `k` of `n` along a list of colours spaced evenly over 0..1,
/// blended between neighbours.
fn along(colors: &[ecosystem::tuning::Rgb], k: usize, n: usize) -> Color {
    if colors.is_empty() {
        return Color::srgb(0.5, 0.5, 0.5);
    }
    let x = (k as f32 + 0.5) / n as f32 * (colors.len() - 1) as f32;
    let i = (x.floor() as usize).min(colors.len() - 1);
    let j = (i + 1).min(colors.len() - 1);
    rgb(colors[i]).mix(&rgb(colors[j]), x - i as f32)
}

/// Reload the tuning file when it changes. Present values apply at once
/// (colors, Light, water and overlay drawing); a Landform or Shaping value
/// reruns the World history on a worker (reusing what Snapshots it can)
/// and swaps the new Ground in.
fn reload_tuning(time: Res<Time>, mut living: ResMut<LivingWorld>, mut palette: ResMut<Palette>, terrain: Res<Terrain>) {
    living.tuning_check -= time.delta_secs();
    if let Some((_, t)) = &mut living.note {
        *t -= time.delta_secs();
        if *t <= 0.0 {
            living.note = None;
        }
    }
    if living.tuning_check > 0.0 {
        return;
    }
    living.tuning_check = 1.0;
    let mtime = std::fs::metadata(&living.tuning_path).and_then(|m| m.modified()).ok();
    if mtime.is_none() || mtime == living.tuning_mtime {
        return;
    }
    living.tuning_mtime = mtime;
    let new = match Tuning::load(&living.tuning_path) {
        Ok(t) => t,
        Err(e) => {
            warn!("living: tuning not reloaded: {e}");
            living.note = Some((format!("tuning not reloaded: {e}"), 8.0));
            return;
        }
    };
    if new == living.tuning {
        return;
    }
    use ecosystem::tuning::Through;
    let green = living.flora.is_some();
    let through = if green { Through::Greening } else { Through::Shaping };
    let reshape = new.key(through) != living.tuning.key(through);
    if reshape {
        info!("living: Landform, Shaping or Greening tuning changed; rerunning the World history");
        living.note = Some(("tuning changed: rerunning the world's history...".into(), 600.0));
        let (seed, sea, cache, t) = (living.seed, living.sea_level, living.cache.clone(), new.clone());
        living.rebuilding = Some(AsyncComputeTaskPool::get().spawn(async move {
            let w = history(seed, &t, sea, cache.as_deref(), |_, _, _| {});
            let greened = green.then(|| {
                let (g, f, _, _) = ecosystem::greening::greened(&w.ground, &t, seed, HILLS_SOURCE, None, cache.as_deref(), |_, _| {});
                (g, f)
            });
            Ok((w, greened, t))
        }));
        return;
    }
    info!("living: tuning reloaded");
    living.note = Some(("tuning reloaded".into(), 4.0));
    living.tuning = new;
    *living.looks.write().unwrap() = living.tuning.clone();
    {
        let t = living.tuning.clone();
        let mut g = living.ground.write().unwrap();
        ecosystem::light::light(&mut g, &t);
    }
    set_colors(&living.tuning, &mut palette);
    // New colors and plant looks show on chunks as they are remeshed.
    living.redraw_all(&terrain);
    living.water_dirty = true;
    living.overlay_dirty = true;
}

/// Swap in a reshaped world when its rerun is done.
fn finish_rebuild(mut living: ResMut<LivingWorld>, terrain: Res<Terrain>) {
    let Some(task) = &mut living.rebuilding else { return };
    let Some(result) = block_on(poll_once(task)) else { return };
    living.rebuilding = None;
    let (mut w, greened, t) = match result {
        Ok(r) => r,
        Err(e) => {
            living.note = Some((e, 8.0));
            return;
        }
    };
    // Wait for a Season in flight, then replace everything.
    if let Some(task) = living.stepping.take() {
        let (p, _, _, _) = block_on(task);
        living.present = Some(p);
    }
    let (seed, epoch) = (living.seed, living.epoch);
    let mut ground = if epoch >= Epoch::Shaping { w.ground } else { std::mem::replace(&mut w.landform, Ground::new(&t, w.ground.sea_level)) };
    if let Some((g, mut f)) = greened
        && let Some(flora) = &living.flora
    {
        ground = g;
        f.evolve = false;
        *flora.write().unwrap() = f;
    }
    let present = if epoch >= Epoch::Shaping { Some(Present::new(&mut ground, &t, seed)) } else {
        ecosystem::epochs::derive(&mut ground, &t, seed);
        None
    };
    *living.ground.write().unwrap() = ground;
    living.present = present;
    living.seasons = 0;
    living.landform = if epoch >= Epoch::Shaping { w.landform } else { living.ground.read().unwrap().clone() };
    living.scales = Scales::for_run(&living.landform, &t);
    *living.looks.write().unwrap() = t.clone();
    living.tuning = t;
    living.note = Some((format!("world reshaped ({})", if w.reused { "from a Snapshot" } else { "new Shaping" }), 6.0));
    living.redraw_all(&terrain);
    living.water_dirty = true;
    living.overlay_dirty = true;
}

/// Run the Present's Seasons on a worker, `speed` per second.
fn run_present(time: Res<Time>, mut living: ResMut<LivingWorld>) {
    if let Some(task) = &mut living.stepping {
        let Some((present, changed, new_year, regions)) = block_on(poll_once(task)) else { return };
        living.stepping = None;
        living.present = Some(present);
        living.seasons += 1;
        living.changed_columns.extend(changed);
        if !regions.is_empty() {
            living.stale.lock().unwrap().extend(regions.iter().copied());
            living.changed_regions.extend(regions);
        }
        if new_year {
            living.water_dirty = true;
            living.overlay_dirty |= living.overlay.is_some_and(|o| matches!(o, Overlay::Flora(_) | Overlay::Ground(Field::Moisture | Field::Water | Field::Flow | Field::Relief | Field::Shade)));
        }
    }
    if living.paused || living.present.is_none() || living.rebuilding.is_some() {
        return;
    }
    living.owed = (living.owed + time.delta_secs() * living.speed).min(4.0);
    if living.owed < 1.0 {
        return;
    }
    living.owed -= 1.0;
    let (mut present, ground, flora, tuning) = (living.present.take().unwrap(), living.ground.clone(), living.flora.clone(), living.tuning.clone());
    living.stepping = Some(AsyncComputeTaskPool::get().spawn(async move {
        let mut g = ground.write().unwrap();
        let changed = present.step(&mut g, &tuning);
        let new_year = present.season.is_multiple_of(ecosystem::epochs::SEASONS_PER_YEAR);
        // A Year of plants after the Season that ends it (epochs R6: no
        // Mutation in the Present), and the tree regions whose drawing moved.
        let mut regions = Vec::new();
        if new_year && let Some(flora) = flora {
            let mut f = flora.write().unwrap();
            let (r0, side, before) = drawn_hashes(&g, &f, &tuning);
            f.year(&mut g, &tuning);
            let (_, _, after) = drawn_hashes(&g, &f, &tuning);
            regions = (0..before.len()).filter(|&k| before[k] != after[k]).map(|k| r0 + IVec2::new((k % side) as i32, (k / side) as i32)).collect();
        }
        (present, changed, new_year, regions)
    }));
}

/// Regenerate chunks whose top Layer changed, `remesh_budget` chunk
/// columns a frame (Ground R21).
fn remesh(mut living: ResMut<LivingWorld>, mut terrain: ResMut<Terrain>) {
    living.queue_loaded(&terrain);
    if living.remesh.is_empty() {
        return;
    }
    for _ in 0..living.tuning.present.remesh_budget.max(1) {
        let Some((cx, cz)) = living.remesh.pop_front() else { break };
        living.queued.remove(&(cx, cz));
        let ys: Vec<i32> = terrain.chunks.keys().filter(|c| c.x == cx && c.z == cz).map(|c| c.y).collect();
        for y in ys {
            terrain.refresh(IVec3::new(cx, y, cz));
        }
    }
}

/// Every Column's drawn water surface, or NaN for none: a Lake's level
/// over the whole of its basin (the shallow rim too, down to the shore),
/// a channel's bed plus `river_depth`. Nothing within `edge` m of the
/// map's edge, where the ground blends into `Hills` and no longer matches
/// the Columns (the Sea is the game's sea plane).
fn water_surfaces(g: &Ground, depth: f32, edge: f32) -> (Vec<f32>, Vec<bool>) {
    let len = g.len();
    let mut s = vec![f32::NAN; len];
    // Lakes, spread through the shallow pooled water at the same level.
    let pooled = |i: usize| g.height[i] >= g.sea_level && g.level[i] - g.height[i] > 1e-3;
    let mut queue: Vec<usize> = (0..len).filter(|&i| g.water_kind[i] == WaterKind::Lake).collect();
    for &i in &queue {
        s[i] = g.level[i];
    }
    while let Some(i) = queue.pop() {
        for (nb, _) in g.neighbours(i) {
            if s[nb].is_nan() && pooled(nb) && (g.level[nb] - g.level[i]).abs() < 1e-3 {
                s[nb] = g.level[nb];
                queue.push(nb);
            }
        }
    }
    let lake: Vec<bool> = s.iter().map(|v| !v.is_nan()).collect();
    for i in 0..len {
        if s[i].is_nan() && matches!(g.water_kind[i], WaterKind::Stream | WaterKind::River) {
            s[i] = g.height[i] + depth;
        }
    }
    let (lo, hi) = g.extent();
    for (i, v) in s.iter_mut().enumerate() {
        let (x, z) = g.world(i);
        if (x - lo).min(hi - x).min(z - lo).min(hi - z) < edge {
            *v = f32::NAN;
        }
    }
    (s, lake)
}

/// A tile's water: a hash of what it would draw (to skip unchanged tiles).
fn water_hash(g: &Ground, surface: &[f32], tx: usize, tz: usize) -> u64 {
    let mut h = ecosystem::tuning::Fnv::new();
    // One Column past the tile: its rim is drawn from its neighbours.
    for z in (tz * TILE).saturating_sub(1)..((tz + 1) * TILE + 1).min(g.n) {
        for x in (tx * TILE).saturating_sub(1)..((tx + 1) * TILE + 1).min(g.n) {
            h.write(&surface[g.index(x, z)].to_bits().to_le_bytes());
        }
    }
    h.finish()
}

/// A tile's water mesh: a quad on every wet Column and on every dry one
/// beside it (its rim). Each corner sits at the mean surface of the wet
/// Columns around it, so a Lake is flat to its edge and a channel slopes
/// down its bed; the rim runs under the rising shore, so the water meets
/// the ground wherever it actually does instead of stopping a Column short.
/// A channel's water stays within `depth` of the ground at each corner, and
/// its rim dips under the ground away from it, so water running across a
/// slope never hangs out over the downhill side.
fn water_mesh(g: &Ground, surface: &[f32], lake: &[bool], depth: f32, tx: usize, tz: usize) -> Option<Mesh> {
    let n = g.n as isize;
    let (x0, z0) = (tx * TILE, tz * TILE);
    let (x1, z1) = (((tx + 1) * TILE).min(g.n), ((tz + 1) * TILE).min(g.n));
    let half = g.cell * 0.5;
    let at = |x: isize, z: isize| -> f32 { if x < 0 || z < 0 || x >= n || z >= n { f32::NAN } else { surface[(x + z * n) as usize] } };
    let mean = |cells: &mut dyn Iterator<Item = (isize, isize)>| -> Option<f32> {
        let (mut sum, mut k) = (0.0, 0);
        for (x, z) in cells {
            let v = at(x, z);
            if !v.is_nan() {
                sum += v;
                k += 1;
            }
        }
        (k > 0).then(|| sum / k as f32)
    };
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for z in z0..z1 {
        for x in x0..x1 {
            let (xi, zi) = (x as isize, z as isize);
            let around = || (-1..=1).flat_map(move |dz| (-1..=1).map(move |dx| (xi + dx, zi + dz)));
            // A dry Column is drawn at its wet neighbours' surface.
            let Some(own) = mean(&mut around()) else { continue };
            let own = if at(xi, zi).is_nan() { own } else { at(xi, zi) };
            let (wx, wz) = g.world(g.index(x, z));
            let base = positions.len() as u32;
            for (dx, dz) in [(-1isize, -1isize), (1, -1), (1, 1), (-1, 1)] {
                let four = [(xi, zi), (xi + dx, zi), (xi, zi + dz), (xi + dx, zi + dz)];
                let inside = |&(x, z): &(isize, isize)| x >= 0 && z >= 0 && x < n && z < n;
                // The ground at this corner (the generator's bilinear surface).
                let (gs, gk) = four.iter().filter(|c| inside(c)).fold((0.0, 0), |(s, k), &(x, z)| (s + g.height[(x + z * n) as usize], k + 1));
                let ground = gs / gk.max(1) as f32;
                let by_lake = four.iter().any(|c| inside(c) && lake[(c.0 + c.1 * n) as usize] && !at(c.0, c.1).is_nan());
                let y = match mean(&mut four.into_iter()) {
                    Some(y) if by_lake => y,
                    Some(y) => y.min(ground + depth),
                    None => own.min(ground - 0.05),
                };
                positions.push([wx + dx as f32 * half, y, wz + dz as f32 * half]);
            }
            indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }
    if positions.is_empty() {
        return None;
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_indices(Indices::U32(indices));
    Some(mesh)
}

/// Rivers, Streams and Lakes as water surfaces at their own heights,
/// in tiles rebuilt when their water changes.
fn draw_water(mut commands: Commands, mut living: ResMut<LivingWorld>, assets: Res<LivingAssets>, mut meshes: ResMut<Assets<Mesh>>) {
    if !living.water_dirty {
        return;
    }
    living.water_dirty = false;
    let p = &living.tuning.present;
    let (depth, edge) = (p.river_depth, p.edge_blend);
    let ground = living.ground.clone();
    let g = ground.read().unwrap();
    let (surface, lake) = water_surfaces(&g, depth, edge);
    let tiles = g.n.div_ceil(TILE);
    for tz in 0..tiles {
        for tx in 0..tiles {
            let hash = water_hash(&g, &surface, tx, tz);
            if living.water_tiles.get(&(tx, tz)).is_some_and(|(_, h)| *h == hash) {
                continue;
            }
            if let Some((e, _)) = living.water_tiles.remove(&(tx, tz)) {
                commands.entity(e).despawn();
            }
            if let Some(mesh) = water_mesh(&g, &surface, &lake, depth, tx, tz) {
                let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(assets.water.clone()), Transform::default(), bevy::light::NotShadowCaster, tile_bounds(&g, tx, tz), Visibility::Hidden)).id();
                living.water_tiles.insert((tx, tz), (e, hash));
            }
        }
    }
}

/// The overlay: the chosen field's map draped over the Living map.
fn draw_overlay(mut commands: Commands, mut living: ResMut<LivingWorld>, assets: Res<LivingAssets>, mut meshes: ResMut<Assets<Mesh>>) {
    if !living.overlay_dirty {
        return;
    }
    living.overlay_dirty = false;
    for e in std::mem::take(&mut living.overlay_tiles) {
        commands.entity(e).despawn();
    }
    let Some(field) = living.overlay else { return };
    let ground = living.ground.clone();
    let g = ground.read().unwrap();
    let flora_arc = living.flora.clone();
    let flora = flora_arc.as_ref().map(|f| f.read().unwrap());
    let tiles = g.n.div_ceil(TILE);
    let mut spawned = Vec::new();
    for tz in 0..tiles {
        for tx in 0..tiles {
            let (x0, z0) = (tx * TILE, tz * TILE);
            let (x1, z1) = (((tx + 1) * TILE + 1).min(g.n), ((tz + 1) * TILE + 1).min(g.n));
            let w = x1 - x0;
            let mut positions = Vec::with_capacity(w * (z1 - z0));
            let mut colors = Vec::with_capacity(w * (z1 - z0));
            for z in z0..z1 {
                for x in x0..x1 {
                    let i = g.index(x, z);
                    let (wx, wz) = g.world(i);
                    let top = g.height[i].max(if matches!(g.water_kind[i], WaterKind::Lake | WaterKind::Sea) { g.level[i] } else { f32::MIN });
                    positions.push([wx, top + DRAPE, wz]);
                    let c = match (field, &flora) {
                        (Overlay::Ground(f), _) => ecosystem::maps::color(&g, f, i, &living.scales),
                        (Overlay::Flora(f), Some(fl)) => ecosystem::maps::flora_color(&g, fl, f, i),
                        (Overlay::Flora(_), None) => [128, 128, 128],
                    };
                    colors.push(Color::srgba_u8(c[0], c[1], c[2], 150).to_linear().to_f32_array());
                }
            }
            let mut indices = Vec::new();
            for z in 0..(z1 - z0 - 1) {
                for x in 0..(w - 1) {
                    let a = (x + z * w) as u32;
                    let (b, c, d) = (a + 1, a + w as u32, a + w as u32 + 1);
                    indices.extend_from_slice(&[a, c, b, b, c, d]);
                }
            }
            let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
            let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
            mesh.insert_indices(Indices::U32(indices));
            spawned.push(commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(assets.overlay.clone()), Transform::default(), bevy::light::NotShadowCaster, tile_bounds(&g, tx, tz), Visibility::Hidden)).id());
        }
    }
    living.overlay_tiles = spawned;
}

impl LivingWorld {
    /// Show `field` draped over the map (or nothing).
    pub fn set_overlay(&mut self, field: Option<Overlay>) {
        self.overlay = field;
        self.overlay_dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn living_updates_reach_fine_chunks_and_both_sides_of_a_boundary() {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 256.0;
        let g = Ground::new(&t, 0.0);
        let mut columns = HashSet::default();
        let mut regions = HashSet::default();
        columns.insert(g.column_at(0.0, 0.0).unwrap());
        for span in [8.0, 2.0, 1.0, 0.5] {
            for x in [-span, 0.0] {
                for z in [-span, 0.0] {
                    assert!(needs_refresh(&g, Vec2::new(x, z), span, &columns, &regions));
                }
            }
            assert!(!needs_refresh(&g, Vec2::splat(8.0), span, &columns, &regions));
        }
        columns.clear();
        regions.insert(IVec2::new(-1, 0));
        for x in 0..8 {
            for z in 0..8 {
                assert!(needs_refresh(&g, Vec2::new(x as f32, z as f32), 1.0, &columns, &regions));
            }
        }
        assert!(!needs_refresh(&g, Vec2::splat(15.0), 1.0, &columns, &regions));
    }

    fn small_world(seed: u32) -> (Tuning, ecosystem::World) {
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 256.0;
        t.shaping.shaping_years_max = 200.0;
        let w = history(seed, &t, 1.2, None, |_, _, _| {});
        (t, w)
    }

    #[test]
    fn a_pit_dug_in_a_lowland_shows_topsoil_over_subsoil_over_bedrock() {
        let (t, w) = small_world(7);
        let g = &w.ground;
        // A dry, gentle lowland Column with its starting soil.
        let c = (0..g.len())
            .filter(|&c| g.water_kind[c] == ecosystem::WaterKind::None && !g.is_edge(c) && g.height[c] > g.sea_level + 3.0 && g.slope(c) < 0.1)
            .filter(|&c| g.stack[c].top() == Kind::Topsoil && g.stack[c].amount(Kind::Subsoil) > 0.3)
            .min_by(|&a, &b| g.height[a].total_cmp(&g.height[b]))
            .expect("a lowland Column with soil");
        let (x, z) = g.world(c);
        let soil = g.soil_depth(c);
        let ground = Arc::new(RwLock::new(w.ground));
        let living = Living::new(7, ground, t.present.edge_blend);
        let seen = living.dig(x, z, soil + 1.0, 0.25);
        assert_eq!(seen, vec![mat::SOIL, mat::SUBSOIL, mat::STONE], "layers down a pit at ({x}, {z})");
    }

    #[test]
    fn every_stream_and_river_runs_downhill_with_no_pits_along_it() {
        // A small map holds only small streams: count those too.
        let mut t = Tuning::shipped();
        t.landform.living_map_size = 256.0;
        t.shaping.shaping_years_max = 200.0;
        t.shaping.stream_threshold = 200.0;
        let w = history(7, &t, 1.2, None, |_, _, _| {});
        let g = &w.ground;
        let r = ecosystem::water::Routing::new(g);
        let channels: Vec<usize> = (0..g.len()).filter(|&c| g.flow[c] >= t.shaping.stream_threshold && g.height[c] >= g.sea_level).collect();
        assert!(channels.len() > 50, "only {} channel Columns", channels.len());
        let pits = channels.iter().filter(|&&c| r.level[c] - g.height[c] > 1e-3).count();
        assert_eq!(pits, 0, "{pits} of {} channel Columns lie in pits", channels.len());
    }

    #[test]
    fn the_living_map_blends_into_hills_at_its_edge() {
        let (t, w) = small_world(3);
        let ground = Arc::new(RwLock::new(w.ground));
        let living = Living::new(3, ground, t.present.edge_blend);
        let hills = Hills::new(3);
        let (x, z) = (128.0 + 5.0, 10.0);
        assert_eq!(living.height(x, z), hills.height(x, z));
        let (x, z) = (128.0 - 0.5, 10.0);
        assert!((living.height(x, z) - hills.height(x, z)).abs() < 0.2);
    }

    #[test]
    fn a_plant_is_drawn_in_steps_of_height_and_a_seedling_not_at_all() {
        let t = Tuning::shipped();
        let mut p = ecosystem::flora::Plant { id: 1, form: PlantForm::Tree, col: 0, species: 0, dials: [0.5; ecosystem::genome::PLANT_DIALS], age: 5.0, height: 0.5, hard: 0, vigor: 1.0, factors: [1.0; 4], grazed: 0.0 };
        assert!(look_of(&p, &t).is_none(), "a seedling under seedling_height isn't drawn");
        let max = traits(t.greening.form(PlantForm::Tree), &p.dials, &t).max_height;
        let mut drawn = Vec::new();
        for k in 0..=40 {
            p.height = t.greening.flora.seedling_height + (max - t.greening.flora.seedling_height) * k as f32 / 40.0;
            let look = look_of(&p, &t).unwrap();
            assert_eq!(look.archetype, trees::Archetype::Tree);
            if drawn.last() != Some(&look.height) {
                drawn.push(look.height);
            }
        }
        assert_eq!(drawn.len() as u32, t.present.drawn_sizes, "{drawn:?}");
        assert!((drawn.last().unwrap() - max).abs() < 1e-3);
        assert_eq!(look_of(&p, &t).unwrap().fruits, 0, "too young to bear fruit");
        p.age = 500.0;
        assert!(look_of(&p, &t).unwrap().fruits > 0, "a mature crown bears fruit");
    }

    #[test]
    fn plants_that_differ_in_hue_or_bloom_get_different_materials() {
        let t = Tuning::shipped();
        let mut d = [0.5; ecosystem::genome::PLANT_DIALS];
        let a = look_for(PlantForm::Bush, &d, 2.0, 0, &t);
        d[Dial::Hue as usize] = 0.9;
        d[Dial::Bloom as usize] = 0.1;
        let b = look_for(PlantForm::Bush, &d, 2.0, 0, &t);
        assert_ne!(a.leaves, b.leaves);
        assert_ne!(a.bloom, b.bloom);
        assert!(mat::is_foliage(a.leaves) && mat::is_bloom(b.bloom));
    }

    #[test]
    fn every_plant_material_gets_its_own_colour_from_the_tuning() {
        let t = Tuning::shipped();
        let mut palette = Palette::default();
        set_colors(&t, &mut palette);
        let leaf = |h, s| palette.looks[mat::plant_leaf(h, s) as usize].top;
        assert_ne!(leaf(0, 0), leaf(15, 0), "hues differ");
        assert_ne!(leaf(5, 0), leaf(5, 3), "wax shades differ");
        assert_ne!(palette.looks[mat::PLANT_BLOOM as usize].top, palette.looks[mat::PLANT_BLOOM as usize + 15].top);
    }
}
