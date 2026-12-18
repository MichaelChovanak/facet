//! Kinematic first-person controller: a capsule that walks on the terrain's
//! render triangles. The player entity's Transform is the FEET position and
//! carries the yaw; the `FirstPersonCamera` child carries the pitch.
//!
//! **Dodge roll** (Left Alt, or a mouse side button; `Moves::dodge`): on the
//! ground, a quick burst along the way you're moving (straight back if you
//! aren't), [`ROLL_TIME`] long, fastest at the start, with the camera
//! dipping through it. For its first [`ROLL_IFRAMES`] s nothing can hurt
//! you (`Health::immune`) or knock you about. You can roll again
//! [`ROLL_COOLDOWN`] s after one ends. DEX makes it faster, so it goes
//! further.
//!
//! The player moves on [`own_dt`]: game time, but not slowed by a hitstop
//! (`impact`), so the world catches on a blow while you keep moving.

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};

use crate::query::Contact;
use crate::terrain::{StreamAnchor, Terrain, TerrainSet};

#[derive(Component)]
#[require(StreamAnchor, Transform, Visibility)]
pub struct FirstPerson {
    pub yaw: f32,
    pub pitch: f32,
    pub velocity: Vec3,
    pub grounded: bool,
    /// Noclip flight.
    pub flying: bool,
    /// Waiting for terrain under the spawn point before dropping in.
    pub placed: bool,
    /// Legs tucked (in the air) / crouching (on the ground): shorter capsule.
    pub crouched: bool,
    /// Multiplier on mouse-look sensitivity (combat drops it while a weapon
    /// is engaged, so mouse travel goes into the hand instead of the view).
    pub look_scale: f32,
    /// Camera height above the feet as shown: eases toward `eye_height()` so
    /// crouching and standing glide instead of snapping.
    pub view_eye: f32,
    /// Camera pulled back over the shoulder (V toggles) to see the body.
    pub third_person: bool,
    /// Left alone: no look or movement input (the camera is elsewhere, e.g.
    /// the Core's overseer view). It still falls and gets knocked about.
    pub idle: bool,
    /// Multipliers on movement speed and jump takeoff (DEX, see `stats`).
    pub speed_scale: f32,
    pub jump_scale: f32,
    /// Movement from code instead of the keyboard (a bot, an agent, a
    /// scripted test): while set, the keys are ignored. `yaw` is the
    /// driver's to set too. The body's counterpart of `Combat::script`.
    pub script: Option<Moves>,
    pub tuning: Tuning,
    /// The dodge roll under way, if any, and when the next may start.
    pub roll: Roll,
}

/// A dodge roll: see the module docs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Roll {
    /// Seconds of the roll still to go (0: not rolling).
    pub left: f32,
    /// Which way (world, horizontal, unit).
    pub dir: Vec3,
    /// Seconds until another roll may start.
    pub cooldown: f32,
    /// A roll started this step (for whoever grants its i-frames).
    pub started: bool,
}

impl Roll {
    pub fn rolling(&self) -> bool {
        self.left > 0.0
    }

    /// How far through the roll (0 at the start, 1 at the end).
    pub fn progress(&self) -> f32 {
        if self.rolling() { 1.0 - self.left / ROLL_TIME } else { 0.0 }
    }
}

/// How long a dodge roll lasts (s).
pub const ROLL_TIME: f32 = 0.38;
/// How long into a roll nothing can hurt you (s).
pub const ROLL_IFRAMES: f32 = 0.28;
/// Seconds after a roll ends before the next may start.
pub const ROLL_COOLDOWN: f32 = 0.35;
/// A roll's speed at the start (m/s, times DEX's speed); it eases to
/// [`ROLL_END_SPEED`] of that by the end.
pub const ROLL_SPEED: f32 = 14.0;
const ROLL_END_SPEED: f32 = 0.5;
/// How far the camera dips mid-roll (m).
const ROLL_DIP: f32 = 0.55;

