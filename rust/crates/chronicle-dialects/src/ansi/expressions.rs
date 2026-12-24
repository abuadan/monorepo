//! The expression forms of `ansi`: brackets, and the calls and literals with a syntax of their own.
//!
//! ```text
//! parenthesized  = "(" query ")" | "(" expr { "," expr } ")"
//! cast           = "CAST" "(" expr "AS" data_type ")"
//! case           = "CASE" [ expr ] when { when } [ "ELSE" expr ] "END"
//! when           = "WHEN" expr "THEN" expr
//! extract        = "EXTRACT" "(" name "FROM" expr ")"
//! trim           = "TRIM" "(" [ "LEADING" | "TRAILING" | "BOTH" ] [ expr ] [ "FROM" expr ] ")"
//! substring      = "SUBSTRING" "(" expr ( "FROM" expr [ "FOR" expr ] | "," expr { "," expr } ) ")"
//! position       = "POSITION" "(" expr { "," expr } ")"          `x IN y` is one expression
//! overlay        = "OVERLAY" "(" expr "PLACING" expr "FROM" expr [ "FOR" expr ] ")"
//! quantified     = ( "ANY" | "ALL" | "SOME" ) "(" ( query | expr ) ")"
//! exists         = "EXISTS" "(" query ")"
//! interval       = "INTERVAL" literal [ unit [ "TO" unit ] ]
//! typed_literal  = ( "DATE" | "TIME" | "TIMESTAMP" | "DATETIME" ) literal
//! array_literal  = "ARRAY" "[" [ expr { "," expr } ] "]"
//! struct_literal = "STRUCT" "(" [ field { "," field } ] ")"
//! field          = expr [ "AS" name ]
//! ```
//!
//! Each is chosen only when its first words are all there, so a column named `cast` or `date` is
//! still a column.

use super::parts::{
    COMMA, LPAREN, Parsed, RPAREN, at, eat, eat_any, expect, expect_any, list, string,
};
use super::query::bracketed_query;
use super::word;
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::operator_form::{Symbol, Word};
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{Expectation, Keyword, SyntaxKind};

/// `KEYWORD (`, how most of these begin.
fn call(name: impl Into<Word>) -> FirstWords {
    FirstWords::word(name).then(Symbol::LParen)
}

/// `( ... )` where an expression stands: a value or a row in a `ParenthesizedExpression`, or a
/// subquery in a `SubqueryExpr`, told apart by the word after the bracket. More than one
/// expression is a row, as in `(a, b) IN ((1, 2))`.
#[derive(Debug, Clone, Copy)]
pub struct Parenthesized;

impl SyntaxHook for Parenthesized {
    fn first_words(&self) -> FirstWords {
        FirstWords::symbol(Symbol::LParen)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::ParenthesizedExpression)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        parenthesized(p)
    }
}

/// `( query )` or `( expr {, expr} )`.
pub(crate) fn parenthesized(p: &mut ParserApi<'_>) -> Parsed {
    if p.at_query_nth(1)? {
        return bracketed_query(p, SyntaxKind::SubqueryExpr);
    }
    p.wrap(SyntaxKind::ParenthesizedExpression, |p| {
        p.brackets(|p| list(p, ParserApi::expr))
    })
}

/// `a [NOT] IN (...)`, from its word, for a dialect whose brackets are the whole right side.
pub(crate) fn in_brackets(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::BinaryExpression, |p| {
        eat(p, Keyword::Not)?;
        expect(p, Keyword::In)?;
        parenthesized(p)
    })
}

/// `COALESCE(a, b)` and its like: a call by a word that is no function, whose arguments `arguments`
/// reads, brackets included.
pub(crate) fn call_by_word<'p>(
    p: &mut ParserApi<'p>,
    arguments: impl FnOnce(&mut ParserApi<'p>) -> Parsed,
) -> Parsed {
    p.wrap(SyntaxKind::CallExpr, |p| {
        p.wrap(SyntaxKind::Path, |p| {
            p.wrap(SyntaxKind::NameRef, ParserApi::bump_name)
        })?;
        p.wrap(SyntaxKind::ArgList, arguments)
    })
}

/// Fail at an `OVER`, which a call that is no function cannot have.
pub(crate) fn no_window(p: &mut ParserApi<'_>) -> Parsed {
    if at(p, Keyword::Over)? {
        return Err(p.expected(Expectation::Named("the end of the expression".into())));
    }
    Ok(())
}

/// `CAST(x AS type)`.
#[derive(Debug, Clone, Copy)]
pub struct Cast;

impl SyntaxHook for Cast {
    fn first_words(&self) -> FirstWords {
        call(Keyword::Cast)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::CastExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        cast(p)
    }
}

/// `CAST(x AS type)`, from its word.
pub(crate) fn cast(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::CastExpr, |p| {
        expect(p, Keyword::Cast)?;
        p.expect(&LPAREN)?;
        p.expr()?;
        expect(p, Keyword::As)?;
        p.data_type()?;
        p.expect(&RPAREN)
    })
}

