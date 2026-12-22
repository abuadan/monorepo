//! What a dialect adds to the SQL Chronicle knows, as a list a tool can walk.

use crate::Syntax;
use crate::hook::HookPlace;
use crate::spec::{NodeRef, Role};
use chronicle_syntax::SyntaxKind;

use crate::grammar;

/// Where a dialect added a construct, so a tool can say "clause", "table source" and so on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DialectForm {
    /// A clause of a `SELECT`, such as `QUALIFY`.
    Clause,
    /// A table in `FROM`, such as `@stage`.
    TableSource,
    /// A whole statement.
    Statement,
    /// A kind of join.
    Join,
    /// A kind of expression.
    Expression,
    /// What can stand where a `SELECT` does.
    QueryTerm,
    /// The whole query, around its terms.
    Query,
}

/// One construct a dialect adds: its declared name, what kind of thing it is, and the node kind it
/// produces.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AddedConstruct {
    /// The name the dialect declared for the construct, such as `qualify`.
    pub name: String,
    /// Which kind of grammar position the dialect added the construct to.
    pub form: DialectForm,
    /// The kind of node the parser produces for the construct.
    pub kind: SyntaxKind,
}

/// Every construct `dialect` adds, in declaration order: select clauses, table sources, statement
/// forms, join forms, expression forms, then hooks. A construct that builds a node Chronicle already
/// knows (`CASE`, a `CaseExpr`) is another spelling of it and is left out, and so is one with no
/// name. A hook with a kind of its own is listed: a clause by the words it begins with, any other by
/// its type.
pub fn added_constructs(syntax: &Syntax) -> Vec<AddedConstruct> {
    declared(syntax)
        .into_iter()
        .filter(|construct| construct.kind != SyntaxKind::Error && !construct.name.is_empty())
        .chain(syntax.hooks().iter().filter_map(|slot| {
            Some(AddedConstruct {
                name: match slot.place() {
                    HookPlace::Clause { .. } => slot.clause_key().words().to_owned(),
                    _ => slot.name().to_owned(),
                },
                form: form_at(slot.place()),
                kind: slot.own_kind()?,
            })
        }))
        .collect()
}

/// What a hook at `place` adds.
fn form_at(place: &HookPlace) -> DialectForm {
    match place {
        HookPlace::Statement => DialectForm::Statement,
        HookPlace::Clause { .. } => DialectForm::Clause,
        HookPlace::Expression
        | HookPlace::Prefix(_)
        | HookPlace::Infix(_)
        | HookPlace::Postfix(_) => DialectForm::Expression,
        HookPlace::TableFactor => DialectForm::TableSource,
        HookPlace::Join => DialectForm::Join,
        HookPlace::QueryTerm => DialectForm::QueryTerm,
        HookPlace::Query => DialectForm::Query,
    }
}

/// Whether only dialects have constructs of `role`, so that one is worth naming.
fn is_dialects_own(role: Role) -> bool {
    matches!(
        role,
        Role::WindowFilter | Role::TableSource | Role::Wildcard
    )
}

/// Every construct a rule of `syntax` describes, other than spellings of what Chronicle knows.
fn declared(syntax: &Syntax) -> Vec<AddedConstruct> {
    let mut found = Vec::new();
    let mut add = |node: &NodeRef, name: &str, form| {
        if let NodeRef::Role(role) = node
            && !is_dialects_own(*role)
        {
            return;
        }
        found.push(AddedConstruct {
            name: name.to_owned(),
            form,
            kind: grammar::node_kind(syntax, node),
        });
    };
    for slot in syntax.query_clauses() {
        if let Some(spec) = slot.spec() {
            add(&spec.node, spec.name.as_str(), DialectForm::Clause);
        }
    }
    for slot in syntax.table_sources() {
        add(
            &slot.spec.node,
            slot.spec.name.as_str(),
            DialectForm::TableSource,
        );
    }
    for slot in syntax.statement_forms() {
        add(
            &slot.spec.node,
            slot.spec.name.as_str(),
            DialectForm::Statement,
        );
    }
    for slot in syntax.join_forms() {
        add(&slot.spec.node, slot.spec.name.as_str(), DialectForm::Join);
    }
    for slot in syntax.expression_forms() {
        add(
            &slot.spec.node,
            slot.spec.name.as_str(),
            DialectForm::Expression,
        );
    }
    found
}
