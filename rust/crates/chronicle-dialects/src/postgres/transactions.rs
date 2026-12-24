//! Transaction control.
//!
//! ```text
//! begin     = "BEGIN" [ "WORK" | "TRANSACTION" ] [ transaction_modes ]
//! commit    = "COMMIT" ( "PREPARED" string | [ "WORK" | "TRANSACTION" ] [ chain ] )
//! rollback  = "ROLLBACK" ( "PREPARED" string
//!           | [ "WORK" | "TRANSACTION" ] ( "TO" [ "SAVEPOINT" ] name | [ chain ] ) )
//! savepoint = "SAVEPOINT" name
//! chain     = "AND" [ "NO" ] "CHAIN"
//! transaction_modes = mode { [ "," ] mode }
//! mode      = "ISOLATION" "LEVEL" ( "SERIALIZABLE" | "REPEATABLE" "READ"
//!                                 | "READ" ( "COMMITTED" | "UNCOMMITTED" ) )
//!           | "READ" ( "WRITE" | "ONLY" ) | [ "NOT" ] "DEFERRABLE"
//! ```

use super::parts::{Clause, at_any, begins, clause_of, define, expect_clause, refer};
use super::words::{word, words};
use crate::ansi::parts::{COMMA, Parsed, eat_any, expect_any, string};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};

/// `BEGIN`.
#[derive(Debug, Clone, Copy)]
pub struct Begin;

impl SyntaxHook for Begin {
    fn first_words(&self) -> FirstWords {
        begins(words!["BEGIN"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("BEGIN"))?;
            block(p)?;
            if at_any(p, words!["ISOLATION", "READ", "NOT", "DEFERRABLE"])? {
                transaction_modes(p)?;
            }
            Ok(())
        })
    }
}

/// `COMMIT`.
#[derive(Debug, Clone, Copy)]
pub struct Commit;

impl SyntaxHook for Commit {
    fn first_words(&self) -> FirstWords {
        begins(words!["COMMIT"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("COMMIT"))?;
            if p.eat(word!("PREPARED"))? {
                return string(p);
            }
            block(p)?;
            chain(p)
        })
    }
}

/// `ROLLBACK`, of the transaction or to a savepoint.
#[derive(Debug, Clone, Copy)]
pub struct Rollback;

impl SyntaxHook for Rollback {
    fn first_words(&self) -> FirstWords {
        begins(words!["ROLLBACK"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("ROLLBACK"))?;
            if p.eat(word!("PREPARED"))? {
                return string(p);
            }
            block(p)?;
            if p.eat(word!("TO"))? {
                p.eat(word!("SAVEPOINT"))?;
                return refer(p, "a savepoint name");
            }
            chain(p)
        })
    }
}

/// `SAVEPOINT`.
#[derive(Debug, Clone, Copy)]
pub struct Savepoint;

impl SyntaxHook for Savepoint {
    fn first_words(&self) -> FirstWords {
        begins(words!["SAVEPOINT"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("SAVEPOINT"))?;
            define(p, "a savepoint name")
        })
    }
}

/// `[WORK | TRANSACTION]`, which says nothing.
fn block(p: &mut ParserApi<'_>) -> Parsed {
    eat_any(p, words!["WORK", "TRANSACTION"])?;
    Ok(())
}

fn chain(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("AND"))? {
        p.eat(word!("NO"))?;
        p.expect(word!("CHAIN"))?;
    }
    Ok(())
}

/// One mode or more, with or without commas between them.
pub(super) fn transaction_modes(p: &mut ParserApi<'_>) -> Parsed {
    let modes: [Clause; 4] = [
        (word!("ISOLATION"), |p| {
            p.expect(word!("LEVEL"))?;
            expect_clause(
                p,
                &[
                    (word!("SERIALIZABLE"), |_| Ok(())),
                    (word!("REPEATABLE"), |p| p.expect(word!("READ"))),
                    (word!("READ"), |p| {
                        expect_any(p, words!["COMMITTED", "UNCOMMITTED"])
                    }),
                ],
            )
        }),
        (word!("READ"), |p| expect_any(p, words!["WRITE", "ONLY"])),
        (word!("NOT"), |p| p.expect(word!("DEFERRABLE"))),
        (word!("DEFERRABLE"), |_| Ok(())),
    ];
    expect_clause(p, &modes)?;
    loop {
        if p.eat(&COMMA)? {
            expect_clause(p, &modes)?;
        } else if !clause_of(p, &modes)? {
            return Ok(());
        }
    }
}
