//! Beasts: wolves, bats, rats, boars and toads. They hunt like slimes (`hunt`: wild ones go
//! for the player, the Core's mobs and the Core; the Core's own go for wild
//! things in its Domain and wait at their respawn point otherwise), each
//! with an attack that reads before it lands:
//!
//! - **Wolf** (on the ground, a `Creature`): a quick trot, legs in diagonal
//!   pairs. In reach it **crouches** (0.35 s, head down, tracking its prey
//!   but not for the last moment), **leaps** (its jaws bite whatever they
//!   pass), and **lands**. Wolves come in packs.
//! - **Bat** (in the air, its own flight): flits about over its prey,
//!   weaving. In reach it **hangs** (0.3 s, wings beating faster),
//!   **swoops** in a straight line at it, and **climbs** away. Small, quick,
//!   fragile; they come in swarms.
//! - **Rat** (on the ground): a wolf in miniature, the gentlest of them: a
//!   short crouch, a **jump** up at you with a nip, and back down. Quick and
//!   frail; they come in twos and threes, and teach you the wolf's leap.
//! - **Boar** (on the ground): slow and tough. In reach (well off: it
//!   charges from afar) it **paws** the ground (a long tell, head down),
//!   then **charges** in a straight line, on well past where you stood, and
//!   skids to a stop. A hard hit; a sidestep beats it. Between charges it
//!   backs off to line up the next.
//! - **Toad** (on the ground): keeps its distance (backing off if you come
//!   close). In reach it **swells** its throat, then **spits** a glob that
//!   arcs to where you were ([`Spit`]): keep moving, or go and get it.
//!
//! A beast's body is a few posed pieces (`BeastParts`): the trunk, and legs
//! or wings, animated from its motion and its attack.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::combat::{CombatHit, Foe, Hittable};
use crate::creature::{Creature, CreatureSet};
use crate::debris::Burst;
use crate::dungeon::Mob;
use crate::lowpoly::{MeshBuilder, Rng};
use crate::inventory::{Drops, Item};
use crate::bestiary::Breed;
use crate::stats::{DamageSet, Died, Health, Stats};
use crate::terrain::Terrain;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeastKind {
    Wolf,
    Bat,
    Rat,
    Boar,
    Toad,
}

impl BeastKind {
    /// Its breed, for its stats.
    pub fn breed(self) -> Breed {
        match self {
            BeastKind::Wolf => Breed::Wolf,
            BeastKind::Bat => Breed::Bat,
            BeastKind::Rat => Breed::Rat,
            BeastKind::Boar => Breed::Boar,
            BeastKind::Toad => Breed::Toad,
        }
    }

    /// How far (m) its attack starts from.
    fn strike_range(self) -> f32 {
        match self {
            BeastKind::Wolf => 2.6,
            BeastKind::Bat => 3.0,
            BeastKind::Rat => 2.0,
            // (A charge, from well off.)
            BeastKind::Boar => 7.0,
            // (A spit.)
            BeastKind::Toad => 11.0,
        }
    }

    /// Seconds of each beat: the tell, the strike, the recovery.
    fn beats(self) -> [f32; 3] {
        match self {
            BeastKind::Wolf => [0.35, 0.28, 0.35],
            BeastKind::Bat => [0.3, 0.3, 0.5],
            BeastKind::Rat => [0.28, 0.25, 0.3],
            BeastKind::Boar => [0.75, 0.6, 0.6],
            BeastKind::Toad => [0.55, 0.15, 0.5],
        }
    }

    /// Seconds before it can attack again.
    fn rest(self) -> f32 {
        match self {
            BeastKind::Wolf => 1.0,
            BeastKind::Bat => 0.8,
            BeastKind::Rat => 0.9,
            BeastKind::Boar => 1.8,
            BeastKind::Toad => 2.2,
        }
    }

    /// Damage at average STR.
    fn bite(self) -> f32 {
        match self {
            BeastKind::Wolf => 12.0,
            BeastKind::Bat => 5.0,
            BeastKind::Rat => 4.0,
            BeastKind::Boar => 16.0,
            BeastKind::Toad => 9.0,
        }
    }

    /// How high its middle is (m, at size 1).
    fn body_height(self) -> f32 {
        match self {
            BeastKind::Wolf | BeastKind::Boar => 0.6,
            BeastKind::Bat => 0.0,
            BeastKind::Rat => 0.2,
            BeastKind::Toad => 0.3,
        }
    }

    /// A walker's strike: how far past its aim it carries on (m, at size
    /// 1), and the furthest it goes. None: it stays put (a spitter).
    fn lunge(self) -> Option<(f32, f32)> {
        match self {
            BeastKind::Wolf => Some((0.4, 3.5)),
            BeastKind::Rat => Some((0.15, 2.2)),
            BeastKind::Boar => Some((2.5, 9.0)),
            BeastKind::Bat | BeastKind::Toad => None,
        }
    }

    /// Where its bite (or tusks) are, `t` through the strike; None if it
    /// strikes from afar.
    fn jaws(self, here: Vec3, facing: Quat, size: f32, t: f32) -> Option<Vec3> {
        let ahead = facing * Vec3::NEG_Z;
        match self {
            BeastKind::Wolf => Some(here + (Vec3::Y * 0.75 + ahead * 0.7) * size),
            BeastKind::Bat => Some(here),
            // Jumping up at you.
            BeastKind::Rat => Some(here + (Vec3::Y * (0.2 + RAT_JUMP * (std::f32::consts::PI * t).sin()) + ahead * 0.3) * size),
            BeastKind::Boar => Some(here + (Vec3::Y * 0.5 + ahead * 0.85) * size),
            BeastKind::Toad => None,
        }
    }

    /// A walker's usual top speed (m/s): its trot.
    fn trot(self) -> f32 {
        match self {
            BeastKind::Rat => 4.6,
            BeastKind::Boar => 2.4,
            BeastKind::Toad => 1.8,
            _ => 4.2,
        }
    }

    /// A quadruped's hips (front left, front right, back left, back right).
    fn hips(self) -> [Vec3; 4] {
        match self {
            BeastKind::Rat => [Vec3::new(-0.06, 0.14, -0.1), Vec3::new(0.06, 0.14, -0.1), Vec3::new(-0.06, 0.14, 0.12), Vec3::new(0.06, 0.14, 0.12)],
            BeastKind::Boar => [Vec3::new(-0.15, 0.42, -0.32), Vec3::new(0.15, 0.42, -0.32), Vec3::new(-0.15, 0.42, 0.36), Vec3::new(0.15, 0.42, 0.36)],
            _ => [Vec3::new(-0.11, 0.62, -0.26), Vec3::new(0.11, 0.62, -0.26), Vec3::new(-0.11, 0.6, 0.3), Vec3::new(0.11, 0.6, 0.3)],
        }
    }

    /// Its colors (fur or skin, and blood), for the bits knocked off it.
    fn colors(self) -> [Color; 2] {
        let blood = Color::srgb(0.55, 0.1, 0.08);
        match self {
            BeastKind::Wolf => [Color::srgb(0.45, 0.43, 0.44), blood],
            BeastKind::Bat => [Color::srgb(0.24, 0.18, 0.16), blood],
            BeastKind::Rat => [Color::srgb(0.38, 0.34, 0.31), blood],
            BeastKind::Boar => [Color::srgb(0.3, 0.22, 0.16), blood],
            BeastKind::Toad => [Color::srgb(0.4, 0.48, 0.22), Color::srgb(0.75, 0.8, 0.3)],
        }
    }
}

