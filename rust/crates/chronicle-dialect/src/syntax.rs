//! Compiles the syntax parts of a dialect (operators, clause slots, table sources, token forms and
//! private node kinds) from a base plus a dialect's additions, validating as it goes.

use crate::dialect::DialectError;
use crate::operators::{Level, LevelPlacement, OpKind, Operator, OperatorTable, MAX_LEVELS};
use crate::spec::{
    dispatch_keys, Anchor, ClauseSlot, ClauseSpec, NodeRef, Place, Rule, SourceSpec, Terminal,
    TokenForm, CORE_SELECT_CLAUSES, LOOKAHEAD,
};
use std::collections::BTreeSet;

/// The first private node kind number. Kept equal to `SyntaxKind::CORE_END` in `chronicle-syntax`;
/// the parser crate has a test that fails if the two drift.
pub const PRIVATE_KIND_BASE: u16 = 1024;

/// A dialect's compiled syntax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SyntaxConfig {
    pub(crate) operators: OperatorTable,
    pub(crate) clauses: Vec<ClauseSlot>,
    pub(crate) sources: Vec<SourceSpec>,
    pub(crate) token_forms: Vec<TokenForm>,
    /// Private node names; the name at index `i` has kind `PRIVATE_KIND_BASE + i`.
    pub(crate) private_kinds: Vec<Box<str>>,
}

/// What a builder collected, before validation.
#[derive(Debug, Clone, Default)]
pub(crate) struct SyntaxInput {
    pub(crate) token_forms: Vec<TokenForm>,
    pub(crate) level_inserts: Vec<(Level, LevelPlacement)>,
    pub(crate) operator_adds: Vec<(String, Operator)>,
    pub(crate) clauses: Vec<ClauseSpec>,
    pub(crate) sources: Vec<SourceSpec>,
}

pub(crate) fn standard() -> SyntaxConfig {
    SyntaxConfig {
        operators: OperatorTable::new(crate::operators::standard_levels()),
        clauses: CORE_SELECT_CLAUSES
            .iter()
            .map(|(name, _)| ClauseSlot {
                name: (*name).to_owned(),
                spec: None,
            })
            .collect(),
        sources: Vec::new(),
        token_forms: Vec::new(),
        private_kinds: Vec::new(),
    }
}

