//! Statement lists, set operations and recovery after a mistake.

use super::*;

#[test]
fn a_file_is_a_list_of_statements_and_semicolons_belong_to_the_root() {
    let source = "SELECT 1; SELECT 2;; ; WITH c AS (SELECT 3) SELECT * FROM c";
    let parsed = parse(source, &ansi::dialect()).into_result().unwrap();
    let root = parsed.syntax();
    let statements: Vec<_> = root
        .children()
        .map(|node| (node.kind(), node.text().to_string()))
        .collect();
    assert_eq!(
        statements,
        [
            (SyntaxKind::Query, "SELECT 1".to_owned()),
            (SyntaxKind::Query, "SELECT 2".to_owned()),
            (
                SyntaxKind::Query,
                "WITH c AS (SELECT 3) SELECT * FROM c".to_owned()
            ),
        ]
    );
    let semicolons = root
        .children_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == SyntaxKind::Semicolon)
        .count();
    assert_eq!(semicolons, 4);
    // An empty file, and a file of only separators, have no statements and no errors.
    for source in ["", "  -- nothing\n", ";;"] {
        assert!(
            parse(source, &ansi::dialect()).into_result().is_ok(),
            "{source:?}"
        );
    }
}

#[test]
fn the_tree_has_no_wrapper_nodes_around_a_lone_select() {
    let root = parse("SELECT x FROM t WHERE x", &ansi::dialect())
        .into_result()
        .unwrap()
        .syntax();
    let query = root.first_child().unwrap();
    assert_eq!(query.kind(), SyntaxKind::Query);
    let body = query.first_child().unwrap();
    assert_eq!(body.kind(), SyntaxKind::Select);
    let inside: Vec<_> = body.children().map(|n| n.kind()).collect();
    assert_eq!(
        inside,
        [
            SyntaxKind::SelectList,
            SyntaxKind::FromClause,
            SyntaxKind::WhereClause
        ]
    );
}

#[test]
fn intersect_binds_tighter_than_union_and_except_and_each_level_is_left_associative() {
    // `(UNION a b)` for one operator; a chain on one level is one flat node (M20-15), written
    // `(chain a UNION b EXCEPT c)`.
    let shape = |source: &str| -> String {
        fn go(node: &SyntaxNode) -> String {
            match node.kind() {
                SyntaxKind::SetOperation => {
                    let operators: Vec<_> = node
                        .children_with_tokens()
                        .filter_map(|e| e.into_token())
                        .filter(|t| t.kind() == SyntaxKind::SetOperator)
                        .map(|t| t.text().to_owned())
                        .collect();
                    let operands: Vec<_> = node.children().map(|c| go(&c)).collect();
                    if let [operator] = operators.as_slice() {
                        return format!("({operator} {})", operands.join(" "));
                    }
                    let mut chain = vec!["(chain".to_owned(), operands[0].clone()];
                    for (operator, operand) in operators.iter().zip(&operands[1..]) {
                        chain.push(operator.clone());
                        chain.push(operand.clone());
                    }
                    format!("{})", chain.join(" "))
                }
                SyntaxKind::Select => node.text().to_string().replace("SELECT ", ""),
                _ => node.children().map(|c| go(&c)).collect::<Vec<_>>().join(""),
            }
        }
        let root = parse(source, &ansi::dialect())
            .into_result()
            .unwrap()
            .syntax();
        go(&root.first_child().unwrap())
    };
    assert_eq!(
        shape("SELECT a UNION SELECT b INTERSECT SELECT c"),
        "(UNION a (INTERSECT b c))"
    );
    assert_eq!(
        shape("SELECT a INTERSECT SELECT b UNION SELECT c"),
        "(UNION (INTERSECT a b) c)"
    );
    assert_eq!(
        shape("SELECT a UNION SELECT b EXCEPT SELECT c"),
        "(chain a UNION b EXCEPT c)"
    );
    assert_eq!(
        shape("SELECT a UNION ALL SELECT b UNION SELECT c"),
        "(chain a UNION b UNION c)"
    );
    assert_eq!(
        shape("SELECT a INTERSECT SELECT b INTERSECT SELECT c"),
        "(chain a INTERSECT b INTERSECT c)"
    );
    // Parentheses override precedence; the parenthesised query is the same node for a subquery.
    assert_eq!(
        shape("(SELECT a UNION SELECT b) INTERSECT SELECT c"),
        "(INTERSECT (UNION a b) c)"
    );
}

