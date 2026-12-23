//! Operators: precedence, associativity and nesting.

use super::*;

#[test]
fn ansi_precedence_and_associativity_come_from_the_operator_table() {
    let ansi = ansi::dialect();
    let cases = [
        (
            "a OR b AND c = 1 + 2 * 3",
            "(OR a (AND b (= c (+ 1 (* 2 3)))))",
        ),
        // A chain of one level is one flat node (M20-15).
        ("1 - 2 - 3", "(chain 1 - 2 - 3)"),
        ("1 + 2 * 3 - 4", "(chain 1 + (* 2 3) - 4)"),
        ("a OR b OR c", "(chain a OR b OR c)"),
        ("a * b + c * d + e", "(chain (* a b) + (* c d) + e)"),
        (
            "a IS DISTINCT FROM b IS NOT DISTINCT FROM c",
            "(chain a IS DISTINCT FROM b IS NOT DISTINCT FROM c)",
        ),
        ("NOT a = b", "(NOT (= a b))"),
        ("NOT a AND b", "(AND (NOT a) b)"),
        ("NOT NOT a", "(NOT (NOT a))"),
        ("-a * b", "(* (- a) b)"),
        ("a + -b", "(+ a (- b))"),
        ("a || b || c", "(chain a || b || c)"),
        ("a::int + 1", "(+ (:: a int) 1)"),
        ("(a + b) * c", "(* [(+ a b)] c)"),
        ("a < b AND c <> d", "(AND (< a b) (<> c d))"),
        ("x", "x"),
        ("'s' + 1", "(+ 's' 1)"),
    ];
    for (source, expected) in cases {
        assert_eq!(grouping(source, &ansi), expected, "{source}");
    }
}

#[test]
fn a_subquery_in_an_expression_has_a_kind_of_its_own() {
    // Wherever an expression can stand: an operand, a select item, after `IN`, in a call.
    for (source, text) in [
        ("SELECT (SELECT 1) + 2", "(SELECT 1)"),
        ("SELECT (SELECT 1) AS a", "(SELECT 1)"),
        ("SELECT a FROM t WHERE a IN (SELECT b)", "(SELECT b)"),
        ("SELECT f(1, (SELECT 1))", "(SELECT 1)"),
        ("SELECT ((SELECT 1))", "(SELECT 1)"),
    ] {
        let parsed = parse(source, &ansi::dialect()).into_result().unwrap();
        let subqueries: Vec<_> = parsed
            .syntax()
            .descendants()
            .filter(|node| node.kind() == SyntaxKind::SubqueryExpr)
            .collect();
        let [subquery] = subqueries.as_slice() else {
            panic!("{source}: {subqueries:?}");
        };
        assert_eq!(subquery.text().to_string(), text, "{source}");
        // Its shape: `(`, one `Query`, `)`.
        let children: Vec<_> = subquery
            .children_with_tokens()
            .map(|child| child.kind())
            .collect();
        assert_eq!(
            children,
            [SyntaxKind::LParen, SyntaxKind::Query, SyntaxKind::RParen],
            "{source}"
        );
        assert!(!kinds_in(&parsed).contains(&SyntaxKind::ParenthesizedQuery));
    }
}

#[test]
fn a_bracketed_query_that_is_no_expression_stays_a_parenthesized_query() {
    for source in [
        "(SELECT 1) UNION (SELECT 2)",
        "SELECT a FROM (SELECT 1) t",
        "WITH c AS (SELECT 1) SELECT a FROM c",
    ] {
        let parsed = parse(source, &ansi::dialect()).into_result().unwrap();
        let kinds = kinds_in(&parsed);
        assert!(kinds.contains(&SyntaxKind::ParenthesizedQuery), "{source}");
        assert!(!kinds.contains(&SyntaxKind::SubqueryExpr), "{source}");
    }
}

#[test]
fn a_dialect_adds_levels_operators_and_private_nodes_without_touching_the_parser() {
    let dialect = over_ansi("extra", ansi::dialect().lexical().clone())
        .non_reserved([Word::other("ISNULL")])
        .operator_level(
            Level::new(
                name!("power"),
                Assoc::Right,
                [Operator::infix(Symbol::Caret).node(node_name!("PowExpr"))],
            ),
            LevelPlacement::TighterThan(OperatorLevel::Multiplicative.into()),
        )
        .operator_level(
            Level::new(
                name!("post"),
                Assoc::Left,
                [Operator::postfix(Word::other("ISNULL"))],
            ),
            LevelPlacement::TighterThan(OperatorLevel::Unary.into()),
        )
        .build()
        .unwrap();
    // A right-associative level tighter than `*`.
    assert_eq!(grouping("a ^ b ^ c * d", &dialect), "(* (^ a (^ b c)) d)");
    // A multi-word ANSI operator; the following FROM is not part of it.
    assert_eq!(
        grouping("a IS DISTINCT FROM b AND c", &dialect),
        "(AND (IS DISTINCT FROM a b) c)"
    );
    let parsed = parse("SELECT a IS DISTINCT FROM b FROM t", &dialect)
        .into_result()
        .unwrap();
    assert!(kinds_in(&parsed).contains(&SyntaxKind::FromClause));
    // A postfix operator.
    assert_eq!(grouping("-a isnull", &dialect), "(- (isnull a))");
    // The private node is named by the dialect and the ANSI dialect has no such operator.
    let parsed = parse("SELECT a ^ b", &dialect).into_result().unwrap();
    let pow = SyntaxKind::from_raw(dialect.syntax().private_kind("PowExpr").unwrap());
    assert!(kinds_in(&parsed).contains(&pow));
    assert!(
        parse("SELECT a ^ b", &ansi::dialect())
            .into_result()
            .is_err()
    );
}

