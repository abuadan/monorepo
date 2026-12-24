//! The types whose meaning is known, by every spelling Postgres has for them. Any other name, with
//! or without a schema, is read as a type too: only a catalog can say whether it is one, so
//! `CREATE TABLE t (b BLOB)` parses and says nothing of what `BLOB` is.

use chronicle_authoring::operator_form::Word;
use chronicle_authoring::{
    DataType, DialectBuilder, FloatWidth, IntWidth, TimeZone, TypeArguments, TypeForm, TypeNames,
    TypeSpec,
};

/// Add the types, and how a type is written.
pub(super) fn declare(builder: DialectBuilder) -> DialectBuilder {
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
        ("DEC", Decimal),
        ("VARCHAR", Text),
        ("CHAR", Text),
        ("CHAR VARYING", Text),
        ("CHARACTER", Text),
        ("CHARACTER VARYING", Text),
        ("NCHAR", Text),
        ("NCHAR VARYING", Text),
        ("TEXT", Fixed(DataType::String { max_len: None })),
        ("BYTEA", Fixed(DataType::Bytes)),
        ("DATE", Fixed(DataType::Date)),
        ("TIME", Fixed(DataType::Time)),
        ("TIMESTAMP", timestamp(TimeZone::Without)),
        ("TIMESTAMP WITH TIME ZONE", timestamp(TimeZone::With)),
        ("JSON", Fixed(DataType::Json)),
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
