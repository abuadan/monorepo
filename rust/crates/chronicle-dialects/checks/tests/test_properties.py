"""What holds for any input, tried by Hypothesis."""

import io

from dialect_checks.findings import Collector, show
from dialect_checks.postgres.grammar import Grammar, Grouped, Stopped
from dialect_checks.postgres.lexer import Unreadable, lex
from dialect_checks.statements import same_grouping, tokens, with_mistakes
from dialect_checks.yacc import without_code
from hypothesis import given
from hypothesis import strategies as st
from rich.console import Console

# Text of the characters and words that begin or end something in SQL, and anything else.
PIECES = [
    "'",
    '"',
    "$",
    "$x$",
    "/*",
    "*/",
    "--",
    "\n",
    "\\",
    "U&",
    "E",
    "0x",
    "1_",
    ".",
    "e+",
    "::",
]
sql_like = st.lists(st.sampled_from(PIECES) | st.text(max_size=4), max_size=12).map(
    "".join
)
words = st.lists(
    st.sampled_from(["SELECT", "a", "b", "1", "+", "FROM", "t"]), min_size=2, max_size=9
)


@given(sql_like)
def test_the_lexer_reads_any_text_or_says_it_cannot(sql: str) -> None:
    try:
        read = lex(sql, {})
    except Unreadable:
        return
    at = 0
    for token in read:
        # In order, and with nothing read twice.
        at = sql.index(token.text, at) + len(token.text)


@given(st.lists(st.sampled_from(["+", "<"]), max_size=8))
def test_operators_are_grouped_by_their_precedence(
    small_grammar: Grammar, operators: list[str]
) -> None:
    sql = "0" + "".join(f" {operator} {at}" for at, operator in enumerate(operators, 1))
    sides = []
    for side in sql.split(" < "):
        first, *others = side.split(" + ")
        for other in others:
            first = f"({first} + {other})"
        sides.append(first)
    if len(sides) > 2:
        assert small_grammar.parse(sql) == Stopped("'<'")
    else:
        grouped = sides[0] if len(sides) == 1 else f"({sides[0]} < {sides[1]})"
        assert small_grammar.parse(sql) == Grouped(grouped)


@given(sql_like)
def test_splitting_what_was_split_changes_nothing(sql: str) -> None:
    once = tokens(sql)
    assert tokens("\n".join(once)) == once


@given(st.lists(words, min_size=1, max_size=4), st.integers(0, 20), st.integers())
def test_a_mistake_changes_one_token_at_most(
    given_words: list[list[str]], count: int, seed: int
) -> None:
    made = with_mistakes(
        [" ".join(statement) for statement in given_words], count, seed
    )
    assert len(made) <= count
    lengths = {len(statement) for statement in given_words}
    assert all({len(sql.split()) + by for by in (-1, 0, 1)} & lengths for sql in made)


@given(st.text(), st.text(alphabet=" \n\t"))
def test_spaces_do_not_change_a_grouping(sql: str, space: str) -> None:
    assert same_grouping(sql, space.join(sql))


@given(st.text(alphabet="abc:;| \n"), st.text(alphabet="abc {}\n"))
def test_only_code_and_comments_are_taken_out(rules: str, code: str) -> None:
    closed = "{" + code.replace("{", "").replace("}", "") + "}"
    assert without_code(rules + closed + rules) == rules + rules


@given(
    st.lists(
        st.sampled_from(["[", "[/", "]", "a", "b", "=", "1"]), min_size=1, max_size=9
    )
)
def test_sql_is_shown_as_it_is(pieces: list[str]) -> None:
    sql = "".join(pieces)
    found = Collector("Any")
    found.add("cause", sql)
    console = Console(file=io.StringIO(), width=100)
    with console.capture() as capture:
        show(console, found.findings([sql]), examples=1)
    assert f" {sql} " in capture.get()
