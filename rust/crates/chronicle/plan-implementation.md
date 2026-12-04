# Chronicle implementation plan (pseudocode)

Reviewed 4 December 2026 against `main` at `15b190c`. This file turns the review findings into ordered, implementable work items. [plan.md](plan.md) stays the index and holds the objective and constraints. [completed.md](completed.md) records what is verified. [plan-precedence.md](plan-precedence.md) holds the keyword and expression precedence tables that W4 and W6 build on.

Conventions used below:

- The **Rust API and error design rules (R1 to R13)** in the next section apply to every item. Items cite the rules they implement, and a PR that adds or changes an error type or public type must say which rules it touched.
- Pseudocode is Rust-shaped but not compilable. Names of existing functions are real; new names are proposals.
- Every item starts with a failing test (**Test first**) and ends with **Done when**, which is what to verify before ticking it off.
- Items marked **(from reading)** were found by reading the source, not by running it. Write the failing test first; if it passes, delete the item.
- Items marked **Needs approval** add a third-party dependency. Per team policy, get explicit approval before adding it.
- Verification command (from plan-precedence.md), run from the repo root:
  `cargo test --manifest-path rust/Cargo.toml -p chronicle -p chronicle-lexer -p chronicle-parser -p chronicle-syntax -p chronicle-benchmark --offline`
  followed by the same with `clippy ... -- -D warnings`. Add new crates to that list as they appear.
- **Cargo only. Never run `bazel build` or `bazel test`** (or any Bazel command). Every "verify" step in this plan means a `cargo` command. `BUILD.bazel` files may be edited by hand when a change needs them, but they are reviewed by reading and are never built here, so a Bazel change is reported as untested.

## Rust API and error design rules (apply to every item)

These rules come from Roman Kashitsyn's [Designing error types in Rust](https://mmapped.blog/posts/12-rust-error-handling.html), whose guiding principle is *be empathetic to the caller*, plus the standard-library traits that make types feel native. They exist to serve one aim: **a full CST, and errors that point at exactly where the problem is.** Every work item below must satisfy them, and each PR description should say which rules it touched.

Audit of the current code (4 December 2026, from reading): only `ParseError` implements `Display` and `std::error::Error`. `LexError` and `LexErrorKind` implement neither. No type implements `FromStr`, `TryFrom`, `From` between our own error types, `Iterator` or `IntoIterator`. No type is `#[must_use]`. `thiserror` and `anyhow` are not in the workspace manifest.

### R1. One specific enum per layer; no umbrella error

Each stage owns a small enum describing what can go wrong *there*: `LexError` (lexer), `ParseError` (parser), `SourceTooLarge` (source validation), analysis diagnostics (semantic), `CatalogError` (metadata providers), `ConfigError` (project config), `CliError` (binary). Do not add a `ChronicleError` that all of them convert into, and do not use `anyhow` or `Box<dyn Error>` in library crates. Callers handle errors per stage; they should never match on a project-wide bag.

### R2. Describe the problem, not the implementation

Variants are named for SQL problems (`UnterminatedString`, `DuplicateCte`, `UnknownColumn`), never for the tool that found them. No public error type wraps `miette::Report`, a Rowan error, or any dependency's error. The only allowed wrapped error is `std::io::Error`, and only with the operation and path attached (`ConfigError::Read { path, operation, .. }`).

Rowan caveat, stated honestly: `TextRange`, `TextSize` and `SyntaxNode` are Rowan types and are part of Chronicle's public API, because the CST is the product. Re-export them from one place (`chronicle-source`), document that bumping Rowan is a breaking change for Chronicle, and never let *another* dependency's types appear in a signature.

### R3. Embed cases, do not wrap error types

Where an error type from another layer is *our own*, flatten what callers need to match on instead of nesting generic wrappers. `ParseError` implements `From<LexError>` and maps lexical failures to variants callers can match without unwrapping a second enum. Error types hold plain data (`TextRange`, `Keyword`, `String`, small enums) so they are `Clone + PartialEq + Eq + Send + Sync + 'static`, can be compared in tests, and can cross process or thread boundaries. No `Box<dyn Error>` fields, no downcasting. For `io::Error` inside an error that must stay `Clone`, store `io::ErrorKind` plus the message.

### R4. Panics only for bugs in our code; validate input at the boundary

- Caller-controlled data (source text, file contents, config) never reaches an `expect`, `unwrap`, or unchecked slice. Anything that can fail on user input returns an error.
- Invariants in our own code use `debug_assert!` (token progress, event nesting, ordered non-overlapping spans) and `expect("why this cannot fail")` with the reason in the message.
- Add `#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]` to the library crates, with a reasoned `#[allow]` at each documented invariant. Evaluate `clippy::string_slice` for the lexer: it would have flagged the `text[1..]` panic in W1a.

### R5. Parse, don't validate

Replace repeated checks with types that are valid by construction, built through `FromStr` or `TryFrom`:

```rust
/// Source text that fits Rowan's u32 offsets. Constructing it is the one place the size is checked.
pub struct SourceText<'a>(&'a str);
impl<'a> TryFrom<&'a str> for SourceText<'a> {
    type Error = SourceTooLarge;                       // { len: usize }
    fn try_from(s: &'a str) -> Result<Self, SourceTooLarge> {
        u32::try_from(s.len()).map(|_| Self(s)).map_err(|_| SourceTooLarge { len: s.len() })
    }
}
// Lexer::new(SourceText) and Parser take SourceText, so `text_range` can never overflow and never needs `expect`.
```

Other validated types: `Keyword`, `NormalizedName`, `RelationName`, `Dialect`, `Severity`, `ErrorCode`.

### R6. Standard-trait checklist

Implement a trait when the type has that meaning, not for completeness. Each row is a task for the item named in the last column.

| Type | Traits to implement | Notes | Item |
|---|---|---|---|
| `LexError`, `ParseError`, `SourceTooLarge`, `ConfigError`, `CatalogError`, `CliError` | `Debug`, `Display`, `std::error::Error`, `Clone`, `PartialEq`, `Eq` | `source()` only where an `io::Error` is wrapped | W1, W5 |
| `ParseError` | `From<LexError>`, `From<SourceTooLarge>` | replaces `ParseError::lexical` | W5 |
| `ParseErrors` (new, a non-empty list) | `Error`, `Display`, `IntoIterator` (owned and `&`), `Index`-free `first()` | the multi-error value returned by `parse` | W5 |
| `Keyword` | `FromStr` (`Err = UnknownKeyword`), `Display` (canonical spelling), `AsRef<str>`, `Copy`, `Hash`, `Ord` | `from_word` becomes a thin wrapper over `FromStr` | W4 |
| `Dialect` | `FromStr` (`Err = UnknownDialect { name, known }`), `Display`, `Default` (= `STANDARD`) | used by `--dialect` and by config files | W9 |
| `Severity`, `ErrorCode` | `FromStr`, `Display`, `Ord` for severity | for `--deny`, `--allow`, config | W13 |
| `RelationName`, `NormalizedName` | `FromStr` (`Err = InvalidRelationName { offset, reason }`), `Display` (re-quotes when needed), `Hash`, `Eq`, `TryFrom<Vec<NormalizedName>>`, `IntoIterator for &RelationName` | parsed with Chronicle's own lexer so the offset is exact | W14 |
| `Scanner`, `Lexer` | `Iterator`, `FusedIterator` | removes manual `while let Some(t) = lexer.next_token()` loops | W3 |
| `Input` (parser tokens) | `IntoIterator for &Input` over significant tokens | | W3 |
| `Diagnostics` (new collection) | `Default`, `IntoIterator` (owned, `&`), `FromIterator<Diagnostic>`, `Extend<Diagnostic>`, `AsRef<[Diagnostic]>` | one collection type for all stages | W13 |
| `Parse` | `#[must_use]`, `Send + Sync` (compile-time assert), `into_result(self) -> Result<SyntaxNode, ParseErrors>` | | W11 |
| `SyntaxKind` | `Display` (stable lowercase names), `Debug` | snapshot tests stop depending on `{:?}` formatting | W12 |
| AST wrappers (`Name`, `Query`, ...) | `TryFrom<SyntaxNode>` (`Err = WrongNodeKind { expected, found }`), `From<Self> for SyntaxNode`, `Display` for `Name` (original spelling) | `AstNode::cast` stays for `Option`-style use | W12 |
| `AstChildren<N>` | `Iterator` as a named type | accessors return it instead of opaque `impl Iterator`, so callers can store it | W12 |
| `TokenSet` | `FromIterator<SyntaxKind>`, `const fn contains` | recovery stop sets | W8 |
| `LineCol` | `Display` (1-based `line:col`), `Ord` | | W11 |
| `Completeness`, `Reason` | `Display`, `Default` (`Complete`) | summary line in `check` | W14 |
| CLI `Outcome` | `From<Outcome> for ExitCode` | one place for exit-code policy | W15 |

### R7. `Display` rules

