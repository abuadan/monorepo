//! The SQL standard baseline every other dialect starts from.

use chronicle::Dialect;

/// The standard dialect.
pub fn dialect() -> Dialect {
    Dialect::standard()
}
