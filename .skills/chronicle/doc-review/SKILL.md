---
name: chronicle-doc-review
description: Use after a Chronicle grooming session or any change to rust/crates/chronicle/decisions.md, conventions.md, another Chronicle doc or a ticket set in .scratch/chronicle-m*, before it is committed, and when asked to review the Chronicle docs for contradictions.
---

# Chronicle doc review

Find **contradictions** in Chronicle's documents before they settle into sediment. A contradiction is two places that cannot both be true: two decisions, a doc and a decision, a ticket and a decision, or a doc and the code. Report findings for the user to rule on; edit nothing until they do. Decisions win over other docs (D3, D68), but a decision that conflicts with another decision, or with the fallbacks, goes to the user.

## Steps

1. **Scope.** List the changed text: `git diff` plus untracked files under `rust/crates/chronicle*/` (`*.md`) and `.scratch/chronicle-m*/`, against the commit or branch the user names (default: `HEAD`). Read every changed section in full, and every D-number, R-number and ticket it cites. Done when every changed section is listed with the decisions and tickets it touches.
2. **Check.** Apply every check below to every changed section, and to each passage elsewhere that covers the same subject: grep `decisions.md`, `conventions.md`, `design.md`, `GLOSSARY.md`, `roadmap.md`, the crate docs (`chronicle-lexer/LEXING.md`, `chronicle-parser/README.md`, `chronicle-language/KEYWORDS.md`, `chronicle-benchmark/README.md`) and the open tickets for its key terms. For a claim about code, grep the code. Done when every check has been run on every changed section.
3. **Report.** Write `.scratch/chronicle-reviews/<YYYY-MM-DD>-docs/findings.md`, then summarise it in chat. Each finding gives the check it fails, **both sides** quoted with `file:line`, and a proposed fix. Rank them most serious first. Done when every finding cites both sides, or the report says plainly that nothing failed.

## Checks

- **Decision against decision.** Two D-entries that say different things, or a *Replaces* line whose old wording survives elsewhere.
- **Doc or ticket against decision.** A doc, glossary entry, crate-map row or ticket that states something a decision overturned.
- **The fallbacks.** These are in `rust/crates/chronicle/conventions.md` under "Fallbacks". Each one describes a kind of failure to look for:
  - *separation*: two stages decide the same fact, or a later stage redoes an earlier one;
  - *handed a dialect*: a stage holds a fact about one dialect, through a default, a fallback, a built-in table or code that names a dialect;
  - *declared or common*: a symbol, prefix or word comes from anywhere but the common lexical set (D91) or the dialect's declarations;
  - *flag the unknown*: something a dialect does not define is guessed, defaulted or passed on instead of flagged.
- **One purpose per document** (conventions.md, "Writing documents and tickets"). A decision recorded outside decisions.md, open work outside the roadmap and tickets, or state outside the roadmap.
- **Stale references.** A D-number, R-number, ticket, path, `file:line`, count or "Where the code is today" item that no longer matches its target.
- **Claims match the code** (conventions.md). A sentence that describes the code and is no longer true.
