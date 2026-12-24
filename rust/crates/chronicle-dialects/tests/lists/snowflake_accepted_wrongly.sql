-- SQL that `snowflake` accepts and Snowflake's documentation excludes (D86). No database and no grammar
-- checked this list. One statement a line; the comment above it names the ticket that puts it right,
-- the cause and the page of docs.snowflake.com/en. When one is rejected, it moves to
-- `snowflake_rejected.sql`.

-- M23: the sizes a type takes. Every known type takes two numbers
-- (sql-reference/data-types-numeric: "precision and scale can't be specified").
CREATE TABLE t (a INT(4))
CREATE TABLE t (a VARCHAR(10, 2))
CREATE TABLE t (a DATE(3))

-- M23: literals with an invalid value. The only strings a LIMIT takes are '' and $$$$
-- (sql-reference/constructs/limit), and a hook does not see the text of one.
SELECT a FROM t LIMIT 'x'
