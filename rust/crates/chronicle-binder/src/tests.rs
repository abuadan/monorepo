use chronicle_ast::{
    Clause, ConstructName, DialectForm, DialectName, NotCheckedReason, QueryBody, StatementKind,
    TableSource, lower,
};
use chronicle_authoring::Dialect;
use chronicle_authoring::parse;
use chronicle_catalog::{
    Catalog, Completeness, InMemoryCatalog, Listing, Lookup, ObjectKey, RelationInfo,
    UnknownReason, schema_changes,
};
use chronicle_source::{FileId, SourceMap};

use crate::{BindError, BindErrorKind, KeyLookup, Model, Resolution, SameName, bind};

/// The id of the file a map numbers `index`, so that two indexes are two files.
pub(crate) fn file(index: usize) -> FileId {
    let mut map = SourceMap::new();
    for _ in 0..index {
        map.add("test.sql", "").unwrap();
    }
    map.add("test.sql", "").unwrap()
}

fn catalog_of(ddl: &str, dialect: &Dialect, completeness: Completeness) -> InMemoryCatalog {
    let statements = lower(&parse(ddl, dialect), dialect.name_rules(), file(0));
    let mut catalog = InMemoryCatalog::new(completeness);
    for change in schema_changes(&statements, dialect.name_rules()) {
        catalog.apply(&change);
    }
    catalog
}

fn bind_sql(ddl: &str, sql: &str, dialect: &Dialect) -> Model {
    let catalog = catalog_of(ddl, dialect, Completeness::Complete);
    bind_with(&catalog, sql, dialect)
}

fn bind_with(catalog: &dyn Catalog, sql: &str, dialect: &Dialect) -> Model {
    let statements = lower(&parse(sql, dialect), dialect.name_rules(), file(1));
    bind(
        &statements,
        catalog,
        dialect.name_rules(),
        dialect.words(),
        dialect.label(),
    )
}

fn postgres() -> Dialect {
    chronicle_dialects::postgres::dialect()
}

fn text_of<'a>(sql: &'a str, error: &BindError) -> &'a str {
    let range = error.span().range;
    &sql[usize::from(range.start())..usize::from(range.end())]
}

#[test]
fn an_unknown_table_is_an_error_at_the_reference() {
    let sql = "SELECT * FROM order_lines";
    let model = bind_sql("CREATE TABLE orders (id int)", sql, &postgres());
    let error = &model.errors()[0];
    assert_eq!(error.kind(), BindErrorKind::UnknownTable);
    assert_eq!(text_of(sql, error), "order_lines");
    assert_eq!(error.name(), "order_lines");
    assert_eq!(model.references()[0].resolution(), &Resolution::NotFound);
    let diagnostic = error.to_diagnostic();
    assert_eq!(diagnostic.code.as_str(), "chronicle::bind::unknown_table");
    assert_eq!(diagnostic.message, "no table named `order_lines`");
}

/// The first table `query` reads, if it is written as a name.
fn first_table(query: chronicle_ast::Query) -> Option<chronicle_ast::ObjectName> {
    let QueryBody::Select(select) = query.body else {
        return None;
    };
    match select.from.into_iter().next()?.table.source {
        TableSource::Name(name) => Some(name),
        TableSource::Subquery(_) | TableSource::NotChecked(_) => None,
    }
}

/// The written suggestion, read back with the same dialect, must name a table the catalog has:
/// following a suggestion must not lead to another unknown table.
fn assert_keys_back_to_a_stored_table(written: &str, catalog: &InMemoryCatalog, dialect: &Dialect) {
    let statements = lower(
        &parse(&format!("SELECT * FROM {written}"), dialect),
        dialect.name_rules(),
        file(2),
    );
    let name = statements
        .into_iter()
        .find_map(|statement| match statement {
            chronicle_ast::Statement::Query(query) => first_table(*query),
            _ => None,
        })
        .unwrap_or_else(|| panic!("`{written}` does not read back as a table name"));
    let key = ObjectKey::relation(&name, dialect.name_rules()).expect("a key");
    assert!(
        matches!(catalog.relation(&key), Lookup::Found(_)),
        "`{written}` keys to {key:?}, which the catalog does not have exactly"
    );
}

/// The suggestion of the first error, its replacement text, and the text its edit replaces.
fn suggestion_for(ddl: &str, sql: &str, dialect: &Dialect) -> Option<(String, String)> {
    let catalog = catalog_of(ddl, dialect, Completeness::Complete);
    let model = bind_with(&catalog, sql, dialect);
    let error = &model.errors()[0];
    let diagnostic = error.to_diagnostic();
    let Some(suggestion) = diagnostic.suggestions.first() else {
        assert_eq!(error.suggestion(), None);
        return None;
    };
    assert_eq!(suggestion.edits.len(), 1);
    assert_eq!(suggestion.edits[0].span, error.span().range);
    let best = error.suggestion().expect("a suggestion").to_owned();
    assert_keys_back_to_a_stored_table(&best, &catalog, dialect);
    assert_eq!(suggestion.message, format!("did you mean `{best}`?"));
    assert_eq!(suggestion.edits[0].replacement, best);
    Some((best, text_of(sql, error).to_owned()))
}

fn suggested(ddl: &str, sql: &str, dialect: &Dialect) -> Option<String> {
    suggestion_for(ddl, sql, dialect).map(|(best, _)| best)
}

#[test]
fn the_suggestion_names_only_tables_in_the_catalog() {
    let ddl = "CREATE TABLE orders (id int)";
    let model = bind_sql(ddl, "SELECT * FROM ordrs", &postgres());
    let error = &model.errors()[0];
    assert_eq!(error.suggestion(), Some("orders"));
    let diagnostic = error.to_diagnostic();
    let suggestion = &diagnostic.suggestions[0];
    assert_eq!(suggestion.message, "did you mean `orders`?");
    assert_eq!(suggestion.edits.len(), 1);
    assert_eq!(suggestion.edits[0].span, error.span().range);
    assert_eq!(suggestion.edits[0].replacement, "orders");
    assert_eq!(
        suggestion.apply("SELECT * FROM ordrs").as_deref(),
        Some("SELECT * FROM orders")
    );

    let model = bind_sql(ddl, "SELECT * FROM customers", &postgres());
    assert_eq!(model.errors()[0].suggestion(), None);
    assert!(model.errors()[0].to_diagnostic().suggestions.is_empty());
}

#[test]
fn a_close_name_in_the_same_schema_beats_other_schemas() {
    // `staging.ordrs` is an exact match for the name written, and `reporting.orders` is as close
    // as `analytics.orders`, but only the reference's own schema is looked at first.
    let ddl = "CREATE TABLE staging.ordrs (id int); CREATE TABLE reporting.orders (id int); \
               CREATE TABLE analytics.orders (id int)";
    assert_eq!(
        suggested(ddl, "SELECT * FROM analytics.ordrs", &postgres()).as_deref(),
        Some("analytics.orders")
    );
    // Written without a schema, the default schema `public` is the reference's own.
    let ddl = "CREATE TABLE analytics.orders (id int); CREATE TABLE orders_ (id int)";
    assert_eq!(
        suggested(ddl, "SELECT * FROM ordrs_", &postgres()).as_deref(),
        Some("orders_")
    );
}

#[test]
fn a_schema_typo_is_suggested_with_its_schema() {
    let sql = "SELECT * FROM analytcs.orders";
    let found = suggestion_for("CREATE TABLE analytics.orders (id int)", sql, &postgres());
    assert_eq!(
        found,
        Some(("analytics.orders".to_owned(), "analytcs.orders".to_owned()))
    );
}

