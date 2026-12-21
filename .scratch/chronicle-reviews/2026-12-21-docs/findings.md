# Doc review, 21 December 2026: M20-10 (dialect layer split)

Scope: the uncommitted changes on `chronicle-roadmap` against `HEAD`:

- decisions.md (D90)
- design.md
- roadmap.md
- GLOSSARY.md
- conventions.md (R5)
- README.md
- chronicle-lexer/LEXING.md
- chronicle-parser/README.md
- chronicle-benchmark/README.md
- chronicle-language/KEYWORDS.md (moved)
- the ticket `.scratch/chronicle-m20-base/issues/10-dialect-layer-split.md`

These were checked against the open M20 tickets and the code.

No decision contradicts another decision. The changed text agrees with D90, D74, D82, D91, D21 and R13. Ranked findings follow, most serious first.

## 1. Open ticket 16 points at deleted code (stale reference)

- `.scratch/chronicle-m20-base/issues/16-harden-hooks.md:11`: "`bump` does nothing at end of input (`HookEngine::bump` and `ParserApi::bump` in `chronicle-dialect/src/hook.rs`; …)"
- The code: `HookEngine` is deleted. `ParserApi::bump` is at `rust/crates/chronicle-parser/src/hook.rs:205` and `ParserApi::node` at `:217`. The ticket's own "Done when" (10, line 51) says `HookEngine` no longer exists.

Proposed fix: "`ParserApi::bump` in `chronicle-parser/src/hook.rs`, which forwards to `Parser::bump`". The hang is still real, because `bump` still does nothing at end of input.

## 2. Ticket 10 is built but still says `Status: open` (state)

- `10-dialect-layer-split.md`: `Status: open`. Its 21 December comment says "built".
- `docs/agents/issue-tracker.md:31`: to resolve a ticket, append `## Answer`, set `Status: resolved`, and add a pointer in `map.md`. The roadmap's M20 row now reports 10 as done and says it unblocks 04 and 16, which are `Blocked by: …/10`.

Proposed fix: resolve 10 when you commit. Move the "built" comment under `## Answer` and set `Status: resolved`. `chronicle-m20-base` has no `map.md`, so there is no pointer to add. I left the ticket open because resolving and archiving are yours to do.

## 3. Ticket 26 is still `Status: open` though it is built (pre-existing)

- `26-unicode-escapes-with-backslash-quotes.md:4`: `Status: open`.
- `roadmap.md:47`: "a string prefix that pairs them with backslash escapes fails the dialect's build (26)". It was committed as `e5bdadf` (M20-26).
- In the same ticket, line 32 says "the check, beside `check_word_prefix`". M20-10 deleted `check_word_prefix`; both checks are now `LexicalConfig::check`.

Proposed fix: resolve 26. The `check_word_prefix` line is history once the ticket is resolved, so leave it.

## 4. Ticket 14's line reference is stale (pre-existing)

- `14-measured-coverage-in-readme.md:16`: "today only Snowflake is mapped, `src/lib.rs:63-68`"
- The code: `upstream_dialect` is at `rust/crates/chronicle-benchmark/src/lib.rs:65-69`, and was at the same lines at `HEAD`.

Proposed fix: cite `upstream_dialect` by name, not by line.

## 5. The doc-review skill lists the old KEYWORDS.md path (stale reference)

- `.claude/skills/chronicle-doc-review/SKILL.md:13`: "`chronicle-dialect/KEYWORDS.md`"
- The file is now `rust/crates/chronicle-language/KEYWORDS.md`, as README.md's docs table says.

Proposed fix: change the path in the skill.

## Checked and found consistent

- **The parser's scaffold `ansi` module against D90.** D90 says "no layer names a dialect except authoring…". The module is a ruled `SCAFFOLD(M20-12)`. It is listed in roadmap.md's "where the code differs" table (fixed in M20-12) and in design.md's crate map.
- **The `lower` signature.** D90 has `lower(&parse, &lowering, &name_rules)`; the code has `lower(&parse, &name_rules, file)`. `Lowering` arrives in M20-07, and the roadmap table names it. This is target against today, not a contradiction.
- **Benchmark fallback.** `upstream_dialect` falls back to ANSI for unmapped dialects, which is the *handed a dialect* fallback. It predates this change, the benchmark README states it, and ticket 14 owns it.
- **Code claims in the new text.** `LexicalConfig::check`, `LexicalConfigError`, `WordPrefixConflict` (`chronicle-lexer/src/config.rs:131`), `Parse::dialect`, `Parse::added_constructs`, `Words::keyword_class` and `is_reserved_as_name` all exist as described. The verification counts (584 tests in 43 binaries, 30 Bazel targets) were re-run today.

## Applied (21 December 2026, at the user's request)

All five are fixed:

1. Ticket 16 now names `ParserApi::bump` in `chronicle-parser/src/hook.rs`.
2. Ticket 10 is resolved, and its build comment is now its `## Answer`.
3. Ticket 26 is resolved, with an `## Answer` citing e5bdadf and the `UE'it''s'` test.
4. Ticket 14 cites `upstream_dialect` by name.
5. The skill's path is now `chronicle-language/KEYWORDS.md`.
