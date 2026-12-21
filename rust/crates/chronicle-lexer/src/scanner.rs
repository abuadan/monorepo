//! Raw token dispatch and token-family scanners: where each token ends, never what it is.
//!
//! The scanner knows the common lexical set (D91) and reads everything else from the dialect's
//! [`LexicalConfig`]. It never names a dialect.

use super::cursor::Cursor;
use crate::config::{
    BlockComment, CharsetIntroducers, DigitLedRun, DollarQuotes, DollarSign, Escapes,
    IdentifierContent, IdentifierPrefix, IdentifierQuote, LineComment, PointNumbers, StringContent,
    StringContinuation, StringPrefix, WordPrefixConflict,
};
use crate::names::{is_whitespace, is_word_char, starts_word};
use crate::number::number_len;
use crate::{
    LexErrorKind, LexicalConfig, ParameterStyle, RawKind, RawToken, Symbol, dollar_delimiter,
};

/// The symbols of the common lexical set, ISO/IEC 9075-2:2023 Clause 5, that no counted dialect
/// contradicts (D91), with the kind each is scanned as. The item IDs are those of
/// `research-q2-sql-clause-5.md` §4.1; `common_set_tests` lists them.
pub(crate) const COMMON_SYMBOLS: &[(&str, RawKind)] = &[
    // S2
    ("(", RawKind::LParen),
    (")", RawKind::RParen),
    (",", RawKind::Comma),
    (";", RawKind::Semicolon),
    ("+", RawKind::Operator),
    ("-", RawKind::Operator),
    ("*", RawKind::Star),
    ("/", RawKind::Operator),
    (".", RawKind::Dot),
    ("<", RawKind::Operator),
    ("=", RawKind::Operator),
    (">", RawKind::Operator),
    // S3, S4, S8, S9
    ("%", RawKind::Operator),
    ("&", RawKind::Operator),
    ("^", RawKind::Operator),
    ("|", RawKind::Operator),
    // D1, D2
    ("<>", RawKind::Operator),
    ("<=", RawKind::Operator),
    (">=", RawKind::Operator),
    // D3, D5
    ("||", RawKind::Operator),
    ("::", RawKind::Operator),
    // D6, D7
    ("..", RawKind::Operator),
    ("=>", RawKind::Operator),
    // D8, D10
    ("??(", RawKind::Operator),
    ("??)", RawKind::Operator),
    ("{\\", RawKind::Operator),
    ("\\}", RawKind::Operator),
];

/// Whether `text` is a symbol of the common set.
pub(crate) fn is_common_symbol(text: &str) -> bool {
    COMMON_SYMBOLS.iter().any(|(spelling, _)| *spelling == text)
}

