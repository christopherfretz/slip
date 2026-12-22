//! The same declaration has a ruled key in the judge and an unruled
//! unit id in the next survey. Keep that identity with the write that
//! supplied it. Only a surviving write can contribute to the final DECL.
use super::{BTreeMap, BTreeSet, Digest, EditSet, Site, Value, json_obj, json_u64, physical};

#[derive(Clone)]
struct Source {
    pass: u64,
    repair: &'static str,
    site: Site,
    unit: Digest,
}

#[derive(Clone, Default)]
pub(in crate::migrate_run) struct Creations(BTreeMap<Digest, Source>);

impl Creations {
    pub fn advance(
        mut self,
        pass: u64,
        flat: &EditSet,
        trials: &super::super::repairs::Trials,
        keys: &BTreeSet<Digest>,
        links: &BTreeSet<(Digest, Digest)>,
    ) -> Result<Self, String> {
        if self.is_empty() && keys.is_empty() {
            return Ok(self);
        }
        self.retain_live(flat);
        for (site, repair, key) in trials.sources() {
            if !keys.contains(&key) || !live(flat, pass, site) {
                continue;
            }
            let mut units = links.iter().filter(|(k, _)| *k == key).map(|&(_, unit)| unit);
            let Some(unit) = units.next().filter(|_| units.next().is_none()) else {
                return Err(format!(
                    "pass {pass}: no unique post-image unit for created key {key}"
                ));
            };
            if let Some((other, source)) = self.0.iter().find(|(k, s)| s.unit == unit || **k == key)
                && (*other != key || source.unit != unit)
            {
                return Err(format!(
                    "pass {pass}: created unit {unit} conflicts with pass {} key {other}",
                    source.pass
                ));
            }
            self.0.entry(key).or_insert_with(|| Source { pass, repair, site: site.clone(), unit });
        }
        if let Some(key) = keys.iter().find(|k| !self.0.contains_key(k)) {
            return Err(format!("pass {pass}: no insertion for created key {key}"));
        }
        Ok(self)
    }

    #[cfg(test)]
    pub(super) fn lose_insertion_rank(&mut self) {
        for source in self.0.values_mut() {
            let Site::Insert(slot) = &mut source.site else { panic!() };
            slot.rank += 1;
        }
    }

