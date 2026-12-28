//! Which symbol of the source is which of the image
//! (`spec/landed/migrate/WP-713.md` §2).
//!
//! A symbol is its bytes. No name is read, neither mangled nor demangled:
//! one that changed is placed by what the front end says of both sides, and one
//! that it says nothing of by its order in the texts, as a guess
//! ([`super::order`]).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use slip_model::Digest;
use slip_model::migrate::symbols::{SymbolRole, SymbolRow};

use super::asm::{self, Name, Names};
use super::order::Rule;

/// The symbols of a unit's source and image, by the keys of the source.
pub(super) type Sides<'a> = (&'a [SymbolRow], &'a [SymbolRow]);

/// One entity's symbol, by the keys of the source.
type Id<'a> = (Digest, &'a SymbolRole);

/// The rows of one side, both ways.
#[derive(Debug, Default)]
struct Rows<'a> {
    ids: BTreeMap<&'a str, BTreeSet<Id<'a>>>,
    symbols: BTreeMap<Id<'a>, BTreeSet<&'a str>>,
}

impl<'a> Rows<'a> {
    fn of(rows: &'a [SymbolRow]) -> Self {
        let mut out = Self::default();
        for row in rows {
            // What is no text stands in no text.
            let Ok(symbol) = std::str::from_utf8(&row.symbol) else { continue };
            let id = (row.key, &row.role);
            out.ids.entry(symbol).or_default().insert(id);
            out.symbols.entry(id).or_default().insert(symbol);
        }
        out
    }

    fn ids(&self, symbol: &str) -> impl Iterator<Item = &Id<'a>> {
        self.ids.get(symbol).into_iter().flatten()
    }

    /// The entity of `symbol`, if there is exactly one.
    fn id(&self, symbol: &str) -> Option<Id<'a>> {
        let mut ids = self.ids(symbol);
        ids.next().copied().filter(|_| ids.next().is_none())
    }

    /// The one symbol of `id` that is among `free`.
    fn only(&self, id: &Id<'_>, free: &BTreeSet<&'a str>) -> Option<&'a str> {
        let mut here = self.symbols.get(id)?.intersection(free);
        here.next().copied().filter(|_| here.next().is_none())
    }

    /// Whether an entity of `symbol` in `other` has names here, and this is
    /// none of them.
    fn denies(&self, symbol: &str, other: &Rows<'_>) -> bool {
        let named = |id| self.symbols.get(id).is_some_and(|names| !names.contains(symbol));
        other.ids(symbol).any(named)
    }
}

/// Why a symbol is not placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Unplaced {
    /// The bytes are on both sides, for two entities.
    TwoEntities,
    /// The front end names its entity, and not with what the other side has.
    OtherName,
    NoName,
}

impl Unplaced {
    pub fn why(self) -> &'static str {
        match self {
            Unplaced::TwoEntities => {
                "the symbol is one entity in the source and another in the image"
            }
            Unplaced::NoName => Rule::Numbers.why(),
            Unplaced::OtherName => {
                "the symbol is in one text only: the entity is gone or new, or the front end has \
                 another name for it"
            }
        }
    }
}

/// The symbols of one side's text.
#[derive(Debug, Default)]
pub(super) struct Symbols<'a> {
    pub all: BTreeSet<&'a str>,
    /// The same by their first places in the text.
    pub order: Vec<&'a str>,
    /// Those that the text defines and does not show to other files.
    pub local: BTreeSet<&'a str>,
}

impl<'a> Symbols<'a> {
    pub fn of(text: &'a str) -> Self {
        let local = asm::locals(text);
        let mut met = HashSet::new();
        let words = asm::words(text).filter(|w| w.contains("_Z"));
        let words: Vec<&str> = words.filter(|w| met.insert(*w)).collect();
        let own = |w: &&str| w.starts_with("_Z") || !w.starts_with('.') && local.contains(w);
        let (mut all, made): (BTreeSet<&str>, BTreeSet<&str>) =
            words.iter().copied().partition(own);
        // A name that the compiler makes of a symbol, like that of the section
        // of a function, follows the symbol. One without is a symbol itself.
        let alone: Vec<&str> =
            made.into_iter().filter(|w| asm::inside(w, |s| all.contains(s)).is_none()).collect();
        all.extend(alone);
        let local = all.intersection(&local).copied().collect();
        let order = words.into_iter().filter(|w| all.contains(w)).collect();
        Self { all, order, local }
    }
}

/// What a symbol of the source is in the image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Pair {
    pub now: String,
    /// A guess: the front end names neither ([`super::order`]).
    pub by_order: bool,
    /// Both texts define it.
    pub defined: bool,
    /// For a guess the entities that use the symbol.
    pub users: BTreeSet<Digest>,
    /// For a guess the units that own one of its two symbols. They pair nothing:
    /// they say what stays if the guess is refused.
    pub owners: BTreeSet<Digest>,
}

/// By the symbol of the source.
pub(crate) type Pairs = BTreeMap<String, Pair>;

#[derive(Debug, Default)]
pub(super) struct Identity {
    /// The symbols of the source as the image writes them.
    pub source: Names,
    pub image: Names,
    /// Those that changed and that other files see: before and now.
    pub pairs: Pairs,
    pub unplaced: BTreeMap<String, Unplaced>,
    /// The entities of each symbol of either side, as the image writes it. A
    /// local one that is compared by its contents has its own name here, and a
    /// copy that the compiler made of a function (`_Zf.isra.0`) is of that one.
    pub keys: BTreeMap<String, BTreeSet<Digest>>,
}

