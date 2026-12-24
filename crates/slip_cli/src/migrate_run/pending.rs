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
use slip_model::ownership::{SkippedGroup, SkippedInclude, SkippedIncludes};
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
    /// The skipped `#include` this row is, of an owned file or of a macro
    /// (WP-242).
    include: Option<SkippedInclude>,
}

pub(crate) fn publish(
    store: &Store,
    pending: Option<&slip_digest::OwnershipPending>,
    skipped: &SkippedIncludes,
) -> std::result::Result<Option<Digest>, String> {
    if pending.is_none() && skipped.is_empty() {
        return Ok(None);
    }
    let mut groups = Vec::new();
    for group in pending.iter().flat_map(|p| &p.groups) {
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
            include: group.include.clone(),
        });
    }
    groups.sort();
    groups.dedup();
    store
        .publish_blob(&encode(&groups, skipped))
        .map(Some)
        .map_err(|e| format!("publish pending groups: {e}"))
}

fn encode(groups: &[Group], skipped: &SkippedIncludes) -> Vec<u8> {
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
        e.bool(g.include.is_some());
        if let Some(x) = &g.include {
            encode_include(&mut e, x);
        }
    }
    e.count(skipped.named.len());
    for x in &skipped.named {
        encode_include(&mut e, x);
    }
    e.count(skipped.unread.len());
    for path in &skipped.unread {
        e.bytes(path);
    }
    e.count(skipped.groups.len());
    for g in &skipped.groups {
        e.bytes(&g.file).uv(g.line).uv(g.column);
    }
    e.into_bytes()
}

fn encode_include(e: &mut Encoder, x: &SkippedInclude) {
    e.bytes(&x.file).uv(x.line).uv(x.column).bool(x.embed).str(&x.written).bytes(&x.target);
    e.bool(x.found).bool(x.refused);
}

fn decode_include(d: &mut Decoder<'_>) -> std::result::Result<SkippedInclude, Error> {
    Ok(SkippedInclude {
        file: d.bytes()?.to_vec(),
        line: d.uv()?,
        column: d.uv()?,
        embed: d.bool()?,
        written: d.str()?.to_owned(),
        target: d.bytes()?.to_vec(),
        found: d.bool()?,
        refused: d.bool()?,
    })
}

fn decode(bytes: &[u8]) -> std::result::Result<(Vec<Group>, SkippedIncludes), Error> {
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
        let include = if d.bool()? { Some(decode_include(&mut d)?) } else { None };
        groups.push(Group { directive, line, column, unknown, causes, definitions, include });
    }
    let mut skipped = SkippedIncludes::default();
    for _ in 0..d.count()? {
        skipped.named.push(decode_include(&mut d)?);
    }
    for _ in 0..d.count()? {
        skipped.unread.push(d.bytes()?.to_vec());
    }
    for _ in 0..d.count()? {
        let (file, line, column) = (d.bytes()?.to_vec(), d.uv()?, d.uv()?);
        skipped.groups.push(SkippedGroup { file, line, column });
    }
    d.finish()?;
    Ok((groups, skipped))
}

fn read_all(
    store: &Store,
    id: Option<Digest>,
) -> std::result::Result<(Vec<Group>, SkippedIncludes), String> {
    let Some(id) = id else { return Ok(Default::default()) };
    let bytes = store
        .read_blob(&id)
        .map_err(|e| format!("pending groups {id}: {e}"))?
        .ok_or_else(|| format!("missing pending groups {id}"))?;
    decode(&bytes).map_err(|e| format!("pending groups {id}: {e}"))
}

fn read(store: &Store, id: Option<Digest>) -> Result<Vec<Group>> {
    read_all(store, id).map(|(groups, _)| groups).map_err(Failure::Input)
}

