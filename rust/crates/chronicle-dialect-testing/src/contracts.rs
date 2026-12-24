//! The shape every core node kind has, whichever dialect emits it (D90).
//!
//! A hook builds core nodes by hand, so nothing else stops one from emitting a `WhereClause` with
//! no expression, which the typed views and the lowering would then misread. [`contract`] says, for
//! each core kind, which children it has and how many of each; [`check`] holds a whole tree to it.
//!
//! What a contract does not say:
//!
//! - **Order.** The typed views find a child by its kind, so only presence and number are checked.
//! - **Keywords and punctuation.** They are the dialect's spelling. Literals and names are checked,
//!   and so is the one word of a literal word's node (`NULL`).
//! - **A dialect's own nodes.** Only the dialect knows what one means, so it may stand anywhere,
//!   and it may be the part a core node needs (`WHERE <a dialect's expression>`). The core nodes
//!   inside it are checked like any other.
//!
//! A new core kind needs an arm in [`contract`]: `every_core_kind_has_a_contract` fails until it
//! has one, and so does every fixture that reaches the kind.

use chronicle_authoring::views::{self, AstNode as _};
use chronicle_authoring::{SyntaxElement, SyntaxKind, SyntaxNode};
use std::fmt;

/// What a node of one core kind looks like.
#[derive(Debug, Clone)]
enum Contract {
    /// A node with these parts and no others.
    Parts(Vec<Part>),
    /// A node whose content each dialect decides.
    Anything,
    /// The kind of a token, or of the text an error skipped: no node in a parse without errors.
    NoNode,
}

/// Children of a node that play one role, and how many there are.
#[derive(Debug, Clone, Copy)]
struct Part {
    what: What,
    count: Count,
}

/// Which children a part is.
#[derive(Debug, Clone, Copy)]
enum What {
    /// Any expression.
    Expression,
    /// One of these kinds, nodes or tokens.
    OneOf(&'static [SyntaxKind]),
    /// Any expression, or one of these kinds.
    ExpressionOr(&'static [SyntaxKind]),
}

/// How many children a part has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Count {
    One,
    Optional,
    Any,
    AtLeast(usize),
    Between(usize, usize),
}

impl Count {
    fn min(self) -> usize {
        match self {
            Self::One => 1,
            Self::Optional | Self::Any => 0,
            Self::AtLeast(min) | Self::Between(min, _) => min,
        }
    }

    /// `None` for no upper limit.
    fn max(self) -> Option<usize> {
        match self {
            Self::One | Self::Optional => Some(1),
            Self::Any | Self::AtLeast(_) => None,
            Self::Between(_, max) => Some(max),
        }
    }
}

impl What {
    fn covers(self, kind: SyntaxKind) -> bool {
        match self {
            Self::Expression => is_expression(kind),
            Self::OneOf(kinds) => kinds.contains(&kind),
            Self::ExpressionOr(kinds) => is_expression(kind) || kinds.contains(&kind),
        }
    }
}

impl fmt::Display for What {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (expression, kinds) = match self {
            Self::Expression => (true, [].as_slice()),
            Self::OneOf(kinds) => (false, *kinds),
            Self::ExpressionOr(kinds) => (true, *kinds),
        };
        let names = expression
            .then(|| "expression".to_owned())
            .into_iter()
            .chain(kinds.iter().map(|kind| format!("{kind:?}")));
        f.write_str(&names.collect::<Vec<_>>().join(" or "))
    }
}

/// Whether a core kind is an expression: one `views::Expr` has a type for, or a literal written
/// directly.
fn is_expression(kind: SyntaxKind) -> bool {
    kind.is_core()
        && (views::Expr::can_cast(kind)
            || matches!(
                kind,
                SyntaxKind::Number | SyntaxKind::String | SyntaxKind::Parameter
            ))
}

fn part(what: What, count: Count) -> Part {
    Part { what, count }
}

fn exprs(count: Count) -> Part {
    part(What::Expression, count)
}

fn one(kinds: &'static [SyntaxKind]) -> Part {
    part(What::OneOf(kinds), Count::One)
}

fn optional(kinds: &'static [SyntaxKind]) -> Part {
    part(What::OneOf(kinds), Count::Optional)
}

