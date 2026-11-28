//! Monster levels: every kind of wild thing (a [`Breed`]) has RPG stats
//! like the player's, set by its [`Profile`]:
//!
//! - **At level 1**, its own spread of the six attributes: a slime is tough
//!   (VIT, END) and slow (DEX), a bat quick (DEX) and frail (VIT).
//! - **Stats per level**: how many points each level adds, spread by the
//!   breed's leaning. It's how dangerous the breed is: a slime gets few
//!   (and into defence), so even a high-level slime is less of a threat
//!   than a wolf of the same level, whose points go into STR.
//! - **Worth**: the experience it gives, growing with its level.
//!
//! Give a monster a [`Level`] and [`level_up`] sets its [`Stats`] (and
//! fills its health) from the profile. Monsters without one keep the stats
//! they were spawned with (the dungeon's).

use bevy::prelude::*;

use crate::stats::{AVERAGE, Health, Stats};

/// Kinds of monster, as far as their stats go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Breed {
    Slime,
    Rat,
    Wolf,
    Boar,
    Bat,
    Toad,
    Goblin,
    /// An armed human come to hunt you (a raider).
    Hero,
}

/// How a breed's stats come about.
#[derive(Clone, Copy, Debug)]
pub struct Profile {
    /// At level 1: STR, DEX, VIT, END, INT, WIS.
    pub base: [u32; 6],
    /// Points each level adds...
    pub per_level: f32,
    /// ...shared out between the attributes like this (sums to 1).
    pub leaning: [f32; 6],
    /// Experience at level 1.
    pub worth: f32,
}

impl Breed {
    pub const ALL: [Breed; 8] = [Breed::Slime, Breed::Rat, Breed::Wolf, Breed::Boar, Breed::Bat, Breed::Toad, Breed::Goblin, Breed::Hero];

    pub fn name(self) -> &'static str {
        match self {
            Breed::Slime => "Slime",
            Breed::Rat => "Rat",
            Breed::Wolf => "Wolf",
            Breed::Boar => "Boar",
            Breed::Bat => "Bat",
            Breed::Toad => "Toad",
            Breed::Goblin => "Goblin",
            Breed::Hero => "Hero",
        }
    }

    pub fn profile(self) -> Profile {
        const A: u32 = AVERAGE;
        match self {
            // Weak: soft and slow at first, and it grows tougher, not
            // deadlier.
            Breed::Slime => Profile { base: [8, 8, 3, A, A, A], per_level: 1.5, leaning: [0.2, 0.0, 0.45, 0.35, 0.0, 0.0], worth: 1.0 },
            // The weakest: quick and frail, and it hardly grows.
            Breed::Rat => Profile { base: [6, 15, 2, 6, A, A], per_level: 1.0, leaning: [0.4, 0.3, 0.3, 0.0, 0.0, 0.0], worth: 0.6 },
            // Dangerous: quick, and every level hits harder.
            Breed::Wolf => Profile { base: [10, 14, 5, 8, A, A], per_level: 3.0, leaning: [0.45, 0.25, 0.3, 0.0, 0.0, 0.0], worth: 2.0 },
            // Slow and tough: a hard hit, but it takes a while to come.
            Breed::Boar => Profile { base: [12, 8, 8, 12, A, A], per_level: 2.5, leaning: [0.35, 0.0, 0.35, 0.3, 0.0, 0.0], worth: 3.0 },
            // Quick and frail; a nuisance more than a threat.
            Breed::Bat => Profile { base: [6, 18, 1, 6, A, A], per_level: 2.0, leaning: [0.4, 0.4, 0.2, 0.0, 0.0, 0.0], worth: 1.0 },
            // Spits from afar; soft if you get to it.
            Breed::Toad => Profile { base: [9, 9, 4, 8, A, A], per_level: 2.0, leaning: [0.45, 0.15, 0.3, 0.1, 0.0, 0.0], worth: 2.0 },
            // All-rounders with clubs.
            Breed::Goblin => Profile { base: [9, 13, 5, 9, A, A], per_level: 2.5, leaning: [0.35, 0.15, 0.3, 0.2, 0.0, 0.0], worth: 3.0 },
            // The most dangerous: strong, tough, and their reach grows (INT).
            Breed::Hero => Profile { base: [12, 10, 12, A, A, A], per_level: 3.5, leaning: [0.3, 0.0, 0.3, 0.2, 0.2, 0.0], worth: 8.0 },
        }
    }

    /// Stats at `level`, for a body `size` times the usual (slimes and
    /// wolves come in sizes: bigger ones are stronger and tougher, big
    /// slimes slower too).
    pub fn stats(self, level: u32, size: f32) -> Stats {
        let p = self.profile();
        let points = p.per_level * level.saturating_sub(1) as f32;
        let mut v = p.base.map(|b| b as f32);
        for (v, lean) in v.iter_mut().zip(p.leaning) {
            *v += points * lean;
        }
        match self {
            Breed::Slime => {
                v[0] += 4.0 * (size - 1.0);
                v[1] -= 3.0 * (size - 1.0);
                v[2] *= size;
            }
            Breed::Wolf | Breed::Boar => {
                v[0] *= size;
                v[2] *= size;
            }
            _ => {}
        }
        Stats::all(v.map(|v| v.round().max(1.0) as u32))
    }

    /// Experience for beating one at `level` (`size` as for `stats`): its
    /// worth, and a third more each level.
    pub fn worth(self, level: u32, size: f32) -> f32 {
        let size = if matches!(self, Breed::Slime | Breed::Wolf | Breed::Boar) { size } else { 1.0 };
        self.profile().worth * size * (1.0 + level.saturating_sub(1) as f32 / 3.0)
    }
}

