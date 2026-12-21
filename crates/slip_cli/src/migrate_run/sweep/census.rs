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

impl Census {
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
        for (file, roots) in &table.roots {
            for root in roots {
                for &key in &root.units {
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
                if !found && !declarations.carried.get(file).is_some_and(|keys| keys.contains(&key))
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
        image.files[0].spans.remove(1);
        let partial = Census::measure(&table, &names, &ladders, Some(&image));
        assert!(partial.applied.is_empty() && partial.held.is_empty());
        assert!(check(&[key], &partial.applied, &[], &units).is_err());
        ladders.undo(&Site::Range(Range { path: file, lo: 40, hi: 49 }));
        let held = Census::measure(&table, &names, &ladders, Some(&image));
        assert!(held.held.is_empty(), "no judge refutation");
        assert!(held.applied.is_empty());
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
mod split_tests {
    use super::*;
    use crate::migrate_run::sweep::site;
    use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
    use slip_reduce::fold::DeclarationRoot;
    use slip_reduce::ladder::{Base, Piece, Proposal, Proposals, Rung};

    #[test]
    fn wp502_only_the_diagnosed_declaration_in_both_root_streams_repairs() {
        let key = Digest([1; 32]);
        let neighbour = Digest([2; 32]);
        let path = b"/src/x.h".to_vec();
        let at = site(&path, 32, 33);
        let mut offers = Proposals::default();
        offers.add(Proposal {
            site: at.clone(),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"legacy::y".to_vec())]))],
            subjects: vec![neighbour],
            unit: vec![],
        });
        let mut ladders = offers.reduce(|_, _| Base { rank: u32::MAX, start: false });
        let mut d = Declarators::default();
        d.direct.insert(
            path.clone(),
            BTreeMap::from([(key, Spans::from([(32, 33)])), (neighbour, Spans::from([(35, 36)]))]),
        );
        let mut table = Physical::default();
        let root = |open: u64| DeclarationRoot {
            open,
            end: open + 19,
            sites: Spans::from([(open, open + 6)]),
            units: BTreeSet::from([key, neighbour]),
        };
        table.roots.insert(path.clone(), vec![root(0), root(20)]);
        let image = Overlay {
            edits: key,
            files: vec![OverlayFile {
                path: path.clone(),
                pre: Content { size: 40, content: key },
                post: Content { size: 46, content: neighbour },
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
        let failures = BTreeMap::from([(at.clone(), "diagnostic")]);
        let named = |table: &Physical, l: &Ladders, fs: &BTreeMap<Site, &'static str>| {
            d.split_diagnostics(table, &image, l, fs)
        };
        assert_eq!(named(&table, &ladders, &failures), BTreeSet::from([key]));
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
        first.units.remove(&key);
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
