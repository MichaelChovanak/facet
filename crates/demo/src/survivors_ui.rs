//! The survivors game in the demo (`--survivors`, see `facet::survivors`):
//!
//! - Top: the experience bar across the screen, the level, how far up the
//!   valley you've got (and the furthest any run got), how long you've
//!   lasted, and kills.
//! - A level: the world stops and three attribute cards come up (each
//!   showing what it improves, now -> after); click one. The mouse is free
//!   while they're up.
//! - Under the crosshair: what you're aiming at, its level and health. The
//!   top line says what level monsters are where you stand.
//! - Round the crosshair, red marks point to what's close by off to the
//!   sides and behind (bigger and brighter the closer), and flash where a
//!   blow came from.
//! - Notices (top left): levels, special waves, gear found and worn.
//! - Dying: the run's summary; click (or R) to start again. Backspace
//!   gives up and starts again at any time.
//! - `--z -M` starts M m up the valley (the horde as it is there); `--time
//!   S` S seconds into the run (a little more horde); `--level N` gives N
//!   levels to choose for at the start (to try a later build). `--autopick` takes the
//!   first card every time and starts again at once after dying (for
//!   unattended runs: screenshots, benchmarks). `--bot` fights for you:
//!   it faces the nearest foe and slashes at it with the sword in hand,
//!   and prints how the run goes (levels, picks, deaths, frame times).
//!   `--march` has the bot walk as well (`FirstPerson::script`): up the
//!   middle of the valley, turning on whatever comes close. With
//!   `--headless` (see `headless`) that is a whole run with no window.

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use facet::combat::CombatHit;
use facet::inventory::{Gathered, Item};
use facet::player::CursorFree;
use facet::raid::{RaidNews, Raider};
use facet::stats::Health;
use facet::survivors::{Attribute, Choose, LevelUp, POINTS, Restart, Run, need};
use facet::waves::{Horde, WaveNews, Waves};
use facet::FirstPerson;

/// Seconds a notice stays up.
const NOTICE_TIME: f32 = 4.0;
/// Threat marks: how many, how far round the crosshair (px), and how near
/// a thing must be to show (m).
const MARKS: usize = 24;
const MARK_RING: f32 = 64.0;
const MARK_RANGE: f32 = 22.0;
/// Things within this angle of straight ahead (rad) are in view: no mark.
const IN_VIEW: f32 = 0.75;

pub struct SurvivorsUiPlugin;

impl Plugin for SurvivorsUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Notices>()
            .init_resource::<Blows>()
            .add_systems(Startup, (spawn_hud, spawn_marks, spawn_cards))
            .add_systems(Update, (start_late, hud, notices, cards, click_cards, summary, give_up, marks, aimed).chain())
            .add_systems(Update, bot.before(facet::combat::CombatSet).run_if(|| std::env::args().any(|a| a == "--bot")));
    }
}

#[derive(Resource, Default)]
struct Notices(Vec<(String, f32)>);

/// Recent blows on you: (where they came from, time left).
#[derive(Resource, Default)]
struct Blows(Vec<(Vec3, f32)>);

#[derive(Component)]
struct RunText;
#[derive(Component)]
struct XpFill;
#[derive(Component)]
struct NoticeText;
/// What you're aiming at (under the crosshair).
#[derive(Component)]
struct AimedText;
#[derive(Component)]
struct Mark(usize);
/// The cards' panel, and each card (by its place in the offer).
#[derive(Component)]
struct Cards;
#[derive(Component)]
struct Card(usize);
#[derive(Component)]
struct CardText(usize);
/// The end-of-run panel.
#[derive(Component)]
struct Summary;
#[derive(Component)]
struct SummaryText;

fn font(size: f32) -> TextFont {
    TextFont { font_size: bevy::text::FontSize::Px(size), ..default() }
}

