# Proposal B: no glued token, a token form is grammar

## 1. Summary

Delete the gluing step and `TokenKind::Custom`. `@` and `stage` stay the two tokens the lexer already makes, and the grammar engine recognises a token form as a prefix symbol directly followed by a clean word, with adjacency read from the two spans. The parse wraps both tokens in a dialect-allocated node (`StageName`) instead of minting one custom-kind token. The form stops being a name looked up by its prefix character: it becomes a typed rule, `Rule::Prefixed { prefix, node }`, so which form you have comes from where the grammar is, not from the text. I think this direction is right. The main thing it costs is that a dispatch terminal can now span two tokens, and that cost is contained in `choose` and one hook method.

## 2. Types and grammar, before and after

Before (today):

```rust
// chronicle-lexer/src/lib.rs
pub enum TokenKind { /* ... */ Punctuation, Unknown,
    /// Parser-adapter extension token; the context-free lexer does not emit it.
    Custom }

// chronicle-dialect/src/spec.rs
pub struct TokenForm { pub name: Name, pub prefix: char }       // kind_name() = "StageToken"
pub enum Rule     { /* ... */ Token(Name), /* ... */ }           // links to a TokenForm by name
pub enum Terminal { Word(Word), Symbol(Symbol), Token(Name), Literal }

// chronicle-dialect/src/dialect.rs
fn is_word_prefix(&self, text: &str) -> bool;    // any form's prefix
fn token_kind(&self, text: &str) -> Option<u16>; // first form whose prefix starts `text`

// snowflake.rs
.token_form(name!("stage"), '@')
.table_source(SourceSpec::new(name!("stage_reference"),
    NodeRef::Private(node_name!("StageReference")), spec::token(name!("stage"))))
```

After:

```rust
// chronicle-lexer/src/lib.rs: `Custom` removed. `Token::new` becomes pub(crate),
// since its only outside caller was the glue (input.rs:152). Nothing outside the
// lexer can make a token with an invented extent any more.
pub enum TokenKind { /* ... */ Punctuation, Unknown }

// chronicle-dialect/src/spec.rs
pub enum Rule {
    /* ... */
    /// `prefix` written directly before a clean word, with nothing between them
    /// (`@stage`). Parsed as a `node` holding the prefix and the word as an identifier.
    Prefixed { prefix: char, node: NodeRef },
    /* ... */
}
pub fn prefixed(prefix: char, node: NodeRef) -> Rule;

/// A terminal is matched by shape. A prefixed form's shape is its prefix plus an
/// adjacent word, so it is two tokens wide.
pub enum Terminal { Word(Word), Symbol(Symbol), Prefixed(char), Literal }
impl Terminal {
    /// How many significant tokens the terminal covers.
    pub fn width(&self) -> usize { match self { Self::Prefixed(_) => 2, _ => 1 } }
}

// TokenForm, Construct::TokenForm, DialectError::UnknownTokenForm,
// Dialect::token_forms/token_kind and the builder's .token_form(..) are deleted.
// The prefixes become derived data, collected once when the dialect is built:
// SyntaxConfig::prefixes: Vec<char>  (every prefix of every Rule::Prefixed).
fn declares_punctuation(&self, text: &str) -> bool;   // replaces is_word_prefix

// chronicle-syntax: one new core kind, for declared punctuation that has no core meaning.
core_kinds! { /* ... */ Punctuation, /* ... */ }

// snowflake.rs
.table_source(SourceSpec::new(name!("stage_reference"),
    NodeRef::Private(node_name!("StageReference")),
    spec::prefixed('@', NodeRef::Private(node_name!("StageName")))))
```

The tree for `FROM @stage` goes from
`StageReference > Token(StageToken "@stage")` to
`StageReference > StageName > [Token(Punctuation "@"), Token(Identifier "stage")]`.

