//! Snowflake's own rules (D74): what it registers, what its documentation has and leaves out, and how
//! it groups. No database and no grammar checked any of it: each test names the page of
//! docs.snowflake.com/en it is from, and "not verified" marks what no page settles.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle_authoring::operator_form::{Symbol, Word};
use chronicle_authoring::spec::{NamePosition, Separator, Terminal};
use chronicle_authoring::{
    Expectation, FoundToken, IdentifierQuote, Keyword, KeywordClass, Parse, ParseErrorKind,
    SyntaxElement, SyntaxKind, SyntaxNode, parse,
};
use chronicle_dialects::snowflake;
use std::num::NonZeroU8;
use std::ops::Range;

fn tree(source: &str) -> Parse {
    parse(source, &snowflake::dialect())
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
    assert!(accepted.is_empty(), "Snowflake has no {accepted:#?}");
}

/// `source` has one error, where a word stands that names nothing there.
#[track_caller]
fn assert_reserved(source: &str, word: &str, span: Range<usize>) {
    let kind = ParseErrorKind::ReservedWordAsName {
        word: word.into(),
        quote: Some(IdentifierQuote::DoubleQuote),
    };
    assert_eq!(errors(source), [(kind, span)], "{source}");
}

/// `source` has one error: `found` where `expected` was needed.
#[track_caller]
fn assert_unexpected(source: &str, found: FoundToken, expected: Expectation, span: Range<usize>) {
    let kind = ParseErrorKind::UnexpectedToken { found, expected };
    assert_eq!(errors(source), [(kind, span)], "{source}");
}

fn word(text: &str) -> FoundToken {
    FoundToken::Identifier(text.into())
}

fn keyword(keyword: Keyword) -> FoundToken {
    FoundToken::Keyword(keyword.into())
}

/// What follows a whole statement.
fn statement_end() -> Expectation {
    Expectation::StatementEnd(Box::new([Separator::Terminator(Symbol::Semicolon)]))
}

fn symbol(symbol: Symbol) -> Expectation {
    Expectation::Symbol(symbol)
}

fn one_of(words: &[&str]) -> Expectation {
    let terminals = words.iter().map(|word| Terminal::Word(Word::other(word)));
    Expectation::OneOf(terminals.collect())
}

/// The first node of `kind` in the tree of `source`, by its text.
fn node(source: &str, kind: SyntaxKind) -> Option<String> {
    let mut nodes = tree(source).syntax().descendants();
    let node = nodes.find(|node| node.kind() == kind)?;
    Some(node.text().to_string())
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
    let snowflake = snowflake::dialect();
    let hooks = snowflake.syntax().hooks().iter();
    let mut names: Vec<_> = hooks.map(|slot| slot.name()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "AlterTable",
            "Case",
            "Cast",
            "Create",
            "Delete",
            "DerivedTable",
            "Drop",
            "Exists",
            "Extract",
            "Fetch",
            "From",
            "GroupBy",
            "Having",
            "In",
            "Insert",
            "Interval",
            "Join",
            "Limit",
            "Merge",
            "OrderBy",
            "Over",
            "Parenthesized",
            "ParenthesizedQuery",
            "Position",
            "Quantified",
            "QuantifiedLike",
            "Query",
            "Select",
            "TypedLiteral",
            "Update",
            "Where",
        ]
    );
}

/// `sql-reference/reserved-keywords`: "Reserved by ANSI", "by Snowflake" and "by Snowflake and
/// others". `ASC` and `DESC` are in its text and not in its table: not verified.
#[test]
fn a_reserved_word_is_no_name() {
    let words = snowflake::dialect().words().clone();
    for word in [
        "SELECT",
        "ROW",
        "START",
        "TRIGGER",
        "ILIKE",
        "MINUS",
        "QUALIFY",
        "REGEXP",
        "INCREMENT",
        "SAMPLE",
        "ASC",
        "DESC",
    ] {
        assert_eq!(
            words.keyword_class(word),
            Some(KeywordClass::Reserved),
            "{word}"
        );
        assert!(
            !words.may_be_name(word, NamePosition::Column)
                && !words.may_be_name(word, NamePosition::Table)
                && !words.may_be_name(word, NamePosition::Label),
            "{word}"
        );
    }
    assert_error_at("SELECT start FROM t", 7..12);
    assert_error_at("SELECT a FROM trigger", 14..21);
    assert_reserved("SELECT a AS sample FROM t", "SAMPLE", 12..18);
    assert_reserved("SELECT t.row FROM t", "ROW", 9..12);
    assert_error_at("CREATE TABLE t (minus INT)", 16..21);
    assert_accepted(&["SELECT \"start\", t.\"row\" FROM \"trigger\" t"]);
}

/// The words the page does not have are names. `USER` and `VALUE` are two of SQL:2023's.
#[test]
fn a_word_that_is_not_on_the_page_is_a_name() {
    assert_accepted(&[
        "SELECT user, value, date, year, position, offset FROM t",
        "SELECT a year, b value FROM t",
        "SELECT a FROM user, database.schema.view",
        "CREATE TABLE key (primary_key INT, type INT, value INT)",
    ]);
}

