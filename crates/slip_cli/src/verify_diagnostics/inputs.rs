//! WP-544. Successful opens are already in each verify shard. The optional
//! sidecar supplies the same parse's misses, which SHRD records only on maps.
//! Keep paths interned within one image. Readers often share most of them.
use super::{Decoder, Digest, Encoder, Path, Shard, content_id};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Readers {
    pub paths: BTreeMap<Vec<u8>, usize>,
    pub records: BTreeMap<Digest, Reading>,
}

pub(crate) struct Reading {
    pub inputs: Option<Vec<usize>>,
    pub missed: Option<Vec<usize>>,
    pub verdict: bool,
}

impl Readers {
    fn intern<'a>(&mut self, paths: impl Iterator<Item = &'a [u8]>) -> Vec<usize> {
        paths
            .map(|path| {
                if let Some(id) = self.paths.get(path) {
                    return *id;
                }
                let id = self.paths.len();
                self.paths.insert(path.to_vec(), id);
                id
            })
            .collect()
    }

    pub fn observe(&mut self, shard: &Shard, missed: Option<&[Vec<u8>]>) {
        let inputs =
            shard.inputs.as_ref().map(|files| self.intern(files.iter().map(|f| f.path.as_slice())));
        let missed = missed.map(|paths| self.intern(paths.iter().map(Vec::as_slice)));
        self.records
            .insert(shard.observer, Reading { inputs, missed, verdict: shard.verdict.is_some() });
    }
}

pub(crate) fn write(
    dir: &Path,
    plan: Digest,
    shard: &Shard,
    paths: &[Vec<u8>],
) -> std::io::Result<()> {
    let id = content_id(&shard.to_bytes()).map_err(std::io::Error::other)?;
    let mut e = Encoder::new();
    e.digest(&plan).digest(&id).count(paths.len());
    for path in paths {
        e.bytes(path);
    }
    let path = dir.join("inputs").join(id.to_string());
    let tmp = crate::verify_cmd::beside(&path);
    std::fs::write(&tmp, e.into_bytes())?;
    std::fs::rename(tmp, path)
}

pub(crate) fn read(dir: &Path, plan: Digest, id: Digest) -> Option<Vec<Vec<u8>>> {
    let bytes = std::fs::read(dir.join("inputs").join(id.to_string())).ok()?;
    let mut d = Decoder::new(&bytes);
    if d.digest().ok()? != plan || d.digest().ok()? != id {
        return None;
    }
    let mut paths = Vec::new();
    for _ in 0..d.count().ok()? {
        let path = d.bytes().ok()?;
        if paths.last().is_some_and(|prev: &Vec<u8>| prev.as_slice() >= path) {
            return None;
        }
        paths.push(path.to_vec());
    }
    d.finish().ok()?;
    Some(paths)
}
