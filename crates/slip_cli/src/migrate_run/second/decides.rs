//! What the outcome digest did in a run in which it judges a move
//! (`spec/landed/migrate/WP-984.md`), beside what verify's records say: for the
//! summary and the output. It decides nothing. `Covered` in `second.rs` does.

use std::collections::BTreeMap;

use slip_model::Digest;

use super::super::{Value, json_obj, json_u64};
use super::TextClass;

/// Readers, each with its main file and what the digest says of it.
type Named = BTreeMap<Digest, (String, String)>;

#[derive(Clone, Debug, Default)]
pub struct Decides {
    /// The readers that verify's records accept and the digest refuses.
    refused: Named,
    /// Those that they accept and that it refuses because it does not know them.
    not_known: Named,
    /// Those that are accepted for the texts that their digest has, and for which.
    in_core: BTreeMap<Digest, TextClass>,
}

const CLASSES: [TextClass; 2] = [TextClass::Name, TextClass::Spelled];
const REFUSED: &str = "refused_over_records";
const NOT_KNOWN: &str = "records_accept_digest_unknown";

fn sorted(of: &Named) -> Vec<&(String, String)> {
    let mut of: Vec<_> = of.values().collect();
    of.sort();
    of
}

impl Decides {
    pub fn new(refused: Named, not_known: Named) -> Self {
        Self { refused, not_known, in_core: BTreeMap::new() }
    }

    /// Notes that `reader` is accepted for texts of `class`: the digest refuses it no more.
    pub fn by_text(&mut self, reader: Digest, class: TextClass) {
        self.refused.remove(&reader);
        self.in_core.insert(reader, class);
    }

    fn of_class(&self, class: TextClass) -> usize {
        self.in_core.values().filter(|of| **of == class).count()
    }

    pub fn forget(&mut self, reader: Digest) {
        self.refused.remove(&reader);
        self.not_known.remove(&reader);
        self.in_core.remove(&reader);
    }

    /// The fields of the summary. `equal`: the readers that an equal digest accepts.
    pub fn json(&self, equal: usize) -> Vec<(&'static str, Value)> {
        let count = |n: usize| json_u64(n as u64);
        let in_core = CLASSES.map(|class| (class.name(), count(self.of_class(class)))).to_vec();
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
            (NOT_KNOWN, list(&self.not_known)),
        ]
    }

    /// The end of the first line of the output.
    pub fn line(&self, equal: usize) -> String {
        // Only a class that has a reader is named: the line is no word about the others.
        let of = |class| Some((self.of_class(class), class)).filter(|(n, _)| *n > 0);
        let in_core = CLASSES.into_iter().filter_map(of);
        let mut in_core: Vec<_> =
            in_core.map(|(n, class)| format!("{n} equal_in_core ({})", class.name())).collect();
        if in_core.is_empty() {
            in_core.push("0 equal_in_core".to_owned());
        }
        format!(
            "; decided by the outcome digest: {equal} equal, {}, {} {REFUSED}, {} {NOT_KNOWN}",
            in_core.join(", "),
            self.refused.len(),
            self.not_known.len(),
        )
    }

    /// One line of the output for each reader that the records accept and the digest does
    /// not.
    pub fn lines(&self) -> Vec<String> {
        let of = [
            ("refused by the outcome digest over the records", &self.refused),
            ("accepted by the records, refused for an unknown outcome digest", &self.not_known),
        ];
        let lines = of.into_iter().flat_map(|(what, of)| {
            sorted(of).into_iter().map(move |(main, why)| format!("{what}: {main}: {why}"))
        });
        lines.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `spec/landed/migrate/WP-984.md` §3: a reader that is judged anew is in no count of
    /// before, and one that the line accepts is no longer refused.
    #[test]
    fn wp984_a_reader_is_counted_once() {
        let of = |n: u8| (Digest([n; 32]), (format!("/s/{n}.cpp"), "why".to_owned()));
        let mut decides = Decides::new(Named::from([of(1), of(2)]), Named::from([of(3)]));
        let line = |equal: u8, in_core: &str, over: u8, unknown: u8| {
            format!(
                "; decided by the outcome digest: {equal} equal, {in_core}, {over} \
                 refused_over_records, {unknown} records_accept_digest_unknown"
            )
        };
        let name = "1 equal_in_core (name_text)";
        let both = "1 equal_in_core (name_text), 1 equal_in_core (spelled_text)";
        assert_eq!(decides.line(4), line(4, "0 equal_in_core", 2, 1));
        decides.by_text(Digest([1; 32]), TextClass::Name);
        assert_eq!(decides.line(4), line(4, name, 1, 1));
        decides.by_text(Digest([2; 32]), TextClass::Spelled);
        assert_eq!(decides.line(4), line(4, both, 0, 1));
        for n in 1..=3 {
            decides.forget(Digest([n; 32]));
        }
        assert_eq!(decides.line(0), line(0, "0 equal_in_core", 0, 0));
        assert!(decides.lines().is_empty());
    }
}
