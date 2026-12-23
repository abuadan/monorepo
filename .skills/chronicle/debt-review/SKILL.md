---
name: chronicle-debt-review
description: Review the code of the Chronicle crates (rust/crates/chronicle*) for tech debt - band-aids, impossible states, facts written twice, work in the wrong layer, slow paths, weak tests. Use when asked for a debt, code-health or architecture review of Chronicle, and when a milestone's last ticket is resolved.
---

# Chronicle debt review

Find **debt** in the code: places that work today and make the next change wrong, slow or risky. The worst kind is the **band-aid**, code that hides a problem from the user or the caller where it should report it or make it impossible. Report findings for the user to rule on; change no code. `chronicle-doc-review` reviews the documents, and `/code-review` a single change; this reviews what has settled between them.

The rules are `rust/crates/chronicle/conventions.md` (R1 to R16, "Fallbacks") and `decisions.md`. Load the skills `rust-data-types` and `rust-error-handling` first: they hold the checks for types and errors. Review inline, in one session; use subagents only if the user asks for them.

## Steps

1. **Scope.** Find the newest `.scratch/chronicle-reviews/*-debt/findings.md`; its first lines name the commit it reviewed. If there is none, the last review was the hardening review at `526b3a9` (`.scratch/chronicle-hardening/spec.md`).
   - **Since the last review** (the default): the files that `git diff --stat <commit> -- rust/crates` lists, each read whole, because debt sits between the new lines and the old ones.
   - **Every crate**, when the user asks, or when the last three reviews each covered only changes.

   Done when the crates and files in scope are listed, with the commit under review.
2. **Known debt.** Read the open tickets in `.scratch/chronicle-*/issues/`, the table of differences and "Known gaps" in `roadmap.md`, `.scratch/chronicle-later/spec.md`, and the user's earlier rulings in past debt reviews. Done when you can say of any finding whether it is already owned, or was dropped before and why.
3. **Count.** Run `.skills/chronicle/debt-review/signals.sh` at the last reviewed commit and now. For each sign that rose, and in a review of every crate for each sign, read its places: `signals.sh --sites <sign>`. A count is a place to look, not a finding. Done when each rise is explained by a finding or by a reason it is fine.
4. **Read.** Go through the crates from the lowest layer up (the crate map in `design.md`), and put every check below to every file in scope. Done when each file is marked read against each group of checks.
5. **Confirm.** A finding about behaviour (a wrong result, a panic, a dropped error, a slow path) is *reproduced*: run it, and keep the input and the output. One you cannot run is marked *read only*. Look for the reason before calling code wrong: the doc comment, the D-number, `git log -S`, the ticket's Answer. The hardening review had findings that were not real (tickets 05 and 11 say which). Done when every finding is marked, and those that were not real are listed with why.
6. **Report.** Write `.scratch/chronicle-reviews/<YYYY-MM-DD>-debt/findings.md`, then summarise it in chat. Done when the report has every part listed under "The report".
7. **Tickets,** after the user has ruled, and only for what they accepted: in `.scratch/chronicle-hardening/` while that effort is open, else in a new `.scratch/chronicle-debt-<YYYY-MM-DD>/`, by `docs/agents/issue-tracker.md` and the ticket rules in conventions.md. A finding that a milestone already owns becomes a line in that milestone's ticket. Done when every accepted finding is in one ticket.

## Checks

Each has an example that was real here. Look for its relatives, not for the example.

**Band-aids**

- **An invented value.** A default, a clamp or a saturating sum where the code does not know: a table named with double quotes when the dialect declares no quote, a missing type read as `"UNKNOWN"`, a size of 5,000,000,000 dropped. The unknown is said (D10, "Fallbacks"), or is an error.
- **A lost error.** `Option` or `.ok()` where the reason mattered, a statement skipped, a `_ =>` arm that returns nothing (R15).
- **A cure for the symptom.** Code that removes, repairs or checks again what an earlier step should never have produced: a second error at one place filtered out, a value validated again because its type admits bad ones. Follow the value back to where it goes wrong; the finding belongs there.
- **A disguised panic.** `unwrap_or_else(|e| unreachable!(..))` to pass a lint, an `#[allow]` whose reason is not an invariant of ours (R4).
- **An invariant that only debug builds hold.** `debug_assert!`, then code that carries on.
- **A claim that is not true.** A fix marked `MachineApplicable` that gives broken SQL, a message that names the wrong thing, a doc comment the code has left behind.
- **A test bent to the code.** A snapshot, count or accepted-list changed to pass, with no reason in the ticket or commit.

**Types and errors**

- The checklists of `rust-data-types` and `rust-error-handling`.
- **Half-built values.** A placeholder patched later, public fields beside a `check()`, a builder's product that must be checked again.
- **Traits that disagree.** `Eq`, `Hash` and `Ord` that compare different things.
- **Text for meaning.** Code after the lexer that compares spelling where there is a keyword, a node kind or a token shape (D73, D91).

**Architecture**

- **A fact written twice.** Two tables, lists or types kept in step by hand; one test or one crate copying another's helper.
- **The wrong layer.** A stage that decides again what an earlier one decided, or knows a dialect ("Fallbacks"). A dependency the crate map does not show, or one taken only for a type or two, which belong lower.
- **Two ways to do one thing.** Two engines, entry points or constructors, one of them only forwarding.
- **Too much in one place.** A file with several responsibilities, a function that is a list of unrelated checks, a parameter passed to every function of a type that holds it.
- **Public by accident.** A glob re-export, or a public item nothing outside the crate uses (R13).
- **Left behind.** A `SCAFFOLD(Mn)` whose milestone is done, an item only tests use, a dependency, file or setting nothing needs (R14).

**Cost**

- **Work that grows faster than its input.** A scan of all the tokens, tables or errors for each one of them. Double the input twice and time a release build: the time should double each time.
- **Recursion over a tree** without `chronicle_syntax::with_room` or a loop. Bazel's unoptimised build shows it first.
- **Work repeated for each parse** that the dialect could hold ready.

**Tests**

- An error tested by `is_err()` or by its text alone (R11).
- Public behaviour with no test. Change the line that matters: if every test still passes, it has none.

## The report

- **First lines:** the commit reviewed, the commit of the review before it, the mode, and the crates in scope.
- **Findings,** most serious first: what a user sees before what a maintainer sees. Each gives the check it fails, the code by name (never a line number), *reproduced* with input and output or *read only*, what goes wrong because of it, and the fix at its cause. Places with one cause are one finding.
- **The guard** for each kind of finding that came more than once: the lint, type or test that would stop the next one. Name one that is already planned (Hardening-27 holds the lints).
- **Already owned:** the finding and its ticket, one line each.
- **Not real:** what looked wrong and why it is right, so that the next review does not raise it again.
- **Counts:** the table of signs at both commits, and one sentence on whether debt grew.
- **Recommendation:** which findings to fix now, which with the next ticket that touches the file, and which to leave.
