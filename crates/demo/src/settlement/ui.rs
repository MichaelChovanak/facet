//! The player's settlement interface and the developer inspector.
//!
//! - HUD (top right): the day and time, speed, current policy, town news,
//!   reasoning status. Under the crosshair: who you're looking at.
//! - T (looking at someone close by): talk. The panel frees the mouse and
//!   owns the keyboard (`TextEntry`): no attacks, no hotbar, no walking
//!   until it closes (Esc). Ask what they saw, show evidence you hold,
//!   trade, promise aid, keep a promise, or type and press Enter to speak
//!   (answered through the reasoning queue).
//! - I: search the place you're at. J: your evidence list.
//! - F2: inspect the person you're looking at (PageUp/PageDown: cycle);
//!   F3: the town view; F4: the privileged truth view (debug only);
//!   F6: reasoning budget telemetry.
//! - P: pause. -/=: slower/faster. F9: start the fire now.

use std::collections::VecDeque;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use facet::player::{CursorFree, TextEntry};
use facet::settlement::economy::{CommitmentStatus, Good};
use facet::settlement::events::*;
use facet::settlement::ids::*;
use facet::settlement::inspect;
use facet::settlement::knowledge::Item;
use facet::settlement::plugin::{Settlement, SettlementBody, SettlementChange};
use facet::settlement::reasoning::budget::JobStatus;
use facet::settlement::reasoning::runtime::Reasoning;
use facet::settlement::world::{AgentKind, Activity};
use facet::{FirstPerson, FirstPersonCamera};

/// Extra lines the UI shows (budget telemetry is filled in by `reasoning`).
#[derive(Resource, Default)]
pub struct StatusLines {
    pub reasoning: String,
    pub budget: String,
    pub persistence: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Agent,
    Town,
    Truth,
    Budget,
}

#[derive(Resource, Default)]
pub struct SettlementUi {
    /// Who the crosshair is on.
    pub aimed: Option<AgentId>,
    /// The conversation partner, while the panel is open.
    pub talking: Option<AgentId>,
    pub typed: String,
    pub evidence_open: bool,
    pub view: Option<View>,
    pub selected: Option<AgentId>,
    /// Recent words and notices, newest last.
    pub log: VecDeque<String>,
    /// The latest public notice (announcements, the alarm).
    pub news: VecDeque<String>,
    pub dirty: bool,
    pub serial: u64,
    /// Open the panel with this person (T sets it; so can tests).
    pub open_request: Option<AgentId>,
    /// Close the panel.
    pub close_request: bool,
    /// The latest reply asked of the conversation partner.
    pub reply_job: Option<JobId>,
}

#[derive(Component)]
struct HudText;
#[derive(Component)]
struct AimText;
#[derive(Component)]
struct PanelRoot;
#[derive(Component)]
struct PanelBody;
#[derive(Component)]
struct InspectText;
#[derive(Component)]
struct EvidenceText;

/// What a panel button does.
#[derive(Component, Clone, Debug)]
enum Choice {
    Ask,
    Show(Item),
    Buy(Good),
    Sell(Good),
    Promise,
    Give(Good),
    Fulfill(CommitmentId),
    Close,
}

/// The default UI font has no typographic dashes, arrows or bullets.
pub fn plain(s: String) -> String {
    s.replace('—', "-").replace('→', "->").replace('…', "...").replace('•', "*").replace('×', "x").replace('·', "|").replace('’', "'")
}

fn font(size: f32) -> TextFont {
    TextFont { font_size: bevy::text::FontSize::Px(size), ..default() }
}

pub struct SettlementUiPlugin;

impl Plugin for SettlementUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SettlementUi>()
            .init_resource::<StatusLines>()
            .add_systems(Startup, spawn_ui)
            .add_systems(Update, (collect, aim, hotkeys, type_text, click, render_panel, render_hud, render_inspector).chain().after(facet::settlement::plugin::SettlementSet::Drive));
    }
}

