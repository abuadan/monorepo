//! Lowering queries.
//!
//! [`Lowerer::query`] never fails: a part of a shape it does not expect is kept as not checked, at
//! its own location.

use chronicle_lexer::{Symbol, TextRange};
use chronicle_parser::operator_form::{Form, Part};
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, with_room};
use chronicle_views::{self as views, AstNode};

use super::cursor::{Cursor, is_trivia};
use super::expr::{keywords, set_quantifier};
use super::{Lowered, Lowerer};
use crate::{
    Chain, Cte, ExpectedPart, Expr, Fetch, FetchCount, FetchFirst, FrameBound, FrameSide,
    FrameUnits, FromItem, Ident, Join, JoinCondition, JoinKind, Keyword, KnownToken, KnownWord,
    Limit, Link, Loc, Located, Materialization, NamedWindow, NotCheckedReason, NullsPlacement,
    Query, QueryBody, Replacement, RowRange, Select, SelectItem, SelectQuantifier, SetOperator,
    SetOperatorKind, SortDirection, SortItem, TableRef, TableSource, UnexpectedShape, Wildcard,
    WindowFrame, WindowSpec, With, Word,
};

/// A query body with the `ORDER BY`, `LIMIT` and `FETCH` that apply to it.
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
    fetch: Option<Fetch>,
}

impl Tail {
    fn is_empty(&self) -> bool {
        self.order_by.is_none() && self.limit.is_none() && self.fetch.is_none()
    }
}

fn set_operator_kind(word: &Word) -> SetOperatorKind {
    match word {
        Word::Keyword(Keyword::Union) => SetOperatorKind::Union,
        Word::Keyword(Keyword::Intersect) => SetOperatorKind::Intersect,
        Word::Keyword(Keyword::Except) => SetOperatorKind::Except,
        other => SetOperatorKind::Dialect(other.text().to_owned()),
    }
}

/// Reads `ROW` or `ROWS`, and says whether one was there.
fn row_or_rows(cursor: &mut Cursor) -> bool {
    cursor.eat(Keyword::Row) || cursor.eat(Keyword::Rows)
}

