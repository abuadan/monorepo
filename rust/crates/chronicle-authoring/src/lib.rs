//! The API for writing a dialect: the builder, the syntax vocabulary and `parse`.
//!
//! A dialect is built from this crate alone. This one adds a `QUALIFY` clause, a `@stage` table
//! source and a `|>` operator level, and parses with them:
//!
//! ```
//! use chronicle_authoring::operator_form::{Symbol, Word};
//! use chronicle_authoring::{name, node_name};
//! use chronicle_authoring::operators::{Assoc, Level, LevelPlacement, Operator};
//! use chronicle_authoring::spec::{self, Anchor, ClauseSpec, NodeRef, Role, SourceSpec};
//! use chronicle_authoring::{Dialect, LexicalConfig, parse};
//! use chronicle_dialects::ansi::{self, OperatorLevel};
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
//!     .select_clause::<ansi::Select>(ClauseSpec::new(
//!         name!("qualify"),
//!         Anchor::After(ansi::Having.into()),
//!         NodeRef::Role(Role::WindowFilter),
//!         spec::seq([spec::word(Word::other("QUALIFY")), spec::expr()]),
//!     ))
//!     .operator_level(
//!         Level::new(name!("pipe"), Assoc::Left, [Operator::infix(Symbol::PipeForward)]),
//!         LevelPlacement::LooserThan(OperatorLevel::Additive.into()),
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
    DataType, DecimalSize, DialectLabel, FloatWidth, Fold, IntWidth, NameDepth, NamePlaces,
    NameRules, QuotedName, TimeZone, TypeArguments, TypeForm, TypeNames, TypeSpec, TypeSpellings,
    TypeSpellingsError, Words, keywords,
};
/// The lexical choices a dialect declares, all of them, with no defaults (D91).
pub use chronicle_lexer::config as lexical;
pub use chronicle_lexer::{
    LexError, LexErrorKind, Lexer, LexicalConfig, MissingCloser, Multiplier, NumberShape,
    ParameterStyle, PrefixedWordShape, QuotedIdentifier, QuotedIdentifierShape, Radix, Shape,
    SourceText, SourceTooLarge, StringParts, StringPrefix, StringQuoting, StringShape, TextRange,
    TextSize, Token, TokenKind,
};
pub use chronicle_parser::{
    AddedConstruct, CheckedContent, Code, Construct, Delimiter, Diagnostic, DialectForm,
    EmptyErrorList, Expectation, FoundToken, Help, HexStrings, KeywordClass, LiteralMeaning,
    MAX_DEPTH, NamePosition, NoProgress, Parse, ParseError, ParseErrorKind, ParseErrors,
    RelatedKind, added_constructs,
};
pub use chronicle_parser::{Syntax, SyntaxError};
pub use dialect::{Dialect, DialectBuilder, DialectError, parse};
// The vocabulary for describing a dialect's syntax: `spec` (rules, clauses, sources, roles) and
// `operators` (levels and operators). See `Dialect::builder`.
pub use chronicle_parser::{
    DollarQuotes, IdentifierQuote, Keyword, ParameterStyles, extension, hook, name, names,
    node_name, operator_form, operators, spec, unicode,
};
pub use chronicle_source::{
    FileId, LineCol, LineIndex, SourceFile, SourceMap, SourceMapError, Span, Utf16LineCol,
};
pub use chronicle_syntax::{
    GreenNode, Sql, SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken, WalkEvent,
};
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
