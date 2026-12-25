//! What Snowflake has and this dialect does not read yet, by the words it begins with (D93). Building
//! the dialect parses each example, so a construct leaves this list when the dialect learns to read
//! it.
//!
//! A comment names the page of docs.snowflake.com/en/sql-reference that documents a group. Like the
//! rest of the dialect, none of it was tried on an account.
//!
//! Known and not listed, so a syntax error: an interval's precision (`DAY(2)`), more than one pattern
//! after `LIKE ANY`, a second column in `ALTER TABLE .. ALTER`, `$$$$`, and `''` in a `FETCH`.

use crate::unsupported::{At, starts};
use chronicle_authoring::SyntaxKind as K;
use chronicle_authoring::spec::UnsupportedPlace as P;

#[rustfmt::skip]
pub(super) const LISTED: &[At] = &[
    // operators-query. What follows `MINUS` is part of its words, because it was once read as an alias.
    At { place: P::After(K::Query), constructs: &[
        starts("MINUS SELECT", "SELECT a FROM t MINUS SELECT a FROM u").named("`MINUS`"),
        starts("MINUS (", "SELECT a FROM t MINUS (SELECT a FROM u)").named("`MINUS`"),
    ] },
    At { place: P::After(K::Select), constructs: &[
        starts("UNION BY NAME", "SELECT a FROM t UNION BY NAME SELECT a FROM u"),
        starts("UNION ALL BY NAME", "SELECT a FROM t UNION ALL BY NAME SELECT a FROM u"),
        starts("UNION DISTINCT BY NAME", "SELECT a FROM t UNION DISTINCT BY NAME SELECT a FROM u"),
    ] },
    At { place: P::After(K::ParenthesizedQuery), constructs: &[
        starts("UNION BY NAME", "(SELECT a FROM t) UNION BY NAME (SELECT a FROM u)"),
        starts("UNION ALL BY NAME", "(SELECT a FROM t) UNION ALL BY NAME (SELECT a FROM u)"),
        starts("UNION DISTINCT BY NAME", "(SELECT a FROM t) UNION DISTINCT BY NAME (SELECT a FROM u)"),
    ] },
    // sql/merge.
    At { place: P::Inside(K::MergeWhen), constructs: &[
        starts("ALL BY NAME", "MERGE INTO t USING u ON t.a = u.a WHEN MATCHED THEN UPDATE ALL BY NAME"),
    ] },
    // data-types-datetime: a unit of an interval "or its plural form". `QUARTER` and `WEEK` are units
    // inside the string alone.
    At { place: P::After(K::IntervalExpr), constructs: &[
        starts("YEARS", "SELECT a + INTERVAL '3' YEARS FROM t"),
        starts("MONTHS", "SELECT a + INTERVAL '3' MONTHS FROM t"),
        starts("DAYS", "SELECT a + INTERVAL '3' DAYS FROM t"),
        starts("HOURS", "SELECT a + INTERVAL '3' HOURS FROM t"),
        starts("MINUTES", "SELECT a + INTERVAL '3' MINUTES FROM t"),
        starts("SECONDS", "SELECT a + INTERVAL '3' SECONDS FROM t"),
    ] },
    // functions/insert.
    At { place: P::Operand, constructs: &[
        starts("INSERT (", "SELECT INSERT('abc', 1, 2, 'Z')").named("the function `INSERT`"),
    ] },
];
