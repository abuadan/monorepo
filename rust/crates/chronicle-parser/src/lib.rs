//! Event-stream recursive-descent SQL parser prototype.

// Library code must not panic on caller-controlled input (plan-implementation.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

use chronicle_lexer::{
    LexError, LexErrorKind, Lexer, SourceText, SourceTooLarge, TextRange, TextSize, Token,
    TokenClassification, TokenKind,
};
use chronicle_syntax::{GreenNodeBuilder, Language, Sql, SyntaxKind, SyntaxNode};
use miette::{Diagnostic, LabeledSpan, Severity, SourceSpan};
use std::{error::Error, fmt};
mod grammar;
#[macro_use]
mod keyword_macros {
    include!(concat!(env!("OUT_DIR"), "/keywords.rs"));
}
pub mod keywords;

/// Frontend configuration applied above the dialect-independent raw lexer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dialect {
    /// Additional words treated as keywords by this parse configuration.
    pub additional_keywords: &'static [&'static str],
    /// Additional punctuation prefixes interpreted by its token-source adapter.
    pub additional_punctuation: &'static [&'static str],
}

impl Dialect {
    pub const STANDARD: Self = Self {
        additional_keywords: &[],
        additional_punctuation: &[],
    };
    pub const SNOWFLAKE_POC: Self = Self {
        additional_keywords: &["QUALIFY"],
        additional_punctuation: &["@"],
    };
}

fn is_keyword(word: &str, dialect: Dialect) -> bool {
    keywords::Keyword::from_word(word).is_some()
        || dialect
            .additional_keywords
            .iter()
            .any(|keyword| word.eq_ignore_ascii_case(keyword))
}

#[derive(Debug, Clone, Copy)]
pub enum Event<'src> {
    Start(SyntaxKind),
    Token {
        kind: SyntaxKind,
        text: &'src str,
        span: TextRange,
    },
    Finish,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub span: TextRange,
    pub expected: Option<&'static str>,
    pub found: Option<String>,
    pub message: String,
    label: String,
    help: Option<String>,
}

impl ParseError {
    pub(crate) fn expected(expected: &'static str, span: TextRange, found: Option<&str>) -> Self {
        let message = match found {
            Some(found) => format!("expected {expected}, found `{found}`"),
            None => format!("expected {expected}, found end of input"),
        };
        Self {
            span,
            expected: Some(expected),
            found: found.map(str::to_owned),
            message,
            label: format!("expected {expected}"),
            help: found
                .is_none()
                .then(|| "add the missing syntax here".to_owned()),
        }
    }

    pub(crate) fn expected_with_help(
        expected: &'static str,
        span: TextRange,
        found: Option<&str>,
        help: &'static str,
    ) -> Self {
        let mut error = Self::expected(expected, span, found);
        error.help = Some(help.to_owned());
        error
    }

    /// The source cannot be indexed with Rowan's `u32` offsets, so nothing was parsed.
    pub(crate) fn source_too_large(error: SourceTooLarge) -> Self {
        Self {
            span: TextRange::empty(TextSize::from(0)),
            expected: None,
            found: None,
            message: error.to_string(),
            label: "source is too large to index".to_owned(),
            help: None,
        }
    }

    pub(crate) fn lexical(error: LexError) -> Self {
        let (message, label) = match error.kind {
            chronicle_lexer::LexErrorKind::UnexpectedCharacter => {
                ("unexpected character", "not a recognized SQL token")
            }
            chronicle_lexer::LexErrorKind::UnterminatedString => (
                "unterminated string literal",
                "string starts here but is not closed",
            ),
            chronicle_lexer::LexErrorKind::UnterminatedQuotedIdentifier => (
                "unterminated quoted identifier",
                "quoted identifier starts here but is not closed",
            ),
            chronicle_lexer::LexErrorKind::UnterminatedBlockComment => (
                "unterminated block comment",
                "comment starts here but is not closed",
            ),
            chronicle_lexer::LexErrorKind::UnterminatedDollarString => (
                "unterminated dollar-quoted string",
                "string starts here but is not closed",
            ),
        };
        Self {
            span: error.span,
            expected: None,
            found: None,
            message: message.to_owned(),
            label: label.to_owned(),
            help: None,
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for ParseError {}

impl Diagnostic for ParseError {
    fn code<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        Some(Box::new(String::from("chronicle::parse::syntax")))
    }

    fn severity(&self) -> Option<Severity> {
        Some(Severity::Error)
    }

    fn help<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        self.help.as_ref().map(|help| {
            let help: Box<dyn fmt::Display + 'a> = Box::new(help.clone());
            help
        })
    }

    fn labels(&self) -> Option<Box<dyn Iterator<Item = LabeledSpan> + '_>> {
        let span = SourceSpan::new(
            usize::from(self.span.start()).into(),
            usize::from(self.span.len()),
        );
        let label = LabeledSpan::new_primary_with_span(Some(self.label.clone()), span);
        let labels: Box<dyn Iterator<Item = LabeledSpan> + '_> = Box::new(vec![label].into_iter());
        Some(labels)
    }
}

