//! The player's inventory on screen: the hotbar (always shown; 1-4 picks
//! the slot in hand), the inventory panel (Tab), and notices of what was
//! just gathered.
//!
//! In the panel the mouse is free: click an item, then a hotbar slot to put
//! it there (or hover an item and press 1-4). Clicking a slot with nothing
//! picked empties it (bare fists). Down the left is what you can craft
//! right now (recipes you lack the materials for are hidden): click one to
//! make it.

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use facet::FirstPerson;
use facet::inventory::{Gathered, HOTBAR, Inventory, Item, RECIPES};
use facet::player::CursorFree;

pub struct InventoryUiPlugin;

impl Plugin for InventoryUiPlugin {
    fn build(&self, app: &mut App) {
        // --inventory: start with the panel open (for screenshots).
        let open = std::env::args().any(|a| a == "--inventory");
        app.insert_resource(Panel { open, picked: None })
            .init_resource::<Notices>()
            .add_systems(Startup, spawn_ui)
            .add_systems(Update, (toggle_panel, pick_slot, click_items, click_slots, click_recipes, rebuild_lists, show_hotbar, show_panel, hover_recipes, notice).chain());
    }
}

const DIGITS: [KeyCode; HOTBAR] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4];
const SLOT: f32 = 68.0;
/// A notice stays this long (s) after its last pickup, the last part fading.
const NOTICE_LIFE: f32 = 2.5;

#[derive(Resource, Default)]
struct Panel {
    open: bool,
    /// The item clicked, waiting for a hotbar slot.
    picked: Option<Item>,
}

/// Recent pickups: (item, amount, seconds since the last of it).
#[derive(Resource, Default)]
struct Notices(Vec<(Item, u32, f32)>);

#[derive(Component)]
struct PanelRoot;
/// The Avatar's hotbar (hidden while the Core looks on: it has its own).
#[derive(Component)]
struct HotbarRoot;
#[derive(Component)]
struct ItemGrid;
#[derive(Component)]
struct CraftList;
/// Crafts `RECIPES[i]`.
#[derive(Component)]
struct CraftButton(usize);
#[derive(Component)]
struct ItemButton(Item);
#[derive(Component)]
struct SlotButton(usize);
#[derive(Component)]
struct SlotText(usize);
#[derive(Component)]
struct NoticeText;

fn font(size: f32) -> TextFont {
    TextFont { font_size: bevy::text::FontSize::Px(size), ..default() }
}

fn spawn_ui(mut commands: Commands) {
    // Hotbar: bottom center.
    commands
        .spawn((HotbarRoot, Node {
            position_type: PositionType::Absolute,
            bottom: px(12),
            left: percent(50),
            margin: UiRect::left(px(-(SLOT + 6.0) * HOTBAR as f32 * 0.5)),
            column_gap: px(6),
            ..default()
        }))
        .with_children(|bar| {
            for i in 0..HOTBAR {
                bar.spawn((
                    SlotButton(i),
                    Button,
                    Node { width: px(SLOT), height: px(SLOT), border: UiRect::all(px(2)), padding: UiRect::all(px(4)), ..default() },
                    BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.35)),
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
                ))
                .with_child((SlotText(i), Text::new(""), font(13.0)));
            }
        });
    // Pickup notices: above the hotbar, right of center.
    commands.spawn((
        NoticeText,
        Text::new(""),
        font(15.0),
        TextLayout::justify(Justify::Right),
        Node { position_type: PositionType::Absolute, right: px(16), bottom: px(100), ..default() },
    ));
    // The panel: centered, hidden until Tab.
    commands
        .spawn((
            PanelRoot,
            Node {
                position_type: PositionType::Absolute,
                left: percent(50),
                top: percent(18),
                width: px(800),
                margin: UiRect::left(px(-400)),
                padding: UiRect::all(px(14)),
                border: UiRect::all(px(2)),
                flex_direction: FlexDirection::Column,
                row_gap: px(10),
                ..default()
            },
            BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.4)),
            BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.85)),
            Visibility::Hidden,
        ))
        .with_children(|p| {
            p.spawn((Text::new("Inventory"), font(20.0)));
            p.spawn((
                Text::new("Click a recipe to craft it. Click an item, then a hotbar slot (or hover it and press 1-4); click a slot to empty it. Tab: close"),
                font(13.0),
                TextColor(Color::srgba(1.0, 1.0, 1.0, 0.65)),
            ));
            p.spawn(Node { column_gap: px(14), align_items: AlignItems::FlexStart, ..default() }).with_children(|row| {
                // Crafting: a column down the left.
                row.spawn(Node { width: px(230), flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }).with_children(|col| {
                    col.spawn((Text::new("Crafting"), font(16.0), TextColor(Color::srgb(1.0, 0.85, 0.3))));
                    col.spawn((CraftList, Node { flex_direction: FlexDirection::Column, row_gap: px(6), ..default() }));
                });
                row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(6), flex_grow: 1.0, ..default() }).with_children(|col| {
                    col.spawn((Text::new("Items"), font(16.0), TextColor(Color::srgb(1.0, 0.85, 0.3))));
                    col.spawn((ItemGrid, Node { flex_wrap: FlexWrap::Wrap, column_gap: px(8), row_gap: px(8), ..default() }));
                });
            });
        });
}

