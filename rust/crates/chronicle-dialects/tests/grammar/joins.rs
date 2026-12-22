//! `FROM` and joins.

use super::*;

fn from_items(source: &str, dialect: &Dialect) -> Vec<(SyntaxKind, String)> {
    let root = parse(source, dialect)
        .into_result()
        .unwrap_or_else(|e| panic!("{source}: {e:?}"))
        .syntax();
    let from = root
        .descendants()
        .find(|node| node.kind() == SyntaxKind::FromClause)
        .unwrap();
    from.children()
        .map(|node| (node.kind(), node.text().to_string()))
        .collect()
}

#[test]
fn joins_and_comma_separated_tables_are_siblings_in_the_from_clause() {
    let items = from_items(
        "SELECT a FROM t x, u LEFT OUTER JOIN v y ON x.a = y.a NATURAL JOIN w CROSS JOIN z",
        &ansi::dialect(),
    );
    let kinds: Vec<_> = items.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(
        kinds,
        [
            SyntaxKind::TableReference,
            SyntaxKind::TableReference,
            SyntaxKind::JoinClause,
            SyntaxKind::JoinClause,
            SyntaxKind::JoinClause,
        ]
    );
    assert_eq!(items[2].1, "LEFT OUTER JOIN v y ON x.a = y.a");
    assert_eq!(items[3].1, "NATURAL JOIN w");
}

#[test]
fn every_ansi_join_kind_parses_with_its_condition() {
    let d = ansi::dialect();
    for kind in [
        "JOIN",
        "INNER JOIN",
        "LEFT JOIN",
        "LEFT OUTER JOIN",
        "RIGHT JOIN",
        "RIGHT OUTER JOIN",
        "FULL JOIN",
        "FULL OUTER JOIN",
        "NATURAL JOIN",
        "NATURAL LEFT JOIN",
        "CROSS JOIN",
    ] {
        let source = format!("SELECT a FROM t {kind} u");
        assert!(parse(&source, &d).into_result().is_ok(), "{source}");
    }
    let on = kinds_of(
        "SELECT a FROM t JOIN u ON t.a = u.a AND t.b > 1",
        &d,
        &[SyntaxKind::JoinOn],
    );
    assert_eq!(on[0].1, "ON t.a = u.a AND t.b > 1");
    let using = kinds_of(
        "SELECT a FROM t JOIN u USING (a, b)",
        &d,
        &[SyntaxKind::JoinUsing],
    );
    assert_eq!(using[0].1, "USING (a, b)");
    // A subquery and an alias on the joined table.
    assert!(
        parse(
            "SELECT a FROM t JOIN (SELECT b FROM u) AS s ON t.a = s.b",
            &d
        )
        .into_result()
        .is_ok()
    );
}

#[test]
fn a_join_word_is_not_taken_as_an_alias_and_a_missing_piece_is_a_typed_error() {
    let d = ansi::dialect();
    let aliases = kinds_of("SELECT a FROM t LEFT JOIN u ON a", &d, &[SyntaxKind::Alias]);
    assert!(aliases.is_empty(), "{aliases:?}");
    assert_eq!(
        first_error("SELECT a FROM t JOIN", &d).expected(),
        Some(&Expectation::TableReference)
    );
    assert_eq!(
        first_error("SELECT a FROM t JOIN u ON", &d).expected(),
        Some(&Expectation::Expression)
    );
    assert_eq!(
        first_error("SELECT a FROM t JOIN u USING a", &d).expected(),
        Some(&Expectation::Symbol(Symbol::LParen))
    );
    assert_eq!(
        first_error("SELECT a FROM t LEFT u", &d).expected(),
        Some(&Expectation::Word(Word::other("JOIN")))
    );
}

#[test]
fn a_dialect_adds_a_join_form_and_its_word_is_not_an_alias() {
    let dialect = over_ansi("asof", ansi::dialect().lexical().clone())
        .non_reserved([Word::other("ASOF")])
        .reserve([Word::other("MATCH_CONDITION")])
        .join_form(FormSpec::new(
            name!("asof_join"),
            NodeRef::Private(node_name!("AsofJoin")),
            spec::seq([
                spec::word(Word::other("ASOF")),
                spec::word(Keyword::Join),
                spec::table_reference(),
                spec::word(Word::other("MATCH_CONDITION")),
                spec::symbol(Symbol::LParen),
                spec::expr(),
                spec::symbol(Symbol::RParen),
            ]),
        ))
        .build()
        .unwrap();
    let source = "SELECT a FROM t ASOF JOIN u MATCH_CONDITION (t.ts >= u.ts)";
    let parsed = parse(source, &dialect).into_result().unwrap();
    let asof = SyntaxKind::from_raw(dialect.syntax().private_kind("AsofJoin").unwrap());
    assert!(kinds_in(&parsed).contains(&asof));
    assert!(
        !kinds_in(&parsed).contains(&SyntaxKind::Alias),
        "ASOF is not an alias for t"
    );
    // The ANSI dialect reads the same text differently: `ASOF` is an alias.
    assert!(parse(source, &ansi::dialect()).into_result().is_err());
}

// CTE column lists and materialization hints.
