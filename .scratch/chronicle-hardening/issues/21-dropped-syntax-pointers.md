# Hardening-21 Dropped or misread syntax that milestones own

Type: task
Status: open
Blocked by: none

## Goal

Every finding that belongs to a milestone has a place there. No code changes.

## Owned already

- constraint kinds, `NOT NULL`, `IF NOT EXISTS`, `TEMPORARY` and `OR REPLACE` are dropped, and a missing type becomes `""` (`lower_column`): `chronicle-m20-base/17`
- `NULL`, `TRUE` and `CURRENT_DATE` lower as columns: fixed by M20-29, resolved and archived: `chronicle-archive/chronicle-m20-base/issues/29-literal-words.md`
- Postgres and Snowflake inherit ANSI expression forms they do not have: `chronicle-m20-base/30`, where neither extends `ansi`
- the shared catalog's types reach every dialect (`BLOB`, `BYTEA`, `TEXT`, `BOOL`): `chronicle-m20-base/30`, where each states its own types
- `x::type` in ANSI: `chronicle-m20-base/03`
- `IF [NOT] EXISTS` accepted everywhere: M26's spec, ticket title 2

## To place

- `INTEGER(10K)`: roadmap.md gives it to M23, whose spec has no title for it. Propose one, a rule for size arguments per type, with Postgres's `NUMERIC(1000,-2)` and Snowflake's `NUMBER(38,0)` (07)

## Done when

- the user has agreed the addition, and it is made without a conflict with the M20 session