#[test]
fn chaining_a_non_associative_operator_is_an_error_naming_both() {
    let error = first_error("SELECT a < b < c", &ansi::dialect());
    assert_eq!(
        error.kind(),
        &ParseErrorKind::NonAssociativeOperator {
            operator: Symbol::Lt.into()
        }
    );
    assert_eq!(error.span(), TextRange::new(13.into(), 14.into()));
    assert_eq!(
        error.related_spans().collect::<Vec<_>>(),
        [TextRange::new(9.into(), 10.into())]
    );
    assert_eq!(
        error.related_kind(),
        Some(chronicle_authoring::RelatedKind::PreviousOperator)
    );
    assert_eq!(
        error.code().as_str(),
        "chronicle::parse::non_associative_operator"
    );
    // Mixed comparison operators are the same level.
    assert!(
        parse("SELECT a < b = c", &ansi::dialect())
            .into_result()
            .is_err()
    );
    // Parentheses, or an operator of another level between them, are fine.
    assert!(
        parse("SELECT (a < b) < c", &ansi::dialect())
            .into_result()
            .is_ok()
    );
    assert!(
        parse("SELECT a < b + 1 < c", &ansi::dialect())
            .into_result()
            .is_err()
    );
}

#[test]
fn incomplete_expressions_report_what_is_missing_where() {
    let ansi = ansi::dialect();
    let error = first_error("SELECT a +", &ansi);
    assert!(matches!(error.kind(), ParseErrorKind::UnexpectedEof { .. }));
    assert_eq!(error.expected(), Some(&Expectation::Expression));
    let error = first_error("SELECT a + FROM t", &ansi);
    assert_eq!(error.expected(), Some(&Expectation::Expression));
    assert_eq!(
        error.found(),
        Some(&FoundToken::Keyword(Word::other("FROM")))
    );
    let error = first_error("SELECT (a + b", &ansi);
    assert!(matches!(
        error.kind(),
        ParseErrorKind::UnclosedDelimiter { .. }
    ));
    let error = first_error("SELECT NOT", &ansi);
    assert_eq!(error.expected(), Some(&Expectation::Expression));
    // A select list item that cannot begin an expression is still a select item error.
    let error = first_error("SELECT , a", &ansi);
    assert_eq!(error.expected(), Some(&Expectation::SelectItem));
}

#[test]
fn a_failed_expression_still_yields_a_lossless_tree() {
    let source = "SELECT a + (b * ";
    let output = parse(source, &ansi::dialect());
    assert!(!output.errors().is_empty());
    assert_eq!(output.syntax().text().to_string(), source);
}

#[test]
fn dialect_clauses_take_full_expressions() {
    let parsed = parse(
        "SELECT a FROM t QUALIFY a > 1 AND b < 2",
        &qualify_and_stage(),
    )
    .into_result()
    .unwrap();
    let clause = parsed
        .syntax()
        .descendants()
        .find(|node| node.kind() == SyntaxKind::WindowFilterClause)
        .unwrap();
    let expression = clause
        .children()
        .find(|node| node.kind() == SyntaxKind::BinaryExpression)
        .unwrap();
    assert_eq!(sexpr(expression.into()), "(AND (> a 1) (< b 2))");
}

// Nesting depth: the parser follows only so much nesting, so hostile input cannot overflow the stack.

#[test]
fn nesting_past_the_limit_is_a_typed_error_not_a_stack_overflow() {
    let deep = 100_000;
    let sources = [
        format!("SELECT {}1{}", "(".repeat(deep), ")".repeat(deep)),
        format!("SELECT {}1", "NOT ".repeat(deep)),
        format!("SELECT {}1", "- ".repeat(deep)),
        format!("SELECT {}SELECT 1", "(".repeat(deep)),
        format!("{}SELECT 1", "WITH a AS (".repeat(deep)),
    ];
    for source in &sources {
        let output = parse(source, &ansi::dialect());
        assert!(
            output.errors().iter().any(|error| matches!(
                error.kind(),
                ParseErrorKind::NestingTooDeep { limit: MAX_DEPTH }
            )),
            "{:?}",
            output.errors().first()
        );
        assert_eq!(
            output.syntax().text().to_string(),
            *source,
            "stays lossless"
        );
    }
}

#[test]
fn nesting_within_the_limit_still_parses() {
    // The query and the expression take a step each, a parenthesis two and a prefix operator one.
    for (open, close, steps) in [("(", ")", 2), ("NOT ", "", 1)] {
        let levels = (MAX_DEPTH - 2) / steps;
        let source = format!("SELECT {}1{}", open.repeat(levels), close.repeat(levels));
        assert!(parse(&source, &ansi::dialect()).into_result().is_ok());
    }
}

#[test]
fn the_nesting_error_names_chronicle_s_limit_and_not_a_rule_of_sql() {
    let source = format!("SELECT {}1", "NOT ".repeat(MAX_DEPTH));
    let output = parse(&source, &ansi::dialect());
    let error = &output.errors()[0];
    assert_eq!(
        error.code().to_string(),
        "chronicle::parse::nesting_too_deep"
    );
    assert_eq!(
        error.to_string(),
        "this SQL is nested more deeply than Chronicle can follow"
    );
    assert_eq!(
        error.help().unwrap().to_string(),
        "this is a limit of Chronicle, not of the database; to check this SQL, move its inner \
         levels into a view or a CTE"
    );
}

// Names, paths and aliases.
