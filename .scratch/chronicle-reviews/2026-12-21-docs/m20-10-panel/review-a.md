# Reviewer A: Chronicle M20-10 (dialect layer split)

Scope: `git diff HEAD -M` plus the untracked new files. Read-only. Every finding below was checked against the code. I did not re-run the test suites; the brief says they passed.

## Summary

The split follows the ticket closely. `DialectError` Display text is byte-identical to the old text apart from the new `NoStatements` message. I diffed the old and new Display strings to confirm. The `ParserApi` public methods are the same as before. `compile.rs` differs from the old `syntax.rs` only by the type rename and by moving type, word-prefix and string-prefix validation out. I found **one behaviour change that breaks "error messages unchanged"**: the parser's error text and a diagnostic code now say "syntax" instead of "dialect" (A1). The rest are refactor and convention points. The biggest are three hand-rolled test dialect assemblers (A2), `PartialEq` on `Syntax` and `Dialect` that compares labels by their string (A3), `QuotedPath` validation split from `NameRules` (A4), and test gaps for the parser-level `SyntaxError` lexer variants and `Parser::lend` (A5, A6). I found nothing wrong in `Words`, `TypeSpellings` or the `lend` mechanics beyond the points listed.

## Findings

### A1. bug (behaviour change): user-visible parser errors and a diagnostic code were reworded

- Files: `rust/crates/chronicle-parser/src/error.rs:323, 439, 555, 578, 581, 692`
- Evidence (old → new):
  - `"this dialect has no way to quote an identifier, so choose another name"` → `"this syntax has no way to quote an identifier, so choose another name"`
  - `"this is a fault in the dialect: its hook must consume the words it was chosen by"` → `"...fault in the syntax: ..."`
  - `"chronicle::dialect::hook_made_no_progress"` → `"chronicle::syntax::hook_made_no_progress"` (the diagnostic `Code`)
  - `"not a name in this dialect"` → `"not a name in this syntax"`
  - `"not a number in this dialect"` → `"not a number in this syntax"`
  - `"the dialect's `{hook}` hook consumed no input"` → `"the syntax's `{hook}` hook consumed no input"`
- Why it matters: the ticket says "Error messages stay as they are today" and "Behaviour does not change". No ruling or decision asks for this rewording. The label, help and diagnostic code reach CLI users, and the code is a stable identifier tools may match on. The conformance harness and the tests do not assert these strings: grep finds the old and new text only in `error.rs` and `engine.rs`. So nothing flagged the change.
- Fix: revert all six strings and the code to the "dialect" wording. If "syntax" is wanted, make it a separate, recorded change.

### A2. refactor: three hand-rolled test-dialect assemblers, one of them with a fake method

- Files: `chronicle-parser/src/test_dialect.rs` (about 150 lines), `chronicle-ast/src/lower.rs:717-800` (`TestDialect` and `TestDialectBuilder`), and the views tests (not read; the diff shows views tests building their own parts).
- Evidence: `chronicle-ast/src/lower.rs:759` has `fn extends(self, _ansi: TestDialect) -> Self { self }`, which ignores its argument. It exists only so the old test call sites compile. The ast `build()` uses `.expect("a test's words are valid")`.
- Why it matters:
  - Each copy re-implements what `Dialect::builder` does (words, name rules, types, syntax assembly), so each can drift from the real assembler.
  - The ticket's preferred route was integration tests with a dev-dependency on `chronicle-dialects`.
  - `chronicle-ast` does not sit under `chronicle-dialects` or `chronicle-authoring` in the dependency graph. authoring depends on views, parser, language, lexer, source, syntax and diagnostics, not on ast. A dev-dependency on `chronicle-dialects` from ast would therefore not create a cycle. The binder and catalog already do this.
  - The parser genuinely cannot use authoring, so `test_dialect.rs` is justified there. It still duplicates the assembly, and it should say so in its doc comment.
- Fix:
  - In `chronicle-ast`, add a `chronicle-dialects` dev-dependency, as the ticket and the binder and catalog do, and delete the local `TestDialect` and `TestDialectBuilder`.
  - Do the same for views if its tests can use it.
  - Keep `parser/src/test_dialect.rs`, and add a test that guards against drift. For example, assert that `TestDialect::builder("x", ansi::lexical()).build()` and `ansi::syntax()` agree on words and grammar.

### A3. refactor / ruling tension (D21): `Syntax` and `Dialect` equality compares labels through their string

- Files: `chronicle-parser/src/syntax/mod.rs:54-63`, `chronicle-authoring/src/dialect.rs:47-50` (`#[derive(PartialEq, Eq)]` on `DialectConfig` and `Dialect`).
- Evidence: `self.0.label.to_string() == other.0.label.to_string() && ...`
- Why it matters:
  - D21 and the ticket make `DialectLabel` display-only, "so the name can be shown but not branched on". It has a `compile_fail` test for that. `Syntax::eq` gets around this by comparing the displayed string.
  - Nothing in production code needs `Syntax: PartialEq` or `Dialect: PartialEq`. The callers I found are tests: `assert_ne!(snowflake, crate::ansi::dialect())` in `snowflake.rs`, and `assert_eq!(empty, Err(DialectError::NoStatements))` in `authoring/src/dialect.rs:1735`, which needs `Result<Dialect, _>: PartialEq`. I did not grep every crate. Check with a build before removing.
  - The two-way `||` in `eq` is also unusual: pointer equality or deep equality.
