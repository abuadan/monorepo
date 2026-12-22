# Q2 research: SQL Clause 5 "Lexical elements" and dialect contradictions

Research for roadmap Q2 and for the proposed base rule: **the base is what the SQL standard defines and no supported dialect contradicts; anything a supported dialect contradicts goes in `ansi`.** Written 18 December 2026. No code was changed. `chronicle-lexer/LEXING.md` was not used as a source.

**Legend used throughout**

| Mark | Meaning |
|---|---|
| **A** | Agrees: the same spelling forms the same token with the same lexical meaning (a superset counts as agreeing). |
| **L** | Lacks: the dialect does not recognise it, and lexing it the standard way cannot re-split valid text in that dialect. |
| **L!** | Lacks, **with split risk**: lexing it the standard way would join text that the dialect reads as several valid tokens (for example `U&'x'` read as `U & 'x'`). |
| **C** | Contradicts under default settings: a different token, different boundaries or a different lexical meaning. |
| **?** | Not verified against a primary source. |
| kind `tok` / `eq` / `gram` | `tok` is token boundaries or category. `eq` is name equivalence (Clause 5 rules that do not move token boundaries). `gram` is lexically neutral, with only grammatical differences. |

Dialect columns: **PG** PostgreSQL, **SF** Snowflake, **SQ** SQLite (supported now); **MY** MySQL, **TS** T-SQL (SQL Server), **BQ** BigQuery (likely later).

---

## 1. Sources

| Key | What it is | Edition / version | URL |
|---|---|---|---|
| ISO-BNF23 | **Official ISO digital artifact**: the complete Format (BNF) of ISO/IEC 9075-2:2023, published by ISO on its standards maintenance portal. It has no Syntax Rules and no subclause numbers. Its rule order matches the subclauses. | SQL:2023 (ed. 6) | https://standards.iso.org/iso-iec/9075/-2/ed-6/en/ (file `ISO_IEC_9075-2(E)_Foundation.bnf.txt`; also `.bnf.xml`) |
| ISO-ID23 | Official artifact: every implementation-defined item of Part 2 (codes such as IV074 and IV075) | SQL:2023 | same directory, `…Foundation-implementation-defined.xml` |
| ISO-FEAT23 | Official artifact: optional feature codes and names (T351, F391, T661…) | SQL:2023 | same directory, `…Foundation-features.xml` |
| ISO-PRE23 | Publisher's preview of the standard text: cover, TOC, Foreword (with its list of changes), Introduction, Clauses 1–2. Clause 5 page numbers come from the TOC: 5.1 p.169, 5.2 p.173, 5.3 p.183, 5.4 p.194. | ISO/IEC 9075-2:2023(E), sixth edition 2023-06 | https://www.vde-verlag.de/iec-normen/preview-pdf/info_isoiec9075-2%7Bed6.0%7Den.pdf |
| WD11 | **Working draft of the standard text, with Syntax Rules.** "IWD 9075-2:201?(E)", WG3:SXF-003 / DM32.2-2012-00006, dated 2011-12-21: the informal working draft that followed SQL:2011. It is the **only source of Syntax Rules text in this report**, and those rules are **SQL:2011-era** (see Q-1). | SQL:2011 (post-publication IWD) | `7IWD2-02-Foundation-2011-12.pdf` in http://web.archive.org/web/2015id_/http://www.wiscorp.com/sql20nn.zip |
| JW16 | Transcription of the SQL:2016 Foundation BNF (Format only) by Jake Wheat. Used only for the 2016 → 2023 diff. | SQL:2016 | https://jakewheat.github.io/sql-overview/sql-2016-foundation-grammar.html |
| PG-LEX | PostgreSQL docs §4.1 "Lexical Structure" | PostgreSQL 19 (current) | https://www.postgresql.org/docs/current/sql-syntax-lexical.html |
| PG-SCAN | PostgreSQL engine source, `src/backend/parser/scan.l` | master @ `d1381d4e8319` | https://github.com/postgres/postgres/blob/master/src/backend/parser/scan.l |
| PG-FEAT | PostgreSQL's SQL feature conformance claims, `src/backend/catalog/sql_features.txt` | master @ `d1381d4e8319` | https://github.com/postgres/postgres/blob/master/src/backend/catalog/sql_features.txt |
| SQ-TOK | SQLite engine source, `src/tokenize.c` (`sqlite3GetToken`, `aiClass`) | master @ `ba0c2b9d4a8f` (VERSION 3.56.0) | https://github.com/sqlite/sqlite/blob/master/src/tokenize.c |
| SQ-PARSE | SQLite engine source, `src/parse.y` (`ids ::= ID\|STRING`, `as ::= ids`, `nm ::= STRING`) | same | https://github.com/sqlite/sqlite/blob/master/src/parse.y |
| SQ-CMT | SQLite docs "SQL Comment Syntax" | current | https://www.sqlite.org/lang_comment.html |
| SF-ID | Snowflake docs "Identifier requirements" | current | https://docs.snowflake.com/en/sql-reference/identifiers-syntax |
| SF-TEXT | Snowflake docs "String & binary data types" (string constants, escapes, `$$`) | current | https://docs.snowflake.com/en/sql-reference/data-types-text |
| SF-NUM | Snowflake docs "Numeric data types" (numeric constants) | current | https://docs.snowflake.com/en/sql-reference/data-types-numeric |
| SF-OPS | Snowflake docs "Operators" | current | https://docs.snowflake.com/en/sql-reference/operators |
| SF-CAST / SF-CONCAT / SF-FILTER / SF-FLAT | Snowflake docs for `::`, `\|\|`, the `->` lambda and `=>` named arguments | current | https://docs.snowflake.com/en/sql-reference/functions/cast, …/concat, …/filter, …/flatten |
| SF-MR | Snowflake docs MATCH_RECOGNIZE (`{- -}`, `^`, `$`) | current | https://docs.snowflake.com/en/sql-reference/constructs/match_recognize |
| SF-NR | Snowflake docs "Object name resolution" (`db..t`) | current | https://docs.snowflake.com/en/sql-reference/name-resolution |
| SF-KW | Snowflake docs "Reserved & limited keywords" | current | https://docs.snowflake.com/en/sql-reference/reserved-keywords |
| SF-SC | Snowflake SnowConvert docs "Ambiguous comments" (indirect evidence on nesting) | current | https://docs.snowflake.com/en/migrations/snowconvert-docs/general/getting-started/running-snowconvert/validation/ambiguous-comments-validations |
| MY-ID / MY-STR / MY-CMT / MY-HEX / MY-BIT / MY-DT / MY-PREC / MY-KW | MySQL Reference Manual: identifiers, string literals, comments, hexadecimal literals, bit-value literals, date-time literals, operator precedence, keywords | 8.4 | https://dev.mysql.com/doc/refman/8.4/en/ + `identifiers.html`, `string-literals.html`, `comments.html`, `hexadecimal-literals.html`, `bit-value-literals.html`, `date-and-time-literals.html`, `operator-precedence.html`, `keywords.html` |
| TS-ID / TS-CONST / TS-CMT / TS-PIPES | Microsoft Learn: Database identifiers; Constants; Slash Star comment; `\|\|` string concatenation | SQL Server 2025 (17.x) docs, updated Oct–Nov 2026 | https://learn.microsoft.com/en-us/sql/relational-databases/databases/database-identifiers , …/t-sql/data-types/constants-transact-sql , …/t-sql/language-elements/slash-star-comment-transact-sql , …/string-concatenation-pipes-transact-sql |
| BQ-LEX / BQ-OPS / BQ-VS | Google Cloud docs: GoogleSQL lexical structure; operators; vector search (`top_k =>`) | current | https://docs.cloud.google.com/bigquery/docs/reference/standard-sql/lexical , …/operators , https://docs.cloud.google.com/bigquery/docs/vector-search |

