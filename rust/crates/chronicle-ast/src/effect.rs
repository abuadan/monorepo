//! What a statement does to the database (D23).

use crate::{
    Assignment, DeclaredEffect, Extension, ExtensionStatement, FromItem, Ident, InsertSource,
    MergeWhen, NotChecked, ObjectName, Query, Statement, TableRef, Visit,
};

/// What a statement does. It is read from the statement, not stored beside it, so a rewrite with
/// [`VisitMut`](crate::VisitMut) cannot leave it out of date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect<'a> {
    /// It only reads: a query every part of which is read, or a dialect's statement declared so.
    Read,
    /// It changes rows.
    Write(Write<'a>),
    /// It changes what the database defines: objects, their descriptions (D17), or who may use them.
    /// Nothing about access is stored or computed from it (D15).
    SchemaChange,
    /// It changes how later statements of the session are read, such as where names resolve (D48).
    SessionChange,
    /// It does none of these, such as `COMMIT`.
    None,
    /// What it does is not known. Not the same as [`Effect::None`]: it may do anything.
    Unknown(UnknownEffect),
}

/// Why an [`Effect`] is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnknownEffect {
    /// The statement is not lowered yet, its dialect declares no effect for it, or it is a query
    /// with a part that is not checked, which could write.
    NotChecked,
    /// The statement has a syntax error.
    SyntaxError,
}

/// The rows a statement changes, as far as the parts that are read say.
///
/// A part of the statement that is not checked (its `not_checked`, or one inside its queries) can
/// change more: an `INSERT` with an unread `ON CONFLICT DO UPDATE` also changes rows. So read those
/// parts as well as the kind and the targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Write<'a> {
    /// The tables changed; more than one only for `TRUNCATE` and a dialect's own statements.
    pub targets: Vec<&'a ObjectName>,
    /// What the new values come from.
    pub feeds: Feeds<'a>,
    /// How the rows change.
    pub kind: WriteKind,
}

/// How a statement changes rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WriteKind {
    /// Rows are added.
    Insert,
    /// Rows are changed.
    Update,
    /// Rows are removed.
    Delete,
    /// Rows are added, changed or removed, as each `WHEN` says.
    Merge,
    /// Every row is removed.
    Truncate,
}

/// What feeds the rows a statement writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Feeds<'a> {
    /// Nothing: rows are removed, or take their columns' defaults.
    None,
    /// The rows of a query.
    Query {
        /// The columns written, in the query's order; empty when none are named.
        columns: &'a [Ident],
        /// The query.
        query: &'a Query,
    },
    /// The values of an `UPDATE`.
    Assignments {
        /// Each column with its value.
        assignments: &'a [Assignment],
        /// The tables the values can read, beside the one updated.
        from: &'a [FromItem],
    },
    /// The source of a `MERGE`, through its branches.
    Merge {
        /// The table after `USING`.
        source: &'a TableRef,
        /// The branches, which hold the values written.
        whens: &'a [MergeWhen],
    },
    /// Whatever the parts of a dialect's own statement say.
    Extension(&'a Extension),
}

impl Statement {
    /// What the statement does to the database.
    ///
    /// Each statement has one effect. `CREATE TABLE ... AS` changes the schema; the rows it stores
    /// come from its [`TableBody::Query`](crate::TableBody::Query).
    pub fn effect(&self) -> Effect<'_> {
        let write = |table, feeds, kind| {
            Effect::Write(Write {
                targets: vec![table],
                feeds,
                kind,
            })
        };
        match self {
            Statement::Query(query) => query_effect(query),
            Statement::Insert(insert) => write(
                &insert.target.table,
                match &insert.source {
                    InsertSource::Query(query) => Feeds::Query {
                        columns: &insert.columns,
                        query,
                    },
                    InsertSource::DefaultValues => Feeds::None,
                },
                WriteKind::Insert,
            ),
            Statement::Update(update) => write(
                &update.target.table,
                Feeds::Assignments {
                    assignments: &update.assignments,
                    from: &update.from,
                },
                WriteKind::Update,
            ),
            Statement::Delete(delete) => {
                write(&delete.target.table, Feeds::None, WriteKind::Delete)
            }
            Statement::Merge(merge) => write(
                &merge.target.table,
                Feeds::Merge {
                    source: &merge.source,
                    whens: &merge.whens,
                },
                WriteKind::Merge,
            ),
            Statement::Truncate(truncate) => Effect::Write(Write {
                targets: truncate.tables.iter().collect(),
                feeds: Feeds::None,
                kind: WriteKind::Truncate,
            }),
            Statement::CreateTable(_)
            | Statement::CreateView(_)
            | Statement::CreateSchema(_)
            | Statement::CreateIndex(_)
            | Statement::CreateSequence(_)
            | Statement::CreateFunction(_)
            | Statement::AlterTable(_)
            | Statement::Drop(_)
            | Statement::Grant(_)
            | Statement::Revoke(_)
            | Statement::CreatePolicy(_)
            | Statement::Comment(_) => Effect::SchemaChange,
            Statement::Set(_) | Statement::Use(_) => Effect::SessionChange,
            Statement::Transaction(_) => Effect::None,
            Statement::Extension(statement) => statement.effect(),
            Statement::NotChecked(_) => Effect::Unknown(UnknownEffect::NotChecked),
            Statement::Error(_) => Effect::Unknown(UnknownEffect::SyntaxError),
        }
    }
}

/// A query only reads when all of it is read: a part that is not checked, or an [`Extension`], at
/// any depth, could be a dialect's `INTO table` or a data-modifying CTE.
fn query_effect(query: &Query) -> Effect<'_> {
    #[derive(Default)]
    struct Unread(bool);
    impl Visit for Unread {
        fn visit_not_checked(&mut self, _part: &NotChecked) {
            self.0 = true;
        }

        fn visit_extension(&mut self, _extension: &Extension) {
            self.0 = true;
        }
    }
    let mut unread = Unread::default();
    unread.visit_query(query);
    match unread.0 {
        true => Effect::Unknown(UnknownEffect::NotChecked),
        false => Effect::Read,
    }
}

impl ExtensionStatement {
    fn effect(&self) -> Effect<'_> {
        match &self.effect {
            Some(DeclaredEffect::Read) => Effect::Read,
            Some(DeclaredEffect::Write { targets, kind }) => Effect::Write(Write {
                targets: targets.iter().collect(),
                feeds: Feeds::Extension(&self.extension),
                kind: *kind,
            }),
            Some(DeclaredEffect::SchemaChange) => Effect::SchemaChange,
            Some(DeclaredEffect::SessionChange) => Effect::SessionChange,
            Some(DeclaredEffect::None) => Effect::None,
            None => Effect::Unknown(UnknownEffect::NotChecked),
        }
    }
}
