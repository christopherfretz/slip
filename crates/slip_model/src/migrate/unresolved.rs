//! What argument-dependent lookup finds where no function is chosen (WP-702).
use super::{BTreeSet, Decoder, Encoder, Error, FactRow, UnitRef, malformed};

pub const FACT_KIND_UNRESOLVED_ADL: u64 = 39;

/// One function that a lookup without a chosen function finds in an associated
/// namespace. The file of the row is that of the function.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnresolvedAdl {
    /// Offset of the function's declaration that lookup found.
    pub site: u64,
    pub found: UnitRef,
    /// What brings the function's namespace into the lookup. Not empty.
    pub bringers: BTreeSet<UnitRef>,
}

impl UnresolvedAdl {
    pub fn row(rows: &BTreeSet<Self>) -> FactRow {
        let mut e = Encoder::new();
        e.count(rows.len());
        for r in rows {
            e.uv(r.site);
            r.found.encode(&mut e);
            e.count(r.bringers.len());
            for bringer in &r.bringers {
                bringer.encode(&mut e);
            }
        }
        FactRow { kind: FACT_KIND_UNRESOLVED_ADL, payload: e.into_bytes() }
    }

    pub fn read(bytes: &[u8]) -> Result<Vec<Self>, Error> {
        let mut d = Decoder::new(bytes);
        let mut rows: Vec<Self> = vec![];
        for _ in 0..d.count()? {
            let at = d.offset();
            let (site, found) = (d.uv()?, UnitRef::decode(&mut d)?);
            let mut bringers = BTreeSet::new();
            for _ in 0..d.count()? {
                let unit = d.offset();
                let bringer = UnitRef::decode(&mut d)?;
                if bringers.last().is_some_and(|prev| *prev >= bringer) {
                    return Err(malformed(unit, "unordered bringers of an unresolved lookup"));
                }
                bringers.insert(bringer);
            }
            if bringers.is_empty() {
                return Err(malformed(at, "an unresolved lookup without a bringer"));
            }
            let row = Self { site, found, bringers };
            if rows.last().is_some_and(|prev| *prev >= row) {
                return Err(malformed(at, "unordered unresolved lookups"));
            }
            rows.push(row);
        }
        d.finish()?;
        if rows.is_empty() {
            return Err(malformed(0, "no unresolved lookup"));
        }
        Ok(rows)
    }
}