#[test]
fn create_statements_come_from_the_dialect_spec_with_defining_names() {
    let d = ansi::dialect();
    let parsed = parse("CREATE OR REPLACE TEMP VIEW s.v (a, b) AS SELECT 1, 2", &d)
        .into_result()
        .unwrap();
    assert_eq!(nodes(&parsed, SyntaxKind::CreateStatement).len(), 1);
    // The new relation and its columns are definitions, the query inside is a normal query.
    let defined: Vec<_> = nodes(&parsed, SyntaxKind::Name);
    assert_eq!(defined, ["s", "v", "a", "b"]);
    assert_eq!(nodes(&parsed, SyntaxKind::Query), ["SELECT 1, 2"]);
    assert!(
        parse("CREATE TABLE t AS WITH c AS (SELECT 1) SELECT * FROM c", &d)
            .into_result()
            .is_ok()
    );
    assert_eq!(
        first_error("CREATE INDEX i", &d).expected(),
        Some(&Expectation::OneOf(Box::new([
            Terminal::Word(Word::other("TABLE")),
            Terminal::Word(Word::other("VIEW"))
        ])))
    );
    assert_eq!(
        first_error("CREATE TABLE t SELECT 1", &d).expected(),
        Some(&Expectation::OneOf(Box::new([
            Terminal::Symbol(Symbol::custom("(").unwrap()),
            Terminal::Word(Word::other("AS"))
        ])))
    );
    assert_eq!(first_error("TRUNCATE t", &d).expected(), Some(&statement()));
}

#[test]
fn a_dialect_declares_its_own_statement() {
    let dialect = over_ansi("pragma", ansi::dialect().lexical().clone())
        .reserve([Word::other("PRAGMA")])
        .statement_form(FormSpec::new(
            name!("pragma"),
            NodeRef::Private(node_name!("PragmaStatement")),
            spec::seq([
                spec::word(Word::other("PRAGMA")),
                spec::name(),
                spec::opt(spec::seq([spec::symbol(Symbol::Eq), spec::literal()])),
            ]),
        ))
        .build()
        .unwrap();
    let parsed = parse(
        "PRAGMA foreign_keys = 1; SELECT 1; PRAGMA user_version",
        &dialect,
    )
    .into_result()
    .unwrap();
    let pragma = SyntaxKind::from_raw(dialect.syntax().private_kind("PragmaStatement").unwrap());
    assert_eq!(
        parsed
            .syntax()
            .children()
            .filter(|n| n.kind() == pragma)
            .count(),
        2
    );
    assert!(parse("PRAGMA x", &ansi::dialect()).into_result().is_err());
}

#[test]
fn one_error_does_not_hide_the_statements_around_it() {
    // "SELECT 1; SELECT FROM t; SELECT 2;" -> one error, three queries, the first and last intact.
    let parsed = recovered("SELECT 1; SELECT FROM t; SELECT 2;");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(
        parsed.errors()[0].expected(),
        Some(&Expectation::SelectItem)
    );
    let queries = nodes(&parsed, SyntaxKind::Query);
    assert_eq!(queries.len(), 3);
    assert_eq!(queries[0], "SELECT 1");
    assert_eq!(queries[2], "SELECT 2");
    // The failed select still has its FROM clause.
    assert_eq!(nodes(&parsed, SyntaxKind::FromClause), ["FROM t"]);
}

#[test]
fn an_empty_select_item_is_reported_once_and_the_list_goes_on() {
    // "SELECT a,, b FROM t;" -> 1 error at the second comma, FromClause intact.
    let parsed = recovered("SELECT a,, b FROM t;");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(parsed.errors()[0].span(), text_range(9, 10));
    assert_eq!(nodes(&parsed, SyntaxKind::FromClause), ["FROM t"]);
    let items = nodes(&parsed, SyntaxKind::SelectItem);
    assert!(
        items.contains(&"a".to_owned()) && items.contains(&"b".to_owned()),
        "{items:?}"
    );
}

#[test]
fn a_broken_expression_still_lets_the_from_clause_parse() {
    // "SELECT (1 + FROM t" -> the missing expression is reported and FROM still parses.
    let parsed = recovered("SELECT (1 + FROM t");
    assert!(!parsed.errors().is_empty());
    assert_eq!(
        parsed.errors()[0].expected(),
        Some(&Expectation::Expression)
    );
    assert_eq!(nodes(&parsed, SyntaxKind::FromClause), ["FROM t"]);
}

#[test]
fn a_clause_that_ends_the_input_is_one_error_and_the_tree_is_intact() {
    // "SELECT x FROM t WHERE" -> 1 error (an expression was expected), tree intact.
    let parsed = recovered("SELECT x FROM t WHERE");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(
        parsed.errors()[0].expected(),
        Some(&Expectation::Expression)
    );
    assert_eq!(nodes(&parsed, SyntaxKind::FromClause), ["FROM t"]);
}