#[test]
fn a_suggestion_in_another_schema_is_written_qualified() {
    let sql = "SELECT * FROM ordrs";
    let ddl = "CREATE TABLE analytics.orders (id int)";
    assert_eq!(
        suggested(ddl, sql, &postgres()).as_deref(),
        Some("analytics.orders")
    );
    let model = bind_sql(ddl, sql, &postgres());
    let diagnostic = model.errors()[0].to_diagnostic();
    assert_eq!(
        diagnostic.suggestions[0].apply(sql).as_deref(),
        Some("SELECT * FROM analytics.orders")
    );
}

#[test]
fn a_suggestion_needing_quotes_is_quoted() {
    let ddl = "CREATE TABLE \"Orders\" (id int)";
    assert_eq!(
        suggested(ddl, "SELECT * FROM Ordrs", &postgres()).as_deref(),
        Some("\"Orders\"")
    );
    // A closing quote inside a name is doubled.
    let ddl = "CREATE TABLE \"my\"\"orders\" (id int)";
    assert_eq!(
        suggested(ddl, "SELECT * FROM myorders", &postgres()).as_deref(),
        Some("\"my\"\"orders\"")
    );
}

#[test]
fn another_catalog_is_only_a_last_resort() {
    let dialect = chronicle_dialects::ansi::dialect();
    // Nothing else is near: a different catalog is suggested, fully qualified.
    assert_eq!(
        suggested(
            "CREATE TABLE db1.s.orders (id int)",
            "SELECT * FROM db2.s.ordrs",
            &dialect
        )
        .as_deref(),
        Some("db1.s.orders")
    );
    // A close name in the reference's own catalog wins, even in another schema.
    assert_eq!(
        suggested(
            "CREATE TABLE db1.s.orders (id int); CREATE TABLE db2.t.orders (id int)",
            "SELECT * FROM db2.s.ordrs",
            &dialect
        )
        .as_deref(),
        Some("db2.t.orders")
    );
}

#[test]
fn folding_resolves_upper_case_references_under_postgres() {
    let model = bind_sql(
        "CREATE TABLE orders (id int)",
        "SELECT * FROM ORDERS",
        &postgres(),
    );
    assert!(model.errors().is_empty());
    let Resolution::Definition(id) = model.references()[0].resolution() else {
        panic!("{:?}", model.references());
    };
    let postgres = postgres();
    let expected = ObjectKey::relation(
        &lower(
            &parse("SELECT * FROM public.orders", &postgres),
            postgres.name_rules(),
            file(0),
        )
        .into_iter()
        .find_map(|s| match s {
            chronicle_ast::Statement::Query(q) => first_table(*q),
            _ => None,
        })
        .expect("a table"),
        postgres.name_rules(),
    )
    .expect("key");
    assert_eq!(model.key(*id), Ok(&expected));
}

#[test]
fn ids_and_keys_convert_both_ways() {
    let model = bind_sql(
        "CREATE TABLE orders (id int)",
        "SELECT * FROM orders",
        &postgres(),
    );
    let (id, def) = model.definitions().next().expect("one definition");
    assert_eq!(model.key(id), Ok(def.key()));
    assert_eq!(model.lookup(def.key()), KeyLookup::Found(id));
    let other = bind_sql(
        "CREATE TABLE other (id int)",
        "SELECT * FROM other",
        &postgres(),
    );
    let (_, other_def) = other.definitions().next().expect("one");
    assert_eq!(model.lookup(other_def.key()), KeyLookup::NotFound);
}

#[test]
fn an_id_from_another_model_is_an_error() {
    let ddl = "CREATE TABLE orders (id int)";
    let sql = "SELECT * FROM orders";
    let first = bind_sql(ddl, sql, &postgres());
    let second = bind_sql(ddl, sql, &postgres());
    let (id, _) = first.definitions().next().expect("one definition");
    assert!(first.key(id).is_ok());
    let Err(error) = second.key(id) else {
        panic!("the id belongs to another model");
    };
    assert_eq!(error.id(), id);
    assert_eq!(error.to_string(), "relation id from another model");
}

/// A catalog that looks relations up on demand and does not list them.
struct UnlistedCatalog;

impl Catalog for UnlistedCatalog {
    fn relation(&self, _key: &ObjectKey) -> Lookup<'_> {
        Lookup::NotFound
    }

    fn candidates(&self, _near: &ObjectKey) -> Vec<&RelationInfo> {
        Vec::new()
    }

    fn relations(&self) -> Listing<'_> {
        Listing::NotListed
    }
}

/// Counts the relations it hands over.
struct CountingCatalog {
    inner: InMemoryCatalog,
    handed_over: std::cell::Cell<usize>,
}

impl CountingCatalog {
    fn count(&self, relations: usize) {
        self.handed_over.set(self.handed_over.get() + relations);
    }
}

impl Catalog for CountingCatalog {
    fn relation(&self, key: &ObjectKey) -> Lookup<'_> {
        self.inner.relation(key)
    }

    fn candidates(&self, near: &ObjectKey) -> Vec<&RelationInfo> {
        let candidates = self.inner.candidates(near);
        self.count(candidates.len());
        candidates
    }

    fn relations(&self) -> Listing<'_> {
        let listing = self.inner.relations();
        if let Listing::All(relations) = &listing {
            self.count(relations.len());
        }
        listing
    }
}

#[test]
fn twice_the_misspelled_names_read_twice_the_catalog() {
    let work = |count: usize| {
        let ddl: String = (0..count)
            .map(|i| format!("CREATE TABLE tab{i} (a int);"))
            .collect();
        let sql: String = (0..count)
            .map(|i| format!("SELECT 1 FROM tbb{i};"))
            .collect();
        let catalog = CountingCatalog {
            inner: catalog_of(&ddl, &postgres(), Completeness::Complete),
            handed_over: std::cell::Cell::new(0),
        };
        let model = bind_with(&catalog, &sql, &postgres());
        assert_eq!(model.errors().len(), count);
        for (i, error) in model.errors().iter().enumerate() {
            assert_eq!(error.suggestion(), Some(format!("tab{i}").as_str()));
        }
        catalog.handed_over.get()
    };
    let (once, twice) = (work(50), work(100));
    assert!(
        twice <= 2 * once,
        "{once} relations read for 50 names, {twice} for 100"
    );
}

#[test]
fn a_catalog_that_does_not_list_still_binds() {
    let sql = "SELECT * FROM order_lines";
    let model = bind_with(&UnlistedCatalog, sql, &postgres());
    assert_eq!(model.errors()[0].kind(), BindErrorKind::UnknownTable);
    assert_eq!(text_of(sql, &model.errors()[0]), "order_lines");
}

#[test]
fn a_table_created_twice_resolves_ambiguously_without_an_error() {
    let model = bind_sql(
        "CREATE TABLE t (a int); CREATE TABLE t (b int)",
        "SELECT * FROM t",
        &postgres(),
    );
    assert!(model.errors().is_empty());
    let Resolution::Ambiguous(ids) = model.references()[0].resolution() else {
        panic!("{:?}", model.references());
    };
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    assert_eq!(model.key(ids[0]), model.key(ids[1]));
    let Ok(key) = model.key(ids[0]) else {
        panic!("the id belongs to this model");
    };
    assert_eq!(model.lookup(key), KeyLookup::Ambiguous(ids.clone()));
}

