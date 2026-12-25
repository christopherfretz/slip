//! What the front end calls the symbols of one translation unit (WP-713):
//! one row per entity, role and symbol, as the parse of that unit gives
//! them. A name is a proposal: the compiler's own may be another one.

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
