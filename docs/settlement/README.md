# Facet settlement prototype

A playable settlement in Facet: 24 residents in six households of four
and four visiting traders, who remember what they saw, hear what others
say, disagree about what it means, and act on it. A granary fire on day
two (with one of three hidden truths) sets off testimony, suspicion,
trade, council votes and policy. Reasoning by a language model is
optional and strictly budgeted; everything works without it.

This document is the handoff: how to run it, what's in it, what's
configurable, and what's simplified. The build log with phase-by-phase
evidence is [implementation-log.md](implementation-log.md); measurements
are in [benchmark-report.md](benchmark-report.md). The original handoff
specification is in
[`art/docs/settlement-prototype/`](../../art/docs/settlement-prototype/).

## Launch

All commands run from the repository root. Each one below was run during
implementation (Windows 11, Rust 1.97.1).

```powershell
# The default Dungeon Core game is unchanged
cargo run --release

# Settlement with the deterministic mock reasoning (default provider)
cargo run --release -p demo -- --settlement --settlement-provider mock --settlement-case accident --seed 7

# Other truths behind the fire
cargo run --release -p demo -- --settlement --settlement-case arson
cargo run --release -p demo -- --settlement --settlement-case false-accusation

# No reasoning at all (rules and menus only)
cargo run --release -p demo -- --settlement --settlement-provider off

# Load a save (F5 writes them to target/settlement/saves/)
cargo run --release -p demo -- --settlement --settlement-load <save-path>

# Replay a session recording through the reducer, no provider calls;
# prints a checkpoint report, then plays it back in the scene
cargo run --release -p demo -- --settlement --settlement-provider replay --settlement-replay <recording-path>

# Headless logical-population benchmark (same reducer and scheduler, no window)
cargo run --release -p demo -- --settlement-headless --settlement-population 2400 --settlement-provider mock --settlement-bench-seconds 300 --seed 7

# Checks
cargo check --workspace
cargo test -p facet
cargo test -p demo
```

Every run records its session to `target/settlement/sessions/` (SQLite;
`--settlement-memory` to skip, `--settlement-data DIR` to move it). Those
recordings are what `--settlement-replay` takes; the database file alone is
the whole recording once the run has ended. To make a short one (the false
accusation, a simulated day in about 2.5 minutes, with mock reasoning) and
check it without opening the game:

```powershell
cargo run --release -p demo -- --settlement-headless --settlement-case false-accusation --settlement-day-seconds 240 --settlement-fire-at 10 --settlement-chatter 10 --settlement-bench-seconds 150 --settlement-data target/settlement/recording
cargo run --release -p demo -- --settlement-headless --settlement-replay <the .sqlite it printed>
```

A recording replays faithfully only under the reducer that made it, so
one from another record-schema version is refused with a message.

### Live inference (not yet exercised: no credentials on the build machine)

```powershell
$env:FACET_LLM_MODEL = "claude-opus-5-5"        # required; nothing is hard-coded
$env:ANTHROPIC_API_KEY = "<your key>"            # or FACET_LLM_API_KEY
# optional: $env:FACET_LLM_EFFORT = "low" (default) | "none" | ...
# optional: $env:FACET_LLM_ENDPOINT = "https://api.anthropic.com/v1/messages"
cargo run --release -p demo -- --settlement --settlement-provider live --settlement-case false-accusation --seed 7
```

This path is built and tested offline (request format, usage
reconciliation, error classification, credential redaction) against a
local HTTP server, but no real provider has answered it yet: acceptance
criterion A13 is outstanding. If the variables are missing the game
still runs, with reasoning marked unavailable and the reason on screen.
The model sees at most 2,000 input and returns at most 200 output tokens
per call, twelve calls a minute in all.

## Playing

| Key | |
|---|---|
| WASD, mouse, Space, Shift | move, look, jump, sprint (as in the default game) |
| T | talk to the person under the crosshair (within 6 m) |
| (in the panel) | ask what they saw, buy, sell, give, promise grain, keep a promise, show evidence you hold; type and Enter to speak (answered through reasoning); Esc to leave |
| I | search the place you're standing in |
| J | your evidence list (what you know, where from) and your promises |
| F5 | save (a new file each time) |
| P, -, = | pause; slower; faster (simulation speed only; the reasoning budget is real time) |
| F9 | start the fire now |
| F2 | inspector: the person under the crosshair (PageUp/PageDown cycle) |
| F3 | town view: reach, distributions, households, public vs private, policy, trade |
| F4 | privileged truth view (debug only; never feeds any context) |
| F6 | reasoning budget telemetry |

The talk panel frees the mouse and takes the keyboard while open, so
nothing you type reaches movement, the hotbar or combat.

Dev flags for unattended runs: `--settlement-fire-at S`,
`--settlement-speed X`, `--settlement-talk NAME [--settlement-talk-at S]`,
`--settlement-say TEXT`, `--settlement-search-at S`,
`--settlement-view agent|town|truth|budget`, `--settlement-save-at S`,
`--settlement-selfcheck S` (15 live-world integration checks, exit code
0/1), `--settlement-bench S` (rendered benchmark; `--settlement-social
off` for its baseline), `--shot PATH`.

## What's where

