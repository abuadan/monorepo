//! Building the tree from parser events, and the one rule that places trivia.
//!
//! Why events exist: the grammar decides only the *shape* of the tree (`Start`, `Token`, `Finish`)
//! and never sees whitespace or comments. [`build_tree`] replays the events against the
//! [`Input`], which holds every token including trivia, and is the single place that decides which
//! node each piece of trivia belongs to. Without the event stream, every grammar rule would have to
//! skip and attach trivia itself.
//!
//! Trivia policy (the single place it is decided):
//!
//! - Trivia before a node or token belongs to the enclosing node, so a node's range starts at its
//!   first significant token.
//! - A node never ends with trivia: `Finish` emits nothing, so trailing trivia is emitted by
//!   whatever comes next at the parent level.
//! - Trivia after the last token ends up in the root, which is the only node that may end in it.

use crate::input::TreeKind;
use crate::{Event, Input};
use chronicle_syntax::{
    GreenNode, GreenNodeData, GreenToken, GreenTokenData, Language, NodeOrToken, Sql, SyntaxKind,
};
use std::collections::HashMap;

/// How many nodes deep a tree may be for its own recursion to free or compare it: far less than a
/// thread's stack allows, and more than ordinary SQL has.
const SHALLOW: usize = 256;

/// A green tree that is freed and compared in a loop where it is deep. Rowan recurses once per
/// level of nodes, which overflows the stack of an unoptimised build at depths the parser follows.
#[derive(Debug, Clone)]
pub(crate) struct Tree {
    root: GreenNode,
    /// How many nodes lie inside one another at most.
    depth: usize,
}

impl Tree {
    /// A tree with an empty `Root` and no tokens.
    pub(crate) fn empty() -> Self {
        Self {
            root: empty_root(),
            depth: 1,
        }
    }

    pub(crate) fn root(&self) -> &GreenNode {
        &self.root
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        if self.depth <= SHALLOW {
            return;
        }
        // Each node is let go only once its children are held here, so none frees another.
        let mut held = vec![std::mem::replace(&mut self.root, empty_root())];
        while let Some(node) = held.pop() {
            held.extend(nodes(&node).map(ToOwned::to_owned));
        }
    }
}

impl PartialEq for Tree {
    fn eq(&self, other: &Self) -> bool {
        if self.depth != other.depth {
            return false;
        }
        if self.depth <= SHALLOW {
            return self.root == other.root;
        }
        let mut pairs: Vec<(&GreenNodeData, &GreenNodeData)> = vec![(&self.root, &other.root)];
        while let Some((one, two)) = pairs.pop() {
            if std::ptr::eq(one, two) {
                continue;
            }
            let same_child = |(a, b): (GreenChild<'_>, GreenChild<'_>)| match (a, b) {
                (NodeOrToken::Node(a), NodeOrToken::Node(b)) => a.kind() == b.kind(),
                (NodeOrToken::Token(a), NodeOrToken::Token(b)) => a == b,
                _ => false,
            };
            if one.kind() != two.kind()
                || one.children().len() != two.children().len()
                || !one.children().zip(two.children()).all(same_child)
            {
                return false;
            }
            pairs.extend(nodes(one).zip(nodes(two)));
        }
        true
    }
}

impl Eq for Tree {}

type GreenChild<'a> = NodeOrToken<&'a GreenNodeData, &'a GreenTokenData>;

fn nodes(node: &GreenNodeData) -> impl Iterator<Item = &GreenNodeData> {
    node.children().filter_map(NodeOrToken::into_node)
}

fn empty_root() -> GreenNode {
    GreenNode::new(Sql::kind_to_raw(SyntaxKind::Root), [])
}

/// Puts the green tree together, one token shared by all that are alike.
///
/// Rowan's `GreenNodeBuilder` also shares nodes that are alike, and pays for it with the depth: each
/// time its table grows it walks everything below every node in it.
#[derive(Default)]
struct TreeBuilder<'a> {
    /// The nodes not finished yet, outermost first, each with where its children begin.
    open: Vec<(SyntaxKind, usize)>,
    children: Vec<NodeOrToken<GreenNode, GreenToken>>,
    tokens: HashMap<(SyntaxKind, &'a str), GreenToken>,
    /// How many nodes have been open at once at most.
    deepest: usize,
}

impl<'a> TreeBuilder<'a> {
    fn start_node(&mut self, kind: SyntaxKind) {
        self.open.push((kind, self.children.len()));
        self.deepest = self.deepest.max(self.open.len());
    }

    fn token(&mut self, kind: SyntaxKind, text: &'a str) {
        let token = self
            .tokens
            .entry((kind, text))
            .or_insert_with(|| GreenToken::new(Sql::kind_to_raw(kind), text));
        self.children.push(NodeOrToken::Token(token.clone()));
    }

    fn finish_node(&mut self) {
        if let Some((kind, first)) = self.open.pop() {
            let node = GreenNode::new(Sql::kind_to_raw(kind), self.children.drain(first..));
            self.children.push(NodeOrToken::Node(node));
        }
    }

    fn finish(mut self) -> Tree {
        let root = self.children.pop().and_then(NodeOrToken::into_node);
        debug_assert!(root.is_some() && self.children.is_empty() && self.open.is_empty());
        Tree {
            root: root.unwrap_or_else(empty_root),
            depth: self.deepest,
        }
    }
}

/// Replay `events`, emitting trivia from `input` according to the policy above, into a green tree.
pub(crate) fn build_tree<'a>(events: impl IntoIterator<Item = Event>, input: &Input<'a>) -> Tree {
    let mut builder = TreeBuilder::default();
    // Next unemitted index into `input.tokens()`, and next significant token to consume.
    let mut next_token = 0_usize;
    let mut significant = 0_usize;

    let flush_trivia = |builder: &mut TreeBuilder<'a>, next_token: &mut usize, upto: usize| {
        while *next_token < upto {
            if let Some(&token) = input.tokens().get(*next_token) {
                // Only trivia is flushed: the grammar consumes every significant token, words
                // included, so no word reaches the tree here without the grammar's choice.
                let kind = match input.tree_kind(token) {
                    TreeKind::Fixed(kind) => kind,
                    TreeKind::Word => SyntaxKind::Error,
                };
                builder.token(kind, token.text());
            }
            *next_token += 1;
        }
    };

    for event in events {
        match event {
            Event::Start(kind) => {
                // The root opens before any leading trivia so that trivia lands inside it.
                if !builder.open.is_empty() {
                    flush_trivia(
                        &mut builder,
                        &mut next_token,
                        input.token_index(significant),
                    );
                }
                builder.start_node(kind);
            }
            Event::Token { kind } => {
                let index = input.token_index(significant);
                flush_trivia(&mut builder, &mut next_token, index);
                if let Some(token) = input.nth(significant) {
                    builder.token(kind, token.text());
                    significant += 1;
                    next_token = index + 1;
                } else {
                    debug_assert!(false, "parser emitted more tokens than the input has");
                }
            }
            Event::Finish => {
                if builder.open.len() == 1 {
                    flush_trivia(&mut builder, &mut next_token, input.tokens().len());
                }
                builder.finish_node();
            }
        }
    }
    builder.finish()
}
