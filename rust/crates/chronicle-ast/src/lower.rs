use chronicle_language::{NameRules, QuotedName};
use chronicle_lexer::{
    IdentifierContent, IdentifierQuote, Shape, TextRange, TextSize, unquote_identifier,
};
use chronicle_parser::spec::UnsupportedConstruct;
use chronicle_parser::unicode::{DEFAULT_ESCAPE, UnicodeLiteral, unicode_escape_character};
use chronicle_parser::{AddedConstruct, Parse, ParseErrorKind};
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

    /// A statement the parser gave up: not checked as a whole, or an error if one of `mistakes`,
    /// which are in order, is in it.
    fn given_up(&self, statement: GivenUp<'_>, mistakes: &[TextSize]) -> Statement {
        let GivenUp {
            stopped_at,
            statement,
            parts,
        } = statement;
        let ranges = parts.iter().map(SyntaxElement::text_range);
        let range = ranges.fold(stopped_at.span, TextRange::cover);
        let first = mistakes.partition_point(|at| *at < range.start());
        if mistakes.get(first).is_some_and(|at| *at < range.end()) {
            return Statement::Error(self.loc_at(range));
        }
        let tokens = parts.iter().flat_map(|part| match part {
            SyntaxElement::Node(node) => significant_tokens(node).collect(),
            SyntaxElement::Token(token) => vec![token.clone()],
        });
        Statement::NotChecked(NotChecked {
            reason: NotCheckedReason::NotSupportedYet {
                dialect: self.dialect.dialect.clone(),
                construct: construct_name(stopped_at.construct),
                statement,
            },
            tokens: tokens.map(|token| written(&token)).collect(),
            loc: self.loc_at(range),
        })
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
/// nodes a dialect's hook built. A construct that is not supported yet (D93) is no syntax error: a
/// statement with one is a [`NotCheckedReason::NotSupportedYet`] as a whole, the text the parser
/// skipped after it included, unless something else in it is wrong.
pub fn lower(parse: &Parse, name_rules: &NameRules, file: FileId) -> Vec<Statement> {
    let dialect = DialectNodes::of(parse, name_rules);
    let lowerer = Lowerer {
        dialect: &dialect,
        file,
    };
    let root = parse.syntax();
    let mut unsupported = Vec::new();
    let mut mistakes = Vec::new();
    for error in parse.errors() {
        let span = error.span();
        match error.kind() {
            ParseErrorKind::NotSupportedYet { construct, .. } => {
                unsupported.push(Unsupported { construct, span });
            }
            _ => mistakes.push(span.start()),
        }
    }
    mistakes.sort_unstable();
    let has_mistakes = !mistakes.is_empty();
    // Every node is a statement but the text recovery skipped.
    let has_skipped = !parse.errors().is_empty();
    let is_skipped = |node: &SyntaxNode| has_skipped && node.kind() == SyntaxKind::Error;
    let nodes = root.children().filter(|node| !is_skipped(node));
    let statements: Vec<TextRange> = nodes.map(|node| node.text_range()).collect();
    let tokens = significant_tokens(&root).map(|token| token.text_range());
    let broken = ownership::broken_statements(&statements, tokens, mistakes.iter().copied());
    let mut broken = broken.into_iter();
    let mut unsupported = unsupported.into_iter().peekable();
    let mut given_up: Option<GivenUp<'_>> = None;
    // The last statement, which is lowered once what follows shows that the parser did not give it
    // up: it did if a construct that is not supported yet comes next.
    let mut last: Option<(SyntaxNode, bool)> = None;
    let mut out = Vec::with_capacity(statements.len());
    let mut stray: Option<TextRange> = None;
    let flush = |stray: &mut Option<TextRange>, out: &mut Vec<Statement>| {
        if let Some(range) = stray.take() {
            out.push(Statement::Error(lowerer.loc_at(range)));
        }
    };
    let settle = |last: &mut Option<(SyntaxNode, bool)>, out: &mut Vec<Statement>| {
        if let Some((node, broken)) = last.take() {
            out.push(if broken || (has_mistakes && has_error_node(&node)) {
                Statement::Error(lowerer.loc(&node))
            } else {
                lowerer.statement(&node)
            });
        }
    };
    let end = |given_up: &mut Option<GivenUp<'_>>, out: &mut Vec<Statement>| {
        if let Some(statement) = given_up.take() {
            out.push(lowerer.given_up(statement, &mistakes));
        }
    };
    for element in root.children_with_tokens() {
        if cursor::is_trivia(element.kind()) {
            continue;
        }
        let separates = |token: &SyntaxToken| parse.is_separator(token);
        if element.as_token().is_some_and(separates) {
            settle(&mut last, &mut out);
            flush(&mut stray, &mut out);
            end(&mut given_up, &mut out);
            continue;
        }
        if let Some(statement) = &mut given_up {
            statement.parts.push(element);
            continue;
        }
        let range = element.text_range();
        let stopped_at = unsupported.next_if(|found| found.span.start() < range.end());
        match element {
            SyntaxElement::Node(node) if !is_skipped(&node) => {
                settle(&mut last, &mut out);
                flush(&mut stray, &mut out);
                let broken = broken.next().unwrap_or_default();
                match stopped_at {
                    Some(stopped_at) => {
                        given_up = Some(GivenUp {
                            stopped_at,
                            statement: Some(node.kind()),
                            parts: vec![node.into()],
                        });
                    }
                    None => last = Some((node, broken)),
                }
            }
            skipped if let Some(stopped_at) = stopped_at => {
                // The statement up to the construct, if any of it was parsed, is the one before.
                let before = last.take().map(|(node, _)| node);
                given_up = Some(GivenUp {
                    stopped_at,
                    statement: before.as_ref().map(SyntaxNode::kind),
                    parts: before
                        .map(SyntaxElement::Node)
                        .into_iter()
                        .chain([skipped])
                        .collect(),
                });
            }
            SyntaxElement::Token(token) if !has_mistakes => {
                settle(&mut last, &mut out);
                let shape = UnexpectedShape {
                    node: root.kind(),
                    expected: ExpectedPart::Statement,
                };
                out.push(Statement::NotChecked(lowerer.unknown_word(shape, &token)));
            }
            SyntaxElement::Node(_) | SyntaxElement::Token(_) => {
                settle(&mut last, &mut out);
                stray = Some(stray.map_or(range, |so_far| so_far.cover(range)));
            }
        }
    }
    settle(&mut last, &mut out);
    flush(&mut stray, &mut out);
    end(&mut given_up, &mut out);
    out
}

/// A construct the dialect does not read yet, and the words it begins with in the source.
struct Unsupported<'p> {
    construct: &'p UnsupportedConstruct,
    span: TextRange,
}

/// What the reasons call `construct`: the same as the parser's warning.
fn construct_name(construct: &UnsupportedConstruct) -> ConstructName {
    match construct.name() {
        Some(name) => ConstructName::phrase(name),
        None => ConstructName::new(construct.begins().to_string()),
    }
}

/// A statement the parser gave up at a construct the dialect does not read yet.
struct GivenUp<'p> {
    stopped_at: Unsupported<'p>,
    /// The kind of its node, if any of it was parsed.
    statement: Option<SyntaxKind>,
    /// Its node, and the text that was skipped after it.
    parts: Vec<SyntaxElement>,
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