/// "Cannot be used as column reference in a scalar expression." Whether such a word may qualify a
/// column is not verified: `true.a` is left out.
#[test]
fn some_words_begin_no_expression_but_name_the_rest() {
    for word in ["cast", "try_cast", "when", "case"] {
        assert_rejected(&[&format!("SELECT {word} FROM t")]);
        assert_accepted(&[
            &format!("SELECT t.{word}, a AS {word} FROM t"),
            &format!("CREATE TABLE t ({word} INT)"),
        ]);
    }
    assert_unexpected(
        "SELECT true.a FROM t",
        word("true"),
        Expectation::SelectItem,
        7..11,
    );
    assert_unexpected(
        "SELECT try_cast FROM t",
        word("try_cast"),
        Expectation::SelectItem,
        7..15,
    );
    assert_eq!(
        node("SELECT true, t.true FROM t", SyntaxKind::ColumnRef).as_deref(),
        Some("t.true")
    );
}

/// "Cannot be used as table name or alias in a FROM clause", `OUTER` by the page's text. A label
/// of a query's column is no alias of a `FROM`.
#[test]
fn a_word_of_a_join_is_no_table_and_no_alias() {
    for word in [
        "cross", "full", "inner", "join", "lateral", "left", "natural", "outer", "right", "using",
    ] {
        assert_rejected(&[
            &format!("SELECT a FROM {word}"),
            &format!("SELECT a FROM t AS {word}"),
        ]);
        assert_accepted(&[&format!("SELECT {word}, a AS {word} FROM t")]);
    }
    assert_unexpected(
        "SELECT a FROM left",
        word("left"),
        Expectation::TableReference,
        14..18,
    );
    assert_reserved("SELECT a FROM t AS right", "RIGHT", 19..24);
    assert_accepted(&["SELECT LEFT(a, 1), RIGHT(a, 1) FROM t LEFT JOIN u ON a = b"]);
}

/// "Cannot be used as a column name in CREATE TABLE DDL."
#[test]
fn constraint_names_a_column_but_in_a_create_table() {
    assert_accepted(&["SELECT constraint FROM t"]);
    assert_unexpected(
        "CREATE TABLE t (constraint INT)",
        FoundToken::Symbol(Symbol::RParen),
        one_of(&["PRIMARY", "UNIQUE", "FOREIGN", "CHECK"]),
        30..31,
    );
}

/// "Cannot be used as column name (reserved by ANSI)." Each is a function with and without brackets
/// (`sql-reference/functions/current_date` and the others).
#[test]
fn the_functions_without_brackets_are_no_columns() {
    for word in [
        "CURRENT_DATE",
        "CURRENT_TIME",
        "CURRENT_TIMESTAMP",
        "CURRENT_USER",
        "LOCALTIME",
        "LOCALTIMESTAMP",
    ] {
        let source = format!("SELECT {word} FROM t");
        assert_eq!(
            node(&source, SyntaxKind::BareCallExpr).as_deref(),
            Some(word)
        );
        assert_accepted(&[&source, &format!("SELECT {word}() FROM t")]);
        assert_error_at(&format!("CREATE TABLE t ({word} INT)"), 16..16 + word.len());
    }
    assert_accepted(&["SELECT CURRENT_TIMESTAMP(3), LOCALTIMESTAMP(0)"]);
}

/// Each begins or ends what a query is made of, so none is a name here, though the page does not have
/// them: not verified.
#[test]
fn a_word_the_grammar_needs_is_no_name() {
    let words = snowflake::dialect().words().clone();
    for word in ["END", "EXCEPT", "LIMIT", "RECURSIVE"] {
        assert_eq!(words.keyword_class(word), Some(KeywordClass::NonReserved));
        assert!(words.is_reserved_as_name(word), "{word}");
    }
    // These two are names, but no alias without `AS`.
    assert_accepted(&[
        "SELECT a FROM t OFFSET 1 FETCH 2",
        "SELECT fetch, offset FROM t",
    ]);
}

/// `sql-reference/name-resolution`: `database.schema.object`. A path longer than a column's is not
/// verified.
#[test]
fn a_name_has_as_many_parts_as_its_object() {
    assert_accepted(&[
        "SELECT d.s.t.a, d.s.f(1) FROM d.s.t",
        "DROP SCHEMA d.s",
        "DROP INDEX s.t.i",
        "DROP INDEX d.s.t.i",
    ]);
    assert_rejected(&[
        "SELECT a FROM x.d.s.t",
        "SELECT x.d.s.t.a",
        "SELECT x.d.s.f(1)",
        "DROP SCHEMA x.d.s",
    ]);
    let kind = ParseErrorKind::TooManyNameParts {
        position: NamePosition::Table,
        most: NonZeroU8::new(3).unwrap(),
    };
    assert_eq!(errors("SELECT a FROM x.d.s.t"), [(kind, 14..21)]);
    // The table before an index is a whole name of its own.
    assert_unexpected(
        "DROP INDEX x.d.s.t.i",
        FoundToken::Symbol(Symbol::Dot),
        statement_end(),
        18..19,
    );
}

/// `sql-reference/operators-query`.
#[test]
fn only_union_has_a_quantifier() {
    assert_accepted(&[
        "SELECT 1 UNION SELECT 2",
        "SELECT 1 UNION ALL SELECT 2",
        "SELECT 1 UNION DISTINCT SELECT 2",
        "SELECT 1 EXCEPT SELECT 2 INTERSECT SELECT 3 ORDER BY 1",
    ]);
    assert_rejected(&[
        "SELECT 1 EXCEPT ALL SELECT 2",
        "SELECT 1 EXCEPT DISTINCT SELECT 2",
        "SELECT 1 INTERSECT ALL SELECT 2",
        "SELECT 1 INTERSECT DISTINCT SELECT 2",
    ]);
    assert_unexpected(
        "SELECT 1 EXCEPT ALL SELECT 2",
        keyword(Keyword::All),
        Expectation::Word(Keyword::Select.into()),
        16..19,
    );
    // `MINUS` is a set operator that is not supported yet, and never the alias it was.
    assert_rejected(&["SELECT 1 a FROM t MINUS SELECT 2"]);
}

