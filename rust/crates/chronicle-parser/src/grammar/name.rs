//! Names, paths and aliases.
//!
//! ```text
//! path     = name_ref { "." name_ref }
//! name_ref = identifier                       a name that refers to something (a column, a table)
//! name     = identifier                       a name that defines something (an alias, a CTE)
//! alias    = [ alias_word ] name                the word is the dialect's
//! data_type = path [ "(" literal { "," literal } ")" ]
//! ```
//!
//! The two node kinds for a name keep semantic code simple: every `NameRef` is a use to resolve and
//! every `Name` is a definition to record, wherever it appears. A bare alias (without the word) is
//! stricter than a name: a word the dialect reserves is the next clause or join, not an alias.

use super::engine;
use crate::CheckedContent;
use crate::error::Delimiter;
use crate::operator_form::Symbol;
use crate::parser::{Parser, is_length, is_literal, is_number, is_string};
use crate::spec::{NameRole, NameShape, NameSpec};
use crate::unicode::{DEFAULT_ESCAPE, UnicodeLiteral, unicode_escape_character};
use crate::{Expectation, NamePosition, ParseError, ParseErrorKind};
use chronicle_language::TypeForm;
use chronicle_lexer::{Shape, StringQuoting, TextRange, Token, TokenKind, string_parts};
use chronicle_syntax::SyntaxKind;

/// One or more names joined by dots, each a `NameRef`, inside a `Path`.
pub(super) fn parse_path(
    parser: &mut Parser<'_>,
    position: NamePosition,
) -> Result<(), ParseError> {
    parse_names(parser, SyntaxKind::NameRef, position)
}

/// Like [`parse_path`], but each segment defines something: a `Path` of `Name`s, as in the table a
/// `CREATE TABLE` makes.
pub(super) fn parse_defined_path(
    parser: &mut Parser<'_>,
    position: NamePosition,
) -> Result<(), ParseError> {
    parse_names(parser, SyntaxKind::Name, position)
}

fn parse_names(
    parser: &mut Parser<'_>,
    kind: SyntaxKind,
    position: NamePosition,
) -> Result<(), ParseError> {
    parser.start(SyntaxKind::Path);
    parse_name_node(parser, kind, position)?;
    // The dot of `t.*` is the caller's.
    while parser.at_kind(SyntaxKind::Dot) && !at_dot_star(parser) {
        let dot = parser.next_span();
        parser.eat_kind(SyntaxKind::Dot);
        if !parser.peek().is_some_and(|token| parser.is_name(token)) {
            return Err(name_after_dot_error(parser, dot, position));
        }
        parse_name_node(parser, kind, position)?;
    }
    parser.finish();
    Ok(())
}

fn at_dot_star(parser: &Parser<'_>) -> bool {
    at_symbol_text(parser, 1, Symbol::Star.text())
}

/// The error where no name follows `dot`. A reserved word directly after it was meant as the name
/// and must be quoted (`t.order`); one further on is what follows the missing name (`t. FROM`).
fn name_after_dot_error(parser: &Parser<'_>, dot: TextRange, position: NamePosition) -> ParseError {
    if parser.next_span().start() == dot.end() {
        let error = parser.name_error(position);
        if matches!(error.kind(), ParseErrorKind::ReservedWordAsName { .. }) {
            return error;
        }
    }
    parser.error(Expectation::NameAfterDot)
}

/// A name that refers to something.
pub(super) fn parse_name_ref(
    parser: &mut Parser<'_>,
    position: NamePosition,
) -> Result<(), ParseError> {
    parse_name_node(parser, SyntaxKind::NameRef, position)
}

/// A name that defines something.
pub(super) fn parse_name(
    parser: &mut Parser<'_>,
    position: NamePosition,
) -> Result<(), ParseError> {
    parse_name_node(parser, SyntaxKind::Name, position)
}

