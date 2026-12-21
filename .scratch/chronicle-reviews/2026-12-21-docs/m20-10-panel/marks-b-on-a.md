# Reviewer B marks Reviewer A

Each A claim re-checked against the code (`git diff HEAD -M`, greps). Ticket now at `.scratch/chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md` (`Status: resolved`, `## Answer` at line 82).

## A1 bug: parser error wording and diagnostic code changed ("dialect" to "syntax") — AGREE, severity right (bug / ruling-departure). Not in my list: I missed it.

Verified in `git diff HEAD -M -- chronicle-parser/src/error.rs`: all six changes are real and exact as quoted:

- `error.rs:323` "this dialect has no way to quote an identifier..." became "this syntax has ...";
- `:439` "fault in the dialect" became "fault in the syntax";
- `:555` code `chronicle::dialect::hook_made_no_progress` became `chronicle::syntax::hook_made_no_progress`;
- `:578` / `:581` "not a name/number in this dialect" became "...in this syntax";
- `:692` "the dialect's `{hook}` hook consumed no input" became "the syntax's ...".
The ticket says "Error messages stay as they are today" and "Behaviour does not change"; no ruling asks for this. The diagnostic code is a stable identifier, so it is the worst of the six. Nothing else in the repo (`grep` over rust/ and the archive) mentions the old or new code or strings, so no test, fixture or doc caught it (consistent with A). One nuance: `error.rs:79` still says "fault in the dialect", so the file is now inconsistent. Fix as A says: revert all six; reword only as a recorded change. I also note my own "messages unchanged" claim only covered `DialectError`; A1 shows it did not hold for `ParseError`.

## A2 three hand-rolled test dialect assemblers — PARTLY

True: `chronicle-ast/src/lower.rs:759` `fn extends(self, _ansi: TestDialect) -> Self { self }` ignores its argument and `build` uses `.expect`; `chronicle-parser/src/test_dialect.rs` and the authoring `ansi()` helper (`lib.rs:145`, `dialect.rs:674`) are further copies. Duplicates my B10. A's count of "three" includes views; I did not verify views builds its own (it uses `chronicle_parser::ansi::syntax()` directly, no builder), so it is two assemblers plus a helper.
Wrong/overstated: the proposed fix ("add a `chronicle-dialects` dev-dependency to `chronicle-ast`") contradicts the user's recorded build ruling: "The views and AST tests build the parts they need from the parser's scaffold `ansi` module rather than becoming integration tests". It is also a trap for M20-07, when authoring gains the AST layer: ast to dialects to authoring to ast is a cycle Bazel (D83) rejects, though today's graph has none (authoring does not depend on ast; checked its Cargo.toml). So severity should be refactor/nit, with fix "keep until M20-12 deletes the scaffold; fix the ignoring `extends`". The drift-guard test (assert `TestDialect::builder("x", ansi::lexical()).build()` agrees with `ansi::syntax()`) is a good, cheap idea.

## A3 `Syntax`/`Dialect` equality compares labels via string (D21 tension) — PARTLY

True for `Syntax`: `syntax/mod.rs:55` `self.0.label.to_string() == other.0.label.to_string()`. Duplicates my B7. Wrong in two places: (1) `Dialect`'s derived `PartialEq` (`dialect.rs:47-50`) compares `DialectConfig.name: Box<str>` and the syntax, not the `DialectLabel`; it is a string compare of the name, which `Dialect::name()` already exposes, so the D21 point only applies to `Syntax`. (2) "Drop `PartialEq`/`Eq` from `Syntax` and `Dialect`" is not free: `Parse` derives `PartialEq, Eq` over `Syntax`, and the tests `snowflake.rs:190 assert_ne!(snowflake, ansi::dialect())` and `dialect.rs:1735,1769 assert_eq!(.., Err(DialectError::..))` need `Dialect: PartialEq` (A hedged this; confirmed). Better fix is mine (B7): drop only the label from `Syntax::eq`. Severity nit/refactor is right; "ruling tension" is arguable.

## A4 `NameRules` accepts a quoted path for a quote it lacks (R5) — AGREE, new to me. Severity refactor is right.

