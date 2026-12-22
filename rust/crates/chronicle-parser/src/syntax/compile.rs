//! Compiles a dialect's grammar (operators, clause slots, table sources, token forms, hooks and
//! private node kinds) from a base plus a dialect's additions, validating it against the dialect's
//! words and lexing as it goes.

use super::{Construct, SyntaxError};
use crate::extension::ExtensionSlot;
use crate::hook::{HookPlace, HookSlot, HookType, SlotPlace};
use crate::names::{LevelKey, Name, NodeName};
use crate::operator_form::{Form, Part, Symbol, Word};
use crate::operators::{
    Level, LevelPlacement, MAX_LEVELS, OpKind, Operand, Operator, OperatorTable, Position,
    SetOperators, SetPlacement,
};
use crate::spec::{
    Anchor, ClauseSlot, ClauseSpec, CoreClause, FormSlot, FormSpec, LOOKAHEAD, NodeRef, Place,
    Rule, Separator, SlotClause, SourceSlot, SourceSpec, Terminal, TokenForm,
};
use chronicle_syntax::SyntaxKind;
use std::collections::BTreeSet;

/// A dialect's compiled grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Grammar {
    pub(crate) operators: OperatorTable,
    pub(crate) set_operators: SetOperators,
    /// The ordered clauses of each construct that has some, keyed by the type that owns them.
    pub(crate) slot_sets: Vec<SlotSet>,
    pub(crate) sources: Vec<SourceSlot>,
    pub(crate) forms: Vec<FormSlot>,
    pub(crate) joins: Vec<FormSlot>,
    pub(crate) statements: Vec<FormSlot>,
    pub(crate) token_forms: Vec<TokenForm>,
    /// Private node names; the name at index `i` has kind `SyntaxKind::CORE_END + i`.
    pub(crate) private_kinds: Vec<NodeName>,
    pub(crate) extensions: Vec<ExtensionSlot>,
    /// The hooks of every place; each has its own kind, numbered after the private kinds.
    pub(crate) hooks: Vec<HookSlot>,
    pub(crate) separators: Vec<Separator>,
}

/// The clauses a construct may have, in the order it must have them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SlotSet {
    pub(crate) owner: HookType,
    pub(crate) slots: Vec<ClauseSlot>,
}

impl Grammar {
    /// No grammar at all: what a dialect that extends nothing starts from (D74).
    pub(crate) fn empty() -> Self {
        Self {
            operators: OperatorTable::new(Vec::new()),
            set_operators: SetOperators::new(Vec::new()),
            slot_sets: Vec::new(),
            sources: Vec::new(),
            forms: Vec::new(),
            joins: Vec::new(),
            statements: Vec::new(),
            token_forms: Vec::new(),
            private_kinds: Vec::new(),
            extensions: Vec::new(),
            hooks: Vec::new(),
            separators: Vec::new(),
        }
    }

    /// The slots `owner` owns, for adding to: a new, empty set if it has none.
    fn slots_of(&mut self, owner: HookType) -> &mut Vec<ClauseSlot> {
        let index = self
            .slot_sets
            .iter()
            .position(|set| set.owner == owner)
            .unwrap_or_else(|| {
                self.slot_sets.push(SlotSet {
                    owner,
                    slots: Vec::new(),
                });
                self.slot_sets.len() - 1
            });
        &mut self.slot_sets[index].slots
    }

    /// Whether this grammar has any statement: a statement form or a statement hook.
    pub(crate) fn has_statements(&self) -> bool {
        !self.statements.is_empty()
            || self
                .hooks
                .iter()
                .any(|hook| *hook.place() == HookPlace::Statement)
    }
}

/// What a builder collected, before validation.
#[derive(Debug, Clone, Default)]
pub(crate) struct GrammarInput {
    pub(crate) token_forms: Vec<TokenForm>,
    pub(crate) level_inserts: Vec<(Level, LevelPlacement)>,
    pub(crate) operator_adds: Vec<(LevelKey, Operator)>,
    pub(crate) set_operator_adds: Vec<(Word, SetPlacement)>,
    pub(crate) clauses: Vec<ClauseSpec>,
    pub(crate) sources: Vec<SourceSpec>,
    pub(crate) forms: Vec<FormSpec>,
    pub(crate) joins: Vec<FormSpec>,
    pub(crate) statements: Vec<FormSpec>,
    pub(crate) extensions: Vec<ExtensionSlot>,
    pub(crate) hooks: Vec<HookSlot>,
    pub(crate) separators: Vec<Separator>,
}

