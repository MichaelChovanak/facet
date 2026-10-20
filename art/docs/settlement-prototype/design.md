# Facet settlement prototype design

Status: implementation proposal. Date: 2026-10-19. Recipient: Claude Code working from the Facet repository root.

Build a settlement in which people remember their own experiences, receive shared information, disagree about its meaning, and change their behavior over time. Use conventional game simulation for routine actions and explicit social rules; allocate a fixed amount of asynchronous LLM reasoning to conversation, consequential decisions, and reflection.

The first release must demonstrate a complete causal loop: an event produces observations and testimony; these alter beliefs and relationships; people act on those beliefs; their actions create further events. Cultural differences must be visible in decisions and institutions, with an inspectable history of how they developed.

Read the [implementation plan](implementation-plan.md) for the build order and verification requirements.

## Scope and playable scenario

Create an opt-in settlement mode with 24 residents in six households of four, plus four visiting traders. This is 28 persistent NPCs; the player is additional. Visitors belong to a neighboring town represented by social records. Building a second physical settlement is outside this release.

Use existing procedural humans and Facet's matte, faceted visual language. Provide six simple homes, a granary, market, council meeting point, workshop, and visitor arrival point on a small flat map. Reuse existing geometry and materials; new model production is not a dependency. Keep traversable routes broad enough for the current locomotion implementation.

Residents have seeded names, home and work locations, routines, needs, initial relationships, and differing attitudes toward evidence, authority, and outsiders. Three residents from different households serve on the council; two other residents serve as guards. These roles are included in the 24 residents. Families need not share identical dispositions.

The settlement supports working, resting, eating, basic trade, promises, testimony, public announcements, and council votes. Introduce settlement-specific grain, firewood, and coins in a single economic ledger. Existing engine materials and weapons remain in `Inventory`; do not create a second authoritative copy of those goods. Converting between the two inventories is deferred unless an explicit, tested transaction bridge is needed.

A scripted granary fire occurs on day two at noon, with a developer command to trigger it earlier. Implement three truth fixtures:

| Fixture | Hidden cause | Social opportunity |
|---|---|---|
| Accident | A local handling accident | A nearby trader can be blamed incorrectly; contrary evidence can clear them. |
| Arson | One identified visiting trader deliberately starts it | Evidence can establish individual responsibility without establishing collective responsibility. |
| False accusation | An accident followed by a knowingly false accusation from a local resident | The player can expose the accusation and affect trust in its source. |

The fire is a controlled scenario event with a visible aftermath, a temporary hazard area, and a defined loss of granary stock. General fire propagation, fluid simulation, and destruction of arbitrary buildings are outside scope. Fixture truth must never enter agent prompts through scenario labels, hidden fields, evidence IDs, or unrestricted journal queries.

Expose player actions to talk, ask about the fire, present acquired evidence, make or accept a trade, promise aid, and fulfill a promise. NPC interactions should also occur autonomously through bounded social contacts. The player can affect the story; they do not need to be present for every exchange.

The default day lasts 20 real minutes, so game time advances at 72 simulated seconds per real second. Make this configurable. Needs integrate elapsed simulation time; schedules process due events in order. LLM budgets always use real time. Pause stops new reasoning dispatch. Accelerating time never increases the inference allowance.

## Existing engine and proposed ownership

The repository currently uses Rust edition 2024 and Bevy 0.19.0. Recheck the manifests when implementing. The existing game is Dungeon Core; settlement mode is an isolated experiment alongside it.