/// `source` has one error, at `span`.
#[track_caller]
fn assert_error_at(source: &str, at: Range<usize>) {
    let found: Vec<_> = errors(source).into_iter().map(|(_, span)| span).collect();
    assert_eq!(found, [at], "{source}");
}

/// `sql-reference/functions/count`, `sum` and `array_agg`: `DISTINCT` alone. No page excludes an `ALL`:
/// left out, not verified.
#[test]
fn an_argument_is_distinct_but_not_all() {
    assert_accepted(&["SELECT COUNT(DISTINCT a), COUNT(*) FROM t"]);
    assert_unexpected(
        "SELECT COUNT(ALL a) FROM t",
        keyword(Keyword::All),
        Expectation::Expression,
        13..16,
    );
}

/// `sql-reference/operators-logical` has `NOT`, `AND`, `OR` in this order, `operators-arithmetic` the
/// usual one, and `data-type-conversion` puts `::` above a sign. Where `||`, the comparisons, `IS`
/// and `IN` stand is not verified: as in `ansi`.
#[test]
fn operators_group_as_the_documentation_says() {
    assert_eq!(item("NOT a AND b OR c"), "<<<NOT a> AND b> OR c>");
    assert_eq!(item("a + b * c"), "<a + <b * c>>");
    assert_eq!(item("-a::INT"), "<- <a :: INT>>");
    assert_eq!(item("a || b = c"), "<<a || b> = c>");
    assert_eq!(item("a = b IS NULL"), "<<a = b> IS NULL>");
    assert_eq!(item("a IN (1) = b"), "<<a IN (1)> = b>");
}

/// `sql-reference/functions/is-null` and `is-distinct-from`. No page has `IS TRUE`, `IS FALSE` or `IS
/// UNKNOWN` (`functions/is-null`, `data-types-logical`, `ternary-logic`), and none excludes them: kept,
/// not verified.
#[test]
fn is_tests_for_a_truth_value_and_compares_with_distinct_from() {
    assert_accepted(&[
        "SELECT a IS NULL, a IS NOT NULL",
        "SELECT a IS DISTINCT FROM b, a IS NOT DISTINCT FROM b",
        "SELECT a IS TRUE, a IS NOT TRUE, a IS FALSE, a IS NOT FALSE",
        "SELECT unknown, a IS UNKNOWN, a IS NOT UNKNOWN FROM t",
    ]);
    assert_eq!(item("a = b IS NOT TRUE"), "<<a = b> IS NOT TRUE>");
    assert_eq!(item("NOT a IS UNKNOWN"), "<NOT <a IS UNKNOWN>>");
}

/// `sql-reference/functions/in`.
#[test]
fn the_right_side_of_in_is_in_brackets() {
    assert_accepted(&[
        "SELECT 1 IN (1, 2)",
        "SELECT (a, b) NOT IN ((1, 2), (3, 4)) FROM t",
        "SELECT a IN (SELECT b FROM u) FROM t",
    ]);
    assert_unexpected("SELECT a IN b", word("b"), symbol(Symbol::LParen), 12..13);
    assert_eq!(item("a IN (1) AND b"), "<<a IN (1)> AND b>");
}

/// `sql-reference/operators-subquery`: a query in brackets. `SOME` is `ANY`'s synonym
/// (`reserved-keywords`), and `functions/in` has `<> ALL`.
#[test]
fn a_quantifier_follows_a_comparison_and_holds_a_query() {
    for comparison in ["=", "!=", "<>", "<", "<=", ">", ">="] {
        for quantifier in ["ANY", "ALL", "SOME"] {
            assert_accepted(&[&format!("SELECT a {comparison} {quantifier} (SELECT 1)")]);
        }
    }
    assert_rejected(&[
        "SELECT a = ANY (1)",
        "SELECT ANY (SELECT 1)",
        "SELECT a + ALL (SELECT 1)",
        "SELECT a = ANY b",
    ]);
    assert_eq!(
        node("SELECT a = ANY (SELECT 1)", SyntaxKind::QuantifiedExpr).as_deref(),
        Some("ANY (SELECT 1)")
    );
    assert_unexpected(
        "SELECT a = ANY (1)",
        FoundToken::Number,
        Expectation::Word(Keyword::Select.into()),
        16..17,
    );
}

/// `sql-reference/functions/like`, `like_any` and `like_all`. More than one pattern is not supported
/// yet. No page has `SIMILAR TO`: left out, not verified.
#[test]
fn like_takes_an_escape_and_a_quantifier() {
    assert_accepted(&[
        "SELECT a LIKE 'x', a NOT LIKE 'x!%' ESCAPE '!'",
        "SELECT a LIKE ANY ('x')",
        "SELECT a LIKE ALL (SELECT b FROM u)",
        "SELECT a LIKE ANY ('x!%') ESCAPE '!'",
        "SELECT LIKE(a, 'x'), ILIKE(a, 'x'), RLIKE(a, 'x')",
    ]);
    assert_rejected(&[
        "SELECT a NOT LIKE ANY ('x')",
        "SELECT a LIKE SOME ('x')",
        "SELECT a LIKE ANY 'x'",
        "SELECT a SIMILAR TO 'x'",
    ]);
    assert_eq!(item("a LIKE ANY ('x')"), "<a LIKE ANY ('x')>");
    assert_eq!(
        node(
            "SELECT a LIKE ALL ((b)) ESCAPE '!'",
            SyntaxKind::TernaryExpression
        )
        .as_deref(),
        Some("a LIKE ALL ((b)) ESCAPE '!'")
    );
    assert_unexpected(
        "SELECT a NOT LIKE ANY ('x')",
        keyword(Keyword::Any),
        Expectation::Expression,
        18..21,
    );
    assert_unexpected(
        "SELECT a SIMILAR TO 'x'",
        keyword(Keyword::To),
        statement_end(),
        17..19,
    );
}

