//! The horde: wild things keep coming, vampire-survivors style, more and
//! more of them as the run goes on, with a special wave now and then.
//!
//! - **The run's clock** ([`Waves::time`]) starts the first time the Core is
//!   seated and stops when it's lost (everything the horde sent is cleared
//!   away and the clock starts over).
//! - **The trickle**: wild things ([`Horde`]) appear on a ring `RING` m out
//!   from the Core (or from you, while you carry it), at [`Waves::rate`] a
//!   minute, never more than [`Waves::cap`] alive at once. Both grow with
//!   time, and so do the slimes. At first only slimes; wolves join after a
//!   minute (in twos and threes), bats after two (in threes), goblins after
//!   three (in twos and threes) ([`Waves::mix`]). They home in on the Core from anywhere (and on you
//!   and your mobs on the way) and attack it.
//! - **Special waves**, every `SPECIAL_EVERY` s, in turn: a **swarm** (small
//!   slimes from one side), a **pack** of wolves, a **giant** slime, a
//!   **cloud** of bats, a goblin **band**, and a **raid** of heroes
//!   (`raid::CallRaid`). Each
//!   comes bigger than the last of its kind. Announced as [`WaveNews`].

use bevy::prelude::*;

use crate::dungeon::{Core, CoreShattered};
use crate::inventory::{Inventory, Item};
use crate::lowpoly::Rng;
use crate::raid::{CallRaid, Raider};
use crate::beast::{Beast, BeastAssets};
use crate::slime::{Slime, SlimeAssets};

/// Spawn ring around the Core (m): out of sight, not too far to walk.
pub const RING: (f32, f32) = (28.0, 38.0);
/// Seconds between special waves (the first comes this long in).
pub const SPECIAL_EVERY: f32 = 75.0;
/// Horde slimes farther than this from the Core are lost and removed (m).
const STRAY: f32 = 90.0;
/// A horde slime notices prey this far off: it always knows where the Core is.
const HOMING: f32 = 80.0;

/// A wild thing sent by the horde.
#[derive(Component, Clone, Copy, Debug)]
pub struct Horde;

/// What the trickle sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Slime,
    Wolf,
    Bat,
    Goblin,
}

/// The special waves, in the order they come round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Special {
    Swarm,
    Pack,
    Giant,
    Bats,
    Goblins,
    Raid,
}

impl Special {
    pub const CYCLE: [Special; 6] = [Special::Swarm, Special::Pack, Special::Giant, Special::Bats, Special::Goblins, Special::Raid];

    pub fn name(self) -> &'static str {
        match self {
            Special::Swarm => "a swarm",
            Special::Pack => "a wolf pack",
            Special::Giant => "a giant slime",
            Special::Bats => "a cloud of bats",
            Special::Goblins => "a goblin band",
            Special::Raid => "a raid",
        }
    }
}

/// The run's horde.
#[derive(Resource, Clone, Debug, Default)]
pub struct Waves {
    /// The run is on (the Core has been seated).
    pub running: bool,
    /// Seconds into the run.
    pub time: f32,
    /// Slimes owed by the trickle (spawned once it's a whole one).
    owed: f32,
    /// Special waves sent so far.
    pub specials: u32,
    pub rng: Rng,
}

impl Waves {
    /// Trickle slimes a minute, `t` s in: 8, then 4 more every minute.
    pub fn rate(t: f32) -> f32 {
        8.0 + 4.0 * t / 60.0
    }

    /// The most horde slimes alive at once, `t` s in: 6, then 3 more a
    /// minute, up to 40.
    pub fn cap(t: f32) -> usize {
        ((6.0 + 3.0 * t / 60.0) as usize).min(40)
    }

    /// What the trickle sends `t` s in, and how likely each is: slimes
    /// always, wolves from a minute in, bats from two, goblins from three
    /// (each growing to its full share over the next few minutes).
    pub fn mix(t: f32) -> [(Kind, f32); 4] {
        let ramp = |from: f32, full: f32| ((t - from) / 180.0).clamp(0.0, 1.0) * full;
        [(Kind::Slime, 1.0), (Kind::Wolf, ramp(60.0, 0.5)), (Kind::Bat, ramp(120.0, 0.35)), (Kind::Goblin, ramp(180.0, 0.35))]
    }

    /// A trickle slime's size range, `t` s in: small at first, bigger later.
    pub fn sizes(t: f32) -> (f32, f32) {
        let grow = (t / 600.0).min(1.0);
        (0.55 + 0.25 * grow, 0.9 + 0.6 * grow)
    }

    /// The next special wave, and seconds until it comes.
    pub fn next_special(&self) -> (Special, f32) {
        let k = self.specials as usize;
        (Special::CYCLE[k % Special::CYCLE.len()], SPECIAL_EVERY * (k + 1) as f32 - self.time)
    }
}

/// A special wave set out.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaveNews {
    pub special: Special,
    /// How many came.
    pub count: usize,
}

pub struct WavesPlugin;

