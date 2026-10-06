//! Directional melee, in the style of Mordhau / Chivalry, steered by an
//! on-screen **indicator**.
//!
//! - **Indicator.** A point inside a circle around the crosshair
//!   (`Combat::indicator`, unit circle, x right, y up). Mouse motion pushes it
//!   around: sideways motion slides it around the circle, pushing outward
//!   holds it at the rim, and getting from one side to the other means going
//!   around or through the middle; it never jumps. It drifts back to the
//!   center over time (`CENTER_TIME`), so standing still settles it there.
//! - **Attack.** LMB attacks according to where the indicator is:
//!   - outside `STAB_RADIUS`: a **slash** along its direction (or against it,
//!     see `SWING_FOLLOWS_MOUSE`): Windup (the blade draws back to the
//!     opposite side) → Release (it sweeps across the view) → Recover.
//!   - inside `STAB_RADIUS`: a **stab** straight forward: pull back → thrust
//!     out along the view → recover.
//! - **Hits.** During Release the blade is swept in sub-steps so a fast
//!   attack can't skip a target: `Hittable` creatures it passes through get a
//!   `CombatHit` message (once per attack); the first terrain it meets is
//!   carved (a sword mark along a slash, a puncture for a stab) and the blade
//!   bounces off.

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};

use crate::human::HumanAssets;
use crate::lowpoly::MeshBuilder;
use crate::player::{FirstPerson, FirstPersonCamera};
use crate::query::{Brush, Shape, segment_distance};
use crate::slash::{Slash, SlashKind};
use crate::terrain::{Terrain, TerrainSet};

/// true: a slash travels toward the indicator (indicator down → overhead
/// chop). false: Mordhau's convention, the attack comes FROM the
/// indicator's side (indicator down → rising underhand).
pub const SWING_FOLLOWS_MOUSE: bool = true;
/// Indicator travel (fraction of the circle's radius) per pixel of mouse motion.
pub const INDICATOR_GAIN: f32 = 1.0 / 70.0;
/// Time constant (s) of the indicator's drift back to the center: from the
/// rim it's inside the stab zone after ~1.5 s of holding still.
pub const CENTER_TIME: f32 = 1.2;
/// Indicator inside this radius (fraction of the circle) = stab.
pub const STAB_RADIUS: f32 = 0.3;
/// Blade length (m) and how much thickness counts as touching.
const BLADE: f32 = 1.05;
const EDGE: f32 = 0.06;
/// Slash arc (radians) either side of straight ahead.
const ARC_START: f32 = -1.95;
const ARC_END: f32 = 1.8;
/// Stab: how far the hand drives forward (camera space z, m).
const STAB_BACK: f32 = -0.22;
const STAB_OUT: f32 = -0.85;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwingState {
    Idle,
    Windup,
    Release,
    Recover,
}

