//! Every built-in dialect meets its conformance fixture.

use chronicle_dialect_testing::assert_fixture;

#[test]
fn ansi_meets_its_conformance_fixture() {
    assert_fixture(
        &chronicle_dialects::ansi::dialect(),
        include_str!("ansi.sql"),
    );
}

#[test]
fn postgres_meets_its_conformance_fixture() {
    assert_fixture(
        &chronicle_dialects::postgres::dialect(),
        include_str!("postgres.sql"),
    );
}

#[test]
fn snowflake_meets_its_conformance_fixture() {
    assert_fixture(
        &chronicle_dialects::snowflake::dialect(),
        include_str!("snowflake.sql"),
    );
}

#[test]
fn sqlite_meets_its_conformance_fixture() {
    assert_fixture(
        &chronicle_dialects::sqlite::dialect(),
        include_str!("sqlite.sql"),
    );
}
