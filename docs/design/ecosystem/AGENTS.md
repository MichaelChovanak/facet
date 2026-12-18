# Living ecosystem: design

*A feature for facet, run through the [pre-code design process](https://github.com/MichaelChovanak/ai-research/blob/main/notes/game-development/design-process/process.md). It lives in `docs/design/ecosystem/`, beside the Dungeon Core design (`docs/design.md`), without touching it.*

**Give the world bare ground, water and sun, and it fills itself with life: plants spread, compete and branch into new species until it's as varied as a real forest or jungle.**

**For coding agents:** build only from these documents. When a question is not answered here, use the fallback the spec gives; with none, add it to [decisions](decisions.md) under Open, build the simplest version that keeps it open, and say so in your PR. Rules, numbers and feel are design's; architecture is yours.

**Start with [the handoff](HANDOFF.md)**: the whole ask, every decision and slice 0 on one page.

| Document | Stage | Status (2026-12-17) |
|---|---|---|
| [Ideas log](ideas.md) | 0 Capture | Michael's answers of 2026-12-17 triaged |
| [Vision](vision.md) | 1 to 3 Seed, pillars, loops | Reworked for an observer, flora first, headless; pillars provisional |
| [Life plan](life-plan.md) | 4 Systems (plan) | Proposed 2026-12-17: the creature layers from Litter slimes up, questions L1 to L9 |
| [Systems](systems/AGENTS.md) | 4 Systems | [Ground](systems/ground.md) and [Epochs](systems/epochs.md) specced; [Flora](systems/flora.md) and [Genome](systems/genome.md) drafted by the flora build (C11), awaiting Michael's review; [Fauna](systems/fauna.md) drafted for review |
| [Tuning](tuning.md) | 4 Numbers | Rough Ground values, in `assets/ecosystem/tuning.ron`; two changed and ten provisional ones added while building slice 0 |
| `content.md` | 5 Content | Not started: plant forms come with the Flora spec |
| [Roadmap](roadmap.md) | 6 Slices | Slice 0 (Ground and the Shaping) built, awaiting Michael's playtest; slice 1 (bare to forest) has acceptance checks and is being built; slice 1b (soil life) drafted |
| [Decisions](decisions.md) | All | O1 to O18 from slice 0 and O19 to O31 from the flora drafts, each running on its fallback; fauna questions F2, F3, F5 to F8 for Michael (D13 settled F1, F4); decided ones |
| [Glossary](glossary.md) | 4 Terms | Current |

Next: Michael's slice 0 playtest (`--living`, and `--living-shape` to judge each Epoch) and the open questions in decisions; meanwhile the Flora and Genome specs (the Greening and the Present) get written.

Earlier research worth reading before the Flora and Fauna specs: the [Dungeon Core Zettelkasten map](https://github.com/MichaelChovanak/ai-research/blob/main/notes/zettelkasten/maps/20260408154500-dungeon-core-game-design.md), especially the minimal viable ecosystem rule set and the note on balance versus collapse in ecosystem simulators.
