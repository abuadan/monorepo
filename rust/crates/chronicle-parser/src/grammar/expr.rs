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

use super::{engine, name, query};
use crate::error::Delimiter;
use crate::keywords::Keyword;
use crate::parser::{Parser, is_literal, is_quoted_or_literal};
use crate::{Expectation, NamePosition, ParseError};
use chronicle_dialect::Dialect;
use chronicle_dialect::operators::{
    Binding, LeftOperand, MAX_FORM_LEN, OpKind, Operand, Operator, Position,
};
use chronicle_dialect::spec::NodeRef;
use chronicle_lexer::{TextRange, TokenKind};
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_expr(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    let dialect = parser.dialect();
    expr_bp(parser, dialect, 0)
}

/// Whether the next token can begin an expression: a name, a literal, `(`, or a prefix operator.
pub(super) fn at_expr_start(parser: &Parser<'_>) -> bool {
    parser.peek().is_some_and(|token| {
        parser.is_name_or_literal(token)
            || (token.error().is_none() && token.kind() == TokenKind::LParen)
    }) || operator_at(parser, parser.dialect(), OpKind::Prefix).is_some()
        || engine::at_expression_form(parser)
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

/// The texts of the next tokens that could belong to an operator form. A literal, a quoted name or a
/// token with an error never does, so the scan stops before it.
struct Lookahead<'t> {
    texts: [&'t str; MAX_FORM_LEN],
    count: usize,
}

impl<'t> Lookahead<'t> {
    fn scan(parser: &Parser<'t>, dialect: &Dialect) -> Self {
        let wanted = dialect.operators().max_form_len().min(MAX_FORM_LEN);
        let mut texts = [""; MAX_FORM_LEN];
        let mut count = 0;
        while count < wanted {
            let Some(token) = parser.nth(count) else {
                break;
            };
            if token.error().is_some() || is_quoted_or_literal(token.kind()) {
                break;
            }
            texts[count] = token.text;
            count += 1;
        }
        Self { texts, count }
    }
}

fn operator_at<'d>(parser: &Parser<'_>, dialect: &'d Dialect, kind: OpKind) -> Option<Found<'d>> {
    operator_in(parser, dialect, &Lookahead::scan(parser, dialect), kind)
}

/// The operator of `kind` that begins at the next tokens, given their already scanned `texts`.
fn operator_in<'d>(
    parser: &Parser<'_>,
    dialect: &'d Dialect,
    look: &Lookahead<'_>,
    kind: OpKind,
) -> Option<Found<'d>> {
    let (operator, binding, len) = dialect
        .operators()
        .longest_match(kind, &look.texts[..look.count])?;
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
    match &operator.node {
        Some(node @ NodeRef::Role(_)) => return engine::node_kind(dialect, node),
        Some(NodeRef::Private(name)) => {
            if let Some(raw) = dialect.private_kind(name) {
                return SyntaxKind::from_raw(raw);
            }
        }
        None => {}
    }
    match &operator.position {
        Position::Infix(Operand::Ternary {
            optional: false, ..
        }) => SyntaxKind::TernaryExpression,
        Position::Infix(_) => SyntaxKind::BinaryExpression,
        Position::Prefix => SyntaxKind::PrefixExpression,
        Position::Postfix => SyntaxKind::PostfixExpression,
    }
}

fn expr_bp(parser: &mut Parser<'_>, dialect: &Dialect, min_bp: u8) -> Result<(), ParseError> {
    parser.nested(|parser| expr_bp_at_depth(parser, dialect, min_bp))
}

