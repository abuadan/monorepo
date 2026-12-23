//! ANSI's grammar, and what a dialect over it can change: the tree, the errors and their spans.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle_authoring::lexical::{IdentifierQuote, LexicalConfig};
use chronicle_authoring::names::{ClauseKey, Name, NodeName};
use chronicle_authoring::operator_form::{Symbol, Word};
use chronicle_authoring::operators::{Assoc, Level, LevelPlacement, Operator};
use chronicle_authoring::spec::{
    self, Anchor, ClauseSpec, FormSpec, NodeRef, Role, Rule, SourceSpec, Terminal,
};
use chronicle_authoring::{
    Dialect, DialectBuilder, DialectError, Expectation, FoundToken, Help, Keyword, MAX_DEPTH,
    ParseErrorKind, SourceText, SyntaxElement, SyntaxKind, SyntaxNode, TextRange, TextSize,
    TokenKind, name, node_name, parse, render_parse_error,
};
use chronicle_dialects::ansi::{self, OperatorLevel};

mod basics;
mod chains;
mod clauses;
mod expressions;
mod extending;
mod extensions;
mod fetch;
mod joins;
mod lexical;
mod names;
mod queries;
mod recovery;
mod statements;
mod types;
mod unicode;
mod windows_and_calls;
mod words;

/// A dialect over ANSI, with `lexical` as its lexing.
fn over_ansi(name: &str, lexical: LexicalConfig) -> DialectBuilder {
    Dialect::builder(name, lexical).extends(&ansi::dialect())
}

/// What ANSI expects where a statement must begin.
fn statement() -> Expectation {
    Expectation::Statement(["SELECT", "WITH", "CREATE"].map(Word::other).into())
}

/// What ANSI expects after a complete statement: `;` or the end of input.
fn statement_end() -> Expectation {
    Expectation::StatementEnd(ansi::dialect().syntax().separators().into())
}

/// ANSI's lexing with `@` as a word prefix, so `@stage` is one `PrefixedWord` token.
fn ansi_lexing_with_at() -> LexicalConfig {
    LexicalConfig {
        word_prefixes: vec![Symbol::At],
        ..ansi::dialect().lexical().clone()
    }
}

fn text_range(start: usize, end: usize) -> TextRange {
    TextRange::new(
        TextSize::from(u32::try_from(start).unwrap()),
        TextSize::from(u32::try_from(end).unwrap()),
    )
}

/// A test dialect with a `QUALIFY` clause after `HAVING` and `@stage` table sources: one clause
/// slot, one token form and one table source, built through the public builder. (Snowflake's own
/// definition lives in `chronicle-dialects`, which the parser cannot depend on.)
fn qualify_and_stage() -> Dialect {
    over_ansi("qualify-and-stage", ansi_lexing_with_at())
        .reserve([Word::other("QUALIFY")])
        .token_form(name!("stage"), Symbol::At)
        .table_source(SourceSpec::new(
            name!("stage_reference"),
            NodeRef::Private(node_name!("StageReference")),
            spec::token(name!("stage")),
        ))
        .select_clause::<ansi::Select>(ClauseSpec::new(
            name!("qualify"),
            Anchor::After(ansi::Having.into()),
            NodeRef::Role(Role::WindowFilter),
            spec::seq([spec::word(Word::other("QUALIFY")), spec::expr()]),
        ))
        .build()
        .unwrap()
}

fn is_trivia_kind(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
    )
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<chronicle_authoring::Parse>();
};

fn clause(name: &str, anchor: Anchor, node: NodeRef, rule: Rule) -> ClauseSpec {
    ClauseSpec::new(Name::new(name).unwrap(), anchor, node, rule)
}

fn after(name: &str) -> Anchor {
    Anchor::After(ClauseKey::from(Name::new(name).unwrap()))
}

fn private(name: &str) -> NodeRef {
    NodeRef::Private(NodeName::new(name).unwrap())
}

fn kinds_in(parse: &chronicle_authoring::Parse) -> Vec<SyntaxKind> {
    parse
        .syntax()
        .descendants()
        .map(|node| node.kind())
        .collect()
}

fn first_error(source: &str, dialect: &Dialect) -> chronicle_authoring::ParseError {
    parse(source, dialect)
        .into_result()
        .unwrap_err()
        .first()
        .clone()
}

/// How the first select item of `SELECT <expression>` grouped.
fn grouping(expression: &str, dialect: &Dialect) -> String {
    let source = format!("SELECT {expression}");
    let parsed = parse(&source, dialect)
        .into_result()
        .unwrap_or_else(|e| panic!("{source}: {e:?}"));
    assert_eq!(parsed.syntax().text().to_string(), source);
    let item = parsed
        .syntax()
        .descendants()
        .find(|node| node.kind() == SyntaxKind::SelectItem)
        .unwrap();
    sexpr(item.first_child_or_token().unwrap())
}

