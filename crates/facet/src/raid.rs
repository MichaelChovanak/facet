//! Raids: heroes come for the Core (see `docs/design.md`).
//!
//! [`CallRaid`] sends a band of heroes (armed humans in great helms) from
//! `RAID_DISTANCE` off, all from one side. Each [`Raider`]:
//! - marches on the Core (seated or lying loose; if you carry it, on you),
//!   fighting whatever stands in its way: the Core's mobs, and you
//!   (`Armed::hostile`);
//! - cuts through any wall between it and its goal (`Armed::breach`: it
//!   slashes at the wall until it's through);
//! - grabs the Core when it reaches it (`Core::taken`) and runs back the
//!   way it came, slower under the load. Kill the thief and the Core drops
//!   where it fell (`Core::loose`: pick it up again). If the thief gets
//!   `ESCAPE_DISTANCE` away, the Core is lost ([`CoreShattered`]).
//!
//! With no Core at all (the survivors game), heroes set out from round the
//! player (or up the valley ahead, when the horde comes from there:
//! `waves::Spawn::Valley`) and simply hunt them down.
//!
//! What happens is reported as [`RaidNews`] for the game to show.

use bevy::prelude::*;

use crate::armed::Armed;
use crate::combat::WeaponKind;
use crate::creature::Creature;
use crate::dungeon::{Core, CoreShattered};
use crate::equipment::{Equipment, Tier};
use crate::human::{Headgear, HumanAssets, HumanLook};
use crate::lowpoly::Rng;
use crate::player::FirstPerson;
use crate::stats::{DamageSet, Died, Health, Stats};
use crate::terrain::Terrain;

/// How far from the Core a raid sets out (m).
pub const RAID_DISTANCE: f32 = 42.0;
/// A thief this far from where the Core sat has got away with it (m).
pub const ESCAPE_DISTANCE: f32 = 60.0;
/// Marching speed, and carrying the Core (m/s).
const MARCH: f32 = 2.4;
const LADEN: f32 = 1.7;
/// A raider this close (m, level) to the Core takes it.
const GRAB: f32 = 1.8;
/// A wall this close ahead (m) gets cut through.
const BREACH: f32 = 1.4;

/// Send `heroes` raiders for the Core.
#[derive(Message, Clone, Copy, Debug)]
pub struct CallRaid {
    pub heroes: usize,
}

/// A hero come for the Core.
#[derive(Component, Clone, Copy, Debug)]
pub struct Raider {
    /// Where it came from, and runs back to with the Core.
    pub from: Vec3,
    /// Has the Core.
    pub carrying: bool,
}

/// What the raid did, for the game to show.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum RaidNews {
    /// A raid set out: this many heroes.
    Coming(usize),
    /// A raider took the Core.
    Taken,
    /// The thief fell: the Core lies loose.
    Dropped,
    /// The thief got away: the Core is lost.
    Escaped,
}

pub struct RaidPlugin;

impl Plugin for RaidPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<CallRaid>()
            .add_message::<RaidNews>()
            .add_message::<CoreShattered>()
            .add_systems(Update, (send_raid, march).chain().before(crate::armed::think_and_strike))
            .add_systems(PostUpdate, drop_core.after(DamageSet).before(crate::human::fall_apart));
    }
}

