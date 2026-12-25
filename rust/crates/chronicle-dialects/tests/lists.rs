//! SQL that a dialect rejects as its database does, and SQL it still accepts wrongly (D86), kept as
//! data under `lists/`. The lists shrink and never go stale: an entry of the second that is put right
//! fails here until it moves to the first.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle_authoring::{Dialect, parse};
use chronicle_dialects::{postgres, snowflake, sqlite};

struct Lists {
    dialect: Dialect,
    rejected: &'static str,
    accepted_wrongly: &'static str,
}

fn lists() -> [Lists; 3] {
    [
        Lists {
            dialect: postgres::dialect(),
            rejected: include_str!("lists/postgres_rejected.sql"),
            accepted_wrongly: include_str!("lists/postgres_accepted_wrongly.sql"),
        },
        Lists {
            dialect: snowflake::dialect(),
            rejected: include_str!("lists/snowflake_rejected.sql"),
            accepted_wrongly: include_str!("lists/snowflake_accepted_wrongly.sql"),
        },
        Lists {
            dialect: sqlite::dialect(),
            rejected: include_str!("lists/sqlite_rejected.sql"),
            accepted_wrongly: include_str!("lists/sqlite_accepted_wrongly.sql"),
        },
    ]
}

fn is_statement(line: &str) -> bool {
    !line.is_empty() && !line.starts_with("--")
}

/// The statements of `list` that `dialect` accepts, or those it rejects.
fn that_are(list: &'static str, accepted: bool, dialect: &Dialect) -> Vec<&'static str> {
    let statements: Vec<_> = list.lines().filter(|line| is_statement(line)).collect();
    assert!(!statements.is_empty(), "an empty list for {dialect}");
    statements
        .into_iter()
        .filter(|sql| parse(sql, dialect).errors().is_empty() == accepted)
        .collect()
}

#[test]
fn each_statement_is_still_on_the_right_list() {
    for lists in lists() {
        let Lists {
            dialect,
            rejected,
            accepted_wrongly,
        } = lists;
        let wide = that_are(rejected, true, &dialect);
        assert!(
            wide.is_empty(),
            "{dialect} accepts what its database rejects: {wide:#?}"
        );
        let fixed = that_are(accepted_wrongly, false, &dialect);
        assert!(
            fixed.is_empty(),
            "{dialect} rejects these now: move them to its list of what is rejected: {fixed:#?}"
        );
    }
}

/// The entries of what is not supported yet (D93) excuse nothing that the database rejects.
#[test]
fn no_statement_that_stays_rejected_is_only_not_supported_yet() {
    for lists in lists() {
        let statements = lists.rejected.lines().filter(|line| is_statement(line));
        for sql in statements {
            for error in parse(sql, &lists.dialect).errors() {
                assert!(!error.is_not_supported_yet(), "{}: {sql}", lists.dialect);
            }
        }
    }
}

/// The tickets that put an entry right, and the milestone whose tickets are not written yet.
const TICKETS: [&str; 3] = ["M20-20", "M20-32", "M23"];

/// Whether `comment` begins with a ticket: `-- M20-32: ...`.
fn has_ticket(comment: &str) -> bool {
    let words = comment.strip_prefix("-- ").unwrap_or_default();
    let ticket = words.split_once(':').map(|(ticket, _)| ticket);
    ticket.is_some_and(|ticket| TICKETS.contains(&ticket))
}

/// The comment before the statements of a cause begins with its ticket.
#[test]
fn each_statement_accepted_wrongly_has_a_ticket() {
    assert!(!has_ticket("-- M99: no such milestone"));
    for lists in lists() {
        let mut ticket = false;
        for (number, line) in lists.accepted_wrongly.lines().enumerate() {
            if is_statement(line) {
                assert!(
                    ticket,
                    "{}: no ticket at line {}",
                    lists.dialect,
                    number + 1
                );
            } else if line.is_empty() {
                ticket = false;
            } else {
                ticket |= has_ticket(line);
            }
        }
    }
}
