//! Binding table references against a catalog.

use std::cell::OnceCell;

use chronicle_ast::{
    Clause, ColumnConstraint, ColumnConstraintKind, ColumnDef, CreateTable, Extension, FromItem,
    Join, JoinCondition, Loc, Located, NotChecked, NotCheckedReason, ObjectName, Query, QueryBody,
    Quote, References, Select, Statement, StatementKind, TableBody, TableConstraint,
    TableConstraintKind, TableRef, TableSource, Values, Visit,
};
use chronicle_catalog::{Catalog, Listing, Lookup, ObjectKey, Qualifier, RelationNameError};
use chronicle_language::{DialectLabel, NameRules, Words};
use chronicle_source::Span;

use crate::error::{Alternatives, DefaultSchema, SameName};
use crate::suggest::{Similar, Tables, Writing, same_named, suggest, written_part};
use crate::{BindError, Model, ReportedPart, Resolution};

/// Binds the table references of `statements` against `catalog`. Queries, and the queries of
/// `CREATE TABLE ... AS`, make references; every part not analysed yet is kept in
/// [`Model::not_checked`].
/// This does no I/O and never fails: problems are in [`Model::errors`].
///
/// It reads only the parts of the dialect binding needs (D21): its `names` rules and `words`, to
/// key names and write suggestions, and its `label`, to name it in messages.
pub fn bind(
    statements: &[Statement],
    catalog: &dyn Catalog,
    names: &NameRules,
    words: &Words,
    label: &DialectLabel,
) -> Model {
    let language = Parts {
        writing: Writing { names, words },
        label,
    };
    let language = &language;
    let catalog = &Known {
        catalog,
        listed: OnceCell::new(),
    };
    let mut model = Model::new();
    for statement in statements {
        use StatementKind as Kind;
        let (kind, loc) = match statement {
            Statement::Query(query) => {
                bind_query(&mut model, query, catalog, language);
                continue;
            }
            Statement::CreateTable(create) => {
                bind_create(&mut model, create, catalog, language);
                continue;
            }
            Statement::CreateView(create) => {
                model.push_not_checked(ReportedPart {
                    reason: NotCheckedReason::View,
                    span: create.loc.0,
                });
                continue;
            }
            Statement::Extension(statement) => {
                model.push_not_checked(extension_part(&statement.extension));
                continue;
            }
            Statement::NotChecked(part) => {
                model.push_not_checked(part.into());
                continue;
            }
            Statement::Error(_) => continue,
            Statement::Insert(insert) => (Kind::Insert, &insert.loc),
            Statement::Update(update) => (Kind::Update, &update.loc),
            Statement::Delete(delete) => (Kind::Delete, &delete.loc),
            Statement::Merge(merge) => (Kind::Merge, &merge.loc),
            Statement::Truncate(truncate) => (Kind::Truncate, &truncate.loc),
            Statement::CreateSchema(create) => (Kind::CreateSchema, &create.loc),
            Statement::CreateIndex(create) => (Kind::CreateIndex, &create.loc),
            Statement::CreateSequence(create) => (Kind::CreateSequence, &create.loc),
            Statement::CreateFunction(create) => (Kind::CreateFunction, &create.loc),
            Statement::AlterTable(alter) => (Kind::Alter, &alter.loc),
            Statement::Drop(drop) => (Kind::Drop, &drop.loc),
            Statement::Set(set) => (Kind::Set, &set.loc),
            Statement::Use(node) => (Kind::Use, &node.loc),
            Statement::Transaction(transaction) => (Kind::Transaction, &transaction.loc),
            Statement::Grant(grant) => (Kind::Grant, &grant.loc),
            Statement::Revoke(revoke) => (Kind::Revoke, &revoke.loc),
            Statement::CreatePolicy(create) => (Kind::CreatePolicy, &create.loc),
            Statement::Comment(comment) => (Kind::Comment, &comment.loc),
        };
        // Nothing in the statement is bound yet, so it is one part (M22).
        model.push_not_checked(ReportedPart {
            reason: NotCheckedReason::StatementKind(kind),
            span: loc.0,
        });
    }
    model
}

