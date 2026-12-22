//! Raw Kiln deliveries for a physical replacement-list token (WP-468).
use super::{BTreeSet, Decoder, Digest, Encoder, Error, FactRow, is_file_path, malformed};

pub const FACT_KIND_BODY: u64 = 38;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Delivery {
    Opening(BTreeSet<Digest>),
    Declarator(BTreeSet<Digest>),
    Qualifier,
    Begin,
    Unused,
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BodyUse {
    pub lo: u64,
    pub hi: u64,
    /// First and last replacement-list token boundaries from Kiln.
    pub replacement: (u64, u64),
    pub name: String,
    pub invocation: Vec<u8>,
    pub offset: u64,
    pub line: u64,
    pub column: u64,
    /// Exact names of members written by this same definition.
    pub names: BTreeSet<(u64, u64)>,
    pub delivery: Delivery,
}

impl BodyUse {
    pub fn row(rows: &BTreeSet<Self>) -> FactRow {
        let mut e = Encoder::new();
        e.count(rows.len());
        for r in rows {
            e.uv(r.lo)
                .uv(r.hi)
                .uv(r.replacement.0)
                .uv(r.replacement.1)
                .str(&r.name)
                .bytes(&r.invocation)
                .uv(r.offset)
                .uv(r.line)
                .uv(r.column);
            e.count(r.names.len());
            for &(start, end) in &r.names {
                e.uv(start).uv(end);
            }
            match &r.delivery {
                Delivery::Opening(keys) | Delivery::Declarator(keys) => {
                    e.u8(if matches!(r.delivery, Delivery::Opening(_)) { 0 } else { 5 })
                        .count(keys.len());
                    for k in keys {
                        e.digest(k);
                    }
                }
                Delivery::Qualifier => {
                    e.u8(1);
                }
                Delivery::Begin => {
                    e.u8(2);
                }
                Delivery::Unused => {
                    e.u8(3);
                }
                Delivery::Other(why) => {
                    e.u8(4).str(why);
                }
            }
        }
        FactRow { kind: FACT_KIND_BODY, payload: e.into_bytes() }
    }

    pub fn read(bytes: &[u8]) -> Result<Vec<Self>, Error> {
        let mut d = Decoder::new(bytes);
        let mut rows = vec![];
        for _ in 0..d.count()? {
            let at = d.offset();
            let (lo, hi) = (d.uv()?, d.uv()?);
            let replacement = (d.uv()?, d.uv()?);
            if replacement.0 > lo || hi > replacement.1 {
                return Err(malformed(at, "token outside replacement list"));
            }
            let (name, invocation, offset, line, column) =
                (d.str()?.to_owned(), d.bytes()?.to_vec(), d.uv()?, d.uv()?, d.uv()?);
            if lo >= hi || name.is_empty() || (!invocation.is_empty() && !is_file_path(&invocation))
            {
                return Err(malformed(at, "invalid definition token or invocation"));
            }
            let mut names = BTreeSet::new();
            for _ in 0..d.count()? {
                let span = (d.uv()?, d.uv()?);
                if span.0 >= span.1 || names.last().is_some_and(|prev| *prev >= span) {
                    return Err(malformed(at, "invalid macro member span"));
                }
                names.insert(span);
            }
            let delivery = match d.u8()? {
                tag @ (0 | 5) => {
                    let mut keys = BTreeSet::new();
                    for _ in 0..d.count()? {
                        let k = d.digest()?;
                        if keys.last().is_some_and(|prev| *prev >= k) {
                            return Err(malformed(at, "unordered macro members"));
                        }
                        keys.insert(k);
                    }
                    if tag == 0 { Delivery::Opening(keys) } else { Delivery::Declarator(keys) }
                }
                1 => Delivery::Qualifier,
                2 => Delivery::Begin,
                3 => Delivery::Unused,
                4 => Delivery::Other(d.str()?.to_owned()),
                _ => return Err(malformed(at, "unknown body token fate")),
            };
            if matches!(
                delivery,
                Delivery::Opening(_)
                    | Delivery::Declarator(_)
                    | Delivery::Begin
                    | Delivery::Qualifier
            ) && (invocation.is_empty() || line == 0 || column == 0)
            {
                return Err(malformed(at, "delivery needs a source location"));
            }
            let row = Self {
                lo,
                hi,
                replacement,
                name,
                invocation,
                offset,
                line,
                column,
                names,
                delivery,
            };
            if rows.last().is_some_and(|prev| prev >= &row) {
                return Err(malformed(at, "unordered macro body uses"));
            }
            rows.push(row);
        }
        d.finish()?;
        Ok(rows)
    }
}

/// File extension on the basis of an invocation. The map leaves this
/// opening to the single proposal on the shared definition.
pub const BODY_OPENINGS: u64 = 43;

pub fn encode_offsets(offsets: &BTreeSet<u64>) -> Vec<u8> {
    let mut e = Encoder::new();
    e.count(offsets.len());
    for &offset in offsets {
        e.uv(offset);
    }
    e.into_bytes()
}

pub fn decode_offsets(bytes: &[u8]) -> Result<BTreeSet<u64>, Error> {
    let mut d = Decoder::new(bytes);
    let mut offsets = BTreeSet::new();
    for _ in 0..d.count()? {
        let offset = d.uv()?;
        if offsets.last().is_some_and(|prev| *prev >= offset) {
            return Err(malformed(d.offset(), "unordered body openings"));
        }
        offsets.insert(offset);
    }
    d.finish()?;
    Ok(offsets)
}
