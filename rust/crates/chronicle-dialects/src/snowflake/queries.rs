//! The parts of a query Snowflake reads its own way. The page of each is under
//! docs.snowflake.com/en/sql-reference/constructs.
//!
//! ```text
//! query  = as `ansi`'s, with no hint before the query of a "WITH"
//! join   = [ kind ] "JOIN" table [ "ON" expr | "USING" "(" names ")" ]
//!        | "NATURAL" [ kind ] "JOIN" table | "CROSS" "JOIN" table
//! kind   = "INNER" | ( "LEFT" | "RIGHT" | "FULL" ) [ "OUTER" ]
//! limit  = "LIMIT" constant [ "OFFSET" constant ]
//! constant = digits | "NULL" | "''" | "$$$$"
//! fetch  = [ "OFFSET" count [ "ROW" | "ROWS" ] ]
//!          "FETCH" [ "FIRST" | "NEXT" ] count [ "ROW" | "ROWS" ] [ "ONLY" ]
//! count  = digits | "NULL"
//! ```

use super::words::word;
use crate::ansi;
use crate::ansi::clauses::{FIRST_OR_NEXT, ROW_OR_ROWS};
use crate::ansi::parts::{Parsed, at, eat, eat_any, expect};
use crate::ansi::query::query;
use crate::ansi::tables::{JoinCondition, strict_join};
use chronicle_authoring::hook::{FirstWords, LiteralForm, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::operator_form::Word;
use chronicle_authoring::spec::Terminal;
use chronicle_authoring::{Expectation, Keyword, SyntaxKind};

/// A whole query. The page of `WITH` has no `MATERIALIZED`.
#[derive(Debug, Clone, Copy)]
pub struct Query;

impl SyntaxHook for Query {
    fn first_words(&self) -> FirstWords {
        ansi::Query.first_words()
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::Query)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        query(p, |_| Ok(()))
    }
}

/// A join. Its condition is optional, and `CROSS` and `NATURAL` have none.
#[derive(Debug, Clone, Copy)]
pub struct Join;

impl SyntaxHook for Join {
    fn first_words(&self) -> FirstWords {
        ansi::Join.first_words()
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::JoinClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        strict_join(p, JoinCondition::Optional)
    }
}

/// `LIMIT 1 [OFFSET 2]`: each is a constant. An empty string means what `NULL` does; one that is not
/// empty is read too.
#[derive(Debug, Clone, Copy)]
pub struct Limit;

const LIMIT: Terminal = word("LIMIT");

impl SyntaxHook for Limit {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::from_static("LIMIT"))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::LimitClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::LimitClause, |p| {
            p.expect(&LIMIT)?;
            constant(p)?;
            if eat(p, Keyword::Offset)? {
                constant(p)?;
            }
            // `FETCH` states the number of rows too, and a query states it once.
            if at(p, Keyword::Fetch)? || at(p, Keyword::Offset)? {
                return Err(p.expected(Expectation::Named("the end of the query".into())));
            }
            Ok(())
        })
    }
}

fn constant(p: &mut ParserApi<'_>) -> Parsed {
    if p.at_literal(LiteralForm::PlainString)? {
        return p.expect(&Terminal::Literal);
    }
    count(p)
}

/// `[OFFSET 2 [ROWS]] FETCH [FIRST] 5 [ROWS] [ONLY]` (limit). The number is a non-negative integer
/// constant and must be there, and there is neither `PERCENT` nor `WITH TIES`. `''` and `$$$$`, which
/// mean what `NULL` does, are not supported yet.
#[derive(Debug, Clone, Copy)]
pub struct Fetch;

impl SyntaxHook for Fetch {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Offset).or(FirstWords::word(Keyword::Fetch))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::FetchClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::FetchClause, |p| {
            if eat(p, Keyword::Offset)? {
                count(p)?;
                eat_any(p, &ROW_OR_ROWS)?;
            }
            expect(p, Keyword::Fetch)?;
            eat_any(p, &FIRST_OR_NEXT)?;
            count(p)?;
            eat_any(p, &ROW_OR_ROWS)?;
            eat(p, Keyword::Only)?;
            Ok(())
        })
    }
}

fn count(p: &mut ParserApi<'_>) -> Parsed {
    if at(p, Keyword::Null)? {
        return p.wrap(SyntaxKind::NullLiteral, |p| expect(p, Keyword::Null));
    }
    if !p.at_literal(LiteralForm::Integer)? {
        return Err(p.expected(Expectation::Named("a whole number".into())));
    }
    p.expect_number()
}
