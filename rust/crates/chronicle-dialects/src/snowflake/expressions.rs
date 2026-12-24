//! The expressions Snowflake reads its own way. The page of each is under
//! docs.snowflake.com/en/sql-reference.
//!
//! ```text
//! in              = operand [ "NOT" ] "IN" "(" ( query | expr { "," expr } ) ")"
//! quantified      = operand comparison ( "ANY" | "ALL" | "SOME" ) "(" query ")"
//! quantified_like = operand "LIKE" ( "ANY" | "ALL" ) "(" ( query | expr ) ")" [ "ESCAPE" operand ]
//! exists          = "EXISTS" "(" query ")"
//! position        = "POSITION" "(" ( operand "IN" operand | operand "," expr [ "," expr ] ) ")"
//! interval        = "INTERVAL" string [ unit [ "TO" unit ] ]
//! typed_literal   = ( "DATE" | "TIME" | "TIMESTAMP" ) string
//! over            = call "OVER" window_spec
//! ```

use super::operators::COMPARISONS;
use super::words::word;
use crate::ansi::expressions::{RANGES, call_by_word, in_brackets, interval, no_window};
use crate::ansi::parts::{COMMA, LPAREN, RPAREN, any_of, expect, expect_any, expected_any, string};
use crate::ansi::window::{FOLLOWING, PRECEDING, WindowForms, window_spec};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::operator_form::{Symbol, Word};
use chronicle_authoring::spec::Terminal;
use chronicle_authoring::{Keyword, SyntaxKind};

/// `a IN (...)` and `a NOT IN (...)` (functions/in). The brackets are the whole right side.
#[derive(Debug, Clone, Copy)]
pub struct In;

impl SyntaxHook for In {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::In).or(FirstWords::word(Keyword::Not).then(Keyword::In))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::BinaryExpression)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        in_brackets(p)
    }
}

const QUANTIFIERS: [Keyword; 3] = [Keyword::Any, Keyword::All, Keyword::Some];

/// `a = ANY (SELECT ...)` (operators-subquery): a comparison with the rows of a query. `SOME` is
/// `ANY` by another name (reserved-keywords).
#[derive(Debug, Clone, Copy)]
pub struct Quantified;

impl SyntaxHook for Quantified {
    fn first_words(&self) -> FirstWords {
        any_of(COMPARISONS, |comparison| {
            any_of(QUANTIFIERS, |quantifier| {
                FirstWords::symbol(comparison.clone()).then(quantifier)
            })
        })
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::BinaryExpression)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::BinaryExpression, |p| {
            expect_any(p, &COMPARISONS.map(Terminal::from))?;
            p.wrap(SyntaxKind::QuantifiedExpr, |p| {
                expect_any(p, &QUANTIFIERS.map(Terminal::from))?;
                p.brackets(ParserApi::query)
            })
        })
    }
}

/// `a LIKE ANY ('x')` and `a LIKE ALL ('x')`, with an `ESCAPE` or without (functions/like_any,
/// like_all). `NOT` stands before the whole of it. A list of patterns is not supported yet. Nor is an
/// `ESCAPE` after brackets that hold 256 tokens or more: its node is another kind, which a hook chooses
/// before it reads the brackets.
#[derive(Debug, Clone, Copy)]
pub struct QuantifiedLike;

const LIKE_QUANTIFIERS: [Keyword; 2] = [Keyword::Any, Keyword::All];

impl SyntaxHook for QuantifiedLike {
    fn first_words(&self) -> FirstWords {
        any_of(LIKE_QUANTIFIERS, |quantifier| {
            FirstWords::word(Keyword::Like).then(quantifier)
        })
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::BinaryExpression)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        let escaped = match closing_bracket(p, 2)? {
            Some(end) => p.at_nth(end + 1, &Keyword::Escape.into())?,
            None => false,
        };
        let kind = if escaped {
            SyntaxKind::TernaryExpression
        } else {
            SyntaxKind::BinaryExpression
        };
        p.wrap(kind, |p| {
            expect(p, Keyword::Like)?;
            p.wrap(SyntaxKind::QuantifiedExpr, |p| {
                expect_any(p, &LIKE_QUANTIFIERS.map(Terminal::from))?;
                p.brackets(|p| {
                    // A second bracket begins an expression.
                    if p.at_query_nth(0)? {
                        return p.query();
                    }
                    p.expr()
                })
            })?;
            if escaped {
                expect(p, Keyword::Escape)?;
                p.operand()?;
            }
            Ok(())
        })
    }
}

/// How many tokens [`closing_bracket`] looks at, and how many [`has_in`] does. Together with what the
/// hook reads next they stay within the
/// [`NO_PROGRESS_BUDGET`](chronicle_authoring::hook::NO_PROGRESS_BUDGET) of calls a hook has at one
/// place: the first makes two for a token, the second up to six.
const TO_BRACKET: usize = 256;
const TO_IN: usize = 128;

/// The place of the bracket that closes the one at `open`, if it is near enough to see.
pub(super) fn closing_bracket(
    p: &mut ParserApi<'_>,
    open: usize,
) -> Result<Option<usize>, Reported> {
    let mut depth = 0_usize;
    for n in open + 1..open + TO_BRACKET {
        if p.at_nth(n, &LPAREN)? {
            depth += 1;
        } else if p.at_nth(n, &RPAREN)? {
            if depth == 0 {
                return Ok(Some(n));
            }
            depth -= 1;
        }
    }
    Ok(None)
}