fn extension_part(extension: &Extension) -> ReportedPart {
    ReportedPart {
        reason: NotCheckedReason::Extension {
            construct: extension.construct.clone(),
        },
        span: extension.loc.0,
    }
}

/// The parts of the dialect binding reads.
struct Parts<'a> {
    writing: Writing<'a>,
    label: &'a DialectLabel,
}

/// The catalog, with the tables it lists indexed for looking up similar names.
struct Known<'c> {
    catalog: &'c dyn Catalog,
    /// Read at the first unknown table. `None` if the catalog does not list its tables.
    listed: OnceCell<Option<Tables<'c>>>,
}

impl<'c> Known<'c> {
    fn listed(&self) -> Option<&Tables<'c>> {
        self.listed
            .get_or_init(|| match self.catalog.relations() {
                Listing::All(relations) => Some(Tables::new(relations)),
                Listing::NotListed => None,
            })
            .as_ref()
    }
}

/// A `CREATE TABLE`: its own name is checked, the tables its column list refers to bind like any
/// table reference, and the parts of the column list not analysed yet are kept, all in source order.
fn bind_create(model: &mut Model, create: &CreateTable, catalog: &Known<'_>, language: &Parts<'_>) {
    let CreateTable {
        or_replace: _,
        temporary: _,
        if_not_exists: _,
        name,
        body,
        columns,
        constraints,
        not_checked,
        loc: _,
    } = create;
    // The catalog skips a name it cannot key, so it is reported here.
    if let Err(error) = ObjectKey::relation(name, language.writing.names) {
        model.push_error(name_error(name, error, language));
    }
    let mut list = ColumnList::default();
    for column in columns {
        list.column(column);
    }
    for constraint in constraints {
        list.table_constraint(constraint);
    }
    list.parts(not_checked);
    let ColumnList {
        mut references,
        mut parts,
    } = list;
    references.sort_by_key(|name| name.loc.0.range.start());
    for name in references {
        bind_reference(model, name, catalog, language);
    }
    match body {
        TableBody::Query(query) => bind_query(model, query, catalog, language),
        TableBody::Columns => {}
    }
    parts.sort_by_key(|part| part.span.range.start());
    for part in parts {
        model.push_not_checked(part);
    }
}

/// What a column list holds for binding: the tables its constraints refer to, and every part binding
/// does not analyse yet. The plain constraints (`NOT NULL`, `PRIMARY KEY`, ...), the types and the
/// names have nothing to check until M23.
#[derive(Default)]
struct ColumnList<'a> {
    references: Vec<&'a ObjectName>,
    parts: Vec<ReportedPart>,
}

impl<'a> ColumnList<'a> {
    fn parts(&mut self, parts: &[NotChecked]) {
        self.parts.extend(parts.iter().map(ReportedPart::from));
    }

    fn expression(&mut self, loc: &Loc) {
        self.parts.push(ReportedPart {
            reason: NotCheckedReason::ColumnExpression,
            span: loc.0,
        });
    }

    fn references(&mut self, references: &'a References) {
        let References { table, columns: _ } = references;
        self.references.push(table);
    }

    fn column(&mut self, column: &'a ColumnDef) {
        let ColumnDef {
            name: _,
            data_type: _,
            constraints,
            not_checked,
            loc: _,
        } = column;
        for constraint in constraints {
            let ColumnConstraint {
                name: _,
                kind,
                not_checked,
                loc: _,
            } = constraint;
            match kind {
                ColumnConstraintKind::NotNull
                | ColumnConstraintKind::Null
                | ColumnConstraintKind::PrimaryKey
                | ColumnConstraintKind::Unique => {}
                ColumnConstraintKind::Default(Located { value: _, loc })
                | ColumnConstraintKind::Check(Located { value: _, loc }) => self.expression(loc),
                ColumnConstraintKind::References(references) => self.references(references),
                ColumnConstraintKind::NotChecked(part) => self.parts.push(part.into()),
            }
            self.parts(not_checked);
        }
        self.parts(not_checked);
    }

