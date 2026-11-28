//! The horde: wild things keep coming, vampire-survivors style, more and
//! more of them as the run goes on, with a special wave now and then.
//!
//! - **The run's clock** ([`Waves::time`]) starts the first time the Core is
//!   seated and stops when it's lost (everything the horde sent is cleared
//!   away and the clock starts over). With no Core at all (the survivors
//!   game) the horde gathers round the player from the moment they land,
//!   and the run ends when the game sends [`EndRun`].
//! - **The trickle**: wild things ([`Horde`]) appear on a ring `Crowd::ring` m out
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
//!   A wave's leader (the pack's big wolf, a giant, the band's first
//!   goblin) is an [`Elite`]: worth more to whoever beats it.
//! - **How big a crowd** ([`Crowd`]): the trickle's rate and how many may be
//!   alive at once scale with it (the survivors game sends more).
//! - **What drives it** ([`Pace`]): the run's time, or how far you've got
//!   ([`Waves::depth`], which the game reports) and nothing else: then
//!   - there's no trickle in time: every `STEP` m of new ground owes a
//!     group (more the further you are), sent as soon as there's room
//!     under the cap. Stand still and nothing more comes: take as long as
//!     you need to clear what's there.
//!   - a gentler schedule of its own ([`Waves::mix_at`], [`Waves::group_at`],
//!     [`Waves::slime_sizes_at`]), each new kind a step up from the last:
//!     small slimes at first; rats from 25 m; lone wolves from 90, pairs
//!     from 200, packs from 350; boars from 130; bats from 170; toads
//!     (spitting from afar) from 210; goblins from 260.
//!   - the special waves come every `SPECIAL_SPACING` m, as big as the
//!     distance makes them ([`Waves::special_count`]), in their own
//!     order ([`Special::VALLEY`]: a rat nest and a boar herd among them).
//!   - every wild thing has a level (`bestiary::Level`): one more every
//!     `METERS_PER_LEVEL` m you've come, so what's ahead is always
//!     stronger (and worth more).
//! - **Where they come from** ([`Spawn`]): a ring all round, or up a valley
//!   ahead (`generate::Valley`): spread across the valley floor `ring` m
//!   further up it than the player, standing on the ground, so you meet
//!   them head-on as you go.

use bevy::prelude::*;

use crate::dungeon::{Core, CoreShattered};
use crate::inventory::{Inventory, Item};
use crate::player::FirstPerson;
use crate::lowpoly::Rng;
use crate::raid::{CallRaid, Raider};
use crate::beast::{Beast, BeastAssets};
use crate::slime::{Slime, SlimeAssets};

/// Spawn ring around the Core (m): out of sight, not too far to walk.
pub const RING: (f32, f32) = (28.0, 38.0);
/// Seconds between special waves (the first comes this long in).
pub const SPECIAL_EVERY: f32 = 75.0;
/// By distance: meters between special waves.
pub const SPECIAL_SPACING: f32 = 60.0;
/// By distance: each meter is this many seconds of the curves (the mix).
pub const SECONDS_PER_METER: f32 = 1.5;
/// By distance: a group is owed every this many meters of new ground...
pub const STEP: f32 = 8.0;
/// ...one more for every this many meters you've come.
pub const GROUP_GROWTH: f32 = 120.0;
/// By distance: monsters are a level higher every this many meters.
pub const METERS_PER_LEVEL: f32 = 25.0;

/// A monster's level `depth` m up the valley.
pub fn level_at(depth: f32) -> u32 {
    1 + (depth.max(0.0) / METERS_PER_LEVEL) as u32
}
/// Horde slimes farther than this from the Core are lost and removed (m).
const STRAY: f32 = 90.0;
/// A horde slime notices prey this far off: it always knows where the Core is.
const HOMING: f32 = 80.0;

/// A wild thing sent by the horde.
#[derive(Component, Clone, Copy, Debug)]
pub struct Horde;

/// A special wave's leader.
#[derive(Component, Clone, Copy, Debug)]
pub struct Elite;

/// The run is over (the game decides when): the horde is cleared away and
/// the clock starts over.
#[derive(Message, Clone, Copy, Debug)]
pub struct EndRun;

