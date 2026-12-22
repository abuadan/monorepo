//! The vocabulary a dialect uses to describe syntax: roles, rules, clause slots, table sources and
//! token forms. Everything here is plain data with owned strings, so a dialect can be built from
//! names computed at run time and the model has no lifetimes to thread. Nothing here parses.
//!
//! A [`Rule`] says what a construct looks like; the parser's engine interprets it. A construct is
//! tagged with a [`NodeRef`]: a [`Role`] (a kind the core owns and understands, so tools treat it
//! the same in every dialect) or a private name (an opaque kind the dialect owns).

use crate::hook::HookClause;
use crate::names::{ClauseKey, Name, NodeName};
use crate::operator_form::{Symbol, Word};
use chronicle_language::Keyword;
use chronicle_language::name;
use std::collections::BTreeSet;

/// Declares a fieldless enum whose variants each have a dialect-file name, and derives from one
/// list the enum, `name`, `ALL` and `from_name`, so they cannot disagree and a new variant is
/// listed once.
macro_rules! catalog {
    (
        $(#[$meta:meta])*
        $vis:vis enum $ty:ident {
            $($(#[$vmeta:meta])* $variant:ident => $name:literal,)*
        }
    ) => {
        $(#[$meta])*
        $vis enum $ty {
            $($(#[$vmeta])* $variant,)*
        }

        impl $ty {
            /// The name as written in a dialect file.
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }

            /// Every variant, in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];

            /// The variant with this name.
            pub fn from_name(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|item| item.name() == name)
            }
        }
    };
}

catalog! {
/// A kind of construct that the core understands. A dialect supplies the words; the core owns the
/// node kind, so one lint or rewrite covers the construct in every dialect.
///
/// The catalog is deliberately small. Adding a role is a decision about meaning, not a convenience.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// A filter evaluated after window functions: `QUALIFY` in Snowflake, BigQuery and Databricks.
    /// Valid as a select clause.
    WindowFilter => "window_filter",
    /// A table-like source in `FROM` other than a name or subquery. Valid as a table source.
    TableSource => "table_source",
    /// `WHERE`: filters rows. Valid as a select clause.
    Where => "where",
    /// `GROUP BY`: groups rows. Valid as a select clause.
    GroupBy => "group_by",
    /// `HAVING`: filters groups. Valid as a select clause.
    Having => "having",
    /// `ORDER BY`: sorts the result. Valid as a select clause.
    OrderBy => "order_by",
    /// `LIMIT`: bounds the result. Valid as a select clause.
    Limit => "limit",
    /// One sort key with its direction, inside an order-by rule. Valid inside a rule.
    SortItem => "sort_item",
    /// `CAST(x AS type)`. Valid as an expression form.
    Cast => "cast",
    /// `CASE ... END`. Valid as an expression form.
    Case => "case",
    /// `EXTRACT(field FROM x)`. Valid as an expression form.
    Extract => "extract",
    /// One `WHEN ... THEN ...` branch of a `CASE`. Valid inside a rule.
    WhenBranch => "when_branch",
    /// A join in `FROM`. Valid as a join form.
    Join => "join",
    /// The `ON` condition of a join. Valid inside a rule.
    JoinOn => "join_on",
    /// The `USING (...)` column list of a join. Valid inside a rule.
    JoinUsing => "join_using",
    /// `CREATE TABLE/VIEW ... AS query`. Valid as a statement.
    Create => "create",
    /// A keyword-argument call such as `TRIM(BOTH x FROM y)`. Valid as an expression form.
    SpecialCall => "special_call",
    /// `ANY (...)`, `ALL (...)`, `SOME (...)`. Valid as an expression form.
    Quantified => "quantified",
    /// `INTERVAL '1' DAY`. Valid as an expression form.
    Interval => "interval",
    /// A typed literal such as `DATE '2024-01-01'`. Valid as an expression form.
    TypedLiteral => "typed_literal",
    /// `ARRAY[1, 2]`. Valid as an expression form.
    ArrayLiteral => "array_literal",
    /// `STRUCT(1 AS a, 2)`. Valid as an expression form.
    StructLiteral => "struct_literal",
    /// `*` with what a dialect writes after it, `* EXCEPT (a)` (D42). Valid as an expression form.
    /// It holds the `*`, then a [`Role::WildcardExcept`], a [`Role::WildcardReplace`] or both.
    Wildcard => "wildcard",
    /// The columns a wildcard leaves out: names, with the dialect's words and punctuation. Valid
    /// inside a rule.
    WildcardExcept => "wildcard_except",
    /// The columns a wildcard replaces: for each, an expression and then the column's name, with
    /// the dialect's words and punctuation. Valid inside a rule.
    WildcardReplace => "wildcard_replace",
    /// A function call with a window: `f(x) OVER (...)`. Valid as an operator node.
    WindowCall => "window_call",
    /// The parenthesised definition of a window. Valid inside a rule.
    WindowSpec => "window_spec",
    /// A window frame, `ROWS BETWEEN ... AND ...`. Valid inside a rule.
    WindowFrame => "window_frame",
    /// `WINDOW name AS (...)`: named windows. Valid as a select clause.
    Window => "window",
    /// One `name AS (...)` of a `WINDOW` clause. Valid inside a rule.
    NamedWindow => "named_window",
    /// `INSERT INTO ...`. Valid as a statement.
    Insert => "insert",
    /// `UPDATE ... SET ...`. Valid as a statement.
    Update => "update",
    /// `DELETE FROM ...`. Valid as a statement.
    Delete => "delete",
    /// `MERGE INTO ... USING ... ON ...`. Valid as a statement.
    Merge => "merge",
    /// A `VALUES` list. Valid inside a rule.
    Values => "values",
    /// One parenthesised row of a `VALUES` list. Valid inside a rule.
    ValuesRow => "values_row",
    /// `SET column = expr, ...`. Valid inside a rule.
    SetClause => "set_clause",
    /// One `column = expr`. Valid inside a rule.
    Assignment => "assignment",
    /// `RETURNING expr, ...`. Valid inside a rule.
    Returning => "returning",
    /// One `WHEN [NOT] MATCHED ... THEN ...` of a `MERGE`. Valid inside a rule.
    MergeWhen => "merge_when",
    /// One column of a `CREATE TABLE` or `ALTER TABLE ADD`: name, type, constraints. Valid inside a rule.
    ColumnDef => "column_def",
    /// A column or table constraint. Valid inside a rule.
    Constraint => "constraint",
    /// `ALTER TABLE ...`. Valid as a statement.
    Alter => "alter",
    /// One change of an `ALTER TABLE`. Valid inside a rule.
    AlterAction => "alter_action",
    /// `DROP TABLE ...`. Valid as a statement.
    Drop => "drop",
}
}

impl Role {
    pub(crate) fn fits(self, place: Place) -> bool {
        match self {
            Self::WindowFilter
            | Self::Window
            | Self::Where
            | Self::GroupBy
            | Self::Having
            | Self::OrderBy
            | Self::Limit => place == Place::SelectClause,
            Self::TableSource => place == Place::TableSource,
            Self::SortItem | Self::WhenBranch | Self::JoinOn | Self::JoinUsing => {
                place == Place::InsideRule
            }
            Self::Join => place == Place::Join,
            Self::Create
            | Self::Insert
            | Self::Update
            | Self::Delete
            | Self::Merge
            | Self::Alter
            | Self::Drop => place == Place::Statement,
            Self::Cast
            | Self::Case
            | Self::Extract
            | Self::SpecialCall
            | Self::Quantified
            | Self::Interval
            | Self::TypedLiteral
            | Self::ArrayLiteral
            | Self::StructLiteral
            | Self::Wildcard => place == Place::Expression,
            Self::WindowCall => place == Place::Operator,
            Self::WildcardExcept
            | Self::WildcardReplace
            | Self::WindowSpec
            | Self::WindowFrame
            | Self::NamedWindow
            | Self::Values
            | Self::ValuesRow
            | Self::SetClause
            | Self::Assignment
            | Self::Returning
            | Self::MergeWhen
            | Self::ColumnDef
            | Self::Constraint
            | Self::AlterAction => place == Place::InsideRule,
        }
    }
}

/// Where a construct sits, used to check that a role is used where it makes sense.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    SelectClause,
    TableSource,
    /// A node nested in a construct's rule.
    InsideRule,
    /// The node an operator builds.
    Operator,
    /// An expression form.
    Expression,
    /// A join form.
    Join,
    /// A statement form.
    Statement,
}

/// The node kind a construct produces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeRef {
    /// A kind the core owns, chosen by role.
    Role(Role),
    /// An opaque kind this dialect names. It is allocated a number when the dialect is built;
    /// tools that do not know the dialect treat it as a leaf.
    Private(NodeName),
}

catalog! {
/// A part of the core grammar that a rule can hand over to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Primitive {
    Expr => "expr",
    Literal => "literal",
    Query => "query",
    TableReference => "table_reference",
    DataType => "data_type",
}
}

