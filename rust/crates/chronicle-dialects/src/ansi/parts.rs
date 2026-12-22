//! What several of `ansi`'s hooks share: terminals, lists, and the pieces of a statement that more
//! than one has.

use chronicle_authoring::hook::{ParserApi, Reported};
use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{Expectation, Keyword, SyntaxKind};

pub(super) type Parsed = Result<(), Reported>;

pub(super) const LPAREN: Terminal = Terminal::Symbol(Symbol::LParen);
pub(super) const RPAREN: Terminal = Terminal::Symbol(Symbol::RParen);
pub(super) const COMMA: Terminal = Terminal::Symbol(Symbol::Comma);

/// Fail unless `keyword` comes next, and consume it.
pub(super) fn expect(p: &mut ParserApi<'_>, keyword: Keyword) -> Parsed {
    p.expect(&keyword.into())
}

/// Consume `keyword` if it comes next, and say whether it did.
pub(super) fn eat(p: &mut ParserApi<'_>, keyword: Keyword) -> Result<bool, Reported> {
    p.eat(&keyword.into())
}

/// Whether `keyword` comes next.
pub(super) fn at(p: &mut ParserApi<'_>, keyword: Keyword) -> Result<bool, Reported> {
    p.at(&keyword.into())
}

/// Consume whichever of `choices` comes next, and say whether one did.
pub(super) fn eat_any(p: &mut ParserApi<'_>, choices: &[Terminal]) -> Result<bool, Reported> {
    for choice in choices {
        if p.eat(choice)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Consume whichever of `choices` comes next, or fail expecting one of them.
pub(super) fn expect_any(p: &mut ParserApi<'_>, choices: &[Terminal]) -> Parsed {
    if eat_any(p, choices)? {
        return Ok(());
    }
    Err(expected_any(p, choices))
}

/// The error where one of `choices` was needed.
pub(super) fn expected_any(p: &mut ParserApi<'_>, choices: &[Terminal]) -> Reported {
    p.expected(Expectation::OneOf(choices.into()))
}

/// One or more of `item`, separated by commas. The first that fails ends the list; a list whose
/// other items should still parse is `ParserApi::items`.
pub(super) fn list<'p>(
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
pub(super) fn column_names(p: &mut ParserApi<'_>) -> Parsed {
    p.expect(&LPAREN)?;
    list(p, |p| p.name(NamePosition::Column))?;
    p.expect(&RPAREN)
}

/// Whether a list of column names comes next. `( name` begins one but `( SELECT` is a query, so the
/// token after the bracket decides.
pub(super) fn at_column_names(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    Ok(p.at(&LPAREN)? && p.at_name_nth(1)?)
}

/// `WHERE condition`.
pub(super) fn where_clause(p: &mut ParserApi<'_>) -> Parsed {
    p.wrap(SyntaxKind::WhereClause, |p| {
        expect(p, Keyword::Where)?;
        p.expr()
    })
}
