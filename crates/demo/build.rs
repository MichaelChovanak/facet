//! Gathers every `"--flag"` string in the demo's source into
//! `OUT_DIR/flags.rs` (see `src/args.rs`).

use std::collections::BTreeSet;
use std::path::Path;

fn scan(dir: &Path, flags: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan(&path, flags);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            for piece in text.split("\"--").skip(1) {
                let name: String = piece.chars().take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-').collect();
                if piece[name.len()..].starts_with('"') && name.starts_with(|c: char| c.is_ascii_lowercase()) {
                    flags.insert(format!("--{name}"));
                }
            }
        }
    }
}

fn main() {
    println!("cargo::rerun-if-changed=src");
    let mut flags = BTreeSet::new();
    scan(Path::new("src"), &mut flags);
    let list: Vec<String> = flags.iter().map(|f| format!("{f:?}")).collect();
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("flags.rs");
    std::fs::write(out, format!("&[{}]", list.join(", "))).unwrap();
}
