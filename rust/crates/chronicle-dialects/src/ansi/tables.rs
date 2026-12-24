//! What a `FROM` holds besides names: subqueries and joins.
//!
//! ```text
//! derived_table = "(" query ")"
//! join          = [ "NATURAL" ] [ kind ] "JOIN" table [ "ON" expr | "USING" "(" names ")" ]
//! kind          = "INNER" | ( "LEFT" | "RIGHT" | "FULL" ) [ "OUTER" ] | "CROSS"
//! ```

use super::parts::{Parsed, at, column_names, eat, expect, expected_any};
use super::query::bracketed_query;
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::spec::Terminal;
use chronicle_authoring::{Keyword, SyntaxKind};

/// A subquery in `FROM`: `( query )`. The engine reads the alias after it.
#[derive(Debug, Clone, Copy)]
pub struct DerivedTable;

impl SyntaxHook for DerivedTable {
    fn first_words(&self) -> FirstWords {
        FirstWords::symbol(Symbol::LParen)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::ParenthesizedQuery)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        bracketed_query(p, SyntaxKind::ParenthesizedQuery)
    }
}

/// A join, with its table and its condition.
#[derive(Debug, Clone, Copy)]
pub struct Join;

/// The kinds that can be `OUTER`.
const OUTER_KINDS: [Keyword; 3] = [Keyword::Left, Keyword::Right, Keyword::Full];

impl SyntaxHook for Join {
    fn first_words(&self) -> FirstWords {
        use Keyword as K;
        let natural = |next: K| FirstWords::word(K::Natural).then(next);
        let mut ways = FirstWords::word(K::Join)
            .or(FirstWords::word(K::Inner).then(K::Join))
            .or(FirstWords::word(K::Cross).then(K::Join))
            .or(natural(K::Join))
            .or(natural(K::Inner))
            .or(natural(K::Cross));
        for kind in OUTER_KINDS {
            ways = ways
                .or(FirstWords::word(kind).then(K::Join))
                .or(FirstWords::word(kind).then(K::Outer))
                .or(natural(kind));
        }
        ways
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::JoinClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::JoinClause, |p| {
            eat(p, Keyword::Natural)?;
            kind(p)?;
            joined_table(p)?;
            condition(p)?;
            Ok(())
        })
    }
}

/// Whether a join that can have a condition needs one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JoinCondition {
    Needed,
    Optional,
}

/// A join whose condition its kind decides: `NATURAL` and `CROSS`, which exclude each other, have
/// none, and every other join has one or, where it is optional, may have one.
pub(crate) fn strict_join(p: &mut ParserApi<'_>, needs: JoinCondition) -> Parsed {
    p.wrap(SyntaxKind::JoinClause, |p| {
        let natural = eat(p, Keyword::Natural)?;
        if natural && at(p, Keyword::Cross)? {
            let kinds = [Keyword::Join, Keyword::Inner]
                .into_iter()
                .chain(OUTER_KINDS);
            return Err(expected_any(
                p,
                &kinds.map(Terminal::from).collect::<Vec<_>>(),
            ));
        }
        let cross = at(p, Keyword::Cross)?;
        kind(p)?;
        joined_table(p)?;
        if natural || cross || condition(p)? || needs == JoinCondition::Optional {
            return Ok(());
        }
        Err(expected_any(
            p,
            &[Keyword::On.into(), Keyword::Using.into()],
        ))
    })
}

fn joined_table(p: &mut ParserApi<'_>) -> Parsed {
    expect(p, Keyword::Join)?;
    p.table_reference()
}

/// The condition of a join, if one comes next; says whether it did.
fn condition(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    if at(p, Keyword::On)? {
        p.wrap(SyntaxKind::JoinOn, |p| {
            expect(p, Keyword::On)?;
            p.expr()
        })?;
        return Ok(true);
    }
    if at(p, Keyword::Using)? {
        p.wrap(SyntaxKind::JoinUsing, |p| {
            expect(p, Keyword::Using)?;
            column_names(p)
        })?;
        return Ok(true);
    }
    Ok(false)
}

fn kind(p: &mut ParserApi<'_>) -> Parsed {
    if eat(p, Keyword::Inner)? || eat(p, Keyword::Cross)? {
        return Ok(());
    }
    for kind in OUTER_KINDS {
        if eat(p, kind)? {
            eat(p, Keyword::Outer)?;
            break;
        }
    }
    Ok(())
}