| Existing code | Reuse or integration requirement |
|---|---|
| [FacetPlugin](../../../crates/facet/src/lib.rs) | Composes the engine and gameplay plugins. Add an explicit way for settlement mode to omit or disable Core, raid, and wave gameplay without changing the default mode. |
| [Demo startup](../../../crates/demo/src/main.rs) | Add settlement mode selection and UI. Avoid also spawning the ordinary demo creatures or Core scenario. |
| [Creature](../../../crates/facet/src/creature.rs) | Existing movement, ground following, wandering, and target fields. It is not a general navigation planner. |
| [Armed](../../../crates/facet/src/armed.rs) and [Human](../../../crates/facet/src/human.rs) | Existing combat, fleeing, animation, and movement writers. Settlement intents must have an explicit arbitration boundary with them. |
| [CombatHit](../../../crates/facet/src/combat.rs) and [Died](../../../crates/facet/src/stats.rs) | Capture attacks and deaths, resolving transient Bevy entities to persistent IDs before entities disappear. |
| [Gathered](../../../crates/facet/src/inventory.rs) and [Broken](../../../crates/facet/src/debris.rs) | Available physical event sources. Aggregate insignificant events instead of remembering every particle or material increment. |
| [Profiler](../../../crates/facet/src/profile.rs) | Reuse scope timing and add settlement-specific distributions and counters. |

Proposed implementation location is `crates/facet/src/settlement/`, with scenario construction and UI in `crates/demo/src/settlement/`. These directories and their public APIs do not exist yet. Keep the social reducer independent of rendering and network clients so it can run in tests and a headless benchmark. A new workspace crate is unnecessary for the prototype.

Suggested modules are `ids`, `events`, `knowledge`, `beliefs`, `relationships`, `groups`, `economy`, `routine`, `reasoning`, `persistence`, and `plugin`. Combine small modules when that improves clarity. Do not introduce a distributed service, graph database, or vector database for 28 NPCs.

## Runtime flow

```mermaid
flowchart TD
    A[Facet world and completed actions] --> B[Ordered event journal]
    B --> C[Perception and communication projection]
    C --> D[Exposure, beliefs, relationships and group records]
    D --> E[Routine behavior and social rules]
    D --> F[Budgeted reasoning queue]
    F --> G[Asynchronous provider]
    G --> H[Validate proposals]
    H --> D
    H --> I[Action arbitration]
    E --> I
    I --> A
```

Use a stable simulation sequence number to order mutations. The core API should resemble `apply(input, state) -> changes and followup events`; process followups in a bounded queue with explicit causation IDs. Avoid recursive mutation of unrelated agents during a reducer call.

Integrate through explicit system ordering. Capture death-related information after damage resolution and before despawn. Capture other completed actions after their authoritative system commits them. Project events into social state, then dispatch eligible reasoning work. Poll completed jobs without blocking the ECS schedule. Validate and submit accepted intents at the next safe simulation boundary.

For settlement agents, arbitrate movement and actions in this order: death or incapacitation, immediate physical danger, active combat, committed interaction, planned work or travel, idle routine. Preserve ordinary behavior for non-settlement creatures. Existing `flee`, `think_and_strike`, and wandering systems already write movement state; adding a competing writer with unspecified order is not acceptable.

Use a small waypoint graph for the settlement. Existing ground-following movement executes each segment. Detect lack of progress, invalidate blocked segments, and choose an alternate route or report an unreachable destination. Full navigation-mesh generation is deferred. A terrain edit may make a destination unreachable; never record arrival or task completion solely because a plan requested it.

## Persistent records and invariants

Use typed, persistent IDs for agents, groups, locations, events, claims, evidence, policies, jobs, and transactions. Monotonic IDs within a saved world are sufficient. Bevy `Entity` is only a runtime binding. Persist ID counters, membership intervals, tombstones, and the seed streams needed for deterministic social simulation.