/// How big the horde gets.
#[derive(Clone, Copy, Debug)]
pub struct Crowd {
    /// Scales the trickle's rate and the cap on how many are alive.
    pub scale: f32,
    /// Never more alive than this.
    pub most: usize,
    /// How far out they appear (m): between these.
    pub ring: (f32, f32),
    /// They move this many times their usual speed.
    pub haste: f32,
    pub spawn: Spawn,
    pub pace: Pace,
}

/// What makes the horde grow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pace {
    /// The run's time.
    #[default]
    Time,
    /// How far you've got ([`Waves::depth`]).
    Distance,
}

/// Where the horde appears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spawn {
    /// On a ring round the center (dropping in from above).
    #[default]
    Ring,
    /// Up the valley ahead (-Z) of the center, across its floor, on the
    /// ground.
    Valley,
}

impl Spawn {
    /// Where a wild thing appears, `r` m off, `angle` picking the spot
    /// round the ring (or across the valley floor), and whether it's
    /// already on the ground (else it drops in).
    pub fn place(self, at: Vec3, angle: f32, r: f32, terrain: &crate::terrain::Terrain) -> (Vec3, bool) {
        match self {
            Spawn::Ring => (at + Vec3::new(angle.cos() * r, 0.0, angle.sin() * r), false),
            Spawn::Valley => {
                use crate::generate::{VALLEY_HALF_WIDTH, valley_center};
                let z = at.z - r;
                let x = valley_center(z) + angle.sin() * VALLEY_HALF_WIDTH * 0.7;
                match terrain.raycast(Vec3::new(x, 150.0, z), Vec3::NEG_Y, 300.0) {
                    Some(hit) => (hit.point, true),
                    // (Not loaded yet: drop in, as on a ring.)
                    None => (Vec3::new(x, at.y, z), false),
                }
            }
        }
    }
}

impl Default for Crowd {
    fn default() -> Self {
        Self { scale: 1.0, most: 40, ring: RING, haste: 1.0, spawn: Spawn::Ring, pace: Pace::Time }
    }
}

/// What the trickle sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Slime,
    Wolf,
    Bat,
    Goblin,
    Rat,
    Boar,
    Toad,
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
    Rats,
    Boars,
}

impl Special {
    pub const CYCLE: [Special; 6] = [Special::Swarm, Special::Pack, Special::Giant, Special::Bats, Special::Goblins, Special::Raid];
    /// By distance (up the valley): rats before the first wolf pack, boars
    /// before the bats.
    pub const VALLEY: [Special; 8] = [Special::Swarm, Special::Rats, Special::Pack, Special::Giant, Special::Boars, Special::Bats, Special::Goblins, Special::Raid];

    pub fn name(self) -> &'static str {
        match self {
            Special::Swarm => "a swarm",
            Special::Pack => "a wolf pack",
            Special::Giant => "a giant slime",
            Special::Bats => "a cloud of bats",
            Special::Goblins => "a goblin band",
            Special::Raid => "a raid",
            Special::Rats => "a rat nest",
            Special::Boars => "a boar herd",
        }
    }
}

/// The run's horde.
#[derive(Resource, Clone, Debug, Default)]
pub struct Waves {
    /// The run is on (the Core has been seated; with no Core, the player
    /// has landed).
    pub running: bool,
    /// Seconds into the run.
    pub time: f32,
    /// Groups owed by the trickle (spawned once it's a whole one).
    owed: f32,
    /// By distance: the depth (m) the next group is owed at.
    next_step: f32,
    /// Special waves sent so far.
    pub specials: u32,
    pub rng: Rng,
    pub crowd: Crowd,
    /// How far (m) the run has got, for a horde paced by distance (the game
    /// sets it).
    pub depth: f32,
}

impl Waves {
    /// Trickle slimes a minute, `t` s in: 8, then 4 more every minute.
    pub fn rate(t: f32) -> f32 {
        8.0 + 4.0 * t / 60.0
    }

    /// The most horde slimes alive at once, `t` s in: 6, then 3 more a
    /// minute, up to 40 (for the default crowd).
    pub fn cap(t: f32) -> usize {
        Crowd::default().cap(t)
    }

