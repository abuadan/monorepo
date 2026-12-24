# Hardening-19 AST types without impossible states

Type: task
Status: in progress (part 1 of 3 done)
Blocked by: none (17 and 29 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/17-owned-ast-statements-and-effects.md`, `chronicle-archive/chronicle-m20-base/issues/29-literal-words.md`)

## Goal

The owned AST holds only values that SQL can write (R5, R14).

## Touches

- `ObjectName.parts` can be empty, which causes the fallbacks in the catalog (`ObjectKey::relation`) and the binder. A non-empty type
- text that should be typed: `Interval.unit`, `TypedLiteral.type_name`, `KeywordCall.function`, `CallPart::Keyword`, `NotCheckedReason::DialectSyntax`. Enums or typed names; none may name a dialect (D90)
- `Limit` allows neither part to be set. A type that needs at least one. `Fetch` has the same gap

`Loc` always comparing equal is deliberate (D24) and stays.

## Parts

1. A name with at least one part
2. `Limit` and `Fetch`
3. Typed names instead of text

## Done when

- the fallbacks named above are gone
- written equality (D24) is unchanged

## Answer (part 1; parts 2 and 3 are open)

Built on 24 December 2026.

`ObjectName` holds `qualifiers` and `name`, the object's own name, in place of `parts`. A name without parts cannot be built, and the last part, which most callers want, needs no `Option`. `parts()` and `part_count()` give the whole name. `ObjectKey::of_names` takes the qualifiers and the name apart too, so its empty name for "no parts" is gone, as are the binder's fallbacks for the last part and for the span. Equality still reads the parts and their quotes only (D24).
