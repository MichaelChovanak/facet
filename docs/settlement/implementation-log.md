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
| 1 | Persistent identity model and event reducer | Complete | see git log "Settlement prototype, phase 1" |
| 2 | Knowledge, beliefs, relationships, inspector | Complete | see git log "Settlement prototype, phase 2" |
| 3 | Routine economy and the fire investigation | Complete | see git log "Settlement prototype, phase 3" |
| 4 | Collective decisions and cultural feedback | Complete | see git log "Settlement prototype, phase 4" |
| 5 | Budgeted reasoning with mock and failure modes | Complete | see git log "Settlement prototype, phase 5" |
| 6 | Durable saves, recorded replay, live inference | Complete except A13 (no credentials; adapter and offline tests done) | see git log "Settlement prototype, phase 6" |
| 7 | Performance, scenario validation, handoff | Partly complete: headless benchmarks, handoff and A13 (local model) done; rendered-scene timing not yet measured | see git log "Settlement prototype, phase 7" |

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

## Phase 1: identity and event ownership

- Typed monotonic IDs (`ids::IdAlloc`, saved), a global sequence number on
  every mutation, per-subsystem SplitMix64 streams (`ids::Streams`), the
  reducer `Sim::apply(input) -> Applied { seq, changes, rejected }` with a
  bounded follow-up queue (belief cascades) carrying explicit causes.
- Two clocks: `SimTime` (schedules, needs, deadlines of promises) and
  `clock::RealClock` (budgets, network deadlines; `ManualClock` for tests).
  Needs integrate lazily over simulated time; due transitions run in
  (time, sequence) order under `due_per_step`, with backlog and lag exposed.
- Bevy binding (`plugin`): `SettlementBody` maps entities to persistent IDs;
  a person who leaves loses their body and gets a new one on return.
  Blows and deaths are resolved to IDs in `PostUpdate` after `DamageSet`
  and before `human::fall_apart`. The player has a persistent ID.
- Persistence boundary: `persistence::Store` (`MemoryStore` now); the plugin
  hands every committed transaction (input, step, changes) to it, and a
  refused transaction stops production (backpressure) instead of queueing.
- Deviation: `Gathered` and `Broken` are not captured. In settlement mode
  terrain is locked, so neither can occur; capturing (and aggregating) them
  is deferred until terrain edits are enabled with persistence.

Exit evidence (`cargo test -p facet settlement`, 17 passed):
`the_same_inputs_give_the_same_state_and_journal`,
`duplicate_receipts_have_no_duplicate_effects`,
`a_person_who_leaves_and_returns_gets_a_new_body_and_keeps_their_identity`,
`a_death_is_captured_with_its_persistent_ids_before_the_body_despawns`,
`deaths_are_attributable_tombstones_and_end_dealings`,
`accelerated_time_runs_each_due_transition_once_and_never_skips` (10 s
and 5 min steps, and a 1-transition-per-step cap: one fire, three days of
rations, one alarm each; the capped run reports a backlog),
`snapshots_round_trip_ids_order_and_future`.

## Phase 2: knowledge and personal social state

- Vocabulary (`knowledge::Prop`): fire occurred, present, caused,
  deliberate, belongs to, testimony false, group dangerous, escort rule in
  force. Display text is generated per viewer (`Sim::prop_text`,
  `describe`); unknown people stay described, never named.
- Evidence vs assertion: `EvidenceRecord` (a physical trace or one
  person's perception, with where the observer stood) vs `Claim` (someone
  said it; the family is its evidence root, or itself if it has none).
  `Exposure` records each delivery (channel, speaker, institution, root).
- Perception of the fire from actual positions: flames within 18 m, smoke
  within 70 m, who stood at the scene, who had just left, people together
  elsewhere (alibis), the act itself only within 10 m; the actor remembers
  their own act. Traces are found by investigating the place afterwards.