#[test]
fn the_same_definition_referenced_twice_has_one_id() {
    let model = bind_sql(
        "CREATE TABLE t (a int)",
        "SELECT * FROM t JOIN T ON 1 = 1",
        &postgres(),
    );
    let ids: Vec<_> = model
        .references()
        .iter()
        .map(|r| r.resolution().clone())
        .collect();
    assert_eq!(ids.len(), 2);
    assert_eq!(ids[0], ids[1]);
    assert_eq!(model.definitions().count(), 1);
}

#[test]
fn an_exact_name_in_another_schema_is_suggested_qualified() {
    let sql = "SELECT * FROM orders";
    let found = suggestion_for("CREATE TABLE analytics.orders (id int)", sql, &postgres());
    assert_eq!(
        found,
        Some(("analytics.orders".to_owned(), "orders".to_owned()))
    );
}

#[test]
fn a_name_differing_only_in_quoting_is_suggested_quoted() {
    let found = suggestion_for(
        "CREATE TABLE \"Orders\" (id int)",
        "SELECT * FROM orders",
        &postgres(),
    );
    assert_eq!(found, Some(("\"Orders\"".to_owned(), "orders".to_owned())));
}

#[test]
fn a_quoted_table_is_not_found_by_its_unquoted_name_under_postgres() {
    let ddl = "CREATE TABLE \"Orders\" (id int)";
    let model = bind_sql(ddl, "SELECT * FROM orders", &postgres());
    assert_eq!(model.errors()[0].kind(), BindErrorKind::UnknownTable);
    assert_eq!(model.references()[0].resolution(), &Resolution::NotFound);
}

#[test]
fn suggestions_use_the_definition_spelling() {
    // The baseline folds to upper case, so the key is `ORDERS`; the definition wrote `orders`.
    let dialect = chronicle_dialects::ansi::dialect();
    assert_eq!(
        suggested(
            "create table orders (id int)",
            "SELECT * FROM ordrs",
            &dialect
        )
        .as_deref(),
        Some("orders")
    );
    assert_eq!(
        suggested(
            "create table Sales.Orders (id int)",
            "SELECT * FROM sales.ordrs",
            &dialect
        )
        .as_deref(),
        Some("Sales.Orders")
    );
}

#[test]
fn a_reserved_word_suggestion_is_quoted() {
    assert_eq!(
        suggested(
            "CREATE TABLE \"order\" (id int)",
            "SELECT * FROM ordr",
            &postgres()
        )
        .as_deref(),
        Some("\"order\"")
    );
}

#[test]
fn every_suggestion_keys_back_to_its_table() {
    // `suggestion_for` checks the round trip of every suggestion; run it over varied scenarios.
    let postgres = postgres();
    let snowflake = chronicle_dialects::snowflake::dialect();
    let sqlite = chronicle_dialects::sqlite::dialect();
    let ansi = chronicle_dialects::ansi::dialect();
    let cases: [(&Dialect, &str, &str); 9] = [
        (
            &postgres,
            "CREATE TABLE analytics.orders (id int)",
            "SELECT * FROM ordrs",
        ),
        (
            &postgres,
            "CREATE TABLE \"Orders\" (id int)",
            "SELECT * FROM ordrs",
        ),
        (
            &postgres,
            "CREATE TABLE db.analytics.orders (id int)",
            "SELECT * FROM ordrs",
        ),
        (
            &postgres,
            "CREATE TABLE \"my orders\" (id int)",
            "SELECT * FROM myorders",
        ),
        (
            &snowflake,
            "CREATE TABLE marts.orders (id int)",
            "SELECT * FROM orders",
        ),
        (
            &snowflake,
            "CREATE TABLE orders (id int)",
            "SELECT * FROM marts.orders",
        ),
        (
            &sqlite,
            "CREATE TABLE main.orders (id int)",
            "SELECT * FROM ordrs",
        ),
        (
            &ansi,
            "CREATE TABLE a.b.orders (id int)",
            "SELECT * FROM b.ordrs",
        ),
        (
            &ansi,
            "CREATE TABLE \"orders\" (id int)",
            "SELECT * FROM ordrs",
        ),
    ];
    for (dialect, ddl, sql) in cases {
        assert!(
            suggestion_for(ddl, sql, dialect).is_some(),
            "{ddl} / {sql} gave no suggestion"
        );
    }
}

#[test]
fn a_table_no_written_form_reaches_gets_no_suggestion() {
    // A catalog entry whose schema the session decides: under postgres no spelling keys to it.
    let postgres = postgres();
    let mut catalog = InMemoryCatalog::new(Completeness::Complete);
    let session = chronicle_dialects::ansi::dialect();
    let statements = lower(
        &parse("CREATE TABLE orders (id int)", &session),
        session.name_rules(),
        file(0),
    );
    for change in schema_changes(&statements, session.name_rules()) {
        catalog.apply(&change);
    }
    let model = bind_with(&catalog, "SELECT * FROM s.ordrs", &postgres);
    assert_eq!(model.errors()[0].kind(), BindErrorKind::UnknownTable);
    assert_eq!(model.errors()[0].suggestion(), None);
}

#[test]
fn an_unknown_unqualified_name_says_which_default_schema_it_used() {
    let postgres = postgres();
    let model = bind_sql("CREATE TABLE t (a int)", "SELECT * FROM orders", &postgres);
    assert_eq!(
        model.errors()[0].default_schema_note().as_deref(),
        Some(
            "`orders` was read as `public.orders`; postgres uses schema `public` when a name has none"
        )
    );
    let diagnostic = model.errors()[0].to_diagnostic();
    assert_eq!(diagnostic.notes.len(), 1);
    let snowflake = chronicle_dialects::snowflake::dialect();
    let model = bind_sql("CREATE TABLE t (a int)", "SELECT * FROM orders", &snowflake);
    assert_eq!(
        model.errors()[0].default_schema_note().as_deref(),
        Some(
            "`orders` was read as `PUBLIC.ORDERS`; snowflake uses schema `PUBLIC` when a name has none"
        )
    );
    // A name that wrote its schema, or a dialect with no default schema, has nothing to explain.
    let model = bind_sql(
        "CREATE TABLE t (a int)",
        "SELECT * FROM s.orders",
        &postgres,
    );
    assert_eq!(model.errors()[0].default_schema_note(), None);
    let model = bind_sql(
        "CREATE TABLE t (a int)",
        "SELECT * FROM orders",
        &chronicle_dialects::ansi::dialect(),
    );
    assert_eq!(model.errors()[0].default_schema_note(), None);
}

#[test]
fn snowflake_reads_an_unqualified_name_as_public_in_both_directions() {
    let snowflake = chronicle_dialects::snowflake::dialect();
    // Created in another schema, read without one: not found in PUBLIC, and the note says so.
    let model = bind_sql(
        "CREATE TABLE marts.orders (id int)",
        "SELECT * FROM orders",
        &snowflake,
    );
    let error = &model.errors()[0];
    assert_eq!(error.kind(), BindErrorKind::UnknownTable);
    assert!(error.default_schema_note().is_some());
    assert_eq!(error.suggestion(), Some("marts.orders"));
    // Created in PUBLIC, read from another schema: suggested with the PUBLIC schema written.
    let model = bind_sql(
        "CREATE TABLE orders (id int)",
        "SELECT * FROM marts.orders",
        &snowflake,
    );
    let error = &model.errors()[0];
    assert_eq!(error.kind(), BindErrorKind::UnknownTable);
    assert_eq!(error.default_schema_note(), None);
    assert_eq!(error.suggestion(), Some("PUBLIC.orders"));
}