| Record | Required fields and meaning |
|---|---|
| `WorldEvent` | ID, sequence, simulation time, kind, actors, location, outcome, causation ID, schema version. May contain privileged cause information. |
| `EvidenceRecord` | Stable ID, observable content, origin event, provenance family, visibility rule. Distinguish a physical observation from a person's assertion. |
| `Claim` | ID, normalized proposition, issuer, source evidence, time, related or conflicting claims. The proposition is not automatically true. |
| `Exposure` | Recipient, claim or evidence, delivery time, channel, speaker or institution, original provenance. Receipt is separate from endorsement. |
| `BeliefRevision` | Agent, claim, prior and resulting confidence, supporting and opposing evidence contributions, revision reason, previous revision ID. |
| `PublicPosition` | Speaker, claim, expressed support or opposition, audience, time, disclosure event. This need not match private confidence. |
| `Relationship` | Directed subject and target, dimension values, familiarity, supporting event IDs, last update. Targets may be people or groups. |
| `Commitment` | Parties, promised action, deadline, status, creation evidence, fulfillment or breach evidence. |
| `Group` | ID, kind, members with membership intervals, information feed, officials, policy records, derived belief summaries. |
| `Policy` | ID, group, proposal, scope, votes, enactment event, effective time, expiration or repeal, enforcement rule. |
| `Episode` | Owner, time span, salient event and exposure references, concise summary, importance, linked commitments. |
| `ReasoningJob` | ID, agent or authorized group role, kind, input snapshot, dependency versions, allowed IDs, token reservations, deadline, attempt count, status. |

Enforce these invariants:

1. A record of an event is distinct from a person's knowledge of that event.
2. Only projected observations, delivered claims, and allowed personal records reach an agent's context.
3. An assertion records that someone said something; it does not mutate authoritative world facts.
4. Belief revision preserves prior states. Distinct people may hold conflicting beliefs indefinitely.
5. Relationships are directed. A's trust in B does not imply B's trust in A.
6. A group's derived consensus never becomes independent evidence for its contributing members.
7. An LLM response proposes changes. Validated engine transactions perform actions, transfers, votes, and policy changes.
8. Idempotency keys prevent duplicate delivery, job completion, or action execution from applying consequences twice.
9. Unknown facts and unknown people remain unknown; context construction must not fill gaps from privileged state.

Begin with a finite proposition vocabulary for the scenario: fire occurred, person was present, person caused fire, act was deliberate, person belongs to town, testimony was false, group is considered dangerous, and policy is in force. Keep structured predicates distinct from their display text. Freeform dialogue is retained, but unrecognized statements are attributed assertions and cannot automatically drive stock transfers, criminal attribution, or group policy.

## Individual memory and retrieval

Record meaningful transitions: witnessing a fire, losing stock, completing a trade, receiving testimony, fulfilling a promise, or discovering contradictory evidence. Do not log every rendered frame, footstep, glance, or routine hunger increment as a memory.

At decision time, retrieve by the current participants, location, goal, and claim topic. Within the allowed scope, rank direct relevance, unresolved commitments, importance, and recency. A starting context allocation is 500 tokens for instructions and action schema, 300 for current state and goals, 400 for conversation, 500 for personal and social evidence, and 300 for relationships and policies. The complete serialized input, including tool/schema overhead, must fit the 2,000-token ceiling. These allocations may shift without raising the total.

Always include applicable immediate constraints and the status of commitments relevant to the proposed action. If a required fact will not fit, reduce optional history or decline the reasoning job; do not omit a critical constraint silently. Include counterevidence when retrieving a disputed accusation. Semantic retrieval is deferred until indexed retrieval has a measured deficiency.

Use recent episodes and compact summaries for retrieval while preserving evidence behind active disputes, policies, commitments, and important relationship changes. Reflection may suggest a summary or a reusable interpretation referencing existing evidence. It cannot invent an experienced event, resolve hidden truth, or erase opposing evidence. Store model-produced summaries with their source IDs and model/version metadata.

## Shared knowledge and collective belief

Households, the council, the town, and the neighboring town are separate groups. Memberships overlap; do not enforce a single inheritance tree. Group membership enables possible communication and access under a policy, but does not confer knowledge of all historical or future group records.

Each group has three distinct surfaces:

- **Information feed:** announcements, accessible records, and published claims with issuers and provenance.
- **Official positions and policies:** statements and enacted rules from authorized actors, retaining the decision history.
- **Derived belief summaries:** distributions of members' private confidence, public assent, dissent, and lack of awareness. These are read-only analytics, not new evidence.

