# Lexing: what the lexer knows and what a dialect declares

How SQL text becomes tokens. The rules come from [decisions.md](../chronicle/decisions.md): D91 (the common lexical set), D73 (lexical choices are dialect data) and D90 (which layer owns what). This document explains how those rules apply to lexing. What is still open is in the [roadmap](../chronicle/roadmap.md) and the tickets, not here.

## Principles

The fallbacks in [conventions.md](../chronicle/conventions.md#fallbacks) apply here: separation of responsibilities, no stage knows a dialect, symbols and prefixes come from the common lexical set or the dialect, and unknowns are flagged.

## The stages

```text
source text ──scan──► extents ──classify──► tokens ──parse──► events ──build──► CST
            Scanner   (RawToken)  Lexer     (Token)   parser engine
```

| Stage | Question it answers | What it knows | What it never does |
|---|---|---|---|
| `Scanner` (private) | where does the next token end? | the common lexical set and the dialect's `LexicalConfig` | decide what a word-, number- or quote-shaped extent is: it emits a candidate |
| `Lexer` | what lexical kind is this exact slice? | the same | move or split an extent; decide what a token means or whether a word is a keyword |
| parser engine | what does this token mean here? | the dialect's words and syntax, handed in (D90) | name a dialect; hold SQL words (D73) |

**Extent before validity.** The scanner ends a word by one rule for every dialect: ASCII letters, digits and `_`, `$` where it is declared a word character, and every non-ASCII character not declared as whitespace. Non-ASCII characters are never punctuation in any counted dialect, so this rule never splits valid text, and the scanner needs no name repertoire. The lexer then checks the whole word against the dialect's repertoire, once. In Snowflake, `café` is one malformed token with the error over all four characters, not `caf` followed by a stray `é`. No later stage checks a word's characters again (D91).

**The dot.** Where a dialect declares `.5` or `5.` as numbers, one extent rule applies. A number takes a trailing `.` only if the next character is not another `.`, so `1..2` is `1` `..` `2`. A `.` starts a number only if it does not follow a name, quote, `)`, `]` or digit, so `t.5` is a qualified name. This is a deliberate departure from the standard's longest-match reading of `1..2` (`1.` `.2`), in `ansi` too (D91).

**Why the scanner and the lexer are separate.** Where a token ends and what it is are different questions. When one step answered both, `1eg3` was cut into `1` and `eg3`, and `$ign` was misread. Now the scanner takes the whole extent first, and the lexer classifies the complete spelling, so `1eg3` stays one token, and that token can be reported as malformed.

## Three kinds of lexical fact

### 1. The common lexical set (D91)

These are what the lexer knows before any dialect. Each is a lexical element of ISO/IEC 9075-2:2023 Clause 5 that none of the counted dialects contradicts (PostgreSQL, Snowflake, SQLite, MySQL, T-SQL and BigQuery). The IDs refer to the classification in [research-q2-sql-clause-5.md](../../../.scratch/chronicle-m20-base/research-q2-sql-clause-5.md) §4.1.

| Item | Spelling | Clause |
|---|---|---|
| S1 | space | 5.1 |
| S2 | `(` `)` `,` `;` `+` `-` `*` `/` `.` `<` `=` `>` | 5.1 |
| S3, S4, S8, S9 | `%` `&` `^` `\|` | 5.1 |
| D1, D2 | `<>` `<=` `>=` | 5.2 |
| D3, D5 | `\|\|` `::` | 5.2 |
| D6, D7 | `..` `=>` | 5.2 |
| D8, D10 | `??(` `??)` `{\` `\}` | 5.2 |
| P3 | bracketed comment `/* */` (whether comments nest is declared) | 5.2 |
| L7 (part) | integers and decimals with digits on both sides of the point: `1`, `1.5` | 5.3 |
| L8 | approximate number `1.5E3`, `e` in either case | 5.3 |
| N1 (part) | a name that starts with an ASCII letter and continues with ASCII letters, digits and `_` | 5.2 |
| L1 (part) | `'..'` strings, with `''` for a quote | 5.3 |
| P2 (part) | `--` followed by whitespace or the end of the line, running to the end of the line | 5.2 |

An item is split where dialects disagree: the agreed part is in the set, and the disputed edge is a declared choice. The set is fixed: no dialect changes or removes an item in it, and a dialect only adds to it. Ticket M20-22 records the items still waiting for a ruling or for verification. An item stays out of the set until it is verified.

### 2. Declared by the dialect (`LexicalConfig`)

Every other lexical choice is data that each dialect states. There are no defaults: `LexicalConfig` has no `Default` and every field is public, so a dialect writes the whole value, and a choice it leaves out does not compile. A dialect states its whole lexing even when it extends another: `Dialect::builder` (in `chronicle-authoring`) takes the `LexicalConfig`, and `.extends` inherits syntax, never lexing. The lexer validates its own configuration: `Lexer::new` takes only a `CheckedLexicalConfig`, which is made from a `LexicalConfig` by checking it. Building a dialect does that, and fails with a `LexicalConfigError` for a word prefix or a bracket that cannot be read as declared. An operator that uses a symbol outside the set and the dialect's declared `symbols` fails the build, rather than being added to the lexing silently. Each choice is named for its behaviour, never for a dialect (`LineComment::NeedsSpace`, not `MySqlComments`). Each one traces to the standard or to a counted dialect, recorded in docs and tests. The lexer's code never names a dialect (D91). `ansi` states the standard's reading of every Clause 5 item outside the set, and other dialects state their own.

- symbols beyond the set, such as `[` `]`, `:`, `?`, `{` `}`, `->`, `!=` and `@`
- quote characters for names: `"`, `` ` ``, `[ ]`. A dialect that quotes names with `[ ]` declares no symbol that starts with `[`: `[` would have two readings, so the dialect's build fails
- string escapes: backslash or not
- comments: whether `/* */` nests, and whether `--` needs a following space
- `$`: a word character, or its own token
- whitespace: ASCII only, or Unicode `White_Space`
- number forms: `.5` and `5.`, `0x`/`0o`/`0b` integers, `_` between digits, `10K`, and what a digit-led run like `1abc` is: an error (`ansi`), one word, or a number then a word (Snowflake: `1 AS abc`). The scanner reads this choice when ending the number, so the lexer still never splits a token.
- prefixed literals: `_charset'..'`, `N'..'`, `E'..'`, `U&'..'`, `U&"x"`, `X'..'`. Each declared string prefix states what its content is (`Text`, `Hex`, `Bits` or `UnicodeEscapes`) and its own escape rule, and each identifier prefix its content (`Text` or `UnicodeEscapes`), with no default: Postgres declares `E` with backslash escapes, so `E'it\'s'` is one string. `string_escapes` is the rule for unprefixed strings only. The parser checks a `Hex` or `Bits` string's content by its declared kind, never by the prefix's spelling: only hex digits (or `0` and `1`), in every part, with no separator, no doubled quote and any number of digits, and a bad string is one error (`X'zz'`) over the whole string. A prefix's meaning is its declared content, with no exception (D91): `U&` declares `UnicodeEscapes`, and the parser reads a literal's Unicode escapes, with the `UESCAPE` clause after it (grammar), only where its shape says `UnicodeEscapes`, so a dialect that spells the prefix `UE` gets the same reading. `UnicodeEscapes` states whether a high and a low surrogate escape together (`\D83D\DE00`) name one character (`SurrogatePairs`): `postgres` accepts the pair, `ansi` does not, and a surrogate outside a pair is an error in both. A string prefix that pairs `UnicodeEscapes` with backslash escapes (`DoubledOrBackslash`) cannot be created (`StringPrefix::new` returns an error naming it): a backslash would be both a quote escape and the default Unicode escape character, so `\'` would have two readings. Neither the standard nor a counted dialect has the pair (SQL:2023 5.3 SR3, SR11), so it is refused, not given a meaning (D91).
- string continuation across a newline, and whether across `--` or all comments
- parameter styles: `?` and `?2`, `$1`, `:name`
- token shapes: word prefixes, where a declared symbol directly followed by a word is one token (`@stage`). A shape applies everywhere in the text, so a dialect declares one only where the spelling can mean nothing else. A word prefix that would change the common set (`.`), or that the scanner reads another way first (a comment, a declared parameter style or bracket quote), fails the dialect's build.
- dollar-quoted strings `$tag$..$tag$`
- names: the non-ASCII repertoire (`Ascii`, `UnicodeStandard`, `AnyNonAscii`), and whether `_` may start a name

