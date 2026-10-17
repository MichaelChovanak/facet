//! Beasts: wolves and bats. They hunt like slimes (`hunt`: wild ones go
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
use crate::stats::{DamageSet, Died, Health, Stats};
use crate::terrain::Terrain;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeastKind {
    Wolf,
    Bat,
}

impl BeastKind {
    /// How far (m) its attack starts from.
    fn strike_range(self) -> f32 {
        match self {
            BeastKind::Wolf => 2.6,
            BeastKind::Bat => 3.0,
        }
    }

    /// Seconds of each beat: the tell, the strike, the recovery.
    fn beats(self) -> [f32; 3] {
        match self {
            BeastKind::Wolf => [0.35, 0.28, 0.35],
            BeastKind::Bat => [0.3, 0.3, 0.5],
        }
    }

    /// Seconds before it can attack again.
    fn rest(self) -> f32 {
        match self {
            BeastKind::Wolf => 1.0,
            BeastKind::Bat => 0.8,
        }
    }

    /// Damage at average STR.
    fn bite(self) -> f32 {
        match self {
            BeastKind::Wolf => 12.0,
            BeastKind::Bat => 5.0,
        }
    }
}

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
    /// Wolf: front left, front right, back left, back right. Bat: the two
    /// wings in the first two.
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
}

pub struct BeastPlugin;

impl Plugin for BeastPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, setup_assets)
            .add_systems(Update, (take_hits, hunt, pounce).chain().before(CreatureSet))
            .add_systems(Update, (fly, pose).chain().after(CreatureSet))
            .add_systems(PostUpdate, beasts_die.after(DamageSet));
    }
}