    fn table_constraint(&mut self, constraint: &'a TableConstraint) {
        let TableConstraint {
            name: _,
            kind,
            not_checked,
            loc: _,
        } = constraint;
        match kind {
            TableConstraintKind::PrimaryKey(_) | TableConstraintKind::Unique(_) => {}
            TableConstraintKind::ForeignKey {
                columns: _,
                references,
            } => self.references(references),
            TableConstraintKind::Check(Located { value: _, loc }) => self.expression(loc),
            TableConstraintKind::NotChecked(part) => self.parts.push(part.into()),
        }
        self.parts(not_checked);
    }
}

fn bind_query(model: &mut Model, query: &Query, catalog: &Known<'_>, language: &Parts<'_>) {
    let mut found = Found::default();
    found.query(query);
    found.tables.sort_by_key(|name| name.loc.0.range.start());
    for name in found.tables {
        bind_reference(model, name, catalog, language);
    }
    // Stable, so a clause comes before a subquery that starts where it does.
    found.parts.sort_by_key(|part| part.span.range.start());
    for part in found.parts {
        model.push_not_checked(part);
    }
}

/// What a query holds for binding: the tables to bind, and every part binding does not analyse yet.
///
/// The owned AST has a place for every part, so what is not analysed is decided here, not in
/// lowering. Each type is taken apart field by field, without `..`, so a clause added to the AST
/// does not compile until it is bound or reported. A clause that a slice of M22 binds stops being
/// reported here.
#[derive(Default)]
struct Found<'a> {
    tables: Vec<&'a ObjectName>,
    parts: Vec<ReportedPart>,
}

impl<'a> Found<'a> {
    fn not_checked(&mut self, reason: NotCheckedReason, loc: &Loc) {
        self.parts.push(ReportedPart {
            reason,
            span: loc.0,
        });
    }

