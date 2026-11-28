//! What a fighter wears: armour and a charm, in [`SLOTS`] slots, each
//! piece adding armour and nudging STR / DEX / VIT.
//!
//! - **Armour** ([`Piece`] × [`Tier`]): a helm, a body, gloves, legs and
//!   boots, each of bark, hide, stone or iron. A piece's armour is its
//!   [`Piece::weight`] (the body counts most) times its [`Tier::armor`];
//!   a full set is 11 (bark), 22 (hide), 44 (stone) or 55 (iron). Hide is
//!   light (the boots and legs add DEX); stone is heavy (the body and legs
//!   cost DEX) but its gloves hit harder; iron is best (only heroes wear
//!   it: beat one for it).
//! - **Armour cuts damage**: every blow lands for [`damage_taken`] of
//!   itself (`ARMOR_HALF` armour halves it; more keeps helping, less and
//!   less).
//! - **Charms** ([`Charm`]): one worn at a time, a flat stat bonus, made
//!   from what creatures drop (goblin teeth, slime gel, bat wings).
//!
//! [`Equipment`] is a component on anything with [`Stats`]: the player
//! (it comes with every `Inventory`), and fighters that spawn kitted out
//! (raiders, some goblins). `stats::apply_stats` feeds `Equipment::bonus`
//! into what the stats drive; `stats::deal_damage` lets the armour soak
//! blows. Beat a fighter and what it wore is yours (`inventory::loot`).
//!
//! Gear is only numbers for now: bodies don't show it yet (`worn` is what
//! to draw).

use bevy::prelude::*;

use crate::inventory::{Inventory, Item};
use crate::lowpoly::Rng;
use crate::stats::Stats;

/// Slots worn: the five armour pieces, then the charm.
pub const SLOTS: usize = 6;
/// The charm's slot (after the armour pieces).
pub const CHARM_SLOT: usize = 5;
/// This much armour halves the damage a blow does.
pub const ARMOR_HALF: f32 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Piece {
    Helm,
    Body,
    Gloves,
    Legs,
    Boots,
}

impl Piece {
    pub const ALL: [Piece; 5] = [Piece::Helm, Piece::Body, Piece::Gloves, Piece::Legs, Piece::Boots];

