//! The data types a dialect spells, and what each spelling means.
//!
//! A [`TypeSpec`] pairs the words a type is written with (one, or several as in `DOUBLE PRECISION`)
//! with a [`TypeForm`], which says how the logical type is built from what follows: nothing, a size
//! in parentheses, or a type or fields in angle brackets. The parser matches the longest spelling
//! first; a type no spec names is still read as a (possibly qualified) name, so a user-defined type
//! parses.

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
    /// Upper-cased words, in order.
    pub words: Vec<String>,
    pub form: TypeForm,
}

impl TypeSpec {
    pub fn new(words: &[&str], form: TypeForm) -> Self {
        Self {
            words: words.iter().map(|w| w.to_ascii_uppercase()).collect(),
            form,
        }
    }
}

/// The types of standard SQL, plus the array and struct forms most dialects share.
pub(crate) fn standard_types() -> Vec<TypeSpec> {
    use TypeForm::{Array, Decimal, Fixed, Struct, Text};
    let fixed = |words: &[&str], data_type: DataType| TypeSpec::new(words, Fixed(data_type));
    vec![
        fixed(&["BOOLEAN"], DataType::Boolean),
        fixed(&["BOOL"], DataType::Boolean),
        fixed(&["SMALLINT"], DataType::Int(IntWidth::W16)),
        fixed(&["INT"], DataType::Int(IntWidth::W32)),
        fixed(&["INTEGER"], DataType::Int(IntWidth::W32)),
        fixed(&["BIGINT"], DataType::Int(IntWidth::W64)),
        fixed(&["REAL"], DataType::Float(FloatWidth::W32)),
        fixed(&["FLOAT"], DataType::Float(FloatWidth::W64)),
        fixed(&["DOUBLE", "PRECISION"], DataType::Float(FloatWidth::W64)),
        TypeSpec::new(&["NUMERIC"], Decimal),
        TypeSpec::new(&["DECIMAL"], Decimal),
        TypeSpec::new(&["VARCHAR"], Text),
        TypeSpec::new(&["CHAR"], Text),
        TypeSpec::new(&["CHARACTER", "VARYING"], Text),
        fixed(&["TEXT"], DataType::String { max_len: None }),
        fixed(&["BYTEA"], DataType::Bytes),
        fixed(&["DATE"], DataType::Date),
        fixed(&["TIME"], DataType::Time),
        fixed(
            &["TIMESTAMP"],
            DataType::Timestamp {
                with_time_zone: false,
            },
        ),
        fixed(
            &["TIMESTAMP", "WITH", "TIME", "ZONE"],
            DataType::Timestamp {
                with_time_zone: true,
            },
        ),
        fixed(&["JSON"], DataType::Json),
        fixed(&["UUID"], DataType::Uuid),
        TypeSpec::new(&["ARRAY"], Array),
        TypeSpec::new(&["STRUCT"], Struct),
    ]
}