fn set_cursor(cursors: &mut Query<&mut CursorOptions>, free: bool) {
    for mut c in cursors.iter_mut() {
        c.grab_mode = if free { CursorGrabMode::None } else { CursorGrabMode::Locked };
        c.visible = free;
    }
}

/// Tab opens / closes the panel (freeing the mouse while it's open; Esc
/// closes it too).
fn toggle_panel(keys: Res<ButtonInput<KeyCode>>, mut panel: ResMut<Panel>, mut free: ResMut<CursorFree>, mut cursors: Query<&mut CursorOptions>) {
    let open = if keys.just_pressed(KeyCode::Tab) {
        !panel.open
    } else if keys.just_pressed(KeyCode::Escape) {
        false
    } else {
        return;
    };
    if open != panel.open {
        panel.open = open;
        panel.picked = None;
        free.0 = open;
        // Esc already lets the mouse go.
        if !keys.just_pressed(KeyCode::Escape) {
            set_cursor(&mut cursors, open);
        }
    }
}

/// 1-4: the slot in hand (panel closed), or put the hovered item there
/// (panel open).
fn pick_slot(keys: Res<ButtonInput<KeyCode>>, panel: Res<Panel>, items: Query<(&Interaction, &ItemButton)>, mut players: Query<(&mut Inventory, &FirstPerson)>) {
    let Ok((mut inv, fp)) = players.single_mut() else { return };
    // (The Core's view has its own slots.)
    if fp.idle {
        return;
    }
    for (slot, key) in DIGITS.into_iter().enumerate() {
        if !keys.just_pressed(key) {
            continue;
        }
        if !panel.open {
            inv.selected = slot;
        } else if let Some((_, b)) = items.iter().find(|(i, _)| **i != Interaction::None) {
            inv.assign(slot, Some(b.0));
        }
    }
}

fn click_items(mut panel: ResMut<Panel>, items: Query<(&Interaction, &ItemButton), Changed<Interaction>>) {
    for (i, b) in &items {
        if *i == Interaction::Pressed {
            panel.picked = if panel.picked == Some(b.0) { None } else { Some(b.0) };
        }
    }
}

fn click_slots(mut panel: ResMut<Panel>, slots: Query<(&Interaction, &SlotButton), Changed<Interaction>>, mut players: Query<&mut Inventory, With<FirstPerson>>) {
    let Ok(mut inv) = players.single_mut() else { return };
    for (i, s) in &slots {
        if *i == Interaction::Pressed && panel.open {
            inv.assign(s.0, panel.picked.take());
        }
    }
}

/// Click a recipe to craft it.
fn click_recipes(
    recipes: Query<(&Interaction, &CraftButton), Changed<Interaction>>,
    mut players: Query<(Entity, &mut Inventory), With<FirstPerson>>,
    mut gathered: MessageWriter<Gathered>,
) {
    let Ok((me, mut inv)) = players.single_mut() else { return };
    for (i, b) in &recipes {
        let recipe = &RECIPES[b.0];
        if *i == Interaction::Pressed && inv.craft(recipe) {
            gathered.write(Gathered { by: me, item: recipe.makes, amount: recipe.count });
        }
    }
}

fn hover_recipes(mut recipes: Query<(&Interaction, &mut BackgroundColor), With<CraftButton>>) {
    for (i, mut bg) in &mut recipes {
        bg.0 = Color::srgba(1.0, 1.0, 1.0, if *i == Interaction::None { 0.06 } else { 0.18 });
    }
}

