//! Where a dialect lets a word be a label, an alias without `AS` and a name after a dot, each its
//! own place, and the clause a query finds by what it builds. The words are Postgres's.

use super::{Syntax, parse};
use crate::hook::{After, FirstWords, ParserApi, Reported, SyntaxHook};
use crate::operator_form::Word;
use crate::spec::NamePosition;
use crate::test_dialect::TestDialect;
use crate::test_sql as sql;
use crate::{Expectation, KeywordClass, ParseErrorKind};
use chronicle_language::{Keyword, NamePlaces, OptionalNames};
use chronicle_syntax::SyntaxKind;

/// `HAVING` labels a column only after `AS`, `CASE` with or without it, `OVER` is any name but a
/// bare label, and `LIKE` is no name but a function's.
fn by_place() -> Syntax {
    use NamePosition::{BareAlias, Function, Label};
    TestDialect::builder("by_place", sql::lexical())
        .optional_names(OptionalNames::ByPlace)
        .word(
            Keyword::Having,
            KeywordClass::Reserved,
            NamePlaces::only(&[Label]),
        )
        .word(
            Keyword::Case,
            KeywordClass::Reserved,
            NamePlaces::only(&[Label, BareAlias]),
        )
        .word(
            Keyword::Over,
            KeywordClass::NonReserved,
            NamePlaces::except(&[BareAlias]),
        )
        .word(
            Keyword::Like,
            KeywordClass::Reserved,
            NamePlaces::only(&[Function, Label, BareAlias]),
        )
        .build()
        .expect("a valid dialect")
}

/// The texts of the nodes of `kind` in `sql`, which must parse.
fn texts(sql: &str, syntax: &Syntax, kind: SyntaxKind) -> Vec<String> {
    let parsed = parse(sql, syntax);
    assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
    parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == kind)
        .map(|node| node.text().to_string().trim().to_owned())
        .collect()
}

fn aliases(sql: &str, syntax: &Syntax) -> Vec<String> {
    texts(sql, syntax, SyntaxKind::Alias)
}

/// The spans of `sql`'s errors.
fn errors(sql: &str, syntax: &Syntax) -> Vec<(usize, usize)> {
    let parsed = parse(sql, syntax);
    let spans = parsed.errors().iter().map(|error| error.span());
    spans
        .map(|span| (span.start().into(), span.end().into()))
        .collect()
}

#[test]
fn a_label_may_be_a_word_that_names_nothing() {
    let syntax = by_place();
    for sql in [
        "SELECT a AS having",
        "SELECT a AS case",
        "SELECT a AS over",
        "SELECT a AS like",
    ] {
        assert_eq!(aliases(sql, &syntax).len(), 1, "{sql}");
    }
    // A table's alias is a name like any other.
    for sql in ["SELECT 1 FROM t AS case", "SELECT 1 FROM t AS like"] {
        assert_eq!(errors(sql, &syntax), [(19, 23)], "{sql}");
    }
    assert_eq!(aliases("SELECT 1 FROM t AS over", &syntax), ["AS over"]);
}

#[test]
fn a_bare_label_and_a_bare_table_alias_are_different_places() {
    let syntax = by_place();
    assert_eq!(aliases("SELECT a case", &syntax), ["case"]);
    assert_eq!(aliases("SELECT a like", &syntax), ["like"]);
    assert_eq!(errors("SELECT a over", &syntax), [(9, 13)]);
    assert_eq!(aliases("SELECT 1 FROM t over", &syntax), ["over"]);
    assert_eq!(errors("SELECT 1 FROM t like", &syntax), [(16, 20)]);
}

#[test]
fn any_label_may_follow_a_dot() {
    let syntax = by_place();
    let columns = |sql| texts(sql, &syntax, SyntaxKind::ColumnRef);
    assert_eq!(
        columns("SELECT t.having, t.like.case"),
        ["t.having", "t.like.case"]
    );
    assert_eq!(
        texts("SELECT 1 FROM s.case", &syntax, SyntaxKind::Path),
        ["s.case"]
    );
    // The first name of a path is still what the path says it is.
    assert_eq!(errors("SELECT like.a", &syntax), [(7, 11)]);
    // A word nobody gave the place is an error, quoted or not as before.
    let parsed = parse("SELECT t.from", &syntax);
    assert!(
        matches!(
            parsed.errors()[0].kind(),
            ParseErrorKind::ReservedWordAsName { .. }
        ),
        "{:?}",
        parsed.errors()
    );
}

/// The test SQL states no places: a reserved word that may be a name is no alias without `AS`.
#[test]
fn a_dialect_that_states_nothing_has_no_reserved_word_as_a_bare_alias() {
    let syntax = sql::syntax();
    assert_eq!(aliases("SELECT a AS over FROM t AS over", &syntax).len(), 2);
    assert_eq!(errors("SELECT a over", &syntax), [(9, 13)]);
    assert_eq!(errors("SELECT 1 FROM t over", &syntax), [(16, 20)]);
    assert_eq!(errors("SELECT t.having", &syntax)[0], (9, 15));
}

/// `LAST expr`: a dialect's own final clause, listed in place of the `ORDER BY` of the test SQL.
#[derive(Debug, Clone, Copy)]
struct Last;

impl SyntaxHook for Last {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("LAST"))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::FetchClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::FetchClause, |p| {
            p.expect(&Word::other("LAST").into())?;
            p.expr()
        })
    }
}

/// `ENDING`, then whatever clause of the dialect builds a `FETCH`.
#[derive(Debug, Clone, Copy)]
struct Ending;

impl SyntaxHook for Ending {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("ENDING"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&Word::other("ENDING").into())?;
            p.clause_of(SyntaxKind::FetchClause).map(|_| ())
        })
    }
}

#[test]
fn a_clause_is_found_by_what_it_builds() {
    let with = |listed: bool| {
        let dialect = TestDialect::builder("ending", sql::lexical())
            .reserve(["LAST", "ENDING"].map(Word::other))
            .statement(Ending);
        let dialect = if listed {
            dialect.clause::<sql::Select>(Last, After(sql::Having))
        } else {
            dialect
        };
        dialect.build().expect("a valid dialect")
    };
    let sql = "ENDING LAST 1";
    assert_eq!(texts(sql, &with(true), SyntaxKind::FetchClause), ["LAST 1"]);
    // A dialect that lists none has none.
    assert_eq!(errors("ENDING LAST 1", &with(false)), [(7, 11)]);
    assert!(errors("ENDING", &with(true)).is_empty());
    let parsed = parse("ENDING LAST", &with(true));
    assert!(matches!(
        parsed.errors()[0].kind(),
        ParseErrorKind::UnexpectedEof {
            expected: Expectation::Expression
        }
    ));
}
