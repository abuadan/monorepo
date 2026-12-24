//! What a dialect makes of many statements, for the checks in `chronicle-dialects/checks`, which
//! compare it with what the database makes of them. No test or build runs it.
//!
//! ```text
//! verdicts DIALECT FILE
//! ```
//!
//! `FILE` holds the statements, each ended by a NUL. A line of the output is `+` and the statement with
//! brackets round every operator, as the dialect groups it, or `-` and the first error.

use chronicle::{SyntaxElement, SyntaxKind, SyntaxNode, parse};
use chronicle_dialects::Registry;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [dialect, file] = &arguments[..] else {
        eprintln!("usage: verdicts DIALECT FILE");
        return ExitCode::from(2);
    };
    match verdicts(dialect, file) {
        Ok(lines) => {
            print!("{lines}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("verdicts: {message}");
            ExitCode::FAILURE
        }
    }
}

fn verdicts(dialect: &str, file: &str) -> Result<String, String> {
    let dialect = Registry::builtin()
        .get(dialect)
        .map_err(|error| error.to_string())?;
    let statements = std::fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
    let mut lines = String::new();
    for statement in statements.split_terminator('\0') {
        let parsed = parse(statement, &dialect);
        let (sign, text) = match parsed.errors().first() {
            Some(error) => ('-', error.to_string()),
            None => ('+', grouped(&parsed.syntax())),
        };
        lines.push(sign);
        lines.push_str(&text.replace(['\n', '\r'], " "));
        lines.push('\n');
    }
    Ok(lines)
}

/// The text of `node` with brackets round each operator and its operands. A flat chain of a level
/// (`a + b - c`) is grouped from the left.
fn grouped(node: &SyntaxNode) -> String {
    let chain = node.kind() == SyntaxKind::BinaryExpression;
    let mut text = String::new();
    let mut operands = 0;
    for element in node.children_with_tokens() {
        let operand = match &element {
            SyntaxElement::Node(_) => true,
            // A literal is an operand without a node of its own.
            SyntaxElement::Token(token) => {
                matches!(token.kind(), SyntaxKind::Number | SyntaxKind::String)
            }
        };
        let part = match element {
            SyntaxElement::Node(node) => grouped(&node),
            SyntaxElement::Token(token) => token.text().to_owned(),
        };
        if operand {
            operands += 1;
        } else if chain && operands == 2 && !part.trim().is_empty() {
            text = format!("({text})");
            operands = 1;
        }
        text.push_str(&part);
    }
    match node.kind() {
        SyntaxKind::BinaryExpression
        | SyntaxKind::PrefixExpression
        | SyntaxKind::PostfixExpression
        | SyntaxKind::TernaryExpression => format!("({text})"),
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::grouped;
    use chronicle::parse;
    use chronicle_dialects::postgres;

    #[test]
    fn operators_get_brackets_and_a_chain_is_grouped_from_the_left() {
        for (sql, expected) in [
            ("SELECT a", "SELECT a"),
            ("SELECT 1 + 2 * 3", "SELECT (1 + (2 * 3))"),
            ("SELECT 1 - a + 'x'", "SELECT ((1 - a )+ 'x')"),
            ("SELECT 'x' || 'y' || a", "SELECT (('x' || 'y' )|| a)"),
            ("SELECT NOT a IS NULL", "SELECT (NOT (a IS NULL))"),
            ("SELECT a BETWEEN 1 AND 2", "SELECT (a BETWEEN 1 AND 2)"),
        ] {
            let parsed = parse(sql, &postgres::dialect());
            assert_eq!(parsed.errors(), [], "{sql}");
            assert_eq!(grouped(&parsed.syntax()), expected);
        }
    }
}
