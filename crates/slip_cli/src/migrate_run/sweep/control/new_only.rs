//! WP-558. Kiln rejected the old name of a judged directive pair.
//! A nomination can try the new root alone. Declarations, aliases and
//! other kinds of repair do not participate in this decision.
use super::*;
use crate::verify_diagnostics::{Diagnostics, Kind};
use slip_model::edits::Side;
use slip_model::migrate::MigrateRule;
use slip_reduce::ladder::{Insertion, Ladder, Piece, Proposal};

/// Byte position in the generated rooted pair of the old terminal
/// identifier. A qualified target includes its written parent path.
pub(super) fn old_name(rule: &MigrateRule) -> u64 {
    rule.from.iter().rev().skip(1).fold(2, |n, c| n + c.len() as u64 + 2)
}

/// The opening position is measured in the actual judged replacement.
/// Kiln resolves that namespace at this token in translation-unit order.
/// An opening later in another header cannot satisfy its lookup.
pub(super) fn refuted(
    verdict: &publication::Verdict,
    overlay: &Overlay,
    evidence: &Diagnostics,
    old: u64,
) -> BTreeSet<Site> {
    let mut sites = BTreeSet::new();
    for id in verdict.rejected.keys() {
        let Some(unit) = evidence.get(id).filter(|u| !u.cut_short) else { continue };
        for &i in &unit.namespace_misses {
            let Some(diagnostic) = unit.diagnostics.get(i) else { continue };
            for point in diagnostic.sites.iter().filter(|s| s.kind == Kind::Caret) {
                let path = &point.file.path;
                let Some(file) = overlay.find(path).map(|i| &overlay.files[i]) else { continue };
                if point.file.content != file.post.content || point.file.size != file.post.size {
                    continue;
                }
                let pos = u64::from(point.lo);
                let index = file.spans.partition_point(|s| s.post_hi <= pos);
                if let Some(span) = file.spans.get(index)
                    && pos.checked_sub(span.post_lo) == Some(old)
                {
                    sites.insert(site(path, span.pre_lo, span.pre_hi));
                }
            }
        }
    }
    sites
}

#[derive(Clone)]
pub(super) struct Write {
    pub at: Site,
    pub before: Ladder,
    pub after: Ladder,
}

pub(super) enum Form {
    NewOnly(Box<Write>, Option<Site>),
    Blocked(&'static str),
}

impl Engine<'_, '_> {
    pub(super) fn directive_form(&self, at: &Site) -> Option<Form> {
        let Site::Range(r) = at else { return None };
        let p = &self.p;
        let rule = self.context.rule;
        let l = p.ladders.sites.get(at)?;
        if !p.ladders.nominations.contains_key(r)
            || (self.context.table.anchors_disabled && rule.from.len() != 1)
            || l.number() != 1
        {
            return None;
        }
        let (&(start, end), owners) =
            self.context.table.directives.get(&r.path)?.range(..=(r.lo, u64::MAX)).next_back()?;
        let &(lo, hi, key, _) = owners.first()?;
        let origin = (r.path.clone(), start);
        let names = p.survey.directives.get(&origin)?;
        if owners.len() != 1
            || (lo, hi) != (r.lo, r.hi)
            || names.len() != 1
            || !names.contains(&rule.from)
        {
            return None;
        }
        let old = MigrateRule::format_path(&rule.from);
        let new = MigrateRule::format_path(&rule.to);
        let pair = format!("::{old}; using namespace ::{new}");
        let pair = Rung::replace(vec![Piece::Literal(pair.into_bytes())]);
        if l.chosen() != &pair || l.rungs().len() != 2 || l.subjects != BTreeSet::from([key]) {
            return None;
        }
        let uses = p.survey.directive_uses.get(&origin)?;
        // The accepted frame can hold a unit that the map offered to move.
        let moves = |key: &Digest| {
            self.movers.contains(key)
                && !p.pins.contains(key)
                && !p.withdrawal.entities.contains(key)
                && !p.shared_writes.contains(key)
        };
        if uses.unknown
            || uses.unkeyed
            || !uses.keys.iter().all(moves)
            || uses.namespaces.iter().any(|ns| !self.context.table.namespace_moves(ns, &moves))
        {
            return Some(Form::Blocked("old_directive_view_in_use"));
        }

        // A second reader can already have supplied the ordinary insertion
        // after the very same semicolon. Reset only that exact duplicate,
        // in the same unit. Never split a joined edit or remove a guard.
        let slot =
            Site::Insert(Insertion { path: r.path.clone(), at: end, side: Side::After, rank: 2 });
        let mut retire = None;
        if let Some(other) = p.ladders.sites.get(&slot).filter(|o| o.number() != 0) {
            if other.unit.is_some() || !duplicate(other.chosen(), end, &new) {
                return Some(Form::Blocked("incompatible_directive_insertion"));
            }
            retire = Some(slot);
        }

        let single = Rung::replace(vec![Piece::Literal(format!("::{new}").into_bytes())]);
        let mut offers = Proposals::default();
        offers.add(Proposal {
            site: at.clone(),
            rungs: vec![(1, pair), (2, single.clone())],
            subjects: vec![key],
            unit: vec![],
        });
        let mut trial = offers.reduce(|_, _| Base { rank: 0, start: true });
        if !trial.retry(at, &single) {
            return None;
        }
        let write = Write { at: at.clone(), before: l.clone(), after: trial.sites.remove(at)? };
        Some(Form::NewOnly(Box::new(write), retire))
    }
}

pub(super) fn duplicate(rung: &Rung, end: u64, name: &str) -> bool {
    let Rung::Write { pieces, token: Some(token) } = rung else { return false };
    if token.hi != end || token.lo.checked_add(1) != Some(end) {
        return false;
    }
    let mut bytes = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Literal(text) | Piece::Identifier { text, key: None } => {
                bytes.extend_from_slice(text);
            }
            _ => return false,
        }
    }
    bytes == format!("using namespace ::{name};").as_bytes()
}

