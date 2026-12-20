# M20-22 The lexer knows only the common lexical set

Type: task
Status: resolved

## Goal

Before any dialect, the lexer knows exactly the common lexical set (D91). Every other lexical choice is `LexicalConfig` data that each dialect states. There are no defaults: a dialect that says nothing about a choice does not compile, so it cannot silently inherit another dialect's lexing. Today the lexer builds in symbols the set lacks (`!=`), lacks standard tokens (`->` is unverified; `=>` and `..` are in the set), takes ANSI's quoting as `LexicalConfig::default()`, and lexes `0x1F`, `1_000`, `10K` and `1abc` as `Word` with no error. The item IDs below (S1, D6, L9 …) come from the classification in [research-q2-sql-clause-5.md](../../../chronicle-m20-base/research-q2-sql-clause-5.md) §4.1.

## Slice

The same `ansi` text lexes the standard way in `ansi` and the dialect's way in each built-in dialect. The lexer's built-in tables hold exactly the common set, checked by a test that lists it by item ID.

## Questions to settle first

Each needs a ruling recorded in D91 or in this ticket's Answer before the matching item is built.

1. ~~Items that bundle an agreed part with a disputed edge~~ **Settled 18 December 2026 (D91):** they are split. `1` and `1.5`, `'..'` with `''`, and `--` followed by whitespace are in the set. `.5` and `5.`, backslash escapes, and `--x` are declared.
2. ~~The identifier repertoire (N1)~~ **Settled 18 December 2026 (D91).** Names are split. A start with an ASCII letter, continued by ASCII letters, digits and `_`, is in the set. A named non-ASCII repertoire (`Ascii`, `UnicodeStandard`, `AnyNonAscii`), a leading `_` and `$` are declared. The scanner ends words by one generous rule (extent), and the lexer applies the repertoire once (validity). The user is open to a third-party crate for Unicode general categories if it makes this easier; name the crate for approval when choosing one (conventions.md).
3. **Unverified Snowflake cells.** None of the 12 affects the common set, because each is out for another dialect's reason. They only decide what Snowflake declares. Evidence: [research-q2-snowflake-corroboration.md](../../../chronicle-m20-base/research-q2-snowflake-corroboration.md), including §5, the probe of Snowflake's VS Code grammar.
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

## Answer

Built 18 December 2026; awaiting review.

**Rulings taken while building** (recorded in D91 where they are decisions):

- **No lexical inheritance.** `LexicalConfig` has no `Default` and every field is public. `Dialect::builder(name, lexical)` takes the whole value, so a missing choice, or a missing config, does not compile. `.extends` inherits syntax, never lexing. Question 3's "Snowflake inherits `X'..'` and `.5` from `ansi`" now means that Snowflake states the same values itself.
- **An undeclared symbol fails the build** (`DialectError::UndeclaredSymbol`), whether an operator or any grammar rule (a clause, table source, form or statement) uses it. Before, an operator's symbol was silently added to the lexing, and a rule's would build and never match. As a result, `!=` left ANSI's comparison level, and Postgres, Snowflake and SQLite each add it. A declared symbol is matched by spelling.
- **`UESCAPE` is grammar.** Only the `U&` prefix is lexical. After a `U&` string or name, wherever the grammar or a hook takes a literal (type sizes included), the parser reads an optional `UESCAPE 'c'` (a `UescapeClause` node) and checks every escape with that character, or `\`. A bad escape, or a bad escape character, is `chronicle::parse::invalid_unicode_escape`, placed at the escape: R8 now records this one exception to token-aligned spans. The decoding (`chronicle_parser::unicode::UnicodeLiteral`) lives with the parser, not the lexer, because the lexer never decides what a token means; it reads a string's parts through the lexer's `string_parts`. Lowering decodes a `U&".."` name into its value with a double-quote quote. String values are not lowered yet, so a `U&'..'` string is checked, not decoded.
- **A surrogate escape is an error,** alone or in a pair (`\D83D\DE00`): the standard's escapes name characters, and a surrogate is none. Postgres accepts a pair and combines it. That is a false error in Postgres, left open below.
- **String continuation is a declared choice of four:** `Absent`, `AcrossWhitespace`, `AcrossLineComments` and `AcrossComments`. In each, the separator holds a newline, the joined token covers it (comments included), and a part is joined only when it closes, so `'a'`, a newline, then `'b` is two tokens. `ansi` crosses both comment kinds (SQL:2023 5.2 `<separator>`); Postgres crosses only `--` comments (`scan.l`). This replaces the first ruling, that a comment ends a continuation, which misread both sources.
- **Dependency:** `unicode-properties` (general-category feature only), approved, for the standard repertoire.
- **New error kinds:** `InvalidName` (`chronicle::lex::invalid_name`), `MalformedNumber` (`chronicle::lex::malformed_number`) and `InvalidUnicodeEscape` (`chronicle::parse::invalid_unicode_escape`). A malformed number keeps the kind `Number`. Only an exponent's `e` takes a sign, so `1date-1` is `1date` `-` `1`.

