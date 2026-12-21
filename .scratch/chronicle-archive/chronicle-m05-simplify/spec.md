# M5 Simplify

Part of the Chronicle roadmap ([roadmap.md](../../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../../rust/crates/chronicle/conventions.md).

## Goal

Remove what the design review found unneeded and get verification running in the real workspace, so every later slice builds on one parse API and a trusted test run.

## What a user can do when it is done

`cargo run -p chronicle-cli -- --check ...` behaves as `chronicle --check` does today; `cargo test` and clippy pass from the repository root.

## Done when

- the public parser API is `parse`, `Parse`, the error types and the dialect re-exports
- `TreeSink` is gone; core kind numbers are generated
- the binary lives in `chronicle-cli`; `chronicle` is a library facade
- all tests pass unchanged apart from call sites, in the real workspace

## Notes

Enabling milestone: refactors only, no behaviour change except the public parse API.

Detailed design: `roadmap.md#m5-simplify`.

## Tickets

- [M5-01 Verify in the real workspace](issues/01-verify-in-real-workspace.md)
- [M5-02 One parse entry point, no TreeSink](issues/02-one-parse-entry-point.md)
- [M5-03 Generated core kind numbers](issues/03-generated-core-kinds.md)
- [M5-04 Lexer surface and type audit](issues/04-lexer-surface-and-type-audit.md)
- [M5-05 Move the binary into chronicle-cli](issues/05-chronicle-cli-crate.md)
