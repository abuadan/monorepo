//! What a dialect adds to the ANSI grammar, as a list a tool can walk.

use crate::Syntax;
use crate::hook::HookPlace;
use crate::spec::NodeRef;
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
/// forms, join forms, expression forms, then hooks. A rule-based construct whose kind the
/// ANSI dialect also produces, whose kind is `Error`, or whose name is empty is left out. A hook
/// always has a kind of its own, so every hook is listed: a clause by the words it begins with, any
/// other by its type.
pub fn added_constructs(syntax: &Syntax) -> Vec<AddedConstruct> {
    let ansi = crate::ansi::syntax();
    let core: Vec<SyntaxKind> = declared(&ansi)
        .into_iter()
        .map(|construct| construct.kind)
        .collect();
    declared(syntax)
        .into_iter()
        .filter(|construct| {
            !core.contains(&construct.kind)
                && construct.kind != SyntaxKind::Error
                && !construct.name.is_empty()
        })
        .chain(syntax.hooks().iter().map(|slot| AddedConstruct {
            name: match slot.place() {
                HookPlace::Clause { .. } => slot.clause_key().words().to_owned(),
                _ => slot.name().to_owned(),
            },
            form: form_at(slot.place()),
            kind: slot.kind(),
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
    }
}

/// Every construct `dialect` declares, before any filtering.
fn declared(syntax: &Syntax) -> Vec<AddedConstruct> {
    let mut found = Vec::new();
    let mut add = |node: &NodeRef, name: &str, form| {
        found.push(AddedConstruct {
            name: name.to_owned(),
            form,
            kind: grammar::node_kind(syntax, node),
        });
    };
    for slot in syntax.select_clauses() {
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
