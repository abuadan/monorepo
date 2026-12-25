//! Running hooks: how the engine lends one its parser, what it checks when the hook returns, and
//! the productions a hook reaches through its [`ParserApi`].
//!
//! ```text
//! operand  = ... | expression_hook | prefix_hook          both begin an operand (expr.rs)
//! operator = ... | infix_hook | postfix_hook              after an operand, at the hook's level
//! ```
//!
//! Every place chooses a hook as it chooses a form, by its first words ([`engine::start_at`]); a
//! hook that competes with an operator of the table wins when its words are more. The productions
//! `hook_*` are the building blocks: the grammar's own, each counted against the nesting limit, so
//! no recursion through a hook escapes it (D90).

use super::{engine, expr, from, name, query};
use crate::hook::{Entry, HookPlace, HookSlot, HookType, OwnNode, ParserApi, Returned};
use crate::names::Name;
use crate::operator_form::{Form, Part};
use crate::operators::{Binding, OpKind};
use crate::parser::{Mark, Parser, Recover};
use crate::spec::{NamePosition, NameSpec, Terminal};
use crate::{NoProgress, ParseError};
use chronicle_lexer::{TextRange, TokenKind};
use chronicle_syntax::SyntaxKind;

/// Run a hook chosen by its first words, lending it the parser. A hook that consumed nothing is
/// reported at the token it was chosen by, so the caller's recovery skips it; so is one that left
/// something it consumed outside the one node it must open itself.
pub(super) fn run_hook(
    parser: &mut Parser<'_>,
    slot: &HookSlot,
    entry: Entry,
) -> Result<(), ParseError> {
    let start = parser.next_span();
    let before = parser.position();
    let mut api = ParserApi::new(parser.lend(), slot, entry);
    let outcome = slot.hook().parse(&mut api);
    let Returned {
        parser: lent,
        own_node,
    } = api.give_back();
    *parser = lent;
    match outcome {
        Err(reported) => Err(reported.into_error()),
        Ok(()) if parser.position() == before => Err(ParseError::hook_made_no_progress(
            slot.name(),
            NoProgress::ConsumedNothing,
            start,
        )),
        Ok(()) => {
            let whole = OwnNode::Closed {
                from: before,
                to: parser.position(),
            };
            if own_node == whole {
                Ok(())
            } else {
                Err(ParseError::hook_made_no_node(slot.name(), start))
            }
        }
    }
}

/// Run a hook that begins an operand: an expression hook, or a prefix hook at its level.
pub(super) fn run_operand_hook(parser: &mut Parser<'_>, slot: &HookSlot) -> Result<(), ParseError> {
    let entry = match slot.place() {
        HookPlace::Prefix(level) => Entry::Prefix {
            operand_power: binding(parser, level, OpKind::Prefix).map_or(0, |found| found.right),
        },
        _ => Entry::Start,
    };
    run_hook(parser, slot, entry)
}

/// An infix or postfix hook found after an operand.
pub(super) struct OperatorHook<'d> {
    pub(super) slot: &'d HookSlot,
    pub(super) binding: Binding,
    /// How many words chose it.
    pub(super) len: usize,
    /// From the start of its first word to the end of its last.
    pub(super) span: TextRange,
}

/// The infix or postfix hook whose first words are the next tokens, if any.
pub(super) fn operator_hook_at<'d>(parser: &Parser<'d>) -> Option<OperatorHook<'d>> {
    let syntax = parser.syntax();
    let places = &syntax.places().after_operand;
    let next = parser.peek()?.text();
    let hooks = places.iter().filter_map(|&index| syntax.hooks().get(index));
    let found = engine::choose_full(parser, hooks.map(|slot| slot.dispatch_at(next)))?;
    let slot = syntax.hooks().get(*places.get(found.index)?)?;
    let (level, kind) = match slot.place() {
        HookPlace::Infix(level) => (level, OpKind::Infix),
        HookPlace::Postfix(level) => (level, OpKind::Postfix),
        _ => return None,
    };
    let (first, last) = (parser.nth(0)?, parser.nth(found.len.checked_sub(1)?)?);
    Some(OperatorHook {
        slot,
        binding: binding(parser, level, kind)?,
        len: found.len,
        span: TextRange::new(first.span().start(), last.span().end()),
    })
}

fn binding(parser: &Parser<'_>, level: &Name, kind: OpKind) -> Option<Binding> {
    parser.syntax().operators().binding_at(level, kind)
}

/// For [`ParserApi::expr`] and [`ParserApi::operand`]: an expression whose operators bind at least
/// as tightly as `power`.
pub(crate) fn hook_operand(parser: &mut Parser<'_>, power: u8) -> Result<(), ParseError> {
    expr::parse_operand(parser, power)
}

/// For [`ParserApi::query`].
pub(crate) fn hook_query(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    query::parse_query(parser)
}

/// For [`ParserApi::query_body`], which counts its own nesting, as an expression and a type do.
pub(crate) fn hook_query_body(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    query::parse_set_expression(parser, 0)
}

/// For [`ParserApi::at_query`].
pub(crate) fn hook_at_query(parser: &Parser<'_>) -> bool {
    query::at_query_start(parser)
}

/// For [`ParserApi::at_query_nth`].
pub(crate) fn hook_at_query_words(parser: &Parser<'_>, offset: usize) -> bool {
    query::at_query_words(parser, offset)
}

/// For [`ParserApi::at_expr`].
pub(crate) fn hook_at_expr(parser: &Parser<'_>) -> bool {
    expr::at_expr_start(parser)
}

