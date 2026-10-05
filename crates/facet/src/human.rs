//! Low-poly humans: procedurally built from faceted parts (no art assets),
//! jointed as a small hierarchy, animated with a walk cycle that blends to
//! idle. Facets are 5-10 cm, finer than the terrain, same flat-shaded style.
//!
//! Rig (model faces -Z, feet at the root's origin):
//!   root ─ pelvis ─┬─ torso ─┬─ head
//!                  │         ├─ shoulder L/R ─ elbow L/R
//!                  └─ hip L/R ─ knee L/R

use bevy::prelude::*;

use crate::combat::{CombatHit, Hittable};
use crate::creature::Creature;
use crate::lowpoly::{MeshBuilder, Rng};

/// How a human looks; pick with [`HumanLook::random`] or set by hand.
#[derive(Clone, Copy, Debug)]
pub struct HumanLook {
    pub skin: Color,
    pub hair: Color,
    pub shirt: Color,
    pub pants: Color,
    pub boots: Color,
    /// Overall scale (1.0 ≈ 1.75 m tall).
    pub height: f32,
}

impl HumanLook {
    pub fn random(rng: &mut Rng) -> Self {
        let skin = rng.pick(&[(0.96, 0.80, 0.67), (0.89, 0.68, 0.52), (0.72, 0.50, 0.35), (0.50, 0.34, 0.24)]);
        let hair = rng.pick(&[(0.22, 0.15, 0.10), (0.08, 0.07, 0.07), (0.80, 0.65, 0.35), (0.55, 0.25, 0.12), (0.62, 0.62, 0.60)]);
        let shirt = rng.pick(&[(0.25, 0.40, 0.70), (0.68, 0.22, 0.20), (0.30, 0.52, 0.30), (0.78, 0.70, 0.52), (0.88, 0.86, 0.80), (0.50, 0.32, 0.58)]);
        let pants = rng.pick(&[(0.36, 0.26, 0.18), (0.20, 0.24, 0.36), (0.32, 0.32, 0.34), (0.38, 0.40, 0.26)]);
        let boots = rng.pick(&[(0.20, 0.14, 0.10), (0.12, 0.10, 0.09)]);
        let c = |(r, g, b): (f32, f32, f32)| Color::srgb(r, g, b);
        Self { skin: c(skin), hair: c(hair), shirt: c(shirt), pants: c(pants), boots: c(boots), height: rng.range(0.92, 1.08) }
    }
}

/// The joints of one human, for the animation system.
#[derive(Component)]
pub struct Human {
    pub phase: f32,
    pelvis: Entity,
    torso: Entity,
    head: Entity,
    shoulders: [Entity; 2],
    elbows: [Entity; 2],
    hips: [Entity; 2],
    knees: [Entity; 2],
    seed: f32,
}

/// The material humans draw with (vertex colors carry the look).
#[derive(Resource)]
pub struct HumanAssets {
    pub material: Handle<StandardMaterial>,
}

pub struct HumanPlugin;

impl Plugin for HumanPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, setup_assets).add_systems(Update, (take_hits, flee, animate_humans));
    }
}

fn setup_assets(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    let material = materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.9, reflectance: 0.1, ..default() });
    commands.insert_resource(HumanAssets { material });
}

const HIP_HEIGHT: f32 = 0.94;
/// Walking and running-away speeds (m/s).
const WALK: f32 = 1.4;
const RUN: f32 = 3.4;

/// Running away from whatever hit them, for `left` more seconds.
#[derive(Component)]
pub struct Flee {
    pub from: Vec3,
    pub left: f32,
}

/// A hit shoves the villager and sends them running.
fn take_hits(mut commands: Commands, mut hits: MessageReader<CombatHit>, mut humans: Query<&mut Creature, With<Human>>) {
    for hit in hits.read() {
        let Ok(mut c) = humans.get_mut(hit.target) else { continue };
        c.knock += hit.push_dir() * 2.5;
        commands.entity(hit.target).insert(Flee { from: hit.from, left: 4.0 });
    }
}

fn flee(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Flee, &mut Creature, &Transform)>) {
    for (e, mut f, mut c, tf) in &mut q {
        f.left -= time.delta_secs();
        if f.left <= 0.0 {
            c.chase = None;
            c.speed = WALK;
            commands.entity(e).remove::<Flee>();
            continue;
        }
        let away = (tf.translation - f.from).with_y(0.0).normalize_or(Vec3::X);
        c.chase = Some(tf.translation + away * 6.0);
        c.speed = RUN;
    }
}

