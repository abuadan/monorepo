//! The SQL standard keyword enum, generated from the checked-in word list.
//!
//! `build.rs` reads `data/keywords.txt` and defines `for_all_keywords!` in the
//! build output. This callback macro turns the source list into the enum and
//! its spelling/lookup table, keeping the data list independent from the Rust
//! representation.

macro_rules! keyword_enum {
    ([$(($spelling:literal, $variant:ident),)*]) => {
        /// SQL standard reserved words in Chronicle's selected baseline.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Keyword {
            $($variant,)*
        }

        impl Keyword {
            /// Every reserved word, in source-list order.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];

            /// The standard spelling represented by this keyword.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $spelling,)*
                }
            }

            /// Look up a reserved word without regard to ASCII letter case.
            pub fn from_word(word: &str) -> Option<Self> {
                let index = Self::ALL
                    .binary_search_by(|keyword| {
                        keyword
                            .as_str()
                            .bytes()
                            .map(|byte| byte.to_ascii_uppercase())
                            .cmp(word.bytes().map(|byte| byte.to_ascii_uppercase()))
                    })
                    .ok()?;
                Self::ALL.get(index).copied()
            }
        }
    };
}

for_all_keywords!(keyword_enum);
