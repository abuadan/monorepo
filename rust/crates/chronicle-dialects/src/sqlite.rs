//! SQLite, as a dialect built on Chronicle's ANSI grammar. It is the worked example of what a
//! dialect file looks like: a function returning a [`Dialect`], assembled with the builder from the
//! `chronicle-authoring` public API alone, and a conformance fixture (`tests/sqlite.sql`). Copy it
//! to start your own.
//!
//! What it adds to ANSI:
//!
//! - `?` and `:name` parameters,
//! - the `GLOB`, `REGEXP` and `MATCH` operators (and their `NOT` forms) with the precedence of
//!   `LIKE`, and the `->` and `->>` JSON operators with the precedence of `||`,
//! - `PRAGMA [schema.]name [= value | (value)]`, parsed by the [`PragmaStatement`] syntax hook,
//!   where a value is a literal, a signed number, or a word such as `ON` or `WAL`.
//!
//! It reserves `LIMIT` and `RETURNING`, which `ansi` lets be names. Its literal words are those
//! its documentation calls a `literal-value`: `NULL`, `TRUE`, `FALSE`, `CURRENT_DATE`,
//! `CURRENT_TIME` and `CURRENT_TIMESTAMP`.
//!
//! Its lexing starts from the common lexical set and shares nothing with `ansi`'s (D74, D91): it
//! is stated in full in [`lexical`], each choice from the classification matrix in
//! `research-q2-sql-clause-5.md` §3 (sources SQ-TOK, `tokenize.c`, and SQ-PARSE, `parse.y`).
//!
//! It does not claim to cover all of SQLite; each addition above is covered by the fixture.
//!
//! ```
//! let sqlite = chronicle_dialects::sqlite::dialect();
//! let parsed = chronicle_authoring::parse("SELECT a -> '$.x' FROM t WHERE b GLOB 'a*' AND c = ?", &sqlite);
//! assert!(parsed.errors().is_empty());
//! ```

use crate::ansi::OperatorLevel;
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::lexical::{
    BlockComment, CharsetIntroducers, DigitLedRun, DigitSeparators, DollarSign, Escapes,
    LeadingUnderscore, LengthMultipliers, LineComment, Names, NumberForms, PointNumbers,
    RadixIntegers, Repertoire, StringContent, StringContinuation, Whitespace,
};
use chronicle_authoring::operator_form::{Form, Symbol, Word};
use chronicle_authoring::operators::Operator;
use chronicle_authoring::spec::{NamePosition, Terminal};
use chronicle_authoring::{
    Dialect, DollarQuotes, Expectation, IdentifierQuote, Keyword, LexicalConfig, ParameterStyles,
    StringPrefix,
};
use std::sync::LazyLock;

/// The SQLite dialect. Cheap to call: it is built once.
pub fn dialect() -> Dialect {
    static SQLITE: LazyLock<Dialect> = LazyLock::new(build);
    SQLITE.clone()
}

/// SQLite's lexical choices. Item IDs are those of `research-q2-sql-clause-5.md` §4.1.
#[allow(
    clippy::expect_used,
    reason = "invariant: the prefix below is a literal that `new` accepts"
)]
pub fn lexical() -> LexicalConfig {
    LexicalConfig {
        // D4 `->` and `->>` (TK_PTR), and the `!=` operator. S5 `:` alone is illegal (`:name` is
        // a parameter), S6 `?` is a parameter, S7 `[` quotes, and S10 `{` `}` and D9 `{-` `-}`
        // are illegal.
        symbols: vec![Symbol::Arrow, Symbol::LongArrow, Symbol::BangEq],
        // SQLite accepts all three quote forms for compatibility (S7: `[x]` is a name).
        identifier_quotes: vec![
            IdentifierQuote::DoubleQuote,
            IdentifierQuote::Backtick,
            IdentifierQuote::Bracket,
        ],
        string_escapes: Escapes::Doubled,
        // L2: `'a'` newline `'b'` is a value with the alias `b` (SQ-PARSE).
        string_continuation: StringContinuation::Absent,
        // L6 `X'..'` is a blob. L4 `N'..'` and L5 `U&'..'` are a name then a string.
        string_prefixes: vec![
            StringPrefix::new("X", StringContent::Hex, Escapes::Doubled).expect("a valid prefix"),
        ],
        // N6: `U&"x"` is `U` `&` `"x"`.
        identifier_prefixes: Vec::new(),
        // L3: `_x'..'` is a name then a string alias.
        charset_introducers: CharsetIntroducers::Absent,
        dollar_quotes: DollarQuotes::Absent,
        // P4: "Comments do not nest" (SQ-CMT).
        block_comments: BlockComment::Flat,
        line_comments: LineComment::AnyFollower,
        // P1: every byte from 0x80 is a name byte (SQ-TOK `CC_ID`).
        whitespace: Whitespace::Ascii,
        // S11: `$` continues a name.
        dollar_sign: DollarSign::WordCharacter,
        names: Names {
            repertoire: Repertoire::AnyNonAscii,
            leading_underscore: LeadingUnderscore::Allowed,
        },
        numbers: NumberForms {
            // L7: `.5` and `5.`.
            leading_point: PointNumbers::Number,
            trailing_point: PointNumbers::Number,
            // L9: hex only; L10 `0o17` is TK_ILLEGAL.
            radix_integers: RadixIntegers::Hex,
            // L11: SQLITE_DIGIT_SEPARATOR.
            digit_separators: DigitSeparators::Underscore,
            // L12: `10K` is TK_ILLEGAL.
            length_multipliers: LengthMultipliers::Absent,
            // L13: a digit run followed by name bytes is TK_ILLEGAL.
            digit_led_run: DigitLedRun::Error,
        },
        parameters: ParameterStyles {
            dollar_number: false,
            colon_name: true,
            question_mark: true,
        },
        word_prefixes: Vec::new(),
    }
}