fn spawn_ui(mut commands: Commands) {
    commands.spawn((HudText, Text::new(""), font(14.0), TextLayout::justify(Justify::Right), Node { position_type: PositionType::Absolute, right: px(12), top: px(10), max_width: px(520), ..default() }));
    commands.spawn((AimText, Text::new(""), font(15.0), TextLayout::justify(Justify::Center), Node { position_type: PositionType::Absolute, left: percent(50), top: percent(54), margin: UiRect::left(px(-260)), width: px(520), ..default() }));
    commands
        .spawn((
            PanelRoot,
            Node { position_type: PositionType::Absolute, left: px(16), bottom: px(110), width: px(560), padding: UiRect::all(px(12)), border: UiRect::all(px(2)), flex_direction: FlexDirection::Column, row_gap: px(6), ..default() },
            BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.4)),
            BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.88)),
            Visibility::Hidden,
        ))
        .with_child((PanelBody, Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }));
    commands.spawn((
        InspectText,
        Text::new(""),
        font(11.5),
        Node { position_type: PositionType::Absolute, left: px(12), top: px(10), max_width: px(980), max_height: percent(92), overflow: Overflow::clip(), padding: UiRect::all(px(8)), ..default() },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.78)),
        Visibility::Hidden,
    ));
    commands.spawn((
        EvidenceText,
        Text::new(""),
        font(13.0),
        Node { position_type: PositionType::Absolute, right: px(12), bottom: px(110), max_width: px(560), padding: UiRect::all(px(8)), ..default() },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.7)),
        Visibility::Hidden,
    ));
}

/// Words said near the player and public notices, for the panel and HUD.
fn collect(mut changes: MessageReader<SettlementChange>, s: Res<Settlement>, mut ui: ResMut<SettlementUi>) {
    let _cpu = facet::settlement::plugin::cpu_scope();
    let Some(me) = s.sim.player else { return };
    for SettlementChange(c) in changes.read() {
        match c {
            Change::Job(j) if Some(j.actor) == ui.talking && j.topic == JobTopic::Conversation { with: me } => {
                ui.reply_job = Some(j.id);
                ui.dirty = true;
            }
            Change::Speech { speaker, to, text, .. } => {
                let near = *speaker == me || to.contains(&me) || s.sim.near(*speaker, me);
                if near {
                    let line = format!("{}: {}", if *speaker == me { "You".to_string() } else { s.sim.called(me, *speaker) }, text);
                    ui.log.push_back(line);
                    ui.dirty = true;
                }
            }
            Change::Event(e) if matches!(e.kind, EventKind::Alarm | EventKind::PolicyEnacted { .. } | EventKind::PolicyRepealed { .. } | EventKind::Accusation { .. } | EventKind::BallotFailed { .. } | EventKind::Proposal { .. }) => {
                let line = format!("{} — {}", e.at.label(), match &e.kind {
                    EventKind::Alarm => "the alarm: the granary is burning".to_string(),
                    EventKind::PolicyEnacted { .. } => "the council enacted the escort rule".to_string(),
                    EventKind::PolicyRepealed { .. } => "the council repealed the escort rule".to_string(),
                    EventKind::Accusation { .. } => format!("{} accuses someone at the {}", s.sim.called(me, e.actors[0]), e.place.map_or("market", |p| s.sim.graph.name(p))),
                    EventKind::BallotFailed { .. } => "a council proposal failed".to_string(),
                    _ => "the council is voting on a proposal".to_string(),
                });
                ui.news.push_back(line);
            }
            Change::Rejected { actor, reason, what, .. } if *actor == me => {
                ui.log.push_back(format!("(can't {what}: {reason})"));
                ui.dirty = true;
            }
            _ => {}
        }
    }
    while ui.log.len() > 12 {
        ui.log.pop_front();
    }
    while ui.news.len() > 4 {
        ui.news.pop_front();
    }
}

