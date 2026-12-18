# Judge: cost, risk and sequencing (`TokenKind::Custom`)

Lens: blast radius, test risk, collisions with M20, API breaks, staging, future cost. No source
was changed. To check the counts I compiled a throwaway copy of the workspace in the scratchpad
(deleted afterwards). LEXING.md is not treated as a constraint, and editing it is not counted as a cost.

## 1. What deleting `Custom` actually forces

Deleting the variant from `chronicle-lexer` and running `cargo check -p chronicle-parser --tests`
gives **4 errors in 3 files**: `input.rs:113` (`syntax_kind`), `input.rs:153` (the glue),
`engine.rs:475` (`is_token_form`) and `error.rs:149` (`describe`). Everything else in any proposal
is optional. Outside the parser nothing names `TokenKind::Custom`. `postgres.rs` uses only
`String` and `Parameter`, and authoring re-exports `TokenKind`, so removing the variant is a
public break, but nothing downstream matches on it.

## 2. A minimal option the proposals missed (call it M)

The cost in A and C mostly comes from turning `token.text` / `token.span` into methods, or from
reclassifying every token. Neither is needed to meet the hard rule. M is a parser-private
`Token` that **keeps the field names**:

```rust
// chronicle-parser/src/token.rs  (crate-private; same name, so most imports just switch crate)
pub struct Token<'src> { class: Class<'src>, pub text: &'src str, pub span: TextRange }
enum Class<'src> { Lexed(chronicle_lexer::Token<'src>), Form(SyntaxKind) }
// kind() -> Option<TokenKind>, is(TokenKind), form_kind(), error() (None for Form),
// start(), end(), has_unquoted_name_shape()
```

Prototyped in the scratch copy: after one regex (`.kind() == TokenKind::X` → `.is(TokenKind::X)`),
**33 mechanical lines** were left, plus **~12 hand edits** (`matches!(t.kind(), ..)`, `!=`). On top of
that come the 4 forced logic sites and `retokenize` pushing `Token::form(kind, text, span)` with the
kind already resolved. That is about 65 lines in 8 parser files plus a ~40-line `token.rs`.
**No change to chronicle-dialect, no snapshot change, 2 test lines** (`tests.rs:209,215`). The
lexer's `Token::new` then has no caller outside the lexer and can become `pub(crate)`, so nothing
can mint a token with an invented extent. Behaviour stays the same, including the same-prefix
collision, which M leaves for a separate commit.

## 3. Blast radius: recount vs claims

| | Claim | Recount (grep + compile) | Mechanical | Logic |
|---|---|---|---|---|
| **M** | n/a | ~65 lines, 8 parser files + new `token.rs`; 2 test lines | ~45 | ~20 (retokenize, syntax_kind, describe, is_token_form) |
| **A** | ~120 lines / 14 files | **~120-130 / 14**: M plus **36 `.text`/`.span` field reads become methods** (compile count with the fields made private: error.rs 9, parser.rs 7, engine 6, expr 5, input 4, tree 2, name/select/tests 1 each); dialect: `FormKind`, `BuiltTokenForm`, `form_for_prefix`, `form_named`, new error, delete 2 lookups; `token_forms()` changes type (dialect.rs tests 977, 1110); snowflake.rs tests 5 | ~95 | ~30 |
| **B** | 38 prod / 13 files + ~25 tests | **~50-55 prod / 14 files + ~30 tests**. B undercounts syntax.rs: `token_forms` is threaded as a parameter through 5 call chains (lines 337-455, 577-604), so 21 hits, not 5. dialect.rs has ~10 production sites (builder, accessor, 2 lookups, `Construct::TokenForm` + Display, `UnknownTokenForm` + Display). 6 `Rule` match arms and 6 `Terminal` match arms (engine, hook ×2, expectation, spec, syntax), a `HookEngine` trait method plus its impl, a new core `SyntaxKind` (shifts `CORE_END`), and 3 doctests (authoring, chronicle, dialect) | ~25 | **~30**: dispatch width, adjacency, error positions, a new grammar construct |
| **C** | ~75 sites / 12 files | **~95-110 / 13 files**: M plus deleting `syntax_kind`/`is_keyword`/`is_identifier`, a new `classify` (~120 lines in input.rs), `is_name`/`is_bare_alias`/`describe` rewritten, 8 error constructors re-typed, 16 `error().is_none()` guards removed, `FormId` + 4 dialect functions + error variant, `FoundToken` rename | ~45 | **~50**: every word's classification is reimplemented, not just forms |

