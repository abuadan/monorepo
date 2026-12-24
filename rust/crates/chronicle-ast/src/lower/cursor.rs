//! Reading a syntax node's children in order.

use chronicle_lexer::{Symbol, TextRange};
use chronicle_parser::operator_form::{Form, Part};
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use chronicle_views::{AstNode, Expr};

use super::Lowered;
use crate::{ExpectedPart, KnownToken, UnexpectedShape, Word};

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
        if self.is_empty() {
            Ok(())
        } else {
            Err(self.unexpected(ExpectedPart::End))
        }
    }

    /// Takes the next child, whatever it is.
    pub(super) fn any(&mut self) -> Option<SyntaxElement> {
        self.rest.next()
    }

    /// Whether the next child is this word or symbol; a literal never is one.
    pub(super) fn at(&mut self, token: impl Into<KnownToken>) -> bool {
        let text = token.into().text();
        self.rest
            .peek()
            .and_then(SyntaxElement::as_token)
            .is_some_and(|token| {
                !is_literal(token.kind()) && token.text().eq_ignore_ascii_case(text)
            })
    }

    /// Takes the next token if it is this word or symbol, giving where it is.
    pub(super) fn take(&mut self, token: impl Into<KnownToken>) -> Option<TextRange> {
        self.at(token)
            .then(|| self.rest.next())
            .flatten()
            .map(|element| element.text_range())
    }

    /// Takes the next token if it is this word or symbol.
    pub(super) fn eat(&mut self, token: impl Into<KnownToken>) -> bool {
        self.take(token).is_some()
    }

    /// Takes this word or symbol, or gives up.
    pub(super) fn expect(&mut self, token: impl Into<KnownToken>) -> Lowered<()> {
        let token = token.into();
        if self.eat(token) {
            Ok(())
        } else {
            Err(self.unexpected(ExpectedPart::Token(token)))
        }
    }

    /// The items of a comma-separated list, up to and with the token `close`; possibly none.
    pub(super) fn list_until<T>(
        &mut self,
        close: &'static Symbol,
        mut item: impl FnMut(&mut Self) -> Lowered<T>,
    ) -> Lowered<Vec<T>> {
        let mut items = Vec::new();
        if self.eat(close) {
            return Ok(items);
        }
        loop {
            items.push(item(self)?);
            if !self.eat(&Symbol::Comma) {
                self.expect(close)?;
                return Ok(items);
            }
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

    /// Takes the next child if it is a word lowering knows.
    pub(super) fn known_word(&mut self) -> Option<KnownToken> {
        self.token_as(|token| KnownToken::word(token.text()))
    }

    /// Takes the next child, a word whatever the grammar made of its token (an operator's word is an
    /// `Operator`), or gives up.
    pub(super) fn expect_word(&mut self) -> Lowered<Word> {
        self.token_as(|token| match part(token) {
            Part::Word(word) => Some(word),
            Part::Symbol(_) => None,
        })
        .ok_or_else(|| self.unexpected(ExpectedPart::AnyKeyword))
    }

    /// Takes the next child if it is a token that `read` gives a meaning; a literal has none.
    pub(super) fn token_as<T>(&mut self, read: impl Fn(&SyntaxToken) -> Option<T>) -> Option<T> {
        let token = self.rest.peek()?.as_token()?;
        let read = (!is_literal(token.kind())).then(|| read(token))??;
        self.rest.next();
        Some(read)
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

    /// Takes every word and symbol up to the next node or literal, as an operator or a join is
    /// written: `IS DISTINCT FROM`. `None` if there is none.
    pub(super) fn form(&mut self) -> Option<Form> {
        let parts: Vec<Part> = std::iter::from_fn(|| self.token())
            .map(|token| part(&token))
            .collect();
        (!parts.is_empty()).then(|| parts.into())
    }

    /// As [`Self::form`], where there must be one.
    pub(super) fn expect_form(&mut self) -> Lowered<Form> {
        self.form()
            .ok_or_else(|| self.unexpected(ExpectedPart::AnyWord))
    }

    /// Passes over every word and symbol up to the next node or literal, and says whether there was
    /// one.
    pub(super) fn skip_words(&mut self) -> bool {
        std::iter::from_fn(|| self.token()).count() > 0
    }

    /// The kind of the next child.
    pub(super) fn peek_kind(&mut self) -> Option<SyntaxKind> {
        self.rest.peek().map(SyntaxElement::kind)
    }
}

/// The word or symbol `token` is. What is neither by its spelling, such as a quoted name that only
/// a dialect's hook puts here, is kept as a word.
fn part(token: &SyntaxToken) -> Part {
    let word = || Part::Word(Word::other(token.text()));
    match token.kind() {
        SyntaxKind::Keyword | SyntaxKind::Identifier => word(),
        _ => Symbol::custom(token.text()).map_or_else(|_| word(), Part::Symbol),
    }
}
