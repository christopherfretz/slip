//! The judge records the actual side of each declaration. Separately,
//! follow the pre-image declarations to the spans apply wrote, including
//! tokens delivered through a macro. Sites explain a stay and audit a
//! write. A missing site does not decide which namespace owns the entity.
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
pub(in crate::migrate_run) struct Census {
    pub held: BTreeMap<Digest, &'static str>,
    pub applied: BTreeSet<Digest>,
    pub findings: BTreeMap<Digest, (usize, usize)>,
    unselected: BTreeMap<(Vec<u8>, u64, u64), BTreeSet<Digest>>,
    pub without_span: BTreeSet<Digest>,
    /// The movers whose openings the map left as they are for a refusal.
    pub refused: super::unwritten::Movers,
    pub missing: bool,
}

fn written_spans(image: Option<&Overlay>) -> BTreeMap<&[u8], Spans> {
    let mut written = BTreeMap::new();
    for file in image.into_iter().flat_map(|i| &i.files) {
        if file.pre != file.post {
            written.insert(
                file.path.as_slice(),
                file.spans.iter().map(|s| (s.pre_lo, s.pre_hi)).collect(),
            );
        }
    }
    written
}

impl Census {
    // A span audit alone cannot credit an identity or an abandoned pass.
    // Use this same set for the stayer reasons and both final inventories.
    pub(super) fn published(&self, winner: bool, stop: &str) -> &BTreeSet<Digest> {
        static EMPTY: BTreeSet<Digest> = BTreeSet::new();
        if winner && stop != "base_verified" { &self.applied } else { &EMPTY }
    }

