//! What a player carries: materials gathered from what they break, and
//! weapons taken from fighters they beat.
//!
//! - **Gathering.** Whatever a wielder's strikes break off the world (the
//!   carve's samples, and every piece that falls because of it: a felled
//!   treetop is all wood and leaves) goes straight into its `Inventory`:
//!   each sample (voxel) yields its material's `mat::yield_of` (fractions
//!   carry over to the next pickup). A 1 m block of anything costs 16
//!   (`mat::BUILT` a sample) and gives that back when broken; the wild
//!   world gives more, the denser the richer (stone 0.8 a sample, soil
//!   0.75, a trunk 0.5, leaves 0.02: a whole crown is ten bundles of
//!   thatch). `Combat::step` stamps the terrain it
//!   carves with its owner (`Terrain::sculptor`); `debris` reports each
//!   owned piece as a [`Broken`]; `gather` sorts it into items.
//! - **Loot.** Landing the blow that beats an armed human hands you its
//!   weapon.
//! - **Crafting.** `RECIPES` turn materials into weapons and building
//!   stuff; `Inventory::craftable` lists the ones you have enough for.
//! - **Hotbar.** `HOTBAR` slots, each empty (bare fists) or holding an
//!   item; `selected` is the one in hand. Items stay in the hotbar until
//!   they run out.

use bevy::prelude::*;

use crate::armed::Armed;
use crate::combat::{Grade, WeaponKind};
use crate::debris::Broken;
use crate::field::MaterialId;
use crate::palette::mat;
use crate::stats::{DamageSet, Died};

/// Hotbar slots (keys 1..=HOTBAR).
pub const HOTBAR: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item {
    Wood,
    Leaves,
    Dirt,
    Stone,
    Sand,
    Snow,
    Brick,
    /// A branch to swing: a sword's moves, softer blows.
    WoodenSword,
    /// A long branch whittled to a point.
    WoodenSpear,
    Sword,
    Spear,
    Bow,
    /// The dungeon Core, carried (see `dungeon`).
    Core,
}

impl Item {
    /// What breaking a sample of `m` yields.
    pub fn from_material(m: MaterialId) -> Option<Item> {
        Some(match m {
            mat::SOIL | mat::EARTH => Item::Dirt,
            mat::THATCH => Item::Leaves,
            mat::STONE => Item::Stone,
            m if mat::CUT_STONE.contains(&m) => Item::Stone,
            mat::SAND => Item::Sand,
            mat::SNOW => Item::Snow,
            mat::BRICK => Item::Brick,
            mat::WOOD | mat::BARK | mat::PALM_BARK => Item::Wood,
            m if mat::is_tree(m) => Item::Leaves,
            _ => return None,
        })
    }

    /// The material it builds, if it's a material.
    pub fn builds(self) -> Option<MaterialId> {
        Some(match self {
            Item::Wood => mat::WOOD,
            Item::Leaves => mat::THATCH,
            Item::Dirt => mat::EARTH,
            Item::Stone => mat::STONE,
            Item::Sand => mat::SAND,
            Item::Snow => mat::SNOW,
            Item::Brick => mat::BRICK,
            _ => return None,
        })
    }

    /// The weapon it is, if it's a weapon.
    pub fn weapon(self) -> Option<WeaponKind> {
        Some(match self {
            Item::Sword | Item::WoodenSword => WeaponKind::Sword,
            Item::Spear | Item::WoodenSpear => WeaponKind::Spear,
            Item::Bow => WeaponKind::Bow,
            _ => return None,
        })
    }

    /// What a weapon is made of.
    pub fn grade(self) -> Grade {
        match self {
            Item::WoodenSword | Item::WoodenSpear => Grade::Wood,
            _ => Grade::Steel,
        }
    }

