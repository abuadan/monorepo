//! A construct a dialect lists as not supported yet (D93): when the parser says so, at every kind
//! of place, what it then does with the statement, and what fails the build.

use super::{Parse, ParseErrorKind, Syntax, parse};
use crate::SyntaxError;
use crate::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use crate::operator_form::{Form, Part, Symbol, Word};
use crate::spec::{NamePosition, UnsupportedConstruct, UnsupportedPlace as Place};
use crate::test_dialect::TestDialect;
use crate::test_sql as sql;
use chronicle_language::Keyword;
use chronicle_syntax::{SyntaxKind, SyntaxNode};

/// `ALTER TABLE name`.
#[derive(Debug, Clone, Copy)]
struct Alter;

impl SyntaxHook for Alter {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("ALTER"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&Word::other("ALTER").into())?;
            p.expect(&Keyword::Table.into())?;
            p.define_path(NamePosition::Table)
        })
    }
}

fn words(text: &str) -> Form {
    Form::words(text.split(' ').map(Word::other))
}

fn parts(parts: impl IntoIterator<Item = Part>) -> Form {
    Form::from(parts.into_iter().collect::<Vec<_>>())
}

fn word(text: &str) -> Part {
    Part::Word(Word::other(text))
}

/// The small SQL with more words, and no list.
fn plain() -> TestDialect {
    TestDialect::builder("acme", sql::lexical())
        .reserve(["LOCK", "ALTER"].map(Word::other))
        .non_reserved(
            [
                "EXPLAIN",
                "TIMESTAMPTZ",
                "ILIKE",
                "SIMILAR",
                "TO",
                "LATERAL",
                "ONLY",
                "ANY",
                "ROWS",
                "NOW",
            ]
            .map(Word::other),
        )
        .statement(Alter)
}

const LOCK: &str = "SELECT a FROM t LOCK ROWS";

fn query() -> Place {
    Place::After(SyntaxKind::Query)
}

/// That SQL, listing one construct at each kind of place.
fn dialect() -> TestDialect {
    plain()
        .not_supported_yet(words("LOCK ROWS"), query(), LOCK)
        .not_supported_yet(words("EXPLAIN"), Place::Statement, "EXPLAIN SELECT 1")
        .not_supported_yet(
            words("TIMESTAMPTZ"),
            Place::Operand,
            "SELECT TIMESTAMPTZ '2024-01-01'",
        )
        .not_supported_yet(
            parts([word("ANY"), Part::Symbol(Symbol::LParen)]),
            Place::Operand,
            "SELECT 1 = ANY (WHERE a)",
        )
        .not_supported_yet(
            words("ILIKE"),
            Place::AfterOperand,
            "SELECT a FROM t WHERE a ILIKE 'x'",
        )
        .not_supported_yet(
            words("SIMILAR TO"),
            Place::AfterOperand,
            "SELECT a SIMILAR TO 'x'",
        )
        .not_supported_yet(
            words("LATERAL"),
            Place::Table,
            "SELECT a FROM LATERAL (SELECT 1)",
        )
}

fn syntax() -> Syntax {
    dialect().build().unwrap()
}

/// What an error is, as a test reads it: what a warning names, or `error` with its code, and the
/// source its span covers.
fn found<'s>(parsed: &Parse, source: &'s str) -> Vec<(String, &'s str)> {
    parsed
        .errors()
        .iter()
        .map(|error| {
            let what = match error.kind() {
                ParseErrorKind::NotSupportedYet { construct, dialect } => {
                    assert_eq!(&**dialect, parsed.dialect().to_string());
                    construct.to_string()
                }
                _ => {
                    let code = error.code().as_str();
                    format!("error {}", code.rsplit("::").next().unwrap())
                }
            };
            (what, &source[error.span()])
        })
        .collect()
}