/// The settlement person under the crosshair (within 14 m).
fn aim(mut ui: ResMut<SettlementUi>, s: Res<Settlement>, cams: Query<&GlobalTransform, With<FirstPersonCamera>>, bodies: Query<(&SettlementBody, &GlobalTransform, &facet::combat::Hittable)>) {
    let _cpu = facet::settlement::plugin::cpu_scope();
    let Ok(cam) = cams.single() else { return };
    let (eye, dir) = (cam.translation(), *cam.forward());
    let mut best: Option<(f32, AgentId)> = None;
    for (b, tf, h) in &bodies {
        if Some(b.agent) == s.sim.player {
            continue;
        }
        let feet = tf.translation();
        // Distance from the view ray to the body's axis, near its middle.
        let center = h.center(feet);
        let to = center - eye;
        let along = to.dot(dir);
        if !(0.0..14.0).contains(&along) {
            continue;
        }
        let off = (to - dir * along).length();
        if off <= h.radius + 0.35 && best.is_none_or(|(d, _)| along < d) {
            best = Some((along, b.agent));
        }
    }
    ui.aimed = best.map(|(_, a)| a);
}

fn set_cursor(cursors: &mut Query<&mut CursorOptions>, free: bool) {
    for mut c in cursors.iter_mut() {
        c.grab_mode = if free { CursorGrabMode::None } else { CursorGrabMode::Locked };
        c.visible = free;
    }
}

fn act(s: &mut Settlement, ui: &mut SettlementUi, action: Action) {
    let Some(me) = s.sim.player else { return };
    ui.serial += 1;
    let key = format!("player:{}:{}", s.sim.tick, ui.serial);
    s.inbox.push_back(Input::Act { actor: me, action, source: Source::Player, key: Some(key) });
    ui.dirty = true;
}

#[allow(clippy::too_many_arguments)]
fn hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    mut ui: ResMut<SettlementUi>,
    mut s: ResMut<Settlement>,
    mut free: ResMut<CursorFree>,
    mut entry: ResMut<TextEntry>,
    mut cursors: Query<&mut CursorOptions>,
    players: Query<&Transform, With<FirstPerson>>,
) {
    let _cpu = facet::settlement::plugin::cpu_scope();
    if ui.talking.is_some() {
        return;
    }
    if keys.just_pressed(KeyCode::KeyT)
        && let Some(a) = ui.aimed
        && let Some(me) = s.sim.player
        && s.sim.near(me, a)
    {
        ui.open_request = Some(a);
    }
    if let Some(a) = ui.open_request.take() {
        ui.talking = Some(a);
        ui.typed.clear();
        ui.log.clear();
        ui.dirty = true;
        s.engaged = Some(a);
        free.0 = true;
        entry.0 = true;
        set_cursor(&mut cursors, true);
        return;
    }
    if keys.just_pressed(KeyCode::KeyI) {
        act(&mut s, &mut ui, Action::Investigate);
        ui.log.push_back("(you search the place)".into());
    }
    if keys.just_pressed(KeyCode::KeyJ) {
        ui.evidence_open = !ui.evidence_open;
    }
    let toggle = |ui: &mut SettlementUi, v: View| ui.view = if ui.view == Some(v) { None } else { Some(v) };
    if keys.just_pressed(KeyCode::F2) {
        if ui.aimed.is_some() {
            ui.selected = ui.aimed;
        }
        if ui.selected.is_none() {
            ui.selected = s.sim.agents.keys().next().copied();
        }
        toggle(&mut ui, View::Agent);
    }
    if keys.just_pressed(KeyCode::F3) {
        toggle(&mut ui, View::Town);
    }
    if keys.just_pressed(KeyCode::F4) {
        toggle(&mut ui, View::Truth);
    }
    if keys.just_pressed(KeyCode::F6) {
        toggle(&mut ui, View::Budget);
    }
    if keys.just_pressed(KeyCode::PageDown) || keys.just_pressed(KeyCode::PageUp) {
        let ids: Vec<AgentId> = s.sim.agents.values().filter(|a| a.kind != AgentKind::Player).map(|a| a.id).collect();
        let i = ui.selected.and_then(|x| ids.iter().position(|y| *y == x)).unwrap_or(0) as i64;
        let n = ids.len() as i64;
        let j = if keys.just_pressed(KeyCode::PageDown) { i + 1 } else { i - 1 };
        ui.selected = Some(ids[j.rem_euclid(n) as usize]);
    }
    if keys.just_pressed(KeyCode::KeyP) {
        s.paused = !s.paused;
    }
    if keys.just_pressed(KeyCode::Equal) {
        s.speed = (s.speed * 2.0).min(32.0);
    }
    if keys.just_pressed(KeyCode::Minus) {
        s.speed = (s.speed * 0.5).max(0.125);
    }
    if keys.just_pressed(KeyCode::F9) {
        s.inbox.push_back(Input::Dev(Dev::TriggerFire));
    }
    let _ = players;
}