- Beliefs (`beliefs`): prior + one contribution per provenance family
  (latest stance, strongest version), route discount by trust in the
  source's honesty and competence, logistic confidence, every revision
  stored with inputs and its predecessor. Discredited claims count zero but
  stay on record; repetition is a separate bounded pressure value;
  generalizations are `Family::Derived` and never feed back.
- Relationships: directed, central bounded effect table, one-shot effects
  keyed by cause, level effects (suspicion, lie exposed) applied once on
  entry and undone on exit, so gossip can't repeat a penalty.
- The single context builder (`context::build`) used by every provider:
  per-context handles, section budgets (500/300/400/500/300, 2000 total
  with framing, conservative 3 bytes/token estimate), critical constraints
  never dropped (the job is declined instead), counterevidence kept for
  disputed beliefs, episodes retrieved by participants, topic, place,
  importance and recency.
- Inspector: `inspect::agent_view` (knows, where from, believes, why,
  revision chain, discounted roots, public statements, relationships with
  their effects, commitments, utility scores, trade willingness, council
  concern), `group_view`, and a separate `truth_view` labelled privileged.
  In game: F2 / F3 / F4.

Exit evidence (`cargo test -p demo settlement`, all passing):
`an_absent_resident_learns_of_the_fire_only_through_a_valid_delivery`
(Maud, away on day 2, holds nothing and gets no context; after returning
she is told by someone), `a_witness_knows_more_than_someone_who_heard_the_announcement`,
`ten_retellings_make_one_contribution_and_one_reputation_penalty`,
`independent_witnesses_add_up_where_retellings_do_not`,
`contrary_evidence_revises_beliefs_and_keeps_the_history` (two coworkers'
alibis discredit the false accusation; suspicion falls; the earlier
revision, the discounted root and every exposure remain; trust in the
liar falls once), `private_stances_reach_others_only_as_public_positions_they_heard`,
`hidden_truth_never_changes_an_uninformed_persons_context` (byte-identical
serialized contexts for all 29 people across two fixtures before they
diverge, and across five randomized rewrites of every hidden field; no
context mentions a fixture), `the_inspector_explains_a_belief_through_its_evidence`.

Fixes found by these tests: a testimony's "where the teller stood" was
the observed place (so honest reports looked contradicted); errands were
missed between hourly reconsiderations (now a one-off wake at their
start); a relayed account's time was the retelling, not the sighting;
contributions' exposure lists went stale when confidence didn't move;
contacts are now an exchange of news (a returning resident hears it).

## Phase 3: playable without inference

- Routines: lazily integrated needs (hunger, fatigue, social), a utility
  selector over rest, eat, work, trade, socialize, investigate, council,
  escort and flee (scores and the chosen reason are kept on the intent),
  scripted errands, trips away. Every choice works with no reasoning budget.
- Arbitration (`plugin::steer`, ordered after `human::flee`, before
  creatures move): a body with `Flee` is left to the engine; armed guards
  get `Armed::goal` (combat chases foes first); a body in a conversation
  stands and faces the player; otherwise it walks its route or stands at
  its spot. Non-settlement creatures are untouched.
- Waypoints: arrival is reported only within reach of the waypoint being
  walked; no progress for 6 s reports the segment blocked; the reducer
  invalidates it for an hour and reroutes or records `Unreachable`.
- Economy: grain, firewood and coins in one ledger; work makes goods only
  for time actually spent at the work place; the evening meal eats a day's
  grain; morning rations scale with the granary's stock (the fire's 60%
  loss cuts them); a daily wagon restocks the traders. Trades are one
  idempotent transaction checking both people, proximity, stock and
  balances; promises resolve by delivered goods or breach at the
  deadline, and are suspended if a party dies or leaves.
- The fire: three fixtures (accident by the keeper; arson by the lamp-oil
  trader, who slips away 45 minutes later; accident plus a knowingly false
  accusation of the grain trader by a resident who was at the workshop),
  a 7 m hazard for two hours, the burnt granary and embers in the scene,
  traces to find (the keeper's smashed lantern, or the trader's marked
  flask), the alarm at the meeting stones and a messenger round the homes.
