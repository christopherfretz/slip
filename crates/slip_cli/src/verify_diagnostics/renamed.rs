//! What each `derived_changed` unit of one verify job names in one image
//! only (WP-578). Addressed by the exact verify shard, which binds the
//! image, the declaration and the pre-image it was compared with.
use slip_verify::run::migration::{Referent, Renamed};

use super::{Decoder, Digest, Encoder, Path};

pub(crate) fn write_renamed(
    dir: &Path,
    plan: Digest,
    id: Digest,
    rows: &[Renamed],
) -> std::io::Result<()> {
    let mut e = Encoder::new();
    e.digest(&plan).digest(&id).count(rows.len());
    for row in rows {
        e.digest(&row.unit.0).str(&row.unit.1).bytes(&row.file).uv(row.line).uv(row.column);
        for side in [&row.before, &row.after] {
            e.count(side.len());
            for to in side {
                e.digest(&to.key).digest(&to.home).str(&to.name);
            }
        }
    }
    let path = dir.join(format!("{id}.renamed"));
    let tmp = crate::verify_cmd::beside(&path);
    std::fs::write(&tmp, e.into_bytes())?;
    std::fs::rename(tmp, path)
}

/// The whole file or nothing. A repeated attempt that gives this shard
/// writes the same rows, so the attempt needs no check.
pub(crate) fn read_renamed(dir: &Path, plan: Digest, id: Digest) -> Option<Vec<Renamed>> {
    let bytes = std::fs::read(dir.join(format!("{id}.renamed"))).ok()?;
    let mut d = Decoder::new(&bytes);
    if d.digest().ok()? != plan || d.digest().ok()? != id {
        return None;
    }
    let referent = |d: &mut Decoder<'_>| -> Option<Referent> {
        let (key, home) = (d.digest().ok()?, d.digest().ok()?);
        Some(Referent { key, home, name: d.str().ok()?.to_owned() })
    };
    let mut rows = Vec::new();
    for _ in 0..d.count().ok()? {
        let unit = (d.digest().ok()?, d.str().ok()?.to_owned());
        let file = d.bytes().ok()?.to_vec();
        let (line, column) = (d.uv().ok()?, d.uv().ok()?);
        let mut side = || -> Option<Vec<Referent>> {
            (0..d.count().ok()?).map(|_| referent(&mut d)).collect()
        };
        let (before, after) = (side()?, side()?);
        rows.push(Renamed { unit, file, line, column, before, after });
    }
    d.finish().ok()?;
    Some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wp578_the_changed_names_are_read_whole_and_only_for_their_own_shard() {
        let dir = crate::case_scratch::Scratch::in_temp("wp578-renamed").unwrap();
        let (plan, id, key) = (Digest([1; 32]), Digest([2; 32]), Digest([3; 32]));
        let to = |k, h, name: &str| Referent {
            key: Digest([k; 32]),
            home: Digest([h; 32]),
            name: name.into(),
        };
        let row = Renamed {
            unit: (key, "call<A>".into()),
            file: b"/src/m.cpp".to_vec(),
            line: 3,
            column: 41,
            before: vec![to(4, 4, "f(A)")],
            after: vec![to(6, 5, "f<A>"), to(7, 7, "")],
        };
        assert_eq!(read_renamed(&dir, plan, id), None);
        for rows in [vec![], vec![row.clone()], vec![row.clone(), row]] {
            write_renamed(&dir, plan, id, &rows).unwrap();
            assert_eq!(read_renamed(&dir, plan, id), Some(rows));
        }
        assert_eq!(read_renamed(&dir, key, id), None);
        let file = dir.join(format!("{id}.renamed"));
        std::fs::copy(&file, dir.join(format!("{key}.renamed"))).unwrap();
        assert_eq!(read_renamed(&dir, plan, key), None);
        let mut bytes = std::fs::read(&file).unwrap();
        bytes.pop();
        std::fs::write(&file, &bytes).unwrap();
        assert_eq!(read_renamed(&dir, plan, id), None);
    }
}
