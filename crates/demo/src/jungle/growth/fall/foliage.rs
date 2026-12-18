//! Flexible tissue on a falling piece of wood. Only wood has hard contacts.
//! Surface voxels on fronds can move relative to the wood under load. Local
//! constraints keep adjacent samples together while a spring pulls each
//! sample back toward its unloaded shape. Distances are in metres.

use super::{near_ground, STEP, VOXEL, Part, Tissue, woody, floor, key, world};
use bevy::{mesh::VertexAttributeValues, prelude::*};
use facet::{Terrain, mat};
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct Elasticity {
    // Restoring acceleration per metre, velocity damping per second,
    // and the maximum upward acceleration a leaf can transmit at contact.
    stiffness: f32,
    damping: f32,
    support: f32,
}

const LEAF: Elasticity = Elasticity { stiffness: 48., damping: 9., support: 12. };
const BLOOM: Elasticity = Elasticity { stiffness: 26., damping: 7., support: 6. };

struct Node {
    rest: Vec3,
    displacement: Vec3,
    velocity: Vec3,
    point: Vec3,
    material: Elasticity,
}

#[derive(Default)]
pub(super) struct Foliage {
    nodes: Vec<Node>,
    index: HashMap<IVec3, usize>,
    links: Vec<(usize, usize)>,
    vertices: Vec<(usize, usize, Vec3)>,
    pub mesh: Handle<Mesh>,
    pub(super) active: bool,
}

impl Foliage {
    pub fn new(cells: &Tissue, species: usize, center: Vec3, stiffness: f32) -> Self {
        let mut skin = Self::default();
        let mut samples = cells.iter().filter_map(|(&g, &(_, m))| (!woody(species, m)).then_some(g)).collect::<Vec<_>>();
        samples.sort_by_key(key);
        for g in samples {
            let mut material = if mat::is_bloom(cells[&g].1) { BLOOM } else { LEAF };
            material.stiffness *= stiffness;
            material.damping *= stiffness.sqrt();
            let i = skin.nodes.len();
            for d in [IVec3::X, IVec3::Y, IVec3::Z] {
                if let Some(&j) = skin.index.get(&(g - d)) { skin.links.push((i, j)); }
            }
            skin.index.insert(g, i);
            skin.nodes.push(Node {
                rest: world(g) - center, displacement: Vec3::ZERO, velocity: Vec3::ZERO,
                point: Vec3::ZERO, material,
            });
        }
        skin
    }

    // A marching-cubes vertex lies along a grid edge with one solid
    // endpoint. All faces sharing it must follow that same sample.
    pub fn bind(&mut self, cells: &Tissue, center: Vec3, positions: &[[f32; 3]]) {
        for (i, &xyz) in positions.iter().enumerate() {
            let rest = Vec3::from(xyz);
            let solid = super::super::field::endpoint(cells, rest + center);
            if let Some(&node) = self.index.get(&solid) { self.vertices.push((i, node, rest)); }
        }
    }

    pub fn update_mesh(&self, meshes: &mut Assets<Mesh>, rotation: Quat) {
        if !self.active { return; }
        let Some(mut mesh) = meshes.get_mut(&self.mesh) else { return };
        let Some(VertexAttributeValues::Float32x3(positions)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) else { return };
        let inverse = rotation.inverse();
        for &(i, node, rest) in &self.vertices {
            positions[i] = (rest + inverse * self.nodes[node].displacement).to_array();
        }
        mesh.compute_flat_normals();
    }

    pub(super) fn inherit_bend(&mut self, bent: &HashMap<IVec3, Vec3>) {
        if bent.is_empty() { return; }
        for (g, &i) in &self.index {
            if let Some(&offset) = bent.get(g) {
                self.nodes[i].displacement = offset;
                self.active = true;
            }
        }
    }

    pub fn frozen(&self) -> HashMap<IVec3, Vec3> {
        if !self.active { return HashMap::new(); }
        self.index.iter().map(|(&g, &i)| (g, self.nodes[i].displacement)).collect()
    }
}

