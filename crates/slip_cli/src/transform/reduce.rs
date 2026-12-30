//! `slip reduce` (`spec/exec.md` §8.12, `spec/edits.md` §10.2): the map
//! shards of a transform's round to the edit set and its declared
//! changes, published. It parses nothing and starts no worker.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::PathBuf;

use slip_exec::signals;
use slip_exec::store::{self as exec_store, Access, Object, Store};
use slip_model::declared::Declared;
use slip_model::editset::{EditSet, SetState};
use slip_model::transform::Transform;
use slip_model::{Digest, Plan};
use slip_reduce::{ClaimAlternative, Options, ReduceError, ResidueOptions};

use super::lines::{edit_set_details, edit_set_summary};
use super::store::{
    DiskFiles, StoreShards, map_phase_finished, request_of_round, selected_of_round,
};
use super::{CommandError, failure, store_error};
use crate::args::{DEFAULT_STORE, PlanSource, ReduceArgs};
use crate::commands::{self, Failure, load_plan, open_store, token_pool};
use crate::status;

/// §5.6's `fan_in`.
const FAN_IN: usize = 64;

/// What [`reduce_round`] made: the edit set and its id, and its declared
/// changes and their id if it is accepted.
pub type Reduced = (Digest, EditSet, Option<(Digest, Declared)>);

/// Runs reduce over round `round` of `plan` (id `plan_id`) for the
/// observers at `selected` (indices of the plan, from
/// `selected_of_round`) and the request `request`, on `threads` threads
/// with the store's scratch directory for its runs; publishes the edit set
/// (`EDTS`) and, if it is accepted, its declared changes (`DECL`). The
/// edit set depends on neither `threads` nor the scratch directory (§5.3).
///
/// Under guard G1 (`spec/edits.md` §4.2): when an observer of `plan`,
/// selected or not, could know a header unit (`guard::header_units`), a
/// set that would be accepted with an insertion edit is refused with
/// `header_units`.
///
/// A shard reduce refuses, a shard of another request included (§5.7), is
/// an `Input` error naming the observer, its main file and its shard; two
/// files of the edit set that are one file now
/// (`slip_apply::one_name_per_file`) are an `Input` error naming both,
/// before the set is published.
pub fn reduce_round(
    store: &Store,
    plan_id: Digest,
    plan: &Plan,
    round: u64,
    selected: &[usize],
    request: (Digest, &Transform),
    threads: usize,
) -> Result<Reduced, CommandError> {
    reduce_round_with_residue(store, plan_id, plan, round, selected, request, threads, None, None)
}

/// As [`reduce_round`], optionally admitting residue on the final migration round.
#[allow(clippy::too_many_arguments)]
pub(crate) fn reduce_round_with_residue(
    store: &Store,
    plan_id: Digest,
    plan: &Plan,
    round: u64,
    selected: &[usize],
    request: (Digest, &Transform),
    threads: usize,
    residue: Option<&ResidueOptions<'_>>,
    withheld: Option<&BTreeSet<Digest>>,
) -> Result<Reduced, CommandError> {
    reduce_round_with_claims(
        store, plan_id, plan, round, selected, request, threads, residue, None, withheld,
    )
}

