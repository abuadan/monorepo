--! ok
SELECT a FROM @stage

--! ok
SELECT a, ROW_NUMBER() OVER (PARTITION BY b ORDER BY c) AS rn FROM t QUALIFY rn = 1

--! ok
SELECT a FROM t GROUP BY a HAVING COUNT(*) > 1 QUALIFY a > 0 ORDER BY a

--! error
SELECT a FROM t QUALIFY

--! error
SELECT a FROM t ORDER BY a QUALIFY a > 0

--! ok
SELECT a FROM t WHERE a != 1

--! error chronicle::parse::unexpected_token
CREATE TABLE t (a VARCHAR(TRUE))

--! error chronicle::parse::unexpected_token
SELECT f(*, 1) FROM t

--! error chronicle::parse::unexpected_token
SELECT f(1, 2 FROM t

--! error chronicle::parse::unclosed_delimiter
SELECT (1 + 2

--! error chronicle::lex::unterminated_string
SELECT 'abc

--! error chronicle::lex::unterminated_quoted_identifier
SELECT "abc
