//! Snowflake's statements. The page of each is under docs.snowflake.com/en/sql-reference/sql.
//!
//! ```text
//! create      = "CREATE" [ "OR" "REPLACE" ] [ "TEMPORARY" | "TEMP" ]
//!               ( "TABLE" [ if_not_exists ] path table | "VIEW" [ if_not_exists ] path view )
//! table       = "(" element { "," element } ")" | [ "(" element { "," element } ")" ] "AS" query
//! element     = table_constraint | name data_type { column_constraint }
//!               the type is optional before an "AS"
//! view        = [ "(" name { "," name } ")" ] "AS" query
//! drop        = "DROP" ( "TABLE" | "SCHEMA" ) [ "IF" "EXISTS" ] path [ "CASCADE" | "RESTRICT" ]
//!             | "DROP" "VIEW" [ "IF" "EXISTS" ] path | "DROP" "INDEX" [ "IF" "EXISTS" ] path "." name
//! alter_table = "ALTER" "TABLE" [ "IF" "EXISTS" ] path action
//! action      = "RENAME" ( "TO" name | "COLUMN" name "TO" name )
//!             | "ADD" ( table_constraint | [ "COLUMN" ] column )
//!             | "DROP" [ "COLUMN" ] [ "IF" "EXISTS" ] name [ "CASCADE" | "RESTRICT" ]
//!             | "ALTER" [ "COLUMN" ] name [ "SET" "DATA" ] "TYPE" data_type
//! insert      = "INSERT" "INTO" path [ "(" names ")" ] ( values | query )
//! update      = "UPDATE" path [ [ "AS" ] name ] "SET" assignment { "," assignment } [ "FROM" tables ] [ where ]
//! delete      = "DELETE" "FROM" path [ [ "AS" ] name ] [ "USING" tables ] [ where ]
//! merge       = "MERGE" "INTO" path [ [ "AS" ] name ] "USING" table "ON" expr when { when }
//! when        = "WHEN" "MATCHED" [ "AND" expr ] "THEN" ( "UPDATE" set_clause | "DELETE" )
//!             | "WHEN" "NOT" "MATCHED" [ "AND" expr ] "THEN" "INSERT" [ "(" names ")" ]
//!               "VALUES" "(" expr { "," expr } ")"
//! ```
//!
//! No page has a `RETURNING`. What else no page has is not verified. Read all the same: an alias of the
//! table an `UPDATE` or a `DELETE` changes, and a column's `NULL`. Refused: `SET a = DEFAULT`, `IF NOT
//! EXISTS` before `AS`, and a second `ADD` in an `ALTER TABLE`, which the page mentions and does not
//! show.

use super::PARTS;
use super::expressions::closing_bracket;
use super::words::word;
use crate::ansi;
use crate::ansi::data_statements::{
    DefaultValues, default_or_expr, delete_rows, deleted_alias, insert_rows, one_row, set_clause,
    target_alias, update_rows, using,
};
use crate::ansi::parts::{
    COMMA, LPAREN, Parsed, RPAREN, at, at_column_names, column_names, eat, eat_any, expect,
    expect_any, expected_any, list,
};
use crate::ansi::schema_statements::{
    DROP_BEHAVIOR, Definitions, at_table_constraint, bare_column, column_definition, drop_column,
    if_exists, optional_type, referenced_table, retype_column, table_element,
};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{Expectation, Keyword, SyntaxKind};

const ADD: Terminal = word("ADD");
const IF: Terminal = word("IF");
const INDEX: Terminal = word("INDEX");
const MATCHED: Terminal = word("MATCHED");
const RENAME: Terminal = word("RENAME");
const REPLACE: Terminal = word("REPLACE");
const SCHEMA: Terminal = word("SCHEMA");
const TEMP: Terminal = word("TEMP");
const TEMPORARY: Terminal = word("TEMPORARY");
const VIEW: Terminal = word("VIEW");

/// The columns of a table (create-table, create-table-constraint). A constraint `NULL` is not verified.
const DEFINITIONS: Definitions = Definitions {
    column_type: |p| p.data_type(),
    default_value: |p| p.expr(),
    referenced_table,
    key_column: |p| p.name(NamePosition::Column),
};

/// The columns of a table that a query fills, which gives a column its type.
const FILLED: Definitions = Definitions {
    column_type: optional_type,
    ..DEFINITIONS
};

/// `CREATE TABLE` (create-table) and `CREATE VIEW` (create-view).
#[derive(Debug, Clone, Copy)]
pub struct Create;

