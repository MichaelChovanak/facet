//! The demo's command line: `--flag` and `--name VALUE`, read wherever
//! they're wanted ([`flag`], [`arg`]). Every flag the demo knows is a
//! quoted string of that shape somewhere in its source; `build.rs` gathers them into
//! [`KNOWN`], so a mistyped flag gets a warning instead of silence
//! ([`warn_unknown`]), and a test holds the docs to the same list.

/// Every flag the demo reads (gathered from the source by `build.rs`).
pub const KNOWN: &[&str] = include!(concat!(env!("OUT_DIR"), "/flags.rs"));

/// `--name` was given.
pub fn flag(name: &str) -> bool {
    std::env::args().any(|a| a == name)
}

/// The value after `--name`, if it's there and reads as a `T`.
pub fn arg<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::args().skip_while(|a| a != name).nth(1).and_then(|s| s.parse().ok())
}

/// Say so for every `--flag` given that the demo doesn't read (a typo
/// would otherwise just do nothing).
pub fn warn_unknown() {
    for a in std::env::args().skip(1).filter(|a| a.starts_with("--") && !KNOWN.contains(&a.as_str())) {
        eprintln!("warning: unknown flag {a} (ignored; the README lists them)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_flag_is_in_the_docs() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
        let docs: String = ["README.md", "docs/settlement/README.md"].iter().map(|f| std::fs::read_to_string(format!("{root}{f}")).unwrap()).collect();
        // (Named whole: `--bench` being there doesn't cover `--bench-horde`.)
        let named = |f: &str| docs.match_indices(f).any(|(i, _)| !docs[i + f.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-'));
        let missing: Vec<&&str> = KNOWN.iter().filter(|f| !named(f)).collect();
        assert!(missing.is_empty(), "flags the demo reads that neither README mentions: {missing:?}");
    }
}
