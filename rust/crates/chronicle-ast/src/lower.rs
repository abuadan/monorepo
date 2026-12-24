use chronicle_language::{NameRules, QuotedName};
use chronicle_lexer::{IdentifierContent, IdentifierQuote, Shape, TextRange, unquote_identifier};
use chronicle_parser::unicode::{DEFAULT_ESCAPE, UnicodeLiteral, unicode_escape_character};
use chronicle_parser::{AddedConstruct, Parse};
use chronicle_source::{FileId, Span};
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use chronicle_views::{self as views, AstNode};

use crate::{
    ConstructName, DialectName, ExpectedPart, Ident, Loc, NotChecked, NotCheckedReason, ObjectName,
    Quote, Statement, UnexpectedShape,
};

mod cursor;
mod expr;
mod ownership;
mod query;
mod statement;

/// A node's value, or why the node has none: it is of a shape lowering does not know. Whoever holds
/// the smallest part that can be kept whole turns the reason into a [`NotChecked`].
type Lowered<T> = Result<T, UnexpectedShape>;

/// What lowering needs: how to read the dialect's nodes and names, and the file locations point into.
struct Lowerer<'a> {
    dialect: &'a DialectNodes<'a>,
    file: FileId,
}

impl Lowerer<'_> {
    fn loc(&self, node: &SyntaxNode) -> Loc {
        self.loc_at(node.text_range())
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

    /// `node`, kept whole because of `shape`. If the dialect added its kind, that is the reason.
    fn unknown(&self, shape: UnexpectedShape, node: &SyntaxNode) -> NotChecked {
        let reason = self
            .dialect
            .reason(node.kind())
            .unwrap_or(NotCheckedReason::UnexpectedShape(shape));
        self.not_checked(reason, node)
    }

    /// One word of the syntax tree, kept because of `shape`.
    fn unknown_word(&self, shape: UnexpectedShape, token: &SyntaxToken) -> NotChecked {
        NotChecked {
            reason: NotCheckedReason::UnexpectedShape(shape),
            tokens: vec![written(token)],
            loc: self.loc_at(token.text_range()),
        }
    }
}

