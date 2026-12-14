# M29 `chronicle-inspect`

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md#m29-chronicle-inspect)). Design: [design.md, comparison](../../rust/crates/chronicle/design.md#comparison). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Goal

Whole states are compared and queried through public API: two environments, a local build against a tagged state file, or observed against intended sources (D36 to D41, D51, D66).

## What a user can do when it is done

```sh
chronicle compare --env dev --env prod        # schema and relationship differences
chronicle compare --env prod --state main     # this build against main's state file
chronicle compare --env prod --observed       # pending and drift
chronicle lineage --env prod analytics.revenue.total
```

## Done when

- entries per `ObjectKey` and property: *only left*, *only right*, *changed*, *not comparable* with its reason; observed-versus-intended entries are *pending* or *drift* (D34, D36, D40)
- statistics are compared only within a data group (D36)
- state files are a folder of Parquet tables with build identity; a mismatch is refused with two fixes (D37, D60)
- renames are facts only from a statement, an engine identity or an assertion; otherwise a "possible rename" finding with evidence (D39)
- orphans and unused objects are reported; `LastRead` is opt-in (D66)
- lineage queries walk the catalog's lineage properties; a lost feed is a *changed* entry (D26, D41)
- upstream projects can be read from published declarations (D51)

## Notes

- The manifest (old M10-04, M10-05) is replaced by state files.
- Comparison matches by key, then by fingerprint built on top (D24, D37).
- Near-duplicate detection stays in the later list.

## Tickets (titles; written in full when the milestone starts)

1. Comparing two environments (D36, D40)
2. State files and build identity (D37)
3. Pending and drift (old M11-02; D34, D56)
4. Renames and possible renames (D39)
5. Orphans and unused objects (D66)
6. Lineage queries and lost feeds (old M10-03; D26, D41)
7. Published upstream declarations (D51)
8. Fingerprints for matching unnamed parts (D24, D37)