fn build() -> Dialect {
    let word = |text: &'static str| Word::other(text);
    let not = Word::from(Keyword::Not);
    // SCAFFOLD(M20-28): remove when SQLite registers ANSI's constructs one by one (D74).
    let mut builder = Dialect::builder("sqlite", lexical())
        .extends(&crate::ansi::dialect())
        // `LIMIT` and `RETURNING` are no names: `parse.y` has neither in its `%fallback ID` list.
        .reserve([word("PRAGMA"), word("LIMIT"), word("RETURNING")])
        // Not in the `literal-value` of SQLite's documentation (lang_expr.html), so names.
        .without_literal_words([
            Keyword::Localtime,
            Keyword::Localtimestamp,
            Keyword::CurrentUser,
            Keyword::SessionUser,
            Keyword::SystemUser,
            Keyword::CurrentRole,
            Keyword::CurrentCatalog,
            Keyword::CurrentSchema,
            Keyword::CurrentPath,
        ])
        // `main` is the default database; there is no catalog level above schema.
        .default_schema("main")
        .name_parts(2)
        .non_reserved([word("GLOB"), word("REGEXP"), word("MATCH")])
        .operator(OperatorLevel::Comparison, Operator::infix(Symbol::BangEq))
        .operator(OperatorLevel::Additive, Operator::infix(Symbol::Arrow))
        .operator(OperatorLevel::Additive, Operator::infix(Symbol::LongArrow))
        .statement(PragmaStatement);
    for text in ["GLOB", "REGEXP", "MATCH"] {
        builder = builder
            .operator(OperatorLevel::Predicate, Operator::infix(word(text)))
            .operator(
                OperatorLevel::Predicate,
                Operator::infix(Form::words([not.clone(), word(text)])),
            );
    }
    builder
        .build()
        .unwrap_or_else(|error| unreachable!("the sqlite dialect is valid: {error}"))
}

/// `PRAGMA [schema.]name [= value | (value)]`, SQLite's statement for reading and setting
/// settings. Its node kind is allocated for this type when the dialect is built.
#[derive(Debug)]
pub struct PragmaStatement;

impl SyntaxHook for PragmaStatement {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("PRAGMA"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&Terminal::Word(Word::other("PRAGMA")))?;
            p.name_path(NamePosition::Function)?;
            if p.eat(&Terminal::Symbol(Symbol::Eq))? {
                return pragma_value(p);
            }
            if p.eat(&Terminal::Symbol(Symbol::LParen))? {
                pragma_value(p)?;
                return p.expect(&Terminal::Symbol(Symbol::RParen));
            }
            Ok(())
        })
    }
}

/// A value: a signed number, a literal, or a word. A word is one SQLite does not reserve (`WAL`,
/// `users`), or one of the keywords its grammar takes here: `ON`, `DELETE` and `DEFAULT`.
fn pragma_value(p: &mut ParserApi<'_>) -> Result<(), Reported> {
    if p.eat(&Terminal::Symbol(Symbol::Minus))? || p.eat(&Terminal::Symbol(Symbol::Plus))? {
        return p.expect_number();
    }
    if p.eat(&Terminal::Literal)? || p.eat_bare_word()? {
        return Ok(());
    }
    for keyword in [Keyword::On, Keyword::Delete, Keyword::Default] {
        if p.eat(&Terminal::Word(Word::from(keyword)))? {
            return Ok(());
        }
    }
    Err(p.expected(Expectation::LiteralOrWord))
}

