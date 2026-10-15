//! Who hunts whom, shared by every creature that picks its own prey
//! (slimes, wolves, bats):
//!
//! - **Wild** things go after the player (unless flying), the Core's mobs,
//!   and the Core itself (seated or loose).
//! - **The Core's mobs** go after wild things (anything else that fights:
//!   `Foe`s and humans) inside the Domain, and never the player.
//!
//! Each picks the nearest within its range. [`Hunting`] surveys the world
//! once a frame into a [`Hunt`] to ask.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::combat::{Foe, Hittable};
use crate::dungeon::{Core, Mob};
use crate::human::Human;
use crate::player::FirstPerson;
use crate::stats::Health;

/// Something worth going after.
#[derive(Clone, Copy, Debug)]
pub struct Quarry {
    pub entity: Entity,
    /// Where it stands (its feet).
    pub at: Vec3,
    /// One of the Core's mobs (wild things' prey) or a wild thing (mobs').
    pub mob: bool,
}

/// This frame's survey: who can be hunted, and where.
#[derive(Clone, Debug, Default)]
pub struct Hunt {
    pub quarry: Vec<Quarry>,
    /// The player (unless flying).
    pub player: Option<(Entity, Vec3)>,
    /// The Core, if it's seated or loose (where it sits).
    pub core: Option<(Entity, Vec3)>,
    /// The seated Core's Domain (center, radius).
    pub domain: Option<(Vec3, f32)>,
}

impl Hunt {
    /// The nearest prey within `range` of `here`, for a mob (`mob`) or a wild
    /// thing: (entity, where it stands).
    pub fn prey(&self, here: Vec3, mob: bool, range: f32) -> Option<(Entity, Vec3)> {
        let near = |q: &(Entity, Vec3)| q.1.distance(here) < range;
        let nearest = |a: &(Entity, Vec3), b: &(Entity, Vec3)| a.1.distance(here).total_cmp(&b.1.distance(here));
        if mob {
            let inside = |p: Vec3| self.domain.is_some_and(|(at, r)| at.distance(p) <= r + 1.0);
            self.quarry.iter().filter(|q| !q.mob && inside(q.at)).map(|q| (q.entity, q.at)).filter(near).min_by(nearest)
        } else {
            self.quarry.iter().filter(|q| q.mob).map(|q| (q.entity, q.at)).chain(self.player).chain(self.core).filter(near).min_by(nearest)
        }
    }

    /// Is `p` inside the seated Core's Domain?
    pub fn in_domain(&self, p: Vec3) -> bool {
        self.domain.is_some_and(|(at, r)| at.distance(p) <= r)
    }
}

/// Reads what a hunter needs to choose its prey (all through
/// `GlobalTransform`, so hunters can move their own `Transform`).
#[derive(SystemParam)]
pub struct Hunting<'w, 's> {
    players: Query<'w, 's, (Entity, &'static GlobalTransform, &'static FirstPerson)>,
    others: Query<'w, 's, (Entity, &'static GlobalTransform, Has<Mob>, Has<Foe>, Has<Human>), (With<Health>, With<Hittable>, Without<Core>)>,
    cores: Query<'w, 's, (Entity, &'static Core, &'static GlobalTransform)>,
}

impl Hunting<'_, '_> {
    pub fn survey(&self) -> Hunt {
        let quarry = self
            .others
            .iter()
            .filter(|(_, _, mob, foe, human)| *mob || *foe || *human)
            .map(|(entity, tf, mob, _, _)| Quarry { entity, at: tf.translation(), mob })
            .collect();
        let player = self.players.iter().next().filter(|(_, _, fp)| !fp.flying).map(|(e, tf, _)| (e, tf.translation()));
        let core = self.cores.iter().next();
        Hunt {
            quarry,
            player,
            core: core.filter(|(_, c, _)| c.seated || c.loose).map(|(e, c, _)| (e, c.seat)),
            domain: core.filter(|(_, c, _)| c.seated).map(|(_, c, tf)| (tf.translation(), c.domain())),
        }
    }
}