- Player: T talk (ask what they saw, show evidence, buy, sell, give,
  promise, keep a promise, free text), I search, J evidence. Speech names
  people the way the speaker knows them; a listener learns a name by
  hearing it.

Exit evidence:
- `a_player_spends_a_day_trades_keeps_a_promise_and_investigates_the_fire`
  (demo): buy from a trader, promise grain and keep it (trust rises),
  trigger the fire early, find the lantern by searching, interview a
  witness, show the lantern to a councillor (his belief that it was
  deliberate falls below 0.25), presenting unheld evidence is refused,
  every resident rests, eats and works through the day, goods conserved.
- `the_fire_changes_stock_and_knowledge_exactly_once`,
  `an_unreachable_destination_is_reported_never_arrived` (demo);
  `immediate_danger_overrides_a_pending_conversation`,
  `a_body_that_cannot_progress_reports_its_segment_blocked_and_never_arrives` (facet, Bevy app with
  manual time).
- Rendered: `--settlement --settlement-fire-at 3 --settlement-speed 4
  --settlement-talk Nell --settlement-talk-at 14 --shot ...` shows the
  panel with Nell's answers and the player's evidence list.

## Phase 4: collective decisions and feedback

- Groups keep a feed (announcements with issuers), official policy with
  its ballots, and incremental summaries (private confidence bands, public
  support/opposition, unaware counted separately; each person once per
  group). Summaries are never an item anyone can hold.
