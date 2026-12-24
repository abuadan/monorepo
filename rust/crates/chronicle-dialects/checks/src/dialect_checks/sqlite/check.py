"""Compares the `sqlite` dialect with SQLite."""

from collections.abc import Callable, Iterator, Sequence
from dataclasses import dataclass
from pathlib import Path

from dialect_checks.findings import Collector, Findings
from dialect_checks.sqlite.database import rejection, value
from dialect_checks.sqlite.generator import Generator
from dialect_checks.statements import (
    corpus,
    expressions,
    listed,
    one_statement,
    with_mistakes,
)
from dialect_checks.workers import in_processes

OPERATORS = [
    "||",
    "*",
    "/",
    "%",
    "+",
    "-",
    "<",
    "<=",
    ">",
    ">=",
    "=",
    "<>",
    "!=",
    "IS",
    "LIKE",
    "GLOB",
    "AND",
    "OR",
    "AND",
    "OR",
    "BETWEEN",
]
OPERATORS += [
    "IS NOT",
    "IS DISTINCT FROM",
    "IS NOT DISTINCT FROM",
    "NOT LIKE",
    "NOT GLOB",
]
OPERATORS += ["NOT BETWEEN"]
OPERANDS = ["0", "1", "2", "3", "NULL", "'1'", "'a'", "'2b'", "1.5"]
SUFFIXES = [
    "IS NULL",
    "IS NOT NULL",
    "IS TRUE",
    "IS NOT FALSE",
    "IN (1, NULL)",
    "NOT IN (0, 2)",
]


@dataclass(frozen=True)
class Sizes:
    mistakes: int
    generated: int
    expressions: int
    seed: int


def check(
    parse_y: Path | None,
    verdicts: Callable[[Sequence[str]], list[str | None]],
    sizes: Sizes,
) -> Iterator[Findings]:
    """Each set of statements that is tried, as soon as it is."""
    known = [sql for name in ("ansi", "postgres", "snowflake") for sql in corpus(name)]
    given = [sql for sql in known + listed("sqlite") if one_statement(sql)]
    read = [sql for sql, tree in zip(given, verdicts(given), strict=True) if tree]
    sets = {
        "Statements of the corpora and the lists": given,
        "The same with a mistake": with_mistakes(read, sizes.mistakes, sizes.seed),
    }
    if parse_y:
        grammar = parse_y.read_text(encoding="utf-8")
        generated = Generator(grammar, sizes.seed).statements(sizes.generated)
        sets["Statements made from parse.y"] = generated
        sets["The same with a mistake each"] = with_mistakes(
            generated, sizes.generated, sizes.seed
        )
    for name, made in sets.items():
        statements = [sql for sql in made if one_statement(sql) and "\0" not in sql]
        wide = Collector(f"{name}, accepted wrongly")
        trees = verdicts(statements)
        reasons = in_processes(rejection, statements)
        for sql, reason, tree in zip(statements, reasons, trees, strict=True):
            if reason and tree is not None:
                wide.add(reason, sql)
        yield wide.findings(trees)

    statements = expressions(
        OPERATORS, OPERANDS, SUFFIXES, sizes.expressions, sizes.seed
    )
    wide = Collector("Expressions, accepted wrongly")
    other = Collector("Expressions, of another value when grouped")
    trees = verdicts(statements)
    values = in_processes(value, statements)
    grouped = in_processes(value, [tree or "" for tree in trees])
    for sql, tree, one, two in zip(statements, trees, values, grouped, strict=True):
        if tree and one is None:
            wide.add("SQLite rejects it", sql)
        elif tree and one != two:
            other.add(f"{one} and not {two}, the value of {tree}", sql)
    yield wide.findings(trees)
    yield other.findings(trees)
