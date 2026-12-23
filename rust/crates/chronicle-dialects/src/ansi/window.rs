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
        p.after_call()?;
        p.wrap(SyntaxKind::WindowCallExpr, |p| {
            expect(p, Keyword::Over)?;
            if p.at(&LPAREN)? {
                window_spec(p)
            } else if p.at_name_nth(0)? {
                p.name(NamePosition::Window)
            } else {
                let window = Expectation::Name(NamePosition::Window);
                Err(expected_either(p, window, &[LPAREN]))
            }
        })
    }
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
        p.wrap(SyntaxKind::WindowClause, |p| {
            expect(p, Keyword::Window)?;
            list(p, |p| {
                p.wrap(SyntaxKind::NamedWindow, |p| {
                    p.define_name(NamePosition::Window)?;
                    expect(p, Keyword::As)?;
                    window_spec(p)
                })
            })
        })
    }
}

fn window_spec(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::WindowSpec, |p| {
        p.expect(&LPAREN)?;
        if eat(p, Keyword::Partition)? {
            expect(p, Keyword::By)?;
            list(p, ParserApi::expr)?;
        }
        if at(p, Keyword::Order)? {
            order_by(p)?;
        }
        if at(p, Keyword::Rows)? || at(p, Keyword::Range)? || at(p, Keyword::Groups)? {
            frame(p)?;
        }
        p.expect(&RPAREN)
    })
}

fn frame(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::WindowFrame, |p| {
        expect_any(
            p,
            &[
                Keyword::Rows.into(),
                Keyword::Range.into(),
                Keyword::Groups.into(),
            ],
        )?;
        if eat(p, Keyword::Between)? {
            bound(p, &[UNBOUNDED, Keyword::Current.into()])?;
            expect(p, Keyword::And)?;
            return bound(p, &[UNBOUNDED, Keyword::Current.into()]);
        }
        bound(
            p,
            &[Keyword::Between.into(), Keyword::Current.into(), UNBOUNDED],
        )
    })
}

const UNBOUNDED: Terminal = Terminal::Word(word!("UNBOUNDED"));

/// One end of a frame. `expected` is what an error lists beside an expression where none begins.
fn bound(p: &mut ParserApi<'_>, expected: &[Terminal]) -> Parsed {
    if eat(p, Keyword::Current)? {
        return expect(p, Keyword::Row);
    }
    if !p.eat(&UNBOUNDED)? {
        if !p.at_expr()? {
            return Err(expected_either(p, Expectation::Expression, expected));
        }
        p.expr()?;
    }
    expect_any(
        p,
        &[
            Terminal::Word(word!("PRECEDING")),
            Terminal::Word(word!("FOLLOWING")),
        ],
    )
}
