//! Compiles the syntax parts of a dialect (operators, clause slots, table sources, token forms and
//! private node kinds) from a base plus a dialect's additions, validating as it goes.

use crate::dialect::DialectError;
use crate::operator_form::{Form, Part, Symbol, Word};
use crate::operators::{
    Level, LevelPlacement, MAX_FORM_LEN, MAX_LEVELS, OpKind, Operand, Operator, OperatorTable,
    Position, SetOperators, SetPlacement,
};
use crate::spec::{
    Anchor, ClauseSlot, ClauseSpec, CoreClause, FormSlot, FormSpec, LOOKAHEAD, NodeRef, Place,
    Rule, SourceSlot, SourceSpec, Terminal, TokenForm, core_forms, core_joins, core_statements,
};
use crate::type_catalog::{TypeSpec, standard_types};
use std::collections::BTreeSet;

/// The first private node kind number. Kept equal to `SyntaxKind::CORE_END` in `chronicle-syntax`;
/// the parser crate has a test that fails if the two drift.
pub const PRIVATE_KIND_BASE: u16 = 1024;

/// A dialect's compiled syntax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SyntaxConfig {
    pub(crate) operators: OperatorTable,
    pub(crate) set_operators: SetOperators,
    pub(crate) lexical: chronicle_lexer::LexicalConfig,
    pub(crate) types: Vec<TypeSpec>,
    pub(crate) clauses: Vec<ClauseSlot>,
    pub(crate) sources: Vec<SourceSlot>,
    pub(crate) forms: Vec<FormSlot>,
    pub(crate) joins: Vec<FormSlot>,
    pub(crate) statements: Vec<FormSlot>,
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
    pub(crate) set_operator_adds: Vec<(String, SetPlacement)>,
    pub(crate) brackets: Option<chronicle_lexer::BracketMode>,
    pub(crate) backslash_escapes: Option<bool>,
    pub(crate) nested_block_comments: Option<bool>,
    pub(crate) string_prefixes: Vec<String>,
    pub(crate) parameters: Option<chronicle_lexer::ParameterStyles>,
    pub(crate) types: Vec<TypeSpec>,
    pub(crate) clauses: Vec<ClauseSpec>,
    pub(crate) sources: Vec<SourceSpec>,
    pub(crate) forms: Vec<FormSpec>,
    pub(crate) joins: Vec<FormSpec>,
    pub(crate) statements: Vec<FormSpec>,
}

