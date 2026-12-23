//! The other objects a schema holds, and what is said about one.
//!
//! ```text
//! create_schema    = "CREATE" "SCHEMA" [ "IF" "NOT" "EXISTS" ]
//!                    ( name [ "AUTHORIZATION" role ] | "AUTHORIZATION" role )
//! create_extension = "CREATE" "EXTENSION" [ "IF" "NOT" "EXISTS" ] name [ "WITH" ]
//!                    { "SCHEMA" name | "VERSION" ( string | name ) | "CASCADE" }
//! create_materialized_view = "CREATE" "MATERIALIZED" "VIEW" [ "IF" "NOT" "EXISTS" ] path
//!                    [ "(" names ")" ] [ "USING" name ] [ "WITH" parameters ]
//!                    [ "TABLESPACE" name ] "AS" query [ "WITH" [ "NO" ] "DATA" ]
//! create_type      = "CREATE" "TYPE" path [ parameters | "AS" type_form ]
//! type_form        = "(" [ field { "," field } ] ")" | "ENUM" "(" [ string { "," string } ] ")"
//!                  | "RANGE" parameters
//! field            = attribute [ "COLLATE" path ]
//! create_domain    = "CREATE" "DOMAIN" path [ "AS" ] data_type [ "COLLATE" path ]
//!                    { [ "CONSTRAINT" name ] constraint }
//! constraint       = "CHECK" "(" expr ")" | "NOT" "NULL" | "NULL" | "DEFAULT" expr
//! comment_on       = "COMMENT" "ON" object "IS" ( string | "NULL" )
//! object           = ( "FUNCTION" | "PROCEDURE" | "ROUTINE" ) signature
//!                  | "AGGREGATE" ( path "(" "*" ")" | signature )
//!                  | ( "TRIGGER" | "POLICY" | "RULE" ) name "ON" path
//!                  | "CONSTRAINT" name "ON" [ "DOMAIN" ] path
//!                  | kind path
//! ```

use super::parts::{
    Clause, STAR, at_any, attribute, begins, bracketed_list, clause_of, collation, define,
    define_path, eat_phrase, expect_clause, expect_phrase, if_not_exists, parameters, refer, role,
    string, tablespace, with_parameters,
};
use super::routines::signature;
use super::words::{word, words};
use crate::ansi::parts::{LPAREN, Parsed, expected_any, list};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{Expectation, SyntaxKind};

/// `CREATE SCHEMA`, without the statements Postgres lets follow in it.
#[derive(Debug, Clone, Copy)]
pub struct CreateSchema;

impl SyntaxHook for CreateSchema {
    fn first_words(&self) -> FirstWords {
        begins(words!["CREATE", "SCHEMA"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            expect_phrase(p, words!["CREATE", "SCHEMA"])?;
            if_not_exists(p)?;
            if !p.at(word!("AUTHORIZATION"))? {
                p.define_name(NamePosition::Schema)?;
            }
            if p.eat(word!("AUTHORIZATION"))? {
                role(p)?;
            }
            Ok(())
        })
    }
}

/// `CREATE EXTENSION`.
#[derive(Debug, Clone, Copy)]
pub struct CreateExtension;

impl SyntaxHook for CreateExtension {
    fn first_words(&self) -> FirstWords {
        begins(words!["CREATE", "EXTENSION"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            expect_phrase(p, words!["CREATE", "EXTENSION"])?;
            if_not_exists(p)?;
            define(p, "an extension name")?;
            p.eat(word!("WITH"))?;
            let options: [Clause; 3] = [
                (word!("SCHEMA"), |p| p.name(NamePosition::Schema)),
                (word!("VERSION"), |p| {
                    if p.eat(&Terminal::Literal)? {
                        return Ok(());
                    }
                    refer(p, "a version")
                }),
                (word!("CASCADE"), |_| Ok(())),
            ];
            while clause_of(p, &options)? {}
            Ok(())
        })
    }
}

/// `CREATE MATERIALIZED VIEW`.
#[derive(Debug, Clone, Copy)]
pub struct CreateMaterializedView;

impl SyntaxHook for CreateMaterializedView {
    fn first_words(&self) -> FirstWords {
        begins(words!["CREATE", "MATERIALIZED", "VIEW"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            expect_phrase(p, words!["CREATE", "MATERIALIZED", "VIEW"])?;
            if_not_exists(p)?;
            p.define_path(NamePosition::Table)?;
            if p.at(&LPAREN)? {
                p.brackets(|p| list(p, |p| p.define_name(NamePosition::Column)))?;
            }
            if p.eat(word!("USING"))? {
                refer(p, "a table method")?;
            }
            with_parameters(p)?;
            tablespace(p)?;
            p.expect(word!("AS"))?;
            p.query()?;
            if p.eat(word!("WITH"))? {
                p.eat(word!("NO"))?;
                p.expect(word!("DATA"))?;
            }
            Ok(())
        })
    }
}

/// `CREATE TYPE`: composite, enumerated, range or base, or a name to fill in later.
#[derive(Debug, Clone, Copy)]
pub struct CreateType;

impl SyntaxHook for CreateType {
    fn first_words(&self) -> FirstWords {
        begins(words!["CREATE", "TYPE"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            expect_phrase(p, words!["CREATE", "TYPE"])?;
            define_path(p, "a type name")?;
            if p.at(&LPAREN)? {
                return parameters(p);
            }
            if p.eat(word!("AS"))? {
                return type_form(p);
            }
            Ok(())
        })
    }
}