#[test]
fn quoted_names_must_match_exactly_under_postgres() {
    let ddl = "CREATE TABLE orders (id int)";
    let model = bind_sql(ddl, "SELECT * FROM \"ORDERS\"", &postgres());
    assert_eq!(model.errors()[0].kind(), BindErrorKind::UnknownTable);
    assert_eq!(model.errors()[0].name(), "\"ORDERS\"");
    let model = bind_sql(ddl, "SELECT * FROM \"orders\"", &postgres());
    assert!(model.errors().is_empty());
    assert!(matches!(
        model.references()[0].resolution(),
        Resolution::Definition(_)
    ));
}

#[test]
fn a_fully_qualified_bigquery_style_name_resolves() {
    let dialect = chronicle_dialects::ansi::dialect();
    let model = bind_sql(
        "CREATE TABLE analytics.events.page_views (id int)",
        "SELECT * FROM analytics.events.page_views",
        &dialect,
    );
    assert!(model.errors().is_empty());
    assert!(matches!(
        model.references()[0].resolution(),
        Resolution::Definition(_)
    ));
}

#[test]
fn a_name_qualified_differently_from_its_definition_is_unknown_not_an_error() {
    let dialect = chronicle_dialects::ansi::dialect();
    let model = bind_sql(
        "CREATE TABLE events.page_views (id int)",
        "SELECT * FROM analytics.events.page_views",
        &dialect,
    );
    assert!(model.errors().is_empty());
    assert_eq!(
        model.references()[0].resolution(),
        &Resolution::Unknown(UnknownReason::SessionCatalog)
    );
}

#[test]
fn too_many_name_parts_is_an_error_at_the_name() {
    let sql = "SELECT * FROM  /*c*/ a.b.c.d  /*d*/";
    let model = bind_sql("", sql, &postgres());
    let error = &model.errors()[0];
    assert_eq!(error.kind(), BindErrorKind::TooManyNameParts);
    assert_eq!(text_of(sql, error), "a.b.c.d");
    assert_eq!(model.references()[0].resolution(), &Resolution::Invalid);
    let diagnostic = error.to_diagnostic();
    assert_eq!(
        diagnostic.code.as_str(),
        "chronicle::bind::too_many_name_parts"
    );
    assert_eq!(
        diagnostic.message,
        "`a.b.c.d` has 4 parts; postgres allows at most 3"
    );
}

#[test]
fn an_unknown_answer_from_the_catalog_is_not_an_error() {
    let dialect = postgres();
    let catalog = catalog_of("", &dialect, Completeness::Incomplete);
    let model = bind_with(&catalog, "SELECT * FROM t", &dialect);
    assert!(model.errors().is_empty());
    assert_eq!(
        model.references()[0].resolution(),
        &Resolution::Unknown(UnknownReason::IncompleteMetadata)
    );
}

#[test]
fn statements_other_than_queries_make_no_references() {
    let model = bind_sql("", "CREATE TABLE t (a int); SELECT FROM;", &postgres());
    assert!(model.references().is_empty());
    assert!(model.errors().is_empty());
}

#[test]
fn bind_error_is_plain_data() {
    fn plain<T: std::fmt::Debug + Clone + PartialEq + Eq + Send + Sync + 'static>() {}
    fn error<T: std::error::Error + std::fmt::Display>() {}
    plain::<BindError>();
    plain::<BindErrorKind>();
    error::<BindError>();
}

#[test]
fn an_unknown_table_inside_ctas_is_an_error() {
    let sql = "CREATE TABLE revenue AS SELECT * FROM order_lines";
    let model = bind_sql("CREATE TABLE orders (id int)", sql, &postgres());
    let error = &model.errors()[0];
    assert_eq!(error.kind(), BindErrorKind::UnknownTable);
    assert_eq!(text_of(sql, error), "order_lines");
    assert_eq!(model.references()[0].resolution(), &Resolution::NotFound);
}

#[test]
fn a_ctas_reading_its_own_name_resolves_to_itself() {
    // The catalog holds `t` from this very statement. M22-07 binds the query against the catalog
    // as it stood before the statement, which makes this an unknown table.
    let sql = "CREATE TABLE t AS SELECT * FROM t";
    let model = bind_sql(sql, sql, &postgres());
    assert!(model.errors().is_empty());
    assert!(matches!(
        model.references()[0].resolution(),
        Resolution::Definition(_)
    ));
}

#[test]
fn a_from_item_with_no_name_is_not_checked_and_the_other_tables_still_bind() {
    // A Snowflake stage (`@stage`) is a table source with neither a path nor a subquery.
    let snowflake = chronicle_dialects::snowflake::dialect();
    let model = bind_sql(
        "CREATE TABLE a (id int)",
        "SELECT * FROM @stage, a, b",
        &snowflake,
    );
    assert_eq!(model.references().len(), 2);
    assert!(matches!(
        model.references()[0].resolution(),
        Resolution::Definition(_)
    ));
    assert_eq!(model.errors().len(), 1);
    assert_eq!(model.errors()[0].name(), "b");
    assert_eq!(model.not_checked().len(), 2);
    assert_eq!(
        model.not_checked()[1].reason,
        NotCheckedReason::DialectSyntax {
            dialect: DialectName::new("snowflake"),
            construct: ConstructName::new("stage_reference"),
            form: DialectForm::TableSource,
        }
    );
}

/// The reason and the text of every part of `sql` reported as not checked.
fn not_checked_parts<'a>(sql: &'a str, model: &crate::Model) -> Vec<(NotCheckedReason, &'a str)> {
    model
        .not_checked()
        .iter()
        .map(|part| {
            let range = part.span.range;
            (
                part.reason.clone(),
                &sql[usize::from(range.start())..usize::from(range.end())],
            )
        })
        .collect()
}

#[test]
fn the_select_list_and_the_where_clause_are_reported_as_not_checked() {
    let sql = "CREATE TABLE t (a int); SELECT nonexistent FROM t WHERE zzz = 1";
    let model = bind_sql("CREATE TABLE t (a int)", sql, &postgres());
    assert_eq!(
        not_checked_parts(sql, &model),
        [
            (NotCheckedReason::Clause(Clause::SelectList), "nonexistent"),
            (NotCheckedReason::Clause(Clause::Where), "WHERE zzz = 1"),
        ]
    );
}

#[test]
fn every_clause_is_reported_at_its_exact_span() {
    use Clause::{
        GroupBy, Having, Join, Limit, OrderBy, Quantifier, SelectList, TableAlias, Where, Window,
    };
    let sql = "SELECT DISTINCT a, b FROM t AS x LEFT JOIN u AS y ON x.a = y.a WHERE a = 1 \
               GROUP BY a HAVING b > 1 WINDOW w AS (ORDER BY a) ORDER BY a LIMIT 1 OFFSET 2";
    let model = bind_sql(
        "CREATE TABLE t (a int); CREATE TABLE u (a int)",
        sql,
        &postgres(),
    );
    assert_eq!(
        not_checked_parts(sql, &model),
        [
            (Quantifier, "DISTINCT"),
            (SelectList, "a, b"),
            (TableAlias, "AS x"),
            (Join, "LEFT JOIN u AS y ON x.a = y.a"),
            (Where, "WHERE a = 1"),
            (GroupBy, "GROUP BY a"),
            (Having, "HAVING b > 1"),
            (Window, "WINDOW w AS (ORDER BY a)"),
            (OrderBy, "ORDER BY a"),
            (Limit, "LIMIT 1 OFFSET 2"),
        ]
        .map(|(clause, text)| (NotCheckedReason::Clause(clause), text))
    );
    assert_eq!(model.references().len(), 2);
    assert!(model.errors().is_empty());
}