    /// What the trickle sends `t` s in, and how likely each is: slimes
    /// always, wolves from a minute in, bats from two, goblins from three
    /// (each growing to its full share over the next few minutes).
    pub fn mix(t: f32) -> Vec<(Kind, f32)> {
        let ramp = |from: f32, full: f32| ((t - from) / 180.0).clamp(0.0, 1.0) * full;
        vec![(Kind::Slime, 1.0), (Kind::Wolf, ramp(60.0, 0.5)), (Kind::Bat, ramp(120.0, 0.35)), (Kind::Goblin, ramp(180.0, 0.35))]
    }

    /// A trickle slime's size range, `t` s in: small at first, bigger later.
    pub fn sizes(t: f32) -> (f32, f32) {
        let grow = (t / 600.0).min(1.0);
        (0.55 + 0.25 * grow, 0.9 + 0.6 * grow)
    }

    /// How far the horde has grown, in seconds of the default curves: the
    /// run's time, or (by distance) its depth and a little time.
    pub fn difficulty(&self) -> f32 {
        match self.crowd.pace {
            Pace::Time => self.time,
            Pace::Distance => self.depth * SECONDS_PER_METER,
        }
    }

    /// Seconds (or by distance, meters) between special waves, and how far
    /// the run has got in those.
    fn special_clock(&self) -> (f32, f32) {
        match self.crowd.pace {
            Pace::Time => (SPECIAL_EVERY, self.time),
            Pace::Distance => (SPECIAL_SPACING, self.depth),
        }
    }

    /// By distance: what the groups are `d` m up the valley, and how likely
    /// each is: slimes always; rats from 25 m, wolves from 90, boars from
    /// 130, bats from 170, toads from 210, goblins from 260 (each growing to
    /// its full share over the next 150 m or so).
    pub fn mix_at(d: f32) -> Vec<(Kind, f32)> {
        let ramp = |from: f32, to: f32, full: f32| ((d - from) / (to - from)).clamp(0.0, 1.0) * full;
        vec![
            (Kind::Slime, 1.0),
            (Kind::Rat, ramp(25.0, 100.0, 0.6)),
            (Kind::Wolf, ramp(90.0, 240.0, 0.45)),
            (Kind::Boar, ramp(130.0, 280.0, 0.3)),
            (Kind::Bat, ramp(170.0, 320.0, 0.3)),
            (Kind::Toad, ramp(210.0, 360.0, 0.3)),
            (Kind::Goblin, ramp(260.0, 420.0, 0.35)),
        ]
    }

    /// By distance: how many in a group of `kind` `d` m up (fewest, most):
    /// a lone wolf at first, pairs from 200 m, a pack from 350.
    pub fn group_at(kind: Kind, d: f32) -> (usize, usize) {
        match kind {
            Kind::Slime => (1, if d < 150.0 { 1 } else { 2 }),
            Kind::Rat if d < 100.0 => (2, 2),
            Kind::Rat if d < 250.0 => (2, 3),
            Kind::Rat => (3, 4),
            Kind::Boar => (1, if d < 350.0 { 1 } else { 2 }),
            Kind::Toad if d < 300.0 => (1, 1),
            Kind::Toad if d < 500.0 => (1, 2),
            Kind::Toad => (2, 3),
            Kind::Wolf if d < 200.0 => (1, 1),
            Kind::Wolf if d < 350.0 => (1, 2),
            Kind::Wolf => (2, 3),
            Kind::Bat => (2, if d < 250.0 { 2 } else { 3 }),
            Kind::Goblin => if d < 320.0 { (1, 2) } else { (2, 3) },
        }
    }

    /// By distance: a slime's size range `d` m up: small at first (few
    /// big enough to split), all sizes by 200 m.
    pub fn slime_sizes_at(d: f32) -> (f32, f32) {
        let grow = (d / 200.0).min(1.0);
        (0.5 + 0.1 * grow, 0.85 + 0.55 * grow)
    }

