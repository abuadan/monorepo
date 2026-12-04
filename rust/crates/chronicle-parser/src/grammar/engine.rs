//! The engine: parses the constructs a dialect declares, by interpreting its rules.
//!
//! ```text
//! dialect_clauses = { clause_from_the_dialect }      each at most once, in the dialect's slot order
//! table_source    = a form the dialect declares for a table in FROM
//! ```
//!
//! Nothing here knows a dialect's words. The dialect's ordered clause slots (`Dialect::select_clauses`)
//! say what can follow the core SELECT, and its table sources (`Dialect::table_sources`) say what
//! else a table can be. This module chooses a construct by up to two tokens of lookahead (the
//! longest matching form wins), checks order and repetition for clauses, and interprets the
//! construct's [`Rule`]. It always consumes at least one token for an accepted clause, because every
//! rule begins with a terminal (checked when the dialect is built).
//!
//! Not yet interpreted: `Extension` rules (named Rust extensions, W9a-B step 6) and the `DataType`
//! primitive (W7); both report an error naming what is missing rather than being skipped.

use super::{from, query};
use crate::parser::Parser;
use crate::{Expectation, NamePosition, ParseError};
use chronicle_dialect::Dialect;
use chronicle_dialect::spec::{NodeRef, Primitive, Role, Rule, Terminal};
use chronicle_lexer::{TextRange, Token, TokenKind};
use chronicle_syntax::SyntaxKind;

/// Parse the dialect's clauses that follow the core SELECT. `from` is where a `FROM` clause began,
/// if the core parsed one, so a dialect clause declared before it is reported as out of order.
pub(super) fn parse_select_clauses(
    parser: &mut Parser<'_>,
    from: Option<TextRange>,
) -> Result<(), ParseError> {
    let dialect = parser.dialect().clone();
    let slots = dialect.select_clauses();
    // Slots seen so far in this SELECT, with where each began.
    let mut seen: Vec<(usize, TextRange)> = Vec::new();
    if let Some(span) = from {
        if let Some(index) = slots.iter().position(|slot| slot.name == "from") {
            seen.push((index, span));
        }
    }
    while let Some(token) = parser.peek() {
        let Some(index) = choose(
            parser,
            &dialect,
            slots.iter().map(|slot| slot.dispatch.as_slice()),
            Partial::Choose,
        ) else {
            break;
        };
        let slot = &slots[index];
        if let Some(&(_, first)) = seen.iter().find(|(seen_index, _)| *seen_index == index) {
            return Err(ParseError::duplicate_clause(token, &slot.name, first));
        }
        if let Some(&(later, span)) = seen.iter().find(|(seen_index, _)| *seen_index > index) {
            return Err(ParseError::clause_out_of_order(
                token,
                &slot.name,
                &slots[later].name,
                span,
            ));
        }
        seen.push((index, token.span));
        let Some(spec) = &slot.spec else { break };
        parser.start(node_kind(&dialect, &spec.node));
        parse_rule(parser, &dialect, &spec.rule)?;
        parser.finish();
    }
    Ok(())
}

/// A table in `FROM` that a dialect declares a form for, if the next tokens begin one. Returns
/// whether one was parsed. Only a form that matches in full is chosen, so a table that merely
/// shares a first word with a form (a table named `unnest`) is still an ordinary name.
pub(super) fn parse_table_source(parser: &mut Parser<'_>) -> Result<bool, ParseError> {
    let dialect = parser.dialect().clone();
    let sources = dialect.table_sources();
    let keys: Vec<Vec<Vec<Terminal>>> = sources
        .iter()
        .map(|source| source.rule.dispatch_keys().into_iter().collect())
        .collect();
    let Some(index) = choose(
        parser,
        &dialect,
        keys.iter().map(Vec::as_slice),
        Partial::Reject,
    ) else {
        return Ok(false);
    };
    let source = &sources[index];
    parser.start(node_kind(&dialect, &source.node));
    parse_rule(parser, &dialect, &source.rule)?;
    parser.finish();
    Ok(true)
}

/// The kind of node a construct produces.
fn node_kind(dialect: &Dialect, node: &NodeRef) -> SyntaxKind {
    match node {
        NodeRef::Role(Role::WindowFilter) => SyntaxKind::WindowFilterClause,
        NodeRef::Role(Role::TableSource) => SyntaxKind::TableSource,
        NodeRef::Private(name) => dialect
            .private_kind(name)
            .map_or(SyntaxKind::Error, SyntaxKind::from_raw),
        // A role this engine does not know; `Role` is non-exhaustive.
        NodeRef::Role(_) => SyntaxKind::Error,
    }
}

