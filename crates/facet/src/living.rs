//! The living ecosystem in the world (`docs/design/ecosystem/`): the
//! `ecosystem` crate simulates the Ground headless; this module turns its
//! Columns into voxels and draws what it holds.
//!
//! - [`Living`] is the generator (Ground R4): inside the Living map, every
//!   sample below the shaped ground height is solid, with the material of
//!   the Layer at that depth (Topsoil, Subsoil, Bedrock... in their own
//!   colors, so a dig shows them). A Layer thinner than a voxel only colors
//!   the surface sample. `Hills`' caves are carved after, as today. Outside
//!   the map it is plain `Hills`; over `edge_blend` m inside the edge the
//!   shaped ground blends back into it, so there is no seam.
//! - [`LivingPlugin`] runs the Present (Seasons of water and soil, on a
//!   worker thread), draws Rivers and Lakes as water surfaces at their own
//!   heights (tiles of Columns, rebuilt when their water changes), drapes a
//!   field overlay over the ground, regenerates chunks whose surface Layer
//!   changed (at most `remesh_budget` a frame, Ground R21), and reloads the
//!   tuning file when it changes on disk. The demo's `living_ui` holds the
//!   keys and the HUD.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};


use ecosystem::{Ground, Kind, Surface, Tuning};

use crate::field::*;
use crate::generate::{CAVE_DEPTH, Generator, Hills, MIN_ROOF, surface_material};
use crate::palette::mat;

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
    pub ground: Arc<RwLock<Ground>>,
    /// Width (m) of the band inside the map's edge where it blends into Hills.
    pub edge_blend: f32,
}

impl Living {
    pub fn new(seed: u32, ground: Arc<RwLock<Ground>>, edge_blend: f32) -> Self {
        Self { hills: Hills::new(seed), ground, edge_blend }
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
                    let k = lx + lz * SAMPLES;
                    let h = heights[k];
                    let depth = h - y;
                    let p = Vec3::new(origin.x + lx as f32 * voxel, y, origin.z + lz as f32 * voxel);
                    let mut d = self.hills.density(p, h, roof, range);
                    // A one-sample sheet can't be meshed (see `Hills`).
                    let solid = |d: f32| quantize(d / voxel) > 0;
                    if solid(d) && d < 3.0 * voxel && !solid(self.hills.density(p + Vec3::Y * voxel, h, roof, range)) && !solid(self.hills.density(p - Vec3::Y * voxel, h, roof, range)) {
                        d = -0.1 * voxel;
                    }
                    let i = sample_index(IVec3::new(lx as i32, ly as i32, lz as i32));
                    dense.density[i] = quantize(d / voxel);
                    dense.material[i] = match columns[k] {
                        // The surface sample shows the top Layer, however thin.
                        Some(c) if depth < voxel => material(g.stack[c].top()),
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
            return Some((h, material(g.stack[c].top())));
        }
        if h < 0.5 || self.hills.cave(Vec3::new(x, h - 0.6, z)) < 1.0 {
            return None;
        }
        Some((h, surface_material(h)))
    }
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
use ecosystem::maps::{Field, Scales};
use ecosystem::WaterKind;

use crate::palette::Palette;
use crate::terrain::{Terrain, TerrainSet};

/// Columns per side of one water or overlay tile.
const TILE: usize = 64;
/// How far above the ground the overlay is draped (m).
const DRAPE: f32 = 0.3;

/// Everything `LivingPlugin` needs, prepared before the app starts.
pub struct LivingSetup {
    pub seed: u32,
    pub sea_level: f32,
    pub tuning: Tuning,
    /// The tuning file to watch for changes.
    pub tuning_path: PathBuf,
    /// Where Shaping Snapshots are kept.
    pub cache: Option<PathBuf>,
    /// Which Epoch's result the world opens on: Landform (unshaped) or
    /// Shaping (the default; the Present then runs on it).
    pub epoch: Epoch,
    /// The Ground shared with the [`Living`] generator.
    pub ground: Arc<RwLock<Ground>>,
    /// The Landform's heights, for the height-change overlay.
    pub landform: Ground,
    pub overlay: Option<Field>,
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
    pub landform: Ground,
    pub scales: Scales,
    /// The field draped over the ground, if any.
    pub overlay: Option<Field>,
    /// Seasons per second; the clock stands still while `paused`.
    pub speed: f32,
    pub paused: bool,
    /// Seasons run in the Present so far.
    pub seasons: u64,
    /// A note for the HUD (a reload, an error), with seconds left to show it.
    pub note: Option<(String, f32)>,
    present: Option<Present>,
    stepping: Option<Task<(Present, Vec<usize>, bool)>>,
    rebuilding: Option<Task<Result<(ecosystem::World, Tuning), String>>>,
    owed: f32,
    remesh: VecDeque<(i32, i32)>,
    queued: HashSet<(i32, i32)>,
    water_dirty: bool,
    overlay_dirty: bool,
    water_tiles: HashMap<(usize, usize), (Entity, u64)>,
    overlay_tiles: Vec<Entity>,
    tuning_mtime: Option<std::time::SystemTime>,
    tuning_check: f32,
}

impl LivingWorld {
    /// Year and Season of the Present.
    pub fn when(&self) -> (u64, &'static str) {
        let s = self.seasons;
        (s / ecosystem::epochs::SEASONS_PER_YEAR, ["Spring", "Summer", "Autumn", "Winter"][(s % ecosystem::epochs::SEASONS_PER_YEAR) as usize])
    }