impl SyntaxHook for Create {
    fn first_words(&self) -> FirstWords {
        let create = |next: Terminal| FirstWords::word(Keyword::Create).then(next);
        create(Keyword::Table.into())
            .or(create(VIEW))
            .or(create(Keyword::Or.into()))
            .or(create(TEMPORARY))
            .or(create(TEMP))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::CreateStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::CreateStatement, |p| {
            expect(p, Keyword::Create)?;
            let replace = eat(p, Keyword::Or)?;
            if replace {
                p.expect(&REPLACE)?;
            }
            eat_any(p, &[TEMPORARY, TEMP])?;
            let view = p.eat(&VIEW)?;
            if !view {
                expect_any(p, &[Keyword::Table.into(), VIEW])?;
            }
            // `OR REPLACE` and `IF NOT EXISTS` exclude each other: after the first, `IF` is the table's
            // name. Without it `NOT` tells the two apart, which follows no table's name.
            let if_missing = !replace && p.at(&IF)? && p.at_nth(1, &Keyword::Not.into())?;
            if if_missing {
                p.expect(&IF)?;
                expect(p, Keyword::Not)?;
                expect(p, Keyword::Exists)?;
            }
            p.define_path(NamePosition::Table)?;
            if view {
                return view_columns_and_query(p);
            }
            table_columns_and_query(p, if_missing)
        })
    }
}

/// `[(name {, name})] AS query`.
fn view_columns_and_query(p: &mut ParserApi<'_>) -> Parsed {
    if p.at(&LPAREN)? {
        p.brackets(|p| list(p, bare_column))?;
    } else if !at(p, Keyword::As)? {
        return Err(expected_any(p, &[LPAREN, Keyword::As.into()]));
    }
    expect(p, Keyword::As)?;
    p.query()
}

/// `(element {, element})`, `[(element {, element})] AS query`, or the first alone where the table is
/// made only `if_missing`.
fn table_columns_and_query(p: &mut ParserApi<'_>, if_missing: bool) -> Parsed {
    if if_missing {
        return p.brackets(|p| list(p, |p| table_element(p, &DEFINITIONS)));
    }
    if p.at(&LPAREN)? {
        // A list too long to look past is read as a query's, which must then follow if a column has no
        // type.
        let filled = match closing_bracket(p, 0)? {
            Some(end) => p.at_nth(end + 1, &Keyword::As.into())?,
            None => true,
        };
        let own = if filled { &FILLED } else { &DEFINITIONS };
        let mut untyped = false;
        p.brackets(|p| {
            list(p, |p| {
                untyped = untyped || at_untyped_column(p)?;
                table_element(p, own)
            })
        })?;
        if !untyped && !at(p, Keyword::As)? {
            return Ok(());
        }
    } else if !at(p, Keyword::As)? {
        return Err(expected_any(p, &[LPAREN, Keyword::As.into()]));
    }
    expect(p, Keyword::As)?;
    p.query()
}

/// Whether an element is a column with nothing where its type goes: a constraint, or the end.
fn at_untyped_column(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    if at_table_constraint(p)? {
        return Ok(false);
    }
    for next in [
        COMMA,
        RPAREN,
        Keyword::Not.into(),
        Keyword::Null.into(),
        Keyword::Primary.into(),
        Keyword::Unique.into(),
        Keyword::Default.into(),
        Keyword::References.into(),
        Keyword::Check.into(),
    ] {
        if p.at_nth(1, &next)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `DROP` of one table, schema, view or index (drop-table, drop-schema, drop-view, drop-index).
#[derive(Debug, Clone, Copy)]
pub struct Drop;

impl SyntaxHook for Drop {
    fn first_words(&self) -> FirstWords {
        ansi::Drop.first_words()
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::DropStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::DropStatement, |p| {
            expect(p, Keyword::Drop)?;
            if p.eat(&VIEW)? {
                if_exists(p)?;
                return p.name_path(NamePosition::Table);
            }
            if p.eat(&INDEX)? {
                if_exists(p)?;
                return index_of_table(p);
            }
            let position = if p.eat(&SCHEMA)? {
                NamePosition::Schema
            } else {
                expect_any(p, &[Keyword::Table.into(), VIEW, SCHEMA, INDEX])?;
                NamePosition::Table
            };
            if_exists(p)?;
            p.name_path(position)?;
            eat_any(p, &DROP_BEHAVIOR)?;
            Ok(())
        })
    }
}

/// `[[database.]schema.]table.index`: an index has the name of its table before its own.
fn index_of_table(p: &mut ParserApi<'_>) -> Parsed {
    let dot = Terminal::Symbol(Symbol::Dot);
    let qualified = p.at_nth(1, &dot)?;
    if qualified && whole_table_and_index(p, &dot)? {
        return p.wrap(SyntaxKind::Path, |p| {
            p.name(NamePosition::Index)?;
            for _ in 0..PARTS.get() {
                p.expect(&dot)?;
                p.name(NamePosition::Label)?;
            }
            Ok(())
        });
    }
    p.name_path(NamePosition::Index)?;
    if qualified {
        return Ok(());
    }
    p.expect(&dot)
}

/// Whether the four names of `database.schema.table.index` come next, one more than the dialect gives
/// any other object, so that `name_path` would refuse them.
fn whole_table_and_index(p: &mut ParserApi<'_>, dot: &Terminal) -> Result<bool, Reported> {
    Ok(p.at_nth(3, dot)? && p.at_nth(5, dot)? && p.at_name_nth(6, NamePosition::Label)?)
}

/// `ALTER TABLE` with one action (alter-table, alter-table-column).
#[derive(Debug, Clone, Copy)]
pub struct AlterTable;

impl SyntaxHook for AlterTable {
    fn first_words(&self) -> FirstWords {
        ansi::AlterTable.first_words()
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::AlterStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::AlterStatement, |p| {
            expect(p, Keyword::Alter)?;
            expect(p, Keyword::Table)?;
            if_exists(p)?;
            p.name_path(NamePosition::Table)?;
            p.wrap(SyntaxKind::AlterAction, action)
        })
    }
}

