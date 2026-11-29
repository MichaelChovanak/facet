# Facet: instructions for coding agents

Facet is a marching-cubes terrain engine and game sandbox in Rust (edition
2024) on Bevy 0.19. `README.md` is the full reference for every system;
read the section for the module you are about to change. `docs/design.md`
is the Dungeon Core game design.

## Commands

```
cargo run --release            # play the demo (default member: crates/demo)
cargo test --workspace         # all tests (about 1 min after the first build)
cargo test -p facet            # engine tests only
cargo clippy --workspace --all-targets -- -D warnings
```

- The first build takes several minutes (Bevy); later ones are incremental.
- Tests need no window or GPU. `crates/demo/tests/headless.rs` runs the
  real game windowless and fails if the same run twice ends differently. Seven are `#[ignore]`d on purpose: they are
  censuses and timing reports, or need a live model (`FACET_LLM_MODEL`).
- Clippy is clean and CI fails on any warning (`-- -D warnings`). The
  lints the project sets aside (Bevy's long argument lists and query
  types, a few style ones) are in the root `Cargo.toml`.
- There is no rustfmt config and the code is not rustfmt-clean (long
  lines are the house style). Do not run `cargo fmt` over existing files.

## Layout

- `crates/facet`: the engine library (`FacetPlugin` in `lib.rs`). The
  `Gameplay` enum picks the game: `DungeonCore` (default), `Settlement`,
  `Survivors`.
- `crates/demo`: the binary. UI, HUD and every dev flag live here
  (`main.rs`, `dungeon_ui.rs`, `survivors_ui.rs`, `inventory_ui.rs`,
  `settlement/`).
- `assets/models`: promoted `.glb` models; `assets/models/README.md` is
  the model contract, checked by a test.
- `art/`: Codex's workspace (see `art/AGENTS.md`). Don't edit it unless
  asked; promoting a model from `art/` into `assets/models/` is our job.

## Seeing a change

The demo is driven by flags, read where they're wanted with `flag("--x")`
and `arg::<T>("--x")` (`crates/demo/src/args.rs`). A new flag needs no
registration, but a test fails until a README mentions it, and an
unknown flag on the command line prints a warning. The README's "Dev
flags" paragraph and each game's "Demo flags" list them. The most useful:

- `--shot out.png` takes a screenshot after load and quits; `--burst N`
  takes N frames. Write screenshots outside the repo or delete them after.
- `--flat`, `--empty`, `--x/--z`, `--yaw/--pitch`, `--seed N` set the scene.
- `--swing`, `--thrust`, `--punch` and friends play a scripted strike.
- `--survivors` runs the valley game; with `--bot --autopick` it plays
  unattended and prints `BOT` progress lines.
- `--headless` runs any game with no window at a fixed 60 Hz step, as fast
  as the machine goes, and ends by printing a `digest` of the final state;
  `--secs S` sets the length. `--fixed HZ` is the same fixed step in a
  window. `--survivors --headless --bot --march --autopick --secs 300` is
  a whole unattended run (about 30 s). Same flags, same digest: run it
  before and after a change to see whether the game still plays the same.
- `--settlement-headless` runs the settlement sim without rendering.
- `--bench SECS`, `--bench-slash SECS`, `--bench-horde SECS` print
  frame-time stats.

## Conventions

- Every module opens with a `//!` doc saying what it is and how it works.
  Keep it true when you change behaviour.
- A new feature gets a README entry in its section and, where it can be
  shown, a demo flag.
- Units are meters and seconds. The density field (`field.rs`) is the
  single source of truth for terrain; meshes and colliders derive from it.
- Cross-system events are Bevy messages (`CombatHit`, `Died`, `Gathered`,
  `WaveNews`, ...). Prefer a message to reaching into another module's state.
- Tests sit in a `#[cfg(test)] mod tests` at the foot of the module and
  are named as sentences (`every_face_points_out_of_the_solid`).

## Known limits

- Systems run in `Update` on frame time (no `FixedUpdate`). Runs repeat
  only under `--fixed` / `--headless`, which lock the step from outside.
- A digest is only comparable between runs of the same build on the same
  machine.
- The player's combat state is the single `Combat` resource; NPCs carry
  theirs in `Armed`.
- Terrain edits are kept in memory only; there is no world save.

## Git

Commit and push only when asked. CI (`.github/workflows/ci.yml`) runs the
tests and Clippy on every push and pull request.
