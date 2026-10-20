# Facet settlement prototype handoff

Build a playable settlement with 24 persistent residents in six households, four visiting traders, shared community memories, individual beliefs, relationships, and a bounded allowance for LLM reasoning. The player can investigate a granary fire and influence how competing accounts affect trust, trade, and local policy.

The handoff contains two documents:

- [Design](design.md): scope, data ownership, memory and belief rules, Facet integration, reasoning budgets, persistence, and acceptance criteria.
- [Implementation plan](implementation-plan.md): eight sequential phases, deliverables, dependencies, checks, and proposed launch commands.

The design is an implementation proposal dated 2026-10-19. Existing engine integration points are identified separately from proposed systems. Budget numbers are initial configuration limits; performance targets require measurement on the implementation machine.

These files live in `art/` because this authoring session may only write there. Engine implementation belongs in a repository-root Claude Code session, subject to that session's repository instructions. No engine code or project configuration was changed to produce this handoff.

## Prompt for Claude Code

```text
Build the Facet settlement prototype described in:
  art/docs/settlement-prototype/design.md
  art/docs/settlement-prototype/implementation-plan.md

Read both documents and the applicable repository instructions first. Inspect
the current code before choosing exact integration points; the documents
describe the repository as inspected on 2026-10-19.

Work through phases 0 through 7 in order. Keep the default Dungeon Core demo
working. Build the social simulation and deterministic mock provider before
adding live inference. Preserve the distinctions among world truth, exposure,
personal belief, group consensus, and official policy. Enforce the global
reasoning budget across every provider call, including retries.

Deliver the playable 24-resident scenario, tests, inspector, save/load and replay,
benchmark report, and launch instructions. Report phase completion against the
exit criteria. Treat larger populations as benchmarks of the specified reduced
simulation, not evidence of equally detailed autonomous citizens. Use the
bounded alternatives in the plan when infrastructure is unavailable; do not
silently omit live inference or present proposed commands as already working.
```

This prompt starts implementation; it does not request deployment, paid infrastructure provisioning, or repository publication.
