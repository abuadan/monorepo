# M25 Outputs

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md#m25-outputs)). Design: [design.md, formats](../../rust/crates/chronicle/design.md#formats). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Goal

Findings leave Chronicle in the format each reader needs: scripts, large projects, CI code scanning and pull requests (D59, D60).

## What a user can do when it is done

```sh
chronicle --env prod --format json      # JSON Lines, a header line with build identity
chronicle --env prod --format parquet   # one typed row per finding
chronicle --env prod --format sarif     # SARIF 2.1.0 for code scanning
chronicle --env prod --format markdown  # a pull-request summary
```

## Done when

- every format carries the same facts: rule, level, environment, mapped file and span, message, state, reason, provenance, root cause, fixes
- `json` and `parquet` carry build identity and a format version (D37, D59)
- `parquet` and `arrow` sit behind a `chronicle-cli` feature flag; `serde_json` is approved (D59)
- no format quotes literals or descriptions (R10)

## Notes

- Build identity is defined here once and reused by state files (M29).
- Comparison output uses the same formats when M29 adds it.

## Tickets (titles; written in full when the milestone starts)

1. Build identity: Chronicle, dialect and extension versions, a hash of property definitions and settings (D37)
2. `--format json`: JSON Lines with a header line
3. `--format sarif`: SARIF 2.1.0, facts in property bags
4. `--format parquet` behind a feature flag
5. `--format markdown`: counts by level, family and root cause; top findings
