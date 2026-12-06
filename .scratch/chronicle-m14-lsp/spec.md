# M14 Editor

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md).

## Goal

A language server gives the checks that exist by then (syntax, names, lint; type and migration checks as M8 and M9 land) in the editor, plus hover, go-to-definition, completion and lineage.

## What a user can do when it is done

Opening a Postgres project in an LSP-capable editor shows Chronicle diagnostics as you type.

## Done when

- each LSP feature has an integration test driving the server over stdio

## Notes

The server's design and LSP crate are researched first (01); new dependencies need approval.

Detailed design: `roadmap.md (editor and lint section)`.

## Tickets

- [M14-01 Research: how to build the language server](issues/01-research-language-server.md)
- [M14-02 Language server with diagnostics](issues/02-lsp-diagnostics.md)
- [M14-03 Hover shows types](issues/03-lsp-hover-types.md)
- [M14-04 Go to definition](issues/04-lsp-go-to-definition.md)
- [M14-05 Completion](issues/05-lsp-completion.md)
- [M14-06 Lineage view](issues/06-lsp-lineage-view.md)
