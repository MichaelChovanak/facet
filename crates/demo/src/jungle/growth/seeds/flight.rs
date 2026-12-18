//! Show the dispersal performed during sleep as the mist clears. A flight's
//! destination is already in the seed bank, independent of frame rate.
use super::super::{Stand, Surface, Tissue, field::Owned};
use crate::jungle::{Replay, Visit};
use bevy::prelude::*;
use facet::{Palette, terrain::TerrainMaterial};

#[derive(Component)]
pub(in crate::jungle) struct Flight {
    pub start: Vec3,
    pub impact: Vec3,
    pub end: Vec3,
    pub fruit: bool,
    pub age: f32,
}

impl Flight {
    fn position(&self) -> Vec3 {
        let t = self.age.clamp(0., 1.);
        if self.fruit {
            if t < 0.72 {
                return self.start.lerp(self.impact, (t / 0.72).powi(2));
            }
            let k = (t - 0.72) / 0.28;
            return self.impact.lerp(self.end, k)
                + Vec3::Y * (0.15 * (k * std::f32::consts::TAU).sin().abs() * (1. - k));
        }
        let arc = (std::f32::consts::PI * t).sin();
        let breeze = (self.end - self.start).cross(Vec3::Y).normalize_or_zero();
        self.start.lerp(self.end, t) + arc * (Vec3::Y * 0.65 + breeze * (0.24 * (t * 12.).sin()))
    }
}

pub(in crate::jungle) fn disperse(
    mut commands: Commands,
    mut stand: ResMut<Stand>,
    time: Res<Time>,
    visit: Res<Visit>,
    replay: Option<Res<Replay>>,
    palette: Res<Palette>,
    material: Res<TerrainMaterial>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut flying: Query<(Entity, &mut Flight, &mut Transform)>,
) {
    if visit.sleep.is_some_and(|elapsed| elapsed < 0.97) {
        return;
    }
    let dt = if replay.is_some() { 0.12 } else { time.delta_secs() * 0.67 };
    for (id, mut seed, mut pose) in &mut flying {
        seed.age += dt;
        if seed.age >= 1. {
            commands.entity(id).despawn();
        } else {
            pose.translation = seed.position();
        }
    }
    let flights = std::mem::take(&mut stand.nursery.flights);
    if flights.is_empty() || replay.is_some_and(|r| !r.recording) {
        return;
    }
    // Two tiny fields per batch, shared by every visible seed and fruit.
    let mut template = |density, color| {
        let cells = Tissue::from([(IVec3::ZERO, (density, color))]);
        Mesh3d(meshes.add(Surface::default().mesh(&cells, &palette)))
    };
    let light = template(25, 92);
    let heavy = template(74, 90);
    for seed in flights {
        let mesh = if seed.fruit { &heavy } else { &light };
        commands.spawn((
            Owned,
            mesh.clone(),
            MeshMaterial3d(material.0.clone()),
            Transform::from_translation(seed.start),
            seed,
        ));
    }
}
