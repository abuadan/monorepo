# M7-01 Unknown table, end to end

Type: task
Status: resolved
Blocked by: chronicle-m05-simplify/05, chronicle-m06-dialects/02

## Goal

Thread the thinnest possible path through every new layer: owned AST, catalog, binder, project CLI. Every later M7 ticket widens this path rather than building a layer in isolation.

## Slice

`chronicle --dialect postgres --project f.sql` where `f.sql` holds `CREATE TABLE orders (...); SELECT * FROM order_lines;` reports `UnknownTable` at `order_lines`, with exit code 1; `FROM orders` reports nothing.

## Touches

- owned AST: decide `chronicle-ast::owned` vs new `chronicle-hir` (record in decisions.md); `Statement`, `CreateTable`, `Query`/`Select` with `FROM` a single `ObjectName`; `Ident { value, quoted }`; spans beside values, equality and hashing ignore spans; lowering never fails (`Statement::Error(span)`)
- new crate `chronicle-catalog`: `Catalog` trait, `Lookup::{Found, NotFound, Unknown(reason)}`, `RelationInfo`, `SchemaChange::Create` from owned-AST DDL; no I/O
- binder: table references only, dialect name folding (Postgres lower, quoted names exact)
- `chronicle-cli`: `--project PATH|"SQL"` for a single file or quoted SQL
- `chronicle-lexer`: `Quoted::contents` for unquoting (see Notes)

## Scoping (answered 12 December 2026)

