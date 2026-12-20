//! Uncapped declaration sides of one post-image judge walk. The
//! temporary file is addressed by the exact verify shard, including its
//! image, observer and round. No stale plan or partial file contributes.
use super::{Decoder, Digest, Encoder, Path, Shard, content_id};

pub(crate) fn write_placement(
    dir: &Path,
    plan: Digest,
    shard: &Shard,
    rows: &std::collections::BTreeMap<Digest, bool>,
) -> std::io::Result<()> {
    if shard.verdict.is_none() {
        return Ok(());
    }
    let id = content_id(&shard.to_bytes()).map_err(std::io::Error::other)?;
    let mut e = Encoder::new();
    e.digest(&plan).digest(&id).count(rows.len());
    for (key, moved) in rows {
        e.digest(key).bool(*moved);
    }
    let path = dir.join(format!("{id}.placement"));
    let tmp = crate::verify_cmd::beside(&path);
    std::fs::write(&tmp, e.into_bytes())?;
    std::fs::rename(tmp, path)
}

pub(crate) fn read_placement(dir: &Path, plan: Digest, id: Digest) -> Option<Vec<(Digest, bool)>> {
    let bytes = std::fs::read(dir.join(format!("{id}.placement"))).ok()?;
    let mut d = Decoder::new(&bytes);
    if d.digest().ok()? != plan || d.digest().ok()? != id {
        return None;
    }
    let mut rows = Vec::new();
    for _ in 0..d.count().ok()? {
        let key = d.digest().ok()?;
        if rows.last().is_some_and(|&(prev, _)| prev >= key) {
            return None;
        }
        rows.push((key, d.bool().ok()?));
    }
    d.finish().ok()?;
    Some(rows)
}
