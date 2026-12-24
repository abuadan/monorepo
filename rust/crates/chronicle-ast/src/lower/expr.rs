//! Lowering expressions.
//!
//! [`Lowerer::expr`] never fails: a node of a shape it does not expect, down to a single extra
//! word, becomes [`ExprKind::NotChecked`] at the node's own location. It recurses as deep as the
//! syntax tree, which the parser's nesting limit bounds; a chain is read by a loop.

use chronicle_parser::operators::{Assoc, Level, Operand, Position};
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken, with_room};
use chronicle_views::AstNode;

use super::cursor::{Cursor, is_literal};
use super::{
    Lowered, Lowerer, lower_ident, lower_path, significant_tokens, with_parentheses, written,
};
use crate::{
    Arg, BinaryOp, Call, CallPart, CastStyle, Chain, ExpectedPart, Expr, ExprKind, Ident, InSet,
    IntervalUnit, IsTest, Link, Literal, LiteralKind, Loc, Located, ObjectName, Over, Quantifier,
    Query, SetQuantifier, StructField, TypeName, UnaryOp, UnexpectedShape, WhenBranch, Wildcard,
};

impl Lowerer<'_> {
    /// The expression `node` stands for, without the parentheses around it.
    pub(super) fn expr(&self, node: &SyntaxNode) -> Expr {
        with_room(|| self.expr_here(node))
    }

    fn expr_here(&self, node: &SyntaxNode) -> Expr {
        // One expression in parentheses is that expression; more than one is a row.
        if node.kind() == SyntaxKind::ParenthesizedExpression {
            return match self.bracketed(node) {
                Ok(mut items) if items.len() == 1 => items.remove(0),
                Ok(items) => self.at(node, ExprKind::Row(items)),
                Err(shape) => self.expr_not_checked(shape, node),
            };
        }
        match self.expr_kind(node) {
            Ok(kind) => self.at(node, kind),
            Err(shape) => self.expr_not_checked(shape, node),
        }
    }

    fn at(&self, node: &SyntaxNode, kind: ExprKind) -> Expr {
        Expr {
            kind,
            loc: self.loc(node),
        }
    }

    /// `node`, where an expression stands, kept as not checked because of `shape`.
    pub(super) fn expr_not_checked(&self, shape: UnexpectedShape, node: &SyntaxNode) -> Expr {
        self.at(node, ExprKind::NotChecked(self.unknown(shape, node)))
    }

    /// As [`Self::operand`], when one comes next.
    fn optional_operand(&self, cursor: &mut Cursor) -> Lowered<Option<Expr>> {
        let next = cursor.peek_kind();
        match next.is_some_and(|kind| is_literal(kind) || chronicle_views::Expr::can_cast(kind)) {
            true => self.operand(cursor).map(Some),
            false => Ok(None),
        }
    }

    /// The next operand: an expression node or a literal token.
    pub(super) fn operand(&self, cursor: &mut Cursor) -> Lowered<Expr> {
        if let Some(node) = cursor.expr_node() {
            return Ok(self.expr(&node));
        }
        if !cursor.peek_kind().is_some_and(is_literal) {
            return Err(cursor.unexpected(ExpectedPart::Expression));
        }
        let (literal, loc) = self.literal(cursor)?;
        Ok(Expr {
            kind: ExprKind::Literal(literal),
            loc,
        })
    }

    /// The next operand at its location as written, with the brackets around it.
    pub(super) fn operand_as_written(&self, cursor: &mut Cursor) -> Lowered<Located<Expr>> {
        if let Some(node) = cursor.expr_node() {
            return Ok(self.located(&node, self.expr(&node)));
        }
        let value = self.operand(cursor)?;
        let loc = value.loc.clone();
        Ok(Located { value, loc })
    }

    pub(super) fn boxed_operand(&self, cursor: &mut Cursor) -> Lowered<Box<Expr>> {
        self.operand(cursor).map(Box::new)
    }

    /// The next literal, with the `UESCAPE` clause that may follow it.
    fn literal(&self, cursor: &mut Cursor) -> Lowered<(Literal, Loc)> {
        let token = cursor
            .literal()
            .ok_or_else(|| cursor.unexpected(ExpectedPart::Literal))?;
        let kind = match token.kind() {
            SyntaxKind::Number => LiteralKind::Number,
            SyntaxKind::Parameter => LiteralKind::Parameter,
            _ => LiteralKind::String,
        };
        let mut range = token.text_range();
        let uescape = match cursor.node(SyntaxKind::UescapeClause) {
            Some(clause) => {
                range = range.cover(clause.text_range());
                let escape = string_in(&clause).ok_or(UnexpectedShape {
                    node: clause.kind(),
                    expected: ExpectedPart::Literal,
                })?;
                Some(escape.text().to_owned())
            }
            None => None,
        };
        let literal = Literal {
            kind,
            written: token.text().to_owned(),
            uescape,
        };
        Ok((literal, self.loc_at(range)))
    }

    /// The value of an expression node of a kind of its own.
    ///
    /// Only a dispatch: this is on the stack once per nesting level, and an unoptimised build gives
    /// every arm's values room in its frame, so each construct is read in a method of its own.
    fn expr_kind(&self, node: &SyntaxNode) -> Lowered<ExprKind> {
        let mut cursor = Cursor::over(node);
        let unknown = cursor.unexpected(ExpectedPart::Expression);
        if self.dialect.reason(node.kind()).is_some() {
            return Err(unknown);
        }
        let kind = match node.kind() {
            SyntaxKind::ColumnRef => self.column(&mut cursor),
            // What a literal word means is its node's kind; the word itself only names the function of
            // a bare call (D73).
            SyntaxKind::NullLiteral => cursor.expect_keyword().map(|_| ExprKind::Null),
            SyntaxKind::TrueLiteral => cursor.expect_keyword().map(|_| ExprKind::Boolean(true)),
            SyntaxKind::FalseLiteral => cursor.expect_keyword().map(|_| ExprKind::Boolean(false)),
            SyntaxKind::BareCallExpr => cursor
                .expect_keyword()
                .map(|function| ExprKind::BareCall { function }),
            SyntaxKind::BinaryExpression => self.infix(node, &mut cursor),
            SyntaxKind::TernaryExpression => self.ternary(&mut cursor),
            SyntaxKind::PrefixExpression => self.prefix(&mut cursor),
            SyntaxKind::PostfixExpression => self.postfix(&mut cursor),
            SyntaxKind::SubqueryExpr => self.scalar_subquery(node, &mut cursor),
            SyntaxKind::CallExpr => self.call_or_exists(&mut cursor),
            SyntaxKind::WindowCallExpr => self.window_call(&mut cursor),
            SyntaxKind::SpecialCallExpr => self.keyword_call(&mut cursor),
            SyntaxKind::CastExpr => self.cast(&mut cursor),
            SyntaxKind::CaseExpr => self.case(&mut cursor),
            SyntaxKind::ExtractExpr => self.extract(&mut cursor),
            SyntaxKind::QuantifiedExpr => self.quantified(&mut cursor),
            SyntaxKind::IntervalExpr => self.interval(&mut cursor),
            SyntaxKind::TypedLiteralExpr => self.typed_literal(&mut cursor),
            SyntaxKind::ArrayExpr => self.array(&mut cursor),
            SyntaxKind::StructExpr => self.structure(&mut cursor),
            _ => Err(unknown),
        }?;
        cursor.finish()?;
        Ok(kind)
    }

    /// `-x`, `NOT x`.
    fn prefix(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let op = match cursor.expect_words()?.as_str() {
            "+" => UnaryOp::Plus,
            "-" => UnaryOp::Minus,
            "NOT" => UnaryOp::Not,
            other => UnaryOp::DialectPrefix(other.to_owned()),
        };
        let operand = self.boxed_operand(cursor)?;
        Ok(ExprKind::Unary { op, operand })
    }

    fn postfix(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let operand = self.boxed_operand(cursor)?;
        Ok(postfix(operand, &cursor.expect_words()?))
    }

    fn scalar_subquery(&self, node: &SyntaxNode, cursor: &mut Cursor) -> Lowered<ExprKind> {
        cursor.expect("(")?;
        let query = Box::new(self.query(&cursor.expect_node(SyntaxKind::Query)?, self.loc(node)));
        cursor.expect(")")?;
        Ok(ExprKind::Subquery(query))
    }

    fn window_call(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let call = self.call(&mut Cursor::over(
            &cursor.expect_node(SyntaxKind::CallExpr)?,
        ))?;
        cursor.expect("OVER")?;
        let over = match cursor.node(SyntaxKind::WindowSpec) {
            Some(spec) => Over::Spec(Box::new(self.window_spec(&spec)?)),
            None => Over::Name(self.name(cursor)?),
        };
        Ok(ExprKind::WindowCall { call, over })
    }

    fn cast(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        cursor.expect("CAST")?;
        cursor.expect("(")?;
        let operand = self.boxed_operand(cursor)?;
        cursor.expect("AS")?;
        let data_type = self.type_name(&cursor.expect_node(SyntaxKind::DataType)?);
        cursor.expect(")")?;
        Ok(ExprKind::Cast {
            operand,
            data_type,
            style: CastStyle::Function,
        })
    }

    fn extract(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        cursor.expect("EXTRACT")?;
        cursor.expect("(")?;
        let field = self.name(cursor)?;
        cursor.expect("FROM")?;
        let source = self.boxed_operand(cursor)?;
        cursor.expect(")")?;
        Ok(ExprKind::Extract { field, source })
    }

    fn quantified(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let quantifier = match cursor.word().as_deref() {
            Some("ANY") => Quantifier::Any,
            Some("ALL") => Quantifier::All,
            Some("SOME") => Quantifier::Some,
            _ => return Err(cursor.unexpected(ExpectedPart::OneOf(&["ANY", "ALL", "SOME"]))),
        };
        cursor.expect("(")?;
        let operand = Box::new(self.query_or_operand(cursor)?);
        cursor.expect(")")?;
        Ok(ExprKind::Quantified {
            quantifier,
            operand,
        })
    }

    fn interval(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        cursor.expect("INTERVAL")?;
        let (value, _) = self.literal(cursor)?;
        let unit = match cursor.keyword() {
            None => None,
            Some(from) if cursor.eat("TO") => {
                let to = cursor.expect_keyword()?;
                Some(IntervalUnit::Range { from, to })
            }
            Some(only) => Some(IntervalUnit::Single(only)),
        };
        Ok(ExprKind::Interval { value, unit })
    }

    fn typed_literal(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let type_name = cursor.expect_keyword()?;
        let (value, _) = self.literal(cursor)?;
        Ok(ExprKind::TypedLiteral { type_name, value })
    }

    fn array(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        cursor.expect("ARRAY")?;
        cursor.expect("[")?;
        let items = self.list_until(cursor, "]", |cursor| self.operand(cursor))?;
        Ok(ExprKind::Array(items))
    }

    fn structure(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        cursor.expect("STRUCT")?;
        cursor.expect("(")?;
        let fields = self.list_until(cursor, ")", |cursor| {
            let expr = self.operand(cursor)?;
            let name = match cursor.eat("AS") {
                true => Some(self.name(cursor)?),
                false => None,
            };
            Ok(StructField { expr, name })
        })?;
        Ok(ExprKind::Struct(fields))
    }

    /// The items of a comma-separated list, up to and with the token `close`; possibly none.
    pub(super) fn list_until<T>(
        &self,
        cursor: &mut Cursor,
        close: &'static str,
        mut item: impl FnMut(&mut Cursor) -> Lowered<T>,
    ) -> Lowered<Vec<T>> {
        let mut items = Vec::new();
        if cursor.eat(close) {
            return Ok(items);
        }
        loop {
            items.push(item(cursor)?);
            if !cursor.eat(",") {
                cursor.expect(close)?;
                return Ok(items);
            }
        }
    }

    /// The expressions between the parentheses of a `ParenthesizedExpression`.
    fn bracketed(&self, node: &SyntaxNode) -> Lowered<Vec<Expr>> {
        let mut cursor = Cursor::over(node);
        cursor.expect("(")?;
        let items = self.list_until(&mut cursor, ")", |cursor| self.operand(cursor))?;
        cursor.finish()?;
        Ok(items)
    }

    /// A column's name. Each segment is one part, whatever its quote.
    fn column(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let name = self.column_path(&cursor.expect_node(SyntaxKind::Path)?)?;
        Ok(ExprKind::Column(name))
    }

    /// The name of a column, in a `Path` node.
    pub(super) fn column_path(&self, node: &SyntaxNode) -> Lowered<ObjectName> {
        let mut parts = chronicle_views::children::<chronicle_views::NameRef>(node)
            .map(|name| self.ident(name.syntax()))
            .collect::<Lowered<Vec<_>>>()?;
        let name = parts.pop().ok_or_else(|| UnexpectedShape {
            node: node.kind(),
            expected: ExpectedPart::Name,
        })?;
        Ok(ObjectName {
            qualifiers: parts,
            name,
            written: super::written_text(node),
            loc: self.loc(node),
        })
    }

    /// The next name, one that refers to something or one that defines it.
    pub(super) fn name(&self, cursor: &mut Cursor) -> Lowered<Ident> {
        self.optional_name(cursor)?
            .ok_or_else(|| cursor.unexpected(ExpectedPart::Name))
    }

    /// As [`Self::name`], when one comes next.
    pub(super) fn optional_name(&self, cursor: &mut Cursor) -> Lowered<Option<Ident>> {
        cursor
            .node(SyntaxKind::Name)
            .or_else(|| cursor.node(SyntaxKind::NameRef))
            .map(|node| self.ident(&node))
            .transpose()
    }

    /// The name in a `Name` or `NameRef` node.
    pub(super) fn ident(&self, node: &SyntaxNode) -> Lowered<Ident> {
        let token = node
            .children_with_tokens()
            .filter_map(SyntaxElement::into_token)
            .find(|token| {
                matches!(
                    token.kind(),
                    SyntaxKind::Identifier | SyntaxKind::QuotedIdentifier
                )
            })
            .ok_or(UnexpectedShape {
                node: node.kind(),
                expected: ExpectedPart::Name,
            })?;
        lower_ident(token.text().to_owned(), node, self.dialect, self.file)
    }

    /// `a op b op c`, one flat chain, or the operators whose right side is not one more operand:
    /// `x::type`, `x IN (...)` and `x LIKE pattern`.
    fn infix(&self, node: &SyntaxNode, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let first = self.boxed_operand(cursor)?;
        let words = cursor.expect_words()?;
        let negated = words.starts_with("NOT ");
        match words.as_str() {
            "::" => Ok(ExprKind::Cast {
                operand: first,
                data_type: self.type_name(&cursor.expect_node(SyntaxKind::DataType)?),
                style: CastStyle::DoubleColon,
            }),
            "IN" | "NOT IN" => Ok(ExprKind::In {
                operand: first,
                negated,
                set: self.in_set(cursor)?,
            }),
            "LIKE" | "NOT LIKE" => Ok(ExprKind::Like {
                operand: first,
                negated,
                pattern: self.boxed_operand(cursor)?,
                escape: None,
            }),
            _ => self.chain(node, *first, &words, cursor),
        }
    }

    /// The chain whose first operand and first operator are read, to its end. Parentheses around the
    /// start of a chain change nothing, so in `(a + b) - c` the bracketed chain and the outer one
    /// are one chain, as in `a + b - c`.
    fn chain(
        &self,
        node: &SyntaxNode,
        first: Expr,
        words: &str,
        cursor: &mut Cursor,
    ) -> Lowered<ExprKind> {
        let mut links = vec![self.link(words, cursor)?];
        while let Some(words) = cursor.words() {
            links.push(self.link(&words, cursor)?);
        }
        let bracketed = node
            .children()
            .next()
            .is_some_and(|child| child.kind() == SyntaxKind::ParenthesizedExpression);
        let joined = |inner: &Chain<Expr, BinaryOp>| {
            let operator =
                |links: &[Link<Expr, BinaryOp>]| links.first().map(|l| l.operator.clone());
            operator(&inner.links)
                .zip(operator(&links))
                .is_some_and(|(before, after)| self.join_one_chain(&before, &after))
        };
        Ok(ExprKind::Binary(match first {
            Expr {
                kind: ExprKind::Binary(mut inner),
                ..
            } if bracketed && joined(&inner) => {
                inner.links.extend(links);
                inner
            }
            first => Chain {
                first: Box::new(first),
                links,
            },
        }))
    }

    fn link(&self, words: &str, cursor: &mut Cursor) -> Lowered<Link<Expr, BinaryOp>> {
        Ok(Link {
            operator: BinaryOp::from_words(words),
            operand: self.operand(cursor)?,
        })
    }

    /// Whether the dialect puts both operators on one left-associative level, so that `a op b op c`
    /// reads as `(a op b) op c`.
    fn join_one_chain(&self, one: &BinaryOp, other: &BinaryOp) -> bool {
        let declares = |level: &Level, op: &BinaryOp| {
            level.operators.iter().any(|declared| {
                declared.position == Position::Infix(Operand::Expression)
                    && declared.node.is_none()
                    && BinaryOp::from_words(&declared.form.to_string().to_ascii_uppercase()) == *op
            })
        };
        self.dialect.parse.operators().levels().iter().any(|level| {
            level.assoc == Assoc::Left && declares(level, one) && declares(level, other)
        })
    }

    fn in_set(&self, cursor: &mut Cursor) -> Lowered<InSet> {
        if let Some(list) = cursor.node(SyntaxKind::ParenthesizedExpression) {
            return Ok(InSet::List(self.bracketed(&list)?));
        }
        if let Some(query) = cursor.node(SyntaxKind::SubqueryExpr) {
            return Ok(InSet::Subquery(Box::new(self.subquery(&query))));
        }
        Ok(InSet::Expr(self.boxed_operand(cursor)?))
    }

    fn ternary(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let operand = self.boxed_operand(cursor)?;
        let words = cursor.expect_words()?;
        let negated = words.starts_with("NOT ");
        let second = self.boxed_operand(cursor)?;
        let separator = cursor.expect_words()?;
        let third = self.boxed_operand(cursor)?;
        match (words.as_str(), separator.as_str()) {
            ("BETWEEN" | "NOT BETWEEN", "AND") => Ok(ExprKind::Between {
                operand,
                negated,
                low: second,
                high: third,
            }),
            ("LIKE" | "NOT LIKE", "ESCAPE") => Ok(ExprKind::Like {
                operand,
                negated,
                pattern: second,
                escape: Some(third),
            }),
            _ => Err(cursor.unexpected(ExpectedPart::OneOf(&["BETWEEN", "LIKE"]))),
        }
    }

    /// A call, or `EXISTS (query)`, which the grammar reads as a call of a function named `EXISTS`.
    fn call_or_exists(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let mut call = self.call(cursor)?;
        let function = &call.function;
        let is_exists = call.quantifier.is_none()
            && function.qualifiers.is_empty()
            && function.name.quote == crate::Quote::Unquoted
            && function.name.value.eq_ignore_ascii_case("EXISTS");
        if is_exists && call.args.len() == 1 {
            match call.args.pop() {
                Some(Arg::Expr(Expr {
                    kind: ExprKind::Subquery(query),
                    ..
                })) => return Ok(ExprKind::Exists(query)),
                other => call.args.extend(other),
            }
        }
        Ok(ExprKind::Call(call))
    }

    fn call(&self, cursor: &mut Cursor) -> Lowered<Call> {
        let path = cursor.expect_node(SyntaxKind::Path)?;
        let function = lower_path(&path, self.dialect, self.file)?;
        let mut args = Cursor::over(&cursor.expect_node(SyntaxKind::ArgList)?);
        args.expect("(")?;
        let quantifier = self.set_quantifier(&mut args);
        let arguments = self.list_until(&mut args, ")", |cursor| self.arg(cursor))?;
        args.finish()?;
        Ok(Call {
            function,
            quantifier,
            args: arguments,
        })
    }

    fn arg(&self, cursor: &mut Cursor) -> Lowered<Arg> {
        if let Some(range) = cursor.star() {
            return Ok(Arg::Wildcard(Wildcard {
                qualifier: None,
                except: Vec::new(),
                replace: Vec::new(),
                loc: self.loc_at(range),
            }));
        }
        if let Some(node) = cursor.node(SyntaxKind::Wildcard) {
            return Ok(Arg::Wildcard(self.wildcard(&node)?));
        }
        Ok(Arg::Expr(self.query_or_operand(cursor)?))
    }

    /// An operand, or a query whose brackets are the call's own, as in `EXISTS (SELECT 1)`.
    fn query_or_operand(&self, cursor: &mut Cursor) -> Lowered<Expr> {
        let Some(node) = cursor.node(SyntaxKind::Query) else {
            return self.operand(cursor);
        };
        let loc = self.loc_at(with_parentheses(&node));
        let query: Query = self.query(&node, loc.clone());
        Ok(Expr {
            kind: ExprKind::Subquery(Box::new(query)),
            loc,
        })
    }

    pub(super) fn set_quantifier(&self, cursor: &mut Cursor) -> Option<SetQuantifier> {
        if cursor.eat("ALL") {
            Some(SetQuantifier::All)
        } else if cursor.eat("DISTINCT") {
            Some(SetQuantifier::Distinct)
        } else {
            None
        }
    }

    /// `TRIM(LEADING 'x' FROM a)`: a word, then keywords and arguments in brackets.
    fn keyword_call(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let function = cursor.expect_keyword()?;
        cursor.expect("(")?;
        let mut parts = Vec::new();
        while !cursor.eat(")") {
            if cursor.eat(",") {
                continue;
            }
            parts.push(match self.optional_operand(cursor)? {
                Some(argument) => CallPart::Expr(argument),
                None => CallPart::Keyword(cursor.expect_keyword()?),
            });
        }
        Ok(ExprKind::KeywordCall { function, parts })
    }

    fn case(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        cursor.expect("CASE")?;
        let operand = self.optional_operand(cursor)?.map(Box::new);
        let mut branches = Vec::new();
        while let Some(node) = cursor.node(SyntaxKind::WhenBranch) {
            let mut branch = Cursor::over(&node);
            branch.expect("WHEN")?;
            let condition = self.operand(&mut branch)?;
            branch.expect("THEN")?;
            let result = self.operand(&mut branch)?;
            branch.finish()?;
            branches.push(WhenBranch { condition, result });
        }
        let otherwise = match cursor.eat("ELSE") {
            true => Some(self.boxed_operand(cursor)?),
            false => None,
        };
        cursor.expect("END")?;
        Ok(ExprKind::Case {
            operand,
            branches,
            otherwise,
        })
    }

    pub(super) fn type_name(&self, node: &SyntaxNode) -> TypeName {
        TypeName {
            written: spaced_text(node),
            loc: self.loc(node),
        }
    }
}

