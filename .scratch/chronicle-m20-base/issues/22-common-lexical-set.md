# M20-22 The lexer knows only the common lexical set

Type: task
Status: open

## Goal

Before any dialect, the lexer knows exactly the common lexical set (D91). Every other lexical choice is `LexicalConfig` data that each dialect states. There are no defaults: a dialect that says nothing about a choice does not compile, so it cannot silently inherit another dialect's lexing. Today the lexer builds in symbols the set lacks (`!=`), lacks standard tokens (`->` is unverified; `=>` and `..` are in the set), takes ANSI's quoting as `LexicalConfig::default()`, and lexes `0x1F`, `1_000`, `10K` and `1abc` as `Word` with no error. The item IDs below (S1, D6, L9 …) come from the classification in [research-q2-sql-clause-5.md](../research-q2-sql-clause-5.md) §4.1.

## Slice

The same `ansi` text lexes the standard way in `ansi` and the dialect's way in each built-in dialect. The lexer's built-in tables hold exactly the common set, checked by a test that lists it by item ID.

## Questions to settle first

Each needs a ruling recorded in D91 or in this ticket's Answer before the matching item is built.

1. ~~Items that bundle an agreed part with a disputed edge~~ **Settled 18 December 2026 (D91):** they are split. `1` and `1.5`, `'..'` with `''`, and `--` followed by whitespace are in the set. `.5` and `5.`, backslash escapes, and `--x` are declared.
2. ~~The identifier repertoire (N1)~~ **Settled 18 December 2026 (D91).** Names are split. A start with an ASCII letter, continued by ASCII letters, digits and `_`, is in the set. A named non-ASCII repertoire (`Ascii`, `UnicodeStandard`, `AnyNonAscii`), a leading `_` and `$` are declared. The scanner ends words by one generous rule (extent), and the lexer applies the repertoire once (validity). The user is open to a third-party crate for Unicode general categories if it makes this easier; name the crate for approval when choosing one (conventions.md).
3. **Unverified Snowflake cells.** None of the 12 affects the common set, because each is out for another dialect's reason. They only decide what Snowflake declares. Evidence: [research-q2-snowflake-corroboration.md](../research-q2-snowflake-corroboration.md), including §5, the probe of Snowflake's VS Code grammar.
   - **Settled 18 December 2026:** Snowflake declares `_charset'..'` (L3) and `N'..'` (L4) **absent**, marked unverified. Its docs list string forms down to `X'..'` and never mention them, and neither grammar that models Snowflake specifically has them.
   - **Settled 18 December 2026:** Snowflake declares no nested comments (P4, verified), ASCII-only whitespace (P1), no string continuation (L2) and `5.` as a number (L7); it inherits `X'..'` (L6) and `.5` from `ansi`. The digit-led-run choice (L9–L13) gets a third value, `NumberThenWord`, which the scanner reads when ending a number, because Snowflake's editor grammar reads `1abc` as `1 AS abc`. Readings that come only from the editor grammar are marked unverified until a server query confirms them (§4 has the queries).
4. ~~`5.` and `..` together~~ **Settled 18 December 2026 (D91).** A trailing `.` is not taken before another `.`, so `1..2` is `1` `..` `2`. A `.` after a name, quote, `)`, `]` or digit is a qualifier, never the start of a number. `ansi` departs from the standard's longest-match reading on purpose.

## Touches

- **No defaults.** Delete `impl Default for LexicalConfig` and `Lexer::new` without a configuration. Every built-in dialect, `ansi` included, states every choice. Lexer tests use a named test configuration.
- **Built-in tables are the common set** (the settled items: S1–S4, S8, S9, D1–D3, D5–D8, D10, P3, L8, and the agreed parts of L1, L7 and P2):
  - `scanner.rs` `PUNCTUATION` and `OPERATORS` hold exactly those items;
  - `[` `]` (S7), `:` (S5), `?` (S6), `{` `}` (S10), `->` (D4), `{-` `-}` (D9) and `!=` become declared symbols;
  - `Symbol::is_scanned_by_default` follows the set.
