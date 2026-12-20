//! WP-491. An index belongs to one migration, never to the store. In
//! particular the base image is the *whole* tree of this invocation
//! (spec/edits.md §2.1). Kiln can read skipped includes lazily outside
//! the SHRD inputs and lookup log. No index may cross that boundary.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use slip_exec::jobserver;
use slip_exec::pool::{self, JobExtra, PoolError, WorkerCommand};
use slip_exec::process::ProcSampler;
use slip_exec::store::Store;
use slip_exec::worker::{ImageIdentity, Job, PostImage};
use slip_kiln::EffectiveRecording;
use slip_model::{Digest, End, Observer, Phase, Shard, Status};

use super::placement::{Pass, Requests};
use crate::{survey_key, verify_job, worker};

/// These are the worker's actual launch and protocol inputs. The output
/// address (round and scratch directory) is attached only in dispatch.
/// Equality includes any new command argument, protocol field or request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Inputs {
    pub plan: Digest,
    pub worker: WorkerCommand,
    pub extra: JobExtra,
    pub pass: Work,
    pub tool: Option<ImageIdentity>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Work {
    /// Map has no overlay channel. Both policies are decoded by exactly
    /// the same reader in the worker and here.
    Base(Requests, EffectiveRecording),
    /// The whole OVLY and DECL ids are in JobExtra.post. No projection
    /// onto opened files, even when only one reader needs an edit.
    Verify { post: EffectiveRecording, pre: EffectiveRecording, diagnostics: bool },
}

impl Inputs {
    /// The round is only a publication address. Everything else delivered
    /// in the protocol frame, including future fields, participates in Eq.
    fn job(&self, store: &Store, observer: &Observer) -> Job {
        self.extra.job(store, self.plan, self.pass.phase(), 0, observer)
    }
}

impl Work {
    pub(crate) fn base(requests: Requests, survey: bool) -> Self {
        let placement = requests.placement.as_ref().map(Pass::options);
        let checks = requests.placement.as_ref().and_then(Pass::policy);
        let fact = requests.facts.as_ref().map(Pass::options);
        let facts = fact.as_ref().map(|options| slip_kiln::PlacementPolicy {
            options,
            checks: requests.facts.as_ref().and_then(Pass::policy),
        });
        let opts = match (&requests.placement, placement.as_ref()) {
            (Some(Pass::Check(..)), _) => worker::placement_check_parse_options(),
            (Some(pass), Some(p)) if pass.discovering() && survey => {
                worker::survey_discover_parse_options(p, checks.as_ref())
            }
            (Some(pass), Some(p)) if pass.discovering() => {
                worker::round_discover_parse_options(p, checks.as_ref())
            }
            _ => worker::round_plan_parse_options(true, placement.as_ref(), checks.as_ref(), facts),
        };
        let recording = opts.effective_recording();
        Self::Base(requests, recording)
    }

    fn phase(&self) -> Phase {
        match self {
            Self::Base(..) => Phase::Map,
            Self::Verify { .. } => Phase::Verify,
        }
    }
}

/// The result index is an in-memory capability. A file in a store, even
/// a well-formed shard for the same round, cannot create an entry.
#[derive(Default)]
pub(crate) struct Index {
    batches: Vec<(Inputs, HashMap<Digest, Produced>)>,
}

