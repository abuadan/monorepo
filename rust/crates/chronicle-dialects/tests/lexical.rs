//! The lexical fixture: how each built-in dialect lexes every Clause 5 item outside the common
//! lexical set (D91). Each row is an example from the classification matrix in
//! `.scratch/chronicle-m20-base/research-q2-sql-clause-5.md` §3, lexed in `ansi` and in each
//! built-in dialect, with the kind, text, error and span of every token (R11).
//!
//! A Snowflake reading that rests only on Snowflake's editor grammar (research-q2-snowflake-
//! corroboration.md §5) is marked unverified, with the worksheet query that would confirm it (§4).

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::{
    Dialect, LexErrorKind, Lexer, SourceText, TextRange, TextSize, TokenKind,
};
use chronicle_dialects::{ansi, postgres, snowflake, sqlite};

type Tok = (TokenKind, &'static str, Option<LexErrorKind>);

const fn word(text: &'static str) -> Tok {
    (TokenKind::Word, text, None)
}
const fn number(text: &'static str) -> Tok {
    (TokenKind::Number, text, None)
}
const fn string(text: &'static str) -> Tok {
    (TokenKind::String, text, None)
}
const fn quoted(text: &'static str) -> Tok {
    (TokenKind::QuotedIdentifier, text, None)
}
const fn op(text: &'static str) -> Tok {
    (TokenKind::Operator, text, None)
}
const fn space(text: &'static str) -> Tok {
    (TokenKind::Whitespace, text, None)
}
const fn parameter(text: &'static str) -> Tok {
    (TokenKind::Parameter, text, None)
}
/// A character neither in the common set nor declared: an error token (D91).
const fn undeclared(text: &'static str) -> Tok {
    (
        TokenKind::Unknown,
        text,
        Some(LexErrorKind::UnexpectedCharacter),
    )
}
const fn bad_name(text: &'static str) -> Tok {
    (TokenKind::Word, text, Some(LexErrorKind::InvalidName))
}
const fn bad_number(text: &'static str) -> Tok {
    (TokenKind::Number, text, Some(LexErrorKind::MalformedNumber))
}

/// One dialect's reading of an example.
enum Reading {
    /// Backed by the dialect's documentation or source.
    Verified(Vec<Tok>),
    /// Backed only by Snowflake's editor grammar; `query` is the worksheet query that confirms it.
    Unverified {
        tokens: Vec<Tok>,
        query: &'static str,
    },
}

use Reading::Verified;

impl Reading {
    fn tokens(&self) -> &[Tok] {
        match self {
            Self::Verified(tokens) | Self::Unverified { tokens, .. } => tokens,
        }
    }
}

struct Row {
    item: &'static str,
    example: &'static str,
    ansi: Vec<Tok>,
    postgres: Vec<Tok>,
    snowflake: Reading,
    sqlite: Vec<Tok>,
}

const LBRACKET: Tok = (TokenKind::LBracket, "[", None);
const RBRACKET: Tok = (TokenKind::RBracket, "]", None);
const LINE_COMMENT: Tok = (TokenKind::LineComment, "-- c", None);
const BLOCK_COMMENT: Tok = (TokenKind::BlockComment, "/* c */", None);

/// A string with no closing quote: a `Word` carrying the error.
const fn unterminated(text: &'static str) -> Tok {
    (
        TokenKind::Word,
        text,
        Some(LexErrorKind::UnterminatedString),
    )
}

fn rows() -> Vec<Row> {
    vec![
        Row {
            item: "S5",
            example: "a:b",
            ansi: vec![word("a"), op(":"), word("b")],
            postgres: vec![word("a"), op(":"), word("b")],
            snowflake: Verified(vec![word("a"), op(":"), word("b")]),
            sqlite: vec![word("a"), parameter(":b")],
        },
        Row {
            item: "S6",
            example: "?",
            ansi: vec![op("?")],
            postgres: vec![op("?")],
            snowflake: Verified(vec![op("?")]),
            sqlite: vec![parameter("?")],
        },
        Row {
            item: "S7",
            example: "a[1]",
            ansi: vec![word("a"), LBRACKET, number("1"), RBRACKET],
            postgres: vec![word("a"), LBRACKET, number("1"), RBRACKET],
            snowflake: Verified(vec![word("a"), LBRACKET, number("1"), RBRACKET]),
            sqlite: vec![word("a"), quoted("[1]")],
        },
        Row {
            item: "S10",
            example: "{a}",
            ansi: vec![op("{"), word("a"), op("}")],
            postgres: vec![undeclared("{"), word("a"), undeclared("}")],
            snowflake: Verified(vec![op("{"), word("a"), op("}")]),
            sqlite: vec![undeclared("{"), word("a"), undeclared("}")],
        },
        Row {
            item: "S11",
            example: "a$b",
            ansi: vec![word("a"), op("$"), word("b")],
            postgres: vec![word("a$b")],
            snowflake: Verified(vec![word("a$b")]),
            sqlite: vec![word("a$b")],
        },
        Row {
            item: "D4",
            example: "a->b",
            ansi: vec![word("a"), op("->"), word("b")],
            postgres: vec![word("a"), op("->"), word("b")],
            snowflake: Verified(vec![word("a"), op("->"), word("b")]),
            sqlite: vec![word("a"), op("->"), word("b")],
        },
        Row {
            item: "D9",
            example: "{- a -}",
            ansi: vec![op("{-"), space(" "), word("a"), space(" "), op("-}")],
            postgres: vec![
                undeclared("{"),
                op("-"),
                space(" "),
                word("a"),
                space(" "),
                op("-"),
                undeclared("}"),
            ],
            snowflake: Verified(vec![op("{-"), space(" "), word("a"), space(" "), op("-}")]),
            sqlite: vec![
                undeclared("{"),
                op("-"),
                space(" "),
                word("a"),
                space(" "),
                op("-"),
                undeclared("}"),
            ],
        },
        Row {
            item: "!= (not Clause 5)",
            example: "a!=b",
            ansi: vec![word("a"), undeclared("!"), op("="), word("b")],
            postgres: vec![word("a"), op("!="), word("b")],
            snowflake: Verified(vec![word("a"), op("!="), word("b")]),
            sqlite: vec![word("a"), op("!="), word("b")],
        },
        Row {
            item: "P1",
            example: "a\u{A0}b",
            ansi: vec![word("a"), space("\u{A0}"), word("b")],
            postgres: vec![word("a\u{A0}b")],
            snowflake: Reading::Unverified {
                tokens: vec![bad_name("a\u{A0}b")],
                query: "EXECUTE IMMEDIATE 'SELECT 1' || CHR(160) || 'AS x';",
            },
            sqlite: vec![word("a\u{A0}b")],
        },
        Row {
            item: "P2",
            example: "5--3",
            ansi: vec![number("5"), (TokenKind::LineComment, "--3", None)],
            postgres: vec![number("5"), (TokenKind::LineComment, "--3", None)],
            snowflake: Verified(vec![number("5"), (TokenKind::LineComment, "--3", None)]),
            sqlite: vec![number("5"), (TokenKind::LineComment, "--3", None)],
        },
        Row {
            item: "P4",
            example: "/* a /* b */ c */",
            ansi: vec![(TokenKind::BlockComment, "/* a /* b */ c */", None)],
            postgres: vec![(TokenKind::BlockComment, "/* a /* b */ c */", None)],
            snowflake: Verified(vec![
                (TokenKind::BlockComment, "/* a /* b */", None),
                space(" "),
                word("c"),
                space(" "),
                (TokenKind::Star, "*", None),
                op("/"),
            ]),
            sqlite: vec![
                (TokenKind::BlockComment, "/* a /* b */", None),
                space(" "),
                word("c"),
                space(" "),
                (TokenKind::Star, "*", None),
                op("/"),
            ],
        },
        Row {
            item: "L1",
            example: r"'a\'b'",
            ansi: vec![
                string(r"'a\'"),
                word("b"),
                (TokenKind::Word, "'", Some(LexErrorKind::UnterminatedString)),
            ],
            postgres: vec![
                string(r"'a\'"),
                word("b"),
                (TokenKind::Word, "'", Some(LexErrorKind::UnterminatedString)),
            ],
            snowflake: Verified(vec![string(r"'a\'b'")]),
            sqlite: vec![
                string(r"'a\'"),
                word("b"),
                (TokenKind::Word, "'", Some(LexErrorKind::UnterminatedString)),
            ],
        },
        Row {
            item: "L2",
            example: "'a'\n'b'",
            ansi: vec![string("'a'\n'b'")],
            postgres: vec![string("'a'\n'b'")],
            snowflake: Reading::Unverified {
                tokens: vec![string("'a'"), space("\n"), string("'b'")],
                query: "EXECUTE IMMEDIATE 'SELECT ''a''' || CHR(10) || '''b'' AS v';",
            },
            sqlite: vec![string("'a'"), space("\n"), string("'b'")],
        },
        Row {
            item: "L2 (line comment)",
            example: "'a' -- c\n'b'",
            ansi: vec![string("'a' -- c\n'b'")],
            postgres: vec![string("'a' -- c\n'b'")],
            snowflake: Reading::Unverified {
                tokens: vec![
                    string("'a'"),
                    space(" "),
                    LINE_COMMENT,
                    space("\n"),
                    string("'b'"),
                ],
                query: "EXECUTE IMMEDIATE 'SELECT ''a'' -- c' || CHR(10) || '''b'' AS v';",
            },
            sqlite: vec![
                string("'a'"),
                space(" "),
                LINE_COMMENT,
                space("\n"),
                string("'b'"),
            ],
        },
        Row {
            item: "L2 (block comment)",
            example: "'a' /* c */\n'b'",
            ansi: vec![string("'a' /* c */\n'b'")],
            // Postgres's gap allows only `--` comments (`scan.l`).
            postgres: vec![
                string("'a'"),
                space(" "),
                BLOCK_COMMENT,
                space("\n"),
                string("'b'"),
            ],
            snowflake: Reading::Unverified {
                tokens: vec![
                    string("'a'"),
                    space(" "),
                    BLOCK_COMMENT,
                    space("\n"),
                    string("'b'"),
                ],
                query: "EXECUTE IMMEDIATE 'SELECT ''a'' /* c */' || CHR(10) || '''b'' AS v';",
            },
            sqlite: vec![
                string("'a'"),
                space(" "),
                BLOCK_COMMENT,
                space("\n"),
                string("'b'"),
            ],
        },
        Row {
            item: "L2 (unclosed part)",
            example: "'a'\n'b",
            ansi: vec![string("'a'"), space("\n"), unterminated("'b")],
            postgres: vec![string("'a'"), space("\n"), unterminated("'b")],
            snowflake: Verified(vec![string("'a'"), space("\n"), unterminated("'b")]),
            sqlite: vec![string("'a'"), space("\n"), unterminated("'b")],
        },
        Row {
            item: "L2 (same line)",
            example: "'a' 'b'",
            ansi: vec![string("'a'"), space(" "), string("'b'")],
            postgres: vec![string("'a'"), space(" "), string("'b'")],
            snowflake: Verified(vec![string("'a'"), space(" "), string("'b'")]),
            sqlite: vec![string("'a'"), space(" "), string("'b'")],
        },
        Row {
            item: "L3",
            example: "_utf8'x'",
            ansi: vec![string("_utf8'x'")],
            postgres: vec![word("_utf8"), string("'x'")],
            snowflake: Reading::Unverified {
                tokens: vec![word("_utf8"), string("'x'")],
                query: "SELECT _utf8'x' AS v;",
            },
            sqlite: vec![word("_utf8"), string("'x'")],
        },
        Row {
            item: "L4",
            example: "N'x'",
            ansi: vec![string("N'x'")],
            postgres: vec![string("N'x'")],
            snowflake: Reading::Unverified {
                tokens: vec![word("N"), string("'x'")],
                query: "SELECT N'x' AS v;",
            },
            sqlite: vec![word("N"), string("'x'")],
        },
        Row {
            item: "L5",
            example: "U&'x'",
            ansi: vec![string("U&'x'")],
            postgres: vec![string("U&'x'")],
            snowflake: Verified(vec![word("U"), op("&"), string("'x'")]),
            sqlite: vec![word("U"), op("&"), string("'x'")],
        },
        Row {
            item: "L6",
            example: "X'1F'",
            ansi: vec![string("X'1F'")],
            postgres: vec![string("X'1F'")],
            snowflake: Verified(vec![string("X'1F'")]),
            sqlite: vec![string("X'1F'")],
        },
        Row {
            item: "N6",
            example: "U&\"x\"",
            ansi: vec![quoted("U&\"x\"")],
            postgres: vec![quoted("U&\"x\"")],
            snowflake: Verified(vec![word("U"), op("&"), quoted("\"x\"")]),
            sqlite: vec![word("U"), op("&"), quoted("\"x\"")],
        },
        Row {
            item: "L7 (.5)",
            example: ".5",
            ansi: vec![number(".5")],
            postgres: vec![number(".5")],
            snowflake: Verified(vec![number(".5")]),
            sqlite: vec![number(".5")],
        },
        Row {
            item: "L7 (5.)",
            example: "5.",
            ansi: vec![number("5.")],
            postgres: vec![number("5.")],
            snowflake: Reading::Unverified {
                tokens: vec![number("5.")],
                query: "SELECT 5. AS a, 5.e1 AS b;",
            },
            sqlite: vec![number("5.")],
        },
        Row {
            item: "L7 (1..2)",
            example: "1..2",
            ansi: vec![number("1"), op(".."), number("2")],
            postgres: vec![number("1"), op(".."), number("2")],
            snowflake: Verified(vec![number("1"), op(".."), number("2")]),
            sqlite: vec![number("1"), op(".."), number("2")],
        },
        Row {
            item: "L7 (t.5)",
            example: "t.5",
            ansi: vec![word("t"), (TokenKind::Dot, ".", None), number("5")],
            postgres: vec![word("t"), (TokenKind::Dot, ".", None), number("5")],
            snowflake: Verified(vec![word("t"), (TokenKind::Dot, ".", None), number("5")]),
            sqlite: vec![word("t"), (TokenKind::Dot, ".", None), number("5")],
        },
        Row {
            item: "L9",
            example: "0x1F",
            ansi: vec![number("0x1F")],
            postgres: vec![number("0x1F")],
            snowflake: Reading::Unverified {
                tokens: vec![number("0"), word("x1F")],
                query: "SELECT 0x1F AS v, SYSTEM$TYPEOF(0x1F) AS t;",
            },
            sqlite: vec![number("0x1F")],
        },
        Row {
            item: "L10 (0o)",
            example: "0o17",
            ansi: vec![number("0o17")],
            postgres: vec![number("0o17")],
            snowflake: Reading::Unverified {
                tokens: vec![number("0"), word("o17")],
                query: "SELECT 0o17 AS a, 0b101 AS b;",
            },
            sqlite: vec![bad_number("0o17")],
        },
        Row {
            item: "L10 (0b)",
            example: "0b101",
            ansi: vec![number("0b101")],
            postgres: vec![number("0b101")],
            snowflake: Reading::Unverified {
                tokens: vec![number("0"), word("b101")],
                query: "SELECT 0o17 AS a, 0b101 AS b;",
            },
            sqlite: vec![bad_number("0b101")],
        },
        Row {
            item: "L11",
            example: "1_000",
            ansi: vec![number("1_000")],
            postgres: vec![number("1_000")],
            snowflake: Reading::Unverified {
                tokens: vec![number("1"), word("_000")],
                query: "SELECT 1_000 AS v;",
            },
            sqlite: vec![number("1_000")],
        },
        Row {
            item: "L12",
            example: "10K",
            ansi: vec![number("10K")],
            postgres: vec![bad_number("10K")],
            snowflake: Reading::Unverified {
                tokens: vec![number("10"), word("K")],
                query: "SELECT 10K AS v;",
            },
            sqlite: vec![bad_number("10K")],
        },
        Row {
            item: "L13",
            example: "1abc",
            ansi: vec![bad_number("1abc")],
            postgres: vec![bad_number("1abc")],
            snowflake: Reading::Unverified {
                tokens: vec![number("1"), word("abc")],
                query: "SELECT 1abc;",
            },
            sqlite: vec![bad_number("1abc")],
        },
        Row {
            item: "N1 (non-ASCII)",
            example: "café",
            ansi: vec![word("café")],
            postgres: vec![word("café")],
            snowflake: Verified(vec![bad_name("café")]),
            sqlite: vec![word("café")],
        },
        Row {
            item: "N1 (leading _)",
            example: "_x",
            ansi: vec![bad_name("_x")],
            postgres: vec![word("_x")],
            snowflake: Verified(vec![word("_x")]),
            sqlite: vec![word("_x")],
        },
        Row {
            item: "N5",
            example: "\"x\"",
            ansi: vec![quoted("\"x\"")],
            postgres: vec![quoted("\"x\"")],
            snowflake: Verified(vec![quoted("\"x\"")]),
            sqlite: vec![quoted("\"x\"")],
        },
        Row {
            item: "N9",
            example: ":name",
            ansi: vec![op(":"), word("name")],
            postgres: vec![op(":"), word("name")],
            snowflake: Verified(vec![op(":"), word("name")]),
            sqlite: vec![parameter(":name")],
        },
    ]
}

/// `(kind, text, error, span)` for every token of `source` in `dialect`.
fn lex(
    source: &str,
    dialect: &Dialect,
) -> Vec<(TokenKind, String, Option<LexErrorKind>, TextRange)> {
    Lexer::new(
        SourceText::try_from(source).unwrap(),
        dialect.checked_lexical(),
    )
    .map(|token| {
        (
            token.kind(),
            token.text().to_owned(),
            token.error(),
            token.span(),
        )
    })
    .collect()
}

/// The expected tokens with their spans, which follow from the texts: tokens cover the source.
fn expected(tokens: &[Tok]) -> Vec<(TokenKind, String, Option<LexErrorKind>, TextRange)> {
    let mut start = TextSize::from(0);
    tokens
        .iter()
        .map(|&(kind, text, error)| {
            let end = start + TextSize::of(text);
            let span = TextRange::new(start, end);
            start = end;
            (kind, text.to_owned(), error, span)
        })
        .collect()
}

#[test]
fn every_item_outside_the_common_set_lexes_as_each_dialect_declares() {
    let dialects = [
        ("ansi", ansi::dialect()),
        ("postgres", postgres::dialect()),
        ("snowflake", snowflake::dialect()),
        ("sqlite", sqlite::dialect()),
    ];
    let mut failures = Vec::new();
    for row in rows() {
        let readings = [
            &row.ansi[..],
            &row.postgres,
            row.snowflake.tokens(),
            &row.sqlite,
        ];
        for ((name, dialect), tokens) in dialects.iter().zip(readings) {
            let concatenated: String = tokens.iter().map(|(_, text, _)| *text).collect();
            assert_eq!(
                concatenated, row.example,
                "{} in {name}: the row's tokens",
                row.item
            );
            let actual = lex(row.example, dialect);
            if actual != expected(tokens) {
                failures.push(format!(
                    "{} `{}` in {name}:\n  expected {:?}\n  actual   {:?}",
                    row.item,
                    row.example.escape_debug(),
                    expected(tokens),
                    actual
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every Snowflake reading that rests only on the editor grammar names its confirming query, and
/// those are exactly the items the corroboration left unconfirmed at server level.
#[test]
fn snowflake_readings_from_the_editor_grammar_alone_are_listed_as_unverified() {
    let unverified: Vec<_> = rows()
        .into_iter()
        .filter_map(|row| match row.snowflake {
            Reading::Unverified { query, .. } => {
                assert!(query.starts_with("SELECT") || query.starts_with("EXECUTE"));
                Some(row.item)
            }
            Reading::Verified(_) => None,
        })
        .collect();
    assert_eq!(
        unverified,
        [
            "P1",
            "L2",
            "L2 (line comment)",
            "L2 (block comment)",
            "L3",
            "L4",
            "L7 (5.)",
            "L9",
            "L10 (0o)",
            "L10 (0b)",
            "L11",
            "L12",
            "L13"
        ]
    );
}

fn built_in_dialects() -> [(&'static str, Dialect); 4] {
    [
        ("ansi", ansi::dialect()),
        ("postgres", postgres::dialect()),
        ("snowflake", snowflake::dialect()),
        ("sqlite", sqlite::dialect()),
    ]
}

/// No unclassified token reaches the parser (D91): every printable ASCII character, alone, lexes
/// as a token of a lexical kind, or as an error token, in every built-in dialect.
#[test]
fn every_printable_ascii_character_is_classified_or_an_error_in_every_dialect() {
    let mut failures = Vec::new();
    for (name, dialect) in built_in_dialects() {
        for byte in b'!'..=b'~' {
            let text = char::from(byte).to_string();
            for (kind, token, error, _) in lex(&text, &dialect) {
                let classified = match kind {
                    // An error token is classified as an error.
                    TokenKind::Unknown => error == Some(LexErrorKind::UnexpectedCharacter),
                    TokenKind::Word
                    | TokenKind::QuotedIdentifier
                    | TokenKind::Number
                    | TokenKind::String
                    | TokenKind::Comma
                    | TokenKind::Dot
                    | TokenKind::Star
                    | TokenKind::LParen
                    | TokenKind::RParen
                    | TokenKind::LBracket
                    | TokenKind::RBracket
                    | TokenKind::Semicolon
                    | TokenKind::Operator
                    | TokenKind::Parameter
                    | TokenKind::PrefixedWord
                    | TokenKind::Whitespace
                    | TokenKind::LineComment
                    | TokenKind::BlockComment => true,
                };
                if !classified {
                    failures.push(format!("{name} {token:?}: {kind:?} {error:?}"));
                }
                // A character the set or the dialect covers is never an error token.
                let covered = Symbol::custom(&text).is_ok_and(|symbol| {
                    symbol.is_scanned_by_default() || dialect.lexical().declares(&symbol)
                });
                if covered && kind == TokenKind::Unknown {
                    failures.push(format!("{name} {token:?}: covered, but lexed as Unknown"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Snowflake declares `@` as a word prefix: `@stage` is one token, and a gap or a comment between
/// `@` and the word leaves two significant tokens (M20-23).
#[test]
fn snowflake_reads_at_and_a_directly_following_word_as_one_prefixed_word() {
    let snowflake = snowflake::dialect();
    let prefixed = (TokenKind::PrefixedWord, "@stage", None);
    assert_eq!(lex("@stage", &snowflake), expected(&[prefixed]));
    assert_eq!(
        lex("@ stage", &snowflake),
        expected(&[undeclared("@"), space(" "), word("stage")])
    );
    assert_eq!(
        lex("@/*x*/stage", &snowflake),
        expected(&[
            undeclared("@"),
            (TokenKind::BlockComment, "/*x*/", None),
            word("stage")
        ])
    );
    for (name, dialect) in built_in_dialects() {
        if name != "snowflake" {
            assert_eq!(
                lex("@stage", &dialect)[0].0,
                TokenKind::Unknown,
                "{name}: `@` is not declared"
            );
        }
    }
}
