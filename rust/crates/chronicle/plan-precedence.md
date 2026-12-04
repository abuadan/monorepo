# Chronicle Plan: Keywords & Precedence

> Reviewed 4 December 2026. Phase 1 (keywords) is implemented as work item **W4** in [plan-implementation.md](plan-implementation.md), which adds name-position handling (`NamePosition`, always-`Identifier` name tokens) and replaces `is_clause_reserved`. Phase 2.3 (expressions) is **W6**, which adds the event markers (`precede`) the Pratt loop needs and uses the binding-power table below. Phase 2.2 (set-operator and clause ordering) is folded into **W7** and **W8**. This file remains the source for the precedence tables.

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

### 2.2 Query & Clause Precedence (`grammar/query.rs`, `grammar/select.rs`)
- **Set operators**: Replace the flat loop in `parse_query_expression` with:
  - `parse_query_expression`: `UNION` / `EXCEPT` (left-associative, looser)
  - `parse_query_term`: `INTERSECT` (left-associative, tighter)
  - `parse_query_primary`: `SELECT` or parenthesized `(query)`
- **Clause order**: Enforce standard order (`WITH` -> `SELECT` -> `FROM` -> `WHERE` -> `GROUP BY` -> `HAVING` -> `QUALIFY` -> `ORDER BY` -> `LIMIT`) via ordered clause steps, rejecting out-of-order clauses.

### 2.3 Expression Precedence (`grammar/expr.rs`)
- Implement a Pratt parser with a pure `infix_binding_power(op) -> Option<(u8, u8)>` `match` table (tightest to loosest):
  1. **Atoms**: literals, identifiers, qualified names (`a.b`), function calls (`f(x)`), `(expr)`, `(SELECT ...)`
  2. **Postfix**: `::` (type cast)
  3. **Unary prefix**: `+`, `-`, `NOT`
  4. **Multiplicative**: `*`, `/`, `%`
  5. **Additive / Concatenation**: `+`, `-`, `||`
  6. **Comparison**: `=`, `<>`, `!=`, `<`, `<=`, `>`, `>=`, `IS [NOT] NULL`, `[NOT] IN`, `[NOT] LIKE`, `[NOT] BETWEEN`
  7. **Logical `AND`**
  8. **Logical `OR`**
- Add Rowan CST snapshot tests verifying precedence and associativity (e.g. `a OR b AND c = 1 + 2 * 3`).

---

## Verification

- `cargo test --manifest-path rust/Cargo.toml -p chronicle -p chronicle-lexer -p chronicle-parser -p chronicle-syntax -p chronicle-benchmark --offline`
- `cargo clippy --manifest-path rust/Cargo.toml -p chronicle -p chronicle-lexer -p chronicle-parser -p chronicle-syntax -p chronicle-benchmark --offline -- -D warnings`