#[test]
fn a_bad_clause_is_skipped_and_the_next_clause_still_parses() {
    let parsed = recovered("SELECT a FROM t WHERE ) ORDER BY a LIMIT 3");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(nodes(&parsed, SyntaxKind::OrderByClause), ["ORDER BY a"]);
    assert_eq!(nodes(&parsed, SyntaxKind::LimitClause), ["LIMIT 3"]);
    // A repeated clause is reported and skipped as a whole.
    let parsed = recovered("SELECT a FROM t WHERE x WHERE y ORDER BY a");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(
        parsed.errors()[0].code().as_str(),
        "chronicle::parse::duplicate_clause"
    );
    assert_eq!(nodes(&parsed, SyntaxKind::OrderByClause), ["ORDER BY a"]);
}

#[test]
fn an_error_inside_a_subquery_stays_inside_it() {
    let parsed = recovered("SELECT a FROM (SELECT FROM u) AS s WHERE a > 1; SELECT 2");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(nodes(&parsed, SyntaxKind::WhereClause), ["WHERE a > 1"]);
    assert_eq!(nodes(&parsed, SyntaxKind::Alias), ["AS s"]);
    assert_eq!(
        parsed
            .syntax()
            .children()
            .filter(|n| n.kind() == SyntaxKind::Query)
            .count(),
        2
    );
}

/// A comma or a join inside the brackets of a table or a select item that failed belongs to it.
#[test]
fn a_mistake_in_brackets_does_not_resume_at_the_commas_and_joins_inside_them() {
    for (source, errors) in [
        ("SELECT * FROM (VALUES (1, 'a'), (2, 'b')) AS v (n, s)", 2),
        ("SELECT * FROM (VALUES (1), (2)) v, t", 2),
        ("SELECT * FROM (a, b)", 2),
        ("SELECT * FROM (a JOIN b ON a.x = b.x) JOIN c ON 1", 2),
        ("SELECT f((1 +), 2, 3) FROM t", 1),
        // The bracket the skip closes was the item's, so the comma after it ends the skip.
        ("SELECT f(a b), c +, d FROM t", 2),
        (
            "SELECT * FROM t JOIN u ON ARRAY[a COLLATE b, c] = d WHERE x = 1",
            1,
        ),
        (
            "SELECT * FROM t JOIN u ON a = ARRAY[1 +, 2, 3] WHERE x = 1 +",
            2,
        ),
        // A `[` that is never closed does not hide the end of the subquery it is in.
        ("SELECT * FROM (SELECT ARRAY[1 + FROM u) x WHERE b +", 2),
        ("SELECT * FROM (SELECT ARRAY[a b) x, y z w", 2),
    ] {
        let parsed = recovered(source);
        assert_eq!(
            parsed.errors().len(),
            errors,
            "{source}: {:?}",
            parsed.errors()
        );
    }
}

/// The `)` that closes a subquery ends a skip inside it.
#[test]
fn a_mistake_in_a_subquery_is_skipped_up_to_its_end() {
    let parsed = recovered("SELECT * FROM (SELECT a FROM u LIMIT ALL) x WHERE b +");
    assert_eq!(parsed.errors().len(), 2, "{:?}", parsed.errors());
    assert_eq!(nodes(&parsed, SyntaxKind::WhereClause).len(), 1);
}

/// A bracket that is never closed hides no clause after it.
#[test]
fn a_clause_after_an_unclosed_bracket_still_parses() {
    let parsed = recovered("SELECT (a FROM t WHERE x = 1 +");
    assert_eq!(parsed.errors().len(), 2, "{:?}", parsed.errors());
    assert_eq!(nodes(&parsed, SyntaxKind::FromClause), ["FROM t"]);
    assert_eq!(parsed.errors()[1].span().start(), TextSize::from(30));
    let parsed = recovered("SELECT a FROM (t, u WHERE x = 1");
    assert_eq!(nodes(&parsed, SyntaxKind::WhereClause), ["WHERE x = 1"]);
}

#[test]
fn stray_punctuation_before_a_statement_is_skipped_up_to_the_next_statement() {
    let parsed = recovered("SELECT 1; ) ) SELECT 2");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    let error = &parsed.errors()[0];
    assert_eq!(error.expected(), Some(&statement()));
    assert_eq!(error.span().start(), TextSize::from(10));
    assert_eq!(nodes(&parsed, SyntaxKind::Query), ["SELECT 1", "SELECT 2"]);
    let errors: Vec<String> = nodes(&parsed, SyntaxKind::Error)
        .iter()
        .map(|text| text.trim_end().to_owned())
        .collect();
    assert_eq!(errors, [") )"]);
}

