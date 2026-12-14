# Chronicle docs and tickets rewrite (plan approved 14 December 2026)

Rewrites every Chronicle document and the open `.scratch` tickets from the grooming decisions D1 to D70
(`.scratch/chronicle-grooming/session-2026-12-13.md`), instead of patching them (D44, D68, D69, D70).

## Why

The six Chronicle docs come to about 25,000 words (decisions.md 7,200, design.md 6,800, roadmap.md 6,300,
README 2,000, conventions.md 1,300, GLOSSARY.md 1,000), plus four crate-level docs and 76 ticket files. They
contradict each other and the decisions, and much of their size is the same idea explained in several places.

## Principles

1. **Written from D1 to D70, not from the old docs.** Old docs are read only to carry over what is still true,
   checked against the code (for example, what works today).
2. **One purpose per document.** Anything said elsewhere is linked, not repeated.
3. **Every rule cites its D-number**, so any statement can be traced to its decision.
4. **Only roadmap.md and the tickets say "open".** design.md describes the design as decided; no
   "under review" notes.
5. **No length targets** (user, 14 December 2026): a document may be long; the rewrite removes what is stale or
   wrong, not words for their own sake.
6. **One document at a time:** outline first, then draft, user approval before the next. The agent does not
   commit.

## Steps, in order

| # | Document | Holds |
|---|---|---|
| 1 | `rust/crates/chronicle/decisions.md` | D1 to D89 as the current record (D68; D71 to D89 from step 1a): what is true now, "replaces" lines for reversals, grouped by theme, numbers unchanged. First because everything else cites it. |
| 2 | `rust/crates/chronicle/GLOSSARY.md` (+ check `GLOSSARY-MAP.md`) | one entry per term the decisions introduced or redefined: base, core, on top, side crate, semantic model, operator tree, catalog, property definition, schema facts, observed / intended, pending / drift, conflict / difference, environment, engine, data group, source set, mapped span, state file, build identity |
| 3 | `rust/crates/chronicle/design.md` | architecture only: the **crate map** (D27, D35) as the source of truth, layer and pipeline diagrams derived from it; the structures (CST, AST, semantic model with operator tree); dialect model; certainty; catalog and property definitions; ingestion; comparison; boundaries (no optimiser, never changes a database) |
| 4 | `rust/crates/chronicle/roadmap.md` | what is built today (checked against the code), M20 to M31 one short paragraph each (outcome, what a user can run, link to its spec), the later list; no design |
| 5 | `rust/crates/chronicle/README.md` | what Chronicle is (D1), what works today, a quick start that runs today, a map of the docs |
| 6 | `rust/crates/chronicle/conventions.md` | still-true working rules (tests first, dependency approval, naming), checked against the code; counts regenerated |
| 7 | crate docs: `chronicle-parser/README.md`, `chronicle-benchmark/README.md`, `chronicle-lexer/LEXING.md`, `chronicle-dialect/KEYWORDS.md` | describe existing code: checked against it, rewritten where they disagree with the code or the decisions |
| 8 | pointers: `CLAUDE.md` (Chronicle line), `docs/agents/domain.md`, `GLOSSARY-MAP.md` | links and doc lists only |
| 9 | tickets (D69, D70) | move resolved tickets (M0 to M5, M6-01, M6-02, M7-01) unchanged to `.scratch/chronicle-archive/`; write M20 to M31 folders; rewrite `chronicle-later`; mark `chronicle-opportunities` "settled by D62 to D67"; delete old open tickets after carrying over still-true content (tests, fixtures such as M9-01's `001/002/007`, M13-02's guard list) |

### Ticket depth (decided 14 December 2026)

Decided (user): **full tickets for M20, M21 and M22**; **spec plus ticket titles for M23 to M31**, with full tickets
written when each milestone comes up. Writing all twelve in full now would go stale the way today's tickets did.

## Finishing

- Archive the grooming session file after the rewritten decisions.md is approved (D68).
- Verify: markdownlint through the pre-commit hook on every changed file; every link and `Blocked by` target
  resolves; every cited D-number exists; a search for dead terms comes up empty ("relational IR",
  `chronicle-lineage`, `chronicle-migrate`, `chronicle-stats`, "manifest", "default schema", "`standard`
  dialect", "relational summary"). Report results as found.

## Done when

- Steps 1 to 9 are approved by the user, one by one.
- The checks under "Finishing" pass, or each failure is reported.
