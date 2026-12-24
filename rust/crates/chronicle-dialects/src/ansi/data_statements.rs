//! The statements that change rows.
//!
//! ```text
//! insert       = "INSERT" "INTO" path [ "(" names ")" ]
//!                ( values | "DEFAULT" "VALUES" | query ) [ returning ]
//! update       = "UPDATE" path [ [ "AS" ] name ] set_clause [ "FROM" tables ] [ where ] [ returning ]
//! delete       = "DELETE" "FROM" path [ [ "AS" ] name ] [ "USING" tables ] [ where ] [ returning ]
//! merge        = "MERGE" [ "INTO" ] table "USING" table "ON" expr merge_when { merge_when }
//! merge_when   = "WHEN" [ "NOT" ] "MATCHED" [ "BY" ( "SOURCE" | "TARGET" ) ] [ "AND" expr ]
//!                "THEN" merge_action
//! merge_action = "UPDATE" set_clause | "DELETE"
//!              | "INSERT" [ "(" names ")" ] ( values | "ROW" | "DEFAULT" "VALUES" )
//! values       = "VALUES" row { "," row }
//! row          = "(" ( "DEFAULT" | expr ) { "," ( "DEFAULT" | expr ) } ")"
//! set_clause   = "SET" assignment { "," assignment }
//! assignment   = path "=" ( "DEFAULT" | expr )
//! returning    = "RETURNING" expr { "," expr }
//! ```

use super::parts::{
    LPAREN, Parsed, Part, RPAREN, at, at_column_names, column_names, eat, expect, expect_any,
    expected_any, expected_either, list, where_clause,
};
use super::word;
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{Expectation, Keyword, SyntaxKind};

/// `INSERT INTO t ...`.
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
        insert(p, default_or_expr, DefaultValues::AfterColumns)
    }
}

/// Where `DEFAULT VALUES` stands in an `INSERT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DefaultValues {
    /// After the columns too: `INSERT INTO t (a) DEFAULT VALUES`.
    AfterColumns,
    /// Only where no columns are listed.
    WithoutColumns,
    /// Nowhere: the dialect has no such form.
    Nowhere,
}

/// `INSERT INTO t ...`, where each value of a `VALUES` row is a `value`.
pub(crate) fn insert(p: &mut ParserApi<'_>, value: Part, defaults: DefaultValues) -> Parsed {
    p.wrap(SyntaxKind::InsertStatement, |p| {
        insert_rows(p, value, defaults)?;
        returning(p)
    })
}

/// The parts of [`insert`] up to its `RETURNING`.
pub(crate) fn insert_rows(p: &mut ParserApi<'_>, value: Part, defaults: DefaultValues) -> Parsed {
    expect(p, Keyword::Insert)?;
    expect(p, Keyword::Into)?;
    p.name_path(NamePosition::Table)?;
    let columns = at_column_names(p)?;
    if columns {
        column_names(p)?;
    }
    let defaults = match defaults {
        DefaultValues::AfterColumns => true,
        DefaultValues::WithoutColumns => !columns,
        DefaultValues::Nowhere => false,
    };
    if at(p, Keyword::Values)? {
        return values(p, value);
    }
    if defaults && eat(p, Keyword::Default)? {
        return expect(p, Keyword::Values);
    }
    if p.at_query()? {
        return p.query();
    }
    if !defaults {
        return expect(p, Keyword::Values);
    }
    let starts = [Keyword::Values.into(), Keyword::Default.into()];
    Err(expected_any(p, &starts))
}

/// `UPDATE t SET ...`.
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
        update(p, target_alias, assignment)
    }
}

/// `UPDATE t SET ...`, with the `alias` of its table and each `assignment` as given.
pub(crate) fn update(p: &mut ParserApi<'_>, alias: Part, assignment: Part) -> Parsed {
    p.wrap(SyntaxKind::UpdateStatement, |p| {
        update_rows(p, alias, assignment)?;
        returning(p)
    })
}

/// The parts of [`update`] up to its `RETURNING`.
pub(crate) fn update_rows(p: &mut ParserApi<'_>, alias: Part, assignment: Part) -> Parsed {
    expect(p, Keyword::Update)?;
    p.name_path(NamePosition::Table)?;
    alias(p)?;
    set_clause(p, assignment)?;
    if eat(p, Keyword::From)? {
        list(p, ParserApi::table_reference)?;
    }
    optional_where(p)
}

/// `DELETE FROM t ...`.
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
        delete(p, deleted_alias, using)
    }
}

/// `DELETE FROM t ...`, where `alias` reads the table's alias, if there is one, and `sources` the
/// other tables.
pub(crate) fn delete(p: &mut ParserApi<'_>, alias: Part, sources: Part) -> Parsed {
    p.wrap(SyntaxKind::DeleteStatement, |p| {
        delete_rows(p, alias, sources)?;
        returning(p)
    })
}

/// The parts of [`delete`] up to its `RETURNING`.
pub(crate) fn delete_rows(p: &mut ParserApi<'_>, alias: Part, sources: Part) -> Parsed {
    expect(p, Keyword::Delete)?;
    expect(p, Keyword::From)?;
    p.name_path(NamePosition::Table)?;
    alias(p)?;
    sources(p)?;
    optional_where(p)
}

/// `USING table {, table}`, the other tables of a `DELETE`, if it comes next.
pub(crate) fn using(p: &mut ParserApi<'_>) -> Parsed {
    if eat(p, Keyword::Using)? {
        list(p, ParserApi::table_reference)?;
    }
    Ok(())
}