#[derive(Clone)]
pub struct Tuning {
    pub radius: f32,
    pub height: f32,
    /// Capsule height while crouched / legs tucked.
    pub crouch_height: f32,
    /// Eye position below the top of the capsule.
    pub eye_below_top: f32,
    pub walk_speed: f32,
    pub sprint_speed: f32,
    pub crouch_speed: f32,
    pub fly_speed: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    pub ground_accel: f32,
    pub air_accel: f32,
    /// Contacts with normal.y above this count as floor (no sliding).
    pub walkable: f32,
    pub mouse_sensitivity: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            radius: 0.35,
            height: 1.8,
            crouch_height: 1.1,
            eye_below_top: 0.15,
            walk_speed: 5.0,
            sprint_speed: 9.0,
            crouch_speed: 2.5,
            fly_speed: 25.0,
            // Clears ~1.3 m ledges; tucking the legs mid-air adds ~0.7 m more.
            jump_speed: 6.0,
            gravity: 20.0,
            ground_accel: 14.0,
            air_accel: 3.0,
            walkable: 0.6,
            mouse_sensitivity: 0.0022,
        }
    }
}

impl Default for FirstPerson {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
            velocity: Vec3::ZERO,
            grounded: false,
            flying: false,
            placed: false,
            crouched: false,
            look_scale: 1.0,
            view_eye: f32::NAN,
            third_person: false,
            idle: false,
            speed_scale: 1.0,
            jump_scale: 1.0,
            script: None,
            tuning: Tuning::default(),
            roll: Roll::default(),
        }
    }
}

impl FirstPerson {
    /// Current capsule height (shorter while crouched).
    pub fn height(&self) -> f32 {
        if self.crouched { self.tuning.crouch_height } else { self.tuning.height }
    }

    /// Eye height above the feet.
    pub fn eye_height(&self) -> f32 {
        self.height() - self.tuning.eye_below_top
    }

    /// Standing eye height (camera height when not crouched).
    pub fn standing_eye(&self) -> f32 {
        self.tuning.height - self.tuning.eye_below_top
    }

    /// The eye frame (world): where the player sees and wields from. The
    /// first-person camera sits here; `feet` is the player's transform.
    pub fn eye(&self, feet: &Transform) -> GlobalTransform {
        let eye = if self.view_eye.is_finite() { self.view_eye } else { self.eye_height() };
        GlobalTransform::from(Transform { translation: feet.translation + Vec3::Y * eye, rotation: Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0), scale: Vec3::ONE })
    }

    pub fn look_dir(&self) -> Vec3 {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0) * Vec3::NEG_Z
    }
}

#[derive(Component)]
pub struct FirstPersonCamera;

pub struct FirstPersonPlugin;

/// The player's look / movement systems.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlayerSet;

/// Third-person camera: behind and over the right shoulder (eye frame, m).
const THIRD_PERSON: Vec3 = Vec3::new(0.55, 0.15, 2.6);

impl Plugin for FirstPersonPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CursorFree>()
            .init_resource::<TextEntry>()
            .add_systems(PreUpdate, swallow_keys.after(bevy::input::InputSystems))
            .add_systems(
            Update,
            (grab_cursor, look, place_on_ground, toggle_fly, knocked_back, walk).chain().in_set(PlayerSet).after(TerrainSet),
        );
    }
}

/// A menu is open: clicks go to it instead of capturing the mouse.
#[derive(Resource, Default)]
pub struct CursorFree(pub bool);

/// A text field owns the keyboard: while set, no key press reaches the
/// game (`ButtonInput<KeyCode>` is emptied each frame, so walking, the
/// hotbar, flying and every other key binding stand still). The field
/// reads `KeyboardInput` messages itself.
#[derive(Resource, Default)]
pub struct TextEntry(pub bool);

fn swallow_keys(entry: Res<TextEntry>, mut keys: ResMut<ButtonInput<KeyCode>>) {
    if entry.0 {
        keys.reset_all();
    }
}

pub fn cursor_locked(cursors: &Query<&CursorOptions>) -> bool {
    cursors.iter().any(|c| c.grab_mode != CursorGrabMode::None)
}

/// Click to capture the mouse, Esc to release.
fn grab_cursor(mouse: Res<ButtonInput<MouseButton>>, keys: Res<ButtonInput<KeyCode>>, free: Res<CursorFree>, mut cursors: Query<&mut CursorOptions>) {
    for mut cursor in &mut cursors {
        if mouse.just_pressed(MouseButton::Left) && cursor.grab_mode == CursorGrabMode::None && !free.0 {
            cursor.grab_mode = CursorGrabMode::Locked;
            cursor.visible = false;
        }
        if keys.just_pressed(KeyCode::Escape) {
            cursor.grab_mode = CursorGrabMode::None;
            cursor.visible = true;
        }
    }
}