fn any(kinds: &'static [SyntaxKind]) -> Part {
    part(What::OneOf(kinds), Count::Any)
}

fn some(kinds: &'static [SyntaxKind]) -> Part {
    part(What::OneOf(kinds), Count::AtLeast(1))
}

/// The contract of a core kind, or `None` if it has none yet.
fn contract(kind: SyntaxKind) -> Option<Contract> {
    use Contract::{Anything, NoNode, Parts};
    use Count::{Any, AtLeast, Between, One, Optional};
    use SyntaxKind as K;

    /// What a query is once its `WITH` is read.
    const BODY: &[SyntaxKind] = &[K::Select, K::SetOperation, K::ParenthesizedQuery];
    const NAME_TOKEN: &[SyntaxKind] = &[K::Identifier, K::QuotedIdentifier];
    const LITERAL: &[SyntaxKind] = &[K::Number, K::String, K::Parameter];

    Some(match kind {
        // Statements and queries.
        K::Root => Parts(vec![any(&[
            K::Query,
            K::CreateStatement,
            K::InsertStatement,
            K::UpdateStatement,
            K::DeleteStatement,
            K::MergeStatement,
            K::AlterStatement,
            K::DropStatement,
        ])]),
        // A `SELECT` holds its own `ORDER BY` and `LIMIT`; after brackets they are the query's.
        K::Query => Parts(vec![
            optional(&[K::WithClause]),
            one(BODY),
            optional(&[K::OrderByClause]),
            optional(&[K::LimitClause]),
            optional(&[K::FetchClause]),
        ]),
        K::WithClause => Parts(vec![some(&[K::CommonTableExpression])]),
        K::CommonTableExpression => Parts(vec![
            one(&[K::Name]),
            optional(&[K::CteColumnList]),
            one(&[K::ParenthesizedQuery]),
        ]),
        K::CteColumnList => Parts(vec![some(&[K::Name])]),
        K::SetOperation => Parts(vec![
            part(What::OneOf(BODY), AtLeast(2)),
            some(&[K::SetOperator]),
        ]),
        K::ParenthesizedQuery | K::SubqueryExpr => Parts(vec![one(&[K::Query])]),
        // SELECT and its clauses.
        K::Select => Parts(vec![
            one(&[K::SelectList]),
            optional(&[K::FromClause]),
            optional(&[K::WhereClause]),
            optional(&[K::GroupByClause]),
            optional(&[K::HavingClause]),
            optional(&[K::WindowFilterClause]),
            optional(&[K::WindowClause]),
            optional(&[K::OrderByClause]),
            optional(&[K::LimitClause]),
            optional(&[K::FetchClause]),
        ]),
        K::SelectList => Parts(vec![some(&[K::SelectItem])]),
        K::SelectItem => Parts(vec![
            part(
                What::ExpressionOr(&[K::QualifiedStar, K::Star, K::Wildcard]),
                One,
            ),
            optional(&[K::Alias]),
        ]),
        // A bare `*` is a token of its item, so a `Wildcard` has at least one of its two parts.
        K::Wildcard => Parts(vec![part(
            What::OneOf(&[K::WildcardExcept, K::WildcardReplace]),
            Between(1, 2),
        )]),
        K::WildcardExcept => Parts(vec![some(&[K::NameRef])]),
        K::WildcardReplace => Parts(vec![exprs(AtLeast(1)), some(&[K::NameRef])]),
        K::WhereClause | K::HavingClause | K::WindowFilterClause | K::SortItem | K::JoinOn => {
            Parts(vec![exprs(One)])
        }
        K::GroupByClause | K::ReturningClause | K::ParenthesizedExpression => {
            Parts(vec![exprs(AtLeast(1))])
        }
        K::OrderByClause => Parts(vec![some(&[K::SortItem])]),
        K::LimitClause => Parts(vec![exprs(Between(1, 2))]),
        // `FETCH FIRST ROW ONLY` states no number.
        K::FetchClause => Parts(vec![exprs(Between(0, 2))]),
        K::WindowClause => Parts(vec![some(&[K::NamedWindow])]),
        K::NamedWindow => Parts(vec![one(&[K::Name]), one(&[K::WindowSpec])]),
        K::WindowSpec => Parts(vec![
            exprs(Any),
            optional(&[K::OrderByClause]),
            optional(&[K::WindowFrame]),
        ]),
        K::WindowFrame => Parts(vec![exprs(Between(0, 2))]),
        // FROM.
        K::FromClause => Parts(vec![some(&[K::TableReference]), any(&[K::JoinClause])]),
        K::TableReference => Parts(vec![
            one(&[K::Path, K::ParenthesizedQuery, K::TableSource]),
            optional(&[K::Alias]),
        ]),
        K::TableSource => Anything,
        K::JoinClause => Parts(vec![
            one(&[K::TableReference]),
            optional(&[K::JoinOn, K::JoinUsing]),
        ]),
        K::JoinUsing => Parts(vec![some(&[K::NameRef])]),
        // Names and types.
        K::Path => Parts(vec![some(&[K::NameRef, K::Name])]),
        K::Name | K::NameRef => Parts(vec![one(NAME_TOKEN), optional(&[K::UescapeClause])]),
        K::Alias => Parts(vec![one(&[K::Name])]),
        K::ColumnRef | K::QualifiedStar => Parts(vec![one(&[K::Path])]),
        K::UescapeClause => Parts(vec![one(&[K::String])]),
        K::DataType => Parts(vec![
            optional(&[K::Path]),
            any(&[K::Name, K::NameRef]),
            any(&[K::DataType]),
            any(&[K::Number]),
        ]),
        // Expressions.
        // The right side of a cast operator is a type: `a::int`.
        K::BinaryExpression => Parts(vec![part(What::ExpressionOr(&[K::DataType]), AtLeast(2))]),
        K::PrefixExpression | K::PostfixExpression => Parts(vec![exprs(One)]),
        K::TernaryExpression => Parts(vec![exprs(Between(3, 3))]),
        K::CallExpr => Parts(vec![one(&[K::Path]), one(&[K::ArgList])]),
        // The word is all there is, so it is counted though it is a keyword.
        K::NullLiteral | K::TrueLiteral | K::FalseLiteral | K::BareCallExpr => {
            Parts(vec![one(&[K::Keyword])])
        }
        K::ArgList => Parts(vec![part(What::ExpressionOr(&[K::Query]), Any)]),
        K::CastExpr => Parts(vec![exprs(One), one(&[K::DataType])]),
        K::CaseExpr => Parts(vec![exprs(Between(0, 2)), some(&[K::WhenBranch])]),
        K::WhenBranch => Parts(vec![exprs(Between(2, 2))]),
        K::ExtractExpr => Parts(vec![one(&[K::NameRef]), exprs(One)]),
        K::SpecialCallExpr => Parts(vec![exprs(Any)]),
        K::QuantifiedExpr => Parts(vec![part(What::ExpressionOr(&[K::Query]), One)]),
        K::ExistsExpr => Parts(vec![one(&[K::Query])]),
        K::WindowCallExpr => Parts(vec![exprs(One), one(&[K::WindowSpec, K::NameRef])]),
        K::IntervalExpr | K::TypedLiteralExpr => Parts(vec![one(LITERAL)]),
        K::ArrayExpr => Parts(vec![exprs(Any)]),
        K::StructExpr => Parts(vec![exprs(Any), any(&[K::NameRef])]),
        // The other statements.
        K::CreateStatement => Parts(vec![
            one(&[K::Path]),
            any(&[K::ColumnDef, K::Constraint]),
            optional(&[K::Query]),
        ]),
        K::ColumnDef => Parts(vec![
            one(&[K::Name]),
            optional(&[K::DataType]),
            any(&[K::Constraint]),
        ]),
        K::Constraint => Parts(vec![
            optional(&[K::Name]),
            any(&[K::NameRef]),
            optional(&[K::Path]),
            exprs(Optional),
        ]),
        K::InsertStatement => Parts(vec![
            one(&[K::Path]),
            any(&[K::NameRef]),
            optional(&[K::ValuesClause, K::Query]),
            optional(&[K::ReturningClause]),
        ]),
        K::ValuesClause => Parts(vec![some(&[K::ValuesRow])]),
        // `DEFAULT` is a keyword, so a row may hold no expression.
        K::ValuesRow => Parts(vec![exprs(Any)]),
        K::UpdateStatement => Parts(vec![
            one(&[K::Path]),
            optional(&[K::Name]),
            one(&[K::SetClause]),
            any(&[K::TableReference]),
            optional(&[K::WhereClause]),
            optional(&[K::ReturningClause]),
        ]),
        K::SetClause => Parts(vec![some(&[K::Assignment])]),
        K::Assignment => Parts(vec![one(&[K::Path]), exprs(Optional)]),
        K::DeleteStatement => Parts(vec![
            one(&[K::Path]),
            optional(&[K::Name]),
            any(&[K::TableReference]),
            optional(&[K::WhereClause]),
            optional(&[K::ReturningClause]),
        ]),
        K::MergeStatement => Parts(vec![
            part(What::OneOf(&[K::TableReference]), Between(2, 2)),
            exprs(One),
            some(&[K::MergeWhen]),
        ]),
        K::MergeWhen => Parts(vec![
            exprs(Optional),
            optional(&[K::SetClause, K::ValuesClause]),
            any(&[K::NameRef]),
        ]),
        K::AlterStatement => Parts(vec![one(&[K::Path]), some(&[K::AlterAction])]),
        K::AlterAction => Parts(vec![part(
            What::OneOf(&[
                K::ColumnDef,
                K::Constraint,
                K::DataType,
                K::Name,
                K::NameRef,
            ]),
            Between(1, 2),
        )]),
        K::DropStatement => Parts(vec![some(&[K::Path])]),
        // Tokens.
        K::Identifier
        | K::QuotedIdentifier
        | K::Number
        | K::String
        | K::Parameter
        | K::PrefixedWord
        | K::Keyword
        | K::Operator
        | K::SetOperator
        | K::Comma
        | K::Dot
        | K::Star
        | K::LParen
        | K::RParen
        | K::LBracket
        | K::RBracket
        | K::Semicolon
        | K::Whitespace
        | K::LineComment
        | K::BlockComment
        | K::Error => NoNode,
        _ => return None,
    })
}

