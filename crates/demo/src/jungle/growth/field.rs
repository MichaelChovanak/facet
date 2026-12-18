//! Marching cubes in the coordinates a plant grew in. The original lattice
//! stays fixed through a fall. Its transform and the leaf offsets move instead.
use super::{NEIGHBORS, Plant, Stand, Tissue, VOXEL, world};
use bevy::{asset::RenderAssetUsages, mesh::{PrimitiveTopology, VertexAttributeValues}, prelude::*};
use facet::{MeshSettings, Palette, Terrain, field::{ChunkData, chunk_of, chunk_origin, quantize},
    mat, mesher::mesh_chunk, terrain::{ObjectCollider, TerrainMaterial}};
use std::{collections::{HashMap, HashSet}, sync::Arc};

#[derive(Component)]
pub(in crate::jungle) struct Owned;

#[derive(Default)]
pub(super) struct Surface {
    // Only the exterior endpoints of crossing edges affect the surface.
    // Share this band across moving pieces until they settle.
    pub air: Arc<Tissue>,
    pub center: Vec3,
    pub pose: Transform,
    pub bent: HashMap<IVec3, Vec3>,
    pub entity: Option<Entity>,
    pub dirty: bool,
}

pub(super) struct Piece {
    pub cells: Tissue,
    pub surface: Surface,
}

pub(super) fn endpoint(cells: &Tissue, point: Vec3) -> IVec3 {
    let p = point / VOXEL;
    let mut g = p.round().as_ivec3();
    if !cells.contains_key(&g) {
        let delta = p - g.as_vec3();
        let axis = delta.abs().max_position();
        g[axis] += delta[axis].signum() as i32;
    }
    g
}

impl Surface {
    pub fn authored(plant: &Plant, cells: &Tissue) -> Self {
        let mut band = Tissue::new();
        for &g in cells.keys() {
            for d in NEIGHBORS {
                let p = g + d - plant.min;
                if p.cmplt(IVec3::ZERO).any() || p.cmpge(plant.size).any() { continue; }
                let i = 2 * (p.x + plant.size.x * (p.z + plant.size.z * p.y)) as usize;
                let q = plant.samples[i] as i8;
                if q <= 0 { band.insert(g + d, (q, 0)); }
            }
        }
        Self { air: Arc::new(band), ..default() }
    }

    // When a trunk splits, a small stump must not keep the entire old
    // canopy's exterior alive. Retain exactly the reachable edge endpoints.
    pub fn trim(&mut self, cells: &Tissue) {
        let mut band = Tissue::new();
        for &g in cells.keys() {
            for d in NEIGHBORS {
                let p = g + d;
                if let Some(&v) = self.air.get(&p) && !cells.contains_key(&p) {
                    band.insert(p, v);
                }
            }
        }
        self.air = Arc::new(band);
    }

    pub fn point(&self, g: IVec3) -> Vec3 {
        self.pose.transform_point(world(g) - self.center) + self.bent.get(&g).copied().unwrap_or_default()
    }

    // Evaluate a world-space brush at the actual posed samples. Keep lost
    // solids around for one more pass so the hinge solver sees the old load.
    pub fn bite(&mut self, cells: &mut Tissue, hit: Vec3, bite: f32, species: usize) -> HashSet<IVec3> {
        let mut removed = HashSet::new();
        for (&g, (q, m)) in cells {
            // Keep a stem cut local. A full tree-sized bite through soft
            // material could swallow an entire small plant in one stroke.
            let radius = if super::balance::woody(species, *m) { 0.52 * mat::give_to(*m, bite) }
                else { 1.25 * VOXEL };
            let v = quantize((self.point(g).distance(hit) - radius) / VOXEL);
            if v >= *q { continue; }
            self.dirty = true;
            if v <= 0 {
                Arc::make_mut(&mut self.air).insert(g, (v, 0));
                removed.insert(g);
            } else { *q = v; }
        }
        removed
    }

