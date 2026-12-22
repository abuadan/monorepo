use chronicle_language::{NameRules, QuotedName};
use chronicle_lexer::{IdentifierContent, IdentifierQuote, Shape, TextRange, unquote_identifier};
use chronicle_parser::unicode::{DEFAULT_ESCAPE, UnicodeLiteral, unicode_escape_character};
use chronicle_parser::{AddedConstruct, Parse};
use chronicle_source::{FileId, Span};
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use chronicle_views::{self as views, AstNode};

use crate::{Ident, Loc, NotChecked, NotCheckedReason, ObjectName, Quote, Statement};

mod cursor;
mod expr;
mod ownership;
mod query;
mod statement;

/// What lowering needs: how to read the dialect's nodes and names, and the file locations point into.
struct Lowerer<'a> {
    dialect: &'a DialectNodes<'a>,
    file: FileId,
}

impl Lowerer<'_> {
    fn loc(&self, node: &SyntaxNode) -> Loc {
        loc_of(node, self.file)
    }

    fn loc_at(&self, range: TextRange) -> Loc {
        Loc(Span {
            file: self.file,
            range,
        })
    }

    fn not_checked(&self, reason: NotCheckedReason, node: &SyntaxNode) -> NotChecked {
        NotChecked {
            reason,
            tokens: significant_tokens(node).map(|t| written(&t)).collect(),
            loc: self.loc(node),
        }
    }
}

/// Lower every statement of `parse`, reading quoted names with the dialect's `name_rules`. Never
/// fails: a broken statement becomes
/// [`Statement::Error`] and the statements around it still lower.
///
/// A statement is broken when a parse error is attributed to it or when its subtree holds an error
/// node. A parse error belongs to a statement when it starts
/// inside it, or after it with only whitespace and comments in between; an error with anything
/// else in between (a `;`, say) belongs to no statement and marks none as broken.
pub fn lower(parse: &Parse, name_rules: &NameRules, file: FileId) -> Vec<Statement> {
    let dialect = DialectNodes::of(parse, name_rules);
    let lowerer = Lowerer {
        dialect: &dialect,
        file,
    };
    let root = parse.syntax();
    let Some(root) = views::Root::cast(root) else {
        return Vec::new();
    };
    let nodes: Vec<views::Statement> = root.statements().collect();
    let statements: Vec<TextRange> = nodes.iter().map(|n| n.syntax().text_range()).collect();
    let errors = parse.errors().iter().map(|error| error.span().start());
    let tokens = significant_tokens(root.syntax()).map(|token| token.text_range());
    let broken = ownership::broken_statements(&statements, tokens, errors);
    let mut lowered = nodes.iter().zip(broken).map(|(statement, broken)| {
        let loc = loc_of(statement.syntax(), file);
        if broken || has_error_node(statement.syntax()) {
            return Statement::Error(loc);
        }
        lowerer.statement(statement)
    });
    let mut out = Vec::with_capacity(nodes.len());
    let mut stray: Option<TextRange> = None;
    let flush = |stray: &mut Option<TextRange>, out: &mut Vec<Statement>| {
        if let Some(range) = stray.take() {
            out.push(Statement::Error(Loc(Span { file, range })));
        }
    };
    for element in root.syntax().children_with_tokens() {
        match element {
            SyntaxElement::Node(node) if views::Statement::cast(node.clone()).is_some() => {
                flush(&mut stray, &mut out);
                out.extend(lowered.next());
            }
            SyntaxElement::Token(token)
                if matches!(
                    token.kind(),
                    SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
                ) => {}
            SyntaxElement::Token(token) if parse.is_separator(&token) => {
                flush(&mut stray, &mut out);
            }
            other => {
                let range = other.text_range();
                stray = Some(stray.map_or(range, |so_far| so_far.cover(range)));
            }
        }
    }
    flush(&mut stray, &mut out);
    out
}

/// The node kinds a dialect adds to the grammar, with the names it declared for them (see
/// `chronicle_parser::added_constructs`).
struct DialectNodes<'p> {
    dialect: String,
    /// For reading the shape of a quoted name's token, with the dialect it was parsed with.
    parse: &'p Parse,
    /// For reading the text of a quoted name.
    names: NameRules,
    constructs: Vec<AddedConstruct>,
}

impl<'p> DialectNodes<'p> {
    fn of(parse: &'p Parse, name_rules: &NameRules) -> Self {
        Self {
            dialect: parse.dialect().to_string(),
            parse,
            names: name_rules.clone(),
            constructs: parse.added_constructs(),
        }
    }

    /// Why a node of `kind` is not checked, if the dialect added that kind.
    fn reason(&self, kind: SyntaxKind) -> Option<NotCheckedReason> {
        let added = self.constructs.iter().find(|added| added.kind == kind)?;
        Some(NotCheckedReason::DialectSyntax {
            dialect: self.dialect.clone(),
            construct: added.name.clone(),
            form: added.form,
        })
    }

    /// Why the outermost dialect-added node at or under `node` is not checked, if there is one.
    fn outermost_reason(&self, node: &SyntaxNode) -> Option<NotCheckedReason> {
        node.descendants().find_map(|n| self.reason(n.kind()))
    }
}

fn loc_of(node: &SyntaxNode, file: FileId) -> Loc {
    Loc(Span {
        file,
        range: node.text_range(),
    })
}

fn has_error_node(node: &SyntaxNode) -> bool {
    node.descendants().any(|n| n.kind() == SyntaxKind::Error)
}

/// The tokens of `node` in source order, whitespace and comments left out.
fn significant_tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> {
    node.descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .filter(|token| !cursor::is_trivia(token.kind()))
}

