//! Queries and expressions, and the visitors over them.

use super::*;

fn query_in(sql: &str, syntax: &Dialect) -> Query {
    let parsed = parse(sql, syntax);
    assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
    match lower(&parsed, ansi::dialect().name_rules(), a_file()).as_slice() {
        [Statement::Query(query)] => (**query).clone(),
        other => panic!("{sql}: {other:?}"),
    }
}

fn query(sql: &str) -> Query {
    query_in(sql, &ansi::dialect())
}

fn select(sql: &str) -> Select {
    select_of(query(sql))
}

fn select_of(query: Query) -> Select {
    match query.body {
        QueryBody::Select(select) => *select,
        other => panic!("{other:?}"),
    }
}

/// The expression `text` as the only select item.
fn expr(text: &str) -> Expr {
    let select = select(&format!("SELECT {text}"));
    match select.items.value.as_slice() {
        [SelectItem::Expr { expr, alias: None }] => expr.clone(),
        other => panic!("{text}: {other:?}"),
    }
}

fn hash_of<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn at<'a>(sql: &'a str, loc: &Loc) -> &'a str {
    &sql[usize::from(loc.0.range.start())..usize::from(loc.0.range.end())]
}

/// Every column's text, in the order the visitor finds them.
fn columns(query: &Query) -> Vec<String> {
    struct Columns(Vec<String>);
    impl Visit for Columns {
        fn visit_column(&mut self, column: &ObjectName) {
            let parts: Vec<&str> = column.parts().map(|p| p.value.as_str()).collect();
            self.0.push(parts.join("."));
        }
    }
    let mut found = Columns(Vec::new());
    found.visit_query(query);
    found.0
}

/// Every part lowering kept as not checked.
fn parts_not_checked(query: &Query) -> usize {
    struct Count(usize);
    impl Visit for Count {
        fn visit_not_checked(&mut self, _: &NotChecked) {
            self.0 += 1;
        }
    }
    let mut count = Count(0);
    count.visit_query(query);
    count.0
}

/// ANSI with `* EXCEPT (a) REPLACE (b + 1 AS b)`, which no built-in dialect declares yet.
fn with_wildcards() -> Dialect {
    let bracketed = |list| {
        spec::seq([
            spec::symbol(Symbol::LParen),
            list,
            spec::symbol(Symbol::RParen),
        ])
    };
    let except = spec::node(
        NodeRef::Role(Role::WildcardExcept),
        spec::seq([
            spec::word(Keyword::Except),
            bracketed(spec::list(spec::name(), Symbol::Comma)),
        ]),
    );
    let replace = spec::node(
        NodeRef::Role(Role::WildcardReplace),
        spec::seq([
            spec::word(Word::other("REPLACE")),
            bracketed(spec::list(
                spec::seq([spec::expr(), spec::word(Keyword::As), spec::name()]),
                Symbol::Comma,
            )),
        ]),
    );
    over_ansi("wildcards", ansi::dialect().lexical().clone())
        .non_reserved([Word::other("REPLACE")])
        .expression_form(FormSpec::new(
            name!("wildcard"),
            NodeRef::Role(Role::Wildcard),
            spec::seq([
                spec::symbol(Symbol::Star),
                spec::one_of([spec::seq([except, spec::opt(replace.clone())]), replace]),
            ]),
        ))
        .build()
        .unwrap()
}

#[test]
fn the_same_expression_in_two_clauses_is_equal() {
    let select = select("SELECT a + b, count(*) FROM t GROUP BY (a  +/* c */ b)");
    let [SelectItem::Expr { expr, .. }, _] = select.items.value.as_slice() else {
        panic!("{select:?}");
    };
    let [key] = select.group_by.as_ref().unwrap().value.as_slice() else {
        panic!("{select:?}");
    };
    assert_eq!(expr, key);
    assert_eq!(hash_of(expr), hash_of(key));
    assert_ne!(expr.loc.0, key.loc.0);
}

#[test]
fn written_equality_ignores_spacing_and_redundant_parentheses_only() {
    for (one, other) in [
        ("a + b", "a+b"),
        ("a + b", "((a) + (b))"),
        ("a + b - c", "(a + b) - c"),
        ("a + b - c + d", "((a + b) - c) + d"),
        ("a + b * c", "a + (b * c)"),
        ("a AND b AND c", "(a AND b) AND c"),
        ("a is not null", "(a) IS  NOT NULL"),
        ("x IN (1, 2)", "(x) in ((1), 2)"),
        (
            "CAST(a AS numeric(10,2))",
            "cast((a) as numeric ( 10 , 2 ))",
        ),
    ] {
        assert_eq!(expr(one), expr(other), "{one} and {other}");
        assert_eq!(hash_of(&expr(one)), hash_of(&expr(other)), "{one}");
    }
    for (one, other) in [
        ("a - b - c", "a - (b - c)"),
        ("a + b * c", "(a + b) * c"),
        ("a + b", "b + a"),
        ("a", "t.a"),
        ("a", "\"a\""),
        ("CAST(a AS int)", "a::int"),
        ("(a, b)", "(b, a)"),
        ("a IN (1)", "a NOT IN (1)"),
        ("f(a)", "f(DISTINCT a)"),
    ] {
        assert_ne!(expr(one), expr(other), "{one} and {other}");
    }
}

