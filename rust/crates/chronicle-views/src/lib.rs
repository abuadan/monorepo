//! A typed view of the syntax tree.
//!
//! The tree ([`SyntaxNode`]) is uniform and lossless: every node is a kind and a range. This crate
//! puts Rust types on it, so code asks for a [`Select`] and its [`Select::where_clause`] instead of
//! searching children by kind. A typed node holds only the untyped node it came from; building one
//! costs nothing, and the tree is the single source of truth.
//!
//! Each node type implements [`AstNode`]: `cast` succeeds when the node has the right kind. Where a
//! position holds one of several kinds the type is an enum ([`Expr`], [`QueryBody`],
//! [`Statement`]). Dialects add node kinds this crate does not know, so those enums end in an
//! `Other` variant holding the plain node; code that must handle every case can match it
//! exhaustively and decide what to do with a kind it does not know.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod data_type;

use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};

/// A typed view of one kind (or one family of kinds) of syntax node.
pub trait AstNode: Sized {
    /// Whether a node of `kind` can be viewed as this type.
    fn can_cast(kind: SyntaxKind) -> bool;
    /// The typed view of `node`, if its kind fits.
    fn cast(node: SyntaxNode) -> Option<Self>;
    /// The node underneath.
    fn syntax(&self) -> &SyntaxNode;
}

/// The children of `node` that view as `T`, in order.
pub fn children<T: AstNode>(node: &SyntaxNode) -> impl Iterator<Item = T> + use<T> {
    node.children().filter_map(T::cast)
}

fn child<T: AstNode>(node: &SyntaxNode) -> Option<T> {
    children(node).next()
}

/// Declares a struct viewing nodes of one kind.
macro_rules! node {
    ($(#[$meta:meta])* $name:ident = $kind:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name(SyntaxNode);

        impl AstNode for $name {
            fn can_cast(kind: SyntaxKind) -> bool {
                kind == SyntaxKind::$kind
            }
            fn cast(node: SyntaxNode) -> Option<Self> {
                Self::can_cast(node.kind()).then_some(Self(node))
            }
            fn syntax(&self) -> &SyntaxNode {
                &self.0
            }
        }
    };
}

/// Declares an enum over several node types, with an `Other` variant for kinds it does not know.
macro_rules! node_enum {
    (
        $(#[$meta:meta])*
        $name:ident { $($variant:ident($ty:ident)),+ $(,)? }
        other: $other:expr
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant($ty),)+
            /// A node of a kind this crate has no type for, such as a dialect's own.
            Other(SyntaxNode),
        }

        impl AstNode for $name {
            fn can_cast(kind: SyntaxKind) -> bool {
                $($ty::can_cast(kind) ||)+ $other(kind)
            }
            fn cast(node: SyntaxNode) -> Option<Self> {
                $(if $ty::can_cast(node.kind()) {
                    return $ty::cast(node).map(Self::$variant);
                })+
                $other(node.kind()).then_some(Self::Other(node))
            }
            fn syntax(&self) -> &SyntaxNode {
                match self {
                    $(Self::$variant(inner) => inner.syntax(),)+
                    Self::Other(node) => node,
                }
            }
        }
    };
}

/// A kind a dialect allocated, not one the core owns.
fn is_dialect_kind(kind: SyntaxKind) -> bool {
    !kind.is_core()
}

