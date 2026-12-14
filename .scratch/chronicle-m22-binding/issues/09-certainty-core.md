# M22-09 Certainty core

Type: task
Status: open
Blocked by: chronicle-m22-binding/02

## Goal

Every fact Chronicle holds says how certain it is and why, so nothing derived from incomplete information is reported as certain, and unknowns can be found and fixed (D10; design.md, certainty in practice).

## Slice

`SELECT * FROM ext.events`, where nothing defines or declares `ext.events`, gives `Unknown(NoSource)` for `ext.events` and every output column that depends on it, as one finding with a fix ("declare or refresh this source"), and the summary counts unknowns by root cause.

## Touches

- a public `Certain<T>` with `Known(value)`, `Unknown(reason)` and `Conflicting([(value, source)])`, whose API forces callers to handle each state (`#[must_use]`, no shortcut that reads it as known; R13)
- typed reasons `SyntaxError { at }`, `NoSource`, `IncompleteSource`, `SessionSetting`, `NotChecked`, `DependsOn(root)`, each with an owner: the user, Chronicle, or the dialect or extension author
- provenance on every fact: observed (source, time), inferred, asserted, built in
- `Complete | AtLeast` on sets: under `Complete` an absence is a known fact, under `AtLeast` a miss is `Unknown(IncompleteSource)`; project-defined relations are `Complete` for their columns
- partial facts with certainty per part
- automatic propagation (`DependsOn`), with statement and project labels derived from it
- output: actionable unknowns are warnings with fixes; Chronicle's and the dialect's `NotChecked` are counted by construct, never one note per part (D2); the summary ranks root causes; coverage is reported as its own number

## Done when

Tests first (conventions.md).

- `*` over a relation from an `AtLeast` source is `AtLeast` with the reason on each unknown dependent
- a definite miss against a `Complete` relation is still an error
- a dependent of an unknown fact names its root, and the summary counts one root, not every dependent
- `NotChecked` parts are counted by construct

## Out of scope

- sources with times and precedence (M24, M28); acceptances, baseline and ratchet (M24); explain in the language server (M30)

## Docs

- design.md certainty in practice, if the API differs; `chronicle-binder` `//!` docs
