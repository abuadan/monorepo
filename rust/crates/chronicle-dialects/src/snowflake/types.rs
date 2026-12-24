//! The types whose meaning is known, by the spellings of docs.snowflake.com/en
//! (sql-reference/intro-summary-data-types, and the page of each kind). `VARIANT`, `ARRAY`,
//! `GEOGRAPHY` and the others this crate has no meaning for are read as names, as the type somebody
//! made is (data-types-user-defined): only a catalog can say whether a name is one.
//!
//! What is written in brackets after a structured type, a vector or a `DECFLOAT`, and the interval
//! types, are not supported yet.

use chronicle_authoring::operator_form::Word;
use chronicle_authoring::{
    DataType, DecimalSize, DialectBuilder, FloatWidth, TimeZone, TypeArguments, TypeForm,
    TypeNames, TypeSpec,
};

/// `INT` and its kin: "always defaults to NUMBER(38, 0)" (sql-reference/data-types-numeric).
const WHOLE_NUMBER: DataType = DataType::Decimal(Some(DecimalSize {
    precision: 38,
    scale: Some(0),
}));

/// Add the types, and how a type is written.
pub(super) fn declare(builder: DialectBuilder) -> DialectBuilder {
    use TypeForm::{Decimal, Fixed, Text};
    let float = || Fixed(DataType::Float(FloatWidth::W64));
    let timestamp = |time_zone| Fixed(DataType::Timestamp { time_zone });
    let without = || timestamp(TimeZone::Without);
    let with = || timestamp(TimeZone::With);
    let specs = [
        ("NUMBER", Decimal),
        ("DECIMAL", Decimal),
        ("DEC", Decimal),
        ("NUMERIC", Decimal),
        ("INT", Fixed(WHOLE_NUMBER)),
        ("INTEGER", Fixed(WHOLE_NUMBER)),
        ("BIGINT", Fixed(WHOLE_NUMBER)),
        ("SMALLINT", Fixed(WHOLE_NUMBER)),
        ("TINYINT", Fixed(WHOLE_NUMBER)),
        ("BYTEINT", Fixed(WHOLE_NUMBER)),
        ("FLOAT", float()),
        ("FLOAT4", float()),
        ("FLOAT8", float()),
        ("DOUBLE", float()),
        ("DOUBLE PRECISION", float()),
        ("REAL", float()),
        ("VARCHAR", Text),
        ("CHAR", Text),
        ("CHARACTER", Text),
        ("NCHAR", Text),
        ("STRING", Text),
        ("TEXT", Text),
        ("VARCHAR2", Text),
        ("NVARCHAR", Text),
        ("NVARCHAR2", Text),
        // No page has this one, and none excludes it: not verified.
        ("CHARACTER VARYING", Text),
        ("CHAR VARYING", Text),
        ("NCHAR VARYING", Text),
        ("BINARY", Fixed(DataType::Bytes)),
        ("VARBINARY", Fixed(DataType::Bytes)),
        ("BOOLEAN", Fixed(DataType::Boolean)),
        ("DATE", Fixed(DataType::Date)),
        ("TIME", Fixed(DataType::Time)),
        ("DATETIME", without()),
        // One of the three, by a parameter of the session; without a time zone unless that is set.
        ("TIMESTAMP", without()),
        ("TIMESTAMP_NTZ", without()),
        ("TIMESTAMPNTZ", without()),
        ("TIMESTAMP WITHOUT TIME ZONE", without()),
        ("TIMESTAMP_LTZ", with()),
        ("TIMESTAMPLTZ", with()),
        ("TIMESTAMP WITH LOCAL TIME ZONE", with()),
        ("TIMESTAMP_TZ", with()),
        ("TIMESTAMPTZ", with()),
        ("TIMESTAMP WITH TIME ZONE", with()),
        ("UUID", Fixed(DataType::Uuid)),
    ];
    let builder = builder
        .type_names(TypeNames::Qualified)
        .type_arguments(TypeArguments::BySpelling);
    specs
        .into_iter()
        .fold(builder, |builder, (spelling, form)| {
            let words: Vec<Word> = spelling.split(' ').map(Word::other).collect();
            builder.data_type(TypeSpec::new(words, form))
        })
}