/// `CASE [x] WHEN a THEN b ... [ELSE c] END`.
#[derive(Debug, Clone, Copy)]
pub struct Case;

impl SyntaxHook for Case {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Case)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::CaseExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::CaseExpr, |p| {
            expect(p, Keyword::Case)?;
            if p.at_expr()? {
                p.expr()?;
            }
            when_branch(p)?;
            while at(p, Keyword::When)? {
                when_branch(p)?;
            }
            if eat(p, Keyword::Else)? {
                p.expr()?;
            }
            expect(p, Keyword::End)
        })
    }
}

fn when_branch(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::WhenBranch, |p| {
        expect(p, Keyword::When)?;
        p.expr()?;
        expect(p, Keyword::Then)?;
        p.expr()
    })
}

/// `EXTRACT(field FROM x)`.
#[derive(Debug, Clone, Copy)]
pub struct Extract;

impl SyntaxHook for Extract {
    fn first_words(&self) -> FirstWords {
        call(Keyword::Extract)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::ExtractExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::ExtractExpr, |p| {
            expect(p, Keyword::Extract)?;
            p.expect(&LPAREN)?;
            p.name(NamePosition::Column)?;
            expect(p, Keyword::From)?;
            p.expr()?;
            p.expect(&RPAREN)
        })
    }
}

/// `TRIM([LEADING | TRAILING | BOTH] [characters] [FROM] x)`.
#[derive(Debug, Clone, Copy)]
pub struct Trim;

impl SyntaxHook for Trim {
    fn first_words(&self) -> FirstWords {
        call(Keyword::Trim)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::SpecialCallExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::SpecialCallExpr, |p| {
            expect(p, Keyword::Trim)?;
            p.expect(&LPAREN)?;
            eat_any(
                p,
                &[
                    Keyword::Leading.into(),
                    Keyword::Trailing.into(),
                    Keyword::Both.into(),
                ],
            )?;
            if p.at_expr()? {
                p.expr()?;
            }
            if eat(p, Keyword::From)? {
                p.expr()?;
            }
            p.expect(&RPAREN)
        })
    }
}

/// `SUBSTRING(x FROM start [FOR length])`, or with commas.
#[derive(Debug, Clone, Copy)]
pub struct Substring;

impl SyntaxHook for Substring {
    fn first_words(&self) -> FirstWords {
        call(Keyword::Substring)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::SpecialCallExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::SpecialCallExpr, |p| {
            expect(p, Keyword::Substring)?;
            p.expect(&LPAREN)?;
            p.expr()?;
            if eat(p, Keyword::From)? {
                p.expr()?;
                if eat(p, Keyword::For)? {
                    p.expr()?;
                }
            } else {
                expect_any(p, &[Keyword::From.into(), COMMA])?;
                list(p, ParserApi::expr)?;
            }
            p.expect(&RPAREN)
        })
    }
}

/// `POSITION(x IN y)`.
#[derive(Debug, Clone, Copy)]
pub struct Position;

impl SyntaxHook for Position {
    fn first_words(&self) -> FirstWords {
        call(Keyword::Position)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::SpecialCallExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::SpecialCallExpr, |p| {
            expect(p, Keyword::Position)?;
            p.expect(&LPAREN)?;
            list(p, ParserApi::expr)?;
            p.expect(&RPAREN)
        })
    }
}

/// `OVERLAY(x PLACING y FROM start [FOR length])`.
#[derive(Debug, Clone, Copy)]
pub struct Overlay;

impl SyntaxHook for Overlay {
    fn first_words(&self) -> FirstWords {
        call(Keyword::Overlay)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::SpecialCallExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::SpecialCallExpr, |p| {
            expect(p, Keyword::Overlay)?;
            p.expect(&LPAREN)?;
            p.expr()?;
            p.expect(&Terminal::Word(word!("PLACING")))?;
            p.expr()?;
            expect(p, Keyword::From)?;
            p.expr()?;
            if eat(p, Keyword::For)? {
                p.expr()?;
            }
            p.expect(&RPAREN)
        })
    }
}

/// `ANY (...)`, `ALL (...)` or `SOME (...)`, after a comparison.
#[derive(Debug, Clone, Copy)]
pub struct Quantified;

impl SyntaxHook for Quantified {
    fn first_words(&self) -> FirstWords {
        call(Keyword::Any)
            .or(call(Keyword::All))
            .or(call(Keyword::Some))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::QuantifiedExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::QuantifiedExpr, |p| {
            expect_any(
                p,
                &[
                    Keyword::Any.into(),
                    Keyword::All.into(),
                    Keyword::Some.into(),
                ],
            )?;
            p.expect(&LPAREN)?;
            if p.at_query()? {
                p.query()?;
            } else if p.at_expr()? {
                p.expr()?;
            } else {
                return Err(p.expected(Expectation::Named("a query or an expression".into())));
            }
            p.expect(&RPAREN)
        })
    }
}