Not used as evidence: blogs, Stack Overflow, modern-sql.com (Chronicle's `keywords.txt` header cites it, but ISO-BNF23 now confirms the list; see §5).

---

## 2. Inventory of Clause 5 (ISO/IEC 9075-2)

Clause 5 has four subclauses in both SQL:2011 [WD11 TOC] and SQL:2023 [ISO-PRE23 TOC]: 5.1 `<SQL terminal character>`, 5.2 `<token>` and `<separator>`, 5.3 `<literal>`, 5.4 Names and identifiers. In SQL:2011, 5.2 "is modified by Subclause 5.1 … in ISO/IEC 9075-4" (PSM) [WD11].

**Changes to Clause 5 between editions, as far as they can be cited:**

| Change | Edition | Evidence |
|---|---|---|
| "more types of numeric literals" (main change listed in the Foreword) | 2023 | [ISO-PRE23 Foreword]. In the BNF: `<unsigned hexadecimal integer> ::= 0X {[_] <hexit>}...`, `<unsigned octal integer> ::= 0O …`, `<unsigned binary integer> ::= 0B …`, `<unsigned decimal integer> ::= <digit> [ { [ <underscore> ] <digit> }... ]` [ISO-BNF23]; features T661 "Non-decimal integer literals" and T662 "Underscores in numeric literals" [ISO-FEAT23] |
| New delimiter tokens `{\` `<left brace backslash>` and `\}` `<right backslash brace>` | 2023 (not in JW16) | [ISO-BNF23] |
| New `<truncating whitespace>` (its character set is implementation-defined, IV074); `<white space>` renamed `<whitespace>` | 2023 | [ISO-BNF23], [ISO-ID23] IV074 |
| `<less than operator>`/`<greater than operator>` listed as their own `<delimiter token>`s; the characters renamed `<left angle bracket>`/`<right angle bracket>` | 2023 | [ISO-BNF23] vs [JW16] |
| `{-` `-}` (row-pattern exclusion); `<dollar sign>` and `<apostrophe>` added to `<SQL special character>` | 2016 (absent from the 2011 WD) | [JW16] vs [WD11] |
| Reserved words added: ABSENT, ANY_VALUE, BTRIM, GREATEST, JSON (was non-reserved), JSON_SCALAR, JSON_SERIALIZE, LEAST, LPAD, LTRIM, RPAD, RTRIM | 2023 vs the 2016 transcription | [ISO-BNF23] vs [JW16] (matches the Foreword's function list) |
| Non-reserved: +10 (COPARTITION, MEASURES, NULL_ORDERING, OCCURRENCE, PERMUTE, PIPE, PREV, SEMANTICS, SORT_DIRECTION, UNMATCHED); −33 (DESCRIBE_\*, FINISH_\*, FULFILL_\*, START_\* PTF names, HAS_PASS_THROUGH_COLUMNS, IS_PRUNABLE, PRIVATE_PARAMETERS, …) | 2023 vs the 2016 transcription | [ISO-BNF23] vs [JW16]. Some of these may be transcription errors in JW16. |
| Technical corrigendum to 2023 | — | **Not found.** The 2023 edition "incorporates" the two 2016 corrigenda (Cor.1:2019, Cor.2:2022) [ISO-PRE23 Foreword]. No 2023 corrigendum text was reachable (Q-2). |

### 2.1 Subclause 5.1 `<SQL terminal character>` [ISO-BNF23]

`<SQL language character>` = `<simple Latin letter>` (A–Z, a–z) | `<digit>` (0–9) | `<SQL special character>`. Lower/upper letters correspond one to one (5.1 GR1 [WD11]). Every character set contains U+0020 (5.1 SR1 [WD11]).

`<SQL special character>` (SQL:2023, 28 alternatives):

| Name | Char | Name | Char | Name | Char | Name | Char |
|---|---|---|---|---|---|---|---|
| space | U+0020 | double quote | `"` | percent | `%` | ampersand | `&` |
| quote | `'` | left paren | `(` | right paren | `)` | asterisk | `*` |
| plus sign | `+` | comma | `,` | minus sign | `-` | period | `.` |
| solidus | `/` | colon | `:` | semicolon | `;` | left angle bracket | `<` |
| equals operator | `=` | right angle bracket | `>` | question mark | `?` | left bracket | `[` |
| right bracket | `]` | circumflex | `^` | underscore | `_` | vertical bar | `\|` |
| left brace | `{` | right brace | `}` | dollar sign | `$` | apostrophe | `'` (same character as quote) |

Defined in 5.1 but **not** an `<SQL special character>`: `<reverse solidus>` `\` (used as the default Unicode escape character, 5.2 SR17 [WD11], IV076 [ISO-ID23], and in `{\` `\}`). Also defined there: trigraphs `??(` and `??)` as alternatives of `<left/right bracket or trigraph>`. **Not SQL characters at all:** `!` `@` `#` `~` `` ` ``.

### 2.2 Subclause 5.2 `<token>` and `<separator>`

**Tokens** [ISO-BNF23]:

- `<non-delimiter token>`: regular identifier, key word, unsigned numeric literal, national character string literal, binary string literal, large object length token, Unicode delimited identifier, Unicode character string literal, SQL language identifier.
- `<delimiter token>`: character string literal, date/time/timestamp/interval string, delimited identifier, any `<SQL special character>`, and the multi-character tokens below.

| Multi-character `<delimiter token>` | Spelling | Since |
|---|---|---|
| not equals operator | `<>` | SQL-92 |
| greater than or equals | `>=` | SQL-92 |
| less than or equals | `<=` | SQL-92 |
| concatenation operator | `\|\|` | SQL-92 |
| right arrow | `->` | ≤2011 [WD11] |
| left / right bracket trigraph | `??(` `??)` | ≤2011 [WD11] |
| double colon | `::` | ≤2011 [WD11] |
| double period | `..` | ≤2011 [WD11] |
| named argument assignment token | `=>` | ≤2011 [WD11] |
| left brace minus / right minus brace | `{-` `-}` | 2016 [JW16] |
| left brace backslash / right backslash brace | `{\` `\}` | 2023 [ISO-BNF23] |

**Not standard tokens:** `!=`, `==`, `<=>`, `->>`, `@>`, `<@`, `&&`, `<<`, `>>`, `|>`, `**`, `:=`, `#`.

**Separators** [ISO-BNF23; rules from WD11]:

| Item | Rule |
|---|---|
| `<separator>` | `{ <comment> \| <whitespace> }...` |
| whitespace | 2011: "any consecutive sequence of characters each of which satisfies the definition of white space" (5.2 SR3), defined as "consecutive sequences of one or more characters that have no glyphs" (3.1.6.48) [WD11]. 2023 adds `<truncating whitespace>` (IV074) [ISO-BNF23, ISO-ID23]. |
| newline | implementation-defined end-of-line indicator (5.2 SR4 [WD11]; IV075 [ISO-ID23]) |
| simple comment | `--` [comment characters] `<newline>`; no separator between the two minus signs (SR8) |
| bracketed comment | `/*` [contents] `*/`; contents are `{ <comment character> \| <separator> }...`. Optional feature **T351** (5.2 CR3 [WD11]). |
| **nesting** | **Defined**: the contents may contain a `<separator>`, which may itself be a bracketed comment, and SR10 makes every `/*` inside the contents the start of a nested bracketed comment [WD11]. NOTE 100 warns that `*/` inside a `--` comment within a bracketed comment ends it. |
| comment equivalence | text with comments is equivalent to the text with each comment replaced by a newline (SR11) |
| token adjacency | "A `<nondelimiter token>` shall be followed by a `<delimiter token>` or a `<separator>`" (SR7). No separator inside a token except the spaces the grammar allows in binary, timestamp and interval strings (SR5). |