Public conformity is a separate action from private belief. A person may obey or publicly endorse a rule they privately doubt. Dialogue prompts should receive only public information about other people's positions unless private views were actually disclosed.

For the prototype, explicitly deliver announcements to eligible residents at an announcement location or through scheduled messengers. A resident away from town receives news only after a later contact or visit. Maintain an exposure record even when most residents eventually learn the same basic fact. Everyone may know that a fire occurred while only a few have evidence about its cause.

Store shared claim text and evidence once. Use per-recipient references initially; later, group feed cursors and cohort delivery records can compress delivery state. Any lazy delivery scheme must preserve eligibility, delivery time, historical membership, and exceptional absence. A cursor cannot retroactively grant knowledge during an earlier conversation.

Update group summaries incrementally when individual stances change. Count residents once per reported population, even if they belong to multiple overlapping groups. Show unaware members separately. Household and faction distributions matter more than a single average.

## Belief updates and provenance

Use a deterministic, configurable rule for the first release. This makes changes explainable and testable. It is a game mechanic, not a validated model of human psychology.

For each agent and proposition, keep a prior score and signed evidence contributions grouped by independent provenance family. Convert the bounded accumulated score to confidence in the range 0 to 1 using a monotonic function such as a logistic curve. Save the inputs to every revision.

Evidence strength depends on directness, the recipient's trust in the source for that domain, and the evidence type. Separate seeing a person near a building from seeing them ignite it. Source truthfulness is estimated from the agent's experiences, not read from the hidden scenario fixture.

Repeated versions of the same underlying account replace or refine that provenance family's contribution; they do not add independent corroboration. Two messages that ultimately cite the same witness share a family even if routed through different speakers. Different direct observations can contribute independently. Repetition may increase familiarity or perceived social pressure through separate bounded values.

When evidence is corrected or a source is discredited, recompute affected contributions and append a revision. Do not delete the original exposure. A direct witness may remain convinced while someone relying only on discredited hearsay changes their mind. Confidence changes should identify the evidence that caused them.

A summary derived from a person's own evidence carries the same provenance lineage. It cannot feed back as a fresh contribution. Belief in a group's reputation is a separate proposition from belief that one member committed an act. Generalization is optional, bounded, and influenced by existing relationships and dispositions; it is never a necessary inference in the rules.

## Relationships and cultural consequences

Store meaningful directed relationships only. Begin with household ties, workplace contacts, selected friendships, council relationships, and each trader's established contacts. There is no complete pairwise relationship matrix.

Use honesty trust and competence trust in the range 0 to 1, affection in -1 to 1, fear and familiarity in 0 to 1, plus explicit commitments. Update through a central table of bounded effects from verified actions or changes in the recipient's supported belief. Log every effect and its cause. Repeated gossip must not repeatedly apply the same reputation penalty for one accusation.

Personal relations can override group expectations in decisions: a resident distrusts the neighboring council but continues trading with a specific friend. Keep direct experience and group reputation as distinct inputs to utility scores. LLMs may propose an interpretation, but the social reducer bounds and records the resulting effects.

Support two initial policy choices: normal visitor access and a requirement that visiting traders have an escort near the granary. Three named council members vote; two affirmative votes enact a proposal. A subsequent vote can repeal it. Each vote must be an actual authorized action recorded in the journal, including in mock mode. An LLM describing a law does not enact it.

The escort policy has observable costs: guard time is consumed, an unescorted trade can be delayed, and completed trade volume may decline. Track attempted, completed, delayed, and refused trades separately. Household stock loss and scarcity can affect willingness to trade and willingness to support restrictions. Keep numerical effects configurable and attributed to explicit rules.

A candidate cultural interpretation, such as distrust of outsiders, is supported by measured attitudes and repeated behavior. It may become a remembered story or proposed norm through actual communications. Do not force every fire to produce prejudice or every correction to produce unanimity. For this short prototype, demonstrate divergence between households and between the town's public position and private beliefs; long-term intergenerational culture is deferred.