/// The role a name plays, so messages and lints can say more than "a name".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamePosition {
    Column,
    Table,
    Alias,
    CteName,
    Function,
    Schema,
    DataType,
}

impl std::fmt::Display for NamePosition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Column => "a column name",
            Self::Table => "a table name",
            Self::Alias => "an alias",
            Self::CteName => "a common table expression name",
            Self::Function => "a function name",
            Self::Schema => "a schema name",
            Self::DataType => "a data type",
        })
    }
}

/// One name, or names joined by dots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NameShape {
    Single,
    Path,
}

/// Whether a name refers to something that exists (a `NameRef`) or defines something new (a
/// `Name`, such as a table a `CREATE` makes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NameRole {
    Use,
    Define,
}

/// A name in a rule: its shape, its role, and what it names, which decides the node the parser
/// builds and the words in an error message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NameSpec {
    pub shape: NameShape,
    pub role: NameRole,
    pub position: NamePosition,
}

impl NameSpec {
    pub const fn new(shape: NameShape, role: NameRole, position: NamePosition) -> Self {
        Self {
            shape,
            role,
            position,
        }
    }
}

/// What a construct looks like. A plain tree; the parser's engine interprets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule {
    Seq(Vec<Rule>),
    Opt(Box<Rule>),
    OneOf(Vec<Rule>),
    /// One or more `item`s separated by `sep`.
    List {
        item: Box<Rule>,
        sep: Symbol,
    },
    /// A keyword, which the dialect must declare (reserved or not).
    Word(Word),
    /// Punctuation, spelled as in SQL.
    Symbol(Symbol),
    /// A token form the dialect declared, by name.
    Token(Name),
    /// Hand over to the core grammar.
    Core(Primitive),
    /// A name or dotted name, as a use or as a definition.
    Name(NameSpec),
    /// A Rust extension the host provides, by name.
    Extension(Name),
    /// Wrap what `rule` parses in a node of this kind, so the tree groups it.
    Node(NodeRef, Box<Rule>),
    /// Zero or more of `rule`, while the next tokens begin it. The rule must begin with a
    /// terminal, so every repetition consumes input.
    Many(Box<Rule>),
}

