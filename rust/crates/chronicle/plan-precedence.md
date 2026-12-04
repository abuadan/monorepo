# Chronicle Plan: Keywords & Precedence

> Updated 4 December 2026. Phase 1 (keywords) is implemented as **W4**. Phase 2.3 (expressions) is implemented (W6 / W9a-B step 5, and W7 slice 2): the precedence table below now lives in the dialect's **operator table** (`chronicle-dialect/src/operators.rs`), not in the parser, so a dialect adds a level or an operator without touching `grammar/expr.rs`. Phase 2.2: clause order is enforced by the dialect's ordered clause slots (done for dialect clauses and `FROM`; the core `WHERE`/`GROUP BY`/`HAVING`/`ORDER BY`/`LIMIT` clauses are now declared by the standard dialect too; `WINDOW` is not parsed yet); set-operator precedence is done (see 2.2). This file remains the reference for *why* the levels are ordered as they are.

## Guiding Principles

- **Table-driven & exhaustive `match`**: Prefer `const` lookup tables, `match` expressions, and `Option`/`Result` combinators over `if`/`else` ladders.
- **Small, functional units**: Keep functions single-purpose with shallow nesting and early returns (`let ... else`, `?`).
- **Google Rust style**: Zero `unsafe`, `///` doc comments on public items, `clippy`-clean (`-D warnings`).

---

## Phase 1: Keyword Identification (`data/keywords.txt`)

**Goal:** Unify lexical keyword lookup and grammar-position identifier rules without duplicating keyword lists in `grammar.rs`.

1. **Classify keyword reservedness**
   - In `chronicle-parser`, distinguish `KeywordClass::Reserved` (cannot be unquoted identifiers, e.g. `SELECT`, `FROM`, `WITH`, `UNION`, `WHERE`) from `KeywordClass::Contextual` (valid as unquoted identifiers outside their specific clause, e.g. `DATE`, `USER`, `VALUE`, `COUNT`, `RECURSIVE`, `QUALIFY`).
   - Generate `Keyword::class(self) -> KeywordClass` and `Keyword::is_reserved(self) -> bool` from `build.rs` into `keywords.rs`.
2. **Remove duplicate list in `grammar.rs`**
   - Replace the hardcoded `is_clause_reserved` array in `grammar.rs` with `Keyword::from_word` + `Dialect` lookup.
   - Allow `Dialect` to specify dialect-level reserved vs. contextual keywords (e.g. `QUALIFY` as contextual in `SNOWFLAKE_POC`).
3. **Tests**
   - Verify reserved keywords fail as unquoted names, contextual keywords succeed as both names and clause keywords, and quoted identifiers (`"SELECT"`, `` `FROM` ``, `[WHERE]`) always count as names.

---

## Phase 2: Precedence ("What Comes Before What, What Comes After What")

### 2.1 Lexical Precedence (`chronicle-lexer`)
- Enforce and test longest-match and opener priority in `scanner.rs`:
  1. Comments (`--`, `/*`) before `-` and `/`.
  2. Multi-character operators (`<=`, `<>`, `>=`, `!=`, `||`, `::`) before single-character operators.
  3. Numbers with exponents (`1.5e-3`) before `.`, `-`, or `+` operators.

### 2.2 Query & Clause Precedence (`grammar/query.rs`, `grammar/select.rs`, `grammar/engine.rs`)
- **Set operators (done).** `INTERSECT` binds tighter than `UNION` and `EXCEPT`, each level is left-associative, and parentheses override; a small binding-power table in `grammar/query.rs` drives it and the tree is `SetOperation { left, operator, right }`.
- **Clause order (done, including the core clauses).** The ordered clause slots in the dialect spec (`from`, `where`, `group_by`, `having`, `window`, `order_by`, `limit`, with dialect clauses such as `QUALIFY` placed relative to them) reject a repeated clause (`DuplicateClause`) and an out-of-order one (`ClauseOutOfOrder`). All seven core slots carry dispatch keys; all but `from` (core code) and `window` (not parsed yet) carry a rule.

### 2.3 Expression Precedence (`grammar/expr.rs`, table in `chronicle-dialect/src/operators.rs`)

A Pratt parser reads binding powers from the dialect's `OperatorTable`; no operator, word or number is in the parser. Levels, **loosest first** (as `standard_levels()` declares them):

| Level | Assoc | Operators |
|---|---|---|
| `or` | left | `OR` |
| `and` | left | `AND` |
| `not` | right | prefix `NOT` |
| `is` | left | postfix `IS [NOT] NULL`, `IS [NOT] TRUE/FALSE/UNKNOWN`; infix `IS [NOT] DISTINCT FROM` |
| `comparison` | non-associative | `=` `<>` `!=` `<` `<=` `>` `>=` |
| `predicate` | non-associative | `[NOT] IN`, `[NOT] SIMILAR TO`, `[NOT] LIKE [ESCAPE ...]`, `[NOT] BETWEEN ... AND ...` (three operands) |
| `additive` | left | `+` `-` `\|\|` |
| `multiplicative` | left | `*` `/` `%` |
| `unary` | right | prefix `+` `-` |
| `cast` | left | infix `::` (right operand is a data type) |

