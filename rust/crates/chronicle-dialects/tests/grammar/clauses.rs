//! The clauses of `SELECT` and the expression forms.

use super::*;

/// The clause nodes directly under the select statement, in order, with their text.
fn clauses_of(source: &str) -> Vec<(SyntaxKind, String)> {
    let root = parse(source, &ansi::dialect())
        .into_result()
        .expect(source)
        .syntax();
    let select = root
        .descendants()
        .find(|node| node.kind() == SyntaxKind::Select)
        .unwrap();
    select
        .children()
        .map(|node| (node.kind(), node.text().to_string()))
        .collect()
}

#[test]
fn the_core_clauses_come_from_the_dialect_spec_and_parse_in_order() {
    let clauses = clauses_of(
        "SELECT a FROM t WHERE a > 1 GROUP BY a, b HAVING count(*) > 1 ORDER BY a DESC LIMIT 5 OFFSET 2",
    );
    let kinds: Vec<_> = clauses.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(
        kinds,
        [
            SyntaxKind::SelectList,
            SyntaxKind::FromClause,
            SyntaxKind::WhereClause,
            SyntaxKind::GroupByClause,
            SyntaxKind::HavingClause,
            SyntaxKind::OrderByClause,
            SyntaxKind::LimitClause,
        ]
    );
    assert_eq!(clauses[2].1, "WHERE a > 1");
    assert_eq!(clauses[3].1, "GROUP BY a, b");
    assert_eq!(clauses[6].1, "LIMIT 5 OFFSET 2");
}

#[test]
fn order_by_items_are_sort_item_nodes_with_direction_and_null_order() {
    let root = parse(
        "SELECT a FROM t ORDER BY a DESC NULLS LAST, b + 1, c ASC",
        &ansi::dialect(),
    )
    .into_result()
    .unwrap()
    .syntax();
    let items: Vec<_> = root
        .descendants()
        .filter(|node| node.kind() == SyntaxKind::SortItem)
        .map(|node| node.text().to_string())
        .collect();
    assert_eq!(items, ["a DESC NULLS LAST", "b + 1", "c ASC"]);
    // Rule words are keyword tokens in the tree even where the dialect does not reserve them.
    let nulls = root
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .find(|token| token.text() == "NULLS")
        .unwrap();
    assert_eq!(nulls.kind(), SyntaxKind::Keyword);
}

#[test]
fn select_distinct_and_all_are_keyword_tokens_in_the_select_core() {
    for source in ["SELECT DISTINCT a", "SELECT ALL a"] {
        let root = parse(source, &ansi::dialect())
            .into_result()
            .expect(source)
            .syntax();
        let core = root
            .descendants()
            .find(|node| node.kind() == SyntaxKind::Select)
            .unwrap();
        assert!(
            core.children_with_tokens()
                .filter_map(|e| e.into_token())
                .any(|t| t.kind() == SyntaxKind::Keyword && t.text() != "SELECT"),
            "{source}"
        );
    }
}

#[test]
fn core_clauses_out_of_order_or_repeated_are_typed_errors() {
    let ansi = ansi::dialect();
    let error = first_error("SELECT a FROM t ORDER BY a WHERE a > 1", &ansi);
    assert_eq!(
        error.kind(),
        &ParseErrorKind::ClauseOutOfOrder {
            clause: ansi::Where.into(),
            must_precede: ansi::OrderBy.into()
        }
    );
    let error = first_error("SELECT a FROM t WHERE a WHERE b", &ansi);
    assert_eq!(error.code().as_str(), "chronicle::parse::duplicate_clause");
    let error = first_error("SELECT a FROM t GROUP a", &ansi);
    assert_eq!(
        error.expected(),
        Some(&Expectation::Word(Word::other("BY")))
    );
    let error = first_error("SELECT a FROM t LIMIT", &ansi);
    assert_eq!(error.expected(), Some(&Expectation::Expression));
}

