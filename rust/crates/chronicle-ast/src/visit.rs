//! Visitors over the owned AST: [`Visit`] reads it, [`VisitMut`] rewrites it.
//!
//! Both have one method per type, and each method's default walks on into the value's parts, in
//! source order, with the function of the same name in [`walk`] or [`walk_mut`]. Override the
//! methods you need; call the walk function in an override to go on below that value.
//!
//! The walks take every value apart field by field, without `..`, so a field added to the AST
//! does not compile until the walks visit it. They recurse as deep as the AST nests, which the
//! parser's nesting limit bounds.
//!
//! ```
//! use chronicle_ast::{Ident, ObjectName, Visit, VisitMut};
//!
//! /// Renames every column.
//! struct Rename;
//!
//! impl VisitMut for Rename {
//!     fn visit_column(&mut self, column: &mut ObjectName) {
//!         column.name.value.push_str("_v2");
//!     }
//! }
//!
//! /// Collects every column's own name.
//! struct Columns(Vec<String>);
//!
//! impl Visit for Columns {
//!     fn visit_column(&mut self, column: &ObjectName) {
//!         self.0.push(column.name.value.clone());
//!     }
//! }
//! ```

use crate::{
    Access, AlterAction, AlterTable, Arg, Assignment, Call, CallPart, ColumnConstraint,
    ColumnConstraintKind, ColumnDef, Comment, CreateFunction, CreateIndex, CreatePolicy,
    CreateSchema, CreateSequence, CreateTable, CreateView, Cte, DeclaredEffect, Delete, Drop, Expr,
    ExprKind, Extension, ExtensionPart, ExtensionStatement, Fetch, FetchCount, FetchFirst,
    FrameBound, FromItem, FunctionParameter, FunctionReturns, Grant, Grantee, Ident, InSet, Insert,
    InsertSource, Join, JoinCondition, Limit, Link, Literal, Located, Merge, MergeAction,
    MergeInsertSource, MergeWhen, NamedWindow, NotChecked, ObjectKind, ObjectName, ObjectRef, Over,
    Privilege, PrivilegeTarget, Privileges, Query, QueryBody, References, Replacement, Revoke,
    RowRange, Select, SelectItem, SelectQuantifier, Set, SetValue, SortItem, Statement,
    StructField, TableBody, TableConstraint, TableConstraintKind, TableRef, TableSource,
    Transaction, TransactionAction, Truncate, TypeName, Update, Use, ValueOrDefault, Values,
    WhenBranch, Wildcard, WindowFrame, WindowSpec, With, WriteTarget,
};

use chronicle_syntax::with_room;

