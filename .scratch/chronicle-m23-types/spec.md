# M23 Types and constraints

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md#m23-types-and-constraints)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Goal

Every expression has a type from an open type mechanism, literals are validated by their type, constraints are facts with a trust level, and meaning equality makes the `GROUP BY` check possible (D4 to D7, D24).

## What a user can do when it is done

`chronicle --env dev` reports type mismatches (`SUM` over a `text` column), invalid literals (`DATE '2024-02-30'`, `WHERE status = 'opne'` on an enum), comparisons that cannot be made, and non-aggregated columns outside `GROUP BY`.

## Done when

- `chronicle-types` is the open mechanism: no closed `DataType`, no `Other(String)` (D4)
- a test dialect defines its own type in a few lines and `SUM` over it type-checks through its capabilities
- literal errors name the type and the rule, never the literal (D5, R10)
- Postgres built-in functions, aggregates and window functions are catalog entries with *built in* provenance, and type-check
- constraints carry trust (`Enforced | Declared | Relied | NotValidated | Unknown`), with dialect defaults (D7)
- `GROUP BY` validity uses meaning equality with the dialect's policies (D24)

## Notes

- Carried from the deleted M8 tickets and M7-13, M7-14: their slices become these tickets' slices.
- The open mechanism comes before casts and the function catalog (decisions-sort detail): those are declared against it.
- Settings that change validity (`ONLY_FULL_GROUP_BY`, `DateStyle`) give `Unknown(SessionSetting)` unless stated.
- Placement and form are fixed by D90: the signature type lives in `chronicle-types`, shared by built-in declarations (written through authoring) and catalog entries; a return type is fixed, a declared rule kind (`SameAsArg(0)`, `CommonType(..)`, `ArrayOf(0)`) or, only where no rule kind can say it, code returning `Result<DataType, Undetermined>`; built-ins, casts and coercion are dialect declarations; a type's behaviour is code (capability traits), its existence declared.

- Decode a string literal's value (`E'..'` backslash escapes, a doubled `''`, `U&` escapes) belongs to whichever ticket first lowers string literals, probably ticket 4 below. M20-24 gives the content kind and escape rule on the token's shape and checks `X'..'` digits, but decodes no value. That ticket also decides whether `string_parts` and `UnicodeLiteral::string` stop taking a `LexicalConfig` that nothing ties to the token (M20-24 review).

## Tickets (titles; written in full when the milestone starts)

1. Open type mechanism: capability traits, categories as sets of traits (old M8-04)
2. Type mismatch, end to end: `SUM(amount)` over `text` is `NoMatchingSignature` (old M8-01)
3. Casts as declarations; operators and implicit casts; `CannotCompare` (old M8-02)
4. Literal validation as a type capability (D5)
5. Postgres built-in functions as catalog entries; `NotAnAggregate` (old M8-03)
6. SQL-defined types: domain, enum, composite, range (old M8-05)
7. Constraints as catalog facts with a trust level (old M7-13)
8. Meaning equality and the `GROUP BY` check with dialect policies (old M7-14)
