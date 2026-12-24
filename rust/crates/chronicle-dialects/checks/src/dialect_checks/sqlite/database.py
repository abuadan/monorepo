"""What the SQLite that Python has says of a statement."""

import re
import sqlite3

SYNTAX = re.compile(
    r"syntax error|incomplete input|unrecognized token|clause should come (?:after|before)"
)
AT_BRACKET = 'near ")": syntax error'


def message(database: sqlite3.Connection, sql: str) -> str | None:
    """What SQLite says of `sql`, which it compiles and does not run."""
    try:
        database.execute("EXPLAIN " + sql).close()
    except (sqlite3.Error, sqlite3.Warning) as error:
        return str(error)
    return None


def rejection(sql: str) -> str | None:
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
            unknown = missing or re.match(r'unknown database "?(\w+)', said)
            if not unknown:
                return None
            schema = unknown[1]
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


def value(sql: str) -> tuple[str, object] | None:
    """The type and the value of the one expression `sql` selects; `None` if there is an error."""
    database = sqlite3.connect(":memory:")
    try:
        (found,) = database.execute(sql).fetchone()
    except sqlite3.Error:
        return None
    finally:
        database.close()
    return type(found).__name__, found
