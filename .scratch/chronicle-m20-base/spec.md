# M20 Base foundations

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md#m20-base-foundations)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Goal

The base is ready for binding a project (M22): the ANSI dialect has its real name, the dialect layer is split by who reads what (D90), dialects (ANSI included) are typed hooks with no string links, real-world Postgres parses (at least 95% of a frozen corpus) and lowers into an owned AST that has a place for every clause, and text can come from a source set with mapped spans back to the original.

## What a user can do when it is done

```sh
chronicle check models/ --dialect postgres   # real-world Postgres parses through typed hooks (95% of the frozen corpus)
chronicle check models/ --dialect ansi       # `ansi` is the default; `standard` is gone
```

A library user lowers a Postgres file that parses to the owned AST, walks it with `Visit` and rewrites it with `VisitMut`; what is not analysed yet is counted as not checked. A user builds their own `chronicle` binary with their own dialect registered.

## Done when

- **parse-rate floor:** at least 95% of the statements in the frozen Postgres corpus (18) parse with `--dialect postgres` with no syntax error, measured by `corpus_report`; the upstream sqlparser-rs Postgres rate is reported beside it and never falls below its value when M20 started
- wrong acceptance is measured for Postgres and SQLite and recorded (21), no statement on a list of what must stay rejected is accepted, and operators group as in Postgres's grammar (D86)
- every statement of the frozen Postgres corpus that parses lowers with no construct dropped: every part not analysed yet is counted as `Unknown(NotChecked)` with a reason, and none is `DialectSyntax` for lack of a lowering (D2, D21; conventions R15)
- no dialect uses a string name: the `Rule` interpreter is deleted (D73)
- no crate below `chronicle-authoring`, nor the binder or catalog above it, names a dialect: each takes its part (language data, `Syntax`, `Lowering`), and ANSI is built in `chronicle-dialects` with the same API as every other dialect (D43, D90)
- `--dialect ansi` is the default and `standard` is an unknown dialect (D43)
- a test binary outside the Chronicle crates registers its own dialect through `chronicle_cli::run` (D74)
- a diagnostic in text produced from two files points at the original file and line through a mapped span (D72)

## Notes

