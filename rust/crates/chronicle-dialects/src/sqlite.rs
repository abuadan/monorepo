//! SQLite, stated in full: a dialect that extends no other. It is the worked example of what a
//! dialect file looks like: a function returning a [`Dialect`], its words, operators, types and
//! constructs each declared here, and a conformance fixture (`tests/sqlite.sql`). Copy it to start
//! your own.
//!
//! A construct is a hook. SQLite registers `ansi`'s where it has every form that hook accepts
//! ([`ansi::From`], [`ansi::Case`], ...), and its own where it does not (D74). Its own are in the
//! first two modules, and share `ansi`'s parsing of the parts that do not differ:
//!
//! | Module | What it holds |
//! |---|---|
//! | `expressions` | [`Cast`], [`CurrentTime`], [`Exists`], [`Raise`], [`In`], [`InTable`], [`IsTest`], [`Over`] and [`Window`] |
//! | `statements` | [`Select`], [`Create`], [`Drop`], [`AlterTable`], [`Insert`], [`Update`] and [`Delete`] |
//! | `unsupported` | what is known not to be read yet, which gives a warning (D93) |
//!
//! [`PragmaStatement`], `PRAGMA [schema.]name [= value | (value)]`, is the example of a statement no
//! other dialect has: a value is a number, a string, or a word such as `ON` or `WAL`.
//!
//! The data is from SQLite's documentation (lang_keywords.html, lang_expr.html) and, where that is
//! silent, its grammar, `parse.y`. Its lexing is stated in [`lexical`], each choice from the
//! classification matrix in `research-q2-sql-clause-5.md` §3 (sources SQ-TOK, `tokenize.c`, and
//! SQ-PARSE, `parse.y`).
//!
//! It does not claim to cover all of SQLite: SQL it does not have yet is a warning if `unsupported` lists
//! it (D93) and a syntax error otherwise, never read as something else.
//!
//! ```
//! let sqlite = chronicle_dialects::sqlite::dialect();
//! let parsed = chronicle_authoring::parse("SELECT a -> '$.x' FROM t WHERE b GLOB 'a*' AND c = ?", &sqlite);
//! assert!(parsed.errors().is_empty());
//! ```

mod expressions;
mod statements;
mod unsupported;

pub use expressions::{Cast, CurrentTime, Exists, In, InTable, IsTest, Over, Raise, Window};
pub use statements::{AlterTable, Create, Delete, Drop, Insert, Select, Update};

use crate::ansi;
use chronicle_authoring::hook::{
    After, First, FirstWords, LiteralForm, ParserApi, Reported, SyntaxHook,
};
use chronicle_authoring::lexical::{
    BlockComment, CharsetIntroducers, DigitLedRun, DigitSeparators, DollarSign, Escapes,
    LeadingUnderscore, LengthMultipliers, LineComment, Names, NumberForms, PointNumbers,
    RadixIntegers, Repertoire, StringContent, StringContinuation, Whitespace,
};
use chronicle_authoring::names::Name;
use chronicle_authoring::operator_form::{Form, Symbol, Word};
use chronicle_authoring::operators::{Assoc, Level, LevelPlacement, Operator, SetPlacement};
use chronicle_authoring::spec::{NamePosition, Separator, Terminal};
use chronicle_authoring::{
    DataType, DeclaredParameter, Dialect, DialectBuilder, DollarQuotes, Expectation, FloatWidth,
    HexStrings, IdentifierQuote, IntWidth, Keyword, KeywordClass, LexicalConfig, LiteralMeaning,
    NameDepth, NamePlaces, ParameterStyles, StringPrefix, TimeZone, TypeArguments, TypeForm,
    TypeNames, TypeSpec, name,
};
use std::num::NonZeroU8;
use std::sync::LazyLock;

/// The SQLite dialect. Cheap to call: it is built once.
pub fn dialect() -> Dialect {
    static SQLITE: LazyLock<Dialect> = LazyLock::new(build);
    SQLITE.clone()
}

