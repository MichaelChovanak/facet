//! The survivors game: you alone, fighting your way up a mountain valley
//! (`generate::Valley`, running up -Z) against the horde (`waves`) coming
//! down it at you, stronger the further you go. There's no Core: what you kill
//! is what makes you stronger. Endless; the run is how far up the valley
//! you get ([`Run::furthest`]) and how long you last.
//!
//! - **Only distance brings the horde** (`waves::Pace::Distance`): a group
//!   for every few meters of new ground, more the further you are, a
//!   special wave every `waves::SPECIAL_SPACING` m, and nothing while you
//!   stand your ground: clear what's there at your own pace. The pressure
//!   is what lies ahead: monsters are a level higher every
//!   `waves::METERS_PER_LEVEL` m (`bestiary`), stronger and worth more.
//! - **Experience**: whatever dies leaves a glowing [`Mote`] worth what its
//!   breed and level are worth (`bestiary::Level::worth`; a monster with
//!   no level, its max health / [`XP_PER`]; an [`Elite`] five times as
//!   much), more with WIS. Walk near and motes fly to you (from
//!   [`MAGNET`] m, further with WIS); motes dropped close together merge.
//! - **Levels**: enough experience ([`need`]) is a level, and a level is a
//!   choice of three of the six attributes ([`Run::offer`]), each card
//!   [`POINTS`] more of it: the world stops while you choose
//!   (`Time<Virtual>` paused), and the game says which with [`Choose`].
//!   The attributes feed what every system already reads (`stats`):
//!   - **STR**: damage, and how hard blows break terrain.
//!   - **DEX**: movement speed and jump height.
//!   - **VIT**: max health (a card heals what it adds).
//!   - **END**: armour and regeneration.
//!   - **INT**: how far blows reach and arrows fly.
//!   - **WIS**: experience gained, and how far off motes come to you.
//! - **Gear**: every elite (and every hero) leaves armour or a charm of a
//!   tier that rises with the run's time; it's worn at once if it's
//!   better than what's in its slot (`equipment`), else kept.
//! - **Death** ends the run ([`Run::over`]; the world stops) until the
//!   game sends [`Restart`]: the horde is cleared ([`EndRun`]), you're
//!   back to how you started (stats, kit, nothing worn) and it all begins
//!   again.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::combat::{CombatSet, SWORD_LENGTH};
use crate::equipment::{Charm, Equipment, Gear, Piece, Tier, damage_taken};
use crate::inventory::{Gathered, Inventory, Item};
use crate::lowpoly::Rng;
use crate::player::FirstPerson;
use crate::raid::Raider;
use crate::stats::{DamageSet, Died, HEALTH_PER_VIT, Health, Stats};
use crate::terrain::Terrain;
use crate::waves::{Crowd, Elite, EndRun, Pace, Spawn, Waves};

/// For a monster with no level: health a mote's experience point stands for.
pub const XP_PER: f32 = 20.0;
/// An elite is worth this many times as much.
const ELITE_XP: f32 = 5.0;
/// Motes come to you from this far off (m) at average WIS.
pub const MAGNET: f32 = 2.5;
/// Close enough to take a mote (m).
const TAKE: f32 = 0.9;
/// A new mote this close to another (m) joins it.
const MERGE: f32 = 1.5;
/// Points of an attribute a card gives.
pub const POINTS: u32 = 3;
/// The survivors horde: bigger than the dungeon's, quicker, and up the
/// valley ahead of you.
pub const CROWD: Crowd = Crowd { scale: 1.6, most: 70, ring: (30.0, 40.0), haste: 2.0, spawn: Spawn::Valley, pace: Pace::Distance };

/// The six attributes a level can raise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Attribute {
    Strength,
    Dexterity,
    Vitality,
    Endurance,
    Intelligence,
    Wisdom,
}

impl Attribute {
    pub const ALL: [Attribute; 6] = [Attribute::Strength, Attribute::Dexterity, Attribute::Vitality, Attribute::Endurance, Attribute::Intelligence, Attribute::Wisdom];

