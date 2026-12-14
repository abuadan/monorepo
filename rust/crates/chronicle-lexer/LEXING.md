# Lexing: scanner, lexer and parser input

This document specifies Chronicle's current lexical pipeline and the boundaries between its stages. It is
an implementation contract for source preservation and stage ownership; it is
not yet a claim that every rule matches a selected ANSI SQL edition. The authoritative SQL lexical reference and conformance method remain open:
[roadmap.md, Q2](../chronicle/roadmap.md#q2-the-lexical-reference-for-ansi-sql-before-m20-ends).

## The pipeline

One path from source text to the grammar. Each stage answers one question, and only `Lexer` is
public in this crate; `Scanner` is private.

```text
 source text (SourceText: proven to fit u32 offsets)
      |
      v
 Scanner      chronicle-lexer   where does the next token end?      -> RawToken  (RawKind, len, error fact)
      |                          (private; no dialect policy,
      |                           but reads LexicalConfig shapes)
      v
 Lexer        chronicle-lexer   what kind is that exact slice?      -> Token     (TokenKind, text, span, error fact)
      |                          (context-free; never moves an extent)
      v
 Input        chronicle-parser  what does this dialect make of it?  -> keyword or identifier, glued `@stage`
      |                          (crate-private)                       forms, SyntaxKind
      v
 grammar      chronicle-parser  does it fit here?                   -> Events -> green tree
```

`Scanner` answers: **what source extent did the scanner consume?** It returns a
`RawToken` containing a `RawKind`, byte length, and optional scanner error fact.
For identifier-like, numeric-looking, and quote-delimited material, it emits
`RawKind::Candidate`; it does not decide whether that slice is a number, word,
string, or quoted identifier. `Scanner`, `RawToken` and `RawKind` are not part of the public API:
the way in is `Lexer`.

`Lexer` answers: **what context-free lexical category fits that exact slice?**
It returns a `Token` with a `TokenKind`, borrowed source text, a half-open UTF-8
byte span, and any lexical error fact (a malformed token keeps its category, so
there is no separate "classification" type). It must not change or split the
scanner's extent. The parser may use the token's category, spelling, and span in a
grammar position; grammar acceptance is not part of `Scanner` or `Lexer`.

`Input` (in `chronicle-parser`) answers: **what does this dialect make of the token?**
It decides keyword or identifier, joins a word prefix such as `@` to the word after it, and maps
the token to a `SyntaxKind`. Dialect configuration reaches the pipeline in two places: the
dialect's `LexicalConfig` shapes the scanner (which quote forms, parameters and operators exist),
and the dialect's words and forms drive `Input`. Neither the scanner nor the lexer knows a
dialect: the caller chooses the dialect, and lexical options are data about token shapes, never
policy. How dialects extend the grammar is decided separately (decisions.md D73).

## Types on this path

| Type | Crate | Why it exists |
|---|---|---|
| `SourceText`, `SourceTooLarge` | lexer | prove once that the source fits Rowan's `u32` offsets, so no span can overflow |
| `Scanner` (private), `RawToken`, `RawKind` (crate-private) | lexer | an extent without a category: where a token ends |
| `Token`, `TokenKind`, `LexError`, `LexErrorKind` | lexer | the category of an exact slice plus any lexical error; a malformed token keeps its category |
| `LexicalConfig`, `IdentifierQuote`, `StringPrefix`, `ParameterStyles`, `DollarQuotes` | lexer | the token shapes a dialect chooses; re-exported by `chronicle-dialect` and `chronicle-authoring`, not redefined |
| `Input` | parser (crate-private) | tokens after dialect interpretation; hides trivia from the grammar |
| `Event` | parser (crate-private) | lets the grammar speak only of significant tokens while one tree builder places trivia |

The scanner/lexer split came from the `1eg3` and `$ign` bugs, where *where a token ends* and
*what it is* were tangled. A separate `TokenClassification` type was deleted: it held the same two
facts as `Token::kind()` and `Token::error()`.

## Current scanner extent rules

These describe the current code, not verified SQL conformance:

- Whitespace is emitted as one trivia extent.
- `--` and `/* ... */` are recognized as comments by the scanner. A block
  comment carries an unterminated-comment fact if EOF arrives first.
- Single quotes, double quotes, backticks, and brackets start a candidate scan
  through a matching closer (doubled closing delimiters are consumed as part
  of the candidate), or through EOF if no closer appears.
- A `$tag$`-shaped opener starts a candidate scan through the next matching
  delimiter, or EOF. A `$`-containing word without such an opener is scanned
  as one candidate.
- A digit starts a numeric-looking candidate. The scanner includes digits,
  an optional decimal portion, identifier-like suffix characters, and a sign
  immediately after `e`/`E`; classification decides whether the whole slice
  matches Chronicle's current number form.
- A letter, Unicode alphanumeric character, `_`, or `$` starts a word-like
  candidate; continuation accepts Unicode alphanumeric characters, `_`, and
  `$`. This intentionally lets the `Lexer` see complete forms such as
  `1eg3` and `$ign`, but the exact SQL identifier grammar still needs a
  ANSI-backed decision.
- Known punctuation/operators use the scanner's punctuation table, with
  longest-match selection for operators. Unknown ASCII punctuation is returned
  as generic punctuation for the parser adapter to interpret; unknown
  non-ASCII characters carry an unexpected-character fact.
- Multiword grammar phrases such as `NOT LIKE` remain multiple lexical tokens.

## Current candidate classification

- A complete single-quoted candidate is `String`; a complete double-quoted,
  backtick-quoted, or bracket-quoted candidate is `QuotedIdentifier`.
- Dollar quoting exists only where the dialect declares it
  (`LexicalConfig::dollar_quotes`, `DollarQuotes::Strings`: PostgreSQL and
  Snowflake). Without it (ANSI SQL, SQLite) the scanner never starts a
  dollar-quoted candidate and classification never reads one, so `$a$x$a$` is
  a word with no error. Both stages read the same option.
- With dollar quoting, a complete dollar-delimited candidate is `String`. A `$tag$` opener with no
  matching closer is word-classified **and** carries an unterminated
  dollar-quoted-string error fact, like the other unterminated forms. A word
  that merely contains `$` (for example `ab$ab$`) is never a dollar-quoted
  string: the text must begin with `$`.
- A candidate matching the current decimal/scientific-number recognizer is
  `Number`. Leading- and trailing-dot numbers are numbers (`.5`, `5.`, `.5E3`), following the
  SQL:1999 and SQL:2016 `<exact numeric literal>`; a `.` after a name, quote, `)`, `]` or digit is
  a qualifier.
- Any other candidate is `Word`. An unterminated quote is currently
  word-classified **and** carries an unterminated-quote error fact; parser
  adapters report that fact before grammar consumes the token.
- `Word` means only this context-free lexical category. It does not establish
  that the spelling is a valid unquoted SQL identifier, column, alias, or name
  in its current grammar position.
- In the tree, names are always identifier tokens, even when spelled like a reserved word;
  `Keyword` tokens appear only where the grammar parsed a keyword.

## Required invariants

- `Lexer::new` takes a `SourceText`, which proves the source fits Rowan's `u32`
  offsets, so no span computation can overflow or panic. Longer sources are
  rejected when the `SourceText` is built.
- Scanner lengths are positive for every emitted token and are UTF-8 byte
  counts ending at character boundaries.
- Lexer classification preserves the scanner's start/end range and borrows the
  exact source slice; it does not normalize, drop, duplicate, or silently split
  source text.
- Concatenating lexer token text reconstructs the original input exactly,
  including whitespace and comments.
- Errors retain the full relevant token extent, and scanning makes progress
  after malformed input.
- Parser recovery and diagnostics may use grammar expectations plus lexical
  facts, but must not reinterpret a word-like category as a valid name without
  applying the eventual SQL lexical/name rules.

## Deferred validation

Before expanding grammar or claiming SQL conformance, choose the authoritative
SQL lexical reference and validate numeric, identifier, quoting, comment, and
operator boundaries against it. Add dialect-specific lexical variation only
after separating universally shared rules from documented dialect rules. The
rustc_lexer comparison is architectural only: preserve token extent and error
facts, then use parser context for diagnostics. Rust-specific behaviour such as
rustc's literal suffixes is not adopted for SQL.
