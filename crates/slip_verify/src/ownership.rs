//! Cross-observer ownership agreement fold (`spec/verify.md` §9.6; work
//! package WP-150 stage 3).
//!
//! Pure and part of the trusted base: no I/O, no front end, completely
//! deterministic and independent of worker count or shard arrival order.
//!
//! Two joins over sorted entry streams from this run's `verified` and
//! `mismatch` shards (`OwnershipList` blobs):
//!
//! - **Split** (`ConflictKind::Split`): `made.key == fixed_T.key` (pre-image
//!   key; one pre-image entity split into two post-image entities).
//! - **Merge** (`ConflictKind::Merge`): `made.post == Some(fixed_M.key)`
//!   (post-image key; two pre-image entities merged into one post-image
//!   entity, including an owned header entered through a read-only file).
//!
//! A `Fixed` `T` entry alone is nothing; a `Fixed` `M` entry alone is nothing.
//! `Fixed.name` is display-only and is NEVER compared in any join.
//!
//! **Fail closed on unkeyable entries** (WP-150 item 9): a `Made` entry with
//! `post == None` cannot participate in the merge join, and a `Fixed` entry
//! with `FixedAs::Unkeyable` could not form its as-if-owned (or chain) key.
//! Both are deduplicated, reported in [`OwnershipFoldResult::unkeyable`], and
//! forbid `verified`.

use std::collections::BTreeSet;

use slip_model::Digest;
use slip_model::ownership::{FixedAs, OwnershipList};

/// Kind of cross-observer ownership conflict (`spec/verify.md` §9.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConflictKind {
    /// Split (T join): `made.key == fixed_T.key`.
    Split = 0,
    /// Merge (M join): `made.post == Some(fixed_M.key)`.
    Merge = 1,
}

impl ConflictKind {
    /// Name in JSON and text reports.
    pub fn name(self) -> &'static str {
        match self {
            ConflictKind::Split => "split",
            ConflictKind::Merge => "merge",
        }
    }
}

/// Kind of unkeyable ownership entry (WP-150 item 9, fail closed).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnkeyableKind {
    /// Owned `made` entry whose post-image key (`post`) could not be formed.
    Made = 0,
    /// Dependency `fixed` entry whose as-if-owned (or namespace-chain) key
    /// could not be formed.
    Fixed = 1,
}

impl UnkeyableKind {
    /// Name in JSON and text reports.
    pub fn name(self) -> &'static str {
        match self {
            UnkeyableKind::Made => "made",
            UnkeyableKind::Fixed => "fixed",
        }
    }
}

/// One `made` record in a sorted stream fed to [`fold_part`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadeStreamEntry {
    /// The original ownership list's pre-image key, also for the M join.
    pub made_key: Digest,
    /// Join key: `made.key` for split, `made.post.unwrap()` for merge.
    pub join_key: Digest,
    /// Subject path of the made entity's file.
    pub file: Vec<u8>,
    /// Index of the rule in `Declared.rules`.
    pub rule: u64,
    pub line: u64,
    pub column: u64,
    /// Least plan position among folded observers naming this list.
    pub first: u64,
    /// Number of folded observers naming this list.
    pub observers: u64,
}

/// One `fixed` record (T or M) in a sorted stream fed to [`fold_part`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixedStreamEntry {
    /// Join key (`fixed.key`).
    pub key: Digest,
    /// Subject path of the dependency declaration's file.
    pub file: Vec<u8>,
    /// Read-only includer path (empty unless read-only by include chain alone).
    pub through: Vec<u8>,
    pub line: u64,
    pub column: u64,
    /// Display-only entity name (`FixedEntry.name`); never joined.
    pub name: String,
    /// Least plan position among folded observers naming this list.
    pub first: u64,
    /// Number of folded observers naming this list.
    pub observers: u64,
}

/// One unkeyable record (`Made.post == None` or `FixedAs::Unkeyable`) in a
/// sorted stream fed to [`fold_part`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnkeyableStreamEntry {
    pub key: Digest,
    pub kind: UnkeyableKind,
    pub file: Vec<u8>,
    pub through: Vec<u8>,
    /// Rule index for `UnkeyableKind::Made`; `None` for `UnkeyableKind::Fixed`.
    pub rule: Option<u64>,
    pub line: u64,
    pub column: u64,
    /// Display name for `UnkeyableKind::Fixed`; empty for `UnkeyableKind::Made`.
    pub name: String,
    /// Least plan position among folded observers naming this list.
    pub first: u64,
    /// Number of folded observers naming this list.
    pub observers: u64,
}

