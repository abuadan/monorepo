# Proposal C: resolve every token once in `Input`

Direction C of three. No code was changed. Line numbers are from `chronicle-roadmap` at `dc4a8c9`.
I judged this design on the code, decisions.md and the type-design skills. LEXING.md describes the
current approach, so where this design departs from it, §5 lists the doc changes and I do not
count them as a cost.

## 1. Summary

`Input` stops handing the grammar lexer `Token`s. `retokenize` turns each lexer `Token` into a
parser-owned `Lexeme { text, span, class }` once, where `Class` records everything the dialect
says about the token: keyword class and whether it can be a name for words, the literal or
punctuation kind, the trivia kind, the lexical error, or `Form { form: FormId, kind }` for a
glued token form. The grammar, `FoundToken` and the tree builder read `Class` and never look up
the dialect again for a token. The parser never builds a lexer `Token` itself, so
`TokenKind::Custom` is deleted and the lexer knows only context-free categories. The one limit is
that `Class` gives a word its *default* tree kind, not its final one. The grammar still decides
Keyword or Identifier for a word when it consumes it (`bump_name`, `Rule::Word`), as it does today.
A plain "store the final `SyntaxKind` up front" version of this direction would be wrong (§2, §3).

## 2. Types

### Before

```rust
// chronicle-lexer/src/lib.rs:136
pub enum TokenKind { Word, QuotedIdentifier, Number, String, Comma, Dot, Star, LParen, RParen,
    LBracket, RBracket, Semicolon, Operator, Parameter, Whitespace, LineComment, BlockComment,
    Punctuation, Unknown,
    /// Parser-adapter extension token; the context-free lexer does not emit it.
    Custom }
pub struct Token<'src> { kind: TokenKind, error: Option<LexErrorKind>, pub text: &'src str, pub span: TextRange }

// chronicle-parser/src/input.rs:17
pub struct Input<'src> { all: Vec<Token<'src>>, significant: Vec<usize>, dialect: Dialect }

// chronicle-dialect/src/spec.rs:1036, dialect.rs:329,339
pub struct TokenForm { pub name: Name, pub prefix: char }
pub fn is_word_prefix(&self, text: &str) -> bool;      // any form whose prefix is `text`
pub fn token_kind(&self, text: &str) -> Option<u16>;  // first form whose prefix starts `text`
```

### After

```rust
// chronicle-lexer: `Custom` is deleted, and `Token::reclassified` too (no caller remains).

// chronicle-parser/src/input.rs
/// A token after dialect interpretation: the exact source slice and what this dialect makes of it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lexeme<'src> {
    pub text: &'src str,
    pub span: TextRange,
    pub class: Class,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    /// An unquoted word. Keyword or name is decided by the grammar at the position it is consumed.
    Word(WordClass),
    QuotedIdentifier,
    Literal(Literal),
    Punct(Punct),
    /// A dialect token form such as `@stage`, with the node kind the dialect allocated for it.
    Form { form: FormId, kind: SyntaxKind },
    Trivia(Trivia),
    /// A token with a lexical error, or punctuation the dialect does not declare. Always
    /// significant, always an `Error` token in the tree, never a name, keyword or symbol.
    Malformed(LexErrorKind),
}

/// What the dialect says about one word, looked up once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WordClass {
    pub keyword: Option<KeywordClass>,
    pub as_name: NameUse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NameUse {
    /// Name-shaped and not reserved as a name: may stand as a name.
    Allowed,
    /// Name-shaped, but the dialect reserves it as a name (`SELECT`): needs quoting.
    Reserved,
    /// Not name-shaped (`$ign`): never a name, whatever the dialect says.
    NotNameShaped,
}

pub(crate) enum Literal { Number, String, Parameter }
pub(crate) enum Punct { Comma, Dot, Star, LParen, RParen, LBracket, RBracket, Semicolon, Operator }
pub(crate) enum Trivia { Whitespace, LineComment, BlockComment }

impl Class {
    /// The kind the token has in the tree unless the grammar consumes it as something else.
    /// A pure match: no dialect lookup.
    pub fn default_kind(self) -> SyntaxKind;
}

pub(crate) struct Input<'src> {
    all: Vec<Lexeme<'src>>,
    significant: Vec<usize>,
    dialect: Dialect,          // still needed for dispatch, operators and hooks, not for tokens
}

// chronicle-dialect/src/spec.rs
/// Index of a token form in its dialect, assigned when the dialect is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FormId(u16);

// chronicle-dialect/src/dialect.rs: the text-based lookups are replaced by id-based ones
pub fn token_form_by_prefix(&self, prefix: char) -> Option<FormId>;   // unique, by the build check in §4
pub fn token_form(&self, id: FormId) -> &TokenForm;
pub fn token_form_named(&self, name: &Name) -> Option<FormId>;
pub fn token_form_kind(&self, id: FormId) -> SyntaxKind;              // the allocated `StageToken`
```

