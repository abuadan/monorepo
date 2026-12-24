"""What several tests share."""

import os

import pytest
from dialect_checks.postgres.grammar import Grammar
from dialect_checks.postgres.tables import read_report
from hypothesis import settings

# The same inputs in every run, so that a build does not fail by chance. To search further:
#   bazel test --test_env=EXAMPLES=20000 //rust/crates/chronicle-dialects/checks:checks_test
settings.register_profile("build", derandomize=True, database=None, deadline=None)
settings.register_profile(
    "search",
    max_examples=int(os.environ.get("EXAMPLES", "100")),
    database=None,
    deadline=None,
)
settings.load_profile("search" if "EXAMPLES" in os.environ else "build")

# What `bison -v` writes for: %nonassoc '<' %left '+' %% a_expr: a_expr '+' a_expr
# | a_expr '<' a_expr | ICONST
REPORT = """\
Grammar

    0 $accept: a_expr $end

    1 a_expr: a_expr '+' a_expr
    2       | a_expr '<' a_expr
    3       | ICONST


Terminals, with rules where they appear


State 0

    ICONST  shift, and go to state 1

    a_expr  go to state 2


State 1

    $default  reduce using rule 3 (a_expr)


State 2

    $end  shift, and go to state 3
    '+'   shift, and go to state 4
    '<'   shift, and go to state 5


State 3

    $default  accept


State 4

    ICONST  shift, and go to state 1

    a_expr  go to state 6


State 5

    ICONST  shift, and go to state 1

    a_expr  go to state 7


State 6

    $default  reduce using rule 1 (a_expr)


State 7

    '+'  shift, and go to state 4
    '<'  error (nonassociative)

    $default  reduce using rule 2 (a_expr)
"""


@pytest.fixture(scope="session")
def small_grammar() -> Grammar:
    """Two operators: PostgreSQL's own grammar is not in the repository."""
    return Grammar(read_report(REPORT.splitlines()), {})
