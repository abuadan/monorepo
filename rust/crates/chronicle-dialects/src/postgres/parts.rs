//! What several of Postgres's hooks share: phrases, names with a description of their own, options
//! and the pieces of a statement that more than one has.
//!
//! ```text
//! behavior   = "CASCADE" | "RESTRICT"
//! options    = "(" option { "," option } ")"          option     = label [ value ]
//! parameters = "(" parameter { "," parameter } ")"    parameter  = label { "." label } [ "=" value ]
//! value      = [ "+" | "-" ] number | literal | word
//! attributes = "(" [ attribute { "," attribute } ] ")"   attribute = name data_type
//! ```

use super::words::{word, words};
use crate::ansi::parts::{COMMA, Parsed, RPAREN, eat_any, expected_any, list};
use chronicle_authoring::hook::{FirstWords, LiteralForm, ParserApi, Reported};
use chronicle_authoring::operator_form::{Symbol, Word};
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{Expectation, SyntaxKind};

pub(super) const STAR: Terminal = Terminal::Symbol(Symbol::Star);
pub(super) const EQ: Terminal = Terminal::Symbol(Symbol::Eq);
pub(super) const DOT: Terminal = Terminal::Symbol(Symbol::Dot);
pub(super) const PLUS: Terminal = Terminal::Symbol(Symbol::Plus);
pub(super) const MINUS: Terminal = Terminal::Symbol(Symbol::Minus);

/// A way to begin: the words of `phrase`, in order.
pub(super) fn begins(phrase: &[Terminal]) -> FirstWords {
    let mut words = phrase.iter().filter_map(|terminal| match terminal {
        Terminal::Word(word) => Some(word.clone()),
        Terminal::Symbol(_) | Terminal::Token(_) | Terminal::Literal => None,
    });
    let first: Word = words
        .next()
        .unwrap_or_else(|| unreachable!("`words!` takes one word at least"));
    words.fold(FirstWords::word(first), FirstWords::then)
}

