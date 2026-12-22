//! Parse errors as text: with a source excerpt, one line each, and placed in a file of a source map.

use chronicle_authoring::{SourceMap, Span, parse, render_parse_error, render_short};
use chronicle_dialects::ansi;

#[test]
fn renders_unexpected_token_with_primary_span() {
    let source = "SELECT FROM t";
    let error = parse(source, &ansi::dialect()).into_result().unwrap_err();
    let rendered = render_parse_error(error.first(), "query.sql", source);

    assert!(rendered.contains("expected a select item"), "{rendered}");
    assert!(
        rendered.contains("SELECT list supplies values to return"),
        "{rendered}"
    );
    assert!(rendered.contains("FROM"), "{rendered}");
    assert!(rendered.contains("query.sql:1:8"), "{rendered}");
}

#[test]
fn renders_zero_width_end_of_input_location() {
    let source = "SELECT x FROM";
    let error = parse(source, &ansi::dialect()).into_result().unwrap_err();
    let rendered = render_parse_error(error.first(), "query.sql", source);

    assert!(
        rendered.contains("expected a table reference"),
        "{rendered}"
    );
    assert!(rendered.contains("query.sql:1:14"), "{rendered}");
    assert!(
        rendered.contains("add the missing syntax here"),
        "{rendered}"
    );
}

#[test]
fn renders_invalid_character_location() {
    let source = "SELECT x @ y";
    let error = parse(source, &ansi::dialect()).into_result().unwrap_err();
    let rendered = render_parse_error(error.first(), "query.sql", source);

    assert!(rendered.contains("unexpected character"), "{rendered}");
    assert!(rendered.contains("@"), "{rendered}");
    assert!(rendered.contains("query.sql:1:10"), "{rendered}");
}

#[test]
fn renders_unterminated_string_range() {
    let source = "SELECT 'oops";
    let error = parse(source, &ansi::dialect()).into_result().unwrap_err();
    let rendered = render_parse_error(error.first(), "query.sql", source);

    assert!(
        rendered.contains("unterminated string literal"),
        "{rendered}"
    );
    assert!(
        rendered.contains("string starts here but is not closed"),
        "{rendered}"
    );
    assert!(rendered.contains("query.sql:1:8"), "{rendered}");
}

#[test]
fn renders_unterminated_block_comment_range() {
    let source = "SELECT x /* open";
    let error = parse(source, &ansi::dialect()).into_result().unwrap_err();
    let rendered = render_parse_error(error.first(), "query.sql", source);

    assert!(
        rendered.contains("unterminated block comment"),
        "{rendered}"
    );
    assert!(
        rendered.contains("comment starts here but is not closed"),
        "{rendered}"
    );
    assert!(rendered.contains("/* open"), "{rendered}");
}

#[test]
fn renders_byte_span_after_non_ascii_sql_text() {
    let source = "SELECT 'é', FROM t";
    let error = parse(source, &ansi::dialect()).into_result().unwrap_err();
    let rendered = render_parse_error(error.first(), "query.sql", source);

    assert!(rendered.contains("query.sql:1:"), "{rendered}");
    assert!(rendered.contains("FROM"), "{rendered}");
}

#[test]
fn short_form_has_file_line_column_code_and_message() {
    let source = "SELECT x\nFROM";
    let errors = parse(source, &ansi::dialect()).into_result().unwrap_err();
    assert_eq!(
        render_short(&errors, "q.sql", source),
        "q.sql:2:5: error[chronicle::parse::unexpected_eof]: expected a table reference, found end of input\n"
    );
}

#[test]
fn short_form_columns_are_utf8_bytes_and_every_error_gets_a_line() {
    let source = "SELECT 'é', FROM t £";
    let errors = parse(source, &ansi::dialect()).into_result().unwrap_err();
    let rendered = render_short(&errors, "q.sql", source);
    let from = source.find("FROM").unwrap() + 1;
    let pound = source.find('£').unwrap() + 1;
    assert_eq!(
        rendered,
        format!(
            "q.sql:1:{from}: error[chronicle::parse::unexpected_token]: expected a select item, found keyword `FROM`\n\
             q.sql:1:{pound}: error[chronicle::lex::invalid_name]: invalid name\n"
        )
    );
}

#[test]
fn a_source_map_positions_a_parse_error_in_its_file() {
    let mut map = SourceMap::new();
    let source = "SELECT x\nFROM t AS u junk";
    let file = map.add("b.sql", source).unwrap();
    let errors = parse(source, &ansi::dialect()).into_result().unwrap_err();
    let span = Span {
        file,
        range: errors.first().span(),
    };
    let (line, col) = map.line_col(span).unwrap().one_based();
    assert_eq!((line, col), (2, 13));
}