/// Checks what `source` gives, and that its tree still reproduces it.
fn check(syntax: &Syntax, source: &str, expected: &[(&str, &str)]) -> SyntaxNode {
    let parsed = parse(source, syntax);
    let found = found(&parsed, source);
    let found: Vec<(&str, &str)> = found.iter().map(|(a, b)| (a.as_str(), *b)).collect();
    assert_eq!(found, expected, "{source}");
    assert_eq!(parsed.syntax().text().to_string(), source);
    parsed.syntax()
}

fn root_kinds(root: &SyntaxNode) -> Vec<SyntaxKind> {
    root.children().map(|node| node.kind()).collect()
}

#[test]
fn a_listed_construct_that_stops_the_parse_is_named() {
    let root = check(&syntax(), LOCK, &[("LOCK ROWS", "LOCK ROWS")]);
    assert_eq!(root_kinds(&root), [SyntaxKind::Query, SyntaxKind::Error]);
}

#[test]
fn every_kind_of_place_is_recognised() {
    let syntax = syntax();
    for (source, construct, span) in [
        ("EXPLAIN SELECT 1", "EXPLAIN", "EXPLAIN"),
        ("SELECT 1; explain SELECT 1", "EXPLAIN", "explain"),
        // The words were read as a name before the token that failed.
        ("SELECT TIMESTAMPTZ 'x'", "TIMESTAMPTZ", "TIMESTAMPTZ"),
        (
            "SELECT a + -TIMESTAMPTZ 'x' b",
            "TIMESTAMPTZ",
            "TIMESTAMPTZ",
        ),
        ("SELECT 1 = ANY (WHERE a)", "ANY (", "ANY ("),
        ("SELECT a FROM t WHERE a ILIKE 'x'", "ILIKE", "ILIKE"),
        // Here the word was read as an alias.
        ("SELECT a ILIKE 'x'", "ILIKE", "ILIKE"),
        ("SELECT (a) SIMILAR TO 'x'", "SIMILAR TO", "SIMILAR TO"),
        ("SELECT a FROM LATERAL (SELECT 1)", "LATERAL", "LATERAL"),
        ("SELECT a FROM t, LATERAL (SELECT 1)", "LATERAL", "LATERAL"),
        (
            "SELECT a FROM t JOIN LATERAL (SELECT 1)",
            "LATERAL",
            "LATERAL",
        ),
        (
            "CREATE TABLE u AS SELECT a FROM t LOCK ROWS",
            "LOCK ROWS",
            "LOCK ROWS",
        ),
    ] {
        check(&syntax, source, &[(construct, span)]);
    }
}

#[test]
fn inside_a_node_is_the_innermost_one_that_has_begun_before_the_words() {
    let alter = plain().build().unwrap().hook_kind::<Alter>().unwrap();
    let only =
        |kind| plain().not_supported_yet(words("ONLY"), Place::Inside(kind), "ALTER TABLE ONLY t");
    // `ONLY` was read as the table's name, in nodes that begin with it.
    let syntax = only(alter).build().unwrap();
    check(&syntax, "ALTER TABLE ONLY t", &[("ONLY", "ONLY")]);
    check(
        &syntax,
        "SELECT a FROM ONLY 1",
        &[("error unexpected_token", "1")],
    );
    for not_around in [SyntaxKind::Path, SyntaxKind::Name, SyntaxKind::Root] {
        assert!(
            matches!(
                only(not_around).build(),
                Err(SyntaxError::UnsupportedExampleFails { .. })
            ),
            "{not_around:?}"
        );
    }
}

