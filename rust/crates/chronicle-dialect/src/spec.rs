//! The vocabulary a dialect uses to describe syntax: roles, rules, clause slots, table sources and
//! token forms. Everything here is plain data with owned strings, so the same model can be built
//! from Rust code or loaded from a file later. Nothing here parses.
//!
//! A [`Rule`] says what a construct looks like; the parser's engine interprets it. A construct is
//! tagged with a [`NodeRef`]: a [`Role`] (a kind the core owns and understands, so tools treat it
//! the same in every dialect) or a private name (an opaque kind the dialect owns).

use std::collections::BTreeSet;

/// A kind of construct that the core understands. A dialect supplies the words; the core owns the
/// node kind, so one lint or rewrite covers the construct in every dialect.
///
/// The catalog is deliberately small. Adding a role is a decision about meaning, not a convenience.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Role {
    /// A filter evaluated after window functions: `QUALIFY` in Snowflake, BigQuery and Databricks.
    /// Valid as a select clause.
    WindowFilter,
    /// A table-like source in `FROM` other than a name or subquery. Valid as a table source.
    TableSource,
    /// `WHERE`: filters rows. Valid as a select clause.
    Where,
    /// `GROUP BY`: groups rows. Valid as a select clause.
    GroupBy,
    /// `HAVING`: filters groups. Valid as a select clause.
    Having,
    /// `ORDER BY`: sorts the result. Valid as a select clause.
    OrderBy,
    /// `LIMIT`: bounds the result. Valid as a select clause.
    Limit,
    /// One sort key with its direction, inside an order-by rule. Valid inside a rule.
    SortItem,
    /// `CAST(x AS type)`. Valid as an expression form.
    Cast,
    /// `CASE ... END`. Valid as an expression form.
    Case,
    /// `EXTRACT(field FROM x)`. Valid as an expression form.
    Extract,
    /// One `WHEN ... THEN ...` branch of a `CASE`. Valid inside a rule.
    WhenBranch,
    /// A join in `FROM`. Valid as a join form.
    Join,
    /// The `ON` condition of a join. Valid inside a rule.
    JoinOn,
    /// The `USING (...)` column list of a join. Valid inside a rule.
    JoinUsing,
    /// `CREATE TABLE/VIEW ... AS query`. Valid as a statement.
    Create,
}

impl Role {
    /// The role's name as written in a dialect file.
    pub const fn name(self) -> &'static str {
        match self {
            Self::WindowFilter => "window_filter",
            Self::TableSource => "table_source",
            Self::Where => "where",
            Self::GroupBy => "group_by",
            Self::Having => "having",
            Self::OrderBy => "order_by",
            Self::Limit => "limit",
            Self::SortItem => "sort_item",
            Self::Cast => "cast",
            Self::Case => "case",
            Self::Extract => "extract",
            Self::WhenBranch => "when_branch",
            Self::Join => "join",
            Self::JoinOn => "join_on",
            Self::JoinUsing => "join_using",
            Self::Create => "create",
        }
    }

    /// Every role.
    pub const ALL: &'static [Self] = &[
        Self::WindowFilter,
        Self::TableSource,
        Self::Where,
        Self::GroupBy,
        Self::Having,
        Self::OrderBy,
        Self::Limit,
        Self::SortItem,
        Self::Cast,
        Self::Case,
        Self::Extract,
        Self::WhenBranch,
        Self::Join,
        Self::JoinOn,
        Self::JoinUsing,
        Self::Create,
    ];

    /// The role with this name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|role| role.name() == name)
    }

    pub(crate) fn fits(self, place: Place) -> bool {
        match self {
            Self::WindowFilter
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
            Self::Create => place == Place::Statement,
            Self::Cast | Self::Case | Self::Extract => place == Place::Expression,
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
    /// An expression form.
    Expression,
    /// A join form.
    Join,
    /// A statement form.
    Statement,
}

/// The node kind a construct produces.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum NodeRef {
    /// A kind the core owns, chosen by role.
    Role(Role),
    /// An opaque kind this dialect names. It is allocated a number when the dialect is built;
    /// tools that do not know the dialect treat it as a leaf.
    Private(String),
}

