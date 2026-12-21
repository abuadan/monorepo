# M20-24 A token carries the shape the lexer matched

Type: task
Status: resolved
Blocked by: none (23 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/23-token-shapes-in-the-lexer.md`)

## Goal

The lexer decides where a token ends and which declared shape it matched, but it passes on only a coarse kind: `10K` and `10` are both `Number`; `N'a'`, `X'0F'`, `U&'a'`, `_utf8'a'` and `$$a$$` are all `String`; `$1`, `?2` and `:name` are all `Parameter`. The parser and lowering then either read the token's text with their own code (`unicode_prefixed` in `chronicle-parser/src/unicode.rs`) or cannot decide at all (`SELECT 10K` parses in `ansi`, and `X'zz'` is accepted).

After this ticket, a token's **shape** is typed data the lexer gives with it, beside its kind. The shape is information, not a rule: the grammar decides what a shape means and where it may appear. One sentence goes into D91: *a token's shape is read only by the lexer; everyone else asks it.*

The analysis (the audit of 18 December 2026, and the comparison with putting shapes into kinds) is summarised under Notes.

## Slice

In `ansi`, `CREATE TABLE t (b BLOB(10K))` parses with `10K` as the length, and `SELECT 10K` fails with "expected a value" at `10K`, because the large-object length rule accepts the `Length` shape and a value position does not. `chronicle_parser::unicode` finds `U&` by the token's shape, not by reading its text.

## Touches

- **Lexer** (`chronicle-lexer`):
  - a `Shape` type: `Plain`, `Number(NumberShape)`, `String(StringShape)`, `Parameter(ParameterStyle)`.
    - `NumberShape`: `Decimal` (`1`, `1.5`, `.5`, `5.`, `1.5E3`, `1_000`), `Radix(Radix)` (`0x1F`, `0o17`, `0b101`), `Length(Multiplier)` (`10K`: `K`, `M`, `G`, `T`, `P`).
    - `StringShape`: the declared prefix as written (or none), and the quoting: `'..'` (with whether it continues across parts) or `$tag$..$tag$`. `string_parts` becomes part of it, or is read through it.
    - `ParameterStyle`: `DollarNumber`, `Question`, `QuestionNumber`, `ColonName`.
  - the shape is computed once, when the token is lexed, and stored on `Token`: `token.shape()`. `Shape` is `Copy` (offsets and lengths into the token's text, not `Vec`s or owned strings), so the parser never re-scans.
  - no public function takes text plus a `LexicalConfig` and returns a shape (see "Drawbacks addressed").
  - the lexer still names no dialect and no specific prefix: a prefix is the dialect's declared data, passed through as written.
- **Parser** (`chronicle-parser`):
  - `Parse` offers `shape(&SyntaxToken) -> Shape` for code that holds the tree, reading with the parse's own dialect.
  - `is_literal` and `is_quoted_or_literal` read the shape through one exhaustive match (see "Drawbacks addressed").
  - a literal primitive in the grammar states which shapes it accepts; the large-object length takes `Number(Length(_))`, and value positions refuse it.
  - `unicode.rs` reads the prefix from the shape; `unicode_prefixed` is deleted.
- **AST** (`chronicle-ast/src/lower.rs`): reads shapes with `parse.shape(token)`, never from text.
- **Docs:** D91 gains the sentence above; LEXING.md's Types table gains `Shape`; the roadmap's `10K` known-gap row is removed.

## Drawbacks addressed

Reading a shape from text on request has four drawbacks. Each is closed by the implementation, not by documentation:

1. **A reader needs the dialect's lexical config.** No reader passes a config. The parser reads `token.shape()`, computed by the lexer with its own config. Code that holds the tree reads `parse.shape(token)`; `Parse` already carries its dialect. A bare syntax tree is never handed out without its `Parse`, so every tool has what it needs.
2. **Asking with the wrong config gives a wrong answer silently.** The same fix: there is no public `shape(text, config)` to call with the wrong config. The function that computes a shape is crate-private in the lexer, and `Parse::shape` is the one place outside the lexer that recomputes it, with the dialect the text was parsed with. A test re-lexes each corpus token through `Parse::shape` and asserts it equals the shape stored at lex time.
3. **Work is repeated.** The parser never recomputes: the shape is stored on `Token`. `Parse::shape` re-scans one token, only where lowering or a tool asks. The benchmark records no slowdown beyond noise (or the Answer gives the numbers if the bench still does not link).
4. **A new shape is not caught by code that only checks the kind.** Which shapes are values, literals and lengths is decided in one function each, as an exhaustive `match` on `Shape` with no wildcard arm, so a new variant is a compile error there. Grammar positions call these functions; nothing outside them compares `TokenKind::Number` or `TokenKind::String` to decide whether a token is accepted. A test lexes one sample of every shape in every built-in dialect and asserts each is accepted as a value or refused with a stated reason.

## Open questions (ask before building)

- **`X'..'` hex digits.** *Answered 20 December 2026: in this ticket.* The dialect's prefix declaration carries what its content is (`Text`, `Hex`, `Bits`), as lexical data, and the parser checks the content by that kind, never by the prefix's spelling. `StringShape` carries the content kind with the prefix.
- **Escapes belong to a prefix, not to the dialect.** *Answered 20 December 2026: in this ticket.* Each declared prefix carries its escape rule; `string_escapes` stays the rule for unprefixed strings. Postgres declares `E` with backslash escapes, so `E'it\'s'` is one string. It is done here because it changes the same prefix declaration as the content kind above.
- **`[` as quote or subscript** is decided by the character before it, where a dialect declares both. *Answered 20 December 2026: not in this ticket; a known gap in `roadmap.md`.* No built-in dialect declares both, and the fix decides where a token ends, which shapes do not touch.

## Notes

- **Why not put the shape into the kind** (`StringNational`, `NumberLength`, ...): string prefixes are open-ended data a dialect declares, so a fixed kind per prefix would make the lexer name a specific form. A dialect-allocated kind would bring back a lookup. Every literal check would also have to list every kind, and shapes combine (a continued `U&` string). Numbers and parameter styles are closed sets but splitting the design gives two mechanisms for one idea.
- **Already the right pattern:** the dialect allocating the tree kind for a glued form (23), and `U&` decoding in the parser with `string_parts` from the lexer (22).
- **Correctly lexical, unchanged:** the `.5` / `t.5` rule, `--` versus `- -3`, string continuation, `1date-1`, `MalformedNumber` and `InvalidName` (`$abc`).

## Done when

Tests first (conventions.md).

- every built-in dialect: each declared string prefix states its content kind and escape rule (no default)
- `ansi`: `SELECT X'0F'` parses; `SELECT X'zz'` gives one error at the string, from the `Hex` content kind
- `postgres`: `SELECT E'it\'s'` is one string token whose single part is `'it\'s'`; `SELECT 'a\'` is still one string ending in a backslash
- every built-in dialect: each declared number form, string prefix, quoting and parameter style lexes with its expected `Shape` (one table-driven test per dialect)
- `ansi`: `CREATE TABLE t (b BLOB(10K))` parses with `10K` as the length; `SELECT 10K` gives one error at `10K`, "expected a select item, found a large-object length" (R8)
- `U&'..'` and `U&".."` still decode as in 22, and `unicode_prefixed` is deleted
- no code outside the lexer reads a literal's shape from its text, and no public API takes text plus a `LexicalConfig` to return a shape
- the four "Drawbacks addressed" items each have the test or check named there
- fixtures, the conformance harness and the corpus accepted-lists are unchanged, except for changes listed in this ticket's Answer

## Out of scope

- number values and parameter positions in the owned AST (they use `Radix` and `ParameterStyle` when lowering grows them)
- `[` as quote or subscript (the third open question; a known gap in `roadmap.md`)

## Docs

- `decisions.md` D91 (the sentence); `chronicle-lexer/LEXING.md` (Types table; a declared prefix carries its content kind and escape rule); `roadmap.md` (remove the `10K` known-gap row); GLOSSARY.md "token shape" if 23 has not added it

## Answer

Built 20 December 2026; awaiting review.

**What was built:**

- **`Shape` on every `Token`** (`chronicle-lexer/src/shape.rs`, `Token::shape()`), computed once in `Lexer::next_token` and `Copy`. Variants: `Plain`, `Number(NumberShape)`, `String(StringShape)`, `QuotedIdentifier(QuotedIdentifierShape)`, `Parameter(ParameterStyle)`, `PrefixedWord(PrefixedWordShape)`. `NumberShape` is `Decimal`, `Radix(Radix)` or `Length(Multiplier)`. `StringShape` holds the prefix length (the prefix as written is `shape.prefix(token.text)`), the declared `StringContent` and a `StringQuoting`: `Quoted { escapes, parts: One | Continued }` or `Dollar { tag_len }`. Lengths are `u32` into the token's text. A malformed number and an unterminated quote are `Plain`; a prefixed word with an `InvalidName` error keeps its `PrefixedWord` shape.
- **A declared prefix carries its content kind and escape rule, with no default.** `StringPrefix::new(spelling, StringContent, Escapes)`. Identifier prefixes (`U&"x"`) are a separate `IdentifierPrefix`, because content and escapes mean nothing for a name. The scanner closes a prefixed string by its prefix's `Escapes`, and `string_escapes` is the rule for unprefixed strings only. Declared in the built-in dialects: `ansi` N Text, X Hex, `U&` Text, all `Doubled`; Postgres the same plus `E` Text with `DoubledOrBackslash`; SQLite and Snowflake `X` Hex, `Doubled`.
- **The check is the parser's, by content kind.** `name::bump_literal` checks a `Hex` or `Bits` string through the token's shape, over every part and doubled quote, and reports one `ParseErrorKind::InvalidStringContent { content }` (code `chronicle::parse::invalid_string_content`) over the whole string. A test declares hex as `Q` and text as `X` to show the spelling decides nothing.
- **Each check is one exhaustive `match` on `Shape`, no wildcard arm**, in `chronicle-parser/src/parser.rs`: `is_literal` (a value: decimal and radix numbers, strings, parameters), `is_length`, `is_number` (the hook's `at_number`), `is_string` (the `UESCAPE` operand) and `is_quoted_or_literal`. Nothing outside them compares `TokenKind::Number` or `TokenKind::String` to accept a token. `parse_size_args` takes a value or a length, so `BLOB(10K)` parses and `SELECT 10K` is refused.
- **`Parse::shape(&SyntaxToken) -> Shape`** re-lexes the one token's text through the public `Lexer` with the parse's own dialect. There is no public function from text and a `LexicalConfig` to a shape. `string_parts(text, StringShape, config)` still takes a config, but it returns ranges and reads its escape rule from the shape.
- **`unicode.rs` reads `U&` from the shape** (`UnicodeLiteral::identifier(text, shape)`, `::string(text, shape, lexical)`), and `lower.rs` gets the shape from `parse.shape(token)`. The old `unicode_prefixed` is gone (its replacement `unicode_rest` takes the prefix from the shape).
- **Token's `word_prefix_len` scaffold is deleted**: `Token::word_prefix()` reads the shape.

**Departures from the ticket:**

- **Two shapes beyond the four listed:** `QuotedIdentifier` (so `U&"x"` is found by shape, as the ticket's slice requires) and `PrefixedWord` (the `SCAFFOLD(M20-24)` from 23 asks for the prefix to move onto the shape).
- **`BLOB` was not a type in `ansi`**, so `CREATE TABLE t (b BLOB(10K))` did not parse before this ticket (`BLOB` is a reserved word with no catalog entry; there was no "large-object length rule" to widen). I added `BLOB` (`DataType::Bytes`) to `ansi_types` in `chronicle-dialect/src/type_catalog.rs`. This makes `BLOB` and `BLOB(n)` parse in every dialect that extends `ansi`. `CLOB` and `BINARY LARGE OBJECT` are not added. Any size argument position, such as `VARCHAR(10K)`, now takes a length, not only `BLOB`: the grammar has no per-type size rule yet.
- **`SELECT 10K` reports "expected a select item, found a number"** at `10K` (`UnexpectedToken { expected: SelectItem }`), not "expected a value": that is the existing expectation for a select list. One error, at the token (R8).
- **"value is `it's`" is checked as an extent, not as a value.** There is no string-value function anywhere (lowering does not read string literals; number and parameter values are out of scope above). The test asserts that `E'it\'s'` is one closed string with no error, that its one part is `'it\'s'` through `string_parts`, and that `SELECT 'a\'` is still one string ending in a backslash. Decoding a string's value is for whichever ticket first lowers string literals.
- **Hex content is strict:** only hex digits, in any count (odd counts and `X''` are accepted), with no whitespace between digits and no doubled quote. If the standard's separators inside `X'..'` matter, that is a later choice.
- **No dialect declares a `Bits` prefix** (`B'..'`): no counted dialect's prefixes were in this ticket, and adding `B` would change lexing. The kind exists, is lexed and checked, and is tested with a custom dialect.

**Changes to fixtures, conformance and corpus:** none to the `.sql` fixtures, the conformance harness, the lexical fixture (`tests/lexical.rs`) or the corpus accepted-lists. Changed tests: `chronicle-parser/src/tests.rs` (the three `StringPrefix::new` calls take the new arguments, and the `lexical` test dialect declares `E` with backslash escapes and `X` as hex), `chronicle-lexer/src/lib.rs` (the same for its prefix tests, `string_parts` takes a shape, and `classify_candidate` returns a `Classified` struct). New: `chronicle-dialects/tests/shapes.rs` (with a `shapes_test` target in `BUILD.bazel`), a `shape_tests` module in the lexer, and two parser tests.

**Tests, with the red run first** (all written before any implementation):

```
$ cargo test -p chronicle-lexer --no-run
error[E0425]: cannot find type `Shape` in this scope
error[E0433]: cannot find type `StringContent` in this scope   (x12)
error[E0433]: cannot find type `NumberShape` in this scope     (x8)
error[E0599]: no method named `shape` found for struct `Token<'src>`   (x10)
error: could not compile `chronicle-lexer` (lib test) due to 78 previous errors
$ cargo test -p chronicle-dialects --no-run
error[E0432]: unresolved imports `chronicle_authoring::NumberShape`, `chronicle_authoring::Shape`, `chronicle_authoring::StringQuoting`, `chronicle_authoring::string_parts`
error[E0599]: no method named `spelling` found for reference `&StringPrefix`
```

Green:

- `cd rust && cargo test --locked --workspace`: 555 passed, 0 failed (doc tests included).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean (the only output is the 20 existing "unused dependency" warnings of the root manifest). `cargo fmt --all` run. `cargo doc --locked --no-deps` over the Chronicle crates: no doc-link warnings.
- `bazel build //rust/...` and `bazel build --config=lint //rust/...`: succeed. `bazel test //rust/crates/...`: 28 of 28 pass, including the new `shapes_test`.
- The tests of the "Drawbacks addressed" items: (1) no reader passes a config: `Token::shape()` and `Parse::shape`; (2) `parse_shape_equals_the_shape_stored_at_lex_time` re-lexes every token of each dialect's conformance fixture, and of a sample covering every shape, through `Parse::shape` and compares it with the stored shape; (4) the four tables in `shapes.rs` lex one sample of every shape per dialect and assert each is accepted as a value, or refused with a reason stated in the table (`10K`: a length is no value; `@stage`: a table source; a malformed number; an unterminated string; `?` in `ansi`: a symbol).

**The benchmark does not link in this environment** (timings were taken with a plain harness instead, see Review fixes) (`cargo bench -p chronicle-benchmark`): the release build fails to link with `ld: could not materialize bitcode object file ... liballoca ... libLTO`, before any change of this ticket, and with LTO switched off on the command line as well. So drawback 3 has no timing: there is no before or after number. By construction the parser never recomputes a shape, and the lexer does one extra small pass per number or string token (`number_shape`, `string_part_ranges`).

**Stack use:** `the_nesting_error_has_its_own_code_and_help` (256 nested `NOT`s) overflowed its stack under Bazel's unoptimised `fastbuild` while `Token` held `usize` lengths in its shape; storing them as `u32` fixed it. It was not run on the commit before this ticket, so whether it had a margin before is not known. A further growth of `Token` may bring it back.

## Review fixes (20 December 2026)

The review's verdict was "commit after fixes". Applied:

- **B3 (string scanning three times, 7% slower lexing).** `string_extent` now returns one `StringScan { len, closed, parts }` in a single pass with no allocation (`scan_parts` is the one rule; `string_part_ranges` builds a `Vec` only for `string_parts`), and `Quoted::closed_shape` replaces `is_closed` plus `shape`, so a string is scanned twice (scanner, classifier) as at the commit before 24. Timings, release build, `ansi`, best of 5, an `Instant` harness (500 KB string-heavy / 350 KB without strings), commit before 24 against now, ms per pass:

  | | before 24 | after 24 (review fixes) |
  |---|---|---|
  | lex, string-heavy (400 KB) | 11.45 | 10.60 |
  | parse, string-heavy | 41.25 | 40.55 |
  | lex, no strings (350 KB) | 11.60 | 11.60 |
  | parse, no strings | 54.70 | 54.60 |

  Before the fix the review measured string-heavy lexing 13.05 against 14.0 ms (+7%) and parsing about +3%. Now there is no slowdown, and string lexing is about 7% faster than before 24 (the old classifier scanned a string twice with a `Vec` each time). The criterion benchmark still does not link. `Shape` is 16 bytes and `Token` 48 bytes.
- **A1, B5 (size argument takes a length for any type).** Not new (`INTEGER(10K)` parsed before 24); recorded as a known gap in `roadmap.md`, owner M23.
- **A2, B5 (`BLOB` in the shared catalog).** Kept. Known-gap row in `roadmap.md` (owner: the M20 row about removing ANSI forms), and `blob_is_accepted_in_every_dialect_until_a_dialect_can_remove_a_type` pins it in all four dialects.
- **A6, B1 (Plain on error).** Docs fixed (`shape.rs`, `Classified::malformed`, this Answer): a malformed number and an unterminated quote are `Plain`, an errored prefixed word keeps its shape. New rows: Snowflake `@é` (`PrefixedWord`, `InvalidName`) in the table, and a lexer test.
- **A3, B4 (`Parse::shape` silent fallback).** It returns `Option<Shape>`; `None` means the text is not exactly one token of this dialect. `lower.rs` uses `?`. The "never travels without its `Parse`" sentence is gone, and the doc says each call clones the lexical config.
- **B8 (refused rows prove no cause).** Each refused row states the expected error code and the table asserts it. Red run before the codes were filled in (placeholder `TODO`):

  ```
  ansi "SELECT 10K": refused for `chronicle::parse::unexpected_token`, expected `TODO` (a length is no value)
  ansi "SELECT 1abc": refused for `chronicle::lex::malformed_number`, expected `TODO` (a malformed number)
  ansi "SELECT 'open": refused for `chronicle::lex::unterminated_string`, ...
  postgres "SELECT 10K": refused for `chronicle::lex::malformed_number`, expected `TODO` (trailing junk after a number)
  snowflake "SELECT @é": refused for `chronicle::lex::invalid_name`, ...
  ```

- **J1 (LEXING.md against `unicode.rs`).** Narrowed: `Hex` and `Bits` content is checked by kind, never by spelling; `U&` escapes are grammar and found by spelling (D91). Follow-up ticket M20-25 (Unicode escapes as a declared content kind) written and added to the M20 spec.
- **J2 (missing number rows).** Added: Postgres `0o17`, `0b101`, `5.`, `1.5E3`; SQLite `.5`, `5.`, `1.5E3`; Snowflake `5.`, `1.5E3`. They passed at once (the lexing was already right); the red run for this review step was the compile failure of the new API (`CheckedContent`, `Option<Shape>`).
- **A8, B2 (config not tied to the token).** The `string_parts` re-export from `chronicle-authoring` is dropped (the E-string test reads the shape's `StringParts::One` instead). Parts-without-config is left to the ticket that lowers string literals: M23's notes name it.
- **B10.** Docs say the lexer computes the shape when it lexes the token, and `Parse::shape` asks it again. D91's sentence is kept.
- **B6.** `SELECT 10K` now reports "found a large-object length" (`FoundToken::Length`); test added.
- **B9.** The re-lex test also runs over every benchmark corpus case (`chronicle-benchmark`, under the case's dialect, Postgres and SQLite: tens of thousands of tokens, 0 mismatches), and the fixture test adds errored tokens, `@é`, `t.5` and `1date-1`.
- **A3(b), B4 (config clone).** Documented on `Parse::shape`.
- **A4.** `InvalidStringContent` carries `CheckedContent { Hex, Bits }`, so a `Text` arm cannot exist.
- **A5, B11, B12 (hidden invariants).** Saturating fallbacks are gone: `len_u32` and the parameter style use `unreachable!` with the invariant named, as `text_range` does; `PrefixedWordShape::prefix` returns `Option<&str>`.
- **A7.** Sizes recorded above; the deep-nesting stack issue stays with M20-15.
- **J3.** `number_scan` returns the length and the shape from one reading; `number_shape` is deleted.
- **B14.** LEXING.md states the strict hex content.
- **B13.** Header: `Blocked by` names the archived 23; the roadmap's M20 state mentions 24 (built, in review).
- **Decisions 3 and 5:** "Done when" amended (single part `'it\'s'`; the actual `SELECT 10K` message). "Decode a string's value (`E` escapes, `''`)" is recorded in the M23 spec's notes as owned by whichever ticket first lowers string literals.
- **Not done:** `StringShape` as an enum (B12 data shape, optional), and letting `Lexer` borrow its config (A3b nit).
