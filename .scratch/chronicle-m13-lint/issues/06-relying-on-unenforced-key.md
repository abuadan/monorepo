# M13-06 Research: what counts as relying on an unenforced key

Type: research
Status: open

## Goal

Constraints carry a trust level (`Enforced`, `Declared`, `Relied`, `NotValidated`, `Unknown`; decisions.md, 13 December 2026, D7), and a habits rule should warn where a query relies on a key the engine does not enforce (D8). "Relies on" is not defined yet. Define it before writing the rule.

## Questions

- Which query shapes rely on uniqueness or a foreign key: a join expected to match at most once, a `GROUP BY` that leans on a key's functional dependency (the correctness check accepts only *enforced* keys, D24 item 9, so is this already covered?), `DISTINCT` assumed unnecessary, others.
- Which need derived properties (keys and fan-out through joins, D20) from a crate on top, and which the semantic model and constraints (M7-13) answer alone.
- Which engines make this common (Snowflake, BigQuery and Databricks declare keys without enforcing them) and how each spells trust (`RELY`, `NOT ENFORCED`): dialect behaviour, bound to the core trust levels.
- How statistics evidence (the statistics crate, D16) strengthens the warning when available, without being required.

## Done when

- a short write-up in this ticket under `## Answer`: the shapes the rule covers, the crates it needs, and a task ticket for the rule
- a dated decisions.md entry if the answer changes D7, D8 or D24

## Out of scope

- writing the rule (the task ticket this opens)

## Docs

- decisions.md
