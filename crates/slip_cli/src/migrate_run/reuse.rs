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
    sidecars: Vec<(String, Digest)>,
}

/// Each map batch has a fresh output directory. Preserve *every* worker
/// file named {observer}.{kind}, including kinds introduced by later
/// plan workers. Enumerate once per batch, excluding placement-request,
/// placement-facts and unpublished temporaries.
struct Sidecars<'a> {
    dir: &'a Path,
    names: HashMap<String, Vec<String>>,
}

impl<'a> Sidecars<'a> {
    fn collect(dir: &'a Path) -> Option<Self> {
        let mut names = HashMap::<String, Vec<String>>::new();
        for entry in fs::read_dir(dir).ok()? {
            let name = entry.ok()?.file_name().into_string().ok()?;
            if let Some((observer, _)) = name.split_once('.') {
                names.entry(observer.to_owned()).or_default().push(name);
            }
        }
        Some(Self { dir, names })
    }
}

impl Produced {
    fn capture(
        store: &Store,
        job: Job,
        round: u64,
        shard: Digest,
        output: Option<&Sidecars<'_>>,
    ) -> Option<Self> {
        let mut sidecars = Vec::new();
        if let Some(files) = output {
            for name in files.names.get(&job.observer.id.to_string())? {
                let bytes = fs::read(files.dir.join(name)).ok()?;
                sidecars.push((name.clone(), store.publish_blob(&bytes).ok()?));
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
            .map(|(name, id)| Some((sites?.join(name), store.read_blob(id).ok()??)))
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

    fn lookup(
        &self,
        store: &Store,
        inputs: &Inputs,
        observer: &Observer,
        round: u64,
        sites: Option<&Path>,
    ) -> Option<Digest> {
        let (_, batch) = self.batches.iter().find(|(key, _)| key == inputs)?;
        batch.get(&observer.id)?.restore(store, inputs, observer, round, sites)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run(
        &mut self,
        store: &Store,
        selected: &[Observer],
        round: u64,
        inputs: &Inputs,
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
        let enabled = Self::enabled(inputs);
        let mut reused = HashMap::new();
        if enabled {
            for observer in selected {
                if let Some(id) = self.lookup(store, inputs, observer, round, sites) {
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
        if enabled && Self::enabled(inputs) && reused.len() < selected.len() {
            let output = match sites {
                Some(dir) => {
                    let Some(files) = Sidecars::collect(dir) else { return Ok(summary) };
                    Some(files)
                }
                None => None,
            };
            let batch = if let Some(i) = self.batches.iter().position(|(key, _)| key == inputs) {
                &mut self.batches[i].1
            } else {
                self.batches.push((inputs.clone(), HashMap::new()));
                &mut self.batches.last_mut().expect("just inserted").1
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
                    && let Some(result) = Produced::capture(
                        store,
                        inputs.job(store, observer),
                        round,
                        id,
                        output.as_ref(),
                    )
                {
                    batch.insert(observer.id, result);
                }
            }
        }
        Ok(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_exec::store::{Access, Object};
    use slip_exec::worker::{Post, Task};
    use slip_kiln::observer_frontend_runs;
    use slip_model::declared::Declared;
    use slip_model::hash::content_digest;
    use slip_model::migrate::{BasisRoot, MigrateRule, PinsPart, Policy};
    use slip_model::overlay::{Content, Overlay, OverlayFile};
    use slip_model::{Command, FileRef, Language, Origin};
    use std::collections::BTreeSet;

    const HEADER: &[u8] = b"inline int f() { return 1; }\n";

    struct Fixture {
        store: Store,
        observer: Observer,
        map: Inputs,
        root: crate::case_scratch::Scratch,
    }

    impl Fixture {
        fn new() -> Self {
            let root = crate::case_scratch::Scratch::in_test_root_or_temp("wp491-jobs")
                .unwrap()
                .canonicalized()
                .unwrap();
            let store = Store::open(&root.join("store"), Access::Shared).unwrap();
            let main = b"#define HEADER \"only.h\"\n#include HEADER\n#ifdef OTHER\nint other();\n#endif\nint g() { return f(); }\n";
            fs::write(root.join("only.h"), HEADER).unwrap();
            fs::write(root.join("unit.cpp"), main).unwrap();
            let path = root.join("unit.cpp").as_os_str().as_encoded_bytes().to_vec();
            let command = Command {
                directory: root.as_os_str().as_encoded_bytes().to_vec(),
                argv: vec![b"clang++".to_vec(), b"-std=c++20".to_vec(), path.clone()],
                env: Vec::new(),
            };
            let observer = Observer {
                id: command.observer_id(),
                command,
                main: FileRef { path, size: main.len() as u64, content: content_digest(main) },
                language: Language::Cxx,
                cost_hint: 1,
                origins: vec![Origin { configuration: 0, entry: 0 }],
            };
            let map = Inputs {
                plan: Digest([1; 32]),
                worker: WorkerCommand {
                    program: std::env::current_exe().unwrap(),
                    args: vec!["__worker".into()],
                    env_remove: Vec::new(),
                },
                extra: JobExtra::default(),
                pass: Work::base(Requests::default(), false),
                tool: Some(ImageIdentity { dev: 1, ino: 2, digest: Digest([7; 32]) }),
            };
            Self { store, observer, map, root }
        }

        fn verify(&self, replacement: &[u8]) -> Inputs {
            let path = self.root.join("only.h").as_os_str().as_encoded_bytes().to_vec();
            let overlay = Overlay {
                edits: Digest([3; 32]),
                files: vec![OverlayFile {
                    path,
                    pre: Content { size: HEADER.len() as u64, content: content_digest(HEADER) },
                    post: Content {
                        size: replacement.len() as u64,
                        content: self.store.publish_blob(replacement).unwrap(),
                    },
                    spans: vec![],
                }],
                spellings: vec![],
                heads: vec![],
                spelling_roles: vec![],
                residue: vec![],
            };
            let id = self.store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap();
            let declared = Declared::none();
            let loaded = worker::post::Loaded::new(&overlay, id);
            let pass = Work::Verify {
                post: verify_job::overlay_walk_parse_options(&declared, &loaded, &[])
                    .effective_recording(),
                pre: verify_job::pre_image_parse_options(&declared, &[]).effective_recording(),
                diagnostics: false,
            };
            let post = Post {
                pre: 1,
                image: PostImage::Overlay(id),
                declared: self.store.publish_declared(&declared.to_bytes()).unwrap(),
            };
            Inputs {
                extra: JobExtra { post: Some(post), ..JobExtra::default() },
                pass,
                ..self.map.clone()
            }
        }

        // Exercise the production lookup and worker entry point. Only the
        // process boundary is elided, so the invocation counter is visible.
        fn query(
            &self,
            index: &Index,
            inputs: &Inputs,
            observer: &Observer,
            round: u64,
            hit: bool,
        ) -> Shard {
            let before = observer_frontend_runs();
            let reused = index.lookup(&self.store, inputs, observer, round, None);
            assert_eq!(reused.is_some(), hit, "{inputs:?}");
            let mut job = inputs.job(&self.store, observer);
            job.round = round;
            let result = if reused.is_some() {
                let bytes = self
                    .store
                    .read_shard(&job.plan, job.phase, round, &observer.id)
                    .unwrap()
                    .unwrap();
                Shard::from_bytes(&bytes).unwrap()
            } else {
                let shard = worker::PhaseTask::new(64, 16).run(&job).unwrap();
                self.store
                    .publish_shard(&job.plan, job.phase, round, &observer.id, &shard.to_bytes())
                    .unwrap();
                shard
            };
            assert_eq!(observer_frontend_runs() - before, u64::from(!hit));
            result
        }

        fn seed(&self, inputs: &Inputs, round: u64) -> (Index, Shard) {
            let shard = self.query(&Index::default(), inputs, &self.observer, round, false);
            assert_eq!(shard.outcome.status, Status::Ok);
            let id = slip_model::formats::content_id(&shard.to_bytes()).unwrap();
            let produced = Produced::capture(
                &self.store,
                inputs.job(&self.store, &self.observer),
                round,
                id,
                None,
            )
            .unwrap();
            (
                Index {
                    batches: vec![(inputs.clone(), HashMap::from([(self.observer.id, produced)]))],
                },
                shard,
            )
        }
    }

    #[test]
    fn wp491_macro_include_flag_and_wrong_twin() {
        let f = Fixture::new();
        let (index, original) = f.seed(&f.map, 1);
        let mut expected = original.clone();
        expected.round = 2;
        assert_eq!(f.query(&index, &f.map, &f.observer, 2, true), expected);
        let mut changed = f.observer.clone();
        changed.command.argv.push(b"-DOTHER".to_vec());
        let flags = f.query(&index, &f.map, &changed, 3, false);
        assert_ne!(flags.digests, original.digests);
        fs::write(f.root.join("only.h"), b"inline int f() { return 2; }\n").unwrap();
        let header = f.query(&index, &f.map, &f.observer, 4, false);
        assert_ne!(header.digests, original.digests);
        fs::write(f.root.join("only.h"), HEADER).unwrap();
        // Correct plan, observer, phase, round, source keys, and even the
        // same command id. This SHRD came from another set of flags.
        let mut twin = flags;
        twin.round = 1;
        f.store
            .publish_shard(&f.map.plan, Phase::Map, 1, &f.observer.id, &twin.to_bytes())
            .unwrap();
        let fresh = f.query(&index, &f.map, &f.observer, 5, false);
        assert_eq!(fresh.digests, original.digests);
    }

    #[test]
    fn wp491_basis_pin_binary_recording_ownership_and_placement() {
        let f = Fixture::new();
        let basis = |pins| {
            let root = BasisRoot {
                rule: MigrateRule::parse("legacy", "acme").unwrap(),
                policy: Policy::empty(),
                observers: vec![f.observer.id],
                stay_set: Digest([1; 32]),
                residents: Digest([2; 32]),
                pins: content_digest(&PinsPart { pins }.to_bytes()),
                files: vec![],
                extensions: vec![],
            };
            content_digest(&root.to_bytes()).to_string()
        };
        let mut map = f.map.clone();
        map.worker.args.extend(["--migrate-basis".into(), basis(vec![]).into()]);
        let (index, _) = f.seed(&map, 1);
        f.query(&index, &map, &f.observer, 2, true);
        let miss = |inputs| f.query(&index, &inputs, &f.observer, 3, false);
        let mut other = map.clone();
        *other.worker.args.last_mut().unwrap() = basis(vec![Digest([9; 32])]).into();
        miss(other);
        let mut other = map.clone();
        other.tool.as_mut().unwrap().digest = Digest([8; 32]);
        miss(other);
        let mut other = map.clone();
        let Work::Base(_, rec) = &mut other.pass else { unreachable!() };
        rec.written_ref_keys = false;
        miss(other);
        let mut other = map.clone();
        let Work::Base(req, _) = &mut other.pass else { unreachable!() };
        req.placement = Some(Pass::Rediscover(BTreeSet::from(["X".into()])));
        miss(other);
        let mut other = map.clone();
        let Work::Base(req, _) = &mut other.pass else { unreachable!() };
        req.facts = Some(Pass::Discover);
        miss(other);
        let mut other = map.clone();
        other.worker.args.push("--migrate-judge-sites".into());
        miss(other);
        let mut other = map.clone();
        other.worker.args.push("--migrate-census".into());
        miss(other);
        let mut other = map.clone();
        let ownership = slip_model::transform::Ownership {
            owned: vec![f.observer.command.directory.clone()],
            readonly: vec![],
            rebuilt: vec![],
        };
        other.extra.files = Some(f.store.publish_blob(&ownership.to_bytes()).unwrap());
        miss(other);
    }

    #[test]
    fn wp491_replays_new_worker_sidecars_without_a_kind_list() {
        let f = Fixture::new();
        let (_, original) = f.seed(&f.map, 1);
        let id = slip_model::formats::content_id(&original.to_bytes()).unwrap();
        let input = f.root.join("input");
        let output = f.root.join("output");
        fs::create_dir(&input).unwrap();
        fs::create_dir(&output).unwrap();
        let name = format!("{}.written", f.observer.id);
        fs::write(input.join(&name), b"future sidecar").unwrap();
        fs::write(input.join("placement-request"), b"request").unwrap();
        fs::write(input.join("other.sites"), b"other").unwrap();
        let files = Sidecars::collect(&input).unwrap();
        let result =
            Produced::capture(&f.store, f.map.job(&f.store, &f.observer), 1, id, Some(&files))
                .unwrap();
        fs::remove_dir_all(&input).unwrap();
        result.restore(&f.store, &f.map, &f.observer, 2, Some(&output)).unwrap();
        assert_eq!(fs::read(output.join(name)).unwrap(), b"future sidecar");
        assert_eq!(fs::read_dir(output).unwrap().count(), 1);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn wp491_verify_replay_publishes_a_completion_without_worker_or_parse() {
        if std::env::var_os("SLIP_MIGRATE_REUSE").as_deref() == Some(std::ffi::OsStr::new("0")) {
            return;
        }
        let f = Fixture::new();
        f.seed(&f.map, 1);
        let mut inputs = f.verify(HEADER);
        inputs.tool = survey_key::coordinator_image_identity();
        let (mut index, mut expected) = f.seed(&inputs, 2);
        let before = observer_frontend_runs();
        let options = pool::Options::new(1, slip_exec::admission::Config::with_budget(u64::MAX));
        let summary = index
            .run(
                &f.store,
                std::slice::from_ref(&f.observer),
                3,
                &inputs,
                None,
                &options,
                &jobserver::Pool::none(),
            )
            .unwrap();
        assert_eq!(observer_frontend_runs(), before);
        let [job] = &summary.run.jobs[..] else { panic!("one verify result") };
        assert_eq!(job.end, End::Completed);
        assert_eq!((job.estimate, job.cpu_ns, job.wall_ns, job.peak_rss), (0, 0, 0, 0));
        assert_eq!(job.verify.unwrap().frontend_runs, 0);
        expected.round = 3;
        let bytes =
            f.store.read_shard(&inputs.plan, Phase::Verify, 3, &f.observer.id).unwrap().unwrap();
        assert_eq!(bytes, expected.to_bytes());
        assert_eq!(job.shard, Some(slip_model::formats::content_id(&bytes).unwrap()));
    }

    #[test]
    fn wp491_verify_overlay_pre_shard_and_policy() {
        let f = Fixture::new();
        f.seed(&f.map, 1);
        let inputs = f.verify(HEADER);
        let (index, mut expected) = f.seed(&inputs, 2);
        expected.round = 3;
        assert_eq!(f.query(&index, &inputs, &f.observer, 3, true), expected);
        let edited = f.verify(b"inline int f() { return 2; }\n");
        let answer = f.query(&index, &edited, &f.observer, 4, false);
        assert_ne!(answer.verdict, expected.verdict);
        let mut strict = inputs.clone();
        strict.worker.args.push("--closed-world".into());
        f.query(&index, &strict, &f.observer, 5, false);
        let mut other = inputs.clone();
        let Work::Verify { pre, .. } = &mut other.pass else { unreachable!() };
        pre.pp_record = !pre.pp_record;
        f.query(&index, &other, &f.observer, 6, false);
        let mut changed = f.observer.clone();
        changed.command.argv.push(b"-DOTHER".to_vec());
        f.query(&Index::default(), &f.map, &changed, 1, false);
        f.query(&index, &inputs, &f.observer, 7, false);
    }
}
