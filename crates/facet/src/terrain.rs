//! `Terrain` resource + the streaming/meshing pipeline.
//!
//! LEVEL OF DETAIL: chunks are laid out as an octree around the
//! `StreamAnchor` (see [`layout`]): full detail (lod 0) close by, then rings
//! of chunks that are 2x, 4x, 8x larger and sample 2x, 4x, 8x more coarsely.
//! Only lod 0 keeps editable data (`Terrain::chunks`); coarse chunks are
//! generated, overlaid with any edits beneath them, meshed and forgotten.
//!
//! Per frame, in order:
//!   1. `stream`       on anchor moves recompute the layout; start generation
//!                     (lod 0) and generate+mesh tasks (coarse), nearest first
//!   2. `finish_gen`   collect generated lod-0 chunks and mark them dirty
//!   3. `start_meshing` start a mesh task for each dirty lod-0 chunk
//!   4. `finish_mesh`  collect finished lod-0 meshes (+ collision set)
//!   5. `finish_coarse` collect finished coarse meshes
//!   6. `upload`       swap finished meshes in, nearest first, at most
//!                     `TerrainConfig::upload_budget` vertices a frame (a
//!                     dozen new chunks at once stall the GPU upload for a
//!                     frame); a remesh of a chunk already on screen (an
//!                     edit) always goes straight in
//!   7. `finish_colliders` collision-only rebuilds for chunks the player
//!                     walked close to
//!   8. `retire`       drop the previous layout's meshes once the new one is
//!                     built (so moving never opens holes)
//!
//! Generation and meshing both run on the async compute pool. A chunk's
//! `version` goes up on every change, and a finished mesh whose version is
//! stale is discarded, so fast edits never show an outdated mesh.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::PrimitiveTopology;
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};

use crate::field::*;
use crate::generate::Generator;
use crate::mesher::{ChunkMesh, MeshSettings, collision, density_at, mesh_chunk, scenery};
use crate::palette::Palette;
use crate::query::Debris;

pub type Triangles = Arc<Vec<[Vec3; 3]>>;

/// World-space surface of a separately editable field, cached until it moves or changes.
pub struct ObjectCollider {
    pub min: Vec3,
    pub max: Vec3,
    pub triangles: Vec<[Vec3; 3]>,
}

pub struct Slot {
    pub data: Arc<ChunkData>,
    pub version: u64,
    /// Edited chunks are kept forever; pristine ones regenerate on demand.
    pub edited: bool,
    /// `has_surface` as of a version: (version << 1) | answer, or `u64::MAX`.
    surface: AtomicU64,
}

impl Slot {
    fn new(data: Arc<ChunkData>, version: u64, edited: bool) -> Self {
        Self { data, version, edited, surface: AtomicU64::new(u64::MAX) }
    }

    /// Can the surface pass through it? Remembered per version: answering
    /// "no" for a solid chunk means scanning all ~36k samples, and the
    /// streaming layout asks it of every chunk each time the player crosses
    /// into a new one.
    pub fn has_surface(&self) -> bool {
        let known = self.surface.load(Ordering::Relaxed);
        if known != u64::MAX && known >> 1 == self.version {
            return known & 1 == 1;
        }
        let surface = self.data.has_surface();
        self.surface.store(self.version << 1 | surface as u64, Ordering::Relaxed);
        surface
    }
}

#[derive(Resource)]
pub struct Terrain {
    pub chunks: HashMap<IVec3, Slot>,
    pub colliders: HashMap<IVec3, Triangles>,
    /// Managed by the owners of independent meshes, outside chunk streaming.
    pub object_colliders: HashMap<Entity, ObjectCollider>,
    /// Pieces that came loose (see `query`), waiting for their effects.
    pub debris: Vec<Debris>,
    /// Material just cut away by a carve (a slash, a dig), for effects.
    pub carved: Vec<Debris>,
    /// Who is carving right now: stamped on the `carved` and `debris` that
    /// sculpts make (so it can be gathered, see `inventory`). `Combat::step`
    /// sets it to its owner for the length of the step.
    pub sculptor: Option<Entity>,
    /// Samples the last sculpt made solid (what a build used up).
    pub filled: usize,
    /// How much of a tough material's resistance the current carve cuts
    /// through (0 bare hands .. 1 all of it; see `mat::give`). Set by
    /// `Combat::step` from the weapon, like `sculptor`.
    pub bite: f32,
    /// No edits at all: every `sculpt` is refused (returns false). Settlement
    /// mode locks the terrain because its saves don't hold terrain edits.
    pub locked: bool,
    pub settings: MeshSettings,
    pub(crate) generator: Arc<dyn Generator>,
    pub(crate) dirty: HashSet<IVec3>,
    pub(crate) next_version: u64,
    next_stone: StoneId,
}

impl Terrain {
    pub fn new(generator: Arc<dyn Generator>, settings: MeshSettings) -> Self {
        Self {
            chunks: HashMap::default(),
            colliders: HashMap::default(),
            object_colliders: HashMap::default(),
            debris: Vec::new(),
            carved: Vec::new(),
            sculptor: None,
            filled: 0,
            bite: 0.0,
            locked: false,
            settings,
            generator,
            dirty: HashSet::default(),
            next_version: 1,
            next_stone: 1,
        }
    }

    pub fn voxel_size(&self) -> f32 {
        self.settings.voxel_size
    }

    /// The chunk containing a world-space point.
    pub fn chunk_at(&self, world: Vec3) -> IVec3 {
        chunk_of((world / self.voxel_size()).floor().as_ivec3())
    }

