# Chronicle

Chronicle is a SQL compiler front end that other tools build on: it understands, binds, types and checks SQL across dialects and exposes the results as public building blocks. The rules behind these terms are in [decisions.md](decisions.md).

## Layers

**Base**:
The part of Chronicle that only understands SQL text: from source text through tokens, CST and owned AST to the semantic model.
_Avoid_: engine, front end

**Core**:
Everything Chronicle's own aims need: the base, the catalog and the checks mechanism with its correctness rules.

**Crate on top**:
A crate that builds on the core through its public API only, such as `chronicle-inspect`, `chronicle-lint` or `chronicle-migrations`; the core never depends on it.
_Avoid_: plugin, add-on

**Side crate**:
A crate that depends on no Chronicle layer and may be used by any of them, such as `chronicle-connect`.

**Front end**:
A crate that presents results to people and only presents: the CLI and the language server.
_Avoid_: client

**Crate map**:
The one table, in design.md, that fixes each crate's category, aim, ownership and limits.

## Syntax and dialects

**ANSI SQL**:
SQL as standardised in ISO/IEC 9075; the CLI's default dialect, and not a base for the others. A dialect like any other, built with the authoring API in `chronicle-dialects` and named `ansi` in code (`ansi::dialect()`, `--dialect ansi`). It holds the standard's lexical elements that are not in the common lexical set.
_Avoid_: standard SQL

**Common lexical set**:
The lexical elements of ISO/IEC 9075-2 Clause 5 that no counted dialect contradicts. It is everything the lexer knows before a dialect; it is fixed, and dialects only add to it (D91).
_Avoid_: base (that is the layer stack), core dialect, default dialect

**Dialect**:
One SQL language, assembled in `chronicle-authoring` from its dialect parts: language data, syntax, lowering and dialect declarations.
_Avoid_: flavour

**Dialect part**:
The piece of a dialect one layer reads, and the only piece it receives: language data (many layers), `Syntax` (the parser: syntax hooks and grammar tables), `Lowering` (the AST layer: lowering hooks) and dialect declarations (layers above authoring).

**Language data**:
The properties of a SQL language that more than the parser reads, as separate validated values in `chronicle-language`: its words, name rules, type spellings and binding options.
_Avoid_: language facts, dialect facts (a fact is a catalog fact)

**Dialect label**:
A dialect's name as a value that can be shown but not compared: it implements `Display` and nothing else. A `Parse` carries it, so tools can say which dialect produced a tree, and a layer that names the dialect in a message takes it instead of the dialect (D21).
_Avoid_: dialect name (a string that could be branched on)

**Binding option**:
A typed choice a dialect makes about how names and outputs resolve, such as where a select-list alias is visible; the only way, besides building blocks and `Extension` declarations, that a dialect affects binding.

**Dialect declaration**:
Data a dialect states through authoring for a layer above authoring to read: what an `Extension` needs to bind, statement effects, built-in functions and types, object kinds, retrieval queries. Used where code would need types from above authoring.
_Avoid_: declaration alone (that is declaration SQL)

**Parser engine**:
The parser without any SQL words: cursor, events, recovery, dispatch and the guarantees every hook gets; it parses only with a dialect's syntax.
_Avoid_: engine alone (that is a running SQL system)

**Dialect syntax**:
Any spelling a dialect accepts that is not ANSI SQL; parsed by that dialect's hooks.

**Dialect hook**:
Typed Rust code a dialect supplies for one construct: how it parses (`SyntaxHook`) and how it lowers (`LowerHook`), on one type registered once.

**Place**:
A point in the grammar where the parser engine lets a dialect register a syntax hook: statement, clause, expression atom, prefix, infix, postfix, table factor, join, query term, the whole query (`HookPlace`), and, once built, after a star.
_Avoid_: position (that is where a name stands, `NamePosition`), extension point

**Slot set**:
The ordered clauses one construct accepts, each at most once, keyed by the hook type that owns it. `SELECT`'s is owned by `ansi::Select`.

**Query term**:
What can stand as the body of a query, on its own or on either side of a set operator: a `SELECT`, a query in brackets, or a form a dialect adds.

**Literal word**:
An unquoted word that is a value and not a name: `NULL`, `TRUE`, `FALSE`, or a function called without brackets, such as `CURRENT_DATE`. A dialect declares each with one meaning (`LiteralMeaning`). With a `.` or `(` after it, the word is a name.
_Avoid_: constant

**Shape contract**:
What the conformance harness requires of a core node kind, whichever dialect built the node: which children it has and how many of each.