/// Raiders set out from one side, a few meters apart.
fn send_raid(
    mut commands: Commands,
    mut calls: MessageReader<CallRaid>,
    mut meshes: ResMut<Assets<Mesh>>,
    assets: Option<Res<HumanAssets>>,
    cores: Query<&Transform, With<Core>>,
    players: Query<&Transform, (With<FirstPerson>, Without<Core>)>,
    waves: Option<Res<crate::waves::Waves>>,
    terrain: Res<Terrain>,
    mut news: MessageWriter<RaidNews>,
    mut n: Local<u32>,
) {
    let Some(assets) = assets else { return };
    // (No Core: they come for the player.)
    let Some(center) = cores.single().ok().or(players.iter().next()).map(|t| t.translation) else { return };
    for call in calls.read() {
        *n += 1;
        let mut rng = Rng(n.wrapping_mul(2_654_435_761) | 1);
        let a = rng.range(0.0, std::f32::consts::TAU);
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let side = Vec3::new(-out.z, 0.0, out.x);
        for i in 0..call.heroes {
            let spread = (i as f32 - (call.heroes as f32 - 1.0) * 0.5) * 2.5;
            let mut at = center + out * (RAID_DISTANCE + rng.range(0.0, 4.0)) + side * spread;
            // Up the valley: abreast across the floor, ahead, on the ground.
            if waves.as_ref().is_some_and(|w| w.crowd.spawn == crate::waves::Spawn::Valley) {
                let across = (spread / (2.5 * call.heroes as f32)).clamp(-1.0, 1.0) * std::f32::consts::FRAC_PI_2;
                at = crate::waves::Spawn::Valley.place(center, across, RAID_DISTANCE, &terrain).0;
            }
            // Paced by distance: as strong as how far you've come.
            let level = waves.as_ref().filter(|w| w.crowd.pace == crate::waves::Pace::Distance).map(|w| crate::waves::level_at(w.depth));
            let seed = 900 + *n * 31 + i as u32;
            let look = HumanLook::random(&mut rng).with_headgear(Headgear::KnightHelm);
            let e = crate::human::spawn_human(&mut commands, &mut meshes, &assets, at, look, 0.0, seed);
            let weapon = if i % 3 == 2 { WeaponKind::Spear } else { WeaponKind::Sword };
            crate::human::arm_human(&mut commands, e, &assets, weapon, seed);
            let stats = Stats::new(12, 10, 12);
            // Armoured, better with every raid: hide and stone at first,
            // heroes' iron from the second.
            let tiers: &[Tier] = match *n {
                1 => &[Tier::Hide, Tier::Stone],
                2 | 3 => &[Tier::Hide, Tier::Stone, Tier::Iron],
                _ => &[Tier::Stone, Tier::Iron],
            };
            let worn = Equipment::random(&mut rng, 0.6, tiers);
            commands.entity(e).insert((Raider { from: at, carrying: false }, stats, Health::full(stats.max_health()), worn));
            if let Some(level) = level {
                commands.entity(e).insert(crate::bestiary::Level { breed: crate::bestiary::Breed::Hero, level, size: 1.0 });
            }
        }
        news.write(RaidNews::Coming(call.heroes));
    }
}

/// Each raider heads for the Core (or you, if you carry it), cutting
/// through walls on the way, takes it, and makes off with it.
#[allow(clippy::type_complexity)]
fn march(
    mut commands: Commands,
    terrain: Res<Terrain>,
    mut raiders: Query<(Entity, &mut Raider, &mut Armed, &mut Creature, &Transform)>,
    mut cores: Query<&mut Core>,
    players: Query<&Transform, (With<FirstPerson>, Without<Raider>)>,
    mut news: MessageWriter<RaidNews>,
    mut shattered: MessageWriter<CoreShattered>,
) {
    let player = players.iter().next().map(|t| t.translation);
    let Ok(mut core) = cores.single_mut() else {
        // No Core: hunt the player down, through walls if need be.
        for (_, _, mut armed, mut c, tf) in &mut raiders {
            let here = tf.translation;
            armed.hostile = true;
            armed.goal = player;
            c.speed = MARCH;
            let to = player.map_or(Vec3::ZERO, |p| (p - here).with_y(0.0));
            armed.breach = if to.length() > GRAB { terrain.raycast(here + Vec3::Y, to.normalize(), BREACH).map(|h| h.point) } else { None };
        }
        return;
    };
    let thief = core.taken.and_then(|t| raiders.get(t).ok()).map(|r| r.4.translation);
    for (me, mut raider, mut armed, mut c, tf) in &mut raiders {
        armed.hostile = true;
        let here = tf.translation;
        // At the Core: take it. Far enough off with it: gone.
        if !raider.carrying && (core.seated || core.loose) && (core.seat - here).with_y(0.0).length() < GRAB && core.taken.is_none() {
            core.taken = Some(me);
            core.seated = false;
            core.loose = false;
            raider.carrying = true;
            news.write(RaidNews::Taken);
        } else if raider.carrying && (here - core.seat).with_y(0.0).length() > ESCAPE_DISTANCE {
            core.taken = None;
            raider.carrying = false;
            commands.entity(me).despawn();
            news.write(RaidNews::Escaped);
            shattered.write(CoreShattered);
            continue;
        }
        let goal = if raider.carrying {
            // Back the way it came, and on out.
            let away = (raider.from - core.seat).with_y(0.0).normalize_or(Vec3::X);
            core.seat + away * (ESCAPE_DISTANCE + 5.0)
        } else if core.seated || core.loose {
            core.seat
        } else if let Some(thief) = thief {
            // Someone else has it: guard the thief.
            thief
        } else {
            player.unwrap_or(here)
        };
        c.speed = if raider.carrying { LADEN } else { MARCH };
        armed.goal = Some(goal);
        // A wall in the way: cut through it.
        let to = (goal - here).with_y(0.0);
        let chest = here + Vec3::Y * 1.0;
        armed.breach = if to.length() > GRAB { terrain.raycast(chest, to.normalize(), BREACH).map(|h| h.point) } else { None };

    }
}