/// How fast the camera glides to a new crouch height (1/s).
const CROUCH_EASE: f32 = 12.0;

/// The player's step (s): the game's, but unslowed by hitstops (the
/// world's `Time<Virtual>` relative speed), so a blow that freezes the
/// world for a moment never stalls your own feet or head. Nothing while
/// the game is paused.
pub fn own_dt(time: &Time<Virtual>) -> f32 {
    if time.is_paused() { 0.0 } else { time.delta_secs() / time.relative_speed().max(1e-3) }
}

fn look(
    time: Res<Time<Virtual>>,
    motion: Res<AccumulatedMouseMotion>,
    cursors: Query<&CursorOptions>,
    mut players: Query<(&mut FirstPerson, &mut Transform, &Children)>,
    mut cams: Query<&mut Transform, (With<FirstPersonCamera>, Without<FirstPerson>)>,
) {
    let locked = cursor_locked(&cursors);
    for (mut fp, mut tf, children) in &mut players {
        // (Idle: the camera belongs to someone else.)
        if fp.idle {
            continue;
        }
        if locked {
            let k = fp.tuning.mouse_sensitivity * fp.look_scale;
            fp.yaw -= motion.delta.x * k;
            fp.pitch = (fp.pitch - motion.delta.y * k).clamp(-1.54, 1.54);
        }
        tf.rotation = Quat::from_rotation_y(fp.yaw);
        // (Mid-roll the head ducks: deepest halfway through.)
        let target = fp.eye_height() - ROLL_DIP * (fp.roll.progress() * std::f32::consts::PI).sin();
        fp.view_eye = if fp.view_eye.is_finite() {
            fp.view_eye + (target - fp.view_eye) * (1.0 - (-CROUCH_EASE * own_dt(&time)).exp())
        } else {
            target
        };
        for child in children.iter() {
            if let Ok(mut cam) = cams.get_mut(child) {
                cam.rotation = Quat::from_rotation_x(fp.pitch);
                cam.translation = Vec3::Y * fp.view_eye + if fp.third_person { cam.rotation * THIRD_PERSON } else { Vec3::ZERO };
            }
        }
    }
}

/// Bring a newly spawned (or respawning) player down onto the terrain.
/// Collision only exists at full detail, which follows the player, so while
/// the ground under them isn't ready they sink steadily toward it; once it
/// is, they're dropped onto the surface.
fn place_on_ground(time: Res<Time>, terrain: Res<Terrain>, mut players: Query<(&mut FirstPerson, &mut Transform)>) {
    for (mut fp, mut tf) in &mut players {
        if fp.placed {
            continue;
        }
        let top = Vec3::new(tf.translation.x, tf.translation.y + 64.0, tf.translation.z);
        let column = terrain.chunk_at(tf.translation);
        let ready = terrain.colliders.keys().any(|c| c.x == column.x && c.z == column.z);
        if ready
            && let Some(hit) = terrain.raycast(top, Vec3::NEG_Y, 200.0) {
                tf.translation = hit.point + Vec3::Y * 0.2;
                fp.placed = true;
                fp.velocity = Vec3::ZERO;
                continue;
            }
        tf.translation.y = (tf.translation.y - 40.0 * time.delta_secs()).max(-90.0);
    }
}

/// Blows (a slime's bite) knock the player back and off their feet a little.
fn knocked_back(mut hits: MessageReader<crate::combat::CombatHit>, mut players: Query<(&mut FirstPerson, Option<&crate::stats::Health>)>) {
    for hit in hits.read() {
        let Ok((mut fp, health)) = players.get_mut(hit.target) else { continue };
        // (Rolled clear: the blow never landed.)
        if fp.flying || health.is_some_and(|h| h.immune > 0.0) {
            continue;
        }
        fp.velocity += hit.push_dir() * 4.0 + Vec3::Y * 2.5;
        fp.grounded = false;
    }
}

