//! Tree sinks: turn the parser event stream into a syntax tree, and place trivia.
//!
//! Trivia policy (the single place it is decided):
//!
//! - Trivia before a node or token belongs to the enclosing node, so a node's range starts at its
//!   first significant token.
//! - A node never ends with trivia: `Finish` emits nothing, so trailing trivia is emitted by
//!   whatever comes next at the parent level.
//! - Trivia after the last token ends up in the root, which is the only node that may end in it.

use crate::{Event, Input};
use chronicle_lexer::TextRange;
use chronicle_syntax::{GreenNodeBuilder, Language, Sql, SyntaxKind, SyntaxNode};

/// Consumer of parser events. The grammar has no Rowan dependency through this interface.
pub trait TreeSink {
    type Output;
    fn start_node(&mut self, kind: SyntaxKind);
    fn token(&mut self, kind: SyntaxKind, text: &str, span: TextRange);
    fn finish_node(&mut self);
    fn finish(self) -> Self::Output;
}

#[derive(Default)]
pub struct RowanSink {
    builder: GreenNodeBuilder<'static>,
}
impl TreeSink for RowanSink {
    type Output = SyntaxNode;
    fn start_node(&mut self, kind: SyntaxKind) {
        self.builder.start_node(Sql::kind_to_raw(kind));
    }
    fn token(&mut self, kind: SyntaxKind, text: &str, _span: TextRange) {
        self.builder.token(Sql::kind_to_raw(kind), text);
    }
    fn finish_node(&mut self) {
        self.builder.finish_node();
    }
    fn finish(self) -> Self::Output {
        SyntaxNode::new_root(self.builder.finish())
    }
}

/// Replay `events` into `sink`, emitting trivia from `input` according to the policy above.
pub fn build_tree<S: TreeSink>(
    events: impl IntoIterator<Item = Event>,
    input: &Input<'_>,
    mut sink: S,
) -> S::Output {
    // Next unemitted index into `input.tokens()`, and next significant token to consume.
    let mut next_token = 0_usize;
    let mut significant = 0_usize;
    let mut depth = 0_usize;

    let flush_trivia = |sink: &mut S, next_token: &mut usize, upto: usize| {
        while *next_token < upto {
            if let Some(&token) = input.tokens().get(*next_token) {
                sink.token(input.syntax_kind(token), token.text, token.span);
            }
            *next_token += 1;
        }
    };

    for event in events {
        match event {
            Event::Start(kind) => {
                // The root opens before any leading trivia so that trivia lands inside it.
                if depth > 0 {
                    flush_trivia(&mut sink, &mut next_token, input.token_index(significant));
                }
                depth += 1;
                sink.start_node(kind);
            }
            Event::Token { kind } => {
                let index = input.token_index(significant);
                flush_trivia(&mut sink, &mut next_token, index);
                if let Some(token) = input.nth(significant) {
                    sink.token(kind, token.text, token.span);
                    significant += 1;
                    next_token = index + 1;
                } else {
                    debug_assert!(false, "parser emitted more tokens than the input has");
                }
            }
            Event::Finish => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    flush_trivia(&mut sink, &mut next_token, input.tokens().len());
                }
                sink.finish_node();
            }
        }
    }
    sink.finish()
}
