# M7-01 follow-ups Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix the layering of the `chronicle` facade, make identifier quoting a dialect rule that the owned AST records, keep every part of the source in the AST, and make the binder's and CLI's output explicit (foreign ids, catalog listing, same-named tables, full summary).

**Architecture:** A new crate `chronicle-authoring` takes the facade's current role as the dialect-writing API; `chronicle-dialects` builds on it, and `chronicle` becomes the top crate that re-exports everything. The parser lists what a dialect adds (`added_constructs`), replacing the temporary `node_kind`. Quoting rules (which quote splits on dots) live on `Dialect`; the AST keeps which quote was used and each name's text as written.

**Tech Stack:** Rust 2024, Cargo workspace at `rust/`, Bazel (`rules_rust`), Rowan CST.

**Spec:** the user's decisions of 12 December 2026, recorded below (there is no separate spec file). Background: `rust/crates/chronicle/conventions.md` (R1–R15), `decisions.md`, `roadmap.md`, and the previous plan `01-unknown-table-tracer.md`.

### Decisions this plan implements (user, 12 December 2026)

1. `Model::key` returns `Result<&ObjectKey, ForeignId>`: an id from another model is an error, not a silent `None`.
2. Split the facade: a new crate `chronicle-authoring` holds the dialect-writing API; `chronicle-dialects` depends on it; `chronicle` becomes the top crate and re-exports authoring, dialects, AST, catalog and binder. A user's dialect file still writes `use chronicle::...`.
3. For an unknown table, list every same-named table in the catalog, and say plainly that sharing a name across schemas is a poor practice.
4. Keep the suggestion order: within each tier, an exact name first; the reference's own schema still comes first (`staging.order_` before `marts.orders`). No change.
5. Text between statements that is not a statement (a stray `)`) is kept in the AST as `Statement::Error`.
6. Quoting is a dialect rule. The dialect says, per identifier quote, whether quoted text is one name part or a dotted path (BigQuery: `` `my-project.test.table` `` means the same as `` `my-project`.test.table ``). The AST records which quote each part used, and each name's text as written; messages show names as written; suggestions and notes write names with the dialect's quoting.
7. Listing every relation is the default for a catalog; not listing is an explicit opt-out (`Listing::NotListed`), never a partial list.
8. The `--project` summary always shows every count.
9. No scaffolding: `chronicle_parser::node_kind` is replaced by a permanent `added_constructs(&Dialect)`; the `SCAFFOLD(M6-03)` marker goes.
10. A bracketed part that is not checked (a set operation, a `WITH`) is reported with the location of the whole bracketed part, brackets included.

Not in this plan: reporting "can't verify" lookups (parked, user to decide); binding statements with parse errors (noted on M14-02); SQLite folding.

## Global Constraints

- Tests first: every task starts with a failing test (conventions.md, working rules).
- No new third-party crate.
- Every new crate has `[lints] workspace = true`, is in `rust/Cargo.toml` `members` and `default-members`, and has a `BUILD.bazel` mirroring its Cargo targets (library, unit tests, integration tests, doc tests), with `lint_config = ":lints"` on every Rust target.
- Library crates carry `#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]` and never print (R4, R12).
- Errors: one enum or struct per layer, named after the problem, plain data, `Clone + PartialEq + Eq + Send + Sync + 'static`, private fields with accessors, `Display` and `std::error::Error` (R1–R3, R8, R11).
- Equality and hashing of owned-AST values ignore spans (`Loc`).
- Lowering never fails or panics: broken input lowers to `Statement::Error`.
- Nothing is dropped (R15): every part of a statement is analysed or reported as not checked.
- Delete what is replaced (R14).
- Enums over bools, no tuples in public APIs, exhaustive matches without `_ =>` on the crate's own enums (`.claude/skills/rust-data-types`).
- Verify at the end of every task: `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo doc --locked --no-deps` (from `rust/`), and `bazel test //rust/crates/...` (from the repository root). Format with `cargo fmt -p <crate>`.
- **Do not run `git commit`, `git add`, `git stash`, `git reset`** or anything that changes the index, HEAD or branches; `git mv` only where a task moves a tracked file. The working tree holds other uncommitted work that must stay as it is.