- Order: 01 first (it renames files everything else touches). The hook rewrite is 02 → 09 → 10 → 16 → 11 → 12 → 27 → 28 → 30 → 31 → 03 (09 groomed the dialect layer into D90; 16 hardens the hook API before 11 adds places). 13, 14 and 15 (from the 14 December review) can start at once, 13 and 14 first because they make the claims true. 04 follows 10. The AST is 15 → 06 → 17. The corpus is 08 → 18.
- Postgres, split on 14 December 2026: 19 (statements with new first words) needs only 10, 11, 16 and 18, so it starts early; 20 (statements, `ALTER TABLE` forms) follows 03, and 32 (queries, expressions) follows 20; 07 builds lowering with Snowflake `QUALIFY` after 03 and 17; 21 lowers Postgres and records the floor. 05 runs alongside. 22 (the common lexical set, D91) can start at once and takes the lexical items of 03. 23 (token shapes) follows 22, and 24 (shape data on a token) follows 23; 25 (Unicode escapes as a content kind) follows 24, and 26 (no Unicode escapes with backslash-escaped quotes) follows 25. 27 to 29 were split from 12 on 22 December 2026: 27 (ANSI's word data) follows 12, 28 (SQLite on its own) follows 27, and 03 follows 31; 29 (literal words) follows 12 and lands before M22. 30 (Postgres and Snowflake on their own) was added on 23 December 2026. 31 (not supported yet, D93) and 32 (split from 20, once the failing corpus cases were grouped by cause) followed the same day. 33 (what an operator means, where a dialect differs) was added on 24 December 2026; it needs nothing and lands before 32. From there the order is: 30, 31, 03 (M21-01 beside it), 20 (M21-02 beside it), 32, 07, 21, then M21-03. Each ticket's `Blocked by` line is the source of truth.
- Dialect default schemas (`.default_schema("public")`) are removed in M21-03, not here.
- The floor is a milestone gate on real-world SQL, not a parity target (D86): the frozen corpus (18) is chosen before 19 starts, so the exit cannot be met by choosing what to include. 95% leaves room for genuinely rare syntax; what fails is listed in 21's Answer with a ticket or a reason.
- Carried from the archived and deleted M6 and M7 tickets: the hook tracer (M6-03), porting and deletion (M6-04), `run(registry)` (M6-05), the rename (M6-06), the AST shape (M7-08) and lowering hooks (M7-15).

## Tickets

- [M20-01 Rename `standard` to `ansi`](../chronicle-archive/chronicle-m20-base/issues/01-rename-standard-to-ansi.md)
- [M20-02 `SyntaxHook` tracer with SQLite `PRAGMA`](../chronicle-archive/chronicle-m20-base/issues/02-syntax-hook-tracer.md)
- [M20-03 Port every rule to hooks and delete the interpreter](issues/03-port-rules-delete-interpreter.md)
- [M20-04 `chronicle_cli::run(registry)` for user dialects](../chronicle-archive/chronicle-m20-base/issues/04-cli-run-registry.md)
- [M20-05 Source set and mapped spans](../chronicle-archive/chronicle-m20-base/issues/05-source-set-and-mapped-spans.md)
- [M20-06 Owned AST shape for core queries and expressions, and visitors](../chronicle-archive/chronicle-m20-base/issues/06-owned-ast-shape.md)
- [M20-07 Lowering hooks: the mechanism, with Snowflake `QUALIFY`](issues/07-lowering-hooks-postgres.md)
- [M20-08 Postgres corpus as the baseline, one file per dialect](../chronicle-archive/chronicle-m20-base/issues/08-postgres-corpus-baseline.md)
- [M20-09 Groom the dialect layer: parser engine, language facts, authoring](../chronicle-archive/chronicle-m20-base/issues/09-groom-dialect-layer-split.md)
- [M20-10 Split the dialect layer: `chronicle-language`, the hook API in the parser, `Dialect` in authoring](../chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md)
- [M20-11 Engine places and building blocks](../chronicle-archive/chronicle-m20-base/issues/11-engine-places-and-building-blocks.md)
- [M20-12 ANSI as a dialect](../chronicle-archive/chronicle-m20-base/issues/12-ansi-as-a-dialect.md)
- [M20-13 Count every clause lowering drops as not checked](../chronicle-archive/chronicle-m20-base/issues/13-honest-not-checked-count.md)
- [M20-14 State measured parse coverage, not "complete"](../chronicle-archive/chronicle-m20-base/issues/14-measured-coverage-in-readme.md)
- [M20-15 No stack overflow on long input](../chronicle-archive/chronicle-m20-base/issues/15-no-stack-overflow.md)
- [M20-16 Harden the hook API: end of input, no hangs, no silent kinds, nesting depth](../chronicle-archive/chronicle-m20-base/issues/16-harden-hooks.md)
- [M20-17 Owned AST shape for statements, constraints and effects](../chronicle-archive/chronicle-m20-base/issues/17-owned-ast-statements-and-effects.md)
- [M20-18 The frozen Postgres corpus](../chronicle-archive/chronicle-m20-base/issues/18-frozen-postgres-corpus.md)
- [M20-19 Postgres statements with new first words](../chronicle-archive/chronicle-m20-base/issues/19-postgres-statement-hooks.md)
- [M20-20 Postgres statements and `ALTER TABLE` forms](issues/20-postgres-statements-and-alter-table.md)
- [M20-21 Postgres lowering and M20's floor](issues/21-postgres-lowering-and-floor.md)
- [M20-22 The lexer knows only the common lexical set](../chronicle-archive/chronicle-m20-base/issues/22-common-lexical-set.md)
- [M20-23 Token shapes in the lexer; no unclassified tokens](../chronicle-archive/chronicle-m20-base/issues/23-token-shapes-in-the-lexer.md)
- [M20-24 A token carries the shape the lexer matched](../chronicle-archive/chronicle-m20-base/issues/24-token-shape-data.md)
- [M20-25 Unicode escapes are a declared content kind](../chronicle-archive/chronicle-m20-base/issues/25-unicode-escapes-as-content-kind.md)
- [M20-26 Unicode escapes never pair with backslash-escaped quotes](../chronicle-archive/chronicle-m20-base/issues/26-unicode-escapes-with-backslash-quotes.md)
- [M20-27 ANSI's word data](../chronicle-archive/chronicle-m20-base/issues/27-ansi-word-data.md)
- [M20-28 SQLite stands alone, and `FETCH FIRST`](../chronicle-archive/chronicle-m20-base/issues/28-sqlite-stands-alone.md)
- [M20-29 `NULL`, `TRUE` and `CURRENT_DATE` are not columns](../chronicle-archive/chronicle-m20-base/issues/29-literal-words.md)
- [M20-30 Postgres and Snowflake state themselves](../chronicle-archive/chronicle-m20-base/issues/30-postgres-and-snowflake-state-themselves.md)
- [M20-31 Say when a construct is not supported yet](../chronicle-archive/chronicle-m20-base/issues/31-not-supported-yet.md)
- [M20-32 Postgres queries and expressions](issues/32-postgres-queries-and-expressions.md)
- [M20-33 A dialect says what its symbols mean, where they differ](issues/33-a-dialect-says-what-its-symbols-mean.md)
