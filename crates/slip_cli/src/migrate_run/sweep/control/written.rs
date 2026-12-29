//! WP-919. The last tier of a stay. Nothing that the refused readers read
//! declares a mover, and an edit still reaches one of them, whether or not a
//! row of it says what is wrong. What such an edit is written for stays. An
//! edit that is written for no mover is taken back.
use std::fmt::Write as _;

use super::stay::{Units, Whole};
use super::{
    BTreeMap, BTreeSet, Basis, Digest, Failure, Measured, Physical, Projection, Result, Rung,
    Shard, Site, Value, Written, commands, compare, coordinates, json_obj, json_u64, proposals,
    protocol,
};
use crate::migrate_run::judge::FIRST_JUDGE_ROUND;
use crate::transform::store::DiskFiles;
use slip_apply::Files as _;
use slip_model::Phase;
use slip_reduce::ladder::Piece;

pub(super) const REASON: &str = "written";
/// How many changed files the line of a reader lists.
const LISTED: usize = 8;

/// A refused reader, why an edit may reach it, and the changed files it reads.
pub(super) struct Reached {
    pub reader: Digest,
    pub main: Value,
    pub why: Option<String>,
    pub files: BTreeSet<Vec<u8>>,
}

/// What stays, or is taken back for which readers. Not both.
#[derive(Default)]
pub(super) struct Tier {
    pub units: Units,
    pub files: Vec<Whole>,
    pub taken: BTreeMap<Written, BTreeSet<Digest>>,
}

impl Reached {
    /// Whether an edit reaches the reader, or verify cannot rule one out.
    pub fn edited(&self) -> bool {
        self.why.is_some() || !self.files.is_empty()
    }

    /// Why the run ends with this reader refused.
    pub fn line(&self) -> String {
        let main = self.main.as_str().unwrap_or("a reader without a file");
        let mut line = format!("nothing is left to keep back for {main}: ");
        let files = self.files.iter().map(|path| String::from_utf8_lossy(path).into_owned());
        let listed: Vec<_> = files.take(LISTED).collect();
        let _ = match &self.why {
            _ if !listed.is_empty() => write!(line, "an edit reaches it in {}", listed.join(", ")),
            Some(why) => write!(line, "an edit may reach it, {why}"),
            None => write!(line, "no edit reaches it"),
        };
        if self.files.len() > LISTED {
            let _ = write!(line, " and {} more", self.files.len() - LISTED);
        }
        line
    }
}

impl Measured {
    /// Why `reader` is refused.
    pub(super) fn cause(&self, reader: Digest) -> String {
        let why = self.rows.cause(reader);
        let unread = why.is_empty() && self.unread.contains_key(&reader);
        if unread { "definition_recheck".into() } else { why }
    }

    /// For each of the `rejected` readers the answer of verify's own check
    /// (WP-623 §2), with the changed files that only its compiler reads, if it is
    /// refused for them (WP-713).
    pub(super) fn reached(
        &self,
        rejected: &protocol::Readers,
        basis: &Basis<'_>,
    ) -> Result<Vec<Reached>> {
        let round =
            basis.pass.map_or(FIRST_JUDGE_ROUND, |_| crate::migrate_run::pre_lane(basis.round));
        let reached = rejected.iter().map(|&id| {
            let reader = Digest(id);
            let bytes = basis
                .store
                .read_shard(&basis.plan_id, Phase::Map, round, &reader)
                .map_err(|e| commands::store_failure(basis.store.root(), &e))?;
            let map = bytes.map(|b| Shard::from_bytes(&b)).transpose();
            let map = map.map_err(|e| Failure::Input(format!("judged control map: {e}")))?;
            let (why, mut files) = map.map_or_else(
                || (Some("it has no map shard".into()), BTreeSet::new()),
                |map| self.reach.files(&self.image, &reader, &map),
            );
            let refusal = self.verdict.emitted.get(&reader);
            files.extend(refusal.into_iter().flat_map(|refusal| refusal.unlisted.iter().cloned()));
            Ok(Reached { reader, main: compare::main_of(basis.tracks, reader), why, files })
        });
        reached.collect()
    }
}