## Autonomous behavior and actions

Every NPC has a routine, needs, current intent, commitments, and an execution state. Routine actions need no model call. Use a small utility selector for work, rest, food, travel, trade, social contact, and responding to immediate danger. Social information influences utility inputs even when the agent has no inference budget.

Each resident may initiate at most one routine social contact per simulated hour; select from nearby known contacts, with a per-tick work cap. A contact can share one salient claim using a template. Conversation need not invoke an LLM for both participants. Consequential negotiation or uncertainty can enqueue a reasoning job instead. Record only exchanges that actually occur.

Initial executable actions are `Travel`, `Work`, `Rest`, `Eat`, `Speak`, `ShareClaim`, `OfferTrade`, `AcceptTrade`, `MakePromise`, `FulfillPromise`, `Investigate`, `ProposePolicy`, and `Vote`. Engine rules supply emergency escape behavior. `Investigate` can visit a known location or request testimony; it cannot return hidden cause data directly.

Trades validate both participants, proximity, ownership, quantities, price acceptance, and balances in one idempotent transaction. Promises resolve through completed actions or simulation-time deadlines. Agent death or departure must resolve or explicitly suspend related interactions.

## Reasoning provider and response contract

Use one provider interface with mock, recorded replay, and live implementations. The mock provider uses only the same filtered context supplied to live inference. It must not access privileged fixture data. It should generate varied but seeded choices from beliefs and goals rather than hardcode the final town-wide outcome.

A job contains actor ID, job kind, snapshot sequence, relevant dependency versions, permitted action choices and referenced IDs, deadline, and token limits. The response schema contains optional speech, zero or one proposed action, cited evidence IDs, and bounded memory proposals. Limit memory proposals to two. The entire serialized response, including its structure, fits the output limit; speech alone does not receive an additional allowance. Reflection jobs return summaries or interpretations and cannot execute physical actions. Avoid recursive tool loops in this release.

Validate schema, actor identity, permissions, allowed references, relevant state versions, action prerequisites, and idempotency before accepting a response. Recheck live stock and target availability. Dependency validation should be specific to the plan; an unrelated person's movement must not invalidate every outstanding job. Reject superseded dialogue turns and proposals arriving after their deadline.

Record emitted speech as attributed speech. Unknown assertions are not promoted to verified evidence. For recognized claims, link statements to the existing proposition and distinguish assertion from new direct observation. Provider output cannot choose a new evidence root to make hearsay look independently corroborated.

Live inference uses an explicitly configured endpoint and model; keep provider-specific request translation in the adapter. Credentials come from the implementation environment and are never written to saves, prompts, or logs. The default provider is mock. An unavailable provider leaves routines functioning and returns a clear dialogue status. Use neutral grounded fallback speech when available; do not invent a completed investigation or event.

## Reasoning budget and scheduling

The initial budget is global across all residents, visitors, player conversations, and group-role jobs. It is measured in real time and does not refill faster when simulation time accelerates.

| Class | Maximum dispatches per rolling 60 seconds | Use |
|---|---:|---|
| Dialogue | 6 | Player-facing conversation |
| Decision | 4 | Consequential replanning or negotiation |
| Reflection | 2 | Individual or group consolidation |
| Total | 12 | Every provider request, including retries |

Hard ceilings are 2,000 complete input tokens and 200 generated tokens per dispatch, with global rolling allowances of 24,000 input and 2,400 output tokens. These are starting configuration limits, not a throughput guarantee. The adapter must account for schema and message overhead. Use the provider's tokenizer when available; otherwise use a conservative bound on the fully serialized request and reconcile against returned usage. An accounting underestimate is a reported budget fault and blocks further dispatch until resolved; do not silently claim exact enforcement with an unknown tokenizer.