/// The name before the words ends nodes of its own, which are not around the words.
#[test]
fn a_node_that_ended_before_the_words_is_not_around_them() {
    let example = "SELECT f(a LOCK ROWS)";
    let inside = |kind| plain().not_supported_yet(words("LOCK ROWS"), Place::Inside(kind), example);
    let syntax = inside(SyntaxKind::ArgList).build().unwrap();
    for source in [
        example,
        "SELECT f(b, a + 1 LOCK ROWS)",
        "SELECT f(g(a) LOCK ROWS)",
    ] {
        check(&syntax, source, &[("LOCK ROWS", "LOCK ROWS")]);
    }
    check(
        &syntax,
        "SELECT f((a LOCK ROWS))",
        &[("error unexpected_token", "LOCK")],
    );
    for ended in [SyntaxKind::NameRef, SyntaxKind::ColumnRef] {
        assert!(matches!(
            inside(ended).build(),
            Err(SyntaxError::UnsupportedExampleFails { .. })
        ));
    }
}

/// The query must end with its table, and both directly before the words.
#[test]
fn a_place_may_need_the_node_to_end_in_another() {
    let after = |kind, last| {
        plain().not_supported_yet(words("LOCK ROWS"), Place::AfterEndingIn(kind, last), LOCK)
    };
    let syntax = after(SyntaxKind::Query, SyntaxKind::TableReference)
        .build()
        .unwrap();
    for source in [
        LOCK,
        "SELECT a FROM t, u LOCK ROWS",
        "SELECT a FROM t WHERE a = (SELECT b FROM u LOCK ROWS)",
    ] {
        check(&syntax, source, &[("LOCK ROWS", "LOCK ROWS")]);
    }
    for source in [
        "SELECT a FROM t WHERE a LOCK ROWS",
        "SELECT a FROM t WHERE a = (SELECT b FROM u) LOCK ROWS",
        "SELECT a LOCK ROWS",
    ] {
        check(&syntax, source, &[("error unexpected_token", "LOCK")]);
    }
    // The first of the two is the outer one.
    assert!(matches!(
        after(SyntaxKind::TableReference, SyntaxKind::Query).build(),
        Err(SyntaxError::UnsupportedExampleFails { .. })
    ));
}

#[test]
fn a_construct_with_a_name_is_matched_by_its_words_and_called_by_its_name() {
    let named = UnsupportedConstruct::from(words("LOCK ROWS")).named("`LOCK` on a query");
    let syntax = plain()
        .not_supported_yet(named, query(), LOCK)
        .build()
        .unwrap();
    let parsed = parse(LOCK, &syntax);
    let [error] = parsed.errors() else {
        panic!("{:?}", parsed.errors());
    };
    assert_eq!(&LOCK[error.span()], "LOCK ROWS");
    assert_eq!(
        error.to_string(),
        "`LOCK` on a query is not supported yet in the `acme` dialect"
    );
}

/// `LOCK` is reserved, so the hook fails at it, and the nodes its failure closes are neither
/// finished nor left.
#[test]
fn a_node_that_a_failure_closes_is_still_open() {
    let alter = plain().build().unwrap().hook_kind::<Alter>().unwrap();
    let lock = |place| plain().not_supported_yet(words("LOCK"), place, "ALTER TABLE LOCK t");
    let syntax = lock(Place::Inside(alter)).build().unwrap();
    check(&syntax, "ALTER TABLE LOCK t", &[("LOCK", "LOCK")]);
    assert!(matches!(
        lock(Place::After(alter)).build(),
        Err(SyntaxError::UnsupportedExampleFails { .. })
    ));
}

#[test]
fn the_same_words_at_another_place_or_not_all_of_them_are_a_syntax_error() {
    let syntax = syntax();
    for (source, span) in [
        ("SELECT a FROM t LOCK", "LOCK"),
        ("SELECT a FROM t LOCK TO", "LOCK"),
        ("SELECT a FROM t LOCK 'ROWS'", "LOCK"),
        ("SELECT a FROM t LOCK \"ROWS\"", "LOCK"),
        ("SELECT a FROM LOCK ROWS", "LOCK"),
        ("LOCK ROWS", "LOCK"),
        ("SELECT 1; LOCK ROWS", "LOCK"),
        ("SELECT a FROM t EXPLAIN 1", "1"),
        ("SELECT a FROM t ILIKE 'x'", "'x'"),
    ] {
        let parsed = parse(source, &syntax);
        assert!(
            !parsed.errors()[0].is_not_supported_yet(),
            "{source}: {:?}",
            parsed.errors()
        );
        assert_eq!(&source[parsed.errors()[0].span()], span, "{source}");
    }
}

