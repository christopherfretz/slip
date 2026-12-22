//! Reconcile the final cursor positions with what apply actually wrote.
//! Both measurements use Kiln's pre-image declaration locations. Neither
//! infers movement from write subjects: a reference to a held unit may itself be edited.
use super::{Digest, Ladders, Overlay, Site};
use slip_reduce::fold::Physical;
use slip_refactor::relocate::requalify::{Side, SiteProposal};
use std::collections::{BTreeMap, BTreeSet};

type Spans = BTreeSet<(u64, u64)>;
#[derive(Default)]
pub(super) struct Declarators {
    direct: BTreeMap<Vec<u8>, BTreeMap<Digest, Spans>>,
    carried: BTreeMap<Vec<u8>, BTreeSet<Digest>>,
}

impl Declarators {
    /// A block refusal is recorded on the opening token, while a name
    /// or leading cut can have its own refusal at the proposed write.
    pub(super) fn contains(&self, table: &Physical, key: Digest, at: &Site) -> bool {
        let (path, lo, hi) = match at {
            Site::Range(r) => (&r.path, r.lo, r.hi),
            Site::Insert(i) => (&i.path, i.at, i.at),
        };
        table.roots.get(path).is_some_and(|roots| {
            roots.iter().any(|root| {
                root.units.contains(&key)
                    && ((matches!(at, Site::Range(_)) && root.open == lo)
                        || root.sites.contains(&(lo, hi)))
            })
        }) || self
            .direct
            .get(path)
            .and_then(|keys| keys.get(&key))
            .is_some_and(|spans| spans.contains(&(lo, hi)))
    }

    pub fn observe(&mut self, s: &SiteProposal) {
        let Some(key) = s.declaration else { return };
        // The name in `void A::f()` reached via `using legacy::A`
        // remains spelled A when the class and using-declaration move.
        // Keep only follows an actual root write for that unit. It never
        // supplies movement evidence of its own.
        if s.proposal == "keep"
            && !s.found.is_empty()
            && s.found.iter().all(|(_, side)| *side == Side::M)
        {
            self.carried.entry(s.path.clone()).or_default().insert(key);
        } else {
            self.direct
                .entry(s.path.clone())
                .or_default()
                .entry(key)
                .or_default()
                .insert((s.lo.into(), s.hi.into()));
        }
    }
}

#[derive(Default)]
pub(super) struct Census {
    pub held: BTreeMap<Digest, &'static str>,
    pub applied: BTreeSet<Digest>,
}

impl Census {
    pub(super) fn account_wraps(
        &mut self,
        trials: &super::Trials,
        set: &slip_model::editset::EditSet,
        image: &Overlay,
    ) {
        for key in trials.wrapped_in(set, image) {
            self.applied.remove(&key);
        }
    }

