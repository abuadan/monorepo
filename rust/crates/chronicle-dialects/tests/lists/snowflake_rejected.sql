-- SQL that Snowflake's documentation leaves out, and `snowflake` rejects (D86). No database and no
-- grammar checked this list: each comment names the page of docs.snowflake.com/en it is from. One
-- statement a line. What no page settles is in `tests/snowflake_rules.rs`, marked "not verified".

-- sql-reference/reserved-keywords: a reserved word is no name.
SELECT start FROM t
SELECT a FROM trigger
CREATE TABLE table (a INT)

-- sql-reference/reserved-keywords: no table and no alias in a FROM.
SELECT a FROM left
SELECT a FROM t AS right

-- sql-reference/reserved-keywords: no column in an expression.
SELECT cast FROM t
SELECT when FROM t

-- sql-reference/operators-query: only UNION has a quantifier.
SELECT 1 EXCEPT ALL SELECT 2
SELECT 1 INTERSECT DISTINCT SELECT 2

-- sql-reference/functions/in: the right side is in brackets.
SELECT a IN b

-- sql-reference/operators-subquery: a quantifier holds a query.
SELECT a = ANY (1)

-- sql-reference/functions/like_any: NOT stands before the subject.
SELECT a NOT LIKE ANY ('x')

-- sql-reference/functions/trim and substr: the arguments are separated by commas.
SELECT TRIM(BOTH 'x' FROM a)
SELECT SUBSTRING(a FROM 1 FOR 2)

-- sql-reference/data-types-datetime: an interval and a date hold a string.
SELECT INTERVAL 1 DAY
SELECT DATETIME '2024-08-14'

-- sql-reference/functions-window-syntax: a window is in brackets, of ROWS or RANGE.
SELECT SUM(a) OVER w
SELECT SUM(a) OVER (ORDER BY c GROUPS 1 PRECEDING)
SELECT SUM(a) OVER (ORDER BY c ROWS 1 FOLLOWING)

-- sql-reference/constructs: a query has no WINDOW clause.
SELECT a FROM t WINDOW w AS (ORDER BY a)

-- sql-reference/constructs/limit: a constant.
SELECT a FROM t LIMIT a
SELECT a FROM t LIMIT 1 + 1

-- sql-reference/constructs/join: CROSS and NATURAL have no condition.
SELECT * FROM a CROSS JOIN b ON a.x = b.x
SELECT * FROM a NATURAL JOIN b USING (x)

-- sql-reference/constructs/with: no hint.
WITH a AS MATERIALIZED (SELECT 1) SELECT * FROM a

-- sql-reference/data-types-unsupported.
CREATE TABLE t (b BLOB)
CREATE TABLE t (b CLOB)

-- sql-reference/sql/create-table: a column has a type.
CREATE TABLE t (a, b INT)
CREATE OR REPLACE TABLE IF NOT EXISTS t (a INT)

-- sql-reference/sql/create-view: a column of a view is a name.
CREATE VIEW v (a INT) AS SELECT 1

-- sql-reference/sql/drop-table, drop-view and drop-index.
DROP TABLE a, b
DROP VIEW v CASCADE
DROP INDEX i

-- sql-reference/sql/alter-table.
ALTER TABLE t RENAME a TO b
ALTER TABLE t ADD COLUMN a
ALTER TABLE t DROP a, DROP b

-- sql-reference/sql/insert, update and delete: no RETURNING.
INSERT INTO t VALUES (1) RETURNING a
UPDATE t SET a = 1 RETURNING a
DELETE FROM t RETURNING a
INSERT INTO t DEFAULT VALUES

-- sql-reference/sql/merge.
MERGE t USING s ON a WHEN MATCHED THEN DELETE
MERGE INTO t USING s ON a WHEN NOT MATCHED BY SOURCE THEN DELETE
MERGE INTO t USING s ON a WHEN NOT MATCHED THEN INSERT DEFAULT VALUES
