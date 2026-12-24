-- SQL that Postgres 19's grammar rejects, and `postgres` too (D86). One statement a line; a comment
-- says what is wrong with those under it. `checks/README.md` says how they are found.

-- A join has a condition, but for CROSS and NATURAL, which have none.
SELECT * FROM a JOIN b
SELECT * FROM a LEFT JOIN b
SELECT * FROM a CROSS JOIN b ON a.x = b.x
SELECT * FROM a NATURAL JOIN b USING (x)

-- A reserved word is no name.
DELETE FROM user
UPDATE user SET a = 1
SELECT user.a FROM t
SELECT 1 year
CREATE TABLE table (a int)

-- A column has a type, but in the list of a query's columns.
CREATE TABLE t (a, b int)
CREATE TABLE t (a int, b)
CREATE TABLE t (a int) AS SELECT 1
ALTER TABLE t ADD COLUMN a

-- Only a view is replaced, and only a table made if it is not there.
CREATE OR REPLACE TABLE t (a int)
CREATE VIEW IF NOT EXISTS v AS SELECT 1

-- `IN` and its like have brackets.
SELECT a IN b
SELECT a IN (SELECT 1) (2)
SELECT a = ANY b

-- A comparison is not chained.
SELECT a = b = c
SELECT a < b < c
SELECT a IS NULL FROM t WHERE a LIKE b LIKE c

-- A string, and no other literal.
SELECT DATE 1
SELECT DATE $1
SELECT INTERVAL 1 DAY
COPY t FROM 1
DO 1

-- `NOT NULL` is no default.
CREATE TABLE t (a int DEFAULT NOT NULL)

-- The key of an index is a column, a call or an expression in brackets.
CREATE INDEX i ON t (a + 1)
CREATE INDEX i ON t (NULL)

-- A new row is one row, and a default row has no columns.
INSERT INTO t (a) DEFAULT VALUES
MERGE INTO t USING s ON a WHEN MATCHED THEN INSERT VALUES (1)
MERGE INTO t USING s ON a WHEN NOT MATCHED THEN DELETE

-- A schema has one name, and the parts of a setting are no labels.
DROP SCHEMA a.b
SET a.any = 1