/// A monster's breed and level (and body size): [`level_up`] gives it the
/// stats for them.
#[derive(Component, Clone, Copy, Debug)]
pub struct Level {
    pub breed: Breed,
    pub level: u32,
    pub size: f32,
}

impl Level {
    pub fn stats(&self) -> Stats {
        self.breed.stats(self.level, self.size)
    }

    pub fn worth(&self) -> f32 {
        self.breed.worth(self.level, self.size)
    }
}

pub struct BestiaryPlugin;

impl Plugin for BestiaryPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, level_up);
    }
}

/// A monster given a level (or a new one) takes its stats, at full health.
fn level_up(mut monsters: Query<(&Level, &mut Stats, &mut Health), Changed<Level>>) {
    for (l, mut s, mut h) in &mut monsters {
        *s = l.stats();
        *h = Health::full(s.max_health());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_profile_leans_somewhere_and_level_1_is_its_base() {
        for b in Breed::ALL {
            let p = b.profile();
            assert!((p.leaning.iter().sum::<f32>() - 1.0).abs() < 1e-4, "{}", b.name());
            assert_eq!(b.stats(1, 1.0), Stats::all(p.base), "{}", b.name());
        }
    }

    #[test]
    fn levels_make_monsters_stronger_and_worth_more() {
        for b in Breed::ALL {
            let (lo, hi) = (b.stats(1, 1.0), b.stats(20, 1.0));
            assert!(hi.max_health() > lo.max_health(), "{}", b.name());
            assert!(b.worth(20, 1.0) > b.worth(1, 1.0));
        }
    }

    #[test]
    fn a_slime_is_less_of_a_threat_than_a_wolf_at_any_level() {
        for level in [1, 10, 30] {
            let (slime, wolf) = (Breed::Slime.stats(level, 1.0), Breed::Wolf.stats(level, 1.0));
            assert!(wolf.might() > slime.might() && wolf.speed() > slime.speed(), "level {level}");
        }
        // And the gap widens: a wolf's points go into hitting harder.
        let gap = |l| Breed::Wolf.stats(l, 1.0).might() - Breed::Slime.stats(l, 1.0).might();
        assert!(gap(30) > gap(1) * 3.0);
        // A slime's go into lasting: better armoured than a wolf by level 30.
        assert!(Breed::Slime.stats(30, 1.0).armor() > Breed::Wolf.stats(30, 1.0).armor());
    }

    #[test]
    fn rats_lead_up_to_wolves() {
        // A rat is the easier wolf: weaker, frailer, worth less, at any level.
        for level in [1, 10, 30] {
            let (rat, wolf) = (Breed::Rat.stats(level, 1.0), Breed::Wolf.stats(level, 1.0));
            assert!(rat.might() < wolf.might() && rat.max_health() < wolf.max_health(), "level {level}");
        }
        assert!(Breed::Rat.worth(5, 1.0) < Breed::Wolf.worth(5, 1.0));
        // A boar takes the most beating of the beasts.
        assert!(Breed::Boar.stats(10, 1.0).max_health() > Breed::Wolf.stats(10, 1.0).max_health());
    }

    #[test]
    fn bigger_slimes_are_tougher_and_slower() {
        let (small, big) = (Breed::Slime.stats(5, 0.6), Breed::Slime.stats(5, 2.0));
        assert!(big.max_health() > small.max_health() && big.might() > small.might() && big.speed() < small.speed());
    }
}
