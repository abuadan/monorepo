# M14-01 Research: how to build the language server

Type: research
Status: open

## Goal

Decide how Chronicle's language server is built before writing it, based on what other linters and editors do.

## Questions

- What other language servers for SQL and for linters do: for example sqruff, the Postgres language server, ruff's server, rust-analyzer. How each is structured, what it re-checks after an edit, and what users report as working well or badly.
- Unsaved edits: how servers treat an open editor buffer that differs from the file on disk, and how far a change spreads (the edited file only, or every file that reads what it defines).
- Incremental re-checking of a project: what is cached between edits, and what project analysis (M7-02) would need to expose to support it.
- Where the server lives: its own crate or a `chronicle-cli lsp` subcommand.
- Which LSP crate to use, with pros and cons of each: for example `lsp-server` with `lsp-types` (synchronous), `tower-lsp` and its forks (async, needs a runtime), and others found along the way. Maintenance, size, build cost and how well each fits a synchronous, `rayon`-based analysis.

## Done when

- a short write-up in this ticket under `## Answer`, with a recommendation and the rejected options with reasons
- a dated decisions.md entry records the design and any dependency the project owner approves

## Out of scope

- writing the server (02)

## Docs

- decisions.md