impl Plugin for WavesPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Waves { rng: Rng(0x0dd_ba11), ..default() })
            .add_message::<WaveNews>()
            .add_systems(Update, (send_horde, strays))
            .add_systems(PostUpdate, run_lost.after(crate::stats::DamageSet));
    }
}

/// Where the horde gathers round: the Core, or whoever carries it.
fn center(core: &Core, core_at: Vec3, carriers: &Query<(&Inventory, &GlobalTransform)>) -> Vec3 {
    if core.seated || core.loose {
        return core.seat;
    }
    carriers.iter().find(|(inv, _)| inv.count(Item::Core) > 0).map_or(core_at, |(_, tf)| tf.translation())
}

/// Run the clock; trickle slimes in; send the special waves.
#[allow(clippy::too_many_arguments)]
fn send_horde(
    mut commands: Commands,
    time: Res<Time>,
    mut waves: ResMut<Waves>,
    cores: Query<(&Core, &Transform)>,
    carriers: Query<(&Inventory, &GlobalTransform)>,
    horde: Query<(), With<Horde>>,
    mut meshes: ResMut<Assets<Mesh>>,
    slimes: Option<Res<SlimeAssets>>,
    beasts: Option<Res<BeastAssets>>,
    humans: Option<Res<crate::human::HumanAssets>>,
    mut raids: MessageWriter<CallRaid>,
    mut news: MessageWriter<WaveNews>,
) {
    let (Ok((core, ctf)), Some(slimes), Some(beasts), Some(humans)) = (cores.single(), slimes, beasts, humans) else { return };
    if !waves.running {
        if !core.seated {
            return;
        }
        waves.running = true;
    }
    let dt = time.delta_secs();
    waves.time += dt;
    let t = waves.time;
    let at = center(core, ctf.translation, &carriers);
    let mut spawn = |commands: &mut Commands, waves: &mut Waves, kind: Kind, angle: f32, size: f32| {
        let r = waves.rng.range(RING.0, RING.1);
        let ring = at + Vec3::new(angle.cos() * r, 0.0, angle.sin() * r);
        let seed = waves.rng.next();
        let e = match kind {
            // (Walkers drop onto the ground; bats come in high.)
            Kind::Slime => crate::slime::spawn_slime(commands, &mut meshes, &slimes, ring + Vec3::Y * 40.0, size, seed),
            Kind::Wolf => crate::beast::spawn_wolf(commands, &mut meshes, &beasts, ring + Vec3::Y * 40.0, size, seed, false),
            Kind::Bat => crate::beast::spawn_bat(commands, &mut meshes, &beasts, ring + Vec3::Y * 10.0, size, seed, false),
            Kind::Goblin => crate::goblin::spawn_goblin(commands, &mut meshes, &humans, &beasts.mob_material, ring + Vec3::Y * 40.0, seed, false),
        };
        commands.entity(e).insert(Horde);
        // Knows where the Core is from anywhere.
        commands.queue(move |world: &mut World| {
            if let Some(mut s) = world.get_mut::<Slime>(e) {
                s.aggro_range = HOMING;
            }
            if let Some(mut b) = world.get_mut::<Beast>(e) {
                b.aggro = HOMING;
            }
        });
    };

    // The trickle: wolves come in twos and threes, bats in threes.
    waves.owed += Waves::rate(t) / 60.0 * dt;
    let alive = horde.iter().count();
    if waves.owed >= 1.0 {
        waves.owed -= 1.0;
        if alive < Waves::cap(t) {
            let mix = Waves::mix(t);
            let mut pick = waves.rng.f() * mix.iter().map(|(_, w)| w).sum::<f32>();
            let kind = mix.iter().find(|(_, w)| {
                pick -= w;
                pick <= 0.0
            });
            let kind = kind.map_or(Kind::Slime, |(k, _)| *k);
            let a = waves.rng.range(0.0, std::f32::consts::TAU);
            match kind {
                Kind::Slime => {
                    let (lo, hi) = Waves::sizes(t);
                    let size = waves.rng.range(lo, hi);
                    spawn(&mut commands, &mut waves, kind, a, size);
                }
                Kind::Wolf => {
                    for _ in 0..2 + (waves.rng.f() < 0.5) as usize {
                        let spread = waves.rng.range(-0.08, 0.08);
                        spawn(&mut commands, &mut waves, kind, a + spread, 1.0);
                    }
                }
                Kind::Bat => {
                    for _ in 0..3 {
                        let spread = waves.rng.range(-0.1, 0.1);
                        spawn(&mut commands, &mut waves, kind, a + spread, 1.4);
                    }
                }
                Kind::Goblin => {
                    for _ in 0..2 + (waves.rng.f() < 0.5) as usize {
                        let spread = waves.rng.range(-0.08, 0.08);
                        spawn(&mut commands, &mut waves, kind, a + spread, 1.0);
                    }
                }
            }
        }
    }

    // The special waves.
    let (special, wait) = waves.next_special();
    if wait > 0.0 {
        return;
    }
    let round = waves.specials / Special::CYCLE.len() as u32;
    waves.specials += 1;
    let count = match special {
        Special::Swarm => {
            let n = 8 + 4 * round as usize;
            let a = waves.rng.range(0.0, std::f32::consts::TAU);
            for _ in 0..n {
                let spread = waves.rng.range(-0.35, 0.35);
                let size = waves.rng.range(0.45, 0.65);
                spawn(&mut commands, &mut waves, Kind::Slime, a + spread, size);
            }
            n
        }
        Special::Pack => {
            // Led by a big one.
            let n = 4 + 2 * round as usize;
            let a = waves.rng.range(0.0, std::f32::consts::TAU);
            for k in 0..n {
                let spread = waves.rng.range(-0.15, 0.15);
                spawn(&mut commands, &mut waves, Kind::Wolf, a + spread, if k == 0 { 1.35 } else { 1.0 });
            }
            n
        }
        Special::Giant => {
            let n = 1 + round as usize;
            for _ in 0..n {
                let a = waves.rng.range(0.0, std::f32::consts::TAU);
                spawn(&mut commands, &mut waves, Kind::Slime, a, 2.2 + 0.3 * round as f32);
            }
            n
        }
        Special::Bats => {
            let n = 8 + 4 * round as usize;
            let a = waves.rng.range(0.0, std::f32::consts::TAU);
            for _ in 0..n {
                let spread = waves.rng.range(-0.4, 0.4);
                spawn(&mut commands, &mut waves, Kind::Bat, a + spread, 1.4);
            }
            n
        }
        Special::Goblins => {
            let n = 5 + 2 * round as usize;
            let a = waves.rng.range(0.0, std::f32::consts::TAU);
            for _ in 0..n {
                let spread = waves.rng.range(-0.12, 0.12);
                spawn(&mut commands, &mut waves, Kind::Goblin, a + spread, 1.0);
            }
            n
        }
        Special::Raid => {
            let n = 3 + round as usize;
            raids.write(CallRaid { heroes: n });
            n
        }
    };
    news.write(WaveNews { special, count });
}

