# M7-01 Unknown table, end to end: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `chronicle --dialect postgres --project f.sql`, where `f.sql` holds `CREATE TABLE orders (...); SELECT * FROM order_lines;`, reports `UnknownTable` at `order_lines` and exits 1. `FROM orders` and `FROM ORDERS` report nothing.

**Architecture:** The thinnest path through every new layer:

- CST → **owned AST** (`chronicle-ast`, a new crate; today's views crate becomes `chronicle-views`),
- DDL → `SchemaChange` → **catalog** (`chronicle-catalog`),
- references → **binder and semantic model** (`chronicle-binder`), with typed ids inside a run and an `ObjectKey` on every definition,
- the **CLI** renders bind errors.

Later M7 tickets widen each layer.

**Tech Stack:** Rust 2024, Rowan (existing), no new third-party dependencies.

**Spec:**

- `.scratch/chronicle-m07-names/issues/01-unknown-table-tracer.md` (the ticket and its "Scoping" answer),
- `rust/crates/chronicle/design.md#identity-in-the-semantic-model`,
- `rust/crates/chronicle/conventions.md` (R1 to R14).

## Global Constraints

- Tests first: every task starts with a failing test (conventions.md, working rules).
- No new third-party crate.
- Every new crate has `[lints] workspace = true`, is in `rust/Cargo.toml` `default-members`, and has a `BUILD.bazel` mirroring its Cargo targets, with `lint_config = ":lints"` on every Rust target.
- Library crates carry `#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]` and never print (R4, R12).
- Errors: one enum per layer, named after the SQL problem, plain data, `Clone + PartialEq + Eq + Send + Sync + 'static`, private fields with accessors, tested by `kind()` and `span()` (R1–R3, R8, R11).
- Equality and hashing of owned-AST values ignore spans.
- Lowering never fails or panics: broken input lowers to `Statement::Error`.
- Ids (`RelationId`) never leave the `Model` that made them; `ObjectKey` is what crosses runs.
- Delete what is replaced (R14): no `chronicle_ast` view types may remain under the old name after Task 1.
- Verify at the end, as conventions.md says: `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo doc --locked --no-deps` (from `rust/`), and `bazel test //rust/crates/...` (from the repository root).
- **Do not run `git commit`.** The user commits from their own terminal. Each task ends by listing the changed files for them.

## Review Focus

1. **Qualified names of every length:** a fully qualified name that is defined exactly as written (`analytics.events.page_views`) resolves. A name that matches only up to a session-decided level is `Unknown(SessionCatalog)` or `Unknown(SessionSchema)` with no diagnostic. More parts than the dialect allows is `TooManyNameParts`. Tests in Tasks 4 and 5.
2. **A syntax error before a reference** (`SELECT FROM; SELECT * FROM t`): the broken statement lowers to `Statement::Error`, and the next statement is still bound. Test in Task 3 (lowering) and Task 6 (CLI: the parse error and the bind error both print, exit 1).
3. **Quoted versus unquoted under Postgres:** `CREATE TABLE "Orders"` is not found by `FROM orders`, and is found by `FROM "Orders"`. Test in Task 4.
4. **The same table created twice in one file:** a reference to it is `Resolution::Ambiguous` with both ids, with no panic and no `UnknownTable`. Test in Task 5.
5. **`--project` given a value that is neither an existing path nor SQL** (`--project ordrs.sql`, a typo): it gets the existing "path is not a file or directory" error and is not parsed as SQL. Test in Task 6.

---

### Task 1: Rename `chronicle-ast` to `chronicle-views`

**Files:**

- Move: `rust/crates/chronicle-ast/` → `rust/crates/chronicle-views/` (`git mv`, so history is kept)
- Modify: its `Cargo.toml` (`name = "chronicle-views"`) and `BUILD.bazel` (target names, crate name `chronicle_views`)
- Modify: `rust/Cargo.toml` `default-members`
- Modify: `rust/crates/chronicle/Cargo.toml`, `BUILD.bazel` and `src/lib.rs` (`pub use chronicle_views as views;`, replacing `pub use chronicle_ast as ast;`)
- Modify: docs naming the crate: `chronicle/README.md` crates table, `design.md` layers table and dependency line, `roadmap.md` owned-AST goal line. The dependency line becomes `chronicle-migrate → chronicle-catalog → chronicle-ast → chronicle-views`.

**Interfaces:**

- Produces: crate `chronicle_views` with today's API unchanged, and the facade path `chronicle::views`. The name `chronicle-ast` is free for Task 3.

- [ ] **Step 1:** Make the moves and renames. This is a pure refactor, so no new test: the existing tests are the check.
- [ ] **Step 2:** Run `cargo test --locked -p chronicle-views -p chronicle` from `rust/`. Expected: PASS, with the same test counts as before. Then run `grep -rn "chronicle_ast\|chronicle-ast" rust/crates --include='*.rs' --include='*.toml' --include='*.bazel'`. Expected: no hits.
- [ ] **Step 3:** Hand off for commit: list the changed files.

### Task 2: Unquote identifiers in the lexer

**Files:**

- Modify: `rust/crates/chronicle-lexer/src/lib.rs` (`Quoted::contents`, plus one public function)
- Test: the same file's `tests` module

**Interfaces:**

- Produces: `pub fn unquote_identifier(text: &str) -> Option<Cow<'_, str>>` in `chronicle_lexer`. Given the text of a `QuotedIdentifier` token, it returns the name with the quotes removed and doubled closers collapsed. It borrows when nothing is escaped. It returns `None` when `text` is not a closed quoted identifier. It needs no `LexicalConfig`: the opener tells the quote, and identifiers always use `Escapes::Doubled`. It is built on a new private `Quoted::contents(self) -> Cow<'src, str>`.

- [ ] **Step 1: Write the failing test** `unquoting_removes_quotes_and_collapses_doubled_closers`:
  - `unquote_identifier("\"a\"\"b\"") == Some("a\"b")`
  - `` unquote_identifier("`a``b`") == Some("a`b") ``
  - `unquote_identifier("[a]]b]") == Some("a]b")`
  - `unquote_identifier("\"Orders\"")` is `Some(Cow::Borrowed("Orders"))`
  - `unquote_identifier("orders") == None`
  - `unquote_identifier("\"open") == None`
  - `unquote_identifier("'s'") == None` (a string, not an identifier)
- [ ] **Step 2:** Run `cargo test -p chronicle-lexer unquoting`. Expected: it fails to compile because the function doesn't exist.
- [ ] **Step 3:** Implement `Quoted::contents` and `unquote_identifier`.
- [ ] **Step 4:** Run `cargo test -p chronicle-lexer`. Expected: PASS.
- [ ] **Step 5:** Hand off for commit.

### Task 3: The owned AST and lowering (`chronicle-ast`)

**Files:**

- Create: `rust/crates/chronicle-ast/{Cargo.toml,BUILD.bazel,src/lib.rs,src/lower.rs}`. Dependencies: `chronicle-views`, `chronicle-syntax`, `chronicle-source`, `chronicle-lexer`. Dev-dependency: `chronicle-parser`.
- Modify: `rust/Cargo.toml` `default-members`; the facade (`pub use chronicle_ast as ast;`, plus its Cargo/Bazel dependency)

**Interfaces:**

- Produces:
  - `pub struct Loc(pub Span)`: a source location that **always compares equal and hashes to nothing**, so `#[derive(PartialEq, Eq, Hash)]` on AST types ignores spans.
  - `pub struct Ident { pub value: String, pub quoted: bool, pub loc: Loc }`. `value` has its quotes removed (via Task 2) and is **not** folded: folding is the binder's job.
  - `pub struct ObjectName { pub parts: Vec<Ident>, pub loc: Loc }`
  - `pub enum Statement { CreateTable(CreateTable), Query(Query), Unsupported(Loc), Error(Loc) }`
  - `pub struct CreateTable { pub name: ObjectName, pub loc: Loc }`
  - `pub struct Query { pub select: Select, pub loc: Loc }`
  - `pub struct Select { pub from: Vec<ObjectName>, pub loc: Loc }`: every named table in `FROM`, joined tables included, in source order. Subqueries in `FROM` are skipped until M7-04.
  - `pub fn lower(root: &SyntaxNode, file: FileId) -> Vec<Statement>`
- Lowering rules:
  - A statement whose range contains a parse error, or which lacks the parts it needs, lowers to `Error`.
  - A statement kind not lowered yet (INSERT, UPDATE and so on) lowers to `Unsupported`. M7-08 fills these in.
  - Never panics.

- [ ] **Step 1: Write the failing tests** in `src/lower.rs`:
  - `the_same_query_lowered_from_differently_spaced_source_is_equal`: `lower` of `SELECT * FROM t` equals `lower` of `select  *\n from   t`.
  - `a_statement_with_a_syntax_error_lowers_to_error_and_the_next_still_lowers`: `SELECT FROM; SELECT * FROM t` lowers to `[Error(_), Query(..)]`, and the second query's `from[0].parts[0].value == "t"`.
  - `create_table_lowers_its_name_with_quotes_removed`: `CREATE TABLE "Orders" (id int)` gives `CreateTable` with name parts `[Ident { value: "Orders", quoted: true }]`.
  - `unquoted_names_keep_their_spelling`: `SELECT * FROM ORDERS` gives `value == "ORDERS"` and `quoted == false`.
  - `joined_tables_are_all_in_from`: `SELECT * FROM a JOIN b ON a.x = b.x` gives `from` values `["a", "b"]`.
  - `qualified_names_keep_every_part`: `FROM s.t` gives parts `["s", "t"]`.
  - `insert_lowers_to_unsupported`.
  - In `lib.rs`: `loc_never_affects_equality`.
- [ ] **Step 2:** Run `cargo test -p chronicle-ast`. Expected: it fails to compile.
- [ ] **Step 3:** Implement the types and `lower`, reading the CST through `chronicle_views` (`Root::statements`, `CreateStatement::path`, `Select::from_clause`, `FromClause::tables` and `joins`, `Path::segments`).
- [ ] **Step 4:** Run `cargo test -p chronicle-ast` and `bazel test //rust/crates/chronicle-ast/...`. Expected: PASS.
- [ ] **Step 5:** Hand off for commit.

### Task 4: The catalog (`chronicle-catalog`)

**Files:**

- Create: `rust/crates/chronicle-catalog/{Cargo.toml,BUILD.bazel,src/lib.rs,src/key.rs,src/memory.rs,src/change.rs}`. Dependencies: `chronicle-ast`, `chronicle-dialect`, `chronicle-source`.
- Modify: `rust/crates/chronicle-dialect/src/dialect.rs`: add `DialectBuilder::default_schema(&str)` and `Dialect::default_schema() -> Option<&str>` (`None` means the session decides), and `DialectBuilder::name_parts(u8)` / `Dialect::name_parts() -> u8` (the most parts a relation name may have; baseline 3), all inherited through `extends`. The baseline has no default schema. `postgres.rs` sets `"public"`, `sqlite.rs` sets `"main"` and 2 name parts, and `snowflake.rs` sets `"PUBLIC"`.

**Interfaces:**

- Produces:
  - `pub struct Name(String)`: a name after folding. `Name::fold(ident: &Ident, fold: Fold) -> Name`: unquoted is folded (`Lower` → lowercase, `Upper` → uppercase, `None` → as written), quoted is kept exact. `as_str()`.
  - `pub enum Qualifier { Named(Name), SessionDefault }`
  - `pub enum ObjectKey { Relation { catalog: Qualifier, schema: Qualifier, name: Name } }`. The other variants are listed in design.md and **not built here**.
  - `ObjectKey::relation(name: &ObjectName, dialect: &Dialect) -> Result<ObjectKey, TooManyNameParts>`. It fills levels from the right. A missing schema is `Named(default_schema)` when the dialect has one, otherwise `SessionDefault`. A missing catalog is always `SessionDefault`. More than `dialect.name_parts()` parts is `Err(TooManyNameParts { parts, allowed })`.
  - `pub struct RelationInfo { key: ObjectKey, defined_at: Span }`, with accessors.
  - `pub enum Lookup<'a> { Found(&'a RelationInfo), Ambiguous(&'a [RelationInfo]), NotFound, Unknown(UnknownReason) }`
  - `pub enum UnknownReason { IncompleteMetadata, SessionCatalog, SessionSchema }`
  - `pub trait Catalog { fn relation(&self, key: &ObjectKey) -> Lookup<'_>; fn relation_names(&self, schema: &Name) -> Vec<&Name>; }`
  - `pub enum Completeness { Complete, Incomplete }`
  - `pub struct InMemoryCatalog`: `new(Completeness)`, `apply(&mut self, change: &SchemaChange)`, implements `Catalog`. Lookup, in order:
    1. an exact key match gives `Found` (`Ambiguous` for two creates of one key);
    2. otherwise, if some stored key would match after treating a `SessionDefault` level on either side as equal to the other side's `Named` level, the result is `Unknown(SessionCatalog)` (catalog level) or `Unknown(SessionSchema)` (schema level);
    3. otherwise, a miss is `NotFound` when `Complete` and `Unknown(IncompleteMetadata)` when `Incomplete`.
  - `pub enum SchemaChange { Create { relation: ObjectKey, at: Span } }`
  - `pub fn schema_changes(statements: &[Statement], dialect: &Dialect) -> Vec<SchemaChange>`: one `Create` per `CreateTable` whose name makes a key (names with too many parts are skipped here; the binder reports them). It does no I/O.

- [ ] **Step 1: Write the failing tests:**
  - `postgres_folds_unquoted_names_to_lower_case_and_keeps_quoted_names_exact`: `orders` and `ORDERS` both key to `(SessionDefault, public, orders)`; `"Orders"` keys to `(SessionDefault, public, Orders)`.
  - `names_fill_levels_from_the_right`: under postgres, `analytics.t` gives `(SessionDefault, analytics, t)` and `db.analytics.t` gives `(db, analytics, t)`. Under the baseline (no default schema), `t` gives `(SessionDefault, SessionDefault, t)`.
  - `too_many_parts_is_an_error`: `a.b.c.d` under postgres gives `Err(TooManyNameParts { parts: 4, allowed: 3 })`, and `a.b.c` under sqlite gives `allowed: 2`.
  - `a_fully_qualified_name_defined_as_written_is_found`: create `analytics.events.page_views`, look up the same → `Found`.
  - `a_session_decided_level_is_unknown_not_missing`: create `events.page_views` (baseline: catalog `SessionDefault`), look up `analytics.events.page_views` → `Unknown(SessionCatalog)`; and the reverse direction too.
  - `a_miss_against_complete_metadata_is_not_found` and `a_miss_against_incomplete_metadata_is_unknown`.
  - `a_table_created_twice_is_ambiguous`.
  - `schema_changes_turn_create_table_into_create`: lower `CREATE TABLE orders (id int)` under postgres, then check `[Create { relation: public.orders, at: <span of the statement> }]`.
  - In `chronicle-dialect`: `default_schema_and_name_parts_are_declared_and_inherited` (baseline `None` and 3).
  - In `chronicle-dialects`: postgres `Some("public")`, sqlite `Some("main")` and 2 parts, snowflake `Some("PUBLIC")`.
- [ ] **Step 2:** Run `cargo test -p chronicle-catalog -p chronicle-dialect`. Expected: compile failures.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo test -p chronicle-catalog -p chronicle-dialect -p chronicle-dialects`. Expected: PASS.
- [ ] **Step 5:** Hand off for commit.

### Task 5: Binder and semantic model (`chronicle-binder`)

**Files:**

- Create: `rust/crates/chronicle-binder/{Cargo.toml,BUILD.bazel,src/lib.rs,src/model.rs,src/error.rs}`. Dependencies: `chronicle-ast`, `chronicle-catalog`, `chronicle-dialect`, `chronicle-source`, `chronicle-diagnostics`.

**Interfaces:**

- Consumes: Task 3's `Statement` and `ObjectName`; Task 4's `ObjectKey`, `Catalog`, `Lookup`, `RelationInfo` and `UnknownReason`.
- Produces:
  - `pub struct RelationId(u32)`. It is `Copy + Eq + Hash`, has no public constructor, and is only obtained from a `Model`.
  - `pub struct RelationDef { key: ObjectKey, defined_at: Span }`, with accessors.
  - `pub enum Resolution { Definition(RelationId), Ambiguous(Vec<RelationId>), NotFound, Unknown(UnknownReason), Invalid }`
  - `pub struct RelationRef { name: ObjectName, span: Span, resolution: Resolution }`, with accessors.
  - `pub struct Model`, with:
    - `definitions() -> impl Iterator<Item = (RelationId, &RelationDef)>`
    - `references() -> &[RelationRef]`
    - `key(&self, id: RelationId) -> &ObjectKey`
    - `lookup(&self, key: &ObjectKey) -> KeyLookup`
    - `errors() -> &[BindError]`
  - `pub enum KeyLookup { Found(RelationId), Ambiguous(Vec<RelationId>), NotFound }`
  - `pub enum BindErrorKind { UnknownTable, TooManyNameParts }`
  - `pub struct BindError`: `kind()`, `span()`, `name() -> &str` (as written), `suggestion() -> Option<&str>`, and `to_diagnostic(&self) -> Diagnostic`, with code `chronicle::bind::unknown_table`, message ``no table named `order_lines` ``, a primary label at the reference, and a "did you mean `orders`?" help when there is a suggestion. `TooManyNameParts` has code `chronicle::bind::too_many_name_parts` and message ```a.b.c.d` has 4 parts; postgres allows at most 3``.
  - `pub fn bind(statements: &[Statement], catalog: &dyn Catalog, dialect: &Dialect) -> Model`
- Binding rules (M7-01): every table reference in `Select::from` gets a `RelationRef`.
  - A name with too many parts: `Resolution::Invalid`, plus `BindError::TooManyNameParts` at the name.
  - `catalog.relation(key)`:
    - `Found(info)` → intern `info` into the arena (the same `(key, defined_at)` gives the same id) → `Definition(id)`
    - `Ambiguous(infos)` → intern each → `Ambiguous(ids)`
    - `NotFound` → `NotFound`, plus `BindError::UnknownTable`, with a suggestion from `catalog.relation_names(schema)` via `chronicle_diagnostics::closest_match`
    - `Unknown(r)` → `Unknown(r)`, with no error.

- [ ] **Step 1: Write the failing tests:**
  - `an_unknown_table_is_an_error_at_the_reference`: catalog from `CREATE TABLE orders (id int)`, bind `SELECT * FROM order_lines`; `errors()[0].kind() == UnknownTable` and `span()` covers `order_lines` exactly (R11).
  - `the_suggestion_names_only_tables_in_the_catalog`: `FROM ordrs` suggests `orders`; with no similar table, the suggestion is `None`.
  - `folding_resolves_upper_case_references_under_postgres`: `FROM ORDERS` resolves to `Definition(id)`, and `key(id)` is `public.orders`.
  - `ids_and_keys_convert_both_ways`: `lookup(key(id)) == Found(id)`; a key never defined gives `NotFound`.
  - `a_table_created_twice_resolves_ambiguously_without_an_error` (Review Focus 4).
  - `quoted_names_must_match_exactly_under_postgres` (Review Focus 3).
  - `a_fully_qualified_bigquery_style_name_resolves` (Review Focus 1): the catalog has `CREATE TABLE analytics.events.page_views`, and `FROM analytics.events.page_views` gives `Definition`.
  - `a_name_qualified_differently_from_its_definition_is_unknown_not_an_error`: `CREATE TABLE events.page_views` then `FROM analytics.events.page_views`, under the baseline dialect, gives `Unknown(SessionCatalog)` and no errors.
  - `too_many_name_parts_is_an_error_at_the_name`: `FROM a.b.c.d` under postgres gives `TooManyNameParts`, with its span covering `a.b.c.d`.
  - `an_unknown_answer_from_the_catalog_is_not_an_error`: with an `Incomplete` catalog, `Unknown(IncompleteMetadata)` and no errors.
  - `bind_error_is_plain_data`: the R3 trait bounds, checked at compile time.
- [ ] **Step 2:** Run `cargo test -p chronicle-binder`. Expected: compile failures.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `cargo test -p chronicle-binder`. Expected: PASS.
- [ ] **Step 5:** Hand off for commit.

### Task 6: `chronicle --project` (CLI) and docs

**Files:**

- Modify: `rust/crates/chronicle-cli/src/lib.rs` (`--project`), `src/error.rs`, `Cargo.toml` and `BUILD.bazel` (dependencies on `chronicle-ast`, `chronicle-catalog`, `chronicle-binder`)
- Create: `rust/crates/chronicle-cli/tests/fixtures/postgres/unknown_table.sql` (`CREATE TABLE orders (id bigint, amount numeric(10, 2));\nSELECT * FROM order_lines;\n`)
- Modify: `rust/crates/chronicle-cli/tests/check_command.rs` (or a new `tests/project_command.rs` with its own Bazel `rust_test`)
- Docs: `chronicle/README.md` (status, "Try it", crates table rows for `chronicle-ast`, `chronicle-views`, `chronicle-catalog` and `chronicle-binder`), `decisions.md` (a 12 December entry: the owned AST is `chronicle-ast`, the views are renamed `chronicle-views`, the binder is `chronicle-binder`), `roadmap.md` (M7 state), `conventions.md` (current test counts), and the ticket's `## Answer` with `Status: resolved`.

**Interfaces:**

- Consumes: `lower`, `schema_changes`, `InMemoryCatalog`, `bind`, `BindError::to_diagnostic`, and the existing `chronicle_diagnostics::render`.
- Produces: the `--project <PATH|SQL>` flag, which conflicts with `--check`, `--compile` and `--query`. Behaviour:
  - a value naming an existing file is read;
  - a directory is `CliError::ProjectDirectory` (marked `// SCAFFOLD(M7-02): remove when projects span files`);
  - a value that is not an existing path and contains whitespace is SQL, named `<project>`;
  - anything else is `CliError::PathNotFound`.

  Then: parse → print the parse errors → `lower` → `schema_changes` → `InMemoryCatalog::new(Complete)` with them applied → `bind` → print each bind error as a diagnostic → print the summary `checked 1 file(s): N error(s)` or `checked 1 file(s): no problems found`. The exit code is 1 if there are any errors.

- [ ] **Step 1: Write the failing tests** (they run the binary):
  - `project_reports_an_unknown_table_and_exits_1`: the fixture under `--dialect postgres --project`. Exit 1; stderr contains `unknown_table.sql:2:15`, ``no table named `order_lines` `` and `checked 1 file(s): 1 error(s)`.
  - `project_resolves_a_table_regardless_of_case`: `--project "CREATE TABLE orders (id int); SELECT * FROM ORDERS"` exits 0 and prints `checked 1 file(s): no problems found`.
  - `project_reports_parse_and_bind_errors_together` (Review Focus 2): `"SELECT FROM; SELECT * FROM nope"` exits 1, and stderr has both the parse error and ``no table named `nope` ``.
  - `project_of_a_missing_path_is_not_parsed_as_sql` (Review Focus 5): `--project ordrs.sql` exits 1 with `ordrs.sql: path is not a file or directory`.
- [ ] **Step 2:** Run `cargo test -p chronicle-cli`. Expected: the four tests fail (clap rejects `--project`).
- [ ] **Step 3:** Implement the flag and the `CliError` variant. Don't change `--check`, `--compile` or `--query`.
- [ ] **Step 4:** Run the full verification from Global Constraints. Expected: everything passes, and Bazel lists the new targets for `chronicle-views`, `chronicle-ast`, `chronicle-catalog` and `chronicle-binder`.
- [ ] **Step 5:** Update the docs listed above with the exact counts that ran, then hand off for commit.
