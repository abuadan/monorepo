//! Statements that change data or its definition.

use super::*;

fn statement_kinds(source: &str) -> Vec<SyntaxKind> {
    let tree = parse(source, &ansi::dialect())
        .into_result()
        .unwrap()
        .syntax();
    tree.children()
        .map(|n| n.kind())
        .filter(|k| *k != SyntaxKind::Semicolon)
        .collect()
}

#[test]
fn dml_statements_parse_into_their_own_nodes() {
    assert_eq!(
        statement_kinds(
            "INSERT INTO t (a) VALUES (1); INSERT INTO t SELECT 1; INSERT INTO t DEFAULT VALUES; \
             UPDATE t SET a = 1 WHERE b = 2; DELETE FROM t WHERE a = 1; \
             MERGE INTO t USING s ON t.a = s.a WHEN MATCHED THEN DELETE"
        ),
        [
            SyntaxKind::InsertStatement,
            SyntaxKind::InsertStatement,
            SyntaxKind::InsertStatement,
            SyntaxKind::UpdateStatement,
            SyntaxKind::DeleteStatement,
            SyntaxKind::MergeStatement,
        ]
    );
}

#[test]
fn an_update_without_set_names_what_it_needed() {
    let error = first_error("UPDATE t WHERE a = 1", &ansi::dialect());
    assert_eq!(
        error.expected(),
        Some(&Expectation::Word(Keyword::Set.into()))
    );
}

#[test]
fn ddl_statements_parse_columns_constraints_and_alterations() {
    let kinds = statement_kinds(
        "CREATE TABLE t (id BIGINT NOT NULL, PRIMARY KEY (id)); CREATE VIEW v (a, b) AS SELECT 1, 2; \
         ALTER TABLE t ADD COLUMN c INT; DROP TABLE IF EXISTS a, b",
    );
    assert_eq!(
        kinds,
        [
            SyntaxKind::CreateStatement,
            SyntaxKind::CreateStatement,
            SyntaxKind::AlterStatement,
            SyntaxKind::DropStatement,
        ]
    );
    let tree = parse(
        "CREATE TABLE t (id BIGINT NOT NULL, PRIMARY KEY (id))",
        &ansi::dialect(),
    )
    .into_result()
    .unwrap()
    .syntax();
    let columns = tree
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::ColumnDef)
        .count();
    let constraints = tree
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::Constraint)
        .count();
    assert_eq!((columns, constraints), (1, 2));
}

#[test]
fn a_bare_create_table_needs_columns_or_a_query() {
    assert!(
        parse("CREATE TABLE t", &ansi::dialect())
            .into_result()
            .is_err()
    );
}

#[test]
fn a_failed_parenthesised_expression_also_reports_the_missing_closer() {
    for source in ["SELECT (1 + FROM t", "SELECT f(1, FROM t"] {
        let parsed = recovered(source);
        let expected: Vec<_> = parsed.errors().iter().map(|e| e.expected()).collect();
        assert!(
            expected.contains(&Some(&Expectation::Symbol(Symbol::RParen))),
            "{source}: {expected:?}"
        );
        assert!(parsed.errors().len() >= 2, "{source}: {expected:?}");
    }
    // A closer that is present is not reported as missing.
    let parsed = recovered("SELECT (1 + ) FROM t");
    assert_eq!(parsed.errors().len(), 1);
}

#[test]
fn the_grammar_limits_of_m2_are_closed() {
    let d = ansi::dialect();
    for source in [
        "CREATE TABLE t (a PRIMARY KEY, b date NOT NULL, c UNIQUE, d int DEFAULT 1)",
        "UPDATE t x SET a = 1 WHERE x.a = 2 RETURNING a",
        "UPDATE t SET a = DEFAULT",
        "DELETE FROM t x USING u WHERE 1 = 1",
        "DELETE FROM t RETURNING a",
        "INSERT INTO t (SELECT 1)",
        "INSERT INTO t (a, b) SELECT 1, 2",
        "INSERT INTO t VALUES (1, DEFAULT)",
        "MERGE INTO t USING u ON t.a = u.a WHEN NOT MATCHED THEN INSERT DEFAULT VALUES",
        "SELECT f(x) OVER w, sum(a) OVER (PARTITION BY b) FROM t",
    ] {
        let parsed = parse(source, &d);
        assert!(
            parsed.errors().is_empty(),
            "{source}: {:?}",
            parsed.errors()
        );
    }
    // `OVER` needs a call on its left.
    let error = first_error("SELECT 1 OVER w", &d);
    assert_eq!(error.to_string(), "`OVER` applies only to a function call");
    assert!(!parse("SELECT a + 1 OVER w FROM t", &d).errors().is_empty());
    // A column def reads a constraint word as a constraint, not a type.
    let parsed = recovered("CREATE TABLE t (a PRIMARY KEY)");
    assert_eq!(nodes(&parsed, SyntaxKind::Constraint).len(), 1);
    assert!(nodes(&parsed, SyntaxKind::DataType).is_empty());
}
