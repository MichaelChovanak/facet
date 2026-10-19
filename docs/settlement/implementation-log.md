# Settlement prototype: implementation log

Tracks the build of the prototype specified in
[`art/docs/settlement-prototype/design.md`](../../art/docs/settlement-prototype/design.md) and
[`implementation-plan.md`](../../art/docs/settlement-prototype/implementation-plan.md)
(the handoff documents are left untouched; this log is the "equivalent
implementation log" the plan asks for).

Machine: Windows 11 Home, i7-12800HX (16 cores / 24 threads), RTX 3070 Ti Laptop
GPU, 15.7 GiB RAM. Toolchain: rustc 1.97.1, cargo 1.97.1, Rust edition 2024,
Bevy 0.19.0.

## Baseline (before any change, 2026-10-19)

`cargo test --workspace`: facet 100 passed, 7 ignored; demo 0 tests.

## Phase status

| Phase | Deliverable | Status | Revision |
|---|---|---|---|
| 0 | Isolated settlement mode and initial scene | Complete | see git log "Settlement prototype, phase 0" |
| 1 | Persistent identity model and event reducer | In progress | |
| 2 | Knowledge, beliefs, relationships, inspector | In progress | |
| 3 | Routine economy and the fire investigation | In progress | |
| 4 | Collective decisions and cultural feedback | In progress | |
| 5 | Budgeted reasoning with mock and failure modes | Planned | |
| 6 | Durable saves, recorded replay, live inference | Planned | |
| 7 | Performance, scenario validation, handoff | Planned | |

The reducer for phases 1–4 was written alongside phase 0 (it is one
coherent state machine); each phase is marked complete only once its exit
criteria have passing evidence below.

## Phase 0: isolated settlement mode

Integration points chosen after inspecting the code:

- `FacetPlugin` gained `gameplay: Gameplay` (default `DungeonCore`). In
  `Gameplay::Settlement` it omits `DungeonPlugin`, `RaidPlugin` and
  `WavesPlugin` (nothing else in the engine reads their resources; other
  modules only query their components) and locks the terrain.
- `Terrain::locked`: every `sculpt` is refused, which gates player building,
  Q/E strikes and weapon carving in one place, since settlement saves don't
  hold terrain edits.
- `player::TextEntry`: while set, `ButtonInput<KeyCode>` is emptied in
  `PreUpdate`, so no key binding (walk, hotbar, fly, inventory) sees typing;
  the panel reads `KeyboardInput` itself. Combat already requires a captured
  mouse, which the panel releases.
- `human::flee` became `pub(crate)` so settlement steering can be ordered
  explicitly after it (arbitration boundary, see phase 3).
- Demo: `--settlement` selects the flat map, settlement plugin, scene and UI,
  and skips the Core HUD, slimes, water and the Core item. Without the flag,
  `main` is unchanged in behaviour.

Exit evidence:

- `cargo run -p demo -- --settlement --settlement-selfcheck 6` (real app,
  checks the live world, exits 0/1): all 15 checks PASS, including no Core,
  horde or raider entities, no Core/wave resources, terrain locked,
  24 residents / 4 visitors, 6 households of 4 with consistent membership,
  28/28 present people bound to distinct bodies plus the player, panel
  takes keyboard and frees mouse (combat cannot fire), closing restores.
- Screenshots: `--settlement --shot` (village scene), and regression shots of
  the default demo (Core HUD present), `--flat` and `--model mannequin`: all
  exit 0, no panics.
- `cargo test --workspace`: facet 110 passed / 7 ignored, demo 2 passed.

## Decisions and deviations

- Scenario construction lives in `crates/demo/src/settlement/scenario.rs` as
  proposed; the engine side is `crates/facet/src/settlement/`. Acceptance
  tests against the village therefore run under `cargo test -p demo`.
- Buildings are non-colliding meshes from the existing low-poly primitives,
  so routes stay unobstructed (as the plan allows before blockage handling
  is exercised by walls).
- Serialization: `serde` + `serde_json`, already in the dependency tree
  through Bevy; no new crates downloaded for phases 0–4.