pub(super) fn next_token(cursor: &mut Cursor<'_>, config: &LexicalConfig) -> Option<RawToken> {
    let start = cursor.offset();
    let byte = cursor.peek()?;
    let ch = cursor.remaining().chars().next()?;
    let (kind, error) = match byte {
        _ if is_whitespace(ch, config.whitespace) => scan_whitespace(cursor, config),
        b'-' if starts_line_comment(cursor, config) => scan_line_comment(cursor),
        b'/' if cursor.starts_with("/*") => scan_block_comment(cursor, config),
        b'\'' => scan_string(cursor, config.string_escapes, config),
        b'"' if config.has_quote(IdentifierQuote::DoubleQuote) => scan_quoted_identifier(cursor),
        b'`' if config.has_quote(IdentifierQuote::Backtick) => scan_quoted_identifier(cursor),
        b'[' if bracket_quotes_here(cursor, config) => scan_quoted_identifier(cursor),
        b'?' if config.parameters.question_mark => scan_parameter(
            cursor,
            |b| b.is_ascii_digit(),
            |numbered| {
                if numbered {
                    ParameterStyle::QuestionNumber
                } else {
                    ParameterStyle::Question
                }
            },
        ),
        b'$' if config.parameters.dollar_number && next_is(cursor, |b| b.is_ascii_digit()) => {
            scan_parameter(
                cursor,
                |b| b.is_ascii_digit(),
                |_| ParameterStyle::DollarNumber,
            )
        }
        b':' if config.parameters.colon_name
            && !cursor.starts_with("::")
            && next_is(cursor, is_word_byte) =>
        {
            scan_parameter(cursor, is_word_byte, |_| ParameterStyle::ColonName)
        }
        b'0'..=b'9' => scan_number_candidate(cursor, config),
        b'.' if starts_point_number(cursor, config) => scan_number_candidate(cursor, config),
        b'$' if config.dollar_quotes == DollarQuotes::Strings
            && let Some(delimiter) = dollar_delimiter(cursor.remaining(), config) =>
        {
            scan_dollar_quoted_candidate(cursor, delimiter)
        }
        b'$' if config.dollar_sign == DollarSign::Symbol => {
            cursor.advance_by(1);
            (RawKind::Operator, None)
        }
        _ if starts_word(ch, config) => scan_word_candidate(cursor, config),
        _ if let Some(prefix_len) = word_prefix_len(cursor, config) => {
            scan_prefixed_word(cursor, config, prefix_len)
        }
        _ => scan_symbol(cursor, config),
    };
    Some(RawToken {
        kind,
        len: cursor.offset() - start,
        error,
    })
}

/// Whether the `[` at the cursor opens a quoted identifier.
///
/// A dialect that declares `Bracket` quoting but not the `[` symbol always reads `[` as a quote,
/// and one that declares only the symbol never does. A dialect that declares both reads `[` as a
/// symbol when it is written directly after something that can be subscripted (a name, a quoted
/// name, `)` or `]`), and as a quote everywhere else.
fn bracket_quotes_here(cursor: &Cursor<'_>, config: &LexicalConfig) -> bool {
    if !config.has_quote(IdentifierQuote::Bracket) {
        return false;
    }
    if !config.declares(&Symbol::LBracket) {
        return true;
    }
    !follows_operand(cursor, config)
}

/// Whether the character before the cursor ends a name, a quoted spelling, `)`, `]` or a digit.
fn follows_operand(cursor: &Cursor<'_>, config: &LexicalConfig) -> bool {
    cursor
        .previous_char()
        .is_some_and(|ch| is_word_char(ch, config) || matches!(ch, ')' | ']' | '"' | '`' | '\''))
}

/// Whether the `.` at the cursor starts a number: the dialect declares `.5`, a digit follows, and
/// the `.` does not follow an operand, so `t.5` stays a qualified name (D91).
fn starts_point_number(cursor: &Cursor<'_>, config: &LexicalConfig) -> bool {
    config.numbers.leading_point == PointNumbers::Number
        && next_is(cursor, |b| b.is_ascii_digit())
        && !follows_operand(cursor, config)
}

/// Whether the `--` at the cursor starts a comment.
fn starts_line_comment(cursor: &Cursor<'_>, config: &LexicalConfig) -> bool {
    if !cursor.starts_with("--") {
        return false;
    }
    match config.line_comments {
        LineComment::AnyFollower => true,
        LineComment::NeedsSpace => cursor.remaining()[2..]
            .chars()
            .next()
            .is_none_or(|ch| ch.is_control() || is_whitespace(ch, config.whitespace)),
    }
}

/// An ASCII byte of a parameter name (`:name`).
fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Whether the byte after the next one satisfies `predicate`.
fn next_is(cursor: &Cursor<'_>, predicate: impl Fn(u8) -> bool) -> bool {
    cursor.peek_nth(1).is_some_and(predicate)
}