/// D-1 alternatives are staged without publishing an edit set. A preview
/// retains independent groups when the ordinary reduction is refused.
pub(crate) struct JudgeClaims<'a> {
    pub alternatives: &'a BTreeMap<Digest, Vec<ClaimAlternative>>,
    pub preview: bool,
    pub ladders: Option<&'a slip_reduce::ladder::Ladders>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn reduce_round_with_claims(
    store: &Store,
    plan_id: Digest,
    plan: &Plan,
    round: u64,
    selected: &[usize],
    request: (Digest, &Transform),
    threads: usize,
    residue: Option<&ResidueOptions<'_>>,
    claims: Option<&JudgeClaims<'_>>,
    withheld: Option<&BTreeSet<Digest>>,
) -> Result<Reduced, CommandError> {
    if !request.1.batch.is_empty() {
        let sets = line_sets(store, plan_id, plan, round, selected, request, threads)?;
        return publish_batch(store, &sets, request.1);
    }
    let shards = StoreShards::new(store, plan_id, plan, round, selected)
        .with_alternatives(
            claims.map(|claims| claims.alternatives),
            claims.is_some_and(|claims| claims.preview),
            claims.and_then(|claims| claims.ladders),
        )
        .withholding(withheld);
    let reduced = reduce_shards(store, (plan_id, plan), round, &shards, request, threads, residue)?;
    if claims.is_some() {
        let id = slip_model::formats::content_id(&reduced.edits.to_bytes())
            .map_err(|e| CommandError::Input(e.to_string()))?;
        return Ok((id, reduced.edits, None));
    }
    let set_id = store
        .publish_object(Object::EditSet, &reduced.edits.to_bytes())
        .map_err(|e| store_error(store, &e))?;
    let declared = match reduced.declared {
        Some(d) => {
            let id = store.publish_declared(&d.to_bytes()).map_err(|e| store_error(store, &e))?;
            Some((id, d))
        }
        None => None,
    };
    Ok((set_id, reduced.edits, declared))
}

/// The edit set of each rename of a batch (`spec/landed/edits/WP-1005.md`
/// §3), from its own edits in every shard, as [`reduce_round`] makes a single
/// rename's. None is published.
pub(crate) fn line_sets(
    store: &Store,
    plan_id: Digest,
    plan: &Plan,
    round: u64,
    selected: &[usize],
    request: (Digest, &Transform),
    threads: usize,
) -> Result<Vec<EditSet>, CommandError> {
    let of_line = |(line, r): (usize, &Transform)| {
        let shards = StoreShards::new(store, plan_id, plan, round, selected).of_line(line);
        let request = (request.0, r);
        reduce_shards(store, (plan_id, plan), round, &shards, request, threads, None)
            .map(|reduced| reduced.edits)
    };
    request.1.lines().iter().enumerate().map(of_line).collect()
}

/// Joins the sets of the renames of a batch and publishes the one set, with
/// its declared changes.
pub(crate) fn publish_batch(
    store: &Store,
    sets: &[EditSet],
    request: &Transform,
) -> Result<Reduced, CommandError> {
    let set = slip_reduce::batch::merge(sets).map_err(CommandError::Input)?;
    super::unjudged::publish(store, set, request)
}

/// Reduces `shards` for `request`; publishes nothing.
fn reduce_shards(
    store: &Store,
    (plan_id, plan): (Digest, &Plan),
    round: u64,
    shards: &StoreShards<'_>,
    request: (Digest, &Transform),
    threads: usize,
    residue: Option<&ResidueOptions<'_>>,
) -> Result<slip_reduce::Reduced, CommandError> {
    let scratch = store.scratch_dir().map_err(|e| store_error(store, &e))?;
    let options = Options { fan_in: FAN_IN, threads: threads.max(1), scratch };
    // Guard G1 (`spec/edits.md` §4.2; WP-174 I0), decided from the plan:
    // every set reduced from shards (`reduce`, `rename`) is made here.
    let g1 = super::guard::header_units(plan);
    let reduced = slip_reduce::reduce_guarded_with_residue(
        request.1,
        request.0,
        plan_id,
        round,
        shards,
        &options,
        g1.as_ref(),
        residue,
    )
    .map_err(|e| match e {
        ReduceError::Input { observer, message } => {
            let main = plan
                .observers
                .iter()
                .find(|o| o.id == observer)
                .map_or_else(String::new, |o| super::store::lossy(&o.main.path));
            let path = store.shard_path(&plan_id, slip_model::Phase::Map, round, &observer);
            CommandError::Input(format!(
                "{}: the map shard of observer {observer} ({main}): {message}",
                path.display()
            ))
        }
        e @ (ReduceError::Io(_)
        | ReduceError::Options(_)
        | ReduceError::DependentWithInsertions
        | ReduceError::Undeclared { .. }) => CommandError::Input(e.to_string()),
    })?;
    // An overlay names a file once (`spec/edits.md` §7.1; WP-151 item 3):
    // two files of the set that are one file (two hard links) are refused
    // before anything of the set is published.
    slip_apply::one_name_per_file(&reduced.edits, &DiskFiles).map_err(|e| {
        let path = |p: &[u8]| String::from_utf8_lossy(p).into_owned();
        let why = match e {
            slip_apply::ApplyError::Io(p, why) => format!("{}: {why}", path(&p)),
            slip_apply::ApplyError::Invalid(why) => why,
            // Not returned by `one_name_per_file`; worded as `check` words them.
            slip_apply::ApplyError::StaleFile(p) => {
                format!("{}: stale file: not the file the edit set names", path(&p))
            }
            slip_apply::ApplyError::TooLarge(p) => {
                format!("{}: the post-image is too large", path(&p))
            }
            slip_apply::ApplyError::NotAccepted => "the edit set is refused".to_owned(),
        };
        CommandError::Input(format!("plan {plan_id} round {round}: the edit set: {why}"))
    })?;
    Ok(reduced)
}