impl SwingState {
    fn duration(self, kind: AttackKind) -> f32 {
        match (self, kind) {
            (SwingState::Idle, _) => f32::INFINITY,
            (SwingState::Windup, AttackKind::Slash) => 0.16,
            (SwingState::Release, AttackKind::Slash) => 0.24,
            (SwingState::Windup, AttackKind::Stab) => 0.14,
            (SwingState::Release, AttackKind::Stab) => 0.14,
            (SwingState::Recover, _) => 0.3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackKind {
    Slash,
    Stab,
}

#[derive(Resource)]
pub struct Combat {
    /// Sword out (the demo toggles this; build tools are off while it's on).
    pub enabled: bool,
    /// Where the indicator is, inside the unit circle (x right, y up).
    pub indicator: Vec2,
    pub state: SwingState,
    pub kind: AttackKind,
    /// Progress through the current state, 0..1.
    pub t: f32,
    /// The committed slash direction (screen space) of the current attack.
    pub swing: Vec2,
    /// How far the release got (slash: arc angle; stab: 0..1 of the thrust);
    /// Recover blends back from here.
    reached: f32,
    hit_terrain: bool,
    hit: Vec<Entity>,
}

impl Default for Combat {
    fn default() -> Self {
        Self {
            enabled: false,
            indicator: Vec2::ZERO,
            state: SwingState::Idle,
            kind: AttackKind::Stab,
            t: 0.0,
            swing: Vec2::NEG_Y,
            reached: 0.0,
            hit_terrain: false,
            hit: Vec::new(),
        }
    }
}

impl Combat {
    /// Attack according to an indicator position (unit circle): a stab
    /// inside `STAB_RADIUS`, otherwise a slash toward it. Ignored mid-attack.
    /// LMB calls this with the live indicator; AI can call it directly.
    pub fn attack(&mut self, indicator: Vec2) -> bool {
        if !self.enabled || self.state != SwingState::Idle {
            return false;
        }
        if indicator.length() < STAB_RADIUS {
            self.kind = AttackKind::Stab;
        } else {
            self.kind = AttackKind::Slash;
            let dir = indicator.normalize();
            self.swing = if SWING_FOLLOWS_MOUSE { dir } else { -dir };
        }
        self.state = SwingState::Windup;
        self.t = 0.0;
        self.hit.clear();
        self.hit_terrain = false;
        true
    }

    /// What an attack right now would be.
    pub fn next_attack(&self) -> AttackKind {
        if self.indicator.length() < STAB_RADIUS { AttackKind::Stab } else { AttackKind::Slash }
    }
}

/// Something an attack can hit: an upright capsule from its feet.
#[derive(Component, Clone, Copy)]
pub struct Hittable {
    pub radius: f32,
    pub height: f32,
}

/// An attack connected with `target`: the blade was moving in world
/// direction `dir`, struck at `point`, wielded by someone standing at `from`.
#[derive(Message, Clone, Copy, Debug)]
pub struct CombatHit {
    pub target: Entity,
    pub dir: Vec3,
    pub point: Vec3,
    pub from: Vec3,
}

impl CombatHit {
    /// Horizontal knockback direction: away from the attacker, plus the
    /// sideways part of the swing (a slash carries the target along with it;
    /// an overhead chop, whose blade moves back toward the attacker, doesn't
    /// pull the target in).
    pub fn push_dir(&self) -> Vec3 {
        let away = (self.point - self.from).with_y(0.0).normalize_or_zero();
        let swing = self.dir.with_y(0.0);
        let sideways = swing - away * swing.dot(away);
        (away + sideways).normalize_or(away)
    }
}

/// The first-person sword (child of the camera).
#[derive(Component)]
struct SwordView;

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Combat>()
            .add_message::<CombatHit>()
            .add_systems(Update, (attach_sword, move_indicator, start_attack, swing).chain().after(TerrainSet));
    }
}

fn locked(cursors: &Query<&CursorOptions>) -> bool {
    cursors.iter().any(|c| c.grab_mode != CursorGrabMode::None)
}

fn attach_sword(
    mut commands: Commands,
    cams: Query<Entity, Added<FirstPersonCamera>>,
    assets: Res<HumanAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for cam in &cams {
        // Built along +Y from the hand: grip, crossguard, blade, pommel.
        let mut b = MeshBuilder::new();
        let leather = Color::srgb(0.32, 0.20, 0.12);
        let iron = Color::srgb(0.42, 0.42, 0.45);
        let steel = Color::srgb(0.80, 0.82, 0.86);
        b.prism(Vec3::Y * -0.06, Vec3::Y * 0.1, 0.017, 0.017, 6, 1.0, leather);
        b.blob(Vec3::Y * -0.08, Vec3::splat(0.025), 0.05, 5, iron, |_| true);
        b.cuboid(Vec3::Y * 0.11, Vec3::new(0.085, 0.013, 0.02), iron);
        b.prism(Vec3::Y * 0.12, Vec3::Y * (0.12 + BLADE * 0.86), 0.026, 0.004, 4, 0.22, steel);
        let sword = commands
            .spawn((SwordView, Mesh3d(meshes.add(b.build())), MeshMaterial3d(assets.material.clone()), Transform::default(), Visibility::Hidden, NotShadowCaster))
            .id();
        commands.entity(cam).add_child(sword);
    }
}

/// Mouse motion pushes the indicator around its circle; it drifts back to
/// the center over time.
fn move_indicator(time: Res<Time>, motion: Res<AccumulatedMouseMotion>, cursors: Query<&CursorOptions>, mut combat: ResMut<Combat>) {
    let mut p = combat.indicator * (-time.delta_secs() / CENTER_TIME).exp();
    if locked(&cursors) {
        // Screen y grows downward; the indicator's y is up.
        p += Vec2::new(motion.delta.x, -motion.delta.y) * INDICATOR_GAIN;
    }
    combat.indicator = p.clamp_length_max(1.0);
}

fn start_attack(mouse: Res<ButtonInput<MouseButton>>, cursors: Query<&CursorOptions>, mut combat: ResMut<Combat>) {
    if locked(&cursors) && mouse.just_pressed(MouseButton::Left) {
        let at = combat.indicator;
        combat.attack(at);
    }
}

/// Hand position and blade direction (camera space) at arc angle `a` for a
/// slash along screen direction `d`: the blade sweeps in the plane spanned
/// by "straight ahead" and `d`.
fn arc_pose(d: Vec2, a: f32) -> (Vec3, Vec3) {
    let d3 = Vec3::new(d.x, d.y, 0.0);
    let fwd = Vec3::NEG_Z;
    let blade = (fwd * a.cos() + d3 * a.sin()).normalize();
    let hand = Vec3::new(0.05, -0.2, -0.45) + d3 * 0.18 * a.sin() + fwd * 0.08 * a.cos();
    (hand, blade)
}

/// Stab pose at thrust progress `p` (0 = drawn back, 1 = fully extended):
/// the blade points at the crosshair, the hand drives forward and in.
fn stab_pose(p: f32) -> (Vec3, Vec3) {
    let hand = Vec3::new(0.12 * (1.0 - p) + 0.03, -0.17 + 0.05 * p, STAB_BACK + (STAB_OUT - STAB_BACK) * p);
    let aim = Vec3::new(0.0, -0.02, -3.0);
    (hand, (aim - hand).normalize())
}

/// How far the guard cocks the blade to the side opposite the indicator
/// (arc angle; the windup goes all the way to `ARC_START`). Kept short of
/// that so the cocked blade stays in view.
const GUARD_ANGLE: f32 = -0.95;

/// Guard pose: wound up opposite the indicator, ready to slash toward it
/// (indicator up → blade down; top-right → bottom-left). Near the center it
/// eases into the stab-ready pose, so passing through the middle never flips.
fn guard_pose(indicator: Vec2) -> (Vec3, Vec3) {
    let reach = indicator.length();
    let dir = indicator.normalize_or(Vec2::NEG_Y);
    let d = if SWING_FOLLOWS_MOUSE { dir } else { -dir };
    let w = ((reach - STAB_RADIUS * 0.5) / (1.0 - STAB_RADIUS * 0.5)).clamp(0.0, 1.0);
    // Hilt raised toward the indicator's side, blade cocked the other way
    // (a hanging guard when the blade points down), so it stays in view.
    let (_, blade) = arc_pose(d, GUARD_ANGLE);
    let hand = Vec3::new(0.06, -0.15, -0.5) + Vec3::new(d.x, d.y, 0.0) * 0.14;
    blend(stab_pose(0.0), (hand, blade), ease(w))
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn blend(a: (Vec3, Vec3), b: (Vec3, Vec3), t: f32) -> (Vec3, Vec3) {
    (a.0.lerp(b.0, t), a.1.lerp(b.1, t).normalize())
}

#[allow(clippy::too_many_arguments)]
fn swing(
    time: Res<Time>,
    mut combat: ResMut<Combat>,
    mut terrain: ResMut<Terrain>,
    mut swords: Query<(&mut Transform, &mut Visibility), With<SwordView>>,
    cams: Query<&GlobalTransform, With<FirstPersonCamera>>,
    targets: Query<(Entity, &GlobalTransform, &Hittable), Without<FirstPerson>>,
    mut hits: MessageWriter<CombatHit>,
) {
    let Ok((mut sword_tf, mut vis)) = swords.single_mut() else { return };
    *vis = if combat.enabled { Visibility::Inherited } else { Visibility::Hidden };
    let Ok(cam) = cams.single() else { return };
    if !combat.enabled {
        combat.state = SwingState::Idle;
        return;
    }

    let dt = time.delta_secs().min(0.05);
    let kind = combat.kind;
    let t_prev = combat.t;
    combat.t += dt / combat.state.duration(kind);
    let d = combat.swing;
    let guard = guard_pose(combat.indicator);
    let angle = |t: f32| ARC_START + (ARC_END - ARC_START) * ease(t);
    // The pose at release progress `r` (slash: arc angle; stab: thrust 0..1).
    let release_pose = |r: f32| match kind {
        AttackKind::Slash => arc_pose(d, r),
        AttackKind::Stab => stab_pose(r),
    };

    let pose = match combat.state {
        SwingState::Idle => guard,
        SwingState::Windup => blend(guard, release_pose(if kind == AttackKind::Slash { ARC_START } else { 0.0 }), ease(combat.t)),
        SwingState::Release => {
            let progress = |t: f32| match kind {
                AttackKind::Slash => angle(t),
                // A thrust accelerates out (ease-in), it doesn't drift.
                AttackKind::Stab => t.clamp(0.0, 1.0).powf(1.6),
            };
            let (r0, r1) = (progress(t_prev), progress(combat.t.min(1.0)));
            combat.reached = r1;
            // Sweep the blade from last frame's pose to this one in sub-steps.
            for k in 1..=4 {
                let r = r0 + (r1 - r0) * k as f32 / 4.0;
                let (hand, blade) = release_pose(r);
                let hand_w = cam.transform_point(hand);
                let blade_w = cam.rotation() * blade;
                let tip_w = hand_w + blade_w * BLADE;
                // Which way the blade is moving.
                let motion_w = match kind {
                    AttackKind::Slash => (cam.rotation() * (Vec3::NEG_Z * -r.sin() + Vec3::new(d.x, d.y, 0.0) * r.cos())).normalize_or_zero(),
                    AttackKind::Stab => blade_w,
                };

                for (e, tf, h) in &targets {
                    if combat.hit.contains(&e) {
                        continue;
                    }
                    let feet = tf.translation();
                    let (lo, hi) = (feet + Vec3::Y * h.radius, feet + Vec3::Y * (h.height - h.radius).max(h.radius));
                    let (dist, point) = segment_distance(hand_w, tip_w, lo, hi);
                    if dist < h.radius + EDGE {
                        combat.hit.push(e);
                        hits.write(CombatHit { target: e, dir: motion_w, point, from: cam.translation() });
                    }
                }
                if !combat.hit_terrain {
                    if let Some(hit) = terrain.raycast(hand_w, blade_w, BLADE) {
                        // Bite into the terrain, then bounce off.
                        let mark = match kind {
                            AttackKind::Slash => Shape::Slash(Slash::new(SlashKind::Sword, hit.point, hit.normal, motion_w, 0.55)),
                            AttackKind::Stab => Shape::Sphere { center: hit.point - hit.normal * 0.05, radius: 0.2 },
                        };
                        terrain.sculpt(mark, Brush::Remove);
                        combat.hit_terrain = true;
                        combat.reached = r;
                        combat.state = SwingState::Recover;
                        combat.t = 0.0;
                        break;
                    }
                }
            }
            release_pose(combat.reached)
        }
        SwingState::Recover => blend(release_pose(combat.reached), guard, ease(combat.t)),
    };

    if combat.t >= 1.0 {
        combat.t = 0.0;
        combat.state = match combat.state {
            SwingState::Windup => SwingState::Release,
            SwingState::Release => SwingState::Recover,
            _ => SwingState::Idle,
        };
    }

    let (hand, blade) = pose;
    sword_tf.translation = hand;
    // Blade along the pose direction, its flat facing the swing plane.
    let flat = if combat.state == SwingState::Idle { combat.indicator.normalize_or(Vec2::NEG_Y) } else { d };
    let side = match (combat.state, kind) {
        (SwingState::Idle, _) | (_, AttackKind::Slash) => Vec3::new(flat.x, flat.y, 0.0).cross(Vec3::NEG_Z),
        (_, AttackKind::Stab) => Vec3::X,
    };
    let x = side.reject_from(blade).normalize_or(blade.any_orthonormal_vector());
    sword_tf.rotation = Quat::from_mat3(&Mat3::from_cols(x, blade, x.cross(blade)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(dir: Vec3) -> CombatHit {
        CombatHit { target: Entity::PLACEHOLDER, dir, point: Vec3::new(0.0, 0.5, -2.0), from: Vec3::new(0.0, 1.6, 0.0) }
    }

    #[test]
    fn knockback_never_pulls_the_target_toward_the_attacker() {
        // Overhead chop: the blade moves down and back toward the attacker.
        let chop = hit(Vec3::new(0.0, -0.7, 0.7).normalize());
        assert!(chop.push_dir().z < -0.9, "chop should push away (-z), got {}", chop.push_dir());
        // Left-to-right slash: away, and carried to the right.
        let slash = hit(Vec3::X);
        let p = slash.push_dir();
        assert!(p.z < 0.0 && p.x > 0.5, "slash should push away and right, got {p}");
    }

    #[test]
    fn indicator_picks_stab_or_slash() {
        let mut c = Combat { enabled: true, ..default() };
        assert!(c.attack(Vec2::new(0.1, 0.05)));
        assert_eq!(c.kind, AttackKind::Stab);
        let mut c = Combat { enabled: true, ..default() };
        assert!(c.attack(Vec2::new(0.0, -0.8)));
        assert_eq!(c.kind, AttackKind::Slash);
        assert!(c.swing.y < -0.99);
    }

    #[test]
    fn indicator_settles_into_the_stab_zone_when_still() {
        // From the rim, holding still for 1.5 s lands inside the stab zone.
        let at = (-1.5 / CENTER_TIME).exp();
        assert!(at < STAB_RADIUS, "after 1.5 s the indicator is at {at:.2}");
    }

    #[test]
    fn guard_is_wound_up_opposite_the_indicator() {
        // Indicator up: the blade points down (the slash will go up). Top-right: blade bottom-left.
        for ind in [Vec2::Y, Vec2::new(0.7, 0.7)] {
            let (_, blade) = guard_pose(ind);
            let screen = Vec2::new(blade.x, blade.y).normalize();
            let want = if SWING_FOLLOWS_MOUSE { -ind.normalize() } else { ind.normalize() };
            assert!(screen.dot(want) > 0.95, "indicator {ind}: blade points {screen} on screen");
            assert!(blade.z < -0.2, "blade should still point into the view, got {blade}");
        }
        // Centered: stab-ready, pointing at the crosshair.
        let (_, blade) = guard_pose(Vec2::ZERO);
        assert!(blade.z < -0.95);
    }
}
