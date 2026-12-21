//! The name a dialect gives to a thing it declares: a [`Name`] is `lower_snake_case` (a clause, a
//! source, a token form). It is checked when it is made, so a malformed name cannot reach a
//! dialect's build. A literal is checked while the program compiles:
//!
//! ```
//! use chronicle_language::name;
//!
//! let clause = name!("qualify");
//! assert_eq!(clause.as_str(), "qualify");
//! ```
//!
//! A name that is not a literal comes from [`Name::new`], which reports why it is not accepted.

use std::borrow::Cow;
use std::fmt;

const fn is_snake(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_lowercase() {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if !(byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_') {
            return false;
        }
        index += 1;
    }
    true
}

/// Text that is not a well-formed name: a [`Name`], or another kind of declared name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidName {
    pub text: String,
    /// What the name should have looked like.
    pub expected: &'static str,
}

impl fmt::Display for InvalidName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not a valid name ({})", self.text, self.expected)
    }
}

impl std::error::Error for InvalidName {}

const SNAKE: &str =
    "lower_snake_case: a lower-case letter, then lower-case letters, digits and `_`";

/// A `lower_snake_case` name: of a clause, a table source, a form or a token form.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Name(Cow<'static, str>);

impl Name {
    /// A literal, checked at compile time when used in a constant (see [`name!`](crate::name)).
    ///
    /// # Panics
    /// If `text` is not `lower_snake_case`.
    pub const fn from_static(text: &'static str) -> Self {
        assert!(is_snake(text), "a name is lower_snake_case");
        Self(Cow::Borrowed(text))
    }

    pub fn new(text: &str) -> Result<Self, InvalidName> {
        if is_snake(text) {
            Ok(Self(Cow::Owned(text.to_owned())))
        } else {
            Err(InvalidName {
                text: text.to_owned(),
                expected: SNAKE,
            })
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Name({:?})", self.as_str())
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A [`Name`] literal, checked while the program compiles.
#[macro_export]
macro_rules! name {
    ($text:literal) => {{
        const NAME: $crate::Name = $crate::Name::from_static($text);
        NAME
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_check_their_shape() {
        assert!(Name::new("qualify").is_ok());
        assert!(Name::new("stage_2").is_ok());
        assert!(Name::new("Qualify").is_err());
        assert!(Name::new("two words").is_err());
        assert!(Name::new("").is_err());
        assert_eq!(name!("a_b").as_str(), "a_b");
    }
}
