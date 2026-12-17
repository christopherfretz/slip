//! WP-453. Run the same eager linkage check before exposing a migration
//! overlay and before accepting an independently supplied migration.
use crate::verify_cmd::{last_shards, this_runs_shard};
use crate::verify_job::Params;
use slip_digest::{abi, map::with_input};
use slip_exec::jobserver::Pool;
use slip_exec::pool::{self, JobExtra, Options, PoolError, WorkerCommand};
use slip_exec::process::ProcSampler;
use slip_exec::store::{Access, Store};
use slip_exec::worker::{Job, Post};
use slip_model::Counter;
use slip_model::hash::content_digest;
use slip_model::wire::{Decoder, Encoder};

mod wire;
use slip_kiln::ParseOptions;

use slip_model::declared::Declared;
use slip_model::{Digest, FileRef, Observer, Phase, Shard, Status};
use slip_verify::abi::{Findings, Ledger};
use std::collections::BTreeSet;

use crate::commands::{self, Failure};
use crate::image::{Image, Side};
use crate::verify_cmd::{MapRead, read_map_shard};
use crate::worker::post::{Loaded, reads};

pub(crate) enum Mode<'a> {
    Plan(&'a BTreeSet<Digest>, &'a BTreeSet<Digest>),
    Verify(u64, &'a [Observer]),
}

impl Mode<'_> {
    fn request(&self) -> Vec<u8> {
        let mut e = Encoder::new();
        match self {
            Self::Plan(movers, frozen) => {
                e.bool(true).count(movers.len());
                for id in *movers {
                    e.digest(id);
                }
                e.count(frozen.len());
                for id in *frozen {
                    e.digest(id);
                }
            }
            Self::Verify(_, selected) => {
                e.bool(false).count(selected.len());
                for obs in *selected {
                    e.digest(&obs.id);
                }
            }
        }
        e.into_bytes()
    }
}

/// A complete replay uses precisely the original map inputs. Verify
/// additionally binds the post parse to the verified shard.
pub(crate) struct Check<'a> {
    pub store: &'a Store,
    pub plan: Digest,
    pub round: u64,
    pub mode: Mode<'a>,
    pub complete: bool,
    pub declared: &'a Declared,
    pub image: &'a Image,
}

impl Check<'_> {
    /// The private pool keeps ABI replay out of the coordinator and avoids
    /// replacing real Verify shards. Only this run's successful workers can
    /// contribute evidence. The parent store owns and cleans the scratch tree.
    pub fn run(
        &self,
        observers: &[Observer],
        mut worker: WorkerCommand,
        options: &Options,
        tokens: &Pool,
    ) -> commands::Result<Findings> {
        if !abi::migration(self.declared) {
            return Ok(Findings::default());
        }
        let original = self.store;
        // Skip ABI replay only when an overlay proves an observer's entire pre
        // input set is byte-identical post (no edited file in its binding).
        // Tree images have no overlay proof and always replay every observer.
        let to_replay: Vec<Observer> = match self.image.overlay_of() {
            Some((_, overlay)) => {
                let edited: BTreeSet<&[u8]> = overlay
                    .files
                    .iter()
                    .filter(|f| f.pre != f.post)
                    .map(|f| f.path.as_slice())
                    .collect();
                observers
                    .iter()
                    .filter(|o| {
                        let unchanged = matches!(
                            read_plan_map(original, &self.plan, self.round, &o.id),
                            Ok(Some(MapRead::Shard(shard, _)))
                                if shard.outcome.status == Status::Ok
                                    && shard.inputs.as_ref().is_some_and(|pre| {
                                        !pre.is_empty()
                                            && pre.iter().all(|f| !edited.contains(f.path.as_slice()))
                                    })
                        );
                        !unchanged
                    })
                    .cloned()
                    .collect()
            }
            None => observers.to_vec(),
        };
        if to_replay.is_empty() {
            return Ok(Findings::default());
        }
        let error = |e| commands::store_failure(original.root(), &e);
        let scratch = original.scratch_dir().map_err(error)?.join("abi");
        let store = Store::open(&scratch, Access::Exclusive).map_err(error)?;
        worker.args.extend(["--abi-source".into(), original.root().into()]);
        let request = store.publish_blob(&self.mode.request()).map_err(error)?;
        worker.args.extend(["--abi-request".into(), request.to_string().into()]);
        let empty = BTreeSet::new();
        let (round, fallback) = match self.mode {
            Mode::Plan(ids, _) => (self.round, ids),
            Mode::Verify(round, _) => (round, &empty),
        };
        let declared = original.publish_declared(&self.declared.to_bytes()).map_err(error)?;
        let post = Post { pre: self.round, declared, image: self.image.to_post() };
        let extra = JobExtra { post: Some(post), ..JobExtra::default() };
        let summary = pool::run_with(
            &store,
            &self.plan,
            &to_replay,
            Phase::Verify,
            round,
            &extra,
            &worker,
            options,
            tokens,
            &ProcSampler,
        )
        .map_err(|e| match e {
            PoolError::Cancelled => Failure::Interrupted,
            PoolError::Store(e) => commands::store_failure(store.root(), &e),
            PoolError::Io(e) => Failure::Input(format!("ABI replay {e}")),
            PoolError::Refused(e) => Failure::Input(format!("ABI replay {e}")),
        })?;
        let last = last_shards(&summary.run);
        let mut ledger = Ledger::default();
        for o in &to_replay {
            let shard = this_runs_shard(&store, &self.plan, round, o, &last)?;
            let bound = shard.as_ref().filter(|s| {
                s.observer == o.id
                    && s.phase == Phase::Verify
                    && s.round == round
                    && s.binding.as_ref().is_some_and(|b| {
                        b.declared == declared
                            && b.pre == self.round
                            && b.overlay == self.image.overlay_id()
                    })
            });
            let bytes = |prefix: &str| {
                let receipt = bound?.counters.iter().find_map(|c| c.name.strip_prefix(prefix))?;
                checked_blob(&store, Digest::from_hex(receipt)?).ok()
            };
            if let Some((reason, pins)) = bytes("abi.refusal.").and_then(|b| wire::read_refusal(&b))
            {
                ledger.refuse_observer(o.id, reason, &pins);
            } else if bound.is_some_and(|s| s.outcome.status == Status::Ok)
                && let Some((pre, post)) = bytes("abi.evidence.").and_then(|b| wire::read(&b))
            {
                ledger.observe(pre, post);
            } else {
                let message =
                    shard.as_ref().map_or("missing ABI shard", |s| s.outcome.message.as_str());
                ledger.refuse_observer(o.id, format!("ABI replay failed {message}"), fallback);
            }
        }
        Ok(ledger.finish_with_coverage(self.complete))
    }
}

