//! `Terrain` resource + the streaming/meshing pipeline.
//!
//! Per frame, in order:
//!   1. `stream`       pick chunks around the `StreamAnchor`, start generation
//!                     tasks for missing ones, unload far ones
//!   2. `finish_gen`   collect generated chunks and mark them dirty
//!   3. `start_meshing` start a mesh task for each dirty chunk (nearest first)
//!   4. `finish_mesh`  swap finished meshes into the scene + collision set
//!   5. `finish_colliders` collision-only rebuilds for chunks the player
//!                     walked close to (only nearby chunks keep triangles
//!                     on the CPU; far ones exist only on the GPU)
//!
//! Generation and meshing both run on the async compute pool. A chunk's
//! `version` goes up on every change, and a finished mesh whose version is
//! stale is discarded, so fast edits never show an outdated mesh.

use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::PrimitiveTopology;
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};

use crate::field::*;
use crate::generate::Generator;
use crate::mesher::{ChunkMesh, MeshSettings, mesh_chunk};
use crate::palette::Palette;
use crate::query::Shape;

pub type Triangles = Arc<Vec<[Vec3; 3]>>;
/// The shape of every placed masonry stone, by id.
pub type Stones = HashMap<StoneId, Shape>;

pub struct Slot {
    pub data: Arc<ChunkData>,
    pub version: u64,
    /// Edited chunks are kept forever; pristine ones regenerate on demand.
    pub edited: bool,
}

#[derive(Resource)]
pub struct Terrain {
    pub chunks: HashMap<IVec3, Slot>,
    pub colliders: HashMap<IVec3, Triangles>,
    pub settings: MeshSettings,
    /// Placed masonry stones (shared with mesh tasks; copy-on-write).
    pub stones: Arc<Stones>,
    pub(crate) generator: Arc<dyn Generator>,
    dirty: HashSet<IVec3>,
    next_version: u64,
    next_stone: StoneId,
}

