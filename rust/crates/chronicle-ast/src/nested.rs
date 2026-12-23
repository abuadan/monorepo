//! `Clone`, `Debug`, `PartialEq` and `Hash` for the types every nested value passes through.
//!
//! Derived, these recurse as deep as the SQL nests and overflow the stack. Each is what the derive
//! gives, run through [`with_room`]. Every cycle in the AST passes [`Expr`], [`Query`] or
//! [`Chain`], so no other type needs it.

use crate::{Chain, Expr, Query};
use chronicle_syntax::with_room;
use std::{
    fmt,
    hash::{Hash, Hasher},
};

/// The traits for a struct, all of whose fields are named: one left out does not compile.
macro_rules! nested {
    ($name:ident $(<$($parameter:ident),+>)? { $($field:ident),+ }) => {
        impl $(<$($parameter: Clone),+>)? Clone for $name $(<$($parameter),+>)? {
            fn clone(&self) -> Self {
                let Self { $($field),+ } = self;
                with_room(|| Self { $($field: $field.clone()),+ })
            }
        }

        impl $(<$($parameter: fmt::Debug),+>)? fmt::Debug for $name $(<$($parameter),+>)? {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let Self { $($field),+ } = self;
                with_room(|| {
                    f.debug_struct(stringify!($name))
                        $(.field(stringify!($field), $field))+
                        .finish()
                })
            }
        }

        impl $(<$($parameter: PartialEq),+>)? PartialEq for $name $(<$($parameter),+>)? {
            fn eq(&self, other: &Self) -> bool {
                let Self { $($field),+ } = self;
                with_room(|| $(*$field == other.$field)&&+)
            }
        }

        impl $(<$($parameter: Hash),+>)? Hash for $name $(<$($parameter),+>)? {
            fn hash<H: Hasher>(&self, state: &mut H) {
                let Self { $($field),+ } = self;
                with_room(|| { $($field.hash(state);)+ });
            }
        }
    };
}

nested!(Expr { kind, loc });
nested!(Query {
    with,
    body,
    order_by,
    limit,
    fetch,
    loc
});
nested!(Chain<T, Op> { first, links });
