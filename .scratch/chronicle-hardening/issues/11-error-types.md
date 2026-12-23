# Hardening-11 One error type per mistake

Type: task
Status: in progress (part 3 of 3 done; parts 1 and 2 are open)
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

## Answer (part 3; parts 1 and 2 are open)

Built on 23 December 2026.

- **`SourceMapError::SourceTooLarge`** holds the length (R3), as `ParseError` does, not the inner error. It has no `source()`, because no error is behind it any more. The message is unchanged.
- **`SourceMap::add` loses nothing**, so that finding is dropped: the error it does not keep is the standard library's failed integer conversion, which says no more than `TooManyFiles` does.
- **`InvalidQuotePrefix`** is the new name of `InvalidStringPrefix`, which `IdentifierPrefix::new` returned too: one mistake, one type. Its message no longer says "literal", which was wrong for a quoted identifier.
- **`WordPrefixConflict` and `WholeNumberError`** are errors now. The second had no message either.
- **Test helpers (R11):** every public error enum of the two crates has an exhaustive one.

**Messages changed:** `is not a valid literal prefix (...)` is now `cannot be written before a quote as a prefix (...)`. No message a `chronicle` user sees changed: it is only for someone who defines a dialect.

**Speed**, before and after, two alternating rounds over the benchmark's 34 cases: lexing 0.2% faster, parsing 0.5% slower, which is noise. A first round is left out, because the processor's clock speed dropped by a quarter during it. The one case that differed by more (`select_alias_as`) was level over five more rounds.
