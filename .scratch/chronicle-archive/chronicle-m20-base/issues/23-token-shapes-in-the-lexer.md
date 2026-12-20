# M20-23 Token shapes in the lexer; no unclassified tokens

Type: task
Status: resolved
Blocked by: chronicle-m20-base/22

## Goal

The lexer runs the token shapes a dialect declares, and the parser stops gluing tokens (D91). Today the lexer passes undeclared ASCII characters on as `Punctuation`, and the parser's `retokenize` glues a declared prefix and the word after it into a `TokenKind::Custom` token. A form is found by its prefix character only, so two forms that share a prefix cannot be told apart. After this ticket:

- a dialect declares a **word prefix** (a symbol directly followed by a word is one token), and the lexer emits a `PrefixedWord` token;
- the grammar gives that token its meaning and tree kind where it parses it;
- a character that is neither in the common lexical set nor declared is an error token.

The analysis behind this is in `.scratch/chronicle-reviews/2026-12-18-custom-token/`.

## Slice

In Snowflake, `SELECT a FROM @stage` parses with `@stage` as one `PrefixedWord` token under a `StageName` node. `@ stage` is two tokens and fails where a stage is expected. In `ansi`, `@` is an `UnexpectedCharacter` error token at its exact span.

## Touches

- **Lexer:**
  - `LexicalConfig` gains word prefixes as declared data, named for the behaviour (D91);
  - the scanner ends a `PrefixedWord` after the word only when the word starts exactly where the prefix ends (no gap, no trivia);
  - delete `RawKind::Punctuation` and `TokenKind::Punctuation`: an undeclared character is `Unknown` with `UnexpectedCharacter`;
  - delete `TokenKind::Custom` and `Token::reclassified`, and make `Token::new` crate-private;
  - the lexer names no form and no dialect.
- **Parser input:** `retokenize` keeps no gluing and no reclassification. `Input::syntax_kind` loses its `Custom` arm.
- **Grammar:**
  - a token-form rule matches a `PrefixedWord` with its prefix, and the rule's node gives it its tree kind (`StageName`);
  - `at_token_form` and `is_token_form` compare the token's kind and prefix, not its text;
  - two forms with the same prefix in the same grammar position are rejected when the dialect is built, by the existing ambiguity check.
- **Dialect:**
  - `token_form(name, prefix)` becomes a word-prefix declaration (lexical) plus the grammar rule that uses it;
  - delete `Dialect::is_word_prefix` and `Dialect::token_kind`'s lookup by prefix.
- **Errors:** `FoundToken::Custom` becomes `FoundToken::PrefixedWord` (the prefix and the word, both as written: names, not literals, R10).
- **Snowflake** (`chronicle-dialects/src/snowflake.rs`) and the authoring doc example (`chronicle-authoring/src/lib.rs`) declare `@` as a word prefix.

## Notes

- **The hook API.** M20-11 gives a table-factor place and M20-03 deletes the `Rule` interpreter. Until then, the interpreter's `Rule::Token` / `Terminal::Token` match `PrefixedWord`. When 03 ports Snowflake's stage source to a hook, the hook matches a `PrefixedWord` by its prefix. No string-named link to a form remains (D73).
- **One limit.** A word prefix applies everywhere in the text. A dialect declares one only where the spelling can mean nothing else (D91). Snowflake therefore declares `:` as a plain symbol, and its grammar later (in its hooks) reads `:` + name as a bind variable at an operand's start and as path access after an expression. SQLite keeps `:name` as a declared shape.
- **Later shapes need no new machinery:** `@~` is a declared symbol (longest match), `@%t` the prefix `@%`, and `@db.schema.stage` the token `@db` followed by a qualified name in the grammar.

## Done when

Tests first (conventions.md).

- Snowflake: `@stage` is one `PrefixedWord` token with its exact span; `@ stage` and `@/*x*/stage` are two tokens; `SELECT a FROM @stage` gives a `StageName` node, and lowering still reports it as Snowflake's dialect syntax
- `ansi`: `SELECT @x` has an `UnexpectedCharacter` error token covering `@` (R8, R11)
- every character that is neither in the set nor declared lexes as an error token in every built-in dialect; a test sweeps the ASCII printable range for each dialect
- `TokenKind::Custom`, `TokenKind::Punctuation`, `RawKind::Punctuation` and `Token::reclassified` are deleted, and `retokenize` glues nothing (R14)
- fixtures, the conformance harness and the corpus accepted-lists are unchanged, except for the changes listed in this ticket's Answer

## Out of scope

- Snowflake's bind-variable and path-access grammar (its hooks, after 03); here Snowflake only declares `:` as a plain symbol
- the hook version of Snowflake's stage source (03)

