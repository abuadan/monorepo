//! `VALUES` and `TABLE t`, which stand wherever a `SELECT` does.

use super::*;

/// The nodes of the dialect's own kind `kind` in `source`, as text.
fn nodes(source: &str, kind: &str) -> Vec<String> {
    let parsed = clean(source);
    let nodes = parsed.syntax().descendants();
    nodes
        .filter(|node| parsed.kind_name(node.kind()) == kind)
        .map(|node| node.text().to_string())
        .collect()
}

#[test]
fn values_and_table_are_queries_by_themselves() {
    for (source, kind) in [
        ("VALUES (1), (2, 'a')", "Values"),
        ("TABLE t", "Table"),
        ("TABLE ONLY s.t", "Table"),
        ("TABLE t *", "Table"),
    ] {
        all_are("Query", &[source]);
        assert_eq!(parts(source), [format!("{kind} {source:?}")]);
    }
    assert_eq!(
        parts("VALUES (1) ORDER BY 1 LIMIT 1"),
        [
            "Values \"VALUES (1)\"",
            "OrderByClause \"ORDER BY 1\"",
            "LimitClause \"LIMIT 1\"",
        ]
    );
    assert_eq!(
        statements("TABLE t; VALUES (1); SELECT 1"),
        ["Query", "Query", "Query"]
    );
}

#[test]
fn values_and_table_stand_in_from_and_in_expressions() {
    for (source, kind, text) in [
        (
            "SELECT * FROM (VALUES (1), (2)) x",
            "Values",
            "VALUES (1), (2)",
        ),
        ("SELECT * FROM (VALUES (1)) AS x", "Values", "VALUES (1)"),
        ("SELECT * FROM (TABLE t) x", "Table", "TABLE t"),
        (
            "SELECT * FROM t WHERE a IN (VALUES (1), (2))",
            "Values",
            "VALUES (1), (2)",
        ),
        ("SELECT (TABLE t)", "Table", "TABLE t"),
        ("SELECT EXISTS (TABLE t)", "Table", "TABLE t"),
        (
            "WITH c AS (VALUES (1)) SELECT * FROM c",
            "Values",
            "VALUES (1)",
        ),
        ("CREATE VIEW v AS TABLE t", "Table", "TABLE t"),
        ("INSERT INTO u TABLE t", "Table", "TABLE t"),
        ("INSERT INTO u (VALUES (1))", "Values", "VALUES (1)"),
    ] {
        assert_eq!(nodes(source, kind), [text], "{source}");
    }
}

#[test]
fn values_and_table_stand_on_either_side_of_a_set_operator() {
    for (source, kind, text) in [
        ("VALUES (1) UNION SELECT 2", "Values", "VALUES (1)"),
        ("SELECT 1 UNION ALL VALUES (2)", "Values", "VALUES (2)"),
        ("TABLE t EXCEPT SELECT 1", "Table", "TABLE t"),
        ("SELECT 1 INTERSECT TABLE t", "Table", "TABLE t"),
        ("VALUES (1) UNION TABLE t", "Values", "VALUES (1)"),
    ] {
        assert_eq!(nodes(source, kind), [text], "{source}");
        let operation = clean(source).syntax().first_child().unwrap().first_child();
        assert_eq!(
            operation.unwrap().kind(),
            SyntaxKind::SetOperation,
            "{source}"
        );
    }
}

/// The `VALUES` of an `INSERT` belongs to the statement, as it does in ANSI: `DEFAULT` is a value
/// there, and nothing in a query's `VALUES`, since Postgres reserves the word.
#[test]
fn insert_values_is_no_query() {
    assert_eq!(
        parts("INSERT INTO t (a) VALUES (1, DEFAULT)"),
        [
            "Path \"t\"",
            "NameRef \"a\"",
            "ValuesClause \"VALUES (1, DEFAULT)\"",
        ]
    );
    let insert = "INSERT INTO t (a) VALUES (1, DEFAULT)";
    assert_eq!(nodes(insert, "ColumnRef"), [""; 0], "{insert}");
    fails("VALUES (DEFAULT)", Expectation::Expression, "DEFAULT");
}

#[test]
fn a_broken_values_or_table_says_what_it_needed() {
    fails("VALUES", symbol(Symbol::LParen), "");
    fails("VALUES 1", symbol(Symbol::LParen), "1");
    fails("VALUES (1),", symbol(Symbol::LParen), "");
    fails("VALUES ()", Expectation::Expression, ")");
    fails("TABLE", Expectation::Name(NamePosition::Table), "");
    fails("TABLE 1", Expectation::Name(NamePosition::Table), "1");
    fails(
        "SELECT 1 UNION 2",
        one_of(&["SELECT", "VALUES", "TABLE"]),
        "2",
    );
}

/// Postgres reserves `TABLE`, and `ansi` does not: a name must be quoted.
#[test]
fn table_is_no_name_here() {
    let reserved = ParseErrorKind::ReservedWordAsName {
        word: "TABLE".into(),
        quote: Some(IdentifierQuote::DoubleQuote),
    };
    for source in ["CREATE TABLE table (a int)", "DROP TABLE table"] {
        let start = source.rfind("table").unwrap();
        assert_eq!(
            errors(source),
            [(reserved.clone(), start..start + 5)],
            "{source}"
        );
        assert!(
            parse(source, &chronicle_dialects::ansi::dialect())
                .errors()
                .is_empty()
        );
        assert_eq!(
            errors(&source.replace("table", "\"table\"")),
            [],
            "{source}"
        );
    }
    assert!(!errors("SELECT table FROM t").is_empty());
    // After `AS` nothing else can come, so any word is a label there.
    assert_eq!(nodes("SELECT a AS table", "Alias"), ["AS table"]);
}
