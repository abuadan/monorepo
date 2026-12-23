# Doc review: the debt review skill (23 December 2026)

Change review against 6cd1382. In scope: the new skill `chronicle-debt-review` and the new line in conventions.md, "Working rules". Read against R1 to R16, "Fallbacks", D10, D73, D91, `docs/agents/issue-tracker.md`, Hardening-27 and the `chronicle-doc-review` skill.

## Findings

Nothing failed.

## Checked

- **No rule is stated twice.** The skill cites the R-rules and the two Rust skills for what they hold, and adds what to look for.
- **Two reviews at the end of a milestone.** `chronicle-doc-review` audits the documents and this one the code. Neither covers the other's part.
- **Where findings go** agrees with `chronicle-doc-review`: `.scratch/chronicle-reviews/`, with tickets only after the user rules.
