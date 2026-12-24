//! The statements that change the schema.
//!
//! ```text
//! create           = "CREATE" [ "OR" "REPLACE" ] [ "TEMPORARY" | "TEMP" ] ( "TABLE" | "VIEW" )
//!                    [ "IF" "NOT" "EXISTS" ] path
//!                    ( "(" element { "," element } ")" [ "AS" query ] | "AS" query )
//! element          = table_constraint | column
//! column           = name [ data_type ] { column_constraint }
//! drop             = "DROP" ( "TABLE" | "VIEW" | "SCHEMA" | "INDEX" ) [ "IF" "EXISTS" ]
//!                    path { "," path } [ "CASCADE" | "RESTRICT" ]
//! alter_table      = "ALTER" "TABLE" [ "IF" "EXISTS" ] path action { "," action }
//! action           = "ADD" [ "COLUMN" ] element
//!                  | "DROP" [ "COLUMN" ] [ "IF" "EXISTS" ] name [ "CASCADE" | "RESTRICT" ]
//!                  | "RENAME" ( "TO" name | [ "COLUMN" ] name "TO" name )
//!                  | "ALTER" [ "COLUMN" ] name [ "SET" "DATA" ] "TYPE" data_type
//! table_constraint = [ "CONSTRAINT" name ] ( "PRIMARY" "KEY" "(" names ")" | "UNIQUE" "(" names ")"
//!                  | "FOREIGN" "KEY" "(" names ")" references | check )
//! column_constraint = "NOT" "NULL" | "NULL" | "PRIMARY" "KEY" | "UNIQUE" | "DEFAULT" expr
//!                  | references | check
//! references       = "REFERENCES" path [ "(" names ")" ]
//! check            = "CHECK" "(" expr ")"
//! ```

use super::parts::{
    LPAREN, Parsed, Part, RPAREN, at, at_column_names, column_names, eat, eat_any, expect,
    expect_any, expected_any, expected_either, list,
};
use super::word;
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{Expectation, Keyword, SyntaxKind};

const VIEW: Terminal = Terminal::Word(word!("VIEW"));
const IF: Terminal = Terminal::Word(word!("IF"));
const KEY: Terminal = Terminal::Word(word!("KEY"));
/// What happens to the objects that depend on a dropped one.
pub(crate) const DROP_BEHAVIOR: [Terminal; 2] = [
    Terminal::Word(word!("CASCADE")),
    Terminal::Word(word!("RESTRICT")),
];

/// `CREATE TABLE` and `CREATE VIEW`.
#[derive(Debug, Clone, Copy)]
pub struct Create;

impl SyntaxHook for Create {
    fn first_words(&self) -> FirstWords {
        let create = |next: Terminal| FirstWords::word(Keyword::Create).then(next);
        create(Keyword::Table.into())
            .or(create(VIEW))
            .or(create(Keyword::Or.into()))
            .or(create(Terminal::Word(word!("TEMPORARY"))))
            .or(create(Terminal::Word(word!("TEMP"))))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::CreateStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::CreateStatement, |p| {
            expect(p, Keyword::Create)?;
            if eat(p, Keyword::Or)? {
                p.expect(&Terminal::Word(word!("REPLACE")))?;
            }
            eat_any(
                p,
                &[
                    Terminal::Word(word!("TEMPORARY")),
                    Terminal::Word(word!("TEMP")),
                ],
            )?;
            expect_any(p, &[Keyword::Table.into(), VIEW])?;
            if p.eat(&IF)? {
                expect(p, Keyword::Not)?;
                expect(p, Keyword::Exists)?;
            }
            p.define_path(NamePosition::Table)?;
            if p.eat(&LPAREN)? {
                list(p, |p| table_element(p, &DEFINITIONS))?;
                p.expect(&RPAREN)?;
                if eat(p, Keyword::As)? {
                    p.query()?;
                }
                return Ok(());
            }
            if !eat(p, Keyword::As)? {
                return Err(expected_any(p, &[LPAREN, Keyword::As.into()]));
            }
            p.query()
        })
    }
}

/// `DROP TABLE` and its kin.
#[derive(Debug, Clone, Copy)]
pub struct Drop;