Why `Rule::Prefixed` and not a two-token `Rule::Token(Name)` that still points at a
`TokenForm`: once the form is grammar, nothing outside the rule needs to know about it. The name
link `Rule::Token(name) -> TokenForm` is a string-named link of the kind D73 rules out ("with no
string-named links"), and it is the reason `UnknownTokenForm` exists. A rule that carries its
prefix and node makes the illegal state (a rule naming a form that does not exist) impossible to
write. `StageName` is registered like any other `NodeRef::Private` inside a rule (syntax.rs:617
gains one arm). I'd keep the word "token form" only in the glossary, as prose for "prefix plus
adjacent word".

## 3. How each consumer changes

**retokenize (input.rs:137).** It keeps one job: punctuation the dialect does not declare becomes
an unexpected-character token. The `peekable` lexer, the `next_if` adjacency test, the slicing of
`text` and `Token::new` all go away. I'd rename it `interpret_punctuation`.

```rust
lexer.map(|token| match token.kind() {
    TokenKind::Punctuation if !dialect.declares_punctuation(token.text) => unexpected_character(token),
    _ => token,
}).collect()
```

A declared `@` reaches the grammar as a clean `Punctuation` token. `@` on its own (`FROM @`) or
followed by a gap (`@ stage`) is no longer a lexical error. It becomes a grammar error at `@`
(see "Error messages" below). ANSI still declares no `@`, so `FROM @stage` under ANSI still
reports "unexpected character" at the `@` (tests.rs:197-203 do not change).

**Input::syntax_kind (input.rs:85).** The `Custom` arm and the call to `dialect.token_kind(text)`
are removed. `TokenKind::Punctuation` maps to `SyntaxKind::Punctuation` (after retokenize, only
declared punctuation can still be `Punctuation`). `Unknown` stays `Error`. Nothing here reads
text to choose a kind.

**FoundToken::describe (error.rs:148).** The `Custom` variant, its early return and its Display
arm are deleted. `SyntaxKind::Punctuation` joins the `Symbol` arm, so `SELECT @stage` reports
"expected an expression, found `@`", with the span on `@`. That is accurate: the parser stopped
at `@`, not at a token it chose to hide. If keeping a "dialect-specific" message matters, the
other option is `FoundToken::Prefixed(char)`, chosen in `Parser::error` by checking
`at_prefixed(0)`. I'd not do that until a real message needs it.

**Engine (engine.rs).** `at_token_form` and `is_token_form` (lines 458-480) become one function:

```rust
fn at_prefixed(parser: &Parser<'_>, offset: usize, prefix: char) -> bool {
    let (Some(head), Some(word)) = (clean_token(parser, offset), clean_token(parser, offset + 1))
        else { return false };
    head.kind() == TokenKind::Punctuation
        && head.text.chars().eq([prefix])
        && word.kind() == TokenKind::Word
        && head.span.end() == word.span.start()
}
```

- `starts` (`Rule::Prefixed`) calls `at_prefixed(parser, 0, prefix)`. That is two tokens of
  lookahead, which `Input` already allows because every token is lexed up front.
- `parse_rule` does `start(node_kind(node)); bump_as(Punctuation); bump_as(Identifier); finish()`.
  `bump_as(Identifier)` means `@select` is a stage named `select`, not a keyword. That matches
  today's single-token behaviour.
- On failure it still reports `Expectation::Named("a `@` name")` (engine.rs:556-566), but it can
  now read the prefix straight from the rule instead of searching `token_forms` by name.

**Trivia between the two tokens.** Significant tokens skip trivia, so any whitespace or comment
between `@` and the word leaves a gap in the spans, and `@/*x*/stage` and `@ stage` do not match.
That is the same check today's glue makes (input.rs:149), done in the grammar instead. Because the
two tokens are always adjacent, the sink's trivia policy (tree.rs: trivia before a node belongs to
the parent) puts nothing inside `StageName`.

**Dispatch (`choose`, engine.rs:401; `dispatch_keys_of`, spec.rs:1243).** `dispatch_keys_of`
gains `Rule::Prefixed { prefix, .. } => extend(prefixes, Terminal::Prefixed(*prefix))`.
`LOOKAHEAD` stays at 2 *terminals*. `choose` counts terminals and tokens separately:

```rust
let mut at = first.width();
let matches = rest.iter().all(|t| { let ok = matches_terminal(parser, at, t); at += t.width(); ok });
```

`matches_terminal` (engine.rs:432) changes `Terminal::Token(name)` to `Terminal::Prefixed(p)`,
which calls `at_prefixed` and no longer looks anything up. At most this looks 4 tokens ahead.
`alternatives()` needs no change. In expectation.rs:67, `Terminal::Prefixed(p)` displays as
"a `@` name".

**Hooks (hook.rs:176).** `ParserApi::eat` bumps once for `Symbol | Token | Literal`, so a prefixed
terminal would leave the word behind. `HookEngine` gains `fn bump_prefixed(&mut self)` (bump the
prefix as `Punctuation`, then the word as `Identifier`), and `eat` gives `Terminal::Prefixed` its
own arm. The hook wraps a node itself with `p.wrap`. `HookCx::at` is unchanged because it already
goes through `matches_terminal`. `ExtensionContext::peek_text(offset)` now sees `@` and `stage`
at separate offsets. No extension depends on that today.