    /// The item a weapon is (bare fists aren't one).
    pub fn from_weapon(w: WeaponKind, grade: Grade) -> Option<Item> {
        Some(match (w, grade) {
            (WeaponKind::Sword, Grade::Wood) => Item::WoodenSword,
            (WeaponKind::Spear, Grade::Wood) => Item::WoodenSpear,
            (WeaponKind::Sword, _) => Item::Sword,
            (WeaponKind::Spear, _) => Item::Spear,
            (WeaponKind::Bow, _) => Item::Bow,
            (WeaponKind::Fists, _) => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Item::Wood => "Wood",
            Item::Leaves => "Leaves",
            Item::Dirt => "Dirt",
            Item::Stone => "Stone",
            Item::Sand => "Sand",
            Item::Snow => "Snow",
            Item::Brick => "Brick",
            Item::WoodenSword => "Wooden sword",
            Item::WoodenSpear => "Wooden spear",
            Item::Sword => "Sword",
            Item::Spear => "Spear",
            Item::Bow => "Bow",
            Item::Core => "Core",
        }
    }
}

/// Turns `needs` into `count` of `makes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recipe {
    pub makes: Item,
    pub count: u32,
    pub needs: &'static [(Item, u32)],
}

/// Everything that can be crafted. A 1 m block of any material is 16.
pub const RECIPES: &[Recipe] = &[
    // A stout branch, trimmed.
    Recipe { makes: Item::WoodenSword, count: 1, needs: &[(Item::Wood, 6)] },
    // A long branch, its end whittled to a point.
    Recipe { makes: Item::WoodenSpear, count: 1, needs: &[(Item::Wood, 8)] },
    // A stone blade on a wooden grip.
    Recipe { makes: Item::Sword, count: 1, needs: &[(Item::Stone, 24), (Item::Wood, 6)] },
    // A long shaft with a stone point.
    Recipe { makes: Item::Spear, count: 1, needs: &[(Item::Wood, 20), (Item::Stone, 8)] },
    // A bent stave strung with twisted leaf fibre.
    Recipe { makes: Item::Bow, count: 1, needs: &[(Item::Wood, 16), (Item::Leaves, 12)] },
    // Fired clay: a block of bricks from a block and a half of dirt.
    Recipe { makes: Item::Brick, count: 16, needs: &[(Item::Dirt, 24)] },
];

/// Everything one wielder carries, and its hotbar.
#[derive(Component, Clone, Debug, Default)]
pub struct Inventory {
    /// (item, how many), in the order first gathered. Never zero.
    pub items: Vec<(Item, u32)>,
    pub hotbar: [Option<Item>; HOTBAR],
    /// The hotbar slot in hand.
    pub selected: usize,
    /// Fractions of items gathered but not yet whole.
    pub partial: Vec<(Item, f32)>,
}

impl Inventory {
    pub fn count(&self, item: Item) -> u32 {
        self.items.iter().find(|(i, _)| *i == item).map_or(0, |(_, n)| *n)
    }

    pub fn add(&mut self, item: Item, n: u32) {
        if n == 0 {
            return;
        }
        match self.items.iter_mut().find(|(i, _)| *i == item) {
            Some((_, have)) => *have = have.saturating_add(n),
            None => self.items.push((item, n)),
        }
    }

    /// Use up `n` (all or nothing). Run out and it leaves the inventory
    /// and the hotbar.
    pub fn take(&mut self, item: Item, n: u32) -> bool {
        let Some(k) = self.items.iter().position(|(i, _)| *i == item) else { return n == 0 };
        if self.items[k].1 < n {
            return false;
        }
        self.items[k].1 -= n;
        if self.items[k].1 == 0 {
            self.items.remove(k);
            for slot in &mut self.hotbar {
                if *slot == Some(item) {
                    *slot = None;
                }
            }
        }
        true
    }

    /// Put `item` (or nothing: bare fists) in hotbar `slot`. An item sits
    /// in one slot at a time, so it moves there from any other.
    pub fn assign(&mut self, slot: usize, item: Option<Item>) {
        if slot >= HOTBAR || item.is_some_and(|i| self.count(i) == 0) {
            return;
        }
        if item.is_some() {
            for s in &mut self.hotbar {
                if *s == item {
                    *s = None;
                }
            }
        }
        self.hotbar[slot] = item;
    }

    /// Add `amount` (fractional): whatever makes up a whole item goes in,
    /// the rest waits for the next. Returns how many whole items went in.
    pub fn add_partial(&mut self, item: Item, amount: f32) -> u32 {
        let k = match self.partial.iter().position(|(i, _)| *i == item) {
            Some(k) => k,
            None => {
                self.partial.push((item, 0.0));
                self.partial.len() - 1
            }
        };
        let total = self.partial[k].1 + amount;
        // (A hair over, so 10 × 0.1 makes 1.)
        let whole = (total + 1e-4).floor().max(0.0);
        self.partial[k].1 = (total - whole).max(0.0);
        self.add(item, whole as u32);
        whole as u32
    }