/// Spawn a human standing at `at` (it settles onto the terrain once that's
/// loaded), wandering within `wander_radius`.
pub fn spawn_human(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: &Handle<StandardMaterial>,
    at: Vec3,
    look: HumanLook,
    wander_radius: f32,
    seed: u32,
) -> Entity {
    let mut part = |build: &dyn Fn(&mut MeshBuilder)| {
        let mut b = MeshBuilder::new();
        build(&mut b);
        (Mesh3d(meshes.add(b.build())), MeshMaterial3d(material.clone()))
    };
    let l = look;
    let joint = |commands: &mut Commands, parent: Entity, at: Vec3, mesh: (Mesh3d, MeshMaterial3d<StandardMaterial>)| {
        let e = commands.spawn((Transform::from_translation(at), Visibility::default(), mesh)).id();
        commands.entity(parent).add_child(e);
        e
    };

    let hips_mesh = part(&|b| b.cuboid(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.17, 0.09, 0.1), l.pants));
    let torso_mesh = part(&|b| {
        b.prism(Vec3::ZERO, Vec3::Y * 0.5, 0.155, 0.205, 7, 0.62, l.shirt);
        b.prism(Vec3::Y * 0.47, Vec3::Y * 0.55, 0.058, 0.052, 6, 1.0, l.skin); // neck
    });
    let head_mesh = part(&|b| {
        let c = Vec3::Y * 0.12;
        b.blob(c, Vec3::new(0.105, 0.125, 0.115), 0.06, 7, l.skin, |_| true);
        // Hair: a slightly larger cap over the top and back of the head.
        b.blob(c + Vec3::new(0.0, 0.015, 0.012), Vec3::new(0.118, 0.13, 0.125), 0.08, 11, l.hair, |u| u.y > 0.15 || (u.z > 0.35 && u.y > -0.45));
        for x in [-0.04, 0.04] {
            b.cuboid(c + Vec3::new(x, 0.01, -0.108), Vec3::new(0.014, 0.01, 0.006), Color::srgb(0.08, 0.07, 0.07));
        }
    });
    let upper_arm = part(&|b| b.prism(Vec3::ZERO, Vec3::Y * -0.29, 0.058, 0.048, 6, 1.0, l.shirt));
    let forearm = part(&|b| {
        b.prism(Vec3::ZERO, Vec3::Y * -0.25, 0.046, 0.038, 6, 1.0, l.skin);
        b.blob(Vec3::Y * -0.29, Vec3::new(0.04, 0.055, 0.03), 0.05, 3, l.skin, |_| true);
    });
    let thigh = part(&|b| b.prism(Vec3::ZERO, Vec3::Y * -0.45, 0.085, 0.064, 7, 1.0, l.pants));
    let shin = part(&|b| {
        b.prism(Vec3::ZERO, Vec3::Y * -0.41, 0.062, 0.05, 7, 1.0, l.pants);
        b.cuboid(Vec3::new(0.0, -0.45, -0.04), Vec3::new(0.055, 0.04, 0.115), l.boots);
    });

    let root = commands
        .spawn((
            Name::new("human"),
            Transform::from_translation(at).with_scale(Vec3::splat(l.height)),
            Visibility::Hidden,
            Creature::new(at, wander_radius, WALK, seed),
            Hittable { radius: 0.28, height: 1.75 },
        ))
        .id();
    let pelvis = joint(commands, root, Vec3::Y * HIP_HEIGHT, hips_mesh);
    let torso = joint(commands, pelvis, Vec3::Y * 0.07, torso_mesh);
    let head = joint(commands, torso, Vec3::Y * 0.52, head_mesh);
    let mut shoulders = [root; 2];
    let mut elbows = [root; 2];
    let mut hips = [root; 2];
    let mut knees = [root; 2];
    for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        shoulders[i] = joint(commands, torso, Vec3::new(0.235 * side, 0.45, 0.0), upper_arm.clone());
        elbows[i] = joint(commands, shoulders[i], Vec3::Y * -0.29, forearm.clone());
        hips[i] = joint(commands, pelvis, Vec3::new(0.095 * side, -0.02, 0.0), thigh.clone());
        knees[i] = joint(commands, hips[i], Vec3::Y * -0.45, shin.clone());
    }
    commands.entity(root).insert(Human { phase: 0.0, pelvis, torso, head, shoulders, elbows, hips, knees, seed: seed as f32 * 0.618 });
    root
}

/// Walk cycle driven by the creature's speed, blending to a breathing idle.
fn animate_humans(time: Res<Time>, mut humans: Query<(&mut Human, &Creature)>, mut joints: Query<&mut Transform, Without<Human>>) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    for (mut h, c) in &mut humans {
        let speed = c.velocity.length();
        // One stride (two steps) per ~1.5 m.
        h.phase = (h.phase + speed * dt * std::f32::consts::TAU / 1.5) % std::f32::consts::TAU;
        let walk = (speed / 1.2).min(1.0);
        let p = h.phase;
        let breathe = (t * 1.7 + h.seed).sin();

        let set = |joints: &mut Query<&mut Transform, Without<Human>>, e: Entity, rot: Quat| {
            if let Ok(mut tf) = joints.get_mut(e) {
                tf.rotation = rot;
            }
        };
        if let Ok(mut tf) = joints.get_mut(h.pelvis) {
            tf.translation.y = HIP_HEIGHT - 0.015 * walk + 0.035 * walk * (2.0 * p).cos().abs();
            tf.rotation = Quat::from_rotation_y(0.08 * walk * p.sin());
        }
        set(&mut joints, h.torso, Quat::from_rotation_y(-0.12 * walk * p.sin()) * Quat::from_rotation_x(0.04 * walk + 0.01 * breathe));
        // Idle: a slow look around.
        let look = (t * 0.31 + h.seed).sin() * 0.35 * (1.0 - walk);
        set(&mut joints, h.head, Quat::from_rotation_y(look) * Quat::from_rotation_x(-0.03 * walk));
        for i in 0..2 {
            let leg = p + i as f32 * std::f32::consts::PI;
            // Legs swing forward (+x rotation moves the foot toward -Z); the
            // knee folds while the leg comes through, straight when planted.
            set(&mut joints, h.hips[i], Quat::from_rotation_x(0.5 * walk * leg.sin()));
            let fold = (leg + 1.2).sin().max(0.0);
            set(&mut joints, h.knees[i], Quat::from_rotation_x(-(0.05 + 0.95 * fold) * walk - 0.03));
            // Arms swing opposite to the leg on the same side.
            let side = if i == 0 { -1.0 } else { 1.0 };
            set(&mut joints, h.shoulders[i], Quat::from_rotation_z(0.07 * side) * Quat::from_rotation_x(-0.45 * walk * leg.sin() + 0.02 * breathe));
            set(&mut joints, h.elbows[i], Quat::from_rotation_x(0.2 + 0.35 * walk));
        }
    }
}
