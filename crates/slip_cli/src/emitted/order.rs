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
use super::{Nameless, Owned};

/// Why a reader is refused for a symbol that the front end does not name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Rule {
    /// One text has more of them than the other.
    Numbers,
    /// Another compared reader keeps the old symbol, or its source has the
    /// new one.
    Elsewhere,
    /// No compared reader shows what the symbol stands for.
    Undefined,
    /// See [`shows_only_its_name`].
    TypeName,
}

impl Rule {
    pub const ALL: [Rule; 4] = [Rule::Numbers, Rule::Elsewhere, Rule::Undefined, Rule::TypeName];

    /// Its name in the summary.
    pub fn name(self) -> &'static str {
        match self {
            Rule::Numbers => "unequal_numbers",
            Rule::Elsewhere => "elsewhere",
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
    /// The entities that [`named_in_vain`] gives for the sources, each once.
    pub in_vain: u64,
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

/// The symbols in the sources of all compared readers, and whether one of
/// these keeps the symbol in its image.
#[derive(Debug, Default)]
pub(super) struct Seen(HashMap<Box<str>, bool>);

impl Seen {
    /// Notes the two texts of one reader.
    pub fn note(&mut self, source: &Symbols<'_>, image: &Symbols<'_>) {
        for &symbol in &source.all {
            let kept = image.all.contains(symbol);
            if let Some(before) = self.0.get_mut(symbol) {
                *before |= kept;
            } else {
                self.0.insert(symbol.into(), kept);
            }
        }
    }

    /// Whether what `symbol` becomes `now` for is one thing in all sources: no
    /// reader keeps `symbol`, and none had `now` before.
    fn allows(&self, symbol: &str, now: &str) -> bool {
        self.0.get(symbol) != Some(&true) && !self.0.contains_key(now)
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
    /// The entities that use a symbol of such a pair without an owner.
    pub movers: BTreeSet<Digest>,
    pub nameless: Nameless,
}

/// What a refusal for `pairs` names: the entities, and the guesses among the
/// pairs with their owners.
pub(super) fn blamed<'a>(
    pairs: impl IntoIterator<Item = (&'a String, &'a Pair)>,
) -> (BTreeSet<Digest>, Nameless) {
    let (mut movers, mut nameless) = (BTreeSet::new(), Nameless::new());
    for (symbol, pair) in pairs.into_iter().filter(|(_, pair)| pair.by_order) {
        nameless.insert(symbol.clone(), owned(&pair.owners, &pair.users, &mut movers));
    }
    (movers, nameless)
}

/// Whose a symbol without a name is: of its `owners`, and if it has none of its
/// `users`, which then are among the `movers`.
pub(super) fn owned(
    owners: &BTreeSet<Digest>,
    users: &BTreeSet<Digest>,
    movers: &mut BTreeSet<Digest>,
) -> Owned {
    if owners.is_empty() {
        movers.extend(users);
        return Owned::default();
    }
    Owned { units: owners.clone(), users: users.clone() }
}

/// The readers with equal texts whose pairs by order all the readers together
/// do not confirm. One that is refused shows no other what a symbol stands
/// for.
pub(super) fn unconfirmed<'a>(
    readers: &'a BTreeMap<Digest, Own>,
    seen: &Seen,
) -> BTreeMap<Digest, Guess<'a>> {
    let mut out: BTreeMap<Digest, Guess<'a>> = BTreeMap::new();
    let failing = |own: &'a Own, rule, fails: &dyn Fn(&str, &Pair) -> bool| {
        let pairs = own.pairs.iter().filter(|(a, pair)| pair.by_order && fails(a, pair));
        let pairs: Vec<_> = pairs.collect();
        let first = pairs.first()?.0;
        let (movers, nameless) = blamed(pairs);
        Some(Guess { rule, first, movers, nameless })
    };
    for (id, own) in readers.iter().filter(|(_, own)| own.equal) {
        let guess = failing(own, Rule::Elsewhere, &|a, pair| !seen.allows(a, &pair.now));
        out.extend(guess.map(|guess| (*id, guess)));
    }
    loop {
        let equal = || readers.iter().filter(|(id, own)| own.equal && !out.contains_key(*id));
        let pairs = equal().flat_map(|(_, own)| &own.pairs);
        let defined: BTreeSet<(&str, &str)> =
            pairs.filter(|(_, pair)| pair.defined).map(|(a, pair)| (&**a, &*pair.now)).collect();
        let more: Vec<_> = equal()
            .filter_map(|(id, own)| {
                let undefined = |a: &str, pair: &Pair| !defined.contains(&(a, &*pair.now));
                Some((*id, failing(own, Rule::Undefined, &undefined)?))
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
