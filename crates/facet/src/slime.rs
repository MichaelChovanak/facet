//! Slime: the first enemy. Its body is a little density field (metaballs)
//! re-meshed every frame with marching cubes, the same algorithm as the
//! world, at a finer 10 cm cell, so it's made of the same faceted stuff.
//!
//! It oozes: a leading lobe reaches forward, then the body surges after it
//! (movement speed pulses with the reach), with a few bubbles wobbling on
//! top and a flat bottom where it meets the ground. A dark core floats
//! inside the translucent jelly. It wanders, and creeps toward the player
//! when they come close.

use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::creature::Creature;
use crate::lowpoly::MeshBuilder;
use crate::mesher::march;
use crate::player::FirstPerson;

#[derive(Component)]
pub struct Slime {
    /// Overall size (1.0 ≈ 1.2 m long, 0.6 m tall).
    pub size: f32,
    /// Ooze cycle (radians).
    pub phase: f32,
    /// Chases the player inside this range (m).
    pub aggro_range: f32,
    body: Handle<Mesh>,
    core: Entity,
}

/// Shared slime materials.
#[derive(Resource)]
pub struct SlimeAssets {
    pub jelly: Handle<StandardMaterial>,
    pub core: Handle<StandardMaterial>,
}

pub struct SlimePlugin;

impl Plugin for SlimePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, setup_assets).add_systems(Update, (slime_ai, ooze));
    }
}

fn setup_assets(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.insert_resource(SlimeAssets {
        jelly: materials.add(StandardMaterial {
            base_color: Color::srgba(0.38, 0.86, 0.36, 0.72),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.25,
            reflectance: 0.4,
            ..default()
        }),
        core: materials.add(StandardMaterial {
            base_color: Color::srgb(0.10, 0.30, 0.12),
            perceptual_roughness: 0.6,
            ..default()
        }),
    });
}

/// Spawn a slime at `at` (it settles onto the terrain once that's loaded).
pub fn spawn_slime(commands: &mut Commands, meshes: &mut Assets<Mesh>, assets: &SlimeAssets, at: Vec3, size: f32, seed: u32) -> Entity {
    let body = meshes.add(Mesh::from(Sphere::new(0.1)));
    let mut core = MeshBuilder::new();
    core.blob(Vec3::ZERO, Vec3::splat(0.11 * size), 0.15, seed, Color::WHITE, |_| true);
    let core = commands
        .spawn((Mesh3d(meshes.add(core.build())), MeshMaterial3d(assets.core.clone()), Transform::from_xyz(0.0, 0.25 * size, 0.0)))
        .id();
    let jelly = commands
        .spawn((Mesh3d(body.clone()), MeshMaterial3d(assets.jelly.clone()), Transform::IDENTITY, NoFrustumCulling, NotShadowCaster))
        .id();
    let mut creature = Creature::new(at, 8.0, 1.1, seed);
    creature.pause = 0.5;
    commands
        .spawn((
            Name::new("slime"),
            Transform::from_translation(at),
            Visibility::Hidden,
            creature,
            Slime { size, phase: seed as f32, aggro_range: 12.0, body, core },
        ))
        .add_children(&[jelly, core])
        .id()
}

/// Creep toward the player when they're near; otherwise wander.
fn slime_ai(mut slimes: Query<(&Slime, &mut Creature, &Transform)>, players: Query<&Transform, With<FirstPerson>>) {
    let player = players.iter().next().map(|t| t.translation);
    for (slime, mut c, tf) in &mut slimes {
        // Head for a spot just short of the player, not into them.
        c.chase = player.filter(|p| p.distance(tf.translation) < slime.aggro_range).map(|p| {
            let away = (tf.translation - p).with_y(0.0).normalize_or(Vec3::Z);
            p + away * (0.9 + 0.6 * slime.size)
        });
    }
}

/// One metaball: center and radius.
type Ball = (Vec3, f32);

