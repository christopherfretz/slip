//! WP-517. This sidecar exists only for a provisional ladder judgment.
//! A missing, incomplete or conflicting reading contributes no routes.
use super::{Decoder, Digest, Encoder, Kind, Path, Route, Shard, Site, content_id};
use slip_model::overlay::OverlayFile;

pub(crate) fn intersects(site: &Site, file: &OverlayFile) -> bool {
    if site.file.content != file.post.content || site.file.size != file.post.size {
        return false;
    }
    let first = file.spans.partition_point(|span| span.post_hi <= u64::from(site.lo));
    file.spans[first..]
        .iter()
        .take_while(|s| s.post_lo < u64::from(site.hi))
        .any(|s| s.post_lo < s.post_hi)
}

pub(super) fn write(
    dir: &Path,
    plan: Digest,
    shard: &Shard,
    rows: &[Route],
) -> std::io::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let id = content_id(&shard.to_bytes()).map_err(std::io::Error::other)?;
    let inputs = shard.inputs.as_deref().unwrap_or_default();
    let mut e = Encoder::new();
    e.digest(&plan).digest(&id).digest(&shard.observer).count(rows.len());
    for row in rows {
        for site in [&row.lookup, &row.change] {
            let input = inputs
                .binary_search(&site.file)
                .map_err(|_| std::io::Error::other("lookup route outside the post-image"))?;
            e.uv(input as u64).uv(u64::from(site.lo)).uv(u64::from(site.hi));
        }
        e.bool(row.directive);
    }
    let path = dir.join(format!("{id}.routes"));
    let tmp = crate::verify_cmd::beside(&path);
    std::fs::write(&tmp, e.into_bytes())?;
    std::fs::rename(tmp, path)
}

pub(crate) fn read_routes(
    dir: &Path,
    plan: Digest,
    id: Digest,
    shard: &Shard,
) -> Option<Vec<Route>> {
    let bytes = std::fs::read(dir.join(format!("{id}.routes"))).ok()?;
    let mut d = Decoder::new(&bytes);
    if d.digest().ok()? != plan || d.digest().ok()? != id || d.digest().ok()? != shard.observer {
        return None;
    }
    let inputs = shard.inputs.as_ref()?;
    let site = |d: &mut Decoder<'_>| {
        let file = inputs.get(usize::try_from(d.uv().ok()?).ok()?)?;
        let lo = u32::try_from(d.uv().ok()?).ok()?;
        let hi = u32::try_from(d.uv().ok()?).ok()?;
        (lo < hi && u64::from(hi) <= file.size).then(|| Site {
            file: file.clone(),
            lo,
            hi,
            kind: Kind::Range,
        })
    };
    let mut rows = Vec::new();
    for _ in 0..d.count().ok()? {
        let row = Route { lookup: site(&mut d)?, change: site(&mut d)?, directive: d.bool().ok()? };
        if rows.last().is_some_and(|last| last >= &row) {
            return None;
        }
        rows.push(row);
    }
    d.finish().ok()?;
    (!rows.is_empty()).then_some(rows)
}