fn postfix(operand: Box<Expr>, words: &str) -> ExprKind {
    let test = |text: &str| match text {
        "NULL" => Some(IsTest::Null),
        "TRUE" => Some(IsTest::True),
        "FALSE" => Some(IsTest::False),
        "UNKNOWN" => Some(IsTest::Unknown),
        _ => None,
    };
    let (negated, tested) = match words.strip_prefix("IS ") {
        Some(rest) => match rest.strip_prefix("NOT ") {
            Some(rest) => (true, test(rest)),
            None => (false, test(rest)),
        },
        None => (false, None),
    };
    match tested {
        Some(test) => ExprKind::Is {
            operand,
            negated,
            test,
        },
        None => ExprKind::Unary {
            op: UnaryOp::DialectPostfix(words.to_owned()),
            operand,
        },
    }
}

impl BinaryOp {
    /// The operator written as `words`, upper-cased and joined by one space.
    fn from_words(words: &str) -> Self {
        match words {
            "+" => Self::Add,
            "-" => Self::Subtract,
            "*" => Self::Multiply,
            "/" => Self::Divide,
            "%" => Self::Modulo,
            "||" => Self::Concat,
            "AND" => Self::And,
            "OR" => Self::Or,
            "=" => Self::Eq,
            "<>" | "!=" => Self::NotEq,
            "<" => Self::Lt,
            "<=" => Self::LtEq,
            ">" => Self::Gt,
            ">=" => Self::GtEq,
            "IS DISTINCT FROM" => Self::IsDistinctFrom,
            "IS NOT DISTINCT FROM" => Self::IsNotDistinctFrom,
            "SIMILAR TO" => Self::SimilarTo,
            "NOT SIMILAR TO" => Self::NotSimilarTo,
            other => Self::Dialect(other.to_owned()),
        }
    }
}

fn string_in(node: &SyntaxNode) -> Option<SyntaxToken> {
    node.children_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .find(|token| token.kind() == SyntaxKind::String)
}

/// The tokens of `node` with one spacing, whatever the source's, and its keywords in upper case:
/// `NUMERIC(10, 2)`.
fn spaced_text(node: &SyntaxNode) -> String {
    let mut text = String::new();
    let mut open = true;
    for token in significant_tokens(node) {
        if !open && !matches!(token.text(), "(" | ")" | "[" | "]" | "<" | ">" | "," | ".") {
            text.push(' ');
        }
        text.push_str(&written(&token));
        open = matches!(token.text(), "(" | "[" | "<" | ".");
    }
    text
}
