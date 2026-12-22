//! The API for writing a dialect: the builder, the syntax vocabulary and `parse`.
//!
//! A dialect is built from this crate alone. This one adds a `QUALIFY` clause, a `@stage` table
//! source and a `|>` operator level, and parses with them:
//!
//! ```
//! use chronicle_authoring::operator_form::{Symbol, Word};
//! use chronicle_authoring::{name, node_name};
//! use chronicle_authoring::operators::{Assoc, Level, LevelPlacement, Operator};
//! use chronicle_authoring::names::AnsiLevel;
//! use chronicle_authoring::spec::{self, Anchor, ClauseSpec, CoreClause, NodeRef, Role, SourceSpec};
//! use chronicle_authoring::{Dialect, LexicalConfig, parse};
//! use chronicle_dialects::ansi;
//!
//! // A dialect states its whole lexing. This one reads `|>` too, makes `@` a word prefix (so
//! // `@stage` is one token), and takes `ansi`'s other choices.
//! let ansi = ansi::dialect().lexical().clone();
//! let lexical = LexicalConfig {
//!     symbols: [ansi.symbols.clone(), vec![Symbol::PipeForward]].concat(),
//!     word_prefixes: vec![Symbol::At],
//!     ..ansi
//! };
//! let acme = Dialect::builder("acme", lexical)
//!     .extends(&ansi::dialect())
//!     .reserve([Word::other("QUALIFY")])
//!     .token_form(name!("stage"), Symbol::At)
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
//!         LevelPlacement::LooserThan(AnsiLevel::Additive.into()),
//!     )
//!     .build()?;
//!
//! let parsed = parse("SELECT a FROM @stage QUALIFY a > 1", &acme)
//!     .into_result()
//!     .map_err(|e| e.to_string())?;
//! assert!(parsed.errors().is_empty());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! `parse` is the one parse entry point: it always returns a [`Parse`] (a tree plus its errors),
//! and `.into_result()` turns that into a `Result`. The event stream and tree builder behind it are
//! not public:
//!
//! ```compile_fail,E0432
//! use chronicle_authoring::parse_events;
//! ```
//!
//! ```compile_fail,E0432
//! use chronicle_authoring::parse_with_recovery;
//! ```
//!
//! ```compile_fail,E0432
//! use chronicle_authoring::{RowanSink, TreeSink};
//! ```

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

pub use chronicle_diagnostics::{
    Applicability, Edit, Label, LabelRole, Severity, Suggestion, closest_match,
};
mod dialect;

pub use chronicle_language::{
    DialectLabel, Fold, NameRules, QuotedName, TypeForm, TypeSpec, TypeSpellings, Words, keywords,
};
/// The lexical choices a dialect declares, all of them, with no defaults (D91).
pub use chronicle_lexer::config as lexical;
pub use chronicle_lexer::{
    LexError, LexErrorKind, Lexer, LexicalConfig, Multiplier, NumberShape, ParameterStyle,
    PrefixedWordShape, QuotedIdentifier, QuotedIdentifierShape, Radix, Shape, SourceText,
    SourceTooLarge, StringParts, StringPrefix, StringQuoting, StringShape, TextRange, TextSize,
    Token, TokenKind,
};
/// SCAFFOLD(M20-12): remove when ANSI's `SELECT` is a hook in `chronicle-dialects`. The owner of
/// `SELECT`'s slot set, which dialects reach as `chronicle_dialects::ansi::Select`.
pub use chronicle_parser::ansi::Select as AnsiSelect;
/// SCAFFOLD(M20-12): remove when M20-12 moves ANSI's parts into `chronicle-dialects`. ANSI's
/// lexing, which the parser holds until then. Only `chronicle_dialects::ansi` reads it.
pub use chronicle_parser::ansi::lexical as ansi_lexical;
pub use chronicle_parser::{
    AddedConstruct, CheckedContent, Code, Construct, Delimiter, Diagnostic, DialectForm,
    EmptyErrorList, Expectation, FoundToken, Help, KeywordClass, NamePosition, NoProgress, Parse,
    ParseError, ParseErrorKind, ParseErrors, RelatedKind, added_constructs,
};
pub use chronicle_parser::{Syntax, SyntaxError};
pub use dialect::{Dialect, DialectBuilder, DialectError, parse};
// The vocabulary for describing a dialect's syntax: `spec` (rules, clauses, sources, roles) and
// `operators` (levels and operators). See `Dialect::builder`.
pub use chronicle_parser::{
    DollarQuotes, IdentifierQuote, Keyword, ParameterStyles, extension, hook, name, names,
    node_name, operator_form, operators, spec,
};
pub use chronicle_source::{
    FileId, LineCol, LineIndex, SourceFile, SourceMap, SourceMapError, Span, Utf16LineCol,
};
pub use chronicle_syntax::{GreenNode, Sql, SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
/// Typed, read-only views over the syntax tree.
pub use chronicle_views as views;

/// One line per error, `file:line:column: severity[code]: message`, for scripts and terminals that
/// want no source excerpt. The column counts UTF-8 bytes, like the spans themselves, and both are
/// one-based.
pub fn render_short<'a>(
    errors: impl IntoIterator<Item = &'a ParseError>,
    source_name: &str,
    source: &str,
) -> String {
    chronicle_diagnostics::render_short(&diagnostics(errors, source), source_name, source)
}