    pub fn name(self) -> &'static str {
        match self {
            Attribute::Strength => "Strength",
            Attribute::Dexterity => "Dexterity",
            Attribute::Vitality => "Vitality",
            Attribute::Endurance => "Endurance",
            Attribute::Intelligence => "Intelligence",
            Attribute::Wisdom => "Wisdom",
        }
    }

    pub fn short(self) -> &'static str {
        ["STR", "DEX", "VIT", "END", "INT", "WIS"][self as usize]
    }

    /// Its role in a build.
    pub fn role(self) -> &'static str {
        match self {
            Attribute::Strength => "Hit harder",
            Attribute::Dexterity => "Evade and reposition",
            Attribute::Vitality => "Survive bigger hits",
            Attribute::Endurance => "Withstand sustained pressure",
            Attribute::Intelligence => "Fight from farther away",
            Attribute::Wisdom => "Grow faster, collect more safely",
        }
    }

    /// Its value in `s`.
    pub fn of(self, s: &Stats) -> u32 {
        match self {
            Attribute::Strength => s.strength,
            Attribute::Dexterity => s.dexterity,
            Attribute::Vitality => s.vitality,
            Attribute::Endurance => s.endurance,
            Attribute::Intelligence => s.intelligence,
            Attribute::Wisdom => s.wisdom,
        }
    }

    /// `s` with `n` more of it.
    pub fn raise(self, s: &mut Stats, n: u32) {
        match self {
            Attribute::Strength => s.strength += n,
            Attribute::Dexterity => s.dexterity += n,
            Attribute::Vitality => s.vitality += n,
            Attribute::Endurance => s.endurance += n,
            Attribute::Intelligence => s.intelligence += n,
            Attribute::Wisdom => s.wisdom += n,
        }
    }

    /// What a card does to `s`: what it improves, now → after.
    pub fn describe(self, s: &Stats) -> String {
        let mut after = *s;
        self.raise(&mut after, POINTS);
        let (a, b) = (s, &after);
        match self {
            Attribute::Strength => format!("Damage x{:.2} -> x{:.2}\nTerrain breaking x{:.2} -> x{:.2}", a.might(), b.might(), a.carve(), b.carve()),
            Attribute::Dexterity => format!("Move speed x{:.2} -> x{:.2}\nJump x{:.2} -> x{:.2}", a.speed(), b.speed(), a.jump(), b.jump()),
            Attribute::Vitality => format!("Max health {:.0} -> {:.0}\n(heals {:.0})", a.max_health(), b.max_health(), POINTS as f32 * HEALTH_PER_VIT),
            Attribute::Endurance => format!(
                "Armor {} -> {} (blows x{:.2} -> x{:.2})\nRegen {:.1} -> {:.1} health/s",
                a.armor(),
                b.armor(),
                damage_taken(a.armor()),
                damage_taken(b.armor()),
                a.regen(),
                b.regen()
            ),
            Attribute::Intelligence => format!("Sword reach {:.1} m -> {:.1} m\nArrows fly x{:.2} -> x{:.2}", SWORD_LENGTH * a.extent(), SWORD_LENGTH * b.extent(), a.extent(), b.extent()),
            Attribute::Wisdom => format!("XP x{:.2} -> x{:.2}\nPickup {:.1} m -> {:.1} m", a.learning(), b.learning(), MAGNET * a.pickup(), MAGNET * b.pickup()),
        }
    }
}

/// Experience to go from `level` to the next: 5 at first, rising
/// steeply (so later levels come at about the pace the horde grows).
pub fn need(level: u32) -> f32 {
    let l = level.saturating_sub(1) as f32;
    5.0 + 5.0 * l + 0.3 * l * l
}

/// The run so far.
#[derive(Resource, Clone, Debug)]
pub struct Run {
    pub level: u32,
    /// Experience toward the next level.
    pub xp: f32,
    pub kills: u32,
    /// Seconds survived.
    pub time: f32,
    /// The furthest up the valley you've got (m from the start).
    pub furthest: f32,
    /// Cards taken, each attribute's count.
    pub taken: [u32; 6],
    /// Cards on the table (the world waits for a [`Choose`]).
    pub offer: Option<Vec<Attribute>>,
    /// Levels still to choose for after this one.
    pub owed: u32,
    /// Dead: the world waits for a [`Restart`].
    pub over: bool,
    /// The longest run yet (s), the furthest any run got (m), and how
    /// many runs.
    pub best: f32,
    pub farthest: f32,
    pub runs: u32,
    /// How the player started (put back on restart).
    start: Option<(Stats, Inventory)>,
    rng: Rng,
}

impl Default for Run {
    fn default() -> Self {
        Self { level: 1, xp: 0.0, kills: 0, time: 0.0, furthest: 0.0, taken: [0; 6], offer: None, owed: 0, over: false, best: 0.0, farthest: 0.0, runs: 1, start: None, rng: Rng(0x5eed_5eed) }
    }
}

impl Run {
    /// Three different attributes, at random.
    pub fn deal(&mut self) -> Vec<Attribute> {
        let mut pool = Attribute::ALL.to_vec();
        (0..3).map(|_| pool.remove((self.rng.f() * pool.len() as f32) as usize % pool.len())).collect()
    }

