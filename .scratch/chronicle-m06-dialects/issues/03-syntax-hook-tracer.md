# M6-03 SyntaxHook tracer with SQLite PRAGMA

Type: task
Status: open
Blocked by: chronicle-m06-dialects/01, chronicle-m05-simplify/03

## Goal

Replace string-linked rules with typed Rust hooks against a public parser API (design.md, dialect model). Prove the API end to end on one construct before porting everything.

## Slice

SQLite `PRAGMA` parses through `impl SyntaxHook for PragmaStatement`; its node kind comes from `p.node::<PragmaStatement>()`, no name strings.

## Touches

- `chronicle-parser` public `ParserApi`
- `chronicle-dialect` builder `.statement(..)`
- `chronicle-dialects/src/sqlite.rs`

## Notes

- **Lowering hooks (decided 12 December 2026, user):** a `SyntaxHook` should be able to declare how its node lowers into the owned AST (`chronicle-ast`), for example `PragmaStatement` lowering to a statement the binder understands, or snowflake `@stage` lowering to an external table source. Without a lowering hook the node is never dropped: since M7-01 a general pass reports every dialect-added node the lowering did not consume as `NotCheckedReason::DialectSyntax { dialect, construct, form }` ("the dialect declares no lowering for it"; conventions R15). M7-01 finds dialect nodes through the permanent `chronicle_parser::added_constructs(&Dialect)` (name, `DialectForm`, node kind), which misses a dialect construct that reuses a core role's kind (a join, statement or expression form) and names two constructs sharing a kind after the first; typed hooks with their own kinds remove both limits, and each hook adds its lowering to its `added_constructs` entry. Shape the hook trait here so a lowering method can be added without breaking it. **Amended 13 December 2026 (decisions.md D21):** M6 is parsing only; lowering to the AST, `Extension` kinds and binding declarations belong to M7-15, which is blocked by this ticket (M7-08, the core AST shape, is not).
- Hook trait shape and `p.node::<T>()` kind allocation are in design.md, dialect model (`SyntaxHook::first_words` and `parse(&self, p: &mut ParserApi)`; the kind is allocated for the hook type when the dialect is built; dialect kinds are `u16` from `SyntaxKind::CORE_END` (M5-03) and numbers need not be stable across versions: decisions.md, 5 December). The `ParserApi` method set (peek/consume, wrapping, `Expectation` errors) is shaped by this tracer; add only what `PragmaStatement` needs.

## Done when

Tests first (conventions.md).

- a test parses `PRAGMA foo = 1` to the same CST shape as today
- engine guarantees hold for hooks and are tested: a hook that accepted its first words consumes at least one token, events balance, recovery synchronises on the hook's first words
- expectations use `Expectation`, not prose

## Out of scope

- porting all remaining rules (04)

## Docs

- design.md dialect model: status
