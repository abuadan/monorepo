use chronicle_dialect_testing::assert_fixture;

#[test]
fn sqlite_meets_its_conformance_fixture() {
    assert_fixture(&chronicle_sqlite::dialect(), include_str!("sqlite.sql"));
}
