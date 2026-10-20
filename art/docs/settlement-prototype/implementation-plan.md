# Facet settlement prototype implementation plan

Implement the [design](design.md) in eight sequential phases. Each phase must leave a runnable or testable increment. The final deliverable is a playable, inspectable 24-resident settlement with four visitors, persistent social state, a deterministic mock provider, recorded replay, and a configured live-provider path.

All module names and CLI flags below are proposed interfaces. They become documented launch commands only after they have been implemented and verified. Use the current repository instructions and code as the authority for exact APIs. Preserve existing user changes and the default Dungeon Core mode.

## Completion tracking

Keep this table or an equivalent implementation log current. Record the implemented revision, commands actually run, results, and any material departure from the design. A phase is complete only when its exit criteria pass.

| Phase | Deliverable | Depends on | Status |
|---|---|---|---|
| 0 | Isolated settlement mode and initial scene | None | Planned |
| 1 | Persistent identity model and event reducer | 0 | Planned |
| 2 | Knowledge, beliefs, relationships, and inspector | 1 | Planned |
| 3 | Routine economy and the fire investigation | 2 | Planned |
| 4 | Collective decisions and cultural feedback | 3 | Planned |
| 5 | Budgeted reasoning with mock and failure modes | 4 | Planned |
| 6 | Durable saves, recorded replay, and live inference | 5 | Planned |
| 7 | Performance, scenario validation, and handoff | 6 | Planned |

The dependency chain is intentional. Build correct social state and deterministic behavior before allowing generated text to propose mutations. Preserve serialization and provider boundaries early so phase 6 does not require replacing the reducer.

## Phase 0 Isolate settlement mode

Inspect `FacetPlugin`, demo startup, player controls, creature movement, armed behavior, fleeing, and the Core/raid/wave lifecycle. Establish the smallest explicit mode switch that keeps shared engine resources available while disabling Dungeon Core activity in settlement mode. Default construction must retain its current behavior.

Add a `SettlementConfig` and an opt-in `SettlementPlugin`. Use the flat generator and a simple waypoint layout. Spawn exactly 24 seeded residents in six households and four visitors. Reuse procedural humans; use simple existing geometry and materials for places and a visible name/role label or inspector selection. Full interiors and new art assets are unnecessary.

Create homes, work sites, granary, market, council point, and arrival point as stable logical locations. Start with unobstructed routes; add route blockage detection before introducing walls or props that require navigation around them. Make location coordinates deterministic from the scenario configuration.

Add the basic interaction panel and input ownership so typing suppresses attacks and releases pointer capture. Keep ordinary movement and camera controls available outside the panel. Gate arbitrary terrain sculpting/building in settlement mode until its save behavior is supported. Preserve the default demo's controls.

**Exit criteria:** the scene loads with 28 NPCs, each can be selected, resident and visitor counts are distinct, household membership is correct, and Core/wave activity does not begin. The ordinary demo, model viewer, and flat mode still start correctly. Capture one settlement screenshot and record the existing test baseline.

**Relevant acceptance:** A01 and the scene portion of A02.

## Phase 1 Establish identity and event ownership

Introduce typed persistent IDs, runtime entity bindings, simulation sequence numbers, per-subsystem seeded RNG streams, and a pure social-state reducer. Define serializable records and a schema version from the start. Use in-memory storage behind a persistence interface until the durable backend is added.

Implement an ordered journal, explicit causation IDs, idempotent transactions, and deterministic ordering for equal-time events. Start with birth/spawn initialization, arrival, departure, attack, death, trade completion, promise creation, and claim delivery. Keep privileged world outcomes separate from the data exposed to observers.

Adapt relevant Facet messages. Resolve IDs and capture the final location before despawn; verify ordering around `DamageSet` and `human::fall_apart`. Attach a persistent identity to the player for conversations and economic actions. Store deaths as tombstones; losing a Bevy entity must not delete a person's history.

Add a two-clock abstraction: simulation time for schedules and commitments, real time for inference budgets and network deadlines. Integrate elapsed simulation time for needs. Process scheduled transitions in timestamp order under a work cap; expose backlog rather than skipping due events.

**Exit criteria:** an input sequence gives identical social state and journal sequence under repeated runs; duplicate action receipts have no duplicate effects; an agent can despawn and bind to a new entity without losing identity; death events remain attributable; accelerated time triggers due transitions once each. Serialization round trips preserve IDs and ordering.

**Relevant acceptance:** foundations for A03, A09, and A10.

## Phase 2 Implement knowledge and personal social state

Build the finite claim vocabulary, projected evidence, exposure records, belief revisions, and directed relationships. Expose one context-builder API that accepts an agent and a decision topic and returns only eligible information. The mock and live providers must share this API.

