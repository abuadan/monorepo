//! Names, paths, aliases and calls.

use super::*;

/// The tree as `Kind(text)` for nodes that matter to name resolution, in source order.
fn names_in(source: &str, dialect: &Dialect) -> Vec<String> {
    let root = parse(source, dialect)
        .into_result()
        .expect("valid")
        .syntax();
    root.descendants()
        .filter(|node| {
            matches!(
                node.kind(),
                SyntaxKind::Path
                    | SyntaxKind::NameRef
                    | SyntaxKind::Name
                    | SyntaxKind::Alias
                    | SyntaxKind::ColumnRef
                    | SyntaxKind::QualifiedStar
            )
        })
        .map(|node| format!("{:?}({})", node.kind(), node.text()))
        .collect()
}

#[test]
fn a_qualified_column_is_a_column_ref_over_a_path_of_name_refs() {
    assert_eq!(
        names_in("SELECT t.a", &ansi::dialect()),
        ["ColumnRef(t.a)", "Path(t.a)", "NameRef(t)", "NameRef(a)"]
    );
    // Up to any depth: schema.table.column.
    let names = names_in("SELECT s.t.c", &ansi::dialect());
    assert_eq!(names.iter().filter(|n| n.starts_with("NameRef")).count(), 3);
}

#[test]
fn a_table_is_a_path_and_an_alias_is_a_defining_name() {
    assert_eq!(
        names_in("SELECT a FROM s.t AS u", &ansi::dialect()),
        [
            "ColumnRef(a)",
            "Path(a)",
            "NameRef(a)",
            "Path(s.t)",
            "NameRef(s)",
            "NameRef(t)",
            "Alias(AS u)",
            "Name(u)"
        ]
    );
}

