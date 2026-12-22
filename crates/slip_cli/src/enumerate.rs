//! Store-backed two-pass enumeration for `slip declare` (`docs/wp/WP-172.md`
//! item 8; `spec/exec.md` §8.8).
//!
//! Reads every observer's round-0 map shard from the store (over the whole
//! plan, never narrowed by `--only` / `--limit`), collects the distinct
//! `OwnedList` blob ids, and runs `slip_reduce::existing`'s two passes on up
//! to as many threads as CPU tokens can be had without waiting.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use slip_exec::store::Store;
use slip_model::declared::ExistingLocal;
use slip_model::formats::content_id;
use slip_model::hash::content_digest;
use slip_model::keys::RuleTable;
use slip_model::owned_lists::{ExistingRecord, OwnedList};
use slip_model::text_escape::escape;
use slip_model::transform::Ownership;
use slip_model::{Digest, Phase, Plan, RunRecord, Shard, Status};
use slip_reduce::existing::{Amend, Enumerated, ReviewLine, Selected, Spaces};

use crate::commands::{self, Failure};

/// Outcome of running `enumerate` against the store's map shards.
pub(crate) struct EnumeratedRun {
    pub(crate) result: Enumerated,
    pub(crate) map_run_id: Digest,
    pub(crate) files_id: Digest,
    pub(crate) ok_observers: u64,
    pub(crate) skipped_observers: u64,
    pub(crate) distinct_lists: u64,
}

impl EnumeratedRun {
    /// Counts for `<store>/existing/<declared id>` and stdout summary.
    pub(crate) fn record(&self) -> ExistingRecord {
        let whole = self.result.whole_count() as u64;
        let keys = (self.result.existing.len() as u64).saturating_sub(whole);
        let local = self.result.existing_local.len() as u64;
        ExistingRecord {
            map_run: self.map_run_id,
            files: self.files_id,
            whole,
            keys,
            local,
            lists: self.distinct_lists,
            observers: self.ok_observers,
            skipped: self.skipped_observers,
        }
    }

    /// Renders `--existing-list` (`docs/wp/WP-172.md` item 8), filling in
    /// pre-image names for `given` entries the enumeration did not list itself
    /// and sorting by `(name, key)`.
    pub(crate) fn format_review(&self, given_names: &HashMap<Digest, String>) -> String {
        let mut lines: Vec<ReviewLine> = self
            .result
            .review
            .iter()
            .cloned()
            .map(|r| match r {
                ReviewLine::Given { key, name, file } if name.is_empty() => ReviewLine::Given {
                    key,
                    name: given_names.get(&key).cloned().unwrap_or_default(),
                    file,
                },
                other => other,
            })
            .collect();
        lines.sort_by(ReviewLine::cmp_review);

        let mut out = String::new();
        let _ = writeln!(
            out,
            "source {} files {} observers {} lists {}",
            self.map_run_id, self.files_id, self.ok_observers, self.distinct_lists
        );
        for line in &lines {
            let full = line.key().to_string();
            let k16 = &full[..16];
            let name = escape(line.name().as_bytes());
            match line {
                ReviewLine::Whole { spaces, entries, .. } => {
                    let _ = writeln!(out, "whole {k16} {name} {spaces} {entries}");
                }
                ReviewLine::Entity { file, line: ln, column: col, .. } => {
                    let _ = writeln!(out, "entity {k16} {name} {}:{ln}:{col}", escape(file));
                }
                ReviewLine::Local { file, line: ln, column: col, .. } => {
                    let _ = writeln!(out, "local {k16} {name} @ {}:{ln}:{col}", escape(file));
                }
                ReviewLine::Unlisted { .. } => {
                    let _ = writeln!(out, "unlisted {k16} {name}");
                }
                ReviewLine::Given { .. } => {
                    let _ = writeln!(out, "given {k16} {name}");
                }
                ReviewLine::Members { entries, .. } => {
                    let _ = writeln!(out, "members {k16} {name} {entries}");
                }
                ReviewLine::Opening { file, .. } => {
                    let _ = writeln!(out, "opening {k16} {name} @ {}", escape(file));
                }
            }
        }
        out
    }

