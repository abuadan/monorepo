//! The words that begin the new statements are words other statements hold (`SET`, `VALUES`), and a
//! statement's first word is where recovery starts again after stray punctuation. The errors of a
//! broken `UPDATE` or `INSERT` are those of any other word there: Postgres reserves neither word.

use super::*;

fn name(text: &str) -> FoundToken {
    FoundToken::Identifier(text.into())
}

fn unexpected(found: FoundToken, expected: Expectation) -> ParseErrorKind {
    ParseErrorKind::UnexpectedToken { found, expected }
}

fn ended(expected: Expectation) -> ParseErrorKind {
    ParseErrorKind::UnexpectedEof { expected }
}

/// `source` has this one error, wherever its statement stands in a file.
fn has(source: &str, kind: ParseErrorKind, span: Range<usize>) {
    assert_eq!(errors(source), [(kind.clone(), span.clone())], "{source}");
    // An error at the end of input is another one with a statement after it.
    if !span.is_empty() {
        let followed = format!("{source}; SELECT 1");
        assert_eq!(errors(&followed), [(kind, span)], "{followed}");
    }
}

fn value_or_default() -> Expectation {
    Expectation::Either {
        what: Box::new(Expectation::Expression),
        or: [Terminal::Word(Word::other("DEFAULT"))].into(),
    }
}

#[test]
fn a_broken_update_says_where_it_goes_wrong() {
    let column = || Expectation::Name(NamePosition::Column);
    has("UPDATE t SET", ended(column()), 12..12);
    // `SET` may name a table, but no table is followed by this.
    let table = || Expectation::Name(NamePosition::Table);
    has("UPDATE SET a = 1", unexpected(name("SET"), table()), 7..10);
    has("UPDATE t SET a", ended(symbol(Symbol::Eq)), 14..14);
    has("UPDATE t SET a =", ended(value_or_default()), 16..16);
    has(
        "UPDATE t a b SET x = 1",
        unexpected(name("b"), word("SET")),
        11..12,
    );
    has(
        "UPDATE t x = 1 SET a = 2",
        unexpected(FoundToken::Symbol(Symbol::Eq), word("SET")),
        11..12,
    );
    has(
        "UPDATE t SET a = 1 SET b = 2",
        unexpected(name("SET"), statement_end()),
        19..22,
    );
    has(
        "UPDATE t SET = 1",
        unexpected(FoundToken::Symbol(Symbol::Eq), column()),
        13..14,
    );
    has(
        "UPDATE t SET a = 1, SET b = 2",
        unexpected(name("b"), symbol(Symbol::Eq)),
        24..25,
    );
    has(
        "UPDATE t SET a = 1 b = 2",
        unexpected(name("b"), statement_end()),
        19..20,
    );
    let from_set = clean("UPDATE t SET a = 1 FROM SET").syntax().to_owned();
    let tables = from_set
        .descendants()
        .filter(|node| node.kind() == SyntaxKind::TableReference);
    assert_eq!(tables.last().unwrap().text().to_string(), "SET");
    has(
        "MERGE INTO t USING s ON a WHEN MATCHED THEN UPDATE a = 1",
        unexpected(name("a"), word("SET")),
        51..52,
    );
}

#[test]
fn a_broken_insert_says_where_it_goes_wrong() {
    let open = || symbol(Symbol::LParen);
    let close = || symbol(Symbol::RParen);
    let value = value_or_default;
    let closer = || FoundToken::Symbol(Symbol::RParen);
    has("INSERT INTO t VALUES", ended(open()), 20..20);
    has(
        "INSERT INTO t VALUES 1",
        unexpected(FoundToken::Number, open()),
        21..22,
    );
    has(
        "INSERT INTO t VALUES ()",
        unexpected(closer(), value()),
        22..23,
    );
    has(
        "INSERT INTO t VALUES (1,)",
        unexpected(closer(), value()),
        24..25,
    );
    has("INSERT INTO t VALUES (1", ended(close()), 23..23);
    has(
        "INSERT INTO t VALUES (1) (2)",
        unexpected(FoundToken::Symbol(Symbol::LParen), statement_end()),
        25..26,
    );
    has("INSERT INTO t VALUES (1),", ended(open()), 25..25);
    has(
        "INSERT INTO t (a, VALUES (1)",
        unexpected(FoundToken::Symbol(Symbol::LParen), close()),
        25..26,
    );
    has(
        "INSERT INTO t (a) x VALUES (1)",
        unexpected(name("x"), word("VALUES")),
        18..19,
    );
    // `VALUES` may name a table, but no table is followed by a value in brackets.
    has(
        "INSERT INTO VALUES (1)",
        unexpected(name("VALUES"), Expectation::Name(NamePosition::Table)),
        12..18,
    );
    has(
        "INSERT t VALUES (1)",
        unexpected(name("t"), word("INTO")),
        7..8,
    );
    has(
        "INSERT INTO t VALUES (1) VALUES (2)",
        unexpected(name("VALUES"), statement_end()),
        25..31,
    );
    has(
        "INSERT INTO t VALUES (1) SET a = 1",
        unexpected(name("SET"), statement_end()),
        25..28,
    );
    has("INSERT INTO t DEFAULT", ended(word("VALUES")), 21..21);
    has(
        "INSERT INTO t SELECT 1 VALUES (1)",
        unexpected(FoundToken::Symbol(Symbol::LParen), statement_end()),
        30..31,
    );
    has(
        "INSERT INTO t (a b) VALUES (1)",
        unexpected(name("b"), close()),
        17..18,
    );
}

/// After stray punctuation at a statement's start the parse goes on at the next word that begins a
/// statement, wherever it stands. The new first words are such words, so the rest of a broken
/// `UPDATE` or `INSERT` can be read as a `SET` or a `VALUES` and have an error of its own.
#[test]
fn stray_punctuation_before_a_new_first_word_can_give_a_second_error() {
    let stray = |symbol| {
        unexpected(
            FoundToken::Symbol(symbol),
            Expectation::Statement(["SELECT", "VALUES", "TABLE"].map(Word::other).into()),
        )
    };
    assert_eq!(
        errors("SELECT 1; ) t SET a = 1, b = 2"),
        [
            (stray(Symbol::RParen), 10..11),
            (
                unexpected(FoundToken::Symbol(Symbol::Eq), statement_end()),
                27..28,
            ),
        ]
    );
    assert_eq!(
        errors("SELECT 1; ) INTO t VALUES (1) RETURNING a"),
        [
            (stray(Symbol::RParen), 10..11),
            (
                unexpected(
                    FoundToken::Keyword(Word::other("RETURNING")),
                    statement_end(),
                ),
                30..39
            ),
        ]
    );
    assert_eq!(
        errors("SELECT 1; , comment text"),
        [
            (stray(Symbol::Comma), 10..11),
            (unexpected(name("text"), word("ON")), 20..24),
        ]
    );
}