fn scan_whitespace(
    cursor: &mut Cursor<'_>,
    config: &LexicalConfig,
) -> (RawKind, Option<LexErrorKind>) {
    cursor.eat_chars_while(|ch| is_whitespace(ch, config.whitespace));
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
        if config.block_comments == BlockComment::Nested && cursor.starts_with("/*") {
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
/// `style` is told whether any tail followed the sigil, so the token carries the style it matched.
fn scan_parameter(
    cursor: &mut Cursor<'_>,
    tail: impl Fn(u8) -> bool,
    style: impl FnOnce(bool) -> ParameterStyle,
) -> (RawKind, Option<LexErrorKind>) {
    cursor.advance_by(1);
    let after_sigil = cursor.offset();
    cursor.eat_while(tail);
    (
        RawKind::Parameter(style(cursor.offset() > after_sigil)),
        None,
    )
}

/// A `'..'` string whose opening quote is next, with its continuation parts, closed under
/// `escapes`: the rule of its prefix, or the dialect's for an unprefixed string.
fn scan_string(
    cursor: &mut Cursor<'_>,
    escapes: Escapes,
    config: &LexicalConfig,
) -> (RawKind, Option<LexErrorKind>) {
    let scan = string_extent(cursor.remaining(), escapes, config);
    cursor.advance_by(scan.len);
    (RawKind::Candidate, None)
}

/// What one pass over the `'..'` string at the start of `text` found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StringScan {
    /// The length in bytes, including any parts the string continues with. An unterminated string
    /// runs to the end of the input.
    pub(crate) len: usize,
    /// Whether the last part is closed.
    pub(crate) closed: bool,
    /// How many `'..'` parts it has.
    pub(crate) parts: usize,
}

/// The length of the `'..'` string at the start of `text` (which starts with `'`), including any
/// parts it continues with, whether it is closed, and how many parts it has, in one pass with no
/// allocation. The scanner and the classifier both read this rule.
pub(crate) fn string_extent(text: &str, escapes: Escapes, config: &LexicalConfig) -> StringScan {
    let mut scan = StringScan {
        len: 0,
        closed: false,
        parts: 0,
    };
    scan.closed = scan_parts(text, escapes, config, |part| {
        scan.len = part.end;
        scan.parts += 1;
    });
    scan
}

/// Each `'..'` part of the string at the start of `text`, quotes included, and whether the last
/// one is closed. A part after the first is joined only when it closes.
pub(crate) fn string_part_ranges(
    text: &str,
    escapes: Escapes,
    config: &LexicalConfig,
) -> (Vec<std::ops::Range<usize>>, bool) {
    let mut parts = Vec::new();
    let closed = scan_parts(text, escapes, config, |part| parts.push(part));
    (parts, closed)
}

/// The one rule for where a string's parts are: calls `on_part` with each part's range, and says
/// whether the last one is closed.
fn scan_parts(
    text: &str,
    escapes: Escapes,
    config: &LexicalConfig,
    mut on_part: impl FnMut(std::ops::Range<usize>),
) -> bool {
    let mut start = 0;
    loop {
        let (len, closed) = one_string_extent(&text[start..], escapes);
        on_part(start..start + len);
        let end = start + len;
        if !closed || config.string_continuation == StringContinuation::Absent {
            return closed;
        }
        let Some((gap, newline)) = continuation_gap(&text[end..], config) else {
            return true;
        };
        let next = &text[end + gap..];
        if !(newline && next.starts_with('\'') && one_string_extent(next, escapes).1) {
            return true;
        }
        start = end + gap;
    }
}

/// The separator a string may continue across, at the start of `text`: its length and whether it
/// holds a newline. `None` when an unterminated comment runs to the end.
fn continuation_gap(text: &str, config: &LexicalConfig) -> Option<(usize, bool)> {
    let mut cursor = Cursor::new(text);
    let mut newline = false;
    loop {
        let start = cursor.offset();
        cursor.eat_chars_while(|ch| is_whitespace(ch, config.whitespace));
        newline |= text[start..cursor.offset()].contains(['\n', '\r']);
        let line_comments = matches!(
            config.string_continuation,
            StringContinuation::AcrossLineComments | StringContinuation::AcrossComments
        );
        if line_comments && starts_line_comment(&cursor, config) {
            scan_line_comment(&mut cursor);
        } else if config.string_continuation == StringContinuation::AcrossComments
            && cursor.starts_with("/*")
        {
            if scan_block_comment(&mut cursor, config).1.is_some() {
                return None;
            }
        } else if cursor.offset() == start {
            return Some((cursor.offset(), newline));
        }
    }
}

/// One `'..'` part: `''` is an escaped quote; so is `\x` with backslash escapes.
fn one_string_extent(text: &str, escapes: Escapes) -> (usize, bool) {
    let mut chars = text.char_indices().skip(1).peekable();
    while let Some((index, ch)) = chars.next() {
        if ch == '\\' && escapes == Escapes::DoubledOrBackslash {
            chars.next();
        } else if ch == '\'' && chars.next_if(|(_, next)| *next == '\'').is_none() {
            return (index + 1, true);
        }
    }
    (text.len(), false)
}

/// A quoted identifier whose opening quote is next. A doubled closer is an escaped one.
#[allow(
    clippy::expect_used,
    reason = "invariant: `next_token` dispatches here only after peeking an opening quote"
)]
fn scan_quoted_identifier(cursor: &mut Cursor<'_>) -> (RawKind, Option<LexErrorKind>) {
    let opening = cursor
        .peek()
        .expect("scanner dispatch requires a character");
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

/// A number, or a run that starts like one. Where the dialect reads a digit-led run as a number
/// then a word, the number ends where its declared forms end; otherwise the run keeps every word
/// character after it, so the lexer classifies the whole spelling (`1eg3` stays one token).
fn scan_number_candidate(
    cursor: &mut Cursor<'_>,
    config: &LexicalConfig,
) -> (RawKind, Option<LexErrorKind>) {
    let number = number_len(cursor.remaining(), config.numbers);
    cursor.advance_by(number.max(1));
    if config.numbers.digit_led_run == DigitLedRun::NumberThenWord && number > 0 {
        return (RawKind::Candidate, None);
    }
    // A malformed exponent keeps its sign: `1e+` is one malformed number. Only an `e` directly
    // after the number is where an exponent goes, so `1date-1` ends at `1date`.
    let mut at_exponent = true;
    while let Some(ch) = cursor.remaining().chars().next() {
        if !is_word_char(ch, config) {
            break;
        }
        cursor.advance_by(ch.len_utf8());
        if at_exponent && matches!(ch, 'e' | 'E') && matches!(cursor.peek(), Some(b'+' | b'-')) {
            cursor.advance_by(1);
        }
        at_exponent = false;
    }
    (RawKind::Candidate, None)
}

fn scan_word_candidate(
    cursor: &mut Cursor<'_>,
    config: &LexicalConfig,
) -> (RawKind, Option<LexErrorKind>) {
    let before = cursor.remaining();
    cursor.eat_chars_while(|ch| is_word_char(ch, config));
    let word = &before[..before.len() - cursor.remaining().len()];
    // A declared prefix directly against its quote joins the literal: `N'..'`, `U&'..'`,
    // `U&"x"`, `_utf8'..'`. The string takes the escape rule its prefix declared.
    let rest = cursor.remaining();
    let string_spellings = || config.string_prefixes.iter().map(StringPrefix::spelling);
    let identifier_spellings = || {
        config
            .identifier_prefixes
            .iter()
            .map(IdentifierPrefix::spelling)
    };
    if let Some(ampersand) = joined_prefix(word, rest, '\'', string_spellings()) {
        let head = string_head(&before[..word.len() + ampersand], config);
        cursor.advance_by(ampersand);
        scan_string(cursor, head.escapes, config);
    } else if rest.starts_with('\'')
        && config.charset_introducers == CharsetIntroducers::Present
        && is_charset_introducer(word)
    {
        scan_string(cursor, config.string_escapes, config);
    } else if config.has_quote(IdentifierQuote::DoubleQuote)
        && let Some(ampersand) = joined_prefix(word, rest, '"', identifier_spellings())
    {
        cursor.advance_by(ampersand);
        scan_quoted_identifier(cursor);
    }
    (RawKind::Candidate, None)
}

/// Whether the word just read, and what follows it, is a declared prefix directly against `quote`:
/// the length of the `&` that ends the prefix (`0` or `1`) if so.
fn joined_prefix<'p>(
    word: &str,
    rest: &str,
    quote: char,
    mut spellings: impl Iterator<Item = &'p str> + Clone,
) -> Option<usize> {
    if rest.starts_with(quote)
        && spellings
            .clone()
            .any(|spelling| spelling.eq_ignore_ascii_case(word))
    {
        return Some(0);
    }
    let after_ampersand = rest.strip_prefix('&')?;
    (after_ampersand.starts_with(quote)
        && spellings.any(|spelling| {
            spelling
                .strip_suffix('&')
                .is_some_and(|letters| letters.eq_ignore_ascii_case(word))
        }))
    .then_some(1)
}