    pub fn can_craft(&self, recipe: &Recipe) -> bool {
        recipe.needs.iter().all(|&(item, n)| self.count(item) >= n)
    }

    /// The recipes there's enough for, in `RECIPES` order.
    pub fn craftable(&self) -> impl Iterator<Item = &'static Recipe> + '_ {
        RECIPES.iter().filter(|r| self.can_craft(r))
    }

    /// Use up a recipe's materials for what it makes (all or nothing).
    pub fn craft(&mut self, recipe: &Recipe) -> bool {
        if !self.can_craft(recipe) {
            return false;
        }
        for &(item, n) in recipe.needs {
            self.take(item, n);
        }
        self.add(recipe.makes, recipe.count);
        true
    }

    /// The item in hand (`None`: bare fists).
    pub fn held(&self) -> Option<Item> {
        self.hotbar[self.selected.min(HOTBAR - 1)]
    }

    /// The weapon in hand: fists unless a weapon is selected.
    pub fn weapon(&self) -> WeaponKind {
        self.held().and_then(Item::weapon).unwrap_or(WeaponKind::Fists)
    }

    /// What the weapon in hand is made of.
    pub fn grade(&self) -> Grade {
        self.held().map_or(Grade::Steel, Item::grade)
    }
}

/// `by` just got `amount` of `item` (for pickup notices).
#[derive(Message, Clone, Copy, Debug)]
pub struct Gathered {
    pub by: Entity,
    pub item: Item,
    pub amount: u32,
}

pub struct InventoryPlugin;

impl Plugin for InventoryPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Gathered>()
            .add_message::<Broken>()
            .add_systems(Update, gather.after(crate::debris::DebrisSet))
            .add_systems(PostUpdate, loot.after(DamageSet).before(crate::human::fall_apart));
    }
}

/// What its owner broke off the world goes into the owner's inventory.
pub fn gather(mut broken: MessageReader<Broken>, mut owners: Query<&mut Inventory>, mut gathered: MessageWriter<Gathered>) {
    for b in broken.read() {
        let Ok(mut inv) = owners.get_mut(b.by) else { continue };
        let mut got: Vec<(Item, f32)> = Vec::new();
        for &(m, n) in &b.materials {
            let Some(item) = Item::from_material(m) else { continue };
            let amount = n as f32 * mat::yield_of(m);
            match got.iter_mut().find(|(i, _)| *i == item) {
                Some((_, have)) => *have += amount,
                None => got.push((item, amount)),
            }
        }
        for (item, amount) in got {
            let amount = inv.add_partial(item, amount);
            if amount > 0 {
                gathered.write(Gathered { by: b.by, item, amount });
            }
        }
    }
}

