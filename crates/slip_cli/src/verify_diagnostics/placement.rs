//! Uncapped declaration sides of one post-image judge walk. The
//! temporary file is addressed by the exact verify shard, including its
//! image, observer and round. No stale plan or partial file contributes.
use super::{Decoder, Digest, Encoder, Path, Shard, content_id};

#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct Placement {
    pub sides: std::collections::BTreeMap<Digest, bool>,
    pub created: std::collections::BTreeSet<(Digest, Digest)>,
    /// The unruled and the ruled key of each unit whose keys differ, or that
    /// has the key a moving unit could get.
    pub renamed: std::collections::BTreeSet<(Digest, Digest)>,
}

pub(crate) fn write_placement(
    dir: &Path,
    plan: Digest,
    execution: u64,
    shard: &Shard,
    rows: &Placement,
) -> std::io::Result<()> {
    if shard.verdict.is_none() {
        return Ok(());
    }
    let id = content_id(&shard.to_bytes()).map_err(std::io::Error::other)?;
    let mut e = Encoder::new();
    e.digest(&plan).digest(&id).uv(execution).count(rows.sides.len());
    for (key, moved) in &rows.sides {
        e.digest(key).bool(*moved);
    }
    let used = if rows.renamed.is_empty() { usize::from(!rows.created.is_empty()) } else { 2 };
    for pairs in [&rows.created, &rows.renamed].into_iter().take(used) {
        e.count(pairs.len());
        for (key, other) in pairs {
            e.digest(key).digest(other);
        }
    }
    let path = dir.join(format!("{id}.{execution}.placement"));
    let tmp = crate::verify_cmd::beside(&path);
    std::fs::write(&tmp, e.into_bytes())?;
    std::fs::rename(tmp, path)
}

pub(crate) fn read_placement(
    dir: &Path,
    plan: Digest,
    execution: u64,
    id: Digest,
) -> Option<Placement> {
    let bytes = std::fs::read(dir.join(format!("{id}.{execution}.placement"))).ok()?;
    let mut d = Decoder::new(&bytes);
    if d.digest().ok()? != plan || d.digest().ok()? != id || d.uv().ok()? != execution {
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
    let mut p = Placement { sides: rows.into_iter().collect(), ..Placement::default() };
    for pairs in [&mut p.created, &mut p.renamed] {
        if d.offset() == bytes.len() {
            break;
        }
        for _ in 0..d.count().ok()? {
            let pair = (d.digest().ok()?, d.digest().ok()?);
            if pairs.last().is_some_and(|prev| *prev >= pair) {
                return None;
            }
            pairs.insert(pair);
        }
    }
    d.finish().ok()?;
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wp530_creation_links_are_complete_ordered_and_bound_to_the_judgment() {
        let dir = crate::case_scratch::Scratch::in_temp("wp530-links").unwrap();
        let (plan, id, key, unit) =
            (Digest([1; 32]), Digest([2; 32]), Digest([3; 32]), Digest([4; 32]));
        let exec = 7u64;
        let file = dir.join(format!("{id}.{exec}.placement"));
        let read = || read_placement(&dir, plan, exec, id);
        for n in [1, 2] {
            let mut e = Encoder::new();
            e.digest(&plan).digest(&id).uv(exec).count(0).count(n);
            for _ in 0..n {
                e.digest(&key).digest(&unit);
            }
            let mut data = e.into_bytes();
            std::fs::write(&file, &data).unwrap();
            if n == 1 {
                assert_eq!(read().unwrap().created, [(key, unit)].into());
                assert!(read_placement(&dir, key, exec, id).is_none());
                assert!(read_placement(&dir, plan, exec + 1, id).is_none());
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
        let exec = 3u64;
        let file = dir.join(format!("{id}.{exec}.placement"));
        let read = || read_placement(&dir, plan, exec, id);
        assert!(read().is_none());
        for (p, s, ex, n) in [
            (plan, key, exec, 1),
            (key, id, exec, 1),
            (plan, id, exec + 1, 1),
            (plan, id, exec, 2),
            (plan, id, exec, 1),
        ] {
            let mut data = Encoder::new();
            data.digest(&p).digest(&s).uv(ex).count(n);
            for _ in 0..n {
                data.digest(&key).bool(true);
            }
            let mut bytes = data.into_bytes();
            std::fs::write(&file, &bytes).unwrap();
            if p != plan || s != id || ex != exec || n != 1 {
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