impl Projection {
    /// What the writes in the changed files of the refused readers are for: the
    /// movers that they name, and the smallest moving declarations around them.
    /// If there is none, the writes themselves, where the text before is an
    /// answer (`proposals::original`). A write that an earlier stay took back is
    /// not taken back again.
    pub(super) fn written(
        &self,
        m: &Measured,
        readers: &[Reached],
        movers: &BTreeSet<Digest>,
        table: &Physical,
    ) -> Tier {
        let mut by_file = BTreeMap::<&[u8], Vec<&Site>>::new();
        for (at, ladder) in &self.ladders.sites {
            if ladder.number() != 0 && !self.ladders.dropped.contains_key(at) {
                by_file.entry(coordinates(at).0).or_default().push(at);
            }
        }
        let sites = |of: &Reached| {
            let sites = of.files.iter().filter_map(|path| by_file.get(path.as_slice()));
            sites.flatten().copied().collect::<Vec<_>>()
        };
        let subjects = |at: &Site| self.ladders.sites[at].subjects.intersection(movers).copied();
        let named = |at: &&Site| {
            let (path, lo, ..) = coordinates(at);
            subjects(at).chain(self.survey.enclosing(path, lo, movers)).collect::<Vec<_>>()
        };
        // A group is one write, so it is for the movers of all its sites.
        let grouped = |at: &&Site| {
            let write = self.write_of(at);
            write.keys().flat_map(&subjects).collect::<Vec<_>>()
        };
        let mut tier = Tier::default();
        for hold in [&named as &dyn Fn(&&Site) -> Vec<Digest>, &grouped] {
            for of in readers {
                let units: BTreeSet<_> = sites(of).iter().flat_map(hold).collect();
                if units.is_empty() {
                    continue;
                }
                tier.units.extend(units.iter().map(|&key| (key, REASON)));
                let past_cure = m.unverifiable.get(&of.reader).map(|u| u.why.clone());
                tier.files.push(Whole {
                    reader: of.reader,
                    main: of.main.clone(),
                    reason: REASON,
                    why: past_cure.unwrap_or_else(|| m.cause(of.reader)),
                    held: units.len(),
                    units,
                });
            }
            if !tier.units.is_empty() {
                return tier;
            }
        }
        for of in readers {
            for at in sites(of) {
                let write = self.write_of(at);
                let free = |at: &Site| {
                    proposals::original(table, at, &self.ladders.sites[at].subjects, movers)
                };
                if !self.trace.kept_written.contains(&write) && write.keys().all(free) {
                    tier.taken.entry(write).or_default().insert(of.reader);
                }
            }
        }
        tier
    }
}

/// The rows of the writes that are taken back: one for each site and reader.
pub(super) fn sites_json(
    taken: &BTreeMap<Written, BTreeSet<Digest>>,
    basis: &Basis<'_>,
) -> Vec<Value> {
    let mut texts = BTreeMap::<&[u8], Vec<u8>>::new();
    for (site, rung) in taken.keys().flatten() {
        let copied = pieces(rung).iter().filter_map(|piece| match piece {
            Piece::Copy(range) => Some(range.path.as_slice()),
            _ => None,
        });
        for path in copied.chain([coordinates(site).0]) {
            if texts.contains_key(path) {
                continue;
            }
            let bytes = basis.pass.map_or_else(|| DiskFiles.read(path), |base| base.read(path));
            texts.extend(bytes.ok().map(|bytes| (path, bytes)));
        }
    }
    let mut rows = Vec::new();
    for (write, readers) in taken {
        for (site, rung) in write {
            let (path, lo, hi, _) = coordinates(site);
            let before = texts.get(path).and_then(|text| text.get(..usize::try_from(lo).ok()?));
            let line = before.map(|b| b.split(|byte| *byte == b'\n').count() as u64);
            for &reader in readers {
                rows.push(json_obj(vec![
                    ("file", Value::Str(String::from_utf8_lossy(path).into_owned())),
                    ("offset", json_u64(lo)),
                    ("end", json_u64(hi)),
                    ("line", line.map_or(Value::Null, json_u64)),
                    ("write", Value::Str(spelled(rung, &texts))),
                    ("main", compare::main_of(basis.tracks, reader)),
                ]));
            }
        }
    }
    rows
}

fn pieces(rung: &Rung) -> &[Piece] {
    match rung {
        Rung::Base => &[],
        Rung::Write { pieces, .. } => pieces,
    }
}

fn spelled(rung: &Rung, texts: &BTreeMap<&[u8], Vec<u8>>) -> String {
    let mut out = Vec::new();
    for piece in pieces(rung) {
        match piece {
            Piece::Literal(text)
            | Piece::Spelled { text, .. }
            | Piece::Identifier { text, .. }
            | Piece::Dependent { text, .. } => out.extend(text),
            Piece::Copy(range) => {
                let bounds = usize::try_from(range.lo).ok().zip(usize::try_from(range.hi).ok());
                let text = texts.get(range.path.as_slice()).zip(bounds);
                out.extend(text.and_then(|(text, (lo, hi))| text.get(lo..hi)).unwrap_or(b"..."));
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
