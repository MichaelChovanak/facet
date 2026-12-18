//! facet: a marching-cubes terrain engine for low-poly first-person games.
//!
//! Data flows one way:
//!
//! ```text
//!   Generator ──► density field (Terrain.chunks) ──► mesher ──► chunk meshes
//!                      ▲                                   └──► collision triangles
//!   sculpt / Brush ────┘                                          ▲
//!   FirstPerson controller ── capsule vs triangles ───────────────┘
//! ```
//!
//! - `field`      chunked i8 density + material samples (the source of truth)
//! - `generate`   pure functions (seed, chunk) → samples
//! - `mesher`     marching cubes → flat-shaded, per-face-colored triangles
//! - `terrain`    the `Terrain` resource + streaming/meshing on worker threads
//! - `query`      sculpting, raycasts, capsule collision
//! - `slash`      sword / claw marks carved into struck surfaces
//! - `player`     kinematic first-person controller
//! - `atmosphere` sun, sky, fog tuned for the low-poly look
//! - `palette`    material colors
//! - `creature`   shared movement for things that walk the terrain
//! - `human`      procedural low-poly humans + walk cycle
//! - `hunt`       who hunts whom (wild things vs the Core's mobs)
//! - `slime`      slime enemy, re-meshed live with marching cubes
//! - `beast`      wolves and bats
//! - `goblin`     goblins: small green humans with clubs, after the Core
//! - `lowpoly`    faceted mesh-building toolkit
//! - `combat`     sword / spear / bow steered by a mouse-driven hand (from ABYSS)
//! - `armed`      humans wielding the same weapons, driven by a small brain
//! - `bestiary`   monster levels: each breed's stats at level 1 and how they grow
//! - `trees`      procedural trees grown into the density field (`Forest` generator)
//! - `debris`     loose pieces of the world (felled treetops) burst into particles
//! - `flash`      struck bodies flash white
//! - `impact`     hitstop and screen shake when blows land
//! - `stats`      STR / DEX / VIT and health
//! - `inventory`  materials gathered from what you break, weapons, hotbar
//! - `equipment`  armour and charms worn: armour soaks blows, gear adds stats
//! - `dungeon`    the dungeon Core: carried or seated, its Domain, absorbing deaths, mobs
//! - `raid`       heroes come to steal the Core
//! - `waves`      the horde: ever more wild things, and special waves
//! - `survivors`  the survivors game: you alone against the horde, levelling up as you go
//! - `profile`    wall-clock scopes for benchmarks
//! - `settlement` opt-in social simulation: residents, beliefs, council, budgeted reasoning

pub mod armed;
pub mod atmosphere;
pub mod bestiary;
pub mod beast;
pub mod combat;
pub mod creature;
pub mod debris;
pub mod dungeon;
pub mod equipment;
pub mod field;
pub mod flash;
pub mod generate;
pub mod goblin;
pub mod human;
pub mod impact;
pub mod hunt;
pub mod inventory;
pub mod living;
pub mod lowpoly;
pub mod mesher;
pub mod model;
pub mod profile;
pub mod palette;
pub mod player;
pub mod query;
pub mod raid;
pub mod settlement;
pub mod slash;
pub mod slime;
pub mod stats;
pub mod survivors;
mod tables;
pub mod terrain;
pub mod trees;
pub mod waves;

use std::sync::Arc;

use bevy::prelude::*;

pub use atmosphere::Atmosphere;
pub use generate::Generator;
pub use mesher::MeshSettings;
pub use palette::{Palette, mat};
pub use player::{FirstPerson, FirstPersonCamera};
pub use query::{Brush, RayHit, Shape};
pub use slash::{Slash, SlashKind};
pub use terrain::{StreamAnchor, Terrain, TerrainConfig, TerrainSet};
pub use trees::{Forest, TreeConfig};

/// Which game runs on the engine. The engine plugins (terrain, player,
/// creatures, combat, stats, inventory) are shared; the game decides what
/// else is added. Inserted as a resource, for the shared systems that
/// behave differently in one game (gathering is off in `Survivors`).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gameplay {
    /// The default: the dungeon Core, raids and the horde.
    #[default]
    DungeonCore,
    /// The settlement experiment: no Core, raids or waves (add
    /// `settlement::SettlementPlugin` yourself). Terrain edits are locked
    /// (`Terrain::locked`) until settlement saves can hold them.
    Settlement,
    /// Survivors: no Core; the horde comes for you, nonstop, and you level
    /// up from what you kill (`survivors`). Nothing is gathered from the
    /// world (building and crafting are idle, not gone).
    Survivors,
    /// The living ecosystem's observer world (`living`): no Core, raids or
    /// waves; add `living::LivingPlugin` yourself.
    Living,
}

impl Gameplay {
    /// Breaking the world fills your inventory (not in `Survivors`).
    pub fn gathers(self) -> bool {
        self != Gameplay::Survivors
    }
}

/// Run condition: this game gathers (true if no `Gameplay` was inserted).
pub fn gathering(g: Option<Res<Gameplay>>) -> bool {
    g.is_none_or(|g| g.gathers())
}

/// Everything: terrain streaming, the first-person controller and atmosphere.
pub struct FacetPlugin {
    pub generator: Arc<dyn Generator>,
    pub settings: MeshSettings,
    pub config: TerrainConfig,
    pub gameplay: Gameplay,
}

impl FacetPlugin {
    pub fn new(generator: impl Generator) -> Self {
        Self {
            generator: Arc::new(generator),
            settings: MeshSettings { voxel_size: 0.25, interpolation: 1.0 },
            config: TerrainConfig::default(),
            gameplay: Gameplay::default(),
        }
    }
}

impl Plugin for FacetPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            terrain::TerrainPlugin {
                generator: self.generator.clone(),
                settings: self.settings,
                config: self.config.clone(),
            },
            player::FirstPersonPlugin,
            atmosphere::AtmospherePlugin,
            creature::CreaturePlugin,
            human::HumanPlugin,
            slime::SlimePlugin,
            beast::BeastPlugin,
            goblin::GoblinPlugin,
            combat::CombatPlugin,
            debris::DebrisPlugin,
            stats::StatsPlugin,
            inventory::InventoryPlugin,
        ))
        .add_plugins((flash::FlashPlugin, impact::ImpactPlugin, model::ModelPlugin, bestiary::BestiaryPlugin))
        .insert_resource(self.gameplay);
        match self.gameplay {
            Gameplay::DungeonCore => {
                app.add_plugins((dungeon::DungeonPlugin, raid::RaidPlugin, waves::WavesPlugin));
            }
            Gameplay::Settlement => {
                app.add_systems(Startup, |mut terrain: ResMut<Terrain>| terrain.locked = true);
            }
            Gameplay::Survivors => {
                app.add_plugins((raid::RaidPlugin, waves::WavesPlugin, survivors::SurvivorsPlugin));
            }
            Gameplay::Living => {}
        }
    }
}