    /// Original surface supplied by the generator, before any edits.
    /// Use as a search hint only. Gameplay queries still read the chunks.
    pub fn generated_ground(&self, x: f32, z: f32) -> Option<(f32, MaterialId)> {
        self.generator.ground(x, z)
    }

    /// A global sample, if its chunk is loaded.
    pub fn sample(&self, g: IVec3) -> Option<(i8, MaterialId)> {
        let c = chunk_of(g);
        self.chunks.get(&c).map(|s| s.data.get(g - chunk_origin(c)))
    }

    /// The stone a global sample belongs to, if its chunk is loaded.
    pub fn stone(&self, g: IVec3) -> Option<StoneId> {
        let c = chunk_of(g);
        self.chunks.get(&c).map(|s| s.data.stone(g - chunk_origin(c)))
    }

    /// A fresh id for a newly placed stone.
    pub(crate) fn new_stone(&mut self) -> StoneId {
        let id = self.next_stone;
        self.next_stone = self.next_stone.checked_add(1).unwrap_or(1);
        id
    }

    /// Write a global sample into every chunk that stores a copy of it
    /// (up to 8 at chunk corners). Missing chunks are skipped; callers check
    /// [`Terrain::is_loaded`] first if that matters.
    pub fn set_sample(&mut self, g: IVec3, density: i8, material: MaterialId) {
        self.edit_copies(g, |data, l| {
            if data.get(l) == (density, material) {
                return false;
            }
            Arc::make_mut(data).set(l, density, material);
            true
        });
    }

    /// Like [`Terrain::set_sample`], for the stone a sample belongs to.
    pub fn set_stone(&mut self, g: IVec3, stone: StoneId) {
        self.edit_copies(g, |data, l| {
            if data.stone(l) == stone {
                return false;
            }
            Arc::make_mut(data).set_stone(l, stone);
            true
        });
    }

    /// Run `edit` on every loaded copy of global sample `g`; copies it
    /// reports as changed get a new version and are queued for remeshing.
    fn edit_copies(&mut self, g: IVec3, mut edit: impl FnMut(&mut Arc<ChunkData>, IVec3) -> bool) {
        let home = chunk_of(g);
        let local = g - chunk_origin(home);
        for dz in 0..=1 {
            for dy in 0..=1 {
                for dx in 0..=1 {
                    // A sample at local 0 on an axis is also the last sample
                    // (local CHUNK) of the neighbour below on that axis.
                    if (dx == 1 && local.x != 0) || (dy == 1 && local.y != 0) || (dz == 1 && local.z != 0) {
                        continue;
                    }
                    let c = home - IVec3::new(dx, dy, dz);
                    let Some(slot) = self.chunks.get_mut(&c) else { continue };
                    if edit(&mut slot.data, g - chunk_origin(c)) {
                        slot.edited = true;
                        slot.version = self.next_version;
                        self.next_version += 1;
                        self.dirty.insert(c);
                    }
                }
            }
        }
    }

