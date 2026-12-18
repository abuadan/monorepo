# Q2 research: corroborating the 12 unverified Snowflake cells

Follow-up to `research-q2-sql-clause-5.md` §6 Q-3. Same item IDs, same marks (**A** Agrees, **L** Lacks, **L!** Lacks with split risk, **C** Contradicts, **?** unverified). Written 18 December 2026 without a Snowflake account. No code was changed.

**Verdicts.** **Verified**: first-party code, or Snowflake's docs, states or shows it. **Corroborated**: two or more independent re-implementations agree, none disagrees, and the docs don't contradict them. **Unresolved**: the sources disagree or there isn't enough evidence. When a tool simply has no special handling (generic code shared by all its dialects), that is recorded as **silence**, not as evidence.

---

## 1. Sources

| Key | What | Version / commit | URL | Tier |
|---|---|---|---|---|
| SF-PYCONN | `snowflake-connector-python`, `split_statements` in `src/snowflake/connector/util_text.py` (client-side statement splitter) | `15c4502836897d59c3afbbeae0cd8053dfbc4bfc` | https://github.com/snowflakedb/snowflake-connector-python/blob/15c4502836897d59c3afbbeae0cd8053dfbc4bfc/src/snowflake/connector/util_text.py | 1 (first-party, client) |
| SF-SNOWPARK | `snowpark-python`: `_split_uuid_comments` (`_internal/utils.py`) and `_clause_tokens` (`_internal/debug_utils.py`), two internal SQL scanners | `04d34535c20438ddfd5c4307f11931f4589f9a2a` (18 Dec 2026) | https://github.com/snowflakedb/snowpark-python/tree/04d34535c20438ddfd5c4307f11931f4589f9a2a | 1 (first-party, client) |
| SF-VSC | Snowflake VS Code extension `snowflake.snowflake-vsc` 1.45.0 (VSIX from the Marketplace): `syntaxes/snowflake-sql.tmLanguage.json` (TextMate highlighting) and a compiled tree-sitter grammar `tree_sitter_sfsql` (`c4c23fdc08e70fa1ec08.wasm`, used by `languageServer.js`) | 1.45.0, files dated 2026-12-08 | https://marketplace.visualstudio.com/items?itemName=snowflake.snowflake-vsc | 1 (first-party, IDE) |
| SF-JDBC / SF-GO / SF-NODE / SF-SQLA | `snowflake-jdbc`, `gosnowflake`, `snowflake-connector-nodejs`, `snowflake-sqlalchemy`: searched for comment, quote and number scanning. **They have none relevant**: they send SQL to the server unlexed. | jdbc `3598e7f0a9e1`, go `bfb9560a6255`, node `58e3e9a4752e`, sqla `28f731f03ceb` | github.com/snowflakedb/… | 1 (no evidence) |
| SF-ARITH | Snowflake docs, "Arithmetic operators" (examples with `.001`, `.1`) | current | https://docs.snowflake.com/en/sql-reference/operators-arithmetic | 2 |
| SF-BINEX | Snowflake docs, "Using binary data" (examples with `X'..'`, `x'..'`) | current | https://docs.snowflake.com/en/sql-reference/binary-examples | 2 |
| SF-NUM | Snowflake docs, "Numeric data types": constants `[+-][digits][.digits][e[+-]digits]` | current | https://docs.snowflake.com/en/sql-reference/data-types-numeric | 2 |
| SF-TEXT | Snowflake docs, "String & binary data types": string constants and escapes | current | https://docs.snowflake.com/en/sql-reference/data-types-text | 2 |
| SF-SC | Snowflake docs (SnowConvert), "Ambiguous comments validation" | current | https://docs.snowflake.com/en/migrations/snowconvert-docs/general/getting-started/running-snowconvert/validation/ambiguous-comments-validations | 2 (Snowflake-authored, migration tooling) |
| SQLGLOT | SQLGlot: `sqlglot/dialects/snowflake.py`, `sqlglot/tokenizer_core.py`, `sqlglot/tokens.py`, `tests/dialects/test_snowflake.py`; commit `a1db5bda` and issue #3950 | `bf2bf346113d2e0d92815e3bf596e5e9626578f0` | https://github.com/tobymao/sqlglot/tree/bf2bf346113d2e0d92815e3bf596e5e9626578f0 | 3 |
| SQLPRS | sqlparser-rs (apache/datafusion-sqlparser-rs): `src/dialect/snowflake.rs`, `src/dialect/mod.rs`, `src/tokenizer.rs`, `tests/sqlparser_snowflake.rs` | `300fd4574b719b9e097d688ed236a29c7bd7b5d0` | https://github.com/apache/datafusion-sqlparser-rs/tree/300fd4574b719b9e097d688ed236a29c7bd7b5d0 | 3 |
| SQLFLUFF | SQLFluff: `dialect_snowflake.py` lexer patches over `dialect_ansi.py` matchers; `test/fixtures/dialects/snowflake/` (600 files) | `fc5a01514ef58fc33b00d8abe23dcdcd40202c69` | https://github.com/sqlfluff/sqlfluff/tree/fc5a01514ef58fc33b00d8abe23dcdcd40202c69 | 3 |
| ANTLR-SF | ANTLR grammars-v4 `sql/snowflake/SnowflakeLexer.g4`, a community grammar. Its commented-out T-SQL tokens (`HIERARCHYID`, `IGNORE_NONCLUSTERED_COLUMNSTORE_INDEX`) show it was derived from the T-SQL grammar. | `11fff9da9e60f795cad73a4b0fc607d5c24ae4ac` | https://github.com/antlr/grammars-v4/blob/11fff9da9e60f795cad73a4b0fc607d5c24ae4ac/sql/snowflake/SnowflakeLexer.g4 | 3 |

