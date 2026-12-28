//! Pairs of symbols that the front end does not name, by their order in the
//! two texts (`spec/landed/migrate/WP-862.md`).
//!
//! Such a pair is a guess. Under it the two definitions still have to be the
//! same, and what one reader alone cannot show is asked of all the compared
//! readers of the image here.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use slip_model::Digest;
use slip_model::migrate::symbols::{SymbolRole, SymbolRow};

use super::identity::{Pair, Pairs, Symbols};
use super::rest::Cover;

/// Why a reader is refused for a symbol that the front end does not name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Rule {
    /// One text has more of them than the other.
    Numbers,
    /// Another command keeps the old symbol, or its source has the new one.
    Elsewhere,
    /// Another command has no text that says whether it does.
    NoText,
    /// No compared reader shows what the symbol stands for.
    Undefined,
    /// See [`shows_only_its_name`].
    TypeName,
}

impl Rule {
    pub const ALL: [Rule; 5] =
        [Rule::Numbers, Rule::Elsewhere, Rule::NoText, Rule::Undefined, Rule::TypeName];

    /// Its name in the summary.
    pub fn name(self) -> &'static str {
        match self {
            Rule::Numbers => "unequal_numbers",
            Rule::Elsewhere => "elsewhere",
            Rule::NoText => "without_text",
            Rule::Undefined => "undefined",
            Rule::TypeName => "type_descriptor",
        }
    }

    pub(super) fn why(self) -> &'static str {
        match self {
            Rule::Numbers => "the front end has no name for the symbol",
            Rule::Elsewhere => {
                "the front end has no name for the symbol, and another command keeps it or has \
                 its new name in the source"
            }
            Rule::NoText => {
                "the front end has no name for the symbol, and nothing says whether another \
                 command keeps it"
            }
            Rule::Undefined => {
                "the front end has no name for the symbol, and nothing compared defines the symbol"
            }
            Rule::TypeName => {
                "the front end has no name for the symbol, and a type descriptor shows nothing \
                 but its own name"
            }
        }
    }
}

/// What came of the pairs by order in one image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ByOrder {
    /// The pairs of all compared readers, each counted once.
    pub pairs: u64,
    /// The readers that each rule refuses. One is counted for the reason that
    /// its answer gives.
    pub refused: BTreeMap<Rule, u64>,
    /// The readers refused by [`Rule::Undefined`] for a symbol that a line
    /// names in a form that is not read, by its directive.
    pub named_by: BTreeMap<String, u64>,
    /// The main file and the directive of the first of these.
    pub named_first: Option<String>,
    /// The entities that [`named_in_vain`] gives for the sources, each once.
    pub in_vain: u64,
    /// The commands that were asked about the pairs an answer rests on; `None`
    /// if no answer rests on one.
    pub commands: Option<Cover>,
}

/// The functions and variables of `rows` of which `text` holds no symbol. The
/// compiler wrote none, or the front end has a wrong name for it. The symbol
/// that the text has instead is then one without a name.
pub(super) fn named_in_vain(rows: &[SymbolRow], text: &Symbols<'_>) -> BTreeSet<Digest> {
    use SymbolRole as R;
    let own =
        |row: &&SymbolRow| !matches!(row.role, R::Vtable | R::Vtt | R::TypeInfo | R::TypeInfoName);
    let held = |row: &SymbolRow| {
        std::str::from_utf8(&row.symbol).is_ok_and(|symbol| text.all.contains(symbol))
    };
    let (held, not): (Vec<_>, Vec<_>) = rows.iter().filter(own).partition(|row| held(row));
    let held: BTreeSet<Digest> = held.into_iter().map(|row| row.key).collect();
    not.into_iter().map(|row| row.key).filter(|key| !held.contains(key)).collect()
}

/// Whether the contents of `symbol` say nothing but its own name, so that two
/// of them are equal under any pair: a type descriptor or the name of a type.
/// The one place that decides it.
pub(super) fn shows_only_its_name(symbol: &str) -> bool {
    let at = symbol.find("_Z").unwrap_or(0);
    symbol[at..].starts_with("_ZTI") || symbol[at..].starts_with("_ZTS")
}

/// What the commands of the database emit, for the pairs by order.
#[derive(Debug, Default)]
pub(super) struct Seen {
    /// The symbols in the sources, and whether a command keeps the symbol in
    /// its image.
    symbols: HashMap<Box<str>, bool>,
    /// The readers whose two texts are noted.
    pub compared: BTreeSet<Digest>,
    /// A command that has no text, and why.
    pub silent: Option<(String, String)>,
}

impl Seen {
    /// Notes the two texts of one reader.
    pub fn note(&mut self, reader: Digest, source: &Symbols<'_>, image: &Symbols<'_>) {
        self.compared.insert(reader);
        for &symbol in &source.all {
            self.add(symbol, image.all.contains(symbol));
        }
    }

