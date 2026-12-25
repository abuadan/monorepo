//! What SQLite has and this dialect does not read yet, by the words it begins with (D93). Building the
//! dialect parses each example, so a construct leaves this list when the dialect learns to read it.
//!
//! A comment names the pages of sqlite.org that have a group. SQLite 3.54.0 parses every example, but for
//! those of a trigger, which stop before the `;` of its body.
//!
//! What begins with no words of its own cannot be listed and is a syntax error: `roadmap.md` has those.

use crate::unsupported::{At, starts};
use chronicle_authoring::spec::UnsupportedPlace as P;
use chronicle_authoring::{Keyword, SyntaxKind as K};

#[rustfmt::skip]
pub(super) const LISTED: &[At] = &[
    // lang_explain.html, lang_replace.html, lang_transaction.html, lang_savepoint.html,
    // lang_createindex.html, lang_attach.html, lang_detach.html, lang_vacuum.html, lang_analyze.html,
    // lang_reindex.html, lang_createtrigger.html, lang_createvtab.html, lang_conflict.html. The body of a
    // trigger holds `;`, so its statements and its `END` are read as if they stood alone.
    At { place: P::Statement, constructs: &[
        starts("EXPLAIN", "EXPLAIN SELECT 1"),
        starts("REPLACE INTO", "REPLACE INTO t VALUES (1)"),
        starts("BEGIN", "BEGIN TRANSACTION"),
        starts("COMMIT", "COMMIT TRANSACTION"),
        starts("END", "END TRANSACTION").named("`END` as a statement"),
        starts("ROLLBACK", "ROLLBACK TO a"),
        starts("SAVEPOINT", "SAVEPOINT a"),
        starts("RELEASE", "RELEASE a"),
        starts("CREATE INDEX", "CREATE INDEX i ON t (a)"),
        starts("CREATE UNIQUE INDEX", "CREATE UNIQUE INDEX i ON t (a)"),
        starts("ATTACH", "ATTACH 'x' AS y"),
        starts("DETACH", "DETACH y"),
        starts("VACUUM", "VACUUM main"),
        starts("ANALYZE", "ANALYZE t"),
        starts("REINDEX", "REINDEX t"),
        starts("CREATE TRIGGER", "CREATE TRIGGER r INSERT ON t BEGIN SELECT 1"),
        starts("CREATE TEMP TRIGGER", "CREATE TEMP TRIGGER r INSERT ON t BEGIN SELECT 1"),
        starts("CREATE TEMPORARY TRIGGER", "CREATE TEMPORARY TRIGGER r INSERT ON t BEGIN SELECT 1"),
        starts("CREATE VIRTUAL TABLE", "CREATE VIRTUAL TABLE t USING fts5(a)"),
        starts("INSERT OR", "INSERT OR REPLACE INTO t VALUES (1)"),
        starts("UPDATE OR", "UPDATE OR IGNORE t SET a = 1"),
    ] },
    // lang_select.html: `VALUES` where a `SELECT` stands. As an operand (`a IN (VALUES (1))`) it is not
    // listed: no place says that a query begins there.
    At { place: P::Statement, constructs: &[
        starts("VALUES", "VALUES (1)").named("`VALUES` as a query"),
    ] },
    At { place: P::Inside(K::CommonTableExpression), constructs: &[
        starts("AS ( VALUES", "WITH c AS (VALUES (1)) SELECT 1").named("`VALUES` as a query"),
        starts("MATERIALIZED ( VALUES", "WITH c AS MATERIALIZED (VALUES (1)) SELECT 1").named("`VALUES` as a query"),
    ] },
    At { place: P::Table, constructs: &[
        starts("( VALUES", "SELECT 1 FROM (VALUES (1))").named("`VALUES` as a query"),
    ] },
    At { place: P::After(K::Select), constructs: &[
        starts("UNION VALUES", "SELECT 1 UNION VALUES (1)").named("`VALUES` as a query"),
        starts("UNION ALL VALUES", "SELECT 1 UNION ALL VALUES (1)").named("`VALUES` as a query"),
        starts("INTERSECT VALUES", "SELECT 1 INTERSECT VALUES (1)").named("`VALUES` as a query"),
        starts("EXCEPT VALUES", "SELECT 1 EXCEPT VALUES (1)").named("`VALUES` as a query"),
    ] },
    // lang_with.html.
    At { place: P::After(K::WithClause), constructs: &[
        starts("INSERT INTO", "WITH c AS (SELECT 1) INSERT INTO t SELECT 1").named("`INSERT INTO` after `WITH`"),
        starts("INSERT OR", "WITH c AS (SELECT 1) INSERT OR IGNORE INTO t SELECT 1"),
        starts("REPLACE INTO", "WITH c AS (SELECT 1) REPLACE INTO t SELECT 1"),
        starts("UPDATE", "WITH c AS (SELECT 1) UPDATE t SET a = 1").named("`UPDATE` after `WITH`"),
        starts("DELETE FROM", "WITH c AS (SELECT 1) DELETE FROM t").named("`DELETE FROM` after `WITH`"),
    ] },
    // lang_insert.html, lang_upsert.html, lang_returning.html.
    At { place: P::Inside(K::InsertStatement), constructs: &[
        starts("AS", "INSERT INTO t AS u VALUES (1)").named("`AS` after the table of an `INSERT`"),
    ] },
    At { place: P::AfterEndingIn(K::InsertStatement, K::ValuesClause), constructs: &[
        starts("ON CONFLICT", "INSERT INTO t VALUES (1) ON CONFLICT DO NOTHING"),
    ] },
    At { place: P::AfterEndingIn(K::InsertStatement, K::Query), constructs: &[
        starts("ON CONFLICT", "INSERT INTO t SELECT 1 ON CONFLICT DO NOTHING"),
    ] },
    At { place: P::Inside(K::ReturningClause), constructs: &[
        starts("*", "DELETE FROM t RETURNING *").named("`*` in a `RETURNING`"),
    ] },
    At { place: P::After(K::ReturningClause), constructs: &[
        starts("AS", "DELETE FROM t RETURNING a AS b").named("`AS` in a `RETURNING`"),
    ] },
    // lang_update.html and lang_delete.html, with the `qualified-table-name` of lang_indexedby.html.
    At { place: P::Inside(K::UpdateStatement), constructs: &[
        starts("SET (", "UPDATE t SET (a, b) = (1, 2)").named("a list of columns in a `SET`"),
        starts("INDEXED BY", "UPDATE t INDEXED BY i SET a = 1"),
        starts("NOT INDEXED", "UPDATE t NOT INDEXED SET a = 1"),
    ] },
    At { place: P::After(K::UpdateStatement), constructs: &[
        starts("LIMIT", "UPDATE t SET a = 1 LIMIT 1").named("`LIMIT` in an `UPDATE`"),
        starts("ORDER BY", "UPDATE t SET a = 1 ORDER BY a LIMIT 1").named("`ORDER BY` in an `UPDATE`"),
    ] },
    At { place: P::After(K::DeleteStatement), constructs: &[
        starts("LIMIT", "DELETE FROM t LIMIT 1").named("`LIMIT` in a `DELETE`"),
        starts("ORDER BY", "DELETE FROM t ORDER BY a LIMIT 1").named("`ORDER BY` in a `DELETE`"),
        starts("INDEXED BY", "DELETE FROM t INDEXED BY i"),
        starts("NOT INDEXED", "DELETE FROM t NOT INDEXED"),
    ] },
    At { place: P::AfterEndingIn(K::UpdateStatement, K::TableReference), constructs: &[
        starts("JOIN", "UPDATE t SET a = 1 FROM u JOIN v ON a = b").named("`JOIN` in an `UPDATE`"),
        starts("INNER JOIN", "UPDATE t SET a = 1 FROM u INNER JOIN v ON a = b").named("`INNER JOIN` in an `UPDATE`"),
        starts("CROSS JOIN", "UPDATE t SET a = 1 FROM u CROSS JOIN v").named("`CROSS JOIN` in an `UPDATE`"),
        starts("NATURAL JOIN", "UPDATE t SET a = 1 FROM u NATURAL JOIN v").named("`NATURAL JOIN` in an `UPDATE`"),
        starts("LEFT JOIN", "UPDATE t SET a = 1 FROM u LEFT JOIN v ON a = b").named("`LEFT JOIN` in an `UPDATE`"),
        starts("LEFT OUTER JOIN", "UPDATE t SET a = 1 FROM u LEFT OUTER JOIN v ON a = b").named("`LEFT OUTER JOIN` in an `UPDATE`"),
        starts("RIGHT JOIN", "UPDATE t SET a = 1 FROM u RIGHT JOIN v ON a = b").named("`RIGHT JOIN` in an `UPDATE`"),
        starts("RIGHT OUTER JOIN", "UPDATE t SET a = 1 FROM u RIGHT OUTER JOIN v ON a = b").named("`RIGHT OUTER JOIN` in an `UPDATE`"),
        starts("FULL JOIN", "UPDATE t SET a = 1 FROM u FULL JOIN v ON a = b").named("`FULL JOIN` in an `UPDATE`"),
        starts("FULL OUTER JOIN", "UPDATE t SET a = 1 FROM u FULL OUTER JOIN v ON a = b").named("`FULL OUTER JOIN` in an `UPDATE`"),
    ] },
    At { place: P::Inside(K::SetClause), constructs: &[
        starts(", (", "UPDATE t SET a = 1, (b, c) = (1, 2)").named("a list of columns in a `SET`"),
    ] },
    // withoutrowid.html, stricttables.html.
    At { place: P::AfterWith(K::CreateStatement, Keyword::Table), constructs: &[
        starts("WITHOUT ROWID", "CREATE TABLE t (a INT PRIMARY KEY) WITHOUT ROWID"),
        starts("STRICT", "CREATE TABLE t (a INT) STRICT"),
    ] },
    // lang_createtable.html, gencol.html.
    At { place: P::After(K::ColumnDef), constructs: &[
        starts("CONSTRAINT", "CREATE TABLE t (a INT CONSTRAINT k NOT NULL)").named("`CONSTRAINT` on a column"),
        starts("COLLATE", "CREATE TABLE t (a TEXT COLLATE NOCASE)"),
        starts("GENERATED ALWAYS", "CREATE TABLE t (a INT, b INT GENERATED ALWAYS AS (a))"),
        starts("AS (", "CREATE TABLE t (a INT, b INT AS (a))").named("`AS` on a column"),
    ] },
    // lang_conflict.html, autoinc.html, foreignkeys.html.
    At { place: P::AfterWith(K::Constraint, Keyword::Primary), constructs: &[
        starts("ON CONFLICT", "CREATE TABLE t (a INT PRIMARY KEY ON CONFLICT IGNORE)"),
    ] },
    At { place: P::AfterWith(K::Constraint, Keyword::Unique), constructs: &[
        starts("ON CONFLICT", "CREATE TABLE t (a INT UNIQUE ON CONFLICT IGNORE)"),
    ] },
    At { place: P::AfterWith(K::Constraint, Keyword::Not), constructs: &[
        starts("ON CONFLICT", "CREATE TABLE t (a INT NOT NULL ON CONFLICT IGNORE)"),
    ] },
    At { place: P::AfterWith(K::Constraint, Keyword::Check), constructs: &[
        starts("ON CONFLICT", "CREATE TABLE t (a INT, CHECK (a) ON CONFLICT IGNORE)"),
    ] },
    At { place: P::AfterWith(K::Constraint, Keyword::Primary), constructs: &[
        starts("AUTOINCREMENT", "CREATE TABLE t (a INTEGER PRIMARY KEY AUTOINCREMENT)"),
        starts("ASC AUTOINCREMENT", "CREATE TABLE t (a INTEGER PRIMARY KEY ASC AUTOINCREMENT)"),
    ] },
    At { place: P::AfterWith(K::Constraint, Keyword::References), constructs: &[
        starts("ON DELETE", "CREATE TABLE t (a INT REFERENCES u (b) ON DELETE CASCADE)"),
        starts("ON UPDATE", "CREATE TABLE t (a INT REFERENCES u (b) ON UPDATE CASCADE)"),
    ] },
    // lang_altertable.html.
    At { place: P::Inside(K::AlterStatement), constructs: &[
        starts("ALTER", "ALTER TABLE t ALTER COLUMN a SET NOT NULL").named("`ALTER` in an `ALTER TABLE`"),
        starts("DROP CONSTRAINT", "ALTER TABLE t DROP CONSTRAINT k"),
        starts("ALTER COLUMN", "ALTER TABLE t ALTER COLUMN a SET NOT NULL").named("`ALTER COLUMN` in an `ALTER TABLE`"),
    ] },
    // lang_expr.html. `ESCAPE` after `GLOB` is not listed: nothing tells it from one after `=`, which is a
    // mistake.
    At { place: P::AfterOperand, constructs: &[
        starts("ISNULL", "SELECT a ISNULL FROM t"),
        starts("NOTNULL", "SELECT a NOTNULL FROM t"),
        starts("NOT NULL", "SELECT a NOT NULL FROM t").named("`NOT NULL` after an expression"),
        starts("==", "SELECT a == b FROM t"),
        starts("&", "SELECT a & b FROM t"),
        starts("|", "SELECT a | b FROM t"),
        starts("<<", "SELECT a << b FROM t"),
        starts(">>", "SELECT a >> b FROM t"),
        starts("COLLATE", "SELECT a COLLATE NOCASE FROM t"),
    ] },
    At { place: P::Operand, constructs: &[
        starts("~", "SELECT ~a FROM t"),
    ] },
    // lang_aggfunc.html, windowfunctions.html.
    At { place: P::After(K::CallExpr), constructs: &[
        starts("FILTER ( WHERE", "SELECT count(*) FILTER (WHERE a) FROM t").named("`FILTER`"),
    ] },
    At { place: P::After(K::WindowFrame), constructs: &[
        starts("EXCLUDE", "SELECT count(*) OVER (ORDER BY a ROWS CURRENT ROW EXCLUDE TIES) FROM t"),
    ] },
    // lang_indexedby.html.
    At { place: P::After(K::TableReference), constructs: &[
        starts("INDEXED BY", "SELECT 1 FROM t INDEXED BY i"),
        starts("NOT INDEXED", "SELECT 1 FROM t NOT INDEXED"),
    ] },
];