/// `slip reduce` (§10.2): status 0 for an accepted set, 1 for a refused
/// one (§10.5).
pub(crate) fn main(
    a: &ReduceArgs,
    out: &mut dyn Write,
    _err: &mut dyn Write,
) -> commands::Result<u8> {
    let dir = a.store.clone().unwrap_or_else(|| PathBuf::from(DEFAULT_STORE));
    // Exclusive: a store with a journal is refused (`StoreError::UnfinishedWrite`).
    let store = open_store(&dir, Access::Exclusive)?;
    // From here an interruption removes this process's `tmp/` entries (the
    // runs of reduce are in its scratch directory) and the lock (§7).
    signals::install(Box::new(exec_store::cleanup_on_signal(&store)));
    let PlanSource::Plan(x) = &a.plan else {
        return Err(Failure::Usage("`reduce` needs `--plan`".to_owned()));
    };
    let (plan, plan_id) = load_plan(&store, x)?;
    let selected = selected_of_round(&store, plan_id, &plan, a.round).map_err(failure)?;

    // The CPU tokens that can be had without waiting, at least one thread
    // (as `plan` hashes, §8.1).
    let tokens = token_pool(a.jobs);
    let mut held = Vec::new();
    while held.len() < tokens.jobs() {
        match tokens.try_acquire() {
            Some(t) => held.push(t),
            None => break,
        }
    }
    let threads = held.len().max(1);
    // WP-157: an edit set is of a finished map phase (`spec/edits.md`
    // §10.2). A selected observer with no map shard of the round, or an
    // unusable one, refuses the round before anything is read for the
    // request or folded: `slip_reduce` would take it for an unparsed
    // observer. `rename` reaches `reduce_round` only after a map phase
    // that finished (`pool::run_with` returns a summary only when every
    // observer has its shard), so the check is here, not there.
    let finished = map_phase_finished(&store, plan_id, &plan, a.round, &selected, threads);
    let reduced = finished.and_then(|()| {
        let shards = StoreShards::new(&store, plan_id, &plan, a.round, &selected);
        let (request_id, request) = request_of_round(&store, plan_id, a.round, &shards)?;
        let reduced = reduce_round(
            &store,
            plan_id,
            &plan,
            a.round,
            &selected,
            (request_id, &request),
            threads,
        )?;
        Ok((reduced, request))
    });
    drop(held);
    let ((set_id, set, declared), request) = reduced.map_err(failure)?;

    edit_set_summary(
        set_id,
        &set,
        declared.as_ref().map(|(id, d)| (*id, d)),
        request.indivisible,
        out,
    );
    let record = store.object_path(Object::EditSet, &set_id);
    edit_set_details(&set, &plan, None, &DiskFiles, &record, out);
    Ok(if set.state == SetState::Accepted { status::OK } else { status::FINDINGS })
}
