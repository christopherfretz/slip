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

    /// A failed parse cannot supply the final ownership rows. Join the
    /// same pre-image keys from the written and stationary root openings,
    /// restricted to diagnosed declarators with no alternative write left.
    pub fn split_diagnostics(
        &self,
        table: &Physical,
        image: &Overlay,
        ladders: &Ladders,
        failures: &BTreeMap<Site, &'static str>,
    ) -> BTreeSet<Digest> {
        let mut diagnosed = BTreeMap::<&[u8], Spans>::new();
        for (at, why) in failures {
            let Site::Range(r) = at else { continue };
            let l = &ladders.sites[at];
            if *why != "diagnostic"
                || l.unit.is_some()
                || l.number() == 0
                || l.number() != l.rungs().iter().filter(|(_, r)| *r != super::Rung::Base).count()
            {
                continue;
            }
            diagnosed.entry(&r.path).or_default().insert((r.lo, r.hi));
        }
        // Proposal subjects can include lookup candidates or omit the
        // actual declarator. Use every declaration at the attributed
        // extent, independent of proposal order. Scan each file once.
        let mut keys = BTreeSet::new();
        for (path, sites) in diagnosed {
            for (&key, spans) in self.direct.get(path).into_iter().flatten() {
                if !sites.is_disjoint(spans) {
                    keys.insert(key);
                }
            }
        }
        if keys.is_empty() {
            return keys;
        }
        let mut made = Vec::new();
        let mut fixed = Vec::new();
        for (path, roots) in &table.roots {
            let file = image.find(path).map(|i| &image.files[i]);
            for root in roots {
                if root.sites.is_empty() || root.units.is_disjoint(&keys) {
                    continue;
                }
                let moved = file.is_some_and(|f| {
                    f.pre != f.post
                        && f.spans.iter().any(|s| root.sites.contains(&(s.pre_lo, s.pre_hi)))
                });
                let side = if moved { &mut made } else { &mut fixed };
                side.extend(root.units.intersection(&keys).copied());
            }
        }
        made.sort_unstable();
        fixed.sort_unstable();
        slip_verify::ownership::ownership_joins(&made, &fixed, |k| *k, |k| *k)
            .map(|(m, _)| m[0])
            .collect()
    }

    pub fn observe(&mut self, s: &SiteProposal) {
        let Some(key) = s.declaration else { return };
        // The name in `void A::f()` reached via `using legacy::A`
        // remains spelled A when the class and using-declaration move.
        // Keep only follows an actual root write for that unit. It never
        // supplies movement evidence of its own.
        if s.proposal == "keep"
            && !s.entities.is_empty()
            && s.entities.iter().all(|(_, side)| *side == Side::M)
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
            // What lookup sees outside the root: a using-declaration.
            found: vec![(Some(Digest([9; 32])), Side::Out)],
            entities: found,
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

#[cfg(test)]
mod split_tests {
    use super::*;
    use crate::migrate_run::sweep::site;
    use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
    use slip_reduce::fold::DeclarationRoot;
    use slip_reduce::ladder::{Base, Piece, Proposal, Proposals, Rung};

    const KEY: Digest = Digest([1; 32]);
    const NEIGHBOUR: Digest = Digest([2; 32]);
    const PATH: &[u8] = b"/src/x.h";

    fn root(open: u64) -> DeclarationRoot {
        DeclarationRoot {
            open,
            end: open + 19,
            sites: Spans::from([(open, open + 6)]),
            units: BTreeSet::from([KEY, NEIGHBOUR]),
        }
    }

    fn fixture() -> (Declarators, Physical, Overlay, Proposal) {
        let path = PATH.to_vec();
        let proposal = Proposal {
            site: site(&path, 32, 33),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"legacy::y".to_vec())]))],
            subjects: vec![NEIGHBOUR],
            unit: vec![],
        };
        let mut d = Declarators::default();
        d.direct.insert(
            path.clone(),
            BTreeMap::from([(KEY, Spans::from([(32, 33)])), (NEIGHBOUR, Spans::from([(35, 36)]))]),
        );
        let mut table = Physical::default();
        table.roots.insert(path.clone(), vec![root(0), root(20)]);
        let image = Overlay {
            edits: KEY,
            files: vec![OverlayFile {
                path: path.clone(),
                pre: Content { size: 40, content: KEY },
                post: Content { size: 46, content: NEIGHBOUR },
                spans: vec![
                    OverlaySpan { pre_lo: 20, pre_hi: 26, post_lo: 20, post_hi: 24 },
                    OverlaySpan { pre_lo: 32, pre_hi: 33, post_lo: 30, post_hi: 39 },
                ],
            }],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        };
        image.validate().unwrap();
        (d, table, image, proposal)
    }

    fn reduce(offers: Proposals) -> Ladders {
        offers.reduce(|_, _| Base { rank: u32::MAX, start: false })
    }

    // WP-502. Both members must have a write or the unit starts at base
    // and the base check alone would make this test pass.
    #[test]
    fn wp502_atomic_declarator_leaves_the_split_to_unit_repair() {
        let (d, table, image, mut proposal) = fixture();
        let at = proposal.site.clone();
        let sibling = site(PATH, 35, 36);
        proposal.unit.push(sibling.clone());
        let mut offers = Proposals::default();
        offers.add(Proposal {
            site: sibling,
            rungs: proposal.rungs.clone(),
            subjects: vec![NEIGHBOUR],
            unit: vec![],
        });
        offers.add(proposal);
        let ladders = reduce(offers);
        assert!(ladders.sites[&at].unit.is_some());
        assert_eq!(ladders.sites[&at].number(), 1);
        let failures = BTreeMap::from([(at, "diagnostic")]);
        assert!(d.split_diagnostics(&table, &image, &ladders, &failures).is_empty());
    }

    #[test]
    fn wp502_base_only_observation_has_no_exhausted_write() {
        let (d, table, image, proposal) = fixture();
        let at = proposal.site;
        let mut offers = Proposals::default();
        offers.observe(at.clone(), &proposal.subjects, slip_model::edits::Reason::SpellRejected);
        let ladders = reduce(offers);
        assert_eq!(ladders.sites[&at].rungs().len(), 1);
        assert_eq!(ladders.sites[&at].number(), 0);
        let failures = BTreeMap::from([(at, "diagnostic")]);
        assert!(d.split_diagnostics(&table, &image, &ladders, &failures).is_empty());
    }

    #[test]
    fn wp502_unchanged_root_span_is_stationary() {
        let (d, table, mut image, proposal) = fixture();
        let failures = BTreeMap::from([(proposal.site.clone(), "diagnostic")]);
        let mut offers = Proposals::default();
        offers.add(proposal);
        let ladders = reduce(offers);
        assert_eq!(d.split_diagnostics(&table, &image, &ladders, &failures), BTreeSet::from([KEY]));
        let file = &mut image.files[0];
        file.post = file.pre;
        for span in &mut file.spans {
            span.post_lo = span.pre_lo;
            span.post_hi = span.pre_hi;
        }
        image.validate().unwrap();
        assert!(d.split_diagnostics(&table, &image, &ladders, &failures).is_empty());
    }

    #[test]
    fn wp502_only_the_diagnosed_declaration_in_both_root_streams_repairs() {
        let (d, mut table, image, proposal) = fixture();
        let path = PATH.to_vec();
        let at = proposal.site.clone();
        let mut offers = Proposals::default();
        offers.add(proposal);
        let mut ladders = reduce(offers);
        let failures = BTreeMap::from([(at.clone(), "diagnostic")]);
        let named = |table: &Physical, l: &Ladders, fs: &BTreeMap<Site, &'static str>| {
            d.split_diagnostics(table, &image, l, fs)
        };
        assert_eq!(named(&table, &ladders, &failures), BTreeSet::from([KEY]));
        // A split without a parse diagnostic belongs to ordinary
        // ownership verification. Counts and unobserved slots supply no
        // declaration evidence, nor can any other kind of site failure.
        assert!(named(&table, &ladders, &BTreeMap::new()).is_empty());
        for cause in ["binding", "finding", "stale", "site_unobserved"] {
            assert!(named(&table, &ladders, &BTreeMap::from([(at.clone(), cause)])).is_empty());
        }
        // A root with no recorded name cannot prove a stationary
        // declaration. Neither can an unrelated stationary name.
        let first = &mut table.roots.get_mut(&path).unwrap()[0];
        first.sites.clear();
        assert!(named(&table, &ladders, &failures).is_empty());
        let first = &mut table.roots.get_mut(&path).unwrap()[0];
        first.sites.insert((0, 6));
        first.units.remove(&KEY);
        assert!(named(&table, &ladders, &failures).is_empty());
        // Both declarations in a single applied opening. The same
        // diagnostic exhausts the site, but only the ordinary cursor
        // steps back to base, without a unit pin.
        table.roots.get_mut(&path).unwrap().remove(0);
        assert!(named(&table, &ladders, &failures).is_empty());
        assert!(ladders.advance(&at));
        assert_eq!(ladders.sites[&at].number(), 0);
        table.roots.get_mut(&path).unwrap().push(root(0));
        assert!(named(&table, &ladders, &failures).is_empty());
    }
}