    /// Add experience; true if that's a level (or more) to choose for.
    pub fn gain(&mut self, xp: f32) -> bool {
        self.xp += xp;
        let mut up = false;
        while self.xp >= need(self.level) {
            self.xp -= need(self.level);
            self.level += 1;
            self.owed += 1;
            up = true;
        }
        up
    }
}

/// Take the `n`th card on offer.
#[derive(Message, Clone, Copy, Debug)]
pub struct Choose(pub usize);

/// Start again (after dying, or whenever).
#[derive(Message, Clone, Copy, Debug)]
pub struct Restart;

/// A level reached (for the game to show).
#[derive(Message, Clone, Copy, Debug)]
pub struct LevelUp(pub u32);

/// Experience lying on the ground.
#[derive(Component, Clone, Copy, Debug)]
pub struct Mote {
    pub xp: f32,
    /// Hovering here (just above the ground).
    rest: Vec3,
    /// Coming to the player, this fast (m/s).
    pull: Option<f32>,
}

#[derive(Resource)]
struct SurvivorsAssets {
    mote: Handle<Mesh>,
    /// Small, middling, big motes.
    glow: [Handle<StandardMaterial>; 3],
}

pub struct SurvivorsPlugin;

impl Plugin for SurvivorsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Run>()
            .add_message::<Choose>()
            .add_message::<Restart>()
            .add_message::<LevelUp>()
            .add_systems(Startup, (setup, |mut waves: ResMut<Waves>| waves.crowd = CROWD))
            .add_systems(Update, (begin, clock, offer, choose, restart).chain().before(CombatSet))
            .add_systems(Update, (motes, wear_better).after(CombatSet))
            .add_systems(PostUpdate, on_deaths.after(DamageSet).before(crate::human::fall_apart));
    }
}

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let glow = |c: Color| StandardMaterial { base_color: c, unlit: true, ..default() };
    commands.insert_resource(SurvivorsAssets {
        mote: meshes.add(Mesh::from(Sphere::new(1.0).mesh().ico(0).unwrap())),
        glow: [
            materials.add(glow(Color::linear_rgb(0.6, 2.2, 4.0))),
            materials.add(glow(Color::linear_rgb(0.8, 4.0, 1.2))),
            materials.add(glow(Color::linear_rgb(4.5, 1.2, 0.6))),
        ],
    });
}

/// Note how the player started (to put back on restart).
fn begin(mut run: ResMut<Run>, players: Query<(&Stats, &Inventory), With<FirstPerson>>) {
    if run.start.is_none()
        && let Ok((s, inv)) = players.single()
    {
        run.start = Some((*s, inv.clone()));
    }
}

/// The run's time, and how far up the valley it's got (what the horde
/// grows by).
fn clock(time: Res<Time>, mut waves: ResMut<Waves>, mut run: ResMut<Run>, players: Query<(&FirstPerson, &Transform)>) {
    if waves.running && !run.over {
        run.time += time.delta_secs();
        if let Some((_, tf)) = players.iter().find(|(fp, _)| fp.placed) {
            // (0 - z, not -z: no "-0 m" at the start.)
            run.furthest = run.furthest.max(0.0 - tf.translation.z);
        }
    }
    waves.depth = run.furthest;
}

/// A level to choose for: deal the cards and stop the world.
fn offer(mut run: ResMut<Run>, mut time: ResMut<Time<Virtual>>) {
    if run.offer.is_none() && run.owed > 0 && !run.over {
        run.owed -= 1;
        run.offer = Some(run.deal());
        time.pause();
    }
}

/// A card taken: its points go on, and the world goes on (or the next
/// level's cards are dealt).
fn choose(mut chosen: MessageReader<Choose>, mut run: ResMut<Run>, mut time: ResMut<Time<Virtual>>, mut players: Query<(&mut Stats, &mut Health), With<FirstPerson>>) {
    for &Choose(n) in chosen.read() {
        let Some(a) = run.offer.as_ref().and_then(|o| o.get(n)).copied() else { continue };
        run.taken[a as usize] += 1;
        if let Ok((mut s, mut h)) = players.single_mut() {
            a.raise(&mut s, POINTS);
            if a == Attribute::Vitality {
                // (apply_stats keeps the share of health; this is the heal.)
                h.current += POINTS as f32 * HEALTH_PER_VIT;
            }
        }
        run.offer = None;
        if run.owed == 0 {
            time.unpause();
        }
    }
}

