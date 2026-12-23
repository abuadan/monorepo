//! `ansi`'s type spellings, as language data (`TypeSpellings`, which documents what a spelling is).
//! The parser matches the longest spelling first; a type no spelling names is still read as a
//! (possibly qualified) name, so a user-defined type parses.

use chronicle_authoring::operator_form::Word;
use chronicle_authoring::{
    DataType, DialectBuilder, FloatWidth, IntWidth, TimeZone, TypeForm, TypeSpec,
};

/// Add the types of ANSI SQL, plus the array and struct forms most dialects share.
pub(super) fn declare(builder: DialectBuilder) -> DialectBuilder {
    use TypeForm::{Array, Decimal, Fixed, Struct, Text};
    let w = |words: &[&str]| -> Vec<Word> { words.iter().map(|word| Word::other(word)).collect() };
    let fixed = |words: Vec<Word>, data_type: DataType| TypeSpec::new(words, Fixed(data_type));
    let specs = vec![
        fixed(w(&["BOOLEAN"]), DataType::Boolean),
        fixed(w(&["BOOL"]), DataType::Boolean),
        fixed(w(&["SMALLINT"]), DataType::Int(IntWidth::W16)),
        fixed(w(&["INT"]), DataType::Int(IntWidth::W32)),
        fixed(w(&["INTEGER"]), DataType::Int(IntWidth::W32)),
        fixed(w(&["BIGINT"]), DataType::Int(IntWidth::W64)),
        fixed(w(&["REAL"]), DataType::Float(FloatWidth::W32)),
        fixed(w(&["FLOAT"]), DataType::Float(FloatWidth::W64)),
        fixed(
            w(&["DOUBLE", "PRECISION"]),
            DataType::Float(FloatWidth::W64),
        ),
        TypeSpec::new(w(&["NUMERIC"]), Decimal),
        TypeSpec::new(w(&["DECIMAL"]), Decimal),
        TypeSpec::new(w(&["VARCHAR"]), Text),
        TypeSpec::new(w(&["CHAR"]), Text),
        TypeSpec::new(w(&["CHARACTER", "VARYING"]), Text),
        fixed(w(&["TEXT"]), DataType::String { max_len: None }),
        fixed(w(&["BYTEA"]), DataType::Bytes),
        // `BLOB(10K)`: the size is a large-object length (SQL:2023 5.2 `<large object length>`).
        fixed(w(&["BLOB"]), DataType::Bytes),
        fixed(w(&["DATE"]), DataType::Date),
        fixed(w(&["TIME"]), DataType::Time),
        fixed(
            w(&["TIMESTAMP"]),
            DataType::Timestamp {
                time_zone: TimeZone::Without,
            },
        ),
        fixed(
            w(&["TIMESTAMP", "WITH", "TIME", "ZONE"]),
            DataType::Timestamp {
                time_zone: TimeZone::With,
            },
        ),
        fixed(w(&["JSON"]), DataType::Json),
        fixed(w(&["UUID"]), DataType::Uuid),
        TypeSpec::new(w(&["ARRAY"]), Array),
        TypeSpec::new(w(&["STRUCT"]), Struct),
    ];
    specs.into_iter().fold(builder, DialectBuilder::data_type)
}