/// `MERGE INTO t USING s ON ... WHEN ...`.
#[derive(Debug, Clone, Copy)]
pub struct Merge;

impl SyntaxHook for Merge {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Merge).or(FirstWords::word(Keyword::Merge).then(Keyword::Into))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::MergeStatement)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::MergeStatement, |p| {
            expect(p, Keyword::Merge)?;
            eat(p, Keyword::Into)?;
            p.table_reference()?;
            expect(p, Keyword::Using)?;
            p.table_reference()?;
            expect(p, Keyword::On)?;
            p.expr()?;
            merge_when(p)?;
            while at(p, Keyword::When)? {
                merge_when(p)?;
            }
            Ok(())
        })
    }
}

fn merge_when(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::MergeWhen, |p| {
        expect(p, Keyword::When)?;
        eat(p, Keyword::Not)?;
        p.expect(&Terminal::Word(word!("MATCHED")))?;
        if eat(p, Keyword::By)? {
            expect_any(
                p,
                &[
                    Terminal::Word(word!("SOURCE")),
                    Terminal::Word(word!("TARGET")),
                ],
            )?;
        }
        if eat(p, Keyword::And)? {
            p.expr()?;
        }
        expect(p, Keyword::Then)?;
        merge_action(p)
    })
}

fn merge_action(p: &mut ParserApi<'_>) -> Parsed {
    if eat(p, Keyword::Update)? {
        return set_clause(p, assignment);
    }
    if eat(p, Keyword::Delete)? {
        return Ok(());
    }
    if !eat(p, Keyword::Insert)? {
        return Err(expected_any(
            p,
            &[
                Keyword::Update.into(),
                Keyword::Delete.into(),
                Keyword::Insert.into(),
            ],
        ));
    }
    if at_column_names(p)? {
        column_names(p)?;
    }
    if at(p, Keyword::Values)? {
        return values(p, default_or_expr);
    }
    if eat(p, Keyword::Default)? {
        return expect(p, Keyword::Values);
    }
    if eat(p, Keyword::Row)? {
        return Ok(());
    }
    Err(expected_any(
        p,
        &[
            Keyword::Values.into(),
            Keyword::Row.into(),
            Keyword::Default.into(),
        ],
    ))
}

/// The alias of the table a `DELETE` changes. `RETURNING` can be a name, but not this one without `AS`:
/// there it begins a clause.
pub(crate) fn deleted_alias(p: &mut ParserApi<'_>) -> Parsed {
    if p.at(&RETURNING)? {
        return Ok(());
    }
    target_alias(p)
}

/// `[AS] name` after the table a statement changes. `SET` alone is no alias, though a dialect may
/// let it be a name: it begins what an `UPDATE` sets.
pub(crate) fn target_alias(p: &mut ParserApi<'_>) -> Parsed {
    let bare = p.at_name_nth(0, NamePosition::Alias)? && !at(p, Keyword::Set)?;
    if eat(p, Keyword::As)? || bare {
        p.define_name(NamePosition::Alias)?;
    }
    Ok(())
}

fn optional_where(p: &mut ParserApi<'_>) -> Parsed {
    if at(p, Keyword::Where)? {
        where_clause(p)?;
    }
    Ok(())
}

pub(crate) fn set_clause(p: &mut ParserApi<'_>, assignment: Part) -> Parsed {
    p.wrap(SyntaxKind::SetClause, |p| {
        expect(p, Keyword::Set)?;
        list(p, |p| p.wrap(SyntaxKind::Assignment, assignment))
    })
}

pub(crate) fn assignment(p: &mut ParserApi<'_>) -> Parsed {
    p.name_path(NamePosition::Column)?;
    p.expect(&Symbol::Eq.into())?;
    default_or_expr(p)
}

pub(crate) fn default_or_expr(p: &mut ParserApi<'_>) -> Parsed {
    if eat(p, Keyword::Default)? {
        return Ok(());
    }
    if p.at_expr()? {
        return p.expr();
    }
    Err(expected_either(
        p,
        Expectation::Expression,
        &[Keyword::Default.into()],
    ))
}

fn values(p: &mut ParserApi<'_>, value: Part) -> Parsed {
    p.wrap(SyntaxKind::ValuesClause, |p| {
        expect(p, Keyword::Values)?;
        list(p, |p| values_row(p, value))
    })
}

fn values_row(p: &mut ParserApi<'_>, value: Part) -> Parsed {
    p.wrap(SyntaxKind::ValuesRow, |p| {
        p.expect(&LPAREN)?;
        list(p, value)?;
        p.expect(&RPAREN)
    })
}

/// `VALUES` with one row, each of whose values is a `value`.
pub(crate) fn one_row(p: &mut ParserApi<'_>, value: Part) -> Parsed {
    p.wrap(SyntaxKind::ValuesClause, |p| {
        expect(p, Keyword::Values)?;
        values_row(p, value)
    })
}

const RETURNING: Terminal = Terminal::Word(word!("RETURNING"));

/// `RETURNING` and its values, if it comes next. It is no SQL:2023 clause, like
/// [`Limit`](super::Limit), and stays here for the same reason.
fn returning(p: &mut ParserApi<'_>) -> Parsed {
    if !p.at(&RETURNING)? {
        return Ok(());
    }
    p.wrap(SyntaxKind::ReturningClause, |p| {
        p.expect(&RETURNING)?;
        list(p, ParserApi::expr)
    })
}