/// How high a rat jumps at you (m, at size 1).
const RAT_JUMP: f32 = 0.55;
/// A toad keeps this far from its prey (m)...
const TOAD_KEEP: f32 = 8.0;
/// ...and a boar this far, to line up its next charge (so each comes with
/// a run-up, not point-blank).
const BOAR_KEEP: f32 = 5.0;
/// A toad's spit flies this fast (m/s, along the way)...
const SPIT_SPEED: f32 = 11.0;
/// ...and falls like this (m/s²).
const SPIT_FALL: f32 = 9.8;

/// Into the tell (0..1), the aim stops following the prey: a quick step
/// aside then dodges.
const AIM_LOCK: f32 = 0.7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beat {
    /// The tell: a wolf crouches, a bat hangs and beats harder.
    Tell,
    /// The leap / swoop.
    Strike,
    /// Landing / climbing away.
    Recover,
}

#[derive(Clone, Copy, Debug)]
pub struct Pounce {
    pub beat: Beat,
    /// Progress through the beat, 0..1.
    pub t: f32,
    pub target: Entity,
    /// Where it goes for (world).
    pub aim: Vec3,
    /// Where it set out from (the strike's start).
    pub from: Vec3,
    /// The blow has landed (once a pounce).
    pub landed: bool,
}

/// The posed pieces of a beast's body.
#[derive(Clone, Copy, Debug)]
pub struct BeastParts {
    pub trunk: Entity,
    /// Wolf, rat, boar: front left, front right, back left, back right.
    /// Bat: the two wings in the first two. Toad: its throat first.
    /// (`Entity::PLACEHOLDER` where it has none.)
    pub limbs: [Entity; 4],
}

#[derive(Component, Clone, Debug)]
pub struct Beast {
    pub kind: BeastKind,
    pub size: f32,
    /// Notices prey this far off.
    pub aggro: f32,
    pub prey: Option<Entity>,
    pub pounce: Option<Pounce>,
    /// Seconds until it can attack again.
    pub cooldown: f32,
    /// Where a flier hangs about with nothing to hunt (its respawn point,
    /// for the Core's).
    pub home: Vec3,
    /// A flier's velocity.
    pub velocity: Vec3,
    /// Gait / wingbeat phase.
    pub phase: f32,
    pub parts: BeastParts,
    pub seed: u32,
    /// The body knocked about by blows.
    pub flinch: crate::debris::Flinch,
}

#[derive(Resource, Clone)]
pub struct BeastAssets {
    pub material: Handle<StandardMaterial>,
    /// The Core's own: pale, its color.
    pub mob_material: Handle<StandardMaterial>,
    /// A toad's spit.
    pub spit_mesh: Handle<Mesh>,
    pub spit_material: Handle<StandardMaterial>,
}

pub struct BeastPlugin;

impl Plugin for BeastPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, setup_assets)
            .add_systems(Update, (take_hits, hunt, pounce, fly_spit).chain().before(CreatureSet))
            .add_systems(Update, (fly, pose).chain().after(CreatureSet))
            .add_systems(PostUpdate, beasts_die.after(DamageSet));
    }
}

fn setup_assets(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let mut spit = MeshBuilder::new();
    spit.blob(Vec3::ZERO, Vec3::new(0.09, 0.08, 0.11), 0.15, 3, Color::WHITE, |_| true);
    commands.insert_resource(BeastAssets {
        spit_mesh: meshes.add(spit.build()),
        spit_material: materials.add(StandardMaterial {
            base_color: Color::srgb(0.7, 0.85, 0.2),
            emissive: LinearRgba::rgb(0.25, 0.35, 0.02),
            perceptual_roughness: 0.3,
            ..default()
        }),
        material: materials.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.9, reflectance: 0.1, ..default() }),
        mob_material: materials.add(StandardMaterial {
            base_color: Color::srgb(0.72, 0.9, 1.0),
            emissive: LinearRgba::rgb(0.04, 0.09, 0.14),
            perceptual_roughness: 0.8,
            ..default()
        }),
    });
}

/// A wolf's stats by size: quick and biting hard, but not much to it.
fn wolf_stats(size: f32) -> Stats {
    let stat = |v: f32| v.round().max(1.0) as u32;
    Stats::new(stat(10.0 * size), stat(14.0), stat(5.0 * size))
}

/// Spawn a wolf at `at` (it settles onto the terrain once that's loaded),
/// one of the Core's if `mob`.
pub fn spawn_wolf(commands: &mut Commands, meshes: &mut Assets<Mesh>, assets: &BeastAssets, at: Vec3, size: f32, seed: u32, mob: bool) -> Entity {
    let mut rng = Rng(seed.wrapping_mul(2_654_435_761) | 1);
    let fur = rng.pick(&[(0.48, 0.47, 0.50), (0.50, 0.42, 0.34), (0.32, 0.31, 0.33), (0.72, 0.71, 0.69), (0.42, 0.36, 0.30)]);
    let fur = Color::srgb(fur.0, fur.1, fur.2);
    let (trunk_mesh, front, back) = wolf_meshes(fur, seed);
    let material = if mob { assets.mob_material.clone() } else { assets.material.clone() };
    let mut piece = |commands: &mut Commands, mesh: Mesh, at: Vec3| commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone()), Transform::from_translation(at))).id();
    let trunk = piece(commands, trunk_mesh, Vec3::ZERO);
    let legs = [
        piece(commands, front.clone(), Vec3::new(-0.11, 0.62, -0.26)),
        piece(commands, front, Vec3::new(0.11, 0.62, -0.26)),
        piece(commands, back.clone(), Vec3::new(-0.11, 0.6, 0.3)),
        piece(commands, back, Vec3::new(0.11, 0.6, 0.3)),
    ];
    let mut c = Creature::new(at, 6.0, 4.2, seed);
    c.pause = rng.range(0.2, 1.5);
    let stats = wolf_stats(size);
    let beast = Beast { kind: BeastKind::Wolf, size, aggro: 14.0, prey: None, pounce: None, cooldown: 0.0, home: at, velocity: Vec3::ZERO, phase: 0.0, parts: BeastParts { trunk, limbs: legs }, seed, flinch: Default::default() };
    let e = commands
        .spawn((
            Name::new("wolf"),
            Transform::from_translation(at).with_scale(Vec3::splat(size)),
            Visibility::Hidden,
            c,
            beast,
            // (Its middle: 0.43 of the height up, at the torso.)
            Hittable { radius: 0.38 * size, height: 1.4 * size },
            Foe,
            crate::flash::Flashes,
            stats,
            Health::full(stats.max_health()),
            // Its pelt (two off a big one).
            Drops(vec![(Item::Hide, (size * 1.5).round().max(1.0) as u32)]),
        ))
        .add_children(&[trunk])
        .add_children(&legs)
        .id();
    if mob {
        commands.entity(e).insert(Mob { species: crate::dungeon::Species::Wolf });
    }
    e
}

