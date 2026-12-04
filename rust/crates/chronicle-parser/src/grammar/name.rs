//! Names, paths and aliases.
//!
//! ```text
//! path     = name_ref { "." name_ref }
//! name_ref = identifier                       a name that refers to something (a column, a table)
//! name     = identifier                       a name that defines something (an alias, a CTE)
//! alias    = [ "AS" ] name
//! data_type = path [ "(" number { "," number } ")" ]
//! ```
//!
//! The two node kinds for a name keep semantic code simple: every `NameRef` is a use to resolve and
//! every `Name` is a definition to record, wherever it appears. A bare alias (without `AS`) is
//! stricter than a name: a word the dialect reserves is the next clause or join, not an alias.

use super::engine;
use crate::error::Delimiter;
use crate::keywords::Keyword;
use crate::parser::Parser;
use crate::{Expectation, NamePosition, ParseError};
use chronicle_dialect::spec::{NameRole, NameShape, NameSpec};
use chronicle_syntax::SyntaxKind;

/// One or more names joined by dots, each a `NameRef`, inside a `Path`.
pub(super) fn parse_path(
    parser: &mut Parser<'_>,
    position: NamePosition,
) -> Result<(), ParseError> {
    parser.start(SyntaxKind::Path);
    parse_name_ref(parser, position)?;
    // A dot only continues the path when a name follows, so `t.*` leaves the dot to the caller.
    while parser.at_kind(SyntaxKind::Dot)
        && parser.nth(1).is_some_and(|token| parser.is_name(token))
    {
        parser.bump();
        parse_name_ref(parser, position)?;
    }
    parser.finish();
    Ok(())
}

/// Like [`parse_path`], but each segment defines something: a `Path` of `Name`s, as in the table a
/// `CREATE TABLE` makes.
pub(super) fn parse_defined_path(
    parser: &mut Parser<'_>,
    position: NamePosition,
) -> Result<(), ParseError> {
    parser.start(SyntaxKind::Path);
    parse_name(parser, position)?;
    while parser.at_kind(SyntaxKind::Dot)
        && parser.nth(1).is_some_and(|token| parser.is_name(token))
    {
        parser.bump();
        parse_name(parser, position)?;
    }
    parser.finish();
    Ok(())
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
    parser.start(kind);
    parser.bump_name();
    parser.finish();
    Ok(())
}

/// An optional alias: `AS name`, or a bare name that cannot be mistaken for something else.
pub(super) fn parse_opt_alias(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    let has_as = parser.at_keyword(Keyword::As);
    if !has_as
        && !parser.peek().is_some_and(|token| {
            parser.is_bare_alias(token)
                && !engine::at_select_clause(parser)
                && !engine::at_join(parser)
        })
    {
        return Ok(());
    }
    parser.start(SyntaxKind::Alias);
    if has_as {
        parser.bump();
    }
    parse_name(parser, NamePosition::Alias)?;
    parser.finish();
    Ok(())
}

/// A data type: a (possibly qualified) type name and optional size arguments, `numeric(10, 2)`.
/// Multi-word type names (`double precision`) arrive with the type catalog.
pub(super) fn parse_data_type(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.start(SyntaxKind::DataType);
    parse_path(parser, NamePosition::DataType)?;
    if parser.at_kind(SyntaxKind::LParen) {
        parser.delimited(Delimiter::Parenthesis, |parser| {
            loop {
                if !parser.peek().is_some_and(crate::parser::is_literal) {
                    return Err(parser.error(Expectation::TypeSize));
                }
                parser.bump();
                if !parser.at_kind(SyntaxKind::Comma) {
                    return Ok(());
                }
                parser.bump();
            }
        })?;
    }
    parser.finish();
    Ok(())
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
