//! What Postgres has and the dialect does not read yet (D93): a warning, never a syntax error.

use super::*;

/// The constructs `source` is warned about, each with the source it covers; fails on any other
/// error.
fn warnings(source: &str) -> Vec<(String, &str)> {
    errors(source)
        .into_iter()
        .map(|(kind, span)| match kind {
            ParseErrorKind::NotSupportedYet { construct, dialect } => {
                assert_eq!(&*dialect, "postgres");
                (construct.begins().to_string(), &source[span])
            }
            other => panic!("{source}: {other:?}"),
        })
        .collect()
}

/// `source` has an error, and nothing in it is excused as not supported yet.
#[track_caller]
fn assert_syntax_error(source: &str) {
    let found = errors(source);
    assert!(!found.is_empty(), "{source}");
    let is_warning = |(kind, _): &(_, _)| matches!(kind, ParseErrorKind::NotSupportedYet { .. });
    assert!(!found.iter().any(is_warning), "{source}: {found:?}");
}

/// Whether `covered` is `construct`, whatever its case and spacing.
fn covers(construct: &str, covered: &str) -> bool {
    let compact = |text: &str| text.replace(char::is_whitespace, "").to_uppercase();
    compact(construct) == compact(covered)
}

/// One statement or more for each construct, and for each way it begins: one warning, which names it
/// and covers its words. `gram.y` has all of them.
#[rustfmt::skip]
const LISTED: &[(&str, &[&str])] = &[
    ("CREATE TABLE t (a int CONSTRAINT k NOT NULL, b int)", &["CONSTRAINT"]),
    ("CREATE TABLE t (a int NOT NULL CONSTRAINT k UNIQUE)", &["CONSTRAINT"]),
    ("INSERT INTO t (a) (SELECT 1) ON CONFLICT DO NOTHING", &["ON CONFLICT"]),
    ("ALTER TABLE t ADD a int, DROP CONSTRAINT c", &["DROP CONSTRAINT"]),
    ("ALTER TABLE t DROP CONSTRAINT IF EXISTS c", &["DROP CONSTRAINT"]),
    ("ALTER TABLE t ADD COLUMN a int, ADD COLUMN IF NOT EXISTS b int", &["ADD COLUMN IF NOT EXISTS"]),
    ("ALTER TABLE t ALTER a TYPE int, ALTER b DROP DEFAULT", &["DROP DEFAULT"]),
    ("ALTER TABLE IF EXISTS t ENABLE ROW LEVEL SECURITY", &["ENABLE ROW LEVEL SECURITY"]),
    ("CREATE TABLE t (a int, FOREIGN KEY (a) REFERENCES u (b) ON DELETE SET NULL ON UPDATE CASCADE)", &["ON DELETE"]),
    ("CREATE TABLE t (a int REFERENCES u ON UPDATE CASCADE)", &["ON UPDATE"]),
    ("CREATE TABLE t (a int REFERENCES u ON DELETE CASCADE NOT NULL, b int)", &["ON DELETE"]),
    ("CREATE TABLE t (a int NOT NULL GENERATED ALWAYS AS (b * 2) STORED)", &["GENERATED ALWAYS"]),
    ("SELECT a.b[1:2] FROM t", &["["]),
    ("SELECT (a)[1], b FROM t", &["["]),
    ("SELECT f(a)[1]", &["["]),
    ("SELECT ARRAY[1][1]", &["["]),
    ("SELECT 'a' @> 'b'", &["@>"]),
    ("SELECT f(a) ILIKE 'x'", &["ILIKE"]),
    ("SELECT 1 FROM t WHERE a = 1 AND b ~ 'x'", &["~"]),
    ("SELECT 1 FROM t WHERE a !~ 'x' OR b", &["!~"]),
    ("SELECT 1 FROM t ORDER BY a COLLATE \"C\" DESC", &["COLLATE"]),
    ("SELECT 1 FROM t WHERE (a AT TIME ZONE 'x') > b", &["AT TIME ZONE"]),
    ("SELECT now() AT TIME ZONE 'x'", &["AT TIME ZONE"]),
    ("SELECT f(a, b => 1)", &["=>"]),
    ("SELECT f(DISTINCT a ORDER BY b)", &["ORDER BY"]),
    ("SELECT DISTINCT ON (a, b) * FROM t", &["DISTINCT ON"]),
    ("SELECT sum(a) FILTER (WHERE b) OVER (PARTITION BY c) FROM t", &["FILTER ( WHERE"]),
    ("SELECT 1 FROM t LEFT JOIN LATERAL (SELECT 1) u ON true", &["LATERAL"]),
    ("SELECT 1 FROM t CROSS JOIN LATERAL f(a) u", &["LATERAL"]),
    ("WITH a AS (SELECT 1), b AS (DELETE FROM t RETURNING x) SELECT 1", &["AS ( DELETE FROM"]),
    ("WITH a AS NOT MATERIALIZED (INSERT INTO t SELECT 1) SELECT 1", &["MATERIALIZED ( INSERT INTO"]),
    ("WITH RECURSIVE a AS (SELECT 1) UPDATE t SET a = 1", &["UPDATE"]),
    ("INSERT INTO t SELECT a FROM u ON CONFLICT (a) DO UPDATE SET b = 1", &["ON CONFLICT"]),
    ("INSERT INTO t DEFAULT VALUES ON CONFLICT DO NOTHING RETURNING a", &["DEFAULT VALUES ON CONFLICT"]),
    ("UPDATE t AS x SET a = 1 FROM a, b LEFT JOIN c ON d WHERE e", &["LEFT JOIN"]),
    ("UPDATE t SET a = 1 FROM a x JOIN b y ON c", &["JOIN"]),
    ("DELETE FROM t USING a INNER JOIN b ON c WHERE d", &["INNER JOIN"]),
    ("UPDATE t SET a = 1 RETURNING a AS b, c", &["AS"]),
    ("UPDATE t SET a = 1 RETURNING *", &["*"]),
    ("INSERT INTO t VALUES (1) RETURNING a, b AS c", &["AS"]),
    ("UPDATE t SET a = 1 RETURNING t.*", &[". *"]),
    ("SELECT (f(a)).*, b FROM t", &[". *"]),
    ("CREATE TABLE t (a timestamp WITHOUT TIME ZONE NOT NULL)", &["WITHOUT TIME ZONE"]),
    ("CREATE TABLE t (a timestamp(3) WITHOUT TIME ZONE)", &["WITHOUT TIME ZONE"]),
    ("CREATE TABLE t (a varchar(3) COLLATE \"C\" NOT NULL)", &["COLLATE"]),
    ("SELECT a FROM t WHERE b > TIMESTAMPTZ 'x'", &["TIMESTAMPTZ"]),
    ("SELECT a & 1 = 1", &["&"]),
    ("SELECT a #>> 'x'", &["#>>"]),
    ("SELECT a - -b @> c", &["@>"]),
    ("SELECT -a ^ 2", &["^"]),
    ("SELECT a FROM (WITH x AS (SELECT 1) DELETE FROM t) y", &["DELETE FROM"]),
    ("EXPLAIN DELETE FROM t RETURNING *", &["*"]),
    ("ALTER TABLE ONLY public.t ADD COLUMN a int", &["ALTER TABLE ONLY"]),
    ("ALTER TABLE IF EXISTS ONLY public.t ADD COLUMN a int", &["ALTER TABLE IF EXISTS ONLY"]),
    ("ALTER TABLE t ADD IF NOT EXISTS a int", &["ADD IF NOT EXISTS"]),
    ("ALTER TABLE t VALIDATE CONSTRAINT c", &["VALIDATE CONSTRAINT"]),
    ("ALTER TABLE t OWNER TO u", &["OWNER TO"]),
    ("ALTER TABLE t ATTACH PARTITION u FOR VALUES IN (1)", &["ATTACH PARTITION"]),
    ("ALTER TABLE t DETACH PARTITION u CONCURRENTLY", &["DETACH PARTITION"]),
    ("ALTER TABLE t DISABLE ROW LEVEL SECURITY", &["DISABLE ROW LEVEL SECURITY"]),
    ("ALTER TABLE t FORCE ROW LEVEL SECURITY", &["FORCE ROW LEVEL SECURITY"]),
    ("ALTER TABLE t NO FORCE ROW LEVEL SECURITY", &["NO FORCE ROW LEVEL SECURITY"]),
    ("ALTER TABLE t ALTER a SET NOT NULL, ALTER b DROP NOT NULL", &["SET NOT NULL"]),
    ("ALTER TABLE t ALTER COLUMN a DROP NOT NULL", &["DROP NOT NULL"]),
    ("ALTER TABLE t ALTER a SET DEFAULT now()", &["SET DEFAULT"]),
    ("ALTER TABLE t ADD CONSTRAINT c CHECK (a > 0) NOT VALID", &["NOT VALID"]),
    ("ALTER TABLE t ADD CONSTRAINT c FOREIGN KEY (a) REFERENCES u NOT VALID", &["NOT VALID"]),
    ("CREATE TABLE t (a int, CONSTRAINT c UNIQUE (a) INCLUDE (b))", &["INCLUDE ("]),
    ("CREATE TABLE t (a int, PRIMARY KEY (a) INCLUDE (b))", &["INCLUDE ("]),
    ("CREATE TABLE t (a int GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY)", &["GENERATED BY DEFAULT"]),
    ("CREATE TABLE t (a int, b int) PARTITION BY RANGE (a, b)", &["PARTITION BY"]),
    ("CREATE TEMP TABLE t (a int) ON COMMIT DELETE ROWS", &["ON COMMIT"]),
    ("CREATE TEMP TABLE t ON COMMIT DROP AS SELECT 1", &["ON COMMIT"]),
    ("WITH a AS (SELECT 1) INSERT INTO t SELECT 1", &["INSERT INTO"]),
    ("WITH a AS (SELECT 1) DELETE FROM t WHERE b", &["DELETE FROM"]),
    ("WITH a AS (SELECT 1) MERGE INTO t USING a ON b WHEN MATCHED THEN DELETE", &["MERGE INTO"]),
    ("WITH a AS (INSERT INTO t VALUES (1) RETURNING b) SELECT * FROM a", &["AS ( INSERT INTO"]),
    ("WITH a AS (UPDATE t SET b = 1 RETURNING b) SELECT * FROM a", &["AS ( UPDATE"]),
    ("WITH a AS (MERGE INTO t USING u ON b WHEN MATCHED THEN DELETE) SELECT 1", &["AS ( MERGE INTO"]),
    ("WITH a AS MATERIALIZED (UPDATE t SET b = 1) SELECT 1", &["MATERIALIZED ( UPDATE"]),
    ("WITH a AS NOT MATERIALIZED (DELETE FROM t) SELECT 1", &["MATERIALIZED ( DELETE FROM"]),
    ("WITH a AS MATERIALIZED (MERGE INTO t USING u ON b WHEN MATCHED THEN DELETE) SELECT 1", &["MATERIALIZED ( MERGE INTO"]),
    ("UPDATE t SET a = 1 FROM b CROSS JOIN c", &["CROSS JOIN"]),
    ("UPDATE t SET a = 1 FROM b INNER JOIN c ON d", &["INNER JOIN"]),
    ("UPDATE t SET a = 1 FROM b NATURAL JOIN c", &["NATURAL JOIN"]),
    ("UPDATE t SET a = 1 FROM b LEFT OUTER JOIN c ON d", &["LEFT OUTER JOIN"]),
    ("UPDATE t SET a = 1 FROM b RIGHT JOIN c ON d", &["RIGHT JOIN"]),
    ("UPDATE t SET a = 1 FROM b RIGHT OUTER JOIN c ON d", &["RIGHT OUTER JOIN"]),
    ("UPDATE t SET a = 1 FROM b FULL JOIN c ON d", &["FULL JOIN"]),
    ("UPDATE t SET a = 1 FROM b FULL OUTER JOIN c ON d", &["FULL OUTER JOIN"]),
    ("DELETE FROM t USING b JOIN c ON d", &["JOIN"]),
    ("DELETE FROM t USING b CROSS JOIN c", &["CROSS JOIN"]),
    ("DELETE FROM t USING b NATURAL JOIN c", &["NATURAL JOIN"]),
    ("DELETE FROM t USING b LEFT JOIN c ON d", &["LEFT JOIN"]),
    ("DELETE FROM t USING b LEFT OUTER JOIN c ON d", &["LEFT OUTER JOIN"]),
    ("DELETE FROM t USING b RIGHT JOIN c ON d", &["RIGHT JOIN"]),
    ("DELETE FROM t USING b RIGHT OUTER JOIN c ON d", &["RIGHT OUTER JOIN"]),
    ("DELETE FROM t USING b FULL JOIN c ON d", &["FULL JOIN"]),
    ("DELETE FROM t USING b FULL OUTER JOIN c ON d", &["FULL OUTER JOIN"]),
    ("INSERT INTO s.t AS x (a) VALUES (1)", &["AS"]),
    ("SELECT a <@ b, c FROM t", &["<@"]),
    ("SELECT 1 FROM t WHERE a ~* 'x'", &["~*"]),
    ("SELECT 1 FROM t WHERE a !~* 'x'", &["!~*"]),
    ("SELECT a ->> 'x' FROM t", &["->>"]),
    ("SELECT a -> 'x' ->> 'y' FROM t", &["->>"]),
    ("SELECT 1 FROM t WHERE a NOT ILIKE 'x' AND b", &["NOT ILIKE"]),
];