/// What the walk of one verify shard said of the skipped `#include`s of
/// read-only files (WP-242), from the blob its section 52 names.
pub(crate) fn skipped_includes(
    store: &Store,
    id: Option<Digest>,
) -> std::result::Result<SkippedIncludes, String> {
    read_all(store, id).map(|(_, skipped)| skipped)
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
        // An include that names or may name an owned file is a row in every
        // mode, touched or not.
        self.include.is_none()
            && post.include.is_none()
            && self.line > 0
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

    // Charge a unique edit that overlaps a group input. On the pre side a
    // deletion touches the input but leaves no span to charge. On the post
    // side it has no extent, so we can withdraw a replacement in that input
    // and judge the group again. With no unique charge, the issue still
    // blocks publication.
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
        let mut evidence = vec![
            ("kind", Value::Str("pending".into())),
            ("observer", Value::Str(observer.to_string())),
            ("place", place),
            ("causes", Value::Array(self.causes.iter().cloned().map(Value::Str).collect())),
        ];
        if let Some(x) = &self.include {
            let target = String::from_utf8_lossy(&x.target).into_owned();
            evidence.push(("include", Value::Str(x.written.clone())));
            evidence.push(("target", Value::Str(target)));
        }
        Issue::new("ownership_pending", self.source(image), evidence)
    }
}

/// Section 4, only for a survey that applied the skipped-group causes
/// to the order unit. No counter means the old, deferred reading.
pub(crate) const APPLIED: &str = "m4.survey.pending_applied";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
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

/// Takes the cause that a closed world lets through out of the groups of a
/// survey, and with it the groups that had no other. A survey's walk knows no
/// world and still applies it; the walk of the post-image does not say it.
/// Returns how many of the `applied` causes' groups are left: all of them iff
/// the survey applied every group.
fn in_closed_world(pre: &mut Vec<Group>, applied: u64) -> u64 {
    let released = slip_digest::SKIPPED_GROUP_READS_OWNED_MACRO.to_string();
    let all = pre.len();
    pre.retain_mut(|group| {
        let had = group.causes.len();
        group.causes.retain(|cause| *cause != released);
        group.causes.len() == had || !group.causes.is_empty()
    });
    applied.saturating_sub((all - pre.len()) as u64)
}

fn classify(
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
        let mut pre = read(store, survey.map(|s| s.sites))?;
        let mut applied = survey.map_or(0, |s| s.applied);
        if report.world().holds() {
            applied = in_closed_world(&mut pre, applied);
        }
        comparison.observe(observer, image, &pre, applied, &post, finding.is_some());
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
    plan: (&super::FoldOutput, &[UnitTrack]),
) -> Result<(MigrationReport, Verdict)> {
    let round = input.round;
    let groups = classify(store, lookup, report, image)?;
    let checked = match &groups {
        Some(g) => report.migration_verdicts_with_carry(input, &g.restored),
        None => report.migration_verdicts(input),
    }
    .ok_or_else(|| Failure::Input("migration judge is missing its exact-image report".into()))?;
    let mut verdict =
        super::publication::verdict_of(report, &checked, image, round, no_pre_image, plan);
    if verdict.missing.is_empty()
        && let Some(g) = groups
    {
        verdict.carried = g.carried;
        verdict.issues.retain(|i| i.cause != "ownership_pending");
        verdict.issues.extend(g.issues);
    }
    Ok((checked, verdict))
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
    let mut out = vec![
        ("carried_pending_count", json_u64(rows.len() as u64)),
        ("carried_pending_by_cause", map_to_json(&counts)),
        ("carried_pending", Value::Array(rows)),
    ];
    if let Some(skipped) = gate.and_then(|g| g.skipped_includes.to_json()) {
        out.push(("skipped_includes", skipped));
    }
    if let Some(lookups) = gate.and_then(|g| g.template_lookups.to_json()) {
        out.push(("template_lookups", lookups));
    }
    out
}

