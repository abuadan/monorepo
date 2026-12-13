# History: opportunities and security

As of 13 December 2026. A record of the conversation that produced `Opportunities and security.md` (now [`research.md`](research.md)): each question in order, the answer in brief, and what it added to the plan.

## Timeline

| # | Question | Answer in brief | What it added |
|---|---|---|---|
| 1 | What is Apache Ossie? | Formerly Open Semantic Interchange (OSI); an open, vendor-neutral spec for business metrics, dimensions and relationships; entered the Apache Incubator on 22 June 2026. | The semantic-layer context |
| 2 | How does it work? | One JSON/YAML model: datasets, fields, relationships, metrics, `ai_context`, `custom_extensions`; each expression holds several SQL dialects; converters to and from each tool. | Hub-and-spoke interchange model |
| 3 | Where does this leave dbt? | dbt Labs co-founded it and open-sourced MetricFlow as a reference implementation; Ossie moves definitions but runs no queries, so dbt competes on authoring, governance and its hosted layer. | dbt's position; lock-in removed |
| 4 | How do companies get raw data into the warehouse before dbt? | dbt does only the "T"; loading is done by managed connectors, warehouse `COPY`/Snowpipe/external tables, custom scripts, or CDC; dbt meets it through sources, freshness, seeds and staging models. Fivetran and dbt Labs merged on 1 June 2026. | The ELT picture |
| 5 | How do small companies schedule this and secure access? | Simple schedulers first (connector timers, dbt Cloud, GitHub Actions), hosted orchestrators later; warehouse RBAC with a few roles, a service user per tool, SSO, dev/prod split, PII masking. | Small-team baseline |
| 6 | "You glossed over it": how does a team with one data or DevOps engineer really do it? | Host as little as possible; concrete Snowflake role SQL with future grants and service users; SSO/SCIM; dbt `+grants`; buy-script-host table for connectors; three orchestration levels with a GitHub Actions example; runbook and bus-factor practices. | The detailed playbook |
| 7 | How do teams manage SQL files, migrations and models? | One repo with staging/intermediate/marts; dbt models are declarative so mostly need no migrations; exceptions are incrementals, snapshots, shared marts, infrastructure and upstream app migrations; PR workflow with dev schemas, `--defer`, SQLFluff and slim CI. | Repo and workflow conventions |
| 8 | How do they know migrations aren't dropping raw tables or redefining `orders` several times? | Ownership and grants make drops impossible; Time Travel and clones as a safety net; CI checks for destructive SQL; Terraform plans with `prevent_destroy`; versioned migrations with checksums; `dbt-project-evaluator` and primary-key tests; drift checks. | The guardrail layers |
| 9 | Define a real gap for a one-stop SQL lifecycle tool | The tools each see one part of the warehouse; nothing answers "will this destroy data, is it defined twice, can it be rebuilt?" Proposed a neutral change-safety layer: inventory with rebuild classes, one combined PR plan, policies, definition guard, drift reports. | **The opportunity** |
| 10 | How is this different from connecting tools to Apache Polaris? | Polaris is a run-time Iceberg catalog (access, credentials, federation); the layer is a pre-merge change reviewer with provenance and rebuildability. Polaris is a source and enforcement point; it weakens the pitch only for fully-Iceberg teams. | First market: warehouse-native teams |
| 11 | How can we tell data loss will happen without accessing the data? | Loss = destructive operation × not rebuildable × no safety net; each from code, lineage/provenance and settings; counts and date ranges from metadata; metadata-only roles; optional clone dry-run; three confidence levels. | The detection method |
| 12 | Read the Chronicle docs and find the gaps for it to become an SQL file management tool | Chronicle is a strong compiler front end but plans only validity, not lifecycle. Found 13 gaps, led by: no data-impact model, rerun lints that make drops silent, "unknown is not wrong" being unsafe for impact, no compare command, no CI output, no migration-history awareness. | **The Chronicle gap list** |
| 13 | How should Chronicle handle SQL injection? | Two problems: report injection-prone SQL (classify holes by grammatical position, per-dialect safe wrappers, light taint tracking, privilege-aware severity) and never become a vector (token-level placeholder substitution, safe connector queries, hostile-input limits, R10). | **The security plan** |
| 14 | Create a document of everything, named "opportunities and security" | A Docs artifact was started (outline and first section), then replaced on request by a Markdown file. | `Opportunities and security.md` |
| 15 | Make it an md file | Written as `Opportunities and security.md`. | Final deliverable (now `research.md`) |
| 16 | Create another document from the conversation called history-opportunities-and-security | This file. | This record |

## Key decisions and conclusions

1. **Ossie is an interchange format**, not a semantic layer; dbt stays the engine for running metrics.
2. **Small teams should host as little as possible** and rely on warehouse permissions, not code review, as the main defence against data loss.
3. **The market gap** is a neutral, read-only-first change-safety layer that knows which data can't be replaced. First market: Snowflake/BigQuery teams.
4. **Data loss can be judged from metadata alone** in most cases; the product never needs row values.
5. **Chronicle is the right engine** for that layer, but its roadmap must add data impact, a compare command, CI output and migration-history awareness.
6. **For safety and security analysis, unknown is risky**, the opposite of Chronicle's "unknown is not wrong" rule for correctness.
7. **Chronicle should check and plan, not apply** migrations.
8. **Injection handling** reports patterns without claiming proof; the cheapest wins are the `SECURITY DEFINER` without `SET search_path` lint and token-level placeholder substitution.

## Open items carried forward

- Choose Postgres-first or Snowflake-first for the lifecycle market.
- Record the Phase 0 decisions in Chronicle's `decisions.md`.
- Draft tickets in the `.scratch/` format for Phases 1–3 (offered, not yet done).
- Interview 15–20 small data teams to test willingness to pay for prevention.
- A partially filled Docs artifact named "Opportunities and security" exists from step 14 and can be deleted, or finished if a shareable doc is wanted.

## Repository reviewed

- `abuadan/monorepo`, branch `chronicle-roadmap`, latest commit `f4bc372`.
- Read: `rust/crates/chronicle/README.md`, `roadmap.md`, `design.md`, `decisions.md`, `conventions.md`; `rust/crates/chronicle-catalog/src/change.rs`; `.scratch/chronicle-m09-migrate`, `-m10-lineage`, `-m11-snapshots`, `-m13-lint`, `-m15-connectors` and `chronicle-later` specs and tickets.