/// Start over: the horde cleared, the player as they began, nothing worn.
#[allow(clippy::type_complexity)]
fn restart(
    mut commands: Commands,
    mut restarts: MessageReader<Restart>,
    mut run: ResMut<Run>,
    mut time: ResMut<Time<Virtual>>,
    mut ended: MessageWriter<EndRun>,
    mut players: Query<(&mut Stats, &mut Health, &mut Inventory, &mut Equipment), With<FirstPerson>>,
    motes: Query<Entity, With<Mote>>,
) {
    if restarts.read().count() == 0 {
        return;
    }
    ended.write(EndRun);
    for e in &motes {
        commands.entity(e).despawn();
    }
    if let (Ok((mut s, mut h, mut inv, mut worn)), Some((start, kit))) = (players.single_mut(), run.start.clone()) {
        *s = start;
        *h = Health::full(start.max_health());
        *inv = kit;
        *worn = Equipment::default();
    }
    let (best, farthest) = (run.best.max(run.time), run.farthest.max(run.furthest));
    *run = Run { best, farthest, runs: run.runs + 1, start: run.start.clone(), rng: run.rng, ..default() };
    time.unpause();
}

/// Deaths: a mote for each (what it was worth), and an elite's gear; your
/// own death ends the run.
#[allow(clippy::too_many_arguments)]
fn on_deaths(
    mut commands: Commands,
    mut died: MessageReader<Died>,
    mut run: ResMut<Run>,
    mut time: ResMut<Time<Virtual>>,
    assets: Res<SurvivorsAssets>,
    terrain: Res<Terrain>,
    fallen: Query<(&Health, Option<&crate::bestiary::Level>, Has<Elite>, Has<Raider>), Without<FirstPerson>>,
    mut players: Query<(Entity, &mut Inventory), With<FirstPerson>>,
    mut motes: Query<(&mut Mote, &mut Transform)>,
    mut gathered: MessageWriter<Gathered>,
) {
    let Ok((me, mut inv)) = players.single_mut() else { return };
    for d in died.read() {
        if d.entity == me {
            if !run.over {
                run.over = true;
                run.offer = None;
                run.owed = 0;
                time.pause();
            }
            continue;
        }
        if run.over {
            continue;
        }
        let Ok((h, level, elite, hero)) = fallen.get(d.entity) else { continue };
        run.kills += 1;
        let worth = level.map_or((h.max / XP_PER).max(1.0), |l| l.worth());
        let xp = worth * if elite { ELITE_XP } else { 1.0 };
        drop_mote(&mut commands, &assets, &terrain, &mut motes, d.at, xp);
        // Elites leave gear (heroes leave what they wore already).
        if elite && !hero {
            let t = run.time;
            let gear = find_gear(&mut run.rng, t);
            inv.add(Item::Gear(gear), 1);
            gathered.write(Gathered { by: me, item: Item::Gear(gear), amount: 1 });
        }
    }
}

/// Leave `xp` at `at` (on the ground below), joining a mote close by.
fn drop_mote(commands: &mut Commands, assets: &SurvivorsAssets, terrain: &Terrain, motes: &mut Query<(&mut Mote, &mut Transform)>, at: Vec3, xp: f32) {
    let rest = terrain.raycast(at + Vec3::Y * 1.0, Vec3::NEG_Y, 6.0).map_or(at, |h| h.point) + Vec3::Y * 0.4;
    if let Some((mut m, mut tf)) = motes.iter_mut().filter(|(m, _)| m.pull.is_none()).find(|(m, _)| m.rest.distance(rest) < MERGE) {
        m.xp += xp;
        tf.scale = Vec3::splat(mote_size(m.xp));
        return;
    }
    let tier = if xp >= 20.0 { 2 } else if xp >= 5.0 { 1 } else { 0 };
    commands.spawn((
        Mote { xp, rest, pull: None },
        Mesh3d(assets.mote.clone()),
        MeshMaterial3d(assets.glow[tier].clone()),
        NotShadowCaster,
        Transform::from_translation(rest).with_scale(Vec3::splat(mote_size(xp))),
    ));
}

fn mote_size(xp: f32) -> f32 {
    0.07 + 0.035 * xp.sqrt().min(6.0)
}

