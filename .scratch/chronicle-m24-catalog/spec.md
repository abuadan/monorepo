# M24 Catalog

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md#m24-catalog)). Design: [design.md, catalog](../../rust/crates/chronicle/design.md#catalog). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Goal

The catalog is the store of facts about named objects per environment, built from semantic models: property definitions, open object kinds, derived properties including lineage, every `SchemaChange`, conflicts, and the ways users live with findings (D11, D13, D16, D17, D25, D26, D30, D34, D53).

## What a user can do when it is done

A library user asks the catalog for any object's properties, lineage included, with certainty and provenance. A project accepts a finding with `-- chronicle: expect(rule, reason = "...")`, adopts Chronicle with a baseline, and fails CI only on new findings.

## Done when

- property definitions are one extension mechanism used by the catalog, a dialect and a test user, each derived or retrieved (D30)
- the catalog ships the schema definitions and the common statistics definitions; statistics stay `Unknown(NoSource)` until M28 fetches them (D16, D33)
- lineage (*depends on*, *derived from*, *written by*) and *references* are properties of objects defined by queries (D26)
- every `SchemaChange` variant for every core kind; views with re-resolution and drop policies (D13)
- conflicts between same-kind sources are `Conflicting`, with optional precedence (D10, D34)
- acceptances, assertions, the baseline and the ratchet work (D53, D60)
- a test crate outside Chronicle plans `SELECT a + b FROM t WHERE c > 1` from public API only (D14)

## Notes

- Carried from the deleted M7-12, M10-02 and M10-06. The relational IR (M10-01) is gone: the operator tree (M22-11) replaces it.
- The baseline's file format is sorted JSON Lines (D60); writing other formats is M25.
- Ticket 2: a dialect adds a kind by declaration (name, key shape, the statement effects that create, alter, drop and rename it, its properties), the catalog implements kinds generically and `ObjectKey` gains an open form; access objects are never kinds (D11, D15, D90).
- Ticket 1: a retrieved property's engine query is SQL the dialect declares per property and kind, with typed placeholders for the object's key (D30).

## Tickets (titles; written in full when the milestone starts)

1. Property definitions: one extension mechanism, derived or retrieved, with comparison and sensitivity (D30, D25)
2. Open object kinds and descriptions; access statements bound, nothing stored (old M7-12; D11, D15, D17)
3. Derived properties from the operator tree: nullability, keys, row behaviour (D28)
4. Lineage properties and one-step lookup (old M10-02; D26)
5. Views and materialised views with their policies (D13)
6. Every `SchemaChange` variant, applied in order
7. Conflicts and source precedence (D10, D34)
8. Acceptances next to the SQL; stale acceptances warn (D53)
9. Assertions as SQL files and in `chronicle.toml` (D53)
10. Baseline and ratchet (D10 items 26 and 27, D60)
11. Planner door check from public API (old M10-06; D14)