/// What the text before a string's opening quote says about it: how long the prefix is, what the
/// content is and which escapes close it. The scanner joins a prefix to a quote only where the
/// dialect declares it, or where a character-set introducer is declared, so a declared prefix is
/// found by its spelling and any other text is an introducer, which keeps the dialect's rule.
pub(crate) fn string_head(head: &str, config: &LexicalConfig) -> StringHead {
    let declared = config.string_prefixes.iter().find(|prefix| prefix.is(head));
    StringHead {
        prefix_len: head.len(),
        content: declared.map_or(StringContent::Text, StringPrefix::content),
        escapes: declared.map_or(config.string_escapes, StringPrefix::escapes),
    }
}

/// What the text before a quoted identifier's opener says its content is: `Text` for no prefix,
/// and otherwise what the declared prefix states. The scanner joins a prefix to a `"` only where
/// the dialect declares it, so a non-empty head is always a declared prefix.
pub(crate) fn identifier_content(head: &str, config: &LexicalConfig) -> IdentifierContent {
    if head.is_empty() {
        return IdentifierContent::Text;
    }
    config
        .identifier_prefixes
        .iter()
        .find(|prefix| prefix.is(head))
        .map_or(IdentifierContent::Text, IdentifierPrefix::content)
}

/// See [`string_head`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StringHead {
    pub(crate) prefix_len: usize,
    pub(crate) content: StringContent,
    pub(crate) escapes: Escapes,
}