## Review Focus

- A user's dialect file written with `use chronicle::...` (the facade's doc example) still compiles after the split; macros `name!` and `node_name!` are reachable from both `chronicle` and `chronicle_authoring`.
- Mixed quoting in one name (`` `p`.d.`t` ``) in a splitting dialect, and a quoted part containing `.` in a non-splitting dialect (Postgres `"a.b"` is one part).
- Stray text at the very start or end of a file, and two stray pieces in a row, each lower to their own `Statement::Error`.
- An unknown table written with quote escapes (`"a""b"`, `[my tabl]`) is shown exactly as written in the message.
- A table defined twice under the same key appears once in the same-name list.

---

### Task 1: Split the facade into `chronicle-authoring` and a top-level `chronicle`

**Files:**

- Create: `rust/crates/chronicle-authoring/{Cargo.toml,BUILD.bazel,src/lib.rs}`
- Modify: `rust/crates/chronicle/{Cargo.toml,BUILD.bazel,src/lib.rs}`, `rust/crates/chronicle-dialects/{Cargo.toml,BUILD.bazel,src/*.rs}`, `rust/Cargo.toml`, `rust/Cargo.lock`
- Modify docs: `rust/crates/chronicle/decisions.md` (new dated entry; do not rewrite the M6-01 entry), `rust/crates/chronicle/design.md` (the "`chronicle-dialects` depends on the facade" sentence), `rust/crates/chronicle/README.md` (crate list, if it has one)
- Test: `rust/crates/chronicle/tests/facade.rs` (new)

**Interfaces:**

- Produces: crate `chronicle_authoring` exporting everything `chronicle` exports today except `ast`, plus the free functions in `chronicle/src/lib.rs` (`render_short`, `diagnostics`, `render_parse_errors`, `render_parse_error`). `chronicle` exports `pub use chronicle_authoring::*;` and the modules `ast`, `catalog`, `binder`, `dialects`.

- [ ] **Step 1: Write the failing test** `rust/crates/chronicle/tests/facade.rs`:

```rust
// The facade re-exports the lower crates, so their types are the same types.
fn same_catalog(c: chronicle_catalog::InMemoryCatalog) -> chronicle::catalog::InMemoryCatalog { c }
fn same_model(m: chronicle_binder::Model) -> chronicle::binder::Model { m }
fn same_dialect(d: chronicle_authoring::Dialect) -> chronicle::Dialect { d }

#[test]
fn the_facade_reexports_every_layer() {
    let dialect = chronicle::dialects::Registry::builtin().get("snowflake").expect("built in");
    let parsed = chronicle::parse("SELECT a FROM t", &same_dialect(dialect));
    assert!(parsed.errors().is_empty());
    let _ = (same_catalog as fn(_) -> _, same_model as fn(_) -> _);
}
```

(Keep the three identity functions exactly.)

- [ ] **Step 2: Run it and see it fail** — `cargo test --locked -p chronicle --test facade`: fails, `chronicle_authoring` and `chronicle::catalog` do not exist.

- [ ] **Step 3: Create `chronicle-authoring`.** Move the body of `chronicle/src/lib.rs` (crate docs with the `acme` example and `compile_fail` examples, re-exports, render functions, unit tests) into `chronicle-authoring/src/lib.rs`, minus `pub use chronicle_ast as ast;`. Its doc examples use `chronicle_authoring::`. Crate doc first line: "The API for writing a dialect: the builder, the syntax vocabulary and `parse`."

- [ ] **Step 4: Point `chronicle-dialects` at it.** Dependency `chronicle` → `chronicle-authoring`; every `use chronicle::` and doc-example `chronicle::` in `chronicle-dialects/src` becomes `chronicle_authoring::`. Bazel deps likewise.