fn setup_assets(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.insert_resource(BeastAssets {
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

/// Hits knock beasts back (a flier tumbles further), jolt their bodies and
/// knock a few bits off.
fn take_hits(mut hits: MessageReader<CombatHit>, mut beasts: Query<(&mut Beast, Option<&mut Creature>)>, mut bursts: MessageWriter<Burst>) {
    for hit in hits.read() {
        let Ok((mut b, c)) = beasts.get_mut(hit.target) else { continue };
        let push = hit.push_dir();
        b.flinch.knock(push, hit.damage * 1.5);
        let colors = match b.kind {
            BeastKind::Wolf => [Color::srgb(0.45, 0.43, 0.44), Color::srgb(0.55, 0.1, 0.08)],
            BeastKind::Bat => [Color::srgb(0.24, 0.18, 0.16), Color::srgb(0.55, 0.1, 0.08)],
        };
        bursts.write(crate::debris::spray(hit.point - push * 0.15, push, &colors, 6, 0.035 * b.size));
        match c {
            Some(mut c) => c.knock += push * 2.5,
            None => b.velocity += push * 5.0 + Vec3::Y * 1.5,
        }
    }
}

/// A mob this close to its respawn point (m) is home.
const HOME_SLACK: f32 = 0.7;

/// Pick prey; a wolf heads for it (or home, for the Core's own), a flier
/// remembers it for `fly`.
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
        // Run in to just short of it.
        c.chase = prey.map(|(_, p)| p + (here - p).with_y(0.0).normalize_or(Vec3::Z) * 0.9 * b.size);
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

/// Attacks: start one when prey is in reach, run its beats, land the blow.
/// (A flier's moves through the beats are `fly`'s; a wolf's are here.)
#[allow(clippy::type_complexity)]
fn pounce(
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
        let body = if kind == BeastKind::Wolf { here + Vec3::Y * 0.6 * b.size } else { here };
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
        // The jaws find it during the strike.
        if p.beat == Beat::Strike && !p.landed {
            let jaws = match kind {
                BeastKind::Wolf => here + Vec3::Y * 0.75 * b.size + tf.rotation * Vec3::NEG_Z * 0.7 * b.size,
                BeastKind::Bat => here,
            };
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
        // A wolf: stand and crouch, leap along the line, land.
        if let Some(c) = c.as_mut() {
            c.driven = true;
            let to = (p.aim - p.from).with_y(0.0);
            let dir = to.normalize_or(Vec3::NEG_Z);
            if p.beat == Beat::Tell {
                c.yaw = (-dir.x).atan2(-dir.z);
            }
            c.velocity = match p.beat {
                Beat::Tell => Vec3::ZERO,
                // Far enough to carry its jaws through the aim.
                Beat::Strike => dir * ((to.length() + 0.4 * b.size).clamp(0.5, 3.5) / beats[1]),
                Beat::Recover => c.velocity * (-8.0 * dt).exp(),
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
/// speed), crouches to tell, stretches out in the leap; a bat's wings beat
/// (harder as it hangs, folded back in the swoop).
fn pose(time: Res<Time>, mut beasts: Query<(&mut Beast, Option<&Creature>, &Transform)>, mut parts: Query<&mut Transform, Without<Beast>>) {
    let dt = time.delta_secs().min(0.05);
    for (mut b, c, root) in &mut beasts {
        b.flinch.settle(dt);
        let jolt = b.flinch.rotation(root.rotation, 1.0);
        let p = b.pounce;
        match b.kind {
            BeastKind::Wolf => {
                let speed = c.map_or(0.0, |c| c.velocity.length());
                b.phase += dt * (2.0 + speed * 2.6);
                let stride = (speed / 4.0).min(1.0) * 0.55;
                // Crouch / leap / land: trunk height and pitch, legs' reach.
                let (sink, pitch, reach) = match p {
                    Some(p) if p.beat == Beat::Tell => (-0.12 * p.t.min(1.0), -0.12, 0.0),
                    Some(p) if p.beat == Beat::Strike => (0.08 * (std::f32::consts::PI * p.t).sin(), 0.3 - 0.6 * p.t, 0.9),
                    Some(p) => (-0.05 * (1.0 - p.t), -0.1 * (1.0 - p.t), 0.0),
                    None => (0.015 * (b.phase * 2.0).sin() * (speed / 4.0).min(1.0), 0.0, 0.0),
                };
                if let Ok(mut t) = parts.get_mut(b.parts.trunk) {
                    t.translation = Vec3::Y * sink;
                    t.rotation = jolt * Quat::from_rotation_x(pitch);
                }
                let hips = [Vec3::new(-0.11, 0.62, -0.26), Vec3::new(0.11, 0.62, -0.26), Vec3::new(-0.11, 0.6, 0.3), Vec3::new(0.11, 0.6, 0.3)];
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
                    let tuck = match p {
                        Some(p) if p.beat == Beat::Tell => (if front { 0.35 } else { -0.3 }) * p.t.min(1.0),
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
        }
    }
}

/// Dead: it bursts into bits of itself.
pub(crate) fn beasts_die(mut commands: Commands, mut died: MessageReader<Died>, beasts: Query<(&Beast, &Transform)>, mut bursts: MessageWriter<Burst>) {
    for d in died.read() {
        let Ok((b, tf)) = beasts.get(d.entity) else { continue };
        let (main, accent, center, half) = match b.kind {
            BeastKind::Wolf => (Color::srgb(0.45, 0.43, 0.44), Color::srgb(0.6, 0.15, 0.12), tf.translation + Vec3::Y * 0.6 * b.size, Vec3::new(0.18, 0.2, 0.5) * b.size),
            BeastKind::Bat => (Color::srgb(0.24, 0.18, 0.16), Color::srgb(0.6, 0.15, 0.12), tf.translation, Vec3::new(0.25, 0.06, 0.12) * b.size),
        };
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
        if kind == BeastKind::Wolf {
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
                (BeastKind::Wolf, _) => app.world().get::<Creature>(me).unwrap().velocity * dt,
                (BeastKind::Bat, Some(p)) if p.beat == Beat::Strike => (p.aim - p.from) * dt / kind.beats()[1],
                _ => Vec3::ZERO,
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
    fn a_bat_hangs_then_swoops_and_bites_and_a_sidestep_dodges_it() {
        let (blows, struck) = pounce_at(BeastKind::Bat, false);
        assert!(struck && blows >= 1, "{blows} bites");
        let (blows, struck) = pounce_at(BeastKind::Bat, true);
        assert!(struck && blows == 0, "dodged, but {blows} bites");
    }
}