    /// Are all chunks touching this sample-space box loaded?
    pub fn is_loaded(&self, min: IVec3, max: IVec3) -> bool {
        let (c0, c1) = (chunk_of(min - IVec3::ONE), chunk_of(max));
        for y in c0.y..=c1.y {
            for z in c0.z..=c1.z {
                for x in c0.x..=c1.x {
                    if !self.chunks.contains_key(&IVec3::new(x, y, z)) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Generate (if needed) and mesh a chunk on this thread, bypassing the
    /// task pipeline. For tests, tools and loading screens; it doesn't spawn
    /// a render entity, only updates data and collision.
    pub fn load_now(&mut self, c: IVec3, palette: &Palette) {
        if !self.chunks.contains_key(&c) {
            let data = self.generator.generate(c, self.settings.voxel_size);
            self.insert_generated(c, data);
        }
        self.remesh_now(c, palette);
    }

    /// Rebuild a loaded chunk's collision triangles on this thread.
    pub fn remesh_now(&mut self, c: IVec3, _palette: &Palette) {
        let Some(slot) = self.chunks.get(&c) else { return };
        let triangles = collision(&slot.data, c, self.settings);
        self.dirty.remove(&c);
        if triangles.is_empty() {
            self.colliders.remove(&c);
        } else {
            self.colliders.insert(c, Arc::new(triangles));
        }
    }

    /// Regenerate a loaded, unedited chunk from the generator (whose source
    /// changed under it, see `living`) and queue it for meshing. Edited
    /// chunks keep their edits; chunks not loaded regenerate when they load.
    pub fn refresh(&mut self, c: IVec3) {
        if self.chunks.get(&c).is_none_or(|s| s.edited) {
            return;
        }
        let data = self.generator.generate(c, self.settings.voxel_size);
        let version = self.next_version;
        self.next_version += 1;
        self.chunks.insert(c, Slot::new(Arc::new(data), version, false));
        self.dirty.insert(c);
    }

    /// Chunks changed since they were last meshed.
    pub fn dirty_chunks(&self) -> impl Iterator<Item = IVec3> + '_ {
        self.dirty.iter().copied()
    }

    fn insert_generated(&mut self, c: IVec3, data: ChunkData) {
        let version = self.next_version;
        self.next_version += 1;
        let slot = Slot::new(Arc::new(data), version, false);
        if slot.has_surface() {
            self.dirty.insert(c);
        }
        self.chunks.insert(c, slot);
    }
}

/// Chunks stream in around the entity carrying this (usually the player).
#[derive(Component, Default)]
pub struct StreamAnchor;

#[derive(Resource, Clone)]
pub struct TerrainConfig {
    /// Horizontal load radius, in meters.
    pub view_distance: f32,
    /// Vertical extent of the world, in meters.
    pub min_y: f32,
    pub max_y: f32,
    /// Chunks within this many meters (horizontally) keep collision triangles.
    pub collision_distance: f32,
    pub max_gen_tasks: usize,
    pub max_mesh_tasks: usize,
    /// Most mesh vertices uploaded in one frame for newly streamed chunks
    /// (edits always go straight in).
    pub upload_budget: usize,
    /// Coarsest level of detail (each level halves the sample density).
    pub lod_levels: u8,
    /// A chunk splits into finer ones while closer than this many of its
    /// own sizes: bigger = more full detail, more triangles.
    pub lod_split: f32,
    /// Wait each frame for the full-detail work it started (generation,
    /// meshing, collision) instead of taking results as worker threads
    /// finish them. Slower frames, but what is loaded when no longer
    /// depends on thread timing: for repeatable runs (the demo's
    /// `--headless`). Coarse chunks, which are only ever looked at, still
    /// arrive when they arrive.
    pub blocking: bool,
}

impl Default for TerrainConfig {
    fn default() -> Self {
        Self {
            view_distance: 256.0,
            min_y: -96.0,
            max_y: 160.0,
            collision_distance: 24.0,
            max_gen_tasks: 32,
            max_mesh_tasks: 32,
            upload_budget: 60_000,
            lod_levels: 3,
            lod_split: 3.0,
            blocking: false,
        }
    }
}

impl TerrainConfig {
    /// Keep the farthest cells at roughly their previous world size when
    /// refining the editable grid. One extra ring per halving prevents the
    /// whole view volume from paying for finer nearby detail.
    pub fn refine(&mut self, old_voxel: f32, voxel: f32) {
        if voxel > 0.0 && voxel < old_voxel {
            let levels = (old_voxel / voxel).log2().floor() as u8;
            self.lod_levels = self.lod_levels.saturating_add(levels).min(30);
        }
    }

    /// Collision radius in chunks for a given voxel size.
    pub fn collision_radius(&self, voxel: f32) -> i32 {
        (self.collision_distance / (CHUNK as f32 * voxel)).ceil() as i32
    }
}

/// The material every terrain chunk draws with: white, vertex colors carry
/// the palette, rough and non-reflective so facets stay matte.
#[derive(Resource)]
pub struct TerrainMaterial(pub Handle<StandardMaterial>);

/// A rendered chunk: `lod` 0 is full detail (the editable data in
/// `Terrain::chunks`); level k samples every 2^k voxels and is 2^k times
/// larger, so its `pos` is in units of that larger chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChunkKey {
    pub lod: u8,
    pub pos: IVec3,
}

#[derive(Resource, Default)]
struct Jobs {
    generating: HashMap<IVec3, Task<ChunkData>>,
    mesh: HashMap<IVec3, (u64, Task<ChunkMesh>)>,
    colliders: HashMap<IVec3, (u64, Task<Vec<[Vec3; 3]>>)>,
    /// Coarse (lod > 0) chunks: generated and meshed in one task.
    coarse: HashMap<ChunkKey, Task<ChunkMesh>>,
    entities: HashMap<ChunkKey, Entity>,
    /// The chunk layout currently wanted (from the last anchor move).
    want0: HashSet<IVec3>,
    want_coarse: HashSet<ChunkKey>,
    /// Still to start, nearest first.
    queue0: Vec<IVec3>,
    queue_coarse: Vec<ChunkKey>,
    /// Meshes from the previous layout, kept on screen until the new layout
    /// has finished building so moving never opens holes.
    retiring: Vec<Entity>,
    retiring_for: f32,
    anchor: Option<IVec3>,
    /// Finished meshes waiting for their turn to upload.
    uploads: Vec<Upload>,
}

/// A finished chunk mesh, waiting to be swapped in.
struct Upload {
    key: ChunkKey,
    /// The lod-0 data version it was meshed from (coarse: 0).
    version: u64,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
}

impl Jobs {
    fn busy(&self) -> bool {
        !(self.queue0.is_empty()
            && self.queue_coarse.is_empty()
            && self.generating.is_empty()
            && self.coarse.is_empty()
            && self.mesh.is_empty()
            && self.uploads.is_empty())
    }
}

/// A worker's result: whatever is ready now, or (`wait`) the result itself,
/// however long it takes (`TerrainConfig::blocking`).
fn take<T>(task: &mut Task<T>, wait: bool) -> Option<T> {
    if wait { Some(block_on(task)) } else { block_on(poll_once(task)) }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct TerrainSet;

pub struct TerrainPlugin {
    pub generator: Arc<dyn Generator>,
    pub settings: MeshSettings,
    pub config: TerrainConfig,
}

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Terrain::new(self.generator.clone(), self.settings))
            .insert_resource(self.config.clone())
            .init_resource::<Palette>()
            .init_resource::<Jobs>()
            .add_systems(Startup, setup_material)
            .add_systems(
                Update,
                (stream, finish_gen, start_meshing, finish_mesh, finish_coarse, upload, finish_colliders, retire)
                    .chain()
                    .in_set(TerrainSet),
            );
    }
}

fn setup_material(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    let handle = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 1.0,
        reflectance: 0.05,
        ..default()
    });
    commands.insert_resource(TerrainMaterial(handle));
}

/// Inside the square of chunk columns that keep collision triangles.
fn near(c: IVec3, center: IVec3, r: i32) -> bool {
    let d = (c - center).xz().abs();
    d.x <= r && d.y <= r
}

