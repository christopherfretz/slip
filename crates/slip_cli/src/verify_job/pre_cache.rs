//! A cache of the *parse*, before any digest, exemption, comparison,
//! localisation or tier decision. Every walk uses this job’s detail groups,
//! edits and post-image scope. A miss has exactly the uncached semantics.

use std::ffi::OsString;

use slip_exec::store::Store;
use slip_kiln::{ParseOptions, Unit};
use slip_model::hash::tagged_digest;
use slip_model::wire::Encoder;
use slip_model::{Digest, Observer, Phase, Shard, Status};

use super::{Image, Params, Pre, PreParse, Side, negatives, negatives_guards, still_there};

// The driver also consults the worker's inherited environment. Bind all
// of it so a new driver input cannot silently bypass invalidation. Equal
// names with ambiguous lookup order cannot identify a reusable parse.
fn environment(e: &mut Encoder, mut vars: Vec<(OsString, OsString)>) -> Option<()> {
    vars.sort_unstable();
    if vars.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return None;
    }
    e.count(vars.len());
    for (name, value) in vars {
        e.bytes(name.as_encoded_bytes()).bytes(value.as_encoded_bytes());
    }
    Some(())
}

/// The order of the input list also identifies the buffer indices in the
/// snapshot. Use the lookup facts themselves, not the containing shard's
/// round or its unrelated digest and ownership sections.
fn key(
    observer: &Observer,
    pre: &Pre,
    tool: Digest,
    rules: Digest,
    opts: ParseOptions<'_>,
    ladder: bool,
) -> Option<Digest> {
    let mut expected = ParseOptions::default();
    expected.written_refs = true;
    expected.lookups = true;
    expected.pp_record = opts.pp_record;
    // Only the ladder walk requests extents unconditionally. A non-ladder
    // obligation still bypasses this cache, as it did before WP-500.
    expected.decl_extents_only = ladder;
    if opts != expected {
        return None;
    }
    let mut e = Encoder::new();
    slip_model::formats::encode_observer(observer, &mut e);
    environment(&mut e, std::env::vars_os().collect())?;
    e.digest(&tool).digest(&rules).bool(opts.pp_record);
    source(&mut e, &pre.shard)?;
    let domain = if ladder { "slip.verify.pre.ladder.v1" } else { "slip.verify.pre.v2" };
    Some(tagged_digest(domain, e.as_bytes()))
}

/// What `shard`'s parse read and looked for.
fn source(e: &mut Encoder, shard: &Shard) -> Option<()> {
    let inputs = shard.inputs.as_ref()?;
    e.count(inputs.len());
    for f in inputs {
        e.bytes(&f.path).uv(f.size).digest(&f.content);
    }
    let missing = shard.negatives.as_ref()?;
    e.count(missing.len());
    for path in missing {
        e.bytes(path);
    }
    let found = shard.found.as_ref()?;
    e.count(found.places.len());
    for p in &found.places {
        e.bytes(&p.path).uv(p.input);
    }
    e.count(found.classes.len());
    for class in &found.classes {
        e.count(class.len());
        for &i in class {
            e.uv(i);
        }
    }
    Some(())
}

/// The key of what a second parse of `observer` answers about the start-up
/// of its pre-image (`spec/landed/migrate/WP-631.md`): the command, the
/// tool, the run's rule, and everything the map parse of `shard` read. A
/// run reuses that shard without the environment (`spec/migrate.md` §10),
/// and so this answer.
pub(crate) fn start_up_key(
    observer: &Observer,
    shard: &Shard,
    tool: Digest,
    rule: &slip_model::keys::Rule,
) -> Option<Digest> {
    let mut e = Encoder::new();
    slip_model::formats::encode_observer(observer, &mut e);
    e.digest(&tool);
    rule.encode(&mut e);
    source(&mut e, shard)?;
    Some(tagged_digest("slip.start_up.pre.v1", e.as_bytes()))
}

/// Whether the pre-image is still what the map parse of `shard` read.
pub(crate) fn unchanged(shard: Shard, id: Digest) -> bool {
    current(&Pre { buffers: std::collections::BTreeMap::new(), shard, id })
}

/// Cache reads must also check inputs inside roots and for identity
/// images, where the ordinary post-image guards deliberately do less.
fn current(pre: &Pre) -> bool {
    let Some(inputs) = pre.shard.inputs.as_deref() else { return false };
    inputs.iter().all(|f| still_there(f).is_ok())
        && negatives_guards(&mut Image::identity().resolver(), pre, inputs).is_none()
}

