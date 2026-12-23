//! Schema changes read from the owned AST.

use chronicle_ast::{ObjectName, Statement};
use chronicle_language::NameRules;
use chronicle_source::Span;

use crate::ObjectKey;

/// One change a statement makes to the schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaChange {
    /// A relation is created.
    Create {
        /// The relation's key.
        relation: ObjectKey,
        /// The name as the statement wrote it, spelling and quoting kept; locations are ignored
        /// when comparing.
        written: ObjectName,
        /// The creating statement.
        at: Span,
    },
}

/// The schema changes `statements` make, in order: one [`SchemaChange::Create`] per `CREATE TABLE`
/// whose name makes a key. A name that has none ([`RelationNameError`](crate::RelationNameError)) is skipped here; the binder reports it. This
/// does no I/O.
pub fn schema_changes(statements: &[Statement], rules: &NameRules) -> Vec<SchemaChange> {
    statements
        .iter()
        .filter_map(|statement| match statement {
            Statement::CreateTable(create) => {
                ObjectKey::relation(&create.name, rules)
                    .ok()
                    .map(|relation| SchemaChange::Create {
                        relation,
                        written: create.name.clone(),
                        at: create.loc.0,
                    })
            }
            // The catalog holds only the relations `CREATE TABLE` makes so far (M22, M24).
            Statement::Query(_)
            | Statement::Insert(_)
            | Statement::Update(_)
            | Statement::Delete(_)
            | Statement::Merge(_)
            | Statement::Truncate(_)
            | Statement::CreateView(_)
            | Statement::CreateSchema(_)
            | Statement::CreateIndex(_)
            | Statement::CreateSequence(_)
            | Statement::CreateFunction(_)
            | Statement::AlterTable(_)
            | Statement::Drop(_)
            | Statement::Set(_)
            | Statement::Use(_)
            | Statement::Transaction(_)
            | Statement::Grant(_)
            | Statement::Revoke(_)
            | Statement::CreatePolicy(_)
            | Statement::Comment(_)
            | Statement::Extension(_)
            | Statement::NotChecked(_)
            | Statement::Error(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Name, ObjectKey, Qualifier};
    use chronicle_ast::lower;
    use chronicle_source::{FileId, SourceMap};

    /// The id of a file. Which one does not matter: lowering only copies it into spans.
    fn a_file() -> FileId {
        SourceMap::new().add("test.sql", "").unwrap()
    }

    #[test]
    fn schema_changes_turn_create_table_into_create() {
        let postgres = chronicle_dialects::postgres::dialect();
        let parse = chronicle_authoring::parse("CREATE TABLE orders (id int)", &postgres);
        let statements = lower(&parse, postgres.name_rules(), a_file());
        let at = match &statements[0] {
            chronicle_ast::Statement::CreateTable(create) => create.loc.0,
            other => panic!("not a create table: {other:?}"),
        };
        assert_eq!(
            schema_changes(&statements, postgres.name_rules()),
            [SchemaChange::Create {
                relation: ObjectKey::Relation {
                    catalog: Qualifier::SessionDefault,
                    schema: Qualifier::Named(Name::new("public")),
                    name: Name::new("orders"),
                },
                written: match &statements[0] {
                    chronicle_ast::Statement::CreateTable(create) => create.name.clone(),
                    other => panic!("not a create table: {other:?}"),
                },
                at,
            }]
        );
    }

    #[test]
    fn names_with_too_many_parts_and_other_statements_make_no_change() {
        let postgres = chronicle_dialects::postgres::dialect();
        let sql = "CREATE TABLE a.b.c.d (id int); SELECT 1; CREATE TABLE";
        let statements = lower(
            &chronicle_authoring::parse(sql, &postgres),
            postgres.name_rules(),
            a_file(),
        );
        assert_eq!(schema_changes(&statements, postgres.name_rules()), []);
    }
}
