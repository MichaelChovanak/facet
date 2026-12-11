//! RPG stats on the player and creatures, and the health they fight over:
//!
//! - **STR** (`Stats::might`, `Stats::carve`): damage dealt, and how big and
//!   deep a weapon's marks carve into terrain and trees.
//! - **DEX** (`Stats::speed`, `Stats::jump`): movement speed, and jump
//!   height for the player.
//! - **VIT** (`Stats::max_health`): 10 health per point.
//! - **END** (`Stats::armor`, `Stats::regen`): natural armour (soaking blows
//!   like worn armour) and health regained a second.
//! - **INT** (`Stats::extent`): how far blows reach (a slash's or punch's
//!   force, a spear's thrust) and how far arrows fly.
//! - **WIS** (`Stats::learning`, `Stats::pickup`): experience gained, and
//!   how far off experience comes to you (the survivors game).
//!
//! `Stats` are a body's own; what it wears (`equipment`) adds to them
//! wherever they're applied, and its armour soaks every blow.
//!
//! 10 is average: every multiplier is 1 there. Stats feed the systems that
//! already exist; nothing else needs to know about them:
//! - the wielder's `Combat::power` / `Combat::carve` / `Combat::extent` (the
//!   player's resource, and each armed human's own)
//! - `FirstPerson::speed_scale` / `jump_scale`, and `Creature::agility`
//! - `Health::max`, kept in step with VIT
//!
//! Every [`CombatHit`] on something with [`Health`] takes its `damage` off,
//! less what its armour (worn, and END's) soaks (in `PostUpdate`, after
//! every system that strikes has run). END heals it again over time. At zero it
//! sends [`Died`] once; what dying means is up to whoever listens (slimes
//! burst, humans fall apart, the demo respawns the player). Things without
//! `Health` (training dummies) can't be hurt, and nor can anything while its
//! `Health::immune` lasts (the player's dodge roll).

use bevy::prelude::*;

use crate::armed::Armed;
use crate::combat::{Combat, CombatHit, CombatSet};
use crate::creature::{Creature, CreatureSet};
use crate::equipment::{Equipment, damage_taken};
use crate::player::FirstPerson;

/// The average value of every stat (all multipliers are 1 here).
pub const AVERAGE: u32 = 10;
/// Health per point of VIT.
pub const HEALTH_PER_VIT: f32 = 10.0;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stats {
    pub strength: u32,
    pub dexterity: u32,
    pub vitality: u32,
    pub endurance: u32,
    pub intelligence: u32,
    pub wisdom: u32,
}

impl Default for Stats {
    fn default() -> Self {
        Self::new(AVERAGE, AVERAGE, AVERAGE)
    }
}

impl Stats {
    /// STR, DEX and VIT; END, INT and WIS average.
    pub const fn new(strength: u32, dexterity: u32, vitality: u32) -> Self {
        Self { strength, dexterity, vitality, endurance: AVERAGE, intelligence: AVERAGE, wisdom: AVERAGE }
    }

    /// Every stat, in order: STR, DEX, VIT, END, INT, WIS.
    pub const fn all(v: [u32; 6]) -> Self {
        Self { strength: v[0], dexterity: v[1], vitality: v[2], endurance: v[3], intelligence: v[4], wisdom: v[5] }
    }

    /// Damage multiplier from STR: +7% a point.
    pub fn might(&self) -> f32 {
        (1.0 + 0.07 * (self.strength as f32 - AVERAGE as f32)).max(0.3)
    }

    /// Size of the marks a weapon carves, from STR: +4% a point.
    pub fn carve(&self) -> f32 {
        (1.0 + 0.04 * (self.strength as f32 - AVERAGE as f32)).max(0.5)
    }

    /// Movement speed multiplier from DEX: +3% a point.
    pub fn speed(&self) -> f32 {
        (1.0 + 0.03 * (self.dexterity as f32 - AVERAGE as f32)).max(0.5)
    }

    /// Jump (takeoff speed) multiplier from DEX: +2% a point, so height
    /// grows ~4% a point.
    pub fn jump(&self) -> f32 {
        (1.0 + 0.02 * (self.dexterity as f32 - AVERAGE as f32)).max(0.6)
    }

