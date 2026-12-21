# Reviewer A marks Reviewer B

Each B finding was checked against the code. Read-only; nothing built.

| B | Verdict | Severity right? | Overlaps my A finding |
|---|---|---|---|
| B1 unused dev-dep `chronicle-parser` in binder and catalog | AGREE | Yes (convention). | None |
| B2 `KEYWORDS.md` names removed `classify` | AGREE | Yes. | None |
| B3 `DialectSyntax` doc cites `Dialect::name` | AGREE | Yes (nit). | None |
| B4 D74 says SQLite starts from the common set; code extends ANSI | AGREE | Yes (nit). | None |
| B5 no test that `DialectError` text equals the layer errors' text | AGREE | Yes. | A5 (same point) |
| B6 `Dialect::syntax()` widens the public API | PARTLY | Probably nit rather than refactor. | None |
| B7 `Syntax::eq` compares labels by string | AGREE | A rates it higher. | A3 |
| B8 label turned back into `String` in public types | PARTLY | Yes (later). | None |
| B9 redundant Bazel dep in the authoring `rust_test` | PARTLY | Nit. | None |
| B10 duplicated test scaffolding | PARTLY | Understated. | A2 |
| B11 missing doc comments on new public items | AGREE | Yes (nit). | None |
| B12 D90 text vs the scaffold | AGREE | Yes (optional). | A7 (loosely) |

## Details

- **B1, AGREE.** `grep chronicle_parser` over `chronicle-binder/src` and `chronicle-catalog/src` finds nothing. The dependency is still declared in `Cargo.toml` and `BUILD.bazel` for both crates (binder lines 17 and 35, catalog lines 14 and 32). I missed this.
- **B2, AGREE.** `KEYWORDS.md:58` still says "`keywords::classify` returns...", and `keywords.rs` has no `classify`. I missed this.
- **B3, AGREE.** `chronicle-ast/src/lib.rs:200` says "as `Dialect::name` gives it", but the value is `parse.dialect().to_string()`.
- **B4, AGREE.** `sqlite.rs:113-115` extends ANSI. B's wording of the D74 claim is accurate.
- **B5 / A5.** Same finding. B also suggests delegating `DialectError::fmt` to the layer error, which I listed as option (b). We agree on the cheap fix: a table-driven test.
- **B6, PARTLY.** The facts are right: `Dialect::syntax()` is the only way outside the parser to read the 14 `Syntax` getters, and tests use it. The suggested `#[doc(hidden)]` move is overkill, though. The ticket and the user's amendment limit only `&Syntax` on `Parse`, and a doc line is enough. B gave no real problem beyond "wider surface", so I rate it a nit. It is related to my A9 naming nit, `Dialect::syntax()` vs `Parse::syntax()`.
- **B7 / A3.** Same finding. B only suggests dropping the label from `eq` or using `Arc::ptr_eq`. I go further: nothing in production needs `PartialEq` on `Syntax` or `Dialect`, only tests do (`assert_eq!(empty, Err(..))` in `dialect.rs` and `assert_ne!` in `snowflake.rs`). B's "it is the exact trick the label type was designed to prevent" is correct. B calls it a nit; I would keep it at refactor, because it contradicts a `compile_fail` test's intent. B also says `Parse` derives `PartialEq` over it. I did not check that part.
- **B8, PARTLY.** `DialectSyntax { dialect: String }` is `pub` and derives `PartialEq` (`chronicle-ast/src/lib.rs:201`). The binder fields are `pub(crate)` (`binder/src/error.rs:28, 63`), so they cannot be matched on from outside the crate. B's wording "public, comparable types" is only true for the ast one. The pre-existing note and "later with 07" are fair.
- **B9, PARTLY.** The `rust_test` has `crate = ":chronicle-authoring"` and an extra `deps = ["//rust/crates/chronicle-syntax"]`. I did not verify that `rules_rust` makes the crate's deps unnecessary there, so I cannot confirm the dep is redundant. This is a nit either way. The risk is that deleting it breaks the Bazel build, so it needs `bazel test` before removal.
- **B10 / A2, PARTLY.**
  - **Agrees with A2:** the ast `extends(self, _ansi)` trap and the parser `test_dialect.rs` copy.
  - **Where B is wrong:** B says option (a) "accept until 12" or (b) reuse the authoring `ansi()` helper, and "not worth more". Its claim that the ast copy cannot be avoided is not right. `chronicle-ast` can take a `chronicle-dialects` dev-dependency without a cycle, because authoring does not depend on ast. The binder and catalog already do this. The ticket also names this route. So the ast copy is avoidable now, not only after 12.
  - **Extra from B:** the duplicate `ansi()` helper in authoring (`lib.rs:145`, `dialect.rs:674`). I missed this. It is a fair point.
- **B11, AGREE.** `Syntax::set_operators`, `Syntax::operators`, `Dialect::name` and `DialectBuilder::build` have no doc comments; I checked those four. I did not check `EmptyName` or `TooManyLevels`.
- **B12, AGREE.** It is a fair nit. It relates to my A7: the scaffold items should be easy to find and remove.

## What B missed (that I found)

- **A1 (bug) is not in B's report.** B's "Message text: unchanged except the new `NoStatements`" covers only `DialectError`. The parser's own errors changed: "this dialect has no way to quote" became "this syntax ...", the label "not a name in this dialect" became "...syntax", and the diagnostic code `chronicle::dialect::hook_made_no_progress` became `chronicle::syntax::...`. I confirmed these with the diff. This is the most important finding and B's all-clear on messages should not be read as covering it.
- A4 (`NameRules` quoted-path validation), A6 (dead `Construct::Type`, stale "ANSI ones first"), A8 (no parser-level test for `SyntaxError::InvalidWordPrefix` and `InvalidStringPrefix`, none for `Parser::lend`).

## Does B change my view of my own findings?

- A2: add the duplicate `ansi()` helper in authoring (B10). I still hold that the ast copy is avoidable now.
- A5 and A3: B independently reached the same conclusions, which raises my confidence.
- A7: B lists all the scaffold markers and found them present. My point was that several lack a "remove when" condition. B's check was for presence, so the two do not conflict.
- A10: the ticket has since moved to `.scratch/chronicle-archive/...` with Status: resolved, so my A10 nit is withdrawn.
- B1, B2, B3, B4, B11 are all new and valid; I would add them to the list to fix.
