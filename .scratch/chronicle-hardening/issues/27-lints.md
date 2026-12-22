# Hardening-27 Turn the lints on

Type: task
Status: open
Blocked by: chronicle-hardening/01 to chronicle-hardening/26

## Goal

The compiler refuses what this effort removed.

## Touches

Count of sites in non-test code at `526b3a9`, by strict clippy. Run it again when the ticket starts; most sites go with earlier tickets.

| Lint | Sites | Mostly in |
|---|---|---|
| `indexing_slicing` | 49 | parser (engine, input, syntax), diagnostics (`render.rs`, `suggest.rs`), language |
| `string_slice` | 28 | lexer (`scanner.rs`, `cursor.rs`, `lib.rs`), parser (`unicode.rs`), diagnostics |
| `wildcard_enum_match_arm` (R13) | 21 | parser (`compile.rs`, `diagnose.rs`, `error.rs`), ast |
| `unreachable_pub` | 12 | parser (`input.rs`, `event.rs`), authoring |
| `allow_attributes` (use `expect`) | 9 | dialects, syntax, lexer, parser, benchmark |
| `as` casts | 5 | syntax, binder, lexer, parser |
| missing `# Panics` docs | 4 | dialects, parser (`kind_name`) |

- small tidy-ups in `parser/src/{error,parser,lib,input}.rs`, `diagnose.rs`, `engine.rs`, `compile.rs`, and `chronicle-views` (`has_word`, `logical`): needless closures, unused `self`, needless pass by value, a missing iterator method

## Parts

1. The remaining sites, one lint per commit
2. In `[workspace.lints]`: `unsafe_code = "forbid"`, `unreachable_pub`, `unreachable`, `panic`, `indexing_slicing`, `string_slice`, `wildcard_enum_match_arm`, `allow_attributes`, `print_stdout`
3. `missing_docs` last, crate by crate (460 sites)

`must_use_candidate` (304), `arithmetic_side_effects` (135), `missing_const_for_fn` (111) and `missing_errors_doc` (65) are optional: ask before starting any.

## Done when

- the lints are on in Cargo and Bazel (D83), and each exemption is an `expect` with a reason

## Docs

- conventions.md R4 and "Code style"