node!(
    /// The whole file: a list of statements and the semicolons between them.
    Root = Root
);
node!(
    /// A query: an optional `WITH` clause and a body.
    Query = Query
);
node!(WithClause = WithClause);
node!(CommonTableExpression = CommonTableExpression);
node!(CteColumnList = CteColumnList);
node!(
    /// `left UNION right`, and the other set operations.
    SetOperation = SetOperation
);
node!(Select = Select);
node!(ParenthesizedQuery = ParenthesizedQuery);
node!(SelectList = SelectList);
node!(SelectItem = SelectItem);
node!(QualifiedStar = QualifiedStar);
node!(
    /// `*` with what a dialect writes after it: `* EXCEPT (a) REPLACE (b + 1 AS b)`.
    Wildcard = Wildcard
);
node!(
    /// The columns a [`Wildcard`] leaves out.
    WildcardExcept = WildcardExcept
);
node!(
    /// The columns a [`Wildcard`] replaces.
    WildcardReplace = WildcardReplace
);
node!(FromClause = FromClause);
node!(TableReference = TableReference);
node!(JoinClause = JoinClause);
node!(WhereClause = WhereClause);
node!(GroupByClause = GroupByClause);
node!(HavingClause = HavingClause);
node!(OrderByClause = OrderByClause);
node!(LimitClause = LimitClause);
node!(
    /// A name that defines something: an alias, a CTE, a column of a new table.
    Name = Name
);
node!(
    /// A name that refers to something.
    NameRef = NameRef
);
node!(
    /// Names joined by dots: `schema.table`.
    Path = Path
);
node!(Alias = Alias);
node!(DataType = DataType);
node!(CreateStatement = CreateStatement);
node!(InsertStatement = InsertStatement);
node!(UpdateStatement = UpdateStatement);
node!(DeleteStatement = DeleteStatement);
node!(MergeStatement = MergeStatement);
node!(AlterStatement = AlterStatement);
node!(DropStatement = DropStatement);
node!(ValuesClause = ValuesClause);
node!(SetClause = SetClause);
node!(Assignment = Assignment);
node!(ReturningClause = ReturningClause);
node!(ColumnDef = ColumnDef);
node!(Constraint = Constraint);
node!(BinaryExpr = BinaryExpression);
node!(PrefixExpr = PrefixExpression);
node!(PostfixExpr = PostfixExpression);
node!(TernaryExpr = TernaryExpression);
node!(ParenExpr = ParenthesizedExpression);
node!(
    /// A subquery used as a value: `x IN (SELECT 1)`, `(SELECT 1) + 1`.
    SubqueryExpr = SubqueryExpr
);
node!(ColumnRef = ColumnRef);
node!(CallExpr = CallExpr);
node!(ArgList = ArgList);
node!(CastExpr = CastExpr);
node!(CaseExpr = CaseExpr);
node!(ExtractExpr = ExtractExpr);
node!(
    /// `TRIM(...)`, `SUBSTRING(...)`, `POSITION(...)`, `OVERLAY(...)`.
    SpecialCallExpr = SpecialCallExpr
);
node!(
    /// `ANY (...)`, `ALL (...)`, `SOME (...)`.
    QuantifiedExpr = QuantifiedExpr
);
node!(
    /// `INTERVAL '1' DAY`.
    IntervalExpr = IntervalExpr
);
node!(
    /// `DATE '2024-01-01'`, `TIMESTAMP '...'`.
    TypedLiteralExpr = TypedLiteralExpr
);
node!(
    /// `ARRAY[1, 2]`.
    ArrayExpr = ArrayExpr
);
node!(
    /// `STRUCT(1 AS a, 2)`.
    StructExpr = StructExpr
);
node!(
    /// `f(x) OVER window`.
    WindowCallExpr = WindowCallExpr
);
node!(WindowSpec = WindowSpec);
node!(WindowFrame = WindowFrame);
node!(WindowClause = WindowClause);
node!(NamedWindow = NamedWindow);

node_enum!(
    /// A statement of a file.
    Statement {
        Query(Query),
        Create(CreateStatement),
        Insert(InsertStatement),
        Update(UpdateStatement),
        Delete(DeleteStatement),
        Merge(MergeStatement),
        Alter(AlterStatement),
        Drop(DropStatement),
    }
    other: is_dialect_kind
);

node_enum!(
    /// What a query is made of.
    QueryBody { Select(Select), Parenthesized(ParenthesizedQuery), Set(SetOperation) }
    other: |_| false
);

node_enum!(
    /// A node that stands as an expression. A literal is a token, not a node; see [`Operand`].
    Expr {
        Binary(BinaryExpr),
        Prefix(PrefixExpr),
        Postfix(PostfixExpr),
        Ternary(TernaryExpr),
        Paren(ParenExpr),
        Subquery(SubqueryExpr),
        Column(ColumnRef),
        Call(CallExpr),
        Cast(CastExpr),
        Case(CaseExpr),
        Extract(ExtractExpr),
        SpecialCall(SpecialCallExpr),
        Quantified(QuantifiedExpr),
        Interval(IntervalExpr),
        TypedLiteral(TypedLiteralExpr),
        Array(ArrayExpr),
        Struct(StructExpr),
        WindowCall(WindowCallExpr),
    }
    other: is_dialect_kind
);

/// An operand of an expression: an expression node, or a literal written directly.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Operand {
    Expr(Expr),
    /// A number or string token.
    Literal(SyntaxToken),
}

impl Operand {
    fn cast(element: SyntaxElement) -> Option<Self> {
        match element {
            SyntaxElement::Node(node) => Expr::cast(node).map(Self::Expr),
            SyntaxElement::Token(token)
                if matches!(
                    token.kind(),
                    SyntaxKind::Number | SyntaxKind::String | SyntaxKind::Parameter
                ) =>
            {
                Some(Self::Literal(token))
            }
            SyntaxElement::Token(_) => None,
        }
    }
}