fn expr_bp_at_depth(
    parser: &mut Parser<'_>,
    dialect: &Dialect,
    min_bp: u8,
) -> Result<(), ParseError> {
    let start = parser.checkpoint();
    prefix_or_atom(parser, dialect, start)?;
    // The last infix operator applied at this level, to reject chaining a non-associative one.
    let mut previous: Option<(Binding, TextRange)> = None;
    loop {
        let look = Lookahead::scan(parser, dialect);
        if let Some(found) = operator_in(parser, dialect, &look, OpKind::Postfix)
            && found.binding.left >= min_bp
        {
            bump_tokens(parser, found.len);
            parser.start_at(start, node_kind(dialect, found.operator));
            continue;
        }
        let Some(found) = operator_in(parser, dialect, &look, OpKind::Infix) else {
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
        if found.operator.left == LeftOperand::Call
            && parser.node_kind_at(start) != Some(SyntaxKind::CallExpr)
        {
            return Err(ParseError::needs_call(
                &found.operator.form.join(" "),
                found.span,
            ));
        }
        bump_tokens(parser, found.len);
        let mut third = false;
        match &found.operator.position {
            Position::Infix(Operand::Rule(rule)) => {
                engine::parse_rule(parser, dialect, rule)?;
            }
            Position::Infix(Operand::Primitive(primitive)) => {
                engine::parse_primitive(parser, *primitive)?;
            }
            Position::Infix(Operand::Ternary {
                separator,
                optional,
            }) => {
                expr_bp(parser, dialect, found.binding.right)?;
                // An optional third operand (`LIKE ... ESCAPE ...`) is there only if its
                // separator is.
                if !*optional || at_form(parser, separator) {
                    expect_form(parser, separator)?;
                    expr_bp(parser, dialect, found.binding.right)?;
                    third = true;
                }
            }
            Position::Infix(Operand::Expression) | Position::Prefix | Position::Postfix => {
                expr_bp(parser, dialect, found.binding.right)?;
            }
        }
        let kind = if third && found.operator.node.is_none() {
            SyntaxKind::TernaryExpression
        } else {
            node_kind(dialect, found.operator)
        };
        parser.start_at(start, kind);
        previous = Some((found.binding, found.span));
    }
    Ok(())
}

/// Whether the next tokens are the words and symbols of `form`.
fn at_form(parser: &Parser<'_>, form: &[String]) -> bool {
    form.iter().enumerate().all(|(offset, text)| {
        parser.nth(offset).is_some_and(|token| {
            token.error().is_none()
                && !is_quoted_or_literal(token.kind())
                && token.text.eq_ignore_ascii_case(text)
        })
    })
}

/// Consume the words and symbols of `form`, which a three-operand operator needs between its
/// second and third operands (`AND` in `BETWEEN a AND b`).
fn expect_form(parser: &mut Parser<'_>, form: &[String]) -> Result<(), ParseError> {
    for text in form {
        let matches = parser.peek().is_some_and(|token| {
            token.error().is_none()
                && !is_quoted_or_literal(token.kind())
                && token.text.eq_ignore_ascii_case(text)
        });
        if !matches {
            return Err(
                parser.error(if text.starts_with(|c: char| c.is_ascii_alphabetic()) {
                    Expectation::Word(text.to_ascii_uppercase().into())
                } else {
                    Expectation::Token(text.as_str().into())
                }),
            );
        }
        parser.bump();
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
    // A form the dialect declares (`CAST(...)`, `CASE ... END`) wins over a name, but only if it
    // matches in full.
    if engine::parse_expression_form(parser)? {
        return Ok(());
    }
    match parser.peek() {
        Some(token) if parser.is_name(token) => {
            // A name is a column, or the name of a function if arguments follow.
            name::parse_path(parser, NamePosition::Column)?;
            if parser.at_kind(SyntaxKind::LParen) {
                parse_arg_list(parser, dialect)?;
                parser.start_at(start, SyntaxKind::CallExpr);
            } else {
                parser.start_at(start, SyntaxKind::ColumnRef);
            }
            Ok(())
        }
        Some(token) if is_literal(token) => {
            parser.bump();
            Ok(())
        }
        Some(token) if token.error().is_none() && token.kind() == TokenKind::LParen => {
            if parser.nth_is_keyword(1, Keyword::Select) || parser.nth_is_keyword(1, Keyword::With)
            {
                query::parse_parenthesized_query(parser)
            } else {
                // More than one expression is a row, as in `(a, b) IN ((1, 2))`.
                parser.start(SyntaxKind::ParenthesizedExpression);
                parser.delimited(Delimiter::Parenthesis, |parser| {
                    expr_bp(parser, dialect, 0)?;
                    while parser.at_kind(SyntaxKind::Comma) {
                        parser.bump();
                        expr_bp(parser, dialect, 0)?;
                    }
                    Ok(())
                })?;
                parser.finish();
                Ok(())
            }
        }
        _ => Err(parser.error(Expectation::Expression)),
    }
}

/// `( [DISTINCT | ALL] expr {, expr} )`, `( * )`, `( query )` or `()`.
fn parse_arg_list(parser: &mut Parser<'_>, dialect: &Dialect) -> Result<(), ParseError> {
    parser.start(SyntaxKind::ArgList);
    parser.delimited(Delimiter::Parenthesis, |parser| {
        if parser.at_kind(SyntaxKind::RParen) {
            return Ok(());
        }
        if parser.at_kind(SyntaxKind::Star) {
            parser.bump();
            return Ok(());
        }
        if parser.at_keyword(Keyword::Select) || parser.at_keyword(Keyword::With) {
            return query::parse_query(parser);
        }
        if parser.at_keyword(Keyword::Distinct) || parser.at_keyword(Keyword::All) {
            parser.bump();
        }
        expr_bp(parser, dialect, 0)?;
        while parser.at_kind(SyntaxKind::Comma) {
            parser.bump();
            expr_bp(parser, dialect, 0)?;
        }
        Ok(())
    })?;
    parser.finish();
    Ok(())
}
