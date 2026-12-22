//! The clauses of `SELECT`, in the order it takes them.
//!
//! ```text
//! from     = "FROM" table { "," table | join }
//! where    = "WHERE" expr
//! group_by = "GROUP" "BY" expr { "," expr }
//! having   = "HAVING" expr
//! order_by = "ORDER" "BY" sort_item { "," sort_item }
//! sort_item = expr [ "ASC" | "DESC" ] [ "NULLS" ( "FIRST" | "LAST" ) ]
//! limit    = "LIMIT" expr [ "OFFSET" expr ]
//! ```

use super::parts::{Parsed, eat, eat_any, expect, expect_any, list, where_clause};
use super::word;
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::spec::Terminal;
use chronicle_authoring::{Keyword, SyntaxKind};

/// `FROM`: tables, separated by commas or joined.
#[derive(Debug, Clone, Copy)]
pub struct From;

impl SyntaxHook for From {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::From)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::FromClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::FromClause, |p| {
            expect(p, Keyword::From)?;
            p.table_references()
        })
    }
}

/// `WHERE condition`.
#[derive(Debug, Clone, Copy)]
pub struct Where;

impl SyntaxHook for Where {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Where)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::WhereClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        where_clause(p)
    }
}

/// `GROUP BY` expressions.
#[derive(Debug, Clone, Copy)]
pub struct GroupBy;

impl SyntaxHook for GroupBy {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Group).then(Keyword::By)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::GroupByClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::GroupByClause, |p| {
            expect(p, Keyword::Group)?;
            expect(p, Keyword::By)?;
            list(p, ParserApi::expr)
        })
    }
}

/// `HAVING condition`.
#[derive(Debug, Clone, Copy)]
pub struct Having;

impl SyntaxHook for Having {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Having)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::HavingClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::HavingClause, |p| {
            expect(p, Keyword::Having)?;
            p.expr()
        })
    }
}

/// `ORDER BY` keys. It also follows a set operation, where it belongs to the query.
#[derive(Debug, Clone, Copy)]
pub struct OrderBy;

impl SyntaxHook for OrderBy {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Order).then(Keyword::By)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::OrderByClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        order_by(p)
    }
}

/// `ORDER BY key {, key}`: the clause, and the same words in a window's definition.
pub(super) fn order_by(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::OrderByClause, |p| {
        expect(p, Keyword::Order)?;
        expect(p, Keyword::By)?;
        list(p, sort_item)
    })
}

fn sort_item(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::SortItem, |p| {
        p.expr()?;
        eat_any(
            p,
            &[Terminal::Word(word!("ASC")), Terminal::Word(word!("DESC"))],
        )?;
        if p.eat(&Terminal::Word(word!("NULLS")))? {
            expect_any(
                p,
                &[
                    Terminal::Word(word!("FIRST")),
                    Terminal::Word(word!("LAST")),
                ],
            )?;
        }
        Ok(())
    })
}

/// `LIMIT count [OFFSET count]`. It is no SQL:2023 clause: most engines have it, and it stays here
/// until each dialect that has it declares it.
#[derive(Debug, Clone, Copy)]
pub struct Limit;

impl SyntaxHook for Limit {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(word!("LIMIT"))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::LimitClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::LimitClause, |p| {
            p.expect(&Terminal::Word(word!("LIMIT")))?;
            p.expr()?;
            if eat(p, Keyword::Offset)? {
                p.expr()?;
            }
            Ok(())
        })
    }
}