#[test]
fn a_dialect_clause_sits_among_the_core_clauses_and_where_still_parses_in_a_subquery() {
    let poc = qualify_and_stage();
    let clauses = parse(
        "SELECT a FROM t WHERE a > 1 HAVING a QUALIFY a ORDER BY a",
        &poc,
    )
    .into_result()
    .unwrap()
    .syntax();
    let kinds: Vec<_> = clauses
        .descendants()
        .filter(|n| {
            matches!(
                n.kind(),
                SyntaxKind::WhereClause
                    | SyntaxKind::HavingClause
                    | SyntaxKind::WindowFilterClause
                    | SyntaxKind::OrderByClause
            )
        })
        .map(|n| n.kind())
        .collect();
    assert_eq!(
        kinds,
        [
            SyntaxKind::WhereClause,
            SyntaxKind::HavingClause,
            SyntaxKind::WindowFilterClause,
            SyntaxKind::OrderByClause
        ]
    );
    assert!(
        parse(
            "SELECT a FROM (SELECT b FROM u WHERE b > 1 LIMIT 3) AS s WHERE a IN (SELECT c FROM v WHERE c IS NOT NULL)",
            &ansi::dialect()
        ).into_result()
        .is_ok()
    );
}

// Rule-described expression forms.

#[test]
fn cast_case_and_extract_come_from_the_dialect_spec() {
    let d = ansi::dialect();
    let found = kinds_of(
        "SELECT CAST(a + 1 AS numeric(10, 2)), EXTRACT(year FROM d), CASE x WHEN 1 THEN 'a' WHEN 2 THEN 'b' ELSE 'c' END",
        &d,
        &[
            SyntaxKind::CastExpr,
            SyntaxKind::ExtractExpr,
            SyntaxKind::CaseExpr,
            SyntaxKind::WhenBranch,
            SyntaxKind::DataType,
        ],
    );
    let kinds: Vec<_> = found.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(
        kinds,
        [
            SyntaxKind::CastExpr,
            SyntaxKind::DataType,
            SyntaxKind::ExtractExpr,
            SyntaxKind::CaseExpr,
            SyntaxKind::WhenBranch,
            SyntaxKind::WhenBranch,
        ]
    );
    assert_eq!(found[0].1, "CAST(a + 1 AS numeric(10, 2))");
    assert_eq!(found[4].1, "WHEN 1 THEN 'a'");
    // A searched CASE has no operand, and a form is an operand like any other.
    assert!(
        parse("SELECT CASE WHEN a > 1 THEN b END + 1 FROM t", &d)
            .into_result()
            .is_ok()
    );
    assert!(
        parse("SELECT CAST(CASE WHEN a THEN 1 END AS int) IS NULL", &d)
            .into_result()
            .is_ok()
    );
}

#[test]
fn a_form_word_without_its_second_token_is_still_a_name() {
    // `cast` and `extract` begin a form only when `(` follows, so they remain usable as names.
    let d = ansi::dialect();
    assert!(
        parse("SELECT cast, extract FROM t", &d)
            .into_result()
            .is_ok()
    );
    // Once `(` follows, the form wins over a call of the same name.
    assert_eq!(
        first_error("SELECT extract(a)", &d).expected(),
        Some(&Expectation::Word(Word::other("FROM")))
    );
}

#[test]
fn incomplete_forms_are_typed_errors_that_say_what_was_expected() {
    let d = ansi::dialect();
    assert_eq!(
        first_error("SELECT CAST(a int)", &d).expected(),
        Some(&Expectation::Word(Word::other("AS")))
    );
    assert_eq!(
        first_error("SELECT CASE WHEN a THEN 1", &d).expected(),
        Some(&Expectation::Word(Word::other("END")))
    );
    assert!(
        parse("SELECT CASE END", &d).into_result().is_err(),
        "a CASE needs a WHEN"
    );
    assert_eq!(
        first_error("SELECT EXTRACT(year d)", &d).expected(),
        Some(&Expectation::Word(Word::other("FROM")))
    );
    // The reserved words of the forms are not names.
    assert_eq!(
        first_error("WITH end AS (SELECT 1) SELECT 1", &d)
            .code()
            .as_str(),
        "chronicle::parse::reserved_word_as_name"
    );
}