Takeaway: A's number is honest, but about 36 of its lines are avoidable churn (methods instead of
fields). B's production count is low by about a third. C's is low and hides how much logic changes.

## 4. Test risk

Fixtures and corpus: `chronicle-dialects/tests/snowflake.sql:2` (`SELECT a FROM @stage`) checks only
that the parse succeeds. `snowflake_poc.jsonl` (`@stage QUALIFY x`) is the same. The upstream ratchet
(`corpus/upstream/accepted.txt`, D86) fails in **both directions**. None of the 13 upstream Snowflake
`@` cases (`@~`, `@stage/path`, `@"quoted"`, `@s(file_format=>..)`) is accepted today.

| | Tests that change | What could regress silently |
|---|---|---|
| M | tests.rs:209, 215 (assert `.kind()`) | Nothing observable. `is(kind)` is false for a form, and so was `== TokenKind::X` for `Custom`. |
| A | M's, plus snowflake.rs 66-67 and 110-112; dialect.rs 977, 1110; tests.rs:1525 if `FoundToken` is renamed | The same as M. The new shared-prefix build error could reject a dialect that builds today (none of the built-ins). |
| B | **Tree snapshot tests.rs:184** (StageToken → StageName > [`@`, `stage`]); tests.rs:1167-1170, 1434-1462 (`first_token` is now a node), 1513-1525 (`Custom` → `Symbol('@')`); the `stage_dialect` and `qualify_and_stage` helpers; dialect.rs 953, 962, 977, 1095-1110, 1143, 1187, 1496-1499, 1602-1613; snowflake.rs 66-112; lower.rs 1182-1186; 3 doctests | (1) A `choose` or `eat` path that adds 1 per terminal mis-dispatches **without any error**. Only a new test with `Prefixed` as the first of two keys catches it. (2) `FROM @` and `@ stage` move from a lexical error to a grammar error, with a different message and span. (3) A declared `@` is now a clean token: any `at(Symbol('@'))` matches it. (4) The ratchet could flip if `@` as punctuation lets an upstream case through. |
| C | M's, plus snowflake/dialect asserts and tests.rs:1525 | **Highest silent risk.** Keyword vs identifier for every word moves into `classify`. `is_bare_alias`, `is_name` and `describe`'s `Identifier if is_identifier` are rewritten. Snapshots catch tree kinds, but error-message classification (`FoundToken`) has thin coverage. C's own "classify agrees with syntax_kind over the corpus" test is a must-have. |

## 5. Interaction with M20 (order: 10 → 16 → 11 → 12 → 03; 07 and 21 defer `@stage` lowering)

- **M20-10** (open, next) moves `spec.rs`/`syntax.rs` into the parser as `Syntax`, **deletes `HookEngine`**
  and `chronicle-dialect`, and moves keyword data to `Words` in `chronicle-language`. Its rule:
  "behaviour does not change; every test unchanged".
  - A/C: their `chronicle-dialect` additions (`FormKind`/`FormId`, lookups, error variant) are
    *moved* by 10, not thrown away. The diff conflicts if both are in flight.
  - B: `HookEngine::bump_prefixed` and the `hook.rs` `eat`/`expect` arms are **thrown away by 10**
    (the hook API is rewritten over `&mut Parser`).
  - C: `classify` calls `dialect.keyword_class` and `is_reserved_as_name`, which 10 reroutes to
    `Words`, so classify gets rewritten. C's own claim that 10 "should carry `FormId`" is reasonable
    but isn't in the ticket.
  - M: touches no file 10 touches except `input.rs`/`engine.rs` imports. **Least collision.**