fn spawn_hud(mut commands: Commands) {
    // The experience bar, along the top edge.
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, left: percent(20), width: percent(60), top: px(8), height: px(12), border: UiRect::all(px(1.5)), ..default() },
            BorderColor::all(Color::srgba(0.75, 0.9, 1.0, 0.7)),
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.4)),
        ))
        .with_children(|b| {
            b.spawn((XpFill, Node { width: percent(0), height: percent(100), ..default() }, BackgroundColor(Color::srgb(0.35, 0.75, 1.0))));
        });
    commands.spawn((
        RunText,
        Text::new(""),
        font(17.0),
        TextColor(Color::srgb(0.92, 0.97, 1.0)),
        TextLayout::justify(Justify::Center),
        Node { position_type: PositionType::Absolute, top: px(24), width: percent(100), justify_content: JustifyContent::Center, ..default() },
    ));
    commands.spawn((NoticeText, Text::new(""), font(15.0), TextColor(Color::srgb(1.0, 0.92, 0.7)), Node { position_type: PositionType::Absolute, left: px(12), top: px(12), ..default() }));
    commands.spawn((
        AimedText,
        Text::new(""),
        font(16.0),
        TextColor(Color::srgb(1.0, 0.9, 0.85)),
        TextLayout::justify(Justify::Center),
        Node { position_type: PositionType::Absolute, top: percent(56), width: percent(100), justify_content: JustifyContent::Center, ..default() },
    ));
}

fn spawn_marks(mut commands: Commands) {
    for i in 0..MARKS {
        commands.spawn((
            Mark(i),
            Node { position_type: PositionType::Absolute, width: px(8), height: px(8), border_radius: BorderRadius::MAX, ..default() },
            BackgroundColor(Color::NONE),
            Visibility::Hidden,
        ));
    }
}

fn spawn_cards(mut commands: Commands) {
    let card = |b: &mut ChildSpawnerCommands, i: usize| {
        b.spawn((
            Card(i),
            Button,
            Node { width: px(330), min_height: px(150), padding: UiRect::all(px(14)), border: UiRect::all(px(2)), flex_direction: FlexDirection::Column, ..default() },
            BorderColor::all(Color::srgba(0.8, 0.9, 1.0, 0.8)),
            BackgroundColor(Color::srgba(0.05, 0.08, 0.12, 0.92)),
        ))
        .with_children(|c| {
            c.spawn((CardText(i), Text::new(""), font(17.0), TextColor(Color::srgb(0.93, 0.97, 1.0))));
        });
    };
    commands
        .spawn((
            Cards,
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), justify_content: JustifyContent::Center, align_items: AlignItems::Center, column_gap: px(18), ..default() },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
            Visibility::Hidden,
        ))
        .with_children(|p| {
            for i in 0..3 {
                card(p, i);
            }
        });
    commands
        .spawn((
            Summary,
            Button,
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
            BackgroundColor(Color::srgba(0.12, 0.0, 0.0, 0.55)),
            Visibility::Hidden,
        ))
        .with_children(|p| {
            p.spawn((SummaryText, Text::new(""), font(26.0), TextColor(Color::srgb(1.0, 0.92, 0.88)), TextLayout::justify(Justify::Center)));
        });
}

fn clock(t: f32) -> String {
    format!("{}:{:02}", (t / 60.0) as u32, (t % 60.0) as u32)
}

/// --time S: S seconds into the run; --level N: N levels to choose for.
fn start_late(mut waves: ResMut<Waves>, mut run: ResMut<Run>, mut done: Local<bool>) {
    if *done || !waves.running {
        return;
    }
    *done = true;
    if let Some(t) = arg_f32("--time") {
        waves.time = t;
        run.time = t;
    }
    if let Some(n) = arg_f32("--level") {
        for _ in 0..n as u32 {
            let next = need(run.level);
            run.gain(next);
        }
    }
}

fn hud(run: Res<Run>, waves: Res<Waves>, horde: Query<(), Or<(With<Horde>, With<Raider>)>>, mut text: Query<&mut Text, With<RunText>>, mut fill: Query<&mut Node, With<XpFill>>) {
    if let Ok(mut node) = fill.single_mut() {
        node.width = percent((run.xp / need(run.level)).min(1.0) * 100.0);
    }
    let Ok(mut text) = text.single_mut() else { return };
    let (next, wait) = waves.next_special();
    let best = if run.farthest > 0.0 { format!(" (best {:.0} m)", run.farthest) } else { String::new() };
    **text = format!(
        "Level {}   {:.0} m up the valley{best} (monsters Lv {})   {}   {} kills   {} about\nnext: {} in {:.0} m",
        run.level,
        run.furthest,
        facet::waves::level_at(run.furthest),
        clock(run.time),
        run.kills,
        horde.iter().count(),
        next.name(),
        wait.max(0.0)
    );
}