## Docs

- `chronicle-lexer/LEXING.md` "Where the code is today" (remove the `Punctuation` line); `chronicle-parser/README.md` (the pipeline line: `Input` no longer glues); GLOSSARY.md if "token shape" needs an entry

## Answer

Built 19 December 2026; awaiting review.

**Rulings taken while building:**

- **A word prefix is lexical data:** `LexicalConfig::word_prefixes: Vec<Symbol>`. The scanner glues a prefix to a word only when a word starts exactly where the prefix ends (no gap, no trivia). Where two prefixes match, the longer wins. A prefixed word wins over a symbol with the same spelling (`@x` with `@` declared both ways). A prefix with no word directly after it is a symbol only if `symbols` declares it; otherwise it is an `UnexpectedCharacter` error token. The word ends where any word ends, and the lexer checks it once: `@café` under an ASCII repertoire is one `PrefixedWord` with `InvalidName` over all of it (extent before validity, D91).
- **`Token::word_prefix()`** gives the prefix as written, for a `PrefixedWord` and no other kind. The grammar compares this prefix and the token's kind, never the text. 24 moves it onto the token's shape.
- **The tree kind belongs to the grammar.** The token itself has the core kind `SyntaxKind::PrefixedWord`. Where a token-form rule parses it, the rule wraps it in a node named after the form (`stage` gives `StageName`). `TokenForm::kind_name` now gives `<Form>Name`, and `StageToken` is gone. Snowflake's tree is `StageReference` > `StageName` > `PrefixedWord("@stage")`.
- **`token_form(name, prefix)` takes a `Symbol`**, and `Symbol::At` is new. The build fails with `DialectError::UndeclaredWordPrefix` when a form's prefix, or an inherited form's, is not in the dialect's `word_prefixes`. This replaces `InvalidPrefix`: `Symbol` already validates the spelling.
- **Same prefix, same position:** the dispatch check keys a token form by its prefix, so two forms with one prefix in one position are `AmbiguousForms`. In different positions they build.
- **`FoundToken::PrefixedWord { prefix, word }`** replaces `Custom` and is shown as written (`` `@stage` ``).
- Deleted: `TokenKind::Custom`, `TokenKind::Punctuation`, `RawKind::Punctuation`, `Token::reclassified`, `Dialect::is_word_prefix` and `Dialect::token_kind`. `Token::new` is crate-private. The parser's `Input` only collects the lexer's tokens.

**After review** (two reviewers, cross-checked, 19 December 2026):

- **Hooks:** a token form that a hook eats (`ParserApi::eat(Terminal::Token)`) is now wrapped in its `<Form>Name` node, as in a rule. Both paths read `Dialect::token_form_kind`.
- **Prefixes are compared by spelling** in the build checks, as the lexer and `LexicalConfig::declares` compare them. `Symbol::Custom("@")` and `Symbol::At` are one prefix. An ambiguity names the token as `@<word>`, not one of the forms.
- **A word prefix is validated when the dialect is built** (`DialectError::InvalidWordPrefix` with a `WordPrefixConflict`). It fails if it is not a symbol, is a common-set symbol (the set is fixed, D91), starts a comment, or is read first by a declared parameter style (`?`, `:name`) or by bracket quotes (`[`). `LexicalConfig::check_word_prefix` mirrors the scanner's dispatch order.
- `word_prefix_len` carries `SCAFFOLD(M20-24)`, and `classify_raw_kind` and its `unreachable!` arms are gone: `Lexer::next_token` matches every raw kind (R14).
- New tests: ansi `SELECT @x` (an `UnexpectedCharacter` token covering exactly `@`); the real Snowflake tree (`StageReference` > `StageName` > `PrefixedWord`); same-prefix forms in different positions (a table source and a clause) build; `@X'01'` is `@X` then a string. The ASCII sweep also checks that a character the set or the dialect covers is never `Unknown`.
- The Snowflake comment lists `@~`, `@%t` and `@"name"` as known gaps, and no longer states as fact that `@` means nothing else.

**Changes to fixtures** (the conformance fixtures and the corpus accepted list are unchanged):

- `chronicle-dialects/tests/lexical.rs`: a character that is neither in the set nor declared (`{` `}` in Postgres and SQLite, `!` in `ansi`) is now `Unknown` with `UnexpectedCharacter`, not `Punctuation`. New tests: a sweep of the printable ASCII range in every built-in dialect, and Snowflake's `@stage`, `@ stage` and `@/*x*/stage`.

**Not traced:** Snowflake's `@` word prefix has no citation in the research notes (no SF-* source names stages). The comment in `snowflake.rs` says so.
