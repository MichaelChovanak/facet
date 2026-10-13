//! Particle bursts: pieces of the world that came loose (`Terrain::debris`,
//! see `query`) and anything sent as a [`Burst`] (a dead creature) fly apart
//! into tumbling cubes in their own colors, which fall, bounce on the
//! terrain and shrink away. Pieces someone broke off are also reported
//! as [`Broken`] (what `inventory` gathers).

use bevy::light::NotShadowCaster;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use crate::field::MaterialId;
use crate::lowpoly::{Rng, hash};
use crate::palette::Palette;
use crate::query::Debris;
use crate::terrain::{Terrain, TerrainSet};

/// At most this many particles per piece; bigger pieces get bigger cubes.
const MAX_PARTICLES: usize = 900;
/// At most about this many particles alive at once: as it fills, bursts
/// thin out into fewer, bigger cubes (a strong slash's spray stays cheap).
const MAX_LIVE: usize = 2500;
/// Even a thinned burst gets at least this many.
const MIN_PER_BURST: usize = 24;
const GRAVITY: f32 = 9.8;

/// Burst these points into particles (each its own color): a dead creature,
/// or anything else that should fly apart. `size` is the spacing of the
/// points (it sets the cube size, like a voxel for terrain debris).
#[derive(Message, Clone, Debug)]
pub struct Burst {
    pub points: Vec<(Vec3, Color)>,
    pub size: f32,
}

/// A slash's force: pale motes that fly out from the swept blade, shrink
/// away over their last `fade` seconds, and stop at any surface they meet.
#[derive(Message, Clone, Debug)]
pub struct Streak {
    /// Where each mote starts, and how long (s) it flies.
    pub points: Vec<(Vec3, f32)>,
    pub velocity: Vec3,
    pub fade: f32,
    pub size: f32,
}

/// `by` broke these off the world: (material, samples) each.
#[derive(Message, Clone, Debug)]
pub struct Broken {
    pub by: Entity,
    pub materials: Vec<(MaterialId, u32)>,
}

/// What each owned piece's owner broke, tallied by material.
pub fn broken(pieces: &[Debris]) -> Vec<Broken> {
    let mut out: Vec<Broken> = Vec::new();
    for piece in pieces {
        let Some(by) = piece.by else { continue };
        let k = match out.iter().position(|b| b.by == by) {
            Some(k) => k,
            None => {
                out.push(Broken { by, materials: Vec::new() });
                out.len() - 1
            }
        };
        let tally = &mut out[k].materials;
        for &(_, m) in &piece.samples {
            match tally.iter_mut().find(|(t, _)| *t == m) {
                Some((_, n)) => *n += 1,
                None => tally.push((m, 1)),
            }
        }
    }
    out
}

/// Turning loose terrain into bursts (and [`Broken`] reports).
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct DebrisSet;

/// The color of slash trails.
const STREAK: Color = Color::WHITE;

#[derive(Component)]
pub struct Particle {
    velocity: Vec3,
    spin: Vec3,
    life: f32,
    size: f32,
    /// Shrinks away over its last this many seconds.
    fade: f32,
    /// 1 for falling debris, 0 for a slash's force (which flies straight
    /// and stops at the first surface).
    gravity: f32,
}

#[derive(Resource, Default)]
struct DebrisAssets {
    cube: Handle<Mesh>,
    streak: Handle<StandardMaterial>,
    /// One material per color (keyed by its sRGB bytes).
    materials: HashMap<[u8; 4], Handle<StandardMaterial>>,
}

pub struct DebrisPlugin;

impl Plugin for DebrisPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DebrisAssets>()
            .add_message::<Burst>()
            .add_message::<Streak>()
            .add_message::<Broken>()
            .add_systems(Startup, setup)
            // Bursts sent late in a frame (deaths, in `PostUpdate`) are
            // picked up at the start of the next.
            .add_systems(Update, (loose_terrain.in_set(DebrisSet), burst, streak, fly).chain().after(TerrainSet));
    }
}

