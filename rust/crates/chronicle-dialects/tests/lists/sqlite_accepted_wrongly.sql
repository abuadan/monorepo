-- SQL that `sqlite` accepts and SQLite rejects (D86). One statement a line; the comment above it names
-- the ticket that puts it right and the cause, of which it is an example. When one is rejected, it
-- moves to `sqlite_rejected.sql`.

-- M20-32: `ORDER BY` and `LIMIT` before a set operator belong after the last `SELECT`.
SELECT 1 ORDER BY 1 UNION SELECT 2
SELECT 1 LIMIT 1 UNION SELECT 2
