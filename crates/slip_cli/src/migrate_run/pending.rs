//! Compare skipped-group evidence from the survey and the very same
//! verification that judged the candidate. Only an unchanged blind spot
//! can pass through the closed-world migration gate.
use super::issues::{Issue, Source};
use super::publication::Verdict;
use super::{
    BTreeMap, Digest, GateRecord, Store, UnitTrack, Value, json_obj, json_u64, map_to_json,
};
use crate::commands::{Failure, Result};
use slip_model::overlay::Overlay;
use slip_model::wire::{Decoder, Encoder, Error};
use slip_verify::run::Report;
use slip_verify::run::migration::{JudgeInput, MigrationReport};
use std::collections::BTreeSet;

type Span = (Vec<u8>, u64, u64);

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Group {
    directive: Span,
    line: u64,
    column: u64,
    unknown: bool,
    causes: Vec<String>,
    definitions: Vec<Span>,
}

pub(crate) fn publish(
    store: &Store,
    pending: Option<&slip_digest::OwnershipPending>,
) -> std::result::Result<Option<Digest>, String> {
    let Some(pending) = pending else { return Ok(None) };
    let mut groups = Vec::new();
    for group in &pending.groups {
        let (file, line, column, offset) = group.opener.clone().unwrap_or_default();
        let mut causes: Vec<_> = group.causes.iter().map(ToString::to_string).collect();
        causes.sort();
        causes.dedup();
        let mut definitions = group.definitions.clone();
        definitions.sort();
        definitions.dedup();
        groups.push(Group {
            directive: (file, offset, group.directive_end.unwrap_or(offset)),
            line,
            column,
            causes,
            definitions,
            unknown: group.unknown_definition,
        });
    }
    groups.sort();
    groups.dedup();
    store
        .publish_blob(&encode(&groups))
        .map(Some)
        .map_err(|e| format!("publish pending groups: {e}"))
}

fn encode(groups: &[Group]) -> Vec<u8> {
    let mut e = Encoder::new();
    e.count(groups.len());
    for g in groups {
        let (file, lo, hi) = &g.directive;
        e.bytes(file).uv(*lo).uv(*hi).uv(g.line).uv(g.column).bool(g.unknown).count(g.causes.len());
        for cause in &g.causes {
            e.str(cause);
        }
        e.count(g.definitions.len());
        for (file, lo, hi) in &g.definitions {
            e.bytes(file).uv(*lo).uv(*hi);
        }
    }
    e.into_bytes()
}

fn decode(bytes: &[u8]) -> std::result::Result<Vec<Group>, Error> {
    let mut d = Decoder::new(bytes);
    let mut groups = Vec::new();
    for _ in 0..d.count()? {
        let directive = (d.bytes()?.to_vec(), d.uv()?, d.uv()?);
        let line = d.uv()?;
        let column = d.uv()?;
        let unknown = d.bool()?;
        let mut causes = Vec::new();
        for _ in 0..d.count()? {
            causes.push(d.str()?.to_owned());
        }
        let mut definitions = Vec::new();
        for _ in 0..d.count()? {
            definitions.push((d.bytes()?.to_vec(), d.uv()?, d.uv()?));
        }
        groups.push(Group { directive, line, column, unknown, causes, definitions });
    }
    d.finish()?;
    Ok(groups)
}

fn read(store: &Store, id: Option<Digest>) -> Result<Vec<Group>> {
    let Some(id) = id else { return Ok(Vec::new()) };
    let bytes = store
        .read_blob(&id)
        .map_err(|e| Failure::Input(format!("pending groups {id}: {e}")))?
        .ok_or_else(|| Failure::Input(format!("missing pending groups {id}")))?;
    decode(&bytes).map_err(|e| Failure::Input(format!("pending groups {id}: {e}")))
}

fn projected(image: &Overlay, span: &Span) -> Option<Span> {
    let (path, lo, hi) = span;
    if path.is_empty() || lo >= hi {
        return None;
    }
    let Some(file) = image.files.iter().find(|f| f.path == *path) else {
        return Some(span.clone());
    };
    let (a, b) = file.kept_post_range(*lo, *hi)?;
    Some((path.clone(), a, b))
}