/// What can be dropped, and what an error calls its name.
fn droppable() -> [(Terminal, NamePosition); 4] {
    [
        (Keyword::Table.into(), NamePosition::Table),
        (VIEW, NamePosition::Table),
        (Terminal::Word(word!("SCHEMA")), NamePosition::Schema),
        (Terminal::Word(word!("INDEX")), NamePosition::Index),
    ]
}

/// Consume the word for what is dropped, and give what its name is called.
fn dropped(p: &mut ParserApi<'_>) -> Result<NamePosition, Reported> {
    for (what, position) in droppable() {
        if p.eat(&what)? {
            return Ok(position);
        }
    }
    Err(expected_any(p, &droppable().map(|(what, _)| what)))
}

impl SyntaxHook for Drop {
    fn first_words(&self) -> FirstWords {
        let drop = |what: Terminal| FirstWords::word(Keyword::Drop).then(what);
        let [first, rest @ ..] = droppable().map(|(what, _)| what);
        rest.into_iter()
            .fold(drop(first), |ways, what| ways.or(drop(what)))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::DropStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::DropStatement, |p| {
            expect(p, Keyword::Drop)?;
            let position = dropped(p)?;
            if_exists(p)?;
            list(p, |p| p.name_path(position))?;
            eat_any(p, &DROP_BEHAVIOR)?;
            Ok(())
        })
    }
}

/// `ALTER TABLE`.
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
            if_exists(p)?;
            p.name_path(NamePosition::Table)?;
            list(p, |p| p.wrap(SyntaxKind::AlterAction, alter_action))
        })
    }
}

fn alter_action(p: &mut ParserApi<'_>) -> Parsed {
    let add = Terminal::Word(word!("ADD"));
    let rename = Terminal::Word(word!("RENAME"));
    if p.eat(&add)? {
        eat(p, Keyword::Column)?;
        return table_element(p, &DEFINITIONS);
    }
    if eat(p, Keyword::Drop)? {
        return drop_column(p);
    }
    if p.eat(&rename)? {
        return rename_action(p);
    }
    if eat(p, Keyword::Alter)? {
        return retype_column(p);
    }
    Err(expected_any(
        p,
        &[add, Keyword::Drop.into(), rename, Keyword::Alter.into()],
    ))
}

/// After `DROP`: a column.
pub(crate) fn drop_column(p: &mut ParserApi<'_>) -> Parsed {
    eat(p, Keyword::Column)?;
    if_exists(p)?;
    p.name(NamePosition::Column)?;
    eat_any(p, &DROP_BEHAVIOR)?;
    Ok(())
}

/// After `ALTER`: a column and its new type.
pub(crate) fn retype_column(p: &mut ParserApi<'_>) -> Parsed {
    eat(p, Keyword::Column)?;
    p.name(NamePosition::Column)?;
    if eat(p, Keyword::Set)? {
        p.expect(&Terminal::Word(word!("DATA")))?;
    }
    p.expect(&Terminal::Word(word!("TYPE")))?;
    p.data_type()
}

/// After `RENAME`: a new name for the table, or a column and its new name.
pub(crate) fn rename_action(p: &mut ParserApi<'_>) -> Parsed {
    if eat(p, Keyword::To)? {
        return p.define_name(NamePosition::Table);
    }
    if !eat(p, Keyword::Column)? && !p.at_name_nth(0, NamePosition::Column)? {
        return Err(expected_either(
            p,
            Expectation::Name(NamePosition::Column),
            &[Keyword::To.into(), Keyword::Column.into()],
        ));
    }
    p.name(NamePosition::Column)?;
    expect(p, Keyword::To)?;
    p.define_name(NamePosition::Column)
}

pub(crate) fn if_exists(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(&IF)? {
        expect(p, Keyword::Exists)?;
    }
    Ok(())
}

/// The parts of a column or a constraint that a dialect may read its own way.
pub(crate) struct Definitions {
    /// What follows a column's name: its type, if it has one.
    pub(crate) column_type: Part,
    /// What follows `DEFAULT`.
    pub(crate) default_value: Part,
    /// The table after `REFERENCES`.
    pub(crate) referenced_table: Part,
    /// A column of a `PRIMARY KEY` or `UNIQUE` of the table.
    pub(crate) key_column: Part,
}

const DEFINITIONS: Definitions = Definitions {
    column_type: optional_type,
    default_value: |p| p.expr(),
    referenced_table,
    key_column: |p| p.name(NamePosition::Column),
};

