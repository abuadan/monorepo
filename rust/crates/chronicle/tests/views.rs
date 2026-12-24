//! The typed views (`chronicle-views`) over the trees ANSI's grammar builds. They are here because
//! `chronicle-views` sits below the dialects.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

mod tree {
    use chronicle::views::*;
    use chronicle::{SyntaxKind, parse};
    use chronicle_dialects::ansi;

    fn root(sql: &str) -> Root {
        let parse = parse(sql, &ansi::dialect()).into_result().unwrap();
        Root::cast(parse.syntax()).unwrap()
    }

    fn only_select(root: &Root) -> Select {
        let Some(Statement::Query(query)) = root.statements().next() else {
            panic!("expected a query statement");
        };
        let Some(QueryBody::Select(select)) = query.body() else {
            panic!("expected a select");
        };
        select
    }

    #[test]
    fn a_select_is_walked_by_type() {
        let root = root("SELECT a, b + 1 AS c FROM s.t AS x WHERE a > 2");
        let select = only_select(&root);
        let items: Vec<_> = select.select_list().unwrap().items().collect();
        assert_eq!(items.len(), 2);
        assert_eq!(
            items[1]
                .alias()
                .and_then(|a| a.name())
                .and_then(|n| n.text()),
            Some("c".to_owned())
        );
        let Some(Operand::Expr(Expr::Binary(sum))) = items[1].expr() else {
            panic!("expected a binary expression");
        };
        let operators: Vec<_> = sum.operators().map(|o| o.text()).collect();
        assert_eq!(operators, ["+"]);
        let operands: Vec<_> = sum.operands().collect();
        assert!(matches!(
            operands.as_slice(),
            [Operand::Expr(Expr::Column(_)), Operand::Literal(_)]
        ));

        let table = select.from_clause().unwrap().tables().next().unwrap();
        let segments: Vec<_> = table
            .path()
            .unwrap()
            .segments()
            .filter_map(|s| s.text())
            .collect();
        assert_eq!(segments, ["s", "t"]);
        assert!(select.where_clause().is_some());
        assert!(select.limit_clause().is_none());
    }

    #[test]
    fn set_operations_and_ctes_are_typed() {
        let root = root("WITH c(x) AS (SELECT 1) SELECT x FROM c UNION SELECT 2");
        let Some(Statement::Query(query)) = root.statements().next() else {
            panic!()
        };
        let cte = query.with_clause().unwrap().ctes().next().unwrap();
        assert_eq!(cte.name().and_then(|n| n.text()), Some("c".to_owned()));
        assert_eq!(cte.columns().unwrap().names().count(), 1);
        let Some(QueryBody::Set(set)) = query.body() else {
            panic!("expected a set operation");
        };
        let operators: Vec<_> = set.operators().map(|o| o.text()).collect();
        assert_eq!(operators, ["UNION"]);
        let operands: Vec<_> = set.operands().collect();
        assert!(matches!(
            operands.as_slice(),
            [QueryBody::Select(_), QueryBody::Select(_)]
        ));
    }

    /// The only expression of `SELECT <expression>`.
    fn only_expression(sql: &str) -> Option<Operand> {
        let root = root(sql);
        let select = only_select(&root);
        let item = select.select_list()?.items().next()?;
        item.expr()
    }

    #[test]
    fn a_literal_word_is_an_expression_of_its_own_kind() {
        let of = |word: &str| only_expression(&format!("SELECT {word}"));
        assert!(matches!(of("null"), Some(Operand::Expr(Expr::Null(_)))));
        assert!(matches!(of("true"), Some(Operand::Expr(Expr::True(_)))));
        assert!(matches!(of("false"), Some(Operand::Expr(Expr::False(_)))));
        assert!(matches!(
            of("current_date"),
            Some(Operand::Expr(Expr::BareCall(_)))
        ));
    }

