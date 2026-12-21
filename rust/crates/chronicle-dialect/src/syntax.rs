//! Compiles the syntax parts of a dialect (operators, clause slots, table sources, token forms and
//! private node kinds) from a base plus a dialect's additions, validating as it goes.

use crate::dialect::{Construct, DialectError};
use crate::extension::ExtensionSlot;
use crate::hook::HookSlot;
use crate::names::{ClauseKey, LevelKey, Name, NodeName};
use crate::operator_form::{Form, Part, Symbol, Word};
use crate::operators::{
    Level, LevelPlacement, MAX_FORM_LEN, MAX_LEVELS, OpKind, Operand, Operator, OperatorTable,
    Position, SetOperators, SetPlacement,
};
use crate::spec::{
    Anchor, ClauseSlot, ClauseSpec, CoreClause, FormSlot, FormSpec, LOOKAHEAD, NodeRef, Place,
    Rule, SourceSlot, SourceSpec, Terminal, TokenForm, core_forms, core_joins, core_statements,
};
use crate::type_catalog::{TypeSpec, ansi_types};
use chronicle_syntax::SyntaxKind;
use std::collections::BTreeSet;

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
    /// Private node names; the name at index `i` has kind `SyntaxKind::CORE_END + i`.
    pub(crate) private_kinds: Vec<NodeName>,
    pub(crate) extensions: Vec<ExtensionSlot>,
    /// Statement hooks; each has its own kind, numbered after the private kinds.
    pub(crate) statement_hooks: Vec<HookSlot>,
}

/// What a builder collected, before validation.
#[derive(Debug, Clone, Default)]
pub(crate) struct SyntaxInput {
    pub(crate) token_forms: Vec<TokenForm>,
    pub(crate) level_inserts: Vec<(Level, LevelPlacement)>,
    pub(crate) operator_adds: Vec<(LevelKey, Operator)>,
    pub(crate) set_operator_adds: Vec<(Word, SetPlacement)>,
    pub(crate) types: Vec<TypeSpec>,
    pub(crate) clauses: Vec<ClauseSpec>,
    pub(crate) sources: Vec<SourceSpec>,
    pub(crate) forms: Vec<FormSpec>,
    pub(crate) joins: Vec<FormSpec>,
    pub(crate) statements: Vec<FormSpec>,
    pub(crate) extensions: Vec<ExtensionSlot>,
    pub(crate) statement_hooks: Vec<HookSlot>,
}

