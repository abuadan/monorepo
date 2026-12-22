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
use crate::names::LevelKey;
use crate::operators::{Binding, OpKind};
use crate::parser::Parser;
use crate::spec::{NamePosition, NameRole, NameShape, NameSpec};
use crate::{NoProgress, ParseError};
use chronicle_lexer::TextRange;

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
    let hooks = || {
        parser.syntax().hooks().iter().filter_map(|slot| {
            let (level, kind) = match slot.place() {
                HookPlace::Infix(level) => (level, OpKind::Infix),
                HookPlace::Postfix(level) => (level, OpKind::Postfix),
                _ => return None,
            };
            Some((slot, level, kind))
        })
    };
    let found = engine::choose_full(parser, hooks().map(|(slot, ..)| slot.dispatch()))?;
    let (slot, level, kind) = hooks().nth(found.index)?;
    let (first, last) = (parser.nth(0)?, parser.nth(found.len.checked_sub(1)?)?);
    Some(OperatorHook {
        slot,
        binding: binding(parser, level, kind)?,
        len: found.len,
        span: TextRange::new(first.span.start(), last.span.end()),
    })
}

fn binding(parser: &Parser<'_>, level: &LevelKey, kind: OpKind) -> Option<Binding> {
    parser.syntax().operators().binding_at(level, kind)
}

/// For [`ParserApi::expr`] and [`ParserApi::operand`]: an expression whose operators bind at least
/// as tightly as `power`.
pub(crate) fn hook_operand(parser: &mut Parser<'_>, power: u8) -> Result<(), ParseError> {
    expr::parse_operand(parser, power)
}

/// For [`ParserApi::query`]. A query, like an expression and a type, counts its own nesting.
pub(crate) fn hook_query(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    query::parse_query(parser)
}

/// For [`ParserApi::data_type`].
pub(crate) fn hook_data_type(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    name::parse_data_type(parser)
}

/// For [`ParserApi::table_reference`].
pub(crate) fn hook_table_reference(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.nested(from::parse_table_reference)
}

/// For [`ParserApi::clauses`]: the clauses of the slot set `owner` owns.
pub(crate) fn hook_clauses(parser: &mut Parser<'_>, owner: HookType) -> Result<(), ParseError> {
    parser.nested(|parser| {
        let slots = parser.syntax().clauses_of(owner);
        engine::parse_clauses(parser, slots, None);
        Ok(())
    })
}

/// Parse a name, or names joined by dots, for [`ParserApi::name_path`].
pub(crate) fn hook_name_path(
    parser: &mut Parser<'_>,
    position: NamePosition,
) -> Result<(), ParseError> {
    let spec = NameSpec::new(NameShape::Path, NameRole::Use, position);
    name::parse_spec(parser, spec)
}
