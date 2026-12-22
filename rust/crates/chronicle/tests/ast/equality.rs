//! Written equality (D24) of statements: what is written counts, how it is laid out does not.

use super::*;

fn lowered(sql: &str) -> Vec<Statement> {
    let parsed = parse(sql, &ansi::dialect());
    assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
    lower(&parsed, ansi::dialect().name_rules(), FileId(0))
}

#[test]
fn create_table_statements_that_say_different_things_differ() {
    let pairs = [
        ("CREATE TABLE t (a int)", "CREATE TABLE t (a int NOT NULL)"),
        ("CREATE TABLE t (a int)", "CREATE TABLE t (a int NULL)"),
        (
            "CREATE TABLE t (a int)",
            "CREATE TABLE t (a int PRIMARY KEY)",
        ),
        ("CREATE TABLE t (a int)", "CREATE TABLE t (a int UNIQUE)"),
        ("CREATE TABLE t (a)", "CREATE TABLE t (a int)"),
        (
            "CREATE TABLE t (a int, b int, PRIMARY KEY (a))",
            "CREATE TABLE t (a int, b int, UNIQUE (b))",
        ),
        (
            "CREATE TABLE t (a int, UNIQUE (a))",
            "CREATE TABLE t (a int, CONSTRAINT c UNIQUE (a))",
        ),
        (
            "CREATE TABLE t (a int DEFAULT 1)",
            "CREATE TABLE t (a int CHECK (1))",
        ),
        (
            "CREATE TABLE t (a int REFERENCES u (x))",
            "CREATE TABLE t (a int REFERENCES u (y))",
        ),
        (
            "CREATE TABLE t (a int, FOREIGN KEY (a) REFERENCES u (x))",
            "CREATE TABLE t (a int, FOREIGN KEY (b) REFERENCES u (x))",
        ),
        (
            "CREATE TABLE t (a int)",
            "CREATE TABLE IF NOT EXISTS t (a int)",
        ),
        ("CREATE TABLE t (a int)", "CREATE TEMPORARY TABLE t (a int)"),
        (
            "CREATE TABLE t (a int)",
            "CREATE OR REPLACE TABLE t (a int)",
        ),
    ];
    let equal: Vec<_> = pairs
        .into_iter()
        .filter(|(one, other)| lowered(one) == lowered(other))
        .collect();
    assert!(
        equal.is_empty(),
        "equal, but written differently: {equal:#?}"
    );
}

#[test]
fn two_spellings_of_one_type_make_equal_columns() {
    for (one, other) in [
        (
            "CREATE TABLE t (a numeric(10,2))",
            "CREATE TABLE t (a NUMERIC(10, 2))",
        ),
        (
            "CREATE TABLE t (a double  precision)",
            "CREATE TABLE t (a DOUBLE /* c */ PRECISION)",
        ),
    ] {
        assert_eq!(lowered(one), lowered(other), "{one} / {other}");
    }
}