fn toggle_fly(keys: Res<ButtonInput<KeyCode>>, mut players: Query<&mut FirstPerson>) {
    if keys.just_pressed(KeyCode::KeyV) {
        for mut fp in &mut players {
            fp.third_person = !fp.third_person;
        }
    }
    if keys.just_pressed(KeyCode::KeyF) {
        for mut fp in &mut players {
            fp.flying = !fp.flying;
            fp.velocity = Vec3::ZERO;
        }
    }
}

fn walk(
    time: Res<Time<Virtual>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    terrain: Res<Terrain>,
    mut players: Query<(&mut FirstPerson, &mut Transform, Option<&mut crate::stats::Health>)>,
    mut contacts: Local<Vec<Contact>>,
) {
    let dt = own_dt(&time).min(0.05);
    let axis = |pos: KeyCode, neg: KeyCode| keys.pressed(pos) as i32 as f32 - keys.pressed(neg) as i32 as f32;
    let input = Vec2::new(axis(KeyCode::KeyD, KeyCode::KeyA), axis(KeyCode::KeyW, KeyCode::KeyS));
    let sprint = keys.pressed(KeyCode::ShiftLeft);
    let dodge = keys.just_pressed(KeyCode::AltLeft) || mouse.just_pressed(MouseButton::Back) || mouse.just_pressed(MouseButton::Forward);

    for (mut fp, mut tf, health) in &mut players {
        if !fp.placed {
            continue;
        }
        let t = fp.tuning.clone();

        if fp.flying && !fp.idle {
            let look = fp.look_dir();
            let right = Quat::from_rotation_y(fp.yaw) * Vec3::X;
            let up = axis(KeyCode::Space, KeyCode::ControlLeft);
            let dir = (look * input.y + right * input.x + Vec3::Y * up).normalize_or_zero();
            tf.translation += dir * t.fly_speed * if sprint { 3.0 } else { 1.0 } * dt;
            continue;
        }

        let mut feet = tf.translation;
        let crouch = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
        let moves = if fp.idle { Moves::default() } else { fp.script.unwrap_or(Moves { input, jump: keys.just_pressed(KeyCode::Space), sprint, crouch, dodge }) };
        step_walking(&mut fp, &mut feet, moves, dt, &terrain, &mut contacts);
        tf.translation = feet;
        if fp.roll.started
            && let Some(mut h) = health {
                h.immune = h.immune.max(ROLL_IFRAMES);
            }

        // Fell out of the world (e.g. dug through the bottom): try again.
        if tf.translation.y < -500.0 {
            fp.placed = false;
            fp.velocity = Vec3::ZERO;
        }
    }
}

/// One frame's movement intent.
#[derive(Clone, Copy, Default)]
pub struct Moves {
    /// x = strafe right, y = forward.
    pub input: Vec2,
    /// Jump pressed this frame.
    pub jump: bool,
    pub sprint: bool,
    /// Crouch held: on the ground, crouch; in the air, tuck the legs up.
    pub crouch: bool,
    /// Dodge roll pressed this frame.
    pub dodge: bool,
}