/// SQLite's lexical choices. Item IDs are those of `research-q2-sql-clause-5.md` §4.1.
#[allow(
    clippy::expect_used,
    reason = "invariant: each symbol and prefix below is a literal that `custom` and `new` accept"
)]
pub fn lexical() -> LexicalConfig {
    let symbol = |text: &str| Symbol::custom(text).expect("a standard token");
    LexicalConfig {
        // D4 `->` and `->>` (TK_PTR), and the `!=` operator. S5 `:` alone is illegal (`:name` is
        // a parameter), S6 `?` is a parameter, S7 `[` quotes, and S10 `{` `}` and D9 `{-` `-}`
        // are illegal.
        // Nothing reads `==`, `<<`, `>>` and `~` yet (`unsupported`).
        symbols: vec![
            Symbol::Arrow,
            Symbol::LongArrow,
            Symbol::BangEq,
            symbol("=="),
            symbol("<<"),
            symbol(">>"),
            Symbol::BitNot,
        ],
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
        parameters: ParameterStyles::from([
            DeclaredParameter::ColonName,
            DeclaredParameter::QuestionMark,
        ]),
        word_prefixes: Vec::new(),
    }
}

fn build() -> Dialect {
    let builder = Dialect::builder("sqlite", lexical())
        .separator(Separator::Terminator(Symbol::Semicolon))
        // `main` is the default database; there is no catalog level above schema.
        .default_schema("main")
        .name_parts(2)
        // `nm "." nm "." nm` is the longest name of an expression, and a function's is one `idj`.
        .name_depth(NameDepth::Limited {
            function: NonZeroU8::MIN,
        })
        // `tokenize.c` counts a blob's digits.
        .hex_strings(HexStrings::WholeBytes)
        .alias_word(Keyword::As)
        .set_quantifiers([Keyword::All, Keyword::Distinct]);
    let builder = set_operators(operators(types(words(builder))));
    crate::unsupported::declare(builder, unsupported::LISTED)
        .query(ansi::Query)
        .query_term(Select)
        .clause::<Select>(ansi::From, First)
        .clause::<Select>(ansi::Where, After(ansi::From))
        .clause::<Select>(ansi::GroupBy, After(ansi::Where))
        .clause::<Select>(ansi::Having, After(ansi::GroupBy))
        .clause::<Select>(Window, After(ansi::Having))
        .clause::<Select>(ansi::OrderBy, After(Window))
        .clause::<Select>(ansi::Limit, After(ansi::OrderBy))
        .table_factor(ansi::DerivedTable)
        .join(ansi::Join)
        .expression(ansi::Parenthesized)
        .expression(Cast)
        .expression(CurrentTime)
        .expression(ansi::Case)
        .expression(Exists)
        .expression(Raise)
        .infix(OperatorLevel::Equality, In)
        .infix(OperatorLevel::Equality, InTable)
        .infix(OperatorLevel::Equality, IsTest)
        .infix(OperatorLevel::Call, Over)
        .statement(Create)
        .statement(Drop)
        .statement(AlterTable)
        .statement(Insert)
        .statement(Update)
        .statement(Delete)
        .statement(PragmaStatement)
        .build()
        .unwrap_or_else(|error| unreachable!("the sqlite dialect is valid: {error}"))
}