/// `_` then a character-set name: an ASCII letter, then ASCII letters, digits and `_`.
pub(crate) fn is_charset_introducer(word: &str) -> bool {
    word.strip_prefix('_').is_some_and(|name| {
        name.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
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

/// Why `prefix` cannot be a word prefix under `config`, if it cannot: the scanner reads the text
/// another way before it tries word prefixes, or the spelling belongs to the common set (D91).
/// Kept beside `next_token`, whose dispatch order it mirrors.
pub(crate) fn word_prefix_conflict(
    prefix: &str,
    config: &LexicalConfig,
) -> Result<(), WordPrefixConflict> {
    if Symbol::custom(prefix).is_err() {
        return Err(WordPrefixConflict::NotASymbol);
    }
    if is_common_symbol(prefix) {
        return Err(WordPrefixConflict::CommonSymbol);
    }
    if prefix.starts_with("--") || prefix.starts_with("/*") {
        return Err(WordPrefixConflict::Comment);
    }
    // `?` always starts a parameter where declared; `:` does where a name character follows.
    if (config.parameters.question_mark && prefix.starts_with('?'))
        || (config.parameters.colon_name && prefix == ":")
    {
        return Err(WordPrefixConflict::Parameter);
    }
    if config.has_quote(IdentifierQuote::Bracket) && prefix.starts_with('[') {
        return Err(WordPrefixConflict::IdentifierQuote);
    }
    Ok(())
}

/// The length of the longest declared word prefix at the cursor that a word starts directly after
/// (no gap, no trivia), if there is one. A prefixed word wins over a symbol of the same spelling.
fn word_prefix_len(cursor: &Cursor<'_>, config: &LexicalConfig) -> Option<usize> {
    let rest = cursor.remaining();
    config
        .word_prefixes
        .iter()
        .map(Symbol::text)
        .filter(|prefix| {
            rest.strip_prefix(prefix)
                .and_then(|after| after.chars().next())
                .is_some_and(|ch| starts_word(ch, config))
        })
        .map(str::len)
        .max()
}

/// A word prefix of `prefix_len` bytes and the word directly after it. The word ends where any
/// word ends; whether it is a name is the lexer's check, over the whole token (D91).
fn scan_prefixed_word(
    cursor: &mut Cursor<'_>,
    config: &LexicalConfig,
    prefix_len: usize,
) -> (RawKind, Option<LexErrorKind>) {
    cursor.advance_by(prefix_len);
    cursor.eat_chars_while(|ch| is_word_char(ch, config));
    (RawKind::PrefixedWord { prefix_len }, None)
}

/// A symbol of the common set or one the dialect declares; the longest spelling at this point
/// wins. Any other character is neither in the set nor declared: an unexpected character (D91).
fn scan_symbol(cursor: &mut Cursor<'_>, config: &LexicalConfig) -> (RawKind, Option<LexErrorKind>) {
    let declared = config.symbols.iter().map(|symbol| {
        let kind = match symbol {
            Symbol::LBracket => RawKind::LBracket,
            Symbol::RBracket => RawKind::RBracket,
            _ => RawKind::Operator,
        };
        (symbol.text(), kind)
    });
    let longest = COMMON_SYMBOLS
        .iter()
        .copied()
        .chain(declared)
        .filter(|(spelling, _)| cursor.starts_with(spelling))
        .max_by_key(|(spelling, _)| spelling.len());
    if let Some((spelling, kind)) = longest {
        cursor.advance_by(spelling.len());
        return (kind, None);
    }

    let width = cursor.current_char_len();
    cursor.advance_by(width);
    (RawKind::Unknown, Some(LexErrorKind::UnexpectedCharacter))
}

#[cfg(test)]
mod tests {
    use super::next_token;
    use crate::config::{DollarQuotes, ParameterStyles};
    use crate::{LexicalConfig, ParameterStyle, RawKind, cursor::Cursor, test_config};

    #[test]
    fn scanner_returns_whole_unclassified_candidates() {
        for source in ["1eg3", "1e+", "$ign", "'open", "\"two words\""] {
            let mut cursor = Cursor::new(source);
            let raw = next_token(&mut cursor, &test_config()).unwrap();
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
            ..test_config()
        };
        let raw = next_token(&mut cursor, &config).unwrap();
        assert_eq!(raw.kind, RawKind::Candidate);
        assert_eq!(raw.len, source.len());
    }

    #[test]
    fn scanner_gives_each_parameter_the_style_it_matched() {
        let config = LexicalConfig {
            parameters: ParameterStyles {
                dollar_number: true,
                colon_name: true,
                question_mark: true,
            },
            ..test_config()
        };
        for (source, style) in [
            ("$1", ParameterStyle::DollarNumber),
            ("?", ParameterStyle::Question),
            ("?2", ParameterStyle::QuestionNumber),
            (":name", ParameterStyle::ColonName),
        ] {
            let raw = next_token(&mut Cursor::new(source), &config).unwrap();
            assert_eq!(raw.kind, RawKind::Parameter(style), "source: {source}");
            assert_eq!(raw.len, source.len(), "source: {source}");
        }
    }
}