#[allow(
    clippy::expect_used,
    reason = "invariant: every core clause name is a snake_case literal"
)]
pub(crate) fn ansi() -> SyntaxConfig {
    SyntaxConfig {
        operators: OperatorTable::new(crate::operators::ansi_levels()),
        set_operators: SetOperators::ansi(),
        lexical: crate::ansi_lexical::lexical(),
        types: ansi_types(),
        clauses: CoreClause::ALL
            .iter()
            .enumerate()
            .map(|(index, &core)| {
                let spec = core.grammar().map(|(role, rule)| {
                    let anchor = match index.checked_sub(1).and_then(|i| CoreClause::ALL.get(i)) {
                        Some(previous) => Anchor::After((*previous).into()),
                        None => Anchor::Before(CoreClause::From.into()),
                    };
                    ClauseSpec::new(
                        Name::new(core.name()).expect("core clause names are snake_case"),
                        anchor,
                        NodeRef::Role(role),
                        rule,
                    )
                });
                let dispatch = match &spec {
                    Some(spec) => spec.rule.dispatch_keys().into_iter().collect(),
                    None => vec![
                        core.words()
                            .into_iter()
                            .take(LOOKAHEAD)
                            .map(Terminal::Word)
                            .collect(),
                    ],
                };
                ClauseSlot {
                    key: core.into(),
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
        extensions: Vec::new(),
        statement_hooks: Vec::new(),
    }
}

fn is_word_token(text: &str) -> bool {
    text.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
}

fn invalid(what: Construct, name: &str) -> DialectError {
    DialectError::InvalidName {
        what,
        name: name.to_owned(),
    }
}

/// Applies `input` on top of `base`, under the dialect's own `lexical` choices: a dialect states
/// all of its lexing and inherits none (D91). `declared` says whether this dialect declares a word
/// as a keyword (reserved or not).
pub(crate) fn compile(
    base: &SyntaxConfig,
    lexical: chronicle_lexer::LexicalConfig,
    input: SyntaxInput,
    declared: &dyn Fn(&str) -> bool,
) -> Result<SyntaxConfig, DialectError> {
    let mut config = base.clone();
    config.lexical = lexical;
    let mut private_nodes = base.private_kinds.clone();

    // Token forms.
    for form in input.token_forms {
        if config.token_forms.iter().any(|f| f.name == form.name) {
            return Err(DialectError::DuplicateName {
                what: Construct::TokenForm,
                name: form.name.to_string(),
            });
        }
        register_node(&mut private_nodes, &form.kind_name())?;
        config.token_forms.push(form);
    }
    // Each word prefix must be able to make a prefixed word without changing the common set.
    for prefix in &config.lexical.word_prefixes {
        config
            .lexical
            .check_word_prefix(prefix)
            .map_err(|conflict| DialectError::InvalidWordPrefix {
                prefix: prefix.clone(),
                conflict,
            })?;
    }
    // Each string prefix's content must be readable under its escape rule.
    for prefix in &config.lexical.string_prefixes {
        prefix
            .check()
            .map_err(|conflict| DialectError::InvalidStringPrefix {
                prefix: prefix.clone(),
                conflict,
            })?;
    }
    // A token form names a prefixed word, which the lexer makes only for a declared word prefix.
    // Inherited forms count too: a dialect states its whole lexing (D91). Prefixes are compared
    // by spelling, as the lexer reads them.
    if let Some(form) = config.token_forms.iter().find(|form| {
        !config
            .lexical
            .word_prefixes
            .iter()
            .any(|prefix| prefix.text() == form.prefix.text())
    }) {
        return Err(DialectError::UndeclaredWordPrefix {
            prefix: form.prefix.clone(),
            form: form.name.clone(),
        });
    }

    // Operator levels, then operators added to existing levels.
    for (level, placement) in input.level_inserts {
        if config.operators.position(&level.name).is_some() {
            return Err(DialectError::DuplicateName {
                what: Construct::OperatorLevel,
                name: level.name.to_string(),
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
            && spec.words.iter().all(|word| is_word_token(word.text()));
        if !valid {
            return Err(invalid(Construct::Type, &type_words(&spec)));
        }
        if config
            .types
            .iter()
            .any(|existing| existing.words == spec.words)
        {
            return Err(DialectError::DuplicateName {
                what: Construct::Type,
                name: type_words(&spec),
            });
        }
        config.types.push(spec);
    }
    for (word, placement) in input.set_operator_adds {
        if !is_word_token(word.text()) {
            return Err(invalid(Construct::SetOperator, word.text()));
        }
        if !declared(word.text()) {
            return Err(DialectError::UndeclaredWord {
                word: word.clone(),
                used_by: "a set operator".to_owned(),
            });
        }
        if config.set_operators.binding(&word).is_some() {
            return Err(DialectError::DuplicateName {
                what: Construct::SetOperator,
                name: word.text().to_owned(),
            });
        }
        let other = placement.anchor().clone();
        if config.set_operators.insert(word, &placement).is_none() {
            return Err(DialectError::UnknownSetOperator { operator: other });
        }
    }
    for (level, operator) in input.operator_adds {
        let Some(position) = config.operators.position(&level) else {
            return Err(DialectError::UnknownLevel {
                level: level.clone(),
            });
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
                    form: operator.form.clone(),
                });
            }
            // An operator can only use a symbol the dialect's lexing reads: the common set or one
            // it declares. Using another is a gap in the dialect, so it is reported, not filled in.
            let separator = match &operator.position {
                Position::Infix(Operand::Ternary { separator, .. }) => Some(separator),
                _ => None,
            };
            for symbol in operator
                .form
                .symbols()
                .chain(separator.into_iter().flat_map(|form| form.symbols()))
            {
                if !symbol.is_scanned_by_default() && !config.lexical.declares(symbol) {
                    return Err(DialectError::UndeclaredSymbol {
                        symbol: symbol.clone(),
                        used_by: format!("the operator `{}`", operator.form),
                    });
                }
            }
            if let Some(NodeRef::Private(name)) = &operator.node {
                register_node(&mut private_nodes, name)?;
            }
        }
    }

    // Select clauses, placed in order.
    for clause in input.clauses {
        if config
            .clauses
            .iter()
            .any(|slot| slot.key.as_str() == clause.name.as_str())
        {
            return Err(DialectError::DuplicateName {
                what: Construct::Clause,
                name: clause.name.to_string(),
            });
        }
        validate_construct(
            clause.name.as_str(),
            &clause.node,
            &clause.rule,
            Place::SelectClause,
            &config.token_forms,
            &config.lexical,
            declared,
            &mut private_nodes,
        )?;
        let (anchor, offset) = match &clause.anchor {
            Anchor::After(name) => (name, 1),
            Anchor::Before(name) => (name, 0),
        };
        let Some(position) = config.clauses.iter().position(|slot| &slot.key == anchor) else {
            return Err(DialectError::UnknownClause {
                clause: anchor.clone(),
            });
        };
        config.clauses.insert(
            position + offset,
            ClauseSlot {
                key: ClauseKey::Custom(clause.name.clone()),
                dispatch: clause.rule.dispatch_keys().into_iter().collect(),
                spec: Some(clause),
            },
        );
    }

    // Table sources.
    for source in input.sources {
        if config.sources.iter().any(|s| s.spec.name == source.name) {
            return Err(DialectError::DuplicateName {
                what: Construct::TableSource,
                name: source.name.to_string(),
            });
        }
        validate_construct(
            source.name.as_str(),
            &source.node,
            &source.rule,
            Place::TableSource,
            &config.token_forms,
            &config.lexical,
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
        Construct::ExpressionForm,
        Place::Expression,
        input.forms,
        &mut config.forms,
        &config.token_forms,
        &config.lexical,
        declared,
        &mut private_nodes,
    )?;
    add_forms(
        Construct::JoinForm,
        Place::Join,
        input.joins,
        &mut config.joins,
        &config.token_forms,
        &config.lexical,
        declared,
        &mut private_nodes,
    )?;
    add_forms(
        Construct::StatementForm,
        Place::Statement,
        input.statements,
        &mut config.statements,
        &config.token_forms,
        &config.lexical,
        declared,
        &mut private_nodes,
    )?;

    for extension in input.extensions {
        if config
            .extensions
            .iter()
            .any(|slot| slot.name == extension.name)
        {
            return Err(DialectError::DuplicateName {
                what: Construct::Extension,
                name: extension.name.to_string(),
            });
        }
        config.extensions.push(extension);
    }
    add_hooks(input.statement_hooks, &mut config.statement_hooks, declared)?;
    check_extensions(&config)?;
    check_dispatch(&config)?;
    config.private_kinds = private_nodes.into_iter().collect();
    allocate_hook_kinds(&mut config);
    Ok(config)
}

/// Validate `specs` and add them to `slots`, with their dispatch keys computed.
fn add_forms(
    what: Construct,
    place: Place,
    specs: Vec<FormSpec>,
    slots: &mut Vec<FormSlot>,
    token_forms: &[TokenForm],
    lexical: &chronicle_lexer::LexicalConfig,
    declared: &dyn Fn(&str) -> bool,
    private_nodes: &mut Vec<NodeName>,
) -> Result<(), DialectError> {
    for spec in specs {
        if slots.iter().any(|slot| slot.spec.name == spec.name) {
            return Err(DialectError::DuplicateName {
                what,
                name: spec.name.to_string(),
            });
        }
        validate_construct(
            spec.name.as_str(),
            &spec.node,
            &spec.rule,
            place,
            token_forms,
            lexical,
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

/// Validate `hooks` and add them to `slots`: each type once, its first words declared, and not
/// beginning like a query, which the engine would then never reach.
fn add_hooks(
    hooks: Vec<HookSlot>,
    slots: &mut Vec<HookSlot>,
    declared: &dyn Fn(&str) -> bool,
) -> Result<(), DialectError> {
    for hook in hooks {
        if slots.iter().any(|slot| slot.type_id() == hook.type_id()) {
            return Err(DialectError::DuplicateHook {
                hook: hook.name().to_owned(),
            });
        }
        for word in hook.first_words().words() {
            if !(is_word_token(word.text()) && declared(word.text())) {
                return Err(DialectError::UndeclaredWord {
                    word: word.clone(),
                    used_by: hook.name().to_owned(),
                });
            }
        }
        if let Some(first) = hook.first_words().words().first()
            && QUERY_START
                .iter()
                .any(|keyword| keyword.as_str() == first.text())
        {
            return Err(DialectError::AmbiguousForms {
                first: "query".to_owned(),
                second: hook.name().to_owned(),
                lookahead: first.text().to_owned(),
            });
        }
        slots.push(hook);
    }
    Ok(())
}

/// The words a query begins with. A statement hook beginning with one would be chosen instead.
const QUERY_START: [crate::Keyword; 2] = [crate::Keyword::Select, crate::Keyword::With];

/// Number each hook's kind after the private kinds. Numbers need not be stable across versions.
fn allocate_hook_kinds(config: &mut SyntaxConfig) {
    let first = SyntaxKind::CORE_END
        .saturating_add(u16::try_from(config.private_kinds.len()).unwrap_or(u16::MAX));
    for (index, slot) in config.statement_hooks.iter_mut().enumerate() {
        let index = u16::try_from(index).unwrap_or(u16::MAX);
        slot.set_kind(SyntaxKind::from_raw(first.saturating_add(index)));
    }
}

fn register_node(nodes: &mut Vec<NodeName>, name: &NodeName) -> Result<(), DialectError> {
    if nodes.contains(name) {
        return Err(DialectError::DuplicateName {
            what: Construct::Node,
            name: name.to_string(),
        });
    }
    nodes.push(name.clone());
    Ok(())
}

fn validate_operator(
    operator: &Operator,
    declared: &dyn Fn(&str) -> bool,
) -> Result<(), DialectError> {
    let bad = || DialectError::InvalidOperator {
        form: operator.form.clone(),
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
                            word: word.clone(),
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
    lexical: &chronicle_lexer::LexicalConfig,
    declared: &dyn Fn(&str) -> bool,
    private_nodes: &mut Vec<NodeName>,
) -> Result<(), DialectError> {
    match node {
        NodeRef::Role(role) if !role.fits(place) => {
            return Err(DialectError::RoleMisused {
                role: *role,
                construct: name.to_owned(),
            });
        }
        NodeRef::Role(_) => {}
        NodeRef::Private(node_name) => register_node(private_nodes, node_name)?,
    }
    validate_rule(name, rule, token_forms, lexical, declared, private_nodes)?;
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
    lexical: &chronicle_lexer::LexicalConfig,
    declared: &dyn Fn(&str) -> bool,
    private_nodes: &mut Vec<NodeName>,
) -> Result<(), DialectError> {
    rule.try_walk(&mut |node| match node {
        // A node inside a rule: a role must be one meant for inside a rule, a private name is
        // allocated a kind.
        Rule::Node(NodeRef::Role(role), _) if !role.fits(Place::InsideRule) => {
            Err(DialectError::RoleMisused {
                role: *role,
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
        // A rule can only match a symbol the dialect's lexing reads: the common set or one it
        // declares. Any other would build and then never match.
        Rule::List { sep: symbol, .. } | Rule::Symbol(symbol)
            if symbol_is_valid(symbol)
                && !symbol.is_scanned_by_default()
                && !lexical.declares(symbol) =>
        {
            Err(DialectError::UndeclaredSymbol {
                symbol: symbol.clone(),
                used_by: construct.to_owned(),
            })
        }
        Rule::Word(word) => {
            let upper = word.text().to_owned();
            if is_word_token(&upper) && declared(&upper) {
                Ok(())
            } else {
                Err(DialectError::UndeclaredWord {
                    word: word.clone(),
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
        _ => Ok(()),
    })
}

/// Every extension a rule names must be registered.
fn check_extensions(config: &SyntaxConfig) -> Result<(), DialectError> {
    let mut rules: Vec<&Rule> = Vec::new();
    rules.extend(
        config
            .clauses
            .iter()
            .filter_map(|slot| slot.spec.as_ref())
            .map(|clause| &clause.rule),
    );
    rules.extend(config.sources.iter().map(|slot| &slot.spec.rule));
    for slots in [&config.forms, &config.joins, &config.statements] {
        rules.extend(slots.iter().map(|slot| &slot.spec.rule));
    }
    for rule in rules {
        rule.try_walk(&mut |node| match node {
            Rule::Extension(name) if !config.extensions.iter().any(|slot| &slot.name == name) => {
                Err(DialectError::UnknownExtension {
                    name: name.to_string(),
                })
            }
            _ => Ok(()),
        })?;
    }
    Ok(())
}

/// Two forms that begin identically within the lookahead cannot be told apart, so a dialect that
/// declares both is rejected. When one form's lookahead is a strict prefix of another's (`LIMIT`
/// and `LIMIT BY`), the longer one wins, as with operators. Clauses and table sources are chosen in
/// different places, so each set only conflicts within itself.
fn check_dispatch(config: &SyntaxConfig) -> Result<(), DialectError> {
    type Forms = Vec<(String, BTreeSet<Vec<Terminal>>)>;
    // The lexer tells token forms apart by prefix spelling only, so two forms with one prefix
    // begin alike: each form is keyed by the first form declared with its prefix.
    let token_forms = &config.token_forms;
    let prefix_of = |name: &Name| {
        token_forms
            .iter()
            .find(|form| &form.name == name)
            .map(|form| form.prefix.text())
    };
    let by_prefix = |terminal: Terminal| match terminal {
        Terminal::Token(name) => {
            let prefix = prefix_of(&name);
            let first = token_forms
                .iter()
                .find(|form| Some(form.prefix.text()) == prefix);
            Terminal::Token(first.map_or(name, |form| form.name.clone()))
        }
        other => other,
    };
    // A token is described by its prefix (`@<word>`): the forms that share it are not told apart.
    let describe = |terminal: &Terminal| match terminal {
        Terminal::Token(name) => prefix_of(name).map_or_else(
            || describe_terminal(terminal),
            |prefix| format!("{prefix}<word>"),
        ),
        other => describe_terminal(other),
    };
    let register = |forms: &mut Forms,
                    name: &str,
                    keys: BTreeSet<Vec<Terminal>>|
     -> Result<(), DialectError> {
        let keys: BTreeSet<Vec<Terminal>> = keys
            .into_iter()
            .map(|key| key.into_iter().map(by_prefix).collect())
            .collect();
        if let Some((other, shared)) = forms.iter().find_map(|(other, other_keys)| {
            keys.intersection(other_keys)
                .next()
                .map(|key| (other.clone(), key.clone()))
        }) {
            return Err(DialectError::AmbiguousForms {
                first: other,
                second: name.to_owned(),
                lookahead: shared.iter().map(describe).collect::<Vec<_>>().join(" "),
            });
        }
        forms.push((name.to_owned(), keys));
        Ok(())
    };

    let mut clauses: Forms = CoreClause::ALL
        .iter()
        .map(|core| {
            let key = core
                .words()
                .into_iter()
                .take(LOOKAHEAD)
                .map(Terminal::Word)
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
        .filter(|clause| !is_core(clause.name.as_str()))
    {
        register(
            &mut clauses,
            clause.name.as_str(),
            clause.rule.dispatch_keys(),
        )?;
    }
    // Each set of forms is chosen in its own place, so it only conflicts within itself.
    for slots in [&config.forms, &config.joins] {
        let mut forms: Forms = Vec::new();
        for slot in slots {
            register(
                &mut forms,
                slot.spec.name.as_str(),
                slot.dispatch.iter().cloned().collect(),
            )?;
        }
    }
    // Statement hooks are chosen where statement forms are.
    let mut statements: Forms = Vec::new();
    for slot in &config.statements {
        register(
            &mut statements,
            slot.spec.name.as_str(),
            slot.dispatch.iter().cloned().collect(),
        )?;
    }
    for hook in &config.statement_hooks {
        register(
            &mut statements,
            hook.name(),
            hook.dispatch().iter().cloned().collect(),
        )?;
    }
    let mut sources: Forms = Vec::new();
    for source in &config.sources {
        let keys = source.dispatch.iter().cloned().collect();
        register(&mut sources, source.spec.name.as_str(), keys)?;
    }
    Ok(())
}

fn describe_terminal(terminal: &Terminal) -> String {
    match terminal {
        Terminal::Word(word) => word.text().to_owned(),
        Terminal::Symbol(symbol) => symbol.text().to_owned(),
        Terminal::Token(name) => format!("<{name}>"),
        Terminal::Literal => "<literal>".to_owned(),
    }
}

/// A symbol the grammar can use: any named one, or a custom spelling of operator characters.
fn symbol_is_valid(symbol: &Symbol) -> bool {
    match symbol {
        Symbol::Custom(text) => Symbol::custom(text).is_ok(),
        _ => true,
    }
}

/// The words of a type spelling, joined by spaces, for messages.
fn type_words(spec: &crate::type_catalog::TypeSpec) -> String {
    spec.words
        .iter()
        .map(|word| word.text())
        .collect::<Vec<_>>()
        .join(" ")
}