fn is_snake_name(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn is_node_name(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        && name.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn is_symbol(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_punctuation())
}

fn is_word_token(text: &str) -> bool {
    text.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
}

fn invalid(what: &'static str, name: &str) -> DialectError {
    DialectError::InvalidName {
        what,
        name: name.to_owned(),
    }
}

/// Applies `input` on top of `base`. `declared` says whether this dialect declares a word as a
/// keyword (reserved or not).
pub(crate) fn compile(
    base: &SyntaxConfig,
    input: SyntaxInput,
    declared: &dyn Fn(&str) -> bool,
) -> Result<SyntaxConfig, DialectError> {
    let mut config = base.clone();
    let mut private_nodes = base
        .private_kinds
        .iter()
        .map(|name| name.to_string())
        .collect::<Vec<_>>();

    // Token forms.
    for form in input.token_forms {
        if !is_snake_name(&form.name) {
            return Err(invalid("token form", &form.name));
        }
        let mut chars = form.prefix.chars();
        if !matches!((chars.next(), chars.next()), (Some(ch), None) if ch.is_ascii_punctuation()) {
            return Err(DialectError::InvalidPrefix {
                prefix: form.prefix,
            });
        }
        if config.token_forms.iter().any(|f| f.name == form.name) {
            return Err(DialectError::DuplicateName {
                what: "token form",
                name: form.name,
            });
        }
        config.token_forms.push(form);
    }

    // Operator levels, then operators added to existing levels.
    for (level, placement) in input.level_inserts {
        if !is_snake_name(&level.name) {
            return Err(invalid("operator level", &level.name));
        }
        if config.operators.position(&level.name).is_some() {
            return Err(DialectError::DuplicateName {
                what: "operator level",
                name: level.name,
            });
        }
        let (anchor, offset) = match &placement {
            LevelPlacement::TighterThan(name) => (name, 1),
            LevelPlacement::LooserThan(name) => (name, 0),
        };
        let Some(position) = config.operators.position(anchor) else {
            return Err(DialectError::UnknownLevel {
                level: anchor.clone(),
            });
        };
        config
            .operators
            .levels_mut()
            .insert(position + offset, level);
    }
    for (level, operator) in input.operator_adds {
        let Some(position) = config.operators.position(&level) else {
            return Err(DialectError::UnknownLevel { level });
        };
        config.operators.levels_mut()[position]
            .operators
            .push(operator);
    }
    if config.operators.levels().len() > MAX_LEVELS {
        return Err(DialectError::TooManyLevels { max: MAX_LEVELS });
    }
    let mut seen_operators = BTreeSet::new();
    for level in config.operators.levels() {
        for operator in &level.operators {
            validate_operator(operator, declared)?;
            let key = (
                operator.kind as u8,
                operator
                    .form
                    .iter()
                    .map(|token| token.to_ascii_uppercase())
                    .collect::<Vec<_>>(),
            );
            if !seen_operators.insert(key) {
                return Err(DialectError::DuplicateOperator {
                    form: operator.form.join(" "),
                });
            }
            if let Some(NodeRef::Private(name)) = &operator.node {
                register_node(&mut private_nodes, name)?;
            }
        }
    }

    // Select clauses, placed in order.
    for clause in input.clauses {
        if !is_snake_name(&clause.name) {
            return Err(invalid("clause", &clause.name));
        }
        if config.clauses.iter().any(|slot| slot.name == clause.name) {
            return Err(DialectError::DuplicateName {
                what: "clause",
                name: clause.name,
            });
        }
        validate_construct(
            &clause.name,
            &clause.node,
            &clause.rule,
            Place::SelectClause,
            &config.token_forms,
            declared,
            &mut private_nodes,
        )?;
        let (anchor, offset) = match &clause.anchor {
            Anchor::After(name) => (name, 1),
            Anchor::Before(name) => (name, 0),
        };
        let Some(position) = config.clauses.iter().position(|slot| &slot.name == anchor) else {
            return Err(DialectError::UnknownClause {
                clause: anchor.clone(),
            });
        };
        config.clauses.insert(
            position + offset,
            ClauseSlot {
                name: clause.name.clone(),
                spec: Some(clause),
            },
        );
    }

    // Table sources.
    for source in input.sources {
        if !is_snake_name(&source.name) {
            return Err(invalid("table source", &source.name));
        }
        if config.sources.iter().any(|s| s.name == source.name) {
            return Err(DialectError::DuplicateName {
                what: "table source",
                name: source.name,
            });
        }
        validate_construct(
            &source.name,
            &source.node,
            &source.rule,
            Place::TableSource,
            &config.token_forms,
            declared,
            &mut private_nodes,
        )?;
        config.sources.push(source);
    }

    check_dispatch(&config)?;
    config.private_kinds = private_nodes
        .into_iter()
        .map(String::into_boxed_str)
        .collect();
    Ok(config)
}

fn register_node(nodes: &mut Vec<String>, name: &str) -> Result<(), DialectError> {
    if !is_node_name(name) {
        return Err(invalid("node", name));
    }
    if nodes.iter().any(|existing| existing == name) {
        return Err(DialectError::DuplicateName {
            what: "node",
            name: name.to_owned(),
        });
    }
    nodes.push(name.to_owned());
    Ok(())
}

fn validate_operator(
    operator: &Operator,
    declared: &dyn Fn(&str) -> bool,
) -> Result<(), DialectError> {
    let bad = || DialectError::InvalidOperator {
        form: operator.form.join(" "),
    };
    if operator.form.is_empty() {
        return Err(bad());
    }
    for token in &operator.form {
        if is_word_token(token) {
            let upper = token.to_ascii_uppercase();
            if !declared(&upper) {
                return Err(DialectError::UndeclaredWord {
                    word: upper,
                    used_by: format!("operator `{}`", operator.form.join(" ")),
                });
            }
        } else if !is_symbol(token) {
            return Err(bad());
        }
    }
    // A prefix or postfix operator is one token; multi-word forms are infix only.
    if operator.kind != OpKind::Infix && operator.form.len() != 1 {
        return Err(bad());
    }
    Ok(())
}

fn validate_construct(
    name: &str,
    node: &NodeRef,
    rule: &Rule,
    place: Place,
    token_forms: &[TokenForm],
    declared: &dyn Fn(&str) -> bool,
    private_nodes: &mut Vec<String>,
) -> Result<(), DialectError> {
    match node {
        NodeRef::Role(role) if !role.fits(place) => {
            return Err(DialectError::RoleMisused {
                role: role.name(),
                construct: name.to_owned(),
            });
        }
        NodeRef::Role(_) => {}
        NodeRef::Private(node_name) => register_node(private_nodes, node_name)?,
    }
    validate_rule(name, rule, token_forms, declared)?;
    // The engine chooses a form by its first terminal, so every way a rule begins needs one.
    if dispatch_keys(rule).iter().any(Vec::is_empty) {
        return Err(DialectError::RuleMustStartWithTerminal {
            construct: name.to_owned(),
        });
    }
    Ok(())
}

fn validate_rule(
    construct: &str,
    rule: &Rule,
    token_forms: &[TokenForm],
    declared: &dyn Fn(&str) -> bool,
) -> Result<(), DialectError> {
    match rule {
        Rule::Seq(rules) | Rule::OneOf(rules) => rules
            .iter()
            .try_for_each(|rule| validate_rule(construct, rule, token_forms, declared)),
        Rule::Opt(inner) => validate_rule(construct, inner, token_forms, declared),
        Rule::List { item, sep } => {
            if !is_symbol(sep) {
                return Err(DialectError::InvalidSymbol {
                    symbol: sep.clone(),
                });
            }
            validate_rule(construct, item, token_forms, declared)
        }
        Rule::Word(word) => {
            let upper = word.to_ascii_uppercase();
            if !is_word_token(&upper) || !declared(&upper) {
                return Err(DialectError::UndeclaredWord {
                    word: upper,
                    used_by: construct.to_owned(),
                });
            }
            Ok(())
        }
        Rule::Symbol(symbol) if !is_symbol(symbol) => Err(DialectError::InvalidSymbol {
            symbol: symbol.clone(),
        }),
        Rule::Token(name) if !token_forms.iter().any(|form| &form.name == name) => {
            Err(DialectError::UnknownTokenForm { name: name.clone() })
        }
        Rule::Extension(name) if !is_snake_name(name) => Err(invalid("extension", name)),
        Rule::Symbol(_) | Rule::Token(_) | Rule::Extension(_) | Rule::Core(_) => Ok(()),
    }
}

/// Two forms that begin identically within the lookahead cannot be told apart, so a dialect that
/// declares both is rejected. When one form's lookahead is a strict prefix of another's (`LIMIT`
/// and `LIMIT BY`), the longer one wins, as with operators.
fn check_dispatch(config: &SyntaxConfig) -> Result<(), DialectError> {
    let mut seen: Vec<(String, BTreeSet<Vec<Terminal>>)> = CORE_SELECT_CLAUSES
        .iter()
        .map(|(name, words)| {
            let key = words
                .iter()
                .take(LOOKAHEAD)
                .map(|word| Terminal::Word((*word).to_owned()))
                .collect();
            ((*name).to_owned(), BTreeSet::from([key]))
        })
        .collect();
    let constructs = config
        .clauses
        .iter()
        .filter_map(|slot| slot.spec.as_ref())
        .map(|clause| (&clause.name, &clause.rule))
        .chain(
            config
                .sources
                .iter()
                .map(|source| (&source.name, &source.rule)),
        );
    // Sources are a different place from clauses, so they only conflict with each other.
    let mut source_seen: Vec<(String, BTreeSet<Vec<Terminal>>)> = Vec::new();
    for (name, rule) in constructs {
        let keys = dispatch_keys(rule);
        let is_source = config.sources.iter().any(|source| &source.name == name);
        let list = if is_source {
            &mut source_seen
        } else {
            &mut seen
        };
        if let Some((other, shared)) = list.iter().find_map(|(other, other_keys)| {
            keys.intersection(other_keys)
                .next()
                .map(|key| (other.clone(), key.clone()))
        }) {
            return Err(DialectError::AmbiguousForms {
                first: other,
                second: name.clone(),
                lookahead: shared
                    .iter()
                    .map(describe_terminal)
                    .collect::<Vec<_>>()
                    .join(" "),
            });
        }
        list.push((name.clone(), keys));
    }
    Ok(())
}

fn describe_terminal(terminal: &Terminal) -> String {
    match terminal {
        Terminal::Word(text) | Terminal::Symbol(text) => text.clone(),
        Terminal::Token(name) => format!("<{name}>"),
    }
}
