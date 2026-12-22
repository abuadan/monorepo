//! Building the tree from parser events, and the one rule that places trivia.
//!
//! Why events exist: the grammar decides only the *shape* of the tree (`Start`, `Token`, `Finish`)
//! and never sees whitespace or comments. [`build_tree`] replays the events against the
//! [`Input`], which holds every token including trivia, and is the single place that decides which
//! node each piece of trivia belongs to. Without the event stream, every grammar rule would have to
//! skip and attach trivia itself.
//!
//! Trivia policy (the single place it is decided):
//!
//! - Trivia before a node or token belongs to the enclosing node, so a node's range starts at its
//!   first significant token.
//! - A node never ends with trivia: `Finish` emits nothing, so trailing trivia is emitted by
//!   whatever comes next at the parent level.
//! - Trivia after the last token ends up in the root, which is the only node that may end in it.

use crate::input::TreeKind;
use crate::{Event, Input};
use chronicle_syntax::{GreenNode, GreenNodeBuilder, Language, Sql, SyntaxKind};

/// A tree with an empty `Root` and no tokens.
pub(crate) fn empty_root() -> GreenNode {
    let mut builder = GreenNodeBuilder::new();
    builder.start_node(Sql::kind_to_raw(SyntaxKind::Root));
    builder.finish_node();
    builder.finish()
}

/// Replay `events`, emitting trivia from `input` according to the policy above, into a green tree.
pub(crate) fn build_tree(events: impl IntoIterator<Item = Event>, input: &Input<'_>) -> GreenNode {
    let mut builder = GreenNodeBuilder::new();
    // Next unemitted index into `input.tokens()`, and next significant token to consume.
    let mut next_token = 0_usize;
    let mut significant = 0_usize;
    let mut depth = 0_usize;

    let flush_trivia = |builder: &mut GreenNodeBuilder<'_>, next_token: &mut usize, upto: usize| {
        while *next_token < upto {
            if let Some(&token) = input.tokens().get(*next_token) {
                // Only trivia is flushed: the grammar consumes every significant token, words
                // included, so no word reaches the tree here without the grammar's choice.
                let kind = match input.tree_kind(token) {
                    TreeKind::Fixed(kind) => kind,
                    TreeKind::Word => SyntaxKind::Error,
                };
                builder.token(Sql::kind_to_raw(kind), token.text);
            }
            *next_token += 1;
        }
    };

    for event in events {
        match event {
            Event::Start(kind) => {
                // The root opens before any leading trivia so that trivia lands inside it.
                if depth > 0 {
                    flush_trivia(
                        &mut builder,
                        &mut next_token,
                        input.token_index(significant),
                    );
                }
                depth += 1;
                builder.start_node(Sql::kind_to_raw(kind));
            }
            Event::Token { kind } => {
                let index = input.token_index(significant);
                flush_trivia(&mut builder, &mut next_token, index);
                if let Some(token) = input.nth(significant) {
                    builder.token(Sql::kind_to_raw(kind), token.text);
                    significant += 1;
                    next_token = index + 1;
                } else {
                    debug_assert!(false, "parser emitted more tokens than the input has");
                }
            }
            Event::Finish => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    flush_trivia(&mut builder, &mut next_token, input.tokens().len());
                }
                builder.finish_node();
            }
        }
    }
    builder.finish()
}
