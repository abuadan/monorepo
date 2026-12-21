# Reviewer B: M20-10 dialect layer split

Method: read the ticket, D21/D74/D82/D90/D91, conventions, design.md; read every Cargo.toml and BUILD.bazel in the touched crates; grepped `use` paths per crate against declared deps; compared test names old `chronicle-dialect` vs new homes; diffed the docs; compared the old and new `DialectError` message strings. Read only; I did not build or run anything (the brief's passing results taken as given).

## Verdict by area

1. **Layering**: clean. Nothing below authoring depends on authoring/dialects outside `#[cfg(test)]` (checked binder `not_checked.rs:75`, `suggest.rs:370`, catalog `change.rs:45`, `key.rs:147`; all test modules). `chronicle-views` normal deps are language, syntax, types only. Cargo and Bazel deps match crate by crate, including dev-deps, `cargo_build_script` and `rust_doc_test` for language/authoring/dialects. One unused dev-dep pair (B1) and one redundant Bazel dep (B9).
2. **API surface**: nothing that should obviously be `pub(crate)`; SCAFFOLD(M20-12) is on every scaffold item I found (parser `ansi/mod.rs:1`, `syntax/mod.rs:217,242`, authoring `lib.rs:86,145`, `dialect.rs:391,404,674`, dialects `ansi.rs:3`). Findings are duplication and leakage of `&Syntax` (B6, B7).
3. **Tests**: nothing deleted without a replacement. Old `dialect.rs` 24 tests, all present in authoring (one renamed, 4 new); `hook_tests` 8 present; names/spec/operators identical; `operator_form` and `lib.rs` tests moved to `chronicle-language` (`an_ansi_word_is_the_same_whichever_way_it_is_made`, keyword tests). The old `keyword_classes_distinguish_reserved_and_non_reserved_words` was split: the sorted/disjoint/330 asserts live in language `tests.rs:52-59`; the `classify` asserts (select/JSON/absolute/LIMIT/qualify/frobnicate) are covered by authoring `the_ansi_baseline_matches_the_keyword_tables` (`dialect.rs:700-722`) for select/absolute/qualify/frobnicate; `JSON` and `LIMIT` class are no longer asserted anywhere (trivial). One gap: B5.
4. **Docs**: two stale claims (B2, B3), one soft overstatement (B4).
5. **Refactors**: B6 to B10.

## Findings

### B1 (convention) unused dev-dependency `chronicle-parser` in binder and catalog

- `rust/crates/chronicle-binder/Cargo.toml:17` `chronicle-parser = { path = "../chronicle-parser" }`; `chronicle-binder/BUILD.bazel:35` `"//rust/crates/chronicle-parser"`; `chronicle-catalog/Cargo.toml:14`; `chronicle-catalog/BUILD.bazel:32`.
- Evidence: `grep -rn chronicle_parser chronicle-binder chronicle-catalog --include=*.rs` returns nothing. At HEAD the tests used `chronicle_parser::parse` (`binder/src/tests.rs:7`, `not_checked.rs:86`, `catalog/change.rs:55,82`, `key.rs:150`); they now call `chronicle_authoring::parse`.
- Why: an unused dependency; D83 says Bazel mirrors Cargo, so it is wrong in both places and drags the parser into two test builds for nothing.
- Fix: delete the line from both `Cargo.toml`s and both `rust_test` `deps` lists; refresh `Cargo.lock`.

### B2 (convention, stale doc) KEYWORDS.md names a function that no longer exists

- `rust/crates/chronicle-language/KEYWORDS.md:57-58`: "`keywords::classify` returns `Reserved`, `NonReserved` or `None` for a spelling."
- Evidence: `keywords.rs` was stripped of `classify` in this diff (`-pub fn classify`); `grep -n "pub fn" chronicle-language/src/keywords.rs` shows only `iter`, `from_word`, `as_str`.
- Why: D82 (no built-in fallback) is the reason it was removed, so the doc contradicts the ruling it sits next to. The README table points readers at this file.
- Fix: say `build.rs` generates `keywords::NON_RESERVED`, and that a spelling's class is `Words::keyword_class` of a dialect's words (ANSI's: `chronicle_parser::ansi::words()` until M20-12).

### B3 (nit, stale doc) `NotCheckedReason::DialectSyntax` doc names a type the crate no longer sees

- `chronicle-ast/src/lib.rs:200`: "/// The dialect's name, as `Dialect::name` gives it."
- Evidence: the value is `parse.dialect().to_string()` (`chronicle-ast/src/lower.rs:123`), the label.
- Fix: "The dialect's name, as `Parse::dialect` shows it."

### B4 (nit, doc overstatement) D74 and the roadmap say SQLite starts from the common lexical set; the code extends ANSI

- `decisions.md` D74: "or starts from the common lexical set alone (D91), as SQLite does". `chronicle-dialects/src/sqlite.rs` now has `.extends(crate::ansi::dialect())` with the comment "SQLite extends ANSI until 12 makes it register ANSI's constructs one by one (D74)".
- Why: the decision text is the "current record, stated as true now", and it is not true for SQLite until M20-12. The ticket does admit this, but D74 does not.
- Fix: add "(SQLite will, from M20-12; until then it extends `ansi`)" to D74, or reword to "as SQLite will".

### B5 (refactor/test gap) no test pins that `DialectError` messages match `SyntaxError`'s

- `chronicle-authoring/src/dialect.rs:228-368` re-types about 20 `Display` messages that also live in `chronicle-parser/src/syntax/mod.rs:492+`. I diffed the old `dialect.rs` message strings against the new file: identical apart from the new `NoStatements`, so today they agree.
- Why: two copies of every message in two crates drift silently; the ticket's rule "each flattened variant keeps its Display text" is only enforced by this review. `every_layer_s_error_is_a_variant_of_dialect_error` (`dialect.rs:1745`) checks only 3 variants and no text.
- Fix (cheapest): one test that builds each `SyntaxError`/`LexicalConfigError`/`WordsError`/`NameRulesError`/`TypeSpellingsError` value and asserts `DialectError::from(e).to_string() == e.to_string()` (the language error `Display`s are the same strings only if they are; if they intentionally differ, say so). Better: have `DialectError::fmt` delegate to the layer error for the embedded variants (as `SyntaxError` already does for `LexicalConfigError`), which keeps R3's flat shape for matching and removes the copy.

### B6 (refactor) `Dialect::syntax()` makes `&Syntax` public API through `Dialect`

- `chronicle-authoring/src/dialect.rs:87`: `pub fn syntax(&self) -> &Syntax`.
- Evidence: the user's amendment removed `&Syntax` from `Parse`, but the only outside users are tests in `chronicle-dialects` (`sqlite.rs:344-365`, `snowflake.rs:148-213`), which read `hook_kind`, `select_clauses`, `table_sources`, `private_kind`, `token_forms`. Every one of those `Syntax` getters (`syntax/mod.rs:106-207`, 14 of them) is `pub` and used outside the parser only through this accessor.
- Why: a large public surface (grammar-table readers) exists only so tests in other crates can introspect. Not a ruling breach (the amendment was about `Parse`), but it widens the API that M20-11/12 will have to keep.
- Fix: keep, but add a doc line that it is for tools and tests; or move the introspection helpers behind a `#[doc(hidden)]`/test-support module; decide before M20-11 adds more places.

### B7 (nit) `Syntax::eq` compares labels by their text

- `chronicle-parser/src/syntax/mod.rs:55`: `self.0.label.to_string() == other.0.label.to_string()`.
- Why: D21 and the label's own docs say it is shown, never compared (`label.rs:5-8`); this is a compare through `Display`. Harmless for behaviour (it is `PartialEq` of two syntaxes, not a branch on the dialect) but it is the exact trick the label type was designed to prevent, and `Parse` derives `PartialEq` over it.
- Fix: drop the label from `eq` (two syntaxes that parse alike are equal) and change the doc comment "and are labelled alike"; or compare `Arc::ptr_eq` only.

### B8 (refactor) the label is turned back into a `String` in public, comparable types

- `chronicle-ast/src/lib.rs:199-206` `DialectSyntax { dialect: String, .. }` (derives `PartialEq`); `chronicle-binder/src/bind.rs:216` `dialect: dialect.label.to_string()` in `DefaultSchema`; `error.rs:105`.
- Why: D21 says the binder takes a label "that can be displayed but not compared"; these stores let a consumer match on `dialect == "snowflake"`. Pre-existing (the fields were `String` at HEAD) and the ticket does not ask for more; mention only as the next place the D21 intent leaks.
- Fix (later, with 07): carry the `DialectLabel` itself in those types, or format at the diagnostic only.

### B9 (nit) redundant Bazel dep

- `chronicle-authoring/BUILD.bazel` `rust_test(... crate = ":chronicle-authoring", deps = ["//rust/crates/chronicle-syntax"])`: `crate =` already inherits the library's deps, which include syntax. The unit tests need no dependency beyond the library (the `chronicle_dialects` mentions in `src` are doctest text only, correctly in `rust_doc_test`'s deps and Cargo dev-deps).
- Fix: delete the `deps` line.

### B10 (refactor) duplicated test scaffolding

- `chronicle-ast/src/lower.rs:710-800`: a hand-rolled `TestDialect`/`TestDialectBuilder` whose `extends(self, _ansi)` ignores its argument ("ANSI is always the base here") and uses `.expect` in `build`; `chronicle-parser/src/test_dialect.rs` (139 lines) is a second builder for the same job; `chronicle-authoring/src/lib.rs:145` and `dialect.rs:674` each define the same `ansi()` helper.
- Why: three copies of "ansi plus differences"; the ast one has a trap (`extends(x)` silently means ANSI).
- Fix: have the ast tests build with `Syntax::builder(..).ansi_grammar()`… not available outside authoring, so either (a) accept the copy until M20-12 deletes the scaffold (state that in a comment), or (b) make the authoring `ansi()` helper `pub(crate)` and reuse it in `lib.rs` tests. Not worth more before 12.

### B11 (nit) missing doc comments on new public items

- `Syntax::set_operators`, `Syntax::operators` (`syntax/mod.rs:110,114`), `Dialect::name` (`dialect.rs:116`), `DialectBuilder::build` (`dialect.rs:540`), `DialectError::EmptyName`, `TooManyLevels` have no `///` while their neighbours do.
- Fix: one line each.

### B12 (nit) D90 text and the scaffold

- D90 line 1: "no layer names a dialect except authoring, the built-in dialects and the front ends", and the parser row says it "holds no SQL words". `chronicle-parser` has `pub mod ansi` with the SQL:2023 lists, and authoring has `ansi_lexical` and `.ansi_grammar()`. design.md and the roadmap "Today" row do say so, and the ticket rules it, so this is not a departure; D90 itself carries no "until M20-12" note, unlike D74's neighbours. Optional one-clause addition to D90.

## Nothing found

- Behaviour/bug: nothing found in `ParserApi`/`Parser::lend` (`parser.rs:93`, `engine.rs:194-206`): the parser state (`pos`, `depth`, `open`, `parens`, events, errors) moves out and back whole, so progress and balance checks behave as before; a hook panic would leave a fresh parser but unwinding abandons the parse anyway.
- `LexicalConfig::check`: tested by variant for word and string prefix (`config.rs:596-644`) and via the lexer test at `lib.rs:1829`; the `panic!` at `lib.rs:1838` is in test code (R4 fine).
- R13: no `#[non_exhaustive]` on any public enum; remaining uses are on structs (`spec.rs`, `TypeSpec`).
- `DialectLabel` is not comparable: `compile_fail,E0369` doctest at `label.rs:10`.
- Message text: unchanged except the new `NoStatements`.
- `Cargo.toml`/`BUILD.bazel` for `chronicle-language` (build script, doc test, lints) match the old `chronicle-dialect` ones; roadmap/design/README/GLOSSARY/LEXING/parser README/benchmark README claims otherwise match the code.
- Stale paths remain only in tickets (`.scratch/chronicle-m20-base/issues/16-harden-hooks.md:11` cites `chronicle-dialect/src/hook.rs`); the ticket's own text says 10 moves it, so update 16 when committing (optional).