impl Rule {
    /// Every distinct way this rule can begin, as up to [`LOOKAHEAD`] terminals each. A way that
    /// begins with a non-terminal (a core primitive or an extension) is the empty key.
    pub fn dispatch_keys(&self) -> std::collections::BTreeSet<Vec<Terminal>> {
        dispatch_keys_of(self)
    }

    /// The rules directly inside this one, in order.
    pub fn children(&self) -> &[Rule] {
        match self {
            Self::Seq(rules) | Self::OneOf(rules) => rules,
            Self::Opt(inner) | Self::Many(inner) | Self::Node(_, inner) => {
                std::slice::from_ref(inner)
            }
            Self::List { item, .. } => std::slice::from_ref(item),
            Self::Word(_)
            | Self::Symbol(_)
            | Self::Token(_)
            | Self::Core(_)
            | Self::Name(_)
            | Self::Extension(_) => &[],
        }
    }

    /// Calls `visit` on this rule and then on every rule inside it, parents before children,
    /// stopping at the first error. This is the one traversal; checks over a whole rule use it
    /// instead of recursing by hand.
    pub fn try_walk<E>(&self, visit: &mut impl FnMut(&Rule) -> Result<(), E>) -> Result<(), E> {
        visit(self)?;
        self.children()
            .iter()
            .try_for_each(|child| child.try_walk(visit))
    }
}

/// Combinators, so Rust dialects read like the notation a dialect file will use.
pub fn seq<I: IntoIterator<Item = Rule>>(rules: I) -> Rule {
    Rule::Seq(rules.into_iter().collect())
}
pub fn opt(rule: Rule) -> Rule {
    Rule::Opt(Box::new(rule))
}
pub fn one_of<I: IntoIterator<Item = Rule>>(rules: I) -> Rule {
    Rule::OneOf(rules.into_iter().collect())
}
pub fn list(item: Rule, sep: Symbol) -> Rule {
    Rule::List {
        item: Box::new(item),
        sep,
    }
}
pub fn word(word: impl Into<Word>) -> Rule {
    Rule::Word(word.into())
}
pub fn symbol(symbol: impl Into<Symbol>) -> Rule {
    Rule::Symbol(symbol.into())
}
pub fn token(name: Name) -> Rule {
    Rule::Token(name)
}
pub fn many(rule: Rule) -> Rule {
    Rule::Many(Box::new(rule))
}
pub fn node(node: NodeRef, rule: Rule) -> Rule {
    Rule::Node(node, Box::new(rule))
}
pub fn extension(name: Name) -> Rule {
    Rule::Extension(name)
}
pub fn expr() -> Rule {
    Rule::Core(Primitive::Expr)
}
/// A name rule with every part stated.
pub fn name_of(shape: NameShape, role: NameRole, position: NamePosition) -> Rule {
    Rule::Name(NameSpec::new(shape, role, position))
}
/// A reference to a column.
pub fn name() -> Rule {
    name_of(NameShape::Single, NameRole::Use, NamePosition::Column)
}
/// A reference to a table, possibly qualified.
pub fn qualified_name() -> Rule {
    name_of(NameShape::Path, NameRole::Use, NamePosition::Table)
}
pub fn literal() -> Rule {
    Rule::Core(Primitive::Literal)
}
pub fn query() -> Rule {
    Rule::Core(Primitive::Query)
}
pub fn table_reference() -> Rule {
    Rule::Core(Primitive::TableReference)
}
/// A column the statement defines.
pub fn defined_name() -> Rule {
    name_of(NameShape::Single, NameRole::Define, NamePosition::Column)
}
/// A table the statement defines, possibly qualified.
pub fn defined_path() -> Rule {
    name_of(NameShape::Path, NameRole::Define, NamePosition::Table)
}
pub fn data_type() -> Rule {
    Rule::Core(Primitive::DataType)
}

/// Where a select clause goes, relative to a clause that already exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anchor {
    After(ClauseKey),
    Before(ClauseKey),
}

/// An extra clause of a SELECT, placed in the ordered list of clause slots.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClauseSpec {
    /// Unique among clauses; used in errors and as an anchor for later dialects.
    pub name: Name,
    pub anchor: Anchor,
    pub node: NodeRef,
    pub rule: Rule,
}

impl ClauseSpec {
    pub fn new(name: Name, anchor: Anchor, node: NodeRef, rule: Rule) -> Self {
        Self {
            name,
            anchor,
            node,
            rule,
        }
    }
}

/// An extra form of expression, chosen by the words it begins with: `CAST(x AS t)`, `CASE ... END`.
/// A dialect declares these like clauses; the parser holds none of their words.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FormSpec {
    pub name: Name,
    pub node: NodeRef,
    pub rule: Rule,
}

impl FormSpec {
    pub fn new(name: Name, node: NodeRef, rule: Rule) -> Self {
        Self { name, node, rule }
    }
}

/// An expression form in a built dialect, with the ways it can begin precomputed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FormSlot {
    pub spec: FormSpec,
    pub dispatch: Vec<Vec<Terminal>>,
}

