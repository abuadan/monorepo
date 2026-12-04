//! Expressions: a Pratt parser driven by the dialect's operator table.
//!
//! ```text
//! expr     = prefix_operator expr | atom { infix_operator expr | postfix_operator }
//! atom     = name | number | string | "(" expr ")" | "(" query ")"
//! ```
//!
//! No operator, word or precedence number appears here. The dialect's `OperatorTable` lists its
//! operators by level; this module asks it which operator begins at the next tokens (the longest
//! form wins, so `IS DISTINCT FROM` beats `IS`) and how tightly it binds, and loops accordingly.
//! A dialect that adds a level or an operator changes how expressions parse without any change here.
//!
//! The tree: an operator wraps its operands in `BinaryExpression`, `PrefixExpression` or
//! `PostfixExpression` (or a private kind the operator names), and a parenthesised expression is a
//! `ParenthesizedExpression`. Names and literals stay single tokens. Function calls and qualified
//! names arrive with W7, and symbolic operators beyond the scanner's inventory with W10.

use super::query;
use crate::error::Delimiter;
use crate::parser::Parser;
use crate::{Expectation, ParseError};
use chronicle_dialect::Dialect;
use chronicle_dialect::operators::{Binding, MAX_FORM_LEN, OpKind, Operator};
use chronicle_dialect::spec::NodeRef;
use chronicle_lexer::{TextRange, TokenKind};
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_expr(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    let dialect = parser.dialect().clone();
    expr_bp(parser, &dialect, 0)
}

/// Whether the next token can begin an expression: a name, a literal, `(`, or a prefix operator.
pub(super) fn at_expr_start(parser: &Parser<'_>) -> bool {
    parser.peek().is_some_and(|token| {
        parser.is_name_or_literal(token)
            || (token.error().is_none() && token.kind() == TokenKind::LParen)
    }) || operator_at(parser, parser.dialect(), OpKind::Prefix).is_some()
}

/// An operator found at the next tokens.
struct Found<'d> {
    operator: &'d Operator,
    binding: Binding,
    /// How many tokens its form takes.
    len: usize,
    /// From the start of its first token to the end of its last.
    span: TextRange,
}

fn operator_at<'d>(parser: &Parser<'_>, dialect: &'d Dialect, kind: OpKind) -> Option<Found<'d>> {
    let table = dialect.operators();
    let wanted = table.max_form_len().min(MAX_FORM_LEN);
    // The texts of the next tokens. A literal or a token with an error never matches an operator.
    let mut texts = [""; MAX_FORM_LEN];
    let mut count = 0;
    while count < wanted {
        let Some(token) = parser.nth(count) else {
            break;
        };
        let is_operator_text = token.error().is_none()
            && !matches!(
                token.kind(),
                TokenKind::String | TokenKind::Number | TokenKind::QuotedIdentifier
            );
        if !is_operator_text {
            break;
        }
        texts[count] = token.text;
        count += 1;
    }
    let (operator, binding, len) = table.longest_match(kind, &texts[..count])?;
    let first = parser.nth(0)?;
    let last = parser.nth(len - 1)?;
    Some(Found {
        operator,
        binding,
        len,
        span: TextRange::new(first.span.start(), last.span.end()),
    })
}

/// The kind of node an operator builds.
fn node_kind(dialect: &Dialect, operator: &Operator) -> SyntaxKind {
    if let Some(NodeRef::Private(name)) = &operator.node {
        if let Some(raw) = dialect.private_kind(name) {
            return SyntaxKind::from_raw(raw);
        }
    }
    match operator.kind {
        OpKind::Infix => SyntaxKind::BinaryExpression,
        OpKind::Prefix => SyntaxKind::PrefixExpression,
        OpKind::Postfix => SyntaxKind::PostfixExpression,
    }
}

fn expr_bp(parser: &mut Parser<'_>, dialect: &Dialect, min_bp: u8) -> Result<(), ParseError> {
    let start = parser.checkpoint();
    prefix_or_atom(parser, dialect, start)?;
    // The last infix operator applied at this level, to reject chaining a non-associative one.
    let mut previous: Option<(Binding, TextRange)> = None;
    loop {
        if let Some(found) = operator_at(parser, dialect, OpKind::Postfix)
            && found.binding.left >= min_bp
        {
            bump_tokens(parser, found.len);
            parser.start_at(start, node_kind(dialect, found.operator));
            continue;
        }
        let Some(found) = operator_at(parser, dialect, OpKind::Infix) else {
            break;
        };
        if found.binding.left < min_bp {
            break;
        }
        if found.binding.non_associative
            && let Some((before, before_span)) = previous
            && before.left == found.binding.left
        {
            return Err(ParseError::non_associative(
                &found.operator.form.join(" "),
                found.span,
                before_span,
            ));
        }
        bump_tokens(parser, found.len);
        expr_bp(parser, dialect, found.binding.right)?;
        parser.start_at(start, node_kind(dialect, found.operator));
        previous = Some((found.binding, found.span));
    }
    Ok(())
}

fn bump_tokens(parser: &mut Parser<'_>, count: usize) {
    for _ in 0..count {
        parser.bump();
    }
}

fn prefix_or_atom(
    parser: &mut Parser<'_>,
    dialect: &Dialect,
    start: usize,
) -> Result<(), ParseError> {
    if let Some(found) = operator_at(parser, dialect, OpKind::Prefix) {
        bump_tokens(parser, found.len);
        expr_bp(parser, dialect, found.binding.right)?;
        parser.start_at(start, node_kind(dialect, found.operator));
        return Ok(());
    }
    match parser.peek() {
        Some(token) if parser.is_name_or_literal(token) => {
            parser.bump_name_or_literal();
            Ok(())
        }
        Some(token) if token.error().is_none() && token.kind() == TokenKind::LParen => {
            if parser.nth_is_keyword(1, "SELECT") || parser.nth_is_keyword(1, "WITH") {
                query::parse_parenthesized_query(parser)
            } else {
                parser.start(SyntaxKind::ParenthesizedExpression);
                parser.delimited(Delimiter::Parenthesis, |parser| expr_bp(parser, dialect, 0))?;
                parser.finish();
                Ok(())
            }
        }
        _ => Err(parser.error(Expectation::Expression)),
    }
}
