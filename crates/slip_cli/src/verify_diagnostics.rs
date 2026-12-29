//! Provisional migration diagnostics, carried beside the unchanged SHRD format.

use std::path::Path;

use slip_model::formats::content_id;
use slip_model::keys::KeyKind;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{DiagnosticPoint, Digest, MigrationDiagnostic, Shard, Status};

pub fn write(
    dir: &Path,
    plan: Digest,
    shard: &Shard,
    diagnostics: &[MigrationDiagnostic],
) -> std::io::Result<()> {
    if shard.outcome.status != Status::Diagnosed || diagnostics.is_empty() {
        return Ok(());
    }
    let id = content_id(&shard.to_bytes()).map_err(std::io::Error::other)?;
    let mut e = Encoder::new();
    e.digest(&plan).digest(&id).count(diagnostics.len());
    for diagnostic in diagnostics {
        encode_point(&mut e, diagnostic.primary);
        e.count(diagnostic.candidates.len());
        for &candidate in &diagnostic.candidates {
            encode_point(&mut e, candidate);
        }
    }
    let path = dir.join(id.to_string());
    let tmp = crate::verify_cmd::beside(&path);
    std::fs::write(&tmp, e.into_bytes())?;
    std::fs::rename(tmp, path)
}

fn encode_point(e: &mut Encoder, point: DiagnosticPoint) {
    e.uv(point.input as u64).uv(u64::from(point.offset));
}

pub fn read(
    dir: &Path,
    plan: Digest,
    id: Digest,
    shard: &Shard,
) -> Option<Vec<MigrationDiagnostic>> {
    if shard.outcome.status != Status::Diagnosed {
        return None;
    }
    let bytes = std::fs::read(dir.join(id.to_string())).ok()?;
    let mut d = Decoder::new(&bytes);
    if d.digest().ok()? != plan || d.digest().ok()? != id {
        return None;
    }
    let count = d.count().ok()?;
    if count == 0 || count as u64 > shard.outcome.errors {
        return None;
    }
    let inputs = shard.inputs.as_deref()?;
    let point = |d: &mut Decoder<'_>| {
        let input = usize::try_from(d.uv().ok()?).ok()?;
        let offset = u32::try_from(d.uv().ok()?).ok()?;
        (u64::from(offset) < inputs.get(input)?.size).then_some(DiagnosticPoint { input, offset })
    };
    let mut diagnostics = Vec::new();
    for _ in 0..count {
        let primary = point(&mut d)?;
        let candidates = (0..d.count().ok()?).map(|_| point(&mut d)).collect::<Option<Vec<_>>>()?;
        diagnostics.push(MigrationDiagnostic { primary, candidates });
    }
    d.finish().ok()?;
    Some(diagnostics)
}

use slip_kiln::diagnostics::{Declared, Ruled};
pub(crate) use slip_kiln::diagnostics::{Diagnostic, Kind, Site, UnitEvidence};

pub(crate) type Diagnostics = std::collections::BTreeMap<Digest, UnitEvidence>;

/// Post-image placement is report evidence only. Never infer it from the
/// capped section 48 samples or alter the judge verdict if it is absent.
#[derive(Default)]
pub(crate) struct Evidence {
    pub diagnosed: Diagnostics,
    pub created: std::collections::BTreeSet<(Digest, Digest)>,
    /// As [`Placement::renamed`], over the readers.
    pub renamed: std::collections::BTreeSet<(Digest, Digest)>,
    pub placement: std::collections::BTreeMap<Digest, bool>,
    pub missing: bool,
    /// The files each reader opened in the image, if the caller asks. A
    /// reader whose parse did not end has no entry.
    pub inputs: Option<std::collections::BTreeMap<Digest, std::collections::BTreeSet<Vec<u8>>>>,
}

impl Evidence {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn observe(&mut self, rows: Option<Vec<(Digest, bool)>>) {
        if let Some(rows) = rows {
            for (key, moved) in rows {
                self.placement.entry(key).and_modify(|m| *m &= moved).or_insert(moved);
            }
        } else {
            self.missing = true;
        }
    }
}

mod placement;
pub(crate) use placement::{Placement, read_placement, write_placement};

const KINDS: &[Kind] = &[
    Kind::Subject,
    Kind::Declaration,
    Kind::Caret,
    Kind::Frame,
    Kind::Range,
    Kind::Note,
    Kind::Expansion,
    Kind::StringizedToken,
];

