//! The vocabulary a dialect uses to describe syntax: roles, rules, clause slots, table sources and
//! token forms. Everything here is plain data with owned strings, so a dialect can be built from
//! names computed at run time and the model has no lifetimes to thread. Nothing here parses.
//!
//! A [`Rule`] says what a construct looks like; the parser's engine interprets it. A construct is
//! tagged with a [`NodeRef`]: a [`Role`] (a kind the core owns and understands, so tools treat it
//! the same in every dialect) or a private name (an opaque kind the dialect owns).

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
            Self::Cast | Self::Case | Self::Extract | Self::SpecialCall | Self::Quantified => {
                place == Place::Expression
            }
            Self::WindowCall => place == Place::Operator,
            Self::WindowSpec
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
    Private(String),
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
        sep: String,
    },
    /// A keyword, which the dialect must declare (reserved or not).
    Word(String),
    /// Punctuation, spelled as in SQL.
    Symbol(String),
    /// A token form the dialect declared, by name.
    Token(String),
    /// Hand over to the core grammar.
    Core(Primitive),
    /// A name or dotted name, as a use or as a definition.
    Name(NameSpec),
    /// A Rust extension the host provides, by name.
    Extension(String),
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
pub fn list(item: Rule, sep: &str) -> Rule {
    Rule::List {
        item: Box::new(item),
        sep: sep.to_owned(),
    }
}
pub fn word(word: &str) -> Rule {
    Rule::Word(word.to_owned())
}
pub fn symbol(symbol: &str) -> Rule {
    Rule::Symbol(symbol.to_owned())
}
pub fn token(name: &str) -> Rule {
    Rule::Token(name.to_owned())
}
pub fn many(rule: Rule) -> Rule {
    Rule::Many(Box::new(rule))
}
pub fn node(node: NodeRef, rule: Rule) -> Rule {
    Rule::Node(node, Box::new(rule))
}
pub fn extension(name: &str) -> Rule {
    Rule::Extension(name.to_owned())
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
    After(String),
    Before(String),
}

/// An extra clause of a SELECT, placed in the ordered list of clause slots.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClauseSpec {
    /// Unique among clauses; used in errors and as an anchor for later dialects.
    pub name: String,
    pub anchor: Anchor,
    pub node: NodeRef,
    pub rule: Rule,
}