fn is_word_token(text: &str) -> bool {
    text.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
}

fn invalid(what: Construct, name: &str) -> SyntaxError {
    SyntaxError::InvalidName {
        what,
        name: name.to_owned(),
    }
}

/// Applies `input` on top of `base`, under the dialect's own `lexical` choices and `words`: a
/// dialect states all of its lexing and inherits none (D91), and its grammar uses only words it
/// declares.
pub(crate) fn compile(
    base: &Grammar,
    lexical: &chronicle_lexer::LexicalConfig,
    words: &chronicle_language::Words,
    input: GrammarInput,
) -> Result<Grammar, SyntaxError> {
    let declared = &|word: &str| words.is_declared(word);
    let mut config = base.clone();
    let mut private_nodes = PrivateNodes::new(&base.private_kinds);

    // Token forms.
    for form in input.token_forms {
        if config.token_forms.iter().any(|f| f.name == form.name) {
            return Err(SyntaxError::DuplicateName {
                what: Construct::TokenForm,
                name: form.name.to_string(),
            });
        }
        register_node(&mut private_nodes, &form.kind_name())?;
        config.token_forms.push(form);
    }
    // The lexing must be readable as declared; the lexer checks its own configuration.
    lexical.check()?;
    // A token form names a prefixed word, which the lexer makes only for a declared word prefix.
    // Inherited forms count too: a dialect states its whole lexing (D91). Prefixes are compared
    // by spelling, as the lexer reads them.
    if let Some(form) = config.token_forms.iter().find(|form| {
        !lexical
            .word_prefixes
            .iter()
            .any(|prefix| prefix.text() == form.prefix.text())
    }) {
        return Err(SyntaxError::UndeclaredWordPrefix {
            prefix: form.prefix.clone(),
            form: form.name.clone(),
        });
    }

    // Operator levels, then operators added to existing levels.
    for (level, placement) in input.level_inserts {
        if config.operators.position(&level.name).is_some() {
            return Err(SyntaxError::DuplicateName {
                what: Construct::OperatorLevel,
                name: level.name.to_string(),
            });
        }
        let (anchor, offset) = match &placement {
            LevelPlacement::TighterThan(name) => (name, 1),
            LevelPlacement::LooserThan(name) => (name, 0),
        };
        let Some(position) = config.operators.position(anchor) else {
            return Err(SyntaxError::UnknownLevel {
                level: anchor.clone(),
            });
        };
        config
            .operators
            .levels_mut()
            .insert(position + offset, level);
    }
    for (word, placement) in input.set_operator_adds {
        if !is_word_token(word.text()) {
            return Err(invalid(Construct::SetOperator, word.text()));
        }
        if !declared(word.text()) {
            return Err(SyntaxError::UndeclaredWord {
                word: word.clone(),
                used_by: "a set operator".to_owned(),
            });
        }
        if config.set_operators.binding(&word).is_some() {
            return Err(SyntaxError::DuplicateName {
                what: Construct::SetOperator,
                name: word.text().to_owned(),
            });
        }
        let other = placement.anchor().clone();
        if config.set_operators.insert(word, &placement).is_none() {
            return Err(SyntaxError::UnknownSetOperator { operator: other });
        }
    }
    for (level, operator) in input.operator_adds {
        let Some(position) = config.operators.position(&level) else {
            return Err(SyntaxError::UnknownLevel {
                level: level.clone(),
            });
        };
        config.operators.levels_mut()[position]
            .operators
            .push(operator);
    }
    if config.operators.levels().len() > MAX_LEVELS {
        return Err(SyntaxError::TooManyLevels { max: MAX_LEVELS });
    }
    let mut seen_operators = BTreeSet::new();
    for level in config.operators.levels() {
        for operator in &level.operators {
            validate_operator(operator, declared)?;
            let key = (operator.kind(), operator.form.to_string());
            if !seen_operators.insert(key) {
                return Err(SyntaxError::DuplicateOperator {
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
                if !symbol.is_scanned_by_default() && !lexical.declares(symbol) {
                    return Err(SyntaxError::UndeclaredSymbol {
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
        let select = HookType::of::<crate::ansi::Select>();
        if config
            .slots_of(select)
            .iter()
            .any(|slot| slot.key().as_str() == clause.name.as_str())
        {
            return Err(SyntaxError::DuplicateName {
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
            lexical,
            declared,
            &mut private_nodes,
        )?;
        let place = match &clause.anchor {
            Anchor::After(key) => SlotPlace::After(key.clone()),
            Anchor::Before(key) => SlotPlace::Before(key.clone()),
        };
        let slot = ClauseSlot {
            dispatch: clause.rule.dispatch_keys().into_iter().collect(),
            clause: SlotClause::Rule(clause),
        };
        insert_slot(config.slots_of(select), slot, &place)?;
    }

    // Table sources.
    for source in input.sources {
        if config.sources.iter().any(|s| s.spec.name == source.name) {
            return Err(SyntaxError::DuplicateName {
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
            lexical,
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
        lexical,
        declared,
        &mut private_nodes,
    )?;
    add_forms(
        Construct::JoinForm,
        Place::Join,
        input.joins,
        &mut config.joins,
        &config.token_forms,
        lexical,
        declared,
        &mut private_nodes,
    )?;
    add_forms(
        Construct::StatementForm,
        Place::Statement,
        input.statements,
        &mut config.statements,
        &config.token_forms,
        lexical,
        declared,
        &mut private_nodes,
    )?;

    for extension in input.extensions {
        if config
            .extensions
            .iter()
            .any(|slot| slot.name == extension.name)
        {
            return Err(SyntaxError::DuplicateName {
                what: Construct::Extension,
                name: extension.name.to_string(),
            });
        }
        config.extensions.push(extension);
    }
    add_hooks(input.hooks, &mut config, words)?;
    add_separators(input.separators, &mut config.separators, lexical, declared)?;
    check_extensions(&config)?;
    check_dispatch(&config)?;
    config.private_kinds = private_nodes.order;
    allocate_hook_kinds(&mut config)?;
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
    private_nodes: &mut PrivateNodes,
) -> Result<(), SyntaxError> {
    for spec in specs {
        if slots.iter().any(|slot| slot.spec.name == spec.name) {
            return Err(SyntaxError::DuplicateName {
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

/// Put `slot` at `place` among `slots`.
fn insert_slot(
    slots: &mut Vec<ClauseSlot>,
    slot: ClauseSlot,
    place: &SlotPlace,
) -> Result<(), SyntaxError> {
    let (key, offset) = match place {
        SlotPlace::First => {
            slots.insert(0, slot);
            return Ok(());
        }
        SlotPlace::After(key) => (key, 1),
        SlotPlace::Before(key) => (key, 0),
    };
    let Some(position) = slots.iter().position(|slot| slot.key() == *key) else {
        return Err(SyntaxError::UnknownClause {
            clause: key.clone(),
        });
    };
    slots.insert(position + offset, slot);
    Ok(())
}

/// Validate `hooks` and add them to the grammar: each type once, its first words declared, its
/// place there to take it, and not beginning like a query where that would hide one of the two.
fn add_hooks(
    hooks: Vec<HookSlot>,
    config: &mut Grammar,
    words: &chronicle_language::Words,
) -> Result<(), SyntaxError> {
    let declared = |word: &str| words.is_declared(word);
    for hook in hooks {
        if config
            .hooks
            .iter()
            .any(|slot| slot.hook_type() == hook.hook_type())
        {
            return Err(SyntaxError::DuplicateHook {
                hook: hook.name().to_owned(),
            });
        }
        for word in hook.first_words().words() {
            if !(is_word_token(word.text()) && declared(word.text())) {
                return Err(SyntaxError::UndeclaredWord {
                    word: word.clone(),
                    used_by: hook.name().to_owned(),
                });
            }
        }
        if let (HookPlace::QueryTerm, Some(word)) =
            (hook.place(), hook.first_words().words().first())
            && !words.is_reserved_as_name(word.text())
        {
            return Err(SyntaxError::QueryTermNotReserved {
                hook: hook.name().to_owned(),
                word: word.clone(),
            });
        }
        match hook.place() {
            HookPlace::Statement | HookPlace::Expression | HookPlace::QueryTerm => {
                check_not_a_query(&hook)?;
            }
            HookPlace::Prefix(level) => {
                check_not_a_query(&hook)?;
                check_level(config, level)?;
            }
            HookPlace::Infix(level) | HookPlace::Postfix(level) => check_level(config, level)?,
            HookPlace::Clause { owner, at } => {
                let slot = ClauseSlot {
                    clause: SlotClause::Hook(hook.clause_key()),
                    dispatch: hook.dispatch().to_vec(),
                };
                insert_slot(config.slots_of(*owner), slot, at)?;
            }
            HookPlace::TableFactor | HookPlace::Join => {}
        }
        config.hooks.push(hook);
    }
    // Checked last, so a hook and its clauses may be registered in any order.
    let select = HookType::of::<crate::ansi::Select>();
    match config.slot_sets.iter().find(|set| {
        set.owner != select
            && !config
                .hooks
                .iter()
                .any(|slot| slot.hook_type() == set.owner)
    }) {
        Some(set) => Err(SyntaxError::UnknownSlotOwner {
            owner: set.owner.name().to_owned(),
        }),
        None => Ok(()),
    }
}

/// The words the core grammar's queries begin with. A hook beginning with one, chosen where a
/// query can stand, would hide every query or never be reached.
fn check_not_a_query(hook: &HookSlot) -> Result<(), SyntaxError> {
    match hook.first_words().words().first() {
        Some(first)
            if QUERY_START
                .iter()
                .any(|keyword| keyword.as_str() == first.text()) =>
        {
            Err(SyntaxError::AmbiguousForms {
                first: "query".to_owned(),
                second: hook.name().to_owned(),
                lookahead: first.text().to_owned(),
            })
        }
        _ => Ok(()),
    }
}

fn check_level(config: &Grammar, level: &LevelKey) -> Result<(), SyntaxError> {
    match config.operators.position(level) {
        Some(_) => Ok(()),
        None => Err(SyntaxError::UnknownLevel {
            level: level.clone(),
        }),
    }
}

/// Validate `additions` and add them to `separators`: a symbol the lexing reads, a word the dialect
/// declares, each once.
fn add_separators(
    additions: Vec<Separator>,
    separators: &mut Vec<Separator>,
    lexical: &chronicle_lexer::LexicalConfig,
    declared: &dyn Fn(&str) -> bool,
) -> Result<(), SyntaxError> {
    for separator in additions {
        match &separator {
            Separator::Terminator(symbol) if !symbol_is_valid(symbol) => {
                return Err(SyntaxError::InvalidSymbol {
                    symbol: symbol.text().to_owned(),
                });
            }
            Separator::Terminator(symbol)
                if !symbol.is_scanned_by_default() && !lexical.declares(symbol) =>
            {
                return Err(SyntaxError::UndeclaredSymbol {
                    symbol: symbol.clone(),
                    used_by: "a statement terminator".to_owned(),
                });
            }
            Separator::BatchLine(word)
                if !(is_word_token(word.text()) && declared(word.text())) =>
            {
                return Err(SyntaxError::UndeclaredWord {
                    word: word.clone(),
                    used_by: "a batch separator".to_owned(),
                });
            }
            Separator::Terminator(_) | Separator::BatchLine(_) => {}
        }
        if separators.contains(&separator) {
            return Err(SyntaxError::DuplicateName {
                what: Construct::Separator,
                name: separator.text().to_owned(),
            });
        }
        separators.push(separator);
    }
    Ok(())
}

/// The words a query begins with.
const QUERY_START: [crate::keywords::Keyword; 2] = [
    crate::keywords::Keyword::Select,
    crate::keywords::Keyword::With,
];

/// How many node kinds a dialect can allocate: every `u16` at or above [`SyntaxKind::CORE_END`].
pub(crate) const MAX_DIALECT_KINDS: usize = u16::MAX as usize + 1 - SyntaxKind::CORE_END as usize;

/// Number each hook's kind after the private kinds, or fail when the private kinds and the hooks
/// together need more numbers than a kind has (R4). Numbers need not be stable across versions.
fn allocate_hook_kinds(config: &mut Grammar) -> Result<(), SyntaxError> {
    let too_many = SyntaxError::TooManyNodeKinds {
        max: MAX_DIALECT_KINDS,
    };
    if config.private_kinds.len() + config.hooks.len() > MAX_DIALECT_KINDS {
        return Err(too_many);
    }
    for (index, slot) in config.hooks.iter_mut().enumerate() {
        // Checked above: every number fits, so neither conversion fails.
        let raw = u16::try_from(config.private_kinds.len() + index)
            .ok()
            .and_then(|offset| SyntaxKind::CORE_END.checked_add(offset))
            .ok_or_else(|| too_many.clone())?;
        slot.set_kind(SyntaxKind::from_raw(raw));
    }
    Ok(())
}

/// The private node names declared so far, in the order their kinds are numbered, with a set
/// to find a duplicate without scanning them all.
struct PrivateNodes {
    order: Vec<NodeName>,
    seen: std::collections::HashSet<NodeName>,
}

impl PrivateNodes {
    fn new(base: &[NodeName]) -> Self {
        Self {
            order: base.to_vec(),
            seen: base.iter().cloned().collect(),
        }
    }
}

fn register_node(nodes: &mut PrivateNodes, name: &NodeName) -> Result<(), SyntaxError> {
    if !nodes.seen.insert(name.clone()) {
        return Err(SyntaxError::DuplicateName {
            what: Construct::Node,
            name: name.to_string(),
        });
    }
    nodes.order.push(name.clone());
    Ok(())
}

fn validate_operator(
    operator: &Operator,
    declared: &dyn Fn(&str) -> bool,
) -> Result<(), SyntaxError> {
    let bad = || SyntaxError::InvalidOperator {
        form: operator.form.clone(),
    };
    let check = |form: &Form| -> Result<(), SyntaxError> {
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
                        return Err(SyntaxError::UndeclaredWord {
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
    private_nodes: &mut PrivateNodes,
) -> Result<(), SyntaxError> {
    match node {
        NodeRef::Role(role) if !role.fits(place) => {
            return Err(SyntaxError::RoleMisused {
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
        return Err(SyntaxError::RuleMustStartWithTerminal {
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
    private_nodes: &mut PrivateNodes,
) -> Result<(), SyntaxError> {
    rule.try_walk(&mut |node| match node {
        // A node inside a rule: a role must be one meant for inside a rule, a private name is
        // allocated a kind.
        Rule::Node(NodeRef::Role(role), _) if !role.fits(Place::InsideRule) => {
            Err(SyntaxError::RoleMisused {
                role: *role,
                construct: construct.to_owned(),
            })
        }
        Rule::Node(NodeRef::Private(name), _) => register_node(private_nodes, name),
        // Each repetition must consume input, so the repeated rule must begin with a terminal.
        Rule::Many(inner) if inner.dispatch_keys().iter().any(Vec::is_empty) => {
            Err(SyntaxError::RuleMustStartWithTerminal {
                construct: construct.to_owned(),
            })
        }
        Rule::List { sep, .. } if !symbol_is_valid(sep) => Err(SyntaxError::InvalidSymbol {
            symbol: sep.text().to_owned(),
        }),
        // A rule can only match a symbol the dialect's lexing reads: the common set or one it
        // declares. Any other would build and then never match.
        Rule::List { sep: symbol, .. } | Rule::Symbol(symbol)
            if symbol_is_valid(symbol)
                && !symbol.is_scanned_by_default()
                && !lexical.declares(symbol) =>
        {
            Err(SyntaxError::UndeclaredSymbol {
                symbol: symbol.clone(),
                used_by: construct.to_owned(),
            })
        }
        Rule::Word(word) => {
            let upper = word.text().to_owned();
            if is_word_token(&upper) && declared(&upper) {
                Ok(())
            } else {
                Err(SyntaxError::UndeclaredWord {
                    word: word.clone(),
                    used_by: construct.to_owned(),
                })
            }
        }
        Rule::Symbol(symbol) if !symbol_is_valid(symbol) => Err(SyntaxError::InvalidSymbol {
            symbol: symbol.text().to_owned(),
        }),
        Rule::Token(name) if !token_forms.iter().any(|form| &form.name == name) => {
            Err(SyntaxError::UnknownTokenForm { name: name.clone() })
        }
        _ => Ok(()),
    })
}

/// Every extension a rule names must be registered.
fn check_extensions(config: &Grammar) -> Result<(), SyntaxError> {
    let mut rules: Vec<&Rule> = Vec::new();
    rules.extend(
        config
            .slot_sets
            .iter()
            .flat_map(|set| &set.slots)
            .filter_map(ClauseSlot::spec)
            .map(|clause| &clause.rule),
    );
    rules.extend(config.sources.iter().map(|slot| &slot.spec.rule));
    for slots in [&config.forms, &config.joins, &config.statements] {
        rules.extend(slots.iter().map(|slot| &slot.spec.rule));
    }
    for rule in rules {
        rule.try_walk(&mut |node| match node {
            Rule::Extension(name) if !config.extensions.iter().any(|slot| &slot.name == name) => {
                Err(SyntaxError::UnknownExtension {
                    name: name.to_string(),
                })
            }
            _ => Ok(()),
        })?;
    }
    Ok(())
}

/// The forms chosen in one place, by name, each with the ways it can begin.
type Forms = Vec<(String, BTreeSet<Vec<Terminal>>)>;

/// Two forms that begin identically within the lookahead cannot be told apart, so a dialect that
/// declares both is rejected. When one form's lookahead is a strict prefix of another's (`LIMIT`
/// and `LIMIT BY`), the longer one wins, as with operators. Clauses and table sources are chosen in
/// different places, so each set only conflicts within itself.
fn check_dispatch(config: &Grammar) -> Result<(), SyntaxError> {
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
    let register =
        |forms: &mut Forms, name: &str, keys: BTreeSet<Vec<Terminal>>| -> Result<(), SyntaxError> {
            let keys: BTreeSet<Vec<Terminal>> = keys
                .into_iter()
                .map(|key| key.into_iter().map(by_prefix).collect())
                .collect();
            if let Some((other, shared)) = forms.iter().find_map(|(other, other_keys)| {
                keys.intersection(other_keys)
                    .next()
                    .map(|key| (other.clone(), key.clone()))
            }) {
                return Err(SyntaxError::AmbiguousForms {
                    first: other,
                    second: name.to_owned(),
                    lookahead: shared.iter().map(describe).collect::<Vec<_>>().join(" "),
                });
            }
            forms.push((name.to_owned(), keys));
            Ok(())
        };

    let hooks_at = |chosen: fn(&HookPlace) -> bool| {
        config.hooks.iter().filter(move |hook| chosen(hook.place()))
    };
    let register_hook = |forms: &mut Forms, hook: &HookSlot| {
        register(
            forms,
            hook.name(),
            hook.dispatch().iter().cloned().collect(),
        )
    };
    let operators = |kinds: &[OpKind]| -> Forms {
        config
            .operators
            .levels()
            .iter()
            .flat_map(|level| &level.operators)
            .filter(|operator| kinds.contains(&operator.kind()))
            .map(|operator| {
                let key = operator.form.parts().iter().map(|part| match part {
                    Part::Word(word) => Terminal::Word(word.clone()),
                    Part::Symbol(symbol) => Terminal::Symbol(symbol.clone()),
                });
                (operator.form.to_string(), BTreeSet::from([key.collect()]))
            })
            .collect()
    };

    // Each slot set is chosen in its own construct. SELECT's holds the core clauses.
    let mut select_clauses: Forms = Vec::new();
    for set in &config.slot_sets {
        let mut clauses: Forms = if set.owner == HookType::of::<crate::ansi::Select>() {
            core_clauses()
        } else {
            Vec::new()
        };
        for slot in &set.slots {
            match &slot.clause {
                SlotClause::From => {}
                // The core clauses are already registered above.
                SlotClause::Rule(clause)
                    if CoreClause::from_name(clause.name.as_str()).is_some() => {}
                SlotClause::Rule(clause) => register(
                    &mut clauses,
                    clause.name.as_str(),
                    clause.rule.dispatch_keys(),
                )?,
                SlotClause::Hook(clause) => register(
                    &mut clauses,
                    clause.hook().name(),
                    slot.dispatch.iter().cloned().collect(),
                )?,
            }
        }
        if set.owner == HookType::of::<crate::ansi::Select>() {
            select_clauses = clauses;
        }
    }
    // After a table comes a join, a clause or a set operator, each chosen by its first word: a hook
    // that shares it with another of these would take the word over.
    let set_operators: Forms = config
        .set_operators
        .words()
        .map(|word| {
            let key = vec![Terminal::Word(word.clone())];
            (word.text().to_owned(), BTreeSet::from([key]))
        })
        .collect();
    for hook in hooks_at(|place| *place == HookPlace::Join) {
        check_first_word(hook, &select_clauses, &describe)?;
        check_first_word(hook, &set_operators, &describe)?;
    }
    // A set operator can follow the clauses of any query term, `SELECT` or a dialect's.
    let select = HookType::of::<crate::ansi::Select>();
    for hook in hooks_at(|place| matches!(place, HookPlace::Clause { .. })) {
        if let HookPlace::Clause { owner, .. } = hook.place()
            && (*owner == select
                || hooks_at(|place| *place == HookPlace::QueryTerm)
                    .any(|term| term.hook_type() == *owner))
        {
            check_first_word(hook, &set_operators, &describe)?;
        }
    }
    // Each set of forms is chosen in its own place, so it only conflicts within itself, hooks
    // with the forms of their place.
    let with_hooks = |slots: &[FormSlot], chosen: fn(&HookPlace) -> bool| {
        let mut forms: Forms = Vec::new();
        for slot in slots {
            register(
                &mut forms,
                slot.spec.name.as_str(),
                slot.dispatch.iter().cloned().collect(),
            )?;
        }
        for hook in hooks_at(chosen) {
            register_hook(&mut forms, hook)?;
        }
        Ok::<Forms, SyntaxError>(forms)
    };
    let is_operand =
        |place: &HookPlace| matches!(place, HookPlace::Expression | HookPlace::Prefix(_));
    let mut operands = with_hooks(&config.forms, is_operand)?;
    with_hooks(&config.joins, |place| *place == HookPlace::Join)?;
    let statements = with_hooks(&config.statements, |place| *place == HookPlace::Statement)?;
    let mut sources: Forms = Vec::new();
    for source in &config.sources {
        let keys = source.dispatch.iter().cloned().collect();
        register(&mut sources, source.spec.name.as_str(), keys)?;
    }
    for hook in hooks_at(|place| *place == HookPlace::TableFactor) {
        register_hook(&mut sources, hook)?;
    }
    // A hook is also chosen where an operator of the table is.
    let mut prefixes = operators(&[OpKind::Prefix]);
    for hook in hooks_at(is_operand) {
        register_hook(&mut prefixes, hook)?;
    }
    let mut after_operand = operators(&[OpKind::Infix, OpKind::Postfix]);
    for hook in hooks_at(|place| matches!(place, HookPlace::Infix(_) | HookPlace::Postfix(_))) {
        register_hook(&mut after_operand, hook)?;
    }
    // A query term stands as a statement and, in parentheses, as an expression. A statement is
    // chosen by its first word alone, so sharing that word is enough to hide the query.
    let mut terms: Forms = Vec::new();
    for hook in hooks_at(|place| *place == HookPlace::QueryTerm) {
        register_hook(&mut terms, hook)?;
        check_first_word(hook, &statements, &describe)?;
        register_hook(&mut operands, hook)?;
    }
    Ok(())
}

/// Fails if `hook` shares its first word with one of `forms`, which are chosen by that word alone
/// where the hook could stand.
fn check_first_word(
    hook: &HookSlot,
    forms: &Forms,
    describe: &dyn Fn(&Terminal) -> String,
) -> Result<(), SyntaxError> {
    let first = hook.first_words().terminals().into_iter().next();
    match forms
        .iter()
        .find(|(_, keys)| keys.iter().any(|key| key.first() == first.as_ref()))
    {
        Some((other, _)) => Err(SyntaxError::AmbiguousForms {
            first: other.clone(),
            second: hook.name().to_owned(),
            lookahead: first.iter().map(describe).collect(),
        }),
        None => Ok(()),
    }
}

/// The core clauses, each with the words it begins with.
fn core_clauses() -> Forms {
    CoreClause::ALL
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
        .collect()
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
