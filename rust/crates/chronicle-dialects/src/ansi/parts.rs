//! What several of `ansi`'s hooks share: terminals, lists, and the pieces of a statement that more
//! than one has.

use chronicle_authoring::hook::{FirstWords, LiteralForm, ParserApi, Reported};
use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{Expectation, Keyword, SyntaxKind};

pub(crate) type Parsed = Result<(), Reported>;

/// A part of a construct that a dialect may read its own way.
pub(crate) type Part = fn(&mut ParserApi<'_>) -> Parsed;

pub(crate) const LPAREN: Terminal = Terminal::Symbol(Symbol::LParen);
pub(crate) const RPAREN: Terminal = Terminal::Symbol(Symbol::RParen);
pub(crate) const COMMA: Terminal = Terminal::Symbol(Symbol::Comma);

/// Fail unless `keyword` comes next, and consume it.
pub(crate) fn expect(p: &mut ParserApi<'_>, keyword: Keyword) -> Parsed {
    p.expect(&keyword.into())
}

/// Consume `keyword` if it comes next, and say whether it did.
pub(crate) fn eat(p: &mut ParserApi<'_>, keyword: Keyword) -> Result<bool, Reported> {
    p.eat(&keyword.into())
}

/// Whether `keyword` comes next.
pub(crate) fn at(p: &mut ParserApi<'_>, keyword: Keyword) -> Result<bool, Reported> {
    p.at(&keyword.into())
}

/// Consume whichever of `choices` comes next, and say whether one did.
pub(crate) fn eat_any(p: &mut ParserApi<'_>, choices: &[Terminal]) -> Result<bool, Reported> {
    for choice in choices {
        if p.eat(choice)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Consume whichever of `choices` comes next, or fail expecting one of them.
pub(crate) fn expect_any(p: &mut ParserApi<'_>, choices: &[Terminal]) -> Parsed {
    if eat_any(p, choices)? {
        return Ok(());
    }
    Err(expected_any(p, choices))
}

/// The error where one of `choices` was needed.
pub(crate) fn expected_any(p: &mut ParserApi<'_>, choices: &[Terminal]) -> Reported {
    p.expected(Expectation::OneOf(choices.into()))
}

/// The error where `what`, which is no terminal, or one of `choices` was needed.
pub(crate) fn expected_either(
    p: &mut ParserApi<'_>,
    what: Expectation,
    choices: &[Terminal],
) -> Reported {
    p.expected(Expectation::Either {
        what: Box::new(what),
        or: choices.into(),
    })
}

/// The ways to begin with each of `starts`, of which there is one at least: an empty array does not
/// compile.
pub(crate) fn any_of<T: Clone, const N: usize>(
    starts: [T; N],
    way: impl Fn(T) -> FirstWords,
) -> FirstWords {
    const { assert!(N > 0, "a hook begins in one way at least") };
    let first = way(starts[0].clone());
    let others = starts.into_iter().skip(1);
    others.fold(first, |ways, start| ways.or(way(start)))
}

/// A string. [`ParserApi`] cannot ask for one: a number with a digit separator and a string of bits
/// are read too.
pub(crate) fn string(p: &mut ParserApi<'_>) -> Parsed {
    if eat_string(p)? {
        return Ok(());
    }
    if p.at(&Terminal::Literal)? {
        return Err(p.expected(Expectation::Named("a string".into())));
    }
    p.expect(&Terminal::Literal)
}

/// Consume a [`string`] if one comes next, and say whether it did.
pub(crate) fn eat_string(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    if p.at_literal(LiteralForm::PlainNumber)? || p.at_literal(LiteralForm::Parameter)? {
        return Ok(false);
    }
    p.eat(&Terminal::Literal)
}

/// One or more of `item`, separated by commas. The first that fails ends the list; a list whose
/// other items should still parse is `ParserApi::items`.
pub(crate) fn list<'p>(
    p: &mut ParserApi<'p>,
    mut item: impl FnMut(&mut ParserApi<'p>) -> Parsed,
) -> Parsed {
    item(p)?;
    while p.eat(&COMMA)? {
        item(p)?;
    }
    Ok(())
}

/// `( column {, column} )`, each a reference.
pub(crate) fn column_names(p: &mut ParserApi<'_>) -> Parsed {
    p.expect(&LPAREN)?;
    list(p, |p| p.name(NamePosition::Column))?;
    p.expect(&RPAREN)
}

/// Whether a list of column names comes next. `( name` begins one but `( SELECT` is a query, so the
/// token after the bracket decides. So does the one after it where a dialect lets `VALUES` be a
/// name: `( VALUES (` is a query.
pub(crate) fn at_column_names(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    let values = p.at_nth(1, &Keyword::Values.into())? && p.at_nth(2, &LPAREN)?;
    Ok(p.at(&LPAREN)? && !values && p.at_name_nth(1, NamePosition::Column)?)
}

/// One name in the node of a path, for a place that takes no qualified name.
pub(crate) fn single_name_path(p: &mut ParserApi<'_>, position: NamePosition) -> Parsed {
    p.wrap(SyntaxKind::Path, |p| p.name(position))
}

/// `WHERE condition`.
pub(crate) fn where_clause(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::WhereClause, |p| {
        expect(p, Keyword::Where)?;
        p.expr()
    })
}
