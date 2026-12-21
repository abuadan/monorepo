# Judge: Chronicle M20-10 review panel

Spot-checked against `git diff HEAD -M` and the files. Nothing was built or edited.

## Must-fix before commit

### J1 (A1) UPHELD, must-fix. Parser error text and a diagnostic code were reworded

- Verified in the diff of `chronicle-parser/src/error.rs`. Six changes from "dialect" to "syntax":
  - the quote help text at `:323`;
  - "fault in the syntax" at `:439`;
  - the code `chronicle::dialect::hook_made_no_progress` became `chronicle::syntax::...` at `:555`;
  - "not a name / not a number in this syntax" at `:578` and `:581`;
  - "the syntax's `{hook}` hook consumed no input" at `:692`.
- Why it is must-fix: the ticket says "Error messages stay as they are today" and "Behaviour does not change". No ruling asks for this. The code is a stable identifier.
- Fix: revert all six strings and the code to the "dialect" wording. `error.rs:79` still says "fault in the dialect", so the file is inconsistent now. If "syntax" is wanted, make it a separate recorded change.

## Should-fix now (before commit, all small)

### J2 (B1) UPHELD, should-fix. Unused dev-dependency `chronicle-parser`

- Verified. `grep chronicle_parser` over the binder and catalog `src` finds nothing. The dependency is still declared at:
  - `chronicle-binder/Cargo.toml:17` and `chronicle-binder/BUILD.bazel:35`;
  - `chronicle-catalog/Cargo.toml:14` and `chronicle-catalog/BUILD.bazel:32`.
- Fix: delete the four lines. Refresh `Cargo.lock` with `cargo` and check with `bazel test //rust/crates/chronicle-binder/... //rust/crates/chronicle-catalog/...`.

### J3 (B2) UPHELD, should-fix. `KEYWORDS.md` names a deleted function

- Verified. `chronicle-language/KEYWORDS.md:59` says "`keywords::classify` returns ...". The function is gone, removed under D82.
- Fix: say that `build.rs` generates `keywords::NON_RESERVED`, and that a spelling's class comes from `Words::keyword_class`.

### J4 (A5 + B5) UPHELD, should-fix. Error text is written out in two or three places with no parity test

- Verified. `DialectError` retypes the strings of the layer errors. `SyntaxError` delegates for the lexer variants. Only 3 variants are tested, and none for text.
- Fix: add one table-driven test per source error that builds it and asserts `DialectError::from(e).to_string() == e.to_string()`. Do not restructure `Display`. If any text differs on purpose, the test should say so.

### J5 (A7) UPHELD, should-fix. SCAFFOLD markers lack a "remove when" condition (R14)

- Verified. The markers at `authoring/dialect.rs:391, 404, 674` and `authoring/lib.rs:86, 145` give the milestone only. B's "present on every item" is true but not in the R14 form.
- Fix: write "remove when M20-12 moves ANSI's parts into `chronicle-dialects`" on each marker, including `ansi_lexical` and the two parser markers. Add `ansi_lexical` to the ticket notes.

## Later

### J6 (A3 + B7) UPHELD IN PART, nit. `Syntax::eq` compares the label by its string

- Verified at `syntax/mod.rs:54-63`. The compare goes through `Display`, which is the trick D21 and the `compile_fail` test on `DialectLabel` exist to prevent.
- A's fix is rejected. Dropping `PartialEq` from `Syntax` and `Dialect` is not free: `Parse` derives `PartialEq, Eq` (`parser/lib.rs:59`), and tests need `Dialect: PartialEq`. B confirmed this.
- A's claim about `Dialect` is wrong. It compares its name, not the label.
- Fix: drop the label from `Syntax::eq` and from its doc comment ("parse alike"). This takes B's fix and is one line.

### J7 (A2 + B10) UPHELD IN PART, later. Duplicate test-dialect assemblers

- The facts are true: ast `extends(self, _ansi)` ignores its argument, and the parser has its own builder. The authoring `ansi()` helper is defined in `lib.rs:145` and `dialect.rs:674`.
- A's fix is REJECTED. A dev-dependency on `chronicle-dialects` from `chronicle-ast`:
  - contradicts the ticket's `## Answer` ruling: "The views and AST tests build the parts they need from the parser's scaffold `ansi` module rather than becoming integration tests";
  - would cycle once M20-07 puts the AST layer under authoring. Today's graph has no cycle (authoring has no ast dependency), but the ruling is the reason, per D90.
- Fix, as a nit:
  - fix the ignoring `extends` (rename it, or delete it and update the call sites);
  - say in `test_dialect.rs` that it is a scaffold copy deleted with M20-12;
  - optionally add A's drift-guard test (`TestDialect::builder("x", ansi::lexical()).build()` agrees with `ansi::syntax()`);
  - share the authoring `ansi()` helper as `pub(crate)`.
