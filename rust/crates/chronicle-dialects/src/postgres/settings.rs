//! `SET` and `SHOW`.
//!
//! ```text
//! set        = "SET" ( "TRANSACTION" ( transaction_modes | "SNAPSHOT" string )
//!            | "SESSION" "CHARACTERISTICS" "AS" "TRANSACTION" transaction_modes
//!            | "CONSTRAINTS" ( "ALL" | path { "," path } ) ( "DEFERRED" | "IMMEDIATE" )
//!            | [ "SESSION" | "LOCAL" ] setting )
//! setting    = "TIME" "ZONE" ( "LOCAL" | "DEFAULT" | interval | value )
//!            | "SESSION" "AUTHORIZATION" ( "DEFAULT" | string | role )
//!            | "ROLE" ( string | role ) | "SCHEMA" string | "NAMES" [ string | "DEFAULT" ]
//!            | path ( "TO" | "=" ) ( "DEFAULT" | "NULL" | value { "," value } )
//! show       = "SHOW" ( "ALL" | "TIME" "ZONE" | "SESSION" "AUTHORIZATION"
//!            | "TRANSACTION" "ISOLATION" "LEVEL" | path )
//! ```

use super::parts::{
    EQ, at_phrase, begins, eat_phrase, eat_string, expect_phrase, refer, refer_path, string, value,
};
use super::transactions::transaction_modes;
use super::words::{word, words};
use crate::ansi::parts::{Parsed, eat_any, expect_any, list};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::spec::NamePosition;

/// `SET`: a setting, the session's role, or how a transaction runs. The `SET` of an `UPDATE` is a
/// clause of that statement.
#[derive(Debug, Clone, Copy)]
pub struct Set;

impl SyntaxHook for Set {
    fn first_words(&self) -> FirstWords {
        begins(words!["SET"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("SET"))?;
            if assigns(p)? {
                return setting(p);
            }
            if p.eat(word!("TRANSACTION"))? {
                if p.eat(word!("SNAPSHOT"))? {
                    return string(p);
                }
                return transaction_modes(p);
            }
            if eat_phrase(p, words!["SESSION", "CHARACTERISTICS"])? {
                expect_phrase(p, words!["AS", "TRANSACTION"])?;
                return transaction_modes(p);
            }
            if p.eat(word!("CONSTRAINTS"))? {
                if !p.eat(word!("ALL"))? {
                    list(p, |p| refer_path(p, NamePosition::Constraint))?;
                }
                return expect_any(p, words!["DEFERRED", "IMMEDIATE"]);
            }
            if !at_phrase(p, words!["SESSION", "AUTHORIZATION"])? {
                eat_any(p, words!["SESSION", "LOCAL"])?;
            }
            setting(p)
        })
    }
}

/// Whether a setting's name and then its value come next, so that a word such as `ROLE` is that
/// name.
fn assigns(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    let name = NamePosition::Setting;
    Ok(p.at_path_then(name, &[EQ])? || p.at_path_then(name, words!["TO"])?)
}

/// A setting and its value, after `SET`: also in the options of a function.
pub(super) fn setting(p: &mut ParserApi<'_>) -> Parsed {
    if !assigns(p)? {
        if eat_phrase(p, words!["TIME", "ZONE"])? {
            return time_zone(p);
        }
        if eat_phrase(p, words!["SESSION", "AUTHORIZATION"])? {
            return default_or_role(p);
        }
        if p.eat(word!("ROLE"))? {
            return string_or_role(p);
        }
        if p.eat(word!("SCHEMA"))? {
            return string(p);
        }
        if p.eat(word!("NAMES"))? {
            let _encoding = eat_string(p)? || p.eat(word!("DEFAULT"))?;
            return Ok(());
        }
    }
    refer_path(p, NamePosition::Setting)?;
    expect_any(p, &[word!("TO").clone(), EQ])?;
    if eat_any(p, words!["DEFAULT", "NULL"])? {
        return Ok(());
    }
    list(p, value)
}

fn time_zone(p: &mut ParserApi<'_>) -> Parsed {
    if eat_any(p, words!["LOCAL", "DEFAULT"])? {
        return Ok(());
    }
    if p.at(word!("INTERVAL"))? {
        return p.expr();
    }
    value(p)
}

fn default_or_role(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("DEFAULT"))? {
        return Ok(());
    }
    string_or_role(p)
}

fn string_or_role(p: &mut ParserApi<'_>) -> Parsed {
    if eat_string(p)? {
        return Ok(());
    }
    refer(p, "a role name")
}

/// `SHOW`.
#[derive(Debug, Clone, Copy)]
pub struct Show;

impl SyntaxHook for Show {
    fn first_words(&self) -> FirstWords {
        begins(words!["SHOW"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("SHOW"))?;
            for form in [
                words!["ALL"],
                words!["TIME", "ZONE"],
                words!["SESSION", "AUTHORIZATION"],
                words!["TRANSACTION", "ISOLATION", "LEVEL"],
            ] {
                if eat_phrase(p, form)? {
                    return Ok(());
                }
            }
            refer_path(p, NamePosition::Setting)
        })
    }
}
