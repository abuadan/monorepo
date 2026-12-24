//! Lowering expressions.
//!
//! [`Lowerer::expr`] never fails: a node of a shape it does not expect, down to a single extra
//! word, becomes [`ExprKind::NotChecked`] at the node's own location. It recurses as deep as the
//! syntax tree, which the parser's nesting limit bounds; a chain is read by a loop.

use chronicle_lexer::Symbol;
use chronicle_parser::operator_form::{Form, Part};
use chronicle_parser::operators::{Assoc, Level, Operand, Position};
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken, with_room};
use chronicle_views::AstNode;

use super::cursor::{Cursor, is_literal};
use super::{Lowered, Lowerer, significant_tokens, with_parentheses, written};
use crate::{
    Arg, BinaryOp, Call, CallPart, CastStyle, Chain, ExpectedPart, Expr, ExprKind, Ident, InSet,
    IntervalUnit, IsTest, Keyword, KnownToken, KnownWord, Link, Literal, LiteralKind, Loc, Located,
    ObjectName, Over, Quantifier, Query, SetQuantifier, StructField, TypeName, UnaryOp,
    UnexpectedShape, WhenBranch, Wildcard, Word,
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
        if next.is_some_and(|kind| is_literal(kind) || chronicle_views::Expr::can_cast(kind)) {
            self.operand(cursor).map(Some)
        } else {
            Ok(None)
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
        let form = cursor.expect_form()?;
        let op = match form.parts() {
            [Part::Symbol(Symbol::Plus)] => UnaryOp::Plus,
            [Part::Symbol(Symbol::Minus)] => UnaryOp::Minus,
            [Part::Word(Word::Keyword(Keyword::Not))] => UnaryOp::Not,
            _ => UnaryOp::DialectPrefix(form.to_string()),
        };
        let operand = self.boxed_operand(cursor)?;
        Ok(ExprKind::Unary { op, operand })
    }

    fn postfix(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let operand = self.boxed_operand(cursor)?;
        Ok(postfix(operand, &cursor.expect_form()?))
    }

    fn scalar_subquery(&self, node: &SyntaxNode, cursor: &mut Cursor) -> Lowered<ExprKind> {
        cursor.expect(&Symbol::LParen)?;
        let query = Box::new(self.query(&cursor.expect_node(SyntaxKind::Query)?, self.loc(node)));
        cursor.expect(&Symbol::RParen)?;
        Ok(ExprKind::Subquery(query))
    }

    fn window_call(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let call = self.call(&mut Cursor::over(
            &cursor.expect_node(SyntaxKind::CallExpr)?,
        ))?;
        cursor.expect(Keyword::Over)?;
        let over = match cursor.node(SyntaxKind::WindowSpec) {
            Some(spec) => Over::Spec(Box::new(self.window_spec(&spec)?)),
            None => Over::Name(self.name(cursor)?),
        };
        Ok(ExprKind::WindowCall { call, over })
    }

    fn cast(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        cursor.expect(Keyword::Cast)?;
        cursor.expect(&Symbol::LParen)?;
        let operand = self.boxed_operand(cursor)?;
        cursor.expect(Keyword::As)?;
        let data_type = self.type_name(&cursor.expect_node(SyntaxKind::DataType)?);
        cursor.expect(&Symbol::RParen)?;
        Ok(ExprKind::Cast {
            operand,
            data_type,
            style: CastStyle::Function,
        })
    }

    fn extract(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        cursor.expect(Keyword::Extract)?;
        cursor.expect(&Symbol::LParen)?;
        let field = self.name(cursor)?;
        cursor.expect(Keyword::From)?;
        let source = self.boxed_operand(cursor)?;
        cursor.expect(&Symbol::RParen)?;
        Ok(ExprKind::Extract { field, source })
    }

    fn quantified(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let quantifier = match cursor.known_word() {
            Some(KnownToken::Keyword(Keyword::Any)) => Quantifier::Any,
            Some(KnownToken::Keyword(Keyword::All)) => Quantifier::All,
            Some(KnownToken::Keyword(Keyword::Some)) => Quantifier::Some,
            _ => {
                return Err(cursor.unexpected(ExpectedPart::OneOf(&[
                    KnownToken::Keyword(Keyword::Any),
                    KnownToken::Keyword(Keyword::All),
                    KnownToken::Keyword(Keyword::Some),
                ])));
            }
        };
        cursor.expect(&Symbol::LParen)?;
        let operand = Box::new(self.query_or_operand(cursor)?);
        cursor.expect(&Symbol::RParen)?;
        Ok(ExprKind::Quantified {
            quantifier,
            operand,
        })
    }

    fn interval(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        cursor.expect(Keyword::Interval)?;
        let (value, _) = self.literal(cursor)?;
        let unit = match cursor.keyword() {
            None => None,
            Some(from) if cursor.eat(Keyword::To) => {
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
        cursor.expect(Keyword::Array)?;
        cursor.expect(&Symbol::LBracket)?;
        let items = cursor.list_until(&Symbol::RBracket, |cursor| self.operand(cursor))?;
        Ok(ExprKind::Array(items))
    }

    fn structure(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        cursor.expect(KnownWord::Struct)?;
        cursor.expect(&Symbol::LParen)?;
        let fields = cursor.list_until(&Symbol::RParen, |cursor| {
            let expr = self.operand(cursor)?;
            let name = if cursor.eat(Keyword::As) {
                Some(self.name(cursor)?)
            } else {
                None
            };
            Ok(StructField { expr, name })
        })?;
        Ok(ExprKind::Struct(fields))
    }

    /// The expressions between the parentheses of a `ParenthesizedExpression`.
    fn bracketed(&self, node: &SyntaxNode) -> Lowered<Vec<Expr>> {
        let mut cursor = Cursor::over(node);
        cursor.expect(&Symbol::LParen)?;
        let items = cursor.list_until(&Symbol::RParen, |cursor| self.operand(cursor))?;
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
        self.identifier(token.text().to_owned(), node)
    }

    /// `a op b op c`, one flat chain, or the operators whose right side is not one more operand:
    /// `x::type`, `x IN (...)` and `x LIKE pattern`.
    fn infix(&self, node: &SyntaxNode, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let first = self.boxed_operand(cursor)?;
        let form = cursor.expect_form()?;
        if form.parts() == [Part::Symbol(Symbol::DoubleColon)] {
            return Ok(ExprKind::Cast {
                operand: first,
                data_type: self.type_name(&cursor.expect_node(SyntaxKind::DataType)?),
                style: CastStyle::DoubleColon,
            });
        }
        let words = keywords(form.parts());
        let (negated, words) = without_not(&words);
        match words {
            [Keyword::In] => Ok(ExprKind::In {
                operand: first,
                negated,
                set: self.in_set(cursor)?,
            }),
            [Keyword::Like] => Ok(ExprKind::Like {
                operand: first,
                negated,
                pattern: self.boxed_operand(cursor)?,
                escape: None,
            }),
            _ => self.chain(node, *first, &form, cursor),
        }
    }

    /// The chain whose first operand and first operator are read, to its end. Parentheses around the
    /// start of a chain change nothing, so in `(a + b) - c` the bracketed chain and the outer one
    /// are one chain, as in `a + b - c`.
    fn chain(
        &self,
        node: &SyntaxNode,
        first: Expr,
        form: &Form,
        cursor: &mut Cursor,
    ) -> Lowered<ExprKind> {
        let mut links = vec![self.link(form, cursor)?];
        while let Some(form) = cursor.form() {
            links.push(self.link(&form, cursor)?);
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

    fn link(&self, form: &Form, cursor: &mut Cursor) -> Lowered<Link<Expr, BinaryOp>> {
        Ok(Link {
            operator: BinaryOp::written(form),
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
                    && BinaryOp::written(&declared.form) == *op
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
        let words = keywords(cursor.expect_form()?.parts());
        let (negated, words) = without_not(&words);
        let second = self.boxed_operand(cursor)?;
        let separator = keywords(cursor.expect_form()?.parts());
        let third = self.boxed_operand(cursor)?;
        match (words, separator.as_slice()) {
            ([Keyword::Between], [Keyword::And]) => Ok(ExprKind::Between {
                operand,
                negated,
                low: second,
                high: third,
            }),
            ([Keyword::Like], [Keyword::Escape]) => Ok(ExprKind::Like {
                operand,
                negated,
                pattern: second,
                escape: Some(third),
            }),
            _ => Err(cursor.unexpected(ExpectedPart::OneOf(&[
                KnownToken::Keyword(Keyword::Between),
                KnownToken::Keyword(Keyword::Like),
            ]))),
        }
    }

    /// A call, or `EXISTS (query)`, which the grammar reads as a call of a function named `EXISTS`.
    fn call_or_exists(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let mut call = self.call(cursor)?;
        let function = &call.function;
        let is_exists = call.quantifier.is_none()
            && function.qualifiers.is_empty()
            && function.name.quote == crate::Quote::Unquoted
            && Keyword::from_word(&function.name.value) == Some(Keyword::Exists);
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
        let function = self.object_name(&path)?;
        let mut args = Cursor::over(&cursor.expect_node(SyntaxKind::ArgList)?);
        args.expect(&Symbol::LParen)?;
        let quantifier = set_quantifier(&mut args);
        let arguments = args.list_until(&Symbol::RParen, |cursor| self.arg(cursor))?;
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

    /// `TRIM(LEADING 'x' FROM a)`: a word, then keywords and arguments in brackets.
    fn keyword_call(&self, cursor: &mut Cursor) -> Lowered<ExprKind> {
        let function = cursor.expect_keyword()?;
        cursor.expect(&Symbol::LParen)?;
        let mut parts = Vec::new();
        while !cursor.eat(&Symbol::RParen) {
            if cursor.eat(&Symbol::Comma) {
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
        cursor.expect(Keyword::Case)?;
        let operand = self.optional_operand(cursor)?.map(Box::new);
        let mut branches = Vec::new();
        while let Some(node) = cursor.node(SyntaxKind::WhenBranch) {
            let mut branch = Cursor::over(&node);
            branch.expect(Keyword::When)?;
            let condition = self.operand(&mut branch)?;
            branch.expect(Keyword::Then)?;
            let result = self.operand(&mut branch)?;
            branch.finish()?;
            branches.push(WhenBranch { condition, result });
        }
        let otherwise = if cursor.eat(Keyword::Else) {
            Some(self.boxed_operand(cursor)?)
        } else {
            None
        };
        cursor.expect(Keyword::End)?;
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

/// The parts of an operator or a join as keywords; none if one of them is something else, which
/// only a dialect's own can be.
pub(super) fn keywords(parts: &[Part]) -> Vec<Keyword> {
    let keyword = |part: &Part| match part {
        Part::Word(Word::Keyword(keyword)) => Some(*keyword),
        Part::Word(Word::Other(_)) | Part::Symbol(_) => None,
    };
    let keywords: Option<Vec<Keyword>> = parts.iter().map(keyword).collect();
    keywords.unwrap_or_default()
}

/// Whether `words` begins with `NOT`, and the words after it.
fn without_not(words: &[Keyword]) -> (bool, &[Keyword]) {
    match words {
        [Keyword::Not, rest @ ..] => (true, rest),
        _ => (false, words),
    }
}

/// `ALL` or `DISTINCT`, when it comes next.
pub(super) fn set_quantifier(cursor: &mut Cursor) -> Option<SetQuantifier> {
    if cursor.eat(Keyword::All) {
        Some(SetQuantifier::All)
    } else if cursor.eat(Keyword::Distinct) {
        Some(SetQuantifier::Distinct)
    } else {
        None
    }
}

fn postfix(operand: Box<Expr>, form: &Form) -> ExprKind {
    let words = keywords(form.parts());
    let (negated, tested) = match words.as_slice() {
        [Keyword::Is, tested @ ..] => without_not(tested),
        _ => (false, &[][..]),
    };
    let test = match tested {
        [Keyword::Null] => IsTest::Null,
        [Keyword::True] => IsTest::True,
        [Keyword::False] => IsTest::False,
        [Keyword::Unknown] => IsTest::Unknown,
        _ => {
            return ExprKind::Unary {
                op: UnaryOp::DialectPostfix(form.to_string()),
                operand,
            };
        }
    };
    ExprKind::Is {
        operand,
        negated,
        test,
    }
}

impl BinaryOp {
    /// The operator written as `form`.
    fn written(form: &Form) -> Self {
        if let [Part::Symbol(symbol)] = form.parts() {
            return match symbol {
                Symbol::Plus => Self::Add,
                Symbol::Minus => Self::Subtract,
                Symbol::Star => Self::Multiply,
                Symbol::Slash => Self::Divide,
                Symbol::Percent => Self::Modulo,
                Symbol::Concat => Self::Concat,
                Symbol::Eq => Self::Eq,
                Symbol::NotEq | Symbol::BangEq => Self::NotEq,
                Symbol::Lt => Self::Lt,
                Symbol::LtEq => Self::LtEq,
                Symbol::Gt => Self::Gt,
                Symbol::GtEq => Self::GtEq,
                other => Self::Dialect(other.text().to_owned()),
            };
        }
        match keywords(form.parts()).as_slice() {
            [Keyword::And] => Self::And,
            [Keyword::Or] => Self::Or,
            [Keyword::Is, Keyword::Distinct, Keyword::From] => Self::IsDistinctFrom,
            [Keyword::Is, Keyword::Not, Keyword::Distinct, Keyword::From] => {
                Self::IsNotDistinctFrom
            }
            [Keyword::Similar, Keyword::To] => Self::SimilarTo,
            [Keyword::Not, Keyword::Similar, Keyword::To] => Self::NotSimilarTo,
            _ => Self::Dialect(form.to_string()),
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
        let symbol = Symbol::from_text(token.text());
        let opens = matches!(
            symbol,
            Some(Symbol::LParen | Symbol::LBracket | Symbol::Lt | Symbol::Dot)
        );
        let closes = matches!(
            symbol,
            Some(Symbol::RParen | Symbol::RBracket | Symbol::Gt | Symbol::Comma)
        );
        if !open && !opens && !closes {
            text.push(' ');
        }
        text.push_str(&written(&token));
        open = opens;
    }
    text
}