/// Parser-facing token input, deliberately independent of Rowan.
pub trait TokenSource<'src> {
    fn current(&mut self) -> Result<Option<Token<'src>>, LexError>;
    fn bump(&mut self) -> Result<Option<Token<'src>>, LexError>;
    fn is_keyword(&self, token: Token<'src>, spelling: &str) -> bool;
    /// Reports whether a word token has the lexer's current unquoted-name
    /// shape. Keyword status and grammar-position acceptance are separate.
    fn is_identifier(&self, token: Token<'src>) -> bool;
    fn syntax_kind(&self, token: Token<'src>) -> SyntaxKind;
}

pub struct LexerSource<'src> {
    source: &'src str,
    lexer: Lexer<'src>,
    lookahead: Option<Token<'src>>,
    pending: Option<Token<'src>>,
    finished: bool,
    dialect: Dialect,
}

impl<'src> LexerSource<'src> {
    pub fn new(source: SourceText<'src>, dialect: Dialect) -> Self {
        Self {
            source: source.as_str(),
            lexer: Lexer::new(source),
            lookahead: None,
            pending: None,
            finished: false,
            dialect,
        }
    }

    /// Next token after dialect interpretation. This never fails and never drops a token: lexical
    /// errors stay on the token (`Token::error`), and the parser reports each one exactly once while
    /// keeping the token in the tree, so every source byte survives error recovery.
    fn next_token(&mut self) -> Option<Token<'src>> {
        let token = match self.pending.take() {
            Some(token) => token,
            None => self.lexer.next_token()?,
        };
        if token.kind() != TokenKind::Punctuation {
            return Some(token);
        }
        if !self.dialect.additional_punctuation.contains(&token.text) {
            return Some(unexpected_character(token));
        }
        // A dialect prefix such as `@` glues to an immediately following clean word.
        match self.lexer.next_token() {
            Some(payload)
                if payload.kind() == TokenKind::Word
                    && payload.error().is_none()
                    && payload.span.start() == token.span.end() =>
            {
                Some(Token {
                    classification: TokenClassification::Token(TokenKind::Custom),
                    text: &self.source
                        [usize::from(token.span.start())..usize::from(payload.span.end())],
                    span: TextRange::new(token.span.start(), payload.span.end()),
                })
            }
            other => {
                // Not a prefixed word: flag the prefix and keep whatever followed for the next call.
                self.pending = other;
                Some(unexpected_character(token))
            }
        }
    }
}

