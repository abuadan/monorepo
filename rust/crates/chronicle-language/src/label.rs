//! A dialect's name for messages, which can be shown but not compared (D21).

use std::fmt;
use std::sync::Arc;

/// The name of the dialect a part belongs to, for messages (`postgres allows at most 3 name
/// parts`). It implements [`Display`](fmt::Display) and nothing else a caller could branch on: it
/// cannot be compared or read as a string, so no layer can choose behaviour by dialect (D21, D90).
///
/// ```compile_fail,E0369
/// use chronicle_language::DialectLabel;
///
/// let label = DialectLabel::new("postgres");
/// let _ = label == DialectLabel::new("postgres");
/// ```
#[derive(Clone)]
pub struct DialectLabel(Arc<str>);

impl DialectLabel {
    /// The label of the dialect named `name`.
    pub fn new(name: &str) -> Self {
        Self(name.into())
    }
}

impl fmt::Display for DialectLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for DialectLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DialectLabel({})", self.0)
    }
}