impl ClauseSpec {
    pub fn new(name: &str, anchor: Anchor, node: NodeRef, rule: Rule) -> Self {
        Self {
            name: name.to_owned(),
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
    pub name: String,
    pub node: NodeRef,
    pub rule: Rule,
}

impl FormSpec {
    pub fn new(name: &str, node: NodeRef, rule: Rule) -> Self {
        Self {
            name: name.to_owned(),
            node,
            rule,
        }
    }
}

/// An expression form in a built dialect, with the ways it can begin precomputed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FormSlot {
    pub spec: FormSpec,
    pub dispatch: Vec<Vec<Terminal>>,
}

/// The expression forms of standard SQL that the engine interprets.
pub(crate) fn core_forms() -> Vec<FormSpec> {
    let role = |role| NodeRef::Role(role);
    let when = || {
        node(
            role(Role::WhenBranch),
            seq([word("WHEN"), expr(), word("THEN"), expr()]),
        )
    };
    vec![
        FormSpec::new(
            "cast",
            role(Role::Cast),
            seq([
                word("CAST"),
                symbol("("),
                expr(),
                word("AS"),
                data_type(),
                symbol(")"),
            ]),
        ),
        FormSpec::new(
            "case",
            role(Role::Case),
            seq([
                word("CASE"),
                opt(expr()),
                when(),
                many(when()),
                opt(seq([word("ELSE"), expr()])),
                word("END"),
            ]),
        ),
        FormSpec::new(
            "extract",
            role(Role::Extract),
            seq([
                word("EXTRACT"),
                symbol("("),
                name(),
                word("FROM"),
                expr(),
                symbol(")"),
            ]),
        ),
        FormSpec::new(
            "trim",
            role(Role::SpecialCall),
            seq([
                word("TRIM"),
                symbol("("),
                opt(one_of([word("LEADING"), word("TRAILING"), word("BOTH")])),
                opt(expr()),
                opt(seq([word("FROM"), expr()])),
                symbol(")"),
            ]),
        ),
        FormSpec::new(
            "substring",
            role(Role::SpecialCall),
            seq([
                word("SUBSTRING"),
                symbol("("),
                expr(),
                one_of([
                    seq([word("FROM"), expr(), opt(seq([word("FOR"), expr()]))]),
                    many(seq([symbol(","), expr()])),
                ]),
                symbol(")"),
            ]),
        ),
        FormSpec::new(
            "position",
            role(Role::SpecialCall),
            seq([
                word("POSITION"),
                symbol("("),
                expr(),
                many(seq([symbol(","), expr()])),
                symbol(")"),
            ]),
        ),
        FormSpec::new(
            "overlay",
            role(Role::SpecialCall),
            seq([
                word("OVERLAY"),
                symbol("("),
                expr(),
                word("PLACING"),
                expr(),
                word("FROM"),
                expr(),
                opt(seq([word("FOR"), expr()])),
                symbol(")"),
            ]),
        ),
        FormSpec::new(
            "quantified",
            role(Role::Quantified),
            seq([
                one_of([word("ANY"), word("ALL"), word("SOME")]),
                symbol("("),
                one_of([query(), expr()]),
                symbol(")"),
            ]),
        ),
    ]
}

/// The statements of standard SQL besides a query: `CREATE`, `DROP`, `ALTER TABLE`, `INSERT`,
/// `UPDATE`, `DELETE` and `MERGE`. A query statement is core grammar.
pub(crate) fn core_statements() -> Vec<FormSpec> {
    let role = |role| NodeRef::Role(role);
    let exists = || opt(seq([word("IF"), word("EXISTS")]));
    let column_names = || seq([symbol("("), list(name(), ","), symbol(")")]);
    let column_path = || name_of(NameShape::Path, NameRole::Use, NamePosition::Column);
    let where_clause = || opt(node(role(Role::Where), seq([word("WHERE"), expr()])));
    let returning = || {
        opt(node(
            role(Role::Returning),
            seq([word("RETURNING"), list(expr(), ",")]),
        ))
    };
    let default_or_expr = || one_of([word("DEFAULT"), expr()]);
    let alias = || opt(seq([opt(word("AS")), defined_name()]));
    let tables = || list(table_reference(), ",");
    let assignments = || {
        node(
            role(Role::SetClause),
            seq([
                word("SET"),
                list(
                    node(
                        role(Role::Assignment),
                        seq([column_path(), symbol("="), default_or_expr()]),
                    ),
                    ",",
                ),
            ]),
        )
    };
    let values = || {
        node(
            role(Role::Values),
            seq([
                word("VALUES"),
                list(
                    node(
                        role(Role::ValuesRow),
                        seq([symbol("("), list(default_or_expr(), ","), symbol(")")]),
                    ),
                    ",",
                ),
            ]),
        )
    };
    let references = || seq([word("REFERENCES"), qualified_name(), opt(column_names())]);
    let check = || seq([word("CHECK"), symbol("("), expr(), symbol(")")]);
    let column_constraint = || {
        node(
            role(Role::Constraint),
            one_of([
                seq([word("NOT"), word("NULL")]),
                word("NULL"),
                seq([word("PRIMARY"), word("KEY")]),
                word("UNIQUE"),
                seq([word("DEFAULT"), expr()]),
                references(),
                check(),
            ]),
        )
    };
    let table_constraint = || {
        node(
            role(Role::Constraint),
            seq([
                opt(seq([word("CONSTRAINT"), defined_name()])),
                one_of([
                    seq([word("PRIMARY"), word("KEY"), column_names()]),
                    seq([word("UNIQUE"), column_names()]),
                    seq([word("FOREIGN"), word("KEY"), column_names(), references()]),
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
                seq([word("ADD"), opt(word("COLUMN")), table_element()]),
                seq([
                    word("DROP"),
                    opt(word("COLUMN")),
                    exists(),
                    name(),
                    opt(one_of([word("CASCADE"), word("RESTRICT")])),
                ]),
                seq([
                    word("RENAME"),
                    one_of([
                        seq([word("TO"), defined_name()]),
                        seq([opt(word("COLUMN")), name(), word("TO"), defined_name()]),
                    ]),
                ]),
                seq([
                    word("ALTER"),
                    opt(word("COLUMN")),
                    name(),
                    opt(seq([word("SET"), word("DATA")])),
                    word("TYPE"),
                    data_type(),
                ]),
            ]),
        )
    };
    let merge_action = || {
        one_of([
            seq([word("UPDATE"), assignments()]),
            word("DELETE"),
            seq([
                word("INSERT"),
                opt(column_names()),
                one_of([
                    values(),
                    word("ROW"),
                    seq([word("DEFAULT"), word("VALUES")]),
                ]),
            ]),
        ])
    };
    let merge_when = || {
        node(
            role(Role::MergeWhen),
            seq([
                word("WHEN"),
                opt(word("NOT")),
                word("MATCHED"),
                opt(seq([word("BY"), one_of([word("SOURCE"), word("TARGET")])])),
                opt(seq([word("AND"), expr()])),
                word("THEN"),
                merge_action(),
            ]),
        )
    };
    vec![
        FormSpec::new(
            "create",
            role(Role::Create),
            seq([
                word("CREATE"),
                opt(seq([word("OR"), word("REPLACE")])),
                opt(one_of([word("TEMPORARY"), word("TEMP")])),
                one_of([word("TABLE"), word("VIEW")]),
                opt(seq([word("IF"), word("NOT"), word("EXISTS")])),
                defined_path(),
                one_of([
                    seq([
                        symbol("("),
                        list(table_element(), ","),
                        symbol(")"),
                        opt(seq([word("AS"), query()])),
                    ]),
                    seq([word("AS"), query()]),
                ]),
            ]),
        ),
        FormSpec::new(
            "drop",
            role(Role::Drop),
            seq([
                word("DROP"),
                one_of([word("TABLE"), word("VIEW"), word("SCHEMA"), word("INDEX")]),
                exists(),
                list(qualified_name(), ","),
                opt(one_of([word("CASCADE"), word("RESTRICT")])),
            ]),
        ),
        FormSpec::new(
            "alter",
            role(Role::Alter),
            seq([
                word("ALTER"),
                word("TABLE"),
                exists(),
                qualified_name(),
                list(alter_action(), ","),
            ]),
        ),
        FormSpec::new(
            "insert",
            role(Role::Insert),
            seq([
                word("INSERT"),
                word("INTO"),
                qualified_name(),
                opt(column_names()),
                one_of([values(), seq([word("DEFAULT"), word("VALUES")]), query()]),
                returning(),
            ]),
        ),
        FormSpec::new(
            "update",
            role(Role::Update),
            seq([
                word("UPDATE"),
                qualified_name(),
                alias(),
                assignments(),
                opt(seq([word("FROM"), tables()])),
                where_clause(),
                returning(),
            ]),
        ),
        FormSpec::new(
            "delete",
            role(Role::Delete),
            seq([
                word("DELETE"),
                word("FROM"),
                qualified_name(),
                alias(),
                opt(seq([word("USING"), tables()])),
                where_clause(),
                returning(),
            ]),
        ),
        FormSpec::new(
            "merge",
            role(Role::Merge),
            seq([
                word("MERGE"),
                opt(word("INTO")),
                table_reference(),
                word("USING"),
                table_reference(),
                word("ON"),
                expr(),
                merge_when(),
                many(merge_when()),
            ]),
        ),
    ]
}

/// The joins of standard SQL: `[NATURAL] [INNER | LEFT | RIGHT | FULL [OUTER] | CROSS] JOIN table
/// [ON expr | USING (columns)]`.
pub(crate) fn core_joins() -> Vec<FormSpec> {
    let kind = one_of([
        word("INNER"),
        seq([
            one_of([word("LEFT"), word("RIGHT"), word("FULL")]),
            opt(word("OUTER")),
        ]),
        word("CROSS"),
    ]);
    let condition = one_of([
        node(NodeRef::Role(Role::JoinOn), seq([word("ON"), expr()])),
        node(
            NodeRef::Role(Role::JoinUsing),
            seq([word("USING"), symbol("("), list(name(), ","), symbol(")")]),
        ),
    ]);
    vec![FormSpec::new(
        "join",
        NodeRef::Role(Role::Join),
        seq([
            opt(word("NATURAL")),
            opt(kind),
            word("JOIN"),
            table_reference(),
            opt(condition),
        ]),
    )]
}

/// An extra form of a table in `FROM`, such as `@stage`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SourceSpec {
    pub name: String,
    pub node: NodeRef,
    pub rule: Rule,
}

impl SourceSpec {
    pub fn new(name: &str, node: NodeRef, rule: Rule) -> Self {
        Self {
            name: name.to_owned(),
            node,
            rule,
        }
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

/// A glued prefix and word that become one named token (`@stage`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TokenForm {
    /// Lower-case name that rules refer to.
    pub name: String,
    /// One ASCII punctuation character.
    pub prefix: String,
}

impl TokenForm {
    /// The name of the node kind a token of this form has: the form's name in CamelCase plus
    /// `Token` (`stage` becomes `StageToken`).
    pub fn kind_name(&self) -> String {
        let mut name: String = self
            .name
            .split('_')
            .map(|part| {
                let mut chars = part.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_ascii_uppercase().to_string() + chars.as_str()
                })
            })
            .collect();
        name.push_str("Token");
        name
    }
}

/// One slot in a select's ordered clause list: a core clause, or one a dialect added.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClauseSlot {
    pub name: String,
    /// The core clause this slot is, or `None` for a clause a dialect declared.
    pub core: Option<CoreClause>,
    /// `None` for a clause the parser's own code handles (`FROM`) or does not parse yet (`WINDOW`).
    pub spec: Option<ClauseSpec>,
    /// The ways the clause can begin (see [`Rule::dispatch_keys`]), computed once when the dialect
    /// is built. A core clause begins with its standard words.
    pub dispatch: Vec<Vec<Terminal>>,
}

