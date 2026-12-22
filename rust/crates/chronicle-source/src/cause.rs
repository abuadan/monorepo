//! An [`io::Error`] as the cause of one of our own errors.

use std::{fmt, io, ops::Deref, sync::Arc};

/// The system's error behind an error of ours, which adds the path and the operation
/// (conventions.md R2).
///
/// Errors are `Clone + Eq` (R3) and [`io::Error`] is neither, so this shares one, and two are equal
/// when their kind and their text are.
#[derive(Debug, Clone)]
pub struct IoCause(Arc<io::Error>);

impl From<io::Error> for IoCause {
    fn from(error: io::Error) -> Self {
        Self(Arc::new(error))
    }
}

impl Deref for IoCause {
    type Target = io::Error;

    fn deref(&self) -> &io::Error {
        &self.0
    }
}

impl PartialEq for IoCause {
    fn eq(&self, other: &Self) -> bool {
        self.kind() == other.kind() && self.to_string() == other.to_string()
    }
}

impl Eq for IoCause {}

impl fmt::Display for IoCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::IoCause;
    use std::io;

    #[test]
    fn causes_are_equal_when_kind_and_text_are() {
        let cause = |kind, text: &str| IoCause::from(io::Error::new(kind, text));
        let denied = cause(io::ErrorKind::PermissionDenied, "denied");
        assert_eq!(denied, denied.clone());
        assert_eq!(denied, cause(io::ErrorKind::PermissionDenied, "denied"));
        assert_ne!(denied, cause(io::ErrorKind::NotFound, "denied"));
        assert_ne!(denied, cause(io::ErrorKind::PermissionDenied, "refused"));
    }
}