### 3. Not lexing

- **What a token means.** `||`, `::` and `->` are the same tokens in every dialect. Concatenation or OR, cast or method access, JSON access or reference: that is grammar, and grammar is dialect syntax.
- **Words.** Which words exist, which are reserved, and that keywords ignore case are language data (D73, D82). The lexer sees words and never keywords.
- **Names.** Case folding and name length are name rules (D75).
- **Token forms.** The lexer runs declared token shapes, but never knows a specific form. Snowflake declares the word prefix `@`, so `@stage` is one `PrefixedWord` token. That it names a stage is grammar: Snowflake's table-source grammar gives it the tree kind `StageName` (D91).

### Undeclared characters

A character that is neither in the set nor declared by the dialect is an error token (`UnexpectedCharacter`), whatever the character: `@` is an error in `ansi` and a symbol in Snowflake. No unclassified token reaches the parser (D91).

## How an item is classified

The test, from D91. A dialect contradicts an item when, under its default settings, the same text gives a different token, different boundaries or a different lexical kind. Lexing the item the standard way also counts as a contradiction if it splits valid text of a dialect that lacks the item differently: SQLite reads `U&'x'` as `U & 'x'`. An item no counted dialect contradicts is in the set. Every other item belongs to `ansi`, so only a dialect that opts in pays for the disagreement. Adding a counted dialect re-runs the test.