/// Typing in the open panel (it owns the keyboard).
#[allow(clippy::too_many_arguments)]
fn type_text(
    mut keyboard: MessageReader<KeyboardInput>,
    mut ui: ResMut<SettlementUi>,
    mut s: ResMut<Settlement>,
    mut free: ResMut<CursorFree>,
    mut entry: ResMut<TextEntry>,
    mut cursors: Query<&mut CursorOptions>,
) {
    let _cpu = facet::settlement::plugin::cpu_scope();
    let Some(npc) = ui.talking else {
        keyboard.clear();
        return;
    };
    let mut close = false;
    for k in keyboard.read() {
        if k.state != ButtonState::Pressed {
            continue;
        }
        match &k.logical_key {
            Key::Escape => close = true,
            Key::Enter => {
                let words = std::mem::take(&mut ui.typed);
                if !words.trim().is_empty() {
                    act(&mut s, &mut ui, Action::Speak { to: npc, words });
                }
            }
            Key::Backspace => {
                ui.typed.pop();
                ui.dirty = true;
            }
            _ => {
                if let Some(t) = &k.text
                    && ui.typed.len() < 300
                {
                    ui.typed.extend(t.chars().filter(|c| !c.is_control()));
                    ui.dirty = true;
                }
            }
        }
    }
    let gone = !s.sim.agents.get(&npc).is_some_and(|a| a.active());
    if close || gone || std::mem::take(&mut ui.close_request) {
        ui.talking = None;
        ui.dirty = true;
        s.engaged = None;
        free.0 = false;
        entry.0 = false;
        set_cursor(&mut cursors, false);
    }
}

fn click(mut ui: ResMut<SettlementUi>, mut s: ResMut<Settlement>, buttons: Query<(&Interaction, &Choice), Changed<Interaction>>, mut free: ResMut<CursorFree>, mut entry: ResMut<TextEntry>, mut cursors: Query<&mut CursorOptions>) {
    let _cpu = facet::settlement::plugin::cpu_scope();
    let Some(npc) = ui.talking else { return };
    let Some(me) = s.sim.player else { return };
    for (i, choice) in &buttons {
        if *i != Interaction::Pressed {
            continue;
        }
        let tomorrow_noon = SimTime::at(s.sim.now.day() + 1, 12, 0);
        let action = match choice.clone() {
            Choice::Ask => Some(Action::AskTestimony { of: npc }),
            Choice::Show(item) => Some(Action::ShareClaim { to: npc, item }),
            Choice::Buy(g) => Some(Action::OfferTrade { to: npc, give: (Good::Coins, 6), get: (g, 3) }),
            Choice::Sell(g) => Some(Action::OfferTrade { to: npc, give: (g, 3), get: (Good::Coins, 6) }),
            Choice::Promise => Some(Action::MakePromise { to: npc, good: Good::Grain, qty: 3, deadline: tomorrow_noon }),
            Choice::Give(g) => Some(Action::Give { to: npc, good: g, qty: 3 }),
            Choice::Fulfill(c) => Some(Action::FulfillPromise { commitment: c }),
            Choice::Close => {
                ui.talking = None;
                s.engaged = None;
                free.0 = false;
                entry.0 = false;
                set_cursor(&mut cursors, false);
                None
            }
        };
        if let Some(a) = action {
            act(&mut s, &mut ui, a);
        }
        let _ = me;
        ui.dirty = true;
    }
}

