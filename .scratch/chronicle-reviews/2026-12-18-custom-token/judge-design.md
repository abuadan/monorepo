# Judge: design correctness and fit (custom-token proposals A, B, C)

Lens: design correctness and fit. I checked every claim below against the code at `dc4a8c9` and the
docs. LEXING.md is not treated as a contract: no proposal gains or loses points for matching it.

## Scorecard

| Criterion | A: `InputToken = Lexed \| Form` | B: no gluing, `Rule::Prefixed` node | C: `Lexeme { class: Class }` |
|---|---|---|---|
| 1. Hard rule (lexer knows no forms) | **Met.** `Custom` is gone. Left over: `Token::new` stays `pub` with no outside caller, and A does not say so. `reclassified` stays `pub` for undeclared punctuation, which is not about forms. | **Met, and the cleanest.** `Custom` is gone, `Token::new` becomes `pub(crate)`, and no stage after the lexer changes a token's extent. `reclassified` stays, which is fine. | **Met.** `Custom` and `reclassified` are both deleted. `Token::new` stays `pub` with no outside caller, not mentioned. |
| 2. Type design | Good. `FormToken` has no error field, so "a form with an error" cannot be built. `lexed()` and `form()` are `Option` accessors, which is acceptable. It still carries the lexer's free `Option<LexErrorKind>` inside `Lexed`, as today. | Mixed. The tree types stay as they are. `Terminal` stops meaning "one token" (`width()` is a hidden invariant, `LOOKAHEAD` changes meaning), and `Terminal::Prefixed(char)` is an unvalidated `char`. It adds a new core kind, `SyntaxKind::Punctuation`, which needs its own shape contract (D90). | Strongest idea, weakest detail. `Malformed(LexErrorKind)` attaches the defect to its variant. `Form { form: FormId, kind: SyntaxKind }` is redundant, so the two fields can disagree. `WordClass { keyword: Some(_), as_name: NotNameShaped }` is a nonsense state. |
| 3. Fit with decisions and tickets | Weak. It keeps a string-named link (`form_named(&Name)`, `Rule::Token(Name)`), which D73 rules out. It puts `FormKind` in `chronicle-dialect`, which M20-10 deletes. It never addresses the hook model after M20-03. | Best on D73: no name link remains. `Rule::Prefixed` dies with the interpreter in M20-03. Its claim that it "fits the end state" via `FirstWords` is overstated, because `FirstWords` holds only `Word`s (hook.rs:80). | Same D73 problem as A (`token_form_named(&Name)`). It conflicts with M20-03's note that "hooks see `TokenKind::String`". It is honest that its engine edits are short-lived. It widens scope well past the issue. |
| 4. Same-prefix collision and future shapes | Rejects shared prefixes at build. Same-prefix forms need a payload shape later. It cannot have `@` as an operator and an `@` form in one dialect. `@db.schema.stage` is glued into one opaque token. | Sound: identity comes from grammar position, and a real ambiguity is caught by the existing `AmbiguousForms` check. Handles `@~`, `@%t`, a path payload, and `:var` alongside `a:b`. Handles a Postgres `@` operator if `at_prefixed` accepts `Operator`. | Same as A (rejected at build, a payload shape later). It says so openly, and its own section 7 calls lazy forms impossible. |
| 5. Tree shape and errors | Unchanged: `Token(StageToken "@stage")`. `FoundToken::TokenForm(Name)` gives a better message. | `@stage` becomes `StageName > [@, Identifier]`. Errors point at `@`, which is accurate under R8 (the token *is* `@`). The payload is a real name node, which is what a D11 stage lookup needs. | Unchanged, plus the same `FoundToken::TokenForm(Name)` improvement as A. |

## Claims checked

