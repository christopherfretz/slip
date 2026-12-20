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

type Span = (Vec<u8>, u64, u64);

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Group {
    directive: Span,
    line: u64,
    column: u64,
    causes: Vec<String>,
    definitions: Vec<Span>,
    unknown: bool,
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
        let mut hit = None;
        if self.directive.0.is_empty() || self.line == 0 || self.column == 0 {
            return Source::Missing;
        }
        for (path, lo, hi) in std::iter::once(&self.directive).chain(&self.definitions) {
            let Some(file) = image.files.iter().position(|f| f.path == *path) else { continue };
            for s in &image.files[file].spans {
                if s.post_lo < *hi && *lo < s.post_hi && s.post_lo < s.post_hi {
                    let point = (file, s.post_lo, s.post_hi);
                    if hit.replace(point).is_some_and(|old| old != point) {
                        return Source::Missing;
                    }
                }
            }
        }
        hit.map_or(Source::Missing, |(file, lo, hi)| Source::Pending { file, lo, hi })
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
    survey: impl Fn(Digest) -> Option<Digest>,
    report: &Report,
    image: &Overlay,
    verdict: &mut Verdict,
) -> Result<()> {
    if !verdict.issues.iter().any(|i| i.cause == "ownership_pending") {
        return Ok(());
    }
    let mut issues = Vec::new();
    for p in report.ownership_pending() {
        let pre = read(store, survey(p.observer))?;
        let post = read(store, p.sites)?;
        // Older shards carry just the first opener. They cannot certify
        // that every group was already present.
        if post.is_empty() {
            return Ok(());
        }
        for g in post {
            let issue = g.issue(p.observer, image);
            if pre.iter().any(|old| old.matches(&g, image)) {
                verdict.carried.push(issue.evidence);
            } else {
                issues.push(issue);
            }
        }
    }
    verdict.issues.retain(|i| i.cause != "ownership_pending");
    verdict.issues.extend(issues);
    Ok(())
}

pub(super) fn assumptions(mut value: Value) -> Value {
    if let Value::Object(rows) = &mut value {
        rows.push(("skipped_groups".into(),Value::Str("A declaration in an arm no selected command enters is not seen. The carried pending rows name every such place.".into())));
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