fn button(p: &mut ChildSpawnerCommands, label: String, choice: Choice) {
    p.spawn((choice, Button, Node { padding: UiRect::axes(px(8), px(4)), margin: UiRect::all(px(2)), border: UiRect::all(px(1)), ..default() }, BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.3)), BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.08))))
        .with_child((Text::new(plain(label)), font(13.0)));
}

#[allow(clippy::too_many_arguments)]
fn render_panel(mut commands: Commands, mut ui: ResMut<SettlementUi>, s: Res<Settlement>, reasoning: Option<Res<Reasoning>>, mut root: Query<&mut Visibility, With<PanelRoot>>, body: Query<Entity, With<PanelBody>>, mut last: Local<u64>, mut evidence: Query<(&mut Text, &mut Visibility), (With<EvidenceText>, Without<PanelRoot>)>) {
    let _cpu = facet::settlement::plugin::cpu_scope();
    let Ok(mut vis) = root.single_mut() else { return };
    let Some(me) = s.sim.player else { return };
    // The evidence list (J).
    if let Ok((mut text, mut v)) = evidence.single_mut() {
        *v = if ui.evidence_open { Visibility::Inherited } else { Visibility::Hidden };
        if ui.evidence_open {
            let mut t = String::from("What you know (J to close)\n");
            for h in s.sim.held.get(&me).into_iter().flatten().rev().take(16) {
                let x = &s.sim.exposures[&h.exposure];
                t += &format!("• {} — {}\n", s.sim.item_text(me, h.item), x.at.label());
            }
            let promises: Vec<String> = s.sim.commitments.values().filter(|c| c.promiser == me).map(|c| format!("• promised {} {} to {} by {}: {:?}", c.qty, c.good.name(), s.sim.called(me, c.promisee), c.deadline.label(), c.status)).collect();
            if !promises.is_empty() {
                t += "Your promises:\n";
                t += &promises.join("\n");
            }
            **text = plain(t);
        }
    }
    let Some(npc) = ui.talking else {
        *vis = Visibility::Hidden;
        return;
    };
    *vis = Visibility::Inherited;
    // Refresh on change, or a few times a second (state moves under it).
    *last += 1;
    if !ui.dirty && !(*last).is_multiple_of(15) {
        return;
    }
    ui.dirty = false;
    let Ok(body) = body.single() else { return };
    let name = s.sim.called(me, npc);
    let a = s.sim.agent(npc);
    // Where their reply stands (reasoning is budgeted and may not come).
    let pending = match (ui.reply_job, reasoning.as_deref()) {
        (Some(j), Some(r)) => match r.status_of(j) {
            Some(JobStatus::Queued) => Some("is gathering their thoughts... (queued for reasoning)".to_string()),
            Some(JobStatus::Thinking) => Some("is thinking...".to_string()),
            Some(JobStatus::Expired) => Some("lets the moment pass (no reply in time)".to_string()),
            Some(JobStatus::Failed(_)) => Some("says nothing (reasoning unavailable; try the questions below)".to_string()),
            Some(JobStatus::Rejected(_)) => Some("says nothing useful (their reply was refused by validation)".to_string()),
            Some(JobStatus::Dropped | JobStatus::Superseded | JobStatus::Declined(_)) => Some("doesn't answer that".to_string()),
            Some(JobStatus::Done) | None if s.sim.jobs.contains_key(&j) && r.mode != facet::settlement::reasoning::runtime::Mode::Dispatch => Some("can't reason right now (provider off); try the questions below".to_string()),
            _ => None,
        },
        _ => None,
    };
    let held: Vec<(Item, String)> = s.sim.held.get(&me).into_iter().flatten().rev().take(8).map(|h| (h.item, s.sim.item_text(me, h.item))).collect();
    let promises: Vec<(CommitmentId, String)> = s
        .sim
        .commitments
        .values()
        .filter(|c| c.promiser == me && c.status == CommitmentStatus::Open && (c.promisee == npc || s.sim.agent(c.promisee).household.is_some_and(|h| a.household == Some(h))))
        .map(|c| (c.id, format!("Keep promise: {} {}", c.qty - c.delivered, c.good.name())))
        .collect();
    let purse = s.sim.purse(me);
    let coins = s.sim.ledger.balance(purse, Good::Coins);
    let grain = s.sim.ledger.balance(purse, Good::Grain);
    let wood = s.sim.ledger.balance(purse, Good::Firewood);
    let log: Vec<String> = ui.log.iter().cloned().collect();
    let typed = ui.typed.clone();
    commands.entity(body).despawn_children().with_children(|p| {
        p.spawn((Text::new(plain(format!("Talking with {name} — {} ({})", if a.kind == AgentKind::Visitor { "a visiting trader".to_string() } else { a.role_label() }, a.intent.activity.name()))), font(16.0), TextColor(Color::srgb(1.0, 0.85, 0.3))));
        p.spawn((Text::new(if log.is_empty() { "(say something, or pick below)".to_string() } else { log.join("\n") }), font(13.0)));
        if let Some(state) = pending {
            p.spawn((Text::new(format!("{name} {state}")), font(12.0), TextColor(Color::srgba(1.0, 1.0, 1.0, 0.6))));
        }
        p.spawn((Text::new(format!("Say: {typed}_   (Enter to speak, Esc to leave)")), font(14.0), TextColor(Color::srgb(0.7, 0.9, 1.0))));
        p.spawn(Node { flex_wrap: FlexWrap::Wrap, ..default() }).with_children(|row| {
            button(row, "Ask what they saw".into(), Choice::Ask);
            button(row, "Buy 3 grain (6 coins)".into(), Choice::Buy(Good::Grain));
            button(row, "Buy 3 firewood (6 coins)".into(), Choice::Buy(Good::Firewood));
            if grain >= 3 {
                button(row, "Sell 3 grain".into(), Choice::Sell(Good::Grain));
                button(row, "Give 3 grain".into(), Choice::Give(Good::Grain));
            }
            button(row, "Promise 3 grain by tomorrow noon".into(), Choice::Promise);
            for (c, label) in promises {
                button(row, label, Choice::Fulfill(c));
            }
            button(row, "Leave".into(), Choice::Close);
        });
        if !held.is_empty() {
            p.spawn((Text::new("Show or tell them:"), font(13.0), TextColor(Color::srgba(1.0, 1.0, 1.0, 0.7))));
            p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|col| {
                for (item, text) in held {
                    let short: String = text.chars().take(90).collect();
                    button(col, short, Choice::Show(item));
                }
            });
        }
        p.spawn((Text::new(format!("You carry {coins} coins, {grain} grain, {wood} firewood.")), font(12.0), TextColor(Color::srgba(1.0, 1.0, 1.0, 0.6))));
    });
}

