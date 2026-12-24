//! Compiles a dialect's grammar (operators, literal words, clause slots, table sources, token
//! forms, hooks and private node kinds) from a base plus a dialect's additions, validating it
//! against the dialect's words and lexing as it goes.

use super::literal_words::LiteralWords;
use super::{Construct, HexStrings, LiteralMeaning, SyntaxError};
use crate::extension::ExtensionSlot;
use crate::hook::{HookKind, HookPlace, HookSlot, HookType, SlotPlace, SyntaxHook};
use crate::names::{ClauseKey, Name, NodeName};
use crate::operator_form::{Form, Part, Symbol, Word};
use crate::operators::{
    Level, LevelPlacement, MAX_LEVELS, OpKind, Operand, Operator, OperatorTable, Position,
    SetOperators, SetPlacement,
};
use crate::spec::{
    Anchor, ClauseSlot, ClauseSpec, FormSlot, FormSpec, NodeRef, Place, Rule, Separator,
    SlotClause, SourceSlot, SourceSpec, Terminal, TokenForm, UnsupportedSpec,
};
use chronicle_syntax::SyntaxKind;
use std::collections::BTreeSet;
use std::sync::Arc;

/// A dialect's compiled grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Grammar {
    pub(crate) operators: OperatorTable,
    pub(crate) set_operators: SetOperators,
    pub(crate) literal_words: LiteralWords,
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
    /// The hooks of every place. The kinds of those that have one of their own are numbered after
    /// the private kinds.
    pub(crate) hooks: Vec<HookSlot>,
    /// How many of the hooks have a kind of their own.
    pub(crate) hook_kinds: usize,
    /// The hook types that were replaced, each with the registered type that stands in its place.
    pub(crate) replaced: Vec<(HookType, HookType)>,
    pub(crate) separators: Vec<Separator>,
    /// The constructs the dialect does not read yet, a base's first (D93).
    pub(crate) unsupported: Vec<UnsupportedSpec>,
    pub(crate) places: Places,
    pub(crate) structure: Structure,
}

/// The clauses a construct may have, in the order it must have them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SlotSet {
    pub(crate) owner: HookType,
    pub(crate) slots: Vec<ClauseSlot>,
    /// Whether the owner is a query term or the query hook: its clauses then end an alias, a table
    /// and a list inside the query.
    pub(crate) of_a_query: bool,
}

/// The hooks the engine chooses among at each place, as indexes into [`Grammar::hooks`], in the
/// order they were registered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Places {
    pub(crate) statements: Vec<usize>,
    /// Expression and prefix hooks: both begin an operand.
    pub(crate) operands: Vec<usize>,
    /// Infix and postfix hooks: both follow an operand.
    pub(crate) after_operand: Vec<usize>,
    pub(crate) table_factors: Vec<usize>,
    pub(crate) joins: Vec<usize>,
    pub(crate) query_terms: Vec<usize>,
    pub(crate) query: Option<usize>,
}

impl Places {
    fn of(hooks: &[HookSlot]) -> Self {
        let mut places = Self::default();
        for (index, slot) in hooks.iter().enumerate() {
            match slot.place() {
                HookPlace::Statement => places.statements.push(index),
                HookPlace::Expression | HookPlace::Prefix(_) => places.operands.push(index),
                HookPlace::Infix(_) | HookPlace::Postfix(_) => places.after_operand.push(index),
                HookPlace::TableFactor => places.table_factors.push(index),
                HookPlace::Join => places.joins.push(index),
                HookPlace::QueryTerm => places.query_terms.push(index),
                HookPlace::Query => places.query = Some(index),
                // A clause is chosen through its slot set.
                HookPlace::Clause { .. } => {}
            }
        }
        places
    }
}

/// The words the engine reads around constructs, each the dialect's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Structure {
    /// What can introduce an alias: `AS`.
    pub(crate) alias_word: Option<Word>,
    /// What may follow a set operator, or begin a call's arguments: `ALL`, `DISTINCT`.
    pub(crate) set_quantifiers: Vec<Word>,
    /// The set operators that only some of `set_quantifiers` may follow, each with those.
    pub(crate) operator_quantifiers: Vec<(Word, Vec<Word>)>,
    /// Whether a call may take a query in place of its arguments.
    pub(crate) query_arguments: bool,
    /// What a string with a hex prefix holds.
    pub(crate) hex_strings: HexStrings,
    /// The words a query begins with that are names where no query can begin.
    pub(crate) query_words_as_names: Vec<Word>,
    /// What names the escape character of a Unicode string or name: `UESCAPE`.
    pub(crate) unicode_escape_word: Option<Word>,
    /// Words of a query to suggest when a name is close to one.
    pub(crate) clause_words: Vec<Word>,
}