/// The slime's shape at ooze phase `p` (local space: feet at the origin,
/// facing -Z), as metaballs.
fn balls(size: f32, p: f32, t: f32, moving: f32) -> Vec<Ball> {
    let s = size;
    // Reach: 0..1, how far the leading lobe is stretched out.
    let reach = p.sin().max(0.0) * moving;
    let squash = 1.0 - 0.12 * reach;
    let mut b = vec![
        // Body: settles lower and back while the lobe reaches.
        (Vec3::new(0.0, 0.26 * s * squash, 0.1 * s * reach), 0.36 * s),
        // Leading lobe stretches ahead...
        (Vec3::new(0.0, 0.14 * s, -(0.28 + 0.38 * reach) * s), 0.25 * s),
        // ...trailing lobe drags behind.
        (Vec3::new(0.0, 0.1 * s, (0.34 - 0.12 * reach) * s), 0.22 * s),
    ];
    // Bubbles wobbling over the top.
    for k in 0..3 {
        let k = k as f32 * 2.1;
        b.push((
            Vec3::new((t * 1.7 + k).cos() * 0.18 * s, (0.4 + 0.05 * (t * 2.3 + k).sin()) * s, (t * 1.3 + k).sin() * 0.18 * s),
            0.12 * s,
        ));
    }
    b
}

fn field(balls: &[Ball], q: Vec3) -> f32 {
    // Flat underside where it sits on the ground.
    if q.y < 0.0 {
        return -1.0;
    }
    // Spread wide and low: measure height as if it were taller (a squat jelly).
    let q = Vec3::new(q.x, q.y * 1.35, q.z);
    let sum: f32 = balls.iter().map(|(c, r)| r * r / (q.distance_squared(Vec3::new(c.x, c.y * 1.35, c.z)) + 1e-4)).sum();
    sum - 1.0
}

/// Advance the ooze cycle, pulse movement with it, and re-mesh the body.
fn ooze(time: Res<Time>, mut slimes: Query<(&mut Slime, &mut Creature)>, mut cores: Query<&mut Transform>, mut meshes: ResMut<Assets<Mesh>>) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    for (mut slime, mut c) in &mut slimes {
        let moving = (c.velocity.length() / c.speed.max(0.01)).min(1.0).max(if c.target.is_some() || c.chase.is_some() { 1.0 } else { 0.0 });
        // ~0.8 surges per second while moving, a slow wobble at rest.
        slime.phase = (slime.phase + dt * std::f32::consts::TAU * (0.25 + 0.55 * moving)) % std::f32::consts::TAU;
        // Surge forward as the body catches up to the lobe; nearly stop while reaching.
        c.pace = 0.2 + 1.3 * (-slime.phase.cos()).max(0.0);

        let s = slime.size;
        let bs = balls(s, slime.phase, t, moving);
        let cell = 0.1;
        let min = Vec3::new(-0.9, -0.1, -1.2) * s;
        let dims = ((Vec3::new(0.9, 0.8, 1.0) * s - min) / cell).ceil().as_uvec3();
        let tris = march(|q| field(&bs, q), min, dims, cell);
        let mut positions = Vec::with_capacity(tris.len() * 3);
        let mut normals = Vec::with_capacity(tris.len() * 3);
        for [a, b, c] in tris {
            let n = (b - a).cross(c - a).normalize_or_zero().to_array();
            for p in [a, b, c] {
                positions.push(p.to_array());
                normals.push(n);
            }
        }
        if let Some(mut mesh) = meshes.get_mut(&slime.body) {
            mesh.remove_indices();
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
            mesh.remove_attribute(Mesh::ATTRIBUTE_UV_0);
            mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
        }
        // The core rides along inside the body, bobbing.
        if let Ok(mut core) = cores.get_mut(slime.core) {
            core.translation = bs[0].0 + Vec3::Y * 0.03 * s * (t * 3.0).sin();
            core.rotation = Quat::from_rotation_y(t * 0.7) * Quat::from_rotation_x(t * 0.4);
        }
    }
}