    #[test]
    fn a_chain_is_one_binary_expression_with_every_operand_and_operator_in_order() {
        let Some(Operand::Expr(Expr::Binary(chain))) =
            only_expression("SELECT a + 1 - b IS DISTINCT FROM c")
        else {
            panic!("expected a binary expression");
        };
        // `IS DISTINCT FROM` binds looser, so the `+ -` chain is its first operand.
        let operators: Vec<_> = chain.operators().map(|o| o.text()).collect();
        assert_eq!(operators, ["IS DISTINCT FROM"]);
        let operands: Vec<_> = chain.operands().collect();
        let [
            Operand::Expr(Expr::Binary(sum)),
            Operand::Expr(Expr::Column(_)),
        ] = operands.as_slice()
        else {
            panic!("expected the sum and a column: {operands:?}");
        };
        let operators: Vec<_> = sum.operators().map(|o| o.text()).collect();
        assert_eq!(operators, ["+", "-"]);
        let operands: Vec<_> = sum.operands().collect();
        assert!(matches!(
            operands.as_slice(),
            [
                Operand::Expr(Expr::Column(_)),
                Operand::Literal(_),
                Operand::Expr(Expr::Column(_))
            ]
        ));
    }

    #[test]
    fn an_operator_beside_a_data_type_is_kept() {
        // A data type is a part of the node but not an operand.
        let Some(Operand::Expr(Expr::Binary(binary))) = only_expression("SELECT x::int") else {
            panic!("expected a binary expression");
        };
        let operators: Vec<_> = binary.operators().map(|o| o.text()).collect();
        assert_eq!(operators, ["::"]);
        assert_eq!(binary.operands().count(), 1);
    }

    #[test]
    fn a_subquery_in_an_expression_is_an_operand_that_gives_its_query() {
        for (sql, operator, at) in [
            ("SELECT x IN (SELECT 1)", "IN", 1),
            ("SELECT x NOT IN (SELECT 1)", "NOT IN", 1),
            ("SELECT (SELECT 1) + 1", "+", 0),
        ] {
            let Some(Operand::Expr(Expr::Binary(binary))) = only_expression(sql) else {
                panic!("expected a binary expression: {sql}");
            };
            let operators: Vec<_> = binary.operators().map(|o| o.text()).collect();
            assert_eq!(operators, [operator], "{sql}");
            let operands: Vec<_> = binary.operands().collect();
            assert_eq!(operands.len(), 2, "{sql}");
            let Operand::Expr(Expr::Subquery(subquery)) = &operands[at] else {
                panic!("expected a subquery: {sql}: {operands:?}");
            };
            assert!(
                matches!(
                    subquery.query().and_then(|query| query.body()),
                    Some(QueryBody::Select(_))
                ),
                "{sql}"
            );
        }
    }

    #[test]
    fn a_chain_of_set_operations_is_one_node_with_every_operand_and_operator_in_order() {
        let root = root("SELECT 1 UNION SELECT 2 EXCEPT ALL SELECT 3");
        let Some(Statement::Query(query)) = root.statements().next() else {
            panic!()
        };
        let Some(QueryBody::Set(set)) = query.body() else {
            panic!("expected a set operation");
        };
        let operators: Vec<_> = set.operators().map(|o| o.text()).collect();
        assert_eq!(operators, ["UNION", "EXCEPT ALL"]);
        assert_eq!(set.operands().count(), 3);
        assert!(
            set.operands()
                .all(|operand| matches!(operand, QueryBody::Select(_)))
        );
    }

    #[test]
    fn statements_include_the_ones_a_dialect_declares_and_other_kinds_are_kept() {
        let root = root("CREATE TABLE t AS SELECT 1; SELECT 2");
        let statements: Vec<_> = root.statements().collect();
        assert!(matches!(statements[0], Statement::Create(_)));
        assert!(matches!(statements[1], Statement::Query(_)));
        let Statement::Create(create) = &statements[0] else {
            unreachable!()
        };
        let defined: Vec<_> = create
            .path()
            .unwrap()
            .defined_segments()
            .filter_map(|n| n.text())
            .collect();
        assert_eq!(defined, ["t"]);
        // A node of a kind this crate has no type for is kept, not dropped.
        assert!(Statement::can_cast(SyntaxKind::from_raw(
            SyntaxKind::CORE_END
        )));
        assert!(!Statement::can_cast(SyntaxKind::Select));
    }

    #[test]
    fn a_node_of_the_wrong_kind_does_not_cast() {
        let root = root("SELECT 1");
        assert!(Select::cast(root.syntax().clone()).is_none());
        assert!(Root::cast(root.syntax().clone()).is_some());
    }
}