pub(crate) fn standard() -> SyntaxConfig {
    SyntaxConfig {
        operators: OperatorTable::new(crate::operators::standard_levels()),
        set_operators: SetOperators::standard(),
        lexical: chronicle_lexer::LexicalConfig::default(),
        types: standard_types(),
        clauses: CoreClause::ALL
            .iter()
            .enumerate()
            .map(|(index, &core)| {
                let spec = core.grammar().map(|(role, rule)| {
                    let anchor = match index.checked_sub(1).and_then(|i| CoreClause::ALL.get(i)) {
                        Some(previous) => Anchor::After(previous.name().to_owned()),
                        None => Anchor::Before(CoreClause::From.name().to_owned()),
                    };
                    ClauseSpec::new(core.name(), anchor, NodeRef::Role(role), rule)
                });
                let dispatch = match &spec {
                    Some(spec) => spec.rule.dispatch_keys().into_iter().collect(),
                    None => vec![
                        core.words()
                            .iter()
                            .take(LOOKAHEAD)
                            .map(|word| Terminal::Word(Word::other(word)))
                            .collect(),
                    ],
                };
                ClauseSlot {
                    name: core.name().to_owned(),
                    core: Some(core),
                    spec,
                    dispatch,
                }
            })
            .collect(),
        sources: Vec::new(),
        forms: core_forms()
            .into_iter()
            .map(|spec| FormSlot {
                dispatch: spec.rule.dispatch_keys().into_iter().collect(),
                spec,
            })
            .collect(),
        joins: core_joins()
            .into_iter()
            .map(|spec| FormSlot {
                dispatch: spec.rule.dispatch_keys().into_iter().collect(),
                spec,
            })
            .collect(),
        statements: core_statements()
            .into_iter()
            .map(|spec| FormSlot {
                dispatch: spec.rule.dispatch_keys().into_iter().collect(),
                spec,
            })
            .collect(),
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

fn is_symbol_text(text: &str) -> bool {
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
    if let Some(brackets) = input.brackets {
        config.lexical.brackets = brackets;
    }
    if let Some(on) = input.backslash_escapes {
        config.lexical.backslash_escapes = on;
    }
    if let Some(on) = input.nested_block_comments {
        config.lexical.nested_block_comments = on;
    }
    if let Some(parameters) = input.parameters {
        config.lexical.parameters = parameters;
    }
    for prefix in input.string_prefixes {
        if prefix.is_empty() || !prefix.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(DialectError::InvalidStringPrefix { prefix });
        }
        if !config
            .lexical
            .string_prefixes
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&prefix))
        {
            config.lexical.string_prefixes.push(prefix);
        }
    }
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
        register_node(&mut private_nodes, &form.kind_name())?;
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
    for spec in input.types {
        let valid = !spec.words.is_empty()
            && spec.words.len() <= MAX_FORM_LEN
            && spec.words.iter().all(|word| is_word_token(word));
        if !valid {
            return Err(invalid("type", &spec.words.join(" ")));
        }
        if config
            .types
            .iter()
            .any(|existing| existing.words == spec.words)
        {
            return Err(DialectError::DuplicateName {
                what: "type",
                name: spec.words.join(" "),
            });
        }
        config.types.push(spec);
    }
    for (word, placement) in input.set_operator_adds {
        if !is_word_token(&word) || word.contains(' ') {
            return Err(invalid("set operator", &word));
        }
        let upper = word.to_ascii_uppercase();
        if !declared(&upper) {
            return Err(DialectError::UndeclaredWord {
                word: upper,
                used_by: "a set operator".to_owned(),
            });
        }
        if config.set_operators.binding(&word).is_some() {
            return Err(DialectError::DuplicateName {
                what: "set operator",
                name: upper,
            });
        }
        let other = match &placement {
            SetPlacement::SameLevelAs(other)
            | SetPlacement::TighterThan(other)
            | SetPlacement::LooserThan(other) => other.clone(),
        };
        if config.set_operators.insert(&word, &placement).is_none() {
            return Err(DialectError::UnknownSetOperator { operator: other });
        }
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
            let key = (operator.kind(), operator.form.to_string());
            if !seen_operators.insert(key) {
                return Err(DialectError::DuplicateOperator {
                    form: operator.form.to_string(),
                });
            }
            // A symbol the scanner does not read by itself becomes part of the dialect's lexing.
            let separator = match &operator.position {
                Position::Infix(Operand::Ternary { separator, .. }) => Some(separator),
                _ => None,
            };
            for symbol in operator
                .form
                .symbols()
                .chain(separator.into_iter().flat_map(|form| form.symbols()))
            {
                if !symbol.is_scanned_by_default()
                    && !config
                        .lexical
                        .extra_operators
                        .iter()
                        .any(|existing| existing == symbol.text())
                {
                    config
                        .lexical
                        .extra_operators
                        .push(symbol.text().to_owned());
                }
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
                core: None,
                dispatch: clause.rule.dispatch_keys().into_iter().collect(),
                spec: Some(clause),
            },
        );
    }

    // Table sources.
    for source in input.sources {
        if !is_snake_name(&source.name) {
            return Err(invalid("table source", &source.name));
        }
        if config.sources.iter().any(|s| s.spec.name == source.name) {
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
        config.sources.push(SourceSlot {
            dispatch: source.rule.dispatch_keys().into_iter().collect(),
            spec: source,
        });
    }

    // Forms chosen by their first words: expressions, joins and statements.
    add_forms(
        "expression form",
        Place::Expression,
        input.forms,
        &mut config.forms,
        &config.token_forms,
        declared,
        &mut private_nodes,
    )?;
    add_forms(
        "join form",
        Place::Join,
        input.joins,
        &mut config.joins,
        &config.token_forms,
        declared,
        &mut private_nodes,
    )?;
    add_forms(
        "statement form",
        Place::Statement,
        input.statements,
        &mut config.statements,
        &config.token_forms,
        declared,
        &mut private_nodes,
    )?;

    check_dispatch(&config)?;
    config.private_kinds = private_nodes
        .into_iter()
        .map(String::into_boxed_str)
        .collect();
    Ok(config)
}