    /// Reports `clause`, and separately each outermost subquery and each part lowering kept as not
    /// checked in what `visit` shows of the clause.
    fn clause(&mut self, clause: Clause, loc: &Loc, visit: impl FnOnce(&mut Inside<'_>)) {
        self.not_checked(NotCheckedReason::Clause(clause), loc);
        visit(&mut Inside(&mut self.parts));
    }

    fn query(&mut self, query: &'a Query) {
        let Query {
            with,
            body,
            order_by,
            limit,
            fetch,
            loc,
        } = query;
        // A CTE's name would read as an unknown table, so nothing in the query binds until M22-06.
        if with.is_some() {
            return self.not_checked(NotCheckedReason::WithClause, loc);
        }
        match body {
            QueryBody::Select(select) => self.select(select),
            QueryBody::Query(inner) => self.query(inner),
            QueryBody::Values(values) => self.values(values),
            // `TABLE t` is `SELECT * FROM t`: the table binds, and its columns are not listed yet.
            QueryBody::Table(name) => {
                self.not_checked(NotCheckedReason::Clause(Clause::SelectList), &name.loc);
                self.tables.push(name);
            }
            QueryBody::NotChecked(part) => self.parts.push(part.into()),
            QueryBody::SetOperation(_) => {
                return self.not_checked(NotCheckedReason::SetOperation, loc);
            }
        }
        if let Some(Located { value: items, loc }) = order_by {
            self.clause(Clause::OrderBy, loc, |inside| {
                items.iter().for_each(|item| inside.visit_sort_item(item));
            });
        }
        if let Some(limit) = limit {
            self.clause(Clause::Limit, &limit.loc, |inside| {
                inside.visit_limit(limit)
            });
        }
        if let Some(fetch) = fetch {
            self.clause(Clause::Fetch, &fetch.loc, |inside| {
                inside.visit_fetch(fetch)
            });
        }
    }

    fn values(&mut self, values: &Values) {
        self.not_checked(NotCheckedReason::Values, &values.loc);
        Inside(&mut self.parts).visit_values(values);
    }

    fn select(&mut self, select: &'a Select) {
        let Select {
            quantifier,
            items,
            from,
            where_clause,
            group_by,
            having,
            windows,
            qualify,
            extensions,
            not_checked,
            loc: _,
        } = select;
        if let Some(Located { value: _, loc }) = quantifier {
            self.not_checked(NotCheckedReason::Clause(Clause::Quantifier), loc);
        }
        self.clause(Clause::SelectList, &items.loc, |inside| {
            items
                .value
                .iter()
                .for_each(|item| inside.visit_select_item(item));
        });
        for FromItem { table, joins } in from {
            self.table(table, AliasReport::OnItsOwn);
            for join in joins {
                self.join(join);
            }
        }
        for (clause, condition) in [
            (Clause::Where, where_clause),
            (Clause::Having, having),
            (Clause::Qualify, qualify),
        ] {
            if let Some(Located { value, loc }) = condition {
                self.clause(clause, loc, |inside| inside.visit_expr(value));
            }
        }
        if let Some(Located { value: keys, loc }) = group_by {
            self.clause(Clause::GroupBy, loc, |inside| {
                keys.iter().for_each(|key| inside.visit_expr(key));
            });
        }
        if let Some(Located { value, loc }) = windows {
            self.clause(Clause::Window, loc, |inside| {
                value
                    .iter()
                    .for_each(|window| inside.visit_named_window(window));
            });
        }
        self.parts.extend(extensions.iter().map(extension_part));
        self.parts
            .extend(not_checked.iter().map(ReportedPart::from));
    }

    fn join(&mut self, join: &'a Join) {
        let Join {
            natural: _,
            kind: _,
            table,
            condition,
            loc,
        } = join;
        self.clause(Clause::Join, loc, |inside| match condition {
            Some(JoinCondition::On(condition)) => inside.visit_expr(condition),
            Some(JoinCondition::Using(_)) | None => {}
        });
        self.table(table, AliasReport::WithItsJoin);
    }

    fn table(&mut self, table: &'a TableRef, report: AliasReport) {
        let TableRef {
            lateral,
            source,
            alias,
            loc,
        } = table;
        if *lateral {
            self.not_checked(NotCheckedReason::Clause(Clause::Lateral), loc);
        }
        match source {
            TableSource::Name(name) => self.tables.push(name),
            TableSource::Subquery(query) => {
                self.not_checked(NotCheckedReason::SubqueryInFrom, &query.loc);
            }
            TableSource::NotChecked(part) => self.parts.push(part.into()),
        }
        if let (Some(alias), AliasReport::OnItsOwn) = (alias, report) {
            self.not_checked(NotCheckedReason::Clause(Clause::TableAlias), &alias.loc);
        }
    }
}

/// Which part a table's alias is reported in.
enum AliasReport {
    /// A part of its own.
    OnItsOwn,
    /// The join that reads the table, which covers the alias.
    WithItsJoin,
}

/// Collects the parts inside a clause that are reported beside it.
struct Inside<'p>(&'p mut Vec<ReportedPart>);

impl Visit for Inside<'_> {
    /// Only the outermost subquery is reported: it covers everything in it.
    fn visit_query(&mut self, query: &Query) {
        self.0.push(ReportedPart {
            reason: NotCheckedReason::SubqueryInExpression,
            span: query.loc.0,
        });
    }

    fn visit_not_checked(&mut self, part: &NotChecked) {
        self.0.push(part.into());
    }
}