/// A core node that breaks its contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShapeViolation {
    /// The node's kind.
    pub(crate) kind: SyntaxKind,
    /// Its text.
    pub(crate) text: String,
    pub(crate) problem: ShapeProblem,
}

/// What is wrong with the node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShapeProblem {
    /// Fewer children of a part than it needs. `part` names their kinds.
    Missing { part: String, needed: usize },
    /// More children of a part than it may have.
    TooMany { part: String, allowed: usize },
    /// A child that is none of the node's parts.
    Unexpected { child: SyntaxKind },
    /// A node of a kind that only tokens and errors have.
    NoNode,
    /// The kind has no contract: `contract` needs an arm for it.
    NoContract,
}

impl fmt::Display for ShapeViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "malformed {:?} node {:?}: ", self.kind, self.text)?;
        match &self.problem {
            ShapeProblem::Missing { part, needed } => {
                write!(f, "it needs at least {needed} {part}")
            }
            ShapeProblem::TooMany { part, allowed } => {
                write!(f, "it may have at most {allowed} {part}")
            }
            ShapeProblem::Unexpected { child } => {
                write!(f, "{child:?} is no part of this kind")
            }
            ShapeProblem::NoNode => f.write_str("only a token or an error has this kind"),
            ShapeProblem::NoContract => {
                f.write_str("the kind has no shape contract (`contracts::contract`)")
            }
        }
    }
}