/// Whether the words of `phrase` come next, in order.
pub(super) fn at_phrase(p: &mut ParserApi<'_>, phrase: &[Terminal]) -> Result<bool, Reported> {
    for (place, word) in phrase.iter().enumerate() {
        if !p.at_nth(place, word)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Consume the words of `phrase`, or fail at the first that is not there.
pub(super) fn expect_phrase(p: &mut ParserApi<'_>, phrase: &[Terminal]) -> Parsed {
    phrase.iter().try_for_each(|word| p.expect(word))
}

/// Consume the words of `phrase` if all of them come next, and say whether they did.
pub(super) fn eat_phrase(p: &mut ParserApi<'_>, phrase: &[Terminal]) -> Result<bool, Reported> {
    let found = at_phrase(p, phrase)?;
    if found {
        expect_phrase(p, phrase)?;
    }
    Ok(found)
}

/// Whether one of `choices` comes next.
pub(super) fn at_any(p: &mut ParserApi<'_>, choices: &[Terminal]) -> Result<bool, Reported> {
    for choice in choices {
        if p.at(choice)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `[IF EXISTS]`.
pub(super) fn if_exists(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("IF"))? {
        p.expect(word!("EXISTS"))?;
    }
    Ok(())
}

/// `[IF NOT EXISTS]`.
pub(super) fn if_not_exists(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("IF"))? {
        expect_phrase(p, words!["NOT", "EXISTS"])?;
    }
    Ok(())
}

/// `[CASCADE | RESTRICT]`.
pub(super) fn behavior(p: &mut ParserApi<'_>) -> Parsed {
    eat_any(p, words!["CASCADE", "RESTRICT"])?;
    Ok(())
}

/// What an error calls a name: its position, or in words for an object [`NamePosition`] has none
/// for (a trigger, a role).
#[derive(Debug, Clone, Copy)]
pub(super) enum Called {
    Position(NamePosition),
    Words(&'static str),
}

impl From<NamePosition> for Called {
    fn from(position: NamePosition) -> Self {
        Self::Position(position)
    }
}

impl From<&'static str> for Called {
    fn from(words: &'static str) -> Self {
        Self::Words(words)
    }
}

impl Called {
    /// Fail unless a name comes next, and give the position to read it in. Unlike the parser's own
    /// error, this one never takes a reserved word for the name: in `CREATE POLICY ON t` the name is
    /// missing.
    fn needed(self, p: &mut ParserApi<'_>) -> Result<NamePosition, Reported> {
        let (position, expected) = match self {
            Self::Position(position) => (position, Expectation::Name(position)),
            Self::Words(words) => (NamePosition::Table, Expectation::Named(words.into())),
        };
        if p.at_name_nth(0, position)? {
            return Ok(position);
        }
        Err(p.expected(expected))
    }
}

/// A name that refers to `what`.
pub(super) fn refer(p: &mut ParserApi<'_>, what: impl Into<Called>) -> Parsed {
    let position = what.into().needed(p)?;
    p.name(position)
}

/// A name, possibly qualified, that refers to `what`.
pub(super) fn refer_path(p: &mut ParserApi<'_>, what: impl Into<Called>) -> Parsed {
    let position = what.into().needed(p)?;
    p.name_path(position)
}

/// The name of `what`, which the statement makes.
pub(super) fn define(p: &mut ParserApi<'_>, what: impl Into<Called>) -> Parsed {
    let position = what.into().needed(p)?;
    p.define_name(position)
}

/// The name, possibly qualified, of `what`, which the statement makes.
pub(super) fn define_path(p: &mut ParserApi<'_>, what: impl Into<Called>) -> Parsed {
    let position = what.into().needed(p)?;
    p.define_path(position)
}

/// Where a word that comes next is a name, if it is one of any class but the reserved
/// (`NonReservedWord` of `gram.y`): a word that names only a function or a type is one too.
fn word_position(p: &mut ParserApi<'_>) -> Result<Option<NamePosition>, Reported> {
    for position in [NamePosition::Setting, NamePosition::Function] {
        if p.at_name_nth(0, position)? {
            return Ok(Some(position));
        }
    }
    Ok(None)
}

/// A role, which stays a plain name (D15). Three reserved words stand for one.
pub(super) fn role(p: &mut ParserApi<'_>) -> Parsed {
    if at_any(p, words!["CURRENT_USER", "CURRENT_ROLE", "SESSION_USER"])? {
        return p.wrap(SyntaxKind::NameRef, ParserApi::bump_name);
    }
    refer(p, "a role name")
}

/// `COLLATE collation`, if it comes next.
pub(super) fn collation(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("COLLATE"))? {
        refer_path(p, "a collation name")?;
    }
    Ok(())
}

/// `TABLESPACE name`, if it comes next.
pub(super) fn tablespace(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("TABLESPACE"))? {
        refer(p, "a tablespace name")?;
    }
    Ok(())
}

/// A string. [`ParserApi`] cannot ask for one: a number with a digit separator and a string of bits
/// are read too.
pub(super) fn string(p: &mut ParserApi<'_>) -> Parsed {
    if eat_string(p)? {
        return Ok(());
    }
    if p.at(&Terminal::Literal)? {
        return Err(p.expected(Expectation::Named("a string".into())));
    }
    p.expect(&Terminal::Literal)
}

/// Consume a [`string`] if one comes next, and say whether it did.
pub(super) fn eat_string(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    if p.at_literal(LiteralForm::PlainNumber)? || p.at_literal(LiteralForm::Parameter)? {
        return Ok(false);
    }
    p.eat(&Terminal::Literal)
}

/// Whether a literal or a sign comes next, which begins a number where only a number can stand.
pub(super) fn at_number(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    at_any(p, &[Terminal::Literal, PLUS, MINUS])
}

/// A number with an optional sign.
pub(super) fn signed_number(p: &mut ParserApi<'_>) -> Parsed {
    let _signed = p.eat(&MINUS)? || p.eat(&PLUS)?;
    p.expect_number()
}

/// The value of a setting or an option: a number, a string, a truth value or a word. A word that
/// can be a name is one: the `public` of `SET search_path = public` is a schema.
pub(super) fn value(p: &mut ParserApi<'_>) -> Parsed {
    if at_any(p, &[PLUS, MINUS])? {
        return signed_number(p);
    }
    if eat_any(p, words!["TRUE", "FALSE", "ON", "OFF"])? || p.eat(&Terminal::Literal)? {
        return Ok(());
    }
    if let Some(position) = word_position(p)? {
        return p.name(position);
    }
    Err(p.expected(Expectation::LiteralOrWord))
}

