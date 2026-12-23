//! The expressions SQLite reads its own way.
//!
//! ```text
//! exists  = "EXISTS" "(" query ")"
//! raise   = "RAISE" "(" ( "IGNORE" | ( "ROLLBACK" | "ABORT" | "FAIL" ) "," expr ) ")"
//! in      = operand [ "NOT" ] "IN" "(" ( query | expr { "," expr } ) ")"
//! in_table = operand [ "NOT" ] "IN" path
//! now     = "CURRENT_DATE" | "CURRENT_TIME" | "CURRENT_TIMESTAMP"
//! is_test = operand "IS" [ "NOT" ] ( "NULL" | "TRUE" | "FALSE" )
//! over    = call "OVER" ( name | window_spec )
//! ```
//!
//! `IS` is an infix operator in SQLite, at the level of `=`, and so are its `IS NULL` and `IS TRUE`:
//! `a IS NULL + 1` compares `a` with `NULL + 1`. [`IsTest`] reads the test where the word is the
//! whole operand, and the operator where it is not.

use super::word;
use crate::ansi::expressions::{cast, parenthesized};
use crate::ansi::parts::{
    COMMA, LPAREN, Parsed, at, eat, eat_any, expect, expect_any, single_name_path,
};
use crate::ansi::window::{FOLLOWING, PRECEDING, WindowForms, over, window_clause};
use chronicle_authoring::hook::{FirstWords, LiteralForm, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::operator_form::{Symbol, Word};
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{Expectation, Keyword, SyntaxKind};

/// `EXISTS (SELECT ...)`: a call whose one argument is a query. The word is reserved, and takes
/// nothing else.
#[derive(Debug, Clone, Copy)]
pub struct Exists;

impl SyntaxHook for Exists {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Exists).then(Symbol::LParen)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::CallExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::CallExpr, |p| {
            p.wrap(SyntaxKind::Path, |p| {
                p.wrap(SyntaxKind::NameRef, ParserApi::bump_name)
            })?;
            p.wrap(SyntaxKind::ArgList, |p| p.brackets(ParserApi::query))
        })?;
        // It is no function, so it has no window.
        if at(p, Keyword::Over)? {
            return Err(p.expected(Expectation::Named("the end of the expression".into())));
        }
        Ok(())
    }
}

/// `CAST(x AS type)`. `cast` can be a name (`t.cast`, `AS cast`), but no expression begins with it
/// as one, which the dialect's words say. The word alone chooses this form, unlike
/// [`ansi::Cast`](crate::ansi::Cast), so that the error of `SELECT cast` says that a bracket is
/// missing.
#[derive(Debug, Clone, Copy)]
pub struct Cast;

impl SyntaxHook for Cast {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Cast)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::CastExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        cast(p)
    }
}

/// `CURRENT_DATE`, `CURRENT_TIME` and `CURRENT_TIMESTAMP`. Like `cast`, each can be a name, but not
/// one an expression begins with, so `current_date.a` and `current_date(1)` are errors, and each is at
/// what follows the word.
#[derive(Debug, Clone, Copy)]
pub struct CurrentTime;

const NOW: [Keyword; 3] = [
    Keyword::CurrentDate,
    Keyword::CurrentTime,
    Keyword::CurrentTimestamp,
];

impl SyntaxHook for CurrentTime {
    fn first_words(&self) -> FirstWords {
        let [date, time, timestamp] = NOW.map(FirstWords::word);
        date.or(time).or(timestamp)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::BareCallExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::BareCallExpr, |p| {
            expect_any(p, &NOW.map(Terminal::from))
        })
    }
}

/// `RAISE(IGNORE)` or `RAISE(ABORT, 'message')`, which a trigger stops with. It is no function, and
/// like `cast` its word begins no other expression, and alone chooses this form.
#[derive(Debug, Clone, Copy)]
pub struct Raise;

const RAISE: Terminal = word("RAISE");
const IGNORE: Terminal = word("IGNORE");
/// What `RAISE` does, each with a message.
const ACTIONS: [Terminal; 3] = [
    Terminal::Word(Word::Keyword(Keyword::Rollback)),
    word("ABORT"),
    word("FAIL"),
];

impl SyntaxHook for Raise {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::from_static("RAISE"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&RAISE)?;
            p.brackets(|p| {
                if p.eat(&IGNORE)? {
                    return Ok(());
                }
                expect_any(p, &ACTIONS)?;
                p.expect(&COMMA)?;
                p.expr()
            })
        })
    }
}

/// `a IN (...)` and `a NOT IN (...)`. The brackets are the whole right side: `a IN (1, 2) + 1` adds
/// one to the answer.
#[derive(Debug, Clone, Copy)]
pub struct In;

impl SyntaxHook for In {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::In)
            .then(Symbol::LParen)
            .or(FirstWords::word(Keyword::Not)
                .then(Keyword::In)
                .then(Symbol::LParen))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::BinaryExpression)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::BinaryExpression, |p| {
            eat(p, Keyword::Not)?;
            expect(p, Keyword::In)?;
            parenthesized(p)
        })
    }
}

/// `a IN t` and `a NOT IN main.t`: whether `a` is in the one column of a table. The name is a
/// table's and no column's, so the form has a node of its own.
#[derive(Debug, Clone, Copy)]
pub struct InTable;

impl SyntaxHook for InTable {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::In).or(FirstWords::word(Keyword::Not).then(Keyword::In))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            eat(p, Keyword::Not)?;
            expect(p, Keyword::In)?;
            p.name_path(NamePosition::Table)
        })
    }
}

