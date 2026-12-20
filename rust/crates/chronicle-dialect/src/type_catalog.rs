//! The data types a dialect spells, and what each spelling means.
//!
//! A [`TypeSpec`] pairs the words a type is written with (one, or several as in `DOUBLE PRECISION`)
//! with a [`TypeForm`], which says how the logical type is built from what follows: nothing, a size
//! in parentheses, or a type or fields in angle brackets. The parser matches the longest spelling
//! first; a type no spec names is still read as a (possibly qualified) name, so a user-defined type
//! parses.

use crate::operator_form::Word;
use chronicle_types::{DataType, FloatWidth, IntWidth};

/// How the logical type of a spelling is built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeForm {
    /// Always this type: `INT`, `BOOLEAN`, `DOUBLE PRECISION`. Parentheses with numbers may follow
    /// and are kept in the tree (`TIMESTAMP(3)`).
    Fixed(DataType),
    /// Exact numeric with optional precision and scale: `NUMERIC(10, 2)`.
    Decimal,
    /// Character data with an optional maximum length: `VARCHAR(255)`.
    Text,
    /// A list of one element type: `ARRAY<INT64>`.
    Array,
    /// A record of named or unnamed members: `STRUCT<a INT64, b STRING>`.
    Struct,
}

/// One spelling of a type.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TypeSpec {
    /// The words, in order.
    pub words: Vec<Word>,
    pub form: TypeForm,
}

impl TypeSpec {
    pub fn new(words: impl IntoIterator<Item = Word>, form: TypeForm) -> Self {
        Self {
            words: words.into_iter().collect(),
            form,
        }
    }
}

/// The types of ANSI SQL, plus the array and struct forms most dialects share.
pub(crate) fn ansi_types() -> Vec<TypeSpec> {
    use TypeForm::{Array, Decimal, Fixed, Struct, Text};
    let w = |words: &[&str]| -> Vec<Word> { words.iter().map(|word| Word::other(word)).collect() };
    let fixed = |words: Vec<Word>, data_type: DataType| TypeSpec::new(words, Fixed(data_type));
    vec![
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
                with_time_zone: false,
            },
        ),
        fixed(
            w(&["TIMESTAMP", "WITH", "TIME", "ZONE"]),
            DataType::Timestamp {
                with_time_zone: true,
            },
        ),
        fixed(w(&["JSON"]), DataType::Json),
        fixed(w(&["UUID"]), DataType::Uuid),
        TypeSpec::new(w(&["ARRAY"]), Array),
        TypeSpec::new(w(&["STRUCT"]), Struct),
    ]
}
