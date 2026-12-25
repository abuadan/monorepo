//! The vocabulary a dialect uses to describe syntax: roles, rules, clause slots, table sources and
//! token forms. Everything here is plain data with owned strings, so a dialect can be built from
//! names computed at run time and the model has no lifetimes to thread. Nothing here parses.
//!
//! A [`Rule`] says what a construct looks like; the parser's engine interprets it. A construct is
//! tagged with a [`NodeRef`]: a [`Role`] (a kind the core owns and understands, so tools treat it
//! the same in every dialect) or a private name (an opaque kind the dialect owns).

use crate::hook::HookClause;
use crate::names::{ClauseKey, Name, NodeName};
use crate::operator_form::{Form, Symbol, Word};
use chronicle_language::Keyword;
/// The place a name stands in, which a [`NameSpec`] states.
pub use chronicle_language::NamePosition;
use chronicle_syntax::SyntaxKind;
use std::collections::BTreeSet;
use std::fmt;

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
    /// is built.
    pub dispatch: Vec<Vec<Terminal>>,
}

/// What parses the clause of a slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotClause {
    /// A rule the engine interprets.
    Rule(ClauseSpec),
    /// A hook of the dialect.
    Hook(HookClause),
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

impl Terminal {
    /// The terminal as written: a word or symbol itself, a token form by its name.
    pub fn text(&self) -> &str {
        match self {
            Self::Word(word) => word.text(),
            Self::Symbol(symbol) => symbol.text(),
            Self::Token(name) => name.as_str(),
            Self::Literal => "a literal",
        }
    }
}

impl From<Word> for Terminal {
    fn from(word: Word) -> Self {
        Self::Word(word)
    }
}

impl From<Keyword> for Terminal {
    fn from(keyword: Keyword) -> Self {
        Self::Word(keyword.into())
    }
}

impl From<Symbol> for Terminal {
    fn from(symbol: Symbol) -> Self {
        Self::Symbol(symbol)
    }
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
            SlotClause::Rule(spec) => spec.name.clone().into(),
            SlotClause::Hook(clause) => ClauseKey::Hook(clause.clone()),
        }
    }

    /// The same key, shown by the way to begin that was written: `FETCH FIRST`, where the hook lists
    /// `OFFSET` first. `way` is an index into `dispatch`.
    pub(crate) fn key_as_written(&self, way: usize) -> ClauseKey {
        match (&self.clause, self.dispatch.get(way)) {
            (SlotClause::Hook(clause), Some(way)) => ClauseKey::Hook(clause.begun_by(way)),
            _ => self.key(),
        }
    }

    /// The rule that parses the clause, if one does.
    pub fn spec(&self) -> Option<&ClauseSpec> {
        match &self.clause {
            SlotClause::Rule(spec) => Some(spec),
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

/// A construct the dialect's database has and the dialect does not read yet (D93). Where one stops
/// a parse, the error says so and does not call the SQL wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnsupportedSpec {
    /// The words and symbols it begins with, and what a message calls it.
    pub construct: UnsupportedConstruct,
    /// Where it stands. A construct that stands in two places is two entries.
    pub place: UnsupportedPlace,
    /// One statement with the construct in it and nothing else the dialect does not read. It is
    /// parsed when the dialect is built, to show that the entry is right and still needed.
    pub example: String,
}

impl UnsupportedSpec {
    pub fn new(
        construct: impl Into<UnsupportedConstruct>,
        place: UnsupportedPlace,
        example: &str,
    ) -> Self {
        Self {
            construct: construct.into(),
            place,
            example: example.to_owned(),
        }
    }
}

/// What a construct the dialect does not read yet begins with, and what a message calls it: those
/// words, or a name of its own where the dialect reads the same words elsewhere.
///
/// ```
/// use chronicle_parser::Keyword;
/// use chronicle_parser::spec::UnsupportedConstruct;
///
/// let join = UnsupportedConstruct::from(Keyword::Join);
/// assert_eq!(join.in_message().to_string(), "`JOIN`");
/// let join = join.named("`JOIN` in an `UPDATE`");
/// assert_eq!(join.in_message().to_string(), "`JOIN` in an `UPDATE`");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedConstruct {
    begins: Form,
    name: Option<Box<str>>,
}

impl<F: Into<Form>> From<F> for UnsupportedConstruct {
    fn from(begins: F) -> Self {
        Self {
            begins: begins.into(),
            name: None,
        }
    }
}

impl From<&Form> for UnsupportedConstruct {
    fn from(begins: &Form) -> Self {
        begins.clone().into()
    }
}

impl UnsupportedConstruct {
    /// Call it `name` in a message. The name is written as it is, so it quotes its SQL itself.
    #[must_use]
    pub fn named(mut self, name: &str) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The words and symbols it begins with, enough of them to tell it from a mistake. If the last is
    /// the dialect's alias word or an operator, what follows must be able to be an alias or to begin
    /// an operand: `&&` is no `&`.
    pub fn begins(&self) -> &Form {
        &self.begins
    }

    /// Its own name, if it has one.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// What a message calls it, its SQL in backticks.
    pub fn in_message(&self) -> impl fmt::Display + '_ {
        fmt::from_fn(|f| match &self.name {
            Some(name) => f.write_str(name),
            None => write!(f, "`{}`", self.begins),
        })
    }
}

/// The words it begins with, or its own name.
impl fmt::Display for UnsupportedConstruct {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.name {
            Some(name) => f.write_str(name),
            None => self.begins.fmt(f),
        }
    }
}

/// Where a construct the dialect does not read yet stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnsupportedPlace {
    /// Where a statement begins: `EXPLAIN`.
    Statement,
    /// Where an operand begins, or is needed and nothing the dialect reads begins one:
    /// `TIMESTAMPTZ '2024-01-01'`, `~a`.
    Operand,
    /// Directly after an operand, where an operator could be: `ILIKE`, `[`.
    AfterOperand,
    /// Where a table of a `FROM` begins: `LATERAL`.
    Table,
    /// Directly inside a node of this kind that is still open and has begun before the construct:
    /// the `OWNER TO` of `ALTER TABLE t OWNER TO u`, in an `AlterStatement`. A node the construct
    /// itself begins is not one it is inside of.
    Inside(SyntaxKind),
    /// The same, in a node that holds this word already, as a token of its own: the `SET NOT NULL`
    /// of `ALTER COLUMN a SET NOT NULL`, in an `AlterAction` with `ALTER`. After `RENAME a` it is a
    /// mistake.
    InsideWith(SyntaxKind, Keyword),
    /// Directly after a node of this kind: `FOR UPDATE`, after a `Query`.
    After(SyntaxKind),
    /// The same, after a node that holds this word as a token of its own: `ON DELETE`, after a
    /// `Constraint` with `REFERENCES`. After `NOT NULL` it is a mistake.
    AfterWith(SyntaxKind, Keyword),
    /// The same, after a node of the first kind that ends in one of the second: `JOIN`, after an
    /// `UpdateStatement` that ends in a `TableReference`. After its `WHERE` it is a mistake.
    AfterEndingIn(SyntaxKind, SyntaxKind),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::name;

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