#[test]
fn sql_that_parses_never_asks() {
    let syntax = syntax();
    for source in [
        "SELECT ilike FROM explain",
        "SELECT a ILIKE FROM t",
        "SELECT timestamptz FROM lateral",
        "SELECT ANY(a)",
    ] {
        check(&syntax, source, &[]);
    }
}

#[test]
fn the_longest_construct_is_named_then_the_one_that_begins_first() {
    let example = "SELECT a FROM t LOCK ROWS NOW";
    let syntax = dialect()
        .not_supported_yet(words("LOCK ROWS NOW"), query(), example)
        .build()
        .unwrap();
    check(&syntax, example, &[("LOCK ROWS NOW", "LOCK ROWS NOW")]);
    check(&syntax, LOCK, &[("LOCK ROWS", "LOCK ROWS")]);

    // `ILIKE` ends directly before the string, and `TO` too: both are one word long.
    let first = plain()
        .not_supported_yet(words("ANY"), Place::AfterOperand, "SELECT a ANY 'x'")
        .not_supported_yet(words("TO"), Place::Operand, "SELECT TO 'x'")
        .build()
        .unwrap();
    check(&first, "SELECT a ANY 'x'", &[("ANY", "ANY")]);
}

#[test]
fn nothing_after_it_is_reported_but_a_lexical_error() {
    let syntax = syntax();
    for source in [
        "SELECT a FROM t LOCK ROWS ) , FROM WHERE",
        // Inside brackets, a list, a clause and a hook's query.
        "SELECT a FROM (SELECT b FROM u LOCK ROWS) x WHERE",
        "SELECT (SELECT b FROM u LOCK ROWS), , FROM t WHERE",
        "SELECT (((a ILIKE 'x'))), , FROM",
        "WITH c AS (SELECT a FROM t LOCK ROWS) SELECT , FROM c",
        "SELECT a FROM t WHERE f(1, a ILIKE 'x', ,) ORDER",
        "SELECT CASE WHEN a ILIKE 'x' THEN END",
    ] {
        let parsed = parse(source, &syntax);
        assert_eq!(parsed.errors().len(), 1, "{source}: {:?}", parsed.errors());
        assert!(parsed.errors()[0].is_not_supported_yet(), "{source}");
        assert_eq!(parsed.syntax().text().to_string(), source);
    }
    check(
        &syntax,
        "SELECT a FROM t LOCK ROWS WHERE 'open",
        &[
            ("LOCK ROWS", "LOCK ROWS"),
            ("error unterminated_string", "'open"),
        ],
    );
}

#[test]
fn the_next_statement_is_parsed() {
    let syntax = syntax();
    let root = check(
        &syntax,
        "SELECT a FROM t LOCK ROWS; SELECT 1; EXPLAIN x; ; SELECT 2",
        &[("LOCK ROWS", "LOCK ROWS"), ("EXPLAIN", "EXPLAIN")],
    );
    assert_eq!(
        root_kinds(&root),
        [
            SyntaxKind::Query,
            SyntaxKind::Error,
            SyntaxKind::Query,
            SyntaxKind::Error,
            SyntaxKind::Query
        ]
    );
    check(
        &syntax,
        "SELECT a FROM t LOCK ROWS; SELECT a FROM t WHERE; SELECT 1",
        &[("LOCK ROWS", "LOCK ROWS"), ("error unexpected_token", ";")],
    );
}

