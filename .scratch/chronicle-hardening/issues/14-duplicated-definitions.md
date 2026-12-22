# Hardening-14 Each fact is written once

Type: task
Status: open
Blocked by: none

## Goal

No two definitions have to be kept in step by hand.

## Touches

- `Name` (`chronicle-language/src/name.rs`) and `NodeName` (`chronicle-parser/src/names.rs`) are copies. One checked type, with the two shapes still apart
- `Symbol::text` and `Symbol::from_text` are two 34-arm tables, and `Symbol::CHARACTERS` repeats them. One macro table
- `IDENTIFIER_QUOTES` (`chronicle-lexer/src/lib.rs`) belongs on the enum
- `chronicle-language/build.rs` (`read_word_list`, `main`) and `words.rs` read word lists in three ways, and `as_bytes()[0]` panics on an empty line. One checked reader. M20-27 moves `non_reserved.txt`: do this after it, or tell its session
- the trivia and literal checks repeated in `chronicle-ast` (`lower.rs`, `lower/cursor.rs`), `chronicle-views`, `contracts.rs` and the parser's `is_length`, `is_string`, `is_number`: `SyntaxKind::is_trivia()` and `is_literal()`
- `parse_path` and `parse_defined_path` (`grammar/name.rs`) differ in one call. One function taking the role
- `at_form` and `expect_form` (`grammar/expr.rs`) repeat one token test
- first-word lists repeated beside parse lists in `ansi/expressions.rs`, `Quantified` and `Create`. Follow `Drop`'s single list

## Done when

- behaviour is unchanged: snapshots, fixtures and accepted-lists stay as they are