/// World-space size of a chunk at `lod`.
fn span(voxel: f32, lod: u8) -> f32 {
    CHUNK as f32 * voxel * (1u32 << lod) as f32
}

/// Distance from `p` to the box `[min, min + size]`.
fn box_distance(p: Vec3, min: Vec3, size: f32) -> f32 {
    (min - p).max(p - (min + size)).max(Vec3::ZERO).length()
}

/// The chunk layout around `anchor`: an octree whose cells split into 8
/// finer ones while closer than `lod_split` cell-sizes. Full detail near the
/// anchor, coarser rings farther out, tiling space with no overlaps or gaps.
pub fn layout(anchor: Vec3, voxel: f32, config: &TerrainConfig) -> Vec<ChunkKey> {
    let top = config.lod_levels;
    let root = span(voxel, top);
    let mut out = Vec::new();
    let r = (config.view_distance / root).ceil() as i32 + 1;
    let (cx, cz) = ((anchor.x / root).floor() as i32, (anchor.z / root).floor() as i32);
    let (y0, y1) = ((config.min_y / root).floor() as i32, (config.max_y / root).ceil() as i32 - 1);
    fn visit(key: ChunkKey, anchor: Vec3, voxel: f32, config: &TerrainConfig, out: &mut Vec<ChunkKey>) {
        let size = span(voxel, key.lod);
        let min = key.pos.as_vec3() * size;
        if min.y > config.max_y || min.y + size < config.min_y {
            return;
        }
        // Horizontal view distance.
        let flat = box_distance(anchor.with_y(0.0), min.with_y(0.0), size);
        if flat > config.view_distance {
            return;
        }
        if key.lod > 0 && box_distance(anchor, min, size) < config.lod_split * size {
            for i in 0..8 {
                let child = key.pos * 2 + IVec3::new(i & 1, (i >> 1) & 1, (i >> 2) & 1);
                visit(ChunkKey { lod: key.lod - 1, pos: child }, anchor, voxel, config, out);
            }
        } else {
            out.push(key);
        }
    }
    for z in cz - r..=cz + r {
        for x in cx - r..=cx + r {
            for y in y0..=y1 {
                visit(ChunkKey { lod: top, pos: IVec3::new(x, y, z) }, anchor, voxel, config, &mut out);
            }
        }
    }
    out
}

fn stream(
    mut terrain: ResMut<Terrain>,
    mut jobs: ResMut<Jobs>,
    config: Res<TerrainConfig>,
    palette: Res<Palette>,
    anchors: Query<&GlobalTransform, With<StreamAnchor>>,
) {
    let _t = crate::profile::scope("terrain: stream");
    let Some(anchor) = anchors.iter().next() else { return };
    let anchor = anchor.translation();
    let center = terrain.chunk_at(anchor);
    let voxel = terrain.voxel_size();
    if jobs.anchor != Some(center) {
        jobs.anchor = Some(center);
        relayout(&mut terrain, &mut jobs, &config, anchor);
    }

    // Start full-detail generation, nearest first.
    let pool = AsyncComputeTaskPool::get();
    while jobs.generating.len() < config.max_gen_tasks {
        let Some(c) = jobs.queue0.pop() else { break };
        if terrain.chunks.contains_key(&c) || jobs.generating.contains_key(&c) {
            continue;
        }
        let generator = terrain.generator.clone();
        jobs.generating.insert(c, pool.spawn(async move { generator.generate(c, voxel) }));
    }

    // Start coarse chunks: generate (overlaying any edits) and mesh in one go.
    if jobs.queue_coarse.is_empty() || jobs.coarse.len() >= config.max_mesh_tasks {
        return;
    }
    let palette = Arc::new(palette.clone());
    // Scan the loaded slots once per batch, not once per distant chunk.
    let edited: Vec<_> = terrain.chunks.iter().filter(|(_, s)| s.edited).map(|(&c, s)| (c, &s.data)).collect();
    while jobs.coarse.len() < config.max_mesh_tasks {
        let Some(key) = jobs.queue_coarse.pop() else { break };
        if jobs.entities.contains_key(&key) || jobs.coarse.contains_key(&key) {
            continue;
        }
        let edits = edits_under(&edited, key);
        let (generator, palette) = (terrain.generator.clone(), palette.clone());
        let settings = MeshSettings { voxel_size: voxel * (1u32 << key.lod) as f32, ..terrain.settings };
        let task = pool.spawn(async move {
            let mut data = generator.generate(key.pos, settings.voxel_size);
            overlay_edits(&mut data, key, &edits);
            let mut mesh = scenery(&data, key.pos, &palette, settings);
            add_skirts(&mut mesh, &data, key.pos, settings.voxel_size);
            mesh
        });
        jobs.coarse.insert(key, task);
    }
}

