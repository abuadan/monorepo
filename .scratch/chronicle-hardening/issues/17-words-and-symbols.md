# Hardening-17 Words and symbols with one representation

Type: task
Status: open
Blocked by: none (27 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/27-ansi-word-data.md`)

## Goal

Equal words are equal in every way they are compared, and a word a dialect names must exist.

## Touches

- `Word` compares by variant for `Eq` and `Hash` but by text for `Ord`, and the public variant `Word::Other("SELECT")` breaks both (`Word::other` is safe, checked). A private representation
- `Symbol::Custom` is public and unchecked, so `symbol_is_valid` (`compile.rs`) checks again. Only the checked constructor
- `unreserve` (`chronicle-language/src/words.rs`) of an undeclared word does nothing. An error
- `word!` is private to ANSI, so other dialects build words at run time, and `NAME_RESERVED` is a list of strings. Export the macro and type the list
- `NameRules::name_parts` is a `u8` checked for 1 to 3. An enum
- `NameRulesBuilder::build` keeps an inherited quoted path only if its quote is declared, but accepts any added one. Check both

## Done when

Tests first (conventions.md).