/// Check every core node of `root`, the tree of a parse without errors, against its contract.
pub(crate) fn check(root: &SyntaxNode) -> Result<(), ShapeViolation> {
    root.descendants()
        .filter(|node| node.kind().is_core())
        .try_for_each(|node| {
            check_node(&node).map_err(|problem| ShapeViolation {
                kind: node.kind(),
                text: node.text().to_string(),
                problem,
            })
        })
}

fn check_node(node: &SyntaxNode) -> Result<(), ShapeProblem> {
    let parts = match contract(node.kind()) {
        None => return Err(ShapeProblem::NoContract),
        Some(Contract::NoNode) => return Err(ShapeProblem::NoNode),
        Some(Contract::Anything) => return Ok(()),
        Some(Contract::Parts(parts)) => parts,
    };
    let mut counts = vec![0_usize; parts.len()];
    let mut opaque = 0_usize;
    let mut previous = None;
    for child in node.children_with_tokens() {
        let kind = child.kind();
        let part = parts.iter().position(|part| part.what.covers(kind));
        if let Some(count) = part.and_then(|index| counts.get_mut(index)) {
            *count += 1;
        } else if !kind.is_core() {
            opaque += 1;
        } else if !may_be_left_out(&child, previous) {
            return Err(ShapeProblem::Unexpected { child: kind });
        }
        if !is_trivia(kind) {
            previous = Some(kind);
        }
    }
    for (part, count) in parts.iter().zip(counts) {
        let needed = part.count.min();
        if count + opaque < needed {
            return Err(ShapeProblem::Missing {
                part: part.what.to_string(),
                needed,
            });
        }
        if let Some(allowed) = part.count.max()
            && count > allowed
        {
            return Err(ShapeProblem::TooMany {
                part: part.what.to_string(),
                allowed,
            });
        }
    }
    Ok(())
}