/// The expression forms of ANSI SQL that the engine interprets.
pub(crate) fn core_forms() -> Vec<FormSpec> {
    let role = |role| NodeRef::Role(role);
    let when = || {
        node(
            role(Role::WhenBranch),
            seq([word(Keyword::When), expr(), word(Keyword::Then), expr()]),
        )
    };
    vec![
        FormSpec::new(
            name!("cast"),
            role(Role::Cast),
            seq([
                word(Keyword::Cast),
                symbol(Symbol::LParen),
                expr(),
                word(Keyword::As),
                data_type(),
                symbol(Symbol::RParen),
            ]),
        ),
        FormSpec::new(
            name!("case"),
            role(Role::Case),
            seq([
                word(Keyword::Case),
                opt(expr()),
                when(),
                many(when()),
                opt(seq([word(Keyword::Else), expr()])),
                word(Keyword::End),
            ]),
        ),
        FormSpec::new(
            name!("extract"),
            role(Role::Extract),
            seq([
                word(Keyword::Extract),
                symbol(Symbol::LParen),
                name(),
                word(Keyword::From),
                expr(),
                symbol(Symbol::RParen),
            ]),
        ),
        FormSpec::new(
            name!("trim"),
            role(Role::SpecialCall),
            seq([
                word(Keyword::Trim),
                symbol(Symbol::LParen),
                opt(one_of([
                    word(Keyword::Leading),
                    word(Keyword::Trailing),
                    word(Keyword::Both),
                ])),
                opt(expr()),
                opt(seq([word(Keyword::From), expr()])),
                symbol(Symbol::RParen),
            ]),
        ),
        FormSpec::new(
            name!("substring"),
            role(Role::SpecialCall),
            seq([
                word(Keyword::Substring),
                symbol(Symbol::LParen),
                expr(),
                one_of([
                    seq([
                        word(Keyword::From),
                        expr(),
                        opt(seq([word(Keyword::For), expr()])),
                    ]),
                    many(seq([symbol(Symbol::Comma), expr()])),
                ]),
                symbol(Symbol::RParen),
            ]),
        ),
        FormSpec::new(
            name!("position"),
            role(Role::SpecialCall),
            seq([
                word(Keyword::Position),
                symbol(Symbol::LParen),
                expr(),
                many(seq([symbol(Symbol::Comma), expr()])),
                symbol(Symbol::RParen),
            ]),
        ),
        FormSpec::new(
            name!("overlay"),
            role(Role::SpecialCall),
            seq([
                word(Keyword::Overlay),
                symbol(Symbol::LParen),
                expr(),
                word(Word::other("PLACING")),
                expr(),
                word(Keyword::From),
                expr(),
                opt(seq([word(Keyword::For), expr()])),
                symbol(Symbol::RParen),
            ]),
        ),
        FormSpec::new(
            name!("quantified"),
            role(Role::Quantified),
            seq([
                one_of([word(Keyword::Any), word(Keyword::All), word(Keyword::Some)]),
                symbol(Symbol::LParen),
                one_of([query(), expr()]),
                symbol(Symbol::RParen),
            ]),
        ),
        FormSpec::new(
            name!("interval"),
            role(Role::Interval),
            seq([
                word(Word::other("INTERVAL")),
                literal(),
                opt(seq([
                    interval_unit(),
                    opt(seq([word(Word::other("TO")), interval_unit()])),
                ])),
            ]),
        ),
        FormSpec::new(
            name!("typed_literal"),
            role(Role::TypedLiteral),
            seq([
                one_of([
                    word(Word::other("DATE")),
                    word(Word::other("TIME")),
                    word(Word::other("TIMESTAMP")),
                    word(Word::other("DATETIME")),
                ]),
                literal(),
            ]),
        ),
        FormSpec::new(
            name!("array_literal"),
            role(Role::ArrayLiteral),
            seq([
                word(Word::other("ARRAY")),
                symbol(Symbol::LBracket),
                opt(list(expr(), Symbol::Comma)),
                symbol(Symbol::RBracket),
            ]),
        ),
        FormSpec::new(
            name!("struct_literal"),
            role(Role::StructLiteral),
            seq([
                word(Word::other("STRUCT")),
                symbol(Symbol::LParen),
                opt(list(
                    seq([expr(), opt(seq([word(Keyword::As), name()]))]),
                    Symbol::Comma,
                )),
                symbol(Symbol::RParen),
            ]),
        ),
    ]
}

/// One unit of an interval: `YEAR`, `DAY`, and so on.
fn interval_unit() -> Rule {
    one_of(
        [
            "YEAR", "QUARTER", "MONTH", "WEEK", "DAY", "HOUR", "MINUTE", "SECOND",
        ]
        .map(|unit| word(Word::other(unit))),
    )
}

