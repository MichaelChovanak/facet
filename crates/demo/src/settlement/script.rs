//! Dev flags for unattended runs and screenshots (they drive the same UI
//! requests and inputs a player would):
//!
//! - `--settlement-speed X`: start at X times the configured rate.
//! - `--settlement-fire-at S`: start the fire S real seconds in (F9's input).
//! - `--settlement-talk NAME [--settlement-talk-at S]`: at S seconds (6),
//!   put the player beside NAME (first name), open the conversation panel
//!   and ask what they saw.
//! - `--settlement-view agent|town|truth|budget`: open an inspector view
//!   (on the person being talked to, if any).
//! - `--settlement-search-at S`: at S seconds, stand at the granary and
//!   search it (I).
//! - `--settlement-say TEXT`: a second after opening the panel, type TEXT
//!   and press Enter (a reasoning-backed reply).

use bevy::prelude::*;
use facet::FirstPerson;
use facet::settlement::events::{Action, Dev, Input, Source};
use facet::settlement::plugin::Settlement;

use super::ui::{SettlementUi, View};

fn arg<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::args().skip_while(|a| a != name).nth(1).and_then(|s| s.parse().ok())
}

#[derive(Resource, Default)]
pub struct Script {
    fired: bool,
    talked: bool,
    asked: bool,
    searched: bool,
    viewed: bool,
    said: bool,
}

pub fn install(app: &mut App) {
    app.init_resource::<Script>().add_systems(Update, run.before(facet::settlement::plugin::SettlementSet::Drive));
}

pub fn run(time: Res<Time>, mut script: ResMut<Script>, mut s: ResMut<Settlement>, mut ui: ResMut<SettlementUi>, mut players: Query<(&mut Transform, &mut FirstPerson)>) {
    let t = time.elapsed_secs();
    if let Some(x) = arg::<f32>("--settlement-speed") {
        s.speed = x;
    }
    if !script.fired && arg::<f32>("--settlement-fire-at").is_some_and(|at| t >= at) {
        script.fired = true;
        s.inbox.push_back(Input::Dev(Dev::TriggerFire));
    }
    if !script.searched
        && arg::<f32>("--settlement-search-at").is_some_and(|at| t >= at)
        && let Ok((mut tf, mut fp)) = players.single_mut()
        && let Some(granary) = s.sim.graph.first_of(facet::settlement::world::LocationKind::Granary)
    {
        script.searched = true;
        let p = s.sim.graph.pos(granary);
        tf.translation = Vec3::new(p[0] + 3.0, tf.translation.y, p[1] + 3.0);
        fp.yaw = std::f32::consts::FRAC_PI_4;
        if let Some(me) = s.sim.player {
            s.inbox.push_back(Input::Positions(vec![(me, [((p[0] + 1.0) * 10.0) as i32, ((p[1] + 1.0) * 10.0) as i32])]));
            s.inbox.push_back(Input::Act { actor: me, action: Action::Investigate, source: Source::Player, key: Some("script-search".into()) });
        }
    }
    if let Some(name) = arg::<String>("--settlement-talk") {
        let at = arg::<f32>("--settlement-talk-at").unwrap_or(6.0);
        let who = s.sim.agents.values().find(|a| a.name.split(' ').next() == Some(name.as_str())).map(|a| (a.id, a.pos));
        if let (false, Some((who, pos))) = (script.talked, who)
            && t >= at
            && let Ok((mut tf, mut fp)) = players.single_mut()
        {
            script.talked = true;
            // Stand 1.6 m south of them, facing them.
            tf.translation = Vec3::new(pos[0], tf.translation.y, pos[1] + 1.6);
            fp.yaw = 0.0;
            fp.pitch = -0.1;
            if let Some(me) = s.sim.player {
                s.inbox.push_back(Input::Positions(vec![(me, [(pos[0] * 10.0) as i32, ((pos[1] + 1.6) * 10.0) as i32])]));
            }
            ui.open_request = Some(who);
        }
        if script.talked && !script.asked && t >= at + 0.5 {
            if let (Some(me), Some(who)) = (s.sim.player, ui.talking) {
                s.inbox.push_back(Input::Act { actor: me, action: Action::AskTestimony { of: who }, source: Source::Player, key: Some("script-ask".into()) });
                ui.dirty = true;
            }
            script.asked = true;
        }
        if script.asked && !script.said && t >= at + 1.5 {
            script.said = true;
            if let (Some(me), Some(who), Some(words)) = (s.sim.player, ui.talking, arg::<String>("--settlement-say")) {
                s.inbox.push_back(Input::Act { actor: me, action: Action::Speak { to: who, words }, source: Source::Player, key: Some("script-say".into()) });
                ui.dirty = true;
            }
        }
    }
    if !script.viewed && let Some(v) = arg::<String>("--settlement-view") {
        script.viewed = true;
        ui.view = Some(match v.as_str() {
            "town" => View::Town,
            "truth" => View::Truth,
            "budget" => View::Budget,
            _ => View::Agent,
        });
        if ui.selected.is_none() {
            ui.selected = s.sim.agents.values().find(|a| a.kind == facet::settlement::world::AgentKind::Resident).map(|a| a.id);
        }
    }
    if let Some(who) = ui.talking {
        ui.selected = Some(who);
    }
}