/// Horde things that wandered far off are removed (they'd never arrive).
fn strays(mut commands: Commands, cores: Query<&Core>, horde: Query<(Entity, &Transform), With<Horde>>) {
    let Ok(core) = cores.single() else { return };
    for (e, tf) in &horde {
        if (tf.translation - core.seat).with_y(0.0).length() > STRAY && (core.seated || core.loose) {
            commands.entity(e).despawn();
        }
    }
}

/// The Core is lost: the horde and raiders are cleared away and the clock
/// starts over (once the new Core is seated).
fn run_lost(mut commands: Commands, mut lost: MessageReader<CoreShattered>, mut waves: ResMut<Waves>, horde: Query<Entity, Or<(With<Horde>, With<Raider>)>>) {
    if lost.read().count() == 0 {
        return;
    }
    for e in &horde {
        commands.entity(e).despawn();
    }
    let rng = waves.rng;
    *waves = Waves { rng, ..default() };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_come_faster_and_bigger_as_time_goes_on() {
        for m in 0..30 {
            let (t0, t1) = (m as f32 * 60.0, (m + 1) as f32 * 60.0);
            assert!(Waves::rate(t1) > Waves::rate(t0));
            assert!(Waves::cap(t1) >= Waves::cap(t0));
            assert!(Waves::sizes(t1).1 >= Waves::sizes(t0).1);
        }
        assert_eq!(Waves::cap(0.0), 6);
        assert_eq!(Waves::cap(3600.0), 40, "capped");
        // About 8 in the first minute, ~20 a minute after three.
        assert_eq!(Waves::rate(0.0), 8.0);
        assert_eq!(Waves::rate(180.0), 20.0);
    }

    #[test]
    fn wolves_and_bats_join_the_trickle_later() {
        let share = |t: f32, k: Kind| {
            let mix = Waves::mix(t);
            mix.iter().find(|(m, _)| *m == k).unwrap().1 / mix.iter().map(|(_, w)| w).sum::<f32>()
        };
        assert_eq!((share(30.0, Kind::Wolf), share(30.0, Kind::Bat)), (0.0, 0.0), "slimes only at first");
        assert!(share(180.0, Kind::Wolf) > 0.1 && share(100.0, Kind::Bat) == 0.0);
        assert!(share(600.0, Kind::Bat) > 0.1 && share(600.0, Kind::Goblin) > 0.1 && share(600.0, Kind::Slime) > 0.4, "slimes are always most");
        assert_eq!(share(170.0, Kind::Goblin), 0.0);
    }

    #[test]
    fn special_waves_take_turns_on_a_steady_beat() {
        let mut w = Waves::default();
        let mut seen = Vec::new();
        for _ in 0..6 {
            let (s, wait) = w.next_special();
            w.time += wait;
            seen.push(s);
            w.specials += 1;
        }
        assert_eq!(seen, [Special::Swarm, Special::Pack, Special::Giant, Special::Bats, Special::Goblins, Special::Raid]);
        assert!((w.time - SPECIAL_EVERY * 6.0).abs() < 1e-3);
    }
}
