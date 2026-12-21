//! Uncapped declaration sides of one post-image judge walk. The
//! temporary file is addressed by the exact verify shard, including its
//! image, observer and round. No stale plan or partial file contributes.
use super::{Decoder, Digest, Encoder, Path, Shard, content_id};

use slip_digest::records::{Import, Placement};

pub(crate) fn write_placement(
    dir: &Path,
    plan: Digest,
    shard: &Shard,
    rows: &Placement,
) -> std::io::Result<()> {
    if shard.verdict.is_none() {
        return Ok(());
    }
    let id = content_id(&shard.to_bytes()).map_err(std::io::Error::other)?;
    let mut e = Encoder::new();
    e.digest(&plan).digest(&id).count(rows.sides.len());
    for (key, moved) in &rows.sides {
        e.digest(key).bool(*moved);
    }
    e.count(rows.imports.len());
    for row in &rows.imports {
        e.bytes(&row.path).uv(row.offset).digest(&row.declaration).count(row.shadows.len());
        for (key, target) in &row.shadows {
            e.digest(key).digest(target);
        }
    }
    if !rows.created.is_empty() {
        e.count(rows.created.len());
        for (key, unit) in &rows.created {
            e.digest(key).digest(unit);
        }
    }
    let path = dir.join(format!("{id}.placement"));
    let tmp = crate::verify_cmd::beside(&path);
    std::fs::write(&tmp, e.into_bytes())?;
    std::fs::rename(tmp, path)
}

pub(crate) fn read_placement(dir: &Path, plan: Digest, id: Digest) -> Option<Placement> {
    let bytes = std::fs::read(dir.join(format!("{id}.placement"))).ok()?;
    let mut d = Decoder::new(&bytes);
    if d.digest().ok()? != plan || d.digest().ok()? != id {
        return None;
    }
    let mut rows = Placement::default();
    for _ in 0..d.count().ok()? {
        let key = d.digest().ok()?;
        if rows.sides.last_key_value().is_some_and(|(&prev, _)| prev >= key) {
            return None;
        }
        rows.sides.insert(key, d.bool().ok()?);
    }
    for _ in 0..d.count().ok()? {
        let path = d.bytes().ok()?.to_vec();
        let offset = d.uv().ok()?;
        let declaration = d.digest().ok()?;
        let mut shadows = std::collections::BTreeSet::new();
        for _ in 0..d.count().ok()? {
            shadows.insert((d.digest().ok()?, d.digest().ok()?));
        }
        rows.imports.insert(Import { path, offset, declaration, shadows });
    }
    if d.offset() < bytes.len() {
        for _ in 0..d.count().ok()? {
            let pair = (d.digest().ok()?, d.digest().ok()?);
            if rows.created.last().is_some_and(|prev| *prev >= pair) {
                return None;
            }
            rows.created.insert(pair);
        }
    }
    d.finish().ok()?;
    Some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wp530_creation_links_are_complete_ordered_and_bound_to_the_judgment() {
        let dir = crate::case_scratch::Scratch::in_temp("wp530-links").unwrap();
        let (plan, id, key, unit) =
            (Digest([1; 32]), Digest([2; 32]), Digest([3; 32]), Digest([4; 32]));
        let file = dir.join(format!("{id}.placement"));
        let read = || read_placement(&dir, plan, id);
        for n in [1, 2] {
            let mut e = Encoder::new();
            e.digest(&plan).digest(&id).count(0).count(0).count(n);
            for _ in 0..n {
                e.digest(&key).digest(&unit);
            }
            let mut data = e.into_bytes();
            std::fs::write(&file, &data).unwrap();
            if n == 1 {
                assert_eq!(read().unwrap().created, [(key, unit)].into());
                assert!(read_placement(&dir, key, id).is_none());
            } else {
                assert!(read().is_none());
            }
            data.pop();
            std::fs::write(&file, data).unwrap();
            assert!(read().is_none());
        }
    }

    #[test]
    fn wp501_placement_requires_the_plan_and_the_exact_complete_shard() {
        let dir = crate::case_scratch::Scratch::in_temp("wp501-placement").unwrap();
        let (plan, id, key) = (Digest([1; 32]), Digest([2; 32]), Digest([3; 32]));
        let file = dir.join(format!("{id}.placement"));
        let read = || read_placement(&dir, plan, id);
        assert!(read().is_none());
        for (p, s, n) in [(plan, key, 1), (key, id, 1), (plan, id, 2), (plan, id, 1)] {
            let mut data = Encoder::new();
            data.digest(&p).digest(&s).count(n);
            for _ in 0..n {
                data.digest(&key).bool(true);
            }
            data.count(0);
            let mut bytes = data.into_bytes();
            std::fs::write(&file, &bytes).unwrap();
            if p != plan || s != id || n != 1 {
                assert!(read().is_none());
                continue;
            }
            assert_eq!(read().unwrap().sides, [(key, true)].into());
            bytes.pop();
            std::fs::write(&file, &bytes).unwrap();
            assert!(read().is_none());
        }
    }
}