/// The wolf's trunk (torso, neck, head, tail: one piece) and its front and
/// back legs (each hanging from its hip, foot at the ground). Faces -Z.
fn wolf_meshes(fur: Color, seed: u32) -> (Mesh, Mesh, Mesh) {
    let dark = fur.mix(&Color::BLACK, 0.35);
    let pale = fur.mix(&Color::WHITE, 0.4);
    let ink = Color::srgb(0.06, 0.05, 0.05);
    let eye = Color::srgb(0.95, 0.78, 0.25);
    let mut t = MeshBuilder::new();
    // Body: haunch, barrel, deep chest.
    t.blob(Vec3::new(0.0, 0.6, 0.3), Vec3::new(0.17, 0.19, 0.2), 0.08, seed, fur, |_| true);
    t.prism(Vec3::new(0.0, 0.6, 0.28), Vec3::new(0.0, 0.63, -0.18), 0.17, 0.21, 7, 1.15, fur);
    t.blob(Vec3::new(0.0, 0.6, -0.24), Vec3::new(0.2, 0.24, 0.22), 0.08, seed + 1, fur, |_| true);
    // A thick ruff round the neck.
    t.blob(Vec3::new(0.0, 0.74, -0.38), Vec3::new(0.17, 0.18, 0.15), 0.12, seed + 7, fur.mix(&dark, 0.3), |_| true);
    // A darker saddle along the back, a pale belly.
    t.blob(Vec3::new(0.0, 0.7, 0.02), Vec3::new(0.12, 0.08, 0.3), 0.06, seed + 2, dark, |u| u.y > 0.1);
    t.blob(Vec3::new(0.0, 0.5, -0.08), Vec3::new(0.11, 0.07, 0.24), 0.05, seed + 3, pale, |u| u.y < -0.1);
    // Neck and head, held forward and up.
    t.prism(Vec3::new(0.0, 0.68, -0.32), Vec3::new(0.0, 0.83, -0.5), 0.15, 0.11, 7, 1.0, fur);
    t.blob(Vec3::new(0.0, 0.86, -0.56), Vec3::new(0.135, 0.12, 0.15), 0.06, seed + 4, fur, |_| true);
    // Muzzle, tapering to a black nose.
    t.prism(Vec3::new(0.0, 0.83, -0.62), Vec3::new(0.0, 0.79, -0.86), 0.075, 0.04, 6, 0.9, pale);
    t.blob(Vec3::new(0.0, 0.8, -0.87), Vec3::splat(0.028), 0.0, seed + 5, ink, |_| true);
    for x in [-1.0f32, 1.0] {
        // Ears: tall, pointed.
        t.prism(Vec3::new(0.065 * x, 0.94, -0.53), Vec3::new(0.085 * x, 1.08, -0.5), 0.038, 0.004, 4, 0.5, dark);
        // Yellow eyes.
        t.blob(Vec3::new(0.05 * x, 0.9, -0.66), Vec3::new(0.018, 0.012, 0.012), 0.0, seed + 6, eye, |_| true);
    }
    // Tail: bushy, hanging back and down.
    t.prism(Vec3::new(0.0, 0.66, 0.42), Vec3::new(0.0, 0.5, 0.78), 0.06, 0.095, 6, 1.0, fur);
    t.prism(Vec3::new(0.0, 0.5, 0.78), Vec3::new(0.0, 0.36, 0.94), 0.095, 0.02, 6, 1.0, dark);
    // A leg, from its hip (the piece's origin) down to the paw.
    let leg = |knee: f32, color: Color| {
        let mut l = MeshBuilder::new();
        let k = Vec3::new(0.0, -0.3, knee);
        l.prism(Vec3::ZERO, k, 0.085, 0.055, 6, 1.0, color);
        l.prism(k, Vec3::new(0.0, -0.58, 0.0), 0.05, 0.036, 6, 1.0, color);
        l.blob(Vec3::new(0.0, -0.6, -0.03), Vec3::new(0.048, 0.03, 0.065), 0.05, 9, dark, |_| true);
        l.build()
    };
    (t.build(), leg(-0.03, fur), leg(0.05, fur))
}

/// A bat's stats: fragile, very quick.
fn bat_stats() -> Stats {
    Stats::new(6, 18, 1)
}

/// Spawn a bat at `at` (in the air), one of the Core's if `mob`.
pub fn spawn_bat(commands: &mut Commands, meshes: &mut Assets<Mesh>, assets: &BeastAssets, at: Vec3, size: f32, seed: u32, mob: bool) -> Entity {
    let (body, wing) = bat_meshes(seed);
    let material = if mob { assets.mob_material.clone() } else { assets.material.clone() };
    let trunk = commands.spawn((Mesh3d(meshes.add(body)), MeshMaterial3d(material.clone()), Transform::default())).id();
    let wing = meshes.add(wing);
    let left = commands.spawn((Mesh3d(wing.clone()), MeshMaterial3d(material.clone()), Transform::from_xyz(-0.05, 0.02, 0.0))).id();
    let right = commands.spawn((Mesh3d(wing), MeshMaterial3d(material), Transform::from_xyz(0.05, 0.02, 0.0).with_scale(Vec3::new(-1.0, 1.0, 1.0)))).id();
    let stats = bat_stats();
    // (It hangs about over home: a little below where it starts.)
    let beast = Beast { kind: BeastKind::Bat, size, aggro: 16.0, prey: None, pounce: None, cooldown: 0.0, home: at - Vec3::Y * 1.5, velocity: Vec3::ZERO, phase: seed as f32, parts: BeastParts { trunk, limbs: [left, right, left, right] }, seed, flinch: Default::default() };
    let e = commands
        .spawn((
            Name::new("bat"),
            Transform::from_translation(at).with_scale(Vec3::splat(size)),
            Visibility::default(),
            beast,
            // (Its middle is where it is: no height.)
            Hittable { radius: 0.3 * size, height: 0.0 },
            Foe,
            crate::flash::Flashes,
            stats,
            Health::full(stats.max_health()),
            NotShadowCaster,
            Drops(vec![(Item::Wing, 1)]),
        ))
        .add_children(&[trunk, left, right])
        .id();
    if mob {
        commands.entity(e).insert(Mob { species: crate::dungeon::Species::Bat });
    }
    e
}

/// A bat's body (furry, with big ears and a snub face) and its left wing (a
/// membrane on finger struts, from the shoulder out along -X; the right is
/// mirrored). Faces -Z.
fn bat_meshes(seed: u32) -> (Mesh, Mesh) {
    let fur = Color::srgb(0.24, 0.18, 0.16);
    let skin = Color::srgb(0.16, 0.12, 0.12);
    let eye = Color::srgb(0.9, 0.25, 0.2);
    let mut b = MeshBuilder::new();
    b.blob(Vec3::new(0.0, 0.0, 0.02), Vec3::new(0.06, 0.055, 0.09), 0.1, seed, fur, |_| true);
    b.blob(Vec3::new(0.0, 0.02, -0.08), Vec3::new(0.045, 0.042, 0.042), 0.08, seed + 1, fur, |_| true);
    for x in [-1.0f32, 1.0] {
        b.prism(Vec3::new(0.025 * x, 0.05, -0.08), Vec3::new(0.045 * x, 0.11, -0.07), 0.022, 0.002, 4, 0.5, skin);
        b.blob(Vec3::new(0.02 * x, 0.03, -0.115), Vec3::splat(0.009), 0.0, seed + 2, eye, |_| true);
    }
    // Little feet trailing behind.
    b.prism(Vec3::new(0.0, -0.02, 0.1), Vec3::new(0.0, -0.03, 0.15), 0.015, 0.008, 4, 1.0, skin);
    // The wing: shoulder, elbow, wrist; three fingers splay from the wrist;
    // the membrane spans between them and back to the body.
    let mut w = MeshBuilder::new();
    let (shoulder, elbow, wrist) = (Vec3::ZERO, Vec3::new(-0.12, 0.03, -0.02), Vec3::new(-0.22, 0.04, 0.0));
    let tips = [Vec3::new(-0.36, 0.02, 0.03), Vec3::new(-0.32, 0.0, 0.12), Vec3::new(-0.22, -0.01, 0.17)];
    let trail = Vec3::new(-0.05, -0.01, 0.12);
    for (a, c) in [(shoulder, elbow), (elbow, wrist)] {
        w.prism(a, c, 0.012, 0.009, 4, 1.0, skin);
    }
    for tip in tips {
        w.prism(wrist, tip, 0.006, 0.002, 3, 1.0, skin);
    }
    // Membrane panels, both faces (it's thin).
    let skin_panel = skin.mix(&Color::srgb(0.35, 0.18, 0.16), 0.5);
    let outline = [shoulder, elbow, wrist, tips[0], tips[1], tips[2], trail];
    let hub = (wrist + trail) * 0.5;
    for i in 0..outline.len() {
        let (a, c) = (outline[i], outline[(i + 1) % outline.len()]);
        w.tri(a, c, hub, hub + Vec3::Y, skin_panel);
        w.tri(a, c, hub, hub - Vec3::Y, skin_panel);
    }
    (b.build(), w.build())
}

