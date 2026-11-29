//! The windowless game, run for real (`--headless`, see `src/headless.rs`):
//! it starts, plays and ends without a window or GPU, and the same run
//! twice comes out the same.

use std::process::Command;

/// Run the demo headless with `args`; its `HEADLESS end` line and digest.
fn run(args: &[&str]) -> (String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_demo")).arg("--headless").args(args).output().expect("the demo runs");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "the demo failed:\n{text}\n{}", String::from_utf8_lossy(&out.stderr));
    let line = |tag: &str| text.lines().find_map(|l| l.strip_prefix(tag)).unwrap_or_else(|| panic!("no `{tag}` line in:\n{text}")).trim().to_string();
    (line("HEADLESS end:"), line("HEADLESS digest:"))
}

#[test]
fn a_survivors_run_plays_out_the_same_way_twice() {
    let args = ["--survivors", "--bot", "--march", "--autopick", "--secs", "45"];
    let (end, digest) = run(&args);
    // It got somewhere: up the valley, and into a fight.
    let number_before = |what: &str| end.split(what).next().and_then(|s| s.split_whitespace().last()).and_then(|n| n.parse::<f32>().ok()).unwrap_or_else(|| panic!("no number before `{what}` in: {end}"));
    assert!(number_before(" m up the valley") > 15.0, "the bot went nowhere: {end}");
    assert!(number_before(" kills") >= 1.0, "the bot killed nothing: {end}");
    assert_eq!(run(&args), (end, digest), "the same run went differently the second time");
}

#[test]
fn the_dungeon_core_game_starts_without_a_window() {
    let (end, _) = run(&["--seat", "5", "--secs", "10"]);
    assert!(end.starts_with("player at"), "{end}");
}
