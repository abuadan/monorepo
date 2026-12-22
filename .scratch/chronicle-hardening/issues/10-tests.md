# Hardening-10 Tests that would have caught these

Type: task
Status: open
Blocked by: chronicle-hardening/02, chronicle-hardening/03, chronicle-hardening/04, chronicle-hardening/06

## Goal

The invariants hold over generated input, and each error test says which error (R11).

## Parts

1. **Generated inputs.** Text round-trips; nothing panics; lowering a statement that parsed never gives `Error`; any span renders; every `MachineApplicable` fix parses. The property-testing crate needs approval; without one, extend the generators in `chronicle/tests/`
2. **`chronicle-views`** has no unit tests and no Bazel test rule. Add both
3. **`is_err()` alone.** Assert the variant and the span:
   - `chronicle-dialect-testing`: `malformed_fixtures_are_rejected`
   - `chronicle-language`: `names_check_their_shape`
   - `chronicle-lexer`: `a_prefix_is_ascii_letters_and_digits_with_an_optional_final_ampersand`, `symbols_round_trip_through_their_spelling`, `every_standard_token_can_be_declared`
   - `chronicle-parser`: `symbols_round_trip_through_their_spelling`, `names_check_their_shape_and_are_different_types`, `a_dialect_without_the_hook_does_not_know_its_words`
   - `chronicle-authoring`: `syntax_mistakes_are_rejected_with_a_message_that_names_them`
   - `chronicle-dialects`: `the_snowflake_poc_name_is_gone`, and in `tests/grammar/`: `a_dialect_adds_a_join_form_and_its_word_is_not_an_alias`, `a_repeated_rule_must_begin_with_a_terminal_and_form_names_are_unique`, `parse_returns_every_error_as_one_error_value`, `bad_lexical_declarations_are_rejected_when_the_dialect_is_built`, `a_dialect_declares_its_own_statement`, `a_dialect_built_at_runtime_changes_what_parses`, `a_token_form_needs_a_declared_prefix_and_a_clean_word`
4. **Benchmarks.** `upstream_cases` (`chronicle-benchmark/src/lib.rs`) parses a dialect Chronicle lacks with ANSI. BigQuery, Databricks and Hive must be labelled as such, or fail. SQLite gets a corpus
5. **The harness.** `contract` (`chronicle-dialect-testing/src/contracts.rs`) is 215 lines with repeated arms; split it by contract. `check_invariants` returns `Result<_, String>` and `FixtureError` holds a `String`; typed errors
6. **Repeats.** `Symbol::custom` is tested in three crates and two crates define a `Case` type. Keep one of each

## Done when

- each new property fails when the bug it guards against is put back (one mutation per property, listed in the Answer)

## Docs

- conventions.md ("Testing"); the corpus rows in roadmap.md if the labels change
