# Hardening-21 Dropped or misread syntax that milestones own

Type: task
Status: open
Blocked by: none

## Goal

Every finding that belongs to a milestone has a place there. No code changes.

## Owned already

- constraint kinds, `NOT NULL`, `IF NOT EXISTS`, `TEMPORARY` and `OR REPLACE` are dropped, and a missing type becomes `""` (`lower_column`): `chronicle-m20-base/17`
- `NULL`, `TRUE` and `CURRENT_DATE` lower as columns: fixed by M20-29, resolved and archived: `chronicle-archive/chronicle-m20-base/issues/29-literal-words.md`
- a dialect cannot remove an inherited ANSI expression form: `chronicle-m20-base/03` ("removing an inherited form")
- `x::type` in ANSI: `chronicle-m20-base/03`
- `IF [NOT] EXISTS` accepted everywhere: M26's spec, ticket title 2

## To place

- **types** of the shared catalog reach every dialect (`BLOB`, `BYTEA`, `TEXT`, `BOOL`). roadmap.md gives this to M20 together with removing expression forms, but `chronicle-m20-base/03` names only the forms. Propose adding types there
- `INTEGER(10K)`: roadmap.md gives it to M23, whose spec has no title for it. Propose one, a rule for size arguments per type, with Postgres's `NUMERIC(1000,-2)` and Snowflake's `NUMBER(38,0)` (07)

## Done when

- the user has agreed the two additions, and they are made without a conflict with the M20 session
