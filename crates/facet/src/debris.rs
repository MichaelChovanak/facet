//! Particle bursts: pieces of the world that came loose (`Terrain::debris`,
//! see `query`) and anything sent as a [`Burst`] (a dead creature) fly apart
//! into tumbling cubes in their own colors, which fall, bounce on the
//! terrain and shrink away.

use bevy::light::NotShadowCaster;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use crate::lowpoly::{Rng, hash};
use crate::palette::Palette;
use crate::terrain::{Terrain, TerrainSet};

/// At most this many particles per piece; bigger pieces get bigger cubes.
const MAX_PARTICLES: usize = 900;
const GRAVITY: f32 = 9.8;

/// Burst these points into particles (each its own color): a dead creature,
/// or anything else that should fly apart. `size` is the spacing of the
/// points (it sets the cube size, like a voxel for terrain debris).
#[derive(Message, Clone, Debug)]
pub struct Burst {
    pub points: Vec<(Vec3, Color)>,
    pub size: f32,
}

#[derive(Component)]
pub struct Particle {
    velocity: Vec3,
    spin: Vec3,
    life: f32,
    max_life: f32,
    size: f32,
}

#[derive(Resource, Default)]
struct DebrisAssets {
    cube: Handle<Mesh>,
    /// One material per color (keyed by its sRGB bytes).
    materials: HashMap<[u8; 4], Handle<StandardMaterial>>,
}

pub struct DebrisPlugin;

impl Plugin for DebrisPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DebrisAssets>()
            .add_message::<Burst>()
            .add_systems(Startup, setup)
            // Bursts sent late in a frame (deaths, in `PostUpdate`) are
            // picked up at the start of the next.
            .add_systems(Update, (loose_terrain, burst, fly).chain().after(TerrainSet));
    }
}

fn setup(mut assets: ResMut<DebrisAssets>, mut meshes: ResMut<Assets<Mesh>>) {
    assets.cube = meshes.add(Cuboid::from_length(1.0));
}

/// Pieces of terrain that came loose burst in their materials' colors.
fn loose_terrain(mut terrain: ResMut<Terrain>, palette: Res<Palette>, mut bursts: MessageWriter<Burst>) {
    let voxel = terrain.voxel_size();
    for piece in std::mem::take(&mut terrain.debris) {
        bursts.write(Burst { points: piece.samples.iter().map(|&(p, m)| (p, palette.look(m).top)).collect(), size: voxel });
    }
}

/// Turn every burst into particles.
fn burst(mut commands: Commands, mut bursts: MessageReader<Burst>, mut assets: ResMut<DebrisAssets>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for b in bursts.read() {
        let n = b.points.len();
        if n == 0 {
            continue;
        }
        let center = b.points.iter().map(|(p, _)| *p).sum::<Vec3>() / n as f32;
        let stride = n.div_ceil(MAX_PARTICLES);
        // Each particle stands for `stride` points' worth of material.
        let size = b.size * (stride as f32).cbrt().min(1.6);
        let mut rng = Rng((hash(center) * 1e6) as u32 | 1);
        // Small pieces pop; big ones (a whole treetop) burst outward harder.
        let force = 1.0 + 0.6 * (n as f32).log10();
        for &(p, color) in b.points.iter().step_by(stride) {
            let key = color.to_srgba().to_u8_array();
            let material = assets
                .materials
                .entry(key)
                .or_insert_with(|| materials.add(StandardMaterial { base_color: color, perceptual_roughness: 1.0, ..default() }))
                .clone();
            let jitter = Vec3::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
            let out = (p - center).normalize_or(jitter.normalize_or(Vec3::Y));
            let velocity = out * rng.range(0.4, 1.0) * force + Vec3::Y * rng.range(0.5, 2.0) + jitter * 0.6;
            let life = rng.range(1.2, 2.4);
            commands.spawn((
                Mesh3d(assets.cube.clone()),
                MeshMaterial3d(material),
                Transform::from_translation(p + jitter * b.size * 0.5).with_scale(Vec3::splat(size)),
                Particle { velocity, spin: jitter * 6.0, life, max_life: life, size },
                NotShadowCaster,
            ));
        }
    }
}
/// Fall, bounce off the terrain, tumble, and shrink away at the end.
fn fly(mut commands: Commands, time: Res<Time>, terrain: Res<Terrain>, mut q: Query<(Entity, &mut Particle, &mut Transform)>) {
    let dt = time.delta_secs().min(0.05);
    for (e, mut p, mut tf) in &mut q {
        p.life -= dt;
        if p.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        p.velocity.y -= GRAVITY * dt;
        let next = tf.translation + p.velocity * dt;
        if terrain.density(next) > 0.0 {
            // Bounce off whatever it hit, losing most of its speed.
            let n = terrain.normal(next);
            let into = p.velocity.dot(n);
            if into < 0.0 {
                p.velocity -= n * into * 1.35;
            }
            p.velocity *= 0.55;
            p.spin *= 0.5;
        } else {
            tf.translation = next;
        }
        let spin = p.spin * dt;
        tf.rotate(Quat::from_scaled_axis(spin));
        let fade = (p.life / (p.max_life * 0.35)).min(1.0);
        tf.scale = Vec3::splat(p.size * fade);
    }
}