/// What the message calls each construct whose first words are read elsewhere.
#[rustfmt::skip]
const NAMED: &[(&str, &str)] = &[
    ("WITH c AS (SELECT 1) INSERT INTO t SELECT 1", "`INSERT INTO` after `WITH`"),
    ("WITH c AS (SELECT 1) UPDATE t SET a = 1", "`UPDATE` after `WITH`"),
    ("WITH c AS (SELECT 1) DELETE FROM t", "`DELETE FROM` after `WITH`"),
    ("WITH c AS (SELECT 1) MERGE INTO t USING c ON a WHEN MATCHED THEN DELETE", "`MERGE INTO` after `WITH`"),
    ("WITH c AS (INSERT INTO t SELECT 1) SELECT 1", "`INSERT INTO` in a `WITH`"),
    ("WITH c AS (UPDATE t SET a = 1) SELECT 1", "`UPDATE` in a `WITH`"),
    ("WITH c AS (DELETE FROM t) SELECT 1", "`DELETE FROM` in a `WITH`"),
    ("WITH c AS (MERGE INTO t USING u ON a WHEN MATCHED THEN DELETE) SELECT 1", "`MERGE INTO` in a `WITH`"),
    ("WITH c AS MATERIALIZED (INSERT INTO t SELECT 1) SELECT 1", "`INSERT INTO` in a `WITH`"),
    ("WITH c AS MATERIALIZED (UPDATE t SET a = 1) SELECT 1", "`UPDATE` in a `WITH`"),
    ("WITH c AS MATERIALIZED (DELETE FROM t) SELECT 1", "`DELETE FROM` in a `WITH`"),
    ("WITH c AS MATERIALIZED (MERGE INTO t USING u ON a WHEN MATCHED THEN DELETE) SELECT 1", "`MERGE INTO` in a `WITH`"),
    ("INSERT INTO t AS u VALUES (1)", "`AS` after the table of an `INSERT`"),
    ("INSERT INTO t DEFAULT VALUES ON CONFLICT DO NOTHING", "`ON CONFLICT`"),
    ("DELETE FROM t RETURNING a AS b", "`AS` in a `RETURNING`"),
    ("DELETE FROM t RETURNING *", "`*` in a `RETURNING`"),
    ("DELETE FROM t RETURNING t.*", "`.*` in a `RETURNING`"),
    ("SELECT (a).*", "`.*` after brackets"),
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
    ("DELETE FROM t USING u JOIN v ON a = b", "`JOIN` in a `DELETE`"),
    ("DELETE FROM t USING u INNER JOIN v ON a = b", "`INNER JOIN` in a `DELETE`"),
    ("DELETE FROM t USING u CROSS JOIN v", "`CROSS JOIN` in a `DELETE`"),
    ("DELETE FROM t USING u NATURAL JOIN v", "`NATURAL JOIN` in a `DELETE`"),
    ("DELETE FROM t USING u LEFT JOIN v ON a = b", "`LEFT JOIN` in a `DELETE`"),
    ("DELETE FROM t USING u LEFT OUTER JOIN v ON a = b", "`LEFT OUTER JOIN` in a `DELETE`"),
    ("DELETE FROM t USING u RIGHT JOIN v ON a = b", "`RIGHT JOIN` in a `DELETE`"),
    ("DELETE FROM t USING u RIGHT OUTER JOIN v ON a = b", "`RIGHT OUTER JOIN` in a `DELETE`"),
    ("DELETE FROM t USING u FULL JOIN v ON a = b", "`FULL JOIN` in a `DELETE`"),
    ("DELETE FROM t USING u FULL OUTER JOIN v ON a = b", "`FULL OUTER JOIN` in a `DELETE`"),
    ("SELECT f(a ORDER BY b)", "`ORDER BY` in the arguments of a function"),
    ("SELECT a[1]", "`[` after an expression"),
    ("SELECT a COLLATE \"C\"", "`COLLATE` in an expression"),
    ("CREATE TABLE t (a text COLLATE \"C\")", "`COLLATE` on a column"),
    ("CREATE TABLE t (a int CONSTRAINT k NOT NULL)", "`CONSTRAINT` on a column"),
    ("CREATE TABLE t (a int) PARTITION BY RANGE (a)", "`PARTITION BY` on a table"),
    ("CREATE TABLE t (a int, UNIQUE (a) INCLUDE (b))", "`INCLUDE` on a constraint"),
    ("CREATE TABLE t (a int, PRIMARY KEY (a) INCLUDE (b))", "`INCLUDE` on a constraint"),
    ("SELECT count(*) FILTER (WHERE a)", "`FILTER`"),
    ("SELECT TIMESTAMPTZ 'x'", "`TIMESTAMPTZ` before a string"),
];