#[test]
fn clauses_after_a_bracketed_select_are_reported() {
    let sql = "(SELECT 1) ORDER BY 1 LIMIT 2";
    let model = bind_sql("", sql, &postgres());
    assert_eq!(
        not_checked_parts(sql, &model),
        [
            (Clause::SelectList, "1"),
            (Clause::OrderBy, "ORDER BY 1"),
            (Clause::Limit, "LIMIT 2"),
        ]
        .map(|(clause, text)| (NotCheckedReason::Clause(clause), text))
    );
}

#[test]
fn an_offset_and_a_fetch_are_reported() {
    for (sql, clause) in [
        (
            "SELECT 1 OFFSET 1 ROW FETCH FIRST (SELECT 2) ROWS ONLY",
            "OFFSET 1 ROW FETCH FIRST (SELECT 2) ROWS ONLY",
        ),
        ("(SELECT 1) FETCH FIRST ROW ONLY", "FETCH FIRST ROW ONLY"),
    ] {
        let model = bind_sql("", sql, &postgres());
        let parts = not_checked_parts(sql, &model);
        let reported = (NotCheckedReason::Clause(Clause::Fetch), clause);
        assert!(parts.contains(&reported), "{sql}: {parts:?}");
    }
    assert_eq!(
        queries_not_checked("SELECT 1 FETCH FIRST (SELECT 2) ROWS ONLY"),
        [(NotCheckedReason::SubqueryInExpression, "(SELECT 2)")]
    );
}

/// The subqueries and set operations a query reports, without its clauses.
fn queries_not_checked(sql: &str) -> Vec<(NotCheckedReason, &str)> {
    let mut parts = not_checked_parts(sql, &bind_sql("", sql, &postgres()));
    parts.retain(|(reason, _)| !matches!(reason, NotCheckedReason::Clause(_)));
    parts
}

#[test]
fn the_outermost_subqueries_of_every_clause_are_reported() {
    let sql = "SELECT (SELECT 1), a FROM t JOIN u ON u.x IN (SELECT 2) \
               WHERE EXISTS (SELECT 3 WHERE x IN (SELECT 4)) GROUP BY (SELECT 5) \
               HAVING a > (SELECT 6) ORDER BY (SELECT 7) LIMIT (SELECT 8)";
    let expected = [
        "(SELECT 1)",
        "(SELECT 2)",
        "(SELECT 3 WHERE x IN (SELECT 4))",
        "(SELECT 5)",
        "(SELECT 6)",
        "(SELECT 7)",
        "(SELECT 8)",
    ]
    .map(|text| (NotCheckedReason::SubqueryInExpression, text));
    assert_eq!(queries_not_checked(sql), expected);
    // A subquery in `FROM` has a reason of its own, and is not reported twice.
    let sql = "SELECT a, b + 1 FROM t JOIN u ON t.x = u.x, (SELECT 1) s WHERE a > 1";
    assert_eq!(
        queries_not_checked(sql),
        [(NotCheckedReason::SubqueryInFrom, "(SELECT 1)")]
    );
}

#[test]
fn a_bracketed_query_that_is_not_checked_is_reported_with_its_brackets() {
    for (sql, whole, reason) in [
        (
            "((SELECT 1 UNION SELECT 2))",
            "((SELECT 1 UNION SELECT 2))",
            NotCheckedReason::SetOperation,
        ),
        (
            "CREATE TABLE r AS (SELECT a FROM t UNION SELECT a FROM u)",
            "(SELECT a FROM t UNION SELECT a FROM u)",
            NotCheckedReason::SetOperation,
        ),
        (
            "(WITH c AS (SELECT 1) SELECT * FROM c)",
            "(WITH c AS (SELECT 1) SELECT * FROM c)",
            NotCheckedReason::WithClause,
        ),
    ] {
        assert_eq!(queries_not_checked(sql), [(reason, whole)], "{sql}");
    }
}

#[test]
fn not_checked_parts_are_reported_in_source_order() {
    let sql = "WITH c AS (SELECT 1) SELECT * FROM c; \
               SELECT * FROM (SELECT 1) s, t; \
               CREATE TABLE r AS SELECT 1 UNION SELECT 2; \
               INSERT INTO t VALUES (1)";
    let model = bind_sql("CREATE TABLE t (id int)", sql, &postgres());
    assert_eq!(
        not_checked_parts(sql, &model),
        [
            (
                NotCheckedReason::WithClause,
                "WITH c AS (SELECT 1) SELECT * FROM c"
            ),
            (NotCheckedReason::Clause(Clause::SelectList), "*"),
            (NotCheckedReason::SubqueryInFrom, "(SELECT 1)"),
            (NotCheckedReason::Clause(Clause::TableAlias), "s"),
            (NotCheckedReason::SetOperation, "SELECT 1 UNION SELECT 2"),
            (
                NotCheckedReason::StatementKind(StatementKind::Insert),
                "INSERT INTO t VALUES (1)"
            ),
        ]
    );
    assert!(model.errors().is_empty());
}

#[test]
fn a_foreign_key_to_a_missing_table_is_an_unknown_table() {
    let sql = "CREATE TABLE orders (id int, customer_id int REFERENCES customers(id), \
               FOREIGN KEY (id) REFERENCES public.items (id))";
    let model = bind_with(
        &InMemoryCatalog::new(Completeness::Complete),
        sql,
        &postgres(),
    );
    let errors: Vec<(BindErrorKind, &str)> = model
        .errors()
        .iter()
        .map(|e| (e.kind(), text_of(sql, e)))
        .collect();
    assert_eq!(
        errors,
        [
            (BindErrorKind::UnknownTable, "customers"),
            (BindErrorKind::UnknownTable, "public.items"),
        ]
    );
    assert_eq!(model.references()[0].resolution(), &Resolution::NotFound);
}

#[test]
fn a_foreign_key_to_its_own_table_resolves() {
    // The catalog holds `tree` from this very statement; a self-reference is not unknown.
    let sql = "CREATE TABLE tree (id int, parent int REFERENCES tree(id))";
    let model = bind_sql(sql, sql, &postgres());
    assert!(model.errors().is_empty(), "{:?}", model.errors());
    assert!(matches!(
        model.references()[0].resolution(),
        Resolution::Definition(_)
    ));
}

#[test]
fn column_list_expressions_are_reported_in_source_order() {
    let sql = "CREATE TABLE t (a int DEFAULT 1, b int CHECK (b > 0), CHECK (a < 9)); \
               SELECT * FROM t WHERE a IN (SELECT 1)";
    let model = bind_sql(sql, sql, &postgres());
    let starts: Vec<u32> = model
        .not_checked()
        .iter()
        .map(|part| u32::from(part.span.range.start()))
        .collect();
    // The three column expressions, the select list, the `WHERE` clause and its subquery.
    assert_eq!(model.not_checked().len(), 6, "{:?}", model.not_checked());
    assert!(starts.windows(2).all(|w| w[0] < w[1]), "{starts:?}");
}

#[test]
fn an_error_shows_the_name_as_written() {
    let sqlite = chronicle_dialects::sqlite::dialect();
    let model = bind_sql(
        "CREATE TABLE [my tab] (x int)",
        "SELECT * FROM [my tabl]",
        &sqlite,
    );
    assert_eq!(model.errors()[0].name(), "[my tabl]");
    assert_eq!(model.errors()[0].to_string(), "no table named `[my tabl]`");
    let model = bind_sql(
        "CREATE TABLE t (x int)",
        "SELECT * FROM \"a\"\"b\"",
        &sqlite,
    );
    assert_eq!(model.errors()[0].to_string(), "no table named `\"a\"\"b\"`");
}

