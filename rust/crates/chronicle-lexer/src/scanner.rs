//! Raw token dispatch and token-family scanners.

use super::cursor::Cursor;
use crate::{
    DollarQuotes, IdentifierQuote, LexErrorKind, LexicalConfig, RawKind, RawToken, Symbol,
    dollar_delimiter,
};

pub(super) fn next_token(cursor: &mut Cursor<'_>, config: &LexicalConfig) -> Option<RawToken> {
    let start = cursor.offset();
    let byte = cursor.peek()?;
    let (kind, error) = match byte {
        b if b.is_ascii_whitespace() => scan_whitespace(cursor),
        b'-' if cursor.starts_with("--") => scan_line_comment(cursor),
        b'/' if cursor.starts_with("/*") => scan_block_comment(cursor, config),
        b'\'' => scan_quoted_candidate(cursor, config),
        b'"' if config.has_quote(IdentifierQuote::DoubleQuote) => {
            scan_quoted_candidate(cursor, config)
        }
        b'`' if config.has_quote(IdentifierQuote::Backtick) => {
            scan_quoted_candidate(cursor, config)
        }
        b'[' if bracket_quotes_here(cursor, config) => scan_quoted_candidate(cursor, config),
        b'?' if config.parameters.question_mark => scan_parameter(cursor, |b| b.is_ascii_digit()),
        b'$' if config.parameters.dollar_number && next_is(cursor, |b| b.is_ascii_digit()) => {
            scan_parameter(cursor, |b| b.is_ascii_digit())
        }
        b':' if config.parameters.colon_name
            && !cursor.starts_with("::")
            && next_is(cursor, is_word_byte) =>
        {
            scan_parameter(cursor, is_word_byte)
        }
        b'0'..=b'9' => scan_number_candidate(cursor),
        b'$' if config.dollar_quotes == DollarQuotes::Strings
            && let Some(delimiter) = dollar_delimiter(cursor.remaining()) =>
        {
            scan_dollar_quoted_candidate(cursor, delimiter)
        }
        _ if cursor.remaining().chars().next().is_some_and(is_word_char) => {
            scan_word_candidate(cursor, config)
        }
        _ => scan_punctuation(cursor, config),
    };
    Some(RawToken {
        kind,
        len: cursor.offset() - start,
        error,
    })
}

/// Whether the `[` at the cursor opens a quoted identifier.
///
/// A dialect that declares only `Bracket` quoting always reads `[` that way, and one that declares
/// only subscripts never does. A dialect that declares both reads `[` as a subscript when it is
/// written directly after something that can be subscripted (a name, a quoted name, `)` or `]`),
/// and as a quoted identifier everywhere else. The declarations are independent, so a dialect can
/// have both if an ISO SQL edition ever needs it.
fn bracket_quotes_here(cursor: &Cursor<'_>, config: &LexicalConfig) -> bool {
    if !config.has_quote(IdentifierQuote::Bracket) {
        return false;
    }
    if !config.subscripts {
        return true;
    }
    let subscriptable = cursor.previous_byte().is_some_and(|byte| {
        is_word_byte(byte) || byte >= 0x80 || matches!(byte, b')' | b']' | b'"' | b'`')
    });
    !subscriptable
}

/// A character that continues a word or a number candidate: `1eg3`, `$ign` and `café` are each one
/// candidate, and classification decides what it is.
fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '$'
}

/// An ASCII byte of a parameter name (`:name`), and the end of a name that a `[` can subscript.
fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Whether the byte after the next one satisfies `predicate`.
fn next_is(cursor: &Cursor<'_>, predicate: impl Fn(u8) -> bool) -> bool {
    cursor.peek_nth(1).is_some_and(predicate)
}

fn scan_whitespace(cursor: &mut Cursor<'_>) -> (RawKind, Option<LexErrorKind>) {
    cursor.eat_while(|byte| byte.is_ascii_whitespace());
    (RawKind::Whitespace, None)
}

fn scan_line_comment(cursor: &mut Cursor<'_>) -> (RawKind, Option<LexErrorKind>) {
    cursor.advance_by(2);
    cursor.eat_while(|byte| byte != b'\n');
    (RawKind::LineComment, None)
}