fn operands(node: &SyntaxNode) -> impl Iterator<Item = Operand> + use<> {
    node.children_with_tokens().filter_map(Operand::cast)
}

impl Root {
    pub fn statements(&self) -> impl Iterator<Item = Statement> + use<> {
        children(&self.0)
    }
}

impl Query {
    pub fn with_clause(&self) -> Option<WithClause> {
        child(&self.0)
    }
    pub fn body(&self) -> Option<QueryBody> {
        child(&self.0)
    }
}

impl WithClause {
    pub fn ctes(&self) -> impl Iterator<Item = CommonTableExpression> + use<> {
        children(&self.0)
    }
}

impl CommonTableExpression {
    pub fn name(&self) -> Option<Name> {
        child(&self.0)
    }
    pub fn columns(&self) -> Option<CteColumnList> {
        child(&self.0)
    }
    pub fn query(&self) -> Option<ParenthesizedQuery> {
        child(&self.0)
    }
}

impl CteColumnList {
    pub fn names(&self) -> impl Iterator<Item = Name> + use<> {
        children(&self.0)
    }
}

impl ParenthesizedQuery {
    pub fn query(&self) -> Option<Query> {
        child(&self.0)
    }
}

/// A chain of set operations on one precedence level: `a UNION b EXCEPT c` is one node with three
/// operands and two operators. A tighter level is an operand of its own.
impl SetOperation {
    /// The queries the operators join, in order.
    pub fn operands(&self) -> impl Iterator<Item = QueryBody> + use<> {
        children(&self.0)
    }
    /// The operators between the operands, in order, such as `UNION` and `EXCEPT ALL`.
    pub fn operators(&self) -> impl Iterator<Item = InfixOperator> + use<> {
        infix_operators(&self.0, |element| QueryBody::can_cast(element.kind()))
    }
}

impl Select {
    pub fn select_list(&self) -> Option<SelectList> {
        child(&self.0)
    }
    pub fn from_clause(&self) -> Option<FromClause> {
        child(&self.0)
    }
    pub fn where_clause(&self) -> Option<WhereClause> {
        child(&self.0)
    }
    pub fn group_by_clause(&self) -> Option<GroupByClause> {
        child(&self.0)
    }
    pub fn having_clause(&self) -> Option<HavingClause> {
        child(&self.0)
    }
    pub fn order_by_clause(&self) -> Option<OrderByClause> {
        child(&self.0)
    }
    pub fn window_clause(&self) -> Option<WindowClause> {
        child(&self.0)
    }
    pub fn limit_clause(&self) -> Option<LimitClause> {
        child(&self.0)
    }
}

impl SelectList {
    pub fn items(&self) -> impl Iterator<Item = SelectItem> + use<> {
        children(&self.0)
    }
}

impl SelectItem {
    /// The expression, or `None` for `*` and `t.*`.
    pub fn expr(&self) -> Option<Operand> {
        operands(&self.0).next()
    }
    pub fn alias(&self) -> Option<Alias> {
        child(&self.0)
    }
    pub fn qualified_star(&self) -> Option<QualifiedStar> {
        child(&self.0)
    }
    /// The dialect's spelling of `*`, when more than the star is written.
    pub fn wildcard(&self) -> Option<Wildcard> {
        child(&self.0)
    }
}

impl Wildcard {
    pub fn except(&self) -> Option<WildcardExcept> {
        child(&self.0)
    }
    pub fn replace(&self) -> Option<WildcardReplace> {
        child(&self.0)
    }
}

impl WildcardExcept {
    /// The columns left out, in order.
    pub fn columns(&self) -> impl Iterator<Item = NameRef> + use<> {
        children(&self.0)
    }
}

impl WildcardReplace {
    /// The values, in order, each beside the column at the same place in
    /// [`columns`](Self::columns).
    pub fn values(&self) -> impl Iterator<Item = Operand> + use<> {
        operands(&self.0)
    }
    /// The columns replaced, in order.
    pub fn columns(&self) -> impl Iterator<Item = NameRef> + use<> {
        children(&self.0)
    }
}

impl QualifiedStar {
    pub fn path(&self) -> Option<Path> {
        child(&self.0)
    }
}

impl FromClause {
    pub fn tables(&self) -> impl Iterator<Item = TableReference> + use<> {
        children(&self.0)
    }
    pub fn joins(&self) -> impl Iterator<Item = JoinClause> + use<> {
        children(&self.0)
    }
}

impl TableReference {
    pub fn path(&self) -> Option<Path> {
        child(&self.0)
    }
    pub fn alias(&self) -> Option<Alias> {
        child(&self.0)
    }
    pub fn subquery(&self) -> Option<ParenthesizedQuery> {
        child(&self.0)
    }
}