#[test]
fn the_default_schema_note_writes_the_name_with_the_dialects_quoting() {
    let sqlite = chronicle_dialects::sqlite::dialect();
    let model = bind_sql(
        "CREATE TABLE t (x int)",
        "SELECT * FROM \"a\"\"b\"",
        &sqlite,
    );
    assert_eq!(
        model.errors()[0].default_schema_note().as_deref(),
        Some(
            "`\"a\"\"b\"` was read as `MAIN.\"a\"\"b\"`; sqlite uses schema `MAIN` when a name has none"
        )
    );
}

#[test]
fn a_path_quote_dialect_shows_the_name_as_written_and_suggests_the_stored_table() {
    use chronicle_authoring::{Fold, IdentifierQuote};
    let bigquery = Dialect::builder(
        "bq",
        chronicle_authoring::LexicalConfig {
            identifier_quotes: vec![IdentifierQuote::Backtick],
            ..chronicle_dialects::ansi::dialect().lexical().clone()
        },
    )
    .extends(&chronicle_dialects::ansi::dialect())
    .quoted_path(IdentifierQuote::Backtick)
    .fold(Fold::None)
    .build()
    .unwrap();
    let ddl = "CREATE TABLE `my-project.analytics.orders` (x int)";
    let model = bind_sql(ddl, "SELECT * FROM `my-project`.analytics.ordrs", &bigquery);
    let error = &model.errors()[0];
    assert_eq!(error.name(), "`my-project`.analytics.ordrs");
    assert_eq!(
        error.to_string(),
        "no table named ``my-project`.analytics.ordrs`"
    );
    assert_eq!(error.suggestion(), Some("`my-project`.analytics.orders"));
}

fn same_name_of(ddl: &str, sql: &str) -> SameName {
    let model = bind_sql(ddl, sql, &postgres());
    let error = &model.errors()[0];
    error.same_name().expect("an unknown table").clone()
}

#[test]
fn other_tables_with_the_same_name_are_listed_and_the_suggestion_is_unchanged() {
    let ddl = "CREATE TABLE staging.order_ (id int); CREATE TABLE marts.orders (id int); \
               CREATE TABLE raw.orders (id int)";
    let sql = "SELECT * FROM staging.orders";
    assert_eq!(
        suggested(ddl, sql, &postgres()).as_deref(),
        Some("staging.order_")
    );
    assert_eq!(
        same_name_of(ddl, sql),
        SameName::Listed(vec!["marts.orders".to_owned(), "raw.orders".to_owned()])
    );
}

#[test]
fn a_table_defined_twice_is_listed_once() {
    let ddl = "CREATE TABLE marts.orders (id int); CREATE TABLE marts.orders (id int)";
    assert_eq!(
        same_name_of(ddl, "SELECT * FROM staging.orders"),
        SameName::Listed(vec!["marts.orders".to_owned()])
    );
}

#[test]
fn no_other_table_with_the_name_is_an_empty_list() {
    assert_eq!(
        same_name_of(
            "CREATE TABLE marts.customers (id int)",
            "SELECT * FROM orders"
        ),
        SameName::Listed(Vec::new())
    );
}

#[test]
fn the_same_name_notes_read_as_the_brief_says() {
    let sql = "SELECT * FROM staging.orders";
    let notes = |ddl: &str| {
        bind_sql(ddl, sql, &postgres()).errors()[0]
            .to_diagnostic()
            .notes
    };
    assert_eq!(
        notes("CREATE TABLE marts.orders (id int)"),
        ["a table named `orders` exists as `marts.orders`."]
    );
    assert_eq!(
        notes("CREATE TABLE marts.orders (id int); CREATE TABLE raw.orders (id int)"),
        [
            "a table named `orders` is defined in 2 places: `marts.orders`, `raw.orders`. Tables \
          that share a name across schemas are easy to confuse; give them distinct names or \
          always write them fully qualified."
        ]
    );
    assert!(notes("CREATE TABLE marts.customers (id int)").is_empty());
}

#[test]
fn a_catalog_that_does_not_list_says_so() {
    let model = bind_with(&UnlistedCatalog, "SELECT * FROM orders", &postgres());
    let error = &model.errors()[0];
    assert_eq!(error.same_name(), Some(&SameName::NotListed));
    assert_eq!(
        error.to_diagnostic().notes.last().map(String::as_str),
        Some(
            "the catalog does not list its tables, so other tables named `orders` were not \
             looked for."
        )
    );
}

#[test]
fn a_name_with_too_many_parts_says_nothing_about_tables_of_the_same_name() {
    let model = bind_sql("", "SELECT * FROM a.b.c.d.e", &postgres());
    assert_eq!(model.errors()[0].same_name(), None);
}

/// A name that cannot be keyed adds nothing to the catalog, so it must not pass in silence.
#[test]
fn a_created_table_with_too_many_name_parts_is_an_error_at_the_name() {
    // SQLite's own grammar refuses such a name, so the dialect is one that states no depth.
    let ansi = chronicle_dialects::ansi::dialect();
    let two = Dialect::builder("two", ansi.lexical().clone())
        .extends(&ansi)
        .name_parts(2)
        .build()
        .unwrap();
    for (sql, dialect, name) in [
        (
            "CREATE TABLE /* c */ a.b.c.d.e (id int)",
            postgres(),
            "a.b.c.d.e",
        ),
        ("CREATE TABLE a.b.c.d AS SELECT 1", postgres(), "a.b.c.d"),
        ("CREATE TABLE a.b.c (id int)", two, "a.b.c"),
    ] {
        let model = bind_sql("", sql, &dialect);
        let [error] = model.errors() else {
            panic!("{sql}: {:?}", model.errors());
        };
        assert_eq!(error.kind(), BindErrorKind::TooManyNameParts, "{sql}");
        assert_eq!(text_of(sql, error), name);
        assert_eq!(model.references(), [], "a definition is not a reference");
    }
    let sql = "CREATE TABLE a.b.c (id int)";
    assert_eq!(bind_sql("", sql, &postgres()).errors(), []);
}

/// No quote is made up: a name that needs one is noted, not suggested (D77).
#[test]
fn a_dialect_without_identifier_quotes_is_offered_no_quoted_name() {
    let ansi = chronicle_dialects::ansi::dialect();
    let unquoted = Dialect::builder(
        "unquoted",
        chronicle_authoring::LexicalConfig {
            identifier_quotes: Vec::new(),
            ..ansi.lexical().clone()
        },
    )
    .extends(&ansi)
    .build()
    .unwrap();
    let catalog = catalog_of(
        "CREATE TABLE \"MY ORDERS\" (id int)",
        &ansi,
        Completeness::Complete,
    );
    let model = bind_with(&catalog, "SELECT * FROM my_orders", &unquoted);
    let error = &model.errors()[0];
    assert_eq!(error.suggestion(), None);
    assert_eq!(
        error.to_diagnostic().notes,
        ["a similar table `MY ORDERS` exists, but its name cannot be written in this dialect."]
    );
}