fn scan_block_comment(
    cursor: &mut Cursor<'_>,
    config: &LexicalConfig,
) -> (RawKind, Option<LexErrorKind>) {
    cursor.advance_by(2);
    let mut depth = 1_usize;
    while depth > 0 && cursor.peek().is_some() {
        if config.nested_block_comments && cursor.starts_with("/*") {
            depth += 1;
            cursor.advance_by(2);
        } else if cursor.starts_with("*/") {
            depth -= 1;
            cursor.advance_by(2);
        } else {
            let width = cursor.current_char_len();
            cursor.advance_by(width);
        }
    }
    let error = (depth > 0).then_some(LexErrorKind::UnterminatedBlockComment);
    (RawKind::BlockComment, error)
}

/// A placeholder: the next byte is its sigil, then bytes `tail` accepts (`$1`, `:name`, `?`, `?2`).
fn scan_parameter(
    cursor: &mut Cursor<'_>,
    tail: impl Fn(u8) -> bool,
) -> (RawKind, Option<LexErrorKind>) {
    cursor.advance_by(1);
    cursor.eat_while(tail);
    (RawKind::Parameter, None)
}

#[allow(
    clippy::expect_used,
    reason = "invariant: `next_token` dispatches here only after peeking an opening quote"
)]
fn scan_quoted_candidate(
    cursor: &mut Cursor<'_>,
    config: &LexicalConfig,
) -> (RawKind, Option<LexErrorKind>) {
    let opening = cursor
        .peek()
        .expect("scanner dispatch requires a character");
    if opening == b'\'' {
        scan_string_body(cursor, config.backslash_escapes);
        return (RawKind::Candidate, None);
    }
    let closing = if opening == b'[' { b']' } else { opening };
    cursor.advance_by(1);
    while let Some(byte) = cursor.peek() {
        if byte == closing {
            cursor.advance_by(1);
            if cursor.peek() == Some(closing) {
                cursor.advance_by(1);
            } else {
                break;
            }
        } else {
            cursor.advance_by(cursor.current_char_len());
        }
    }
    (RawKind::Candidate, None)
}

/// Consume a `'...'` string whose opening quote is next. `''` is an escaped quote; so is `\x`
/// when `backslash` is set. An unterminated string runs to the end of the input.
fn scan_string_body(cursor: &mut Cursor<'_>, backslash: bool) {
    cursor.advance_by(1);
    while let Some(byte) = cursor.peek() {
        if backslash && byte == b'\\' {
            cursor.advance_by(1);
            if cursor.peek().is_some() {
                cursor.advance_by(cursor.current_char_len());
            }
        } else if byte == b'\'' {
            cursor.advance_by(1);
            if cursor.peek() == Some(b'\'') {
                cursor.advance_by(1);
            } else {
                break;
            }
        } else {
            cursor.advance_by(cursor.current_char_len());
        }
    }
}

fn scan_number_candidate(cursor: &mut Cursor<'_>) -> (RawKind, Option<LexErrorKind>) {
    cursor.eat_while(|byte| byte.is_ascii_digit());
    if cursor.peek() == Some(b'.')
        && cursor
            .remaining()
            .as_bytes()
            .get(1)
            .is_some_and(u8::is_ascii_digit)
    {
        cursor.advance_by(1);
        cursor.eat_while(|byte| byte.is_ascii_digit());
    }

    // Keep malformed exponent/name-like suffixes attached to this candidate.
    // Classification decides whether the complete spelling is numeric.
    while let Some(ch) = cursor.remaining().chars().next() {
        if is_word_char(ch) {
            cursor.advance_by(ch.len_utf8());
            if matches!(ch, 'e' | 'E') && matches!(cursor.peek(), Some(b'+' | b'-')) {
                cursor.advance_by(1);
            }
        } else {
            break;
        }
    }
    (RawKind::Candidate, None)
}