    /// How many a special wave sends: the `round`th time round the cycle
    /// (in time), or as many as the distance makes it.
    pub fn special_count(&self, special: Special, round: u32) -> usize {
        let (r, d) = (round as usize, self.depth);
        let by = |base: f32, per: f32| (base + d / per) as usize;
        match (self.crowd.pace, special) {
            (Pace::Time, Special::Swarm) => 8 + 4 * r,
            (Pace::Time, Special::Pack) => 4 + 2 * r,
            (Pace::Time, Special::Giant) => 1 + r,
            (Pace::Time, Special::Bats) => 8 + 4 * r,
            (Pace::Time, Special::Goblins) => 5 + 2 * r,
            (Pace::Time, Special::Raid) => 3 + r,
            (Pace::Time, Special::Rats) => 6 + 3 * r,
            (Pace::Time, Special::Boars) => 2 + r,
            (Pace::Distance, Special::Swarm) => by(4.0, 30.0),
            (Pace::Distance, Special::Pack) => by(1.0, 100.0),
            (Pace::Distance, Special::Giant) => by(1.0, 500.0),
            (Pace::Distance, Special::Bats) => by(3.0, 40.0),
            (Pace::Distance, Special::Goblins) => by(2.0, 80.0),
            (Pace::Distance, Special::Raid) => by(1.0, 250.0),
            (Pace::Distance, Special::Rats) => by(3.0, 40.0),
            (Pace::Distance, Special::Boars) => by(1.0, 150.0),
        }
    }

    /// A giant slime's size: bigger each time round (in time), or with the
    /// distance.
    fn giant_size(&self, round: u32) -> f32 {
        match self.crowd.pace {
            Pace::Time => 2.2 + 0.3 * round as f32,
            Pace::Distance => 1.8 + self.depth / 600.0,
        }
    }

    /// The special waves' order (in time, or by distance).
    pub fn cycle(&self) -> &'static [Special] {
        match self.crowd.pace {
            Pace::Time => &Special::CYCLE,
            Pace::Distance => &Special::VALLEY,
        }
    }

    /// The next special wave, and seconds (by distance, meters) until it
    /// comes.
    pub fn next_special(&self) -> (Special, f32) {
        let k = self.specials as usize;
        let (every, now) = self.special_clock();
        let cycle = self.cycle();
        (cycle[k % cycle.len()], every * (k + 1) as f32 - now)
    }
}

impl Crowd {
    /// The most alive at once, `t` s in: `scale` x (6, then 3 more a
    /// minute), up to `most`.
    pub fn cap(&self, t: f32) -> usize {
        (((6.0 + 3.0 * t / 60.0) * self.scale) as usize).min(self.most)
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
            .add_message::<EndRun>()
            // (The dungeon registers it too; the survivors game has no dungeon.)
            .add_message::<CoreShattered>()
            .add_systems(Update, (send_horde, strays))
            .add_systems(PostUpdate, run_lost.after(crate::stats::DamageSet));
    }
}

/// Where the horde gathers round: the Core, or whoever carries it; with no
/// Core, the player. None until there's something to gather round (the
/// Core seated once, or the player landed).
fn center(waves: &Waves, cores: &Query<(&Core, &Transform)>, carriers: &Query<(&Inventory, &GlobalTransform)>, players: &Query<(&FirstPerson, &GlobalTransform)>) -> Option<Vec3> {
    let Ok((core, ctf)) = cores.single() else {
        return players.iter().find(|(fp, _)| fp.placed).map(|(_, tf)| tf.translation());
    };
    if !waves.running && !core.seated {
        return None;
    }
    if core.seated || core.loose {
        return Some(core.seat);
    }
    Some(carriers.iter().find(|(inv, _)| inv.count(Item::Core) > 0).map_or(ctf.translation, |(_, tf)| tf.translation()))
}

