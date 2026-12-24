//! For the parser's tests: a small SQL, built from test hooks as a dialect is. It has one construct
//! or two for each place a dialect adds to, and just enough words, types and operators for SQL
//! snippets to read naturally. `ansi`, the real thing, is a dialect like any other and its tests are
//! in `chronicle-dialects`.

use crate::hook::{After, First, FirstWords, ParserApi, Reported, SyntaxHook};
use crate::name;
use crate::names::Name;
use crate::operator_form::{Form, Symbol, Word};
use crate::operators::{Assoc, Level as Operators, LevelPlacement, Operator, SetPlacement};
use crate::spec::{NamePosition, Primitive, Separator};
use crate::{Expectation, Keyword, Syntax, SyntaxBuilder, SyntaxError};
use chronicle_language::{
    DataType, DialectLabel, IntWidth, KeywordClass, NamePlaces, NameRules, TypeForm, TypeSpec,
    TypeSpellings, TypeSpellingsBuilder, Words, WordsBuilder,
};
use chronicle_lexer::{
    BlockComment, CharsetIntroducers, DigitLedRun, DigitSeparators, DollarQuotes, DollarSign,
    Escapes, IdentifierContent, IdentifierPrefix, IdentifierQuote, LeadingUnderscore,
    LengthMultipliers, LexicalConfig, LineComment, Names, NumberForms, ParameterStyles,
    PointNumbers, RadixIntegers, Repertoire, StringContent, StringContinuation, StringPrefix,
    SurrogatePairs, Whitespace,
};
use chronicle_syntax::SyntaxKind;

/// The operator levels, loosest first.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Level {
    Or,
    And,
    Not,
    Is,
    Comparison,
    Predicate,
    Additive,
    Multiplicative,
    Unary,
    Cast,
}

impl From<Level> for Name {
    fn from(level: Level) -> Self {
        match level {
            Level::Or => name!("or"),
            Level::And => name!("and"),
            Level::Not => name!("not"),
            Level::Is => name!("is"),
            Level::Comparison => name!("comparison"),
            Level::Predicate => name!("predicate"),
            Level::Additive => name!("additive"),
            Level::Multiplicative => name!("multiplicative"),
            Level::Unary => name!("unary"),
            Level::Cast => name!("cast"),
        }
    }
}

/// The operators at their levels, loosest first.
pub(crate) fn levels() -> Vec<Operators> {
    use Keyword as K;
    let symbols = |symbols: &[Symbol]| symbols.iter().cloned().map(Operator::infix).collect();
    let level = |level: Level, assoc, operators: Vec<Operator>| {
        Operators::new(Name::from(level), assoc, operators)
    };
    vec![
        level(Level::Or, Assoc::Left, vec![Operator::infix(K::Or)]),
        level(Level::And, Assoc::Left, vec![Operator::infix(K::And)]),
        level(Level::Not, Assoc::Right, vec![Operator::prefix(K::Not)]),
        level(
            Level::Is,
            Assoc::Left,
            vec![Operator::postfix(Form::words([K::Is, K::Null]))],
        ),
        level(
            Level::Comparison,
            Assoc::NonAssoc,
            symbols(&[Symbol::Eq, Symbol::Lt, Symbol::Gt]),
        ),
        level(
            Level::Predicate,
            Assoc::NonAssoc,
            vec![
                Operator::infix(K::In),
                Operator::ternary(K::Between, K::And),
            ],
        ),
        level(
            Level::Additive,
            Assoc::Left,
            symbols(&[Symbol::Plus, Symbol::Minus]),
        ),
        level(
            Level::Multiplicative,
            Assoc::Left,
            symbols(&[Symbol::Star, Symbol::Slash]),
        ),
        level(
            Level::Unary,
            Assoc::Right,
            vec![Operator::prefix(Symbol::Minus)],
        ),
        level(
            Level::Cast,
            Assoc::Left,
            vec![Operator::typed(Symbol::DoubleColon, Primitive::DataType)],
        ),
    ]
}