fn parse_name_node(
    parser: &mut Parser<'_>,
    kind: SyntaxKind,
    position: NamePosition,
) -> Result<(), ParseError> {
    // Checked before the node starts, so a missing name leaves no empty node in the tree.
    if !parser.peek().is_some_and(|token| parser.is_name(token)) {
        return Err(parser.name_error(position));
    }
    let token = parser.peek();
    parser.start(kind);
    parser.bump_name();
    if let Some(token) = token {
        unicode_escapes(parser, token);
    }
    parser.finish();
    Ok(())
}

/// A literal token, checked against the content its prefix declared, with the `UESCAPE` clause
/// that may follow a `U&` string.
pub(super) fn bump_literal(parser: &mut Parser<'_>) {
    if let Some(token) = parser.peek()
        && parser.eat_fixed()
    {
        check_content(parser, token);
        unicode_escapes(parser, token);
    }
}

/// A string whose prefix declared hex or bit content (`X'0F'`) holds only those digits, in every
/// part and with no quote written twice. The check reads the content kind from the token's shape,
/// never the prefix's spelling, and reports one error over the whole string.
fn check_content(parser: &mut Parser<'_>, literal: Token<'_>) {
    let Shape::String(shape) = literal.shape() else {
        return;
    };
    let Some(content) = CheckedContent::of(shape.content()) else {
        return;
    };
    let is_digit: fn(char) -> bool = match content {
        CheckedContent::Hex => |ch| ch.is_ascii_hexdigit(),
        CheckedContent::Bits => |ch| matches!(ch, '0' | '1'),
    };
    let StringQuoting::Quoted { .. } = shape.quoting() else {
        return;
    };
    let Some(parts) = string_parts(literal.text, shape, parser.syntax().lexical()) else {
        return;
    };
    let valid = parts.into_iter().all(|part| {
        // A part is quoted: drop the quotes on each side.
        let body = &literal.text[usize::from(part.start()) + 1..usize::from(part.end()) - 1];
        body.chars().all(is_digit)
    });
    if !valid {
        parser.report(ParseError::invalid_string_content(content, literal.span));
    }
}

/// After a string or name whose prefix declared Unicode escapes, `U&'..'` or `U&".."` in `ansi`
/// (SQL:2023 5.2 SR14–23, 5.3 SR3): an optional clause naming its escape character, begun by the
/// dialect's word for it (`UESCAPE`), then a check of every escape, reported at the bad one. The content kind is read from the token's
/// shape, never the prefix's spelling.
///
/// ```text
/// unicode_literal = unicode-escapes-string-or-name [ unicode_escape_word string ]
/// ```
fn unicode_escapes(parser: &mut Parser<'_>, literal: Token<'_>) {
    let unicode = match literal.shape() {
        Shape::QuotedIdentifier(_) => UnicodeLiteral::identifier(literal.text, literal.shape()),
        Shape::String(_) => {
            UnicodeLiteral::string(literal.text, literal.shape(), parser.syntax().lexical())
        }
        Shape::Plain
        | Shape::Number(_)
        | Shape::Parameter(_)
        | Shape::PrefixedWord(_)
        | Shape::Unterminated(_) => None,
    };
    let Some(unicode) = unicode else {
        return;
    };
    let mut escape = DEFAULT_ESCAPE;
    let word = parser.syntax().structure().unicode_escape_word.as_ref();
    if word.is_some_and(|word| parser.nth_is_word(0, word.text())) {
        parser.start(SyntaxKind::UescapeClause);
        parser.bump_as(SyntaxKind::Keyword);
        let value = parser.peek().filter(|token| is_string(*token));
        let Some(value) = value else {
            let error = parser.error(Expectation::Literal);
            parser.report(error);
            parser.finish();
            return;
        };
        parser.eat_fixed();
        parser.finish();
        match unicode_escape_character(value.text) {
            Ok(character) => escape = character,
            Err(error) => {
                parser.report(ParseError::invalid_unicode_escape(error, value.span));
                return;
            }
        }
    }
    if let Err(invalid) = unicode.decode(escape) {
        let span = invalid.range() + literal.span.start();
        parser.report(ParseError::invalid_unicode_escape(invalid.error(), span));
    }
}

