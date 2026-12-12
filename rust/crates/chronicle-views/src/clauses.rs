//! Views for the smaller nodes inside a clause: a sort item, a `CASE` branch, a join condition.

use crate::{AstNode, NameRef, Operand, child, children, operands, token_text_is};
use chronicle_syntax::{SyntaxKind, SyntaxNode};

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
        if has_word(&self.0, "DESC") || has_word(&self.0, "DESCENDING") {
            Some(SortDirection::Descending)
        } else if has_word(&self.0, "ASC") || has_word(&self.0, "ASCENDING") {
            Some(SortDirection::Ascending)
        } else {
            None
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Root, Statement};
    use chronicle_dialect::Dialect;

    fn first_select(sql: &str) -> crate::Select {
        let parse = chronicle_parser::parse(sql, &Dialect::standard())
            .into_result()
            .unwrap();
        let root = Root::cast(parse.syntax()).unwrap();
        let Some(Statement::Query(query)) = root.statements().next() else {
            panic!("expected a query");
        };
        let Some(crate::QueryBody::Select(select)) = query.body() else {
            panic!("expected a select");
        };
        select
    }

    #[test]
    fn sort_items_report_direction_and_nulls() {
        let select =
            first_select("SELECT a FROM t ORDER BY a DESC NULLS FIRST, b, c ASC NULLS LAST");
        let items: Vec<SortItem> = children(
            select
                .syntax()
                .children()
                .find(|node| crate::OrderByClause::can_cast(node.kind()))
                .as_ref()
                .unwrap(),
        )
        .collect();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].direction(), Some(SortDirection::Descending));
        assert_eq!(items[0].nulls(), Some(NullsPlacement::First));
        assert_eq!(items[1].direction(), None);
        assert_eq!(items[1].nulls(), None);
        assert_eq!(items[2].direction(), Some(SortDirection::Ascending));
        assert_eq!(items[2].nulls(), Some(NullsPlacement::Last));
        assert!(items[0].expr().is_some());
    }

    #[test]
    fn case_branches_and_join_conditions_are_typed() {
        let select = first_select(
            "SELECT CASE WHEN a THEN 1 WHEN b THEN 2 END FROM t JOIN u USING (k, j) JOIN v ON t.a = v.a",
        );
        let syntax = select.syntax().clone();
        let branches: Vec<WhenBranch> = syntax.descendants().filter_map(WhenBranch::cast).collect();
        assert_eq!(branches.len(), 2);
        assert!(branches[0].condition().is_some() && branches[0].result().is_some());
        let using: Vec<JoinUsing> = syntax.descendants().filter_map(JoinUsing::cast).collect();
        assert_eq!(using.len(), 1);
        assert_eq!(using[0].columns().count(), 2);
        let on: Vec<JoinOn> = syntax.descendants().filter_map(JoinOn::cast).collect();
        assert_eq!(on.len(), 1);
        assert!(on[0].condition().is_some());
    }
}