/// Validate `specs` and add them to `slots`, with their dispatch keys computed.
fn add_forms(
    what: &'static str,
    place: Place,
    specs: Vec<FormSpec>,
    slots: &mut Vec<FormSlot>,
    token_forms: &[TokenForm],
    declared: &dyn Fn(&str) -> bool,
    private_nodes: &mut Vec<String>,
) -> Result<(), DialectError> {
    for spec in specs {
        if !is_snake_name(&spec.name) {
            return Err(invalid(what, &spec.name));
        }
        if slots.iter().any(|slot| slot.spec.name == spec.name) {
            return Err(DialectError::DuplicateName {
                what,
                name: spec.name,
            });
        }
        validate_construct(
            &spec.name,
            &spec.node,
            &spec.rule,
            place,
            token_forms,
            declared,
            private_nodes,
        )?;
        slots.push(FormSlot {
            dispatch: spec.rule.dispatch_keys().into_iter().collect(),
            spec,
        });
    }
    Ok(())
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
        form: operator.form.to_string(),
    };
    let check = |form: &Form| -> Result<(), DialectError> {
        if form.is_empty() || form.len() > crate::operators::MAX_FORM_LEN {
            return Err(bad());
        }
        for part in form.parts() {
            match part {
                Part::Word(word) => {
                    if !is_word_token(word.text()) {
                        return Err(bad());
                    }
                    if !declared(word.text()) {
                        return Err(DialectError::UndeclaredWord {
                            word: word.text().to_owned(),
                            used_by: format!("operator `{}`", operator.form),
                        });
                    }
                }
                // A custom symbol made without `Symbol::custom` is checked here.
                Part::Symbol(Symbol::Custom(text)) if Symbol::custom(text).is_err() => {
                    return Err(bad());
                }
                Part::Symbol(_) => {}
            }
        }
        Ok(())
    };
    check(&operator.form)?;
    // A prefix operator is one token; infix and postfix operators may be several (`IS NOT NULL`).
    if operator.kind() == OpKind::Prefix && operator.form.len() != 1 {
        return Err(bad());
    }
    if let Position::Infix(Operand::Ternary { separator, .. }) = &operator.position {
        check(separator)?;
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
    validate_rule(name, rule, token_forms, declared, private_nodes)?;
    // The engine chooses a form by its first terminal, so every way a rule begins needs one.
    if rule.dispatch_keys().iter().any(Vec::is_empty) {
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
    private_nodes: &mut Vec<String>,
) -> Result<(), DialectError> {
    rule.try_walk(&mut |node| match node {
        // A node inside a rule: a role must be one meant for inside a rule, a private name is
        // allocated a kind.
        Rule::Node(NodeRef::Role(role), _) if !role.fits(Place::InsideRule) => {
            Err(DialectError::RoleMisused {
                role: role.name(),
                construct: construct.to_owned(),
            })
        }
        Rule::Node(NodeRef::Private(name), _) => register_node(private_nodes, name),
        // Each repetition must consume input, so the repeated rule must begin with a terminal.
        Rule::Many(inner) if inner.dispatch_keys().iter().any(Vec::is_empty) => {
            Err(DialectError::RuleMustStartWithTerminal {
                construct: construct.to_owned(),
            })
        }
        Rule::List { sep, .. } if !symbol_is_valid(sep) => Err(DialectError::InvalidSymbol {
            symbol: sep.text().to_owned(),
        }),
        Rule::Word(word) => {
            let upper = word.text().to_owned();
            if is_word_token(&upper) && declared(&upper) {
                Ok(())
            } else {
                Err(DialectError::UndeclaredWord {
                    word: upper,
                    used_by: construct.to_owned(),
                })
            }
        }
        Rule::Symbol(symbol) if !symbol_is_valid(symbol) => Err(DialectError::InvalidSymbol {
            symbol: symbol.text().to_owned(),
        }),
        Rule::Token(name) if !token_forms.iter().any(|form| &form.name == name) => {
            Err(DialectError::UnknownTokenForm { name: name.clone() })
        }
        Rule::Extension(name) if !is_snake_name(name) => Err(invalid("extension", name)),
        _ => Ok(()),
    })
}

/// Two forms that begin identically within the lookahead cannot be told apart, so a dialect that
/// declares both is rejected. When one form's lookahead is a strict prefix of another's (`LIMIT`
/// and `LIMIT BY`), the longer one wins, as with operators. Clauses and table sources are chosen in
/// different places, so each set only conflicts within itself.
fn check_dispatch(config: &SyntaxConfig) -> Result<(), DialectError> {
    type Forms = Vec<(String, BTreeSet<Vec<Terminal>>)>;
    fn register(
        forms: &mut Forms,
        name: &str,
        keys: BTreeSet<Vec<Terminal>>,
    ) -> Result<(), DialectError> {
        if let Some((other, shared)) = forms.iter().find_map(|(other, other_keys)| {
            keys.intersection(other_keys)
                .next()
                .map(|key| (other.clone(), key.clone()))
        }) {
            return Err(DialectError::AmbiguousForms {
                first: other,
                second: name.to_owned(),
                lookahead: shared
                    .iter()
                    .map(describe_terminal)
                    .collect::<Vec<_>>()
                    .join(" "),
            });
        }
        forms.push((name.to_owned(), keys));
        Ok(())
    }

    let mut clauses: Forms = CoreClause::ALL
        .iter()
        .map(|core| {
            let key = core
                .words()
                .iter()
                .take(LOOKAHEAD)
                .map(|word| Terminal::Word(Word::other(word)))
                .collect();
            (core.name().to_owned(), BTreeSet::from([key]))
        })
        .collect();
    // The core clauses are already registered above.
    let is_core = |name: &str| CoreClause::from_name(name).is_some();
    for clause in config
        .clauses
        .iter()
        .filter_map(|slot| slot.spec.as_ref())
        .filter(|clause| !is_core(&clause.name))
    {
        register(&mut clauses, &clause.name, clause.rule.dispatch_keys())?;
    }
    // Each set of forms is chosen in its own place, so it only conflicts within itself.
    for slots in [&config.forms, &config.joins, &config.statements] {
        let mut forms: Forms = Vec::new();
        for slot in slots {
            register(
                &mut forms,
                &slot.spec.name,
                slot.dispatch.iter().cloned().collect(),
            )?;
        }
    }
    let mut sources: Forms = Vec::new();
    for source in &config.sources {
        let keys = source.dispatch.iter().cloned().collect();
        register(&mut sources, &source.spec.name, keys)?;
    }
    Ok(())
}

fn describe_terminal(terminal: &Terminal) -> String {
    match terminal {
        Terminal::Word(word) => word.text().to_owned(),
        Terminal::Symbol(symbol) => symbol.text().to_owned(),
        Terminal::Token(name) => format!("<{name}>"),
    }
}

/// A symbol the grammar can use: any named one, or a custom spelling of operator characters.
fn symbol_is_valid(symbol: &Symbol) -> bool {
    match symbol {
        Symbol::Custom(text) => Symbol::custom(text).is_ok(),
        _ => true,
    }
}
