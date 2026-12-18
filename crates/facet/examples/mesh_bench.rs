//! Single-threaded CPU benchmark for meshing the same planted 8 m cube
//! at several resolutions. Run with `cargo run -p facet --release --example mesh_bench`.
//! Generation, loading and hashing are outside the timed sections. The full
//! pass includes color and AO, the collider pass rebuilds existing slots.
use bevy::math::{IVec3, Vec2};
use facet::{Forest, Generator, MeshSettings, Palette, Terrain, TreeConfig, trees::Species};
use facet::generate::Flat;
use facet::mesher::mesh_chunk;
use std::{hint::black_box, sync::Arc, time::{Duration, Instant}};

fn median(mut run: impl FnMut(), repeats: u32) -> f64 {
    run();
    let mut times = [Duration::ZERO; 9];
    for time in &mut times {
        let start = Instant::now();
        for _ in 0..repeats {
            run();
        }
        *time = start.elapsed() / repeats;
    }
    times.sort();
    times[4].as_secs_f64() * 1000.0
}

fn main() {
    let forest = Arc::new(Forest::new(Flat { height: 0.62 }, TreeConfig {
        seed: 7,
        specimens: vec![(Species::Broadleaf, Vec2::splat(4.0), 13, 15.0)],
        ..TreeConfig::default()
    }));
    let palette = Palette::default();
    for (scale, repeats) in [(1, 36), (2, 10), (4, 3), (8, 1)] {
        let settings = MeshSettings { voxel_size: 0.25 / scale as f32, interpolation: 1.0 };
        let mut terrain = Terrain::new(forest.clone(), settings);
        let mut chunks = Vec::new();
        let mut faces = 0;
        let mut hash = 0u64;
        for y in 0..scale {
            for z in 0..scale {
                for x in 0..scale {
                    let c = IVec3::new(x, y, z);
                    let data = forest.generate(c, settings.voxel_size);
                    if !data.has_surface() {
                        continue;
                    }
                    terrain.load_now(c, &palette);
                    let mesh = mesh_chunk(&data, c, &palette, settings);
                    assert_eq!(terrain.colliders.get(&c).map_or(&[][..], |t| t.as_slice()), mesh.triangles);
                    faces += mesh.triangles.len();
                    for v in mesh.positions.iter().flatten().chain(mesh.normals.iter().flatten()).chain(mesh.colors.iter().flatten()) {
                        hash = (hash ^ v.to_bits() as u64).wrapping_mul(0x100000001b3);
                    }
                    chunks.push((c, data));
                }
            }
        }
        let full = median(|| {
            for (c, d) in &chunks {
                black_box(mesh_chunk(d, *c, &palette, settings));
            }
        }, repeats);
        let collision = median(|| {
            for (c, _) in &chunks {
                terrain.remesh_now(*c, &palette);
            }
            black_box(&terrain.colliders);
        }, repeats);
        println!("{:.3} cm   {} surface chunks   {faces} triangles   {hash:016x}   full {full:.3} ms   collision {collision:.3} ms", settings.voxel_size * 100.0, chunks.len());
    }
}