/// Run the clock; trickle slimes in; send the special waves.
#[allow(clippy::too_many_arguments)]
fn send_horde(
    mut commands: Commands,
    time: Res<Time>,
    mut waves: ResMut<Waves>,
    cores: Query<(&Core, &Transform)>,
    carriers: Query<(&Inventory, &GlobalTransform)>,
    players: Query<(&FirstPerson, &GlobalTransform)>,
    horde: Query<(), With<Horde>>,
    mut meshes: ResMut<Assets<Mesh>>,
    slimes: Option<Res<SlimeAssets>>,
    beasts: Option<Res<BeastAssets>>,
    humans: Option<Res<crate::human::HumanAssets>>,
    terrain: Res<crate::terrain::Terrain>,
    mut raids: MessageWriter<CallRaid>,
    mut news: MessageWriter<WaveNews>,
) {
    let (Some(slimes), Some(beasts), Some(humans)) = (slimes, beasts, humans) else { return };
    let Some(at) = center(&waves, &cores, &carriers, &players) else { return };
    waves.running = true;
    let dt = time.delta_secs();
    waves.time += dt;
    let t = waves.difficulty();
    let mut spawn = |commands: &mut Commands, waves: &mut Waves, kind: Kind, angle: f32, size: f32| -> Entity {
        let r = waves.rng.range(waves.crowd.ring.0, waves.crowd.ring.1);
        let (ring, grounded) = waves.crowd.spawn.place(at, angle, r, &terrain);
        let drop = if grounded { 0.3 } else { 40.0 };
        let seed = waves.rng.next();
        let e = match kind {
            // (Walkers drop onto the ground; bats come in high.)
            Kind::Slime => crate::slime::spawn_slime(commands, &mut meshes, &slimes, ring + Vec3::Y * drop, size, seed),
            Kind::Wolf => crate::beast::spawn_wolf(commands, &mut meshes, &beasts, ring + Vec3::Y * drop, size, seed, false),
            Kind::Bat => crate::beast::spawn_bat(commands, &mut meshes, &beasts, ring + Vec3::Y * 10.0, size, seed, false),
            Kind::Goblin => crate::goblin::spawn_goblin(commands, &mut meshes, &humans, &beasts.mob_material, ring + Vec3::Y * drop, seed, false),
            Kind::Rat => crate::beast::spawn_rat(commands, &mut meshes, &beasts, ring + Vec3::Y * drop, size, seed),
            Kind::Boar => crate::beast::spawn_boar(commands, &mut meshes, &beasts, ring + Vec3::Y * drop, size, seed),
            Kind::Toad => crate::beast::spawn_toad(commands, &mut meshes, &beasts, ring + Vec3::Y * drop, size, seed),
        };
        commands.entity(e).insert(Horde);
        // By distance: as strong as where it appears.
        if waves.crowd.pace == Pace::Distance {
            let breed = match kind {
                Kind::Slime => crate::bestiary::Breed::Slime,
                Kind::Wolf => crate::bestiary::Breed::Wolf,
                Kind::Bat => crate::bestiary::Breed::Bat,
                Kind::Goblin => crate::bestiary::Breed::Goblin,
                Kind::Rat => crate::bestiary::Breed::Rat,
                Kind::Boar => crate::bestiary::Breed::Boar,
                Kind::Toad => crate::bestiary::Breed::Toad,
            };
            commands.entity(e).insert(crate::bestiary::Level { breed, level: level_at(waves.depth), size });
        }
        let haste = waves.crowd.haste;
        // Knows where the Core is from anywhere.
        commands.queue(move |world: &mut World| {
            if let Some(mut c) = world.get_mut::<crate::creature::Creature>(e) {
                c.speed *= haste;
            }
            if let Some(mut s) = world.get_mut::<Slime>(e) {
                s.aggro_range = HOMING;
            }
            if let Some(mut b) = world.get_mut::<Beast>(e) {
                b.aggro = HOMING;
            }
        });
        e
    };

    // The trickle: wolves come in twos and threes, bats in threes.
    let alive = horde.iter().count();
    let cap = waves.crowd.cap(t);
    match waves.crowd.pace {
        Pace::Time => waves.owed += Waves::rate(t) * waves.crowd.scale / 60.0 * dt,
        Pace::Distance => {
            // (A run starting further up owes nothing for the way it skipped.)
            if waves.next_step < waves.depth - STEP {
                waves.next_step = (waves.depth / STEP).floor() * STEP;
            }
            while waves.depth >= waves.next_step {
                waves.owed += (1.0 + waves.next_step / GROUP_GROWTH) * waves.crowd.scale;
                waves.next_step += STEP;
            }
        }
    }
    // (In time, what's owed with no room is let go; by distance, it waits.)
    if waves.owed >= 1.0 && (alive < cap || waves.crowd.pace == Pace::Time) {
        waves.owed -= 1.0;
        if alive < cap {
            let mix = if waves.crowd.pace == Pace::Distance { Waves::mix_at(waves.depth) } else { Waves::mix(t) };
            let mut pick = waves.rng.f() * mix.iter().map(|(_, w)| w).sum::<f32>();
            let kind = mix.iter().find(|(_, w)| {
                pick -= w;
                pick <= 0.0
            });
            let kind = kind.map_or(Kind::Slime, |(k, _)| *k);
            let a = waves.rng.range(0.0, std::f32::consts::TAU);
            // How many come together, and how big the slimes are.
            let by_distance = waves.crowd.pace == Pace::Distance;
            let (lo, hi) = if by_distance {
                Waves::group_at(kind, waves.depth)
            } else {
                match kind {
                    Kind::Slime | Kind::Boar | Kind::Toad => (1, 1),
                    Kind::Bat => (3, 3),
                    Kind::Wolf | Kind::Goblin | Kind::Rat => (2, 3),
                }
            };
            let n = lo + (waves.rng.f() * (hi - lo + 1) as f32) as usize % (hi - lo + 1);
            let (small, big) = if by_distance { Waves::slime_sizes_at(waves.depth) } else { Waves::sizes(t) };
            for _ in 0..n {
                let (spread, size) = match kind {
                    Kind::Slime => (waves.rng.range(-0.1, 0.1), waves.rng.range(small, big)),
                    Kind::Bat => (waves.rng.range(-0.1, 0.1), 1.4),
                    Kind::Wolf | Kind::Goblin | Kind::Rat | Kind::Boar | Kind::Toad => (waves.rng.range(-0.08, 0.08), 1.0),
                };
                spawn(&mut commands, &mut waves, kind, a + spread, size);
            }
        }
    }

    // The special waves (only the latest, if the run jumped past several:
    // a run starting further up the valley).
    let (every, _) = waves.special_clock();
    while waves.next_special().1 <= -every {
        waves.specials += 1;
    }
    let (special, wait) = waves.next_special();
    if wait > 0.0 {
        return;
    }
    let round = waves.specials / waves.cycle().len() as u32;
    waves.specials += 1;
    let n = waves.special_count(special, round);
    let count = match special {
        Special::Swarm => {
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
            let a = waves.rng.range(0.0, std::f32::consts::TAU);
            for k in 0..n {
                let spread = waves.rng.range(-0.15, 0.15);
                let wolf = spawn(&mut commands, &mut waves, Kind::Wolf, a + spread, if k == 0 { 1.35 } else { 1.0 });
                if k == 0 {
                    commands.entity(wolf).insert(Elite);
                }
            }
            n
        }
        Special::Giant => {
            let size = waves.giant_size(round);
            for _ in 0..n {
                let a = waves.rng.range(0.0, std::f32::consts::TAU);
                let giant = spawn(&mut commands, &mut waves, Kind::Slime, a, size);
                commands.entity(giant).insert(Elite);
            }
            n
        }
        Special::Bats => {
            let a = waves.rng.range(0.0, std::f32::consts::TAU);
            for _ in 0..n {
                let spread = waves.rng.range(-0.4, 0.4);
                spawn(&mut commands, &mut waves, Kind::Bat, a + spread, 1.4);
            }
            n
        }
        Special::Goblins => {
            let a = waves.rng.range(0.0, std::f32::consts::TAU);
            for k in 0..n {
                let spread = waves.rng.range(-0.12, 0.12);
                let goblin = spawn(&mut commands, &mut waves, Kind::Goblin, a + spread, 1.0);
                if k == 0 {
                    commands.entity(goblin).insert(Elite);
                }
            }
            n
        }
        Special::Raid => {
            raids.write(CallRaid { heroes: n });
            n
        }
        // Led by a big one.
        Special::Rats | Special::Boars => {
            let (kind, big) = if special == Special::Rats { (Kind::Rat, 1.5) } else { (Kind::Boar, 1.3) };
            let a = waves.rng.range(0.0, std::f32::consts::TAU);
            for k in 0..n {
                let spread = waves.rng.range(-0.2, 0.2);
                let one = spawn(&mut commands, &mut waves, kind, a + spread, if k == 0 { big } else { 1.0 });
                if k == 0 {
                    commands.entity(one).insert(Elite);
                }
            }
            n
        }
    };
    news.write(WaveNews { special, count });
}

