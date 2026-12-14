//! The ANSI SQL baseline (ISO/IEC 9075) every other dialect starts from.

use chronicle_authoring::Dialect;

/// The ANSI dialect.
pub fn dialect() -> Dialect {
    Dialect::ansi()
}