Why an enum and not a stored `SyntaxKind`: `SyntaxKind` collapses facts the grammar still needs.
`Identifier` covers both a plain name and a non-reserved keyword, and `is_bare_alias` reads that
difference (parser.rs:248). It also drops `NameUse`, which `is_name` and `name_error` read, and the
error kind, which `lexical_error` reports. If `Input` stored a `SyntaxKind`, every use would still
need the `keyword_class` and `is_reserved_as_name` lookups, which are what this direction is meant
to remove. `Malformed(LexErrorKind)` puts the error in a case of its own (rust-data-types: the
defect goes in the variant that can have it). Today's `Token` allows every `(kind, error)` pair,
and that is why 16 call sites repeat `token.error().is_none() && ...`.

## 3. Consumers

**retokenize** (input.rs:136). It loops over the lexer as now, but pushes `Lexeme`s and classifies
each token once, in `classify(token, dialect) -> Class`. The glue branch becomes:

```rust
} else if let Some(form) = token_prefix(token).and_then(|c| dialect.token_form_by_prefix(c)) {
    match lexer.next_if(|next| is_clean_word(next) && next.span.start() == token.span.end()) {
        Some(word) => Lexeme::joined(text, token, word, Class::Form {
            form, kind: dialect.token_form_kind(form),
        }),
        None => Lexeme::malformed(token, LexErrorKind::UnexpectedCharacter),
    }
}
```

The `TokenKind::Custom` construction at input.rs:153 and the `reclassified` call in
`unexpected_character` are both gone. The parser no longer writes into a lexer type.

**syntax_kind** (input.rs:85) is deleted. Its 20-arm match moves into `classify`, where it runs once
per token. `default_kind` is a match on `Class` with no dialect. `Parser::bump` (parser.rs:216)
becomes `self.bump_as(token.class.default_kind())`. `is_keyword`, `is_identifier` and
`is_reserved_as_name` become methods on `Lexeme` or `WordClass` with no dialect argument:

```rust
// parser.rs:240. Today: three dialect-dependent checks and two string lookups.
pub(crate) fn is_name(&self, token: Lexeme<'a>) -> bool {
    matches!(token.class, Class::QuotedIdentifier | Class::Word(WordClass { as_name: NameUse::Allowed, .. }))
}
```

**Keyword versus identifier: what cannot be resolved up front.** Today a word's tree kind is set
in three places in the code:

- `Input::syntax_kind` gives `Keyword` if the dialect reserves the word, otherwise `Identifier`.
  This is the default that `bump()` uses.
- `bump_name` (parser.rs:222) forces `Identifier`. ANSI `DATE` is a reserved keyword that is not on
  the name-reserved list, so `is_name` accepts it, and in a name position it becomes `Identifier`.
- `Rule::Word` (engine.rs:543) and `HookEngine::bump_keyword` force `Keyword`, even for a word the
  dialect does not reserve. The comment there says "a word in a rule is a keyword of the
  construct", and hook_tests.rs:191 shows a bare `x` emitted as `Keyword`.

So a word's final kind depends on where the grammar consumes it. `Class` fixes the facts and the
default, and `Event::Token { kind }` stays. This is the one place where direction C as briefed
("resolve into its final classification") is wrong. A word's final kind is a grammar decision, and
up-front resolution can only fix the facts that decision reads. Every other class (literal,
punctuation, trivia, malformed, form) does get its final kind at retokenize time. I kept the
current behaviour here and did not judge whether it is the right policy. That is a separate
question.

**FoundToken::describe** (error.rs:148). It no longer needs `&Input`, and the special case before the
match goes away:

```rust
pub(crate) fn describe(token: Lexeme<'_>) -> Self {
    match token.class {
        Class::Word(WordClass { keyword: Some(KeywordClass::Reserved), .. }) => Self::Keyword(Word::other(token.text)),
        Class::Word(WordClass { as_name: NameUse::NotNameShaped, .. }) => Self::Unrecognized,
        Class::Word(_) => Self::Identifier(token.text.into()),
        Class::Form { form, .. } => Self::TokenForm(/* the form's Name */),
        Class::Punct(_) => Self::Symbol(symbol_of(token.text)),
        // literals and quoted names: as today, contents never kept (R10)
        ...
    }
}
```

`FoundToken::Custom` becomes `FoundToken::TokenForm(Name)`, so the message can name the form: "a
`stage` token" instead of "a dialect-specific token". `FoundToken` is public, so this changes its
API. One test asserts the old variant (tests.rs:1525).

**Engine** (engine.rs:458-480, 555). `at_token_form` compares ids. It has no prefix check and no
`starts_with`:

```rust
fn at_token_form(parser: &Parser<'_>, dialect: &Dialect, offset: usize, name: &Name) -> bool {
    let wanted = dialect.token_form_named(name);
    parser.nth(offset).is_some_and(|t| matches!(t.class, Class::Form { form, .. } if Some(form) == wanted))
}
```

`is_token_form` is deleted. `at_word`, `at_symbol`, `at_bare_word` and `at_number` become class
matches. `clean_token` becomes unnecessary, because `Malformed` never matches those arms. The
`Rule::Token` error at engine.rs:556 reads the prefix from `dialect.token_form(id)`. M20-03 deletes
the `Rule` interpreter, so these engine edits are short-lived. The hook API that replaces them
(`ParserApi`, M20-10) should be written against `Class` from the start (§7).

**Tree building** (tree.rs:39). `flush_trivia` emits `token.class.default_kind()`. Only trivia
reaches it, and trivia kinds are fixed. `build_tree` needs no dialect for tokens.

## 4. The same-prefix collision

The collision exists today because a form is found again from its text in three places: gluing,
`token_kind` and `is_token_form`. Under C, a form is resolved once, at gluing, into a `FormId`, and
nothing compares prefixes after that. That moves the question to one function,
`token_form_by_prefix`, but does not answer it. Two forms `@stage` and `@var`, with the same prefix
and the same payload (one word), are the same token at retokenize time. By design, resolve-once
decides before the grammar has any context. So C says the ambiguity cannot be represented and
rejects it when the dialect is built:

- At `syntax.rs:193`, next to the duplicate-name check, add
  `DialectError::DuplicateTokenFormPrefix { prefix, first: Name, second: Name }`. Then
  `token_form_by_prefix` is unambiguous, and the silent "first match wins" in `Dialect::token_kind`
  goes away.
- A dialect where one prefix really has several meanings declares one form (`at`). The grammar
  gives it a meaning by position, through the node that wraps it (`StageReference`,
  `VariableRef`). Words already work this way: the token says what it is lexically, and the node
  says what it means.
- Later, the key can widen from `prefix` to `(prefix, payload shape)` (§7). Forms that differ in
  shape then become distinguishable at retokenize time: `@stage` (a word) and `@~` (bare), or `@@x`
  and `@x` (the longest prefix wins). The build check moves to the same key. A second form with the
  same prefix and the same shape stays rejected.

## 5. Docs and decisions

LEXING.md describes the current design, so it needs these changes. None of them counts against C:

- The `Input` row of the pipeline: its output becomes "`Lexeme` (text, span, `Class`)", not "keyword
  or identifier, glued `@stage` forms, SyntaxKind".
- Add `Lexeme`, `Class` and `FormId` to "Types on this path".
- The scanner section's "unknown ASCII punctuation is returned ... for the parser adapter to
  interpret" becomes "`Input` turns it into a form or `Malformed`".
- The doc can state "`Input` resolves each token once, and a word's tree kind is chosen by the
  grammar" as the rule, instead of describing per-call mapping.
- If the doc is being reworked anyway, the lexer's `Punctuation` and `Unknown` kinds deserve a look.
  Under C, both only ever become `Malformed` or a form.

Other docs:

- `decisions.md`: nothing is overturned. Add to D90's parser-engine bullet: "token forms and every
  token's dialect class are resolved once in the parser's input; the lexer has no dialect token
  kinds". The duplicate-prefix rejection is a dialect-authoring rule and arguably deserves a
  D-number.
