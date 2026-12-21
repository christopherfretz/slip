//! WP-517. Read the actual ladder parse in both completed outcomes.
use super::*;
use crate::worker::MapTask;
use slip_exec::worker::Task;
use slip_kiln::diagnostics::{Capture, UnitEvidence};
use slip_model::overlay::{Content, OverlayFile, OverlaySpan};

/// Replace one marked fragment of the reader. The other uses and
/// introductions are deliberately in the same edited input.
fn trial(parts: [&str; 4], diagnosed: bool) -> Vec<(String, String, bool)> {
    let [head, before, after, end] = parts;
    let pre = format!("{head}{before}{end}");
    let post = format!("{head}{after}{end}");
    let (dir, store) = test_store("wp517-route");
    let dir = dir.canonicalized().unwrap();
    let path = dir.join("a.cpp");
    std::fs::write(&path, &pre).unwrap();
    let path = path.into_os_string().into_vec();
    let command = Command {
        directory: dir.as_os_str().as_bytes().to_vec(),
        argv: vec![b"c++".to_vec(), b"-std=c++20".to_vec(), path.clone()],
        env: vec![],
    };
    let content = |s: &str| Content { size: s.len() as u64, content: content_digest(s.as_bytes()) };
    let mut job = Job {
        base_image: None,
        store: store.root().as_os_str().as_bytes().to_vec(),
        plan: Digest([1; 32]),
        phase: Phase::Map,
        round: 1,
        observer: Observer {
            id: command.observer_id(),
            command,
            language: Language::Cxx,
            main: FileRef {
                path: path.clone(),
                size: content(&pre).size,
                content: content(&pre).content,
            },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        },
        transform: None,
        post: None,
        files: None,
    };
    let map = MapTask::new().run(&job).unwrap();
    assert_eq!(map.outcome.status, Status::Ok, "{:?}", map.outcome);
    store.publish_shard(&job.plan, Phase::Map, 1, &job.observer.id, &map.to_bytes()).unwrap();
    job.phase = Phase::Verify;
    store.publish_blob(post.as_bytes()).unwrap();
    let lo = head.len() as u64;
    let overlay = Overlay {
        edits: Digest([2; 32]),
        files: vec![OverlayFile {
            path,
            pre: content(&pre),
            post: content(&post),
            spans: vec![OverlaySpan {
                pre_lo: lo,
                pre_hi: lo + before.len() as u64,
                post_lo: lo,
                post_hi: lo + after.len() as u64,
            }],
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    overlay.validate().unwrap();
    let id = content_id(&overlay.to_bytes()).unwrap();
    let params = Params {
        closed_world: false,
        pre: 1,
        declared: Declared::none(),
        declared_id: store.publish_declared(&Declared::none().to_bytes()).unwrap(),
        image: Image::overlay(id, std::sync::Arc::new(overlay)),
        limit: 64,
        locate: 16,
    };
    verify_trial(&store, &job, &params, &dir, &post, diagnosed)
}

fn verify_trial(
    store: &Store,
    job: &Job,
    params: &Params,
    dir: &Path,
    post: &str,
    diagnosed: bool,
) -> Vec<(String, String, bool)> {
    let mut capture = Capture::Ladder(UnitEvidence::default());
    let shard = verify_caching_diagnostics(
        store,
        job,
        params,
        &mut HashSet::new(),
        Some(&mut capture),
        None,
        None,
        &mut slip_model::SpellingWork::default(),
    )
    .unwrap();
    if diagnosed {
        assert_eq!(shard.outcome.status, Status::Diagnosed, "{post}");
    } else {
        assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch, "{post}");
    }
    let plain = verify_caching_diagnostics(
        store,
        job,
        params,
        &mut HashSet::new(),
        None,
        None,
        None,
        &mut slip_model::SpellingWork::default(),
    )
    .unwrap();
    assert_eq!(shard.to_bytes(), plain.to_bytes());
    let Capture::Ladder(unit) = capture else { unreachable!() };
    if let Some(v) = &shard.verdict {
        for f in v.findings.iter().filter(|f| f.kind == FindingKind::Changed && f.name == "x") {
            let pos = f.location.as_ref().unwrap().post.source.unwrap();
            assert!(
                unit.routes.iter().any(|r| r.lookup.file.content == pos.buffer.content
                    && u64::from(r.lookup.lo) == pos.offset),
                "{f:?} {:?}",
                unit.routes
            );
        }
    }
    let id = content_id(&shard.to_bytes()).unwrap();
    crate::verify_diagnostics::write_ladder(dir, job.plan, &shard, &unit).unwrap();
    let rows =
        crate::verify_diagnostics::read_routes(dir, job.plan, id, &shard).unwrap_or_default();
    assert_eq!(rows, unit.routes);
    let text = |s: &crate::verify_diagnostics::Site| {
        assert_eq!(s.file.content, content_digest(post.as_bytes()));
        post[s.lo as usize..s.hi as usize].to_owned()
    };
    rows.iter().map(|r| (text(&r.lookup), text(&r.change), r.directive)).collect()
}

#[test]
fn wp517_ambiguous_call_keeps_the_retargeted_directive_without_candidate_notes() {
    let rows = trial(
        [
            "namespace old {} namespace acme {int Name(double); int Name(int);} int Name(double); using namespace ",
            "old",
            "::acme",
            "; int x=Name(0.4);",
        ],
        true,
    );
    assert_eq!(rows, [("Name".into(), "using namespace ::acme;".into(), true)]);
}

#[test]
fn wp517_ambiguous_call_names_the_import_but_skips_an_unchanged_directive() {
    let rows = trial(
        [
            "namespace legacy {} namespace acme {int Name(double); int Name(int);} int Name(double); ",
            "",
            "namespace legacy { using ::acme::Name; }",
            "using namespace legacy; int x=Name(0.4);",
        ],
        true,
    );
    assert_eq!(rows, [("Name".into(), "using ::acme::Name;".into(), false)]);
}

#[test]
fn wp517_selected_adl_shadow_counts_but_an_unselected_overload_does_not() {
    let rows = trial(
        [
            "namespace legacy {struct T{};} namespace acme {int f(legacy::T,int);} int f(legacy::T,long); ",
            "",
            "namespace legacy { using ::acme::f; }",
            "int x=f(legacy::T{},1); int y=f(legacy::T{},1L);",
        ],
        false,
    );
    assert_eq!(rows, [("f".into(), "using ::acme::f;".into(), false)]);
}

#[test]
fn wp517_qualified_terminal_follows_its_recorded_first_component() {
    let rows = trial(
        [
            "namespace old {struct X {static int f();};} namespace acme {struct X {static int f();};} using namespace ",
            "old",
            "::acme",
            "; int x=X::f();",
        ],
        false,
    );
    let change = "using namespace ::acme;";
    // The class member has no scope route. Its explicit link to X
    // carries X's complete lookup route to the terminal finding.
    assert_eq!(rows, [("X".into(), change.into(), true), ("f".into(), change.into(), true)]);
}

#[test]
fn wp517_missing_lookup_has_no_link_to_an_edit_in_the_same_file() {
    let rows = trial(
        [
            "namespace old {int f();} namespace acme {} using namespace ",
            "old",
            "::acme",
            "; int x=f();",
        ],
        true,
    );
    assert!(rows.is_empty(), "{rows:?}");
}

#[test]
fn wp517_qualified_namespace_terminal_uses_its_own_directive_path() {
    let rows = trial(
        [
            "namespace old {int f();} namespace acme {int f();} namespace outer { using namespace ",
            "old",
            "::acme",
            "; } int x=outer::f();",
        ],
        false,
    );
    assert_eq!(rows, [("f".into(), "using namespace ::acme;".into(), true)]);
}

#[test]
fn wp517_qualified_terminal_follows_a_shadow_in_the_middle_component() {
    let rows = trial(
        [
            "namespace base {struct X {static int f();};} namespace acme {struct X {static int f();};} namespace old { using namespace base; ",
            "",
            "using ::acme::X;",
            " } int x=old::X::f();",
        ],
        false,
    );
    let change = "using ::acme::X;";
    assert_eq!(rows, [("X".into(), change.into(), false), ("f".into(), change.into(), false)]);
}

#[test]
fn wp517_a_class_qualifier_without_a_complete_route_gives_no_vote() {
    let rows = trial(
        [
            "struct Base {struct X {static int f();};}; struct Old : Base { ",
            "",
            "using Base::X;",
            " }; int x=Old::X::f();",
        ],
        false,
    );
    assert!(rows.is_empty(), "{rows:?}");
}