#[test]
fn a_mistake_before_it_stays_an_error() {
    let syntax = syntax();
    check(
        &syntax,
        "SELECT a, , b FROM t LOCK ROWS",
        &[("error unexpected_token", ","), ("LOCK ROWS", "LOCK ROWS")],
    );
    let parsed = parse("SELECT a FROM t WHERE ) LOCK ROWS", &syntax);
    assert!(!parsed.errors()[0].is_not_supported_yet());
}

/// The word was read as a name, and nothing of the construct can follow it: what is wrong is
/// something else.
#[test]
fn words_that_end_where_nothing_can_follow_are_not_the_construct() {
    let syntax = syntax();
    check(
        &syntax,
        "SELECT (SELECT a ILIKE",
        &[("error unclosed_delimiter", "")],
    );
    check(
        &syntax,
        "SELECT (SELECT a ILIKE; SELECT 1",
        &[("error unexpected_token", ";")],
    );
    check(
        &syntax,
        "SELECT a ILIKE ) FROM t",
        &[("error unexpected_token", ")")],
    );
    check(
        &syntax,
        "SELECT a ILIKE ] FROM t",
        &[("error unexpected_token", "]")],
    );
    check(
        &syntax,
        "SELECT a FROM t WHERE TIMESTAMPTZ, b",
        &[("error unexpected_token", ",")],
    );
    // Words that hold the token that failed are the construct whatever follows them.
    for source in [
        "SELECT a FROM t WHERE a ILIKE",
        "SELECT a FROM t WHERE a ILIKE; SELECT 1",
        "SELECT a FROM t WHERE a ILIKE )",
        "SELECT a FROM t WHERE a ILIKE, b",
        "SELECT 1; EXPLAIN; SELECT 1",
    ] {
        let parsed = parse(source, &syntax);
        let [error] = parsed.errors() else {
            panic!("{source}: {:?}", parsed.errors());
        };
        assert!(error.is_not_supported_yet(), "{source}");
    }
}

/// A comma that is one of the construct's own symbols does not end it.
#[test]
fn a_construct_may_hold_a_symbol_that_ends_others() {
    let holds_comma = parts([
        word("ANY"),
        Part::Symbol(Symbol::LParen),
        Part::Symbol(Symbol::Comma),
    ]);
    let example = "SELECT ANY (, a)";
    let syntax = plain()
        .not_supported_yet(holds_comma, Place::Operand, example)
        .build()
        .unwrap();
    check(&syntax, example, &[("ANY ( ,", "ANY (,")]);
}

/// A batch line is hidden while the statement is given up, and is a separator again after it.
#[test]
fn a_batch_line_ends_the_statement_given_up() {
    let syntax = dialect()
        .reserve([Word::other("GO")])
        .separator(crate::spec::Separator::BatchLine(Word::other("GO")))
        .build()
        .unwrap();
    let root = check(
        &syntax,
        "SELECT a FROM t LOCK ROWS x\nGO\nSELECT 1",
        &[("LOCK ROWS", "LOCK ROWS")],
    );
    assert_eq!(
        root_kinds(&root),
        [SyntaxKind::Query, SyntaxKind::Error, SyntaxKind::Query]
    );
    // The words are not looked for past it.
    let parsed = parse("SELECT a FROM t LOCK\nGO\nROWS", &syntax);
    assert!(!parsed.errors()[0].is_not_supported_yet());
}

/// An operator's node begins at an event that was read already, once its first operand has failed:
/// what was read from there on is read again.
#[test]
fn an_operator_after_a_mistake_in_its_operand_keeps_the_reading_right() {
    let syntax = syntax();
    for operand in [
        "(SELECT LOCK ROWS, b)",
        "(SELECT LOCK ROWS, b) + 1",
        "(SELECT LOCK ROWS, b) + (SELECT LOCK ROWS) - 1 = 2",
        "(SELECT (SELECT LOCK ROWS) + 1, LOCK ROWS) + 1",
    ] {
        let source = format!("SELECT {operand} FROM t LOCK ROWS");
        let parsed = parse(&source, &syntax);
        let (last, before) = parsed.errors().split_last().unwrap();
        assert!(last.is_not_supported_yet(), "{source}: {last:?}");
        assert_eq!(before.len(), operand.matches("LOCK").count(), "{source}");
        assert!(before.iter().all(|error| !error.is_not_supported_yet()));
    }
}