fn read_plan_map(
    store: &Store,
    plan: &Digest,
    round: u64,
    observer: &Digest,
) -> commands::Result<Option<MapRead>> {
    let primary = read_map_shard(store, plan, round, observer)?;
    // The pre image never changes across rounds, so neither does a unit's pre
    // input set. A map that failed this round (its unit freezes next round)
    // records no inputs; the round-0 map still names them. Unusable bytes
    // never fall back.
    let failed = matches!(&primary, Some(MapRead::Shard(shard, _))
        if shard.outcome.status != Status::Ok || shard.inputs.is_none());
    if (primary.is_some() && !failed) || round == 0 {
        return Ok(primary);
    }
    read_map_shard(store, plan, 0, observer)
}

fn inputs(store: &Store, job: &Job, pre_round: u64, verify: bool) -> Result<Binding, String> {
    let observer = job.observer.id;
    let Some(MapRead::Shard(shard, _)) = read_plan_map(store, &job.plan, pre_round, &observer)
        .map_err(|e| format!("ABI inputs {e:?}"))?
    else {
        return Err("missing map for ABI replay".into());
    };
    let pre = shard.inputs.ok_or("missing map inputs for ABI replay")?;
    let post = if verify {
        let bytes = store
            .read_shard(&job.plan, Phase::Verify, job.round, &observer)
            .map_err(|e| e.to_string())?;
        let inputs = bytes
            .and_then(|b| Shard::from_bytes(&b).ok())
            .filter(|s| s.observer == observer && s.phase == Phase::Verify && s.round == job.round)
            .and_then(|s| s.inputs)
            .ok_or("missing verified inputs for ABI replay")?;
        Some(inputs)
    } else {
        None
    };
    Ok(Binding { pre, post })
}

struct Binding {
    pre: Vec<FileRef>,
    post: Option<Vec<FileRef>>,
}

fn checked_blob(store: &Store, id: Digest) -> Result<Vec<u8>, String> {
    store
        .read_blob(&id)
        .map_err(|e| e.to_string())?
        .filter(|b| content_digest(b) == id)
        .ok_or_else(|| format!("missing or corrupt linkage blob {id}"))
}

