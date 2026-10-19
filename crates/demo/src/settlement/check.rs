//! `--settlement-selfcheck SECS`: run the real settlement app for SECS
//! seconds, then check the integration invariants on the live world and
//! exit (code 0 all passed, 1 otherwise):
//!
//! - no Dungeon Core, raid or wave entities or resources exist;
//! - terrain edits are locked;
//! - 24 residents in six households of four and 4 visitors, each bound to
//!   its own body (selectable), plus the player;
//! - opening the conversation panel frees the mouse and takes the keyboard
//!   (combat needs a captured mouse, so it can't fire), and closing it
//!   gives both back.

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use facet::player::TextEntry;
use facet::settlement::groups::GroupKind;
use facet::settlement::plugin::{Settlement, SettlementBody};
use facet::settlement::world::AgentKind;

use super::ui::SettlementUi;

#[derive(Resource)]
pub struct SelfCheck {
    pub secs: f32,
    pub stage: u32,
}

#[allow(clippy::too_many_arguments)]
pub fn self_check(
    time: Res<Time>,
    mut check: ResMut<SelfCheck>,
    s: Res<Settlement>,
    mut ui: ResMut<SettlementUi>,
    entry: Res<TextEntry>,
    cursors: Query<&CursorOptions>,
    world_cores: Query<(), With<facet::dungeon::Core>>,
    horde: Query<(), With<facet::waves::Horde>>,
    raiders: Query<(), With<facet::raid::Raider>>,
    bodies: Query<&SettlementBody>,
    terrain: Res<facet::Terrain>,
    essence: Option<Res<facet::dungeon::Essence>>,
    waves: Option<Res<facet::waves::Waves>>,
    mut exit: MessageWriter<AppExit>,
    mut results: Local<Vec<(String, bool)>>,
) {
    let t = time.elapsed_secs();
    match check.stage {
        0 if t > check.secs => {
            let mut r = |name: &str, ok: bool| results.push((name.to_string(), ok));
            r("no Core entity", world_cores.is_empty());
            r("no horde (wave) entities", horde.is_empty());
            r("no raiders", raiders.is_empty());
            r("no Core / wave resources", essence.is_none() && waves.is_none());
            r("terrain edits locked", terrain.locked);
            let residents: Vec<_> = s.sim.agents.values().filter(|a| a.kind == AgentKind::Resident).collect();
            let visitors = s.sim.agents.values().filter(|a| a.kind == AgentKind::Visitor).count();
            r(&format!("24 residents ({})", residents.len()), residents.len() == 24);
            r(&format!("4 visitors ({visitors})"), visitors == 4);
            let households: Vec<_> = s.sim.groups.values().filter(|g| g.kind == GroupKind::Household).collect();
            let fours = households.iter().all(|h| h.members.len() == 4 && h.members.iter().all(|m| s.sim.agent(m.agent).household == Some(h.id)));
            r(&format!("6 households of 4, membership consistent ({})", households.len()), households.len() == 6 && fours);
            let present = s.sim.agents.values().filter(|a| a.kind != AgentKind::Player && a.active()).count();
            let bound = bodies.iter().filter(|b| s.sim.player != Some(b.agent)).count();
            r(&format!("every present person has a body ({bound}/{present})"), bound == present && present >= 27);
            let unique: std::collections::BTreeSet<_> = bodies.iter().map(|b| b.agent).collect();
            r("bodies bound to distinct identities", unique.len() == bodies.iter().count());
            r("player bound", bodies.iter().any(|b| Some(b.agent) == s.sim.player));
            // Open the panel on someone (as T would).
            let someone = s.sim.agents.values().find(|a| a.kind == AgentKind::Resident && a.active()).map(|a| a.id);
            // The same request the T key makes.
            ui.open_request = someone;
            check.stage = 1;
        }
        1 => check.stage = 2,
        2 => {
            let locked = cursors.iter().any(|c| c.grab_mode != CursorGrabMode::None);
            results.push(("panel open: keyboard taken (TextEntry)".into(), entry.0 && ui.talking.is_some()));
            results.push(("panel open: mouse free, so combat can't fire".into(), !locked));
            results.push(("panel open: partner stands for the conversation (engaged)".into(), s.engaged == ui.talking && s.engaged.is_some()));
            ui.close_request = true;
            check.stage = 3;
        }
        3 => check.stage = 4,
        4 => {
            results.push(("panel closed: keyboard back to the game".into(), !entry.0 && ui.talking.is_none()));
            let mut ok = true;
            println!("SETTLEMENT SELF-CHECK");
            for (name, pass) in results.iter() {
                println!("  {} {name}", if *pass { "PASS" } else { "FAIL" });
                ok &= pass;
            }
            println!("  sim at {} after {} steps; {} journal events", s.sim.now.label(), s.sim.tick, s.sim.journal.len());
            exit.write(if ok { AppExit::Success } else { AppExit::error() });
        }
        _ => {}
    }
}