impl JoinClause {
    pub fn table(&self) -> Option<TableReference> {
        child(&self.0)
    }
}

impl WhereClause {
    pub fn condition(&self) -> Option<Operand> {
        operands(&self.0).next()
    }
}

impl Name {
    /// The name as written, quotes included.
    pub fn text(&self) -> Option<String> {
        name_text(&self.0)
    }
}

impl NameRef {
    /// The name as written, quotes included.
    pub fn text(&self) -> Option<String> {
        name_text(&self.0)
    }
}

fn name_text(node: &SyntaxNode) -> Option<String> {
    node.children_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .find(|token| {
            matches!(
                token.kind(),
                SyntaxKind::Identifier | SyntaxKind::QuotedIdentifier
            )
        })
        .map(|token| token.text().to_owned())
}

impl Path {
    pub fn segments(&self) -> impl Iterator<Item = NameRef> + use<> {
        children(&self.0)
    }
    /// The segments of a path that defines something.
    pub fn defined_segments(&self) -> impl Iterator<Item = Name> + use<> {
        children(&self.0)
    }
}

impl Alias {
    pub fn name(&self) -> Option<Name> {
        child(&self.0)
    }
}

/// What a `CREATE` statement makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CreateKind {
    /// `CREATE TABLE`, in any of its forms.
    Table,
    /// `CREATE VIEW`, in any of its forms.
    View,
}

impl CreateStatement {
    /// Whether the statement makes a table or a view, from its `TABLE` or `VIEW` keyword.
    pub fn kind(&self) -> Option<CreateKind> {
        self.0
            .children_with_tokens()
            .filter_map(SyntaxElement::into_token)
            .find_map(|token| {
                if token_text_is(&token, "TABLE") {
                    Some(CreateKind::Table)
                } else if token_text_is(&token, "VIEW") {
                    Some(CreateKind::View)
                } else {
                    None
                }
            })
    }

    /// The table or view the statement defines.
    pub fn path(&self) -> Option<Path> {
        child(&self.0)
    }
    pub fn query(&self) -> Option<Query> {
        child(&self.0)
    }
}

/// A chain of infix operators on one precedence level: `a + b - c` is one node with three operands
/// and two operators, so a long chain is a wide node, not a deep tree. A tighter level is an
/// operand of its own: `a + b * c` has the operands `a` and `b * c`.
impl BinaryExpr {
    /// The operands, in order.
    pub fn operands(&self) -> impl Iterator<Item = Operand> + use<> {
        operands(&self.0)
    }
    /// The operators between the node's parts, in order, such as `+` or `IS DISTINCT FROM`. A
    /// data type is not an operand but keeps its operator: `x::int` has one operand and one
    /// operator.
    pub fn operators(&self) -> impl Iterator<Item = InfixOperator> + use<> {
        infix_operators(&self.0, |element| Operand::cast(element.clone()).is_some())
    }
}

/// One operator between two operands of a chain: its tokens, in order, one or more.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InfixOperator(Vec<SyntaxToken>);