#[test]
fn a_chain_of_operators_is_flat_and_names_each_operation() {
    let ExprKind::Binary(chain) = expr("a + b - 1 || c").kind else {
        panic!("not a chain");
    };
    // `||` may stand on a level of its own; every operand is reached either way.
    let found = columns(&query("SELECT a + b - 1 || c"));
    assert_eq!(found, ["a", "b", "c"]);
    assert_eq!(chain.operands().count(), chain.operators().count() + 1);

    let ExprKind::Binary(chain) = expr("a + b - 1 + d").kind else {
        panic!("not a chain");
    };
    let operators: Vec<&BinaryOp> = chain.operators().collect();
    assert_eq!(
        operators,
        [&BinaryOp::Add, &BinaryOp::Subtract, &BinaryOp::Add]
    );
}

#[test]
fn every_core_expression_has_a_place() {
    for text in [
        "1",
        "'x'",
        "U&'x' UESCAPE '!'",
        "-a",
        "NOT a",
        "a % 2",
        "a = b AND c < d OR e >= 1",
        "a IS NULL",
        "a IS NOT UNKNOWN",
        "a IS DISTINCT FROM b",
        "a BETWEEN 1 AND 2",
        "a NOT LIKE 'x' ESCAPE '!'",
        "a LIKE 'x'",
        "a IN (SELECT 1)",
        "(SELECT 1)",
        "EXISTS (SELECT 1)",
        "a = ANY (SELECT 1)",
        "count(*)",
        "sum(DISTINCT s.a)",
        "now()",
        "trim(BOTH 'x' FROM a)",
        "sum(a) OVER w",
        "sum(a) OVER (PARTITION BY b, c ORDER BY d ROWS BETWEEN 1 PRECEDING AND CURRENT ROW)",
        "CAST(a AS int)",
        "a::numeric(10, 2)",
        "CASE a WHEN 1 THEN 2 ELSE 3 END",
        "CASE WHEN a THEN 1 END",
        "EXTRACT(year FROM a)",
        "INTERVAL '1' DAY",
        "DATE '2024-01-01'",
        "STRUCT(1 AS a, 2)",
        "(a, b)",
    ] {
        let sql = format!("SELECT {text}");
        assert_eq!(
            parts_not_checked(&query(&sql)),
            0,
            "{sql}: {:?}",
            expr(text)
        );
        assert_eq!(at(&sql, &expr(text).loc), text);
    }
}

/// `EXISTS` is known by its node, so a function that only has its name stays a call.
#[test]
fn a_function_named_exists_is_a_call() {
    for text in [
        "\"exists\"(SELECT 1)",
        "\"EXISTS\"(SELECT 1)",
        "s.exists(SELECT 1)",
    ] {
        assert!(matches!(expr(text).kind, ExprKind::Call(_)), "{text}");
    }
}

#[test]
fn expressions_keep_what_is_written() {
    assert!(matches!(
        expr("a IS NOT NULL").kind,
        ExprKind::Is {
            negated: true,
            test: IsTest::Null,
            ..
        }
    ));
    assert!(matches!(
        expr("a NOT BETWEEN 1 AND 2").kind,
        ExprKind::Between { negated: true, .. }
    ));
    let ExprKind::Cast {
        data_type, style, ..
    } = expr("a :: numeric( 10,2 )").kind
    else {
        panic!("not a cast");
    };
    assert_eq!(data_type.written, "NUMERIC(10, 2)");
    assert_eq!(style, CastStyle::DoubleColon);
    assert!(matches!(
        expr("EXISTS (SELECT 1)").kind,
        ExprKind::Exists(_)
    ));
    let ExprKind::Call(call) = expr("s.f(DISTINCT a, 1)").kind else {
        panic!("not a call");
    };
    assert_eq!(call.function.written, "s.f");
    assert_eq!(call.quantifier, Some(SetQuantifier::Distinct));
    assert_eq!(call.args.len(), 2);
    let ExprKind::WindowCall {
        over: Over::Spec(window),
        ..
    } = expr(
        "sum(a) OVER (PARTITION BY b ORDER BY c DESC NULLS LAST \
         ROWS BETWEEN UNBOUNDED PRECEDING AND 2 FOLLOWING)",
    )
    .kind
    else {
        panic!("not a window call");
    };
    assert_eq!(window.partition_by, [expr("b")]);
    assert_eq!(
        window.order_by,
        [SortItem {
            expr: expr("c"),
            direction: Some(SortDirection::Descending),
            nulls: Some(NullsPlacement::Last),
        }]
    );
    assert_eq!(
        window.frame,
        Some(WindowFrame {
            units: FrameUnits::Rows,
            start: FrameBound::Unbounded(FrameSide::Preceding),
            end: Some(FrameBound::Offset(
                Box::new(expr("2")),
                FrameSide::Following
            )),
        })
    );
}

