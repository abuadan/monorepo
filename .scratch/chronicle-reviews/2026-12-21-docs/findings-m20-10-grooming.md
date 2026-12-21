# Doc review: M20-10 grooming (21 December 2026)

Scope: the uncommitted changes against `HEAD`:

- D74 (a dialect that extends nothing must register a statement) and D90 (`Syntax` holds the `DialectLabel`) in `decisions.md`;
- GLOSSARY.md *Dialect label*;
- design.md crate-map rows (lexer, language, parser) and the paragraph after the dependency diagram;
- the roadmap M20 row;
- tickets `chronicle-m20-base/issues/10` and `12`;
- `chronicle-benchmark/README.md` and `BUILD.bazel` (the user's, checked for claims only).

Every changed section was checked against decisions.md, conventions.md, design.md, GLOSSARY.md, roadmap.md, LEXING.md, the parser README, KEYWORDS.md, the benchmark README and the open tickets and specs (M20 to M29).

## Findings, most serious first

### 1. Doc or ticket against decision: when the binder and catalog depend on authoring

- `rust/crates/chronicle/decisions.md:57` (D90, *Where each layer sits*): "Above authoring: the binder, the type checker and the catalog, which read declarations and so depend on authoring for their types".
- `.scratch/chronicle-m20-base/issues/10-dialect-layer-split.md:33`: "The binder and catalog depend on `chronicle-language` for now, not on authoring: they read no declaration yet". Also `rust/crates/chronicle/design.md:124`: "once they read declarations they depend on it (until then on `chronicle-language`)".

D90 gives the reason for the dependency (reading declarations), and no declaration exists yet, so the two can be read together. But D90 states the dependency as a present fact, while the ticket and design say it is not there yet.

**Proposed fix:** in D90, "which read declarations and so depend on authoring for their types" becomes "which depend on authoring once they read its declarations". Alternatively, keep D90 as it is and accept the ticket's wording as the interim state, per the user's ruling that the crate map develops as lexing, parsing and authoring settle.

### 2. Wording: a missing conjunction in the language row

- `rust/crates/chronicle/design.md:33`: "(`Words`, `NameRules`, `TypeSpellings`, `BindingOptions`) the SQL vocabulary (…), and `DialectLabel`".

**Proposed fix:** "language data as separate validated types (…), the SQL vocabulary (…) and `DialectLabel`, …".

## Checked, no contradiction

- **D74's new sentence against D74 and D91.** The phrase "starts from the common lexical set alone (D91)" refers to lexing. The new sentence says such a dialect must still register a statement, and the later sentence ("registers each construct it has, one by one") agrees. It also fits the *flag the unknown* fallback: an empty dialect is an error, not a default.
- **D82 against tickets 10 and 12.** Ticket 10 removes the word fallbacks and keeps ANSI's words as explicit data. Ticket 12's Touches and its 21 December comment now say this, and its 18 December comment stays as history.
- **D90's label clause against GLOSSARY.md:49, design.md:35, ticket 10 lines 22, 24 and 55, and the M22 spec line 43.** They agree on two points: the label has `Display` only, and a `Parse` carries it.
- **The `lower` signatures** (design.md:205, ticket 07 line 17, ticket 10 line 33). 07's `lower(&parse, &lowering, &name_rules)` adds `Lowering` to 10's interim `lower(&parse, &name_rules, file)`. The `file` argument exists in today's code (`chronicle-ast/src/lower.rs:23`), and the D90 signatures leave such arguments out.
- **The *handed a dialect* fallback against the scaffold `chronicle_parser::ansi` module** (ticket 10 line 25, design.md:35). The parser would hold facts about one dialect. This is the user's ruling, and it is marked `SCAFFOLD(M20-12)`, stated in the parser row's status column, and removed by ticket 12's Touches.
- **The lexer row's `LexicalConfigError`** against D90 ("`LexicalConfig` stays in the lexer") and D91: consistent.
- **The benchmark README claim** (Bazel builds the bench, and the Cargo link needs `CC=/usr/bin/clang` with Homebrew's clang) matches what was tested on 21 December.

## Known stale items, already assigned

These are not findings. Ticket 10's Docs section lists them for the build:

- the roadmap's verification counts (14 December);
- the roadmap's "Known gap" naming `chronicle-dialect/build.rs`;
- README.md's `KEYWORDS.md` path;
- design.md's "Where the code is today".

## Second pass (same day, no changes since the first)

Also checked the open tickets that cite the old placement against ticket 10's rulings. Nothing failed:

- **Ticket 16** (`16-harden-hooks.md:11`) cites `HookEngine::bump` in `chronicle-dialect/src/hook.rs`. That is true of the code today, and 16 is blocked by 10 "so the code is changed once, after the hook API has moved into the parser" (line 37).
- **Ticket 16, line 27** ("kind allocation fails the build with a typed `DialectError`") still holds. After 10, kind allocation is the parser's `SyntaxError`, and `DialectError` flattens it.
- **Tickets 03, 07, 11 and 13 and the M20 spec** name nothing that ticket 10 moves or deletes.

Findings 1 and 2 above still stand.

## Outcome

The user ruled both findings on 21 December 2026:

1. D90 now says the binder, type checker and catalog "depend on authoring once they read its declarations" (`decisions.md:57`), which matches ticket 10 and design.md.
2. The comma in `design.md:33` is fixed.
