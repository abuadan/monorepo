# M8-04 Open type mechanism

Type: task
Status: open
Blocked by: chronicle-m08-types/01

## Goal

Types are an open, low-level mechanism: Chronicle defines what a type is and ships the common ones as building blocks, and a dialect provides its own with the same tooling, quirks included (decisions.md, 13 December 2026, D4, D5). The closed `DataType` with `Other(String)` goes.

## Slice

A test dialect defines a type of its own (a newtype over a built-in integer with a different literal rule) in a few lines, and `SUM` over a column of that type type-checks because the type has the arithmetic capability.

## Touches

- capability traits (identity and parameters, equality, ordering, hashing, arithmetic, concatenation, nesting, path access, literal validation, ...); a type's category is the set of capabilities it implements
- built-ins as building blocks (`int32`, `int64`, `decimal(p, s)`, ...); each dialect binds its spelling to one, wraps one or replaces it
- casts as declarations between two types: applicability (implicit, assignment, explicit), can fail at run time or not, loses data or not; built-ins ship defaults that a dialect inherits, overrides, adds or removes
- literal validation as a capability; errors name the type and rule, never the contents (R10); validity that depends on an unstated session setting is `Unknown(SessionSetting)`
- `chronicle-types` replaced (R14)

## Done when

Tests first (conventions.md).

- test: a dialect-defined type with its own literal rule and casts
- test: `DATE '12-12-12-12-12'` is an error naming the type and the rule, without the literal
- test: a date literal whose format depends on an unstated `DateStyle` is `Unknown(SessionSetting)`

## Notes

- Comes before operators and casts (M8-02), which use the cast and literal-validation declarations made here, so nothing after the tracer (M8-01) is built on the closed `DataType` (ownership clarified 14 December 2026).

## Out of scope

- SQL-defined types (05)
- Postgres's operator signatures and cast table (02)

## Docs

- roadmap.md types