    pub fn measure(
        table: &Physical,
        declarations: &Declarators,
        ladders: &Ladders,
        image: Option<&Overlay>,
    ) -> Self {
        let mut chosen: BTreeMap<&[u8], Spans> = BTreeMap::new();
        let mut reasons = BTreeMap::new();
        for (at, ladder) in &ladders.sites {
            if ladder.number() == 0 {
                if let Some(reason) = ladder.reasons.first() {
                    for key in &ladder.subjects {
                        reasons.entry(*key).or_insert(reason.name());
                    }
                }
                continue;
            }
            let (file, span) = match at {
                Site::Range(r) => (r.path.as_slice(), (r.lo, r.hi)),
                Site::Insert(i) => (i.path.as_slice(), (i.at, i.at)),
            };
            chosen.entry(file).or_default().insert(span);
        }
        let mut written: BTreeMap<&[u8], Spans> = BTreeMap::new();
        for file in image.into_iter().flat_map(|i| &i.files) {
            if file.pre != file.post {
                written
                    .insert(&file.path, file.spans.iter().map(|s| (s.pre_lo, s.pre_hi)).collect());
            }
        }
        // One obligation per opening, plus one for each qualified
        // declarator outside an opening. Repeated readings of one physical
        // declaration and multiple declarations in one root agree.
        let mut result = Self::default();
        let mut complete = BTreeMap::new();
        let mut require = |key: Digest, path: &[u8], alternatives: &Spans| {
            if chosen.get(path).is_none_or(|writes| writes.is_disjoint(alternatives)) {
                result.held.insert(key, reasons.get(&key).copied().unwrap_or("rung_zero"));
            }
            let covered =
                alternatives.iter().any(|at| written.get(path).is_some_and(|w| w.contains(at)));
            *complete.entry(key).or_insert(true) &= covered;
        };
        for (file, roots) in &table.roots {
            for root in roots {
                for &key in &root.units {
                    require(key, file, &root.sites);
                }
            }
        }
        for (file, keys) in &table.outside {
            for &key in keys {
                let mut found = false;
                for &at in
                    declarations.direct.get(file).and_then(|d| d.get(&key)).into_iter().flatten()
                {
                    if table
                        .roots
                        .get(file)
                        .is_some_and(|roots| roots.iter().any(|r| r.open <= at.0 && at.1 <= r.end))
                    {
                        continue;
                    }
                    require(key, file, &Spans::from([at]));
                    found = true;
                }
                if !found && !declarations.carried.get(file).is_some_and(|keys| keys.contains(&key))
                {
                    require(key, file, &Spans::new());
                }
            }
        }
        result.applied = complete.into_iter().filter_map(|(k, all)| all.then_some(k)).collect();
        result
    }
}

pub(super) fn check(
    reported: &[Digest],
    written: &BTreeSet<Digest>,
    stayers: &[Digest],
    owned: &BTreeSet<Digest>,
) -> Result<(), String> {
    let moved: BTreeSet<_> = reported.iter().copied().collect();
    let stayed: BTreeSet<_> = stayers.iter().copied().collect();
    let accounted: BTreeSet<_> = moved.union(&stayed).copied().collect();
    if moved == *written && reported.len() + stayers.len() == owned.len() && accounted == *owned {
        return Ok(());
    }
    let first = |mut keys: std::collections::btree_set::Difference<'_, Digest>| {
        keys.next().map_or_else(|| "-".to_owned(), ToString::to_string)
    };
    Err(format!(
        "migrate run: internal error: {} reported movers, {} moved by image, {} stayers, {} owned; first report-only {}, image-only {}, missing {}, extra {}",
        reported.len(),
        written.len(),
        stayers.len(),
        owned.len(),
        first(moved.difference(written)),
        first(written.difference(&moved)),
        first(owned.difference(&accounted)),
        first(accounted.difference(owned))
    ))
}

#[cfg(test)]
mod tests {
    use super::super::{Reason, site};
    use super::*;