/// Ten thousand mistakes whose words are a construct's at the wrong place, in one statement, each
/// ask what is around them. The events are read once in all.
#[test]
fn many_mistakes_do_not_read_the_events_again_for_each() {
    let syntax = syntax();
    let count = 10_000;
    let source = format!(
        "SELECT {} FROM t LOCK ROWS",
        vec!["LOCK ROWS"; count].join(", ")
    );
    super::parser::EVENTS_READ.set(0);
    let parsed = parse(&source, &syntax);
    assert_eq!(parsed.errors().len(), count + 1);
    assert!(parsed.errors()[count].is_not_supported_yet());
    let read = super::parser::EVENTS_READ.get();
    assert!(read > count, "{read}: the errors did not ask");
    assert!(read < 60 * count, "{read} events read for {count} mistakes");
}

/// `AMEND [(DROP)] [DROP] name [TO name]`.
#[derive(Debug, Clone, Copy)]
struct Amend;

impl SyntaxHook for Amend {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("AMEND"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&Word::other("AMEND").into())?;
            if p.at(&Symbol::LParen.into())? {
                p.wrap(SyntaxKind::ArgList, |p| {
                    p.brackets(|p| p.expect(&Keyword::Drop.into()))
                })?;
            }
            p.eat(&Keyword::Drop.into())?;
            p.name(NamePosition::Column)?;
            if p.eat(&Keyword::To.into())? {
                p.name(NamePosition::Column)?;
            }
            Ok(())
        })
    }
}

/// That SQL with `AMEND`, listing one construct at the place it has in or after that node.
fn amend(begins: impl Into<Form>, place: impl Fn(SyntaxKind) -> Place, example: &str) -> Syntax {
    let dialect = || {
        plain()
            .non_reserved([Word::other("AMEND")])
            .statement(Amend)
    };
    let node = dialect().build().unwrap().hook_kind::<Amend>().unwrap();
    let listed = dialect().not_supported_yet(begins, place(node), example);
    listed.build().unwrap()
}

#[test]
fn a_place_may_need_a_word_that_the_node_holds() {
    let inside = amend(
        words("LOCK ROWS"),
        |node| Place::InsideWith(node, Keyword::Drop),
        "AMEND DROP a TO LOCK ROWS",
    );
    let after = amend(
        words("LOCK ROWS"),
        |node| Place::AfterWith(node, Keyword::Drop),
        "AMEND DROP a LOCK ROWS",
    );
    for (syntax, to) in [(&inside, " TO"), (&after, "")] {
        for amended in ["DROP a", "drop a", "(DROP) DROP a"] {
            let source = format!("SELECT 1; AMEND {amended}{to} LOCK ROWS x; SELECT 1");
            check(syntax, &source, &[("LOCK ROWS", "LOCK ROWS")]);
        }
        // No such word, one in quotes, one in a node inside, and one in another statement.
        for amended in ["a", "\"DROP\"", "(DROP) a", "DROP a; AMEND a"] {
            let source = format!("AMEND {amended}{to} LOCK ROWS");
            let parsed = parse(&source, syntax);
            assert!(
                !parsed.errors()[0].is_not_supported_yet(),
                "{source}: {:?}",
                parsed.errors()
            );
        }
    }
    // The place is after the node, not in it, and the other way round.
    for (syntax, source) in [
        (&inside, "AMEND DROP a LOCK ROWS"),
        (&after, "AMEND DROP a TO LOCK ROWS"),
    ] {
        assert!(!parse(source, syntax).errors()[0].is_not_supported_yet());
    }
}