/// The keywords that cannot be names: `parse.y` has them neither in `%fallback ID` (`UNION`, `EXCEPT`
/// and `INTERSECT` are there only in a build without set operations) nor in another name rule.
const RESERVED: [&str; 58] = [
    "ADD",
    "ALL",
    "ALTER",
    "AND",
    "AS",
    "AUTOINCREMENT",
    "BETWEEN",
    "CASE",
    "CHECK",
    "COLLATE",
    "COMMIT",
    "CONSTRAINT",
    "CREATE",
    "DEFAULT",
    "DEFERRABLE",
    "DELETE",
    "DISTINCT",
    "DROP",
    "ELSE",
    "ESCAPE",
    "EXCEPT",
    "EXISTS",
    "FOREIGN",
    "FROM",
    "GROUP",
    "HAVING",
    "IN",
    "INDEX",
    "INSERT",
    "INTERSECT",
    "INTO",
    "IS",
    "ISNULL",
    "JOIN",
    "LIMIT",
    "NOT",
    "NOTHING",
    "NOTNULL",
    "NULL",
    "ON",
    "OR",
    "ORDER",
    "PRIMARY",
    "REFERENCES",
    "RETURNING",
    "SELECT",
    "SET",
    "TABLE",
    "THEN",
    "TO",
    "TRANSACTION",
    "UNION",
    "UNIQUE",
    "UPDATE",
    "USING",
    "VALUES",
    "WHEN",
    "WHERE",
];

/// The keywords that can be names: `%fallback ID`, and `FILTER`, `OVER` and `WINDOW`, which
/// `tokenize.c` reads as names unless their construct follows. All but [`BEGINS_ITS_OWN_FORM`] can
/// be anywhere.
const NAMES: [&str; 81] = [
    "ABORT",
    "ACTION",
    "AFTER",
    "ALWAYS",
    "ANALYZE",
    "ASC",
    "ATTACH",
    "BEFORE",
    "BEGIN",
    "BY",
    "CASCADE",
    "CAST",
    "COLUMN",
    "CONFLICT",
    "CURRENT",
    "CURRENT_DATE",
    "CURRENT_TIME",
    "CURRENT_TIMESTAMP",
    "DATABASE",
    "DEFERRED",
    "DESC",
    "DETACH",
    "DO",
    "EACH",
    "END",
    "EXCLUDE",
    "EXCLUSIVE",
    "EXPLAIN",
    "FAIL",
    "FILTER",
    "FIRST",
    "FOLLOWING",
    "FOR",
    "GENERATED",
    "GLOB",
    "GROUPS",
    "IF",
    "IGNORE",
    "IMMEDIATE",
    "INITIALLY",
    "INSTEAD",
    "KEY",
    "LAST",
    "LIKE",
    "MATCH",
    "MATERIALIZED",
    "NO",
    "NULLS",
    "OF",
    "OFFSET",
    "OTHERS",
    "OVER",
    "PARTITION",
    "PLAN",
    "PRAGMA",
    "PRECEDING",
    "QUERY",
    "RAISE",
    "RANGE",
    "RECURSIVE",
    "REGEXP",
    "REINDEX",
    "RELEASE",
    "RENAME",
    "REPLACE",
    "RESTRICT",
    "ROLLBACK",
    "ROW",
    "ROWS",
    "SAVEPOINT",
    "TEMP",
    "TEMPORARY",
    "TIES",
    "TRIGGER",
    "UNBOUNDED",
    "VACUUM",
    "VIEW",
    "VIRTUAL",
    "WINDOW",
    "WITH",
    "WITHOUT",
];

/// Those of [`NAMES`] that begin no expression as a name, a function's included: `parse.y` reads its
/// own form there (`CAST(`, `RAISE(`, `CTIME_KW`), and a `%fallback` is only for where none fits.
const BEGINS_ITS_OWN_FORM: [&str; 5] = [
    "CAST",
    "CURRENT_DATE",
    "CURRENT_TIME",
    "CURRENT_TIMESTAMP",
    "RAISE",
];

/// The keywords that can be names but neither a bare alias (`SELECT 1 left`) nor a type: the token
/// classes `idj` and `nm` of `parse.y` have them, and `ids`, which an alias without `AS` and a word
/// of a type are, does not. That they are reserved keeps them from being such an alias.
const NAMES_BUT_NO_BARE_ALIAS: [&str; 8] = [
    "CROSS", "FULL", "INDEXED", "INNER", "LEFT", "NATURAL", "OUTER", "RIGHT",
];

