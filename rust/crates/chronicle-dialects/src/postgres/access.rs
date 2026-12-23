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
    Called, DOT, at_phrase, begins, behavior, column_names, define, eat_phrase, expect_phrase,
    refer, refer_path, role,
};
use super::routines::signature;
use super::words::{word, words};
use crate::ansi::parts::{COMMA, LPAREN, Parsed, eat_any, expect_any, list};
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

/// The kinds of object a path names by itself, and what an error calls the name.
fn kinds() -> [(&'static [Terminal], Called); 12] {
    [
        (words!["TABLE"], NamePosition::Table.into()),
        (words!["SCHEMA"], NamePosition::Schema.into()),
        (words!["SEQUENCE"], "a sequence name".into()),
        (words!["DATABASE"], "a database name".into()),
        (words!["DOMAIN"], "a domain name".into()),
        (
            words!["FOREIGN", "DATA", "WRAPPER"],
            "a foreign data wrapper name".into(),
        ),
        (words!["FOREIGN", "SERVER"], "a server name".into()),
        (words!["LANGUAGE"], "a language name".into()),
        (words!["PARAMETER"], "a parameter name".into()),
        (words!["TABLESPACE"], "a tablespace name".into()),
        (words!["TYPE"], "a type name".into()),
        (words!["PROCEDURAL", "LANGUAGE"], "a language name".into()),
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
    for (kind, called) in kinds() {
        if eat_kind(p, kind)? {
            return list(p, |p| refer_path(p, called));
        }
    }
    // A path without a kind is a table.
    list(p, |p| p.name_path(NamePosition::Table))
}

/// Consume the words of `kind`, unless they are a table's name: `GRANT SELECT ON schema TO r`. What
/// follows a table's name here is `,`, `.`, `TO` or `FROM`; anything else is the object, or stands
/// where it is missing.
fn eat_kind(p: &mut ParserApi<'_>, kind: &[Terminal]) -> Result<bool, Reported> {
    if !at_phrase(p, kind)? {
        return Ok(false);
    }
    for after in [&COMMA, &DOT, word!("TO"), word!("FROM")] {
        if p.at_nth(kind.len(), after)? {
            return Ok(false);
        }
    }
    expect_phrase(p, kind)?;
    Ok(true)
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
