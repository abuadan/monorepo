# M27 `chronicle-migrations`

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md#m27-chronicle-migrations)). Design: [design.md, migrations](../../rust/crates/chronicle/design.md#migrations). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Goal

A migration sequence is checked in its tool's order, with placeholders filled per environment, and models are checked against the schema it produces (D54 to D57, D88). `chronicle-migrations` is a crate on top that hands the base one logical source with mapped spans.

## What a user can do when it is done

A folder rule `migrations = "flyway"` on `migrations/**`, and `chronicle --env prod` reports:

```text
error[view-broken-by-drop]: dropping `orders.amount` breaks view `daily_revenue`
 --> migrations/2025/V7__drop_amount.sql:1:31
 ::: migrations/2024/V2__daily_revenue.sql:2:8 (reads `amount`)
```

## Done when

- Flyway, golang-migrate and dbmate sequences order correctly (`V2` before `V10`, `2024/` before `2025/`, repeatable after versioned), with down and undo files outside the forward sequence (D88)
- placeholders are substituted token by token with values per environment; an unfilled one gives "give `${schema}` a value for env `prod`" (D57)
- the base binds the logical source with its in-file sequential state; each file boundary resets session state (D55)
- in migrations, `CREATE OR REPLACE` of an existing object is a replace and a plain `CREATE` of one is an error (D88)
- the crate's own rules: checksum changes, missing or out-of-order versions, unfilled placeholders
- Q1 (roadmap.md) is decided before this milestone starts

## Notes

- **Fixture carried from M9-01:** `2024/001` creates `orders` with `amount`; `2024/002` creates a view reading `orders.amount`; `2025/007` drops `amount`. Only the drop is flagged, with a label at 002's view; 002 is valid at its step.
- No separate binary: `chronicle-migrate` and `--placeholder` are gone (D57).
- Applied migrations need M28.

## Tickets (titles; written in full when the milestone starts)

1. Ordered replay tracer: the 001/002/007 fixture end to end (old M9-01)
2. Tool kinds: Flyway, golang-migrate and dbmate naming, ordering and sections (old M9-02; D88)
3. Placeholders, per environment, with mapped spans (D57)
4. Migrations combined with models (old M9-03)
5. The crate's own rules: checksums, missing and out-of-order versions
6. Research: can a schema dump be a migration baseline? (old M11-03; roadmap.md Q1)