impl Lowerer<'_> {
    /// The query of a `Query` node, reported at `loc` (its brackets included, where it has any).
    pub(super) fn query(&self, node: &SyntaxNode, loc: Loc) -> Query {
        with_room(|| self.query_parts(node, loc.clone())).unwrap_or_else(|shape| Query {
            with: None,
            body: QueryBody::NotChecked(crate::NotChecked {
                loc: loc.clone(),
                ..self.unknown(shape, node)
            }),
            order_by: None,
            limit: None,
            fetch: None,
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

    fn query_parts(&self, node: &SyntaxNode, loc: Loc) -> Lowered<Query> {
        let mut cursor = Cursor::over(node);
        let with = match cursor.node(SyntaxKind::WithClause) {
            Some(with) => Some(self.with(&with)?),
            None => None,
        };
        let body = cursor
            .any_node()
            .ok_or_else(|| cursor.unexpected(ExpectedPart::QueryBody))?;
        let mut tail = Tail::default();
        if let Some(clause) = cursor.node(SyntaxKind::OrderByClause) {
            tail.order_by = Some(self.order_by(&clause)?);
        }
        if let Some(clause) = cursor.node(SyntaxKind::LimitClause) {
            tail.limit = Some(self.limit(&clause)?);
        }
        if let Some(clause) = cursor.node(SyntaxKind::FetchClause) {
            tail.fetch = Some(self.fetch(&clause)?);
        }
        cursor.finish()?;
        // Brackets around the whole query change nothing: `((SELECT 1))` is `SELECT 1`.
        if with.is_none() && tail.is_empty() && body.kind() == SyntaxKind::ParenthesizedQuery {
            return Ok(Query {
                loc,
                ..self.subquery(&body)
            });
        }
        let mut operand = self.query_operand(&body, node.kind())?;
        if tail.is_empty() {
            tail = std::mem::take(&mut operand.tail);
        }
        Ok(Query {
            with,
            body: self.nested(operand),
            order_by: tail.order_by,
            limit: tail.limit,
            fetch: tail.fetch,
            loc,
        })
    }

    /// `operand` as a body: a query of its own if it has an `ORDER BY`, a `LIMIT` or a `FETCH`.
    fn nested(&self, operand: Operand) -> QueryBody {
        if operand.tail.is_empty() {
            return operand.body;
        }
        QueryBody::Query(Box::new(Query {
            with: None,
            body: operand.body,
            order_by: operand.tail.order_by,
            limit: operand.tail.limit,
            fetch: operand.tail.fetch,
            loc: self.loc_at(operand.range),
        }))
    }

    /// The query term `node`, a child of a node of kind `parent`.
    fn query_operand(&self, node: &SyntaxNode, parent: SyntaxKind) -> Lowered<Operand> {
        with_room(|| match node.kind() {
            SyntaxKind::Select => Ok(self.select(node)),
            SyntaxKind::ParenthesizedQuery => Ok(self.bracketed_query(node)),
            SyntaxKind::SetOperation => self.set_operation(node),
            // A dialect's query term: a body of no known shape, beside whatever surrounds it.
            kind => {
                let reason = self.dialect.reason(kind).ok_or(UnexpectedShape {
                    node: parent,
                    expected: ExpectedPart::QueryBody,
                })?;
                Ok(Operand {
                    body: QueryBody::NotChecked(self.not_checked(reason, node)),
                    tail: Tail::default(),
                    range: node.text_range(),
                })
            }
        })
    }

    /// Brackets around a query with nothing of its own beside the body change nothing.
    fn bracketed_query(&self, node: &SyntaxNode) -> Operand {
        let query = self.subquery(node);
        // Every field by name: one left out here would be dropped without a word.
        let Query {
            with,
            body: _,
            order_by,
            limit,
            fetch,
            loc: _,
        } = &query;
        let plain = with.is_none() && order_by.is_none() && limit.is_none() && fetch.is_none();
        Operand {
            body: if plain {
                query.body
            } else {
                QueryBody::Query(Box::new(query))
            },
            tail: Tail::default(),
            range: node.text_range(),
        }
    }

    /// A chain of set operations. The grammar gives an `ORDER BY` or `LIMIT` at the end of the chain
    /// to the last `SELECT`, but it applies to the whole result, so it is handed up.
    fn set_operation(&self, node: &SyntaxNode) -> Lowered<Operand> {
        let mut cursor = Cursor::over(node);
        let term = |cursor: &mut Cursor| {
            let term = cursor
                .any_node()
                .ok_or_else(|| cursor.unexpected(ExpectedPart::QueryBody))?;
            self.query_operand(&term, node.kind())
        };
        let mut before = term(&mut cursor)?;
        let mut operators = Vec::new();
        let mut bodies = Vec::new();
        while !cursor.is_empty() {
            operators.push(self.set_operator(&mut cursor)?);
            let next = term(&mut cursor)?;
            bodies.push(self.nested(std::mem::replace(&mut before, next)));
        }
        let tail = std::mem::take(&mut before.tail);
        bodies.push(before.body);
        let mut bodies = bodies.into_iter();
        let bracketed = node
            .children()
            .next()
            .is_some_and(|child| child.kind() == SyntaxKind::ParenthesizedQuery);
        let no_operator = || cursor.unexpected(ExpectedPart::AnyKeyword);
        let first = bodies.next().ok_or_else(no_operator)?;
        let mut links = operators
            .into_iter()
            .zip(bodies)
            .map(|(operator, operand)| Link { operator, operand });
        let second = links.next().ok_or_else(no_operator)?;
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
        Ok(Operand {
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
                .find(|word| set_operator_kind(word) == operator.kind)
                .and_then(|word| operators.binding(word))
        };
        level(one).is_some_and(|binding| level(other) == Some(binding))
    }

    fn set_operator(&self, cursor: &mut Cursor) -> Lowered<SetOperator> {
        let kind = set_operator_kind(&cursor.expect_word()?);
        let quantifier = set_quantifier(cursor);
        Ok(SetOperator { kind, quantifier })
    }

    fn with(&self, node: &SyntaxNode) -> Lowered<With> {
        let mut cursor = Cursor::over(node);
        cursor.expect(Keyword::With)?;
        let recursive = cursor.eat(Keyword::Recursive);
        let mut ctes = Vec::new();
        loop {
            ctes.push(self.cte(&cursor.expect_node(SyntaxKind::CommonTableExpression)?)?);
            if !cursor.eat(&Symbol::Comma) {
                break;
            }
        }
        cursor.finish()?;
        Ok(With {
            recursive,
            ctes,
            loc: self.loc(node),
        })
    }

    fn cte(&self, node: &SyntaxNode) -> Lowered<Cte> {
        let mut cursor = Cursor::over(node);
        let name = self.name(&mut cursor)?;
        let columns = match cursor.node(SyntaxKind::CteColumnList) {
            Some(columns) => self.names_in_brackets(&mut Cursor::over(&columns))?,
            None => Vec::new(),
        };
        cursor.expect(Keyword::As)?;
        let materialization = if cursor.eat(Keyword::Not) {
            cursor.expect(KnownWord::Materialized)?;
            Some(Materialization::NotMaterialized)
        } else if cursor.eat(KnownWord::Materialized) {
            Some(Materialization::Materialized)
        } else {
            None
        };
        let query = self.subquery(&cursor.expect_node(SyntaxKind::ParenthesizedQuery)?);
        cursor.finish()?;
        Ok(Cte {
            name,
            columns,
            materialization,
            query,
            loc: self.loc(node),
        })
    }

    /// `(a, b)`, to the end of `cursor`.
    fn names_in_brackets(&self, cursor: &mut Cursor) -> Lowered<Vec<Ident>> {
        let names = self.bracketed_names(cursor)?;
        if cursor.is_empty() {
            Ok(names)
        } else {
            Err(cursor.unexpected(ExpectedPart::End))
        }
    }

    /// `(a, b)`.
    pub(super) fn bracketed_names(&self, cursor: &mut Cursor) -> Lowered<Vec<Ident>> {
        cursor.expect(&Symbol::LParen)?;
        let mut names = vec![self.name(cursor)?];
        while cursor.eat(&Symbol::Comma) {
            names.push(self.name(cursor)?);
        }
        cursor.expect(&Symbol::RParen)?;
        Ok(names)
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
        let shape = |expected| UnexpectedShape {
            node: node.kind(),
            expected,
        };
        let mut tail = Tail::default();
        let mut seen = Vec::new();
        for element in node.children_with_tokens() {
            let child = match element {
                SyntaxElement::Token(token) if is_trivia(token.kind()) => continue,
                SyntaxElement::Token(token) => {
                    let quantifier = match KnownToken::word(token.text()) {
                        Some(KnownToken::Keyword(Keyword::Select)) => continue,
                        Some(KnownToken::Keyword(Keyword::All)) => SelectQuantifier::All,
                        Some(KnownToken::Keyword(Keyword::Distinct)) => SelectQuantifier::Distinct,
                        _ => {
                            let part = self.unknown_word(shape(ExpectedPart::Clause), &token);
                            select.not_checked.push(part);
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
            let placed = if seen.contains(&child.kind()) {
                Err(shape(ExpectedPart::OnlyOne(child.kind())))
            } else {
                self.clause(&child, &mut select, &mut tail)
            };
            seen.push(child.kind());
            if let Err(shape) = placed {
                select.not_checked.push(self.unknown(shape, &child));
            }
        }
        Operand {
            body: QueryBody::Select(select),
            tail,
            range: node.text_range(),
        }
    }

    /// Puts one clause in its place. A dialect's clause has none, nor has one of a shape this does
    /// not expect.
    fn clause(&self, node: &SyntaxNode, select: &mut Select, tail: &mut Tail) -> Lowered<()> {
        let no_place = UnexpectedShape {
            node: SyntaxKind::Select,
            expected: ExpectedPart::Clause,
        };
        if self.dialect.reason(node.kind()).is_some() {
            return Err(no_place);
        }
        match node.kind() {
            SyntaxKind::SelectList => self.select_list(node, select),
            SyntaxKind::FromClause => self.from(node, select),
            SyntaxKind::WhereClause => {
                select.where_clause = Some(self.condition(node, Keyword::Where)?);
            }
            SyntaxKind::GroupByClause => select.group_by = Some(self.group_by(node)?),
            SyntaxKind::HavingClause => {
                select.having = Some(self.condition(node, Keyword::Having)?);
            }
            SyntaxKind::WindowClause => select.windows = Some(self.windows(node)?),
            SyntaxKind::OrderByClause => tail.order_by = Some(self.order_by(node)?),
            SyntaxKind::LimitClause => tail.limit = Some(self.limit(node)?),
            SyntaxKind::FetchClause => tail.fetch = Some(self.fetch(node)?),
            _ => return Err(no_place),
        }
        Ok(())
    }

    fn group_by(&self, node: &SyntaxNode) -> Lowered<Located<Vec<Expr>>> {
        let mut cursor = Cursor::over(node);
        cursor.expect(Keyword::Group)?;
        cursor.expect(Keyword::By)?;
        let keys = self.expr_list(&mut cursor)?;
        cursor.finish()?;
        Ok(self.located(node, keys))
    }

    fn windows(&self, node: &SyntaxNode) -> Lowered<Located<Vec<NamedWindow>>> {
        let mut cursor = Cursor::over(node);
        cursor.expect(Keyword::Window)?;
        let mut windows = Vec::new();
        loop {
            let window = cursor.expect_node(SyntaxKind::NamedWindow)?;
            let mut parts = Cursor::over(&window);
            let name = self.name(&mut parts)?;
            parts.expect(Keyword::As)?;
            let spec = self.window_spec(&parts.expect_node(SyntaxKind::WindowSpec)?)?;
            parts.finish()?;
            windows.push(NamedWindow { name, spec });
            if !cursor.eat(&Symbol::Comma) {
                break;
            }
        }
        cursor.finish()?;
        Ok(self.located(node, windows))
    }

    pub(super) fn located<T>(&self, node: &SyntaxNode, value: T) -> Located<T> {
        Located {
            value,
            loc: self.loc(node),
        }
    }

    /// `word condition`.
    pub(super) fn condition(&self, node: &SyntaxNode, word: Keyword) -> Lowered<Located<Expr>> {
        let mut cursor = Cursor::over(node);
        cursor.expect(word)?;
        let condition = self.operand(&mut cursor)?;
        cursor.finish()?;
        Ok(self.located(node, condition))
    }

    pub(super) fn expr_list(&self, cursor: &mut Cursor) -> Lowered<Vec<Expr>> {
        let mut items = vec![self.operand(cursor)?];
        while cursor.eat(&Symbol::Comma) {
            items.push(self.operand(cursor)?);
        }
        Ok(items)
    }

    /// The items of the select list. A word between them that is no comma is kept beside them.
    fn select_list(&self, node: &SyntaxNode, select: &mut Select) {
        let mut cursor = Cursor::over(node);
        let shape = cursor.unexpected(ExpectedPart::Node(SyntaxKind::SelectItem));
        let mut items = Vec::new();
        while let Some(element) = cursor.any() {
            match element {
                SyntaxElement::Node(item) => items.push(self.select_item(&item).unwrap_or_else(
                    |shape| SelectItem::Expr {
                        expr: self.expr_not_checked(shape, &item),
                        alias: None,
                    },
                )),
                SyntaxElement::Token(token) if token.kind() == SyntaxKind::Comma => {}
                SyntaxElement::Token(token) => {
                    select.not_checked.push(self.unknown_word(shape, &token));
                }
            }
        }
        select.items = self.located(node, items);
    }

    fn select_item(&self, node: &SyntaxNode) -> Lowered<SelectItem> {
        if node.kind() != SyntaxKind::SelectItem {
            return Err(UnexpectedShape {
                node: SyntaxKind::SelectList,
                expected: ExpectedPart::Node(SyntaxKind::SelectItem),
            });
        }
        let mut cursor = Cursor::over(node);
        let item = match cursor.peek_kind() {
            Some(SyntaxKind::Star | SyntaxKind::QualifiedStar | SyntaxKind::Wildcard) => {
                SelectItem::Wildcard(self.star(node, &mut cursor)?)
            }
            _ => self.expr_item(&mut cursor)?,
        };
        cursor.finish()?;
        Ok(item)
    }

    fn expr_item(&self, cursor: &mut Cursor) -> Lowered<SelectItem> {
        let expr = self.operand(cursor)?;
        let alias = match cursor.node(SyntaxKind::Alias) {
            Some(alias) => Some(self.alias(&alias)?.value),
            None => None,
        };
        Ok(SelectItem::Expr { expr, alias })
    }

    /// `*`, `t.*` or a dialect's spelling, as the select item `node`.
    fn star(&self, node: &SyntaxNode, cursor: &mut Cursor) -> Lowered<Wildcard> {
        if let Some(spelled) = cursor.node(SyntaxKind::Wildcard) {
            return self.wildcard(&spelled);
        }
        let qualifier = match cursor.node(SyntaxKind::QualifiedStar) {
            Some(star) => {
                let mut parts = Cursor::over(&star);
                let path = parts.expect_node(SyntaxKind::Path)?;
                parts.expect(&Symbol::Dot)?;
                parts.expect(&Symbol::Star)?;
                parts.finish()?;
                Some(self.object_name(&path)?)
            }
            None => {
                cursor.expect(&Symbol::Star)?;
                None
            }
        };
        Ok(Wildcard {
            qualifier,
            except: Vec::new(),
            replace: Vec::new(),
            loc: self.loc(node),
        })
    }

    /// A dialect's spelling of `*`. The words between the parts are the dialect's own; what the
    /// parts mean is said by their node kinds.
    pub(super) fn wildcard(&self, node: &SyntaxNode) -> Lowered<Wildcard> {
        let mut cursor = Cursor::over(node);
        cursor.expect(&Symbol::Star)?;
        let mut except = Vec::new();
        if let Some(part) = cursor.node(SyntaxKind::WildcardExcept) {
            let mut names = Cursor::over(&part);
            while !names.is_empty() {
                if !names.skip_words() {
                    except.push(self.name(&mut names)?);
                }
            }
        }
        let mut replace = Vec::new();
        if let Some(part) = cursor.node(SyntaxKind::WildcardReplace) {
            let mut parts = Cursor::over(&part);
            parts.skip_words();
            while !parts.is_empty() {
                let expr = self.operand(&mut parts)?;
                parts.skip_words();
                let column = self.name(&mut parts)?;
                parts.skip_words();
                replace.push(Replacement { expr, column });
            }
        }
        cursor.finish()?;
        Ok(Wildcard {
            qualifier: None,
            except,
            replace,
            loc: self.loc(node),
        })
    }

    fn alias(&self, node: &SyntaxNode) -> Lowered<Located<Ident>> {
        let mut cursor = Cursor::over(node);
        cursor.eat(Keyword::As);
        let name = self.name(&mut cursor)?;
        cursor.finish()?;
        Ok(self.located(node, name))
    }

    /// The tables and joins of `FROM`. A dialect's own join is kept as not checked.
    fn from(&self, node: &SyntaxNode, select: &mut Select) {
        let mut cursor = Cursor::over(node);
        let shape = cursor.unexpected(ExpectedPart::Table);
        cursor.eat(Keyword::From);
        while let Some(element) = cursor.any() {
            let child = match element {
                SyntaxElement::Node(child) => child,
                SyntaxElement::Token(token) if token.kind() == SyntaxKind::Comma => continue,
                SyntaxElement::Token(token) => {
                    select.not_checked.push(self.unknown_word(shape, &token));
                    continue;
                }
            };
            match child.kind() {
                SyntaxKind::TableReference => select.from.push(FromItem {
                    table: self.table_ref(&child),
                    joins: Vec::new(),
                }),
                SyntaxKind::JoinClause if self.dialect.reason(child.kind()).is_none() => {
                    self.push_join(&child, select);
                }
                _ => select.not_checked.push(self.unknown(shape, &child)),
            }
        }
    }

    /// Puts a join after the table it follows.
    fn push_join(&self, node: &SyntaxNode, select: &mut Select) {
        let no_table = UnexpectedShape {
            node: SyntaxKind::FromClause,
            expected: ExpectedPart::Node(SyntaxKind::TableReference),
        };
        let shape = match (self.join(node), select.from.last_mut()) {
            (Ok(join), Some(item)) => return item.joins.push(join),
            (Ok(_), None) => no_table,
            (Err(shape), _) => shape,
        };
        select.not_checked.push(self.unknown(shape, node));
    }

    /// A table with its alias. A part this does not expect makes the whole reference not checked.
    pub(super) fn table_ref(&self, node: &SyntaxNode) -> TableRef {
        let loc = self.loc(node);
        self.table_ref_parts(node, loc.clone())
            .unwrap_or_else(|shape| TableRef {
                lateral: false,
                source: self.table_not_checked(shape, node),
                alias: None,
                loc,
            })
    }

    fn table_ref_parts(&self, node: &SyntaxNode, loc: Loc) -> Lowered<TableRef> {
        let mut cursor = Cursor::over(node);
        let shape = cursor.unexpected(ExpectedPart::Table);
        let table = cursor.any_node().ok_or(shape)?;
        let source = match table.kind() {
            SyntaxKind::Path => TableSource::Name(self.object_name(&table)?),
            SyntaxKind::ParenthesizedQuery => {
                TableSource::Subquery(Box::new(self.subquery(&table)))
            }
            _ => self.table_not_checked(shape, &table),
        };
        let alias = match cursor.node(SyntaxKind::Alias) {
            Some(alias) => Some(self.alias(&alias)?),
            None => None,
        };
        cursor.finish()?;
        Ok(TableRef {
            lateral: false,
            source,
            alias,
            loc,
        })
    }

    /// A source of no known shape, reported whole. If it holds dialect syntax, that is the reason.
    fn table_not_checked(&self, shape: UnexpectedShape, node: &SyntaxNode) -> TableSource {
        let reason = self
            .dialect
            .outermost_reason(node)
            .unwrap_or(NotCheckedReason::UnexpectedShape(shape));
        TableSource::NotChecked(self.not_checked(reason, node))
    }

    fn join(&self, node: &SyntaxNode) -> Lowered<Join> {
        let mut cursor = Cursor::over(node);
        let form = cursor.expect_form()?;
        let (natural, kind) = match form.parts() {
            [Part::Word(Word::Keyword(Keyword::Natural)), kind @ ..] if !kind.is_empty() => {
                (true, kind)
            }
            kind => (false, kind),
        };
        let kind = match keywords(kind).as_slice() {
            [Keyword::Join] | [Keyword::Inner, Keyword::Join] => JoinKind::Inner,
            [Keyword::Left, Keyword::Join] | [Keyword::Left, Keyword::Outer, Keyword::Join] => {
                JoinKind::Left
            }
            [Keyword::Right, Keyword::Join] | [Keyword::Right, Keyword::Outer, Keyword::Join] => {
                JoinKind::Right
            }
            [Keyword::Full, Keyword::Join] | [Keyword::Full, Keyword::Outer, Keyword::Join] => {
                JoinKind::Full
            }
            [Keyword::Cross, Keyword::Join] => JoinKind::Cross,
            _ => JoinKind::Dialect(Form::from(kind.to_vec()).to_string()),
        };
        let table = self.table_ref(&cursor.expect_node(SyntaxKind::TableReference)?);
        let condition = if let Some(on) = cursor.node(SyntaxKind::JoinOn) {
            Some(JoinCondition::On(self.condition(&on, Keyword::On)?.value))
        } else if let Some(using) = cursor.node(SyntaxKind::JoinUsing) {
            let mut columns = Cursor::over(&using);
            columns.expect(Keyword::Using)?;
            Some(JoinCondition::Using(self.names_in_brackets(&mut columns)?))
        } else {
            None
        };
        cursor.finish()?;
        Ok(Join {
            natural,
            kind,
            table,
            condition,
            loc: self.loc(node),
        })
    }

    fn order_by(&self, node: &SyntaxNode) -> Lowered<Located<Vec<SortItem>>> {
        let mut cursor = Cursor::over(node);
        cursor.expect(Keyword::Order)?;
        cursor.expect(Keyword::By)?;
        let mut items = Vec::new();
        loop {
            items.push(self.sort_item(&cursor.expect_node(SyntaxKind::SortItem)?)?);
            if !cursor.eat(&Symbol::Comma) {
                break;
            }
        }
        cursor.finish()?;
        Ok(self.located(node, items))
    }

    fn sort_item(&self, node: &SyntaxNode) -> Lowered<SortItem> {
        let mut cursor = Cursor::over(node);
        let expr = self.operand(&mut cursor)?;
        let direction = cursor.token_as(SortDirection::written);
        let nulls = if !cursor.eat(KnownWord::Nulls) {
            None
        } else if cursor.eat(KnownWord::First) {
            Some(NullsPlacement::First)
        } else {
            cursor.expect(KnownWord::Last)?;
            Some(NullsPlacement::Last)
        };
        cursor.finish()?;
        Ok(SortItem {
            expr,
            direction,
            nulls,
        })
    }

    fn limit(&self, node: &SyntaxNode) -> Lowered<Limit> {
        let mut cursor = Cursor::over(node);
        let count = if cursor.eat(KnownWord::Limit) {
            Some(self.boxed_operand(&mut cursor)?)
        } else {
            None
        };
        let offset = if cursor.eat(Keyword::Offset) {
            Some(self.boxed_operand(&mut cursor)?)
        } else {
            None
        };
        let rows = match (count, offset) {
            (Some(count), Some(offset)) => RowRange::OffsetAndCount { offset, count },
            (Some(count), None) => RowRange::Count(count),
            (None, Some(offset)) => RowRange::Offset(offset),
            (None, None) => {
                return Err(cursor.unexpected(ExpectedPart::OneOf(&[
                    KnownToken::Word(KnownWord::Limit),
                    KnownToken::Keyword(Keyword::Offset),
                ])));
            }
        };
        cursor.finish()?;
        Ok(Limit {
            rows,
            loc: self.loc(node),
        })
    }

    /// The words that change nothing (`FIRST`, `ROWS`, `ONLY`) may be left out: Snowflake does.
    fn fetch(&self, node: &SyntaxNode) -> Lowered<Fetch> {
        let mut cursor = Cursor::over(node);
        let rows = if cursor.eat(Keyword::Offset) {
            let offset = self.boxed_operand(&mut cursor)?;
            row_or_rows(&mut cursor);
            if cursor.is_empty() {
                RowRange::Offset(offset)
            } else {
                let count = self.fetch_first(&mut cursor)?;
                RowRange::OffsetAndCount { offset, count }
            }
        } else {
            RowRange::Count(self.fetch_first(&mut cursor)?)
        };
        cursor.finish()?;
        Ok(Fetch {
            rows,
            loc: self.loc(node),
        })
    }

    fn fetch_first(&self, cursor: &mut Cursor) -> Lowered<FetchFirst> {
        cursor.expect(Keyword::Fetch)?;
        let _ = cursor.eat(KnownWord::First) || cursor.eat(KnownWord::Next);
        let count = if row_or_rows(cursor) {
            None
        } else {
            let count = self.boxed_operand(cursor)?;
            let percent = cursor.eat(Keyword::Percent);
            row_or_rows(cursor);
            Some(if percent {
                FetchCount::Percent(count)
            } else {
                FetchCount::Rows(count)
            })
        };
        let with_ties = cursor.eat(Keyword::With);
        if with_ties {
            cursor.expect(KnownWord::Ties)?;
        } else {
            cursor.eat(Keyword::Only);
        }
        Ok(FetchFirst { count, with_ties })
    }

    pub(super) fn window_spec(&self, node: &SyntaxNode) -> Lowered<WindowSpec> {
        let mut cursor = Cursor::over(node);
        cursor.expect(&Symbol::LParen)?;
        let partition_by = if cursor.eat(Keyword::Partition) {
            cursor.expect(Keyword::By)?;
            self.expr_list(&mut cursor)?
        } else {
            Vec::new()
        };
        let order_by = match cursor.node(SyntaxKind::OrderByClause) {
            Some(clause) => self.order_by(&clause)?.value,
            None => Vec::new(),
        };
        let frame = match cursor.node(SyntaxKind::WindowFrame) {
            Some(frame) => Some(self.window_frame(&frame)?),
            None => None,
        };
        cursor.expect(&Symbol::RParen)?;
        cursor.finish()?;
        Ok(WindowSpec {
            partition_by,
            order_by,
            frame,
            loc: self.loc(node),
        })
    }

    fn window_frame(&self, node: &SyntaxNode) -> Lowered<WindowFrame> {
        let mut cursor = Cursor::over(node);
        let units = match cursor.known_word() {
            Some(KnownToken::Keyword(Keyword::Rows)) => FrameUnits::Rows,
            Some(KnownToken::Keyword(Keyword::Range)) => FrameUnits::Range,
            Some(KnownToken::Keyword(Keyword::Groups)) => FrameUnits::Groups,
            _ => {
                return Err(cursor.unexpected(ExpectedPart::OneOf(&[
                    KnownToken::Keyword(Keyword::Rows),
                    KnownToken::Keyword(Keyword::Range),
                    KnownToken::Keyword(Keyword::Groups),
                ])));
            }
        };
        let between = cursor.eat(Keyword::Between);
        let start = self.frame_bound(&mut cursor)?;
        let end = if between {
            cursor.expect(Keyword::And)?;
            Some(self.frame_bound(&mut cursor)?)
        } else {
            None
        };
        cursor.finish()?;
        Ok(WindowFrame { units, start, end })
    }

    fn frame_bound(&self, cursor: &mut Cursor) -> Lowered<FrameBound> {
        let side = |cursor: &mut Cursor| match cursor.known_word() {
            Some(KnownToken::Word(KnownWord::Preceding)) => Ok(FrameSide::Preceding),
            Some(KnownToken::Word(KnownWord::Following)) => Ok(FrameSide::Following),
            _ => Err(cursor.unexpected(ExpectedPart::OneOf(&[
                KnownToken::Word(KnownWord::Preceding),
                KnownToken::Word(KnownWord::Following),
            ]))),
        };
        if cursor.eat(Keyword::Current) {
            cursor.expect(Keyword::Row)?;
            return Ok(FrameBound::CurrentRow);
        }
        if cursor.eat(KnownWord::Unbounded) {
            return Ok(FrameBound::Unbounded(side(cursor)?));
        }
        let offset = Box::new(self.operand(cursor)?);
        Ok(FrameBound::Offset(offset, side(cursor)?))
    }
}