/// `sql-reference/operators-subquery`.
#[test]
fn exists_takes_a_query() {
    assert_accepted(&["SELECT EXISTS (SELECT 1), NOT EXISTS (SELECT 1)"]);
    assert_rejected(&["SELECT EXISTS (1)", "SELECT EXISTS (SELECT 1) OVER ()"]);
    assert_unexpected(
        "SELECT EXISTS (1)",
        FoundToken::Number,
        Expectation::Word(Keyword::Select.into()),
        15..16,
    );
}

/// `sql-reference/functions/trim`, `substr` and `position`: calls with commas, and `x IN y` for
/// `POSITION` alone. No page has `OVERLAY`, `STRUCT` or `ARRAY[..]`: each is a name, and the form is left
/// out, not verified.
#[test]
fn the_functions_of_a_string_take_commas() {
    assert_accepted(&[
        "SELECT TRIM(a), TRIM(a, 'x'), SUBSTRING(a, 1, 2)",
        "SELECT POSITION('x', a), POSITION('x', a, 2), POSITION('x' IN a)",
        "SELECT position FROM t WHERE position NOT IN ('a')",
        "SELECT POSITION('x', CASE WHEN a IN (1) THEN b END)",
        "SELECT POSITION(CASE WHEN a IN (1) THEN 'x' END, b)",
        "SELECT POSITION(t.case, b, CASE WHEN a IN (1) THEN 1 END) FROM t",
        "SELECT POSITION(CASE WHEN a IN (1) THEN CASE b WHEN 1 THEN 'x' END END IN b)",
        "SELECT POSITION(t.case IN b) FROM t",
    ]);
    assert_rejected(&[
        "SELECT TRIM(BOTH 'x' FROM a)",
        "SELECT TRIM('x' FROM a)",
        "SELECT SUBSTRING(a FROM 1 FOR 2)",
        "SELECT POSITION('x')",
        "SELECT POSITION('x', a, 1, 2)",
        "SELECT OVERLAY(a PLACING 'x' FROM 1)",
        "SELECT STRUCT(1 AS a)",
        "SELECT ARRAY[1, 2]",
    ]);
    assert_unexpected(
        "SELECT ARRAY[1, 2]",
        FoundToken::Symbol(Symbol::LBracket),
        statement_end(),
        12..13,
    );
    assert_eq!(
        node("SELECT POSITION('x' IN a)", SyntaxKind::BinaryExpression).as_deref(),
        Some("'x' IN a")
    );
    let case = "CASE WHEN a IN (1) THEN 'x' END IN b";
    assert_eq!(
        node(
            &format!("SELECT POSITION({case})"),
            SyntaxKind::BinaryExpression
        )
        .as_deref(),
        Some(case)
    );
    // Each of these reports what follows its error too.
    for (source, found, span) in [
        ("SELECT TRIM(BOTH 'x' FROM a)", FoundToken::String, 17..20),
        (
            "SELECT SUBSTRING(a FROM 1 FOR 2)",
            keyword(Keyword::From),
            19..23,
        ),
        (
            "SELECT OVERLAY(a PLACING 'x' FROM 1)",
            word("PLACING"),
            17..24,
        ),
        ("SELECT STRUCT(1 AS a)", keyword(Keyword::As), 16..18),
    ] {
        let kind = ParseErrorKind::UnexpectedToken {
            found,
            expected: symbol(Symbol::RParen),
        };
        assert_eq!(errors(source).first(), Some(&(kind, span)), "{source}");
    }
    assert_unexpected(
        "SELECT POSITION('x')",
        FoundToken::Symbol(Symbol::RParen),
        symbol(Symbol::Comma),
        19..20,
    );
}

/// `sql-reference/data-types-datetime`, "Interval literals", "Interval constants" and the forms of a
/// date. A plural unit and a precision are not supported yet.
#[test]
fn a_date_and_an_interval_are_written_with_a_string() {
    assert_accepted(&[
        "SELECT INTERVAL '1 year, 2 days', INTERVAL '3' DAY, INTERVAL '1-1' YEAR TO MONTH",
        "SELECT INTERVAL '1 01:01:01' DAY TO SECOND, INTERVAL '1' MINUTE TO SECOND",
        "SELECT DATE '2024-08-14', TIME '10:03:56', TIMESTAMP '2024-08-15 10:59:43'",
    ]);
    assert_rejected(&[
        "SELECT INTERVAL 1 DAY",
        "SELECT INTERVAL '1' MONTH TO YEAR",
        "SELECT INTERVAL '1' YEAR TO DAY",
        "SELECT INTERVAL '1' QUARTER + a",
        "SELECT DATE 1",
        "SELECT DATETIME '2024-08-14'",
    ]);
    assert_unexpected(
        "SELECT INTERVAL 1 DAY",
        FoundToken::Number,
        Expectation::Named("a string".into()),
        16..17,
    );
    assert_unexpected(
        "SELECT INTERVAL '1' YEAR TO DAY",
        word("DAY"),
        one_of(&["MONTH"]),
        28..31,
    );
    assert_unexpected(
        "SELECT DATETIME '2024-08-14'",
        FoundToken::String,
        statement_end(),
        16..28,
    );
}