mod data_types {
    use chronicle::parse;
    use chronicle::views::*;
    use chronicle::{
        DataType as Logical, DecimalSize, Dialect, FloatWidth, IntWidth, TextRange, TimeZone,
    };
    use chronicle_dialects::{ansi, sqlite};

    fn decimal(precision: u32, scale: Option<u32>) -> Logical {
        Logical::Decimal(Some(DecimalSize { precision, scale }))
    }

    /// The logical type of the first `DataType` node in `CAST(a AS <ty>)`.
    fn logical_of(ty: &str) -> Logical {
        logical_in(ty, &ansi::dialect())
    }

    fn logical_in(ty: &str, dialect: &Dialect) -> Logical {
        read(ty, dialect).unwrap()
    }

    fn read(ty: &str, dialect: &Dialect) -> Result<Logical, DataTypeError> {
        let sql = format!("SELECT CAST(a AS {ty})");
        let tree = parse(&sql, dialect).into_result().unwrap().syntax();
        let node = tree
            .descendants()
            .find_map(DataType::cast)
            .expect("a data type");
        node.logical(dialect.type_spellings())
    }

    #[test]
    fn spellings_map_to_logical_types() {
        assert_eq!(logical_of("bigint"), Logical::Int(IntWidth::W64));
        assert_eq!(
            logical_of("DOUBLE PRECISION"),
            Logical::Float(FloatWidth::W64)
        );
        assert_eq!(logical_of("numeric(10, 2)"), decimal(10, Some(2)));
        assert_eq!(
            logical_of("varchar(20)"),
            Logical::String { max_len: Some(20) }
        );
        assert_eq!(
            logical_of("timestamp with time zone"),
            Logical::Timestamp {
                time_zone: TimeZone::With
            }
        );
    }

    #[test]
    fn a_decimal_holds_the_sizes_that_are_written() {
        for dialect in [ansi::dialect(), sqlite::dialect()] {
            assert_eq!(logical_in("NUMERIC", &dialect), Logical::Decimal(None));
            assert_eq!(logical_in("NUMERIC(10)", &dialect), decimal(10, None));
            assert_eq!(logical_in("NUMERIC(10, 0)", &dialect), decimal(10, Some(0)));
        }
    }

    #[test]
    fn a_timestamp_says_whether_it_has_a_time_zone() {
        for dialect in [ansi::dialect(), sqlite::dialect()] {
            for (ty, time_zone) in [
                ("TIMESTAMP", TimeZone::Without),
                ("TIMESTAMP WITH TIME ZONE", TimeZone::With),
            ] {
                assert_eq!(logical_in(ty, &dialect), Logical::Timestamp { time_zone });
            }
        }
    }

    #[test]
    fn sizes_are_read_in_every_form_a_dialect_writes_whole_numbers_in() {
        assert_eq!(logical_of("NUMERIC(1_0,2)"), decimal(10, Some(2)));
        assert_eq!(logical_of("NUMERIC(0b1010, 0o2)"), decimal(10, Some(2)));
        assert_eq!(logical_of("NUMERIC(0x10, 0X_f)"), decimal(16, Some(15)));
        assert_eq!(
            logical_in("NUMERIC(0x10, 0Xf)", &sqlite::dialect()),
            decimal(16, Some(15))
        );
        assert_eq!(
            logical_of("VARCHAR(2_0)"),
            Logical::String { max_len: Some(20) }
        );
    }

    /// The error of `ty`, with the part of `ty` it points at and where that begins.
    #[track_caller]
    fn fails(ty: &str, kind: DataTypeErrorKind, at: usize, text: &str) {
        let error = read(ty, &ansi::dialect()).expect_err(ty);
        let start = "SELECT CAST(a AS ".len() + at;
        let span = TextRange::at(start.try_into().unwrap(), text.len().try_into().unwrap());
        assert_eq!((error.kind(), error.span()), (kind, span), "{ty}");
        assert_eq!(&ty[at..at + text.len()], text);
    }