/// The same token, marked as an unexpected character. Text and span are unchanged.
fn unexpected_character(token: Token<'_>) -> Token<'_> {
    Token {
        classification: TokenClassification::TokenWithError {
            kind: TokenKind::Unknown,
            error: LexErrorKind::UnexpectedCharacter,
        },
        ..token
    }
}

impl<'src> TokenSource<'src> for LexerSource<'src> {
    /// `LexerSource` never returns `Err`: lexical errors travel on the token itself.
    fn current(&mut self) -> Result<Option<Token<'src>>, LexError> {
        if self.lookahead.is_none() && !self.finished {
            self.lookahead = self.next_token();
            self.finished = self.lookahead.is_none();
        }
        Ok(self.lookahead)
    }
    fn bump(&mut self) -> Result<Option<Token<'src>>, LexError> {
        let current = self.current()?;
        self.lookahead = None;
        Ok(current)
    }
    fn is_keyword(&self, token: Token<'src>, spelling: &str) -> bool {
        token.kind() == TokenKind::Word
            && token.text.eq_ignore_ascii_case(spelling)
            && is_keyword(token.text, self.dialect)
    }
    fn is_identifier(&self, token: Token<'src>) -> bool {
        token.kind() == TokenKind::Word && token.has_unquoted_name_shape()
    }
    fn syntax_kind(&self, token: Token<'src>) -> SyntaxKind {
        if token.error().is_some() {
            return SyntaxKind::Error;
        }
        match token.kind() {
            TokenKind::Word if is_keyword(token.text, self.dialect) => SyntaxKind::Keyword,
            TokenKind::Word => SyntaxKind::Identifier,
            TokenKind::QuotedIdentifier => SyntaxKind::QuotedIdentifier,
            TokenKind::Number => SyntaxKind::Number,
            TokenKind::String => SyntaxKind::String,
            TokenKind::Comma => SyntaxKind::Comma,
            TokenKind::Dot => SyntaxKind::Dot,
            TokenKind::Star => SyntaxKind::Star,
            TokenKind::LParen => SyntaxKind::LParen,
            TokenKind::RParen => SyntaxKind::RParen,
            TokenKind::Semicolon => SyntaxKind::Semicolon,
            TokenKind::Operator => SyntaxKind::Operator,
            TokenKind::Whitespace => SyntaxKind::Whitespace,
            TokenKind::LineComment => SyntaxKind::LineComment,
            TokenKind::BlockComment => SyntaxKind::BlockComment,
            TokenKind::Custom => SyntaxKind::CustomToken,
            TokenKind::Punctuation | TokenKind::Unknown => SyntaxKind::Error,
        }
    }
}

/// Consumer of parser events. The grammar has no Rowan dependency through this interface.
pub trait TreeSink {
    type Output;
    fn start_node(&mut self, kind: SyntaxKind);
    fn token(&mut self, kind: SyntaxKind, text: &str, span: TextRange);
    fn finish_node(&mut self);
    fn finish(self) -> Self::Output;
}

#[derive(Default)]
pub struct RowanSink {
    builder: GreenNodeBuilder<'static>,
}
impl TreeSink for RowanSink {
    type Output = SyntaxNode;
    fn start_node(&mut self, kind: SyntaxKind) {
        self.builder.start_node(Sql::kind_to_raw(kind));
    }
    fn token(&mut self, kind: SyntaxKind, text: &str, _span: TextRange) {
        self.builder.token(Sql::kind_to_raw(kind), text);
    }
    fn finish_node(&mut self) {
        self.builder.finish_node();
    }
    fn finish(self) -> Self::Output {
        SyntaxNode::new_root(self.builder.finish())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseOutput {
    pub syntax: SyntaxNode,
    pub errors: Vec<ParseError>,
}

pub fn parse(source: &str, dialect: Dialect) -> Result<SyntaxNode, ParseError> {
    let output = parse_with_recovery(source, dialect);
    if let Some(first_error) = output.errors.into_iter().next() {
        Err(first_error)
    } else {
        Ok(output.syntax)
    }
}

/// Parse SQL into a lossless Rowan CST and collect all lexical/syntax diagnostics.
///
/// The tree reproduces the source exactly, with one documented exception: a source longer than
/// `SourceText::MAX_LEN` cannot be indexed, so it yields an empty `Root` and one error.
pub fn parse_with_recovery(source: &str, dialect: Dialect) -> ParseOutput {
    let source = match SourceText::try_from(source) {
        Ok(source) => source,
        Err(too_large) => return ParseOutput::source_too_large(too_large),
    };
    let (events, errors) = parse_events_with_recovery(LexerSource::new(source, dialect));
    let syntax = build_tree(events, RowanSink::default());
    ParseOutput { syntax, errors }
}

impl ParseOutput {
    /// An empty `Root` plus the one error explaining why nothing was parsed.
    fn source_too_large(error: SourceTooLarge) -> Self {
        Self {
            syntax: build_tree(
                [Event::Start(SyntaxKind::Root), Event::Finish],
                RowanSink::default(),
            ),
            errors: vec![ParseError::source_too_large(error)],
        }
    }
}

pub fn build_tree<'src, S: TreeSink>(
    events: impl IntoIterator<Item = Event<'src>>,
    mut sink: S,
) -> S::Output {
    for event in events {
        match event {
            Event::Start(kind) => sink.start_node(kind),
            Event::Token { kind, text, span } => sink.token(kind, text, span),
            Event::Finish => sink.finish_node(),
        }
    }
    sink.finish()
}

/// Parse SQL into a rust-analyzer-style flat event stream, failing on the first error.
pub fn parse_events<'src>(
    source: &'src str,
    dialect: Dialect,
) -> Result<Vec<Event<'src>>, ParseError> {
    let source = SourceText::try_from(source).map_err(ParseError::source_too_large)?;
    let (events, errors) = parse_events_with_recovery(LexerSource::new(source, dialect));
    match errors.into_iter().next() {
        Some(first_error) => Err(first_error),
        None => Ok(events),
    }
}

