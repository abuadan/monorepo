# Proposal A: a parser-owned token type

## 1. Summary

`Input` stops storing the lexer's `Token` and stores its own `InputToken`: either a token exactly as the lexer gave it, or a glued token form that records *which* form it is, by its tree kind. `TokenKind::Custom` is deleted from `chronicle-lexer`. The lexer goes back to only producing what it actually emits. The engine matches a form by kind, not by prefix text. `syntax_kind` and `FoundToken::describe` read the form from the variant instead of asking the dialect to re-derive it from the text. Two forms with the same prefix are rejected when the dialect is built until forms gain a payload shape. That makes "which form is this?" decidable in `retokenize`, and the identity the token carries is then exact. I think this direction is right: the real coupling is that `Input`'s element type is the lexer's type, and A cuts exactly that. Its cost is mechanical churn across the parser (roughly 120 call sites, mostly `.text` becoming `.text()`).

## 2. Type definitions

### Before

```rust
// chronicle-lexer/src/lib.rs
pub enum TokenKind { Word, /* ... */ Punctuation, Unknown,
    /// Parser-adapter extension token; the context-free lexer does not emit it.
    Custom }
pub struct Token<'src> { kind: TokenKind, error: Option<LexErrorKind>, pub text: &'src str, pub span: TextRange }

// chronicle-parser/src/input.rs
pub struct Input<'src> { all: Vec<Token<'src>>, significant: Vec<usize>, dialect: Dialect }

// chronicle-dialect: lookup by prefix character only
pub fn is_word_prefix(&self, text: &str) -> bool;
pub fn token_kind(&self, text: &str) -> Option<u16>;    // first form whose prefix starts `text`
```

### After

```rust
// chronicle-lexer: `Custom` removed. Nothing else changes; the lexer has no notion of forms.
pub enum TokenKind { Word, /* ... */ Punctuation, Unknown }

// chronicle-parser/src/token.rs (new, crate-private)
/// A token as the grammar sees it: one the lexer produced, or a dialect token form glued from
/// several lexer tokens.
#[derive(Debug, Clone, Copy)]
pub(crate) enum InputToken<'src> {
    Lexed(Token<'src>),
    Form(FormToken<'src>),
}

/// A glued token form such as `@stage`. It has no error field: a form is glued only from clean
/// tokens, so a form with a lexical error cannot be built.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FormToken<'src> {
    form: FormKind,        // which form, see below
    text: &'src str,       // source slice from the prefix to the end of the payload
    span: TextRange,
}

impl<'src> InputToken<'src> {
    pub(crate) fn text(self) -> &'src str { match self { Self::Lexed(t) => t.text, Self::Form(f) => f.text } }
    pub(crate) fn span(self) -> TextRange { /* exhaustive match */ }
    pub(crate) fn start(self) -> TextSize { self.span().start() }
    pub(crate) fn end(self) -> TextSize { self.span().end() }
    pub(crate) fn error(self) -> Option<LexErrorKind> { match self { Self::Lexed(t) => t.error(), Self::Form(_) => None } }
    /// The lexer category, or `None` for a form. Most grammar code wants `is`.
    pub(crate) fn lexed(self) -> Option<Token<'src>> { match self { Self::Lexed(t) => Some(t), Self::Form(_) => None } }
    /// Whether this is a lexer token of `kind`. A form is never any `TokenKind`.
    pub(crate) fn is(self, kind: TokenKind) -> bool { self.lexed().is_some_and(|t| t.kind() == kind) }
    pub(crate) fn form(self) -> Option<FormKind> { match self { Self::Form(f) => Some(f.form), Self::Lexed(_) => None } }
}

// chronicle-parser/src/input.rs
pub struct Input<'src> { all: Vec<InputToken<'src>>, significant: Vec<usize>, dialect: Dialect }
```

**The form's identity.** Every form already gets its own private node kind when the dialect is built (`register_node(&form.kind_name())` in `syntax.rs`), and duplicate kind names are rejected there. So that kind *is* the form's identity, and the token can carry it directly. `chronicle-dialect` resolves it once at build time, so the parser never has to look it up and handle an impossible miss:

