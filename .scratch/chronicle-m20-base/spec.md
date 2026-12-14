# M20 Base foundations

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md#m20-base-foundations)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Goal

The base is ready for binding a project (M22): the ANSI dialect has its real name, dialects are typed hooks with no string links, every Postgres construct parses and lowers into an owned AST that has a place for every clause, and text can come from a source set with mapped spans back to the original.

## What a user can do when it is done

```sh
chronicle --check models/ --dialect postgres   # every Postgres file parses through typed hooks
chronicle --check models/ --dialect ansi       # `ansi` is the default; `standard` is gone
```

A library user lowers any Postgres file to the owned AST, walks it with `Visit`, rewrites it with `VisitMut` and prints it back with `Display`. A user builds their own `chronicle` binary with their own dialect registered.

## Done when

- the Postgres corpus lowers with no construct dropped: every part not analysed yet is counted as `Unknown(NotChecked)` with a reason, and none is `DialectSyntax` for lack of a lowering (D2, D21; conventions R15)
- no dialect uses a string name: the `Rule` interpreter is deleted (D73)
- `--dialect ansi` is the default and `standard` is an unknown dialect (D43)
- a test binary outside the Chronicle crates registers its own dialect through `chronicle_cli::run` (D74)
- a diagnostic in text produced from two files points at the original file and line through a mapped span (D72)

## Notes

- Order: 01 first (it renames files everything else touches). 02 → 03 is the hook rewrite. 05, 06 and 08 can run alongside it. 07 needs 03, 06 and 08.
- Dialect default schemas (`.default_schema("public")`) are removed in M21-03, not here.
- Carried from the archived and deleted M6 and M7 tickets: the hook tracer (M6-03), porting and deletion (M6-04), `run(registry)` (M6-05), the rename (M6-06), the AST shape (M7-08) and lowering hooks (M7-15).

## Tickets

- [M20-01 Rename `standard` to `ansi`](issues/01-rename-standard-to-ansi.md)
- [M20-02 `SyntaxHook` tracer with SQLite `PRAGMA`](issues/02-syntax-hook-tracer.md)
- [M20-03 Port every rule to hooks and delete the interpreter](issues/03-port-rules-delete-interpreter.md)
- [M20-04 `chronicle_cli::run(registry)` for user dialects](issues/04-cli-run-registry.md)
- [M20-05 Source set and mapped spans](issues/05-source-set-and-mapped-spans.md)
- [M20-06 Owned AST shape for core SQL, visitors and printing](issues/06-owned-ast-shape.md)
- [M20-07 Lowering hooks, Postgres first](issues/07-lowering-hooks-postgres.md)
- [M20-08 Postgres corpus as the baseline, one file per dialect](issues/08-postgres-corpus-baseline.md)
