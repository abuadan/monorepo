-- SQL that `postgres` accepts and Postgres 19's grammar rejects (D86). One statement a line; the
-- comment above it names the ticket that puts it right and the cause, of which it is an example. When
-- one is rejected, it moves to `postgres_rejected.sql`.

-- M23: the sizes a type takes. Every known type takes two numbers of any form.
SELECT CAST(a AS VARCHAR(10, 2))
CREATE TABLE t (a INTEGER(4))
CREATE TABLE t (a VARCHAR(1e9))

-- M20-32: a test after `IS DISTINCT FROM`, which does not chain. The parser asks this of an operator
-- with two operands alone.
SELECT 1 IS DISTINCT FROM 2 IS NULL
SELECT a IS NOT DISTINCT FROM b IS TRUE

-- M20-32: the first bound of a `BETWEEN` is an expression without `NOT`.
SELECT a BETWEEN NOT b AND c

-- M20-32: `ORDER BY`, `LIMIT` and their like before a set operator need brackets round that `SELECT`.
SELECT 1 ORDER BY 1 UNION SELECT 2
SELECT 1 LIMIT 1 UNION SELECT 2

-- M20-32: `EXTRACT` takes a word that is no keyword, one of six that are, or a string.
SELECT EXTRACT(int FROM a)

-- M20-32: `OPERATOR` before a bracket is no function.
SELECT OPERATOR(1)

-- M20-32: a number with a digit separator and a string of bits where only a string can stand.
SELECT DATE 1_0
SELECT INTERVAL x'00'

-- M20-32: a quoted name that is empty, and a parameter that runs into a word.
SELECT ""
SELECT $1uuid

-- M20-32: a type and a function whose first name is a keyword of another class.
SELECT 1::bit.a
DROP FUNCTION IF EXISTS left.f()

-- M20-20: the value of a `DEFAULT` is an expression without `NOT`, `AND`, `IN`, `LIKE` and `BETWEEN`.
CREATE TABLE t (a boolean DEFAULT 1 IN (1, 2))
CREATE TABLE t (a boolean DEFAULT b LIKE c)
ALTER TABLE t ADD COLUMN a boolean DEFAULT 1 OR NOT NULL

-- M20-20: an operator after a call in the key of an index.
CREATE INDEX i ON t (lower(a) || b)

-- M20-20: a constraint trigger is `FOR EACH ROW`.
CREATE CONSTRAINT TRIGGER g AFTER INSERT ON t EXECUTE FUNCTION f()

-- M20-20: `SET` is no alias of the target of a `MERGE`.
MERGE INTO t SET USING s ON a WHEN MATCHED THEN DELETE

-- M20-20: a time zone is a string, a number or a word that is no keyword.
SET TIME ZONE delete
SET TIME ZONE INTERVAL '1' OR HOUR

-- M20-20: a word that names only a column is no value of a storage parameter.
CREATE INDEX i ON t (a) WITH (fastupdate = position)