Verified `chronicle-language/src/name_rules.rs:158-167`: base paths are filtered against `identifier_quotes`, this builder's `quoted_path` calls are pushed with no check; authoring keeps a duplicate `quoted_paths` and `identifier_quotes` on `DialectBuilder` (`dialect.rs:375-381`) to check afterwards. The ticket explicitly allocates `QuotedPathForUndeclaredQuote` to authoring ("only the assembly sees name rules and lexing together"), so A's own caveat is right: this needs the ruling reopened; as is, A's alternative (document `quoted_path` as unchecked in `NameRules`) is the in-scope action. I did not notice this.

## A5 error text written out two or three times, no parity test — AGREE. Duplicates my B5 (same fix (a) table-driven parity test; I also listed delegation).

Verified: `SyntaxError` Display rebuilds a `LexicalConfigError` to delegate (`syntax/mod.rs:495-504`); `DialectError` re-types everything; no parity test (`dialect.rs:1745` covers three variants, no text). Severity right.

## A6 dead variant / stale text — AGREE (all three sub-points verified). Not in my list.

- `Construct::Type` (`syntax/mod.rs:360` Display) is constructed only in `chronicle-authoring/src/dialect.rs:604,608`; nothing in the parser produces it. Correct.
- `type_spellings.rs:165` message "is not a valid type name (nodes are CamelCase; ...)" is a verbatim carry-over and misleading. Correct; must stay under "messages unchanged".
- `dialect.rs:91` "The data types this dialect spells, ANSI ones first." is false for a base-less dialect (D74). Correct. Severity nit/refactor.

## A7 SCAFFOLD markers lack "remove when ..." — AGREE (convention). Changes my view slightly.

R14 (`conventions.md:62`) wants `// SCAFFOLD(Mn): remove when ...`. I only checked that markers were present on every scaffold item; A is right that `authoring/lib.rs:86,145`, `dialect.rs:391,404,674`, `syntax/mod.rs:217,242` give the milestone but no removal condition (several say "until ANSI is a dialect", which is close but not the form). `ansi_lexical` (`lib.rs:88`) is a public scaffold re-export the ticket does not list; I had seen it and treated it as covered by the marker. So my "present on every scaffold item" stands only as "present, but not in the R14 form". Severity convention is right.

## A8 parser-level `SyntaxError` lexer variants and `Parser::lend` untested — PARTLY

True: no parser test names `SyntaxError::InvalidWordPrefix`/`InvalidStringPrefix` (grep outside `syntax/mod.rs` finds none); they are covered via `DialectError` in authoring (`dialect.rs:1616-1660`) and `check` in the lexer. Real but low value: the parser mapping is a one-line `?` flatten, and the parser's unit tests cannot be the only place a flatten is tested (R3 flat enums are exercised by their consumer). `lend`: agree it is indirectly exercised only; "unsafe-feeling" is wrong, there is no `unsafe` (it is `mem::replace`). Severity nit, not refactor.

## A9 API shape/naming nits — AGREE on the facts, all nit.

- `DialectBuilder::extends(Dialect)` by value vs `&` elsewhere: verified (`dialect.rs:399`; `SyntaxBuilder::extends(&Syntax)` at `syntax/mod.rs:237`).
- `bind.rs` `let dialect = Parts {..}`: verified; I noted the same leftover name.
- `Dialect.name` vs label: matches my note that both are needed.
- Duplicates part of my B6 (`Dialect::syntax()` confusion with `Parse::syntax()`), and B11 (docs).

## A10 ticket status — moot: now resolved and archived; `Status: resolved`, `## Answer` present. Drop it.

## Effect on my own findings

- Add A1 as the top finding overall (bug); my "no bugs" verdict was wrong on that point.
- A3/B7 and A5/B5 and A2/B10 are the same issues; I would merge them in the judge's input, taking my narrower B7 fix and A's drift-guard idea for B10.
- A4, A6 are new and correct; A7 refines my SCAFFOLD verdict to "present but not in R14 form".
- Nothing in A contradicts B1 (unused `chronicle-parser` dev-dep), B2 (stale `classify` in KEYWORDS.md) or B3/B4; A did not cover Cargo/Bazel dependency mirroring or the docs, so those are single-reviewer findings.
