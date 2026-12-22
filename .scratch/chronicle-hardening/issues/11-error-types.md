# Hardening-11 One error type per mistake

Type: task
Status: open
Blocked by: none

## Goal

Errors are typed, embedded once and keep their data (R1, R3, R9).

## Touches

- `DialectError` (`chronicle-authoring/src/dialect.rs`) copies about 30 variants of `SyntaxError` by hand. R3 says flatten what callers match on, so check who matches on them before sharing one type
- `String` fields in `SyntaxError` (`chronicle-parser/src/syntax/mod.rs`): `used_by`, `hook`, `construct`, `lookahead`, `first`, `second`, `owner`. Typed names
- `SyntaxError`'s `Display` is one 104-line match and rebuilds a `LexicalConfigError` to print it. Hold the inner error's data
- `SourceMapError` has no `source()`; `WordPrefixConflict` lacks `Error`; `IdentifierPrefix::new` returns `InvalidStringPrefix`
- `SourceMap::add` (`chronicle-source/src/lib.rs`) discards the original error
- `impl ParseError` (`chronicle-parser/src/error.rs`): about 14 constructors repeat the whole `Details` literal. One base constructor
- `ParseErrors::first` indexes `self.0[0]`. Store the first error and the rest
- `related_spans()` iterates over at most one item. Return an `Option`

## Parts

1. `SyntaxError` and `DialectError`
2. `ParseError` and `ParseErrors`
3. The source and lexer errors

## Done when

- messages are unchanged, except those listed in the Answer
- each public error enum has its exhaustive test helper (R11)
