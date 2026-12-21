//! Each kind of language data is built on its own, without the others, and rejects invalid input
//! with its own typed error (conventions.md R5).

use crate::keywords::{Keyword, KeywordClass, NON_RESERVED};
use crate::{
    AsName, DialectLabel, Fold, NameRules, NameRulesError, QuotedName, TypeForm, TypeSpec,
    TypeSpellings, TypeSpellingsError, Word, Words, WordsError,
};
use chronicle_lexer::IdentifierQuote;
use chronicle_types::DataType;

#[test]
fn keyword_enum_uses_the_sql_2023_reserved_word_baseline() {
    assert_eq!(Keyword::ALL.len(), 376);
    assert_eq!(Keyword::from_word("select"), Some(Keyword::Select));
    assert_eq!(Keyword::Select.as_str(), "SELECT");
    assert_eq!(Keyword::from_word("end-exec"), Some(Keyword::EndExec));
    assert_eq!(Keyword::from_word("QUALIFY"), None);
}

#[test]
fn keyword_implements_the_std_traits() {
    use crate::keywords::UnknownKeyword;

    assert_eq!("select".parse::<Keyword>(), Ok(Keyword::Select));
    assert_eq!(Keyword::Select.to_string(), "SELECT");
    assert_eq!(Keyword::EndExec.to_string(), "END-EXEC");
    let spelling: &str = Keyword::Select.as_ref();
    assert_eq!(spelling, "SELECT");

    let error = "frobnicate".parse::<Keyword>().unwrap_err();
    assert_eq!(
        error,
        UnknownKeyword {
            input: "frobnicate".to_owned()
        }
    );
    assert_eq!(
        error.to_string(),
        "`frobnicate` is not an SQL reserved word"
    );
    fn assert_error<E: std::error::Error + Send + Sync + 'static>() {}
    assert_error::<UnknownKeyword>();

    assert_eq!(Keyword::iter().count(), Keyword::ALL.len());
    for keyword in Keyword::iter() {
        assert_eq!(keyword.to_string().parse::<Keyword>(), Ok(keyword));
    }
}