/// One frame of walking physics (no input devices, no ECS: testable).
pub fn step_walking(fp: &mut FirstPerson, feet: &mut Vec3, moves: Moves, dt: f32, terrain: &Terrain, contacts: &mut Vec<Contact>) {
    let Moves { input, jump, sprint, crouch, dodge } = moves;
    let t = fp.tuning.clone();
    unstick(terrain, feet, fp);

    // Crouch / tuck. In the air the legs pull up (feet rise, head stays), which
    // is what lets a crouch-jump clear ledges higher than a plain jump.
    let tuck = t.height - t.crouch_height;
    if crouch && !fp.crouched {
        fp.crouched = true;
        if !fp.grounded {
            feet.y += tuck;
            // The head stays put while the legs pull up.
            fp.view_eye -= tuck;
        }
    } else if !crouch && fp.crouched {
        // Stand back up only if there's room: grow upward on the ground,
        // extend the legs downward in the air.
        let target = if fp.grounded { *feet } else { *feet - Vec3::Y * tuck };
        if capsule_fits(terrain, target, t.radius, t.height, contacts) {
            if !fp.grounded {
                fp.view_eye += tuck;
            }
            *feet = target;
            fp.crouched = false;
        }
    }
    // Horizontal: accelerate toward the wished velocity.
    let rot = Quat::from_rotation_y(fp.yaw);
    let wish_dir = (rot * Vec3::new(input.x, 0.0, -input.y)).normalize_or_zero();
    let speed = if fp.crouched && fp.grounded {
        t.crouch_speed
    } else if sprint {
        t.sprint_speed
    } else {
        t.walk_speed
    } * fp.speed_scale;
    let wish = wish_dir * speed;
    let accel = if fp.grounded { t.ground_accel } else { t.air_accel };
    let horiz = fp.velocity.xz().lerp(wish.xz(), (accel * dt).min(1.0));
    fp.velocity.x = horiz.x;
    fp.velocity.z = horiz.y;

    // Dodge roll: overrides walking while it lasts.
    let roll = &mut fp.roll;
    roll.started = false;
    roll.cooldown = (roll.cooldown - dt).max(0.0);
    if dodge && !roll.rolling() && roll.cooldown <= 0.0 && fp.grounded && !fp.crouched {
        // Along the way you're moving, else straight back.
        roll.dir = if wish_dir == Vec3::ZERO { rot * Vec3::Z } else { wish_dir };
        roll.left = ROLL_TIME;
        roll.started = true;
    }
    let rolling = roll.rolling();
    if rolling {
        let t_in = 1.0 - roll.left / ROLL_TIME;
        let v = roll.dir * ROLL_SPEED * fp.speed_scale * (1.0 + (ROLL_END_SPEED - 1.0) * t_in);
        fp.velocity.x = v.x;
        fp.velocity.z = v.z;
        let roll = &mut fp.roll;
        roll.left = (roll.left - dt).max(0.0);
        if !roll.rolling() {
            roll.cooldown = ROLL_COOLDOWN;
        }
    }

    // Vertical.
    if fp.grounded && jump && !rolling {
        fp.velocity.y = t.jump_speed * fp.jump_scale;
        fp.grounded = false;
    }
    fp.velocity.y -= t.gravity * dt;

    // Move in substeps no longer than half the radius, so we can't tunnel.
    let was_grounded = fp.grounded;
    fp.grounded = false;
    let travel = fp.velocity * dt;
    let steps = (travel.length() / (t.radius * 0.5)).ceil().max(1.0) as usize;
    for _ in 0..steps {
        *feet += fp.velocity * dt / steps as f32;
        resolve(terrain, feet, fp, contacts);
    }

    // Stick to the ground when walking down slopes instead of hopping off.
    if was_grounded && !fp.grounded && fp.velocity.y <= 0.0 {
        let saved = *feet;
        feet.y -= 0.4;
        resolve(terrain, feet, fp, contacts);
        if !fp.grounded {
            *feet = saved;
        }
    }
}

/// Triangle collision only pushes outward from surfaces the capsule touches
/// from the front. If an edit buries the capsule's core inside solid ground,
/// nothing would push back (and the player falls through), so lift them to
/// the first spot above where their whole body fits.
fn unstick(terrain: &Terrain, feet: &mut Vec3, fp: &mut FirstPerson) {
    let (r, h) = (fp.tuning.radius, fp.height());
    let buried = |f: Vec3| terrain.density(f + Vec3::Y * r) > 0.0 || terrain.density(f + Vec3::Y * (h - r)) > 0.0;
    if !buried(*feet) {
        return;
    }
    let step = terrain.voxel_size() * 0.25;
    let mut probe = *feet;
    for _ in 0..(16.0 / step) as usize {
        probe.y += step;
        if !buried(probe) {
            *feet = probe;
            fp.velocity.y = fp.velocity.y.max(0.0);
            return;
        }
    }
}

/// Would a capsule of this height stand at `feet` without touching terrain?
fn capsule_fits(terrain: &Terrain, feet: Vec3, radius: f32, height: f32, contacts: &mut Vec<Contact>) -> bool {
    terrain.capsule_contacts(feet + Vec3::Y * radius, feet + Vec3::Y * (height - radius), radius, contacts);
    contacts.iter().all(|c| c.depth < 0.02)
}

