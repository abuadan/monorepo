//! Which words can be names, and what a clause that begins with one of them still reads
//! (decisions.md D82).

use super::*;
use chronicle_dialects::{postgres, snowflake, sqlite};

/// `RETURNING` after a table or a select item with no alias of its own: the word stands where a
/// bare alias may.
const RETURNING_AT_AN_ALIAS: [&str; 4] = [
    "INSERT INTO t SELECT a RETURNING a",
    "INSERT INTO t SELECT a FROM u RETURNING a",
    "UPDATE t SET a = 1 FROM v RETURNING a",
    "DELETE FROM t USING v RETURNING a",
];

fn assert_parses(source: &str, dialect: &Dialect) {
    let parsed = parse(source, dialect);
    assert!(
        parsed.errors().is_empty(),
        "{}: {source}: {:?}",
        dialect.name(),
        parsed.errors()
    );
}

/// `RETURNING` is read as the alias, so what follows it is the error.
fn assert_returning_is_an_alias(dialect: &Dialect) {
    for source in RETURNING_AT_AN_ALIAS {
        let parsed = parse(source, dialect);
        assert_eq!(nodes(&parsed, SyntaxKind::Alias), ["RETURNING"], "{source}");
        let [error] = parsed.errors() else {
            panic!("{source}: {:?}", parsed.errors());
        };
        assert_eq!(
            error.kind(),
            &ParseErrorKind::UnexpectedToken {
                found: FoundToken::Identifier("a".into()),
                expected: statement_end(),
            },
            "{source}"
        );
        assert_eq!(
            error.span(),
            text_range(source.len() - 1, source.len()),
            "{source}"
        );
    }
}

#[test]
fn limit_is_a_name_in_ansi_and_still_begins_its_clause() {
    let ansi = ansi::dialect();
    for source in [
        "SELECT limit FROM t",
        "SELECT a AS limit FROM limit",
        "CREATE TABLE limit (limit int)",
    ] {
        assert_parses(source, &ansi);
    }
    for (source, clause) in [
        ("SELECT a FROM t LIMIT 1", "LIMIT 1"),
        ("SELECT 1 LIMIT 1", "LIMIT 1"),
        ("(SELECT a FROM t) LIMIT 1 OFFSET 2", "LIMIT 1 OFFSET 2"),
        ("SELECT limit FROM t LIMIT limit", "LIMIT limit"),
    ] {
        assert_parses(source, &ansi);
        assert_eq!(
            nodes(&parse(source, &ansi), SyntaxKind::LimitClause),
            [clause],
            "{source}"
        );
    }
}

#[test]
fn a_limit_where_a_value_is_missing_is_read_as_the_value_in_ansi() {
    let source = "SELECT a FROM t WHERE a = LIMIT 3";
    let parsed = recovered(source);
    assert!(nodes(&parsed, SyntaxKind::LimitClause).is_empty());
    let [error] = parsed.errors() else {
        panic!("{:?}", parsed.errors());
    };
    assert_eq!(
        error.kind(),
        &ParseErrorKind::UnexpectedToken {
            found: FoundToken::Number,
            expected: statement_end(),
        }
    );
    assert_eq!(error.span(), text_range(32, 33));
}

/// After the table a statement changes `ansi` has no `LIMIT` clause, so the word is the alias.
#[test]
fn a_limit_after_the_changed_table_is_its_alias_in_ansi() {
    let ansi = ansi::dialect();
    for source in ["DELETE FROM t LIMIT", "UPDATE t LIMIT SET a = 1"] {
        assert_parses(source, &ansi);
        assert_eq!(
            nodes(&parse(source, &ansi), SyntaxKind::Name),
            ["LIMIT"],
            "{source}"
        );
    }
    let parsed = recovered("DELETE FROM t LIMIT 5");
    let [error] = parsed.errors() else {
        panic!("{:?}", parsed.errors());
    };
    assert_eq!(
        error.kind(),
        &ParseErrorKind::UnexpectedToken {
            found: FoundToken::Number,
            expected: statement_end(),
        }
    );
    assert_eq!(error.span(), text_range(20, 21));
}

/// Only `SET` follows the table of an `UPDATE`, so `RETURNING` there begins no clause.
#[test]
fn returning_after_the_table_of_an_update_is_its_alias_in_ansi_and_snowflake() {
    let source = "UPDATE t returning SET a = 1 RETURNING a";
    for dialect in [ansi::dialect(), snowflake::dialect()] {
        assert_parses(source, &dialect);
        let parsed = parse(source, &dialect);
        assert_eq!(nodes(&parsed, SyntaxKind::Name), ["returning"]);
        assert_eq!(nodes(&parsed, SyntaxKind::ReturningClause), ["RETURNING a"]);
    }
}

