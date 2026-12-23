//! No input aborts the process (M20-15). A chain of same-level, left-associative operators is one
//! flat node, so walks over the tree recurse only as deep as real nesting, which the parser bounds.
//! These run on the test thread, with the default test-thread stack.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle::{Dialect, Lexer, SourceText, parse};
use chronicle_dialects::Registry;

/// Every built-in dialect.
fn dialects() -> Vec<Dialect> {
    let registry = Registry::builtin();
    registry
        .names()
        .map(|name| registry.get(name).unwrap())
        .collect()
}

/// The tokens of `input` as `dialect` lexes them (its lexical options decide, for example,
/// whether `->` is one token).
fn lex_all<'a>(input: &'a str, dialect: &Dialect) -> Vec<chronicle::Token<'a>> {
    Lexer::new(
        SourceText::try_from(input).unwrap(),
        dialect.lexical().clone(),
    )
    .collect()
}

/// How many terms the long chains have (M20-15, "Done when").
const LONG: usize = 200_000;

/// `SELECT t op t op ... t` with `terms` terms.
fn chain(term: &str, operator: &str, terms: usize) -> String {
    let mut source = String::from("SELECT ");
    source.push_str(term);
    for _ in 1..terms {
        source.push(' ');
        source.push_str(operator);
        source.push(' ');
        source.push_str(term);
    }
    source
}

/// `SELECT 1 UNION SELECT 1 INTERSECT SELECT 1 UNION ...` with `terms` queries: a chain of `UNION`
/// whose operands alternate between one query and an `INTERSECT` of two, which binds tighter.
fn alternating_set_operations(terms: usize) -> String {
    let mut source = String::from("SELECT 1");
    for index in 1..terms {
        source.push_str(if index % 2 == 1 {
            " UNION SELECT 1"
        } else {
            " INTERSECT SELECT 1"
        });
    }
    source
}

/// The deepest node of a tree, counting the root as 1.
fn tree_depth(root: &chronicle::SyntaxNode) -> usize {
    root.descendants()
        .map(|node| node.ancestors().count())
        .max()
        .unwrap_or(0)
}

/// The parts directly inside a binary expression.
struct BinaryParts {
    /// Its child nodes and its literal tokens.
    all: usize,
    /// Those that are a data type (`x::int`), the one part that is no operand.
    data_types: usize,
}

fn binary_parts(node: &chronicle::SyntaxNode) -> BinaryParts {
    use chronicle::{SyntaxElement, SyntaxKind};
    let parts: Vec<SyntaxKind> = node
        .children_with_tokens()
        .filter(|child| match child {
            SyntaxElement::Node(_) => true,
            SyntaxElement::Token(token) => matches!(
                token.kind(),
                SyntaxKind::Number | SyntaxKind::String | SyntaxKind::Parameter
            ),
        })
        .map(|child| child.kind())
        .collect();
    BinaryParts {
        all: parts.len(),
        data_types: parts
            .iter()
            .filter(|kind| **kind == SyntaxKind::DataType)
            .count(),
    }
}

/// Every library layer over `source`: lex, parse, the typed views, diagnostics, lowering, the
/// catalog's schema changes, binding, and the owned AST's equality, hashing, `Debug` and `Drop`.
fn every_layer(source: &str, dialect: &Dialect) {
    use chronicle::views::{self, AstNode};
    use std::hash::{BuildHasher, RandomState};

    assert!(!lex_all(source, dialect).is_empty());
    let parsed = parse(source, dialect);
    let root = parsed.syntax();
    assert_eq!(root.text().len(), chronicle::TextSize::of(source));
    // Typed views: every operator of a binary expression stands between two of its parts, and
    // every part is an operand, a subquery included (`x IN (SELECT 1)`), except the data type of
    // `x::int`.
    for node in root.descendants() {
        let parts = binary_parts(&node);
        if let Some(binary) = views::BinaryExpr::cast(node) {
            let operators = binary.operators().count();
            if parsed.errors().is_empty() {
                assert_eq!(operators + 1, parts.all, "{binary:?}");
                assert_eq!(
                    binary.operands().count() + parts.data_types,
                    parts.all,
                    "{binary:?}"
                );
            } else {
                assert!(operators <= parts.all, "{binary:?}");
                assert!(binary.operands().count() <= parts.all, "{binary:?}");
            }
        }
    }
    let rendered = match parsed.clone().into_result() {
        Ok(_) => String::new(),
        Err(errors) => chronicle::render_parse_errors(&errors, "chain.sql", source),
    };
    let diagnostics = chronicle::diagnostics(parsed.errors(), source);
    assert_eq!(diagnostics.len(), parsed.errors().len());
    assert_eq!(rendered.is_empty(), parsed.errors().is_empty());
    let file = chronicle::SourceMap::new()
        .add("chain.sql", source)
        .unwrap();
    let statements = chronicle::ast::lower(&parsed, dialect.name_rules(), file);
    let mut catalog =
        chronicle::catalog::InMemoryCatalog::new(chronicle::catalog::Completeness::Complete);
    for change in chronicle::catalog::schema_changes(&statements, dialect.name_rules()) {
        catalog.apply(&change);
    }
    let model = chronicle::binder::bind(
        &statements,
        &catalog,
        dialect.name_rules(),
        dialect.words(),
        dialect.label(),
    );
    let _ = (model.errors().len(), model.not_checked().len());
    let copy = statements.clone();
    assert_eq!(copy, statements);
    let hasher = RandomState::new();
    assert_eq!(hasher.hash_one(&copy), hasher.hash_one(&statements));
    assert!(!format!("{statements:?}").is_empty());
    drop(copy);
    drop(statements);
    drop(parsed);
}

