# M11-01 pg_dump snapshot reader

Type: task
Status: open
Blocked by: chronicle-m07-names/07, chronicle-m07-names/08, chronicle-m06-dialects/03

## Goal

Snapshots are a catalog source. Reading one is dialect-specific.

## Slice

A real schema-only `pg_dump` loads into the catalog with no findings.

## Touches

- Postgres snapshot reader: skip `\connect`, `\restrict`, `COPY ... FROM stdin` data; honour `SET` and `set_config('search_path', ...)`; apply `ADD CONSTRAINT`, `CREATE SEQUENCE ... OWNED BY`, defaults; parse ownership, `GRANT` and extensions and bind the names they mention, storing nothing about access (decisions.md D15); `COMMENT ON` becomes a description (D17)
- client meta-commands and `COPY ... FROM stdin` data are not SQL: the reader removes them before parsing, so they never reach the parser
- grammar for the dump statements the parser rejects today (`GRANT`, `COMMENT ON`, `CREATE SEQUENCE ... OWNED BY`, `ALTER ... OWNER TO`, `CREATE EXTENSION`): added here, in the core grammar or as Postgres syntax hooks (M6-03); M6-02 leaves pg_dump specifics to this ticket
- CLI flag to pass a snapshot (name decided here)

## Done when

Tests first (conventions.md).

- a committed schema-only dump fixture loads with zero findings
- tests for each skip/honour/apply rule
- test: each newly parsed dump statement gives no syntax error in a snapshot file

## Out of scope

- MySQL and other dump formats

## Docs

- roadmap.md
- README.md using it