- Lazy: no message strings built at construction; `Display` formats from fields.
- Rust convention: lowercase first letter, no trailing period, no embedded chain (the chain is `source()`'s job).
- Never echo the contents of string or number literals (see R10).
- When a message needs context the error does not own (file name, line and column), use a display adapter instead of storing it:

```rust
impl Diagnostic {
    pub fn display<'a>(&'a self, map: &'a SourceMap) -> impl fmt::Display + 'a {
        DisplayWith { diag: self, map }                // "path:line:col: error[code]: message"
    }
}
```

### R8. Errors point at exact locations: the span contract

Exact location is the point of the project, so it is enforced by construction, not by convention:

- Error fields are private. The only way to build a `ParseError` is a named constructor that takes the **token** (or tokens) involved and derives the span itself. Callers cannot hand-write a wrong range.
- Every variant documents its primary span rule in one place (this table is copied into the `ParseError` rustdoc):

| Variant | Primary span |
|---|---|
| `Lexical(UnexpectedCharacter)` | the one character |
| `Lexical(Unterminated*)` | opening delimiter through end of input (current behaviour, documented in the parser README) |
| `UnexpectedToken` | the full token |
| `UnexpectedEof`, any missing token | zero-width at the **end of the last significant token**, not after trailing whitespace or comments. (Currently `Parser::eof` is the end of the last *peeked* token, which includes trivia; from reading.) |
| `UnclosedDelimiter` | zero-width where the closer was expected, plus a secondary label on the opening delimiter |
| `ReservedWordAsName` | the token |

- Invariant test (W2): every error span lies inside the source, starts and ends on UTF-8 character boundaries, and starts and ends on token boundaries. Zero-width spans sit on a token edge.
- Spans are in the error, not in the message text, so renderers (terminal, JSON, LSP) all point at the same place.

### R9. Errors carry enough data to be handled, not just printed

Prefer typed fields to strings. Expectations are an enum (`Expectation::SelectItem`, `TableReference`, `Expression`, `Keyword(Keyword)`, `Token(&'static str)`), the found token is a `FoundToken` (see R10), and semantic errors carry names and the spans they relate to (`DuplicateCte { name, first_definition }`). A `reason: String` is acceptable only as extra context beside typed fields, never as the only information.

### R10. Do not leak sensitive data

SQL text can contain customer data in string literals. Errors and diagnostics therefore store *what kind* of token was found, not its contents:

```rust
pub enum FoundToken {
    Keyword(Keyword), Identifier, QuotedIdentifier, StringLiteral, NumberLiteral,
    Operator(Box<str>), Punctuation(char), EndOfInput,
}
// Display: "keyword `FROM`", "a string literal", "identifier", "end of input". Literal contents never appear.
```

`Identifier` display may show the name because names are schema, not data; `StringLiteral` and `NumberLiteral` never do. The source excerpt in *human* terminal output is the user's own file on their own screen. JSON output carries spans, not excerpts, unless explicitly requested, so CI logs do not contain query text by default.

### R11. Test errors by kind and span; keep rendered text tests few

For every public error enum, add one exhaustive helper so a new variant breaks the build until it is handled:

```rust
#[cfg(test)]
fn contract(kind: &ParseErrorKind) -> (&'static str /*code*/, SpanRule) {
    match kind { /* every variant, no wildcard */ }
}
#[test] fn every_variant_has_code_display_and_span_rule() { for sample in samples() { .. } }
```

Assertions in feature tests use `kind()` and `span()`. A small number of rendered-output snapshots stay in `chronicle` for the presentation layer.

### R12. Libraries versus the application

Library crates return typed errors and never print. The `chronicle` binary may be as simple as it likes, but still uses a small private `CliError` enum with `Display` and `From<io::Error>` plus path context, not `anyhow`. **Needs approval:** `thiserror` (reduces `Display`/`Error` boilerplate) and `anyhow`. The plan assumes hand-written impls so it does not depend on either; if `thiserror` is approved, only the impl blocks change.

### R13. API hygiene

- `#[must_use]` on `Parse`, `Diagnostics`, `ParseErrors`, and on constructors returning `Result`.
- Compile-time `Send + Sync + 'static` assertions for every error type and for `Parse`.
- Keep public enums exhaustive inside the workspace so the compiler finds every `match` when a variant is added. Revisit `#[non_exhaustive]` at the first external release.
- Keep recoverable errors as values. `?` is for fail-fast paths; recovery (W8) collects errors into the list and continues.

### R14. Delete as you go

Redundant code is a defect, not a convenience. The removal ledger in W19 is the authoritative list.

- A PR that adds a replacement deletes the thing it replaces, in the same change. No `#[deprecated]` shims and no compatibility wrappers inside the workspace.
- Temporary code is marked `// SCAFFOLD(Wn): remove when ...`. Landing item Wn deletes every marker for Wn.
- Dead code is deleted, not commented out and not hidden behind `#[allow(dead_code)]`.
- Before deleting a public item, grep every consumer (crates, `chronicle-benchmark`, facade re-exports, `BUILD.bazel`, docs). After deleting, name the test or reviewed snapshot diff that shows behaviour is unchanged.
- A type that admits a state the code calls impossible (an `unreachable!` arm, a variant "the lexer never emits") is a design defect to fix by splitting the type, not by keeping the panic.

---

## Objectives these items serve

1. SQL compiler with Rust-style diagnostics: W1, W5, W8, W13, W15.
2. Lossless CST with exact spans: W1, W2, W3, W11.
3. LSP and lint foundation: W3, W8, W11, W12, W17.
4. Project validation (columns exist, tables resolve, CTE names valid): W4, W7, W9, W12, W14.

## Dependency order

```
W1 bugs ─► W2 invariants ─► W3 trivia ─► W4 names ─► W6 markers+Pratt ─► W7 grammar ─► W8 statements+recovery
                                  │                                                         │
                                  └─► W5 typed errors ─► W13 diagnostics ───────────────────┤
W9 dialect data ─► W10 lexer features                                                       ▼
W11 Parse/FileId/LineIndex ─► W12 typed AST ─► W14 semantic ─► W15 CLI check ─► W17 lint/LSP
W16 housekeeping: independent, do alongside W1
W19 removal ledger: group A is safe now; groups B to E are deleted inside the item that replaces them
W18 layout: step 0 (move-only split of lib.rs) first, then W3 and the rest of W18 together
```

W1, W2, W16 and the group A deletions in W19 can start immediately. W18 step 0 (the move-only split of `lib.rs` and relocation of its tests) is the first M1 change, because it makes every later diff smaller. W3 should land before the grammar grows (W6 to W8), because it touches nearly every grammar function and deletes `bump_trivia`.

---

## W1. Correctness bugs in the lexer and lexer/parser boundary

### W1a. Panic on words starting with a multibyte character

**Where:** `chronicle-lexer/src/lib.rs`, `is_dollar_quoted`, called from `classify_candidate` for every non-quote, non-number candidate.

**Problem:** `text[1..]` slices inside a multibyte first character. Reproduced by copying the function into a standalone program: `élan` panics with "start byte index 1 is not a char boundary". The same function also classifies `ab$ab$` as a dollar-quoted string because it never checks that the text starts with `$`.

**Test first** (in `chronicle-lexer`):

```rust
#[test]
fn words_starting_with_non_ascii_letters_classify_without_panic() {
    for src in ["élan", "ñandú", "日本", "éa$éa$"] {
        let tok = Lexer::new(src).next_token().unwrap();
        assert_eq!(tok.kind(), TokenKind::Word, "{src}");
        assert_eq!(tok.error(), None);
    }
}
#[test]
fn dollar_suffixed_identifiers_are_not_strings() {
    let tok = Lexer::new("ab$ab$").next_token().unwrap();
    assert_eq!(tok.kind(), TokenKind::Word);
}
```

**Fix:**

```rust
fn is_dollar_quoted(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('$') else { return false };
    let Some(tag_len) = rest.find('$') else { return false };   // "$tag$": tag_len = 3
    let delimiter = &text[..tag_len + 2];                       // includes both '$'
    text.len() >= delimiter.len() * 2 && text.ends_with(delimiter)
}
```

### W1b. Unterminated dollar-quoted string has no error fact

**Where:** `scanner.rs::scan_dollar_quoted_candidate` returns `(Candidate, None)` even when EOF arrives before the closing delimiter, and `classify_candidate` then falls through to `Word` with no error.

**Test first:** `SELECT $tag$abc` yields a lexer error with span from `$tag$` to EOF.

**Fix:**

```rust
// chronicle-lexer
enum LexErrorKind { ..., UnterminatedDollarString }

// classify_candidate, before the is_number branch
if text.starts_with('$') && has_dollar_open_delimiter(text) {
    return match is_dollar_quoted(text) {
        true  => Token(TokenKind::String),
        false => TokenWithError { kind: TokenKind::Word, error: UnterminatedDollarString },
    };
}
// chronicle-lexer Display for LexErrorKind and chronicle-parser ParseError::code: add the arm, with message
// "unterminated dollar-quoted string" and label "string starts here but is not closed".
```

### W1c. Lexer-error tokens are not retained in the CST **(from reading)**

**Where:** `chronicle-parser/src/lib.rs::LexerSource::raw_token` returns `Err(LexError)` for any token with an error fact. The token has already been consumed from the lexer, but it is never returned. `grammar.rs::consume_remaining_as_error` records the error and sets `lookahead = None`, so the bytes of the bad token are in no event. The existing recovery test only covers `SELECT x FROM`, which is a non-lexical error.

**Test first:**

```rust
#[test]
fn recovery_keeps_every_byte_for_lexical_errors() {
    for src in ["SELECT 'oops", "SELECT x £ FROM t", "SELECT [a", "/* open", "SELECT $t$x"] {
        let out = parse_with_recovery(src, Dialect::STANDARD);
        assert_eq!(out.syntax.text().to_string(), src, "{src}");
        assert!(!out.errors.is_empty());
    }
}
```

**Fix:** stop using `Err` for lexical errors. Make them diagnostics on a side channel and keep the token in the stream.

```rust
// TokenSource (see W3 for the final shape)
fn current(&mut self) -> Option<Token<'src>>;          // never Err; Token carries its own error fact

// Parser
fn peek(&mut self) -> Option<Token<'src>> {
    if self.lookahead.is_none() {
        self.lookahead = self.input.current();
        if let Some(tok) = self.lookahead {
            self.eof = tok.end();
            if let Some(kind) = tok.error()
                && self.reported_lex.insert(tok.start())       // report once per token
            {
                self.errors.push(ParseError::from(LexError { kind, span: tok.span }));   // From impl, see W5
            }
        }
    }
    self.lookahead
}

// syntax_kind: a token with an error fact becomes an Error leaf, text preserved
fn syntax_kind(&self, tok: Token) -> SyntaxKind {
    if tok.error().is_some() { return SyntaxKind::Error; }
    ...
}
```

Dialect punctuation glue (`@stage`) in `LexerSource::next_token` also returns `Err` today for unknown punctuation, and the `pending` buffer exists only to undo the glue attempt. Replace with: unknown `Punctuation` becomes a token of kind `Unknown` with `UnexpectedCharacter`, and glue happens in the retokenize pass described in W3.

Because `peek` no longer returns `Result`, every `?` on `peek`, `bump_trivia`, `at_keyword` and `at_kind` disappears. This is the main reason to do W1c together with W3.

### W1d. Source larger than `u32::MAX` panics

**Where:** `lexer/src/lib.rs::text_range` uses `expect`. Callers control the input size.

**Fix (R5, parse don't validate):** make the size check a type, so the invariant is established once and the rest of the code cannot get it wrong.

```rust
// chronicle-lexer: SourceText is defined in R5
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceTooLarge { pub len: usize }
impl fmt::Display for SourceTooLarge { /* "source is {len} bytes, which exceeds the supported maximum" */ }
impl std::error::Error for SourceTooLarge {}

impl<'src> Lexer<'src> {
    pub fn new(source: SourceText<'src>) -> Self;          // infallible: size already proven
}
// text_range(start, end) uses TextSize::try_from(..) and `unreachable!("SourceText guarantees the range")`
// documented as an invariant; no caller-controlled path reaches it.

// chronicle-parser: the convenience API converts at the boundary
pub fn parse_with_recovery(source: &str, dialect: Dialect) -> Parse {
    match SourceText::try_from(source) {
        Ok(text) => parse_text(text, dialect),
        Err(too_large) => Parse::empty_root(ParseError::from(too_large)),
        // documented: the tree is an empty Root and losslessness is not claimed for this one error
    }
}
pub fn parse_text(source: SourceText<'_>, dialect: Dialect) -> Parse;   // typed entry point for callers that already hold a SourceText
```

**Test first:** a stubbed size check (do not allocate 4 GiB) via an internal constructor that takes the length limit as a parameter.

**Done when:** all four tests pass, and a grep for `expect(` in non-test code of `chronicle-lexer` shows only documented invariants.

---

## W2. Lossless and ordering invariants as executable checks

**Goal:** the claims in `LEXING.md` ("concatenating token text reconstructs the input", "scanning makes progress") become tests over generated inputs, not just a few examples.

Dependency-free generator (no new crates):

```rust
// chronicle-lexer/tests/invariants.rs
const ATOMS: &[&str] = &[
    "SELECT", " ", "\n", "\t", "x", "é", "日", "'", "\"", "`", "[", "]", "$", "$a$", "--", "/*", "*/",
    "1", "1e", "+", "-", ".", ",", "(", ")", ";", "<", ">", "=", "|", "::", "@", "£", "\u{00a0}",
];
fn all_inputs(max_atoms: usize) -> impl Iterator<Item = String> { /* depth-first product of ATOMS */ }

#[test]
fn scanner_progress_and_lossless_for_all_short_inputs() {
    for src in all_inputs(4) {
        let mut offset = 0; let mut rebuilt = String::new();
        let mut lexer = Lexer::new(&src);
        while let Some(tok) = lexer.next_token() {
            assert_eq!(usize::from(tok.span.start()), offset, "gap/overlap in {src:?}");
            assert!(tok.span.len() > 0.into(), "zero-length token in {src:?}");
            assert!(src.is_char_boundary(usize::from(tok.span.end())));
            offset = usize::from(tok.span.end()); rebuilt.push_str(tok.text);
        }
        assert_eq!(rebuilt, src);
    }
}
```

Parser-level (after W1c):

```rust
#[test]
fn parse_with_recovery_is_lossless_and_never_panics() {
    for src in all_inputs(4) {
        let out = parse_with_recovery(&src, Dialect::STANDARD);
        assert_eq!(out.syntax.text().to_string(), src);
        assert_node_ranges_nest_and_tile(&out.syntax);    // children contiguous, ordered, inside parent
    }
}
```

Error spans are part of the same invariant set (R8). Every `ParseError` produced for a generated input must point at a real, token-aligned place:

```rust
fn assert_error_spans_are_exact(src: &str, errors: &[ParseError], tokens: &[Token]) {
    for e in errors {
        let (s, t) = (usize::from(e.span().start()), usize::from(e.span().end()));
        assert!(t <= src.len() && src.is_char_boundary(s) && src.is_char_boundary(t), "{src:?}: {e}");
        let on_edge = |off: usize| off == 0 || off == src.len()
            || tokens.iter().any(|tok| usize::from(tok.start()) == off || usize::from(tok.end()) == off);
        assert!(on_edge(s) && on_edge(t), "span not token-aligned in {src:?}: {e}");
        if s == t { /* zero-width: must be at the end of the last significant token, never inside trivia */ }
        for (rel, _) in e.related_spans() { /* same checks */ }
    }
}
```

This is what makes "errors point at exactly where the problem is" enforceable, not aspirational.

With 34 atoms, depth 4 gives about 1.3M inputs (depth 3 about 39k), which is too slow for a unit test run. Use depth 3 by default, and depth 4 behind `#[ignore]` or an env var.

Optional later: `proptest` or `cargo-fuzz` for the same invariants. **Needs approval** before adding either.

**Done when:** tests pass at depth 3 under `cargo test`. If the suite should also have a Bazel `rust_test` target, add it to `BUILD.bazel` by hand and report it as untested; do not run Bazel.

---

## W3. Move trivia out of the grammar and into the tree sink

**Problem:** `bump_trivia()?` has 27 call sites across `grammar.rs` (5), `grammar/query.rs` (17) and `grammar/select.rs` (6). Its contract is inconsistent: `expect_keyword` bumps trivia internally while `expect_name` and `expect_kind` do not. W18 has the full analysis and migration order. Whitespace lands in whichever node is open at the next call (for example inside `SelectList` before the first `SelectItem`), and `peek` returns `Result` only because the lexer can fail. Trivia placement is part of the CST contract for formatting and LSP, so it should be one policy in one place.

**Design:** lex everything up front, give the parser only significant tokens, and let the sink place trivia.

```rust
// chronicle-parser
pub struct Input<'src> {
    source: &'src str,
    all: Vec<Token<'src>>,          // every token including trivia, in source order
    significant: Vec<u32>,          // indices into `all` of non-trivia tokens
}
impl<'src> Input<'src> {
    pub fn new(source: &'src str, dialect: Dialect) -> Self {
        let raw: Vec<Token> = Lexer::new(source).collect();            // add Iterator impl
        let all = dialect.retokenize(source, raw);                      // glue "@" + word, etc. (W1c)
        let significant = all.iter().enumerate()
            .filter(|(_, t)| !is_trivia(t.kind())).map(|(i, _)| i as u32).collect();
        Self { source, all, significant }
    }
    fn nth(&self, n: usize) -> Option<Token<'src>> {
        self.significant.get(n).map(|&i| self.all[i as usize])
    }
}

// Parser cursor is now an index, with free lookahead
struct Parser<'src> { input: &'src Input<'src>, pos: usize, events: Vec<Event>, errors: Vec<ParseError>, .. }
fn peek(&self) -> Option<Token<'src>> { self.input.nth(self.pos) }
fn nth(&self, n: usize) -> Option<Token<'src>> { self.input.nth(self.pos + n) }   // multiword phrases: IS NOT NULL
fn bump(&mut self) { self.events.push(Event::Token { kind: self.kind_of(self.peek()?), idx: self.pos }); self.pos += 1 }
```

Events now reference significant-token positions instead of carrying text and span:

```rust
enum Event {
    Start { kind: SyntaxKind, forward_parent: Option<u32> },   // forward_parent added in W6
    Token { kind: SyntaxKind },                                // consumes the next significant token
    Finish,
    Error(ParseError),
}
```

Sink policy v1 (node ranges are tight, trivia belongs to the enclosing node):

```rust
fn build_tree(events: Vec<Event>, input: &Input, mut sink: impl TreeSink) {
    let mut next_all = 0usize;                      // next unemitted index into input.all
    let flush_trivia = |sink, upto_all: usize| { while next_all < upto_all { sink.token(trivia_kind, text); next_all += 1 } };
    let mut sig = 0usize;
    for ev in events {
        match ev {
            Start { kind, .. } => {
                flush_trivia(sink, input.significant_start(sig));   // trivia before a node goes to the PARENT
                sink.start_node(kind);
            }
            Token { kind } => {
                flush_trivia(sink, input.significant_start(sig));
                sink.token(kind, input.sig_text(sig)); sig += 1; next_all += 1;
            }
            Finish => sink.finish_node(),           // never flush: trailing trivia is the parent's
            Error(_) => {}
        }
    }
    flush_trivia(sink, input.all.len());            // trailing trivia ends up in Root
    sink.finish()
}
```

Invariants to test (add to W2): every non-root node's first and last leaf is non-trivia, and `node.text_range()` of any non-root node starts and ends at a significant token.

Phase 2 (formatter and docs, not needed now): attach a leading comment run to the following node when only whitespace without a blank line separates them.

**API break (safe in-workspace):** `TokenSource`, `LexerSource` and `parse_events_with_source` are re-exported only by `chronicle/src/lib.rs`, with no other consumers. Replace them with `Input`. Keep a `TokenSource`-like trait only if tests need injected tokens.

**Std traits (R6):** make the lexer an ordinary iterator so the manual `while let Some(tok) = lexer.next_token()` loops disappear.

```rust
impl<'src> Iterator for Lexer<'src> { type Item = Token<'src>; fn next(&mut self) -> Option<Token<'src>> { self.next_token() } }
impl std::iter::FusedIterator for Lexer<'_> {}            // next_token keeps returning None at EOF; add a test
impl Iterator for Scanner<'_> { type Item = RawToken; .. }
impl<'a, 'src> IntoIterator for &'a Input<'src> { type Item = Token<'src>; type IntoIter = /* significant tokens */; .. }
// Input::new(source, dialect) then reads: Lexer::new(source).collect::<Vec<_>>()
```

**Test first:**

```rust
#[test]
fn trivia_is_not_inside_nodes_at_the_edges() {
    let root = parse("  SELECT /*c*/ x ,\n y  -- end", STANDARD).unwrap();
    for node in root.descendants().filter(|n| n.kind() != SyntaxKind::Root) {
        assert!(!is_trivia_kind(node.first_token().unwrap().kind()));
        assert!(!is_trivia_kind(node.last_token().unwrap().kind()));
    }
    assert_eq!(root.text().to_string(), "  SELECT /*c*/ x ,\n y  -- end");
}
```

Existing snapshot tests (`parses_standard_select_and_preserves_source`, `parses_dialect_additions_only_when_selected`) will change, because whitespace moves out of `SelectList`. Regenerate them deliberately and review the diff, since that diff is the new trivia policy.

**Done when:** no `bump_trivia` remains in the grammar, `peek`/`at_*` return plain values, and W2 passes.

---

## W4. Name tokens and keyword classes

**Problems:**

- `syntax_kind` labels any word in the 376-word reserved list as `SyntaxKind::Keyword`, even in name position. From reading, `SELECT value FROM t` produces a `Keyword` token for `value`. Semantic code cannot trust token kind to find names.
- `is_clause_reserved` in `grammar.rs` is a hardcoded list that duplicates the generated keyword table.
- `expect_keyword("FROM")` reports "a required keyword", losing the keyword.

**Design:**

```rust
// data: add data/non_reserved.txt (SQL:2023 non-reserved words) with the same updater script
// build.rs: generate  Keyword::class(self) -> KeywordClass   (see plan-precedence.md Phase 1)
enum KeywordClass { Reserved, NonReserved }          // contextual = dialect-owned, listed in Dialect

enum NamePosition { Column, Table, Alias, CteName, Function, Schema }

impl Dialect {
    fn keyword_class(&self, word: &str) -> Option<KeywordClass>;
    fn is_reserved_in(&self, word: &str, pos: NamePosition) -> bool;   // table-driven: per-dialect overrides
}

// Parser
fn at_name(&self, pos: NamePosition) -> bool {
    match self.peek() {
        Some(t) if t.kind() == QuotedIdentifier => true,
        Some(t) if t.kind() == Word && t.has_unquoted_name_shape() => !self.dialect.is_reserved_in(t.text, pos),
        _ => false,
    }
}
fn expect_name(&mut self, pos: NamePosition) -> Result<()> {
    if !self.at_name(pos) { return Err(self.unexpected(Expectation::Name(pos))); }   // W5: typed expectation, span derived from the token
    self.bump_as(SyntaxKind::Identifier);        // always Identifier (or QuotedIdentifier), never Keyword
    Ok(())
}
```

Keyword expectations carry the spelling (needs W5's typed errors, since `expected` can no longer be `&'static str` only):

```rust
fn expect_keyword(&mut self, kw: Keyword) -> Result<()> {
    if self.at_keyword(kw) { self.bump_as(SyntaxKind::Keyword); Ok(()) }
    else { Err(self.unexpected(Expectation::Keyword(kw))) }           // "expected keyword `FROM`, found ..." (W5 constructor derives the span)
}
```

**Std traits (R5, R6):** the keyword table becomes a validated type, not a lookup function.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownKeyword { pub input: String }            // Display + Error; the one case callers can act on
impl std::str::FromStr for Keyword {
    type Err = UnknownKeyword;
    fn from_str(s: &str) -> Result<Self, UnknownKeyword> {
        Keyword::lookup(s).ok_or_else(|| UnknownKeyword { input: s.to_owned() })   // ASCII case-insensitive, binary search as today
    }
}
impl fmt::Display for Keyword { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self.as_str()) } }
impl AsRef<str> for Keyword { fn as_ref(&self) -> &str { self.as_str() } }
impl Keyword { pub fn iter() -> impl Iterator<Item = Keyword> { Self::ALL.iter().copied() } }
// `from_word(&str) -> Option<Keyword>` stays as `s.parse().ok()` for hot paths that do not need the error.
```

Help text when a reserved word is used as a name (rustc-style):

```
error: expected a select item, found keyword `FROM`
  help: `FROM` is a reserved word; quote it as "FROM" to use it as a name
```

**Test first:**

```rust
#[test] fn reserved_word_as_name_is_rejected_with_quote_hint() { /* SELECT from FROM t */ }
#[test] fn nonreserved_word_is_an_identifier_token() {
    // SELECT value FROM t  -> token kind Identifier, not Keyword
}
#[test] fn quoted_reserved_words_are_names() { /* "SELECT", `FROM`, [WHERE] */ }
```

**Done when:** `is_clause_reserved` is deleted, and `SyntaxKind::Keyword` appears in the CST only for tokens parsed *as* keywords.

---

## W5. Typed parse errors

Applies R1 to R3, R6 to R11.

**Problem:** `ParseError` is a struct of strings with public fields. The lexer's `LexErrorKind` is flattened into messages by `ParseError::lexical`, end of input is `found == None`, messages are built eagerly with `format!`, found-token text is copied into the error (R10), spans are passed in by hand at each call site (R8), and `Diagnostic::code` is the constant `"chronicle::parse::syntax"`. `LexError` has no `Display` or `Error` impl.

### Types

```rust
// chronicle-lexer
impl fmt::Display for LexErrorKind { /* "unterminated string literal", ... lazy, lowercase, no period */ }
impl fmt::Display for LexError     { /* "{kind} at {start}..{end}" */ }
impl std::error::Error for LexError {}

// chronicle-parser
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseErrorKind {
    Lexical(LexErrorKind),                              // our own type from the layer below, so one level of nesting is fine
    UnexpectedToken   { found: FoundToken, expected: Expectation },
    UnexpectedEof     { expected: Expectation },
    UnclosedDelimiter { delimiter: Delimiter, open: TextRange },   // secondary label points at `open`
    ReservedWordAsName{ word: Keyword },
    SourceTooLarge    { len: usize },
}

/// What the grammar wanted. Typed so callers can match and renderers can word it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expectation {
    Statement, SelectItem, TableReference, Expression, Name(NamePosition), SetOperator,
    Keyword(Keyword), Token(&'static str), EndOfInput,
    OneOf(&'static [Expectation]),
}
impl fmt::Display for Expectation { /* "a select item", "keyword `FROM`", "end of input" */ }

pub enum FoundToken { /* see R10 */ }
impl FoundToken { fn describe(tok: Token<'_>, dialect: Dialect) -> Self; }   // never stores literal contents

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError { kind: ParseErrorKind, span: TextRange, help: Option<Help> }   // fields private (R8)
pub enum Help { QuoteReservedWord(Keyword), AddMissing(Expectation), Static(&'static str) }
```

### Constructors derive the span (R8)

```rust
impl ParseError {
    pub(crate) fn unexpected_token(tok: Token<'_>, expected: Expectation, dialect: Dialect) -> Self {
        Self { kind: UnexpectedToken { found: FoundToken::describe(tok, dialect), expected }, span: tok.span, help: None }
    }
    /// `after` is the last significant token consumed; the span is zero-width at its end.
    pub(crate) fn unexpected_eof(after: Option<Token<'_>>, expected: Expectation) -> Self {
        let at = after.map_or(TextSize::from(0), |t| t.end());
        Self { kind: UnexpectedEof { expected }, span: TextRange::empty(at), help: Some(Help::AddMissing(expected)) }
    }
    pub(crate) fn unclosed(open: Token<'_>, delimiter: Delimiter, after: Token<'_>) -> Self {
        Self { kind: UnclosedDelimiter { delimiter, open: open.span }, span: TextRange::empty(after.end()), help: None }
    }
    pub fn kind(&self) -> &ParseErrorKind;
    pub fn span(&self) -> TextRange;
    pub fn expected(&self) -> Option<Expectation>;           // typed accessor, replaces the public `expected` field
    pub fn found(&self) -> Option<&FoundToken>;
    pub fn related_spans(&self) -> impl Iterator<Item = (TextRange, RelatedKind)> + '_;   // e.g. the unclosed `(`
    pub fn code(&self) -> ErrorCode;
}

impl From<LexError> for ParseError {
    fn from(e: LexError) -> Self { Self { span: e.span, kind: ParseErrorKind::Lexical(e.kind), help: None } }
}
impl From<SourceTooLarge> for ParseError { /* span 0..0, kind SourceTooLarge */ }

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            Lexical(k)                      => write!(f, "{k}"),
            UnexpectedToken { found, expected } => write!(f, "expected {expected}, found {found}"),
            UnexpectedEof   { expected }    => write!(f, "expected {expected}, found end of input"),
            UnclosedDelimiter { delimiter, .. } => write!(f, "unclosed {delimiter}"),
            ReservedWordAsName { word }     => write!(f, "`{word}` is a reserved word and cannot be used as a name"),
            SourceTooLarge { len }          => write!(f, "source is {len} bytes, which exceeds the supported maximum"),
        }
    }
}
impl std::error::Error for ParseError {}           // no `source()`: nothing is wrapped
```

Diagnostic codes are per kind (stable, documented):

```rust
fn code(&self) -> ErrorCode {
    ErrorCode(match &self.kind {
        Lexical(UnexpectedCharacter)               => "chronicle::lex::unexpected_character",
        Lexical(UnterminatedString)                => "chronicle::lex::unterminated_string",
        Lexical(UnterminatedQuotedIdentifier)      => "chronicle::lex::unterminated_quoted_identifier",
        Lexical(UnterminatedBlockComment)          => "chronicle::lex::unterminated_block_comment",
        Lexical(UnterminatedDollarString)          => "chronicle::lex::unterminated_dollar_string",
        UnexpectedToken { .. }                     => "chronicle::parse::unexpected_token",
        UnexpectedEof { .. }                       => "chronicle::parse::unexpected_eof",
        UnclosedDelimiter { .. }                   => "chronicle::parse::unclosed_delimiter",
        ReservedWordAsName { .. }                  => "chronicle::parse::reserved_word_as_name",
        SourceTooLarge { .. }                      => "chronicle::source::too_large",
    })
}
```

### Many errors as one error value

`parse()` today returns only the first error. Return all of them, as a type that is itself an `Error`:

```rust
#[must_use]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseErrors(Vec<ParseError>);            // invariant: never empty (constructed only from a non-empty Vec)
impl ParseErrors {
    pub fn first(&self) -> &ParseError;
    pub fn iter(&self) -> std::slice::Iter<'_, ParseError>;
}
impl IntoIterator for ParseErrors        { type Item = ParseError;  type IntoIter = std::vec::IntoIter<ParseError>; .. }
impl<'a> IntoIterator for &'a ParseErrors { type Item = &'a ParseError; type IntoIter = std::slice::Iter<'a, ParseError>; .. }
impl fmt::Display for ParseErrors { /* "{first} (and N more)" */ }
impl std::error::Error for ParseErrors {}
impl TryFrom<Vec<ParseError>> for ParseErrors { type Error = EmptyErrorList; .. }

pub fn parse(source: &str, dialect: Dialect) -> Result<SyntaxNode, ParseErrors>;   // was Result<_, ParseError>
```

Callers that only want the first error call `.first()`. The existing tests that use `unwrap_err()` become `unwrap_err().first().clone()` or assert on the whole list.

**Migration:** keep temporary accessors for the old public fields (`message()`, `expected()`, `found()`) so `corpus_report` and the tests move in one commit. `corpus_report` groups failures by `std::mem::discriminant(kind)` and prints `code()`.

### Tests first (R11)

```rust
#[test]
fn unexpected_select_item_has_kind_and_exact_span() {
    let errs = parse("SELECT FROM t", STANDARD).unwrap_err();
    let e = errs.first();
    assert_eq!(e.kind(), &UnexpectedToken { found: FoundToken::Keyword(Keyword::From), expected: Expectation::SelectItem });
    assert_eq!(e.span(), range(7, 11));
}
#[test]
fn missing_token_is_zero_width_after_the_last_token_not_after_trivia() {
    let e = parse("SELECT x FROM   \n", STANDARD).unwrap_err().first().clone();
    assert_eq!(e.span(), range(13, 13));             // right after FROM, not at offset 17
}
#[test]
fn literal_contents_never_appear_in_messages() {
    let e = parse("SELECT 'secret@example.com' FROM", STANDARD).unwrap_err().first().clone();
    assert!(!format!("{e}").contains("secret"));
}
#[test]
fn unclosed_paren_points_at_both_places() {
    let e = parse("SELECT (1 + 2 FROM t", STANDARD).unwrap_err().first().clone();
    assert_eq!(e.related_spans().next().unwrap().0, range(7, 8));     // the `(`
}
#[test] fn every_variant_has_code_display_and_span_rule() { /* exhaustive `contract` helper from R11 */ }
#[test] fn error_types_are_send_sync_static() { /* const assertions from R13 */ }
```

**Done when:** `ParseError::lexical` and the public fields are gone; fields are private; `LexError` has `Display` and `Error`; `Diagnostic::code` is per-kind; `parse` returns `ParseErrors`; the exhaustive contract test exists; no literal text appears in any error message.

---

## W6. Event markers and the Pratt expression parser

> **Revised 4 December 2026 (see W9a-B):** the operator table is not a hard-coded `match`. Operators and precedence levels come from the dialect spec (standard SQL defines its levels there too), and `build()` turns them into binding powers. Any `infix_binding_power` function shown below is an illustration of what the spec compiles to.

**Problem:** `start`/`finish` is push-only, so a parser cannot wrap an already-emitted left operand in a `BinaryExpr`. Expression parsing is the next planned grammar and needs this.

**Markers (rust-analyzer style):**

```rust
struct Marker { pos: u32 }
struct CompletedMarker { pos: u32 }

fn start(&mut self) -> Marker {
    let pos = self.events.len() as u32;
    self.events.push(Event::Start { kind: SyntaxKind::Tombstone, forward_parent: None });
    Marker { pos }
}
impl Marker {
    fn complete(self, p: &mut Parser, kind: SyntaxKind) -> CompletedMarker {
        p.events[self.pos as usize] = Event::Start { kind, forward_parent: p.take_forward(self.pos) };
        p.events.push(Event::Finish);
        CompletedMarker { pos: self.pos }
    }
    fn abandon(self, p: &mut Parser) {
        if self.pos as usize == p.events.len() - 1 { p.events.pop(); }     // else leave the Tombstone, sink skips it
    }
}
impl CompletedMarker {
    /// New node that will become the PARENT of `self`.
    fn precede(self, p: &mut Parser) -> Marker {
        let new = p.start();
        if let Event::Start { forward_parent, .. } = &mut p.events[self.pos as usize] {
            *forward_parent = Some(new.pos - self.pos);
        }
        new
    }
}
```

Sink resolves forward parents before emitting (the standard technique):

```rust
Start { kind, forward_parent } => {
    let mut chain = vec![kind];
    let mut idx = i; let mut fp = forward_parent;
    while let Some(off) = fp {
        idx += off as usize;
        let Start { kind, forward_parent } = mem::replace(&mut events[idx], Start { kind: Tombstone, forward_parent: None }) else { unreachable!() };
        chain.push(kind); fp = forward_parent;
    }
    for k in chain.into_iter().rev().filter(|k| *k != Tombstone) { flush_trivia(); sink.start_node(k); }
}
```

**Pratt loop** (the table is in plan-precedence.md section 2.3; write it as a `match`, not a map):

```rust
fn expr(&mut self) -> Result<CompletedMarker> { self.expr_bp(0) }

fn expr_bp(&mut self, min_bp: u8) -> Result<CompletedMarker> {
    let mut lhs = self.prefix_or_atom()?;               // literal | name path | call | (expr) | (query) | unary
    loop {
        // postfix: `::type`, and call/index if the dialect enables them
        if self.at_op("::") { let m = lhs.precede(self); self.bump(); self.parse_type()?; lhs = m.complete(self, CastExpr); continue }

        let Some(op) = self.peek_infix() else { break };          // may look 2-3 tokens ahead via nth(): IS NOT NULL, NOT LIKE
        let (l_bp, r_bp) = infix_binding_power(&op);
        if l_bp < min_bp { break }

        let m = lhs.precede(self);
        self.bump_infix(&op);                                      // consumes 1..3 significant tokens
        match op {
            Infix::Between => { self.expr_bp(r_bp)?; self.expect_keyword(AND)?; self.expr_bp(r_bp)?; }
            Infix::In      => self.parse_in_rhs()?,                // "(" (query | expr_list) ")"
            Infix::IsNull{..} => {}                                // no rhs
            _              => { self.expr_bp(r_bp)?; }
        }
        lhs = m.complete(self, op.node_kind());                    // BinaryExpr | BetweenExpr | InExpr | IsNullExpr
    }
    Ok(lhs)
}

const fn infix_binding_power(op: &Infix) -> (u8, u8) {             // left-assoc: (n, n+1)
    match op { Or => (1, 2), And => (3, 4), Comparison(_) | Is..| In | Like | Between => (5, 6),
               Add | Sub | Concat => (7, 8), Mul | Div | Mod => (9, 10), .. }
}
const PREFIX_NOT_BP: u8 = 4;   // NOT binds tighter than AND, looser than comparison
const PREFIX_SIGN_BP: u8 = 11; // unary +/- tighter than * /
```

**Tests first** (exact snapshots, from plan-precedence.md): `a OR b AND c = 1 + 2 * 3` shows `OR(a, AND(b, =(c, +(1, *(2, 3)))))`; `1 - 2 - 3` is left-associative; `NOT a = b` is `NOT(=(a, b))`; `a BETWEEN 1 AND 2 AND c` keeps the second `AND` outside.

**Done when:** `expr_bp` replaces the single-token checks in `select.rs` (`is_name_or_literal`), and a marker round-trip test shows `precede` yields correct nesting and lossless text.

---

## W7. Grammar needed for validation

Goal: every construct that W14 must resolve is a distinct, typed CST node.

**New `SyntaxKind`s** (append, keep the macro-generated `kind_from_raw` from W12 in mind):

```
Name            -- a DEFINING occurrence: CTE name, relation alias, column alias, CTE column
NameRef         -- a USING occurrence: one segment of a path
Path            -- NameRef ('.' NameRef)*      (1 to 4 segments)
ColumnRef       -- Path in expression position
TableRef        -- Path in FROM position, plus optional alias
QualifiedStar   -- Path '.' '*'
Alias           -- ['AS'] Name [ '(' Name, ... ')' ]
CteColumnList   -- '(' Name (',' Name)* ')'
JoinClause, JoinCondition(On/Using), WhereClause, GroupByClause, HavingClause, OrderByClause, LimitClause
BinaryExpr, PrefixExpr, CastExpr, CallExpr, ArgList, ParenExpr, Literal, SubqueryExpr, BetweenExpr, InExpr, IsNullExpr
```

**Grammar sketch (EBNF-ish, to replace the one in completed.md when implemented):**

```
select_core   = "SELECT" [ "DISTINCT" | "ALL" ] select_item { "," select_item }
                [ from ] [ where ] [ group_by ] [ having ] [ qualify ] [ order_by ] [ limit ]
select_item   = expr [ alias ] | [ path "." ] "*"
from          = "FROM" table_ref { "," table_ref | join }
table_ref     = ( path | "(" query ")" | stage_ref ) [ alias ]
join          = [ join_kind ] "JOIN" table_ref ( "ON" expr | "USING" "(" name_list ")" )
cte           = name [ cte_columns ] "AS" "(" query ")"
```

**Pseudo-code for the pieces that differ from today:**

```rust
fn parse_path(&mut self, pos: NamePosition) -> Result<CompletedMarker> {
    let m = self.start();
    self.parse_name_ref(pos)?;                                  // NameRef { Identifier }
    while self.at_kind(Dot) && self.nth_is_name(1) {            // lookahead keeps `t.*` out of the path
        self.bump();                                            // '.'
        self.parse_name_ref(pos)?;
    }
    Ok(m.complete(self, Path))
}

fn parse_select_item(&mut self) -> Result<()> {
    let m = self.start();
    if self.at_kind(Star) { self.bump_as(Star); /* SELECT * */ }
    else if self.at_qualified_star() { self.parse_path(Column)?; self.bump(); self.bump(); /* QualifiedStar */ }
    else { self.expr()?; self.opt_alias()?; }
    m.complete(self, SelectItem); Ok(())
}

fn opt_alias(&mut self) -> Result<()> {
    let has_as = self.at_keyword(AS);
    if has_as || self.at_name(Alias) && !self.at_clause_keyword() {      // bare alias: `SELECT a b`
        let m = self.start();
        if has_as { self.bump_as(Keyword) }
        self.parse_name(Alias)?;                                          // Name (definition)
        m.complete(self, Alias);
    }
    Ok(())
}
```

Each grammar slice lands with exact CST snapshots and span assertions, as plan.md already requires. Land in this order, because each unlocks a validation: (1) `Path`, `NameRef`, `Name`, aliases; (2) expressions (W6); (3) `FROM` with qualified names and aliases; (4) `JOIN`; (5) `WHERE`/`GROUP BY`/`HAVING`/`ORDER BY`/`LIMIT`; (6) CTE column list, `MATERIALIZED`; (7) `CREATE TABLE`/`VIEW ... AS` (W8).

**Done when:** `SELECT t.a AS x, f(b) + 1 FROM s.t AS t JOIN u ON t.id = u.id WHERE t.a > 1` parses with correct nodes, `NameRef` vs `Name` placement, and lossless text.

---

## W8. Statements, multi-statement roots, and recovery

### W8a. Root is a list of statements

**Problem:** `Parser::parse` calls `parse_query_statement` once and then requires end of input. A file with two statements fails with "expected end of input".

```rust
fn parse_root(&mut self) {
    let m = self.start();
    while self.peek().is_some() {
        if self.at_kind(Semicolon) { self.bump(); continue }          // empty statement
        self.guard(STATEMENT_STOP, |p| p.parse_statement());          // see W8b
        if !self.at_kind(Semicolon) && self.peek().is_some() {
            self.error_here(Expectation::OneOf(&[Expectation::Token(";"), Expectation::EndOfInput]));
            self.recover_to(STATEMENT_STOP);
        }
    }
    m.complete(self, Root);
}

fn parse_statement(&mut self) -> Result<()> {
    if self.at_kind(LParen) { return self.parse_query_statement() }       // parenthesized query
    match self.peek_keyword() {
        Some(SELECT | WITH) => self.parse_query_statement(),
        Some(CREATE)        => self.parse_create(),   // TABLE | VIEW ... AS query  (W14 needs definitions)
        _ => Err(self.unexpected(Expectation::Statement)),
    }
}
```

`parse_query_statement` keeps the optional trailing semicolon inside `QueryStatement` only for the existing tests; switch it so the semicolon belongs to the statement list, and regenerate snapshots.

### W8b. Recovery with synchronisation points

**Problem:** after the first error, `consume_remaining_as_error` swallows the rest of the input into one `Error` node, so one typo hides every later error and disables editor features for the rest of the file.

Keep `Result`-based control flow (cheaper than rewriting every function), and add a guard that converts an `Err` into diagnostics plus a bounded skip:

```rust
struct Parser { ..., open_depth: u32 }       // start() += 1, complete()/finish() -= 1

fn guard(&mut self, stop: TokenSet, f: impl FnOnce(&mut Self) -> Result<()>) {
    let depth = self.open_depth;
    let before = self.pos;
    if let Err(e) = f(self) {
        self.errors.push(e);
        while self.open_depth > depth { self.finish_unwinding(); }    // close nodes left open by `?`
        self.recover_to(stop);
    }
    debug_assert!(self.pos > before || self.peek().is_none() || /* error was zero-width at a stop token */ true);
}

fn recover_to(&mut self, stop: TokenSet) {
    let m = self.start();                                  // Error node holds the skipped tokens
    let mut parens = 0u32;
    while let Some(t) = self.peek() {
        match t.kind() { LParen => parens += 1, RParen if parens > 0 => parens -= 1, _ => {} }
        if parens == 0 && stop.contains(&t, self) { break }   // do not sync on tokens owned by a nested query
        self.bump_as(SyntaxKind::Error);
    }
    m.complete(self, Error);
}
```

Stop sets:

```
STATEMENT_STOP  = { ';' }                                         (EOF always stops)
SELECT_LIST_STOP = STATEMENT_STOP ∪ { FROM, WHERE, GROUP, HAVING, QUALIFY, ORDER, LIMIT, UNION, INTERSECT, EXCEPT, ')' }
CLAUSE_STOP     = SELECT_LIST_STOP \ {...} ∪ next clause keywords after the failed one
LIST_ITEM_STOP  = { ',' } ∪ enclosing list's terminators
```

Use inside constructs where the next token is a reliable anchor:

```rust
fn parse_list(&mut self) {                      // select list
    loop {
        self.guard(SELECT_LIST_STOP ∪ {Comma}, |p| p.parse_select_item());
        if !self.eat(Comma) { break }
    }
}
fn parse_select_core(&mut self) {
    ...
    for clause in CLAUSES_IN_ORDER {            // WHERE, GROUP BY, ... : out-of-order is an error, not a crash
        if self.at_keyword(clause.kw) { self.guard(CLAUSE_STOP, |p| clause.parse(p)); }
    }
}
```

Missing-token errors are zero-width and consume nothing:

```rust
fn expect_or_missing(&mut self, kind: SyntaxKind, what: Expectation) {
    if !self.eat(kind) {
        // zero-width at the end of the LAST SIGNIFICANT token (R8), never after trailing trivia
        self.errors.push(ParseError::unexpected_eof_or_token(self.prev_significant(), self.peek(), what));
    }                                                                                       // e.g. missing ')'
// For a missing closer, prefer ParseError::unclosed(open_token, Delimiter::Paren, self.prev_significant())
// so the diagnostic labels both the opening `(` and the place the `)` belonged.
}
```

**Tests first (exact spans and reconstructed text):**

```
"SELECT a,, b FROM t;"                 -> 1 error at the second ',', CST still has FromClause
"SELECT 1; SELECT FROM t; SELECT 2;"   -> 1 error, 3 QueryStatement nodes, statements 1 and 3 intact
"SELECT (1 + FROM t"                   -> errors for missing expr and ')', FromClause still parsed
"SELECT x FROM t WHERE"                -> 1 error (UnexpectedEof expected an expression), tree intact
```

Termination argument to put in a doc comment: every loop either consumes a token or exits; `recover_to` consumes at least one token unless the current token is already a stop token, and callers must not call it again without progress (debug assertion).

**Done when:** `consume_remaining_as_error` is deleted, and the four inputs above give independent diagnostics.

---

## W9. Dialect as data

**Problem:** `Dialect` is `Copy` with two `&'static [&'static str]` slices. A project config cannot construct one, and it cannot express lexical policy, keyword classes or name-folding rules.

```rust
// chronicle-parser (or a new small crate chronicle-dialect if the lexer needs it, see W10)
#[derive(Clone, Copy)]
pub struct Dialect(&'static DialectConfig);        // Copy preserved; runtime configs use `DialectConfig::leak`

pub struct DialectConfig {
    pub name: &'static str,
    pub lexical: LexicalConfig,
    pub keywords: KeywordConfig,
    pub names: NamePolicy,
    pub grammar: GrammarFlags,                    // qualify_clause, lateral_join, array_subscripts, ...
}
pub struct KeywordConfig {
    pub extra_reserved: &'static [&'static str],
    pub extra_non_reserved: &'static [&'static str],
    pub unreserved_from_standard: &'static [&'static str],   // standard-reserved words this dialect allows as names
    pub contextual: &'static [(&'static str, ClausePosition)],
}
pub struct NamePolicy {
    pub unquoted_fold: Fold,                      // Upper (standard), Lower (Postgres), None (preserve)
    pub quoted_case_sensitive: bool,
    pub table_names_case_sensitive: bool,         // BigQuery: tables yes, columns no
    pub column_names_case_sensitive: bool,
}
impl DialectConfig { pub fn leak(self) -> Dialect { Dialect(Box::leak(Box::new(self))) } }
impl Dialect {
    pub const STANDARD: Dialect = Dialect(&STANDARD_CONFIG);
    pub const SNOWFLAKE_POC: Dialect = Dialect(&SNOWFLAKE_POC_CONFIG);
    pub fn normalize(&self, spelling: &str, quoted: bool, kind: NameKind) -> NormalizedName;   // used by W14
}
```

Normalisation is where identifier folding lives. The CST keeps the original spelling (`SELECT Foo` stays `Foo`); semantic code calls `dialect.normalize(...)` to compare names.

**Test first:** `normalize("Foo", false, Column)` is `FOO` under STANDARD and `foo` under a Postgres-like config; `normalize("Foo", true, Column)` is `Foo` in both.

**Std traits (R6):** one parsing path for the CLI flag and the config file, with an error that tells the user what is valid.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownDialect { pub name: String, pub known: &'static [&'static str] }
impl fmt::Display for UnknownDialect { /* "unknown dialect `x`; expected one of: standard, snowflake-poc" */ }
impl std::error::Error for UnknownDialect {}
impl std::str::FromStr for Dialect {
    type Err = UnknownDialect;
    fn from_str(s: &str) -> Result<Self, UnknownDialect> { DIALECTS.iter().find(|(n, _)| n.eq_ignore_ascii_case(s)).map(|(_, d)| *d).ok_or(..) }
}
impl fmt::Display for Dialect { /* config.name */ }
impl Default for Dialect { fn default() -> Self { Dialect::STANDARD } }
// clap: `#[arg(long, default_value_t = Dialect::default())] dialect: Dialect` via value_parser = FromStr; the ValueEnum wrapper in main.rs is deleted.
```

**Done when:** the CLI builds a `Dialect` from `--dialect` and from a config file entry through the same `FromStr`, and the unknown-name error lists the valid names.

---

## W9a. Dialects authored outside Chronicle

**Requirement (4 December 2026):** Chronicle must be usable by people who are not us, in two ways, and the plan serves both.

1. **Dialect authors** write the SQL of a database or product that is not in this repository, without forking or editing Chronicle and without a heavy effort.
2. **Engine implementers** rewrite or build a database engine, possibly in another language (for example SQLite reimplemented in Rust, or an engine written in Go or Zig). They should not have to write SQL text parsing again. They take Chronicle's tree for their dialect and execute it.

The first draft of this section assumed in-repo dialects with a closed list of `Feature` flags and, in an example, a Postgres-based vendor that was never part of the requirement; the engine-implementer case was not covered at all. Both are addressed below.

### Two audiences, different needs

| | Dialect author | Engine implementer |
|---|---|---|
| Wants | to describe differences from a base dialect cheaply | the **complete, exact** SQL of one engine as a tree they can execute, plus errors they can show |
| Interface | `chronicle-dialect` crate (builder, TOML, `Extension`) | the **tree and error contract**: typed AST (W12), stable error codes (W5), spans |
| Language | Rust (tiers 1 and 2 also from a data file) | any: Rust directly, others through a serialised tree |
| Measure of success | a new dialect in tens of lines | accept/reject parity with the reference engine on a corpus |

An engine implementer is usually also the dialect author for that engine, so they meet both columns.

**What the engine implementer case adds beyond dialect authoring:**

1. **The product is the tree, so it must be a contract.** `SyntaxKind` numbers are per dialect (open kinds below), so a serialised tree must name kinds, not number them. A serialised form (JSON first) lists nodes with `{ kind: "SelectStatement", span, children }` and tokens with `{ kind: "Keyword", text, span }`, carries `api_version` and `dialect` name, and round-trips to the source text. The typed AST (W12) is the in-process contract for Rust consumers; the serialised tree is the contract for everyone else. Both are versioned.
2. **Completeness, not a subset.** An engine needs every statement of its dialect (DDL, DML, transactions, `PRAGMA`-style commands, triggers, `EXPLAIN` forms). W7 and W8 are therefore the critical path for this audience, and "accepts a query subset" is not enough for them. The dialect crate for an engine states which statements it covers and rejects the rest with an error that says so.
3. **Parity with the reference engine.** Correctness for this audience means "accepts and rejects what the engine accepts and rejects". `chronicle-dialect-testing` gets a differential mode: a corpus of statements, each labelled accept/reject by the reference engine, run in development only. This is the existing plan.md rule that reference engines are optional test oracles and never a runtime dependency; this section makes it a harness feature, so an engine implementer can run it against their own engine.
4. **Errors they can map.** Each engine has its own error text. W5's stable `ErrorCode` plus the exact span lets them print their own message, and the machine-readable form (W13, W15) is part of the same serialisation.
5. **Access (decided 4 December 2026):** the **Rust crate** is the interface for library and application authors, so the typed AST (W12) and `chronicle-dialect` are the stable surface and carry semver. The **CLI with JSON output** (`chronicle parse --format json`, W15) is for people testing the tool and for scripts; it is a convenience, not an ABI. A C ABI and a WebAssembly build are **out of scope** unless a concrete user appears, because each is a stable-ABI commitment.
6. **Syntax only; semantics are theirs.** Chronicle gives the tree and, with W14, optional name resolution. It does not execute, plan or type-check against an engine's rules; an engine implementer is free to ignore W14 and walk the tree.


**Problems found (by reading and by test):**

1. `SELECT qualify FROM t` is rejected under `STANDARD`, although `QUALIFY` is not a keyword there: `is_clause_reserved` (`parser.rs`) is a hardcoded, dialect-independent list. A dialect cannot un-reserve words.
2. The grammar learns about a dialect only as "is this word a keyword?". The `QUALIFY` clause parses only because `at_keyword("QUALIFY")` happens to be true. A grammar difference is implicit and cannot be written down.
3. `SyntaxKind` is a closed `#[repr(u16)]` enum and `Sql::kind_from_raw` panics on an unknown value. An external dialect cannot create a node kind (`PragmaStatement`, `OnConflictClause`), and a `SyntaxKind` from a newer or other dialect is a panic, which breaks R4.
4. `Parser` and every production are `pub(crate)`. There is no public surface a dialect crate could write a production against.
5. `Dialect` is `Copy` with `&'static` slices, so it cannot be built at run time.

**Principle:** a dialect is **data plus optional extensions**, defined entirely against a small, stable, public crate. The core grammar uses the same API an extension does (we dogfood it), so the API cannot be too weak for real use. Dialects differ in three ways, each with its own tier:

| Tier | What varies | Author writes | Needs Rust? |
|---|---|---|---|
| 1. Lexical + words (W10, W4) | quoting, escapes, string prefixes, operators, parameter forms, reserved / non-reserved / un-reserved words, name folding | builder calls or a TOML table | no |
| 2. Declarative grammar | an extra clause, an extra statement, a table option, a select-item modifier | a small grammar expression (below) | no |
| 3. Procedural grammar | forms the declarative language cannot say (`INSERT OR REPLACE ... ON CONFLICT`, custom expression syntax) | a Rust `Extension` impl | yes |

Most dialects need only tiers 1 and 2. Tier 3 is the escape hatch, not the default.

### Crate layout (dependency direction)

```text
chronicle-syntax   SyntaxKind (open), Rowan Language
chronicle-lexer    LexicalConfig, Scanner/Lexer            -> syntax
chronicle-dialect  Dialect, DialectBuilder, KeywordClass,  -> lexer, syntax
                   Extension, Seam, ParserApi, KindRegistry, API_VERSION      <- external dialect crates depend on THIS
chronicle-parser   implements ParserApi; core grammar       -> dialect
chronicle          facade, CLI                              -> parser
chronicle-dialect-testing (dev-dep)  conformance harness for dialect authors
```

An external crate such as `chronicle-dialect-sqlite` depends on `chronicle-dialect` only, never on parser internals. `chronicle-parser` depends on `chronicle-dialect`, not the reverse, so there is no cycle: the `Extension` trait takes a `&mut dyn ParserApi` that the parser implements.

### 1. Open syntax kinds

```rust
// chronicle-syntax
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SyntaxKind(pub u16);                      // was a closed enum
impl SyntaxKind {
    pub const ROOT: Self = Self(0);
    pub const QUERY_STATEMENT: Self = Self(1);
    /* ... one const per core kind, in 0..CORE_END ... */
    pub const CORE_END: u16 = 1024;                  // dialect kinds are allocated at or above this
    pub const fn is_core(self) -> bool { self.0 < Self::CORE_END }
}
impl Language for Sql {
    type Kind = SyntaxKind;
    fn kind_from_raw(raw: RowanSyntaxKind) -> SyntaxKind { SyntaxKind(raw.0) }      // total: no panic (fixes the R4 break)
    fn kind_to_raw(kind: SyntaxKind) -> RowanSyntaxKind { RowanSyntaxKind(kind.0) }
}

// chronicle-dialect: an extension declares its kinds by name; the registry assigns numbers
let pragma = registry.node("PragmaStatement");       // SyntaxKind(1024 + n), stable for this Dialect
```

`Debug`/`Display` for a kind looks the name up in the active `Dialect`'s registry (`dialect.kind_name(kind)`); core kinds print as before. Two dialects may assign different numbers to different names, so a tree is only meaningful with the `Dialect` that produced it, and `Parse` (W11) carries the `Dialect`. Typed AST (W12) matches kinds with `cast`, so losing enum exhaustiveness costs nothing there. Rowan's raw kind is already `u16`, so this is the natural shape (rust-analyzer does the same).

### 2. Words and lexical data (tier 1)

```rust
let acme = Dialect::builder("acme")
    .extends(Dialect::standard())                  // or any other Dialect value, including one from another crate
    .reserve(["QUALIFY"])                          // extra reserved word
    .non_reserved(["SAMPLE"])                      // keyword, still usable as a name
    .unreserve(["USER", "VALUE"])                  // standard-reserved words this dialect allows as names
    .operators(["::", "->", "->>"])
    .string_prefixes(["E", "N", "X"])
    .parameters(Parameters { colon_name: true, qmark: true, dollar_num: true, .. })
    .quoting(Quoting { backtick: true, brackets: Brackets::Subscript, .. })
    .fold_unquoted(Fold::Lower)
    .build()?;                                     // Result<Dialect, DialectError>
```

`KeywordClass` (W4) comes from one hash lookup in a table built once in `build()`: `Reserved | NonReserved | Contextual(Seam) | NotAKeyword`. `is_clause_reserved` is deleted; reserved-ness is per dialect, so `STANDARD` accepts `qualify` as a name.

### 3. Grammar seams and declarative extensions (tier 2)

The grammar exposes a closed, documented, `#[non_exhaustive]` list of **seams**, the places where a dialect may add syntax. New seams are added over time (additive, semver-minor).

```rust
#[non_exhaustive]
pub enum Seam {
    Statement,          // a statement that starts with a word the core does not know: PRAGMA, VACUUM, ATTACH
    SelectClause,       // after the core SELECT body: QUALIFY, LIMIT BY, WINDOW
    SelectItemModifier, // after `*` or an expression: EXCLUDE (...), REPLACE (...)
    TableFactor,        // in FROM: @stage, UNNEST(..), TABLE(..)
    TableOption,        // after CREATE TABLE (...): WITHOUT ROWID, STRICT
    InsertVerb,         // INSERT OR REPLACE
    Expression,         // a new prefix or infix form (see below)
    DataType,
}
```

Tier 2 is a tiny grammar over **core nonterminals**, interpreted by one engine in `chronicle-parser`:

```rust
use chronicle_dialect::grammar::*;                 // seq, opt, kw, one_of, list, paren, expr, name, literal

builder
    // QUALIFY <expr>
    .clause(Seam::SelectClause, "QualifyClause", seq([kw("QUALIFY"), expr()]))
    // PRAGMA [schema.]name [= value | (value)]
    .statement("PragmaStatement", seq([
        kw("PRAGMA"), qualified_name(),
        opt(one_of([ seq([sym("="), literal()]), paren(literal()) ])),
    ]))
    // SQLite table options:  ... ) WITHOUT ROWID, STRICT
    .clause(Seam::TableOption, "TableOptions", list(one_of([ seq([kw("WITHOUT"), kw("ROWID")]), kw("STRICT") ]), sep(",")))
```

The interpreter guarantees what a hand-written extension cannot: it **always consumes at least one token** per accepted form, never loops, produces error messages of the form "expected `ROWID`", reports spans exactly, and wraps the result in the named node. `build()` checks that the first token of each form is a keyword the dialect reserved or marked contextual (so `at` is a one-token lookahead), and that two forms at the same seam do not start with the same word.

The same data in TOML, for a project that cannot write Rust:

```toml
[dialect.acme]
extends = "standard"
reserve = ["QUALIFY"]
unreserve = ["USER"]
[[dialect.acme.clause]]
seam = "select-clause"
node = "QualifyClause"
grammar = 'QUALIFY expr'
[[dialect.acme.statement]]
node = "PragmaStatement"
grammar = 'PRAGMA qualified_name [ "=" literal | "(" literal ")" ]'
```

### 4. Procedural extensions (tier 3)

```rust
pub trait Extension: Send + Sync {
    /// The seams this extension handles, so the parser only calls it where it can matter.
    fn seams(&self) -> &'static [Seam];
    /// One-token-ish lookahead, no consumption: "is the next thing mine?"
    fn at(&self, seam: Seam, p: &dyn ParserView) -> bool;
    /// Parse it. If `at` returned true this MUST consume at least one token.
    fn parse(&self, seam: Seam, p: &mut dyn ParserApi) -> Result<(), ParseError>;
}

/// What an extension may do: the stable, public parser surface. Core grammar is written against the same thing.
pub trait ParserApi: ParserView {
    fn bump(&mut self); fn bump_as(&mut self, kind: SyntaxKind);
    fn start(&mut self) -> Marker;                            // W6: marker.complete(p, kind) / marker.abandon(p)
    fn expect_keyword(&mut self, kw: &str) -> Result<(), ParseError>;
    fn expect(&mut self, what: Expected) -> Result<(), ParseError>;
    fn error(&self, expected: Expected) -> ParseError;
    // compose with the core grammar instead of reimplementing it:
    fn expr(&mut self) -> Result<(), ParseError>;
    fn name(&mut self) -> Result<(), ParseError>;
    fn query(&mut self) -> Result<(), ParseError>;
    fn table_reference(&mut self) -> Result<(), ParseError>;
}
pub trait ParserView { fn nth(&self, n: usize) -> Option<TokenView>; fn at_keyword(&self, kw: &str) -> bool; fn dialect(&self) -> &Dialect; }
```

Safety against third-party code (a parser must stay total on caller input, R4): the engine calls `parse` only after `at` returned true; it checks afterwards that the position advanced and that events are balanced, and on violation records an internal-error diagnostic and consumes the offending token into an `Error` node, so a buggy extension cannot hang the parser. A panic in an extension is not caught by default (unwinding across an LSP request is the host's decision); `ParseOptions::catch_extension_panics` turns it into the same diagnostic. Document: extensions must not panic.

Extensions compose: `builder.extension(Arc<dyn Extension>)` may be called many times. Two extensions that claim the same `(Seam, leading word)` make `build()` return `DialectError::Conflict { seam, word, a, b }`.

### 5. Building on another dialect

`extends` takes a `Dialect` value, so a dialect can start from any published base instead of STANDARD, including a dialect for the same engine family. For example an engine that reimplements SQLite and adds its own statements:

```rust
// a hypothetical crate for an engine that reimplements SQLite and adds one command
pub fn dialect() -> Result<Dialect, DialectError> {
    Dialect::builder("my-engine")
        .extends(chronicle_dialect_sqlite::dialect()?)       // all of SQLite's lexing, words and grammar
        .non_reserved(["VECTOR"])
        .statement("VacuumInto", seq([kw("VACUUM"), kw("INTO"), literal()]))
        .build()
}
```

Later `extends` layers win over earlier ones; `unreserve` beats `reserve` only within one layer; conflicts across extensions are reported, never silently resolved.

### 6. Author workflow and verification

A dialect crate is: one `dialect()` function, optional `Extension` impls, a test file. `chronicle-dialect-testing` provides the harness and the invariants every dialect must keep:

```rust
dialect_cases!(sqlite, sqlite::dialect(), [
    ("PRAGMA foreign_keys = ON",                Accepts),
    ("PRAGMA main.user_version",                Accepts),
    ("SELECT 1 WITHOUT ROWID",                  Rejects { expected: "end of input" }),
    ("INSERT OR REPLACE INTO t VALUES (1)",     Accepts),
    ("SELECT x'4142', ?1, :name, @n, $v",       Lexes(&[Number|String, Param, Param, Param, Param])),
    ("SELECT user FROM t",                      Accepts),                  // un-reserved here
]);
// plus, for free on every dialect: the W2 generator (lossless, ordered, progress, spans in bounds, balanced events),
// and "every extension form consumes at least one token".
```

`Dialect::API_VERSION` (an integer in `chronicle-dialect`) is stored in every built `Dialect`, and the facade refuses a dialect built against an incompatible major version with a clear error.

### 7. What this does not do (stated plainly)

- **Rust dialects are linked at build time.** `chronicle` the CLI cannot load an arbitrary Rust crate at run time. A user either builds a small `main` that registers their dialect (`DialectRegistry::new().with(sqlite::dialect())`; the facade exposes a `run(registry)` for this) or restricts themselves to tiers 1 and 2, which load from TOML at run time. A WebAssembly plugin tier is possible later and is out of scope.
- **Semantics of extension nodes are opaque to W14.** Name resolution treats an unknown extension node as a leaf. If a dialect's syntax introduces tables or columns (for example a custom `TABLE(...)` factor), the extension also implements `fn references(&self, node: &SyntaxNode) -> Vec<Reference>` (added with W14, default empty). Until then such SQL parses and round-trips but is not validated.
- **No new tokens from extensions.** Lexical forms are tier 1 data (W10). If a dialect needs a token form the scanner cannot express, that is a request for a new `LexicalConfig` option, not a plug-in point, because the scanner must stay a total function over bytes.

### 8. Order of work

1. **Done (4 December 2026):** `SyntaxKind` is an open `u16` newtype (`kind_from_raw` is total, so the old panic is gone). Core kinds are associated constants spelled like the old enum variants (`SyntaxKind::Root`), so no call site changed, at the cost of CamelCase constants under a scoped `allow(non_upper_case_globals)`. Dialect kinds start at `CORE_END = 1024`; `from_raw`, `raw` and `is_core` are public. `Debug` prints core names and `Ext(n)` otherwise. **Still to do in W9a:** the per-dialect `KindRegistry` that allocates numbers and names, and `Dialect::kind_name`.
2. **With W4:** `KeywordClass` and the word table; delete `is_clause_reserved`. Failing test first: `SELECT qualify FROM t` accepted under STANDARD, rejected under SNOWFLAKE_POC.
3. **W9a core:** create `chronicle-dialect` (Dialect, builder, `build() -> Result`, `Extension`, `Seam`, `ParserApi`, `KindRegistry`); make `Parser`'s public methods the `ParserApi`; reimplement `QUALIFY` and `@stage` in `SNOWFLAKE_POC` as a tier-2 declarative clause and a table-factor form. This is the proof that the API is enough: the in-repo dialect has no privileged access.
4. **With W10:** the lexical builder options; delete `additional_punctuation`.
5. **With W15 (for testers and scripts):** `chronicle parse --format json` emitting the versioned, kind-named tree and diagnostics; schema documented and covered by a round-trip test (the JSON text of tokens concatenates back to the source).
6. **Then:** the declarative grammar engine and its TOML form, `chronicle-dialect-testing`, the differential mode of the harness, and a worked example crate `examples/dialect-sqlite` (PRAGMA, `x'..'` blobs, `?NNN`/`:name`/`@name`/`$name` parameters, `WITHOUT ROWID`, `INSERT OR REPLACE`) kept in the repository as the template authors copy.

**Done when:** `chronicle parse --format json` output (built-in dialect) read by a non-Rust program (a short script is enough) reproduces the source text from the token list, and `examples/dialect-sqlite` lives outside the `chronicle-parser` crate, depends only on `chronicle-dialect`, parses SQLite's `PRAGMA`, `INSERT OR REPLACE` and `WITHOUT ROWID` tables with exact spans, passes the conformance harness, and adds a reserved word, an un-reserved word, an operator and a new statement in fewer than 40 lines; `SELECT qualify FROM t` is accepted under STANDARD; no `is_clause_reserved`-style list remains in the parser; and `kind_from_raw` cannot panic.

---

## W10. Lexer dialect capabilities

Resolves the open plan.md items "decide whether quote styles and escapes are scanner config" and "remove the punctuation-plus-word assumption".

**Decision:** the scanner takes a `LexicalConfig`. It is data (which forms exist), not parser policy (what they mean). The shared scanner stays reusable and keeps no grammar knowledge.

```rust
pub struct LexicalConfig {
    pub identifier_quotes: Vec<IdentifierQuote>,  // DoubleQuote | Backtick | Bracket, in order of preference (standard: DoubleQuote)
    pub subscripts: bool,                         // `[` and `]` are punctuation (standard: true); independent of Bracket quoting
    pub backtick_identifiers: bool,               // MySQL, BigQuery, Hive
    pub double_quote_identifiers: bool,
    pub backslash_escapes_in_strings: bool,
    pub nested_block_comments: bool,              // Postgres
    pub string_prefixes: &'static [&'static str], // "E", "N", "X", "B", "U&", "R" ...
    pub dollar_quoting: bool,
    pub parameters: ParameterStyles,              // $1, :name, ?, @name, %s
    pub extra_operators: &'static [&'static str],
}
```

```rust
// Scanner::new(source, &LexicalConfig)

// 1. brackets
b'[' => match cfg.brackets {
    QuotedIdentifier => scan_quoted_candidate(cursor),
    Subscript | Off  => { cursor.advance_by(1); (RawKind::LBracket, None) }     // new RawKind/TokenKind LBracket, RBracket
}

// 2. string prefixes: decided in scan_word_candidate
fn scan_word_candidate(cursor, cfg) {
    eat word chars;
    if cfg.string_prefixes.iter().any(|p| word.eq_ignore_ascii_case(p)) && cursor.peek() == Some(b'\'') {
        scan_quoted_body(cursor, cfg);     // extend the same candidate; classify as String
    }
}

// 3. backslash escapes
fn scan_quoted_body(cursor, cfg, closing) {
    while let Some(b) = cursor.peek() {
        if cfg.backslash_escapes_in_strings && b == b'\\' { cursor.advance_by(1 + next_char_len); continue }
        ... existing doubled-closer logic ...
    }
}

// 4. nested block comments
fn scan_block_comment(cursor, cfg) {
    let mut depth = 1;
    while depth > 0 && !cursor.is_eof() {
        if cursor.starts_with("/*") && cfg.nested_block_comments { depth += 1; advance(2) }
        else if cursor.starts_with("*/") { depth -= 1; advance(2) }
        else { advance(char_len) }
    }
    error = (depth > 0).then_some(UnterminatedBlockComment)
}

// 5. operators: build once, longest-first, so the first match is the longest
fn operator_table(cfg) -> Vec<&'static str> { let mut v = BASE_OPS ++ cfg.extra_operators; v.sort_by_key(|o| Reverse(o.len())); v }
// base additions to the standard set: "<<", ">>", "&", "|", "~", "!", "->", "->>", "=>", ":=", "#", "&&", "@>", "<@"
// (only those a given dialect enables are added to extra_operators, not all to BASE)

// 6. parameters: new TokenKind::Parameter
b'$' if cfg.parameters.dollar_num && next_is_digit  => scan "$" digits
b':' if cfg.parameters.colon_name && next_is_word_start && !prev_is_colon => scan ":" word    // not `::`
b'?' if cfg.parameters.qmark => single "?"

// 7. unicode whitespace
fn scan_whitespace(cursor) { cursor.eat_while_char(char::is_whitespace); }     // was ASCII-only
```

Candidate classification must receive the same config for items 1-3 (`is_closed_*`, prefix strings → `String`).

The `LexerSource` "punctuation prefix plus word" glue (`@stage`) becomes a `Parameter` or `StageReference` token form declared in config, not an adapter special case. Remove `additional_punctuation`.

### 8. Numeric literals: leading-dot, trailing-dot and exponent forms (decided)

**Decision:** support `.1`, `5.`, `.5E3` and `5.E3`. Example: `` SELECT .1 AS `column_` `` must lex `.1` as one `Number`.

**Authority (checked 4 December 2026 against the SQL:1999 and SQL:2016 foundation grammars in the public `JakeWheat/sql-overview` repository):**

```
<exact numeric literal>       ::= <unsigned integer> [ <period> [ <unsigned integer> ] ]
                                | <period> <unsigned integer>
<approximate numeric literal> ::= <mantissa> E <exponent>
<mantissa>                    ::= <exact numeric literal>
<exponent>                    ::= <signed integer>
```

So a literal may start with a period (`.5`), end with one (`5.`), and either form may take an exponent. The exponent letter is case-insensitive in practice, and Chronicle already accepts `e` and `E`. This is the grammar for the **standard baseline**. Whether a given vendor diverges is a W10 dialect question, but `.5` and `5.` are accepted by the common warehouses, so no dialect flag is needed for the plain forms. (Vendor behaviour is from general knowledge and should be confirmed per dialect when its configuration is added.)

**Today:** the scanner starts a numeric candidate only on a digit (`b'0'..=b'9'`), and requires a digit after the decimal point, so `.1` lexes as `Dot` then `Number(1)` and `5.` as `Number(5)` then `Dot`. The leading-dot branch in `is_number` (`lexer/src/lib.rs:295`) is therefore unreachable. This item makes it live instead of deleting it (W19 A8).

**The one real ambiguity, and the rule:** a `.` followed by a digit can mean a number (`.5`) or qualification (`t.5`, `a.1.2`). Rule:

> A `.` immediately followed by an ASCII digit starts a number **unless** the byte immediately before the `.` ends something that can be qualified: an identifier character, a closing quote (`"`, `` ` ``, `]`), `)`, or a digit. Otherwise it is a `Dot` token.

This keeps the existing test `malformed_number_does_not_swallow_multiple_dots` (`1.2.3` is `Number(1.2)`, `Dot`, `Number(3)`) passing, because the byte before the second `.` is a digit. It also gives better diagnostics than lexing greedily: `SELECT t.5` becomes `Word Dot Number`, and the parser can say "expected a name after `.`" pointing at `5`, rather than "unexpected number `.5`". Whitespace breaks adjacency, so `SELECT a .5` lexes `.5` as a number (a parse error later, as in other engines).

```rust
// scanner.rs dispatch: add before the generic punctuation arm
b'.' if next_is_ascii_digit(cursor) && !dot_continues_a_qualified_name(cursor) => scan_number_candidate(cursor),
b'0'..=b'9'                                                                   => scan_number_candidate(cursor),

fn dot_continues_a_qualified_name(cursor: &Cursor<'_>) -> bool {
    // one byte of look-behind, purely lexical; Cursor gains `prev_byte()` (a few lines, stays small)
    cursor.prev_byte().is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
        || matches!(b, b'"' | b'`' | b']' | b')') || b >= 0x80)
}

fn scan_number_candidate(cursor: &mut Cursor<'_>) -> (RawKind, Option<LexErrorKind>) {
    cursor.eat_while(|b| b.is_ascii_digit());                        // integer part; empty when starting at '.'
    if cursor.peek() == Some(b'.') && !cursor.second_is_dot() {      // fraction, including the trailing-dot form `5.`
        cursor.advance_by(1);
        cursor.eat_while(|b| b.is_ascii_digit());                    // zero or more digits
    }
    // exponent and malformed-suffix handling stay exactly as today: keep `1eg3`, `12abc`, `1e+` attached
    // so the lexer can classify the whole candidate and report it as a malformed number
    while let Some(ch) = cursor.remaining().chars().next() {
        if ch.is_alphanumeric() || ch == '_' || ch == '$' {
            cursor.advance_by(ch.len_utf8());
            if matches!(ch, 'e' | 'E') && matches!(cursor.peek(), Some(b'+' | b'-')) { cursor.advance_by(1); }
        } else { break }
    }
    (RawKind::Candidate, None)
}
```

`is_number` then validates the whole candidate against the grammar above, and its leading-dot arm is now live. It needs one change: it currently rejects a trailing dot (`5.`), so relax the fraction rule to "a `.` followed by zero or more digits", while still rejecting a lone `.`:

```rust
fn is_number(text: &str) -> bool {
    // exact = digits [ "." [ digits ] ] | "." digits ;   approx = exact [eE] [+-] digits
    let b = text.as_bytes();
    let mut i = 0;
    let int_digits = count_digits(&b[i..]); i += int_digits;
    let mut frac_digits = 0;
    if b.get(i) == Some(&b'.') { i += 1; frac_digits = count_digits(&b[i..]); i += frac_digits; }
    if int_digits == 0 && frac_digits == 0 { return false }         // rejects "", ".", "e5"
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1; if matches!(b.get(i), Some(b'+' | b'-')) { i += 1 }
        let exp = count_digits(&b[i..]); if exp == 0 { return false } i += exp;
    }
    i == b.len()
}
```

**Parser side:** nothing new is needed to accept the token (`Number` is already a select-item operand through `is_name_or_literal`). The `` AS `column_` `` alias in the example needs the alias grammar from W7 (`opt_alias`), and backtick-quoted identifiers, which the scanner accepts unconditionally today. When W10 makes backticks a `LexicalConfig` option, decide whether the `STANDARD` preset keeps accepting them. The example in the request uses them under what is effectively a generic dialect, so **recommendation:** keep backticks enabled in the default preset and turn them off only in presets that treat the backtick as an error (for example a strict `ansi` preset). Confirm per dialect.

**Known edge, deferred:** MySQL allows identifiers that begin with a digit after a dot (`db.1tbl`). The adjacency rule lexes `db` `.` `1tbl` (the digit-leading suffix stays attached, so it is one `Word`-fallback candidate), which is what MySQL needs. A dialect flag for digit-leading names can be added later if required.

**Tests first (all lexer-level, exact kind and span):**

```rust
#[test] fn leading_dot_number()      { assert_one_number(".1", 2); assert_one_number(".5E3", 4); assert_one_number(".5e-3", 5); }
#[test] fn trailing_dot_number()     { assert_one_number("5.", 2); assert_one_number("5.E3", 4); assert_one_number("12.", 3); }
#[test] fn bare_dot_stays_a_dot()    { assert_kinds(".", [Dot]); assert_kinds(". 1", [Dot, Whitespace, Number]); }
#[test] fn dot_after_name_is_qualification() {
    assert_kinds("t.5",  [Word, Dot, Number]);     // not Word, Number(".5")
    assert_kinds("a.1.2", [Word, Dot, Number, Dot, Number]);
    assert_kinds("\"t\".1", [QuotedIdentifier, Dot, Number]);
    assert_kinds("f(x).1", [Word, LParen, Word, RParen, Dot, Number]);
}
#[test] fn multi_dot_is_unchanged()  { /* existing: 1.2.3 -> Number(1.2), Dot, Number(3) */ }
#[test] fn malformed_stay_whole()    { assert_malformed("1.e", ..); assert_malformed(".5e", ..); assert_malformed(".5x", ..); }
#[test] fn qualified_star_is_unaffected() { assert_kinds("t.*", [Word, Dot, Star]); }
// parser: SELECT .1 AS `column_`  (after W7)  ->  SelectItem { Literal(.1), Alias { Keyword AS, Name(`column_`) } }, exact spans
// parser: SELECT 5. FROM t                    ->  accepted
```

Also add `.1`, `5.` and `.5E3` atoms to the W2 generator so the lossless and progress invariants cover them, and update `LEXING.md` ("a digit starts a numeric-looking candidate") with the rule above.

**Done when:** `` SELECT .1 AS `column_` `` parses (after W7), the existing multi-dot test is unchanged and passing, and the leading-dot arm of `is_number` is exercised by a test.

**Tests first (contract tests from plan.md):** the same input under STANDARD, Postgres-like and Snowflake-like configs, asserting exact spans and kinds for `arr[1]`, `E'a\n'`, `$1`, `:name`, `a -> b`, `/* a /* b */ c */`, and NBSP between tokens.

**Done when:** an unclosed `[` no longer swallows the file under the subscript modes, and the corpus rows that fail only on these tokens move from rejected to accepted in `corpus_report`.

---

## W11. `Parse` result, `FileId`, `LineIndex`

### `Parse` holds a green tree

Rowan's `SyntaxNode` is not `Send`. Holding one in `ParseOutput` prevents parsing files in parallel for project validation. Store the green tree instead.

```rust
#[must_use]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parse { green: GreenNode, errors: Vec<ParseError> }            // Send + Sync; private fields
impl Parse {
    pub fn syntax(&self) -> SyntaxNode { SyntaxNode::new_root(self.green.clone()) }   // cheap: Arc clone
    pub fn errors(&self) -> &[ParseError] { &self.errors }
    pub fn into_result(self) -> Result<SyntaxNode, ParseErrors>;           // Ok only when there are no errors
}
impl<'a> IntoIterator for &'a Parse { type Item = &'a ParseError; .. }     // iterate diagnostics directly
pub fn parse(source: &str, dialect: Dialect) -> Result<SyntaxNode, ParseErrors>;   // all errors, not just the first (W5)
pub fn parse_with_recovery(source: &str, dialect: Dialect) -> Parse;
```

### New crate `chronicle-source`

```rust
pub struct FileId(pub u32);
pub struct Span { pub file: FileId, pub range: TextRange }

pub struct LineIndex { line_starts: Vec<TextSize>, wide_chars: BTreeMap<u32 /*line*/, Vec<WideChar>> }
impl LineIndex {
    pub fn new(text: &str) -> Self {
        // line_starts: offset after every '\n'; also treat "\r\n" as one terminator
        // wide_chars: for each line, record chars whose UTF-8 len != UTF-16 len, with offsets
    }
    pub fn line_col(&self, off: TextSize) -> LineCol { line, col /* UTF-8 bytes */ }
    pub fn to_utf16(&self, lc: LineCol) -> Utf16LineCol;                  // LSP positions
    pub fn offset(&self, lc: Utf16LineCol) -> Option<TextSize>;          // LSP -> byte offset
}
pub struct SourceMap { files: Vec<SourceFile> }                           // FileId -> { name, text, line_index }
```

**Tests first:** line/col for `\n` and `\r\n`, a multi-byte char before the target (`SELECT 'é', x` col in UTF-8 vs UTF-16), offsets at EOF, and round-trip `offset(to_utf16(line_col(o))) == Some(o)` over all offsets of a mixed ASCII/BMP/astral string.

**Done when:** `chronicle` renders `file:line:col` from `LineIndex` (not from `miette` alone), and `Parse` is asserted `Send + Sync` with a compile-time check:

```rust
const _: fn() = || { fn assert<T: Send + Sync>() {} assert::<Parse>(); };
```

---

## W12. Typed AST over the CST

> Moved into milestone M2.5 (step 7, crate `chronicle-ast`) on 4 December 2026; the design below still applies.

Also replaces the hand-numbered `kind_from_raw` match so adding kinds cannot desync.

```rust
// chronicle-syntax
macro_rules! syntax_kinds { ($($name:ident),* $(,)?) => {
    #[repr(u16)] pub enum SyntaxKind { $($name),*, #[doc(hidden)] __Last }
    impl Sql { fn kind_from_raw(raw) -> SyntaxKind {
        assert!(raw.0 < SyntaxKind::__Last as u16);
        unsafe-free: use a const table  const ALL: [SyntaxKind; N] = [$(SyntaxKind::$name),*]; ALL[raw.0 as usize]
    } }
}}
// Keep `forbid(unsafe_code)`. A test asserts ALL[i] as u16 == i for every i.

// chronicle-syntax::ast
pub trait AstNode: Sized {
    fn can_cast(kind: SyntaxKind) -> bool;
    fn cast(node: SyntaxNode) -> Option<Self> { Self::can_cast(node.kind()).then(|| Self::from_syntax(node)) }
    fn syntax(&self) -> &SyntaxNode;
    fn range(&self) -> TextRange { self.syntax().text_range() }
}
fn child<N: AstNode>(p: &SyntaxNode) -> Option<N> { p.children().find_map(N::cast) }
fn children<N: AstNode>(p: &SyntaxNode) -> impl Iterator<Item = N> { p.children().filter_map(N::cast) }

pub struct SelectCore(SyntaxNode);
impl SelectCore {
    pub fn items(&self) -> impl Iterator<Item = SelectItem> { child::<SelectList>(&self.0).into_iter().flat_map(|l| children(l.syntax())) }
    pub fn from_clause(&self) -> Option<FromClause> { child(&self.0) }
    pub fn where_clause(&self) -> Option<WhereClause> { child(&self.0) }
}
pub struct Cte(SyntaxNode);
impl Cte {
    pub fn name(&self) -> Option<Name> { child(&self.0) }          // definition site
    pub fn columns(&self) -> Option<CteColumnList> { child(&self.0) }
    pub fn body(&self) -> Option<Query> { child::<ParenthesizedQuery>(&self.0).and_then(|p| child(p.syntax())) }
}
pub struct Name(SyntaxNode);
impl Name {
    pub fn token(&self) -> Option<SyntaxToken> { /* first Identifier | QuotedIdentifier token */ }
    pub fn spelling(&self) -> Option<String>;                       // original text, quotes included
    pub fn unquoted(&self) -> Option<String>;                       // quotes stripped, doubled quotes collapsed
    pub fn is_quoted(&self) -> bool;
}
```

Generated code is not needed yet. Hand-write the wrappers as grammar slices land, and keep the `ast` module free of semantic logic.

**Std traits (R6)** so wrappers behave like ordinary Rust types:

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrongNodeKind { pub expected: &'static [SyntaxKind], pub found: SyntaxKind }   // Display + Error
impl TryFrom<SyntaxNode> for Name {
    type Error = WrongNodeKind;
    fn try_from(n: SyntaxNode) -> Result<Self, WrongNodeKind> { Name::cast(n.clone()).ok_or(WrongNodeKind { expected: &[SyntaxKind::Name], found: n.kind() }) }
}
impl From<Name> for SyntaxNode { fn from(n: Name) -> SyntaxNode { n.0 } }
impl fmt::Display for Name { /* original spelling including quotes; never normalised */ }

/// Named iterator type so callers can store or return it.
pub struct AstChildren<N> { inner: SyntaxNodeChildren<Sql>, _p: PhantomData<N> }
impl<N: AstNode> Iterator for AstChildren<N> { type Item = N; fn next(&mut self) -> Option<N> { self.inner.find_map(N::cast) } }
impl<N: AstNode> FusedIterator for AstChildren<N> {}

impl fmt::Display for SyntaxKind { /* stable names; snapshot tests use `{kind}` instead of `{kind:?}` */ }
```

The `TryFrom` impls are macro-generated per wrapper. `AstNode::cast` stays for `Option`-style call sites such as `children::<Cte>()`.

**Done when:** no code outside `chronicle-syntax` walks children by index or matches `SyntaxKind` to find "the name token", and the `ALL`/discriminant test guards the kind table.

---

## W13. Diagnostics crate

**Goal:** one diagnostic model shared by lexer errors, parse errors, semantic errors and lint results, with `miette` only at the render edge. Today `ParseError` implements `miette::Diagnostic` itself, with one label, one constant code, and `Severity::Error` only.

```rust
// new crate chronicle-diagnostics  (depends on chronicle-source only)
pub struct Diagnostic {
    pub code: ErrorCode,                       // ErrorCode("chronicle::semantic::unknown_column")
    pub severity: Severity,                    // Error | Warning | Info | Hint
    pub message: String,
    pub primary: Label,                        // exactly one
    pub secondary: Vec<Label>,                 // "first defined here", "also in scope here"
    pub help: Vec<String>,
    pub notes: Vec<String>,
    pub fixes: Vec<Fix>,                       // machine-applicable edits, for code actions
}
pub struct Label { pub span: Span, pub message: Option<String> }
pub struct Fix { pub title: String, pub edits: Vec<TextEdit /* span + replacement */> }

pub trait IntoDiagnostic { fn into_diagnostic(&self, file: FileId) -> Diagnostic; }
impl IntoDiagnostic for ParseError { /* maps kind -> code, primary span, related_spans() -> secondary labels, Help -> help text */ }

/// One collection type for every stage, so callers never juggle `Vec<ParseError>` and `Vec<Diagnostic>` side by side.
#[must_use]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diagnostics(Vec<Diagnostic>);
impl Diagnostics {
    pub fn has_errors(&self) -> bool;
    pub fn counts(&self) -> Counts { errors, warnings, infos, hints }          // Display: "3 errors, 1 warning"
    pub fn sorted(self) -> Self;                                                // by (file, start offset)
}
impl IntoIterator for Diagnostics { type Item = Diagnostic; type IntoIter = std::vec::IntoIter<Diagnostic>; .. }
impl<'a> IntoIterator for &'a Diagnostics { type Item = &'a Diagnostic; type IntoIter = std::slice::Iter<'a, Diagnostic>; .. }
impl FromIterator<Diagnostic> for Diagnostics { .. }
impl Extend<Diagnostic> for Diagnostics { .. }
impl AsRef<[Diagnostic]> for Diagnostics { .. }
// Stages build with `parse.errors().iter().map(|e| e.into_diagnostic(file)).collect::<Diagnostics>()`.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub struct ErrorCode(pub &'static str);
impl fmt::Display for ErrorCode { .. }
impl std::str::FromStr for Severity { type Err = UnknownSeverity; .. }      // for `--deny`/config; Display is lowercase
// R10: Diagnostic messages are produced from typed kinds and never contain literal contents.
```

Renderers live in `chronicle` (or a `chronicle-render` crate), behind one function:

```rust
pub fn render(diags: &[Diagnostic], map: &SourceMap, style: RenderStyle /* Human | Json | Short */) -> String {
    match style {
        Human => for d in diags { miette_report_from(d, map) },        // multi-label via LabeledSpan
        Json  => serde_json lines: { code, severity, message, file, start{line,col}, end{...}, labels, help }
        Short => "path:line:col: severity[code]: message"             // editors and grep
    }
}
```

`chronicle-parser` drops its `miette` dependency (update `BUILD.bazel` and `Cargo.toml`). Remember `default-members` in `rust/cargo.toml` when adding crates.

**Tests first:** snapshot of a two-label diagnostic rendered Human and Json; a test that `ParseError` and a hand-built semantic `Diagnostic` render through the same function.

**Done when:** the parser crate has no `miette` import, and the facade's `render_parse_error` is a thin wrapper over `render`.

---

## W14. Semantic analysis (`chronicle-semantic`)

This is the project's real goal: tables are real, columns exist, CTE names are valid. It consumes only the typed AST (W12), `Dialect::normalize` (W9), `Catalog`, and `Diagnostic` (W13).

### Core types

```rust
pub struct Analysis { pub diagnostics: Vec<Diagnostic>, pub status: Completeness,
                      pub defs: Vec<Definition>, pub refs: Vec<Reference> }       // refs feed go-to-definition
pub enum Completeness { Complete, Partial(Vec<Reason>), Unresolved(Vec<Reason>) }
pub enum Reason { MissingMetadata(RelationName), AmbiguousStar, DynamicSql, UnsupportedSyntax(TextRange), DialectBehavior(&'static str) }

pub struct NormalizedName(String);                         // from Dialect::normalize
pub struct RelationName { parts: Vec<NormalizedName> }     // catalog.schema.table, 1..=3 parts

pub trait Catalog {
    fn relation(&self, name: &RelationName) -> Lookup<RelationInfo>;
    fn relation_names(&self) -> Box<dyn Iterator<Item = RelationName> + '_>;    // for "did you mean"
}
pub enum Lookup<T> { Found(T), NotFound, Unknown(Reason) }                     // Unknown != NotFound: never report it as an error
pub struct RelationInfo { pub columns: Vec<ColumnInfo>, pub columns_complete: bool, pub origin: Option<Span> }
pub struct ColumnInfo { pub name: NormalizedName, pub display: String, pub ty: Option<SqlType> }
```

### Typed analysis errors, not strings (R1, R2, R9)

Semantic problems are an enum of SQL problems carrying the data to handle them. In the algorithm below, `cx.error(E_…, span)` is shorthand for `cx.report(AnalysisError::new(kind, span))`, and the `E…` numbers are the `ErrorCode`s of these kinds.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalysisErrorKind {
    UnknownTable        { name: RelationName, suggestions: Vec<RelationName> },                       // E0201
    UnknownColumn       { name: NormalizedName, relation: Option<NormalizedName>, suggestions: Vec<NormalizedName> }, // E0202
    AmbiguousColumn     { name: NormalizedName, candidates: Vec<(NormalizedName, TextRange)> },       // E0203, spans of each candidate
    DuplicateCte        { name: NormalizedName, first_definition: TextRange },                        // E0204
    CteColumnArity      { name: NormalizedName, declared: usize, returned: usize, body: TextRange },  // E0205
    DuplicateAlias      { alias: NormalizedName, first_definition: TextRange },                       // E0206
    UnknownQualifier    { qualifier: NormalizedName },                                                // E0207
    SetOperationArity   { left: usize, right: usize, left_span: TextRange },                          // E0208
    DependencyCycle     { members: Vec<(RelationName, Span)> },                                       // E0301
    // Warnings: UnusedCte { name } (W0301), CteShadowsTable { name, table } (W0302)
}
impl fmt::Display for AnalysisErrorKind { /* "unknown table `x`", "column `c` is ambiguous", ... lazy, no literal contents */ }
impl AnalysisError { fn into_diagnostic(&self, file: FileId) -> Diagnostic;   /* secondary labels come from the kind's span fields */ }

// Metadata providers get their own error type, because failing to read a catalog is not a SQL problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogError { Unavailable { provider: String, reason: String }, Stale { provider: String, age_secs: u64 }, Malformed { provider: String, detail: String } }
// `Catalog::relation` returns Lookup<T> (Found/NotFound/Unknown(Reason)); CatalogError surfaces as Reason::MissingMetadata, never as UnknownTable.
```

`RelationName` and `NormalizedName` use `FromStr` (R6). Config files declare `analytics.orders` as a string, and the parse error carries the offset inside that string:

```rust
impl std::str::FromStr for RelationName {
    type Err = InvalidRelationName;                       // { input: String, offset: usize, reason: NameProblem }
    fn from_str(s: &str) -> Result<Self, InvalidRelationName> { /* lex with chronicle-lexer; split on Dot; 1..=3 parts */ }
}
impl fmt::Display for RelationName { /* parts joined by '.', quoting any part that needs it */ }
impl<'a> IntoIterator for &'a RelationName { type Item = &'a NormalizedName; .. }
impl TryFrom<Vec<NormalizedName>> for RelationName { type Error = InvalidRelationName; .. }   // rejects 0 or >3 parts
```

### Scopes

```rust
struct Scopes { arena: Vec<Scope> }
struct Scope { parent: Option<ScopeId>, kind: ScopeKind /* Query | Select | Subquery */,
               ctes: IndexMap<NormalizedName, CteBinding>,
               relations: Vec<RelationBinding> /* FROM-clause names visible to expressions */ }
struct CteBinding { def: Span, schema: Schema, recursive_placeholder: bool, used: Cell<bool> }
struct RelationBinding { alias: NormalizedName, source: Source, schema: Schema, def: Span }
struct Schema { columns: Vec<ColumnInfo>, complete: bool }
```

### Algorithm

```rust
fn analyze_query(cx: &mut Cx, q: ast::Query, parent: ScopeId) -> Schema {
    let scope = cx.scopes.new(parent, Query);

    if let Some(with) = q.with_clause() {
        let recursive = with.is_recursive();
        for cte in with.ctes() {                                         // source order
            let Some(name) = cx.norm(cte.name()) else { continue };
            if let Some(prev) = cx.scopes[scope].ctes.get(&name) {
                cx.error(E_DUPLICATE_CTE, cte.name_span())               // E0204
                  .label(prev.def, "first defined here");
            }
            if recursive { cx.scopes[scope].declare(name, placeholder(cte)) }   // body may see itself
            let mut schema = analyze_query(cx, cte.body(), scope);       // sees earlier CTEs (and itself iff recursive)
            if let Some(cols) = cte.columns() {
                if cols.len() != schema.columns.len() && schema.complete {
                    cx.error(E_CTE_COLUMN_ARITY, cols.range())           // E0205: "x declares 2 columns, its query returns 3"
                      .label(cte.body_span(), "returns 3 columns");
                }
                schema.rename(cols);
            }
            cx.scopes[scope].declare(name, schema);                      // later CTEs and the main body see it
        }
    }

    let result = analyze_query_expression(cx, q.expression(), scope);    // set ops: UNION arms must have equal arity (E0208)
    cx.report_unused_ctes(scope);                                        // lint W0301, not an error
    result
}

fn analyze_select(cx: &mut Cx, core: ast::SelectCore, scope: ScopeId) -> Schema {
    let sel = cx.scopes.new(scope, Select);
    for tr in core.from_clause().into_iter().flat_map(|f| f.table_refs_and_joins()) {
        let binding = resolve_table_ref(cx, sel, &tr);                  // below
        cx.scopes[sel].bind(binding.alias.clone(), binding);
        // duplicate alias in one FROM -> E0206 with both spans
    }
    for expr in core.expressions_in_evaluation_order() {                 // ON / WHERE / GROUP / HAVING / QUALIFY / ORDER (aliases visible per dialect)
        for col in expr.column_refs() { resolve_column(cx, sel, col); }
        for sub in expr.subqueries()  { analyze_query(cx, sub, sel); }  // correlated: parent chain includes `sel`
    }
    output_schema(cx, sel, core.items())
}

fn resolve_table_ref(cx, scope, tr) -> RelationBinding {
    match tr.source() {
        Source::Path(path) => {
            let name = cx.relation_name(&path);
            // 1. single-part names look at CTEs, innermost scope first
            if name.parts.len() == 1 && let Some(cte) = cx.scopes.lookup_cte(scope, &name.parts[0]) {
                cte.used.set(true); return binding(cte.schema.clone(), def = cte.def, alias_or(name));
            }
            // 2. otherwise the catalog (project-defined relations, declared sources, external provider)
            match cx.catalog.relation(&name) {
                Found(info)       => binding(info.into_schema(), ...),
                Unknown(reason)   => { cx.partial(reason); binding(Schema::unknown(), ...) }   // never an error
                NotFound          => {
                    cx.error(E_UNKNOWN_TABLE, path.range())              // E0201
                      .help_if(suggest(cx.candidates_for(scope), &name)) // CTEs in scope ∪ catalog names, edit distance
                    ; binding(Schema::unknown(), ...)                    // continue; suppress follow-on column errors
                }
            }
        }
        Source::Subquery(q) => binding(analyze_query(cx, q, scope), ...),
    }
}

fn resolve_column(cx, scope, col: ast::ColumnRef) {
    let (qual, name) = col.split();                                      // `t.a` -> (Some(t), a)
    let visible = cx.scopes.relations_visible_from(scope);               // this select, then enclosing (correlated)
    let candidates: Vec<_> = match qual {
        Some(q) => match visible.find_by_alias(q) {
            Some(r) => vec![r],
            None    => { cx.error(E_UNKNOWN_RELATION_QUALIFIER, q.range()); return }   // E0207
        },
        None => visible.iter().collect(),
    };
    let hits: Vec<_> = candidates.iter().filter(|r| r.schema.has(&name)).collect();
    match hits.len() {
        1 => cx.record_ref(col.range(), hits[0].def_of_column(&name)),
        0 if candidates.iter().any(|r| !r.schema.complete) => cx.partial(Reason::MissingMetadata(..)),  // cannot decide
        0 => cx.error(E_UNKNOWN_COLUMN, col.range()).help_if(suggest(all_column_names(candidates), &name)),   // E0202
        _ => cx.error(E_AMBIGUOUS_COLUMN, col.range()).labels(hits.map(|r| (r.def, "also in scope here"))),   // E0203
    }
}
```

**Rules to encode and test (each is one test):**

- CTE visibility: a CTE is visible to later siblings and the main body, and to itself only under `RECURSIVE`. Referencing a later CTE is `UnknownTable` with a note "defined later in this WITH".
- Duplicate CTE name in one `WITH` is an error with the first definition as a secondary label.
- A CTE with the same name as a catalog table shadows it. Emit a warning (W0302), not an error.
- Inner `WITH` can shadow an outer CTE; lookups use the innermost scope first.
- CTE column list arity mismatch with the body's output.
- `SELECT *` over an incomplete relation gives `Partial(AmbiguousStar)`, and no column errors are reported against it.
- Unknown or incomplete metadata never produces an error, only `Partial`/`Unresolved` (carry-forward constraint in plan.md).
- Unquoted names compare via `Dialect::normalize`; quoted names preserve case.
- Select-list aliases are visible in `ORDER BY` always, in `GROUP BY`/`HAVING`/`QUALIFY` only if the dialect flag says so.

**Suggestions:** Damerau-Levenshtein over the in-scope candidate set only (as plan.md requires), distance threshold `max(1, len/3)`, at most 3 suggestions, case-insensitive compare after normalisation. Implement the distance function in-crate (about 30 lines) to avoid a new dependency.

### Project layer

```rust
pub struct Project { files: Vec<SourceFile>, config: ProjectConfig, dialect: Dialect }
pub struct ProjectConfig { dialect: String, include: Vec<Glob>, sources: Vec<DeclaredSource>, catalog: Option<ProviderConfig> }
pub struct DeclaredSource { name: RelationName, columns: Vec<ColumnDecl>, complete: bool }

fn analyze_project(p: &Project) -> ProjectAnalysis {
    let parses: Vec<Parse> = p.files.par_iter()? ... parse each;            // plain std::thread::scope if rayon is not approved
    // 1. definitions: every CREATE TABLE/VIEW ... AS in any file defines a relation (name, file span, output schema)
    let defined = collect_definitions(&parses);                              // schema may itself need analysis
    // 2. dependency graph: file/relation -> relations it reads
    let graph = build_graph(&parses, &defined);
    // 3. order: topological; a cycle is an error naming every relation and file span in the cycle (E0301)
    let order = topo_sort(&graph)?;
    // 4. analyse in order with a layered catalog
    let mut catalog = LayeredCatalog::new([&declared_sources, &defined_so_far, &external_provider]);
    for unit in order { let a = analyze_file(unit, &catalog); catalog.add(unit.outputs, a.schema); }
}
```

Downstream-breakage reporting (the stated project goal): when an upstream relation's schema no longer has a column that a consumer reads, `E0202 UnknownColumn` in the consumer carries a secondary label at the producer's definition: "`orders` is defined here and does not output `legacy_id`".

**Config file:** a `chronicle.toml` needs a TOML parser. **Needs approval** (`toml` crate). Until approved, accept the same structure as JSON via the existing `serde_json`.

**Done when:** CTE validation (first four rules above) works on single files with no catalog; table and column resolution works with an in-memory `Catalog`; the project layer passes a three-file scenario where dropping a column upstream produces exactly one downstream diagnostic with both locations.

---

## W15. CLI: `check`, all diagnostics, machine-readable output

**Problems:** `compile_source` calls `parse()`, which returns only the first error even though recovery exists. The binary only prints a CST. There is no exit-code policy or machine-readable output for CI.

```rust
#[derive(Subcommand)]
enum Cmd {
    /// Print the CST (current behaviour, keep for debugging)
    Parse { path_or_query: Input, #[arg(long)] dialect: DialectArg },
    /// Parse and analyse; print diagnostics, exit non-zero on errors
    Check { paths: Vec<PathBuf>, #[arg(long, default_value = "human")] format: Format /* human|json|short */,
            #[arg(long)] dialect: Option<DialectArg>, #[arg(long)] config: Option<PathBuf>,
            #[arg(long)] deny_warnings: bool },
}

fn check(args) -> ExitCode {
    let project = load_project(args)?;                                  // files + dialect + config
    let analysis = analyze_project(&project);
    let diags = analysis.all_diagnostics();                             // parse + semantic + lint, sorted by (file, offset)
    print!("{}", render(&diags, &project.source_map, args.format));
    summary_line(&diags, analysis.status);                              // "3 errors, 1 warning; analysis partial: 2 relations had no metadata"
    exit_code(&diags, args.deny_warnings)                               // 0 clean, 1 diagnostics, 2 internal/IO error
}
```

Keep `--compile` and `--query` as aliases for `parse` for one release. Output the completeness status explicitly, as the carry-forward constraint requires ("do not silently treat missing metadata as success").

**Errors in the binary (R12):** the application layer may be simple, but it is still typed. Use a private `CliError` instead of `anyhow`, and one place for exit codes.

```rust
#[derive(Debug)]
enum CliError {
    Read   { path: PathBuf, source: std::io::Error },       // io::Error wrapped WITH the path and operation (R2)
    Config { path: PathBuf, source: ConfigError },
    NoSqlFiles { root: PathBuf },
    BadArgs(String),
}
impl fmt::Display for CliError { /* "could not read `path`: reason" */ }
impl std::error::Error for CliError { fn source(&self) -> Option<&(dyn Error + 'static)> { /* io / config source */ } }

enum Outcome { Clean, Diagnostics, Failure }
impl From<Outcome> for ExitCode { fn from(o: Outcome) -> ExitCode { ExitCode::from(match o { Clean => 0, Diagnostics => 1, Failure => 2 }) } }
// main: `match run(args) { Ok(outcome) => outcome.into(), Err(e) => { eprintln!("error: {e}"); Outcome::Failure.into() } }`
```

`--dialect` uses `Dialect: FromStr` (W9), `--deny` and `--allow` use `ErrorCode`/`Severity: FromStr` (W13). JSON output carries spans and codes, not source excerpts, unless `--include-snippets` is given (R10).

**Tests first** (extend `chronicle/src/main.rs` tests with `tempfile`): a directory with one good and one bad file prints one diagnostic and exits 1; `--format json` is valid line-delimited JSON; a file with two errors prints both.

---

## W16. Housekeeping (independent)

| Item | Detail |
|---|---|
| Bazel: benchmark library deps | `chronicle-benchmark/BUILD.bazel` lists only `@crates//:serde` for the library, but `src/lib.rs:15` uses `serde_json` outside tests. Add `@crates//:serde_json` to the library deps. **(from reading; compare the target's deps with `chronicle-benchmark/Cargo.toml` by eye. Bazel is not run, so the fix is reported as untested).** |
| Bazel: bench target | No target for the Criterion bench (`benches/corpus.rs`). Add one or document that benches are Cargo-only. |
| Bazel: new crates | `chronicle-source`, `chronicle-diagnostics`, `chronicle-semantic` each need `BUILD.bazel` with library and test targets, and entries in `rust/cargo.toml` `default-members`. |
| Doc drift | `chronicle-parser/README.md` says "Parsing still fails on the first error; recovery and partial error-bearing CSTs are not implemented yet". The code has `parse_with_recovery`. Rewrite after W8. |
| Corpus | Add `malformed.jsonl` (unterminated forms, stray characters, missing clauses, multiple errors) so recovery work has a baseline. Keep the `id` and `sql` only convention. |
| Stale numbers | Re-run `corpus_report` after the keyword integration, then update the 7/29 figure in completed.md. |
| Format diff | `rust/tests/upstream_starter_corpus.rs` has a pre-existing formatting diff noted in completed.md. Fix or exclude, so `cargo fmt --check` can gate CI. |
| Docs | Update `LEXING.md` after W10 (the "no dialect parameter" section) and `KEYWORDS.md` after W4 (reserved vs non-reserved). |
| Lints (R4, R13) | Add `#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]` and `#![warn(clippy::must_use_candidate)]` to the lexer, parser, syntax and (later) source, diagnostics and semantic crates, with a reasoned `#[allow]` at each documented invariant. Evaluate `clippy::string_slice` for the lexer. Add compile-time `Send + Sync + 'static` assertions for every error type and for `Parse`. |
| Trait audit (R6) | Add `Display` and `Error` for `LexError`, then work down the R6 table. Each trait lands with the item named in its last column. |

---

## W17. Lint and LSP groundwork

Only start after W11 to W14. This section records the intended shape so the earlier items do not paint us into a corner.

### Lint framework

```rust
pub trait Rule {
    fn code(&self) -> &'static str;                         // "chronicle::lint::select_star"
    fn default_severity(&self) -> Severity;
    fn check(&self, file: &ast::File, sema: &Analysis, out: &mut Vec<Diagnostic>);
}
// First rules, all cheap once typed AST and Analysis exist:
// unused CTE, shadowed CTE, SELECT * in a final projection, implicit cross join (comma FROM without a predicate),
// duplicate select-list output names, keyword used as an unquoted alias, mixed-case keywords (style, off by default)
```

Rule configuration (enable, severity override) goes in the project config from W14.

### LSP mapping

| Feature | Needs |
|---|---|
| Diagnostics on edit | `Parse` (W11), `Diagnostic` (W13), `LineIndex` UTF-16 (W11), statement-level recovery (W8) |
| Document symbols | typed AST (W12): CTEs, aliases, created relations |
| Go to definition / find references | `Analysis.defs` / `refs` (W14) |
| Hover | resolved column's origin and type (W14) |
| Completion | error-tolerant CST at the cursor (W8) plus in-scope candidates (W14) |
| Code actions | `Diagnostic.fixes` (W13): quote a reserved word, apply a suggestion |
| Formatting | trivia policy (W3), full-range reconstruction invariant (W2) |

Architecture: start with full re-parse and re-analysis per changed file (SQL files are small; this is simple and `Parse` is cheap to clone). Consider an incremental query framework (for example `salsa`) only if profiling shows a need. Choosing an LSP server library (for example `tower-lsp` or `lsp-server`) is a new dependency. **Needs approval.**

---

## W18. Parser module layout and grammar conventions

Applies R14. Lands together with W3, and its move-only first step lands before everything else in M1.

### How the parser is laid out today

`grammar.rs` and the `grammar/` folder are **one Rust module, not two**. Since Rust 2018 a module can be a file plus a same-named folder: `grammar.rs` is the module root and declares `mod query; mod select;`, and the folder holds those child modules (`grammar/query.rs`, `grammar/select.rs`). This is the same pattern rust-analyzer uses for its grammar. The pattern is fine. The problem is what each file holds:

| File | Lines | Holds |
|---|---|---|
| `lib.rs` | 787 | `Dialect`, `ParseError` and its `miette` impl, `TokenSource`, `LexerSource`, `TreeSink`, `RowanSink`, `ParseOutput`, seven public parse functions, and about 400 lines of tests (lines 383 to 787) |
| `grammar.rs` | 303 | The `Parser` struct, entry drivers (`parse`, `parse_recovering`, `consume_remaining_as_error`), cursor and event machinery (`peek`, `bump`, `bump_as`, `start`, `finish`), expectation helpers, error builders, and name policy (`is_name`, `is_clause_reserved`) |
| `grammar/query.rs` | 190 | About 60 lines of module docs, then productions written as `impl Parser { ... }` methods |
| `grammar/select.rs` | 104 | Productions written as free functions taking `&mut Parser` |

How they operate. The child modules call private helpers defined in `grammar.rs` (`bump`, `peek`, `start`, `finish`, `expect_*`). That compiles only because a private item is visible to the module where it is defined and to that module's descendants. There is no declared interface between "parser machinery" and "grammar productions".

Call flow:

```
parse_with_recovery -> Parser::parse_recovering                (grammar.rs)
  -> parse_query_statement                                     (query.rs, impl Parser)
     -> parse_query(statement_terminator: bool)
        -> parse_with_clause -> parse_cte                      (parse_cte repeats parse_parenthesized_query's body)
        -> parse_query_expression                              (loops over set operators)
           -> parse_query_primary
              -> select::parse_select_statement                (select.rs, free fn)
                 -> parse_core -> parse_list, parse_from
                    parse_from -> Parser::parse_parenthesized_query   (back into query.rs)
                 -> parse_extension_clauses                    (hard-codes QUALIFY)
              -> parse_parenthesized_query -> parse_query      (recursion)
```

Mutual recursion between `query.rs` and `select.rs` is normal for SQL (a subquery in `FROM`). The inconsistency is the style: `query.rs` uses methods, `select.rs` uses free functions.

### Is one file the right representation of the grammar? No

- A single file does not scale: the grammar is about 600 lines today with no expressions, joins, `WHERE` or DDL. W6 to W8 add several thousand more.
- But the answer is not "split by keyword". `plan.md` already requires organising by production families.
- The real problem is that **machinery and productions are mixed in `grammar.rs`**, and `lib.rs` mixes seven concerns.

### Target layout

```
src/
  lib.rs               public API only: re-exports, parse(), parse_with_recovery(), Parse
  dialect.rs           Dialect, DialectConfig, keyword policy                         (W9)
  error.rs             ParseError, ParseErrorKind, Expectation, FoundToken            (W5)
  input.rs             Input: lexed tokens, significant-token index                   (W3)
  event.rs             Event, Marker, CompletedMarker                                 (W6)
  sink.rs              TreeSink / tree building, trivia attachment                    (W3)
  parser.rs            Parser: cursor, expect_*, error constructors, guard/recover_to (machinery only)
  token_set.rs         TokenSet (recovery stop sets)                                  (W8)
  keywords.rs          generated Keyword enum
  grammar.rs           entry points + shared helpers only; declares the modules below
  grammar/
    statement.rs       root, statement list, dispatcher                               (W8a)
    query.rs           WITH, CTE, set operations, parenthesized query                 (W7)
    select.rs          select core, select list and items                             (W7)
    from.rs            table references, aliases, joins                               (W7)
    expr.rs            Pratt expression parser, binding powers                        (W6)
    name.rs            names, paths, aliases (Name vs NameRef)                        (W7)
    ddl.rs             CREATE TABLE / VIEW ... AS                                     (W8a)
tests/
  trivia.rs, recovery.rs, errors.rs, dialects.rs, snapshots/   (moved out of lib.rs)
```

Rules for the split:

1. **Machinery in `parser.rs`, productions in `grammar/`.** `grammar/*` may call only `pub(crate)` methods of `Parser`. Anything a production needs that is not on that list is a signal to add a method deliberately, not to reach into private state.
2. **Free functions for productions, methods for machinery** (rust-analyzer style). Every grammar function has the shape `fn select_core(p: &mut Parser<'_>)`. `query.rs` is rewritten from `impl Parser` blocks to match `select.rs`.
3. **No generic parameter on the grammar.** Today every production repeats `<'src, I: TokenSource<'src>>`. The trait has one implementation and no external users, so after W3 the parser is concrete (`Parser<'src>` over `Input`) and the noise disappears.
4. **Each grammar module's rustdoc lists the EBNF productions it owns.** This is the single source of truth, replacing the copies in `completed.md` and `plan.md`. `query.rs` already does this for the query grammar.
5. **Node-kind ownership.** Every `SyntaxKind` node kind is produced by exactly one grammar module. Keep the table at the top of `grammar.rs`, and keep it checked:

```rust
// grammar.rs
// | SyntaxKind                         | module        |
// | QueryStatement, WithClause, ...    | query.rs      |
// | SelectList, SelectItem, ...        | select.rs     |
// | FromClause, TableRef, JoinClause   | from.rs       |
// | BinaryExpr, CallExpr, ...          | expr.rs       |
#[test]
fn every_node_kind_is_emitted_by_some_fixture() {
    // run the corpus smoke set + one fixture per production; collect node kinds from the trees;
    // assert the set equals SyntaxKind::NODE_KINDS (derived from the macro in W12).
}
```

6. **Module size guideline:** split when a module exceeds roughly 300 lines or mixes two grammar families. Do not split for symmetry.

### Trivia (`bump_trivia`) policy

**Finding:** `bump_trivia()?` has 27 call sites (5 in `grammar.rs`, 17 in `query.rs`, 6 in `select.rs`). It is a symptom of four design problems:

1. **The contract is inconsistent.** `expect_keyword` and `expect_operator_keyword` call `bump_trivia` internally, while `expect_name`, `expect_kind`, `at_keyword` and `at_kind` do not. Callers cannot tell which they need, so they call it defensively. For example `parse_cte` calls `bump_trivia` and then `expect_keyword("AS")`, which bumps trivia again.
2. **It forces `Result` everywhere.** It returns `Result` only because `peek` can fail on a lexical error (W1c), so a trivia call that cannot itself fail still needs `?`.
3. **Trivia lands in whichever node is open.** `parse_extension_clauses` consumes trailing whitespace and comments to look for `QUALIFY` while `SelectStatement` is open. Whitespace therefore appears between `SelectList` and `SelectItem`, and the range of `SelectStatement` includes trailing trivia. Both hurt hover ranges, selection ranges and formatting.
4. **It is grammar noise.** About a quarter of the lines in `query.rs` are trivia calls.

**Policy:** the grammar never sees trivia. W3 moves it into the sink. The method is **deleted**, so it cannot be called again, which is stronger than a lint. Migration order:

```
step 1  introduce Input (lexed up front, significant-token index)      grammar still calls bump_trivia, now a no-op
step 2  make peek/at_*/expect_* infallible (W1c) and drop Result from them
step 3  delete every bump_trivia call (27 sites) and the method
step 4  sink places trivia (W3 policy: tight node ranges, trailing trivia to the parent)
step 5  regenerate snapshots once and review the diff as the new trivia policy
```

### Migration order for the layout

```
step 0  MOVE-ONLY PR: split lib.rs into dialect.rs, error.rs, input/source, event.rs, sink.rs; move tests to tests/.
        No logic change, so the diff is reviewable by eye and `cargo test` output is identical.
step 1  move Parser machinery from grammar.rs to parser.rs (still move-only)
step 2  W3 steps 1 to 5 above (removes the generics and bump_trivia)
step 3  restyle query.rs from impl blocks to free functions
step 4  add new grammar modules as W6 to W8 land, one module per production family
```

**Done when:** `lib.rs` is under about 150 lines of public API, `grammar.rs` contains no `Parser` method bodies, no `grammar/*` file uses a private `Parser` field, the `TokenSource` generic is gone, and `bump_trivia` no longer exists.

---

## W19. Removal ledger: redundant, dead and illogical code

Applies R14. Deleting is a deliverable, not a side effect. Each entry names what to remove, the evidence, and when. Evidence is from reading the source at `15b190c`; confirm with the protecting test before deleting.

**Deletion rules (R14):**

1. Delete in the **same PR** as the replacement. No `#[deprecated]` shims and no compatibility wrappers inside the workspace.
2. Before deleting a public item, grep every consumer: other crates, `chronicle-benchmark`, the facade re-exports, `BUILD.bazel` targets, docs.
3. Each deletion names the test that proves behaviour is unchanged, or the snapshot diff that was reviewed.
4. Temporary code carries `// SCAFFOLD(Wn): remove when ...` so it can be found with a search. A PR that lands Wn must delete every `SCAFFOLD(Wn)` marker.
5. Dead code is deleted, not commented out and not `#[allow(dead_code)]`.

### A. Safe now (behaviour-preserving)

| ID | Remove | Evidence | Action | Protected by |
|---|---|---|---|---|
| A1 | `Parser::bump` wrapper | `bump()` only calls `bump_as_current()` (`grammar.rs:203` and `:218`) | keep one function | existing parser tests |
| A2 | Duplicate paren-body code in `parse_cte` | `parse_cte` (`query.rs:130-137`) repeats `parse_parenthesized_query` (`:180-189`) step for step | call `parse_parenthesized_query` from `parse_cte`; events are identical | CTE snapshot tests in `lib.rs` |
| A3 | `green_tree`, `parse_events_with_source` | referenced only by facade re-exports (`chronicle/src/lib.rs:9-10`); no other consumers | delete from parser and facade | `cargo check` and `cargo test` across the workspace (Bazel is not run; update `BUILD.bazel` by hand if it references the deleted items) |
| A4 | `Parser::parse` fail-fast driver | `parse()` uses recovery; `Parser::parse` (`grammar.rs:45`) is reached only through `parse_events*`, and duplicates "parse statement, then require EOF" from `parse_recovering` (`:60`) | implement `parse_events` as the recovery driver plus first error, or delete it if tests can use `parse` | parser tests |
| A5 | `chronicle_syntax::to_raw` | duplicates `Sql::kind_to_raw` (`syntax/src/lib.rs:88` and `:98`) | delete `to_raw`; use `Sql::kind_to_raw` | build |
| A6 | Duplicate re-exports of `TextRange`/`TextSize` | `chronicle-lexer/src/lib.rs:6` and `chronicle-syntax/src/lib.rs:96`, plus the facade's own | re-export from one crate (R2) | build |
| A7 | `let _ = self.input.bump();` | `grammar.rs:209` silently discards a `Result` that was already checked by `peek` | replace with an invariant (`expect` with reason, or removed by W3) | tests |
| A8 | ~~Dead leading-dot branch in `is_number`~~ **Resolved: keep and make live, nothing deleted** | `is_number` accepts a leading `.` (`lexer/src/lib.rs:295`) but the scanner never produces such a candidate, so `.5` is `Dot` then `5`. SQL:1999 and SQL:2016 both define `<exact numeric literal>` with a leading period, so the branch is correct and the scanner is incomplete. | implement in the scanner per W10 item 8, including the trailing-dot form `5.` | new W10 item 8 tests |
| A9 | Redundant quote probes | `classify_candidate` runs the `"`, backtick and bracket closed-checks for any quoted text (`lexer/src/lib.rs:208-212`) | dispatch on the first character | lexer tests; fully replaced by B1 |
| A10 | Boolean flag `statement_terminator` | `parse_query(true/false)` (`query.rs:85`, `:133`, `:184`) | delete when the semicolon moves to the statement list (W8a) | statement tests |

### B. Superseded by a planned item (delete in that item's PR)

| ID | Remove | Evidence | Replaced by |
|---|---|---|---|
| B1 | `is_closed_quoted`, `is_closed_bracketed`, `is_closed_delimited`, `is_dollar_quoted`, `has_dollar_quote_delimiter` | the scanner already knows whether a quoted form closed, but returns `(Candidate, None)` and the lexer **re-scans the text** to find out; the duplicate logic is exactly where the W1a panic and the W1b missing error come from | scanner reports the opening delimiter and a `terminated` fact; the lexer maps it without re-scanning (W1b/W10) |
| B2 | `RawKind::Candidate` and the `unreachable!` in `classify_raw_kind` | `lexer/src/lib.rs:249` panics for a variant that shares an enum with concrete kinds, so the type admits a state the code says cannot happen | split into `Candidate` vs `Simple(SimpleKind)` so the mapping is total (W10) |
| B3 | `TokenSource` trait, `LexerSource` and its `lookahead`/`pending`/`finished` fields | one implementation; policy methods (`is_keyword`, `is_identifier`, `syntax_kind`) sit on the token source; lookahead is buffered twice (`Parser.lookahead` and `LexerSource.lookahead`) | `Input` + indexed cursor (W3) |
| B4 | `Parser.eof` | updated on every peek to the end of the last peeked token, which includes trivia | derived from the last significant token (W3, R8) |
| B5 | `bump_trivia` (27 sites) | see W18 | sink (W3) |
| B6 | `Event::Token { text, span }` and the `_span` parameter of `TreeSink::token` | `RowanSink` ignores the span (`lib.rs:310`); the text is a copy of the source slice | `Token { kind }` (W3); one test that reads `span` is rewritten |
| B7 | `ParseError.message`, `label`, `expected`, `found` stored strings | three strings derived from the same facts and built eagerly; `ParseError::lexical` flattens the lexer enum | typed kind, lazy `Display`, `From<LexError>` (W5) |
| B8 | `is_clause_reserved` | hardcoded list duplicating the generated keyword table | `NamePosition` + `KeywordClass` (W4) |
| B9 | `is_name_or_literal`, the single-token select item, and the single-token `QUALIFY` operand | scaffolding: literals are accepted as "names" until expressions exist | expression parser (W6/W7); mark `SCAFFOLD(W6)` now |
| B10 | `Dialect.additional_punctuation`, `TokenKind::Custom`, `TokenKind::Punctuation` | `Custom` is documented as "the context-free lexer does not emit it", i.e. a lexer enum variant the lexer never produces; `Punctuation`/`Unknown` are two spellings of "not recognised" that both map to `SyntaxKind::Error` | scanner capabilities and parameter tokens (W10) |
| B11 | The depth-recount loop in `parse_recovering` | rescans all events to find unclosed nodes (`grammar.rs:~90-101`) because `?` leaves nodes open | `open_depth` counter and `guard` (W8b) |
| B12 | `consume_remaining_as_error` | swallows the rest of the file after the first error | `recover_to` with stop sets (W8b) |
| B13 | The `DialectArg` clap enum in `main.rs` | duplicates `Dialect`'s names | `Dialect: FromStr` (W9) |
| B14 | `parse_query_statement`'s pre-check (`WITH`/`SELECT`/`(`) | repeats the dispatch done again in `parse_query` and `parse_query_primary`; it exists only to produce a nicer message | statement dispatcher with `Expectation::Statement` (W8a) |
| B15 | The if/else chain naming set operators as strings (`Some("UNION")`) and `expect_operator_keyword` re-checking the keyword | `query.rs:146-156`; the keyword is classified three times per loop iteration, and again in `expect_operator_keyword` | `SetOperator` enum and one table-driven check (W6/W7, plan-precedence 2.2) |
| B16 | Repeated word-to-keyword classification | `is_keyword` runs a binary search every time a probe calls `at_keyword` on the same token | classify each token once when building `Input` (W3/W4) |

### C. CST shape: wrapper nodes with no meaning

For `SELECT x` the tree is `Root > QueryStatement > QueryExpression > QueryPrimary > SelectStatement > SelectCore > ...`: five nested levels before the first token. `QueryPrimary` always has exactly one child, and `SelectStatement` versus `SelectCore` exists only because extension clauses were bolted on after the core. For LSP selection ranges and for AST wrappers (W12), every extra level is noise.

| ID | Remove | Action |
|---|---|---|
| C1 | `QueryPrimary` | delete; a query operand is directly a `SelectQuery` or `ParenthesizedQuery` |
| C2 | `SelectStatement` + `SelectCore` split | merge into one `Select` node containing the select list and its clauses |
| C3 | Flat `QueryExpression` for set operations | with W6 markers, set operations become binary `SetOperation` nodes (left-associative, `INTERSECT` tighter than `UNION`/`EXCEPT`); a lone `SELECT` has no wrapper |
| C4 | `ParenthesizedQuery` used for both CTE bodies and subqueries | keep one node kind, and let the parent node (`CommonTableExpression`, `TableRef`) give it meaning |

All of C changes every CST snapshot. Do it once, together with the W7 grammar slice that introduces `Path`/`Name`, then regenerate snapshots and review the diff.

### D. Public surface that should shrink

| ID | Remove | Why |
|---|---|---|
| D1 | Facade re-exports of internals: `Event`, `RowanSink`, `TreeSink`, `build_tree`, `TokenSource`, `LexerSource`, `RawToken`, `RawKind` (`chronicle/src/lib.rs:3-12`) | implementation machinery is not API; the facade should expose `parse`, `Parse`, `Dialect`, the errors, the syntax types, and `Lexer` if the benchmark needs it |
| D2 | The seven parse entry points | reduce to `parse`, `parse_with_recovery`, `parse_text` (W1d/W11) |
| D3 | `TreeSink` | **Resolved: keep, but narrow it.** On its own it has one implementation, which argues for inlining. But W3 and W6 move real policy into `build_tree` (trivia placement, forward-parent resolution), and that policy is best tested against a recording sink that logs `start_node`/`token`/`finish_node` calls, with no Rowan and no tree walking. That gives the trait two implementors: `RowanSink` and a test-only `RecordingSink`. Narrowing: make the trait `pub(crate)`, remove the unused `span` parameter (B6), and drop it from the facade (D1). If W3 and W6 end without using a `RecordingSink`, inline it then. |

### E. Documentation redundancy

| ID | Remove | Action |
|---|---|---|
| E1 | Repeated verification counts in `completed.md` | the test counts appear four times with different numbers (lines 84, 91, 99, 103) and are stale; delete them and keep a single dated "last verified" line |
| E2 | The query EBNF in `completed.md` and `plan.md` | it duplicates the module docs in `grammar/query.rs`; keep the module docs as the source of truth and link to them |
| E3 | `chronicle-parser/README.md` statement that recovery is not implemented | contradicts the code; rewrite after W8 |
| E4 | Overlap between `plan.md` "Scanner and token-classification boundary" and `LEXING.md` | keep the contract in `LEXING.md`; leave only open questions in `plan.md` |
| E5 | Superseded phases in `plan-precedence.md` | keep the tables, delete the phase text that W4/W6/W7 now own, once those land |

### F. Decisions to make before deleting

- **Leading-dot numbers (A8): decided.** Support `.5`, `5.`, `.5E3`, `5.E3` per the SQL:1999 and SQL:2016 `<exact numeric literal>` productions. Design and tests in W10 item 8.
- **`TreeSink` (D3): decided.** Keep it as a `pub(crate)` trait with `RowanSink` and a test-only `RecordingSink`; inline it only if W3 and W6 end up not using the recording sink.
- **Rowan stays (decided).** The lexer keeps depending on `rowan` for `TextRange` and `TextSize`; no `text-size` dependency is added.

**Done when:** every row above is deleted, decided or explicitly deferred with a reason, no `SCAFFOLD(Wn)` marker remains for a completed item, and `cargo clippy -- -D warnings` shows no dead-code warnings.

---

## Dependencies awaiting approval

Per team policy, none of these may be added without explicit approval each time. The plan is written to work without all of them.

| Dependency | Would be used for | Without it |
|---|---|---|
| `thiserror` | less `Display`/`Error` boilerplate (R12) | hand-written impls (planned default) |
| `anyhow` | binary error plumbing | private `CliError` enum (planned default) |
| `proptest` or `cargo-fuzz` | generated-input invariants (W2) | the dependency-free generator in W2 |
| `serde` in `chronicle-diagnostics` | JSON diagnostics output (W13, W15) | a small hand-written JSON writer for the fixed `Diagnostic` shape |
| `toml` | `chronicle.toml` project config (W14) | accept the same structure as JSON via the existing `serde_json` |
| `rayon` | parallel file parsing (W14) | `std::thread::scope` |
| an LSP server library, `salsa` | W17 | defer W17 |

## Suggested milestones

| Milestone | Items | Outcome |
|---|---|---|
| M0 Safety | W1, W2, W16 (Bazel, doc, lint and trait-audit items), W19 group A | No known panics; lossless invariant enforced over generated inputs; behaviour-preserving dead code removed |
| M1 Foundations | W18, W3, W4, W5, W11 | Parser split into machinery and productions, stable trivia policy with `bump_trivia` deleted, name tokens, typed errors, `Send` parse results and `LineIndex` |
| M2 Grammar | W6, W7, W8, W19 groups B and C | Expressions, qualified names, joins, multi-statement files, resilient recovery, simplified CST shape |
| M2.5 Typed foundations | W12 (moved here), steps in "M2.5 Typed foundations" below | Exhaustive spec enums, typed names and keys, sum-type operators, spec-driven query words, typed AST in `chronicle-ast`, a data-type model (`chronicle-types`) declared by the dialect and parsed including multi-word, array and struct types |
| M2.6 Grammar completion | `OVER`/`WINDOW`, `ANY`/`ALL`, `TRIM`/`SUBSTRING`/`POSITION`, `ORDER BY`/`LIMIT` on set operations, DML, richer DDL, missing-`)` recovery, strict name acceptance | The M2 known gaps closed as spec data after M2.5; `INTERVAL`, typed literals and dialect operators stay in M3 (they need W10) |
| M3 Dialects | W9, W10 | Config-driven dialects; bracket/operator/escape differences handled |
| M4 Diagnostics | W13, W15 | Rust-style multi-label diagnostics; `chronicle check` with human-readable output (JSON parked) |
| M5 Validation | W12, W14 | CTE validation, then table and column resolution, then project-level breakage detection |
| M6 Catalog and lineage | `chronicle-catalog`, `chronicle-lineage` | Catalog types and manifest format; statement-level then column-level lineage graphs over a workspace |
| M7 Auth and connectors | `chronicle-auth`, one connector crate per source | Credentials and authorisation in one crate; connectors collect DDL, coarse column statistics and lineage into the manifest |
| M8 Tooling | W17, W19 groups D and E | Lint rules, then LSP; smaller public surface and de-duplicated docs |

M2 and M3 can interleave, since W10 unblocks real-world SQL that M2's tests will want. If only one milestone is possible before the next review, M0 is the one: it removes a panic and a likely losslessness break.

### M0 status (4 December 2026)

Implemented on branch `chronicle-m0-safety`; results are recorded in [completed.md](completed.md).

| Item | Status |
|---|---|
| W1a multibyte panic and `ab$ab$` | Done. Reproduced through the real crate first (panic at the old `text[1..]`), then fixed. |
| W1b unterminated dollar string | Done (`UnterminatedDollarString`). |
| W1c tokens with lexical errors | Done in minimal form: the token stays in `lookahead` and is consumed into an `Error` node. The full redesign (infallible `peek`, no `Result` on helpers) is part of W3. The "from reading" claim was confirmed by a failing test: `SELECT 'oops` had produced `SELECT ` only. |
| W1d `SourceText` | Done. `parse_text` is deferred to W11. |
| W2 invariants | Done. Depth 3 by default, depth 4 (about 1.3M inputs per check) passes. The generator found no panic or lost byte beyond the planned bugs. |
| W16 | Done: `serde_json` added to the benchmark Bazel library by hand (**untested; Bazel is not run**), panic lints added (**clippy could not be run on this machine**), `Display`/`Error` for the lexer error types, `Send + Sync` assertions for error types, README and `LEXING.md` corrected. Not done: a Bazel target for the Criterion bench or the new integration test, and `clippy::must_use_candidate` (would fire widely; decide before adding). |
| W19 group A | A1, A2, A3, A4, A5, A6, A7 done. A5 was achieved by re-exporting `Language` from `chronicle-syntax` and calling `Sql::kind_to_raw`. A8 became the W10 leading-dot feature. A9 is superseded by B1. A10 waits for W8a, because the `statement_terminator` flag still exists. |

Public API changes (inside the workspace only): `Lexer::new` and `LexerSource::new` take `SourceText`; `green_tree`, `parse_events_with_source`, `chronicle_syntax::to_raw` and the `chronicle-syntax` re-exports of `TextRange`/`TextSize` are gone; the facade re-exports `SourceText` and `SourceTooLarge`.

Known follow-ups surfaced during M0: error spans at end of input still end after trailing trivia (R8, W3/W5); `ParseError` is still a struct of strings (W5); `clippy` needs a toolchain that matches the installed `cargo` before the lint attributes can be checked.

### M1 status (4 December 2026)

Branch `chronicle-roadmap`, one commit per work item. Results are recorded in [completed.md](completed.md).

| Item | Status |
|---|---|
| W18 | Done. Steps 0 to 3 as before, plus step 4 as far as it can go before W6 to W8: `from.rs` split out of `select.rs`, EBNF in each grammar module's rustdoc, and a node-kind ownership table (`NODE_KIND_OWNERS`) checked by a test against what the grammar emits. All "done when" criteria hold: `lib.rs` is 132 lines, `grammar.rs` has no `Parser` method bodies, no `grammar/*` file touches private `Parser` state, the `TokenSource` generic and `bump_trivia` are gone. **Deliberately not created:** `expr.rs`, `name.rs`, `statement.rs`, `ddl.rs`; each arrives with the work that fills it (W6 to W8), because empty files for symmetry are what the plan says not to do. |
| W3 | Done in two commits. `Iterator`/`FusedIterator` for `Lexer` and `Scanner`; then `Input`, infallible cursor, trivia placed by the sink, `bump_trivia`, `TokenSource` and `LexerSource` deleted. Full W1c redesign included. |
| W4 | Partly done. Names are always `Identifier`/`QuotedIdentifier` tokens; reserved-as-name is per dialect (`Dialect::is_reserved_as_name`), `is_clause_reserved` deleted, so `qualify` is a name under STANDARD; `Keyword` has `FromStr` (`UnknownKeyword`), `Display`, `AsRef<str>`, `iter()`. `KeywordClass` and `keywords::classify` exist, backed by `data/non_reserved.txt` (330 words, a union of the PostgreSQL docs SQL:2023 column and the SQL:2016 grammar; provenance in `KEYWORDS.md`; unverified against ISO). **Open:** using the class in name acceptance (STANDARD still accepts reserved words like `date` as names), `NamePosition`, the quote-it hint and keyword spellings in expectations (W5), and replacing the `STRUCTURAL` list with the W9a word table. |
| W5 | Done. Step 1: typed `ParseErrorKind`, `Expectation`, `NamePosition`, `FoundToken`, `Help`, `ErrorCode`, private fields, constructors derive spans, per-kind codes, `ReservedWordAsName` with the quote-it hint. Step 2: `ParseErrors` (never empty; `parse` returns it), `UnclosedDelimiter` with a related span via `Parser::delimited`, and EOF labels drawn under the last token. **Not done:** `OneOf` expectations (nothing needs them yet). |
| W11 | Done. `chronicle-source` (`FileId`, `Span`, `LineIndex` with UTF-8 and UTF-16 columns, `SourceMap`); `Parse` holds a `GreenNode` so results are `Send + Sync` (`ParseOutput` is gone; `syntax()`, `errors()`, `into_result()`, `IntoIterator`); the facade re-exports the source types and `render_short` prints `file:line:col: code: message` from a `LineIndex`. **Open:** `FileId` is not yet carried by `ParseError` or `parse` (callers pair them through `Span`), and `parse_text` was not added. |

Deviations from the W3 design as written: `Input` takes a `SourceText` rather than `&str`, and has no `IntoIterator` (callers use `nth`/`tokens()`); a token with a lexical error counts as significant even if it is a comment, so an unterminated `/* ...` is reported and kept in the tree; `Parser::error` returns the lexical error when the failing token carries one; and no empty `Error` node is created when nothing remains.

### W9a status (4 December 2026)

Decision: the SQLite example dialect (`examples/dialect-sqlite`) waits until the in-repo Snowflake POC has proved the extension API, and the API is reviewed before it is implemented.

| Step | Status |
|---|---|
| Open `SyntaxKind` | Done. |
| `chronicle-dialect` crate, keyword data moved in | Done (move only). |
| `Dialect` as data: `Arc`, `Dialect::builder` with `extends`, `reserve`, `non_reserved`, `unreserve`, `parameter_prefix`, `build() -> Result<_, DialectError>`; `keyword_class`, `is_reserved_as_name`; `FromStr`, `Display`, `Default`, `UnknownDialect`; STANDARD and the Snowflake POC built with the public builder | Done. The parser reads dialects only through this crate (`Input` holds a `Dialect`), and the CLI parses `--dialect` through `FromStr` (the `ValueEnum` wrapper is deleted). `Dialect::STANDARD`/`SNOWFLAKE_POC` constants became `Dialect::standard()`/`snowflake_poc()`, and parse functions take `&Dialect`. |
| Dialect spec and extension design: roles and private kinds, ordered clause slots, operator table in the spec, named Rust extensions; `QUALIFY` (shared role) and `@stage` (private kind) reimplemented through it | **Steps 1 and 2 done (see the W9a-B step statuses at the end of this file); steps 3 to 8 not started.** `QUALIFY` is still hard-coded in `grammar/select.rs` until step 3. |
| TOML loader, `dialect_cases!` harness, `KindRegistry`, `chronicle-dialect-testing`, SQLite example | Later. |

Known limits of the current builder: a `parameter_prefix` only takes effect for characters the scanner leaves as generic punctuation (W10 removes that caveat); the name-reservation baseline is still the small `NAME_RESERVED` list, not the 376-word list (open decision, W4); `build()` cannot yet check that a grammar feature has its keyword, because features do not exist yet.

## W9a-B. Dialects as a spec: how a dialect adds syntax (revised 4 December 2026)

**Status: design agreed in principle (4 December 2026); not implemented.** This replaces the earlier proposal, which is why it is rewritten rather than amended.

### Why the first proposal was wrong

1. It put behaviour traits (`Extension`, `ParserApi`) in the dialect crate, so dialect and parser shared responsibility.
2. A single "after the core SELECT" bucket cannot say where a clause goes: real clauses are ordered (`HAVING`, then `QUALIFY`, then `ORDER BY`) and dialects differ.
3. It used `&'static str` and a closed `Copy` `Expectation`, which rules out a dialect loaded from a file.
4. Every dialect construct got an opaque private node kind, so semantic analysis and cross-dialect lints could not see inside `QUALIFY`.
5. It had no answer for new operators and precedence, which a brand-new SQL flavour needs.

### Principles

- **A dialect is a spec (data). The parser is an engine that interprets specs.** Standard SQL is itself a spec in the same model wherever practical; only primitives (names, atoms, queries) are hand-written Rust.
- **The dialect crate holds data and validation only**: no parsing code, no behaviour traits, no Rowan. Every part of the model is expressible in TOML or JSON, so every string is owned.
- **Roles versus private kinds.** If the core understands what a construct *means*, the core owns the node kind and the dialect supplies only its words (a role). Genuinely novel syntax gets a dialect-allocated private kind that semantic analysis treats as a leaf.
- **Each layer owns its mechanism.** The dialect declares; the engine executes; recovery, events and trees stay in the parser.

### Ownership

| Layer | Owns | Does not own |
|---|---|---|
| `chronicle-lexer` | bytes to tokens; `LexicalConfig` data (W10); the generic `Custom` token | words, grammar, node kinds |
| `chronicle-dialect` | the spec and its validation; builder; TOML loader (later); kind registry; the vocabulary of roles and primitives; compiled lookup tables | parsing, events, trees, behaviour traits |
| `chronicle-parser` | the engine that interprets a spec (Pratt operators, clause slots, statements); primitives; recovery; the extension traits (below) | any dialect-specific word |
| host program | registers named Rust extensions when it builds a parse session | |
| semantic layer (W14) | meaning of roles and core kinds | private kinds (opaque leaves) |

### The spec data model (illustrative; names may change, shape is the point)

```rust
pub struct DialectSpec {
    name: String, extends: Option<Box<DialectSpec>>,
    words: WordSpec,                    // reserve / non_reserved / unreserve (exists today)
    lexical: LexicalSpec,               // W10; plus token_forms below
    token_forms: Vec<TokenForm>,        // { name, prefix: "@" }  a glued prefix + word becomes a named token
    operators: OperatorSpec,            // precedence levels and operator forms
    select_clauses: Vec<ClauseSpec>,    // ordered slots
    table_sources: Vec<SourceSpec>,     // extra forms of a table in FROM
    statements: Vec<StatementSpec>,     // extra statements
}
pub enum NodeRef { Role(Role), Private(String) }
pub enum Rule {                          // owned strings throughout
    Seq(Vec<Rule>), Opt(Box<Rule>), OneOf(Vec<Rule>), List { item: Box<Rule>, sep: String },
    Word(String), Symbol(String), Token(String /* token form name */),
    Core(Primitive),                     // Expr | Name | QualifiedName | Literal | Query | TableReference | DataType ...
    Extension(String),                   // a Rust extension, by name (see below)
}
```

**Roles** are a small curated catalog, each with core semantics, so adding one is a deliberate change: `WindowFilter` (a filter evaluated after window functions: Snowflake, BigQuery and Databricks `QUALIFY`), `TableSource` (a table-like source in `FROM`), and the operator roles (`Infix`, `Prefix`, `Postfix`, which produce the core binary and unary expression nodes). Core kind names describe the function, not any vendor's word: today's `QualifyClause` becomes `WindowFilterClause`.

**Operators and precedence** are ordered levels, loosest to tightest, with associativity, and a dialect edits them *relative to existing levels*:

```rust
OperatorSpec {
    levels: [ Level { name: "or", assoc: Left, ops: [Infix(["OR"])] }, ... "comparison", "additive", "multiplicative", ... ],
    // a dialect inserts or extends:
    insert_level: [ Level { name: "pipe", binds_tighter_than: "additive", assoc: Left, ops: [Infix(["|>"], Private("PipeExpr"))] } ],
    add_ops:      [ Add { level: "comparison", op: Infix(["IS","NOT","DISTINCT","FROM"]), role: Infix } ],
}
```

`build()` turns levels into binding powers; the parser never sees a hand-written number. This is the data the W6 Pratt loop consumes (see W6).

**Clauses are ordered slots.** The base spec lists the core SELECT clauses in order; a dialect places its clause relative to a named one:

```rust
ClauseSpec { after: "having", role: Role::WindowFilter, rule: seq([word("QUALIFY"), expr()]) }
SourceSpec { private: "StageReference", rule: token("stage") }                        // `@stage` in FROM
StatementSpec { private: "PragmaStatement", rule: seq([word("PRAGMA"), qualified_name(), opt(seq([symbol("="), literal()]))]) }
```

### Kinds, lexing and parsing

- **Lexing is unchanged.** The scanner and lexer know nothing of node kinds. A `TokenForm` is declared as data; `Input` glues prefix and word into a token and names it with a private token kind, replacing the generic `CustomToken`.
- **Parsing.** `Event::Start(SyntaxKind)` and the sink are already opaque to kinds, so the engine emits whatever the spec says: a core kind for a role, a registry number for a private kind.
- **Registry.** Private names get numbers from `CORE_END` in declaration order when the dialect is built; `dialect.node_kind(name)` and `dialect.kind_name(kind)` convert. The same spec always yields the same numbers.
- **Consequences to accept.** `Parse` carries its `Dialect`; typed AST casts for private kinds take the dialect; plain `Debug` prints `Ext(n)` for private kinds; serialisation is by name. Roles are the same kind in every dialect, so one lint covers QUALIFY everywhere.

### Engine guarantees

Provided by the engine, so a spec author cannot get them wrong:

- **Ordered slots, at most once each.** A repeated clause is `ParseErrorKind::DuplicateClause` with a related span at the first; a clause before its predecessor is `ClauseOutOfOrder { clause, must_follow }`. Both point at exact tokens.
- **Dispatch by a short fixed lookahead (at most two tokens).** `GROUP BY` and `GROUP BY ALL`, or `FOR UPDATE` and `FOR SHARE`, are distinguished by the second word instead of being rejected as conflicts.
- **Always consumes at least one token, balanced events, typed errors** ("expected `ROWID`").
- **Recovery sets are derived from the spec**: every clause's leading words are synchronisation points, so syntax and recovery cannot disagree.

`build()` rejects, with a message that names the problem: a word a rule uses that the dialect did not declare, two forms not distinguishable within two tokens, an unknown level, a precedence cycle, an unknown primitive, a role used where it does not fit, and a duplicate node name.

### Rust extensions (tier 3), by name

The dialect crate has no behaviour. A rule can say `Extension("insert_or_replace")`, which only *names* a hook. The traits live in `chronicle-parser`:

```rust
pub trait Extension: Send + Sync { fn parse(&self, p: &mut dyn ParserApi) -> Result<(), ParseError>; }   // `at` is derived from the rule's declared leading word
pub trait ParserApi { /* start/finish, bump, bump_as, expect_word, error(expected), expr, name, query, table_reference */ }
// the host registers implementations when it builds a session:
let frontend = Frontend::new(dialect).with_extension("insert_or_replace", Arc::new(InsertOrReplace))?;   // Err if the spec names one that is missing
```

A Rust dialect crate ships `spec()` and `extensions()`. A TOML dialect can reference an extension that the host provides. The engine checks after each call that the position advanced and events balance, so a buggy extension cannot hang the parser; an extension panic is not caught by default.

### A brand-new flavour in TOML (illustrative, not a frozen format)

```toml
[dialect.flux]
extends = "standard"
reserve = ["QUALIFY"]
non_reserved = ["SAMPLE"]
token_forms = [{ name = "stage", prefix = "@" }]

[[operator_level]]
name = "pipe"
binds_tighter_than = "additive"
assoc = "left"
operators = [{ form = ["|>"], kind = "infix", node = "PipeExpr" }]

[[operator]]
level = "comparison"
form = ["IS", "NOT", "DISTINCT", "FROM"]
kind = "infix"

[[select_clause]]
after = "having"
role = "window_filter"
rule = 'QUALIFY expr'

[[table_source]]
node = "StageReference"
rule = '@stage'

[[statement]]
node = "PragmaStatement"
rule = 'PRAGMA qualified_name [ "=" literal ]'
```

Rule strings use a small notation. A loader parses it into the same `Rule` data, and the Rust builder uses combinators; both produce identical specs. Loading needs `serde` and `toml`, **which need approval** (see the dependencies table) before any code uses them.

### Changes to existing code

- `Expectation` becomes owned with `Word(Box<str>)`: 34 uses in 9 files; `expected()` returns `Option<&Expectation>`; about 13 test assertions change.
- `grammar/select.rs`: the hard-coded QUALIFY code and `parse_extension_clauses` are replaced by the slot engine; `grammar/from.rs`: the stage arm is replaced by the table-source rules.
- `SyntaxKind::QualifyClause` is renamed `WindowFilterClause` (a role). `SyntaxKind::StageReference` and `CustomToken` are removed in favour of private kinds. `NODE_KIND_OWNERS` lists roles under the owning grammar module and private kinds under "dialect".
- `Dialect` becomes a handle to a compiled spec (words table, binding powers, slot lists, kind registry). `Parse` carries it.
- `ParseErrorKind` gains `DuplicateClause` and `ClauseOutOfOrder`.
- **W6 reads its operator table from the spec**, including the standard levels, which are defined in the standard spec rather than a Rust `match`.

### Order of work

1. Owned `Expectation` (mechanical; unblocks everything).
2. The spec model in `chronicle-dialect`: operators (levels, relative placement), ordered clause slots, roles, token forms, validation, compiled tables. No parser use yet.
3. The clause slot engine; QUALIFY re-expressed as a `WindowFilter` role clause; the hard-coded code deleted.
4. Table sources and token forms; the private-kind registry; `Parse` carries the dialect; `StageReference` and `CustomToken` removed.
5. **W6** with the spec-driven operator table; tests with a dialect that adds `->` and `IS DISTINCT FROM` and a new precedence level.
6. Named Rust extensions and the `Frontend` session; a test-only extension and the bad-extension guards.
7. The TOML loader and rule notation (after dependency approval), and the `dialect_cases!` conformance harness.
8. The SQLite example dialect, once the Snowflake POC has proved the API.

Steps 1 to 4 land before W6 and W7 add more node kinds and clauses.

### Open points

- The initial role catalog (above is the minimum): which other constructs justify a role (lateral joins, `ILIKE`, cast forms).
- Whether the standard SELECT clause list moves into the base spec with W7 (recommended).
- The exact rule notation for TOML.
- Tie-breaking when two dialect levels are placed relative to the same level.
- Whether `Parse` equality should compare dialects.

### Deferred: rewrites, printing and optimisation (decided 4 December 2026: design later, constrain now)

Not designed; recorded so the dialect spec does not absorb it.

- **Rewrites do not run on the CST.** The CST is the lossless syntax layer. Optimisation belongs on the typed AST (W12), the bound model (W14) and, if Chronicle ever wants one, a logical plan.
- **Roles are the semantic vocabulary.** A rewrite handles `WindowFilter` once and covers QUALIFY in every dialect. Private kinds are opaque; a rewrite skips them unless the dialect supplies a *lowering* to roles and core kinds. A lowering is Rust code attached by name, like an extension; the spec only names it.
- **Two kinds of rewrite.** Source-to-source edits (lint autofix, formatting, rename) are text edits on CST spans, which preserves comments and layout and needs nothing from the dialect beyond the parse. Semantic rewrites (pushdown, CTE inlining) work on the bound model; emitting SQL again needs a per-dialect printer. The declarative parts of the spec can be run in reverse to print, and an extension that parses needs a paired `print` hook.
- **Rewrite rules stay in Rust at first.** A declarative pattern-to-replacement format is a separate design, not an extension of the dialect spec.
- **Open scope question:** engine implementers will often bring their own planner. Chronicle may stop at the bound model plus role semantics plus an edit API, leaving optimisation to engines.
- **Constraint on W9a-B now:** keep the role catalog deliberate and small, and keep the role versus private-kind distinction.

### W9a-B step 1 status (4 December 2026)

Done: `Expectation` is owned (no longer `Copy`), gains `Word(Box<str>)` for dialect words, and `ParseError::expected()` returns `Option<&Expectation>`. `Token(&'static str)` stays for core punctuation; it becomes owned when a spec can declare punctuation (step 2). All tests pass.

### W9a-B step 2 status (4 December 2026)

Done in `chronicle-dialect` (data and validation only; the parser does not use any of it yet):

- `spec`: `Role` (`WindowFilter`, `TableSource`), `NodeRef`, `Primitive`, `Rule` plus combinators, `ClauseSpec` with `Anchor`, `SourceSpec`, `TokenForm`, and the dispatch-key computation (at most two leading terminals).
- `operators`: `Level`, `Operator`, `Assoc`, `LevelPlacement`, `OperatorTable` with `longest_match` and compiled `Binding` powers. Standard levels, loosest first: or, and, not, comparison, additive, multiplicative, unary, cast (step 5 replaced the planned postfix level with an infix `::` cast level). **Deviation from `plan-precedence.md`:** it listed `NOT` as a tight unary operator; standard SQL has `NOT` looser than comparison (`NOT a = b` is `NOT (a = b)`), so it is its own level between `and` and `comparison`. W7 adds the multi-word predicates (`IS NULL`, `IN`, `LIKE`, `BETWEEN`).
- `Dialect`: `operators()`, `select_clauses()`, `table_sources()`, `token_forms()`, `private_kind(name)`, `private_kind_name(raw)`, `private_kinds()`, and the builder methods `token_form`, `operator_level`, `operator`, `select_clause`, `table_source`.
- `build()` rejects, each with its own `DialectError`: unknown level or clause, duplicate names, undeclared words, a role used in the wrong place, a rule that does not begin with a terminal, an unknown token form, bad punctuation, malformed operators, duplicate operators, ambiguous forms (same first two terminals), and too many levels.
- Decisions taken: levels placed against the same level apply in declaration order and the later one sits nearer the anchor; a longer form beats a shorter one that is its prefix (`LIMIT BY` over `LIMIT`); statements are deferred to W8; `PRIVATE_KIND_BASE` (1024) is checked against `SyntaxKind::CORE_END` by a parser test.
- The Snowflake POC now *declares* `QUALIFY` (role `WindowFilter`, after `having`) and `@stage` (private `StageReference`) through the public builder. The parser still hard-codes both until step 3 and step 4.
- Not done: `Token(&'static str)` in `Expectation` is still static; it becomes owned when the engine needs spec punctuation (step 3).

### W9a-B step 2 addendum: one rule traversal (4 December 2026)

`Rule::children` and `Rule::try_walk` (parents before children, stops at the first error) are the single traversal over a rule; `validate_rule` now uses it instead of its own recursion. `dispatch_keys` stays a hand fold because order matters (a sequence extends prefixes element by element). The step 3 engine interprets a rule by matching on it, which is not a walk. A visitor for scanner or lookahead was considered and rejected: the scanner is a stream function configured by data, and `Input::nth` makes lookahead free.

### W9a-B step 3 status (4 December 2026)

Done: the clause engine (`chronicle-parser/src/grammar/clauses.rs`). `select.rs` no longer mentions `QUALIFY`; after the core SELECT the engine reads `Dialect::select_clauses()`.

- Choice by up to two tokens of lookahead; the longest form that matches in full wins, and if none does a form whose first word matches is still chosen so the error says what it wanted next.
- `ParseErrorKind::DuplicateClause` and `ClauseOutOfOrder`, each with a related span (`RelatedKind::FirstClause`, `LaterClause`), codes `chronicle::parse::duplicate_clause` and `chronicle::parse::clause_out_of_order`, and labels.
- Rules are interpreted: `Word`, `Symbol`, `Token`, `Seq`, `Opt`, `OneOf`, `List`, and the primitives `Expr` (still name or literal until W6), `Name`, `QualifiedName`, `Literal`, `Query`, `TableReference`. `Extension` and `DataType` return an error naming what is missing (step 6 and W7).
- `Expectation::Token` is now owned and `Expectation::Named` carries a dialect's own description. `SyntaxKind::QualifyClause` is renamed `WindowFilterClause` (a role). `ClauseSlot` carries its precomputed dispatch keys.
- **Behaviour change, deliberate:** reserving `QUALIFY` no longer gives a dialect a QUALIFY clause. It has to declare one. This was the implicit coupling noted at the start of W9a-B, and the old runtime-dialect test asserted it; the test now asserts the new rule.
- Not done in this step: recovery stop-sets from the spec (W8), which clause words feed into; `@stage` is still hard-coded in `from.rs` (step 4).
- Tooling note: the repo is formatted with rustfmt `--edition 2024`. `cargo fmt` in the scratch workspace uses another edition and reorders imports across unrelated files, so format changed files with `rustfmt --edition 2024` instead.

### W9a-B step 4 status (4 December 2026)

Done. The Snowflake POC no longer has any privileged access: `QUALIFY` (role) and `@stage` (private kind) both come from its spec, and nothing in `grammar/` names either.

- **Table sources:** `from.rs` asks the engine (`grammar/engine.rs`, renamed from `clauses.rs`) for a dialect form before falling back to a name or subquery. Only a form that matches in full is chosen, so a table called `unnest` is still a name when the dialect declares `UNNEST(...)`; clauses still fall back to the first-word match for a better error.
- **Token forms:** `DialectBuilder::token_form(name, prefix)` replaces `parameter_prefix`, which is removed. Each form gets a private token kind named after it (`stage` gives `StageToken`), found from the token text by `Dialect::token_kind`. A prefix declared without a rule that uses it parses as a token but not as a table.
- **Kinds:** core `StageReference` and `CustomToken` are gone; `TableSource` (the role for a table source) takes slot 14 and `Error` is now 31. Core kinds are 32.
- **`Parse` carries its dialect:** `Parse::dialect()` and `Parse::kind_name(kind)` name private kinds; `SyntaxKind`'s own `Debug` still prints `Ext(n)`. `parse()` returns a bare `SyntaxNode`, which cannot know the dialect, so callers that want names use `parse_with_recovery`.
- Private kind numbers for the POC: `StageToken` 1024, `StageReference` 1025 (token forms are allocated first).
- The ownership test now ignores private kinds (they belong to the dialect) and has a fixture for the `TableSource` role.
- Resolved afterwards: `parse()` now returns `Result<Parse, ParseErrors>`, so the `Ok` value keeps its dialect (see the `parse()` note below).

### `parse()` returns `Parse` (4 December 2026)

`parse(source, dialect)` is now `Result<Parse, ParseErrors>` and `Parse::into_result` likewise: success still means no errors, but the tree stays paired with the dialect that names its private kinds. Callers take `.syntax()` for the Rowan tree. `Parse` is `#[must_use]`, so discarding a successful parse is a warning; use `let _ =` or `is_ok()`.

### W6 / W9a-B step 5 status (4 December 2026)

Done: the Pratt expression parser (`grammar/expr.rs`), driven entirely by `Dialect::operators()`.

- Select items and dialect clause rules (`Primitive::Expr`) now take full expressions. No operator, word or precedence number is in the parser; a dialect that adds a level, an operator, a multi-word form (`IS DISTINCT FROM`), a postfix operator or a private node kind changes how expressions parse with no parser change (tested).
- Standard precedence, loosest first: or, and, not, comparison (non-associative), additive, multiplicative, unary, cast. `NOT a = b` is `NOT (a = b)`. Chaining a non-associative operator (`a < b < c`) is `ParseErrorKind::NonAssociativeOperator` with the earlier operator as a related span.
- New core kinds `BinaryExpression`, `PrefixExpression`, `PostfixExpression`, `ParenthesizedExpression`. Names and literals stay single tokens. A parenthesised query inside an expression is the existing `ParenthesizedQuery`.
- **Deviation from the W6 design as written:** no `Marker`, `forward_parent` or `Tombstone`. The parser takes a `checkpoint()` before an operand and `start_at(checkpoint, kind)` wraps everything emitted since in a node (it inserts a `Start` there and pushes the `Finish`). Only the operand's own events shift, no other checkpoint is held across the insertion, and the sink needed no change. A test run with the `Finish` removed fails four tests; the bug was hidden at first because the driver closes unbalanced nodes at the end, so the nesting tests (`1 - 2 - 3`) are what pin it.
- **Deviation from `plan-precedence.md`:** `::` is the tightest infix operator (a `cast` level) rather than a postfix operator, because its right side is a type. Until W7 adds data types that side is parsed as a name. Postfix operators remain supported for dialects.
- Not done, deliberately: function calls and qualified names (W7); `IS NULL` and `[NOT] IN/LIKE/BETWEEN` (the multi-word predicates, which are table entries plus the second operand of `BETWEEN`, W7); symbolic operators outside the scanner's inventory (`->`, `|>`), which the scanner would split into separate tokens, so they wait for W10.
- `parse` versus `parse_with_recovery`: after `parse` began returning `Parse`, the two differ only in errors. `parse_with_recovery` always returns the (partial) tree with every error; `parse` is `parse_with_recovery(..).into_result()`, which returns the same `Parse` when there are no errors and otherwise only the errors. It is a convenience for `?` and can be removed without losing anything.


### W7 slice 1 status (4 December 2026): names, paths, aliases

Done, with the tidy-ups before it (`76de45a`, `58e9ce4`) and the nesting limit and facade re-exports (`b9ab157`):

- **Nesting limit.** `Parser::nested` counts depth (limit 256, parentheses, subqueries, prefix and right-associative chains) and fails with `ParseErrorKind::NestingTooDeep`, code `chronicle::parse::nesting_too_deep`. Tests parse 100,000 nested constructs without a crash and stay lossless.
- **Facade.** `chronicle::spec` and `chronicle::operators` re-export the dialect authoring vocabulary; a doc test builds a dialect from `chronicle::` paths only.
- **New core kinds** `Path`, `NameRef`, `Name`, `ColumnRef`, `Alias`, `QualifiedStar` (36 to 41). `NameRef` is a use, `Name` a definition (alias, CTE name). A column in an expression is `ColumnRef { Path { NameRef (. NameRef)* } }`; a table is `Path` inside `TableReference`; `t.*` is `QualifiedStar`.
- **Aliases** on select items and tables, with or without `AS`. A bare alias must not be a word the dialect reserves (the 376-word list, not the smaller name-reserved list) and must not begin a select clause, so `FROM t UNION`, `a AND b` and `FROM t QUALIFY x` keep working. `x t` and `FROM t junk` are now valid aliases, so tests that used them as stray tokens use `AS u junk`.
- **Core clauses have dispatch keys** (they had none), so a repeated `FROM` is a `DuplicateClause` error and the clause engine knows `WHERE`, `GROUP BY`, `HAVING`, `WINDOW`, `ORDER BY` and `LIMIT` begin something.
- 149 tests pass, no warnings.

Not done (next slices): function calls and `ArgList`, `[NOT] IN/LIKE/BETWEEN/IS NULL`, data types for `::`, `WHERE`/`GROUP BY`/`HAVING`/`ORDER BY`/`LIMIT` as clauses from the spec, joins and comma-separated tables, the CTE column list, `DISTINCT`/`ALL` on SELECT.


### W7 slice 2 status (4 December 2026): calls, predicates, data types

Done (all driven by the dialect spec, nothing hard-coded in `expr.rs`):

- **Function calls.** A name followed by `(` is `CallExpr { Path, ArgList }`; otherwise `ColumnRef { Path }`, decided with `start_at` after the path is parsed. `ArgList` takes nothing, `*`, `[DISTINCT | ALL] expr {, expr}`, or a subquery (so `EXISTS (SELECT ...)` parses as a call).
- **Rows.** A parenthesised expression may hold several comma-separated expressions, so `(a, b) IN ((1, 2))` and `IN (1, 2)` parse.
- **Standard predicates as table entries.** New levels `is` (looser than comparison) and `predicate` (between comparison and additive): `IS NULL`, `IS NOT NULL` (multi-word postfix, now allowed), `IS [NOT] DISTINCT FROM`, `[NOT] IN`, `[NOT] LIKE`, `[NOT] BETWEEN ... AND ...`. Grouping follows common SQL: `a = b IS NULL` is `(a = b) IS NULL`; `a + 1 IN (2)` is `(a + 1) IN (2)`.
- **Three-operand operators.** `Operator::then(form)` gives an infix operator a third operand after a separator (`BETWEEN x AND y`); its node is the new core kind `TernaryExpression`. A missing separator is `UnexpectedToken` expecting `AND`. Validated when the dialect is built.
- **Typed right operand.** `Operator::right_operand(Primitive)` says the right side is not an expression; `::` uses `DataType`. New core kind `DataType { Path [ ( number, ... ) ] }`, new `NamePosition::DataType`.
- New core kinds `TernaryExpression`, `CallExpr`, `ArgList`, `DataType` (42 to 45). 157 tests pass, no warnings.

Not done: `CAST(x AS t)`, `CASE`, `EXTRACT`/`SUBSTRING ... FROM` and other functions with special argument syntax, `IS TRUE/FALSE/UNKNOWN`, `ESCAPE` on `LIKE`, `SIMILAR TO`, `ANY/ALL (...)`, interval and typed-literal forms, window functions (`OVER`), multi-word and array data types (`double precision`, `int[]`). Next slices: `WHERE`/`GROUP BY`/`HAVING`/`ORDER BY`/`LIMIT` from the spec, joins and comma-separated tables, the CTE column list, `DISTINCT` on `SELECT`.


### W7 deferred items and why (4 December 2026)

Left out of slices 1 and 2, with the reason, so the next slices are chosen on purpose:

| Item | Why deferred | What it needs |
|---|---|---|
| `CAST(x AS t)`, `EXTRACT(f FROM x)`, `SUBSTRING(x FROM a FOR b)`, `TRIM(BOTH x FROM y)`, `CASE ... END`, `INTERVAL`, `ANY/ALL (...)` | Each has its own argument grammar. Hard-coding them in `expr.rs` would break the rule that the parser holds no SQL words | **Rule-described expression forms:** a dialect declares an expression or function form with the `Rule` vocabulary (`seq`, `word`, `expr`, `data_type`), chosen by the same dispatch keys as clauses. Build it once, then express all of these through it |
| `IS TRUE/FALSE/UNKNOWN`, `SIMILAR TO` | Cheap table entries; left to keep the standard set small | Add to the `is` and `predicate` levels |
| `LIKE ... ESCAPE` | `Operator::then` is mandatory | An optional third operand |
| `OVER (...)`, window frames | Needs `WINDOW` and frame clauses | After the core clauses, as a rule-described form |
| Multi-word and array types (`double precision`, `int[]`) | Which words continue a type name is dialect-specific | A type catalog in the dialect spec |
| Typed literals (`DATE '2024-01-01'`) | Literals are single tokens until the lexer options (W10) | W10, or a rule-described form |
| Set-operator precedence (`INTERSECT` tighter than `UNION`) | Flat loop kept from the first version | Table-driven or two-level loop; add a test |

**Order from here:** (1) core clauses from the spec: `WHERE`, `GROUP BY`, `HAVING`, `WINDOW`, `ORDER BY`, `LIMIT`, and `DISTINCT` on SELECT; (2) rule-described expression forms; (3) joins and comma-separated tables; (4) CTE column list and `MATERIALIZED`; (5) set-operator precedence; then W8.


### W7 slice 3 status (4 December 2026): core clauses from the spec

Done:

- **The standard dialect now declares its clauses.** `where`, `group_by`, `having`, `order_by` and `limit` carry a `Rule` and a core `Role` (`Where`, `GroupBy`, `Having`, `OrderBy`, `Limit`) and are interpreted by the same engine as `QUALIFY`; `core_clause` in `chronicle-dialect/src/spec.rs` holds the grammar, so a dialect can see and mirror it. `from` stays core code (it is parsed before the engine runs) and `window` has no rule yet. New core kinds `WhereClause`, `GroupByClause`, `HavingClause`, `OrderByClause`, `LimitClause`, `SortItem` (46 to 51).
- **`Rule::Node(NodeRef, rule)`** (combinator `spec::node`) wraps part of a rule in a node. Order-by items are `SortItem { expr [ASC | DESC] [NULLS FIRST | LAST] }`. A role used inside a rule must fit `Place::InsideRule`; a private name is allocated a kind; both checked when the dialect is built.
- **Rule words are keyword tokens in the tree** (`bump_as(Keyword)`) whether or not the dialect reserves them, so `NULLS` is a `Keyword`, not an `Identifier`.
- **`SELECT [DISTINCT | ALL]`** in the select core.
- `LIMIT expr [OFFSET expr]`. `check_dispatch` no longer compares the core clauses with themselves. Out-of-order and repeated core clauses are `ClauseOutOfOrder` / `DuplicateClause`.
- 163 tests pass, no warnings.

Not done: `WINDOW` (with window functions), standalone `OFFSET`, `FETCH FIRST`, `GROUP BY ALL/ROLLUP/CUBE/GROUPING SETS`, `DISTINCT ON`, `ORDER BY` of set operations (a clause after `UNION` currently belongs to the last select). Next: rule-described expression forms, then joins.


### W7 slice 4 status (4 December 2026): rule-described expression forms

Done:

- **Expression forms are spec data.** `FormSpec { name, node, rule }` (builder `expression_form`, accessor `Dialect::expression_forms`) declares an expression chosen by the words it begins with, using the same `Rule` vocabulary and the same two-token dispatch as clauses and table sources. The engine tries a form before a name, and only a form that matches in full is chosen, so `cast` or `extract` alone is still a column name; `cast(` begins the form.
- **The standard dialect declares `CAST(x AS type)`, `CASE [x] WHEN ... THEN ... [ELSE ...] END` and `EXTRACT(field FROM x)`** (`core_forms` in `chronicle-dialect/src/spec.rs`), with new roles `Cast`, `Case`, `Extract`, `WhenBranch` and core kinds `CastExpr`, `CaseExpr`, `WhenBranch`, `ExtractExpr` (52 to 55). A form takes precedence over a call of the same name once its second token matches (`extract(a)` is an error expecting `FROM`).
- **`Rule::Many(rule)`** (`spec::many`): zero or more repetitions; the repeated rule must begin with a terminal, checked when the dialect is built.
- **Optional third operand:** `Operator::then_optional(form)`; `a LIKE b ESCAPE c` is a `TernaryExpression`, `a LIKE b` stays binary. `IS [NOT] TRUE/FALSE/UNKNOWN` (postfix) and `[NOT] SIMILAR TO` are table entries.
- `CASE`, `WHEN`, `THEN`, `ELSE` and `END` are now reserved as names (they were being read as columns, which made `CASE WHEN` ambiguous).
- Duplicate form names and forms that are ambiguous with each other are rejected at build time. 169 tests pass, no warnings.

Not done (still deferred): `INTERVAL '1' DAY` (the word is a legal column name, so the form needs a literal-aware dispatch terminal), `ANY/ALL (...)` (a quantifier on a comparison operator, not an atom), `OVER (...)`/`WINDOW`, `TRIM(BOTH ... FROM ...)`, `SUBSTRING(... FROM ... FOR ...)`, `POSITION(a IN b)` (all are expressible as forms now; they need the words declared and tests), multi-word and array types. Next: joins and comma-separated tables, then the CTE column list, set-operator precedence, then W8.


### W7 slices 5 and 6 status (4 December 2026): joins, comma-separated tables, CTE columns

- **Joins are spec data.** `join_form(FormSpec)` (accessor `join_forms`) declares a join by the words it begins with. The standard form (`core_joins`) is `[NATURAL] [INNER | LEFT | RIGHT | FULL [OUTER] | CROSS] JOIN table_reference [ON expr | USING (names)]`, as `JoinClause { ..., JoinOn | JoinUsing }`. `FROM a, b` and joins are siblings in `FromClause`, in the order written. A dialect adds `ASOF JOIN` without touching the parser; a join's first word is never taken as a table alias (`at_join`), but a word that follows the table inside the form (`MATCH_CONDITION`) must be reserved by the dialect or it reads as an alias.
- **CTE column lists** (`CteColumnList` of `Name`s) and `[NOT] MATERIALIZED` (keyword tokens).

### W8 status (4 December 2026): statements and recovery

**W8a.**
- The root is a list of statements (`grammar/statement.rs`). Semicolons are children of the root, empty statements are allowed, and an empty file is valid (it was an error before; a SQL file with no statements is not a mistake).
- A statement is a form the dialect declares or a query. `statement_form(FormSpec)` (accessor `statement_forms`) declares one; the standard dialect declares `CREATE [OR REPLACE] [TEMP[ORARY]] TABLE | VIEW name [(columns)] AS query` as `CreateStatement`. New rule primitives `DefinedName` and `DefinedPath` produce `Name` nodes (definitions) rather than `NameRef`. `Expectation::Statement` replaces `QueryStatement`, and `StatementEnd` (`;` or end of input) replaces `EndOfInput`.
- Deleted: the `statement_terminator` flag (W19 A10) and the pre-check in `parse_query_statement` (B14).

**W8b.**
- `Parser::guard(Recover, stop, inner)` runs a construct, and on error records it, closes the nodes the error left open, and skips to a stop into one `Error` node. `Recover::Item` (select items; does not force progress), `Recover::Clause` (clauses; forces progress, tracks parentheses) and `Recover::Statement` (to the next `;`). An unmatched `)` ends a skip only when some enclosing production opened a parenthesis (`Parser::parens`). Stop sets come from the dialect: `at_clause_boundary` uses the clause slots, so a dialect's clauses are boundaries automatically.
- Termination argument is in the doc comments of `guard` and `parse_statements`; a test parses every pair and triple of 22 hostile token pieces (over 20,000 inputs) and checks it ends and stays lossless.
- All four plan inputs behave as specified, with one deviation: `SELECT (1 + FROM t` reports the missing expression but not also the missing `)`, because recovery stops at the first reliable anchor (`FROM`) instead of reconstructing the open parenthesis.
- Deleted: `consume_remaining_as_error` (B12), the depth-recount loop (B11, replaced earlier by `open_nodes`).

### W19 groups B and C status (4 December 2026)

| Item | Status |
|---|---|
| B1 to B3, B6, B7, B8, B10 | Done earlier in M0/M1 (scanner and lexer facts, `Input`, typed errors, `is_clause_reserved` gone, `Custom` tokens through `token_form`). |
| B4, B5, B16 | Done in W3 (`Input` cursor, trivia in the sink, tokens classified once per use through the dialect). |
| B9 | Done: `bump_name_or_literal` and the single-token operand were removed with the expression parser. |
| B11, B12, B14, B15, A10 | Done in W8 and W7 slice 2 (see above). |
| B13 | Done (`Dialect: FromStr`). |
| C1 | Done: `QueryPrimary` is gone; an operand is a `Select` or a `ParenthesizedQuery`. |
| C2 | Done: `SelectStatement` and `SelectCore` are one `Select` node. |
| C3 | Done: set operations are binary `SetOperation { left, operator, right }` nodes; `INTERSECT` binds tighter than `UNION` and `EXCEPT`; a lone `SELECT` has no wrapper. `QueryExpression` is gone. |
| C4 | Done: one `ParenthesizedQuery` for CTE bodies and subqueries. `QueryStatement` is now `Query` (it is also the nested form). |

For `SELECT x` the tree is now `Root > Query > Select > SelectList > ...`, three levels before the first token instead of five. Core kind numbers were renumbered contiguously (59 kinds).

### M2 Grammar status (4 December 2026)

M2 is complete: W6 (expressions), W7 (names, paths, aliases, calls, predicates, data types, core clauses, expression forms, joins, CTE columns), W8 (statements and recovery) and W19 groups B and C. 188 tests pass, no warnings. Known gaps carried forward: `WINDOW`/`OVER`, `INTERVAL`, `ANY/ALL`, `TRIM`/`SUBSTRING`/`POSITION` forms, multi-word and array types, `ORDER BY`/`LIMIT` applied to a whole set operation, DML statements (`INSERT`, `UPDATE`, `DELETE`) and richer DDL, a `)` missing after an expression error, and strict name acceptance. Clippy and Bazel have still not been run. The next milestone is M3 (W9, W10).

## M6 and M7: catalog, lineage, auth and connectors (after a complete, working engine)

Decided 4 December 2026. Milestone order revised 4 December 2026: M6 is catalog and lineage, M7 is auth and connectors, M8 is lint and LSP. None of M6 and M7 starts until M0 to M5 and M2.5 are done and the engine is valid and complete; each item then adds a capability on top of it. Each is its own crate, and each new dependency or use of credentials needs the user's approval first.

| Crate | Purpose | Needs |
|---|---|---|
| `chronicle-catalog` | Types only, no I/O: statements, tables, columns, data types, DDL and coarse statistics, with a manifest format that serialises them | binder (W14), `chronicle-ast`, `chronicle-types` |
| `chronicle-lineage` | Lineage graphs and relationships between statements in a workspace; statement-level first, column-level once the binder resolves columns | binder, `chronicle-catalog` |
| `chronicle-auth` | Credentials, authentication and authorisation for sources; the only crate that handles secrets | none of the above |
| connector crates (one per source: Postgres, BigQuery, Athena, Iceberg over S3 or GCS, Bigtable) | Collect table DDL, some column statistics and lineage into the manifest, behind one trait so no core crate depends on a database driver | `chronicle-catalog`, `chronicle-auth` |

Constraints: the manifest holds schema and coarse aggregates (null fraction, distinct-count estimate) only, never row values; credentials are supplied by the user's environment and never read or printed by tooling; the BigQuery reusable-column-alias feature (resolution order as dialect data, left-to-right alias scope in the select list and `WHERE`, lint rules for its documented limits) is a binder item in W14.

## M2.5 Typed foundations (decided 4 December 2026)

Why: a review of M2 found invariants kept in strings, flags and hand lists, a CST with no typed layer, and parser code that contradicts the "no SQL words for dialect-extensible constructs" rule. Corrections to earlier claims are recorded in `plan-precedence.md`. Steps, one commit each:

1. **Exhaustive spec enums** (done, `c288158`): `#[non_exhaustive]` removed from `Role`, `NodeRef`, `Primitive`, `Rule`, `Anchor`; the engine's wildcard arms deleted; `Role` and `Primitive` declared once by `catalog!`.
2. **Typed names and positions:** one name primitive carrying shape (single or path), role (use or define) and position; `Expectation::Named(String)` uses become variants.
3. **Typed keys, not strings:** clause, source, form and level keys; no `== "from"` or `== "comparison"`; spec leaves become newtypes; `CORE_SELECT_CLAUSES` and `NODE_KIND_OWNERS` stop being hand lists; tuples become structs.
4. **Sum-type operators:** `OperatorForm` replaces the `then`/`then_optional`/`right` flags; `Level` is an opaque id.
5. **Spec-driven query words:** `WITH`, `RECURSIVE`, `MATERIALIZED`, `DISTINCT`/`ALL` and the set-operator table move into the dialect spec.
6. **`SyntaxKind` decision:** `enum { Core(CoreKind), Dialect(u16) }` against the newtype.
7. **Typed AST in a new `chronicle-ast` crate** (this is W12, moved forward): `AstNode: Sized`, generated structs per core kind, closed enums with an explicit `Other` variant, `ParserExtension` as an object-safe trait.
8. **Data types**, in this order, each with its own tests: (a) the logical type first, as a standalone ADT in a new `chronicle-types` crate with no parser dependency (`Int { bits }`, `Decimal { precision, scale }`, `String`, `Array(Box<_>)`, `Struct(fields)`, …; a new variant is a compile error at every match); (b) the dialect declares its types as spec data: spellings (including multi-word such as `DOUBLE PRECISION`), parameters (`NUMERIC(10, 2)`), array and struct forms (`ARRAY<T>`, `STRUCT<a INT64>`), each mapped to a logical type; (c) the parser reads those declarations into the existing `DataType` node; (d) the typed AST's `DataType` converts to the logical type. The syntax node records what was written and the logical type records what it means, so they stay separate layers; designing the logical type first keeps the parser and the later catalog and connectors on one model. The earlier wording that this avoids "designing it twice" was a weak argument; the real constraint is only size.
9. **Verify the unverified:** the builder is the only way to get a `Dialect`; measure `Dialect::rule` lookup and `start_at`; clippy if a matching toolchain exists, otherwise reported as unrun.
10. **Decision record** in `plan-precedence.md`.

## M2.6 Grammar completion (decided 4 December 2026)

Runs after M2.5, because M2.5 changes how constructs are declared and most of these become spec data instead of engine code. Closes the "known gaps carried forward" from M2 so the engine is complete before M3 and M6 (the catalog and lineage build on DML and column-level DDL). One commit per item:

1. **Windows:** `OVER (...)`, the `WINDOW` clause, partition, order and frames; makes `QUALIFY` meaningful.
2. **`ANY` / `ALL` / `SOME`** as operator-table entries.
3. **`TRIM`, `SUBSTRING`, `POSITION`, `OVERLAY`** as rule-described expression forms.
4. **`ORDER BY` and `LIMIT` on a whole set operation:** a clause slot on `SetOperation`, not only `Select`.
5. **DML:** `INSERT`, `UPDATE`, `DELETE`, `MERGE` as dialect-declared statements.
6. **Richer DDL:** `CREATE TABLE (columns, constraints)`, `ALTER`, `DROP`.
7. **Recovery:** report the missing `)` as well as the missing expression in `SELECT (1 + FROM t`.
8. **Strict name acceptance:** decide the policy for the 27-word name-reserved list versus the 376-word list, then enforce it.

Moved to M3 because they need W10 lexer capabilities: `INTERVAL` and typed literals, dialect operators such as `->` and `|>`, `STRUCT` literals.

**Status (4 December 2026): complete.** Items 1 to 6 are in `completed.md`. Item 7: `Parser::delimited` now reports the failed contents and then the missing closer when recovery will not stop at one (`SELECT (1 + FROM t` gives two errors). Item 8 decision: the default stays the small `NAME_RESERVED` list, so `date`, `user` and `value` are accepted as names; a dialect that wants strictness calls `reserve`, and a check against the full SQL reserved list is a lint rule in M8. Reason: a parser that rejects `SELECT date FROM t` fails valid input on engines that allow it, and the strict list is advice, not syntax.

**Grammar limits (4 December 2026, before M3):** closed; the `T[]` suffix works wherever `subscripts` is on, which is the standard default (M3 slice 1, later reworked into `identifier_quotes` and `subscripts`). See `completed.md`.

**Parked (4 December 2026): everything in this file about a TOML dialect format, a `chronicle.toml` config, a rule-notation parser and `--format json` output.** Dialects are defined with `Dialect::builder`. Where a section below describes a TOML or JSON form, read it as a design sketch that is not scheduled; the builder equivalent is the plan.