/// Admit the completed parse only if *its own* inputs and lookups match
/// those used for the key. A different lookup can have the same contents.
fn capture(unit: &Unit<'_>, observer: &Observer, pre: &Pre) -> Option<Vec<u8>> {
    let directory = &observer.command.directory;
    let lookups = unit.lookups()?;
    if unit.inputs() != pre.shard.inputs.as_deref()?
        || &negatives::places(directory, lookups) != pre.shard.negatives.as_ref()?
        || &negatives::record(negatives::found_places(directory, lookups), unit.inputs()).ok()?
            != pre.shard.found.as_ref()?
    {
        return None;
    }
    unit.verify_snapshot()
}

type WalkResult = Option<Result<PreParse, String>>;

#[derive(Clone, Copy)]
pub(super) struct Request<'a> {
    pub(super) options: ParseOptions<'a>,
    pub(super) ladder: bool,
}

/// A cache hit supplies R1 and G2. Recheck R2 from the fresh walk in
/// either case. Only a successful parse may be published.
pub(super) fn run(
    store: &Store,
    observer: &Observer,
    params: &Params,
    pre: &Pre,
    request: Request<'_>,
    work: &mut slip_model::VerifyWork,
    walk: impl Fn(&Unit<'_>, &dyn Fn(&[u8]) -> Vec<u8>) -> WalkResult + Sync,
) -> Result<Result<PreParse, String>, String> {
    let Request { options: opts, ladder } = request;
    let entry = crate::survey_key::accepted_image().and_then(|tool| {
        let cache = store.verify_pre()?;
        let id = key(observer, pre, tool, params.declared.rules_id(), opts, ladder)?;
        Some((cache, id))
    });
    if let Some((cache, id)) = &entry
        && let Ok(Some(bytes)) = cache.read(id)
        && current(pre)
        && let Some(parsed) = slip_kiln::with_verify_snapshot(
            observer,
            pre.shard.inputs.as_deref().unwrap_or_default(),
            &bytes,
            |unit| (unit.ast().decl_extents.is_on() == ladder).then(|| walk(unit, &<[u8]>::to_vec)),
        )
        .flatten()
    {
        work.pre_cached = true;
        return Ok(Ok(parsed.ok_or("the saved pre-image walk did not run")??));
    }
    let (shard, ran) = params.image.parse_unit(
        observer,
        Side::Pre,
        Phase::Map,
        params.pre,
        opts,
        None,
        |unit, subject| {
            (walk(unit, subject), entry.as_ref().and_then(|_| capture(unit, observer, pre)))
        },
    )?;
    let (ran, bytes) = ran.unwrap_or_default();
    let parsed = ran.transpose()?;
    if shard.outcome.status != Status::Ok {
        return Ok(Err(format!(
            "pre-image: no longer parses ({}): {}",
            shard.outcome.status.name(),
            shard.outcome.message
        )));
    }
    let parsed = parsed.ok_or("the pre-image parsed without error and the walk did not run")?;
    if let Some(path) = super::first_difference(
        shard.inputs.as_deref().unwrap_or_default(),
        pre.shard.inputs.as_deref().unwrap_or_default(),
    ) {
        return Ok(Err(format!(
            "pre-image: {} changed since the map phase",
            super::show_path(path)
        )));
    }
    if let (Some((cache, id)), Some(snapshot)) = (entry, bytes) {
        // A full disk or a read-only store loses the optimisation alone.
        work.snapshot_bytes = cache.publish(&id, snapshot).unwrap_or_default();
    }
    Ok(Ok(parsed))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use slip_exec::store::Access;
    use slip_exec::worker::{Job, Task};
    use slip_model::declared::Declared;
    use slip_model::formats::content_id;
    use slip_model::hash::content_digest;
    use slip_model::{Command, FileRef, Language, Origin};
    use slip_verify::compare::{Exemptions, compare_groups};

    use super::*;
    use crate::case_scratch::Scratch;
    use crate::worker::MapTask;

    struct Fixture {
        store: Store,
        observer: Observer,
        pre: Pre,
        params: Params,
        _root: Scratch,
    }

    fn options() -> ParseOptions<'static> {
        let mut opts = ParseOptions::default();
        opts.lookups = true;
        opts.written_refs = true;
        opts
    }

    impl Fixture {
        fn new(tag: &str) -> Self {
            let root = Scratch::in_test_root_or_temp(tag).unwrap().canonicalized().unwrap();
            let store = Store::open(&root.join("store"), Access::Exclusive).unwrap();
            let source =
                b"#include \"b.h\"\n#include \"c.h\"\n#if __has_include(\"late.h\")\n#endif\n";
            let main = root.join("a.cpp");
            fs::write(&main, source).unwrap();
            fs::write(root.join("b.h"), b"int b;").unwrap();
            fs::write(root.join("c.h"), b"int c;").unwrap();
            let path = main.as_os_str().as_encoded_bytes().to_vec();
            let command = Command {
                directory: root.as_os_str().as_encoded_bytes().to_vec(),
                argv: vec![b"c++".to_vec(), b"-std=c++20".to_vec(), path.clone()],
                env: Vec::new(),
            };
            let observer = Observer {
                id: command.observer_id(),
                command,
                main: FileRef { path, size: source.len() as u64, content: content_digest(source) },
                language: Language::Cxx,
                cost_hint: 1,
                origins: vec![Origin { configuration: 0, entry: 0 }],
            };
            let shard = MapTask::new()
                .run(&Job {
                    store: store.root().as_os_str().as_encoded_bytes().to_vec(),
                    plan: Digest([1; 32]),
                    phase: Phase::Map,
                    round: 0,
                    observer: observer.clone(),
                    transform: None,
                    post: None,
                    files: None,
                    base_image: None,
                })
                .unwrap();
            assert_eq!(shard.outcome.status, Status::Ok);
            let pre = Pre {
                buffers: std::collections::BTreeMap::new(),
                id: content_id(&shard.to_bytes()).unwrap(),
                shard,
            };
            let declared = Declared::none();
            let params = Params {
                closed_world: false,
                pre: 0,
                declared_id: content_id(&declared.to_bytes()).unwrap(),
                declared,
                image: Image::identity(),
                limit: 64,
                locate: 16,
            };
            Self { store, observer, pre, params, _root: root }
        }

        fn id(&self, opts: ParseOptions<'_>) -> Digest {
            self.recording_id(opts, false)
        }

        fn recording_id(&self, opts: ParseOptions<'_>, ladder: bool) -> Digest {
            key(
                &self.observer,
                &self.pre,
                crate::survey_key::running_image().unwrap(),
                self.params.declared.rules_id(),
                opts,
                ladder,
            )
            .unwrap()
        }

        // Exercise the real reader, writer and front end. The callback
        // observes the requested recording and returns an empty comparison.
        fn check_run(&self, opts: ParseOptions<'_>, expect_hit: bool) {
            self.check_recording(opts, false, expect_hit);
        }

        fn check_recording(&self, opts: ParseOptions<'_>, ladder: bool, expect_hit: bool) {
            let mut work = slip_model::VerifyWork::default();
            let before = slip_kiln::observer_frontend_runs();
            let result = run(
                &self.store,
                &self.observer,
                &self.params,
                &self.pre,
                Request { options: opts, ladder },
                &mut work,
                |unit, _| {
                    assert_eq!(unit.pp_record().is_some(), opts.pp_record);
                    assert_eq!(unit.ast().decl_extents.is_on(), ladder);
                    if ladder {
                        assert!(unit.ast().decl_extents.iter().next().is_some());
                    }
                    let comparison =
                        compare_groups(&[], &[], &Exemptions::from_declared(&self.params.declared));
                    Some(Ok((
                        super::super::PreImage {
                            digests: self.pre.shard.digests.clone().unwrap(),
                            directives: super::super::Directives::new(),
                            keys: Vec::new(),
                            nominations: Vec::new(),
                            nominees: Vec::new(),
                            string_qualified: 0,
                            sites: crate::verify_sites::PreSites::default(),
                        },
                        comparison,
                        None,
                    )))
                },
            )
            .unwrap();
            assert!(result.is_ok());
            assert_eq!(work.pre_cached, expect_hit);
            if expect_hit || self.store.verify_pre().is_none() {
                assert_eq!(work.snapshot_bytes, 0);
            } else {
                let entry = self
                    .store
                    .verify_pre()
                    .unwrap()
                    .read(&self.recording_id(opts, ladder))
                    .unwrap()
                    .unwrap();
                assert_eq!(work.snapshot_bytes, entry.len() as u64 + 32);
            }
            assert_eq!(slip_kiln::observer_frontend_runs() - before, u64::from(!expect_hit));
        }
    }

    /// Every part of the question is in the key: the command, the tool, the
    /// rule, and what the map parse read, looked for and found.
    #[test]
    fn a_start_up_key_names_everything_that_the_answer_depends_on() {
        let f = Fixture::new("start-up-key");
        let rule =
            |to: &str| slip_model::migrate::MigrateRule::parse("legacy", to).unwrap().to_key_rule();
        let [here, there] = [Digest([1; 32]), Digest([2; 32])];
        let key = |observer: &Observer, shard: &Shard, tool, to: &str| {
            start_up_key(observer, shard, tool, &rule(to))
        };
        let shard = &f.pre.shard;
        let same = key(&f.observer, shard, here, "acme").unwrap();
        assert_eq!(key(&f.observer, shard, here, "acme"), Some(same));

        let mut flag = f.observer.clone();
        flag.command.argv.insert(1, b"-DK".to_vec());
        let mut read = shard.clone();
        read.inputs.as_mut().unwrap()[1].content = there;
        let mut looked_for = shard.clone();
        looked_for.negatives.as_mut().unwrap().push(b"/other".to_vec());
        let mut found = shard.clone();
        found.found.as_mut().unwrap().places.pop().unwrap();
        let others = [
            ("command", key(&flag, shard, here, "acme")),
            ("tool", key(&f.observer, shard, there, "acme")),
            ("rule", key(&f.observer, shard, here, "zeta")),
            ("input", key(&f.observer, &read, here, "acme")),
            ("missing file", key(&f.observer, &looked_for, here, "acme")),
            ("found file", key(&f.observer, &found, here, "acme")),
        ];
        let mut keys = std::collections::BTreeSet::from([same]);
        for (what, other) in others {
            assert!(keys.insert(other.unwrap()), "{what}");
        }

        for part in [
            |s: &mut Shard| s.inputs = None,
            |s: &mut Shard| s.negatives = None,
            |s: &mut Shard| s.found = None,
        ] {
            let mut unknown = shard.clone();
            part(&mut unknown);
            assert_eq!(key(&f.observer, &unknown, here, "acme"), None);
        }
    }

    #[test]
    fn environment_is_sorted_lossless_and_unambiguous() {
        use std::os::unix::ffi::OsStringExt;
        let encode = |pairs: &[(&str, &[u8])]| {
            let mut e = Encoder::new();
            environment(
                &mut e,
                pairs.iter().map(|&(k, v)| (k.into(), OsString::from_vec(v.to_vec()))).collect(),
            )?;
            Some(e.as_bytes().to_vec())
        };
        let first = encode(&[("A", b"one"), ("B", b"two")]).unwrap();
        assert_eq!(Some(first), encode(&[("B", b"two"), ("A", b"one")]));
        assert_ne!(encode(&[("AB", b"C")]), encode(&[("A", b"BC")]));
        assert_ne!(encode(&[("A", b"\xff")]), encode(&[("A", b"\xfe")]));
        assert_eq!(encode(&[("A", b"v"), ("A", b"w")]), None);
    }

    #[test]
    fn wp500_ladder_recording_keeps_ordinary_job_identity() {
        use crate::verify_job::directive_recording;
        let f = Fixture::new("directive-key");
        let ordinary = options();
        let id = f.id(ordinary);
        for side in [Side::Pre, Side::Post] {
            let mut request = ordinary;
            directive_recording(&mut request, false, side).unwrap();
            assert_eq!(request, ordinary);
            assert_eq!(f.id(request), id);
            directive_recording(&mut request, true, side).unwrap();
            assert!(request.effective_recording().decl_extents);
            assert!(
                key(
                    &f.observer,
                    &f.pre,
                    crate::survey_key::running_image().unwrap(),
                    f.params.declared.rules_id(),
                    request,
                    false,
                )
                .is_none()
            );
            assert_ne!(f.recording_id(request, true), id);
            let obligated = request;
            directive_recording(&mut request, false, side).unwrap();
            assert_eq!(request, obligated);
        }
    }

    #[test]
    fn wp500_missing_pre_extents_are_unknown() {
        let error =
            crate::verify_job::check_directive_recording(&options(), true, Side::Pre).unwrap_err();
        assert_eq!(error, "unknown directive extent: pre ladder parse lacks decl_extents");
    }

    #[test]
    fn wp500_missing_post_extents_are_unknown() {
        let error =
            crate::verify_job::check_directive_recording(&options(), true, Side::Post).unwrap_err();
        assert_eq!(error, "unknown directive extent: post ladder parse lacks decl_extents");
    }

    #[test]
    fn observer_binary_rules_and_recording_are_independent_key_inputs() {
        let f = Fixture::new("pre-key");
        let opts = options();
        let tool = crate::survey_key::running_image().unwrap();
        let rules = f.params.declared.rules_id();
        let id = f.id(opts);
        // Even with a fixed observer id the actual command must be bound.
        let mut o = f.observer.clone();
        o.command.argv.push(b"-DOTHER".to_vec());
        assert_ne!(id, key(&o, &f.pre, tool, rules, opts, false).unwrap(), "command");
        assert_ne!(
            id,
            key(&f.observer, &f.pre, tool, Digest([8; 32]), opts, false).unwrap(),
            "rules"
        );
        assert_ne!(
            id,
            key(&f.observer, &f.pre, Digest([9; 32]), rules, opts, false).unwrap(),
            "binary"
        );
        let mut record = opts;
        record.pp_record = true;
        assert_ne!(id, f.id(record), "pp_record");
        let placement = slip_kiln::openings::PlacementOptions::with_a5_discover_all();
        let checks = slip_kiln::placement_checks::Policy::Discover;
        let overlay = [(f.observer.main.path.as_slice(), std::sync::Arc::from(&b"changed"[..]))];
        let unsupported =
            |other| assert_eq!(key(&f.observer, &f.pre, tool, rules, other, false), None);
        let mut other = opts;
        other.placement = Some(&placement);
        unsupported(other);
        other = opts;
        other.placement_checks = Some(&checks);
        unsupported(other);
        other = opts;
        other.fact_placement =
            Some(slip_kiln::PlacementPolicy { options: &placement, checks: None });
        unsupported(other);
        other = opts;
        other.overlay = &overlay;
        unsupported(other);
        for change in [
            (|p: &mut ParseOptions<'_>| p.lookups = false) as fn(&mut ParseOptions<'_>),
            |p| p.written_refs = false,
            |p| p.written = true,
            |p| p.decl_extents_only = true,
            |p| p.no_written_ref_keys = true,
            |p| p.odr_uses = true,
            |p| p.resolve_skipped_includes = true,
            |p| p.on_calling_thread = true,
        ] {
            let mut other = opts;
            change(&mut other);
            assert_eq!(key(&f.observer, &f.pre, tool, rules, other, false), None, "{other:?}");
        }
    }

    #[test]
    fn each_input_and_lookup_fact_is_bound_even_with_a_fixed_shard_id() {
        let f = Fixture::new("pre-inputs");
        let id = f.id(options());
        let changed = |edit: fn(&mut Shard)| {
            let mut pre =
                Pre { buffers: f.pre.buffers.clone(), id: f.pre.id, shard: f.pre.shard.clone() };
            edit(&mut pre.shard);
            key(
                &f.observer,
                &pre,
                crate::survey_key::running_image().unwrap(),
                f.params.declared.rules_id(),
                options(),
                false,
            )
        };
        for (field, edit) in [
            (
                "path",
                (|s: &mut Shard| s.inputs.as_mut().unwrap()[1].path.push(b'x')) as fn(&mut Shard),
            ),
            ("size", |s| s.inputs.as_mut().unwrap()[1].size += 1),
            ("content", |s| s.inputs.as_mut().unwrap()[1].content = Digest([2; 32])),
            ("order", |s| s.inputs.as_mut().unwrap().swap(1, 2)),
            ("miss", |s| s.negatives.as_mut().unwrap()[0].push(b'x')),
            ("place", |s| s.found.as_mut().unwrap().places[0].path.push(b'x')),
            ("target", |s| s.found.as_mut().unwrap().places[0].input ^= 1),
            ("classes", |s| s.found.as_mut().unwrap().classes.push(vec![0, 1])),
        ] {
            assert_ne!(id, changed(edit).unwrap(), "{field}");
        }
        assert_ne!(
            changed(|s| s.found.as_mut().unwrap().classes.push(vec![0, 1])).unwrap(),
            changed(|s| s.found.as_mut().unwrap().classes.push(vec![0, 2])).unwrap(),
            "class members"
        );
        // The same flattened indices can be partitioned differently.
        assert_ne!(
            changed(|s| s.found.as_mut().unwrap().classes = vec![vec![0, 1], vec![2, 3, 4]])
                .unwrap(),
            changed(|s| s.found.as_mut().unwrap().classes = vec![vec![0, 1, 2], vec![3, 4]])
                .unwrap(),
            "class boundaries"
        );
        assert_eq!(changed(|s| s.inputs = None), None);
        assert_eq!(changed(|s| s.negatives = None), None);
        assert_eq!(changed(|s| s.found = None), None);
    }

    #[test]
    fn snapshot_publication_requires_the_parses_own_inputs_and_lookup_facts() {
        let f = Fixture::new("pre-capture");
        let (_, checked) =
            slip_kiln::parse_observer_with(&f.observer, Phase::Map, 0, options(), |unit| {
                assert!(capture(unit, &f.observer, &f.pre).is_some());
                let reject = |edit: fn(&mut Shard)| {
                    let mut pre = Pre {
                        buffers: f.pre.buffers.clone(),
                        id: f.pre.id,
                        shard: f.pre.shard.clone(),
                    };
                    edit(&mut pre.shard);
                    assert!(capture(unit, &f.observer, &pre).is_none());
                };
                reject(|s| s.inputs.as_mut().unwrap()[1].content = Digest([2; 32]));
                reject(|s| s.negatives.as_mut().unwrap().clear());
                reject(|s| s.found.as_mut().unwrap().places[0].input ^= 1);
            })
            .unwrap();
        assert!(checked.is_some());
    }

    #[test]
    fn a_snapshot_under_another_binary_or_recording_key_is_a_miss() {
        if !cfg!(target_os = "linux") {
            return;
        }
        let hint = crate::survey_key::coordinator_image_identity().unwrap();
        // A local hash alone cannot enable reuse, and a conflicting hint
        // for the same inode must leave the reuse gate closed.
        assert_eq!(crate::survey_key::accepted_image(), None);
        let mut conflict = hint;
        conflict.digest.0[0] ^= 1;
        assert!(!crate::survey_key::accept_coordinator_image(conflict));
        assert_eq!(crate::survey_key::accepted_image(), None);
        assert!(crate::survey_key::accept_coordinator_image(hint));
        let f = Fixture::new("pre-binary");
        let opts = options();
        let id = f.id(opts);
        // A checked identity alone does not opt a single-pass run in.
        f.check_run(opts, false);
        f.check_run(opts, false);
        assert!(f.store.verify_pre().is_none());
        let dir = f.store.enable_verify_pre().unwrap();
        let cache = f.store.verify_pre().unwrap();
        f.check_run(opts, false);
        f.check_run(opts, true);
        let path = |k: Digest| dir.join(k.to_string());
        let other =
            key(&f.observer, &f.pre, Digest([9; 32]), f.params.declared.rules_id(), opts, false)
                .unwrap();
        let snapshot = cache.read(&id).unwrap().unwrap();
        cache.publish(&other, snapshot).unwrap();
        fs::remove_file(path(id)).unwrap();
        // The other binary's entry in the store cannot supply this run.
        f.check_run(opts, false);
        // Even copying its completed file to the correct name must miss.
        fs::copy(path(other), path(id)).unwrap();
        assert!(cache.read(&id).unwrap().is_none());
        f.check_run(opts, false);
        f.check_run(opts, true);
        let mut record = opts;
        record.pp_record = true;
        f.check_run(record, false);
        f.check_run(record, true);
        f.check_run(opts, true);

        // The request key and the restored recording must both match.
        // Publish real ordinary bytes with a valid ladder trailer to
        // exercise the latter check independently of the former.
        let mut ladder = opts;
        ladder.decl_extents_only = true;
        let ladder_id = f.recording_id(ladder, true);
        assert_ne!(id, ladder_id);
        assert_eq!(
            key(&f.observer, &f.pre, hint.digest, f.params.declared.rules_id(), opts, true),
            None
        );
        cache.publish(&ladder_id, cache.read(&id).unwrap().unwrap()).unwrap();
        f.check_recording(ladder, true, false);
        f.check_recording(ladder, true, true);
        f.check_run(opts, true);
        ladder.pp_record = true;
        f.check_recording(ladder, true, false);
        f.check_recording(ladder, true, true);
        f.check_run(record, true);
    }
}
