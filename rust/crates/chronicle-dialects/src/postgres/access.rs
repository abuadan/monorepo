//! Who may do what (D15). Roles are plain names, and nothing is computed from any of this.
//!
//! ```text
//! grant      = "GRANT" granted [ "ON" target ] "TO" grantee { "," grantee }
//!              [ "WITH" ( "GRANT" "OPTION" | role_option { "," role_option } ) ] [ granted_by ]
//! revoke     = "REVOKE" [ ( "GRANT" | "ADMIN" | "INHERIT" | "SET" ) "OPTION" "FOR" ]
//!              granted [ "ON" target ] "FROM" grantee { "," grantee } [ granted_by ] [ behavior ]
//! granted    = "ALL" [ "PRIVILEGES" ] [ "(" names ")" ] | item { "," item }
//! item       = ( privilege | role ) [ "(" names ")" ]
//! target     = "ALL" ( "TABLES" | "SEQUENCES" | "FUNCTIONS" | "PROCEDURES" | "ROUTINES" )
//!              "IN" "SCHEMA" name { "," name }
//!            | ( "FUNCTION" | "PROCEDURE" | "ROUTINE" ) signature { "," signature }
//!            | "LARGE" "OBJECT" number { "," number } | [ kind ] path { "," path }
//! grantee    = [ "GROUP" ] role
//! granted_by = "GRANTED" "BY" role
//! role_option = ( "ADMIN" | "INHERIT" | "SET" ) ( "OPTION" | "TRUE" | "FALSE" )
//! create_policy = "CREATE" "POLICY" name "ON" path [ "AS" ( "PERMISSIVE" | "RESTRICTIVE" ) ]
//!              [ "FOR" ( "ALL" | "SELECT" | "INSERT" | "UPDATE" | "DELETE" ) ]
//!              [ "TO" grantee { "," grantee } ] [ "USING" "(" expr ")" ]
//!              [ "WITH" "CHECK" "(" expr ")" ]
//! ```

use super::parts::{
    at_phrase, begins, behavior, column_names, define, eat_phrase, expect_phrase, refer, role,
};
use super::routines::signature;
use super::words::{word, words};
use crate::ansi::parts::{LPAREN, Parsed, eat_any, expect_any, list};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::spec::{NamePosition, Terminal};

/// `GRANT`: privileges on objects, or roles.
#[derive(Debug, Clone, Copy)]
pub struct Grant;

impl SyntaxHook for Grant {
    fn first_words(&self) -> FirstWords {
        begins(words!["GRANT"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("GRANT"))?;
            granted(p)?;
            p.expect(word!("TO"))?;
            list(p, grantee)?;
            if p.eat(word!("WITH"))? {
                if p.eat(word!("GRANT"))? {
                    p.expect(word!("OPTION"))?;
                } else {
                    list(p, |p| {
                        expect_any(p, words!["ADMIN", "INHERIT", "SET"])?;
                        expect_any(p, words!["OPTION", "TRUE", "FALSE"])
                    })?;
                }
            }
            granted_by(p)
        })
    }
}

/// `REVOKE`: what `GRANT` gave.
#[derive(Debug, Clone, Copy)]
pub struct Revoke;

impl SyntaxHook for Revoke {
    fn first_words(&self) -> FirstWords {
        begins(words!["REVOKE"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("REVOKE"))?;
            for option in [
                words!["GRANT", "OPTION"],
                words!["ADMIN", "OPTION"],
                words!["INHERIT", "OPTION"],
                words!["SET", "OPTION"],
            ] {
                if eat_phrase(p, option)? {
                    p.expect(word!("FOR"))?;
                    break;
                }
            }
            granted(p)?;
            p.expect(word!("FROM"))?;
            list(p, grantee)?;
            granted_by(p)?;
            behavior(p)
        })
    }
}

/// What is granted, and on what: a role is granted on nothing.
fn granted(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("ALL"))? {
        p.eat(word!("PRIVILEGES"))?;
        columns(p)?;
        p.expect(word!("ON"))?;
        return target(p);
    }
    list(p, |p| {
        privilege_or_role(p)?;
        columns(p)
    })?;
    if p.eat(word!("ON"))? {
        return target(p);
    }
    Ok(())
}

