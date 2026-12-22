//! Lowering queries.
//!
//! [`Lowerer::query`] never fails: a part of a shape it does not expect is kept as not checked, at
//! its own location.

use chronicle_lexer::TextRange;
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};
use chronicle_views::{self as views, AstNode};

use super::cursor::{Cursor, is_trivia};
use super::{Lowerer, lower_path, written};
use crate::{
    Chain, Cte, Expr, FrameBound, FrameSide, FrameUnits, FromItem, Ident, Join, JoinCondition,
    JoinKind, Limit, Link, Loc, Located, Materialization, NamedWindow, NotCheckedReason,
    NullsPlacement, Query, QueryBody, Replacement, Select, SelectItem, SelectQuantifier,
    SetOperator, SetOperatorKind, SortDirection, SortItem, TableRef, TableSource, Wildcard,
    WindowFrame, WindowSpec, With,
};

/// A query body with the `ORDER BY` and `LIMIT` that apply to it.
struct Operand {
    body: QueryBody,
    tail: Tail,
    range: TextRange,
}

/// `ORDER BY` and `LIMIT`, when written.
#[derive(Default)]
struct Tail {
    order_by: Option<Located<Vec<SortItem>>>,
    limit: Option<Limit>,
}

impl Tail {
    fn is_empty(&self) -> bool {
        self.order_by.is_none() && self.limit.is_none()
    }
}

fn set_operator_kind(word: &str) -> SetOperatorKind {
    match word {
        "UNION" => SetOperatorKind::Union,
        "INTERSECT" => SetOperatorKind::Intersect,
        "EXCEPT" => SetOperatorKind::Except,
        other => SetOperatorKind::Dialect(other.to_owned()),
    }
}

