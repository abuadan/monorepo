# M7-06 Certainty core: known, unknown and conflicting facts

Type: task
Status: open
Blocked by: chronicle-m07-names/03

## Goal

Every fact Chronicle holds says how certain it is and why, so nothing derived from incomplete information is reported as certain, and unknowns can be found and fixed rather than tolerated (decisions.md, 13 December 2026, D10). Rewritten from "Complete, Partial or Unresolved results".

## Slice

`SELECT * FROM ext.events`, where no source lists schema `ext`, gives `Unknown(NoSource)` for `ext.events` and every output column that depends on it, as one finding with a fix ("add a source for schema `ext`"), and the CLI summary counts unknowns by root cause.

## Touches

- a public certainty type (`Certain<T>` or similar) with `Known(value)`, `Unknown(reason)` and `Conflicting([(value, source)])`, whose API forces callers to handle each state (`#[must_use]`, no shortcut that reads it as known; conventions R13)
- typed reasons `SyntaxError { at }`, `NoSource`, `IncompleteSource`, `SessionSetting`, `NotChecked`, `DependsOn(root)`, each with an owner: the user, Chronicle or the dialect
- provenance on every fact: observed (source and time), inferred, asserted, built in
- `Complete | AtLeast` on catalog sets, replacing the "completeness flag per schema"; under `Complete` absence is a known fact, under `AtLeast` a miss is `Unknown(IncompleteSource)`
- automatic propagation (`DependsOn`), and statement and project labels derived from it (replacing `Complete | Partial(reasons) | Unresolved(reasons)`)
- CLI: unknowns the user can act on are findings with a fix; Chronicle's and the dialect's are counted by construct; the summary ranks root causes

## Done when

- test: `SELECT *` over a relation from an `AtLeast` source is `Unknown(IncompleteSource)` with the reason on every dependent column
- test: a definite miss against a `Complete` source is still an error
- test: an unknown column in an otherwise known relation is `Unknown` when the relation's columns are `AtLeast`
- test: a dependent of an unknown fact names the root cause, and the summary counts one root, not every dependent
- test: `NotChecked` parts are counted, not reported one note per part (D2)

## Out of scope

- `Conflicting` between sources (M11-02, which uses this type)
- per-environment facts and the environment's design (grooming item 3)
- acceptances, baseline, ratchet, coverage, freshness and explain (D10 items 24 to 31; storage is grooming item 4): follow-up tickets once the config question is settled

## Docs

- design.md layers ("unknown is not wrong" scoped to correctness)
- roadmap.md catalog and binder
