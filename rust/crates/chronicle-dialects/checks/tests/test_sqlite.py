"""What makes the statements for SQLite. No test runs SQLite itself (D86)."""

from dialect_checks.sqlite.generator import Generator, default_build

GRAMMAR = """
%ifdef SQLITE_ENABLE_X
cmd ::= NEVER.
%endif
%ifndef SQLITE_OMIT_X
cmd ::= DROP TABLE ID. { code(); }
%endif
select ::= SELECT expr(A).
expr(A) ::= INTEGER(B). { A = B; }
expr ::= expr PLUS|MINUS expr.
"""


def test_a_build_without_options_has_what_is_not_left_out() -> None:
    kept = default_build(GRAMMAR)
    assert "NEVER" not in kept
    assert "DROP TABLE" in kept


def test_statements_come_from_the_rules_and_the_seed() -> None:
    made = Generator(GRAMMAR, seed=1).statements(200)
    assert made == Generator(GRAMMAR, seed=1).statements(200)
    assert "SELECT 1" in made
    words = {word for sql in made for word in sql.split()}
    assert {"DROP", "TABLE", "SELECT", "1", "+", "-"} <= words
    assert not words & {"NEVER", "PLUS", "INTEGER"}