impl Identity {
    /// Whether each symbol without a place has an entity. Then a symbol that
    /// one side lacks is no question of its name: it is not there.
    pub fn only_gone(&self) -> bool {
        self.unplaced.values().all(|why| *why == Unplaced::OtherName)
    }
}

/// Places the symbols of `source` in `image`: what is the same on both sides,
/// what the rows name, and then what has no name, by its order.
pub(super) fn identity<'a>(source: &Symbols<'a>, image: &Symbols<'a>, rows: Sides<'_>) -> Identity {
    let (before, after) = (Rows::of(rows.0), Rows::of(rows.1));
    let mut out = Identity::default();
    for &symbol in source.all.intersection(&image.all) {
        if after.denies(symbol, &before) || before.denies(symbol, &after) {
            out.unplaced.insert(symbol.to_owned(), Unplaced::TwoEntities);
        }
        for names in [&mut out.source, &mut out.image] {
            names.insert(symbol.to_owned(), Name::Kept(symbol.to_owned()));
        }
    }
    let gone: BTreeSet<&str> = source.all.difference(&image.all).copied().collect();
    let new: BTreeSet<&str> = image.all.difference(&source.all).copied().collect();
    for &symbol in &gone {
        let now = before.id(symbol).and_then(|id| {
            before.only(&id, &gone)?;
            after.only(&id, &new).filter(|now| after.id(now) == Some(id))
        });
        if let Some(now) = now {
            out.source.insert(symbol.to_owned(), Name::Changed(now.to_owned()));
            out.image.insert(now.to_owned(), Name::Kept(now.to_owned()));
            if !source.local.contains(symbol) || !image.local.contains(now) {
                let pair = Pair { now: now.to_owned(), ..Pair::default() };
                out.pairs.insert(symbol.to_owned(), pair);
            }
        }
    }
    // What is left on both sides without a name, the first with the first.
    let nameless = |side: &Symbols<'a>, only: &BTreeSet<&str>, names: &Names, rows: &Rows<'_>| {
        let free =
            |s: &&str| only.contains(s) && !names.contains_key(*s) && !side.local.contains(s);
        let free = side.order.iter().copied().filter(free);
        free.filter(|s| rows.ids(s).next().is_none()).collect::<Vec<&'a str>>()
    };
    let old = nameless(source, &gone, &out.source, &before);
    let now = nameless(image, &new, &out.image, &after);
    if old.len() == now.len() {
        for (symbol, now) in old.into_iter().zip(now) {
            out.source.insert(symbol.to_owned(), Name::Changed(now.to_owned()));
            out.image.insert(now.to_owned(), Name::Kept(now.to_owned()));
            let pair = Pair { now: now.to_owned(), by_order: true, ..Pair::default() };
            out.pairs.insert(symbol.to_owned(), pair);
        }
    }
    let sides = [
        (&gone, &source.local, &before, &mut out.source),
        (&new, &image.local, &after, &mut out.image),
    ];
    for (symbols, local, rows, names) in sides {
        for &symbol in symbols {
            if names.contains_key(symbol) {
                continue;
            }
            let name = if local.contains(symbol) {
                Name::Local
            } else {
                let known = rows.ids(symbol).next().is_some();
                let why = if known { Unplaced::OtherName } else { Unplaced::NoName };
                out.unplaced.insert(symbol.to_owned(), why);
                Name::Kept(symbol.to_owned())
            };
            names.insert(symbol.to_owned(), name);
        }
    }
    for (names, rows) in [(&out.source, &before), (&out.image, &after)] {
        for (symbol, name) in names {
            let (now, of) = match name {
                Name::Kept(now) | Name::Changed(now) => (now, symbol.as_str()),
                Name::Local => {
                    let known = |s: &str| rows.ids(s).next().is_some();
                    let Some((at, end)) = asm::inside(symbol, known) else { continue };
                    (symbol, &symbol[at..end])
                }
            };
            let keys = rows.ids(of).map(|(key, _)| *key);
            out.keys.entry(now.clone()).or_default().extend(keys);
        }
    }
    out
}

/// The readers of one image whose pairs do not fit those of another: over
/// all of them one symbol of the source is one of the image, and back.
pub(super) fn conflicts<'a>(
    readers: impl IntoIterator<Item = (Digest, &'a Pairs)>,
) -> BTreeMap<Digest, &'a str> {
    type Uses<'a> = BTreeMap<&'a str, BTreeMap<&'a str, BTreeSet<Digest>>>;
    let (mut now, mut before) = (Uses::new(), Uses::new());
    for (reader, pairs) in readers {
        for (a, Pair { now: b, .. }) in pairs {
            now.entry(a).or_default().entry(b).or_default().insert(reader);
            before.entry(b).or_default().entry(a).or_default().insert(reader);
        }
    }
    let mut out = BTreeMap::new();
    for (symbol, others) in now.into_iter().chain(before) {
        if others.len() > 1 {
            for reader in others.into_values().flatten() {
                out.entry(reader).or_insert(symbol);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
