//! Postgres's own rules (D74): what it registers, what its grammar accepts and rejects, and how it
//! groups. Postgres 19 takes each statement listed as accepted here and has a syntax error in each
//! one listed as rejected: both were checked against its `gram.y` while the dialect was written
//! (`checks/README.md`). Nothing here runs Postgres or reads its grammar.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle_authoring::operator_form::Word;
use chronicle_authoring::spec::NamePosition;
use chronicle_authoring::{
    Expectation, FoundToken, IdentifierQuote, Keyword, KeywordClass, Parse, ParseErrorKind,
    SyntaxElement, SyntaxKind, SyntaxNode, parse,
};
use chronicle_dialects::postgres;
use std::ops::Range;

fn tree(source: &str) -> Parse {
    parse(source, &postgres::dialect())
}

fn errors(source: &str) -> Vec<(ParseErrorKind, Range<usize>)> {
    let parsed = tree(source);
    let errors = parsed.errors().iter().map(|error| {
        let span = error.span();
        let span = usize::from(span.start())..usize::from(span.end());
        (error.kind().clone(), span)
    });
    errors.collect()
}

#[track_caller]
fn assert_accepted(sources: &[&str]) {
    for source in sources {
        assert_eq!(errors(source), [], "{source}");
    }
}

#[track_caller]
fn assert_rejected(sources: &[&str]) {
    let accepted: Vec<_> = sources.iter().filter(|s| errors(s).is_empty()).collect();
    assert!(accepted.is_empty(), "Postgres rejects {accepted:#?}");
}

/// `source` has one error, where a word stands that Postgres reserves.
#[track_caller]
fn assert_reserved(source: &str, word: &str, span: Range<usize>) {
    let kind = ParseErrorKind::ReservedWordAsName {
        word: word.into(),
        quote: Some(IdentifierQuote::DoubleQuote),
    };
    assert_eq!(errors(source), [(kind, span)], "{source}");
}

/// The tree of a `SELECT`'s one item: an operator's node in angle brackets, any other by its text.
fn item(expression: &str) -> String {
    let source = format!("SELECT {expression} FROM t");
    let parsed = tree(&source);
    assert!(
        parsed.errors().is_empty(),
        "{source}: {:?}",
        parsed.errors()
    );
    let mut nodes = parsed.syntax().descendants();
    let item = nodes.find(|node| node.kind() == SyntaxKind::SelectItem);
    children(&item.unwrap()).join(" ")
}

fn children(node: &SyntaxNode) -> Vec<String> {
    node.children_with_tokens()
        .filter(|child| child.kind() != SyntaxKind::Whitespace)
        .map(|child| match child {
            SyntaxElement::Token(token) => token.text().to_owned(),
            SyntaxElement::Node(node) => match node.kind() {
                SyntaxKind::BinaryExpression
                | SyntaxKind::PostfixExpression
                | SyntaxKind::PrefixExpression
                | SyntaxKind::TernaryExpression => format!("<{}>", children(&node).join(" ")),
                _ => node.text().to_string(),
            },
        })
        .collect()
}

#[test]
fn it_registers_each_of_its_constructs_by_name() {
    let postgres = postgres::dialect();
    let hooks = postgres.syntax().hooks().iter();
    let mut names: Vec<_> = hooks.map(|slot| slot.name()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "AlterIndex",
            "AlterSequence",
            "AlterTable",
            "Analyze",
            "ArrayLiteral",
            "Begin",
            "Call",
            "Case",
            "Cast",
            "CommentOn",
            "Commit",
            "Copy",
            "Create",
            "CreateDomain",
            "CreateExtension",
            "CreateFunction",
            "CreateIndex",
            "CreateMaterializedView",
            "CreatePolicy",
            "CreateSchema",
            "CreateSequence",
            "CreateTrigger",
            "CreateType",
            "CurrentTime",
            "Delete",
            "DerivedTable",
            "Do",
            "Drop",
            "DropFunction",
            "DropIndexConcurrently",
            "DropTrigger",
            "Exists",
            "Explain",
            "Extract",
            "Fetch",
            "From",
            "Grant",
            "GroupBy",
            "Having",
            "In",
            "Insert",
            "Interval",
            "Join",
            "KeywordCall",
            "Limit",
            "Merge",
            "OrderBy",
            "Over",
            "Overlay",
            "Parenthesized",
            "ParenthesizedQuery",
            "Position",
            "Quantified",
            "QuantifiedLike",
            "Query",
            "QueryCall",
            "Revoke",
            "Rollback",
            "Savepoint",
            "Select",
            "Set",
            "Show",
            "Substring",
            "Table",
            "Trim",
            "Truncate",
            "TypedLiteral",
            "Update",
            "UserTable",
            "Values",
            "Where",
            "Window",
        ]
    );
}