#[allow(clippy::too_many_arguments)]
fn notices(
    time: Res<Time<Real>>,
    mut notices: ResMut<Notices>,
    mut levels: MessageReader<LevelUp>,
    mut waves: MessageReader<WaveNews>,
    mut raids: MessageReader<RaidNews>,
    mut gathered: MessageReader<Gathered>,
    players: Query<&facet::equipment::Equipment, With<FirstPerson>>,
    mut text: Query<&mut Text, With<NoticeText>>,
) {
    for l in levels.read() {
        notices.0.push((format!("Level {}!", l.0), NOTICE_TIME));
    }
    for w in waves.read() {
        notices.0.push((format!("Here comes {} ({})", w.special.name(), w.count), NOTICE_TIME));
    }
    for r in raids.read() {
        if let RaidNews::Coming(n) = r {
            notices.0.push((format!("{n} heroes are hunting you"), NOTICE_TIME));
        }
    }
    let worn = players.single().ok();
    for g in gathered.read() {
        let Item::Gear(gear) = g.item else { continue };
        let on = worn.is_some_and(|w| w.worn[gear.slot()] == Some(gear));
        let what = gear.bonus().describe();
        notices.0.push((format!("Found {} ({what}){}", gear.name(), if on { ", worn" } else { ": Tab to wear" }), NOTICE_TIME));
    }
    let dt = time.delta_secs();
    notices.0.retain_mut(|(_, t)| {
        *t -= dt;
        *t > 0.0
    });
    let start = notices.0.len().saturating_sub(8);
    if let Ok(mut text) = text.single_mut() {
        **text = notices.0[start..].iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>().join("\n");
    }
}

fn set_cursor(cursors: &mut Query<&mut CursorOptions>, free: bool) {
    for mut c in cursors.iter_mut() {
        c.grab_mode = if free { CursorGrabMode::None } else { CursorGrabMode::Locked };
        c.visible = free;
    }
}

/// The cards: shown (and the mouse freed) while there's an offer.
fn cards(
    run: Res<Run>,
    mut free: ResMut<CursorFree>,
    mut cursors: Query<&mut CursorOptions>,
    mut panel: Query<&mut Visibility, With<Cards>>,
    mut cards: Query<(&Card, &mut Visibility, &Interaction, &mut BorderColor), Without<Cards>>,
    mut texts: Query<(&CardText, &mut Text)>,
    players: Query<(&facet::stats::Stats, Option<&facet::equipment::Equipment>), With<FirstPerson>>,
    mut was: Local<bool>,
) {
    let up = run.offer.is_some() || run.over;
    if up != *was {
        *was = up;
        free.0 = up;
        set_cursor(&mut cursors, up);
    }
    let Ok(mut panel) = panel.single_mut() else { return };
    let Some(offer) = run.offer.as_ref() else {
        *panel = Visibility::Hidden;
        return;
    };
    *panel = Visibility::Inherited;
    for (card, mut vis, i, mut border) in &mut cards {
        *vis = if card.0 < offer.len() { Visibility::Inherited } else { Visibility::Hidden };
        let hot = *i != Interaction::None;
        *border = BorderColor::all(if hot { Color::srgb(1.0, 0.85, 0.4) } else { Color::srgba(0.8, 0.9, 1.0, 0.8) });
    }
    for (t, mut text) in &mut texts {
        let Some(&u) = offer.get(t.0) else { continue };
        let Ok((s, worn)) = players.single() else { continue };
        let s = facet::stats::effective(s, worn);
        **text = format!("{} +{}\n{}\n{} {} -> {}\n\n{}", u.name(), POINTS, u.role(), u.short(), u.of(&s), u.of(&s) + POINTS, u.describe(&s));
    }
}

fn click_cards(run: Res<Run>, cards: Query<(&Card, &Interaction), Changed<Interaction>>, mut choose: MessageWriter<Choose>, mut restart: MessageWriter<Restart>) {
    if std::env::args().any(|a| a == "--autopick") {
        if run.offer.is_some() {
            choose.write(Choose(0));
        } else if run.over {
            restart.write(Restart);
        }
    }
    if run.offer.is_none() {
        return;
    }
    for (card, i) in &cards {
        if *i == Interaction::Pressed {
            choose.write(Choose(card.0));
        }
    }
}