- **Every standard token can be declared.** `Symbol::custom` accepts `..`, `{-`, `-}`, `{\`, `\}`, `??(` and `??)`. `Symbol::Cast` is renamed for its spelling (`DoubleColon`), because what `::` means is grammar (D91).
- **Declared choices as enums, not `bool`s.** This takes over the "lexical options as enums" item from 03:
  - backslash escapes in strings (L1);
  - nested bracketed comments (P4);
  - `--` that needs a following space (P2, for MySQL later);
  - `$` as a word character or its own token (S11);
  - whitespace: ASCII only or Unicode `White_Space` (P1);
  - string continuation across a newline (L2).
- **Names: extent and validity** (N1, S11, P1):
  - replace `is_alphanumeric` in `scanner.rs` `is_word_char` with the D91 extent rule: ASCII letters, digits and `_`, `$` when declared, and any non-ASCII character not declared as whitespace;
  - the lexer checks each word against the declared repertoire and the leading-`_` choice; a word that does not fit is one malformed `Word` with a new error kind over its full extent (R8);
  - delete `Token::has_unquoted_name_shape`; the parser's `Input::is_identifier` reads the token's kind and error instead;
  - `parser/error/diagnose.rs` `misread_clause_word` uses the previous token's span instead of walking back over characters;
  - the `$tag$` rule (`dollar_delimiter`) uses the dialect's repertoire.
- **Number forms are declared** (L9–L13): `0x`/`0o`/`0b` integers, `_` between digits, `10K` length tokens, and what a digit-led run such as `1abc` is: `Error` (one malformed token), `Word` (one word) or `NumberThenWord` (the scanner ends the number where the digits end: `1`, then `abc`). `ansi` declares the SQL:2023 forms and `1abc` as an error.
- **`ansi`'s declarations cite their source:** the SQL:2023 grammar, or the SQL:2011 working draft's rule where the 2023 rule text was not available (D91)
- **Prefixed literals are declared** (L3–L6, N6): `_charset'..'`, `N'..'`, `U&'..'` and `U&"x"` with `UESCAPE`, and `X'..'`. `StringPrefix` must allow `U&`. `ansi` declares them all.
- **Each built-in dialect states its lexing from the research matrix** (§3): `ansi` the standard reading of every item outside the set; Postgres, Snowflake and SQLite their own, keeping today's behaviour where the matrix agrees with it.

## Notes

- **Overlap with 03.** 03's "gating today's leaks" moves `$` as a word character into a lexical option; that part is done here, and 03 keeps the grammar side (`::` out of ANSI's operator table). 03's "lexical options as enums" is done here.
- **SQLite** starts from the common lexical set (D74), so its `LexicalConfig` does not inherit `ansi`'s; its grammar side is in 12.
- **Can start at once.** It needs neither the hook work (10, 11, 12) nor 03, because `LexicalConfig` stays in the lexer (D90).
- Split when started if it is too large: (a) no defaults and declared enums; (b) the symbol set; (c) numbers and prefixed literals; (d) the identifier repertoire and whitespace.

## Done when

Tests first (conventions.md).

- `LexicalConfig` has no `Default`, and every built-in dialect states every choice
- a test lists the lexer's built-in tokens by item ID and fails if the tables hold anything else
- for every item outside the set, a table-driven test lexes the item's example from the research matrix in `ansi` and in each built-in dialect, and asserts each dialect's reading (kind and span, R11)
- `café` lexes as one `Word` in Postgres, and as one malformed `Word` with the error over all four characters in Snowflake
- in a dialect that declares `5.`, `1..2` lexes as `1` `..` `2`, and `t.5` as `t` `.` `5`
- Snowflake lexes `1abc` as `1` `abc` and `0x1F` as `0` `x1F`; each Snowflake reading that rests only on its editor grammar is listed as unverified in its fixture, with the query that would confirm it
- `0x1F`, `1_000`, `10K` and `1abc` lex as the dialect declares; in `ansi`, `1abc` is a lexical error at its exact span (R8)
- ANSI, Postgres, Snowflake and SQLite fixtures, the conformance harness and the corpus accepted-lists (D86) are unchanged, except for the changes listed in this ticket's Answer, each with a test

## Out of scope

- **What an undeclared character becomes** (today `Punctuation` for ASCII, `Unknown` otherwise), and word prefixes such as `@stage`: M20-23 (D91)
- **What tokens mean:** `::` as a cast, `||` as concatenation (grammar; 03)
- **Case folding and name length:** name rules (D75); `Fold::Upper` folds ASCII only (research §5.4)
- **Keyword lists:** language data; `non_reserved.txt` has 73 words outside SQL:2023's list (research §5.4)

## Docs

- `chronicle-lexer/LEXING.md` "Where the code is today" (remove each departure as it is fixed); roadmap.md known gaps (remove the lexer row); D91 if a question above changes it