/// Bind every site to an input of this exact verify shard. Even a record
/// without a single usable site must survive the trip to the judge.
pub(crate) fn write_ladder(
    dir: &Path,
    plan: Digest,
    shard: &Shard,
    unit: &UnitEvidence,
) -> std::io::Result<()> {
    if let Some(verdict) = &shard.verdict {
        return write_sources(dir, plan, shard, verdict);
    }
    if !matches!(shard.outcome.status, Status::Diagnosed | Status::Rejected) {
        return Ok(());
    }
    let id = content_id(&shard.to_bytes()).map_err(std::io::Error::other)?;
    let inputs = shard.inputs.as_deref().unwrap_or_default();
    let mut e = Encoder::new();
    e.digest(&plan).digest(&id).bool(unit.cut_short).count(unit.diagnostics.len());
    for diagnostic in &unit.diagnostics {
        e.str(&diagnostic.id).str(&diagnostic.message).count(diagnostic.sites.len());
        for site in &diagnostic.sites {
            let input = inputs
                .binary_search(&site.file)
                .map_err(|_| std::io::Error::other("diagnostic outside the post-image"))?;
            let kind = KINDS
                .iter()
                .position(|k| *k == site.kind)
                .ok_or_else(|| std::io::Error::other("unknown site kind"))?;
            e.uv(kind as u64).uv(input as u64).uv(u64::from(site.lo)).uv(u64::from(site.hi));
        }
    }
    e.count(unit.openings.len());
    for (name, (path, offset)) in &unit.openings {
        let input = inputs
            .binary_search_by(|f| f.path.cmp(path))
            .map_err(|_| std::io::Error::other("namespace outside the post-image"))?;
        e.str(name).uv(input as u64).uv(*offset);
    }
    // What the list of causes alone reads. It never fails the shard.
    let index = |(path, offset): &(Vec<u8>, u64)| {
        let input = inputs.binary_search_by(|f| f.path.cmp(path)).ok()?;
        (*offset < inputs[input].size).then_some([input as u64, *offset])
    };
    let rows = unit.declared.iter();
    let rows = rows.filter_map(|row| Some((index(&row.written)?, index(&row.expanded)?, row)));
    let declared: Vec<_> = rows.collect();
    e.count(declared.len());
    for (written, expanded, row) in declared {
        for n in written.into_iter().chain(expanded) {
            e.uv(n);
        }
        e.digest(&row.key).uv(row.kind.code()).str(&row.name).bool(row.source.is_some());
        if let Some(source) = row.source {
            e.digest(&source.unit).digest(&source.key);
        }
    }
    let path = dir.join(format!("{id}.ladder"));
    let tmp = crate::verify_cmd::beside(&path);
    std::fs::write(&tmp, e.into_bytes())?;
    std::fs::rename(tmp, path)
}

pub(crate) fn read_ladder(
    dir: &Path,
    plan: Digest,
    id: Digest,
    shard: &Shard,
) -> Option<UnitEvidence> {
    let bytes = std::fs::read(dir.join(format!("{id}.ladder"))).ok()?;
    let mut d = Decoder::new(&bytes);
    if d.digest().ok()? != plan || d.digest().ok()? != id {
        return None;
    }
    let cut_short = d.bool().ok()?;
    let count = d.count().ok()?;
    if count == 0 || count as u64 != shard.outcome.errors {
        return None;
    }
    let mut diagnostics = Vec::new();
    for _ in 0..count {
        let (id, message) = (d.str().ok()?.to_owned(), d.str().ok()?.to_owned());
        let mut sites = Vec::new();
        for _ in 0..d.count().ok()? {
            let kind = *KINDS.get(usize::try_from(d.uv().ok()?).ok()?)?;
            let input = usize::try_from(d.uv().ok()?).ok()?;
            let file = shard.inputs.as_ref()?.get(input)?;
            let lo = u32::try_from(d.uv().ok()?).ok()?;
            let hi = u32::try_from(d.uv().ok()?).ok()?;
            if lo > hi || u64::from(lo) >= file.size || u64::from(hi) > file.size {
                return None;
            }
            sites.push(Site { file: file.clone(), lo, hi, kind });
        }
        diagnostics.push(Diagnostic { id, message, sites });
    }
    let mut openings = std::collections::BTreeMap::new();
    for _ in 0..d.count().ok()? {
        let name = d.str().ok()?.to_owned();
        let file = shard.inputs.as_ref()?.get(usize::try_from(d.uv().ok()?).ok()?)?;
        let offset = d.uv().ok()?;
        if cut_short
            || offset >= file.size
            || openings.insert(name, (file.path.clone(), offset)).is_some()
        {
            return None;
        }
    }
    let mut declared = Vec::new();
    for _ in 0..d.count().ok()? {
        let mut place = || {
            let file = shard.inputs.as_ref()?.get(usize::try_from(d.uv().ok()?).ok()?)?;
            let offset = d.uv().ok().filter(|offset| *offset < file.size)?;
            Some((file.path.clone(), offset))
        };
        let (written, expanded) = (place()?, place()?);
        let (key, kind) = (d.digest().ok()?, KeyKind::decode(&mut d).ok()?);
        let name = d.str().ok()?.to_owned();
        let mut source = None;
        if d.bool().ok()? {
            source = Some(Ruled { unit: d.digest().ok()?, key: d.digest().ok()? });
        }
        declared.push(Declared { written, expanded, key, kind, name, source });
    }
    if cut_short && !declared.is_empty() {
        return None;
    }
    d.finish().ok()?;
    Some(UnitEvidence { cut_short, diagnostics, openings, declared })
}