/// The run's end: what you did; click (or R) to go again.
fn summary(
    run: Res<Run>,
    keys: Res<ButtonInput<KeyCode>>,
    mut panel: Query<(&mut Visibility, &Interaction), With<Summary>>,
    mut text: Query<&mut Text, With<SummaryText>>,
    mut restart: MessageWriter<Restart>,
) {
    let Ok((mut vis, i)) = panel.single_mut() else { return };
    if !run.over {
        *vis = Visibility::Hidden;
        return;
    }
    *vis = Visibility::Inherited;
    if let Ok(mut text) = text.single_mut() {
        let build: Vec<String> = Attribute::ALL.iter().filter(|a| run.taken[**a as usize] > 0).map(|a| format!("{} +{}", a.short(), run.taken[*a as usize] * POINTS)).collect();
        let best = if run.furthest > run.farthest { "a new best!".to_string() } else { format!("best {:.0} m", run.farthest) };
        **text = format!(
            "You fell\n\n{:.0} m up the valley ({best}) in {}   level {}   {} kills\n{}\n\nClick or R to go again",
            run.furthest,
            clock(run.time),
            run.level,
            run.kills,
            if build.is_empty() { "no upgrades".to_string() } else { build.join(", ") }
        );
    }
    if *i == Interaction::Pressed || keys.just_pressed(KeyCode::KeyR) {
        restart.write(Restart);
    }
}

/// Backspace: give up and start again.
fn give_up(keys: Res<ButtonInput<KeyCode>>, run: Res<Run>, mut restart: MessageWriter<Restart>) {
    if keys.just_pressed(KeyCode::Backspace) && !run.over && run.offer.is_none() {
        restart.write(Restart);
    }
}

/// Red marks round the crosshair for what's close off to the sides and
/// behind, and for where blows came from.
#[allow(clippy::too_many_arguments)]
fn marks(
    time: Res<Time<Real>>,
    windows: Query<&Window>,
    mut blows: ResMut<Blows>,
    mut hits: MessageReader<CombatHit>,
    players: Query<(Entity, &FirstPerson, &GlobalTransform)>,
    foes: Query<(&GlobalTransform, &Health), Or<(With<Horde>, With<Raider>)>>,
    mut marks: Query<(&Mark, &mut Node, &mut BackgroundColor, &mut Visibility)>,
) {
    let (Ok(window), Ok((me, fp, tf))) = (windows.single(), players.single()) else { return };
    let here = tf.translation();
    for h in hits.read() {
        if h.target == me {
            blows.0.push((h.from, 0.7));
        }
    }
    let dt = time.delta_secs();
    blows.0.retain_mut(|(_, t)| {
        *t -= dt;
        *t > 0.0
    });
    let fwd = Vec2::new(-fp.yaw.sin(), -fp.yaw.cos());
    // Bearing from straight ahead (rad, clockwise: right is +).
    let bearing = |at: Vec3| {
        let to = (at - here).xz().normalize_or_zero();
        fwd.perp_dot(to).atan2(fwd.dot(to))
    };
    // (bearing, how strong 0..1, a blow)
    let mut shown: Vec<(f32, f32, bool)> = blows.0.iter().map(|(from, t)| (bearing(*from), (t / 0.7).min(1.0), true)).collect();
    let mut near: Vec<(f32, f32)> = foes
        .iter()
        .filter(|(_, h)| h.alive())
        .map(|(ftf, _)| (bearing(ftf.translation()), ftf.translation().distance(here)))
        .filter(|(b, d)| *d < MARK_RANGE && b.abs() > IN_VIEW)
        .collect();
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    shown.extend(near.iter().map(|&(b, d)| (b, 1.0 - d / MARK_RANGE, false)));
    let (cx, cy) = (window.width() * 0.5, window.height() * 0.5);
    for (m, mut node, mut color, mut vis) in &mut marks {
        let Some(&(b, strength, blow)) = shown.get(m.0) else {
            *vis = Visibility::Hidden;
            continue;
        };
        *vis = Visibility::Inherited;
        let size = if blow { 16.0 } else { 6.0 + 8.0 * strength };
        let ring = MARK_RING + if blow { 12.0 } else { 0.0 };
        node.left = px(cx + b.sin() * ring - size * 0.5);
        node.top = px(cy - b.cos() * ring - size * 0.5);
        node.width = px(size);
        node.height = px(size);
        color.0 = if blow { Color::srgba(1.0, 0.85, 0.3, 0.4 + 0.6 * strength) } else { Color::srgba(1.0, 0.15, 0.1, 0.25 + 0.65 * strength) };
    }
}