impl Lowerer<'_> {
    /// The query of a `Query` node, reported at `loc` (its brackets included, where it has any).
    pub(super) fn query(&self, node: &SyntaxNode, loc: Loc) -> Query {
        self.query_parts(node, loc.clone())
            .unwrap_or_else(|| Query {
                with: None,
                body: QueryBody::NotChecked(crate::NotChecked {
                    loc: loc.clone(),
                    ..self.not_checked(NotCheckedReason::Other, node)
                }),
                order_by: None,
                limit: None,
                loc,
            })
    }

    /// The query of a node that holds a query in its brackets, reported with the brackets.
    pub(super) fn subquery(&self, node: &SyntaxNode) -> Query {
        let loc = self.loc(node);
        let inner = views::children::<views::Query>(node).next();
        match inner {
            Some(query) => self.query(query.syntax(), loc),
            None => self.query(node, loc),
        }
    }

    fn query_parts(&self, node: &SyntaxNode, loc: Loc) -> Option<Query> {
        let mut cursor = Cursor::over(node);
        let with = match cursor.node(SyntaxKind::WithClause) {
            Some(with) => Some(self.with(&with)?),
            None => None,
        };
        let body = cursor.any_node()?;
        let mut tail = Tail::default();
        if let Some(clause) = cursor.node(SyntaxKind::OrderByClause) {
            tail.order_by = Some(self.order_by(&clause)?);
        }
        if let Some(clause) = cursor.node(SyntaxKind::LimitClause) {
            tail.limit = Some(self.limit(&clause)?);
        }
        cursor.finish()?;
        // Brackets around the whole query change nothing: `((SELECT 1))` is `SELECT 1`.
        if with.is_none() && tail.is_empty() && body.kind() == SyntaxKind::ParenthesizedQuery {
            return Some(Query {
                loc,
                ..self.subquery(&body)
            });
        }
        let mut operand = self.query_operand(&body)?;
        if tail.is_empty() {
            tail = std::mem::take(&mut operand.tail);
        }
        Some(Query {
            with,
            body: self.nested(operand),
            order_by: tail.order_by,
            limit: tail.limit,
            loc,
        })
    }

    /// `operand` as a body: a query of its own if it has an `ORDER BY` or `LIMIT`.
    fn nested(&self, operand: Operand) -> QueryBody {
        if operand.tail.is_empty() {
            return operand.body;
        }
        QueryBody::Query(Box::new(Query {
            with: None,
            body: operand.body,
            order_by: operand.tail.order_by,
            limit: operand.tail.limit,
            loc: self.loc_at(operand.range),
        }))
    }

    fn query_operand(&self, node: &SyntaxNode) -> Option<Operand> {
        match node.kind() {
            SyntaxKind::Select => Some(self.select(node)),
            SyntaxKind::ParenthesizedQuery => Some(self.bracketed_query(node)),
            SyntaxKind::SetOperation => self.set_operation(node),
            // A dialect's query term: a body of no known shape, beside whatever surrounds it.
            kind => Some(Operand {
                body: QueryBody::NotChecked(self.not_checked(self.dialect.reason(kind)?, node)),
                tail: Tail::default(),
                range: node.text_range(),
            }),
        }
    }

    /// Brackets around a query with nothing of its own beside the body change nothing.
    fn bracketed_query(&self, node: &SyntaxNode) -> Operand {
        let query = self.subquery(node);
        let plain = query.with.is_none() && query.order_by.is_none() && query.limit.is_none();
        Operand {
            body: match plain {
                true => query.body,
                false => QueryBody::Query(Box::new(query)),
            },
            tail: Tail::default(),
            range: node.text_range(),
        }
    }

    /// A chain of set operations. The grammar gives an `ORDER BY` or `LIMIT` at the end of the chain
    /// to the last `SELECT`, but it applies to the whole result, so it is handed up.
    fn set_operation(&self, node: &SyntaxNode) -> Option<Operand> {
        let mut cursor = Cursor::over(node);
        let mut before = self.query_operand(&cursor.any_node()?)?;
        let mut operators = Vec::new();
        let mut bodies = Vec::new();
        while !cursor.is_empty() {
            operators.push(self.set_operator(&mut cursor)?);
            let next = self.query_operand(&cursor.any_node()?)?;
            bodies.push(self.nested(std::mem::replace(&mut before, next)));
        }
        let tail = std::mem::take(&mut before.tail);
        bodies.push(before.body);
        let mut bodies = bodies.into_iter();
        let bracketed = node
            .children()
            .next()
            .is_some_and(|child| child.kind() == SyntaxKind::ParenthesizedQuery);
        let first = bodies.next()?;
        let mut links = operators
            .into_iter()
            .zip(bodies)
            .map(|(operator, operand)| Link { operator, operand });
        let second = links.next()?;
        // As for expressions, brackets around the start of a chain change nothing.
        let chain = match first {
            QueryBody::SetOperation(mut inner)
                if bracketed
                    && inner
                        .operators()
                        .next()
                        .is_some_and(|before| self.on_one_level(before, &second.operator)) =>
            {
                inner.links.push(second);
                inner.links.extend(links);
                inner
            }
            first => Chain::new(first, second, links),
        };
        Some(Operand {
            body: QueryBody::SetOperation(chain),
            tail,
            range: node.text_range(),
        })
    }

    fn on_one_level(&self, one: &SetOperator, other: &SetOperator) -> bool {
        let operators = self.dialect.parse.set_operators();
        let level = |operator: &SetOperator| {
            operators
                .words()
                .find(|word| set_operator_kind(word.text()) == operator.kind)
                .and_then(|word| operators.binding(word))
        };
        level(one).is_some_and(|binding| level(other) == Some(binding))
    }

    fn set_operator(&self, cursor: &mut Cursor) -> Option<SetOperator> {
        let kind = set_operator_kind(&cursor.word()?);
        let quantifier = self.set_quantifier(cursor);
        Some(SetOperator { kind, quantifier })
    }

    fn with(&self, node: &SyntaxNode) -> Option<With> {
        let mut cursor = Cursor::over(node);
        cursor.expect("WITH")?;
        let recursive = cursor.eat("RECURSIVE");
        let mut ctes = Vec::new();
        loop {
            ctes.push(self.cte(&cursor.node(SyntaxKind::CommonTableExpression)?)?);
            if !cursor.eat(",") {
                break;
            }
        }
        cursor.finish()?;
        Some(With {
            recursive,
            ctes,
            loc: self.loc(node),
        })
    }

    fn cte(&self, node: &SyntaxNode) -> Option<Cte> {
        let mut cursor = Cursor::over(node);
        let name = self.name(&mut cursor)?;
        let columns = match cursor.node(SyntaxKind::CteColumnList) {
            Some(columns) => self.names_in_brackets(&mut Cursor::over(&columns))?,
            None => Vec::new(),
        };
        cursor.expect("AS")?;
        let materialization = if cursor.eat("NOT") {
            cursor.expect("MATERIALIZED")?;
            Some(Materialization::NotMaterialized)
        } else if cursor.eat("MATERIALIZED") {
            Some(Materialization::Materialized)
        } else {
            None
        };
        let query = self.subquery(&cursor.node(SyntaxKind::ParenthesizedQuery)?);
        cursor.finish()?;
        Some(Cte {
            name,
            columns,
            materialization,
            query,
            loc: self.loc(node),
        })
    }

    /// `(a, b)`, to the end of `cursor`.
    fn names_in_brackets(&self, cursor: &mut Cursor) -> Option<Vec<Ident>> {
        let names = self.bracketed_names(cursor)?;
        cursor.is_empty().then_some(names)
    }

    /// `(a, b)`.
    pub(super) fn bracketed_names(&self, cursor: &mut Cursor) -> Option<Vec<Ident>> {
        cursor.expect("(")?;
        let mut names = vec![self.name(cursor)?];
        while cursor.eat(",") {
            names.push(self.name(cursor)?);
        }
        cursor.expect(")")?;
        Some(names)
    }

    /// A `SELECT`, with the `ORDER BY` and `LIMIT` the grammar puts in it. The walk is over the
    /// syntax tree, and a child of a kind it does not know is kept as not checked, so a clause
    /// added later cannot be forgotten.
    fn select(&self, node: &SyntaxNode) -> Operand {
        let mut select = Box::new(Select {
            quantifier: None,
            items: Located {
                value: Vec::new(),
                loc: self.loc(node),
            },
            from: Vec::new(),
            where_clause: None,
            group_by: None,
            having: None,
            windows: None,
            qualify: None,
            extensions: Vec::new(),
            not_checked: Vec::new(),
            loc: self.loc(node),
        });
        let mut tail = Tail::default();
        let mut seen = Vec::new();
        for element in node.children_with_tokens() {
            let child = match element {
                SyntaxElement::Token(token) => {
                    let quantifier = match token.text().to_ascii_uppercase().as_str() {
                        "SELECT" => continue,
                        "ALL" => SelectQuantifier::All,
                        "DISTINCT" => SelectQuantifier::Distinct,
                        _ if is_trivia(token.kind()) => continue,
                        _ => {
                            select.not_checked.push(crate::NotChecked {
                                reason: NotCheckedReason::Other,
                                tokens: vec![written(&token)],
                                loc: self.loc_at(token.text_range()),
                            });
                            continue;
                        }
                    };
                    select.quantifier = Some(Located {
                        value: quantifier,
                        loc: self.loc_at(token.text_range()),
                    });
                    continue;
                }
                SyntaxElement::Node(child) => child,
            };
            // A clause's place holds one: a second of its kind, which only a dialect's hook builds,
            // is kept beside the first, not put over it.
            let again = seen.contains(&child.kind());
            seen.push(child.kind());
            if again || self.clause(&child, &mut select, &mut tail).is_none() {
                let reason = self
                    .dialect
                    .reason(child.kind())
                    .unwrap_or(NotCheckedReason::Other);
                select.not_checked.push(self.not_checked(reason, &child));
            }
        }
        Operand {
            body: QueryBody::Select(select),
            tail,
            range: node.text_range(),
        }
    }

    /// Puts one clause in its place. `None` for a dialect's clause, and for one of a shape this
    /// does not expect.
    fn clause(&self, node: &SyntaxNode, select: &mut Select, tail: &mut Tail) -> Option<()> {
        if self.dialect.reason(node.kind()).is_some() {
            return None;
        }
        match node.kind() {
            SyntaxKind::SelectList => select.items = self.select_list(node),
            SyntaxKind::FromClause => self.from(node, select),
            SyntaxKind::WhereClause => {
                select.where_clause = Some(self.condition(node, "WHERE")?);
            }
            SyntaxKind::GroupByClause => select.group_by = Some(self.group_by(node)?),
            SyntaxKind::HavingClause => select.having = Some(self.condition(node, "HAVING")?),
            SyntaxKind::WindowClause => select.windows = Some(self.windows(node)?),
            SyntaxKind::OrderByClause => tail.order_by = Some(self.order_by(node)?),
            SyntaxKind::LimitClause => tail.limit = Some(self.limit(node)?),
            _ => return None,
        }
        Some(())
    }

    fn group_by(&self, node: &SyntaxNode) -> Option<Located<Vec<Expr>>> {
        let mut cursor = Cursor::over(node);
        cursor.expect("GROUP")?;
        cursor.expect("BY")?;
        let keys = self.expr_list(&mut cursor)?;
        cursor.finish()?;
        Some(self.located(node, keys))
    }

    fn windows(&self, node: &SyntaxNode) -> Option<Located<Vec<NamedWindow>>> {
        let mut cursor = Cursor::over(node);
        cursor.expect("WINDOW")?;
        let mut windows = Vec::new();
        loop {
            let window = cursor.node(SyntaxKind::NamedWindow)?;
            let mut parts = Cursor::over(&window);
            let name = self.name(&mut parts)?;
            parts.expect("AS")?;
            let spec = self.window_spec(&parts.node(SyntaxKind::WindowSpec)?)?;
            parts.finish()?;
            windows.push(NamedWindow { name, spec });
            if !cursor.eat(",") {
                break;
            }
        }
        cursor.finish()?;
        Some(self.located(node, windows))
    }

    pub(super) fn located<T>(&self, node: &SyntaxNode, value: T) -> Located<T> {
        Located {
            value,
            loc: self.loc(node),
        }
    }

    /// `word condition`.
    pub(super) fn condition(&self, node: &SyntaxNode, word: &str) -> Option<Located<Expr>> {
        let mut cursor = Cursor::over(node);
        cursor.expect(word)?;
        let condition = self.operand(&mut cursor)?;
        cursor.finish()?;
        Some(self.located(node, condition))
    }

    pub(super) fn expr_list(&self, cursor: &mut Cursor) -> Option<Vec<Expr>> {
        let mut items = vec![self.operand(cursor)?];
        while cursor.eat(",") {
            items.push(self.operand(cursor)?);
        }
        Some(items)
    }

    fn select_list(&self, node: &SyntaxNode) -> Located<Vec<SelectItem>> {
        let items = node
            .children()
            .map(|item| {
                self.select_item(&item).unwrap_or_else(|| SelectItem::Expr {
                    expr: self.expr_not_checked(&item),
                    alias: None,
                })
            })
            .collect();
        self.located(node, items)
    }

    fn select_item(&self, node: &SyntaxNode) -> Option<SelectItem> {
        if node.kind() != SyntaxKind::SelectItem {
            return None;
        }
        let mut cursor = Cursor::over(node);
        let item = match cursor.peek_kind()? {
            SyntaxKind::Star | SyntaxKind::QualifiedStar | SyntaxKind::Wildcard => {
                SelectItem::Wildcard(self.star(node, &mut cursor)?)
            }
            _ => self.expr_item(&mut cursor)?,
        };
        cursor.finish()?;
        Some(item)
    }

    fn expr_item(&self, cursor: &mut Cursor) -> Option<SelectItem> {
        let expr = self.operand(cursor)?;
        let alias = match cursor.node(SyntaxKind::Alias) {
            Some(alias) => Some(self.alias(&alias)?.value),
            None => None,
        };
        Some(SelectItem::Expr { expr, alias })
    }

    /// `*`, `t.*` or a dialect's spelling, as the select item `node`.
    fn star(&self, node: &SyntaxNode, cursor: &mut Cursor) -> Option<Wildcard> {
        if let Some(spelled) = cursor.node(SyntaxKind::Wildcard) {
            return self.wildcard(&spelled);
        }
        let qualifier = match cursor.node(SyntaxKind::QualifiedStar) {
            Some(star) => {
                let mut parts = Cursor::over(&star);
                let path = views::Path::cast(parts.node(SyntaxKind::Path)?)?;
                parts.expect(".")?;
                parts.expect("*")?;
                parts.finish()?;
                Some(lower_path(&path, self.dialect, self.file)?)
            }
            None => {
                cursor.expect("*")?;
                None
            }
        };
        Some(Wildcard {
            qualifier,
            except: Vec::new(),
            replace: Vec::new(),
            loc: self.loc(node),
        })
    }

    /// A dialect's spelling of `*`. The words between the parts are the dialect's own; what the
    /// parts mean is said by their node kinds.
    pub(super) fn wildcard(&self, node: &SyntaxNode) -> Option<Wildcard> {
        let mut cursor = Cursor::over(node);
        cursor.expect("*")?;
        let mut except = Vec::new();
        if let Some(part) = cursor.node(SyntaxKind::WildcardExcept) {
            let mut names = Cursor::over(&part);
            while !names.is_empty() {
                if names.words().is_none() {
                    except.push(self.name(&mut names)?);
                }
            }
        }
        let mut replace = Vec::new();
        if let Some(part) = cursor.node(SyntaxKind::WildcardReplace) {
            let mut parts = Cursor::over(&part);
            parts.words();
            while !parts.is_empty() {
                let expr = self.operand(&mut parts)?;
                parts.words();
                let column = self.name(&mut parts)?;
                parts.words();
                replace.push(Replacement { expr, column });
            }
        }
        cursor.finish()?;
        Some(Wildcard {
            qualifier: None,
            except,
            replace,
            loc: self.loc(node),
        })
    }

    fn alias(&self, node: &SyntaxNode) -> Option<Located<Ident>> {
        let mut cursor = Cursor::over(node);
        cursor.eat("AS");
        let name = self.name(&mut cursor)?;
        cursor.finish()?;
        Some(self.located(node, name))
    }

    /// The tables and joins of `FROM`. A dialect's own join is kept as not checked.
    fn from(&self, node: &SyntaxNode, select: &mut Select) {
        for child in node.children() {
            match child.kind() {
                SyntaxKind::TableReference => select.from.push(FromItem {
                    table: self.table_ref(&child),
                    joins: Vec::new(),
                }),
                SyntaxKind::JoinClause if self.dialect.reason(child.kind()).is_none() => {
                    self.push_join(&child, select);
                }
                kind => {
                    let reason = self.dialect.reason(kind).unwrap_or(NotCheckedReason::Other);
                    select.not_checked.push(self.not_checked(reason, &child));
                }
            }
        }
    }

    /// Puts a join after the table it follows.
    fn push_join(&self, node: &SyntaxNode, select: &mut Select) {
        match (self.join(node), select.from.last_mut()) {
            (Some(join), Some(item)) => item.joins.push(join),
            _ => select
                .not_checked
                .push(self.not_checked(NotCheckedReason::Other, node)),
        }
    }

    /// A table with its alias. A part this does not expect makes the whole reference not checked.
    pub(super) fn table_ref(&self, node: &SyntaxNode) -> TableRef {
        let loc = self.loc(node);
        self.table_ref_parts(node, loc.clone())
            .unwrap_or_else(|| TableRef {
                lateral: false,
                source: self.table_not_checked(node),
                alias: None,
                loc,
            })
    }

    fn table_ref_parts(&self, node: &SyntaxNode, loc: Loc) -> Option<TableRef> {
        let mut cursor = Cursor::over(node);
        let table = cursor.any_node()?;
        let source = match table.kind() {
            SyntaxKind::Path => {
                let path = views::Path::cast(table)?;
                TableSource::Name(lower_path(&path, self.dialect, self.file)?)
            }
            SyntaxKind::ParenthesizedQuery => {
                TableSource::Subquery(Box::new(self.subquery(&table)))
            }
            _ => self.table_not_checked(&table),
        };
        let alias = match cursor.node(SyntaxKind::Alias) {
            Some(alias) => Some(self.alias(&alias)?),
            None => None,
        };
        cursor.finish()?;
        Some(TableRef {
            lateral: false,
            source,
            alias,
            loc,
        })
    }

    /// A source of no known shape, reported whole. If it holds dialect syntax, that is the reason.
    fn table_not_checked(&self, node: &SyntaxNode) -> TableSource {
        let reason = self
            .dialect
            .outermost_reason(node)
            .unwrap_or(NotCheckedReason::Other);
        TableSource::NotChecked(self.not_checked(reason, node))
    }

    fn join(&self, node: &SyntaxNode) -> Option<Join> {
        let mut cursor = Cursor::over(node);
        let words = cursor.words()?;
        let (natural, kind) = match words.strip_prefix("NATURAL ") {
            Some(kind) => (true, kind),
            None => (false, words.as_str()),
        };
        let kind = match kind {
            "JOIN" | "INNER JOIN" => JoinKind::Inner,
            "LEFT JOIN" | "LEFT OUTER JOIN" => JoinKind::Left,
            "RIGHT JOIN" | "RIGHT OUTER JOIN" => JoinKind::Right,
            "FULL JOIN" | "FULL OUTER JOIN" => JoinKind::Full,
            "CROSS JOIN" => JoinKind::Cross,
            other => JoinKind::Dialect(other.to_owned()),
        };
        let table = self.table_ref(&cursor.node(SyntaxKind::TableReference)?);
        let condition = if let Some(on) = cursor.node(SyntaxKind::JoinOn) {
            Some(JoinCondition::On(self.condition(&on, "ON")?.value))
        } else if let Some(using) = cursor.node(SyntaxKind::JoinUsing) {
            let mut columns = Cursor::over(&using);
            columns.expect("USING")?;
            Some(JoinCondition::Using(self.names_in_brackets(&mut columns)?))
        } else {
            None
        };
        cursor.finish()?;
        Some(Join {
            natural,
            kind,
            table,
            condition,
            loc: self.loc(node),
        })
    }

    fn order_by(&self, node: &SyntaxNode) -> Option<Located<Vec<SortItem>>> {
        let mut cursor = Cursor::over(node);
        cursor.expect("ORDER")?;
        cursor.expect("BY")?;
        let mut items = Vec::new();
        loop {
            items.push(self.sort_item(&cursor.node(SyntaxKind::SortItem)?)?);
            if !cursor.eat(",") {
                break;
            }
        }
        cursor.finish()?;
        Some(self.located(node, items))
    }

    fn sort_item(&self, node: &SyntaxNode) -> Option<SortItem> {
        let mut cursor = Cursor::over(node);
        let expr = self.operand(&mut cursor)?;
        let direction = if cursor.eat("ASC") {
            Some(SortDirection::Ascending)
        } else if cursor.eat("DESC") {
            Some(SortDirection::Descending)
        } else {
            None
        };
        let nulls = if !cursor.eat("NULLS") {
            None
        } else if cursor.eat("FIRST") {
            Some(NullsPlacement::First)
        } else {
            cursor.expect("LAST")?;
            Some(NullsPlacement::Last)
        };
        cursor.finish()?;
        Some(SortItem {
            expr,
            direction,
            nulls,
        })
    }

    fn limit(&self, node: &SyntaxNode) -> Option<Limit> {
        let mut cursor = Cursor::over(node);
        let count = match cursor.eat("LIMIT") {
            true => Some(self.boxed_operand(&mut cursor)?),
            false => None,
        };
        let offset = match cursor.eat("OFFSET") {
            true => Some(self.boxed_operand(&mut cursor)?),
            false => None,
        };
        cursor.finish()?;
        Some(Limit {
            count,
            offset,
            loc: self.loc(node),
        })
    }

    pub(super) fn window_spec(&self, node: &SyntaxNode) -> Option<WindowSpec> {
        let mut cursor = Cursor::over(node);
        cursor.expect("(")?;
        let partition_by = match cursor.eat("PARTITION") {
            true => {
                cursor.expect("BY")?;
                self.expr_list(&mut cursor)?
            }
            false => Vec::new(),
        };
        let order_by = match cursor.node(SyntaxKind::OrderByClause) {
            Some(clause) => self.order_by(&clause)?.value,
            None => Vec::new(),
        };
        let frame = match cursor.node(SyntaxKind::WindowFrame) {
            Some(frame) => Some(self.window_frame(&frame)?),
            None => None,
        };
        cursor.expect(")")?;
        cursor.finish()?;
        Some(WindowSpec {
            partition_by,
            order_by,
            frame,
            loc: self.loc(node),
        })
    }

    fn window_frame(&self, node: &SyntaxNode) -> Option<WindowFrame> {
        let mut cursor = Cursor::over(node);
        let units = match cursor.word()?.as_str() {
            "ROWS" => FrameUnits::Rows,
            "RANGE" => FrameUnits::Range,
            "GROUPS" => FrameUnits::Groups,
            _ => return None,
        };
        let between = cursor.eat("BETWEEN");
        let start = self.frame_bound(&mut cursor)?;
        let end = match between {
            true => {
                cursor.expect("AND")?;
                Some(self.frame_bound(&mut cursor)?)
            }
            false => None,
        };
        cursor.finish()?;
        Some(WindowFrame { units, start, end })
    }

    fn frame_bound(&self, cursor: &mut Cursor) -> Option<FrameBound> {
        let side = |cursor: &mut Cursor| match cursor.word()?.as_str() {
            "PRECEDING" => Some(FrameSide::Preceding),
            "FOLLOWING" => Some(FrameSide::Following),
            _ => None,
        };
        if cursor.eat("CURRENT") {
            cursor.expect("ROW")?;
            return Some(FrameBound::CurrentRow);
        }
        if cursor.eat("UNBOUNDED") {
            return Some(FrameBound::Unbounded(side(cursor)?));
        }
        let offset = Box::new(self.operand(cursor)?);
        Some(FrameBound::Offset(offset, side(cursor)?))
    }
}
