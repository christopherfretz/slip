//! Report differing attempt evidence per command. The caller supplies
//! classified rows. This module neither pairs keys nor determines a tier.
use std::fmt::Write as _;

use super::{Digest, Value, bytes, digest, obj, path, place_text, text, uv};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Place {
    Source { file: Vec<u8>, line: u64, column: u64 },
    Outer(Digest),
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Side {
    pub places: Vec<Place>,
    pub failure: Option<String>,
    pub diagnostic: Option<String>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Attempt {
    pub key: Digest,
    pub kind: String,
    pub pre: Option<Side>,
    pub post: Option<Side>,
}

impl Side {
    fn json(&self) -> Value {
        let places = self
            .places
            .iter()
            .map(|p| match p {
                Place::Outer(key) => obj(vec![("outer", digest(key))]),
                Place::Source { file, line, column } => {
                    obj(vec![("file", bytes(file)), ("line", uv(*line)), ("column", uv(*column))])
                }
            })
            .collect();
        obj(vec![
            ("places", Value::Array(places)),
            ("failure", self.failure.clone().map_or(Value::Null, Value::Str)),
            ("diagnostic", self.diagnostic.clone().map_or(Value::Null, Value::Str)),
        ])
    }

    fn write(&self, out: &mut String, side: &str) {
        let _ = write!(out, "  {side}");
        if let Some(reason) = &self.failure {
            let _ = write!(out, " failure {}", text(reason));
        }
        if let Some(id) = &self.diagnostic {
            let _ = write!(out, " diagnostic {}", text(id));
        }
        for p in &self.places {
            match p {
                Place::Outer(key) => {
                    let _ = write!(out, " outer {key}");
                }
                Place::Source { file, line, column } => {
                    let _ = write!(out, " at {}", place_text(file, *line, *column));
                }
            }
        }
        out.push('\n');
    }
}

pub(super) struct Command {
    pub observer: Digest,
    pub main: Vec<u8>,
    pub rows: Vec<Attempt>,
}

impl Command {
    pub fn json(&self) -> Value {
        let listed = self
            .rows
            .iter()
            .map(|r| {
                obj(vec![
                    ("kind", Value::Str(r.kind.clone())),
                    ("key", digest(&r.key)),
                    ("pre", r.pre.as_ref().map_or(Value::Null, Side::json)),
                    ("post", r.post.as_ref().map_or(Value::Null, Side::json)),
                ])
            })
            .collect();
        obj(vec![
            ("observer", digest(&self.observer)),
            ("main", bytes(&self.main)),
            ("total", uv(self.rows.len() as u64)),
            ("listed", Value::Array(listed)),
        ])
    }

    pub fn write(&self, out: &mut String) {
        let _ = writeln!(
            out,
            "substitution attempts {} observer {} main {}",
            self.rows.len(),
            self.observer,
            path(&self.main)
        );
        for row in &self.rows {
            let _ = writeln!(out, "attempt {} {}", text(&row.kind), row.key);
            for (label, side) in [("pre", &row.pre), ("post", &row.post)] {
                if let Some(data) = side {
                    data.write(out, label);
                }
            }
        }
    }
}

#[test]
fn wp494_attempts_report_both_classes_all_owners_and_absence() {
    let key = Digest([1; 32]);
    let before = Side {
        places: vec![
            Place::Source { file: b"a/\xff.h".to_vec(), line: 4, column: 2 },
            Place::Outer(key),
        ],
        failure: Some("Constraint".into()),
        diagnostic: None,
    };
    let after = Side {
        failure: Some("NoViableCallee".into()),
        diagnostic: Some("sema_no_viable_function".into()),
        ..before.clone()
    };
    let command = Command {
        observer: Digest([2; 32]),
        main: b"a.cpp".to_vec(),
        rows: vec![
            Attempt {
                key,
                kind: "PartialMatch".into(),
                pre: Some(before),
                post: Some(after.clone()),
            },
            Attempt {
                key: Digest([3; 32]),
                kind: "Deduction".into(),
                pre: None,
                post: Some(after),
            },
        ],
    };
    let doc = command.json();
    assert_eq!(doc.get("total").unwrap().as_u64(), Some(2));
    let [paired, added] = doc.get("listed").unwrap().as_array().unwrap() else { panic!() };
    assert_eq!(added.get("pre"), Some(&Value::Null));
    for (field, class) in [("pre", "Constraint"), ("post", "NoViableCallee")] {
        let side = paired.get(field).unwrap();
        assert_eq!(side.get("failure").unwrap().as_str(), Some(class));
        let [loc, outer] = side.get("places").unwrap().as_array().unwrap() else { panic!() };
        assert_eq!(loc.get("file").unwrap().get("hex").unwrap().as_str(), Some("612fff2e68"));
        assert_eq!(outer.get("outer"), Some(&digest(&key)));
    }
    let mut summary = String::new();
    command.write(&mut summary);
    assert!(summary.contains("pre failure Constraint"));
    assert!(summary.contains("post failure NoViableCallee diagnostic sema_no_viable_function"));
    assert_eq!(summary.matches(" outer ").count(), 3);
    assert_eq!(summary.matches("  pre ").count(), 1);
    assert!(!summary.contains("finding"));
}