/// The statements of ANSI SQL besides a query: `CREATE`, `DROP`, `ALTER TABLE`, `INSERT`,
/// `UPDATE`, `DELETE` and `MERGE`. A query statement is core grammar.
pub(crate) fn core_statements() -> Vec<FormSpec> {
    let role = |role| NodeRef::Role(role);
    let exists = || opt(seq([word(Word::other("IF")), word(Keyword::Exists)]));
    let column_names = || {
        seq([
            symbol(Symbol::LParen),
            list(name(), Symbol::Comma),
            symbol(Symbol::RParen),
        ])
    };
    let column_path = || name_of(NameShape::Path, NameRole::Use, NamePosition::Column);
    let where_clause = || opt(node(role(Role::Where), seq([word(Keyword::Where), expr()])));
    let returning = || {
        opt(node(
            role(Role::Returning),
            seq([word(Word::other("RETURNING")), list(expr(), Symbol::Comma)]),
        ))
    };
    let default_or_expr = || one_of([word(Keyword::Default), expr()]);
    let alias = || opt(seq([opt(word(Keyword::As)), defined_name()]));
    let tables = || list(table_reference(), Symbol::Comma);
    let assignments = || {
        node(
            role(Role::SetClause),
            seq([
                word(Keyword::Set),
                list(
                    node(
                        role(Role::Assignment),
                        seq([column_path(), symbol(Symbol::Eq), default_or_expr()]),
                    ),
                    Symbol::Comma,
                ),
            ]),
        )
    };
    let values = || {
        node(
            role(Role::Values),
            seq([
                word(Keyword::Values),
                list(
                    node(
                        role(Role::ValuesRow),
                        seq([
                            symbol(Symbol::LParen),
                            list(default_or_expr(), Symbol::Comma),
                            symbol(Symbol::RParen),
                        ]),
                    ),
                    Symbol::Comma,
                ),
            ]),
        )
    };
    let references = || {
        seq([
            word(Keyword::References),
            qualified_name(),
            opt(column_names()),
        ])
    };
    let check = || {
        seq([
            word(Keyword::Check),
            symbol(Symbol::LParen),
            expr(),
            symbol(Symbol::RParen),
        ])
    };
    let column_constraint = || {
        node(
            role(Role::Constraint),
            one_of([
                seq([word(Keyword::Not), word(Keyword::Null)]),
                word(Keyword::Null),
                seq([word(Keyword::Primary), word(Word::other("KEY"))]),
                word(Keyword::Unique),
                seq([word(Keyword::Default), expr()]),
                references(),
                check(),
            ]),
        )
    };
    let table_constraint = || {
        node(
            role(Role::Constraint),
            seq([
                opt(seq([word(Keyword::Constraint), defined_name()])),
                one_of([
                    seq([
                        word(Keyword::Primary),
                        word(Word::other("KEY")),
                        column_names(),
                    ]),
                    seq([word(Keyword::Unique), column_names()]),
                    seq([
                        word(Keyword::Foreign),
                        word(Word::other("KEY")),
                        column_names(),
                        references(),
                    ]),
                    check(),
                ]),
            ]),
        )
    };
    let column_def = || {
        node(
            role(Role::ColumnDef),
            seq([defined_name(), opt(data_type()), many(column_constraint())]),
        )
    };
    let table_element = || one_of([table_constraint(), column_def()]);
    let alter_action = || {
        node(
            role(Role::AlterAction),
            one_of([
                seq([
                    word(Word::other("ADD")),
                    opt(word(Keyword::Column)),
                    table_element(),
                ]),
                seq([
                    word(Keyword::Drop),
                    opt(word(Keyword::Column)),
                    exists(),
                    name(),
                    opt(one_of([
                        word(Word::other("CASCADE")),
                        word(Word::other("RESTRICT")),
                    ])),
                ]),
                seq([
                    word(Word::other("RENAME")),
                    one_of([
                        seq([word(Keyword::To), defined_name()]),
                        seq([
                            opt(word(Keyword::Column)),
                            name(),
                            word(Keyword::To),
                            defined_name(),
                        ]),
                    ]),
                ]),
                seq([
                    word(Keyword::Alter),
                    opt(word(Keyword::Column)),
                    name(),
                    opt(seq([word(Keyword::Set), word(Word::other("DATA"))])),
                    word(Word::other("TYPE")),
                    data_type(),
                ]),
            ]),
        )
    };
    let merge_action = || {
        one_of([
            seq([word(Keyword::Update), assignments()]),
            word(Keyword::Delete),
            seq([
                word(Keyword::Insert),
                opt(column_names()),
                one_of([
                    values(),
                    word(Keyword::Row),
                    seq([word(Keyword::Default), word(Keyword::Values)]),
                ]),
            ]),
        ])
    };
    let merge_when = || {
        node(
            role(Role::MergeWhen),
            seq([
                word(Keyword::When),
                opt(word(Keyword::Not)),
                word(Word::other("MATCHED")),
                opt(seq([
                    word(Keyword::By),
                    one_of([word(Word::other("SOURCE")), word(Word::other("TARGET"))]),
                ])),
                opt(seq([word(Keyword::And), expr()])),
                word(Keyword::Then),
                merge_action(),
            ]),
        )
    };
    vec![
        FormSpec::new(
            name!("create"),
            role(Role::Create),
            seq([
                word(Keyword::Create),
                opt(seq([word(Keyword::Or), word(Word::other("REPLACE"))])),
                opt(one_of([
                    word(Word::other("TEMPORARY")),
                    word(Word::other("TEMP")),
                ])),
                one_of([word(Keyword::Table), word(Word::other("VIEW"))]),
                opt(seq([
                    word(Word::other("IF")),
                    word(Keyword::Not),
                    word(Keyword::Exists),
                ])),
                defined_path(),
                one_of([
                    seq([
                        symbol(Symbol::LParen),
                        list(table_element(), Symbol::Comma),
                        symbol(Symbol::RParen),
                        opt(seq([word(Keyword::As), query()])),
                    ]),
                    seq([word(Keyword::As), query()]),
                ]),
            ]),
        ),
        FormSpec::new(
            name!("drop"),
            role(Role::Drop),
            seq([
                word(Keyword::Drop),
                one_of([
                    word(Keyword::Table),
                    word(Word::other("VIEW")),
                    word(Word::other("SCHEMA")),
                    word(Word::other("INDEX")),
                ]),
                exists(),
                list(qualified_name(), Symbol::Comma),
                opt(one_of([
                    word(Word::other("CASCADE")),
                    word(Word::other("RESTRICT")),
                ])),
            ]),
        ),
        FormSpec::new(
            name!("alter"),
            role(Role::Alter),
            seq([
                word(Keyword::Alter),
                word(Keyword::Table),
                exists(),
                qualified_name(),
                list(alter_action(), Symbol::Comma),
            ]),
        ),
        FormSpec::new(
            name!("insert"),
            role(Role::Insert),
            seq([
                word(Keyword::Insert),
                word(Keyword::Into),
                qualified_name(),
                opt(column_names()),
                one_of([
                    values(),
                    seq([word(Keyword::Default), word(Keyword::Values)]),
                    query(),
                ]),
                returning(),
            ]),
        ),
        FormSpec::new(
            name!("update"),
            role(Role::Update),
            seq([
                word(Keyword::Update),
                qualified_name(),
                alias(),
                assignments(),
                opt(seq([word(Keyword::From), tables()])),
                where_clause(),
                returning(),
            ]),
        ),
        FormSpec::new(
            name!("delete"),
            role(Role::Delete),
            seq([
                word(Keyword::Delete),
                word(Keyword::From),
                qualified_name(),
                alias(),
                opt(seq([word(Keyword::Using), tables()])),
                where_clause(),
                returning(),
            ]),
        ),
        FormSpec::new(
            name!("merge"),
            role(Role::Merge),
            seq([
                word(Keyword::Merge),
                opt(word(Keyword::Into)),
                table_reference(),
                word(Keyword::Using),
                table_reference(),
                word(Keyword::On),
                expr(),
                merge_when(),
                many(merge_when()),
            ]),
        ),
    ]
}