#[test]
fn every_clause_of_a_select_has_a_place_at_its_own_location() {
    let sql = "SELECT DISTINCT a AS x, t.b FROM t WHERE a > 1 GROUP BY a, b HAVING count(*) > 1 \
               WINDOW w AS (ORDER BY a) ORDER BY a DESC NULLS FIRST, b LIMIT 5 OFFSET 2";
    let query = query(sql);
    assert_eq!(parts_not_checked(&query), 0);
    let order_by = query.order_by.as_ref().unwrap();
    assert_eq!(at(sql, &order_by.loc), "ORDER BY a DESC NULLS FIRST, b");
    assert_eq!(order_by.value[0].nulls, Some(NullsPlacement::First));
    assert_eq!(order_by.value[1].direction, None);
    let limit = query.limit.as_ref().unwrap();
    assert_eq!(
        limit.rows,
        RowRange::OffsetAndCount {
            offset: Box::new(expr("2")),
            count: Box::new(expr("5")),
        }
    );

    let select = select_of(query.clone());
    let quantifier = select.quantifier.unwrap();
    assert_eq!(quantifier.value, SelectQuantifier::Distinct);
    assert_eq!(at(sql, &quantifier.loc), "DISTINCT");
    let SelectItem::Expr {
        alias: Some(alias), ..
    } = &select.items.value[0]
    else {
        panic!("{:?}", select.items);
    };
    assert_eq!(alias.value, "x");
    let filter = select.where_clause.unwrap();
    assert_eq!(filter.value, expr("a > 1"));
    assert_eq!(at(sql, &filter.loc), "WHERE a > 1");
    assert_eq!(select.group_by.unwrap().value, [expr("a"), expr("b")]);
    assert_eq!(select.having.unwrap().value, expr("count(*) > 1"));
    let windows = select.windows.unwrap();
    assert_eq!(windows.value[0].name.value, "w");
    assert_eq!(at(sql, &windows.loc), "WINDOW w AS (ORDER BY a)");
}

#[test]
fn a_join_keeps_its_kind_its_condition_and_its_place_in_from() {
    let select = select(
        "SELECT 1 FROM a x LEFT OUTER JOIN b ON x.i = b.i NATURAL JOIN c CROSS JOIN d, \
         e FULL JOIN f USING (i, j)",
    );
    let shape: Vec<Vec<(bool, JoinKind)>> = select
        .from
        .iter()
        .map(|item| {
            item.joins
                .iter()
                .map(|join| (join.natural, join.kind.clone()))
                .collect()
        })
        .collect();
    assert_eq!(
        shape,
        [
            vec![
                (false, JoinKind::Left),
                (true, JoinKind::Inner),
                (false, JoinKind::Cross)
            ],
            vec![(false, JoinKind::Full)]
        ]
    );
    assert_eq!(
        select.from[0].table.alias.as_ref().unwrap().value.value,
        "x"
    );
    assert_eq!(
        select.from[0].joins[0].condition,
        Some(JoinCondition::On(expr("x.i = b.i")))
    );
    let Some(JoinCondition::Using(names)) = &select.from[1].joins[0].condition else {
        panic!("{:?}", select.from[1]);
    };
    let names: Vec<&str> = names.iter().map(|name| name.value.as_str()).collect();
    assert_eq!(names, ["i", "j"]);
}

#[test]
fn a_with_clause_keeps_each_expression() {
    let query = query(
        "WITH RECURSIVE c (a, b) AS NOT MATERIALIZED (SELECT 1, 2), d AS (SELECT 3) SELECT 4",
    );
    let with = query.with.unwrap();
    assert!(with.recursive);
    let [c, d] = with.ctes.as_slice() else {
        panic!("{with:?}");
    };
    assert_eq!(c.columns.len(), 2);
    assert_eq!(c.materialization, Some(Materialization::NotMaterialized));
    assert_eq!((d.name.value.as_str(), d.materialization), ("d", None));
}