/// The three statements M20-30 began with, which Postgres rejects and `ansi` accepts.
#[test]
fn a_reserved_table_a_join_and_a_column_without_what_they_need_are_errors() {
    assert_reserved("DELETE FROM user", "USER", 12..16);
    assert_eq!(
        errors("SELECT * FROM a JOIN b"),
        [(
            ParseErrorKind::UnexpectedEof {
                expected: Expectation::OneOf([Keyword::On.into(), Keyword::Using.into()].into()),
            },
            22..22,
        )]
    );
    assert_eq!(
        errors("CREATE TABLE t (a, b int)"),
        [(
            ParseErrorKind::UnexpectedToken {
                found: FoundToken::Symbol(chronicle_authoring::operator_form::Symbol::Comma),
                expected: Expectation::Name(NamePosition::DataType),
            },
            17..18,
        )]
    );
}

/// `SCAFFOLD(M20-32)`: `USER` is a function in a `FROM`, as `CURRENT_DATE` is. Until functions are
/// read there, that one word is read as a name and no other place takes it.
#[test]
fn user_is_a_table_of_from_alone() {
    assert_accepted(&[
        "SELECT 1 FROM user",
        "SELECT 1 FROM user AS u JOIN t ON true",
    ]);
    assert_rejected(&[
        "SELECT user.a FROM user",
        "SELECT 1 FROM s.t, user.a",
        "MERGE INTO user USING t ON true WHEN MATCHED THEN DELETE",
        "UPDATE user SET a = 1",
        "INSERT INTO user VALUES (1)",
        "CREATE TABLE user (a int)",
        "TABLE user",
    ]);
}

/// Each class of `kwlist.h` and whether a word needs `AS` to be a label.
#[test]
fn each_class_of_keyword_is_a_name_in_its_own_places() {
    let postgres = postgres::dialect();
    for (word, class) in [
        ("ABORT", Some(KeywordClass::NonReserved)),
        ("BETWEEN", Some(KeywordClass::NonReserved)),
        ("LEFT", Some(KeywordClass::Reserved)),
        ("SELECT", Some(KeywordClass::Reserved)),
        ("DATE", Some(KeywordClass::NonReserved)),
        ("BLOB", None),
        ("STRUCT", None),
    ] {
        assert_eq!(postgres.words().keyword_class(word), class, "{word}");
    }
    assert_accepted(&[
        // Unreserved: any name, and a label with or without `AS`, but for the few that need it.
        "SELECT abort FROM abort abort",
        "SELECT abort(1), a abort, a AS year FROM t",
        "CREATE TABLE year (year year)",
        // The name of a column or a table, but not of a function or a type.
        "SELECT values, between FROM t values",
        "CREATE TABLE coalesce (coalesce int)",
        "SELECT 1 coalesce",
        // The name of a function or a type.
        "SELECT left(a, 1), left('a', 1) FROM t",
        "SELECT a::left FROM t",
        "SELECT 1 left",
        "CREATE FUNCTION f(left int, inout right text) RETURNS int AS 'x'",
        "SELECT a FROM t LEFT JOIN u ON true",
        // Reserved: a label, and a name after a dot.
        "SELECT t.select, t.table FROM t",
        "SELECT 1 AS select, 2 AS table, 3 user, 4 select",
        "SELECT x.order.from FROM x",
    ]);
    assert_rejected(&[
        "SELECT 1 year",
        "SELECT 1 over",
        "SELECT between(1)",
        "SELECT a::coalesce",
        "SELECT left FROM t",
        "SELECT a FROM left",
        "CREATE TABLE left (a int)",
        "CREATE TABLE t (left int)",
        "SELECT 1 isnull FROM t isnull",
        "SELECT select FROM t",
        "SELECT a FROM t select",
        "SELECT a FROM t AS select",
        "SELECT 1 from",
        "SELECT 1 array",
        "CREATE FUNCTION f(select int) RETURNS int AS 'x'",
        "CREATE FUNCTION f(int int int) RETURNS int AS 'x'",
        "SELECT asc FROM t",
        "SELECT null.a, true.b, user.c",
        "SELECT current_date.a",
        "SELECT current_date(1)",
    ]);
    assert_reserved("DELETE FROM left", "LEFT", 12..16);
}