catalog! {
/// A clause of a standard SELECT after the select list, in the order they appear. The core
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
    pub const fn words(self) -> &'static [&'static str] {
        match self {
            Self::From => &["FROM"],
            Self::Where => &["WHERE"],
            Self::GroupBy => &["GROUP", "BY"],
            Self::Having => &["HAVING"],
            Self::Window => &["WINDOW"],
            Self::OrderBy => &["ORDER", "BY"],
            Self::Limit => &["LIMIT"],
        }
    }

    /// The grammar of the clause that the engine interprets, with the role of its node. `FROM`
    /// has none: the core grammar handles `FROM` itself.
    pub(crate) fn grammar(self) -> Option<(Role, Rule)> {
        Some(match self {
            Self::From => return None,
            Self::Where => (Role::Where, seq([word("WHERE"), expr()])),
            Self::GroupBy => (
                Role::GroupBy,
                seq([word("GROUP"), word("BY"), list(expr(), ",")]),
            ),
            Self::Having => (Role::Having, seq([word("HAVING"), expr()])),
            Self::Window => (
                Role::Window,
                seq([
                    word("WINDOW"),
                    list(
                        node(
                            NodeRef::Role(Role::NamedWindow),
                            seq([defined_name(), word("AS"), window_body()]),
                        ),
                        ",",
                    ),
                ]),
            ),
            Self::OrderBy => (Role::OrderBy, order_by_rule()),
            Self::Limit => (
                Role::Limit,
                seq([word("LIMIT"), expr(), opt(seq([word("OFFSET"), expr()]))]),
            ),
        })
    }
}