| # | Claim | Verdict |
|---|---|---|
| A1 | Forms get a private node kind (`register_node(&form.kind_name())`), and duplicate kind names are rejected | true (syntax.rs:205, 517-526) |
| A2 | ~40 `.text`, 31 `.span`, 34 `.kind()`, 52 `TokenKind::` in the parser (non-test) | true (40 / 31 / 34 / 52) |
| A3 | `is_symbol_token` would accept a `Custom` token whose text equals a symbol: a "latent quirk" | overstated. The text is always prefix plus word (`@stage`), so it can never equal a symbol. |
| A4 | The existing `at`/`hash` test is at dialect.rs ~1095; `FoundToken::Custom` is asserted at tests.rs:1525 | true |
| A5 | `TokenKind::Custom` "leaves the authoring re-export" | true (authoring re-exports `TokenKind`, lib.rs:65) |
| A6 | `FormKind` belongs in `chronicle-dialect` | stale. M20-10 deletes that crate and moves the grammar half into the parser's `Syntax`. |
| B1 | `Token::new`'s only outside caller is input.rs:152 | true (the lexer itself calls it at lib.rs:440) |
| B2 | `Rule::Token(Name) → TokenForm` is a string-named link that D73 rules out, and it is why `UnknownTokenForm` exists | true (D73 "with no string-named links"; syntax.rs:641) |
| B3 | Today two same-prefix forms produce different dispatch keys, so `AmbiguousForms` misses them; `Terminal::Prefixed(char)` would collide and be caught | true (spec.rs:1272 keys by name; syntax.rs:691) |
| B4 | Line references: `dispatch_keys_of` spec.rs:1243, syntax.rs:617/641/691/770, engine.rs:401/432 | roughly true (the real lines are 1248, 617, 641, 691, 766, 395, 429) |
| B5 | Under ANSI, `FROM @stage` still reports "unexpected character" (tests.rs:197-203) | true |
| B6 | `ParserApi::eat` bumps once for `Symbol \| Token \| Literal` | true (hook.rs:176) |
| B7 | After M20-03, "what is left is `Terminal::Prefixed` for `FirstWords` dispatch" | overstated. `FirstWords(Vec<Word>)` cannot hold a symbol, and no ticket schedules widening it. |
| B8 | The corpus and fixtures only check parse success, so they are unchanged | true for the one `@stage` line each in snowflake.sql and snowflake_poc.jsonl |
| B9 | If Postgres declares `@`, the scanner emits `Operator`, not `Punctuation` | true. A declared operator symbol goes into `extra_operators` (syntax.rs:294-311), and `Symbol::custom` accepts `@`. |
| C1 | `keyword_class` and `is_reserved_as_name` are linear scans (dialect.rs:302) | true |
| C2 | 15 `TokenKind::` uses in parser.rs; 16 `error().is_none()` guards | overstated: 10 uses; 13 `is_none` guards (15 with `is_some`) |
| C3 | `Rule::Word` forces `Keyword` (engine.rs:543); hook_tests.rs:191 emits a bare `x` as `Keyword` | true |
| C4 | M20-10 "moves token forms into `Syntax`" | overstated. It is implied by spec.rs and syntax.rs moving, but not named. |
| C5 | With a Postgres `@` operator and an `@` form, "adjacency alone decides, so `@x` would always be a form" | **false.** A declared `@` is scanned as `Operator`, and `retokenize` glues only `Punctuation`. So the *operator* always wins and the form never fires, under today's code and under A and C alike. |
| C6 | M20-03 says "hooks see `TokenKind::String` and `QuotedIdentifier`" | true (03 Touches) |
| all | `:var` binds | All three miss that the lexer already has `ParameterStyles::colon_name` (scanner.rs:28). It turns `col:field` into `col` + Parameter `:field` today. So `:var` against `col:field` is a lexical-config problem first, and B's "strongest reason" is only partly about forms. |

## Strongest objection to each

- **A:** It keeps gluing, so `retokenize` grows into a second, dialect-driven lexer, and identity still
  hangs off a string `Name` (`form_named`). After M20-03 a hook would write
  `p.at(&Terminal::Token(name!("stage")))`, which is exactly the string-named link D73 and R14
  remove. Gluing `@db.schema.stage` or `@"quoted stage"` into one token also hides the name parts
  that D11 stage binding will need, so lowering would have to re-lex the token.
- **B:** It overloads `Terminal`. A terminal that is two tokens wide breaks the "one terminal, one
  token" assumption in `choose`, `eat`, the expectation text and the engine docs, and its main
  vehicle (`Rule::Prefixed`, plus `declares_punctuation` derived from rules) dies in M20-03 with
  nothing in place: `FirstWords` cannot start with `@`. The new `SyntaxKind::Punctuation` core kind
  is avoidable.