/// `a IS NULL`, `a IS TRUE`, `a IS FALSE` and their negations.
#[derive(Debug, Clone, Copy)]
pub struct IsTest;

const TESTED: [Keyword; 3] = [Keyword::Null, Keyword::True, Keyword::False];

/// What makes the word after `IS` the start of a longer operand: an operator that binds tighter than
/// `IS`, or what follows a name.
const GOES_ON: [Symbol; 14] = [
    Symbol::Lt,
    Symbol::LtEq,
    Symbol::Gt,
    Symbol::GtEq,
    Symbol::Plus,
    Symbol::Minus,
    Symbol::Star,
    Symbol::Slash,
    Symbol::Percent,
    Symbol::Concat,
    Symbol::Arrow,
    Symbol::LongArrow,
    Symbol::Dot,
    Symbol::LParen,
];

impl SyntaxHook for IsTest {
    fn first_words(&self) -> FirstWords {
        let is = || FirstWords::word(Keyword::Is);
        let [null, yes, no] = TESTED;
        is().then(null)
            .or(is().then(yes))
            .or(is().then(no))
            .or(is().then(Keyword::Not).then(null))
            .or(is().then(Keyword::Not).then(yes))
            .or(is().then(Keyword::Not).then(no))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::PostfixExpression)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        let after = if p.at_nth(1, &Keyword::Not.into())? {
            3
        } else {
            2
        };
        let mut goes_on = false;
        for symbol in GOES_ON {
            goes_on |= p.at_nth(after, &symbol.into())?;
        }
        if goes_on {
            return p.wrap(SyntaxKind::BinaryExpression, |p| {
                is_or_is_not(p)?;
                p.operand()
            });
        }
        p.wrap(SyntaxKind::PostfixExpression, |p| {
            is_or_is_not(p)?;
            expect_any(p, &TESTED.map(Terminal::from))
        })
    }
}

/// The table before `.*`: one name. The word of a form of its own begins that form here too.
pub(super) fn starred_table(p: &mut ParserApi<'_>) -> Parsed {
    called(p)?;
    if eat_any(p, &NOW.map(Terminal::from))? {
        return Err(p.expected(Expectation::Named("the end of the expression".into())));
    }
    single_name_path(p, NamePosition::Table)
}

/// A column of a key, which `parse.y` reads as an expression.
pub(super) fn key_column(p: &mut ParserApi<'_>) -> Parsed {
    called(p)?;
    p.name(NamePosition::Column)
}

/// Fail at `CAST` or `RAISE`, which no expression begins with as a name, for want of its bracket.
fn called(p: &mut ParserApi<'_>) -> Parsed {
    if eat_any(p, &[Keyword::Cast.into(), RAISE])? {
        p.expect(&LPAREN)?;
        return Err(p.expected(Expectation::Name(NamePosition::Column)));
    }
    Ok(())
}

fn is_or_is_not(p: &mut ParserApi<'_>) -> Parsed {
    expect(p, Keyword::Is)?;
    eat(p, Keyword::Not)?;
    Ok(())
}

/// A frame starts at `UNBOUNDED PRECEDING` and ends at `UNBOUNDED FOLLOWING`, never the other way.
/// And `tokenize.c` takes neither `INDEXED` nor `FILTER` for the name that must follow `OVER` or
/// `WINDOW`.
const WINDOWS: WindowForms = WindowForms {
    unbounded_start: &[PRECEDING],
    unbounded_end: &[FOLLOWING],
    no_window: &[
        word("INDEXED"),
        Terminal::Word(Word::Keyword(Keyword::Filter)),
    ],
};

/// `f(x) OVER w` or `f(x) OVER (...)`.
#[derive(Debug, Clone, Copy)]
pub struct Over;

impl SyntaxHook for Over {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Over)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::WindowCallExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        over(p, &WINDOWS)
    }
}

/// The `WINDOW` clause of a `SELECT`.
#[derive(Debug, Clone, Copy)]
pub struct Window;

impl SyntaxHook for Window {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Window)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::WindowClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        window_clause(p, &WINDOWS)
    }
}

/// The value after `DEFAULT` in a column: a literal, a signed one, or any expression in brackets. A
/// bare name, which SQLite reads as a string, is not supported yet.
pub(super) fn default_value(p: &mut ParserApi<'_>) -> Parsed {
    if p.at(&LPAREN)? {
        return p.wrap(SyntaxKind::ParenthesizedExpression, |p| {
            p.brackets(ParserApi::expr)
        });
    }
    let signs = [Symbol::Plus.into(), Symbol::Minus.into()];
    if p.at(&signs[0])? || p.at(&signs[1])? {
        return p.wrap(SyntaxKind::PrefixExpression, |p| {
            expect_any(p, &signs)?;
            literal(p)
        });
    }
    for (word, kind) in [
        (Keyword::True, SyntaxKind::TrueLiteral),
        (Keyword::False, SyntaxKind::FalseLiteral),
    ] {
        if p.at(&word.into())? {
            return p.wrap(kind, |p| expect(p, word));
        }
    }
    literal(p)
}

fn literal(p: &mut ParserApi<'_>) -> Parsed {
    if at(p, Keyword::Null)? {
        return p.wrap(SyntaxKind::NullLiteral, |p| expect(p, Keyword::Null));
    }
    for word in NOW {
        if at(p, word)? {
            return p.wrap(SyntaxKind::BareCallExpr, |p| expect(p, word));
        }
    }
    // `?` is a literal to the grammar, but no value a schema can hold.
    if p.at_literal(LiteralForm::Parameter)? {
        return Err(p.expected(Expectation::Literal));
    }
    p.expect(&Terminal::Literal)
}