    #[test]
    fn a_size_that_cannot_be_read_is_an_error_at_that_size() {
        use DataTypeErrorKind::{SizeNotWhole, SizeTooLarge, TooManySizes};
        fails("NUMERIC(10, 1.5)", SizeNotWhole, 12, "1.5");
        fails("NUMERIC(1e1)", SizeNotWhole, 8, "1e1");
        fails("VARCHAR(10K)", SizeNotWhole, 8, "10K");
        let max = u64::from(u32::MAX);
        fails("NUMERIC(4294967296)", SizeTooLarge { max }, 8, "4294967296");
        let max = u64::MAX;
        fails(
            "VARCHAR(18446744073709551616)",
            SizeTooLarge { max },
            8,
            "18446744073709551616",
        );
        fails("VARCHAR(10, 2)", TooManySizes { max: 1 }, 12, "2");
        fails("ARRAY<STRUCT<a INT, b CHAR(.5)>>", SizeNotWhole, 27, ".5");
        fails("CHAR(1.5)[]", SizeNotWhole, 5, "1.5");
    }

    #[test]
    fn a_type_that_does_not_say_what_it_holds_is_an_error_where_that_belongs() {
        use DataTypeErrorKind::{MissingElementType, MissingFields};
        fails("ARRAY", MissingElementType, 5, "");
        fails("STRUCT", MissingFields, 6, "");
        fails("ARRAY<ARRAY >", MissingElementType, 11, "");
    }

    #[test]
    fn nested_types_and_unknown_names_are_kept() {
        assert_eq!(
            logical_of("ARRAY<STRUCT<id BIGINT, DOUBLE PRECISION>>").to_string(),
            "array<struct<id int64, float64>>"
        );
        assert_eq!(
            logical_of("my_schema.money"),
            Logical::Other("MY_SCHEMA.MONEY".into())
        );
    }
}

mod windows {
    use chronicle::parse;
    use chronicle::views::*;
    use chronicle_dialects::ansi;

    #[test]
    fn windows_are_walked_by_type() {
        let parse = parse("SELECT sum(a) OVER (PARTITION BY b ORDER BY c ROWS UNBOUNDED PRECEDING) FROM t WINDOW w AS (ORDER BY a)", &ansi::dialect())
        .into_result()
        .unwrap();
        let root = Root::cast(parse.syntax()).unwrap();
        let Some(Statement::Query(query)) = root.statements().next() else {
            panic!()
        };
        let Some(QueryBody::Select(select)) = query.body() else {
            panic!()
        };
        let item = select.select_list().unwrap().items().next().unwrap();
        let Some(Operand::Expr(Expr::WindowCall(call))) = item.expr() else {
            panic!("expected a window call");
        };
        assert!(matches!(
            call.function(),
            Some(Operand::Expr(Expr::Call(_)))
        ));
        let spec = call.spec().unwrap();
        assert!(spec.order_by().is_some() && spec.frame().is_some());
        let named = select.window_clause().unwrap().windows().next().unwrap();
        assert_eq!(named.name().and_then(|n| n.text()), Some("w".to_owned()));
    }
}

mod statements {
    use chronicle::parse;
    use chronicle::views::*;
    use chronicle::{DataType as Logical, IntWidth};
    use chronicle_dialects::ansi;

    fn statements(sql: &str) -> Vec<Statement> {
        let parse = parse(sql, &ansi::dialect()).into_result().unwrap();
        Root::cast(parse.syntax()).unwrap().statements().collect()
    }

    #[test]
    fn create_kind_tells_tables_from_views() {
        let kinds: Vec<_> = statements(
            "CREATE TABLE t (a int); CREATE TEMP TABLE IF NOT EXISTS t (a int); \
             CREATE VIEW v AS SELECT 1; CREATE OR REPLACE TEMP VIEW v AS SELECT 1",
        )
        .iter()
        .map(|s| match s {
            Statement::Create(c) => c.kind(),
            _ => None,
        })
        .collect();
        use CreateKind::{Table, View};
        assert_eq!(kinds, [Some(Table), Some(Table), Some(View), Some(View)]);
    }