/// The text of `token`, with a keyword in upper case: its case says nothing.
fn written(token: &SyntaxToken) -> String {
    match token.kind() {
        SyntaxKind::Keyword => token.text().to_ascii_uppercase(),
        _ => token.text().to_owned(),
    }
}

/// The range of a subquery including its parentheses. A bare query node sits between `(` and `)`
/// siblings (as in `EXISTS (SELECT ...)`); a parenthesised one already contains them.
fn with_parentheses(node: &SyntaxNode) -> TextRange {
    let range = node.text_range();
    if node.kind() != SyntaxKind::Query {
        return range;
    }
    let is_trivia = |element: &SyntaxElement| {
        matches!(
            element.kind(),
            SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
        )
    };
    let mut before = node.prev_sibling_or_token();
    while before.as_ref().is_some_and(is_trivia) {
        before = before.and_then(|e| e.prev_sibling_or_token());
    }
    let mut after = node.next_sibling_or_token();
    while after.as_ref().is_some_and(is_trivia) {
        after = after.and_then(|e| e.next_sibling_or_token());
    }
    match (before, after) {
        (Some(open), Some(close))
            if open.kind() == SyntaxKind::LParen && close.kind() == SyntaxKind::RParen =>
        {
            TextRange::new(open.text_range().start(), close.text_range().end())
        }
        _ => range,
    }
}

fn lower_path(path: &views::Path, dialect: &DialectNodes<'_>, file: FileId) -> Option<ObjectName> {
    let segments: Vec<views::NameRef> = path.segments().collect();
    let names: Vec<(String, SyntaxNode)> = if segments.is_empty() {
        path.defined_segments()
            .map(|name| Some((name.text()?, name.syntax().clone())))
            .collect::<Option<Vec<_>>>()?
    } else {
        segments
            .iter()
            .map(|name| Some((name.text()?, name.syntax().clone())))
            .collect::<Option<Vec<_>>>()?
    };
    let parts: Vec<Ident> = names
        .into_iter()
        .flat_map(|(text, node)| lower_name_part(text, &node, dialect, file))
        .collect();
    if parts.is_empty() {
        return None;
    }
    Some(ObjectName {
        parts,
        written: written_text(path.syntax()),
        loc: loc_of(path.syntax(), file),
    })
}

/// The tokens of `node` in source order, whitespace and comments left out.
fn written_text(node: &SyntaxNode) -> String {
    significant_tokens(node)
        .map(|token| token.text().to_owned())
        .collect()
}

/// One written name part: a single [`Ident`], or several when the dialect reads the text inside
/// its quote as a dotted path (every part has the whole token's location).
fn lower_name_part(
    text: String,
    node: &SyntaxNode,
    dialect: &DialectNodes<'_>,
    file: FileId,
) -> Vec<Ident> {
    let loc = loc_of(node, file);
    match unquoted(&text, node, dialect) {
        Some((quote, value)) => match dialect.names.quoted_name(quote) {
            QuotedName::OnePart => vec![Ident {
                value,
                quote: Quote::Delimited(quote),
                loc,
            }],
            QuotedName::Path => value
                .split('.')
                .map(|segment| Ident {
                    value: segment.to_owned(),
                    quote: Quote::Delimited(quote),
                    loc: loc.clone(),
                })
                .collect(),
        },
        None => vec![Ident {
            value: text,
            quote: Quote::Unquoted,
            loc,
        }],
    }
}

/// A name that is always one part (a column's): a quoted name keeps its quote, anything else is
/// unquoted.
fn lower_ident(text: String, node: &SyntaxNode, dialect: &DialectNodes<'_>, file: FileId) -> Ident {
    let loc = loc_of(node, file);
    match unquoted(&text, node, dialect) {
        Some((quote, value)) => Ident {
            value,
            quote: Quote::Delimited(quote),
            loc,
        },
        None => Ident {
            value: text,
            quote: Quote::Unquoted,
            loc,
        },
    }
}

/// The value of the quoted name `text`, written in the name node `node`, and its quote. A
/// prefixed name (`U&".."` in `ansi`) is read by the content its prefix declared: a name with
/// Unicode escapes is decoded with the escape character its `UESCAPE` clause names, or `\`, and
/// a plain-text one is what is between its quotes. `None` for an unquoted name, and for a name
/// whose escapes the parser reported invalid (not reached today: a statement with a parse error
/// lowers to `Statement::Error`).
fn unquoted(
    text: &str,
    node: &SyntaxNode,
    dialect: &DialectNodes<'_>,
) -> Option<(IdentifierQuote, String)> {
    if let Some(name) = unquote_identifier(text) {
        return Some((name.quote, name.value.into_owned()));
    }
    // The prefix and its content are read from the token's shape, never from its text.
    let token = node
        .children_with_tokens()
        .filter_map(SyntaxElement::into_token)
        .find(|token| token.kind() == SyntaxKind::QuotedIdentifier)?;
    let shape = dialect.parse.shape(&token)?;
    if let Shape::QuotedIdentifier(name) = shape
        && name.content() == IdentifierContent::Text
    {
        let prefix_len = name.prefix(token.text()).map_or(0, str::len);
        let name = unquote_identifier(&token.text()[prefix_len..])?;
        return Some((name.quote, name.value.into_owned()));
    }
    let unicode = UnicodeLiteral::identifier(token.text(), shape)?;
    let escape = match node
        .children()
        .find(|child| child.kind() == SyntaxKind::UescapeClause)
    {
        Some(clause) => {
            let value = clause
                .children_with_tokens()
                .filter_map(SyntaxElement::into_token)
                .find(|token| token.kind() == SyntaxKind::String)?;
            unicode_escape_character(value.text()).ok()?
        }
        None => DEFAULT_ESCAPE,
    };
    let value = unicode.decode(escape).ok()?;
    Some((IdentifierQuote::DoubleQuote, value))
}