    /// `members <key, 16 hex> <name> <entries>` for each produced space an
    /// explicit `members` line overrode, sorted by `(name, key)`: the same
    /// lines `--existing-list` writes, for standard output.
    pub(crate) fn produced_members_lines(&self) -> Vec<String> {
        let mut lines: Vec<&ReviewLine> =
            self.result.review.iter().filter(|r| matches!(r, ReviewLine::Members { .. })).collect();
        lines.sort_by(|a, b| a.cmp_review(b));
        lines
            .into_iter()
            .map(|r| {
                let full = r.key().to_string();
                let entries = match r {
                    ReviewLine::Members { entries, .. } => *entries,
                    _ => unreachable!("filtered to `members` lines"),
                };
                format!("members {} {} {entries}", &full[..16], escape(r.name().as_bytes()))
            })
            .collect()
    }
}

/// Per-observer result from phase 0 (reading round-0 map shards).
enum ShardRead {
    Skipped,
    Ok(Vec<Digest>),
    Err(String),
}

fn show_main(path: &[u8]) -> String {
    String::from_utf8_lossy(path).into_owned()
}

/// Loads and validates the plan's latest map run record from `store`,
/// returning its content id.
fn latest_map_run_id(store: &Store, plan_id: &Digest) -> commands::Result<Digest> {
    let Some(bytes) = store
        .latest_run(plan_id, Phase::Map)
        .map_err(|e| commands::store_failure(store.root(), &e))?
    else {
        return Err(Failure::Input(format!(
            "declare: plan {plan_id} has no map run in the store {}; run slip parse with --owned first",
            store.root().display()
        )));
    };
    let run = RunRecord::from_bytes(&bytes).map_err(|e| {
        Failure::Input(format!("declare: plan {plan_id}'s latest map run record: {e}"))
    })?;
    let current_kiln = slip_kiln::kiln_version();
    if run.run.tool_kiln != current_kiln {
        return Err(Failure::Input(format!(
            "declare: plan {plan_id}'s latest map run was made with kiln {}, but this slip links \
             kiln {current_kiln}; run slip parse again with this slip",
            run.run.tool_kiln
        )));
    }
    content_id(&bytes).map_err(|e| {
        Failure::Input(format!("declare: plan {plan_id}'s latest map run record: {e}"))
    })
}

/// Reads and checks one observer's round-0 map shard.
fn read_observer_shard(
    store: &Store,
    plan_id: &Digest,
    observer_id: &Digest,
    main_path: &[u8],
    files_id: &Digest,
) -> ShardRead {
    let bytes = match store.read_shard(plan_id, Phase::Map, 0, observer_id) {
        Ok(Some(b)) => b,
        Ok(None) => return ShardRead::Skipped,
        Err(e) => {
            return ShardRead::Err(format!(
                "cannot read the map shard of {}: {e}",
                show_main(main_path)
            ));
        }
    };
    let shard = match Shard::from_bytes(&bytes) {
        Ok(s) => s,
        Err(e) => {
            return ShardRead::Err(format!(
                "the map shard of {} cannot be decoded: {e}",
                show_main(main_path)
            ));
        }
    };
    if shard.observer != *observer_id || shard.phase != Phase::Map || shard.round != 0 {
        return ShardRead::Err(format!(
            "the map shard of {} is for another observer, phase or round",
            show_main(main_path)
        ));
    }
    if shard.outcome.status != Status::Ok {
        return ShardRead::Skipped;
    }
    let Some(ol) = shard.owned_lists else {
        return ShardRead::Err(format!(
            "the map shard of {} has no owned lists; run slip parse with --owned",
            show_main(main_path)
        ));
    };
    if ol.files != *files_id {
        return ShardRead::Err(format!(
            "the map shard of {} has owned lists for files {}, not {files_id}",
            show_main(main_path),
            ol.files
        ));
    }
    let incomplete = shard.counters.iter().any(|c| c.name == "map.owned.incomplete" && c.value > 0);
    let unkeyed =
        shard.counters.iter().find(|c| c.name == "map.owned.unkeyed").map_or(0, |c| c.value);
    let causes: Vec<&str> = shard
        .counters
        .iter()
        .filter(|c| c.name.starts_with("map.owned.cause.") && c.value > 0)
        .map(|c| c.name.trim_start_matches("map.owned.cause."))
        .collect();
    if incomplete || unkeyed > 0 || !causes.is_empty() {
        let mut detail = Vec::new();
        if unkeyed > 0 {
            detail.push(format!("{unkeyed} unkeyed"));
        }
        if !causes.is_empty() {
            detail.push(format!("causes: {}", causes.join(", ")));
        }
        if detail.is_empty() {
            detail.push("incomplete".to_owned());
        }
        return ShardRead::Err(format!(
            "the map shard of {} has incomplete owned lists ({})",
            show_main(main_path),
            detail.join("; ")
        ));
    }
    ShardRead::Ok(ol.lists)
}