/// `sql-reference/data-types-datetime`: a unit after the string is one of six, or its plural, which is
/// not supported yet (D93). A week and a quarter are units inside the string alone. None is the label it
/// would be read as.
#[test]
fn a_unit_an_interval_does_not_have_is_no_label() {
    let units = ["YEAR", "MONTH", "DAY", "HOUR", "MINUTE", "SECOND"];
    for unit in [
        "week", "quarter", "years", "quarters", "months", "weeks", "days", "hours", "minutes",
        "seconds",
    ] {
        let source = format!("SELECT INTERVAL '1' {unit}");
        let span = 20..20 + unit.len();
        if ["week", "weeks", "quarter", "quarters"].contains(&unit) {
            assert_unexpected(&source, word(unit), one_of(&units), span);
        } else {
            let [(ParseErrorKind::NotSupportedYet { construct, .. }, found)] = &errors(&source)[..]
            else {
                panic!("{source}: {:?}", errors(&source));
            };
            assert_eq!(construct.to_string(), unit.to_uppercase(), "{source}");
            assert_eq!(*found, span, "{source}");
        }
        assert_accepted(&[
            &format!("SELECT a {unit}, {unit} FROM {unit}"),
            &format!("SELECT INTERVAL '1' AS {unit}"),
            &format!("SELECT INTERVAL '1' DAY {unit}"),
            &format!("SELECT INTERVAL '1 {unit}', INTERVAL '1 {unit}' a"),
        ]);
    }
}

/// `sql-reference/functions-window-syntax`.
#[test]
fn a_window_is_written_in_brackets_where_it_is_used() {
    assert_accepted(&[
        "SELECT SUM(a) OVER ()",
        "SELECT SUM(a) OVER (PARTITION BY b ORDER BY c DESC NULLS LAST ROWS 2 PRECEDING)",
        "SELECT SUM(a) OVER (ORDER BY c RANGE BETWEEN 1 FOLLOWING AND UNBOUNDED FOLLOWING)",
        "SELECT SUM(a) OVER (ORDER BY c ROWS CURRENT ROW)",
        "SELECT window_start FROM t",
    ]);
    assert_unexpected(
        "SELECT SUM(a) OVER w",
        word("w"),
        symbol(Symbol::LParen),
        19..20,
    );
    assert_rejected(&[
        "SELECT a FROM t WINDOW w AS (ORDER BY a)",
        "SELECT SUM(a) OVER (w)",
        "SELECT SUM(a) OVER (ORDER BY c GROUPS 1 PRECEDING)",
        "SELECT SUM(a) OVER (ORDER BY c ROWS 1 FOLLOWING)",
        "SELECT SUM(a) OVER (ORDER BY c ROWS UNBOUNDED FOLLOWING)",
        "SELECT SUM(a) OVER (ROWS BETWEEN UNBOUNDED FOLLOWING AND CURRENT ROW)",
        "SELECT SUM(a) OVER (ROWS BETWEEN CURRENT ROW AND UNBOUNDED PRECEDING)",
    ]);
    assert_unexpected(
        "SELECT a FROM t WINDOW w AS (ORDER BY a)",
        keyword(Keyword::Window),
        statement_end(),
        16..22,
    );
    assert_unexpected(
        "SELECT SUM(a) OVER (ORDER BY c GROUPS 1 PRECEDING)",
        word("GROUPS"),
        symbol(Symbol::RParen),
        31..37,
    );
    assert_unexpected(
        "SELECT SUM(a) OVER (ORDER BY c ROWS 1 FOLLOWING)",
        FoundToken::Keyword(Word::other("FOLLOWING")),
        one_of(&["PRECEDING"]),
        38..47,
    );
}

/// `sql-reference/constructs/limit`: whole numbers, `NULL`, `''` and `$$$$`. A string
/// that is not empty is on the list of what is accepted wrongly.
#[test]
fn a_limit_is_a_constant() {
    assert_accepted(&[
        "SELECT a FROM t LIMIT 1",
        "SELECT a FROM t LIMIT 1 OFFSET 2",
        "SELECT a FROM t LIMIT NULL OFFSET ''",
        "SELECT a FROM t LIMIT $$$$ OFFSET NULL",
        "(SELECT 1) UNION (SELECT 2) LIMIT 1",
    ]);
    let count = || Expectation::Named("a whole number".into());
    assert_unexpected("SELECT a FROM t LIMIT a", word("a"), count(), 22..23);
    assert_unexpected(
        "SELECT a FROM t LIMIT 1.5",
        FoundToken::Number,
        count(),
        22..25,
    );
    assert_rejected(&[
        "SELECT a FROM t LIMIT 1 + 1",
        "SELECT a FROM t LIMIT (1)",
        "SELECT a FROM t LIMIT 1 OFFSET 2 ROWS",
        "SELECT a FROM t LIMIT 1 FETCH 2",
    ]);
}

/// `sql-reference/constructs/join`: a condition is optional but after `CROSS` and `NATURAL`, which
/// have none.
#[test]
fn a_join_may_leave_out_its_condition() {
    assert_accepted(&[
        "SELECT * FROM a JOIN b",
        "SELECT * FROM a INNER JOIN b JOIN c ON a.x = c.x",
        "SELECT * FROM a LEFT OUTER JOIN b USING (x)",
        "SELECT * FROM a CROSS JOIN b",
        "SELECT * FROM a NATURAL FULL JOIN b",
    ]);
    assert_unexpected(
        "SELECT * FROM a CROSS JOIN b ON a.x = b.x",
        keyword(Keyword::On),
        statement_end(),
        29..31,
    );
    assert_rejected(&[
        "SELECT * FROM a CROSS JOIN b USING (x)",
        "SELECT * FROM a NATURAL JOIN b ON a.x = b.x",
        "SELECT * FROM a NATURAL CROSS JOIN b",
    ]);
}

