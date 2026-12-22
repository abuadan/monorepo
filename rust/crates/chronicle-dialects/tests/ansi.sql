--! ok
SELECT a, b FROM t WHERE c = 1 ORDER BY a

--! ok
SELECT a FROM t JOIN u ON t.id = u.id GROUP BY a HAVING COUNT(*) > 1

--! error chronicle::parse::unexpected_eof
SELECT a FROM

--! error
PRAGMA foreign_keys = ON

--! error
SELECT a FROM @stage

--! error
SELECT a FROM t WHERE a != 1

--! ok
SELECT U&'d!0061ta' UESCAPE '!', a FROM U&"t\0031"

--! error
SELECT U&'\00ZZ'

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

--! error chronicle::lex::unterminated_string
SELECT U&'abc