/// Horde things that wandered far off are removed (they'd never arrive):
/// far from the seated (or loose) Core, or with no Core, from the player.
fn strays(mut commands: Commands, cores: Query<&Core>, players: Query<&GlobalTransform, With<FirstPerson>>, horde: Query<(Entity, &Transform), With<Horde>>) {
    let at = match cores.single() {
        Ok(core) if core.seated || core.loose => core.seat,
        Ok(_) => return,
        Err(_) => match players.iter().next() {
            Some(tf) => tf.translation(),
            None => return,
        },
    };
    for (e, tf) in &horde {
        if (tf.translation - at).with_y(0.0).length() > STRAY {
            commands.entity(e).despawn();
        }
    }
}

/// The Core is lost (or the game ended the run): the horde and raiders are
/// cleared away and the clock starts over (once the new Core is seated).
fn run_lost(mut commands: Commands, mut lost: MessageReader<CoreShattered>, mut ended: MessageReader<EndRun>, mut waves: ResMut<Waves>, horde: Query<Entity, Or<(With<Horde>, With<Raider>)>>) {
    if lost.read().count() + ended.read().count() == 0 {
        return;
    }
    for e in &horde {
        commands.entity(e).despawn();
    }
    let (rng, crowd) = (waves.rng, waves.crowd);
    *waves = Waves { rng, crowd, ..default() };
    // (`depth` too: the game reports it afresh.)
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

    #[test]
    fn by_distance_only_how_far_you_get_counts() {
        let mut w = Waves { crowd: Crowd { pace: Pace::Distance, ..default() }, ..default() };
        assert_eq!(w.difficulty(), 0.0);
        w.depth = 100.0;
        assert_eq!(w.difficulty(), 100.0 * SECONDS_PER_METER);
        w.time = 600.0;
        assert_eq!(w.difficulty(), 100.0 * SECONDS_PER_METER, "waiting changes nothing");
        assert_eq!((level_at(0.0), level_at(24.0), level_at(25.0), level_at(300.0)), (1, 1, 2, 13));
    }

    #[test]
    fn by_distance_the_start_is_gentle() {
        let share = |d: f32, k: Kind| {
            let mix = Waves::mix_at(d);
            mix.iter().find(|(m, _)| *m == k).unwrap().1 / mix.iter().map(|(_, w)| w).sum::<f32>()
        };
        // Only slimes, and small ones, for the first stretch.
        assert_eq!((share(60.0, Kind::Wolf), share(150.0, Kind::Bat), share(230.0, Kind::Goblin)), (0.0, 0.0, 0.0));
        assert!(Waves::slime_sizes_at(0.0).1 < 0.9);
        // Wolves come alone at first, and in packs only well up the valley.
        assert_eq!(Waves::group_at(Kind::Wolf, 100.0), (1, 1));
        assert_eq!(Waves::group_at(Kind::Wolf, 500.0), (2, 3));
        // Each new kind comes in turn, a step up from the last.
        let first = |k: Kind| (0..1000).map(|d| d as f32).find(|d| share(*d, k) > 0.0).unwrap();
        let order = [Kind::Rat, Kind::Wolf, Kind::Boar, Kind::Bat, Kind::Toad, Kind::Goblin].map(first);
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
        // Specials grow with the distance: the first pack is a leader and one more.
        let mut w = Waves { crowd: Crowd { pace: Pace::Distance, ..default() }, depth: 120.0, ..default() };
        assert_eq!(w.special_count(Special::Pack, 0), 2);
        w.depth = 600.0;
        assert!(w.special_count(Special::Pack, 0) > 4 && w.special_count(Special::Swarm, 0) > 15);
        // Special waves every SPECIAL_SPACING m, whatever the time.
        w.depth = 0.0;
        w.time = 1e4;
        assert_eq!(w.next_special(), (Special::Swarm, SPECIAL_SPACING));
        w.depth = SPECIAL_SPACING;
        assert_eq!(w.next_special().1, 0.0, "due at the first mark");
    }
}