/// One deduplicated cross-observer ownership conflict (`spec/verify.md` §9.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnershipConflict {
    /// The moving declaration identified by the winning made entry.
    pub made_key: Digest,
    pub kind: ConflictKind,
    pub key: Digest,
    /// Display name from the winning fixed entry (display-only).
    pub name: String,
    pub made_file: Vec<u8>,
    pub made_line: u64,
    pub made_column: u64,
    pub made_rule: u64,
    pub made_first: u64,
    pub made_first_main: Vec<u8>,
    pub made_observers: u64,
    pub fixed_file: Vec<u8>,
    pub fixed_through: Vec<u8>,
    pub fixed_line: u64,
    pub fixed_column: u64,
    pub fixed_first: u64,
    pub fixed_first_main: Vec<u8>,
    pub fixed_observers: u64,
}

/// One deduplicated unkeyable entry (`spec/verify.md` §9.6, WP-150 item 9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnkeyableEntry {
    pub kind: UnkeyableKind,
    pub key: Digest,
    pub name: String,
    pub file: Vec<u8>,
    pub through: Vec<u8>,
    pub rule: Option<u64>,
    pub line: u64,
    pub column: u64,
    pub first: u64,
    pub first_main: Vec<u8>,
    pub observers: u64,
}

/// Run-level result of the cross-observer ownership fold (`spec/verify.md` §9.6).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnershipFoldResult {
    /// Number of observers whose ownership lists were folded (`verified` and
    /// `mismatch` shards with valid blobs).
    pub folded_observers: u64,
    /// Total distinct ownership conflicts found across all partitions.
    pub total_conflicts: u64,
    /// First `limit` conflicts, sorted by `(key, kind)`.
    pub conflicts: Vec<OwnershipConflict>,
    /// Total distinct unkeyable entries found across all partitions.
    pub total_unkeyable: u64,
    /// First `limit` unkeyable entries, sorted by `(key, kind)`.
    pub unkeyable: Vec<UnkeyableEntry>,
}

impl OwnershipFoldResult {
    /// Total count of ownership issues forbidding `verified` (conflicts +
    /// unkeyable entries).
    pub fn issue_count(&self) -> usize {
        usize::try_from(self.total_conflicts.saturating_add(self.total_unkeyable))
            .unwrap_or(usize::MAX)
    }
}

/// Deterministic tie-breaker key for picking the winning `made` entry among
/// those sharing a join key: least plan position first, then `(file, line,
/// column, rule)`.
fn made_rank(m: &MadeStreamEntry) -> (u64, &[u8], u64, u64, u64) {
    (m.first, &m.file, m.line, m.column, m.rule)
}

/// Deterministic tie-breaker key for picking the winning `fixed` entry among
/// those sharing a join key: least plan position first, then `(file, through,
/// line, column, name)`.
fn fixed_rank(f: &FixedStreamEntry) -> (u64, &[u8], &[u8], u64, u64, &str) {
    (f.first, &f.file, &f.through, f.line, f.column, &f.name)
}

/// Deterministic tie-breaker key for picking the winning unkeyable entry among
/// those sharing `(key, kind)`: least plan position first, then `(file,
/// through, line, column, rule, name)`.
fn unkeyable_rank(u: &UnkeyableStreamEntry) -> (u64, &[u8], &[u8], u64, u64, Option<u64>, &str) {
    (u.first, &u.file, &u.through, u.line, u.column, u.rule, &u.name)
}

