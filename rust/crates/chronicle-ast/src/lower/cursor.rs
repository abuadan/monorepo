//! Reading a syntax node's children in order.

use chronicle_lexer::TextRange;
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use chronicle_views::{AstNode, Expr};

use super::Lowered;
use crate::{ExpectedPart, UnexpectedShape, Word};

/// The children of a node that count, in order: every node, and every token that is not trivia.
///
/// Lowering takes a node apart through a cursor and ends with [`Cursor::finish`], so a word or a
/// node it did not expect makes it give up on the node instead of dropping that part silently. A
/// method that returns an `Option` takes something that may be there; one that returns a
/// [`Lowered`] takes what must be, and says what was missing from which node.
pub(super) struct Cursor {
    node: SyntaxKind,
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
            node: node.kind(),
            rest: children.into_iter().peekable(),
        }
    }

    pub(super) fn is_empty(&mut self) -> bool {
        self.rest.peek().is_none()
    }

    /// The node is of a shape lowering does not know: `expected` does not come next.
    pub(super) fn unexpected(&self, expected: ExpectedPart) -> UnexpectedShape {
        UnexpectedShape {
            node: self.node,
            expected,
        }
    }

    /// Checks that every child was taken.
    pub(super) fn finish(mut self) -> Lowered<()> {
        match self.is_empty() {
            true => Ok(()),
            false => Err(self.unexpected(ExpectedPart::End)),
        }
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
    pub(super) fn expect(&mut self, text: &'static str) -> Lowered<()> {
        match self.eat(text) {
            true => Ok(()),
            false => Err(self.unexpected(ExpectedPart::Word(text))),
        }
    }

    /// Takes the next child if it is a node of this kind.
    pub(super) fn node(&mut self, kind: SyntaxKind) -> Option<SyntaxNode> {
        self.rest
            .next_if(|element| element.as_node().is_some() && element.kind() == kind)
            .and_then(SyntaxElement::into_node)
    }

    /// Takes the next child, a node of this kind, or gives up.
    pub(super) fn expect_node(&mut self, kind: SyntaxKind) -> Lowered<SyntaxNode> {
        self.node(kind)
            .ok_or_else(|| self.unexpected(ExpectedPart::Node(kind)))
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

    /// Takes the next child if it is a word: a keyword of the dialect, not a symbol or a quoted
    /// name.
    pub(super) fn keyword(&mut self) -> Option<Word> {
        let is_word = |kind| matches!(kind, SyntaxKind::Keyword | SyntaxKind::Identifier);
        self.rest
            .next_if(|element| is_word(element.kind()))
            .and_then(SyntaxElement::into_token)
            .map(|token| Word::other(token.text()))
    }

    /// As [`Self::keyword`], where there must be one.
    pub(super) fn expect_keyword(&mut self) -> Lowered<Word> {
        self.keyword()
            .ok_or_else(|| self.unexpected(ExpectedPart::AnyKeyword))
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

    /// As [`Self::words`], where there must be some.
    pub(super) fn expect_words(&mut self) -> Lowered<String> {
        self.words()
            .ok_or_else(|| self.unexpected(ExpectedPart::AnyWord))
    }

    /// The kind of the next child.
    pub(super) fn peek_kind(&mut self) -> Option<SyntaxKind> {
        self.rest.peek().map(SyntaxElement::kind)
    }
}

fn is_word_or_symbol(token: &SyntaxToken, text: &str) -> bool {
    !is_literal(token.kind()) && token.text().eq_ignore_ascii_case(text)
}
