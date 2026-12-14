# Chronicle glossary

Terms as Chronicle uses them. Decisions are numbered as in [decisions.md](decisions.md) (13 December 2026, D1 to D24).

## Syntax

- **ANSI SQL**: SQL as standardised in ISO/IEC 9075 (SQL:2023 today), which ANSI adopts. It is Chronicle's baseline grammar and baseline dialect; in code the dialect is still named `standard` (`--dialect standard`, `Dialect::standard()`) until ticket M6-06 renames it to `ansi`. Anything outside it is **dialect syntax** (non-ANSI), parsed by that dialect's hooks.
- **ANSI SQL, dialect syntax and core building blocks are different things.** ANSI SQL and dialect syntax are about *spelling*: which words a dialect accepts. A core building block is about *meaning*, which Chronicle defines once (see Meaning below). A building block may have an ANSI spelling (`GRANT`), only dialect spellings (`QUALIFY`, `COMMENT ON`), or both, and each dialect binds its spellings to it (D23).
- **Token**: a piece of source text with a kind (`Identifier`, `Number`, `Operator`, ...) and a byte span.
- **Trivia**: tokens with no grammar meaning that must be kept so the tree reproduces the source: whitespace, line comments and block comments. The grammar never sees them; the tree builder puts them back. Source comments stay trivia; they are not catalog facts.
- **CST (concrete syntax tree)**: a tree that keeps every byte of the source. Chronicle's is a Rowan tree. It answers *what was written*.
- **Green tree / red tree (Rowan)**: the green tree is the immutable data (kind, text, children; no parents, no positions; shareable across threads). The red tree (`SyntaxNode`) is a cursor over it with parent pointers and offsets, built on demand.
- **Event**: one instruction from the grammar to the tree builder: start a node of kind K, take the next significant token as kind K, finish the node.
- **Role**: a construct whose meaning the core knows (`Where`, `Join`, `WindowFilter`); a dialect supplies the words, the core owns the node kind, so one rule or lowering covers it in every dialect.
- **Private kind**: a node kind a dialect invents (`Pragma`); the core treats it as opaque unless the dialect lowers it.

## Meaning

- **AST (owned AST)**: Rust types per construct, keeping meaning (`Add(a, b)`), not layout. It answers *what was written*, in a form that is easy to work with.
- **Lowering**: converting the CST into the owned AST. It happens once and dialect hooks own it for their syntax (D21). Nothing else is called lowering.
- **Building block**: something Chronicle defines once and ships, which dialects use, wrap or bind their own spelling to: types (D4), catalog object kinds (D11), views (D13), core constructs including common non-ANSI ones such as `QUALIFY` (D23).
- **`Extension`**: an AST node for dialect syntax with no core building block. Three kinds: relation-producing, clause and statement; each declares what Chronicle needs to bind it (D23).
- **Statement effect**: what a statement does, declared or derived: read, write, schema change, session change (`USE`, `SET search_path`) or none (D23).
- **Binding**: resolving each name to what it refers to (a table, column, CTE, alias, type, function). It adds meaning; it is not lowering.
- **Semantic model**: the result of binding and typing: definitions and references with typed ids, a type for every expression, the output columns of every query, and **column derivation** (which columns feed each output column, and which only filter or join). It answers *what names and expressions mean*.
- **Written equality / meaning equality**: two expressions written the same way (AST, spans ignored) versus two expressions that mean the same thing after binding (resolved names, folded spelling, operator identity). Neither assumes commutativity (D24).
- **Relational IR**: a layer on top of the semantic model that says *what a statement does to data* (scan, filter, join, write, ...) independent of dialect syntax (D18 to D21). Lineage does not need it; optimisers, comparisons and duplicate detection use it.

## Facts and certainty

- **Fact**: something Chronicle holds as true, possibly unknown: a table exists, a column's type, which column feeds another. Every fact has a state and a provenance (D10).
- **Known / Unknown / Conflicting**: a fact's state. `Unknown` carries a typed reason (`SyntaxError`, `NoSource`, `IncompleteSource`, `SessionSetting`, `NotChecked`, `DependsOn`); `Conflicting` lists the values and the sources that disagree within one environment.
- **Schema facts**: what a source says about objects: which schemas, tables, views, columns, types, constraints, functions and descriptions exist, and their shape. The catalog holds schema facts. They are never data (row values) and never statistics (row counts, distributions), which belong to a crate on top (D16). Chronicle's docs say "schema facts" rather than "metadata", which could mean any of these.
- **Provenance**: how a fact is known: observed from a source (with a time), inferred, asserted by a user (with a reason), or built in.
- **Source**: where facts come from: project files, replayed migrations, a snapshot, a connector.
- **Environment**: a place SQL runs (dev, prod, ...), which may span several engines (D12). Facts are held per environment; comparing environments gives differences, not conflicts.
- **`Complete` / `AtLeast`**: whether a source lists everything in a set or only some of it. Under `Complete`, absence is a known fact; under `AtLeast`, a miss is `Unknown`.
- **Finding**: a rule's report about facts, with a level, evidence and a fix where possible. A **heuristic** ("`orders` and `_orders` are probably the same") is always a finding, never a fact.
- **Unknown is not wrong**: the default for correctness rules. Safety rules may treat unknown as risky (D10).

## Layers and crates

- **Core**: what Chronicle's own aims need: parsing, lowering, AST, catalog, binder, semantic model, types, certainty, the checks mechanism and correctness rules (D22).
- **Crate on top**: anything else, using only public API: lineage, the relational IR, safety and habits rules, security, statistics, derived properties, the CLI and LSP.
- **No amplification**: an artifact holds nothing its inputs did not (conventions R16).