- Council: a daily meeting where the most concerned councillor may propose
  (concern = their own beliefs about visitors and the town's loss); the
  proposer votes yes; the others vote (reasoning job or, at the close, the
  rule vote) through the same `act` validation; the second yes enacts, the
  second no or the close fails it; repeal is another ballot. Enactment is
  announced at the stones and by messenger; attendees then take public
  positions on the stated rationale (the neighbouring town is dangerous):
  deferent, guarded people may assent publicly while privately doubting.
- Escort rule: guards escort visiting traders at the market and granary
  (time recorded), unescorted trades wait 20-minute rounds and are refused
  after an hour; a guard waves through a trader they like, and a resident
  can vouch for a friend. Trade outcomes counted separately (attempted,
  completed, delayed, refused, expired, volume, escort minutes, by day).
- Economy rebalanced so trade actually flows (households buy what they
  lack and sell surplus firewood; rations at most three a day).

Exit evidence (`cargo test -p demo tests_council`):
`households_hold_different_private_views_of_the_same_accusation` (false
accusation, seed 7, day 2 20:00: Thatcher household mean 0.47 vs Fenwick
0.15), `rules_change_only_through_authorized_votes_and_can_be_repealed`
(non-councillor and player proposals refused, one vote enacts nothing,
duplicate and non-member votes refused, speech claiming a law changes
nothing, two votes enact, closed ballots take no votes, repeal by ballot),
`the_escort_rule_costs_guard_time_and_trade` (same seed with vs without
the rule from day 1 07:30 to day 3 18:00: 839 vs 0 guard escort minutes,
6 vs 0 delayed, 6 vs 0 refused, completed 18 vs 18 because refused
buyers came back; the council then repealed the rule on its own),
`a_correction_moves_hearsay_but_not_a_witness` (arson: a councillor's
"it was an accident" lowers 9 of 12 hearsay believers; the keeper, who
saw the act, barely moves), `group_summaries_never_feed_back_into_members_beliefs`,
`a_personal_friendship_overrides_the_group_rule_at_the_stall`.

## Phase 5: bounded asynchronous reasoning

- `reasoning::Provider`: non-blocking `start` / `poll` / `cancel`, with an
  `Accounting` description; a configuration whose output isn't bounded by
  the API, or that may bill unbounded hidden reasoning, refuses to dispatch
  (`unusable`). Providers: `MockProvider` (decides only from the request
  strings, seeded per job and attempt; answers inside the 200-token
  ceiling) and `ScriptedProvider` (latency, transient/permanent failures,
  hangs, over-reported usage, raw text) for tests.
- `reasoning::Scheduler` (real time only, injected clock): rolling ledger
  of every dispatch including retries (6 / 4 / 2 / 12 per 60 s), input
  reserved from the context's conservative estimate (≤ 2,000) and output at
  200 before dispatch, 24,000 / 2,400 token windows, 2 in flight with at
  most 1 background, a 128-job queue coalescing by (person, kind, topic),
  priority = consequence + urgency + novelty + waiting time with a 20 s
  per-person cooldown and least-recently-served rotation among similar
  ranks, 15 s / 60 s deadlines, one retry for transient background
  failures, abandoned (timed-out) requests keeping their slot and full
  reservation until the provider reports or 120 s settlement, an
  underestimate fault that blocks dispatch until resolved, and the
  dispatch-decision log with its priority inputs.
- Reducer validation (`proposals`): idempotent completion, job identity,
  actor present, speech length, ≤ 2 memories, reflections can't act or
  speak, only offered handles, plan-specific dependency versions
  (conversation turn, ballot, stock, alive), then the ordinary `act` path;
  memories must cite something the person holds and are stored with
  provider, model, job and sources; speech is attributed words only;
  shares keep their original root.
- Requests: player free text (dialogue), a councillor's vote and whether
  to propose (decision; the rule decides at the close or after 20 minutes),
  reflection when a fire belief has strong evidence both ways (at most once
  in six simulated hours per person), unanswered jobs dropped after four
  simulated hours.
- Game: `--settlement-provider mock|off` (mock default, 700 ms latency),
  HUD status line, per-conversation state in the panel (queued, thinking,
  expired, failed, refused), F6 budget telemetry.

Exit evidence (`cargo test -p facet reasoning` and settlement tests):
`rolling_limits_hold_exactly_at_the_minute_boundary` (exactly 6/4/2 in the
first minute; capacity returns at 60.000 s, not before),
`every_retry_is_a_counted_dispatch` (3 jobs × 2 attempts = 6 dispatches;
dialogue not retried), `a_burst_of_a_thousand_requests_stays_inside_every_cap`
(queue ≤ 128, every window within caps over 10 minutes, ≤ 1 background in
flight), `an_input_underestimate_is_a_fault_that_blocks_dispatch_until_resolved`,
`a_timeout_frees_the_turn_but_keeps_the_slot_and_reservation_until_settled`,
`a_dialogue_slot_stays_free_while_background_work_waits`,
`equally_ranked_people_share_dispatches_fairly` (10 people: 9 each),
`newer_requests_supersede_and_pause_stops_dispatch`,
`the_spending_ledger_survives_a_restart_conservatively`,
`stale_or_unauthorized_proposals_are_refused` (newer turn, duplicate
completion, unoffered handle, someone else's item, dead speaker),
`a_late_trade_answer_cannot_trade_twice`,
`reflections_cannot_act_and_memories_must_rest_on_what_is_held`,
`the_mock_decides_from_the_request_alone`,
`a_hung_provider_never_stalls_routines_or_flight` (Bevy app).
Rendered: `--settlement-say "Who do you think started the fire?"` shows a
mock-reasoned reply; `--settlement-view budget` the telemetry.

## Phase 6: persistence, replay and the live adapter

- `persistence::SqliteStore` (rusqlite, bundled SQLite): one writer thread
  owning the connection, fed through a bounded queue (8,192 in the game).
  Each batch of committed transactions and their projection rows (events,
  exposures, revisions, other changes) is one SQL transaction; the writer
  acknowledges the highest sequence it wrote. A full queue hands the
  transaction back (`Refused`) and the plugin stops production at the
  frame boundary (bodies stand, UI live) until it drains.
- Sessions are recordings: the initial state, every committed input with
  the step it followed, state-hash checkpoints every simulated hour,
  reasoning outcomes (accepted, rejected with reason, failed, late) and the
  spending ledger. `persistence::replay` runs one back through the reducer
  with no provider and compares every checkpoint.
- Saves (F5, or `--settlement-save-at S`): the social boundary freezes, the
  writer writes everything before it, then the save file (state, ledger,
  versions) to `<name>.tmp`, renamed into place; success is reported only
  on the writer's acknowledgement. New names each time; an existing file is
  refused unless overwrite is confirmed. Loads check save and record
  versions (clear errors for unsupported or corrupt files), expire
  reasoning that was in flight (never re-run), restore the spending ledger
  conservatively, rebuild bodies from persistent IDs and the burnt granary
  from state. The ledger also survives runs without saves (read back from
  the last session recording).
- `reasoning::live::LiveProvider`: Anthropic Messages over HTTPS (raw HTTP,
  no Rust SDK), one worker thread per request, `FACET_LLM_MODEL` required,
  credential from `FACET_LLM_API_KEY` / `ANTHROPIC_API_KEY` (redacted in
  Debug, never in bodies, saves or logs), `max_tokens` 200, low effort,
  text blocks only, refusal and max-tokens stops treated as no reply,
  429/5xx/408/409/network as transient (one retry, counted), other errors
  permanent. Server-side refusal fallbacks are not enabled: a fallback is a
  second generation the 200-token reservation can't bound. If the
  environment isn't configured the game runs with reasoning marked
  unavailable and says why.

Exit evidence:
- `cargo test -p facet persistence`:
  `a_session_is_durable_and_replays_to_the_same_checkpoints_without_a_provider`
  (SQLite session, 16+ checkpoints all matching, the recorded reply
  re-applied not re-requested, trades, ledger and relationship log equal),
  `saves_restore_the_world_at_pre_fire_post_fire_post_policy_and_mid_job_points`,
  `a_failing_writer_keeps_the_last_good_save_and_says_so`,
  `backpressure_stops_production_without_losing_or_reordering_anything`,
  `unsupported_or_corrupt_saves_are_refused_clearly`;
  `the_spending_ledger_survives_a_restart_conservatively` (phase 5).
- `cargo test -p facet live` (a local HTTP server, no network): request
  contract and usage reconciliation, failure classification, credential
  never shown.
- Rendered: a mock session with the fire and a reasoned reply, saved at
  16 s; `--settlement-load <save>` shows the burnt granary, the player's
  knowledge and the restored ledger (1/12 calls still counted);
  `--settlement-provider replay --settlement-replay <session>` printed
  `1290 inputs, 1 recorded reasoning results, 4/4 checkpoints matched, 0
  mismatches, provider calls 0`.
- **A13 outstanding**: no `ANTHROPIC_API_KEY`/`FACET_LLM_*` credentials and
  no local model server exist on this machine, so no real provider has
  completed a conversation, decision or reflection. Everything up to the
  network call is built and tested; see the launch instructions for the
  command that would close it.

## Phase 7: measurement and handoff

- Headless entry (`--settlement-headless`): the same reducer, scheduler,
  context builder and providers as the game, coarse movement, synthetic
  populations (households of four plus the four traders), paced or fast,
  an early fire, a scripted conversation load, and a windowless replay
  check (`--settlement-replay`).
- Rendered benchmark (`--settlement-bench S`, baseline with
  `--settlement-social off`): every settlement system times itself into
  one counter, so the number is the settlement's own work, not executor
  gaps.
- Two full headless rounds (28 / 240 / 2,400; paced, delayed mock, no
  reasoning, fast), a recorded scenario, and fixes for what they found:
  quadratic crowd perception, an unbounded fire step (now snapshot plus
  64-person chunks), holdings cloned per proposition, a group-membership
  scan, full-state hashing on the game thread every simulated hour (now a
  rolling transcript hash on the writer thread; full-state hashes at
  session start and end and at saves), market and route lookups, and
  recordings that weren't self-contained without SQLite's log (now folded
  in when a run ends). Record schema bumped to 2 for the state layout and
  rule changes; a save or recording of another version is refused with a
  message.
- Results and their fidelity: [benchmark-report.md](benchmark-report.md).
  Launch, controls, limits, versions and simplifications:
  [README.md](README.md).

Not done in this phase, with reasons:

- **Rendered-scene timing** (five minutes after warmup, with and without
  social processing): another application held the GPU at 100% all
  session (the engine's own default-game benchmark ran at 4 fps). The
  command to run it on an idle machine is in the report.
- **A round 3 with the optimized build**: round 2 was the last full set.
  Its background job was stopped by the session's low-memory guard after
  all eight runs had finished, and the instruction from that guard is not
  to restart it unasked. One post-fix verification of the 2,400 noon fire
  was run (worst step 437.9 ms → 60.7 ms).
- **A shipped recorded scenario**: one was recorded and replayed (5,448
  inputs, 20 recorded reasoning results, 14/14 checkpoints matched, no
  provider calls), but the later rule changes made it a schema-1
  recording that this build correctly refuses, so it was removed rather
  than shipped stale. One command makes a fresh one (README).

### Local model (after the handoff)

At the user's direction, live inference was tested on a local model
instead of a paid API. The live adapter gained Ollama and
OpenAI-compatible dialects beside Anthropic (`--settlement-provider
local`, `--settlement-model`), a model preload, a configurable input
estimate (2.5 bytes per token for live providers, after Qwen's tokenizer
left a call at 91% of its reservation at 3.0), per-call peak and fault
telemetry, rejection counts by reason, an explanation of the option
notation in the instructions, and third-person wording for a retold
confession.

After play-testing: replies are validated part by part (record schema 3).
A whole reply is still refused when it can't apply (stale, settled, the
speaker or listener gone); otherwise a disallowed reference, an
ungrounded memory or an action the rules refuse is dropped and recorded
with its reason while valid speech and memories stand, and a reply with
nothing valid left is refused. The design requires rejecting disallowed
references (it still does, per part) but not discarding the valid rest of
a reply. Also: a lenient reply parser (repeated keys, booleans and
numbers written as text, unreadable parts noted rather than fatal),
context handles in speech replaced by the names the speaker uses, a
copied option list sharing its first item, and a 60 fps cap with a local
model so the game leaves it GPU time.

Fixed after play-testing: a model reply could put words in the player's
mouth. Asked "How are you?", the model often answered with no speech and
the action "ask them what they saw" aimed at the player, and the rules
then ran the witness procedure on the player: the panel showed "You: I
didn't see anything that would help" (and, had the player held evidence,
would have shared it for them). Now nothing answers or shares for the
player: asking the player is only a spoken question, it is no longer
offered to the model in a conversation with the player (and refused if
proposed), and the instructions require speech in a conversation. Record
schema 4.

Second round of play-testing (the user's own session, then a repeatable
dialogue check, `dialogue_eval`). Causes found in the prompt itself:

- The player's in-world name was "You", so a context read "You hold 11
  grain" (the speaker) beside "Reply to You (P1)" (the player); the model
  confused the two ("Certainly, Berta", memories about the speaker
  written as if about the player). The player has no name in the world
  now: others know them by their look ("a traveller with a dusty pack",
  "the traveller ..." once met). "You" stays the interface's word.
- Small talk had nothing true to draw on (no knowledge, no memories), so
  the model invented. The context now carries the person's home, work,
  household and a log of today's activities and places (`Sim::day_log`,
  today only, at most twelve entries).