#[cfg(test)]
mod tests {
    mod files;
    mod reports;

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
            include: None,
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
        after.causes.pop();
        let include = SkippedInclude {
            file: b"/dep.h".to_vec(),
            line: 2,
            column: 1,
            embed: true,
            written: "<a.h>".into(),
            target: b"/a.h".to_vec(),
            found: true,
            refused: true,
        };
        // Neither image may hold a row of an include, however alike they are.
        assert!(before.matches(&after, &overlay));
        let row = |group: &Group| Group { include: Some(include.clone()), ..group.clone() };
        assert!(!before.matches(&row(&after), &overlay));
        assert!(!row(&before).matches(&after, &overlay));
        after = row(&after);
        let opener = SkippedGroup { file: b"/dep.h".to_vec(), line: 3, column: 1 };
        let said = SkippedIncludes {
            named: vec![include],
            unread: vec![b"/dep2.h".to_vec()],
            groups: vec![opener],
        };
        let encoded = encode(&[before.clone(), after.clone()], &said);
        assert_eq!(decode(&encoded).unwrap(), (vec![before, after], said));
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
    fn wp471_a_known_post_definition_cannot_repair_an_unknown_survey() {
        let overlay = image(16, 16, 0);
        let after = group();
        let mut before = after.clone();
        assert!(before.matches(&after, &overlay));
        before.unknown = true;
        assert!(!before.matches(&after, &overlay));
    }

    #[test]
    fn wp471_pending_requires_one_applied_span_across_opener_and_definition() {
        let row = group();
        let mut overlay = image(8, 10, 2);
        assert!(matches!(row.source(&overlay), Source::Pending { lo: 8, hi: 10, .. }));
        // A second write touches the opener, so neither edit alone
        // explains the new pending row.
        overlay.files[0].spans.push(OverlaySpan {
            pre_lo: 26,
            pre_hi: 28,
            post_lo: 26,
            post_hi: 28,
        });
        assert!(matches!(row.source(&overlay), Source::Missing));
    }