- `design.md:30`: the lexer row already says "decide keywords (the dialect does)". Add "or token forms".
- `GLOSSARY.md`: add **Token form** ("a declared punctuation prefix glued to a following word, one
  token with its own kind").
- Tickets: M20-10 moves token forms into `Syntax` and should carry `FormId` with them. M20-03's
  note "hooks see `TokenKind::String`" becomes "hooks see `Class`".

## 6. Blast radius

| File | Sites touched (approx.) |
|---|---|
| chronicle-lexer/src/lib.rs | 2: the `Custom` variant and its doc, plus `Token::reclassified` |
| chronicle-parser/src/input.rs | rewritten, about 120 lines: `Lexeme`, `Class`, `classify`, `retokenize`; `syntax_kind` deleted |
| chronicle-parser/src/parser.rs | about 25: 15 `TokenKind::`, 2 `syntax_kind`, 2 `is_identifier`, 1 `keyword_class`, `Token` to `Lexeme` in 8 signatures |
| chronicle-parser/src/grammar/engine.rs | about 12: 7 `TokenKind::`, `at_token_form`, `is_token_form`, the `Rule::Token` message, `clean_token` |
| grammar/expr.rs, select.rs, from.rs, name.rs | 7 `TokenKind::` checks become `Class` matches |
| chronicle-parser/src/error.rs | `describe`, `FoundToken::Custom`, 8 constructors taking `Token` (they read only text and span) |
| chronicle-parser/src/tree.rs | 1 |
| chronicle-dialect: dialect.rs, spec.rs, syntax.rs | 2 functions replaced by 4, `FormId`, 1 build check and its `DialectError` variant |
| Total | about 75 call sites in 12 files; most of the 16 `error().is_none()` guards disappear |

Test churn is small. The CST does not change, so no tree snapshot moves, and that is the main
safety net: the conformance harness and the corpus ratchet (D86) must not change. Tests to edit:

- tests.rs:209-216: the `TokenKind::Word` and `syntax_kind` assertions become `Class` assertions.
- tests.rs:1525: `FoundToken::Custom`.
- chronicle-dialects/src/snowflake.rs:66-67 and 110-112: `is_word_prefix` and `token_kind` become
  id-based calls.
- dialect.rs:977 and 1110.

New tests:

- the duplicate-prefix rejection
- `@ stage` with a gap is still `Malformed` followed by a word
- two forms with different prefixes get different `FormId`s
- a temporary test that `classify` agrees with the old `syntax_kind` over the corpus. Land it
  first and delete it together with `syntax_kind`.

## 7. Risks, open questions, and what C makes harder

**Risks.**

- `Lexeme` and the lexer's `Token` are both "a token" in prose. One option is to keep `Lexeme`
  crate-private and use the glossary's **Token** for both. The other is to name it
  `parser::Token` and import the lexer's as `lexer::Token`. That naming choice is for the user.
- `Lexeme` is about the same size as `Token`. The gain is that `keyword_class` and
  `is_reserved_as_name` are linear scans over the dialect's words (dialect.rs:302). Today they run
  on every peek-and-test; under C they run once per word.
- Most of the churn comes from replacing `Token` across the parser, not from the `Custom` fix. If
  the user only wants the smallest change that satisfies the hard rule, C does more than that.

**Open questions.**

1. Should `FoundToken` carry the form's `Name` or a `FormId`? I recommend `Name`, because an error
   should stay meaningful without its dialect (R9).
2. Should the duplicate-prefix rejection be a recorded decision, or builder validation only?
3. Should `ParserApi` (M20-10) expose `Class` to hooks? I recommend yes. Hooks would then get the
   same resolved facts as the built-in grammar and never see `TokenKind`, which matches D90's "the
   engine owns the token cursor" better than handing hooks a lexer type.

**What C makes harder.** Under resolve-once, every token decision that does not depend on position
is made in `retokenize`, and every decision that does depend on position must stay in the grammar.

- *Snowflake `@stage/path/file.csv`, `@~`, `@%table`.* These still fit, as payload shapes on a
  form (`Word`, `Path`, `Bare`, `Table`) that `retokenize` glues by adjacency. `/` and `%` are lexer
  `Operator`s, so the gluing loop has to consume several tokens. That works, but `retokenize` then
  becomes a small dialect-driven tokenizer. Its rules must stay declarative data on `TokenForm`,
  not hooks, or the line between the lexer and `Input` blurs.
- *The same characters with a meaning that depends on position.* Postgres has a prefix operator
  `@` (`@x` is absolute value). If such a dialect also declared an `@` form, adjacency alone
  decides, both today and under C, so `@x` would always be a form. Only a lazy design, where the
  grammar asks for a form only where one can appear, handles this, and C rules that design out. If
  it ever matters, the fix is an escape hatch: `Class::Form` keeps the prefix span so the grammar
  can split it back into an operator and a word. That is ugly, so check whether it is needed
  before adopting C.
- *`$1` positional parameters.* These are already a lexer category (`ParameterStyles::dollar_number`,
  `TokenKind::Parameter`). They are not a form and are unaffected.
- *Postgres `::`.* This is a lexer `Operator` handled by the operator table (and gated by M20-03).
  It is unaffected.
- *Contextual keywords.* Words reserved only in some dialects, or non-reserved words used as names,
  are unaffected, because `WordClass` stores facts and leaves the final kind to the grammar. A
  dialect whose word classes change partway through a file would break the "once" assumption.
  That needs a stateful tokenizer, and every direction has trouble with it.

**Verdict.** C is right for the facts and wrong for a word's final kind. The strongest version of C
resolves lexical facts, dialect facts and form identity once into `Class`. It leaves a word's final
tree kind to the grammar and rejects ambiguous same-prefix forms when the dialect is built. It
removes `TokenKind::Custom` cleanly and cuts repeated dialect lookups. Its cost is a `Token` to
`Lexeme` change across the parser, and it gives up lazy, grammar-driven re-tokenization later.