fn action(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(&RENAME)? {
        return rename(p);
    }
    if p.eat(&ADD)? {
        if eat(p, Keyword::Column)? {
            return column_definition(p, &DEFINITIONS);
        }
        return table_element(p, &DEFINITIONS);
    }
    if eat(p, Keyword::Drop)? {
        return drop_column(p);
    }
    if eat(p, Keyword::Alter)? {
        return retype_column(p);
    }
    Err(expected_any(
        p,
        &[ADD, Keyword::Drop.into(), RENAME, Keyword::Alter.into()],
    ))
}

/// After `RENAME`: a new name for the table, or `COLUMN` with a column and its new name.
fn rename(p: &mut ParserApi<'_>) -> Parsed {
    if eat(p, Keyword::To)? {
        return p.define_name(NamePosition::Table);
    }
    expect_any(p, &[Keyword::To.into(), Keyword::Column.into()])?;
    p.name(NamePosition::Column)?;
    expect(p, Keyword::To)?;
    p.define_name(NamePosition::Column)
}

/// `INSERT INTO t ...` (insert).
#[derive(Debug, Clone, Copy)]
pub struct Insert;

impl SyntaxHook for Insert {
    fn first_words(&self) -> FirstWords {
        ansi::Insert.first_words()
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::InsertStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::InsertStatement, |p| {
            insert_rows(p, default_or_expr, DefaultValues::Nowhere)
        })
    }
}

/// `UPDATE t SET ...` (update). The alias of `t` is not verified.
#[derive(Debug, Clone, Copy)]
pub struct Update;

impl SyntaxHook for Update {
    fn first_words(&self) -> FirstWords {
        ansi::Update.first_words()
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::UpdateStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::UpdateStatement, |p| {
            update_rows(p, target_alias, assignment)
        })
    }
}

fn assignment(p: &mut ParserApi<'_>) -> Parsed {
    p.name_path(NamePosition::Column)?;
    p.expect(&Symbol::Eq.into())?;
    value(p)
}

/// A value that is no `DEFAULT`. The word can name a column, but one written here means the keyword.
fn value(p: &mut ParserApi<'_>) -> Parsed {
    if at(p, Keyword::Default)? {
        return Err(p.expected(Expectation::Expression));
    }
    p.expr()
}

/// `DELETE FROM t ...` (delete). The alias of `t` is not verified.
#[derive(Debug, Clone, Copy)]
pub struct Delete;

impl SyntaxHook for Delete {
    fn first_words(&self) -> FirstWords {
        ansi::Delete.first_words()
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::DeleteStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::DeleteStatement, |p| {
            delete_rows(p, deleted_alias, using)
        })
    }
}

/// `MERGE INTO t USING s ON ... WHEN ...` (merge). `ALL BY NAME` is not supported yet.
#[derive(Debug, Clone, Copy)]
pub struct Merge;

impl SyntaxHook for Merge {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Merge)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::MergeStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::MergeStatement, |p| {
            expect(p, Keyword::Merge)?;
            expect(p, Keyword::Into)?;
            // The table that changes is a name, and none of what else a `FROM` holds.
            if !p.at_name_nth(0, NamePosition::Table)? {
                return p.name_path(NamePosition::Table);
            }
            p.table_reference()?;
            expect(p, Keyword::Using)?;
            p.table_reference()?;
            expect(p, Keyword::On)?;
            p.expr()?;
            when(p)?;
            while at(p, Keyword::When)? {
                when(p)?;
            }
            Ok(())
        })
    }
}

fn when(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::MergeWhen, |p| {
        expect(p, Keyword::When)?;
        let new = eat(p, Keyword::Not)?;
        p.expect(&MATCHED)?;
        if eat(p, Keyword::And)? {
            p.expr()?;
        }
        expect(p, Keyword::Then)?;
        if new {
            expect(p, Keyword::Insert)?;
            if at_column_names(p)? {
                column_names(p)?;
            }
            return one_row(p, value);
        }
        if eat(p, Keyword::Update)? {
            return set_clause(p, assignment);
        }
        expect_any(p, &[Keyword::Update.into(), Keyword::Delete.into()])
    })
}
