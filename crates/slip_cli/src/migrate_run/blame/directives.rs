//! Join both halves of a changed nomination to the same written directive.
//! The temporary locations are bound to the exact buffers of this judgment.
use super::super::UnitTrack;
use super::*;
use slip_model::verdict::FindingKind;
use slip_reduce::ladder::Insertion;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Split {
    pub end: u64,
    pub key: Digest,
    pub path: Vec<Vec<u8>>,
}

impl Index<'_> {
    fn written_target(&self, mark: &Mark, post: bool) -> Option<Site> {
        let point = mark.source?;
        let (end, _) = point.directive?;
        if self.content(&mark.file, post)? != point.buffer {
            return None;
        }
        let index = if post { &self.post } else { &self.pre };
        let mut edits = index
            .get(mark.file.as_slice())?
            .iter()
            .filter(|row| row.edited && row.lo >= point.offset && row.hi < end && row.lo < row.hi);
        let edit = edits.next()?;
        edits.next().is_none().then(|| edit.site.clone())
    }

    // A finding on a trial directive charges the edit inside its
    // recorded extent even if the new nominee is not itself split.
    pub(super) fn nomination(&self, f: &Finding, ladders: &Ladders) -> Option<Site> {
        let loc = f.location.as_ref()?;
        let at = match f.kind {
            FindingKind::Added | FindingKind::Changed => self.written_target(&loc.post, true)?,
            FindingKind::Removed => self.written_target(&loc.pre, false)?,
            _ => return None,
        };
        matches!(&at,Site::Range(r) if ladders.nominations.contains_key(r)).then_some(at)
    }

    pub(super) fn split_pairs(&self, findings: &[Finding]) -> BTreeMap<usize, (Site, Split)> {
        let mut added = BTreeMap::new();
        for (i, f) in findings.iter().enumerate().filter(|(_, f)| f.kind == FindingKind::Added) {
            if f.location
                .as_ref()
                .and_then(|p| p.post.source?.directive)
                .is_some_and(|(_, split)| split)
                && let (Some(_), Some(at)) =
                    (f.key, f.location.as_ref().and_then(|p| self.written_target(&p.post, true)))
            {
                added.entry(at).or_insert_with(Vec::new).push(i);
            }
        }
        let mut pairs = BTreeMap::new();
        for (i, f) in findings.iter().enumerate().filter(|(_, f)| f.kind == FindingKind::Removed) {
            let (Some(old), Some(place)) = (f.key, &f.location) else { continue };
            let Some(at) = self.written_target(&place.pre, false) else { continue };
            let Some(&[new]) = added.get(&at).map(Vec::as_slice) else { continue };
            let point = place.pre.source.unwrap();
            let Some(paths) = self.survey.directives.get(&(place.pre.file.clone(), point.offset))
            else {
                continue;
            };
            if paths.len() != 1 {
                continue;
            }
            let pair = Split {
                key: old,
                end: point.directive.unwrap().0,
                path: paths.first().unwrap().clone(),
            };
            pairs.insert(i, (at.clone(), pair.clone()));
            pairs.insert(new, (at, pair));
        }
        pairs
    }
}

impl Split {
    pub(crate) fn try_pair(
        &self,
        at: &Site,
        ladders: &mut Ladders,
        rule: &slip_model::migrate::MigrateRule,
    ) -> Option<Site> {
        use slip_model::edits::{Side, TokenRange};

        let Site::Range(range) = at else { return None };
        let rest = self.path.strip_prefix(rule.from.as_slice())?;
        let mut text = b"using namespace".to_vec();
        text.push(b' ');
        for component in rule.to.iter().chain(rest) {
            if component.is_empty() {
                return None;
            }
            text.extend(b"::");
            text.extend(component);
        }
        text.push(b';');
        let slot = Insertion { path: range.path.clone(), at: self.end, side: Side::After, rank: 2 };
        let token = TokenRange { lo: self.end - 1, hi: self.end };
        // The insertion is a write on behalf of the original directive unit.
        // Its key never becomes a namespace movement pin.
        ladders
            .insert_repair(&[(slot.clone(), token, text)], self.key)
            .then_some(Site::Insert(slot))
    }
}

impl Round {
    /// The new directive can change a use far from the edit, including in
    /// another reader. Judge this trial before taking any hard pins from
    /// the trial image. A failed reader only rolls back pairs it read.
    pub(in crate::migrate_run) fn rejected_pairs(
        &mut self,
        pairs: BTreeSet<Site>,
        tracks: &[UnitTrack],
        verdict: &publication::Verdict,
        ladders: &Ladders,
        previous: Option<&BTreeSet<Digest>>,
    ) -> BTreeSet<Site> {
        let mut undo = BTreeSet::new();
        for at in pairs {
            let path = match &at {
                Site::Insert(slot) => &slot.path,
                Site::Range(range) => &range.path,
            };
            if ladders.sites.get(&at).is_none_or(|l| l.number() == 0) {
                continue;
            }
            for t in tracks {
                // Reading this file is no new evidence against a directive
                // when the same reader was already rejected. Its diagnostics,
                // findings and actual route votes still count independently.
                if verdict.rejected.contains_key(&t.observer)
                    && t.inputs.contains(path)
                    && (previous.is_none_or(|old| !old.contains(&t.observer))
                        || self.routes.get(&at).is_some_and(|uses| uses.contains_key(&t.observer)))
                {
                    self.add(
                        Some(t.observer),
                        "directive_pair",
                        Target::Edited(at.clone()),
                        Value::Null,
                    );
                    undo.insert(at.clone());
                }
            }
        }
        undo
    }
}