    #[test]
    fn dml_and_ddl_are_typed() {
        let all = statements(
            "CREATE TABLE s.t (id BIGINT NOT NULL, n TEXT); INSERT INTO t (a) VALUES (1); \
             UPDATE t SET a = b + 1 WHERE a = 2; DELETE FROM t; DROP TABLE t",
        );
        let Statement::Create(create) = &all[0] else {
            panic!()
        };
        let columns: Vec<_> = create.columns().collect();
        assert_eq!(columns.len(), 2);
        assert_eq!(
            columns[0]
                .data_type()
                .unwrap()
                .logical(ansi::dialect().type_spellings()),
            Ok(Logical::Int(IntWidth::W64))
        );
        assert_eq!(columns[0].constraints().count(), 1);
        let Statement::Insert(insert) = &all[1] else {
            panic!()
        };
        assert!(insert.table().is_some() && insert.values().is_some());
        let Statement::Update(update) = &all[2] else {
            panic!()
        };
        let assignment = update.set_clause().unwrap().assignments().next().unwrap();
        assert!(assignment.target().is_some());
        assert!(matches!(
            assignment.value(),
            Some(Operand::Expr(Expr::Binary(_)))
        ));
        assert!(update.where_clause().is_some());
        assert!(matches!(all[3], Statement::Delete(_)));
        let Statement::Drop(drop) = &all[4] else {
            panic!()
        };
        assert_eq!(drop.targets().count(), 1);
    }
}

mod array_suffixes {
    use chronicle::parse;
    use chronicle::views::*;
    use chronicle::{DataType as Logical, IntWidth};
    use chronicle_dialects::ansi;

    #[test]
    fn a_bracket_suffix_is_an_array_of_the_type_before_it() {
        let dialect = ansi::dialect();
        let tree = parse("SELECT CAST(a AS bigint[][])", &dialect)
            .into_result()
            .unwrap()
            .syntax();
        let ty = tree.descendants().find_map(DataType::cast).unwrap();
        let once = Logical::array_of(Logical::Int(IntWidth::W64));
        assert_eq!(
            ty.logical(dialect.type_spellings()),
            Ok(Logical::array_of(once))
        );
    }
}

/// SQLite's types take signed sizes, which no logical type holds below zero.
mod signed_sizes {
    use chronicle::parse;
    use chronicle::views::*;
    use chronicle::{DataType as Logical, DecimalSize, TextRange, TextSize};
    use chronicle_dialects::sqlite;

    fn logical(ty: &str) -> Result<Logical, (DataTypeErrorKind, TextRange)> {
        let dialect = sqlite::dialect();
        let source = format!("SELECT CAST(a AS {ty})");
        let tree = parse(&source, &dialect).into_result().unwrap().syntax();
        let ty = tree.descendants().find_map(DataType::cast).unwrap();
        ty.logical(dialect.type_spellings())
            .map_err(|error| (error.kind(), error.span()))
    }

    #[test]
    fn a_whole_size_below_zero_is_called_that() {
        for (ty, message) in [
            ("varchar(-5)", "a type size cannot be below zero"),
            ("decimal(10, - 2)", "a type size cannot be below zero"),
            ("varchar(-1.5)", "a type size must be a whole number"),
        ] {
            let source = format!("SELECT CAST(a AS {ty})");
            let dialect = sqlite::dialect();
            let tree = parse(&source, &dialect).into_result().unwrap().syntax();
            let ty = tree.descendants().find_map(DataType::cast).unwrap();
            let error = ty.logical(dialect.type_spellings()).unwrap_err();
            assert_eq!(error.to_string(), message, "{source}");
        }
    }

    #[test]
    fn a_size_below_zero_is_no_size() {
        let below_zero = |start: u32, end: u32| {
            let span = TextRange::new(TextSize::from(start), TextSize::from(end));
            Err((DataTypeErrorKind::SizeBelowZero, span))
        };
        assert_eq!(logical("varchar(-5)"), below_zero(25, 27));
        assert_eq!(logical("decimal(10, - 2)"), below_zero(29, 32));
        assert_eq!(
            logical("varchar(+5)"),
            Ok(Logical::String { max_len: Some(5) })
        );
        assert_eq!(
            logical("decimal(+10, 2)"),
            Ok(Logical::Decimal(Some(DecimalSize {
                precision: 10,
                scale: Some(2),
            })))
        );
    }
}

mod sort_items {
    use chronicle::parse;
    use chronicle::views::*;
    use chronicle_dialects::ansi;

