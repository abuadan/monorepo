//! Parser events: the flat stream the grammar emits and a tree sink consumes.
//!
//! Events carry no text and no spans. `Token` consumes the next *significant* token of the
//! [`Input`](crate::Input); trivia is placed by the sink.

use chronicle_syntax::SyntaxKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Start(SyntaxKind),
    /// Consume the next significant token and give it this syntax kind.
    Token {
        kind: SyntaxKind,
    },
    Finish,
}