#[test]
fn words_that_are_values_are_read_as_such() {
    let bare_calls = |source: &str| {
        let parsed = tree(source);
        let nodes = parsed.syntax().descendants();
        nodes
            .filter(|node| node.kind() == SyntaxKind::BareCallExpr)
            .count()
    };
    assert_eq!(
        bare_calls("SELECT user, current_user, localtime, current_schema, system_user"),
        5
    );
    assert_accepted(&[
        "SELECT current_timestamp(3), localtime(0), current_schema()",
        "SELECT current_time",
    ]);
    assert_rejected(&[
        "SELECT current_timestamp()",
        "SELECT current_timestamp(a)",
        "SELECT current_timestamp(1.5)",
        "SELECT localtime(3) OVER w",
        "SELECT user(1)",
    ]);
}

#[test]
fn operators_group_as_the_precedence_of_gram_y() {
    for (source, expected) in [
        // `||` and `->` bind looser than `+`, and both alike.
        ("a || b + c", "<a || <b + c>>"),
        ("a + b || c", "<<a + b> || c>"),
        ("a -> b || c", "<a -> b || c>"),
        // `LIKE`, `IN` and `BETWEEN` bind tighter than a comparison.
        ("a = b LIKE c", "<a = <b LIKE c>>"),
        ("a = b IN (1)", "<a = <b IN (1)>>"),
        ("a LIKE b || c", "<a LIKE <b || c>>"),
        ("a BETWEEN b AND c = d", "<<a BETWEEN b AND c> = d>"),
        ("a IN (1, 2) + 1", "<<a IN (1, 2)> + 1>"),
        ("a = ANY (b) + 1", "<<a = ANY (b)> + 1>"),
        ("a SIMILAR TO b ESCAPE c", "<a SIMILAR TO b ESCAPE c>"),
        ("NOT a IS NULL", "<NOT <a IS NULL>>"),
        ("a = b IS NULL", "<<a = b> IS NULL>"),
        ("a IS DISTINCT FROM b = c", "<a IS DISTINCT FROM <b = c>>"),
        ("- a::int", "<- <a :: int>>"),
        ("a AND b OR NOT c AND d", "<<a AND b> OR <<NOT c> AND d>>"),
    ] {
        assert_eq!(item(source), expected, "{source}");
    }
    assert_rejected(&[
        "SELECT a = b = c",
        "SELECT a < b < c",
        "SELECT a LIKE b LIKE c",
        "SELECT a IS DISTINCT FROM b IS DISTINCT FROM c",
    ]);
}

#[test]
fn in_takes_a_list_or_a_query_in_brackets() {
    assert_accepted(&[
        "SELECT a IN (1, 2), a NOT IN (SELECT 1)",
        "SELECT (a, b) IN ((1, 2))",
    ]);
    assert_rejected(&["SELECT a IN b", "SELECT a IN ()", "SELECT a NOT IN 1"]);
}

#[test]
fn a_quantifier_follows_an_operator() {
    assert_accepted(&[
        "SELECT a = ANY (b), a <> ALL (SELECT 1), a < SOME (ARRAY[1])",
        "SELECT a LIKE ANY (b), a NOT LIKE ALL (b)",
    ]);
    assert_rejected(&[
        "SELECT ANY (b)",
        "SELECT a = ANY b",
        "SELECT a = ANY ()",
        "SELECT a = ANY (1, 2)",
        "SELECT a AND ANY (b)",
        "SELECT a BETWEEN ANY (b) AND c",
    ]);
}

