---
name: chronicle-doc-review
description: Use after a Chronicle grooming session or any change to rust/crates/chronicle/decisions.md, conventions.md, another Chronicle doc or a ticket set in .scratch/chronicle-m*, before it is committed, when asked to review the Chronicle docs for contradictions, and when asked for a full audit of the Chronicle docs and tickets or a milestone's last ticket is resolved.
---

# Chronicle doc review

Find **contradictions** in Chronicle's documents before they settle into sediment. A contradiction is two places that cannot both be true: two decisions, a doc and a decision, a ticket and a decision, or a doc and the code. Report findings for the user to rule on; edit nothing until they do. Decisions win over other docs (D3, D68), but a decision that conflicts with another decision, or with the fallbacks, goes to the user.

## Steps

1. **Scope.** Pick the mode:
   - **Change review** (the default): list the changed text, `git diff` plus untracked files under `rust/crates/chronicle*/` (`*.md`) and `.scratch/chronicle-m*/`, against the commit or branch the user names (default: `HEAD`). The scope is the whole diff against that base, including text written in earlier sessions or already reviewed once.
   - **Full audit**, when the user asks for one, or when a milestone's last ticket is resolved: every Chronicle doc and every ticket under `.scratch/chronicle-m*/` and `.scratch/chronicle-archive/`, whether it changed or not, plus the corpus checks below.

   Read every section in scope in full, and every D-number, R-number and ticket it cites. Done when every section in scope is listed with the decisions and tickets it touches.
2. **Check.** Apply every check below to every section in scope, and to each passage elsewhere that covers the same subject: grep `decisions.md`, `conventions.md`, `design.md`, `GLOSSARY.md`, `roadmap.md`, the crate docs (`chronicle-lexer/LEXING.md`, `chronicle-parser/README.md`, `chronicle-language/KEYWORDS.md`, `chronicle-benchmark/README.md`) and the open tickets for its key terms. For a claim about code, grep the code. If the change moves, renames or resolves a ticket, grep all of `.scratch/` (every milestone folder, not only the ticket's own) for its id (`chronicle-m20-base/10`, `M20-10`) and its file name, and treat each hit as a stale-reference candidate. Done when every check has been run on every section in scope, and every moved or resolved ticket has been searched for.
3. **Report.** Write `.scratch/chronicle-reviews/<YYYY-MM-DD>-docs/findings.md`, then summarise it in chat. Each finding gives the check it fails, **both sides** quoted with their file and the item or section they sit in (a function, type or impl in code; a heading or D-number in a document), never a line number, and a proposed fix. Rank them most serious first. Done when every finding cites both sides, or the report says plainly that nothing failed.

## Checks

- **Decision against decision.** Two D-entries that say different things, or a *Replaces* line whose old wording survives elsewhere.
- **Doc or ticket against decision.** A doc, glossary entry, crate-map row or ticket that states something a decision overturned.
- **The fallbacks.** These are in `rust/crates/chronicle/conventions.md` under "Fallbacks". Each one describes a kind of failure to look for:
  - *separation*: two stages decide the same fact, or a later stage redoes an earlier one;
  - *handed a dialect*: a stage holds a fact about one dialect, through a default, a fallback, a built-in table or code that names a dialect;
  - *declared or common*: a symbol, prefix or word comes from anywhere but the common lexical set (D91) or the dialect's declarations;
  - *flag the unknown*: something a dialect does not define is guessed, defaulted or passed on instead of flagged.
- **One purpose per document** (conventions.md, "Writing documents and tickets"). A decision recorded outside decisions.md, open work outside the roadmap and tickets, or state outside the roadmap.
- **Stale references.** A D-number, R-number, ticket, path, item name, count or "Where the code is today" item that no longer matches its target. Any `file:line` in a document or ticket is a finding whether it still matches or not (conventions.md, "Point at code by name"); the fix names the item. Example diagnostic output is not a citation.
- **Claims match the code** (conventions.md). A sentence that describes the code and is no longer true.
- **Rules hold in every crate.** Run on a full audit, and on a change review when the change adds a crate or edits a mechanically checkable R-rule (one you can confirm by grep). For each such rule, grep every `rust/crates/chronicle*/` crate for it. Examples: R4's exceptions (nothing under a crate's `src/` allows `unwrap_used`, and every `#[allow(clippy::expect_used)]` there gives its reason), and R14's `SCAFFOLD(Mn): remove when ...` form on every marker.

### Corpus checks (full audit only)

- **Resolved tickets are archived** (D69). Every ticket with `Status: resolved` sits under `.scratch/chronicle-archive/`, unchanged apart from relative links the move broke, which are repaired. `grep -l "^Status: resolved" .scratch/chronicle-m*/issues/*.md` should find nothing.
- **The roadmap's built list matches the archive.** Every archived ticket's id appears in `roadmap.md`'s "Built and verified" line, and every id there is archived.
- **Blocker lines resolve.** Every `Blocked by:` and spec link names a file that exists. If it names an archived ticket, the line says so.