/// A hook that begins with `$first` and runs `$parse` inside a node of the core kind `$kind`.
macro_rules! construct {
    ($(#[$doc:meta])* $name:ident, $kind:ident, $first:expr, $parse:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy)]
        pub(crate) struct $name;

        impl SyntaxHook for $name {
            fn first_words(&self) -> FirstWords {
                $first
            }

            fn core_kind(&self) -> Option<SyntaxKind> {
                Some(SyntaxKind::$kind)
            }

            fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
                let parse: fn(&mut ParserApi<'_>) -> Result<(), Reported> = $parse;
                p.wrap(SyntaxKind::$kind, parse)
            }
        }
    };
}

construct!(
    /// `[WITH name AS (query)] terms [ORDER BY expr]`.
    Query,
    Query,
    FirstWords::word(Keyword::With),
    |p| {
        if p.eat(&Keyword::With.into())? {
            p.define_name(NamePosition::CteName)?;
            p.expect(&Keyword::As.into())?;
            p.brackets(ParserApi::query)?;
        }
        p.query_body()?;
        p.clause_of(p.node::<OrderBy>()?)?;
        Ok(())
    }
);
construct!(
    /// `SELECT item {, item} clauses`.
    Select,
    Select,
    FirstWords::word(Keyword::Select),
    |p| {
        p.expect(&Keyword::Select.into())?;
        p.wrap(SyntaxKind::SelectList, |p| {
            p.items(|p| {
                p.wrap(SyntaxKind::SelectItem, |p| {
                    if !p.at_expr()? {
                        return Err(p.expected(Expectation::SelectItem));
                    }
                    p.expr()?;
                    p.alias()
                })
            })
        })?;
        p.clauses()
    }
);
construct!(
    /// `( query )` as a query term.
    BracketedQuery,
    ParenthesizedQuery,
    FirstWords::symbol(Symbol::LParen),
    |p| p.brackets(ParserApi::query)
);
construct!(
    /// `( query )` as a table.
    BracketedTable,
    ParenthesizedQuery,
    FirstWords::symbol(Symbol::LParen),
    |p| p.brackets(ParserApi::query)
);
construct!(
    FromTables,
    FromClause,
    FirstWords::word(Keyword::From),
    |p| {
        p.expect(&Keyword::From.into())?;
        p.table_references()
    }
);
construct!(Where, WhereClause, FirstWords::word(Keyword::Where), |p| {
    p.expect(&Keyword::Where.into())?;
    p.expr()
});
construct!(
    Having,
    HavingClause,
    FirstWords::word(Keyword::Having),
    |p| {
        p.expect(&Keyword::Having.into())?;
        p.expr()
    }
);
construct!(
    OrderBy,
    OrderByClause,
    FirstWords::word(Keyword::Order).then(Keyword::By),
    |p| {
        p.expect(&Keyword::Order.into())?;
        p.expect(&Keyword::By.into())?;
        p.expr()
    }
);
construct!(
    /// `JOIN table [ON expr]`.
    Join,
    JoinClause,
    FirstWords::word(Keyword::Join),
    |p| {
        p.expect(&Keyword::Join.into())?;
        p.table_reference()?;
        if p.at(&Keyword::On.into())? {
            p.wrap(SyntaxKind::JoinOn, |p| {
                p.expect(&Keyword::On.into())?;
                p.expr()
            })?;
        }
        Ok(())
    }
);
construct!(
    /// `CASE WHEN expr THEN expr END`.
    Case,
    CaseExpr,
    FirstWords::word(Keyword::Case),
    |p| {
        p.expect(&Keyword::Case.into())?;
        p.expect(&Keyword::When.into())?;
        p.expr()?;
        p.expect(&Keyword::Then.into())?;
        p.expr()?;
        p.expect(&Keyword::End.into())
    }
);
construct!(
    /// `CREATE TABLE path AS query`.
    Create,
    CreateStatement,
    FirstWords::word(Keyword::Create).then(Keyword::Table),
    |p| {
        p.expect(&Keyword::Create.into())?;
        p.expect(&Keyword::Table.into())?;
        p.define_path(NamePosition::Table)?;
        p.expect(&Keyword::As.into())?;
        p.query()
    }
);

/// `( expr )`, or `( query )` where one begins.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Brackets;

impl SyntaxHook for Brackets {
    fn first_words(&self) -> FirstWords {
        FirstWords::symbol(Symbol::LParen)
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::ParenthesizedExpression)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        if p.at_query_nth(1)? {
            return p.wrap(SyntaxKind::SubqueryExpr, |p| p.brackets(ParserApi::query));
        }
        p.wrap(SyntaxKind::ParenthesizedExpression, |p| {
            p.brackets(ParserApi::expr)
        })
    }
}

/// Every node kind the hooks above build, which the parser itself does not.
pub(crate) const NODE_KINDS: &[SyntaxKind] = &[
    SyntaxKind::Query,
    SyntaxKind::Select,
    SyntaxKind::SelectList,
    SyntaxKind::SelectItem,
    SyntaxKind::ParenthesizedQuery,
    SyntaxKind::FromClause,
    SyntaxKind::WhereClause,
    SyntaxKind::HavingClause,
    SyntaxKind::OrderByClause,
    SyntaxKind::JoinClause,
    SyntaxKind::JoinOn,
    SyntaxKind::CaseExpr,
    SyntaxKind::CreateStatement,
    SyntaxKind::ParenthesizedExpression,
    SyntaxKind::SubqueryExpr,
];

/// The words that cannot be bare names. Every other keyword can, so a construct whose word is not
/// here is told from a name by what follows it.
const NAME_RESERVED: &[Keyword] = &[
    Keyword::All,
    Keyword::As,
    Keyword::Case,
    Keyword::Create,
    Keyword::Distinct,
    Keyword::End,
    Keyword::Except,
    Keyword::From,
    Keyword::Having,
    Keyword::Intersect,
    Keyword::Join,
    Keyword::On,
    Keyword::Order,
    Keyword::Select,
    Keyword::Then,
    Keyword::Union,
    Keyword::When,
    Keyword::Where,
    Keyword::With,
];