/// `sql-reference/constructs/with` has no hint before the query.
#[test]
fn a_with_query_has_no_hint() {
    assert_accepted(&["WITH RECURSIVE a (x) AS (SELECT 1), b AS (SELECT 2) SELECT * FROM a, b"]);
    assert_unexpected(
        "WITH a AS MATERIALIZED (SELECT 1) SELECT * FROM a",
        word("MATERIALIZED"),
        symbol(Symbol::LParen),
        10..22,
    );
    assert_rejected(&["WITH a AS NOT MATERIALIZED (SELECT 1) SELECT * FROM a"]);
}

/// `sql-reference/intro-summary-data-types` and the page of each kind.
#[test]
fn the_types_of_the_documentation_are_known() {
    for name in [
        "NUMBER(10, 2)",
        "DEC",
        "TINYINT",
        "BYTEINT",
        "FLOAT8",
        "DOUBLE",
        "DOUBLE PRECISION",
        "STRING",
        "TEXT(10)",
        "NVARCHAR2(5)",
        "CHAR VARYING",
        "VARBINARY",
        "BOOLEAN",
        "DATETIME",
        "TIMESTAMP_NTZ(9)",
        "TIMESTAMPLTZ",
        "TIMESTAMP WITH LOCAL TIME ZONE",
        "TIMESTAMP WITHOUT TIME ZONE",
        "TIMESTAMP WITH TIME ZONE",
        "UUID",
        "VARIANT",
        "ARRAY",
        "GEOGRAPHY",
        "s.my_type",
    ] {
        assert_accepted(&[
            &format!("CREATE TABLE t (a {name})"),
            &format!("SELECT a::{name}"),
        ]);
    }
    // `sql-reference/data-types-user-defined`: a name is a type somebody made. These are no types.
    assert_rejected(&[
        "SELECT CAST(a AS ARRAY<INT>)",
        "SELECT CAST(a AS STRUCT<b INT>)",
    ]);
    assert_unexpected(
        "SELECT CAST(a AS ARRAY<INT>)",
        FoundToken::Symbol(Symbol::Lt),
        symbol(Symbol::RParen),
        22..23,
    );
}

/// `sql-reference/data-types-text` and `data-types-datetime`: a type of several words is one type, and
/// none of them the label of its column. No page has `CHARACTER VARYING`, and none excludes it: kept,
/// not verified.
#[test]
fn a_type_of_several_words_keeps_them_all() {
    for name in [
        "CHARACTER VARYING",
        "CHARACTER VARYING(3)",
        "CHAR VARYING",
        "CHAR VARYING(3)",
        "NCHAR VARYING",
        "NCHAR VARYING(3)",
        "DOUBLE PRECISION",
        "TIMESTAMP WITHOUT TIME ZONE",
        "TIMESTAMP WITH TIME ZONE",
        "TIMESTAMP WITH LOCAL TIME ZONE",
    ] {
        for source in [
            format!("SELECT a::{name}"),
            format!("SELECT CAST(a AS {name})"),
            format!("CREATE TABLE t (a {name} NOT NULL)"),
        ] {
            assert_accepted(&[&source]);
            assert_eq!(
                node(&source, SyntaxKind::DataType).as_deref(),
                Some(name),
                "{source}"
            );
            assert_eq!(node(&source, SyntaxKind::Alias), None, "{source}");
        }
    }
}

/// `sql-reference/data-types-unsupported`.
#[test]
fn the_types_snowflake_says_it_lacks_are_rejected() {
    assert_reserved("CREATE TABLE t (b BLOB)", "BLOB", 18..22);
    assert_reserved("CREATE TABLE t (b CLOB)", "CLOB", 18..22);
    assert_reserved("SELECT CAST(a AS enum)", "ENUM", 17..21);
    assert_accepted(&["SELECT blob, clob FROM enum"]);
}

/// `sql-reference/binary-input-output`: "each byte is represented by two characters". Whether an odd
/// one is refused is not verified.
#[test]
fn a_hex_string_has_whole_bytes() {
    assert_accepted(&["SELECT X'41', x''"]);
    assert_eq!(
        errors("SELECT X'4'"),
        [(ParseErrorKind::OddHexDigits, 7..11)]
    );
}