/// For [`ParserApi::at_data_type`]: a spelling of the dialect, or a name a clause would not claim
/// (`a PRIMARY KEY` has no type, because `PRIMARY` is reserved).
pub(crate) fn hook_at_data_type(parser: &Parser<'_>) -> bool {
    name::at_data_type(parser)
}

/// For [`ParserApi::at_path_then`].
pub(crate) fn hook_at_path_then(
    parser: &Parser<'_>,
    position: NamePosition,
    after: &[Terminal],
) -> bool {
    let at_name = |offset| match offset {
        0 => parser.at_name(offset, position),
        _ => parser.at_name_after_dot(offset, position),
    };
    let mut end = 0;
    while at_name(end) {
        end += 1;
        let follows = |(place, terminal)| engine::hook_at_nth(parser, end + place, terminal);
        if after.iter().enumerate().all(follows) {
            return true;
        }
        if !parser
            .nth(end)
            .is_some_and(|token| token.kind() == TokenKind::Dot)
        {
            return false;
        }
        end += 1;
    }
    false
}

/// For [`ParserApi::table_references`].
pub(crate) fn hook_table_references(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    from::parse_tables(parser);
    Ok(())
}

/// For [`ParserApi::clause_of`]: the clause of the dialect that builds a node of `kind`, if one
/// begins here.
pub(crate) fn hook_clause_of(parser: &mut Parser<'_>, kind: SyntaxKind) -> Result<(), ParseError> {
    let syntax = parser.syntax();
    let mut clauses = syntax.hooks().iter().filter(|slot| {
        matches!(slot.place(), HookPlace::Clause { .. })
            && slot.kind() == kind
            && way_at(parser, slot).is_some()
    });
    match clauses.next() {
        Some(slot) => hook_clause(parser, slot),
        None => Ok(()),
    }
}

/// The clause `slot` parses, if the next tokens begin it.
fn hook_clause(parser: &mut Parser<'_>, slot: &HookSlot) -> Result<(), ParseError> {
    if way_at(parser, slot).is_none() {
        return Ok(());
    }
    parser.guard(Recover::Clause, query::at_clause_boundary, |parser| {
        run_hook(parser, slot, Entry::Start)
    });
    Ok(())
}

/// Report `error`, which an item of [`ParserApi::items`] failed with, and skip to the next item or
/// the clause after the list.
pub(crate) fn hook_skip_item(parser: &mut Parser<'_>, item: &Mark, error: ParseError) {
    let at_comma = |parser: &Parser<'_>| parser.at_kind(SyntaxKind::Comma);
    parser.recover(
        item,
        error,
        Recover::Item,
        at_comma,
        query::at_clause_boundary,
    );
}

/// The way `slot` begins at the next tokens, the longest if there are several.
fn way_at<'s>(parser: &Parser<'_>, slot: &'s HookSlot) -> Option<&'s [Terminal]> {
    let begins = |way: &&Vec<Terminal>| {
        way.iter()
            .enumerate()
            .all(|(place, terminal)| engine::hook_at_nth(parser, place, terminal))
    };
    let longest = slot
        .dispatch()
        .iter()
        .filter(begins)
        .max_by_key(|way| way.len());
    longest.map(Vec::as_slice)
}

/// How `slot` is written at the next tokens, as an operator, for a message.
pub(super) fn form_at(parser: &Parser<'_>, slot: &HookSlot) -> Form {
    let parts = way_at(parser, slot).unwrap_or_default().iter();
    Form::from(
        parts
            .filter_map(|terminal| match terminal {
                Terminal::Word(word) => Some(Part::Word(word.clone())),
                Terminal::Symbol(symbol) => Some(Part::Symbol(symbol.clone())),
                Terminal::Token(_) | Terminal::Literal => None,
            })
            .collect::<Vec<_>>(),
    )
}

/// For [`ParserApi::after_call`]: the error of an operator hook that needs a function call before it.
pub(crate) fn hook_needs_call(parser: &Parser<'_>, hook: HookType) -> ParseError {
    let slot = parser.syntax().hook(hook);
    let form = slot.map_or_else(|| Form::from(Vec::new()), |slot| form_at(parser, slot));
    let start = parser.next_span();
    let last = form.len().checked_sub(1).and_then(|last| parser.nth(last));
    let end = last.map_or(start.end(), |token| token.span().end());
    ParseError::needs_call(&form, TextRange::new(start.start(), end))
}

/// For [`ParserApi::data_type`].
pub(crate) fn hook_data_type(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    name::parse_data_type(parser)
}

/// For [`ParserApi::table_reference`].
pub(crate) fn hook_table_reference(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    from::parse_table_reference(parser)
}

/// For [`ParserApi::clauses`]: the clauses of the slot set `owner` owns.
pub(crate) fn hook_clauses(parser: &mut Parser<'_>, owner: HookType) -> Result<(), ParseError> {
    let slots = parser.syntax().slots_of(owner);
    engine::parse_clauses(parser, slots);
    Ok(())
}

/// Parse a name or a path, for [`ParserApi::name`] and its kin.
pub(crate) fn hook_name(parser: &mut Parser<'_>, spec: NameSpec) -> Result<(), ParseError> {
    name::parse_spec(parser, spec)
}

/// For [`ParserApi::alias`].
pub(crate) fn hook_alias(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    name::parse_opt_alias(parser, name::Aliased::Column)
}
