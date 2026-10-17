//! Models made in Blender: characters, creatures, props, weapons and items
//! (everything but the terrain and trees, which are grown in code). Built
//! in `art/subjects/<subject>/model/`, promoted to
//! `assets/models/<subject>.glb`; `assets/models/README.md` is the contract.
//!
//! A model loads as its glTF scene, turned to face -Z like everything else.
//! Each mesh is then made to look like the rest of Facet: every triangle
//! its own flat face, in its material's color with the same slight
//! per-face brightness jitter as `lowpoly`, on one shared matte material
//! (a glowing material keeps its glow). Every named node gets a [`Joint`]
//! holding its rest pose, and the model a [`ModelJoints`] index of them,
//! so code drives the bones by name, turning each from its rest pose in
//! the model's own axes ([`Joint::posed`]), whatever way Blender pointed
//! the bone.

use bevy::gltf::GltfAssetLabel;
use bevy::gltf::GltfLoaderSettings;
use bevy::gltf::convert_coordinates::GltfConvertCoordinates;
use bevy::mesh::VertexAttributeValues;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::world_serialization::{WorldAssetRoot, WorldInstanceReady};

use crate::lowpoly::hash;

pub struct ModelPlugin;

impl Plugin for ModelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Flattened>().add_systems(Update, flatten);
    }
}

/// The bones of a humanoid, by name: the joints the engine poses. Every
/// humanoid model has these (and may add more: a tail, a jaw, ears).
pub const HUMANOID: [&str; 15] = [
    "pelvis",
    "torso",
    "head",
    "upper_arm.L",
    "forearm.L",
    "hand.L",
    "upper_arm.R",
    "forearm.R",
    "hand.R",
    "thigh.L",
    "shin.L",
    "foot.L",
    "thigh.R",
    "shin.R",
    "foot.R",
];

/// The root of a spawned model.
#[derive(Component)]
pub struct Model;

/// A model's named nodes (its bones, and its parts), by name. Filled in
/// once the model has loaded; empty until then.
#[derive(Component, Default)]
pub struct ModelJoints(HashMap<String, Entity>);

impl ModelJoints {
    pub fn get(&self, name: &str) -> Option<Entity> {
        self.0.get(name).copied()
    }

    pub fn is_loaded(&self) -> bool {
        !self.0.is_empty()
    }
}

/// A named node of a model, with the pose it was modeled in.
#[derive(Component, Clone, Copy, Debug)]
pub struct Joint {
    /// Its rest transform (relative to its parent node).
    pub rest: Transform,
    /// Its rest orientation in the model's space (Facet's axes: -Z
    /// forward, +X right, +Y up), with every joint above it at rest.
    pub frame: Quat,
}

impl Joint {
    /// The local rotation that turns the joint by `turn` from its rest
    /// pose, `turn` given in the model's axes (as if everything above it
    /// were at rest; posed parents carry it along as usual). E.g. a hanging
    /// arm raised sideways: `Quat::from_rotation_z(a)` (+a swings it out
    /// to +X, the right), whichever way its bone happens to be rolled.
    pub fn posed(&self, turn: Quat) -> Quat {
        self.rest.rotation * self.frame.inverse() * turn * self.frame
    }
}

/// Spawn `assets/models/<name>.glb` at `transform`. Its joints are found
/// (and its meshes flattened) once it has loaded.
pub fn spawn_model(commands: &mut Commands, assets: &AssetServer, name: &str, transform: Transform) -> Entity {
    let scene = assets
        .load_builder()
        .with_settings(|s: &mut GltfLoaderSettings| {
            // glTF models face +Z; Facet's face -Z.
            s.convert_coordinates = Some(GltfConvertCoordinates { rotate_scene_entity: true, rotate_meshes: false });
            (s.load_cameras, s.load_lights, s.load_animations) = (false, false, false);
        })
        .load(GltfAssetLabel::Scene(0).from_asset(format!("models/{name}.glb")));
    commands
        .spawn((Name::new(format!("model {name}")), Model, ModelJoints::default(), WorldAssetRoot(scene), transform, Visibility::default()))
        .observe(index_joints)
        .id()
}

/// Waiting to be made flat.
#[derive(Component)]
struct Unflattened;

/// Once a model is in the world: note its named nodes, with their rest
/// poses, and queue its meshes for flattening.
fn index_joints(
    ready: On<WorldInstanceReady>,
    children: Query<&Children>,
    nodes: Query<(Option<&Name>, &Transform, &ChildOf)>,
    meshes: Query<(), With<Mesh3d>>,
    mut models: Query<&mut ModelJoints>,
    mut commands: Commands,
) {
    let root = ready.entity;
    let Ok(mut joints) = models.get_mut(root) else {
        return;
    };
    // Rest orientation in model space: every rotation from here up to
    // (not including) the model's root.
    let frame = |mut e: Entity| {
        let mut q = Quat::IDENTITY;
        while let Ok((_, tf, parent)) = nodes.get(e) {
            q = tf.rotation * q;
            e = parent.parent();
            if e == root {
                break;
            }
        }
        q
    };
    for e in children.iter_descendants(root) {
        if let Ok((Some(name), tf, _)) = nodes.get(e) {
            joints.0.insert(name.as_str().to_owned(), e);
            commands.entity(e).insert(Joint { rest: *tf, frame: frame(e) });
        }
        if meshes.contains(e) {
            commands.entity(e).insert(Unflattened);
        }
    }
}