    /// The Column under world (x, z), described (see `stats::describe`).
    pub fn inspect(&self, x: f32, z: f32) -> Option<String> {
        let g = self.ground.read().unwrap();
        g.column_at(x, z).map(|i| ecosystem::stats::describe(&g, i))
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
                    touched.push(g.world(i));
                }
            }
        }
        for &(x, z) in &touched {
            self.queue_remesh(x, z);
        }
        self.overlay_dirty = true;
        touched.len()
    }

    fn queue_remesh(&mut self, x: f32, z: f32) {
        // Chunk columns hold 32 voxels; the remesh system finds their chunks.
        let key = (x.div_euclid(8.0) as i32, z.div_euclid(8.0) as i32);
        if self.queued.insert(key) {
            self.remesh.push_back(key);
        }
    }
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
            landform: s.landform,
            scales,
            overlay: s.overlay,
            speed: s.speed,
            paused: false,
            seasons: 0,
            note: None,
            present,
            stepping: None,
            rebuilding: None,
            owed: 0.0,
            remesh: VecDeque::new(),
            queued: HashSet::default(),
            water_dirty: true,
            overlay_dirty: true,
            water_tiles: HashMap::default(),
            overlay_tiles: Vec::new(),
            tuning_mtime: mtime,
            tuning_check: 0.0,
        })
        .init_resource::<LivingAssets>()
        .add_systems(Startup, apply_colors)
        .add_systems(Update, (reload_tuning, finish_rebuild, run_present, remesh, draw_water, draw_overlay).chain().after(TerrainSet));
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
    let c = &living.tuning.present.colors;
    for (m, (top, side)) in [(mat::SUBSOIL, c.subsoil), (mat::HUMUS, c.humus), (mat::LITTER, c.litter), (mat::GRAVEL, c.gravel)] {
        if let Some(look) = palette.looks.get_mut(m as usize) {
            look.top = rgb(top);
            look.side = rgb(side);
        }
    }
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
    let reshape = new.key(Through::Shaping) != living.tuning.key(Through::Shaping);
    if reshape {
        info!("living: Landform or Shaping tuning changed; rerunning the World history");
        living.note = Some(("tuning changed: reshaping the world...".into(), 600.0));
        let (seed, sea, cache, t) = (living.seed, living.sea_level, living.cache.clone(), new.clone());
        living.rebuilding = Some(AsyncComputeTaskPool::get().spawn(async move {
            let w = history(seed, &t, sea, cache.as_deref(), |_, _, _| {});
            Ok((w, t))
        }));
        return;
    }
    info!("living: tuning reloaded");
    living.note = Some(("tuning reloaded".into(), 4.0));
    living.tuning = new;
    {
        let t = living.tuning.clone();
        let mut g = living.ground.write().unwrap();
        ecosystem::light::light(&mut g, &t);
    }
    let c = &living.tuning.present.colors;
    for (m, (top, side)) in [(mat::SUBSOIL, c.subsoil), (mat::HUMUS, c.humus), (mat::LITTER, c.litter), (mat::GRAVEL, c.gravel)] {
        if let Some(look) = palette.looks.get_mut(m as usize) {
            look.top = rgb(top);
            look.side = rgb(side);
        }
    }
    // New colors show on chunks as they are remeshed.
    let voxel = terrain.voxel_size();
    let columns: HashSet<(i32, i32)> = terrain.chunks.keys().map(|c| (c.x, c.z)).collect();
    for (x, z) in columns {
        let w = CHUNK as f32 * voxel;
        living.queue_remesh(x as f32 * w + 1.0, z as f32 * w + 1.0);
    }
    living.water_dirty = true;
    living.overlay_dirty = true;
}

