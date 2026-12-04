//! Public entry point for the Chronicle SQL parsing prototype.
//!
//! A dialect is built from this crate alone. This one adds a `QUALIFY` clause, a `@stage` table
//! source and a `|>` operator level, and parses with them:
//!
//! ```
//! use chronicle::operator_form::{Symbol, Word};
//! use chronicle::{name, node_name};
//! use chronicle::operators::{Assoc, Level, LevelPlacement, Operator};
//! use chronicle::names::StandardLevel;
//! use chronicle::spec::{self, Anchor, ClauseSpec, CoreClause, NodeRef, Role, SourceSpec};
//! use chronicle::{Dialect, parse};
//!
//! let acme = Dialect::builder("acme")
//!     .reserve([Word::other("QUALIFY")])
//!     .token_form(name!("stage"), '@')
//!     .table_source(SourceSpec::new(
//!         name!("stage_reference"),
//!         NodeRef::Private(node_name!("StageReference")),
//!         spec::token(name!("stage")),
//!     ))
//!     .select_clause(ClauseSpec::new(
//!         name!("qualify"),
//!         Anchor::After(CoreClause::Having.into()),
//!         NodeRef::Role(Role::WindowFilter),
//!         spec::seq([spec::word(Word::other("QUALIFY")), spec::expr()]),
//!     ))
//!     .operator_level(
//!         Level::new(name!("pipe"), Assoc::Left, [Operator::infix(Symbol::PipeForward)]),
//!         LevelPlacement::LooserThan(StandardLevel::Additive.into()),
//!     )
//!     .build()?;
//!
//! let parsed = parse("SELECT a FROM @stage QUALIFY a > 1", &acme).map_err(|e| e.to_string())?;
//! assert!(parsed.errors().is_empty());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

// Library code must not panic on caller-controlled input (plan-implementation.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

/// The vocabulary for describing a dialect's syntax: [`spec`] (rules, clauses, sources, roles) and
/// [`operators`] (levels and operators). See [`Dialect::builder`].
pub use chronicle_ast as ast;
pub use chronicle_lexer::{
    LexError, LexErrorKind, Lexer, RawKind, RawToken, SourceText, SourceTooLarge, TextRange,
    TextSize, Token, TokenClassification, TokenKind,
};
pub use chronicle_parser::{
    Delimiter, Dialect, DialectBuilder, DialectError, EmptyErrorList, ErrorCode, Event,
    Expectation, FoundToken, Help, Input, KeywordClass, NamePosition, Parse, ParseError,
    ParseErrorKind, ParseErrors, RelatedKind, RowanSink, TreeSink, UnknownDialect, build_tree,
    parse, parse_events, parse_events_with_recovery, parse_with_recovery,
};
pub use chronicle_parser::{name, names, node_name, operator_form, operators, spec};
pub use chronicle_source::{
    FileId, LineCol, LineIndex, SourceFile, SourceMap, SourceMapError, Span, Utf16LineCol,
};
pub use chronicle_syntax::{GreenNode, Sql, SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};

/// One line per error, `file:line:column: code: message`, for scripts and terminals that want no
/// source excerpt. Positions come from a [`LineIndex`]; the column counts UTF-8 bytes, like the
/// spans themselves, and both are one-based.
pub fn render_short<'a>(
    errors: impl IntoIterator<Item = &'a ParseError>,
    source_name: &str,
    source: &str,
) -> String {
    let index = SourceText::try_from(source).ok().map(LineIndex::new);
    let mut rendered = String::new();
    for error in errors {
        let location = match &index {
            Some(index) => {
                let (line, col) = index.line_col(error.span().start()).one_based();
                format!("{source_name}:{line}:{col}")
            }
            None => source_name.to_owned(),
        };
        rendered.push_str(&format!("{location}: {}: {error}\n", error.code()));
    }
    rendered
}

/// Render every error in `errors`, one after another, each with its source excerpt.
pub fn render_parse_errors(errors: &ParseErrors, source_name: &str, source: &str) -> String {
    errors
        .iter()
        .map(|error| render_parse_error(error, source_name, source))
        .collect()
}

/// Render a parser diagnostic with its SQL source excerpt and labeled span.
#[allow(
    clippy::expect_used,
    reason = "invariant in our own code: rendering into a String cannot fail"
)]
pub fn render_parse_error(error: &ParseError, source_name: &str, source: &str) -> String {
    let report = miette::Report::new(error.clone())
        .with_source_code(miette::NamedSource::new(source_name, source.to_owned()));
    let mut rendered = String::new();
    miette::GraphicalReportHandler::new()
        .render_report(&mut rendered, report.as_ref())
        .expect("rendering a diagnostic into a String cannot fail");
    rendered
}