/// Whether a child that is no part of its node is fine there: keywords, punctuation and trivia are,
/// and so is the `UESCAPE` clause of the string before it. A name or literal token is not: it
/// would be SQL that no part accounts for.
fn may_be_left_out(child: &SyntaxElement, previous: Option<SyntaxKind>) -> bool {
    match child {
        SyntaxElement::Node(node) => {
            node.kind() == SyntaxKind::UescapeClause && previous == Some(SyntaxKind::String)
        }
        SyntaxElement::Token(token) => !matches!(
            token.kind(),
            SyntaxKind::Identifier
                | SyntaxKind::QuotedIdentifier
                | SyntaxKind::Number
                | SyntaxKind::String
                | SyntaxKind::Parameter
        ),
    }
}

fn is_trivia(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check_invariants;
    use chronicle_authoring::hook::{After, FirstWords, ParserApi, Reported, SyntaxHook};
    use chronicle_authoring::operator_form::{Symbol, Word};
    use chronicle_authoring::spec::{self, FormSpec, NodeRef, Role, Terminal};
    use chronicle_authoring::{Dialect, Keyword, name};
    use chronicle_dialects::{ansi, postgres};

    /// `FILTERED [literal | name]`: a clause that claims to be the core's `WhereClause` whatever
    /// follows its word.
    #[derive(Debug)]
    struct Filtered;

    impl SyntaxHook for Filtered {
        fn first_words(&self) -> FirstWords {
            FirstWords::word(Word::other("FILTERED"))
        }

        fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
            p.wrap(SyntaxKind::WhereClause, |p| {
                p.expect(&Terminal::Word(Word::other("FILTERED")))?;
                while !p.at_end()? {
                    if !p.eat(&Terminal::Literal)? {
                        p.bump_name()?;
                    }
                }
                Ok(())
            })
        }
    }

    fn filtered() -> Dialect {
        Dialect::builder("filtered", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .reserve([Word::other("FILTERED")])
            .clause::<ansi::Select>(Filtered, After(ansi::From))
            .build()
            .unwrap()
    }

    fn violation(sql: &str) -> ShapeViolation {
        let parsed = filtered().parse(sql);
        assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
        check(&parsed.syntax()).unwrap_err()
    }

    #[test]
    fn a_hook_that_emits_a_where_clause_with_no_expression_is_reported() {
        let sql = "SELECT a FROM t FILTERED";
        assert_eq!(
            violation(sql),
            ShapeViolation {
                kind: SyntaxKind::WhereClause,
                text: "FILTERED".into(),
                problem: ShapeProblem::Missing {
                    part: "expression".into(),
                    needed: 1
                },
            }
        );
        // The harness reports it too, as every dialect's fixture would.
        assert_eq!(
            check_invariants(&filtered(), sql),
            Err(
                "malformed WhereClause node \"FILTERED\": it needs at least 1 expression"
                    .to_owned()
            )
        );
        assert_eq!(
            check_invariants(&filtered(), "SELECT a FROM t FILTERED 1"),
            Ok(())
        );
    }

    #[test]
    fn a_core_node_with_too_many_children_or_a_stray_one_is_reported() {
        assert_eq!(
            violation("SELECT a FROM t FILTERED 1 2").problem,
            ShapeProblem::TooMany {
                part: "expression".into(),
                allowed: 1
            }
        );
        assert_eq!(
            violation("SELECT a FROM t FILTERED 1 b").problem,
            ShapeProblem::Unexpected {
                child: SyntaxKind::Identifier
            }
        );
    }

    /// ANSI with `* [EXCEPT name] [REPLACE expression AS name]`, whose parts may both be missing.
    fn starred() -> Dialect {
        let except = spec::node(
            NodeRef::Role(Role::WildcardExcept),
            spec::seq([spec::word(Keyword::Except), spec::name()]),
        );
        let replace = spec::node(
            NodeRef::Role(Role::WildcardReplace),
            spec::seq([
                spec::word(Word::other("REPLACE")),
                spec::expr(),
                spec::word(Keyword::As),
                spec::name(),
            ]),
        );
        Dialect::builder("starred", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .reserve([Word::other("REPLACE")])
            .expression_form(FormSpec::new(
                name!("wildcard"),
                NodeRef::Role(Role::Wildcard),
                spec::seq([
                    spec::symbol(Symbol::Star),
                    spec::opt(except),
                    spec::opt(replace),
                ]),
            ))
            .build()
            .unwrap()
    }

    /// No built-in dialect spells more than the bare star yet, so no fixture reaches these kinds.
    #[test]
    fn a_wildcard_has_at_least_one_of_its_parts() {
        for sql in [
            "SELECT * EXCEPT a FROM t",
            "SELECT * REPLACE 1 AS a FROM t",
            "SELECT * EXCEPT a REPLACE b + 1 AS b FROM t",
        ] {
            assert_eq!(check_invariants(&starred(), sql), Ok(()), "{sql}");
        }
        let parsed = starred().parse("SELECT * FROM t");
        assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
        assert_eq!(
            check(&parsed.syntax()).unwrap_err().problem,
            ShapeProblem::Missing {
                part: "WildcardExcept or WildcardReplace".into(),
                needed: 1
            }
        );
    }

    /// A new core kind fails here until `contract` has an arm for it.
    #[test]
    fn every_core_kind_has_a_contract() {
        let without: Vec<_> = SyntaxKind::CORE
            .iter()
            .filter(|&&kind| contract(kind).is_none())
            .collect();
        assert!(without.is_empty(), "no shape contract for {without:?}");
    }

    /// A part listed after one that covers the same kind would never be counted.
    #[test]
    fn a_child_belongs_to_one_part_of_its_node() {
        for &kind in SyntaxKind::CORE {
            let Some(Contract::Parts(parts)) = contract(kind) else {
                continue;
            };
            for &child in SyntaxKind::CORE {
                let covering = parts.iter().filter(|part| part.what.covers(child));
                assert!(covering.count() <= 1, "{child:?} in {kind:?}");
            }
        }
    }

    /// Postgres reads `$1` where a count stands, and `ansi` with its lexing wherever a literal does.
    #[test]
    fn a_literal_may_be_a_parameter() {
        let with_parameters = Dialect::builder("parameters", postgres::lexical())
            .extends(&ansi::dialect())
            .build()
            .unwrap();
        for (dialect, sql) in [
            (&with_parameters, "SELECT DATE $1"),
            (&with_parameters, "SELECT INTERVAL $1 DAY"),
            (&with_parameters, "SELECT a FROM t LIMIT $1"),
            (&postgres::dialect(), "SELECT a FROM t LIMIT $1"),
            (
                &postgres::dialect(),
                "SELECT a FROM t FETCH FIRST $1 ROWS ONLY",
            ),
        ] {
            let parsed = dialect.parse(sql);
            assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
            assert_eq!(check(&parsed.syntax()), Ok(()), "{sql}");
        }
    }

    /// ANSI reaches every node kind that is not a dialect's, and each meets its contract: a
    /// contract the grammar itself breaks fails here, and so does a kind nothing emits.
    #[test]
    fn the_ansi_grammar_meets_the_contract_of_every_node_kind_it_emits() {
        let mut unseen: Vec<SyntaxKind> = SyntaxKind::CORE
            .iter()
            .copied()
            .filter(|&kind| matches!(contract(kind), Some(Contract::Parts(_))))
            // Roles only dialects use (`QUALIFY`, `* EXCEPT (a)`).
            .filter(|kind| {
                !matches!(
                    *kind,
                    SyntaxKind::WindowFilterClause
                        | SyntaxKind::Wildcard
                        | SyntaxKind::WildcardExcept
                        | SyntaxKind::WildcardReplace
                )
            })
            .collect();
        for sql in [
            "WITH c (a, b) AS (SELECT 1, 2) SELECT DISTINCT t.*, *, a AS x, b y FROM c AS t",
            "(SELECT 1) ORDER BY 1 LIMIT 2; ((SELECT 1) ORDER BY 1) LIMIT 2",
            "SELECT 1 UNION ALL (SELECT 2) EXCEPT SELECT 3; SELECT (SELECT 1), ((a))",
            "SELECT a FROM t, (SELECT 1) AS s LEFT JOIN u ON a = b JOIN v USING (a, b) CROSS JOIN w",
            "SELECT a + b - c, NOT a, -a, a IS NULL, a BETWEEN 1 AND 2, (a, b) IN ((1, 2)), a IN (1)",
            "SELECT a FROM t WHERE a GROUP BY a, b HAVING c WINDOW w AS (PARTITION BY a ORDER BY b \
             ROWS BETWEEN 1 PRECEDING AND CURRENT ROW) ORDER BY a DESC NULLS LAST, b LIMIT 1 OFFSET 2",
            "SELECT a FROM t OFFSET 1 ROW FETCH NEXT 2 PERCENT ROWS WITH TIES; \
             (SELECT 1) FETCH FIRST ROW ONLY",
            "SELECT NULL, TRUE, FALSE, CURRENT_DATE",
            "SELECT f(*), f(), f(DISTINCT a, 1), f(SELECT 1), sum(a) OVER (), sum(a) OVER w",
            "SELECT CAST(a AS DECIMAL(10, 2)), CASE a WHEN 1 THEN 2 ELSE 3 END, CASE WHEN a THEN b END",
            "SELECT CAST(a AS my.type), CAST(a AS INT[3]), CAST(a AS ARRAY<INT>)",
            "SELECT CAST(a AS STRUCT<x INT, y ARRAY<TEXT>>), STRUCT(1 AS a, b), ARRAY[1, 2], ARRAY[]",
            "SELECT EXTRACT(year FROM a), TRIM(BOTH 'x' FROM a), SUBSTRING(a FROM 1 FOR 2)",
            "SELECT a = ANY (SELECT 1), a = ALL (b), EXISTS (SELECT 1)",
            "SELECT INTERVAL '1' DAY, INTERVAL '1' DAY TO SECOND",
            "SELECT DATE '2024-01-01', U&'d!0061t' UESCAPE '!', U&\"d!0061t\" UESCAPE '!'",
            "CREATE TABLE s.t (a INT NOT NULL DEFAULT 1 PRIMARY KEY, b TEXT REFERENCES u (x, y), \
             CONSTRAINT k UNIQUE (a, b), FOREIGN KEY (a) REFERENCES u, CHECK (a > 0))",
            "CREATE OR REPLACE VIEW v AS SELECT 1; DROP TABLE IF EXISTS a, s.b CASCADE",
            "ALTER TABLE t ADD COLUMN a INT, DROP COLUMN b, RENAME TO c, RENAME COLUMN d TO e, \
             ALTER COLUMN f SET DATA TYPE INT, ADD CONSTRAINT k UNIQUE (a)",
            "INSERT INTO t (a, b) VALUES (1, DEFAULT), (DEFAULT, DEFAULT) RETURNING a, b",
            "INSERT INTO t DEFAULT VALUES; INSERT INTO t SELECT 1",
            "UPDATE t AS u SET a = 1, b = DEFAULT FROM v, w WHERE a RETURNING a",
            "DELETE FROM t u USING v, w WHERE a RETURNING a",
            "MERGE INTO t AS x USING u ON a = b WHEN MATCHED AND c THEN UPDATE SET a = 1 \
             WHEN NOT MATCHED BY SOURCE THEN DELETE WHEN NOT MATCHED THEN INSERT (a, b) VALUES (1, 2)",
        ] {
            let parsed = ansi::dialect().parse(sql);
            assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
            let root = parsed.syntax();
            assert_eq!(check(&root), Ok(()), "{sql}");
            unseen.retain(|&kind| root.descendants().all(|node| node.kind() != kind));
        }
        assert!(unseen.is_empty(), "no SQL here has a {unseen:?}");
    }
}