#[test]
fn a_set_operation_is_flat_per_level_and_sorts_as_a_whole() {
    let sorted =
        query("SELECT 1 UNION ALL SELECT 2 EXCEPT SELECT 3 INTERSECT SELECT 4 ORDER BY 1 LIMIT 2");
    let QueryBody::SetOperation(chain) = &sorted.body else {
        panic!("{sorted:?}");
    };
    let operators: Vec<SetOperator> = chain.operators().cloned().collect();
    assert_eq!(
        operators,
        [
            SetOperator {
                kind: SetOperatorKind::Union,
                quantifier: Some(SetQuantifier::All)
            },
            SetOperator {
                kind: SetOperatorKind::Except,
                quantifier: None
            }
        ]
    );
    assert!(matches!(
        chain.operands().last(),
        Some(QueryBody::SetOperation(_))
    ));
    assert!(sorted.order_by.is_some());
    assert!(sorted.limit.is_some());

    // Redundant brackets change nothing; brackets around a sorted query keep it apart.
    assert_eq!(
        query("(SELECT 1 UNION SELECT 2) UNION (SELECT 3)"),
        query("SELECT 1 UNION SELECT 2 UNION SELECT 3")
    );
    assert_ne!(
        query("SELECT 1 EXCEPT (SELECT 2 EXCEPT SELECT 3)"),
        query("SELECT 1 EXCEPT SELECT 2 EXCEPT SELECT 3")
    );
    let inner = query("SELECT 1 UNION (SELECT 2 ORDER BY 1)");
    assert!(inner.order_by.is_none());
    let QueryBody::SetOperation(chain) = &inner.body else {
        panic!("{inner:?}");
    };
    let Some(QueryBody::Query(last)) = chain.operands().last() else {
        panic!("{inner:?}");
    };
    assert!(last.order_by.is_some());
}

#[test]
fn wildcards_keep_their_qualifier_and_exceptions() {
    let wildcard = |sql: &str| {
        let select = select_of(query_in(sql, &with_wildcards()));
        match select.items.value.into_iter().next() {
            Some(SelectItem::Wildcard(wildcard)) => wildcard,
            other => panic!("{sql}: {other:?}"),
        }
    };
    let names =
        |names: &[Ident]| -> Vec<String> { names.iter().map(|name| name.value.clone()).collect() };

    let plain = wildcard("SELECT * FROM t");
    assert_eq!(plain.qualifier, None);
    assert!(plain.except.is_empty() && plain.replace.is_empty());

    let qualified = wildcard("SELECT s.t.* FROM s.t");
    assert_eq!(qualified.qualifier.unwrap().written, "s.t");

    assert_eq!(names(&wildcard("SELECT * EXCEPT (a) FROM t").except), ["a"]);

    let both = wildcard("SELECT * EXCEPT (a, \"b\") REPLACE (c + 1 AS c, 'x' AS d) FROM t");
    assert_eq!(names(&both.except), ["a", "b"]);
    let [c, d] = both.replace.as_slice() else {
        panic!("{both:?}");
    };
    assert_eq!((&c.expr, c.column.value.as_str()), (&expr("c + 1"), "c"));
    assert_eq!((&d.expr, d.column.value.as_str()), (&expr("'x'"), "d"));

    assert!(wildcard("SELECT * REPLACE (1 AS a)").except.is_empty());
}

#[test]
fn a_visitor_renames_every_column_and_a_second_visit_finds_only_the_new_names() {
    struct Rename;
    impl VisitMut for Rename {
        fn visit_column(&mut self, column: &mut ObjectName) {
            column.name.value.push_str("_new");
        }
    }
    // A column in every place that holds an expression.
    let mut query = query(
        "WITH q AS (SELECT c1) \
         SELECT DISTINCT c2 + c3, f(t.c4), CASE c5 WHEN c6 THEN c7 ELSE c8 END, \
         sum(c9) OVER (PARTITION BY c10 ORDER BY c11 ROWS c12 PRECEDING), c13::int, \
         EXTRACT(year FROM c14), trim(BOTH c15 FROM c16), STRUCT(c17 AS s), (c18, c19) \
         FROM t JOIN u ON c20 = c21 JOIN (SELECT c22) v USING (k) \
         WHERE c23 IN (c24, 1) AND c25 IN (SELECT c26) AND c27 BETWEEN c28 AND c29 \
         AND c30 LIKE c31 AND EXISTS (SELECT c32) AND c33 IS NULL AND NOT c34 \
         GROUP BY c35 HAVING c36 WINDOW w AS (ORDER BY c37) \
         UNION SELECT c38 ORDER BY c39 LIMIT c40 OFFSET c41",
    );
    let before = columns(&query);
    let expected: Vec<String> = (1..=41)
        .map(|n| match n {
            4 => "t.c4".to_owned(),
            n => format!("c{n}"),
        })
        .collect();
    assert_eq!(before, expected);
    Rename.visit_query(&mut query);
    let renamed: Vec<String> = expected.iter().map(|name| format!("{name}_new")).collect();
    assert_eq!(columns(&query), renamed);
}