/// `sql-reference/sql/create-table` and `create-table-constraint`.
#[test]
fn a_column_of_a_table_has_a_type_unless_a_query_gives_it() {
    assert_accepted(&[
        "CREATE TABLE t (a INT NOT NULL DEFAULT 1, b INT PRIMARY KEY, c INT REFERENCES u (x))",
        "CREATE OR REPLACE TEMPORARY TABLE t (a INT, CONSTRAINT c UNIQUE (a), CHECK (a > 0))",
        "CREATE TABLE IF NOT EXISTS t (a INT, FOREIGN KEY (a) REFERENCES u (b))",
        "CREATE TABLE t AS SELECT 1",
        "CREATE TABLE t (a, b) AS SELECT 1, 2",
        "CREATE TABLE t (a INT, b) AS SELECT 1, 2",
        "CREATE TABLE t (a NUMBER(10, 2), CONSTRAINT c CHECK (a > 100)) AS SELECT 1",
        // The syntax of `CREATE TABLE ... AS SELECT` has no `TEMPORARY`, an example has `TRANSIENT`:
        // kept, not verified.
        "CREATE TEMP TABLE t AS SELECT 1",
        // `NULL` is in no list of a column's properties, and no page excludes it: kept, not verified.
        "CREATE TABLE t (a INT NULL, b INT NULL DEFAULT 1)",
        "ALTER TABLE t ADD COLUMN a INT NULL",
    ]);
    assert_unexpected(
        "CREATE TABLE t (a, b INT)",
        FoundToken::Symbol(Symbol::Comma),
        Expectation::Name(NamePosition::DataType),
        17..18,
    );
    assert_rejected(&[
        "CREATE TABLE t (a INT, b)",
        "CREATE TABLE t (a PRIMARY KEY)",
        // "The OR REPLACE and IF NOT EXISTS clauses are mutually exclusive."
        "CREATE OR REPLACE TABLE IF NOT EXISTS t (a INT)",
        // The syntax of `CREATE TABLE ... AS SELECT` has no `IF NOT EXISTS`: not verified.
        "CREATE TABLE IF NOT EXISTS t AS SELECT 1",
        "CREATE TABLE IF NOT EXISTS t (a INT) AS SELECT 1",
    ]);
    assert_unexpected(
        "CREATE OR REPLACE TABLE IF NOT EXISTS t (a INT)",
        keyword(Keyword::Not),
        Expectation::OneOf(Box::new([Symbol::LParen.into(), Keyword::As.into()])),
        27..30,
    );
    assert_unexpected(
        "CREATE TABLE IF NOT EXISTS t AS SELECT 1",
        keyword(Keyword::As),
        symbol(Symbol::LParen),
        29..31,
    );
}

/// The rule above for a list too long to look past before it is read.
#[test]
fn a_long_list_of_columns_needs_its_types_too() {
    let typed = (0..200).map(|n| format!("c{n} NUMBER(10, 2)"));
    let typed: Vec<_> = typed.collect();
    let typed = typed.join(", ");
    assert_accepted(&[
        &format!("CREATE TABLE t ({typed})"),
        &format!(
            "CREATE TABLE t ({typed}, CONSTRAINT c PRIMARY KEY (c0), UNIQUE (c1), CHECK (c2 > 0))"
        ),
        &format!("CREATE TABLE t ({typed}, b) AS SELECT 1"),
        &format!("CREATE TABLE t ({typed}) AS SELECT 1"),
    ]);
    for column in ["b", "b PRIMARY KEY", "b NOT NULL", "b DEFAULT 1"] {
        for source in [
            format!("CREATE TABLE t ({typed}, {column})"),
            format!("CREATE TABLE t ({column}, {typed})"),
        ] {
            let expected = Expectation::Word(Keyword::As.into());
            let kind = ParseErrorKind::UnexpectedEof { expected };
            let end = source.len();
            assert_eq!(errors(&source), [(kind, end..end)], "{column}");
        }
    }
}

/// `sql-reference/sql/create-view`.
#[test]
fn a_view_has_names_and_a_query() {
    assert_accepted(&[
        "CREATE VIEW v AS SELECT 1",
        "CREATE OR REPLACE TEMP VIEW v (a, b) AS SELECT 1, 2",
        "CREATE VIEW IF NOT EXISTS v AS SELECT 1",
    ]);
    assert_unexpected(
        "CREATE VIEW v (a INT) AS SELECT 1",
        word("INT"),
        symbol(Symbol::RParen),
        17..20,
    );
    assert_rejected(&[
        "CREATE VIEW v (a, b)",
        "CREATE OR REPLACE VIEW IF NOT EXISTS v AS SELECT 1",
    ]);
}

/// `sql-reference/sql/drop-table`, `drop-schema`, `drop-view` and `drop-index`.
#[test]
fn a_drop_names_one_object() {
    assert_accepted(&[
        "DROP TABLE IF EXISTS t CASCADE",
        "DROP SCHEMA s RESTRICT",
        "DROP VIEW IF EXISTS v",
        "DROP INDEX IF EXISTS t.i",
    ]);
    assert_rejected(&[
        "DROP TABLE a, b",
        "DROP VIEW v CASCADE",
        "DROP INDEX t.i RESTRICT",
    ]);
    assert_unexpected(
        "DROP TABLE a, b",
        FoundToken::Symbol(Symbol::Comma),
        statement_end(),
        12..13,
    );
    for (source, expected) in [
        ("DROP INDEX i", symbol(Symbol::Dot)),
        ("DROP INDEX t.", Expectation::NameAfterDot),
    ] {
        let kind = ParseErrorKind::UnexpectedEof { expected };
        let end = source.len();
        assert_eq!(errors(source), [(kind, end..end)], "{source}");
    }
    assert_reserved("DROP INDEX t.select", "SELECT", 13..19);
    assert_unexpected(
        "DROP INDEX t.'s'",
        FoundToken::String,
        Expectation::NameAfterDot,
        13..16,
    );
}

