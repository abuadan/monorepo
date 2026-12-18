# Doc review, 18 December 2026

Scope: the uncommitted changes against `HEAD` (13 changed files, 4 new files under `.scratch/chronicle-m20-base/`), from the D91 grooming session. The checks are those of the `chronicle-doc-review` skill. Ranked most serious first. Nothing has been edited; each finding waits for a ruling.

Checked and consistent: D74, D82 and D91 against each other and against M20-03, 12, 16, 22 and 23; GLOSSARY's two changed entries; design.md's lexer row; roadmap Q2 and the M20 row; conventions.md's fallbacks, R13 and one-purpose rule; the CLAUDE.md D-range. The code claims in M20-16 (44 `.bump()` calls outside tests) and M20-10 (three `#[non_exhaustive]` enums) match the code. M20-09 is resolved, so its "starts from nothing" (line 360) is history, not a finding.

## 1. The roadmap's known-gap row names the wrong symbols

Check: claims match the code; doc against doc.

- `rust/crates/chronicle/roadmap.md:146`: "They build in `::`, `!=`, `^` and `%`, and lack `->`, `=>` and `..`."
- `rust/crates/chronicle-lexer/LEXING.md:38-41`: `%` `&` `^` `|` (S3, S4, S8, S9), `||` `::` (D3, D5) and `..` `=>` (D6, D7) are in the common set; `LEXING.md:56`: `->` and `!=` are declared, not in the set.
- Code, `chronicle-lexer/src/scanner.rs:276-278`: `OPERATORS` holds `!=`, `::`, `%` and `^`, but not `&` or `|`.

So `::`, `^` and `%` are in the set (not departures), `->` is not in the set (so lacking it is right), and the row misses `&` and `|`.

**Fix:** "They build in `!=`, and lack `&`, `|`, `..` and `=>`."

## 2. LEXING.md's departures list is wrong about the code in the same way

Check: claims match the code.

- `rust/crates/chronicle-lexer/LEXING.md:108-109`: "they build in `!=`, `[` `]` and `:`; they lack `..` and `=>`".
- Code: `:` is scanned only when `config.parameters.colon_name` is set (`scanner.rs:28`), so it is not built in. `[` `]` are scanned only when `config.subscripts` is set (`scanner.rs:270`). `&` and `|` are not built in (`scanner.rs:276-278`).

**Fix:** "they build in `!=`; `[` `]` are a flag (`subscripts`) rather than declared symbols; they lack `&`, `|`, `..` and `=>`." M20-22 line 30 already turns `[` `]` and `:` into declared symbols, so the ticket is right; only the description is wrong.

## 3. The keyword-or-name departure points at the wrong ticket

Check: stale references.

- `rust/crates/chronicle-lexer/LEXING.md:104`: "Each is fixed in M20-22 unless a line says otherwise."
- `LEXING.md:119`: "Two stages decide whether a word is a keyword or a name…": no ticket named, so it reads as M20-22.
- `.scratch/chronicle-m20-base/issues/16-harden-hooks.md:15`: the work is in M20-16 ("A word's kind is guessed (D91)").

Also, M20-16's Docs (line 56) lists only design.md and `hook.rs`. Both `LEXING.md:119` and `chronicle-parser/README.md:7` ("`Input` (dialect classification: keyword or identifier, …)") describe the guess and change when 16 is built.

**Fix:** end `LEXING.md:119` with "Fixed in M20-16." Add `chronicle-lexer/LEXING.md` "Where the code is today" and `chronicle-parser/README.md` (the pipeline line) to M20-16's Docs.

## 4. KEYWORDS.md still describes the default reserved list

Check: doc against decision.

- `rust/crates/chronicle-dialect/KEYWORDS.md:45`: "The parser reserves only a small structural set of words by default; a dialect tightens that with `reserve`."
- `rust/crates/chronicle/decisions.md:77` (D82): "`ansi` blocks only a small structural list of words as bare names, and every other dialect declares its own … with no built-in fallback." *Replaces:* "a small structural reserved list by default".

M20-12 deletes the fallback, but its Docs (`12-ansi-as-a-dialect.md:40`) does not list KEYWORDS.md, and M20-10 moves the file to `chronicle-language`.

**Fix:** reword KEYWORDS.md:45 to D82 ("`ansi` reserves a small structural set; each dialect declares its own"), and add KEYWORDS.md to M20-12's Docs.

## 5. M20-10 says every built-in dialect extends `ansi`

Check: ticket against decision.

- `.scratch/chronicle-m20-base/issues/10-dialect-layer-split.md:20`: "every built-in dialect names it with `.extends(..)`".
- `rust/crates/chronicle/decisions.md:49` (D74): SQLite "starts from the common lexical set alone … registers each construct it has, one by one".

10 comes before 12, and SQLite's change lands in 12, so for a while SQLite extending `ansi` is the real intermediate state. But the ticket states it as the target.

**Fix:** "Postgres and Snowflake name it with `.extends(..)`; SQLite does too until 12 makes it register ANSI's constructs one by one (D74)."

## 6. M20-14 points to the moved "Current state" section

Check: stale references.

- `.scratch/chronicle-m20-base/issues/14-measured-coverage-in-readme.md:18`: "conventions.md "Current state": the counts and the command that produces them".
- The section is now in `rust/crates/chronicle/roadmap.md:14-24` ("Verification"), under "Where we are"; conventions.md keeps only the rule.

**Fix:** "roadmap.md "Where we are": the counts; conventions.md: the command that produces them, if it changes."

## 7. M20-22's Out of scope points to the superseded review

Check: stale references.

- `.scratch/chronicle-m20-base/issues/22-common-lexical-set.md:73`: undeclared characters and `@stage` are "decided with the token-form design (`.scratch/chronicle-reviews/2026-12-18-custom-token/`)".
- They are now decided in D91 (*Undeclared characters*, *Token shapes*, `decisions.md:71-72`) and built in M20-23; the review folder's `outcome.md` marks it superseded.

**Fix:** "…and word prefixes such as `@stage`: M20-23 (D91)."

## 8. The Chronicle README's decision range is stale

Check: stale references.

- `rust/crates/chronicle/README.md:116`: "numbered D1 to D90".
- `rust/crates/chronicle/conventions.md:28` and `CLAUDE.md:19`: "D1 to D91".

**Fix:** "D1 to D91".

## 9. Nits: "base" wording

Check: doc against decision (wording only).

- `rust/crates/chronicle/design.md:41` (authoring row, "give a default base") and `design.md:184` (`// no default base`) use D74's replaced wording. D74 now says "there is no default dialect to extend", and GLOSSARY's new entry reserves "base" for the layer stack.
- `decisions.md:77` (D82), "every other dialect declares its own", reads as if Postgres and Snowflake do not inherit `ansi`'s list through `.extends`, which D74 says they do.

**Fix:** design.md: "give a default dialect to extend" and `// no default: name what it extends`. D82: "every dialect that does not extend `ansi` declares its own; one that extends it may tighten it."

## Outcome

- 18 December 2026: all nine findings applied as proposed.