/// A type's words are keywords, whose case is layout; a type's name is a name, whose case counts.
#[test]
fn the_case_of_a_types_keywords_does_not_count() {
    assert_eq!(expr("CAST(x AS INT)"), expr("CAST(x AS int)"));
    assert_eq!(
        hash_of(&expr("CAST(x AS INT)")),
        hash_of(&expr("CAST(x AS int)"))
    );
    assert_ne!(expr("CAST(x AS Mood)"), expr("CAST(x AS mood)"));
    assert_ne!(
        expr("EXTRACT(year FROM a)"),
        expr("EXTRACT(YEAR FROM a)"),
        "the field is a name"
    );
}

/// Everything recursive over the AST: lowering, both visitors, equality, hashing, printing, drop.
fn exercise(sql: &str) {
    struct Nothing;
    impl VisitMut for Nothing {}
    let mut lowered = query(sql);
    assert_eq!(parts_not_checked(&lowered), 0);
    Nothing.visit_query(&mut lowered);
    let copy = lowered.clone();
    assert_eq!(copy, lowered);
    assert_eq!(hash_of(&copy), hash_of(&lowered));
    assert!(!format!("{lowered:?}").is_empty());
}

#[test]
fn a_long_chain_needs_no_deep_stack() {
    let terms = vec!["a"; 200_000].join(" + ");
    exercise(&format!("SELECT {terms}"));
    let selects = vec!["SELECT 1"; 20_000].join(" UNION ALL ");
    exercise(&selects);
}

#[test]
fn a_query_as_deep_as_the_parser_allows_lowers() {
    // The deepest nesting of each shape that still parses; the parser allows 256 levels.
    for (open, middle, close) in [
        ("(", "a", ")"),
        ("NOT ", "a", ""),
        ("f(", "a", ")"),
        ("a - (", "a", ")"),
        ("CASE WHEN a THEN ", "a", " END"),
        ("(SELECT ", "a", ")"),
        ("a IN (SELECT ", "a", ")"),
        ("(SELECT 1 FROM ", "t", " x)"),
        ("(SELECT 1 FROM t JOIN u ON ", "a", ")"),
        ("(SELECT 1 UNION SELECT 2 WHERE ", "a", ")"),
    ] {
        let nested = |depth: usize| {
            format!(
                "SELECT {}{middle}{}",
                open.repeat(depth),
                close.repeat(depth)
            )
        };
        let deepest = (1..=256)
            .rev()
            .find(|depth| parse(&nested(*depth), &ansi::dialect()).errors().is_empty())
            .unwrap();
        assert!(deepest > 10, "{open}: {deepest}");
        exercise(&nested(deepest));
    }
}

/// `SERIES n`: a query term only a dialect has.
#[derive(Debug)]
struct Series;

impl SyntaxHook for Series {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("SERIES"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&Terminal::Word(Word::other("SERIES")))?;
            p.expect(&Terminal::Literal)
        })
    }
}

/// A dialect's query term has no shape here, so wherever a query stands it is reported as dialect
/// syntax, not dropped.
#[test]
fn a_dialects_query_term_is_reported_wherever_a_query_stands() {
    struct Reasons(Vec<NotCheckedReason>);
    impl Visit for Reasons {
        fn visit_not_checked(&mut self, part: &NotChecked) {
            self.0.push(part.reason.clone());
        }
    }
    let syntax = over_ansi("series", ansi::dialect().lexical().clone())
        .reserve([Word::other("SERIES")])
        .query_term(Series)
        .build()
        .unwrap();
    for sql in [
        "SERIES 3",
        "(SERIES 3)",
        "SELECT a UNION SERIES 3",
        "SELECT (SERIES 3)",
        "SELECT a IN (SERIES 3)",
        "SELECT f(SERIES 3)",
        "SELECT a = ANY (SERIES 3)",
        "SELECT a FROM (SERIES 3) AS s",
        "WITH s AS (SERIES 3) SELECT a FROM s",
    ] {
        let parsed = parse(sql, &syntax);
        assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
        let mut found = Reasons(Vec::new());
        for statement in lower(&parsed, ansi::dialect().name_rules(), a_file()) {
            match statement {
                Statement::Query(query) => found.visit_query(&query),
                Statement::NotChecked(part) => found.visit_not_checked(&part),
                other => panic!("{sql}: {other:?}"),
            }
        }
        assert!(
            matches!(found.0.as_slice(), [NotCheckedReason::DialectSyntax { .. }]),
            "{sql}: {:?}",
            found.0
        );
    }
}