/// An optional alias: a name after the dialect's alias word (`AS`), or a bare name that cannot be mistaken for something else.
pub(super) fn parse_opt_alias(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    let word = parser.syntax().structure().alias_word.as_ref();
    let has_word = word.is_some_and(|word| parser.nth_is_word(0, word.text()));
    if !has_word
        && !parser.peek().is_some_and(|token| {
            parser.is_bare_alias(token)
                && !engine::at_query_clause(parser)
                && !engine::at_join(parser)
        })
    {
        return Ok(());
    }
    parser.start(SyntaxKind::Alias);
    if has_word {
        parser.bump_keyword();
    }
    parse_name(parser, NamePosition::Alias)?;
    parser.finish();
    Ok(())
}

/// A data type: a spelling the dialect's type catalog knows, or else a (possibly qualified) type
/// name. Catalog spellings can have several words (`DOUBLE PRECISION`) and are matched longest
/// first; their words are `Keyword` tokens, since a known type is not a reference to resolve.
///
/// ```text
/// data_type = catalog_type | path [ "(" literal {"," literal} ")" ]
/// catalog_type = words [ "(" number ["," number] ")" ]         Fixed, Decimal, Text
///              | "ARRAY" [ "<" data_type ">" ]                 Array
///              | "STRUCT" [ "<" field {"," field} ">" ]        Struct
/// field = [ name ] data_type
/// ```
pub(super) fn parse_data_type(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    let start = parser.checkpoint();
    parse_base_type(parser)?;
    let mut wraps = 0;
    let result = array_brackets(parser, start, &mut wraps);
    parser.leave_nesting_by(wraps);
    result
}

/// `T[]` and `T[3]` wrap the type before them, once per pair of brackets. Each pair is one level
/// deeper in the tree, though the parse is a loop, so each counts against the nesting limit;
/// `wraps` says how many levels to give back.
fn array_brackets(
    parser: &mut Parser<'_>,
    start: usize,
    wraps: &mut usize,
) -> Result<(), ParseError> {
    while at_symbol_text(parser, 0, "[") {
        parser.enter_nesting()?;
        *wraps += 1;
        parser.eat_fixed(); // the `[`
        parser.eat_kind(SyntaxKind::Number);
        if !engine::eat_symbol(parser, "]") {
            return Err(parser.error(Expectation::Symbol(Symbol::RBracket)));
        }
        parser.start_at(start, SyntaxKind::DataType);
    }
    Ok(())
}

fn parse_base_type(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.nested(|parser| {
        parser.start(SyntaxKind::DataType);
        match longest_type_at(parser, 0) {
            Some((form, len)) => {
                for _ in 0..len {
                    parser.bump_as(SyntaxKind::Keyword);
                }
                match form {
                    TypeForm::Fixed(_) | TypeForm::Decimal | TypeForm::Text => {
                        parse_size_args(parser, SizeArgs::OneOrTwoNumbers)?;
                    }
                    TypeForm::Array => {
                        if at_symbol_text(parser, 0, "<") {
                            parse_angle(parser, parse_data_type)?;
                        }
                    }
                    TypeForm::Struct => {
                        if at_symbol_text(parser, 0, "<") {
                            parse_angle(parser, parse_struct_fields)?;
                        }
                    }
                }
            }
            None => {
                parse_path(parser, NamePosition::DataType)?;
                parse_size_args(parser, SizeArgs::AnyLiterals)?;
            }
        }
        parser.finish();
        Ok(())
    })
}

/// Whether a type begins where one is optional: a catalog spelling, or a name a clause would not
/// claim (`a PRIMARY KEY` has no type, because `PRIMARY` is reserved).
pub(super) fn at_data_type(parser: &Parser<'_>) -> bool {
    longest_type_at(parser, 0).is_some()
        || parser
            .peek()
            .is_some_and(|token| parser.is_bare_alias(token))
}