- **C:** It answers a bigger question (resolve every token's dialect class once) than the one asked.
  For forms it inherits all of A's limits: gluing, a string-name lookup, and a collision that is
  rejected rather than resolved. Its type has two nonsense states (`Form.kind` versus `Form.form`,
  and `NotNameShaped` with a keyword class). Its argument against lazy forms rests on a false claim
  (C5).

## Ranking

1. **B**, as the base: the right representation (no stage after the lexer merges extents; identity
   by grammar position), but its engine vehicle needs reshaping.
2. **A**: the smallest correct fix for today. It is fine as a stopgap but locks in gluing and the
   name link.
3. **C**: the `Class` idea is worth keeping for M20-10 or M20-11 (hooks see parser classes, not
   `TokenKind`), but as a fix for this issue it is too broad and no better on forms than A.

## Recommendation: a B-based hybrid

1. **Lexer:** delete `Custom`, and make `Token::new` `pub(crate)` (B). Keep `reclassified` for
   undeclared punctuation, or drop it if the hybrid in step 2 makes it unused.
2. **The prefix is lexical data, not a form.** Reuse the existing mechanism at syntax.rs:294-311:
   a declared prefix (`@`) goes into the dialect's `LexicalConfig` as a scanned symbol
   (`Symbol::custom("@")`), the same way operator symbols already do. The lexer then emits `@` as
   an ordinary symbol token and knows only "`@` is a symbol here", never "`@stage` is a form". This
   drops B's `declares_punctuation` (rule-derived, gone after M20-03) and its new `Punctuation`
   core kind. It also lets a Postgres `@` operator coexist, with position deciding.
3. **No gluing.** The tree is `StageName > [@, Identifier]` (B), or a `NamePath` payload later, so
   `@db.schema.stage` and `@"x"` give binding real name parts (D11, D75).
4. **The engine owns adjacency** (D90 "owns the token cursor"). Add one cursor primitive,
   `at_adjacent(offset)` or `eat_prefixed(&Symbol)`, used by today's `Rule::Token` arm until M20-03
   and exposed on `ParserApi` afterwards. Do this instead of making `Terminal` two tokens wide.
   Dispatch keys stay one token per terminal: `Symbol('@')`, then the word.
5. **No name link:** delete `TokenForm`, `Rule::Token(Name)` and `UnknownTokenForm` (B, D73). Until
   M20-03, a `Rule::Seq` of `Symbol('@')` plus an adjacency-checked name inside `Rule::Node` can
   stand in. Mark any temporary code `// SCAFFOLD(M20-03)` (R14).
6. **Errors:** accept that the span narrows to `@`. If a whole-form message is wanted ("unknown
   stage `@x`"), take its range from the node.

If the user wants the smallest change now and the redesign with M20-03, A is the stopgap. Even then,
make `Token::new` `pub(crate)`, and don't add `form_named(&Name)` as new public API.

## Open questions for the user

1. **Tree shape:** is `@stage` a node of two tokens (B, the hybrid) or one token (A, C)? This is
   the real fork, and everything else follows from it.
2. **Is a prefix lexical data?** Is it acceptable for the dialect's `LexicalConfig` to list `@` as
   a scanned symbol, the way operator symbols already are? That keeps the lexer free of forms but
   not free of the dialect's symbols, which it already isn't.
3. **The hook model:** must `FirstWords` (or the table-factor place in M20-11) admit a leading
   symbol? Snowflake's `@stage` source has to dispatch somehow after M20-03 deletes the interpreter.
   None of the three proposals covers this, so it should go into ticket 11 or 03.
4. **Same-prefix forms in different places** (`@` in FROM versus `@var` in an expression): should
   they be allowed (B, the hybrid) or rejected at build (A, C)?
5. **`:var` binds:** these are already a lexer parameter style (`colon_name`) that also splits
   `col:field`. Decide this separately from token forms.
6. **C's `Class` idea** (resolve dialect facts once; hooks see parser classes, not `TokenKind`):
   take it up in M20-10 or M20-11 as its own change, or drop it?
