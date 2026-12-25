//! Expressions: a Pratt parser driven by the dialect's operator table.
//!
//! ```text
//! expr     = prefix_operator expr | atom { infix_operator expr | postfix_operator }
//! atom     = path [ arguments ] | literal | literal_word | a form or a hook of the dialect
//! arguments = "(" [ "*" | query | [ set_quantifier ] expr { "," expr } ] ")"
//! ```
//!
//! No operator, word or precedence number appears here. The dialect's `OperatorTable` lists its
//! operators by level; this module asks it which operator begins at the next tokens (the longest
//! form wins, so `IS DISTINCT FROM` beats `IS`) and how tightly it binds, and loops accordingly.
//! A dialect that adds a level or an operator changes how expressions parse without any change here.
//!
//! A literal word (`NULL`, `TRUE`, `CURRENT_DATE`) is one the dialect says is a value (D73). It is
//! one only unquoted and with no `.` or `(` after it: `true.x` is a name and `true(1)` a call.
//!
//! The tree: an operator wraps its operands in `BinaryExpression`, `PrefixExpression` or
//! `PostfixExpression` (or a private kind the operator names). What a bracket holds, a row, a value
//! or a query, is a hook of the dialect. A chain of same-level, left-associative infix operators is
//! one flat `BinaryExpression` holding every operand and operator in order (`a + b - c` is one node with
//! three operands), so a tree's depth does not grow with a chain's length (M20-15); every other
//! operator nests, counted against the nesting limit. Names and literals stay single tokens. An
//! operator symbol beyond the common lexical set must be one the dialect declares in
//! `LexicalConfig::symbols`, or the dialect does not build.

use super::hooks::OperatorHook;
use super::{engine, hooks, name, query};
use crate::error::Delimiter;
use crate::hook::Entry;
use crate::operator_form::{Form, Part};
use crate::operators::{Binding, MAX_FORM_LEN, OpKind, Operand, Operator, Position};
use crate::parser::{Parser, is_literal, is_quoted_or_literal};
use crate::spec::NodeRef;
use crate::{Expectation, LiteralMeaning, NamePosition, ParseError, Syntax};
use chronicle_lexer::{TextRange, TokenKind};
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_expr(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    let syntax = parser.syntax();
    expr_bp(parser, syntax, 0)
}

/// An expression whose operators bind at least as tightly as `power`: the operand of a hook that
/// has a level.
pub(super) fn parse_operand(parser: &mut Parser<'_>, power: u8) -> Result<(), ParseError> {
    let syntax = parser.syntax();
    expr_bp(parser, syntax, power)
}

/// Whether the next token can begin an expression: a name, a literal, a prefix operator, or a form
/// or a hook of the dialect.
pub(super) fn at_expr_start(parser: &Parser<'_>) -> bool {
    let token = parser.peek();
    parser.at_name(0, first_name(parser))
        || token.is_some_and(is_literal)
        || literal_word_at(parser).is_some()
        || operator_at(parser, parser.syntax(), OpKind::Prefix).is_some()
        || engine::expression_form_at(parser).is_some()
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
    fn scan(parser: &Parser<'t>, syntax: &Syntax) -> Self {
        let wanted = syntax.operators().max_form_len().min(MAX_FORM_LEN);
        let mut texts = [""; MAX_FORM_LEN];
        let mut count = 0;
        while count < wanted {
            let Some(token) = parser.nth(count) else {
                break;
            };
            if token.error().is_some() || is_quoted_or_literal(token) {
                break;
            }
            texts[count] = token.text();
            count += 1;
        }
        Self { texts, count }
    }
}

fn operator_at<'d>(parser: &Parser<'_>, syntax: &'d Syntax, kind: OpKind) -> Option<Found<'d>> {
    operator_in(parser, syntax, &Lookahead::scan(parser, syntax), kind)
}