/// Beat an armed human and its weapon is yours.
fn loot(mut died: MessageReader<Died>, fallen: Query<&Armed>, mut owners: Query<&mut Inventory>, mut gathered: MessageWriter<Gathered>) {
    for d in died.read() {
        let (Some(by), Ok(armed)) = (d.hit.by, fallen.get(d.entity)) else { continue };
        let (Ok(mut inv), Some(item)) = (owners.get_mut(by), Item::from_weapon(armed.combat.weapon, armed.combat.grade)) else { continue };
        inv.add(item, 1);
        gathered.write(Gathered { by, item, amount: 1 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaking_trees_dirt_and_stone_yields_their_items() {
        assert_eq!(Item::from_material(mat::BARK), Some(Item::Wood));
        assert_eq!(Item::from_material(mat::PALM_BARK), Some(Item::Wood));
        assert_eq!(Item::from_material(mat::LEAVES[2]), Some(Item::Leaves));
        assert_eq!(Item::from_material(mat::NEEDLES), Some(Item::Leaves));
        assert_eq!(Item::from_material(mat::SOIL), Some(Item::Dirt));
        assert_eq!(Item::from_material(mat::CUT_STONE[0]), Some(Item::Stone));
        assert_eq!(Item::from_material(crate::field::AIR), None);
        // What you build gives back what it's made of.
        for m in [mat::EARTH, mat::THATCH, mat::STONE, mat::SAND, mat::SNOW, mat::WOOD, mat::BRICK] {
            assert_eq!(Item::from_material(m).and_then(Item::builds), Some(m));
        }
    }

    #[test]
    fn a_built_block_gives_back_exactly_what_it_cost() {
        // (No gathering for free by building and breaking.) Stone builds
        // as cut stone.
        for item in [Item::Wood, Item::Leaves, Item::Dirt, Item::Stone, Item::Sand, Item::Snow, Item::Brick] {
            let m = item.builds().unwrap();
            let placed = if m == mat::STONE { mat::CUT_STONE[0] } else { m };
            assert_eq!(mat::yield_of(placed), mat::BUILT, "{}", item.name());
            assert_eq!(Item::from_material(placed), Some(item));
        }
        // The wild world gives at least as much.
        for m in [mat::SOIL, mat::STONE, mat::BARK, mat::SAND] {
            assert!(mat::yield_of(m) >= mat::BUILT);
        }
    }

    #[test]
    fn the_hotbar_holds_each_item_once_and_lets_go_when_it_runs_out() {
        let mut inv = Inventory::default();
        assert_eq!(inv.weapon(), WeaponKind::Fists);
        inv.assign(0, Some(Item::Sword));
        assert_eq!(inv.hotbar[0], None, "can't hold what you don't have");
        inv.add(Item::Sword, 1);
        inv.add(Item::Dirt, 30);
        inv.assign(0, Some(Item::Sword));
        inv.assign(1, Some(Item::Dirt));
        assert_eq!(inv.weapon(), WeaponKind::Sword);
        inv.assign(2, Some(Item::Sword));
        assert_eq!(inv.hotbar, [None, Some(Item::Dirt), Some(Item::Sword), None]);
        assert_eq!(inv.weapon(), WeaponKind::Fists, "slot 1 is empty now");
        inv.selected = 1;
        assert!(!inv.take(Item::Dirt, 31));
        assert!(inv.take(Item::Dirt, 30));
        assert_eq!(inv.count(Item::Dirt), 0);
        assert_eq!(inv.held(), None);
        assert_eq!(inv.items, vec![(Item::Sword, 1)]);
    }

    #[test]
    fn dense_stuff_yields_more_and_leaves_barely_anything() {
        let mut app = App::new();
        app.add_plugins(InventoryPlugin);
        app.world_mut().init_resource::<Messages<Died>>();
        let me = app.world_mut().spawn(Inventory::default()).id();
        let broke = |materials: Vec<(MaterialId, u32)>| Broken { by: me, materials };
        app.world_mut().write_message(broke(vec![(mat::LEAVES[0], 60), (mat::NEEDLES, 45), (mat::SOIL, 100), (mat::STONE, 100), (mat::CUT_STONE[1], 4)]));
        app.update();
        let inv = app.world().get::<Inventory>(me).unwrap();
        assert_eq!((inv.count(Item::Leaves), inv.count(Item::Dirt), inv.count(Item::Stone)), (2, 75, 81));
        // The rest of a leaf is kept for later: a hundred more leaf voxels
        // make two more.
        app.world_mut().write_message(broke(vec![(mat::FRONDS, 100)]));
        app.update();
        assert_eq!(app.world().get::<Inventory>(me).unwrap().count(Item::Leaves), 4);
    }

    #[test]
    fn only_what_you_have_enough_for_is_craftable() {
        let mut inv = Inventory::default();
        assert_eq!(inv.craftable().count(), 0);
        inv.add(Item::Wood, 30);
        inv.add(Item::Stone, 30);
        let can: Vec<Item> = inv.craftable().map(|r| r.makes).collect();
        assert_eq!(can, vec![Item::WoodenSword, Item::WoodenSpear, Item::Sword, Item::Spear]);
        let sword = RECIPES.iter().find(|r| r.makes == Item::Sword).unwrap();
        assert!(inv.craft(sword));
        assert_eq!((inv.count(Item::Sword), inv.count(Item::Stone), inv.count(Item::Wood)), (1, 6, 24));
        // Not enough stone for another, and a failed craft takes nothing.
        assert!(!inv.craft(sword));
        assert_eq!((inv.count(Item::Sword), inv.count(Item::Stone)), (1, 6));
        let can: Vec<Item> = inv.craftable().map(|r| r.makes).collect();
        assert_eq!(can, vec![Item::WoodenSword, Item::WoodenSpear], "spear needs 8 stone");
        // Every recipe makes something from materials only.
        for r in RECIPES {
            assert!(r.count > 0 && r.needs.iter().all(|(i, n)| i.builds().is_some() && *n > 0));
        }
    }

    #[test]
    fn a_punch_gathers_what_it_breaks_into_the_puncher_s_inventory() {
        use crate::combat::{Combat, Strikes, WieldInput};
        use crate::generate::Flat;
        use crate::mesher::MeshSettings;
        use crate::terrain::Terrain;

        let mut app = App::new();
        app.add_plugins(InventoryPlugin).add_message::<Broken>();
        app.world_mut().init_resource::<Messages<Died>>();
        let me = app.world_mut().spawn(Inventory::default()).id();
        let bystander = app.world_mut().spawn(Inventory::default()).id();

        // Punch straight down at flat soil just below.
        let palette = crate::palette::Palette::default();
        let mut terrain = Terrain::new(std::sync::Arc::new(Flat { height: -0.9 }), MeshSettings { voxel_size: 0.25, interpolation: 1.0 });
        for z in -1..=0 {
            for y in -1..=0 {
                for x in -1..=0 {
                    terrain.load_now(IVec3::new(x, y, z), &palette);
                }
            }
        }
        let view = GlobalTransform::from(Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)));
        let mut c = Combat::default();
        c.equip(WeaponKind::Fists);
        c.enabled = true;
        c.carve = 2.0;
        for frame in 0..80 {
            let (mut arrows, mut hits) = (Vec::new(), Vec::new());
            let mut world = Strikes { terrain: &mut terrain, targets: &[], owner: Some(me), hits: &mut hits, arrows: &mut arrows };
            c.step(WieldInput { lmb: frame < 40, ..default() }, 1.0 / 60.0, &view, &mut world);
        }
        assert_eq!(terrain.sculptor, None, "only while its owner's step runs");
        let broke: u32 = terrain.carved.iter().map(|d| d.samples.len() as u32).sum();
        assert!(broke > 0 && terrain.carved.iter().all(|d| d.by == Some(me)));

        let pieces: Vec<_> = std::mem::take(&mut terrain.carved);
        for b in crate::debris::broken(&pieces) {
            app.world_mut().write_message(b);
        }
        app.update();
        let inv = app.world().get::<Inventory>(me).unwrap();
        assert_eq!(inv.count(Item::Dirt), (broke as f32 * mat::yield_of(mat::SOIL)) as u32);
        assert!(app.world().get::<Inventory>(bystander).unwrap().items.is_empty());
    }

    #[test]
    fn beating_an_armed_fighter_takes_its_weapon() {
        use crate::combat::CombatHit;
        let mut app = App::new();
        app.add_plugins(InventoryPlugin).add_message::<Died>();
        let me = app.world_mut().spawn(Inventory::default()).id();
        let visual = app.world_mut().spawn_empty().id();
        let spearman = app.world_mut().spawn(Armed::new(WeaponKind::Spear, visual, 1)).id();
        let boxer = app.world_mut().spawn(Armed::new(WeaponKind::Fists, visual, 2)).id();
        let blow = |target, by| Died {
            entity: target,
            at: Vec3::ZERO,
            hit: CombatHit { target, dir: Vec3::X, point: Vec3::ZERO, from: Vec3::ZERO, damage: 1.0, crit: false, technique: false, by },
        };
        // Someone else's kill, a bare-handed fighter, then the spearman.
        app.world_mut().write_message(blow(spearman, None));
        app.world_mut().write_message(blow(boxer, Some(me)));
        app.update();
        assert!(app.world().get::<Inventory>(me).unwrap().items.is_empty());
        app.world_mut().write_message(blow(spearman, Some(me)));
        app.update();
        assert_eq!(app.world().get::<Inventory>(me).unwrap().items, vec![(Item::Spear, 1)]);
    }
}
