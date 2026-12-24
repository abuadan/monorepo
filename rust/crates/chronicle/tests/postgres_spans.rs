//! Where the parts of a lowered statement are, for syntax that Postgres reads with hooks of its own.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle::ast::{Expr, ExprKind, Visit, lower};
use chronicle::{SourceMap, parse};
use chronicle_dialects::postgres;

/// The text of the query in the `EXISTS` that `sql` selects.
fn exists(sql: &str) -> &str {
    #[derive(Default)]
    struct Found(Option<std::ops::Range<usize>>);
    impl Visit for Found {
        fn visit_expr(&mut self, expr: &Expr) {
            if let ExprKind::Exists(query) = &expr.kind {
                self.0 = Some(query.loc.0.range.into());
            }
        }
    }
    let dialect = postgres::dialect();
    let parsed = parse(sql, &dialect);
    assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
    let file = SourceMap::new().add("test.sql", sql).unwrap();
    let mut found = Found::default();
    for statement in &lower(&parsed, dialect.name_rules(), file) {
        found.visit_statement(statement);
    }
    &sql[found.0.expect("an EXISTS")]
}

/// The query of an `EXISTS` is located with all its brackets, as any subquery is.
#[test]
fn the_query_of_an_exists_is_located_with_its_brackets() {
    assert_eq!(exists("SELECT EXISTS (SELECT 1)"), "(SELECT 1)");
    assert_eq!(exists("SELECT EXISTS ((SELECT 1))"), "((SELECT 1))");
}