Reserve input cost and the full output allowance before dispatch. Bound output using the provider API. Charge failures, timeouts, retries, and provider-internal billable reasoning where exposed. For this release, choose a mode with bounded output and no unbounded hidden reasoning or tool calls. If billing semantics cannot satisfy the stated cap, disable that adapter configuration with a clear reason. Optional future embeddings require a separate budget.

Allow two requests in flight, with at most one background request so a dialogue slot remains available. The queue holds at most 128 pending jobs. Coalesce pending work by actor, kind, and topic; an updated conversation supersedes the older pending job. Do not generate one reflection per NPC at midnight. Queue reflection only after significant new evidence or unresolved conflict.

Within each class, prioritize consequence, urgency, novelty, and waiting time, with a per-actor cooldown and fair rotation among similarly ranked jobs. Log the priority inputs. Start with fixed class allowances; borrowing unused capacity is deferred. Calls still obey concurrency and token limits.

Use a 15-real-second deadline for dialogue and 60 seconds for background jobs as configurable starting values. Do not retry an expired turn. Permit at most one retry for a transient background failure when the job remains useful, and count it as another dispatch. Cancellation does not assume a request stopped billing. Hold its reservation until completion or conservative settlement of the full allowance.

No synchronous provider or database work may block the ECS frame. For live UI, expose queued, thinking, failed, and expired states. Pending reasoning does not stop work routines, fleeing, or combat. The rolling dispatch ledger must survive save/load; restarting cannot reset spending limits. On uncertain wall-clock restoration, apply a conservative cooldown. Tests use an injected clock.

## Persistence and replay

Use SQLite for the local journal, projections, snapshots, and indexes, accessed by a single ordered writer. Keep the social reducer's in-memory state independent of SQLite. Journal records and projection changes from a committed social transaction must be persisted atomically. Stable sequence numbers and transaction IDs provide deduplication.

Asynchronous writes are not instantly durable. Expose the last acknowledged sequence. A save freezes the social mutation boundary, requests a checkpoint, and reports success only after the writer acknowledges all included records. A full writer queue must trigger backpressure: pause settlement game time and authoritative event producers at a safe frame boundary while leaving the UI responsive. Do not let continuing physical actions overflow an unbounded secondary queue. On persistence failure, keep the last valid save and report the error. A process crash may lose unacknowledged mutations; never describe those as durably saved.

Save world seed, schema/config versions, simulation clock, ID allocators, agent state, stock, commitments, groups, beliefs, exposures, policies, route state, and seeded RNG streams. Rebuild Bevy bindings after load. Recover or expire unfinished reasoning jobs without re-executing an already committed action; preserve conservative budget reservations for requests with unknown billing status.

Store enough scenario world state to restore the granary aftermath, logical stock, character positions, and supported player actions. General terrain saves are not a prerequisite. Settlement mode should initially disable arbitrary terrain building/sculpting, or explicitly implement persistence of those edits before enabling them. Combat and character damage still need consistent saves.

Record accepted reasoning outputs, rejected outputs and reasons, external/player inputs, their application times, provider/model versions, and input hashes. Replay recorded inputs and results through the same reducer without making provider calls. Compare social-state hashes at checkpoints. This guarantees replay of recorded decisions, not regeneration of identical live model responses or bitwise identity of the rendered physics scene.

## Player interface and developer inspector

The player needs a conversation panel, acquired-evidence list, trade and promise controls, and a readable indication of town announcements and current policy. Opening text input releases mouse capture and suppresses combat controls until the panel closes. Keep raw IDs and model budgeting details in the developer inspector.

The inspector should answer: what does this NPC know, where did they learn it, what do they believe, why did that belief change, and how does it influence the next action? Show evidence lineage, opposing evidence, relationship changes, commitments, group memberships, public versus private stances, active intent, and job status.

Include group views for awareness, confidence distribution, official policy, household differences, and trade outcomes. Include a distinct privileged truth view for debugging. Never reuse its data projection to construct prompts.

