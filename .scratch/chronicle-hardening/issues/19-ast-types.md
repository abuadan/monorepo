# Hardening-19 AST types without impossible states

Type: task
Status: resolved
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

## Answer

Built on 24 December 2026.

**Part 1.** `ObjectName` holds `qualifiers` and `name`, the object's own name, in place of `parts`. A name without parts cannot be built, and the last part, which most callers want, needs no `Option`. `parts()` and `part_count()` give the whole name. `ObjectKey::of_names` takes the qualifiers and the name apart too, so its empty name for "no parts" is gone, as are the binder's fallbacks for the last part and for the span. Equality still reads the parts and their quotes only (D24).

**Part 2.** `Limit` and `Fetch` each hold a `RowRange`: a count, an offset, or both. What a count is differs (an expression, or a `FetchFirst`), so it is the type's parameter. A `LIMIT` node with neither part is `UnexpectedShape`, not an empty limit; the parser builds no such node.

**Part 3.** The words of an expression are `chronicle_language::Word`, which tells a word of the standard from one a dialect adds: a bare call's function, a keyword call's function and keywords, and a typed literal's type. An interval's unit is an `IntervalUnit`, one word or a range of two. None is an enum of its own, because which words stand there is the dialect's to say (D90). A symbol or a quoted name in such a place is `UnexpectedShape` with the new `ExpectedPart::AnyKeyword`; before, lowering kept a symbol as a keyword. `NotCheckedReason::DialectSyntax`, `NotCheckedReason::Extension` and `Extension` hold a `ConstructName`, and the first a `DialectName`, so the two cannot be swapped. They stay free text inside: a dialect chooses them, and they are only shown.