fn type_form(p: &mut ParserApi<'_>) -> Parsed {
    if p.at(&LPAREN)? {
        return bracketed_list(p, |p| {
            attribute(p)?;
            collation(p)
        });
    }
    if p.eat(word!("ENUM"))? {
        return bracketed_list(p, string);
    }
    if p.eat(word!("RANGE"))? {
        return parameters(p);
    }
    let forms = [LPAREN, word!("ENUM").clone(), word!("RANGE").clone()];
    Err(expected_any(p, &forms))
}

/// `CREATE DOMAIN`: a type with constraints.
#[derive(Debug, Clone, Copy)]
pub struct CreateDomain;

impl SyntaxHook for CreateDomain {
    fn first_words(&self) -> FirstWords {
        begins(words!["CREATE", "DOMAIN"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            expect_phrase(p, words!["CREATE", "DOMAIN"])?;
            define_path(p, "a domain name")?;
            p.eat(word!("AS"))?;
            p.data_type()?;
            collation(p)?;
            while at_any(p, words!["CONSTRAINT", "CHECK", "NOT", "NULL", "DEFAULT"])? {
                p.wrap(SyntaxKind::Constraint, constraint)?;
            }
            Ok(())
        })
    }
}

fn constraint(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("CONSTRAINT"))? {
        define(p, "a constraint name")?;
    }
    expect_clause(
        p,
        &[
            (word!("CHECK"), |p| p.brackets(ParserApi::expr)),
            (word!("NOT"), |p| p.expect(word!("NULL"))),
            (word!("NULL"), |_| Ok(())),
            (word!("DEFAULT"), |p| p.expr()),
        ],
    )
}

/// `COMMENT ON`: the description of an object (D17).
#[derive(Debug, Clone, Copy)]
pub struct CommentOn;

impl SyntaxHook for CommentOn {
    fn first_words(&self) -> FirstWords {
        begins(words!["COMMENT", "ON"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            expect_phrase(p, words!["COMMENT", "ON"])?;
            described(p)?;
            p.expect(word!("IS"))?;
            if p.eat(word!("NULL"))? {
                return Ok(());
            }
            string(p)
        })
    }
}

/// The kinds of object a path names by itself, and what an error calls the name. A kind that has no
/// [`NamePosition`] of its own is called a table.
fn kinds() -> [(&'static [Terminal], NamePosition); 22] {
    [
        (words!["TABLE"], NamePosition::Table),
        (words!["COLUMN"], NamePosition::Column),
        (words!["INDEX"], NamePosition::Table),
        (words!["SEQUENCE"], NamePosition::Table),
        (words!["VIEW"], NamePosition::Table),
        (words!["MATERIALIZED", "VIEW"], NamePosition::Table),
        (words!["FOREIGN", "TABLE"], NamePosition::Table),
        (words!["FOREIGN", "DATA", "WRAPPER"], NamePosition::Table),
        (words!["SERVER"], NamePosition::Table),
        (words!["SCHEMA"], NamePosition::Schema),
        (words!["EXTENSION"], NamePosition::Table),
        (words!["TYPE"], NamePosition::Table),
        (words!["DOMAIN"], NamePosition::Table),
        (words!["DATABASE"], NamePosition::Table),
        (words!["ROLE"], NamePosition::Table),
        (words!["TABLESPACE"], NamePosition::Table),
        (words!["LANGUAGE"], NamePosition::Table),
        (words!["PROCEDURAL", "LANGUAGE"], NamePosition::Table),
        (words!["COLLATION"], NamePosition::Table),
        (words!["CONVERSION"], NamePosition::Table),
        (words!["STATISTICS"], NamePosition::Table),
        (words!["EVENT", "TRIGGER"], NamePosition::Table),
    ]
}

/// The object a comment is about.
fn described(p: &mut ParserApi<'_>) -> Parsed {
    let own: [Clause; 8] = [
        (word!("FUNCTION"), signature),
        (word!("PROCEDURE"), signature),
        (word!("ROUTINE"), signature),
        (word!("AGGREGATE"), aggregate),
        (word!("TRIGGER"), on_a_table),
        (word!("POLICY"), on_a_table),
        (word!("RULE"), on_a_table),
        (word!("CONSTRAINT"), |p| {
            refer(p, "a constraint name")?;
            p.expect(word!("ON"))?;
            // A table can be named `domain`.
            if p.at_name_nth(1)? && !p.at_nth(1, word!("IS"))? {
                p.eat(word!("DOMAIN"))?;
            }
            p.name_path(NamePosition::Table)
        }),
    ];
    if clause_of(p, &own)? {
        return Ok(());
    }
    for (kind, position) in kinds() {
        if eat_phrase(p, kind)? {
            return p.name_path(position);
        }
    }
    Err(p.expected(Expectation::Named("a kind of object".into())))
}

fn on_a_table(p: &mut ParserApi<'_>) -> Parsed {
    refer(p, "the name of what is on a table")?;
    p.expect(word!("ON"))?;
    p.name_path(NamePosition::Table)
}

/// An aggregate, whose parameters can be `*`.
fn aggregate(p: &mut ParserApi<'_>) -> Parsed {
    if p.at_path_then(&[LPAREN, STAR])? {
        p.name_path(NamePosition::Function)?;
        return p.brackets(|p| p.expect(&STAR));
    }
    signature(p)
}