/// The form and word count of the longest catalog spelling at token `offset`.
fn longest_type_at(parser: &Parser<'_>, offset: usize) -> Option<(TypeForm, usize)> {
    parser
        .syntax()
        .type_spellings()
        .iter()
        .filter(|spec| {
            spec.words
                .iter()
                .enumerate()
                .all(|(index, word)| parser.nth_is_word(offset + index, word.text()))
        })
        .max_by_key(|spec| spec.words.len())
        .map(|spec| (spec.form.clone(), spec.words.len()))
}

fn at_symbol_text(parser: &Parser<'_>, offset: usize, text: &str) -> bool {
    parser.nth(offset).is_some_and(|token| {
        token.kind() != TokenKind::Word
            && !crate::parser::is_quoted_or_literal(token)
            && token.text == text
    })
}

/// What the brackets after a type may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SizeArgs {
    /// A type of the dialect's catalog. How many of the two the type has, and how large they may
    /// be, is not known here.
    OneOrTwoNumbers,
    /// A type only its database knows: `geometry('POINT', 4326)`.
    AnyLiterals,
}

impl SizeArgs {
    fn accepts(self, token: Token<'_>) -> bool {
        // A number, or a large-object length (`BLOB(10K)`).
        is_number(token)
            || is_length(token)
            || match self {
                Self::OneOrTwoNumbers => false,
                Self::AnyLiterals => is_literal(token),
            }
    }

    fn max(self) -> usize {
        match self {
            Self::OneOrTwoNumbers => 2,
            Self::AnyLiterals => usize::MAX,
        }
    }
}

/// `( size {, size} )`, if the next token opens one.
fn parse_size_args(parser: &mut Parser<'_>, args: SizeArgs) -> Result<(), ParseError> {
    if !parser.at_kind(SyntaxKind::LParen) {
        return Ok(());
    }
    parser.delimited(Delimiter::Parenthesis, |parser| {
        for after in (0..args.max()).rev() {
            if !parser.peek().is_some_and(|token| args.accepts(token)) {
                return Err(parser.error(Expectation::TypeSize));
            }
            bump_literal(parser);
            // The comma after the last size there may be is left, where a `)` belongs.
            if after == 0 || !parser.eat_kind(SyntaxKind::Comma) {
                break;
            }
        }
        Ok(())
    })
}

/// `< inner >`.
fn parse_angle(
    parser: &mut Parser<'_>,
    inner: fn(&mut Parser<'_>) -> Result<(), ParseError>,
) -> Result<(), ParseError> {
    parser.eat_fixed(); // the `<`
    inner(parser)?;
    if !engine::eat_symbol(parser, ">") {
        return Err(parser.error(Expectation::Symbol(Symbol::Gt)));
    }
    Ok(())
}

/// `field {, field}`, where a field is `[name] data_type`. A field is named when a name is followed
/// by another name; a multi-word catalog type (`DOUBLE PRECISION`) is not a name and a type.
fn parse_struct_fields(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    loop {
        let multi_word = longest_type_at(parser, 0).is_some_and(|(_, len)| len > 1);
        let named = !multi_word
            && parser.nth(0).is_some_and(|token| parser.is_name(token))
            && parser.nth(1).is_some_and(|token| parser.is_name(token));
        if named {
            parse_name(parser, NamePosition::Column)?;
        }
        parse_data_type(parser)?;
        if !parser.eat_kind(SyntaxKind::Comma) {
            return Ok(());
        }
    }
}

/// A name rule from a dialect spec: one name or a path, as a use or a definition.
pub(super) fn parse_spec(parser: &mut Parser<'_>, spec: NameSpec) -> Result<(), ParseError> {
    match (spec.shape, spec.role) {
        (NameShape::Single, NameRole::Use) => parse_name_ref(parser, spec.position),
        (NameShape::Single, NameRole::Define) => parse_name(parser, spec.position),
        (NameShape::Path, NameRole::Use) => parse_path(parser, spec.position),
        (NameShape::Path, NameRole::Define) => parse_defined_path(parser, spec.position),
    }
}