fn scan_word_candidate(
    cursor: &mut Cursor<'_>,
    config: &LexicalConfig,
) -> (RawKind, Option<LexErrorKind>) {
    let before = cursor.remaining();
    while let Some(ch) = cursor.remaining().chars().next() {
        if is_word_char(ch) {
            cursor.advance_by(ch.len_utf8());
        } else {
            break;
        }
    }
    // `E'..'`: a prefix the dialect declares, directly against a quote, joins the string.
    let word = &before[..before.len() - cursor.remaining().len()];
    if cursor.peek() == Some(b'\'') && config.string_prefixes.iter().any(|prefix| prefix.is(word)) {
        scan_string_body(cursor, config.backslash_escapes);
    }
    (RawKind::Candidate, None)
}

/// A `$tag$...$tag$` string whose `delimiter` (`$tag$`) is next. Unterminated, it runs to the end of
/// the input; classification reports that.
fn scan_dollar_quoted_candidate(
    cursor: &mut Cursor<'_>,
    delimiter: &str,
) -> (RawKind, Option<LexErrorKind>) {
    cursor.advance_by(delimiter.len());
    while cursor.peek().is_some() && !cursor.starts_with(delimiter) {
        cursor.advance_by(cursor.current_char_len());
    }
    if cursor.peek().is_some() {
        cursor.advance_by(delimiter.len());
    }
    (RawKind::Candidate, None)
}

#[allow(
    clippy::expect_used,
    reason = "invariant: `next_token` peeked a byte before dispatching, so one character remains"
)]
fn scan_punctuation(
    cursor: &mut Cursor<'_>,
    config: &LexicalConfig,
) -> (RawKind, Option<LexErrorKind>) {
    const PUNCTUATION: &[(&str, RawKind)] = &[
        (",", RawKind::Comma),
        (".", RawKind::Dot),
        ("*", RawKind::Star),
        ("(", RawKind::LParen),
        (")", RawKind::RParen),
        ("[", RawKind::LBracket),
        ("]", RawKind::RBracket),
        (";", RawKind::Semicolon),
    ];
    if let Some((spelling, kind)) = PUNCTUATION.iter().find(|(spelling, _)| {
        // Brackets are punctuation only where the dialect has subscripts.
        (config.subscripts || !matches!(*spelling, "[" | "]")) && cursor.starts_with(spelling)
    }) {
        cursor.advance_by(spelling.len());
        return (*kind, None);
    }

    const OPERATORS: &[&str] = &[
        "<=", ">=", "<>", "!=", "||", "::", "+", "-", "/", "%", "^", "=", "<", ">",
    ];
    // The ANSI operators and the dialect's own; the longest spelling at this point wins.
    let longest = OPERATORS
        .iter()
        .copied()
        .chain(config.extra_operators.iter().map(Symbol::text))
        .filter(|operator| cursor.starts_with(operator))
        .max_by_key(|operator| operator.len());
    if let Some(operator) = longest {
        cursor.advance_by(operator.len());
        return (RawKind::Operator, None);
    }

    let byte = cursor
        .peek()
        .expect("scanner dispatch requires a character");
    if byte.is_ascii() {
        cursor.advance_by(1);
        (RawKind::Punctuation, None)
    } else {
        let width = cursor.current_char_len();
        cursor.advance_by(width);
        (RawKind::Unknown, Some(LexErrorKind::UnexpectedCharacter))
    }
}

#[cfg(test)]
mod tests {
    use super::next_token;
    use crate::{DollarQuotes, LexicalConfig, RawKind, cursor::Cursor};

    #[test]
    fn scanner_returns_whole_unclassified_candidates() {
        for source in ["1eg3", "1e+", "$ign", "'open", "\"two words\""] {
            let mut cursor = Cursor::new(source);
            let raw = next_token(&mut cursor, &LexicalConfig::default()).unwrap();
            assert_eq!(raw.kind, RawKind::Candidate, "source: {source}");
            assert_eq!(raw.len, source.len(), "source: {source}");
            assert_eq!(cursor.offset(), source.len(), "source: {source}");
        }
    }

    #[test]
    fn scanner_keeps_dollar_quoted_candidate_as_one_span() {
        let source = "$tag$hello world$tag$";
        let mut cursor = Cursor::new(source);
        let config = LexicalConfig {
            dollar_quotes: DollarQuotes::Strings,
            ..LexicalConfig::default()
        };
        let raw = next_token(&mut cursor, &config).unwrap();
        assert_eq!(raw.kind, RawKind::Candidate);
        assert_eq!(raw.len, source.len());
    }
}