/// Runs `source`, a chain, through every layer in every dialect; it parses without an error.
fn runs_clean(source: &str) {
    for dialect in dialects() {
        let parsed = parse(source, &dialect);
        assert!(
            parsed.errors().is_empty(),
            "{}: {:?}",
            dialect.label(),
            parsed.errors().first()
        );
        let depth = tree_depth(&parsed.syntax());
        assert!(
            depth < 1_000,
            "a chain is flat, but this tree is {depth} deep"
        );
        every_layer(source, &dialect);
    }
}

// M20-15's "Done when": a 200,000-term chain of each kind runs through every library layer in every
// dialect. One test per kind, so that they run side by side.

#[test]
fn a_long_chain_of_plus() {
    runs_clean(&chain("1", "+", LONG));
}

#[test]
fn a_long_chain_of_and() {
    runs_clean(&chain("x", "AND", LONG));
}

#[test]
fn a_long_chain_of_concatenation() {
    runs_clean(&chain("'a'", "||", LONG));
}

#[test]
fn a_long_chain_of_comparisons_in_parentheses() {
    runs_clean(&chain("(x = 1)", "AND", LONG));
}

#[test]
fn a_long_chain_of_union() {
    runs_clean(&chain("1", "UNION SELECT", LONG));
}

#[test]
fn a_long_chain_of_union_and_intersect() {
    runs_clean(&alternating_set_operations(LONG));
}

/// `=` comparisons nested in parentheses on the left are real nesting, which ends in the nesting
/// error.
#[test]
fn comparisons_nested_two_hundred_thousand_deep() {
    let source = format!("SELECT {}x = 1{}", "(".repeat(LONG), ") = 1".repeat(LONG));
    for dialect in dialects() {
        let parsed = parse(&source, &dialect);
        assert_eq!(
            parsed.errors()[0].code().as_str(),
            "chronicle::parse::nesting_too_deep",
            "{}",
            dialect.label()
        );
        every_layer(&source, &dialect);
    }
}

/// The term the generated chains repeat; every infix operator with an expression operand takes it.
const TERM: &str = "1";

/// How many terms the generated chains have: far past the nesting limit, so a chain that nested
/// would fail the depth check below.
const GENERATED: usize = 5_000;

#[test]
fn generated_long_chains_of_every_binary_operator_level_in_every_dialect_build_shallow_trees() {
    use chronicle::operators::{Assoc, Operand, Position};
    for dialect in dialects() {
        for level in dialect.syntax().operators().levels() {
            for operator in &level.operators {
                if operator.position != Position::Infix(Operand::Expression) {
                    continue;
                }
                let source = chain(TERM, &operator.form.to_string(), GENERATED);
                let parsed = parse(&source, &dialect);
                let what = format!("`{}` in {}", operator.form, dialect.label());
                assert_eq!(parsed.syntax().text().to_string(), source, "{what}");
                assert!(
                    tree_depth(&parsed.syntax()) < 1_000,
                    "{what}: tree depth {}",
                    tree_depth(&parsed.syntax())
                );
                match level.assoc {
                    // A left-associative chain parses whole, as one flat node.
                    Assoc::Left if operator.node.is_none() => {
                        assert!(parsed.errors().is_empty(), "{what}: {:?}", parsed.errors());
                    }
                    // A chain of a non-associative operator is an error, and a right-associative
                    // one is real nesting, past the limit: typed errors either way.
                    Assoc::Left | Assoc::NonAssoc | Assoc::Right => {}
                }
                every_layer(&source, &dialect);
            }
        }
    }
}

/// Binary expressions with a data type after an infix operator that takes one (`x::int`), and with a
/// subquery on either side of every infix operator that takes an expression (`x IN (SELECT 1)`,
/// `(SELECT 1) + 1`), generated from every dialect's operator table. Each keeps its operator in the
/// typed views, and a subquery is an operand.
#[test]
fn an_operator_beside_a_subquery_or_a_data_type_is_kept_in_every_dialect() {
    use chronicle::operators::{Operand, Position};
    use chronicle::spec::Primitive;
    use chronicle::views::{self, AstNode};
    for dialect in dialects() {
        let mut sources = Vec::new();
        for level in dialect.syntax().operators().levels() {
            for operator in &level.operators {
                let form = operator.form.to_string();
                match &operator.position {
                    Position::Infix(Operand::Expression) => {
                        sources.push(format!("SELECT x {form} (SELECT 1)"));
                        sources.push(format!("SELECT (SELECT 1) {form} x"));
                    }
                    Position::Infix(Operand::Primitive(Primitive::DataType)) => {
                        sources.push(format!("SELECT x {form} INT"));
                    }
                    _ => {}
                }
            }
        }
        for source in sources {
            let parsed = parse(&source, &dialect);
            let what = format!("`{source}` in {}", dialect.label());
            if parsed.errors().is_empty() {
                let binary = parsed
                    .syntax()
                    .descendants()
                    .find_map(views::BinaryExpr::cast)
                    .unwrap_or_else(|| panic!("{what}: no binary expression"));
                assert_eq!(binary.operators().count(), 1, "{what}");
            }
            every_layer(&source, &dialect);
        }
    }
}
