//! What the front end calls the symbols of one translation unit (WP-713):
//! one row per entity, role and symbol, as the parse of that unit gives
//! them. A name is a proposal: the compiler's own may be another one.

use std::collections::BTreeSet;

use super::{Decoder, Digest, Encoder, Error, FactRow, malformed};

pub const FACT_KIND_SYMBOLS: u64 = 41;

/// Which symbol of an entity a row names. The set is closed: what has no
/// role here (a guard, a construction vtable, a thunk) has no row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SymbolRole {
    /// Of a function that is no constructor or destructor, or of a variable.
    Declaration = 0,
    CompleteStructor = 1,
    BaseStructor = 2,
    DeletingStructor = 3,
    /// The comdat that the variants of a constructor or destructor share.
    StructorComdat = 4,
    /// The four of a class.
    Vtable = 5,
    Vtt = 6,
    TypeInfo = 7,
    TypeInfoName = 8,
}

impl SymbolRole {
    pub const ALL: [SymbolRole; 9] = [
        SymbolRole::Declaration,
        SymbolRole::CompleteStructor,
        SymbolRole::BaseStructor,
        SymbolRole::DeletingStructor,
        SymbolRole::StructorComdat,
        SymbolRole::Vtable,
        SymbolRole::Vtt,
        SymbolRole::TypeInfo,
        SymbolRole::TypeInfoName,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SymbolRole::Declaration => "declaration",
            SymbolRole::CompleteStructor => "complete_structor",
            SymbolRole::BaseStructor => "base_structor",
            SymbolRole::DeletingStructor => "deleting_structor",
            SymbolRole::StructorComdat => "structor_comdat",
            SymbolRole::Vtable => "vtable",
            SymbolRole::Vtt => "vtt",
            SymbolRole::TypeInfo => "type_info",
            SymbolRole::TypeInfoName => "type_info_name",
        }
    }
}

/// One symbol. Two entities may claim one symbol, and one entity may have
/// two of a role: whoever reads the rows decides what that means.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SymbolRow {
    /// The key of the entity as the digest walk of the unit maps it.
    pub key: Digest,
    pub role: SymbolRole,
    /// The name as it is in the assembler text, never empty.
    pub symbol: Vec<u8>,
}

impl SymbolRow {
    /// The row of `rows`, which are strictly ascending.
    pub fn row(rows: &[SymbolRow]) -> FactRow {
        debug_assert!(rows.is_sorted_by(|a, b| a < b), "symbol rows are strictly ascending");
        let mut e = Encoder::new();
        e.count(rows.len());
        for r in rows {
            e.digest(&r.key).u8(r.role as u8).bytes(&r.symbol);
        }
        FactRow { kind: FACT_KIND_SYMBOLS, payload: e.into_bytes() }
    }

    pub fn read(bytes: &[u8]) -> Result<Vec<Self>, Error> {
        let mut d = Decoder::new(bytes);
        let mut rows: Vec<Self> = Vec::new();
        for _ in 0..d.count()? {
            let at = d.offset();
            let key = d.digest()?;
            let role = SymbolRole::ALL.get(usize::from(d.u8()?)).copied();
            let role = role.ok_or_else(|| malformed(at, "unknown symbol role"))?;
            let symbol = d.bytes()?.to_vec();
            if symbol.is_empty() {
                return Err(malformed(at, "a symbol without a name"));
            }
            let row = Self { key, role, symbol };
            if rows.last().is_some_and(|prev| *prev >= row) {
                return Err(malformed(at, "symbol rows are not strictly ascending"));
            }
            rows.push(row);
        }
        d.finish()?;
        Ok(rows)
    }
}

pub const FACT_KIND_OWNERS: u64 = 42;

/// The namespace-scope units that symbols of one translation unit belong to
/// (`spec/landed/migrate/WP-863.md`), by their unit ids.
///
/// They choose only what stays when a comparison refuses a reader. No symbol
/// is paired and no reader accepted because of them. So one that is missing or
/// wrong costs one more judgment, and nothing else.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Owners {
    /// Of an entity that has a [`SymbolRow`] and is no unit itself: its key, as
    /// in the row, and its unit.
    pub members: BTreeSet<(Digest, Digest)>,
    /// Of a symbol that the front end names and that has no [`SymbolRow`].
    pub symbols: BTreeSet<(Vec<u8>, Digest)>,
}

