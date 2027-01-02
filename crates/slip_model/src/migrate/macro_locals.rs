//! Who names the file-local declarations that a read-only macro writes into an owned
//! opening (WP-1123).
use super::{BTreeSet, Decoder, Digest, Encoder, Error, FactRow, malformed};

pub const FACT_KIND_MACRO_LOCALS: u64 = 39;

/// One such declaration, by its namespace-scope unit. The row is in the blob of the file
/// that has the call of the macro.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MacroLocal {
    /// The first byte of the outermost call that writes it.
    pub call: u64,
    pub unit: Digest,
    /// The units under `--from` whose text names it. True if one of the names is spelled
    /// in text that the run does not own, so that no edit can give it another root.
    pub users: BTreeSet<(Digest, bool)>,
}

impl MacroLocal {
    pub fn row(rows: &BTreeSet<Self>) -> FactRow {
        let mut e = Encoder::new();
        e.count(rows.len());
        for row in rows {
            e.uv(row.call).digest(&row.unit).count(row.users.len());
            for (user, fixed) in &row.users {
                e.digest(user).bool(*fixed);
            }
        }
        FactRow { kind: FACT_KIND_MACRO_LOCALS, payload: e.into_bytes() }
    }

    /// # Errors
    ///
    /// The payload is not what [`Self::row`] writes.
    pub fn read(bytes: &[u8]) -> Result<Vec<Self>, Error> {
        let mut d = Decoder::new(bytes);
        let mut rows: Vec<Self> = vec![];
        for _ in 0..d.count()? {
            let at = d.offset();
            let (call, unit) = (d.uv()?, d.digest()?);
            let mut users = BTreeSet::new();
            for _ in 0..d.count()? {
                let at = d.offset();
                let user = (d.digest()?, d.bool()?);
                if users.last().is_some_and(|last| *last >= user) {
                    return Err(malformed(at, "the users of a macro's declaration in order"));
                }
                users.insert(user);
            }
            let row = Self { call, unit, users };
            if rows.last().is_some_and(|last| *last >= row) {
                return Err(malformed(at, "the declarations of macros in order"));
            }
            rows.push(row);
        }
        d.finish()?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_read_back_and_one_out_of_order_is_not() {
        let [a, b] = [1, 2].map(|n| Digest([n; 32]));
        let users = BTreeSet::from([(a, true), (b, false)]);
        let one = MacroLocal { call: 7, unit: a, users };
        let two = MacroLocal { call: 7, unit: b, users: BTreeSet::new() };
        let bytes = MacroLocal::row(&BTreeSet::from([two.clone(), one.clone()])).payload;
        assert_eq!(MacroLocal::read(&bytes).unwrap(), [one, two]);
        assert!(MacroLocal::read(&bytes[..bytes.len() - 1]).is_err());
        let mut twice = Encoder::new();
        twice.count(2);
        for _ in 0..2 {
            twice.uv(7).digest(&a).count(0);
        }
        assert!(MacroLocal::read(&twice.into_bytes()).is_err());
    }
}