    pub fn mesh(&self, cells: &Tissue, palette: &Palette) -> Mesh {
        let mut chunks = HashMap::new();
        for (&g, &(q, m)) in cells.iter().chain(self.air.iter()) {
            if q <= 0 && cells.contains_key(&g) { continue; }
            let lo = chunk_of(g - IVec3::ONE);
            let hi = chunk_of(g);
            for y in lo.y..=hi.y {
                for z in lo.z..=hi.z {
                    for x in lo.x..=hi.x {
                        let c = IVec3::new(x, y, z);
                        // Air in a different branch should never allocate a chunk.
                        let chunk = if q > 0 {
                            chunks.entry(c).or_insert(ChunkData::Uniform { density: -44, material: 0 })
                        } else if let Some(chunk) = chunks.get_mut(&c) { chunk } else { continue };
                        chunk.set(g - chunk_origin(c), q, m);
                    }
                }
            }
        }
        let (mut positions, mut normals, mut colors) = (Vec::new(), Vec::new(), Vec::new());
        let settings = MeshSettings { voxel_size: VOXEL, interpolation: 1. };
        let inverse = self.pose.rotation.inverse();
        for (c, data) in chunks {
            let geometry = mesh_chunk(&data, c, palette, settings);
            positions.extend(geometry.positions.into_iter().map(|p| {
                let p = Vec3::from(p);
                let mut local = p - self.center;
                if !self.bent.is_empty() && let Some(d) = self.bent.get(&endpoint(cells, p)) {
                    local += inverse * *d;
                }
                local.to_array()
            }));
            normals.extend(geometry.normals);
            colors.extend(geometry.colors);
        }
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        if !self.bent.is_empty() { mesh.compute_flat_normals(); }
        mesh
    }

    pub fn register(&self, terrain: &mut Terrain, mesh: &Mesh) {
        let Some(VertexAttributeValues::Float32x3(vertices)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { return };
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        let triangles = vertices.chunks_exact(3).map(|v| {
            [0,1,2].map(|i| {
                let p = self.pose.transform_point(v[i].into());
                min = min.min(p);
                max = max.max(p);
                p
            })
        }).collect();
        terrain.object_colliders.insert(self.entity.unwrap(), ObjectCollider { min, max, triangles });
    }
}

impl Stand {
    pub(in crate::jungle) fn pick(terrain: &Terrain, origin: Vec3, dir: Vec3, reach: f32) -> Option<(Option<Entity>, Vec3)> {
        let ground = terrain.raycast(origin, dir, reach);
        let limit = ground.as_ref().map_or(reach, |hit| hit.point.distance(origin));
        terrain.raycast_object(origin, dir, limit).map(|(id, p)| (Some(id), p))
            .or_else(|| ground.map(|hit| (None, hit.point)))
    }
}

// Only changed surfaces incur meshing and collision work. Moving pieces are
// drawn by the fall solver, which hands the final mesh to its resting owner.
pub(in crate::jungle) fn sync(
    mut commands: Commands, mut stand: ResMut<Stand>, mut terrain: ResMut<Terrain>,
    palette: Res<Palette>, material: Res<TerrainMaterial>, mut meshes: ResMut<Assets<Mesh>>,
) {
    for id in stand.retired.drain(..) {
        terrain.object_colliders.remove(&id);
        commands.entity(id).despawn();
    }
    let mut update = |surface: &mut Surface, cells: &Tissue| {
        if !surface.dirty && (surface.entity.is_some() || cells.is_empty()) { return; }
        surface.dirty = false;
        if let Some(id) = surface.entity.take() {
            terrain.object_colliders.remove(&id);
            commands.entity(id).despawn();
        }
        if cells.is_empty() { return; }
        let mesh = surface.mesh(cells, &palette);
        let id = commands.spawn((Owned, MeshMaterial3d(material.0.clone()), surface.pose)).id();
        surface.entity = Some(id);
        surface.register(&mut terrain, &mesh);
        commands.entity(id).insert(Mesh3d(meshes.add(mesh)));
    };
    for plant in &mut stand.plants {
        update(&mut plant.surface, &plant.cells);
        for part in &mut plant.pieces { update(&mut part.surface, &part.cells); }
    }
}