Not found or not useful: a Snowflake comments reference page (none exists); SQLFluff and sqlparser-rs issues for these items (searched: nested comment, hex, `0x`, national, underscore, `1abc`, non-breaking space, adjacent strings; no Snowflake-specific hits); Apache Calcite's `SnowflakeSqlDialect` (unparse only, no lexer); DuckDB (no Snowflake mode).

**How the re-implementations handle the items in general.** SQLGlot, sqlparser-rs and SQLFluff are permissive multi-dialect tools. Most of their number and prefix handling is **shared across dialects**, so for most items they are silence. A setting counts as evidence only when it is **set explicitly for Snowflake**.

---

## 2. Items

### P1: Unicode whitespace (NBSP, U+3000) is whitespace

| Source | Finding | Weight |
|---|---|---|
| SF-PYCONN | Splitter treats only `" "` and `"\t"` as separators ([util_text.py#L214](https://github.com/snowflakedb/snowflake-connector-python/blob/15c4502836897d59c3afbbeae0cd8053dfbc4bfc/src/snowflake/connector/util_text.py#L214)). It is a splitter, so this says nothing about the server. | none |
| SF-VSC tmLanguage | No whitespace rule. | none |
| SQLGLOT | Uses Python `str.isspace()` for every dialect ([tokenizer_core.py#L951](https://github.com/tobymao/sqlglot/blob/bf2bf346113d2e0d92815e3bf596e5e9626578f0/sqlglot/tokenizer_core.py#L951)), so it treats NBSP as a space. Generic. | silence |
| SQLPRS | `ch if ch.is_whitespace()` for all dialects ([tokenizer.rs#L2130](https://github.com/apache/datafusion-sqlparser-rs/blob/300fd4574b719b9e097d688ed236a29c7bd7b5d0/src/tokenizer.rs#L2130)). Generic. | silence |
| SQLFLUFF | ANSI `whitespace` is `[^\S\r\n]+`, Python Unicode `\s` ([dialect_ansi.py#L99](https://github.com/sqlfluff/sqlfluff/blob/fc5a01514ef58fc33b00d8abe23dcdcd40202c69/src/sqlfluff/dialects/dialect_ansi.py#L99)). Generic. | silence |
| ANTLR-SF | `SPACE: [ \t\r\n]+`, ASCII only ([L1216](https://github.com/antlr/grammars-v4/blob/11fff9da9e60f795cad73a4b0fc607d5c24ae4ac/sql/snowflake/SnowflakeLexer.g4#L1216)), so NBSP is an error. | weak, disagrees |
| Web | Third-party troubleshooting blogs blame "invisible characters" for Snowflake "unexpected" errors, but none shows a NBSP case. | none |

**Verdict: Unresolved.** No first-party or doc evidence, and the generic tools disagree with ANTLR-SF. SF-ID limits unquoted identifiers to ASCII, so NBSP can't be an identifier character. It is either whitespace (**A**) or an illegal character (**C**, with an error rather than a re-split).

### P4: Bracketed comments nest

| Source | Finding | Weight |
|---|---|---|
| SF-SC (docs) | "In Snowflake, if you encounter the /*/ sequence in your code, it typically ends a block comment." … "the comment behaves differently in Teradata and SQL Server than in Oracle and Snowflake." SQL Server nests and Oracle doesn't, so Snowflake doesn't. | **strong, but hedged ("typically")** |
| SF-PYCONN | Inside a comment, the first `*/` ends it. There is no depth counter ([util_text.py#L169-L176](https://github.com/snowflakedb/snowflake-connector-python/blob/15c4502836897d59c3afbbeae0cd8053dfbc4bfc/src/snowflake/connector/util_text.py#L169-L176), [L230-L237](https://github.com/snowflakedb/snowflake-connector-python/blob/15c4502836897d59c3afbbeae0cd8053dfbc4bfc/src/snowflake/connector/util_text.py#L230-L237)). | first-party: no nesting |
| SF-VSC tmLanguage | `comment.block.snowsql` `begin: "/\\*"`, `end: "\\*/"`, with no inner patterns, so it doesn't nest. | first-party (highlighter): no nesting |
| SF-SNOWPARK | **Disagrees with itself.** `_split_uuid_comments` counts depth (`depth += 1 if block.group() == "/*" else -1`, [utils.py#L2171-L2181](https://github.com/snowflakedb/snowpark-python/blob/04d34535c20438ddfd5c4307f11931f4589f9a2a/src/snowflake/snowpark/_internal/utils.py#L2171-L2181)), but `_clause_tokens` uses non-nesting `/\*.*?\*/` and raises `"Nested SQL comment"` ([debug_utils.py#L626-L653](https://github.com/snowflakedb/snowpark-python/blob/04d34535c20438ddfd5c4307f11931f4589f9a2a/src/snowflake/snowpark/_internal/debug_utils.py#L626-L653)). Both are defensive helpers for finding markers; neither states server behaviour. | first-party, mixed |
| SQLGLOT | `NESTED_COMMENTS = False` is set **explicitly** for Snowflake ([snowflake.py#L146](https://github.com/tobymao/sqlglot/blob/bf2bf346113d2e0d92815e3bf596e5e9626578f0/sqlglot/dialects/snowflake.py#L146)); the base default is `True`. Test `validate_identity("1 /* /* */", "1 /* / * */")` ([test_snowflake.py#L1009](https://github.com/tobymao/sqlglot/blob/bf2bf346113d2e0d92815e3bf596e5e9626578f0/tests/dialects/test_snowflake.py#L1009)). Added in commit `a1db5bda` "fix: oracle/snowflake comments closes #3950" (2024-08-21). Issue [#3950](https://github.com/tobymao/sqlglot/issues/3950) quotes real **Oracle** output only; Snowflake was included by the maintainer. | explicit, no real SF output |
| SQLPRS | `supports_nested_comments` defaults to `false`; Snowflake doesn't override it ([mod.rs#L1544-L1548](https://github.com/apache/datafusion-sqlparser-rs/blob/300fd4574b719b9e097d688ed236a29c7bd7b5d0/src/dialect/mod.rs#L1544-L1548)). | silence |
| SQLFLUFF | Snowflake inherits ANSI `block_comment` `\/\*([^\*]\|\*(?!\/))*\*\/`, which doesn't nest ([dialect_ansi.py#L106-L108](https://github.com/sqlfluff/sqlfluff/blob/fc5a01514ef58fc33b00d8abe23dcdcd40202c69/src/sqlfluff/dialects/dialect_ansi.py#L106-L108)). | silence |
| ANTLR-SF | `SQL_COMMENT: '/*' (SQL_COMMENT \| .)*? '*/'`, which **nests** ([L1218](https://github.com/antlr/grammars-v4/blob/11fff9da9e60f795cad73a4b0fc607d5c24ae4ac/sql/snowflake/SnowflakeLexer.g4#L1218)). Probably carried over from the T-SQL grammar it was derived from. | weak, disagrees |

**Verdict: Verified (Snowflake's docs, via SnowConvert), so C.** Snowflake doesn't nest: `/* a /* b */ c */` ends at the first `*/`, which leaves `c */` as code (a syntax error). The connector, the VS Code grammar and SQLGlot's explicit setting all agree. Caveats: the doc says "typically", one Snowpark helper nests, and ANTLR-SF nests, so the confirming query is still given in §4. **Matrix change:** P4 SF `?` becomes **C**. The split doesn't change (P4 was already `ansi` because of SQLite).

### L2: String continuation, `'a'` newline `'b'`

| Source | Finding | Weight |
|---|---|---|
| SF-TEXT | Covers `''` and backslash escapes and `$$`. **Silent** on adjacent literals. | none |
| SQLGLOT | No Snowflake setting. Two adjacent `STRING` tokens: the parser would take the second as an alias. | silence |
| SQLPRS | `supports_string_literal_concatenation` and `…_with_newline` both default `false`; Snowflake doesn't override them (MySQL, Teradata and Redshift do: [mod.rs#L803-L818](https://github.com/apache/datafusion-sqlparser-rs/blob/300fd4574b719b9e097d688ed236a29c7bd7b5d0/src/dialect/mod.rs#L803-L818)). | silence |
| SQLFLUFF / ANTLR-SF | No rule that joins strings. ANTLR-SF `string: STRING` ([SnowflakeParser.g4#L3983](https://github.com/antlr/grammars-v4/blob/11fff9da9e60f795cad73a4b0fc607d5c24ae4ac/sql/snowflake/SnowflakeParser.g4#L3983)). | silence |

**Verdict: Unresolved.** No tool joins the strings, but none cites Snowflake behaviour.

### L3: Introducer `_charset'..'`

No first-party code, no doc and no tool mentions introducers for Snowflake. SF-ID allows a leading `_` in identifiers, so `_utf8` is a valid identifier. Every tool lexes `_utf8'x'` as identifier then string: SQLGlot (no introducer support), sqlparser-rs (`tokenize_word`), SQLFluff, ANTLR-SF `ID` then `STRING`. That is generic behaviour, so it is silence.

**Verdict: Unresolved.** The likely reading is **L** or **L!**; which one depends on whether Snowflake accepts a string literal as a column alias (`SELECT 1 'a'`).

### L4: National `N'..'`

| Source | Finding | Weight |
|---|---|---|
| SF-TEXT | No `N'..'`. It names NCHAR only as a type synonym "for syntax compatibility when porting DDL". | none |
| SF-VSC tree-sitter | String scanners are `_ext_single_quote_string_literal`, `_ext_double_quote_string_literal`, `_ext_dollar_string_literal` and `_ext_backtick_string_literal`; no national-string symbol name was seen. The grammar was **not run** (see §4 note). | inconclusive |
| SQLGLOT | Adds `n'`/`N'` national-string prefixes to **every** dialect ([tokens.py#L93-L98](https://github.com/tobymao/sqlglot/blob/bf2bf346113d2e0d92815e3bf596e5e9626578f0/sqlglot/tokens.py#L93-L98)). | silence |
| SQLPRS | `supports_national_string_literal` defaults to `true`; Snowflake doesn't override it ([tokenizer.rs#L1376-L1385](https://github.com/apache/datafusion-sqlparser-rs/blob/300fd4574b719b9e097d688ed236a29c7bd7b5d0/src/tokenizer.rs#L1376-L1385)). | silence |
| ANTLR-SF | No `N'` token, so `N` is an `ID` and then `STRING` comes next. | weak, disagrees |

**Verdict: Unresolved.**

### L6: Binary `X'..'`

| Source | Finding | Weight |
|---|---|---|
| SF-BINEX (docs) | `SELECT TO_CHAR(X'41424320E29D84', 'utf-8');` returns `ABC ❄`. `COALESCE(x'00' \|\| TRY_TO_BINARY(c1, 'hex'), x'01' \|\| …)` returns `BINARY_VALUE` `00AB4F3C421B`. `DECODE(SUBSTR(c1, 1, 1), x'00', 'hex', x'01', …)`. Both cases are shown, and the value is BINARY. | **direct** |
| SQLGLOT | `HEX_STRINGS = [("x'", "'"), ("X'", "'")]` is set explicitly for Snowflake ([snowflake.py#L143](https://github.com/tobymao/sqlglot/blob/bf2bf346113d2e0d92815e3bf596e5e9626578f0/sqlglot/dialects/snowflake.py#L143)). Tests: `SELECT BIT_LENGTH(x'A1B2')` ([L264](https://github.com/tobymao/sqlglot/blob/bf2bf346113d2e0d92815e3bf596e5e9626578f0/tests/dialects/test_snowflake.py#L264)) and `INSERT INTO test VALUES (x'48FAF43B0AFCEF9B63EE3A93EE2AC2')` ([L626](https://github.com/tobymao/sqlglot/blob/bf2bf346113d2e0d92815e3bf596e5e9626578f0/tests/dialects/test_snowflake.py#L626)). | agrees |
| SQLPRS | `X'..'` gives `HexStringLiteral` for all dialects ([tokenizer.rs#L1452-L1466](https://github.com/apache/datafusion-sqlparser-rs/blob/300fd4574b719b9e097d688ed236a29c7bd7b5d0/src/tokenizer.rs#L1452-L1466)). | silence |

**Verdict: Verified (docs), so A,** for the basic form: `X'..'` and `x'..'` with an even number of hex digits give a BINARY value. Still unknown: interior spaces (T024), continuation (T023), and odd digit counts. **Matrix change:** L6 SF `?` becomes **A**. The split doesn't change (L6 stays `ansi` because of PostgreSQL).

### L7: `.5` and `5.` as numbers

| Source | Finding | Weight |
|---|---|---|
| SF-ARITH (docs) | `SELECT 10.001 n1, .001 n2, n1 * n2;` returns `N2 = 0.001`. `SELECT .1 n1, .0000000000001 n2, n1 / n2;` returns `0.1`. **So `.5` is shown directly.** | **direct for `.5`** |
| SF-NUM (docs) | `[+-][digits][.digits][e[+-]digits]`, with examples `15 +1.34 0.2 15e-03 1.234E2 1.234E+2 -1`. It makes the integer digits optional (which fits `.5`) and doesn't show `5.`. | none for `5.` |
| SQLGLOT / SQLPRS / SQLFLUFF | All accept `5.` through generic number scanning ([tokenizer_core.py#L1087-L1093](https://github.com/tobymao/sqlglot/blob/bf2bf346113d2e0d92815e3bf596e5e9626578f0/sqlglot/tokenizer_core.py#L1087-L1093); [tokenizer.rs#L1632-L1636](https://github.com/apache/datafusion-sqlparser-rs/blob/300fd4574b719b9e097d688ed236a29c7bd7b5d0/src/tokenizer.rs#L1632-L1636); ANSI `\d+\.(?![\.\w])` [dialect_ansi.py#L179](https://github.com/sqlfluff/sqlfluff/blob/fc5a01514ef58fc33b00d8abe23dcdcd40202c69/src/sqlfluff/dialects/dialect_ansi.py#L179)). | silence |
| ANTLR-SF | `DEC_DOT_DEC: DEC_DIGIT+ DOT DEC_DIGIT+ \| DEC_DIGIT+ DOT \| DOT DEC_DIGIT+` ([L1298](https://github.com/antlr/grammars-v4/blob/11fff9da9e60f795cad73a4b0fc607d5c24ae4ac/sql/snowflake/SnowflakeLexer.g4#L1298)). | weak, agrees |

**Verdict: split.** **`.5`: Verified (docs), A.** **`5.`: Unresolved**: every tool accepts it, but only through generic code, and SF-NUM's syntax leaves it out.

### L9: `0x1F`

| Source | Finding | Weight |
|---|---|---|
| Docs | SF-NUM doesn't mention it. Binary values are written as `X'..'` (SF-BINEX) or with `TO_BINARY`. | none |
| SQLGLOT | Snowflake has `HEX_STRINGS`, so `0x…` becomes `_scan_hex`, which gives a `HEX_STRING` (BINARY) ([tokenizer_core.py#L1059-L1065](https://github.com/tobymao/sqlglot/blob/bf2bf346113d2e0d92815e3bf596e5e9626578f0/sqlglot/tokenizer_core.py#L1059-L1065), [#L1165-L1173](https://github.com/tobymao/sqlglot/blob/bf2bf346113d2e0d92815e3bf596e5e9626578f0/sqlglot/tokenizer_core.py#L1165-L1173)). This follows mechanically from the `X'..'` setting, with no Snowflake test. | side effect |
| SQLPRS | Gives `0x…` as `HexStringLiteral` for every dialect without `supports_non_decimal_integer_literals` ([tokenizer.rs#L1626-L1631](https://github.com/apache/datafusion-sqlparser-rs/blob/300fd4574b719b9e097d688ed236a29c7bd7b5d0/src/tokenizer.rs#L1626-L1631)). | silence |
| SQLFLUFF | `numeric_literal` needs a word boundary, so `0x1F` falls to `word` `[0-9a-zA-Z_]+` as one word. | silence |
| ANTLR-SF | `DECIMAL` `0`, then `ID` `x1F`, i.e. `0` with alias `x1F`. | weak, disagrees |

**Verdict: Unresolved.** The candidates are NUMBER 31 (**A**), BINARY (**C**), `0 AS x1F` (**C**, a re-split) or an error (**L**).

### L10: `0o17`, `0b101`

No docs mention them. SQLGlot (Snowflake has no `BIT_STRINGS`): `0` followed by an identifier-like character that isn't a numeric-literal suffix, so it backs off to `NUMBER 0` and then `VAR o17`/`b101` ([tokenizer_core.py#L1123-L1137](https://github.com/tobymao/sqlglot/blob/bf2bf346113d2e0d92815e3bf596e5e9626578f0/sqlglot/tokenizer_core.py#L1124-L1137)). That is generic. sqlparser-rs: `Number 0`, then `Word`. Generic. SQLFluff: one `word`. ANTLR-SF: `0`, then `ID`.

**Verdict: Unresolved** (all silence).

### L11: `1_000`

No docs mention it. SQLGlot: `NUMBERS_CAN_BE_UNDERSCORE_SEPARATED = False` is the dialect default ([dialect.py#L868](https://github.com/tobymao/sqlglot/blob/bf2bf346113d2e0d92815e3bf596e5e9626578f0/sqlglot/dialects/dialect.py#L868)); Snowflake doesn't override it. sqlparser-rs: `supports_numeric_literal_underscores` defaults to false and Snowflake doesn't override it (ClickHouse, DuckDB, PostgreSQL and SQLite do). Both tools therefore read `1 AS _000`. SQLFluff: one word. ANTLR-SF: `1`, then `ID _000`.

**Verdict: Unresolved** (all silence; a re-split `1 AS _000` is plausible).

### L12: `10K` as one token

No docs mention it, and no tool has a large-object-length token for Snowflake. SQLGlot, sqlparser-rs and ANTLR-SF read `10` then `K`; SQLFluff reads one word.

**Verdict: Unresolved.**

### L13: `1abc`

No docs mention it. SF-ID ("start with a letter or underscore") rules out reading it as an identifier, but it doesn't decide between an error and `1 AS abc`. SQLGlot: `IDENTIFIERS_CAN_START_WITH_DIGIT = False` (default, [dialect.py#L461](https://github.com/tobymao/sqlglot/blob/bf2bf346113d2e0d92815e3bf596e5e9626578f0/sqlglot/dialects/dialect.py#L461)), so `1` then `abc`. sqlparser-rs: `supports_numeric_prefix` is false, so `Number 1` then `Word abc`. ANTLR-SF: `1` then `ID`. SQLFluff: one word.

**Verdict: Unresolved.** The tools lean towards `1 AS abc`, but only through generic code.

---

## 3. Summary

| Item | Verdict | Reading (matrix mark) | Strongest source |
|---|---|---|---|
| P1 Unicode whitespace | Unresolved | A (whitespace) or C (illegal character); never an identifier character (SF-ID) | none (ANTLR-SF vs generic tools) |
| P4 nested `/* */` | **Verified** (doc, hedged) | **C**: doesn't nest; the first `*/` closes | SF-SC doc + SF-PYCONN + SQLGlot explicit `NESTED_COMMENTS = False` |
| L2 `'a'`⏎`'b'` | Unresolved | probably C or L (not joined) | no evidence |
| L3 `_utf8'x'` | Unresolved | L or L! (identifier `_utf8` then string) | no evidence |
| L4 `N'..'` | Unresolved | A or L! | no evidence |
| L6 `X'..'` | **Verified** | **A** (BINARY; upper and lower case) | SF-BINEX doc examples |
| L7 `.5` | **Verified** | **A** | SF-ARITH doc examples |
| L7 `5.` | Unresolved | A or error | no evidence (SF-NUM syntax leaves it out) |
| L9 `0x1F` | Unresolved | A / C (BINARY) / C (`0 AS x1F`) / L | sources disagree, all weak |
| L10 `0o17` `0b101` | Unresolved | L, or C (`0 AS o17`) | no evidence |
| L11 `1_000` | Unresolved | L, or C (`1 AS _000`) | no evidence |
| L12 `10K` | Unresolved | L (`10 AS K` or error) | no evidence |
| L13 `1abc` | Unresolved | A (error) or C (`1 AS abc`) | no evidence |

**Counts.** Verified: 2 items (P4, L6) plus half of L7 (`.5`). Corroborated: 0. Unresolved: 9 items (P1, L2, L3, L4, L9, L10, L11, L12, L13) plus half of L7 (`5.`).

**Matrix updates.** P4 SF becomes C and L6 SF becomes A. L7 SF stays `?` because of `5.`. **§4.3 doesn't change**: P4 and L6 were already `ansi`, because of SQLite and PostgreSQL respectively.

---

## 4. Queries for the unresolved items

Run these in a Snowflake worksheet. `EXECUTE IMMEDIATE` with `CHR()` keeps invisible characters and newlines from being changed by the editor.

| Item | Query | Reading, and what it returns |
|---|---|---|
| P1 | `EXECUTE IMMEDIATE 'SELECT 1' \|\| CHR(160) \|\| 'AS x';` then the same with `CHR(12288)` | **A**: one row, column `X` = 1. **C**: syntax error at the NBSP position. |
| P4 (confirm) | `SELECT 1 /* a /* b */ AS x;` | **C (no nesting)**: column `X` = 1. **A (nesting)**: error, unterminated comment. |
| L2 | `EXECUTE IMMEDIATE 'SELECT ''a''' \|\| CHR(10) \|\| '''b'' AS v';` | **A**: `V` = `ab`. **C**: syntax error at `'b'`, or a column `'a'` with alias `b` followed by an error at `AS`. |
| L3 | `SELECT _utf8'abc' AS v;` | **A**: `V` = `abc`. **L!**: `invalid identifier '_UTF8'` (identifier with a string alias). **L**: syntax error. |
| L4 | `SELECT N'abc' AS v1, n'abc' AS v2;` | **A**: both `abc`. **L!**: `invalid identifier 'N'`. **L**: syntax error. |
| L7 | `SELECT 5. AS a, 5.e1 AS b;` | **A**: `A` = 5, `B` = 50. Otherwise: syntax error at `.`, or `5` with an error at `AS`. |
| L9 | `SELECT 0x1F AS v, SYSTEM$TYPEOF(0x1F) AS t;` | **A**: `V` = 31, `T` = NUMBER. **C (binary)**: `V` = `1F`, `T` = BINARY. **C (re-split)**: `0` aliased `X1F`, then a syntax error at `AS`. **L**: syntax error. |
| L10 | `SELECT 0o17 AS a, 0b101 AS b;` | **A**: 15, 5. **C**: column `0` aliased `O17`, then a syntax error at `AS`. **L**: syntax error. |
| L11 | `SELECT 1_000 AS v;` | **A**: `V` = 1000. **C**: `1` aliased `_000`, then a syntax error at `AS`. **L**: syntax error. |
| L12 | `SELECT 10K AS v;` | **A**: one token. The standard only allows it in LOB lengths, so expect an error naming `10K`. **C/L**: `10` aliased `K`, then a syntax error at `AS`. |
| L13 | `SELECT 1abc AS v;` | **A**: syntax error naming `1abc` or `abc`. **C**: `1` aliased `ABC`, then a syntax error at `AS`. To check the alias reading alone, run `SELECT 1abc;`: a column named `ABC` = 1 means C. |

**Lead without an account:** followed up on 18 December 2026. The results are in §5.

## 5. Probe of Snowflake's VS Code grammar (run 18 December 2026)

The user approved running it. The compiled tree-sitter grammar `tree_sitter_sfsql` (`c4c23fdc08e70fa1ec08.wasm`, ABI 15) from `snowflake.snowflake-vsc` 1.45.0 was run with `web-tree-sitter` 0.25.10 under Node 26. The table shows the leaf tokens it produced. This is **first-party evidence at IDE level**: it shows how Snowflake's editor tooling reads the text, which is not necessarily how the server does.

### 5.1 Calibration against items already known

| Input | Grammar's leaves | Known reading (source) | Match |
|---|---|---|---|
| `SELECT 1 /* a /* b */ + 2` | comment `/* a /* b */`, then `+ 2` | no nesting (P4, verified above) | yes |
| `SELECT .5` | `number_literal .5` | number (L7 `.5`, docs) | yes |
| `SELECT 'it\'s'` | one `string_literal` | backslash escapes (L1, docs) | yes |
| `SELECT $$x$$` | one `string_literal` | `$$` strings (docs) | yes |
| `SELECT "x" FROM t` | `simple_id "x"` | delimited identifier (docs) | yes |
| `SELECT a$b FROM t` | `simple_id a$b` | `$` in names (docs) | yes |
| `SELECT café FROM t` | `simple_id caf`, `ERROR é` | unquoted names are ASCII only (docs) | yes |
| `SELECT _x FROM t` | `simple_id _x` | a leading `_` is allowed (docs) | yes |
| `SELECT X'41'` | `simple_id X`, `ERROR '41'` | `X'..'` is binary (L6, verified from docs examples) | **no** |

8 of 9 match. The grammar does not model prefixed literals (`X'..'`), so its readings of other prefixed forms (L3, L4) are **inconclusive**.

### 5.2 Unresolved items

| Item | Input | Grammar's leaves | Reading | Verdict |
|---|---|---|---|---|
| P1 | `SELECT 1<NBSP>+ 2`, `SELECT 1<U+3000>+ 2` | `ERROR` on the space | not whitespace: C | first-party, IDE |
| L2 | `SELECT 'a'` newline `'b'` | `string 'a'`, `ERROR 'b'` | no continuation: L | first-party, IDE |
| L3 | `SELECT _utf8'x'` | `simple_id _utf8`, `ERROR 'x'` | inconclusive (prefixed literals not modelled) | unresolved |
| L4 | `SELECT N'x'` | `simple_id N`, `ERROR 'x'` | inconclusive (prefixed literals not modelled) | unresolved |
| L7 `5.` | `SELECT 5.`, `SELECT 5. + 1` | `number_literal 5.` | number: A | first-party, IDE |
| L9 | `SELECT 0x1F` | `integer 0`, `simple_id x1F` | `0 AS x1F`: C | first-party, IDE; agrees with ANTLR (§3) |
| L10 | `SELECT 0o17`, `0b101` | `0` then `o17` / `b101` | number then alias: C | first-party, IDE |
| L11 | `SELECT 1_000` | `1` then `_000` | number then alias: C | first-party, IDE |
| L12 | `SELECT 10K` | `10` then `K` | number then alias: C | first-party, IDE |
| L13 | `SELECT 1abc` | `1` then `abc` | `1 AS abc`, no error: C | first-party, IDE |

Also checked: `SELECT 1 --x` is a comment, so `--` needs no following space (agrees with P2).

**Caveat.** For L9–L13, Snowflake's editor reads a digit run followed by letters as a number followed by an alias. Whether the server does the same is not shown here; the worksheet queries in §4 would confirm it.
