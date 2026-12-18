//! Time the parts of a Flora Year on a saved Greening:
//! `cargo run --release -p ecosystem --example greening_bench -- SNAPSHOT [YEARS]`
//! (Snapshots are in `target/living/greening-*.snap`.)

use ecosystem::flora::PHASES;
use ecosystem::{Tuning, epochs, greening, soil};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a greening-*.snap path");
    let years: u32 = args.next().and_then(|y| y.parse().ok()).unwrap_or(20);
    let t = Tuning::shipped();
    let (mut g, mut flora, _) = greening::load(std::path::Path::new(&path)).expect("a Greening Snapshot");
    epochs::derive(&mut g, &t, flora.seed);
    flora.refresh(&mut g, &t);
    println!("{} plants, {} Swards", flora.plants.len(), flora.per_form()[0]);
    let start = std::time::Instant::now();
    let mut soil_s = 0.0;
    for _ in 0..years {
        flora.year(&mut g, &t);
        let c = std::time::Instant::now();
        soil::build(&mut g, &t, 1.0);
        soil_s += c.elapsed().as_secs_f32();
    }
    println!("last Year: {:?}", flora.last);
    let total = start.elapsed().as_secs_f32();
    println!("{years} Years in {total:.2} s ({:.0} ms a Year)", total / years as f32 * 1000.0);
    for (name, s) in PHASES.iter().zip(flora.phase_seconds) {
        println!("  {name:<16} {:.0} ms a Year", s / years as f32 * 1000.0);
    }
    println!("  {:<16} {:.0} ms a Year", "soil", soil_s / years as f32 * 1000.0);
    for sp in flora.book.alive() {
        println!("  {:<22} {:>7} members, gap {:.3}", sp.name, sp.members, sp.gap);
    }
}
