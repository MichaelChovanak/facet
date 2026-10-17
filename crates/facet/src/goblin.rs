//! Goblins: small, green, quick, with crooked wooden clubs. Built on the
//! human body (so they fight with the same weapon system: an `Armed` brain
//! swinging a wooden sword) in goblin proportions (`Build::Goblin`: short
//! thick legs, a barrel chest and pot belly, long arms) with the goblin
//! head.
//!
//! - **Wild** goblins (`Foe`, `Armed::hostile`) run for the Core (or for
//!   you, if you carry it) and club it, fighting you and the Core's mobs on
//!   the way, and cutting through walls in their path (`Armed::breach`).
//! - **The Core's own** (`dungeon::Mob`, tinted pale) fight wild things in
//!   the Domain and wait at their respawn point otherwise.

use bevy::prelude::*;

use crate::armed::Armed;
use crate::combat::{Foe, Grade, WeaponKind};
use crate::creature::Creature;
use crate::dungeon::{Core, Mob};
use crate::equipment::{Equipment, Tier};
use crate::human::{Build, Headgear, HumanAssets, HumanLook};
use crate::inventory::{Drops, Item};
use crate::lowpoly::Rng;
use crate::player::FirstPerson;
use crate::stats::{Health, Stats};
use crate::terrain::Terrain;

#[derive(Component, Clone, Copy, Debug)]
pub struct Goblin;

/// Goblin size (of its build's own height: ~1.2 m).
const HEIGHT: f32 = 0.74;
/// Scurrying speed (m/s).
const SPEED: f32 = 2.7;
/// This close (m, level) to the Core, a goblin clubs it.
const AT_CORE: f32 = 2.2;
/// A wall this close ahead (m) gets clubbed through.
const BREACH: f32 = 1.2;
/// A mob this close to its respawn point (m) is home.
const HOME_SLACK: f32 = 0.7;

pub struct GoblinPlugin;

impl Plugin for GoblinPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, goblins.before(crate::armed::think_and_strike));
    }
}

/// How a goblin looks: green skin, ragged browns, the goblin head.
fn goblin_look(rng: &mut Rng) -> HumanLook {
    let c = |(r, g, b): (f32, f32, f32)| Color::srgb(r, g, b);
    let mut look = HumanLook::random(rng).with_headgear(Headgear::Goblin);
    look.build = Build::Goblin;
    look.skin = c(rng.pick(&[(0.42, 0.58, 0.26), (0.35, 0.5, 0.22), (0.5, 0.6, 0.3), (0.45, 0.52, 0.32)]));
    look.shirt = c(rng.pick(&[(0.42, 0.33, 0.2), (0.35, 0.3, 0.22), (0.3, 0.35, 0.25), (0.45, 0.4, 0.3)]));
    look.pants = c(rng.pick(&[(0.25, 0.2, 0.15), (0.22, 0.22, 0.2)]));
    look.height = HEIGHT * rng.range(0.92, 1.08);
    look
}

/// Spawn a goblin at `at` (it settles onto the terrain once that's loaded),
/// one of the Core's if `mob` (made of `mob_material`).
pub fn spawn_goblin(commands: &mut Commands, meshes: &mut Assets<Mesh>, assets: &HumanAssets, mob_material: &Handle<StandardMaterial>, at: Vec3, seed: u32, mob: bool) -> Entity {
    let mut rng = Rng(seed.wrapping_mul(2_246_822_519) | 1);
    let look = goblin_look(&mut rng);
    let material = if mob { mob_material.clone() } else { assets.material.clone() };
    let e = crate::human::spawn_human_in(commands, meshes, assets, material.clone(), at, look, 0.0, seed);
    // A crooked club: the wooden sword's branch.
    let visual = commands.spawn((Mesh3d(assets.branch_sword.clone()), MeshMaterial3d(material), Transform::default())).id();
    let mut armed = Armed::new(WeaponKind::Sword, visual, seed);
    armed.combat.grade = Grade::Wood;
    armed.eye = Build::Goblin.eye();
    armed.hostile = !mob;
    let stats = Stats::new(9, 13, 5);
    let mut c = Creature::new(at, 0.0, SPEED, seed);
    c.pause = 0.3;
    commands.entity(e).add_child(visual).insert((Name::new("goblin"), Goblin, armed, stats, Health::full(stats.max_health()), c));
    if mob {
        commands.entity(e).insert(Mob { species: crate::dungeon::Species::Goblin });
    } else {
        // Teeth to take, and maybe a scrap of armour (and that too).
        let worn = if rng.range(0.0, 1.0) < 0.35 { Equipment::random(&mut rng, 0.3, &[Tier::Bark, Tier::Hide]) } else { Equipment::default() };
        let teeth = 1 + (rng.range(0.0, 1.0) < 0.4) as u32;
        commands.entity(e).insert((Foe, worn, Drops(vec![(Item::Tooth, teeth)])));
    }
    e
}

/// Wild goblins head for the Core (or whoever carries it) and club it,
/// through walls if need be; the Core's own go home when there's nothing
/// to fight.
#[allow(clippy::type_complexity)]
fn goblins(
    terrain: Res<Terrain>,
    mut goblins: Query<(&mut Armed, &Creature, &Transform, Has<Mob>), With<Goblin>>,
    cores: Query<(&Core, &GlobalTransform)>,
    players: Query<&GlobalTransform, With<FirstPerson>>,
) {
    let core = cores.iter().next();
    let player = players.iter().next().map(|t| t.translation());
    for (mut a, c, tf, mob) in &mut goblins {
        let here = tf.translation;
        if mob {
            a.hostile = false;
            a.breach = None;
            a.goal = ((c.home - here).with_y(0.0).length() > HOME_SLACK).then_some(c.home);
            continue;
        }
        a.hostile = true;
        let core_at = core.filter(|(c, _)| c.seated || c.loose).map(|(c, tf)| (c.seat, tf.translation()));
        let goal = core_at.map(|(seat, _)| seat).or(player).unwrap_or(here);
        a.goal = Some(goal);
        let to = (goal - here).with_y(0.0);
        a.breach = match core_at {
            // At the Core: club it.
            Some((seat, crystal)) if (seat - here).with_y(0.0).length() < AT_CORE => Some(crystal),
            // A wall in the way: club through it.
            _ if to.length() > AT_CORE => terrain.raycast(here + Vec3::Y * 0.6, to.normalize(), BREACH).map(|h| h.point),
            _ => None,
        };
    }
}
