# Chronicle, Apache Polaris and Iceberg

> **Research, not a decision.** As of 21 December 2026. Nothing here is decided: decisions live in [decisions.md](../../rust/crates/chronicle/decisions.md) and open work in [roadmap.md](../../rust/crates/chronicle/roadmap.md). Where this note proposes something, it names the decision it would extend or the open question it would need.

This note compares the data structures of Chronicle's catalog (`rust/crates/chronicle-catalog`) with those of Apache Polaris. It lists what Chronicle can borrow from Polaris and what it must not, and sketches how Chronicle could work with Iceberg catalogs in the future.

Polaris was read at `apache/polaris` `main`, commit `2a9e6e2` (21 December 2026), mainly from `polaris-core/.../core/entity`, `core/persistence`, `core/semantic`, `core/policy` and `extensions/semantic-models`. Chronicle was read on branch `chronicle-roadmap`.

## Contents

1. [Summary](#1-summary)
2. [What each one is](#2-what-each-one-is)
3. [Data structures compared](#3-data-structures-compared)
4. [Semantic models: one word, two meanings](#4-semantic-models-one-word-two-meanings)
5. [What Chronicle can borrow](#5-what-chronicle-can-borrow)
6. [What Chronicle must not borrow](#6-what-chronicle-must-not-borrow)
7. [A future Chronicle and Iceberg](#7-a-future-chronicle-and-iceberg)
8. [Open questions](#8-open-questions)
9. [Sources](#9-sources)

---

## 1. Summary

- **Different jobs.** Polaris is a stored registry. It holds the authoritative record of which tables exist, who may touch them, and where their metadata file is. Chronicle's catalog is derived from SQL text and observed sources. It answers which object a name means and how sure Chronicle is of that. Polaris acts at request time; Chronicle acts before merge.
- **Opposite identity models.** Polaris identifies an entity by a surrogate `long id`, and the name is a field that can change. Chronicle identifies an object by its folded name (`ObjectKey`), so a rename is a new key.
- **Polaris always knows; Chronicle may not.** Polaris's store is complete by definition, so a lookup either finds the entity or fails with an error code. Chronicle's `Lookup` has `Unknown(reason)` and `Ambiguous`, because its sources may be incomplete or may conflict (D10).
- **Polaris's `SEMANTIC_MODEL` is not Chronicle's semantic model.** Polaris stores an Apache Ossie metrics document as an opaque JSON string. It checks that the JSON is well formed and that each `dataset.source` names a table, and nothing else. Chronicle's semantic model is the bound result of analysing SQL (D28, D29).
- **Worth borrowing:** stable identity kept apart from the name, a declared parent kind for each object kind, namespace paths of any depth, lightweight listing records, and an explicit observed version for every observed source.
- **Not to borrow:** grants and principals (D15, R16), an untyped property bag (D30), a mutable store with create-if-not-exists (D65, D34), and lookups that cannot say "unknown" (D10).
- **Iceberg fits Chronicle well.** An Iceberg REST catalog is an observed source shared by several engines (D34, D61). It provides stable table and column identity, which can serve as rename evidence (D39), and retention settings that act as a safety net (D62). Its views store SQL per dialect, and nobody checks that SQL: Chronicle can.

## 2. What each one is

**Polaris** (Apache top-level project since February 2026) implements the Iceberg REST catalog API. Beyond that API it adds role-based access control, credential vending, catalog federation (`ICEBERG_REST`, `HADOOP`, `HIVE`, `BIGQUERY` connection types), generic tables (Delta, Hudi), a policy store for table maintenance, OpenLineage event ingestion, and, behind a beta flag, Ossie semantic models. It owns the pointer from a table name to the table's current `metadata.json`. Engines (Spark, Trino, Flink, Snowflake, DuckDB) ask Polaris where a table is and whether they may read or write it.

**Chronicle's catalog** today is a key type and an in-memory store filled from parsed `CREATE TABLE` statements:

```
SQL ──parse──► CST ──lower──► AST ──schema_changes──► SchemaChange ──apply──► InMemoryCatalog
                                     ObjectKey::relation(name, NameRules) ─┘
```

The plan (D30, D11, D29) makes it the store of facts about named objects per environment. Each fact carries certainty, provenance and time. Facts come from semantic models and from observed sources (generated declarations, schema dumps). Binding stops reading the catalog (D29).

## 3. Data structures compared

### 3.1 Identity

| | Chronicle | Polaris |
|---|---|---|
| Type | `ObjectKey::Relation { catalog: Qualifier, schema: Qualifier, name: Name }` (`key.rs`) | `PolarisEntityCore { catalogId, id, parentId, typeCode, name, entityVersion }` |
| What identity is | The canonical name. Two spellings of one table give one key. | The surrogate `id`. The name is mutable, and `renameEntity` keeps the id. |
| Uniqueness | None enforced: `BTreeMap<ObjectKey, Vec<RelationInfo>>` keeps every definition, and a lookup returns `Ambiguous`. | `PolarisEntitiesActiveKey(catalogId, parentId, typeCode, name)` is unique, and a second create gets `ENTITY_ALREADY_EXISTS`. |
| Name text | `Name` folded by the dialect (D75): unquoted names to upper or lower case (ASCII only), quoted names exact. | Stored and compared exactly as written. Iceberg identifiers are case-sensitive strings. |
| Path depth | Fixed at three levels. `NameRules::name_parts` caps it (2 for SQLite, 3 for Postgres). | A tree of any depth: `CATALOG → NAMESPACE (nested) → TABLE_LIKE`. A path is a `List<PolarisEntityCore>`, linked by `parentId`. |
| Unwritten levels | `Qualifier::SessionDefault`: the session decides. D46 will require a stated resolution context. | Not applicable. A REST request names the catalog (prefix) and the full namespace. |

### 3.2 Kinds

| | Chronicle | Polaris |
|---|---|---|
| Kinds | One closed variant, `Relation`. D11 plans open kinds declared by dialects, with "an open form, not a variant per dialect". | `PolarisEntityType`, a closed enum of 12 codes: `ROOT`, `PRINCIPAL`, `PRINCIPAL_ROLE`, `CATALOG`, `CATALOG_ROLE`, `NAMESPACE`, `TABLE_LIKE`, `TASK`, `FILE`, `POLICY`, `SEMANTIC_MODEL`, plus `NULL_TYPE`. |
| Subkinds | Planned under D11: table, view, materialised view, external, temporary. | `PolarisEntitySubType`: `ICEBERG_TABLE`, `ICEBERG_VIEW`, `GENERIC_TABLE`, plus `ANY_SUBTYPE` as a lookup wildcard. |
| Parent rule | Implied by the three-level key. | Each type declares its parent type (`TABLE_LIKE` under `NAMESPACE`, `NAMESPACE` under `CATALOG` or `NAMESPACE`), and whether it is grantee-capable. |

### 3.3 What is stored about an object

| | Chronicle | Polaris |
|---|---|---|
| Record | `RelationInfo { key, written: ObjectName, defined_at: Span }` | `PolarisBaseEntity`: the core fields plus `subTypeCode`, `createTimestamp`, `dropTimestamp`, `purgeTimestamp`, `toPurgeTimestamp`, `lastUpdateTimestamp`, `properties` (JSON string), `internalProperties` (JSON string) and `grantRecordsVersion` |
| Properties | Planned as typed **property definitions** (D30): name, value type, object kinds, comparison (D25), sensitivity, and how the value is obtained. | Two untyped `Map<String, String>` stored as JSON. Subclasses read known keys, such as `metadata-location`, `format` and `semantic-model.content`. |
| Columns | Not yet (D11 plans ordinal, type, nullability, default, generated or identity, collation). | Not stored. An Iceberg table entity points at its `metadata.json`, which holds the schema. |
| Provenance | Source `Span` and the written spelling today. D10 plans observed, inferred, asserted or built-in provenance, with a time. | Timestamps only. |
| Certainty | D10: `Known`, `Unknown(reason)` or `Conflicting`, held per fact. | None: the store is the truth. |
| Lineage | Inferred from SQL, stored as properties (D26). | Observed from engine runs through OpenLineage batch ingestion (`api/openlineage-service`), with `TABLE_READ_LINEAGE` and `VIEW_READ_LINEAGE` privileges. I didn't read how it is stored. |

### 3.4 Lookup and listing

| | Chronicle | Polaris |
|---|---|---|
| Lookup | `Catalog::relation(&ObjectKey) -> Lookup`: `Found`, `Ambiguous`, `NotFound`, or `Unknown(IncompleteMetadata \| SessionCatalog \| SessionSchema)` | `readEntityByName(catalogPath, type, subType, name) -> EntityResult` with a `ReturnStatus`: `SUCCESS`, `ENTITY_NOT_FOUND`, `CATALOG_PATH_CANNOT_BE_RESOLVED` and 13 more |
| Completeness | `Completeness::{Complete, Incomplete}`; `Listing::{All, NotListed}`. D10 (6, 7) generalises these to `Complete` and `AtLeast`. | Always complete |
| Listing | Every stored relation, in key order, so output is deterministic | `listEntities` returns lightweight `EntityNameLookupRecord`s (ids, name, type, subtype), paginated with a `PageToken`. `listFullEntities` returns whole entities. |
| Suggestions | `Catalog::candidates(near)`, in a deterministic order (D77) | None |

### 3.5 Change

| | Chronicle | Polaris |
|---|---|---|
| Mechanism | `SchemaChange::Create` read from statements and replayed. Pure, with no I/O. D11 adds alter, drop and rename. | Imperative `createEntityIfNotExists`, `renameEntity`, `updateEntityPropertiesIfNotChanged` and `dropEntityIfExists` |
| Concurrency | None needed: rebuilt from the source set each run (D38) | Optimistic, through `entityVersion` |
| Drop | A `SchemaChange` (planned). Retirement is D66. | Soft drop (`dropTimestamp`), then purge, run by a `TASK` entity |
| Writes to a database | Never (D65) | It is the database |

### 3.6 Access

Polaris centres on access control: `PolarisGrantRecord(securableCatalogId, securableId, granteeCatalogId, granteeId, privilegeCode)`, principals and roles in two tiers, about 115 privilege codes, and credential vending. Chronicle stores none of this. Access statements are parsed and their names bound, but principals, privileges and ownership are never stored or computed (D15, R16).

## 4. Semantic models: one word, two meanings

Polaris's `SemanticModelEntity` (`polaris-core/.../core/semantic/`) adds no columns of its own:

| Field | Where | Contents |
|---|---|---|
| `type` / `subType` | core | `SEMANTIC_MODEL` (11) / `NULL_SUBTYPE` |
| `name` | core | Must match `^[A-Za-z0-9\-_]+$` |
| `parentId` | core | The namespace |
| `semantic-model.spec-version` | `properties` | Ossie version, e.g. `0.2.0.dev0` |
| `semantic-model.content` | `properties` | The whole Ossie document as one JSON string |
| `entityVersion` | core | The REST `entity-version`; an update with a stale version gets 409 |

On create and update, `SemanticModelCatalog` checks three things:

1. The body is a single JSON object with nothing after it. Checking it against the Ossie schema is a TODO; `SemanticDocumentValidator` has no implementation.
2. `datasets`, if present, is an array, and every dataset has a string `source`.
3. Each `source`, split on `.` (with no quoting), resolves to a `TABLE_LIKE` entity in the same catalog at write time. Failures return 400 with a JSON Pointer such as `/semantic_model/datasets/0/source`.

Metric expressions (one SQL string per dialect: `ANSI_SQL`, `SNOWFLAKE`, …), fields and relationships are stored and never read. I found no code that tracks a source after the write, so a later drop or rename of the source table probably leaves the model dangling. The feature is beta, behind `ENABLE_SEMANTIC_MODELS` (default off), with its own privileges since 1.8.

| | Polaris `SEMANTIC_MODEL` | Chronicle semantic model (D28, D29) |
|---|---|---|
| What it is | A document someone wrote (Ossie) | The analysis of SQL |
| SQL in it | Strings per dialect, never parsed | Parsed, lowered and bound |
| References | `dataset.source` only, checked once at write time | Every name, with span, expected kind and `Unknown(reason)` |
| Names | Split on `.`, compared exactly | Dialect folding and quoting (D75) |
| Lifetime | A mutable entity | Rebuilt every run |

The word now means two things to anyone who knows both projects. `GLOSSARY.md` should say that Chronicle's semantic model is not an Ossie or Polaris semantic model.

## 5. What Chronicle can borrow

Each item names the decision it would extend.

### 5.1 Stable identity, kept beside the key (D39)

Polaris keeps identity (`id`) apart from the name. Chronicle should keep its name-derived `ObjectKey`, because a key from text is what lets it work offline from SQL. It can also hold a **stable identity property** where a source supplies one: Postgres `oid`, Iceberg `table-uuid` and column `field-id`, Snowflake object ids. D39 already allows "a stable engine object identity seen under different names across refreshes" as rename evidence. Polaris shows this means one id per object, not per version: a rename keeps the id. Proposal: a built-in property definition, *stable identity*, scoped per engine, which `chronicle-inspect` uses for rename facts.

### 5.2 Kinds declare their parent kind (D11)

`PolarisEntityType` has each type name its parent type. D11 says a dialect-added kind declares "the kind's name, its key shape, the statement effects …". The key shape should include the **parent kind**: a stage lives in a schema, a column in a relation, a namespace in a catalog or another namespace. This gives the open `ObjectKey` form a typed path, not a bare list of names, and lets binding say "expected a schema here".

### 5.3 Namespace paths of any depth (D11, D75)

Iceberg namespaces nest (`a.b.c.table`), as do Databricks Unity (catalog, schema) and Snowflake database roles. The fixed `catalog / schema / name` triple cannot hold them. The open form D11 plans should be a path of `(kind, Qualifier)` levels whose length the dialect and the kind's key shape decide. `NameRules::name_parts` then becomes a property of the kind, not of the dialect.

### 5.4 Lightweight listing records (D77, D31)

Polaris lists `EntityNameLookupRecord`s (name, ids, type) and loads full entities only on request. `Catalog::candidates` and `relations` return whole `RelationInfo`s today. When a catalog is backed by a live connector or a large observed source, listing should return keys and kinds, and properties should load on demand. This also suits D31: retrieve only the properties a check needs.

### 5.5 Every observed source records its version (D10 (29), D37)

Polaris answers "which metadata" through `metadata-location`, and Iceberg through `current-snapshot-id` and the metadata log. D10 (29) asks only for a time. For Iceberg, and for any engine with versioned metadata, the observed provenance should also hold the **source version** (metadata location or snapshot id). Two refreshes are then the same observation exactly when the versions match, which makes "is this refresh stale?" (D10 (30)) exact, not a guess from timestamps.

### 5.6 Pointers into non-SQL documents (D72, D85)

Polaris reports errors in an Ossie document with a JSON Pointer. Once Chronicle reads JSON inputs (Iceberg metadata, Ossie models, dbt manifests), a diagnostic needs a location in that file. D72's mapped spans can cover this: a SQL string pulled out of a JSON field maps back to the field's byte range, and diagnostics also carry the JSON Pointer for tools.

### 5.7 Retention as a safety-net property (D62)

Polaris's predefined policy types include `system.snapshot-expiry`, `system.data-compaction`, `system.metadata-compaction` and `system.orphan-file-removal`. Iceberg table properties include `history.expire.max-snapshot-age-ms` and `history.expire.min-snapshots-to-keep`, and refs have `max-ref-age-ms`. D62 already reads "the safety net from retrieved per-dialect properties (Time Travel retention, BigQuery's time-travel window)". Snapshot retention is the Iceberg equivalent and should be a property definition, so a destructive change to an Iceberg table can be judged *rebuildable from snapshots for N days*.

### 5.8 Check references when they enter the system

Polaris rejects a semantic model whose `source` does not resolve. Chronicle cannot reject, but it can make a dangling reference in a non-SQL input (an Ossie `source`, a dbt `ref`, an Iceberg view's referenced table) a correctness finding with a fix. That is the same as an unknown name in SQL (D29: "an unresolved name is never dropped").

## 6. What Chronicle must not borrow

| Polaris has | Why not | Decision |
|---|---|---|
| Grants, principals, roles, privileges | Access objects are never catalog kinds; nothing about them is stored or computed. | D15, R16 |
| `properties` / `internalProperties` as untyped JSON maps | Facts are typed by property definitions, with comparison rules and sensitivity. | D30, D25, D33 |
| A unique key with `ENTITY_ALREADY_EXISTS` | Chronicle must keep and report duplicate definitions, not refuse the second. | D34 |
| Exact-only names | Names fold by dialect. Exact names from Iceberg are read as quoted (`Name::new`), not as the rule. | D75 |
| A mutable store with optimistic concurrency | Chronicle rebuilds from the source set and never changes a database. | D38, D65 |
| Lookup results that are only success or error | "Can't tell" is a first-class answer. | D10 |
| Soft drop with purge timestamps | Lifecycle is about the database, not Chronicle's model. Retirement is a rule family. | D66 |

## 7. A future Chronicle and Iceberg

### 7.1 Where Iceberg sits

An Iceberg catalog (Polaris, or any Iceberg REST server) is not an engine and has no SQL dialect. It is a **shared catalog** that several engines read, each through its own dialect: D61's "shared metastores (Spark and Hive): the environment declares a shared catalog". For Chronicle it is an **observed source** (D34) for every engine that mounts it.

```
                    ┌──────────── environment "prod" (D46) ──────────────┐
                    │                                                    │
 Iceberg REST ──refresh (D31)──► observed facts ──► catalog (per env) ──► binding of
 (Polaris)          │   table-uuid, field-ids,        keys per engine     Spark / Trino /
                    │   schemas, views, retention     (D12, D61)          Snowflake SQL
                    │                                                    │
 project SQL ──parse/bind──► semantic models ──► intended facts ─────────┘
 (models, migrations)
```

### 7.2 How Iceberg maps to Chronicle

| Iceberg / Polaris | Chronicle |
|---|---|
| Catalog (REST prefix) | The shared catalog declared in the environment (D61). Each engine maps it to its own first level (Spark catalog name, Trino catalog, Snowflake catalog integration). |
| Namespace (nested) + name | A key path of any depth (§5.3). Levels are `Name::new`, exact. |
| `table-uuid`, `view-uuid` | Stable identity property (§5.1). |
| Schema fields: `id`, `name`, `type`, `required`, `doc` | Columns (D11): ordinal, name, type, nullability. `field-id` is stable column identity (D39, "the same rules apply to columns"). `doc` is a description (D17). |
| `schemas[]` with `current-schema-id` | The current schema becomes facts. Older schemas are history for `chronicle-inspect`, matched by field id, so column renames are facts, not guesses. |
| Iceberg types (`long`, `decimal(p,s)`, `timestamptz`, `struct`, `list`, `map`, …) | An Iceberg type catalog (D4, D5), with per-engine mappings as cast-like declarations (D61: "types are seen through the querying dialect's per-connector type mapping"). |
| `identifier-field-ids` | A constraint with trust *not enforced* (D7). |
| Partition spec, sort order | Relation properties (D11: partitioning and clustering keys). |
| Snapshots, refs, `history.expire.*`, Polaris `system.snapshot-expiry` | Safety-net properties for data safety (D62, §5.7). |
| `metadata-location`, `current-snapshot-id` | The observed source's version (§5.5). |
| Views: `versions[].representations[] { type: "sql", sql, dialect }`, `default-catalog`, `default-namespace`, `schema-id` | See §7.3. |
| Generic tables (Delta, Hudi) | Relations with a *format* property. Columns are `Unknown(NoSource)` unless another source supplies them. |
| Ossie semantic models | See §7.4. |
| OpenLineage events | Observed lineage, which could sit beside inferred lineage (D26) and be compared with it. Not explored here. |

### 7.3 Views: the clearest gain

An Iceberg view stores one SQL text **per dialect** (`spark`, `trino`, …), plus the `default-catalog` and `default-namespace` the SQL was written against. Nobody checks that these representations agree, or that they still bind after the tables under them change. Chronicle can:

1. **Parse each representation with its dialect**, as an embedded source with mapped spans back into the metadata JSON (D61's SQL-inside-a-string pattern, D72).
2. **Bind it with a stated resolution context taken from the view**: `default-catalog` and `default-namespace` play the role D46 gives the environment's stated context, so unqualified names are never `SessionDefault`.
3. **Check that the output columns match the view's stored schema** (`schema-id`). A mismatch is a correctness finding.
4. **Compare representations for meaning** (D24): "the Spark and Trino SQL of `sales.daily` disagree on the `WHERE` clause". A representation in a dialect Chronicle lacks is `Unknown(NotChecked)`, counted per D10 (22).
5. **Apply D13 policies**: a dropped or changed dependency makes the view invalid, with the cause as a fact.

### 7.4 Ossie models in Polaris

Polaris stores the metric and field expressions of Ossie models and never parses them (§4). With an Ossie reader, Chronicle could:

- read each dataset's `source` as a key in the shared catalog, and report a dangling source as a correctness finding (the drop-after-create gap Polaris leaves open);
- parse each expression with the dialect it is labelled with (`ANSI_SQL` with `ansi`, `SNOWFLAKE` with a future Snowflake dialect), and bind its column references to the dataset's source columns;
- compare the expressions of one metric across dialects for meaning (D24), as for views.

Under D29 this means turning an Ossie model into SQL Chronicle already understands. One way: each metric becomes a declared expression over its dataset's relation, kept in a generated declaration file with mapped spans to the YAML or JSON.

### 7.5 Ingestion

D31 says `chronicle-connect` runs queries and returns rows, and that the catalog generates the retrieval queries in the engine's dialect. An Iceberg REST catalog has no SQL. It is HTTP and JSON (`GET /v1/{prefix}/namespaces`, `.../tables/{table}`, `.../views/{view}`). Two routes, both read-only (D65):

- **Through an engine.** Use Spark, Trino or Snowflake's metadata tables and `information_schema` over the mounted catalog. This fits D31 unchanged but loses field ids, view representations and retention properties, which most engines don't expose.
- **REST transport.** A `chronicle-connect` driver that sends declared *requests* instead of queries: the property definition names the REST endpoint and the JSON path to read. This needs D31 to say "retrieval request" where it now says "retrieval query", and D30's retrieval to allow a non-SQL form. It keeps everything §7.2 relies on.

The offline route (D31) stays the same: Chronicle writes out the list of requests, someone with access runs them, and the saved JSON responses are the source. A principal for this needs only list and read-properties privileges in Polaris: `CATALOG_LIST`, `NAMESPACE_LIST`, `NAMESPACE_READ_PROPERTIES`, `TABLE_LIST`, `TABLE_READ_PROPERTIES`, `VIEW_LIST`, `VIEW_READ_PROPERTIES`. It never needs `TABLE_READ_DATA`, and the request must not ask for vended credentials (`X-Iceberg-Access-Delegation`). Credentials are named by method, never stored (D46).

Generated declarations (D32) need a dialect to be written in (§8 Q2).

### 7.6 What a user would see

- `chronicle --env prod` on a Spark project, with `prod` declaring a Polaris catalog. Unknown tables and columns are reported against observed Iceberg metadata, and certainty names the snapshot read.
- `chronicle-lint` on a migration that drops an Iceberg table: *likely loss* or *rebuildable for 7 days from snapshots*, from the retention property (D62).
- `chronicle-inspect` between two refreshes: column `amount` renamed to `amount_usd` as a fact (same field id), not a "possible rename".
- In the editor: hovering a column in a Trino query over an Iceberg table shows the Iceberg type, the mapped Trino type and the field's `doc`.
- A finding that the Spark and Trino representations of view `sales.daily` disagree, pointing at both SQL strings in the view's metadata.

### 7.7 Order of work

This all comes after the milestones it builds on. A rough order:

1. **Key shape** (M24, D11): open `ObjectKey` with typed paths of any depth (§5.2, §5.3). This is needed for any non-three-level engine anyway.
2. **Stable identity and source version** as built-in property definitions (M24 and M28, §5.1, §5.5).
3. **Offline Iceberg reader** (after M28): read saved REST responses or `metadata.json` files into observed facts. No network.
4. **Views** (with M31's second full dialect): parse, bind and compare representations (§7.3).
5. **REST driver** in `chronicle-connect` (§7.5), once D31 allows retrieval requests.
6. **Retention and safety net** in `chronicle-lint` (§5.7).
7. **Ossie models** (§7.4), if Ossie adoption justifies it.

## 8. Open questions

- **Q1. Retrieval requests.** Should D30 and D31 allow a non-SQL retrieval form (REST endpoint plus JSON path), or should Iceberg be reached only through an engine? Deciding the second loses field ids and view representations.
- **Q2. Declaration dialect.** D29 says external definitions become SQL, and D32 that generated declarations are committed. Iceberg has no SQL dialect. Should declarations for a shared catalog be written in one engine's dialect (Spark DDL), in an `iceberg` declaration dialect with Iceberg types, or once per engine that mounts the catalog?
- **Q3. Name folding across engines.** Iceberg names are exact. Trino folds unquoted names to lower case, Spark compares names case-insensitively by default, Snowflake folds to upper case. A table named `Orders` in Polaris may be unreachable unquoted from one engine and reachable from another. Is this a correctness finding per engine, and where does the engine's view of the shared catalog's case rules live (D61 hook or environment)?
- **Q4. Observed lineage.** Polaris ingests OpenLineage. Should Chronicle read it as observed lineage and compare it with inferred lineage (D26, D34), or is that out of scope under D14?
- **Q5. Ossie.** Is reading Ossie models in scope for Chronicle, or for a layer above it? The opportunities research (`research.md` §2) treats Ossie as an interchange format other tools convert to.

## 9. Sources

- Apache Polaris, `main` at `2a9e6e2ea8cc95c279d6700bfd1848e7e67f1843`: `polaris-core/src/main/java/org/apache/polaris/core/entity/` (`PolarisEntityCore`, `PolarisBaseEntity`, `PolarisEntityType`, `PolarisEntitySubType`, `EntityNameLookupRecord`, `PolarisEntitiesActiveKey`, `PolarisGrantRecord`, `PolarisPrivilege`), `core/persistence/` (`PolarisMetaStoreManager`, `BasePersistence`, `dao/entity/BaseResult`, `resolver/ResolvedPathKey`), `core/semantic/SemanticModelEntity`, `core/policy/`, `core/connection/ConnectionType`, `extensions/semantic-models/`, `spec/polaris-catalog-apis/semantic-models-api.yaml`, `CHANGELOG.md`. https://github.com/apache/polaris
- Apache Iceberg table and view specs (table metadata, schemas and field ids, snapshots and refs, view versions and representations): https://iceberg.apache.org/spec/ and https://iceberg.apache.org/view-spec/
- Chronicle: `rust/crates/chronicle-catalog/src/` (`key.rs`, `memory.rs`, `change.rs`), [decisions.md](../../rust/crates/chronicle/decisions.md), [roadmap.md](../../rust/crates/chronicle/roadmap.md), [conventions.md](../../rust/crates/chronicle/conventions.md)
- Earlier comparison: [research.md](research.md) §4, "Comparison with Apache Polaris"
