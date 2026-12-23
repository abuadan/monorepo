//! The logical data types of SQL, independent of any dialect's spelling.
//!
//! A dialect spells a type many ways (`INT`, `INTEGER`, `INT64`, `BIGINT`); a tool that reasons
//! about columns wants one answer. [`DataType`] is that answer. The parser records what was written;
//! a dialect's type catalog says which [`DataType`] a spelling means. This crate has no parser or
//! dialect dependency, so a catalog or a connector can use it alone.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

use std::fmt;

/// The width of an integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IntWidth {
    W8,
    W16,
    W32,
    W64,
}

/// The width of a floating point number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FloatWidth {
    W32,
    W64,
}

/// The size of an exact numeric: how many digits, and how many of them follow the point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DecimalSize {
    pub precision: u32,
    /// `None` where only a precision is written.
    pub scale: Option<u32>,
}

/// Whether a timestamp has a time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimeZone {
    With,
    Without,
}

/// A named, typed member of a struct. A struct member may be unnamed (`STRUCT<INT64>`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Field {
    pub name: Option<String>,
    pub data_type: DataType,
}

/// A logical data type.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DataType {
    Boolean,
    Int(IntWidth),
    Float(FloatWidth),
    /// Exact numeric. `None` means the dialect's default size.
    Decimal(Option<DecimalSize>),
    /// Character data, with a maximum length if the type has one.
    String {
        max_len: Option<u64>,
    },
    Bytes,
    Date,
    Time,
    Timestamp {
        time_zone: TimeZone,
    },
    Interval,
    Json,
    Uuid,
    Array(Box<DataType>),
    Struct(Vec<Field>),
    /// A type a dialect spells but this model has no variant for, kept by its upper-cased spelling
    /// so nothing is lost.
    Other(String),
}

impl fmt::Display for DataType {
    /// A dialect-neutral spelling, for messages and manifests.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Boolean => f.write_str("boolean"),
            Self::Int(IntWidth::W8) => f.write_str("int8"),
            Self::Int(IntWidth::W16) => f.write_str("int16"),
            Self::Int(IntWidth::W32) => f.write_str("int32"),
            Self::Int(IntWidth::W64) => f.write_str("int64"),
            Self::Float(FloatWidth::W32) => f.write_str("float32"),
            Self::Float(FloatWidth::W64) => f.write_str("float64"),
            Self::Decimal(None) => f.write_str("decimal"),
            Self::Decimal(Some(DecimalSize {
                precision,
                scale: None,
            })) => write!(f, "decimal({precision})"),
            Self::Decimal(Some(DecimalSize {
                precision,
                scale: Some(scale),
            })) => write!(f, "decimal({precision}, {scale})"),
            Self::String { max_len: Some(n) } => write!(f, "string({n})"),
            Self::String { max_len: None } => f.write_str("string"),
            Self::Bytes => f.write_str("bytes"),
            Self::Date => f.write_str("date"),
            Self::Time => f.write_str("time"),
            Self::Timestamp {
                time_zone: TimeZone::With,
            } => f.write_str("timestamp with time zone"),
            Self::Timestamp {
                time_zone: TimeZone::Without,
            } => f.write_str("timestamp"),
            Self::Interval => f.write_str("interval"),
            Self::Json => f.write_str("json"),
            Self::Uuid => f.write_str("uuid"),
            Self::Array(element) => write!(f, "array<{element}>"),
            Self::Struct(fields) => {
                f.write_str("struct<")?;
                for (index, field) in fields.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    match &field.name {
                        Some(name) => write!(f, "{name} {}", field.data_type)?,
                        None => write!(f, "{}", field.data_type)?,
                    }
                }
                f.write_str(">")
            }
            Self::Other(spelling) => f.write_str(&spelling.to_ascii_lowercase()),
        }
    }
}

impl DataType {
    /// An array of `element`.
    pub fn array_of(element: DataType) -> Self {
        Self::Array(Box::new(element))
    }

    /// Whether values of this type can be ordered and compared by the ANSI operators.
    /// Arrays, structs, JSON and unknown types are not assumed to be.
    pub fn is_comparable(&self) -> bool {
        !matches!(
            self,
            Self::Array(_) | Self::Struct(_) | Self::Json | Self::Other(_)
        )
    }

    /// Whether this is a number.
    pub fn is_numeric(&self) -> bool {
        matches!(self, Self::Int(_) | Self::Float(_) | Self::Decimal(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_is_neutral_and_nests() {
        let ty = DataType::array_of(DataType::Struct(vec![
            Field {
                name: Some("id".into()),
                data_type: DataType::Int(IntWidth::W64),
            },
            Field {
                name: None,
                data_type: DataType::Decimal(Some(DecimalSize {
                    precision: 10,
                    scale: Some(2),
                })),
            },
        ]));
        assert_eq!(ty.to_string(), "array<struct<id int64, decimal(10, 2)>>");
        assert_eq!(DataType::Other("GEOGRAPHY".into()).to_string(), "geography");
    }

    #[test]
    fn display_says_every_part_of_a_decimal_and_a_timestamp() {
        let sized = |precision, scale| DataType::Decimal(Some(DecimalSize { precision, scale }));
        let timestamp = |time_zone| DataType::Timestamp { time_zone };
        for (ty, text) in [
            (DataType::Decimal(None), "decimal"),
            (sized(10, None), "decimal(10)"),
            (sized(10, Some(0)), "decimal(10, 0)"),
            (sized(10, Some(2)), "decimal(10, 2)"),
            (timestamp(TimeZone::Without), "timestamp"),
            (timestamp(TimeZone::With), "timestamp with time zone"),
        ] {
            assert_eq!(ty.to_string(), text);
        }
    }

    #[test]
    fn classification_follows_the_variant() {
        assert!(DataType::Int(IntWidth::W32).is_numeric());
        assert!(!DataType::String { max_len: None }.is_numeric());
        assert!(DataType::Date.is_comparable());
        assert!(!DataType::array_of(DataType::Boolean).is_comparable());
    }
}