/// Only a real negative judgment or an incompatible reader justifies
/// reporting no common form. Budget skips and untried steps do not.
#[derive(Default)]
pub(super) struct Forms {
    pub blocked: BTreeMap<Site, &'static str>,
    pub tried: BTreeMap<Delta, Site>,
    failed: BTreeSet<Site>,
    pub anchored: BTreeMap<Site, Site>,
    served: BTreeSet<Site>,
}

impl Forms {
    pub(super) fn note_macros(&mut self, p: &Projection) {
        self.blocked.extend(p.directive_skips.keys().cloned().map(|s| (s, "uneditable")));
    }

    // A step can advance the control while a reader still rejects this
    // very site. Keep that evidence distinct from the admission checks.
    pub(super) fn observe(&mut self, control: &Control) {
        let m = &control.judgment.evidence;
        if !self.anchored.is_empty() {
            let active: BTreeSet<_> = control
                .image
                .frame
                .trials
                .live_anchors(&control.image.set)
                .map(|(slot, _)| slot)
                .collect();
            self.served = self
                .anchored
                .iter()
                .filter(|(_, slot)| active.contains(*slot))
                .map(|(at, _)| at.clone())
                .collect();
        }
        for (delta, site) in &self.tried {
            // Terminal withdrawal can retain forward-search membership
            // while replacing these bytes. Only observe the trial itself.
            let Some(l) = control.image.frame.ladders.sites.get(site) else { continue };
            if !matches!(delta, Delta::Step { write, .. } if *write == l.chosen().content_id().0) {
                continue;
            }
            if m.requests.get(site).is_some_and(|readers| {
                readers.keys().any(|id| m.verdict.rejected.contains_key(&Digest(*id)))
            }) {
                self.failed.insert(site.clone());
            } else {
                self.failed.remove(site);
            }
        }
    }

    pub(super) fn rejected(&self, ledger: &protocol::Ledger) -> BTreeSet<Site> {
        let mut failed = self.failed.clone();
        for (d, site) in &self.tried {
            let result = ledger.history.iter().rev().find(|(unit, decision)| {
                unit.contains(d)
                    && matches!(
                        decision,
                        protocol::Decision::Accepted | protocol::Decision::Refuted { .. }
                    )
            });
            if matches!(result, Some((_, protocol::Decision::Refuted { .. }))) {
                failed.insert(site.clone());
            }
        }
        failed
    }

