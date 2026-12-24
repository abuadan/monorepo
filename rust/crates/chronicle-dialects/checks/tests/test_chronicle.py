from pathlib import Path

import pytest
from dialect_checks.chronicle import VERDICTS, VerdictsError, verdicts


def test_a_verdict_is_the_grouping_or_none() -> None:
    accepted, rejected = verdicts(
        "postgres", ["SELECT 1 + 2 * 3", "SELECT FROM WHERE"], VERDICTS
    )
    assert accepted is not None
    assert "".join(accepted.split()) == "SELECT(1+(2*3))"
    assert rejected is None


def test_a_program_that_fails_is_an_error() -> None:
    with pytest.raises(VerdictsError):
        verdicts("no such dialect", ["SELECT 1"], VERDICTS)


def test_a_program_that_answers_too_little_is_an_error() -> None:
    with pytest.raises(VerdictsError, match="1 statements, but 0 verdicts"):
        verdicts("postgres", ["SELECT 1"], Path("/usr/bin/true"))