/// Declare the 147 keywords of lang_keywords.html, and which of them are a value: the
/// `literal-value` of lang_expr.html. `TRUE` and `FALSE` are values and no keywords.
fn words(builder: DialectBuilder) -> DialectBuilder {
    let builder = NAMES_BUT_NO_BARE_ALIAS
        .iter()
        .fold(builder, |builder, word| {
            let places = NamePlaces::except(&[NamePosition::DataType]);
            builder.word(Word::other(word), KeywordClass::Reserved, places)
        });
    let builder = NAMES.iter().fold(builder, |builder, word| {
        let places = if BEGINS_ITS_OWN_FORM.contains(word) {
            NamePlaces::except(&[NamePosition::Operand, NamePosition::Function])
        } else {
            NamePlaces::ANYWHERE
        };
        builder.word(Word::other(word), KeywordClass::NonReserved, places)
    });
    builder
        .reserve(RESERVED.map(Word::other))
        .non_reserved([Keyword::True, Keyword::False])
        // No keywords: `parse.y` reads them as names where the options of a table stand.
        .non_reserved(["ROWID", "STRICT"].map(Word::other))
        // `SELECT with FROM t` reads a column; `(with)` begins a query.
        .query_words_as_names([Keyword::With])
        .literal_words(LiteralMeaning::Null, [Keyword::Null])
        .literal_words(LiteralMeaning::True, [Keyword::True])
        .literal_words(LiteralMeaning::False, [Keyword::False])
        .literal_words(
            LiteralMeaning::Call,
            [
                Keyword::CurrentDate,
                Keyword::CurrentTime,
                Keyword::CurrentTimestamp,
            ],
        )
        .clause_words(CLAUSE_WORDS.map(Word::other))
}

/// The words of a query that an error suggests for a misspelt one.
const CLAUSE_WORDS: [&str; 19] = [
    "FROM",
    "WHERE",
    "GROUP",
    "HAVING",
    "ORDER",
    "LIMIT",
    "OFFSET",
    "UNION",
    "EXCEPT",
    "INTERSECT",
    "WINDOW",
    "JOIN",
    "INNER",
    "LEFT",
    "RIGHT",
    "FULL",
    "CROSS",
    "ON",
    "USING",
];

/// SQLite's precedence levels, loosest first (lang_expr.html, "Operators, and Parse-Affecting
/// Attributes"). Every one but `NOT` and the signs is left-associative.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperatorLevel {
    Or,
    And,
    Not,
    /// `=`, `IS`, `IN`, `LIKE`, `BETWEEN` and their kin.
    Equality,
    Comparison,
    Additive,
    Multiplicative,
    /// `||`, `->` and `->>`.
    Concat,
    /// A sign before its operand.
    Unary,
    /// `f(x) OVER w`, the tightest.
    Call,
}

impl From<OperatorLevel> for Name {
    fn from(level: OperatorLevel) -> Self {
        match level {
            OperatorLevel::Or => name!("or"),
            OperatorLevel::And => name!("and"),
            OperatorLevel::Not => name!("not"),
            OperatorLevel::Equality => name!("equality"),
            OperatorLevel::Comparison => name!("comparison"),
            OperatorLevel::Additive => name!("additive"),
            OperatorLevel::Multiplicative => name!("multiplicative"),
            OperatorLevel::Concat => name!("concat"),
            OperatorLevel::Unary => name!("unary"),
            OperatorLevel::Call => name!("call"),
        }
    }
}