/// Whether an `IN` ends the first operand after `open`, a bracket. A comma or the closing bracket ends
/// it otherwise. What stands in brackets or between `CASE` and `END` is part of the operand.
fn has_in(p: &mut ParserApi<'_>, open: usize) -> Result<bool, Reported> {
    let mut brackets = 0_usize;
    let mut cases = 0_usize;
    for n in open + 1..open + TO_IN {
        if p.at_nth(n, &LPAREN)? {
            brackets += 1;
            continue;
        }
        if p.at_nth(n, &RPAREN)? {
            if brackets == 0 {
                return Ok(false);
            }
            brackets -= 1;
        }
        if brackets > 0 {
            continue;
        }
        // `t.case` is a name.
        if p.at_nth(n, &Keyword::Case.into())? && !p.at_nth(n - 1, &Symbol::Dot.into())? {
            cases += 1;
        } else if cases > 0 {
            if p.at_nth(n, &Keyword::End.into())? {
                cases -= 1;
            }
        } else if p.at_nth(n, &Keyword::In.into())? {
            return Ok(true);
        } else if p.at_nth(n, &COMMA)? {
            return Ok(false);
        }
    }
    Ok(false)
}

/// `EXISTS (SELECT ...)` (operators-subquery).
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
        call_by_word(p, |p| p.brackets(ParserApi::query))?;
        no_window(p)
    }
}

/// `POSITION(x IN y)` and `POSITION(x, y [, start])` (functions/position). It is registered at the
/// level of `IN`, so that neither side of one holds another. An `x` too long to look past
/// (128 tokens) needs the commas.
#[derive(Debug, Clone, Copy)]
pub struct Position;

const POSITION: Terminal = Terminal::Word(Word::Keyword(Keyword::Position));

impl SyntaxHook for Position {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Position).then(Symbol::LParen)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::SpecialCallExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        let has_in = has_in(p, 1)?;
        p.wrap(SyntaxKind::SpecialCallExpr, |p| {
            p.expect(&POSITION)?;
            p.brackets(|p| {
                if has_in {
                    return p.wrap(SyntaxKind::BinaryExpression, |p| {
                        p.operand()?;
                        expect(p, Keyword::In)?;
                        p.operand()
                    });
                }
                p.operand()?;
                p.expect(&COMMA)?;
                p.expr()?;
                if p.eat(&COMMA)? {
                    p.expr()?;
                }
                Ok(())
            })
        })
    }
}

/// `INTERVAL '1 year, 2 days'` and `INTERVAL '1' DAY` (data-types-datetime). A precision (`DAY(2)`) is
/// not supported yet.
///
/// Another unit after the string (`WEEK`, `QUARTER`, `DAYS`) is an error and no label of the column: the
/// page has it inside the string alone, and whoever writes it there means the unit. As a label it needs
/// its `AS`.
#[derive(Debug, Clone, Copy)]
pub struct Interval;

/// The units an interval has only inside its string. Each is a name anywhere else.
const IN_A_STRING: [Terminal; 10] = [
    word("DAYS"),
    word("HOURS"),
    word("MINUTES"),
    word("MONTHS"),
    word("QUARTER"),
    word("QUARTERS"),
    word("SECONDS"),
    word("WEEK"),
    word("WEEKS"),
    word("YEARS"),
];

impl SyntaxHook for Interval {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Interval).then(Terminal::Literal)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::IntervalExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        // The unit is the third token, so one that `interval` reads is not looked at.
        let mut misplaced = false;
        for unit in &IN_A_STRING {
            misplaced |= p.at_nth(2, unit)?;
        }
        interval(p)?;
        if misplaced {
            return Err(expected_any(p, &RANGES.map(|(unit, _)| unit.into())));
        }
        Ok(())
    }
}

/// `DATE '2024-08-14'`, and the same with `TIME` and `TIMESTAMP` (data-types-datetime).
#[derive(Debug, Clone, Copy)]
pub struct TypedLiteral;

const LITERAL_TYPES: [Keyword; 3] = [Keyword::Date, Keyword::Time, Keyword::Timestamp];

impl SyntaxHook for TypedLiteral {
    fn first_words(&self) -> FirstWords {
        any_of(LITERAL_TYPES, |name| {
            FirstWords::word(name).then(Terminal::Literal)
        })
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::TypedLiteralExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::TypedLiteralExpr, |p| {
            expect_any(p, &LITERAL_TYPES.map(Terminal::from))?;
            string(p)
        })
    }
}

/// `f(x) OVER (...)` (functions-window-syntax): "the OVER clause must contain parentheses", so no
/// window has a name, and a frame is of `ROWS` or `RANGE`. That a frame's first bound is not after its
/// last is not checked.
#[derive(Debug, Clone, Copy)]
pub struct Over;

const WINDOWS: WindowForms = WindowForms {
    units: &[
        Terminal::Word(Word::Keyword(Keyword::Rows)),
        Terminal::Word(Word::Keyword(Keyword::Range)),
    ],
    only_offset: &[PRECEDING],
    unbounded_start: &[PRECEDING],
    unbounded_end: &[FOLLOWING],
    no_window: &[],
};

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
            window_spec(p, &WINDOWS)
        })
    }
}
