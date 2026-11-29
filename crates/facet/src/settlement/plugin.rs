//! The Bevy binding: bodies for persistent people, the social clock, action
//! arbitration and capturing what happened in the physical world.
//!
//! - **Bindings.** Each active person has a procedural human body tagged
//!   [`SettlementBody`]; the `Entity` is only a runtime binding. A body
//!   that goes (away, departed, dead) is despawned; a person who returns
//!   gets a new one, same identity.
//! - **Clock.** Real time × the configured rate (72 sim s per real s by
//!   default) becomes social steps, run under a per-frame work slice;
//!   unfinished steps carry over as reported lag, never skipped. Pause
//!   stops steps (and, in `reasoning`, new dispatch).
//! - **Arbitration**, highest first: death; immediate danger (the engine's
//!   `Flee`, which `human::flee` writes); active combat (`Armed` writes
//!   `Creature::chase` itself when a foe is near; settlement steering only
//!   sets `Armed::goal`, which it follows otherwise); a committed
//!   interaction (talking with the player: stand still); planned travel or
//!   work; idle routine. Non-settlement creatures are untouched.
//! - **Capture.** Blows and deaths are resolved to persistent IDs in
//!   `PostUpdate` after damage and before `human::fall_apart` despawns the
//!   body; arrivals and blocked segments come from steering. All of it is
//!   queued and applied at the next social boundary, in order.

use std::collections::{BTreeMap, VecDeque};
use std::time::Instant;

use bevy::prelude::*;

use super::events::{Change, Input};
use super::persistence::{Committed, Control, MemoryStore, SaveFile, Store, StoreError, StoreEvent};
use super::reasoning::budget::SavedLedger;
use super::ids::*;
use super::sim::{Movement, Sim};
use super::world::{Activity, AgentKind, Role};
use crate::combat::CombatHit;
use crate::creature::{Creature, CreatureSet};
use crate::human::{Flee, HumanAssets, HumanLook};
use crate::lowpoly::Rng;
use crate::player::{FirstPerson, PlayerSet};
use crate::stats::{DamageSet, Died};

/// Settlement main-thread work this frame (microseconds), summed by every
/// settlement system's own [`cpu_scope`]; the benchmark reads and clears it.
pub static FRAME_WORK_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Counts the time until it's dropped as settlement work.
pub struct CpuScope(Instant);