/// Lower every statement of `parse`, reading quoted names with the dialect's `name_rules`. Never
/// fails: a broken statement becomes [`Statement::Error`], one of a shape lowering does not know
/// [`Statement::NotChecked`], and the statements around it still lower.
///
/// A statement is broken when a parse error is attributed to it or, in a parse with errors, when its
/// subtree holds an error node. A parse error belongs to a statement when it starts
/// inside it, or after it with only whitespace and comments in between; an error with anything
/// else in between (a `;`, say) belongs to no statement and marks none as broken.
///
/// [`Statement::Error`] always stands for a syntax error: a parse without errors has none, whatever
/// nodes a dialect's hook built.
pub fn lower(parse: &Parse, name_rules: &NameRules, file: FileId) -> Vec<Statement> {
    let dialect = DialectNodes::of(parse, name_rules);
    let lowerer = Lowerer {
        dialect: &dialect,
        file,
    };
    let root = parse.syntax();
    let has_errors = !parse.errors().is_empty();
    // Every node is a statement but the text recovery skipped.
    let is_skipped = |node: &SyntaxNode| has_errors && node.kind() == SyntaxKind::Error;
    let nodes: Vec<SyntaxNode> = root.children().filter(|node| !is_skipped(node)).collect();
    let statements: Vec<TextRange> = nodes.iter().map(SyntaxNode::text_range).collect();
    let errors = parse.errors().iter().map(|error| error.span().start());
    let tokens = significant_tokens(&root).map(|token| token.text_range());
    let broken = ownership::broken_statements(&statements, tokens, errors);
    let mut lowered = nodes.iter().zip(broken).map(|(node, broken)| {
        if broken || (has_errors && has_error_node(node)) {
            return Statement::Error(lowerer.loc(node));
        }
        lowerer.statement(node)
    });
    let mut out = Vec::with_capacity(nodes.len());
    let mut stray: Option<TextRange> = None;
    let flush = |stray: &mut Option<TextRange>, out: &mut Vec<Statement>| {
        if let Some(range) = stray.take() {
            out.push(Statement::Error(lowerer.loc_at(range)));
        }
    };
    for element in root.children_with_tokens() {
        match element {
            SyntaxElement::Node(node) if !is_skipped(&node) => {
                flush(&mut stray, &mut out);
                out.extend(lowered.next());
            }
            SyntaxElement::Token(token) if cursor::is_trivia(token.kind()) => {}
            SyntaxElement::Token(token) if parse.is_separator(&token) => {
                flush(&mut stray, &mut out);
            }
            SyntaxElement::Token(token) if !has_errors => {
                let shape = UnexpectedShape {
                    node: root.kind(),
                    expected: ExpectedPart::Statement,
                };
                out.push(Statement::NotChecked(lowerer.unknown_word(shape, &token)));
            }
            skipped => {
                let range = skipped.text_range();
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
    dialect: DialectName,
    /// For reading the shape of a quoted name's token, with the dialect it was parsed with.
    parse: &'p Parse,
    /// For reading the text of a quoted name.
    names: NameRules,
    constructs: Vec<AddedConstruct>,
}

impl<'p> DialectNodes<'p> {
    fn of(parse: &'p Parse, name_rules: &NameRules) -> Self {
        Self {
            dialect: DialectName::new(parse.dialect().to_string()),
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
            construct: ConstructName::new(&added.name),
            form: added.form,
        })
    }

    /// Why the outermost dialect-added node at or under `node` is not checked, if there is one.
    fn outermost_reason(&self, node: &SyntaxNode) -> Option<NotCheckedReason> {
        node.descendants().find_map(|n| self.reason(n.kind()))
    }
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

/// Reading names.
impl Lowerer<'_> {
    /// The name in a `Path` node: names that refer to something or, in a definition, ones that define it.
    fn object_name(&self, path: &SyntaxNode) -> Lowered<ObjectName> {
        let no_name = |node: &SyntaxNode| UnexpectedShape {
            node: node.kind(),
            expected: ExpectedPart::Name,
        };
        let mut names: Vec<(Option<String>, SyntaxNode)> = views::children::<views::NameRef>(path)
            .map(|name| (name.text(), name.syntax().clone()))
            .collect();
        if names.is_empty() {
            names = views::children::<views::Name>(path)
                .map(|name| (name.text(), name.syntax().clone()))
                .collect();
        }
        let mut parts: Vec<Ident> = Vec::with_capacity(names.len());
        for (text, node) in names {
            let text = text.ok_or_else(|| no_name(&node))?;
            parts.extend(self.name_parts(text, &node)?);
        }
        let name = parts.pop().ok_or_else(|| no_name(path))?;
        Ok(ObjectName {
            qualifiers: parts,
            name,
            written: written_text(path),
            loc: self.loc(path),
        })
    }

    /// One written name part: a single [`Ident`], or several when the dialect reads the text inside
    /// its quote as a dotted path (every part has the whole token's location). A part between two dots
    /// may be empty, as written: the binder reports it.
    fn name_parts(&self, text: String, node: &SyntaxNode) -> Lowered<Vec<Ident>> {
        let ident = self.identifier(text, node)?;
        let Quote::Delimited(quote) = ident.quote else {
            return Ok(vec![ident]);
        };
        Ok(match self.dialect.names.quoted_name(quote) {
            QuotedName::OnePart => vec![ident],
            QuotedName::Path => ident
                .value
                .split('.')
                .map(|segment| Ident {
                    value: segment.to_owned(),
                    quote: ident.quote,
                    loc: ident.loc.clone(),
                })
                .collect(),
        })
    }

    /// A name that is always one part (a column's): a quoted name keeps its quote, anything else is
    /// unquoted.
    fn identifier(&self, text: String, node: &SyntaxNode) -> Lowered<Ident> {
        let (quote, value) = match self.read_name(&text, node) {
            NameText::Unquoted => (Quote::Unquoted, text),
            NameText::Quoted { quote, value } => (Quote::Delimited(quote), value),
            NameText::Undecodable => {
                return Err(UnexpectedShape {
                    node: node.kind(),
                    expected: ExpectedPart::Name,
                });
            }
        };
        Ok(Ident {
            value,
            quote,
            loc: self.loc(node),
        })
    }

    /// Read the name `text`, written in the name node `node`. A prefixed name (`U&".."` in `ansi`) is
    /// read by the content its prefix declared: a name with Unicode escapes is decoded with the escape
    /// character its `UESCAPE` clause names, or `\`, and a plain-text one is what is between its quotes.
    fn read_name(&self, text: &str, node: &SyntaxNode) -> NameText {
        if let Some(name) = unquote_identifier(text) {
            return NameText::Quoted {
                quote: name.quote,
                value: name.value.into_owned(),
            };
        }
        let token = node
            .children_with_tokens()
            .filter_map(SyntaxElement::into_token)
            .find(|token| token.kind() == SyntaxKind::QuotedIdentifier);
        let Some(token) = token else {
            return NameText::Unquoted;
        };
        match self.prefixed_name(&token, node) {
            Some((quote, value)) => NameText::Quoted { quote, value },
            None => NameText::Undecodable,
        }
    }

    /// The quote and the value of the prefixed name `token`, or `None` if it cannot be decoded.
    fn prefixed_name(
        &self,
        token: &SyntaxToken,
        node: &SyntaxNode,
    ) -> Option<(IdentifierQuote, String)> {
        // The prefix and its content are read from the token's shape, never from its text.
        let shape = self.dialect.parse.shape(token)?;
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
}

/// The tokens of `node` in source order, whitespace and comments left out.
fn written_text(node: &SyntaxNode) -> String {
    significant_tokens(node)
        .map(|token| token.text().to_owned())
        .collect()
}

/// How a name is written.
enum NameText {
    Unquoted,
    /// Its quote, and what the text in it means.
    Quoted {
        quote: IdentifierQuote,
        value: String,
    },
    /// Quoted, with escapes that stand for no text. The parser reports such a name, unless a
    /// dialect's hook took it with `ParserApi::bump_name`, which does not read escapes.
    Undecodable,
}