/// `sql-reference/sql/alter-table` and `alter-table-column`. More than one column in a command is
/// not supported yet. The page says that one `ADD` can add several and shows no way to write a second:
/// left out, not verified.
#[test]
fn an_alter_table_has_one_action() {
    assert_accepted(&[
        "ALTER TABLE IF EXISTS t RENAME TO u",
        "ALTER TABLE t RENAME COLUMN a TO b",
        "ALTER TABLE t ADD a INT NOT NULL",
        "ALTER TABLE t ADD COLUMN a INT DEFAULT 1",
        "ALTER TABLE t ADD CONSTRAINT c PRIMARY KEY (a)",
        "ALTER TABLE t DROP COLUMN IF EXISTS a CASCADE",
        "ALTER TABLE t ALTER COLUMN a SET DATA TYPE VARCHAR(50)",
        "ALTER TABLE t ALTER a TYPE INT",
    ]);
    assert_rejected(&[
        "ALTER TABLE t RENAME a TO b",
        "ALTER TABLE t ADD COLUMN a",
        "ALTER TABLE t ADD COLUMN CONSTRAINT c UNIQUE (a)",
        "ALTER TABLE t DROP a, DROP b",
        "ALTER TABLE t ADD a INT, ADD b INT",
        "ALTER TABLE t ALTER a TYPE INT, ALTER b TYPE INT",
    ]);
    assert_unexpected(
        "ALTER TABLE t RENAME a TO b",
        word("a"),
        one_of(&["TO", "COLUMN"]),
        21..22,
    );
    assert_unexpected(
        "ALTER TABLE t ADD a INT, ADD b INT",
        FoundToken::Symbol(Symbol::Comma),
        statement_end(),
        23..24,
    );
}

/// `sql-reference/sql/insert`, `update` and `delete`. No page has an alias of the
/// changed table, and none excludes it: kept, not verified. Nor has one a `DEFAULT` in an `UPDATE`:
/// left out, not verified.
#[test]
fn the_statements_that_change_rows_have_no_returning() {
    assert_accepted(&[
        "INSERT INTO t (a, b) VALUES (1, DEFAULT), (NULL, 2)",
        "INSERT INTO t SELECT 1",
        "INSERT INTO t (a) WITH c AS (SELECT 1) SELECT * FROM c",
        "UPDATE t SET a = 1, t.b = a + 1 FROM u, (SELECT 1) v WHERE t.x = u.x",
        "DELETE FROM t USING u, (SELECT 1) v WHERE t.x = u.x",
        "DELETE FROM t x USING u WHERE x.a = u.a",
    ]);
    for source in [
        "UPDATE t AS x SET a = 1",
        "UPDATE t x SET a = 1",
        "DELETE FROM t AS x WHERE x.a = 1",
        "DELETE FROM t x",
    ] {
        assert_accepted(&[source]);
        assert_eq!(node(source, SyntaxKind::Name).as_deref(), Some("x"));
    }
    assert_rejected(&[
        "INSERT INTO t VALUES (1) RETURNING a",
        "INSERT INTO t DEFAULT VALUES",
        "UPDATE t SET a = 1 RETURNING a",
        "UPDATE t SET a = DEFAULT",
        "DELETE FROM t RETURNING a",
    ]);
    assert_unexpected(
        "INSERT INTO t DEFAULT VALUES",
        word("DEFAULT"),
        Expectation::Word(Keyword::Values.into()),
        14..21,
    );
    assert_unexpected(
        "UPDATE t SET a = DEFAULT",
        word("DEFAULT"),
        Expectation::Expression,
        17..24,
    );
    assert_unexpected(
        "DELETE FROM t RETURNING a",
        word("RETURNING"),
        statement_end(),
        14..23,
    );
}

/// `sql-reference/sql/merge`; its last example has an alias after the changed table.
#[test]
fn a_merge_changes_what_matches_and_inserts_what_does_not() {
    assert_accepted(&[
        "MERGE INTO t m USING (SELECT 1 a) s ON m.a = s.a WHEN MATCHED THEN UPDATE SET m.b = 1",
        "MERGE INTO t USING s ON t.a = s.a WHEN MATCHED AND s.b THEN DELETE \
         WHEN NOT MATCHED THEN INSERT (a) VALUES (s.a) WHEN NOT MATCHED THEN INSERT VALUES (1)",
    ]);
    assert_unexpected(
        "MERGE t USING s ON a WHEN MATCHED THEN DELETE",
        word("t"),
        Expectation::Word(Keyword::Into.into()),
        6..7,
    );
    assert_rejected(&[
        "MERGE INTO (SELECT 1) USING s ON a WHEN MATCHED THEN DELETE",
        "MERGE INTO t USING s ON a WHEN NOT MATCHED BY SOURCE THEN DELETE",
        "MERGE INTO t USING s ON a WHEN NOT MATCHED BY TARGET THEN INSERT VALUES (1)",
        "MERGE INTO t USING s ON a WHEN NOT MATCHED THEN DELETE",
        "MERGE INTO t USING s ON a WHEN MATCHED THEN INSERT VALUES (1)",
        "MERGE INTO t USING s ON a WHEN NOT MATCHED THEN INSERT DEFAULT VALUES",
        "MERGE INTO t USING s ON a WHEN NOT MATCHED THEN INSERT ROW",
        "MERGE INTO t USING s ON a WHEN NOT MATCHED THEN INSERT VALUES (1), (2)",
        "MERGE INTO t USING s ON a WHEN NOT MATCHED THEN INSERT VALUES (DEFAULT)",
    ]);
    assert_unexpected(
        "MERGE INTO t USING s ON a WHEN NOT MATCHED BY SOURCE THEN DELETE",
        keyword(Keyword::By),
        Expectation::Word(Keyword::Then.into()),
        43..45,
    );
}

/// What keeps parsing though no page has it, because a corpus entry uses it: not verified.
#[test]
fn a_call_takes_a_query_without_brackets_of_its_own() {
    assert_accepted(&["SELECT func(SELECT 1, 2)"]);
}
