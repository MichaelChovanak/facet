//! Time drawing the Living map's plants: loads a Greening Snapshot and
//! generates the chunks of a patch of ground with its trees.
//! `cargo run --release -p facet --example living_trees -- SNAPSHOT [X Z]`
use facet::field::{CHUNK, chunk_of};
use facet::generate::Generator;
use facet::living::{Living, ecosystem};
use facet::{Forest, TreeConfig};
use bevy::math::{IVec2, Vec3};
use std::sync::{Arc, RwLock};

fn main() {
    let mut a = std::env::args().skip(1);
    let path = a.next().expect("a greening-*.snap");
    let x: f32 = a.next().and_then(|v| v.parse().ok()).unwrap_or(-64.0);
    let z: f32 = a.next().and_then(|v| v.parse().ok()).unwrap_or(-804.0);
    let t = ecosystem::Tuning::shipped();
    let (mut g, mut f, _) = ecosystem::greening::load(std::path::Path::new(&path)).expect("snapshot");
    ecosystem::epochs::derive(&mut g, &t, f.seed);
    f.refresh(&mut g, &t);
    let seed = f.seed;
    let living = Living::new(seed, Arc::new(RwLock::new(g)), t.present.edge_blend).with_flora(Arc::new(RwLock::new(f)), Arc::new(RwLock::new(t)));
    println!("ground at ({x}, {z}): {:?}", living.ground(x, z));
    let r = facet::trees::region_of(Vec3::new(x, 0.0, z));
    let start = std::time::Instant::now();
    let n: usize = (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| r + IVec2::new(dx, dz))).map(|q| living.planted(q).len()).sum();
    println!("{n} plants in 9 regions, listed in {:.2} s", start.elapsed().as_secs_f32());
    let trees = TreeConfig { seed, planted: Some(living.planter()), ..TreeConfig::default() };
    let forest = Forest::new(living, trees);
    let start = std::time::Instant::now();
    let grown = forest.plants(r).len();
    println!("{grown} trees grow in the middle region, worked out in {:.2} s", start.elapsed().as_secs_f32());
    let voxel = 0.5;
    let c = chunk_of((Vec3::new(x, 0.0, z) / voxel).floor().as_ivec3());
    let start = std::time::Instant::now();
    let mut chunks = 0;
    for dy in -2..=6 {
        let _ = forest.generate(c + bevy::math::IVec3::new(0, dy, 0), voxel);
        chunks += 1;
    }
    println!("{chunks} chunks in one column ({} m) generated in {:.2} s", CHUNK as f32 * voxel, start.elapsed().as_secs_f32());
}