Implement perception for the fire scene with distance and visibility checks where relevant. Smoke or an alarm can expose the occurrence of a fire without exposing its cause. Implement direct conversations and group announcement delivery. Model an absent resident explicitly in the test fixture.

Implement deterministic belief contributions grouped by provenance family. Support opposing evidence, corrections, source credibility changes, and complete revision history. Deduplicate repeated testimony at its original root. Keep familiarity and social pressure separate from evidential confidence. Use bounded relationship effects keyed to their originating event or revision, so replaying a claim does not repeatedly penalize its subject.

Implement personal episodes and indexed retrieval by participants, topic, location, and time. Retain important disputes and commitments. Introduce structured group information feeds and memberships without yet adding council policy behavior.

Add the first inspector: known claims, received evidence, confidence, revision history, directed relationships, and a distinct privileged truth view. Test the exact serialized context that would go to a model; inspecting database queries alone is insufficient.

**Exit criteria:** an agent who was absent cannot answer from a missing exposure; a witness knows more than someone who heard an announcement; ten retellings retain one root contribution; independent evidence can change confidence; corrections preserve history; private stances are not exposed to other agents automatically. Randomized unrelated changes to hidden scenario fields must not alter an uninformed agent's context.

**Relevant acceptance:** A03, A04, A05, and A11.

## Phase 3 Make the settlement playable without inference

Add seeded routines and a small utility selector for work, rest, food, travel, trade, social contact, and immediate danger. Integrate one explicit action arbiter with settlement-controlled movement and armed behavior. Preserve non-settlement behavior. Implement waypoints, stuck detection, route invalidation, and clear unreachable outcomes.

Implement the settlement economic ledger for grain, firewood, and coins. Work creates goods through defined completed tasks; eating consumes grain. Trading transfers existing balances atomically. Add promises with simulation-time deadlines and fulfillment conditions tied to actual actions. Display consequences in the player panel.

Build all three fire fixtures, including visible aftermath, stock loss, a bounded hazard area, differing witness opportunities, and discoverable contrary evidence. In the accident fixture, suspicion may arise from a trader's presence but discovery must establish accident through evidence accessible in the world. In the false-accusation fixture, exposing the lie must also affect trust in its source. Hidden fixture metadata remains inaccessible to NPC prompts and dialogue templates.

Implement autonomous contacts at the configured rate cap. Use template speech for routine claim sharing and an initial intent-based player conversation menu. Free text arrives with the reasoning provider; the causal social simulation must already be playable.

**Exit criteria:** a player can spend a complete simulated day among functioning residents, trigger or wait for the fire, interview people, acquire and present evidence, trade, and fulfill a promise. Goods are conserved across trades; emergency movement works while an interaction is pending; blocked routes never report false arrival. A fire changes stock and social knowledge exactly once.

**Relevant acceptance:** A02, A05, and the routine behavior portion of A09.

## Phase 4 Add collective decisions and feedback

Maintain distinct group feeds, official positions, public assent, and private belief summaries. Update derived distributions incrementally and count unaware members separately. Ensure overlapping household/town memberships do not duplicate population counts or evidence.

Add the three-person council, actual proposal and vote actions, majority enactment, and repeal. Implement normal access and escorted granary access policies. Validate voter membership and authority at vote time, and reject duplicate votes for the same ballot. Group-role actions consume the same ordinary action validation path as personal actions.

Connect policy to guard assignments and trading opportunities. Record delayed or refused trades, escort workload, household stock, and fulfilled promises. Residents can make individual exceptions based on direct relationships. Use different seeded dispositions and experiences to make disagreement possible; do not preassign every family's eventual view.

Add group inspector views: information reach, belief distributions, public/private differences, official policy, household comparisons, and economic outcomes. Candidate narrative summaries must cite existing episodes and have no authority to create evidence or laws.

**Exit criteria:** a deterministic fixture can produce disagreement between households; policy changes require votes; an escort rule changes guard work and trade outcomes; a correction can cause some residents to revise their view while others retain direct contrary experience; a group summary cannot increase the same members' confidence by feeding their own beliefs back to them.

**Relevant acceptance:** A04, A06, A07, and A11.

## Phase 5 Add bounded asynchronous reasoning

Implement the provider trait, a seeded mock provider, a controllable slow/failing mock, and the input/output schemas in the design. Keep provider work outside the Bevy frame. Model responses propose speech, an action, or memory changes; the reducer owns committed effects.

Build the job queue, class allowances, rolling real-time ledgers, token reservation, concurrency limits, coalescing, priority calculation, deadlines, and cancellation accounting. Use one injectable clock for all budget decisions. Count every dispatched request, including retries. Do not add multi-step model tool loops in this phase.

