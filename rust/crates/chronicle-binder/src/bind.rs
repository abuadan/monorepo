//! Binding table references against a catalog.

use chronicle_ast::{
    CreateTable, FromItem, NotChecked, ObjectName, Query, Quote, Statement, TableBody,
};
use chronicle_catalog::{Catalog, Listing, Lookup, ObjectKey, Qualifier, TooManyNameParts};
use chronicle_dialect::Dialect;
use chronicle_source::Span;

use crate::error::{Alternatives, DefaultSchema, SameName};
use crate::suggest::{Similar, same_named, suggest, written_part};
use crate::{BindError, Model, Resolution};

/// Binds the table references of `statements` against `catalog`. Queries, and the queries of
/// `CREATE TABLE ... AS`, make references; every part not analysed yet is kept in
/// [`Model::not_checked`].
/// This does no I/O and never fails: problems are in [`Model::errors`].
pub fn bind(statements: &[Statement], catalog: &dyn Catalog, dialect: &Dialect) -> Model {
    let mut model = Model::new();
    for statement in statements {
        match statement {
            Statement::Query(query) => bind_query(&mut model, query, catalog, dialect),
            Statement::CreateTable(create) => bind_create(&mut model, create, catalog, dialect),
            Statement::NotChecked(part) => model.push_not_checked(part.clone()),
            Statement::Error(_) => {}
        }
    }
    model
}

/// A `CREATE TABLE`: the tables its column list refers to bind like any table reference, and the
/// parts of the column list not analysed yet are kept, all in source order.
fn bind_create(model: &mut Model, create: &CreateTable, catalog: &dyn Catalog, dialect: &Dialect) {
    let mut references: Vec<&ObjectName> = Vec::new();
    let mut parts: Vec<NotChecked> = Vec::new();
    for column in &create.columns {
        references.extend(&column.references);
        parts.extend(column.not_checked.iter().cloned());
    }
    for constraint in &create.constraints {
        references.extend(&constraint.references);
        parts.extend(constraint.not_checked.iter().cloned());
    }
    references.sort_by_key(|name| name.loc.0.range.start());
    for name in references {
        bind_reference(model, name, catalog, dialect);
    }
    match &create.body {
        TableBody::Query(query) => bind_query(model, query, catalog, dialect),
        TableBody::NotChecked(part) => parts.push(part.clone()),
        TableBody::Columns => {}
    }
    parts.sort_by_key(|part| part.loc.0.range.start());
    for part in parts {
        model.push_not_checked(part);
    }
}

fn bind_query(model: &mut Model, query: &Query, catalog: &dyn Catalog, dialect: &Dialect) {
    let mut parts: Vec<NotChecked> = query.select.not_checked.clone();
    for item in &query.select.from {
        match item {
            FromItem::Table(name) => bind_reference(model, name, catalog, dialect),
            FromItem::NotChecked(part) => parts.push(part.clone()),
        }
    }
    parts.sort_by_key(|part| part.loc.0.range.start());
    for part in parts {
        model.push_not_checked(part);
    }
}

fn bind_reference(model: &mut Model, name: &ObjectName, catalog: &dyn Catalog, dialect: &Dialect) {
    let span = name_span(name);
    let written = name.written.clone();
    let key = match ObjectKey::relation(name, dialect) {
        Ok(key) => key,
        Err(too_many) => {
            model.push_error(too_many_error(span, written, &too_many, dialect));
            model.push_reference(name.clone(), span, Resolution::Invalid);
            return;
        }
    };
    let resolution = match catalog.relation(&key) {
        Lookup::Found(info) => Resolution::Definition(model.intern(info)),
        Lookup::Ambiguous(infos) => {
            Resolution::Ambiguous(infos.iter().map(|info| model.intern(info)).collect())
        }
        Lookup::NotFound => {
            model.push_error(unknown_error(span, written, name, &key, catalog, dialect));
            Resolution::NotFound
        }
        Lookup::Unknown(reason) => Resolution::Unknown(reason),
    };
    model.push_reference(name.clone(), span, resolution);
}

fn too_many_error(
    span: Span,
    written: String,
    too_many: &TooManyNameParts,
    dialect: &Dialect,
) -> BindError {
    BindError::too_many_name_parts(
        span,
        written,
        too_many.parts(),
        too_many.allowed(),
        dialect.name(),
    )
}

fn unknown_error(
    span: Span,
    written: String,
    name: &ObjectName,
    key: &ObjectKey,
    catalog: &dyn Catalog,
    dialect: &Dialect,
) -> BindError {
    let candidates = catalog.candidates(key);
    let parts = name.parts.len();
    let mut cannot_be_written = Vec::new();
    let suggestion = match suggest(key, &candidates, parts, dialect) {
        Similar::Written(form) => Some(form),
        Similar::CannotBeWritten(shown) => {
            cannot_be_written.push(shown);
            None
        }
        Similar::Nothing => None,
    };
    let same_name = match catalog.relations() {
        Listing::All(relations) => {
            let found = same_named(key, &relations, dialect);
            for shown in found.cannot_be_written {
                if !cannot_be_written.contains(&shown) {
                    cannot_be_written.push(shown);
                }
            }
            SameName::Listed(found.written)
        }
        Listing::NotListed => SameName::NotListed,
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
        default_schema(name, key, dialect),
    )
}

/// What the dialect's default schema made of a name written without a schema.
fn default_schema(name: &ObjectName, key: &ObjectKey, dialect: &Dialect) -> Option<DefaultSchema> {
    let ObjectKey::Relation {
        schema: Qualifier::Named(schema),
        name: own,
        ..
    } = key
    else {
        return None;
    };
    dialect.default_schema()?;
    (name.parts.len() == 1).then(|| DefaultSchema {
        read_as: format!(
            "{}.{}",
            written_part(schema.as_str(), dialect),
            written_part(own.as_str(), dialect)
        ),
        schema: schema.to_string(),
        dialect: dialect.name().to_owned(),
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
