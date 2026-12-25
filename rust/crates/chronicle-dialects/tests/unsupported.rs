//! What SQLite and Snowflake have and their dialects do not read yet (D93): a warning, never a syntax
//! error. Postgres's are in `tests/postgres/unsupported.rs`.
//!
//! Each of SQLite's statements was run in SQLite 3.54.0, which parses those listed. Snowflake's are from
//! the pages its list names.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle_authoring::{Dialect, ParseErrorKind, parse};
use chronicle_dialects::{snowflake, sqlite};

/// Statements, each with the constructs it is warned about.
type Listed = [(&'static str, &'static [&'static str])];

#[rustfmt::skip]
const SQLITE: &Listed = &[
    ("EXPLAIN QUERY PLAN SELECT 1", &["EXPLAIN"]),
    ("EXPLAIN DELETE FROM t", &["EXPLAIN"]),
    ("BEGIN", &["BEGIN"]),
    ("BEGIN IMMEDIATE", &["BEGIN"]),
    ("COMMIT", &["COMMIT"]),
    ("END", &["END"]),
    ("ROLLBACK", &["ROLLBACK"]),
    ("ROLLBACK TRANSACTION TO SAVEPOINT a", &["ROLLBACK"]),
    ("RELEASE SAVEPOINT a", &["RELEASE"]),
    ("VACUUM", &["VACUUM"]),
    ("VACUUM INTO 'x'", &["VACUUM"]),
    ("ANALYZE", &["ANALYZE"]),
    ("REINDEX", &["REINDEX"]),
    ("CREATE INDEX IF NOT EXISTS i ON t (a) WHERE b", &["CREATE INDEX"]),
    ("CREATE UNIQUE INDEX IF NOT EXISTS main.i ON t (a DESC)", &["CREATE UNIQUE INDEX"]),
    ("CREATE TRIGGER IF NOT EXISTS r AFTER INSERT ON t BEGIN UPDATE u SET a = NEW.a; SELECT 1; END", &["CREATE TRIGGER", "END"]),
    ("CREATE TEMP TRIGGER r INSERT ON t BEGIN SELECT 1; END", &["CREATE TEMP TRIGGER", "END"]),
    ("VALUES (1), (2)", &["VALUES"]),
    ("VALUES (1) UNION SELECT 2", &["VALUES"]),
    ("SELECT 1 UNION VALUES (1)", &["UNION VALUES"]),
    ("SELECT * FROM (VALUES (1), (2))", &["( VALUES"]),
    ("WITH c AS (VALUES (1)) SELECT * FROM c", &["AS ( VALUES"]),
    ("INSERT INTO t SELECT 1 FROM u WHERE true ON CONFLICT (a) DO UPDATE SET b = 1", &["ON CONFLICT"]),
    ("INSERT INTO t VALUES (1) ON CONFLICT DO NOTHING RETURNING *", &["ON CONFLICT"]),
    ("INSERT INTO t AS u (a) VALUES (1)", &["AS"]),
    ("INSERT INTO t DEFAULT VALUES RETURNING a, b AS c", &["AS"]),
    ("UPDATE t SET a = 1, (b, c) = (1, 2)", &[", ("]),
    ("UPDATE t SET a = 1 WHERE b LIMIT 1", &["LIMIT"]),
    ("UPDATE t SET a = 1 WHERE b ORDER BY c", &["ORDER BY"]),
    ("DELETE FROM t WHERE a LIMIT 1", &["LIMIT"]),
    ("DELETE FROM t WHERE a RETURNING b LIMIT 1", &["LIMIT"]),
    ("UPDATE t SET a = 1 FROM u x LEFT JOIN v ON a", &["LEFT JOIN"]),
    ("UPDATE t SET a = 1 FROM u, v JOIN w", &["JOIN"]),
    ("UPDATE t SET a = 1 FROM u INDEXED BY i", &["INDEXED BY"]),
    ("UPDATE t INDEXED BY i SET a = 1", &["INDEXED BY"]),
    ("DELETE FROM t NOT INDEXED WHERE a", &["NOT INDEXED"]),
    ("CREATE TABLE t (a INT) WITHOUT ROWID, STRICT", &["WITHOUT ROWID"]),
    ("CREATE TABLE t (a INT) STRICT, WITHOUT ROWID", &["STRICT"]),
    ("CREATE TABLE t (a CONSTRAINT k NOT NULL, b INT)", &["CONSTRAINT"]),
    ("CREATE TABLE t (a INT NOT NULL CONSTRAINT k UNIQUE)", &["CONSTRAINT"]),
    ("CREATE TABLE t (a TEXT NOT NULL COLLATE NOCASE)", &["COLLATE"]),
    ("CREATE TABLE t (a COLLATE NOCASE)", &["COLLATE"]),
    ("CREATE TABLE t (a INT NOT NULL ON CONFLICT FAIL)", &["ON CONFLICT"]),
    ("CREATE TABLE t (a INT, UNIQUE (a) ON CONFLICT IGNORE)", &["ON CONFLICT"]),
    ("CREATE TABLE t (a INT, CHECK (a) ON CONFLICT IGNORE)", &["ON CONFLICT"]),
    ("CREATE TABLE t (a INT, b AS (a))", &["AS ("]),
    ("CREATE TABLE t (a INT, b INT NOT NULL AS (a) STORED)", &["AS ("]),
    ("CREATE TABLE t (a INTEGER PRIMARY KEY ASC AUTOINCREMENT)", &["ASC AUTOINCREMENT"]),
    ("CREATE TABLE t (a INT, FOREIGN KEY (a) REFERENCES u (b) ON DELETE CASCADE ON UPDATE SET NULL)", &["ON DELETE"]),
    ("ALTER TABLE t ALTER a DROP NOT NULL", &["ALTER"]),
    ("ALTER TABLE t ADD COLUMN a INT REFERENCES u ON DELETE CASCADE", &["ON DELETE"]),
    ("SELECT 1 FROM t WHERE a ISNULL AND b NOTNULL", &["ISNULL"]),
    ("SELECT 1 FROM t WHERE a NOT NULL AND b", &["NOT NULL"]),
    ("SELECT 1 FROM t WHERE a==b", &["=="]),
    ("SELECT 1 FROM t WHERE a & 1", &["&"]),
    ("SELECT a|b, a<<1, a>>1 FROM t", &["|"]),
    ("SELECT a & ~b FROM t", &["&"]),
    ("SELECT 1 FROM t WHERE ~a", &["~"]),
    ("SELECT ~~a FROM t", &["~"]),
    ("SELECT ~1", &["~"]),
    ("SELECT - ~a FROM t", &["~"]),
    ("SELECT f(~a) FROM t", &["~"]),
    ("SELECT a = b COLLATE NOCASE FROM t", &["COLLATE"]),
    ("SELECT 1 FROM t ORDER BY a COLLATE NOCASE DESC", &["COLLATE"]),
    ("SELECT sum(a) FILTER (WHERE b) OVER w FROM t WINDOW w AS (ORDER BY a)", &["FILTER ( WHERE"]),
    ("SELECT count(*) OVER (ORDER BY a ROWS BETWEEN 1 PRECEDING AND CURRENT ROW EXCLUDE NO OTHERS) FROM t", &["EXCLUDE"]),
    ("SELECT 1 FROM t AS x INDEXED BY i WHERE a", &["INDEXED BY"]),
    ("SELECT 1 FROM t x NOT INDEXED, u", &["NOT INDEXED"]),
    ("SELECT 1 FROM t JOIN u INDEXED BY i ON a", &["INDEXED BY"]),
    ("WITH c AS (SELECT 1) UPDATE OR IGNORE t SET a = 1", &["UPDATE"]),
    ("REPLACE INTO t (a) VALUES (1)", &["REPLACE INTO"]),
    ("SAVEPOINT a", &["SAVEPOINT"]),
    ("ATTACH DATABASE 'x' AS y", &["ATTACH"]),
    ("DETACH DATABASE y", &["DETACH"]),
    ("CREATE TRIGGER r DELETE ON t BEGIN SELECT 1", &["CREATE TRIGGER"]),
    ("CREATE TEMPORARY TRIGGER r DELETE ON t BEGIN SELECT 1", &["CREATE TEMPORARY TRIGGER"]),
    ("CREATE VIRTUAL TABLE IF NOT EXISTS t USING fts5(a)", &["CREATE VIRTUAL TABLE"]),
    ("INSERT OR IGNORE INTO t SELECT 1", &["INSERT OR"]),
    ("UPDATE OR REPLACE t SET a = 1", &["UPDATE OR"]),
    ("WITH c AS (SELECT 1) INSERT INTO t SELECT * FROM c", &["INSERT INTO"]),
    ("WITH c AS (SELECT 1) INSERT OR IGNORE INTO t SELECT * FROM c", &["INSERT OR"]),
    ("WITH c AS (SELECT 1) REPLACE INTO t SELECT * FROM c", &["REPLACE INTO"]),
    ("WITH c AS (SELECT 1) DELETE FROM t WHERE a IN c", &["DELETE FROM"]),
    ("WITH c AS NOT MATERIALIZED (VALUES (1)) SELECT 1", &["MATERIALIZED ( VALUES"]),
    ("SELECT 1 UNION ALL VALUES (1)", &["UNION ALL VALUES"]),
    ("SELECT 1 INTERSECT VALUES (1)", &["INTERSECT VALUES"]),
    ("SELECT 1 EXCEPT VALUES (1)", &["EXCEPT VALUES"]),
    ("UPDATE t SET (a, b) = (SELECT 1, 2)", &["SET ("]),
    ("DELETE FROM t WHERE a ORDER BY b LIMIT 1", &["ORDER BY"]),
    ("UPDATE t NOT INDEXED SET a = 1", &["NOT INDEXED"]),
    ("DELETE FROM t INDEXED BY i WHERE a", &["INDEXED BY"]),
    ("UPDATE t SET a = 1 FROM b CROSS JOIN c", &["CROSS JOIN"]),
    ("UPDATE t SET a = 1 FROM b INNER JOIN c ON d", &["INNER JOIN"]),
    ("UPDATE t SET a = 1 FROM b NATURAL JOIN c", &["NATURAL JOIN"]),
    ("UPDATE t SET a = 1 FROM b LEFT OUTER JOIN c ON d", &["LEFT OUTER JOIN"]),
    ("UPDATE t SET a = 1 FROM b RIGHT JOIN c ON d", &["RIGHT JOIN"]),
    ("UPDATE t SET a = 1 FROM b RIGHT OUTER JOIN c ON d", &["RIGHT OUTER JOIN"]),
    ("UPDATE t SET a = 1 FROM b FULL JOIN c ON d", &["FULL JOIN"]),
    ("UPDATE t SET a = 1 FROM b FULL OUTER JOIN c ON d", &["FULL OUTER JOIN"]),
    ("CREATE TABLE t (a INTEGER PRIMARY KEY AUTOINCREMENT, b)", &["AUTOINCREMENT"]),
    ("CREATE TABLE t (a INT, b INT GENERATED ALWAYS AS (a) STORED)", &["GENERATED ALWAYS"]),
    ("CREATE TABLE t (a INT REFERENCES u ON UPDATE SET NULL)", &["ON UPDATE"]),
    ("ALTER TABLE t ALTER COLUMN a DROP NOT NULL", &["ALTER COLUMN"]),
    ("ALTER TABLE t DROP CONSTRAINT k", &["DROP CONSTRAINT"]),
    ("SELECT a << 1 FROM t", &["<<"]),
    ("SELECT a >> 1 FROM t", &[">>"]),
    ("SELECT 1 FROM t WHERE b NOTNULL", &["NOTNULL"]),
    ("DELETE FROM t WHERE a RETURNING *", &["*"]),
];

#[rustfmt::skip]
const SNOWFLAKE: &Listed = &[
    ("SELECT 1 MINUS SELECT 2", &["MINUS SELECT"]),
    ("(SELECT 1) MINUS (SELECT 2)", &["MINUS ("]),
    ("SELECT 1 UNION SELECT 2 MINUS SELECT 3", &["MINUS SELECT"]),
    ("SELECT * FROM (SELECT 1 MINUS SELECT 2) x", &["MINUS SELECT"]),
    ("WITH c AS (SELECT 1 a MINUS SELECT 2) SELECT * FROM c", &["MINUS SELECT"]),
    ("CREATE TABLE t AS SELECT 1 a MINUS SELECT 2", &["MINUS SELECT"]),
    ("SELECT 1 a UNION BY NAME SELECT 2 a", &["UNION BY NAME"]),
    ("SELECT 1 a UNION DISTINCT BY NAME SELECT 2 a", &["UNION DISTINCT BY NAME"]),
    ("SELECT 1 a UNION SELECT 2 a UNION ALL BY NAME SELECT 2 a", &["UNION ALL BY NAME"]),
    ("(SELECT 1 a) UNION ALL BY NAME (SELECT 2 a)", &["UNION ALL BY NAME"]),
    ("SELECT * FROM (SELECT 1 a UNION ALL BY NAME SELECT 2 a)", &["UNION ALL BY NAME"]),
    ("MERGE INTO t USING u ON t.a = u.a WHEN MATCHED THEN DELETE WHEN NOT MATCHED THEN INSERT ALL BY NAME", &["ALL BY NAME"]),
    ("MERGE INTO t USING u ON t.a = u.a WHEN MATCHED AND u.b THEN UPDATE ALL BY NAME WHEN NOT MATCHED THEN INSERT ALL BY NAME", &["ALL BY NAME"]),
    ("SELECT a FROM t WHERE insert(b, 1, 2, 'x') = 'y'", &["INSERT ("]),
    ("SELECT UPPER(INSERT(b, 1, 2, 'x')) FROM t", &["INSERT ("]),
    ("SELECT 1 MINUS (SELECT 2)", &["MINUS ("]),
    ("SELECT 1 a UNION ALL BY NAME SELECT 2 a", &["UNION ALL BY NAME"]),
    ("(SELECT 1 a) UNION BY NAME (SELECT 2 a)", &["UNION BY NAME"]),
    ("(SELECT 1 a) UNION DISTINCT BY NAME (SELECT 2 a)", &["UNION DISTINCT BY NAME"]),
    ("SELECT a + INTERVAL '3' YEARS FROM t", &["YEARS"]),
    ("SELECT a + INTERVAL '3' MONTHS FROM t", &["MONTHS"]),
    ("SELECT a + INTERVAL '3' DAYS FROM t", &["DAYS"]),
    ("SELECT a + INTERVAL '3' HOURS FROM t", &["HOURS"]),
    ("SELECT a + INTERVAL '3' MINUTES FROM t", &["MINUTES"]),
    ("SELECT a + INTERVAL '3' SECONDS FROM t", &["SECONDS"]),
];

/// What the message calls each construct whose first words are read elsewhere.
type Named = [(&'static str, &'static str)];

#[rustfmt::skip]
const SQLITE_NAMED: &Named = &[
    ("VALUES (1)", "`VALUES` as a query"),
    ("WITH c AS (VALUES (1)) SELECT 1", "`VALUES` as a query"),
    ("WITH c AS MATERIALIZED (VALUES (1)) SELECT 1", "`VALUES` as a query"),
    ("SELECT 1 FROM (VALUES (1))", "`VALUES` as a query"),
    ("SELECT 1 UNION VALUES (1)", "`VALUES` as a query"),
    ("SELECT 1 UNION ALL VALUES (1)", "`VALUES` as a query"),
    ("SELECT 1 INTERSECT VALUES (1)", "`VALUES` as a query"),
    ("SELECT 1 EXCEPT VALUES (1)", "`VALUES` as a query"),
    ("END", "`END` as a statement"),
    ("WITH c AS (SELECT 1) INSERT INTO t SELECT 1", "`INSERT INTO` after `WITH`"),
    ("WITH c AS (SELECT 1) UPDATE t SET a = 1", "`UPDATE` after `WITH`"),
    ("WITH c AS (SELECT 1) DELETE FROM t", "`DELETE FROM` after `WITH`"),
    ("INSERT INTO t AS u VALUES (1)", "`AS` after the table of an `INSERT`"),
    ("DELETE FROM t RETURNING *", "`*` in a `RETURNING`"),
    ("DELETE FROM t RETURNING a AS b", "`AS` in a `RETURNING`"),
    ("UPDATE t SET (a, b) = (1, 2)", "a list of columns in a `SET`"),
    ("UPDATE t SET a = 1, (b, c) = (1, 2)", "a list of columns in a `SET`"),
    ("UPDATE t SET a = 1 LIMIT 1", "`LIMIT` in an `UPDATE`"),
    ("UPDATE t SET a = 1 ORDER BY a", "`ORDER BY` in an `UPDATE`"),
    ("DELETE FROM t LIMIT 1", "`LIMIT` in a `DELETE`"),
    ("DELETE FROM t ORDER BY a", "`ORDER BY` in a `DELETE`"),
    ("UPDATE t SET a = 1 FROM u JOIN v ON a = b", "`JOIN` in an `UPDATE`"),
    ("UPDATE t SET a = 1 FROM u INNER JOIN v ON a = b", "`INNER JOIN` in an `UPDATE`"),
    ("UPDATE t SET a = 1 FROM u CROSS JOIN v", "`CROSS JOIN` in an `UPDATE`"),
    ("UPDATE t SET a = 1 FROM u NATURAL JOIN v", "`NATURAL JOIN` in an `UPDATE`"),
    ("UPDATE t SET a = 1 FROM u LEFT JOIN v ON a = b", "`LEFT JOIN` in an `UPDATE`"),
    ("UPDATE t SET a = 1 FROM u LEFT OUTER JOIN v ON a = b", "`LEFT OUTER JOIN` in an `UPDATE`"),
    ("UPDATE t SET a = 1 FROM u RIGHT JOIN v ON a = b", "`RIGHT JOIN` in an `UPDATE`"),
    ("UPDATE t SET a = 1 FROM u RIGHT OUTER JOIN v ON a = b", "`RIGHT OUTER JOIN` in an `UPDATE`"),
    ("UPDATE t SET a = 1 FROM u FULL JOIN v ON a = b", "`FULL JOIN` in an `UPDATE`"),
    ("UPDATE t SET a = 1 FROM u FULL OUTER JOIN v ON a = b", "`FULL OUTER JOIN` in an `UPDATE`"),
    ("CREATE TABLE t (a INT CONSTRAINT k NOT NULL)", "`CONSTRAINT` on a column"),
    ("CREATE TABLE t (a INT, b INT AS (a))", "`AS` on a column"),
    ("ALTER TABLE t ALTER a SET NOT NULL", "`ALTER` in an `ALTER TABLE`"),
    ("ALTER TABLE t ALTER COLUMN a SET NOT NULL", "`ALTER COLUMN` in an `ALTER TABLE`"),
    ("SELECT a NOT NULL FROM t", "`NOT NULL` after an expression"),
    ("SELECT count(*) FILTER (WHERE a) FROM t", "`FILTER`"),
];

#[rustfmt::skip]
const SNOWFLAKE_NAMED: &Named = &[
    ("SELECT 1 MINUS SELECT 2", "`MINUS`"),
    ("SELECT 1 MINUS (SELECT 2)", "`MINUS`"),
    ("SELECT INSERT('abc', 1, 2, 'Z')", "the function `INSERT`"),
];

#[test]
fn a_message_says_where_a_construct_is_not_supported() {
    for (dialect, named) in [
        (sqlite::dialect(), SQLITE_NAMED),
        (snowflake::dialect(), SNOWFLAKE_NAMED),
    ] {
        for (source, name) in named {
            let parsed = parse(source, &dialect);
            let messages: Vec<_> = parsed.errors().iter().map(ToString::to_string).collect();
            let expected = format!("{name} is not supported yet in the `{dialect}` dialect");
            assert_eq!(messages, [expected], "{source}");
        }
        for spec in dialect.syntax().unsupported() {
            if let Some(name) = spec.construct.name() {
                assert!(named.iter().any(|(_, tested)| *tested == name), "{name}");
            }
        }
    }
}

/// `source` gets one warning for each construct, which names it and covers its words, and nothing
/// else.
#[track_caller]
fn assert_listed(dialect: &Dialect, listed: &Listed) {
    let compact = |text: &str| text.replace(char::is_whitespace, "").to_uppercase();
    for (source, constructs) in listed {
        let parsed = parse(source, dialect);
        let mut names = Vec::new();
        for error in parsed.errors() {
            let ParseErrorKind::NotSupportedYet {
                construct,
                dialect: name,
            } = error.kind()
            else {
                panic!("{source}: {error}");
            };
            assert_eq!(&**name, dialect.name());
            let construct = construct.begins().to_string();
            let covered = &source[error.span()];
            assert_eq!(compact(&construct), compact(covered), "{source}");
            names.push(construct);
        }
        assert_eq!(names, *constructs, "{source}");
    }
}

/// Each has an error, and nothing in it is excused as not supported yet.
#[track_caller]
fn assert_syntax_errors(dialect: &Dialect, sources: &[&str]) {
    for source in sources {
        let parsed = parse(source, dialect);
        assert!(!parsed.errors().is_empty(), "{source}");
        for error in parsed.errors() {
            assert!(!error.is_not_supported_yet(), "{source}: {error}");
        }
    }
}

#[track_caller]
fn assert_accepted(dialect: &Dialect, sources: &[&str]) {
    for source in sources {
        assert!(parse(source, dialect).errors().is_empty(), "{source}");
    }
}

#[test]
fn each_construct_of_sqlite_is_named_where_it_begins() {
    assert_listed(&sqlite::dialect(), SQLITE);
}

#[test]
fn each_construct_of_snowflake_is_named_where_it_begins() {
    assert_listed(&snowflake::dialect(), SNOWFLAKE);
}

/// The likeliest mistakes near SQLite's constructs. SQLite has a syntax error in all but
/// `AUTO_INCREMENT` and `ON CONFLICT` directly after a type, which are forms of its own.
#[test]
fn a_mistake_near_a_construct_of_sqlite_is_a_syntax_error() {
    assert_syntax_errors(
        &sqlite::dialect(),
        &[
            "UPDATE t SET a = 1 FROM u WHERE x JOIN v ON y",
            "UPDATE t SET a = 1 FROM u WHERE x LEFT JOIN v ON y",
            "UPDATE t SET a = 1 FROM u RETURNING a JOIN v ON y",
            "INSERT INTO t VALUES (1) RETURNING a ON CONFLICT DO NOTHING",
            "INSERT INTO t SELECT 1 RETURNING a ON CONFLICT DO NOTHING",
            "INSERT INTO t DEFAULT VALUES ON CONFLICT DO NOTHING",
            "INSERT INTO t DEFAULT VALUES RETURNING a ON CONFLICT DO NOTHING",
            "CREATE TABLE t (a INT REFERENCES u (b) ON CONFLICT IGNORE)",
            "CREATE TABLE t (a INT REFERENCES u ON CONFLICT IGNORE)",
            "CREATE TABLE t (a INT DEFAULT 1 ON CONFLICT IGNORE)",
            "CREATE TABLE t (a INT, FOREIGN KEY (a) REFERENCES u (b) ON CONFLICT IGNORE)",
            "CREATE INDX i ON t (a)",
            "CREATE UNIQUE TABLE t (a)",
            "VALUE (1)",
            "ROLBACK",
            "REPLACE t VALUES (1)",
            "INSERT t VALUES (1)",
            "INSERT INTO t AS SELECT 1",
            "INSERT INTO t ON CONFLICT DO NOTHING",
            "INSERT INTO t VALUES (1) ON CONFLCT DO NOTHING",
            "INSERT INTO t VALUES (1) LIMIT 1",
            "UPDATE t ON CONFLICT IGNORE SET a = 1",
            "SELECT 1 ON CONFLICT DO NOTHING",
            "DELETE FROM t RETURNING a AS",
            "DELETE FROM t RETURNING",
            "DELETE FROM t RETURNING AS b",
            "UPDATE t SET a = 1 LIMT 1",
            "UPDATE t LIMIT 1 SET a = 1",
            "DELETE FROM t JOIN u ON a = b",
            "UPDATE t JOIN u ON a = b SET a = 1",
            "UPDATE t SET a = 1 JOIN u ON a = b",
            "CREATE TABLE t (a INT) WITHOUT ROWIDS",
            "CREATE TABLE t (a INT) STRCT",
            "CREATE VIEW v AS SELECT 1 FROM t x STRICT",
            "CREATE TABLE t (CONSTRAINT k NOT NULL)",
            "CREATE TABLE t (a INT AS b)",
            "CREATE TABLE t (a INT AUTOINCREMENT)",
            "CREATE TABLE t (a INT NOT NULL AUTOINCREMENT)",
            "CREATE TABLE t (a INT UNIQUE AUTO_INCREMENT)",
            "CREATE TABLE t (a INT NOT NULL ON DELETE CASCADE)",
            "CREATE TABLE t (a INT ON CONFLICT IGNORE)",
            "ALTER TABLE t RENAME ALTER a",
            "ALTER TABLE t DROP CONSTRAIN k",
            "SELECT a IS NUL FROM t WHERE",
            "SELECT 1 FROM t WHERE ISNULL a",
            "SELECT 1 FROM t WHERE a NOT b",
            "SELECT a && b FROM t",
            "SELECT a === b FROM t",
            "SELECT a = = b FROM t",
            "SELECT a <<< b FROM t",
            "SELECT a || | b FROM t",
            "SELECT a ||| b FROM t",
            "SELECT & a FROM t",
            "SELECT | a FROM t",
            "SELECT a ~ b FROM t",
            "SELECT ~",
            "SELECT a ESCAPE 'x' FROM t",
            "SELECT a = b ESCAPE 'x' FROM t",
            "SELECT a LIKE b ESCAPE 'x' ESCAPE 'y' FROM t",
            "SELECT count(*) FILTER (a) FROM t",
            "SELECT a FILTER (WHERE b) FROM t",
            "SELECT count(*) OVER (EXCLUDE TIES) FROM t",
            "SELECT count(*) OVER (ORDER BY a EXCLUDE TIES) FROM t",
            "SELECT 1 FROM t INDEXED i",
            "SELECT 1 FROM t WHERE a INDEXED BY i",
            "SELECT 1 FROM t NOT INDXED",
            "SELECT 1 FROM t VALUES (1)",
            "SELECT a FROM t WHERE a =< b",
            "SELECT @a",
            "SELECT a FROM t t2 AS x",
            "SELECT * FROM t ORDER BY a LIMIT 1 LIMIT 2",
            "SELECT * FROM (DELETE FROM t)",
            "SELECT a |, b FROM t",
        ],
    );
}

#[test]
fn a_mistake_near_a_construct_of_snowflake_is_a_syntax_error() {
    assert_syntax_errors(
        &snowflake::dialect(),
        &[
            "SELECT 1 MINUS",
            "SELECT 1 MINUS 2",
            "SELECT 1 MINUS ALL SELECT 2",
            "SELECT 1 UNION BY SELECT 2",
            "SELECT 1 UNION BY NAMES SELECT 2",
            "SELECT 1 EXCEPT BY NAME SELECT 2",
            "SELECT a FROM t GROUP NAME",
            "SELECT a FROM t BY NAME",
            "SELECT a FROM t ORDER a BY NAME",
            "MERGE INTO t USING u ON a WHEN MATCHED THEN UPDATE BY NAME",
            "MERGE INTO t USING u ON a WHEN MATCHED THEN DELETE ALL BY NAME",
            "UPDATE t ALL BY NAME",
            "INSERT (a) INTO t VALUES (1)",
            "INSERT INTO t ALL BY NAME SELECT 1",
            "SELECT INSERT a",
            "SELECT * FROM INSERT (a)",
            "SELECT a INSERT (b)",
            "SELECT INTERVAL '3' WEEKS",
            "SELECT INTERVAL '3' QUARTER",
            "SELECT INTERVAL 3 DAYS",
            "SELECT a DAYS b FROM t",
            "SELECT (INTERVAL '3' DAY) DAYS x",
            "SELECT MINUS 1",
            "SELECT * FROM t MINUS WHERE a",
            "SELECT a FROM t MINUS",
        ],
    );
}

#[test]
fn the_words_of_a_construct_are_still_names() {
    assert_accepted(
        &sqlite::dialect(),
        &[
            "SELECT rowid, strict FROM t",
            "SELECT a strict FROM t rowid",
            "SELECT rowid(a), begin, filter, exclude FROM strict",
            "CREATE TABLE strict (rowid STRICT, analyze INT)",
            "SELECT a FROM [t] WHERE [a]=[b]",
        ],
    );
    assert_accepted(
        &snowflake::dialect(),
        &[
            "SELECT name, days FROM t",
            "SELECT a name FROM t name",
            "SELECT name(a) FROM name",
            "CREATE TABLE name (name name)",
            "SELECT INTERVAL '3' DAY days",
        ],
    );
}

/// Nothing begins with words of its own here, or a mistake begins the same, so a warning cannot be
/// given (D93).
#[test]
fn what_cannot_be_listed_is_a_syntax_error() {
    assert_syntax_errors(
        &sqlite::dialect(),
        &[
            "SELECT @a",
            "SELECT a FROM t LIMIT 1, 2",
            "SELECT a FROM t WHERE a IN ()",
            "SELECT a FROM (t)",
            "SELECT a GLOB b ESCAPE 'x' FROM t",
        ],
    );
    assert_syntax_errors(
        &snowflake::dialect(),
        &[
            "SELECT a LIKE ANY ('x', 'y') FROM t",
            "SELECT INTERVAL '3' DAY(2)",
        ],
    );
}
