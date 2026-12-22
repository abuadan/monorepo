//! The ANSI SQL baseline (ISO/IEC 9075) the built-in dialects extend.
//!
//! SCAFFOLD(M20-12): remove the `ansi_grammar` step when M20-12 moves ANSI's parts here.
//!
//! ANSI is built from the parts the parser still holds (its lexing, words, name
//! rules, type spellings and grammar tables) with authoring's `ansi_grammar` step. 12 moves those
//! parts here and registers ANSI's constructs one by one.

use chronicle_authoring::Dialect;
use std::sync::LazyLock;

/// SCAFFOLD(M20-12): remove when ANSI's `SELECT` is a hook here. The owner of `SELECT`'s slot set:
/// `.clause::<ansi::Select>(Qualify, After(CoreClause::Having))`.
pub use chronicle_authoring::AnsiSelect as Select;

/// The ANSI dialect.
pub fn dialect() -> Dialect {
    static ANSI: LazyLock<Dialect> = LazyLock::new(|| {
        #[allow(
            clippy::expect_used,
            reason = "invariant: ANSI's parts fit together; the parser's tests build them too"
        )]
        Dialect::builder("ansi", chronicle_authoring::ansi_lexical())
            .ansi_grammar()
            .build()
            .expect("ANSI's parts fit together")
    });
    ANSI.clone()
}
