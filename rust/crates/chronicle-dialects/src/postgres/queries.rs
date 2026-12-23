//! The query terms Postgres has beside `SELECT`.
//!
//! ```text
//! values = "VALUES" row { "," row }
//! row    = "(" expr { "," expr } ")"
//! table  = "TABLE" [ "ONLY" ] path [ "*" ]
//! ```

use super::parts::{STAR, begins};
use super::words::{word, words};
use crate::ansi::parts::list;
use chronicle_authoring::SyntaxKind;
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::spec::NamePosition;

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
