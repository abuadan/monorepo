"""Compare the `sqlite` dialect with the SQLite that Python has. See README.md."""

import argparse
import re
import sqlite3

import common
from sqlite_grammar import Generator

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

SYNTAX = re.compile(
    r"syntax error|incomplete input|unrecognized token|clause should come (?:after|before)"
)
AT_BRACKET = 'near ")": syntax error'


def message(database, sql):
    """What SQLite says of `sql`, which it compiles and does not run."""
    try:
        database.execute("EXPLAIN " + sql).close()
    except (sqlite3.Error, sqlite3.Warning) as error:
        return str(error)
    return None


def rejection(sql):
    """Why SQLite's grammar rejects `sql`; `None` if it accepts it, or if SQLite reports something
    else first and does not say.

    A missing table is made, and then the statement is tried again. After any other error, a bracket
    too many at the end shows whether the parser got that far.
    """
    sql = sql.strip().removesuffix(";")
    database = sqlite3.connect(":memory:")
    try:
        for _ in range(6):
            said = message(database, sql)
            if said is None:
                return None
            if SYNTAX.search(said):
                return said
            if message(database, sql + " )") == AT_BRACKET:
                return None
            missing = re.match(r"no such table: (?:(\w+)\.)?(\w+)$", said)
            schema = (
                missing[1]
                if missing
                else (re.match(r'unknown database "?(\w+)', said) or [0, 0])[1]
            )
            if not missing and not schema:
                return None
            if schema and schema not in ("main", "temp"):
                database.execute(f"ATTACH ':memory:' AS \"{schema}\"")
            if missing:
                place = f'"{schema}".' if schema else ""
                database.execute(f'CREATE TABLE {place}"{missing[2]}" (a, b, c)')
        return None
    except sqlite3.Error:
        return None
    finally:
        database.close()


def value(sql):
    """The type and the value of the one expression `sql` selects; `None` if there is an error."""
    try:
        row = sqlite3.connect(":memory:").execute(sql).fetchone()
        return type(row[0]).__name__, row[0]
    except sqlite3.Error:
        return None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("parse_y", nargs="?", help="src/parse.y of a SQLite release")
    parser.add_argument(
        "--binary", default=common.VERDICTS, help="the built `verdicts`"
    )
    parser.add_argument(
        "--mistakes", type=int, default=100_000, help="statements with a mistake"
    )
    parser.add_argument(
        "--generated", type=int, default=60_000, help="statements made from parse.y"
    )
    parser.add_argument(
        "--expressions", type=int, default=100_000, help="evaluated expressions"
    )
    parser.add_argument(
        "--examples", type=int, default=3, help="statements shown for each cause"
    )
    parser.add_argument(
        "--seed", type=int, default=1, help="another seed makes other statements"
    )
    options = parser.parse_args()
    print(f"SQLite {sqlite3.sqlite_version}")

    def chronicle(statements):
        return common.chronicle("sqlite", statements, options.binary)

    given = [
        sql for name in ("ansi", "postgres", "snowflake") for sql in common.corpus(name)
    ]
    given = [
        sql for sql in given + common.listed("sqlite") if common.one_statement(sql)
    ]
    read = [sql for sql, tree in zip(given, chronicle(given)) if tree]
    sets = {
        "Statements of the corpora and the lists": given,
        "The same with a mistake": common.with_mistakes(
            read, options.mistakes, options.seed
        ),
    }
    if options.parse_y:
        generated = Generator(options.parse_y, options.seed).statements(
            options.generated
        )
        sets["Statements made from parse.y"] = generated
        sets["The same with a mistake each"] = common.with_mistakes(
            generated, options.generated, options.seed
        )
    for name, statements in sets.items():
        statements = [
            sql for sql in statements if common.one_statement(sql) and "\0" not in sql
        ]
        reasons = common.in_processes(rejection, statements)
        trees = chronicle(statements)
        wide = [
            (reason, sql)
            for sql, reason, tree in zip(statements, reasons, trees)
            if reason and tree is not None
        ]
        common.report(f"{name}, accepted wrongly", wide, trees, options.examples)

    statements = common.expressions(
        OPERATORS, OPERANDS, SUFFIXES, options.expressions, options.seed
    )
    trees = chronicle(statements)
    values = common.in_processes(value, statements)
    grouped = common.in_processes(value, [tree or "" for tree in trees])
    wide, other = [], []
    for sql, tree, one, two in zip(statements, trees, values, grouped):
        if tree and one is None:
            wide.append(("", sql))
        elif tree and one != two:
            other.append((f"{one} and not {two}, the value of {tree}", sql))
    common.report("Expressions, accepted wrongly", wide, trees, options.examples)
    common.report("Expressions, of another value when grouped", other, trees, 1)


if __name__ == "__main__":
    main()