macro_rules! core_clause {
    ($name:ident, $word:literal, $kind:ident, |$p:ident| $body:expr) => {
        /// A dialect's clause that builds a core clause the `SELECT` already has.
        #[derive(Debug)]
        struct $name;

        impl SyntaxHook for $name {
            fn first_words(&self) -> FirstWords {
                FirstWords::word(Word::other($word))
            }

            fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
                p.wrap(SyntaxKind::$kind, |$p| {
                    $p.expect(&Terminal::Word(Word::other($word)))?;
                    $body
                })
            }
        }
    };
}

core_clause!(MoreItems, "ALSO", SelectList, |p| p
    .wrap(SyntaxKind::SelectItem, |p| p.expr()));
core_clause!(MoreTables, "BESIDE", FromClause, |p| p.table_reference());

/// The second of two clauses with one place is reported, and the first stays where it is.
#[test]
fn a_second_clause_of_one_kind_does_not_replace_the_first() {
    let syntax = over_ansi("twice", ansi::dialect().lexical().clone())
        .reserve(["ALSO", "BESIDE"].map(Word::other))
        .clause::<ansi::Select>(MoreItems, After(ansi::Having))
        .clause::<ansi::Select>(MoreTables, After(ansi::Having))
        .build()
        .unwrap();
    for (sql, second) in [
        ("SELECT a FROM t ALSO b", "ALSO b"),
        ("SELECT a FROM t BESIDE u", "BESIDE u"),
    ] {
        let select = select_of(query_in(sql, &syntax));
        assert_eq!(at(sql, &select.items.loc), "a", "{sql}");
        assert_eq!(select.from.len(), 1, "{sql}");
        let reported: Vec<&str> = select
            .not_checked
            .iter()
            .map(|part| at(sql, &part.loc))
            .collect();
        assert_eq!(reported, [second], "{sql}");
    }
}

/// `INTOX t`: a clause only a dialect has, which for all core analysis knows writes to `t`.
#[derive(Debug)]
struct IntoX;

impl SyntaxHook for IntoX {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("INTOX"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&Terminal::Word(Word::other("INTOX")))?;
            p.name_path(chronicle::spec::NamePosition::Table)
        })
    }
}

/// A part that is not read can write (D23), so a query holding one at any depth does not only read.
#[test]
fn a_query_with_a_part_that_is_not_checked_has_no_known_effect() {
    let syntax = over_ansi("unread", ansi::dialect().lexical().clone())
        .reserve(["SERIES", "INTOX"].map(Word::other))
        .query_term(Series)
        .clause::<ansi::Select>(IntoX, After(ansi::Having))
        .build()
        .unwrap();
    let effect = |sql: &str| {
        let parsed = parse(sql, &syntax);
        assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
        let statements = lower(&parsed, ansi::dialect().name_rules(), a_file());
        let [statement @ Statement::Query(_)] = statements.as_slice() else {
            panic!("{sql}: {statements:?}");
        };
        format!("{:?}", statement.effect())
    };
    for sql in [
        // A clause.
        "SELECT a FROM t INTOX u",
        // A query term.
        "(SERIES 3)",
        "SELECT a UNION SERIES 3",
        // Nested.
        "SELECT (SELECT a INTOX u)",
        "SELECT a FROM (SERIES 3) AS s",
        "WITH s AS (SERIES 3) SELECT a FROM s",
        "SELECT a UNION SELECT b WHERE c IN (SELECT d INTOX u)",
    ] {
        assert_eq!(effect(sql), "Unknown(NotChecked)", "{sql}");
    }
    for sql in [
        "SELECT a FROM t",
        "WITH s AS (SELECT 1) SELECT (SELECT a FROM s) FROM t UNION SELECT b ORDER BY 1",
    ] {
        assert_eq!(effect(sql), "Read", "{sql}");
    }
}

#[test]
fn the_words_of_an_expression_are_words_and_not_text() {
    let string = |written: &str| Literal {
        kind: LiteralKind::String,
        written: written.to_owned(),
        uescape: None,
    };
    let interval = |unit| ExprKind::Interval {
        value: string("'1'"),
        unit,
    };
    for (sql, expected) in [
        ("interval '1'", interval(None)),
        (
            "interval '1' day",
            interval(Some(IntervalUnit::Single(Keyword::Day.into()))),
        ),
        // `QUARTER` is a dialect's word: the standard does not have it.
        (
            "INTERVAL '1' year TO quarter",
            interval(Some(IntervalUnit::Range {
                from: Keyword::Year.into(),
                to: Word::other("QUARTER"),
            })),
        ),
        (
            "date '1'",
            ExprKind::TypedLiteral {
                type_name: Keyword::Date.into(),
                value: string("'1'"),
            },
        ),
        (
            "trim(both FROM a)",
            ExprKind::KeywordCall {
                function: Word::other("TRIM"),
                parts: vec![
                    CallPart::Keyword(Word::other("BOTH")),
                    CallPart::Keyword(Keyword::From.into()),
                    CallPart::Expr(expr("a")),
                ],
            },
        ),
    ] {
        assert_eq!(expr(sql).kind, expected, "{sql}");
    }
}