impl Group {
    fn matches(&self, post: &Self, image: &Overlay) -> bool {
        self.line > 0
            && self.column > 0
            && post.line > 0
            && post.column > 0
            && !self.unknown
            && !post.unknown
            && !self.causes.is_empty()
            && self.causes == post.causes
            && projected(image, &self.directive).as_ref() == Some(&post.directive)
            && self.definitions.len() == post.definitions.len()
            && self
                .definitions
                .iter()
                .zip(&post.definitions)
                .all(|(a, b)| projected(image, a).as_ref() == Some(b))
    }

    // Attribute only the actual applied span, even when the directive's
    // leading '#' is unchanged. An unrelated edit in its file is no proof.
    fn source(&self, image: &Overlay) -> Source {
        self.touched(image, false).unwrap_or(Source::Missing)
    }

    // Return a post-image edit for a range on either side of verification.
    // A deletion or ambiguous attribution still blocks publication.
    fn touched(&self, image: &Overlay, pre: bool) -> Option<Source> {
        let mut hit = None;
        for (path, lo, hi) in std::iter::once(&self.directive).chain(&self.definitions) {
            let Some(file) = image.find(path) else { continue };
            for s in &image.files[file].spans {
                let (a, b) = if pre { (s.pre_lo, s.pre_hi) } else { (s.post_lo, s.post_hi) };
                if a < *hi && *lo < b && (pre || a < b) {
                    let point = (file, s.post_lo, s.post_hi);
                    if s.post_lo == s.post_hi || hit.replace(point).is_some_and(|old| old != point)
                    {
                        return Some(Source::Missing);
                    }
                }
            }
        }
        hit.map(|(file, lo, hi)| {
            if self.directive.0.is_empty() || self.line == 0 || self.column == 0 {
                Source::Missing
            } else {
                Source::Pending { file, lo, hi }
            }
        })
    }

    fn issue(&self, observer: Digest, image: &Overlay) -> Issue {
        let place = json_obj(vec![
            ("file", Value::Str(String::from_utf8_lossy(&self.directive.0).into_owned())),
            ("line", json_u64(self.line)),
            ("column", json_u64(self.column)),
        ]);
        Issue::new(
            "ownership_pending",
            self.source(image),
            vec![
                ("kind", Value::Str("pending".into())),
                ("observer", Value::Str(observer.to_string())),
                ("place", place),
                ("causes", Value::Array(self.causes.iter().cloned().map(Value::Str).collect())),
            ],
        )
    }
}

/// Section 4, only for a survey that applied the skipped-group causes
/// to the order unit. No counter means the old, deferred reading.
pub(crate) const APPLIED: &str = "m4.survey.pending_applied";

#[derive(Clone, Copy, Debug)]
pub(super) struct Survey {
    sites: Digest,
    applied: u64,
}

impl Survey {
    pub(super) fn from_shard(shard: &slip_model::Shard) -> Option<Self> {
        let sites = shard.pending_sites?;
        let applied = shard.counters.iter().find(|c| c.name == APPLIED).map_or(0, |c| c.value);
        Some(Self { sites, applied })
    }
}

#[derive(Default)]
struct Comparison {
    carried: Vec<Value>,
    issues: Vec<Issue>,
    restored: BTreeSet<Digest>,
}

impl Comparison {
    // Each call reads one observer's pre and post groups on one overlay.
    // A carry for one opener cannot settle a sibling or another reader.
    fn observe(
        &mut self,
        observer: Digest,
        image: &Overlay,
        pre: &[Group],
        applied: u64,
        post: &[Group],
        pending: bool,
    ) {
        let first = self.issues.len();
        for g in post {
            let issue = g.issue(observer, image);
            if pre.iter().any(|old| old.matches(g, image)) {
                self.carried.push(issue.evidence);
            } else {
                self.issues.push(issue);
            }
        }
        // A rewritten input may also make the original group disappear
        // from the skipped set. Do not mistake an absent row for proof.
        for old in pre {
            let Some(source) = old.touched(image, true) else { continue };
            let opener = projected(image, &old.directive);
            let accounted = post.iter().any(|g| {
                opener.as_ref() == Some(&g.directive)
                    || (opener.is_none()
                        && matches!(source, Source::Pending { .. })
                        && g.source(image) == source)
            });
            if !accounted {
                let mut issue = old.issue(observer, image);
                issue.source = source;
                self.issues.push(issue);
            }
        }
        // A walk applies every pending cause together. Only a complete
        // match can undo a *new* section 44 demotion. An observer already
        // deferred by its survey stays unverified (WP-477).
        if pending
            && !pre.is_empty()
            && applied == pre.len() as u64
            && pre.len() == post.len()
            && first == self.issues.len()
        {
            self.restored.insert(observer);
        }
    }
}

