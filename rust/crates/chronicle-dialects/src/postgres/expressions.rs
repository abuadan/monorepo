//! The expressions Postgres reads its own way: each form has what `gram.y` lets it have.
//!
//! ```text
//! in           = operand [ "NOT" ] "IN" "(" ( query | expr { "," expr } ) ")"
//! quantified   = operand operator ( "ANY" | "ALL" | "SOME" ) "(" ( query | expr ) ")"
//!                operator: a comparison, or [ "NOT" ] "LIKE"
//! position     = "POSITION" "(" operand "IN" operand ")"
//! trim         = "TRIM" "(" [ "LEADING" | "TRAILING" | "BOTH" ] ( expr [ "FROM" expr ] | "FROM" expr ) ")"
//! interval     = "INTERVAL" string [ unit [ "TO" unit ] ]
//! typed_literal = ( "DATE" | "TIME" | "TIMESTAMP" ) string
//! current_time = ( "CURRENT_TIME" | "CURRENT_TIMESTAMP" | "LOCALTIME" | "LOCALTIMESTAMP" )
//!                "(" integer ")"
//! exists       = "EXISTS" "(" query ")"
//! query_call   = "ARRAY" "(" query ")"
//! keyword_call = word "(" [ expr { "," expr } ] ")"       as many as the word takes
//! ```

use super::operators::COMPARISONS;
use super::parts::{at_any, begins};
use super::words::{terminal, word, words};
use crate::ansi::expressions::{call_by_word, exists, in_brackets, interval, no_window};
use crate::ansi::parts::{
    COMMA, LPAREN, Parsed, RPAREN, any_of, at, eat, eat_any, expect, expect_any, expected_any,
    string,
};
use chronicle_authoring::hook::{FirstWords, LiteralForm, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::spec::Terminal;
use chronicle_authoring::{Expectation, Keyword, SyntaxKind};
use std::ops::RangeInclusive;
use std::slice;

/// `a IN (...)` and `a NOT IN (...)`. The brackets are the whole right side.
#[derive(Debug, Clone, Copy)]
pub struct In;

impl SyntaxHook for In {
    fn first_words(&self) -> FirstWords {
        begins(words!["IN"]).or(begins(words!["NOT", "IN"]))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::BinaryExpression)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        in_brackets(p)
    }
}

const QUANTIFIERS: [Keyword; 3] = [Keyword::Any, Keyword::All, Keyword::Some];

/// `a = ANY (...)`: a comparison with each row of a query or each element of an array. The words
/// `ANY`, `ALL` and `SOME` are reserved, and stand nowhere else.
#[derive(Debug, Clone, Copy)]
pub struct Quantified;

impl SyntaxHook for Quantified {
    fn first_words(&self) -> FirstWords {
        let quantified = |comparison: Symbol| {
            any_of(QUANTIFIERS, |quantifier| {
                FirstWords::symbol(comparison.clone()).then(quantifier)
            })
        };
        any_of(COMPARISONS, quantified)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::BinaryExpression)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::BinaryExpression, |p| {
            expect_any(p, &COMPARISONS.map(Terminal::from))?;
            quantified(p)
        })
    }
}

/// `a LIKE ANY (...)` and `a NOT LIKE ANY (...)`.
#[derive(Debug, Clone, Copy)]
pub struct QuantifiedLike;

impl SyntaxHook for QuantifiedLike {
    fn first_words(&self) -> FirstWords {
        any_of(QUANTIFIERS, |quantifier| {
            let like = begins(words!["LIKE"]).then(quantifier);
            like.or(begins(words!["NOT", "LIKE"]).then(quantifier))
        })
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::BinaryExpression)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::BinaryExpression, |p| {
            p.eat(word!("NOT"))?;
            p.expect(word!("LIKE"))?;
            quantified(p)
        })
    }
}

fn quantified(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::QuantifiedExpr, |p| {
        expect_any(p, &QUANTIFIERS.map(Terminal::from))?;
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

/// `POSITION(x IN y)`. It is registered at the level of `IN`, so that neither side holds an `IN`.
/// Postgres also takes a comparison there, which is not supported.
#[derive(Debug, Clone, Copy)]
pub struct Position;

impl SyntaxHook for Position {
    fn first_words(&self) -> FirstWords {
        begins(words!["POSITION"]).then(Symbol::LParen)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::SpecialCallExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::SpecialCallExpr, |p| {
            p.expect(word!("POSITION"))?;
            p.expect(&LPAREN)?;
            p.wrap(SyntaxKind::BinaryExpression, |p| {
                p.operand()?;
                expect(p, Keyword::In)?;
                p.operand()
            })?;
            p.expect(&RPAREN)
        })
    }
}

/// `TRIM([LEADING | TRAILING | BOTH] [characters] [FROM] x)`. A list after a comma is not supported
/// yet.
#[derive(Debug, Clone, Copy)]
pub struct Trim;

impl SyntaxHook for Trim {
    fn first_words(&self) -> FirstWords {
        begins(words!["TRIM"]).then(Symbol::LParen)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::SpecialCallExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::SpecialCallExpr, |p| {
            p.expect(word!("TRIM"))?;
            p.expect(&LPAREN)?;
            eat_any(p, words!["LEADING", "TRAILING", "BOTH"])?;
            if !at(p, Keyword::From)? {
                p.expr()?;
            }
            if eat(p, Keyword::From)? {
                p.expr()?;
            }
            p.expect(&RPAREN)
        })
    }
}

/// `INTERVAL '1' DAY`.
#[derive(Debug, Clone, Copy)]
pub struct Interval;