```rust
// chronicle-dialect/src/spec.rs (or dialect.rs)
/// A token form whose node kind has been allocated: the only way the parser sees forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormKind(u16);                // raw SyntaxKind of `StageToken` etc.
impl FormKind { pub fn syntax_kind(self) -> SyntaxKind { SyntaxKind::from_raw(self.0) } }

pub struct BuiltTokenForm { pub form: TokenForm, pub kind: FormKind }   // stored in Syntax

impl Dialect {
    pub fn token_forms(&self) -> &[BuiltTokenForm];
    /// The form a lone prefix character starts, if any (unique: see section 4).
    pub fn form_for_prefix(&self, prefix: char) -> Option<&BuiltTokenForm>;
    /// The form a grammar rule names. Rules are validated against declared forms (UnknownTokenForm).
    pub fn form_named(&self, name: &Name) -> Option<&BuiltTokenForm>;
}
```

`is_word_prefix(&str)` and `token_kind(&str)` are deleted. They worked on text, which is why they could not tell forms apart.

**Rejected alternatives within A.**

- A struct `{ kind: InputKind, error, text, span }` with `enum InputKind { Lexed(TokenKind), Form(FormKind) }`. Smaller diff, but it allows `Form` with `Some(error)`, the free-`Option`-beside-a-kind red flag in `rust-data-types`.
- Wrapping `Token` and adding an `Option<FormKind>` side field. It allows a `Word` token marked as a form.
- Carrying an index into `token_forms()`. It needs a second lookup to get the kind, and that lookup is fallible.

## 3. Consumers

**`retokenize`** (input.rs ~138) builds forms from the prefix's `char`, not the text, and emits a `FormToken` with the resolved kind:

```rust
fn retokenize<'src>(source: SourceText<'src>, dialect: &Dialect) -> Vec<InputToken<'src>> {
    // ...
    let Some(form) = single_char(token.text).and_then(|c| dialect.form_for_prefix(c)) else {
        tokens.push(InputToken::Lexed(unexpected_character(token)));
        continue;
    };
    match lexer.next_if(|next| next.kind() == TokenKind::Word && next.error().is_none()
                               && next.span.start() == token.span.end()) {
        Some(payload) => tokens.push(InputToken::Form(FormToken {
            form: form.kind,
            text: &text[usize::from(token.span.start())..usize::from(payload.span.end())],
            span: TextRange::new(token.span.start(), payload.span.end()),
        })),
        None => tokens.push(InputToken::Lexed(unexpected_character(token))),
    }
}
```

Non-punctuation tokens are wrapped as `InputToken::Lexed(token)`. `unexpected_character` stays a lexer-level reclassification (`TokenKind::Unknown` plus an error fact), because that is still a lexer token.

**`Input::syntax_kind`** (input.rs ~85) splits on the variant first. The inner `match token.kind()` stays exhaustive over the lexer's kinds, and the `Custom` arm with its `map_or(SyntaxKind::Error, ..)` fallback goes away:

```rust
pub fn syntax_kind(&self, token: InputToken<'src>) -> SyntaxKind {
    let token = match token {
        InputToken::Form(form) => return form.form.syntax_kind(),
        InputToken::Lexed(token) => token,
    };
    if token.error().is_some() { return SyntaxKind::Error; }
    match token.kind() { /* unchanged arms, minus Custom */ }
}
```

**`FoundToken::describe`** (error.rs ~148) matches the variant instead of checking `kind() == Custom && error().is_none()`. The error check was there for the impossible "Custom with an error" case, which a `FormToken` cannot represent:

```rust
pub(crate) fn describe<'a>(token: InputToken<'a>, input: &Input<'a>) -> Self {
    if let InputToken::Form(_) = token { return Self::Custom; }
    match input.syntax_kind(token) { /* unchanged */ }
}
```

I would rename the variant to `FoundToken::TokenForm(Name)` and its message to ``a `stage` token``. Form names are schema-level, not data, so R10 allows them. That is optional: the rename touches the public error API and one test (tests.rs:1525).

**The engine** (engine.rs ~458-480, ~555). `at_token_form` compares kinds and no longer looks at text or prefix length. `is_token_form` is deleted:

```rust
fn at_token_form(parser: &Parser<'_>, dialect: &Dialect, offset: usize, name: &Name) -> bool {
    let Some(want) = dialect.form_named(name) else { return false };
    clean_token(parser, offset).and_then(InputToken::form) == Some(want.kind)
}
```

