//! What the outcome digest did in a run in which it judges a move
//! (`spec/landed/migrate/WP-984.md`), beside what verify's records say: for the
//! summary and the output. It decides nothing. `Covered` in `second.rs` does.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::outcome_digest::Components;

use super::super::{Value, json_obj, json_u64};

/// Readers, each with its main file and what the digest says of it.
type Named = BTreeMap<Digest, (String, String)>;

#[derive(Clone, Debug, Default)]
pub struct Decides {
    /// The readers that verify's records accept and the digest refuses.
    refused: Named,
    /// Those that they accept and that the digest does not know.
    by_records: Named,
    /// Those that the line `waive-class name-text` accepts by their digest.
    name_text: BTreeSet<Digest>,
}

const REFUSED: &str = "refused_over_records";
const BY_RECORDS: &str = "accepted_by_records_digest_unknown";

fn sorted(of: &Named) -> Vec<&(String, String)> {
    let mut of: Vec<_> = of.values().collect();
    of.sort();
    of
}

impl Decides {
    pub fn new(refused: Named, by_records: Named) -> Self {
        Self { refused, by_records, name_text: BTreeSet::new() }
    }

    /// Notes that the cross-check refuses the readers `against`: the records do not
    /// accept them then.
    pub fn refuted(&mut self, against: &BTreeSet<Digest>) {
        self.by_records.retain(|reader, _| !against.contains(reader));
    }

    /// Notes that the line accepts `readers`: the digest refuses them no more.
    pub fn by_name_text(&mut self, readers: impl Iterator<Item = Digest>) {
        for reader in readers {
            self.refused.remove(&reader);
            self.name_text.insert(reader);
        }
    }

    pub fn forget(&mut self, reader: Digest) {
        self.refused.remove(&reader);
        self.by_records.remove(&reader);
        self.name_text.remove(&reader);
    }

    /// The fields of the summary. `equal`: the readers that an equal digest accepts.
    pub fn json(&self, equal: usize) -> Vec<(&'static str, Value)> {
        let count = |n: usize| json_u64(n as u64);
        let class = Components::NAME_TEXT.names().into_iter();
        let in_core = class.map(|class| (class, count(self.name_text.len()))).collect();
        let split = vec![("equal", count(equal)), ("equal_in_core", json_obj(in_core))];
        let list = |of: &Named| {
            let one = |(main, why): &(String, String)| {
                json_obj(vec![
                    ("reader", Value::Str(main.clone())),
                    ("why", Value::Str(why.clone())),
                ])
            };
            let named = Value::Array(sorted(of).into_iter().map(one).collect());
            json_obj(vec![("readers", count(of.len())), ("named", named)])
        };
        vec![
            ("decided_by_digest_as", json_obj(split)),
            (REFUSED, list(&self.refused)),
            (BY_RECORDS, list(&self.by_records)),
        ]
    }

    /// The end of the first line of the output.
    pub fn line(&self, equal: usize) -> String {
        format!(
            "; decided by the outcome digest: {equal} equal, {} equal_in_core (name_text), {} \
             {REFUSED}, {} {BY_RECORDS}",
            self.name_text.len(),
            self.refused.len(),
            self.by_records.len(),
        )
    }

    /// One line of the output for each reader of which the two say different things.
    pub fn lines(&self) -> Vec<String> {
        let of = [
            ("refused by the outcome digest over the records", &self.refused),
            ("accepted by the records, outcome digest unknown", &self.by_records),
        ];
        let lines = of.into_iter().flat_map(|(what, of)| {
            sorted(of).into_iter().map(move |(main, why)| format!("{what}: {main}: {why}"))
        });
        lines.collect()
    }
}