**Identifiers and key words (5.2)** [ISO-BNF23; rules from WD11]:

| Item | Rule |
|---|---|
| `<regular identifier>` | `<identifier start> [ <identifier part>... ]`, where part = start \| extend |
| `<identifier start>` | Unicode General Category Lu, Ll, Lt, Lm, Lo or Nl (SR1). **Not `_`, not digits, not `$`.** |
| `<identifier extend>` | U+00B7, or Mn, Mc, Nd, Pc (this includes `_`) or Cf (SR2) |
| length | regular identifier: number of identifier parts < 128 (SR12); delimited identifier body ≤ 128 parts (SR13); Unicode delimited ≤ 128 (SR20). Without **F391** "Long identifiers", the limit is 18 (CR1–2) |
| `<delimited identifier>` | `"` body `"`; `""` is one `"` (`<doublequote symbol>`) |
| `<Unicode delimited identifier>` | `U&"…"` [`UESCAPE '<c>'`]; `U`/`u` in either case (SR15); no separator inside `U&"` (SR14); escapes `\XXXX`, `\+XXXXXX`, `\\` (SR21–23); default escape `\` (SR17–18); the escape character cannot be a hexit, `+`, `'`, `"` or whitespace (SR16). Feature **F392** (CR4) |
| case-normal form | every lower-case or title-case character with a Unicode upper-case mapping is replaced by it (full Unicode mapping, may lengthen the name) (SR24); used for equivalence (SR25, SR27–28) |
| identifier equivalence | regular ≡ delimited when the regular identifier's case-normal form equals the delimited body (SR28), compared with an implementation-defined case-sensitive collation (IA013 [ISO-ID23]) |
| reserved words | a regular identifier's case-normal form cannot equal a `<reserved word>` (SR26) |
| key words | compared case-insensitively (SR33) |
| `<large object length token>` | `<digit>... <multiplier>`, multiplier `K M G T P`, no separator inside (SR9); T and P need T043/T044 (CR5–6) |
| **Key word counts (SQL:2023)** | **376 `<reserved word>`, 257 `<non-reserved word>`**, both listed in 5.2, disjoint (counted from [ISO-BNF23]) |

### 2.3 Subclause 5.3 `<literal>` [ISO-BNF23; rules from WD11]

| Literal | Form | Rules and features |
|---|---|---|
| character string | `[ _charset ] '…' [ separator '…' ]...`; `''` = `'` | Continuation: `'a'` + separator + `'b'` ≡ `'ab'` (SR1), **and the separator must contain a newline** (SR7). Continuation is optional feature **F271** (CR6). The introducer `_` and the charset name have no separator between them (SR10, for Unicode). |
| national | `N'…'` with continuation | `N`/`n` either case (SR9); ≡ introducer plus an implementation-defined charset (SR8); feature **F421** (CR4) |
| Unicode string | `[ _charset ] U&'…' [ continuation ] [ UESCAPE 'c' ]` | `U`/`u` (SR3); no separator in `U&'` (SR11); feature **F393** (CR11) |
| binary string | `X'…'` (hexit pairs, optional spaces between hexits, continuation) | `X`/`x` (SR6); spaces need **T024**, continuation **T023**; the type needs T021 or T041 (CR8–10); the type is implementation-defined (IV191) |
| exact numeric | `digits [ . [digits] ]` \| `. digits` (so `5.` and `.5` are valid) | 2023: `<unsigned integer>` also takes hex `0X…`, octal `0O…`, binary `0B…` forms, and `_` between digits (T661, T662) [ISO-BNF23]. The **fraction and exponent remain decimal** (`<unsigned decimal integer>`). |
| approximate numeric | `<mantissa> E <signed decimal integer>` | `E`/`e` (WD11 5.3 SR on 'E'); value/type IA065, IA090, IV119 [ISO-ID23] |
| sign | `<signed numeric literal> ::= [ + \| - ] unsigned`; "the `<sign>` … is a monadic arithmetic operator" (GR6) | Lexically the sign is a separate `<SQL special character>` token |
| datetime | `DATE '…'`, `TIME '…'`, `TIMESTAMP '…'` | `<date string>` etc. are `<delimiter token>`s of the same shape as a character string |
| interval | `INTERVAL [sign] '…' <interval qualifier>` | F052 |
| boolean | `TRUE` \| `FALSE` \| `UNKNOWN` | key words; T031 |

### 2.4 Subclause 5.4 Names and identifiers [ISO-BNF23]

Lexically relevant: `<identifier> ::= <actual identifier>` = regular \| delimited \| Unicode delimited; `<SQL language identifier>` = simple Latin letter, then Latin letters, digits and `_` (< 128 parts, SR1 [WD11]); `<host parameter name> ::= <colon> <identifier>` (two tokens). Everything else in 5.4 (`<table name>`, `<schema qualified name>`, …) is grammar over `<identifier>` and `.`. The dynamic parameter `?` is `<dynamic parameter specification>` in Clause 6, not Clause 5.

**Inventory size: 49 classified items** (§3), covering the 28 `<SQL special character>` alternatives (27 distinct characters; `'` is both quote and apostrophe; `"` is classified in N5, `'` in L1, `_` in L3), 14 multi-character delimiter tokens, 4 separator items, 15 literal items and 9 name items.

---

## 3. Classification matrix

Cells: A / L / L! / C / ? (legend at top). Remarks name settings-dependent cases ("settings") and grammatical differences, which are not classified. The empty column separates the supported dialects from the later ones.

