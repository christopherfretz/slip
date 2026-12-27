//! Join definition tokens in base coordinates. Skipped arms contribute no
//! expansion. An unused observation is neutral if another command expands it.
use crate::ladder::Range;
use slip_model::{
    Digest,
    migrate::{
        ReadingFact,
        body::{BodyUse, Delivery},
    },
    transform::FileClass,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default, Debug)]
pub struct Body {
    pub name: String,
    pub observations: BTreeSet<BodyUse>,
    pub owned_entities: BTreeSet<Digest>,
    pub owned_invocations: BTreeSet<(Vec<u8>, u64)>,
    pub subjects: BTreeSet<Digest>,
    pub reason: Option<String>,
    pub disagreement: Option<BodyUse>,
    seen: BTreeSet<u32>,
}

impl Body {
    /// Why no ladder writes this body: its own reason, or a unit that stays.
    pub fn refusal(&self, stays: impl Fn(&Digest) -> bool) -> Option<&str> {
        let stayer = || self.subjects.iter().any(stays).then_some("physical_stay");
        self.reason.as_deref().or_else(stayer)
    }
}

#[derive(Default, Debug, Clone)]
pub struct Bodies {
    pub read_only: BTreeSet<Vec<u8>>,
    pub sites: BTreeMap<Range, Body>,
    pub openings: BTreeMap<Vec<u8>, BTreeSet<u64>>,
    /// The members of each opening a refused body writes, by invocation.
    held: BTreeMap<Vec<u8>, BTreeMap<u64, BTreeSet<Digest>>>,
}

impl Bodies {
    pub(super) fn read(&mut self, path: &[u8], blob: u32, rows: Vec<BodyUse>) {
        for row in rows {
            // A -D definition lives in the predefines buffer. It may
            // coincide numerically with a token in the main input.
            let source = if matches!(&row.delivery,Delivery::Other(why) if why=="command_line") {
                [b"<command line> ".as_slice(), path, b" ", row.name.as_bytes()].concat()
            } else {
                path.to_vec()
            };
            let site = Range { path: source, lo: row.lo, hi: row.hi };
            let body = self.sites.entry(site).or_default();
            body.name.clone_from(&row.name);
            body.seen.insert(blob);
            body.observations.insert(row);
        }
    }

    pub(super) fn join(
        &mut self,
        options: &super::FoldOptions,
        readings: &BTreeMap<Vec<u8>, Vec<(ReadingFact, u32)>>,
        facts: &super::macro_openings::Facts,
        complete: impl Fn(&[u8]) -> bool,
    ) {
        self.sites.retain(|site, body| {
            let mut opening = false;
            let mut qualifier = false;
            let mut begin = false;
            for row in &body.observations {
                if !row.invocation.is_empty()
                    && options.ownership.class(&row.invocation) == FileClass::ReadOnly
                {
                    self.read_only.insert(row.invocation.clone());
                }
                match &row.delivery {
                    Delivery::Opening(keys) | Delivery::Declarator(keys) => {
                        opening = true;
                        body.subjects.extend(keys);
                    }
                    Delivery::Other(reason) => {
                        // A command which never invokes this definition
                        // cannot supply the first disagreeing location.
                        if body.disagreement.as_ref().is_none_or(|previous| {
                            previous.invocation.is_empty() && !row.invocation.is_empty()
                        }) {
                            body.disagreement = Some(row.clone());
                            body.reason = Some(reason.clone());
                        }
                    }
                    Delivery::Begin => begin = true,
                    Delivery::Qualifier => qualifier = true,
                    Delivery::Unused => {}
                }
            }
            // Leave pure qualifiers to requalify, and BEGIN/END to WP-426.
            if !opening && (qualifier || begin) && body.reason.is_none() {
                return false;
            }
            for row in &body.observations {
                if row.invocation.is_empty() {
                    continue;
                }
                if options.ownership.is_owned(&row.invocation) {
                    body.owned_invocations.insert((row.invocation.clone(), row.offset));
                    if let Delivery::Opening(keys) | Delivery::Declarator(keys) = &row.delivery {
                        body.owned_entities.extend(keys);
                    }
                } else if body.reason.is_none() {
                    body.reason = Some(
                        if self.read_only.contains(&row.invocation) {
                            "read_only_invocation"
                        } else {
                            "generated_invocation"
                        }
                        .to_string(),
                    );
                    body.disagreement = Some(row.clone());
                }
            }
            let why = match options.ownership.class(&site.path) {
                _ if body.reason.as_deref() == Some("command_line") => None,
                FileClass::ReadOnly => Some("read_only_definition"),
                FileClass::Rebuilt => Some("generated_definition"),
                FileClass::Owned if body.reason.is_some() => None,
                FileClass::Owned if !opening => Some("unused"),
                FileClass::Owned if begin => Some("separate_end"),
                FileClass::Owned
                    if !complete(&site.path) || !facts.complete(site, &body.seen, readings) =>
                {
                    Some("record_gap")
                }
                FileClass::Owned if options.rule.from.len() != 1 || options.rule.to.len() != 1 => {
                    Some("multi_component_rule")
                }
                FileClass::Owned => None,
            };
            if let Some(why) = why {
                body.reason = Some(why.to_owned());
            }
            for row in &body.observations {
                let Delivery::Opening(keys) = &row.delivery else { continue };
                if body.reason.is_none() {
                    self.openings.entry(row.invocation.clone()).or_default().insert(row.offset);
                } else {
                    let file = self.held.entry(row.invocation.clone()).or_default();
                    file.entry(row.offset).or_default().extend(keys);
                }
            }
            true
        });
    }

