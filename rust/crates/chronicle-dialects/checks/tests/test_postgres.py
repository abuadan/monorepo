"""The recogniser, on a small grammar: PostgreSQL's own is not in the repository."""

from pathlib import Path

import pytest
from dialect_checks.postgres.grammar import Grammar, Grouped, Stopped
from dialect_checks.postgres.lexer import Unreadable, keywords, tokens
from dialect_checks.postgres.tables import (
    BisonError,
    Reject,
    rules_only,
    tables,
)


def kinds(sql: str, words: dict[str, str] | None = None) -> list[str]:
    return [token.kind for token in tokens(sql, words or {})]


def test_a_report_becomes_tables(small_grammar: Grammar) -> None:
    assert small_grammar.tables.rules[2].left == "a_expr"
    assert small_grammar.tables.rules[2].length == 3
    assert small_grammar.tables.actions[7]["'<'"] == Reject()
    assert small_grammar.tables.gotos[5] == {"a_expr": 7}


@pytest.mark.parametrize(
    ("sql", "found"),
    [
        ("1 + 2 + 3", Grouped("((1 + 2) + 3)")),
        ("1 < 2 + 3", Grouped("(1 < (2 + 3))")),
        ("1 < 2 < 3", Stopped("'<'")),
        ("1 +", Stopped("$end")),
        ("1 + 'a", Stopped("a token")),
    ],
)
def test_a_statement_is_grouped_or_stops(
    small_grammar: Grammar, sql: str, found: Grouped | Stopped
) -> None:
    assert small_grammar.parse(sql) == found


def test_the_lexer_reads_what_only_postgres_has() -> None:
    assert kinds("$1 $$a;$$ E'\\'' U&'a' 0x1F 1.5 a::b /* /* */ */ <> @>") == [
        "PARAM", "SCONST", "SCONST", "SCONST", "ICONST", "FCONST", "IDENT", "TYPECAST", "IDENT",
        "NOT_EQUALS", "Op",
    ]  # fmt: skip


def test_a_word_is_read_with_the_one_after_it() -> None:
    words = {"not": "NOT", "in": "IN_P", "null": "NULL_P"}
    assert kinds("NOT IN", words) == ["NOT_LA", "IN_P"]
    assert kinds("NOT NULL", words) == ["NOT", "NULL_P"]


@pytest.mark.parametrize("sql", ["'a", '""', "/* a", "$x$ a", "1a"])
def test_a_token_that_does_not_end_is_unreadable(sql: str) -> None:
    with pytest.raises(Unreadable):
        kinds(sql)


def test_the_keywords_have_their_tokens(tmp_path: Path) -> None:
    file = tmp_path / "kwlist.h"
    file.write_text('PG_KEYWORD("in", IN_P, RESERVED_KEYWORD, BARE_LABEL)\n')
    assert keywords(file) == {"in": "IN_P"}


def test_only_the_rules_of_a_grammar_file_are_kept() -> None:
    file = (
        "%{ code %}\n%token <str> A /* no */\n%%\nx: A { $$ = '}'; } | ;\n%%\nmore code"
    )
    kept = rules_only(file)
    assert "%token A" in kept
    assert "x: A  | ;" in " ".join(kept.split("\n"))
    assert "code" not in kept
    assert "$$" not in kept


def test_a_missing_bison_is_an_error(tmp_path: Path) -> None:
    file = tmp_path / "gram.y"
    file.write_text("%token A\n%%\nx: A;\n%%\n")
    with pytest.raises(BisonError, match="no program `no-such-bison`"):
        tables(file, "no-such-bison")
