//! Data types.

use super::*;

fn data_types_in(source: &str, dialect: &Dialect) -> Vec<String> {
    parse(source, dialect)
        .into_result()
        .unwrap()
        .syntax()
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::DataType)
        .map(|n| n.text().to_string())
        .collect()
}

#[test]
fn multi_word_and_parameterised_types_parse_as_one_data_type() {
    let ansi = ansi::dialect();
    assert_eq!(
        data_types_in("SELECT CAST(a AS DOUBLE PRECISION)", &ansi),
        ["DOUBLE PRECISION"]
    );
    assert_eq!(
        data_types_in("SELECT a::numeric(10, 2)", &ansi),
        ["numeric(10, 2)"]
    );
    assert_eq!(
        data_types_in("SELECT CAST(a AS timestamp with time zone)", &ansi),
        ["timestamp with time zone"]
    );
}

#[test]
fn array_and_struct_types_nest() {
    let ansi = ansi::dialect();
    let types = data_types_in(
        "SELECT CAST(a AS ARRAY<STRUCT<id BIGINT, tags ARRAY<TEXT>, DOUBLE PRECISION>>)",
        &ansi,
    );
    // The outer type, then each nested one: outermost first.
    assert_eq!(
        types[0],
        "ARRAY<STRUCT<id BIGINT, tags ARRAY<TEXT>, DOUBLE PRECISION>>"
    );
    assert_eq!(types.len(), 6, "{types:?}");
}

#[test]
fn an_unclosed_angle_bracket_is_an_error_naming_the_missing_token() {
    let error = first_error("SELECT CAST(a AS ARRAY<INT)", &ansi::dialect());
    assert_eq!(error.expected(), Some(&Expectation::Symbol(Symbol::Gt)));
}

#[test]
fn a_type_no_catalog_names_is_still_a_name_and_a_dialect_can_add_spellings() {
    let ansi = ansi::dialect();
    assert_eq!(
        data_types_in("SELECT CAST(a AS my_schema.money)", &ansi),
        ["my_schema.money"]
    );
    let bigquery = over_ansi("bq", ansi::dialect().lexical().clone())
        .data_type(chronicle_authoring::TypeSpec::new(
            [Word::other("INT64")],
            chronicle_authoring::TypeForm::Fixed(chronicle_authoring::DataType::Int(
                chronicle_authoring::IntWidth::W64,
            )),
        ))
        .build()
        .unwrap();
    assert_eq!(data_types_in("SELECT a::INT64", &bigquery), ["INT64"]);
    // A spelling the base already has is the type data's error, not the parser's.
    assert_eq!(
        chronicle_authoring::TypeSpellings::builder()
            .extends(ansi::dialect().type_spellings())
            .spelling(chronicle_authoring::TypeSpec::new(
                [Word::other("int")],
                chronicle_authoring::TypeForm::Decimal
            ))
            .build(),
        Err(chronicle_authoring::TypeSpellingsError::DuplicateSpelling {
            spelling: "INT".to_owned()
        })
    );
}

// Window functions, quantified comparisons, special calls, set-operation tails.
