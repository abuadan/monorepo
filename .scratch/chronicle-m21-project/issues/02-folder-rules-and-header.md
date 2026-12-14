# M21-02 Folder rules and header override

Type: task
Status: open
Blocked by: chronicle-m21-project/01

## Goal

Files go to engines, not dialects, by folder rules; a header comment overrides for one file (D47). An environment spans several engines (D12).

## Slice

`models/**` goes to `warehouse` (Postgres) and `jobs/spark/**` to `lake`; one file under `models/` starts with `-- chronicle: engine=lake` and is read as `lake`. Each file is parsed with its engine's dialect.

## Touches

- several `[[files]]` rules and several engines per environment
- specificity: the most specific rule wins; two equally specific rules for one file are an error naming both rules and the file
- the header `-- chronicle: engine=NAME`, recognised before a dialect is chosen: only leading comment lines are read, with a fixed syntax every dialect lexes the same way
- a file matching no rule and no header is read as ANSI SQL: checks inside it run, and names from outside it are `Unknown(NoSource)` with one fix "assign this file to an engine", counted once per file, not per name
- a rule or header naming an engine the selected environment does not declare is an error

## Done when

Tests first (conventions.md).

- the slice's files are parsed with their engines' dialects (a dollar-quoted string is a string only in the Postgres files)
- `models/**` and `models/finance/**` both match `models/finance/a.sql`; the second wins
- two rules `models/*.sql` and `models/a.*` for `models/a.sql` are an error naming both
- an unmatched file's outside names give one "assign this file to an engine" finding

## Out of scope

- per-rule `search_path` (03); `migrations` keys on rules (M27)

## Docs

- design.md project description, if the header syntax differs
