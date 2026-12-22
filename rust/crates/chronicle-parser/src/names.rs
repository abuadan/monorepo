//! The names a dialect gives to the things it declares.
//!
//! A [`Name`] is `lower_snake_case` (a clause, a source, a token form), a [`NodeName`] is
//! `CamelCase` (a node kind the dialect owns). Both are checked when they are made, so a malformed
//! name cannot reach the dialect compiler, and they are different types, so one cannot be passed
//! where the other is meant. A literal is checked while the program compiles:
//!
//! ```
//! use chronicle_parser::{name, node_name};
//!
//! let clause = name!("qualify");
//! let node = node_name!("StageReference");
//! assert_eq!(clause.as_str(), "qualify");
//! assert_eq!(node.as_str(), "StageReference");
//! ```
//!
//! A name that is not a literal comes from [`Name::new`] or [`NodeName::new`], which report why it
//! is not accepted. The ANSI grammar's own levels and clauses are not names at all but
//! [`AnsiLevel`] and [`crate::spec::CoreClause`], and a [`LevelKey`] or [`ClauseKey`] says
//! which of the two a reference is.

use crate::hook::HookClause;
use crate::spec::CoreClause;
pub use chronicle_language::{InvalidName, Name};
use std::borrow::Cow;
use std::fmt;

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

const CAMEL: &str = "CamelCase: an upper-case letter, then letters and digits";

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

/// A [`NodeName`] literal, checked while the program compiles.
#[macro_export]
macro_rules! node_name {
    ($text:literal) => {{
        const NAME: $crate::names::NodeName = $crate::names::NodeName::from_static($text);
        NAME
    }};
}

/// The precedence levels of ANSI SQL, loosest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AnsiLevel {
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

impl AnsiLevel {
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

/// A precedence level: one of the ANSI ones, or one a dialect added.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LevelKey {
    Ansi(AnsiLevel),
    Custom(Name),
}

impl LevelKey {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Ansi(level) => level.name(),
            Self::Custom(name) => name.as_str(),
        }
    }
}

impl From<AnsiLevel> for LevelKey {
    fn from(level: AnsiLevel) -> Self {
        Self::Ansi(level)
    }
}

impl From<Name> for LevelKey {
    /// A name that spells an ANSI level is that level, so one level has one key.
    fn from(name: Name) -> Self {
        AnsiLevel::ALL
            .into_iter()
            .find(|level| level.name() == name.as_str())
            .map_or(Self::Custom(name), Self::Ansi)
    }
}

impl fmt::Display for LevelKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A clause of a slot set: one of SELECT's core clauses, or one a dialect added.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ClauseKey {
    Core(CoreClause),
    /// A clause a rule parses, by the name the dialect declared.
    Custom(Name),
    /// A clause a hook parses: the hook's type, with no name.
    Hook(HookClause),
}

impl ClauseKey {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Core(core) => core.name(),
            Self::Custom(name) => name.as_str(),
            Self::Hook(clause) => clause.words(),
        }
    }

    /// The core clause this is, if it is one.
    pub fn core(&self) -> Option<CoreClause> {
        match self {
            Self::Core(core) => Some(*core),
            Self::Custom(_) | Self::Hook(_) => None,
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
    use crate::name;

    #[test]
    fn names_check_their_shape_and_are_different_types() {
        assert!(NodeName::new("StageReference").is_ok());
        assert!(NodeName::new("stage").is_err());
        assert!(NodeName::new("Stage_Ref").is_err());
        assert_eq!(node_name!("AB").to_string(), "AB");
    }

    #[test]
    fn keys_say_whether_a_reference_is_ansi_or_the_dialects() {
        assert_eq!(LevelKey::from(AnsiLevel::Additive).as_str(), "additive");
        assert_eq!(LevelKey::from(name!("pipe")).as_str(), "pipe");
        assert_eq!(
            ClauseKey::from(CoreClause::Having).core(),
            Some(CoreClause::Having)
        );
        assert_eq!(ClauseKey::from(name!("qualify")).core(), None);
    }
}
