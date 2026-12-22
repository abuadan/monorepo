//! Invariants checked over generated inputs (chronicle/conventions.md, code style: tests).
//!
//! The generator is dependency-free: it enumerates every concatenation of up to
//! `depth` atoms from a small alphabet chosen to hit the awkward lexical edges
//! (quotes, comment openers, dollar tags, multibyte characters, stray symbols).
//! Depth 3 (about 40k inputs) runs by default. Set `CHRONICLE_INVARIANT_DEPTH=4`
//! for a deeper, slower sweep (about 1.3M inputs).

use chronicle::{Dialect, Lexer, SourceText, parse};
use chronicle_dialects::Registry;
use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

const ATOMS: &[&str] = &[
    "SELECT",
    " ",
    "\n",
    "\t",
    "x",
    "é",
    "日",
    "'",
    "\"",
    "`",
    "[",
    "]",
    "$",
    "$a$",
    "--",
    "/*",
    "*/",
    "1",
    "1e",
    "+",
    "-",
    ".",
    ",",
    "(",
    ")",
    ";",
    "<",
    ">",
    "=",
    "|",
    "::",
    "@",
    "£",
    "\u{00a0}",
    "U&",
    "\\",
    "_",
    "0x",
    "!",
    "&",
    " UESCAPE ",
    // A literal in place, so three atoms reach the escape check beside non-ASCII text.
    "SELECT U&'\\0é",
];

/// Every built-in dialect.
fn dialects() -> Vec<Dialect> {
    let registry = Registry::builtin();
    registry
        .names()
        .map(|name| registry.get(name).unwrap())
        .collect()
}

fn depth() -> usize {
    std::env::var("CHRONICLE_INVARIANT_DEPTH")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3)
}

/// Every concatenation of `1..=max_atoms` atoms, in a fixed order.
fn all_inputs(max_atoms: usize) -> impl Iterator<Item = String> {
    (1..=max_atoms).flat_map(|len| {
        let total = ATOMS.len().pow(u32::try_from(len).unwrap());
        (0..total).map(move |mut n| {
            let mut input = String::new();
            for _ in 0..len {
                input.push_str(ATOMS[n % ATOMS.len()]);
                n /= ATOMS.len();
            }
            input
        })
    })
}

/// Run `check` on every generated input. On failure or panic, print the offending
/// input first so the minimal reproduction is visible in the test output.
fn check_all(name: &str, mut check: impl FnMut(&str)) {
    for input in all_inputs(depth()) {
        if let Err(payload) = catch_unwind(AssertUnwindSafe(|| check(&input))) {
            eprintln!("{name}: invariant failed for input {input:?}");
            resume_unwind(payload);
        }
    }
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

#[test]
fn lexer_is_lossless_ordered_and_makes_progress() {
    for dialect in dialects() {
        check_all("lexer", |input| {
            let mut offset = 0_usize;
            let mut rebuilt = String::new();
            for token in lex_all(input, &dialect) {
                let start = usize::from(token.span.start());
                let end = usize::from(token.span.end());
                assert_eq!(start, offset, "gap or overlap before {:?}", token.text);
                assert!(end > start, "zero-length token");
                assert!(input.is_char_boundary(end), "token ends inside a character");
                assert_eq!(token.text, &input[start..end], "text does not match span");
                rebuilt.push_str(token.text);
                offset = end;
            }
            assert_eq!(offset, input.len(), "lexer stopped before the end of input");
            assert_eq!(rebuilt, input);
        });
    }
}

#[test]
fn parse_is_lossless_and_never_panics() {
    for dialect in dialects() {
        check_all("parse", |input| {
            let output = parse(input, &dialect);
            assert_eq!(output.syntax().text().to_string(), input);
            assert_eq!(
                parse(input, &dialect).into_result().is_ok(),
                output.errors().is_empty(),
                "into_result disagrees with errors() about success"
            );
        });
    }
}

#[test]
fn error_spans_are_in_bounds_and_token_aligned() {
    for dialect in dialects() {
        check_all("error spans", |input| {
            let output = parse(input, &dialect);
            let mut edges: HashSet<usize> = HashSet::from([0, input.len()]);
            for token in lex_all(input, &dialect) {
                edges.insert(usize::from(token.span.start()));
                edges.insert(usize::from(token.span.end()));
            }
            for error in output.errors() {
                let start = usize::from(error.span().start());
                let end = usize::from(error.span().end());
                assert!(start <= end && end <= input.len(), "out of bounds: {error}");
                assert!(
                    input.is_char_boundary(start) && input.is_char_boundary(end),
                    "span splits a character: {error}"
                );
                // R8's one exception: a bad escape is reported at the escape, inside its token.
                if error.code().as_str() == "chronicle::parse::invalid_unicode_escape" {
                    assert!(
                        lex_all(input, &dialect).iter().any(|token| {
                            token.span.start() <= error.span().start()
                                && error.span().end() <= token.span.end()
                        }),
                        "escape span is not inside one token ({start}..{end}): {error}"
                    );
                    continue;
                }
                assert!(
                    edges.contains(&start) && edges.contains(&end),
                    "span is not token-aligned ({start}..{end}): {error}"
                );
            }
        });
    }
}

// M20-15: no input aborts the process. A chain of same-level, left-associative operators is one
// flat node, so walks over the tree recurse only as deep as real nesting, which the parser bounds.
// These run on the test thread, with the default test-thread stack.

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

/// The long inputs of M20-15's "Done when": chains of `+`, `AND` and `||`, a chain of `=`
/// comparisons each in parentheses, chains of set operations, and `=` comparisons nested in
/// parentheses on the left, which is real nesting and ends in the nesting error.
fn long_inputs() -> Vec<(&'static str, String)> {
    let nested = format!("SELECT {}x = 1{}", "(".repeat(LONG), ") = 1".repeat(LONG));
    vec![
        ("+", chain("1", "+", LONG)),
        ("AND", chain("x", "AND", LONG)),
        ("||", chain("'a'", "||", LONG)),
        ("(=) AND", chain("(x = 1)", "AND", LONG)),
        ("UNION", chain("1", "UNION SELECT", LONG)),
        ("UNION and INTERSECT", alternating_set_operations(LONG)),
        ("nested (=)", nested),
    ]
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
    assert!(
        tree_depth(&root) < 1_000,
        "tree depth {}",
        tree_depth(&root)
    );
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
    let statements = chronicle::ast::lower(&parsed, dialect.name_rules(), chronicle::FileId(0));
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

#[test]
fn a_two_hundred_thousand_term_chain_runs_through_every_library_layer_in_every_dialect() {
    for dialect in dialects() {
        for (name, source) in long_inputs() {
            let parsed = parse(&source, &dialect);
            if name == "nested (=)" {
                assert_eq!(
                    parsed.errors()[0].code().as_str(),
                    "chronicle::parse::nesting_too_deep",
                    "{}",
                    dialect.label()
                );
            } else {
                assert!(
                    parsed.errors().is_empty(),
                    "{name} in {}: {:?}",
                    dialect.label(),
                    parsed.errors().first()
                );
            }
            every_layer(&source, &dialect);
        }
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