/// Spawn a walking beast (a `Creature`) of `kind` at `at`: `pieces` are its
/// trunk and then its limbs (each placed where it hangs from), its stats
/// its breed's at level 1 (a `bestiary::Level` sets them by distance).
#[allow(clippy::too_many_arguments)]
fn spawn_walker(commands: &mut Commands, meshes: &mut Assets<Mesh>, assets: &BeastAssets, kind: BeastKind, at: Vec3, size: f32, seed: u32, pieces: Vec<(Mesh, Vec3)>, hittable: Hittable) -> Entity {
    let mut parts: Vec<Entity> =
        pieces.into_iter().map(|(mesh, at)| commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(assets.material.clone()), Transform::from_translation(at))).id()).collect();
    let trunk = parts.remove(0);
    let mut limbs = [Entity::PLACEHOLDER; 4];
    for (l, e) in limbs.iter_mut().zip(&parts) {
        *l = *e;
    }
    let mut c = Creature::new(at, 6.0, kind.trot(), seed);
    c.pause = Rng(seed | 1).range(0.2, 1.5);
    let stats = kind.breed().stats(1, size);
    let beast = Beast { kind, size, aggro: 14.0, prey: None, pounce: None, cooldown: 0.0, home: at, velocity: Vec3::ZERO, phase: 0.0, parts: BeastParts { trunk, limbs }, seed, flinch: Default::default() };
    commands
        .spawn((
            Name::new(kind.breed().name().to_lowercase()),
            Transform::from_translation(at).with_scale(Vec3::splat(size)),
            Visibility::Hidden,
            c,
            beast,
            hittable,
            Foe,
            crate::flash::Flashes,
            stats,
            Health::full(stats.max_health()),
        ))
        .add_children(&[trunk])
        .add_children(&parts)
        .id()
}

/// A quadruped's leg, from its hip (the piece's origin) down to the foot
/// `length` below: thigh, knee bent `knee` (m, + back), shin, and a foot.
fn leg_mesh(length: f32, thick: f32, knee: f32, color: Color, foot: Color) -> Mesh {
    let mut l = MeshBuilder::new();
    let k = Vec3::new(0.0, -0.5 * length, knee);
    l.prism(Vec3::ZERO, k, thick, thick * 0.65, 6, 1.0, color);
    l.prism(k, Vec3::new(0.0, -0.96 * length, 0.0), thick * 0.6, thick * 0.45, 6, 1.0, color);
    l.blob(Vec3::new(0.0, -length, -0.2 * thick), Vec3::new(0.55, 0.35, 0.75) * thick, 0.05, 9, foot, |_| true);
    l.build()
}

/// Spawn a rat at `at` (it settles onto the terrain once that's loaded).
pub fn spawn_rat(commands: &mut Commands, meshes: &mut Assets<Mesh>, assets: &BeastAssets, at: Vec3, size: f32, seed: u32) -> Entity {
    let mut rng = Rng(seed.wrapping_mul(2_654_435_761) | 1);
    let fur = rng.pick(&[(0.38, 0.34, 0.31), (0.3, 0.27, 0.25), (0.45, 0.4, 0.34), (0.25, 0.24, 0.24)]);
    let fur = Color::srgb(fur.0, fur.1, fur.2);
    let pink = Color::srgb(0.85, 0.55, 0.55);
    let ink = Color::srgb(0.05, 0.04, 0.04);
    let mut t = MeshBuilder::new();
    // A plump body, a pointed head, round pink ears, a long bare tail.
    t.blob(Vec3::new(0.0, 0.18, 0.02), Vec3::new(0.09, 0.055, 0.17), 0.1, seed, fur, |_| true);
    t.blob(Vec3::new(0.0, 0.2, -0.16), Vec3::new(0.06, 0.025, 0.08), 0.06, seed + 1, fur, |_| true);
    t.prism(Vec3::new(0.0, 0.19, -0.21), Vec3::new(0.0, 0.17, -0.3), 0.04, 0.012, 6, 0.9, fur.mix(&pink, 0.3));
    t.blob(Vec3::new(0.0, 0.17, -0.305), Vec3::splat(0.012), 0.0, seed + 2, pink, |_| true);
    // Yellow front teeth.
    t.prism(Vec3::new(0.0, 0.16, -0.28), Vec3::new(0.0, 0.135, -0.285), 0.008, 0.004, 4, 1.0, Color::srgb(0.9, 0.8, 0.45));
    for x in [-1.0f32, 1.0] {
        t.blob(Vec3::new(0.045 * x, 0.26, -0.15), Vec3::new(0.03, 0.0, 0.01), 0.0, seed + 3, pink, |_| true);
        t.blob(Vec3::new(0.035 * x, 0.22, -0.22), Vec3::splat(0.011), 0.0, seed + 4, ink, |_| true);
    }
    t.prism(Vec3::new(0.0, 0.16, 0.18), Vec3::new(0.0, 0.07, 0.42), 0.02, 0.008, 5, 1.0, pink);
    t.prism(Vec3::new(0.0, 0.07, 0.42), Vec3::new(0.05, 0.02, 0.6), 0.008, 0.003, 4, 1.0, pink);
    let front = leg_mesh(0.14, 0.028, -0.01, fur, pink);
    let back = leg_mesh(0.14, 0.035, 0.03, fur, pink);
    let hips = BeastKind::Rat.hips();
    let pieces = vec![(t.build(), Vec3::ZERO), (front.clone(), hips[0]), (front, hips[1]), (back.clone(), hips[2]), (back, hips[3])];
    spawn_walker(commands, meshes, assets, BeastKind::Rat, at, size, seed, pieces, Hittable { radius: 0.2 * size, height: 0.45 * size })
}