Budget telemetry includes queue depth and age, dispatches by class, token reservations and actual usage, latency percentiles, timeout and rejection counts, retries, background starvation, and per-agent allocation. CPU telemetry includes social reducer work, event fanout, persistence backlog, path failures, and frame-time overhead.

## Scaling boundaries and performance targets

Implement 28 NPCs explicitly. Benchmark larger logical populations at 240 and 2,400 residents using headless or coarse routines while leaving the global inference allowance unchanged. Do not render every synthetic citizen or claim equivalent individual deliberation at every scale.

Use spatial buckets for perception, sparse relationship edges, indexed claim lookup, and incremental group summaries. Work should track relevant events, recipients, contacts, and changed beliefs. Avoid all-pairs agent scans, repeated full journal scans, and repeated comparisons of every stored schema. A widely witnessed event still has delivery cost; shared storage does not make dissemination free.

Start with a 2 ms per-frame work slice for settlement social processing, excluding existing physical simulation, rendering, and remote inference. Process bounded work units and report any unit that overruns the slice. Preserve due-event order and report simulation lag rather than skipping consequences. This is a scheduling target to measure, not a hard real-time guarantee.

Measure a five-minute release-build run after warmup at the same seed, route, and hardware. Target p95 added main-thread settlement work below 2 ms and p99 below 5 ms for the 28-NPC scene. Capture baseline and enabled runs, record hardware and build settings, and investigate regressions rather than averaging away spikes. Report live provider latency separately; select the model after a representative dialogue benchmark.

For larger populations, report events processed per second, delivery lag, memory growth, database size, queue age, contacts simulated, and the fraction of agents receiving LLM reasoning. Distant cohort simulation, distributed regions, and semantic search are later work, each requiring fidelity measurements.

## Acceptance contract

The prototype is complete when the following can be demonstrated and tested:

| ID | Required result |
|---|---|
| A01 | Exactly 24 residents in six households and four visitors spawn with stable identities; default Dungeon Core startup remains functional. |
| A02 | The player can converse, trade, promise aid, present evidence, and observe NPC routines without a live provider. |
| A03 | Hidden cause and unobserved testimony never appear in an agent context; an absent resident learns news only through valid delivery. |
| A04 | Ten retellings of one testimony do not create ten independent evidence contributions or ten reputation penalties. |
| A05 | Contrary evidence produces traceable belief revisions while preserving historical beliefs and exposures. |
| A06 | At least two households can maintain different private views; public conformity, official policy, and consensus remain distinct. |
| A07 | Council rules change only through authorized votes, and an escort policy produces measurable consequences for guard time and trade. |
| A08 | Budget, queue, concurrency, retry, timeout, and cancellation accounting remain bounded during a burst of requests. |
| A09 | Slow or unavailable inference leaves physical reactions and routine behavior functional; stale proposals cannot duplicate transfers or act on dead targets. |
| A10 | Save/load preserves knowledge, policy, commitments, stock, identities, and conservative budget state; recorded replay reproduces social checkpoints. |
| A11 | The inspector explains beliefs and decisions through evidence without leaking privileged records into prompts. |
| A12 | Release benchmarks report CPU, persistence, memory, and inference metrics at the specified population sizes with clearly stated fidelity. |
| A13 | A configured live provider completes a real conversation, consequential decision, and reflection through the same validation and budgeting path. If unavailable, this criterion remains explicitly outstanding. |

## Research context

[Memory Beyond Recall](https://arxiv.org/html/2606.09483v1) motivates revision history, evidence-linked abstractions, and asynchronous consolidation. Its evaluations concern conversational memory, not embodied settlements. The group belief model, deterministic update rules, economy, budgets, and acceptance criteria here are game-system design choices.

[Project Sid](https://arxiv.org/html/2411.00114v1) is a related example of agents in interacting Minecraft societies. [AgentSociety](https://arxiv.org/html/2502.08691v1#S6.SS3) documents larger social simulations and identifies inference as a major performance constraint. Neither establishes Facet's local runtime capacity; use the prototype measurements to choose later scale and hardware.