#[test]
fn a_query_is_the_argument_of_exists_and_array_alone() {
    assert_accepted(&[
        "SELECT EXISTS (SELECT 1), NOT EXISTS (VALUES (1))",
        "SELECT ARRAY(SELECT 1), ARRAY[1, 2]",
        "SELECT exists FROM t",
        "SELECT f((SELECT 1))",
    ]);
    assert_rejected(&[
        "SELECT f(SELECT 1)",
        "SELECT coalesce(SELECT 1)",
        "SELECT EXISTS (1)",
        "SELECT ARRAY(1)",
        "SELECT EXISTS (SELECT 1) OVER w",
        "SELECT STRUCT(1 AS a)",
    ]);
}

#[test]
fn calls_with_words_in_them_take_what_gram_y_does() {
    assert_accepted(&[
        "SELECT position('a' IN b), position('a' || b IN c)",
        "SELECT trim(a), trim(BOTH FROM a), trim(LEADING 'x' FROM a)",
        "SELECT coalesce(a), greatest(a, b), least(a), nullif(a, b), row(), row(1)",
        "SELECT normalize(a), grouping(a, b), merge_action()",
    ]);
    assert_rejected(&[
        "SELECT position(a)",
        "SELECT position(a, b)",
        "SELECT position(a IN)",
        "SELECT position(a IN b, c)",
        "SELECT trim()",
        "SELECT trim(BOTH)",
        "SELECT trim(a FROM)",
        "SELECT coalesce()",
        "SELECT nullif(a)",
        "SELECT nullif(a, b, c)",
        "SELECT coalesce(DISTINCT a)",
        "SELECT coalesce(*)",
        "SELECT coalesce(a) OVER w",
        "SELECT xmlelement(a)",
    ]);
}

#[test]
fn a_typed_literal_is_a_string() {
    assert_accepted(&[
        "SELECT DATE '2024-01-01', TIME '1:00', TIMESTAMP $$2024-01-01$$",
        "SELECT INTERVAL '1' DAY, INTERVAL '1' DAY TO SECOND, INTERVAL '1 week'",
        "SELECT INTERVAL '1' week",
    ]);
    assert_rejected(&[
        "SELECT DATE 1",
        "SELECT TIMESTAMP 1.5",
        "SELECT DATE $1",
        "SELECT INTERVAL 1 DAY",
        "SELECT INTERVAL '1' SECOND TO DAY",
        "SELECT INTERVAL '1' YEAR TO SECOND",
        "SELECT INTERVAL '1' QUARTER TO MONTH",
    ]);
}

#[test]
fn a_join_has_a_condition_where_its_kind_needs_one() {
    assert_accepted(&[
        "SELECT * FROM a JOIN b ON true LEFT OUTER JOIN c USING (x)",
        "SELECT * FROM a CROSS JOIN b NATURAL JOIN c NATURAL LEFT JOIN d",
    ]);
    assert_rejected(&[
        "SELECT * FROM a INNER JOIN b",
        "SELECT * FROM a CROSS JOIN b ON true",
        "SELECT * FROM a NATURAL JOIN b USING (x)",
        "SELECT * FROM a NATURAL CROSS JOIN b",
    ]);
}

#[test]
fn a_table_has_types_and_a_view_has_none() {
    assert_accepted(&[
        "CREATE TABLE t (a int, b s.t DEFAULT 1 NOT NULL, CHECK (a > 1))",
        "CREATE TABLE t (b BLOB)",
        "CREATE TEMP TABLE IF NOT EXISTS t (a) AS SELECT 1",
        "CREATE TABLE t (a, b) AS SELECT 1, 2",
        "CREATE TABLE t AS SELECT 1",
        "CREATE VIEW v (a, b) AS SELECT 1, 2",
        "CREATE OR REPLACE TEMPORARY VIEW v AS SELECT 1",
        "ALTER TABLE t ADD a int, ADD COLUMN b int, ADD CHECK (a > 1), DROP c",
        "ALTER TABLE t RENAME a TO b",
        "ALTER TABLE t RENAME TO u",
        "ALTER TABLE t ALTER a TYPE int, ALTER COLUMN a SET DATA TYPE int",
    ]);
    assert_rejected(&[
        "CREATE TABLE t (a)",
        "CREATE TABLE t (a NOT NULL)",
        "CREATE TABLE t (a int, b)",
        "CREATE TABLE t (a int) AS SELECT 1",
        "CREATE OR REPLACE TABLE t (a int)",
        "CREATE VIEW v (a int) AS SELECT 1",
        "CREATE VIEW v (a)",
        "CREATE VIEW IF NOT EXISTS v AS SELECT 1",
        "ALTER TABLE t ADD a",
        "ALTER TABLE t ADD COLUMN a NOT NULL",
        "ALTER TABLE t ADD COLUMN CHECK (a > 1)",
        "ALTER TABLE t RENAME a TO b, DROP c",
        "ALTER TABLE t DROP c, RENAME a TO b",
        "EXPLAIN CREATE TABLE t (a)",
    ]);
}

