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
