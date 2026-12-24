-- SQL that SQLite rejects, and `sqlite` too (D86). One statement a line; a comment says what is wrong
-- with those under it. `checks/README.md` says how they are found.

-- A table has a schema and no more before its name.
SELECT * FROM a.b.c
SELECT a.b.c.d

-- A blob has two digits for each byte.
SELECT x'0'

-- A reserved word is no name.
SELECT 1 FROM table
CREATE TABLE select (a)

-- What only other databases have.
SELECT a::int
SELECT INTERVAL '1' DAY
CREATE OR REPLACE VIEW v AS SELECT 1
TRUNCATE t
DROP TABLE t CASCADE
SELECT a FROM t FETCH FIRST 1 ROW ONLY
SELECT EXTRACT(YEAR FROM a)

-- A set operator has no `ALL` but `UNION`.
SELECT 1 EXCEPT ALL SELECT 2
