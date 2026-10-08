//! Things that walk around on the terrain: shared movement for humans and
//! creatures. A `Creature` wanders between random spots near its home (or
//! heads for `chase` when its AI sets one), turns to face where it's going,
//! and keeps its feet on the ground by raycasting the terrain.

use bevy::prelude::*;

use crate::lowpoly::Rng;
use crate::palette::mat;
use crate::terrain::{Terrain, TerrainSet};

#[derive(Component)]
pub struct Creature {
    pub home: Vec3,
    pub wander_radius: f32,
    /// Top walking speed (m/s).
    pub speed: f32,
    /// Multiplier on speed this frame (a slime surges and pauses).
    pub pace: f32,
    /// Lasting multiplier on speed (DEX, see `stats`).
    pub agility: f32,
    /// Where it's walking to (picked by wandering).
    pub target: Option<Vec3>,
    /// Overrides wandering when set (e.g. chasing the player).
    pub chase: Option<Vec3>,
    /// Seconds left to stand around before picking a new target.
    pub pause: f32,
    /// Current horizontal velocity (animation reads it).
    pub velocity: Vec3,
    pub yaw: f32,
    /// Has it found the ground yet? Hidden until it has.
    pub grounded: bool,
    /// Knockback velocity from hits; decays quickly.
    pub knock: Vec3,
    /// Velocity is set by the creature's own locomotion (e.g. a slime's
    /// ooze cycle) instead of steering toward the goal.
    pub driven: bool,
    /// Keeps its heading while moving (a fighter's footwork: stepping
    /// sideways or back while facing its foe) instead of turning to face
    /// its velocity.
    pub strafing: bool,
    pub rng: Rng,
}

impl Creature {
    pub fn new(home: Vec3, wander_radius: f32, speed: f32, seed: u32) -> Self {
        let mut rng = Rng(seed.wrapping_mul(2_654_435_761) | 1);
        Self {
            home,
            wander_radius,
            speed,
            pace: 1.0,
            agility: 1.0,
            target: None,
            chase: None,
            pause: rng.range(0.0, 2.0),
            velocity: Vec3::ZERO,
            yaw: rng.range(0.0, std::f32::consts::TAU),
            grounded: false,
            driven: false,
            strafing: false,
            knock: Vec3::ZERO,
            rng,
        }
    }
}

/// Moves creatures; run locomotion that sets `Creature::velocity` before it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CreatureSet;

pub struct CreaturePlugin;

impl Plugin for CreaturePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, move_creatures.after(TerrainSet).in_set(CreatureSet));
    }
}

/// The first ground straight below `from`, looking through tree canopies.
fn ground_below(terrain: &Terrain, from: Vec3) -> Option<Vec3> {
    let mut at = from;
    for _ in 0..8 {
        let hit = terrain.raycast(at, Vec3::NEG_Y, 400.0 - (from.y - at.y))?;
        if !terrain.material_at(hit.point - hit.normal * 0.1).is_some_and(mat::is_tree) {
            return Some(hit.point);
        }
        // Into the tree; the ray finds the next surface below it.
        at = hit.point - Vec3::Y * 0.05;
    }
    None
}

/// How high a creature can step up in one stride (m).
const STEP: f32 = 0.6;

fn move_creatures(time: Res<Time>, terrain: Res<Terrain>, mut q: Query<(&mut Creature, &mut Transform, &mut Visibility)>) {
    let dt = time.delta_secs().min(0.05);
    for (mut c, mut tf, mut vis) in &mut q {
        if !c.grounded {
            // Drop onto the terrain once it has loaded under the home spot.
            let top = Vec3::new(tf.translation.x, tf.translation.y + 200.0, tf.translation.z);
            if let Some(ground) = ground_below(&terrain, top) {
                tf.translation = ground;
                c.grounded = true;
                *vis = Visibility::Inherited;
            }
            continue;
        }

        let goal = c.chase.or(c.target);
        let mut want = Vec3::ZERO;
        match goal {
            Some(g) => {
                let to = (g - tf.translation).with_y(0.0);
                if to.length() < 0.6 {
                    if c.chase.is_none() {
                        c.target = None;
                        c.pause = c.rng.range(1.0, 4.0);
                    }
                } else {
                    want = to.normalize() * c.speed * c.pace * c.agility;
                }
            }
            None => {
                c.pause -= dt;
                if c.pause <= 0.0 {
                    let a = c.rng.range(0.0, std::f32::consts::TAU);
                    let r = c.wander_radius * c.rng.f().sqrt();
                    c.target = Some(c.home + Vec3::new(a.cos() * r, 0.0, a.sin() * r));
                }
            }
        }
        if !c.driven {
            let blend = (6.0 * dt).min(1.0);
            c.velocity = c.velocity.lerp(want, blend);
        }

        // Step, then find the ground under the new spot.
        let next = tf.translation + (c.velocity + c.knock) * dt;
        c.knock *= (-5.0 * dt).exp();
        match terrain.raycast(next + Vec3::Y * (STEP + 0.5), Vec3::NEG_Y, STEP + 3.0) {
            Some(hit) if hit.point.y - tf.translation.y <= STEP => tf.translation = hit.point,
            // A wall or a drop we can't find footing for: give up on this goal.
            _ => {
                c.velocity = Vec3::ZERO;
                c.knock = Vec3::ZERO;
                c.target = None;
                c.pause = c.rng.range(0.5, 1.5);
            }
        }

        // Face the direction of travel (models face -Z).
        if c.velocity.length_squared() > 0.01 && !c.strafing {
            let want_yaw = (-c.velocity.x).atan2(-c.velocity.z);
            let diff = (want_yaw - c.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            c.yaw += diff * (8.0 * dt).min(1.0);
        }
        tf.rotation = Quat::from_rotation_y(c.yaw);
    }
}
