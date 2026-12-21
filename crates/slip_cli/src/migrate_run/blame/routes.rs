//! Join the rejected post-image use to the introduction on its recorded
//! lookup route. A declaration note is not a lookup.
use super::*;
use crate::verify_diagnostics::{Route, Site as Point, UnitEvidence};

impl Index<'_> {
    pub(super) fn route_change(&self, change: &Point) -> Option<Site> {
        let path = &change.file.path;
        let content = self.content(path, true)?;
        if content.content != change.file.content || content.size != change.file.size {
            return None;
        }
        let at = Address { path, lo: change.lo.into(), hi: change.hi.into(), post: true };
        let mut writes = self
            .post
            .get(path.as_slice())?
            .iter()
            .filter(|row| row.edited && at.names(row.lo, row.hi))
            .map(|row| row.site);
        let slot = writes.next()?;
        writes.all(|s| s == slot).then(|| slot.clone())
    }
}

fn rejected(lookup: &Point, unit: Option<&UnitEvidence>, findings: &[Finding]) -> bool {
    let names = |offset| (u64::from(lookup.lo)..u64::from(lookup.hi)).contains(&offset);
    unit.and_then(|u| u.diagnostics.first()).is_some_and(|d| {
        d.sites.iter().any(|p| {
            matches!(p.kind, Kind::Caret | Kind::Subject)
                && p.file == lookup.file
                && names(p.lo.into())
        })
    }) || findings.iter().filter_map(|f| f.location.as_ref()).any(|loc| {
        loc.post.file == lookup.file.path
            && loc.post.source.is_some_and(|p| {
                p.buffer.content == lookup.file.content
                    && p.buffer.size == lookup.file.size
                    && names(p.offset)
            })
    })
}

impl Round {
    // A changed call can be located at its opening parenthesis, outside
    // the callee's half-open name range. Use the verifier's own failed
    // spelling in that reader. Never expand the range to a nearby mark.
    fn rejected_binding(&self, image: &Overlay, reader: Digest, lookup: &Point) -> bool {
        if self.failed_bindings.is_empty() {
            return false;
        }
        let Some(file) = image.find(&lookup.file.path) else { return false };
        let post = image.files[file].post;
        if post.content != lookup.file.content || post.size != lookup.file.size {
            return false;
        }
        let span = (file as u64, u64::from(lookup.lo), u64::from(lookup.hi));
        let first = image.spellings.partition_point(|s| (s.file, s.lo, s.hi) < span);
        image.spellings[first..]
            .iter()
            .take_while(|s| (s.file, s.lo, s.hi) == span)
            .enumerate()
            .any(|(offset, _)| {
                self.failed_bindings
                    .get(&((first + offset) as u64))
                    .is_some_and(|readers| readers.contains_key(&reader))
            })
    }

    pub(super) fn routes(
        &mut self,
        index: &Index<'_>,
        id: Digest,
        unit: Option<&UnitEvidence>,
        findings: &[Finding],
        routes: &[Route],
    ) {
        if unit.is_some_and(|u| u.cut_short) {
            return;
        }
        for route in routes {
            if !rejected(&route.lookup, unit, findings)
                && !self.rejected_binding(index.image, id, &route.lookup)
            {
                continue;
            }
            let Some(slot) = index.route_change(&route.change) else { continue };
            let at = Address {
                path: &route.lookup.file.path,
                lo: route.lookup.lo.into(),
                hi: route.lookup.hi.into(),
                post: true,
            };
            let affected = self.routes.entry(slot.clone()).or_default().entry(id).or_default();
            for row in index.post.get(at.path).into_iter().flatten() {
                if at.names(row.lo, row.hi) {
                    affected.insert(row.site.clone());
                }
            }
        }
    }
}

impl Round {
    // An ambiguity may have no post-image route. Join the actual diagnostic
    // subject to the same reader's unchanged name and recorded pre-image
    // route. A declaration note or file membership is insufficient.
    pub(in crate::migrate_run) fn original_routes(
        &mut self,
        survey: &Survey,
        image: &Overlay,
        table: &slip_reduce::fold::Physical,
        pairs: &BTreeSet<Site>,
        diagnostics: &Evidence,
    ) {
        let mut slots = BTreeMap::new();
        for slot in pairs {
            let Site::Insert(s) = slot else { continue };
            let Some(rows) = table.directives.get(&s.path) else { continue };
            for &(start, end) in rows.keys() {
                if end == s.at {
                    slots.insert((s.path.clone(), start), slot);
                }
            }
        }
        if slots.is_empty() {
            return;
        }
        for (range, readers) in &table.directive_routes {
            let (post, lo, hi) = if let Some(i) = image.find(&range.path) {
                let file = &image.files[i];
                let Some((lo, hi)) = file.kept_post_range(range.lo, range.hi) else { continue };
                (file.post, lo, hi)
            } else {
                let Some(&content) = survey.files.get(&range.path) else { continue };
                (content, range.lo, range.hi)
            };
            for (id, routes) in readers {
                let Some(unit) = diagnostics.get(id).filter(|u| !u.cut_short) else { continue };
                // Only the first diagnostic can vote. A later unlinked
                // diagnostic can still trigger an isolated comparison.
                let Some(first) = unit.diagnostics.first() else { continue };
                if !first.sites.iter().any(|p| {
                    p.kind == Kind::Subject
                        && p.file.path == range.path
                        && p.file.content == post.content
                        && p.file.size == post.size
                        && u64::from(p.lo) == lo
                        && u64::from(p.hi) == hi
                }) {
                    continue;
                }
                for route in routes {
                    let Some(&slot) = slots.get(route) else { continue };
                    self.unlocated.remove(&(*id, 0));
                    self.routes
                        .entry(slot.clone())
                        .or_default()
                        .entry(*id)
                        .or_default()
                        .insert(Site::Range(range.clone()));
                }
            }
        }
    }
}