## Invariants

- `Lexer` takes a `SourceText`, which proves that the source fits Rowan's `u32` offsets, so no span computation can overflow. Longer sources are rejected when the `SourceText` is built.
- Every emitted token has a positive length in UTF-8 bytes and ends on a character boundary.
- Classification keeps the scanner's extent and borrows the exact source slice. It never normalises, drops, duplicates or splits text.
- Concatenating the tokens' text reproduces the input exactly, including whitespace and comments.
- A malformed token keeps its full extent and its lexical kind, with the error attached, and scanning always makes progress.

## Types

| Type | Crate | Why it exists |
|---|---|---|
| `SourceText`, `SourceTooLarge` | source, re-exported by the lexer | prove once that the source fits Rowan's `u32` offsets |
| `Scanner` (private), `RawToken`, `RawKind` (crate-private) | lexer | an extent without a kind: where a token ends |
| `Token`, `TokenKind`, `LexError`, `LexErrorKind` | lexer | the kind of an exact slice, and any lexical error |
| `LexicalConfig` and its option types (module `config`) | lexer | the lexical choices a dialect declares; re-exported by `chronicle-authoring`, not redefined (D90) |
| `CheckedLexicalConfig` (module `config`) | lexer | a `LexicalConfig` that can be lexed as declared: the only kind `Lexer::new` takes, borrowed, not copied |
| `LexicalConfigError`, `WordPrefixConflict` (module `config`) | lexer | why a declared configuration cannot be lexed as declared: a word prefix that would change the common set or that the scanner reads another way first, or `[` as both a name quote and a symbol. The parser's `SyntaxError` and authoring's `DialectError` flatten its variants (R3) |
| `Shape`, `NumberShape`, `StringShape`, `QuotedIdentifierShape`, `ParameterStyle`, `PrefixedWordShape`, `MissingCloser` (module `shape`) | lexer | the form the lexer matched, typed data stored on every `Token` (`Token::shape`) beside its kind: which number form (`Decimal`, `Radix`, `Length`), which string or identifier prefix with its declared content kind, a string's escape rule, which quoting, which parameter style, and what would close an unterminated quote. `Copy`, with lengths into the token's text. Computed by the lexer when the token is lexed; `Parse::shape` asks the lexer again for a syntax token. A token's shape is read only by the lexer; everyone else asks it (D91), and no public function takes text and a `LexicalConfig` and returns a shape |
| `StringPrefix`, `StringContent`, `IdentifierPrefix`, `IdentifierContent`, `InvalidStringPrefix`, `InvalidQuotePrefix` (module `config`) | lexer | a declared prefix: its spelling, what its content is and, for a string, what escapes a quote in it; and why a prefix cannot be declared: its spelling, or a string prefix's content and escapes that cannot be read together |
| `string_parts`, `unquote_identifier` | lexer | where the quoted parts of a string token are (read through its shape), and an ordinary quoted name's text: the token's own structure, not a meaning |
| `Parse::shape` | parser | a syntax token's shape: asks the lexer to re-lex the token with the dialect it was parsed with, the one place outside the lexer that recomputes a shape |
| `UnicodeLiteral`, `UnicodeEscapeError` (module `unicode`) | parser | what a `U&` literal's escapes mean, which depends on the `UESCAPE` clause after it: grammar, so not the lexer's. It reads the `UnicodeEscapes` content kind from the token's shape, never the prefix's spelling |