/// The thief fell: the Core drops where it died.
fn drop_core(mut died: MessageReader<Died>, mut cores: Query<&mut Core>, terrain: Res<Terrain>, mut news: MessageWriter<RaidNews>) {
    let Ok(mut core) = cores.single_mut() else { return };
    for d in died.read() {
        if core.taken == Some(d.entity) {
            core.taken = None;
            core.loose = true;
            core.seat = terrain.raycast(d.at + Vec3::Y * 1.5, Vec3::NEG_Y, 6.0).map_or(d.at, |h| h.point);
            news.write(RaidNews::Dropped);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::CombatHit;

    /// A seated Core at the origin, and a raider standing at `at`.
    fn world(at: Vec3) -> (App, Entity, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<RaidNews>()
            .add_message::<CoreShattered>()
            .add_message::<Died>()
            .insert_resource(Terrain::new(std::sync::Arc::new(crate::generate::Flat { height: -50.0 }), crate::mesher::MeshSettings { voxel_size: 0.25, interpolation: 1.0 }))
            .add_systems(Update, march)
            .add_systems(PostUpdate, drop_core);
        let core = app.world_mut().spawn((Core { seated: true, radius: 14.0, bloom: 1.0, seat: Vec3::ZERO, taken: None, loose: false }, Transform::default())).id();
        let raider = app
            .world_mut()
            .spawn((Raider { from: Vec3::new(40.0, 0.0, 0.0), carrying: false }, Armed::new(WeaponKind::Sword, Entity::PLACEHOLDER, 1), Creature::new(at, 0.0, 1.0, 1), Transform::from_translation(at)))
            .id();
        (app, core, raider)
    }

    fn news(app: &App) -> Vec<RaidNews> {
        let m = app.world().resource::<Messages<RaidNews>>();
        m.iter_current_update_messages().copied().collect()
    }

    #[test]
    fn a_raider_marches_on_the_core_and_takes_it_and_drops_it_when_it_falls() {
        let (mut app, core, raider) = world(Vec3::new(12.0, 0.0, 0.0));
        app.update();
        assert_eq!(app.world().get::<Armed>(raider).unwrap().goal, Some(Vec3::ZERO), "heads for the Core");
        assert!(app.world().get::<Armed>(raider).unwrap().hostile);
        assert!(app.world().get::<Core>(core).unwrap().taken.is_none());
        // Up close: it takes it.
        app.world_mut().get_mut::<Transform>(raider).unwrap().translation = Vec3::new(1.0, 0.0, 0.0);
        app.update();
        let c = app.world().get::<Core>(core).unwrap();
        assert!(c.taken == Some(raider) && !c.seated);
        assert!(app.world().get::<Raider>(raider).unwrap().carrying);
        assert_eq!(news(&app), vec![RaidNews::Taken]);
        // And makes off back the way it came.
        let goal = app.world().get::<Armed>(raider).unwrap().goal.unwrap();
        assert!(goal.x > ESCAPE_DISTANCE, "runs for {goal}");
        // It falls: the Core lies there.
        let at = Vec3::new(5.0, 0.0, 0.0);
        app.world_mut().write_message(Died { entity: raider, at, hit: CombatHit { target: raider, dir: Vec3::X, point: at, from: at, damage: 99.0, crit: false, technique: false, by: None } });
        app.update();
        let c = app.world().get::<Core>(core).unwrap();
        assert!(c.taken.is_none() && c.loose && c.seat.x == 5.0);
    }

    #[test]
    fn a_thief_that_gets_away_loses_the_run() {
        let (mut app, core, raider) = world(Vec3::new(1.0, 0.0, 0.0));
        app.update();
        assert_eq!(app.world().get::<Core>(core).unwrap().taken, Some(raider));
        app.world_mut().get_mut::<Transform>(raider).unwrap().translation = Vec3::new(ESCAPE_DISTANCE + 1.0, 0.0, 0.0);
        app.update();
        assert!(app.world().get_entity(raider).is_err(), "gone with it");
        assert_eq!(app.world().resource::<Messages<CoreShattered>>().iter_current_update_messages().count(), 1);
    }
}