#[allow(clippy::too_many_arguments)]
fn render_hud(ui: Res<SettlementUi>, s: Res<Settlement>, mut lines: ResMut<StatusLines>, reasoning: Option<Res<Reasoning>>, mut hud: Query<&mut Text, (With<HudText>, Without<AimText>)>, mut aim: Query<&mut Text, (With<AimText>, Without<HudText>)>) {
    let _cpu = facet::settlement::plugin::cpu_scope();
    let Some(me) = s.sim.player else { return };
    if let Some(r) = reasoning.as_deref() {
        lines.reasoning = r.status_line();
        lines.budget = r.scheduler.report(r.now());
    }
    if let Ok(mut t) = hud.single_mut() {
        let speed = format!("x{:.0}", s.sim.config.rate() * s.speed);
        let state = if s.paused { "  PAUSED" } else if s.backpressure { "  SAVING (paused)" } else { "" };
        let policy = match s.sim.escort_in_force() {
            Some(p) => format!("Council rule: {} (since {})", p.kind.name(), p.enacted.label()),
            None => "Council rule: normal visitor access".to_string(),
        };
        let lag = if s.telemetry.owed_steps > 2 { format!("  (sim behind by {} steps)", s.telemetry.owed_steps) } else { String::new() };
        let news: Vec<String> = ui.news.iter().rev().cloned().collect();
        let held = s.sim.held.get(&me).map_or(0, |h| h.len());
        **t = plain(format!(
            "{}  {speed}{state}{lag}\n{policy}\n{}\nYou know {held} things.  T talk | I search | J evidence | F2/F3 inspect | P pause | -/= speed | F9 fire\n{}{}",
            s.sim.now.label(),
            if news.is_empty() { String::new() } else { format!("News: {}", news.join("\n      ")) },
            lines.reasoning,
            if lines.persistence.is_empty() { String::new() } else { format!("\n{}", lines.persistence) }
        ));
    }
    if let Ok(mut t) = aim.single_mut() {
        **t = match ui.aimed.filter(|_| ui.talking.is_none()) {
            Some(a) => {
                let agent = s.sim.agent(a);
                let house = agent.household.and_then(|h| s.sim.groups.get(&h)).map(|g| format!(", {}", g.name)).unwrap_or_default();
                let what = if agent.kind == AgentKind::Visitor { "visiting trader".to_string() } else { agent.role_label() };
                let doing = if agent.intent.activity == Activity::Idle { String::new() } else { format!(" — {}", agent.intent.activity.name()) };
                let near = if s.sim.near(me, a) { "  [T to talk]" } else { "" };
                plain(format!("{} ({what}{house}){doing}{near}", s.sim.called(me, a)))
            }
            None => String::new(),
        };
    }
}