/// Parse from any token source, recovering from errors into `SyntaxKind::Error` nodes.
pub fn parse_events_with_recovery<'src, I: TokenSource<'src>>(
    input: I,
) -> (Vec<Event<'src>>, Vec<ParseError>) {
    grammar::parse_with_recovery(input)
}

#[cfg(test)]
mod tests {
    use super::{Dialect, Event, LexerSource, SourceText, TokenSource, parse, parse_events};

    fn src(source: &str) -> SourceText<'_> {
        SourceText::try_from(source).unwrap()
    }
    use chronicle_lexer::{TextRange, TextSize};

    fn text_range(start: usize, end: usize) -> TextRange {
        TextRange::new(
            TextSize::from(u32::try_from(start).unwrap()),
            TextSize::from(u32::try_from(end).unwrap()),
        )
    }
    use chronicle_lexer::TokenKind;
    use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};
    use miette::Diagnostic as _;

    fn syntax_snapshot(root: &SyntaxNode) -> Vec<String> {
        fn visit(element: SyntaxElement, snapshot: &mut Vec<String>) {
            match element {
                SyntaxElement::Node(node) => {
                    snapshot.push(format!("Node({:?})", node.kind()));
                    for child in node.children_with_tokens() {
                        visit(child, snapshot);
                    }
                }
                SyntaxElement::Token(token) => snapshot.push(format!(
                    "Token({:?}, {:?})",
                    token.kind(),
                    token.text().to_string()
                )),
            }
        }

        let mut snapshot = Vec::new();
        visit(SyntaxElement::Node(root.clone()), &mut snapshot);
        snapshot
    }

    #[test]
    fn parses_standard_select_and_preserves_source() {
        let source = "SELECT x";
        let root = parse(source, Dialect::STANDARD).expect("valid subset");
        assert_eq!(root.text().to_string(), source);
        assert_eq!(
            syntax_snapshot(&root),
            [
                "Node(Root)",
                "Node(QueryStatement)",
                "Node(QueryExpression)",
                "Node(QueryPrimary)",
                "Node(SelectStatement)",
                "Node(SelectCore)",
                "Token(Keyword, \"SELECT\")",
                "Node(SelectList)",
                "Token(Whitespace, \" \")",
                "Node(SelectItem)",
                "Token(Identifier, \"x\")",
            ]
        );

        let source = "SELECT x, 7 FROM t -- keep me";
        let root = parse(source, Dialect::STANDARD).expect("valid subset");
        assert_eq!(root.text().to_string(), source);
        let events = parse_events(source, Dialect::STANDARD).unwrap();
        for event in &events {
            if let Event::Token { text, span, .. } = event {
                assert_eq!(
                    &source[usize::from(span.start())..usize::from(span.end())],
                    *text
                );
            }
        }
        let event_kinds: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Start(kind) => Some(format!("Node({kind:?})")),
                Event::Token { kind, text, .. } => Some(format!("Token({kind:?}, {text:?})")),
                Event::Finish => None,
            })
            .collect();
        assert_eq!(
            event_kinds,
            [
                "Node(Root)",
                "Node(QueryStatement)",
                "Node(QueryExpression)",
                "Node(QueryPrimary)",
                "Node(SelectStatement)",
                "Node(SelectCore)",
                "Token(Keyword, \"SELECT\")",
                "Node(SelectList)",
                "Token(Whitespace, \" \")",
                "Node(SelectItem)",
                "Token(Identifier, \"x\")",
                "Token(Comma, \",\")",
                "Token(Whitespace, \" \")",
                "Node(SelectItem)",
                "Token(Number, \"7\")",
                "Token(Whitespace, \" \")",
                "Node(FromClause)",
                "Token(Keyword, \"FROM\")",
                "Token(Whitespace, \" \")",
                "Node(TableReference)",
                "Token(Identifier, \"t\")",
                "Token(Whitespace, \" \")",
                "Token(LineComment, \"-- keep me\")",
            ]
        );
    }

    #[test]
    fn parses_dialect_additions_only_when_selected() {
        let source = "SELECT x FROM @stage QUALIFY x";
        let root = parse(source, Dialect::SNOWFLAKE_POC).expect("Snowflake subset");
        assert_eq!(root.text().to_string(), source);
        assert_eq!(
            syntax_snapshot(&root),
            [
                "Node(Root)",
                "Node(QueryStatement)",
                "Node(QueryExpression)",
                "Node(QueryPrimary)",
                "Node(SelectStatement)",
                "Node(SelectCore)",
                "Token(Keyword, \"SELECT\")",
                "Node(SelectList)",
                "Token(Whitespace, \" \")",
                "Node(SelectItem)",
                "Token(Identifier, \"x\")",
                "Token(Whitespace, \" \")",
                "Node(FromClause)",
                "Token(Keyword, \"FROM\")",
                "Token(Whitespace, \" \")",
                "Node(TableReference)",
                "Node(StageReference)",
                "Token(CustomToken, \"@stage\")",
                "Token(Whitespace, \" \")",
                "Node(QualifyClause)",
                "Token(Keyword, \"QUALIFY\")",
                "Token(Whitespace, \" \")",
                "Token(Identifier, \"x\")",
            ]
        );
        let error = parse(source, Dialect::STANDARD).unwrap_err();
        let offset = source.find('@').unwrap();
        assert_eq!(error.span, text_range(offset, offset + 1));
        assert_eq!(error.message, "unexpected character");
    }

    #[test]
    fn dialect_keyword_interpretation_is_above_the_raw_lexer() {
        let mut standard = LexerSource::new(src("QUALIFY"), Dialect::STANDARD);
        let standard_word = standard.current().unwrap().unwrap();
        assert_eq!(standard_word.kind(), TokenKind::Word);
        assert!(!standard.is_keyword(standard_word, "QUALIFY"));
        assert_eq!(standard.syntax_kind(standard_word), SyntaxKind::Identifier);

        let mut snowflake = LexerSource::new(src("QUALIFY"), Dialect::SNOWFLAKE_POC);
        let snowflake_word = snowflake.current().unwrap().unwrap();
        assert_eq!(snowflake_word.kind(), TokenKind::Word);
        assert!(snowflake.is_keyword(snowflake_word, "QUALIFY"));
        assert_eq!(snowflake.syntax_kind(snowflake_word), SyntaxKind::Keyword);
    }

    #[test]
    fn keyword_enum_uses_the_sql_2023_reserved_word_baseline() {
        assert_eq!(super::keywords::Keyword::ALL.len(), 376);
        assert_eq!(
            super::keywords::Keyword::from_word("select"),
            Some(super::keywords::Keyword::Select)
        );
        assert_eq!(super::keywords::Keyword::Select.as_str(), "SELECT");
        assert_eq!(
            super::keywords::Keyword::from_word("end-exec"),
            Some(super::keywords::Keyword::EndExec)
        );
        assert_eq!(super::keywords::Keyword::from_word("QUALIFY"), None);

        let mut source = LexerSource::new(src("CREATE"), Dialect::STANDARD);
        let token = source.current().unwrap().unwrap();
        assert!(source.is_keyword(token, "CREATE"));
        assert_eq!(source.syntax_kind(token), SyntaxKind::Keyword);
    }

    #[test]
    fn reports_malformed_input_offsets_and_expectations() {
        let error = parse("SELECT FROM t", Dialect::STANDARD).unwrap_err();
        assert_eq!(error.span, text_range(7, 11));
        assert_eq!(error.expected, Some("a select item"));
        assert_eq!(error.found.as_deref(), Some("FROM"));
        assert_eq!(
            error.help.as_deref(),
            Some(
                "In SQL, the SELECT list supplies values to return, commonly column references or expressions; a nested SELECT may also appear as an item."
            )
        );

        let source = "SELECT x FROM";
        let error = parse(source, Dialect::STANDARD).unwrap_err();
        assert_eq!(error.span, text_range(source.len(), source.len()));
        assert_eq!(error.expected, Some("a table reference"));
        assert_eq!(error.found, None);

        let source = "SELECT 'oops";
        let error = parse(source, Dialect::STANDARD).unwrap_err();
        assert_eq!(
            error.span,
            text_range(source.find('\'').unwrap(), source.len())
        );
        assert_eq!(error.message, "unterminated string literal");
    }

    #[test]
    fn error_span_and_miette_label_use_utf8_byte_offsets() {
        let source = "SELECT 'é', FROM t";
        let error = parse(source, Dialect::STANDARD).unwrap_err();
        let start = source.find("FROM").unwrap();

        assert_eq!(error.span, text_range(start, start + 4));
        assert_eq!(
            &source[usize::from(error.span.start())..usize::from(error.span.end())],
            "FROM"
        );
        let label = error.labels().unwrap().next().unwrap();
        assert_eq!(label.offset(), start);
        assert_eq!(label.len(), 4);
        assert!(label.primary());
    }

    #[test]
    fn rejects_dialect_grammar_under_standard_mode() {
        let source = "SELECT x FROM t QUALIFY x";
        let error = parse(source, Dialect::STANDARD).unwrap_err();
        let offset = source.find("QUALIFY").unwrap();
        assert_eq!(error.span, text_range(offset, offset + 7));
        assert_eq!(error.expected, Some("end of input"));
    }

    #[test]
    fn parses_ctes_and_nested_queries_into_distinct_cst_nodes() {
        let source = "WITH c AS (SELECT x) SELECT * FROM (SELECT x)";
        let root = parse(source, Dialect::STANDARD).expect("CTE and derived query");
        assert_eq!(root.text().to_string(), source);
        let node_kinds: Vec<_> = syntax_snapshot(&root)
            .into_iter()
            .filter(|entry| entry.starts_with("Node("))
            .collect();
        assert_eq!(
            node_kinds,
            [
                "Node(Root)",
                "Node(QueryStatement)",
                "Node(WithClause)",
                "Node(CommonTableExpression)",
                "Node(ParenthesizedQuery)",
                "Node(QueryStatement)",
                "Node(QueryExpression)",
                "Node(QueryPrimary)",
                "Node(SelectStatement)",
                "Node(SelectCore)",
                "Node(SelectList)",
                "Node(SelectItem)",
                "Node(QueryExpression)",
                "Node(QueryPrimary)",
                "Node(SelectStatement)",
                "Node(SelectCore)",
                "Node(SelectList)",
                "Node(SelectItem)",
                "Node(FromClause)",
                "Node(TableReference)",
                "Node(ParenthesizedQuery)",
                "Node(QueryStatement)",
                "Node(QueryExpression)",
                "Node(QueryPrimary)",
                "Node(SelectStatement)",
                "Node(SelectCore)",
                "Node(SelectList)",
                "Node(SelectItem)",
            ]
        );
    }

    #[test]
    fn parses_set_operations_as_a_query_expression() {
        let source = "SELECT a UNION ALL SELECT b";
        let root = parse(source, Dialect::STANDARD).expect("set operation");
        assert_eq!(root.text().to_string(), source);
        assert_eq!(
            syntax_snapshot(&root),
            [
                "Node(Root)",
                "Node(QueryStatement)",
                "Node(QueryExpression)",
                "Node(QueryPrimary)",
                "Node(SelectStatement)",
                "Node(SelectCore)",
                "Token(Keyword, \"SELECT\")",
                "Node(SelectList)",
                "Token(Whitespace, \" \")",
                "Node(SelectItem)",
                "Token(Identifier, \"a\")",
                "Token(Whitespace, \" \")",
                "Token(SetOperator, \"UNION\")",
                "Token(Whitespace, \" \")",
                "Token(Keyword, \"ALL\")",
                "Token(Whitespace, \" \")",
                "Node(QueryPrimary)",
                "Node(SelectStatement)",
                "Node(SelectCore)",
                "Token(Keyword, \"SELECT\")",
                "Node(SelectList)",
                "Token(Whitespace, \" \")",
                "Node(SelectItem)",
                "Token(Identifier, \"b\")",
            ]
        );
    }

    #[test]
    fn parses_every_query_production_and_rejects_incomplete_forms() {
        let valid = [
            "SELECT x;",
            "WITH RECURSIVE c AS (SELECT x) SELECT x",
            "WITH a AS (SELECT x), b AS ((SELECT y)) SELECT z FROM b",
            "SELECT x UNION SELECT y INTERSECT ALL SELECT z EXCEPT DISTINCT SELECT q",
            "(SELECT x UNION SELECT y)",
        ];
        for source in valid {
            let root = parse(source, Dialect::STANDARD)
                .unwrap_or_else(|error| panic!("expected valid query {source:?}: {error}"));
            assert_eq!(root.text().to_string(), source, "{source:?}");
        }

        let invalid = [
            "WITH SELECT x",
            "WITH c AS SELECT x",
            "WITH c AS (SELECT x; ) SELECT y",
            "WITH c AS (SELECT x), SELECT y",
            "SELECT x;;",
            "SELECT x UNION",
            "SELECT x INTERSECT ALL",
            "SELECT x UNION ALL DISTINCT SELECT y",
            "SELECT x UNION EXCEPT SELECT y",
        ];
        for source in invalid {
            assert!(
                parse(source, Dialect::STANDARD).is_err(),
                "expected invalid query {source:?} to be rejected"
            );
        }
    }

    #[test]
    fn query_entry_point_rejects_non_query_statement_families() {
        for source in [
            "CREATE TABLE t (x INT)",
            "ALTER TABLE t ADD x INT",
            "UPDATE t SET x = 1",
        ] {
            let error = parse(source, Dialect::STANDARD).unwrap_err();
            assert_eq!(
                error.expected,
                Some("a query statement (SELECT, WITH, or parenthesized query)"),
                "{source:?}"
            );
            assert_eq!(error.span.start(), TextSize::from(0), "{source:?}");
        }
    }

    #[test]
    fn allows_non_clause_keywords_as_names() {
        let source = "SELECT date, user FROM value";
        let root = parse(source, Dialect::STANDARD).expect("non-clause keywords as names");
        assert_eq!(root.text().to_string(), source);
    }

    #[test]
    fn word_fallback_does_not_make_digit_leading_text_a_name() {
        for source in ["SELECT 1eg3", "SELECT 1e+"] {
            let error = parse(source, Dialect::STANDARD)
                .expect_err("malformed numeric-looking word is not a name");
            assert_eq!(error.expected, Some("a select item"), "{source:?}");
            assert_eq!(
                error.found.as_deref(),
                Some(if source.ends_with("1eg3") {
                    "1eg3"
                } else {
                    "1e+"
                })
            );
        }
    }

    #[test]
    fn parse_with_recovery_preserves_partial_cst_and_records_errors() {
        let source = "SELECT x FROM";
        let output = super::parse_with_recovery(source, Dialect::STANDARD);
        assert!(!output.errors.is_empty());
        assert_eq!(output.syntax.text().to_string(), source);
        assert!(
            syntax_snapshot(&output.syntax)
                .iter()
                .any(|entry| entry == "Node(Error)")
        );
    }

    #[test]
    fn oversized_source_yields_an_empty_root_and_one_error_instead_of_panicking() {
        // A real 4 GiB string is never allocated: the output builder is exercised directly.
        let output = super::ParseOutput::source_too_large(chronicle_lexer::SourceTooLarge {
            len: 5_000_000_000,
        });
        assert_eq!(output.syntax.text().to_string(), "");
        assert_eq!(output.errors.len(), 1);
        assert!(output.errors[0].message.contains("5000000000 bytes"));
        assert_eq!(output.errors[0].span, text_range(0, 0));
    }

    #[test]
    fn error_types_are_send_sync_and_static() {
        fn assert_send_sync_static<T: Send + Sync + 'static>() {}
        assert_send_sync_static::<super::ParseError>();
        assert_send_sync_static::<chronicle_lexer::LexError>();
        assert_send_sync_static::<chronicle_lexer::LexErrorKind>();
        assert_send_sync_static::<chronicle_lexer::SourceTooLarge>();
    }

    #[test]
    fn recovery_keeps_every_byte_for_lexical_errors() {
        for source in [
            "SELECT 'oops",
            "SELECT x £ FROM t",
            "SELECT [a",
            "/* open",
            "SELECT $t$x",
            "SELECT x ! y",
            "SELECT x FROM t WHERE £",
        ] {
            let output = super::parse_with_recovery(source, Dialect::STANDARD);
            assert!(!output.errors.is_empty(), "{source:?}");
            assert_eq!(output.syntax.text().to_string(), source, "{source:?}");
        }
    }

    #[test]
    fn recovery_keeps_every_byte_when_dialect_punctuation_has_no_word() {
        for source in [
            "SELECT x FROM @",
            "SELECT x FROM @ t",
            "@",
            "SELECT ! FROM t",
        ] {
            let output = super::parse_with_recovery(source, Dialect::SNOWFLAKE_POC);
            assert!(!output.errors.is_empty(), "{source:?}");
            assert_eq!(output.syntax.text().to_string(), source, "{source:?}");
        }
    }
}