/// The shard failed but its sidecar is missing or unusable. Keep the
/// failure and its multiplicity without inventing places or coverage.
pub(crate) fn unavailable(shard: &Shard) -> UnitEvidence {
    let diagnostics = (0..shard.outcome.errors.max(1))
        .map(|i| Diagnostic {
            id: String::new(),
            message: if i == 0 {
                shard.outcome.message.clone()
            } else {
                "diagnostic unavailable".to_owned()
            },
            sites: Vec::new(),
        })
        .collect();
    UnitEvidence { cut_short: true, diagnostics, ..UnitEvidence::default() }
}

/// Only the verdict's ordinary display fields go into SHRD. Keep Kiln's
/// source points in verdict order, bound to the shard (including both paths,
/// the comparison and its binding) and to this invocation's plan.
fn write_sources(
    dir: &Path,
    plan: Digest,
    shard: &Shard,
    verdict: &slip_model::verdict::Verdict,
) -> std::io::Result<()> {
    if verdict.findings.is_empty() {
        return Ok(());
    }
    let id = content_id(&shard.to_bytes()).map_err(std::io::Error::other)?;
    let mut e = Encoder::new();
    e.digest(&plan).digest(&id).count(verdict.findings.len());
    for place in verdict.findings.iter().filter_map(|f| f.location.as_ref()) {
        for mark in [&place.pre, &place.post] {
            e.bool(mark.source.is_some());
            if let Some(p) = mark.source {
                e.uv(p.offset).uv(p.buffer.size).digest(&p.buffer.content);
                e.bool(p.spelled.is_some());
                if let Some(at) = p.spelled {
                    e.uv(at);
                }
                e.bool(p.directive.is_some());
                if let Some((end, split)) = p.directive {
                    e.uv(end).bool(split);
                }
            }
        }
    }
    let path = dir.join(format!("{id}.points"));
    let tmp = crate::verify_cmd::beside(&path);
    std::fs::write(&tmp, e.into_bytes())?;
    std::fs::rename(tmp, path)
}

/// Install no points until the complete sidecar has decoded. Missing or
/// damaged evidence leaves the ordinary rejection and display text intact.
pub(crate) fn restore_sources(
    dir: &Path,
    plan: Digest,
    id: Digest,
    verdict: &mut slip_model::verdict::Verdict,
) -> Option<()> {
    use slip_model::overlay::Content;
    use slip_model::verdict::SourcePoint;

    let bytes = std::fs::read(dir.join(format!("{id}.points"))).ok()?;
    let mut d = Decoder::new(&bytes);
    if d.digest().ok()? != plan
        || d.digest().ok()? != id
        || d.count().ok()? != verdict.findings.len()
    {
        return None;
    }
    let mut points = Vec::new();
    for place in verdict.findings.iter_mut().filter_map(|f| f.location.as_mut()) {
        for mark in [&mut place.pre, &mut place.post] {
            if d.bool().ok()? {
                let offset = d.uv().ok()?;
                let buffer = Content { size: d.uv().ok()?, content: d.digest().ok()? };
                if offset >= buffer.size || mark.file.is_empty() {
                    return None;
                }
                let spelled = if d.bool().ok()? { Some(d.uv().ok()?) } else { None };
                if spelled.is_some_and(|at| at >= buffer.size) {
                    return None;
                }
                let directive = if d.bool().ok()? {
                    let end = d.uv().ok()?;
                    if end <= offset || end > buffer.size {
                        return None;
                    }
                    Some((end, d.bool().ok()?))
                } else {
                    None
                };
                points.push((mark, SourcePoint { offset, spelled, buffer, directive }));
            }
        }
    }
    d.finish().ok()?;
    for (mark, point) in points {
        mark.source = Some(point);
    }
    Some(())
}
