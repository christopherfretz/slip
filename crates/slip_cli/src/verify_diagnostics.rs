//! Provisional migration diagnostics, carried beside the unchanged SHRD format.

use std::path::Path;

use slip_model::formats::content_id;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{DiagnosticPoint, Digest, MigrationDiagnostic, Shard, Status};

const MAGIC: &[u8] = b"slip verify diagnostics v2\0";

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
    e.raw(MAGIC).digest(&plan).digest(&id).count(diagnostics.len());
    for diagnostic in diagnostics {
        encode_point(&mut e, diagnostic.primary);
        e.count(diagnostic.candidates.len());
        for &candidate in &diagnostic.candidates {
            encode_point(&mut e, candidate);
        }
        e.uv(u64::from(diagnostic.names_nothing)).count(diagnostic.notes.len());
        for &note in &diagnostic.notes {
            encode_point(&mut e, note);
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
    let mut d = Decoder::new(bytes.strip_prefix(MAGIC)?);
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
        let names_nothing = match d.uv().ok()? {
            0 => false,
            1 => true,
            _ => return None,
        };
        let notes = (0..d.count().ok()?).map(|_| point(&mut d)).collect::<Option<Vec<_>>>()?;
        diagnostics.push(MigrationDiagnostic { primary, candidates, notes, names_nothing });
    }
    d.finish().ok()?;
    Some(diagnostics)
}