impl SyntaxHook for Interval {
    fn first_words(&self) -> FirstWords {
        begins(words!["INTERVAL"]).then(Terminal::Literal)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::IntervalExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        interval(p)
    }
}

/// `DATE '2024-01-01'` and its kin: a type's name before a string of it. Postgres takes any type's
/// name there, which is not supported yet.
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

/// `CURRENT_TIMESTAMP(3)`: the time now, with the digits of its seconds. Without brackets the word
/// is a value of the dialect's words.
#[derive(Debug, Clone, Copy)]
pub struct CurrentTime;

const NOW: [Keyword; 4] = [
    Keyword::CurrentTime,
    Keyword::CurrentTimestamp,
    Keyword::Localtime,
    Keyword::Localtimestamp,
];

impl SyntaxHook for CurrentTime {
    fn first_words(&self) -> FirstWords {
        any_of(NOW, |word| FirstWords::word(word).then(Symbol::LParen))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::CallExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        call_by_word(p, |p| {
            p.brackets(|p| {
                if p.at_literal(LiteralForm::Integer)? {
                    return p.expect(&Terminal::Literal);
                }
                Err(p.expected(Expectation::Named("a whole number".into())))
            })
        })?;
        no_window(p)
    }
}

/// `EXISTS (SELECT ...)`.
#[derive(Debug, Clone, Copy)]
pub struct Exists;

impl SyntaxHook for Exists {
    fn first_words(&self) -> FirstWords {
        begins(words!["EXISTS"]).then(Symbol::LParen)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::ExistsExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        exists(p)
    }
}

/// `ARRAY(SELECT ...)`: a call that takes a query without brackets of its own.
#[derive(Debug, Clone, Copy)]
pub struct QueryCall;

impl SyntaxHook for QueryCall {
    fn first_words(&self) -> FirstWords {
        begins(words!["ARRAY"]).then(Symbol::LParen)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::CallExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        call_by_word(p, |p| p.brackets(ParserApi::query))?;
        no_window(p)
    }
}

/// `COALESCE(a, b)` and the other calls by a keyword that names no function. Each takes as many
/// arguments as `gram.y` says, with no `*` and no `DISTINCT`, and only `JSON_ARRAYAGG` has a window.
/// What some of them take besides (`JSON_VALUE(... RETURNING int)`) is not supported yet.
#[derive(Debug, Clone, Copy)]
pub struct KeywordCall;

/// The words, each with the fewest and the most arguments it takes.
static KEYWORD_CALLS: [(Terminal, RangeInclusive<usize>); 19] = {
    const ANY: usize = usize::MAX;
    [
        (terminal("COALESCE"), 1..=ANY),
        (terminal("GREATEST"), 1..=ANY),
        (terminal("GROUPING"), 1..=ANY),
        (terminal("JSON"), 1..=1),
        (JSON_ARRAY, 0..=ANY),
        (WITH_A_WINDOW, 1..=1),
        (terminal("JSON_EXISTS"), 2..=2),
        (terminal("JSON_OBJECT"), 0..=ANY),
        (terminal("JSON_QUERY"), 2..=2),
        (terminal("JSON_SCALAR"), 1..=1),
        (terminal("JSON_SERIALIZE"), 1..=1),
        (terminal("JSON_VALUE"), 2..=2),
        (terminal("LEAST"), 1..=ANY),
        (terminal("MERGE_ACTION"), 0..=0),
        (NORMALIZE, 1..=2),
        (terminal("NULLIF"), 2..=2),
        (terminal("ROW"), 0..=ANY),
        (terminal("XMLCONCAT"), 1..=ANY),
        (terminal("XMLFOREST"), 1..=ANY),
    ]
};

/// It takes a query in the place of its arguments too.
const JSON_ARRAY: Terminal = terminal("JSON_ARRAY");
/// An aggregate.
const WITH_A_WINDOW: Terminal = terminal("JSON_ARRAYAGG");
/// Its second argument is one of four words.
const NORMALIZE: Terminal = terminal("NORMALIZE");

impl SyntaxHook for KeywordCall {
    fn first_words(&self) -> FirstWords {
        any_of(KEYWORD_CALLS.each_ref(), |(word, _)| {
            begins(slice::from_ref(word)).then(Symbol::LParen)
        })
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::CallExpr)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        for (word, count) in &KEYWORD_CALLS {
            if !p.at(word)? {
                continue;
            }
            call_by_word(p, |p| {
                if *word == JSON_ARRAY && p.at_query_nth(1)? {
                    return p.brackets(ParserApi::query);
                }
                if *word == NORMALIZE {
                    return p.brackets(normalized);
                }
                p.brackets(|p| arguments(p, count))
            })?;
            return if *word == WITH_A_WINDOW {
                Ok(())
            } else {
                no_window(p)
            };
        }
        Err(p.expected(Expectation::Expression))
    }
}

fn arguments(p: &mut ParserApi<'_>, count: &RangeInclusive<usize>) -> Parsed {
    if *count.start() == 0 && p.at(&RPAREN)? {
        return Ok(());
    }
    for number in 1..=*count.end() {
        p.expr()?;
        if number < *count.start() {
            p.expect(&COMMA)?;
        } else if number == *count.end() || !p.eat(&COMMA)? {
            break;
        }
    }
    Ok(())
}

/// `text [, NFC]`.
fn normalized(p: &mut ParserApi<'_>) -> Parsed {
    p.expr()?;
    if p.eat(&COMMA)? {
        let forms = words!["NFC", "NFD", "NFKC", "NFKD"];
        if !(at_any(p, forms)? && p.at_nth(1, &RPAREN)?) {
            return Err(expected_any(p, forms));
        }
        p.expr()?;
    }
    Ok(())
}