/// The joins of ANSI SQL: `[NATURAL] [INNER | LEFT | RIGHT | FULL [OUTER] | CROSS] JOIN table
/// [ON expr | USING (columns)]`.
pub(crate) fn core_joins() -> Vec<FormSpec> {
    let kind = one_of([
        word(Keyword::Inner),
        seq([
            one_of([
                word(Keyword::Left),
                word(Keyword::Right),
                word(Keyword::Full),
            ]),
            opt(word(Keyword::Outer)),
        ]),
        word(Keyword::Cross),
    ]);
    let condition = one_of([
        node(
            NodeRef::Role(Role::JoinOn),
            seq([word(Keyword::On), expr()]),
        ),
        node(
            NodeRef::Role(Role::JoinUsing),
            seq([
                word(Keyword::Using),
                symbol(Symbol::LParen),
                list(name(), Symbol::Comma),
                symbol(Symbol::RParen),
            ]),
        ),
    ]);
    vec![FormSpec::new(
        name!("join"),
        NodeRef::Role(Role::Join),
        seq([
            opt(word(Keyword::Natural)),
            opt(kind),
            word(Keyword::Join),
            table_reference(),
            opt(condition),
        ]),
    )]
}

/// An extra form of a table in `FROM`, such as `@stage`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SourceSpec {
    pub name: Name,
    pub node: NodeRef,
    pub rule: Rule,
}

impl SourceSpec {
    pub fn new(name: Name, node: NodeRef, rule: Rule) -> Self {
        Self { name, node, rule }
    }
}

/// A table source in a built dialect, with the ways it can begin precomputed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SourceSlot {
    pub spec: SourceSpec,
    /// The ways the source can begin (see [`Rule::dispatch_keys`]), computed once when the dialect
    /// is built.
    pub dispatch: Vec<Vec<Terminal>>,
}

/// The grammar's name for a `PrefixedWord` token with a given word prefix (`@stage`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TokenForm {
    /// Lower-case name that rules refer to.
    pub name: Name,
    /// A word prefix the dialect's `LexicalConfig` declares.
    pub prefix: Symbol,
}

impl TokenForm {
    /// The name of the node a rule wraps a token of this form in: the form's name in CamelCase
    /// plus `Name` (`stage` becomes `StageName`).
    #[allow(
        clippy::expect_used,
        reason = "invariant: a snake_case `Name` in CamelCase plus `Name` is a valid node name"
    )]
    pub fn kind_name(&self) -> NodeName {
        let mut name: String = self
            .name
            .as_str()
            .split('_')
            .map(|part| {
                let mut chars = part.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_ascii_uppercase().to_string() + chars.as_str()
                })
            })
            .collect();
        name.push_str("Name");
        NodeName::new(&name).expect("a snake_case name in CamelCase is a node name")
    }
}

/// One slot in an ordered set of clauses.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClauseSlot {
    /// What parses the clause, which also says which clause it is ([`ClauseSlot::key`]).
    pub clause: SlotClause,
    /// The ways the clause can begin (see [`Rule::dispatch_keys`]), computed once when the dialect
    /// is built. A core clause begins with its ANSI words.
    pub dispatch: Vec<Vec<Terminal>>,
}

/// What parses the clause of a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotClause {
    /// `FROM`, which the parser's own code handles.
    From,
    /// A rule the engine interprets: a core clause's, or one a dialect declared.
    Rule(ClauseSpec),
    /// A hook of the dialect.
    Hook(HookClause),
}

catalog! {
/// A clause of an ANSI SELECT after the select list, in the order they appear. The core
/// grammar implements the ones it implements; the names let a dialect place a clause relative to
/// any of them, and the words stop a dialect clause from shadowing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoreClause {
    From => "from",
    Where => "where",
    GroupBy => "group_by",
    Having => "having",
    Window => "window",
    OrderBy => "order_by",
    Limit => "limit",
}
}

impl CoreClause {
    /// The words the clause begins with.
    pub fn words(self) -> Vec<Word> {
        match self {
            Self::From => vec![Keyword::From.into()],
            Self::Where => vec![Keyword::Where.into()],
            Self::GroupBy => vec![Keyword::Group.into(), Keyword::By.into()],
            Self::Having => vec![Keyword::Having.into()],
            Self::Window => vec![Keyword::Window.into()],
            Self::OrderBy => vec![Keyword::Order.into(), Keyword::By.into()],
            Self::Limit => vec![Word::other("LIMIT")],
        }
    }

