--! ok
SELECT a::int, b::numeric(10, 2), c::text[], d::timestamp with time zone FROM t

--! ok
SELECT a FROM t WHERE id = $1 AND name = $2

--! ok
SELECT $$it's$$, $body$ a $$ b $body$

--! error
SELECT $tag$unterminated

--! ok
/* a /* nested */ comment */ SELECT 1

--! ok
CREATE TABLE orders (id serial PRIMARY KEY, customer_id bigint NOT NULL, amount numeric(10, 2), status text DEFAULT 'new', created_at timestamptz DEFAULT now(), paid boolean, meta jsonb, tags text[], ref uuid, code varchar(20))

--! ok
CREATE TABLE IF NOT EXISTS customers (id bigserial PRIMARY KEY, name text NOT NULL, born date)

--! ok
DROP TABLE IF EXISTS orders

--! ok
DROP VIEW IF EXISTS revenue

--! ok
CREATE OR REPLACE VIEW revenue AS SELECT customer_id, sum(amount)::numeric(12, 2) AS total FROM orders GROUP BY customer_id

--! error
SELECT a:: FROM t

--! ok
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
SELECT E'abc
