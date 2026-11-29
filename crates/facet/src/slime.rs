//! Slime: the first enemy. Its body is a little density field (metaballs)
//! re-meshed every frame with marching cubes, the same algorithm as the
//! world, at a finer 10 cm cell, so it's made of the same faceted stuff.
//!
//! It moves by an ooze cycle, one reach at a time:
//!   1. Reach:  the body stays planted while a tentacle stretches toward
//!              where it's going, until the slime is a cone (heavy at the
//!              back, pointed at the front).
//!   2. Shift:  with the tentacle out, the mass flows forward: the heavy end
//!              moves to the tip and the cone reverses.
//!   3. Gather: the back drags up after it. The slime only actually moves in
//!              this stage, toward the tip, which stays pinned where it
//!              reached, until it's a round mass again.
//!   4. Rest:   a short wobble before the next reach.
//!
//! The body is a chain of metaballs from the back to the tip, sized from
//! "mass shares" so the total stays about the same whether it's balled up or
//! stretched out. A dark core floats at the center of mass inside the
//! translucent jelly. It wanders, and creeps toward the player up close.
//!
//! Sides: a wild slime goes after the player and the Core's mobs; a wild
//! slime goes for the Core too (seated or loose) and bites it. A mob
//! slime (`dungeon::Mob`, pale jelly) hunts wild things (slimes, humans)
//! inside the Core's Domain and never goes after the player; with nothing
//! to hunt it goes back to its respawn point and waits there. Either
//! attacks what it caught up with (`Slime::prey`).
//!
//! The attack ([`Attack`]) is choreographed so it reads (and can be dodged):
//! the slime stops and **shakes** for half a second, winding back and
//! trembling harder, tracking its prey (but not for the last 0.15 s: step
//! aside then and it misses); then its body shoots out a tapering
//! **spike** at where the prey was (a quick 0.12 s lunge), **holds** it a
//! moment and **draws it back** in. The blow lands at full stretch, only
//! on what is still on the spike's line.
//!
//! A blow carves a **dent** into the jelly where it lands (a negative
//! metaball, deeper for harder blows) that flows back out over
//! `DENT_TIME`, and knocks a few bits of jelly flying.
//!
//! Re-meshing is the cost of many slimes: each one's field is marched on the
//! task pool in parallel, and far ones are meshed coarser and less often.

use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::combat::{CombatHit, Hittable};
use crate::dungeon::Mob;
use crate::creature::{Creature, CreatureSet};
use crate::debris::Burst;
use crate::lowpoly::MeshBuilder;
use crate::mesher::march;
use crate::player::FirstPerson;
use crate::stats::{DamageSet, Died, Health, Stats};
use crate::terrain::Terrain;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Rest,
    Reach,
    Shift,
    Gather,
}

impl Stage {
    /// Seconds each stage takes.
    fn duration(self) -> f32 {
        match self {
            Stage::Rest => 0.25,
            Stage::Reach => 0.65,
            Stage::Shift => 0.4,
            Stage::Gather => 0.6,
        }
    }
}

#[derive(Component)]
pub struct Slime {
    /// Overall size (1.0 ≈ 0.85 m across when balled up).
    pub size: f32,
    /// Chases the player inside this range (m).
    pub aggro_range: f32,
    pub stage: Stage,
    /// Progress through the current stage, 0..1.
    pub t: f32,
    /// Direction of the current reach (world, horizontal).
    dir: Vec3,
    /// How far this reach goes (m).
    reach: f32,
    /// Where the tentacle's tip is pinned (world), once fully reached.
    tip: Vec3,
    /// 1 right after a hit, fading to 0: drives the squash.
    hurt: f32,
    /// Seconds until it can bite again.
    bite: f32,
    /// What it's going after (and attacks when it's caught up).
    pub prey: Option<Entity>,
    /// The spike attack under way, if any.
    pub attack: Option<Attack>,
    /// Dents knocked into it, flowing back out.
    pub dents: Vec<Dent>,
    body: Handle<Mesh>,
    core: Entity,
}

/// Shared slime materials.
#[derive(Resource)]
pub struct SlimeAssets {
    pub jelly: Handle<StandardMaterial>,
    /// A mob's jelly: pale, the Core's color.
    pub mob_jelly: Handle<StandardMaterial>,
    pub core: Handle<StandardMaterial>,
}

pub struct SlimePlugin;