/// `AS` begins the name of a table here. A word that cannot be one shows that something else was
/// meant.
#[test]
fn a_construct_that_ends_in_the_alias_word_needs_what_can_be_an_alias() {
    let syntax = amend(Keyword::As, Place::After, "AMEND a AS b");
    for source in ["AMEND a AS b", "AMEND a AS \"select\"", "AMEND a AS (b)"] {
        check(&syntax, source, &[("AS", "AS")]);
    }
    for source in ["AMEND a AS SELECT 1", "AMEND a AS;", "AMEND a AS"] {
        check(&syntax, source, &[("error unexpected_token", "AS")]);
    }
}

/// `&&` is no `&`: no operand begins with a second one.
#[test]
fn a_construct_that_ends_in_an_operator_needs_what_can_begin_an_operand() {
    let and = || Symbol::custom("&").unwrap();
    let bar = || Symbol::custom("|").unwrap();
    let syntax = plain()
        .not_supported_yet(and(), Place::AfterOperand, "SELECT a & b")
        .not_supported_yet(bar(), Place::Operand, "SELECT | b")
        .build()
        .unwrap();
    for source in [
        "SELECT a & b",
        "SELECT a & 'x'",
        "SELECT a&(b)",
        // A sign, and an operator before its operand that is listed itself.
        "SELECT a & -b",
        "SELECT a&|b",
    ] {
        check(&syntax, source, &[("&", "&")]);
    }
    for source in [
        "SELECT a && b",
        "SELECT a & = b",
        "SELECT a & & b",
        "SELECT a &, b",
        "SELECT (a &)",
        "SELECT a &;",
        "SELECT a &",
    ] {
        let parsed = parse(source, &syntax);
        assert!(!parsed.errors()[0].is_not_supported_yet(), "{source}");
        let at = usize::from(parsed.errors()[0].span().start());
        assert_eq!(Some(at), source.find('&'));
    }
}

#[test]
fn a_construct_the_dialect_reads_fails_the_build() {
    assert_eq!(
        plain()
            .not_supported_yet(words("ILIKE"), Place::AfterOperand, "SELECT a ILIKE")
            .build(),
        Err(SyntaxError::SupportedConstructListed {
            construct: words("ILIKE")
        })
    );
}

#[test]
fn an_example_that_does_not_show_the_construct_fails_the_build() {
    let error_of = |dialect: TestDialect| match dialect.build() {
        Err(SyntaxError::UnsupportedExampleFails { construct, error }) => {
            assert_eq!(construct, words("LOCK ROWS"));
            error.code().as_str()
        }
        other => panic!("{other:?}"),
    };
    let lock = |place, example| plain().not_supported_yet(words("LOCK ROWS"), place, example);
    // Stopped before it, stopped at the wrong place, and something else wrong beside it.
    for dialect in [
        lock(query(), "SELECT FROM t"),
        lock(Place::Statement, LOCK),
        lock(query(), "SELECT , FROM t LOCK ROWS"),
    ] {
        assert_eq!(error_of(dialect), "chronicle::parse::unexpected_token");
    }
    // Another entry's warning is not this one's.
    assert_eq!(
        error_of(dialect().not_supported_yet(words("LOCK ROWS"), query(), "EXPLAIN 1")),
        "chronicle::parse::unexpected_token"
    );
}

/// Each entry is shown by its own example, whatever else is listed.
#[test]
fn an_entry_is_not_shown_by_another_with_the_same_words() {
    let ilike = |place, example| dialect().not_supported_yet(words("ILIKE"), place, example);
    let error = ilike(Place::Table, "SELECT a ILIKE 'x'")
        .build()
        .unwrap_err();
    assert!(
        matches!(&error, SyntaxError::UnsupportedExampleFails { construct, .. } if *construct == words("ILIKE")),
        "{error:?}"
    );
    // At its own place it is a second entry.
    let two = ilike(Place::Table, "SELECT a FROM ILIKE (SELECT 1)")
        .build()
        .unwrap();
    for source in ["SELECT a ILIKE 'x'", "SELECT a FROM ILIKE (SELECT 1)"] {
        check(&two, source, &[("ILIKE", "ILIKE")]);
    }
}