    /// The grammar of the clause that the engine interprets, with the role of its node. `FROM`
    /// has none: the core grammar handles `FROM` itself.
    pub(crate) fn grammar(self) -> Option<(Role, Rule)> {
        Some(match self {
            Self::From => return None,
            Self::Where => (Role::Where, seq([word(Keyword::Where), expr()])),
            Self::GroupBy => (
                Role::GroupBy,
                seq([
                    word(Keyword::Group),
                    word(Keyword::By),
                    list(expr(), Symbol::Comma),
                ]),
            ),
            Self::Having => (Role::Having, seq([word(Keyword::Having), expr()])),
            Self::Window => (
                Role::Window,
                seq([
                    word(Keyword::Window),
                    list(
                        node(
                            NodeRef::Role(Role::NamedWindow),
                            seq([defined_name(), word(Keyword::As), window_body()]),
                        ),
                        Symbol::Comma,
                    ),
                ]),
            ),
            Self::OrderBy => (Role::OrderBy, order_by_rule()),
            Self::Limit => (
                Role::Limit,
                seq([
                    word(Word::other("LIMIT")),
                    expr(),
                    opt(seq([word(Keyword::Offset), expr()])),
                ]),
            ),
        })
    }
}

/// `ORDER BY key [ASC | DESC] [NULLS FIRST | LAST] {, key ...}`.
fn order_by_rule() -> Rule {
    seq([
        word(Keyword::Order),
        word(Keyword::By),
        list(
            node(
                NodeRef::Role(Role::SortItem),
                seq([
                    expr(),
                    opt(one_of([
                        word(Word::other("ASC")),
                        word(Word::other("DESC")),
                    ])),
                    opt(seq([
                        word(Word::other("NULLS")),
                        one_of([word(Word::other("FIRST")), word(Word::other("LAST"))]),
                    ])),
                ]),
            ),
            Symbol::Comma,
        ),
    ])
}

/// `( [PARTITION BY exprs] [ORDER BY keys] [frame] )`.
fn window_body() -> Rule {
    let bound = || {
        one_of([
            seq([
                word(Word::other("UNBOUNDED")),
                one_of([
                    word(Word::other("PRECEDING")),
                    word(Word::other("FOLLOWING")),
                ]),
            ]),
            seq([word(Keyword::Current), word(Keyword::Row)]),
            seq([
                expr(),
                one_of([
                    word(Word::other("PRECEDING")),
                    word(Word::other("FOLLOWING")),
                ]),
            ]),
        ])
    };
    let frame = node(
        NodeRef::Role(Role::WindowFrame),
        seq([
            one_of([
                word(Keyword::Rows),
                word(Keyword::Range),
                word(Keyword::Groups),
            ]),
            one_of([
                seq([word(Keyword::Between), bound(), word(Keyword::And), bound()]),
                bound(),
            ]),
        ]),
    );
    node(
        NodeRef::Role(Role::WindowSpec),
        seq([
            symbol(Symbol::LParen),
            opt(seq([
                word(Keyword::Partition),
                word(Keyword::By),
                list(expr(), Symbol::Comma),
            ])),
            opt(node(NodeRef::Role(Role::OrderBy), order_by_rule())),
            opt(frame),
            symbol(Symbol::RParen),
        ]),
    )
}

/// What `OVER` takes: a window's name, or its definition in parentheses.
pub(crate) fn window_spec_rule() -> Rule {
    one_of([window_body(), name()])
}

/// One terminal that a rule begins with, used to tell two forms apart by lookahead. Words are
/// upper-cased.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Terminal {
    Word(Word),
    Symbol(Symbol),
    Token(Name),
    /// A literal: a number, a string or a parameter.
    Literal,
}

/// The most terminals the engine looks at to choose between forms.
pub const LOOKAHEAD: usize = 2;

/// Every distinct way a rule can begin, as up to [`LOOKAHEAD`] terminals each. A way that begins
/// with a non-terminal comes back empty, which the caller rejects.
pub(crate) fn dispatch_keys_of(rule: &Rule) -> BTreeSet<Vec<Terminal>> {
    // A prefix is the terminals so far and whether it already ended at a non-terminal.
    type Prefix = (Vec<Terminal>, bool);
    fn go(rule: &Rule, prefixes: Vec<Prefix>) -> Vec<Prefix> {
        let extend = |prefixes: Vec<Prefix>, terminal: Terminal| -> Vec<Prefix> {
            prefixes
                .into_iter()
                .map(|(mut terms, stopped)| {
                    if !stopped && terms.len() < LOOKAHEAD {
                        terms.push(terminal.clone());
                    }
                    (terms, stopped)
                })
                .collect()
        };
        let stop = |prefixes: Vec<Prefix>| -> Vec<Prefix> {
            prefixes
                .into_iter()
                .map(|(terms, _)| (terms, true))
                .collect()
        };
        match rule {
            Rule::Word(w) => extend(prefixes, Terminal::Word(w.clone())),
            Rule::Symbol(s) => extend(prefixes, Terminal::Symbol(s.clone())),
            Rule::Token(t) => extend(prefixes, Terminal::Token(t.clone())),
            Rule::Core(Primitive::Literal) => extend(prefixes, Terminal::Literal),
            Rule::Core(_) | Rule::Name(_) | Rule::Extension(_) => stop(prefixes),
            Rule::Seq(rules) => rules.iter().fold(prefixes, |acc, rule| go(rule, acc)),
            Rule::Opt(inner) | Rule::Many(inner) => {
                let mut all = prefixes.clone();
                all.extend(go(inner, prefixes));
                all
            }
            Rule::OneOf(rules) => rules
                .iter()
                .flat_map(|rule| go(rule, prefixes.clone()))
                .collect(),
            Rule::List { item, .. } | Rule::Node(_, item) => go(item, prefixes),
        }
    }
    go(rule, vec![(Vec::new(), false)])
        .into_iter()
        .map(|(terms, _)| terms)
        .collect()
}