/// Recompute the wanted layout after the anchor moved.
fn relayout(terrain: &mut Terrain, jobs: &mut Jobs, config: &TerrainConfig, anchor: Vec3) {
    let _t = crate::profile::scope("terrain: relayout");
    let voxel = terrain.voxel_size();
    let keys = {
        let _t = crate::profile::scope("relayout: layout");
        layout(anchor, voxel, config)
    };
    let want0: HashSet<IVec3> = keys.iter().filter(|k| k.lod == 0).map(|k| k.pos).collect();
    let want_coarse: HashSet<ChunkKey> = keys.iter().filter(|k| k.lod > 0).copied().collect();

    // Meshes no longer in the layout retire (stay visible until the new
    // layout is built); their pending work is dropped.
    let stale: Vec<ChunkKey> = jobs
        .entities
        .keys()
        .copied()
        .filter(|k| if k.lod == 0 { !want0.contains(&k.pos) } else { !want_coarse.contains(k) })
        .collect();
    for k in stale {
        let e = jobs.entities.remove(&k).unwrap();
        jobs.retiring.push(e);
    }
    jobs.retiring_for = 0.0;
    jobs.coarse.retain(|k, _| want_coarse.contains(k));
    jobs.generating.retain(|c, _| want0.contains(c));
    jobs.mesh.retain(|c, _| want0.contains(c));

    // Full-detail data outside the layout is dropped unless edited.
    let gone: Vec<IVec3> = terrain.chunks.keys().copied().filter(|c| !want0.contains(c)).collect();
    for c in gone {
        terrain.colliders.remove(&c);
        terrain.dirty.remove(&c);
        if !terrain.chunks[&c].edited {
            terrain.chunks.remove(&c);
        }
    }
    // Edited chunks kept in memory need meshes again once back in the layout.
    let _b = crate::profile::scope("relayout: back");
    let back: Vec<IVec3> = want0
        .iter()
        .copied()
        .filter(|c| terrain.chunks.get(c).is_some_and(|s| s.has_surface()) && !jobs.entities.contains_key(&ChunkKey { lod: 0, pos: *c }))
        .collect();
    terrain.dirty.extend(back);
    drop(_b);
    let _q = crate::profile::scope("relayout: queues");

    // Queues, nearest last (they're popped from the back).
    let dist0 = |c: &IVec3| box_distance(anchor, c.as_vec3() * span(voxel, 0), span(voxel, 0));
    let mut queue0: Vec<IVec3> = want0.iter().copied().filter(|c| !terrain.chunks.contains_key(c)).collect();
    queue0.sort_by(|a, b| dist0(b).total_cmp(&dist0(a)));
    let distk = |k: &ChunkKey| box_distance(anchor, k.pos.as_vec3() * span(voxel, k.lod), span(voxel, k.lod));
    let mut queue_coarse: Vec<ChunkKey> = want_coarse.iter().copied().filter(|k| !jobs.entities.contains_key(k)).collect();
    queue_coarse.sort_by(|a, b| distk(b).total_cmp(&distk(a)));
    jobs.queue0 = queue0;
    jobs.queue_coarse = queue_coarse;
    jobs.want0 = want0;
    jobs.want_coarse = want_coarse;
    drop(_q);
    let _c = crate::profile::scope("relayout: colliders");

    // Collision triangles: keep only near the anchor, rebuild ones that just
    // came close (no re-render needed).
    let center = terrain.chunk_at(anchor);
    let cr = config.collision_radius(voxel);
    terrain.colliders.retain(|c, _| near(*c, center, cr));
    jobs.colliders.retain(|c, _| near(*c, center, cr));
    let need: Vec<IVec3> = terrain
        .chunks
        .iter()
        .filter(|(c, s)| {
            near(**c, center, cr)
                && s.has_surface()
                && !terrain.colliders.contains_key(*c)
                && !terrain.dirty.contains(*c)
                && !jobs.mesh.contains_key(*c)
                && !jobs.colliders.contains_key(*c)
        })
        .map(|(c, _)| *c)
        .collect();
    let pool = AsyncComputeTaskPool::get();
    for c in need {
        let slot = &terrain.chunks[&c];
        let (data, version, settings) = (slot.data.clone(), slot.version, terrain.settings);
        let task = pool.spawn(async move { collision(&data, c, settings) });
        jobs.colliders.insert(c, (version, task));
    }
}

/// Edited full-detail chunks lying under a coarse chunk.
fn edits_under(edited: &[(IVec3, &Arc<ChunkData>)], key: ChunkKey) -> Vec<(IVec3, Arc<ChunkData>)> {
    let scale = 1i32 << key.lod;
    let (lo, hi) = (key.pos * scale, (key.pos + IVec3::ONE) * scale);
    edited.iter()
        .filter(|(c, _)| c.cmpge(lo - IVec3::ONE).all() && c.cmple(hi).all())
        .map(|(c, data)| (*c, Arc::clone(data)))
        .collect()
}

/// Copy edited full-detail samples into a coarse chunk's samples (the coarse
/// grid is every 2^lod-th full-detail sample), so far-away terrain still
/// shows what the player built or dug.
fn overlay_edits(data: &mut ChunkData, key: ChunkKey, edits: &[(IVec3, Arc<ChunkData>)]) {
    let scale = 1i32 << key.lod;
    let origin = chunk_origin(key.pos); // in coarse samples
    for (c, fine) in edits {
        let base = chunk_origin(*c); // in fine samples
        // Only visit samples shared with the coarse grid. At high LOD the
        // coarse spacing can exceed an entire fine chunk.
        let shared = |start: i32| ((-start).rem_euclid(scale)..=CHUNK).step_by(scale as usize);
        for ly in shared(base.y) {
            for lz in shared(base.z) {
                for lx in shared(base.x) {
                    let g = base + IVec3::new(lx, ly, lz);
                    let l = g.div_euclid(IVec3::splat(scale)) - origin;
                    if l.cmplt(IVec3::ZERO).any() || l.cmpgt(IVec3::splat(CHUNK)).any() {
                        continue;
                    }
                    let (d, m) = fine.get(IVec3::new(lx, ly, lz));
                    data.set(l, d, m);
                }
            }
        }
    }
}

