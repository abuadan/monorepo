//! Public entry point for the Chronicle SQL parsing prototype.

// Library code must not panic on caller-controlled input (plan-implementation.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

pub use chronicle_lexer::{
    LexError, LexErrorKind, Lexer, RawKind, RawToken, SourceText, SourceTooLarge, TextRange,
    TextSize, Token, TokenClassification, TokenKind,
};
pub use chronicle_parser::{
    Delimiter, Dialect, EmptyErrorList, ErrorCode, Event, Expectation, FoundToken, Help, Input,
    NamePosition, ParseError, ParseErrorKind, ParseErrors, ParseOutput, RelatedKind, RowanSink,
    TreeSink, build_tree, parse, parse_events, parse_events_with_recovery, parse_with_recovery,
};
pub use chronicle_syntax::{GreenNode, Sql, SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};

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
        let error = parse(source, Dialect::STANDARD).unwrap_err();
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
        let error = parse(source, Dialect::STANDARD).unwrap_err();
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
        let error = parse(source, Dialect::STANDARD).unwrap_err();
        let rendered = render_parse_error(error.first(), "query.sql", source);

        assert!(rendered.contains("unexpected character"), "{rendered}");
        assert!(rendered.contains("@"), "{rendered}");
        assert!(rendered.contains("query.sql:1:10"), "{rendered}");
    }

    #[test]
    fn renders_unterminated_string_range() {
        let source = "SELECT 'oops";
        let error = parse(source, Dialect::STANDARD).unwrap_err();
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
        let error = parse(source, Dialect::STANDARD).unwrap_err();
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
        let error = parse(source, Dialect::STANDARD).unwrap_err();
        let rendered = render_parse_error(error.first(), "query.sql", source);

        assert!(rendered.contains("query.sql:1:"), "{rendered}");
        assert!(rendered.contains("FROM"), "{rendered}");
    }
}
