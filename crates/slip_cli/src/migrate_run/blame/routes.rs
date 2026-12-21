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
