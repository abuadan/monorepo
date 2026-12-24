//! `EXPLAIN`, which holds the statement it is about.
//!
//! ```text
//! explain   = "EXPLAIN" [ options | [ "ANALYZE" ] [ "VERBOSE" ] ] explained
//! explained = query | insert | update | delete | merge | "CREATE" [ "TEMPORARY" | "TEMP" ] "TABLE" ...
//! ```
//!
//! No statement among them holds another `EXPLAIN`, so one never nests. The statements are parsed by the
//! hooks this dialect registers for them, and a query counts its own nesting.

use super::parts::{at_phrase, begins, utility_options};
use super::words::{word, words};
use super::{Create, Insert, Merge, Update};
use crate::ansi::Delete;
use crate::ansi::parts::{LPAREN, Parsed, eat_any, expected_any};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};

/// `EXPLAIN`.
#[derive(Debug, Clone, Copy)]
pub struct Explain;

impl SyntaxHook for Explain {
    fn first_words(&self) -> FirstWords {
        begins(words!["EXPLAIN"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("EXPLAIN"))?;
            // `EXPLAIN (SELECT 1)` is about a query in brackets, and `(VALUES)` is an option.
            let option = p.at_nth(1, word!("VALUES"))? && !p.at_nth(2, &LPAREN)?;
            let query = !option && (p.at_query_nth(1)? || p.at_nth(1, &LPAREN)?);
            if p.at(&LPAREN)? && !query {
                utility_options(p)?;
            } else {
                p.eat(word!("ANALYZE"))?;
                p.eat(word!("VERBOSE"))?;
            }
            explained(p)
        })
    }
}

fn explained(p: &mut ParserApi<'_>) -> Parsed {
    if changes_rows(p)? {
        return Ok(());
    }
    if p.at_query()? {
        return p.query();
    }
    if p.at(word!("CREATE"))? {
        return create_table(p);
    }
    Err(expected_any(
        p,
        words![
            "SELECT", "WITH", "VALUES", "TABLE", "INSERT", "UPDATE", "DELETE", "MERGE", "CREATE",
        ],
    ))
}

/// `CREATE TABLE`, and no other `CREATE`. Postgres explains only the form with `AS`; the core's
/// statement reads both.
fn create_table(p: &mut ParserApi<'_>) -> Parsed {
    for table in [
        words!["CREATE", "TABLE"],
        words!["CREATE", "TEMPORARY", "TABLE"],
        words!["CREATE", "TEMP", "TABLE"],
    ] {
        if at_phrase(p, table)? {
            return Create.parse(p);
        }
    }
    p.expect(word!("CREATE"))?;
    eat_any(p, words!["TEMPORARY", "TEMP"])?;
    p.expect(word!("TABLE"))
}

/// Parse the statement that changes rows, if one comes next, and say whether it did.
pub(super) fn changes_rows(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    let statements: [(_, &dyn SyntaxHook); 4] = [
        (word!("INSERT"), &Insert),
        (word!("UPDATE"), &Update),
        (word!("DELETE"), &Delete),
        (word!("MERGE"), &Merge),
    ];
    for (first, statement) in statements {
        if p.at(first)? {
            statement.parse(p)?;
            return Ok(true);
        }
    }
    Ok(false)
}
