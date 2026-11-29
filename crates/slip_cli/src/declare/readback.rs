//! `slip declare`'s resolver for the declared writer (WP-197 FR1;
//! `spec/migrate.md` §8.4): the records' §6.1 names of the writer's
//! entities, and the reading of its text by the functions `slip declare`
//! reads a file with ([`read`], [`resolve_with`], [`finish`]), each `kept`
//! and `existing` line also resolved alone, as those functions resolve it,
//! so that the writer compares every line with its key.
//!
//! The records are the ones `slip declare` reads (`spec/exec.md` §8.8):
//! `pre`, every pre-image's with no rules; `post`, the post-images' with no
//! rules (needed only when a `relocate` line names a parent); `post_mapped`,
//! the post-images' under the rules and `existing` lists the lines give
//! (the writer's `Declared`), with the run's files; and `facts`, the
//! pre-images' facts under the run's files, merged.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use slip_digest::records::{Facts, Record};
use slip_model::Digest;
use slip_model::keys::KeyKind;
use slip_reduce::declare_writer::{
    LineEntity, LineKeys, LineResolver, LineSet, ReadBack, ReadBackError,
};

use super::{
    ExistingState, Index, Line, LineError, finish, read, resolve_existing, resolve_in, resolve_with,
};

/// The resolver over one run's records.
pub struct Readback<'r> {
    pre_records: &'r [Record],
    post_records: &'r [Record],
    mapped_records: &'r [Record],
    facts: &'r Facts,
    pre: Index<'r>,
    mapped: Index<'r>,
    pre_by_id: HashMap<Digest, Vec<&'r Record>>,
    mapped_by_id: HashMap<Digest, Vec<&'r Record>>,
}

impl std::fmt::Debug for Readback<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Readback")
            .field("pre", &self.pre_records.len())
            .field("post", &self.post_records.len())
            .field("post_mapped", &self.mapped_records.len())
            .finish_non_exhaustive()
    }
}

fn by_id(records: &[Record]) -> HashMap<Digest, Vec<&Record>> {
    let mut out: HashMap<Digest, Vec<&Record>> = HashMap::new();
    for r in records {
        out.entry(r.id).or_default().push(r);
    }
    out
}

impl<'r> Readback<'r> {
    pub fn new(
        pre: &'r [Record],
        post: &'r [Record],
        post_mapped: &'r [Record],
        facts: &'r Facts,
    ) -> Readback<'r> {
        Readback {
            pre_records: pre,
            post_records: post,
            mapped_records: post_mapped,
            facts,
            pre: Index::new(pre),
            mapped: Index::new(post_mapped),
            pre_by_id: by_id(pre),
            mapped_by_id: by_id(post_mapped),
        }
    }
}

fn refused(e: &LineError) -> ReadBackError {
    ReadBackError { line: e.line, detail: format!("{}: {}", e.kind.name(), e.detail) }
}

impl LineResolver for Readback<'_> {
    /// The least §6.1 name of a unit of `key` (and `kind`) in `set` that no
    /// unit of another key and the same kind has, and that no unit of it
    /// has with a fallback key; with the kind when units of other kinds have
    /// that name too. `slip declare` resolves such a text to `key` alone.
    fn entity(&self, set: LineSet, key: Digest, kind: KeyKind) -> Result<LineEntity, String> {
        let (index, ids, shown) = match set {
            LineSet::PreImages => (&self.pre, &self.pre_by_id, "pre-images"),
            LineSet::PostMapped => (&self.mapped, &self.mapped_by_id, "post-images (mapped)"),
        };
        let names: BTreeSet<&str> = ids
            .get(&key)
            .into_iter()
            .flatten()
            .filter(|r| r.kind == kind)
            .map(|r| r.name.as_str())
            .collect();
        if names.is_empty() {
            return Err(format!(
                "no unit of the {shown} has the key {key} and the kind {}",
                kind.name()
            ));
        }
        for name in &names {
            let all = index.by_name.get(name).map_or(&[][..], Vec::as_slice);
            let same_kind: Vec<&&Record> = all.iter().filter(|r| r.kind == kind).collect();
            let alone = same_kind.iter().all(|r| r.id == key && r.key.is_some());
            if !alone {
                continue;
            }
            let with_kind = all.iter().any(|r| r.id != key || r.kind != kind);
            return Ok(LineEntity { kind, with_kind, text: (*name).to_owned() });
        }
        let list: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
        Err(format!(
            "every name of it in the {shown} ({}) names another unit of the kind {} too, or a fallback key",
            list.join(", "),
            kind.name()
        ))
    }

    fn read_back(&self, text: &str) -> Result<ReadBack, ReadBackError> {
        let lines: Vec<(u64, Line)> = read(text).map_err(|e| refused(&e))?;
        let resolved = resolve_with(&lines, self.pre_records, self.post_records, self.facts)
            .map_err(|e| refused(&e))?;
        let declared = finish(&lines, resolved, self.mapped_records).map_err(|e| refused(&e))?;
        // Each `kept` and `existing` line alone, as `finish` and
        // `resolve_with` resolve it.
        let mut out: BTreeMap<u64, LineKeys> = BTreeMap::new();
        for (n, l) in &lines {
            match l {
                Line::Kept(e) => {
                    let r = resolve_in(e, &self.mapped, "post-images")
                        .map_err(|(_, d)| ReadBackError { line: *n, detail: d })?;
                    out.insert(*n, LineKeys { keys: vec![(r.id, r.kind)], local: Vec::new() });
                }
                Line::Existing(e) => {
                    let mut state = ExistingState::default();
                    resolve_existing(*n, e, &self.pre, self.facts, &mut state)
                        .map_err(|e| refused(&e))?;
                    let r = resolve_in(e, &self.pre, "pre-images")
                        .map_err(|(_, d)| ReadBackError { line: *n, detail: d })?;
                    let local = state.local.into_iter().map(|l| (l.key, l.file)).collect();
                    out.insert(*n, LineKeys { keys: vec![(r.id, r.kind)], local });
                }
                _ => {}
            }
        }
        Ok(ReadBack { declared, lines: out })
    }
}
