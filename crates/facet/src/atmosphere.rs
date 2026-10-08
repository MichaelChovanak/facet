//! Sky, sun and fog tuned for flat-shaded low-poly terrain: one strong sun
//! (so facets separate clearly), a cool ambient fill, and fog that fades
//! into the sky color just before the streaming edge hides the world's end.

use bevy::light::{CascadeShadowConfigBuilder, GlobalAmbientLight};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;

use crate::field::CHUNK;
use crate::player::FirstPersonCamera;
use crate::terrain::{Terrain, TerrainConfig};

#[derive(Resource, Clone)]
pub struct Atmosphere {
    pub sky: Color,
    pub sun_color: Color,
    pub sun_lux: f32,
    /// Direction the sunlight travels.
    pub sun_dir: Vec3,
    pub ambient: Color,
    pub ambient_brightness: f32,
}

impl Default for Atmosphere {
    fn default() -> Self {
        Self {
            sky: Color::srgb(0.62, 0.78, 0.92),
            sun_color: Color::srgb(1.0, 0.95, 0.85),
            sun_lux: 13000.0,
            sun_dir: Vec3::new(-0.45, -0.75, -0.35).normalize(),
            ambient: Color::srgb(0.75, 0.85, 1.0),
            ambient_brightness: 650.0,
        }
    }
}

pub struct AtmospherePlugin;

impl Plugin for AtmospherePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Atmosphere>()
            .add_systems(Startup, spawn_sun)
            .add_systems(Update, fog_on_new_cameras);
    }
}

/// Render layer for meshes that cast shadows but aren't drawn: cameras
/// see layer 0 only, the sun both.
pub const SHADOW_ONLY_LAYER: usize = 1;

fn spawn_sun(mut commands: Commands, atmo: Res<Atmosphere>) {
    commands.insert_resource(ClearColor(atmo.sky));
    commands.insert_resource(GlobalAmbientLight {
        color: atmo.ambient,
        brightness: atmo.ambient_brightness,
        ..default()
    });
    commands.spawn((
        Name::new("sun"),
        DirectionalLight {
            color: atmo.sun_color,
            illuminance: atmo.sun_lux,
            shadow_maps_enabled: true,
            ..default()
        },
        // Every cascade redraws the shadow casters in its slice, so keep
        // them few and short: past ~110 m the fog has taken over anyway.
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            minimum_distance: 0.1,
            first_cascade_far_bound: 14.0,
            maximum_distance: 110.0,
            ..default()
        }
        .build(),
        Transform::default().looking_to(atmo.sun_dir, Vec3::Y),
        // The sun also shadows meshes no camera draws (the first-person
        // player's head).
        bevy::camera::visibility::RenderLayers::from_layers(&[0, SHADOW_ONLY_LAYER]),
    ));
}

/// Give every first-person camera fog that ends at the streaming radius.
fn fog_on_new_cameras(
    mut commands: Commands,
    atmo: Res<Atmosphere>,
    terrain: Res<Terrain>,
    config: Res<TerrainConfig>,
    cams: Query<Entity, (Added<FirstPersonCamera>, Without<DistanceFog>)>,
) {
    // Stop half a chunk short of the load edge so pop-in hides in the fog.
    let edge = config.view_distance - 0.5 * CHUNK as f32 * terrain.voxel_size();
    for cam in &cams {
        commands.entity(cam).insert(DistanceFog {
            color: atmo.sky,
            directional_light_color: atmo.sun_color.with_alpha(0.35),
            directional_light_exponent: 24.0,
            falloff: FogFalloff::Linear { start: edge * 0.35, end: edge },
        });
    }
}
