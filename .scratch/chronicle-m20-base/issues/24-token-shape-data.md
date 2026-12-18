# M20-24 A token carries the shape the lexer matched

Type: task
Status: open
Blocked by: chronicle-m20-base/23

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

- **`X'..'` hex digits.** Checking them needs to know that `X` means hex, without the parser naming `X` for every dialect. Recommendation: the dialect's prefix declaration carries what its content is (text, hex, bits), as lexical data, and the parser checks content by that. Alternative: the grammar names the prefix in the dialect's literal rule.
- **Escapes belong to a prefix, not to the dialect.** `string_escapes` is one value for every string, but in Postgres backslash escapes belong to `E'..'` only, and `E` is not declared at all, so `E'it\'s'` mis-lexes today. Recommendation: each declared prefix carries its escape rule, `string_escapes` stays for unprefixed strings, and Postgres declares `E` with backslash escapes. In this ticket, or its own?
- **`[` as quote or subscript** is decided by the character before it, where a dialect declares both. Latent: no built-in dialect declares both. Leave as a known gap?

## Notes

- **Why not put the shape into the kind** (`StringNational`, `NumberLength`, ...): string prefixes are open-ended data a dialect declares, so a fixed kind per prefix would make the lexer name a specific form. A dialect-allocated kind would bring back a lookup. Every literal check would also have to list every kind, and shapes combine (a continued `U&` string). Numbers and parameter styles are closed sets but splitting the design gives two mechanisms for one idea.
- **Already the right pattern:** the dialect allocating the tree kind for a glued form (23), and `U&` decoding in the parser with `string_parts` from the lexer (22).
- **Correctly lexical, unchanged:** the `.5` / `t.5` rule, `--` versus `- -3`, string continuation, `1date-1`, `MalformedNumber` and `InvalidName` (`$abc`).

## Done when

Tests first (conventions.md).

- every built-in dialect: each declared number form, string prefix, quoting and parameter style lexes with its expected `Shape` (one table-driven test per dialect)
- `ansi`: `CREATE TABLE t (b BLOB(10K))` parses with `10K` as the length; `SELECT 10K` gives one "expected a value" error at `10K` (R8)
- `U&'..'` and `U&".."` still decode as in 22, and `unicode_prefixed` is deleted
- no code outside the lexer reads a literal's shape from its text, and no public API takes text plus a `LexicalConfig` to return a shape
- the four "Drawbacks addressed" items each have the test or check named there
- fixtures, the conformance harness and the corpus accepted-lists are unchanged, except for changes listed in this ticket's Answer

## Out of scope

- number values and parameter positions in the owned AST (they use `Radix` and `ParameterStyle` when lowering grows them)
- the open questions above, unless answered "in this ticket"

## Docs

- `decisions.md` D91 (the sentence); `chronicle-lexer/LEXING.md` (Types table); `roadmap.md` (remove the `10K` known-gap row; add a row for `E'..'` if it is not done here); GLOSSARY.md "token shape" if 23 has not added it
