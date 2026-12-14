# Opportunities and security

> **Settled, kept as research** (14 December 2026). The data-safety, fix-precedence, operational, retirement and dbt questions this raised are settled by D62 to D67 in [decisions.md](../../rust/crates/chronicle/decisions.md); scheduled work is in [roadmap.md](../../rust/crates/chronicle/roadmap.md) and unscheduled work in `.scratch/chronicle-later/`. Crate names and plans below (`chronicle-lineage`, the relational IR, the manifest) predate D28, D35 and D37.

As of 13 December 2026.

The opportunity is a neutral change-safety layer for data warehouses. Chronicle, the Rust SQL front end in the `abuadan/monorepo` repository (`rust/crates/chronicle*`, branch `chronicle-roadmap`), is the right engine for it once a handful of gaps are closed. This plan records what we learned about the modern data stack, where the market gap sits, what Chronicle is missing, and how it should handle security.

## Contents

1. [Aims and scope](#1-aims-and-scope)
2. [Background: the data stack](#2-background-the-data-stack)
3. [How small teams run it](#3-how-small-teams-run-it)
4. [The opportunity: a warehouse change-safety layer](#4-the-opportunity-a-warehouse-change-safety-layer)
5. [Chronicle today](#5-chronicle-today)
6. [Chronicle gaps, holes and issues](#6-chronicle-gaps-holes-and-issues)
7. [Security: SQL injection and Chronicle's own attack surface](#7-security-sql-injection-and-chronicles-own-attack-surface)
8. [Prioritised plan](#8-prioritised-plan)
9. [Risks and open questions](#9-risks-and-open-questions)
10. [Sources](#10-sources)

---

## 1. Aims and scope

Stated aims:

1. **Know before you merge.** Any change to SQL files, migrations or warehouse objects shows what it will create, change, break or destroy before it runs.
2. **No silent data loss.** Changes that lose data that cannot be rebuilt are blocked or explicitly approved. The decision is made from metadata only, never row values.
3. **One definition per thing.** Duplicate or conflicting definitions of tables and metrics are found and flagged.
4. **Fit small teams.** One data or DevOps engineer can adopt it read-only in a day, with nothing new to host.
5. **Secure by construction.** Injection-prone SQL is reported, and Chronicle itself never becomes an injection or data-exposure vector.

Out of scope:

- Applying migrations. Existing runners (Flyway, schemachange, Atlas, Alembic, Terraform, Snowflake DCM) do that.
- Query planning or optimisation (already a Chronicle non-goal).
- Injection analysis of application code (Chronicle can serve as a library for such tools, but does not do it itself).

---

## 2. Background: the data stack

### Apache Ossie (incubating)

- Formerly **Open Semantic Interchange (OSI)**, launched September 2025 by Snowflake, Salesforce, dbt Labs, BlackRock, RelationalAI and others. It entered the Apache Incubator on 22 June 2026 as Apache Ossie.
- An open, vendor-neutral **specification** (JSON/YAML) for business metrics, dimensions and their relationships, so every BI, analytics and AI tool can share one definition of a KPI.
- A model (draft 0.2.0.dev0) holds `datasets` (logical tables with a `source`), `fields` (with optional `dimension.is_time`), `relationships` (many-to-one joins), `metrics` (aggregate expressions), `ai_context` (instructions, synonyms, examples) and `custom_extensions` (vendor data).
- **Expressions carry several dialects** side by side (`ANSI_SQL`, `SNOWFLAKE`, `DAX`, ...), so each tool uses the one it understands.
- Converters exist for dbt MetricFlow, Apache Polaris and Snowflake semantic models. Microsoft is building a Power BI converter, and Google is joining.
- It is an **interchange format, not a query engine**: it moves definitions between semantic layers and does not replace them.

### dbt and its position

- dbt Labs co-founded OSI and released **MetricFlow** (the dbt Semantic Layer engine) as open source under Apache 2.0 in October 2025. MetricFlow is a reference implementation for Ossie.
- Fivetran and dbt Labs **completed their merger on 1 June 2026** (announced 13 October 2025). Fivetran also bought Tobiko Data (SQLMesh, SQLGlot) in September 2025. One company now owns the leading loader, the leading transformation tool and its main rival.
- dbt v2 / the Fusion engine (Rust) adds SQL comprehension, column-level lineage and state-aware builds.
- Effect on dbt: metric lock-in goes away, so dbt competes on authoring, governance, testing and the hosted Semantic Layer (still proprietary). The open questions are how faithfully dbt-only features survive conversion, and whether Ossie YAML becomes the main place metrics are written.

### Getting raw data in (the "EL" before dbt's "T")

dbt does not load data. Raw tables are filled by:

| Method | Typical use |
|---|---|
| Managed connectors (Fivetran, Airbyte, Stitch, warehouse-native connectors) | SaaS apps and operational databases |
| Warehouse loading (`COPY INTO`, Snowpipe, Auto Loader, `bq load`, external tables) | Files landed in S3/GCS/Azure |
| Custom scripts (`dlt`, Python) run by an orchestrator | Niche or internal APIs |
| Streaming / CDC (Debezium + Kafka, warehouse streaming) | Near real-time needs |

dbt meets this layer through `sources:` (with freshness checks), `seeds` (small lookup CSVs only) and thin `stg_` staging models. The raw layer is treated as read-only to dbt.

---

## 3. How small teams run it

Principle for a team with one data or DevOps engineer: **host as little as possible**. Pay for managed services for the boring parts, and spend the engineer's time on models, custom sources and security.

### Scheduling and orchestration

| Level | Setup | When to move up |
|---|---|---|
| 1 | Connectors on their own schedule; dbt via dbt Cloud jobs or a GitHub Actions cron | Timing gaps cause dbt to run before loads finish |
| 2 | Loads trigger dbt directly; custom `dlt` loaders run in the same workflow | Real cross-system dependencies, backfills, partial reruns |
| 3 | A **hosted** orchestrator (Dagster+, Astronomer, Prefect Cloud) | Self-hosted Airflow is rarely worth it for a small team |

Always: CI on every pull request (slim CI, `state:modified+`), source freshness checks before builds, and alerts to a shared channel.

### Access security (role-based)

- Separate databases: `RAW` (written only by loaders) and `ANALYTICS` (written only by dbt), plus a dev schema per person. Separate compute warehouses for loading, transforming and reporting.
- A few roles: `LOADER`, `TRANSFORMER`, `REPORTER`, `ANALYST`, `DATA_ADMIN`. Permissions go to roles and people get roles.
- Use `FUTURE` grants so new tables pick up access automatically. Pick one level (schema or database) for them, because schema-level future grants take precedence.
- **One service user per tool** (`TYPE = SERVICE`, key-pair auth, no passwords). Secrets live in a secret store, never in the repo.
- **SSO + SCIM** maps identity-provider groups to roles, so offboarding removes warehouse access.
- dbt `+grants` keeps mart permissions version-controlled.
- PII: hash or drop sensitive columns in staging first. Add masking and row policies only when needed.
- Keep it in code (Terraform, or an idempotent `setup.sql`). Make sure two people hold admin.

### Connectors

| Source | Approach |
|---|---|
| Major SaaS, operational databases | Managed connector; never build these |
| Niche/internal APIs | `dlt` scripts in the same scheduler |
| Files | Storage + Snowpipe / `COPY INTO` / external tables |
| High-volume own database | Managed CDC first; self-host only when the bill forces it |

Cost traps: syncing unused tables, over-frequent syncs, accidental full re-syncs. Self-hosting Airbyte trades license cost for on-call time.

### SQL files, models and migrations

- One repo; layers `staging/` → `intermediate/` → `marts/`; naming `stg_<source>__<table>`, `int_`, `fct_`/`dim_`. Infrastructure in `infra/` or a sibling repo.
- **dbt models are declarative**, so they mostly need no migrations. The exceptions are incremental models (`on_schema_change`, planned full refreshes), snapshots (irreplaceable), models others depend on (contracts, model versions), objects dbt does not own (Terraform, schemachange, Flyway, Atlas), and upstream app migrations (CODEOWNERS on the app's migrations folder).
- Workflow: dev schema per person, `--defer`, PR CI with SQLFluff + build of changed models + tests, deploy on merge, keep production `manifest.json` for state comparison.

### Guardrails against data loss and duplicate definitions

1. **Ownership and grants make drops impossible**: raw tables owned by `LOADER`; dbt and humans cannot drop them.
2. **Safety net**: longer Time Travel on `RAW`; zero-copy clones before risky changes; `UNDROP`.
3. **CI checks**: fail on `DROP`, `TRUNCATE`, `DELETE FROM`, `CREATE OR REPLACE TABLE` in migrations, and on any model targeting `raw`; Terraform plans posted to PRs with `prevent_destroy` on critical objects.
4. **Versioned migrations run once**, tracked with checksums; fixes are new scripts, never edits.
5. **Duplicate models**: one staging model per raw table, `dbt-project-evaluator`, primary-key tests, CODEOWNERS on marts, metrics defined once in a semantic layer.
6. **Weekly drift and orphan reports** (warehouse objects vs. `manifest.json` and Terraform state).

---

## 4. The opportunity: a warehouse change-safety layer

### The gap

The tools that exist each see one part of the warehouse:

| Creator | Example | Who knows it exists |
|---|---|---|
| Loader | `raw.stripe.payments` | Only the loader |
| Migration tool / Terraform / Snowflake DCM | Stages, pipes, roles | Only that tool |
| dbt / SQLMesh | Models, snapshots, incrementals | Only dbt |
| Humans with admin roles | "temp" tables, quick fixes | Nobody |
| BI tools | Extracts, derived tables | Only the BI tool |

So nothing can answer the three questions that matter: **Will this change destroy data? Is this thing defined more than once? Can this table be rebuilt if we lose it?** Teams rebuild the guardrails above by hand, usually after an incident.

### The product

A "terraform plan for the whole warehouse that knows what data can't be replaced." It sits above existing tools and replaces none of them.

1. **Inventory** of every object, with owner (which system and repo created it), **rebuild class** (rebuildable / expensive / reloadable from source / irreplaceable) and orphan status.
2. **One combined plan per pull request** merging dbt diffs, migration scripts and Terraform plans, reported as consequences: data permanently lost, models rebuilt, metrics and dashboards affected.
3. **Policies** enforced in CI and optionally as generated grants (e.g. irreplaceable objects need two approvals and an automatic clone).
4. **Definition guard** finding tables and metrics that compute the same thing differently, including against Ossie metrics.
5. **Drift and orphan reports** on a schedule.

Why a newcomer can win: incumbents are each tied to one area (Fivetran + dbt Labs to its own engine, Snowflake DCM to Snowflake, migration tools to application databases); small teams feel this most; version one can be **read-only**; AI agents writing models and migrations raise the need for automatic checks.

### Comparison with Apache Polaris

Polaris (Apache top-level project since February 2026) is an Iceberg REST **catalog** with RBAC, credential vending, federation, generic tables (Delta, Hudi) and a policy store for table maintenance. It answers "what is this table and may this engine access it?" at request time. The change-safety layer answers "where did this come from, can we rebuild it, and what will this PR do?" before merge.

| | Polaris | Change-safety layer |
|---|---|---|
| Acts | At request time | In the pull request |
| Covers | Iceberg tables/views, generic tables, federated catalogs | All warehouse objects, dbt, migrations, Terraform, loaders |
| Provenance and rebuild classes | No | Core |
| Duplicate logic | Names only | Logic and metrics |
| Enforcement | Strong (refuses requests) | CI, plus generated grants/policies |

They work together: Polaris is a **source** (tables, snapshot retention) and an **enforcement point** (generated grants or OPA rules). Polaris weakens the pitch for fully-Iceberg teams (snapshot rollback), so the first market is **warehouse-native teams on Snowflake or BigQuery**.

### Detecting data loss without reading data

> **Loss = a destructive operation × on an object that can't be rebuilt × with no safety net**

1. **Destructive operation**, from parsing the change: `DROP`, `TRUNCATE`, `DELETE` without `WHERE`, `CREATE OR REPLACE TABLE`, `DROP COLUMN`, type narrowing, Terraform replacement, dbt full refresh of incrementals, snapshot config changes, materialization/schema/alias changes, `sync_all_columns`, loader target changes, **lowered retention**.
2. **Rebuildability**, from lineage and provenance (dbt manifest, query/access history, loader APIs, migration history, Terraform state):

    ```text
    rebuildable(obj):
      snapshot                         → NO
      dbt view/table                   → all inputs rebuildable or safe
      dbt incremental                  → YES if source keeps full history, else NO beyond its window
      loader table                     → YES if re-sync supported and source keeps history, else NO
      human/unknown                    → UNKNOWN (ask the user once)
    ```

3. **Safety net**, from settings: Time Travel/Fail-safe retention, Iceberg snapshot expiry, recent clones/backups.

Numbers without rows: row counts and bytes from `INFORMATION_SCHEMA`; min/max dates from partition metadata or Iceberg/Parquet column bounds; column usage from access history. **Permissions are metadata-only** (Snowflake `REFERENCES` + governance database roles; BigQuery `metadataViewer`). An optional **clone dry-run** in the customer's account compares structure and counts before/after.

Cannot detect without data: wrong values written by `UPDATE`/`MERGE` logic (link to data-diff tools), undocumented manual dependencies, unconfirmed source retention. Output therefore uses three levels: **certain loss**, **likely loss**, **rebuildable**.

---

## 5. Chronicle today

Chronicle is a lossless, dialect-extensible SQL compiler front end in Rust: lexer → parser (Rowan CST) → owned AST → binder + types → semantic model → relational summary → lineage, with a catalog fed by project files, migrations, snapshots and (later) connectors.

Status as of 12–13 December 2026:

| Area | State |
|---|---|
| Parser, dialect builder, diagnostics, `chronicle --check` (M0–M5) | Done |
| Dialect registry; minimal Postgres; Snowflake as a wiring example (M6) | In progress |
| Owned AST, catalog, binder: unknown tables in one file (M7-01) | Started |
| `SchemaChange` | `Create` only |
| Views, CTEs, set operations, DML, directories | Not checked yet (M7 tickets) |
| Types (M8), migrations (M9), lineage + manifest (M10), snapshots/drift (M11), statistics (M12), lint (M13), LSP (M14), connectors (M15) | Planned |

Strong foundations for this plan: `SchemaChange` history with file and span; stable `ObjectKey`s plus AST fingerprints for comparing commits; catalog sources compared side by side with drift; "never row values" (R10); metadata-only connectors.

---

## 6. Chronicle gaps, holes and issues

Measured against the aims in section 1. Most are gaps in the **plan**, not defects in finished work.

| # | Gap | Severity | Aim |
|---|---|---|---|
| 1 | No model of data impact | High | 1, 2 |
| 2 | Rerun-safety lints push toward silent drops | High | 2 |
| 3 | "Unknown is not wrong" is unsafe for impact checks | High | 2 |
| 4 | No "what does this change do" comparison command | High | 1 |
| 5 | No machine-readable CI output | High | 1, 4 |
| 6 | No knowledge of what is deployed (migration history) | Medium | 1 |
| 7 | One environment at a time; no promotion view | Medium | 1 |
| 8 | Catalog holds relations only | Medium | 2, 5 |
| 9 | dbt support loses materialization | Medium | 2 |
| 10 | No live-database safety rules for migrations | Medium | 1 |
| 11 | First dialect may not match first market | Decision | 4 |
| 12 | No stated non-goal on applying migrations | Decision | scope |
| 13 | No orphan, unused-object or deprecation handling | Low | 3 |

### 6.1 No model of data impact

The roadmap checks validity ("is this SQL valid at this step?") but never impact ("does this destroy data?"). `SchemaChange` will record that a drop happened, not what was lost. There are no rebuild classes, and DML (`DELETE`, `TRUNCATE`, `UPDATE`) is not checked until M7-08 and then only for names.

**Fix:** a `chronicle-impact` crate (or part of M9/M10) giving every `SchemaChange` and DML statement a data effect: `None | Rebuildable | Reloadable | Loses(columns/rows/history) | Unknown`, using lineage for rebuildability. Add the data-effect fields to `SchemaChange` in M9-01 so producers and consumers are not changed twice.

### 6.2 Rerun-safety lints push toward silent drops

M13 recommends `DROP TABLE IF EXISTS` and allows `DROP TABLE IF EXISTS x; CREATE TABLE x` in project files. That is correct for idempotency but makes destructive drops silent and repeatable.

**Fix:** a **data-safety** lint family that takes precedence: `CREATE OR REPLACE TABLE` in migrations, `DROP COLUMN`, type narrowing, `TRUNCATE`, `DELETE`/`UPDATE` without `WHERE`, dropping objects with downstream lineage. The `IF EXISTS` fix is never offered automatically on a data-losing drop.

### 6.3 "Unknown is not wrong" is unsafe for impact checks

The core rule makes unknown metadata `Partial`, never an error. For data loss that is backwards: a drop on an object Chronicle knows nothing about produces no finding.

**Fix:** record in `decisions.md` that impact and security analysis use **"unknown is risky"**: at least a warning, with the reason.

### 6.4 No comparison command

Keys, fingerprints, commit comparison and the manifest are designed (M10-04/05), but nothing uses them for a change plan.

**Fix:** a milestone after M10-05:

```sh
chronicle --dialect postgres --migrations migrations/ --project models/ --compare main
```

Output: objects created/changed/dropped, data effect per object, downstream objects affected, references that break.

### 6.5 No machine-readable CI output

`decisions.md` drops JSON and `--format json`. A lifecycle tool lives in pull requests.

**Fix:** SARIF output for code-scanning annotations; a Markdown PR summary; exit codes by severity; a **baseline file** so existing repos can adopt without fixing every old finding; diagnostics required in the M10 manifest.

### 6.6 No knowledge of what is deployed

Nothing reads migration history tables (`flyway_schema_history`, `schema_migrations`, `alembic_version`, schemachange history). Chronicle cannot report pending migrations, **edited-after-apply** checksums, out-of-order or duplicate versions, or whether production matches migration N.

**Fix:** a `MigrationHistory` source read from a connector or dump, compared side by side, with those findings in `chronicle-migrate`. Extends Q1.

### 6.7 One environment at a time

M7-07 and the M9-01 note state one environment per run. The lifecycle is dev → staging → prod.

**Fix:** after M15, compare environments as sources: which migrations are applied where, staging ahead of prod, prod hot-fix drift.

### 6.8 Catalog holds relations only

The snapshot reader ignores grants, ownership and comments; statistics target query quality.

**Fix:** add ownership and grants (they decide whether a drop is possible), more object types (sequences, functions, schemas, roles; stages, pipes, tasks, masking and row-access policies), and impact metadata (created/last-altered, bytes, retention window). All metadata, consistent with R10.

### 6.9 dbt support loses materialization

Checking through `target/run/` cannot tell view, table, incremental or **snapshot** apart, which is exactly the rebuildability difference.

**Fix:** read materialization from `manifest.json`/`run_results.json` as input metadata; record an explicit exception to "no serde" for reading.

### 6.10 No live-database safety rules for migrations

Missing: Postgres type changes that rewrite tables, `CREATE INDEX` without `CONCURRENTLY`, `NOT NULL` columns without defaults on large tables, long locks, non-transactional statements (only a "later idea").

**Fix:** dialect-aware rules in M13, made smarter by M12 table sizes.

### 6.11 First dialect vs first market

Postgres is the first target; Snowflake is a wiring example. Analytics teams are mostly on Snowflake/BigQuery, with risky statements such as `CREATE OR REPLACE TABLE`, `CREATE OR ALTER`, `CLONE`, `UNDROP`, `TRANSIENT` and retention settings.

**Decision needed:** Postgres-first suits application-migration repos; Snowflake-first suits the warehouse change-safety market.

### 6.12 No stated non-goal on applying migrations

**Decision:** Chronicle checks and plans; runners apply. The `--compare` plan gates the apply step in CI. This keeps Chronicle away from write credentials and transaction handling.

### 6.13 No retirement handling

Drift finds disagreements, not **orphans** (objects nobody defines), **unused objects** (no downstream lineage, not queried), or a **deprecation path** (mark an object, fail PRs that add new reads).

**Fix:** after M10 and M11.

---

## 7. Security: SQL injection and Chronicle's own attack surface

Chronicle treats injection as two problems: spotting injection-prone SQL, and never becoming a vector itself.

### 7.1 Scope

- In scope: dynamic SQL inside SQL (PL/pgSQL `EXECUTE`, Snowflake/BigQuery `EXECUTE IMMEDIATE`, stored procedures) and templated SQL (Flyway `${x}`, psql `:var`, compiled dbt).
- Library use: application-code linters extract SQL strings with holes and hand them to Chronicle's tier-2 check.
- **Decision to record:** Chronicle reports injection-prone patterns; it does not prove a codebase free of injection.

### 7.2 Classify each hole by grammatical position

| Hole position | Example | Finding | Fix |
|---|---|---|---|
| Value | `'... WHERE id = ' \|\| p_id` | Warning: use a bind parameter | `EXECUTE '... $1' USING p_id` |
| Identifier | `'SELECT * FROM ' \|\| p_table` | Warning unless quoted | `format('%I', ...)`, `quote_ident()`, Snowflake `IDENTIFIER()` |
| Keyword / fragment | `'ORDER BY x ' \|\| p_dir` | **Error by default** | `CASE` allow-list or separate constant statements |
| Unknown | `EXECUTE v_sql` | Warning: cannot check | Build from checked parts |

A hole is parsed as the smallest thing the grammar allows at its position; if the statement only parses with the hole as several tokens, it is a fragment. Safe wrappers are declared per dialect in the M8 function catalog (Postgres `%I`/`%L` safe, `%s` not).

### 7.3 Light taint tracking

- Sources: procedure/function parameters, session variables, optionally values from user-writable tables (second-order, opt-in).
- Propagation: assignment, concatenation, `format`, `CONCAT`.
- Sanitizers: safe wrappers, `CASE` allow-lists, casts to non-text types.
- Sinks: `EXECUTE`, `EXECUTE IMMEDIATE`, `PREPARE` from strings, `dblink_exec`, and `COPY ... PROGRAM` (its own rule).
- Needs procedural bodies, currently parked; move PL/pgSQL `EXECUTE` and Snowflake procedures earlier if security is a goal.

### 7.4 Privilege-aware severity

- `SECURITY DEFINER` functions with dynamic SQL: hole findings become errors.
- `SECURITY DEFINER` **without `SET search_path`**: a cheap lint for a known privilege-escalation issue.
- Snowflake `EXECUTE AS OWNER` procedures: same treatment.

### 7.5 Chronicle's own attack surface

- **Placeholder substitution by token, not text.** A supplied value that does not lex to exactly one token of the expected kind is rejected, so substitution never changes a statement's structure.
- **Connectors (M15) never concatenate names into metadata queries.** Bind parameters only, and read-only metadata roles. Add both to M15-01's "done when".
- **Hostile input:** keep R4 (no panics), fuzzed invariants, `SourceText` limits and the dynamic-SQL depth limit; add a cap on total nested expansion.
- **Keep R10:** never echo literal contents, so payloads do not spread into CI logs or PR comments.

### 7.6 Output

- Tier 3 ("bare variable: unchecked") becomes a **warning** in a `security` lint family (consistent with 6.3), switchable with `--deny security`.
- Two labels per finding: at the sink and at the value's source. Mechanical fixes offered (`|| p_id ||` → `$1 ... USING`, `%s` → `%I`/`%L`).

```text
warning[security::identifier-hole]: table name built from a parameter without quoting
  --> procs/purge.sql:14:21
   |
 3 | CREATE FUNCTION purge(p_table text) ... SECURITY DEFINER
   |                       ------- value comes from this parameter
...
14 |   EXECUTE 'DELETE FROM ' || p_table || ' WHERE created < now() - interval ''90 days''';
   |                             ^^^^^^^ used as a table name
   = help: use format('DELETE FROM %I WHERE ...', p_table)
   = note: raised to an error because the function is SECURITY DEFINER
```

---

## 8. Prioritised plan

### Phase 0: decisions (no code)

- [ ] Record "unknown is risky" for impact and security analysis (6.3).
- [ ] Choose the first dialect for the lifecycle market: Postgres or Snowflake (6.11).
- [ ] Record "Chronicle checks and plans; runners apply" as a non-goal (6.12).
- [ ] Record the injection scope: patterns reported, safety not proven (7.1).
- [ ] Record an exception allowing JSON **input** (dbt manifest, run results) while keeping the no-JSON-output rule (6.9), and SARIF as a CI output (6.5).

### Phase 1: cheap, high-value

- [ ] Add data-effect fields to `SchemaChange` in M9-01 (6.1).
- [ ] `SECURITY DEFINER` without `SET search_path` lint (7.4).
- [ ] Token-level placeholder substitution rule, before placeholders are built (7.5).
- [ ] Safe metadata queries and read-only roles in M15-01's "done when" (7.5).
- [ ] SARIF output, Markdown summary, severity exit codes, baseline file (6.5).

### Phase 2: the change-safety core

- [ ] Data-safety lint family in M13, taking precedence over rerun-safety (6.2).
- [ ] `chronicle-impact` with rebuild classes from lineage (6.1).
- [ ] `--compare <ref|manifest>` change plan after M10-05 (6.4).
- [ ] dbt materialization from `manifest.json` (6.9).
- [ ] `MigrationHistory` source: pending, edited-after-apply, out-of-order (6.6).

### Phase 3: breadth

- [ ] Grants, ownership, more object types and impact metadata in the catalog (6.8).
- [ ] Hole classification, safe wrappers and taint through procedures (7.2, 7.3).
- [ ] Live-database migration rules (6.10).
- [ ] Environment comparison (6.7).
- [ ] Orphans, unused objects and deprecation (6.13).

### Milestone placement

| Item | Milestone |
|---|---|
| Data-effect fields on `SchemaChange`; migration history findings | M9 |
| `chronicle-impact`; `--compare`; diagnostics in the manifest | After M10 |
| Grants and object types from dumps; drift extensions | M11 |
| Table sizes for live-database rules | M12 |
| Data-safety, security and live-database lint families | M13 |
| Safe metadata queries; impact metadata; environments | M15 |
| dbt materialization | M7-09 research / later |
| Procedural bodies for taint | Move earlier than "later" |

---

## 9. Risks and open questions

- **Fivetran + dbt Labs could build the change-safety layer.** They see loaders, transformation and SQLMesh. Defence: neutrality across loaders, runners and warehouses, plus the irreplaceable-data focus.
- **Rebuild classes must be accurate.** A wrong "rebuildable" label loses trust in one incident. Infer where possible; confirm important ones with the user.
- **Will teams pay for prevention?** Interview 15–20 small data teams about recent drops, duplicate definitions and their cost.
- **Integration load.** Start narrow: Snowflake + dbt + Fivetran/Airbyte + Terraform/schemachange.
- **Polaris and Iceberg** reduce loss risk for lakehouse teams; treat them as integrations, not the first market.
- **Static analysis limits.** No guarantee of finding wrong values or all injection paths; output must state confidence.
- Open: should Chronicle read migration-tool configs to fill environments? How are rebuild-class confirmations stored (manifest, file, comment)? Q1 (snapshot as migration baseline) remains open in the roadmap.

---

## 10. Sources

- Apache Incubator, Ossie status: https://incubator.apache.org/projects/ossie.html
- Ossie / OSI repository: https://github.com/open-semantic-interchange/OSI
- Ossie core spec: https://github.com/apache/ossie/blob/main/core-spec/spec.md
- Ossie updates: https://ossie.apache.org/updates/
- CIO, Microsoft and Google back Apache Ossie: https://www.cio.com/article/4229751/microsoft-google-back-apache-ossie-to-make-enterprise-data-and-ai-platforms-more-interoperable.html
- DataHub, Ossie vs MetricFlow, LookML and Cube: https://docs.datahub.com/docs/standards/apache-ossie-vs-metricflow-lookml-cube
- dbt Labs, open-sourcing MetricFlow: https://www.getdbt.com/blog/dbt-labs-affirms-commitment-to-open-semantic-interchange-by-open-sourcing-metricflow
- Snowflake, dbt and Snowflake semantic views with Ossie: https://www.snowflake.com/en/blog/engineering/dbt-snowflake-semantic-views-apache-ossie/
- Fivetran + dbt Labs merger completion: https://www.fivetran.com/press/fivetran-dbt-labs-complete-merger-to-create-the-data-infrastructure-for-trusted-ai-agents
- Fivetran acquires Tobiko Data: https://www.fivetran.com/press/fivetran-acquires-tobiko-data-to-power-the-next-generation-of-advanced-ai-ready-data-transformation
- Fivetran + dbt Labs, dbt v2 and dbt State: https://www.hpcwire.com/bigdatawire/this-just-in/fivetran-dbt-labs-announces-new-capabilities-to-make-enterprise-data-agent-ready/
- Snowflake DevOps and DCM Projects: https://docs.snowflake.com/developer-guide/builders/devops
- schemachange: https://github.com/Snowflake-Labs/schemachange
- Atlas for Snowflake: https://atlasgo.io/guides/snowflake/automatic-migrations
- Bytebase with Snowflake: https://bytebase.com/docs/tutorials/database-change-management-with-snowflake
- Apache Polaris graduates: https://polaris.apache.org/blog/2026/02/19/apache-polaris-graduates-to-top-level-project/
- Polaris 1.5 release notes (Snowflake blog): https://www.snowflake.com/en/blog/engineering/apache-polaris-1-5-release/
- Polaris 1.6 release notes (Snowflake blog): https://www.snowflake.com/en/blog/engineering/apache-polaris-1-6-release/
- Chronicle docs (repository, branch `chronicle-roadmap`): `rust/crates/chronicle/README.md`, `roadmap.md`, `design.md`, `decisions.md`, `conventions.md`, and `.scratch/chronicle-m*/` tickets in https://github.com/abuadan/monorepo