#[cfg(test)]
mod tests {
    use super::{PragmaStatement, dialect};
    use chronicle_authoring::{
        AddedConstruct, DialectForm, Expectation, Parse, ParseErrorKind, SyntaxElement, TextRange,
        TextSize, added_constructs, parse,
    };

    #[test]
    fn unqualified_names_are_in_main_and_names_have_two_parts() {
        assert_eq!(dialect().name_rules().default_schema(), Some("main"));
        assert_eq!(dialect().name_rules().name_parts(), 2);
    }

    /// The tree as `Kind@range "text"` lines, private kinds named by the dialect.
    fn snapshot(source: &str) -> Vec<String> {
        fn visit(parsed: &Parse, element: SyntaxElement, depth: usize, out: &mut Vec<String>) {
            let indent = "  ".repeat(depth);
            match element {
                SyntaxElement::Node(node) => {
                    out.push(format!(
                        "{indent}{}@{:?}",
                        parsed.kind_name(node.kind()),
                        node.text_range()
                    ));
                    for child in node.children_with_tokens() {
                        visit(parsed, child, depth + 1, out);
                    }
                }
                SyntaxElement::Token(token) => out.push(format!(
                    "{indent}{}@{:?} {:?}",
                    parsed.kind_name(token.kind()),
                    token.text_range(),
                    token.text()
                )),
            }
        }
        let parsed = parse(source, &dialect());
        assert!(
            parsed.errors().is_empty(),
            "{source}: {:?}",
            parsed.errors()
        );
        let mut out = Vec::new();
        visit(&parsed, SyntaxElement::Node(parsed.syntax()), 0, &mut out);
        out
    }

    fn span(start: u32, end: u32) -> TextRange {
        TextRange::new(TextSize::from(start), TextSize::from(end))
    }

    // The shapes below are the ones the `Rule` interpreter produced before the port; only the
    // node's name changed, from the rule's `Pragma` to the hook's type, `PragmaStatement`.

    /// An operator word is a keyword of the operator wherever it is consumed, even one SQLite does
    /// not reserve (D91). The input used to guess `Identifier` for an unreserved word.
    #[test]
    fn an_unreserved_operator_word_is_a_keyword_of_the_operator() {
        assert_eq!(
            snapshot("SELECT a NOT GLOB b"),
            [
                "Root@0..19",
                "  Query@0..19",
                "    Select@0..19",
                "      Keyword@0..6 \"SELECT\"",
                "      Whitespace@6..7 \" \"",
                "      SelectList@7..19",
                "        SelectItem@7..19",
                "          BinaryExpression@7..19",
                "            ColumnRef@7..8",
                "              Path@7..8",
                "                NameRef@7..8",
                "                  Identifier@7..8 \"a\"",
                "            Whitespace@8..9 \" \"",
                "            Keyword@9..12 \"NOT\"",
                "            Whitespace@12..13 \" \"",
                "            Keyword@13..17 \"GLOB\"",
                "            Whitespace@17..18 \" \"",
                "            ColumnRef@18..19",
                "              Path@18..19",
                "                NameRef@18..19",
                "                  Identifier@18..19 \"b\"",
            ]
        );
    }

    #[test]
    fn pragma_assigning_a_number() {
        assert_eq!(
            snapshot("PRAGMA foo = 1"),
            [
                "Root@0..14",
                "  PragmaStatement@0..14",
                "    Keyword@0..6 \"PRAGMA\"",
                "    Whitespace@6..7 \" \"",
                "    Path@7..10",
                "      NameRef@7..10",
                "        Identifier@7..10 \"foo\"",
                "    Whitespace@10..11 \" \"",
                "    Operator@11..12 \"=\"",
                "    Whitespace@12..13 \" \"",
                "    Number@13..14 \"1\"",
            ]
        );
    }

    #[test]
    fn pragma_with_a_schema() {
        assert_eq!(
            snapshot("PRAGMA main.user_version = 3"),
            [
                "Root@0..28",
                "  PragmaStatement@0..28",
                "    Keyword@0..6 \"PRAGMA\"",
                "    Whitespace@6..7 \" \"",
                "    Path@7..24",
                "      NameRef@7..11",
                "        Identifier@7..11 \"main\"",
                "      Dot@11..12 \".\"",
                "      NameRef@12..24",
                "        Identifier@12..24 \"user_version\"",
                "    Whitespace@24..25 \" \"",
                "    Operator@25..26 \"=\"",
                "    Whitespace@26..27 \" \"",
                "    Number@27..28 \"3\"",
            ]
        );
    }