`Rule::Token`'s error message uses `form_named(name).map(|f| f.form.prefix)` instead of `find(..).map(..).unwrap_or_default()`. The other engine helpers change mechanically: `at_word` becomes `token.is(TokenKind::Word) && token.text().eq_ignore_ascii_case(word)`, and `is_symbol_token` gains an `InputToken::Form(_) => false` arm. That arm fixes a latent quirk: today a `Custom` token whose text equalled a symbol would pass `is_symbol_token`.

## 4. Same-prefix collision

Carrying identity in the token only helps if `retokenize` can decide the identity. With forms defined as "prefix + one clean word", `@a` under form `stage` and `@a` under form `user` look identical, so no token type can tell them apart. Direction A therefore resolves the collision in two steps.

1. **Now: reject it at build time.** Add `DialectError::SharedTokenFormPrefix { prefix, first: Name, second: Name }` in the token-form loop in `syntax.rs` (next to the existing `DuplicateName` check). `form_for_prefix` is then unambiguous, and `FormKind` on the token is the exact form. A dialect that needs two forms has to give them different prefixes, as the existing `at` / `hash` test does (dialect.rs ~1095).
2. **Later: add a payload shape to the form.** Real dialects need several forms under one prefix (Snowflake's `@stage`, `@~` and `@%table`). `TokenForm` gains `payload: FormPayload` (`Word`, `Tilde`, `PercentWord`, ...). The build check becomes "no two forms share (prefix, payload)", and `retokenize` tries the payloads for a prefix in declaration order. Nothing in `InputToken` changes: `FormKind` still names the form. This is the main payoff of A: identity is fixed once in `retokenize`, and nothing downstream ever re-derives it from text.

## 5. Pipeline and docs

The pipeline picture in LEXING.md stays the same: `Input` already "joins a word prefix such as `@` to the word after it". The change makes the contract true: the lexer's output type no longer has a variant only the parser creates. Edits:

- **LEXING.md**: in "Types on this path", add a row `InputToken`, `FormToken` | parser (crate-private) | a lexer token, or a dialect token form glued from several; the lexer has no form variant. In the diagram, change the `Input` output to `-> InputToken (Lexed(Token) | Form(FormKind, text, span)), SyntaxKind`. Add one line under the `Lexer` paragraph: "`TokenKind` lists only what the lexer emits."
- **chronicle-parser/README.md**: the line about `Input` gains "`InputToken`".
- **decisions.md**: add a short new decision (D91), "Token forms are the parser's". The lexer has no form or extension kind. `Input` owns its token type. A form is identified by its allocated node kind and, for now, by a prefix unique within the dialect, with payload shapes to come. It cites D73 (lexical choices are dialect *data* given to the scanner; forms are dialect *interpretation* in `Input`) and D90 (forms are declared through authoring).
- **GLOSSARY.md**: add **Token form**: "a dialect-declared token glued in `Input` from a prefix and a payload, such as `@stage`; it has its own node kind. Not a lexer token."
- **design.md**: in the crate-map row for `chronicle-lexer`, under "must not", add "know dialect token forms".

## 6. Blast radius

Counts are from grep over `rust/crates`, excluding the lexer.

| File | What changes | ~Sites |
|---|---|---|
| chronicle-lexer/src/lib.rs | delete `Custom` | 1 |
| chronicle-parser/src/token.rs | new, ~70 lines | new |
| chronicle-parser/src/input.rs | `Vec<InputToken>`, `retokenize`, `syntax_kind`, `is_keyword`, `is_identifier`, `is_trivia`, `nth`, `tokens` | ~37 |
| chronicle-parser/src/parser.rs | `Token<'a>` → `InputToken<'a>` in signatures; `kind() ==` → `is(..)`; `.text` → `.text()` | ~20 |
| chronicle-parser/src/grammar/engine.rs | `at_token_form`, delete `is_token_form`, `clean_token`, `at_word`, `is_symbol_token`, hook `at_*` | ~14 |
| grammar/expr.rs, from.rs, name.rs, select.rs | `kind() == X` → `is(X)` | ~10 |
| chronicle-parser/src/error.rs | `describe`, `unexpected_token`, spans | ~9 |
| chronicle-parser/src/tree.rs | `token.text` → `token.text()` | 2 |
| chronicle-dialect: dialect.rs, syntax.rs, spec.rs | `FormKind`, `BuiltTokenForm`, `form_for_prefix`, `form_named`, new error; delete `is_word_prefix`, `token_kind` | ~12 |
| chronicle-dialects/src/snowflake.rs (tests) | `is_word_prefix` / `token_kind` asserts → `form_for_prefix` | 5 |
| chronicle-parser/src/tests.rs, hook_tests.rs | `nth(..)` results now `InputToken`; `.kind()` asserts → `.is(..)` | ~8 |

In total about 120 touched lines in 14 files, nearly all mechanical. The parser has about 40 `.text` reads, 31 `.span` reads, 34 `.kind()` calls and 52 `TokenKind::` paths. Most `TokenKind::` paths stay as they are inside `is(..)`. Public API: `TokenKind::Custom` leaves the authoring re-export, which is a breaking change, but no code outside the parser matches on it. `Dialect::is_word_prefix` and `token_kind` leave the public `Dialect`. `InputToken` is crate-private. Tree snapshots don't change: `Token(StageToken, "@stage")` keeps the same kind and text. New tests: the build rejects two forms sharing a prefix, and `@ stage` with a gap still gives an unexpected-character error (already covered, just re-run).

## 7. Risks, open questions, what gets harder

**Risks**

- *Churn and borrow-noise.* `token.text` becomes `token.text()` everywhere in the parser. Making `InputToken` `Copy` keeps call sites otherwise the same. To keep the diff reviewable, land it in two steps: first swap the type using `Lexed` only, then move forms over.
- *Two token vocabularies.* Grammar authors now see `InputToken` and the lexer `Token`. Mitigation: the grammar never imports `Token` directly. Only `input.rs` and `token.rs` do, and that can be enforced by keeping `chronicle_lexer::Token` out of every other parser module.
- *`is(kind)` hides the form case.* A site that should reject or accept forms explicitly gets `false` silently. That is the right default (a form is not a `Word`, not an `LParen`), and it matches today's behaviour, since `Custom` never equalled any other kind. But `is_name`, `is_literal` and `is_symbol_token` should be reviewed once by hand.

**Open questions**

- Rename `FoundToken::Custom` to `TokenForm(Name)`? (Recommended.)
- Should the new dialect error be its own variant, or a `DuplicateName { what: Construct::TokenFormPrefix }`? A distinct variant gives better help text.
- Does `FormKind` live in `chronicle-dialect` (next to `TokenForm`) or `chronicle-syntax`? `chronicle-dialect`, because it is allocated by dialect build.

**Other dialect token shapes**

| Shape | Effect under A |
|---|---|
| Snowflake `@stage/path/file.csv`, `@db.sch.stage` | Easier. A `FormToken` spans any range, so `retokenize` can glue prefix + word + `.`/`/` runs into one token without changing the lexer or the token type. It needs a `FormPayload::Path` shape. |
| Snowflake `@~`, `@%table` | Needs the payload extension (section 4). Under A it is purely a `chronicle-dialect` + `retokenize` change. |
| `$1` positional | Not a form. Already `TokenKind::Parameter` via `LexicalConfig::parameters` (postgres.rs:78). A leaves it alone. |
| Postgres `::` cast | Not a form. It is an operator in the scanner's longest-match table and an infix entry in the operator table (D73). A leaves it alone. |
| Prefixes that are not one ASCII punctuation char (`#temp`, `##global`, T-SQL `@@ROWCOUNT`) | `#` works today. `@@` collides with `@` and needs either a multi-char prefix or a payload shape. A makes this a `retokenize` concern, and that is where it belongs. |

**What A makes harder.** A dialect hook can no longer get the lexer's `Token` for the current position: it would see an `InputToken`. That is fine today, because `HookEngine` exposes only `at(..)`, `at_bare_word`, `at_number` and `bump*`. If hooks ever get raw-token access, it has to go through `InputToken`. It also commits `retokenize` to being a small dialect-driven tokenizer of its own. As payload shapes grow, it will need its own tests and possibly its own LEXING.md section, so it doesn't become an untested second lexer.