    pub fn writes(&self, path: &[u8], offset: u64) -> bool {
        self.openings.get(path).is_some_and(|offsets| offsets.contains(&offset))
    }

    /// One invocation can expand several bodies. [`Bodies::writes`] is true
    /// when one of them is eligible, but a member of an opening that comes
    /// from a refused one still cannot move.
    pub fn writes_member(&self, path: &[u8], offset: u64, key: &Digest) -> bool {
        self.writes(path, offset)
            && !self
                .held
                .get(path)
                .and_then(|file| file.get(&offset))
                .is_some_and(|keys| keys.contains(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fold::{Derived, FoldOptions, Wraps, macro_openings};
    use slip_model::{
        migrate::{MigrateRule, ReadInstance},
        transform::Ownership,
    };
    fn use_at(lo: u64, path: &[u8], delivery: Delivery) -> BodyUse {
        BodyUse {
            lo,
            hi: lo + 6,
            replacement: (lo, lo + 6),
            name: "DECL".into(),
            invocation: path.to_vec(),
            offset: 8,
            line: 2,
            column: 3,
            names: BTreeSet::new(),
            delivery,
        }
    }
    fn join(file: &[u8], rows: &[Vec<BodyUse>], readings: &[ReadInstance]) -> Bodies {
        join_to(file, rows, readings, vec![b"acme".to_vec()])
    }

    fn join_to(
        file: &[u8],
        rows: &[Vec<BodyUse>],
        readings: &[ReadInstance],
        to: Vec<Vec<u8>>,
    ) -> Bodies {
        let mut facts = macro_openings::Facts::default();
        let mut bodies = Bodies::default();
        let rule = MigrateRule { from: vec![b"legacy".to_vec()], to };
        let ownership = Ownership {
            owned: vec![b"/src".to_vec()],
            readonly: vec![b"/dep".to_vec()],
            rebuilt: vec![b"/gen".to_vec()],
        };
        let options = FoldOptions::new(rule, ownership, Wraps::Wired, Derived::Unwired);
        let mut groups = vec![];
        for (i, instance) in readings.iter().enumerate() {
            facts.reading(file, i as u32, i);
            groups.push((
                ReadingFact { instances: vec![instance.clone()], ..ReadingFact::default() },
                i as u32,
            ));
        }
        for (i, uses) in rows.iter().enumerate() {
            bodies.read(file, i as u32, uses.clone());
        }
        bodies.join(&options, &BTreeMap::from([(file.to_vec(), groups)]), &facts, |_| true);
        bodies
    }

    #[test]
    fn wp468_all_copies_and_every_command() {
        let a = use_at(22, b"/src/a", Delivery::Opening(BTreeSet::from([Digest([1; 32])])));
        let b = use_at(22, b"/src/b", Delivery::Opening(BTreeSet::from([Digest([2; 32])])));
        let reads = [ReadInstance::default(), ReadInstance::default()];
        let file = b"/src/defs.h";
        let bodies = join(file, &[vec![a.clone()], vec![b.clone()]], &reads);
        assert_eq!(bodies.sites.len(), 1);
        let body = bodies.sites.values().next().unwrap();
        assert!(body.reason.is_none());
        assert_eq!(body.subjects.len(), 2);
        assert!(bodies.writes(b"/src/a", 8) && bodies.writes(b"/src/b", 8));
        for why in [
            "pasted",
            "stringized",
            "other_role",
            "dropped",
            "invoked",
            "record_gap",
            "directive_use",
        ] {
            let other = use_at(22, b"/src/b", Delivery::Other(why.into()));
            for rows in [
                vec![vec![a.clone()], vec![b.clone(), other.clone()]],
                vec![vec![b.clone(), other.clone()], vec![a.clone()]],
            ] {
                let held = join(file, &rows, &reads);
                assert!(held.openings.is_empty());
                let row = held.sites.values().next().unwrap();
                assert_eq!(row.reason.as_deref(), Some(why));
                assert_eq!(row.disagreement.as_ref(), Some(&other));
            }
        }
        for (reading, permitted) in [
            (ReadInstance::default(), false),
            (ReadInstance { opaque: true, ..ReadInstance::default() }, false),
            (ReadInstance { skipped: vec![(10, 30)], ..ReadInstance::default() }, true),
        ] {
            let result = join(file, &[vec![a.clone()]], &[ReadInstance::default(), reading]);
            assert_eq!(result.writes(b"/src/a", 8), permitted);
        }
    }

    /// Two bodies expand at one invocation, and only the first is eligible.
    /// A member both deliver, or only the refused one, cannot be written.
    #[test]
    fn wp571_an_eligible_body_does_not_write_a_refused_ones_members() {
        let [first, both, second, unlisted] = [1, 2, 3, 4].map(|n| Digest([n; 32]));
        let opening = |keys: &[Digest]| Delivery::Opening(keys.iter().copied().collect());
        let a = use_at(22, b"/src/a", opening(&[first, both]));
        let b = use_at(88, b"/src/a", opening(&[both, second]));
        let refused = use_at(88, b"/src/a", Delivery::Other("stringized".into()));
        let reads = [ReadInstance::default()];
        for (rows, writes) in [
            (vec![a.clone(), b.clone()], [true; 4]),
            (vec![a.clone(), b.clone(), refused.clone()], [true, false, false, true]),
            (vec![refused.clone(), b, a], [true, false, false, true]),
        ] {
            let bodies = join(b"/src/defs.h", &[rows], &reads);
            assert!(bodies.writes(b"/src/a", 8));
            let members = [first, both, second, unlisted];
            assert_eq!(members.map(|key| bodies.writes_member(b"/src/a", 8, &key)), writes);
            assert!(!bodies.writes_member(b"/src/b", 8, &first));
        }
    }

    #[test]
    fn wp468_ownership_and_separate_definitions() {
        let a = use_at(22, b"/src/a", Delivery::Opening(BTreeSet::from([Digest([1; 32])])));
        let b = use_at(22, b"/dep/b", Delivery::Opening(BTreeSet::from([Digest([2; 32])])));
        let c = use_at(88, b"/src/c", Delivery::Opening(BTreeSet::from([Digest([3; 32])])));
        let reads = [ReadInstance::default()];
        for (file, why) in [
            ("/src/h", "read_only_invocation"),
            ("/dep/h", "read_only_definition"),
            ("/gen/h", "generated_definition"),
        ] {
            let bodies = join(file.as_bytes(), &[vec![a.clone(), b.clone(), c.clone()]], &reads);
            assert_eq!(bodies.sites.len(), 2);
            let body = bodies.sites.values().next().unwrap();
            assert_eq!(body.reason.as_deref(), Some(why));
            assert_eq!(body.owned_entities.len(), 1);
            assert_eq!(body.owned_invocations.len(), 1);
            assert!(!bodies.writes(b"/src/a", 8));
            assert_eq!(bodies.writes(b"/src/c", 8), file == "/src/h");
        }
    }

    #[test]
    fn wp468_separate_end_generated_invocation_and_multi_component_destination() {
        let opening = Delivery::Opening(BTreeSet::from([Digest([1; 32])]));
        let owned = use_at(22, b"/src/a", opening.clone());
        let separate = use_at(22, b"/src/b", Delivery::Begin);
        let generated = use_at(22, b"/gen/b", opening);
        let file = b"/src/defs.h";
        let reads = [ReadInstance::default(), ReadInstance::default()];
        let multi = join_to(
            file,
            &[vec![owned.clone()]],
            &reads[..1],
            vec![b"acme".to_vec(), b"v2".to_vec()],
        );
        let pair = |other| join(file, &[vec![owned.clone()], vec![other]], &reads);
        for (result, why) in [
            (pair(separate), "separate_end"),
            (pair(generated), "generated_invocation"),
            (multi, "multi_component_rule"),
        ] {
            let body = result.sites.values().next().unwrap();
            assert_eq!(body.reason.as_deref(), Some(why));
            assert!(result.openings.is_empty());
        }
    }
}
