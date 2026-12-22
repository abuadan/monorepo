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
//!         if let Some(name) = column.parts.last_mut() {
//!             name.value = format!("{}_v2", name.value);
//!         }
//!     }
//! }
//!
//! /// Collects every column's own name.
//! struct Columns(Vec<String>);
//!
//! impl Visit for Columns {
//!     fn visit_column(&mut self, column: &ObjectName) {
//!         self.0.extend(column.parts.last().map(|name| name.value.clone()));
//!     }
//! }
//! ```

use crate::{
    Arg, Call, CallPart, ColumnDef, CreateTable, Cte, Expr, ExprKind, FrameBound, FromItem, Ident,
    InSet, Join, JoinCondition, Limit, Link, Literal, Located, NamedWindow, NotChecked, ObjectName,
    Over, Query, QueryBody, Replacement, Select, SelectItem, SelectQuantifier, SortItem, Statement,
    StructField, TableBody, TableConstraint, TableRef, TableSource, TypeName, WhenBranch, Wildcard,
    WindowFrame, WindowSpec, With,
};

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
            /// A column of a `CREATE TABLE`.
            fn visit_column_def(&mut self, column: $($borrow)+ ColumnDef) {
                $walk::column_def(self, column);
            }
            /// A table-level constraint of a `CREATE TABLE`.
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
            /// An expression.
            fn visit_expr(&mut self, expr: $($borrow)+ Expr) {
                $walk::expr(self, expr);
            }
            /// A function call, over a window or not.
            fn visit_call(&mut self, call: $($borrow)+ Call) {
                $walk::call(self, call);
            }
            /// A literal or a parameter.
            fn visit_literal(&mut self, _literal: $($borrow)+ Literal) {}
            /// The type of a cast.
            fn visit_type_name(&mut self, _data_type: $($borrow)+ TypeName) {}
            /// A column in an expression, `a` or `t.a`. Where only a single name can be written,
            /// `visit_column_name` is called instead.
            fn visit_column(&mut self, column: $($borrow)+ ObjectName) {
                $walk::object_name(self, column);
            }
            /// A reference to a column where only a single name can be written: `USING (a)`, and a
            /// wildcard's `EXCEPT (a)` and `REPLACE (... AS a)`.
            fn visit_column_name(&mut self, column: $($borrow)+ Ident) {
                self.visit_ident(column);
            }
            /// The name of a table: one read, one created, one a constraint refers to, or the
            /// qualifier of `t.*`.
            fn visit_table_name(&mut self, table: $($borrow)+ ObjectName) {
                $walk::object_name(self, table);
            }
            /// The name of a function.
            fn visit_function_name(&mut self, function: $($borrow)+ ObjectName) {
                $walk::object_name(self, function);
            }
            /// One part of a name, or a name a query defines (an alias, a CTE, a window).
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
                    Statement::CreateTable(create) => v.visit_create_table(create),
                    Statement::Query(query) => v.visit_query(query),
                    Statement::NotChecked(part) => v.visit_not_checked(part),
                    Statement::Error(_) => {}
                }
            }

            /// The parts of a `CREATE TABLE`.
            pub fn create_table<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ CreateTable) {
                let CreateTable { name, body, columns, constraints, loc: _ } = node;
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
            }

            /// The parts of a column definition.
            pub fn column_def<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ ColumnDef) {
                let ColumnDef { name, data_type: _, references, not_checked, loc: _ } = node;
                v.visit_ident(name);
                for table in references {
                    v.visit_table_name(table);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a table-level constraint.
            pub fn table_constraint<V: $Visitor + ?Sized>(
                v: &mut V,
                node: $($borrow)+ TableConstraint,
            ) {
                let TableConstraint { references, not_checked, loc: _ } = node;
                for table in references {
                    v.visit_table_name(table);
                }
                for part in not_checked {
                    v.visit_not_checked(part);
                }
            }

            /// The parts of a query.
            pub fn query<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Query) {
                let Query { with, body, order_by, limit, loc: _ } = node;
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
            }

            /// The parts of a query's body.
            pub fn query_body<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ QueryBody) {
                match node {
                    QueryBody::Select(select) => v.visit_select(select),
                    QueryBody::SetOperation(chain) => {
                        v.visit_query_body($($borrow)+ chain.first);
                        for Link { operator: _, operand } in $($borrow)+ chain.links {
                            v.visit_query_body(operand);
                        }
                    }
                    QueryBody::Query(query) => v.visit_query(query),
                    QueryBody::NotChecked(part) => v.visit_not_checked(part),
                }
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
                let TableRef { source, alias, loc: _ } = node;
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
                let Limit { count, offset, loc: _ } = node;
                if let Some(count) = count {
                    v.visit_expr(count);
                }
                if let Some(offset) = offset {
                    v.visit_expr(offset);
                }
            }

            /// The parts of an expression.
            pub fn expr<V: $Visitor + ?Sized>(v: &mut V, node: $($borrow)+ Expr) {
                let Expr { kind, loc: _ } = node;
                match kind {
                    ExprKind::Column(column) => v.visit_column(column),
                    ExprKind::Literal(literal) => v.visit_literal(literal),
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
                }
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
                let ObjectName { parts, written: _, loc: _ } = node;
                for part in parts {
                    v.visit_ident(part);
                }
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