    #[test]
    fn wp495_record_sides_rejects_a_mover_absent_from_the_image() {
        use super::super::{Counts, EditSet, ResultOfPass, Value, Winner, record_sides};
        use slip_model::{migrate::MigrateRule, transform::Ownership};
        use slip_reduce::fold::{Derived, FoldOptions, NoFiles, Wraps, fold};

        // Start with an empty basis and supply the provisional partition
        // directly. Only b has a declaration write in the winning image.
        struct Empty;
        impl slip_reduce::Shards for Empty {
            fn len(&self) -> usize {
                0
            }
            fn observer(&self, _: usize) -> Digest {
                unreachable!()
            }
            fn open(&self, _: usize) -> Result<Option<Vec<u8>>, String> {
                unreachable!()
            }
        }
        let mut options = FoldOptions::new(
            MigrateRule::parse("legacy", "acme").unwrap(),
            Ownership { owned: vec![b"/src".to_vec()], readonly: vec![], rebuilt: vec![] },
            Wraps::Wired,
            Derived::Unwired,
        );
        let mut partition = fold(&Empty, &BTreeMap::new(), &NoFiles, &mut options).unwrap();
        let (a, b) = (Digest([1; 32]), Digest([2; 32]));
        partition.mover_units = vec![a, b];
        let json = slip_model::json::parse(include_bytes!(
            "../../../../slip_model/tests/golden/editset.json"
        ))
        .unwrap();
        let set = EditSet::from_json(&json).unwrap();
        let result = ResultOfPass {
            judges: 0,
            withdrawal_bound: 1,
            trials: super::super::Trials::default(),
            ladders: Ladders::default(),
            census: Census { held: BTreeMap::new(), applied: BTreeSet::from([b]) },
            created: BTreeSet::new(),
            refutations: vec![],
            held: BTreeMap::new(),
            winner: Some(Winner {
                carried: None,
                set_id: slip_model::hash::content_digest(&set.to_bytes()),
                set,
                final_image: None,
                sites: BTreeSet::new(),
                rejected: None,
            }),
            stop: "refusal_free".into(),
            pins: BTreeSet::new(),
            counts: Counts::default(),
            report: Value::Null,
            explain: String::new(),
            gate: None,
            frozen: vec![],
            withdrawn: BTreeSet::new(),
        };
        let mut stderr = Vec::new();
        let code = record_sides(partition, &result, &mut BTreeMap::new(), &mut stderr).unwrap_err();
        assert_eq!(code, 70);
        let err = String::from_utf8(stderr).unwrap();
        assert!(
            err.starts_with(
                "slip: migrate run: internal error: 2 reported movers, 1 moved by image"
            ),
            "{err}"
        );
        assert!(err.contains(&format!("first report-only {a}, image-only -")), "{err}");
    }

    #[test]
    fn wp495_corrupt_movers_are_an_internal_error_even_at_equal_counts() {
        let (a, b) = (Digest([1; 32]), Digest([2; 32]));
        let owned = BTreeSet::from([a, b]);
        let applied = BTreeSet::from([b]);
        check(&[b], &applied, &[a], &owned).unwrap();
        let error = check(&[a], &applied, &[b], &owned).unwrap_err();
        assert!(error.contains("internal error: 1 reported movers, 1 moved by image"));
        assert!(error.contains(&format!("report-only {a}, image-only {b}")));
        assert!(check(&[b], &applied, &[b], &owned).is_err());
        assert!(check(&[b, b], &applied, &[a], &owned).is_err());
        assert!(check(&[b], &applied, &[], &owned).is_err());
    }

    const KEY: Digest = Digest([7; 32]);
    const FILE: &[u8] = b"/f.cpp";

    fn outside_declarator() -> (Physical, Ladders, Overlay) {
        use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
        use slip_reduce::fold::DeclarationRoot;
        use slip_reduce::ladder::{Base, Piece, Proposal, Proposals, Rung};

        let file = FILE.to_vec();
        let units = BTreeSet::from([KEY]);
        let mut table = Physical::default();
        table.roots.insert(
            file.clone(),
            vec![DeclarationRoot {
                open: 0,
                end: 30,
                units: units.clone(),
                sites: Spans::from([(10, 16)]),
            }],
        );
        table.outside.insert(file.clone(), units);
        let mut names = Declarators::default();
        names.direct.insert(file.clone(), BTreeMap::from([(KEY, Spans::from([(40, 49)]))]));
        let at = |lo, hi| site(FILE, lo, hi);
        assert!(names.contains(&table, KEY, &at(10, 16)));
        assert!(names.contains(&table, KEY, &at(40, 49)));
        assert!(!names.contains(&table, KEY, &at(40, 48)));
        assert!(!names.contains(&table, KEY, &at(75, 84)));
        for lo in [0, 10, 40] {
            assert!(!names.contains(&table, Digest([8; 32]), &at(lo, lo + 6)));
        }
        let mut proposals = Proposals::default();
        let mut spans = Vec::new();
        // The root, an out-of-line definition, and a reference all name
        // the same key. The last cannot back up the second.
        for (lo, hi) in [(10, 16), (40, 49), (75, 84)] {
            proposals.add(Proposal {
                site: site(FILE, lo, hi),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
                subjects: vec![KEY],
                unit: vec![],
            });
            spans.push(OverlaySpan { pre_lo: lo, pre_hi: hi, post_lo: lo, post_hi: hi });
        }
        let ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
        let image = Overlay {
            edits: Digest([0; 32]),
            files: vec![OverlayFile {
                path: file,
                pre: Content { content: Digest([1; 32]), size: 90 },
                post: Content { content: Digest([2; 32]), size: 90 },
                spans,
            }],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        };
        (table, ladders, image)
    }