/// Swap in a reshaped world when its rerun is done.
fn finish_rebuild(mut living: ResMut<LivingWorld>, terrain: Res<Terrain>) {
    let Some(task) = &mut living.rebuilding else { return };
    let Some(result) = block_on(poll_once(task)) else { return };
    living.rebuilding = None;
    let (mut w, t) = match result {
        Ok(r) => r,
        Err(e) => {
            living.note = Some((e, 8.0));
            return;
        }
    };
    // Wait for a Season in flight, then replace everything.
    if let Some(task) = living.stepping.take() {
        let (p, _, _) = block_on(task);
        living.present = Some(p);
    }
    let (seed, epoch) = (living.seed, living.epoch);
    let mut ground = if epoch >= Epoch::Shaping { w.ground } else { std::mem::replace(&mut w.landform, Ground::new(&t, w.ground.sea_level)) };
    let present = if epoch >= Epoch::Shaping { Some(Present::new(&mut ground, &t, seed)) } else {
        ecosystem::epochs::derive(&mut ground, &t, seed);
        None
    };
    *living.ground.write().unwrap() = ground;
    living.present = present;
    living.seasons = 0;
    living.landform = if epoch >= Epoch::Shaping { w.landform } else { living.ground.read().unwrap().clone() };
    living.scales = Scales::for_run(&living.landform, &t);
    living.tuning = t;
    living.note = Some((format!("world reshaped ({})", if w.reused { "from a Snapshot" } else { "new Shaping" }), 6.0));
    let voxel = terrain.voxel_size();
    let columns: HashSet<(i32, i32)> = terrain.chunks.keys().map(|c| (c.x, c.z)).collect();
    for (x, z) in columns {
        let s = CHUNK as f32 * voxel;
        living.queue_remesh(x as f32 * s + 1.0, z as f32 * s + 1.0);
    }
    living.water_dirty = true;
    living.overlay_dirty = true;
}