/// Hang a short "skirt" off every surface edge that lies on the chunk's
/// boundary, extruded back into the solid. Where a chunk meets one of a
/// different detail level their surfaces don't quite match; the skirts fill
/// the hairline cracks that would otherwise show the sky through the ground.
/// A skirt hangs in the chunk's wall, at most a voxel deep, and stops before
/// it leaves the solid (`data`), so it never pokes out through the far side
/// of terrain thinner than that as a fin or a needle.
pub fn add_skirts(mesh: &mut ChunkMesh, data: &ChunkData, chunk: IVec3, voxel: f32) {
    let min = chunk_origin(chunk).as_vec3() * voxel;
    let max = min + CHUNK as f32 * voxel;
    let eps = voxel * 1e-3;
    let solid = |p: Vec3| {
        let local = p / voxel - chunk_origin(chunk).as_vec3();
        local.cmpge(Vec3::splat(-1e-3)).all() && local.cmple(Vec3::splat(CHUNK as f32 + 1e-3)).all() && density_at(data, local) > 0.05
    };
    let on_plane = |p: Vec3, axis: usize, at: f32| (p[axis] - at).abs() < eps;
    let n = mesh.positions.len() / 3;
    for t in 0..n {
        let pts: [Vec3; 3] = std::array::from_fn(|i| Vec3::from(mesh.positions[t * 3 + i]));
        let normal = Vec3::from(mesh.normals[t * 3]);
        let color = mesh.colors[t * 3];
        for i in 0..3 {
            let (a, b) = (pts[i], pts[(i + 1) % 3]);
            let plane = (0..3).find(|&axis| {
                (on_plane(a, axis, min[axis]) && on_plane(b, axis, min[axis])) || (on_plane(a, axis, max[axis]) && on_plane(b, axis, max[axis]))
            });
            let Some(axis) = plane else { continue };
            // Hang it down the chunk's wall (where the crack is), away from
            // the surface: there the samples are shared with the neighbour.
            let mut down = -normal;
            down[axis] = 0.0;
            let Some(down) = down.try_normalize() else { continue };
            // As deep as both ends stay inside, in quarter-voxel steps.
            let len = [0.25, 0.5, 0.75, 1.0].into_iter().take_while(|&k| solid(a + down * voxel * k) && solid(b + down * voxel * k)).last();
            let Some(len) = len.map(|k| k * voxel) else { continue };
            let (a2, b2) = (a + down * len, b + down * len);
            // Both windings, so the skirt shows from either side.
            for p in [a, b, b2, a, b2, a2, a, b2, b, a, a2, b2] {
                mesh.positions.push(p.to_array());
                mesh.normals.push(normal.to_array());
                mesh.colors.push(color);
            }
        }
    }
}

fn finish_gen(mut terrain: ResMut<Terrain>, mut jobs: ResMut<Jobs>, config: Res<TerrainConfig>) {
    let _t = crate::profile::scope("terrain: finish_gen");
    let mut done = Vec::new();
    for (c, task) in jobs.generating.iter_mut() {
        if let Some(data) = take(task, config.blocking) {
            done.push((*c, data));
        }
    }
    for (c, data) in done {
        jobs.generating.remove(&c);
        // An edited copy (kept across unloads) always wins over a fresh one.
        if !terrain.chunks.contains_key(&c) {
            terrain.insert_generated(c, data);
        }
    }
}

fn start_meshing(mut terrain: ResMut<Terrain>, mut jobs: ResMut<Jobs>, config: Res<TerrainConfig>, palette: Res<Palette>) {
    let _t = crate::profile::scope("terrain: start_meshing");
    if terrain.dirty.is_empty() {
        return;
    }
    let center = jobs.anchor.unwrap_or_default();
    let mut dirty: Vec<IVec3> = terrain.dirty.iter().copied().collect();
    dirty.sort_by_key(|c| (*c - center).length_squared());
    let pool = AsyncComputeTaskPool::get();
    let palette = Arc::new(palette.clone());
    for c in dirty {
        if !jobs.want0.contains(&c) {
            terrain.dirty.remove(&c); // not shown at full detail right now
            continue;
        }
        let busy = jobs.mesh.len() >= config.max_mesh_tasks;
        // Edits near the player jump the queue even when it's full.
        let urgent = terrain.chunks.get(&c).is_some_and(|s| s.edited);
        if busy && !urgent {
            break;
        }
        terrain.dirty.remove(&c);
        let Some(slot) = terrain.chunks.get(&c) else { continue };
        let (data, version, settings, palette) = (slot.data.clone(), slot.version, terrain.settings, palette.clone());
        let task = pool.spawn(async move {
            let mut mesh = mesh_chunk(&data, c, &palette, settings);
            add_skirts(&mut mesh, &data, c, settings.voxel_size);
            mesh
        });
        jobs.mesh.insert(c, (version, task)); // replaces (cancels) any older task
    }
}

fn spawn_chunk(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: &TerrainMaterial,
    key: ChunkKey,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
) -> Entity {
    commands
        .spawn((
            Name::new(format!("chunk {} lod {}", key.pos, key.lod)),
            Mesh3d(meshes.add(to_bevy_mesh(positions, normals, colors))),
            MeshMaterial3d(material.0.clone()),
            Transform::IDENTITY,
        ))
        .id()
}

