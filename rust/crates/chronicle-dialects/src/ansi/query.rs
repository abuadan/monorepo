//! Queries: what stands around the terms of one, and the terms `ansi` has.
//!
//! ```text
//! query               = [ with_clause ] set_expression [ order_by ] [ limit | fetch ]
//! with_clause         = "WITH" [ "RECURSIVE" ] cte { "," cte }
//! cte                 = name [ "(" name { "," name } ")" ] "AS" [ [ "NOT" ] "MATERIALIZED" ]
//!                       "(" query ")"
//! query_term          = select | parenthesized_query
//! parenthesized_query = "(" query ")"
//! select              = "SELECT" [ "DISTINCT" | "ALL" ] select_item { "," select_item } clauses
//! select_item         = "*" | path "." "*" | expr [ alias ]
//! ```

use super::parts::{LPAREN, Parsed, Part, at, eat, expect};
use super::word;
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{Expectation, Keyword, SyntaxKind};

/// A whole query: `WITH` before its terms, and `ORDER BY`, `LIMIT` and `FETCH` after them.
///
/// The final clauses are there for a query that ends in brackets, such as `(SELECT 1 UNION SELECT
/// 2) ORDER BY 1`, where they belong to the query and not to a `SELECT`. A bare `SELECT` has
/// already taken its own, so nothing is left here.
#[derive(Debug, Clone, Copy)]
pub struct Query;

impl SyntaxHook for Query {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::With)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::Query)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        query(p, materialized)
    }
}

/// A whole query, where `hint` reads what may stand between the `AS` and the query of a `WITH`.
pub(crate) fn query(p: &mut ParserApi<'_>, hint: Part) -> Parsed {
    p.wrap(SyntaxKind::Query, |p| {
        if at(p, Keyword::With)? {
            with_clause(p, hint)?;
        }
        p.query_body()?;
        // Whichever clause of each kind the dialect lists: its own, or `ansi`'s.
        p.clause_of(SyntaxKind::OrderByClause)?;
        // `LIMIT` refuses a `FETCH` after it, which is then still read.
        p.clause_of(SyntaxKind::LimitClause)?;
        p.clause_of(SyntaxKind::FetchClause)?;
        Ok(())
    })
}

fn with_clause(p: &mut ParserApi<'_>, hint: Part) -> Parsed {
    p.wrap(SyntaxKind::WithClause, |p| {
        expect(p, Keyword::With)?;
        eat(p, Keyword::Recursive)?;
        super::parts::list(p, |p| common_table_expression(p, hint))
    })
}

/// `[NOT] MATERIALIZED` is a hint, a keyword here whether or not the dialect reserves it.
fn materialized(p: &mut ParserApi<'_>) -> Parsed {
    let materialized = Terminal::Word(word!("MATERIALIZED"));
    if at(p, Keyword::Not)? && p.at_nth(1, &materialized)? {
        expect(p, Keyword::Not)?;
    }
    p.eat(&materialized)?;
    Ok(())
}

fn common_table_expression(p: &mut ParserApi<'_>, hint: Part) -> Parsed {
    p.wrap(SyntaxKind::CommonTableExpression, |p| {
        p.define_name(NamePosition::CteName)?;
        if p.at(&LPAREN)? {
            p.wrap(SyntaxKind::CteColumnList, |p| {
                p.brackets(|p| super::parts::list(p, |p| p.define_name(NamePosition::Column)))
            })?;
        }
        expect(p, Keyword::As)?;
        hint(p)?;
        bracketed_query(p, SyntaxKind::ParenthesizedQuery)
    })
}

/// `( query )` in a node of `kind`.
pub(super) fn bracketed_query(p: &mut ParserApi<'_>, kind: SyntaxKind) -> Parsed {
    p.wrap(kind, |p| p.brackets(ParserApi::query))
}

/// `( query )` as an operand of a set operator or a whole statement. It is the same node in `FROM`
/// ([`DerivedTable`](super::DerivedTable)) and as the body of a `WITH` query; the parent gives it
/// meaning.
#[derive(Debug, Clone, Copy)]
pub struct ParenthesizedQuery;

impl SyntaxHook for ParenthesizedQuery {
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

/// `SELECT`: the select list and the clauses of the slot set it owns, from `FROM` to `FETCH`. A
/// dialect adds one with `.clause::<ansi::Select>(Qualify, After(ansi::Having))`.
///
/// Each item and each clause is parsed under recovery, so a mistake in one is reported and skipped
/// and the rest of the `SELECT` still parses.
#[derive(Debug, Clone, Copy)]
pub struct Select;

impl SyntaxHook for Select {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Select)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::Select)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        select(p, |p| p.name_path(NamePosition::Table))
    }
}

/// `SELECT`, where `starred` reads the name before the `.*` of an item, and the clauses are those of
/// the slot set the calling hook owns.
pub(crate) fn select(p: &mut ParserApi<'_>, starred: fn(&mut ParserApi<'_>) -> Parsed) -> Parsed {
    p.wrap(SyntaxKind::Select, |p| {
        expect(p, Keyword::Select)?;
        if !eat(p, Keyword::Distinct)? {
            eat(p, Keyword::All)?;
        }
        p.wrap(SyntaxKind::SelectList, |p| {
            p.items(|p| select_item(p, starred))
        })?;
        p.clauses()
    })
}

const STAR: Terminal = Terminal::Symbol(Symbol::Star);
const DOT: Terminal = Terminal::Symbol(Symbol::Dot);

fn select_item(p: &mut ParserApi<'_>, starred: fn(&mut ParserApi<'_>) -> Parsed) -> Parsed {
    p.wrap(SyntaxKind::SelectItem, |p| {
        let starts_expression = p.at_expr()?;
        // A form a dialect declares (`* EXCEPT (a)`) wins over the bare `*`.
        if !starts_expression && p.eat(&STAR)? {
            return Ok(());
        }
        if p.at_path_then(NamePosition::Table, &[DOT, STAR])? {
            return p.wrap(SyntaxKind::QualifiedStar, |p| {
                starred(p)?;
                p.expect(&DOT)?;
                p.expect(&STAR)
            });
        }
        if starts_expression {
            p.expr()?;
            return p.alias();
        }
        Err(p.expected_with_help(
            Expectation::SelectItem,
            "In SQL, the SELECT list supplies values to return, commonly column references or expressions; a nested SELECT may also appear as an item.",
        ))
    })
}
