# Domain Docs

How the engineering skills should consume this repo's domain documentation when exploring the codebase.

This is a **multi-context** repo: `GLOSSARY-MAP.md` at the root lists each context and where its glossary lives.

## Before exploring, read these

- **`GLOSSARY-MAP.md`** at the repo root: it points at one `GLOSSARY.md` per context. Read each one relevant to the topic.
- **`docs/adr/`** at the repo root: system-wide decisions.
- **Context-scoped decisions**: `<context>/docs/adr/` for the context you're working in.
- **Chronicle** (any `rust/crates/chronicle*` crate): also read `rust/crates/chronicle/decisions.md` (the current record of every decision, numbered D1 onwards; a new decision is added there as the next D-number, never as an ADR file), `design.md` (the crate map), `roadmap.md` and `conventions.md` in the same directory.

If any of these files don't exist, **proceed silently**. Don't flag their absence; don't suggest creating them upfront. The `/domain-modeling` skill (reached via `/grill-with-docs` and `/improve-codebase-architecture`) creates them lazily when terms or decisions actually get resolved.

## File structure

```
/
├── GLOSSARY-MAP.md
├── docs/adr/                              ← system-wide decisions
└── rust/crates/chronicle/
    ├── GLOSSARY.md
    └── decisions.md                       ← Chronicle's decision record (D-numbers)
```

When a new context gets its own glossary, add a row to `GLOSSARY-MAP.md`.

## Use the glossary's vocabulary

When your output names a domain concept (in an issue title, a refactor proposal, a hypothesis, a test name), use the term as defined in the relevant `GLOSSARY.md`. Don't drift to synonyms the glossary explicitly avoids.

If the concept you need isn't in the glossary yet, that's a signal: either you're inventing language the project doesn't use (reconsider) or there's a real gap (note it for `/domain-modeling`).

## Flag ADR conflicts

If your output contradicts an existing ADR (or an entry in Chronicle's `decisions.md`, cited by its D-number), surface it explicitly rather than silently overriding:

> _Contradicts ADR-0007 (event-sourced orders), but worth reopening because…_