    #[test]
    fn pragma_assigning_a_signed_number() {
        assert_eq!(
            snapshot("PRAGMA cache_size = -2000"),
            [
                "Root@0..25",
                "  PragmaStatement@0..25",
                "    Keyword@0..6 \"PRAGMA\"",
                "    Whitespace@6..7 \" \"",
                "    Path@7..17",
                "      NameRef@7..17",
                "        Identifier@7..17 \"cache_size\"",
                "    Whitespace@17..18 \" \"",
                "    Operator@18..19 \"=\"",
                "    Whitespace@19..20 \" \"",
                "    Operator@20..21 \"-\"",
                "    Number@21..25 \"2000\"",
            ]
        );
    }

    #[test]
    fn pragma_called_with_a_bare_word() {
        assert_eq!(
            snapshot("PRAGMA table_info(users)"),
            [
                "Root@0..24",
                "  PragmaStatement@0..24",
                "    Keyword@0..6 \"PRAGMA\"",
                "    Whitespace@6..7 \" \"",
                "    Path@7..17",
                "      NameRef@7..17",
                "        Identifier@7..17 \"table_info\"",
                "    LParen@17..18 \"(\"",
                "    Keyword@18..23 \"users\"",
                "    RParen@23..24 \")\"",
            ]
        );
    }

    #[test]
    fn pragma_assigning_a_bare_word() {
        assert_eq!(
            snapshot("PRAGMA journal_mode = WAL"),
            [
                "Root@0..25",
                "  PragmaStatement@0..25",
                "    Keyword@0..6 \"PRAGMA\"",
                "    Whitespace@6..7 \" \"",
                "    Path@7..19",
                "      NameRef@7..19",
                "        Identifier@7..19 \"journal_mode\"",
                "    Whitespace@19..20 \" \"",
                "    Operator@20..21 \"=\"",
                "    Whitespace@21..22 \" \"",
                "    Keyword@22..25 \"WAL\"",
            ]
        );
    }

    #[test]
    fn pragma_parses_through_its_hook_with_the_kind_allocated_for_it() {
        let sqlite = dialect();
        let kind = sqlite.syntax().hook_kind::<PragmaStatement>().unwrap();
        let parsed = parse("PRAGMA synchronous; PRAGMA foo = 1", &sqlite);
        assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
        let statements: Vec<_> = parsed
            .syntax()
            .children()
            .filter(|node| node.kind() == kind)
            .map(|node| node.text().to_string())
            .collect();
        assert_eq!(statements, ["PRAGMA synchronous", "PRAGMA foo = 1"]);
        assert_eq!(parsed.kind_name(kind), "PragmaStatement");
    }

    #[test]
    fn added_constructs_lists_the_pragma_hook() {
        let sqlite = dialect();
        let pragma = AddedConstruct {
            name: "PragmaStatement".to_owned(),
            form: DialectForm::Statement,
            kind: sqlite.syntax().hook_kind::<PragmaStatement>().unwrap(),
        };
        let added = added_constructs(sqlite.syntax());
        assert_eq!(
            added
                .iter()
                .filter(|construct| **construct == pragma)
                .count(),
            1,
            "{added:?}"
        );
    }

    #[test]
    fn a_missing_pragma_value_is_a_literal_or_a_word_after_the_equals_sign() {
        let errors = parse("PRAGMA foreign_keys =", &dialect())
            .into_result()
            .unwrap_err();
        assert_eq!(
            errors.first().kind(),
            &ParseErrorKind::UnexpectedEof {
                expected: Expectation::LiteralOrWord
            }
        );
        assert_eq!(errors.first().span(), span(21, 21));
    }

    #[test]
    fn a_pragma_value_that_is_not_a_literal_or_a_word_is_reported_at_that_token() {
        for (source, at) in [
            ("PRAGMA foreign_keys = (", span(22, 23)),
            ("PRAGMA x = FROM", span(11, 15)),
        ] {
            let errors = parse(source, &dialect()).into_result().unwrap_err();
            assert!(
                matches!(
                    errors.first().kind(),
                    ParseErrorKind::UnexpectedToken { .. }
                ),
                "{source}: {:?}",
                errors.first()
            );
            assert_eq!(
                errors.first().expected(),
                Some(&Expectation::LiteralOrWord),
                "{source}"
            );
            assert_eq!(errors.first().span(), at, "{source}");
        }
    }

    #[test]
    fn a_sign_must_be_followed_by_a_number() {
        let errors = parse("PRAGMA cache_size = -", &dialect())
            .into_result()
            .unwrap_err();
        assert_eq!(
            errors.first().kind(),
            &ParseErrorKind::UnexpectedEof {
                expected: Expectation::Number
            }
        );
        assert_eq!(errors.first().span(), span(21, 21));
        let errors = parse("PRAGMA cache_size = -'a'", &dialect())
            .into_result()
            .unwrap_err();
        assert_eq!(errors.first().expected(), Some(&Expectation::Number));
        assert_eq!(errors.first().span(), span(21, 24));
    }
}
