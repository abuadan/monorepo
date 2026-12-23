//! `COPY` and `EXPLAIN`, which hold a query or another statement.

use super::*;

#[test]
fn copy_moves_a_table_or_a_query() {
    all_are(
        "Copy",
        &[
            "COPY s.t (a, b) FROM stdin",
            "COPY t TO STDOUT WITH (FORMAT csv, HEADER, DELIMITER ',', FORCE_QUOTE (a, b), FORCE_NULL *)",
            "COPY t FROM '/a' WITH CSV HEADER DELIMITER AS ',' NULL 'x' QUOTE '\"' ESCAPE '\\' ENCODING 'UTF8'",
            "COPY t FROM PROGRAM 'cat' (FORMAT binary) WHERE a > 1",
            "COPY t TO '/a' CSV FORCE QUOTE a, b",
            "COPY t FROM '/a' CSV FORCE NOT NULL a FORCE NULL b",
            "COPY (SELECT a FROM t) TO STDOUT",
            "COPY (TABLE t) TO '/a'",
            "COPY (INSERT INTO t VALUES (1) RETURNING a) TO STDOUT",
            "COPY (UPDATE t SET a = 1 RETURNING a) TO STDOUT",
            "COPY (DELETE FROM t RETURNING a) TO STDOUT",
        ],
    );
    assert_eq!(
        parts("COPY s.t (a) FROM stdin"),
        ["Path \"s.t\"", "NameRef \"a\""]
    );
    assert_eq!(parts("COPY (SELECT 1) TO STDOUT"), ["Query \"SELECT 1\""]);
}

#[test]
fn a_broken_copy_says_what_it_needed() {
    fails("COPY t", one_of(&["FROM", "TO"]), "");
    fails("COPY (SELECT 1) FROM stdin", word("TO"), "FROM");
    fails(
        "COPY t FROM x",
        named("a file name, `PROGRAM` or `STDIN`"),
        "x",
    );
    fails(
        "COPY t TO x",
        named("a file name, `PROGRAM` or `STDOUT`"),
        "x",
    );
    fails("COPY t FROM PROGRAM x", Expectation::Literal, "x");
    fails(
        "COPY (1) TO STDOUT",
        one_of(&["SELECT", "VALUES", "TABLE"]),
        "1",
    );
}

#[test]
fn explain_holds_a_query_or_a_statement_that_changes_rows() {
    for (source, inner) in [
        ("EXPLAIN SELECT 1", "Query \"SELECT 1\""),
        ("EXPLAIN ANALYZE VERBOSE TABLE t", "Query \"TABLE t\""),
        (
            "EXPLAIN (ANALYZE, BUFFERS false, FORMAT json) WITH c AS (SELECT 1) SELECT * FROM c",
            "Query \"WITH c AS (SELECT 1) SELECT * FROM c\"",
        ),
        ("EXPLAIN (SELECT 1)", "Query \"(SELECT 1)\""),
        ("EXPLAIN ((SELECT 1))", "Query \"((SELECT 1))\""),
        (
            "EXPLAIN INSERT INTO t VALUES (1)",
            "InsertStatement \"INSERT INTO t VALUES (1)\"",
        ),
        (
            "EXPLAIN UPDATE t SET a = 1",
            "UpdateStatement \"UPDATE t SET a = 1\"",
        ),
        (
            "EXPLAIN VERBOSE DELETE FROM t",
            "DeleteStatement \"DELETE FROM t\"",
        ),
        (
            "EXPLAIN MERGE INTO t USING s ON a WHEN MATCHED THEN DELETE",
            "MergeStatement \"MERGE INTO t USING s ON a WHEN MATCHED THEN DELETE\"",
        ),
        (
            "EXPLAIN CREATE TEMP TABLE t AS SELECT 1",
            "CreateStatement \"CREATE TEMP TABLE t AS SELECT 1\"",
        ),
    ] {
        all_are("Explain", &[source]);
        assert_eq!(parts(source), [inner]);
    }
}

/// `EXPLAIN` is no statement `EXPLAIN` takes, so it never nests.
#[test]
fn a_broken_explain_says_what_it_needed() {
    let statement = || {
        one_of(&[
            "SELECT", "WITH", "VALUES", "TABLE", "INSERT", "UPDATE", "DELETE", "MERGE", "CREATE",
        ])
    };
    fails("EXPLAIN", statement(), "");
    fails("EXPLAIN explain SELECT 1", statement(), "explain");
    fails("EXPLAIN ANALYZE explain SELECT 1", statement(), "explain");
    fails("EXPLAIN DROP TABLE t", statement(), "DROP");
    fails("EXPLAIN CREATE VIEW v AS SELECT 1", word("TABLE"), "VIEW");
    fails("EXPLAIN UPDATE t", word("SET"), "");
}

/// The value of an option names nothing: a bare word is a keyword, and only a quoted one a name.
#[test]
fn the_word_an_option_has_is_a_keyword() {
    assert_eq!(
        keywords("COPY t TO STDOUT (FORMAT csv, HEADER false, DELIMITER ',')"),
        "COPY TO STDOUT FORMAT csv HEADER false DELIMITER"
    );
    assert_eq!(
        keywords("COPY t TO STDOUT (FORMAT \"csv\")"),
        "COPY TO STDOUT FORMAT"
    );
    assert_eq!(
        keywords("EXPLAIN (FORMAT json) SELECT 1"),
        "EXPLAIN FORMAT json"
    );
}

#[test]
fn a_list_of_columns_that_is_not_closed_says_so() {
    for source in [
        "CREATE INDEX i ON t (a) INCLUDE (b",
        "GRANT SELECT (a",
        "ANALYZE t (a",
        "COPY t (a",
        "COPY t TO STDOUT (FORCE_QUOTE (a",
    ] {
        let found = errors(source);
        let unclosed = ParseErrorKind::UnclosedDelimiter {
            delimiter: Delimiter::Parenthesis,
        };
        assert_eq!(found[0], (unclosed, source.len()..source.len()), "{source}");
    }
}
