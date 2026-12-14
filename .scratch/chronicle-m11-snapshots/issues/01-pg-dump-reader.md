# M11-01 pg_dump snapshot reader

Type: task
Status: open
Blocked by: chronicle-m07-names/07, chronicle-m07-names/08, chronicle-m07-names/12, chronicle-m07-names/15, chronicle-m06-dialects/03

## Goal

Snapshots are a catalog source. Reading one is dialect-specific.

## Slice

A real schema-only `pg_dump` loads into the catalog with no findings.

## Touches

- Postgres snapshot reader: skip `\connect`, `\restrict`, `COPY ... FROM stdin` data; honour `SET` and `set_config('search_path', ...)`; apply `ADD CONSTRAINT`, `CREATE SEQUENCE ... OWNED BY`, defaults; parse ownership, `GRANT` and extensions and bind the names they mention, storing nothing about access (decisions.md D15); `COMMENT ON` becomes a description (D17)
- client meta-commands and `COPY ... FROM stdin` data are not SQL: the reader removes them before parsing, so they never reach the parser
- **Postgres syntax hooks, not ANSI grammar** (none of these is ANSI SQL; GLOSSARY.md): `COMMENT ON` (binds to the description building block, D17), `ALTER ... OWNER TO`, `CREATE POLICY` and `ALTER TABLE ... ENABLE ROW LEVEL SECURITY` (bind to the access-statement building block, D15), `CREATE SEQUENCE ... OWNED BY`, `CREATE EXTENSION`, and `SELECT pg_catalog.set_config(...)` as a session change (D23). They hold for every Postgres file, not only dumps; M6-02 left them to this ticket. ANSI `GRANT` and `REVOKE` and both building blocks come from M7-12 (ownership clarified 14 December 2026)
- Postgres built-in objects that dumps name but never create (schemas `public` and `pg_catalog`, `pg_catalog` functions such as `set_config`) are catalog entries the Postgres dialect supplies with *built in* provenance (D11), so `REVOKE ALL ON SCHEMA public FROM PUBLIC` gives no finding. This is Postgres behaviour, not core. How a built-in schema relates to the stated environment is grooming item 3
- CLI flag to pass a snapshot (name decided here)

## Done when

Tests first (conventions.md).

- a committed schema-only dump fixture loads with zero findings
- tests for each skip/honour/apply rule
- test: each newly parsed dump statement gives no syntax error in a snapshot file
- test: `COMMENT ON COLUMN orders.id IS '...'` stores a description, and `COMMENT ON COLUMN orderz.id` is an unknown table
- test: `CREATE POLICY p ON orderz ...` is an unknown table; the names in the policy's body are bound, and nothing about the policy is stored (D15)
- test: under the ANSI dialect, `COMMENT ON` and `CREATE POLICY` are not accepted

## Out of scope

- MySQL and other dump formats

## Docs

- roadmap.md
- README.md using it