/// `ORDER BY key [ASC | DESC] [NULLS FIRST | LAST] {, key ...}`.
fn order_by_rule() -> Rule {
    seq([
        word("ORDER"),
        word("BY"),
        list(
            node(
                NodeRef::Role(Role::SortItem),
                seq([
                    expr(),
                    opt(one_of([word("ASC"), word("DESC")])),
                    opt(seq([word("NULLS"), one_of([word("FIRST"), word("LAST")])])),
                ]),
            ),
            ",",
        ),
    ])
}

/// `( [PARTITION BY exprs] [ORDER BY keys] [frame] )`.
fn window_body() -> Rule {
    let bound = || {
        one_of([
            seq([
                word("UNBOUNDED"),
                one_of([word("PRECEDING"), word("FOLLOWING")]),
            ]),
            seq([word("CURRENT"), word("ROW")]),
            seq([expr(), one_of([word("PRECEDING"), word("FOLLOWING")])]),
        ])
    };
    let frame = node(
        NodeRef::Role(Role::WindowFrame),
        seq([
            one_of([word("ROWS"), word("RANGE"), word("GROUPS")]),
            one_of([
                seq([word("BETWEEN"), bound(), word("AND"), bound()]),
                bound(),
            ]),
        ]),
    );
    node(
        NodeRef::Role(Role::WindowSpec),
        seq([
            symbol("("),
            opt(seq([word("PARTITION"), word("BY"), list(expr(), ",")])),
            opt(node(NodeRef::Role(Role::OrderBy), order_by_rule())),
            opt(frame),
            symbol(")"),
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
    Word(String),
    Symbol(String),
    Token(String),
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
            Rule::Word(w) => extend(prefixes, Terminal::Word(w.to_ascii_uppercase())),
            Rule::Symbol(s) => extend(prefixes, Terminal::Symbol(s.clone())),
            Rule::Token(t) => extend(prefixes, Terminal::Token(t.clone())),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(rule: &Rule) -> Vec<Vec<String>> {
        dispatch_keys_of(rule)
            .into_iter()
            .map(|key| {
                key.into_iter()
                    .map(|t| match t {
                        Terminal::Word(w) => w,
                        Terminal::Symbol(s) => format!("sym:{s}"),
                        Terminal::Token(t) => format!("tok:{t}"),
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_rule_is_dispatched_by_at_most_two_leading_terminals() {
        assert_eq!(keys(&seq([word("qualify"), expr()])), [["QUALIFY"]]);
        assert_eq!(
            keys(&seq([word("group"), word("by"), word("all")])),
            [["GROUP", "BY"]]
        );
        assert_eq!(keys(&token("stage")), [["tok:stage"]]);
    }

    #[test]
    fn optional_and_alternative_starts_each_produce_a_key() {
        let rule = seq([word("for"), one_of([word("update"), word("share")])]);
        assert_eq!(keys(&rule), [vec!["FOR", "SHARE"], vec!["FOR", "UPDATE"]]);
        let rule = seq([word("sample"), opt(word("bernoulli")), expr()]);
        assert_eq!(keys(&rule), [vec!["SAMPLE"], vec!["SAMPLE", "BERNOULLI"]]);
    }

    #[test]
    fn a_rule_that_starts_with_a_non_terminal_has_an_empty_key() {
        assert_eq!(keys(&seq([expr(), word("x")])), [Vec::<String>::new()]);
        assert_eq!(keys(&extension("hook")), [Vec::<String>::new()]);
    }

    #[test]
    fn walk_visits_parents_before_children_in_order_and_stops_at_the_first_error() {
        let rule = seq([
            word("a"),
            opt(list(word("b"), ",")),
            one_of([symbol("("), word("c")]),
        ]);
        let mut seen = Vec::new();
        let result: Result<(), ()> = rule.try_walk(&mut |node| {
            seen.push(match node {
                Rule::Word(w) | Rule::Symbol(w) => w.clone(),
                Rule::Seq(_) => "seq".into(),
                Rule::Opt(_) => "opt".into(),
                Rule::List { .. } => "list".into(),
                Rule::OneOf(_) => "one_of".into(),
                _ => "other".into(),
            });
            Ok(())
        });
        assert!(result.is_ok());
        assert_eq!(seen, ["seq", "a", "opt", "list", "b", "one_of", "(", "c"]);
        let mut count = 0;
        let stopped = rule.try_walk(&mut |node| {
            count += 1;
            if matches!(node, Rule::Word(w) if w == "b") {
                Err("b")
            } else {
                Ok(())
            }
        });
        assert_eq!(stopped, Err("b"));
        assert_eq!(count, 5, "nothing after the failing node is visited");
        assert!(word("x").children().is_empty());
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
