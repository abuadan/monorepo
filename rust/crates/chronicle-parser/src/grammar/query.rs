//! Queries: the terms of a query, and the set operators between them.
//!
//! A query describes a table of result rows. Its operands are *query terms* (`SELECT`, a query in
//! brackets), which set operators such as `UNION` combine. What stands around the whole, such as
//! `WITH` before it and `ORDER BY` after it, is the dialect's *query hook*. The terms, the query hook
//! and the operators are all the dialect's; this module owns only how they fit together.
//!
//! ```text
//! query          = the dialect's query hook, which holds one set_expression | set_expression
//! set_expression = query_term { set_operator [ set_quantifier ] set_expression }   by precedence
//! query_term     = a hook of the dialect
//! set_operator   = a word the dialect declares, at the level it declares
//! set_quantifier = a word the dialect declares
//! ```
//!
//! The tree is as shallow as the grammar allows. A lone query term has no wrapper. A chain of
//! operators on one level is one `SetOperation`: its operands with the operators between them, in
//! order (M20-15).

use super::{engine, hooks};
use crate::hook::Entry;
use crate::operator_form::Word;
use crate::parser::Parser;
use crate::spec::Terminal;
use crate::{Expectation, ParseError};
use chronicle_syntax::SyntaxKind;

/// The binding powers of the set operator at the next token, from the dialect's table.
fn set_operator_at(p: &Parser<'_>) -> Option<(u8, u8)> {
    let operators = p.syntax().set_operators();
    operators
        .words()
        .find(|word| p.nth_is_word(0, word.text()))
        .and_then(|word| operators.binding(word))
}

/// Whether the next token ends what is being parsed inside a query: the end of the statement, a set
/// operator, or the start of a clause of the query.
pub(super) fn at_clause_boundary(p: &Parser<'_>) -> bool {
    engine::at_terminator(p) || set_operator_at(p).is_some() || engine::at_query_clause(p)
}

/// Whether the next tokens can begin a query.
pub(super) fn at_query_start(p: &Parser<'_>) -> bool {
    engine::at_query_term(p) || engine::at_query_hook(p)
}

/// Whether the words `offset` tokens ahead begin a query, which tells a subquery apart from an
/// expression in brackets. A bracket there begins an expression as well, so it does not count.
pub(super) fn at_query_words(p: &Parser<'_>, offset: usize) -> bool {
    engine::at_query_word(p, offset)
}

pub(super) fn parse_query(p: &mut Parser<'_>) -> Result<(), ParseError> {
    match engine::query_hook(p.syntax()) {
        Some(slot) => hooks::run_hook(p, slot, Entry::Start),
        None => parse_set_expression(p, 0),
    }
}

/// Operands joined by set operators, grouped by precedence. Every level is left-associative, and
/// a chain on one level is one flat `SetOperation` holding its operands and operators in order
/// (`a UNION b EXCEPT c` is one node with three operands), so a tree's depth does not grow with a
/// chain's length (M20-15). A tighter level inside it is a `SetOperation` of its own.
pub(super) fn parse_set_expression(p: &mut Parser<'_>, min_bp: u8) -> Result<(), ParseError> {
    p.nested(|p| {
        let start = p.checkpoint();
        parse_set_operand(p)?;
        // The level of the flat node that wraps everything since `start`, if one does. Each
        // operator found here binds no tighter than the last (a tighter one was taken by the
        // operand before it), so a new node is built only for a looser level, at most once per
        // level.
        let mut chain: Option<u8> = None;
        while let Some((left, right)) = set_operator_at(p) {
            if left < min_bp {
                break;
            }
            let joins = chain == Some(left) && p.reopen_last();
            let quantifiers = quantifiers_after(p);
            p.bump_as(SyntaxKind::SetOperator);
            eat_word_of(p, quantifiers);
            parse_set_expression(p, right)?;
            if joins {
                p.finish();
            } else {
                p.start_at(start, SyntaxKind::SetOperation);
                chain = Some(left);
            }
        }
        Ok(())
    })
}

/// The words that may follow the set operator at the next token: the dialect's quantifiers, or
/// those it states for this operator.
fn quantifiers_after<'d>(p: &Parser<'d>) -> &'d [Word] {
    let structure = p.syntax().structure();
    let stated = structure.operator_quantifiers.iter();
    stated
        .filter(|(operator, _)| p.nth_is_word(0, operator.text()))
        .map(|(_, quantifiers)| quantifiers)
        .next()
        .unwrap_or(&structure.set_quantifiers)
}

/// If a word of the dialect that says whether duplicates count (`ALL`) is next, consume it.
pub(super) fn eat_set_quantifier(p: &mut Parser<'_>) {
    eat_word_of(p, &p.syntax().structure().set_quantifiers);
}

fn eat_word_of(p: &mut Parser<'_>, words: &[Word]) {
    if words.iter().any(|word| p.nth_is_word(0, word.text())) {
        p.bump_keyword();
    }
}

fn parse_set_operand(p: &mut Parser<'_>) -> Result<(), ParseError> {
    if engine::parse_query_term(p)? {
        return Ok(());
    }
    // A bracket could stand here too; the words say more.
    let mut words = p.syntax().query_term_words().cloned();
    let first = words.next();
    let rest: Vec<Terminal> = words.map(Terminal::Word).collect();
    let expected = match first {
        Some(word) if rest.is_empty() => Expectation::Word(word),
        first => {
            let first = first.map(Terminal::Word);
            Expectation::OneOf(first.into_iter().chain(rest).collect())
        }
    };
    Err(p.error(expected))
}