#[test]
fn an_offset_and_a_fetch_keep_what_they_state() {
    let fetch = |sql: &str| {
        let query = query(sql);
        assert_eq!(parts_not_checked(&query), 0, "{sql}");
        let fetch = query.fetch.unwrap();
        (fetch.rows, at(sql, &fetch.loc).to_owned())
    };
    let some = |sql: &str| Box::new(expr(sql));
    let first = |count, with_ties| FetchFirst { count, with_ties };
    for (clause, rows) in [
        ("OFFSET 2 ROWS", RowRange::Offset(some("2"))),
        ("FETCH FIRST ROW ONLY", RowRange::Count(first(None, false))),
        (
            "FETCH NEXT ROWS WITH TIES",
            RowRange::Count(first(None, true)),
        ),
        (
            "FETCH FIRST 5 ROWS ONLY",
            RowRange::Count(first(Some(FetchCount::Rows(some("5"))), false)),
        ),
        (
            "OFFSET 1 ROW FETCH NEXT 10 PERCENT ROWS WITH TIES",
            RowRange::OffsetAndCount {
                offset: some("1"),
                count: first(Some(FetchCount::Percent(some("10"))), true),
            },
        ),
    ] {
        // On the query, also after a set operation and after brackets.
        for before in ["SELECT a FROM t", "SELECT 1 UNION SELECT 2", "(SELECT 1)"] {
            let sql = format!("{before} {clause}");
            let expected = (rows.clone(), clause.to_owned());
            assert_eq!(fetch(&sql), expected, "{sql}");
        }
    }
    // In brackets it stays with the query it cuts.
    let nested = query("(SELECT 1 FETCH FIRST ROW ONLY) FETCH FIRST ROW ONLY");
    let QueryBody::Query(inner) = &nested.body else {
        panic!("{nested:?}");
    };
    assert!(inner.fetch.is_some() && nested.fetch.is_some());
}

#[test]
fn the_visitors_reach_the_numbers_of_a_fetch() {
    let query = query("SELECT a FROM t OFFSET b ROWS FETCH FIRST (c) PERCENT ROWS ONLY");
    assert_eq!(columns(&query), ["a", "b", "c"]);
}

/// SQLite's own hooks build core nodes, so what they read has the place `ansi`'s has. Its `IS` is an
/// operator of the dialect's, and what no other dialect has is reported by name.
#[test]
fn what_sqlite_reads_its_own_way_has_a_place() {
    let sqlite = chronicle_dialects::sqlite::dialect();
    let item = |text: &str| {
        let select = select_of(query_in(&format!("SELECT {text} FROM t"), &sqlite));
        match select.items.value.as_slice() {
            [SelectItem::Expr { expr, alias: None }] => expr.clone(),
            other => panic!("{text}: {other:?}"),
        }
    };
    for same in [
        "a IS NULL",
        "a IS NOT TRUE",
        "a IN (1, 2)",
        "a NOT IN (SELECT 1)",
        "EXISTS (SELECT 1)",
        "CAST(a AS INTEGER)",
        "CURRENT_DATE",
        "sum(a) OVER (ORDER BY b ROWS UNBOUNDED PRECEDING)",
    ] {
        assert_eq!(item(same), expr(same), "{same}");
    }
    for (text, operator) in [
        ("a IS b", "IS"),
        ("a IS NOT b", "IS NOT"),
        ("a IS NULL + 1", "IS"),
    ] {
        let ExprKind::Binary(chain) = item(text).kind else {
            panic!("{text}");
        };
        let expected = BinaryOp::Dialect(operator.to_owned());
        assert_eq!(chain.links()[0].operator, expected, "{text}");
    }
    for own in ["a IN t", "RAISE(IGNORE)"] {
        let query = query_in(&format!("SELECT {own} FROM t"), &sqlite);
        assert_eq!(parts_not_checked(&query), 1, "{own}");
    }
}