    pub(super) fn reconcile(
        &mut self,
        evidence: &crate::verify_diagnostics::Evidence,
        owned: &BTreeSet<Digest>,
        ladders: &Ladders,
        history: &BTreeMap<Site, Vec<(u64, usize, &'static str)>>,
    ) {
        self.missing = evidence.missing;
        let written = std::mem::take(&mut self.applied);
        for key in owned {
            if !self.missing && evidence.placement.get(key) == Some(&true) {
                self.held.remove(key);
                self.applied.insert(*key);
                if !written.contains(key) {
                    self.without_span.insert(*key);
                }
            } else {
                self.held.entry(*key).or_insert("unexplained");
            }
        }
        // Indices address this round's site and its last refuted nonzero
        // rung. An initial refusal has no such finding and retains its cause.
        for (index, (at, ladder)) in ladders.sites.iter().enumerate() {
            if ladder.number() != 0 {
                continue;
            }
            let Some(finding) =
                history.get(at).and_then(|rows| rows.iter().rposition(|r| r.1 != 0))
            else {
                continue;
            };
            let (file, lo, hi, _) = super::coordinates(at);
            let Some(keys) = self.unselected.get(&(file.to_vec(), lo, hi)) else { continue };
            for key in keys {
                if let Some(reason) = self.held.get_mut(key) {
                    *reason = "rung_zero";
                    self.findings.entry(*key).or_insert((index, finding));
                }
            }
        }
    }

    pub(super) fn report(&self, report: &mut super::Value) {
        use super::Value;
        let Value::Object(fields) = report else { return };
        fields.push(("placement_missing".into(), Value::Bool(self.missing)));
        fields.push((
            "moved_without_span".into(),
            Value::Array(self.without_span.iter().map(|key| Value::Str(key.to_string())).collect()),
        ));
    }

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

    pub(super) fn measure(
        table: &Physical,
        declarations: &Declarators,
        ladders: &Ladders,
        image: Option<&Overlay>,
    ) -> Self {
        let mut chosen: BTreeMap<&[u8], Spans> = BTreeMap::new();
        let mut reasons = BTreeMap::new();
        for (at, ladder) in &ladders.sites {
            let (file, span) = match at {
                Site::Range(r) => (r.path.as_slice(), (r.lo, r.hi)),
                Site::Insert(i) => (i.path.as_slice(), (i.at, i.at)),
            };
            if ladder.number() == 0 {
                if let Some(reason) = ladder.reasons.first() {
                    // A refusal may address the opening keyword rather
                    // than its namespace token. It records the subjects
                    // whose declaration could not be written there.
                    for &key in &ladder.subjects {
                        reasons.entry((file, key, span.0)).or_insert(reason.name());
                    }
                }
            } else {
                chosen.entry(file).or_default().insert(span);
            }
        }
        let written = written_spans(image);
        // One obligation per opening, plus one for each qualified
        // declarator outside an opening. Repeated readings of one physical
        // declaration and multiple declarations in one root agree.
        // A namespace emitted by a macro has an opening at the expansion,
        // but its namespace token is written in the replacement list. Join
        // by the exact invocation and delivered key. A second root for the
        // same key still has its own independent obligation.
        let mut deliveries = BTreeMap::<_, BTreeSet<_>>::new();
        for (token, body) in &table.bodies.sites {
            if body.reason.is_some() {
                continue;
            }
            for row in &body.observations {
                if let slip_model::migrate::body::Delivery::Opening(keys) = &row.delivery {
                    for &key in keys {
                        deliveries
                            .entry((row.invocation.as_slice(), row.offset, key))
                            .or_default()
                            .insert(token);
                    }
                }
            }
        }
        let mut result = Self::default();
        let mut complete = BTreeMap::new();
        let mut require = |key: Digest, path: &[u8], alternatives: &Spans, open: Option<u64>| {
            if chosen.get(path).is_none_or(|writes| writes.is_disjoint(alternatives)) {
                for &(lo, hi) in alternatives {
                    result.unselected.entry((path.to_vec(), lo, hi)).or_default().insert(key);
                }
                if let Some(&reason) = open
                    .into_iter()
                    .chain(alternatives.iter().map(|p| p.0))
                    .find_map(|offset| reasons.get(&(path, key, offset)))
                {
                    result.held.insert(key, reason);
                }
            }
            let covered =
                alternatives.iter().any(|at| written.get(path).is_some_and(|w| w.contains(at)));
            *complete.entry(key).or_insert(true) &= covered;
        };
        let mut rooted_friends = BTreeMap::<Digest, BTreeSet<Digest>>::new();
        for (file, roots) in &table.roots {
            for root in roots {
                for &key in &root.units {
                    if let Some(writers) = table.friend_writers.get(&key) {
                        rooted_friends
                            .entry(key)
                            .or_default()
                            .extend(writers.intersection(&root.units));
                    }
                    if let Some(tokens) = deliveries.get(&(file.as_slice(), root.open, key)) {
                        for token in tokens {
                            require(key, &token.path, &Spans::from([(token.lo, token.hi)]), None);
                        }
                    } else {
                        require(key, file, &root.sites, Some(root.open));
                    }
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
                    require(key, file, &Spans::from([at]), None);
                    found = true;
                }
                // MembersFact propagates a class's outside status to the
                // friends its text writes. A qualified member definition
                // does not redeclare those friends. The opening above
                // already requires a write for each of them. Still require
                // every actual out-of-line friend declarator separately.
                if !found
                    && rooted_friends.get(&key).is_none_or(|writers| writers.is_disjoint(keys))
                    && !declarations.carried.get(file).is_some_and(|keys| keys.contains(&key))
                {
                    require(key, file, &Spans::new(), None);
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
    use super::super::{Reason, ResultOfPass, record_sides, site};
    use super::*;
    use slip_reduce::fold::FoldOutput;

    #[test]
    fn wp501_identity_and_abandonment_cannot_credit_a_span() {
        let mut audit = Census::default();
        let key = Digest([9; 32]);
        audit.applied.insert(key);
        assert!(audit.published(true, "refusal_free").contains(&key));
        assert!(audit.published(true, "base_verified").is_empty());
        assert!(audit.published(false, "pass_abandoned").is_empty());
    }

    fn winning_pass() -> (FoldOutput, ResultOfPass) {
        use super::super::{Counts, EditSet, Value, Winner};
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
            census: Census { applied: BTreeSet::from([b]), ..Census::default() },
            created: BTreeSet::new(),
            aliases: BTreeSet::new(),
            created_units: BTreeSet::new(),
            renamed: BTreeSet::new(),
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
            withdrawal_start: None,
        };
        (partition, result)
    }

    #[test]
    fn wp501_only_a_proven_refutation_refines_an_unpinned_base_hold() {
        use super::super::Hold;

        let pin = Digest([3; 32]);
        for (reason, via, pinned, proof, expected) in [
            ("base", None, false, true, "rung_zero"),
            ("base", None, false, false, "base"),
            ("base", Some(pin), false, true, "base"),
            ("base", None, true, true, "base"),
            ("spell_rejected", None, false, true, "spell_rejected"),
            ("shared_write", Some(pin), false, true, "shared_write"),
        ] {
            let (partition, mut pass) = winning_pass();
            let [a, b] = partition.mover_units[..] else { unreachable!() };
            let at = site(b"/use.cpp", 11, 17);
            pass.held.insert(a, Hold { site: at.clone(), pin: via, reason });
            if pinned {
                pass.pins.insert(a);
            }
            pass.census.held.insert(a, if proof { "rung_zero" } else { "unexplained" });
            if proof {
                pass.census.findings.insert(a, (1, 0));
            }
            let fold =
                record_sides(partition, &pass, &mut BTreeMap::new(), &mut Vec::new()).unwrap();
            assert_eq!(fold.mover_units, [b]);
            assert_eq!(fold.stayer_units, [a]);
            let [why] = &fold.stay_why[..] else { unreachable!() };
            assert_eq!(why.arm, expected);
            assert_eq!(why.at, Some((b"/use.cpp".to_vec(), 11)));
            assert_eq!(
                why.via.iter().map(|v| v.0).collect::<Vec<_>>(),
                via.into_iter().collect::<Vec<_>>()
            );
            assert_eq!(pass.held[&a].site, at);
            assert_eq!(pass.held[&a].reason, reason);
            assert_eq!(pass.held[&a].pin, via);
        }
    }

    /// Spec §9, WP-726. The refusal of its opening replaces the bare `base`,
    /// and nothing that says more.
    #[test]
    fn only_a_bare_base_hold_is_named_with_the_refusal_of_the_opening() {
        use super::super::{Hold, coordinates};

        let pin = Digest([3; 32]);
        let (used, opened) = (site(b"/use.cpp", 11, 17), site(b"/a.h", 20, 26));
        for (reason, via, pinned, proof, expected, at) in [
            ("base", None, false, false, "stay_not_honoured", &opened),
            ("base", None, false, true, "rung_zero", &used),
            ("base", Some(pin), false, false, "base", &used),
            ("base", None, true, false, "base", &used),
            ("spell_rejected", None, false, false, "spell_rejected", &used),
        ] {
            let (partition, mut pass) = winning_pass();
            let a = partition.mover_units[0];
            pass.held.insert(a, Hold { site: used.clone(), pin: via, reason });
            pass.pins.extend(pinned.then_some(a));
            pass.census.held.insert(a, "unexplained");
            pass.census.findings.extend(proof.then_some((a, (1, 0))));
            pass.census.refused.insert(a, ("stay_not_honoured".into(), opened.clone()));
            let fold =
                record_sides(partition, &pass, &mut BTreeMap::new(), &mut Vec::new()).unwrap();
            let [why] = &fold.stay_why[..] else { unreachable!() };
            assert_eq!(why.arm, expected);
            let (path, lo, _, _) = coordinates(at);
            assert_eq!(why.at, Some((path.to_vec(), lo)), "{expected}");
        }
    }

    #[test]
    fn wp495_record_sides_rejects_a_mover_absent_from_the_image() {
        let (partition, result) = winning_pass();
        let a = partition.mover_units[0];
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

    // The provisional stayer actually moved. The other key has no
    // placement vote at all, even though a span appears to cover it.
    fn moved_stayer() -> (FoldOutput, ResultOfPass, Digest, Digest) {
        use crate::verify_diagnostics::Evidence;
        use slip_reduce::fold::StayWhy;

        let (mut partition, mut result) = winning_pass();
        let b = partition.mover_units.pop().unwrap();
        let a = partition.mover_units[0];
        partition.stayer_units.push(b);
        partition.stay_why.push(StayWhy {
            key: b,
            name: "legacy::b".into(),
            rule: Some(slip_model::migrate::StayReason::S6Pin),
            arm: "pin".into(),
            via: vec![],
            via_count: 0,
            at: None,
        });
        result.census.applied = BTreeSet::from([a]);
        let mut evidence = Evidence::new();
        evidence.observe(Some(vec![(b, true)]));
        result.census.reconcile(
            &evidence,
            &BTreeSet::from([a, b]),
            &result.ladders,
            &BTreeMap::new(),
        );
        (partition, result, a, b)
    }

    #[test]
    fn wp501_record_sides_credits_a_provisional_stayer_but_not_unknown_placement() {
        let (partition, result, a, b) = moved_stayer();
        assert_eq!(result.census.held, BTreeMap::from([(a, "unexplained")]));
        assert_eq!(result.census.applied, BTreeSet::from([b]));
        assert_eq!(result.census.without_span, BTreeSet::from([b]));
        let mut stderr = Vec::new();
        let reported = record_sides(partition, &result, &mut BTreeMap::new(), &mut stderr).unwrap();
        assert!(stderr.is_empty());
        assert_eq!(reported.mover_units, [b]);
        assert_eq!(reported.stayer_units, [a]);
        let [why] = reported.stay_why.as_slice() else { panic!("{:?}", reported.stay_why) };
        assert_eq!((why.key, why.arm.as_str(), why.rule), (a, "unexplained", None));
    }

    #[test]
    fn wp501_record_sides_rejects_credit_for_an_unknown_placement() {
        let (partition, mut result, a, _) = moved_stayer();
        // Corrupt only the image inventory. Reporting must still hold a.
        result.census.applied.insert(a);
        let mut stderr = Vec::new();
        let code = record_sides(partition, &result, &mut BTreeMap::new(), &mut stderr).unwrap_err();
        assert_eq!(code, 70);
        let err = String::from_utf8(stderr).unwrap();
        assert!(err.contains("internal error: 1 reported movers, 2 moved by image"), "{err}");
        assert!(err.contains(&format!("first report-only -, image-only {a}")), "{err}");
    }

    #[test]
    fn wp501_record_sides_rejects_swapped_partitions_at_equal_counts() {
        let (partition, mut result, a, b) = moved_stayer();
        result.census.held = BTreeMap::from([(b, "unexplained")]);
        let mut stderr = Vec::new();
        let code = record_sides(partition, &result, &mut BTreeMap::new(), &mut stderr).unwrap_err();
        assert_eq!(code, 70);
        let err = String::from_utf8(stderr).unwrap();
        assert!(err.contains("internal error: 1 reported movers, 1 moved by image"), "{err}");
        assert!(err.contains(&format!("first report-only {a}, image-only {b}")), "{err}");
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
    fn wp495_macro_delivery_covers_only_its_own_opening_and_key() {
        use slip_model::migrate::body::{BodyUse, Delivery};
        use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
        use slip_reduce::fold::{Body, DeclarationRoot};
        use slip_reduce::ladder::{Base, Piece, Proposal, Proposals, Range, Rung};

        let key = Digest([7; 32]);
        let other = Digest([8; 32]);
        let token = Range { path: b"/defs.h".to_vec(), lo: 24, hi: 30 };
        let mut body = Body::default();
        body.observations.insert(BodyUse {
            lo: 24,
            hi: 30,
            replacement: (14, 48),
            name: "DECL".into(),
            invocation: b"/a.cpp".to_vec(),
            offset: 8,
            line: 2,
            column: 1,
            names: BTreeSet::new(),
            delivery: Delivery::Opening(BTreeSet::from([key])),
        });
        let mut table = Physical::default();
        table.bodies.sites.insert(token.clone(), body);
        let mut proposals = Proposals::default();
        proposals.add(Proposal {
            site: Site::Range(token.clone()),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
            subjects: vec![key],
            unit: vec![],
        });
        let ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
        let mut image = Overlay {
            edits: Digest([0; 32]),
            files: vec![OverlayFile {
                path: token.path.clone(),
                pre: Content { content: Digest([1; 32]), size: 48 },
                post: Content { content: Digest([2; 32]), size: 46 },
                spans: vec![OverlaySpan { pre_lo: 24, pre_hi: 30, post_lo: 24, post_hi: 28 }],
            }],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        };
        let root = |open, k| DeclarationRoot {
            open,
            end: open + 6,
            units: BTreeSet::from([k]),
            sites: Spans::from([(open, open + 6)]),
        };
        for (file, opening, subject, covered) in [
            (b"/a.cpp", 8, key, true),
            (b"/b.cpp", 8, key, false),
            (b"/a.cpp", 9, key, false),
            (b"/a.cpp", 8, other, false),
        ] {
            table.roots = BTreeMap::from([(file.to_vec(), vec![root(opening, subject)])]);
            let m = Census::measure(&table, &Declarators::default(), &ladders, Some(&image));
            assert_eq!(m.applied.contains(&subject), covered);
            assert_eq!(m.unselected.is_empty(), covered);
        }
        table.roots = BTreeMap::from([(b"/a.cpp".to_vec(), vec![root(8, key), root(32, key)])]);
        let m = Census::measure(&table, &Declarators::default(), &ladders, Some(&image));
        assert!(m.applied.is_empty() && !m.unselected.is_empty());
        table.roots.get_mut(b"/a.cpp".as_slice()).unwrap().pop();
        image.files[0].spans.clear();
        let m = Census::measure(&table, &Declarators::default(), &ladders, Some(&image));
        assert!(m.applied.is_empty() && m.held.is_empty());
    }

    #[test]
    fn wp495_a_reference_write_never_covers_a_missing_external_declarator() {
        use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
        use slip_reduce::fold::DeclarationRoot;
        use slip_reduce::ladder::{Base, Piece, Proposal, Proposals, Range, Rung};

        let file = b"/f.cpp".to_vec();
        let key = Digest([7; 32]);
        let units = BTreeSet::from([key]);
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
        table.outside.insert(file.clone(), units.clone());
        let mut names = Declarators::default();
        names.direct.insert(file.clone(), BTreeMap::from([(key, Spans::from([(40, 49)]))]));
        let mut proposals = Proposals::default();
        let mut spans = Vec::new();
        // The root, an out-of-line definition, and a reference all name
        // the same key. The last cannot back up the second.
        for (lo, hi) in [(10, 16), (40, 49), (75, 84)] {
            proposals.add(Proposal {
                site: Site::Range(Range { path: file.clone(), lo, hi }),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
                subjects: vec![key],
                unit: vec![],
            });
            spans.push(OverlaySpan { pre_lo: lo, pre_hi: hi, post_lo: lo, post_hi: hi });
        }
        let mut ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
        let mut image = Overlay {
            edits: Digest([0; 32]),
            files: vec![OverlayFile {
                path: file.clone(),
                pre: Content { content: Digest([1; 32]), size: 90 },
                post: Content { content: Digest([2; 32]), size: 90 },
                spans,
            }],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        };
        let complete = Census::measure(&table, &names, &ladders, Some(&image));
        assert_eq!(complete.applied, units);
        assert!(complete.held.is_empty());

        // WP-501. An outside observation with no declarator is covered
        // only for a friend written by the same class in this opening.
        let friend = Digest([8; 32]);
        let mut tied = table.clone();
        tied.roots.get_mut(&file).unwrap()[0].units.insert(friend);
        tied.outside.get_mut(&file).unwrap().insert(friend);
        let covered =
            |t: &Physical, n: &Declarators| Census::measure(t, n, &ladders, Some(&image)).applied;
        assert_eq!(covered(&tied, &names), units);
        tied.friend_writers.insert(friend, units.clone());
        assert!(covered(&tied, &names).contains(&friend));
        names.direct.get_mut(&file).unwrap().insert(friend, Spans::from([(57, 66)]));
        assert_eq!(covered(&tied, &names), units);
        names.direct.get_mut(&file).unwrap().remove(&friend);
        image.files[0].spans.remove(1);
        let partial = Census::measure(&table, &names, &ladders, Some(&image));
        assert!(partial.applied.is_empty() && partial.held.is_empty());
        assert!(check(&[key], &partial.applied, &[], &units).is_err());
        let declarator = Site::Range(Range { path: file, lo: 40, hi: 49 });
        let rung = ladders.sites[&declarator].number();
        assert_eq!(rung, 1);
        ladders.undo(&declarator);
        let mut held = Census::measure(&table, &names, &ladders, Some(&image));
        assert!(held.held.is_empty(), "no judge refutation");
        assert!(held.applied.is_empty());

        // Only a refutation of the selected declarator explains the undo.
        // Neither the reference nor a judgment of the base supplies one.
        let mut stationary = crate::verify_diagnostics::Evidence::new();
        stationary.observe(Some(vec![(key, false)]));
        held.reconcile(&stationary, &units, &ladders, &BTreeMap::new());
        assert_eq!(held.held[&key], "unexplained");
        assert!(held.findings.is_empty() && held.applied.is_empty());
        let history =
            BTreeMap::from([(declarator, vec![(2, rung, "diagnostic"), (3, 0, "diagnostic")])]);
        let mut refuted = Census::measure(&table, &names, &ladders, Some(&image));
        refuted.reconcile(&stationary, &units, &ladders, &history);
        assert_eq!(refuted.held[&key], "rung_zero");
        assert_eq!(refuted.findings[&key], (1, 0));
        assert!(refuted.applied.is_empty());
    }

    fn friend_is_covered(writer_file: &[u8], same_opening: bool) -> bool {
        use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
        use slip_reduce::fold::DeclarationRoot;

        let class = Digest([7; 32]);
        let friend = Digest([8; 32]);
        let mut table = Physical::default();
        table.friend_writers.insert(friend, BTreeSet::from([class]));
        table.outside.entry(b"/m.cpp".to_vec()).or_default().insert(friend);
        table.outside.entry(writer_file.to_vec()).or_default().insert(class);
        let mut names = Declarators::default();
        names.carried.insert(writer_file.to_vec(), BTreeSet::from([class]));
        let root = |open, key| DeclarationRoot {
            open,
            end: open + 40,
            units: BTreeSet::from([key]),
            sites: Spans::from([(open + 10, open + 16)]),
        };
        let mut roots = vec![root(0, friend)];
        if same_opening {
            roots[0].units.insert(class);
        } else {
            roots.push(root(50, class));
        }
        let spans = roots
            .iter()
            .map(|r| OverlaySpan {
                pre_lo: r.open + 10,
                pre_hi: r.open + 16,
                post_lo: r.open + 10,
                post_hi: r.open + 16,
            })
            .collect();
        let path = b"/s.h".to_vec();
        table.roots.insert(path.clone(), roots);
        let image = Overlay {
            edits: Digest([0; 32]),
            files: vec![OverlayFile {
                path,
                pre: Content { content: Digest([1; 32]), size: 100 },
                post: Content { content: Digest([2; 32]), size: 100 },
                spans,
            }],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        };
        let audit = Census::measure(&table, &names, &Ladders::default(), Some(&image));
        assert!(audit.applied.contains(&class));
        audit.applied.contains(&friend)
    }

    #[test]
    fn wp501_friend_outside_needs_the_writer_in_that_file() {
        assert!(friend_is_covered(b"/m.cpp", true));
        assert!(!friend_is_covered(b"/other.cpp", true));
    }

    #[test]
    fn wp501_friend_outside_needs_the_writer_in_that_opening() {
        assert!(friend_is_covered(b"/m.cpp", true));
        assert!(!friend_is_covered(b"/m.cpp", false));
    }

    #[test]
    fn wp501_no_selected_span_cannot_override_the_judged_namespace() {
        use crate::verify_diagnostics::Evidence;
        use slip_reduce::fold::DeclarationRoot;
        use slip_reduce::ladder::{Base, Piece, Proposal, Proposals, Range, Rung};

        let file = b"/f.cpp".to_vec();
        let key = Digest([9; 32]);
        let units = BTreeSet::from([key]);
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
        let site = Site::Range(Range { path: file, lo: 10, hi: 16 });
        let mut proposals = Proposals::default();
        proposals.add(Proposal {
            site: site.clone(),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
            subjects: vec![key],
            unit: vec![],
        });
        let mut ladders = proposals.reduce(|_, _| Base { rank: u32::MAX, start: false });
        ladders.undo(&site);
        let census =
            |evidence: &Evidence, history: &BTreeMap<Site, Vec<(u64, usize, &'static str)>>| {
                let mut result = Census::measure(&table, &Declarators::default(), &ladders, None);
                assert!(!result.unselected.is_empty());
                result.reconcile(evidence, &units, &ladders, history);
                result
            };
        let mut evidence = Evidence::new();
        evidence.observe(Some(vec![(key, true)]));
        let moved = census(&evidence, &BTreeMap::new());
        assert_eq!(moved.applied, units);
        assert_eq!(moved.without_span, units);
        assert!(moved.held.is_empty());

        // A second reader sees a declaration still in the original root.
        // Neither vote, nor the absence of a write, explains why it stayed.
        evidence.observe(Some(vec![(key, false)]));
        let held = census(&evidence, &BTreeMap::new());
        assert!(held.applied.is_empty());
        assert_eq!(held.held[&key], "unexplained");
        assert!(held.findings.is_empty());

        // A non-zero rung refuted by the judge supplies the actual reason.
        let held = census(
            &evidence,
            &BTreeMap::from([(
                site.clone(),
                vec![(2, 2, "binding"), (3, 1, "diagnostic"), (4, 0, "diagnostic")],
            )]),
        );
        assert_eq!(held.held[&key], "rung_zero");
        assert_eq!(held.findings[&key], (0, 1));

        let mut partial = Evidence::new();
        partial.observe(Some(vec![(key, true)]));
        partial.observe(None);
        let missing = census(&partial, &BTreeMap::new());
        assert!(missing.missing && missing.applied.is_empty());
        assert_eq!(missing.held[&key], "unexplained");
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
            specialization: vec![],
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

    /// WP-889. One reader has an error at a declarator that the image splits. The
    /// other has a finding in the same unit at a kept name that named a mover.
    /// The mover would stay instead of the unit, but it does not cure the split.
    #[test]
    fn wp889_a_split_diagnostic_keeps_the_unit_beside_its_names() {
        use crate::migrate_run::judge::tests::with_basis;
        use crate::migrate_run::judge_sites::tests::mismatching_reader;
        use crate::migrate_run::sweep::{
            ContestTally, Offers, SiteAnswer, gate, publication, publication_tests,
        };
        use crate::verify_diagnostics::{
            Diagnostic, Evidence, Kind, Site as Written, UnitEvidence,
        };
        use slip_model::verdict::{Finding, FindingKind, Site as Mark, SourcePoint, Where};
        use slip_verify::run::migration::{CandidateSite, MigrationReport, PhysicalSite};
        const NAMED: Digest = Digest([3; 32]);
        const FINDS: Digest = Digest([8; 32]);
        const FAILS: Digest = Digest([9; 32]);
        let (declarations, table, image, proposal) = fixture();
        let kept = site(PATH, 36, 37);
        let mut pass = super::super::Sweep::default();
        pass.proposals.add(proposal);
        pass.proposals.observe(kept.clone(), &[NAMED], slip_model::edits::Reason::None);
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        p.declarations = declarations;
        let mark = |offset, buffer| Mark {
            file: PATH.to_vec(),
            line: 1,
            column: offset + 1,
            source: Some(SourcePoint { offset, spelled: None, buffer, directive: None }),
            ..Mark::default()
        };
        let file = &image.files[0];
        let finding = Finding {
            kind: FindingKind::Changed,
            key: Some(KEY),
            file: PATH.to_vec(),
            pre: Some(KEY),
            post: Some(NAMED),
            name: String::new(),
            location: Some(Where { pre: mark(36, file.pre), post: mark(42, file.post) }),
        };
        let (report, _) = mismatching_reader(FINDS, vec![finding]);
        let point = Written {
            file: slip_model::FileRef {
                path: PATH.to_vec(),
                size: file.post.size,
                content: file.post.content,
            },
            lo: 30,
            hi: 30,
            kind: Kind::Caret,
        };
        let error = Diagnostic { message: "conflicting types".into(), sites: vec![point] };
        let error = UnitEvidence { diagnostics: vec![error], ..UnitEvidence::default() };
        let checked =
            MigrationReport { sites: vec![SiteAnswer::Refuted], ..publication_tests::checked() };
        let location =
            PhysicalSite { path: PATH.to_vec(), lo: 36, hi: 37, pre_content: file.pre.content };
        let sites = [CandidateSite { location, ordinary: None, readers: None }];
        let mut judge = |readers: &[Digest]| {
            let mut evidence = Evidence::new();
            if readers.contains(&FAILS) {
                evidence.diagnosed.insert(FAILS, error.clone());
            }
            let mut verdict = publication::Verdict { checked: true, ..Default::default() };
            verdict
                .rejected
                .extend(readers.iter().map(|id| (*id, publication::Rejection::default())));
            let compared = gate::Compared {
                round: 1,
                overlay: &image,
                report: &report,
                checked: &checked,
                evidence: &evidence,
                slots: std::slice::from_ref(&kept),
                sites: &sites,
            };
            let rule = slip_model::migrate::MigrateRule::parse("legacy", "acme").unwrap();
            let context = super::super::Context { table: &table, rule: &rule };
            let movers = BTreeSet::from([KEY, NEIGHBOUR, NAMED]);
            let judged =
                with_basis("wp889-split", |b| p.judge(b, context, &movers, &compared, verdict));
            let instead = judged.blame.instead(&KEY).map(|n| n.keys().copied().collect::<Vec<_>>());
            (judged.blame.units, instead)
        };
        // The finding alone: the mover that its name found stays for the unit.
        assert_eq!(judge(&[FINDS]), (BTreeMap::from([(KEY, "finding")]), Some(vec![NAMED])));
        let (units, instead) = judge(&[FINDS, FAILS]);
        assert!(units.contains_key(&KEY));
        assert_eq!(instead, None, "the unit of a split declarator stays itself");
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

#[cfg(test)]
mod block_scope;
