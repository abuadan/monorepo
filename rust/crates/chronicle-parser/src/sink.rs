//! Tree sinks: turn the parser event stream into a syntax tree.

use crate::Event;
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

pub fn build_tree<'src, S: TreeSink>(
    events: impl IntoIterator<Item = Event<'src>>,
    mut sink: S,
) -> S::Output {
    for event in events {
        match event {
            Event::Start(kind) => sink.start_node(kind),
            Event::Token { kind, text, span } => sink.token(kind, text, span),
            Event::Finish => sink.finish_node(),
        }
    }
    sink.finish()
}