/// The columns before a `CREATE TABLE`'s `AS` may be more than a hook can look at ahead.
#[test]
fn a_table_made_from_a_query_names_any_number_of_columns() {
    for count in [1, 255, 256, 257, 1600] {
        let names: Vec<_> = (0..count).map(|n| format!("c{n}")).collect();
        let names = names.join(", ");
        assert_accepted(&[&format!("CREATE TABLE t ({names}) AS SELECT 1")]);
        assert_rejected(&[&format!("CREATE TABLE t ({names})")]);
        assert_rejected(&[&format!("CREATE TABLE t ({names}, d int)")]);
    }
}

#[test]
fn a_merge_does_what_its_match_allows() {
    let merge = |when: &str| format!("MERGE INTO t AS x USING u ON x.a = u.a {when}");
    let accepted = [
        "WHEN MATCHED AND a > 1 THEN UPDATE SET a = 1, b = DEFAULT",
        "WHEN MATCHED THEN DELETE WHEN NOT MATCHED BY SOURCE THEN DELETE",
        "WHEN NOT MATCHED THEN INSERT (a) VALUES (1)",
        "WHEN NOT MATCHED BY TARGET THEN INSERT DEFAULT VALUES",
        "WHEN NOT MATCHED THEN INSERT VALUES (1, DEFAULT)",
    ];
    for when in accepted {
        assert_accepted(&[&merge(when)]);
    }
    let rejected = [
        "",
        "WHEN NOT MATCHED THEN DELETE",
        "WHEN NOT MATCHED BY TARGET THEN UPDATE SET a = 1",
        "WHEN MATCHED THEN INSERT VALUES (1)",
        "WHEN NOT MATCHED BY SOURCE THEN INSERT VALUES (1)",
        "WHEN MATCHED BY SOURCE THEN DELETE",
        "WHEN NOT MATCHED THEN INSERT ROW",
        "WHEN NOT MATCHED THEN INSERT VALUES (1), (2)",
        "WHEN NOT MATCHED THEN INSERT (a) DEFAULT VALUES",
    ];
    for when in rejected {
        assert_rejected(&[&merge(when)]);
    }
    assert_rejected(&["MERGE INTO (SELECT 1) t USING u ON true WHEN MATCHED THEN DELETE"]);
}

#[test]
fn a_statement_that_changes_rows_takes_set_for_no_alias() {
    assert_accepted(&[
        "UPDATE t SET a = 1",
        "UPDATE t AS set SET a = 1",
        "INSERT INTO t DEFAULT VALUES",
        "INSERT INTO t (values) VALUES (1)",
    ]);
    assert_rejected(&[
        "UPDATE t set SET a = 1",
        "DELETE FROM t set",
        "INSERT INTO t (a) DEFAULT VALUES",
    ]);
}

/// `SET` and `VALUES` may name a table, so a statement without its table is told by what follows them:
/// the error is at the word, as it is where the word is reserved.
#[test]
fn a_statement_without_its_table_says_so_at_the_next_clause() {
    let table = |found: &str| ParseErrorKind::UnexpectedToken {
        found: FoundToken::Identifier(found.into()),
        expected: Expectation::Name(NamePosition::Table),
    };
    for (source, word, span) in [
        ("UPDATE SET a = 1", "SET", 7..10),
        ("EXPLAIN UPDATE SET a = 1", "SET", 15..18),
        ("INSERT INTO VALUES (1)", "VALUES", 12..18),
        ("INSERT INTO VALUES ('a', b)", "VALUES", 12..18),
        ("INSERT INTO VALUES (NULL, 1)", "VALUES", 12..18),
        ("INSERT INTO VALUES (DEFAULT)", "VALUES", 12..18),
        ("EXPLAIN INSERT INTO VALUES (TRUE)", "VALUES", 20..26),
    ] {
        assert_eq!(errors(source), [(table(word), span)], "{source}");
    }
    assert_accepted(&[
        "UPDATE set SET a = 1",
        "UPDATE set a SET a = 1",
        "UPDATE set AS a SET a = 1",
        "INSERT INTO values VALUES (1)",
        "INSERT INTO values (a) VALUES (1)",
        "INSERT INTO values (VALUES (1))",
        "INSERT INTO values (SELECT 1)",
        "INSERT INTO values (WITH x AS (SELECT 1) SELECT 1)",
    ]);
}

