//! Windows: `OVER` after a function call, and the `WINDOW` clause that names them.
//!
//! ```text
//! over           = call "OVER" ( name | window_spec )
//! window         = "WINDOW" named_window { "," named_window }
//! named_window   = name "AS" window_spec
//! window_spec    = "(" [ "PARTITION" "BY" expr { "," expr } ] [ order_by ] [ frame ] ")"
//! frame          = ( "ROWS" | "RANGE" | "GROUPS" ) ( "BETWEEN" bound "AND" bound | bound )
//! bound          = "UNBOUNDED" ( "PRECEDING" | "FOLLOWING" ) | "CURRENT" "ROW"
//!                | expr ( "PRECEDING" | "FOLLOWING" )
//! ```

use super::clauses::order_by;
use super::parts::{LPAREN, Parsed, RPAREN, at, eat, expect, expect_any, expected_either, list};
use super::word;
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::operator_form::Word;
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{Expectation, Keyword, SyntaxKind};

/// `f(x) OVER w` or `f(x) OVER (...)`. It takes only a function call on its left.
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
        over(p, &FORMS)
    }
}

/// `OVER w` or `OVER (...)` after a call.
pub(crate) fn over(p: &mut ParserApi<'_>, own: &WindowForms) -> Parsed {
    p.after_call()?;
    p.wrap(SyntaxKind::WindowCallExpr, |p| {
        expect(p, Keyword::Over)?;
        if p.at(&LPAREN)? {
            window_spec(p, own)
        } else if p.at_name_nth(0, NamePosition::Window)? && !at_no_window(p, own)? {
            p.name(NamePosition::Window)
        } else {
            let window = Expectation::Name(NamePosition::Window);
            Err(expected_either(p, window, &[LPAREN]))
        }
    })
}

/// `WINDOW name AS (...)`, the windows a `SELECT` names.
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
        window_clause(p, &FORMS)
    }
}

/// `WINDOW name AS (...) {, name AS (...)}`.
pub(crate) fn window_clause(p: &mut ParserApi<'_>, own: &WindowForms) -> Parsed {
    p.wrap(SyntaxKind::WindowClause, |p| {
        expect(p, Keyword::Window)?;
        if at_no_window(p, own)? {
            return Err(p.expected(Expectation::Name(NamePosition::Window)));
        }
        list(p, |p| {
            p.wrap(SyntaxKind::NamedWindow, |p| {
                p.define_name(NamePosition::Window)?;
                expect(p, Keyword::As)?;
                window_spec(p, own)
            })
        })
    })
}

/// The parts of a window that a dialect may read its own way.
pub(crate) struct WindowForms {
    /// The words a frame begins with.
    pub(crate) units: &'static [Terminal],
    /// What may follow a number that is the only bound of a frame.
    pub(crate) only_offset: &'static [Terminal],
    /// What may follow `UNBOUNDED` where a frame starts, or at its only bound.
    pub(crate) unbounded_start: &'static [Terminal],
    /// What may follow `UNBOUNDED` where a frame ends.
    pub(crate) unbounded_end: &'static [Terminal],
    /// The words that are names elsewhere, but name no window right after `OVER` or `WINDOW`.
    pub(crate) no_window: &'static [Terminal],
}

pub(crate) const PRECEDING: Terminal = Terminal::Word(word!("PRECEDING"));
pub(crate) const FOLLOWING: Terminal = Terminal::Word(word!("FOLLOWING"));
pub(crate) const DIRECTIONS: [Terminal; 2] = [PRECEDING, FOLLOWING];
pub(crate) const UNITS: [Terminal; 3] = [
    Terminal::Word(Word::Keyword(Keyword::Rows)),
    Terminal::Word(Word::Keyword(Keyword::Range)),
    Terminal::Word(Word::Keyword(Keyword::Groups)),
];

/// `ansi` reads both directions at both ends; which make a frame is not checked here.
const FORMS: WindowForms = WindowForms {
    units: &UNITS,
    only_offset: &DIRECTIONS,
    unbounded_start: &DIRECTIONS,
    unbounded_end: &DIRECTIONS,
    no_window: &[],
};

fn at_no_window(p: &mut ParserApi<'_>, own: &WindowForms) -> Result<bool, Reported> {
    for word in own.no_window {
        if p.at(word)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `( ... )`, a window's definition.
pub(crate) fn window_spec(p: &mut ParserApi<'_>, own: &WindowForms) -> Parsed {
    p.wrap(SyntaxKind::WindowSpec, |p| {
        p.expect(&LPAREN)?;
        if eat(p, Keyword::Partition)? {
            expect(p, Keyword::By)?;
            list(p, ParserApi::expr)?;
        }
        if at(p, Keyword::Order)? {
            order_by(p)?;
        }
        for unit in own.units {
            if p.at(unit)? {
                frame(p, own)?;
                break;
            }
        }
        p.expect(&RPAREN)
    })
}

fn frame(p: &mut ParserApi<'_>, own: &WindowForms) -> Parsed {
    p.wrap(SyntaxKind::WindowFrame, |p| {
        expect_any(p, own.units)?;
        if eat(p, Keyword::Between)? {
            let expected = [UNBOUNDED, Keyword::Current.into()];
            bound(p, own.unbounded_start, &DIRECTIONS, &expected)?;
            expect(p, Keyword::And)?;
            return bound(p, own.unbounded_end, &DIRECTIONS, &expected);
        }
        bound(
            p,
            own.unbounded_start,
            own.only_offset,
            &[Keyword::Between.into(), Keyword::Current.into(), UNBOUNDED],
        )
    })
}

const UNBOUNDED: Terminal = Terminal::Word(word!("UNBOUNDED"));

/// One end of a frame. `unbounded` is what may follow `UNBOUNDED` there and `offset` what may follow a
/// number, and `expected` is what an error lists beside an expression where none begins.
fn bound(
    p: &mut ParserApi<'_>,
    unbounded: &[Terminal],
    offset: &[Terminal],
    expected: &[Terminal],
) -> Parsed {
    if eat(p, Keyword::Current)? {
        return expect(p, Keyword::Row);
    }
    if p.eat(&UNBOUNDED)? {
        return expect_any(p, unbounded);
    }
    if !p.at_expr()? {
        return Err(expected_either(p, Expectation::Expression, expected));
    }
    p.expr()?;
    expect_any(p, offset)
}
