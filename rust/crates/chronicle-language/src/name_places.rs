//! Where a name can stand, and a set of such places.
//!
//! The parser says which place it is at ([`NamePosition`]), and a dialect's data says what holds
//! there: whether a word may be a name ([`Words::may_be_name`](crate::Words::may_be_name)) and how
//! many parts a name may have ([`NameRules::most_parts`](crate::NameRules::most_parts)). Nothing
//! here names a dialect.

use std::fmt;

/// The place a name stands in, so messages and word data can say more than "a name".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamePosition {
    /// A column where no expression begins: after a dot, in a list of columns, where one is
    /// defined.
    Column,
    /// The first name of an expression, which no `(` follows: the `a` of `a + 1` and of `a.b`.
    Operand,
    Table,
    /// The alias of a table, and of whatever else is no [`Label`](Self::Label).
    Alias,
    /// The label of a query's column with no `AS` before it: the `b` of `SELECT a b`.
    BareAlias,
    /// A name that cannot be mistaken for anything else, for where it stands: the label of a
    /// query's column after `AS` (`SELECT a AS b`), and any name after a dot (`t.b`), where a word
    /// may also stand that has the place of the path itself.
    Label,
    CteName,
    /// A function's name, the first name of an expression that a `(` follows included.
    Function,
    Schema,
    Index,
    Window,
    Constraint,
    DataType,
    /// The parameter of a function, where the function is defined.
    Parameter,
    /// A setting of the database: the `user_version` of `PRAGMA user_version`.
    Setting,
}

impl NamePosition {
    const ALL: [Self; 15] = [
        Self::Column,
        Self::Operand,
        Self::Table,
        Self::Alias,
        Self::BareAlias,
        Self::Label,
        Self::CteName,
        Self::Function,
        Self::Schema,
        Self::Index,
        Self::Window,
        Self::Constraint,
        Self::DataType,
        Self::Parameter,
        Self::Setting,
    ];

    /// The place of a name after a dot, in a path that begins at this one. No expression begins
    /// there: `t.cast` is a column where `cast` is none.
    pub const fn after_dot(self) -> Self {
        match self {
            Self::Operand => Self::Column,
            Self::Column
            | Self::Table
            | Self::Alias
            | Self::BareAlias
            | Self::Label
            | Self::CteName
            | Self::Function
            | Self::Schema
            | Self::Index
            | Self::Window
            | Self::Constraint
            | Self::DataType
            | Self::Parameter
            | Self::Setting => self,
        }
    }

    const fn bit(self) -> u16 {
        1 << self as u16
    }
}

impl fmt::Display for NamePosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Column | Self::Operand => "a column name",
            Self::Table => "a table name",
            Self::Alias | Self::BareAlias | Self::Label => "an alias",
            Self::CteName => "a common table expression name",
            Self::Function => "a function name",
            Self::Schema => "a schema name",
            Self::Index => "an index name",
            Self::Window => "a window name",
            Self::Constraint => "a constraint name",
            Self::DataType => "a data type",
            Self::Parameter => "a parameter name",
            Self::Setting => "a setting name",
        })
    }
}

/// The places where a word, written unquoted, may be a name.
///
/// ```
/// use chronicle_language::{NamePlaces, NamePosition};
///
/// // A word that names a function or a type and nothing else, as Postgres has.
/// const CALLED: NamePlaces = NamePlaces::only(&[NamePosition::Function, NamePosition::DataType]);
/// assert!(CALLED.allows(NamePosition::Function));
/// assert!(!CALLED.allows(NamePosition::Table));
/// // And one that names anything else.
/// const OTHERS: NamePlaces = NamePlaces::except(&[NamePosition::Function, NamePosition::DataType]);
/// assert!(OTHERS.allows(NamePosition::Table));
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct NamePlaces(u16);

impl NamePlaces {
    /// No place: the word is reserved.
    pub const NOWHERE: Self = Self(0);

    /// Every place a name can stand in.
    pub const ANYWHERE: Self = Self::only(&NamePosition::ALL);

    /// These places alone.
    pub const fn only(places: &[NamePosition]) -> Self {
        let mut bits = 0;
        let mut index = 0;
        while index < places.len() {
            bits |= places[index].bit();
            index += 1;
        }
        Self(bits)
    }

    /// Every place but these.
    pub const fn except(places: &[NamePosition]) -> Self {
        Self(Self::ANYWHERE.0 & !Self::only(places).0)
    }

    /// Whether a word with these places names nothing: it is a label of a query's column at most.
    pub(crate) const fn name_nothing(self) -> bool {
        self.0 & !Self::only(&[NamePosition::Label, NamePosition::BareAlias]).0 == 0
    }

    /// Whether `position` is one of these places.
    pub const fn allows(self, position: NamePosition) -> bool {
        self.0 & position.bit() != 0
    }
}

impl fmt::Debug for NamePlaces {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let places = NamePosition::ALL.into_iter();
        f.debug_set()
            .entries(places.filter(|place| self.allows(*place)))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::{NamePlaces, NamePosition};

    /// `ALL` is written by hand; each place has a bit of its own in it.
    #[test]
    fn every_place_is_listed_once() {
        for (index, place) in NamePosition::ALL.into_iter().enumerate() {
            assert_eq!(place as usize, index);
            assert!(NamePlaces::ANYWHERE.allows(place));
            assert!(!NamePlaces::NOWHERE.allows(place));
        }
        // The last variant: one added after it must be listed too.
        assert_eq!(NamePosition::ALL.len(), NamePosition::Setting as usize + 1);
    }

    /// The four classes of a Postgres keyword, by the places of a name that is no label.
    #[test]
    fn places_are_stated_by_what_they_have_or_lack() {
        use NamePosition::{Alias, Column, DataType, Function, Table};
        let types_and_functions = [Function, DataType];
        let not_called = NamePlaces::except(&types_and_functions);
        let only_called = NamePlaces::only(&types_and_functions);
        for place in types_and_functions {
            assert!(!not_called.allows(place) && only_called.allows(place));
        }
        for place in [Alias, Column, Table] {
            assert!(not_called.allows(place) && !only_called.allows(place));
        }
        assert_eq!(NamePlaces::except(&[]), NamePlaces::ANYWHERE);
        assert_eq!(NamePlaces::only(&[]), NamePlaces::NOWHERE);
        assert_eq!(format!("{only_called:?}"), "{Function, DataType}");
    }

    #[test]
    fn only_the_first_name_of_an_expression_begins_it() {
        for place in NamePosition::ALL {
            let expected = match place {
                NamePosition::Operand => NamePosition::Column,
                other => other,
            };
            assert_eq!(place.after_dot(), expected);
        }
    }
}