impl InfixOperator {
    /// The operator's tokens, such as `IS`, `DISTINCT` and `FROM`.
    pub fn tokens(&self) -> &[SyntaxToken] {
        &self.0
    }
    /// The operator as written, its tokens joined by one space: `IS DISTINCT FROM`.
    pub fn text(&self) -> String {
        self.0
            .iter()
            .map(SyntaxToken::text)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The operators in `node`: each run of tokens between two of its parts, trivia left out. A part
/// is a child node or an operand token (`is_operand`), so a part that is not an operand, such as
/// the data type of `x::int`, still ends an operator's run.
fn infix_operators(
    node: &SyntaxNode,
    is_operand: impl Fn(&SyntaxElement) -> bool,
) -> std::vec::IntoIter<InfixOperator> {
    let mut runs = Vec::new();
    let mut run = Vec::new();
    for element in node.children_with_tokens() {
        let is_part = element.as_node().is_some() || is_operand(&element);
        if is_part {
            if !run.is_empty() {
                runs.push(InfixOperator(std::mem::take(&mut run)));
            }
        } else if let SyntaxElement::Token(token) = element
            && !matches!(
                token.kind(),
                SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
            )
        {
            run.push(token);
        }
    }
    if !run.is_empty() {
        runs.push(InfixOperator(run));
    }
    runs.into_iter()
}

impl PrefixExpr {
    pub fn operand(&self) -> Option<Operand> {
        operands(&self.0).next()
    }
    pub fn operator(&self) -> Option<SyntaxToken> {
        operator_token(&self.0)
    }
}

impl PostfixExpr {
    pub fn operand(&self) -> Option<Operand> {
        operands(&self.0).next()
    }
}

impl TernaryExpr {
    pub fn operands(&self) -> impl Iterator<Item = Operand> + use<> {
        operands(&self.0)
    }
}

impl ParenExpr {
    pub fn inner(&self) -> Option<Operand> {
        operands(&self.0).next()
    }
}

impl SubqueryExpr {
    pub fn query(&self) -> Option<Query> {
        child(&self.0)
    }
}

impl ColumnRef {
    pub fn path(&self) -> Option<Path> {
        child(&self.0)
    }
}

impl CallExpr {
    pub fn name(&self) -> Option<Path> {
        child(&self.0)
    }
    pub fn args(&self) -> Option<ArgList> {
        child(&self.0)
    }
}

impl ArgList {
    pub fn args(&self) -> impl Iterator<Item = Operand> + use<> {
        operands(&self.0)
    }
}

fn operator_token(node: &SyntaxNode) -> Option<SyntaxToken> {
    node.children_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .find(|token| matches!(token.kind(), SyntaxKind::Operator | SyntaxKind::Keyword))
}

mod clauses;
pub use clauses::{
    JoinOn, JoinUsing, NullsPlacement, SortDirection, SortItem, TableSource, WhenBranch,
    WindowFilterClause,
};

fn token_text_is(token: &SyntaxToken, word: &str) -> bool {
    token.text().eq_ignore_ascii_case(word)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chronicle_parser::{ansi, parse};

    fn root(sql: &str) -> Root {
        let parse = parse(sql, &ansi::syntax()).into_result().unwrap();
        Root::cast(parse.syntax()).unwrap()
    }

    fn only_select(root: &Root) -> Select {
        let Some(Statement::Query(query)) = root.statements().next() else {
            panic!("expected a query statement");
        };
        let Some(QueryBody::Select(select)) = query.body() else {
            panic!("expected a select");
        };
        select
    }

    #[test]
    fn a_select_is_walked_by_type() {
        let root = root("SELECT a, b + 1 AS c FROM s.t AS x WHERE a > 2");
        let select = only_select(&root);
        let items: Vec<_> = select.select_list().unwrap().items().collect();
        assert_eq!(items.len(), 2);
        assert_eq!(
            items[1]
                .alias()
                .and_then(|a| a.name())
                .and_then(|n| n.text()),
            Some("c".to_owned())
        );
        let Some(Operand::Expr(Expr::Binary(sum))) = items[1].expr() else {
            panic!("expected a binary expression");
        };
        let operators: Vec<_> = sum.operators().map(|o| o.text()).collect();
        assert_eq!(operators, ["+"]);
        let operands: Vec<_> = sum.operands().collect();
        assert!(matches!(
            operands.as_slice(),
            [Operand::Expr(Expr::Column(_)), Operand::Literal(_)]
        ));

        let table = select.from_clause().unwrap().tables().next().unwrap();
        let segments: Vec<_> = table
            .path()
            .unwrap()
            .segments()
            .filter_map(|s| s.text())
            .collect();
        assert_eq!(segments, ["s", "t"]);
        assert!(select.where_clause().is_some());
        assert!(select.limit_clause().is_none());
    }

    #[test]
    fn set_operations_and_ctes_are_typed() {
        let root = root("WITH c(x) AS (SELECT 1) SELECT x FROM c UNION SELECT 2");
        let Some(Statement::Query(query)) = root.statements().next() else {
            panic!()
        };
        let cte = query.with_clause().unwrap().ctes().next().unwrap();
        assert_eq!(cte.name().and_then(|n| n.text()), Some("c".to_owned()));
        assert_eq!(cte.columns().unwrap().names().count(), 1);
        let Some(QueryBody::Set(set)) = query.body() else {
            panic!("expected a set operation");
        };
        let operators: Vec<_> = set.operators().map(|o| o.text()).collect();
        assert_eq!(operators, ["UNION"]);
        let operands: Vec<_> = set.operands().collect();
        assert!(matches!(
            operands.as_slice(),
            [QueryBody::Select(_), QueryBody::Select(_)]
        ));
    }

    /// The only expression of `SELECT <expression>`.
    fn only_expression(sql: &str) -> Option<Operand> {
        let root = root(sql);
        let select = only_select(&root);
        let item = select.select_list()?.items().next()?;
        item.expr()
    }

    #[test]
    fn a_chain_is_one_binary_expression_with_every_operand_and_operator_in_order() {
        let Some(Operand::Expr(Expr::Binary(chain))) =
            only_expression("SELECT a + 1 - b IS DISTINCT FROM c")
        else {
            panic!("expected a binary expression");
        };
        // `IS DISTINCT FROM` binds looser, so the `+ -` chain is its first operand.
        let operators: Vec<_> = chain.operators().map(|o| o.text()).collect();
        assert_eq!(operators, ["IS DISTINCT FROM"]);
        let operands: Vec<_> = chain.operands().collect();
        let [
            Operand::Expr(Expr::Binary(sum)),
            Operand::Expr(Expr::Column(_)),
        ] = operands.as_slice()
        else {
            panic!("expected the sum and a column: {operands:?}");
        };
        let operators: Vec<_> = sum.operators().map(|o| o.text()).collect();
        assert_eq!(operators, ["+", "-"]);
        let operands: Vec<_> = sum.operands().collect();
        assert!(matches!(
            operands.as_slice(),
            [
                Operand::Expr(Expr::Column(_)),
                Operand::Literal(_),
                Operand::Expr(Expr::Column(_))
            ]
        ));
    }

    #[test]
    fn an_operator_beside_a_data_type_is_kept() {
        // A data type is a part of the node but not an operand.
        let Some(Operand::Expr(Expr::Binary(binary))) = only_expression("SELECT x::int") else {
            panic!("expected a binary expression");
        };
        let operators: Vec<_> = binary.operators().map(|o| o.text()).collect();
        assert_eq!(operators, ["::"]);
        assert_eq!(binary.operands().count(), 1);
    }

    #[test]
    fn a_subquery_in_an_expression_is_an_operand_that_gives_its_query() {
        for (sql, operator, at) in [
            ("SELECT x IN (SELECT 1)", "IN", 1),
            ("SELECT x NOT IN (SELECT 1)", "NOT IN", 1),
            ("SELECT (SELECT 1) + 1", "+", 0),
        ] {
            let Some(Operand::Expr(Expr::Binary(binary))) = only_expression(sql) else {
                panic!("expected a binary expression: {sql}");
            };
            let operators: Vec<_> = binary.operators().map(|o| o.text()).collect();
            assert_eq!(operators, [operator], "{sql}");
            let operands: Vec<_> = binary.operands().collect();
            assert_eq!(operands.len(), 2, "{sql}");
            let Operand::Expr(Expr::Subquery(subquery)) = &operands[at] else {
                panic!("expected a subquery: {sql}: {operands:?}");
            };
            assert!(
                matches!(
                    subquery.query().and_then(|query| query.body()),
                    Some(QueryBody::Select(_))
                ),
                "{sql}"
            );
        }
    }

    #[test]
    fn a_chain_of_set_operations_is_one_node_with_every_operand_and_operator_in_order() {
        let root = root("SELECT 1 UNION SELECT 2 EXCEPT ALL SELECT 3");
        let Some(Statement::Query(query)) = root.statements().next() else {
            panic!()
        };
        let Some(QueryBody::Set(set)) = query.body() else {
            panic!("expected a set operation");
        };
        let operators: Vec<_> = set.operators().map(|o| o.text()).collect();
        assert_eq!(operators, ["UNION", "EXCEPT ALL"]);
        assert_eq!(set.operands().count(), 3);
        assert!(
            set.operands()
                .all(|operand| matches!(operand, QueryBody::Select(_)))
        );
    }

    #[test]
    fn statements_include_the_ones_a_dialect_declares_and_other_kinds_are_kept() {
        let root = root("CREATE TABLE t AS SELECT 1; SELECT 2");
        let statements: Vec<_> = root.statements().collect();
        assert!(matches!(statements[0], Statement::Create(_)));
        assert!(matches!(statements[1], Statement::Query(_)));
        let Statement::Create(create) = &statements[0] else {
            unreachable!()
        };
        let defined: Vec<_> = create
            .path()
            .unwrap()
            .defined_segments()
            .filter_map(|n| n.text())
            .collect();
        assert_eq!(defined, ["t"]);
        // A node of a kind this crate has no type for is kept, not dropped.
        assert!(Statement::can_cast(SyntaxKind::from_raw(
            SyntaxKind::CORE_END
        )));
        assert!(!Statement::can_cast(SyntaxKind::Select));
    }

    #[test]
    fn a_node_of_the_wrong_kind_does_not_cast() {
        let root = root("SELECT 1");
        assert!(Select::cast(root.syntax().clone()).is_none());
        assert!(Root::cast(root.syntax().clone()).is_some());
    }
}

#[cfg(test)]
mod data_type_tests {
    use super::*;
    use chronicle_parser::{ansi, parse};
    use chronicle_types::{DataType as Logical, FloatWidth, IntWidth};

    /// The logical type of the first `DataType` node in `CAST(a AS <ty>)`.
    fn logical_of(ty: &str) -> Logical {
        let dialect = ansi::syntax();
        let sql = format!("SELECT CAST(a AS {ty})");
        let tree = parse(&sql, &dialect).into_result().unwrap().syntax();
        let node = tree
            .descendants()
            .find_map(DataType::cast)
            .expect("a data type");
        node.logical(dialect.type_spellings())
    }

    #[test]
    fn spellings_map_to_logical_types() {
        assert_eq!(logical_of("bigint"), Logical::Int(IntWidth::W64));
        assert_eq!(
            logical_of("DOUBLE PRECISION"),
            Logical::Float(FloatWidth::W64)
        );
        assert_eq!(
            logical_of("numeric(10, 2)"),
            Logical::Decimal {
                precision: Some(10),
                scale: Some(2)
            }
        );
        assert_eq!(
            logical_of("varchar(20)"),
            Logical::String { max_len: Some(20) }
        );
        assert_eq!(
            logical_of("timestamp with time zone"),
            Logical::Timestamp {
                with_time_zone: true
            }
        );
    }

    #[test]
    fn nested_types_and_unknown_names_are_kept() {
        assert_eq!(
            logical_of("ARRAY<STRUCT<id BIGINT, DOUBLE PRECISION>>").to_string(),
            "array<struct<id int64, float64>>"
        );
        assert_eq!(
            logical_of("my_schema.money"),
            Logical::Other("MY_SCHEMA.MONEY".into())
        );
    }
}

impl WindowCallExpr {
    /// The function being windowed.
    pub fn function(&self) -> Option<Operand> {
        operands(&self.0).next()
    }
    /// The inline window definition, absent when the window is named (`OVER w`).
    pub fn spec(&self) -> Option<WindowSpec> {
        child(&self.0)
    }
}

impl WindowSpec {
    pub fn order_by(&self) -> Option<OrderByClause> {
        child(&self.0)
    }
    pub fn frame(&self) -> Option<WindowFrame> {
        child(&self.0)
    }
}

impl WindowClause {
    pub fn windows(&self) -> impl Iterator<Item = NamedWindow> + use<> {
        children(&self.0)
    }
}

impl NamedWindow {
    pub fn name(&self) -> Option<Name> {
        child(&self.0)
    }
    pub fn spec(&self) -> Option<WindowSpec> {
        child(&self.0)
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;
    use chronicle_parser::{ansi, parse};

    #[test]
    fn windows_are_walked_by_type() {
        let parse = parse("SELECT sum(a) OVER (PARTITION BY b ORDER BY c ROWS UNBOUNDED PRECEDING) FROM t WINDOW w AS (ORDER BY a)", &ansi::syntax())
        .into_result()
        .unwrap();
        let root = Root::cast(parse.syntax()).unwrap();
        let Some(Statement::Query(query)) = root.statements().next() else {
            panic!()
        };
        let Some(QueryBody::Select(select)) = query.body() else {
            panic!()
        };
        let item = select.select_list().unwrap().items().next().unwrap();
        let Some(Operand::Expr(Expr::WindowCall(call))) = item.expr() else {
            panic!("expected a window call");
        };
        assert!(matches!(
            call.function(),
            Some(Operand::Expr(Expr::Call(_)))
        ));
        let spec = call.spec().unwrap();
        assert!(spec.order_by().is_some() && spec.frame().is_some());
        let named = select.window_clause().unwrap().windows().next().unwrap();
        assert_eq!(named.name().and_then(|n| n.text()), Some("w".to_owned()));
    }
}

impl CreateStatement {
    pub fn columns(&self) -> impl Iterator<Item = ColumnDef> + use<> {
        children(&self.0)
    }
    pub fn constraints(&self) -> impl Iterator<Item = Constraint> + use<> {
        children(&self.0)
    }
}

impl ColumnDef {
    pub fn name(&self) -> Option<Name> {
        child(&self.0)
    }
    pub fn data_type(&self) -> Option<DataType> {
        child(&self.0)
    }
    pub fn constraints(&self) -> impl Iterator<Item = Constraint> + use<> {
        children(&self.0)
    }
}

impl InsertStatement {
    /// The table written to.
    pub fn table(&self) -> Option<Path> {
        child(&self.0)
    }
    pub fn values(&self) -> Option<ValuesClause> {
        child(&self.0)
    }
    /// The query that supplies the rows, for `INSERT ... SELECT`.
    pub fn query(&self) -> Option<Query> {
        child(&self.0)
    }
    pub fn returning(&self) -> Option<ReturningClause> {
        child(&self.0)
    }
}

impl UpdateStatement {
    pub fn table(&self) -> Option<Path> {
        child(&self.0)
    }
    pub fn set_clause(&self) -> Option<SetClause> {
        child(&self.0)
    }
    pub fn where_clause(&self) -> Option<WhereClause> {
        child(&self.0)
    }
}

impl DeleteStatement {
    pub fn table(&self) -> Option<Path> {
        child(&self.0)
    }
    pub fn where_clause(&self) -> Option<WhereClause> {
        child(&self.0)
    }
}

impl MergeStatement {
    /// The target and the source, in the order written.
    pub fn tables(&self) -> impl Iterator<Item = TableReference> + use<> {
        children(&self.0)
    }
}

impl SetClause {
    pub fn assignments(&self) -> impl Iterator<Item = Assignment> + use<> {
        children(&self.0)
    }
}

impl Assignment {
    /// The column assigned to.
    pub fn target(&self) -> Option<Path> {
        child(&self.0)
    }
    pub fn value(&self) -> Option<Operand> {
        operands(&self.0).next()
    }
}

impl AlterStatement {
    pub fn table(&self) -> Option<Path> {
        child(&self.0)
    }
}

impl DropStatement {
    /// The things dropped.
    pub fn targets(&self) -> impl Iterator<Item = Path> + use<> {
        children(&self.0)
    }
}

#[cfg(test)]
mod dml_tests {
    use super::*;
    use chronicle_parser::{ansi, parse};
    use chronicle_types::{DataType as Logical, IntWidth};

    fn statements(sql: &str) -> Vec<Statement> {
        let parse = parse(sql, &ansi::syntax()).into_result().unwrap();
        Root::cast(parse.syntax()).unwrap().statements().collect()
    }

    #[test]
    fn create_kind_tells_tables_from_views() {
        let kinds: Vec<_> = statements(
            "CREATE TABLE t (a int); CREATE TEMP TABLE IF NOT EXISTS t (a int); \
             CREATE VIEW v AS SELECT 1; CREATE OR REPLACE TEMP VIEW v AS SELECT 1",
        )
        .iter()
        .map(|s| match s {
            Statement::Create(c) => c.kind(),
            _ => None,
        })
        .collect();
        use CreateKind::{Table, View};
        assert_eq!(kinds, [Some(Table), Some(Table), Some(View), Some(View)]);
    }

    #[test]
    fn dml_and_ddl_are_typed() {
        let all = statements(
            "CREATE TABLE s.t (id BIGINT NOT NULL, n TEXT); INSERT INTO t (a) VALUES (1); \
             UPDATE t SET a = b + 1 WHERE a = 2; DELETE FROM t; DROP TABLE t",
        );
        let Statement::Create(create) = &all[0] else {
            panic!()
        };
        let columns: Vec<_> = create.columns().collect();
        assert_eq!(columns.len(), 2);
        assert_eq!(
            columns[0]
                .data_type()
                .unwrap()
                .logical(ansi::syntax().type_spellings()),
            Logical::Int(IntWidth::W64)
        );
        assert_eq!(columns[0].constraints().count(), 1);
        let Statement::Insert(insert) = &all[1] else {
            panic!()
        };
        assert!(insert.table().is_some() && insert.values().is_some());
        let Statement::Update(update) = &all[2] else {
            panic!()
        };
        let assignment = update.set_clause().unwrap().assignments().next().unwrap();
        assert!(assignment.target().is_some());
        assert!(matches!(
            assignment.value(),
            Some(Operand::Expr(Expr::Binary(_)))
        ));
        assert!(update.where_clause().is_some());
        assert!(matches!(all[3], Statement::Delete(_)));
        let Statement::Drop(drop) = &all[4] else {
            panic!()
        };
        assert_eq!(drop.targets().count(), 1);
    }
}

#[cfg(test)]
mod array_suffix_tests {
    use super::*;
    use chronicle_parser::{ansi, parse};
    use chronicle_types::{DataType as Logical, IntWidth};

    #[test]
    fn a_bracket_suffix_is_an_array_of_the_type_before_it() {
        let dialect = ansi::syntax();
        let tree = parse("SELECT CAST(a AS bigint[][])", &dialect)
            .into_result()
            .unwrap()
            .syntax();
        let ty = tree.descendants().find_map(DataType::cast).unwrap();
        let once = Logical::array_of(Logical::Int(IntWidth::W64));
        assert_eq!(
            ty.logical(dialect.type_spellings()),
            Logical::array_of(once)
        );
    }
}