    #[test]
    fn wp471_pending_requires_causes_and_coordinates_on_both_sides() {
        let overlay = image(8, 10, 2);
        let untouched = image(16, 16, 0);
        let known = group();
        let empty = Group { causes: vec![], ..group() };
        assert!(!empty.matches(&empty, &untouched));
        for (line, column) in [(0, 1), (3, 0)] {
            let incomplete = Group { line, column, ..group() };
            assert!(!known.matches(&incomplete, &untouched));
            assert!(!incomplete.matches(&known, &untouched));
            assert!(matches!(incomplete.source(&overlay), Source::Missing));
        }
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
            super::super::issues::unplaced(&BTreeSet::from([issue.class()])),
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
    fn wp553_touched_group_missing_from_post_is_charged_beside_a_surviving_sibling() {
        let reader = Digest([2; 32]);
        let sibling = Group {
            directive: (b"/a.h".to_vec(), 44, 52),
            line: 5,
            definitions: vec![(b"/a.h".to_vec(), 60, 70)],
            ..group()
        };
        let pre = [group(), sibling.clone()];
        // A same-length edit touches only the first definition. Its opener
        // still projects, but the only post group is at the other opener.
        let overlay = image(8, 10, 2);
        let mut out = Comparison::default();
        out.observe(reader, &overlay, &pre, 2, std::slice::from_ref(&sibling), true);
        assert_eq!(out.carried, [sibling.issue(reader, &overlay).evidence]);
        assert_eq!(out.issues.len(), 1);
        assert!(matches!(out.issues[0].source, Source::Pending { file: 0, lo: 8, hi: 10 }));
        assert!(out.restored.is_empty());
    }

    #[test]
    fn wp553_two_openers_reading_one_edited_definition_keep_separate_charges() {
        let reader = Digest([2; 32]);
        let sibling = Group { directive: (b"/a.h".to_vec(), 44, 52), line: 5, ..group() };
        let pre = [group(), sibling.clone()];
        let overlay = image(8, 10, 2);
        let mut out = Comparison::default();
        out.observe(reader, &overlay, &pre, 2, std::slice::from_ref(&sibling), true);
        assert!(out.carried.is_empty() && out.restored.is_empty());
        assert_eq!(out.issues.len(), 2);
        for row in &pre {
            let evidence = row.issue(reader, &overlay).evidence;
            assert_eq!(out.issues.iter().filter(|i| i.evidence == evidence).count(), 1);
        }
        assert!(
            out.issues
                .iter()
                .all(|i| matches!(i.source, Source::Pending { file: 0, lo: 8, hi: 10 }))
        );
    }

    fn shifted_definition_edit() -> (Group, Overlay) {
        let before = Group {
            directive: (b"/a.h".to_vec(), 60, 70),
            definitions: vec![(b"/a.h".to_vec(), 40, 50)],
            ..group()
        };
        let mut overlay = image(2, 4, 38);
        overlay.files[0].spans.push(OverlaySpan {
            pre_lo: 44,
            pre_hi: 46,
            post_lo: 80,
            post_hi: 82,
        });
        (before, overlay)
    }

    #[test]
    fn wp553_a_vanished_group_charges_the_shifted_edit_of_its_definition() {
        let (vanished, overlay) = shifted_definition_edit();
        let mut out = Comparison::default();
        out.observe(Digest([2; 32]), &overlay, &[vanished], 1, &[], false);
        assert!(out.carried.is_empty() && out.restored.is_empty());
        assert_eq!(out.issues.len(), 1);
        assert!(matches!(out.issues[0].source, Source::Pending { file: 0, lo: 80, hi: 82 }));
    }

    #[test]
    fn wp553_a_touched_group_at_its_shifted_opener_is_charged_once() {
        let (before, overlay) = shifted_definition_edit();
        // The first edit shifts both inputs by 36 bytes. The later edit
        // changes the definition, but this opener is still in the post set.
        let after = Group {
            directive: (b"/a.h".to_vec(), 96, 106),
            definitions: vec![(b"/a.h".to_vec(), 76, 86)],
            ..group()
        };
        let mut out = Comparison::default();
        out.observe(Digest([2; 32]), &overlay, &[before], 1, &[after], true);
        assert!(out.carried.is_empty() && out.restored.is_empty());
        assert_eq!(out.issues.len(), 1);
        assert_eq!(out.issues[0].source, Source::Pending { file: 0, lo: 80, hi: 82 });
    }

    #[test]
    fn wp553_vanished_group_charges_respect_half_open_input_boundaries() {
        // Definition [0, 12), opener [20, 32). An insertion has an empty
        // pre-image range but still changes the input if strictly inside.
        let mut adjacent = image(12, 14, 2);
        adjacent.files[0].spans.push(OverlaySpan {
            pre_lo: 18,
            pre_hi: 20,
            post_lo: 18,
            post_hi: 20,
        });
        let pending = |lo, hi| Some(Source::Pending { file: 0, lo, hi });
        for (case, overlay, expected) in [
            ("inside definition", image(8, 8, 3), pending(8, 11)),
            ("inside opener", image(26, 26, 3), pending(26, 29)),
            ("after definition", image(12, 14, 2), None),
            ("before opener", image(18, 20, 2), None),
            ("both adjacent edits", adjacent, None),
            ("insertion at definition end", image(12, 12, 3), None),
            ("insertion at opener start", image(20, 20, 3), None),
            ("last definition byte", image(11, 12, 1), pending(11, 12)),
            ("first opener byte", image(20, 21, 1), pending(20, 21)),
        ] {
            let mut out = Comparison::default();
            out.observe(Digest([2; 32]), &overlay, &[group()], 1, &[], false);
            assert!(out.carried.is_empty() && out.restored.is_empty(), "{case}");
            let sources: Vec<_> = out.issues.into_iter().map(|i| i.source).collect();
            assert_eq!(sources, expected.as_slice(), "{case}");
        }
    }

    fn assert_post_group_blocked(overlay: &Overlay, expected: &Source) {
        // Deleting bytes 4..6 shifts the definition's end and the opener.
        let after = Group {
            directive: (b"/a.h".to_vec(), 18, 30),
            definitions: vec![(b"/a.h".to_vec(), 0, 10)],
            ..group()
        };
        let mut out = Comparison::default();
        out.observe(Digest([2; 32]), overlay, &[], 0, &[after], false);
        assert!(out.carried.is_empty() && out.restored.is_empty());
        assert_eq!(out.issues.len(), 1);
        assert_eq!(out.issues[0].cause, "ownership_pending");
        assert_eq!(&out.issues[0].source, expected);
        let verdict = Verdict { checked: true, issues: out.issues, ..Verdict::default() };
        assert!(!verdict.accepts());
    }

    #[test]
    fn wp553_post_group_charges_the_replacement_beside_a_deletion() {
        let mut overlay = image(4, 6, 0);
        overlay.files[0].spans.push(OverlaySpan { pre_lo: 9, pre_hi: 10, post_lo: 7, post_hi: 8 });
        assert_post_group_blocked(&overlay, &Source::Pending { file: 0, lo: 7, hi: 8 });
    }

    #[test]
    fn wp553_post_group_with_only_a_deletion_blocks_publication_without_a_charge() {
        assert_post_group_blocked(&image(4, 6, 0), &Source::Missing);
    }

    #[test]
    fn wp553_distinct_edits_to_a_vanished_group_leave_the_source_ambiguous() {
        let mut overlay = image(8, 10, 2);
        overlay.files[0].spans.push(OverlaySpan {
            pre_lo: 26,
            pre_hi: 28,
            post_lo: 26,
            post_hi: 28,
        });
        let mut out = Comparison::default();
        out.observe(Digest([2; 32]), &overlay, &[group()], 1, &[], false);
        assert!(out.carried.is_empty() && out.restored.is_empty());
        assert_eq!(out.issues.len(), 1);
        assert_eq!(out.issues[0].source, Source::Missing);
    }

    #[test]
    fn wp553_a_rewritten_opener_is_accounted_for_only_by_its_own_edit() {
        // The opener no longer projects. A post group charged to the same
        // edit accounts for it once. Another edit in the file cannot.
        let mut overlay = image(26, 28, 2);
        overlay.files[0].spans.push(OverlaySpan {
            pre_lo: 46,
            pre_hi: 48,
            post_lo: 46,
            post_hi: 48,
        });
        for (directive, count) in [((20, 32), 1), ((44, 52), 2)] {
            let post = Group { directive: (b"/a.h".to_vec(), directive.0, directive.1), ..group() };
            let mut out = Comparison::default();
            out.observe(Digest([2; 32]), &overlay, &[group()], 1, &[post], true);
            assert!(out.carried.is_empty() && out.restored.is_empty());
            assert_eq!(out.issues.len(), count);
            assert_eq!(
                out.issues
                    .iter()
                    .filter(|i| matches!(i.source, Source::Pending { file: 0, lo: 26, hi: 28 }))
                    .count(),
                1
            );
        }
    }

    #[test]
    fn wp553_deleting_an_opener_does_not_pair_two_missing_sources() {
        // Neither the deletion nor the unrelated post group has a usable
        // edit span. Equality of the two Missing values proves nothing.
        let post = Group { directive: (b"/a.h".to_vec(), 42, 50), line: 5, ..group() };
        let mut out = Comparison::default();
        out.observe(Digest([2; 32]), &image(26, 28, 0), &[group()], 1, &[post], true);
        assert!(out.carried.is_empty() && out.restored.is_empty());
        assert_eq!(out.issues.len(), 2);
        assert!(out.issues.iter().all(|i| matches!(i.source, Source::Missing)));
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
    fn a_closed_world_takes_one_cause_out_of_the_survey() {
        let released = slip_digest::SKIPPED_GROUP_READS_OWNED_MACRO.to_string();
        let mut alone = group();
        alone.causes = vec![released.clone()];
        let mut both = group();
        both.causes = vec!["another".into(), released];
        let other = group();
        for applied in [0, 2, 3, 4] {
            let mut pre = vec![alone.clone(), both.clone(), other.clone()];
            let left = in_closed_world(&mut pre, applied);
            let causes: Vec<_> = pre.iter().map(|g| g.causes.clone()).collect();
            assert_eq!(causes, [["another"], ["skipped"]]);
            // Complete before and after, or neither.
            assert_eq!(left == pre.len() as u64, applied == 3);
        }
        let mut pre = vec![alone];
        assert_eq!(in_closed_world(&mut pre, 1), 0);
        assert!(pre.is_empty());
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

    #[test]
    fn wp553_an_earlier_readers_issue_does_not_demote_the_next_reader() {
        let overlay = image(8, 10, 2);
        let sites = [Group { definitions: vec![(b"/b.h".to_vec(), 0, 12)], ..group() }];
        let mut out = Comparison::default();
        out.observe(Digest([1; 32]), &overlay, &[group()], 1, &[group()], true);
        out.observe(Digest([2; 32]), &overlay, &sites, 1, &sites, true);
        assert_eq!((out.issues.len(), out.carried.len()), (1, 1));
        assert_eq!(out.restored, BTreeSet::from([Digest([2; 32])]));
    }

    #[test]
    fn wp553_one_edit_across_two_inputs_is_a_unique_charge_on_either_side() {
        let sites = [Group {
            definitions: vec![(b"/a.h".to_vec(), 0, 9), (b"/a.h".to_vec(), 9, 18)],
            ..group()
        }];
        let mut overlay = image(8, 10, 2);
        // A similar edit in another file is not a second hit.
        overlay.files.insert(0, OverlayFile { path: b"/0.h".to_vec(), ..overlay.files[0].clone() });
        for post in [&[][..], &sites] {
            let mut out = Comparison::default();
            out.observe(Digest([1; 32]), &overlay, &sites, 1, post, false);
            let [issue] = out.issues.as_slice() else { panic!("{:?}", out.issues) };
            assert_eq!(issue.source, Source::Pending { file: 1, lo: 8, hi: 10 });
        }
    }

    #[test]
    fn wp553_a_post_only_shifted_definition_charges_its_post_coordinates() {
        let (_, overlay) = shifted_definition_edit();
        let after = Group {
            directive: (b"/a.h".to_vec(), 96, 106),
            definitions: vec![(b"/a.h".to_vec(), 76, 86)],
            ..group()
        };
        let mut out = Comparison::default();
        out.observe(Digest([1; 32]), &overlay, &[], 0, &[after], false);
        let [issue] = out.issues.as_slice() else { panic!("{:?}", out.issues) };
        assert_eq!(issue.source, Source::Pending { file: 0, lo: 80, hi: 82 });
    }

    #[test]
    fn wp553_an_unknown_survey_definition_cannot_match_a_known_post_group() {
        let post = Group { definitions: vec![], ..group() };
        let pre = Group { unknown: true, ..post.clone() };
        let mut out = Comparison::default();
        out.observe(Digest([1; 32]), &image(16, 16, 0), &[pre], 1, &[post], true);
        assert!(out.carried.is_empty() && out.restored.is_empty());
        assert_eq!(out.issues.len(), 1);
    }

    #[test]
    fn wp553_an_unknown_directive_end_cannot_match_itself_in_an_unedited_file() {
        let sites = [Group { directive: (b"/unmodified.h".to_vec(), 20, 20), ..group() }];
        let mut out = Comparison::default();
        out.observe(Digest([1; 32]), &image(16, 16, 0), &sites, 1, &sites, true);
        assert!(out.carried.is_empty() && out.restored.is_empty());
        assert_eq!(out.issues.len(), 1);
    }
}
