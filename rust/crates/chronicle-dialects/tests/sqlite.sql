--! ok
SELECT a, b FROM t WHERE c = ? AND d = :name

--! ok
SELECT a -> '$.x', b ->> '$.y.z' FROM t

--! ok
SELECT a ->> '$.k' || 'suffix' FROM t

--! ok
SELECT a FROM t WHERE name GLOB 'a*' OR name NOT GLOB 'b*'

--! ok
SELECT a FROM t WHERE name REGEXP '^a' AND body MATCH 'term' AND other NOT MATCH 'x'

--! ok
PRAGMA foreign_keys = ON

--! ok
PRAGMA journal_mode = WAL

--! ok
PRAGMA cache_size = -2000

--! ok
PRAGMA main.user_version = 3

--! ok
PRAGMA table_info(users)

--! ok
PRAGMA synchronous

--! ok
SELECT glob, regexp, match FROM t

--! error chronicle::parse::unexpected_eof
PRAGMA foreign_keys =

--! error chronicle::parse::unexpected_token
PRAGMA foreign_keys = (

--! error chronicle::parse::unexpected_eof
SELECT a FROM t WHERE name GLOB

--! error
SELECT a ->> FROM t

--! error chronicle::lex::unexpected_character
SELECT a FROM t WHERE b = @x

--! ok
SELECT "a", `b`, [c d] FROM [my table]

--! error
SELECT x ] FROM t

--! error chronicle::parse::reserved_word_as_name
SELECT 1 AS select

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
SELECT [abc