#[test]
fn an_unknown_statement_is_not_split_at_a_keyword_inside_it() {
    let parsed = recovered("GRANT SELECT ON t TO u; SELECT 2");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(nodes(&parsed, SyntaxKind::Query), ["SELECT 2"]);
}

#[test]
fn junk_after_a_statement_and_unknown_statements_are_skipped_to_the_next_semicolon() {
    let parsed = recovered("SELECT 1 junk junk2; SELECT 2");
    // `junk` is an alias; `junk2` is not part of the statement.
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(parsed.errors()[0].expected(), Some(&statement_end()));
    assert_eq!(
        parsed
            .syntax()
            .children()
            .filter(|n| n.kind() == SyntaxKind::Query)
            .count(),
        2
    );
    let parsed = recovered("FROB the table; SELECT 2");
    assert_eq!(parsed.errors().len(), 1);
    assert_eq!(parsed.errors()[0].expected(), Some(&statement()));
    assert_eq!(nodes(&parsed, SyntaxKind::Query), ["SELECT 2"]);
    let error_nodes = nodes(&parsed, SyntaxKind::Error);
    assert_eq!(error_nodes, ["FROB the table"]);
}

#[test]
fn recovery_always_terminates_and_stays_lossless_on_hostile_input() {
    let pieces = [
        "SELECT", "FROM", "WHERE", "(", ")", ",", ";", "a", "1", "'s", "JOIN", "ON", "UNION",
        "WITH", "AS", "::", "CASE", "END", "\"", "@", "-", "*",
    ];
    // Every pair and triple of pieces, with and without separating spaces.
    let mut count = 0;
    for a in pieces {
        for b in pieces {
            for c in pieces {
                for sep in [" ", ""] {
                    let source = format!("{a}{sep}{b}{sep}{c}");
                    let parsed = parse(&source, &ansi::dialect());
                    assert_eq!(parsed.syntax().text().to_string(), source);
                    count += 1;
                }
            }
        }
    }
    assert!(count > 20_000);
}

#[test]
fn a_name_rule_reports_the_position_the_dialect_gave_it() {
    let dialect = over_ansi("x", ansi::dialect().lexical().clone())
        .reserve([Word::other("PIVOT")])
        .select_clause::<ansi::Select>(clause(
            "pivot",
            Anchor::After(ansi::Having.into()),
            private("PivotClause"),
            spec::seq([
                spec::word(Word::other("PIVOT")),
                spec::name_of(
                    spec::NameShape::Single,
                    spec::NameRole::Use,
                    spec::NamePosition::Schema,
                ),
            ]),
        ))
        .build()
        .unwrap();
    let error = first_error("SELECT a FROM t PIVOT 1", &dialect);
    assert_eq!(
        error.expected(),
        Some(&Expectation::Name(
            chronicle_authoring::NamePosition::Schema
        ))
    );
}

#[test]
fn a_dialect_adds_a_set_operator_that_binds_like_an_existing_one() {
    use chronicle_authoring::operators::SetPlacement;
    let dialect = over_ansi("oracleish", ansi::dialect().lexical().clone())
        .reserve([Word::other("MINUS")])
        .set_operator(
            Word::other("MINUS"),
            SetPlacement::SameLevelAs(Word::other("EXCEPT")),
        )
        .build()
        .unwrap();
    // Without the declaration `MINUS` would be a table alias.
    let output = parse("SELECT a FROM t MINUS SELECT b FROM u", &dialect)
        .into_result()
        .unwrap();
    assert!(
        output
            .syntax()
            .descendants()
            .any(|n| n.kind() == SyntaxKind::SetOperation)
    );
    // It binds like `EXCEPT`: `a MINUS b INTERSECT c` is `a MINUS (b INTERSECT c)`.
    let root = parse("SELECT 1 MINUS SELECT 2 INTERSECT SELECT 3", &dialect)
        .into_result()
        .unwrap()
        .syntax();
    let outer = root
        .descendants()
        .find(|n| n.kind() == SyntaxKind::SetOperation)
        .unwrap();
    let inner = outer
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::SetOperation)
        .count();
    assert_eq!(inner, 2, "the INTERSECT nests inside the MINUS");
    assert!(matches!(
        over_ansi("bad", ansi::dialect().lexical().clone())
            .reserve([Word::other("MINUS")])
            .set_operator(
                Word::other("MINUS"),
                SetPlacement::SameLevelAs(Word::other("NOPE"))
            )
            .build(),
        Err(DialectError::UnknownSetOperator { .. })
    ));
}

// Data types from the dialect's type catalog.