    pub fn max_health(&self) -> f32 {
        (self.vitality as f32 * HEALTH_PER_VIT).max(1.0)
    }

    /// Natural armour from END: 2 a point above average (none below).
    pub fn armor(&self) -> u32 {
        2 * self.endurance.saturating_sub(AVERAGE)
    }

    /// Health regained a second, from END: 0.2 a point above average.
    pub fn regen(&self) -> f32 {
        0.2 * self.endurance.saturating_sub(AVERAGE) as f32
    }

    /// Reach multiplier from INT (blows' force, thrusts, arrows' flight):
    /// +4% a point.
    pub fn extent(&self) -> f32 {
        (1.0 + 0.04 * (self.intelligence as f32 - AVERAGE as f32)).max(0.5)
    }

    /// Experience multiplier from WIS: +5% a point.
    pub fn learning(&self) -> f32 {
        (1.0 + 0.05 * (self.wisdom as f32 - AVERAGE as f32)).max(0.5)
    }

    /// How far experience comes to you, multiplier from WIS: +8% a point.
    pub fn pickup(&self) -> f32 {
        (1.0 + 0.08 * (self.wisdom as f32 - AVERAGE as f32)).max(0.5)
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Health {
    pub current: f32,
    pub max: f32,
    /// 1 when just hurt, fading to 0 (for flashes and health bars).
    pub hurt: f32,
    /// Seconds left of being untouchable (a dodge roll's i-frames): blows
    /// take nothing while it lasts.
    pub immune: f32,
}

impl Health {
    pub fn full(max: f32) -> Self {
        Self { current: max, max, hurt: 0.0, immune: 0.0 }
    }

    /// Take damage (none while immune); true if this blow brought it to zero.
    pub fn take(&mut self, damage: f32) -> bool {
        if self.immune > 0.0 {
            return false;
        }
        let was_alive = self.current > 0.0;
        self.current = (self.current - damage).max(0.0);
        self.hurt = 1.0;
        was_alive && self.current <= 0.0
    }

    pub fn alive(&self) -> bool {
        self.current > 0.0
    }

    pub fn fraction(&self) -> f32 {
        self.current / self.max.max(1e-3)
    }
}

/// Something's health ran out.
#[derive(Message, Clone, Copy, Debug)]
pub struct Died {
    pub entity: Entity,
    /// Where it stood.
    pub at: Vec3,
    /// The blow that did it.
    pub hit: CombatHit,
}

/// Damage is dealt here; listen for [`Died`] after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct DamageSet;

pub struct StatsPlugin;

impl Plugin for StatsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Died>()
            .add_systems(Update, (apply_stats.before(CombatSet).before(CreatureSet), regenerate))
            .add_systems(PostUpdate, (deal_damage, fade_hurt).chain().in_set(DamageSet));
    }
}

/// Feed stats into what they affect. Cheap enough to run every frame (and
/// it means a stat change takes effect at once, wherever it came from).
#[allow(clippy::type_complexity)]
fn apply_stats(
    mut combat: ResMut<Combat>,
    mut players: Query<(&Stats, Option<&Equipment>, &mut FirstPerson)>,
    mut armed: Query<(&Stats, Option<&Equipment>, &mut Armed)>,
    mut creatures: Query<(&Stats, Option<&Equipment>, &mut Creature)>,
    mut health: Query<(&Stats, Option<&Equipment>, &mut Health), Or<(Changed<Stats>, Changed<Equipment>)>>,
) {
    for (s, e, mut fp) in &mut players {
        let s = &effective(s, e);
        fp.speed_scale = s.speed();
        fp.jump_scale = s.jump();
        combat.power = s.might() * combat.grade.damage();
        combat.carve = s.carve() * combat.grade.carve();
        combat.extent = s.extent();
    }
    for (s, e, mut a) in &mut armed {
        let s = &effective(s, e);
        a.combat.power = s.might() * a.combat.grade.damage();
        a.combat.carve = s.carve() * a.combat.grade.carve();
        a.combat.extent = s.extent();
    }
    for (s, e, mut c) in &mut creatures {
        c.agility = effective(s, e).speed();
    }
    // VIT changed: same share of health, new maximum.
    for (s, e, mut h) in &mut health {
        let max = effective(s, e).max_health();
        if (max - h.max).abs() > 1e-3 {
            h.current = h.fraction() * max;
            h.max = max;
        }
    }
}