- The only action on offer in small talk was a trade template, so half
  of all replies proposed a trade, most malformed. Trade is offered only
  when the talk is of trade (an open offer between the two, or buying and
  selling words in the partner's last three turns), as ready-made fair
  offers from what the person holds; the validator asks the same question
  and drops a trade proposed out of the blue.
- The instructions now forbid helper phrasing and repetition and point
  small talk at the person's own facts; the task quotes the line to
  answer (a 7B model otherwise answered the previous one).
- A handle written inside text ("the traveller (P1)") resolves to that
  handle when it is the only one in the text.

Found on the way: an announcer (and a messenger) heard their own
announcement as news, so a person could hold a claim "told by you"; the
people list could repeat a person; one's own act read "You saw knocking
the lantern over yourself". All fixed. Record schema 5.

On 24 replies (qwen2.5:7b, two seeds): helper phrases 2 to 0, the player
called by the speaker's own name 1 to 0, unprompted trade offers in small
talk 5 to 2 (both after "I bought some grain", which counts as trade
talk), actions kept 11 of 16 to 8 of 8, memories kept 5 of 24 to 11 of
27, one reply lost at the output ceiling to none.

Memories (record schema 6). The question was whether a conversation can
be told apart as needing grounded memories or as small talk. It can,
structurally, without reading the words: a memory must cite an item the
person holds, and the context builder knows whether it offered any. With
none (small talk before anything has happened), the reply contract now
omits the memory field (`context::instructions(false)`); in the dialogue
check, all small-talk memories had been refused for citing nothing
(0 of 23 kept over two runs). The talk itself is remembered by the rules
instead, as the design asks of meaningful transitions: when the player
walks away (or two quiet hours pass), the other person gets one episode
naming the player, the place and the player's own lines, never the
model's words for them, which may be invented (`Sim::close_talks`). The
latest episode with a person also appears on their entry in the people
section (`last_met`), where a model looks when asked about them.

## Acceptance matrix

| ID | Result | Evidence |
|---|---|---|
| A01 | Met | `--settlement-selfcheck`: 24 residents in 6 households of 4, 4 visitors, 28/28 bound to distinct bodies, no Core/raid/wave entities or resources; default demo, `--flat`, `--model` screenshots unchanged; `cargo test` baseline (100 facet tests) still passing |
| A02 | Met | `a_player_spends_a_day_trades_keeps_a_promise_and_investigates_the_fire` (no provider); rendered panel screenshots (ask, evidence list) with `--settlement-provider mock` and `off` paths |
| A03 | Met | `hidden_truth_never_changes_an_uninformed_persons_context` (byte-identical serialized contexts across fixtures and five randomized hidden-field rewrites; no fixture names in any context); `an_absent_resident_learns_of_the_fire_only_through_a_valid_delivery`; the mock receives only the request strings (`the_mock_decides_from_the_request_alone`) |
| A04 | Met | `ten_retellings_make_one_contribution_and_one_reputation_penalty`; belief unit test of ten relays |
| A05 | Met | `contrary_evidence_revises_beliefs_and_keeps_the_history`; `a_correction_moves_hearsay_but_not_a_witness`; the player's lantern lowering "deliberate" in the play test |
| A06 | Met | `households_hold_different_private_views_of_the_same_accusation` (Thatcher 0.47 vs Fenwick 0.15); public stances on the rule's rationale recorded separately from private confidence; `group_summaries_never_feed_back_into_members_beliefs`; official policy only via ballots |
| A07 | Met | `rules_change_only_through_authorized_votes_and_can_be_repealed`; `the_escort_rule_costs_guard_time_and_trade` (839 vs 0 escort minutes, 6 vs 0 delayed, 6 vs 0 refused) |
| A08 | Met | Scheduler tests: minute-boundary limits, every retry counted, 1,000-job burst within every cap, output reserved in full, underestimate fault blocks dispatch, timeouts keep slot and reservation until settled, dialogue slot kept, fair rotation (9 each of 10), restart-safe ledger; headless runs held 6 dialogue calls a minute under a 7.5 load |
| A09 | Met | `a_hung_provider_never_stalls_routines_or_flight`; `immediate_danger_overrides_a_pending_conversation`; `stale_or_unauthorized_proposals_are_refused` (newer turn, dead speaker, duplicate completion); `a_late_trade_answer_cannot_trade_twice` |
| A10 | Met | `saves_restore_the_world_at_pre_fire_post_fire_post_policy_and_mid_job_points`; `a_session_is_durable_and_replays_to_the_same_checkpoints_without_a_provider` (also: a copied file alone replays; a changed input is caught); `the_spending_ledger_survives_a_restart_conservatively`; rendered save → load → replay (`4/4 checkpoints matched, provider calls 0`) |
| A11 | Met | `the_inspector_explains_a_belief_through_its_evidence`; F2/F3/F4/F6 views; the truth view is separate and never used to build contexts (A03 tests) |
| A12 | Partly met | Headless CPU, persistence, memory and inference metrics at 28 / 240 / 2,400 with fidelity stated, and a local model's latency, tokens and refusals ([benchmark-report.md](benchmark-report.md)); rendered-scene frame-time comparison not measured |
| A13 | Met (local model) | `qwen2.5:7b` on a local Ollama server through the same scheduler, context builder and validator: 26 calls across all three job classes, no timeouts, no budget fault, 9 refusals by validation; recorded and replayed with 0 provider calls, 19/19 checkpoints ([benchmark-report.md](benchmark-report.md)); in-game conversation screenshot. The hosted Anthropic dialect is tested offline only (no paid calls, at the user's request) |

## Final handoff checklist

- [x] Runnable settlement scene and default demo regression check.
- [x] Design decisions and deviations recorded with reasons (below).
- [x] All three fire truth fixtures and the player investigation flow.
- [x] Autonomous routines, trades, commitments and bounded claim sharing.
- [x] Private beliefs, public positions, council policies, observable consequences.
- [x] Inspector for evidence, relationships, groups, actions and budgets.
- [x] Mock and recorded-replay paths; live path exercised against a real (local) model (A13).
- [x] Save/load checkpoints and failure recovery.
- [x] Acceptance-test results and commands actually executed.
- [x] Larger-population benchmark report with fidelity stated; [ ] rendered baseline comparison.
- [x] Known limitations and remaining external blockers (README).

## Decisions and deviations

- Scenario construction lives in `crates/demo/src/settlement/scenario.rs` as
  proposed; the engine side is `crates/facet/src/settlement/`. Acceptance
  tests against the village therefore run under `cargo test -p demo`.
- Buildings are non-colliding meshes from the existing low-poly primitives,
  so routes stay unobstructed (as the plan allows before blockage handling
  is exercised by walls).
- Replay checkpoints: hourly checkpoints are a rolling hash of every
  committed transaction (input and changes), computed on the writer
  thread; full social-state hashes are taken at session start and end and
  at saves. Equal transcripts mean the same mutations in the same order;
  the end-of-session state hash confirms the final state. (Hashing the
  whole state hourly on the game thread cost ~280 ms at 2,400 people.)
- Fire perception is processed in chunks of 64 people per step from a
  snapshot of positions at the moment of the fire, so a large crowd's
  perception spreads over a few steps (evidence keeps the fire's time).
- Cancellation semantics: a timed-out request releases the turn (the
  person stops waiting, the UI says so, nothing is retried) but not its
  concurrency slot or token reservation, which stay until the provider
  reports or 120 s pass. This is the conservative reading of "cancellation
  does not assume a request stopped billing".
- Serialization: `serde` + `serde_json`, already in the dependency tree
  through Bevy; no new crates downloaded for phases 0–4. Maps keyed by
  tuples or enums are written as `[key, value]` pair lists
  (`ids::pairs`) so snapshots stay readable JSON.