    /// Notes a symbol in the source of a command, and whether its image keeps
    /// it.
    pub fn add(&mut self, symbol: &str, kept: bool) {
        if let Some(before) = self.symbols.get_mut(symbol) {
            *before |= kept;
        } else {
            self.symbols.insert(symbol.into(), kept);
        }
    }

    /// Whether what `symbol` becomes `now` for is one thing in all sources: no
    /// reader keeps `symbol`, and none had `now` before.
    fn allows(&self, symbol: &str, now: &str) -> bool {
        self.symbols.get(symbol) != Some(&true) && !self.symbols.contains_key(now)
    }
}

/// What the comparison of one reader leaves for the others.
#[derive(Debug)]
pub(super) struct Own {
    pub pairs: Pairs,
    /// The two texts are the same under `pairs`.
    pub equal: bool,
    /// They are compared under `pairs` and differ.
    pub differs: bool,
    /// The rule that gives the reader alone no answer.
    pub rule: Option<Rule>,
    /// [`named_in_vain`] in its source.
    pub in_vain: BTreeSet<Digest>,
}

/// Takes from the readers whose texts differ the guesses about a symbol that a
/// row of any reader pairs: what its own texts refute does not speak against a
/// row. Against another guess it does.
pub(super) fn forget_refuted(readers: &mut BTreeMap<Digest, Own>) {
    let pairs = readers.values().flat_map(|own| &own.pairs);
    let rows = pairs.filter(|(_, pair)| !pair.by_order);
    let [before, now]: [BTreeSet<String>; 2] = {
        let (before, now) = rows.map(|(a, pair)| (a.clone(), pair.now.clone())).unzip();
        [before, now]
    };
    for own in readers.values_mut().filter(|own| own.differs) {
        own.pairs
            .retain(|a, pair| !pair.by_order || !before.contains(a) && !now.contains(&pair.now));
    }
}

/// Why a reader with equal texts is refused all the same.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Guess<'a> {
    pub rule: Rule,
    pub first: &'a str,
    /// Why nobody knows what `first` emits, which is then a command.
    pub silent: Option<&'a str>,
    /// See [`Pair::named_by`], for `first` in any reader.
    pub named_by: Option<&'a str>,
    /// The entities that use a symbol of such a pair.
    pub movers: BTreeSet<Digest>,
}

/// The pairs by order that an answer rests on.
pub(super) fn relied_on(readers: &BTreeMap<Digest, Own>) -> BTreeSet<(&str, &str)> {
    let pairs = readers.values().filter(|own| own.equal).flat_map(|own| &own.pairs);
    pairs.filter(|(_, pair)| pair.by_order).map(|(a, pair)| (&**a, &*pair.now)).collect()
}

/// The readers with equal texts whose pairs by order all the readers together
/// do not confirm. One that is refused shows no other what a symbol stands
/// for.
pub(super) fn unconfirmed<'a>(
    readers: &'a BTreeMap<Digest, Own>,
    seen: &'a Seen,
) -> BTreeMap<Digest, Guess<'a>> {
    let mut out: BTreeMap<Digest, Guess<'a>> = BTreeMap::new();
    let failing = |own: &'a Own, rule, fails: &dyn Fn(&str, &Pair) -> bool| {
        let pairs = own.pairs.iter().filter(|(a, pair)| pair.by_order && fails(a, pair));
        let pairs: Vec<_> = pairs.collect();
        let first = pairs.first()?.0;
        let movers = pairs.iter().flat_map(|(_, pair)| pair.users.iter().copied()).collect();
        Some(Guess { rule, first, silent: None, named_by: None, movers })
    };
    for (id, own) in readers.iter().filter(|(_, own)| own.equal) {
        let guess = failing(own, Rule::Elsewhere, &|a, pair| !seen.allows(a, &pair.now));
        let silent = || {
            let (command, why) = seen.silent.as_ref()?;
            let all = failing(own, Rule::NoText, &|_, _| true)?;
            Some(Guess { first: command, silent: Some(why), ..all })
        };
        out.extend(guess.or_else(silent).map(|guess| (*id, guess)));
    }
    loop {
        let equal = || readers.iter().filter(|(id, own)| own.equal && !out.contains_key(*id));
        let pairs = equal().flat_map(|(_, own)| &own.pairs);
        let defined: BTreeSet<(&str, &str)> =
            pairs.filter(|(_, pair)| pair.defined).map(|(a, pair)| (&**a, &*pair.now)).collect();
        let more: Vec<_> = equal()
            .filter_map(|(id, own)| {
                let undefined = |a: &str, pair: &Pair| !defined.contains(&(a, &*pair.now));
                let guess = failing(own, Rule::Undefined, &undefined)?;
                let mut pairs = readers.values().filter_map(|own| own.pairs.get(guess.first));
                let named_by = pairs.find_map(|pair| pair.named_by.as_deref());
                Some((*id, Guess { named_by, ..guess }))
            })
            .collect();
        if more.is_empty() {
            return out;
        }
        out.extend(more);
    }
}

#[cfg(test)]
mod tests;