/// A dialect whose only identifier quote reads its text as a dotted path, and a catalog holding a
/// table whose name part contains a dot, which no spelling in that dialect reads back as.
fn dotted_catalog() -> (Dialect, InMemoryCatalog) {
    use chronicle_ast::{Ident, Loc, ObjectName, Quote};
    use chronicle_authoring::{Fold, IdentifierQuote};
    use chronicle_catalog::{Name, Qualifier, SchemaChange};
    use chronicle_source::Span;
    let dialect = Dialect::builder(
        "paths",
        chronicle_authoring::LexicalConfig {
            identifier_quotes: vec![IdentifierQuote::Backtick],
            ..chronicle_dialects::ansi::dialect().lexical().clone()
        },
    )
    .extends(&chronicle_dialects::ansi::dialect())
    .quoted_path(IdentifierQuote::Backtick)
    .fold(Fold::None)
    .build()
    .unwrap();
    let span = Span {
        file: file(0),
        range: <_>::default(),
    };
    let mut catalog = InMemoryCatalog::new(Completeness::Complete);
    catalog.apply(&SchemaChange::Create {
        relation: ObjectKey::Relation {
            catalog: Qualifier::SessionDefault,
            schema: Qualifier::SessionDefault,
            name: Name::new("my.orders"),
        },
        written: ObjectName {
            qualifiers: Vec::new(),
            name: Ident {
                value: "my.orders".to_owned(),
                quote: Quote::Delimited(IdentifierQuote::Backtick),
                loc: Loc(span),
            },
            written: "`my.orders`".to_owned(),
            loc: Loc(span),
        },
        at: span,
    });
    (dialect, catalog)
}

#[test]
fn a_similar_table_that_cannot_be_written_is_a_note_not_a_suggestion() {
    let (dialect, catalog) = dotted_catalog();
    let model = bind_with(&catalog, "SELECT * FROM my_orders", &dialect);
    let error = &model.errors()[0];
    assert_eq!(error.suggestion(), None);
    assert_eq!(error.same_name(), Some(&SameName::Listed(Vec::new())));
    let diagnostic = error.to_diagnostic();
    assert!(diagnostic.suggestions.is_empty());
    assert_eq!(
        diagnostic.notes,
        ["a similar table `my.orders` exists, but its name cannot be written in this dialect."]
    );
}

#[test]
fn a_same_named_table_is_listed_when_the_reference_has_more_levels() {
    let ddl = "CREATE TABLE raw.orders (id int)";
    assert_eq!(
        same_name_of(ddl, "SELECT * FROM db.marts.orders"),
        SameName::Listed(vec!["raw.orders".to_owned()])
    );
}

#[test]
fn a_dotted_schema_part_that_cannot_be_written_is_a_note_once() {
    use chronicle_ast::{Ident, Loc, ObjectName, Quote};
    use chronicle_authoring::{Fold, IdentifierQuote};
    use chronicle_catalog::{Name, Qualifier, SchemaChange};
    use chronicle_source::Span;
    let dialect = Dialect::builder(
        "paths",
        chronicle_authoring::LexicalConfig {
            identifier_quotes: vec![IdentifierQuote::Backtick],
            ..chronicle_dialects::ansi::dialect().lexical().clone()
        },
    )
    .extends(&chronicle_dialects::ansi::dialect())
    .quoted_path(IdentifierQuote::Backtick)
    .fold(Fold::None)
    .build()
    .unwrap();
    let span = Span {
        file: file(0),
        range: <_>::default(),
    };
    let ident = |value: &str, quote| Ident {
        value: value.to_owned(),
        quote,
        loc: Loc(span),
    };
    let mut catalog = InMemoryCatalog::new(Completeness::Complete);
    catalog.apply(&SchemaChange::Create {
        relation: ObjectKey::Relation {
            catalog: Qualifier::SessionDefault,
            schema: Qualifier::Named(Name::new("my.schema")),
            name: Name::new("orders"),
        },
        written: ObjectName {
            qualifiers: vec![ident(
                "my.schema",
                Quote::Delimited(IdentifierQuote::Backtick),
            )],
            name: ident("orders", Quote::Unquoted),
            written: "`my.schema`.orders".to_owned(),
            loc: Loc(span),
        },
        at: span,
    });
    let model = bind_with(&catalog, "SELECT * FROM other.orders", &dialect);
    let error = &model.errors()[0];
    assert_eq!(error.suggestion(), None);
    assert_eq!(error.same_name(), Some(&SameName::Listed(Vec::new())));
    assert_eq!(
        error.to_diagnostic().notes,
        [
            "a similar table `my.schema.orders` exists, but its name cannot be written in this dialect."
        ]
    );
}

/// Each statement binding does not analyse is one part, whatever lowering keeps of it.
#[test]
fn a_statement_beyond_queries_and_create_table_is_one_part() {
    use StatementKind as Kind;
    for (sql, reason) in [
        (
            "INSERT INTO t (a) SELECT (SELECT 1) FROM nope RETURNING a",
            NotCheckedReason::StatementKind(Kind::Insert),
        ),
        (
            "UPDATE t SET a = (SELECT 1) FROM nope",
            NotCheckedReason::StatementKind(Kind::Update),
        ),
        (
            "DELETE FROM t USING nope",
            NotCheckedReason::StatementKind(Kind::Delete),
        ),
        (
            "MERGE INTO t USING nope ON a WHEN MATCHED THEN DELETE",
            NotCheckedReason::StatementKind(Kind::Merge),
        ),
        (
            "ALTER TABLE t ADD a int REFERENCES nope",
            NotCheckedReason::StatementKind(Kind::Alter),
        ),
        (
            "DROP TABLE nope",
            NotCheckedReason::StatementKind(Kind::Drop),
        ),
        (
            "CREATE VIEW v AS SELECT * FROM nope",
            NotCheckedReason::View,
        ),
    ] {
        let model = bind_sql("", sql, &postgres());
        assert_eq!(not_checked_parts(sql, &model), [(reason, sql)]);
        assert!(model.references().is_empty(), "{sql}");
        assert!(model.errors().is_empty(), "{sql}");
    }
}

fn no_loc() -> chronicle_ast::Loc {
    chronicle_ast::Loc(chronicle_source::Span {
        file: file(0),
        range: <_>::default(),
    })
}

fn bind_built(statement: chronicle_ast::Statement) -> crate::Model {
    let dialect = postgres();
    crate::bind(
        &[statement],
        &InMemoryCatalog::new(Completeness::Complete),
        dialect.name_rules(),
        dialect.words(),
        dialect.label(),
    )
}

/// The query of `sql`, with `change` made to its `SELECT`.
fn changed_select(
    sql: &str,
    change: impl FnOnce(&mut chronicle_ast::Select),
) -> chronicle_ast::Statement {
    let dialect = postgres();
    let parsed = chronicle_authoring::parse(sql, &dialect);
    let mut statement = lower(&parsed, dialect.name_rules(), file(0)).remove(0);
    let chronicle_ast::Statement::Query(query) = &mut statement else {
        panic!("{statement:?}");
    };
    let QueryBody::Select(select) = &mut query.body else {
        panic!("{query:?}");
    };
    change(select);
    statement
}

fn reasons(model: &crate::Model) -> Vec<NotCheckedReason> {
    let parts = model.not_checked().iter();
    parts.map(|part| part.reason.clone()).collect()
}