/// The type of a column that needs none.
pub(crate) fn optional_type(p: &mut ParserApi<'_>) -> Parsed {
    if p.at_data_type()? {
        p.data_type()?;
    }
    Ok(())
}

pub(crate) fn referenced_table(p: &mut ParserApi<'_>) -> Parsed {
    p.name_path(NamePosition::Table)
}

/// The words a constraint of a table begins with.
fn table_constraint_words() -> [Terminal; 5] {
    [
        Keyword::Check.into(),
        Keyword::Constraint.into(),
        Keyword::Foreign.into(),
        Keyword::Primary.into(),
        Keyword::Unique.into(),
    ]
}

/// Whether a constraint of a table comes next.
pub(crate) fn at_table_constraint(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    for word in table_constraint_words() {
        if p.at(&word)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// One entry of a table's definition: a constraint of the table, or a column.
pub(crate) fn table_element(p: &mut ParserApi<'_>, own: &Definitions) -> Parsed {
    if at_table_constraint(p)? {
        return table_constraint(p, own);
    }
    if !p.at_name_nth(0, NamePosition::Column)? {
        let column = Expectation::Name(NamePosition::Column);
        return Err(expected_either(p, column, &table_constraint_words()));
    }
    column_definition(p, own)
}

/// A column: its name, its type if it has one, and its constraints.
pub(crate) fn column_definition(p: &mut ParserApi<'_>, own: &Definitions) -> Parsed {
    p.wrap(SyntaxKind::ColumnDef, |p| {
        p.define_name(NamePosition::Column)?;
        (own.column_type)(p)?;
        while at_column_constraint(p)? {
            p.wrap(SyntaxKind::Constraint, |p| column_constraint(p, own))?;
        }
        Ok(())
    })
}

/// A column that is a name alone: one of a view's.
pub(crate) fn bare_column(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::ColumnDef, |p| {
        p.define_name(NamePosition::Column)
    })
}

/// A constraint of a table, with its name if it has one.
pub(crate) fn table_constraint(p: &mut ParserApi<'_>, own: &Definitions) -> Parsed {
    p.wrap(SyntaxKind::Constraint, |p| table_constraint_parts(p, own))
}

fn table_constraint_parts(p: &mut ParserApi<'_>, own: &Definitions) -> Parsed {
    if eat(p, Keyword::Constraint)? {
        p.define_name(NamePosition::Constraint)?;
    }
    if eat(p, Keyword::Primary)? {
        p.expect(&KEY)?;
        return p.brackets(|p| list(p, own.key_column));
    }
    if eat(p, Keyword::Unique)? {
        return p.brackets(|p| list(p, own.key_column));
    }
    if eat(p, Keyword::Foreign)? {
        p.expect(&KEY)?;
        column_names(p)?;
        return references(p, own);
    }
    if at(p, Keyword::Check)? {
        return check(p);
    }
    Err(expected_any(
        p,
        &[
            Keyword::Primary.into(),
            Keyword::Unique.into(),
            Keyword::Foreign.into(),
            Keyword::Check.into(),
        ],
    ))
}

/// Whether a constraint of a column comes next.
fn at_column_constraint(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    use Keyword as K;
    for first in [
        K::Not,
        K::Null,
        K::Primary,
        K::Unique,
        K::Default,
        K::References,
        K::Check,
    ] {
        if at(p, first)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn column_constraint(p: &mut ParserApi<'_>, own: &Definitions) -> Parsed {
    if eat(p, Keyword::Not)? {
        return expect(p, Keyword::Null);
    }
    if eat(p, Keyword::Null)? || eat(p, Keyword::Unique)? {
        return Ok(());
    }
    if eat(p, Keyword::Primary)? {
        return p.expect(&KEY);
    }
    if eat(p, Keyword::Default)? {
        return (own.default_value)(p);
    }
    if at(p, Keyword::References)? {
        return references(p, own);
    }
    check(p)
}

fn references(p: &mut ParserApi<'_>, own: &Definitions) -> Parsed {
    expect(p, Keyword::References)?;
    (own.referenced_table)(p)?;
    if at_column_names(p)? {
        column_names(p)?;
    }
    Ok(())
}

fn check(p: &mut ParserApi<'_>) -> Parsed {
    expect(p, Keyword::Check)?;
    p.expect(&LPAREN)?;
    p.expr()?;
    p.expect(&RPAREN)
}
