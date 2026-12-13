# M10-04 Research: manifest format for Chronicle's outputs

Type: research
Status: open

## Goal

**Open (Q6b, grooming item 5):** if comparisons rebuild both sides from their sources, the manifest becomes an export for other tools only, and this research narrows accordingly. Chronicle's outputs (catalog, lineage, and diagnostics if useful; statistics left the core, decisions.md D16) are stored in one manifest that other tools can query (decisions.md, 6 December 2026, "Outputs go in a queryable manifest"). JSON and TOML are ruled out because they become hard to handle for very large projects. Find the format.

## Questions

- Candidates: Parquet files (one per table: relations, columns, statistics, lineage edges), tables in an embedded database (SQLite, DuckDB), others found along the way.
- For each: size and read speed on a large project, how other tools query it (DuckDB, Python, BI tools, orchestrators), schema evolution and a stability promise, incremental updates, the Rust crates needed and their size and build cost.
- What other tools in this space store and why (for example dbt's `manifest.json` and its known scaling problems).
- Lineage is compared between commits, CTE steps included: nodes are keyed by `ObjectKey` with a fingerprint beside unnamed ones, and a comparison matches by key, then by fingerprint ([design.md, identity in the semantic model](../../../rust/crates/chronicle/design.md#identity-in-the-semantic-model)). How the format stores keys and fingerprints, and how two manifests are compared.
- How the manifest is laid out: which tables, which keys, how lineage edges and `SchemaChange` history are represented.

## Done when

- a short write-up in this ticket under `## Answer`, with a recommendation and the rejected options with reasons
- a dated decisions.md entry records the format and any dependency the project owner approves

## Out of scope

- writing the manifest (05)
- graph renderings such as DOT or Mermaid; these can be produced from the manifest later

## Docs

- decisions.md