**Lowering (chronicle-ast lower.rs).** No code changes. `DialectNodes::outermost` (lower.rs:131)
finds `StageReference` first. Its `text_range` still covers `@mystage`, so
`a_dialect_table_source_is_named` (lower.rs:1242) still passes. `added_constructs` lists
constructs, not forms, so `StageName` is not reported on its own. The later `@stage` `Extension`
lowering (M20-07 defers it) gets the stage name as an `Identifier` child of `StageName`, rather
than having to slice `"@stage"[1..]`.

## 4. The same-prefix collision

This direction removes the collision as a *representation* problem, and leaves only real
*grammar* ambiguity, which the builder already rejects.

- No path goes from text to form any more. `Dialect::token_kind` ("first form whose prefix starts
  the text") and `is_token_form` are gone. A form's node kind comes from the `Rule::Prefixed` the
  engine is running, so `@` in FROM can make `StageName` while `@` in an expression makes
  `VariableName`, in the same dialect.
- Two prefixed forms with the same prefix in the *same* slot set really are ambiguous: both read
  `@` plus a word. Since `Terminal::Prefixed(char)` keys by shape, they produce equal dispatch
  keys, and the existing `AmbiguousForms` check (syntax.rs:691) rejects them when the dialect is
  built, with no new code. (Under today's `Terminal::Token(Name)` the keys differ by name, so the
  check misses it.)
- Inside a single rule, `Rule::OneOf` of two same-prefix forms picks the first, as it does for any
  two alternatives with the same start. That is existing behaviour, not a new gap.

## 5. Pipeline and docs

The lexer stops knowing that forms exist: `TokenKind::Custom` and its doc line go, and `Token::new`
becomes crate-private. `Input` stops changing token extents. Every token the grammar sees is one
the lexer made, either unchanged or reclassified with the same extent (`reclassified`, lib.rs:199).

LEXING.md is not treated as a constraint here. To match this design it would need these edits:

- In the pipeline diagram and the `Input` paragraph, remove "glued `@stage` forms" and "joins a
  word prefix such as `@` to the word after it". `Input` reclassifies undeclared punctuation and
  maps kinds, and that is all.
- State the invariant directly: no stage after the lexer merges, splits or creates token extents.
- Under "Types on this path", note that `Token::new` is not public.

Other docs and decisions:

- **decisions.md:** add a decision (D91) that dialect token shapes made from several lexer tokens
  are grammar (a prefixed form, checked for adjacency), never merged tokens. Cite D73 (no
  string-named links, since `Rule::Token(Name)` is removed) and D90 (the engine owns dispatch, so
  adjacency belongs to it). D90's list of `ParserApi` entry points gains the prefixed terminal.
- **GLOSSARY.md:** define "token form" (prefixed form): a declared prefix directly before a word,
  parsed as one node.
- **design.md, Dialect model:** say where adjacency is checked. Update the builder examples in
  `chronicle/src/lib.rs:19`, `chronicle-authoring/src/lib.rs:16`, `chronicle-dialect/src/dialect.rs:17`
  and the doc comment on `.token_form` (dialect.rs:654), which is deleted.

## 6. Blast radius

| File | Change | Sites |
|---|---|---|
| chronicle-lexer/src/lib.rs | drop `Custom`; `Token::new` pub(crate) | 2 |
| chronicle-parser/src/input.rs | `retokenize` reduced to one job; `syntax_kind` arm | 2 |
| chronicle-parser/src/error.rs | `FoundToken::Custom` variant, `describe`, Display | 3 |
| chronicle-parser/src/grammar/engine.rs | `matches_terminal`, `choose`, `starts`, `parse_rule`, merge `at_token_form`+`is_token_form` | 5 |
| chronicle-dialect/src/spec.rs | `Rule::Prefixed`, `Terminal::Prefixed`+`width`, `children`, `dispatch_keys_of`, delete `TokenForm`, test helper | 6 |
| chronicle-dialect/src/syntax.rs | delete token-form loop (193-206); register `Prefixed` node (617); validation (641); prefixes collected; `describe_terminal` (770) | 5 |
| chronicle-dialect/src/dialect.rs | delete `.token_form`, `token_forms`, `token_kind`, `Construct::TokenForm`, `UnknownTokenForm`; rename `is_word_prefix` | 6 |
| chronicle-dialect/src/hook.rs, expectation.rs | `eat`/`expect` arms, `HookEngine::bump_prefixed`, display | 4 |
| chronicle-syntax/src/lib.rs | `Punctuation` core kind | 1 |
| chronicle-dialects/src/snowflake.rs | builder lines 23-29 | 1 |
| doc examples (chronicle, authoring, dialect) | builder snippet | 3 |

About 38 production sites in 13 files. Test churn:

- parser tests.rs, about 8 sites: the tree snapshot at 184 becomes 4 lines. The tests at 1434-1462
  (`StageToken` becomes `StageName`, a node and not `first_token`), 1513-1525 (`FoundToken::Custom`
  becomes `Symbol('@')`), 1165-1178, and the `stage_dialect`/`qualify_and_stage` helpers each drop
  `.token_form`.
- snowflake.rs tests 66-67 and 93-112 (`is_word_prefix`, `token_kind`, `StageToken`).
- dialect.rs tests at 953-977, 1095-1110, 1143, 1187, 1499 and 1604-1613. These test token-form
  validation and duplicates. Duplicate names are now impossible, and the invalid-prefix check
  moves to `Rule::Prefixed`.
- lower.rs test helper 1182-1186.

The corpus and fixtures (`snowflake.sql`, `ansi.sql`, `snowflake_poc.jsonl`) only check whether a
parse succeeds, so they are unchanged. About 25 test edits in all, mostly mechanical.

## 7. Risks, open questions, what it makes harder or easier

**Risks.**

- *Terminal no longer means one token.* Any code that adds 1 per terminal is wrong for
  `Prefixed`. Today that is `choose` and `ParserApi::eat`; a future caller could repeat the
  mistake. `Terminal::width` is the guard. A test where a prefixed form is the first of two
  dispatch terminals (`@stage QUALIFY`-style keys) should pin it down.
- *Error spans narrow to `@`.* A message about a whole form ("unknown stage `@x`") has to build its
  range from the node, not a token. That is routine for a node.
- *`@` is now a clean token in dialects that declare it*, so a hook that does
  `at(Symbol('@'))` will match it. That is correct, but new: before, a declared `@` was never
  visible on its own.
- *Postgres `@` (absolute value) and `@>`*: if `@` is declared as an operator, the scanner emits
  `Operator`, not `Punctuation`. `at_prefixed` should accept either kind (`!is_quoted_or_literal`,
  as `is_symbol_token` does). Under the glue, a dialect could not have both `@x` as abs and
  `@stage`. Here, position decides.

**Open questions.**

- Should the payload be more than one word? Snowflake allows `@db.schema.stage` and
  `@"quoted stage"`. Neither works today. This direction makes them a payload choice:
  `Prefixed { prefix, payload: Payload, node }` with `enum Payload { Word, NamePath }`. That is
  better than allowing everything by default.
- Is `SyntaxKind::Punctuation` the right core kind, or should the form use the private node and
  `Operator`? I prefer the new kind; `@` is not an operator.
- D73 says hooks replace the `Rule` interpreter. If `Rule` is retired, `Rule::Prefixed` goes
  with it, and what is left is `Terminal::Prefixed` for `FirstWords` dispatch plus
  `ParserApi::eat(&Terminal::Prefixed('@'))`. This direction fits that end state. Gluing would
  leave an `Input` special case behind once the `Rule` interpreter is gone.

**Other dialect shapes.**

- *Snowflake `@stage/path/file.csv`, `@~`, `@%table`.* Each is several adjacent tokens: `@` `~`,
  `@` `%` word, `@` word `/` word `.` word. Gluing would need a growing set of glue rules in
  `Input` (really a second lexer). Here they generalise to one combinator,
  `Rule::Glued(Vec<Rule>)`: a sequence whose consecutive tokens must be adjacent. `Prefixed` is
  its simplest case. Easier.
- *Snowflake `:var` binds vs `col:field` paths.* Gluing a `:` prefix in `Input` would also glue
  `src:field`, and break semi-structured access everywhere. In the grammar, `:var` is a prefixed
  form only where an expression atom starts, and `a:b` stays an infix operator. This is the
  strongest reason for this direction.
- *`$1` positional parameters.* These are already the lexer's `Parameter` (ParameterStyles), so
  they are unaffected. A dialect wanting `$name` as a form would hit the scanner reading `$` as a
  word character, which is a separate lexical-config question for every direction.
- *Postgres `::` casts.* Scanned as one operator by default and handled by the operator table.
  Unaffected.
- *Harder:* anything that wants one token for a form, such as a highlighter that colours tokens
  without looking at their parent node, or a hash of a token stream. Those consumers walk nodes
  instead. Also, a `LOOKAHEAD` of 2 terminals now covers up to 4 tokens, so the claim "chosen by
  two tokens" in the engine.rs module doc must say "two terminals".
