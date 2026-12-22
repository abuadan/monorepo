//! Reading a syntax node's children in order.

use chronicle_lexer::TextRange;
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use chronicle_views::{AstNode, Expr};

/// The children of a node that count, in order: every node, and every token that is not trivia.
///
/// Lowering takes a node apart through a cursor and ends with [`Cursor::finish`], so a word or a
/// node it did not expect makes it give up on the node instead of dropping that part silently.
pub(super) struct Cursor {
    rest: std::iter::Peekable<std::vec::IntoIter<SyntaxElement>>,
}

pub(super) fn is_trivia(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
    )
}

pub(super) fn is_literal(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Number | SyntaxKind::String | SyntaxKind::Parameter
    )
}

impl Cursor {
    pub(super) fn over(node: &SyntaxNode) -> Self {
        let children: Vec<SyntaxElement> = node
            .children_with_tokens()
            .filter(|element| !is_trivia(element.kind()))
            .collect();
        Self {
            rest: children.into_iter().peekable(),
        }
    }

    pub(super) fn is_empty(&mut self) -> bool {
        self.rest.peek().is_none()
    }

    /// `Some` when every child was taken.
    pub(super) fn finish(mut self) -> Option<()> {
        self.is_empty().then_some(())
    }

    /// Takes the next child, whatever it is.
    pub(super) fn any(&mut self) -> Option<SyntaxElement> {
        self.rest.next()
    }

    /// Whether the next child is the word or symbol `text`; a literal never is one.
    pub(super) fn at(&mut self, text: &str) -> bool {
        self.rest
            .peek()
            .and_then(SyntaxElement::as_token)
            .is_some_and(|token| is_word_or_symbol(token, text))
    }

    /// Takes the next token if it is the word or symbol `text`, giving where it is.
    pub(super) fn take(&mut self, text: &str) -> Option<TextRange> {
        self.at(text)
            .then(|| self.rest.next())
            .flatten()
            .map(|element| element.text_range())
    }

    /// Takes the next token if it is the word or symbol `text`.
    pub(super) fn eat(&mut self, text: &str) -> bool {
        self.take(text).is_some()
    }

    /// Takes the word or symbol `text`, or gives up.
    pub(super) fn expect(&mut self, text: &str) -> Option<()> {
        self.eat(text).then_some(())
    }

    /// Takes the next child if it is a node of this kind.
    pub(super) fn node(&mut self, kind: SyntaxKind) -> Option<SyntaxNode> {
        self.rest
            .next_if(|element| element.as_node().is_some() && element.kind() == kind)
            .and_then(SyntaxElement::into_node)
    }

    /// Takes the next child if it is any node.
    pub(super) fn any_node(&mut self) -> Option<SyntaxNode> {
        self.rest
            .next_if(|element| element.as_node().is_some())
            .and_then(SyntaxElement::into_node)
    }

    /// Takes the next child if it is a node that views as an expression.
    pub(super) fn expr_node(&mut self) -> Option<SyntaxNode> {
        self.rest
            .next_if(|element| element.as_node().is_some() && Expr::can_cast(element.kind()))
            .and_then(SyntaxElement::into_node)
    }

    /// Takes the next child if it is a literal token.
    pub(super) fn literal(&mut self) -> Option<SyntaxToken> {
        self.rest
            .next_if(|element| is_literal(element.kind()))
            .and_then(SyntaxElement::into_token)
    }

    /// Takes a `*`, giving where it is.
    pub(super) fn star(&mut self) -> Option<TextRange> {
        self.rest
            .next_if(|element| element.kind() == SyntaxKind::Star)
            .map(|star| star.text_range())
    }

    /// Takes the next child if it is a word or a symbol.
    pub(super) fn token(&mut self) -> Option<SyntaxToken> {
        self.rest
            .next_if(|element| element.as_token().is_some() && !is_literal(element.kind()))
            .and_then(SyntaxElement::into_token)
    }

    /// Takes the next child if it is a word or a symbol, upper-cased.
    pub(super) fn word(&mut self) -> Option<String> {
        self.token().map(|token| token.text().to_ascii_uppercase())
    }

    /// Takes every word and symbol up to the next node or literal, upper-cased and joined by one
    /// space, such as `IS DISTINCT FROM`. `None` if there is none.
    pub(super) fn words(&mut self) -> Option<String> {
        let mut words = self.word()?;
        while let Some(word) = self.word() {
            words.push(' ');
            words.push_str(&word);
        }
        Some(words)
    }

    /// The kind of the next child.
    pub(super) fn peek_kind(&mut self) -> Option<SyntaxKind> {
        self.rest.peek().map(SyntaxElement::kind)
    }
}

fn is_word_or_symbol(token: &SyntaxToken, text: &str) -> bool {
    !is_literal(token.kind()) && token.text().eq_ignore_ascii_case(text)
}
