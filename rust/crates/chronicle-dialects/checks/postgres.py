"""Compare the `postgres` dialect with PostgreSQL's own grammar. See README.md."""

import argparse

import common
from postgres_grammar import Grammar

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

grammar = None


def share(tables):
    global grammar
    grammar = tables


def stops_at(sql):
    return grammar.stops_at(sql.strip().removesuffix(";"))


def grouped(sql):
    return grammar.grouped(sql)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "gram_y", help="src/backend/parser/gram.y of a PostgreSQL release"
    )
    parser.add_argument(
        "kwlist_h", help="src/include/parser/kwlist.h of the same release"
    )
    parser.add_argument("--bison", default="bison", help="the bison to run")
    parser.add_argument(
        "--binary", default=common.VERDICTS, help="the built `verdicts`"
    )
    parser.add_argument(
        "--mistakes", type=int, default=200_000, help="statements with a mistake"
    )
    parser.add_argument(
        "--expressions", type=int, default=100_000, help="grouped expressions"
    )
    parser.add_argument(
        "--examples", type=int, default=3, help="statements shown for each cause"
    )
    parser.add_argument(
        "--seed", type=int, default=1, help="another seed makes other statements"
    )
    options = parser.parse_args()
    share(Grammar(options.gram_y, options.kwlist_h, options.bison))

    def chronicle(statements):
        return common.chronicle("postgres", statements, options.binary)

    given = [
        sql
        for sql in common.corpus("postgres") + common.listed("postgres")
        if common.one_statement(sql)
    ]
    read = [sql for sql, tree in zip(given, chronicle(given)) if tree]
    words = [*grammar.keywords, "x1", "date", "blob"]
    places = NAME_PLACES.replace("\n", "|").split("|")
    sets = {
        "Statements of the corpus and the lists": given,
        "The same with a mistake": common.with_mistakes(
            read, options.mistakes, options.seed
        ),
        "Every keyword in every place": [
            p.format(w.upper()) for p in places for w in words
        ],
    }
    for name, statements in sets.items():
        statements = [sql for sql in statements if common.one_statement(sql)]
        stops = common.in_processes(stops_at, statements, share, (grammar,))
        trees = chronicle(statements)
        wide, narrow = [], []
        for sql, stop, tree in zip(statements, stops, trees):
            if tree is not None and stop is not None:
                wide.append((f"Postgres stops at {stop}", sql))
            if tree is None and stop is None:
                narrow.append(("", sql))
        common.report(f"{name}, accepted wrongly", wide, trees, options.examples)
        print(f"Valid, and rejected or not supported yet: {len(narrow)}")

    statements = common.expressions(
        OPERATORS, OPERANDS, SUFFIXES, options.expressions, options.seed
    )
    wide, other = [], []
    groups = common.in_processes(grouped, statements, share, (grammar,))
    trees = chronicle(statements)
    for sql, group, tree in zip(statements, groups, trees):
        if tree and not group:
            wide.append(("", sql))
        elif tree and not common.same_grouping(tree, group):
            other.append((f"Postgres groups {group}", sql))
    common.report("Expressions, accepted wrongly", wide, trees, options.examples)
    common.report("Expressions, grouped differently", other, trees, 1)


if __name__ == "__main__":
    main()
