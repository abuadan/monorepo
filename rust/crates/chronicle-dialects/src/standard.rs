//! The SQL standard baseline every other dialect starts from.

use chronicle_authoring::Dialect;

/// The standard dialect.
pub fn dialect() -> Dialect {
    Dialect::standard()
}
