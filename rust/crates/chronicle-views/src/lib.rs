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
pub use data_type::{DataTypeError, DataTypeErrorKind};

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
    /// `OFFSET n ROWS`, `FETCH FIRST n ROWS ONLY`, or both.
    FetchClause = FetchClause
);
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
node!(
    /// `NULL`, where it stands as a value.
    NullLiteral = NullLiteral
);
node!(
    /// `TRUE`, where it stands as a value.
    TrueLiteral = TrueLiteral
);
node!(
    /// `FALSE`, where it stands as a value.
    FalseLiteral = FalseLiteral
);
node!(
    /// A function called without brackets, by a word that does nothing else: `CURRENT_DATE`.
    BareCallExpr = BareCallExpr
);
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
    /// A node that stands as an expression. A number, a string or a parameter is a token, not a
    /// node; see [`Operand`].
    Expr {
        Binary(BinaryExpr),
        Prefix(PrefixExpr),
        Postfix(PostfixExpr),
        Ternary(TernaryExpr),
        Paren(ParenExpr),
        Subquery(SubqueryExpr),
        Column(ColumnRef),
        Call(CallExpr),
        Null(NullLiteral),
        True(TrueLiteral),
        False(FalseLiteral),
        BareCall(BareCallExpr),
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
    pub fn operators(&self) -> impl Iterator<Item = WrittenOperator> + use<> {
        written_operators(&self.0, |element| QueryBody::can_cast(element.kind()))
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
    pub fn fetch_clause(&self) -> Option<FetchClause> {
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
    pub fn operators(&self) -> impl Iterator<Item = WrittenOperator> + use<> {
        expression_operators(&self.0)
    }
}

/// One operator of an expression or a set operation: its tokens, in order, one or more.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WrittenOperator(Vec<SyntaxToken>);

impl WrittenOperator {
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

fn is_trivia(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
    )
}

/// The operators in `node`: each run of tokens between two of its parts or after the last, trivia
/// left out. A part
/// is a child node or an operand token (`is_operand`), so a part that is not an operand, such as
/// the data type of `x::int`, still ends an operator's run.
fn written_operators(
    node: &SyntaxNode,
    is_operand: impl Fn(&SyntaxElement) -> bool,
) -> std::vec::IntoIter<WrittenOperator> {
    let mut runs = Vec::new();
    let mut run = Vec::new();
    for element in node.children_with_tokens() {
        let is_part = element.as_node().is_some() || is_operand(&element);
        if is_part {
            if !run.is_empty() {
                runs.push(WrittenOperator(std::mem::take(&mut run)));
            }
        } else if let SyntaxElement::Token(token) = element
            && !is_trivia(token.kind())
        {
            run.push(token);
        }
    }
    if !run.is_empty() {
        runs.push(WrittenOperator(run));
    }
    runs.into_iter()
}

/// The operators in an expression's `node`.
fn expression_operators(node: &SyntaxNode) -> std::vec::IntoIter<WrittenOperator> {
    written_operators(node, |element| Operand::cast(element.clone()).is_some())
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
    /// The operator after the operand, such as `IS NOT NULL`.
    pub fn operator(&self) -> Option<WrittenOperator> {
        expression_operators(&self.0).next()
    }
}

impl TernaryExpr {
    /// The three operands, in order.
    pub fn operands(&self) -> impl Iterator<Item = Operand> + use<> {
        operands(&self.0)
    }
    /// The two operators between them, in order, such as `NOT BETWEEN` and `AND`.
    pub fn operators(&self) -> impl Iterator<Item = WrittenOperator> + use<> {
        expression_operators(&self.0)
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