fn finish_mesh(mut commands: Commands, mut terrain: ResMut<Terrain>, mut jobs: ResMut<Jobs>, config: Res<TerrainConfig>) {
    let _t = crate::profile::scope("terrain: finish_mesh");
    let center = jobs.anchor.unwrap_or_default();
    let cr = config.collision_radius(terrain.voxel_size());
    let mut done = Vec::new();
    for (c, (version, task)) in jobs.mesh.iter_mut() {
        if let Some(mesh) = take(task, config.blocking) {
            done.push((*c, *version, mesh));
        }
    }
    for (c, version, chunk_mesh) in done {
        jobs.mesh.remove(&c);
        if terrain.chunks.get(&c).is_none_or(|s| s.version != version) {
            continue; // stale: a newer edit is already queued
        }
        let key = ChunkKey { lod: 0, pos: c };
        jobs.colliders.remove(&c); // this result supersedes any collider-only task
        if chunk_mesh.is_empty() {
            if let Some(e) = jobs.entities.remove(&key) {
                commands.entity(e).despawn();
            }
            terrain.colliders.remove(&c);
            continue;
        }
        let ChunkMesh { positions, normals, colors, triangles } = chunk_mesh;
        jobs.queue_upload(Upload { key, version, positions, normals, colors });
        if near(c, center, cr) {
            terrain.colliders.insert(c, Arc::new(triangles));
        } else {
            terrain.colliders.remove(&c);
        }
    }
}

fn finish_coarse(mut jobs: ResMut<Jobs>) {
    let _t = crate::profile::scope("terrain: finish_coarse");
    let mut done = Vec::new();
    for (key, task) in jobs.coarse.iter_mut() {
        if let Some(mesh) = block_on(poll_once(task)) {
            done.push((*key, mesh));
        }
    }
    for (key, chunk_mesh) in done {
        jobs.coarse.remove(&key);
        if chunk_mesh.is_empty() || !jobs.want_coarse.contains(&key) {
            continue;
        }
        let ChunkMesh { positions, normals, colors, .. } = chunk_mesh;
        jobs.queue_upload(Upload { key, version: 0, positions, normals, colors });
    }
}

impl Jobs {
    /// Queue a finished mesh (replacing any older one for the same chunk).
    fn queue_upload(&mut self, upload: Upload) {
        self.uploads.retain(|u| u.key != upload.key);
        self.uploads.push(upload);
    }
}

/// Swap finished meshes in: remeshes of chunks already on screen (edits)
/// at once, newly streamed ones nearest first within the vertex budget.
fn upload(
    mut commands: Commands,
    terrain: Res<Terrain>,
    mut jobs: ResMut<Jobs>,
    mut meshes: ResMut<Assets<Mesh>>,
    material: Res<TerrainMaterial>,
    config: Res<TerrainConfig>,
    anchors: Query<&GlobalTransform, With<StreamAnchor>>,
) {
    let _t = crate::profile::scope("terrain: upload");
    if jobs.uploads.is_empty() {
        return;
    }
    let jobs = &mut *jobs;
    // Drop what's no longer wanted, or meshed from data that's since changed.
    let (want0, want_coarse) = (&jobs.want0, &jobs.want_coarse);
    jobs.uploads.retain(|u| {
        if u.key.lod == 0 {
            want0.contains(&u.key.pos) && terrain.chunks.get(&u.key.pos).is_some_and(|s| s.version == u.version)
        } else {
            want_coarse.contains(&u.key)
        }
    });
    // Nearest last (popped from the back).
    let anchor = anchors.iter().next().map_or(Vec3::ZERO, |a| a.translation());
    let voxel = terrain.voxel_size();
    let dist = |k: &ChunkKey| box_distance(anchor, k.pos.as_vec3() * span(voxel, k.lod), span(voxel, k.lod));
    jobs.uploads.sort_by(|a, b| {
        // Edits first of all, then by distance.
        let edit = |u: &Upload| u.key.lod == 0 && jobs.entities.contains_key(&u.key);
        edit(a).cmp(&edit(b)).then(dist(&b.key).total_cmp(&dist(&a.key)))
    });
    let mut spent = 0;
    while let Some(u) = jobs.uploads.last() {
        let edit = u.key.lod == 0 && jobs.entities.contains_key(&u.key);
        // Always at least one a frame, so a huge mesh can't block the queue.
        if !edit && spent > 0 && spent + u.positions.len() > config.upload_budget {
            break;
        }
        let u = jobs.uploads.pop().unwrap();
        spent += u.positions.len();
        let _m = crate::profile::scope("terrain: chunk uploaded #");
        let e = spawn_chunk(&mut commands, &mut meshes, &material, u.key, u.positions, u.normals, u.colors);
        if let Some(old) = jobs.entities.insert(u.key, e) {
            commands.entity(old).despawn();
        }
    }
}

fn finish_colliders(mut terrain: ResMut<Terrain>, mut jobs: ResMut<Jobs>, config: Res<TerrainConfig>) {
    let _t = crate::profile::scope("terrain: finish_colliders");
    let mut done = Vec::new();
    for (c, (version, task)) in jobs.colliders.iter_mut() {
        if let Some(tris) = take(task, config.blocking) {
            done.push((*c, *version, tris));
        }
    }
    for (c, version, tris) in done {
        jobs.colliders.remove(&c);
        if terrain.chunks.get(&c).is_some_and(|s| s.version == version) && !tris.is_empty() {
            terrain.colliders.insert(c, Arc::new(tris));
        }
    }
}

/// Despawn the previous layout's meshes once the new layout is built (or
/// after a couple of seconds, so a long backlog can't keep them forever).
fn retire(mut commands: Commands, time: Res<Time>, mut jobs: ResMut<Jobs>) {
    let _t = crate::profile::scope("terrain: retire");
    if jobs.retiring.is_empty() {
        return;
    }
    jobs.retiring_for += time.delta_secs();
    if jobs.busy() && jobs.retiring_for < 2.0 {
        return;
    }
    for e in std::mem::take(&mut jobs.retiring) {
        commands.entity(e).despawn();
    }
}

