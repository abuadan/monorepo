// The facade re-exports the lower crates, so their types are the same types.
fn same_catalog(c: chronicle_catalog::InMemoryCatalog) -> chronicle::catalog::InMemoryCatalog {
    c
}
fn same_model(m: chronicle_binder::Model) -> chronicle::binder::Model {
    m
}
fn same_dialect(d: chronicle_authoring::Dialect) -> chronicle::Dialect {
    d
}

#[test]
fn the_facade_reexports_every_layer() {
    let dialect = chronicle::dialects::Registry::builtin()
        .get("snowflake")
        .expect("built in");
    let parsed = chronicle::parse("SELECT a FROM t", &same_dialect(dialect));
    assert!(parsed.errors().is_empty());
    let _ = (same_catalog as fn(_) -> _, same_model as fn(_) -> _);
}