impl Grammar {
    /// No grammar at all: what a dialect that extends nothing starts from (D74).
    pub(crate) fn empty() -> Self {
        Self {
            operators: OperatorTable::new(Vec::new()),
            set_operators: SetOperators::new(Vec::new()),
            literal_words: LiteralWords::default(),
            slot_sets: Vec::new(),
            sources: Vec::new(),
            forms: Vec::new(),
            joins: Vec::new(),
            statements: Vec::new(),
            token_forms: Vec::new(),
            private_kinds: Vec::new(),
            extensions: Vec::new(),
            hooks: Vec::new(),
            hook_kinds: 0,
            replaced: Vec::new(),
            separators: Vec::new(),
            unsupported: Vec::new(),
            places: Places::default(),
            structure: Structure::default(),
        }
    }

    /// The type that stands where `hook` was registered: `hook` itself unless it was replaced.
    /// Everything that finds a hook, a clause or a slot set by a type asks this first.
    pub(crate) fn current(&self, hook: HookType) -> HookType {
        let replaced = self.replaced.iter().find(|(before, _)| *before == hook);
        replaced.map_or(hook, |(_, now)| *now)
    }

    /// `place`, beside the clause that is there now.
    fn current_place(&self, place: &SlotPlace) -> SlotPlace {
        let current = |key: &ClauseKey| match key {
            ClauseKey::Hook(clause) => {
                let hook = self.current(clause.hook());
                let slot = self.hooks.iter().find(|slot| slot.hook_type() == hook);
                slot.map_or_else(|| key.clone(), |slot| ClauseKey::Hook(slot.clause_key()))
            }
            ClauseKey::Custom(_) => key.clone(),
        };
        match place {
            SlotPlace::First => SlotPlace::First,
            SlotPlace::After(key) => SlotPlace::After(current(key)),
            SlotPlace::Before(key) => SlotPlace::Before(current(key)),
        }
    }

    /// Put `slot` at `place` among the clauses `owner` owns.
    fn insert_clause(
        &mut self,
        owner: HookType,
        slot: ClauseSlot,
        place: &SlotPlace,
    ) -> Result<(), SyntaxError> {
        let place = self.current_place(place);
        insert_slot(self.slots_of(owner), slot, &place)
    }

    /// The slots `owner` owns, for adding to: a new, empty set if it has none.
    fn slots_of(&mut self, owner: HookType) -> &mut Vec<ClauseSlot> {
        let owner = self.current(owner);
        let index = self
            .slot_sets
            .iter()
            .position(|set| set.owner == owner)
            .unwrap_or_else(|| {
                self.slot_sets.push(SlotSet {
                    owner,
                    slots: Vec::new(),
                    of_a_query: false,
                });
                self.slot_sets.len() - 1
            });
        &mut self.slot_sets[index].slots
    }

    /// Whether this grammar has any statement: a statement form, a statement hook or a query term,
    /// which is a statement by itself.
    pub(crate) fn has_statements(&self) -> bool {
        !self.statements.is_empty()
            || self
                .hooks
                .iter()
                .any(|hook| matches!(hook.place(), HookPlace::Statement | HookPlace::QueryTerm))
    }
}

/// A hook to put in the place of an inherited one. Its place is that one's.
#[derive(Debug, Clone)]
pub(crate) struct Replacement {
    replaced: HookType,
    hook_type: HookType,
    hook: Arc<dyn SyntaxHook>,
}

impl Replacement {
    pub(crate) fn new<Replaced: SyntaxHook, H: SyntaxHook>(hook: H) -> Self {
        Self {
            replaced: HookType::of::<Replaced>(),
            hook_type: HookType::of::<H>(),
            hook: Arc::new(hook),
        }
    }
}

