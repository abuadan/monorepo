//! The queries and statements SQLite reads its own way. Each builds the core node of its kind and
//! shares `ansi`'s parsing of the parts that do not differ.
//!
//! ```text
//! create   = "CREATE" [ "TEMP" | "TEMPORARY" ] ( table | view )
//! table    = "TABLE" [ "IF" "NOT" "EXISTS" ] path
//!            ( "(" column { "," column } { "," table_constraint } ")" | "AS" query )
//! view     = "VIEW" [ "IF" "NOT" "EXISTS" ] path [ "(" name { "," name } ")" ] "AS" query
//! drop     = "DROP" ( "TABLE" | "VIEW" | "INDEX" ) [ "IF" "EXISTS" ] path
//! alter    = "ALTER" "TABLE" path action
//! action   = "ADD" ( [ "COLUMN" ] column | [ "CONSTRAINT" name ] "CHECK" "(" expr ")" )
//!          | "DROP" [ "COLUMN" ] name
//!          | "RENAME" ( "TO" name | [ "COLUMN" ] name "TO" name )
//! update   = "UPDATE" path [ "AS" name ] "SET" name "=" expr { "," name "=" expr } ...
//! delete   = "DELETE" "FROM" path [ "AS" name ] ...
//! ```
//!
//! A column and a constraint are `ansi`'s, with three parts of SQLite's own: a value after `DEFAULT`
//! is a literal or in brackets, `REFERENCES` takes a table with no schema, and a key does not take a
//! column `cast` or `raise`.

use super::expressions::{default_value, key_column, starred_table};
use super::word;
use crate::ansi::data_statements::{delete, insert, update};
use crate::ansi::parts::{
    COMMA, LPAREN, Parsed, RPAREN, at, eat, eat_any, expect, expect_any, expected_any, list,
    single_name_path,
};
use crate::ansi::query::select;
use crate::ansi::schema_statements::{
    Definitions, at_table_constraint, column_definition, if_exists, rename_action, table_constraint,
};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{Keyword, SyntaxKind};

const VIEW: Terminal = word("VIEW");
const INDEX: Terminal = word("INDEX");
const IF: Terminal = word("IF");
const ADD: Terminal = word("ADD");
const RENAME: Terminal = word("RENAME");
const TEMP: Terminal = word("TEMP");
const TEMPORARY: Terminal = word("TEMPORARY");

const DEFINITIONS: Definitions = Definitions {
    default_value,
    referenced_table: |p| single_name_path(p, NamePosition::Table),
    key_column,
};

/// `SELECT`. The name before `.*` is one name: `t.*`, not `main.t.*`.
#[derive(Debug, Clone, Copy)]
pub struct Select;

impl SyntaxHook for Select {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Select)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::Select)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        select(p, starred_table)
    }
}

/// `CREATE TABLE` and `CREATE VIEW`.
#[derive(Debug, Clone, Copy)]
pub struct Create;

impl SyntaxHook for Create {
    fn first_words(&self) -> FirstWords {
        let create = |next: Terminal| FirstWords::word(Keyword::Create).then(next);
        create(Keyword::Table.into())
            .or(create(VIEW))
            .or(create(TEMP))
            .or(create(TEMPORARY))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::CreateStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::CreateStatement, |p| {
            expect(p, Keyword::Create)?;
            eat_any(p, &[TEMP, TEMPORARY])?;
            let view = p.at(&VIEW)?;
            expect_any(p, &[Keyword::Table.into(), VIEW])?;
            if p.eat(&IF)? {
                expect(p, Keyword::Not)?;
                expect(p, Keyword::Exists)?;
            }
            p.define_path(NamePosition::Table)?;
            if view {
                return view_body(p);
            }
            if p.at(&LPAREN)? {
                return p.brackets(table_elements);
            }
            if at(p, Keyword::As)? {
                return as_query(p);
            }
            Err(expected_any(p, &[LPAREN, Keyword::As.into()]))
        })
    }
}

/// The columns of a table, then its constraints.
fn table_elements(p: &mut ParserApi<'_>) -> Parsed {
    column_definition(p, &DEFINITIONS)?;
    while p.eat(&COMMA)? {
        if at_table_constraint(p)? {
            table_constraint(p, &DEFINITIONS)?;
            while p.eat(&COMMA)? {
                table_constraint(p, &DEFINITIONS)?;
            }
            return Ok(());
        }
        column_definition(p, &DEFINITIONS)?;
    }
    Ok(())
}