/// Whether a form whose first terminal matches, but not the rest, is still chosen.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Partial {
    /// Yes: the error then says what that form wanted next (`expected BY`) instead of a generic
    /// "end of input".
    Choose,
    /// No: the tokens are something else, such as an ordinary name.
    Reject,
}

/// The index of the candidate whose form begins at the next token. The longest form that matches
/// in full wins; failing that, with [`Partial::Choose`], the first whose first terminal matches.
fn choose<'k>(
    parser: &Parser<'_>,
    dialect: &Dialect,
    candidates: impl Iterator<Item = &'k [Vec<Terminal>]>,
    partial_rule: Partial,
) -> Option<usize> {
    let mut full: Option<(usize, usize)> = None;
    let mut partial: Option<usize> = None;
    for (index, keys) in candidates.enumerate() {
        for key in keys {
            let Some((first, rest)) = key.split_first() else {
                continue;
            };
            if !matches_terminal(parser, dialect, 0, first) {
                continue;
            }
            partial.get_or_insert(index);
            let matches = rest
                .iter()
                .enumerate()
                .all(|(offset, terminal)| matches_terminal(parser, dialect, offset + 1, terminal));
            if matches && full.is_none_or(|(_, len)| key.len() > len) {
                full = Some((index, key.len()));
            }
        }
    }
    let partial = if partial_rule == Partial::Choose {
        partial
    } else {
        None
    };
    full.map(|(index, _)| index).or(partial)
}

fn matches_terminal(
    parser: &Parser<'_>,
    dialect: &Dialect,
    offset: usize,
    terminal: &Terminal,
) -> bool {
    let Some(token) = parser.nth(offset).filter(|token| token.error().is_none()) else {
        return false;
    };
    match terminal {
        Terminal::Word(word) => {
            token.kind() == TokenKind::Word && token.text.eq_ignore_ascii_case(word)
        }
        Terminal::Symbol(symbol) => is_symbol(token, symbol),
        Terminal::Token(name) => dialect
            .token_forms()
            .iter()
            .find(|form| &form.name == name)
            .is_some_and(|form| is_token_form(token, &form.prefix)),
    }
}

fn is_symbol(token: Token<'_>, symbol: &str) -> bool {
    !matches!(
        token.kind(),
        TokenKind::Word | TokenKind::String | TokenKind::QuotedIdentifier | TokenKind::Number
    ) && token.text == symbol
}

fn is_token_form(token: Token<'_>, prefix: &str) -> bool {
    token.kind() == TokenKind::Custom
        && token.text.len() > prefix.len()
        && token.text.starts_with(prefix)
}

/// Whether the next token could begin `rule`, with one token of lookahead.
fn starts(parser: &Parser<'_>, dialect: &Dialect, rule: &Rule) -> bool {
    match rule {
        Rule::Word(_) | Rule::Symbol(_) | Rule::Token(_) => terminal_of(rule)
            .is_some_and(|terminal| matches_terminal(parser, dialect, 0, &terminal)),
        Rule::Core(primitive) => parser.peek().is_some_and(|token| match primitive {
            Primitive::Expr => parser.is_name_or_literal(token),
            Primitive::Name | Primitive::QualifiedName => parser.is_name(token),
            Primitive::Literal => {
                token.error().is_none()
                    && matches!(token.kind(), TokenKind::Number | TokenKind::String)
            }
            Primitive::Query => {
                token.kind() == TokenKind::LParen
                    || parser.at_keyword("SELECT")
                    || parser.at_keyword("WITH")
            }
            Primitive::TableReference => parser.is_name(token) || token.kind() == TokenKind::LParen,
            _ => false,
        }),
        Rule::Extension(_) => false,
        Rule::Seq(rules) => {
            for rule in rules {
                if starts(parser, dialect, rule) {
                    return true;
                }
                if !matches!(rule, Rule::Opt(_)) {
                    return false;
                }
            }
            false
        }
        Rule::Opt(inner) => starts(parser, dialect, inner),
        Rule::OneOf(rules) => rules.iter().any(|rule| starts(parser, dialect, rule)),
        Rule::List { item, .. } => starts(parser, dialect, item),
    }
}

fn terminal_of(rule: &Rule) -> Option<Terminal> {
    match rule {
        Rule::Word(word) => Some(Terminal::Word(word.to_ascii_uppercase())),
        Rule::Symbol(symbol) => Some(Terminal::Symbol(symbol.clone())),
        Rule::Token(name) => Some(Terminal::Token(name.clone())),
        _ => None,
    }
}