/// Flat meshes made so far (each source mesh and material once, however
/// many models share them), and the materials they use.
#[derive(Resource, Default)]
struct Flattened {
    meshes: HashMap<(AssetId<Mesh>, AssetId<StandardMaterial>), Handle<Mesh>>,
    matte: Option<Handle<StandardMaterial>>,
    glowing: HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>,
}

fn flatten(
    mut commands: Commands,
    pending: Query<(Entity, &Mesh3d, &MeshMaterial3d<StandardMaterial>), With<Unflattened>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut done: ResMut<Flattened>,
) {
    for (e, mesh, material) in &pending {
        let key = (mesh.id(), material.id());
        let Some(source) = materials.get(&material.0).cloned() else {
            continue;
        };
        if !done.meshes.contains_key(&key) {
            let Some(flat) = meshes.get(&mesh.0).and_then(|m| flat_mesh(m, source.base_color.to_linear())) else {
                continue;
            };
            let handle = meshes.add(flat);
            done.meshes.insert(key, handle);
        }
        let flat = done.meshes[&key].clone();
        let glow = source.emissive.red + source.emissive.green + source.emissive.blue > 0.0;
        let look = if glow {
            let matte = matte(source.emissive);
            done.glowing.entry(material.id()).or_insert_with(|| materials.add(matte)).clone()
        } else {
            done.matte.get_or_insert_with(|| materials.add(matte(LinearRgba::BLACK))).clone()
        };
        commands.entity(e).insert((Mesh3d(flat), MeshMaterial3d(look))).remove::<Unflattened>();
    }
}

/// Facet's matte surface (as the humans'), colored by its vertices.
fn matte(emissive: LinearRgba) -> StandardMaterial {
    StandardMaterial { base_color: Color::WHITE, emissive, perceptual_roughness: 0.9, reflectance: 0.1, ..default() }
}

/// `mesh` with every triangle its own flat face, colored `color` (times
/// any vertex colors it has) and jittered a little in brightness face by
/// face, like `lowpoly`'s. `None` if it isn't a triangle list with
/// positions.
fn flat_mesh(mesh: &Mesh, color: LinearRgba) -> Option<Mesh> {
    if mesh.primitive_topology() != bevy::mesh::PrimitiveTopology::TriangleList {
        return None;
    }
    let mut flat = mesh.clone();
    flat.try_duplicate_vertices().ok()?;
    flat.remove_attribute(Mesh::ATTRIBUTE_UV_0);
    flat.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
    flat.compute_flat_normals();
    let positions = flat.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?.to_vec();
    let painted = match flat.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(c)) => Some(c.clone()),
        _ => None,
    };
    let mut colors = Vec::with_capacity(positions.len());
    for (k, tri) in positions.chunks(3).enumerate() {
        let center = tri.iter().map(|p| Vec3::from_array(*p)).sum::<Vec3>() / 3.0;
        let jitter = 1.0 + 0.05 * hash(center);
        for i in 0..tri.len() {
            let tint = painted.as_ref().map_or([1.0; 4], |c| c[3 * k + i]);
            colors.push([color.red * tint[0] * jitter, color.green * tint[1] * jitter, color.blue * tint[2] * jitter, color.alpha * tint[3]]);
        }
    }
    flat.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    Some(flat)
}

/// Most triangles a model may have (a character's whole body; the
/// procedural humans are ~5k).
pub const MAX_TRIANGLES: usize = 20_000;

#[cfg(test)]
mod tests {
    use super::*;

