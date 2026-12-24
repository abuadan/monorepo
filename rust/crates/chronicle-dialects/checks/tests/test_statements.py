import pytest
from dialect_checks.statements import (
    corpus,
    expressions,
    listed,
    one_statement,
    same_grouping,
    tokens,
    with_mistakes,
)


def test_tokens_keep_strings_whole_and_leave_comments_out() -> None:
    sql = """SELECT 'it''s', "a b", $x$ ; $x$ -- no\n/* no */ || a::int <> 1"""
    assert tokens(sql) == [
        "SELECT", "'it''s'", ",", '"a b"', ",", "$x$ ; $x$", "||", "a", "::", "int", "<>", "1",
    ]  # fmt: skip


@pytest.mark.parametrize(
    ("sql", "one"),
    [
        ("SELECT 1", True),
        ("SELECT 1;", True),
        ("SELECT 1; SELECT 2", False),
        (" ", False),
    ],
)
def test_one_statement(sql: str, one: bool) -> None:
    assert one_statement(sql) is one


def test_mistakes_are_made_again_from_the_same_seed() -> None:
    given = ["SELECT a FROM t", "DELETE FROM t WHERE a = 1"]
    made = with_mistakes(given, 30, seed=1)
    assert len(made) == len(set(made)) == 30
    assert made == with_mistakes(given, 30, seed=1)
    assert made != with_mistakes(given, 30, seed=2)


def test_an_expression_uses_only_what_it_is_given() -> None:
    made = expressions(["BETWEEN"], ["1"], ["IS NULL"], 50, seed=1)
    allowed = {"SELECT", "BETWEEN", "AND", "1", "NOT", "-", "+", "IS", "NULL"}
    assert made
    assert {word for sql in made for word in sql.split()} <= allowed


def test_grouping_is_compared_without_spaces() -> None:
    assert same_grouping("SELECT (a + b)", "SELECT ( a+b )")
    assert not same_grouping("(a + b) + c", "a + (b + c)")


@pytest.mark.parametrize("dialect", ["postgres", "sqlite"])
def test_the_lists_and_the_fixture_are_read_without_their_comments(
    dialect: str,
) -> None:
    statements = listed(dialect)
    assert statements
    assert not [sql for sql in statements if sql.startswith("--")]


def test_the_corpus_has_the_frozen_and_the_upstream_statements() -> None:
    assert len(corpus("postgres")) > 1_945