/// The places no grammar fills yet are counted as soon as a dialect lowers to them.
#[test]
fn the_places_only_a_dialect_fills_are_reported() {
    use chronicle_ast::{Extension, Located, SelectItem, Statement, ValueOrDefault, Values};
    let sql = "SELECT (SELECT 1) FROM t";
    let subquery = |select: &chronicle_ast::Select| match &select.items.value[0] {
        SelectItem::Expr { expr, .. } => expr.clone(),
        SelectItem::Wildcard(_) => panic!("{select:?}"),
    };
    let base = [
        NotCheckedReason::Clause(Clause::SelectList),
        NotCheckedReason::SubqueryInExpression,
    ];
    let extension = NotCheckedReason::Extension {
        construct: ConstructName::new("connect by"),
    };
    let cases: [(Statement, Vec<NotCheckedReason>); 3] = [
        (
            changed_select(sql, |select| {
                select.qualify = Some(Located {
                    value: subquery(select),
                    loc: no_loc(),
                });
            }),
            vec![
                NotCheckedReason::Clause(Clause::Qualify),
                NotCheckedReason::SubqueryInExpression,
            ],
        ),
        (
            changed_select(sql, |select| {
                select.extensions.push(Extension {
                    construct: ConstructName::new("connect by"),
                    tokens: Vec::new(),
                    parts: Vec::new(),
                    loc: no_loc(),
                });
            }),
            vec![extension],
        ),
        (
            changed_select(sql, |select| select.from[0].table.lateral = true),
            vec![NotCheckedReason::Clause(Clause::Lateral)],
        ),
    ];
    for (statement, added) in cases {
        let mut found = reasons(&bind_built(statement));
        for reason in base.iter().chain(&added) {
            let at = found.iter().position(|r| r == reason);
            found.remove(at.unwrap_or_else(|| panic!("{reason:?} is not reported")));
        }
        assert!(found.is_empty(), "{found:?}");
    }

    let mut value = None;
    let mut statement = changed_select(sql, |select| value = Some(subquery(select)));
    let Statement::Query(query) = &mut statement else {
        panic!("{statement:?}");
    };
    query.body = QueryBody::Values(Values {
        rows: vec![value.into_iter().map(ValueOrDefault::Expr).collect()],
        loc: no_loc(),
    });
    assert_eq!(
        reasons(&bind_built(statement)),
        [
            NotCheckedReason::Values,
            NotCheckedReason::SubqueryInExpression
        ]
    );
}

#[test]
fn the_table_of_a_table_query_binds() {
    use chronicle_ast::{Statement, TableSource as Source};
    let mut name = None;
    let mut statement = changed_select("SELECT * FROM nope", |select| {
        if let Source::Name(table) = &select.from[0].table.source {
            name = Some(table.clone());
        }
    });
    let Statement::Query(query) = &mut statement else {
        panic!("{statement:?}");
    };
    query.body = QueryBody::Table(name.unwrap());
    let model = bind_built(statement);
    assert_eq!(model.errors()[0].name(), "nope");
    assert_eq!(
        reasons(&model),
        [NotCheckedReason::Clause(Clause::SelectList)]
    );
}

/// A part a dialect could not place does not add a second report: the statement is already one.
#[test]
fn a_use_or_comment_with_a_part_not_checked_is_one_part() {
    use chronicle_ast::{Comment, Ident, NotChecked, ObjectKind, ObjectRef, Statement, Use};
    let name = chronicle_ast::ObjectName {
        qualifiers: Vec::new(),
        name: Ident {
            value: "s".to_owned(),
            quote: chronicle_ast::Quote::Unquoted,
            loc: no_loc(),
        },
        written: "s".to_owned(),
        loc: no_loc(),
    };
    let left_over = || {
        vec![NotChecked {
            reason: NotCheckedReason::UnexpectedShape(chronicle_ast::UnexpectedShape {
                node: chronicle_ast::SyntaxKind::Path,
                expected: chronicle_ast::ExpectedPart::End,
            }),
            tokens: vec!["X".to_owned()],
            loc: no_loc(),
        }]
    };
    for (statement, kind) in [
        (
            Statement::Use(Use {
                level: None,
                name: name.clone(),
                not_checked: left_over(),
                loc: no_loc(),
            }),
            StatementKind::Use,
        ),
        (
            Statement::Comment(Box::new(Comment {
                object: ObjectRef::Named {
                    kind: ObjectKind::Table,
                    name: name.clone(),
                },
                text: None,
                not_checked: left_over(),
                loc: no_loc(),
            })),
            StatementKind::Comment,
        ),
    ] {
        assert_eq!(
            reasons(&bind_built(statement)),
            [NotCheckedReason::StatementKind(kind)]
        );
    }
}

/// The index of the catalog's tables is built once for a `bind` call, whichever statements name the
/// unknown tables. `INSERT` and `UPDATE` bind no table yet, so they read nothing (M22).
#[test]
fn every_kind_of_statement_shares_one_listing_of_the_catalog() {
    let dialect = postgres();
    let catalog = CountingCatalog {
        inner: catalog_of(
            "CREATE TABLE tab1 (a int); CREATE TABLE tab2 (a int)",
            &dialect,
            Completeness::Complete,
        ),
        handed_over: std::cell::Cell::new(0),
    };
    let sql = "INSERT INTO tbb1 VALUES (1); UPDATE tbb2 SET a = 1; SELECT 1 FROM tbb3; \
               CREATE TABLE c (a int REFERENCES tbb4); CREATE TABLE d AS SELECT 1 FROM tbb5";
    let model = bind_with(&catalog, sql, &dialect);
    let names: Vec<_> = model.errors().iter().map(|error| error.name()).collect();
    assert_eq!(names, ["tbb3", "tbb4", "tbb5"]);
    assert_eq!(catalog.handed_over.get(), 2);
}

/// `` `a..b` `` where the dialect reads the text in backticks as a path: no table has such a name,
/// so it is wrong whatever the catalog holds, and a definition of one must not pass in silence.
#[test]
fn a_quoted_path_with_an_empty_part_is_an_error_at_the_name() {
    use chronicle_authoring::IdentifierQuote;
    let ansi = chronicle_dialects::ansi::dialect();
    let paths = Dialect::builder(
        "paths",
        chronicle_authoring::LexicalConfig {
            identifier_quotes: vec![IdentifierQuote::Backtick, IdentifierQuote::DoubleQuote],
            ..ansi.lexical().clone()
        },
    )
    .extends(&ansi)
    .quoted_path(IdentifierQuote::Backtick)
    .build()
    .unwrap();
    for name in [
        "`a..b`",
        "`.b`",
        "`a.`",
        "`.`",
        "``",
        "a.`b.`",
        "`a..b.c.d`",
    ] {
        for (sql, references) in [
            (format!("SELECT * FROM /* c */ {name}"), 1),
            (format!("CREATE TABLE {name} (id int)"), 0),
        ] {
            let model = bind_sql(&sql, &sql, &paths);
            let [error] = model.errors() else {
                panic!("{sql}: {:?}", model.errors());
            };
            assert_eq!(
                error.to_diagnostic().code.as_str(),
                "chronicle::bind::empty_name_part",
                "{sql}"
            );
            assert_eq!(error.kind(), BindErrorKind::EmptyNamePart, "{sql}");
            assert_eq!((error.suggestion(), error.same_name()), (None, None));
            assert_eq!(text_of(&sql, error), name);
            assert_eq!(error.to_string(), format!("`{name}` has an empty part"));
            assert_eq!(model.references().len(), references, "{sql}");
        }
    }
    // Quotes that hold one part keep their dots, and whether they may be empty is another rule.
    for sql in [
        "CREATE TABLE \"a..b\" (id int)",
        "CREATE TABLE \"\" (id int)",
    ] {
        assert_eq!(bind_sql("", sql, &paths).errors(), [], "{sql}");
    }
}
