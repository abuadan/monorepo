# M20-09 Groom the dialect layer: parser engine, language facts, authoring

Type: grilling
Status: resolved
Blocked by: chronicle-m20-base/02

## Goal

Decide what each crate in the dialect layer is for, before 03 ports the grammar. The output is a proposed decision that rewrites D73's picture of `Dialect` and amends D21, D43, D74 and the crate map (D27), plus the ticket changes. Questions are settled one at a time, in order; each answer is recorded below before the next is asked.

## Why

Building the `SyntaxHook` tracer (02) showed the current split does not hold:

- `chronicle-dialect` holds two different things: **language facts** every layer reads (words, lexing options, name rules, type spellings) and **grammar** only the parser uses (rules, clause slots, operator levels, extensions, hooks). The grammar half forced `HookEngine`, `hook::run` and `ErrorId` to be public, so the parser in another crate can drive hooks defined below it.
- Above the parser, `views`, `catalog` and `binder` depend on `chronicle-dialect` without the parser (their `chronicle-parser` dependency is dev-only), and read only facts: `fold`, `quoted_name`, `default_schema`, `name_parts`, `is_reserved_as_name`, `lexical` quotes, `data_types`.
- `chronicle-ast` uses the parser for `Parse` (lasting), `added_constructs` and `DialectForm` (a stand-in for lowering hooks until 07; `DialectForm` leaks into the AST's public `NotCheckedReason`), and `QuotedName` (a fact).
- design.md's `Dialect` holds parts for three layers (`syntax`, `lower`, `builtins: Vec<CatalogEntry>`) in one struct at the bottom, which cannot work once lowering hooks need AST types and built-ins catalog types.

How others do it: sqlparser-rs keeps the dialect trait and the parser in one crate, so hooks take `&mut Parser`; sqlglot subclasses the parser per dialect; DataFusion keeps meaning out of the parser (`ExprPlanner`, `TypePlanner`, `RelationPlanner`, registered on the session). None parses without a dialect value.

## Decided so far

- **ANSI is a dialect assembled over the parser engine**, written with the same API as every other dialect (design.md requirement 3).
- **`chronicle-authoring` is the toolkit for defining a dialect**: everything a SQL author needs for the CST, the owned AST and what binding needs, not a list of re-exports.
- **Catalog, binder, migrations and the rest build on top** of what authoring defines.

## Questions, in order

1. **The parser engine**: what it owns once it knows no SQL words, and what it offers hooks. *(open, below)*
2. **Language facts**: what they are (words, lexing, names, types, binding options) and which crate holds them.
3. **Code or declaration**: confirm "a dialect part is code only if every type its API uses sits at or below authoring" (syntax and lowering are code; binding needs and built-ins are declarations).
4. **Binding**: options and `Extension` declarations only (D21 kept), or more.
5. **Built-ins**: where the shared signature type lives, and how computed return types are expressed.
6. **Dialect object kinds** (D11: stage, stream, policy): now or deferred.
7. **Assembly**: the `Dialect` type in authoring, how each layer receives its part, how `parse` and lowering are called, and what replaces `Dialect::ansi()` in crates below authoring.
8. **Ticket impact**: what 02 keeps, how 03 splits, the ANSI port, 07, M23.

## Q1 The parser engine

### Where ANSI lives today

| Part | Where | Size | Becomes |
|---|---|---|---|
| Skeleton: statement list, `WITH` and set operations, `SELECT` and its list, `FROM`, expression primaries, names, data types | `chronicle-parser/src/grammar/{statement,query,select,from,expr,name}.rs` | ~1,000 lines; 7 keywords (`SELECT`, `WITH`, `RECURSIVE`, `DISTINCT`, `ALL`, `AS`, `FROM`) | ANSI hooks, or engine building blocks (Q1c) |
| Rules: `CAST`, `CASE`, `EXTRACT` and other forms; joins; `WHERE` to `LIMIT`; `INSERT`, `UPDATE`, `DELETE`, `MERGE`, `CREATE`, `ALTER`, `DROP` | `chronicle-dialect/src/spec.rs` (`core_forms`, `core_joins`, `core_statements`, `CoreClause::grammar`) | ~500 lines of rule data | ANSI hooks (03 deletes the rule language anyway) |
| Tables: operator levels, set operators, type spellings | `operators.rs`, `type_catalog.rs` | data | stay data (D73) |
| Machinery: cursor, events, recovery, dispatch, slot order, Pratt loop | `parser.rs`, `grammar/engine.rs`, parts of `expr.rs` and `query.rs` | ~1,500 lines | the engine |

So ANSI is already mostly a dialect, written in the rule language 03 deletes.

### Proposed definition

The **parser engine** turns a dialect's tokens into a lossless CST using that dialect's grammar, and gives every hook the same guarantees: progress, balanced events, exact spans, recovery at known starts, bounded nesting. It contains no SQL words. It cannot parse without a dialect, because lexing, reserved words and precedence all come from one.

### Sub-questions

**Q1a. What the engine owns.** Proposed: the token cursor and lookahead; events and the tree; error construction and spans (R8) and `Expectation`; recovery (the guard modes and their stop sets, built from the dialect's dispatch tables); the nesting limit; dispatch by first words (longest match, partial choice); the slot engine (ordered clause slots, duplicate and order checks); the Pratt loop driven by the operator table; set-operation precedence driven by the set-operator table; the statement list and `;`.
*Open*: is the statement list with `;` engine or grammar? (Some engines use other separators, such as `GO` in T-SQL.)

**Q1b. The places a dialect extends.** Proposed: statement; clause slot; expression atom and prefix form; infix and postfix (table first, hook only where the table cannot express it); table factor; join; query term (`SELECT`, `VALUES`, `( query )`).
*Open*: slots belong to a construct (`SELECT`'s clauses). If ANSI's `SELECT` is a hook, other dialects add clauses to *its* slot set. Proposal: a slot set is keyed by the hook type that owns it (`.clause::<AnsiSelect>(Qualify, After(Having))`), with no names.

**Q1c. Building blocks.** Hooks need to call "parse an expression", "parse a query", "parse a name path", "parse a data type". Proposed: these are engine *entry points whose content the dialect supplies*. `p.expr()` runs the Pratt loop over the dialect's operator table and atom hooks; `p.query()` dispatches the dialect's query-term hooks and set operators; `p.name_path()` uses the name facts; `p.data_type()` uses the type spellings. The engine owns the call; the dialect owns what it accepts.

**Q1d. Core node kinds.** ANSI's hooks must emit core kinds (`Select`, `Query`, `WhereClause`), because views and lowering read them; that also lets Postgres spell a core construct differently and still lower for free (D43). So `ParserApi` emits core kinds as well as `p.node::<H>()`.
*Open*: who guarantees a core node's shape? Options: (i) a shape contract per core kind, checked by the conformance harness on every dialect; (ii) typed builders per core kind in `ParserApi`, so a hook cannot build a wrong shape; (iii) nothing: a wrong shape makes views return `None` and lowering reports `NotChecked`. Recommendation: (i) now, (ii) only if (i) catches real mistakes.

**Q1e. Where `ParserApi` and `SyntaxHook` live.** If grammar moves into the parser crate (the language facts stay below it, Q2), the hook trait and `ParserApi` live with the engine, `ParserApi` wraps `&mut Parser` directly, and `HookEngine`, `hook::run` and `ErrorId` are deleted. Authoring re-exports them and adds helpers on top (Q7).

### Answer

Settled 14 December 2026.

- **Q1a** The engine owns the token cursor and lookahead, events and the tree, error construction and spans (R8) and `Expectation`, recovery, the nesting limit, dispatch by first words, the slot engine, the Pratt loop over the operator table and set-operation precedence over the set-operator table. **The statement list is grammar, not engine**: the dialect's grammar says how a file is a list of statements and how each one ends, and separators and terminators are typed values a dialect enables (`;` in ANSI; a `GO` batch separator can be enabled for T-SQL). The engine builds its recovery stop set from them.
- **Q1b** Agreed. The places: statement, clause slot, expression atom and prefix form, infix and postfix (table first, hook only where the table cannot express it), table factor, join, query term. A slot set is keyed by the hook type that owns it (`.clause::<AnsiSelect>(Qualify, After(Having))`), with no names.
- **Q1c** Agreed. `p.expr()`, `p.query()`, `p.name_path()` and `p.data_type()` are engine entry points whose content the dialect supplies.
- **Q1d** Agreed. Hooks emit core kinds as well as `p.node::<H>()`. A core node's shape is guaranteed by a shape contract per core kind, checked by the conformance harness over every dialect.
- **Q1e** Agreed. `SyntaxHook` and `ParserApi` live with the engine in the parser crate; `ParserApi` wraps `&mut Parser`; `HookEngine`, `hook::run` and `ErrorId` are deleted; authoring re-exports them and builds helpers on top.

## Q2 Language facts

Correction to "Why": `catalog` and `binder` do not use the parser directly, but both depend on `chronicle-ast`, which depends on `chronicle-parser`. Counting indirect dependencies, **only `chronicle-views` is free of the parser** (`cargo tree -e normal`). So no layer today needs facts *without* the parser in its build; views is the one crate that would gain a parser dependency if the facts moved into it.

### What counts as a fact

A fact is a property of the language that more than the parser reads. Grammar is what only the parser reads.

| Fact | Today | Read by |
|---|---|---|
| Lexical options: identifier quotes, subscripts, escapes, nested comments, string prefixes, parameters, dollar quotes | `LexicalConfig` in `chronicle-lexer` | lexer; binder (quote for suggestions) |
| Words: reserved, non-reserved, reserved as a name; the SQL:2023 keyword list | `chronicle-dialect` (`keywords`, `Dialect::keyword_class`, `is_reserved_as_name`) | parser; binder (whether a suggestion needs quotes) |
| Name rules: folding, quoted paths, name parts (D75) | `chronicle-dialect` (`fold`, `quoted_name`, `name_parts`) | lowering, catalog, binder |
| Type spellings: spelling to logical type | `chronicle-dialect` (`TypeSpec`, `data_types`) | parser (`p.data_type()`), views |
| Binding options: alias visibility, `GROUP BY ALL`, struct path before `table.column`, searched schemas (D50) | not yet | binder (Q4) |
| Vocabulary: `Word`, `Symbol`, `Keyword`, `Name` | `chronicle-dialect` | everything that names a word or symbol |
| Identity: the dialect's name | `Dialect::name` | lowering (`NotChecked` reasons), output |

Not facts: operator levels and set operators (only the parser's Pratt loop and set-operation precedence read them; they are grammar tables), clause slots, forms, hooks. `default_schema` is removed in M21-03 (D50).

### Q2a Where the facts live

| Option | For | Against |
|---|---|---|
| **A. A small crate below the parser**: `chronicle-dialect` shrinks to vocabulary and facts (its grammar half moves into the parser, Q1e) | The parser stays an engine that is *given* words and rules, matching Q1's definition; views stays free of the parser; the SQL vocabulary has one home every layer can name | One crate more than B; its name needs settling (Q7), since "dialect" would then mean only part of a dialect |
| **B. Facts inside the parser crate** (`chronicle_parser::facts`) | One crate fewer; every layer but views links the parser anyway | Name folding for the binder comes from "the parser"; views gains a parser dependency for type spellings; the parser crate is no longer "the engine" |

Recommendation: **A**. It is the line Q1 already drew (engine below, words and rules given to it), and it costs only a rename.

### Q2b The shape of the facts

| Option | For | Against |
|---|---|---|
| **One `Facts` value** passed everywhere | Simple to pass | Every layer sees everything; a change to type spellings touches the binder's input |
| **Separate validated types per concern**: `Words`, `NameRules`, `TypeSpellings`, `BindingOptions` (validated once, R5), grouped for assembly | Each layer takes only its part (`&NameRules` for the binder), which is what Q7 needs; tests build one part without the rest | More types |

Recommendation: **separate types**, grouped for assembly in authoring (Q7).

### Why the facts cannot be defined in authoring

The readers of facts (lexer, parser engine, views, lowering) sit below authoring, and authoring depends on the parser and the AST. Facts *defined* in authoring would make the parser depend on authoring: a cycle, or the `HookEngine` inversion again. Each layer defining the facts it reads instead scatters one concept over four crates, and some facts have several readers (name rules: lowering, catalog, binder). So the split is: the facts crate holds the fact **types and vocabulary**; authoring holds the **builder** that fills and validates them, and re-exports the types, so an author works in authoring alone.

### Answer

- **Q2b** Agreed (14 December 2026): separate validated types per concern (`Words`, `NameRules`, `TypeSpellings`, `BindingOptions`), grouped for assembly in authoring.
- **Q2a** Agreed (14 December 2026): option A. A small facts crate below the parser holds the fact types and the SQL vocabulary; `chronicle-dialect` shrinks to it once its grammar half moves into the parser. Authoring holds the builder and re-exports the types. The crate's name is settled in Q7.

## Q3 Code or declaration

### The rule

> A dialect part may be **code** (a trait a dialect implements) only if every type in that trait's signature is defined at or below authoring. Otherwise it is a **declaration**: data that authoring defines and a layer above reads.

Who *calls* the code does not matter: a layer above authoring may call a trait authoring defines, because it depends on authoring. What matters is what the code must *see*. A trait whose signature needs a type from above authoring would force that type down, or bring back the `HookEngine` inversion.

### Applied to each part of a dialect

| Part | Signature needs | Defined at | Form |
|---|---|---|---|
| Syntax (Q1) | `ParserApi`, `SyntaxKind`, `Expectation` | parser, syntax | **code**: `SyntaxHook` |
| Lowering (07) | the CST views, owned AST types, a lowering context | views, ast | **code**: `LowerHook` |
| Facts (Q2) | vocabulary | facts crate | **data** |
| Operator levels, set operators, type spellings | vocabulary | facts crate, parser | **data** (D73 tables) |
| Binding needs of an `Extension` (D23): inputs, output columns and their derivation, names added to scope, row behaviour | binder scopes, semantic model | binder | **declaration** |
| Statement effects (D23): read, write, schema change, session change | catalog `SchemaChange`, binder | catalog, binder | **declaration** |
| Built-in functions and operators: signatures, volatility, null behaviour, table-function output columns | `chronicle-types` | types | **declaration** |
| Computed return types (`COALESCE`, `ARRAY_AGG(x)`) | `chronicle-types` only | types | **code allowed** (Q3b) |
| Casts and literal validation (D5) | `chronicle-types` | types | **declaration**, or code over types only |
| Searched schemas (D50), binding options | vocabulary, names | facts crate | **data** |

### Q3a Confirm the rule

Including the refinement: the caller may sit anywhere above authoring; only the signature's types must sit at or below it.

### Q3b How code below the binder says "don't know"

A return-type rule can fail to decide (`COALESCE` over arguments of unknown type). The certainty types (`Known`, `Unknown(reason)`, `Conflicting`, D10) belong to the binder and catalog, above authoring.

| Option | For | Against |
|---|---|---|
| **The rule returns `Result<DataType, Undetermined>`**, with a small reason enum defined in authoring; the binder wraps it into D10 certainty, owned by the dialect | D10 stays in the binder; the rule's contract is small and testable without a catalog | A second, smaller vocabulary for "unknown" |
| Move the D10 certainty types below authoring | One vocabulary | Certainty is a binder and catalog concept (D10, D30); moving it down drags propagation rules into the base |

Recommendation: **`Result<DataType, Undetermined>`**.

### Q3c When a declaration cannot say it

Some constructs need more than a declaration can say. BigQuery's `ML.PREDICT(MODEL m, TABLE t)` returns the model's output columns, which needs a catalog lookup, a type above authoring.

| Option | For | Against |
|---|---|---|
| **No code escape hatch**: what the declaration cannot express is `Unknown(NotChecked)`, owned by the dialect and counted (D23, R15); the declaration vocabulary grows when a real case needs it ("outputs: the columns of argument N, plus these") | Keeps D21 and the rule intact; every gap is visible and counted | Some constructs stay unchecked until the vocabulary grows |
| A code hook with a restricted catalog view defined in authoring | Handles any case | Puts a catalog interface below authoring, which is the inversion again |

Recommendation: **no escape hatch**.

### Answer

Agreed (14 December 2026): the rule (Q3a), including that the caller may sit anywhere above authoring and only the signature's types must sit at or below it; computed rules return `Result<DataType, Undetermined>` and the binder wraps that into D10 certainty owned by the dialect (Q3b); no code escape hatch, so what a declaration cannot say is `Unknown(NotChecked)`, owned by the dialect and counted, and the declaration vocabulary grows by real cases (Q3c).

## Q4 Binding

### How a dialect can affect binding

Dialects really do bind ordinary SQL differently. What matters is the route each difference takes to the one binder.

| Route | How a dialect says it | Consistent with D21 | Examples |
|---|---|---|---|
| **Core building block** the dialect opts into (D23) | its syntax lowers to a construct the binder already knows | yes | `QUALIFY`, `PIVOT`, `GROUP BY ALL`, `* EXCLUDE (..)`, `LATERAL` |
| **Binding option** (a fact, Q2) | data the one binder reads | yes; D75 and D50 already work this way | where a select-list alias is visible, ordinals in `GROUP BY`, how `a.b` resolves, searched schemas |
| **`Extension` declaration** (D23, Q3) | what a construct with no building block needs | yes | `@stage`, `COPY` |
| **Binding hook** | code inside the binder | **no** | a dialect replacing name resolution |

The code today already keeps to the first three: `chronicle-binder` reads `name_parts`, `fold`, `lexical().identifier_quotes` and `default_schema`, and uses `Dialect::name` only as a label in messages. It never branches on which dialect it has.

### Q4a Keep D21

A dialect affects binding only through core building blocks it opts into, binding options, and `Extension` declarations. No binding hooks. A new difference is classified by one test: *is it a construct (building block or `Extension`), or a rule about how names and outputs resolve (option)?*

### Q4b The binder never sees which dialect it has

Today the binder takes the whole `Dialect`. With Q2b's separate types it takes only `&NameRules` and `&BindingOptions` (plus the name as a label), so "if Snowflake then ..." cannot be written. Recommendation: **yes**; this is what makes D21 enforced rather than hoped.

### Q4c Which options, and their shape

Each option is a typed choice (an enum per rule, never a `bool`; R5, the data-types rule), validated when the dialect is built. Candidates:

| Option | Differs how | Shape |
|---|---|---|
| Select-list alias visibility | where an output alias can be used: Snowflake in `WHERE`; Postgres only in `GROUP BY` and `ORDER BY`; BigQuery in `GROUP BY`, `ORDER BY`, `QUALIFY` | the set of clauses where it is visible, and per clause which wins when an alias and an input column share a name (Postgres `GROUP BY` prefers the input column, `ORDER BY` the alias) |
| Ordinals | `GROUP BY 1` (Postgres, Snowflake) versus `ORDER BY 1` only | per clause: allowed or not |
| Path resolution | does `a.b` mean column `b` of table `a`, or field `b` of struct column `a`, and in what order (BigQuery) | an ordered list of interpretations |
| Searched schemas (D50) | Postgres always searches `pg_catalog` and the session's temporary schema | declared resolution rules |

Deferred to M23 (types): implicit coercion and overload choice, as cast and signature declarations (D5), not options. Default null ordering affects meaning but not binding; it goes with the checks that need it.

Recommendation: define `BindingOptions` with only what M22 binding needs: alias visibility, ordinals and searched schemas; path resolution when the first dialect with struct paths is bound. Each later option is added when a dialect needs it, with a test that shows the difference.

### Answer

Agreed (14 December 2026):

- **Q4a** D21 is kept. A dialect affects binding only through core building blocks it opts into, binding options, and `Extension` declarations; no binding hooks. A new difference is classified by asking whether it is a construct (building block or `Extension`) or a rule about how names and outputs resolve (option).
- **Q4b** The binder takes only `&NameRules` and `&BindingOptions` (and the dialect's name as a label), never the whole dialect, so it cannot branch on which dialect it has.
- **Q4c** `BindingOptions` starts with what M22 needs: select-list alias visibility (per clause, with which wins on a name clash), ordinals per clause, and searched schemas (D50). Path resolution comes with the first dialect that has struct paths. Each option is a typed choice validated at build. Coercion and overload choice go to M23 as declarations (D5).

## Q5 Built-ins

### What the plan already says

- D11: built-in functions, operators and types are catalog entries with *built in* provenance, looked up like user objects.
- D23: a table function's output columns and row behaviour are catalog properties of the function.
- D4: types are an open mechanism; a dialect provides its own types with the same tooling. The M23 spec makes this "capability traits, categories as sets of traits", and "a test dialect defines its own type in a few lines".
- D6: types are catalog objects with create, alter and drop; a column's type in the AST is a name binding resolves.
- D50: built-ins sit under their real schema (`pg_catalog`).
- Today: no function or signature type exists anywhere; `chronicle-types` has a closed `DataType` that M23 replaces.

So Q5 fixes **where** the shapes live and **which form** each takes. Designing them is M23's first ticket.

### Q5a Where the signature type lives

A built-in declaration (written in a dialect through authoring) and a user's `CREATE FUNCTION` (produced by binding into the catalog) must have the same shape, or they drift.

| Option | For | Against |
|---|---|---|
| **`chronicle-types`**, beside the open type mechanism | The bottom of the stack: authoring, catalog, binder and checks all reach it; a signature is made of types and nothing else | `chronicle-types` grows from "what a type is" to "what a typed callable is" |
| Authoring | Next to the builder | The catalog would describe a user's own functions with "authoring" types |
| The catalog | Next to the entries | Below-authoring code (Q3) could not name a signature |

Recommendation: **`chronicle-types`**. A built-in declaration in authoring is *name + signatures*; a catalog entry is *`ObjectKey` + signatures + D10 certainty + provenance*. Both hold the same signature type.

### Q5b How return types are expressed

| Form | Example | Who interprets it |
|---|---|---|
| **Fixed type** | `length(text) -> int` | nobody: it is the type |
| **Declared rule kind** (data) | `SameAsArg(0)`, `CommonType(all args)`, `ArrayOf(0)`, `ElementOf(0)` | the type checker (above authoring), which owns coercion and cast declarations (D5) |
| **Code**: a trait in `chronicle-types` returning `Result<DataType, Undetermined>` (Q3b) | a return type that depends on a literal argument's value | the type checker calls it |

Rule kinds come first, because the type checker can compute them with the dialect's casts, which code below authoring cannot see (Q3); tools can list and show them (completion, docs); and two dialects' declarations can be compared. Code is for what rule kinds cannot express, and it sees only types.

Recommendation: **rule kinds first, code only for what they cannot express**; the set of rule kinds grows by real cases, as the declaration vocabulary does (Q3c).

### Q5c Types: behaviour is code, existence is declared

D4's capability traits are code a dialect implements, and they sit in `chronicle-types`, below authoring, so they pass the Q3 rule. That a type exists (`pg_catalog.int4`, spelled `int4` and `integer`) is a declaration: a catalog entry (D6) and a type spelling fact (Q2). Recommendation: **confirm this split**; it is how D4 and D6 already read.

### Q5d Scope

Nothing about built-ins is built in M20. Q5 records placement and form in the decision; M23's tickets 1 (open type mechanism) and 5 (Postgres built-ins) design and build them.

### Answer

Agreed (14 December 2026):

- **Q5a** The signature type lives in `chronicle-types`, beside the open type mechanism. A built-in declaration in authoring is a name plus signatures; a catalog entry is an `ObjectKey` plus signatures, D10 certainty and provenance; both hold the same signature type.
- **Q5b** Return types are a fixed type, a declared rule kind (`SameAsArg(0)`, `CommonType(..)`, `ArrayOf(0)`, interpreted by the type checker with the dialect's casts), or, only where rule kinds cannot express it, code: a trait in `chronicle-types` returning `Result<DataType, Undetermined>`. Rule kinds grow by real cases.
- **Q5c** A type's behaviour is code (D4 capability traits in `chronicle-types`); its existence is declared (a catalog entry, D6, and a type spelling fact, Q2).
- **Q5d** Nothing about built-ins is built in M20; M23 tickets 1 and 5 design and build them to this placement and form.

## Q6 Dialect object kinds

### What the plan already says

- D11: core kinds are implemented once (schema, relation, column, type, constraint, function and operator, sequence, index, keys); "dialects add kinds (stage, stream, policy, ...) with the same tooling and bind core kinds to their spelling (a BigQuery dataset is a schema)". Every kind gets an `ObjectKey`, `SchemaChange` create, alter, drop and rename, and D10 certainty per property.
- D30: which facts exist is set by property definitions, "written through one extension mechanism by the catalog, dialects and end users", each derived from semantic models or "retrieved through a per-dialect hook".
- M24 already plans this: ticket 1 (property definitions) and ticket 2 ("Open object kinds and descriptions; access statements bound, nothing stored").
- Today: `ObjectKey` has one variant, `Relation`; the catalog knows relations only.

### Q6a When

Nothing in M20 to M23 needs a dialect-added kind: binding (M22) needs relations and columns, types (M23) need types and functions. Recommendation: **defer the design to M24 ticket 2**; Q6 fixes only the form, so authoring's shape does not have to change later.

### Q6b The form of a dialect-added kind

Defining a kind needs catalog types (`ObjectKey`, `SchemaChange`, properties), which sit above authoring, so by the Q3 rule it is a **declaration**: the kind's name; its key shape (schema-qualified like a relation, or at the account level like a Snowflake warehouse); which statement effects create, alter, drop and rename it (D23 statement effects, Q3); and its properties, through D30 property definitions. The catalog implements kinds generically from these declarations, so `ObjectKey` gains an open form in M24 rather than a variant per dialect. Recommendation: **confirm the form; M24 designs it**.

### Q6c Binding a core kind to a spelling

"A BigQuery dataset is a schema" is not a new kind: `CREATE SCHEMA` and `CREATE DATASET`-style spellings are syntax hooks lowering to the core building block, plus words (Q2). Recommendation: **confirm: spellings of core kinds are syntax and lowering, never a declared kind**.

### Q6d Contradiction: "policy" in D11 versus D15

D11 lists "policy" as a kind a dialect adds; D15 says `CREATE POLICY` is parsed, its names bound and its body type-checked, but "nothing about principals, privileges, ownership or policies is stored or computed". A catalog kind is stored by definition. Recommendation: **amend D11's examples to "stage, stream, ..."**, and state that access objects (policies, grants, roles) are never catalog kinds (D15). M24 ticket 2's title already reads this way.

### Q6e Consequence: D30's "per-dialect hook" for retrieval

A retrieval hook that generates the engine query for a property needs property definitions (catalog types), so by the Q3 rule it cannot be code a dialect writes through authoring. Retrieval queries are SQL, so they fit a declaration naturally: the dialect declares, per property and kind, the SQL that fetches it (with typed placeholders for the object's key), and the catalog runs it through a connector or writes it out (D31). Recommendation: **amend D30: "retrieved through a per-dialect retrieval query, declared by the dialect"**; M24 ticket 1 designs it.

### Answer

Agreed (14 December 2026):

- **Q6a** The design of dialect-added kinds is deferred to M24 ticket 2; only the form is fixed now.
- **Q6b** A dialect-added kind is a declaration: name, key shape, the statement effects that create, alter, drop and rename it, and its properties through D30 property definitions. The catalog implements kinds generically, so `ObjectKey` gains an open form, not a variant per dialect.
- **Q6c** Spellings of core kinds (a BigQuery dataset is a schema) are syntax and lowering, never a declared kind.
- **Q6d** D11's examples become "stage, stream, ..."; access objects (policies, grants, roles) are never catalog kinds (D15).
- **Q6e** D30 is amended: a property is "retrieved through a per-dialect retrieval query, declared by the dialect"; M24 ticket 1 designs it.

## Q7 Assembly

### Findings

- **"Fact" is taken.** GLOSSARY.md defines *Fact* as a catalog fact with D10 certainty. Q2's "language facts" needs another name (Q7e).
- **ANSI tests sit below ANSI.** `chronicle-parser/src/tests.rs` has 137 tests calling `Dialect::ansi()` 143 times; views, ast, catalog and binder tests parse with ANSI too. Once ANSI lives in `chronicle-dialects`, above all of them, a *unit* test cannot use it: a dev-dependency on a crate above makes Cargo build a second copy of the crate under test, whose types do not match. *Integration* tests (`tests/*.rs`) can, because they use the library as an outside crate.

### Q7a Each layer's part, and where it lives

| Part | Holds | Crate | Validated by |
|---|---|---|---|
| Language data (Q2) | `Words`, `NameRules`, `TypeSpellings`, `BindingOptions`; `LexicalConfig` stays in the lexer | the language crate (Q7e) | each type's own constructor (R5) |
| **`Syntax`**, the parser's part | syntax hooks, slot sets keyed by hook type, operator levels, set operators, statement separators, allocated kinds; shares the words, lexical options and type spellings it reads | `chronicle-parser` | the parser: ambiguity, undeclared words, query starts (as 02 does today) |
| **`Lowering`**, the AST layer's part | node kind → `LowerHook` | `chronicle-ast` | the AST layer: every hook kind it maps exists in `Syntax` |
| **Declarations** | `Extension` binding needs, statement effects, built-ins, kinds, retrieval queries (Q3 to Q6) | `chronicle-authoring` | authoring |
| **`Dialect`** | the name and all of the above, reference counted, cheap to clone | `chronicle-authoring` | the builder, which flattens each layer's error into one `DialectError` (R3: embed, not wrap) |

### Q7b How each layer is called

Each layer takes only its part, so no layer below authoring names `Dialect`:

```rust
chronicle_parser::parse(source, &syntax) -> Parse          // Parse keeps its Syntax, to name kinds
chronicle_ast::lower(&parse, &lowering, &name_rules) -> Vec<Statement>
binder: (&NameRules, &BindingOptions)                       // Q4b
```

Authoring offers the one call a user makes: `dialect.parse(source)`, `dialect.lower(&parse)`, and `chronicle_authoring::parse(source, &dialect)` as today (D74).

### Q7c One registration per construct (D21)

| Option | For | Against |
|---|---|---|
| **One call**: `.statement(Pragma)` requires `Pragma: SyntaxHook + LowerHook` once lowering exists (07); a construct not lowered yet says so in its `LowerHook` (returns "not lowered", which becomes `DialectSyntax` `NotChecked`) | A construct cannot forget its lowering: the compiler asks (R15); one place per construct | Every hook needs a `LowerHook` impl, even a one-line "not lowered" |
| Two calls: `.statement(Pragma).lower(Pragma)` (design.md today) | Lowering optional per call | Forgetting `.lower` is silent; it is still counted as `NotChecked` (R15 holds), but nothing points the author at it |

Recommendation: **one call**, from 07 on (before 07, `.statement` needs `SyntaxHook` only).

### Q7d ANSI and the crates below it

- ANSI lives in `chronicle-dialects` like every dialect. The builder has **no default base**: a dialect writes `.extends(ansi::dialect())`, or starts from nothing.
- Crates below authoring never name a dialect; they take their part (Q7b). `chronicle_parser::added_constructs`'s comparison with ANSI goes: hooks own their kinds.
- Tests: engine tests stay in the parser with test hooks (as `hook_tests.rs` does); ANSI grammar tests move to `chronicle-dialects/tests/` (ANSI's own tests, beside its fixture); views, ast, catalog and binder tests that parse SQL become integration tests with a dev-dependency on `chronicle-dialects`, or build the parts they need directly. Each new `tests/*.rs` is its own Bazel `rust_test` (D83).

Recommendation: **as above**.

### Q7e Names

| Thing | Options | Recommendation |
|---|---|---|
| Q2's "language facts" | *language data*; *dialect tables* (D73's own phrase, "data for what is tabular"); *dialect properties* (clashes with D30 property definitions) | **language data** |
| The crate below the parser | keep `chronicle-dialect` (misleading: `Dialect` will live in authoring); `chronicle-language`; `chronicle-vocabulary` | **`chronicle-language`** |

GLOSSARY.md gains *Language data*, *Syntax* (the parser's part), *Lowering* (the AST's part) and *Declaration*; *Dialect* is redefined as their assembly in authoring.

### Answer

Agreed (14 December 2026):

- **Q7a** Parts: language data (`Words`, `NameRules`, `TypeSpellings`, `BindingOptions`; `LexicalConfig` stays in the lexer) in the language crate; `Syntax` in the parser, validated there; `Lowering` in the AST layer; declarations and the assembled `Dialect` in authoring, whose single `DialectError` flattens each layer's errors.
- **Q7b** Each layer takes only its part: `parse(source, &syntax)`, `lower(&parse, &lowering, &name_rules)`, the binder `(&NameRules, &BindingOptions)`. Authoring offers `dialect.parse(..)`, `dialect.lower(..)` and `chronicle_authoring::parse(source, &dialect)`.
- **Q7c** One registration per construct: from 07 on, `.statement(P)` requires `P: SyntaxHook + LowerHook`; a construct not lowered yet says so in its `LowerHook`.
- **Q7d** ANSI lives in `chronicle-dialects`; the builder has no default base (`.extends(ansi::dialect())`). No crate below authoring names a dialect. Engine tests stay in the parser with test hooks; ANSI grammar tests move to `chronicle-dialects/tests/`; tests below authoring that parse SQL become integration tests or build the parts they need.
- **Q7e** The data is called **language data**; the crate below the parser is **`chronicle-language`**. GLOSSARY.md gains *Language data*, *Syntax*, *Lowering* and *Declaration*, and *Dialect* is redefined as their assembly.

## Q8 Ticket impact

### What each existing ticket becomes

| Ticket | Effect |
|---|---|
| 01 rename | done; unaffected |
| **02 tracer** | met its "done when"; its *placement* (hooks in `chronicle-dialect`, `HookEngine`, `hook::run`, `ErrorId`) is superseded by the split. Its tests carry over |
| **03 port and delete** | splits: the engine work and the ANSI port become their own tickets; 03 keeps the other dialects' rules, the gated leaks, removing inherited forms and deleting the interpreter |
| 04 `run(registry)` | unaffected; it registers whatever `Dialect` is current |
| 05 source set | unaffected |
| 06 AST shape | unaffected |
| **07 lowering** | `LowerHook` and `Lowering` live in `chronicle-ast`; one registration per construct (Q7c); `Extension` declarations in authoring (Q3); `added_constructs` and `DialectForm` leave `chronicle-ast`, which looks hooks up through `Lowering`; blocked also by the assembly ticket |
| 08 corpus | unaffected; its accepted-lists guard the ANSI port |
| 09 this ticket | resolved when the decision and documents are written |

### Q8a Resolve 02 as it stands

Resolve 02 now: it met its "done when", and its tests carry over. The superseded placement is the first new ticket's work, not a reopening of 02. Recommendation: **resolve 02, with a note pointing at the split ticket**.

### Q8b New tickets and the reshaped 03

| New | Goal | Blocked by |
|---|---|---|
| **10 Split `chronicle-dialect`** | `chronicle-language` holds language data and vocabulary; grammar, `SyntaxHook`, `ParserApi` (over `&mut Parser`) and `Expectation` move into the parser as `Syntax`; `HookEngine`, `hook::run`, `ErrorId` deleted; behaviour unchanged, every test passes | 09 |
| **11 Authoring assembles `Dialect`** | `Dialect` = name + language data + `Syntax` (+ `Lowering` from 07) + declarations, with one builder and one `DialectError`; no default base; views, ast, catalog and binder take their parts (Q7b); `Dialect::ansi()` leaves every crate below authoring; their SQL-parsing tests become integration tests | 10 |
| **12 Engine places and building blocks** | the places of Q1b (statement, clause slot keyed by hook type, expression atom and prefix, infix and postfix, table factor, join, query term); `p.expr()`, `p.query()`, `p.name_path()`, `p.data_type()`; typed statement separators; hooks emit core kinds; core-kind shape contracts in the conformance harness | 11 |
| **13 ANSI as a dialect** | the parser's skeleton (`grammar/{statement,query,select,from,expr,name}.rs`) and `spec.rs`'s core rules become ANSI hooks in `chronicle-dialects`; the parser's ANSI tests move to `chronicle-dialects/tests/`; ANSI fixture, corpus and accepted-lists unchanged | 12, 08 |
| **03** (reshaped) | the other dialects' rules to hooks; gate `::` and `$`; removing inherited forms; lexical options as enums; delete the `Rule` interpreter, `spec::seq` and string-named extensions | 12, 13 (the interpreter goes only when ANSI no longer uses it) |

Order: 09 → 10 → 11 → 12 → 13 → 03 → 07 (07 also needs 06 and 08). 04, 05, 06 and 08 run alongside.

Recommendation: **this split**; new tickets keep the next free numbers (no renumbering, so citations stay valid).

### Q8c What later milestones gain

| Milestone | Note added to its spec |
|---|---|
| M22 binding | the binder takes `&NameRules` and `&BindingOptions` (Q4b); `BindingOptions` starts with alias visibility, ordinals and searched schemas (Q4c) |
| M23 types | the signature type in `chronicle-types`; return types as fixed, rule kinds or `Result<DataType, Undetermined>` code; built-ins as declarations (Q5) |
| M24 catalog | dialect-added kinds as declarations with an open `ObjectKey` (Q6b); access objects never kinds (Q6d); retrieval queries declared by the dialect (Q6e) |

### Q8d When the documents change

Write the decision and documents as this ticket's resolution, before 10 starts, so every later ticket cites them:

- **decisions.md**: a new decision (D90, *the dialect layer*) recording Q1 to Q7 and replacing D73's picture of `Dialect`; amendments to D11 (examples, Q6d), D21 (binding options, Q4), D30 (retrieval queries, Q6e), D43 (ANSI is a dialect of spellings, Q1), D74 (authoring's role, no default base, Q7), each with a *Replaces* note
- **design.md**: the dialect model section and the crate map rewritten from them (D44: rewrite, don't patch); `chronicle-language` gets its row before it exists (D27)
- **GLOSSARY.md**: the new and redefined terms (Q7e)
- **roadmap.md**, the M20 spec, tickets 03 and 07, the new tickets 10 to 13, and the M22, M23 and M24 specs

Recommendation: **as listed**, as one docs-only change for you to review before any code moves.

### Answer

Agreed (14 December 2026):

- **Q8a** 02 is resolved as it stands, with a note pointing at 10.
- **Q8b** Agreed, then changed when the docs were written: the split and the assembly are one ticket, so the new tickets are 10 (split the dialect layer: `chronicle-language`, the hook API in the parser, `Dialect` in authoring), 11 (engine places and building blocks) and 12 (ANSI as a dialect); 03 keeps the other dialects' rules, the gated leaks, removing inherited forms and deleting the interpreter; 07 is also blocked by 10. Order: 09 → 10 → 11 → 12 → 03 → 07.
- **Q8c** The M22, M23 and M24 specs carry the binding options, built-ins and object-kind notes.
- **Q8d** Written as one docs-only change: D90; D11, D21, D30, D43, D73 and D74 rewritten with *Replaces* lines; design.md's crate map and dialect model; GLOSSARY.md; roadmap.md; the M20, M22, M23 and M24 specs; tickets 02, 03, 07 and 10 to 12.

## Answer

Recorded as **D90 The dialect layer** in decisions.md, with the amendments above. Two names differ from Q7e because the glossary already used them: Q2's data is *language data* as agreed, but the authoring-side term is **dialect declaration** (*Declaration* already means declaration SQL), and the parser is always the **parser engine** (*Engine* already means a running SQL system). The type names `Syntax` and `Lowering` are kept; GLOSSARY.md defines them under *Dialect part*.

## Comments