/// The value of an option of `EXPLAIN`, `ANALYZE` or `COPY`: a number, a string or a word, which
/// names nothing (`FORMAT json`).
pub(super) fn option_value(p: &mut ParserApi<'_>) -> Parsed {
    if word_position(p)?.is_some() {
        return label(p);
    }
    value(p)
}

/// The name of an option: any word, which is a keyword here, or a quoted name.
pub(super) fn label(p: &mut ParserApi<'_>) -> Parsed {
    if p.at_name_nth(0, NamePosition::Setting)? && !p.at_bare_word()? {
        return p.bump_name();
    }
    p.bump_keyword()
}

/// `( column {, column} )`, each a reference. Unlike `ansi`'s, an unclosed list says so.
pub(super) fn column_names(p: &mut ParserApi<'_>) -> Parsed {
    p.brackets(|p| list(p, |p| p.name(NamePosition::Column)))
}

/// `( [one {, one}] )`.
pub(super) fn bracketed_list(
    p: &mut ParserApi<'_>,
    one: fn(&mut ParserApi<'_>) -> Parsed,
) -> Parsed {
    p.brackets(|p| {
        if p.at(&RPAREN)? {
            return Ok(());
        }
        list(p, one)
    })
}

/// `( option [value] {, option [value]} )`: the options of `EXPLAIN` and `ANALYZE`. An option is any
/// word but a reserved one, and `ANALYZE` in both its spellings.
pub(super) fn utility_options(p: &mut ParserApi<'_>) -> Parsed {
    let name = |p: &mut ParserApi<'_>| {
        if word_position(p)?.is_some() || at_any(p, words!["ANALYZE", "ANALYSE"])? {
            return label(p);
        }
        Err(p.expected(Expectation::Named("an option".into())))
    };
    options(p, name, option_value)
}

/// `( label [value] {, label [value]} )`: the options of `COPY`, and of [`utility_options`].
pub(super) fn options(
    p: &mut ParserApi<'_>,
    name: fn(&mut ParserApi<'_>) -> Parsed,
    value: fn(&mut ParserApi<'_>) -> Parsed,
) -> Parsed {
    p.brackets(|p| {
        list(p, |p| {
            name(p)?;
            if at_any(p, &[COMMA, RPAREN])? {
                return Ok(());
            }
            value(p)
        })
    })
}

/// `( label [= value] {, label [= value]} )`: storage parameters, and the properties of a type. A
/// value can be a data type: `SUBTYPE = double precision`.
pub(super) fn parameters(p: &mut ParserApi<'_>) -> Parsed {
    p.brackets(|p| {
        list(p, |p| {
            label(p)?;
            while p.eat(&DOT)? {
                label(p)?;
            }
            if !p.eat(&EQ)? {
                return Ok(());
            }
            if !at_any(p, words!["TRUE", "FALSE", "OFF"])? && p.at_data_type()? {
                return p.data_type();
            }
            value(p)
        })
    })
}

/// `WITH ( parameters )`, if it comes next.
pub(super) fn with_parameters(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("WITH"))? {
        parameters(p)?;
    }
    Ok(())
}

/// `name data_type`: a column of a composite type, whose name stands where a column's does, or of
/// `RETURNS TABLE`, whose name is a parameter's.
pub(super) fn attribute(p: &mut ParserApi<'_>, name: NamePosition) -> Parsed {
    p.wrap(SyntaxKind::ColumnDef, |p| {
        p.define_name(name)?;
        p.data_type()
    })
}

/// A clause of a statement: the word it begins with, and what parses the rest.
pub(super) type Clause = (&'static Terminal, fn(&mut ParserApi<'_>) -> Parsed);

/// Parse the clause of `clauses` whose word comes next, after consuming the word, and say whether
/// there was one.
pub(super) fn clause_of(p: &mut ParserApi<'_>, clauses: &[Clause]) -> Result<bool, Reported> {
    for (first, rest) in clauses {
        if p.eat(first)? {
            rest(p)?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// Parse the clause of `clauses` whose word comes next, or fail expecting one of the words.
pub(super) fn expect_clause(p: &mut ParserApi<'_>, clauses: &[Clause]) -> Parsed {
    if clause_of(p, clauses)? {
        return Ok(());
    }
    let words: Vec<Terminal> = clauses.iter().map(|(first, _)| (*first).clone()).collect();
    Err(expected_any(p, &words))
}