#[test]
fn a_message_says_where_a_construct_is_not_supported() {
    for (source, name) in NAMED {
        let parsed = parse(source, &postgres::dialect());
        let messages: Vec<_> = parsed.errors().iter().map(ToString::to_string).collect();
        let expected = format!("{name} is not supported yet in the `postgres` dialect");
        assert_eq!(messages, [expected], "{source}");
    }
    for spec in postgres::dialect().syntax().unsupported() {
        if let Some(name) = spec.construct.name() {
            assert!(NAMED.iter().any(|(_, tested)| *tested == name), "{name}");
        }
    }
}

#[test]
fn each_construct_is_named_where_it_begins() {
    for (source, constructs) in LISTED {
        let found = warnings(source);
        let names: Vec<_> = found.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, *constructs, "{source}");
        for (name, covered) in &found {
            assert!(covers(name, covered), "{source}: {name} covers {covered}");
        }
    }
}

/// The likeliest mistakes near the constructs, and forms Postgres lacks: none is excused by an
/// entry.
const MISTAKES: &[&str] = &[
    // A join belongs to the tables, not to what follows them.
    "UPDATE t SET a = 1 FROM u WHERE x JOIN v ON y",
    "UPDATE t SET a = 1 FROM u WHERE x LEFT JOIN v ON y",
    "UPDATE t SET a = 1 FROM u RETURNING a JOIN v ON y",
    "UPDATE t SET a = 1 FROM u WHERE x IN (SELECT 1 FROM w) JOIN v ON y",
    "DELETE FROM t USING u WHERE x LEFT JOIN v ON y",
    "DELETE FROM t USING u RETURNING a JOIN v ON y",
    "INSERT INTO t VALUES (1) RETURNING a ON CONFLICT DO NOTHING",
    "INSERT INTO t SELECT 1 RETURNING a ON CONFLICT DO NOTHING",
    "INSERT INTO t DEFAULT VALUES RETURNING a ON CONFLICT DO NOTHING",
    "CREATE VIEW v ON COMMIT DROP AS SELECT 1",
    "ALTER TABLE t ONLY ADD COLUMN a int",
    "ALTER TABLE ONLYY t ADD COLUMN a int",
    "ALTER TABLE t ADD ONLY",
    "CREATE TABLE t (a int NOT NULL ON DELETE CASCADE)",
    "CREATE TABLE t (a int REFERENCES u (b) NOT NULL ON DELETE CASCADE)",
    "CREATE TABLE t (a int ON DELETE CASCADE)",
    "CREATE TABLE t (a int REFERENCES u ON DELET CASCADE)",
    "SELECT * FROM (INSERT INTO t VALUES (1) RETURNING a) x",
    "SELECT * FROM (DELETE FROM t RETURNING a) x",
    "SELECT (UPDATE t SET a = 1)",
    "WITH c AS (SELECT 1) INSERT t VALUES (1)",
    "WITH c AS (SELECT 1) DELETE t",
    "WITH c AS DELETE FROM t SELECT 1",
    "WITH c AS (INSERT t VALUES (1)) SELECT 1",
    "UPDATE t SET a = 1 ON CONFLICT DO NOTHING",
    "INSERT INTO t VALUES (1) ON CONFLCT DO NOTHING",
    "INSERT INTO t ON CONFLICT DO NOTHING",
    "ALTER TABLE t RENAME a DROP DEFAULT",
    "ALTER TABLE t RENAME COLUMN a SET NOT NULL",
    "ALTER TABLE t DROP NOT NULL",
    "ALTER TABLE t SET NOT NULL",
    "ALTER TABLE t ALTER a SET NULL",
    "ALTER TABLE t DROP COLUMN IF NOT EXISTS a",
    "ALTER TABLE t ADD COLUMN IF EXISTS a int",
    "ALTER TABLE t ADD CONSTRAINT IF NOT EXISTS c CHECK (a)",
    "ALTER TABLE t DROP CONSTRAIN c",
    "ALTER TABLE t ADD DROP CONSTRAINT c",
    "ALTER TABLE t OWNER u",
    "ALTER TABLE t ENABLE ROW SECURITY",
    "ALTER TABLE t ENABLE ROW LEVEL SECURTY",
    "ALTER TABLE t ATTACH u",
    "SELECT DISTINCT a, ON (b) c",
    "SELECT ON (a) b",
    "SELECT DISTINCT a ON (b) FROM t",
    "SELECT count(*) FILTER (a > 1) FROM t",
    "SELECT a FILTER (WHERE b) FROM t",
    "SELECT count(*) OVER () FILTER (WHERE a) FROM t",
    "SELECT 1 FROM t LATERAL (SELECT 1) u",
    "SELECT LATERAL (SELECT 1)",
    "SELECT a FROM t WHERE a && b",
    "SELECT a FROM t WHERE a ~~ b",
    "SELECT a FROM t WHERE a => 1",
    "SELECT a FROM t WHERE a =< 1",
    "SELECT a FROM t WHERE a !== 1",
    "SELECT a FROM t WHERE @> b",
    "SELECT a FROM t WHERE [1]",
    "SELECT a] FROM t",
    "SELECT a FROM t WHERE COLLATE \"C\"",
    "SELECT a FROM t COLLATE \"C\"",
    "SELECT (a ORDER BY b) FROM t",
    "SELECT f(a) ORDER b",
    "SELECT a FROM t WHERE a ILKE 'x'",
    "SELECT a FROM t WHERE ILIKE 'x'",
    "SELECT a FROM t WHERE a NOT 'x'",
    "SELECT a FROM t WHERE a AT TIME 'UTC'",
    "UPDATE t JOIN u ON a = b SET a = 1",
    "UPDATE t SET a = 1 JOIN u ON a = b",
    "DELETE FROM t JOIN u ON a = b",
    "SELECT * FROM a JOIN WHERE b",
    "SELECT * FROM a LEFT b",
    "INSERT INTO t AS SELECT 1",
    "DELETE FROM t RETURNING a AS",
    "DELETE FROM t RETURNING AS b",
    "DELETE FROM t RETURNING",
    "DELETE FROM t RETURNING a *",
    "SELECT a.b.* c.* FROM t",
    "SELECT (a). FROM t",
    "SELECT a::int WITHOUT TIME",
    "SELECT a WITHOUT TIME ZONE",
    "SELECT timestamptz, a FROM t WHERE",
    "SELECT a FROM t PARTITION BY a",
    "CREATE TABLE t (a int) PARTITION RANGE (a)",
    "CREATE TABLE t (a int GENERATED IDENTITY)",
    "CREATE TABLE t (GENERATED ALWAYS AS IDENTITY)",
    "CREATE TABLE t (a int NOT VALID)",
    "ALTER TABLE t ADD CONSTRAINT c NOT VALID",
    "CREATE TABLE t (a int) ON COMIT DROP",
    "CREATE TABLE t (a int INCLUDE (b))",
    "CREATE TABLE t (a int NOT NULL INCLUDE (b))",
    "SELECT a FROM t OWNER TO u",
    "SELECT a <@ , b",
    "SELECT a FROM t t2 LATERAL",
];