/// Reads and decodes one `OwnedList` blob, formatting errors with the list id
/// and the first observer in plan order that names it.
fn read_owned_list(store: &Store, list_id: &Digest, main_path: &[u8]) -> Result<OwnedList, String> {
    let bytes = match store.read_blob(list_id) {
        Ok(Some(b)) => b,
        Ok(None) => {
            return Err(format!(
                "owned list {list_id} (named by {}) is missing from the store",
                show_main(main_path)
            ));
        }
        Err(e) => {
            return Err(format!("owned list {list_id} (named by {}): {e}", show_main(main_path)));
        }
    };
    OwnedList::from_bytes(&bytes).map_err(|e| {
        format!("owned list {list_id} (named by {}) cannot be decoded: {e}", show_main(main_path))
    })
}

/// Records the deterministically earliest blob error `(obs_idx, list_id, msg)`.
fn offer_blob_err(
    slot: &Mutex<Option<(usize, Digest, String)>>,
    obs_idx: usize,
    list_id: Digest,
    msg: String,
) {
    let mut g = slot.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if g.as_ref().is_none_or(|cur| (obs_idx, list_id) < (cur.0, cur.1)) {
        *g = Some((obs_idx, list_id, msg));
    }
}

/// Acquires as many CPU tokens as can be had without waiting (as `slip plan`
/// does, `spec/exec.md` §8.1), returning the thread count (`>= 1`) and the
/// token guard to drop once parallel work finishes.
fn acquire_tokens(jobs: Option<usize>) -> (usize, Vec<slip_exec::jobserver::Token>) {
    let tokens = commands::token_pool(jobs);
    let mut held = Vec::new();
    while held.len() < tokens.jobs() {
        match tokens.try_acquire() {
            Some(t) => held.push(t),
            None => break,
        }
    }
    let threads = held.len().max(1);
    (threads, held)
}

