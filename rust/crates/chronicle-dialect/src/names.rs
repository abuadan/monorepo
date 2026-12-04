//! The names a dialect gives to the things it declares.
//!
//! A [`Name`] is `lower_snake_case` (a clause, a source, a token form), a [`NodeName`] is
//! `CamelCase` (a node kind the dialect owns). Both are checked when they are made, so a malformed
//! name cannot reach the dialect compiler, and they are different types, so one cannot be passed
//! where the other is meant. A literal is checked while the program compiles:
//!
//! ```
//! use chronicle_dialect::{name, node_name};
//!
//! let clause = name!("qualify");
//! let node = node_name!("StageReference");
//! assert_eq!(clause.as_str(), "qualify");
//! assert_eq!(node.as_str(), "StageReference");
//! ```
//!
//! A name that is not a literal comes from [`Name::new`] or [`NodeName::new`], which report why it
//! is not accepted. The standard grammar's own levels and clauses are not names at all but
//! [`StandardLevel`] and [`crate::spec::CoreClause`], and a [`LevelKey`] or [`ClauseKey`] says
//! which of the two a reference is.

use crate::spec::CoreClause;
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

const fn is_camel(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_uppercase() {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        if !bytes[index].is_ascii_alphanumeric() {
            return false;
        }
        index += 1;
    }
    true
}

/// Text that is not a well-formed [`Name`] or [`NodeName`].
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
const CAMEL: &str = "CamelCase: an upper-case letter, then letters and digits";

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

/// A `CamelCase` name of a node kind a dialect owns.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeName(Cow<'static, str>);

impl NodeName {
    /// A literal, checked at compile time when used in a constant (see
    /// [`node_name!`](crate::node_name)).
    ///
    /// # Panics
    /// If `text` is not `CamelCase`.
    pub const fn from_static(text: &'static str) -> Self {
        assert!(is_camel(text), "a node name is CamelCase");
        Self(Cow::Borrowed(text))
    }

    pub fn new(text: &str) -> Result<Self, InvalidName> {
        if is_camel(text) {
            Ok(Self(Cow::Owned(text.to_owned())))
        } else {
            Err(InvalidName {
                text: text.to_owned(),
                expected: CAMEL,
            })
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for NodeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NodeName({:?})", self.as_str())
    }
}

impl fmt::Display for NodeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A [`Name`] literal, checked while the program compiles.
#[macro_export]
macro_rules! name {
    ($text:literal) => {{
        const NAME: $crate::names::Name = $crate::names::Name::from_static($text);
        NAME
    }};
}

/// A [`NodeName`] literal, checked while the program compiles.
#[macro_export]
macro_rules! node_name {
    ($text:literal) => {{
        const NAME: $crate::names::NodeName = $crate::names::NodeName::from_static($text);
        NAME
    }};
}

/// The precedence levels of standard SQL, loosest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StandardLevel {
    Or,
    And,
    Not,
    Is,
    Comparison,
    Predicate,
    Additive,
    Multiplicative,
    Unary,
    Cast,
}

impl StandardLevel {
    pub const ALL: [Self; 10] = [
        Self::Or,
        Self::And,
        Self::Not,
        Self::Is,
        Self::Comparison,
        Self::Predicate,
        Self::Additive,
        Self::Multiplicative,
        Self::Unary,
        Self::Cast,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Or => "or",
            Self::And => "and",
            Self::Not => "not",
            Self::Is => "is",
            Self::Comparison => "comparison",
            Self::Predicate => "predicate",
            Self::Additive => "additive",
            Self::Multiplicative => "multiplicative",
            Self::Unary => "unary",
            Self::Cast => "cast",
        }
    }
}

/// A precedence level: one of the standard ones, or one a dialect added.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LevelKey {
    Standard(StandardLevel),
    Custom(Name),
}

impl LevelKey {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Standard(level) => level.name(),
            Self::Custom(name) => name.as_str(),
        }
    }
}

impl From<StandardLevel> for LevelKey {
    fn from(level: StandardLevel) -> Self {
        Self::Standard(level)
    }
}

impl From<Name> for LevelKey {
    /// A name that spells a standard level is that level, so one level has one key.
    fn from(name: Name) -> Self {
        StandardLevel::ALL
            .into_iter()
            .find(|level| level.name() == name.as_str())
            .map_or(Self::Custom(name), Self::Standard)
    }
}

impl fmt::Display for LevelKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A clause of a SELECT: one of the core clauses, or one a dialect added.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ClauseKey {
    Core(CoreClause),
    Custom(Name),
}

impl ClauseKey {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Core(core) => core.name(),
            Self::Custom(name) => name.as_str(),
        }
    }

    /// The core clause this is, if it is one.
    pub fn core(&self) -> Option<CoreClause> {
        match self {
            Self::Core(core) => Some(*core),
            Self::Custom(_) => None,
        }
    }
}

impl From<CoreClause> for ClauseKey {
    fn from(core: CoreClause) -> Self {
        Self::Core(core)
    }
}

impl From<Name> for ClauseKey {
    /// A name that spells a core clause is that clause, so one clause has one key.
    fn from(name: Name) -> Self {
        CoreClause::from_name(name.as_str()).map_or(Self::Custom(name), Self::Core)
    }
}

impl fmt::Display for ClauseKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_check_their_shape_and_are_different_types() {
        assert!(Name::new("qualify").is_ok());
        assert!(Name::new("stage_2").is_ok());
        assert!(Name::new("Qualify").is_err());
        assert!(Name::new("two words").is_err());
        assert!(Name::new("").is_err());
        assert!(NodeName::new("StageReference").is_ok());
        assert!(NodeName::new("stage").is_err());
        assert!(NodeName::new("Stage_Ref").is_err());
        assert_eq!(name!("a_b").as_str(), "a_b");
        assert_eq!(node_name!("AB").to_string(), "AB");
    }

    #[test]
    fn keys_say_whether_a_reference_is_standard_or_the_dialects() {
        assert_eq!(LevelKey::from(StandardLevel::Additive).as_str(), "additive");
        assert_eq!(LevelKey::from(name!("pipe")).as_str(), "pipe");
        assert_eq!(
            ClauseKey::from(CoreClause::Having).core(),
            Some(CoreClause::Having)
        );
        assert_eq!(ClauseKey::from(name!("qualify")).core(), None);
    }
}
