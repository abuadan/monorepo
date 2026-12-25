//! The names a dialect declares, as the AST carries them for messages.

use std::fmt;

/// The name of the dialect that added a construct. It is shown to the reader; no layer decides
/// anything by it (D21, D90).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DialectName(String);

impl DialectName {
    /// The name, as the dialect declares it.
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DialectName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a dialect calls a construct it adds: a clause by the words it begins with, such as
/// `CONNECT BY`, any other by its declared name, such as `stage_reference`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConstructName(Called);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Called {
    /// Words of the dialect, which a message puts in backticks.
    Words(String),
    /// A phrase that quotes its SQL itself, such as "`JOIN` in an `UPDATE`".
    Phrase(String),
}

impl ConstructName {
    /// The words or the declared name `name`.
    pub fn new(name: impl Into<String>) -> Self {
        Self(Called::Words(name.into()))
    }

    /// The phrase `phrase`, which a message shows as it is.
    pub fn phrase(phrase: impl Into<String>) -> Self {
        Self(Called::Phrase(phrase.into()))
    }

    /// The name as text.
    pub fn as_str(&self) -> &str {
        match &self.0 {
            Called::Words(text) | Called::Phrase(text) => text,
        }
    }

    /// The name as a message shows it, its SQL in backticks.
    pub fn in_message(&self) -> impl fmt::Display + '_ {
        fmt::from_fn(|f| match &self.0 {
            Called::Words(words) => write!(f, "`{words}`"),
            Called::Phrase(phrase) => f.write_str(phrase),
        })
    }
}

impl fmt::Display for ConstructName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
