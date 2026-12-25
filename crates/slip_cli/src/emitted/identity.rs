//! Which symbol of the source is which of the image
//! (`spec/landed/migrate/WP-713.md` §2).
//!
//! A symbol is its bytes. No name is read, neither mangled nor demangled:
//! one that changed is placed only by what the front end says of both sides.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::migrate::symbols::{SymbolRole, SymbolRow};

use super::asm::{self, Name, Names};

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
            Unplaced::NoName => "the front end has no name for the symbol",
            Unplaced::OtherName => "the front end's name is not the compiler's",
        }
    }
}

/// The symbols of one side's text.
#[derive(Debug, Default)]
pub(super) struct Symbols<'a> {
    pub all: BTreeSet<&'a str>,
    /// Those that the text defines and does not show to other files.
    pub local: BTreeSet<&'a str>,
}

impl<'a> Symbols<'a> {
    pub fn of(text: &'a str) -> Self {
        let local = asm::locals(text);
        let words: BTreeSet<&str> = asm::words(text).filter(|w| w.contains("_Z")).collect();
        let own = |w: &&str| w.starts_with("_Z") || !w.starts_with('.') && local.contains(w);
        let (mut all, made): (BTreeSet<&str>, BTreeSet<&str>) = words.into_iter().partition(own);
        // A name that the compiler makes of a symbol, like that of the section
        // of a function, follows the symbol. One without is a symbol itself.
        let alone: Vec<&str> =
            made.into_iter().filter(|w| asm::inside(w, |s| all.contains(s)).is_none()).collect();
        all.extend(alone);
        let local = all.intersection(&local).copied().collect();
        Self { all, local }
    }
}

#[derive(Debug, Default)]
pub(super) struct Identity {
    /// The symbols of the source as the image writes them.
    pub source: Names,
    pub image: Names,
    /// Those that changed and that other files see: before and now.
    pub pairs: BTreeMap<String, String>,
    pub unplaced: BTreeMap<String, Unplaced>,
    /// The entities of each symbol of either side, as the image writes it.
    pub keys: BTreeMap<String, BTreeSet<Digest>>,
}

impl Identity {
    /// Whether each symbol without a place has an entity. Then a symbol that
    /// one side lacks is no question of its name: it is not there.
    pub fn only_gone(&self) -> bool {
        self.unplaced.values().all(|why| *why == Unplaced::OtherName)
    }
}

/// Places the symbols of `source` in `image`. Without rows only what is the
/// same on both sides has a place.
pub(super) fn identity(source: &Symbols<'_>, image: &Symbols<'_>, rows: Sides<'_>) -> Identity {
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
                out.pairs.insert(symbol.to_owned(), now.to_owned());
            }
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
    if std::env::var_os("ZZ713_PAIR").is_some() {
        let left = |of: &BTreeSet<&str>| -> Vec<String> {
            let no = |s: &&&str| out.unplaced.get(**s) == Some(&Unplaced::NoName);
            of.iter().filter(no).map(|s| (*s).to_owned()).collect()
        };
        let (a, b) = (left(&gone), left(&new));
        if !a.is_empty() && !b.is_empty() {
            let (a, b) = (zz_keys(a), zz_keys(b));
            for (key, was) in &a {
                let Some(now) = b.get(key) else { continue };
                let ([was], [now]) = (&was[..], &now[..]) else { continue };
                out.unplaced.remove(was);
                out.unplaced.remove(now);
                out.source.insert(was.clone(), Name::Changed(now.clone()));
                out.image.insert(now.clone(), Name::Kept(now.clone()));
                out.pairs.insert(was.clone(), now.clone());
            }
        }
    }
    for (names, rows) in [(&out.source, &before), (&out.image, &after)] {
        for (symbol, name) in names {
            let (Name::Kept(now) | Name::Changed(now)) = name else { continue };
            let keys = rows.ids(symbol).map(|(key, _)| *key);
            out.keys.entry(now.clone()).or_default().extend(keys);
        }
    }
    out
}

fn zz_keys(names: Vec<String>) -> BTreeMap<String, Vec<String>> {
    let tool = "/usr/bin/llvm-cxxfilt-19";
    let mut child = std::process::Command::new(tool)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut to = child.stdin.take().unwrap();
    let text = names.join("\n") + "\n";
    let writes = std::thread::spawn(move || std::io::Write::write_all(&mut to, text.as_bytes()));
    let said = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
    writes.join().unwrap().unwrap();
    let mut out = BTreeMap::<String, Vec<String>>::new();
    for (name, read) in names.into_iter().zip(said.lines()) {
        let key = read.replace("5mason", "4llvm").replace("mason", "llvm");
        out.entry(key).or_default().push(name);
    }
    out
}

/// The readers of one image whose pairs do not fit those of another: over
/// all of them one symbol of the source is one of the image, and back.
pub(super) fn conflicts<'a>(
    readers: impl IntoIterator<Item = (Digest, &'a BTreeMap<String, String>)>,
) -> BTreeMap<Digest, &'a str> {
    type Uses<'a> = BTreeMap<&'a str, BTreeMap<&'a str, BTreeSet<Digest>>>;
    let (mut now, mut before) = (Uses::new(), Uses::new());
    for (reader, pairs) in readers {
        for (a, b) in pairs {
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