fn comparison(
    store: &Store,
    lookup: impl Fn(Digest) -> Option<Survey>,
    report: &Report,
    image: &Overlay,
) -> Result<Option<Comparison>> {
    let mut comparison = Comparison::default();
    let mut findings: BTreeMap<_, _> =
        report.ownership_pending().map(|p| (p.observer, p)).collect();
    for (observer, sites) in report.migration_pending_sites() {
        let survey = lookup(observer);
        let finding = findings.remove(&observer);
        if sites.is_none() && survey.is_none() && finding.is_none() {
            continue;
        }
        let post = read(store, sites)?;
        if let Some(p) = finding {
            let causes = post.iter().flat_map(|g| &g.causes).collect::<BTreeSet<_>>();
            if post.is_empty() || !causes.into_iter().eq(&p.pending.causes) {
                return Ok(None);
            }
        }
        let pre = read(store, survey.map(|s| s.sites))?;
        comparison.observe(
            observer,
            image,
            &pre,
            survey.map_or(0, |s| s.applied),
            &post,
            finding.is_some(),
        );
    }
    // An older post shard with 44 alone cannot certify a complete set.
    Ok(findings.is_empty().then_some(comparison))
}

pub(super) fn survey(tracks: &[UnitTrack]) -> impl Fn(Digest) -> Option<Survey> {
    let sites: BTreeMap<_, _> =
        tracks.iter().filter_map(|t| t.pending_sites.map(|s| (t.observer, s))).collect();
    move |id| sites.get(&id).copied()
}

/// Interpret the exact group inputs before computing migration tiers.
/// Standalone verification continues to see every section 44 finding.
pub(super) fn judge(
    store: &Store,
    lookup: impl Fn(Digest) -> Option<Survey>,
    report: &Report,
    image: &Overlay,
    input: JudgeInput<'_>,
    no_pre_image: BTreeSet<Digest>,
) -> Result<(MigrationReport, Verdict)> {
    let round = input.round;
    let groups = comparison(store, lookup, report, image)?;
    let checked = match &groups {
        Some(g) => report.migration_verdicts_with_carry(input, &g.restored),
        None => report.migration_verdicts(input),
    }
    .ok_or_else(|| Failure::Input("migration judge is missing its exact-image report".into()))?;
    let mut verdict = super::publication::verdict_of(report, &checked, image, round, no_pre_image);
    if verdict.missing.is_empty()
        && let Some(g) = groups
    {
        verdict.carried = g.carried;
        verdict.issues.retain(|i| i.cause != "ownership_pending");
        verdict.issues.extend(g.issues);
    }
    Ok((checked, verdict))
}

pub(super) fn classify(
    store: &Store,
    tracks: &[UnitTrack],
    report: &Report,
    image: &Overlay,
    verdict: &mut Verdict,
) -> Result<()> {
    classify_with(
        store,
        |id| tracks.iter().find(|t| t.observer == id).and_then(|t| t.pending_sites),
        report,
        image,
        verdict,
    )
}

pub(super) fn classify_with(
    store: &Store,
    survey: impl Fn(Digest) -> Option<Survey>,
    report: &Report,
    image: &Overlay,
    verdict: &mut Verdict,
) -> Result<()> {
    if !verdict.issues.iter().any(|i| i.cause == "ownership_pending") {
        return Ok(());
    }
    let mut issues = Vec::new();
    let mut carried = Vec::new();
    for p in report.ownership_pending() {
        let pre = read(store, survey(p.observer).map(|s| s.sites))?;
        let post = read(store, p.sites)?;
        // Older shards carry just the first opener. They cannot certify
        // that every group was already present.
        let mut causes: Vec<_> = post.iter().flat_map(|g| g.causes.iter().cloned()).collect();
        causes.sort();
        causes.dedup();
        if post.is_empty() || causes != p.pending.causes {
            return Ok(());
        }
        for g in post {
            let issue = g.issue(p.observer, image);
            if pre.iter().any(|old| old.matches(&g, image)) {
                carried.push(issue.evidence);
            } else {
                issues.push(issue);
            }
        }
    }
    verdict.carried = carried;
    verdict.issues.retain(|i| i.cause != "ownership_pending");
    verdict.issues.extend(issues);
    Ok(())
}