/// The parse errors as diagnostics, each with its labels, notes and suggested fixes.
pub fn diagnostics<'a>(
    errors: impl IntoIterator<Item = &'a ParseError>,
    source: &str,
) -> Vec<Diagnostic> {
    errors
        .into_iter()
        .map(|error| error.to_diagnostic(source))
        .collect()
}

/// Render every error in `errors`, one after another, each with its source excerpt.
pub fn render_parse_errors(errors: &ParseErrors, source_name: &str, source: &str) -> String {
    chronicle_diagnostics::render(&diagnostics(errors, source), source_name, source)
}

/// Render one parse error with its source excerpt, labels, notes and suggested fixes.
pub fn render_parse_error(error: &ParseError, source_name: &str, source: &str) -> String {
    chronicle_diagnostics::render(&[error.to_diagnostic(source)], source_name, source)
}

#[cfg(test)]
mod tests {
    use super::{Dialect, parse, render_parse_error};

    /// SCAFFOLD(M20-12): remove when M20-12 moves ANSI's parts into `chronicle-dialects`. The ANSI
    /// dialect, as `chronicle_dialects::ansi::dialect` builds it.
    pub(super) fn ansi() -> Dialect {
        Dialect::builder("ansi", chronicle_parser::ansi::lexical())
            .ansi_grammar()
            .build()
            .unwrap()
    }

    #[test]
    fn renders_unexpected_token_with_primary_span() {
        let source = "SELECT FROM t";
        let error = parse(source, &ansi()).into_result().unwrap_err();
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
        let error = parse(source, &ansi()).into_result().unwrap_err();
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
        let error = parse(source, &ansi()).into_result().unwrap_err();
        let rendered = render_parse_error(error.first(), "query.sql", source);

        assert!(rendered.contains("unexpected character"), "{rendered}");
        assert!(rendered.contains("@"), "{rendered}");
        assert!(rendered.contains("query.sql:1:10"), "{rendered}");
    }

    #[test]
    fn renders_unterminated_string_range() {
        let source = "SELECT 'oops";
        let error = parse(source, &ansi()).into_result().unwrap_err();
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
        let error = parse(source, &ansi()).into_result().unwrap_err();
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
        let error = parse(source, &ansi()).into_result().unwrap_err();
        let rendered = render_parse_error(error.first(), "query.sql", source);

        assert!(rendered.contains("query.sql:1:"), "{rendered}");
        assert!(rendered.contains("FROM"), "{rendered}");
    }
}

#[cfg(test)]
mod short_tests {
    use super::tests::ansi;
    use super::{SourceMap, Span, parse, render_short};

    #[test]
    fn short_form_has_file_line_column_code_and_message() {
        let source = "SELECT x\nFROM";
        let errors = parse(source, &ansi()).into_result().unwrap_err();
        assert_eq!(
            render_short(&errors, "q.sql", source),
            "q.sql:2:5: error[chronicle::parse::unexpected_eof]: expected a table reference, found end of input\n"
        );
    }

    #[test]
    fn short_form_columns_are_utf8_bytes_and_every_error_gets_a_line() {
        let source = "SELECT 'é', FROM t £";
        let errors = parse(source, &ansi()).into_result().unwrap_err();
        let rendered = render_short(&errors, "q.sql", source);
        let from = source.find("FROM").unwrap() + 1;
        let pound = source.find('£').unwrap() + 1;
        assert_eq!(
            rendered,
            format!(
                "q.sql:1:{from}: error[chronicle::parse::unexpected_token]: expected a select item, found keyword `FROM`\n\
                 q.sql:1:{pound}: error[chronicle::lex::invalid_name]: invalid name\n"
            )
        );
    }

    #[test]
    fn a_source_map_positions_a_parse_error_in_its_file() {
        let mut map = SourceMap::new();
        let source = "SELECT x\nFROM t AS u junk";
        let file = map.add("b.sql", source).unwrap();
        let errors = parse(source, &ansi()).into_result().unwrap_err();
        let span = Span {
            file,
            range: errors.first().span(),
        };
        let (line, col) = map.line_col(span).unwrap().one_based();
        assert_eq!((line, col), (2, 13));
    }
}