    /// How much of a set's armour this piece carries.
    pub fn weight(self) -> u32 {
        match self {
            Piece::Helm => 2,
            Piece::Body => 4,
            Piece::Gloves => 1,
            Piece::Legs => 3,
            Piece::Boots => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tier {
    /// Bark plates laced with leaves: cheap, a little cover.
    Bark,
    /// Wolf hide: light, and quick on the feet.
    Hide,
    /// Stone plates on hide straps: heavy and slow, but tough.
    Stone,
    /// Heroes' iron: the best, and only to be had off a hero.
    Iron,
}

impl Tier {
    pub const ALL: [Tier; 4] = [Tier::Bark, Tier::Hide, Tier::Stone, Tier::Iron];

    /// Armour per unit of `Piece::weight`.
    pub fn armor(self) -> u32 {
        match self {
            Tier::Bark => 1,
            Tier::Hide => 2,
            Tier::Stone => 4,
            Tier::Iron => 5,
        }
    }

    /// Its colour (for drawing it, and for the UI).
    pub fn color(self) -> Color {
        match self {
            Tier::Bark => Color::srgb(0.45, 0.33, 0.2),
            Tier::Hide => Color::srgb(0.55, 0.42, 0.3),
            Tier::Stone => Color::srgb(0.55, 0.56, 0.58),
            Tier::Iron => Color::srgb(0.7, 0.74, 0.8),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Charm {
    /// A string of goblin teeth: +STR.
    Fang,
    /// A bead of slime gel: +VIT.
    Gel,
    /// A bat's wing: +DEX.
    Wing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Gear {
    Armor(Piece, Tier),
    Charm(Charm),
}

/// What gear adds: stat points (may be negative) and armour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bonus {
    pub strength: i32,
    pub dexterity: i32,
    pub vitality: i32,
    pub armor: u32,
}

impl std::ops::Add for Bonus {
    type Output = Bonus;
    fn add(self, b: Bonus) -> Bonus {
        Bonus { strength: self.strength + b.strength, dexterity: self.dexterity + b.dexterity, vitality: self.vitality + b.vitality, armor: self.armor + b.armor }
    }
}

impl Bonus {
    const fn stats(strength: i32, dexterity: i32, vitality: i32) -> Self {
        Self { strength, dexterity, vitality, armor: 0 }
    }

    /// "+4 armor, +1 STR, -1 DEX" (empty if nothing).
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if self.armor > 0 {
            parts.push(format!("+{} armor", self.armor));
        }
        for (v, name) in [(self.strength, "STR"), (self.dexterity, "DEX"), (self.vitality, "VIT")] {
            if v != 0 {
                parts.push(format!("{v:+} {name}"));
            }
        }
        parts.join(", ")
    }
}

impl Stats {
    /// These stats with `bonus` added (never below 1).
    pub fn with(self, bonus: Bonus) -> Stats {
        let add = |v: u32, d: i32| (v as i32 + d).max(1) as u32;
        Stats { strength: add(self.strength, bonus.strength), dexterity: add(self.dexterity, bonus.dexterity), vitality: add(self.vitality, bonus.vitality), ..self }
    }
}

impl Gear {
    /// Every piece of gear there is.
    pub fn all() -> impl Iterator<Item = Gear> {
        let armor = Tier::ALL.into_iter().flat_map(|t| Piece::ALL.into_iter().map(move |p| Gear::Armor(p, t)));
        armor.chain([Charm::Fang, Charm::Gel, Charm::Wing].map(Gear::Charm))
    }

    /// The slot it's worn in.
    pub fn slot(self) -> usize {
        match self {
            Gear::Armor(p, _) => p as usize,
            Gear::Charm(_) => CHARM_SLOT,
        }
    }

    pub fn bonus(self) -> Bonus {
        let Gear::Armor(piece, tier) = self else {
            return match self {
                Gear::Charm(Charm::Fang) => Bonus::stats(2, 0, 0),
                Gear::Charm(Charm::Gel) => Bonus::stats(0, 0, 3),
                _ => Bonus::stats(0, 2, 0),
            };
        };
        use {Piece::*, Tier::*};
        let stats = match (tier, piece) {
            (Hide, Legs | Boots) => Bonus::stats(0, 1, 0),
            (Stone, Body) => Bonus::stats(0, -2, 0),
            (Stone, Legs) => Bonus::stats(0, -1, 0),
            (Stone, Gloves) => Bonus::stats(1, 0, 0),
            (Iron, Body) => Bonus::stats(0, -1, 2),
            (Iron, Helm) => Bonus::stats(0, 0, 1),
            (Iron, Gloves) => Bonus::stats(2, 0, 0),
            _ => Bonus::default(),
        };
        Bonus { armor: piece.weight() * tier.armor(), ..stats }
    }

    pub fn name(self) -> &'static str {
        const NAMES: [[&str; 5]; 4] = [
            ["Bark helm", "Bark vest", "Bark gloves", "Bark greaves", "Bark sandals"],
            ["Hide cap", "Hide jerkin", "Hide gloves", "Hide leggings", "Hide boots"],
            ["Stone helm", "Stone cuirass", "Stone gauntlets", "Stone greaves", "Stone boots"],
            ["Iron helm", "Iron hauberk", "Iron gauntlets", "Iron greaves", "Iron boots"],
        ];
        match self {
            Gear::Armor(p, t) => NAMES[t as usize][p as usize],
            Gear::Charm(Charm::Fang) => "Fang charm",
            Gear::Charm(Charm::Gel) => "Gel charm",
            Gear::Charm(Charm::Wing) => "Wing charm",
        }
    }
}

/// Slot names, in slot order.
pub const SLOT_NAMES: [&str; SLOTS] = ["Head", "Body", "Hands", "Legs", "Feet", "Charm"];

/// What a blow does through `armor`: 1 bare, 1/2 at `ARMOR_HALF`.
pub fn damage_taken(armor: u32) -> f32 {
    ARMOR_HALF / (ARMOR_HALF + armor as f32)
}

/// What one fighter wears.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct Equipment {
    pub worn: [Option<Gear>; SLOTS],
}

impl Equipment {
    /// Wearing all of `gear` (later pieces replace earlier ones in a slot).
    pub fn of(gear: impl IntoIterator<Item = Gear>) -> Self {
        let mut e = Self::default();
        for g in gear {
            e.worn[g.slot()] = Some(g);
        }
        e
    }

    /// Everything worn, summed.
    pub fn bonus(&self) -> Bonus {
        self.worn.iter().flatten().fold(Bonus::default(), |b, g| b + g.bonus())
    }

    /// Put on `gear` from `inv` (what was in its slot goes back in).
    /// False if `inv` doesn't have it.
    pub fn put_on(&mut self, inv: &mut Inventory, gear: Gear) -> bool {
        if !inv.take(Item::Gear(gear), 1) {
            return false;
        }
        if let Some(old) = self.worn[gear.slot()].replace(gear) {
            inv.add(Item::Gear(old), 1);
        }
        true
    }

    /// Take off what's in `slot`, back into `inv`.
    pub fn take_off(&mut self, inv: &mut Inventory, slot: usize) -> Option<Gear> {
        let gear = self.worn.get_mut(slot)?.take()?;
        inv.add(Item::Gear(gear), 1);
        Some(gear)
    }

    /// A random kit for a fighter: each armour piece with chance `each`,
    /// of a tier from `tiers`.
    pub fn random(rng: &mut Rng, each: f32, tiers: &[Tier]) -> Self {
        let mut e = Self::default();
        for p in Piece::ALL {
            if rng.range(0.0, 1.0) < each {
                e.worn[p as usize] = Some(Gear::Armor(p, rng.pick(tiers)));
            }
        }
        e
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_sets_grow_tier_by_tier_and_armor_has_diminishing_returns() {
        let set = |t| Equipment::of(Piece::ALL.map(|p| Gear::Armor(p, t))).bonus().armor;
        assert_eq!(Tier::ALL.map(set), [11, 22, 44, 55]);
        assert_eq!(damage_taken(0), 1.0);
        assert!((damage_taken(50) - 0.5).abs() < 1e-6);
        let mut last = 1.0;
        for a in 1..200 {
            assert!(damage_taken(a) < last);
            last = damage_taken(a);
        }
        // Stone is slow: a stone body and legs cost 3 DEX.
        assert_eq!(Equipment::of(Piece::ALL.map(|p| Gear::Armor(p, Tier::Stone))).bonus().dexterity, -3);
    }

    #[test]
    fn putting_on_gear_takes_it_from_the_inventory_and_swaps_what_was_worn() {
        let mut inv = Inventory::default();
        let mut eq = Equipment::default();
        let (bark, hide) = (Gear::Armor(Piece::Body, Tier::Bark), Gear::Armor(Piece::Body, Tier::Hide));
        assert!(!eq.put_on(&mut inv, bark), "can't wear what you don't have");
        inv.add(Item::Gear(bark), 1);
        inv.add(Item::Gear(hide), 1);
        assert!(eq.put_on(&mut inv, bark));
        assert_eq!((inv.count(Item::Gear(bark)), eq.bonus().armor), (0, 4));
        assert!(eq.put_on(&mut inv, hide));
        assert_eq!((inv.count(Item::Gear(bark)), inv.count(Item::Gear(hide))), (1, 0), "the bark vest comes back off");
        assert_eq!(eq.take_off(&mut inv, Piece::Body as usize), Some(hide));
        assert_eq!((eq.bonus(), inv.count(Item::Gear(hide))), (Bonus::default(), 1));
        assert_eq!(eq.take_off(&mut inv, Piece::Body as usize), None);
    }

    #[test]
    fn stat_bonuses_never_take_a_stat_below_one() {
        let s = Stats::new(10, 2, 10).with(Bonus { strength: 3, dexterity: -5, vitality: 0, armor: 0 });
        assert_eq!(s, Stats::new(13, 1, 10));
        // Every piece has a name and fits its own slot.
        for g in Gear::all() {
            assert!(!g.name().is_empty() && g.slot() < SLOTS);
            assert!(Equipment::of([g]).worn[g.slot()] == Some(g));
        }
    }
}