/// Re-lay the crafting list and item grid whenever what's in them (or
/// what's picked) changes.
fn rebuild_lists(
    mut commands: Commands,
    panel: Res<Panel>,
    grid: Query<Entity, With<ItemGrid>>,
    crafts: Query<Entity, With<CraftList>>,
    players: Query<&Inventory, With<FirstPerson>>,
    mut shown: Local<Option<(Vec<(Item, u32)>, [Option<Item>; HOTBAR], Option<Item>)>>,
) {
    let (Ok(inv), Ok(grid), Ok(crafts)) = (players.single(), grid.single(), crafts.single()) else { return };
    let now = (inv.items.clone(), inv.hotbar, panel.picked);
    if shown.as_ref() == Some(&now) {
        return;
    }
    *shown = Some(now);
    commands.entity(crafts).despawn_children().with_children(|c| {
        let mut any = false;
        for (k, recipe) in RECIPES.iter().enumerate().filter(|(_, r)| inv.can_craft(r)) {
            any = true;
            let makes = if recipe.count > 1 { format!("{} x{}", recipe.makes.name(), recipe.count) } else { recipe.makes.name().to_string() };
            let needs = recipe.needs.iter().map(|(item, n)| format!("{n} {}", item.name())).collect::<Vec<_>>().join(", ");
            c.spawn((
                CraftButton(k),
                Button,
                Node { width: percent(100), flex_direction: FlexDirection::Column, border: UiRect::all(px(2)), padding: UiRect::all(px(6)), ..default() },
                BorderColor::all(Color::srgba(1.0, 0.85, 0.3, 0.5)),
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.06)),
            ))
            .with_children(|b| {
                b.spawn((Text::new(makes), font(15.0)));
                b.spawn((Text::new(needs), font(12.0), TextColor(Color::srgba(1.0, 1.0, 1.0, 0.6))));
            });
        }
        if !any {
            c.spawn((Text::new("Nothing you can make yet."), font(13.0), TextColor(Color::srgba(1.0, 1.0, 1.0, 0.6))));
        }
    });
    commands.entity(grid).despawn_children().with_children(|g| {
        if inv.items.is_empty() {
            g.spawn((Text::new("Nothing yet: break trees, dirt or stone to gather them."), font(14.0), TextColor(Color::srgba(1.0, 1.0, 1.0, 0.6))));
        }
        for &(item, n) in &inv.items {
            let slot = inv.hotbar.iter().position(|s| *s == Some(item));
            let picked = panel.picked == Some(item);
            let border = if picked { Color::srgb(1.0, 0.85, 0.3) } else { Color::srgba(1.0, 1.0, 1.0, 0.3) };
            let label = match slot {
                Some(k) => format!("{}  [{}]\n{}", item.name(), k + 1, n),
                None => format!("{}\n{}", item.name(), n),
            };
            g.spawn((
                ItemButton(item),
                Button,
                Node { width: px(124), height: px(52), border: UiRect::all(px(2)), padding: UiRect::all(px(6)), ..default() },
                BorderColor::all(border),
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, if picked { 0.18 } else { 0.06 })),
            ))
            .with_child((Text::new(label), font(14.0)));
        }
    });
}

fn show_hotbar(
    panel: Res<Panel>,
    players: Query<(&Inventory, &FirstPerson)>,
    mut root: Query<&mut Visibility, With<HotbarRoot>>,
    mut slots: Query<(&SlotButton, &Interaction, &mut BorderColor, &mut BackgroundColor)>,
    mut texts: Query<(&SlotText, &mut Text)>,
) {
    let Ok((inv, fp)) = players.single() else { return };
    if let Ok(mut v) = root.single_mut() {
        *v = if fp.idle { Visibility::Hidden } else { Visibility::Inherited };
    }
    for (s, interaction, mut border, mut bg) in &mut slots {
        let selected = s.0 == inv.selected;
        let hover = panel.open && *interaction != Interaction::None;
        *border = BorderColor::all(if selected {
            Color::srgb(1.0, 0.85, 0.3)
        } else if hover {
            Color::srgba(1.0, 1.0, 1.0, 0.8)
        } else {
            Color::srgba(1.0, 1.0, 1.0, 0.35)
        });
        bg.0 = Color::srgba(0.0, 0.0, 0.0, if selected { 0.6 } else { 0.45 });
    }
    for (s, mut text) in &mut texts {
        **text = match inv.hotbar[s.0] {
            Some(item) if item.weapon().is_some() => format!("{}\n{}", s.0 + 1, item.name()),
            Some(item) => format!("{}\n{}\n{}", s.0 + 1, item.name(), inv.count(item)),
            None => format!("{}\nfists", s.0 + 1),
        };
    }
}

fn show_panel(panel: Res<Panel>, mut root: Query<&mut Visibility, With<PanelRoot>>) {
    if let Ok(mut v) = root.single_mut() {
        *v = if panel.open { Visibility::Inherited } else { Visibility::Hidden };
    }
}

/// "+12 Wood": what the player just gathered, summed while it keeps coming.
fn notice(time: Res<Time>, mut gathered: MessageReader<Gathered>, players: Query<Entity, With<FirstPerson>>, mut notices: ResMut<Notices>, mut text: Query<(&mut Text, &mut TextColor), With<NoticeText>>) {
    let me = players.single().ok();
    for g in gathered.read() {
        if Some(g.by) != me {
            continue;
        }
        match notices.0.iter_mut().find(|(i, _, _)| *i == g.item) {
            Some((_, n, age)) => {
                *n += g.amount;
                *age = 0.0;
            }
            None => notices.0.push((g.item, g.amount, 0.0)),
        }
    }
    let dt = time.delta_secs();
    notices.0.retain_mut(|(_, _, age)| {
        *age += dt;
        *age < NOTICE_LIFE
    });
    let Ok((mut text, mut color)) = text.single_mut() else { return };
    **text = notices.0.iter().map(|(item, n, _)| format!("+{n} {}", item.name())).collect::<Vec<_>>().join("\n");
    // Fade with the freshest one.
    let freshest = notices.0.iter().map(|(_, _, a)| *a).fold(NOTICE_LIFE, f32::min);
    color.0 = Color::srgba(1.0, 0.95, 0.8, ((NOTICE_LIFE - freshest) / 0.6).min(1.0));
}