#[test]
fn a_mistake_near_a_construct_is_a_syntax_error() {
    for source in MISTAKES {
        assert_syntax_error(source);
    }
}

/// The words of a construct are names where it does not stand.
#[test]
fn the_words_of_a_construct_are_still_names() {
    for source in [
        "SELECT a ilike FROM t",
        "SELECT a collate FROM t",
        "SELECT filter, include, owner FROM t",
        "SELECT timestamptz FROM t timestamptz",
        "SELECT a AS lateral, b AS validate FROM t",
        "SELECT a::timestamptz, b::pg_catalog.timestamptz FROM t",
    ] {
        assert_eq!(errors(source), [], "{source}");
    }
}

/// Nothing begins with words of its own here, so a warning cannot be given (D93).
#[test]
fn what_cannot_be_listed_is_a_syntax_error() {
    for source in [
        "SELECT a FROM f(1)",
        "SELECT a FROM t OFFSET 1 LIMIT 2",
        "SELECT a FROM t AS x (b)",
        "SELECT f(t.*) FROM t",
    ] {
        assert_syntax_error(source);
    }
}

#[test]
fn each_locking_clause_is_not_supported_yet() {
    for clause in [
        "FOR UPDATE",
        "FOR NO KEY UPDATE",
        "FOR SHARE",
        "FOR KEY SHARE",
    ] {
        for source in [
            format!("SELECT a FROM t {clause}"),
            format!("SELECT a FROM t WHERE a = 1 ORDER BY a LIMIT 1 {clause} OF t NOWAIT"),
            format!("SELECT * FROM (SELECT a FROM t {clause}) x WHERE a"),
            format!("SELECT (SELECT a FROM t {clause}), b FROM t"),
            format!("INSERT INTO u SELECT a FROM t {clause}"),
            format!("CREATE TABLE u AS SELECT a FROM t {clause} SKIP LOCKED"),
        ] {
            assert_eq!(warnings(&source), [(clause.to_owned(), clause)], "{source}");
        }
    }
}

#[test]
fn the_statement_after_it_is_read() {
    let source = "SELECT a FROM t FOR UPDATE; SELECT 1";
    assert_eq!(warnings(source).len(), 1);
    let parsed = parse(source, &postgres::dialect());
    let last = parsed.syntax().last_child().expect("a statement");
    assert_eq!(last.text(), "SELECT 1");
}

#[test]
fn another_word_after_for_is_a_syntax_error() {
    for source in [
        "SELECT a FROM t FOR",
        "SELECT a FROM t FOR KEY UPDATE",
        "SELECT a FROM t FOR NO UPDATE",
        "SELECT a FROM t FORM UPDATE",
        "SELECT a FROM t WHERE FOR UPDATE",
        "FOR UPDATE",
    ] {
        assert_syntax_error(source);
    }
}
