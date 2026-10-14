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
//! inside the Core's Domain and never goes after the player. Either bites
//! what it caught up with (`Slime::prey`).

use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::combat::{CombatHit, Foe, Hittable};
use crate::dungeon::{Core, Mob};
use crate::human::Human;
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
    /// What it's going after (and bites when it's caught up).
    pub prey: Option<Entity>,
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
        body,
        core,
    };
    let hittable = Hittable { radius: 0.42 * size, height: 0.7 * size };
    let stats = slime_stats(size);
    commands
        .spawn((Name::new("slime"), Transform::from_translation(at), Visibility::Hidden, creature, slime, hittable, crate::combat::Foe, stats, Health::full(stats.max_health())))
        .add_children(&[jelly, core])
        .id()
}

impl Slime {
    /// A slime with no body (for tests).
    #[cfg(test)]
    pub(crate) fn bare(size: f32) -> Self {
        Self { size, aggro_range: 0.0, stage: Stage::Rest, t: 0.0, dir: Vec3::NEG_Z, reach: 0.0, tip: Vec3::ZERO, hurt: 0.0, bite: 0.0, prey: None, body: Handle::default(), core: Entity::PLACEHOLDER }
    }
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

/// Bite damage at average STR.
const BITE: f32 = 8.0;
/// Seconds between bites.
const BITE_EVERY: f32 = 1.2;

/// Hits squash and shove the slime (`stats` takes the health).
fn take_hits(mut hits: MessageReader<CombatHit>, mut slimes: Query<(&mut Slime, &mut Creature)>) {
    for hit in hits.read() {
        let Ok((mut slime, mut c)) = slimes.get_mut(hit.target) else { continue };
        c.knock += hit.push_dir() * 3.0;
        slime.hurt = 1.0;
    }
}

/// A slime right up against its prey bites it now and then.
fn bite(time: Res<Time>, mut slimes: Query<(&mut Slime, &Stats, &Transform)>, prey: Query<(&GlobalTransform, Option<&Hittable>, Option<&FirstPerson>), With<Health>>, mut hits: MessageWriter<CombatHit>) {
    let dt = time.delta_secs();
    for (mut slime, stats, tf) in &mut slimes {
        slime.bite = (slime.bite - dt).max(0.0);
        let Some(target) = slime.prey else { continue };
        let Ok((ptf, hittable, fp)) = prey.get(target) else { continue };
        let p = ptf.translation();
        let to = p - tf.translation;
        let reach = 0.75 + 0.5 * slime.size + hittable.map_or(0.0, |h| h.radius);
        if slime.bite > 0.0 || to.with_y(0.0).length() > reach || to.y.abs() > 1.2 + 0.5 * slime.size || fp.is_some_and(|f| f.flying) {
            continue;
        }
        slime.bite = BITE_EVERY;
        let center = hittable.map_or(p + Vec3::Y * 0.9, |h| h.center(p));
        hits.write(CombatHit { target, dir: to.normalize_or_zero(), point: center, from: tf.translation, damage: BITE * stats.might(), crit: false, technique: false, by: None });
    }
}

/// Out of health: the slime bursts, splitting into two smaller slimes if
/// it's big enough.
pub(crate) fn burst_dead(
    mut commands: Commands,
    mut died: MessageReader<Died>,
    slimes: Query<(&Slime, &Creature, &Transform, Has<Mob>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Res<SlimeAssets>,
    mut bursts: MessageWriter<Burst>,
) {
    for d in died.read() {
        let Ok((slime, c, tf, mob)) = slimes.get(d.entity) else { continue };
        let push = d.hit.push_dir();
        bursts.write(slime_burst(tf.translation, slime.size));
        commands.entity(d.entity).despawn();
        // A mob bursts whole (the Core grows it back); a wild one splits.
        let child = slime.size * 0.62;
        if child >= MIN_SPLIT && !mob {
            let side = push.cross(Vec3::Y).normalize_or(Vec3::X);
            for (k, sign) in [-1.0f32, 1.0].into_iter().enumerate() {
                let at = tf.translation + side * sign * 0.35 * slime.size + Vec3::Y * 0.2;
                let seed = (tf.translation.x * 97.0 + tf.translation.z * 31.0) as u32 ^ (k as u32 + 1) * 7919;
                let e = spawn_slime(&mut commands, &mut meshes, &assets, at, child, seed);
                // Fly apart, then carry on hunting.
                let mut kid = Creature::new(c.home, c.wander_radius, c.speed, seed);
                kid.driven = true;
                kid.knock = (side * sign * 2.5 + push * 1.5).with_y(0.0);
                commands.entity(e).insert(kid);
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
    Burst { points, size: step }
}

/// Something a slime might go after.
struct Quarry {
    entity: Entity,
    at: Vec3,
    /// A mob of the Core (wild slimes' prey), or a wild thing (mobs' prey).
    mob: bool,
}

/// Creep toward the nearest prey in range; otherwise wander. Wild slimes
/// hunt the player and the Core's mobs; mobs hunt wild slimes and humans
/// inside the Domain (leashed to it).
#[allow(clippy::type_complexity)]
fn slime_ai(
    mut slimes: Query<(&mut Slime, &mut Creature, &Transform, Has<Mob>)>,
    players: Query<(Entity, &Transform, &FirstPerson)>,
    others: Query<(Entity, &GlobalTransform, Has<Mob>, Has<Foe>, Has<Human>), (With<Health>, With<Hittable>)>,
    cores: Query<(Entity, &Core, &Transform), Without<Slime>>,
) {
    let quarry: Vec<Quarry> = others
        .iter()
        .filter(|(_, _, mob, foe, human)| *mob || *foe || *human)
        .map(|(entity, tf, mob, _, _)| Quarry { entity, at: tf.translation(), mob })
        .collect();
    let player = players.iter().next().filter(|(_, _, fp)| !fp.flying).map(|(e, tf, _)| (e, tf.translation));
    let domain = cores.iter().next().filter(|(_, c, _)| c.seated).map(|(_, c, tf)| (tf.translation, c.domain()));
    // A seated or loose Core is there to be eaten (it hovers: aim under it).
    let core = cores.iter().next().filter(|(_, c, _)| c.seated || c.loose).map(|(e, c, _)| (e, c.seat));
    for (mut slime, mut c, tf, mob) in &mut slimes {
        let here = tf.translation;
        let near = |q: &(Entity, Vec3)| q.1.distance(here) < slime.aggro_range;
        let prey = if mob {
            // Wild things inside the Domain.
            let inside = |p: Vec3| domain.is_some_and(|(at, r)| at.distance(p) <= r + 1.0);
            quarry.iter().filter(|q| !q.mob && inside(q.at)).map(|q| (q.entity, q.at)).filter(near).min_by(|a, b| a.1.distance(here).total_cmp(&b.1.distance(here)))
        } else {
            quarry.iter().filter(|q| q.mob).map(|q| (q.entity, q.at)).chain(player).chain(core).filter(near).min_by(|a, b| a.1.distance(here).total_cmp(&b.1.distance(here)))
        };
        slime.prey = prey.map(|(e, _)| e);
        // Head for a spot just short of it, not into it.
        c.chase = prey.map(|(_, p)| {
            let away = (here - p).with_y(0.0).normalize_or(Vec3::Z);
            p + away * (0.5 + 0.45 * slime.size)
        });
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

/// Run the ooze cycle: shape the body, move the slime during Gather, re-mesh.
fn ooze(
    time: Res<Time>,
    terrain: Res<Terrain>,
    mut slimes: Query<(&mut Slime, &mut Creature, &mut Transform)>,
    mut cores: Query<&mut Transform, Without<Slime>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let dt = time.delta_secs().min(0.05);
    let now = time.elapsed_secs();
    for (mut slime, mut c, mut tf) in &mut slimes {
        let s = slime.size;
        let here = tf.translation;
        // Squash on a hit: flatten and bulge, then spring back.
        slime.hurt = (slime.hurt - dt * 3.0).max(0.0);
        let h = slime.hurt * slime.hurt;
        tf.scale = Vec3::new(1.0 + 0.3 * h, 1.0 - 0.4 * h, 1.0 + 0.3 * h);
        slime.t += dt / slime.stage.duration();
        c.velocity = Vec3::ZERO;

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

        // Re-mesh: a box around the chain (it reaches forward along -Z).
        let cell = 0.1;
        let front = tip.z.min(0.0) - 0.6 * s;
        let min = Vec3::new(-0.7 * s, -0.1, front);
        let max = Vec3::new(0.7 * s, 0.75 * s, 0.6 * s);
        let dims = ((max - min) / cell).ceil().as_uvec3();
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
        // The core rides at the center of mass, bobbing.
        if let Ok(mut core) = cores.get_mut(slime.core) {
            core.translation = center + Vec3::Y * 0.02 * s * (now * 3.0).sin();
            // Spin in world space, independent of which way the slime faces:
            // cancel the body's heading (`c.yaw` is what this frame applies).
            let spin = Quat::from_rotation_y(now * 0.7) * Quat::from_rotation_x(now * 0.4);
            core.rotation = Quat::from_rotation_y(c.yaw).inverse() * spin;
        }
    }
}
