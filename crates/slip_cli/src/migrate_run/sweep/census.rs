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
pub(in crate::migrate_run) struct Census {
    pub held: BTreeMap<Digest, &'static str>,
    pub applied: BTreeSet<Digest>,
    pub findings: BTreeMap<Digest, (usize, usize)>,
    unselected: BTreeMap<(Vec<u8>, u64, u64), BTreeSet<Digest>>,
    pub without_span: BTreeSet<Digest>,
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
    use super::*;

    #[test]
    fn wp501_identity_and_abandonment_cannot_credit_a_span() {
        let mut audit = Census::default();
        let key = Digest([9; 32]);
        audit.applied.insert(key);
        assert!(audit.published(true, "refusal_free").contains(&key));
        assert!(audit.published(true, "base_verified").is_empty());
        assert!(audit.published(false, "pass_abandoned").is_empty());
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
        ladders.undo(&Site::Range(Range { path: file, lo: 40, hi: 49 }));
        let held = Census::measure(&table, &names, &ladders, Some(&image));
        assert!(held.held.is_empty(), "no judge refutation");
        assert!(held.applied.is_empty());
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
}

#[cfg(test)]
mod block_scope;