impl Terrain {
    pub fn new(generator: Arc<dyn Generator>, settings: MeshSettings) -> Self {
        Self {
            chunks: HashMap::default(),
            colliders: HashMap::default(),
            settings,
            generator,
            dirty: HashSet::default(),
            next_version: 1,
            stones: Arc::default(),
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

    /// Register a new masonry stone and return its id.
    pub(crate) fn add_stone(&mut self, shape: Shape) -> StoneId {
        let id = self.next_stone;
        self.next_stone = self.next_stone.checked_add(1).unwrap_or(1);
        Arc::make_mut(&mut self.stones).insert(id, shape);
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
    pub fn remesh_now(&mut self, c: IVec3, palette: &Palette) {
        let Some(slot) = self.chunks.get(&c) else { return };
        let mesh = mesh_chunk(&slot.data, c, palette, self.settings, &self.stones);
        self.dirty.remove(&c);
        if mesh.is_empty() {
            self.colliders.remove(&c);
        } else {
            self.colliders.insert(c, Arc::new(mesh.triangles));
        }
    }

    /// Chunks changed since they were last meshed.
    pub fn dirty_chunks(&self) -> impl Iterator<Item = IVec3> + '_ {
        self.dirty.iter().copied()
    }

    fn insert_generated(&mut self, c: IVec3, data: ChunkData) {
        let version = self.next_version;
        self.next_version += 1;
        if data.has_surface() {
            self.dirty.insert(c);
        }
        self.chunks.insert(c, Slot { data: Arc::new(data), version, edited: false });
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
}

impl Default for TerrainConfig {
    fn default() -> Self {
        Self { view_distance: 256.0, min_y: -96.0, max_y: 160.0, collision_distance: 24.0, max_gen_tasks: 32, max_mesh_tasks: 32 }
    }
}

impl TerrainConfig {
    /// Load radius in chunks for a given voxel size.
    pub fn chunk_radius(&self, voxel: f32) -> i32 {
        (self.view_distance / (CHUNK as f32 * voxel)).ceil() as i32
    }

    /// Collision radius in chunks for a given voxel size.
    pub fn collision_radius(&self, voxel: f32) -> i32 {
        (self.collision_distance / (CHUNK as f32 * voxel)).ceil() as i32
    }

    /// Inclusive chunk-y range covering `min_y..max_y`.
    pub fn chunk_y_range(&self, voxel: f32) -> (i32, i32) {
        let span = CHUNK as f32 * voxel;
        ((self.min_y / span).floor() as i32, (self.max_y / span).ceil() as i32)
    }
}

/// The material every terrain chunk draws with: white, vertex colors carry
/// the palette, rough and non-reflective so facets stay matte.
#[derive(Resource)]
pub struct TerrainMaterial(pub Handle<StandardMaterial>);

#[derive(Resource, Default)]
struct Jobs {
    generating: HashMap<IVec3, Task<ChunkData>>,
    mesh: HashMap<IVec3, (u64, Task<ChunkMesh>)>,
    colliders: HashMap<IVec3, (u64, Task<Vec<[Vec3; 3]>>)>,
    entities: HashMap<IVec3, Entity>,
    anchor: Option<IVec3>,
    /// Every chunk in range is loaded (skip the scan until the anchor moves).
    settled: bool,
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
                (stream, finish_gen, start_meshing, finish_mesh, finish_colliders).chain().in_set(TerrainSet),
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

fn in_range(c: IVec3, center: IVec3, r: i32) -> bool {
    let d = (c - center).xz();
    d.length_squared() <= r * r
}

/// Inside the square of chunk columns that keep collision triangles.
fn near(c: IVec3, center: IVec3, r: i32) -> bool {
    let d = (c - center).xz().abs();
    d.x <= r && d.y <= r
}

fn stream(
    mut commands: Commands,
    mut terrain: ResMut<Terrain>,
    mut jobs: ResMut<Jobs>,
    config: Res<TerrainConfig>,
    anchors: Query<&GlobalTransform, With<StreamAnchor>>,
) {
    let Some(anchor) = anchors.iter().next() else { return };
    let center = terrain.chunk_at(anchor.translation());
    let radius = config.chunk_radius(terrain.voxel_size());
    if jobs.anchor != Some(center) {
        jobs.anchor = Some(center);
        jobs.settled = false;

        // Unload chunks that fell out of range (with a 1-chunk hysteresis).
        let far: Vec<IVec3> = terrain
            .chunks
            .keys()
            .copied()
            .filter(|c| !in_range(*c, center, radius + 1))
            .collect();
        for c in far {
            if let Some(e) = jobs.entities.remove(&c) {
                commands.entity(e).despawn();
            }
            terrain.colliders.remove(&c);
            jobs.mesh.remove(&c);
            terrain.dirty.remove(&c);
            if !terrain.chunks[&c].edited {
                terrain.chunks.remove(&c);
            }
        }
        jobs.generating.retain(|c, _| in_range(*c, center, radius + 1));
        // Edited chunks we kept in memory need meshes again once back in range.
        let back: Vec<IVec3> = terrain
            .chunks
            .iter()
            .filter(|(c, s)| s.data.has_surface() && in_range(**c, center, radius) && !jobs.entities.contains_key(*c))
            .map(|(c, _)| *c)
            .collect();
        terrain.dirty.extend(back);

        // Collision triangles: keep only near the anchor, rebuild ones that
        // just came close (no re-render needed).
        let cr = config.collision_radius(terrain.voxel_size());
        terrain.colliders.retain(|c, _| near(*c, center, cr));
        jobs.colliders.retain(|c, _| near(*c, center, cr));
        let need: Vec<IVec3> = terrain
            .chunks
            .iter()
            .filter(|(c, s)| {
                near(**c, center, cr)
                    && s.data.has_surface()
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
            let stones = terrain.stones.clone();
            let task = pool.spawn(async move { mesh_chunk(&data, c, &Palette::default(), settings, &stones).triangles });
            jobs.colliders.insert(c, (version, task));
        }
    }
    if jobs.settled || jobs.generating.len() >= config.max_gen_tasks {
        return;
    }

    let r = radius;
    let (min_cy, max_cy) = config.chunk_y_range(terrain.voxel_size());
    let mut missing = Vec::new();
    for z in -r..=r {
        for x in -r..=r {
            if x * x + z * z > r * r {
                continue;
            }
            for y in min_cy..=max_cy {
                let c = IVec3::new(center.x + x, y, center.z + z);
                if !terrain.chunks.contains_key(&c) && !jobs.generating.contains_key(&c) {
                    missing.push(c);
                }
            }
        }
    }
    if missing.is_empty() {
        jobs.settled = true;
        return;
    }
    missing.sort_by_key(|c| (*c - center).length_squared());
    let pool = AsyncComputeTaskPool::get();
    for c in missing.into_iter().take(config.max_gen_tasks - jobs.generating.len()) {
        let (generator, voxel) = (terrain.generator.clone(), terrain.voxel_size());
        jobs.generating.insert(c, pool.spawn(async move { generator.generate(c, voxel) }));
    }
}

fn finish_gen(mut terrain: ResMut<Terrain>, mut jobs: ResMut<Jobs>) {
    let mut done = Vec::new();
    for (c, task) in jobs.generating.iter_mut() {
        if let Some(data) = block_on(poll_once(task)) {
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
    if terrain.dirty.is_empty() {
        return;
    }
    let center = jobs.anchor.unwrap_or_default();
    let mut dirty: Vec<IVec3> = terrain.dirty.iter().copied().collect();
    dirty.sort_by_key(|c| (*c - center).length_squared());
    let pool = AsyncComputeTaskPool::get();
    let palette = Arc::new(palette.clone());
    for c in dirty {
        let busy = jobs.mesh.len() >= config.max_mesh_tasks;
        // Edits near the player jump the queue even when it's full.
        let urgent = terrain.chunks.get(&c).is_some_and(|s| s.edited);
        if busy && !urgent {
            break;
        }
        terrain.dirty.remove(&c);
        let Some(slot) = terrain.chunks.get(&c) else { continue };
        let (data, version, settings, palette) = (slot.data.clone(), slot.version, terrain.settings, palette.clone());
        let stones = terrain.stones.clone();
        let task = pool.spawn(async move { mesh_chunk(&data, c, &palette, settings, &stones) });
        jobs.mesh.insert(c, (version, task)); // replaces (cancels) any older task
    }
}

fn finish_mesh(
    mut commands: Commands,
    mut terrain: ResMut<Terrain>,
    mut jobs: ResMut<Jobs>,
    mut meshes: ResMut<Assets<Mesh>>,
    material: Res<TerrainMaterial>,
    config: Res<TerrainConfig>,
) {
    let center = jobs.anchor.unwrap_or_default();
    let cr = config.collision_radius(terrain.voxel_size());
    let mut done = Vec::new();
    for (c, (version, task)) in jobs.mesh.iter_mut() {
        if let Some(mesh) = block_on(poll_once(task)) {
            done.push((*c, *version, mesh));
        }
    }
    for (c, version, chunk_mesh) in done {
        jobs.mesh.remove(&c);
        if terrain.chunks.get(&c).is_none_or(|s| s.version != version) {
            continue; // stale: a newer edit is already queued
        }
        if let Some(e) = jobs.entities.remove(&c) {
            commands.entity(e).despawn();
        }
        if chunk_mesh.is_empty() {
            terrain.colliders.remove(&c);
            continue;
        }
        let ChunkMesh { positions, normals, colors, triangles } = chunk_mesh;
        let mesh = to_bevy_mesh(positions, normals, colors);
        let e = commands
            .spawn((
                Name::new(format!("chunk {c}")),
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material.0.clone()),
                Transform::IDENTITY,
            ))
            .id();
        jobs.entities.insert(c, e);
        jobs.colliders.remove(&c); // this result supersedes any collider-only task
        if near(c, center, cr) {
            terrain.colliders.insert(c, Arc::new(triangles));
        } else {
            terrain.colliders.remove(&c);
        }
    }
}

fn finish_colliders(mut terrain: ResMut<Terrain>, mut jobs: ResMut<Jobs>) {
    let mut done = Vec::new();
    for (c, (version, task)) in jobs.colliders.iter_mut() {
        if let Some(tris) = block_on(poll_once(task)) {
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

/// Non-indexed: flat shading never shares vertices, so an index buffer would
/// only be a 0..n ramp.
fn to_bevy_mesh(positions: Vec<[f32; 3]>, normals: Vec<[f32; 3]>, colors: Vec<[f32; 4]>) -> Mesh {
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh
}