Atoms: literals, names and qualified names (`ColumnRef`), function calls (`CallExpr`), `( expr )`, rows `( expr, expr )`, `( query )`.

Differences from the first version of this plan, and why:
- **`NOT` is its own level, looser than comparison**, so `NOT a = b` is `NOT (a = b)`. The first plan listed it as a tight unary operator, which would make it `(NOT a) = b`.
- **`IS` predicates bind looser than comparison** and **`IN`/`LIKE`/`BETWEEN` tighter than comparison but looser than arithmetic**, following common SQL practice (`a = b IS NULL` is `(a = b) IS NULL`; `a + 1 IN (2)` is `(a + 1) IN (2)`). The first plan put them all on the comparison level.
- **`::` is an infix operator at the tightest level**, not a postfix one, because its right side is a type.
- **Non-associative levels** (`comparison`, `predicate`) make `a < b < c` a `NonAssociativeOperator` error naming both operators.
- **Relative placement.** A dialect adds a level with `TighterThan("additive")` or `LooserThan(..)`, never a number; the table compiles levels to binding powers.
- Tests: grouping assertions in `chronicle-parser/src/tests.rs` (`a OR b AND c = 1 + 2 * 3`, `NOT a = b`, `1 - 2 - 3`, predicate grouping, dialect-added levels).

`IS TRUE/FALSE/UNKNOWN`, `LIKE ... ESCAPE` (optional third operand) and `SIMILAR TO` are table entries; `CAST`, `CASE` and `EXTRACT` are rule-described expression forms (W7 slice 4), chosen by their first words before a name is tried. Not yet: `ANY/ALL (...)`, `INTERVAL` forms, `OVER`.

---

## Verification

- `cargo test --manifest-path rust/Cargo.toml -p chronicle -p chronicle-lexer -p chronicle-parser -p chronicle-syntax -p chronicle-benchmark --offline`
- `cargo clippy --manifest-path rust/Cargo.toml -p chronicle -p chronicle-lexer -p chronicle-parser -p chronicle-syntax -p chronicle-benchmark --offline -- -D warnings`

---

## Decision record, 4 December 2026 (M2.5)

- **Validation stays at dialect build time.** Some invariants (a role fits its place, a word is declared) cannot be compile-time types while a dialect is assembled from runtime values, so `Dialect` must only be obtainable through the validating builder; Rust-authored dialects get typed keys and operator forms so most mistakes are unrepresentable. Generating Rust from a spec at build time (compile-time checks, speed) is an option for built-in dialects, deferred until profiling shows a need.
- **`#[non_exhaustive]` removed from the spec enums.** The engine had wildcard arms for it, so adding a variant was not a compile error. It stays only on the error enums.
- **Corrections to earlier claims:** the parser still holds SQL words in `query.rs` (`WITH`, `RECURSIVE`, `MATERIALIZED`, `DISTINCT`, the set-operator table), fixed in M2.5 step 5; `Primitive::Name` and `QualifiedName` fixed the error position; core behaviour was chosen by comparing names to `"from"` and `"comparison"`; `MAX_DEPTH`, `LOOKAHEAD` and the 300-line module guideline were chosen, not derived; recovery termination rests on a doc comment and a bounded test; clippy and Bazel have never been run.

### Outcomes of M2.5 (4 December 2026)

- **What changed.** Spec enums are exhaustive (`Rule`, `Primitive`, `Role`, `NodeRef`, `Anchor`) and `Role`, `Primitive` and `CoreClause` are each declared once by a `catalog!` list. Names are `Rule::Name(NameSpec)`, so a dialect chooses the position its errors report. Operators are `Position`/`Operand` sum types, so a prefix operator with a third operand cannot be written. Set operators and data types are dialect data. `chronicle-ast` gives a typed view of the tree; `chronicle-types` holds the logical data type.
- **What I scoped down, and why.** Levels are still referenced by name (the placement API a dialect author writes; an opaque id is not needed yet). Rule leaves stay strings: they are checked against the declared words at build time and a newtype with no validating constructor would add nothing. `NODE_KIND_OWNERS` stays a table checked by a test. `SELECT`, `WITH`, `RECURSIVE`, `AS`, `DISTINCT`/`ALL` and `[NOT] MATERIALIZED` stay as the core's structural words; the accurate rule is that the parser holds only structural words and everything a dialect may extend is data. `SyntaxKind` stays an open newtype because nothing matches it exhaustively. `ParserExtension` moves to M3.
- **Step 9 checks.** `Dialect` can only come from `Dialect::builder(..).build()`, `standard()` or `snowflake_poc()`: its field is private, and every builder path is validated. Measured with the release CLI on one long left-associative chain: `SELECT 1 + 1 + ...` takes 0.46 s at 32,000 operators, 0.87 s at 64,000 and 2.41 s at 128,000, so the O(n) insert in `start_at` is not a problem below about 100,000 operators; a chain of `AND y = 2` scales linearly (0.37 s at 4,000, 1.58 s at 16,000). Those timings include printing the tree, so they bound the parser from above. Clippy still cannot run: the installed `clippy` is 0.1.79 against cargo 1.99, and installing a toolchain needs approval. Bazel and `Cargo.lock` regeneration are still undone.