fn view_body(p: &mut ParserApi<'_>) -> Parsed {
    if p.at(&LPAREN)? {
        p.brackets(|p| {
            list(p, |p| {
                p.wrap(SyntaxKind::ColumnDef, |p| {
                    p.define_name(NamePosition::Column)
                })
            })
        })?;
    }
    as_query(p)
}

fn as_query(p: &mut ParserApi<'_>) -> Parsed {
    expect(p, Keyword::As)?;
    p.query()
}

/// `DROP TABLE`, `DROP VIEW` and `DROP INDEX`, each of one object.
#[derive(Debug, Clone, Copy)]
pub struct Drop;

impl SyntaxHook for Drop {
    fn first_words(&self) -> FirstWords {
        let drop = |what: Terminal| FirstWords::word(Keyword::Drop).then(what);
        drop(Keyword::Table.into()).or(drop(VIEW)).or(drop(INDEX))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::DropStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::DropStatement, |p| {
            expect(p, Keyword::Drop)?;
            let position = if p.at(&INDEX)? {
                NamePosition::Index
            } else {
                NamePosition::Table
            };
            expect_any(p, &[Keyword::Table.into(), VIEW, INDEX])?;
            if_exists(p)?;
            p.name_path(position)
        })
    }
}

/// `ALTER TABLE` with its one action. `ALTER COLUMN ... NOT NULL` and `DROP CONSTRAINT` are not
/// supported yet.
#[derive(Debug, Clone, Copy)]
pub struct AlterTable;

impl SyntaxHook for AlterTable {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Alter).then(Keyword::Table)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::AlterStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::AlterStatement, |p| {
            expect(p, Keyword::Alter)?;
            expect(p, Keyword::Table)?;
            p.name_path(NamePosition::Table)?;
            p.wrap(SyntaxKind::AlterAction, alter_action)
        })
    }
}

fn alter_action(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(&ADD)? {
        if at(p, Keyword::Constraint)? || at(p, Keyword::Check)? {
            return added_check(p);
        }
        eat(p, Keyword::Column)?;
        return column_definition(p, &DEFINITIONS);
    }
    if eat(p, Keyword::Drop)? {
        eat(p, Keyword::Column)?;
        return p.name(NamePosition::Column);
    }
    if p.eat(&RENAME)? {
        return rename_action(p);
    }
    Err(expected_any(p, &[ADD, Keyword::Drop.into(), RENAME]))
}

/// `[CONSTRAINT name] CHECK (...)`, the one constraint a table can be given later.
fn added_check(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::Constraint, |p| {
        if eat(p, Keyword::Constraint)? {
            p.define_name(NamePosition::Constraint)?;
        }
        expect(p, Keyword::Check)?;
        p.expect(&LPAREN)?;
        p.expr()?;
        p.expect(&RPAREN)
    })
}

/// `INSERT INTO t ...`. A row of `VALUES` holds expressions, with no `DEFAULT` among them.
#[derive(Debug, Clone, Copy)]
pub struct Insert;

impl SyntaxHook for Insert {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Insert).then(Keyword::Into)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::InsertStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        insert(p, |p| p.expr())
    }
}

/// `UPDATE t SET ...`. The table's alias needs its `AS`, and a column to set has no table before it.
#[derive(Debug, Clone, Copy)]
pub struct Update;

impl SyntaxHook for Update {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Update)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::UpdateStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        update(p, target_alias, |p| {
            single_name_path(p, NamePosition::Column)?;
            p.expect(&Symbol::Eq.into())?;
            p.expr()
        })
    }
}

/// `DELETE FROM t ...`. The table's alias needs its `AS`, and no other table can be named beside it.
#[derive(Debug, Clone, Copy)]
pub struct Delete;

impl SyntaxHook for Delete {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Delete).then(Keyword::From)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::DeleteStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        delete(p, target_alias, |_| Ok(()))
    }
}

fn target_alias(p: &mut ParserApi<'_>) -> Parsed {
    if eat(p, Keyword::As)? {
        p.define_name(NamePosition::Alias)?;
    }
    Ok(())
}