/// Spawn a boar at `at` (it settles onto the terrain once that's loaded).
pub fn spawn_boar(commands: &mut Commands, meshes: &mut Assets<Mesh>, assets: &BeastAssets, at: Vec3, size: f32, seed: u32) -> Entity {
    let mut rng = Rng(seed.wrapping_mul(2_654_435_761) | 1);
    let hide = rng.pick(&[(0.3, 0.22, 0.16), (0.24, 0.2, 0.18), (0.36, 0.27, 0.2)]);
    let hide = Color::srgb(hide.0, hide.1, hide.2);
    let dark = hide.mix(&Color::BLACK, 0.45);
    let snout = Color::srgb(0.55, 0.4, 0.38);
    let ivory = Color::srgb(0.92, 0.88, 0.75);
    let ink = Color::srgb(0.05, 0.04, 0.04);
    let mut t = MeshBuilder::new();
    // A barrel body under a high, bristly hump, the head held low.
    t.blob(Vec3::new(0.0, 0.62, 0.08), Vec3::new(0.28, 0.3, 0.5), 0.1, seed, hide, |_| true);
    t.blob(Vec3::new(0.0, 0.76, -0.24), Vec3::new(0.26, 0.24, 0.26), 0.1, seed + 1, hide.mix(&dark, 0.3), |_| true);
    t.blob(Vec3::new(0.0, 0.93, -0.05), Vec3::new(0.06, 0.09, 0.45), 0.2, seed + 2, dark, |_| true);
    t.prism(Vec3::new(0.0, 0.66, -0.42), Vec3::new(0.0, 0.5, -0.82), 0.21, 0.12, 7, 1.1, hide);
    t.blob(Vec3::new(0.0, 0.48, -0.86), Vec3::new(0.1, 0.085, 0.04), 0.0, seed + 3, snout, |_| true);
    for x in [-1.0f32, 1.0] {
        // Tusks curling up from the jaw.
        t.prism(Vec3::new(0.09 * x, 0.44, -0.78), Vec3::new(0.16 * x, 0.62, -0.9), 0.036, 0.005, 5, 1.0, ivory);
        t.prism(Vec3::new(0.12 * x, 0.74, -0.5), Vec3::new(0.19 * x, 0.84, -0.44), 0.06, 0.006, 4, 0.5, dark);
        t.blob(Vec3::new(0.1 * x, 0.64, -0.67), Vec3::splat(0.018), 0.0, seed + 4, ink, |_| true);
    }
    t.prism(Vec3::new(0.0, 0.7, 0.56), Vec3::new(0.02, 0.56, 0.66), 0.03, 0.01, 4, 1.0, dark);
    let leg = leg_mesh(0.42, 0.1, 0.03, hide, dark);
    let hips = BeastKind::Boar.hips();
    let pieces = vec![(t.build(), Vec3::ZERO), (leg.clone(), hips[0]), (leg.clone(), hips[1]), (leg.clone(), hips[2]), (leg, hips[3])];
    let e = spawn_walker(commands, meshes, assets, BeastKind::Boar, at, size, seed, pieces, Hittable { radius: 0.45 * size, height: 1.1 * size });
    commands.entity(e).insert(Drops(vec![(Item::Hide, (size * 2.0).round().max(1.0) as u32)]));
    e
}

/// Where a toad's throat hangs (it swells as it gets ready to spit).
const THROAT: Vec3 = Vec3::new(0.0, 0.17, -0.34);

/// Spawn a toad at `at` (it settles onto the terrain once that's loaded).
pub fn spawn_toad(commands: &mut Commands, meshes: &mut Assets<Mesh>, assets: &BeastAssets, at: Vec3, size: f32, seed: u32) -> Entity {
    let mut rng = Rng(seed.wrapping_mul(2_654_435_761) | 1);
    let skin = rng.pick(&[(0.4, 0.48, 0.22), (0.45, 0.42, 0.2), (0.32, 0.42, 0.25)]);
    let skin = Color::srgb(skin.0, skin.1, skin.2);
    let wart = skin.mix(&Color::BLACK, 0.3);
    let belly = Color::srgb(0.85, 0.82, 0.55);
    let eye = Color::srgb(0.95, 0.7, 0.15);
    let ink = Color::srgb(0.05, 0.04, 0.04);
    let mut t = MeshBuilder::new();
    // Squat and warty, a wide flat head, bulging eyes, legs folded under.
    t.blob(Vec3::new(0.0, 0.25, 0.02), Vec3::new(0.3, 0.21, 0.32), 0.14, seed, skin, |_| true);
    t.blob(Vec3::new(0.0, 0.17, 0.0), Vec3::new(0.26, 0.1, 0.28), 0.05, seed + 1, belly, |u| u.y < -0.2);
    t.blob(Vec3::new(0.0, 0.29, -0.25), Vec3::new(0.24, 0.14, 0.17), 0.1, seed + 2, skin, |_| true);
    for k in 0..7u32 {
        let a = k as f32 * 2.4;
        t.blob(Vec3::new(0.18 * a.sin(), 0.42, 0.12 * a.cos()), Vec3::splat(0.035), 0.1, seed + 10 + k, wart, |_| true);
    }
    for x in [-1.0f32, 1.0] {
        t.blob(Vec3::new(0.13 * x, 0.42, -0.27), Vec3::splat(0.06), 0.05, seed + 3, skin, |_| true);
        t.blob(Vec3::new(0.14 * x, 0.45, -0.31), Vec3::splat(0.035), 0.0, seed + 4, eye, |_| true);
        t.blob(Vec3::new(0.145 * x, 0.455, -0.335), Vec3::new(0.012, 0.022, 0.012), 0.0, seed + 5, ink, |_| true);
        // Back legs folded at the sides; front legs propping it up.
        t.blob(Vec3::new(0.27 * x, 0.13, 0.14), Vec3::new(0.1, 0.1, 0.19), 0.1, seed + 6, skin, |_| true);
        t.prism(Vec3::new(0.18 * x, 0.2, -0.2), Vec3::new(0.23 * x, 0.02, -0.3), 0.05, 0.03, 5, 1.0, skin);
        t.blob(Vec3::new(0.24 * x, 0.01, -0.33), Vec3::new(0.06, 0.02, 0.06), 0.0, seed + 7, skin, |_| true);
    }
    let mut throat = MeshBuilder::new();
    throat.blob(Vec3::ZERO, Vec3::new(0.11, 0.07, 0.09), 0.05, seed + 8, belly, |_| true);
    let pieces = vec![(t.build(), Vec3::ZERO), (throat.build(), THROAT)];
    spawn_walker(commands, meshes, assets, BeastKind::Toad, at, size, seed, pieces, Hittable { radius: 0.35 * size, height: 0.6 * size })
}

/// A toad's spit in flight: it arcs down as it goes, and splashes on what
/// it meets: the one it was spat at, or the ground.
#[derive(Component, Clone, Copy, Debug)]
pub struct Spit {
    velocity: Vec3,
    target: Entity,
    damage: f32,
    age: f32,
}

/// The velocity that lobs spit from `from` to land on `to` (at
/// `SPIT_SPEED` along the way, falling as it goes).
fn lob(from: Vec3, to: Vec3) -> Vec3 {
    let flight = (from.distance(to) / SPIT_SPEED).max(0.05);
    (to - from) / flight + Vec3::Y * 0.5 * SPIT_FALL * flight
}

/// Spit flies on; it splashes on whoever it was spat at (if they're still
/// where it gets to) or on the ground.
fn fly_spit(
    mut commands: Commands,
    time: Res<Time>,
    terrain: Option<Res<Terrain>>,
    mut spits: Query<(Entity, &mut Spit, &mut Transform)>,
    targets: Query<(&GlobalTransform, Option<&Hittable>)>,
    mut hits: MessageWriter<CombatHit>,
    mut bursts: MessageWriter<Burst>,
) {
    let dt = time.delta_secs().min(0.05);
    let colors = BeastKind::Toad.colors();
    for (e, mut s, mut tf) in &mut spits {
        s.age += dt;
        s.velocity.y -= SPIT_FALL * dt;
        let (here, step) = (tf.translation, s.velocity * dt);
        let dir = s.velocity.normalize_or_zero();
        let struck = targets.get(s.target).ok().and_then(|(ttf, h)| {
            let center = aim_point(ttf.translation(), h);
            let reach = h.map_or(0.4, |h| h.radius) + 0.2;
            (crate::query::segment_distance(here, here + step, center, center).0 <= reach).then_some(center)
        });
        if let Some(center) = struck {
            hits.write(CombatHit { target: s.target, dir, point: center, from: here, damage: s.damage, crit: false, technique: false, by: None });
        }
        let landed = terrain.as_ref().is_some_and(|t| t.raycast(here, step.normalize_or(Vec3::NEG_Y), step.length() + 0.05).is_some());
        if struck.is_some() || landed || s.age > 3.0 {
            bursts.write(crate::debris::spray(here, -dir, &colors, 10, 0.04));
            commands.entity(e).despawn();
            continue;
        }
        tf.translation += step;
    }
}