/// Run the Present's Seasons on a worker, `speed` per second.
fn run_present(time: Res<Time>, mut living: ResMut<LivingWorld>) {
    if let Some(task) = &mut living.stepping {
        let Some((present, changed, new_year)) = block_on(poll_once(task)) else { return };
        living.stepping = None;
        living.present = Some(present);
        living.seasons += 1;
        let cols: Vec<(f32, f32)> = {
            let g = living.ground.read().unwrap();
            changed.iter().map(|&c| g.world(c)).collect()
        };
        for (x, z) in cols {
            living.queue_remesh(x, z);
        }
        if new_year {
            living.water_dirty = true;
            living.overlay_dirty |= living.overlay.is_some_and(|f| matches!(f, Field::Moisture | Field::Water | Field::Flow | Field::Relief));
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
    let (mut present, ground, tuning) = (living.present.take().unwrap(), living.ground.clone(), living.tuning.clone());
    living.stepping = Some(AsyncComputeTaskPool::get().spawn(async move {
        let mut g = ground.write().unwrap();
        let changed = present.step(&mut g, &tuning);
        let new_year = present.season.is_multiple_of(ecosystem::epochs::SEASONS_PER_YEAR);
        (present, changed, new_year)
    }));
}

/// Regenerate chunks whose top Layer changed, `remesh_budget` chunk
/// columns a frame (Ground R21).
fn remesh(mut living: ResMut<LivingWorld>, mut terrain: ResMut<Terrain>) {
    if living.remesh.is_empty() {
        return;
    }
    let voxel = terrain.voxel_size();
    let span = CHUNK as f32 * voxel;
    for _ in 0..living.tuning.present.remesh_budget.max(1) {
        let Some((kx, kz)) = living.remesh.pop_front() else { break };
        living.queued.remove(&(kx, kz));
        let (x, z) = (kx as f32 * 8.0 + 4.0, kz as f32 * 8.0 + 4.0);
        let (cx, cz) = ((x / span).floor() as i32, (z / span).floor() as i32);
        let ys: Vec<i32> = terrain.chunks.keys().filter(|c| c.x == cx && c.z == cz).map(|c| c.y).collect();
        for y in ys {
            terrain.refresh(IVec3::new(cx, y, cz));
        }
    }
}

/// A tile's water: a hash of what it would draw (to skip unchanged tiles).
fn water_hash(g: &Ground, tx: usize, tz: usize, depth: f32) -> u64 {
    let mut h = ecosystem::tuning::Fnv::new();
    for z in tz * TILE..((tz + 1) * TILE).min(g.n) {
        for x in tx * TILE..((tx + 1) * TILE).min(g.n) {
            let i = g.index(x, z);
            h.write(&[g.water_kind[i] as u8]);
            if matches!(g.water_kind[i], WaterKind::Stream | WaterKind::River | WaterKind::Lake) {
                h.write(&g.level[i].to_bits().to_le_bytes());
            }
        }
    }
    h.write(&depth.to_bits().to_le_bytes());
    h.finish()
}

/// The water surface of a wet Column: a Lake's level, or a channel's bed
/// plus `river_depth` (the Sea is the game's sea plane).
fn surface_of(g: &Ground, i: usize, depth: f32) -> Option<f32> {
    match g.water_kind[i] {
        WaterKind::Lake => Some(g.level[i]),
        WaterKind::Stream | WaterKind::River => Some(g.height[i] + depth),
        _ => None,
    }
}

fn water_mesh(g: &Ground, tx: usize, tz: usize, depth: f32) -> Option<Mesh> {
    let (x0, z0) = (tx * TILE, tz * TILE);
    let (x1, z1) = (((tx + 1) * TILE).min(g.n), ((tz + 1) * TILE).min(g.n));
    let half = g.cell * 0.5;
    // A corner between four Columns sits at the mean surface of the wet ones.
    let corner = |x: usize, z: usize, dx: isize, dz: isize| -> f32 {
        let (mut sum, mut k) = (0.0, 0);
        for (ox, oz) in [(0, 0), (dx, 0), (0, dz), (dx, dz)] {
            let (nx, nz) = (x as isize + ox, z as isize + oz);
            if nx < 0 || nz < 0 || nx >= g.n as isize || nz >= g.n as isize {
                continue;
            }
            if let Some(s) = surface_of(g, nx as usize + nz as usize * g.n, depth) {
                sum += s;
                k += 1;
            }
        }
        sum / k.max(1) as f32
    };
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for z in z0..z1 {
        for x in x0..x1 {
            let i = g.index(x, z);
            if surface_of(g, i, depth).is_none() {
                continue;
            }
            let (wx, wz) = g.world(i);
            let base = positions.len() as u32;
            for (dx, dz) in [(-1isize, -1isize), (1, -1), (1, 1), (-1, 1)] {
                positions.push([wx + dx as f32 * half, corner(x, z, dx, dz), wz + dz as f32 * half]);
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
    let depth = living.tuning.present.river_depth;
    let ground = living.ground.clone();
    let g = ground.read().unwrap();
    let tiles = g.n.div_ceil(TILE);
    for tz in 0..tiles {
        for tx in 0..tiles {
            let hash = water_hash(&g, tx, tz, depth);
            if living.water_tiles.get(&(tx, tz)).is_some_and(|(_, h)| *h == hash) {
                continue;
            }
            if let Some((e, _)) = living.water_tiles.remove(&(tx, tz)) {
                commands.entity(e).despawn();
            }
            if let Some(mesh) = water_mesh(&g, tx, tz, depth) {
                let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(assets.water.clone()), Transform::default())).id();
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
                    let c = ecosystem::maps::color(&g, field, i, &living.scales);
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
            spawned.push(commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(assets.overlay.clone()), Transform::default())).id());
        }
    }
    living.overlay_tiles = spawned;
}

impl LivingWorld {
    /// Show `field` draped over the map (or nothing).
    pub fn set_overlay(&mut self, field: Option<Field>) {
        self.overlay = field;
        self.overlay_dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