| # | Sub | Item | Kind | PG | SF | SQ | | MY | TS | BQ | Remarks and citations |
|---|---|---|---|---|---|---|---|---|---|---|---|
| S1 | 5.1 | `<space>` (U+0020) | tok | A | A | A | | A | A | A |  |
| S2 | 5.1 | `( ) , ; + - * / . < = >` (12 single characters) | tok | A | A | A | | A | A | A | `-`,`/`,`.` interact with comments and numbers (rows P2, P3, L7). |
| S3 | 5.1 | `%` `<percent>` | tok | A | A | A | | A | A | L | BQ: `%` is not an operator, only a LIKE wildcard [BQ-OPS]; outside strings it is an error, no split risk. |
| S4 | 5.1 | `&` `<ampersand>` | tok | A | L | A | | A | A | A | Standard uses `&` only inside `U&'..'`/`U&".."`. SF documents no `&` operator [SF-OPS]. |
| S5 | 5.1 | `:` `<colon>` | tok | A | A | C | | A | A | A | SQ: bare `:` is TK_ILLEGAL and `:name` is one TK_VARIABLE [SQ-TOK CC_VARALPHA]; standard `:name` is two tokens (5.4 `<host parameter name>`). Recoverable by adjacency. SF `col:path` and PG array slices read `:` as one token. |
| S6 | 5.1 | `?` `<question mark>` | tok | A | A | A | | A | ? | A | PG: `?` is an operator character, so `=?` or `<>?` glue into one generic operator [PG-SCAN op_chars] (cross-cutting remark X1). SQ: `?NNN` is one token. TS: `?` is a driver placeholder, not documented as a server token. |
| S7 | 5.1 | `[` `]` `<left/right bracket>` | tok | A | A | C | | L | C | A | SQ and TS: `[x]` is a delimited identifier [SQ-TOK CC_QUOTE2; TS-ID]. MY: no use of `[`. |
| S8 | 5.1 | `^` `<circumflex>` | tok | A | A | L | | A | A | A | SQ: TK_ILLEGAL [SQ-TOK aiClass 0x5E=28]. Standard uses `^` only as a row-pattern anchor; PG exponent, MY/TS/BQ XOR (grammatical). SF row-pattern `^` [SF-MR]. |
| S9 | 5.1 | `\|` `<vertical bar>` | tok | A | A | A | | A | A | A | Standard: row-pattern alternation. Others: bitwise OR or pattern alternation [SF-MR] (grammatical). |
| S10 | 5.1 | `{` `}` `<left/right brace>` | tok | L | A | L | | A | ? | ? | PG: returned as a single `other` character the grammar never accepts [PG-SCAN]. SQ: TK_ILLEGAL. SF object constants and `{- -}`; MY ODBC `{ d 'str' }` [MY-DT]. |
| S11 | 5.1 | `$` `<dollar sign>` as its own token | tok | C | C | C | | C | C | ? | Standard: `$` is a delimiter token (row-pattern end anchor, JSON path), not an identifier character, so `A$` is two tokens. PG: `$1` param, `$tag$` string, `$` continues identifiers [PG-LEX 4.1.1, 4.1.4]. SF: `$` in identifiers [SF-ID], `$$` strings [SF-TEXT]. SQ: `$name` variable [SQ-TOK]. MY: `$` identifier char [MY-ID]. TS: `$` identifier char, money prefix `$12` [TS-ID, TS-CONST]. Impact on valid standard text: row patterns such as `PATTERN (A B $)` written without a space. |
| D1 | 5.2 | `<>` not equals | tok | A | A | A | | A | A | A |  |
| D2 | 5.2 | `<=` `>=` | tok | A | A | A | | A | A | A | MY `<=>` is a longer extension; standard text never contains it. |
| D3 | 5.2 | `\|\|` concatenation | tok | A | A | A | | A | A | A | Token agrees everywhere. MY: `\|\|` means OR unless `PIPES_AS_CONCAT` [MY-PREC] (grammatical, settings-dependent). TS: SQL Server 2025, Azure SQL, Fabric only [TS-PIPES]. |
| D4 | 5.2 | `->` right arrow | tok | A | A | A | | A | L | ? | PG generic operator (JSON); SF lambda [SF-FILTER]; SQ TK_PTR (also `->>`) [SQ-TOK]; MY JSON path. Standard: reference dereference. Meaning differs everywhere (grammatical). TS: `a->b` is `-` `>`, never valid, no risk. |
| D5 | 5.2 | `::` double colon | tok | A | A | L | | L | A | L | PG/SF: cast [PG-SCAN typecast; SF-CAST]; TS: static method call `geography::Point` (same use as the standard's `<static method invocation>`). SQ: `:` is illegal. Grammatical meaning differs in PG/SF. |
| D6 | 5.2 | `..` double period | tok | A | L | L | | L | L | L | PG: DOT_DOT token (PL/pgSQL ranges) [PG-SCAN]. SF and TS: `db..t` means an omitted schema [SF-NR]; gluing `..` is harmless if the parser expects it. Note PG reads `1..2` as `1` `..` `2` (numericfail rule) while standard maximal munch gives `1.` `.2`. |
| D7 | 5.2 | `=>` named argument | tok | A | A | L | | L | L | A | PG EQUALS_GREATER [PG-SCAN]; SF FLATTEN(INPUT => ..) [SF-FLAT]; BQ VECTOR_SEARCH(top_k => ..) [BQ-VS]. SQ: CC_EQ returns `=` then `>`: no valid text, no risk. |
| D8 | 5.2 | `??(` `??)` bracket trigraphs | tok | L | L | L | | L | L | L | PG lexes `??(` as operator `??` then `(`: risk only with a user-defined `??` operator. |
| D9 | 5.2 | `{-` `-}` row-pattern exclusion (SQL:2016+) | tok | L | A | L | | L | L | ? | SF MATCH_RECOGNIZE supports `{- S3 -}` [SF-MR]. Not in the SQL:2011 WD [WD11]; present in [JW16] and [ISO-BNF23]. |
| D10 | 5.2 | `{\` `\}` (SQL:2023 only) | tok | L | L | L | | L | L | L | Defined in [ISO-BNF23] 5.2 but not referenced elsewhere in Part 2's grammar (likely for Part 16, SQL/PGQ; unverified). |
| P1 | 5.2 | `<whitespace>`: characters with no glyph (Unicode spaces), not only ASCII | tok | C | ? | C | | C | ? | ? | ASCII space, tab, LF, CR, FF agree everywhere. PG and SQ treat every byte >= 0x80 as an identifier byte [PG-SCAN ident_cont; SQ-TOK CC_ID], MY treats U+0080..U+FFFF as identifier characters [MY-ID], so `a\u00A0b` is one identifier there and two in the standard. |
| P2 | 5.2 | `<simple comment>` `--` to newline | tok | A | A | A | | C | A | A | MY: `--` must be followed by whitespace or a control character [MY-CMT], so `5--3` is 5-(-3) in MY and `5` plus a comment in the standard. SQ also ends it at end of input [SQ-CMT]. SF: no Snowflake reference page found; `--` is used throughout SF examples. |
| P3 | 5.2 | `<bracketed comment>` `/* */` (T351) | tok | A | A | A | | A | A | A | MY `/*! */` and `/*+ */` are executable comments/hints [MY-CMT]: lexically still comments. |
| P4 | 5.2 SR10 | Bracketed comments nest | tok | A | ? | C | | C | A | C | PG [PG-LEX 4.1.5, PG-SCAN xcdepth], TS [TS-CMT] nest. SQ 'Comments do not nest' [SQ-CMT], MY 'Nested comments are not supported' [MY-CMT], BQ 'can't be nested' [BQ-LEX]. SF: SnowConvert says `/*/` 'typically ends a block comment' in Snowflake, like Oracle [SF-SC]: suggests no nesting; unverified. |
| L1 | 5.3 | `'..'` character string, `''` escape, no other escape | tok | A | C | A | | C | A | C | SF backslash escapes in single-quoted strings [SF-TEXT]; MY unless `NO_BACKSLASH_ESCAPES` (settings) [MY-STR]; BQ backslash escapes [BQ-LEX]. So `'a\'` closes in the standard and not there. PG 19: scan.l has no `standard_conforming_strings` branch any more and the 19 docs do not mention it; in PG <= 18 it was a setting, default on. |
| L2 | 5.3 SR1,7 | String continuation: `'a'` separator-with-newline `'b'` is one literal (F271) | tok | A | ? | C | | A | C | A | PG follows the standard [PG-LEX 4.1.2.1]. SQ: `'a'` newline `'b'` is a value with alias `b` (`as ::= ids`, `ids ::= ID\|STRING`) [SQ-PARSE]. TS: a string alias is accepted the same way (unverified against a doc). MY and BQ join adjacent strings without needing a newline [MY-STR, BQ-LEX] (superset). |
| L3 | 5.3 | Introducer `_charset'..'` | tok | L! | ? | L! | | A | L! | ? | MY agrees [MY-STR]. PG: `_x'..'` is identifier `_x` plus string, the `type 'string'` form, valid if a type `_x` exists [PG-LEX 4.1.2.7]. SQ/TS: identifier then string alias. Covers `_` `<underscore>` as a token. |
| L4 | 5.3 | National `N'..'` (F421) | tok | A | ? | L! | | A | A | L | TS: 'The N prefix must be uppercase' [TS-CONST], so lowercase `n'..'` is not national there. SQ: `N` then `'..'` reads as column `N` with alias. |
| L5 | 5.3 | Unicode string `U&'..'` [UESCAPE 'c'] (F393) | tok | A | L | L! | | L! | L! | L! | PG agrees [PG-LEX 4.1.2.3]. Elsewhere `U&'x'` lexes as `U` `&` `'x'`, a valid bitwise expression in SQ/MY/TS/BQ. SF has no `&` operator, so an error. |
| L6 | 5.3 | Binary `X'..'` (T021; spaces T024; continuation T023) | tok | C | ? | A | | A | L! | L | PG: `X'1FF'` is a bit-string constant, odd digit count allowed [PG-LEX 4.1.2.5]; PG claims T021/T023/T024 NO [PG-FEAT]. SQ blob [SQ-TOK CC_X]; MY binary string [MY-HEX]; neither accepts interior spaces. TS uses `0x..` [TS-CONST]; `X'..'` is column X with alias. BQ uses `b'..'` [BQ-LEX]. |
| L7 | 5.3 | Exact numeric `1`, `1.5`, `.5`, `5.` | tok | A | ? | A | | A | A | A | SF documents `[+-][digits][.digits][e[+-]digits]` [SF-NUM]; `5.` is not shown. |
| L8 | 5.3 | Approximate numeric `1.5E3`, `e` either case | tok | A | A | A | | A | A | A | Case rule: [WD11] 5.3 SR 'E' or 'e'. |
| L9 | 5.3 | Hex integer `0X1F` / `0x1F` (SQL:2023, T661) | tok | A | ? | A | | C | C | A | PG [PG-LEX 4.1.2.6]. SQ hex integer [SQ-TOK]. MY: `0x` is a binary string, `0X` is illegal [MY-HEX]. TS: `0x` is a binary constant [TS-CONST]. BQ: INT64 hex [BQ-LEX]. |
| L10 | 5.3 | Octal/binary integer `0o17`, `0b101` (SQL:2023, T661) | tok | A | ? | L | | C | ? | ? | SQ: `0` then identifier bytes gives TK_ILLEGAL [SQ-TOK]. MY: `0b101` is a bit-value binary string [MY-BIT]; `0o17` is an identifier (identifiers may begin with a digit) [MY-ID]. |
| L11 | 5.3 | Underscores between digits `1_000` (SQL:2023, T662) | tok | A | ? | A | | C | ? | ? | SQ: SQLITE_DIGIT_SEPARATOR `_` [SQ-TOK]. MY: `1_000` is an identifier [MY-ID]. TS suspected `1 AS _000` (unverified). |
| L12 | 5.2 | `<large object length token>` `10K`, `2G` (one token) | tok | L | ? | L | | C | ? | ? | PG: trailing junk error (integer_junk) [PG-SCAN]. SQ: TK_ILLEGAL. MY: `10K` is an identifier [MY-ID]. TS suspected `10 AS K` (unverified). |
| L13 | 5.2 SR7 | A non-delimiter token must be followed by a delimiter or separator (`1abc` is an error) | tok | A | ? | A | | C | ? | ? | PG >= 15 and SQ reject. MY reads `1abc` as one identifier [MY-ID]. |
| L14 | 5.3 | Datetime/interval literals `DATE '..'`, `INTERVAL '..' DAY` | tok | A | A | A | | A | A | A | Lexically a keyword and an ordinary quoted token, so they agree. Grammatically SQ and TS have no typed literal (`DATE '..'` can read as a column alias); MY makes the keyword optional [MY-DT]. |
| L15 | 5.3 | Boolean `TRUE` `FALSE` `UNKNOWN` | tok | A | A | A | | A | A | A | Words everywhere. `UNKNOWN` as a literal is grammatical (most dialects only have `IS UNKNOWN`). |
| N1 | 5.2 SR1-2 | Unquoted identifier repertoire: start Lu Ll Lt Lm Lo Nl; extend U+00B7 Mn Mc Nd Pc Cf | tok | A | L | A | | A | L | ? | PG/SQ: any byte >= 0x80 (superset). MY: U+0080..U+FFFF (BMP superset) [MY-ID]. SF: ASCII letters, digits, `_`, `$` only [SF-ID]. TS: Unicode 3.2 letters and decimal digits, no marks [TS-ID]. All allow a leading `_`, which the standard does not (Pc is extend-only); harmless except with introducers (L3). |
| N2 | 5.2 SR33 | Key words are case-insensitive | tok | A | A | A | | A | A | A |  |
| N3 | 5.2 SR24-28 | Case-normal form: unquoted names fold to upper case (full Unicode), then compare with delimited names | eq | C | A | C | | C | C | C | PG folds to lower [PG-LEX 4.1.1]. SF stores unquoted names upper [SF-ID]. SQ compares case-insensitively, quoted too. MY: column names case-insensitive, table names per `lower_case_table_names` (settings). TS: per collation (settings) [TS-ID]. BQ: columns case-insensitive, tables case-sensitive [BQ-LEX]. Affects name equivalence, not token boundaries. |
| N4 | 5.2 SR12-13, CR1-2 | Identifier length: < 128 parts (18 without F391) | eq | C | A | A | | L | A | A | PG truncates to 63 bytes (NAMEDATALEN-1) [PG-LEX 4.1.1], yet claims F391 [PG-FEAT]. SF 255 [SF-ID]. MY 64 (identifier-length page, not re-read). TS 128 [TS-ID]. |
| N5 | 5.2 | Delimited identifier `"x"`, `""` escape | tok | A | A | A | | C | A | C | MY: `"x"` is a string unless `ANSI_QUOTES` (settings) [MY-ID, MY-STR]. TS: needs `QUOTED_IDENTIFIER ON`, the driver default (settings) [TS-ID]. BQ: `"x"` is a string; identifiers use backticks [BQ-LEX]. SQ: when the name does not resolve, a double-quoted identifier falls back to a string (DQS quirk; semantic, not lexical). |
| N6 | 5.2 | Unicode delimited identifier `U&"x"` [UESCAPE] (F392) | tok | A | L | L! | | L! | L! | L! | PG agrees [PG-LEX 4.1.1]. SQ/MY/TS/BQ: `U` `&` `"x"` is a valid bitwise expression (in MY and BQ `"x"` is even a string). |
| N7 | 5.2 | `<key word>` lists: 376 reserved, 257 non-reserved (SQL:2023) | gram | A | A | A | | A | A | A | Lexically words in every dialect. Which words are reserved differs in every dialect; that is a parser concern (see section 4 note). |
| N8 | 5.4 | `<SQL language identifier>` (character-set names: Latin letter, then letters, digits, `_`) | tok | A | A | A | | A | A | A | A subset of every dialect's unquoted identifier. |
| N9 | 5.4 | `<host parameter name>` `:name` (two tokens) | tok | A | A | C | | L | L | L | SQ: one TK_VARIABLE (row S5). TS and BQ use `@name`; MY has none. |

**Cross-cutting remarks**

- **X1 PostgreSQL operator runs.** PG reads any run of `+ - * / < > = ~ ! @ # % ^ & | ` ?` as one operator, trimming a trailing `+`/`-` unless the run contains `~ ! @ # % ^ & | ` ?` [PG-LEX 4.1.3; PG-SCAN op_chars]. Standard text never has two operator tokens without a space between them except sign cases (`a<-1`, `a*-1`), which this trimming rule keeps apart. `=?`/`<>?` (a comparison against a dynamic parameter with no space) is the one standard spelling PG glues: that is a dynamic-parameter (Clause 6) concern, not counted.
- **X2 Settings-dependent cases** (not counted as C): MySQL `ANSI_QUOTES` (N5 becomes A), `NO_BACKSLASH_ESCAPES` (L1 becomes A), `PIPES_AS_CONCAT` (D3 meaning); T-SQL `QUOTED_IDENTIFIER OFF` (N5 becomes C), collation (N3); PostgreSQL ≤ 18 `standard_conforming_strings = off` (L1, L5 become C; on by default); PostgreSQL `NAMEDATALEN` (N4); SQLite `SQLITE_DQS` (N5 semantics).

---

## 4. Counts and the split

### 4.1 Per item

`C (supported)` counts C among PG, SF and SQ; `C (all six)` adds MY, TS and BQ. `Base (now)` applies the rule to the supported dialects; `Base (six)` treats all six as supported.

| # | Item | C (supported: PG SF SQ) | C (all six) | Unverified cells | Base (now) | Base (six) |
|---|---|---|---|---|---|---|
| S1 | `<space>` (U+0020) | 0 | 0 | – | base | base |
| S2 | `( ) , ; + - * / . < = >` (12 single characters) | 0 | 0 | – | base | base |
| S3 | `%` `<percent>` | 0 | 0 | – | base | base |
| S4 | `&` `<ampersand>` | 0 | 0 | – | base | base |
| S5 | `:` `<colon>` | 1 | 1 | – | ansi | ansi |
| S6 | `?` `<question mark>` | 0 | 0 | TS | base | base |
| S7 | `[` `]` `<left/right bracket>` | 1 | 2 | – | ansi | ansi |
| S8 | `^` `<circumflex>` | 0 | 0 | – | base | base |
| S9 | `\|` `<vertical bar>` | 0 | 0 | – | base | base |
| S10 | `{` `}` `<left/right brace>` | 0 | 0 | TS, BQ | base | base |
| S11 | `$` `<dollar sign>` as its own token | 3 | 5 | BQ | ansi | ansi |
| D1 | `<>` not equals | 0 | 0 | – | base | base |
| D2 | `<=` `>=` | 0 | 0 | – | base | base |
| D3 | `\|\|` concatenation | 0 | 0 | – | base | base |
| D4 | `->` right arrow | 0 | 0 | BQ | base | base |
| D5 | `::` double colon | 0 | 0 | – | base | base |
| D6 | `..` double period | 0 | 0 | – | base | base |
| D7 | `=>` named argument | 0 | 0 | – | base | base |
| D8 | `??(` `??)` bracket trigraphs | 0 | 0 | – | base | base |
| D9 | `{-` `-}` row-pattern exclusion (SQL:2016+) | 0 | 0 | BQ | base | base |
| D10 | `{\` `\}` (SQL:2023 only) | 0 | 0 | – | base | base |
| P1 | `<whitespace>`: characters with no glyph (Unicode spaces), not only ASCII | 2 | 3 | SF, TS, BQ | ansi | ansi |
| P2 | `<simple comment>` `--` to newline | 0 | 1 | – | base | ansi |
| P3 | `<bracketed comment>` `/* */` (T351) | 0 | 0 | – | base | base |
| P4 | Bracketed comments nest | 1 | 3 | SF | ansi | ansi |
| L1 | `'..'` character string, `''` escape, no other escape | 1 | 3 | – | ansi | ansi |
| L2 | String continuation: `'a'` separator-with-newline `'b'` is one literal (F271) | 1 | 2 | SF | ansi | ansi |
| L3 | Introducer `_charset'..'` | 0 | 0 | SF, BQ | base | base |
| L4 | National `N'..'` (F421) | 0 | 0 | SF | base | base |
| L5 | Unicode string `U&'..'` [UESCAPE 'c'] (F393) | 0 | 0 | – | base | base |
| L6 | Binary `X'..'` (T021; spaces T024; continuation T023) | 1 | 1 | SF | ansi | ansi |
| L7 | Exact numeric `1`, `1.5`, `.5`, `5.` | 0 | 0 | SF | base | base |
| L8 | Approximate numeric `1.5E3`, `e` either case | 0 | 0 | – | base | base |
| L9 | Hex integer `0X1F` / `0x1F` (SQL:2023, T661) | 0 | 2 | SF | base | ansi |
| L10 | Octal/binary integer `0o17`, `0b101` (SQL:2023, T661) | 0 | 1 | SF, TS, BQ | base | ansi |
| L11 | Underscores between digits `1_000` (SQL:2023, T662) | 0 | 1 | SF, TS, BQ | base | ansi |
| L12 | `<large object length token>` `10K`, `2G` (one token) | 0 | 1 | SF, TS, BQ | base | ansi |
| L13 | A non-delimiter token must be followed by a delimiter or separator (`1abc` is an error) | 0 | 1 | SF, TS, BQ | base | ansi |
| L14 | Datetime/interval literals `DATE '..'`, `INTERVAL '..' DAY` | 0 | 0 | – | base | base |
| L15 | Boolean `TRUE` `FALSE` `UNKNOWN` | 0 | 0 | – | base | base |
| N1 | Unquoted identifier repertoire: start Lu Ll Lt Lm Lo Nl; extend U+00B7 Mn Mc Nd Pc Cf | 0 | 0 | BQ | base | base |
| N2 | Key words are case-insensitive | 0 | 0 | – | base | base |
| N3 | Case-normal form: unquoted names fold to upper case (full Unicode), then compare with delimited names | 2 | 5 | – | ansi | ansi |
| N4 | Identifier length: < 128 parts (18 without F391) | 1 | 1 | – | ansi | ansi |
| N5 | Delimited identifier `"x"`, `""` escape | 0 | 2 | – | base | ansi |
| N6 | Unicode delimited identifier `U&"x"` [UESCAPE] (F392) | 0 | 0 | – | base | base |
| N7 | `<key word>` lists: 376 reserved, 257 non-reserved (SQL:2023) | 0 | 0 | – | base | base |
| N8 | `<SQL language identifier>` (character-set names: Latin letter, then letters, digits, `_`) | 0 | 0 | – | base | base |
| N9 | `<host parameter name>` `:name` (two tokens) | 1 | 1 | – | ansi | ansi |

### 4.2 Contradictions per dialect

| Dialect | C (default) | L! (split risk) | ? cells |
|---|---|---|---|
| PG | S11, P1, L6, N3, N4 (5) | L3 | 0 |
| SF | S11, L1 (2) | – | **12** |
| SQ | S5, S7, S11, P1, P4, L2, N3, N9 (8) | L3, L4, L5, N6 | 0 |
| MY | S11, P1, P2, P4, L1, L9, L10, L11, L12, L13, N3, N5 (12) | L5, N6 | 0 |
| TS | S7, S11, L2, L9, N3 (5) | L3, L5, L6, N6 | 7 |
| BQ | P4, L1, N3, N5 (4) | L5, N6 | 11 |

### 4.3 The split under the proposed rule

| | Base | `ansi` only |
|---|---|---|
| **Supported now (PG, SF, SQ)** | **38 of 49**: S1–S4, S6, S8–S10, D1–D10, P2, P3, L3, L4, L5, L7–L15, N1, N2, N5–N8 | **11 of 49**: S5 `:` (SQ), S7 `[ ]` (SQ), S11 `$` (PG SF SQ), P1 Unicode whitespace (PG SQ), P4 nested comments (SQ; SF ?), L1 `'..'` without backslash escapes (SF), L2 string continuation (SQ), L6 `X'..'` as binary (PG), N3 upper-case folding (PG SQ), N4 128-character limit (PG), N9 `:name` as two tokens (SQ) |
| **If MY, TS, BQ become supported** | **31 of 49** | **18 of 49**: the 11 above + P2 `--` without a following space (MY), L9 `0x` hex integer (MY TS), L10 `0o`/`0b` (MY), L11 `1_000` (MY), L12 `10K` (MY), L13 `1abc` is an error (MY), N5 `"x"` is an identifier (MY BQ) |

Read the split with these qualifications:

1. **Only tokenization.** Drop the `eq` items (N3, N4) and the `ansi`-only set is **9** now (16 with six dialects). N3 and N4 decide name equivalence, which Chronicle already keeps in the dialect (`Fold`), not in the lexer.
2. **S5 and N9 are one phenomenon** (SQLite's `:name` as one token). Counted once, `ansi`-only is 10 now (8 by tokens).
3. **Base items with split risk.** L3 (`_cs'..'`), L4 (`N'..'`), L5 (`U&'..'`) and N6 (`U&"x"`) pass the rule because no supported dialect *contradicts* them, but lexing them the standard way re-splits valid SQLite text (`U&'x'` is `U & 'x'` there; `N'x'` and `_x'y'` are a column with a string alias). The rule as worded puts them in the base. If "contradicts" should cover L! too, they move to `ansi` (15 now).
4. **Snowflake is the weak column.** 12 of its cells are unverified. The base-now items with an unverified SF cell are L3, L4, L7 (`5.`), L9, L10, L11, L12 and L13. If Snowflake turns out to contradict any of them, that item moves to `ansi`.
5. **Agreeing on the token is not agreeing on the meaning.** D3 `||` (OR in MySQL), D4 `->`, D5 `::` (cast in PG and SF, static method in the standard and TS), S8 `^`, S9 `|` and N7 (which words are reserved) agree lexically and are in the base, but the grammar must still be dialect data.

**Why `ansi` and not the base, measured.** For each `ansi`-only item, a base lexer that followed the standard would mis-tokenize valid text of the named dialect *before any dialect hook could run*. Examples: SQLite `[x]` read as subscript brackets (S7); Snowflake `'it\'s'` read as an unterminated string (L1); SQLite `/* /* */ SELECT 1` read as one unterminated comment (P4); PG/SF/SQ `a$b` split into three tokens (S11). Putting the standard reading in `ansi` means only a dialect that opts in pays for the disagreement.

---

## 5. Chronicle today vs Clause 5

Read from `chronicle-lexer/src/scanner.rs`, `symbol.rs`, `lib.rs` (`LexicalConfig::default()`, `PUNCTUATION`, `OPERATORS`, `Symbol::is_scanned_by_default`, `scan_number_candidate`, `is_number`, `is_word_char`, `has_unquoted_name_shape`), plus `chronicle-dialect/data/*.txt` and `chronicle-catalog/src/key.rs`. "Default" means `LexicalConfig::default()`.

### 5.1 Symbols

| Chronicle | Standard | Departure |
|---|---|---|
| `!=` is built in (`OPERATORS`, `Symbol::BangEq` scanned by default) | not an SQL character | **Extra.** Harmless to standard text; it is a dialect symbol (PG, SF, SQ, MY, TS, BQ all have it). |
| `%` and `^` are built-in operators | special characters only (`^` is a row-pattern anchor) | Same boundaries; it is the "operator" *meaning* that is not standard. |
| `::` is built in (`Symbol::Cast`) | `<double colon>` is standard | Agrees lexically; the variant name `Cast` encodes PG/SF grammar (the standard uses it for static methods). |
| `->`, `=>`, `..` are **not** scanned by default (`->` is a `Symbol` variant; `=>` and `..` are not) | standard delimiter tokens | **Missing:** `a->b` gives `-` `>`, `f(x=>1)` gives `=` `>`, `1..n` gives `1` `.` `.` `n`. |
| `{-` `-}` `{\` `\}` `??(` `??)` absent | standard delimiter tokens | **Missing.** They also *cannot be declared*: `Symbol::custom` accepts only `+-*/<>=~!@#%^&\|?`, which excludes `.`, `{`, `}`, `\`, `(`, `)` and `:`. |
| `&`, `\|`, `?`, `{`, `}`, `:` become `Punctuation` (ASCII fallback) | special characters | Same boundaries, generic category. `\|` alone is not in `OPERATORS` although `\|\|` is. |
| `$` is a *word* character (`is_word_char`) | `$` is a delimiter token | **Contradicts the standard (S11):** `$`, `a$b`, `$1` are each one `Word` by default. Roadmap known gap. |
| `@ # ~ ! \`` become Punctuation | not SQL characters | Lenient; fine. |