/// Declares a visitor trait and its walk functions. The two visitors differ only in whether they
/// borrow the AST mutably, so one body serves both and they cannot drift apart.
macro_rules! visitor {
    (
        $(#[$trait_doc:meta])* trait $Visitor:ident;
        $(#[$walk_doc:meta])* mod $walk:ident;
        borrow: [$($borrow:tt)+];
    ) => {
        $(#[$trait_doc])*
        pub trait $Visitor {
            /// A statement.
            fn visit_statement(&mut self, statement: $($borrow)+ Statement) {
                $walk::statement(self, statement);
            }
            /// A `CREATE TABLE`.
            fn visit_create_table(&mut self, create: $($borrow)+ CreateTable) {
                $walk::create_table(self, create);
            }
            /// An `INSERT`.
            fn visit_insert(&mut self, insert: $($borrow)+ Insert) {
                $walk::insert(self, insert);
            }
            /// An `UPDATE`.
            fn visit_update(&mut self, update: $($borrow)+ Update) {
                $walk::update(self, update);
            }
            /// A `DELETE`.
            fn visit_delete(&mut self, delete: $($borrow)+ Delete) {
                $walk::delete(self, delete);
            }
            /// A `MERGE`.
            fn visit_merge(&mut self, merge: $($borrow)+ Merge) {
                $walk::merge(self, merge);
            }
            /// A `WHEN` branch of a `MERGE`.
            fn visit_merge_when(&mut self, when: $($borrow)+ MergeWhen) {
                $walk::merge_when(self, when);
            }
            /// The table a statement changes, with its alias.
            fn visit_write_target(&mut self, target: $($borrow)+ WriteTarget) {
                $walk::write_target(self, target);
            }
            /// An assignment of a `SET` clause.
            fn visit_assignment(&mut self, assignment: $($borrow)+ Assignment) {
                $walk::assignment(self, assignment);
            }
            /// The rows of `VALUES`.
            fn visit_values(&mut self, values: $($borrow)+ Values) {
                $walk::values(self, values);
            }
            /// A `TRUNCATE`.
            fn visit_truncate(&mut self, truncate: $($borrow)+ Truncate) {
                $walk::truncate(self, truncate);
            }
            /// A `CREATE VIEW`.
            fn visit_create_view(&mut self, create: $($borrow)+ CreateView) {
                $walk::create_view(self, create);
            }
            /// A `CREATE SCHEMA`.
            fn visit_create_schema(&mut self, create: $($borrow)+ CreateSchema) {
                $walk::create_schema(self, create);
            }
            /// A `CREATE INDEX`.
            fn visit_create_index(&mut self, create: $($borrow)+ CreateIndex) {
                $walk::create_index(self, create);
            }
            /// A `CREATE SEQUENCE`.
            fn visit_create_sequence(&mut self, create: $($borrow)+ CreateSequence) {
                $walk::create_sequence(self, create);
            }
            /// A `CREATE FUNCTION`.
            fn visit_create_function(&mut self, create: $($borrow)+ CreateFunction) {
                $walk::create_function(self, create);
            }
            /// A parameter of a `CREATE FUNCTION`.
            fn visit_function_parameter(&mut self, parameter: $($borrow)+ FunctionParameter) {
                $walk::function_parameter(self, parameter);
            }
            /// An `ALTER TABLE`.
            fn visit_alter_table(&mut self, alter: $($borrow)+ AlterTable) {
                $walk::alter_table(self, alter);
            }
            /// An action of an `ALTER TABLE`.
            fn visit_alter_action(&mut self, action: $($borrow)+ AlterAction) {
                $walk::alter_action(self, action);
            }
            /// A `DROP`.
            fn visit_drop(&mut self, drop: $($borrow)+ Drop) {
                $walk::drop(self, drop);
            }
            /// A `SET` of a session setting.
            fn visit_set(&mut self, set: $($borrow)+ Set) {
                $walk::set(self, set);
            }
            /// A `USE`.
            fn visit_use(&mut self, node: $($borrow)+ Use) {
                $walk::use_statement(self, node);
            }
            /// A transaction control statement.
            fn visit_transaction(&mut self, transaction: $($borrow)+ Transaction) {
                $walk::transaction(self, transaction);
            }
            /// A `GRANT`.
            fn visit_grant(&mut self, grant: $($borrow)+ Grant) {
                $walk::grant(self, grant);
            }
            /// A `REVOKE`.
            fn visit_revoke(&mut self, revoke: $($borrow)+ Revoke) {
                $walk::revoke(self, revoke);
            }
            /// What a `GRANT` gives or a `REVOKE` takes.
            fn visit_access(&mut self, access: $($borrow)+ Access) {
                $walk::access(self, access);
            }
            /// Who access is about.
            fn visit_grantee(&mut self, grantee: $($borrow)+ Grantee) {
                $walk::grantee(self, grantee);
            }
            /// A `CREATE POLICY`.
            fn visit_create_policy(&mut self, create: $($borrow)+ CreatePolicy) {
                $walk::create_policy(self, create);
            }
            /// A `COMMENT ON`.
            fn visit_comment(&mut self, comment: $($borrow)+ Comment) {
                $walk::comment(self, comment);
            }
            /// An object named with its kind.
            fn visit_object_ref(&mut self, object: $($borrow)+ ObjectRef) {
                $walk::object_ref(self, object);
            }
            /// A statement only the dialect has.
            fn visit_extension_statement(&mut self, statement: $($borrow)+ ExtensionStatement) {
                $walk::extension_statement(self, statement);
            }
            /// Dialect syntax with no core construct: a statement or a clause.
            fn visit_extension(&mut self, extension: $($borrow)+ Extension) {
                $walk::extension(self, extension);
            }
            /// A constraint written on a column.
            fn visit_column_constraint(&mut self, constraint: $($borrow)+ ColumnConstraint) {
                $walk::column_constraint(self, constraint);
            }
            /// What a constraint refers to.
            fn visit_references(&mut self, references: $($borrow)+ References) {
                $walk::references(self, references);
            }
            /// A column of a column list.
            fn visit_column_def(&mut self, column: $($borrow)+ ColumnDef) {
                $walk::column_def(self, column);
            }
            /// A constraint of a table, beside its columns.
            fn visit_table_constraint(&mut self, constraint: $($borrow)+ TableConstraint) {
                $walk::table_constraint(self, constraint);
            }
            /// A query, subqueries included.
            fn visit_query(&mut self, query: $($borrow)+ Query) {
                $walk::query(self, query);
            }
            /// What a query, or an operand of a set operation, is made of.
            fn visit_query_body(&mut self, body: $($borrow)+ QueryBody) {
                $walk::query_body(self, body);
            }
            /// A `WITH` clause.
            fn visit_with(&mut self, with: $($borrow)+ With) {
                $walk::with(self, with);
            }
            /// A common table expression.
            fn visit_cte(&mut self, cte: $($borrow)+ Cte) {
                $walk::cte(self, cte);
            }
            /// A `SELECT`.
            fn visit_select(&mut self, select: $($borrow)+ Select) {
                $walk::select(self, select);
            }
            /// An item of a select list.
            fn visit_select_item(&mut self, item: $($borrow)+ SelectItem) {
                $walk::select_item(self, item);
            }
            /// `*`, in a select list or a call.
            fn visit_wildcard(&mut self, wildcard: $($borrow)+ Wildcard) {
                $walk::wildcard(self, wildcard);
            }
            /// An item of `FROM`, with its joins.
            fn visit_from_item(&mut self, item: $($borrow)+ FromItem) {
                $walk::from_item(self, item);
            }
            /// A table in `FROM` or after `JOIN`.
            fn visit_table_ref(&mut self, table: $($borrow)+ TableRef) {
                $walk::table_ref(self, table);
            }
            /// A join.
            fn visit_join(&mut self, join: $($borrow)+ Join) {
                $walk::join(self, join);
            }
            /// A window that `WINDOW` names.
            fn visit_named_window(&mut self, window: $($borrow)+ NamedWindow) {
                $walk::named_window(self, window);
            }
            /// A window's definition.
            fn visit_window_spec(&mut self, spec: $($borrow)+ WindowSpec) {
                $walk::window_spec(self, spec);
            }
            /// A window's frame.
            fn visit_window_frame(&mut self, frame: $($borrow)+ WindowFrame) {
                $walk::window_frame(self, frame);
            }
            /// A key of an `ORDER BY`.
            fn visit_sort_item(&mut self, item: $($borrow)+ SortItem) {
                $walk::sort_item(self, item);
            }
            /// `LIMIT` and `OFFSET`.
            fn visit_limit(&mut self, limit: $($borrow)+ Limit) {
                $walk::limit(self, limit);
            }
            /// `OFFSET ... ROWS` and `FETCH FIRST ... ROWS`.
            fn visit_fetch(&mut self, fetch: $($borrow)+ Fetch) {
                $walk::fetch(self, fetch);
            }
            /// An expression.
            fn visit_expr(&mut self, expr: $($borrow)+ Expr) {
                $walk::expr(self, expr);
            }
            /// A function call, over a window or not. A call without brackets, `CURRENT_DATE`, does
            /// not reach it: that is an [`ExprKind::BareCall`], seen in `visit_expr`.
            fn visit_call(&mut self, call: $($borrow)+ Call) {
                $walk::call(self, call);
            }
            /// A number, a string or a parameter. `NULL`, `TRUE` and `FALSE` do not reach it: they
            /// are an [`ExprKind::Null`] or [`ExprKind::Boolean`], seen in `visit_expr`.
            fn visit_literal(&mut self, _literal: $($borrow)+ Literal) {}
            /// A data type: a cast's, a column's or a function's.
            fn visit_type_name(&mut self, _data_type: $($borrow)+ TypeName) {}
            /// A column in an expression, `a` or `t.a`, one assigned to, or one a statement such as
            /// `COMMENT ON COLUMN` names. Where only a single name can be written,
            /// `visit_column_name` is called instead.
            fn visit_column(&mut self, column: $($borrow)+ ObjectName) {
                $walk::object_name(self, column);
            }
            /// A reference to a column where only a single name can be written: `USING (a)`, a
            /// wildcard's `EXCEPT (a)` and `REPLACE (... AS a)`, the columns of an `INSERT`, a
            /// constraint or a privilege, and a column that `ALTER TABLE` drops, renames or changes.
            fn visit_column_name(&mut self, column: $($borrow)+ Ident) {
                self.visit_ident(column);
            }
            /// The name of a table or a view: one read, written, created, altered or dropped, one a
            /// constraint refers to, or the qualifier of `t.*`.
            fn visit_table_name(&mut self, table: $($borrow)+ ObjectName) {
                $walk::object_name(self, table);
            }
            /// The name of a function.
            fn visit_function_name(&mut self, function: $($borrow)+ ObjectName) {
                $walk::object_name(self, function);
            }
            /// The name of anything else: a schema, an index, a sequence, a session setting or an
            /// object of a kind only the dialect has.
            fn visit_object_name(&mut self, object: $($borrow)+ ObjectName) {
                $walk::object_name(self, object);
            }
            /// One part of a name, or a name on its own: one a query or a table defines (an alias, a
            /// CTE, a window, a column, a constraint), a role, a savepoint or a language.
            fn visit_ident(&mut self, _ident: $($borrow)+ Ident) {}
            /// A part that is not analysed.
            fn visit_not_checked(&mut self, _part: $($borrow)+ NotChecked) {}
        }

        $(#[$walk_doc])*
        pub mod $walk {
            use super::*;

            /// The parts of a statement.
            pub fn statement<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Statement) {
                match node {
                    Statement::Query(node) => v.visit_query(node),
                    Statement::Insert(node) => v.visit_insert(node),
                    Statement::Update(node) => v.visit_update(node),
                    Statement::Delete(node) => v.visit_delete(node),
                    Statement::Merge(node) => v.visit_merge(node),
                    Statement::Truncate(node) => v.visit_truncate(node),
                    Statement::CreateTable(node) => v.visit_create_table(node),
                    Statement::CreateView(node) => v.visit_create_view(node),
                    Statement::CreateSchema(node) => v.visit_create_schema(node),
                    Statement::CreateIndex(node) => v.visit_create_index(node),
                    Statement::CreateSequence(node) => v.visit_create_sequence(node),
                    Statement::CreateFunction(node) => v.visit_create_function(node),
                    Statement::AlterTable(node) => v.visit_alter_table(node),
                    Statement::Drop(node) => v.visit_drop(node),
                    Statement::Set(node) => v.visit_set(node),
                    Statement::Use(node) => v.visit_use(node),
                    Statement::Transaction(node) => v.visit_transaction(node),
                    Statement::Grant(node) => v.visit_grant(node),
                    Statement::Revoke(node) => v.visit_revoke(node),
                    Statement::CreatePolicy(node) => v.visit_create_policy(node),
                    Statement::Comment(node) => v.visit_comment(node),
                    Statement::Extension(node) => v.visit_extension_statement(node),
                    Statement::NotChecked(node) => v.visit_not_checked(node),
                    Statement::Error(_) => {}
                }
            }

            /// The parts of an `INSERT`.
            pub fn insert<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Insert) {
                let Insert { target, columns, source, returning, not_checked, loc: _ } = node;
                v.visit_write_target(target);
                for column in columns {
                    v.visit_column_name(column);
                }
                match source {
                    InsertSource::Query(query) => v.visit_query(query),
                    InsertSource::DefaultValues => {}
                }
                if let Some(Located { value: items, loc: _ }) = returning {
                    for item in items {
                        v.visit_select_item(item);
                    }
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of an `UPDATE`.
            pub fn update<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Update) {
                let Update {
                    target,
                    assignments,
                    from,
                    where_clause,
                    returning,
                    not_checked,
                    loc: _,
                } = node;
                v.visit_write_target(target);
                for assignment in assignments {
                    v.visit_assignment(assignment);
                }
                for item in from {
                    v.visit_from_item(item);
                }
                if let Some(Located { value, loc: _ }) = where_clause {
                    v.visit_expr(value);
                }
                if let Some(Located { value: items, loc: _ }) = returning {
                    for item in items {
                        v.visit_select_item(item);
                    }
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a `DELETE`.
            pub fn delete<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Delete) {
                let Delete { target, using, where_clause, returning, not_checked, loc: _ } = node;
                v.visit_write_target(target);
                for item in using {
                    v.visit_from_item(item);
                }
                if let Some(Located { value, loc: _ }) = where_clause {
                    v.visit_expr(value);
                }
                if let Some(Located { value: items, loc: _ }) = returning {
                    for item in items {
                        v.visit_select_item(item);
                    }
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a `MERGE`.
            pub fn merge<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Merge) {
                let Merge { target, source, on, whens, not_checked, loc: _ } = node;
                v.visit_write_target(target);
                v.visit_table_ref(source);
                v.visit_expr(on);
                for when in whens {
                    v.visit_merge_when(when);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a branch of a `MERGE`.
            pub fn merge_when<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ MergeWhen) {
                let MergeWhen { negated: _, by: _, condition, action, loc: _ } = node;
                if let Some(condition) = condition {
                    v.visit_expr(condition);
                }
                match action {
                    MergeAction::Update(assignments) => {
                        for assignment in assignments {
                            v.visit_assignment(assignment);
                        }
                    }
                    MergeAction::Delete => {}
                    MergeAction::Insert { columns, source } => {
                        for column in columns {
                            v.visit_column_name(column);
                        }
                        match source {
                            MergeInsertSource::Values(values) => v.visit_values(values),
                            MergeInsertSource::Row | MergeInsertSource::DefaultValues => {}
                        }
                    }
                }
            }

            /// The parts of the table a statement changes.
            pub fn write_target<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ WriteTarget) {
                let WriteTarget { table, alias } = node;
                v.visit_table_name(table);
                if let Some(Located { value: alias, loc: _ }) = alias {
                    v.visit_ident(alias);
                }
            }

            /// The parts of an assignment.
            pub fn assignment<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Assignment) {
                let Assignment { column, value, loc: _ } = node;
                v.visit_column(column);
                value_or_default(v, value);
            }

            /// The parts of `VALUES`.
            pub fn values<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Values) {
                let Values { rows, loc: _ } = node;
                for row in rows {
                    for value in row {
                        value_or_default(v, value);
                    }
                }
            }

            /// A value written to a column; `DEFAULT` has no parts.
            pub fn value_or_default<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ ValueOrDefault) {
                match node {
                    ValueOrDefault::Expr(value) => v.visit_expr(value),
                    ValueOrDefault::Default(_) => {}
                }
            }

            /// The parts of a `TRUNCATE`.
            pub fn truncate<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Truncate) {
                let Truncate { tables, behavior: _, not_checked, loc: _ } = node;
                for table in tables {
                    v.visit_table_name(table);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a `CREATE TABLE`.
            pub fn create_table<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ CreateTable) {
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
                } = node;
                v.visit_table_name(name);
                for column in columns {
                    v.visit_column_def(column);
                }
                for constraint in constraints {
                    v.visit_table_constraint(constraint);
                }
                match body {
                    TableBody::Query(query) => v.visit_query(query),
                    TableBody::Columns => {}
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a column definition.
            pub fn column_def<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ ColumnDef) {
                let ColumnDef { name, data_type, constraints, not_checked, loc: _ } = node;
                v.visit_ident(name);
                if let Some(data_type) = data_type {
                    v.visit_type_name(data_type);
                }
                for constraint in constraints {
                    v.visit_column_constraint(constraint);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a constraint on a column.
            pub fn column_constraint<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ ColumnConstraint) {
                let ColumnConstraint { name, kind, not_checked, loc: _ } = node;
                if let Some(name) = name {
                    v.visit_ident(name);
                }
                match kind {
                    ColumnConstraintKind::NotNull
                    | ColumnConstraintKind::Null
                    | ColumnConstraintKind::PrimaryKey
                    | ColumnConstraintKind::Unique => {}
                    ColumnConstraintKind::Default(Located { value, loc: _ })
                    | ColumnConstraintKind::Check(Located { value, loc: _ }) => v.visit_expr(value),
                    ColumnConstraintKind::References(references) => v.visit_references(references),
                    ColumnConstraintKind::NotChecked(part) => v.visit_not_checked(part),
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a constraint of a table.
            pub fn table_constraint<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ TableConstraint) {
                let TableConstraint { name, kind, not_checked, loc: _ } = node;
                if let Some(name) = name {
                    v.visit_ident(name);
                }
                match kind {
                    TableConstraintKind::PrimaryKey(columns) | TableConstraintKind::Unique(columns) => {
                        for column in columns {
                            v.visit_column_name(column);
                        }
                    }
                    TableConstraintKind::ForeignKey { columns, references } => {
                        for column in columns {
                            v.visit_column_name(column);
                        }
                        v.visit_references(references);
                    }
                    TableConstraintKind::Check(Located { value, loc: _ }) => v.visit_expr(value),
                    TableConstraintKind::NotChecked(part) => v.visit_not_checked(part),
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of what a constraint refers to.
            pub fn references<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ References) {
                let References { table, columns } = node;
                v.visit_table_name(table);
                for column in columns {
                    v.visit_column_name(column);
                }
            }

            /// The parts of a `CREATE VIEW`.
            pub fn create_view<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ CreateView) {
                let CreateView {
                    materialized: _,
                    or_replace: _,
                    temporary: _,
                    if_not_exists: _,
                    name,
                    columns,
                    query,
                    not_checked,
                    loc: _,
                } = node;
                v.visit_table_name(name);
                for column in columns {
                    v.visit_column_def(column);
                }
                v.visit_query(query);
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a `CREATE SCHEMA`.
            pub fn create_schema<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ CreateSchema) {
                let CreateSchema { if_not_exists: _, name, not_checked, loc: _ } = node;
                v.visit_object_name(name);
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a `CREATE INDEX`.
            pub fn create_index<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ CreateIndex) {
                let CreateIndex {
                    unique: _,
                    if_not_exists: _,
                    name,
                    table,
                    method,
                    keys,
                    where_clause,
                    not_checked,
                    loc: _,
                } = node;
                if let Some(name) = name {
                    v.visit_object_name(name);
                }
                v.visit_table_name(table);
                if let Some(method) = method {
                    v.visit_ident(method);
                }
                for key in keys {
                    v.visit_sort_item(key);
                }
                if let Some(Located { value, loc: _ }) = where_clause {
                    v.visit_expr(value);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a `CREATE SEQUENCE`.
            pub fn create_sequence<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ CreateSequence) {
                let CreateSequence { temporary: _, if_not_exists: _, name, not_checked, loc: _ } = node;
                v.visit_object_name(name);
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a `CREATE FUNCTION`.
            pub fn create_function<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ CreateFunction) {
                let CreateFunction {
                    or_replace: _,
                    name,
                    parameters,
                    returns,
                    language,
                    body,
                    not_checked,
                    loc: _,
                } = node;
                v.visit_function_name(name);
                for parameter in parameters {
                    v.visit_function_parameter(parameter);
                }
                match returns {
                    Some(FunctionReturns::Type(data_type) | FunctionReturns::SetOf(data_type)) => {
                        v.visit_type_name(data_type);
                    }
                    Some(FunctionReturns::Table(columns)) => {
                        for column in columns {
                            v.visit_column_def(column);
                        }
                    }
                    None => {}
                }
                if let Some(language) = language {
                    v.visit_ident(language);
                }
                if let Some(body) = body {
                    v.visit_not_checked(body);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a function's parameter.
            pub fn function_parameter<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ FunctionParameter) {
                let FunctionParameter { mode: _, name, data_type, default } = node;
                if let Some(name) = name {
                    v.visit_ident(name);
                }
                v.visit_type_name(data_type);
                if let Some(default) = default {
                    v.visit_expr(default);
                }
            }

            /// The parts of an `ALTER TABLE`.
            pub fn alter_table<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ AlterTable) {
                let AlterTable { if_exists: _, name, actions, not_checked, loc: _ } = node;
                v.visit_table_name(name);
                for action in actions {
                    v.visit_alter_action(action);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of an action of an `ALTER TABLE`.
            pub fn alter_action<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ AlterAction) {
                match node {
                    AlterAction::AddColumn(column) => v.visit_column_def(column),
                    AlterAction::AddConstraint(constraint) => v.visit_table_constraint(constraint),
                    AlterAction::DropColumn { if_exists: _, column, behavior: _ } => {
                        v.visit_column_name(column);
                    }
                    AlterAction::RenameTable(name) => v.visit_ident(name),
                    AlterAction::RenameColumn { from, to } => {
                        v.visit_column_name(from);
                        v.visit_ident(to);
                    }
                    AlterAction::SetColumnType { column, data_type } => {
                        v.visit_column_name(column);
                        v.visit_type_name(data_type);
                    }
                    AlterAction::NotChecked(part) => v.visit_not_checked(part),
                }
            }

            /// The parts of a `DROP`.
            pub fn drop<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Drop) {
                let Drop { if_exists: _, objects, behavior: _, not_checked, loc: _ } = node;
                for object in objects {
                    v.visit_object_ref(object);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of an object named with its kind.
            pub fn object_ref<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ ObjectRef) {
                match node {
                    ObjectRef::Named { kind, name } => match kind {
                        ObjectKind::Table | ObjectKind::View | ObjectKind::MaterializedView => {
                            v.visit_table_name(name);
                        }
                        ObjectKind::Schema
                        | ObjectKind::Index
                        | ObjectKind::Sequence
                        | ObjectKind::Dialect(_) => v.visit_object_name(name),
                    },
                    ObjectRef::Column(column) => v.visit_column(column),
                    ObjectRef::Function { name, arguments } => {
                        v.visit_function_name(name);
                        if let Some(arguments) = arguments {
                            for argument in arguments {
                                v.visit_type_name(argument);
                            }
                        }
                    }
                    ObjectRef::OnTable { kind: _, name, table } => {
                        v.visit_ident(name);
                        v.visit_table_name(table);
                    }
                }
            }

            /// The parts of a `SET`.
            pub fn set<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Set) {
                let Set { scope: _, name, value, not_checked, loc: _ } = node;
                v.visit_object_name(name);
                match value {
                    SetValue::Default => {}
                    SetValue::Values(values) => {
                        for value in values {
                            v.visit_expr(value);
                        }
                    }
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a `USE`.
            pub fn use_statement<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Use) {
                let Use { level: _, name, not_checked, loc: _ } = node;
                v.visit_object_name(name);
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a transaction control statement.
            pub fn transaction<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Transaction) {
                let Transaction { action, not_checked, loc: _ } = node;
                match action {
                    TransactionAction::Rollback { to: Some(savepoint) }
                    | TransactionAction::Savepoint(savepoint) => v.visit_ident(savepoint),
                    TransactionAction::Begin
                    | TransactionAction::Commit
                    | TransactionAction::Rollback { to: None } => {}
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a `GRANT`.
            pub fn grant<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Grant) {
                let Grant { access, to, with_option: _, not_checked, loc: _ } = node;
                v.visit_access(access);
                for grantee in to {
                    v.visit_grantee(grantee);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a `REVOKE`.
            pub fn revoke<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Revoke) {
                let Revoke { option_only: _, access, from, behavior: _, not_checked, loc: _ } = node;
                v.visit_access(access);
                for grantee in from {
                    v.visit_grantee(grantee);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of what a `GRANT` gives or a `REVOKE` takes.
            pub fn access<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Access) {
                match node {
                    Access::Privileges { privileges, on } => {
                        match privileges {
                            Privileges::All => {}
                            Privileges::Listed(privileges) => {
                                for Privilege { kind: _, columns } in privileges {
                                    for column in columns {
                                        v.visit_column_name(column);
                                    }
                                }
                            }
                        }
                        match on {
                            PrivilegeTarget::Objects(objects) => {
                                for object in objects {
                                    v.visit_object_ref(object);
                                }
                            }
                            PrivilegeTarget::AllInSchemas { contents: _, schemas } => {
                                for schema in schemas {
                                    v.visit_object_name(schema);
                                }
                            }
                        }
                    }
                    Access::Roles(roles) => {
                        for role in roles {
                            v.visit_ident(role);
                        }
                    }
                }
            }

            /// The parts of who access is about.
            pub fn grantee<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Grantee) {
                match node {
                    Grantee::Role(role) => v.visit_ident(role),
                    Grantee::Public => {}
                }
            }

            /// The parts of a `CREATE POLICY`.
            pub fn create_policy<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ CreatePolicy) {
                let CreatePolicy {
                    name,
                    table,
                    mode: _,
                    command: _,
                    roles,
                    using,
                    with_check,
                    not_checked,
                    loc: _,
                } = node;
                v.visit_ident(name);
                v.visit_table_name(table);
                for role in roles {
                    v.visit_grantee(role);
                }
                if let Some(using) = using {
                    v.visit_expr(using);
                }
                if let Some(with_check) = with_check {
                    v.visit_expr(with_check);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a `COMMENT ON`.
            pub fn comment<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Comment) {
                let Comment { object, text, not_checked, loc: _ } = node;
                v.visit_object_ref(object);
                if let Some(text) = text {
                    v.visit_literal(text);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a statement only the dialect has.
            pub fn extension_statement<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ ExtensionStatement) {
                let ExtensionStatement { extension, effect } = node;
                if let Some(DeclaredEffect::Write { targets, kind: _ }) = effect {
                    for table in targets {
                        v.visit_table_name(table);
                    }
                }
                v.visit_extension(extension);
            }

            /// The parts of dialect syntax with no core construct.
            pub fn extension<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Extension) {
                let Extension { construct: _, tokens: _, parts, loc: _ } = node;
                for part in parts {
                    match part {
                        ExtensionPart::Expr(expr) => v.visit_expr(expr),
                        ExtensionPart::Query(query) => v.visit_query(query),
                        ExtensionPart::Table(table) => v.visit_table_name(table),
                        ExtensionPart::NotChecked(part) => v.visit_not_checked(part),
                    }
                }
            }

            /// The parts of a query.
            pub fn query<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Query) {
                let Query { with, body, order_by, limit, fetch, loc: _ } = node;
                with_room(|| {
                    if let Some(with) = with {
                        v.visit_with(with);
                    }
                    v.visit_query_body(body);
                    if let Some(Located { value: items, loc: _ }) = order_by {
                        for item in items {
                            v.visit_sort_item(item);
                        }
                    }
                    if let Some(limit) = limit {
                        v.visit_limit(limit);
                    }
                    if let Some(fetch) = fetch {
                        v.visit_fetch(fetch);
                    }
                })
            }

            /// The parts of a query's body.
            pub fn query_body<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ QueryBody) {
                with_room(|| match node {
                    QueryBody::Select(select) => v.visit_select(select),
                    QueryBody::SetOperation(chain) => {
                        v.visit_query_body($($borrow)+ chain.first);
                        for Link { operator: _, operand } in $($borrow)+ chain.links {
                            v.visit_query_body(operand);
                        }
                    }
                    QueryBody::Query(query) => v.visit_query(query),
                    QueryBody::Values(values) => v.visit_values(values),
                    QueryBody::Table(table) => v.visit_table_name(table),
                    QueryBody::NotChecked(part) => v.visit_not_checked(part),
                })
            }

            /// The parts of a `WITH` clause.
            pub fn with<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ With) {
                let With { recursive: _, ctes, loc: _ } = node;
                for cte in ctes {
                    v.visit_cte(cte);
                }
            }

            /// The parts of a common table expression.
            pub fn cte<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Cte) {
                let Cte { name, columns, materialization: _, query, loc: _ } = node;
                v.visit_ident(name);
                for column in columns {
                    v.visit_ident(column);
                }
                v.visit_query(query);
            }

            /// The parts of a `SELECT`.
            pub fn select<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Select) {
                let Select {
                    quantifier,
                    items: Located { value: items, loc: _ },
                    from,
                    where_clause,
                    group_by,
                    having,
                    windows,
                    qualify,
                    extensions,
                    not_checked,
                    loc: _,
                } = node;
                if let Some(Located { value: SelectQuantifier::DistinctOn(keys), loc: _ }) =
                    quantifier
                {
                    for key in keys {
                        v.visit_expr(key);
                    }
                }
                for item in items {
                    v.visit_select_item(item);
                }
                for item in from {
                    v.visit_from_item(item);
                }
                if let Some(Located { value: condition, loc: _ }) = where_clause {
                    v.visit_expr(condition);
                }
                if let Some(Located { value: keys, loc: _ }) = group_by {
                    for key in keys {
                        v.visit_expr(key);
                    }
                }
                if let Some(Located { value: condition, loc: _ }) = having {
                    v.visit_expr(condition);
                }
                if let Some(Located { value: windows, loc: _ }) = windows {
                    for window in windows {
                        v.visit_named_window(window);
                    }
                }
                if let Some(Located { value: condition, loc: _ }) = qualify {
                    v.visit_expr(condition);
                }
                for extension in extensions {
                    v.visit_extension(extension);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a select item.
            pub fn select_item<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ SelectItem) {
                match node {
                    SelectItem::Wildcard(wildcard) => v.visit_wildcard(wildcard),
                    SelectItem::Expr { expr, alias } => {
                        v.visit_expr(expr);
                        if let Some(alias) = alias {
                            v.visit_ident(alias);
                        }
                    }
                }
            }

            /// The parts of a wildcard.
            pub fn wildcard<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Wildcard) {
                let Wildcard { qualifier, except, replace, loc: _ } = node;
                if let Some(table) = qualifier {
                    v.visit_table_name(table);
                }
                for column in except {
                    v.visit_column_name(column);
                }
                for Replacement { expr, column } in replace {
                    v.visit_expr(expr);
                    v.visit_column_name(column);
                }
            }

            /// The parts of an item of `FROM`.
            pub fn from_item<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ FromItem) {
                let FromItem { table, joins } = node;
                v.visit_table_ref(table);
                for join in joins {
                    v.visit_join(join);
                }
            }

            /// The parts of a table in `FROM`.
            pub fn table_ref<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ TableRef) {
                let TableRef { lateral: _, source, alias, loc: _ } = node;
                match source {
                    TableSource::Name(name) => v.visit_table_name(name),
                    TableSource::Subquery(query) => v.visit_query(query),
                    TableSource::NotChecked(part) => v.visit_not_checked(part),
                }
                if let Some(Located { value: alias, loc: _ }) = alias {
                    v.visit_ident(alias);
                }
            }

            /// The parts of a join.
            pub fn join<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Join) {
                let Join { natural: _, kind: _, table, condition, loc: _ } = node;
                v.visit_table_ref(table);
                match condition {
                    Some(JoinCondition::On(condition)) => v.visit_expr(condition),
                    Some(JoinCondition::Using(columns)) => {
                        for column in columns {
                            v.visit_column_name(column);
                        }
                    }
                    None => {}
                }
            }

            /// The parts of a named window.
            pub fn named_window<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ NamedWindow) {
                let NamedWindow { name, spec } = node;
                v.visit_ident(name);
                v.visit_window_spec(spec);
            }

            /// The parts of a window's definition.
            pub fn window_spec<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ WindowSpec) {
                let WindowSpec { partition_by, order_by, frame, loc: _ } = node;
                for key in partition_by {
                    v.visit_expr(key);
                }
                for item in order_by {
                    v.visit_sort_item(item);
                }
                if let Some(frame) = frame {
                    v.visit_window_frame(frame);
                }
            }

            /// The parts of a window's frame.
            pub fn window_frame<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ WindowFrame) {
                let WindowFrame { units: _, start, end } = node;
                for bound in [Some(start), end.into()].into_iter().flatten() {
                    match bound {
                        FrameBound::Offset(offset, _) => v.visit_expr(offset),
                        FrameBound::CurrentRow | FrameBound::Unbounded(_) => {}
                    }
                }
            }

            /// The parts of a sort item.
            pub fn sort_item<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ SortItem) {
                let SortItem { expr, direction: _, nulls: _ } = node;
                v.visit_expr(expr);
            }

            /// The parts of a `LIMIT`.
            pub fn limit<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Limit) {
                let Limit { rows, loc: _ } = node;
                match rows {
                    RowRange::Count(only) | RowRange::Offset(only) => v.visit_expr(only),
                    RowRange::OffsetAndCount { offset, count } => {
                        v.visit_expr(count);
                        v.visit_expr(offset);
                    }
                }
            }

            /// The parts of an `OFFSET` and `FETCH FIRST`.
            pub fn fetch<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Fetch) {
                let Fetch { rows, loc: _ } = node;
                let first = match rows {
                    RowRange::Count(first) => first,
                    RowRange::Offset(offset) => return v.visit_expr(offset),
                    RowRange::OffsetAndCount { offset, count } => {
                        v.visit_expr(offset);
                        count
                    }
                };
                if let FetchFirst { count: Some(count), with_ties: _ } = first {
                    let (FetchCount::Rows(count) | FetchCount::Percent(count)) = count;
                    v.visit_expr(count);
                }
            }

            /// The parts of an expression.
            pub fn expr<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Expr) {
                let Expr { kind, loc: _ } = node;
                with_room(|| match kind {
                    ExprKind::Column(column) => v.visit_column(column),
                    ExprKind::Literal(literal) => v.visit_literal(literal),
                    ExprKind::Null | ExprKind::Boolean(_) | ExprKind::BareCall { function: _ } => {}
                    ExprKind::Binary(chain) => {
                        v.visit_expr($($borrow)+ chain.first);
                        for Link { operator: _, operand } in $($borrow)+ chain.links {
                            v.visit_expr(operand);
                        }
                    }
                    ExprKind::Unary { op: _, operand } => v.visit_expr(operand),
                    ExprKind::Is { operand, negated: _, test: _ } => v.visit_expr(operand),
                    ExprKind::In { operand, negated: _, set } => {
                        v.visit_expr(operand);
                        match set {
                            InSet::List(items) => {
                                for item in items {
                                    v.visit_expr(item);
                                }
                            }
                            InSet::Subquery(query) => v.visit_query(query),
                            InSet::Expr(set) => v.visit_expr(set),
                        }
                    }
                    ExprKind::Between { operand, negated: _, low, high } => {
                        v.visit_expr(operand);
                        v.visit_expr(low);
                        v.visit_expr(high);
                    }
                    ExprKind::Like { operand, negated: _, pattern, escape } => {
                        v.visit_expr(operand);
                        v.visit_expr(pattern);
                        if let Some(escape) = escape {
                            v.visit_expr(escape);
                        }
                    }
                    ExprKind::Call(call) => v.visit_call(call),
                    ExprKind::WindowCall { call, over } => {
                        v.visit_call(call);
                        match over {
                            Over::Name(name) => v.visit_ident(name),
                            Over::Spec(spec) => v.visit_window_spec(spec),
                        }
                    }
                    ExprKind::KeywordCall { function: _, parts } => {
                        for part in parts {
                            match part {
                                CallPart::Keyword(_) => {}
                                CallPart::Expr(argument) => v.visit_expr(argument),
                            }
                        }
                    }
                    ExprKind::Cast { operand, data_type, style: _ } => {
                        v.visit_expr(operand);
                        v.visit_type_name(data_type);
                    }
                    ExprKind::Case { operand, branches, otherwise } => {
                        if let Some(operand) = operand {
                            v.visit_expr(operand);
                        }
                        for WhenBranch { condition, result } in branches {
                            v.visit_expr(condition);
                            v.visit_expr(result);
                        }
                        if let Some(otherwise) = otherwise {
                            v.visit_expr(otherwise);
                        }
                    }
                    // The field names a part of a date, not a column.
                    ExprKind::Extract { field, source } => {
                        v.visit_ident(field);
                        v.visit_expr(source);
                    }
                    ExprKind::Quantified { quantifier: _, operand } => v.visit_expr(operand),
                    ExprKind::Exists(query) | ExprKind::Subquery(query) => v.visit_query(query),
                    ExprKind::Interval { value, unit: _ }
                    | ExprKind::TypedLiteral { type_name: _, value } => v.visit_literal(value),
                    ExprKind::Array(items) | ExprKind::Row(items) => {
                        for item in items {
                            v.visit_expr(item);
                        }
                    }
                    ExprKind::Struct(fields) => {
                        for StructField { expr, name } in fields {
                            v.visit_expr(expr);
                            if let Some(name) = name {
                                v.visit_ident(name);
                            }
                        }
                    }
                    ExprKind::NotChecked(part) => v.visit_not_checked(part),
                })
            }

            /// The parts of a function call.
            pub fn call<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Call) {
                let Call { function, quantifier: _, args } = node;
                v.visit_function_name(function);
                for arg in args {
                    match arg {
                        Arg::Wildcard(wildcard) => v.visit_wildcard(wildcard),
                        Arg::Expr(argument) => v.visit_expr(argument),
                    }
                }
            }

            /// The parts of a name, in order.
            pub fn object_name<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ ObjectName) {
                let ObjectName { qualifiers, name, written: _, loc: _ } = node;
                for qualifier in qualifiers {
                    v.visit_ident(qualifier);
                }
                v.visit_ident(name);
            }
        }
    };
}

visitor! {
    /// Reads the AST. See the [module](self).
    trait Visit;
    /// What [`Visit`]'s methods do unless overridden: visit the parts of a value.
    mod walk;
    borrow: [&];
}

visitor! {
    /// Rewrites the AST in place. See the [module](self).
    ///
    /// Locations, and a name's [`ObjectName::written`], say what the source holds, for messages;
    /// a rewrite leaves them alone.
    trait VisitMut;
    /// What [`VisitMut`]'s methods do unless overridden: visit the parts of a value.
    mod walk_mut;
    borrow: [&mut];
}