fn operators(builder: DialectBuilder) -> DialectBuilder {
    use Keyword as K;
    use OperatorLevel as L;
    let not = |word: Word| Form::words([Word::from(K::Not), word]);
    let symbols = |symbols: &[Symbol]| -> Vec<Operator> {
        symbols.iter().cloned().map(Operator::infix).collect()
    };
    let mut equality = symbols(&[Symbol::Eq, Symbol::NotEq, Symbol::BangEq]);
    // `IS NULL` and `IS TRUE` are `IsTest`'s, and `IN` is a hook too.
    equality.extend([
        Operator::infix(K::Is),
        Operator::infix(Form::words([K::Is, K::Not])),
        Operator::infix(Form::words([K::Is, K::Distinct, K::From])),
        Operator::infix(Form::words([K::Is, K::Not, K::Distinct, K::From])),
        Operator::ternary_optional(K::Like, K::Escape),
        Operator::ternary_optional(not(K::Like.into()), K::Escape),
        Operator::ternary(K::Between, K::And),
        Operator::ternary(not(K::Between.into()), K::And),
    ]);
    for word in ["GLOB", "REGEXP", "MATCH"].map(Word::other) {
        equality.push(Operator::infix(word.clone()));
        equality.push(Operator::infix(not(word)));
    }
    let levels = [
        Level::new(L::Or, Assoc::Left, [Operator::infix(K::Or)]),
        Level::new(L::And, Assoc::Left, [Operator::infix(K::And)]),
        Level::new(L::Not, Assoc::Right, [Operator::prefix(K::Not)]),
        Level::new(L::Equality, Assoc::Left, equality),
        Level::new(
            L::Comparison,
            Assoc::Left,
            symbols(&[Symbol::Lt, Symbol::LtEq, Symbol::Gt, Symbol::GtEq]),
        ),
        Level::new(
            L::Additive,
            Assoc::Left,
            symbols(&[Symbol::Plus, Symbol::Minus]),
        ),
        Level::new(
            L::Multiplicative,
            Assoc::Left,
            symbols(&[Symbol::Star, Symbol::Slash, Symbol::Percent]),
        ),
        Level::new(
            L::Concat,
            Assoc::Left,
            symbols(&[Symbol::Concat, Symbol::Arrow, Symbol::LongArrow]),
        ),
        Level::new(
            L::Unary,
            Assoc::Right,
            [
                Operator::prefix(Symbol::Plus),
                Operator::prefix(Symbol::Minus),
            ],
        ),
        Level::new(L::Call, Assoc::Left, Vec::<Operator>::new()),
    ];
    // Each level is placed at the loose end, so the tightest is added first.
    levels.into_iter().rev().fold(builder, |builder, level| {
        builder.operator_level(level, LevelPlacement::Loosest)
    })
}

/// The set operators bind alike, left to right (lang_select.html), and only `UNION` takes `ALL`.
fn set_operators(builder: DialectBuilder) -> DialectBuilder {
    let beside_union = || SetPlacement::SameLevelAs(Keyword::Union.into());
    builder
        .set_operator(Keyword::Union, SetPlacement::Loosest)
        .set_operator(Keyword::Except, beside_union())
        .set_operator(Keyword::Intersect, beside_union())
        .operator_quantifiers(Keyword::Union, [Keyword::All])
        .operator_quantifiers(Keyword::Except, [Keyword::All; 0])
        .operator_quantifiers(Keyword::Intersect, [Keyword::All; 0])
}