### 5.2 Separators

| Chronicle | Standard | Departure |
|---|---|---|
| whitespace = `u8::is_ascii_whitespace` (space, `\t`, `\n`, `\x0C`, `\r`; **not** `\x0B`) | characters with no glyph, including Unicode spaces (SR3, 3.1.6.48 [WD11]) | NBSP, U+3000 and other non-ASCII spaces give `Unknown` + `UnexpectedCharacter`. |
| `--` runs to `\n` or end of input | runs to `<newline>` (implementation-defined) | Ending at end of input is lenient; a lone `\r` is not a line end. |
| `nested_block_comments: false` by default | nesting is defined (SR10) | **Departs** in the default/`ansi` configuration. |

### 5.3 Literals

| Chronicle | Standard | Departure |
|---|---|---|
| `'…'` with `''`; backslash escapes off by default | same | Agrees. |
| no continuation: `'a'` newline `'b'` gives two `String` tokens | one literal (SR1, SR7; F271) | Missing (could be done in the parser instead). |
| no `_charset'…'` introducer: `Word` + `String` | one token | Missing. |
| `N'…'`, `X'…'` only through `string_prefixes` (empty by default); `U&'…'` **cannot** be a prefix (`StringPrefix` is ASCII letters and digits only, so not `&`) | standard forms | Missing by default. `U&` is unreachable even by configuration; `UESCAPE` is not modelled. `X'…'` contents are not checked (hexits, spaces). |
| a number starts only at a digit; `.` is taken only when a digit follows | `.5`, `5.`, `1.e5` are valid | **Departs:** `.5` gives `Dot` `Number`; `5.` gives `Number` `Dot`; `1.e5` gives `Number` `Dot` `Word`. |
| exponent `e`/`E` with optional sign | same | Agrees. |
| a digit run swallows following word characters into one candidate, which is classified `Word` when it is not a number | 2023: `0x1F`, `0o17`, `0b101`, `1_000` are numbers; `10K` is a LOB length token; `1abc` is an error (SR7) | **Departs:** `0x1F`, `1_000`, `10K`, `1abc` and `1$` are each one **`Word`**, with no error. The boundaries suit SR7; the category is wrong for the SQL:2023 forms and silent for errors. |