- Belongs to M20-12.

### J8 (A6) UPHELD, nit. Stale text and a dead variant

- Verified. `Construct::Type` is built only in `authoring/dialect.rs:604, 608`. The comment "ANSI ones first" at `dialect.rs:91` is false for a dialect with no base (D74). The `type_spellings.rs:165` "nodes are CamelCase" text is a verbatim carry-over.
- Fix:
  - fix the `dialect.rs:91` comment now;
  - leave the `type_spellings.rs:165` text, because messages must stay unchanged, and note it for M20-12;
  - move `Construct::Type` or give `DialectError` its own variants at M20-12.

### J9 (B3) UPHELD, nit. `ast/lib.rs:200` doc says `Dialect::name`

- Verified. The value is `parse.dialect().to_string()`. Fix: "as `Parse::dialect` shows it".

### J10 (B4) UPHELD, nit. D74 says SQLite starts from the common set

- The ticket admits SQLite extends ANSI until M20-12. D74 is stated as current. Fix: add "will, from M20-12; until then it extends `ansi`".

### J11 (B11) UPHELD, nit. Missing `///` on new public items

- Checked four: `Syntax::set_operators`, `Syntax::operators`, `Dialect::name`, `DialectBuilder::build`. Add one line each. I did not check `EmptyName` and `TooManyLevels`.

### J12 (A4) UPHELD IN PART, later (M20-12 or M20-07). `NameRulesBuilder::build` does not check its own `quoted_path`

- Verified at `chronicle-language/src/name_rules.rs:158-167`. Base paths are filtered, but this builder's paths are not.
- The ticket gives `QuotedPathForUndeclaredQuote` to authoring on purpose, so reopening that is not in scope.
- Fix: add a sentence to the `NameRules` docs saying `quoted_path` is checked at assembly, not here. Revisit it when the builders are next touched.

### J13 (A8) UPHELD IN PART, nit. Parser-level `SyntaxError` lexer variants and `Parser::lend` have no direct test

- The variants are covered through `DialectError` in authoring. `lend` is `mem::replace`, not `unsafe`.
- Fix: optionally add one `Syntax::builder` test for each of the two lexer variants. The `lend` test is optional.

### J14 (A9 + B6) UPHELD IN PART, nit. API shape and naming

- Do before M20-11 or M20-12:
  - `DialectBuilder::extends(Dialect)` takes its argument by value; the other builders take `&`;
  - rename `let dialect = Parts {..}` in `binder/bind.rs`, which holds no dialect;
  - doc line on `Dialect::syntax()` saying it is for tools and tests.
- B6's `#[doc(hidden)]` is REJECTED, because the ticket and the user's amendment limit only `Parse`.

### J15 (B8) UPHELD, later (M20-07). `DialectSyntax { dialect: String }` and the binder `DefaultSchema` store the label as a `String`

- This is pre-existing. A correctly notes only the ast type is public and comparable.

### J16 (B12) UPHELD, nit. D90 carries no "until M20-12" note on the parser's SQL words and authoring's scaffold items. Add one clause.

## Rejected or withdrawn

- A10 (ticket status): moot. The ticket is archived with Status: resolved.
- B9 (redundant Bazel dep in authoring's `rust_test`): REJECTED, not verified. The `deps` entry is harmless, `src/dialect.rs:672` uses `chronicle_syntax` in a test, and I did not run Bazel. Do not change it without running Bazel.
- B4 and A8's "unsafe-feeling" wording: not upheld as stated.

## How each reviewer performed

- **A**: found the only real behaviour bug (A1) and the `NameRules` gap (A4), and caught that the SCAFFOLD markers are not in the R14 form. Two weak spots: A2's fix contradicts the recorded ruling, and A3 overstated what dropping `PartialEq` costs (`Parse` derives it) and misdescribed `Dialect`'s equality. A did not check dependency mirroring or the docs, so it missed B1 to B4.
- **B**: strong on mechanical checks. It found B1 (the unused dev-dependency), B2 and B3 (stale docs), B4 and B11, and it was right about the ruling and the cycle on A2. B's all-clear on "message text unchanged" covered `DialectError` only, so B missed A1 (the bug). B also missed A4, A6 and A7. B conceded A1 in the marks.
- **Panel**: complementary. A was stronger on behaviour and B on repo hygiene. Both marks were honest and checked the code.

## Verdict

The change is ready to commit once J1 is reverted, and I recommend doing J2 to J5 in the same commit. J1 is the only behaviour change. J2 to J5 are small mechanical or doc fixes. Everything else is a nit or belongs to M20-07, M20-11 or M20-12. The architecture, the layering, the test migration and the `DialectError` text all hold up. Re-run `cargo test`, clippy, `bazel test //rust/crates/...` and `cargo doc` after the revert. No test caught J1, so grep for the old wording after reverting.