    fn first_select(sql: &str) -> chronicle::views::Select {
        let parse = parse(sql, &ansi::dialect()).into_result().unwrap();
        let root = Root::cast(parse.syntax()).unwrap();
        let Some(Statement::Query(query)) = root.statements().next() else {
            panic!("expected a query");
        };
        let Some(chronicle::views::QueryBody::Select(select)) = query.body() else {
            panic!("expected a select");
        };
        select
    }

    #[test]
    fn sort_items_report_direction_and_nulls() {
        let select =
            first_select("SELECT a FROM t ORDER BY a DESC NULLS FIRST, b, c ASC NULLS LAST");
        let items: Vec<SortItem> = children(
            select
                .syntax()
                .children()
                .find(|node| chronicle::views::OrderByClause::can_cast(node.kind()))
                .as_ref()
                .unwrap(),
        )
        .collect();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].direction(), Some(SortDirection::Descending));
        assert_eq!(items[0].nulls(), Some(NullsPlacement::First));
        assert_eq!(items[1].direction(), None);
        assert_eq!(items[1].nulls(), None);
        assert_eq!(items[2].direction(), Some(SortDirection::Ascending));
        assert_eq!(items[2].nulls(), Some(NullsPlacement::Last));
        assert!(items[0].expr().is_some());
    }

    #[test]
    fn case_branches_and_join_conditions_are_typed() {
        let select = first_select(
            "SELECT CASE WHEN a THEN 1 WHEN b THEN 2 END FROM t JOIN u USING (k, j) JOIN v ON t.a = v.a",
        );
        let syntax = select.syntax().clone();
        let branches: Vec<WhenBranch> = syntax.descendants().filter_map(WhenBranch::cast).collect();
        assert_eq!(branches.len(), 2);
        assert!(branches[0].condition().is_some() && branches[0].result().is_some());
        let using: Vec<JoinUsing> = syntax.descendants().filter_map(JoinUsing::cast).collect();
        assert_eq!(using.len(), 1);
        assert_eq!(using[0].columns().count(), 2);
        let on: Vec<JoinOn> = syntax.descendants().filter_map(JoinOn::cast).collect();
        assert_eq!(on.len(), 1);
        assert!(on[0].condition().is_some());
    }
}

mod operators {
    use chronicle::parse;
    use chronicle::views::*;
    use chronicle_dialects::ansi;

    /// The first node of kind `N` in `SELECT <expr>`, from the outside in.
    fn first<N: AstNode>(expr: &str) -> N {
        let parsed = parse(&format!("SELECT {expr}"), &ansi::dialect());
        let root = parsed.into_result().expect(expr).syntax();
        root.descendants().find_map(N::cast).expect(expr)
    }

    #[test]
    fn a_postfix_expression_gives_its_whole_operator() {
        for (expr, operator) in [
            ("a IS NULL", "IS NULL"),
            ("1 is not null", "is not null"),
            ("a IS /* c */ NOT\n TRUE", "IS NOT TRUE"),
            ("(a + 1) IS NULL", "IS NULL"),
            // The outer of two.
            ("a IS NULL IS NOT NULL", "IS NOT NULL"),
        ] {
            let postfix: PostfixExpr = first(expr);
            let written = postfix.operator().expect(expr);
            assert_eq!(written.text(), operator, "{expr}");
            assert_eq!(written.tokens().len(), operator.split(' ').count());
        }
    }

    #[test]
    fn a_ternary_expression_gives_both_its_operators_in_order() {
        for (expr, operators) in [
            ("a BETWEEN 1 AND 2", ["BETWEEN", "AND"]),
            ("a NOT BETWEEN b AND c + 1", ["NOT BETWEEN", "AND"]),
            ("a LIKE 'x' ESCAPE '!'", ["LIKE", "ESCAPE"]),
            ("a NOT LIKE b /* c */ ESCAPE '!'", ["NOT LIKE", "ESCAPE"]),
        ] {
            let ternary: TernaryExpr = first(expr);
            let written: Vec<_> = ternary.operators().map(|o| o.text()).collect();
            assert_eq!(written, operators, "{expr}");
            assert_eq!(ternary.operands().count(), 3, "{expr}");
        }
    }
}
