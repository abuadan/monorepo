# M22-04 In-file session state

Type: task
Status: open
Blocked by: chronicle-m22-binding/03

## Goal

Statements inside a file are the last layer of the resolution context (D48): `SET search_path`, `USE` and setting-changing `PRAGMA` change how later statements in the same file bind, until the end of the file. They are session-change statement effects (D23).

## Slice

`SET search_path = analytics; CREATE VIEW v AS ...` defines `analytics.v`, visible from other files; a later `SET search_path = staging` in the same file changes how following statements resolve, and nothing carries into the next file.

## Touches

- session-change effects recorded by lowering (M20-06) applied in file order by binding
- Postgres `SET search_path`, `set_config('search_path', ...)` with a constant argument; Snowflake and others' `USE` come with their dialects through the same effect
- a session change whose value binding cannot know (a non-constant argument) makes the following unqualified names `Unknown(SessionSetting)`
- explain (D10 item 31) records the statement that filled a level

## Done when

Tests first (conventions.md).

- the slice: `analytics.v` is visible from another file, and the second `SET` changes resolution for the statements after it only
- a file without `SET` resolves through the outer layers (M21-03) even when another file sets a path
- `SET search_path = (SELECT ...)`-style non-constant values give `Unknown(SessionSetting)` on the names after it

## Out of scope

- session carry between migration files (D55, M27)

## Docs

- design.md identity (layers), if the rules differ
