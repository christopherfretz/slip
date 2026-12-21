//! Evidence listed independently of the finding groups. Kiln classifies
//! each key and the worker selects the differing evidence on each side.
use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_model::verdict::AttemptBlame;

use super::{Digest, Value, bytes, digest, obj, path, text, uv};

#[derive(Clone, Debug, Default)]
struct Counts {
    pre: u64,
    post: u64,
    refused_pre: u64,
    refused_post: u64,
}

#[derive(Clone, Debug)]
pub(super) struct Command {
    observer: Digest,
    main: Vec<u8>,
    evidence: Vec<AttemptBlame>,
    unplaced: BTreeMap<(String, String), Counts>,
}

impl Command {
    pub fn from_records(observer: Digest, main: &[u8], records: &[AttemptBlame]) -> Self {
        let mut cmd =
            Self { observer, main: main.to_vec(), evidence: Vec::new(), unplaced: BTreeMap::new() };
        for row in records {
            if let Some(reason) = &row.unplaced {
                let n = cmd.unplaced.entry((row.kind.clone(), reason.clone())).or_default();
                if row.pre {
                    n.pre += 1;
                    n.refused_pre += u64::from(row.place_refused);
                } else {
                    n.post += 1;
                    n.refused_post += u64::from(row.place_refused);
                }
            } else {
                cmd.evidence.push(row.clone());
            }
        }
        // One committed key can have several records at the same place.
        // Keep their multiplicity, with pre before post for each key.
        cmd.evidence.sort_by(|a, b| (a.key, !a.pre, a).cmp(&(b.key, !b.pre, b)));
        cmd
    }

    pub fn json(&self) -> Value {
        let listed = self
            .evidence
            .iter()
            .map(|a| {
                obj(vec![
                    ("key", digest(&a.key)),
                    ("kind", Value::Str(a.kind.clone())),
                    ("pre", Value::Bool(a.pre)),
                    ("places", Value::Array(a.places.iter().cloned().map(Value::Str).collect())),
                    ("failure", a.failure.clone().map_or(Value::Null, Value::Str)),
                    ("diagnostic", a.diagnostic.clone().map_or(Value::Null, Value::Str)),
                ])
            })
            .collect();
        let unplaced = self
            .unplaced
            .iter()
            .map(|((kind, reason), n)| {
                obj(vec![
                    ("kind", Value::Str(kind.clone())),
                    ("reason", Value::Str(reason.clone())),
                    ("pre", uv(n.pre)),
                    ("post", uv(n.post)),
                    ("refused_pre", uv(n.refused_pre)),
                    ("refused_post", uv(n.refused_post)),
                ])
            })
            .collect();
        obj(vec![
            ("observer", digest(&self.observer)),
            ("main", bytes(&self.main)),
            ("total", uv(self.evidence.len() as u64)),
            ("listed", Value::Array(listed)),
            ("unplaced", Value::Array(unplaced)),
        ])
    }

    pub fn write(&self, out: &mut String) {
        let _ = writeln!(
            out,
            "substitution attempts {} observer {} main {}",
            self.evidence.len(),
            self.observer,
            path(&self.main)
        );
        for row in &self.evidence {
            let side = if row.pre { "pre" } else { "post" };
            let _ = write!(out, "  attempt {side} {} {}", text(&row.kind), row.key);
            if let Some(reason) = &row.failure {
                let _ = write!(out, " failure {}", text(reason));
            }
            if let Some(id) = &row.diagnostic {
                let _ = write!(out, " diagnostic {}", text(id));
            }
            for p in &row.places {
                let _ = write!(out, " at {}", text(p));
            }
            out.push('\n');
        }
        for ((kind, reason), n) in &self.unplaced {
            let _ = writeln!(
                out,
                "  unplaced {} {} pre {} post {} refused pre {} post {}",
                text(kind),
                text(reason),
                n.pre,
                n.post,
                n.refused_pre,
                n.refused_post
            );
        }
    }
}