/// What a builder collected, before validation.
#[derive(Debug, Clone, Default)]
pub(crate) struct GrammarInput {
    pub(crate) token_forms: Vec<TokenForm>,
    pub(crate) level_inserts: Vec<(Level, LevelPlacement)>,
    pub(crate) operator_adds: Vec<(Name, Operator)>,
    pub(crate) set_operator_adds: Vec<(Word, SetPlacement)>,
    pub(crate) literal_words: Vec<(Word, LiteralMeaning)>,
    pub(crate) dropped_literal_words: Vec<Word>,
    /// The clauses rules describe, each with the owner of its slot set.
    pub(crate) clauses: Vec<(HookType, ClauseSpec)>,
    pub(crate) sources: Vec<SourceSpec>,
    pub(crate) forms: Vec<FormSpec>,
    pub(crate) joins: Vec<FormSpec>,
    pub(crate) statements: Vec<FormSpec>,
    pub(crate) extensions: Vec<ExtensionSlot>,
    pub(crate) hooks: Vec<HookSlot>,
    pub(crate) replacements: Vec<Replacement>,
    pub(crate) separators: Vec<Separator>,
    pub(crate) unsupported: Vec<UnsupportedSpec>,
    pub(crate) alias_word: Option<Word>,
    pub(crate) set_quantifiers: Option<Vec<Word>>,
    pub(crate) operator_quantifiers: Vec<(Word, Vec<Word>)>,
    pub(crate) query_arguments: bool,
    pub(crate) hex_strings: Option<HexStrings>,
    pub(crate) query_words_as_names: Vec<Word>,
    pub(crate) unicode_escape_word: Option<Word>,
    pub(crate) clause_words: Option<Vec<Word>>,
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
            LevelPlacement::Loosest => {
                config.operators.levels_mut().insert(0, level);
                continue;
            }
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
        let placed = config.set_operators.insert(word, &placement);
        if let (None, Some(operator)) = (placed, placement.anchor()) {
            return Err(SyntaxError::UnknownSetOperator {
                operator: operator.clone(),
            });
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

    config
        .literal_words
        .change(input.dropped_literal_words, input.literal_words, words)?;

    config.structure.query_arguments |= input.query_arguments;
    if let Some(holds) = input.hex_strings {
        config.structure.hex_strings = holds;
    }
    let as_names = input.query_words_as_names;
    config.structure.query_words_as_names.extend(as_names);
    // First of the hooks: only an inherited one can be replaced, and what is added below is placed
    // among those that are there then.
    replace_hooks(input.replacements, &mut config, lexical, words)?;

    // The clauses rules describe, placed in order.
    for (owner, clause) in input.clauses {
        if config
            .slots_of(owner)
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
        config.insert_clause(owner, slot, &place)?;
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
    add_hooks(input.hooks, &mut config, lexical, words)?;
    check_query_words(&config)?;
    add_operator_quantifiers(&mut config, input.operator_quantifiers, words)?;
    add_separators(input.separators, &mut config.separators, lexical, declared)?;
    for spec in &input.unsupported {
        let used_by = format!("the construct `{}`, not supported yet,", spec.begins);
        for part in spec.begins.parts() {
            let terminal = match part {
                Part::Word(word) => Terminal::Word(word.clone()),
                Part::Symbol(symbol) => Terminal::Symbol(symbol.clone()),
            };
            check_terminal(&terminal, &used_by, &config.token_forms, lexical, words)?;
        }
    }
    config.unsupported.extend(input.unsupported);
    add_structure(
        &mut config.structure,
        input.alias_word,
        input.set_quantifiers,
        input.unicode_escape_word,
        input.clause_words,
        words,
    )?;
    config.places = Places::of(&config.hooks);
    mark_query_clauses(&mut config);
    check_extensions(&config)?;
    check_dispatch(&config)?;
    config.private_kinds = private_nodes.order;
    allocate_hook_kinds(&mut config)?;
    Ok(config)
}

/// Take over the words the engine reads around constructs, each of which the dialect declares. What
/// a dialect does not state stays its base's.
fn add_structure(
    structure: &mut Structure,
    alias_word: Option<Word>,
    set_quantifiers: Option<Vec<Word>>,
    unicode_escape_word: Option<Word>,
    clause_words: Option<Vec<Word>>,
    words: &chronicle_language::Words,
) -> Result<(), SyntaxError> {
    let all = [
        ("the alias word", alias_word.as_slice()),
        (
            "a set quantifier",
            set_quantifiers.as_deref().unwrap_or(&[]),
        ),
        ("the Unicode escape word", unicode_escape_word.as_slice()),
        ("a clause word", clause_words.as_deref().unwrap_or(&[])),
    ];
    for (used_by, list) in all {
        if let Some(word) = list.iter().find(|word| !words.is_declared(word.text())) {
            return Err(SyntaxError::UndeclaredWord {
                word: word.clone(),
                used_by: used_by.to_owned(),
            });
        }
    }
    structure.alias_word = alias_word.or(structure.alias_word.take());
    structure.unicode_escape_word = unicode_escape_word.or(structure.unicode_escape_word.take());
    if let Some(quantifiers) = set_quantifiers {
        structure.set_quantifiers = quantifiers;
    }
    if let Some(clause_words) = clause_words {
        structure.clause_words = clause_words;
    }
    Ok(())
}

/// Take over which quantifiers may follow a set operator: the last statement about one counts.
fn add_operator_quantifiers(
    config: &mut Grammar,
    additions: Vec<(Word, Vec<Word>)>,
    words: &chronicle_language::Words,
) -> Result<(), SyntaxError> {
    for (operator, quantifiers) in additions {
        if config.set_operators.binding(&operator).is_none() {
            return Err(SyntaxError::UnknownSetOperator { operator });
        }
        if let Some(word) = quantifiers.iter().find(|w| !words.is_declared(w.text())) {
            return Err(SyntaxError::UndeclaredWord {
                word: word.clone(),
                used_by: "a set quantifier".to_owned(),
            });
        }
        let given = &mut config.structure.operator_quantifiers;
        given.retain(|(word, _)| *word != operator);
        given.push((operator, quantifiers));
    }
    Ok(())
}

/// Fail if a word declared to be a name where no query can begin is not one a query begins with.
fn check_query_words(config: &Grammar) -> Result<(), SyntaxError> {
    let queries = || {
        config
            .hooks
            .iter()
            .filter(|hook| is_of_a_query(hook.place()))
    };
    let unknown = config
        .structure
        .query_words_as_names
        .iter()
        .find(|word| !queries().any(|hook| hook.words().any(|first| first == *word)));
    match unknown {
        Some(word) => Err(SyntaxError::NoQueryBeginsWith { word: word.clone() }),
        None => Ok(()),
    }
}

/// Note which slot sets belong to a construct of a query.
fn mark_query_clauses(config: &mut Grammar) {
    let owners: Vec<HookType> = config
        .hooks
        .iter()
        .filter(|hook| is_of_a_query(hook.place()))
        .map(HookSlot::hook_type)
        .collect();
    for set in &mut config.slot_sets {
        set.of_a_query = owners.contains(&set.owner);
    }
}

fn is_of_a_query(place: &HookPlace) -> bool {
    matches!(place, HookPlace::QueryTerm | HookPlace::Query)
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

/// Fail unless `hook` can be registered: its type is new, a core kind it names is one, its first
/// words are declared, and a query's cannot be a name.
fn check_hook(
    hook: &HookSlot,
    config: &Grammar,
    lexical: &chronicle_lexer::LexicalConfig,
    words: &chronicle_language::Words,
) -> Result<(), SyntaxError> {
    if config
        .hooks
        .iter()
        .any(|slot| slot.hook_type() == hook.hook_type())
    {
        return Err(SyntaxError::DuplicateHook {
            hook: hook.name().to_owned(),
        });
    }
    if matches!(hook.hook_kind(), HookKind::Core(kind) if kind.raw() >= SyntaxKind::CORE_END) {
        return Err(SyntaxError::NotACoreKind {
            hook: hook.name().to_owned(),
        });
    }
    for terminal in hook.dispatch().iter().flatten() {
        check_terminal(terminal, hook.name(), &config.token_forms, lexical, words)?;
    }
    if is_of_a_query(hook.place())
        && let Some(word) = hook.words().find(|word| {
            !words.is_reserved_as_name(word.text())
                && !config.structure.query_words_as_names.contains(word)
        })
    {
        return Err(SyntaxError::QueryTermNotReserved {
            hook: hook.name().to_owned(),
            word: word.clone(),
        });
    }
    Ok(())
}

/// Validate `replacements` and put each where the hook it replaces was: in the list of hooks, in
/// the slot of a clause, and as the owner of a slot set.
fn replace_hooks(
    replacements: Vec<Replacement>,
    config: &mut Grammar,
    lexical: &chronicle_lexer::LexicalConfig,
    words: &chronicle_language::Words,
) -> Result<(), SyntaxError> {
    for replacement in replacements {
        let Replacement {
            replaced,
            hook_type,
            hook,
        } = replacement;
        let before = config.current(replaced);
        let index = config
            .hooks
            .iter()
            .position(|slot| slot.hook_type() == before);
        let Some(index) = index else {
            return Err(SyntaxError::NothingToReplace {
                replaced: replaced.path().to_owned(),
                by: hook_type.path().to_owned(),
            });
        };
        let slot = HookSlot::of(hook_type, hook, config.hooks[index].place().clone());
        check_hook(&slot, config, lexical, words)?;
        for set in &mut config.slot_sets {
            if set.owner == before {
                set.owner = hook_type;
            }
            for clause in &mut set.slots {
                if matches!(&clause.clause, SlotClause::Hook(key) if key.hook() == before) {
                    clause.clause = SlotClause::Hook(slot.clause_key());
                    clause.dispatch = slot.dispatch().to_vec();
                }
            }
        }
        for (_, now) in &mut config.replaced {
            if *now == before {
                *now = hook_type;
            }
        }
        // The replacement may be a hook that was itself replaced before: it is back.
        config.replaced.retain(|(before, _)| *before != hook_type);
        config.replaced.push((before, hook_type));
        config.hooks[index] = slot;
    }
    Ok(())
}

/// Validate `hooks` and add them to the grammar, each in its place, which must be there to take it.
fn add_hooks(
    hooks: Vec<HookSlot>,
    config: &mut Grammar,
    lexical: &chronicle_lexer::LexicalConfig,
    words: &chronicle_language::Words,
) -> Result<(), SyntaxError> {
    for hook in hooks {
        let now = config.current(hook.hook_type());
        if now != hook.hook_type() {
            return Err(SyntaxError::ReplacedHook {
                hook: hook.name().to_owned(),
                by: now.name().to_owned(),
            });
        }
        check_hook(&hook, config, lexical, words)?;
        match hook.place() {
            HookPlace::Prefix(level) | HookPlace::Infix(level) | HookPlace::Postfix(level) => {
                check_level(config, level)?;
            }
            HookPlace::Clause { owner, at } => {
                let slot = ClauseSlot {
                    clause: SlotClause::Hook(hook.clause_key()),
                    dispatch: hook.dispatch().to_vec(),
                };
                config.insert_clause(*owner, slot, at)?;
            }
            HookPlace::Query => {
                if let Some(first) = config
                    .hooks
                    .iter()
                    .find(|slot| *slot.place() == HookPlace::Query)
                {
                    return Err(SyntaxError::SecondQueryHook {
                        first: first.name().to_owned(),
                        second: hook.name().to_owned(),
                    });
                }
            }
            HookPlace::Statement
            | HookPlace::Expression
            | HookPlace::QueryTerm
            | HookPlace::TableFactor
            | HookPlace::Join => {}
        }
        config.hooks.push(hook);
    }
    // Checked last, so a hook and its clauses may be registered in any order.
    match config.slot_sets.iter().find(|set| {
        !config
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

/// Fail unless the dialect can read `terminal`, one of the first words of `used_by`: a word it declares, a
/// symbol its lexing reads, or a token form it has.
fn check_terminal(
    terminal: &Terminal,
    used_by: &str,
    token_forms: &[TokenForm],
    lexical: &chronicle_lexer::LexicalConfig,
    words: &chronicle_language::Words,
) -> Result<(), SyntaxError> {
    match terminal {
        Terminal::Word(word) if !(is_word_token(word.text()) && words.is_declared(word.text())) => {
            Err(SyntaxError::UndeclaredWord {
                word: word.clone(),
                used_by: used_by.to_owned(),
            })
        }
        Terminal::Symbol(symbol) if !symbol_is_valid(symbol) => Err(SyntaxError::InvalidSymbol {
            symbol: symbol.text().to_owned(),
        }),
        Terminal::Symbol(symbol)
            if !symbol.is_scanned_by_default() && !lexical.declares(symbol) =>
        {
            Err(SyntaxError::UndeclaredSymbol {
                symbol: symbol.clone(),
                used_by: used_by.to_owned(),
            })
        }
        Terminal::Token(name) if !token_forms.iter().any(|form| &form.name == name) => {
            Err(SyntaxError::UnknownTokenForm { name: name.clone() })
        }
        Terminal::Word(_) | Terminal::Symbol(_) | Terminal::Token(_) | Terminal::Literal => Ok(()),
    }
}

fn check_level(config: &Grammar, level: &Name) -> Result<(), SyntaxError> {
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

/// How many node kinds a dialect can allocate: every `u16` at or above [`SyntaxKind::CORE_END`].
pub(crate) const MAX_DIALECT_KINDS: usize = u16::MAX as usize + 1 - SyntaxKind::CORE_END as usize;

/// Number each hook's kind after the private kinds, or fail when the private kinds and the hooks
/// together need more numbers than a kind has (R4). Numbers need not be stable across versions.
fn allocate_hook_kinds(config: &mut Grammar) -> Result<(), SyntaxError> {
    let too_many = SyntaxError::TooManyNodeKinds {
        max: MAX_DIALECT_KINDS,
    };
    let own = |slot: &&mut HookSlot| matches!(slot.hook_kind(), HookKind::Own(_));
    config.hook_kinds = config.hooks.iter_mut().filter(own).count();
    if config.private_kinds.len() + config.hook_kinds > MAX_DIALECT_KINDS {
        return Err(too_many);
    }
    for (index, slot) in config.hooks.iter_mut().filter(own).enumerate() {
        // Checked above: every number fits, so neither conversion fails.
        let raw = u16::try_from(config.private_kinds.len() + index)
            .ok()
            .and_then(|offset| SyntaxKind::CORE_END.checked_add(offset))
            .ok_or_else(|| too_many.clone())?;
        slot.set_own_kind(SyntaxKind::from_raw(raw));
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

    // Each slot set is chosen in its own construct.
    let mut query_clauses: Forms = Vec::new();
    for set in &config.slot_sets {
        let mut clauses: Forms = Vec::new();
        for slot in &set.slots {
            let name = match &slot.clause {
                SlotClause::Rule(clause) => clause.name.as_str(),
                SlotClause::Hook(clause) => clause.hook().name(),
            };
            register(&mut clauses, name, slot.dispatch.iter().cloned().collect())?;
        }
        if set.of_a_query {
            query_clauses.extend(clauses);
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
        check_first_word(hook, &query_clauses, &describe)?;
        check_first_word(hook, &set_operators, &describe)?;
    }
    // A set operator can follow the clauses of any query term.
    for hook in &config.hooks {
        if let HookPlace::Clause { owner, .. } = hook.place()
            && config
                .slot_sets
                .iter()
                .any(|set| set.owner == config.current(*owner) && set.of_a_query)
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
    let operands = with_hooks(&config.forms, is_operand)?;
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
    // A query stands as a statement and, in brackets, as an expression, and is chosen there by its
    // first word alone, so sharing that word is enough to hide one of the two.
    let mut queries: Forms = Vec::new();
    for hook in hooks_at(is_of_a_query) {
        register_hook(&mut queries, hook)?;
        check_first_word(hook, &statements, &describe)?;
    }
    for (_, keys) in &mut queries {
        // A bracket begins an expression too; what follows it tells the two apart.
        keys.retain(|key| matches!(key.first(), Some(Terminal::Word(_))));
    }
    for (name, keys) in &operands {
        let first = |key: &Vec<Terminal>| key.first().cloned();
        let shared = queries.iter().find_map(|(query, query_keys)| {
            let word = query_keys.iter().find_map(|query_key| {
                let word = first(query_key)?;
                keys.iter()
                    .any(|key| first(key).as_ref() == Some(&word))
                    .then_some(word)
            })?;
            Some((query, word))
        });
        if let Some((query, word)) = shared {
            return Err(SyntaxError::AmbiguousForms {
                first: query.clone(),
                second: name.clone(),
                lookahead: describe(&word),
            });
        }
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
    for first in hook.dispatch().iter().filter_map(|way| way.first()) {
        let shares =
            |keys: &BTreeSet<Vec<Terminal>>| keys.iter().any(|key| key.first() == Some(first));
        if let Some((other, _)) = forms.iter().find(|(_, keys)| shares(keys)) {
            return Err(SyntaxError::AmbiguousForms {
                first: other.clone(),
                second: hook.name().to_owned(),
                lookahead: describe(first),
            });
        }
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
