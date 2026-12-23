//! Triggers.
//!
//! ```text
//! create_trigger = "CREATE" [ "OR" "REPLACE" ]
//!                  ( "TRIGGER" name ( "BEFORE" | "AFTER" | "INSTEAD" "OF" ) events
//!                  | "CONSTRAINT" "TRIGGER" name "AFTER" events [ "FROM" path ] [ [ "NOT" ] "DEFERRABLE" ]
//!                    [ "INITIALLY" ( "IMMEDIATE" | "DEFERRED" ) ] )
//!                  [ "REFERENCING" transition { transition } ]
//!                  [ "FOR" [ "EACH" ] ( "ROW" | "STATEMENT" ) ] [ "WHEN" "(" expr ")" ]
//!                  "EXECUTE" ( "FUNCTION" | "PROCEDURE" ) path "(" [ argument { "," argument } ] ")"
//! events         = event { "OR" event } "ON" path
//! event          = "INSERT" | "UPDATE" [ "OF" name { "," name } ] | "DELETE" | "TRUNCATE"
//! transition     = ( "OLD" | "NEW" ) "TABLE" [ "AS" ] name
//! argument       = literal | name
//! drop_trigger   = "DROP" "TRIGGER" [ "IF" "EXISTS" ] name "ON" path [ behavior ]
//! ```

use super::parts::{
    at_any, begins, behavior, bracketed_list, define, eat_phrase, expect_clause, expect_phrase,
    if_exists, refer,
};
use super::words::{word, words};
use crate::ansi::parts::{Parsed, expect_any, list};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::spec::{NamePosition, Terminal};

/// `CREATE [OR REPLACE] [CONSTRAINT] TRIGGER`.
#[derive(Debug, Clone, Copy)]
pub struct CreateTrigger;

impl SyntaxHook for CreateTrigger {
    fn first_words(&self) -> FirstWords {
        begins(words!["CREATE", "TRIGGER"])
            .or(begins(words!["CREATE", "CONSTRAINT", "TRIGGER"]))
            .or(begins(words!["CREATE", "OR", "REPLACE", "TRIGGER"]))
            .or(begins(words![
                "CREATE",
                "OR",
                "REPLACE",
                "CONSTRAINT",
                "TRIGGER"
            ]))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("CREATE"))?;
            eat_phrase(p, words!["OR", "REPLACE"])?;
            let constraint = p.eat(word!("CONSTRAINT"))?;
            p.expect(word!("TRIGGER"))?;
            define(p, "a trigger name")?;
            if constraint {
                p.expect(word!("AFTER"))?;
            } else {
                expect_clause(
                    p,
                    &[
                        (word!("BEFORE"), |_| Ok(())),
                        (word!("AFTER"), |_| Ok(())),
                        (word!("INSTEAD"), |p| p.expect(word!("OF"))),
                    ],
                )?;
            }
            event(p)?;
            while p.eat(word!("OR"))? {
                event(p)?;
            }
            p.expect(word!("ON"))?;
            p.name_path(NamePosition::Table)?;
            if constraint {
                constraint_timing(p)?;
            }
            if p.eat(word!("REFERENCING"))? {
                transition(p)?;
                while at_any(p, words!["OLD", "NEW"])? {
                    transition(p)?;
                }
            }
            if p.eat(word!("FOR"))? {
                p.eat(word!("EACH"))?;
                expect_any(p, words!["ROW", "STATEMENT"])?;
            }
            if p.eat(word!("WHEN"))? {
                p.brackets(ParserApi::expr)?;
            }
            p.expect(word!("EXECUTE"))?;
            expect_any(p, words!["FUNCTION", "PROCEDURE"])?;
            p.name_path(NamePosition::Function)?;
            bracketed_list(p, argument)
        })
    }
}

fn event(p: &mut ParserApi<'_>) -> Parsed {
    expect_clause(
        p,
        &[
            (word!("INSERT"), |_| Ok(())),
            (word!("UPDATE"), |p| {
                if p.eat(word!("OF"))? {
                    list(p, |p| p.name(NamePosition::Column))?;
                }
                Ok(())
            }),
            (word!("DELETE"), |_| Ok(())),
            (word!("TRUNCATE"), |_| Ok(())),
        ],
    )
}

/// What only a constraint trigger has: the other table, and when it is checked.
fn constraint_timing(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("FROM"))? {
        p.name_path(NamePosition::Table)?;
    }
    if p.eat(word!("NOT"))? {
        p.expect(word!("DEFERRABLE"))?;
    } else {
        p.eat(word!("DEFERRABLE"))?;
    }
    if p.eat(word!("INITIALLY"))? {
        expect_any(p, words!["IMMEDIATE", "DEFERRED"])?;
    }
    Ok(())
}

fn transition(p: &mut ParserApi<'_>) -> Parsed {
    expect_any(p, words!["OLD", "NEW"])?;
    p.expect(word!("TABLE"))?;
    p.eat(word!("AS"))?;
    p.define_name(NamePosition::Table)
}

/// An argument the trigger passes to its function: a string, however it is written.
fn argument(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(&Terminal::Literal)? {
        return Ok(());
    }
    refer(p, "a literal or a name")
}

/// `DROP TRIGGER`.
#[derive(Debug, Clone, Copy)]
pub struct DropTrigger;

impl SyntaxHook for DropTrigger {
    fn first_words(&self) -> FirstWords {
        begins(words!["DROP", "TRIGGER"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            expect_phrase(p, words!["DROP", "TRIGGER"])?;
            if_exists(p)?;
            refer(p, "a trigger name")?;
            p.expect(word!("ON"))?;
            p.name_path(NamePosition::Table)?;
            behavior(p)
        })
    }
}