pub(super) fn assumptions(mut value: Value) -> Value {
    if let Value::Object(rows) = &mut value {
        let limit = "A declaration in an arm no selected command enters is not seen. \
                     The carried pending rows name every such place.";
        rows.push(("skipped_groups".into(), Value::Str(limit.into())));
    }
    value
}

pub(super) fn summary(gate: Option<&GateRecord>) -> Vec<(&'static str, Value)> {
    let rows = gate.map(|g| g.carried.clone()).unwrap_or_default();
    let mut counts = BTreeMap::new();
    for row in &rows {
        if let Some(Value::Array(causes)) = row.get("causes") {
            for cause in causes {
                if let Value::Str(name) = cause {
                    *counts.entry(name.clone()).or_insert(0) += 1;
                }
            }
        }
    }
    vec![
        ("carried_pending_count", json_u64(rows.len() as u64)),
        ("carried_pending_by_cause", map_to_json(&counts)),
        ("carried_pending", Value::Array(rows)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::overlay::{Content, OverlayFile, OverlaySpan};

    fn group() -> Group {
        Group {
            directive: (b"/a.h".to_vec(), 20, 32),
            line: 3,
            column: 1,
            causes: vec!["skipped".into()],
            definitions: vec![(b"/a.h".to_vec(), 0, 12)],
            unknown: false,
        }
    }

    fn image(start: u64, end: u64, len: u64) -> Overlay {
        let content = Content { size: 80, content: Digest([1; 32]) };
        Overlay {
            edits: Digest([3; 32]),
            files: vec![OverlayFile {
                path: b"/a.h".to_vec(),
                pre: content,
                post: Content { size: 80 + len - (end - start), content: Digest([2; 32]) },
                spans: vec![OverlaySpan {
                    pre_lo: start,
                    pre_hi: end,
                    post_lo: start,
                    post_hi: start + len,
                }],
            }],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        }
    }

    #[test]
    fn wp477_shifted_line_matches_only_the_same_skipped_directive_and_causes() {
        let before = group();
        let mut after = before.clone();
        // Insert "x\n" in a different line between the definition and opener.
        let overlay = image(16, 16, 2);
        after.line += 1;
        after.directive.1 += 2;
        after.directive.2 += 2;
        assert!(before.matches(&after, &overlay));
        assert!(!before.matches(&before, &overlay));
        after.causes.push("another".into());
        assert!(!before.matches(&after, &overlay));
        let encoded = encode(&[before.clone(), after.clone()]);
        assert_eq!(decode(&encoded).unwrap(), [before, after]);
        for end in 0..encoded.len() {
            assert!(decode(&encoded[..end]).is_err());
        }
    }

    #[test]
    fn wp477_new_pending_refutes_the_edit_in_the_condition_or_its_owned_definition() {
        let before = group();
        for start in [8, 26] {
            let overlay = image(start, start + 2, 2);
            assert!(!before.matches(&before, &overlay));
            let issue = before.issue(Digest([1; 32]), &overlay);
            assert!(
                matches!(issue.source,Source::Pending{file:0,lo,hi} if lo==start && hi==start+2)
            );
            assert_eq!(issue.cause, "ownership_pending");
            let verdict = Verdict { checked: true, issues: vec![issue], ..Verdict::default() };
            assert!(!verdict.accepts());
        }
        let overlay = image(16, 16, 0);
        let mut after = before.clone();
        after.definitions.clear();
        assert!(!before.matches(&after, &overlay));
        after = before.clone();
        after.unknown = true;
        assert!(!before.matches(&after, &overlay));
    }

    #[test]
    fn wp477_no_opener_cannot_carry_or_blame_an_owned_definition() {
        let overlay = image(8, 10, 2);
        let mut row = group();
        row.directive = Span::default();
        row.line = 0;
        assert!(!row.matches(&row, &overlay));
        let issue = row.issue(Digest([2; 32]), &overlay);
        assert!(matches!(issue.source, Source::Missing));
        assert_eq!(
            super::super::issues::unplaced(issue.ownership(), false),
            Some("unattributed_ownership")
        );
        let verdict = Verdict { checked: true, issues: vec![issue], ..Verdict::default() };
        assert!(!verdict.accepts());
    }

    #[test]
    fn wp553_edit_of_a_missing_post_group_still_charges_its_input() {
        let reader = Digest([2; 32]);
        let sites = [group()];
        for start in [8, 26] {
            let mut out = Comparison::default();
            out.observe(reader, &image(start, start + 2, 4), &sites, 1, &[], false);
            assert!(out.carried.is_empty() && out.restored.is_empty());
            assert_eq!(out.issues.len(), 1);
            assert!(
                matches!(out.issues[0].source, Source::Pending{file:0,lo,hi} if lo==start && hi==start+4)
            );
        }
        let mut untouched = Comparison::default();
        untouched.observe(reader, &image(16, 16, 2), &sites, 1, &[], false);
        assert!(untouched.issues.is_empty());
        let mut removed = Comparison::default();
        removed.observe(reader, &image(8, 10, 0), &sites, 1, &[], false);
        assert!(matches!(removed.issues[0].source, Source::Missing));
    }

    #[test]
    fn wp553_a_later_rollback_reintroducing_the_edit_must_refute_again() {
        let reader = Digest([2; 32]);
        let row = group();
        let check = |overlay: Overlay| {
            let mut result = Comparison::default();
            let sites = std::slice::from_ref(&row);
            result.observe(reader, &overlay, sites, 1, sites, true);
            result
        };
        // Same coordinates and cause in all three judgments. Replacing
        // part of the macro definition keeps even its length unchanged.
        for changed in [true, false, true] {
            let result = check(if changed { image(8, 10, 2) } else { image(16, 16, 0) });
            if changed {
                assert!(result.carried.is_empty() && result.restored.is_empty());
                assert_eq!(result.issues.len(), 1);
                assert!(matches!(
                    result.issues[0].source,
                    Source::Pending { file: 0, lo: 8, hi: 10 }
                ));
            } else {
                assert_eq!(result.carried.len(), 1);
                assert!(result.issues.is_empty() && result.restored.contains(&reader));
            }
        }
    }

    #[test]
    fn wp553_only_a_complete_previously_applied_set_restores_the_tier() {
        let reader = Digest([2; 32]);
        let mut second = group();
        second.directive.1 = 44;
        second.directive.2 = 52;
        second.line = 5;
        let sites = [group(), second];
        for applied in [0, 1, 2, 3] {
            let mut result = Comparison::default();
            result.observe(reader, &image(16, 16, 0), &sites, applied, &sites, true);
            assert_eq!(result.carried.len(), 2);
            assert!(result.issues.is_empty());
            assert_eq!(result.restored.contains(&reader), applied == 2);
        }
        let mut partial = Comparison::default();
        partial.observe(reader, &image(16, 16, 0), &sites, 2, &sites[..1], true);
        assert!(partial.restored.is_empty());
        let mut changed = Comparison::default();
        changed.observe(reader, &image(46, 48, 2), &sites, 2, &sites, true);
        assert_eq!(changed.carried.len(), 1);
        assert_eq!(changed.issues.len(), 1);
        assert!(changed.restored.is_empty());
    }

    #[test]
    fn wp553_a_shifted_opener_tracks_the_binding_after_an_insertion() {
        let reader = Digest([2; 32]);
        let old = group();
        let mut post = old.clone();
        post.directive.1 += 9;
        post.directive.2 += 9;
        post.line += 1;
        let overlay = image(16, 16, 9);
        let mut out = Comparison::default();
        out.observe(
            reader,
            &overlay,
            std::slice::from_ref(&old),
            1,
            std::slice::from_ref(&post),
            true,
        );
        assert!(out.restored.contains(&reader));
        assert_eq!(out.carried[0].get("place").unwrap().get("line"), Some(&json_u64(4)));
        // The insertion now supplies a different definition to the same
        // opener. Identical condition text and equal causes cannot carry it.
        post.definitions = vec![(b"/a.h".to_vec(), 16, 25)];
        let mut out = Comparison::default();
        out.observe(reader, &overlay, &[old], 1, &[post], true);
        assert!(out.restored.is_empty() && out.carried.is_empty());
        assert!(matches!(out.issues[0].source, Source::Pending { file: 0, lo: 16, hi: 25 }));
    }
}