/// Reads every observer's round-0 map shard of `plan` from `store` and runs
/// `slip_reduce::existing`'s two-pass enumeration under `rules` and `amend`.
#[allow(clippy::too_many_arguments, clippy::too_many_lines, reason = "three clean parallel phases")]
pub(crate) fn run(
    store: &Store,
    plan: &Plan,
    plan_id: &Digest,
    files: &Ownership,
    rules: &RuleTable,
    given: &[Digest],
    given_local: &[ExistingLocal],
    members: &[Digest],
    unlisted: &[Digest],
    unlisted_parents: &[Digest],
    members_only: bool,
    jobs: Option<usize>,
) -> commands::Result<EnumeratedRun> {
    let map_run_id = latest_map_run_id(store, plan_id)?;
    let files_id = content_digest(&files.to_bytes());

    // Ensure SIGTERM/SIGINT returns held jobserver tokens even for read-only
    // commands (`slip declare`, `slip units`) that do not install a store lock
    // cleanup handler (idempotent if the caller already installed one).
    slip_exec::signals::install(Box::new(|| {}));
    let (threads, held_tokens) = acquire_tokens(jobs);

    // Phase 0: read round-0 map shards for EVERY observer of the plan.
    let n_obs = plan.observers.len();
    let shard_results: Vec<Mutex<Option<ShardRead>>> =
        (0..n_obs).map(|_| Mutex::new(None)).collect();
    let next_obs = AtomicUsize::new(0);
    let shard_workers = threads.min(n_obs).max(1);
    let read_shards = || {
        loop {
            let i = next_obs.fetch_add(1, Ordering::Relaxed);
            if i >= n_obs {
                break;
            }
            let o = &plan.observers[i];
            let res = read_observer_shard(store, plan_id, &o.id, &o.main.path, &files_id);
            *shard_results[i].lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(res);
        }
    };
    if shard_workers == 1 {
        read_shards();
    } else {
        std::thread::scope(|s| {
            for _ in 0..shard_workers {
                s.spawn(read_shards);
            }
        });
    }

    // Collect distinct list ids in plan order, reporting the earliest error in plan order.
    let mut ok_observers = 0u64;
    let mut skipped_observers = 0u64;
    let mut distinct: BTreeMap<Digest, usize> = BTreeMap::new();
    for (i, slot) in shard_results.into_iter().enumerate() {
        let res = slot
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .expect("every observer processed");
        match res {
            ShardRead::Err(msg) => {
                drop(held_tokens);
                return Err(Failure::Input(format!("declare: {msg}")));
            }
            ShardRead::Skipped => skipped_observers += 1,
            ShardRead::Ok(lists) => {
                ok_observers += 1;
                for id in lists {
                    distinct.entry(id).or_insert(i);
                }
            }
        }
    }

    let list_entries: Vec<(Digest, usize)> = distinct.into_iter().collect();
    let distinct_lists = list_entries.len() as u64;
    let list_workers = threads.min(list_entries.len()).max(1);

    // Pass 1: read each distinct blob once and fold spaces into `Spaces`.
    let next_p1 = AtomicUsize::new(0);
    let err_p1: Mutex<Option<(usize, Digest, String)>> = Mutex::new(None);
    let parts_p1: Mutex<Vec<Spaces>> = Mutex::new(Vec::new());
    let pass1_work = || {
        let mut local = Spaces::new();
        loop {
            let k = next_p1.fetch_add(1, Ordering::Relaxed);
            if k >= list_entries.len() {
                break;
            }
            let (list_id, obs_idx) = list_entries[k];
            let main_path = &plan.observers[obs_idx].main.path;
            match read_owned_list(store, &list_id, main_path) {
                Ok(list) => {
                    if let Err(e) = local.add(&list_id, &list) {
                        offer_blob_err(
                            &err_p1,
                            obs_idx,
                            list_id,
                            format!("{e} (named by {})", show_main(main_path)),
                        );
                    }
                }
                Err(msg) => offer_blob_err(&err_p1, obs_idx, list_id, msg),
            }
        }
        parts_p1.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(local);
    };
    if list_workers == 1 {
        pass1_work();
    } else {
        std::thread::scope(|s| {
            for _ in 0..list_workers {
                s.spawn(pass1_work);
            }
        });
    }
    if let Some((_, _, msg)) =
        err_p1.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner)
    {
        drop(held_tokens);
        return Err(Failure::Input(format!("declare: {msg}")));
    }
    let mut spaces = Spaces::new();
    for part in parts_p1.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner) {
        if let Err(e) = spaces.merge(part) {
            drop(held_tokens);
            return Err(Failure::Input(format!("declare: {e}")));
        }
    }

    let amend = Amend { given, given_local, members, unlisted, unlisted_parents, members_only };
    let decided = match spaces.decide(rules, &amend) {
        Ok(d) => d,
        Err(e) => {
            drop(held_tokens);
            return Err(Failure::Input(format!("declare: {e}")));
        }
    };

    // Pass 2: read each distinct blob once more and select kept entries.
    let next_p2 = AtomicUsize::new(0);
    let err_p2: Mutex<Option<(usize, Digest, String)>> = Mutex::new(None);
    let parts_p2: Mutex<Vec<Selected>> = Mutex::new(Vec::new());
    let pass2_work = || {
        let mut local = Selected::new();
        loop {
            let k = next_p2.fetch_add(1, Ordering::Relaxed);
            if k >= list_entries.len() {
                break;
            }
            let (list_id, obs_idx) = list_entries[k];
            let main_path = &plan.observers[obs_idx].main.path;
            match read_owned_list(store, &list_id, main_path) {
                Ok(list) => decided.select(&list, &mut local),
                Err(msg) => offer_blob_err(&err_p2, obs_idx, list_id, msg),
            }
        }
        parts_p2.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(local);
    };
    if list_workers == 1 {
        pass2_work();
    } else {
        std::thread::scope(|s| {
            for _ in 0..list_workers {
                s.spawn(pass2_work);
            }
        });
    }
    drop(held_tokens);

    if let Some((_, _, msg)) =
        err_p2.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner)
    {
        return Err(Failure::Input(format!("declare: {msg}")));
    }

    let selected_parts = parts_p2.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
    let result = decided.finish(selected_parts);

    Ok(EnumeratedRun {
        result,
        map_run_id,
        files_id,
        ok_observers,
        skipped_observers,
        distinct_lists,
    })
}
