# Chronicle design

How Chronicle is built and why: the crates and what each owns, the structures SQL passes through, and how the catalog, project description, checks and comparison fit on top of them. It describes the design as decided, whether or not it is built yet; the crate map's status column says what exists today, and [roadmap.md](roadmap.md) says when the rest comes. The rules are numbered in [decisions.md](decisions.md) and cited here as D-numbers; terms are defined in [GLOSSARY.md](GLOSSARY.md).

## Contents

1. [Crate map](#crate-map)
2. [Diagrams](#diagrams)
3. [The structures](#the-structures)
4. [Dialect model](#dialect-model)
5. [Identity](#identity)
6. [Certainty in practice](#certainty-in-practice)
7. [Catalog](#catalog)
8. [Project description](#project-description)
9. [Sources and ingestion](#sources-and-ingestion)
10. [Migrations](#migrations)
11. [Checks](#checks)
12. [Comparison](#comparison)
13. [Formats](#formats)
14. [Boundaries](#boundaries)
15. [What we take from sqlparser-rs, DataFusion and dbt Fusion](#what-we-take-from-sqlparser-rs-datafusion-and-dbt-fusion)

## Crate map

The only place crate responsibilities are fixed (D27). A row comes before a crate, and adding a row means first showing that no existing row's aim covers the work. Categories are those of D35: **core** (the base, the catalog and the checks mechanism), **on top** (public API only; the core never depends on it) and **side** (depends on no Chronicle layer). The diagrams below are derived from this table.

| Crate | Category | Aim | Owns | Must not | Core aim served | Status |
|---|---|---|---|---|---|---|
| `chronicle-source` | core (base) | give every byte of input a file and a position | `FileId`, `SourceText` (text proven to fit `u32` offsets), `TextRange` and `TextSize`, line index, spans, mapped spans (D72, D57); the source-set interface (D38) | read git; know about SQL | understand | exists; editor buffers over disk planned (M30) |
| `chronicle-lexer` | core (base) | cut text into tokens | scanner, `Token`, `TokenKind`, `Shape` (the form each token matched, D91), lexical errors, `LexicalConfig` (with each declared prefix's content kind and escape rule) and its validation (`CheckedLexicalConfig`, the only kind `Lexer` takes, and `LexicalConfigError`), the common lexical set (D91) | decide keywords (the dialect does); hold symbols, tables or defaults beyond the common lexical set; know a specific token form such as a stage (it runs declared token shapes only); pass unclassified tokens on (D91) | understand | exists |
| `chronicle-syntax` | core (base) | name the shapes of the CST | `SyntaxKind`, the Rowan language, `with_room` (the stack that grows for a recursion over a tree) | hold grammar | understand | exists |
| `chronicle-diagnostics` | core (base) | one way to describe and render a problem | `Diagnostic`, labels, help, rendering (D85), in the original file for text produced from other text (D72) | decide what is a problem | expose | exists |
| `chronicle-language` | core (base) | the words and rules of a SQL language that every layer reads | language data as separate validated types (`Words`, `NameRules`, `TypeSpellings`, `BindingOptions`), the places a name can stand in (`NamePosition`, `NamePlaces`), the SQL vocabulary (`Word`, `Keyword`, `Name`; `Symbol` stays in the lexer) and `DialectLabel`, a dialect's name that can be shown but not compared (D21, D75, D90) | hold grammar; name a dialect | understand | exists (M20-10); `BindingOptions` planned (M21-03) |
| `chronicle-types` | core (base) | the open type mechanism | type capability traits, casts, SQL-defined type kinds (D4 to D6); the signature type shared by built-in declarations and catalog entries, and computed return types (D90) | hold a closed list of types | bind and type | exists as a closed `DataType`; to be rewritten (D4) |
| `chronicle-parser` | core (base) | turn tokens into a lossless CST with a dialect's grammar | the parser engine: events, recovery, dispatch, clause slots, the Pratt loop (D71, D78); `Syntax` (holding the `Words`, `NameRules`, `LexicalConfig`, `TypeSpellings` and `DialectLabel` it was built from) and `SyntaxError`, `SyntaxHook`, `ParserApi`, `Expectation` (D90); `Parse::dialect`, the label of the dialect that produced a tree; what a Unicode literal's escapes mean (`unicode`), read where a token's shape says its prefix declared `UnicodeEscapes`, since that depends on grammar; `Parse::shape`, which asks the lexer for a syntax token's shape | hold SQL words; name a dialect; lower or bind | understand | exists |
| `chronicle-views` | core (base) | typed read-only access to the CST | view structs and enums over `SyntaxNode` | copy the tree | expose | exists |
| `chronicle-ast` | core (base) | the owned AST and lowering | AST types with spans beside them, written equality, visitors, lowering through dialect hooks: `Lowering`, `LowerHook` (D2, D21, D24, D42, D90) | resolve names; name a dialect | understand | exists; lowering through hooks planned (M20-07) |
| `chronicle-binder` | core (base) | binding: build the semantic model | side tables, the operator tree, `*` expansion, unknown-name help, meaning equality (D28, D42, D77) | read the catalog (D29); rewrite or cost; take the whole dialect rather than the language data it reads (D21) | bind and type | exists for relations; today it reads the catalog, which D29 reverses |
| `chronicle-catalog` | core | facts about named objects per environment | object kinds (core, and dialect kinds built from declarations), `ObjectKey`, property definitions, facts with certainty, `SchemaChange`, lineage properties, ingestion (D11, D26, D30, D31) | parse SQL itself; judge data safety | check correctness; expose | exists (keys, `SchemaChange`, an in-memory store); the rest planned |
| checks mechanism (crate to be named) | core | one way to run, switch and report rules | rule trait, levels, settings, findings, evidence, fixes, counts; the correctness rules (D8) | hold opinion rules | check correctness | planned |
| `chronicle-authoring` | core (API) | the toolkit for defining a dialect | `Dialect` and its one builder, `DialectError`; dialect declarations (`Extension` binding needs, statement effects, built-ins, object kinds, retrieval queries); re-exports of the hook traits and language data (D74, D90) | contain a dialect; give a default dialect to extend | expose | exists (`Dialect`, its builder and `DialectError`); declarations planned |
| `chronicle-dialects` | core | the built-in dialects | one module per built-in dialect (usually a folder), ANSI included, and the registry (D43, D74) | be imported by layers below | understand | exists (ANSI, Postgres, Snowflake, SQLite) |
| `chronicle` | core (facade) | one crate to depend on | re-exports of the authoring API, AST, catalog, binder and dialects | add behaviour | expose | exists |
| `chronicle-lint` | on top | rule families beyond correctness | habits, data safety, operational, statistics-based and security rules (D8, D62 to D64, D66) | change core facts | (on top) | planned |
| `chronicle-inspect` | on top | ask questions of whole states | lineage queries, comparison, state files, renames, orphans, near-duplicate detection (D36 to D41, D66) | write to a database | (on top) | planned |
| `chronicle-migrations` | on top | render and order migrations for the base | tool kinds, placeholders, the logical source, the tool's own rules (D54 to D57, D88) | bind SQL itself | (on top) | planned |
| `chronicle-cli` | on top (front end) | the `chronicle` binary | commands, `chronicle_cli::run(registry)`, output formats (D59) | be depended on by a Chronicle crate | (on top) | exists |
| language server (crate to be named) | on top (front end) | editor features | hover, go-to-definition, diagnostics, environment switching (D49) | be depended on | (on top) | planned |
| `chronicle-dialect-testing` | on top | a conformance harness for dialects | fixture files of SQL cases with expected outcomes, `assert_fixture`; the shape contract per core node kind, checked on every dialect (D90) | be needed at run time | (on top) | exists |
| `chronicle-benchmark` | on top | measure parsing speed | benchmarks | be published | (on top) | exists |
| `chronicle-connect` | side | transport to live engines | connections, running given queries, returning rows, refusing writes; one driver per feature flag (D31, D65) | know SQL meaning, the catalog or properties | (side) | planned |

Not crates, by decision (D35): `chronicle-ir`, `chronicle-lineage`, `chronicle-stats`, `chronicle-properties`, `chronicle-impact`, `chronicle-migrate`. `chronicle-security` waits until security needs its own data model (D15).

## Diagrams

### From a SQL file to results

Structures are boxes; the steps that make them are on the arrows.

```text
                                 base (understands SQL only)
 text ──lex──► tokens ──parse──► CST ──lower──► owned AST ──bind──► semantic model
                                  │   (dialect     (D2, D42)          side tables + operator tree
                                  │    hooks)                          (D28)
                                  ▼                                       │
                          views, formatting,                              │ semantic models
                          editor positions                                ▼
                                                         catalog: facts per environment (D30)
                                                           ▲   property definitions, lineage,
                                     declarations (SQL) ───┘   SchemaChange
                                                           │
 core ─────────────────────────────────────────────────────┼──────────── checks mechanism
                                                           │             + correctness rules
 on top (public API only)                                  ▼
   chronicle-lint   chronicle-inspect   chronicle-migrations   chronicle-cli   language server
                                                           ▲
 side                                                      │
   chronicle-connect ── rows ──► catalog ingestion ────────┘ (written out as declaration SQL)
```

Declarations from ingestion, schema dumps and upstream projects are SQL, so they enter the base like any other file (D29); the catalog never feeds binding through a lookup interface.

### Crate dependencies

An arrow means "depends on". Solid boxes exist today (each crate's `Cargo.toml`, 23 December 2026); dashed boxes are planned. One arrow is wrong today and is marked: the binder depends on the catalog, which D29 and D30 reverse.

```mermaid
flowchart BT
    source[chronicle-source]
    syntax[chronicle-syntax]
    types[chronicle-types]
    lexer[chronicle-lexer] --> source
    diagnostics[chronicle-diagnostics] --> source
    language[chronicle-language] --> lexer & types
    parser[chronicle-parser] --> language & lexer & syntax & types & diagnostics
    views[chronicle-views] --> language & lexer & syntax & types
    ast[chronicle-ast] --> parser & views & language & source & syntax & lexer
    catalog[chronicle-catalog] --> ast & language & source
    binder[chronicle-binder] --> ast & language & lexer & diagnostics & source
    binder -- "today; reversed by D29" --> catalog
    catalog -.-> binder
    authoring[chronicle-authoring] --> parser & views & language & lexer & source & syntax & diagnostics
    dialects[chronicle-dialects] --> authoring
    facade[chronicle] --> authoring & ast & catalog & binder & dialects
    cli[chronicle-cli] --> facade & ast & binder & catalog & dialects & diagnostics & source
    testing[chronicle-dialect-testing] --> authoring & diagnostics
    benchmark[chronicle-benchmark] --> facade & dialects

    checks[checks mechanism]:::planned -.-> binder & catalog & diagnostics
    lint[chronicle-lint]:::planned -.-> facade & checks
    inspect[chronicle-inspect]:::planned -.-> facade
    migrations[chronicle-migrations]:::planned -.-> source & language
    lsp[language server]:::planned -.-> facade & checks & lint & inspect & migrations
    connect[chronicle-connect]:::planned
    cli -.-> checks & lint & inspect & migrations & connect
    catalog -.-> connect

    classDef planned stroke-dasharray: 5 5
```

The catalog's ingestion calls `chronicle-connect`; a side crate may be used by any layer and depends on none. No Chronicle crate depends on `chronicle-cli` or the language server; a user's own binary depends on `chronicle-cli` (D74).

The dialect layer (D90, M20-10): `chronicle-language` sits below the parser, and `views` and `ast` read its types, never a `Dialect`. `chronicle-authoring` assembles `Dialect` above the parser; it gains the AST layer and types when lowering hooks and declarations arrive (M20-07). `chronicle-binder` and `chronicle-catalog` sit above authoring: once they read declarations they depend on it (until then on `chronicle-language`), yet take only the parts they read (`&NameRules`, `&Words`, `&BindingOptions`, the declarations, a display-only `DialectLabel`), never `Dialect` (D21). `chronicle-dialects` depends on authoring; the binder and catalog use it in their own unit tests, while the parser, views and ast test with small test grammars of their own, and their tests on real SQL sit above both, in `chronicle/tests/`.

## The structures

### CST

A Rowan tree built from events emitted by a handwritten recursive-descent grammar (D71). It keeps every byte, comments included, with half-open UTF-8 byte spans (D72), and exists for broken input too. It is homogeneous: every node is a kind plus ordered children, which is what makes it lossless and lets dialects add node kinds; it is why the owned AST exists for meaning.

- **Events** let the grammar speak only of significant tokens while one tree builder places trivia by one rule: trivia before a node belongs to the enclosing node, a node never ends in trivia, and leading and trailing trivia belong to `Root`. They also keep productions from building unbalanced trees.
- **Recovery** (D78): stray punctuation produces one error and the parser skips to the next statement separator the dialect enables (`;`, `GO`) or statement-starting word it knows; unknown statements are skipped whole; text between statements that is no statement is kept as `Statement::Error`. A statement given up at a construct that is not supported yet (D93) lowers to one `Statement::NotChecked` over all its text, unless it has a syntax error too.
- **Chains and depth** (M20-15): a chain of same-level, left-associative infix operators (`a + b - c`, `x AND y AND z`, `s || t || u`) is one flat node, `BinaryExpression`, holding its operands and operators in order; a chain of set operations on one level (`a UNION b EXCEPT c`) is one flat `SetOperation`. A tighter level is an operand of its own (`a + b * c` has the operands `a` and `b * c`), and an operator that builds its own node (a private kind, a three-operand form, `::`, a non- or right-associative operator) is not chained. So a tree's depth never grows with a chain's length. Everything else that nests counts against the nesting limit (`MAX_DEPTH`) as it is built, whether the parse recurses (parentheses, subqueries, prefix chains, a hook that comes back to itself) or loops (postfix chains such as `IS NULL IS NULL`, mixed levels, array brackets `T[][]`), and fails past it with the one `NestingTooDeep` error at the token too deep (R8). A hook's first few nodes add depth without counting (`UNCOUNTED_NODES`, "The stack is bounded" below), so a tree is at most a fixed multiple of the limit deep. A later walk may loop over the tree, or recurse through `chronicle_syntax::with_room`, which grows the stack; plain recursion over the whole depth overflows it. The views read a chain with `BinaryExpr::operands` and `BinaryExpr::operators` (`SetOperation` has the same pair); an operator stands between two parts of the node, and the type of `x::int`, which is not an expression, is not an operand, so such a node has one operand and one operator until M20-32 gives `::` its node shape. A subquery used as a value (`x IN (SELECT 1)`, `(SELECT 1) + 1`) is an operand: it has its own kind, `SubqueryExpr`, apart from the `ParenthesizedQuery` of a query term, a CTE body or a subquery in `FROM`. A `::` cast is not chained because its right side is a type, so `x::int::text` is two nested nodes, bounded by the nesting limit; the cast hook of M20-32 gives `::` its node shape. In the owned AST a chain is one n-ary value, `Chain`.
- **Views** (`chronicle-views`) are typed read-only accessors over the CST for editors and lints that need positions; they copy nothing. `DataType::logical` gives a type's logical type, or a `DataTypeError` at the size it cannot hold or where an element type or field is missing; it never drops a size or makes one up. The parser checks what holds for every type a dialect's catalog names (one or two numbers); which type takes how many, and how large, is M23's.

### Owned AST

Rust types per construct, spans beside the values, with written equality and hashing that ignore spans and redundant parentheses (D24), visitors for every type (`Visit`, `VisitMut`); printing back to SQL comes later, when a front end needs it. Lowering, owned by dialect hooks, produces it once from the CST (D21); it is where dialect differences end.

- **Every clause has a place** (D2). A part not analysed yet is kept with its span as `Unknown(NotChecked)` with a reason; nothing is dropped.
- **Shape of a query.** A `Query` holds `WITH`, a `QueryBody`, `ORDER BY` and `LIMIT`, because the last two apply to the whole result, also of a set operation. The body is a `Select`, a set operation, or a bracketed query with a `WITH`, `ORDER BY` or `LIMIT` of its own. A `Select` holds the other clauses, each with the clause's own span.
- **Chains stay flat**: same-level operators, and set operations on one level, are one `Chain` (operands and operators in order), as in the CST. Redundant parentheses are dropped in lowering, so `(a + b) - c` is the chain `a + b - c`, while `a - (b - c)` keeps its nesting.
- **Lowering never decides what is analysed.** It fills every place; the binder takes each query and `CREATE TABLE` apart field by field, so a field added to them does not compile until it is handled, and reports every clause and expression it does not bind yet as `NotChecked`. The names, types, options and plain constraints of a `CREATE TABLE`, with the columns a constraint names, are not reported; they wait for M23. A view and every other statement are one `NotChecked` part each, until they bind. Lowering itself makes a `NotChecked` part only for a shape it does not know and for dialect syntax with no lowering. For the first, the reason is an `UnexpectedShape`: the innermost node whose shape is not known, and what lowering looked for in it. Inside lowering every step that can meet one returns `Result<T, UnexpectedShape>`, and whoever holds the smallest part that can be kept whole makes the `NotChecked`. `Statement::Error` stands for a syntax error and nothing else (D78): a parse without errors has none, and a node under the root that is no statement is `NotChecked`. A `NotChecked` part keeps its tokens, so two different parts are never equal (D24).
- **Statements.** Each kind of statement is a type of its own. Its effect (D23) is derived from the node (`Statement::effect`), not stored, so a rewrite cannot leave it out of date; only an extension statement stores one, the effect its dialect declares. A statement not lowered or not declared, and a query with a part not checked at any depth, has an unknown effect, which is not none.
- **Nothing meaningful is lost**: join type and condition, set quantifier, null ordering, window frames, `LIMIT`/`OFFSET`, `DISTINCT ON`, collation and written casts are all kept, so no consumer goes back to the CST for meaning.
- **`Wildcard { qualifier, except, replace }`** is the one node for `*` and its dialect spellings (D42); binding expands it.
- **`Extension`** nodes carry dialect syntax with no building block: relation-producing, clause or statement, each declaring what binding needs (D23).

### Semantic model

The output of binding (D28): side tables plus an operator tree, built from the owned AST in one walk.

- **Side tables**: what each name resolves to, each expression's type, the output columns of every query and subquery, implicit casts, and column derivation (which inputs feed each output column, and which only filter or join). Synthesised columns (set-operation columns, `USING` columns, write feeds) have their own entries.
- **Operator tree**: scan, filter, project, join (`USING` as one merged column, so it is not the same as `ON`), aggregate, window, set operations, sort, limit, values, write and extension. Operators reference AST nodes, never copy them. A single-use CTE and the same subquery give the same tree; each operator records which step produced it (a CTE name, a subquery alias or a position), ignored by equality like spans.
- **Logical only.** No rewriting: the tree is what the SQL says, in SQL's logical order. No cost: no estimates.
- **What it derives.** Nullability (through `LEFT JOIN` and the like), unique keys, row behaviour and lineage of objects defined by queries, with D10 certainty, using constraints at the trust each property needs (D7). The catalog stores these as properties (D26, D30).
- **`*` expansion** (D42): explicit column references pointing at the `*` span when inputs are `Complete`; `AtLeast` gives `AtLeast`; nothing known gives one `Unknown(NoSource)` root.
- **Unresolved names are kept** (D29) with span, expected kind and `Unknown(reason)`, never dropped.
- **Meaning equality** (D24) compares resolved ids, folded names, operator identity, resolved signatures and typed literals, returns a D10 fact, and is defined within one engine.

Why binding and the semantic model are one step: the semantic model is binding's output, not a further pass; splitting them would mean a second walk over the same AST.

## Dialect model

### Requirements

1. A person building a new SQL dialect can define it on Chronicle without forking it: words and lexing, extra syntax, what the syntax means, and its types and functions.
2. Easy: a small dialect is tens of lines; nothing is linked by strings; mistakes are compile errors where possible and build-time errors otherwise.
3. One model for built-in and third-party dialects: built-ins, ANSI included, use only the public API.
4. Chronicle works as a library (register dialects in code) and as an application (the CLI ships the built-ins; a custom binary adds more).

### Parts of a dialect (D73, D90)

A dialect is assembled in `chronicle-authoring` from parts, each owned by the layer that reads it. No crate below authoring names a dialect; the binder and catalog sit above it, because they read declarations, but take only their parts, never `Dialect`. Every layer takes only its part.

```rust
// chronicle-authoring
pub struct Dialect {
    name: DialectName,
    language: LanguageData,     // chronicle-language: Words, NameRules, TypeSpellings, BindingOptions (+ the lexer's LexicalConfig)
    syntax: Syntax,             // chronicle-parser: syntax hooks, slot sets, operator levels, set operators, literal words, separators, kinds;
                                // shares the Words, NameRules, LexicalConfig, TypeSpellings and DialectLabel it is read with
    lowering: Lowering,         // chronicle-ast: node kind → LowerHook
    declarations: Declarations, // read above authoring: Extension binding needs, statement effects, built-ins, kinds, retrieval queries
}

let flux = Dialect::builder("flux", flux_lexical()) // its whole LexicalConfig: no defaults, none inherited (D91)
    .extends(&postgres::dialect())     // only for a variant of another dialect (D74); no default
    .reserve([kw!("PRAGMA")])
    .operator(Level::tighter_than(Level::ADDITIVE), Operator::infix(Symbol::Arrow)) // illustrative API
    .statement(PragmaStatement)        // impl SyntaxHook + LowerHook: one registration per construct
    .clause::<ansi::Select>(Qualify, After(ansi::Having)) // a slot set is keyed by the hook type that owns it
    .function(fn_sig!("json_extract(json, string) -> json"))  // a declaration
    .build()?;                         // one DialectError, flattening each layer's errors
```

| Part | Form | Lives in | Read by |
|---|---|---|---|
| lexical options (dollar quoting included) | data | `chronicle-lexer` (`LexicalConfig`) | lexer; binder for quoting suggestions |
| words, name rules (D75), type spellings, binding options (D21) | **language data**: separate validated types | `chronicle-language` | parser, views, lowering, catalog, binder, each only the types it needs |
| statements, clauses at a slot, expression atoms and prefix forms, infix and postfix forms the table cannot express, table factors, joins, query terms; operator levels, set operators, literal words, statement separators, what is not supported yet (D93) | `SyntaxHook` code plus tables, together the **`Syntax`** | `chronicle-parser` | the parser engine |
| meaning of new syntax | `LowerHook` code, together the **`Lowering`**: to core AST constructs or an `Extension` | `chronicle-ast` | lowering |
| what binding needs for an `Extension`, statement effects (D23), built-ins (D11), dialect object kinds (D11), retrieval queries (D30) | **dialect declarations** | `chronicle-authoring` | binder, type checker, catalog |

How each layer is called:

```rust
chronicle_parser::parse(source, &syntax) -> Parse              // Parse keeps its Syntax, to name kinds
chronicle_ast::lower(&parse, &lowering, &name_rules) -> Vec<Statement>
binder(&name_rules, &words, &binding_options, &label, ..)      // never the dialect (D21)
dialect.parse(source); dialect.lower(&parse)                    // what a user calls, in authoring
```

**Code or declaration.** A part may be code, a trait a dialect implements, only if every type in that trait's signature is defined at or below authoring; who calls it does not matter. Syntax hooks (`ParserApi`, `SyntaxKind`) and lowering hooks (CST views, AST types) pass. Anything that would need a binder, type-checker or catalog type is a declaration that authoring defines and that layer reads. There is no code escape hatch: what a declaration cannot say (BigQuery's `ML.PREDICT` output columns, which need the model) is `Unknown(NotChecked)`, owned by the dialect and counted, and the declaration vocabulary grows by real cases.

**Built-ins and types.** The signature type lives in `chronicle-types`, so a built-in declaration (a name and signatures) and a catalog entry (`ObjectKey`, signatures, certainty, provenance) share it. A return type is fixed (`length(text) -> int`), a declared rule kind the type checker interprets with the dialect's casts (`SameAsArg(0)`, `CommonType(..)`, `ArrayOf(0)`), or, only where no rule kind can say it, code in `chronicle-types` returning `Result<DataType, Undetermined>`, which the binder wraps into D10 certainty owned by the dialect. A type's behaviour is code (D4's capability traits); its existence is declared (a catalog entry, D6, and a type spelling). M23 designs these.

### The parser engine (D90)

The parser engine turns a dialect's tokens into a lossless CST with that dialect's grammar. It holds no SQL words and cannot parse without a dialect, since lexing, reserved words and precedence all come from one; ANSI's words are ANSI's (D43), and the full SQL:2023 reserved list is a lint (D82). It owns the token cursor and lookahead, events and the tree, errors with exact spans and `Expectation`, recovery (stop sets built from the dialect's dispatch tables and separators), the nesting limit, dispatch by first words (longest match), the clause-slot engine (order and duplicates), the Pratt loop over the operator table and set-operation precedence. The statement list is grammar: separators and terminators are typed values a dialect enables (`Separator::Terminator` for `;`; `Separator::BatchLine` for T-SQL's `GO`). A batch word separates only when it is alone on its line, comments aside, so the repeat count of `GO 5` is not read; a T-SQL dialect will need it; elsewhere it is an ordinary word, and no construct, hook or recovery sees past a batch line.

Hooks reach the engine's building blocks through entry points whose content the dialect supplies: `p.expr()` runs the Pratt loop over the dialect's operators and atom hooks, `p.query()` dispatches its query-term hooks and set operators, `p.name_path()` uses its name rules, `p.data_type()` its type spellings. Others serve a hook's place: `p.operand()` parses the operand of a prefix or infix hook at the hook's own level, `p.table_reference()` the table a join hook joins, `p.clauses()` the slot set the hook's type owns, and `p.query_body()` the query terms inside a query hook. `p.define_name()`, `p.alias()`, `p.brackets()` and `p.items()` give a hook the grammar's own names, aliases, unclosed-bracket errors and recovering lists. Hooks emit core node kinds (`Select`, `WhereClause`) as well as their own (`p.node_self()`), so the typed views read a dialect's spelling of a core construct; lowering does so only where the node kinds alone say what each part is, and reports the rest as not checked until M20-07. A shape contract per core kind, checked by the conformance harness on every dialect, keeps those nodes well formed. The contracts are the `contract` function in `chronicle-dialect-testing`, which `check_invariants` applies to every parse without errors: which children a node has and how many, not their order or the keywords between them. A dialect's own node may stand for any part, since only the dialect knows what it means. A core kind with no contract fails a test.

The places (`HookPlace`), each a method of the dialect builder that takes the hook:

| Place | Builder method | What the engine does around the hook |
|---|---|---|
| statement | `.statement(H)` | the statement list and its separators |
| clause of a slot set | `.clause::<Owner>(H, After(..))` | order, and at most once; the set is keyed by the type that owns it, and a neighbour is named by its hook type, never a string |
| expression atom | `.expression(H)` | the operators after it |
| prefix form | `.prefix(level, H)` | the binding power of `p.operand()` |
| infix and postfix form | `.infix(level, H)`, `.postfix(level, H)` | the level's precedence and associativity; the first node the hook opens holds the operand on its left |
| table factor | `.table_factor(H)` | the alias after it |
| join | `.join(H)` | the tables around it |
| query term | `.query_term(H)` | set operators, and the query hook wherever a query may stand |
| query | `.query(H)` | nothing: it is the one hook `p.query()` runs, for what stands before and after the query terms (`WITH`; `ORDER BY` after a set operation). One at most; without one, a query is its terms alone |

A hook wins over an operator of the table only when its first words are more. Whatever the place, a hook opens one outermost node that holds everything it consumes.

The engine gives the same guarantees for every hook, kept at the hook's calls to its `ParserApi`: the parse ends (a hook that accepted its first words consumes at least one token, and a hook that keeps calling the parser without consuming is stopped), events balance, everything a hook consumes lies in one node of its own, nesting is bounded by the nesting limit wherever a hook can come back to itself, every node has a kind the dialect allocated, every word's tree kind is the grammar's choice (D91), errors carry exact spans, clause order and duplicates are checked by the slot engine, and recovery resumes at the first words of the hooks that begin a safe place (below). Accepted loss: tools see a hook's first words, not a full grammar, so completion lists only those. The string-named extensions of the `Rule` interpreter (`ParserExtension`) keep no progress budget; M20-03 deletes them.

How the guarantees are kept. Every `ParserApi` call that reads or consumes input returns a `Result`, so a misused parser ends the hook at its next call, through its `?`. The engine sees only those calls: a loop that never calls the parser, or calls only `node`, `node_self` or `expected`, is not stopped, and neither is recursion in the hook's own code.

- **The parse ends.** `bump` at the end of input fails with an `Expectation` at the zero-width end span (R8), so a loop that skips to a token that never comes ends; `at_end` lets a hook ask first. After `NO_PROGRESS_BUDGET` calls at one position without consuming a token, every call fails with `HookMadeNoProgress` (its cause `LoopedInPlace`), so a loop that only peeks ends too. A hook chosen by its first words that returns having consumed nothing is reported as `HookMadeNoProgress` (its cause `ConsumedNothing`) and skipped.
- **Events balance.** A hook opens nodes only through `ParserApi::wrap`, which closes what it opens whether the inner parse succeeds or fails. An entry point that fails closes the nodes it opened too, so a hook may drop its error and go on.
- **One node holds it all.** Lowering reads and reports nodes, so a token a hook left outside its node would be lost without a word. A hook that returns `Ok` must have put everything it consumed inside one outermost node opened by its own `wrap`; anything else (no node, a node around only a part, two nodes side by side) is reported as `HookMadeNoNode` at the hook's first word. A node a building block opens is the grammar's and does not count. The first node is the one even when its `wrap` failed, so a hook looks ahead with `at` and chooses before it opens a node.
- **The stack is bounded.** Valid SQL parses however deep it nests, in every dialect: `MAX_DEPTH` (5,120 of the parser's own steps, at least 1,000 levels of each construct measured) is there only so that no input overflows the stack, and is no opinion about SQL (Hardening-03). Past it a parse fails with `NestingTooDeep`. The stack grows with the nesting (`chronicle_syntax::with_room`) in the parser, in lowering, in the visitors and in the owned AST's `Clone`, `Debug`, `PartialEq` and `Hash`; a `Parse` is freed and compared in a loop. A step is counted wherever a hook could come back to itself. Places are ordered from the outside of a query inwards (statement, query, query term, clause, table, operand): an entry point that goes further in than the hook's own place is not nesting, and one that does not is a level, so `SELECT` to its clauses to a table costs one level however many hooks it passes, and the subquery in that table costs the next. Brackets, an expression, a query term and a data type count wherever they stand, and a hook that has counted a level of its own, such as its brackets, has paid for the step inside it. A `wrap` counts once a hook has more than `UNCOUNTED_NODES` nodes open inside one another: a construct's own fixed shape (`Select`, `SelectList`, `SelectItem`) is not nesting, and recursion through `wrap` soon is.
- **No silent kinds.** `p.node_self()` is the hook's own kind. `p.node::<Other>()` for a type the dialect does not register fails with `HookNodeNotRegistered`, never a silent `Error` kind, and so does `wrap` with a number the dialect did not allocate. A dialect whose private kinds and hook kinds need more numbers than a `SyntaxKind` has fails `build()` with `TooManyNodeKinds` (R4).
- **The grammar chooses a word's kind** (D91). The parser's `Input` reports facts about a word (reserved, keyword) and gives it no tree kind. A hook consumes a word with `bump_keyword`, `bump_name`, `eat` or `expect` (a word there is a keyword of the construct); `bump` on a word fails with `WordWithoutKind`, and so does an extension's `bump`; an extension's `bump_keyword` at a non-word or at the end of input fails expecting a word. The engine cannot consume a word without choosing either, because its one untyped step (`eat_fixed`) takes only tokens whose kind their shape fixes; recovery, which consumes the words it skips, makes a reserved word a keyword and any other word a name, inside its `Error` node.
- **Exact spans.** A hook fails only with a `Reported`, which only the `ParserApi` makes, so every failure is a typed error at the next token, or zero-width after the last significant token at the end of input; there is no prose fallback.
- **Recovery.** Parsing resumes at a statement, a clause, a join, or the next item of a select list or of `FROM`, and the first words of the statement, query-term, query, clause and join hooks are stops of their own. An error inside an expression or a table factor is recovered at the item that holds it, so those hooks' first words are not stops. Inside a bracket the failed item opened, `(` or `[`, a comma or a join belongs to that item and is no stop either; a clause word still is, so a bracket that is never closed hides no clause.
- **Not supported yet** (D93). A dialect lists what its database has and the dialect does not read yet (`not_supported_yet`): the words or symbols it begins with, the one place it stands in (`UnsupportedPlace`: where a statement, an operand or a table begins, after an operand, or in or after a node of a kind, which may have to hold a given word, as `ON DELETE` needs a constraint with `REFERENCES`, or to end in a node of another kind, as a `JOIN` needs an `UPDATE` that ends in a table), an optional name for messages where the dialect reads the same words elsewhere ("`JOIN` in an `UPDATE`"), and an example, which is parsed when the dialect is built and must give exactly that warning. The list is asked where an error is reported (`Parser::report`), never in a parse that succeeds: if the words hold the token that failed, or end directly before one that can go on with the construct (not a comma, a closing bracket or the statement's end), and the place is right, and, where the words end in the alias word or an operator, what follows can be an alias or begin an operand, the error is `NotSupportedYet`, a warning. The statement is then given up: the productions unwind as at the end of input, and the rest is skipped into one `Error` node with no error but its lexical ones. What the parser is inside of, or has just finished, is read back from the events, and each reading goes on from where the last one ended.

At build, what a hook begins with must be there to read: a word the dialect declares, a symbol its lexing reads, or a prefixed word (`@stage`) it declares; a hook may begin in several ways (`ANY`, `ALL` or `SOME`). Only what a hook begins with is checked: a word it reads later is matched by its text, declared or not. It must not clash with what its place already holds: of two constructs that begin alike the longer beginning wins, and two that begin the same are refused. A query is chosen by its first word alone, so a query term must not share that word with a statement, an expression or a prefix form, which would hide it or be hidden. After a table come joins, clauses and set operators, each chosen by its first word, so a join hook must not share its first word with a clause of a query term or a set operator, nor such a clause with a set operator. A query term or a query hook that begins with a word begins with one that cannot be a name in the dialect (`QueryTermNotReserved`; that the standard reserves it is not enough), because a column of that name in brackets, `(series)`, would be read as a query. A dialect that reads such a word as a name wherever no query can begin says so (`query_words_as_names`), as SQLite does for `WITH`: `SELECT with` is a column and `(with)` begins a query. A level or neighbour a hook names must exist, and so must the hook that owns a slot set. A hook type is registered once, whatever the place. A dialect that extends another can replace a hook it inherits (`replace`): the new one keeps its place and its clauses. Replacing a hook the dialect does not inherit is refused (`NothingToReplace`), and so is registering a replaced hook beside its replacement (`ReplacedHook`). Three more rules are the dialect's to state: whether any call takes a bare query as its argument (`query_arguments`), whether a hex string holds whole bytes (`hex_strings`), and which quantifiers may follow a set operator (`operator_quantifiers`; in SQLite `ALL` follows `UNION` alone). Hook kinds are numbered after the dialect's private kinds and named after the hook's type.

Where the code is today (M20-12). `SyntaxHook`, `ParserApi` and `Expectation` are in the parser, and a hook is lent the parser itself: `ParserApi` holds it for the length of the construct, and the hook's `Reported` carries the `ParseError` it failed with. The engine holds no SQL words. ANSI is a dialect in `chronicle_dialects::ansi`, one hook per construct, each a public type; no built-in dialect extends it (D74). Postgres extends nothing (M20-30): it is a folder that states its words, each with the places where it is a name, its operator levels and its types, and registers `ansi`'s hooks where it has every form and its own where it does not. SQLite extends nothing either (M20-28): `sqlite.rs` states its data, and it registers `ansi`'s hooks where it has every form and its own, in `sqlite/`, where it does not (D74). Snowflake extends nothing either (M20-30): `snowflake.rs` states its lexing and lists its constructs, and `snowflake/` holds its words, operator levels, types and own hooks, from its documentation; no database has checked it. Its `QUALIFY` and `@stage` still go through the `Rule` interpreter, so a slot holds a rule or a hook, and Snowflake is built in two steps, until M20-03 ports them and deletes it. The place after a star is not built yet; M20-03 adds it with Snowflake's `EXCLUDE`. ANSI's words are its own data in `chronicle-dialects/src/ansi/` (M20-27): the non-reserved words of SQL:2023, and the few words outside the standard its forms need. The only word list in `chronicle-language` is the vocabulary, `Keyword`. A hook of `ansi` that names a word `ansi` does not declare does not compile.

### Operator precedence

The ANSI operator table, loosest first. The Pratt parser reads binding powers from the dialect; no operator is written in the parser. A dialect places a level relative to another (tighter or looser), never by number (D73).

| Level | Assoc | Operators |
|---|---|---|
| `or` | left | `OR` |
| `and` | left | `AND` |
| `not` | right | prefix `NOT` |
| `is` | left | postfix `IS [NOT] NULL`, `IS [NOT] TRUE/FALSE/UNKNOWN`; infix `IS [NOT] DISTINCT FROM` |
| `comparison` | none | `=` `<>` `!=` `<` `<=` `>` `>=` |
| `predicate` | none | `[NOT] IN`, `[NOT] SIMILAR TO`, `[NOT] LIKE [ESCAPE ..]`, `[NOT] BETWEEN .. AND ..` |
| `additive` | left | `+` `-` `\|\|` |
| `multiplicative` | left | `*` `/` `%` |
| `unary` | right | prefix `+` `-` |
| `cast` | left | infix `::` (right side is a type) |

So `NOT a = b` is `NOT (a = b)`, `a = b IS NULL` is `(a = b) IS NULL`, `a + 1 IN (2)` is `(a + 1) IN (2)`, and `a < b < c` is an error (`NonAssociativeOperator`). `INTERSECT` binds tighter than `UNION` and `EXCEPT`, all left-associative. Lexically, comments come before `-` and `/`, the longest operator first, and exponents before `+`/`-`.

### Names (D75, D77)

A dialect says how unquoted names fold (upper, lower or none, ASCII only). Equality reads folded parts, so two spellings of one name are equal; quoted names keep their exact text. Quoting is a dialect rule: one part, or a dotted path in one quote as BigQuery's `` `project.dataset.table` ``; identifier quote characters and subscripts are too. Names are shown as written, and suggestions use the dialect's quoting. Unknown-name help searches the same schema, then the same catalog, then anywhere, and never suggests a name the dialect cannot write.

### Where dialects live (D74)

A dialect is not limited to one file. Built-in dialects live in `chronicle-dialects`, each as its own module, usually a folder, written against `chronicle-authoring`; a large one may become its own crate. ANSI and Postgres are folders; SQLite and Snowflake are each a file with a folder:

```text
chronicle-dialects/src/
  lib.rs, registry.rs   name → fn() -> Dialect
  ansi/                 ANSI, a dialect like the others and no base for them: its data (lexical, words,
                        types, operators) and one public hook type per construct
  postgres/             a dialect that extends nothing: its data (words, operators, types) and its own hooks; lowering and functions to come
  snowflake.rs, snowflake/  a dialect that extends nothing, from its documentation alone: nothing has verified it
  sqlite.rs, sqlite/    a dialect that extends nothing; the example to copy
chronicle-dialects/tests/  ANSI's grammar tests (grammar/), Postgres's (postgres/, postgres_rules.rs), SQLite's (sqlite.rs), Snowflake's (snowflake_rules.rs), each dialect's fixture and the lists of D86 (lists/)
chronicle-dialects/checks/ compares Postgres and SQLite with their databases; run by hand
```

A built-in and a user's dialect are written against the same API: built-ins import `chronicle_authoring`, a user's dialect, most likely its own crate, imports the same items through `chronicle`'s re-export. `chronicle-dialects` depends on `chronicle-authoring`, never the reverse, so the parser knows no particular dialect, and `chronicle` can sit above the built-ins.

### Your own dialect without a release

| Option | How | Cost |
|---|---|---|
| **B. Custom binary (first)** | a `main` that passes `Registry::builtin().with(acme::dialect())?` to `chronicle_cli::run`; the binary takes `--dialect acme` and otherwise behaves as `chronicle` | the user manages the build |
| C. Library | the user's program depends on `chronicle` and passes the dialect directly | for tools, not the CLI |
| A. Build on demand (later) | `chronicle --custom ./acme.rs` generates a cached cargo project with Chronicle at the CLI's exact version for a single-file dialect, builds it once and runs it; it also accepts a binary built by option B from a dialect crate | needs a Rust toolchain and Chronicle's crates; a full first compile; if anything is missing it says which and points at B |
| D. Dynamic loading or WebAssembly | load compiled dialects at run time | rejected for now: Rust has no stable ABI, and WebAssembly makes every hook cross a sandbox |

`Registry::with` refuses a name that is already registered, ignoring ASCII case, with a `DuplicateDialect` naming the clash. `run` takes a finished `Registry`, so the binary's own `main` returns that error. The crate `acme-dialect`, a test-only crate that is not part of Chronicle, is a working example: it depends only on `chronicle` and `chronicle-cli`.

B and C come first; A after several built-in dialects exist and the authoring workflow has been used. A dialect with several files, dependencies or tests, which most will have, is a crate building its own binary through option B; Chronicle never builds a user's crate. A dialect can be upstreamed later as a module of `chronicle-dialects` or kept as its own crate.

### Function bodies and dynamic SQL (D80, D81)

`LANGUAGE sql` and `BEGIN ATOMIC` bodies are parsed and bound as SQL; procedural bodies are one unchecked unit for now; other languages are opaque. A constant `EXECUTE` string is an embedded source with mapped spans, `?`/`$n` matched to `USING` arguments; constant parts joined with run-time parts are checked with placeholders; a bare variable is unchecked.

## Identity

### Two identities

- **Inside one run:** typed ids (`RelationId`, `ColumnId`, `LocalId`) index the semantic model's arena, so lookups compare numbers. Ids never leave their run and are obtained only from the model that owns them; an id carries its model's brand, so one from another model is a `ForeignId` error, never another object's key.
- **Across runs:** every definition stores an `ObjectKey`. The model converts both ways: `key(id)` and `lookup(key)`, which returns `Found`, `Ambiguous` (one key held by several definitions) or `NotFound`, never panicking.

### `ObjectKey` is always fully qualified

A relation name has three levels: catalog, schema and table (a database in Postgres and Snowflake, a project and dataset in BigQuery). A written name fills levels from the right, and the rest come from the layered resolution context (D48): the engine's context in the environment, the folder rule, the file header, then `SET search_path`, `USE` or setting-changing `PRAGMA` in file order. No level is left to the session. A level the context does not state makes the reference `Unknown(NoSource)` with the fix "state the search path" (D46); schemas such as `public` are never assumed (D50). More parts than the dialect allows is a parse error where the dialect holds its grammar to them (`NameDepth`, as SQLite does), else the bind error `TooManyNameParts`.

Unquoted parts are folded with the dialect's rule and quoted parts kept exact (D75). A temporary table's key includes its file (D79).

```rust
enum ObjectKey {
    Relation { catalog: Name, schema: Name, name: Name },
    Column { of: Box<ObjectKey>, name: ColumnName },   // of a relation or a local step
    Local { owner: Owner, path: Vec<Segment> },        // CTEs and subqueries
}
enum Owner { Relation(/* catalog, schema, name */), File { path: ProjectPath, query: u32 } }
enum Segment { Cte(Name), Subquery(Name), UnnamedSubquery(u32) }
enum ColumnName { Named(Name), Position(u32) }
```

The code today still has `Qualifier::SessionDefault` for unstated levels; D48 removes it.

### Local steps and unnamed parts

A CTE is keyed by the object containing it, so view `revenue`'s CTE `paid_orders` is `revenue / paid_orders`, and a nested `WITH` adds segments. A bare `SELECT` defines no object, so its owner is the file plus the query's position. Three parts have no name: a subquery without an alias, an output column without a name (`SELECT a + b`) and a query's position in a bare file; their keys use positions.

Fingerprints (hashes of the owned AST that ignore spans, deterministic and versioned) are built on top from public visitors and `ObjectKey`s (D24), not stored in the key. `chronicle-inspect` matches two states by key first, then whatever is left by fingerprint, and reports those pairs as "matched by content" (D37). A lint suggests naming unnamed subqueries and columns so a project can move to purely name-based keys.

Rejected: names everywhere with no ids (every lookup compares names); the fingerprint as the key (any edit becomes a removal plus an addition); position only with no fingerprint (inserting a subquery reshuffles everything after it).

## Certainty in practice

D10 is the model; this is how it shows in the API.

- **`Certain<T>`** holds `Known(T)`, `Unknown(Reason)` or `Conflicting(Vec<(T, Source)>)`. It is `#[must_use]` and has no shortcut that turns an unknown into a value; sets are `Complete` or `AtLeast`, and facts can be partial with certainty per part.
- **Reasons are typed** (`SyntaxError { at }`, `NoSource`, `IncompleteSource`, `SessionSetting`, `NotChecked`, `DependsOn(root)`) and each names who can fix it: the user, the core, or a dialect or extension author.
- **Propagation is automatic.** A fact computed from an unknown is `Unknown(DependsOn(root))`, so a summary reports one root cause instead of a cascade (D9). Dependents of a conflict point at the conflict.
- **Syntax errors taint** (D9): what a broken statement does define is recorded as tainted, independent parts are checked fully, and the run still fails on the syntax error.
- **Explain**: any fact's derivation can be shown, including which layer of the resolution context filled each name level (the CLI; language-server hover).
- **Friction**: actionable unknowns are warnings with fixes; Chronicle's own unknowns (`NotChecked`) are counted by construct as backlog; coverage is reported as its own number.

## Catalog

The catalog builds on semantic models (D30): it is the store of facts about named objects per environment, keyed by `ObjectKey`, each fact with certainty, provenance and time.

### Object kinds (D11)

Core kinds are implemented once: schema; relation (table, view, materialised view, external, temporary); column (ordinal, type name, nullability, default, generated or identity, collation); type (D6); constraint (D7); function and operator (signatures, volatility, null behaviour, and for table functions output columns and row behaviour, D23); sequence; index; partitioning and clustering keys as relation properties. Dialects add kinds (stage, stream, policy) with the same tooling and bind core kinds to their spelling (a BigQuery dataset is a schema). Dialect built-ins are catalog entries with *built in* provenance.

### Property definitions (D30)

Which facts exist is set by property definitions, written through one extension mechanism by the catalog, dialects and end users. A definition says:

- what the property is: name, value type, the object kinds it applies to;
- how values compare (D25): types as resolved types, expressions by meaning equality;
- whether it is sensitive (never committed, D33);
- how it is obtained: **derived** from semantic models (columns, nullability, lineage) or **retrieved** through a per-dialect hook that generates the engine query (row counts, `oid`, Time Travel retention, applied migrations).

The catalog ships the schema definitions and the common statistics definitions (row count, null fraction, distinct count, most common value frequencies, partition sizes; D16). Statistics are aggregates only; minimum, maximum and histogram bounds only on request and marked sensitive. Rules that use them live in `chronicle-lint`.

### Lineage properties (D26)

*Depends on* (object level), *derived from* (per column; value or filter-only) and *written by* (per column, one entry per write statement), each with certainty and inferred provenance, kept apart from *references* (constraints). Bare queries define no object, so their lineage stays in their semantic model. The core offers lookup by key, iteration and one step up- or downstream; full walks are queries in `chronicle-inspect`.

### Statement properties (D64)

Dialects declare, per engine version, whether a statement rewrites the table, the lock it takes and whether it can run in a transaction. The core stores these without interpreting them; the operational rule family reads them.

### `SchemaChange`

The catalog owns every variant (create, alter, drop, rename, replace for every kind) and applies them. Within a file, statements apply top to bottom; between project files order never matters (D79), which is why a project file that changes an object it does not define gets a correctness finding and the change is not applied (D89). Migrations apply in their tool's order (D88). `SchemaChange` carries no data-effect field; data safety is judged on top (D62).

### Views (D13)

A view is a name, optional column names, a body, derived output columns, dependencies, check option and updatability; a materialised view adds a stored result and freshness. The dialect adds a re-resolution policy (follow identity, re-resolve and must match, or re-resolve and evolve) and a drop policy (refuse, cascade, or invalid with the cause recorded). Expansion of `*` in a view body follows the re-resolution policy (D42).

### Conflicts

`Conflicting` is for disagreement between sources of the same kind inside one environment: two refreshes that disagree, a schema dump and a refresh (D87), or two project files defining one object differently (which is also a correctness error naming both, D34). Optional per-environment source precedence settles a conflict and leaves the losing value visible (D10). Disagreement between observed and intended sources is never a conflict; comparison reports it as pending or drift (D34).

## Project description

One `chronicle.toml` at the project root (D52). It will change as Chronicle's capabilities firm up; there is no compatibility promise before the first release.

```toml
[project]
name = "analytics"
default_env = "dev"                        # used when --env is not given (D49)
state_file = "chronicle-state/"            # where the tagged state file is read from (D37)

[[upstream]]                               # projects this one reads from (D51)
name = "ingest"
path = "../ingest"                         # built from its own files; its findings are not reported

[[upstream]]
name = "ml"
declarations = "upstream/ml/"              # published declaration SQL, committed, refreshed explicitly

[[files]]                                  # folder rules: the most specific wins (D47)
path = "models/**"
engine = "warehouse"

[[files]]
path = "models/finance/**"
engine = "warehouse"
search_path = ["finance", "shared"]        # the folder layer of the resolution context (D48)

[[files]]
path = "migrations/**"
engine = "warehouse"
migrations = "flyway"                      # a migration sequence (D54)

[[files]]
path = "jobs/spark/**"
engine = "lake"

[env.dev]
data_group = "dev-data"                    # statistics compared only within a group (D36)

[env.dev.engines.warehouse]
dialect = "postgres"
version = "16"
database = "analytics_dev"
search_path = ["analytics"]                # stated; `public` is never assumed (D50)
placeholders = { schema = "analytics" }    # migration placeholder values (D57)

[env.dev.engines.warehouse.source]         # ingestion (D31); generated files go to sources/dev/warehouse/ (D32)
connection = { method = "postgres-url", url_from_env = "DEV_PG_URL" }   # names a variable, never a secret
scope = ["raw", "analytics"]
properties = ["columns", "constraints", "row_count", "applied_migrations"]

[env.dev.engines.lake]
dialect = "spark"
version = "3.5"
catalog = "dev_lake"
search_path = ["bronze"]

[env.prod]
data_group = "production"

[env.prod.engines.warehouse]
dialect = "postgres"
version = "16"
database = "analytics"
search_path = ["analytics"]
placeholders = { schema = "analytics" }

[env.prod.engines.warehouse.source]
connection = { method = "postgres-url", url_from_env = "PROD_PG_URL" }
scope = ["raw", "analytics"]
properties = ["columns", "constraints", "row_count", "oid", "applied_migrations"]   # oid: observed renames (D39)

[rules]                                    # project-wide levels (D8, D53)
"habits" = "warn"
"data-safety" = "error"
"habits.select-star" = "off"
```

How it is read:

- **Environments** (D46) are named places the SQL runs; each declares engines with a dialect, a version where it matters and a stated resolution context, plus a data group and sources. No credentials: a connection names how to obtain them.
- **Folder rules** (D47) assign files to engines; a header comment (`-- chronicle: engine=lake`) overrides and is read before a dialect is chosen. A file matching no rule is read as ANSI SQL, and its outside names are `Unknown(NoSource)` with "assign this file to an engine".
- **The resolution context is layered** (D48): environment, folder rule, header, then statements in file order; every resolved name is stored fully qualified.
- **One environment per run** (D49): `--env` or `default_env`; with neither the run stops. Every finding names its environment.
- **Built-in schemas** (D50): dialects declare the schemas an engine always searches (Postgres `pg_catalog`); schemas that merely exist by default are never assumed.
- **Upstream projects** (D51) fill only names this project does not define; two projects defining one key is a project-description error.
- **Elsewhere** (D53): acceptances are comments next to the SQL (`-- chronicle: expect(habits.select-star, reason = "...")`); assertions are SQL files with an asserted header and a reason, with only what SQL cannot say (a rename) in `chronicle.toml`; the baseline is its own generated file.

### References across engines (D61)

Declared in the environment, interpreted by dialect hooks:

```toml
[env.prod.engines.trino]
dialect = "trino"
catalogs = { postgres = "warehouse", hive = "lake" }   # Trino's catalog names → engines
```

- **Federated catalogs:** resolving `postgres.public.orders` from Trino SQL finds `warehouse`'s object, its types seen through the querying dialect's per-connector type mapping (cast-like declarations, D5).
- **SQL inside a string** (BigQuery `EXTERNAL_QUERY('my-pg-connection', '...')`): the environment maps the connection to an engine, the function's hook declares the argument as SQL for it, and Chronicle binds it as an embedded source with mapped spans; a non-literal string is `Unknown(NotChecked)`.
- **Shared metastores** (Spark and Hive): the environment declares a shared catalog.

Undeclared cross-engine names are `Unknown(NoSource)` with a fix.

## Sources and ingestion

### Everything arrives as SQL (D29)

An object the project does not define reaches Chronicle as declaration SQL (`CREATE TABLE raw.orders (...)`), read like any project file. Binding reads only semantic models, so there is one path for every object and nothing under binding knows where a definition came from.

| Source | Kind | Where it lives |
|---|---|---|
| project SQL, models | intended | the project's files |
| migrations | intended | files under a `migrations` folder rule |
| generated declarations | observed | a fixed folder per environment and engine, committed (D32) |
| schema dumps | observed | committed dump files declared per environment and engine (D87) |
| upstream declarations | observed | the upstream project's published folder (D51) |
| assertions | asserted | SQL files with an asserted header and a reason (D53) |

Binding uses the intended definition when the project defines an object and observed ones only otherwise (D34).

### Ingestion (D31 to D33)

1. The user declares, per environment and engine, a source: connection method, scope and properties to fetch.
2. The catalog generates the retrieval queries in the engine's dialect from the property definitions; only defined properties are fetched.
3. The queries run through `chronicle-connect`, or are written out for someone with access to run (the offline route), whose results come back as JSON or Parquet (D60).
4. The catalog writes declaration SQL with a header (source, environment, engine, time, completeness) and stores property values in a local cache with provenance and time.

Declarations are committed and regenerated only by the explicit refresh command, because the repository and the databases evolve separately; CI works offline, and drift shows as the diff of a refresh. Property values are not committed unless their definition allows it, and sensitive ones never are.

`chronicle-connect` does transport only, refuses statements whose effect is a write, a schema change or a session change beyond what reading needs, and expects a read-only role (D65).

### Schema dumps (D87)

A committed `pg_dump --schema-only` or `structure.sql` is declared with the time it was taken and is `Complete` for the schemas it contains. The dialect's dump reader skips client meta-commands and `COPY ... FROM stdin` data, honours `SET` and `set_config('search_path', ...)`, applies `ADD CONSTRAINT`, `OWNED BY` and defaults, and treats access statements and comments as everywhere else (D15, D17). Refresh through a connector is preferred. Whether a dump can serve as a migration baseline is open (roadmap).

## Migrations

```text
 migrations/V1__init.sql ─┐
 migrations/V2__orders.sql ├─► chronicle-migrations ──► one logical source ──► base ──► catalog
 migrations/R__views.sql ──┘    order by tool rules      file boundaries reset      replay up to each step
                                 substitute placeholders  session state; mapped
                                 (values per environment)  spans to the originals
```

- **A sequence is a folder rule** with a `migrations` key naming the tool (D54); the tool sets naming and ordering, everything else is shared with other files, and one sequence targets one engine.
- **Ordering** (D88): by version (`V2` before `V10`), then top to bottom; Flyway `V`/`R`/`U`, `.up.sql`/`.down.sql` and dbmate sections are recognised; down and undo files are outside the forward sequence; repeatable migrations run after the versioned ones, in name order.
- **No session carry** (D55): each file starts from its folder rule and header.
- **`chronicle-migrations`** (D57) renders placeholders token by token with per-environment values, and hands the base the ordered files as one logical source with mapped spans. The base skips files under a `migrations` rule itself, so without the crate those objects are `Unknown(NoSource)` with "enable migrations".
- **Checks**: binding uses the base's in-file sequential state, so "a drop breaks an earlier view" is the core's ordinary check. In migrations, `CREATE OR REPLACE` of an existing object is a replace and a plain `CREATE` of one is an error. The crate's own rules cover checksums, missing or out-of-order versions and unfilled placeholders.
- **Applied migrations** (D56): read from the tool's history table at refresh. Drift is observed against the replay up to the last applied version; the remaining migrations are pending, each difference naming its migration.

## Checks

### The mechanism (D8)

One core mechanism: a rule trait, levels (off, warn, error), settings, findings with evidence and fixes, and counts. Correctness rules are core; the other families plug in from `chronicle-lint`:

| Family | Judges |
|---|---|
| correctness (core) | whether the SQL can be right: unknown names, type errors, `GROUP BY` validity, duplicate definitions (D34), schema changes outside migrations (D89) |
| habits | style and rerun safety, the full SQL:2023 reserved list (D82), reads of deprecated objects (D66) |
| data safety | certain loss, likely loss or rebuildable, through lineage (D62) |
| operational | rewrites and locks from statement properties; on by default for migration files only (D64) |
| statistics-based | join skew, cross-join size, scan estimate (D16) |
| security | injection patterns, `SECURITY DEFINER` without `search_path` (D15) |

Which family the deprecation rule and each other rule belongs to, and each rule's default level, are set when the rule is written.

Every rule has a stable name, a default level, fixes and evidence where possible. Levels can be switched for any rule, correctness included: `--allow` and `--deny` per rule or family in command-line order (last one wins), `--no-lint` hides habits, and `[rules]` in `chronicle.toml` sets project-wide levels. The model always records the underlying fact, the summary counts suppressed findings, and the exit code follows the chosen levels.

### Fixes

A fix edits files, never a database (D65). A rule can declare that its finding blocks fixes of a given kind on the same statement: a data-safety finding withholds fixes that would make a statement more silent, such as adding `IF EXISTS` to a data-losing drop, and says why (D63). Rerun-safety rules fire only where the dialect supports the guard.

### Living with findings

- **Acceptances**: `-- chronicle: expect(rule, reason = "...")` next to the SQL, like `#[expect]`; a stale one warns.
- **Baseline**: a generated, committed file of findings at adoption, burned down over time, never edited by hand (D60).
- **Ratchet**: CI fails on new actionable findings or unknowns against the baseline or the base branch.
- **Deprecation**: `-- chronicle: deprecated(reason = "...", use = "...")` next to a definition; every read warns, with `use` as the fix (D66).

## Comparison

`chronicle-inspect` compares two states through public API (D36): two environments, a local build and a state file, or observed and intended sources. Entries are per `ObjectKey` and property:

| Entry | Means |
|---|---|
| *only left* / *only right* | present on one side; needs the other side's set `Complete` (D40) |
| *changed* | both values, each with provenance |
| *not comparable* | an `Unknown` side, with the reason or the root |
| *pending* / *drift* | observed versus intended, explained by a repository change or not (D34) |

Schema and relationships, lineage included, are always compared; statistics only within a data group, across refreshes of one environment, or on request with a note (D36). The summary counts not-comparable entries by root cause and says "no differences" only when nothing is not comparable (D40).

### State files (D37)

Comparing against `main` never checks out a commit. CI writes a tagged state file at a stable point (Chronicle's full output for one commit, as Parquet tables, D60); the local side is rebuilt from the source set. The state file records its build identity (Chronicle version, every dialect and extension version, a hash of property definitions and settings), its commit as a string, time and completeness. A comparison refuses when build identities differ, names the part that differs, and offers two fixes: regenerate the state file from its commit with the current build, or run the matching version.

### Renames (D39)

A rename is a fact only from a rename statement, a stable engine identity seen under different names across refreshes (Postgres `oid`), or a user assertion. Otherwise the entries stay *only left* and *only right*, and `chronicle-inspect` may add a "possible rename" finding with confidence and evidence that says how to confirm it.

### Retirement (D66)

Orphans (observed, defined nowhere) are a labelled difference. Unused objects come from lineage across the project and its upstream and downstream projects, and from an opt-in `LastRead` property (a timestamp only).

## Formats

### Inputs (D58)

The core reads SQL text through the source set and `chronicle.toml`, nothing else. Other formats become SQL in crates on top, with mapped spans. dbt is checked through `target/run/`, the statements `dbt run` or `dbt build` executed: models arrive as definitions and incremental models as writes; errors point at the built file until a dbt adapter maps them back to Jinja. Until then a dbt model's materialisation is `Unknown` unless asserted (`-- chronicle: materialized = "snapshot"`, D67).

### Output (D59)

| `--format` | For | Shape |
|---|---|---|
| `text` (default) | people at a terminal | `rustc`-style: snippet, caret under the span, fix, colour |
| `json` | scripts | JSON Lines, one finding per line; the first line a header with build identity and format version |
| `parquet` | large projects | a file with one typed row per finding; build identity in the file's metadata |
| `sarif` | CI code scanning | SARIF 2.1.0; Chronicle's facts in property bags |
| `markdown` | pull requests | counts by level, family and root cause, top findings, comparison headline |

The same formats serve comparison output. Parquet was chosen over Arrow IPC, SQLite, DuckDB, Avro and CSV because projects of 20,000 files make JSON slow to read; it sits behind a `chronicle-cli` feature flag.

### Stored files (D60)

| File | Format | Reviewed? |
|---|---|---|
| declarations, assertions | SQL | yes |
| baseline | sorted JSON Lines, matched by rule, `ObjectKey` and position fingerprint, never line number | yes |
| state file | a folder of Parquet tables, build identity in each file's metadata | no |
| property cache | Parquet | no |
| offline query results | JSON or Parquet, produced by the generated queries | no |

## Boundaries

### Building a planner on Chronicle (D14)

Chronicle says what is true; an optimiser decides what is better. Chronicle does not implement a planner or optimiser, but someone building a new engine or dialect should be able to plan from Chronicle, the way DataFusion plans from sqlparser-rs's AST plus a catalog. The constraints that keep that possible:

1. **Nothing meaningful is lost in lowering** (see the owned AST above).
2. **The semantic model is complete and public**: ids for every definition and reference, a type for every expression, every query's output columns, the scope each name came from, implicit casts.
3. **Function and operator identity is resolved** to catalog signatures with volatility and null behaviour, so a planner maps calls to implementations without parsing names again.
4. **Dialect constructs are reachable**: core building blocks or `Extension` kinds that a dialect's planner handles and core code passes through.
5. **The operator tree is the starting point** a planner may use or ignore: logical, in SQL's order, unrewritten. Chronicle checks the well-formedness of any tree handed back.
6. **No planner in Chronicle**: no rewrite rules, cost model or planner hook in any crate. Chronicle does not prove two queries equivalent.
7. **Public, stable at the first release**: the owned AST, semantic model and catalog API are public, with visitors for every type; stability is promised from the first release, not before.

### Never changes a database (D65)

Chronicle checks, compares and plans schema changes; runners apply them. It never needs write credentials, `--fix` edits files only, and in CI it is the gate before the apply step.

### No amplification (D15)

Nothing Chronicle produces holds more than the repository; anything fetched is only what it needs. Access statements (`GRANT`, `REVOKE`, `CREATE POLICY`) are parsed, their names bound and policy bodies type-checked, but principals, privileges and ownership are not stored. Statistics are aggregates (D16), descriptions are never quoted in messages (D17), and literals in messages stay hidden (conventions.md).

## What we take from sqlparser-rs, DataFusion and dbt Fusion

**sqlparser-rs** (Apache DataFusion's SQL parser): one owned AST with `Visit`/`VisitMut`, `Display` back to SQL, spans on nodes, and a `Dialect` trait of `supports_*` flags plus parsing hooks.

| Take | Leave |
|---|---|
| an owned AST with equality, visitors and printing back to SQL | lossy parsing: no comments or whitespace, so no formatter or exact autofix |
| dialect grammar differences as Rust hooks, not an interpreted rule language | the AST as the union of every dialect, and `if dialect.supports_x()` through the parser |
| small differences as validated switches | stopping at the AST: no binder or types |

Its test corpus is a ratchet for Chronicle's parser (D86): `chronicle-benchmark`'s generated `corpus/upstream/accepted.txt` lists the cases Chronicle accepts. Chronicle's own Postgres corpus has the same ratchet beside it, `corpus/postgres_accepted.txt`, parsed with the Postgres dialect (M20-08). It holds 1,945 real-world statements from five public projects, frozen until M20 closes and split without Chronicle, on which M20's parse-rate floor is measured (M20-18); the benchmark's README records their sources and licences.

**DataFusion**: the model for a third-party planner on Chronicle (it plans from an AST plus a catalog). Chronicle does not copy its planner.

**dbt Fusion** (dbt's Rust engine): a full grammar per warehouse with type and function definitions per dialect, column-level lineage at compile time, whole-project static analysis without querying the warehouse, and one binary with a language server. Take: type and function catalogs per dialect, compile-time column lineage, whole-project analysis, one binary for CLI and language server. Leave: generated ANTLR grammars per warehouse (heavy, not lossless, hard to extend) and a full logical planner (Chronicle's lineage comes from its semantic model, D26, D28). Chronicle reads dbt's executed SQL in `target/run/`, not its project files (D58).