    #[test]
    fn wp495_a_reference_write_never_covers_a_missing_external_declarator() {
        let (table, mut ladders, mut image) = outside_declarator();
        let file = FILE.to_vec();
        let units = BTreeSet::from([KEY]);
        let mut names = Declarators::default();
        names.direct.insert(file, BTreeMap::from([(KEY, Spans::from([(40, 49)]))]));
        let complete = Census::measure(&table, &names, &ladders, Some(&image));
        assert_eq!(complete.applied, units);
        assert!(complete.held.is_empty());
        image.files[0].spans.remove(1);
        let partial = Census::measure(&table, &names, &ladders, Some(&image));
        assert!(partial.applied.is_empty() && partial.held.is_empty());
        assert!(check(&[KEY], &partial.applied, &[], &units).is_err());
        ladders.undo(&site(FILE, 40, 49));
        let held = Census::measure(&table, &names, &ladders, Some(&image));
        assert_eq!(held.held[&KEY], "rung_zero");
        assert!(held.applied.is_empty());
    }

    // Only the opening and a reference were edited. A kept outside
    // declarator can follow the opening only through a known moving binding.
    fn unwritten_outside(proposal: &str, found: Vec<(Option<Digest>, Side)>) -> Census {
        let (table, mut ladders, mut image) = outside_declarator();
        image.files[0].spans.remove(1);
        // A second reading refused to spell this name. Only a keep
        // through a moving binding can survive the missing write.
        let at = site(FILE, 40, 49);
        ladders.undo(&at);
        ladders.sites.get_mut(&at).unwrap().reasons.insert(Reason::SpellRejected);
        let mut names = Declarators::default();
        names.observe(&SiteProposal {
            path: FILE.to_vec(),
            lo: 40,
            hi: 49,
            proposal: proposal.into(),
            declaration: Some(KEY),
            retained_spelling: None,
            found_breaks_h: false,
            found,
            found_refused: false,
            demanded: vec![],
            head: None,
        });
        Census::measure(&table, &names, &ladders, Some(&image))
    }

    #[test]
    fn wp495_reroot_declarator_needs_its_own_write_even_with_a_moving_binding() {
        let reroot = unwritten_outside("reroot", vec![(Some(KEY), Side::M)]);
        assert_eq!(reroot.held[&KEY], "spell_rejected");
        assert!(reroot.applied.is_empty());
    }

    #[test]
    fn wp495_kept_declarator_with_a_staying_binding_holds_the_unit() {
        let moving = unwritten_outside("keep", vec![(Some(KEY), Side::M)]);
        assert_eq!(moving.applied, BTreeSet::from([KEY]));
        assert!(moving.held.is_empty());
        for found in [
            vec![(Some(KEY), Side::S)],
            vec![(Some(KEY), Side::M), (Some(Digest([8; 32])), Side::S)],
        ] {
            let stayed = unwritten_outside("keep", found);
            assert_eq!(stayed.held[&KEY], "spell_rejected");
            assert!(stayed.applied.is_empty());
        }
    }

    #[test]
    fn wp495_kept_declarator_without_a_binding_holds_the_unit() {
        let unknown = unwritten_outside("keep", vec![]);
        assert_eq!(unknown.held[&KEY], "spell_rejected");
        assert!(unknown.applied.is_empty());
    }
}