Enforce 6 dialogue, 4 decision, and 2 reflection dispatches per rolling minute, at most 2 concurrent calls and at most 1 background call. Bound pending jobs at 128. Reserve full input and maximum output before dispatch. Provide telemetry for reservations, usage reconciliation, queue age, dropped or superseded jobs, retries, and fairness across actors.

Add player free-text input to the provider path. Limit the complete serialized context to 2,000 tokens and generated output to 200 tokens. Revalidate relevant dependencies when a result returns. Route accepted speech and claims through exposure and evidence rules; reject disallowed referenced IDs even if syntactically valid.

Trigger reflection from accumulated salient evidence rather than polling all residents. Reflection may return a concise evidence-linked interpretation; validate references and keep opposing evidence. The game remains functional with zero available inference tokens.

**Exit criteria:** a fake-clock test proves rolling limits at minute boundaries; every nested request or retry is accounted for; a 1,000-request burst respects the queue and dispatch caps; slow calls do not stop fleeing or routines; timeout and cancellation release capacity safely without assuming billing stopped; a response arriving after a trade, death, or newer conversation cannot execute stale actions. Report fair allocation among equally ranked agents.

**Relevant acceptance:** A08, A09, and A11.

## Phase 6 Persist state and connect a live provider

Implement SQLite persistence through the existing boundary with one ordered writer, transactional journal/projection changes, acknowledged sequence tracking, and backpressure. Stop authoritative settlement event production at a safe boundary if storage cannot keep up, while retaining responsive UI; do not move the backlog into an unbounded memory queue. Add versioned snapshots and explicit unsupported-version errors. A failed save must not replace the last complete save.

Save the full supported settlement state, including visible scenario aftermath, stock, personal knowledge, policies, promises, clocks, RNG streams, stable ID counters, and conservative budget reservations. Reload runtime entities from persistent IDs. Freeze the social commit boundary for a save checkpoint and report success only after durable acknowledgment.

Record player inputs and accepted/rejected provider outputs with their actual application times. Add replay mode that uses those records without network calls. Compare social-state hashes at fixed checkpoints. Ensure replay does not make a second trade or apply a second reputation update.

Add one configured live-provider adapter behind the same interface. Select the endpoint/model from explicit runtime configuration and environment credentials. Do not bake a provider or model name into the social simulation. Confirm complete input token accounting, maximum generated output, and any billable reasoning semantics before enabling that configuration.

Run a live conversation, a consequential decision, and a reflection through the normal queue and validation path. Exercise a transient failure and ensure retry accounting is visible. Log provider/model/version and usage, while excluding credentials. Invalid responses fall back or fail visibly; they never bypass validation.

**Exit criteria:** save/load at pre-fire, post-fire, post-policy, and mid-job points preserves the expected state; a crash or failed writer leaves a recoverable acknowledged checkpoint; conservative rate limits survive restart; recorded replay matches social checkpoints; all three job classes complete with a real configured provider. If credentials or service access are unavailable, finish the adapter and offline tests and explicitly leave A13 outstanding.

**Relevant acceptance:** A08, A09, A10, and A13.

## Phase 7 Measure and deliver

Run the acceptance matrix from the design against deterministic scenarios. Add a headless entry path that bypasses rendering while using the same social reducer and scheduler. Seed synthetic populations of 240 and 2,400 residents in households of four, plus four visitors in each benchmark run. Keep the global inference cap at 12 requests per minute; do not silently allocate that cap per household or per town.

Separate logical-population benchmarks from the 28-NPC rendered scene. Compare the mock, delayed mock, and live modes where available. Clearly report whether a benchmark generated language, replayed responses, or only simulated routine rules.

Run release-build scene measurements for five real minutes after warmup, with matching seed and camera/player route. Report hardware, build settings, social CPU percentiles, overall frame times, event fanout, persistence queue depth, memory use, archive growth, request rate, token use, latency, and rejection rate. Compare with the same physical scene while social processing is disabled, not an empty map.

Investigate p95 social overhead above 2 ms or p99 above 5 ms in the baseline scene. Treat these as targets to test on the development hardware. Record coarse-simulation lag and the fraction of residents receiving model calls in larger runs. A reduced model-call rate is an explicit fidelity tradeoff, not a hidden failure.

Finish developer launch instructions, the configurable limits, the save schema version, a short recorded scenario, and a benchmark report. Explain any behavior still simplified, including fire, navigation, economics, and cultural transmission. Keep existing Dungeon Core checks passing.

