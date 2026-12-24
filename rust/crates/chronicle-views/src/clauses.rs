//! Views for the smaller nodes inside a clause: a sort item, a `CASE` branch, a join condition.

use crate::{AstNode, NameRef, Operand, child, children, operands, token_text_is};
use chronicle_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

node!(
    /// One item of `ORDER BY`: an expression, a direction and a `NULLS` placement.
    SortItem = SortItem
);
node!(
    /// `WHEN condition THEN result` inside a `CASE`.
    WhenBranch = WhenBranch
);
node!(
    /// `ON condition` of a join.
    JoinOn = JoinOn
);
node!(
    /// `USING (column, ...)` of a join.
    JoinUsing = JoinUsing
);
node!(
    /// A clause a dialect declares that filters on a window result (`QUALIFY`).
    WindowFilterClause = WindowFilterClause
);
node!(
    /// A table source a dialect declares that is neither a name nor a subquery (`UNNEST(...)`).
    TableSource = TableSource
);

/// The direction written on a [`SortItem`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SortDirection {
    Ascending,
    Descending,
}

impl SortDirection {
    /// The direction the word `token` says, written short or in full. A quoted name says none.
    pub fn written(token: &SyntaxToken) -> Option<Self> {
        let is = |word| token_text_is(token, word);
        if is("ASC") || is("ASCENDING") {
            Some(Self::Ascending)
        } else if is("DESC") || is("DESCENDING") {
            Some(Self::Descending)
        } else {
            None
        }
    }
}

/// Where a [`SortItem`] puts nulls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NullsPlacement {
    First,
    Last,
}

impl SortItem {
    /// The expression sorted on.
    pub fn expr(&self) -> Option<Operand> {
        operands(&self.0).next()
    }

    /// The direction as written, or `None` when it is left to the default.
    pub fn direction(&self) -> Option<SortDirection> {
        let tokens = self.0.children_with_tokens();
        tokens
            .filter_map(|element| element.into_token())
            .find_map(|token| SortDirection::written(&token))
    }

    /// `NULLS FIRST` or `NULLS LAST` as written.
    pub fn nulls(&self) -> Option<NullsPlacement> {
        if !has_word(&self.0, "NULLS") {
            None
        } else if has_word(&self.0, "FIRST") {
            Some(NullsPlacement::First)
        } else if has_word(&self.0, "LAST") {
            Some(NullsPlacement::Last)
        } else {
            None
        }
    }
}

impl WhenBranch {
    /// The condition, or the value compared against in a simple `CASE`.
    pub fn condition(&self) -> Option<Operand> {
        operands(&self.0).next()
    }

    /// The result after `THEN`.
    pub fn result(&self) -> Option<Operand> {
        operands(&self.0).nth(1)
    }
}

impl JoinOn {
    pub fn condition(&self) -> Option<Operand> {
        operands(&self.0).next()
    }
}

impl JoinUsing {
    /// The columns named, in order.
    pub fn columns(&self) -> impl Iterator<Item = NameRef> + use<> {
        children(&self.0)
    }
}

impl WindowFilterClause {
    pub fn condition(&self) -> Option<Operand> {
        operands(&self.0).next()
    }
}

impl TableSource {
    /// The expressions the source is made from.
    pub fn operands(&self) -> impl Iterator<Item = Operand> + use<> {
        operands(&self.0)
    }

    pub fn alias(&self) -> Option<crate::Alias> {
        child(&self.0)
    }
}

/// Whether `node` has a keyword token spelled `word` directly inside it.
fn has_word(node: &SyntaxNode, word: &str) -> bool {
    node.children_with_tokens()
        .filter_map(|element| element.into_token())
        .any(|token| token.kind() == SyntaxKind::Keyword && token_text_is(&token, word))
}

impl crate::OrderByClause {
    /// The sort items, in order.
    pub fn items(&self) -> impl Iterator<Item = SortItem> + use<> {
        children(&self.0)
    }
}