- Fix: drop `PartialEq` and `Eq` from `Syntax` and `Dialect`, and use `matches!` or `unwrap_err()` in those tests. If equality is truly needed, use `Arc::ptr_eq` only, and document that it is identity. Also remove `PartialEq` from `Grammar`, `HookSlot` and `ExtensionSlot` if nothing else needs it.

### A4. refactor (R5): `NameRules` can hold a quoted path for a quote it does not have

- Files: `chronicle-language/src/name_rules.rs` (`NameRulesBuilder::build`), `chronicle-authoring/src/dialect.rs:381, 555-563` (a duplicate `quoted_paths` list plus a copy of `identifier_quotes`).
- Evidence: `build()` filters the *base's* paths against `identifier_quotes` but accepts *this builder's* `quoted_path(quote)` without a check:

  ```rust
  for quote in self.quoted_paths { if !quoted_paths.contains(&quote) { quoted_paths.push(quote); } }
  ```

  `DialectBuilder` therefore keeps its own `quoted_paths: Vec<IdentifierQuote>` and `identifier_quotes` to check them afterwards with `QuotedPathForUndeclaredQuote`.
- Why it matters: `NameRules` is a validated type (R5), but an invalid combination can still be built outside authoring. The ast test builder does `quoted_path(Backtick)` plus `.identifier_quotes(self.quotes)` with no check at all. The builder is also already given the identifier quotes, so the "only the assembly sees both" reason in the ticket no longer holds for this check.
- Fix (if the ticket's allocation of this error to authoring can be reopened): add `NameRulesError::QuotedPathForUndeclaredQuote { quote }`. Check it in `NameRulesBuilder::build` and map it in `From<NameRulesError> for DialectError`. This removes the duplicated builder fields in `DialectBuilder`. If the ruling stays, record in the `NameRules` docs that `quoted_path` is unchecked there.

### A5. refactor (R3/DRY): each layer's error text is written out in full two or three times

- Files: `chronicle-lexer/src/config.rs` (`LexicalConfigError` Display), `chronicle-parser/src/syntax/mod.rs:492-577` (`SyntaxError` Display), `chronicle-authoring/src/dialect.rs:260-345` (`DialectError` Display).
- Evidence:
  - `SyntaxError` Display for `InvalidWordPrefix` and `InvalidStringPrefix` rebuilds a `LexicalConfigError` by cloning the prefix, just to call its `fmt`.
  - `DialectError` repeats the `LexicalConfigError`, `SyntaxError`, `WordsError`, `NameRulesError` and `TypeSpellingsError` strings word for word. The flat-enum approach is correct per R3, but the text is not tied to one source.
- Why it matters: the only protection against drift is a test per message. No test checks that `DialectError::from(e).to_string() == e.to_string()` for each source error.
- Fix, either of:
  - (a) Add one table-driven test that builds each source error, converts it, and asserts equal Display. Cheap, and it enforces "each flattened variant keeps its Display text".
  - (b) Have `DialectError::fmt` delegate to the source error's `fmt` by rebuilding it, as `SyntaxError` already does for the lexer variants. That is more code, so prefer (a).

### A6. refactor: dead variant and stale text left in the parser

- `chronicle-parser/src/syntax/mod.rs:338-352`: `Construct::Type` is no longer produced by anything in the parser. The type-spelling checks moved to `chronicle-language`. Only `chronicle-authoring/src/dialect.rs:604, 608` build it, to reuse the old `InvalidName`/`DuplicateName` Display. That puts a parser type in an authoring error only to keep the message. Options: leave it and say so in a comment, or give `DialectError` its own two variants for type spellings with the same Display text.
- `chronicle-language/src/type_spellings.rs:165`: `"... is not a valid type name (nodes are CamelCase; everything else is lower_snake_case)"` is misleading for a type spelling. It is a verbatim carry-over, so the ticket's "messages unchanged" rule forbids changing it here. Flag it for later.
- `chronicle-authoring/src/dialect.rs:91`: `/// The data types this dialect spells, ANSI ones first.` is false for a dialect with no base (D74).

### A7. convention (SCAFFOLD markers)

- Conventions R14: `// SCAFFOLD(Mn): remove when ...`. Several markers name the milestone but give no removal condition:
  - `chronicle-authoring/src/dialect.rs:391, 404, 674` ("SCAFFOLD(M20-12): the parser's ANSI parts", "start from the ANSI parts the parser holds"). Line 404 does add "Only `chronicle_dialects::ansi` calls this", but no "remove when".
  - `chronicle-authoring/src/lib.rs:86`, `chronicle-parser/src/syntax/mod.rs:217, 242`.
- `chronicle-authoring/src/lib.rs:88` (`pub use chronicle_parser::ansi::lexical as ansi_lexical`) is a public scaffold item that the ticket does not list. The ticket allows only `.ansi_grammar()` in authoring. It is needed because `chronicle-dialects` can only reach the parser's ANSI lexing through authoring. It is marked, but add it to the ticket or the Notes so it is removed with M20-12.
- Fix: write "remove when M20-12 moves ANSI's parts into `chronicle-dialects`" on each marker, so that `grep SCAFFOLD(M20-12)` gives a complete removal checklist.

### A8. refactor (test coverage): parser-level lexer-error flattening and `Parser::lend` are untested

- `SyntaxError::InvalidWordPrefix` and `SyntaxError::InvalidStringPrefix` appear in the parser only in `syntax/mod.rs` itself. A grep of `chronicle-parser/src/tests.rs` and `syntax/hook_tests.rs` finds no test. The only coverage is through `DialectError` in authoring (`dialect.rs:1615-1660`). The ticket says building `Syntax` runs `LexicalConfig::check` and `SyntaxError` flattens it (R3). The two parser-level variants and their Display (which rebuilds a `LexicalConfigError`) should be tested where they are defined.
- `Parser::lend` (`chronicle-parser/src/parser.rs:93`) swaps in a fresh `Parser` and relies on the caller writing it back. The hook tests cover balanced events and recovery, so the mechanism is exercised indirectly. There is no test that depth, `open` and `parens` survive a hook that calls `name_path` or fails. This is low risk, since the whole `Parser` is moved, but it is the one new unsafe-feeling mechanism.
- Fix: add one `Syntax::builder(...).build(...)` test per lexer variant asserting `matches!`, and one hook test that fails after consuming tokens and checks the following statement's events.

### A9. nit: API shape and naming

- `chronicle-authoring/src/dialect.rs:392` (`DialectBuilder::extends(Dialect)`) takes the base by value, while `SyntaxBuilder::extends(&Syntax)`, `WordsBuilder::extends(&Words)`, `NameRulesBuilder::extends(&NameRules)` and `TypeSpellingsBuilder::extends(&…)` take a reference. `Dialect` is `Clone` over an `Arc`, so a `&Dialect` would be consistent. Changing it touches every call site (`.extends(ansi::dialect())`), so decide before 12.
- `Dialect::syntax()` returns `&Syntax`, and `Parse::syntax()` returns the tree root. The ticket accepts this explicitly. Still a trap for readers.
- `chronicle-binder/src/bind.rs`: `let dialect = Parts { ... }` holds no dialect; the name `dialect` is misleading since D21 says the binder never has one. Rename to `parts`.
- `Dialect` stores `name: Box<str>` and the label inside `Syntax`. Both come from the same string. A one-line comment saying why both exist would help; `DialectLabel` cannot give the name back as `&str`.
- `chronicle-parser/src/constructs.rs`: the free `added_constructs(&Syntax)` and `Parse::added_constructs()` both exist. The ticket asks for both. The free function's only external user is one test in `chronicle-dialects/src/sqlite.rs:365`; review at 12.
- Doc example at `chronicle-authoring/src/dialect.rs:7-14`: the `use` lines are in a scattered order, split by blank lines.

### A10. nit: ticket status

- `.scratch/chronicle-m20-base/issues/10-dialect-layer-split.md` still has the old `Status:` line (I could not re-read it from that path; the file was readable earlier through the git diff). The diff only adds the 21 December build comment. If status is meant to go to done in this change, update it with the roadmap row. If it follows the commit, ignore this.

## Areas checked with no findings

- `chronicle-lexer/src/config.rs` `LexicalConfig::check` and `LexicalConfigError`: first-problem order, messages and tests by variant all match the old `check_word_prefix` and `StringPrefix::check` behaviour. `check_word_prefix` was removed with no leftover callers (R14).
- `chronicle-parser/src/hook.rs` and `grammar/engine.rs` (`ParserApi`, `Reported`, `run_hook`): same public methods as before. Error handling is equivalent: an error not returned is dropped, as before. The `HookEngine`, `hook::run` and `ErrorId` deletions are complete. No `unreachable!`.
- `compile.rs` against the old `syntax.rs`: no semantic changes beyond moved checks. The order of checks (token forms, then lexical check, then undeclared word prefix, then levels, and so on) is unchanged.
- `DialectError` Display strings: identical to the old set, plus the new `NoStatements`.
- R13: `#[non_exhaustive]` remains only on structs (`spec.rs`, `TypeSpec`). It is gone from `Expectation`, `Delimiter` and `RelatedKind`.
- `Words`, `NameRules`, `TypeSpellings`, `DialectLabel` (`compile_fail` test present): shapes and errors are specific, flat, and typed. No bool flags or ad hoc tuples found.
- D74 `NoStatements` and the no-base / with-base tests (`dialect.rs:1686-1740`) match the ticket's "Done when" items. D82 (no word fallback) is honoured: ANSI's word data lives in `chronicle-parser/src/ansi/mod.rs`.
- Binder and catalog take `&NameRules`, `&Words` and `&DialectLabel`; no `Dialect` in their non-test code.

Report file: `/private/tmp/claude-501/s/036527588249/scratchpad/review/reviewer-a.md`