/// Non-indexed: flat shading never shares vertices, so an index buffer would
/// only be a 0..n ramp.
fn to_bevy_mesh(positions: Vec<[f32; 3]>, normals: Vec<[f32; 3]>, colors: Vec<[f32; 4]>) -> Mesh {
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finer_detail_keeps_the_same_distant_spacing_and_a_bounded_layout() {
        let anchor = Vec3::new(0., 2., 0.);
        for halves in 0..=4 {
            let voxel = 0.25 / (1 << halves) as f32;
            let mut config = TerrainConfig::default();
            config.refine(0.25, voxel);
            assert_eq!(span(voxel, config.lod_levels), 64.0);
            let keys = layout(anchor, voxel, &config);
            assert!(keys.len() < 12_000, "{} chunks at {voxel} m", keys.len());
            assert!(keys.contains(&ChunkKey { pos: (anchor / span(voxel, 0)).floor().as_ivec3(), lod: 0 }));
        }
    }

    #[test]
    fn distant_edits_match_fine_samples_across_negative_and_shared_borders() {
        let mut edit = ChunkData::air();
        for z in 0..=CHUNK {
            for x in 0..=CHUNK {
                edit.set(IVec3::new(x, 0, z), (x + z + 1) as i8, crate::mat::BARK);
            }
        }
        let fine = Arc::new(edit);
        for lod in [1, 3, 5, 6, 7] {
            let key = ChunkKey { pos: IVec3::new(-1, 0, -1), lod };
            let mut data = ChunkData::air();
            overlay_edits(&mut data, key, &[(IVec3::new(-1, 0, -1), fine.clone())]);
            for z in 0..=CHUNK {
                for x in 0..=CHUNK {
                    let local = IVec3::new(x, 0, z);
                    let f = (chunk_origin(key.pos) + local) * (1 << lod) + IVec3::new(CHUNK, 0, CHUNK);
                    let expected = if f.min_element() < 0 { (-127, AIR) } else { fine.get(f) };
                    assert_eq!(data.get(local), expected, "lod {lod} at {local}");
                }
            }
        }
    }

    #[test]
    fn layout_tiles_space_with_no_overlaps_and_full_detail_near_the_anchor() {
        let config = TerrainConfig::default();
        let voxel = 0.25;
        let anchor = Vec3::new(3.0, 10.0, -5.0);
        let keys = layout(anchor, voxel, &config);
        // Every full-detail cell inside a probe box is covered exactly once.
        let mut covered = HashMap::<IVec3, u32>::default();
        let fine = span(voxel, 0);
        for k in &keys {
            let scale = 1i32 << k.lod;
            for z in 0..scale {
                for y in 0..scale {
                    for x in 0..scale {
                        let c = k.pos * scale + IVec3::new(x, y, z);
                        if (c.as_vec3() * fine).distance(anchor) < 100.0 {
                            *covered.entry(c).or_default() += 1;
                        }
                    }
                }
            }
        }
        assert!(covered.values().all(|&n| n == 1), "chunks overlap");
        // The player's own chunk and its neighbours are full detail.
        let here = (anchor / fine).floor().as_ivec3();
        assert!(keys.contains(&ChunkKey { lod: 0, pos: here }));
        assert!(keys.contains(&ChunkKey { lod: 0, pos: here + IVec3::X * 3 }));
        // Far away is coarse.
        assert!(keys.iter().all(|k| k.lod == 0 || box_distance(anchor, k.pos.as_vec3() * span(voxel, k.lod), span(voxel, k.lod)) > 20.0));
        eprintln!("layout: {} chunks ({} full detail)", keys.len(), keys.iter().filter(|k| k.lod == 0).count());
    }

    /// Skirts stay inside the solid: on a tilted slab thinner than a voxel
    /// they used to poke out of its far side as fins and needles. On a thick
    /// slab they still hang along every boundary edge (to fill LOD cracks).
    #[test]
    fn skirts_never_poke_out_of_thin_terrain() {
        let palette = Palette::default();
        let voxel = 0.5;
        let c = IVec3::ZERO;
        let up = Vec3::new(0.35, 1.0, -0.2).normalize();
        for (half, thin) in [(0.35f32, true), (3.0, false)] {
            // A slab `2 * half` voxels thick across the whole chunk.
            let mut data = ChunkData::air();
            for y in 0..SAMPLES as i32 {
                for z in 0..SAMPLES as i32 {
                    for x in 0..SAMPLES as i32 {
                        let l = IVec3::new(x, y, z);
                        let d = half - (l.as_vec3() - Vec3::splat(16.0)).dot(up).abs();
                        data.set(l, quantize(d), if d > 0.0 { crate::palette::mat::STONE } else { AIR });
                    }
                }
            }
            let mut mesh = mesh_chunk(&data, c, &palette, MeshSettings { voxel_size: voxel, interpolation: 1.0 });
            let base = mesh.positions.len();
            add_skirts(&mut mesh, &data, c, voxel);
            let skirts = mesh.positions[base..].chunks(12).count();
            for skirt in mesh.positions[base..].chunks(12) {
                for tip in [Vec3::from(skirt[2]), Vec3::from(skirt[5])] {
                    let local = tip / voxel - chunk_origin(c).as_vec3();
                    assert!(local.cmpge(Vec3::splat(-1e-3)).all() && local.cmple(Vec3::splat(CHUNK as f32 + 1e-3)).all(), "skirt leaves the chunk at {local}");
                    assert!(density_at(&data, local) > 0.0, "skirt pokes out into the air at {local} (half {half})");
                }
            }
            if !thin {
                assert!(skirts > 100, "only {skirts} skirts on a thick slab");
            }
        }
    }
}