impl Owners {
    /// The units of the entity `key`.
    pub fn of_member(&self, key: Digest) -> impl Iterator<Item = Digest> + '_ {
        let from = self.members.range((key, Digest([0; 32]))..);
        from.take_while(move |(member, _)| *member == key).map(|(_, unit)| *unit)
    }

    /// The units of `symbol`.
    pub fn of_symbol<'a>(&'a self, symbol: &'a str) -> impl Iterator<Item = Digest> + 'a {
        let from = self.symbols.range((symbol.as_bytes().to_vec(), Digest([0; 32]))..);
        from.take_while(move |(name, _)| name == symbol.as_bytes()).map(|(_, unit)| *unit)
    }

    pub fn row(&self) -> FactRow {
        let mut e = Encoder::new();
        e.count(self.members.len());
        for (key, unit) in &self.members {
            e.digest(key).digest(unit);
        }
        e.count(self.symbols.len());
        for (symbol, unit) in &self.symbols {
            e.bytes(symbol).digest(unit);
        }
        FactRow { kind: FACT_KIND_OWNERS, payload: e.into_bytes() }
    }

    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        let mut d = Decoder::new(bytes);
        let mut out = Self::default();
        for _ in 0..d.count()? {
            let at = d.offset();
            let row = (d.digest()?, d.digest()?);
            if out.members.last().is_some_and(|prev| *prev >= row) {
                return Err(malformed(at, "the owners of entities are not strictly ascending"));
            }
            out.members.insert(row);
        }
        for _ in 0..d.count()? {
            let at = d.offset();
            let row = (d.bytes()?.to_vec(), d.digest()?);
            if row.0.is_empty() {
                return Err(malformed(at, "an owner of a symbol without a name"));
            }
            if out.symbols.last().is_some_and(|prev| *prev >= row) {
                return Err(malformed(at, "the owners of symbols are not strictly ascending"));
            }
            out.symbols.insert(row);
        }
        d.finish()?;
        Ok(out)
    }
}

/// Fact kind of [`NameTexts`].
pub const FACT_KIND_NAME_TEXTS: u64 = 43;

/// What a unit does with the texts that the compiler makes of the names of functions,
/// `__PRETTY_FUNCTION__` (`spec/landed/migrate/WP-933.md` §2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameTexts {
    /// No function that is compiled uses such a text.
    Unused,
    /// The unit can define, undefine or test a macro of this name.
    Macro,
    /// A use is no pointer, or a compiler can evaluate it.
    Value,
    /// Every use is a pointer. The values of the string literals that the unit writes.
    Pointer(BTreeSet<Vec<u8>>),
}

impl NameTexts {
    /// The fact row of the texts.
    pub fn row(&self) -> FactRow {
        let mut e = Encoder::new();
        match self {
            NameTexts::Unused => _ = e.u8(0),
            NameTexts::Macro => _ = e.u8(1),
            NameTexts::Value => _ = e.u8(2),
            NameTexts::Pointer(written) => {
                e.u8(3).count(written.len());
                for text in written {
                    e.bytes(text);
                }
            }
        }
        FactRow { kind: FACT_KIND_NAME_TEXTS, payload: e.into_bytes() }
    }

    /// Reads a payload of kind [`FACT_KIND_NAME_TEXTS`].
    ///
    /// # Errors
    /// On a payload that [`NameTexts::row`] does not write.
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        let mut d = Decoder::new(bytes);
        let at = d.offset();
        let out = match d.u8()? {
            0 => NameTexts::Unused,
            1 => NameTexts::Macro,
            2 => NameTexts::Value,
            3 => {
                let mut written: BTreeSet<Vec<u8>> = BTreeSet::new();
                for _ in 0..d.count()? {
                    let at = d.offset();
                    let text = d.bytes()?.to_vec();
                    if written.last().is_some_and(|prev| *prev >= text) {
                        return Err(malformed(at, "the texts are not strictly ascending"));
                    }
                    written.insert(text);
                }
                NameTexts::Pointer(written)
            }
            _ => return Err(malformed(at, "unknown use of the names of functions")),
        };
        d.finish()?;
        Ok(out)
    }
}