fn arg_f32(name: &str) -> Option<f32> {
    std::env::args().skip_while(|a| a != name).nth(1).and_then(|s| s.parse().ok())
}

/// --bot: stand and fight. Face the nearest foe and slash across it, over
/// and over (wind the hand out right, grip, sweep through to the left: a
/// technique slash), and print how the run goes.
#[allow(clippy::too_many_arguments)]
/// How near a foe must be for a marching bot to turn on it (m).
const MARCH_NOTICE: f32 = 14.0;
/// How long a marching bot keeps at a fight in which nothing lands (s).
const MARCH_PATIENCE: f32 = 6.0;

fn bot(
    time: Res<Time>,
    real: Res<Time<Real>>,
    run: Res<Run>,
    mut combat: ResMut<facet::combat::Combat>,
    mut players: Query<(&mut FirstPerson, &GlobalTransform)>,
    foes: Query<&GlobalTransform, Or<(With<Horde>, With<Raider>)>>,
    horde: Query<(), Or<(With<Horde>, With<Raider>)>>,
    mut levels: MessageReader<LevelUp>,
    mut hits: MessageReader<CombatHit>,
    mut landed: Local<(u32, u32, f32)>,
    mut t: Local<f32>,
    mut frames: Local<Vec<f32>>,
    mut was_over: Local<bool>,
    mut stuck: Local<(Vec3, f32)>,
    mut stale: Local<(u32, f32, f32)>,
) {
    for l in levels.read() {
        println!("BOT {} level {} ({} kills, {} about)", clock(run.time), l.0, run.kills, horde.iter().count());
    }
    if run.over && !*was_over {
        let build: Vec<String> = Attribute::ALL.iter().filter(|a| run.taken[**a as usize] > 0).map(|a| format!("{} +{}", a.short(), run.taken[*a as usize] * POINTS)).collect();
        println!("BOT died at {}: level {}, {} kills; {}", clock(run.time), run.level, run.kills, build.join(", "));
    }
    *was_over = run.over;
    let me = players.single().ok().map(|(_, tf)| tf.translation());
    for h in hits.read() {
        if h.by.is_some() {
            landed.0 += 1;
        } else {
            landed.1 += 1;
        }
    }
    landed.2 = foes.iter().filter_map(|f| me.map(|m| f.translation().distance(m))).fold(f32::MAX, f32::min);
    frames.push(real.delta_secs() * 1e3);
    if frames.len() >= 600 {
        let mut v = std::mem::take(&mut *frames);
        v.sort_by(f32::total_cmp);
        println!("BOT {} frames: avg {:.1} ms, p99 {:.1} ms, worst {:.1} ms; {} about, nearest {:.1} m; blows struck {}, taken {}; {:?}", clock(run.time), v.iter().sum::<f32>() / v.len() as f32, v[v.len() * 99 / 100], v[v.len() - 1], horde.iter().count(), landed.2, landed.0, landed.1, combat.swing);
    }
    let Ok((mut fp, tf)) = players.single_mut() else { return };
    let eye = tf.translation() + Vec3::Y * 1.5;
    let dt = time.delta_secs();
    let foe = foes.iter().map(|f| f.translation()).min_by(|a, b| a.distance(eye).total_cmp(&b.distance(eye)));
    // --march: it walks too. Up the middle of the valley while nothing is
    // close, at whatever comes within MARCH_NOTICE, and it stands to fight.
    let march = std::env::args().any(|a| a == "--march");
    // A fight where no blow lands either way for MARCH_PATIENCE s (the foe
    // is down a pit, up a ledge, behind a trunk) is left behind: it walks
    // on for a few seconds before it looks at anything again.
    let blows = landed.0 + landed.1;
    if blows != stale.0 || foe.is_none_or(|f| f.distance(eye) > combat.range() + 1.0) {
        *stale = (blows, 0.0, stale.2);
    }
    stale.1 += dt;
    if march && stale.1 > MARCH_PATIENCE {
        *stale = (blows, 0.0, 4.0);
    }
    stale.2 = (stale.2 - dt).max(0.0);
    let foe = foe.filter(|f| !march || (stale.2 <= 0.0 && f.distance(eye) < MARCH_NOTICE));
    if march {
        let gap = foe.map(|f| (f - tf.translation()).xz().length());
        let input = match gap {
            _ if run.over => Vec2::ZERO,
            Some(g) if g < combat.range() + 0.6 => Vec2::ZERO,
            _ => Vec2::Y,
        };
        // Walking but getting nowhere (a pit its own slashes dug, a rock, a
        // trunk): jump, and again each half second until it's moving.
        let here = tf.translation();
        stuck.1 = if input == Vec2::ZERO || here.distance(stuck.0) > 1.5 * dt { 0.0 } else { stuck.1 + dt };
        stuck.0 = here;
        let jump = stuck.1 > 0.5;
        if jump {
            stuck.1 = 0.0;
        }
        fp.script = Some(facet::player::Moves { input, jump, ..default() });
    }
    let Some(foe) = foe else {
        combat.script = Some(facet::combat::ScriptedInput { mouse: Vec2::ZERO, lmb: false, rmb: false });
        if march {
            let ahead = tf.translation().z - 8.0;
            let to = Vec3::new(facet::generate::valley_center(ahead), 0.0, ahead) - tf.translation();
            let turn = ((-to.x).atan2(-to.z) - fp.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            fp.yaw += turn.clamp(-3.0 * dt, 3.0 * dt);
            fp.pitch = -0.1;
        }
        return;
    };
    // Face it (turning fast, not at once), looking at its middle.
    let to = foe + Vec3::Y * 0.4 - eye;
    let yaw = (-to.x).atan2(-to.z);
    let turn = (yaw - fp.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    fp.yaw += turn.clamp(-6.0 * dt, 6.0 * dt);
    // (Never steeply down: slashes would dig the ground out from under it.)
    // (A marching bot looks further down: it meets small slimes, which a
    // level slash passes over.)
    fp.pitch = to.y.atan2(to.xz().length()).clamp(if march { -1.1 } else { -0.2 }, 0.4);
    // Close enough to slash (STR projects it further): wind out, sweep.
    *t = (*t + dt) % 0.9;
    let near = to.length() < combat.range() + 1.5;
    let speed = 0.55 / facet::combat::HAND_SENSITIVITY * dt;
    combat.script = Some(match *t {
        _ if !near => facet::combat::ScriptedInput { mouse: -combat.hand_offset / facet::combat::HAND_SENSITIVITY * 0.1, lmb: false, rmb: false },
        t if t < 0.35 => facet::combat::ScriptedInput { mouse: Vec2::new(1.2, 0.0) * speed, lmb: false, rmb: false },
        t if t < 0.75 => facet::combat::ScriptedInput { mouse: Vec2::new(-2.2, 0.0) * speed, lmb: true, rmb: false },
        _ => facet::combat::ScriptedInput { mouse: Vec2::ZERO, lmb: false, rmb: false },
    });
}

/// What you're aiming at (the monster nearest the crosshair's line, within
/// a few degrees and 50 m): its breed, level and health.
fn aimed(
    players: Query<(&FirstPerson, &Transform)>,
    monsters: Query<(&facet::bestiary::Level, &Health, &GlobalTransform, &facet::combat::Hittable)>,
    mut text: Query<&mut Text, With<AimedText>>,
) {
    let (Ok((fp, feet)), Ok(mut text)) = (players.single(), text.single_mut()) else { return };
    let eye = fp.eye(feet);
    let (from, dir) = (eye.translation(), fp.look_dir());
    let aimed = monsters
        .iter()
        .filter(|(_, h, ..)| h.alive())
        .filter_map(|(l, h, tf, hit)| {
            let to = hit.center(tf.translation()) - from;
            let d = to.length();
            // (Off the line by less than its own size, or 4 degrees.)
            let off = to.normalize_or_zero().angle_between(dir);
            (d < 50.0 && off < (hit.radius / d.max(0.1)).atan().max(0.07)).then_some((l, h, d))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2));
    let new = aimed.map_or(String::new(), |(l, h, _)| format!("{} Lv {}   {:.0}/{:.0}", l.breed.name(), l.level, h.current, h.max));
    if **text != new {
        **text = new;
    }
}