/// Hits knock beasts back (a flier tumbles further), jolt their bodies and
/// knock a few bits off.
fn take_hits(mut hits: MessageReader<CombatHit>, mut beasts: Query<(&mut Beast, Option<&mut Creature>)>, mut bursts: MessageWriter<Burst>) {
    for hit in hits.read() {
        let Ok((mut b, c)) = beasts.get_mut(hit.target) else { continue };
        let push = hit.push_dir();
        b.flinch.knock(push, hit.damage * 1.5);
        let colors = b.kind.colors();
        bursts.write(crate::debris::spray(hit.point - push * 0.15, push, &colors, 6, 0.035 * b.size));
        match c {
            Some(mut c) => c.knock += push * 2.5,
            None => b.velocity += push * 5.0 + Vec3::Y * 1.5,
        }
    }
}

/// A mob this close to its respawn point (m) is home.
const HOME_SLACK: f32 = 0.7;

/// Pick prey; a walker heads for it (a toad to its distance from it; or
/// home, for the Core's own), a flier remembers it for `fly`.
fn hunt(mut beasts: Query<(&mut Beast, Option<&mut Creature>, &Transform, Has<Mob>)>, hunting: crate::hunt::Hunting) {
    let hunt = hunting.survey();
    for (mut b, c, tf, mob) in &mut beasts {
        let here = tf.translation;
        let prey = hunt.prey(here, mob, b.aggro);
        b.prey = prey.map(|(e, _)| e);
        let Some(mut c) = c else { continue };
        if b.pounce.is_some() {
            continue;
        }
        // Run in to just short of it (a toad: keep off, and spit; a boar:
        // keep off, and charge).
        let keep = match b.kind {
            BeastKind::Toad => TOAD_KEEP,
            BeastKind::Boar => BOAR_KEEP,
            _ => 0.9 * b.size,
        };
        c.chase = prey.map(|(_, p)| p + (here - p).with_y(0.0).normalize_or(Vec3::Z) * keep);
        if mob && c.chase.is_none() && (c.home - here).with_y(0.0).length() > HOME_SLACK {
            c.chase = Some(c.home);
        }
    }
}

/// Where to go for on a target: its middle (things without a body: a little
/// above their feet).
fn aim_point(at: Vec3, hittable: Option<&Hittable>) -> Vec3 {
    hittable.map_or(at + Vec3::Y * 0.9, |h| h.center(at))
}

/// Attacks: start one when prey is in reach, run its beats, land the blow
/// (a toad spits). (A flier's moves through the beats are `fly`'s; a
/// walker's are here.)
#[allow(clippy::type_complexity)]
fn pounce(
    mut commands: Commands,
    assets: Option<Res<BeastAssets>>,
    time: Res<Time>,
    mut beasts: Query<(&mut Beast, Option<&mut Creature>, &Transform, &Stats)>,
    prey: Query<(&GlobalTransform, Option<&Hittable>, Option<&crate::player::FirstPerson>), With<Health>>,
    mut hits: MessageWriter<CombatHit>,
) {
    let dt = time.delta_secs().min(0.05);
    for (mut b, mut c, tf, stats) in &mut beasts {
        b.cooldown = (b.cooldown - dt).max(0.0);
        let here = tf.translation;
        let kind = b.kind;
        let body = here + Vec3::Y * kind.body_height() * b.size;
        let Some(mut p) = b.pounce else {
            // Ready, and its prey in reach: the tell.
            let (Some(target), true) = (b.prey, b.cooldown <= 0.0) else { continue };
            let Ok((ptf, hittable, fp)) = prey.get(target) else { continue };
            let aim = aim_point(ptf.translation(), hittable);
            if fp.is_some_and(|f| f.flying) || (aim - body).length() > kind.strike_range() * b.size.max(1.0) {
                continue;
            }
            b.pounce = Some(Pounce { beat: Beat::Tell, t: 0.0, target, aim, from: here, landed: false });
            continue;
        };
        let beats = kind.beats();
        let i = p.beat as usize;
        p.t += dt / beats[i];
        // Track it through most of the tell.
        if p.beat == Beat::Tell && p.t < AIM_LOCK {
            if let Ok((ptf, hittable, _)) = prey.get(p.target) {
                p.aim = aim_point(ptf.translation(), hittable);
            }
        }
        // A toad spits as its strike begins, at where it last saw its prey.
        if p.beat == Beat::Strike && !p.landed && kind == BeastKind::Toad {
            p.landed = true;
            if let Some(assets) = assets.as_ref() {
                let mouth = here + (Vec3::Y * 0.3 + tf.rotation * Vec3::NEG_Z * 0.4) * b.size;
                commands.spawn((
                    Spit { velocity: lob(mouth, p.aim), target: p.target, damage: kind.bite() * stats.might(), age: 0.0 },
                    Mesh3d(assets.spit_mesh.clone()),
                    MeshMaterial3d(assets.spit_material.clone()),
                    Transform::from_translation(mouth).with_scale(Vec3::splat(b.size.max(1.0))),
                    NotShadowCaster,
                ));
            }
        }
        // The jaws find it during the strike.
        if p.beat == Beat::Strike && !p.landed
            && let Some(jaws) = kind.jaws(here, tf.rotation, b.size, p.t)
        {
            if let Ok((ptf, hittable, fp)) = prey.get(p.target) {
                let center = aim_point(ptf.translation(), hittable);
                let reach = hittable.map_or(0.4, |h| h.radius) + 0.35 * b.size.max(1.0);
                if jaws.distance(center) <= reach && !fp.is_some_and(|f| f.flying) {
                    p.landed = true;
                    let dir = (center - here).normalize_or_zero();
                    hits.write(CombatHit { target: p.target, dir, point: center, from: here, damage: kind.bite() * stats.might(), crit: false, technique: false, by: None });
                }
            }
        }
        // A walker: stand and crouch, leap (or charge) along the line, land
        // (a toad stays put).
        if let Some(c) = c.as_mut() {
            c.driven = true;
            let to = (p.aim - p.from).with_y(0.0);
            let dir = to.normalize_or(Vec3::NEG_Z);
            if p.beat == Beat::Tell {
                c.yaw = (-dir.x).atan2(-dir.z);
            }
            c.velocity = match (p.beat, kind.lunge()) {
                (Beat::Tell, _) | (_, None) => Vec3::ZERO,
                // Far enough to carry its jaws through the aim (a boar: on
                // well past it).
                (Beat::Strike, Some((past, most))) => dir * ((to.length() + past * b.size).clamp(0.5, most) / beats[1]),
                (Beat::Recover, _) => c.velocity * (-8.0 * dt).exp(),
            };
        }
        if p.t >= 1.0 {
            p.t = 0.0;
            match p.beat {
                Beat::Tell => {
                    p.beat = Beat::Strike;
                    p.from = here;
                }
                Beat::Strike => p.beat = Beat::Recover,
                Beat::Recover => {
                    b.pounce = None;
                    b.cooldown = kind.rest();
                    if let Some(c) = c.as_mut() {
                        c.driven = false;
                    }
                    continue;
                }
            }
        }
        b.pounce = Some(p);
    }
}