    pub(super) fn report(self, out: &mut Value, ledger: &protocol::Ledger) {
        let failed = self.rejected(ledger);
        let mut skips = self.blocked;
        for site in failed.difference(&self.served) {
            skips.entry(site.clone()).or_insert("no_common_directive_form");
        }
        if !skips.is_empty()
            && let Value::Object(fields) = out
        {
            let rows = skips
                .iter()
                .map(|(at, reason)| {
                    json_obj(vec![
                        ("site", blame::location(at)),
                        ("reason", Value::Str((*reason).into())),
                    ])
                })
                .collect();
            fields.push(("directive_skips".into(), Value::Array(rows)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verify_diagnostics::{Diagnostic, Site as Point, UnitEvidence};
    use slip_model::FileRef;
    use slip_model::overlay::OverlaySpan;

    #[test]
    fn wp558_only_the_rejected_readers_typed_old_name_caret_in_this_image_counts() {
        let path = b"/src/shared.h".to_vec();
        let reader = Digest([1; 32]);
        let post = Content { size: 64, content: Digest([2; 32]) };
        let image = Overlay {
            edits: Digest([3; 32]),
            files: vec![OverlayFile {
                path: path.clone(),
                pre: Content { size: 38, content: Digest([4; 32]) },
                post,
                spans: vec![OverlaySpan { pre_lo: 16, pre_hi: 22, post_lo: 16, post_hi: 48 }],
            }],
            spellings: vec![],
            spelling_roles: vec![],
            heads: vec![],
            residue: vec![],
        };
        let mut unit = UnitEvidence {
            diagnostics: vec![Diagnostic {
                message: "expected namespace name".into(),
                sites: vec![Point {
                    file: FileRef { path: path.clone(), size: post.size, content: post.content },
                    lo: 18,
                    hi: 18,
                    kind: Kind::Caret,
                }],
            }],
            ..UnitEvidence::default()
        };
        let mut verdict = publication::Verdict::default();
        verdict.rejected.entry(reader).or_default();
        let hits = |v: &publication::Verdict, u: &UnitEvidence| {
            refuted(v, &image, &BTreeMap::from([(reader, u.clone())]), 2)
        };
        assert!(hits(&verdict, &unit).is_empty());
        unit.namespace_misses.insert(0);
        unit.diagnostics[0].message.clear();
        assert_eq!(hits(&verdict, &unit), BTreeSet::from([site(&path, 16, 22)]));
        assert!(hits(&publication::Verdict::default(), &unit).is_empty());
        unit.cut_short = true;
        assert!(hits(&verdict, &unit).is_empty());
        unit.cut_short = false;
        for (kind, offset, content) in [
            (Kind::Frame, 18, post.content),
            (Kind::Caret, 44, post.content),
            (Kind::Caret, 18, Digest([9; 32])),
        ] {
            let point = &mut unit.diagnostics[0].sites[0];
            point.kind = kind;
            point.lo = offset;
            point.hi = offset;
            point.file.content = content;
            assert!(hits(&verdict, &unit).is_empty());
        }
    }
    #[test]
    fn wp558_only_the_exact_separate_insertion_at_this_semicolon_can_retire() {
        use slip_model::edits::TokenRange;
        let inserted = |lo, key| Rung::Write {
            token: Some(TokenRange { lo, hi: 53 }),
            pieces: vec![
                Piece::Literal(b"using namespace ::".to_vec()),
                Piece::Identifier { text: b"acme".to_vec(), key },
                Piece::Literal(b";".to_vec()),
            ],
        };
        assert!(duplicate(&inserted(52, None), 53, "acme"));
        assert!(!duplicate(&inserted(52, None), 53, "other"));
        assert!(!duplicate(&inserted(52, None), 54, "acme"));
        assert!(!duplicate(&inserted(51, None), 53, "acme"));
        assert!(!duplicate(&inserted(52, Some(Digest([8; 32]))), 53, "acme"));
    }

    #[test]
    fn wp558_a_budget_skip_is_not_a_refutation_and_a_passing_retry_supersedes_one() {
        let delta = Delta::Step { site: [1; 32], write: [2; 32] };
        let mut ledger = protocol::Ledger::default();
        let mut record = |decision| {
            ledger.history.push((BTreeSet::from([delta.clone()]), decision));
            let forms = Forms {
                tried: BTreeMap::from([(delta.clone(), site(b"/src/shared.h", 16, 22))]),
                ..Forms::default()
            };
            let mut report = json_obj(vec![]);
            forms.report(&mut report, &ledger);
            report.get("directive_skips").is_some()
        };
        assert!(!record(protocol::Decision::Declined("reserve")));
        assert!(record(protocol::Decision::Refuted {
            control: protocol::ImageId { plan: [1; 32], overlay: [2; 32], declared: [3; 32] },
            readers: BTreeSet::from([[4; 32]]),
        }));
        assert!(!record(protocol::Decision::Accepted));
    }
}

#[cfg(test)]
mod trials;
