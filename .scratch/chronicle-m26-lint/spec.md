# M26 `chronicle-lint`

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md#m26-chronicle-lint)). Design: [design.md, checks](../../rust/crates/chronicle/design.md#checks). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Goal

The rule families beyond correctness ship in `chronicle-lint`, a crate on top that plugs into the core checks mechanism through public API: habits and rerun safety, data safety, operational, statistics-based and deprecation rules (D8, D62 to D64, D66, D67).

## What a user can do when it is done

`chronicle --env prod` warns about `DROP TABLE staging` (with the `IF EXISTS` fix, unless data would be lost), a migration that rewrites a large table under a lock, a read of a deprecated table, and a reserved word used as a name; `--no-lint` hides the habits family.

## Done when

- every rule has a stable name, a family, a default level, evidence and fixes where possible, and obeys `--allow`/`--deny` like correctness rules, with no lint-specific code path
- data safety reports *certain loss*, *likely loss* or *rebuildable* from lineage; unknown rebuildability is *likely loss* (D62)
- a data-safety finding withholds fixes that would make a statement more silent (D63)
- operational rules are on by default for migration files only (D64)

## Notes

- Carried from the deleted M13 tickets and M12's rules (the statistics crate is gone: statistics are catalog properties, D16).
- **Guards** (from M13-02, checked 14 December 2026, `ansi` (then `standard`) and `postgres` alike): `DROP INDEX/SCHEMA IF EXISTS` and `CREATE VIEW IF NOT EXISTS` parse; `ALTER TABLE ... ADD [COLUMN] IF NOT EXISTS`, `CREATE INDEX` and `CREATE SCHEMA` with guards do not. The missing Postgres forms are Postgres syntax hooks; the guards the ANSI grammar accepts today move out of it into each dialect's declaration. Under `ansi`, `DROP TABLE IF EXISTS t` becomes a syntax error.
- Rerun-safety rules fire only where the dialect supports the guard (D63): a dialect without `ADD COLUMN IF NOT EXISTS` gets no warning for it.
- Statistics-based rules use statistics properties; without values they say size is unknown.

## Tickets (titles; written in full when the milestone starts)

1. `chronicle-lint` and `DROP` without `IF EXISTS` (old M13-01)
2. Guards declared per dialect; ANSI guards moved out of the grammar (old M13-02)
3. `--no-lint` for the habits family (old M13-03, family part)
4. Name unnamed subqueries and columns (old M13-04)
5. Missing partition or clustering filter (old M13-05)
6. Research: what counts as relying on an unenforced key (old M13-06; D7)
7. Data safety: rebuildability through lineage, safety-net properties (D62, D67)
8. Operational rules from statement properties (D64)
9. Statistics rules: join skew, cross-join size, scan estimate (old M12-01, M12-02; D16)
10. Deprecation comments and reads of deprecated objects (D66)
11. Reserved words: the full SQL:2023 list as a lint (D82)
