//! What a dialect adds to the ANSI grammar, as a list a tool can walk.

use chronicle_dialect::Dialect;
use chronicle_dialect::spec::NodeRef;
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
/// forms, join forms, expression forms, then statement hooks. A rule-based construct whose kind the
/// ANSI dialect also produces, whose kind is `Error`, or whose name is empty is left out. A hook
/// always has a kind of its own, so every hook is listed, named by its type.
pub fn added_constructs(dialect: &Dialect) -> Vec<AddedConstruct> {
    let ansi = Dialect::ansi();
    let core: Vec<SyntaxKind> = declared(&ansi)
        .into_iter()
        .map(|construct| construct.kind)
        .collect();
    declared(dialect)
        .into_iter()
        .filter(|construct| {
            !core.contains(&construct.kind)
                && construct.kind != SyntaxKind::Error
                && !construct.name.is_empty()
        })
        .chain(dialect.statement_hooks().iter().map(|slot| AddedConstruct {
            name: slot.name().to_owned(),
            form: DialectForm::Statement,
            kind: slot.kind(),
        }))
        .collect()
}

/// Every construct `dialect` declares, before any filtering.
fn declared(dialect: &Dialect) -> Vec<AddedConstruct> {
    let mut found = Vec::new();
    let mut add = |node: &NodeRef, name: &str, form| {
        found.push(AddedConstruct {
            name: name.to_owned(),
            form,
            kind: grammar::node_kind(dialect, node),
        });
    };
    for slot in dialect.select_clauses() {
        if let Some(spec) = &slot.spec {
            add(&spec.node, spec.name.as_str(), DialectForm::Clause);
        }
    }
    for slot in dialect.table_sources() {
        add(
            &slot.spec.node,
            slot.spec.name.as_str(),
            DialectForm::TableSource,
        );
    }
    for slot in dialect.statement_forms() {
        add(
            &slot.spec.node,
            slot.spec.name.as_str(),
            DialectForm::Statement,
        );
    }
    for slot in dialect.join_forms() {
        add(&slot.spec.node, slot.spec.name.as_str(), DialectForm::Join);
    }
    for slot in dialect.expression_forms() {
        add(
            &slot.spec.node,
            slot.spec.name.as_str(),
            DialectForm::Expression,
        );
    }
    found
}