/// A body's stats with what it wears.
pub fn effective(s: &Stats, worn: Option<&Equipment>) -> Stats {
    worn.map_or(*s, |e| s.with(e.bonus()))
}

/// Every blow takes its damage (less what armour, worn and END's, soaks)
/// off its target.
fn deal_damage(mut hits: MessageReader<CombatHit>, mut targets: Query<(&mut Health, &GlobalTransform, Option<&Stats>, Option<&Equipment>)>, mut died: MessageWriter<Died>) {
    for hit in hits.read() {
        let Ok((mut h, tf, stats, worn)) = targets.get_mut(hit.target) else { continue };
        let armor = worn.map_or(0, |e| e.bonus().armor) + stats.map_or(0, |s| effective(s, worn).armor());
        if h.take(hit.damage * damage_taken(armor)) {
            died.write(Died { entity: hit.target, at: tf.translation(), hit: *hit });
        }
    }
}

/// END heals the living, a little every second.
fn regenerate(time: Res<Time>, mut q: Query<(&Stats, Option<&Equipment>, &mut Health)>) {
    for (s, e, mut h) in &mut q {
        let rate = effective(s, e).regen();
        if rate > 0.0 && h.alive() {
            h.current = (h.current + rate * time.delta_secs()).min(h.max);
        }
    }
}

fn fade_hurt(time: Res<Time>, mut q: Query<&mut Health>) {
    for mut h in &mut q {
        if h.hurt > 0.0 {
            h.hurt = (h.hurt - time.delta_secs() * 2.5).max(0.0);
        }
        if h.immune > 0.0 {
            h.immune = (h.immune - time.delta_secs()).max(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_hurts_while_immune() {
        let mut h = Health::full(50.0);
        h.immune = 0.2;
        assert!(!h.take(80.0));
        assert_eq!((h.current, h.hurt), (50.0, 0.0));
        h.immune = 0.0;
        assert!(h.take(80.0));
    }

    #[test]
    fn average_stats_change_nothing() {
        let s = Stats::default();
        assert_eq!((s.might(), s.carve(), s.speed(), s.jump()), (1.0, 1.0, 1.0, 1.0));
        assert_eq!((s.extent(), s.learning(), s.pickup()), (1.0, 1.0, 1.0));
        assert_eq!((s.max_health(), s.armor(), s.regen()), (100.0, 0, 0.0));
    }

    #[test]
    fn more_of_a_stat_is_always_better() {
        for v in 1..40 {
            let (a, b) = (Stats::all([v; 6]), Stats::all([v + 1; 6]));
            assert!(b.might() >= a.might() && b.carve() >= a.carve());
            assert!(b.speed() >= a.speed() && b.jump() >= a.jump());
            assert!(b.max_health() > a.max_health());
            assert!(b.armor() >= a.armor() && b.regen() >= a.regen());
            assert!(b.extent() >= a.extent() && b.learning() >= a.learning() && b.pickup() >= a.pickup());
        }
        // INT 100 reaches 4.6x as far; END 20 is 20 armour and 2 health a second.
        assert!((Stats::all([10, 10, 10, 10, 100, 10]).extent() - 4.6).abs() < 1e-4);
        let tough = Stats::all([10, 10, 10, 20, 10, 10]);
        assert_eq!((tough.armor(), tough.regen()), (20, 2.0));
        // A strong fighter hits ~1.7x as hard and carves 1.4x as deep.
        let strong = Stats::new(20, 10, 10);
        assert!((strong.might() - 1.7).abs() < 1e-4 && (strong.carve() - 1.4).abs() < 1e-4);
    }

    #[test]
    fn health_dies_once() {
        let mut h = Health::full(30.0);
        assert!(!h.take(20.0));
        assert!(h.take(15.0), "the killing blow");
        assert!(!h.alive() && h.current == 0.0);
        assert!(!h.take(5.0), "already dead: no second death");
    }
}