struct Produced {
    job: Job,
    round: u64,
    shard: Digest,
    // Immutable bytes outside the shard needed by the placement report,
    // contest tally, judge offers and optional refusal-chain census.
    sidecars: Vec<(&'static str, Digest)>,
}

impl Produced {
    fn capture(
        store: &Store,
        job: Job,
        round: u64,
        shard: Digest,
        sites: Option<&Path>,
    ) -> Option<Self> {
        let mut sidecars = Vec::new();
        if let Some(dir) = sites {
            for kind in ["placement", "hazards", "sites", "judge", "chains"] {
                match fs::read(dir.join(format!("{}.{kind}", job.observer.id))) {
                    Ok(bytes) => sidecars.push((kind, store.publish_blob(&bytes).ok()?)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(_) => return None,
                }
            }
            if sidecars.is_empty() {
                return None;
            }
        }
        Some(Self { job, round, shard, sidecars })
    }

    fn restore(
        &self,
        store: &Store,
        inputs: &Inputs,
        observer: &Observer,
        round: u64,
        sites: Option<&Path>,
    ) -> Option<Digest> {
        if self.job != inputs.job(store, observer) {
            return None;
        }
        let phase = inputs.pass.phase();
        let read = |phase, round| {
            let bytes = store.read_shard(&inputs.plan, phase, round, &observer.id).ok()??;
            let (shard, id) = Shard::from_bytes_with_id(&bytes).ok()?;
            (shard.observer == observer.id
                && shard.phase == phase
                && shard.round == round
                && shard.outcome.status == Status::Ok)
                .then_some((shard, id))
        };
        let (mut shard, id) = read(phase, self.round)?;
        if id != self.shard {
            return None;
        }
        match &inputs.pass {
            Work::Base(..) => {
                if !verify_job::base_inputs_current(shard.inputs.as_deref()?)
                    || shard.made_by.is_some_and(|m| Some(m.tool) != inputs.tool.map(|t| t.digest))
                {
                    return None;
                }
            }
            Work::Verify { .. } => {
                let post = inputs.extra.post.as_ref()?;
                let PostImage::Overlay(overlay) = post.image else { return None };
                let binding = shard.binding.as_ref()?;
                let (pre, pre_id) = read(Phase::Map, post.pre)?;
                if shard.verdict.as_ref()?.pre != pre_id
                    || binding.pre != post.pre
                    || binding.declared != post.declared
                    || binding.overlay != Some(overlay)
                    || !verify_job::base_inputs_current(pre.inputs.as_deref()?)
                {
                    return None;
                }
            }
        }
        let files = self
            .sidecars
            .iter()
            .map(|(kind, id)| {
                Some((sites?.join(format!("{}.{kind}", observer.id)), store.read_blob(id).ok()??))
            })
            .collect::<Option<Vec<(PathBuf, Vec<u8>)>>>()?;
        for (path, bytes) in files {
            fs::write(path, bytes).ok()?;
        }
        shard.round = round;
        store.publish_shard(&inputs.plan, phase, round, &observer.id, &shard.to_bytes()).ok()
    }
}

impl Index {
    /// Only the binary pinned by this coordinator may supply or consume
    /// results. A relink or an unsupported host simply runs the jobs.
    fn enabled(inputs: &Inputs) -> bool {
        std::env::var_os("SLIP_MIGRATE_REUSE").as_deref() != Some(std::ffi::OsStr::new("0"))
            && inputs.tool.is_some_and(|tool| {
                fs::File::open(&inputs.worker.program).ok().is_some_and(|file| {
                    survey_key::verify_image_hint_for_file(&file, tool) == Some(tool.digest)
                })
            })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run(
        &mut self,
        store: &Store,
        selected: &[Observer],
        round: u64,
        inputs: Inputs,
        output: Option<&Path>,
        options: &pool::Options,
        tokens: &jobserver::Pool,
    ) -> Result<pool::Summary, PoolError> {
        let phase = inputs.pass.phase();
        let sites = output.filter(|_| phase == Phase::Map);
        let mut worker = inputs.worker.clone();
        if let Some(dir) = output {
            worker.args.push(
                match phase {
                    Phase::Map => "--migrate-sites-dir",
                    Phase::Verify => "--verify-diagnostics-dir",
                }
                .into(),
            );
            worker.args.push(dir.into());
        }
        let enabled = Self::enabled(&inputs);
        let mut reused = HashMap::new();
        if enabled && let Some((_, batch)) = self.batches.iter().find(|(key, _)| *key == inputs) {
            for observer in selected {
                if let Some(old) = batch.get(&observer.id)
                    && let Some(id) = old.restore(store, &inputs, observer, round, sites)
                {
                    reused.insert(observer.id, id);
                }
            }
        }
        let summary = pool::run_with_completed(
            store,
            &inputs.plan,
            selected,
            phase,
            round,
            &inputs.extra,
            &worker,
            options,
            tokens,
            &ProcSampler,
            &reused,
        )?;
        if enabled && Self::enabled(&inputs) && reused.len() < selected.len() {
            let batch = match self.batches.iter().position(|(key, _)| *key == inputs) {
                Some(i) => &mut self.batches[i].1,
                None => {
                    self.batches.push((inputs.clone(), HashMap::new()));
                    &mut self.batches.last_mut().expect("just inserted").1
                }
            };
            let mut jobs = HashMap::new();
            for job in &summary.run.jobs {
                jobs.entry(job.observer).and_modify(|entry| *entry = None).or_insert(Some(job));
            }
            for (observer, outcome) in selected.iter().zip(&summary.outcomes) {
                if outcome.status == Status::Ok
                    && !reused.contains_key(&observer.id)
                    && let Some(Some(job)) = jobs.get(&observer.id)
                    && job.end == End::Completed
                    && job.attempt == 1
                    && let Some(id) = job.shard
                    && let Some(result) =
                        Produced::capture(store, inputs.job(store, observer), round, id, sites)
                {
                    batch.insert(observer.id, result);
                }
            }
        }
        Ok(summary)
    }
}
