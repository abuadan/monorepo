//! The tables of a `FROM`.
//!
//! ```text
//! tables          = table_reference { "," table_reference | join }
//! join            = a form or a hook of the dialect
//! table_reference = ( table_source | path ) [ alias ]
//! table_source    = a form or a hook of the dialect: a subquery, or a token such as "@stage"
//! ```
//!
//! Each table and each join is parsed under a recovery guard, as a select item is, so a mistake in
//! one is reported and skipped and the next table or join still parses.

use super::{engine, name, query};
use crate::parser::{Parser, Recover};
use crate::{Expectation, NamePosition, ParseError};
use chronicle_syntax::SyntaxKind;

/// The tables and joins of a `FROM`, after its word.
pub(super) fn parse_tables(parser: &mut Parser<'_>) {
    parse_table(parser);
    // More tables, comma-separated or joined, in the order written.
    loop {
        if parser.eat_kind(SyntaxKind::Comma) {
            parse_table(parser);
        } else if engine::at_partial_join(parser) {
            // `Clause` recovery always skips the join's first word, so the loop advances.
            parser.guard_item(
                Recover::Clause,
                at_next_table,
                query::at_clause_boundary,
                engine::parse_join,
            );
        } else {
            break;
        }
    }
}

fn parse_table(parser: &mut Parser<'_>) {
    parser.guard_item(
        Recover::Item,
        at_next_table,
        query::at_clause_boundary,
        parse_table_reference,
    );
}

/// Whether the next tokens separate a table or a join in `FROM` from the next one.
fn at_next_table(parser: &Parser<'_>) -> bool {
    parser.at_kind(SyntaxKind::Comma) || engine::at_join(parser)
}

/// Whether a table can begin at the next tokens.
pub(super) fn at_table_reference(parser: &Parser<'_>) -> bool {
    parser.at_name(0, NamePosition::Table) || engine::at_table_source(parser)
}

/// One table in `FROM`, with its alias: a name, or a form of the dialect such as a subquery.
pub(super) fn parse_table_reference(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.begin_table();
    parser.start(SyntaxKind::TableReference);
    // A form the dialect declares wins over a name, but only if it matches in full.
    if !engine::parse_table_source(parser)? {
        if !parser.at_name(0, NamePosition::Table) {
            return Err(parser.error(Expectation::TableReference));
        }
        name::parse_path(parser, NamePosition::Table)?;
    }
    name::parse_opt_alias(parser, name::Aliased::Table)?;
    parser.finish();
    Ok(())
}