pub(crate) fn worker(
    original: &Store,
    scratch: &Store,
    job: &Job,
    params: &Params,
    request: Digest,
) -> Result<Shard, String> {
    let (planning, ids, frozen_ids) = read_request(scratch, request)?;
    let observer = &job.observer;
    let declared = &params.declared;
    let image = &params.image;
    let subjects = planning.then_some(&ids);
    let already_frozen = planning && frozen_ids.contains(&observer.id);
    let verified = !planning && ids.contains(&observer.id);
    let binding = inputs(original, job, params.pre, verified)?;
    let loaded = load_overlay(original, image)?;
    let loaded = loaded.as_ref();
    let mut options = ParseOptions::default();
    options.pp_record = true;
    options.written = true;
    options.linkage = true;
    let mut post_options = options;
    if let Some(loaded) = loaded {
        post_options.overlay = loaded.entries();
    }
    let (shard, post) = image.parse_unit(
        observer,
        Side::Post,
        Phase::Verify,
        job.round,
        post_options,
        None,
        |unit, subject| -> Result<_, abi::AbiError> {
            if unit.errors() != 0 {
                return Err(abi::AbiError::observer("post-image ABI parse failed"));
            }
            if loaded.is_some_and(|l| l.not_overlaid(unit.inputs(), &reads(unit)).is_some()) {
                return Err(abi::AbiError::observer("post-image ABI parse missed an overlay file"));
            }
            with_input(unit, subject, |input| abi::post(unit, input, declared))
                .map_err(abi::AbiError::uncertified)?
        },
    )?;
    let post = if shard.outcome.status != Status::Ok {
        Err(abi::AbiError::observer("post-image ABI parse failed"))
    } else if !planning && !verified && !same_inputs(image, &binding.pre, shard.inputs.as_deref()) {
        // Semantic comparison was not requested for this observer. Its
        // actual overlay parse must establish that it remained untouched.
        Err(abi::AbiError::observer("unverified observer reads a changed input"))
    } else if binding.post.is_some() && shard.inputs != binding.post {
        Err(abi::AbiError::observer("post-image ABI inputs changed"))
    } else {
        post.ok_or_else(|| abi::AbiError::observer("missing post-image linkage evidence"))
            .and_then(|r| r)
    };
    let mut receipt = shard;
    let (shard, evidence) = image.parse_unit(
        observer,
        Side::Pre,
        Phase::Map,
        params.pre,
        options,
        None,
        |unit, subject| {
            if unit.errors() != 0 {
                return Err("pre-image ABI parse failed".to_owned());
            }
            with_input(unit, subject, |input| {
                // Stage 1: scope to the failing entity (`Some(non-empty)`), or
                // freeze only the broken observer (`Some(empty)`) when not yet
                // frozen. Stage 2: if an already-frozen observer still fails to
                // parse (a shared header edit broke it), pin its remaining local
                // movers instead of halting with `pin_none`.
                let refusal = |err: &abi::AbiError| {
                    let pins = match &err.pins {
                        Some(scoped) if !scoped.is_empty() || !already_frozen => scoped.clone(),
                        _ => subjects.map(|ids| abi::local_movers(input, ids)).unwrap_or_default(),
                    };
                    ("refusal", wire::refusal(&err.reason, &pins))
                };
                let (after, target) = match &post {
                    Ok(after) => after,
                    Err(err) => return refusal(err),
                };
                match abi::pre(
                    unit,
                    input,
                    declared,
                    subjects.unwrap_or(&after.movers),
                    target.as_deref(),
                ) {
                    Ok(pre) => ("evidence", wire::write(&pre, after)),
                    Err(err) => refusal(&err),
                }
            })
        },
    )?;
    if shard.outcome.status != Status::Ok {
        return Err("pre-image ABI parse failed".into());
    }
    if shard.inputs.as_deref() != Some(&binding.pre) {
        return Err("pre-image ABI inputs changed".into());
    }
    let (kind, bytes) = evidence.ok_or("missing pre-image linkage evidence")??;
    let id = scratch.publish_blob(&bytes).map_err(|e| e.to_string())?;
    receipt.binding = Some(slip_model::agreement::Binding {
        overlay: image.overlay_id(),
        declared: params.declared_id,
        pre: params.pre,
    });
    receipt.counters.push(Counter { name: format!("abi.{kind}.{id}"), value: bytes.len() as u64 });
    receipt.counters.sort();
    Ok(receipt)
}

fn read_request(
    scratch: &Store,
    id: Digest,
) -> Result<(bool, BTreeSet<Digest>, BTreeSet<Digest>), String> {
    let bytes = checked_blob(scratch, id)?;
    let mut d = Decoder::new(&bytes);
    let planning = d.bool().map_err(|e| e.to_string())?;
    let ids = (0..d.count().map_err(|e| e.to_string())?)
        .map(|_| d.digest())
        .collect::<Result<BTreeSet<_>, _>>()
        .map_err(|e| e.to_string())?;
    let frozen = if planning {
        (0..d.count().map_err(|e| e.to_string())?)
            .map(|_| d.digest())
            .collect::<Result<BTreeSet<_>, _>>()
            .map_err(|e| e.to_string())?
    } else {
        BTreeSet::new()
    };
    d.finish().map_err(|e| e.to_string())?;
    Ok((planning, ids, frozen))
}

fn load_overlay<'a>(store: &Store, image: &'a Image) -> Result<Option<Loaded<'a>>, String> {
    image
        .overlay_of()
        .map(|(id, overlay)| {
            let mut loaded = Loaded::new(overlay, id);
            loaded.index()?;
            loaded.load_all(store)?;
            Ok(loaded)
        })
        .transpose()
}

/// Verify shards carry actual post paths. Compare omitted readers in
/// subject space while rejecting accidental reads of the old tree.
fn same_inputs(image: &Image, original: &[FileRef], post: Option<&[FileRef]>) -> bool {
    let Some(post) = post else { return false };
    if image.maps().is_empty() {
        return original == post;
    }
    let mut resolver = image.resolver();
    let mut projected = post.to_vec();
    for file in &mut projected {
        if resolver.under_subject(&file.path) {
            return false;
        }
        file.path = image.to_subject(&file.path);
    }
    projected.sort();
    projected == original
}
