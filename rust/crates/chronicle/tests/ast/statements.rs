//! Statements and tables: `CREATE TABLE`, names, dialect syntax and broken text.

use super::*;

fn lowered(sql: &str) -> Vec<Statement> {
    lower(
        &parse(sql, &ansi::dialect()),
        ansi::dialect().name_rules(),
        a_file(),
    )
}

fn only_query(sql: &str) -> Query {
    match lowered(sql).as_slice() {
        [Statement::Query(q)] => (**q).clone(),
        other => panic!("expected one query, got {other:?}"),
    }
}

fn only_select(query: &Query) -> &Select {
    match &query.body {
        QueryBody::Select(select) => select,
        other => panic!("not a select: {other:?}"),
    }
}

/// Every table a query's `FROM` reads, joined ones included, in order.
fn tables(query: &Query) -> Vec<&TableRef> {
    only_select(query)
        .from
        .iter()
        .flat_map(|item| {
            std::iter::once(&item.table).chain(item.joins.iter().map(|join| &join.table))
        })
        .collect()
}

fn table_name(table: &TableRef) -> &ObjectName {
    match &table.source {
        TableSource::Name(name) => name,
        other => panic!("not a table: {other:?}"),
    }
}

fn first_table(query: &Query) -> &ObjectName {
    table_name(tables(query)[0])
}

