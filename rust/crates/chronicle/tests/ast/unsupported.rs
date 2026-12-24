//! A statement with a construct the dialect does not read yet (D93): it is not checked, and it has
//! no syntax error unless something else in it is wrong.

use super::*;
use chronicle::spec::UnsupportedPlace;
use chronicle_dialects::postgres;

fn lowered(sql: &str) -> Vec<Statement> {
    let postgres = postgres::dialect();
    lower(&parse(sql, &postgres), postgres.name_rules(), a_file())
}

fn text<'s>(sql: &'s str, loc: &Loc) -> &'s str {
    &sql[loc.0.range]
}

/// The one statement of `sql`, which is not checked for `FOR UPDATE`: the node it began as, and the
/// source it covers.
fn only_unsupported(sql: &str) -> (Option<SyntaxKind>, &str) {
    let out = lowered(sql);
    let [Statement::NotChecked(part)] = out.as_slice() else {
        panic!("{sql}: {out:?}");
    };
    let NotCheckedReason::NotSupportedYet {
        dialect,
        construct,
        statement,
    } = &part.reason
    else {
        panic!("{sql}: {:?}", part.reason);
    };
    assert_eq!(*dialect, DialectName::new("postgres"));
    assert_eq!(*construct, ConstructName::new("FOR UPDATE"));
    (*statement, text(sql, &part.loc))
}

#[test]
fn it_is_one_part_not_checked_with_the_text_that_was_skipped() {
    for (sql, node) in [
        ("SELECT a FROM t FOR UPDATE", SyntaxKind::Query),
        ("SELECT a FROM t FOR UPDATE OF t ) 1", SyntaxKind::Query),
        (
            "SELECT * FROM (SELECT a FROM t FOR UPDATE) x WHERE a",
            SyntaxKind::Query,
        ),
        (
            "INSERT INTO u SELECT a FROM t FOR UPDATE",
            SyntaxKind::InsertStatement,
        ),
        (
            "CREATE TABLE u AS SELECT a FROM t FOR UPDATE",
            SyntaxKind::CreateStatement,
        ),
    ] {
        assert_eq!(only_unsupported(sql), (Some(node), sql));
    }
}

#[test]
fn its_tokens_are_the_whole_statements() {
    let out = lowered("select a from t for update nowait");
    let [Statement::NotChecked(part)] = out.as_slice() else {
        panic!("{out:?}");
    };
    // What was skipped has the kind recovery gives it: `UPDATE` is no reserved word of Postgres.
    assert_eq!(
        part.tokens,
        ["SELECT", "a", "FROM", "t", "FOR", "update", "nowait"]
    );
}

#[test]
fn a_statement_that_begins_with_it_has_no_node() {
    let ansi = ansi::dialect();
    let acme = Dialect::builder("acme", ansi.lexical().clone())
        .extends(&ansi)
        .non_reserved([Word::other("VACUUM")])
        .not_supported_yet(
            Word::other("VACUUM"),
            UnsupportedPlace::Statement,
            "VACUUM t",
        )
        .build()
        .unwrap();
    let sql = "SELECT 1; VACUUM FULL t; SELECT 2";
    let out = lower(&parse(sql, &acme), acme.name_rules(), a_file());
    let [
        Statement::Query(_),
        Statement::NotChecked(part),
        Statement::Query(_),
    ] = out.as_slice()
    else {
        panic!("{out:?}");
    };
    assert_eq!(text(sql, &part.loc), "VACUUM FULL t");
    assert!(matches!(
        part.reason,
        NotCheckedReason::NotSupportedYet {
            statement: None,
            ..
        }
    ));
}

#[test]
fn the_statements_around_it_are_lowered() {
    let out = lowered(
        "SELECT 1; SELECT a FROM t FOR UPDATE; SELECT 2; SELECT FROM WHERE; SELECT b FROM u FOR UPDATE",
    );
    assert!(
        matches!(
            out.as_slice(),
            [
                Statement::Query(_),
                Statement::NotChecked(_),
                Statement::Query(_),
                Statement::Error(_),
                Statement::NotChecked(_)
            ]
        ),
        "{out:?}"
    );
}

#[test]
fn a_syntax_error_in_it_too_makes_it_an_error() {
    for sql in [
        "SELECT a, , b FROM t FOR UPDATE",
        "SELECT a FROM t FOR UPDATE OF 'open",
    ] {
        let out = lowered(sql);
        let [Statement::Error(loc)] = out.as_slice() else {
            panic!("{sql}: {out:?}");
        };
        assert_eq!(text(sql, loc), sql);
    }
}

#[test]
fn a_mistake_before_the_statement_is_not_its_own() {
    let out = lowered("; ) SELECT a FROM t FOR UPDATE");
    assert!(
        matches!(
            out.as_slice(),
            [Statement::Error(_), Statement::NotChecked(_)]
        ),
        "{out:?}"
    );
}
