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

--! ok
VALUES (1, 'a'), (2, 'b') UNION ALL TABLE ONLY t

--! ok
SELECT x.* FROM (VALUES (1), ((TABLE u))) x

--! error chronicle::parse::unexpected_token
VALUES 1

--! error chronicle::parse::unexpected_token
SELECT table FROM t

--! ok
CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS i ON ONLY s.t USING btree (lower(a) COLLATE "C" text_ops DESC NULLS LAST, b) INCLUDE (c) NULLS NOT DISTINCT WITH (fillfactor = 70) TABLESPACE ts WHERE a > 1

--! ok
DROP INDEX CONCURRENTLY IF EXISTS s.i, j CASCADE

--! ok
ALTER INDEX s.i ATTACH PARTITION s.j

--! error chronicle::parse::unexpected_token
ALTER INDEX i BOGUS

--! ok
CREATE OR REPLACE FUNCTION s.f(a int, VARIADIC b text[] DEFAULT NULL, t.c%TYPE) RETURNS TABLE (x int, y text) LANGUAGE plpgsql IMMUTABLE STRICT SECURITY DEFINER SET search_path = s, public COST 10 AS $$BEGIN; END$$

--! ok
DROP FUNCTION IF EXISTS s.f(int, OUT text), g CASCADE

--! ok
DO $$BEGIN PERFORM 1; END$$ LANGUAGE plpgsql

--! error chronicle::parse::unexpected_token
DO BEGIN

--! ok
CALL s.p(1, a => 2)

--! ok
CREATE CONSTRAINT TRIGGER g AFTER INSERT OR UPDATE OF a, b ON s.t DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.a > 1) EXECUTE FUNCTION s.f('x', 1)

--! ok
DROP TRIGGER IF EXISTS g ON s.t

--! ok
CREATE SEQUENCE IF NOT EXISTS s.q AS bigint START WITH 1 INCREMENT BY -1 NO MINVALUE MAXVALUE 10 CACHE 1 CYCLE OWNED BY s.t.a

--! ok
ALTER SEQUENCE s.q RESTART WITH 5 OWNED BY NONE

--! ok
GRANT SELECT (a), UPDATE ON TABLE s.t, u TO r, PUBLIC WITH GRANT OPTION

--! ok
GRANT EXECUTE ON FUNCTION f(int) TO r

--! ok
REVOKE ALL PRIVILEGES ON ALL TABLES IN SCHEMA s FROM r CASCADE

--! ok
CREATE POLICY p ON t AS RESTRICTIVE FOR UPDATE TO r USING (a = 1) WITH CHECK (b IS NOT NULL)

--! ok
CREATE SCHEMA IF NOT EXISTS s AUTHORIZATION r

--! ok
CREATE EXTENSION IF NOT EXISTS "uuid-ossp" WITH SCHEMA public VERSION '1.1' CASCADE

--! ok
CREATE MATERIALIZED VIEW IF NOT EXISTS s.v (a) WITH (fillfactor = 70) AS SELECT 1 WITH NO DATA

--! ok
CREATE TYPE s.e AS ENUM ('a', 'b')

--! ok
CREATE TYPE s.c AS (a int, b text COLLATE "C")

--! ok
CREATE DOMAIN d AS text DEFAULT 'a' CONSTRAINT c CHECK (VALUE <> '') NOT NULL

--! ok
COMMENT ON FUNCTION s.f(int) IS 'it runs'

--! ok
TRUNCATE TABLE ONLY s.t, u RESTART IDENTITY CASCADE

--! ok
SET LOCAL search_path TO s, public

--! ok
SET SESSION CHARACTERISTICS AS TRANSACTION ISOLATION LEVEL READ COMMITTED, READ ONLY

--! ok
SHOW TIME ZONE

--! ok
ANALYZE VERBOSE s.t (a, b)

--! ok
BEGIN; SAVEPOINT a; ROLLBACK TO SAVEPOINT a; COMMIT AND NO CHAIN

--! ok
COPY s.t (a, b) FROM STDIN WITH (FORMAT csv, HEADER, NULL '')

--! ok
COPY (DELETE FROM t RETURNING a) TO STDOUT

--! ok
EXPLAIN (ANALYZE, FORMAT json) UPDATE t SET a = 1

--! error chronicle::parse::unexpected_token
EXPLAIN EXPLAIN SELECT 1