/// Push the capsule out of the terrain, deepest contact first.
fn resolve(terrain: &Terrain, feet: &mut Vec3, fp: &mut FirstPerson, contacts: &mut Vec<Contact>) {
    let t = &fp.tuning;
    let (r, h, walkable) = (t.radius, fp.height(), t.walkable);
    for _ in 0..6 {
        let a = *feet + Vec3::Y * r;
        let b = *feet + Vec3::Y * (h - r);
        terrain.capsule_contacts(a, b, r, contacts);
        let Some(c) = contacts.iter().max_by(|x, y| x.depth.total_cmp(&y.depth)) else { break };
        if c.depth < 1e-4 {
            break;
        }
        if c.normal.y > walkable {
            // Floor: push straight up so slopes don't slide us sideways.
            feet.y += c.depth / c.normal.y;
            fp.grounded = true;
            fp.velocity.y = fp.velocity.y.max(0.0);
        } else {
            *feet += c.normal * c.depth;
            let into = fp.velocity.dot(c.normal);
            if into < 0.0 {
                fp.velocity -= c.normal * into;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::field::{CHUNK, chunk_origin};
    use crate::generate::Flat;
    use crate::mesher::MeshSettings;
    use crate::palette::Palette;
    use crate::query::{Brush, Shape};

    const GROUND: f32 = 10.5;

    fn flat_world() -> (Terrain, Palette) {
        let palette = Palette::default();
        let mut terrain = Terrain::new(Arc::new(Flat { height: GROUND }), MeshSettings { voxel_size: 1.0, interpolation: 1.0 });
        for z in -1..=0 {
            for y in -1..=0 {
                for x in -1..=0 {
                    terrain.load_now(IVec3::new(x, y, z), &palette);
                }
            }
        }
        (terrain, palette)
    }

    fn run(fp: &mut FirstPerson, feet: &mut Vec3, terrain: &Terrain, input: Vec2, frames: usize) {
        let mut contacts = Vec::new();
        for _ in 0..frames {
            step_walking(fp, feet, Moves { input, ..default() }, 1.0 / 60.0, terrain, &mut contacts);
        }
    }

    #[test]
    fn dexterity_runs_faster_and_jumps_higher() {
        let (terrain, _) = flat_world();
        // (distance walked in 1 s, highest point of a jump) at a speed and
        // jump scale.
        let trial = |speed: f32, jump: f32| {
            let mut fp = FirstPerson { placed: true, speed_scale: speed, jump_scale: jump, ..default() };
            let mut feet = Vec3::new(-8.0, GROUND + 0.5, 8.0);
            run(&mut fp, &mut feet, &terrain, Vec2::ZERO, 60);
            let start = feet;
            run(&mut fp, &mut feet, &terrain, Vec2::Y, 60);
            let walked = start.distance(feet);
            let mut contacts = Vec::new();
            let mut peak = feet.y;
            step_walking(&mut fp, &mut feet, Moves { jump: true, ..default() }, 1.0 / 60.0, &terrain, &mut contacts);
            for _ in 0..90 {
                step_walking(&mut fp, &mut feet, Moves::default(), 1.0 / 60.0, &terrain, &mut contacts);
                peak = peak.max(feet.y);
            }
            (walked, peak - GROUND)
        };
        let nimble = crate::stats::Stats::new(10, 20, 10);
        let (walked, jumped) = trial(1.0, 1.0);
        let (nimble_walked, nimble_jumped) = trial(nimble.speed(), nimble.jump());
        assert!(nimble_walked > walked * 1.2, "walked {walked} -> {nimble_walked}");
        assert!(nimble_jumped > jumped * 1.3, "jumped {jumped} -> {nimble_jumped}");
    }

    /// Settle a player on the flat world, then give it `moves` on the first
    /// frame and `then` for the rest of `frames`; where it ended up.
    fn after(moves: Moves, then: Moves, frames: usize) -> (FirstPerson, Vec3, Vec3) {
        let (terrain, _) = flat_world();
        let mut fp = FirstPerson { placed: true, ..default() };
        let mut feet = Vec3::new(-8.0, GROUND + 0.5, 0.0);
        run(&mut fp, &mut feet, &terrain, Vec2::ZERO, 60);
        let start = feet;
        let mut contacts = Vec::new();
        for i in 0..frames {
            step_walking(&mut fp, &mut feet, if i == 0 { moves } else { then }, 1.0 / 60.0, &terrain, &mut contacts);
        }
        (fp, start, feet)
    }

    #[test]
    fn a_roll_carries_you_further_than_running() {
        let ahead = Moves { input: Vec2::Y, ..default() };
        let frames = (ROLL_TIME * 60.0).ceil() as usize + 1;
        let (_, s, ran) = after(Moves { sprint: true, ..ahead }, Moves { sprint: true, ..ahead }, frames);
        let (fp, r, rolled) = after(Moves { dodge: true, ..ahead }, ahead, frames);
        let (ran, rolled) = (s.distance(ran), r.distance(rolled));
        assert!(rolled > ran * 1.3, "rolled {rolled} m, sprinted {ran} m");
        assert!(rolled > 3.0 && rolled < 5.0, "a roll goes about 4 m, not {rolled}");
        assert!(!fp.roll.rolling() && fp.roll.cooldown > 0.0, "it ends, and the next has to wait");
    }

    #[test]
    fn a_roll_with_no_direction_goes_backward() {
        let (_, start, end) = after(Moves { dodge: true, ..default() }, Moves::default(), 20);
        assert!(end.z - start.z > 1.5, "facing -z, a standing roll goes +z ({start} -> {end})");
    }

    #[test]
    fn no_roll_in_the_air_or_twice_at_once() {
        let (fp, ..) = after(Moves { jump: true, ..default() }, Moves { dodge: true, ..default() }, 10);
        assert!(!fp.roll.rolling(), "no rolling mid-jump");
        let (terrain, _) = flat_world();
        let mut fp = FirstPerson { placed: true, ..default() };
        let mut feet = Vec3::new(-8.0, GROUND + 0.5, 0.0);
        run(&mut fp, &mut feet, &terrain, Vec2::ZERO, 60);
        let mut contacts = Vec::new();
        let dodge = Moves { dodge: true, ..default() };
        let mut starts = 0;
        for _ in 0..((ROLL_TIME + ROLL_COOLDOWN) * 60.0) as usize - 2 {
            step_walking(&mut fp, &mut feet, dodge, 1.0 / 60.0, &terrain, &mut contacts);
            starts += fp.roll.started as usize;
        }
        assert_eq!(starts, 1, "mashing the key rolls once, then waits out the cooldown");
    }

    #[test]
    fn lands_and_walks_on_flat_ground() {
        let (terrain, _) = flat_world();
        let mut fp = FirstPerson { placed: true, ..default() };
        let mut feet = Vec3::new(-8.0, 16.0, 8.0);
        run(&mut fp, &mut feet, &terrain, Vec2::ZERO, 120);
        assert!(fp.grounded, "should be standing");
        assert!((feet.y - GROUND).abs() < 0.05, "feet at {feet}");

        // Walk "forward" (-z at yaw 0) across the chunk border at z = 0.
        run(&mut fp, &mut feet, &terrain, Vec2::Y, 180);
        assert!(feet.z < -5.0, "should have walked forward, at {feet}");
        assert!((feet.y - GROUND).abs() < 0.05, "stayed on the ground, at {feet}");
    }

    #[test]
    fn digging_at_a_chunk_corner_keeps_borders_in_sync_and_drops_the_player() {
        let (mut terrain, palette) = flat_world();
        assert!(terrain.sculpt(Shape::Sphere { center: Vec3::new(0.0, GROUND, 0.0), radius: 2.5 }, Brush::Remove));
        let dirty: Vec<_> = terrain.dirty_chunks().collect();
        assert!(dirty.len() >= 4, "corner dig touches several chunks: {dirty:?}");
        for c in dirty {
            terrain.remesh_now(c, &palette);
        }

        // Every sample on the x = 0 plane must match between the two chunks sharing it.
        for y in 0..CHUNK {
            for z in -CHUNK..0 {
                let g = IVec3::new(0, y, z);
                let left = IVec3::new(-1, 0, -1);
                let right = IVec3::new(0, 0, -1);
                let a = terrain.chunks[&left].data.get(g - chunk_origin(left));
                let b = terrain.chunks[&right].data.get(g - chunk_origin(right));
                assert_eq!(a, b, "border mismatch at {g}");
            }
        }

        let mut fp = FirstPerson { placed: true, ..default() };
        let mut feet = Vec3::new(0.0, 12.0, 0.0);
        run(&mut fp, &mut feet, &terrain, Vec2::ZERO, 120);
        assert!(feet.y < GROUND - 1.0, "should fall into the pit, at {feet}");
        assert!(feet.y > GROUND - 3.5, "but not through its floor, at {feet}");
    }

    #[test]
    fn burying_the_player_lifts_them_out_instead_of_dropping_them() {
        let (mut terrain, palette) = flat_world();
        let mut fp = FirstPerson { placed: true, ..default() };
        let mut feet = Vec3::new(-8.0, GROUND, -8.0);
        run(&mut fp, &mut feet, &terrain, Vec2::ZERO, 30);
        // A cube swallowing the whole player.
        let cube = Shape::Box { center: feet + Vec3::Y, half: Vec3::splat(1.5), rotation: Quat::IDENTITY };
        assert!(terrain.sculpt(cube, Brush::Add(crate::palette::mat::STONE)));
        for c in terrain.dirty_chunks().collect::<Vec<_>>() {
            terrain.remesh_now(c, &palette);
        }
        run(&mut fp, &mut feet, &terrain, Vec2::ZERO, 60);
        assert!(feet.y > GROUND + 2.4, "should stand on top of the cube, at {feet}");
        assert!(fp.grounded);
    }

    #[test]
    fn cube_faces_the_viewer() {
        let cube = Shape::cube_facing(Vec3::ZERO, 2.0, Vec3::new(5.0, 3.0, 5.0));
        // The face toward the viewer is flat: its center is exactly 1 m out along the 45° diagonal.
        let toward = Vec3::new(1.0, 0.0, 1.0).normalize();
        assert!(cube.distance(toward * 1.0).abs() < 1e-4);
        // ...while a corner, not a face, points along +x.
        assert!(cube.distance(Vec3::X * 1.0) < -0.2);
    }

    /// Run up to a ledge `rise` m high and jump at it, optionally tucking the
    /// legs. Returns where the feet end up.
    fn jump_at_ledge(rise: f32, tuck: bool) -> Vec3 {
        // Fine voxels, like the game: a coarse world bevels the ledge's edge
        // into a ramp you can simply walk up.
        let palette = Palette::default();
        let voxel = 0.25;
        let mut terrain = Terrain::new(Arc::new(Flat { height: GROUND }), MeshSettings { voxel_size: voxel, interpolation: 1.0 });
        let span = CHUNK as f32 * voxel;
        for z in (-30.0 / span).floor() as i32..=1 {
            for y in -1..=(24.0 / span) as i32 {
                for x in (-22.0 / span).floor() as i32..=1 {
                    terrain.load_now(IVec3::new(x, y, z), &palette);
                }
            }
        }
        // A 1.5 m wall-topped ledge: a long box whose top is 1.5 m above ground.
        let ledge = Shape::Box { center: Vec3::new(-8.0, GROUND + rise - 2.0, -17.0), half: Vec3::new(6.0, 2.0, 8.0), rotation: Quat::IDENTITY };
        assert!(terrain.sculpt(ledge, Brush::Add(crate::palette::mat::STONE)));
        for c in terrain.dirty_chunks().collect::<Vec<_>>() {
            terrain.remesh_now(c, &palette);
        }
        let mut fp = FirstPerson { placed: true, ..default() };
        let mut feet = Vec3::new(-8.0, GROUND, -6.0);
        let mut contacts = Vec::new();
        let dt = 1.0 / 60.0;
        for frame in 0..180 {
            let moves = Moves {
                input: Vec2::Y, // forward = -z, toward the ledge
                jump: frame == 20,
                crouch: tuck && (21..60).contains(&frame),
                ..default()
            };
            step_walking(&mut fp, &mut feet, moves, dt, &terrain, &mut contacts);
        }
        feet
    }

    #[test]
    fn crouch_jump_clears_a_ledge_a_plain_jump_cannot() {
        // One placed block (1.5 m): too high for a plain jump, fine tucked.
        let plain = jump_at_ledge(1.5, false);
        assert!(plain.y < GROUND + 1.0, "a plain jump shouldn't make a 1.5 m ledge (feet at {plain})");
        let tucked = jump_at_ledge(1.5, true);
        assert!((tucked.y - (GROUND + 1.5)).abs() < 0.1, "a crouch-jump should land on 1.5 m (feet at {tucked})");
        // 1.25 blocks.
        let high = jump_at_ledge(1.875, true);
        assert!((high.y - (GROUND + 1.875)).abs() < 0.1, "a crouch-jump should land on 1.875 m (feet at {high})");
    }
}
