//! The query terms Postgres has beside `SELECT`, and its own `FETCH`.
//!
//! ```text
//! values = "VALUES" row { "," row }
//! row    = "(" expr { "," expr } ")"
//! table  = "TABLE" [ "ONLY" ] path [ "*" ]
//! fetch  = offset [ first ] | first
//! offset = "OFFSET" count ( "ROW" | "ROWS" )
//! first  = "FETCH" ( "FIRST" | "NEXT" ) [ count ] ( "ROW" | "ROWS" ) ( "ONLY" | "WITH" "TIES" )
//! count  = [ "+" | "-" ] number | literal | "(" expr ")"
//! ```

use super::parts::{MINUS, PLUS, STAR, begins};
use super::words::{word, words};
use crate::ansi;
use crate::ansi::clauses::fetch;
use crate::ansi::expressions::parenthesized;
use crate::ansi::parts::{LPAREN, Parsed, eat_any, list};
use chronicle_authoring::SyntaxKind;
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::spec::{NamePosition, Terminal};

/// `VALUES (1), (2)` as a query. The `VALUES` of an `INSERT` is that statement's own, and the only
/// one where `DEFAULT` is a keyword.
#[derive(Debug, Clone, Copy)]
pub struct Values;

impl SyntaxHook for Values {
    fn first_words(&self) -> FirstWords {
        begins(words!["VALUES"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("VALUES"))?;
            list(p, |p| {
                p.wrap(SyntaxKind::ValuesRow, |p| {
                    p.brackets(|p| list(p, ParserApi::expr))
                })
            })
        })
    }
}

/// `TABLE t`: every row and column of a table.
#[derive(Debug, Clone, Copy)]
pub struct Table;

impl SyntaxHook for Table {
    fn first_words(&self) -> FirstWords {
        begins(words!["TABLE"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("TABLE"))?;
            p.eat(word!("ONLY"))?;
            p.name_path(NamePosition::Table)?;
            p.eat(&STAR)?;
            Ok(())
        })
    }
}

/// `OFFSET 1 ROW FETCH FIRST 5 ROWS ONLY`, in place of [`ansi::Fetch`]: no `PERCENT`, and a number
/// that is no constant is in brackets. An `OFFSET` with no `ROW`, or after the `FETCH`, is not
/// supported yet.
#[derive(Debug, Clone, Copy)]
pub struct Fetch;

impl SyntaxHook for Fetch {
    fn first_words(&self) -> FirstWords {
        ansi::Fetch.first_words()
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::FetchClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        fetch(p, count, count)
    }
}

fn count(p: &mut ParserApi<'_>) -> Parsed {
    if p.at(&LPAREN)? {
        return parenthesized(p);
    }
    if p.at(&PLUS)? || p.at(&MINUS)? {
        return p.wrap(SyntaxKind::PrefixExpression, |p| {
            eat_any(p, &[PLUS, MINUS])?;
            p.expect_number()
        });
    }
    p.expect(&Terminal::Literal)
}
