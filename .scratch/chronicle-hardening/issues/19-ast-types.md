# Hardening-19 AST types without impossible states

Type: task
Status: open
Blocked by: none (17 and 29 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/17-owned-ast-statements-and-effects.md`, `chronicle-archive/chronicle-m20-base/issues/29-literal-words.md`)

## Goal

The owned AST holds only values that SQL can write (R5, R14).

## Touches

- `ObjectName.parts` can be empty, which causes the fallbacks in the catalog (`ObjectKey::relation`) and the binder. A non-empty type
- text that should be typed: `Interval.unit`, `TypedLiteral.type_name`, `KeywordCall.function`, `CallPart::Keyword`, `NotCheckedReason::DialectSyntax`. Enums or typed names; none may name a dialect (D90)
- `Limit` allows neither part to be set. A type that needs at least one

`Loc` always comparing equal is deliberate (D24) and stays.

## Done when

- the fallbacks named above are gone
- written equality (D24) is unchanged