**Exit criteria:** A01 through A13 have evidence attached, or a precisely identified external blocker remains for live validation. The deliverable can be launched, inspected, saved, reloaded, and replayed by someone who did not implement it. No phase is described as complete solely because generated dialogue sounds convincing.

## Verification matrix

Prefer tests that exercise externally visible invariants. Do not mirror implementation helpers just to increase test count.

| Area | Required cases |
|---|---|
| Knowledge boundary | Absent resident; hidden cause changed with same observed evidence; private stance withheld; unauthorized evidence reference rejected. |
| Provenance | Single testimony retold ten ways; two independent witnesses; a summary derived from the same root; correction of an originating account. |
| Relationships | Directed asymmetry; different honesty and competence trust; penalty deduplication; trusted individual despite negative group reputation. |
| Collective behavior | Unaware members separated; overlapping memberships counted once; private dissent with public compliance; vote authority; enactment and repeal. |
| Action integrity | Duplicate trade result; insufficient stock; actor death; blocked route; promise fulfilled only by completed action; duplicate policy vote. |
| Scheduling | Rolling-window boundary; accelerated simulation; 1,000-job burst; output reservation; cancellation still billable; starvation and cooldown; retry cap. |
| Persistence | Writer failure; queue backpressure; checkpoint acknowledgment; stable IDs after reload; in-flight job recovery; budget restart; corrupt or unsupported save. |
| Replay | Same recorded inputs and results yield equal social checkpoint hashes; zero provider calls; economic and reputation effects occur once. |
| Integration | Settlement mode excludes Core/wave activity; default demo behavior preserved; text input suppresses combat; immediate danger overrides a social plan. |

For narrative validation, use fixed evidence scenarios and inspect the resulting behavior rather than asserting exact generated wording. Add a counterfactual pair with identical starting conditions but different delivered evidence. The difference in downstream beliefs should be explainable through those exposures. Fix the mock provider seed for repeatable regression tests; record live outputs for replay.

## Proposed commands

Implement and verify these interfaces, or document a concrete equivalent. Run commands from the repository root. Output and save paths are placeholders the user chooses; do not overwrite an existing save without the application's explicit overwrite flow.

```powershell
# Playable scene with deterministic reasoning
cargo run --release -p demo -- --settlement --settlement-provider mock --settlement-case accident --seed 7

# Live reasoning after configuring an adapter and credentials
cargo run --release -p demo -- --settlement --settlement-provider live --settlement-case false-accusation --seed 7

# Load a supported settlement save
cargo run --release -p demo -- --settlement --settlement-load <save-path> --settlement-provider mock

# Replay recorded decisions without provider calls
cargo run --release -p demo -- --settlement --settlement-provider replay --settlement-replay <recording-path>

# Logical population benchmark with the same global budget
cargo run --release -p demo -- --settlement-headless --settlement-population 2400 --settlement-provider mock --settlement-bench-seconds 300 --seed 7

# Core checks after implementation
cargo check --workspace
cargo test -p facet
cargo test -p demo
```

Keep the existing `cargo run --release` default working. If a separate binary is introduced for benchmarking, configure the default binary explicitly and document both paths. Capture focused settlement test commands during implementation rather than assuming a test-module layout before it exists.

## Configuration and dependency choices

Choose a serialization library, SQLite binding, and HTTP client consistent with the actual workspace and toolchain at implementation time. The current engine has few dependencies; keep new dependencies localized and justify each one. No provider SDK, background web service, hosted database, or orchestrator is required for mock mode.

The following are implementation defaults that may be tuned with evidence: 20-minute day, routine contact rate, confidence weights, reaction magnitudes, trade quantities, 15/60-second job deadlines, 2 ms social work slice, and the 2,000/200 token limits. Changing the semantics of knowledge access, provenance deduplication, action authority, or global spending limits requires updating the design and corresponding acceptance tests.

When a dependency or service is unavailable, proceed with unaffected work and document the exact missing capability. The mock is a first-class development mode, but it does not satisfy the live-provider acceptance criterion. Do not provision paid services or publish the repository as part of this implementation.

## Final handoff checklist

- [ ] Runnable settlement scene and default demo regression check.
- [ ] Design decisions and deviations recorded with reasons.
- [ ] All three fire truth fixtures and player investigation flow.
- [ ] Autonomous routines, trades, commitments, and bounded claim sharing.
- [ ] Private beliefs, public positions, council policies, and observable consequences.
- [ ] Inspector for evidence, relationships, groups, actions, and budgets.
- [ ] Mock, recorded replay, and configured live-provider paths.
- [ ] Save/load checkpoints and failure recovery.
- [ ] Acceptance-test results and commands actually executed.
- [ ] Baseline and larger-population performance report with fidelity stated.
- [ ] Concise known limitations and remaining external blockers.
