//! The names a dialect declares, as the AST carries them for messages.

use std::fmt;

/// The name of the dialect that added a construct. It is shown to the reader; no layer decides
/// anything by it (D21, D90).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DialectName(String);

/// What a dialect calls a construct it adds: a clause by the words it begins with, such as
/// `CONNECT BY`, any other by its declared name, such as `stage_reference`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConstructName(String);

macro_rules! declared_name {
    ($Name:ident) => {
        impl $Name {
            /// The name, as the dialect declares it.
            pub fn new(name: impl Into<String>) -> Self {
                Self(name.into())
            }

            /// The name as text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $Name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

declared_name!(DialectName);
declared_name!(ConstructName);