#[cfg(test)]
mod tests {
    use super::{Dialect, parse, render_parse_error};

    #[test]
    fn renders_unexpected_token_with_primary_span() {
        let source = "SELECT FROM t";
        let error = parse(source, &Dialect::standard()).unwrap_err();
        let rendered = render_parse_error(error.first(), "query.sql", source);

        assert!(rendered.contains("expected a select item"), "{rendered}");
        assert!(
            rendered.contains("SELECT list supplies values to return"),
            "{rendered}"
        );
        assert!(rendered.contains("FROM"), "{rendered}");
        assert!(rendered.contains("query.sql:1:8"), "{rendered}");
    }

    #[test]
    fn renders_zero_width_end_of_input_location() {
        let source = "SELECT x FROM";
        let error = parse(source, &Dialect::standard()).unwrap_err();
        let rendered = render_parse_error(error.first(), "query.sql", source);

        assert!(
            rendered.contains("expected a table reference"),
            "{rendered}"
        );
        assert!(rendered.contains("query.sql:1:14"), "{rendered}");
        assert!(
            rendered.contains("add the missing syntax here"),
            "{rendered}"
        );
    }

    #[test]
    fn renders_invalid_character_location() {
        let source = "SELECT x @ y";
        let error = parse(source, &Dialect::standard()).unwrap_err();
        let rendered = render_parse_error(error.first(), "query.sql", source);

        assert!(rendered.contains("unexpected character"), "{rendered}");
        assert!(rendered.contains("@"), "{rendered}");
        assert!(rendered.contains("query.sql:1:10"), "{rendered}");
    }

    #[test]
    fn renders_unterminated_string_range() {
        let source = "SELECT 'oops";
        let error = parse(source, &Dialect::standard()).unwrap_err();
        let rendered = render_parse_error(error.first(), "query.sql", source);

        assert!(
            rendered.contains("unterminated string literal"),
            "{rendered}"
        );
        assert!(
            rendered.contains("string starts here but is not closed"),
            "{rendered}"
        );
        assert!(rendered.contains("query.sql:1:8"), "{rendered}");
    }

    #[test]
    fn renders_unterminated_block_comment_range() {
        let source = "SELECT x /* open";
        let error = parse(source, &Dialect::standard()).unwrap_err();
        let rendered = render_parse_error(error.first(), "query.sql", source);

        assert!(
            rendered.contains("unterminated block comment"),
            "{rendered}"
        );
        assert!(
            rendered.contains("comment starts here but is not closed"),
            "{rendered}"
        );
        assert!(rendered.contains("/* open"), "{rendered}");
    }

    #[test]
    fn renders_byte_span_after_non_ascii_sql_text() {
        let source = "SELECT 'é', FROM t";
        let error = parse(source, &Dialect::standard()).unwrap_err();
        let rendered = render_parse_error(error.first(), "query.sql", source);

        assert!(rendered.contains("query.sql:1:"), "{rendered}");
        assert!(rendered.contains("FROM"), "{rendered}");
    }
}

#[cfg(test)]
mod short_tests {
    use super::{Dialect, SourceMap, Span, parse, render_short};

    #[test]
    fn short_form_has_file_line_column_code_and_message() {
        let source = "SELECT x\nFROM";
        let errors = parse(source, &Dialect::standard()).unwrap_err();
        assert_eq!(
            render_short(&errors, "q.sql", source),
            "q.sql:2:5: chronicle::parse::unexpected_eof: expected a table reference, found end of input\n"
        );
    }

    #[test]
    fn short_form_columns_are_utf8_bytes_and_every_error_gets_a_line() {
        let source = "SELECT 'é', FROM t £";
        let errors = parse(source, &Dialect::standard()).unwrap_err();
        let rendered = render_short(&errors, "q.sql", source);
        let from = source.find("FROM").unwrap() + 1;
        let pound = source.find('£').unwrap() + 1;
        assert_eq!(
            rendered,
            format!(
                "q.sql:1:{from}: chronicle::parse::unexpected_token: expected a select item, found keyword `FROM`\n\
                 q.sql:1:{pound}: chronicle::lex::unexpected_character: unexpected character\n"
            )
        );
    }

    #[test]
    fn a_source_map_positions_a_parse_error_in_its_file() {
        let mut map = SourceMap::new();
        let source = "SELECT x\nFROM t AS u junk";
        let file = map.add("b.sql", source).unwrap();
        let errors = parse(source, &Dialect::standard()).unwrap_err();
        let span = Span {
            file,
            range: errors.first().span(),
        };
        let (line, col) = map.line_col(span).unwrap().one_based();
        assert_eq!((line, col), (2, 13));
    }
}