fn kinds_of(source: &str, dialect: &Dialect, wanted: &[SyntaxKind]) -> Vec<(SyntaxKind, String)> {
    parse(source, dialect)
        .into_result()
        .unwrap_or_else(|e| panic!("{source}: {e:?}"))
        .syntax()
        .descendants()
        .filter(|node| wanted.contains(&node.kind()))
        .map(|node| (node.kind(), node.text().to_string()))
        .collect()
}

fn recovered(source: &str) -> chronicle_authoring::Parse {
    let parsed = parse(source, &ansi::dialect());
    assert_eq!(parsed.syntax().text().to_string(), source, "stays lossless");
    parsed
}

fn nodes(parsed: &chronicle_authoring::Parse, kind: SyntaxKind) -> Vec<String> {
    parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == kind)
        .map(|node| node.text().to_string())
        .collect()
}

/// An expression as a parenthesised prefix-notation string, showing exactly how it grouped.
/// A `(...)` in the source prints as `[...]`.
fn sexpr(element: SyntaxElement) -> String {
    let SyntaxElement::Node(node) = element else {
        return element.to_string();
    };
    let parts: Vec<SyntaxElement> = node
        .children_with_tokens()
        .filter(|part| {
            !matches!(
                part.kind(),
                SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
            )
        })
        .collect();
    let words = |parts: &[SyntaxElement]| {
        parts
            .iter()
            .map(|part| part.to_string())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let last = parts.len().saturating_sub(1);
    match node.kind() {
        SyntaxKind::PrefixExpression => {
            format!("({} {})", words(&parts[..last]), sexpr(parts[last].clone()))
        }
        SyntaxKind::PostfixExpression => {
            format!("({} {})", words(&parts[1..]), sexpr(parts[0].clone()))
        }
        SyntaxKind::ParenthesizedExpression => format!(
            "[{}]",
            parts[1..last]
                .iter()
                .filter(|part| part.kind() != SyntaxKind::Comma)
                .map(|part| sexpr(part.clone()))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        // Three operands: the keywords but the last are the operator, the rest are operands.
        SyntaxKind::TernaryExpression => {
            let keywords: Vec<_> = parts
                .iter()
                .filter(|part| part.kind() == SyntaxKind::Keyword)
                .collect();
            let operator = keywords[..keywords.len() - 1]
                .iter()
                .map(|part| part.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            let operands = parts
                .iter()
                .filter(|part| part.kind() != SyntaxKind::Keyword)
                .map(|part| sexpr(part.clone()))
                .collect::<Vec<_>>()
                .join(" ");
            format!("({operator} {operands})")
        }
        // A chain of same-level operators is one flat node (M20-15): `(chain a + b - c)` when it
        // has more than one operator, `(+ a b)` when it has one.
        SyntaxKind::BinaryExpression => {
            let mut operands = Vec::new();
            let mut operators: Vec<Vec<String>> = Vec::new();
            let mut after_operand = false;
            for part in &parts {
                if is_chain_operand(part) {
                    operands.push(sexpr(part.clone()));
                    after_operand = true;
                } else {
                    if after_operand {
                        operators.push(Vec::new());
                        after_operand = false;
                    }
                    if let Some(operator) = operators.last_mut() {
                        operator.push(part.to_string());
                    }
                }
            }
            if let ([left, right], [operator]) = (operands.as_slice(), operators.as_slice()) {
                format!("({} {left} {right})", operator.join(" "))
            } else {
                let mut chain = vec!["(chain".to_owned()];
                for (index, operand) in operands.iter().enumerate() {
                    if index > 0 {
                        chain.push(operators[index - 1].join(" "));
                    }
                    chain.push(operand.clone());
                }
                format!("{})", chain.join(" "))
            }
        }
        // A dialect's private expression kinds, which have the binary shape.
        kind if !kind.is_core() => format!(
            "({} {} {})",
            words(&parts[1..last]),
            sexpr(parts[0].clone()),
            sexpr(parts[last].clone())
        ),
        _ => node.text().to_string(),
    }
}

/// Whether `part` of a binary expression is an operand: a node, or a literal or name token. The
/// rest (operator symbols and words) are its operators.
fn is_chain_operand(part: &SyntaxElement) -> bool {
    match part {
        SyntaxElement::Node(_) => true,
        SyntaxElement::Token(token) => matches!(
            token.kind(),
            SyntaxKind::Number
                | SyntaxKind::String
                | SyntaxKind::Parameter
                | SyntaxKind::QuotedIdentifier
        ),
    }
}
