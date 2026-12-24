//! `CREATE TABLE`, `CREATE VIEW` and `ALTER TABLE`. A column and a constraint are `ansi`'s, but that a
//! column needs a type.
//!
//! ```text
//! create      = "CREATE" [ temporary ] "TABLE" [ "IF" "NOT" "EXISTS" ] path
//!               ( "(" element { "," element } ")" | [ "(" name { "," name } ")" ] "AS" query )
//!             | "CREATE" [ "OR" "REPLACE" ] [ temporary ] "VIEW" path
//!               [ "(" name { "," name } ")" ] "AS" query
//! temporary   = "TEMPORARY" | "TEMP"
//! element     = table_constraint | column
//! column      = name data_type { column_constraint }
//! alter_table = "ALTER" "TABLE" [ "IF" "EXISTS" ] path
//!               ( "RENAME" ( "TO" name | [ "COLUMN" ] name "TO" name ) | action { "," action } )
//! action      = "ADD" ( "COLUMN" column | element )
//!             | "DROP" [ "COLUMN" ] [ "IF" "EXISTS" ] name [ "CASCADE" | "RESTRICT" ]
//!             | "ALTER" [ "COLUMN" ] name [ "SET" "DATA" ] "TYPE" data_type
//! ```

use super::parts::{begins, eat_phrase, expect_phrase, if_exists, if_not_exists};
use super::words::{word, words};
use crate::ansi::parts::{COMMA, LPAREN, Parsed, RPAREN, eat_any, expect_any, expected_any, list};
use crate::ansi::schema_statements::{
    Definitions, bare_column, column_definition, drop_column, referenced_table, rename_action,
    retype_column, table_element,
};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::spec::NamePosition;
use chronicle_authoring::{Expectation, SyntaxKind};

const DEFINITIONS: Definitions = Definitions {
    column_type: |p| p.data_type(),
    default_value,
    referenced_table,
    key_column: |p| p.name(NamePosition::Column),
};

/// The value of a `DEFAULT`. `gram.y` has a `b_expr` here, an expression without `NOT`, `AND`, `IN`
/// and their like, so that a `NOT NULL` after it is the column's. This reads any expression, but
/// none that begins with `NOT`: `DEFAULT NOT NULL` has no value.
pub(super) fn default_value(p: &mut ParserApi<'_>) -> Parsed {
    if p.at(word!("NOT"))? {
        return Err(p.expected(Expectation::Expression));
    }
    p.expr()
}

/// `CREATE TABLE` and `CREATE VIEW`.
#[derive(Debug, Clone, Copy)]
pub struct Create;

impl SyntaxHook for Create {
    fn first_words(&self) -> FirstWords {
        begins(words!["CREATE", "TABLE"])
            .or(begins(words!["CREATE", "VIEW"]))
            .or(begins(words!["CREATE", "OR"]))
            .or(begins(words!["CREATE", "TEMPORARY"]))
            .or(begins(words!["CREATE", "TEMP"]))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::CreateStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::CreateStatement, |p| {
            p.expect(word!("CREATE"))?;
            let replace = p.eat(word!("OR"))?;
            if replace {
                p.expect(word!("REPLACE"))?;
            }
            eat_any(p, words!["TEMPORARY", "TEMP"])?;
            if replace || p.at(word!("VIEW"))? {
                p.expect(word!("VIEW"))?;
                p.define_path(NamePosition::Table)?;
                return bare_columns_and_query(p);
            }
            expect_any(p, words!["TABLE", "VIEW"])?;
            if_not_exists(p)?;
            p.define_path(NamePosition::Table)?;
            if p.at(word!("AS"))? || at_bare_columns(p)? {
                return bare_columns_and_query(p);
            }
            if !p.eat(&LPAREN)? {
                return Err(expected_any(p, &[LPAREN, word!("AS").clone()]));
            }
            list(p, |p| table_element(p, &DEFINITIONS))?;
            p.expect(&RPAREN)
        })
    }
}

/// `[(name {, name})] AS query`.
fn bare_columns_and_query(p: &mut ParserApi<'_>) -> Parsed {
    if p.at(&LPAREN)? {
        p.brackets(|p| list(p, bare_column))?;
    } else if !p.at(word!("AS"))? {
        return Err(expected_any(p, &[LPAREN, word!("AS").clone()]));
    }
    p.expect(word!("AS"))?;
    p.query()
}

/// How many names in brackets [`at_bare_columns`] looks at. Each costs two calls of the
/// [`NO_PROGRESS_BUDGET`](chronicle_authoring::hook::NO_PROGRESS_BUDGET) a hook has at one place.
const LOOKED_AT: usize = 256;

/// Whether the names of a query's columns come next, `(a, b) AS`, and not a table's columns, which
/// have types. A list longer than a hook can look at is taken for names, so that none that is right
/// is refused; a column with a type in it is an error either way, or its list has no `AS`.
fn at_bare_columns(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    if !p.at(&LPAREN)? {
        return Ok(false);
    }
    for column in 0..LOOKED_AT {
        let name = 1 + 2 * column;
        if !p.at_name_nth(name, NamePosition::Column)? {
            return Ok(false);
        }
        if !p.at_nth(name + 1, &COMMA)? {
            return Ok(p.at_nth(name + 1, &RPAREN)? && p.at_nth(name + 2, word!("AS"))?);
        }
    }
    Ok(true)
}

/// `ALTER TABLE`: one `RENAME`, or any other actions.
#[derive(Debug, Clone, Copy)]
pub struct AlterTable;

impl SyntaxHook for AlterTable {
    fn first_words(&self) -> FirstWords {
        begins(words!["ALTER", "TABLE"])
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::AlterStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::AlterStatement, |p| {
            expect_phrase(p, words!["ALTER", "TABLE"])?;
            if_exists(p)?;
            p.name_path(NamePosition::Table)?;
            if p.at(word!("RENAME"))? {
                return p.wrap(SyntaxKind::AlterAction, |p| {
                    p.expect(word!("RENAME"))?;
                    rename_action(p)
                });
            }
            if !super::parts::at_any(p, words!["ADD", "DROP", "ALTER"])? {
                return Err(expected_any(p, words!["ADD", "DROP", "RENAME", "ALTER"]));
            }
            list(p, |p| p.wrap(SyntaxKind::AlterAction, action))
        })
    }
}

fn action(p: &mut ParserApi<'_>) -> Parsed {
    if eat_phrase(p, words!["ADD", "COLUMN"])? {
        return column_definition(p, &DEFINITIONS);
    }
    if p.eat(word!("ADD"))? {
        return table_element(p, &DEFINITIONS);
    }
    if p.eat(word!("DROP"))? {
        return drop_column(p);
    }
    if p.eat(word!("ALTER"))? {
        return retype_column(p);
    }
    Err(expected_any(p, words!["ADD", "DROP", "ALTER"]))
}