/// Interpret `rule` at the next token. An error is the usual typed one: what was expected, found
/// at the token's own span.
fn parse_rule(parser: &mut Parser<'_>, dialect: &Dialect, rule: &Rule) -> Result<(), ParseError> {
    match rule {
        Rule::Word(word) => {
            if matches_terminal(
                parser,
                dialect,
                0,
                &Terminal::Word(word.to_ascii_uppercase()),
            ) {
                parser.bump();
                Ok(())
            } else {
                Err(parser.error(Expectation::Word(word.to_ascii_uppercase().into())))
            }
        }
        Rule::Symbol(symbol) => {
            if matches_terminal(parser, dialect, 0, &Terminal::Symbol(symbol.clone())) {
                parser.bump();
                Ok(())
            } else {
                Err(parser.error(Expectation::Token(symbol.as_str().into())))
            }
        }
        Rule::Token(name) => {
            if matches_terminal(parser, dialect, 0, &Terminal::Token(name.clone())) {
                parser.bump();
                Ok(())
            } else {
                let prefix = dialect
                    .token_forms()
                    .iter()
                    .find(|form| &form.name == name)
                    .map_or("", |form| form.prefix.as_str());
                Err(parser.error(Expectation::Named(format!("a `{prefix}` name").into())))
            }
        }
        Rule::Core(primitive) => parse_primitive(parser, *primitive),
        Rule::Extension(name) => Err(parser.error(Expectation::Named(
            format!("the `{name}` extension, which is not available").into(),
        ))),
        Rule::Seq(rules) => rules
            .iter()
            .try_for_each(|rule| parse_rule(parser, dialect, rule)),
        Rule::Opt(inner) => {
            if starts(parser, dialect, inner) {
                parse_rule(parser, dialect, inner)?;
            }
            Ok(())
        }
        Rule::OneOf(rules) => match rules.iter().find(|rule| starts(parser, dialect, rule)) {
            Some(rule) => parse_rule(parser, dialect, rule),
            None => Err(parser.error(Expectation::Named(describe_alternatives(rules).into()))),
        },
        Rule::List { item, sep } => {
            parse_rule(parser, dialect, item)?;
            while parser
                .peek()
                .is_some_and(|token| token.error().is_none() && is_symbol(token, sep))
            {
                parser.bump();
                parse_rule(parser, dialect, item)?;
            }
            Ok(())
        }
    }
}

fn parse_primitive(parser: &mut Parser<'_>, primitive: Primitive) -> Result<(), ParseError> {
    match primitive {
        // Until W6 an expression is a name or a literal.
        Primitive::Expr => match parser.peek() {
            Some(token) if parser.is_name_or_literal(token) => {
                parser.bump_name_or_literal();
                Ok(())
            }
            _ => Err(parser.error(Expectation::Expression)),
        },
        Primitive::Name => parser.expect_name(NamePosition::Column),
        Primitive::QualifiedName => {
            parser.expect_name(NamePosition::Column)?;
            while parser.at_kind(SyntaxKind::Dot)
                && parser.nth(1).is_some_and(|token| parser.is_name(token))
            {
                parser.bump();
                parser.bump_name();
            }
            Ok(())
        }
        Primitive::Literal => match parser.peek() {
            Some(token)
                if token.error().is_none()
                    && matches!(token.kind(), TokenKind::Number | TokenKind::String) =>
            {
                parser.bump();
                Ok(())
            }
            _ => Err(parser.error(Expectation::Named("a literal".into()))),
        },
        Primitive::Query => query::parse_query(parser, false),
        Primitive::TableReference => from::parse_table_reference(parser),
        // The data type grammar arrives with W7.
        _ => Err(parser.error(Expectation::Named(
            format!("`{}`, which is not available yet", primitive.name()).into(),
        ))),
    }
}

/// "one of `A`, `B`" from the first terminal of each alternative.
fn describe_alternatives(rules: &[Rule]) -> String {
    let mut names: Vec<String> = rules
        .iter()
        .flat_map(|rule| rule.dispatch_keys())
        .filter_map(|key| key.into_iter().next())
        .map(|terminal| match terminal {
            Terminal::Word(text) | Terminal::Symbol(text) => format!("`{text}`"),
            Terminal::Token(name) => format!("a `{name}` token"),
        })
        .collect();
    names.dedup();
    if names.is_empty() {
        "a valid alternative".to_owned()
    } else {
        format!("one of {}", names.join(", "))
    }
}