impl Drop for CpuScope {
    fn drop(&mut self) {
        FRAME_WORK_US.fetch_add(self.0.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn cpu_scope() -> CpuScope {
    CpuScope(Instant::now())
}

/// Take this frame's settlement work (ms) and start the next.
pub fn take_frame_work_ms() -> f32 {
    FRAME_WORK_US.swap(0, std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0
}

/// A body bound to a settlement person.
#[derive(Component, Clone, Copy, Debug)]
pub struct SettlementBody {
    pub agent: AgentId,
}

/// Steering progress, for stuck detection.
#[derive(Component, Clone, Copy, Debug)]
pub struct Walker {
    pub toward: Option<LocationId>,
    pub best: f32,
    pub since: f32,
}

/// A change the reducer committed, for the UI and the recorder.
#[derive(Message, Clone, Debug)]
pub struct SettlementChange(pub Change);

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum SettlementSet {
    /// Apply queued inputs, run social steps.
    Drive,
    /// Write movement intents (after flee, before creatures move).
    Steer,
}

/// Social work per frame (the 2 ms slice), and what was measured.
#[derive(Clone, Debug)]
pub struct Telemetry {
    /// Settlement work per frame (ms), most recent last (bounded).
    pub frame_ms: VecDeque<f32>,
    /// Steps owed but not yet run (lag).
    pub owed_steps: u64,
    /// Frames where one unit of work alone overran the slice.
    pub overruns: u64,
    pub steps: u64,
    pub inputs: u64,
    /// Settlement work this frame outside `drive` (steering, body sync,
    /// reasoning, UI), ms; the benchmark reads and clears it.
    pub frame_extra_ms: f32,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self { frame_ms: VecDeque::with_capacity(4096), owed_steps: 0, overruns: 0, steps: 0, inputs: 0, frame_extra_ms: 0.0 }
    }
}

#[derive(Resource)]
pub struct Settlement {
    pub sim: Sim,
    pub bodies: BTreeMap<AgentId, Entity>,
    /// Inputs waiting for the next safe boundary, in order.
    pub inbox: VecDeque<Input>,
    pub paused: bool,
    /// Multiplier on the configured rate (dev speed keys). Never touches
    /// the reasoning budget, which runs on real time.
    pub speed: f32,
    /// Simulated ms accumulated but not yet stepped.
    pub carry: f64,
    /// Social processing on (off: the same bodies stand still, for the
    /// baseline benchmark).
    pub social: bool,
    /// Per-frame budget for social work (ms).
    pub slice_ms: f32,
    /// Persistence backpressure: stop authoritative production.
    pub backpressure: bool,
    /// Someone the player is talking with (stands still, faces them).
    pub engaged: Option<AgentId>,
    pub telemetry: Telemetry,
    /// Positions last sent to the reducer (decimeters).
    sent: BTreeMap<AgentId, [i32; 2]>,
    /// Where committed transactions go (memory until a durable store is
    /// configured).
    pub store: Box<dyn Store>,
    /// A transaction the store refused (backpressure), held until it drains.
    stalled: Option<Committed>,
    pub store_errors: Vec<String>,
    /// Transactions committed this session.
    pub committed: u64,
    /// Record a state-hash checkpoint every this many steps.
    pub checkpoint_every: u64,
    /// A save in progress: the social boundary is frozen until the writer
    /// acknowledges it.
    pub saving: Option<u64>,
    next_save: u64,
    /// For the HUD: the last save or persistence problem.
    pub persistence_status: String,
    /// Replaying a recording instead of producing new inputs.
    pub replay: Option<ReplayFeed>,
}

/// A recording being played back through the reducer in the game.
pub struct ReplayFeed {
    pub txs: VecDeque<(u64, u64, Input)>,
    pub checkpoints: BTreeMap<u64, String>,
    pub state_checkpoints: BTreeMap<u64, String>,
    pub transcript: u64,
    pub matched: u64,
    pub mismatches: Vec<(u64, String, String)>,
}

impl Settlement {
    pub fn new(mut sim: Sim) -> Self {
        sim.config.movement = Movement::Physical;
        Self {
            sim,
            bodies: BTreeMap::new(),
            inbox: VecDeque::new(),
            paused: false,
            speed: 1.0,
            carry: 0.0,
            social: true,
            slice_ms: 2.0,
            backpressure: false,
            engaged: None,
            telemetry: Telemetry::default(),
            sent: BTreeMap::new(),
            store: Box::new(MemoryStore::default()),
            stalled: None,
            store_errors: Vec::new(),
            committed: 0,
            checkpoint_every: 360,
            saving: None,
            next_save: 0,
            persistence_status: String::new(),
            replay: None,
        }
    }

    /// Start a recording: the state everything after it applies to.
    pub fn begin_session(&mut self) -> Result<(), String> {
        let state = serde_json::to_string(&self.sim).map_err(|e| e.to_string())?;
        self.store.control(Control::Initial { state }).map_err(|e| format!("{e:?}"))?;
        self.state_checkpoint();
        Ok(())
    }

    /// Apply one input now and hand the committed transaction to the
    /// store, returning what it changed.
    pub fn apply(&mut self, input: Input) -> super::sim::Applied {
        self.telemetry.inputs += 1;
        let tick = self.sim.tick;
        let is_tick = matches!(input, Input::Tick { .. });
        let applied = self.sim.apply(input.clone());
        self.committed += 1;
        let tx = Committed { n: self.committed, seq: applied.seq, tick, input, changes: applied.changes.clone() };
        self.offer(tx);
        if is_tick && self.sim.tick.is_multiple_of(self.checkpoint_every) {
            self.checkpoint();
        }
        applied
    }

    /// A transcript checkpoint after the latest transaction (the writer
    /// records its rolling hash: nothing to compute here).
    pub fn checkpoint(&mut self) {
        let c = Control::Checkpoint { n: self.committed, tick: self.sim.tick, state: None };
        if let Err(e) = self.store.control(c) {
            self.store_errors.push(format!("checkpoint: {e:?}"));
        }
    }

    /// A full social-state hash after the latest transaction (costly at
    /// large populations: session start and end, saves).
    pub fn state_checkpoint(&mut self) {
        let c = Control::Checkpoint { n: self.committed, tick: self.sim.tick, state: Some(self.sim.state_hash()) };
        if let Err(e) = self.store.control(c) {
            self.store_errors.push(format!("checkpoint: {e:?}"));
        }
    }

    /// Hand a transaction to the store; on backpressure hold it and stop
    /// producing until the writer catches up (never an unbounded queue).
    fn offer(&mut self, tx: Committed) {
        if self.stalled.is_some() {
            self.store_errors.push("a transaction arrived while the store was stalled".into());
            return;
        }
        if let Err(r) = self.store.append(tx) {
            match r.error {
                StoreError::Backpressure => {
                    self.stalled = Some(r.tx);
                    self.backpressure = true;
                }
                StoreError::Failed(e) => {
                    self.persistence_status = format!("STORAGE FAILED: {e} (the last good save is kept)");
                    self.store_errors.push(e);
                }
            }
        }
    }

    /// Is there room to produce more? Collects acknowledgements, finishes
    /// saves, retries a held transaction.
    pub fn flowing(&mut self) -> bool {
        for e in self.store.poll() {
            match e {
                StoreEvent::Acknowledged(_) => {}
                StoreEvent::Saved { id, result } => {
                    if self.saving == Some(id) {
                        self.saving = None;
                    }
                    self.persistence_status = match result {
                        Ok(p) => format!("Saved {} (through transaction {}, acknowledged seq {})", p.display(), self.committed, self.store.acknowledged().0),
                        Err(e) => format!("SAVE FAILED: {e} (the last good save is kept)"),
                    };
                }
                StoreEvent::Failed(f) => {
                    self.saving = None;
                    self.persistence_status = format!("STORAGE FAILED: {f} (the last good save is kept)");
                    self.store_errors.push(f);
                }
            }
        }
        if let Some(tx) = self.stalled.take()
            && let Err(r) = self.store.append(tx)
        {
            match r.error {
                StoreError::Backpressure => self.stalled = Some(r.tx),
                StoreError::Failed(e) => self.store_errors.push(e),
            }
        }
        self.backpressure = self.stalled.is_some();
        !self.backpressure && self.saving.is_none()
    }

    /// Save at this boundary: everything committed so far, the reducer's
    /// state and the reasoning ledger. Production stops until the writer
    /// confirms (or reports failure). Refuses to replace an existing file
    /// unless `overwrite`.
    pub fn request_save(&mut self, path: std::path::PathBuf, ledger: SavedLedger, wall_ms: Option<u64>, overwrite: bool) -> Result<u64, String> {
        if self.saving.is_some() {
            return Err("a save is already in progress".into());
        }
        if path.exists() && !overwrite {
            return Err(format!("{} exists; confirm overwrite to replace it", path.display()));
        }
        let save = SaveFile {
            save_schema: super::persistence::SAVE_SCHEMA,
            record_schema: super::events::SCHEMA_VERSION,
            config_version: 1,
            saved_wall_ms: wall_ms,
            scenario: self.sim.scenario.clone(),
            seed: self.sim.seed,
            sim: self.sim.clone(),
            ledger,
            through: self.committed,
        };
        let payload = serde_json::to_string(&save).map_err(|e| e.to_string())?;
        self.next_save += 1;
        let id = self.next_save;
        let meta = vec![("scenario".to_string(), save.scenario.clone()), ("sim_time".to_string(), self.sim.now.label()), ("through".to_string(), self.committed.to_string())];
        self.state_checkpoint();
        self.store.control(Control::Save { id, path, payload, meta }).map_err(|e| format!("{e:?}"))?;
        self.saving = Some(id);
        self.persistence_status = "Saving...".into();
        Ok(id)
    }

    pub fn agent_of(&self, e: Entity) -> Option<AgentId> {
        self.bodies.iter().find(|(_, b)| **b == e).map(|(a, _)| *a)
    }
}

pub struct SettlementPlugin;

impl Plugin for SettlementPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SettlementChange>()
            .configure_sets(Update, (SettlementSet::Drive.after(PlayerSet), SettlementSet::Steer.after(SettlementSet::Drive).after(crate::human::flee).before(CreatureSet)))
            .add_systems(Update, (bind_player, sync_bodies, drive).chain().in_set(SettlementSet::Drive))
            .add_systems(Update, steer.in_set(SettlementSet::Steer))
            .add_systems(PostUpdate, capture_combat.after(DamageSet).before(crate::human::fall_apart))
            .add_systems(Last, finish_on_exit);
    }
}

fn bind_player(mut s: ResMut<Settlement>, players: Query<Entity, (With<FirstPerson>, Without<SettlementBody>)>, mut commands: Commands) {
    let Some(p) = s.sim.player else { return };
    for e in &players {
        commands.entity(e).insert(SettlementBody { agent: p });
        s.bodies.insert(p, e);
    }
}

/// How a person looks (seeded by identity, so a new body looks the same).
pub fn look_for(sim: &Sim, a: AgentId) -> HumanLook {
    let agent = sim.agent(a);
    let mut rng = Rng(a.0.wrapping_mul(2_654_435_761) ^ (sim.seed as u32) | 1);
    let look = HumanLook::random(&mut rng);
    let headgear = if agent.has(Role::Guard) { crate::human::Headgear::KnightHelm } else { crate::human::Headgear::Face };
    let mut look = look.with_headgear(headgear);
    if agent.kind == AgentKind::Visitor {
        // Brackwater folk dress in their town's dark green.
        look.shirt = Color::srgb(0.18, 0.36, 0.30);
    }
    look
}

/// Bodies for everyone present; none for anyone gone. A person coming back
/// gets a new body bound to the same identity.
fn sync_bodies(mut commands: Commands, mut s: ResMut<Settlement>, mut meshes: ResMut<Assets<Mesh>>, assets: Option<Res<HumanAssets>>, existing: Query<(), With<SettlementBody>>) {
    let _cpu = cpu_scope();
    let Some(assets) = assets else { return };
    let ids: Vec<AgentId> = s.sim.agents.keys().copied().collect();
    for a in ids {
        let agent = s.sim.agent(a);
        if agent.kind == AgentKind::Player {
            continue;
        }
        let active = agent.active();
        let bound = s.bodies.get(&a).copied().filter(|e| existing.contains(*e));
        match (active, bound) {
            (true, None) => {
                let p = agent.pos;
                let at = Vec3::new(p[0], 60.0, p[1]);
                let guard = agent.has(Role::Guard);
                let look = look_for(&s.sim, a);
                let e = crate::human::spawn_human(&mut commands, &mut meshes, &assets, at, look, 0.0, a.0);
                let mut c = Creature::new(at.with_y(0.0), 0.0, 1.4, a.0);
                c.pause = 1e9;
                commands.entity(e).insert((c, SettlementBody { agent: a }, Walker { toward: None, best: f32::MAX, since: 0.0 }, Name::new(agent.name.clone())));
                if guard {
                    crate::human::arm_human(&mut commands, e, &assets, crate::combat::WeaponKind::Spear, a.0);
                }
                s.bodies.insert(a, e);
            }
            (false, Some(e)) => {
                commands.entity(e).despawn();
                s.bodies.remove(&a);
            }
            (false, None) => {
                s.bodies.remove(&a);
            }
            _ => {}
        }
    }
}

/// Run the social clock: queued inputs first, then as many steps as real
/// time owes, inside the work slice.
// (The replay feed is taken up afresh at each use: `s` is borrowed whole
// in between.)
#[allow(clippy::unnecessary_unwrap)]
fn drive(time: Res<Time>, mut s: ResMut<Settlement>, bodies: Query<(&SettlementBody, &GlobalTransform)>, mut out: MessageWriter<SettlementChange>) {
    let _cpu = cpu_scope();
    let start = Instant::now();
    let s = &mut *s;
    if !s.social {
        return;
    }
    let slice = s.slice_ms as f64 / 1e3;
    // Storage can't keep up: stop authoritative production at this frame
    // boundary (bodies stand, the UI stays live) until it drains.
    if !s.flowing() {
        return;
    }
    // Replay: recorded inputs instead of new ones, at the recorded pace.
    if s.replay.is_some() {
        s.inbox.clear();
        if !s.paused {
            s.carry += time.delta_secs_f64() * s.sim.config.rate() as f64 * s.speed as f64 * 1000.0;
        }
        let step = s.sim.config.step as f64;
        while s.carry >= step {
            s.carry -= step;
            // Everything up to and including the next step.
            while let Some((n, _, input)) = s.replay.as_mut().unwrap().txs.pop_front() {
                let is_tick = matches!(input, Input::Tick { .. });
                let applied = s.sim.apply(input.clone());
                let feed = s.replay.as_mut().unwrap();
                feed.transcript = super::persistence::roll(feed.transcript, &input, &applied.changes);
                if let Some(expected) = feed.checkpoints.get(&n).cloned() {
                    let got = format!("{:016x}", feed.transcript);
                    if expected == got {
                        feed.matched += 1;
                    } else {
                        feed.mismatches.push((n, expected, got));
                    }
                }
                if let Some(expected) = s.replay.as_ref().unwrap().state_checkpoints.get(&n).cloned() {
                    let got = format!("{:016x}", s.sim.state_hash());
                    let feed = s.replay.as_mut().unwrap();
                    if expected == got {
                        feed.matched += 1;
                    } else {
                        feed.mismatches.push((n, expected, got));
                    }
                }
                out.write_batch(applied.changes.into_iter().map(SettlementChange));
                if is_tick {
                    break;
                }
            }
        }
        let feed = s.replay.as_ref().unwrap();
        s.persistence_status = format!("REPLAY (no provider calls): {} inputs left, {} checkpoints matched, {} mismatched", feed.txs.len(), feed.matched, feed.mismatches.len());
        return;
    }
    // Inputs at the boundary, in order.
    while let Some(input) = s.inbox.pop_front() {
        if s.backpressure {
            s.inbox.push_front(input);
            break;
        }
        let applied = s.apply(input);
        out.write_batch(applied.changes.into_iter().map(SettlementChange));
    }
    if s.backpressure || s.saving.is_some() {
        return;
    }
    if !s.paused {
        s.carry += time.delta_secs_f64() * s.sim.config.rate() as f64 * s.speed as f64 * 1000.0;
    }
    let step = s.sim.config.step as f64;
    let mut ran = 0u64;
    while s.carry >= step && !s.backpressure {
        if start.elapsed().as_secs_f64() > slice && ran > 0 {
            break;
        }
        // Sample positions of bodies that moved.
        let mut positions = Vec::new();
        for (b, tf) in &bodies {
            let p = tf.translation();
            let q = [(p.x * 10.0).round() as i32, (p.z * 10.0).round() as i32];
            if s.sent.get(&b.agent) != Some(&q) {
                s.sent.insert(b.agent, q);
                positions.push((b.agent, q));
            }
        }
        positions.sort_by_key(|p| p.0);
        let applied = s.apply(Input::Tick { positions });
        out.write_batch(applied.changes.into_iter().map(SettlementChange));
        s.carry -= step;
        ran += 1;
    }
    s.telemetry.steps += ran;
    s.telemetry.owed_steps = (s.carry / step) as u64;
    let ms = start.elapsed().as_secs_f32() * 1e3;
    if ran == 1 && ms > s.slice_ms {
        s.telemetry.overruns += 1;
    }
    if s.telemetry.frame_ms.len() >= 4096 {
        s.telemetry.frame_ms.pop_front();
    }
    s.telemetry.frame_ms.push_back(ms);
}

/// Write each settlement body's movement intent, below danger and combat.
#[allow(clippy::type_complexity)]
fn steer(
    time: Res<Time>,
    mut commands: Commands,
    mut s: ResMut<Settlement>,
    mut bodies: Query<(Entity, &SettlementBody, &mut Creature, &Transform, &mut Walker, Has<Flee>, Option<&mut crate::armed::Armed>)>,
    players: Query<&Transform, (With<FirstPerson>, Without<SettlementBody>)>,
) {
    let _cpu = cpu_scope();
    let dt = time.delta_secs();
    let player_at = players.iter().next().map(|t| t.translation);
    let mut queued = Vec::new();
    for (e, b, mut c, tf, mut w, fleeing, armed) in &mut bodies {
        let Some(agent) = s.sim.agents.get(&b.agent) else { continue };
        if !agent.active() || s.sim.player == Some(b.agent) {
            continue;
        }
        // Immediate danger: the engine's flee runs the body.
        if fleeing {
            w.since = 0.0;
            continue;
        }
        if agent.intent.activity == Activity::Flee
            && let Some(h) = s.sim.hazards.iter().find(|h| ((tf.translation.x - h.center[0]).powi(2) + (tf.translation.z - h.center[1]).powi(2)).sqrt() <= h.radius * 1.3)
        {
            commands.entity(e).insert(Flee { from: Vec3::new(h.center[0], tf.translation.y, h.center[1]), left: 3.0 });
            continue;
        }
        let pos = tf.translation;
        // A committed interaction: stand and face the player.
        let goal = if s.engaged == Some(b.agent) && !s.paused {
            if let Some(p) = player_at {
                let to = (p - pos).with_y(0.0);
                if to.length() > 0.1 {
                    c.yaw = (-to.x).atan2(-to.z);
                }
            }
            Some(pos)
        } else if s.paused || s.backpressure || s.saving.is_some() {
            Some(pos)
        } else if let Some(t) = &agent.travel {
            let node = t.route[t.next];
            let last = t.next + 1 == t.route.len();
            let p = s.sim.slot(b.agent, node, last);
            let target = Vec3::new(p[0], pos.y, p[1]);
            let d = (target - pos).with_y(0.0).length();
            if d <= if last { 0.7 } else { 1.6 } {
                queued.push(Input::Arrived { agent: b.agent, node });
                w.toward = None;
            } else {
                // Stuck: no real progress toward this waypoint for a while.
                if w.toward != Some(node) {
                    *w = Walker { toward: Some(node), best: d, since: 0.0 };
                } else if d < w.best - 0.3 {
                    w.best = d;
                    w.since = 0.0;
                } else {
                    w.since += dt;
                    if w.since > 6.0 {
                        let from = if t.next > 0 { t.route[t.next - 1] } else { agent.node };
                        queued.push(Input::Blocked { agent: b.agent, from, to: node });
                        w.toward = None;
                    }
                }
            }
            Some(target)
        } else {
            let p = s.sim.slot(b.agent, agent.node, true);
            Some(Vec3::new(p[0], pos.y, p[1]))
        };
        c.target = None;
        c.pause = 1e9;
        match armed {
            // Combat first: the weapon brain chases foes itself and follows
            // `goal` only when none is near.
            Some(mut a) => a.goal = goal,
            None => c.chase = goal,
        }
    }
    // Queue at the boundary (once each).
    for i in queued {
        if !s.inbox.contains(&i) {
            s.inbox.push_back(i);
        }
    }
}

/// Closing the game: the recording is written out and its log folded in.
fn finish_on_exit(mut exits: MessageReader<AppExit>, mut s: ResMut<Settlement>) {
    if exits.read().next().is_none() {
        return;
    }
    if s.replay.is_none() {
        s.state_checkpoint();
    }
    if let Err(e) = s.store.finish(std::time::Duration::from_secs(10)) {
        eprintln!("settlement: the recording may be incomplete: {e}");
    }
}

/// Blows and deaths, resolved to persistent IDs before bodies vanish.
pub(crate) fn capture_combat(mut s: ResMut<Settlement>, mut hits: MessageReader<CombatHit>, mut died: MessageReader<Died>) {
    let _cpu = cpu_scope();
    if s.replay.is_some() {
        hits.clear();
        died.clear();
        return;
    }
    for h in hits.read() {
        let Some(target) = s.agent_of(h.target) else { continue };
        let attacker = h.by.and_then(|e| s.agent_of(e));
        s.inbox.push_back(Input::Attack { attacker, target, damage: h.damage });
    }
    for d in died.read() {
        let Some(agent) = s.agent_of(d.entity) else { continue };
        // The player respawns (the demo's rule); only a record of the blow.
        if s.sim.player == Some(agent) {
            continue;
        }
        let by = d.hit.by.and_then(|e| s.agent_of(e));
        let pos = [(d.at.x * 10.0).round() as i32, (d.at.z * 10.0).round() as i32];
        s.inbox.push_back(Input::Death { agent, pos, by });
        s.bodies.remove(&agent);
    }
}
