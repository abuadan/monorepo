# M6 Dialects

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md).

## Goal

Defining a SQL dialect is easy and typed, built-in dialects live one file each in `chronicle-dialects`, and Postgres exists early enough for the M7 slices.

## What a user can do when it is done

`chronicle-cli --dialect postgres|sqlite|ansi|snowflake` works (`standard` is renamed `ansi` in M6-06); a user can build their own binary with their own dialect registered.

## Done when

- the SQLite dialect uses no string names
- a new statement, clause and operator are each added with one typed hook
- the conformance harness passes for every built-in dialect
- a test binary outside the repository registers its own dialect through `chronicle_cli::run`

## Notes

01 and 02 unblock M7. 03 and 04 (the hook rewrite) run in parallel with M7.

Detailed design: `roadmap.md#m6-dialect-model-v2`.

## Tickets

- [M6-01 chronicle-dialects registry crate](issues/01-dialect-registry-crate.md)
- [M6-02 Minimal postgres.rs](issues/02-postgres-dialect-minimal.md)
- [M6-03 SyntaxHook tracer with SQLite PRAGMA](issues/03-syntax-hook-tracer.md)
- [M6-04 Port all rules and delete the interpreter](issues/04-port-rules-delete-interpreter.md)
- [M6-05 chronicle_cli::run(registry) for user dialects](issues/05-cli-run-registry.md)
- [M6-06 Rename the `standard` dialect to `ansi`](issues/06-rename-standard-to-ansi.md)