#[test]
fn aliases_may_omit_as_but_never_swallow_the_next_clause_or_operator() {
    let ansi = ansi::dialect();
    assert!(names_in("SELECT a b FROM t u", &ansi).contains(&"Alias(b)".to_owned()));
    // A reserved word is not a bare alias, so the clause or operator after it still parses.
    assert!(
        parse("SELECT a FROM t UNION SELECT b FROM u", &ansi)
            .into_result()
            .is_ok()
    );
    assert!(parse("SELECT a AND b FROM t", &ansi).into_result().is_ok());
    let names = names_in("SELECT a AND b FROM t", &ansi);
    assert!(!names.iter().any(|n| n.starts_with("Alias")), "{names:?}");
    // A dialect clause word is not an alias either, even where it is not reserved.
    let poc = qualify_and_stage();
    let names = names_in("SELECT a FROM t QUALIFY a", &poc);
    assert!(!names.iter().any(|n| n.starts_with("Alias")), "{names:?}");
    // A quoted name is always an alias.
    assert!(names_in(r#"SELECT a "from""#, &ansi).contains(&r#"Alias("from")"#.to_owned()));
}

#[test]
fn a_qualified_star_is_its_own_node_and_a_plain_star_is_unchanged() {
    assert_eq!(
        names_in("SELECT s.t.*", &ansi::dialect()),
        [
            "QualifiedStar(s.t.*)",
            "Path(s.t)",
            "NameRef(s)",
            "NameRef(t)"
        ]
    );
    assert!(names_in("SELECT *", &ansi::dialect()).is_empty());
}

#[test]
fn a_missing_name_after_a_dot_or_as_is_a_typed_error_with_no_empty_node() {
    let output = parse("SELECT a AS 1 FROM t", &ansi::dialect());
    let error = &output.errors()[0];
    assert_eq!(
        error.expected(),
        Some(&Expectation::Name(chronicle_authoring::NamePosition::Alias))
    );
    let empty = output
        .syntax()
        .descendants()
        .any(|node| matches!(node.kind(), SyntaxKind::Name) && node.text().is_empty());
    assert!(!empty, "a failed name leaves no empty Name node");
    assert_eq!(output.syntax().text().to_string(), "SELECT a AS 1 FROM t");
}

#[test]
fn a_duplicate_core_clause_is_reported_now_that_core_clauses_have_dispatch() {
    let error = parse("SELECT a FROM t FROM u", &ansi::dialect())
        .into_result()
        .unwrap_err();
    assert_eq!(
        error.first().code().to_string(),
        "chronicle::parse::duplicate_clause"
    );
}

// Function calls, predicates and data types.

#[test]
fn function_calls_are_call_exprs_with_a_path_and_an_arg_list() {
    let ansi = ansi::dialect();
    for (source, args) in [
        ("SELECT f()", 0),
        ("SELECT f(a)", 1),
        ("SELECT s.f(a, b, c)", 3),
        ("SELECT count(*)", 0),
        ("SELECT count(DISTINCT a)", 1),
    ] {
        let root = parse(source, &ansi).into_result().expect(source).syntax();
        let call = root
            .descendants()
            .find(|node| node.kind() == SyntaxKind::CallExpr)
            .unwrap_or_else(|| panic!("{source} has a CallExpr"));
        let list = call
            .children()
            .find(|node| node.kind() == SyntaxKind::ArgList)
            .unwrap();
        let columns = list
            .children()
            .filter(|node| node.kind() == SyntaxKind::ColumnRef)
            .count();
        assert_eq!(columns, args, "{source}");
        assert!(call.children().any(|node| node.kind() == SyntaxKind::Path));
        assert!(
            !root
                .descendants()
                .any(|node| node.kind() == SyntaxKind::ColumnRef && node.text() == "f"),
            "a function name is not a column: {source}"
        );
    }
    // A function call is an operand like any other, and a subquery is an argument.
    assert!(
        parse("SELECT f(a) + g(b) * 2 FROM t", &ansi)
            .into_result()
            .is_ok()
    );
    assert!(
        parse("SELECT exists (SELECT 1)", &ansi)
            .into_result()
            .is_ok()
    );
}

#[test]
fn an_unclosed_argument_list_points_back_at_the_opening_parenthesis() {
    let error = first_error("SELECT f(a, b", &ansi::dialect());
    assert_eq!(
        error.code().as_str(),
        "chronicle::parse::unclosed_delimiter"
    );
    let error = first_error("SELECT f(a b)", &ansi::dialect());
    assert_eq!(error.expected(), Some(&Expectation::Symbol(Symbol::RParen)));
}

#[test]
fn predicates_group_as_in_common_sql() {
    let d = ansi::dialect();
    // IS NULL and IS NOT NULL are postfix; IS binds looser than comparison, so the comparison
    // is the operand.
    assert_eq!(grouping("a IS NULL", &d), "(IS NULL a)");
    assert_eq!(grouping("a IS NOT NULL", &d), "(IS NOT NULL a)");
    assert_eq!(grouping("a = b IS NULL", &d), "(IS NULL (= a b))");
    assert_eq!(grouping("NOT a IS NULL", &d), "(NOT (IS NULL a))");
    assert_eq!(
        grouping("a IS NOT DISTINCT FROM b", &d),
        "(IS NOT DISTINCT FROM a b)"
    );
    // IN, LIKE and BETWEEN bind tighter than comparison and looser than arithmetic.
    assert_eq!(grouping("a + 1 IN (2, 3)", &d), "(IN (+ a 1) [2, 3])");
    assert_eq!(grouping("a NOT LIKE b || c", &d), "(NOT LIKE a (|| b c))");
    assert_eq!(grouping("a = b LIKE c", &d), "(= a (LIKE b c))");
    // BETWEEN takes a third operand after AND, which is not the logical AND.
    assert_eq!(
        grouping("a BETWEEN 1 + 1 AND 5 AND b", &d),
        "(AND (BETWEEN a (+ 1 1) 5) b)"
    );
    assert_eq!(grouping("a NOT BETWEEN b AND c", &d), "(NOT BETWEEN a b c)");
}

#[test]
fn in_accepts_a_list_a_row_or_a_subquery() {
    let d = ansi::dialect();
    for source in [
        "SELECT a IN (1, 2, 3)",
        "SELECT (a, b) IN ((1, 2), (3, 4))",
        "SELECT a NOT IN (SELECT b FROM t)",
    ] {
        assert!(parse(source, &d).into_result().is_ok(), "{source}");
    }
}

#[test]
fn a_between_without_its_and_is_a_typed_error() {
    let error = first_error("SELECT a BETWEEN 1 OR 2", &ansi::dialect());
    assert_eq!(
        error.expected(),
        Some(&Expectation::Word(Word::other("AND")))
    );
    let error = first_error("SELECT a BETWEEN 1", &ansi::dialect());
    assert_eq!(
        error.expected(),
        Some(&Expectation::Word(Word::other("AND")))
    );
}

#[test]
fn a_between_is_a_ternary_expression_and_a_comparison_is_binary() {
    let root = parse("SELECT a BETWEEN 1 AND 2", &ansi::dialect())
        .into_result()
        .unwrap()
        .syntax();
    let ternary = root
        .descendants()
        .find(|node| node.kind() == SyntaxKind::TernaryExpression)
        .expect("a ternary node");
    assert_eq!(ternary.text().to_string(), "a BETWEEN 1 AND 2");
    assert!(
        !root
            .descendants()
            .any(|n| n.kind() == SyntaxKind::BinaryExpression)
    );
}

#[test]
fn a_cast_takes_a_data_type_with_optional_sizes() {
    let d = ansi::dialect();
    let types = |source: &str| -> Vec<String> {
        parse(source, &d)
            .into_result()
            .expect(source)
            .syntax()
            .descendants()
            .filter(|node| node.kind() == SyntaxKind::DataType)
            .map(|node| node.text().to_string())
            .collect()
    };
    assert_eq!(types("SELECT a::int"), ["int"]);
    assert_eq!(types("SELECT a::numeric(10, 2)"), ["numeric(10, 2)"]);
    assert_eq!(types("SELECT a::s.mood"), ["s.mood"]);
    assert_eq!(types("SELECT a::int::text"), ["int", "text"]);
    // `::` still binds tighter than arithmetic.
    assert_eq!(grouping("a + b::int", &d), "(+ a (:: b int))");
    let error = first_error("SELECT a::numeric(x)", &d);
    assert_eq!(error.expected(), Some(&Expectation::TypeSize));
    let error = first_error("SELECT a::", &d);
    assert_eq!(
        error.expected(),
        Some(&Expectation::Name(
            chronicle_authoring::NamePosition::DataType
        ))
    );
}

#[test]
fn a_dialect_can_declare_a_three_operand_operator_and_a_typed_right_operand() {
    let ok = over_ansi("tern", ansi::dialect().lexical().clone())
        .non_reserved([Word::other("WITHIN"), Word::other("OF")])
        .operator_level(
            Level::new(
                name!("within"),
                Assoc::NonAssoc,
                [Operator::ternary(Word::other("WITHIN"), Word::other("OF"))],
            ),
            LevelPlacement::TighterThan(OperatorLevel::Comparison.into()),
        )
        .build()
        .unwrap();
    let root = parse("SELECT a WITHIN b OF c", &ok)
        .into_result()
        .unwrap()
        .syntax();
    assert!(
        root.descendants()
            .any(|n| n.kind() == SyntaxKind::TernaryExpression)
    );
    // An undeclared word in the continuation is rejected when the dialect is built.
    let bad = over_ansi("bad", ansi::dialect().lexical().clone())
        .operator_level(
            Level::new(
                name!("x"),
                Assoc::Left,
                [Operator::ternary(
                    Symbol::custom("+++").unwrap(),
                    Word::other("NOPE"),
                )],
            ),
            LevelPlacement::TighterThan(OperatorLevel::Comparison.into()),
        )
        .build();
    assert!(matches!(bad, Err(DialectError::UndeclaredWord { .. })));
}

// Core clauses from the spec.
