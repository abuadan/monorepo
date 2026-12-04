//! Parser events: the flat stream the grammar emits and a tree sink consumes.

use chronicle_lexer::TextRange;
use chronicle_syntax::SyntaxKind;

#[derive(Debug, Clone, Copy)]
pub enum Event<'src> {
    Start(SyntaxKind),
    Token {
        kind: SyntaxKind,
        text: &'src str,
        span: TextRange,
    },
    Finish,
}