The store and how things are identified are decided in [design.md, identity in the semantic model](../../../../rust/crates/chronicle/design.md#identity-in-the-semantic-model) (decisions.md, 12 December 2026). For this ticket:

- the binder's arena holds table definitions and table references only; a definition has a typed `RelationId`, and a reference records what it resolved to (a `RelationId`, or unknown, or not found);
- every definition stores its `ObjectKey::Relation { catalog, schema, name }`, each part folded with the dialect's `Fold` (Postgres lower; quoted names exact). Levels left out are the dialect's static default (Postgres schema `public`, until `search_path` arrives in M7-07) or `SessionDefault`. A reference that differs from a definition only at a session-decided level is `Unknown`, not an error; more parts than the dialect allows is `TooManyNameParts`;
- the model converts both ways, `key(id)` and `lookup(key) → Found | Ambiguous | NotFound`, each tested;
- `Column`, `Local`, fingerprints and the comparison are not built here (M7-03, M7-04, M10).

## Notes

- **Unquoting names.** `Ident { value, quoted }` needs the unquoted text: `"a""b"` lowers to `a"b`, and only then is folding applied (unquoted names only). Nothing can unquote today: `IdentifierQuote::quote` exists but has no inverse, and a `Token` records only `TokenKind::QuotedIdentifier`, not which quote. The lexer-private `Quoted` (`chronicle-lexer/src/lib.rs`) already knows a spelling's quoting and escape rule, so add `Quoted::contents(self) -> Cow<str>` there (borrowed when nothing is escaped) and make the smallest public surface lowering needs, rather than a second unquoting routine in the AST crate. Test first: `"a""b"`, `` `a``b` ``, `[a]]b]` and an unquoted `ORDERS` lower to the expected `Ident` values.

## Done when

Tests first (conventions.md).

- owned AST test: two `SELECT * FROM t` lowered from differently spaced source are equal
- lowering test: a syntax-error statement lowers to `Statement::Error` without panic
- catalog test: `Lookup` returns `NotFound` against complete metadata and `Unknown` when the catalog says so
- binder test: `UnknownTable` kind and span asserted (R11); suggestion names only in-scope tables
- CLI test on the fixture: one diagnostic, exit 1; `FROM ORDERS` resolves (folding)

## Out of scope

- multiple files (02)
- columns (03)
- CTEs (04)

## Docs

- decisions.md: AST crate choice
- README.md status and using it

## Answer

Resolved 12 December 2026.

Built the thinnest path through every new layer:

- `chronicle-ast` (owned AST, `lower(&Parse, FileId)`; broken input lowers to `Statement::Error`), the views renamed `chronicle-views`.
- `chronicle-catalog` (`ObjectKey` with three levels, `Catalog`, `InMemoryCatalog`, `schema_changes`) and `chronicle-binder` (`bind`, `Model`, `BindError::to_diagnostic`).
- `chronicle --project <PATH|SQL>` in `chronicle-cli`: parse errors and unknown tables are reported together, summary `checked 1 file(s): N error(s)`, exit 1 on any error. Fixture: `chronicle-cli/tests/fixtures/postgres/unknown_table.sql`.

Tests first: the four CLI tests in `chronicle-cli/tests/project_command.rs` failed before the flag existed (clap exit 2). Decisions are in decisions.md ("owned AST, catalog and binder (M7-01)").

What ran:

- `cargo test --locked`: 397 passed, 0 failed, in 37 binaries.
- `cargo clippy --locked --all-targets -- -D warnings`: clean.
- `cargo doc --locked --no-deps`: no warnings.
- `bazel test //rust/crates/...`: 23 of 23 pass (new: `project_command_test`, plus the `chronicle-ast`, `chronicle-catalog`, `chronicle-binder` and `chronicle-views` test targets).

Follow-ups from the final review, all done:

- `CREATE TABLE ... AS` bodies are bound, so unknown tables inside them are reported.
- `Catalog::candidates` returns relations, and suggestions are tiered (same schema, same catalog, anywhere), prefer a same-named table, are written qualified as far as needed to key back to that table, and use the definition's spelling (quoted only when needed, including reserved words).
- An unknown-table error for a name with no schema says which default schema was used ("was read as `PUBLIC.ORDERS`"); Snowflake keeps `PUBLIC`.
- Queries with `WITH` are not checked until M7-04, so CTE names are not reported as unknown tables.
- Parse errors are attributed to the last statement starting at or before them; `name_parts` is validated 1 to 3; name folding is ASCII only.

Last round (user decisions, 12 December 2026):

- Bracketed query bodies (`((SELECT ...))`, also after `CREATE TABLE ... AS`) lower like the bare `SELECT`.
- A parse error belongs to a statement only inside it or across whitespace and comments; a `;` or other token in between leaves it with no statement, so `CREATE TABLE a (i int); SELECT * FROM zz; FROM t` still reports `zz`.
- Nothing is dropped: `Unsupported`/`UnsupportedQuery` became `NotChecked` (with a `NotCheckedReason`), `Select.from` holds `FromItem::{Table, NotChecked}`, `Model::not_checked()` lists the parts, and `--project` prints each as a note (`chronicle::bind::not_checked`). Summary: `checked 1 file(s): N error(s), M part(s) not checked` (`no errors, M part(s) not checked` when N is 0). Exit code depends only on errors.
- Subqueries outside `FROM` are kept as `NotCheckedReason::SubqueryInExpression` (`Select.not_checked`), found by a syntax-tree walk so no clause can drop one; `SELECT * FROM t WHERE x IN (SELECT y FROM nope)` gives a note, not a false error.
- Final counts: `cargo test --locked` 401 passed in 37 binaries; clippy and doc clean; `bazel test //rust/crates/...` 23 of 23.

Round D (user decisions, 12 December 2026):

- D1: syntax a dialect adds is reported by name. `NotCheckedReason::DialectSyntax { dialect, construct, form }`; `lower` is unchanged because `Parse` carries its dialect. Snowflake `QUALIFY` gives "snowflake `QUALIFY` clause is not checked: the dialect declares no lowering for it"; `@stage` in `FROM` is `DialectSyntax` (not `Other`). Tests: ast `a_dialect_clause_is_kept_as_not_checked`, `a_dialect_table_source_is_named`, `standard_sql_reports_no_dialect_syntax`; CLI `project_names_dialect_syntax_it_does_not_check`.
- D2: `CreateTable` keeps `columns` and `constraints`; `REFERENCES` targets are bound (`a_foreign_key_to_a_missing_table_is_an_unknown_table`, `a_foreign_key_to_its_own_table_resolves`, CLI `project_reports_a_foreign_key_to_a_missing_table`); `DEFAULT`/`CHECK` expressions are `NotChecked(ColumnExpression)` at their exact span.
- D3: a subquery's span includes its parentheses, `EXISTS` too.
- Final counts: `cargo test --locked` 411 passed in 37 binaries; clippy and doc clean; `bazel test //rust/crates/...` 23 of 23.

Known gaps: a directory for `--project` (M7-02), views in the catalog (M7-05), SQLite's default schema keys as `MAIN`.