Engine (`crates/facet/src/settlement/`), independent of rendering and
network clients except `plugin`, `reasoning/runtime` and `reasoning/live`:

| Module | |
|---|---|
| `ids`, `clock` | typed persistent IDs, sequence numbers, seeded streams; simulation time vs the real-time clock (injectable) |
| `world`, `scenario` | places, the waypoint graph (blockage, rerouting, unreachable), people; what a scenario provides |
| `knowledge` | the proposition vocabulary, evidence (traces vs observations), claims (assertions), exposures, episodes |
| `beliefs`, `relationships` | the provenance-family revision rule; directed edges and the bounded effect table |
| `groups`, `economy` | feeds, ballots, policies, incremental summaries; the grain / firewood / coins ledger, offers, promises |
| `sim` + `routine`, `actions`, `social`, `council`, `fire`, `proposals` | the reducer and its rules; the one action-validation path; proposal validation |
| `context` | the single context builder every provider receives |
| `reasoning` | provider trait, budget scheduler, mock and scripted providers, live adapter, Bevy runtime |
| `persistence` | SQLite writer, sessions (recordings), saves, replay |
| `inspect` | inspector projections and the separate truth view |
| `plugin` | Bevy binding: bodies, the social clock, arbitration, capture |

Demo (`crates/demo/src/settlement/`): the Ashgrove scenario and
synthetic populations (`scenario`), the scene, UI, dev script flags,
self-check, rendered and headless benchmarks, and the village acceptance
tests (`tests*.rs`).

## Configurable limits (defaults)

| Setting | Default | Where |
|---|---|---|
| Day length | 1200 real s (72 sim s per real s) | `--settlement-day-seconds`, `SimConfig::day_seconds` |
| Social step | 10 sim s | `SimConfig::step` |
| Per-frame social slice | 2 ms | `Settlement::slice_ms` |
| Due transitions per step | 64 | `SimConfig::due_per_step` |
| Contacts | one per person per sim hour; 6 per step | `SimConfig::contact_interval`, `contacts_per_step` |
| Perception | flames 18 m, smoke 70 m, scene 14 m, act 10 m | `SimConfig` |
| Belief weights, discredit threshold | see `BeliefConfig::default` | `beliefs` |
| Relationship effects | see `relationships::deltas` | `relationships` |
| Calls per rolling minute | dialogue 6, decision 4, reflection 2, total 12 | `BudgetConfig` |
| Tokens per call / per minute | 2,000 in, 200 out / 24,000 in, 2,400 out | `BudgetConfig` |
| In flight | 2, at most 1 background | `BudgetConfig` |
| Queue | 128 jobs | `BudgetConfig::queue_cap` |
| Deadlines | 15 s dialogue, 60 s background; settle abandoned after 120 s | `BudgetConfig` |
| Retries | 1, background transient failures only | `BudgetConfig::max_retries` |
| Context sections | 500 / 300 / 400 / 500 / 300 tokens; 3 bytes per token estimate + 40 framing | `ContextBudget` |
| Mock latency | 700 ms | `--settlement-mock-latency` |
| Writer queue | 8,192 messages | `install` in the demo |
| Replay checkpoints | transcript hash every 360 steps (one sim hour); full state at session start/end and saves | `Settlement::checkpoint_every` |
| Fire perception | 8 people noted at the scene per observer; 64 observers per step | `fire::SCENE_NOTICE`, `PERCEIVE_CHUNK` |
| Follow-up belief work | 48 per input (the rest carries over) | `SimConfig::followups_per_input` |

Versions: record schema 2 (`events::SCHEMA_VERSION`), save schema 1
(`persistence::SAVE_SCHEMA`), session schema 1
(`persistence::SESSION_SCHEMA`). A save or recording with another version
is refused with a message saying which.

## Simplifications and known limitations

- **Fire**: a scripted event with a fixed 60% grain loss, a 7 m hazard for
  two simulated hours, a burnt-granary model and embers. No fire spread,
  no other buildings burn.
- **Navigation**: a hand-laid waypoint graph; buildings don't collide, so
  routes are open. Stuck detection, segment invalidation, rerouting and
  "unreachable" exist and are tested, but nothing on the map blocks them
  yet. No navigation mesh.
- **Economics**: three goods, fixed prices, rations, a daily trader wagon;
  tuned so trade flows and the fire bites, not modelled carefully.
- **Cultural transmission**: within the three-day window, households
  diverge and public statements part from private belief; long-run
  culture (norms, stories passed on, generations) is not modelled.
  Generalization from one person to their town is optional and bounded.
- **Perception** is distance-only (no line of sight).
- **Engine events**: blows and deaths are captured; gathering and
  breaking terrain aren't, because settlement mode locks terrain edits
  (saves don't hold them).
- **Recording size**: every step is an input, so a recording grows about
  linearly with play time (see the benchmark report).
- **Live provider**: built but never run against a real model (A13).
- **Rendered-scene timing**: not measured; the GPU was in use by another
  application throughout (see the benchmark report for the commands).
- **Large populations**: at 2,400 people the worst step is ~60 ms when a
  crowd reacts to danger at once, and contacts back up at shift changes
  (reported as lag, never skipped). These are measurements of the reduced
  simulation, not a claim of 2,400 individually deliberating people.