#[test]
fn returning_is_a_name_in_ansi_and_snowflake() {
    for dialect in [ansi::dialect(), snowflake::dialect()] {
        for source in [
            "SELECT returning FROM t",
            "SELECT a AS returning FROM returning",
            "DELETE FROM t AS returning WHERE a",
        ] {
            assert_parses(source, &dialect);
        }
    }
}

/// The table a `DELETE` changes takes a bare alias, but not the word its next clause begins with. In
/// SQLite it takes one with `AS` alone.
#[test]
fn returning_after_the_changed_table_begins_its_clause_in_every_dialect() {
    for dialect in [
        ansi::dialect(),
        postgres::dialect(),
        snowflake::dialect(),
        sqlite::dialect(),
    ] {
        for source in [
            "DELETE FROM t RETURNING a",
            match dialect == sqlite::dialect() {
                true => "DELETE FROM t AS x RETURNING a",
                false => "DELETE FROM t x RETURNING a",
            },
            "UPDATE t SET a = 1 RETURNING a",
            "INSERT INTO t VALUES (1) RETURNING a",
        ] {
            assert_parses(source, &dialect);
            assert_eq!(
                nodes(&parse(source, &dialect), SyntaxKind::ReturningClause),
                ["RETURNING a"],
                "{}: {source}",
                dialect.name()
            );
        }
    }
}

#[test]
fn returning_where_an_alias_may_stand_is_the_alias_in_ansi() {
    assert_returning_is_an_alias(&ansi::dialect());
}

#[test]
fn returning_where_an_alias_may_stand_is_the_alias_in_snowflake() {
    assert_returning_is_an_alias(&snowflake::dialect());
}

#[test]
fn returning_where_an_alias_may_stand_begins_its_clause_in_postgres_and_sqlite() {
    for dialect in [postgres::dialect(), sqlite::dialect()] {
        // SQLite's `DELETE` has no `USING`.
        let has = |source: &&str| dialect != sqlite::dialect() || !source.contains("USING");
        for source in RETURNING_AT_AN_ALIAS.into_iter().filter(has) {
            assert_parses(source, &dialect);
            assert_eq!(
                nodes(&parse(source, &dialect), SyntaxKind::ReturningClause),
                ["RETURNING a"],
                "{}: {source}",
                dialect.name()
            );
        }
    }
}

#[test]
fn postgres_and_sqlite_reserve_limit_and_returning() {
    use chronicle_authoring::KeywordClass;
    // After `AS` any word is a label in Postgres.
    for (dialect, before) in [
        (postgres::dialect(), "DELETE FROM "),
        (sqlite::dialect(), "SELECT a AS "),
    ] {
        for word in ["LIMIT", "RETURNING"] {
            let source = format!("{before}{}", word.to_lowercase());
            assert_eq!(
                dialect.words().keyword_class(word),
                Some(KeywordClass::Reserved),
                "{}: {word}",
                dialect.name()
            );
            let error = first_error(&source, &dialect);
            assert_eq!(
                error.kind(),
                &ParseErrorKind::ReservedWordAsName {
                    word: word.into(),
                    quote: Some(IdentifierQuote::DoubleQuote),
                },
                "{}: {source}",
                dialect.name()
            );
            assert_eq!(
                error.span(),
                text_range(before.len(), source.len()),
                "{}: {source}",
                dialect.name()
            );
        }
    }
}

/// Snowflake's documentation does not list `LIMIT` as reserved, so its class stays non-reserved,
/// but it is no bare name: `FROM t, LIMIT` is a clause after a stray comma.
#[test]
fn snowflake_keeps_limit_from_being_a_name() {
    use chronicle_authoring::KeywordClass;
    let snowflake = snowflake::dialect();
    let words = snowflake.words();
    assert_eq!(
        words.keyword_class("LIMIT"),
        Some(KeywordClass::NonReserved)
    );
    assert!(words.is_reserved_as_name("LIMIT"));
    assert!(!words.is_reserved_as_name("RETURNING"));
    let parsed = parse("SELECT * FROM t, LIMIT 1", &snowflake);
    let [error] = parsed.errors() else {
        panic!("{:?}", parsed.errors());
    };
    assert_eq!(
        error.kind(),
        &ParseErrorKind::UnexpectedToken {
            found: FoundToken::Identifier("LIMIT".into()),
            expected: Expectation::TableReference,
        }
    );
    assert_eq!(error.span(), text_range(17, 22));
    assert!(
        !parse("SELECT * FROM t, LIMIT", &snowflake)
            .errors()
            .is_empty()
    );
}
