//! What a comparison of the compiled code can say of a row that differs
//! (WP-799): the row is judged by the places where it happened, over all
//! readers of the run. This accepts nothing; it says for each row how much of
//! it the comparison sees (`spec/landed/migrate/WP-799.md` §2).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::differing::{DifferingRow, HolderKind, RowHolder, RowSites};
use slip_model::verdict::FindingKind;

/// The rows for which verify does not accept a reader, if a comparison of
/// what the compiler emits for it may decide the reader.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Undecided {
    /// How many are undecided and equal in both images.
    pub equal: u64,
    /// Those that differ or stand in one image only, by key.
    pub differing: Vec<JudgedRow>,
}

impl Undecided {
    pub fn rows(&self) -> u64 {
        self.equal + self.differing.len() as u64
    }
}

/// How much of a row the comparison of a reader's compiled code sees. The
/// order is from the least to the most: of several places the row has the
/// least.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowClass {
    /// Where it happened is not known, for the reason with the row.
    Unknown,
    /// A place is in code that no reader compiles in which the row differs.
    NotCompiled,
    /// A place is in code of which no record says that a reader compiles it: an
    /// inline function or a template that something names, a default argument.
    NotKnown,
    /// A place is in code that this reader does not compile. Another one, in
    /// which the row differs too, compiles it and is compared for it.
    OtherReader,
    /// A place is in a class made from a template. The reader's whole code
    /// and the compiling image speak for it, and no single function.
    Class,
    /// Every place is in code that this reader compiles.
    Compiled,
}

impl RowClass {
    pub const ALL: [Self; 6] = [
        Self::Compiled,
        Self::Class,
        Self::OtherReader,
        Self::NotKnown,
        Self::NotCompiled,
        Self::Unknown,
    ];

    /// The name in the summary.
    pub fn name(self) -> &'static str {
        match self {
            Self::Compiled => "compiled_here",
            Self::Class => "site_is_a_class",
            Self::OtherReader => "compiled_by_another_reader",
            Self::NotKnown => "not_known_compiled",
            Self::NotCompiled => "compiled_by_no_reader",
            Self::Unknown => "place_not_known",
        }
    }
}

/// A row that differs, with its class for one reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JudgedRow {
    pub key: Digest,
    pub kind: FindingKind,
    /// A `static_assert` under two keys, or the class that lists it
    /// ([`DifferingRow::assertion`]).
    pub assertion: bool,
    pub name: String,
    pub class: RowClass,
    /// The place that gives the class; without one the file of the row's
    /// entity and line 0.
    pub file: Vec<u8>,
    pub line: u64,
    /// Why the places are not known; empty for every other class.
    pub why: String,
    /// The row can have happened at further places that the front end does not
    /// record.
    pub further: bool,
}

impl JudgedRow {
    /// The kind of its finding, as a report names it.
    /// A `removed` row is a pair, the only one that is left to the comparison
    /// (WP-877).
    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            FindingKind::Removed => "removed+added",
            kind => super::super::kind_name(kind),
        }
    }
}

/// By row, the units of the functions in which it happened that some reader
/// compiles, and of those that one may compile.
#[derive(Debug, Default)]
pub(super) struct CompiledHere<'a>(BTreeMap<Digest, [BTreeSet<&'a Digest>; 2]>);

impl<'a> CompiledHere<'a> {
    pub fn of(readers: impl IntoIterator<Item = &'a [DifferingRow]>) -> Self {
        let mut out = Self::default();
        for row in readers.into_iter().flatten() {
            let units = out.0.entry(row.key).or_default();
            for (kind, units) in
                [HolderKind::Compiled, HolderKind::NotRecorded].into_iter().zip(units)
            {
                units.extend(holders(row).filter(|h| h.kind == kind).flat_map(|h| &h.units));
            }
        }
        out
    }

    fn class(&self, key: &Digest, holder: &RowHolder) -> RowClass {
        match holder.kind {
            HolderKind::Compiled => RowClass::Compiled,
            HolderKind::Class => RowClass::Class,
            // The units of a function are those of its default arguments too, so
            // that another reader compiles its body says nothing of this place.
            HolderKind::NotRecorded => RowClass::NotKnown,
            HolderKind::NotCompiled => {
                let has = |units: &BTreeSet<_>| holder.units.iter().any(|u| units.contains(u));
                match self.0.get(key) {
                    Some([compiled, _]) if has(compiled) => RowClass::OtherReader,
                    Some([_, open]) if has(open) => RowClass::NotKnown,
                    _ => RowClass::NotCompiled,
                }
            }
        }
    }

    /// `row` as the reader that has it sees it.
    pub fn judge(&self, row: &DifferingRow) -> JudgedRow {
        let sides = || row.pre.iter().chain(&row.post);
        let mut out = JudgedRow {
            key: row.key,
            kind: row.kind,
            assertion: row.assertion,
            name: row.name.clone(),
            class: RowClass::Unknown,
            file: row.file.clone(),
            line: 0,
            why: String::new(),
            further: sides().any(|s| s.further),
        };
        if let Some(RowSites { unknown, .. }) = sides().find(|s| !s.unknown.is_empty()) {
            out.why.clone_from(unknown);
            return out;
        }
        let least = holders(row).map(|h| (self.class(&row.key, h), h)).min_by_key(|(c, _)| *c);
        // The codec has one holder at least where the places are known.
        if let Some((class, holder)) = least {
            out.class = class;
            out.file.clone_from(&holder.file);
            out.line = holder.line;
        }
        out
    }
}

fn holders(row: &DifferingRow) -> impl Iterator<Item = &RowHolder> {
    row.pre.iter().chain(&row.post).flat_map(|s| &s.holders)
}
