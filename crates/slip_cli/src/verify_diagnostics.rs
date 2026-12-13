//! Provisional migration error carets, carried beside the unchanged SHRD format.

use std::path::Path;

use slip_model::formats::content_id;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{DiagnosticPoint, Digest, Shard, Status};

pub fn write(
    dir: &Path,
    plan: Digest,
    shard: &Shard,
    points: &[DiagnosticPoint],
) -> std::io::Result<()> {
    if shard.outcome.status != Status::Diagnosed || points.is_empty() {
        return Ok(());
    }
    let id = content_id(&shard.to_bytes()).map_err(std::io::Error::other)?;
    let mut e = Encoder::new();
    e.digest(&plan).digest(&id).count(points.len());
    for point in points {
        e.uv(point.input as u64).uv(u64::from(point.offset));
    }
    let path = dir.join(id.to_string());
    let tmp = crate::verify_cmd::beside(&path);
    std::fs::write(&tmp, e.into_bytes())?;
    std::fs::rename(tmp, path)
}

pub fn read(dir: &Path, plan: Digest, id: Digest, shard: &Shard) -> Option<Vec<DiagnosticPoint>> {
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
    let mut points = Vec::new();
    let inputs = shard.inputs.as_deref()?;
    for _ in 0..count {
        let input = usize::try_from(d.uv().ok()?).ok()?;
        let offset = u32::try_from(d.uv().ok()?).ok()?;
        if u64::from(offset) >= inputs.get(input)?.size {
            return None;
        }
        points.push(DiagnosticPoint { input, offset });
    }
    d.finish().ok()?;
    Some(points)
}
