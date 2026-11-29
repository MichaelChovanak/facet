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
# (--settlement-bench-fast: steps as fast as possible instead of at the configured rate;
#  --settlement-bench-out FILE: also write the report as JSON;
#  --settlement-bench-warmup S: seconds to run before measuring, in the rendered --settlement-bench)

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

### Live inference with a local model (free; the tested path)

The live adapter speaks to a local [Ollama](https://ollama.com) server, so
characters can be voiced by a real model at no per-token cost. Tested with
Ollama 0.40.5 and `qwen2.5:7b` (4.7 GB; ~5.5 GB of GPU memory on an 8 GB
RTX 3070 Ti, ~2 s per reply).

```powershell
winget install Ollama.Ollama          # starts a server on 127.0.0.1:11434
ollama pull qwen2.5:7b                # or a smaller model, e.g. qwen2.5:3b
cargo run --release -p demo -- --settlement --settlement-provider local --settlement-model qwen2.5:7b --settlement-case false-accusation
```

The model is loaded when the game starts and kept for 30 minutes. With a
local model the window is capped at 60 fps (`--settlement-fps N`, 0 for
uncapped): the game and the model share the GPU, and at the display's
165 Hz the game starved generation (replies of 4-40 s, some timing out)
where at 60 fps they take about 2 s. On an 8 GB GPU the 7B model and the
game together use about 6.5 GB; `qwen2.5:3b` (about 3 GB) is the
fallback if memory runs short, with weaker replies. If the
server isn't running, the game still runs: each request fails, is
recorded, and the person says nothing useful. The same budget applies as
for a paid API (12 calls a minute, 2,000 input and 200 output tokens per
call): it keeps a local GPU from being saturated as much as it caps cost.

Other servers and the hosted API use the same settings:

| Variable | Meaning |
|---|---|
| `FACET_LLM_API` | `ollama` (default without an Anthropic key), `openai` (any OpenAI-compatible server: LM Studio, llama.cpp, vLLM; set the endpoint), `anthropic` |
| `FACET_LLM_MODEL` | the model (or `--settlement-model`) |
| `FACET_LLM_ENDPOINT` | the server URL (defaults for `ollama` and `anthropic`) |
| `FACET_LLM_API_KEY` / `ANTHROPIC_API_KEY` | a credential, if the server needs one; never logged or saved |
| `FACET_LLM_BYTES_PER_TOKEN` | the input estimate (2.5); lower it if a budget fault reports an undercount |
| `FACET_LLM_CONTEXT` | Ollama context window (4096) |
| `FACET_LLM_EFFORT` | Anthropic effort (`low`) |

`--settlement-provider live` uses `FACET_LLM_API`; `local` forces Ollama.

A dialogue check puts fixed questions (small talk, trade, the fire) to
Ashgrove residents through the real context builder, parser and
validator, and scores each reply (speech, helper phrases, repeats, trade
offers nobody asked for, actions and memories kept, latency). It needs
the model server, so it is ignored by default:

```powershell
$env:FACET_LLM_MODEL = "qwen2.5:7b"
cargo test --release -p demo dialogue_eval -- --ignored --nocapture
```

It writes `target/settlement/eval/dialogue-<model>.json`;
`FACET_EVAL_SEEDS=1,2,3` sets the repeats and `FACET_EVAL_SHOW_CONTEXT=1`
prints each context as sent.
The Anthropic dialect is tested against a local fake server only (no paid
calls were made).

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
| Input estimate | 3.0 bytes per token (mock), 2.5 (live) | `ContextBudget::bytes_per_token`, `FACET_LLM_BYTES_PER_TOKEN` |
| Writer queue | 8,192 messages | `install` in the demo |
| Replay checkpoints | transcript hash every 360 steps (one sim hour); full state at session start/end and saves | `Settlement::checkpoint_every` |
| Fire perception | 8 people noted at the scene per observer; 64 observers per step | `fire::SCENE_NOTICE`, `PERCEIVE_CHUNK` |
| Follow-up belief work | 48 per input (the rest carries over) | `SimConfig::followups_per_input` |

Versions: record schema 6 (`events::SCHEMA_VERSION`), save schema 1
(`persistence::SAVE_SCHEMA`), session schema 1
(`persistence::SESSION_SCHEMA`). A save or recording with another version
is refused with a message saying which.

## Simplifications and known limitations

- **Fire**: a scripted event with a fixed 60% grain loss, a 7 m hazard for
  two simulated hours, a burnt-granary model and embers. No fire spread,
  no other buildings burn.
- **Navigation**: a hand-laid waypoint graph; buildings don't collide, so
  routes are open. Stuck detection, segment invalidation, rerouting and
  "unreachable" exist and are tested. Nothing on the map is meant to
  block them, but in one rendered session the four Holloways' walkers
  snagged leaving their house (36 "no open route" entries before they got
  moving); not yet investigated. No navigation mesh.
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
- **Live provider**: exercised with a local 7B model (Qwen 2.5 via Ollama); the hosted Anthropic dialect is tested offline only. A 7B model often gets parts of a reply wrong (memories citing nothing, option lists copied whole); those parts are refused and recorded while the rest of the reply stands. It still adds small invented details in small talk (livestock, rain, "tales of goblins", a daughter who is a sister), ends most replies with "How about you?", and occasionally repeats itself. Memories are asked for only when the person holds something to cite; a talk with the player is remembered by the rules (the player's own lines, never the model's). See the dialogue check in the benchmark report.
- **Rendered-scene timing**: not measured; the GPU was in use by another
  application throughout (see the benchmark report for the commands).
- **Large populations**: at 2,400 people the worst step is ~60 ms when a
  crowd reacts to danger at once, and contacts back up at shift changes
  (reported as lag, never skipped). These are measurements of the reduced
  simulation, not a claim of 2,400 individually deliberating people.