impl Part {
    // Called once per physics step, outside the iterative rigid contact
    // solver. Repeating this impulse on every iteration would make a
    // canopy progressively stiffer as the solver gains iterations.
    pub(super) fn bend(&mut self, terrain: &Terrain) {
        let skin = &mut self.foliage;
        if skin.nodes.is_empty() { return; }
        let mut force = Vec3::ZERO;
        let mut torque = Vec3::ZERO;
        let mut awake = false;
        for node in &mut skin.nodes {
            let r = self.rotation * node.rest;
            let base = self.position + r;
            let params = node.material;
            node.velocity -= (node.displacement * params.stiffness + node.velocity * params.damping) * STEP;
            node.point = base + node.displacement + node.velocity * STEP;
            if !near_ground(terrain,node.point) { continue; }
            let depth = floor(terrain, node.point) - node.point.y;
            if depth <= 0. { continue; }
            awake = true;
            let relative = self.velocity + self.spin.cross(r) + node.velocity;
            let j = ((depth * params.stiffness - relative.y * params.damping).max(0.) * STEP)
                .min(params.support * STEP);
            let impulse = (Vec3::Y - relative.with_y(0.).clamp_length_max(1.) * 0.24) * j;
            force += impulse;
            torque += r.cross(impulse);
            // Stop at the soil, letting the leaf tip drag while the branch
            // continues down. Energy stored in the spring lifts it again.
            node.point.y += depth;
            node.point -= relative.with_y(0.).clamp_length_max(4.) * (0.24 * STEP);
        }
        if !awake && !skin.active { return; }
        // A bottomed-out leaf can buckle. Limit force across the whole
        // canopy as well as per sample so large rosettes cannot act as a prop.
        let scale = (0.35 * 9.81 * STEP / (force.y * self.inv_mass).max(1e-8)).min(1.);
        self.velocity += force * (self.inv_mass * scale);
        self.spin += torque * (self.inv_inertia * scale);
        for _ in 0..3 {
            for &(i, j) in &skin.links {
                let d = skin.nodes[i].point - skin.nodes[j].point;
                let correction = d * (0.37 * (1. - VOXEL / d.length().max(1e-6)));
                skin.nodes[i].point -= correction;
                skin.nodes[j].point += correction;
            }
        }
        for node in &mut skin.nodes {
            if near_ground(terrain,node.point) { node.point.y = node.point.y.max(floor(terrain, node.point)); }
            let delta = node.point - (self.position + self.rotation * node.rest);
            node.velocity = ((delta - node.displacement) / STEP).clamp_length_max(12.);
            node.displacement = delta;
        }
        skin.active = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jungle::growth::balance::Break;
    use facet::{MeshSettings, Palette, generate::Flat};
    use std::sync::Arc;

    #[test]
    fn a_frond_yields_under_load_and_springs_back_when_lifted() {
        let mut terrain = Terrain::new(Arc::new(Flat { height: 0.1 }), MeshSettings { voxel_size: VOXEL, interpolation: 1. });
        terrain.load_now(IVec3::ZERO, &Palette::default());
        let tip = IVec3::new(4, 1, 4);
        let wood = tip + IVec3::Y;
        let hinge = Break { layer: 0, pivot: Vec3::ZERO, direction: Vec3::X };
        let rebound = |stiffness| {
            let cells = Tissue::from([(wood, (60, mat::PLANT_BARK)), (tip, (48, mat::PLANT_LEAF))]);
            let mut part = Part::new(hinge.pivot, cells, super::super::Release::Hinge(hinge), 32, stiffness);
            part.spin = Vec3::ZERO;
            part.velocity = Vec3::ZERO;
            part.position.y -= 0.25;
            part.bend(&terrain);
            assert!(part.velocity.y > 0. && part.velocity.y < 9.81 * STEP);
            assert_eq!(part.probes.len(), 1);
            let offsets = part.foliage.frozen();
            assert!(offsets[&tip].y > 0.2 && !offsets.contains_key(&wood));
            part.position.y += 1.;
            // Start the free oscillation from rest at maximum deflection.
            part.foliage.nodes[0].velocity = Vec3::ZERO;
            for _ in 0..15 { part.bend(&terrain); }
            let early = part.foliage.nodes[0].displacement.y;
            for _ in 0..480 { part.bend(&terrain); }
            assert!(part.foliage.nodes[0].displacement.length() < 0.001);
            early
        };
        assert!(rebound(0.5) > rebound(2.));
    }
}