### 5.4 Identifiers and key words

| Chronicle | Standard | Departure |
|---|---|---|
| word = `char::is_alphanumeric \|\| '_' \|\| '$'`; `has_unquoted_name_shape`: alphabetic or `_` first, then alphanumeric, `_`, `$` | start Lu Ll Lt Lm Lo Nl; extend U+00B7 Mn Mc Nd Pc Cf | **Departs:** `_` start and `$` allowed; Unicode `No` (such as `²`) allowed; Mn/Mc marks without the Alphabetic property, Cf (ZWJ/ZWNJ), U+00B7 and Pc other than `_` are rejected (`Unknown`). The doc comment already says "not yet claimed to conform". |
| `"…"` with `""` (DoubleQuote default) | same | Agrees. |
| no `U&"…"` | F392 | Missing. |
| no length limit | < 128 parts | Missing (lint-level). |
| `Fold::Upper` for `ansi`, via `to_ascii_uppercase` (`Name::fold_text` in `chronicle-catalog/src/key.rs`) | full Unicode upper-case mapping (SR24) | **Departs** for non-ASCII names (`straße` should be `STRASSE`). |
| `data/keywords.txt`: 376 reserved words | 376 [ISO-BNF23] | **Identical set** (checked by diff), so the header's "curated source" is now confirmed by the ISO artifact. |
| `data/non_reserved.txt`: 330 words | 257 [ISO-BNF23] | Superset by 73, and it contains all 257. The extras are words from other parts (SQL/XML: `XMLSCHEMA`, `BASE64`, …; SQL/MED: `FS`, `FILE`, `LINK`, …), 33 words dropped in 2023 (`DESCRIBE_*`, `FINISH_*`, `FULFILL_*`, `START_*`, …) and non-standard `LIMIT`, `OFF`, `ID`, `YES`, …. The header's "unverified against ISO text" can now be settled. |
| `:name`, `?`, `$1` placeholders off by default | `:name` is two tokens; `?` is one | Agrees by default. |
| `$tag$…$tag$` (configurable) | not standard | Note for dialects: [SF-TEXT] documents only `$$…$$` for Snowflake, but `dollar_delimiter` accepts tags. |