    /// What's wrong with a .glb (or .gltf) by the model contract
    /// (assets/models/README.md); empty if nothing.
    fn check(bytes: &[u8]) -> Vec<String> {
        let gltf = match gltf::Gltf::from_slice(bytes) {
            Ok(g) => g,
            Err(e) => return vec![format!("not a glTF file: {e}")],
        };
        let doc = &gltf.document;
        let mut problems = Vec::new();
        if doc.images().count() + doc.textures().count() > 0 {
            problems.push("has textures or images (flat colors only)".into());
        }
        // Names: every node named, no two alike (bones own the plain names).
        let mut names: Vec<&str> = Vec::new();
        for node in doc.nodes() {
            match node.name() {
                None | Some("") => problems.push(format!("node {} has no name", node.index())),
                Some(n) if names.contains(&n) => problems.push(format!("two nodes are named {n:?}")),
                Some(n) => names.push(n),
            }
        }
        // The scene at rest: bounds, triangles, rigid skinning.
        let Some(scene) = doc.default_scene().or_else(|| doc.scenes().next()) else {
            problems.push("no scene".into());
            return problems;
        };
        let (mut lo, mut hi, mut triangles) = (Vec3::MAX, Vec3::MIN, 0);
        let mut stack: Vec<(gltf::Node, Mat4)> = scene.nodes().map(|n| (n, Mat4::IDENTITY)).collect();
        while let Some((node, parent)) = stack.pop() {
            let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
            if let Some(mesh) = node.mesh() {
                for prim in mesh.primitives() {
                    if prim.mode() != gltf::mesh::Mode::Triangles {
                        problems.push(format!("{}: not triangles", mesh.name().unwrap_or("?")));
                    }
                    let count = prim.indices().map_or_else(|| prim.get(&gltf::Semantic::Positions).map_or(0, |a| a.count()), |a| a.count());
                    triangles += count / 3;
                    let b = prim.bounding_box();
                    for k in 0..8 {
                        let pick = |i: usize| if k >> i & 1 == 0 { b.min[i] } else { b.max[i] };
                        let p = world.transform_point3(Vec3::new(pick(0), pick(1), pick(2)));
                        (lo, hi) = (lo.min(p), hi.max(p));
                    }
                    let blob = gltf.blob.as_deref();
                    let reader = prim.reader(|buffer| if buffer.index() == 0 { blob } else { None });
                    if let Some(weights) = reader.read_weights(0) {
                        if weights.into_f32().any(|w| w.iter().filter(|&&x| x > 0.001).count() != 1) {
                            problems.push(format!("{}: bends between bones (rigid parts: each vertex on one bone)", mesh.name().unwrap_or("?")));
                        }
                    }
                }
            }
            stack.extend(node.children().map(|c| (c, world)));
        }
        if triangles > MAX_TRIANGLES {
            problems.push(format!("{triangles} triangles (at most {MAX_TRIANGLES})"));
        }
        let size = hi - lo;
        if triangles > 0 && !(0.02..40.0).contains(&size.max_element()) {
            problems.push(format!("{size:?} m across: not in meters?"));
        }
        // A humanoid: every engine bone, feet on the ground at the origin.
        if names.contains(&"pelvis") {
            for bone in HUMANOID {
                if !names.contains(&bone) {
                    problems.push(format!("humanoid without the bone {bone:?}"));
                }
            }
            if lo.y.abs() > 0.03 {
                problems.push(format!("feet at y = {:.3} m, not on the ground (0)", lo.y));
            }
            let center = (lo + hi) * 0.5;
            if center.x.abs() > 0.25 || center.z.abs() > 0.4 {
                problems.push(format!("not centered on the origin (center {center:?})"));
            }
        }
        problems
    }

    /// Every model in assets/models keeps the contract.
    #[test]
    fn models_meet_the_contract() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models");
        let mut failures = Vec::new();
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "glb") {
                let problems = check(&std::fs::read(&path).unwrap());
                if !problems.is_empty() {
                    failures.push(format!("{}:\n  {}", path.display(), problems.join("\n  ")));
                }
            }
        }
        assert!(failures.is_empty(), "models break the contract (assets/models/README.md):\n{}", failures.join("\n"));
    }

    /// The checker catches what it should: textures, nameless and
    /// doubled names, a humanoid missing bones.
    #[test]
    fn contract_catches_problems() {
        let bad = br#"{
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0, 1, 2]}],
            "nodes": [{"name": "pelvis"}, {"name": "pelvis"}, {}],
            "images": [{"uri": "skin.png"}]
        }"#;
        let problems = check(bad).join("\n");
        for expected in ["textures", "named \"pelvis\"", "has no name", "without the bone \"torso\""] {
            assert!(problems.contains(expected), "missed {expected:?} in:\n{problems}");
        }
    }

    /// A shared-vertex quad comes out as two flat faces, each one color
    /// (the material's, give or take the jitter), facing the way it's
    /// wound.
    #[test]
    fn flat_mesh_splits_and_colors_faces() {
        let mut quad = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, bevy::asset::RenderAssetUsages::default());
        quad.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.2], [0.0, 1.0, 0.0]]);
        quad.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4]);
        quad.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 4]);
        quad.insert_indices(bevy::mesh::Indices::U32(vec![0, 1, 2, 0, 2, 3]));
        let red = LinearRgba::new(0.8, 0.1, 0.1, 1.0);
        let flat = flat_mesh(&quad, red).unwrap();
        assert!(flat.indices().is_none());
        assert!(flat.attribute(Mesh::ATTRIBUTE_UV_0).is_none());
        let Some(VertexAttributeValues::Float32x4(colors)) = flat.attribute(Mesh::ATTRIBUTE_COLOR) else { panic!("no colors") };
        let normals = flat.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap().as_float3().unwrap();
        assert_eq!(colors.len(), 6);
        for face in 0..2 {
            let c = colors[3 * face];
            assert!(colors[3 * face..3 * face + 3].iter().all(|v| *v == c), "face {face} not one color");
            assert!((c[0] / red.red - 1.0).abs() <= 0.051 && c[1] < c[0], "face {face} color {c:?}");
            let n = Vec3::from_array(normals[3 * face]);
            assert!(n.z > 0.9 && normals[3 * face..3 * face + 3].iter().all(|m| Vec3::from_array(*m) == n));
        }
    }
}