/// Merge-joins one sorted `made` stream with one sorted `fixed` stream.
fn join_stream(
    kind: ConflictKind,
    made: &[MadeStreamEntry],
    fixed: &[FixedStreamEntry],
    folded_observers: u64,
    main_of: &dyn Fn(u64) -> Vec<u8>,
) -> Vec<OwnershipConflict> {
    assert!(
        made.windows(2).all(|w| w[0].join_key <= w[1].join_key),
        "fold_part: made stream is not sorted by join_key"
    );
    assert!(
        fixed.windows(2).all(|w| w[0].key <= w[1].key),
        "fold_part: fixed stream is not sorted by key"
    );
    let mut out = Vec::new();
    let (mut mi, mut fi) = (0usize, 0usize);
    while mi < made.len() && fi < fixed.len() {
        match made[mi].join_key.cmp(&fixed[fi].key) {
            std::cmp::Ordering::Less => {
                let k = made[mi].join_key;
                while mi < made.len() && made[mi].join_key == k {
                    mi += 1;
                }
            }
            std::cmp::Ordering::Greater => {
                let k = fixed[fi].key;
                while fi < fixed.len() && fixed[fi].key == k {
                    fi += 1;
                }
            }
            std::cmp::Ordering::Equal => {
                let key = made[mi].join_key;
                let m_start = mi;
                while mi < made.len() && made[mi].join_key == key {
                    mi += 1;
                }
                let f_start = fi;
                while fi < fixed.len() && fixed[fi].key == key {
                    fi += 1;
                }
                let m_run = &made[m_start..mi];
                let f_run = &fixed[f_start..fi];

                let best_m = m_run
                    .iter()
                    .min_by(|a, b| made_rank(a).cmp(&made_rank(b)))
                    .expect("non-empty made run");
                let m_obs = m_run
                    .iter()
                    .fold(0u64, |acc, e| acc.saturating_add(e.observers))
                    .min(folded_observers);

                let best_f = f_run
                    .iter()
                    .min_by(|a, b| fixed_rank(a).cmp(&fixed_rank(b)))
                    .expect("non-empty fixed run");
                let f_obs = f_run
                    .iter()
                    .fold(0u64, |acc, e| acc.saturating_add(e.observers))
                    .min(folded_observers);

                out.push(OwnershipConflict {
                    made_key: best_m.made_key,
                    kind,
                    key,
                    name: best_f.name.clone(),
                    made_file: best_m.file.clone(),
                    made_line: best_m.line,
                    made_column: best_m.column,
                    made_rule: best_m.rule,
                    made_first: best_m.first,
                    made_first_main: main_of(best_m.first),
                    made_observers: m_obs,
                    fixed_file: best_f.file.clone(),
                    fixed_through: best_f.through.clone(),
                    fixed_line: best_f.line,
                    fixed_column: best_f.column,
                    fixed_first: best_f.first,
                    fixed_first_main: main_of(best_f.first),
                    fixed_observers: f_obs,
                });
            }
        }
    }
    out
}

/// Deduplicates a sorted unkeyable entry stream by `(key, kind)`.
fn dedup_unkeyable(
    entries: &[UnkeyableStreamEntry],
    folded_observers: u64,
    main_of: &dyn Fn(u64) -> Vec<u8>,
) -> Vec<UnkeyableEntry> {
    assert!(
        entries.windows(2).all(|w| (w[0].key, w[0].kind) <= (w[1].key, w[1].kind)),
        "fold_part: unkeyable stream is not sorted by (key, kind)"
    );
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < entries.len() {
        let key = entries[i].key;
        let kind = entries[i].kind;
        let start = i;
        while i < entries.len() && entries[i].key == key && entries[i].kind == kind {
            i += 1;
        }
        let run = &entries[start..i];
        let best = run
            .iter()
            .min_by(|a, b| unkeyable_rank(a).cmp(&unkeyable_rank(b)))
            .expect("non-empty unkeyable run");
        let obs =
            run.iter().fold(0u64, |acc, e| acc.saturating_add(e.observers)).min(folded_observers);
        out.push(UnkeyableEntry {
            kind,
            key,
            name: best.name.clone(),
            file: best.file.clone(),
            through: best.through.clone(),
            rule: best.rule,
            line: best.line,
            column: best.column,
            first: best.first,
            first_main: main_of(best.first),
            observers: obs,
        });
    }
    out
}

/// Pure fold over one partition's sorted entry streams (`spec/verify.md` §9.6).
///
/// - `made_by_key`: sorted by `join_key` (the mapped pre-image key)
/// - `made_by_post`: sorted by `join_key` (the unmapped post-image key)
/// - `fixed_t`: sorted by `key` (`FixedAs::T`)
/// - `fixed_m`: sorted by `key` (`FixedAs::M`)
/// - `unkeyable`: sorted by `(key, kind)`
///
/// Returns `(conflicts, unkeyable)`, each sorted by `(key, kind)` with no
/// duplicate `(key, kind)`.
///
/// # Panics
///
/// If any input stream is not sorted by its join key.
pub fn fold_part(
    made_by_key: &[MadeStreamEntry],
    made_by_post: &[MadeStreamEntry],
    fixed_t: &[FixedStreamEntry],
    fixed_m: &[FixedStreamEntry],
    unkeyable: &[UnkeyableStreamEntry],
    folded_observers: u64,
    main_of: &dyn Fn(u64) -> Vec<u8>,
) -> (Vec<OwnershipConflict>, Vec<UnkeyableEntry>) {
    let mut conflicts =
        join_stream(ConflictKind::Split, made_by_key, fixed_t, folded_observers, main_of);
    let merges = join_stream(ConflictKind::Merge, made_by_post, fixed_m, folded_observers, main_of);
    conflicts.extend(merges);
    conflicts.sort_by_key(|c| (c.key, c.kind));
    let unkeyable_out = dedup_unkeyable(unkeyable, folded_observers, main_of);
    (conflicts, unkeyable_out)
}