/// How high a bat cruises over its prey (or its home), and its speed.
const CRUISE: f32 = 1.8;
const BAT_SPEED: f32 = 5.5;

/// Bats fly: weave about over their prey (or home, or where they are),
/// hang, swoop through the aim, climb away. They keep off the ground and
/// out of walls.
fn fly(time: Res<Time>, terrain: Res<Terrain>, mut bats: Query<(&mut Beast, &mut Transform), Without<Creature>>, prey: Query<&GlobalTransform>) {
    let dt = time.delta_secs().min(0.05);
    let now = time.elapsed_secs();
    for (mut b, mut tf) in &mut bats {
        let here = tf.translation;
        let s = b.seed as f32;
        let want = match b.pounce {
            Some(p) => match p.beat {
                // Hang back from it, rising a little, beating hard.
                Beat::Tell => (p.from + Vec3::Y * 0.3 - here) * 4.0,
                // Straight through the aim.
                Beat::Strike => (p.aim - p.from).normalize_or_zero() * ((p.aim - p.from).length() + 0.6).max(3.0) / b.kind.beats()[1],
                // Up and away.
                Beat::Recover => (here - p.aim).with_y(0.0).normalize_or(Vec3::X) * 3.0 + Vec3::Y * 4.0,
            },
            None => {
                let over = b.prey.and_then(|e| prey.get(e).ok()).map_or(b.home, |t| t.translation());
                // Weave: a slow wobbling orbit over it.
                let a = now * 1.3 + s;
                let weave = Vec3::new(a.cos() * 1.6, 0.6 * (now * 2.1 + s).sin(), (a * 1.37).sin() * 1.6);
                let to = over + Vec3::Y * CRUISE + weave - here;
                to.clamp_length_max(BAT_SPEED)
            }
        };
        let k = if b.pounce.is_some_and(|p| p.beat == Beat::Strike) { 1.0 } else { (6.0 * dt).min(1.0) };
        b.velocity = b.velocity.lerp(want, k);
        let mut next = here + b.velocity * dt;
        // Not into walls: up and over instead.
        if let Some(hit) = terrain.raycast(here, b.velocity.normalize_or(Vec3::Y), (b.velocity.length() * dt + 0.3).max(0.3)) {
            next = here + hit.normal * 0.05 + Vec3::Y * 2.0 * dt;
            b.velocity = b.velocity.reject_from(hit.normal) + Vec3::Y * 1.0;
        }
        // Off the ground.
        if let Some(ground) = terrain.raycast(next + Vec3::Y * 2.0, Vec3::NEG_Y, 3.0) {
            next.y = next.y.max(ground.point.y + 0.45);
        }
        tf.translation = next;
        // Face where it's going (level-ish).
        let flat = b.velocity.with_y(0.0);
        if flat.length_squared() > 0.01 {
            let yaw = (-flat.x).atan2(-flat.z);
            let pitch = (b.velocity.y / b.velocity.length().max(0.1)).clamp(-0.8, 0.8) * 0.6;
            tf.rotation = tf.rotation.slerp(Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0), (8.0 * dt).min(1.0));
        }
    }
}

/// Animate the pieces: a wolf trots (legs in diagonal pairs, faster with
/// speed), crouches to tell, stretches out in the leap (a rat's leap goes up
/// at you; a boar paws the ground, then charges at a gallop, head down); a
/// bat's wings beat (harder as it hangs, folded back in the swoop); a toad
/// hops, and its throat swells before it spits.
fn pose(time: Res<Time>, mut beasts: Query<(&mut Beast, Option<&Creature>, &Transform)>, mut parts: Query<&mut Transform, Without<Beast>>) {
    let dt = time.delta_secs().min(0.05);
    for (mut b, c, root) in &mut beasts {
        b.flinch.settle(dt);
        let jolt = b.flinch.rotation(root.rotation, 1.0);
        let p = b.pounce;
        match b.kind {
            BeastKind::Wolf | BeastKind::Rat | BeastKind::Boar => {
                let kind = b.kind;
                let speed = c.map_or(0.0, |c| c.velocity.length());
                let trot = speed / kind.trot();
                b.phase += dt * (2.0 + trot * 10.4);
                let stride = trot.min(1.0) * 0.55;
                let arc = |t: f32| (std::f32::consts::PI * t).sin();
                // Crouch / leap / land: trunk height and pitch, legs' reach.
                // (A boar: head down, then a gallop.)
                let (sink, pitch, reach) = match (kind, p) {
                    (BeastKind::Boar, Some(p)) if p.beat != Beat::Recover => (-0.04, -0.12, 0.0),
                    (_, Some(p)) if p.beat == Beat::Tell => (-0.12 * p.t.min(1.0) * kind.hips()[0].y / 0.62, -0.12, 0.0),
                    (BeastKind::Rat, Some(p)) if p.beat == Beat::Strike => (RAT_JUMP * arc(p.t), 0.5 - 1.0 * p.t, 0.9),
                    (_, Some(p)) if p.beat == Beat::Strike => (0.08 * arc(p.t), 0.3 - 0.6 * p.t, 0.9),
                    (_, Some(p)) => (-0.05 * (1.0 - p.t), -0.1 * (1.0 - p.t), 0.0),
                    (_, None) => (0.015 * (b.phase * 2.0).sin() * trot.min(1.0), 0.0, 0.0),
                };
                if let Ok(mut t) = parts.get_mut(b.parts.trunk) {
                    t.translation = Vec3::Y * sink;
                    t.rotation = jolt * Quat::from_rotation_x(pitch);
                }
                let hips = kind.hips();
                // A boar about to charge paws the ground with a forefoot.
                let pawing = p.filter(|p| kind == BeastKind::Boar && p.beat == Beat::Tell).map(|p| 0.5 * (p.t * 22.0).sin());
                // Trot: front left with back right, front right with back left.
                let offsets = [0.0, std::f32::consts::PI, std::f32::consts::PI, 0.0];
                for (k, leg) in b.parts.limbs.into_iter().enumerate() {
                    let Ok(mut t) = parts.get_mut(leg) else { continue };
                    let front = k < 2;
                    let swing = if reach > 0.0 {
                        // Leaping: front legs reach forward, back legs kick back.
                        if front { -reach } else { reach * 0.8 }
                    } else {
                        (b.phase + offsets[k]).sin() * stride
                    };
                    let tuck = match (pawing, p) {
                        (Some(paw), _) if k == 1 => paw,
                        (Some(_), _) => 0.0,
                        (None, Some(p)) if p.beat == Beat::Tell => (if front { 0.35 } else { -0.3 }) * p.t.min(1.0),
                        _ => 0.0,
                    };
                    t.translation = hips[k] + Vec3::Y * sink;
                    t.rotation = Quat::from_rotation_x(swing + tuck);
                }
            }
            BeastKind::Bat => {
                let rate = match p {
                    Some(p) if p.beat == Beat::Tell => 26.0,
                    Some(p) if p.beat == Beat::Strike => 0.0,
                    _ => 16.0,
                };
                b.phase += dt * rate;
                // Folded back in the swoop; beating otherwise.
                let flap = if p.is_some_and(|p| p.beat == Beat::Strike) { -0.9 } else { 0.25 + 0.95 * b.phase.sin() };
                for (k, wing) in [b.parts.limbs[0], b.parts.limbs[1]].into_iter().enumerate() {
                    let Ok(mut t) = parts.get_mut(wing) else { continue };
                    let side = if k == 0 { 1.0 } else { -1.0 };
                    t.rotation = Quat::from_rotation_z(-flap * side);
                }
                if let Ok(mut t) = parts.get_mut(b.parts.trunk) {
                    t.translation = Vec3::Y * 0.02 * (b.phase + 1.5).sin();
                    t.rotation = jolt;
                }
            }
            BeastKind::Toad => {
                let speed = c.map_or(0.0, |c| c.velocity.length());
                b.phase += dt * (2.0 + speed * 4.0);
                // Hops along while it moves.
                let hop = (speed / BeastKind::Toad.trot()).min(1.0) * 0.12 * b.phase.sin().abs();
                // Leans back, throat swelling, then lurches forward to spit.
                let (lean, swell) = match p {
                    Some(p) if p.beat == Beat::Tell => (-0.15 * p.t, 1.0 + 1.2 * p.t),
                    Some(p) if p.beat == Beat::Strike => (0.2 * p.t, 2.2 - 1.2 * p.t),
                    Some(p) => (0.2 * (1.0 - p.t), 1.0),
                    None => (0.0, 1.0 + 0.08 * (b.phase * 0.7).sin()),
                };
                if let Ok(mut t) = parts.get_mut(b.parts.trunk) {
                    t.translation = Vec3::Y * hop;
                    t.rotation = jolt * Quat::from_rotation_x(lean);
                }
                if let Ok(mut t) = parts.get_mut(b.parts.limbs[0]) {
                    t.translation = THROAT + Vec3::Y * hop;
                    t.scale = Vec3::splat(swell);
                }
            }
        }
    }
}