#[test]
fn the_non_reserved_list_is_sorted_and_disjoint_from_the_reserved_one() {
    assert!(NON_RESERVED.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(
        NON_RESERVED
            .iter()
            .all(|word| Keyword::from_word(word).is_none())
    );
    assert_eq!(NON_RESERVED.len(), 330);
}

#[test]
fn an_ansi_word_is_the_same_whichever_way_it_is_made() {
    assert_eq!(Word::other("is"), Word::Keyword(Keyword::Is));
    assert_eq!(Word::other("glob"), Word::Other("GLOB".into()));
}

/// D82: words have no common set and no built-in fallback. Words hold exactly what they are given.
#[test]
fn words_hold_only_the_words_they_are_given() {
    let none = Words::builder().build().unwrap();
    assert_eq!(none.keyword_class("select"), None);
    assert!(!none.is_reserved_as_name("select"));
    assert!(!none.is_declared("FROM"));

    let words = Words::builder()
        .reserve([Word::other("PRAGMA")])
        .non_reserved([Word::other("glob")])
        .build()
        .unwrap();
    assert_eq!(words.keyword_class("pragma"), Some(KeywordClass::Reserved));
    assert!(words.is_reserved_as_name("Pragma"));
    assert_eq!(words.keyword_class("GLOB"), Some(KeywordClass::NonReserved));
    assert!(!words.is_reserved_as_name("glob"));
    assert!(words.is_declared("glob"));
    assert_eq!(words.keyword_class("select"), None);
}

#[test]
fn a_word_states_its_class_and_whether_it_may_be_a_name_independently() {
    // ANSI's `LIMIT`: a non-reserved keyword that still cannot be a bare name, and `DATE`: a
    // reserved keyword that may be one.
    let words = Words::builder()
        .word(
            Word::other("LIMIT"),
            KeywordClass::NonReserved,
            AsName::Reserved,
        )
        .word(Keyword::Date, KeywordClass::Reserved, AsName::Allowed)
        .build()
        .unwrap();
    assert_eq!(
        words.keyword_class("limit"),
        Some(KeywordClass::NonReserved)
    );
    assert!(words.is_reserved_as_name("limit"));
    assert_eq!(words.keyword_class("date"), Some(KeywordClass::Reserved));
    assert!(!words.is_reserved_as_name("date"));
}

#[test]
fn words_extend_a_base_and_later_layers_win() {
    let base = Words::builder()
        .reserve([Word::other("QUALIFY"), Word::other("USER")])
        .build()
        .unwrap();
    let derived = Words::builder()
        .extends(&base)
        .unreserve([Word::other("qualify")])
        .reserve([Word::other("SAMPLE")])
        .build()
        .unwrap();
    assert!(base.is_reserved_as_name("qualify"));
    assert!(!derived.is_reserved_as_name("qualify"));
    // `unreserve` keeps the class the base gave the word.
    assert_eq!(
        derived.keyword_class("qualify"),
        Some(KeywordClass::Reserved)
    );
    assert!(derived.is_reserved_as_name("user"));
    assert!(derived.is_reserved_as_name("sample"));
    // Unreserving a word nobody declared declares nothing.
    let unknown = Words::builder()
        .unreserve([Word::other("frobnicate")])
        .build()
        .unwrap();
    assert_eq!(unknown.keyword_class("frobnicate"), None);
}

#[test]
fn words_reject_invalid_and_conflicting_spellings() {
    assert_eq!(
        Words::builder()
            .reserve([Word::other("not a word")])
            .build(),
        Err(WordsError::InvalidWord {
            word: "NOT A WORD".into()
        })
    );
    assert_eq!(
        Words::builder().reserve([Word::other("1abc")]).build(),
        Err(WordsError::InvalidWord {
            word: "1ABC".into()
        })
    );
    assert_eq!(
        Words::builder()
            .reserve([Word::other("SAMPLE")])
            .unreserve([Word::other("sample")])
            .build(),
        Err(WordsError::ConflictingWord {
            word: "SAMPLE".into()
        })
    );
    assert_eq!(
        Words::builder()
            .reserve([Word::other("A"), Word::other("a")])
            .build(),
        Err(WordsError::ConflictingWord { word: "A".into() })
    );
    // Messages are unchanged from when `DialectError` held these cases.
    assert_eq!(
        WordsError::ConflictingWord { word: "w".into() }.to_string(),
        "`w` is listed more than once across reserve, non_reserved and unreserve"
    );
    assert_eq!(
        WordsError::InvalidWord { word: "1A".into() }.to_string(),
        "`1A` is not a valid keyword spelling (letters, digits, `_` and `-`, starting with a letter)"
    );
}

#[test]
fn name_rules_are_declared_alone_and_inherited() {
    let standard = NameRules::builder().build().unwrap();
    assert_eq!(standard.fold(), Fold::Upper);
    assert_eq!(standard.name_parts(), 3);
    assert_eq!(standard.default_schema(), None);

    let base = NameRules::builder()
        .fold(Fold::Lower)
        .default_schema("public")
        .name_parts(2)
        .build()
        .unwrap();
    let child = NameRules::builder().extends(&base).build().unwrap();
    assert_eq!(child.fold(), Fold::Lower);
    assert_eq!(child.default_schema(), Some("public"));
    assert_eq!(child.name_parts(), 2);
    let grandchild = NameRules::builder()
        .extends(&child)
        .fold(Fold::None)
        .default_schema("main")
        .name_parts(3)
        .build()
        .unwrap();
    assert_eq!(grandchild.fold(), Fold::None);
    assert_eq!(grandchild.default_schema(), Some("main"));
    assert_eq!(grandchild.name_parts(), 3);
}

#[test]
fn name_parts_outside_one_to_three_is_rejected() {
    for parts in [0, 4, 255] {
        assert_eq!(
            NameRules::builder().name_parts(parts).build(),
            Err(NameRulesError::InvalidNameParts { parts })
        );
    }
    for parts in 1..=3 {
        assert!(NameRules::builder().name_parts(parts).build().is_ok());
    }
    assert_eq!(
        NameRulesError::InvalidNameParts { parts: 4 }.to_string(),
        "a relation name has 1 to 3 parts (catalog, schema, name), not 4"
    );
}

#[test]
fn a_quote_reads_as_one_part_unless_declared_a_path() {
    use IdentifierQuote::{Backtick, DoubleQuote};
    let bigquery = NameRules::builder()
        .identifier_quotes([Backtick])
        .quoted_path(Backtick)
        .build()
        .unwrap();
    assert_eq!(bigquery.identifier_quotes(), [Backtick]);
    assert_eq!(bigquery.quoted_name(Backtick), QuotedName::Path);
    assert_eq!(bigquery.quoted_name(DoubleQuote), QuotedName::OnePart);
    let child = NameRules::builder()
        .extends(&bigquery)
        .identifier_quotes([Backtick])
        .build()
        .unwrap();
    assert_eq!(child.quoted_name(Backtick), QuotedName::Path);
    // A base's path rule has nothing to apply to when the child no longer has its quote.
    let replaced = NameRules::builder()
        .extends(&bigquery)
        .identifier_quotes([DoubleQuote])
        .build()
        .unwrap();
    assert_eq!(replaced.quoted_name(Backtick), QuotedName::OnePart);
}

#[test]
fn type_spellings_are_declared_alone_and_extend_a_base() {
    let int64 = || {
        TypeSpec::new(
            [Word::other("INT64")],
            TypeForm::Fixed(DataType::Int(chronicle_types::IntWidth::W64)),
        )
    };
    let none = TypeSpellings::builder().build().unwrap();
    assert!(none.iter().next().is_none());
    let base = TypeSpellings::builder().spelling(int64()).build().unwrap();
    let child = TypeSpellings::builder()
        .extends(&base)
        .spelling(TypeSpec::new([Word::other("STRUCT")], TypeForm::Struct))
        .build()
        .unwrap();
    let spelled: Vec<_> = child
        .iter()
        .map(|spec| spec.words[0].text().to_owned())
        .collect();
    assert_eq!(spelled, ["INT64", "STRUCT"]);
}

#[test]
fn type_spellings_reject_invalid_and_duplicate_spellings() {
    let fixed = |words: &[&str]| {
        TypeSpec::new(
            words.iter().map(|word| Word::other(word)),
            TypeForm::Fixed(DataType::Boolean),
        )
    };
    assert_eq!(
        TypeSpellings::builder().spelling(fixed(&[])).build(),
        Err(TypeSpellingsError::InvalidSpelling {
            spelling: String::new()
        })
    );
    assert_eq!(
        TypeSpellings::builder().spelling(fixed(&["1BIT"])).build(),
        Err(TypeSpellingsError::InvalidSpelling {
            spelling: "1BIT".into()
        })
    );
    assert_eq!(
        TypeSpellings::builder()
            .spelling(fixed(&["DOUBLE", "PRECISION"]))
            .spelling(fixed(&["double", "precision"]))
            .build(),
        Err(TypeSpellingsError::DuplicateSpelling {
            spelling: "DOUBLE PRECISION".into()
        })
    );
    // Messages are unchanged from when `DialectError` held these cases.
    assert_eq!(
        TypeSpellingsError::DuplicateSpelling {
            spelling: "BOOL".into()
        }
        .to_string(),
        "the type name `BOOL` is declared more than once"
    );
    assert_eq!(
        TypeSpellingsError::InvalidSpelling {
            spelling: "1BIT".into()
        }
        .to_string(),
        "`1BIT` is not a valid type name (nodes are CamelCase; everything else is lower_snake_case)"
    );
}

#[test]
fn a_dialect_label_is_shown_as_the_dialects_name() {
    let label = DialectLabel::new("postgres");
    assert_eq!(label.to_string(), "postgres");
    assert_eq!(format!("{label:?}"), "DialectLabel(postgres)");
}

#[test]
fn language_data_and_errors_cross_threads() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    fn assert_error<E: std::error::Error + Clone + PartialEq + Eq + Send + Sync + 'static>() {}
    assert_send_sync::<Words>();
    assert_send_sync::<NameRules>();
    assert_send_sync::<TypeSpellings>();
    assert_send_sync::<DialectLabel>();
    assert_error::<WordsError>();
    assert_error::<NameRulesError>();
    assert_error::<TypeSpellingsError>();
}