#[derive(Default)]
struct Streams {
    made_by_key: Vec<MadeStreamEntry>,
    made_by_post: Vec<MadeStreamEntry>,
    fixed_t: Vec<FixedStreamEntry>,
    fixed_m: Vec<FixedStreamEntry>,
    unkeyable: Vec<UnkeyableStreamEntry>,
}

fn push_list_entries(streams: &mut Streams, list: &OwnershipList, first: u64, observers: u64) {
    if observers == 0 {
        return;
    }
    let mut seen_made_key: BTreeSet<Digest> = BTreeSet::new();
    let mut seen_made_post: BTreeSet<Digest> = BTreeSet::new();
    let mut seen_unkeyable_made: BTreeSet<Digest> = BTreeSet::new();
    for m in &list.made {
        if seen_made_key.insert(m.key) {
            streams.made_by_key.push(MadeStreamEntry {
                made_key: m.key,
                join_key: m.key,
                file: list.file.clone(),
                rule: m.rule,
                line: m.line,
                column: m.column,
                first,
                observers,
            });
        }
        match m.post {
            Some(post) if seen_made_post.insert(post) => {
                streams.made_by_post.push(MadeStreamEntry {
                    made_key: m.key,
                    join_key: post,
                    file: list.file.clone(),
                    rule: m.rule,
                    line: m.line,
                    column: m.column,
                    first,
                    observers,
                });
            }
            None if seen_unkeyable_made.insert(m.key) => {
                streams.unkeyable.push(UnkeyableStreamEntry {
                    key: m.key,
                    kind: UnkeyableKind::Made,
                    file: list.file.clone(),
                    through: Vec::new(),
                    rule: Some(m.rule),
                    line: m.line,
                    column: m.column,
                    name: String::new(),
                    first,
                    observers,
                });
            }
            _ => {}
        }
    }
    for f in &list.fixed {
        match f.as_ {
            FixedAs::T | FixedAs::M => {
                let entry = FixedStreamEntry {
                    key: f.key,
                    file: list.file.clone(),
                    through: list.through.clone(),
                    line: f.line,
                    column: f.column,
                    name: f.name.clone(),
                    first,
                    observers,
                };
                if f.as_ == FixedAs::T {
                    streams.fixed_t.push(entry);
                } else {
                    streams.fixed_m.push(entry);
                }
            }
            FixedAs::Unkeyable => streams.unkeyable.push(UnkeyableStreamEntry {
                key: f.key,
                kind: UnkeyableKind::Fixed,
                file: list.file.clone(),
                through: list.through.clone(),
                rule: None,
                line: f.line,
                column: f.column,
                name: f.name.clone(),
                first,
                observers,
            }),
        }
    }
}

/// Convenience pure fold over in-memory `(OwnershipList, first_position,
/// observer_count)` tuples: extracts and sorts the five streams, runs
/// [`fold_part`], and truncates the listed conflicts and unkeyable entries to
/// `limit` while keeping exact totals.
pub fn fold_lists(
    lists: &[(OwnershipList, u64, u64)],
    folded_observers: u64,
    limit: usize,
    main_of: &dyn Fn(u64) -> Vec<u8>,
) -> OwnershipFoldResult {
    let mut s = Streams::default();
    for (list, first, observers) in lists {
        push_list_entries(&mut s, list, *first, *observers);
    }

    s.made_by_key.sort_by_key(|e| e.join_key);
    s.made_by_post.sort_by_key(|e| e.join_key);
    s.fixed_t.sort_by_key(|e| e.key);
    s.fixed_m.sort_by_key(|e| e.key);
    s.unkeyable.sort_by_key(|e| (e.key, e.kind));

    let (mut conflicts, mut unkeyable_out) = fold_part(
        &s.made_by_key,
        &s.made_by_post,
        &s.fixed_t,
        &s.fixed_m,
        &s.unkeyable,
        folded_observers,
        main_of,
    );
    let total_conflicts = conflicts.len() as u64;
    let total_unkeyable = unkeyable_out.len() as u64;
    conflicts.truncate(limit);
    unkeyable_out.truncate(limit);
    OwnershipFoldResult {
        folded_observers,
        total_conflicts,
        conflicts,
        total_unkeyable,
        unkeyable: unkeyable_out,
    }
}
