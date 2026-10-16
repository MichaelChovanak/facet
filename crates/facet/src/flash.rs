//! Hit flash: a struck body (marked `Flashes`) glows white for a moment.
//! Bodies share their materials, so the flash swaps every opaque piece of
//! the body to one shared glowing material, and back.

use bevy::prelude::*;

use crate::combat::{CombatHit, CombatSet};

/// How long (s) a hit flash lasts.
const FLASH: f32 = 0.09;

/// This body flashes when hit.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Flashes;

/// Flashing for `left` more seconds; each swapped piece's own material.
#[derive(Component)]
struct Flashing {
    left: f32,
    pieces: Vec<(Entity, Handle<StandardMaterial>)>,
}

#[derive(Resource)]
struct FlashMaterial(Handle<StandardMaterial>);

pub struct FlashPlugin;

impl Plugin for FlashPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, setup).add_systems(Update, (flash_on_hit, fade).chain().after(CombatSet));
    }
}

fn setup(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    let m = materials.add(StandardMaterial { base_color: Color::WHITE, emissive: LinearRgba::rgb(1.4, 1.3, 1.2), perceptual_roughness: 0.9, ..default() });
    commands.insert_resource(FlashMaterial(m));
}

fn flash_on_hit(
    mut commands: Commands,
    mut hits: MessageReader<CombatHit>,
    flash: Res<FlashMaterial>,
    materials: Res<Assets<StandardMaterial>>,
    mut bodies: Query<Option<&mut Flashing>, With<Flashes>>,
    children: Query<&Children>,
    mut pieces: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    for hit in hits.read() {
        let Ok(flashing) = bodies.get_mut(hit.target) else { continue };
        if let Some(mut f) = flashing {
            f.left = FLASH;
            continue;
        }
        let mut swapped = Vec::new();
        for e in std::iter::once(hit.target).chain(children.iter_descendants(hit.target)) {
            let Ok(mut m) = pieces.get_mut(e) else { continue };
            // (Translucent pieces, like the rice hat's shroud, stay as they are.)
            if materials.get(&m.0).is_none_or(|s| s.alpha_mode != AlphaMode::Opaque) {
                continue;
            }
            swapped.push((e, m.0.clone()));
            m.0 = flash.0.clone();
        }
        commands.entity(hit.target).insert(Flashing { left: FLASH, pieces: swapped });
    }
}

fn fade(mut commands: Commands, time: Res<Time>, mut bodies: Query<(Entity, &mut Flashing)>, mut pieces: Query<&mut MeshMaterial3d<StandardMaterial>>) {
    for (e, mut f) in &mut bodies {
        f.left -= time.delta_secs();
        if f.left > 0.0 {
            continue;
        }
        for (piece, own) in f.pieces.drain(..) {
            if let Ok(mut m) = pieces.get_mut(piece) {
                m.0 = own;
            }
        }
        commands.entity(e).remove::<Flashing>();
    }
}