/// The operator of `kind` that begins at the next tokens, given their already scanned `texts`.
fn operator_in<'d>(
    parser: &Parser<'_>,
    syntax: &'d Syntax,
    look: &Lookahead<'_>,
    kind: OpKind,
) -> Option<Found<'d>> {
    let (operator, binding, len) = syntax
        .operators()
        .longest_match(kind, &look.texts[..look.count])?;
    let first = parser.nth(0)?;
    let last = parser.nth(len - 1)?;
    Some(Found {
        operator,
        binding,
        len,
        span: TextRange::new(first.span().start(), last.span().end()),
    })
}

/// The kind of node an operator builds.
fn node_kind(syntax: &Syntax, operator: &Operator) -> SyntaxKind {
    match &operator.node {
        Some(node @ NodeRef::Role(_)) => return engine::node_kind(syntax, node),
        Some(NodeRef::Private(name)) => {
            if let Some(raw) = syntax.private_kind(name.as_str()) {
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

fn expr_bp(parser: &mut Parser<'_>, syntax: &Syntax, min_bp: u8) -> Result<(), ParseError> {
    parser.nested(|parser| expr_bp_at_depth(parser, syntax, min_bp))
}

fn expr_bp_at_depth(
    parser: &mut Parser<'_>,
    syntax: &Syntax,
    min_bp: u8,
) -> Result<(), ParseError> {
    let start = parser.checkpoint();
    parser.begin_operand();
    prefix_or_atom(parser, syntax, start)?;
    let mut wraps = 0;
    let result = operators_after(parser, syntax, min_bp, start, &mut wraps);
    parser.leave_nesting_by(wraps);
    result
}

/// The postfix and infix operators after the operand that began at `start`, each wrapping
/// everything since `start`.
///
/// Each node built here wraps the one before it, one level deeper in the tree, though the parse
/// is a loop: so each counts against the nesting limit as recursion does, and `wraps` says how
/// many levels to give back. The one exception is a chain of same-level, left-associative infix
/// operators (`a + b - c`): their operands and operators join one flat node, so a tree's depth does
/// not grow with a chain's length (M20-15).
fn operators_after(
    parser: &mut Parser<'_>,
    syntax: &Syntax,
    min_bp: u8,
    start: usize,
    wraps: &mut usize,
) -> Result<(), ParseError> {
    // The last infix operator applied at this level, to reject chaining a non-associative one.
    let mut previous: Option<(Binding, TextRange)> = None;
    // The level of the flat node that wraps everything since `start`, while it is the last node
    // built here: another operator of that level joins it.
    let mut chain: Option<u8> = None;
    loop {
        parser.end_operand();
        let look = Lookahead::scan(parser, syntax);
        if let Some(hook) = operator_hook_at(parser, syntax, &look) {
            if hook.binding.left < min_bp {
                break;
            }
            check_associative(&hook.binding, hook.span, previous, || {
                hooks::form_at(parser, hook.slot)
            })?;
            parser.enter_nesting()?;
            *wraps += 1;
            let entry = Entry::AfterOperand {
                left: start,
                operand_power: hook.binding.right,
            };
            hooks::run_hook(parser, hook.slot, entry)?;
            chain = None;
            previous = Some((hook.binding, hook.span));
            continue;
        }
        if let Some(found) = operator_in(parser, syntax, &look, OpKind::Postfix)
            && found.binding.left >= min_bp
        {
            parser.enter_nesting()?;
            *wraps += 1;
            bump_tokens(parser, found.len);
            parser.start_at(start, node_kind(syntax, found.operator));
            chain = None;
            continue;
        }
        let Some(found) = operator_in(parser, syntax, &look, OpKind::Infix) else {
            break;
        };
        if found.binding.left < min_bp {
            break;
        }
        check_associative(&found.binding, found.span, previous, || {
            found.operator.form.clone()
        })?;
        let chains = is_chain_operator(&found);
        if chains && chain == Some(found.binding.left) && parser.reopen_last() {
            bump_tokens(parser, found.len);
            expr_bp(parser, syntax, found.binding.right)?;
            parser.finish();
            previous = Some((found.binding, found.span));
            continue;
        }
        parser.enter_nesting()?;
        *wraps += 1;
        bump_tokens(parser, found.len);
        let mut third = false;
        match &found.operator.position {
            Position::Infix(Operand::Primitive(primitive)) => {
                engine::parse_primitive(parser, *primitive)?;
            }
            Position::Infix(Operand::Ternary {
                separator,
                optional,
            }) => {
                expr_bp(parser, syntax, found.binding.right)?;
                // An optional third operand (`LIKE ... ESCAPE ...`) is there only if its
                // separator is.
                if !*optional || at_form(parser, separator) {
                    expect_form(parser, separator)?;
                    expr_bp(parser, syntax, found.binding.right)?;
                    third = true;
                }
            }
            Position::Infix(Operand::Expression) | Position::Prefix | Position::Postfix => {
                expr_bp(parser, syntax, found.binding.right)?;
            }
        }
        let kind = if third && found.operator.node.is_none() {
            SyntaxKind::TernaryExpression
        } else {
            node_kind(syntax, found.operator)
        };
        parser.start_at(start, kind);
        chain = chains.then_some(found.binding.left);
        previous = Some((found.binding, found.span));
    }
    Ok(())
}

/// The infix or postfix hook at the next tokens, unless an operator of the table takes as many of
/// them or more.
fn operator_hook_at<'d>(
    parser: &Parser<'d>,
    syntax: &Syntax,
    look: &Lookahead<'_>,
) -> Option<OperatorHook<'d>> {
    let hook = hooks::operator_hook_at(parser)?;
    let longer = |kind| {
        operator_in(parser, syntax, look, kind).is_none_or(|operator| hook.len > operator.len)
    };
    (longer(OpKind::Postfix) && longer(OpKind::Infix)).then_some(hook)
}

/// Fail if an operator that binds as `binding` cannot follow `previous`, one of the same
/// non-associative level. `form` is what the operator is written as.
fn check_associative(
    binding: &Binding,
    span: TextRange,
    previous: Option<(Binding, TextRange)>,
    form: impl FnOnce() -> Form,
) -> Result<(), ParseError> {
    match previous {
        Some((before, before_span)) if binding.non_associative && before.left == binding.left => {
            Err(ParseError::non_associative(&form(), span, before_span))
        }
        _ => Ok(()),
    }
}

/// Whether `found` joins a flat chain of its level: a left-associative infix operator with an
/// expression on its right that builds the core `BinaryExpression` (`+`, `AND`, `||`). A
/// non-associative or right-associative operator, a private node, a three-operand form and an
/// operator whose right side is not an expression (`::`, `OVER`) each build their own node.
fn is_chain_operator(found: &Found<'_>) -> bool {
    found.operator.position == Position::Infix(Operand::Expression)
        && found.operator.node.is_none()
        && !found.binding.non_associative
        && found.binding.right > found.binding.left
}

/// Whether the next tokens are the parts of `form`.
fn at_form(parser: &Parser<'_>, form: &Form) -> bool {
    form.parts().iter().enumerate().all(|(offset, part)| {
        parser.nth(offset).is_some_and(|token| {
            token.error().is_none() && !is_quoted_or_literal(token) && part.matches(token.text())
        })
    })
}

/// Consume the parts of `form`, which a three-operand operator needs between its second and third
/// operands (`AND` in `BETWEEN a AND b`).
fn expect_form(parser: &mut Parser<'_>, form: &Form) -> Result<(), ParseError> {
    for part in form.parts() {
        let matches = parser.peek().is_some_and(|token| {
            token.error().is_none() && !is_quoted_or_literal(token) && part.matches(token.text())
        });
        if !matches {
            return Err(parser.error(match part {
                Part::Word(word) => Expectation::Word(word.clone()),
                Part::Symbol(symbol) => Expectation::Symbol(symbol.clone()),
            }));
        }
        parser.bump_operator_part();
    }
    Ok(())
}

/// Consume the `count` tokens of an operator's form. A word in a form is a keyword of the
/// operator, whether or not the dialect reserves it (D91).
fn bump_tokens(parser: &mut Parser<'_>, count: usize) {
    for _ in 0..count {
        parser.bump_operator_part();
    }
}

fn prefix_or_atom(
    parser: &mut Parser<'_>,
    syntax: &Syntax,
    start: usize,
) -> Result<(), ParseError> {
    // A form the dialect declares (`CAST(...)`, `CASE ... END`) or a hook wins over a name, but
    // only if it matches in full; a hook wins over a prefix operator with fewer words.
    let form = engine::expression_form_at(parser);
    let operator = operator_at(parser, syntax, OpKind::Prefix).filter(|operator| {
        !form
            .as_ref()
            .is_some_and(|form| form.is_hook() && form.len > operator.len)
    });
    if let Some(found) = operator {
        bump_tokens(parser, found.len);
        expr_bp(parser, syntax, found.binding.right)?;
        parser.start_at(start, node_kind(syntax, found.operator));
        return Ok(());
    }
    if let Some(form) = form {
        return form.parse(parser);
    }
    if let Some(meaning) = literal_word_at(parser) {
        parser.start(meaning.node_kind());
        parser.bump_keyword();
        parser.finish();
        return Ok(());
    }
    match parser.peek() {
        Some(token) if parser.is_name(token, first_name(parser)) => {
            // A name is a column, or the name of a function if arguments follow.
            let path = name::parse_names(parser, SyntaxKind::NameRef, first_name(parser))?;
            let called = parser.at_kind(SyntaxKind::LParen);
            path.check_depth(
                parser,
                if called {
                    NamePosition::Function
                } else {
                    NamePosition::Column
                },
            );
            if called {
                parse_arg_list(parser, syntax)?;
                parser.start_at(start, SyntaxKind::CallExpr);
            } else {
                parser.start_at(start, SyntaxKind::ColumnRef);
            }
            Ok(())
        }
        Some(token) if is_literal(token) => {
            name::bump_literal(parser);
            Ok(())
        }
        _ => Err(parser.error(Expectation::Expression)),
    }
}

/// What the name that an expression begins with is, as far as the token after it tells: a
/// function's with `(` there, else a column's or the first of a path.
fn first_name(parser: &Parser<'_>) -> NamePosition {
    match parser.nth(1).map(|token| token.kind()) {
        Some(TokenKind::LParen) => NamePosition::Function,
        _ => NamePosition::Operand,
    }
}

/// What the next token stands for if it is a literal word of the dialect, whether or not the
/// dialect reserves it. A `.` after it makes it a name, and a `(` the name of a function.
fn literal_word_at(parser: &Parser<'_>) -> Option<LiteralMeaning> {
    let word = parser
        .peek()
        .filter(|token| token.kind() == TokenKind::Word && token.error().is_none())?;
    let meaning = parser.syntax().literal_meaning(word.text())?;
    let is_name = parser
        .nth(1)
        .is_some_and(|next| matches!(next.kind(), TokenKind::Dot | TokenKind::LParen));
    (!is_name).then_some(meaning)
}

/// `( [ set_quantifier ] expr {, expr} )`, `( * )`, `()`, or `( query )` in a dialect that has it.
fn parse_arg_list(parser: &mut Parser<'_>, syntax: &Syntax) -> Result<(), ParseError> {
    parser.start(SyntaxKind::ArgList);
    parser.delimited(Delimiter::Parenthesis, |parser| {
        if parser.at_kind(SyntaxKind::RParen) {
            return Ok(());
        }
        if parser.eat_kind(SyntaxKind::Star) {
            return Ok(());
        }
        if syntax.structure().query_arguments && query::at_query_words(parser, 0) {
            return query::parse_query(parser);
        }
        query::eat_set_quantifier(parser);
        expr_bp(parser, syntax, 0)?;
        while parser.eat_kind(SyntaxKind::Comma) {
            expr_bp(parser, syntax, 0)?;
        }
        Ok(())
    })?;
    parser.finish();
    Ok(())
}
