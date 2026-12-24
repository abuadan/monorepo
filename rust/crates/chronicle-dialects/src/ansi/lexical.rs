//! `ansi`'s lexical choices: the standard's reading of every Clause 5 item outside the common
//! lexical set (D91).
//!
//! Each declaration cites its source: the SQL:2023 grammar (`ISO/IEC 9075-2:2023`, ISO's published
//! BNF), or the SQL:2011 working draft's Syntax Rule (`WD11`, IWD 9075-2:201?(E), 2011-12-21)
//! where the 2023 rule text is not freely published. A declaration that rests on a 2011 rule can
//! be rechecked against the 2023 text. Item IDs are those of `research-q2-sql-clause-5.md` §4.1.

use chronicle_authoring::lexical::{
    BlockComment, CharsetIntroducers, DigitLedRun, DigitSeparators, DollarSign, Escapes,
    IdentifierContent, IdentifierPrefix, LeadingUnderscore, LengthMultipliers, LineComment, Names,
    NumberForms, PointNumbers, RadixIntegers, Repertoire, StringContent, StringContinuation,
    SurrogatePairs, Whitespace,
};
use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::{
    DollarQuotes, IdentifierQuote, LexicalConfig, ParameterStyles, StringPrefix,
};

#[allow(
    clippy::expect_used,
    reason = "invariant: each symbol and prefix below is a literal that `custom` and `new` accept"
)]
pub(super) fn lexical() -> LexicalConfig {
    let symbol = |text: &str| Symbol::custom(text).expect("a standard token");
    // Every string prefix states its content and its escapes: the standard has only `''`.
    let prefix = |text: &str, content| {
        StringPrefix::new(text, content, Escapes::Doubled).expect("a valid prefix")
    };
    LexicalConfig {
        symbols: vec![
            // S5 `<colon>`, S6 `<question mark>`, S7 `<left bracket>` `<right bracket>`, S10
            // `<left brace>` `<right brace>`: 2023 grammar 5.1 `<SQL special character>`.
            symbol(":"),
            symbol("?"),
            Symbol::LBracket,
            Symbol::RBracket,
            symbol("{"),
            symbol("}"),
            // D4 `<right arrow>`: 2023 grammar 5.2. D9 `<left brace minus>` `<right minus
            // brace>`: 2023 grammar 5.2 (SQL:2016 and later).
            Symbol::Arrow,
            symbol("{-"),
            symbol("-}"),
        ],
        // N5 `<delimited identifier>`: 2023 grammar 5.2; `""` is one `"`.
        identifier_quotes: vec![IdentifierQuote::DoubleQuote],
        // L1 `<character string literal>`: 2023 grammar 5.3; only `''` escapes a quote.
        string_escapes: Escapes::Doubled,
        // L2: WD11 5.3 SR1 and SR7: parts joined by a `<separator>` that holds a newline (F271).
        // A `<separator>` is comments and white space (5.2), and `<comment>` is both `--` and
        // `/* */`.
        string_continuation: StringContinuation::AcrossComments,
        string_prefixes: vec![
            // L4 `<national character string literal>`, `N` or `n`: WD11 5.3 SR9 (F421).
            prefix("N", StringContent::Text),
            // L6 `<binary string literal>`, `X` or `x`: WD11 5.3 SR6 (T021).
            prefix("X", StringContent::Hex),
            // L5 `<Unicode character string literal>`, `U&` in either case: WD11 5.3 SR3, SR11
            // (F393). `UESCAPE` is grammar.
            prefix(
                "U&",
                StringContent::UnicodeEscapes(SurrogatePairs::Rejected),
            ),
        ],
        // N6 `<Unicode delimited identifier>`: WD11 5.2 SR14, SR15 (F392).
        identifier_prefixes: vec![
            IdentifierPrefix::new(
                "U&",
                IdentifierContent::UnicodeEscapes(SurrogatePairs::Rejected),
            )
            .expect("a valid prefix"),
        ],
        // L3 `<introducer><character set specification>`: 2023 grammar 5.3; WD11 5.3 SR10.
        charset_introducers: CharsetIntroducers::Present,
        // Clause 5 has no dollar-quoted strings.
        dollar_quotes: DollarQuotes::Absent,
        // P4: WD11 5.2 SR10: every `/*` inside a bracketed comment starts a nested one.
        block_comments: BlockComment::Nested,
        // P2 `<simple comment>`: 2023 grammar 5.2; `--` then any comment characters.
        line_comments: LineComment::AnyFollower,
        // P1 `<whitespace>`: WD11 5.2 SR3 and 3.1.6.48: characters with no glyph.
        whitespace: Whitespace::Unicode,
        // S11 `<dollar sign>`: 2023 grammar 5.1 `<SQL special character>`, not an identifier
        // character.
        dollar_sign: DollarSign::Symbol,
        names: Names {
            // N1: WD11 5.2 SR1 (start Lu Ll Lt Lm Lo Nl) and SR2 (extend U+00B7 Mn Mc Nd Pc Cf).
            repertoire: Repertoire::UnicodeStandard,
            // N1: `_` is Pc, an `<identifier extend>`, never an `<identifier start>` (WD11 5.2
            // SR1, SR2).
            leading_underscore: LeadingUnderscore::Rejected,
        },
        numbers: NumberForms {
            // L7 `<exact numeric literal>` `. <unsigned integer>` and `<unsigned integer> .`:
            // 2023 grammar 5.3.
            leading_point: PointNumbers::Number,
            trailing_point: PointNumbers::Number,
            // L9, L10 `<hexadecimal unsigned integer>` and its octal and binary forms: 2023
            // grammar 5.3 (T661).
            radix_integers: RadixIntegers::HexOctalBinary,
            // L11 `<underscore>` between digits: 2023 grammar 5.3 (T662).
            digit_separators: DigitSeparators::Underscore,
            // L12 `<large object length token>`: 2023 grammar 5.2; WD11 5.2 SR9.
            length_multipliers: LengthMultipliers::Present,
            // L13: WD11 5.2 SR7: a non-delimiter token is followed by a delimiter or separator.
            digit_led_run: DigitLedRun::Error,
        },
        // Clause 5 defines no parameter tokens: `:name` is two tokens (5.4 `<host parameter
        // name>`), and `?` is the symbol above (Clause 6 `<dynamic parameter specification>`).
        parameters: ParameterStyles::NONE,
        word_prefixes: Vec::new(),
    }
}