fn columns(p: &mut ParserApi<'_>) -> Parsed {
    if p.at(&LPAREN)? {
        column_names(p)?;
    }
    Ok(())
}

fn privilege_or_role(p: &mut ParserApi<'_>) -> Parsed {
    let privileges = words![
        "SELECT",
        "INSERT",
        "UPDATE",
        "DELETE",
        "TRUNCATE",
        "REFERENCES",
        "TRIGGER",
        "MAINTAIN",
        "CREATE",
        "CONNECT",
        "TEMPORARY",
        "TEMP",
        "EXECUTE",
        "USAGE",
        "SET",
    ];
    if eat_any(p, privileges)? || eat_phrase(p, words!["ALTER", "SYSTEM"])? {
        return Ok(());
    }
    refer(p, "a privilege or a role name")
}

/// The other kinds of object a path can name; an error calls each of them a table. `TABLE` is what
/// a path without one names.
fn kinds() -> [&'static [Terminal]; 11] {
    [
        words!["TABLE"],
        words!["SEQUENCE"],
        words!["DATABASE"],
        words!["DOMAIN"],
        words!["FOREIGN", "DATA", "WRAPPER"],
        words!["FOREIGN", "SERVER"],
        words!["LANGUAGE"],
        words!["PARAMETER"],
        words!["TABLESPACE"],
        words!["TYPE"],
        words!["PROCEDURAL", "LANGUAGE"],
    ]
}

fn target(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("ALL"))? {
        expect_any(
            p,
            words!["TABLES", "SEQUENCES", "FUNCTIONS", "PROCEDURES", "ROUTINES"],
        )?;
        expect_phrase(p, words!["IN", "SCHEMA"])?;
        return list(p, |p| p.name(NamePosition::Schema));
    }
    if eat_phrase(p, words!["LARGE", "OBJECT"])? {
        return list(p, ParserApi::expect_number);
    }
    for routine in [words!["FUNCTION"], words!["PROCEDURE"], words!["ROUTINE"]] {
        if eat_kind(p, routine)? {
            return list(p, signature);
        }
    }
    if eat_kind(p, words!["SCHEMA"])? {
        return list(p, |p| p.name_path(NamePosition::Schema));
    }
    for kind in kinds() {
        if eat_kind(p, kind)? {
            break;
        }
    }
    list(p, |p| p.name_path(NamePosition::Table))
}

/// Consume the words of `kind` if a name follows them. `GRANT SELECT ON schema TO r` is about a
/// table named `schema`: the `TO` after it is not a name here.
fn eat_kind(p: &mut ParserApi<'_>, kind: &[Terminal]) -> Result<bool, Reported> {
    if at_phrase(p, kind)? && p.at_name_nth(kind.len())? && !p.at_nth(kind.len(), word!("TO"))? {
        expect_phrase(p, kind)?;
        return Ok(true);
    }
    Ok(false)
}

fn grantee(p: &mut ParserApi<'_>) -> Parsed {
    p.eat(word!("GROUP"))?;
    role(p)
}

fn granted_by(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("GRANTED"))? {
        p.expect(word!("BY"))?;
        role(p)?;
    }
    Ok(())
}

/// `CREATE POLICY`: which rows of a table a role sees.
#[derive(Debug, Clone, Copy)]
pub struct CreatePolicy;

impl SyntaxHook for CreatePolicy {
    fn first_words(&self) -> FirstWords {
        begins(words!["CREATE", "POLICY"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            expect_phrase(p, words!["CREATE", "POLICY"])?;
            define(p, "a policy name")?;
            p.expect(word!("ON"))?;
            p.name_path(NamePosition::Table)?;
            if p.eat(word!("AS"))? {
                expect_any(p, words!["PERMISSIVE", "RESTRICTIVE"])?;
            }
            if p.eat(word!("FOR"))? {
                expect_any(p, words!["ALL", "SELECT", "INSERT", "UPDATE", "DELETE"])?;
            }
            if p.eat(word!("TO"))? {
                list(p, grantee)?;
            }
            if p.eat(word!("USING"))? {
                p.brackets(ParserApi::expr)?;
            }
            if p.eat(word!("WITH"))? {
                p.expect(word!("CHECK"))?;
                p.brackets(ParserApi::expr)?;
            }
            Ok(())
        })
    }
}