impl ClauseSlot {
    /// Which clause this slot is, for anchors and messages.
    pub fn key(&self) -> ClauseKey {
        match &self.clause {
            SlotClause::From => CoreClause::From.into(),
            SlotClause::Rule(spec) => spec.name.clone().into(),
            SlotClause::Hook(clause) => ClauseKey::Hook(clause.clone()),
        }
    }

    /// The rule that parses the clause, if one does.
    pub fn spec(&self) -> Option<&ClauseSpec> {
        match &self.clause {
            SlotClause::Rule(spec) => Some(spec),
            SlotClause::From | SlotClause::Hook(_) => None,
        }
    }

    /// The core clause this slot is, or `None` for a clause a dialect declared.
    pub fn core(&self) -> Option<CoreClause> {
        match &self.clause {
            SlotClause::From => Some(CoreClause::From),
            SlotClause::Rule(spec) => CoreClause::from_name(spec.name.as_str()),
            SlotClause::Hook(_) => None,
        }
    }
}

/// What a dialect lets stand between statements, beside the end of the input.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Separator {
    /// A symbol that ends a statement wherever it stands: `;`.
    Terminator(Symbol),
    /// A word that ends a batch of statements when it is alone on its line, comments aside: `GO`
    /// in T-SQL. Anywhere else the word is an ordinary one. No construct runs past it, as if the
    /// input ended there.
    BatchLine(Word),
}

impl Separator {
    /// The separator as written in SQL.
    pub fn text(&self) -> &str {
        match self {
            Self::Terminator(symbol) => symbol.text(),
            Self::BatchLine(word) => word.text(),
        }
    }
}

impl std::fmt::Display for Separator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Terminator(symbol) => write!(f, "`{}`", symbol.text()),
            Self::BatchLine(word) => write!(f, "`{}` on its own line", word.text()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(rule: &Rule) -> Vec<Vec<String>> {
        dispatch_keys_of(rule)
            .into_iter()
            .map(|key| {
                key.into_iter()
                    .map(|t| match t {
                        Terminal::Word(w) => w.text().to_owned(),
                        Terminal::Symbol(s) => format!("sym:{}", s.text()),
                        Terminal::Token(t) => format!("tok:{t}"),
                        Terminal::Literal => "literal".to_owned(),
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_rule_is_dispatched_by_at_most_two_leading_terminals() {
        assert_eq!(
            keys(&seq([word(Word::other("qualify")), expr()])),
            [["QUALIFY"]]
        );
        assert_eq!(
            keys(&seq([
                word(Keyword::Group),
                word(Keyword::By),
                word(Keyword::All)
            ])),
            [["GROUP", "BY"]]
        );
        assert_eq!(keys(&token(name!("stage"))), [["tok:stage"]]);
    }

    #[test]
    fn optional_and_alternative_starts_each_produce_a_key() {
        let rule = seq([
            word(Keyword::For),
            one_of([word(Keyword::Update), word(Word::other("share"))]),
        ]);
        assert_eq!(keys(&rule), [vec!["FOR", "SHARE"], vec!["FOR", "UPDATE"]]);
        let rule = seq([
            word(Word::other("sample")),
            opt(word(Word::other("bernoulli"))),
            expr(),
        ]);
        assert_eq!(keys(&rule), [vec!["SAMPLE"], vec!["SAMPLE", "BERNOULLI"]]);
    }

    #[test]
    fn a_rule_that_starts_with_a_non_terminal_has_an_empty_key() {
        assert_eq!(
            keys(&seq([expr(), word(Word::other("x"))])),
            [Vec::<String>::new()]
        );
        assert_eq!(keys(&extension(name!("hook"))), [Vec::<String>::new()]);
    }

    #[test]
    fn walk_visits_parents_before_children_in_order_and_stops_at_the_first_error() {
        let rule = seq([
            word(Word::other("a")),
            opt(list(word(Word::other("b")), Symbol::Comma)),
            one_of([symbol(Symbol::LParen), word(Word::other("c"))]),
        ]);
        let mut seen = Vec::new();
        let result: Result<(), ()> = rule.try_walk(&mut |node| {
            seen.push(match node {
                Rule::Word(w) => w.text().to_owned(),
                Rule::Symbol(s) => s.text().to_owned(),
                Rule::Seq(_) => "seq".into(),
                Rule::Opt(_) => "opt".into(),
                Rule::List { .. } => "list".into(),
                Rule::OneOf(_) => "one_of".into(),
                _ => "other".into(),
            });
            Ok(())
        });
        assert!(result.is_ok());
        assert_eq!(seen, ["seq", "A", "opt", "list", "B", "one_of", "(", "C"]);
        let mut count = 0;
        let stopped = rule.try_walk(&mut |node| {
            count += 1;
            if matches!(node, Rule::Word(w) if w.text() == "B") {
                Err("b")
            } else {
                Ok(())
            }
        });
        assert_eq!(stopped, Err("b"));
        assert_eq!(count, 5, "nothing after the failing node is visited");
        assert!(word(Word::other("x")).children().is_empty());
    }

    #[test]
    fn roles_round_trip_by_name_and_know_where_they_fit() {
        for role in [Role::WindowFilter, Role::TableSource] {
            assert_eq!(Role::from_name(role.name()), Some(role));
        }
        assert!(Role::WindowFilter.fits(Place::SelectClause));
        assert!(!Role::WindowFilter.fits(Place::TableSource));
        assert!(Role::TableSource.fits(Place::TableSource));
        assert_eq!(Role::from_name("nope"), None);
        assert_eq!(Primitive::from_name("literal"), Some(Primitive::Literal));
        assert_eq!(
            qualified_name(),
            name_of(NameShape::Path, NameRole::Use, NamePosition::Table)
        );
    }
}