**Behaviour changes, each with a test.** The lexical fixture (`chronicle-dialects/tests/lexical.rs`) lexes every item outside the set in all four dialects:

- `ansi`:
  - comments nest;
  - Unicode whitespace separates;
  - `$` is its own token;
  - a leading `_`, or a non-ASCII character outside the standard repertoire, makes a word an `InvalidName`;
  - `1abc`, `1eg3` and `1e+` are one `MalformedNumber`;
  - `.5`, `5.`, `0x1F`, `0o17`, `0b101`, `1_000` and `10K` are numbers, so `SELECT 10K` now parses (pending a ruling: the grammar takes any number as a value);
  - `N'..'`, `X'..'`, `U&'..'`, `U&"x"` and `_charset'..'` are one token;
  - strings continue across a newline, and across comments;
  - `:`, `?`, `{` `}`, `->`, `{-` and `-}` are symbols;
  - `!=` is no longer a symbol or an operator.
- Postgres:
  - `N'..'`, `X'..'`, `U&'..'` and `U&"x"` are one token;
  - strings continue, across `--` comments but not `/* */`;
  - the new number forms are numbers, and `1abc` and `10K` are `MalformedNumber`;
  - `$abc` is an `InvalidName`, where it was a parse error;
  - `:`, `?` and `->` are symbols.
- Snowflake:
  - backslash escapes in strings;
  - `X'..'` is one token;
  - `1abc` is `1` `abc` and `0x1F` is `0` `x1F` (unverified);
  - `café` is one `InvalidName`, and `$abc` an `InvalidName` where it was a parse error;
  - `_utf8'x'` and `N'x'` are a word then a string (unverified);
  - `:`, `?`, `{` `}`, `->`, `{-` and `-}` are symbols.
- SQLite:
  - it no longer starts from `ansi`'s lexing;
  - `X'..'` is a blob token;
  - `0x1F` and `1_000` are numbers, and `0o17`, `10K` and `1abc` are `MalformedNumber`;
  - `$abc` is an `InvalidName`, where it was a parse error.
- Fixtures: the four conformance fixtures each gain `a != 1`: an error in `ansi`, and ok in Postgres, Snowflake and SQLite. The `ansi` and Postgres fixtures also gain two `U&` cases: a valid string and name with `UESCAPE`, and a bad escape. All other cases are unchanged, and so is the upstream corpus accepted-list. The invariant tests' alphabet gains `U&`, `\`, `_`, `0x`, `!`, `&`, `UESCAPE` and a `U&` escape beside non-ASCII text.
- Parser:
  - `SELECT 1eg3` in `ansi` is a lexical `MalformedNumber` at its span, not an unexpected token;
  - `£` is an `InvalidName`, not an unexpected character;
  - `Input::is_identifier` reads the token's error;
  - `misread_clause_word` uses the previous word's span.

**Reviewed 18 December 2026** by two independent reviewers who then marked each other's findings. Fixed from it: the escape span ending inside a character (a renderer panic), `1date-1`, type sizes and hook literals skipping the escape check, an unclosed continued part, symbols matched by name rather than spelling, rule symbols escaping the undeclared check, Snowflake's L3 and L4 marked verified, and these docs.

**Left open:**

- **`10K` as a value** (`SELECT 10K` parses in `ansi`): lexing is as declared; to be settled by M20-24 (a token carries its shape; the length rule accepts it, a value refuses it).

- **Postgres surrogate pairs** (`U&'\D83D\DE00'`) are rejected. Accepting them in Postgres only would be a declared choice, which needs a ruling.
- **The criterion benchmark does not link on this machine** (`alloca` bitcode, macOS 27). This is independent of this ticket.
