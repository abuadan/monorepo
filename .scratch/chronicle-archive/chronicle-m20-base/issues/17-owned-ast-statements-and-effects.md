# M20-17 Owned AST shape for statements, constraints and effects

Type: task
Status: resolved
Blocked by: none (06 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/06-owned-ast-shape.md`)

## Goal

Every core statement beyond queries has a place in the owned AST, and each records what it does to the database (D2, D23; conventions R15). Split from 06 on 14 December 2026, so the query shape can land first.

## Slice

`INSERT INTO t SELECT ...` and `CREATE TABLE t (id int PRIMARY KEY)` each lower to their own node, and each records its effect. `GRANT SELECT ON t TO r` and `COMMENT ON TABLE t IS '...'`, which the grammar does not parse yet, have a node with an effect, ready for 21 to lower to.

## Touches

- what is lowered here is what `ansi`'s grammar parses today: `INSERT`, `UPDATE`, `DELETE`, `MERGE`, `CREATE TABLE`, `CREATE VIEW`, `ALTER` and `DROP`. Every other statement and query form below gets its node, its effect and its place in the visitors; its dialect's hook lowers to it later (07 the mechanism, 21 Postgres)
- DML (`INSERT`, `UPDATE`, `DELETE`, `MERGE`) and DDL (`CREATE`, `ALTER`, `DROP`, `IF [NOT] EXISTS`)
- `CREATE VIEW` and `CREATE MATERIALIZED VIEW`, with their query lowered as a `Query` (lineage reads it); a view is one `NotChecked` part today
- the other objects SQL depends on: `CREATE SCHEMA`, `CREATE INDEX`, `CREATE SEQUENCE`, `CREATE FUNCTION` (its body kept as one unchecked unit for now; checking SQL bodies, D80, is in the later spec)
- `TRUNCATE`, a write
- `SET` and `USE`, which change how names resolve (D48): session changes
- transaction control (`BEGIN`, `COMMIT`, `ROLLBACK`, `SAVEPOINT`), which migration checks read; its effect is none, as D23 has no kind for it
- `VALUES (..)` and `TABLE t` as cases of `QueryBody`, not statements: they stand wherever a query does (`FROM (VALUES (1)) x`, either side of `UNION`)
- column and table constraints (`PRIMARY KEY`, `UNIQUE`, `NOT NULL`, `CHECK`, `REFERENCES`); today the column-level ones are dropped in `chronicle-ast/src/lower.rs`, and so are the kind of a table constraint and the columns of `REFERENCES`
- the options of `CREATE TABLE` (`IF NOT EXISTS`, `TEMPORARY`, `OR REPLACE`), dropped today
- `ColumnDef::data_type` becomes `Option<TypeName>`, made by the same `spaced_text` as a cast's type, so a type has one shape and `visit_type_name` reaches it
- access statements (`GRANT`, `REVOKE`, `CREATE POLICY` with its expressions kept as `Expr`; D15) and descriptions (`COMMENT`; D17)
- statement effects recorded for core statements: read, write (target, feeds, kind), schema change, session change, none (D23)
- the core building-block shapes dialects lower to first: `QUALIFY` and `LATERAL` (D23)
- the `Extension` node with its clause and statement kinds, as shape only; 07 fills it from hooks. The relation-producing kind waits for the first dialect that declares one

## Done when

Tests first (conventions.md).

- each statement `ansi`'s grammar parses lowers to its node, with its effect tested by variant
- each other statement listed in Touches has a node; its effect and its visitor walk are tested on values built in the test
- the query of `CREATE VIEW v AS SELECT a FROM t` is a `Query`, equal to the same query on its own
- `VALUES (1)` and `TABLE t` have cases in `QueryBody`, tested the same way at the top level, in `FROM` and in a set operation
- column-level `PRIMARY KEY`, `UNIQUE` and `NOT NULL` are kept (they feed constraints, M23)
- written equality (D24) tells apart `CREATE TABLE` statements that differ: `(a int)` and `(a int NOT NULL)`, `(a int)` and `(a int PRIMARY KEY)`, `PRIMARY KEY (a)` and `UNIQUE (b)`, `DEFAULT 1` and `CHECK (1)`, `REFERENCES u (x)` and `REFERENCES u (y)`, with and without `IF NOT EXISTS`, `TEMPORARY` or `OR REPLACE`; all these pairs are equal today
- two spellings of one type, `numeric(10,2)` and `NUMERIC(10, 2)`, make equal columns; today they do not
- lowering every case of the ANSI and Postgres corpora still never panics
- `Visit` and `VisitMut` reach every new node

## Out of scope

- statements few dialects share or Chronicle need not understand: `COPY`, `CALL`, `DO`, `EXPLAIN`, `CREATE TRIGGER`, `CREATE TYPE`, `CREATE DOMAIN`, Snowflake's stages, streams, tasks and dynamic tables. Each is its dialect's `Extension` with a declared effect
- parsing new statements (19 for Postgres; `USE` comes with a dialect that has it)
- dialect lowering hooks (07); binding effects (M22-04); typing constraints (M23)

## Docs

- design.md, the structures (owned AST); `chronicle-ast` `//!` docs

## Answer

Built on 22 December 2026.

**The shape.** `Statement` (`chronicle-ast/src/statement.rs`) has a node for every statement in Touches, `Extension` and `NotChecked` included. `Statement::effect()` (`effect.rs`) derives the effect from the node, so a rewrite with `VisitMut` cannot leave it out of date; only an `ExtensionStatement` stores one, the effect its dialect declares. A statement that is not lowered, has a syntax error or declares no effect is `Effect::Unknown`, which is not `Effect::None`. So is a query with a `NotChecked` part or an `Extension` at any depth, because that part could write; only a query read whole is `Read`. A `Write` says what the read parts say: the statement's `not_checked` parts must be read with it, as an `INSERT` with an unread `ON CONFLICT DO UPDATE` also changes rows. `QueryBody` has `Values` and `Table`, `Select` has `qualify` and `extensions`, and `TableRef` has `lateral`. Column and table constraints, the `CREATE TABLE` options and `ColumnDef::data_type: Option<TypeName>` are kept. `Visit` and `VisitMut` reach the new nodes.

**Lowering** (`lower/statement.rs`) builds what `ansi`'s grammar parses. A statement, `ALTER` action or constraint missing a part it needs is kept whole as not checked; words and nodes left over go into its `not_checked`. The other nodes are shapes only.

**Binder.** A query and `CREATE TABLE` are bound as before. A `VALUES` body, `TABLE t`, `QUALIFY`, `LATERAL` and extensions are reported as not checked (the table of `TABLE t` binds). A view and every other statement are one not-checked part each.

**Corpus.** `every_corpus_case_lowers` in `chronicle-benchmark` now also fails on an accepted case whose statement is kept whole as not checked for its kind or as a view. It passes over every corpus, the frozen Postgres one included. Breaking the lowering of `INSERT`, `UPDATE`, `DELETE`, `ALTER` or `DROP` makes it fail; breaking `MERGE` does not, so no accepted case covers it.

**Effects.** `GRANT`, `REVOKE`, `CREATE POLICY` and `COMMENT ON` are schema changes; nothing about access is stored or computed (D15). `CREATE TABLE ... AS` is a schema change, not a write. Transaction control has the effect none.

**Deviations.**

- A `CREATE TABLE` node missing a needed part is now `NotChecked(StatementKind(CreateTable))`, which the binder reports. It was `Statement::Error`, which the binder skips silently. `StatementKind::CreateTable` exists only for this case.
- `MERGE INTO` a subquery, and a view with no query or with table constraints, are kept whole as not checked.

**Left out, for 20 and 21.** These have no place in the AST yet:

- `ON CONFLICT`; until it has one, an `INSERT` carries it in `not_checked`, and its `Write` says only `Insert`
- `WITH` before `INSERT`, `UPDATE`, `DELETE` or `MERGE`
- data-modifying CTEs: one that reached a `Query` as a `NotChecked` part makes the effect unknown; its place must give the statement the write's effect, not `Read`
- table functions in `FROM`
- `SELECT ... INTO` and `FOR UPDATE`; as parts not checked they make the query's effect unknown
- `ALTER ... OWNER TO`
- `ALTER TABLE`: `ADD COLUMN IF NOT EXISTS`, `SET` and `DROP DEFAULT`, `SET` and `DROP NOT NULL`, `DROP`, `RENAME` and `VALIDATE CONSTRAINT`, `ENABLE ROW LEVEL SECURITY`. An action lowering does not know stays `AlterAction::NotChecked`, and the statement's effect is still `SchemaChange`
- `ALTER` of an index, sequence, schema or function
- `MERGE ... DO NOTHING`
- `SET (a, b) = (...)`
- generated and identity columns
- `RELEASE SAVEPOINT`

**For M28.** `COMMIT` has the effect none, so D65's guard, as worded, lets it through.

**Not measured.** Lowering speed.