#[test]
fn sqlites_statements_lower_as_ansis_do() {
    for sql in [
        "CREATE TEMP TABLE x (a INTEGER PRIMARY KEY, b TEXT DEFAULT -1 REFERENCES u (b), CHECK (a))",
        "CREATE TABLE x AS SELECT 1",
        "CREATE VIEW v (a) AS SELECT 1",
        "DROP TABLE IF EXISTS main.t",
        "ALTER TABLE t ADD COLUMN a INTEGER",
        "ALTER TABLE t RENAME COLUMN a TO b",
        "ALTER TABLE t ADD CONSTRAINT k CHECK (a)",
        "INSERT INTO t (a) VALUES (1) RETURNING a",
        "UPDATE t AS x SET a = 1, b = 2 WHERE c",
    ] {
        let lowered = |dialect: &Dialect| {
            let parsed = parse(sql, dialect);
            assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
            lower(&parsed, ansi::dialect().name_rules(), a_file())
        };
        let sqlite = lowered(&chronicle_dialects::sqlite::dialect());
        assert_eq!(sqlite, lowered(&ansi::dialect()), "{sql}");
    }
}

/// Postgres and Snowflake have a hook of their own, over the same node. A word Snowflake leaves out
/// changes nothing.
#[test]
fn a_dialects_own_fetch_lowers_as_ansis_does() {
    let fetch = |clause: &str, dialect: &Dialect| {
        let query = query_in(&format!("SELECT a FROM t {clause}"), dialect);
        assert_eq!(parts_not_checked(&query), 0, "{clause}");
        query.fetch.unwrap().rows
    };
    let ansi = |clause: &str| fetch(clause, &ansi::dialect());
    let postgres = chronicle_dialects::postgres::dialect();
    for clause in [
        "FETCH FIRST ROW ONLY",
        "FETCH NEXT (1 + 2) ROWS WITH TIES",
        "OFFSET 2 ROWS",
        "OFFSET 2 ROWS FETCH FIRST 5 ROWS ONLY",
    ] {
        assert_eq!(fetch(clause, &postgres), ansi(clause), "{clause}");
    }
    let snowflake = chronicle_dialects::snowflake::dialect();
    for (short, full) in [
        ("FETCH 5", "FETCH FIRST 5 ROWS ONLY"),
        ("FETCH NEXT 5 ONLY", "FETCH NEXT 5 ROWS ONLY"),
        (
            "OFFSET 2 FETCH 5 ROWS",
            "OFFSET 2 ROWS FETCH FIRST 5 ROWS ONLY",
        ),
        (
            "OFFSET 2 ROWS FETCH FIRST 5 ROWS ONLY",
            "OFFSET 2 ROWS FETCH FIRST 5 ROWS ONLY",
        ),
    ] {
        assert_eq!(fetch(short, &snowflake), ansi(full), "{short}");
    }
}

/// What `ORDER BY a <word>` sorts by.
fn direction(word: &str, dialect: &Dialect) -> Option<SortDirection> {
    let query = query_in(&format!("SELECT a FROM t ORDER BY a {word}"), dialect);
    query.order_by?.value[0].direction
}

#[test]
fn a_sort_direction_is_read_in_any_case() {
    let ansi = ansi::dialect();
    for word in ["ASC", "asc", "Asc"] {
        assert_eq!(
            direction(word, &ansi),
            Some(SortDirection::Ascending),
            "{word}"
        );
    }
    for word in ["DESC", "desc", "Desc"] {
        assert_eq!(
            direction(word, &ansi),
            Some(SortDirection::Descending),
            "{word}"
        );
    }
    assert_eq!(direction("", &ansi), None);
}

/// `ORDER BY <expression> [ASCENDING | DESCENDING]`: no built-in dialect has the long words.
#[derive(Debug)]
struct LongDirections;

impl SyntaxHook for LongDirections {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Order).then(Keyword::By)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::OrderByClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::OrderByClause, |p| {
            p.expect(&Keyword::Order.into())?;
            p.expect(&Keyword::By.into())?;
            p.wrap(SyntaxKind::SortItem, |p| {
                p.expr()?;
                p.eat(&Terminal::Word(Word::other("ASCENDING")))?;
                p.eat(&Terminal::Word(Word::other("DESCENDING")))?;
                Ok(())
            })
        })
    }
}

#[test]
fn a_dialect_may_write_a_sort_direction_in_full() {
    let dialect = over_ansi("long", ansi::dialect().lexical().clone())
        .reserve([Word::other("ASCENDING"), Word::other("DESCENDING")])
        .replace::<ansi::OrderBy>(LongDirections)
        .build()
        .unwrap();
    for word in ["ASCENDING", "ascending"] {
        assert_eq!(
            direction(word, &dialect),
            Some(SortDirection::Ascending),
            "{word}"
        );
    }
    for word in ["DESCENDING", "descending"] {
        assert_eq!(
            direction(word, &dialect),
            Some(SortDirection::Descending),
            "{word}"
        );
    }
}
