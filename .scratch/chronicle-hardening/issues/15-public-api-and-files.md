# Hardening-15 A smaller public API and smaller files

Type: task
Status: open
Blocked by: none

## Goal

The public API is what is meant to be public (R13), and a file has one responsibility.

## Parts

1. **Exports.** Name the glob re-exports in `chronicle/src/lib.rs` and `chronicle-ast/src/lib.rs`; remove the `DialectUnderTest` alias, `impl Iterator for Scanner`, and whichever of `Lexer::next_token` and `Iterator::next` no caller needs (R14)
2. **`DialectBuilder`** has about 40 pass-through methods, stores the name and the quoted paths twice, and parsing has three entry points. Expose `SyntaxBuilder` and keep one entry point. D90 asks for one builder and one `DialectError`: settle how this fits before building it
3. **Files.** Move the tests out of `chronicle-lexer/src/lib.rs`, `place_tests.rs`, `compile.rs`, `error.rs`, `hook.rs`, `engine.rs`, `chronicle-views/src/lib.rs` and `syntax/mod.rs`, then split each by responsibility. `engine.rs` and `compile.rs` wait for `chronicle-m20-base/03`, which deletes part of them

## Done when

- behaviour is unchanged, and `cargo doc` is clean

## Out of scope

- `#[non_exhaustive]` on public enums: R13 leaves it to the first external release
