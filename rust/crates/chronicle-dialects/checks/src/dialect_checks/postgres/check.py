"""Compares the `postgres` dialect with PostgreSQL's own grammar."""

from collections.abc import Callable, Iterator, Sequence
from dataclasses import dataclass

from dialect_checks.findings import Collector, Findings
from dialect_checks.postgres.grammar import Grammar, Grouped, Stopped
from dialect_checks.statements import (
    corpus,
    expressions,
    listed,
    one_statement,
    same_grouping,
    with_mistakes,
)
from dialect_checks.workers import in_processes

NAME_PLACES = """SELECT a {}|SELECT a AS {}|SELECT {}|SELECT {} FROM t|SELECT {}(1)|SELECT {}()
SELECT {}(a, b)|SELECT {}.a FROM t|SELECT a.{} FROM t|SELECT 1::{}|SELECT 1::a.{}|SELECT 1::{}.a
SELECT a FROM {}|SELECT a FROM {}.b|SELECT a FROM b.{}|SELECT a FROM t {}|SELECT a FROM t AS {}
SELECT a FROM t {} WHERE a|SELECT a FROM (SELECT 1) {}|CREATE TABLE {} (a int)
CREATE TABLE t ({} int)|CREATE TABLE t (a {})|CREATE VIEW v ({}) AS SELECT 1
CREATE FUNCTION f({} int) RETURNS int LANGUAGE sql AS 'a'
CREATE FUNCTION f({}) RETURNS int LANGUAGE sql AS 'a'
CREATE FUNCTION {}() RETURNS int LANGUAGE sql AS 'a'
CREATE FUNCTION f() RETURNS TABLE ({} int) LANGUAGE sql AS 'a'
SET {} = 1|SET a.{} = 1|SET a = {}|SHOW {}|SET ROLE {}|DROP SCHEMA {}|DROP TABLE {}
INSERT INTO {} VALUES (1)|INSERT INTO t ({}) VALUES (1)|UPDATE {} SET a = 1|UPDATE t SET {} = 1
UPDATE t {} SET a = 1|DELETE FROM {}|DELETE FROM t {}|SELECT a FROM t WINDOW {} AS ()
WITH {} AS (SELECT 1) SELECT 1|WITH a ({}) AS (SELECT 1) SELECT 1|ALTER TABLE t ADD {} int
ALTER TABLE t DROP {}|ALTER TABLE t RENAME {} TO a|ALTER TABLE t RENAME TO {}
CREATE INDEX {} ON t (a)|CREATE INDEX i ON t ({})|CREATE INDEX i ON t (a {})
CREATE INDEX i ON t USING {} (a)|SELECT a FROM t JOIN b USING ({})|SAVEPOINT {}|GRANT {} TO a
GRANT a TO {}|COPY t FROM STDIN ({})|COPY t ({}) FROM STDIN|CREATE TYPE {} AS (a int)
CREATE TYPE t AS ({} int)|COMMENT ON COLUMN t.{} IS 'a'|SELECT f(a) OVER {}
SELECT * FROM t ORDER BY a {}|SELECT CAST(a AS {})|SELECT EXTRACT({} FROM a)
EXPLAIN ({}) SELECT 1|SELECT {} 'a'|SELECT a {} b|SELECT {} a|SELECT NOT {}|TRUNCATE {}
MERGE INTO {} USING s ON a WHEN MATCHED THEN DELETE|CREATE EXTENSION {}|CREATE SEQUENCE {}
MERGE INTO t {} USING s ON a WHEN MATCHED THEN DELETE|CREATE SCHEMA {}|ANALYZE {}|CALL {}()
REVOKE a FROM {}|CREATE POLICY {} ON t|CREATE DOMAIN {} AS int|DO LANGUAGE {} 'a'"""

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
    "AND",
    "OR",
    "AND",
    "OR",
    "LIKE",
    "BETWEEN",
]
OPERATORS += ["IS DISTINCT FROM", "NOT LIKE", "NOT BETWEEN", "SIMILAR TO"]
OPERANDS = ["0", "1", "2", "NULL", "'a'", "x", "y"]
SUFFIXES = ["IS NULL", "IS NOT NULL", "IS TRUE", "IS NOT FALSE", ":: int"]
SUFFIXES += ["IN ( 1 , NULL )", "NOT IN ( 0 , 2 )"]


@dataclass(frozen=True)
class Sizes:
    mistakes: int
    expressions: int
    seed: int


class Worker:
    """The grammar of a process: it is large, so each process is given it once."""

    grammar: Grammar

    @classmethod
    def start(cls, grammar: Grammar) -> None:
        cls.grammar = grammar

    @classmethod
    def parse(cls, sql: str) -> Stopped | Grouped:
        return cls.grammar.parse(sql.strip().removesuffix(";"))


def check(
    grammar: Grammar,
    verdicts: Callable[[Sequence[str]], list[str | None]],
    sizes: Sizes,
) -> Iterator[Findings]:
    """Each set of statements that is tried, as soon as it is."""

    def parsed(statements: Sequence[str]) -> list[Stopped | Grouped]:
        return in_processes(Worker.parse, statements, Worker.start, (grammar,))

    given = [
        sql for sql in corpus("postgres") + listed("postgres") if one_statement(sql)
    ]
    read = [sql for sql, tree in zip(given, verdicts(given), strict=True) if tree]
    words = [*grammar.keywords, "x1", "date", "blob"]
    places = NAME_PLACES.replace("\n", "|").split("|")
    sets = {
        "Statements of the corpus and the lists": given,
        "The same with a mistake": with_mistakes(read, sizes.mistakes, sizes.seed),
        "Every keyword in every place": [
            place.format(word.upper()) for place in places for word in words
        ],
    }
    for name, made in sets.items():
        statements = [sql for sql in made if one_statement(sql)]
        wide, unread = Collector(f"{name}, accepted wrongly"), 0
        trees = verdicts(statements)
        for sql, theirs, tree in zip(
            statements, parsed(statements), trees, strict=True
        ):
            match theirs:
                case Stopped(at=token) if tree is not None:
                    wide.add(f"Postgres stops at {token}", sql)
                case Grouped() if tree is None:
                    unread += 1
        yield wide.findings(trees, unread)

    statements = expressions(
        OPERATORS, OPERANDS, SUFFIXES, sizes.expressions, sizes.seed
    )
    wide = Collector("Expressions, accepted wrongly")
    other = Collector("Expressions, grouped differently")
    trees = verdicts(statements)
    for sql, theirs, tree in zip(statements, parsed(statements), trees, strict=True):
        match theirs:
            case Stopped() if tree:
                wide.add("the grammar rejects it", sql)
            case Grouped(sql=group) if tree and not same_grouping(tree, group):
                other.add(f"Postgres groups {group}", sql)
    yield wide.findings(trees)
    yield other.findings(trees)