/// A part of the core grammar that a rule can hand over to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Primitive {
    Expr,
    Name,
    QualifiedName,
    Literal,
    Query,
    TableReference,
    DataType,
    /// A name that defines something (a new table, a column): a `Name` node, not a `NameRef`.
    DefinedName,
    /// A dotted name that defines something: a `Path` of `Name`s.
    DefinedPath,
}

impl Primitive {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Expr => "expr",
            Self::Name => "name",
            Self::QualifiedName => "qualified_name",
            Self::Literal => "literal",
            Self::Query => "query",
            Self::TableReference => "table_reference",
            Self::DataType => "data_type",
            Self::DefinedName => "defined_name",
            Self::DefinedPath => "defined_path",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [
            Self::Expr,
            Self::Name,
            Self::QualifiedName,
            Self::Literal,
            Self::Query,
            Self::TableReference,
            Self::DataType,
            Self::DefinedName,
            Self::DefinedPath,
        ]
        .into_iter()
        .find(|primitive| primitive.name() == name)
    }
}

/// What a construct looks like. A plain tree; the parser's engine interprets it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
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
pub fn name() -> Rule {
    Rule::Core(Primitive::Name)
}
pub fn qualified_name() -> Rule {
    Rule::Core(Primitive::QualifiedName)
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
pub fn defined_name() -> Rule {
    Rule::Core(Primitive::DefinedName)
}
pub fn defined_path() -> Rule {
    Rule::Core(Primitive::DefinedPath)
}
pub fn data_type() -> Rule {
    Rule::Core(Primitive::DataType)
}

/// Where a select clause goes, relative to a clause that already exists.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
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
    ]
}

/// The statements of standard SQL besides a query: `CREATE [OR REPLACE] [TEMPORARY] TABLE | VIEW
/// name [(columns)] AS query`. A query statement is core grammar.
pub(crate) fn core_statements() -> Vec<FormSpec> {
    vec![FormSpec::new(
        "create",
        NodeRef::Role(Role::Create),
        seq([
            word("CREATE"),
            opt(seq([word("OR"), word("REPLACE")])),
            opt(one_of([word("TEMPORARY"), word("TEMP")])),
            one_of([word("TABLE"), word("VIEW")]),
            defined_path(),
            opt(seq([symbol("("), list(defined_name(), ","), symbol(")")])),
            word("AS"),
            query(),
        ]),
    )]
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
    /// `None` for a clause the parser's own code handles (`FROM`) or does not parse yet (`WINDOW`).
    pub spec: Option<ClauseSpec>,
    /// The ways the clause can begin (see [`Rule::dispatch_keys`]), computed once when the dialect
    /// is built. A core clause begins with its standard words.
    pub dispatch: Vec<Vec<Terminal>>,
}

/// The clauses of a standard SELECT after the select list, in order, with the words each begins
/// with. The core grammar implements the ones it implements; the names exist so a dialect can place
/// a clause relative to any of them, and the words so a dialect clause cannot shadow one.
pub(crate) const CORE_SELECT_CLAUSES: &[(&str, &[&str])] = &[
    ("from", &["FROM"]),
    ("where", &["WHERE"]),
    ("group_by", &["GROUP", "BY"]),
    ("having", &["HAVING"]),
    ("window", &["WINDOW"]),
    ("order_by", &["ORDER", "BY"]),
    ("limit", &["LIMIT"]),
];

/// The grammar of a core select clause that the engine interprets, with the role of its node. The
/// `from` clause and `window` have none: the core grammar handles `FROM` itself, and `WINDOW`
/// arrives with window functions.
pub(crate) fn core_clause(name: &str) -> Option<(Role, Rule)> {
    Some(match name {
        "where" => (Role::Where, seq([word("WHERE"), expr()])),
        "group_by" => (
            Role::GroupBy,
            seq([word("GROUP"), word("BY"), list(expr(), ",")]),
        ),
        "having" => (Role::Having, seq([word("HAVING"), expr()])),
        "order_by" => (
            Role::OrderBy,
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
            ]),
        ),
        "limit" => (
            Role::Limit,
            seq([word("LIMIT"), expr(), opt(seq([word("OFFSET"), expr()]))]),
        ),
        _ => return None,
    })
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
            Rule::Core(_) | Rule::Extension(_) => stop(prefixes),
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
        assert_eq!(
            Primitive::from_name("qualified_name"),
            Some(Primitive::QualifiedName)
        );
    }
}