    pub fn retain_live(&mut self, flat: &EditSet) {
        self.0.retain(|_, source| live(flat, source.pass, &source.site));
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn keys(&self) -> BTreeSet<Digest> {
        self.0.keys().copied().collect()
    }

    pub fn units(&self) -> BTreeSet<Digest> {
        self.0.values().map(|s| s.unit).collect()
    }

    pub fn unprojectable(&self, pass: u64) -> String {
        let mut reason = String::from("unprojectable_obligations");
        for s in self.0.values() {
            use std::fmt::Write as _;
            let _ = write!(reason, " (pass {pass}, unit {} created in pass {})", s.unit, s.pass);
        }
        reason
    }

    pub fn report(&self, doc: &mut Value, published: &[Digest]) {
        let rows: Vec<_> = self
            .0
            .iter()
            .filter(|(k, _)| published.binary_search(k).is_ok())
            .map(|(key, s)| {
                json_obj(vec![
                    ("key", Value::Str(key.to_string())),
                    ("unit", Value::Str(s.unit.to_string())),
                    ("pass", json_u64(s.pass)),
                    ("repair", Value::Str(s.repair.into())),
                    ("insertion", super::super::blame::location(&s.site)),
                ])
            })
            .collect();
        if !rows.is_empty()
            && let Value::Object(fields) = doc
        {
            fields.push(("created_units".into(), Value::Array(rows)));
        }
    }
}

// Cancelled origins are history only. File indices can change at every composition.
fn live(flat: &EditSet, pass: u64, site: &Site) -> bool {
    flat.flat
        .iter()
        .flat_map(|f| &f.provenance)
        .flat_map(|p| &p.origins)
        .any(|o| o.pass == pass && o.insertion.is_some() && physical(flat, *o) == *site)
}

impl Creations {
    // A candidate in text born in an earlier pass has no original range.
    // Require one exact origin for the whole insertion and a Keep of
    // every byte, including the bytes on both sides of the candidate.
    pub(super) fn local_reading(
        &self,
        prior: &EditSet,
        file: &slip_model::overlay::OverlayFile,
        next: &slip_model::overlay::OverlayFile,
        pre: (u64, u64),
        post: (u64, u64),
    ) -> bool {
        if file.post != next.pre || next.kept_post_range(pre.0, pre.1) != Some(post) {
            return false;
        }
        let Some(span) = file
            .spans
            .iter()
            .find(|s| s.pre_lo == s.pre_hi && s.post_lo <= pre.0 && pre.1 <= s.post_hi)
        else {
            return false;
        };
        if next.kept_post_range(span.post_lo, span.post_hi).is_none() {
            return false;
        }
        let Some(flat) = &prior.flat else { return false };
        prior.edits.iter().zip(&flat.provenance).any(|(edit, provenance)| {
            let [origin] = provenance.origins.as_slice() else { return false };
            edit.lo == span.pre_lo
                && edit.hi == span.pre_hi
                && prior.files[edit.file as usize].path == file.path
                && self
                    .0
                    .values()
                    .any(|s| s.pass == origin.pass && s.site == physical(prior, *origin))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::edits::{Piece, Side, TokenRange};
    use slip_model::editset::{Edit, EditProvenance, InsertionOrigin, ProvenanceSite};
    use slip_model::overlay::{Content, OverlayFile, OverlaySpan};

    const KEY: Digest = Digest([6; 32]);
    const UNIT: Digest = Digest([7; 32]);

    fn import() -> (Creations, EditSet, OverlayFile, OverlayFile) {
        let mut flat = super::super::original_image(KEY, UNIT);
        let old = Content { size: 8, content: KEY };
        let banked = Content { size: 28, content: UNIT };
        let path = b"/header.h".to_vec();
        flat.files.push(slip_model::FileRef {
            path: path.clone(),
            size: old.size,
            content: old.content,
        });
        flat.edits.push(Edit {
            file: 0,
            lo: 5,
            hi: 5,
            pieces: vec![Piece::Literal(b"using ::acme::thing;".to_vec())],
            subjects: vec![],
            tiers: 1,
            macro_site: None,
            notes: vec![],
            observers: 1,
            votes: 1,
            first: vec![UNIT],
        });
        let origin = ProvenanceSite {
            pass: 1,
            file: 0,
            lo: 5,
            hi: 5,
            rung: 1,
            insertion: Some(InsertionOrigin {
                at: 5,
                side: Side::After,
                rank: 2,
                token: TokenRange { lo: 4, hi: 5 },
                inline: true,
            }),
        };
        flat.flat
            .as_mut()
            .unwrap()
            .provenance
            .push(EditProvenance { origins: vec![origin], ..EditProvenance::default() });
        let source =
            Source { pass: 1, repair: "forwarder", site: physical(&flat, origin), unit: UNIT };
        let prior = OverlayFile {
            path: path.clone(),
            pre: old,
            post: banked,
            spans: vec![OverlaySpan { pre_lo: 5, pre_hi: 5, post_lo: 5, post_hi: 25 }],
        };
        let next = OverlayFile { path, pre: banked, post: banked, spans: vec![] };
        (Creations([(KEY, source)].into()), flat, prior, next)
    }

    #[test]
    fn wp530_only_one_live_insertion_in_the_exact_next_input_covers_a_reading() {
        let (created, mut flat, prior, mut next) = import();
        let kept = |flat: &EditSet, next: &OverlayFile| {
            created.local_reading(flat, &prior, next, (19, 24), (19, 24))
        };
        assert!(kept(&flat, &next));
        // A byte-for-byte Keep, but in a different input of the same size.
        next.pre.content = Digest([8; 32]);
        next.post = next.pre;
        assert!(!kept(&flat, &next));
        next.pre = prior.post;
        next.post = prior.post;
        assert!(kept(&flat, &next));

        // Preserve the valid origin at the end. Another contributor
        // prevents assigning this entire span to the forwarder.
        let origins = &mut flat.flat.as_mut().unwrap().provenance[0].origins;
        let mut other = origins[0];
        other.insertion.as_mut().unwrap().rank = 1;
        assert!(other < origins[0]);
        origins.insert(0, other);
        assert!(!kept(&flat, &next));
    }

    const SHADOW: Digest = Digest([9; 32]);
    const SHADOW_UNIT: Digest = Digest([10; 32]);

    fn forwarder(flat: &EditSet) -> crate::migrate_run::repairs::Trials {
        let origin = flat.flat.as_ref().unwrap().provenance[0].origins[0];
        crate::migrate_run::repairs::Trials::test_forwarder(physical(flat, origin), [KEY, SHADOW])
    }

    #[test]
    fn wp530_same_slot_in_another_pass_cannot_supply_a_creation() {
        let (_, flat, _, _) = import();
        let trial = forwarder(&flat);
        let links = BTreeSet::from([(KEY, UNIT), (SHADOW, SHADOW_UNIT)]);
        let keys = BTreeSet::from([KEY, SHADOW]);
        let advance = |pass| Creations::default().advance(pass, &flat, &trial, &keys, &links);
        let created = advance(1).unwrap();
        assert_eq!(created.units(), [UNIT, SHADOW_UNIT].into());
        assert_eq!(created.keys(), keys);
        assert_eq!(advance(2).err(), Some(format!("pass 2: no insertion for created key {KEY}")));
    }

    #[test]
    fn wp530_two_post_image_units_cannot_identify_one_created_key() {
        let (_, flat, _, _) = import();
        let trial = forwarder(&flat);
        let links = [(KEY, UNIT), (KEY, Digest([8; 32])), (SHADOW, SHADOW_UNIT)].into();
        let got = Creations::default().advance(1, &flat, &trial, &[KEY, SHADOW].into(), &links);
        assert_eq!(
            got.err(),
            Some(format!("pass 1: no unique post-image unit for created key {KEY}"))
        );
    }

    #[test]
    fn wp530_an_earlier_key_and_unit_must_still_agree() {
        let (created, mut flat, _, _) = import();
        let trial = forwarder(&flat);
        let origins = &mut flat.flat.as_mut().unwrap().provenance[0].origins;
        origins.push(ProvenanceSite { pass: 2, ..origins[0] });
        let keys = BTreeSet::from([KEY, SHADOW]);
        let advance = |unit| {
            let links = [(KEY, unit), (SHADOW, SHADOW_UNIT)].into();
            created.clone().advance(2, &flat, &trial, &keys, &links)
        };
        let carried = advance(UNIT).unwrap();
        assert_eq!(carried.0[&KEY].pass, 1);
        assert_eq!(carried.0[&SHADOW].pass, 2);
        let other = Digest([8; 32]);
        assert_eq!(
            advance(other).err(),
            Some(format!("pass 2: created unit {other} conflicts with pass 1 key {KEY}"))
        );
    }

    #[test]
    fn wp530_changed_insertion_cannot_keep_a_local_reading() {
        let (created, flat, prior, mut next) = import();
        let kept =
            |c: &Creations, n: &OverlayFile| c.local_reading(&flat, &prior, n, (19, 24), (19, 24));
        assert!(kept(&created, &next));
        assert!(!kept(&Creations::default(), &next));
        // Change just the qualifier, leaving the candidate itself untouched.
        next.spans.push(OverlaySpan { pre_lo: 13, pre_hi: 17, post_lo: 13, post_hi: 17 });
        next.post.content = Digest([8; 32]);
        assert_eq!(next.kept_post_range(19, 24), Some((19, 24)));
        assert!(!kept(&created, &next));
        let reason = created.unprojectable(2);
        assert!(
            reason.contains(&UNIT.to_string())
                && reason.contains("pass 2")
                && reason.contains("pass 1")
        );
    }

    #[test]
    fn wp530_cancelled_insertion_stops_authorizing_created_keys() {
        let (mut created, mut flat, _, _) = import();
        created.retain_live(&flat);
        assert_eq!(created.keys(), [KEY].into());
        let history = flat.flat.as_mut().unwrap();
        history.cancelled.append(&mut history.provenance);
        flat.edits.clear();
        created.retain_live(&flat);
        assert!(created.keys().is_empty());
        assert!(created.units().is_empty());
    }

    #[test]
    fn wp530_a_surviving_frame_reports_only_the_published_imports() {
        // Replay can discard a write within a frame, without dropping
        // the frame itself. Its historical creation is still recorded.
        let (created, _, _, _) = import();
        let mut summary = json_obj(vec![]);
        created.report(&mut summary, &[]);
        assert!(summary.get("created_units").is_none());
        created.report(&mut summary, &[KEY]);
        let rows = summary.get("created_units").unwrap().as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get("key"), Some(&Value::Str(KEY.to_string())));
    }

    #[test]
    fn wp530_missing_origin_refuses_only_the_later_bank() {
        let (created, flat, _, _) = import();
        let missing = Digest([8; 32]);
        let trial = created
            .clone()
            .advance(
                2,
                &flat,
                &crate::migrate_run::repairs::Trials::default(),
                &[missing].into(),
                &BTreeSet::new(),
            )
            .map_err(super::super::Failure::Input);
        let mut cause = String::new();
        let accepted = super::super::reconcile(2, trial, &mut cause).unwrap();
        assert!(accepted.is_none());
        assert!(
            cause.contains(&missing.to_string())
                && cause.contains("pass 2")
                && cause.contains("bank 1")
        );
        assert_eq!(created.keys(), [KEY].into());
        assert_eq!(created.units(), [UNIT].into());
    }
}
