//! The statements that change rows where Postgres takes less than `ansi`, or where a broken one needs an
//! error of its own. Its `DELETE` is `ansi`'s.
//!
//! ```text
//! insert      = as `ansi`'s, but no "DEFAULT" "VALUES" after a list of columns
//! update      = as `ansi`'s
//! merge       = "MERGE" "INTO" path [ [ "AS" ] name ] "USING" table "ON" expr when { when }
//! when        = "WHEN" matched [ "AND" expr ] "THEN" ( "UPDATE" set_clause | "DELETE" )
//!             | "WHEN" not_matched [ "AND" expr ] "THEN" "INSERT"
//!               ( [ "(" names ")" ] "VALUES" row | "DEFAULT" "VALUES" )
//! matched     = "MATCHED" | "NOT" "MATCHED" "BY" "SOURCE"
//! not_matched = "NOT" "MATCHED" [ "BY" "TARGET" ]
//! ```

use super::parts::{EQ, begins, expect_phrase};
use super::words::{word, words};
use crate::ansi;
use crate::ansi::data_statements::{
    DefaultValues, assignment, default_or_expr, insert, one_row, set_clause,
};
use crate::ansi::parts::{LPAREN, Parsed, at_column_names, column_names, expect_any, expected_any};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{Expectation, SyntaxKind};

/// `INSERT INTO t ...`.
#[derive(Debug, Clone, Copy)]
pub struct Insert;

impl SyntaxHook for Insert {
    fn first_words(&self) -> FirstWords {
        ansi::Insert.first_words()
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::InsertStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        if p.at_nth(2, word!("VALUES"))? && p.at_nth(3, &LPAREN)? && at_value(p, 4)? {
            return p.wrap(SyntaxKind::InsertStatement, |p| {
                expect_phrase(p, words!["INSERT", "INTO"])?;
                Err(no_table(p))
            });
        }
        insert(p, default_or_expr, DefaultValues::WithoutColumns)
    }
}

/// Whether the token `n` places after the next begins a value, and neither a column's name nor a query.
fn at_value(p: &mut ParserApi<'_>, n: usize) -> Result<bool, Reported> {
    for word in words!["NULL", "TRUE", "FALSE", "DEFAULT"] {
        if p.at_nth(n, word)? {
            return Ok(true);
        }
    }
    p.at_nth(n, &Terminal::Literal)
}

/// The error at a word that begins the next clause, where a table should be. `VALUES` and `SET` may
/// name one, so only what follows tells that they do not.
fn no_table(p: &mut ParserApi<'_>) -> Reported {
    p.expected(Expectation::Name(NamePosition::Table))
}

/// `UPDATE t SET ...`.
#[derive(Debug, Clone, Copy)]
pub struct Update;

impl SyntaxHook for Update {
    fn first_words(&self) -> FirstWords {
        ansi::Update.first_words()
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        ansi::Update.core_kind()
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        // `UPDATE SET a = 1`: no table named `SET` is followed by this.
        if p.at_nth(1, word!("SET"))?
            && p.at_name_nth(2, NamePosition::Column)?
            && p.at_nth(3, &EQ)?
        {
            return p.wrap(SyntaxKind::UpdateStatement, |p| {
                p.expect(word!("UPDATE"))?;
                Err(no_table(p))
            });
        }
        ansi::Update.parse(p)
    }
}

/// `MERGE INTO t USING s ON ... WHEN ...`. `DO NOTHING` and `RETURNING` are not supported yet.
#[derive(Debug, Clone, Copy)]
pub struct Merge;

impl SyntaxHook for Merge {
    fn first_words(&self) -> FirstWords {
        begins(words!["MERGE"])
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::MergeStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::MergeStatement, |p| {
            expect_phrase(p, words!["MERGE", "INTO"])?;
            // The table that changes is a name, and none of what else a `FROM` holds.
            if !p.at_name_nth(0, NamePosition::Table)? {
                return p.name_path(NamePosition::Table);
            }
            p.table_reference()?;
            p.expect(word!("USING"))?;
            p.table_reference()?;
            p.expect(word!("ON"))?;
            p.expr()?;
            when(p)?;
            while p.at(word!("WHEN"))? {
                when(p)?;
            }
            Ok(())
        })
    }
}

fn when(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::MergeWhen, |p| {
        p.expect(word!("WHEN"))?;
        let mut target_has_row = !p.eat(word!("NOT"))?;
        p.expect(word!("MATCHED"))?;
        if !target_has_row && p.eat(word!("BY"))? {
            target_has_row = p.at(word!("SOURCE"))?;
            expect_any(p, words!["SOURCE", "TARGET"])?;
        }
        if p.eat(word!("AND"))? {
            p.expr()?;
        }
        p.expect(word!("THEN"))?;
        if target_has_row {
            return change(p);
        }
        new_row(p)
    })
}

/// What is done to a row of the target.
fn change(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("UPDATE"))? {
        return set_clause(p, assignment);
    }
    expect_any(p, words!["UPDATE", "DELETE"])
}

fn new_row(p: &mut ParserApi<'_>) -> Parsed {
    p.expect(word!("INSERT"))?;
    let columns = at_column_names(p)?;
    if columns {
        column_names(p)?;
    }
    if columns || p.at(word!("VALUES"))? {
        return one_row(p, default_or_expr);
    }
    if p.eat(word!("DEFAULT"))? {
        return p.expect(word!("VALUES"));
    }
    Err(expected_any(p, words!["VALUES", "DEFAULT"]))
}
