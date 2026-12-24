"""Compare a Chronicle dialect with its database's own grammar."""

import os
import sqlite3
from collections.abc import Callable, Iterator, Sequence
from pathlib import Path
from typing import Annotated

import typer
from rich.console import Console

from dialect_checks.chronicle import VERDICTS, VerdictsError, verdicts
from dialect_checks.findings import Findings, show
from dialect_checks.postgres.check import Sizes as PostgresSizes
from dialect_checks.postgres.check import check as check_postgres
from dialect_checks.postgres.grammar import Grammar
from dialect_checks.postgres.tables import BisonError
from dialect_checks.sqlite.check import Sizes as SqliteSizes
from dialect_checks.sqlite.check import check as check_sqlite

app = typer.Typer(help=__doc__, no_args_is_help=True)

Program = Annotated[
    Path,
    typer.Option("--verdicts", help="Another build of `verdicts`.", show_default=False),
]
Mistakes = Annotated[int, typer.Option(min=0, help="Statements with a mistake.")]
Expressions = Annotated[
    int, typer.Option(min=0, help="Expressions whose grouping is compared.")
]
Examples = Annotated[int, typer.Option(min=0, help="Statements shown for each cause.")]
Seed = Annotated[int, typer.Option(help="Another seed makes other statements.")]


def source(help_text: str) -> typer.models.ArgumentInfo:
    return typer.Argument(exists=True, dir_okay=False, readable=True, help=help_text)


@app.callback()
def in_the_callers_folder() -> None:
    """Compare a Chronicle dialect with its database's own grammar."""
    # `bazel run` starts a program in another folder than the caller's, whose paths are relative.
    if folder := os.environ.get("BUILD_WORKING_DIRECTORY"):
        os.chdir(folder)


@app.command()
def postgres(
    gram_y: Annotated[
        Path, source("src/backend/parser/gram.y of a PostgreSQL release.")
    ],
    kwlist_h: Annotated[
        Path, source("src/include/parser/kwlist.h of the same release.")
    ],
    bison: Annotated[str, typer.Option(help="The bison to run.")] = "bison",
    program: Program = VERDICTS,
    mistakes: Mistakes = 200_000,
    expressions: Expressions = 100_000,
    examples: Examples = 3,
    seed: Seed = 1,
) -> None:
    """Compare `postgres` with PostgreSQL's published grammar."""

    def found() -> Iterator[Findings]:
        grammar = Grammar.of_files(gram_y, kwlist_h, bison)
        yield from check_postgres(
            grammar,
            asked("postgres", program),
            PostgresSizes(mistakes, expressions, seed),
        )

    print_all(found(), examples)


@app.command()
def sqlite(
    parse_y: Annotated[
        Path | None,
        source("src/parse.y of a SQLite release: makes statements from it too."),
    ] = None,
    program: Program = VERDICTS,
    mistakes: Mistakes = 100_000,
    generated: Annotated[
        int, typer.Option(min=0, help="Statements made from parse.y.")
    ] = 60_000,
    expressions: Expressions = 100_000,
    examples: Examples = 3,
    seed: Seed = 1,
) -> None:
    """Compare `sqlite` with the SQLite that Python has, which compiles statements and runs none."""
    typer.echo(f"SQLite {sqlite3.sqlite_version}")
    sizes = SqliteSizes(mistakes, generated, expressions, seed)
    print_all(check_sqlite(parse_y, asked("sqlite", program), sizes), examples)


def asked(dialect: str, program: Path) -> Callable[[Sequence[str]], list[str | None]]:
    """What asks `program` for its verdicts on some statements in `dialect`."""
    return lambda statements: verdicts(dialect, statements, program)


def print_all(found: Iterator[Findings], examples: int) -> None:
    """Print each of `found` as soon as it is there, and end the program on an error."""
    console, errors = Console(), Console(stderr=True)
    try:
        with errors.status("Comparing ..."):
            for findings in found:
                show(console, findings, examples)
    except (BisonError, VerdictsError) as error:
        errors.print(f"error: {error}", style="red", markup=False)
        raise typer.Exit(code=1) from error