/// `EXISTS (SELECT ...)`. It holds a query and nothing else, and is no function, so it has no window.
#[derive(Debug, Clone, Copy)]
pub struct Exists;

impl SyntaxHook for Exists {
    fn first_words(&self) -> FirstWords {
        call(Keyword::Exists)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::ExistsExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        exists(p)
    }
}

/// `EXISTS (query)`, from its word.
pub(crate) fn exists(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::ExistsExpr, |p| {
        expect(p, Keyword::Exists)?;
        p.brackets(ParserApi::query)
    })?;
    no_window(p)
}

/// `INTERVAL '1' DAY`.
#[derive(Debug, Clone, Copy)]
pub struct Interval;

/// The units of an interval.
const UNITS: [Terminal; 8] = [
    Terminal::Word(Word::Keyword(Keyword::Year)),
    Terminal::Word(word!("QUARTER")),
    Terminal::Word(Word::Keyword(Keyword::Month)),
    Terminal::Word(word!("WEEK")),
    Terminal::Word(Word::Keyword(Keyword::Day)),
    Terminal::Word(Word::Keyword(Keyword::Hour)),
    Terminal::Word(Word::Keyword(Keyword::Minute)),
    Terminal::Word(Word::Keyword(Keyword::Second)),
];

impl SyntaxHook for Interval {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Interval).then(Terminal::Literal)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::IntervalExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::IntervalExpr, |p| {
            expect(p, Keyword::Interval)?;
            p.expect(&Terminal::Literal)?;
            if eat_any(p, &UNITS)? && eat(p, Keyword::To)? {
                expect_any(p, &UNITS)?;
            }
            Ok(())
        })
    }
}

/// The units of an interval that is written with a string, each with those that can end a range that
/// begins with it.
pub(crate) const RANGES: [(Keyword, &[Keyword]); 6] = {
    use Keyword::{Day, Hour, Minute, Month, Second, Year};
    [
        (Year, &[Month]),
        (Month, &[]),
        (Day, &[Hour, Minute, Second]),
        (Hour, &[Minute, Second]),
        (Minute, &[Second]),
        (Second, &[]),
    ]
};

/// `INTERVAL '1' DAY`, for a dialect that takes a string alone and the standard's units. Any other
/// word after the string is no part of it.
pub(crate) fn interval(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::IntervalExpr, |p| {
        expect(p, Keyword::Interval)?;
        string(p)?;
        for (unit, ends) in RANGES {
            if eat(p, unit)? {
                if !ends.is_empty() && eat(p, Keyword::To)? {
                    let ends: Vec<_> = ends.iter().copied().map(Terminal::from).collect();
                    expect_any(p, &ends)?;
                }
                break;
            }
        }
        Ok(())
    })
}

/// `DATE '2024-01-01'` and its kin: a type's name before a string of it.
#[derive(Debug, Clone, Copy)]
pub struct TypedLiteral;

/// The types that can stand before a literal.
fn literal_types() -> [Terminal; 4] {
    [
        Keyword::Date.into(),
        Keyword::Time.into(),
        Keyword::Timestamp.into(),
        Terminal::Word(word!("DATETIME")),
    ]
}

impl SyntaxHook for TypedLiteral {
    fn first_words(&self) -> FirstWords {
        let typed = |name: Word| FirstWords::word(name).then(Terminal::Literal);
        typed(Keyword::Date.into())
            .or(typed(Keyword::Time.into()))
            .or(typed(Keyword::Timestamp.into()))
            .or(typed(word!("DATETIME")))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::TypedLiteralExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::TypedLiteralExpr, |p| {
            expect_any(p, &literal_types())?;
            p.expect(&Terminal::Literal)
        })
    }
}

/// `ARRAY[1, 2]`.
#[derive(Debug, Clone, Copy)]
pub struct ArrayLiteral;

impl SyntaxHook for ArrayLiteral {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Array).then(Symbol::LBracket)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::ArrayExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::ArrayExpr, |p| {
            expect(p, Keyword::Array)?;
            p.expect(&Symbol::LBracket.into())?;
            if p.at_expr()? {
                list(p, ParserApi::expr)?;
            }
            p.expect(&Symbol::RBracket.into())
        })
    }
}

/// `STRUCT(1 AS a, 'x')`.
#[derive(Debug, Clone, Copy)]
pub struct StructLiteral;

impl SyntaxHook for StructLiteral {
    fn first_words(&self) -> FirstWords {
        call(word!("STRUCT"))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::StructExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::StructExpr, |p| {
            p.expect(&Terminal::Word(word!("STRUCT")))?;
            p.expect(&LPAREN)?;
            if p.at_expr()? {
                list(p, |p| {
                    p.expr()?;
                    if eat(p, Keyword::As)? {
                        p.name(NamePosition::Column)?;
                    }
                    Ok(())
                })?;
            }
            p.expect(&RPAREN)
        })
    }
}
