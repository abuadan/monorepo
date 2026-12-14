# M30 Language server

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md#m30-language-server)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Goal

The same checks, switches and facts as the CLI, in an editor: findings as you type, hover with types and explanations, go-to-definition, completion, and switching the environment (D9, D10, D49).

## What a user can do when it is done

Open a project with `chronicle.toml` in an editor: findings appear as files change, broken statements still bind what parsed, hover explains how a name resolved and why a fact is unknown, and a status item shows and switches the environment.

## Done when

- the language server uses the checks mechanism and settings of the CLI, with no separate code path
- editor buffers over disk are a source set (D38)
- hover shows types, certainty with its reason, and which context layer filled each name level (D10 item 31)
- the selected environment is shown and can be switched (D49)

## Notes

- The crate's name is roadmap.md Q3; a crate-map row comes first (D27).
- Carried from the deleted M14 tickets.

## Tickets (titles; written in full when the milestone starts)

1. Research: how to build the language server (old M14-01)
2. Diagnostics from the checks mechanism; editor buffers as a source set (old M14-02)
3. Hover: types, certainty and explain (old M14-03)
4. Go to definition, across files and upstream projects (old M14-04)
5. Completion (old M14-05)
6. Lineage view (old M14-06)
7. Showing and switching the environment (D49)