#[test]
fn only_values_follows_the_columns_of_an_insert() {
    let source = "INSERT INTO t (a) x VALUES (1)";
    let kind = ParseErrorKind::UnexpectedToken {
        found: FoundToken::Identifier("x".into()),
        expected: Expectation::Word(Word::other("VALUES")),
    };
    assert_eq!(errors(source), [(kind, 18..19)]);
}

#[test]
fn a_setting_can_be_null_and_analyse_is_an_option() {
    assert_accepted(&[
        "SET a = null",
        "SET LOCAL a.b TO NULL",
        "EXPLAIN (ANALYSE) SELECT 1",
        "EXPLAIN (ANALYSE false, VERBOSE) SELECT 1",
        "ANALYZE (ANALYSE) t",
    ]);
    assert_rejected(&[
        "SET a = null, 1",
        "SET a = 1, null",
        "EXPLAIN (all) SELECT 1",
    ]);
}

/// A dialect that lists a `FETCH` of its own keeps it after a query in brackets: `ansi::Query` asks
/// for the clause and not for `ansi`'s hook.
#[test]
fn a_fetch_after_a_query_in_brackets_belongs_to_the_query() {
    let source = "(SELECT 1 UNION SELECT 2) ORDER BY 1 OFFSET 1 ROW FETCH FIRST 5 ROWS ONLY";
    let parsed = tree(source);
    assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
    let query = parsed.syntax().first_child().unwrap();
    let kinds: Vec<_> = query.children().map(|node| node.kind()).collect();
    assert_eq!(
        kinds,
        [
            SyntaxKind::ParenthesizedQuery,
            SyntaxKind::OrderByClause,
            SyntaxKind::FetchClause,
        ]
    );
    // It is Postgres's own, which has no `PERCENT`.
    assert_rejected(&["(SELECT 1) FETCH FIRST 5 PERCENT ROWS ONLY"]);
}

#[test]
fn a_name_has_as_many_parts_as_its_object() {
    assert_accepted(&[
        "SET a.b.c.d = 1",
        "SHOW a.b.c.d",
        "DROP SCHEMA a",
        "CREATE TABLE a.b.c (d e.f.g)",
        "SELECT a.b.c.d",
    ]);
    assert_rejected(&["DROP SCHEMA a.b"]);
}

#[test]
fn an_index_key_is_a_column_a_call_or_an_expression_in_brackets() {
    assert_accepted(&[
        "CREATE INDEX i ON t (a, lower(b) DESC, s.f(c), (d || e) COLLATE \"C\", coalesce(f, g))",
        "CREATE INDEX i ON t (CAST(a AS text), (NULL))",
    ]);
    assert_rejected(&[
        "CREATE INDEX i ON t (a + 1)",
        "CREATE INDEX i ON t (1 a)",
        "CREATE INDEX i ON t (NULL a)",
        "CREATE INDEX i ON t (NULLS FIRST)",
        "CREATE INDEX i ON t (t.a)",
        "CREATE INDEX i ON t ((a) + 1)",
        "CREATE INDEX i ON t ((a, b))",
    ]);
}

#[test]
fn a_setting_is_no_label_after_a_dot() {
    assert_accepted(&[
        "SET a.date = 1",
        "SHOW a.b.volatile",
        "SELECT a.any FROM b.select",
    ]);
    assert_rejected(&[
        "SET a.any = 1",
        "SHOW a.b.select",
        "SHOW a.left",
        "SET ROLE current_user",
        "SET SESSION AUTHORIZATION current_user",
    ]);
}