fn setup(mut assets: ResMut<DebrisAssets>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    assets.cube = meshes.add(Cuboid::from_length(1.0));
    // Unlit: trails glow the same whichever way they face.
    assets.streak = materials.add(StandardMaterial { base_color: STREAK, unlit: true, ..default() });
}

/// Pieces of terrain that came loose, and material cut away by a carve,
/// burst in their materials' colors.
fn loose_terrain(mut terrain: ResMut<Terrain>, palette: Res<Palette>, mut bursts: MessageWriter<Burst>, mut broke: MessageWriter<Broken>) {
    let _t = crate::profile::scope("debris: loose_terrain");
    let voxel = terrain.voxel_size();
    let mut pieces = std::mem::take(&mut terrain.debris);
    pieces.append(&mut terrain.carved);
    broke.write_batch(broken(&pieces));
    for piece in pieces {
        bursts.write(Burst { points: piece.samples.iter().map(|&(p, m)| (p, palette.look(m).top)).collect(), size: voxel });
    }
}

/// Turn every burst into particles.
fn burst(
    mut commands: Commands,
    mut bursts: MessageReader<Burst>,
    mut assets: ResMut<DebrisAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    live: Query<(), With<Particle>>,
) {
    let _t = crate::profile::scope("debris: burst");
    let mut room = MAX_LIVE.saturating_sub(live.iter().len());
    for b in bursts.read() {
        let n = b.points.len();
        if n == 0 {
            continue;
        }
        let center = b.points.iter().map(|(p, _)| *p).sum::<Vec3>() / n as f32;
        let wanted = MAX_PARTICLES.min(room).max(MIN_PER_BURST);
        let stride = n.div_ceil(wanted);
        room = room.saturating_sub(n.div_ceil(stride));
        // Each particle stands for `stride` points' worth of material.
        let size = b.size * (stride as f32).cbrt().min(3.0);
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
                Particle { velocity, spin: jitter * 6.0, life, size, fade: life * 0.35, gravity: 1.0 },
                NotShadowCaster,
            ));
        }
    }
}
/// Send a slash's force flying out as motes.
fn streak(mut commands: Commands, mut streaks: MessageReader<Streak>, assets: Res<DebrisAssets>) {
    let _t = crate::profile::scope("debris: streak");
    for s in streaks.read() {
        let Some(&(first, _)) = s.points.first() else { continue };
        let mut rng = Rng((hash(first) * 1e6) as u32 | 1);
        for &(p, life) in &s.points {
            let jitter = Vec3::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
            let size = s.size * rng.range(0.6, 1.2);
            commands.spawn((
                Mesh3d(assets.cube.clone()),
                MeshMaterial3d(assets.streak.clone()),
                Transform::from_translation(p + jitter * s.size).with_scale(Vec3::splat(size)),
                Particle { velocity: s.velocity * rng.range(0.9, 1.1) + jitter * 0.5, spin: jitter * 10.0, life, size, fade: s.fade, gravity: 0.0 },
                NotShadowCaster,
            ));
        }
    }
}

/// Fall, bounce off the terrain, tumble, and shrink away at the end.
fn fly(mut commands: Commands, time: Res<Time>, terrain: Res<Terrain>, mut q: Query<(Entity, &mut Particle, &mut Transform)>) {
    let _t = crate::profile::scope("debris: fly");
    let dt = time.delta_secs().min(0.05);
    let voxel = terrain.voxel_size();
    for (e, mut p, mut tf) in &mut q {
        p.life -= dt;
        if p.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        p.velocity.y -= GRAVITY * p.gravity * dt;
        let next = tf.translation + p.velocity * dt;
        // The nearest sample is plenty to tell when a cube lands.
        let inside = terrain.sample((next / voxel).round().as_ivec3()).is_some_and(|(q, _)| q > 0);
        if inside && p.gravity == 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        if inside {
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
        let fade = (p.life / p.fade).min(1.0);
        tf.scale = Vec3::splat(p.size * fade);
    }
}