pub(crate) fn words() -> Words {
    Keyword::iter()
        .fold(WordsBuilder::default(), |words, keyword| {
            let as_name = if NAME_RESERVED.contains(&keyword) {
                NamePlaces::NOWHERE
            } else {
                NamePlaces::ANYWHERE
            };
            words.word(keyword, KeywordClass::Reserved, as_name)
        })
        .build()
        .expect("each word is declared once")
}

pub(crate) fn name_rules() -> NameRules {
    NameRules::builder().build().expect("the standard's rules")
}

pub(crate) fn type_spellings() -> TypeSpellings {
    let int = |word: &str| {
        let form = TypeForm::Fixed(DataType::Int(IntWidth::W32));
        TypeSpec::new([Word::other(word)], form)
    };
    TypeSpellingsBuilder::default()
        .spelling(int("INT"))
        .spelling(int("INTEGER"))
        .build()
        .expect("valid spellings")
}

/// Standard-looking lexing, with strict rules where there is a choice.
pub(crate) fn lexical() -> LexicalConfig {
    LexicalConfig {
        symbols: vec![Symbol::LBracket, Symbol::RBracket],
        identifier_quotes: vec![IdentifierQuote::DoubleQuote],
        string_escapes: Escapes::Doubled,
        string_continuation: StringContinuation::AcrossComments,
        string_prefixes: vec![
            StringPrefix::new(
                "U&",
                StringContent::UnicodeEscapes(SurrogatePairs::Rejected),
                Escapes::Doubled,
            )
            .expect("a valid prefix"),
        ],
        identifier_prefixes: vec![
            IdentifierPrefix::new(
                "U&",
                IdentifierContent::UnicodeEscapes(SurrogatePairs::Rejected),
            )
            .expect("a valid prefix"),
        ],
        charset_introducers: CharsetIntroducers::Absent,
        dollar_quotes: DollarQuotes::Absent,
        block_comments: BlockComment::Nested,
        line_comments: LineComment::AnyFollower,
        whitespace: Whitespace::Unicode,
        dollar_sign: DollarSign::Symbol,
        names: Names {
            repertoire: Repertoire::UnicodeStandard,
            leading_underscore: LeadingUnderscore::Rejected,
        },
        numbers: NumberForms {
            leading_point: PointNumbers::Number,
            trailing_point: PointNumbers::Number,
            radix_integers: RadixIntegers::Absent,
            digit_separators: DigitSeparators::Absent,
            length_multipliers: LengthMultipliers::Absent,
            digit_led_run: DigitLedRun::Error,
        },
        parameters: ParameterStyles::NONE,
        word_prefixes: Vec::new(),
    }
}

/// The whole of it.
pub(crate) fn syntax() -> Syntax {
    named("test-sql", lexical()).expect("the test grammar is valid")
}

/// The same grammar under another label, over other lexing.
pub(crate) fn named(label: &str, lexical: LexicalConfig) -> Result<Syntax, SyntaxError> {
    let builder = structured(terms(label, lexical)).query(Query);
    builder.build(words(), name_rules(), type_spellings())
}

/// The grammar with no query hook, for a test that adds its own: a dialect has at most one.
pub(crate) fn without_query_hook() -> Syntax {
    let builder = structured(terms("test-sql-terms", lexical()));
    let built = builder.build(words(), name_rules(), type_spellings());
    built.expect("the test grammar is valid")
}

/// The grammar without the few words the parser itself reads around a dialect's constructs.
pub(crate) fn without_structure_words() -> SyntaxBuilder {
    terms("test-sql-bare", lexical()).query(Query)
}

fn structured(builder: SyntaxBuilder) -> SyntaxBuilder {
    builder
        .alias_word(Keyword::As)
        .set_quantifiers([Keyword::All, Keyword::Distinct])
        .query_arguments()
        .unicode_escape_word(Keyword::Uescape)
        .clause_words([Keyword::From, Keyword::Where, Keyword::Having])
}

fn terms(label: &str, lexical: LexicalConfig) -> SyntaxBuilder {
    let builder = Syntax::builder(DialectLabel::new(label), lexical);
    let builder = levels().into_iter().rev().fold(builder, |builder, level| {
        builder.operator_level(level, LevelPlacement::Loosest)
    });
    let union = || Word::from(Keyword::Union);
    builder
        .set_operator(Keyword::Union, SetPlacement::Loosest)
        .set_operator(Keyword::Except, SetPlacement::SameLevelAs(union()))
        .set_operator(Keyword::Intersect, SetPlacement::TighterThan(union()))
        .separator(Separator::Terminator(Symbol::Semicolon))
        .query_term(Select)
        .query_term(BracketedQuery)
        .clause::<Select>(FromTables, First)
        .clause::<Select>(Where, After(FromTables))
        .clause::<Select>(Having, After(Where))
        .clause::<Select>(OrderBy, After(Having))
        .table_factor(BracketedTable)
        .join(Join)
        .expression(Brackets)
        .expression(Case)
        .statement(Create)
}