/// The type names whose meaning is known: the ones SQLite's documentation gives an affinity by
/// example (datatype3.html), and the common ones beside them. Any other name is a type too, with
/// one or two signed numbers after it (`typetoken` in `parse.y`). SQLite takes several names in a
/// row there; one is read here.
fn types(builder: DialectBuilder) -> DialectBuilder {
    use TypeForm::{Decimal, Fixed, Text};
    let timestamp = |time_zone| Fixed(DataType::Timestamp { time_zone });
    let specs = [
        ("BOOLEAN", Fixed(DataType::Boolean)),
        ("BOOL", Fixed(DataType::Boolean)),
        ("SMALLINT", Fixed(DataType::Int(IntWidth::W16))),
        ("INT", Fixed(DataType::Int(IntWidth::W32))),
        ("INTEGER", Fixed(DataType::Int(IntWidth::W32))),
        ("BIGINT", Fixed(DataType::Int(IntWidth::W64))),
        ("REAL", Fixed(DataType::Float(FloatWidth::W32))),
        ("FLOAT", Fixed(DataType::Float(FloatWidth::W64))),
        ("DOUBLE PRECISION", Fixed(DataType::Float(FloatWidth::W64))),
        ("NUMERIC", Decimal),
        ("DECIMAL", Decimal),
        ("VARCHAR", Text),
        ("CHAR", Text),
        ("CHARACTER VARYING", Text),
        ("TEXT", Fixed(DataType::String { max_len: None })),
        ("BLOB", Fixed(DataType::Bytes)),
        ("DATE", Fixed(DataType::Date)),
        ("TIME", Fixed(DataType::Time)),
        ("TIMESTAMP", timestamp(TimeZone::Without)),
        ("TIMESTAMP WITH TIME ZONE", timestamp(TimeZone::With)),
        ("JSON", Fixed(DataType::Json)),
    ];
    let builder = builder
        .type_names(TypeNames::Unqualified)
        .type_arguments(TypeArguments::SignedNumbers);
    specs
        .into_iter()
        .fold(builder, |builder, (spelling, form)| {
            let words: Vec<Word> = spelling.split(' ').map(Word::other).collect();
            builder.data_type(TypeSpec::new(words, form))
        })
}

/// A word of SQLite's that is no SQL:2023 reserved word, for a hook to look for.
const fn word(text: &'static str) -> Terminal {
    Terminal::Word(Word::from_static(text))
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
            p.name_path(NamePosition::Setting)?;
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

/// A value: a number, which a sign can stand before, a string, or a word. A word is one SQLite does
/// not reserve (`WAL`, `users`), or one of the keywords its grammar takes here: `ON`, `DELETE` and
/// `DEFAULT`. No parameter, blob or number with a separator (`1_0`) is one.
fn pragma_value(p: &mut ParserApi<'_>) -> Result<(), Reported> {
    let number = p.at_literal(LiteralForm::PlainNumber)?;
    if number || p.at_literal(LiteralForm::PlainString)? {
        return p.expect(&Terminal::Literal);
    }
    if p.eat(&Terminal::Symbol(Symbol::Minus))? || p.eat(&Terminal::Symbol(Symbol::Plus))? {
        let number = p.at_literal(LiteralForm::PlainNumber)?;
        if number || !p.at(&Terminal::Literal)? || p.at_literal(LiteralForm::PlainString)? {
            return p.expect_number();
        }
        return Err(p.expected(Expectation::Named("a number without `_`".into())));
    }
    if p.at(&Terminal::Literal)? {
        return Err(p.expected(Expectation::Named(
            "a number without `_`, a string without a prefix, or a word".into(),
        )));
    }
    if p.eat_bare_word()? {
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
    use super::{NAMES, NAMES_BUT_NO_BARE_ALIAS, PragmaStatement, RESERVED, dialect};
    use chronicle_authoring::{
        AddedConstruct, DialectForm, Expectation, Parse, ParseErrorKind, SyntaxElement, TextRange,
        TextSize, added_constructs, parse,
    };

    #[test]
    fn the_147_keywords_are_each_in_one_sorted_list() {
        let lists: [&[&str]; 3] = [&RESERVED, &NAMES, &NAMES_BUT_NO_BARE_ALIAS];
        assert!(lists.iter().all(|list| list.is_sorted()));
        let mut words = lists.concat();
        words.sort_unstable();
        words.dedup();
        assert_eq!(words.len(), 147);
        assert_eq!(lists.iter().map(|list| list.len()).sum::<usize>(), 147);
    }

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