fn render_inspector(ui: Res<SettlementUi>, s: Res<Settlement>, lines: Res<StatusLines>, mut q: Query<(&mut Text, &mut Visibility), With<InspectText>>, mut frame: Local<u32>) {
    let _cpu = facet::settlement::plugin::cpu_scope();
    let Ok((mut text, mut vis)) = q.single_mut() else { return };
    let Some(view) = ui.view else {
        *vis = Visibility::Hidden;
        return;
    };
    *vis = Visibility::Inherited;
    *frame += 1;
    if *frame % 10 != 1 {
        return;
    }
    **text = plain(match view {
        View::Agent => ui.selected.map_or("nobody selected".into(), |a| format!("INSPECTOR — person (PageUp/PageDown to cycle, F2 to close)\n{}", inspect::agent_view(&s.sim, a, 14))),
        View::Town => s.sim.town.map_or(String::new(), |t| format!("INSPECTOR — town (F3 to close)\n{}", inspect::group_view(&s.sim, t))),
        View::Truth => inspect::truth_view(&s.sim),
        View::Budget => format!("INSPECTOR — reasoning budget (F6 to close)\n{}\n\nSocial CPU: last frames {:?} ms; owed steps {}; overruns {}; steps {}; inputs {}\nReducer: {:?}", lines.budget, s.telemetry.frame_ms.iter().rev().take(8).map(|v| (v * 100.0).round() / 100.0).collect::<Vec<_>>(), s.telemetry.owed_steps, s.telemetry.overruns, s.telemetry.steps, s.telemetry.inputs, s.sim.metrics),
    });
}