#[test]
fn a_unicode_name_lowers_to_its_decoded_value_with_its_quote() {
    // SQL:2023 5.2 SR14–23: `\\` is the escape unless `UESCAPE` names another.
    for sql in [
        r#"SELECT a FROM U&"d\0061t\+000061""#,
        r#"SELECT a FROM u&"d!0061t!+000061" UESCAPE '!'"#,
    ] {
        let query = only_query(sql);
        let name = first_table(&query);
        assert_eq!(name.part_count(), 1, "{sql}");
        assert_eq!(name.name.value, "data", "{sql}");
        assert_eq!(
            name.name.quote,
            Quote::Delimited(IdentifierQuote::DoubleQuote),
            "{sql}"
        );
    }
    let create = only_create(r#"CREATE TABLE t (U&"c\0031" int)"#);
    assert_eq!(create.columns[0].name.value, "c1");
}

#[test]
fn a_postgres_name_with_a_surrogate_pair_lowers_to_the_one_character() {
    let dialect = chronicle_dialects::postgres::dialect();
    let parsed = parse(r#"SELECT a FROM U&"t\D83D\DE00""#, &dialect);
    let statements = lower(&parsed, dialect.name_rules(), a_file());
    let [Statement::Query(query)] = statements.as_slice() else {
        panic!("{statements:?}");
    };
    assert_eq!(first_table(query).name.value, "t😀");
}

/// `ansi`'s lexing with Unicode escapes spelled `UE` and `U&` declared as plain text, for
/// quoted names.
fn ansi_with_unicode_spelled_ue() -> Dialect {
    use chronicle::lexical::{IdentifierContent, IdentifierPrefix, LexicalConfig};
    let lexical = LexicalConfig {
        identifier_prefixes: vec![
            IdentifierPrefix::new(
                "UE",
                IdentifierContent::UnicodeEscapes(chronicle::lexical::SurrogatePairs::Rejected),
            )
            .unwrap(),
            IdentifierPrefix::new("U&", IdentifierContent::Text).unwrap(),
        ],
        ..ansi::dialect().lexical().clone()
    };
    over_ansi("unicode-ue", lexical).build().unwrap()
}

#[test]
fn a_prefixed_name_lowers_by_the_content_its_prefix_declares_never_by_its_spelling() {
    let dialect = ansi_with_unicode_spelled_ue();
    for (sql, value) in [
        (r#"SELECT a FROM UE"d\0061t""#, "dat"),
        // `U&` is plain text here: the name is what is between the quotes.
        (r#"SELECT a FROM U&"x""#, "x"),
        (r#"SELECT a FROM U&"d\0061""#, r"d\0061"),
    ] {
        let statements = lower(&parse(sql, &dialect), dialect.name_rules(), a_file());
        let [Statement::Query(query)] = statements.as_slice() else {
            panic!("{sql}: {statements:?}");
        };
        let name = first_table(query);
        assert_eq!(name.part_count(), 1, "{sql}");
        assert_eq!(name.name.value, value, "{sql}");
        assert_eq!(
            name.name.quote,
            Quote::Delimited(IdentifierQuote::DoubleQuote),
            "{sql}"
        );
    }
}

#[test]
fn a_unicode_name_with_a_bad_escape_is_never_decoded() {
    // The parser reports the escape, so the statement lowers to an error, with no name.
    assert!(matches!(
        lowered(r#"SELECT a FROM U&"\00ZZ""#).as_slice(),
        [Statement::Error(_)]
    ));
}

fn from_values(sql: &str) -> Vec<String> {
    tables(&only_query(sql))
        .into_iter()
        .map(|table| dotted(table_name(table)))
        .collect()
}

#[test]
fn ident_locs_cover_only_the_name() {
    let sql = "SELECT * FROM  /*c*/ t  /*d*/";
    let query = only_query(sql);
    let part = &first_table(&query).name;
    let range = part.loc.0.range;
    assert_eq!(
        &sql[usize::from(range.start())..usize::from(range.end())],
        "t"
    );
}

#[test]
fn the_same_query_lowered_from_differently_spaced_source_is_equal() {
    assert_eq!(lowered("SELECT * FROM t"), lowered("select  *\n from   t"));
}

#[test]
fn a_statement_with_a_syntax_error_lowers_to_error_and_the_next_still_lowers() {
    let out = lowered("SELECT FROM; SELECT * FROM t");
    assert!(
        matches!(out.as_slice(), [Statement::Error(_), Statement::Query(_)]),
        "{out:?}"
    );
    let Statement::Query(q) = &out[1] else {
        unreachable!()
    };
    assert_eq!(first_table(q).name.value, "t");
}

#[test]
fn create_table_lowers_its_name_with_quotes_removed() {
    let out = lowered(r#"CREATE TABLE "Orders" (id int)"#);
    let [Statement::CreateTable(CreateTable { name, .. })] = out.as_slice() else {
        panic!("{out:?}");
    };
    assert_eq!(name.part_count(), 1);
    assert_eq!(name.name.value, "Orders");
    assert_eq!(
        name.name.quote,
        Quote::Delimited(IdentifierQuote::DoubleQuote)
    );
}

fn bigquery_like() -> Dialect {
    over_ansi(
        "bq",
        LexicalConfig {
            identifier_quotes: vec![IdentifierQuote::Backtick],
            ..ansi::dialect().lexical().clone()
        },
    )
    .quoted_path(IdentifierQuote::Backtick)
    .build()
    .unwrap()
}

#[test]
fn a_dialect_reads_quoted_text_as_a_path_and_each_spelling_has_equal_parts() {
    let dialect = bigquery_like();
    let spellings = [
        "`my-project.analytics.orders`",
        "`my-project`.analytics.orders",
        "`my-project`.`analytics`.orders",
    ];
    for sql in spellings {
        let source = format!("SELECT * FROM {sql}");
        let statements = lower(&parse(&source, &dialect), dialect.name_rules(), a_file());
        let [Statement::Query(query)] = statements.as_slice() else {
            panic!("{source}: {statements:?}");
        };
        let name = first_table(query);
        let values: Vec<&str> = name.parts().map(|p| p.value.as_str()).collect();
        assert_eq!(values, ["my-project", "analytics", "orders"], "{sql}");
        assert_eq!(name.written, sql);
    }
}

#[test]
fn a_path_quote_keeps_empty_segments_as_empty_parts() {
    let dialect = bigquery_like();
    let statements = lower(
        &parse("SELECT * FROM `a..b`", &dialect),
        dialect.name_rules(),
        a_file(),
    );
    let [Statement::Query(query)] = statements.as_slice() else {
        panic!("{statements:?}");
    };
    let values: Vec<&str> = first_table(query)
        .parts()
        .map(|p| p.value.as_str())
        .collect();
    assert_eq!(values, ["a", "", "b"]);
}

#[test]
fn a_name_keeps_its_own_name_apart_from_its_qualifiers() {
    let q = only_query("SELECT * FROM c.s.t");
    let name = first_table(&q);
    let qualifiers: Vec<&str> = name.qualifiers.iter().map(|p| p.value.as_str()).collect();
    assert_eq!(qualifiers, ["c", "s"]);
    assert_eq!(name.name.value, "t");
    assert_eq!(name.part_count(), 3);
    assert_eq!(dotted(name), "c.s.t");
}

#[test]
fn ansi_reads_a_quoted_name_with_a_dot_as_one_part() {
    let q = only_query("SELECT * FROM \"a.b\"");
    let name = first_table(&q);
    assert_eq!(name.part_count(), 1);
    assert_eq!(name.name.value, "a.b");
    assert_eq!(
        name.name.quote,
        Quote::Delimited(IdentifierQuote::DoubleQuote)
    );
    assert_eq!(name.written, "\"a.b\"");
}

#[test]
fn spellings_of_the_same_path_are_equal() {
    let dialect = bigquery_like();
    let name = |sql: &str| {
        let source = format!("SELECT * FROM {sql}");
        let statements = lower(&parse(&source, &dialect), dialect.name_rules(), a_file());
        let [Statement::Query(query)] = statements.as_slice() else {
            panic!("{source}: {statements:?}");
        };
        first_table(query).clone()
    };
    assert_eq!(name("`a.b`"), name("`a`.`b`"));
    assert_eq!(hash_of(&name("`a.b`")), hash_of(&name("`a`.`b`")));
}

#[test]
fn a_quoted_dot_is_not_a_path_where_the_dialect_says_so() {
    let one = first_table(&only_query("SELECT * FROM \"a.b\"")).clone();
    let two = first_table(&only_query("SELECT * FROM \"a\".\"b\"")).clone();
    assert_ne!(one, two);
}

fn hash_of(name: &ObjectName) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    name.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn written_leaves_out_whitespace_and_comments() {
    let q = only_query("SELECT * FROM s /*c*/ . t");
    assert_eq!(first_table(&q).written, "s.t");
}

#[test]
fn unquoted_names_keep_their_spelling() {
    let q = only_query("SELECT * FROM ORDERS");
    let part = &first_table(&q).name;
    assert_eq!(part.value, "ORDERS");
    assert_eq!(part.quote, Quote::Unquoted);
}

#[test]
fn joined_tables_are_all_in_from() {
    assert_eq!(
        from_values("SELECT * FROM a JOIN b ON a.x = b.x"),
        ["a", "b"]
    );
}

#[test]
fn qualified_names_keep_every_part() {
    assert_eq!(from_values("SELECT * FROM s.t"), ["s.t"]);
}

#[test]
fn insert_lowers_to_its_node() {
    let out = lowered("INSERT INTO t VALUES (1)");
    assert!(matches!(out.as_slice(), [Statement::Insert(_)]), "{out:?}");
}

#[test]
fn create_view_lowers_to_its_node() {
    for sql in [
        "CREATE VIEW v AS SELECT 1",
        "CREATE OR REPLACE TEMP VIEW s.v (a) AS SELECT 1",
    ] {
        let out = lowered(sql);
        assert!(
            matches!(out.as_slice(), [Statement::CreateView(_)]),
            "{sql}: {out:?}"
        );
    }
}

#[test]
fn create_table_variants_lower_to_create_table() {
    for sql in [
        "CREATE TEMP TABLE t (id int)",
        "CREATE TABLE IF NOT EXISTS s.t (id int)",
        "CREATE OR REPLACE TABLE t AS SELECT 1",
    ] {
        let out = lowered(sql);
        assert!(
            matches!(out.as_slice(), [Statement::CreateTable(_)]),
            "{sql}: {out:?}"
        );
    }
}

fn only_create(sql: &str) -> CreateTable {
    match lowered(sql).as_slice() {
        [Statement::CreateTable(c)] => c.clone(),
        other => panic!("expected one create table, got {other:?}"),
    }
}

#[test]
fn ctas_keeps_its_query() {
    let create = only_create("CREATE TABLE t AS SELECT * FROM a JOIN b ON a.x = b.x");
    let TableBody::Query(query) = create.body else {
        panic!("{:?}", create.body);
    };
    let from: Vec<String> = tables(&query)
        .into_iter()
        .map(|table| dotted(table_name(table)))
        .collect();
    assert_eq!(from, ["a", "b"]);
}

#[test]
fn plain_create_table_has_columns_body() {
    let create = only_create("CREATE TABLE t (id int)");
    assert_eq!(create.body, TableBody::Columns);
}

#[test]
fn ctas_keeps_a_set_operation_and_a_with_clause() {
    for sql in [
        "SELECT * FROM a UNION SELECT * FROM b",
        "WITH c AS (SELECT 1) SELECT * FROM c",
    ] {
        let create = only_create(&format!("CREATE TABLE t AS {sql}"));
        assert_eq!(
            create.body,
            TableBody::Query(Box::new(only_query(sql))),
            "{sql}"
        );
    }
}

#[test]
fn an_error_after_whitespace_belongs_to_the_statement_before_it() {
    for sql in [
        "SELECT * FROM nope, LATERAL (SELECT 1) x",
        "SELECT * FROM t1 x y z",
    ] {
        // The statement is the error; the text the parser could not place is kept after it.
        let out = lowered(sql);
        assert!(
            matches!(out.as_slice(), [Statement::Error(_), Statement::Error(_)]),
            "{sql}: {out:?}"
        );
    }
}

#[test]
fn ctas_with_a_parse_error_is_an_error_statement() {
    let out = lowered("CREATE TABLE t AS SELECT FROM");
    assert!(matches!(out.as_slice(), [Statement::Error(_)]), "{out:?}");
}

#[test]
fn a_bracketed_select_lowers_like_the_bare_one() {
    let bare = only_query("SELECT * FROM t");
    assert_eq!(only_query("(SELECT * FROM t)"), bare);
    assert_eq!(only_query("((SELECT * FROM t))"), bare);
    let create = only_create("CREATE TABLE r AS (SELECT * FROM t)");
    assert_eq!(create.body, TableBody::Query(Box::new(bare.clone())));
    let create = only_create("CREATE TABLE r AS ((SELECT * FROM t))");
    assert_eq!(create.body, TableBody::Query(Box::new(bare)));
}

#[test]
fn an_error_in_a_statement_that_never_began_does_not_hide_the_one_before() {
    let out = lowered("CREATE TABLE a (i int); SELECT * FROM zz; FROM t");
    assert!(
        matches!(
            out.first().zip(out.get(1)),
            Some((Statement::CreateTable(_), Statement::Query(_)))
        ),
        "{out:?}"
    );
}

fn text<'a>(sql: &'a str, loc: &Loc) -> &'a str {
    &sql[usize::from(loc.0.range.start())..usize::from(loc.0.range.end())]
}

#[test]
fn every_table_of_from_is_kept_a_subquery_with_its_brackets() {
    let sql = "SELECT * FROM a, (SELECT 1) s, b JOIN (SELECT 2) j ON true";
    let query = only_query(sql);
    let sources: Vec<&str> = tables(&query)
        .into_iter()
        .map(|table| match &table.source {
            TableSource::Name(name) => text(sql, &name.loc),
            TableSource::Subquery(query) => text(sql, &query.loc),
            TableSource::NotChecked(part) => panic!("{part:?}"),
        })
        .collect();
    assert_eq!(sources, ["a", "(SELECT 1)", "b", "(SELECT 2)"]);
}

#[test]
fn stray_text_between_statements_is_an_error_and_the_next_statement_is_checked() {
    let sql = "SELECT 1; ) SELECT 2";
    let out = lowered(sql);
    let [
        Statement::Query(_),
        Statement::Error(stray),
        Statement::Query(_),
    ] = out.as_slice()
    else {
        panic!("{out:?}");
    };
    assert_eq!(text(sql, stray).trim_end(), ")");
}

#[test]
fn stray_text_at_either_end_is_kept() {
    let out = lowered(") SELECT 1");
    assert!(
        matches!(out.as_slice(), [Statement::Error(_), Statement::Query(_)]),
        "{out:?}"
    );
    let sql = "SELECT 1; )";
    let out = lowered(sql);
    let [Statement::Query(_), Statement::Error(stray)] = out.as_slice() else {
        panic!("{out:?}");
    };
    assert_eq!(text(sql, stray), ")");
}

#[test]
fn a_batch_separator_is_no_statement() {
    let dialect = over_ansi("batches", ansi::dialect().lexical().clone())
        .separator(Separator::BatchLine(Word::other("GO")))
        .build()
        .unwrap();
    let parsed = parse("SELECT 1\nGO\nSELECT 2\nGO", &dialect);
    assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
    let out = lower(&parsed, dialect.name_rules(), a_file());
    assert!(
        matches!(out.as_slice(), [Statement::Query(_), Statement::Query(_)]),
        "{out:?}"
    );
}

#[test]
fn stray_text_in_a_row_is_one_error_statement() {
    let sql = "SELECT 1; ) ) SELECT 2";
    let out = lowered(sql);
    let [
        Statement::Query(_),
        Statement::Error(stray),
        Statement::Query(_),
    ] = out.as_slice()
    else {
        panic!("{out:?}");
    };
    assert_eq!(text(sql, stray).trim_end(), ") )");
}

#[test]
fn a_bracketed_query_is_reported_with_its_brackets() {
    for sql in [
        "(SELECT a FROM t UNION SELECT a FROM u)",
        "((SELECT 1 UNION SELECT 2))",
        "(WITH c AS (SELECT 1) SELECT * FROM c)",
    ] {
        assert_eq!(text(sql, &only_query(sql).loc), sql);
        let create_sql = format!("CREATE TABLE r AS {sql}");
        let TableBody::Query(query) = only_create(&create_sql).body else {
            panic!("{create_sql}");
        };
        assert_eq!(text(&create_sql, &query.loc), sql);
    }
}

/// A snowflake-shaped dialect: `QUALIFY` after `HAVING` and `@stage` as a table source.
fn snowflake_like() -> Dialect {
    let lexing = LexicalConfig {
        word_prefixes: vec![Symbol::At],
        ..ansi::dialect().lexical().clone()
    };
    over_ansi("snowflake", lexing)
        .reserve([Word::other("QUALIFY")])
        .token_form(name!("stage"), Symbol::At)
        .table_source(SourceSpec::new(
            name!("stage_reference"),
            NodeRef::Private(node_name!("StageReference")),
            spec::token(name!("stage")),
        ))
        .select_clause::<ansi::Select>(ClauseSpec::new(
            name!("qualify"),
            Anchor::After(ansi::Having.into()),
            NodeRef::Role(Role::WindowFilter),
            spec::seq([spec::word(Word::other("QUALIFY")), spec::expr()]),
        ))
        .build()
        .expect("the test dialect is valid")
}

fn lowered_in(sql: &str, dialect: &Dialect) -> Vec<Statement> {
    lower(&parse(sql, dialect), dialect.name_rules(), a_file())
}

fn dialect_syntax(sql: &str, dialect: &Dialect) -> Vec<(String, String, String)> {
    let mut found = Vec::new();
    for statement in lowered_in(sql, dialect) {
        let Statement::Query(query) = statement else {
            continue;
        };
        let parts = tables(&query)
            .into_iter()
            .filter_map(|table| match &table.source {
                TableSource::NotChecked(part) => Some(part),
                TableSource::Name(_) | TableSource::Subquery(_) => None,
            });
        for n in parts.chain(&only_select(&query).not_checked) {
            if let NotCheckedReason::DialectSyntax {
                dialect, construct, ..
            } = &n.reason
            {
                found.push((
                    dialect.to_string(),
                    construct.to_string(),
                    text(sql, &n.loc).to_owned(),
                ));
            }
        }
    }
    found
}

#[test]
fn a_dialect_clause_is_kept_as_not_checked() {
    let sql = "SELECT * FROM t QUALIFY row_number() OVER (ORDER BY x) = 1";
    assert_eq!(
        dialect_syntax(sql, &snowflake_like()),
        [(
            "snowflake".to_owned(),
            "QUALIFY".to_owned(),
            "QUALIFY row_number() OVER (ORDER BY x) = 1".to_owned()
        )]
    );
}

/// A part that is not analysed is still written one way (D24): what it says counts, its layout
/// and the case of its keywords do not.
#[test]
fn parts_not_checked_are_equal_only_when_they_are_written_the_same_way() {
    let dialect = snowflake_like();
    for (one, other) in [
        ("SELECT * FROM @alpha", "SELECT * FROM @beta"),
        (
            "SELECT * FROM t QUALIFY x = 1",
            "SELECT * FROM t QUALIFY y = 2",
        ),
        ("DELETE FROM a", "DELETE FROM b"),
        ("DELETE FROM a b", "DELETE FROM ab"),
        ("CREATE VIEW v AS SELECT 1", "CREATE VIEW w AS SELECT 1"),
        (
            "CREATE TABLE t (a int DEFAULT 1)",
            "CREATE TABLE t (a int DEFAULT 2)",
        ),
        (
            "CREATE TABLE t (a int, CHECK (a > 1))",
            "CREATE TABLE t (a int, CHECK (a > 2))",
        ),
    ] {
        assert_ne!(
            lowered_in(one, &dialect),
            lowered_in(other, &dialect),
            "{one} / {other}"
        );
    }
    for (one, other) in [
        (
            "SELECT * FROM t QUALIFY x = 1",
            "SELECT * FROM t  qualify /* c */ x=1",
        ),
        ("DELETE FROM a", "delete\nfrom a"),
    ] {
        assert_eq!(
            lowered_in(one, &dialect),
            lowered_in(other, &dialect),
            "{one} / {other}"
        );
    }
    let both: std::collections::HashSet<Vec<Statement>> = [
        "SELECT * FROM @alpha",
        "SELECT * FROM @beta",
        "SELECT *  FROM @alpha",
    ]
    .into_iter()
    .map(|sql| lowered_in(sql, &dialect))
    .collect();
    assert_eq!(both.len(), 2);
}

#[test]
fn a_dialect_table_source_is_named() {
    let sql = "SELECT * FROM @mystage";
    assert_eq!(
        dialect_syntax(sql, &snowflake_like()),
        [(
            "snowflake".to_owned(),
            "stage_reference".to_owned(),
            "@mystage".to_owned()
        )]
    );
}

#[test]
fn ansi_sql_reports_no_dialect_syntax() {
    let sql = "SELECT a FROM t JOIN u ON t.x = u.x WHERE a > 1 GROUP BY a HAVING a > 0 \
               ORDER BY a LIMIT 1";
    assert!(dialect_syntax(sql, &ansi::dialect()).is_empty());
    assert!(dialect_syntax(sql, &snowflake_like()).is_empty());
}

fn dotted(name: &ObjectName) -> String {
    name.parts()
        .map(|p| p.value.as_str())
        .collect::<Vec<_>>()
        .join(".")
}

#[test]
fn references_in_a_column_list_are_kept() {
    let create = only_create(
        "CREATE TABLE o (id int, c int REFERENCES cu(id) NOT NULL, d int, \
         PRIMARY KEY (id), FOREIGN KEY (d) REFERENCES s.cu2 (id), UNIQUE (d))",
    );
    let names: Vec<&str> = create
        .columns
        .iter()
        .map(|c| c.name.value.as_str())
        .collect();
    assert_eq!(names, ["id", "c", "d"]);
    let types: Vec<&str> = create
        .columns
        .iter()
        .flat_map(|c| &c.data_type)
        .map(|data_type| data_type.written.as_str())
        .collect();
    assert_eq!(types, ["INT", "INT", "INT"]);
    let column_refs: Vec<Vec<String>> = create
        .columns
        .iter()
        .map(|column| {
            let references = column.constraints.iter().filter_map(|c| match &c.kind {
                ColumnConstraintKind::References(references) => Some(dotted(&references.table)),
                _ => None,
            });
            references.collect()
        })
        .collect();
    assert_eq!(column_refs, [vec![], vec!["cu".to_owned()], vec![]]);
    let table_refs: Vec<Option<String>> = create
        .constraints
        .iter()
        .map(|constraint| match &constraint.kind {
            TableConstraintKind::ForeignKey { references, .. } => Some(dotted(&references.table)),
            _ => None,
        })
        .collect();
    assert_eq!(table_refs, [None, Some("s.cu2".to_owned()), None]);
    assert!(create.not_checked.is_empty());
    assert!(create.columns.iter().all(|c| c.not_checked.is_empty()));
    assert!(create.constraints.iter().all(|c| c.not_checked.is_empty()));
}

#[test]
fn column_expressions_are_kept_as_expressions() {
    let sql = "CREATE TABLE t (a timestamp DEFAULT now(), b int CHECK (b > 0), CHECK (a > b))";
    let create = only_create(sql);
    let [a, b] = create.columns.as_slice() else {
        panic!("{:?}", create.columns);
    };
    let ([default], [check], [table_check]) = (
        a.constraints.as_slice(),
        b.constraints.as_slice(),
        create.constraints.as_slice(),
    ) else {
        panic!("not one constraint each: {create:?}");
    };
    let ColumnConstraintKind::Default(default) = &default.kind else {
        panic!("{a:?}");
    };
    assert_eq!(text(sql, &default.loc), "now()");
    assert!(matches!(default.value.kind, ExprKind::Call(_)));
    let ColumnConstraintKind::Check(check) = &check.kind else {
        panic!("{b:?}");
    };
    assert_eq!(text(sql, &check.loc), "b > 0");
    let TableConstraintKind::Check(check) = &table_check.kind else {
        panic!("{table_check:?}");
    };
    assert_eq!(text(sql, &check.loc), "a > b");
}
