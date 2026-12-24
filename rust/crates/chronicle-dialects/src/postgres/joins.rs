//! What Postgres's `FROM` holds that `ansi`'s does not, or not so.
//!
//! ```text
//! join  = [ kind ] "JOIN" table ( "ON" expr | "USING" "(" names ")" )
//!       | "NATURAL" [ kind ] "JOIN" table | "CROSS" "JOIN" table
//! kind  = "INNER" | ( "LEFT" | "RIGHT" | "FULL" ) [ "OUTER" ]
//! user  = "USER"
//! ```

use super::parts::begins;
use super::words::words;
use crate::ansi;
use crate::ansi::tables::{JoinCondition, strict_join};
use chronicle_authoring::SyntaxKind;
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};

/// A join, with a condition where its kind needs one and nowhere else.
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
        strict_join(p, JoinCondition::Needed)
    }
}

/// `SELECT 1 FROM user`. `USER` is reserved, and here it is the function of that name: `gram.y` has
/// it among `func_table`, with `CURRENT_DATE` and its like.
///
/// `SCAFFOLD(M20-32): remove when functions are read in a FROM`. Until then this one word is read as
/// the name of a table, because real queries hold it.
#[derive(Debug, Clone, Copy)]
pub struct UserTable;

impl SyntaxHook for UserTable {
    fn first_words(&self) -> FirstWords {
        begins(words!["USER"])
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::Path)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::Path, |p| {
            p.wrap(SyntaxKind::NameRef, ParserApi::bump_name)
        })
    }
}