#[test]
fn a_dialect_declares_its_own_expression_form_and_repeats_with_many() {
    let dialect = over_ansi("forms", ansi::dialect().lexical().clone())
        .reserve([Word::other("ARRAY"), Word::other("DECODE")])
        .expression_form(FormSpec::new(
            name!("decode"),
            NodeRef::Private(node_name!("DecodeExpr")),
            spec::seq([
                spec::word(Word::other("DECODE")),
                spec::symbol(Symbol::LParen),
                spec::expr(),
                spec::many(spec::seq([spec::symbol(Symbol::Comma), spec::expr()])),
                spec::symbol(Symbol::RParen),
            ]),
        ))
        .build()
        .unwrap();
    let parsed = parse("SELECT DECODE(a, 1, 'x', 2, 'y') + 1", &dialect)
        .into_result()
        .unwrap();
    let decode = SyntaxKind::from_raw(dialect.syntax().private_kind("DecodeExpr").unwrap());
    assert!(kinds_in(&parsed).contains(&decode));
    assert_eq!(parsed.kind_name(decode), "DecodeExpr");
    // The ANSI dialect does not have it: `decode(` is a call there.
    assert!(
        !kinds_in(
            &parse("SELECT decode(a, 1)", &ansi::dialect())
                .into_result()
                .unwrap()
        )
        .contains(&decode)
    );
}

#[test]
fn a_repeated_rule_must_begin_with_a_terminal_and_form_names_are_unique() {
    let many_of_expr = over_ansi("x", ansi::dialect().lexical().clone())
        .reserve([Word::other("FOO")])
        .expression_form(FormSpec::new(
            name!("foo"),
            NodeRef::Private(node_name!("Foo")),
            spec::seq([spec::word(Word::other("FOO")), spec::many(spec::expr())]),
        ))
        .build();
    assert!(matches!(
        many_of_expr,
        Err(DialectError::RuleMustStartWithTerminal { .. })
    ));
    let duplicate = over_ansi("x", ansi::dialect().lexical().clone())
        .expression_form(FormSpec::new(
            name!("cast"),
            NodeRef::Private(node_name!("Another")),
            spec::seq([
                spec::word(Word::other("TRY_CAST")),
                spec::symbol(Symbol::LParen),
            ]),
        ))
        .build();
    assert!(duplicate.is_err());
}

#[test]
fn like_takes_an_optional_escape_and_is_predicates_cover_true_false_unknown() {
    let d = ansi::dialect();
    assert_eq!(grouping("a LIKE b ESCAPE c", &d), "(LIKE a b c)");
    assert_eq!(grouping("a LIKE b", &d), "(LIKE a b)");
    assert_eq!(
        grouping("a NOT LIKE b ESCAPE c AND d", &d),
        "(AND (NOT LIKE a b c) d)"
    );
    assert_eq!(grouping("a IS TRUE", &d), "(IS TRUE a)");
    assert_eq!(grouping("a IS NOT UNKNOWN", &d), "(IS NOT UNKNOWN a)");
    assert_eq!(grouping("a SIMILAR TO b", &d), "(SIMILAR TO a b)");
    assert_eq!(grouping("a NOT SIMILAR TO b", &d), "(NOT SIMILAR TO a b)");
    // Without ESCAPE the node is binary; with it, ternary.
    let node_kinds = |source: &str| {
        kinds_of(
            source,
            &d,
            &[SyntaxKind::BinaryExpression, SyntaxKind::TernaryExpression],
        )
        .into_iter()
        .map(|(kind, _)| kind)
        .collect::<Vec<_>>()
    };
    assert_eq!(
        node_kinds("SELECT a LIKE b"),
        [SyntaxKind::BinaryExpression]
    );
    assert_eq!(
        node_kinds("SELECT a LIKE b ESCAPE c"),
        [SyntaxKind::TernaryExpression]
    );
}

// Joins and comma-separated tables.