impl Plugin for SlimePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, setup_assets)
            .add_systems(Update, (take_hits, slime_ai, bite, ooze).chain().before(CreatureSet))
            .add_systems(PostUpdate, burst_dead.after(DamageSet));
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
        mob_jelly: materials.add(StandardMaterial {
            base_color: Color::srgba(0.62, 0.86, 0.98, 0.72),
            emissive: LinearRgba::rgb(0.05, 0.12, 0.18),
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
    spawn_slime_in(commands, meshes, assets, assets.jelly.clone(), at, size, seed)
}

/// `spawn_slime` with its jelly made of `jelly`.
pub fn spawn_slime_in(commands: &mut Commands, meshes: &mut Assets<Mesh>, assets: &SlimeAssets, jelly: Handle<StandardMaterial>, at: Vec3, size: f32, seed: u32) -> Entity {
    let body = meshes.add(Mesh::from(Sphere::new(0.1)));
    let mut core = MeshBuilder::new();
    core.blob(Vec3::ZERO, Vec3::splat(0.11 * size), 0.15, seed, Color::WHITE, |_| true);
    let core = commands
        .spawn((Mesh3d(meshes.add(core.build())), MeshMaterial3d(assets.core.clone()), Transform::from_xyz(0.0, 0.25 * size, 0.0)))
        .id();
    let jelly = commands
        .spawn((Mesh3d(body.clone()), MeshMaterial3d(jelly), Transform::IDENTITY, NoFrustumCulling, NotShadowCaster))
        .id();
    let mut creature = Creature::new(at, 8.0, 1.0, seed);
    creature.pause = 0.5;
    creature.driven = true;
    let slime = Slime {
        size,
        aggro_range: 12.0,
        stage: Stage::Rest,
        t: (seed % 7) as f32 / 7.0,
        dir: Vec3::NEG_Z,
        reach: 0.0,
        tip: at,
        hurt: 0.0,
        bite: 0.0,
        prey: None,
        attack: None,
        dents: Vec::new(),
        body,
        core,
    };
    let hittable = Hittable { radius: 0.42 * size, height: 0.7 * size };
    let stats = slime_stats(size);
    commands
        .spawn((Name::new("slime"), Transform::from_translation(at), Visibility::Hidden, creature, slime, hittable, crate::combat::Foe, stats, Health::full(stats.max_health()), gel(size)))
        .add_children(&[jelly, core])
        .id()
}

impl Slime {
    /// A slime with no body (for tests).
    #[cfg(test)]
    pub(crate) fn bare(size: f32) -> Self {
        Self { size, aggro_range: 0.0, stage: Stage::Rest, t: 0.0, dir: Vec3::NEG_Z, reach: 0.0, tip: Vec3::ZERO, hurt: 0.0, bite: 0.0, prey: None, attack: None, dents: Vec::new(), body: Handle::default(), core: Entity::PLACEHOLDER }
    }
}

/// A slime leaves its gel: more the bigger it is.
fn gel(size: f32) -> crate::inventory::Drops {
    crate::inventory::Drops(vec![(crate::inventory::Item::Gel, (size * 2.0).round().max(1.0) as u32)])
}

/// Smallest slime a split can make; smaller ones just burst.
const MIN_SPLIT: f32 = 0.4;

/// A slime's stats by size: big ones hit harder and take more killing, but
/// slither slower. A size-1 slime is STR 10, DEX 10, VIT 4 (40 health:
/// three sword blows from an average fighter).
pub fn slime_stats(size: f32) -> Stats {
    let stat = |v: f32| v.round().max(1.0) as u32;
    Stats::new(stat(6.0 + 4.0 * size), stat(13.0 - 3.0 * size), stat(4.0 * size))
}

/// Spike damage at average STR.
const BITE: f32 = 10.0;
/// Seconds after an attack before the next can start.
const BITE_EVERY: f32 = 0.9;
/// The attack's beats (s): shaking, the lunge, holding the spike out,
/// drawing it back.
const SHAKE: f32 = 0.5;
const LUNGE: f32 = 0.12;
const HOLD: f32 = 0.1;
const RETRACT: f32 = 0.3;
/// Into the shaking (0..1), the aim stops following the prey.
const AIM_LOCK: f32 = 0.7;

/// Where the spike sets out from (local, from the feet): the body's middle.
fn spike_root(size: f32) -> Vec3 {
    Vec3::Y * 0.3 * size
}

/// How far a slime's spike reaches from its body's middle (m).
pub fn spike_reach(size: f32) -> f32 {
    0.6 + 1.1 * size
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackPhase {
    Shake,
    Lunge,
    Hold,
    Retract,
}

impl AttackPhase {
    fn duration(self) -> f32 {
        match self {
            AttackPhase::Shake => SHAKE,
            AttackPhase::Lunge => LUNGE,
            AttackPhase::Hold => HOLD,
            AttackPhase::Retract => RETRACT,
        }
    }
}

/// A spike attack in progress.
#[derive(Clone, Copy, Debug)]
pub struct Attack {
    pub phase: AttackPhase,
    /// Progress through the phase, 0..1.
    pub t: f32,
    pub target: Entity,
    /// Where the spike goes (world): follows the prey for most of the
    /// shaking, then holds still (a quick step aside dodges).
    pub aim: Vec3,
}

impl Attack {
    /// How far out the spike is (0..1 of its full length).
    pub fn extended(&self) -> f32 {
        match self.phase {
            AttackPhase::Shake => 0.0,
            AttackPhase::Lunge => 1.0 - (1.0 - self.t) * (1.0 - self.t),
            AttackPhase::Hold => 1.0,
            AttackPhase::Retract => 1.0 - smooth(self.t),
        }
    }
}

/// A dent knocked into a slime: where (local, on its surface), how deep,
/// and how long ago.
#[derive(Clone, Copy, Debug)]
pub struct Dent {
    pub at: Vec3,
    pub radius: f32,
    pub age: f32,
}

/// Seconds a dent takes to flow back out.
const DENT_TIME: f32 = 0.6;

/// Hits squash and shove the slime, carve a dent where they land and knock
/// bits of jelly off (`stats` takes the health).
fn take_hits(mut hits: MessageReader<CombatHit>, mut slimes: Query<(&mut Slime, &mut Creature, &Transform, Has<Mob>)>, mut bursts: MessageWriter<Burst>) {
    for hit in hits.read() {
        let Ok((mut slime, mut c, tf, mob)) = slimes.get_mut(hit.target) else { continue };
        let push = hit.push_dir();
        c.knock += push * 3.0;
        slime.hurt = 1.0;
        // On the surface facing the blow.
        let s = slime.size;
        let from = tf.rotation.inverse() * -push.with_y(0.0).normalize_or(Vec3::Z);
        let at = Vec3::new(from.x * 0.4 * s, 0.32 * s, from.z * 0.4 * s);
        let strength = (hit.damage / 15.0).clamp(0.5, 1.8);
        slime.dents.push(Dent { at, radius: 0.2 * s * strength.sqrt(), age: 0.0 });
        if slime.dents.len() > 4 {
            slime.dents.remove(0);
        }
        let jelly = if mob { Color::srgb(0.62, 0.86, 0.98) } else { Color::srgb(0.38, 0.86, 0.36) };
        let world = tf.translation + tf.rotation * at;
        bursts.write(crate::debris::spray(world, push, &[jelly, jelly.mix(&Color::WHITE, 0.3)], (5.0 + 4.0 * strength) as usize, 0.05 * s.max(0.6)));
    }
}

/// Where to aim at a target: its middle (things without a body: a little
/// above their feet).
fn aim_point(at: Vec3, hittable: Option<&Hittable>) -> Vec3 {
    hittable.map_or(at + Vec3::Y * 0.9, |h| h.center(at))
}

/// Attack prey within spike reach: stop and shake, lunge, hold, draw back.
/// The blow lands at full stretch on prey still near the spike's line.
#[allow(clippy::type_complexity)]
fn bite(
    time: Res<Time>,
    mut slimes: Query<(&mut Slime, &mut Creature, &Stats, &Transform)>,
    prey: Query<(&GlobalTransform, Option<&Hittable>, Option<&FirstPerson>), With<Health>>,
    mut hits: MessageWriter<CombatHit>,
) {
    let dt = time.delta_secs();
    for (mut slime, mut c, stats, tf) in &mut slimes {
        slime.bite = (slime.bite - dt).max(0.0);
        let root = tf.translation + spike_root(slime.size);
        let reach = spike_reach(slime.size);
        let face = |c: &mut Creature, to: Vec3| {
            let to = to.with_y(0.0);
            if to.length_squared() > 1e-4 {
                c.yaw = (-to.x).atan2(-to.z);
            }
        };
        let Some(mut a) = slime.attack else {
            // Ready, at rest, and the prey's in reach: start shaking.
            let Some(target) = slime.prey else { continue };
            let Ok((ptf, hittable, fp)) = prey.get(target) else { continue };
            let aim = aim_point(ptf.translation(), hittable);
            if slime.bite > 0.0 || slime.stage != Stage::Rest || fp.is_some_and(|f| f.flying) || aim.distance(root) > reach * 0.85 {
                continue;
            }
            slime.attack = Some(Attack { phase: AttackPhase::Shake, t: 0.0, target, aim });
            face(&mut c, aim - root);
            continue;
        };
        a.t += dt / a.phase.duration();
        if a.phase == AttackPhase::Shake && a.t < AIM_LOCK {
            // Keep tracking it while winding up (not at the very end: a
            // quick step aside then dodges the spike).
            if let Ok((ptf, hittable, _)) = prey.get(a.target) {
                a.aim = aim_point(ptf.translation(), hittable);
                face(&mut c, a.aim - root);
            }
        }
        if a.t >= 1.0 {
            a.t = 0.0;
            let next = match a.phase {
                AttackPhase::Shake => Some(AttackPhase::Lunge),
                AttackPhase::Lunge => {
                    // Full stretch: does the spike find it?
                    let dir = (a.aim - root).normalize_or(Vec3::NEG_Z);
                    let tip = root + dir * reach.min((a.aim - root).length() + 0.3);
                    if let Ok((ptf, hittable, fp)) = prey.get(a.target) {
                        let center = aim_point(ptf.translation(), hittable);
                        let (miss, _) = crate::query::segment_distance(root, tip, center, center);
                        let body = hittable.map_or(0.35, |h| h.radius) + 0.25 * slime.size.max(0.6);
                        if miss <= body && !fp.is_some_and(|f| f.flying) {
                            hits.write(CombatHit { target: a.target, dir, point: center, from: tf.translation, damage: BITE * stats.might(), crit: false, technique: false, by: None });
                        }
                    }
                    Some(AttackPhase::Hold)
                }
                AttackPhase::Hold => Some(AttackPhase::Retract),
                AttackPhase::Retract => None,
            };
            match next {
                Some(p) => a.phase = p,
                None => {
                    slime.attack = None;
                    slime.bite = BITE_EVERY;
                    continue;
                }
            }
        }
        slime.attack = Some(a);
    }
}

/// Out of health: the slime bursts, splitting into two smaller slimes if
/// it's big enough.
pub(crate) fn burst_dead(
    mut commands: Commands,
    mut died: MessageReader<Died>,
    slimes: Query<(&Slime, &Creature, &Transform, Has<Mob>, Option<&crate::bestiary::Level>, Has<crate::waves::Horde>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<SlimeAssets>,
    mut bursts: MessageWriter<Burst>,
) {
    for d in died.read() {
        let Ok((slime, c, tf, mob, level, horde)) = slimes.get(d.entity) else { continue };
        let push = d.hit.push_dir();
        bursts.write(slime_burst(tf.translation, slime.size));
        commands.entity(d.entity).despawn();
        // A mob bursts whole (the Core grows it back); a wild one splits.
        let child = slime.size * 0.62;
        if child >= MIN_SPLIT && !mob {
            let side = push.cross(Vec3::Y).normalize_or(Vec3::X);
            for (k, sign) in [-1.0f32, 1.0].into_iter().enumerate() {
                let at = tf.translation + side * sign * 0.35 * slime.size + Vec3::Y * 0.2;
                let seed = (tf.translation.x * 97.0 + tf.translation.z * 31.0) as u32 ^ ((k as u32 + 1) * 7919);
                let e = spawn_slime(&mut commands, &mut meshes, &assets, at, child, seed);
                // Fly apart, then carry on hunting.
                let mut kid = Creature::new(c.home, c.wander_radius, c.speed, seed);
                kid.driven = true;
                kid.knock = (side * sign * 2.5 + push * 1.5).with_y(0.0);
                commands.entity(e).insert(kid);
                // As strong as its parent, for its size.
                if let Some(&l) = level {
                    commands.entity(e).insert(crate::bestiary::Level { size: child, ..l });
                }
                // And of the horde if its parent was: counted against the
                // crowd's cap, removed as a stray, cleared when a run ends.
                if horde {
                    commands.entity(e).insert(crate::waves::Horde);
                }
            }
        }
    }
}

/// Points filling a slime's ball of jelly (with its dark core), to burst.
fn slime_burst(at: Vec3, size: f32) -> Burst {
    let (jelly, core) = (Color::srgb(0.38, 0.86, 0.36), Color::srgb(0.10, 0.30, 0.12));
    let step = 0.1 * size.max(0.5);
    let r = 0.42 * size;
    let center = at + Vec3::Y * 0.3 * size;
    let n = (r / step).ceil() as i32;
    let mut points = Vec::new();
    for y in -n..=n {
        for z in -n..=n {
            for x in -n..=n {
                let o = IVec3::new(x, y, z).as_vec3() * step;
                if o.length() <= r {
                    points.push((center + o * Vec3::new(1.0, 0.8, 1.0), if o.length() < r * 0.3 { core } else { jelly }));
                }
            }
        }
    }
    Burst { points, size: step, fling: Vec3::ZERO }
}

/// A mob this close to its respawn point (m) is home.
pub const HOME_SLACK: f32 = 0.7;

/// Creep toward the nearest prey in range (`hunt`); otherwise wander. A mob
/// with nothing to hunt goes back to its respawn point and waits.
fn slime_ai(mut slimes: Query<(&mut Slime, &mut Creature, &Transform, Has<Mob>)>, hunting: crate::hunt::Hunting) {
    let hunt = hunting.survey();
    for (mut slime, mut c, tf, mob) in &mut slimes {
        let here = tf.translation;
        let prey = hunt.prey(here, mob, slime.aggro_range);
        slime.prey = prey.map(|(e, _)| e);
        // Head for a spot just short of it, not into it.
        c.chase = prey.map(|(_, p)| {
            let away = (here - p).with_y(0.0).normalize_or(Vec3::Z);
            p + away * (0.5 + 0.45 * slime.size)
        });
        if mob && c.chase.is_none() && (c.home - here).with_y(0.0).length() > HOME_SLACK {
            c.chase = Some(c.home);
        }
    }
}

/// Number of metaballs in the body chain, back (0) to tip (N-1).
const N: usize = 5;
/// Mass shares along the chain: heavy at the back (a cone pointing forward)...
const BACK_HEAVY: [f32; N] = [1.0, 0.55, 0.3, 0.15, 0.06];
/// ...heavy at the front (the cone reversed, mass shifted to the tip)...
const FRONT_HEAVY: [f32; N] = [0.08, 0.2, 0.4, 0.7, 1.0];
/// ...and even (it all collapses to one round mass as the chain shortens).
const EVEN: [f32; N] = [1.0; N];

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: &[f32; N], b: &[f32; N], t: f32) -> [f32; N] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// One metaball: center and radius.
type Ball = (Vec3, f32);

/// The body: a chain of balls from the back (local origin) to `tip` (local),
/// sized by mass `shares`, resting on the ground.
fn chain(size: f32, tip: Vec3, shares: [f32; N]) -> Vec<Ball> {
    // Radius of the whole mass balled up.
    let r_total = 0.42 * size;
    let sum: f32 = shares.iter().sum();
    (0..N)
        .map(|i| {
            let u = i as f32 / (N - 1) as f32;
            // Coincident balls of radii r_i read as one of radius sqrt(Σ r_i²),
            // so radius ∝ sqrt(share) keeps the mass constant.
            let r = r_total * (shares[i] / sum).sqrt();
            let c = (tip * u).with_y(r * 0.7);
            (c, r)
        })
        .collect()
}

/// The body's field (a ball with a negative radius carves: a dent).
fn field(balls: &[Ball], q: Vec3) -> f32 {
    // Flat underside where it sits on the ground.
    if q.y < 0.0 {
        return -1.0;
    }
    // Spread wide and low: measure height as if it were taller (a squat jelly).
    let q = Vec3::new(q.x, q.y * 1.35, q.z);
    let sum: f32 = balls.iter().map(|(c, r)| r * r.abs() / (q.distance_squared(Vec3::new(c.x, c.y * 1.35, c.z)) + 1e-4)).sum();
    sum - 1.0
}

/// One slime's body to march this frame.
struct Remesh {
    mesh: Handle<Mesh>,
    balls: Vec<Ball>,
    min: Vec3,
    dims: UVec3,
    cell: f32,
}

/// Beyond these distances from the camera (m) a slime is meshed coarser and
/// less often: (distance, cell size, every how many frames).
const MESH_LOD: [(f32, f32, u32); 3] = [(0.0, 0.1, 1), (25.0, 0.14, 2), (50.0, 0.2, 4)];

/// Run the ooze cycle: shape the body, move the slime during Gather; then
/// re-mesh every body (in parallel).
#[allow(clippy::too_many_arguments)]
fn ooze(
    time: Res<Time>,
    terrain: Res<Terrain>,
    mut slimes: Query<(Entity, &mut Slime, &mut Creature, &mut Transform)>,
    mut cores: Query<&mut Transform, (Without<Slime>, Without<crate::player::FirstPersonCamera>)>,
    cams: Query<&GlobalTransform, With<crate::player::FirstPersonCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut frame: Local<u32>,
) {
    let _t = crate::profile::scope("slime: ooze");
    let dt = time.delta_secs().min(0.05);
    let now = time.elapsed_secs();
    *frame = frame.wrapping_add(1);
    let eye = cams.iter().next().map(|c| c.translation());
    let mut jobs: Vec<Remesh> = Vec::new();
    for (entity, mut slime, mut c, mut tf) in &mut slimes {
        let s = slime.size;
        let here = tf.translation;
        // Squash on a hit: flatten and bulge, then spring back.
        slime.hurt = (slime.hurt - dt * 3.0).max(0.0);
        let h = slime.hurt * slime.hurt;
        tf.scale = Vec3::new(1.0 + 0.3 * h, 1.0 - 0.4 * h, 1.0 + 0.3 * h);
        // (`Creature::speed` hurries the whole creep: 1 is its own pace.)
        slime.t += dt * c.speed / slime.stage.duration();
        c.velocity = Vec3::ZERO;

        // Attacking: it holds still (its body is the attack).
        if slime.attack.is_some() {
            slime.stage = Stage::Rest;
            slime.t = 0.0;
        }
        // Stage transitions.
        if slime.t >= 1.0 {
            slime.t = 0.0;
            slime.stage = match slime.stage {
                Stage::Rest => {
                    // Reach toward the goal, if there is one; otherwise keep resting.
                    match c.chase.or(c.target).map(|g| (g - here).with_y(0.0)).filter(|to| to.length() > 0.3) {
                        Some(to) => {
                            slime.dir = to.normalize();
                            // Don't reach farther than the goal, or into a wall.
                            let mut reach = (1.0 * s).min(to.length());
                            if let Some(hit) = terrain.raycast(here + Vec3::Y * 0.25 * s, slime.dir, reach + 0.3 * s) {
                                reach = (hit.distance - 0.3 * s).max(0.0);
                            }
                            slime.reach = reach;
                            c.yaw = (-slime.dir.x).atan2(-slime.dir.z);
                            if reach > 0.1 { Stage::Reach } else { Stage::Rest }
                        }
                        None => Stage::Rest,
                    }
                }
                Stage::Reach => {
                    slime.tip = here + slime.dir * slime.reach;
                    Stage::Shift
                }
                Stage::Shift => Stage::Gather,
                Stage::Gather => Stage::Rest,
            };
        }

        // Shape for this moment, and (in Gather) the move toward the tip.
        let to_local = |w: Vec3| tf.rotation.inverse() * (w - here);
        let (tip, shares) = match slime.stage {
            Stage::Rest => (Vec3::ZERO, EVEN),
            Stage::Reach => (Vec3::NEG_Z * slime.reach * smooth(slime.t), BACK_HEAVY),
            Stage::Shift => (Vec3::NEG_Z * slime.reach, mix(&BACK_HEAVY, &FRONT_HEAVY, smooth(slime.t))),
            Stage::Gather => {
                // Drag the back after the tip so it arrives by the end of the stage.
                let left = (slime.tip - here).with_y(0.0);
                let time_left = ((1.0 - slime.t) * Stage::Gather.duration()).max(dt);
                c.velocity = left / time_left;
                (to_local(slime.tip).with_y(0.0), mix(&FRONT_HEAVY, &EVEN, smooth(slime.t)))
            }
        };
        let mut bs = chain(s, tip, shares);
        // Two bubbles wobbling over the center of mass.
        let total: f32 = shares.iter().sum();
        let center = bs.iter().zip(shares).map(|((p, _), w)| *p * w).sum::<Vec3>() / total;
        for k in [0.0f32, 2.6] {
            let a = now * 1.6 + k + slime.size * 3.0;
            bs.push((center + Vec3::new(a.cos() * 0.14 * s, 0.18 * s + 0.03 * s * (now * 2.3 + k).sin(), a.sin() * 0.14 * s), 0.09 * s));
        }
        if let Some(attack) = slime.attack {
            attack_shape(&mut bs, &attack, s, to_local(attack.aim), now);
        }
        // Dents: carved in hard, flowing back out (easing off at the end).
        for d in &mut slime.dents {
            d.age += dt;
        }
        slime.dents.retain(|d| d.age < DENT_TIME);
        for d in &slime.dents {
            let left = 1.0 - d.age / DENT_TIME;
            bs.push((d.at, -d.radius * left * left * (3.0 - 2.0 * left)));
        }

        // Far off: coarser, and not every frame.
        let dist = eye.map_or(0.0, |e| e.distance(here));
        let (_, cell, every) = MESH_LOD.iter().rev().find(|(d, _, _)| dist >= *d).copied().unwrap_or(MESH_LOD[0]);
        if frame.wrapping_add(entity.to_bits() as u32).is_multiple_of(every) {
            // A box around the body (it reaches forward along -Z), grown
            // to take in the spike. Finer while it's spiking up close.
            let cell = if slime.attack.is_some() && cell <= MESH_LOD[0].1 { 0.06 } else { cell };
            let front = tip.z.min(0.0) - 0.6 * s;
            let (mut min, mut max) = (Vec3::new(-0.7 * s, -0.1, front), Vec3::new(0.7 * s, 0.75 * s, 0.6 * s));
            if slime.attack.is_some_and(|a| a.extended() > 0.0) {
                for (c, _) in &bs {
                    min = min.min(*c - Vec3::splat(SPIKE_ROOT * s + cell));
                    max = max.max(*c + Vec3::splat(SPIKE_ROOT * s + cell));
                }
            }
            min = min.with_y(-0.1);
            let dims = ((max - min) / cell).ceil().as_uvec3();
            jobs.push(Remesh { mesh: slime.body.clone(), balls: bs, min, dims, cell });
        }
        // The core rides at the center of mass, bobbing.
        if let Ok(mut core) = cores.get_mut(slime.core) {
            core.translation = center + Vec3::Y * 0.02 * s * (now * 3.0).sin();
            // Spin in world space, independent of which way the slime faces:
            // cancel the body's heading (`c.yaw` is what this frame applies).
            let spin = Quat::from_rotation_y(now * 0.7) * Quat::from_rotation_x(now * 0.4);
            core.rotation = Quat::from_rotation_y(c.yaw).inverse() * spin;
        }
    }

    // March every body at once on the task pool, then hand the meshes over.
    let built = bevy::tasks::ComputeTaskPool::get().scope(|scope| {
        for job in &jobs {
            scope.spawn(async move {
                let tris = march(|q| field(&job.balls, q), job.min, job.dims, job.cell);
                let mut positions = Vec::with_capacity(tris.len() * 3);
                let mut normals = Vec::with_capacity(tris.len() * 3);
                for [a, b, c] in tris {
                    let n = (b - a).cross(c - a).normalize_or_zero().to_array();
                    for p in [a, b, c] {
                        positions.push(p.to_array());
                        normals.push(n);
                    }
                }
                (positions, normals)
            });
        }
    });
    for (job, (positions, normals)) in jobs.iter().zip(built) {
        if let Some(mut mesh) = meshes.get_mut(&job.mesh) {
            mesh.remove_indices();
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
            mesh.remove_attribute(Mesh::ATTRIBUTE_UV_0);
            mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
        }
    }
}

/// Shape the attack into the body (`aim` local): shaking, it winds back and
/// trembles harder and harder; then a spike shoots from its middle toward
/// the aim, thick at the root and tapering to a point, and draws back.
fn attack_shape(bs: &mut Vec<Ball>, attack: &Attack, s: f32, aim: Vec3, now: f32) {
    let root = spike_root(s);
    let to = aim - root;
    let dir = to.normalize_or(Vec3::NEG_Z);
    if attack.phase == AttackPhase::Shake {
        // Wind back from the aim and tremble, harder as it goes, swelling.
        let back = -dir.with_y(0.0).normalize_or(Vec3::NEG_Z);
        let t = attack.t;
        let amp = (0.02 + 0.07 * t) * s;
        for (i, (c, r)) in bs.iter_mut().enumerate() {
            let k = i as f32 * 1.7;
            let jitter = Vec3::new((now * 61.0 + k).sin(), 0.5 * (now * 47.0 + k * 1.3).sin(), (now * 53.0 + k * 0.7).cos());
            *c += back * 0.12 * s * smooth(t) + jitter * amp;
            *r *= 1.0 + 0.06 * t;
        }
        return;
    }
    let e = attack.extended();
    let len = spike_reach(s).min(to.length() + 0.3) * e;
    // The body leans in behind it.
    for (c, _) in bs.iter_mut() {
        *c += dir.with_y(0.0) * 0.1 * s * e;
    }
    // A close-set line of balls, tapering. Their fields add up: a line of
    // balls of radius r every h reads as a tube about pi r^2 / h thick, so
    // each is sized for the tube's thickness there, not its own.
    let n = ((len / SPIKE_STEP).ceil() as usize).clamp(2, 48);
    let h = len / n as f32;
    for i in 1..=n {
        let u = i as f32 / n as f32;
        let thick = SPIKE_ROOT * s * (1.0 - u) + SPIKE_TIP * u;
        bs.push((root + dir * len * u, (thick * h / std::f32::consts::PI).sqrt()));
    }
}

/// The spike's thickness (m): at the root (times the slime's size), at the
/// tip; and how closely its balls are set.
const SPIKE_ROOT: f32 = 0.24;
const SPIKE_TIP: f32 = 0.06;
const SPIKE_STEP: f32 = 0.05;

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;

    /// A size-1 slime at the origin with prey (a post 1.2 m ahead) that,
    /// with `dodge`, steps aside while it's shaking. Returns the blows that
    /// landed over two seconds, and whether a spike went out.
    fn spike_at_post(dodge: bool) -> (usize, bool) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / 60.0)))
            .add_message::<CombatHit>()
            .add_systems(Update, bite);
        let post = app.world_mut().spawn((GlobalTransform::from_translation(Vec3::new(0.0, 0.0, -1.2)), Hittable { radius: 0.2, height: 1.7 }, Health::full(1e6))).id();
        let mut slime = Slime::bare(1.0);
        slime.prey = Some(post);
        let me = app.world_mut().spawn((slime, Creature::new(Vec3::ZERO, 0.0, 1.0, 1), Stats::default(), Transform::default())).id();
        let (mut blows, mut spiked) = (0, false);
        for frame in 0..120 {
            app.update();
            let a = app.world().get::<Slime>(me).unwrap().attack;
            spiked |= a.is_some_and(|a| a.extended() > 0.5);
            // Once the aim has locked, it steps two meters aside.
            if dodge && a.is_some_and(|a| a.phase == AttackPhase::Shake && a.t > AIM_LOCK) {
                app.world_mut().get_mut::<Slime>(me).unwrap().prey = Some(post);
                *app.world_mut().get_mut::<GlobalTransform>(post).unwrap() = GlobalTransform::from_translation(Vec3::new(2.0, 0.0, -1.2));
            }
            blows += app.world().resource::<Messages<CombatHit>>().iter_current_update_messages().count();
            let _ = frame;
        }
        (blows, spiked)
    }

    /// The slimes left `horde` strong after a size-1 slime (of the horde,
    /// or not) is killed: (how many, how many of them are of the horde).
    fn split(horde: bool) -> (usize, usize) {
        let mut app = App::new();
        app.add_message::<Died>().add_message::<Burst>().init_resource::<Assets<Mesh>>();
        app.insert_resource(SlimeAssets { jelly: Handle::default(), mob_jelly: Handle::default(), core: Handle::default() });
        app.add_systems(Update, burst_dead);
        let slime = app.world_mut().spawn((Slime::bare(1.0), Creature::new(Vec3::ZERO, 5.0, 1.0, 1), Transform::default())).id();
        if horde {
            app.world_mut().entity_mut(slime).insert(crate::waves::Horde);
        }
        let hit = CombatHit { target: slime, dir: Vec3::X, point: Vec3::ZERO, from: Vec3::NEG_X, damage: 99.0, crit: false, technique: false, by: None };
        app.world_mut().write_message(Died { entity: slime, at: Vec3::ZERO, hit });
        app.update();
        let world = app.world_mut();
        let all = world.query::<&Slime>().iter(world).count();
        let of_horde = world.query_filtered::<(), (With<Slime>, With<crate::waves::Horde>)>().iter(world).count();
        (all, of_horde)
    }

    #[test]
    fn a_horde_slime_splits_into_horde_slimes() {
        assert_eq!(split(true), (2, 2));
        assert_eq!(split(false), (2, 0));
    }

    #[test]
    fn a_slime_shakes_then_spikes_what_is_in_reach() {
        let (blows, spiked) = spike_at_post(false);
        assert!(spiked, "no spike");
        // Shake .5 + lunge .12 + hold .1 + draw back .3 + rest .9: one or two in 2 s.
        assert!((1..=2).contains(&blows), "{blows} blows");
    }

    #[test]
    fn stepping_out_of_line_while_it_shakes_dodges_the_spike() {
        let (blows, spiked) = spike_at_post(true);
        assert!(spiked && blows == 0, "{blows} blows");
    }
}

#[cfg(test)]
mod home_tests {
    use super::*;

    #[test]
    fn a_mob_with_nothing_to_hunt_goes_back_to_its_respawn_point() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_systems(Update, slime_ai);
        let home = Vec3::new(5.0, 0.0, 0.0);
        let mob = app
            .world_mut()
            .spawn((Slime::bare(1.0), Creature::new(home, 0.0, 1.0, 1), Transform::default(), Mob { species: crate::dungeon::Species::Slime }))
            .id();
        let wild = app.world_mut().spawn((Slime::bare(1.0), Creature::new(Vec3::ZERO, 4.0, 1.0, 2), Transform::default())).id();
        app.update();
        assert_eq!(app.world().get::<Creature>(mob).unwrap().chase, Some(home), "heads home");
        assert_eq!(app.world().get::<Creature>(wild).unwrap().chase, None, "a wild one just wanders");
        // Home: it waits.
        app.world_mut().get_mut::<Transform>(mob).unwrap().translation = home;
        app.update();
        assert_eq!(app.world().get::<Creature>(mob).unwrap().chase, None);
    }
}