/// Motes bob where they lie; near enough (WIS), they fly to you and you
/// take them, learning from them (WIS): a level, maybe.
fn motes(
    mut commands: Commands,
    time: Res<Time>,
    mut run: ResMut<Run>,
    players: Query<(&FirstPerson, &GlobalTransform, &Stats, Option<&Equipment>)>,
    mut motes: Query<(Entity, &mut Mote, &mut Transform)>,
    mut levels: MessageWriter<LevelUp>,
) {
    let dt = time.delta_secs();
    let Some((_, ptf, stats, worn)) = players.iter().find(|(fp, ..)| fp.placed) else { return };
    let stats = crate::stats::effective(stats, worn);
    let to = ptf.translation() + Vec3::Y * 0.6;
    let (magnet, now) = (MAGNET * stats.pickup(), time.elapsed_secs());
    for (e, mut m, mut tf) in &mut motes {
        let d = tf.translation.distance(to);
        if m.pull.is_none() && d < magnet {
            m.pull = Some(3.0);
        }
        match m.pull.as_mut() {
            Some(speed) => {
                *speed += 30.0 * dt;
                let step = (to - tf.translation).normalize_or_zero() * (*speed * dt).min(d);
                tf.translation += step;
            }
            None => tf.translation = m.rest + Vec3::Y * 0.08 * (now * 2.5 + m.rest.x).sin(),
        }
        if tf.translation.distance(to) < TAKE {
            commands.entity(e).despawn();
            if run.gain(m.xp * stats.learning()) {
                levels.write(LevelUp(run.level));
            }
        }
    }
}

/// Gear from an elite, of a tier for how long the run has gone on: bark
/// and hide at first, then hide and stone, then stone, then iron too.
fn find_gear(rng: &mut Rng, time: f32) -> Gear {
    if rng.f() < 0.2 {
        return Gear::Charm(rng.pick(&[Charm::Fang, Charm::Gel, Charm::Wing]));
    }
    let tiers: &[Tier] = match time / 60.0 {
        m if m < 4.0 => &[Tier::Bark, Tier::Bark, Tier::Hide],
        m if m < 8.0 => &[Tier::Hide, Tier::Stone],
        m if m < 12.0 => &[Tier::Stone],
        _ => &[Tier::Stone, Tier::Iron],
    };
    Gear::Armor(rng.pick(&Piece::ALL), rng.pick(tiers))
}

/// Whatever gear you come by, you wear if it's better than what's in its
/// slot (more armour; a charm only into an empty slot).
fn wear_better(mut gathered: MessageReader<Gathered>, mut players: Query<(Entity, &mut Inventory, &mut Equipment), With<FirstPerson>>) {
    let Ok((me, mut inv, mut worn)) = players.single_mut() else { return };
    for g in gathered.read() {
        let (true, Item::Gear(gear)) = (g.by == me, g.item) else { continue };
        let better = match worn.worn[gear.slot()] {
            None => true,
            Some(old) => matches!(gear, Gear::Armor(..)) && gear.bonus().armor > old.bonus().armor,
        };
        if better {
            worn.put_on(&mut inv, gear);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_come_slower_as_you_go() {
        for l in 1..60 {
            assert!(need(l + 1) > need(l));
        }
        assert_eq!(need(1), 5.0);
        let mut run = Run::default();
        assert!(!run.gain(4.0));
        assert!(run.gain(1.0), "the first level");
        assert_eq!((run.level, run.owed, run.xp), (2, 1, 0.0));
        // A lot at once: several levels owed.
        assert!(run.gain(need(2) + need(3) + 1.0));
        assert_eq!((run.level, run.owed, run.xp), (4, 3, 1.0));
    }

    #[test]
    fn three_different_attributes_are_dealt_and_every_one_comes_up() {
        let mut run = Run::default();
        let mut seen = [0; 6];
        for _ in 0..600 {
            let hand = run.deal();
            assert_eq!(hand.len(), 3);
            assert!(hand[0] != hand[1] && hand[1] != hand[2] && hand[0] != hand[2]);
            for a in hand {
                seen[a as usize] += 1;
            }
        }
        // About 300 each.
        assert!(seen.iter().all(|&n| n > 220 && n < 380), "{seen:?}");
    }

    #[test]
    fn each_card_raises_its_attribute_and_says_what_that_does() {
        for a in Attribute::ALL {
            let mut s = Stats::default();
            a.raise(&mut s, POINTS);
            assert_eq!(a.of(&s), 10 + POINTS);
            assert_eq!(Attribute::ALL.iter().filter(|b| b.of(&s) != 10).count(), 1, "{} raised only itself", a.name());
            assert!(a.describe(&Stats::default()).contains("->"));
        }
    }

    #[test]
    fn gear_gets_better_the_longer_the_run() {
        let mut rng = Rng(3);
        let best = |rng: &mut Rng, t: f32| (0..200).filter_map(|_| match find_gear(rng, t) { Gear::Armor(_, tier) => Some(tier), _ => None }).max().unwrap();
        assert_eq!(best(&mut rng, 60.0), Tier::Hide);
        assert_eq!(best(&mut rng, 900.0), Tier::Iron);
    }
}