#[test]
fn a_string_is_no_number() {
    assert_accepted(&[
        "COPY t FROM 'a.csv'",
        "SET NAMES 'utf8'",
        "CREATE EXTENSION e VERSION '1.0'",
        "SET SESSION AUTHORIZATION 'a'",
    ]);
    assert_rejected(&[
        "COPY t FROM 1",
        "COPY t TO $1",
        "SET NAMES 32",
        "CREATE EXTENSION e VERSION 9",
        "SET SESSION AUTHORIZATION 0",
        "SET ROLE 0",
        "SET TIME ZONE INTERVAL 1",
        "DO 1",
        "COMMENT ON TABLE t IS 1",
        "CREATE TYPE t AS ENUM (1)",
    ]);
}

#[test]
fn a_column_of_a_result_is_named_as_a_parameter() {
    assert_accepted(&[
        "CREATE FUNCTION f() RETURNS TABLE (left int, date text) LANGUAGE sql AS 'a'",
    ]);
    assert_rejected(&[
        "CREATE FUNCTION f() RETURNS TABLE (time int) LANGUAGE sql AS 'a'",
        "CREATE FUNCTION f() RETURNS TABLE (int b) LANGUAGE sql AS 'a'",
    ]);
}

#[test]
fn a_default_does_not_begin_with_not() {
    assert_accepted(&[
        "CREATE TABLE t (a boolean DEFAULT (NOT true) NOT NULL)",
        "ALTER TABLE t ADD COLUMN a int DEFAULT 1 NOT NULL",
    ]);
    assert_rejected(&[
        "CREATE TABLE t (a boolean DEFAULT NOT NULL)",
        "ALTER TABLE t ADD COLUMN a int DEFAULT NOT NULL",
        "CREATE DOMAIN d int DEFAULT NOT NULL",
    ]);
}

#[test]
fn a_keyword_can_name_a_type_or_an_option() {
    assert_accepted(&[
        "SELECT '1'::interval, a::bit, b::bit(3)",
        "CREATE TABLE t (a interval, b interval DEFAULT '1 day')",
        "EXPLAIN (values) SELECT 1",
        "EXPLAIN (left, analyze) SELECT 1",
    ]);
    assert_rejected(&[
        "SELECT '1'::values",
        "EXPLAIN (all) SELECT 1",
        "EXPLAIN (select) SELECT 1",
    ]);
}

#[test]
fn a_word_that_is_a_value_need_not_be_a_column() {
    assert_accepted(&[
        "COPY t FROM STDIN (FORMAT binary)",
        "SET x = left",
        "EXPLAIN (ANALYZE, VERBOSE) SELECT 1",
        "EXPLAIN (VALUES (1))",
        "INSERT INTO t (VALUES (1))",
        "GRANT a TO CURRENT_USER, SESSION_USER",
    ]);
    assert_rejected(&[
        "GRANT a TO user",
        "GRANT a TO current_date",
        "SET x = select",
    ]);
}

#[test]
fn a_setting_is_called_one() {
    for source in [
        "SET select = 1",
        "CREATE FUNCTION f() RETURNS int SET select = 1",
    ] {
        let start = source.find("select").unwrap();
        let setting = ParseErrorKind::UnexpectedToken {
            found: FoundToken::Keyword(Keyword::Select.into()),
            expected: Expectation::Name(NamePosition::Setting),
        };
        assert_eq!(errors(source), [(setting, start..start + 6)], "{source}");
    }
    assert_accepted(&[
        "SET values = 1",
        "CREATE FUNCTION f() RETURNS int SET a.b FROM CURRENT AS 'x'",
    ]);
    assert_rejected(&["SET left = 1", "SHOW left"]);
}

/// A type that no spelling names is a name, so its meaning is not known.
#[test]
fn a_type_postgres_lacks_has_no_meaning() {
    let parsed = tree("CREATE TABLE t (a BLOB, b BYTEA, c DEC(4, 2), d CHARACTER(3))");
    let nodes = parsed.syntax().descendants();
    let types: Vec<_> = nodes
        .filter(|node| node.kind() == SyntaxKind::DataType)
        .map(|node| {
            node.children()
                .any(|child| child.kind() == SyntaxKind::Path)
        })
        .collect();
    assert_eq!(types, [true, false, false, false]);
}