**The 73 extra words** (recomputed 22 December 2026 for M20-27 from [ISO-BNF23]'s `<non-reserved word>` production; the list then moved to `chronicle-dialects/src/ansi/non_reserved.rs` with the 257 only). `ansi` no longer declares them, except `LIMIT`, which its `LIMIT` clause needs:

`ACCORDING`, `BASE64`, `BLOCKED`, `BOM`, `CONTENT`, `CONTROL`, `DB`, `DESCRIBE_CATALOG`, `DESCRIBE_NAME`, `DESCRIBE_PROCEDURE_SPECIFIC_CATALOG`, `DESCRIBE_PROCEDURE_SPECIFIC_NAME`, `DESCRIBE_PROCEDURE_SPECIFIC_SCHEMA`, `DESCRIBE_SCHEMA`, `DOCUMENT`, `FILE`, `FINISH_CATALOG`, `FINISH_NAME`, `FINISH_PROCEDURE_SPECIFIC_CATALOG`, `FINISH_PROCEDURE_SPECIFIC_NAME`, `FINISH_PROCEDURE_SPECIFIC_SCHEMA`, `FINISH_SCHEMA`, `FS`, `FULFILL_CATALOG`, `FULFILL_NAME`, `FULFILL_PROCEDURE_SPECIFIC_CATALOG`, `FULFILL_PROCEDURE_SPECIFIC_NAME`, `FULFILL_PROCEDURE_SPECIFIC_SCHEMA`, `FULFILL_SCHEMA`, `HAS_PASS_THROUGH_COLUMNS`, `HAS_PASS_THRU_COLS`, `HEX`, `ID`, `INDENT`, `INTEGRITY`, `IS_PRUNABLE`, `LIBRARY`, `LIMIT`, `LINK`, `LOCATION`, `MAPPING`, `NAMESPACE`, `NIL`, `OFF`, `PASSTHROUGH`, `PERMISSION`, `PRIVATE_PARAMETERS`, `PRIVATE_PARAMS_S`, `RECOVERY`, `REQUIRING`, `RESTORE`, `RETURNS_ONLY_PASS_THROUGH`, `RET_ONLY_PASS_THRU`, `SELECTIVE`, `SERVER`, `STANDALONE`, `START_CATALOG`, `START_NAME`, `START_PROCEDURE_SPECIFIC_CATALOG`, `START_PROCEDURE_SPECIFIC_NAME`, `START_PROCEDURE_SPECIFIC_SCHEMA`, `START_SCHEMA`, `STRIP`, `TABLE_SEMANTICS`, `TOKEN`, `UNLINK`, `UNTYPED`, `URI`, `VALID`, `VERSION`, `WHITESPACE`, `XMLDECLARATION`, `XMLSCHEMA`, `YES`.

---

## 6. Open questions and uncertainties

- **Q-1 (largest): SQL:2023 Syntax Rules were not available.** The 2023 Format comes from ISO's own artifact, but every Syntax Rule quoted (identifier start/extend, 128 limit, nesting SR10, continuation newline SR7, case-normal form) is from the **2011 working draft**. The 2023 BNF still has `!! See the Syntax Rules` at the same places, and the 2023 implementation-defined list still has newline (IV075), the Unicode escape character (IV076) and case-sensitive identifier collation (IA013). The rule numbers and wording may still have changed. `<truncating whitespace>` is new and its rule text was not seen.
- **Q-2: corrigendum.** No technical corrigendum for 9075-2:2023 was found or read. Roadmap Q2 says "SQL:2023 and its corrigendum": which document is meant needs confirming.
- **Q-3: Snowflake.** No first-party lexical reference exists. 12 cells are `?`, including nesting (P4), introducers, `N'…'`, `X'…'`, `5.`, non-decimal and underscored numbers, `10K`/`1abc`, and string continuation. Snowflake is closed source, so these need testing against a live account. A Snowflake comment-syntax page was not found; `//` comments are reported only in non-primary sources (unverified).
- **Q-4: T-SQL and BigQuery engine behaviour** for `1abc`, `10K`, `1_000` and `0o17` (suspected `1 AS abc` in T-SQL) is not documented; it was not verified.
- **Q-5: `{\` `\}`** appear in 2023 Part 2's token list but nowhere in Part 2's grammar. That they serve SQL/PGQ (Part 16) is an assumption.
- **Q-6: the line between L! and C.** Should a standard form that re-splits valid dialect text (L3, L4, L5, N6 in SQLite) count as a contradiction for the base rule? It changes the base by 4 items.
- **Q-7: whitespace repertoire.** P1 assumes "no glyph" includes NBSP and U+3000. The 2011 definition does not enumerate characters, so this needs the 2023 SR text (or a decision to define the repertoire as Unicode White_Space).
- **Q-8: `.` after an integer.** The standard's `5.` creates edge cases: `1..2` (PG reads a range; standard maximal munch reads `1.` `.2`) and `t.1.x`-style paths. Taking `5.` into the base needs a ruling on these.
- **Q-9: sources not re-read for this report:** the MySQL identifier-length page (64), the SQLite DQS quirk page, and the PG `standard_conforming_strings` history before 19. These are cited from the pages linked from fetched pages, and only as remarks.
- **Q-10: JW16 vs ISO-BNF23 keyword diff.** Part of the 2016 → 2023 non-reserved difference may be transcription error in JW16; it does not affect the 2023 counts, which come from ISO.