#[test]
fn a_construct_of_no_words_fails_the_build() {
    assert!(matches!(
        plain().not_supported_yet(parts([]), query(), LOCK).build(),
        Err(SyntaxError::UnsupportedExampleFails { .. })
    ));
}

#[test]
fn a_word_or_symbol_the_dialect_lacks_fails_the_build() {
    assert!(matches!(
        plain()
            .not_supported_yet(words("LOCK NOWHERE"), query(), LOCK)
            .build(),
        Err(SyntaxError::UndeclaredWord { word, .. }) if word.text() == "NOWHERE"
    ));
    let symbol = Symbol::custom("@@@").unwrap();
    assert!(matches!(
        plain()
            .not_supported_yet(symbol.clone(), Place::AfterOperand, "SELECT a @@@ b")
            .build(),
        Err(SyntaxError::UndeclaredSymbol { symbol: found, .. }) if found == symbol
    ));
}

/// `EXPLAIN anything`.
#[derive(Debug, Clone, Copy)]
struct Explain;

impl SyntaxHook for Explain {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("EXPLAIN"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&Word::other("EXPLAIN").into())?;
            p.query()
        })
    }
}

#[test]
fn an_extension_inherits_the_list_but_for_what_it_reads() {
    let base = syntax();
    let extends = || TestDialect::builder("child", sql::lexical()).extends(base.clone());
    let same = extends().build().unwrap();
    assert_eq!(same.unsupported(), base.unsupported());
    // The warning names the dialect parsed with, which `check` compares.
    check(&same, LOCK, &[("LOCK ROWS", "LOCK ROWS")]);

    let reads = extends().statement(Explain).build().unwrap();
    assert_eq!(reads.unsupported().len(), base.unsupported().len() - 1);
    check(&reads, "EXPLAIN SELECT 1", &[]);
    check(&reads, "EXPLAIN 1", &[("error unexpected_token", "1")]);
    check(
        &reads,
        "EXPLAIN SELECT a FROM t LOCK ROWS",
        &[("LOCK ROWS", "LOCK ROWS")],
    );

    // Its own entry is checked as any other.
    assert!(matches!(
        extends()
            .statement(Explain)
            .not_supported_yet(words("EXPLAIN"), Place::Statement, "EXPLAIN SELECT 1")
            .build(),
        Err(SyntaxError::SupportedConstructListed { .. })
    ));
}

/// The example uses `t` as a name, which this extension reserves. It says nothing about the
/// construct, which the extension does not read either.
#[test]
fn an_inherited_construct_whose_example_breaks_otherwise_stays_listed() {
    let base = syntax();
    let child = TestDialect::builder("child", sql::lexical())
        .extends(base.clone())
        .reserve([Word::other("t")])
        .build()
        .unwrap();
    assert_eq!(child.unsupported(), base.unsupported());
    let parsed = parse(LOCK, &child);
    assert!(!parsed.errors()[0].is_not_supported_yet());
    check(
        &child,
        "SELECT a FROM u LOCK ROWS",
        &[("LOCK ROWS", "LOCK ROWS")],
    );
}

#[test]
fn syntaxes_that_list_other_constructs_are_not_equal() {
    let base = plain().build().unwrap();
    let extends = || TestDialect::builder("child", sql::lexical()).extends(base.clone());
    assert_eq!(extends().build().unwrap(), base);
    let lists = extends().not_supported_yet(words("LOCK ROWS"), query(), LOCK);
    assert_ne!(lists.build().unwrap(), base);
}