- **M20-16** changes `ParserApi::bump` (end of input, `#[must_use]`). It collides with B's
  `bump_prefixed` only.
- **M20-11** adds the table-factor place and `ParserApi` building blocks. **This is where the
  real A-vs-B question gets decided**: what a hook writes to match `@stage`. Under A/C it is
  `p.at(&Terminal::Token(name!("stage")))`, a string-named link that D73 rules out ("with no
  string-named links"), or a typed handle. Under B it is `Terminal::Prefixed('@')` plus a
  two-token bump. None of the proposals puts this in a ticket. It should be.
- **M20-12/03**: 03 **deletes the `Rule` interpreter** and ports Snowflake's `@stage` table source to
  a hook. Verified: B's `Rule::Prefixed`, B's `parse_rule`/`starts` arms, and A's/C's
  `at_token_form` + `Rule::Token` error edits in engine.rs **all die in 03**. B concedes this for
  `Rule::Prefixed`. C says so for its engine edits. A doesn't mention it. 03's ticket also says
  "hooks see `TokenKind::String`", which C would change to `Class`.
- **M20-07**: `@stage` lowering is deferred ("when the first dialect needs one"), so no ticket
  depends on the tree shape that B changes.

## 6. Public API breaks (via `chronicle-authoring` re-exports)

| | Breaks |
|---|---|
| M | `TokenKind::Custom` removed; optionally `Token::new` → `pub(crate)` (no outside caller) |
| A | M's + `Dialect::is_word_prefix`, `Dialect::token_kind` removed; `token_forms()` returns `BuiltTokenForm`; new `DialectError` variant (not `#[non_exhaustive]`); optionally `FoundToken::Custom` → `TokenForm(Name)` |
| B | M's + `DialectBuilder::token_form`, `TokenForm`, `Dialect::token_forms`/`token_kind`/`is_word_prefix`, `Construct::TokenForm`, `DialectError::UnknownTokenForm`, `spec::token`, `Rule::Token`, `Terminal::Token`, `FoundToken::Custom`; adds `Rule::Prefixed`, `Terminal::Prefixed`, `SyntaxKind::Punctuation`; the `snowflake.rs` builder and 3 doctest examples change. **Largest.** |
| C | A's + `Token::reclassified` removed; `FoundToken::Custom` → `TokenForm(Name)` (not optional) |

None of `FoundToken`, `DialectError`, `Construct`, `Rule` or `Terminal` is `#[non_exhaustive]`, so
every added variant is a break too. The workspace is pre-1.0 and has no outside users, so these
are costs in review, not in compatibility.

## 7. Future cost (verified against the scanner)

The facts that decide this: `@` and `~` scan as `Punctuation`. `/`, `%` and `::` are **`Operator`s**
(scanner.rs:276). `:name` is **already a lexer parameter style** (`ParameterStyles::colon_name`,
scanner.rs:28), and it lexes `src:field` as word + parameter, context-free. A Postgres `@` operator
would come through `extra_operators` as `Operator`, which `retokenize` never glues today.

| Shape | M | A | B | C |
|---|---|---|---|---|
| `@~`, `@%t` | glue rules in `retokenize` (it must accept `Operator`/`Punctuation` payloads) | the same, as `FormPayload` | `Rule::Glued`/payload in grammar; trivial | same as A |
| `@stage/path` | `retokenize` loops over `/` operators: a second lexer grows in `Input` | same | grammar sequence with adjacency; natural | same as A |
| `:var` | not a form: the lexer's `colon_name` already makes it a `Parameter`, and it already conflicts with `col:field` in the **lexer**. No proposal fixes that. B's "strongest reason" is overstated: `:` never reaches `retokenize` when `colon_name` is on. | same | grammar `:`-prefixed atom only works if `colon_name` is off; then position decides | same as A |
| Postgres `@` operator + a form in one dialect | impossible (adjacency decides) | impossible | position decides | C admits it rules this out |

B is cheapest later. A/C/M grow `retokenize` into a dialect-driven tokenizer, so cost goes up with
each new shape.

## 8. Ranked risks

1. **B, silent mis-dispatch** from a two-token `Terminal` (`choose`, `eat`, future callers). It is
   also the biggest API and test churn, and part of it (`HookEngine`, `Rule::Prefixed`) is thrown away by 10/03.
2. **C, silent reclassification** of ordinary words in error messages, and a rewrite that 10 redoes.
3. **A, churn without behaviour change** (36 field reads become methods), and a dialect API that 10 moves.
4. **M, leaves the collision and the glue in place.** That is deliberate, and the cost of fixing
   them later is not raised.

## 9. Ranking under this lens

1. **M first, then A's identity fix as a small second commit.** This satisfies the hard rule today, is green in one
   commit, and has no snapshot or dialect change.
2. **A**: the right shape if the glue stays. Most of its value is commit 2 below. Its `.text()` churn is optional.
3. **B**: probably the right *end state* for many-token shapes (`@stage/path`, `@~`) and position-
   dependent `@`. But it is **mis-timed**: its grammar half lands in code that 03 deletes, and its hook half lands in code that 10 rewrites. Decide it in M20-11, as the shape of the table-factor hook's terminal.
4. **C**: the most logic risk for a benefit (caching dialect lookups) unrelated to the issue. If
   wanted, do it after M20-10, when `Words` exists.

## 10. Recommended commits (each separately green)

1. **Parser owns its token type (M).** Add `chronicle-parser/src/token.rs`. `Input` stores it, and
   `retokenize` builds `Token::form(kind, ..)` with the form's allocated kind. Delete
   `TokenKind::Custom`. Make the lexer's `Token::new` `pub(crate)`. Behaviour unchanged. This is the smallest
   step that removes `Custom` from the lexer.
2. **Forms are identified by kind, not text.** Resolve the form once at glue time, delete
   `Dialect::token_kind`/`is_word_prefix`, make `at_token_form` compare kinds, and add
   `DialectError::SharedTokenFormPrefix` (fixes the collision by rejecting it). New tests: a shared
   prefix is rejected, and `@ stage` with a gap is still an unexpected character.
3. **Docs.** A D91 ("the lexer has no form or extension kinds; `Input` owns its token type"),
   design.md lexer row "must not: know token forms", a GLOSSARY "token form" entry, and LEXING.md
   rewritten to match.
4. **Ticket edit, no code:** add to M20-11 (or 03) the decision "how a hook matches a multi-token
   form: a typed handle vs `Terminal::Prefixed`". Note that `Terminal::Token(Name)` is a string-named
   link under D73. B's grammar-side design is the candidate there.
5. *(Optional, after M20-10)* reconsider C's classify-once as a separate performance or clarity ticket.

Optional cosmetic in commit 2: `FoundToken::Custom` → `TokenForm(Name)` (tests.rs:1525).

## 11. Open questions for the user

1. Is M's "glued form inside a parser token" acceptable as the interim state, or do you want the
   glue gone now (B), knowing about half of B is redone in 10/03?
2. Should commit 2's shared-prefix rejection land now, or wait until forms get payload shapes?
3. Does `Terminal::Token(Name)` count as a string-named link under D73? If yes, M20-11/03 must replace
   it, and that is the natural home for B's `Prefixed` terminal.
4. Snowflake's `:var` vs `col:field` is a **lexer** conflict today (`colon_name` is context-free).
   Should it get its own ticket, separate from token forms?
5. Should `Token::new` and `Token::reclassified` stop being public lexer API? `reclassified` is still used by
   `unexpected_character` and keeps the extent, so it is harmless.
