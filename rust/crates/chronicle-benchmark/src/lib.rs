//! Shared SQL examples and a readout of Chronicle's current parse failures.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Case {
    pub id: String,
    pub sql: String,
}

fn load(source: &str) -> Vec<Case> {
    source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("corpus rows contain only id and sql"))
        .collect()
}

pub fn standard_cases() -> Vec<Case> {
    load(include_str!("../corpus/standard.jsonl"))
}

pub fn snowflake_cases() -> Vec<Case> {
    load(include_str!("../corpus/snowflake_poc.jsonl"))
}

/// Dialect examples stay in separate files until Chronicle exposes those
/// dialect configurations. The case records themselves still contain only ID and SQL.
pub fn pending_dialect_cases() -> Vec<Case> {
    load(include_str!("../corpus/bigquery.jsonl"))
        .into_iter()
        .chain(load(include_str!("../corpus/databricks.jsonl")))
        .chain(load(include_str!("../corpus/hive.jsonl")))
        .chain(load(include_str!("../corpus/postgres.jsonl")))
        .chain(load(include_str!("../corpus/snowflake.jsonl")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{pending_dialect_cases, snowflake_cases, standard_cases};
    use chronicle::{parse, Dialect};

    #[test]
    fn standard_smoke_cases_parse() {
        let smoke_ids = [
            "select_literal",
            "select_columns",
            "select_wildcard",
            "single_cte",
            "multiple_cte_chain",
            "set_union",
            "comments_multiline",
        ];
        let cases = standard_cases();
        for id in smoke_ids {
            let case = cases
                .iter()
                .find(|case| case.id == id)
                .expect("smoke case exists");
            let _ = parse(&case.sql, &Dialect::standard())
                .unwrap_or_else(|error| panic!("smoke case {id} failed: {error:?}"));
        }
    }

    #[test]
    fn snowflake_poc_smoke_case_parses() {
        let case = snowflake_cases()
            .into_iter()
            .find(|case| case.id == "snowflake_qualify")
            .expect("Snowflake POC smoke case exists");
        let _ = parse(&case.sql, &Dialect::snowflake_poc())
            .expect("Snowflake POC example should parse");
    }

    #[test]
    fn every_corpus_record_contains_only_id_and_sql() {
        let all_cases = standard_cases()
            .into_iter()
            .chain(snowflake_cases())
            .chain(pending_dialect_cases());
        let count = all_cases.count();
        assert!(count >= 30, "unexpectedly small SQL corpus: {count}");

        for line in [
            include_str!("../corpus/standard.jsonl"),
            include_str!("../corpus/snowflake_poc.jsonl"),
            include_str!("../corpus/bigquery.jsonl"),
            include_str!("../corpus/databricks.jsonl"),
            include_str!("../corpus/hive.jsonl"),
            include_str!("../corpus/postgres.jsonl"),
            include_str!("../corpus/snowflake.jsonl"),
        ]
        .into_iter()
        .flat_map(str::lines)
        .filter(|line| !line.trim().is_empty())
        {
            let value: serde_json::Value = serde_json::from_str(line).unwrap();
            let fields = value.as_object().unwrap();
            assert_eq!(fields.len(), 2, "case has extra fields: {line}");
            assert!(fields.contains_key("id") && fields.contains_key("sql"));
        }
    }
}