/// Dead: it bursts into bits of itself.
pub(crate) fn beasts_die(mut commands: Commands, mut died: MessageReader<Died>, beasts: Query<(&Beast, &Transform)>, mut bursts: MessageWriter<Burst>) {
    for d in died.read() {
        let Ok((b, tf)) = beasts.get(d.entity) else { continue };
        let [main, accent] = b.kind.colors();
        let center = tf.translation + Vec3::Y * b.kind.body_height() * b.size;
        let half = match b.kind {
            BeastKind::Wolf => Vec3::new(0.18, 0.2, 0.5),
            BeastKind::Bat => Vec3::new(0.25, 0.06, 0.12),
            BeastKind::Rat => Vec3::new(0.1, 0.09, 0.2),
            BeastKind::Boar => Vec3::new(0.28, 0.3, 0.6),
            BeastKind::Toad => Vec3::new(0.3, 0.2, 0.3),
        } * b.size;
        let step = 0.07;
        let n = (half / step).ceil().as_ivec3();
        let mut points = Vec::new();
        for y in -n.y..=n.y {
            for z in -n.z..=n.z {
                for x in -n.x..=n.x {
                    let o = IVec3::new(x, y, z).as_vec3() * step;
                    if (o / half).length() <= 1.0 {
                        let color = if (x + y * 3 + z * 7).rem_euclid(9) == 0 { accent } else { main };
                        points.push((center + tf.rotation * o, color));
                    }
                }
            }
        }
        bursts.write(Burst { points, size: 0.05, fling: Vec3::ZERO });
        commands.entity(d.entity).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;

    /// A beast with prey 1.6 m ahead that, with `dodge`, steps two meters
    /// aside once the aim has locked. The blows that landed in 2 s, and
    /// whether it struck.
    fn pounce_at(kind: BeastKind, dodge: bool) -> (usize, bool) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / 60.0)))
            .add_message::<CombatHit>()
            .add_systems(Update, pounce);
        let at = Vec3::new(0.0, 0.0, -1.6);
        let target = app.world_mut().spawn((GlobalTransform::from_translation(at), Hittable { radius: 0.3, height: 1.8 }, Health::full(1e6))).id();
        let parts = BeastParts { trunk: Entity::PLACEHOLDER, limbs: [Entity::PLACEHOLDER; 4] };
        let beast = Beast { kind, size: 1.0, aggro: 10.0, prey: Some(target), pounce: None, cooldown: 0.0, home: Vec3::ZERO, velocity: Vec3::ZERO, phase: 0.0, parts, seed: 1, flinch: Default::default() };
        // The wolf moves by its creature (here: by hand, from its velocity);
        // the bat sits where its swoop would carry it.
        let start = if kind == BeastKind::Bat { Vec3::new(0.0, 1.8, 0.0) } else { Vec3::ZERO };
        let me = app.world_mut().spawn((beast, Transform::from_translation(start), Stats::default())).id();
        if kind != BeastKind::Bat {
            app.world_mut().entity_mut(me).insert(Creature::new(Vec3::ZERO, 0.0, 4.0, 1));
        }
        let (mut blows, mut struck) = (0, false);
        for _ in 0..120 {
            app.update();
            let b = app.world().get::<Beast>(me).unwrap().clone();
            struck |= b.pounce.is_some_and(|p| p.beat == Beat::Strike);
            if dodge && b.pounce.is_some_and(|p| p.beat == Beat::Tell && p.t > AIM_LOCK) {
                *app.world_mut().get_mut::<GlobalTransform>(target).unwrap() = GlobalTransform::from_translation(at + Vec3::X * 2.0);
            }
            // Move it as its locomotion would.
            let dt = 1.0 / 60.0;
            let step = match (kind, b.pounce) {
                (BeastKind::Bat, Some(p)) if p.beat == Beat::Strike => (p.aim - p.from) * dt / kind.beats()[1],
                (BeastKind::Bat, _) => Vec3::ZERO,
                _ => app.world().get::<Creature>(me).unwrap().velocity * dt,
            };
            app.world_mut().get_mut::<Transform>(me).unwrap().translation += step;
            blows += app.world().resource::<Messages<CombatHit>>().iter_current_update_messages().count();
        }
        (blows, struck)
    }

    #[test]
    fn a_wolf_crouches_then_leaps_and_bites_and_a_sidestep_dodges_it() {
        let (blows, struck) = pounce_at(BeastKind::Wolf, false);
        assert!(struck && blows >= 1, "{blows} bites");
        let (blows, struck) = pounce_at(BeastKind::Wolf, true);
        assert!(struck && blows == 0, "dodged, but {blows} bites");
    }

    #[test]
    fn a_rat_jumps_and_nips_and_a_boar_charges_and_a_sidestep_dodges_both() {
        for kind in [BeastKind::Rat, BeastKind::Boar] {
            let (blows, struck) = pounce_at(kind, false);
            assert!(struck && blows >= 1, "{kind:?}: {blows} bites");
            let (blows, struck) = pounce_at(kind, true);
            assert!(struck && blows == 0, "{kind:?}: dodged, but {blows} bites");
        }
    }

    #[test]
    fn a_toad_lobs_its_spit_onto_where_it_aims() {
        let (from, to) = (Vec3::new(0.0, 0.3, 0.0), Vec3::new(3.0, 0.8, -7.0));
        let (mut at, mut v) = (from, lob(from, to));
        let dt = 1.0 / 240.0;
        let mut nearest = f32::MAX;
        for _ in 0..480 {
            v.y -= SPIT_FALL * dt;
            at += v * dt;
            nearest = nearest.min(at.distance(to));
        }
        assert!(nearest < 0.1, "missed by {nearest}");
    }

    #[test]
    fn a_bat_hangs_then_swoops_and_bites_and_a_sidestep_dodges_it() {
        let (blows, struck) = pounce_at(BeastKind::Bat, false);
        assert!(struck && blows >= 1, "{blows} bites");
        let (blows, struck) = pounce_at(BeastKind::Bat, true);
        assert!(struck && blows == 0, "dodged, but {blows} bites");
    }
}