**Statement separator**:
What a dialect lets stand between two statements (`Separator`): a terminator such as `;`, or a batch line.
_Avoid_: delimiter

**Batch line**:
A separator that is a word alone on its line, comments aside, such as T-SQL's `GO`; anywhere else the word is an ordinary word.

**Engine**:
A running SQL system in an environment, with one dialect and a version, such as the `warehouse` Postgres 16.
_Avoid_: database (when the running system is meant)

**Token**:
A piece of source text with a kind and a span.

**Token shape**:
The form the lexer matched for a token, carried as data beside its kind (`Token::shape`): which number form, which string or identifier prefix (with the content kind it declared, and a string's escape rule), which quoting, which parameter style, what would close an unterminated quote. Some shapes are in the common lexical set (`Plain`, a decimal number); the rest a dialect declares, such as a word prefix, where a declared symbol directly followed by a word is one token (`@stage`). Each is named for its behaviour. A shape says what a token is, never what it means (D91). Only the lexer reads a shape from text; everyone else asks the token, or `Parse::shape` for a syntax token.
_Avoid_: token form, for the lexical part. A token form is the grammar's name for a shaped token, which gives it its meaning and tree kind where a rule parses it (`StageName`).

**Content kind**:
What a declared prefix says its literal holds: for a string `Text`, `Hex`, `Bits` or `UnicodeEscapes`, for a quoted name `Text` or `UnicodeEscapes`. `UnicodeEscapes` also says whether a pair of surrogate escapes is one character. A prefix's meaning is its content kind, never its spelling: the parser checks hex and bit digits and decodes Unicode escapes by the kind on the token's shape (D91).
_Avoid_: prefix type, literal kind.

**Trivia**:
Whitespace and comments: kept in the CST so it reproduces the source, ignored by the grammar.

**CST**:
The concrete syntax tree: every byte of a source, comments included, as written.
_Avoid_: parse tree

**Source set**:
Where the base reads text from: files on disk, editor buffers, fixtures, generated files or an adapter.
_Avoid_: workspace, input

**Logical source**:
Text an adapter builds from several files, such as ordered migrations, read by the base as one source.

**Mapped span**:
A location in produced text that points back to the place in the original file it came from.

## Meaning

**Lowering**:
Turning the CST into the owned AST; the only step where dialect differences are resolved.
_Avoid_: desugaring

**Owned AST**:
The statement as Rust values per construct, with layout dropped and every clause in its place.

**Building block**:
Something Chronicle defines once and dialects use or bind their spelling to: a construct, a type, an object kind.
_Avoid_: role, private kind

**`Extension`**:
An AST node for dialect syntax with no building block behind it; what Chronicle needs to bind it is a dialect declaration.

**Statement effect**:
What a statement does: read, write, schema change (access statements included), session change or none. A statement not lowered or not declared, and a query with a part not checked, has an unknown effect, which is not none.

**Binding**:
Connecting each name in a statement to what it refers to, and each expression to its type; the step that produces the semantic model.
_Avoid_: resolution pass, lowering

**Semantic model**:
What a statement means: the side tables plus the operator tree.

**Side tables**:
The part of the semantic model that records what each name resolves to, each expression's type and which columns feed each output column.

**Operator tree**:
What a statement does to rows, as logical operators (scan, filter, join, aggregate, write, ...) in SQL's logical order, never rewritten.
_Avoid_: relational IR, relational summary, plan, logical plan

**Written equality**:
Two expressions spelled the same way, ignoring layout.

**Meaning equality**:
Two expressions that mean the same thing after binding, without assuming commutativity.

## Facts and certainty

**Fact**:
Something Chronicle holds about an object or statement, in one of three states, with a provenance.

**Known / Unknown / Conflicting**:
A fact's state: a value, no value with a reason, or several values from sources of the same kind that disagree.

**Reason**:
Why a fact is unknown: a syntax error, no source, an incomplete source, a session setting, not checked yet, or depending on another unknown fact.

**Provenance**:
How a fact is known: observed from a source at a time, inferred by Chronicle, asserted by a user with a reason, or built in.

**Complete / AtLeast**:
Whether a source lists all of a set or only some of it; under `Complete` an absence is a known fact.

**Unknown is not wrong**:
The rule that correctness checks never report an error on facts they cannot know.

**No amplification**:
The rule that nothing Chronicle produces holds more than its inputs, and nothing it fetches is more than it needs.

## Catalog

**Catalog**:
Chronicle's store of facts about named objects, per environment, built from semantic models and sources.
_Avoid_: metastore, schema registry

**Object kind**:
A kind of catalog object: schema, relation, column, type, constraint, function, sequence, index, or one a dialect adds by declaration. Access objects (policies, grants, roles) are never kinds.

**`ObjectKey`**:
An object's fully qualified identity, stable across runs.
_Avoid_: id (ids live inside one run)

**Schema facts**:
What the catalog knows about objects' existence and shape; never data values.
_Avoid_: metadata

**Property**:
One fact about an object, such as a column's type, a table's row count or a view's dependencies.
_Avoid_: attribute, metadata field

**Property definition**:
The declaration of a property: what it is, how its values compare, whether it is sensitive, and how it is derived or retrieved.

**Statistics**:
Properties that describe the data in aggregate (row count, null fraction, distinct count), never its values.

**Schema change**:
A create, alter, drop, rename or replace of a catalog object, with where it happened.

**Lineage**:
What feeds what, held as catalog properties: *depends on*, *derived from* and *written by*, kept apart from *references* (a constraint, along which no data flows).
_Avoid_: data flow

## Project and sources

**Project**:
A set of SQL files checked together, described by one project description.

**Project description**:
The `chronicle.toml` file: environments, engines, folder rules, sources, upstream projects and rule levels.
_Avoid_: config, settings file

**Environment**:
A named place the project's SQL is meant to run, such as `dev` or `prod`, holding one or more engines.

**Data group**:
A label shared by environments whose data is comparable, so their statistics may be compared.

**Resolution context**:
The stated default database or catalog and schema search path used to qualify names, built up in layers.
_Avoid_: default schema, session default

**Folder rule**:
A rule in the project description assigning files under a path to an engine, and optionally a context or a migration tool.

**Upstream project**:
Another project whose objects this one reads, listed by path or by published declarations.

**Source**:
Somewhere facts come from: project SQL, migrations, generated declarations, a schema dump, an upstream project or an assertion.
_Avoid_: connection

**Ingestion**:
Fetching facts from a live engine and writing them out as declarations and property values.

**Refresh**:
The explicit command that re-runs ingestion and regenerates the committed declarations.

**Declaration**:
SQL that states an object's shape without creating it in the project: generated by ingestion, published by an upstream project, or asserted by a user.

**Schema dump**:
A committed `pg_dump --schema-only` or `structure.sql`, read as an observed source.
_Avoid_: snapshot (a dbt snapshot is a table of history)

**Intended / Observed**:
What a database should be (project SQL, models, migrations) versus what it is (declarations from ingestion, schema dumps, upstream declarations).

**Migration sequence**:
Migration files under a folder rule that names their tool, applied in the tool's order.

**Applied migrations**:
The list of migrations an environment has run, read from the tool's history table.

**Placeholder**:
A tool variable in a migration file, such as `${schema}`, given a value per environment.

## Checks

**Check**:
A run of the rules over a project against one environment.

**Rule**:
A named test over facts with a default level, evidence and, where possible, a fix.

**Rule family**:
A group of rules switched together: correctness, habits, data safety, operational, security.

**Level**:
What a rule's findings do: off, warn or error.

**Finding**:
A rule's report on one place, with a level, evidence and a fix where possible.
_Avoid_: lint, diagnostic (for findings in general)

**Heuristic**:
A guess with confidence and evidence, always a finding and never a fact.

**Fix**:
A change to a file that resolves a finding; never a change to a database.

**Acceptance**:
A comment next to SQL that accepts one finding with a reason, warning when it goes stale.
_Avoid_: suppression, ignore

**Baseline**:
The committed list of findings that existed when a project adopted Chronicle, burned down over time.

**Ratchet**:
The CI rule that fails only on findings that are new against the baseline or the base branch.

## Comparison

**Comparison**:
Setting two states side by side, property by property, and reporting how they differ.

**Conflict / Difference**:
Disagreement between sources of the same kind in one environment, versus disagreement between environments, builds or observed and intended sources.

**Pending**:
A difference a repository change explains, such as an unapplied migration.

**Drift**:
A difference nothing in the repository explains.

**Orphan**:
An object observed in a database that nothing defines.

**State file**:
Chronicle's full output for one commit, produced on purpose and compared against later.
_Avoid_: manifest

**Build identity**:
Everything that could make two Chronicle builds give different results from the same SQL: Chronicle, dialect and extension versions, property definitions and settings.

**Rename**:
A fact that an object changed name, known only from a rename statement, a stable engine identity or an assertion; anything else is a possible rename, which is a finding.