fn bind_reference(model: &mut Model, name: &ObjectName, catalog: &Known<'_>, language: &Parts<'_>) {
    let span = name_span(name);
    let written = name.written.clone();
    let key = match ObjectKey::relation(name, language.writing.names) {
        Ok(key) => key,
        Err(error) => {
            model.push_error(name_error(name, error, language));
            model.push_reference(name.clone(), span, Resolution::Invalid);
            return;
        }
    };
    let resolution = match catalog.catalog.relation(&key) {
        Lookup::Found(info) => Resolution::Definition(model.intern(info)),
        Lookup::Ambiguous(infos) => {
            Resolution::Ambiguous(infos.iter().map(|info| model.intern(info)).collect())
        }
        Lookup::NotFound => {
            model.push_error(unknown_error(span, written, name, &key, catalog, language));
            Resolution::NotFound
        }
        Lookup::Unknown(reason) => Resolution::Unknown(reason),
    };
    model.push_reference(name.clone(), span, resolution);
}

/// The error of a name that has no key.
fn name_error(name: &ObjectName, error: RelationNameError, language: &Parts<'_>) -> BindError {
    let (span, written) = (name_span(name), name.written.clone());
    match error {
        RelationNameError::TooManyParts { parts, allowed } => {
            BindError::too_many_name_parts(span, written, parts, allowed, language.label)
        }
        RelationNameError::EmptyPart => BindError::empty_name_part(span, written),
    }
}

fn unknown_error(
    span: Span,
    written: String,
    name: &ObjectName,
    key: &ObjectKey,
    catalog: &Known<'_>,
    language: &Parts<'_>,
) -> BindError {
    let parts = name.parts.len();
    let mut cannot_be_written = Vec::new();
    let listed = catalog.listed();
    let similar = match listed {
        Some(tables) => suggest(key, tables, parts, language.writing),
        None => {
            let near = Tables::new(catalog.catalog.candidates(key));
            suggest(key, &near, parts, language.writing)
        }
    };
    let suggestion = match similar {
        Similar::Written(form) => Some(form),
        Similar::CannotBeWritten(shown) => {
            cannot_be_written.push(shown);
            None
        }
        Similar::Nothing => None,
    };
    let same_name = match listed {
        Some(tables) => {
            let found = same_named(key, tables, language.writing);
            for shown in found.cannot_be_written {
                if !cannot_be_written.contains(&shown) {
                    cannot_be_written.push(shown);
                }
            }
            SameName::Listed(found.written)
        }
        None => SameName::NotListed,
    };
    let last_part = name
        .parts
        .last()
        .map_or_else(String::new, |part| match part.quote {
            Quote::Unquoted => part.value.clone(),
            Quote::Delimited(quote) => quote.quote(&part.value),
        });
    BindError::unknown_table(
        span,
        written,
        Alternatives {
            suggestion,
            cannot_be_written,
            same_name,
            last_part,
        },
        default_schema(name, key, language),
    )
}

/// What the dialect's default schema made of a name written without a schema.
fn default_schema(
    name: &ObjectName,
    key: &ObjectKey,
    language: &Parts<'_>,
) -> Option<DefaultSchema> {
    let ObjectKey::Relation {
        schema: Qualifier::Named(schema),
        name: own,
        ..
    } = key
    else {
        return None;
    };
    language.writing.names.default_schema()?;
    (name.parts.len() == 1).then(|| DefaultSchema {
        read_as: format!(
            "{}.{}",
            written_part(schema.as_str(), language.writing),
            written_part(own.as_str(), language.writing)
        ),
        schema: schema.to_string(),
        dialect: language.label.to_string(),
    })
}

/// From the first part's start to the last part's end.
fn name_span(name: &ObjectName) -> Span {
    match (name.parts.first(), name.parts.last()) {
        (Some(first), Some(last)) => Span {
            file: first.loc.0.file,
            range: first.loc.0.range.cover(last.loc.0.range),
        },
        (None, _) | (_, None) => name.loc.0,
    }
}