- [ ] **Step 5: Make `chronicle` the top crate.** `src/lib.rs`: a short crate doc (keep one `acme`-style example written with `use chronicle::...`, so a user's dialect file shape is tested), then `pub use chronicle_authoring::*;` and `pub use chronicle_ast as ast; pub use chronicle_catalog as catalog; pub use chronicle_binder as binder; pub use chronicle_dialects as dialects;`. Dependencies: `chronicle-authoring`, `chronicle-ast`, `chronicle-catalog`, `chronicle-binder`, `chronicle-dialects` as normal dependencies; drop the dev-dependency on `chronicle-dialects`. The existing `tests/invariants.rs` keeps working.

- [ ] **Step 6: Check there is no cycle left.** `cargo tree --locked -p chronicle-dialects -e normal,dev | grep -E '^.*chronicle v'` prints nothing; same for `-p chronicle-catalog` and `-p chronicle-binder`.

- [ ] **Step 7: Docs.** decisions.md: a new bullet under the 12 December M7-01 entry: "**Built-in dialects are written against `chronicle-authoring`**, the dialect-writing API; `chronicle` is the top crate and re-exports it with the AST, catalog, binder and dialects. This replaces 'written against the `chronicle` facade only' (M6-01): the facade could not sit both below the dialects and on top of everything. A user's dialect file still writes `use chronicle::...`." design.md: update the sentence at "`chronicle-dialects` depends on the facade".

- [ ] **Step 8: Verify** (Global Constraints) and list changed files.

---

### Task 2: `added_constructs` replaces `node_kind`

**Files:**

- Modify: `rust/crates/chronicle-parser/src/lib.rs` (remove `pub fn node_kind`), a new `rust/crates/chronicle-parser/src/constructs.rs`, `rust/crates/chronicle-parser/src/tests.rs` (or the module's own tests)
- Modify: `rust/crates/chronicle-ast/src/lib.rs` (`DialectForm` moves to the parser; re-export it), `rust/crates/chronicle-ast/src/lower.rs` (`DialectNodes` uses `added_constructs`)
- Modify: `rust/crates/chronicle-authoring/src/lib.rs` (re-export `AddedConstruct`, `DialectForm`, `added_constructs`)
- Modify docs: `.scratch/chronicle-m06-dialects/issues/03-syntax-hook-tracer.md` and `04-port-rules-delete-interpreter.md` (replace the `node_kind`/`SCAFFOLD(M6-03)` text: hooks add their lowering to the `added_constructs` list)

**Interfaces:**

- Produces, in `chronicle_parser`:

```rust
/// What a dialect adds to the standard grammar.
pub enum DialectForm { Clause, TableSource, Statement, Join, Expression }   // moved from chronicle-ast, same docs

/// One construct a dialect adds: its declared name, what kind of thing it is, and the node kind
/// it produces.
pub struct AddedConstruct { pub name: String, pub form: DialectForm, pub kind: SyntaxKind }

/// Every construct `dialect` adds, in declaration order: select clauses, table sources,
/// statement forms, join forms, expression forms. A construct whose kind the standard dialect
/// also produces, whose kind is `Error`, or whose name is empty is left out.
pub fn added_constructs(dialect: &Dialect) -> Vec<AddedConstruct>;
```

- `chronicle_ast::DialectForm` stays importable (`pub use chronicle_parser::DialectForm;`).

- [ ] **Step 1: Write the failing tests** in the parser:
  - `added_constructs(&Dialect::standard())` is empty.
  - The parser's own small test dialect with a `QUALIFY` select clause and an `@stage` table source gives exactly `[("qualify", Clause), ("stage_reference", TableSource)]` (compare `name` and `form`), and each `kind` is the kind of the node that `parse` produces for that construct (parse `SELECT a FROM @stage QUALIFY a > 1` and find a node of each kind).
- [ ] **Step 2: Run, see them fail** (function missing).
- [ ] **Step 3: Implement** `added_constructs` by moving the logic of `DialectNodes::of` (`chronicle-ast/src/lower.rs`) into the parser; delete `pub fn node_kind` and its `SCAFFOLD(M6-03)` comment from `chronicle-parser/src/lib.rs` (the internal `grammar::node_kind` stays private). `DialectNodes::of` keeps the dialect's name and becomes a thin wrapper over `added_constructs`.
- [ ] **Step 4: Run all tests; the existing dialect-syntax lowering tests in `chronicle-ast` pass unchanged.**
- [ ] **Step 5: Update the two M6 tickets' text; verify (Global Constraints); list changed files.**

---

### Task 3: Quoting is a dialect rule; the AST records it

**Files:**

- Modify: `rust/crates/chronicle-lexer/src/lib.rs` (`unquote_identifier`), `rust/crates/chronicle-dialect/src/dialect.rs` (+ `lib.rs` exports), `rust/crates/chronicle-ast/src/{lib.rs,lower.rs}`, `rust/crates/chronicle-catalog/src/key.rs`, `rust/crates/chronicle-binder/src/{bind.rs,error.rs,suggest.rs,tests.rs}`, `rust/crates/chronicle-authoring/src/lib.rs` (re-exports), CLI tests whose expected output changes
- Test: the crates' existing test modules

**Interfaces:**

- `chronicle_lexer`:

```rust
/// A quoted identifier's quote and its text with the quotes removed and escapes undone.
pub struct QuotedIdentifier<'a> { pub quote: IdentifierQuote, pub value: Cow<'a, str> }
pub fn unquote_identifier(text: &str) -> Option<QuotedIdentifier<'_>>;
```

- `chronicle_dialect`:

```rust
/// How a dialect reads text inside one identifier quote.
pub enum QuotedName {
    /// The quoted text is one name part, dots included (`"a.b"` in PostgreSQL).
    OnePart,
    /// The quoted text is a dotted path of name parts (`` `my-project.test.table` `` in BigQuery).
    Path,
}
impl DialectBuilder { pub fn quoted_path(self, quote: IdentifierQuote) -> Self; }
impl Dialect { pub fn quoted_name(&self, quote: IdentifierQuote) -> QuotedName; }  // OnePart unless declared
```

`build()` fails with a new `DialectError` variant when `quoted_path` names a quote the dialect does not declare as an identifier quote (name the variant after the problem, e.g. `QuotedPathForUndeclaredQuote { quote }`). Every built-in dialect stays `OnePart`.

- `chronicle_ast`:

```rust
/// How a name part was written.
pub enum Quote { Unquoted, Delimited(IdentifierQuote) }
pub struct Ident { pub value: String, pub quote: Quote, pub loc: Loc }        // replaces `quoted: bool`
pub struct ObjectName { pub parts: Vec<Ident>, pub written: String, pub loc: Loc }
```

`written` is the name's tokens in source order with whitespace and comments left out (`` `my-project`.analytics.orders ``). When a dialect reads a quote as `Path`, the token's unquoted value is split on `.` into several parts, each with that `Quote` and the whole token's `loc`; an empty segment is kept as a part with an empty value (it matches no table).

- Catalog: `ObjectKey::relation` folds `Quote::Unquoted` parts and keeps `Quote::Delimited(_)` parts as they are (same behaviour as `quoted: false/true` today).
- Binder: `BindError::name()` returns `ObjectName::written` (delete `written_name`). The "was read as" note and suggestions write each key part with the dialect's quoting: unquoted when it is a plain identifier that folds to itself and is not reserved, otherwise quoted with the dialect's first identifier quote whose `quoted_name` is `OnePart` (suggestions keep their round-trip check).

- [ ] **Step 1: Write the failing tests:**
  - lexer: `unquote_identifier("[a]]b]")` is `Some` with `quote == Bracket`, `value == "a]b"`; `unquote_identifier("\"a\"\"b\"")` has `quote == DoubleQuote`, `value == "a\"b"`.
  - dialect: a builder dialect with backtick quotes and `.quoted_path(IdentifierQuote::Backtick)` gives `quoted_name(Backtick) == Path`; `Dialect::standard().quoted_name(DoubleQuote) == OnePart`; `quoted_path(Bracket)` on a dialect without bracket quotes fails to build with the new error.
  - ast: with that backtick-path dialect (3 name parts), `SELECT * FROM `` `my-project.analytics.orders` ``, `` `my-project`.analytics.orders `` and `` `my-project`.`analytics`.orders `` lower to names with equal part values `["my-project", "analytics", "orders"]`, and each `written` is the source text of the name; `SELECT * FROM "a.b"` (standard) lowers to one part `a.b` with `Quote::Delimited(DoubleQuote)`.
  - catalog: the three BigQuery-style spellings above give one `ObjectKey`.
  - binder/CLI: `--dialect sqlite --project 'CREATE TABLE [my tab] (x int); SELECT * FROM [my tabl]'` reports `no table named `[my tabl]``; `SELECT * FROM "a""b"` reports `no table named `"a""b"``; the sqlite "was read as" note for `"a""b"` reads `` `"a""b"` was read as `MAIN."a""b"` ``.
- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement** in the order lexer → dialect → ast → catalog → binder; lowering reads the dialect from `parse.dialect()`.
- [ ] **Step 4: Run all tests; update expected CLI output only where the message now shows the name as written.**
- [ ] **Step 5: Verify; list changed files.**

---

### Task 4: Stray text is kept; bracketed parts report their whole span

**Files:**

- Modify: `rust/crates/chronicle-ast/src/lower.rs` (+ its tests)

**Interfaces:**

- Consumes: `lower(parse: &Parse, file: FileId) -> Vec<Statement>` (unchanged signature).

- [ ] **Step 1: Write the failing tests** (standard dialect):
  - `SELECT 1; ) SELECT 2` lowers to `[Query, Error, Query]`; the `Error`'s span covers exactly `)`.
  - `) SELECT 1` lowers to `[Error, Query]`; `SELECT 1; )` lowers to `[Query, Error]`; `SELECT 1; ) ) SELECT 2` keeps the stray text (one `Error` covering `) )`, or two, whichever matches how the parser groups it; assert the stray text is covered and both queries lower).
  - `(SELECT a FROM t UNION SELECT a FROM u)` as a query and as a CTAS body: the `NotChecked` part with `SetOperation` has a span covering the whole text from `(` to `)`; with two layers of brackets, the outer ones.
  - `(WITH c AS (SELECT 1) SELECT * FROM c)`: `WithClause`, span from the outer `(` to `)`.
- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement.** Walk the root's children in order; every child that is not a statement and not whitespace, a comment or `;` becomes `Statement::Error(loc)` covering it (merge adjacent such children into one). The parse-error attribution rule is unchanged. In `lower_query`, a bracketed body whose inner part is not checked returns that part with the outer `loc`.
- [ ] **Step 4: Run all tests.**
- [ ] **Step 5: Verify; list changed files.**

---

### Task 5: `ForeignId` and catalog listing

**Files:**

- Modify: `rust/crates/chronicle-binder/src/{model.rs,lib.rs,tests.rs}`, `rust/crates/chronicle-catalog/src/{memory.rs,lib.rs}` (+ tests)

**Interfaces:**

- Binder:

```rust
/// A `RelationId` passed to a `Model` other than the one that made it.
pub struct ForeignId { /* private: the id */ }   // Clone, PartialEq, Eq, Debug, Display, Error
impl Model { pub fn key(&self, id: RelationId) -> Result<&ObjectKey, ForeignId>; }
```

Display: "relation id from another model". `ForeignId::id(&self) -> RelationId`.

- Catalog:

```rust
/// What a catalog can say about every relation it holds.
pub enum Listing<'a> {
    /// Every stored relation, in key order, each definition once.
    All(Vec<&'a RelationInfo>),
    /// The catalog looks relations up on demand and does not list them.
    NotListed,
}
pub trait Catalog { /* existing */ fn relations(&self) -> Listing<'_>; }   // required, no default
```

`InMemoryCatalog::relations` returns `All`: every `RelationInfo`, keys in order, a key's definitions in the order they were applied.

- [ ] **Step 1: Write the failing tests:**
  - `first.key(id_from_first)` is `Ok(key)`; `second.key(id_from_first)` is `Err(e)` with `e.id() == id_from_first` and `e.to_string() == "relation id from another model"`.
  - An `InMemoryCatalog` built from `CREATE TABLE b.y (x int); CREATE TABLE a.z (x int); CREATE TABLE a.z (x int);` lists `All` with keys `[a.z, a.z, b.y]` in that order.
  - A test-only catalog in the binder tests returning `NotListed` compiles and binds (unknown tables still reported).
- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement**; update every caller of `Model::key`.
- [ ] **Step 4: Run all tests.**
- [ ] **Step 5: Verify; list changed files.**

---

### Task 6: Same-named tables, the full summary, docs

**Files:**

- Modify: `rust/crates/chronicle-binder/src/{bind.rs,error.rs,suggest.rs,tests.rs}`, `rust/crates/chronicle-cli/src/lib.rs`, `rust/crates/chronicle-cli/tests/project_command.rs`
- Modify docs: `rust/crates/chronicle/decisions.md` (bullets under the 12 December M7-01 entry for decisions 1, 3, 5–10 of this plan), `rust/crates/chronicle/README.md` (example output, if shown)

**Interfaces:**

- Consumes: `Catalog::relations() -> Listing` (Task 5); the name-writing function in `suggest.rs` (Task 3).
- Produces: `BindError::same_name(&self) -> SameName` where

```rust
/// Other tables with the written table's name, for an unknown table.
pub enum SameName {
    /// The catalog lists its tables; these have the same name (may be empty), each written as
    /// a suggestion would be, in key order, one per key.
    Listed(Vec<String>),
    /// The catalog does not list its tables, so none were looked for.
    NotListed,
}
```

(`TooManyNameParts` errors return `SameName::Listed(vec![])`.) Same name means the key's `name` level is equal, whatever its schema and catalog.

Diagnostic notes, exact text (`orders` is the reference's last part as written):

- two or more: "a table named `orders` is defined in 2 places: `marts.orders`, `raw.orders`. Tables that share a name across schemas are easy to confuse; give them distinct names or always write them fully qualified."
- exactly one: "a table named `orders` exists as `marts.orders`."
- `NotListed`: "the catalog does not list its tables, so other tables named `orders` were not looked for."
- none listed: no note.
- a candidate (a suggestion, or a same-named table) whose name no spelling in this dialect reads back as (for example a stored table named `a.b` when every identifier quote of the dialect is a dotted-path quote): never dropped silently. Note, exact text: "a similar table `a.b` exists, but its name cannot be written in this dialect." (the name shown as stored, parts joined with `.`). User decision, 12 December. Test: a backtick-path test dialect, a stored relation whose name part contains `.` (build the catalog directly), and a reference close to it.

Summary, always every count: `checked 1 file(s): {errors} error(s), {parts} part(s) not checked` (so `0 error(s), 0 part(s) not checked` when clean).

- [ ] **Step 1: Write the failing tests:**
  - binder: catalog `staging.order_`, `marts.orders`, `raw.orders`; reference `staging.orders` → suggestion `staging.order_` (unchanged) and `same_name() == Listed(["marts.orders", "raw.orders"])`.
  - binder: `marts.orders` defined twice → listed once.
  - CLI (`project_command.rs`): the two-places note text above, verbatim; a clean project prints `checked 1 file(s): 0 error(s), 0 part(s) not checked`; existing summary expectations updated to the full form.
- [ ] **Step 2: Run, see them fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run all tests.**
- [ ] **Step 5: Docs; verify; list changed files.**
