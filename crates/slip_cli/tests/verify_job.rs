//! `spec/verify.md` §5.2 to §5.4 and §7.2: the verify task run in process
//! on trees the test writes. The map shard is made by `MapTask` and
//! published to a store in a temporary directory under the target
//! directory, then altered or removed as a case needs.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use slip_cli::image::{Image, RootMap};
use slip_cli::verify_job::{Params, verify};
use slip_cli::worker::{MapTask, PhaseTask};
use slip_exec::store::{Access, Store};
use slip_exec::worker::{Job, Post, PostImage, Task};
use slip_model::declared::Declared;
use slip_model::digests::tu_digest;
use slip_model::formats::content_id;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::transform::Ownership;
use slip_model::verdict::{FindingKind, VerdictKind};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Shard, Status};

/// A subject tree `s/`, a post tree `post-tree/` (a longer name, so that a
/// path spelled in either differs in length) and a store, in a directory
/// of their own that is removed on drop.
struct Tree {
    base: case_scratch::Scratch,
    subject: PathBuf,
    post: PathBuf,
    store: Store,
}

fn bytes(p: &Path) -> Vec<u8> {
    p.to_str().unwrap().as_bytes().to_vec()
}

impl Tree {
    fn new(name: &str, files: &[(&str, &str)]) -> Tree {
        Tree::new_in(name, "s", "post-tree", files)
    }

    /// A tree whose subject is `<base>/<subject>` and post tree
    /// `<base>/<post>`.
    fn new_in(name: &str, subject: &str, post: &str, files: &[(&str, &str)]) -> Tree {
        Tree::new_under(
            case_scratch::Scratch::from_root(common::work_root, &format!("wp052-{name}")).unwrap(),
            subject,
            post,
            files,
        )
    }

    /// A tree using the supplied scratch.
    fn new_under(
        scratch: case_scratch::Scratch,
        subject: &str,
        post: &str,
        files: &[(&str, &str)],
    ) -> Tree {
        let base = scratch.canonicalized().unwrap();
        let subject = base.join(subject);
        let post = base.join(post);
        std::fs::create_dir_all(&subject).unwrap();
        std::fs::create_dir_all(&post).unwrap();
        for (rel, text) in files {
            write(&subject.join(rel), text);
            write(&post.join(rel), text);
        }
        let store = Store::open(&base.join("store"), Access::Exclusive).unwrap();
        Tree { base, subject, post, store }
    }

    /// The observer compiling `s/a.cpp` from `s/`, by absolute path.
    fn observer(&self) -> Observer {
        self.observer_of("a.cpp", &[])
    }

    fn observer_of(&self, main: &str, flags: &[&str]) -> Observer {
        let mut argv: Vec<Vec<u8>> = vec![b"c++".to_vec(), b"-std=c++20".to_vec()];
        argv.extend(flags.iter().map(|f| f.as_bytes().to_vec()));
        argv.push(bytes(&self.subject.join(main)));
        let command = Command { directory: bytes(&self.subject), argv, env: Vec::new() };
        Observer {
            id: command.observer_id(),
            command,
            language: Language::Cxx,
            main: FileRef {
                path: bytes(&self.subject.join(main)),
                size: 0,
                content: Digest([0; 32]),
            },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        }
    }

    fn job(&self, observer: &Observer, phase: Phase, round: u64) -> Job {
        Job {
            store: bytes(self.store.root()),
            plan: Digest([7; 32]),
            phase,
            round,
            observer: observer.clone(),
            transform: None,
            post: None,
            files: None,
            base_image: None,
        }
    }

    /// The map shard of `observer`, made by the map task and published.
    fn map(&self, observer: &Observer) -> Shard {
        let job = self.job(observer, Phase::Map, 0);
        let shard = MapTask::new().run(&job).unwrap();
        self.store
            .publish_shard(&job.plan, Phase::Map, 0, &observer.id, &shard.to_bytes())
            .unwrap();
        shard
    }

    /// The image mapping `s/` to `post-tree/`.
    fn image(&self) -> Image {
        Image::new(vec![RootMap { subject: bytes(&self.subject), post: bytes(&self.post) }])
            .unwrap()
    }

    /// The run's files (`spec/edits.md` §2.1): the subject owned, nothing
    /// read-only; or, with `readonly`, these files of it read-only.
    fn files(&self, readonly: &[&str]) -> Ownership {
        let readonly = readonly.iter().map(|r| bytes(&self.subject.join(r))).collect();
        Ownership { owned: vec![bytes(&self.subject)], readonly }
    }

    fn params(&self, declared: Declared) -> Params {
        // The content id of its container; a value no container can hold
        // (rules without files, which only tests make) has none.
        let declared_id = match declared.validate() {
            Ok(()) => content_id(&declared.to_bytes()).unwrap(),
            Err(_) => Digest([0; 32]),
        };
        Params {
            closed_world: false,
            skipped_includes: slip_cli::skipped_includes::SkippedIncludes::default(),
            pre: 0,
            declared,
            declared_id,
            moved: None,
            rename_request: false,
            outcome_digest: false,
            spelling_query: slip_cli::args::SpellingQuery::Off,
            evidence: None,
            image: self.image(),
            symbols: None,
            limit: 64,
            locate: 16,
        }
    }

    /// The verify task's shard of `observer`, round 1, validated.
    fn verify_with(&self, observer: &Observer, params: &Params) -> Result<Shard, String> {
        let job = self.job(observer, Phase::Verify, 1);
        let shard = verify(&self.store, &job, params)?;
        shard.validate().unwrap();
        assert_eq!((shard.observer, shard.phase, shard.round), (observer.id, Phase::Verify, 1));
        Ok(shard)
    }

    fn verify(&self, observer: &Observer) -> Shard {
        self.verify_with(observer, &self.params(Declared::none())).unwrap()
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Adds the file `path` of these bytes to the inputs of the map shard
/// `pre`, at its place in path order, and moves the indexes of `found`
/// (`spec/model.md` §8.8) with the inputs behind it: each recorded place
/// still leads to the input it led to.
fn add_input(pre: &mut Shard, path: &Path, text: &[u8]) {
    let added = FileRef {
        path: bytes(path),
        size: text.len() as u64,
        content: slip_model::hash::content_digest(text),
    };
    let inputs = pre.inputs.as_mut().unwrap();
    let at = inputs.binary_search_by(|f| f.path.cmp(&added.path)).unwrap_err();
    inputs.insert(at, added);
    let found = pre.found.as_mut().unwrap();
    let of_places = found.places.iter_mut().map(|p| &mut p.input);
    for input in of_places.chain(found.classes.iter_mut().flatten()) {
        if *input >= at as u64 {
            *input += 1;
        }
    }
}

fn counter(shard: &Shard, name: &str) -> Option<u64> {
    shard.counters.iter().find(|c| c.name == name).map(|c| c.value)
}

fn kind(shard: &Shard) -> VerdictKind {
    shard.verdict.as_ref().expect("a verdict").kind
}

fn reason(shard: &Shard) -> &str {
    &shard.verdict.as_ref().expect("a verdict").reason
}

impl Tree {
    fn path(&self, rel: &str) -> String {
        self.subject.join(rel).to_str().unwrap().to_owned()
    }

    /// The map shard as stored, and its content id.
    fn stored_map(&self, observer: &Observer) -> (Shard, Digest) {
        let bytes =
            self.store.read_shard(&Digest([7; 32]), Phase::Map, 0, &observer.id).unwrap().unwrap();
        (Shard::from_bytes(&bytes).unwrap(), content_id(&bytes).unwrap())
    }

    /// Replaces the stored map shard of `observer` by `shard` (an edit of
    /// the store, as P1 to P3 and R2 are made).
    fn put_map(&self, observer: &Observer, shard: &Shard) -> Digest {
        shard.validate().unwrap();
        let bytes = shard.to_bytes();
        let path = self.store.shard_path(&Digest([7; 32]), Phase::Map, 0, &observer.id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        content_id(&bytes).unwrap()
    }

    fn params_with(&self, limit: usize, locate: usize) -> Params {
        Params { limit, locate, ..self.params(Declared::none()) }
    }

    /// The observer compiling `s/a.cpp`, by absolute path, from
    /// `directory`, with `flags` verbatim.
    fn observer_in(&self, directory: &Path, flags: &[String]) -> Observer {
        std::fs::create_dir_all(directory).unwrap();
        let mut o = self.observer();
        let mut argv: Vec<Vec<u8>> = vec![b"c++".to_vec(), b"-std=c++20".to_vec()];
        argv.extend(flags.iter().map(|f| f.as_bytes().to_vec()));
        argv.push(bytes(&self.subject.join("a.cpp")));
        o.command = Command { directory: bytes(directory), argv, env: Vec::new() };
        o.id = o.command.observer_id();
        o
    }

    /// The truth of a case (the reviewer's check): the subject with the
    /// edit applied (the post tree copied over it), mapped with the
    /// observer's own command; whether its digests differ from `m`'s, the
    /// pre-image's. The subject is changed: call it last.
    fn truth_differs(&self, o: &Observer, m: &Shard) -> bool {
        fn copy(from: &Path, to: &Path) {
            for e in std::fs::read_dir(from).unwrap() {
                let e = e.unwrap();
                let t = to.join(e.file_name());
                if e.file_type().unwrap().is_dir() {
                    std::fs::create_dir_all(&t).unwrap();
                    copy(&e.path(), &t);
                } else {
                    std::fs::copy(e.path(), &t).unwrap();
                }
            }
        }
        copy(&self.post, &self.subject);
        let now = MapTask::new().run(&self.job(o, Phase::Map, 0)).unwrap();
        assert_eq!(now.outcome.status, Status::Ok, "{:?}", now.outcome);
        now.digests != m.digests
    }
}

fn arg(prefix: &str, p: &Path) -> String {
    format!("{prefix}{}", p.to_str().unwrap())
}

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

/// The rule renaming the namespace `from_post` of the post-image to
/// `to_pre` of the pre-image.
fn rename_ns(from_post: &str, to_pre: &str) -> Rule {
    Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: ident(from_post),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident(to_pre),
    }
}

/// The §7.2 counters every verdict shard has.
const VERIFY_COUNTERS: [&str; 17] = [
    "verify.derived.only_post",
    "verify.derived.only_post.emitted",
    "verify.derived.only_pre",
    "verify.derived.only_pre.emitted",
    "verify.exemptions.used",
    "verify.findings",
    "verify.findings.changed",
    "verify.findings.derived_changed",
    "verify.findings.derived_indeterminate",
    "verify.findings.derived_only_post",
    "verify.findings.derived_only_pre",
    "verify.findings.added",
    "verify.findings.indeterminate",
    "verify.findings.removed",
    "verify.findings.side_effect_unplaced",
    "verify.groups.differing",
    "verify.reparsed",
];

/// §5.4: the shard of a verdict has every §7.2 counter, counters sorted,
/// and digests without unit lists.
fn check_post_shard(v: &Shard) {
    for name in VERIFY_COUNTERS {
        assert!(counter(v, name).is_some(), "{name} missing");
    }
    let d = v.digests.as_ref().expect("digests");
    assert!(d.groups.iter().all(|g| g.units.is_none()), "a unit list is stored");
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(counter(v, "verify.findings"), Some(verdict.total));
    let by_kind: u64 = VERIFY_COUNTERS
        .iter()
        .filter(|n| n.starts_with("verify.findings.") && !n.ends_with("findings"))
        .map(|n| counter(v, n).unwrap())
        .sum();
    if verdict.kind == VerdictKind::Unverifiable {
        assert_eq!(by_kind, 0);
    } else {
        assert_eq!(by_kind, verdict.total);
    }
}

const OVERLOAD_PRE: &str = "int g(int);\nint g(long);\nint f() { return g(1); }\n";
const OVERLOAD_POST: &str = "int g(int);\nint g(long);\nint f() { return g(1L); }\n";

// §5.2 step 3: identical images are verified at the sums with one parse;
// the verdict names the map shard and the rules; §5.4's shard.
#[test]
fn s5_2_verified_at_the_sums() {
    let tree = Tree::new(
        "sums",
        &[("a.cpp", "#include \"h.h\"\nint f() { return k; }\n"), ("h.h", "const int k = 1;\n")],
    );
    let o = tree.observer();
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok);
    let (_, pre_id) = tree.stored_map(&o);
    let v = tree.verify(&o);
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Verified);
    assert_eq!(verdict.pre, pre_id);
    assert_eq!(verdict.rules, Declared::none().rules().id());
    assert_eq!((verdict.total, verdict.findings.len()), (0, 0));
    assert_eq!(counter(&v, "verify.reparsed"), Some(0));
    assert_eq!(counter(&v, "verify.groups.differing"), Some(0));
    check_post_shard(&v);
    // §5.4: inputs are real paths in the post-image; digests are those
    // of the map shard (subject paths).
    let inputs = v.inputs.as_ref().unwrap();
    assert!(inputs.iter().any(|f| f.path == bytes(&tree.post.join("h.h"))));
    assert!(!inputs.iter().any(|f| f.path.starts_with(&bytes(&tree.subject))));
    assert_eq!(v.digests, m.digests);
}

// `spec/landed/migrate/WP-623.md` §3: only a job over an overlay says that its
// unit has text for the linker. This one is over a tree, and its text counts.
#[test]
fn wp623_a_job_over_a_tree_does_not_count_linker_text() {
    let tree = Tree::new("linker-text", &[("a.cpp", "int f() __asm__(\"_ZN1a1gEv\");\n")]);
    let o = tree.observer();
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified);
    assert_eq!(counter(&v, slip_verify::run::LINKER_TEXT_COUNTER), None);
}

// §5.2 steps 4 to 6: a call that now resolves to another overload is a
// mismatch, found by the comparison, named from the pre-image. Step 6
// traces the post unit of step 1. Only step 4 needs another parse.
#[test]
fn s5_2_mismatch_on_a_changed_callee() {
    let tree = Tree::new("callee", &[("a.cpp", OVERLOAD_PRE)]);
    write(&tree.post.join("a.cpp"), OVERLOAD_POST);
    let o = tree.observer();
    tree.map(&o);
    let (_, pre_id) = tree.stored_map(&o);
    let v = tree.verify(&o);
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch);
    assert_eq!(verdict.pre, pre_id);
    assert!(verdict.total >= 1);
    assert_eq!(counter(&v, "verify.reparsed"), Some(1));
    assert!(counter(&v, "verify.groups.differing").unwrap() >= 1);
    assert!(counter(&v, "verify.findings.changed").unwrap() >= 1);
    check_post_shard(&v);
    let f = verdict.findings.iter().find(|f| f.kind == FindingKind::Changed).unwrap();
    assert!(f.name.contains('f'), "{:?}", f.name);
    // WP-054: the finding is placed (the site is `tests/locate.rs`'s).
    assert!(f.location.is_some());
}

const NOTE_PRE: &str = "void take(const char *);\nnamespace ns { struct V {}; }\n\
     void f(ns::V) { take(__PRETTY_FUNCTION__); }\nint g() { take(__func__); return 1; }\n";

// WP-112 (verify §4.4, §8): a parameter type requalified changes the
// string `f` passes on and nothing `f` does: verified, with one note for
// `f`; `g`'s string is unchanged and gives none. The map shard carries
// the section with both units' entries.
#[test]
fn names_note_beside_verified() {
    let tree = Tree::new("note", &[("a.cpp", NOTE_PRE)]);
    write(&tree.post.join("a.cpp"), &NOTE_PRE.replace("void f(ns::V)", "void f(::ns::V)"));
    let o = tree.observer();
    let m = tree.map(&o);
    assert_eq!(m.names.as_ref().expect("names").units.len(), 2);
    assert!(m.names.as_ref().unwrap().notes.is_empty());
    let v = tree.verify(&o);
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Verified);
    assert_eq!(verdict.total, 0);
    check_post_shard(&v);
    let notes = &v.names.as_ref().expect("names").notes;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].name, "f(ns::V)");
}

// WP-112: a note beside a finding of the same key (the body changed
// too): a mismatch keeps its notes.
#[test]
fn names_note_beside_a_finding() {
    let tree = Tree::new("note-mismatch", &[("a.cpp", NOTE_PRE)]);
    let post = NOTE_PRE.replace(
        "void f(ns::V) { take(__PRETTY_FUNCTION__); }",
        "void f(::ns::V) { take(__PRETTY_FUNCTION__); take(0); }",
    );
    write(&tree.post.join("a.cpp"), &post);
    let o = tree.observer();
    tree.map(&o);
    let v = tree.verify(&o);
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch);
    assert!(
        verdict.findings.iter().any(|f| f.kind == FindingKind::Changed && f.name == "f(ns::V)")
    );
    check_post_shard(&v);
    assert_eq!(v.names.as_ref().unwrap().notes.len(), 1);
}

// WP-112: `g` changed and the string it passes on did not: a finding,
// no note. (A test of its own: a `Tree` holds the lock while it lives.)
#[test]
fn names_no_note_without_a_string_change() {
    let same = Tree::new("note-none", &[("a.cpp", NOTE_PRE)]);
    write(&same.post.join("a.cpp"), &NOTE_PRE.replace("return 1;", "return 2;"));
    let o = same.observer();
    same.map(&o);
    let v = same.verify(&o);
    assert_eq!(v.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
    assert!(v.names.as_ref().unwrap().notes.is_empty());
}

// WP-112 (`spec/model.md` §8.7): the notes are computed before step 4;
// when step 4 refuses (R1: the subject no longer parses) the verdict is
// unverifiable and the shard keeps its names units but no note.
#[test]
fn names_no_note_beside_unverifiable() {
    let tree = Tree::new("note-r1", &[("a.cpp", NOTE_PRE)]);
    let post =
        NOTE_PRE.replace("void f(ns::V)", "void f(::ns::V)").replace("return 1;", "return 2;");
    write(&tree.post.join("a.cpp"), &post);
    let o = tree.observer();
    tree.map(&o);
    write(&tree.subject.join("a.cpp"), "int a = ;\n");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    assert!(reason(&v).starts_with("pre-image: no longer parses"), "{}", reason(&v));
    check_post_shard(&v);
    let names = v.names.as_ref().expect("names");
    assert_eq!(names.units.len(), 2);
    assert!(names.notes.is_empty(), "{:?}", names.notes);
}

// §5.2 step 6 and §6.1: `locate` controls which findings are named.
// Neither limit incurs another post-image parse.
#[test]
fn s6_1_locate() {
    let pre = "int a = 1;\nint b = 1;\nint c = 1;\n";
    let post = "int a = 2;\nint b = 2;\nint c = 2;\n";
    let tree = Tree::new("locate", &[("a.cpp", pre)]);
    write(&tree.post.join("a.cpp"), post);
    let o = tree.observer();
    tree.map(&o);
    let v = tree.verify_with(&o, &tree.params_with(64, 0)).unwrap();
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!((verdict.kind, verdict.total), (VerdictKind::Mismatch, 3));
    assert_eq!(counter(&v, "verify.reparsed"), Some(1));
    assert!(verdict.findings.iter().all(|f| f.name.is_empty()));
    let v = tree.verify_with(&o, &tree.params_with(64, 1)).unwrap();
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(counter(&v, "verify.reparsed"), Some(1));
    let named: Vec<&str> = verdict.findings.iter().map(|f| f.name.as_str()).collect();
    assert!(!named[0].is_empty() && named[1..].iter().all(|n| n.is_empty()), "{named:?}");
    let v = tree.verify_with(&o, &tree.params_with(64, 16)).unwrap();
    let mut named: Vec<String> = v.verdict.unwrap().findings.into_iter().map(|f| f.name).collect();
    named.sort();
    assert_eq!(named, ["a", "b", "c"]);
}

// WP-483: this name and its site exist only in the post unit. The
// comment shifts its location without changing the original declaration.
#[test]
fn added_named_and_localised_on_the_retained_post_unit() {
    let tree = Tree::new("added", &[("a.cpp", "int kept = 1;\n")]);
    write(&tree.post.join("a.cpp"), "int kept = 1;\n// spacing\nint added = 2;\n");
    let o = tree.observer();
    tree.map(&o);
    let before = slip_kiln::observer_frontend_runs();
    let v = tree.verify(&o);
    assert_eq!(slip_kiln::observer_frontend_runs() - before, 1, "one post parse");
    assert_eq!(kind(&v), VerdictKind::Mismatch);
    assert_eq!(counter(&v, "verify.reparsed"), Some(1));
    let findings = &v.verdict.as_ref().unwrap().findings;
    let f = findings.iter().find(|f| f.kind == FindingKind::Added).unwrap();
    assert_eq!(f.name, "added");
    let site = &f.location.as_ref().unwrap().post;
    assert_eq!(site.file, bytes(&tree.subject.join("a.cpp")));
    assert_eq!(site.line, 3);
}

// §6.1: a finding of a unit the post-image no longer has is named from
// the pre-image.
#[test]
fn s6_1_removed_named_from_the_pre_image() {
    let tree = Tree::new("removed", &[("a.cpp", "int gone = 1;\nint kept = 1;\n")]);
    write(&tree.post.join("a.cpp"), "int kept = 1;\n");
    let o = tree.observer();
    tree.map(&o);
    let v = tree.verify(&o);
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch);
    // `kept` is unchanged; any other finding is not a removal.
    let removed: Vec<&str> = verdict
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::Removed)
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(removed, ["gone"], "{:?}", verdict.findings);
    assert_eq!(counter(&v, "verify.findings.removed"), Some(1));
}

// §6: `limit` keeps the first findings; `total` and the counters count
// them all.
#[test]
fn s6_limit() {
    let pre = "int a = 1;\nint b = 1;\nint c = 1;\nint d = 1;\nint e = 1;\n";
    let tree = Tree::new("limit", &[("a.cpp", pre)]);
    write(&tree.post.join("a.cpp"), &pre.replace('1', "2"));
    let o = tree.observer();
    tree.map(&o);
    let v = tree.verify_with(&o, &tree.params_with(2, 16)).unwrap();
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(
        (verdict.kind, verdict.total, verdict.findings.len()),
        (VerdictKind::Mismatch, 5, 2)
    );
    assert_eq!(counter(&v, "verify.findings"), Some(5));
    assert_eq!(counter(&v, "verify.findings.changed"), Some(5));
    check_post_shard(&v);
    let v = tree.verify_with(&o, &tree.params_with(0, 16)).unwrap();
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(
        (verdict.kind, verdict.total, verdict.findings.len()),
        (VerdictKind::Mismatch, 5, 0)
    );
}

// §2.2, §7.2: a declared changed key exempts its finding, and is counted
// in `verify.exemptions.used`.
#[test]
fn s7_2_exemptions_used() {
    let tree = Tree::new("exempt", &[("a.cpp", "int a = 1;\nint b = 1;\n")]);
    write(&tree.post.join("a.cpp"), "int a = 2;\nint b = 1;\n");
    let o = tree.observer();
    tree.map(&o);
    let v = tree.verify(&o);
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!((verdict.kind, verdict.total), (VerdictKind::Mismatch, 1));
    let key = verdict.findings[0].key.unwrap();
    let declared = Declared::new(Vec::new(), vec![key], Vec::new(), Vec::new()).unwrap();
    let v = tree.verify_with(&o, &tree.params(declared)).unwrap();
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Verified);
    assert_eq!(verdict.used, [key]);
    assert_eq!(counter(&v, "verify.exemptions.used"), Some(1));
    assert_eq!(counter(&v, "verify.reparsed"), Some(1));
    check_post_shard(&v);
}

// §5.2 step 1: a post-image that does not parse gives the parse task's
// shard: no digests, no verdict (`not_parsed`), whatever the pre shard.
#[test]
fn s5_2_post_image_not_parsed() {
    let tree = Tree::new("noparse", &[("a.cpp", "int a = 1;\n")]);
    write(&tree.post.join("a.cpp"), "int a = ;\n");
    let o = tree.observer();
    // No map shard yet: `not_parsed`, not P1.
    let v = tree.verify(&o);
    assert_eq!(v.outcome.status, Status::Diagnosed);
    assert!(v.verdict.is_none() && v.digests.is_none());
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(v.outcome.status, Status::Diagnosed);
    assert!(v.verdict.is_none() && v.digests.is_none());
    assert!(v.outcome.message.contains("post-tree/a.cpp"), "{}", v.outcome.message);
}

// §5.3 P1.
#[test]
fn p1_no_map_shard() {
    let tree = Tree::new("p1", &[("a.cpp", "int a = 1;\n")]);
    let o = tree.observer();
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    assert_eq!(reason(&v), "pre-image: no map shard");
    assert_eq!(v.verdict.as_ref().unwrap().pre, Digest([0; 32]));
    check_post_shard(&v);
}

// §5.3 P2: `diagnosed` from a real parse of a broken subject; `rejected`
// and `failed` by editing the store.
#[test]
fn p2_map_shard_not_ok() {
    let tree = Tree::new("p2", &[("a.cpp", "int a = ;\n")]);
    write(&tree.post.join("a.cpp"), "int a = 1;\n");
    let o = tree.observer();
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Diagnosed);
    let (_, id) = tree.stored_map(&o);
    let v = tree.verify(&o);
    assert_eq!(reason(&v), "pre-image: the map shard is diagnosed");
    assert_eq!(v.verdict.as_ref().unwrap().pre, id);
    check_post_shard(&v);

    let mut rejected = m.clone();
    rejected.outcome.status = Status::Rejected;
    let id = tree.put_map(&o, &rejected);
    let v = tree.verify(&o);
    assert_eq!(reason(&v), "pre-image: the map shard is rejected");
    assert_eq!(v.verdict.as_ref().unwrap().pre, id);

    let mut failed = m;
    failed.outcome.status = Status::Failed;
    failed.inputs = None;
    failed.negatives = None;
    failed.found = None;
    failed.counters.clear();
    tree.put_map(&o, &failed);
    let v = tree.verify(&o);
    assert_eq!(reason(&v), "pre-image: the map shard is failed");
}

// §5.3 P3, by editing the store.
#[test]
fn p3_map_shard_without_digests() {
    let tree = Tree::new("p3", &[("a.cpp", "int a = 1;\n")]);
    let o = tree.observer();
    let mut m = tree.map(&o);
    m.digests = None;
    m.names = None;
    let id = tree.put_map(&o, &m);
    let v = tree.verify(&o);
    assert_eq!(reason(&v), "pre-image: the map shard has no digests");
    assert_eq!(v.verdict.as_ref().unwrap().pre, id);
    check_post_shard(&v);
}

// Step 0: a stored map shard that is not valid, or is another
// observer's, fails the job; no verdict is made from it. (This is also
// why guard C cannot be reached through the store: a `tu` that is not
// the digest of its groups is refused by the shard's decoder.)
#[test]
fn s5_2_pre_shard_altered_fails_the_job() {
    let tree = Tree::new("altered", &[("a.cpp", "int a = 1;\n")]);
    let o = tree.observer();
    let m = tree.map(&o);
    let path = tree.store.shard_path(&Digest([7; 32]), Phase::Map, 0, &o.id);
    let mut bad = m.clone();
    bad.digests.as_mut().unwrap().tu = Digest([9; 32]);
    assert!(bad.validate().is_err());
    let mut bytes = m.to_bytes();
    let last = bytes.len() - 40;
    bytes[last] ^= 1;
    std::fs::write(&path, &bytes).unwrap();
    let e = tree.verify_with(&o, &tree.params(Declared::none())).unwrap_err();
    assert!(e.contains("is not a valid shard"), "{e}");

    let other = tree.observer_of("a.cpp", &["-DX"]);
    let mut theirs = tree.map(&other);
    theirs.round = 0;
    std::fs::write(&path, theirs.to_bytes()).unwrap();
    let e = tree.verify_with(&o, &tree.params(Declared::none())).unwrap_err();
    assert!(e.contains(&format!("is for observer {}", other.id)), "{e}");

    // Ours, but of another round or phase, at the path of round 0.
    let mut round = m.clone();
    round.round = 3;
    std::fs::write(&path, round.to_bytes()).unwrap();
    let e = tree.verify_with(&o, &tree.params(Declared::none())).unwrap_err();
    assert!(e.contains(&format!("is for observer {} Map round 3", o.id)), "{e}");
    let mut phase = m;
    phase.phase = Phase::Verify;
    phase.negatives = None;
    phase.found = None;
    std::fs::write(&path, phase.to_bytes()).unwrap();
    let e = tree.verify_with(&o, &tree.params(Declared::none())).unwrap_err();
    assert!(e.contains(&format!("is for observer {} Verify round 0", o.id)), "{e}");
}

// §5.3 G1: the post-image read a file of the subject by an absolute path.
#[test]
fn g1_absolute_include() {
    let tree = Tree::new("g1abs", &[("a.cpp", "#include \"h.h\"\n"), ("h.h", "int a = 1;\n")]);
    let h = tree.path("h.h");
    write(&tree.post.join("a.cpp"), &format!("#include \"{h}\"\n"));
    let o = tree.observer();
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(reason(&v), format!("post-image: read {h}, a file of the subject"));
    check_post_shard(&v);
}

/// §9.1: an `ok` shard of a job under a rule table that is not empty has
/// the job's `binding` and a `rule_use` of the table's `rules_id`.
fn check_sections_under_rules(v: &Shard, params: &Params) {
    assert_eq!(v.outcome.status, Status::Ok);
    let want = slip_model::Binding { overlay: None, declared: params.declared_id, pre: params.pre };
    assert_eq!(v.binding, Some(want));
    assert_eq!(v.rule_use.as_ref().map(|u| u.rules), Some(params.declared.rules_id()));
}

// §5.3 G1 and §9.1 (WP-121, review F2): an image guard's `unverifiable`
// shard under a rule table that is not empty is an `ok` shard: it has
// `binding` and `rule_use`.
#[test]
fn g1_under_rules_keeps_the_sections() {
    let tree = Tree::new("g1rules", &[("a.cpp", "#include \"h.h\"\n"), ("h.h", "int a = 1;\n")]);
    let h = tree.path("h.h");
    write(&tree.post.join("a.cpp"), &format!("#include \"{h}\"\n"));
    let o = tree.observer();
    tree.map(&o);
    let params = tree.params(declared_of(&tree, rename_ns("fresh", "old"), &[]));
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(reason(&v), format!("post-image: read {h}, a file of the subject"));
    check_sections_under_rules(&v, &params);
}

// §5.3 G1: through an absolute include directory into the subject that
// does not spell the subject root, in a word the rewrite does not resolve
// (`-Wp,`), so the post command keeps it.
#[test]
fn g1_absolute_include_directory() {
    let tree = Tree::new("g1absi", &[("a.cpp", "#include \"h.h\"\n"), ("inc/h.h", "int a = 1;\n")]);
    let dir = format!("-Wp,-I{}/./s/inc", tree.base.to_str().unwrap());
    let o = tree.observer_of("a.cpp", &[&dir]);
    tree.map(&o);
    let v = tree.verify(&o);
    let h = tree.path("inc/h.h");
    assert_eq!(reason(&v), format!("post-image: read {h}, a file of the subject"));
}

// §5.3 G1: through an include directory relative to the post root, in a
// word the rewrite does not resolve (`-Wp,`).
#[test]
fn g1_relative_include_directory() {
    let tree = Tree::new("g1rel", &[("a.cpp", "#include \"h.h\"\n"), ("inc/h.h", "int a = 1;\n")]);
    let o = tree.observer_of("a.cpp", &["-Wp,-I../s/inc"]);
    tree.map(&o);
    let v = tree.verify(&o);
    let h = tree.path("inc/h.h");
    assert_eq!(reason(&v), format!("post-image: read {h}, a file of the subject"));
}

// §5.3 G1: through a symbolic link in the post tree to the subject;
// inputs are real paths.
#[test]
fn g1_symlink() {
    let tree =
        Tree::new("g1link", &[("a.cpp", "#include \"inc/h.h\"\n"), ("inc/h.h", "int a = 1;\n")]);
    std::fs::remove_dir_all(tree.post.join("inc")).unwrap();
    std::os::unix::fs::symlink(tree.subject.join("inc"), tree.post.join("inc")).unwrap();
    let o = tree.observer();
    tree.map(&o);
    let v = tree.verify(&o);
    let h = tree.path("inc/h.h");
    assert_eq!(reason(&v), format!("post-image: read {h}, a file of the subject"));
}

// §5.3 G1 with the identity image: no subject root, it holds; the
// subject is compared with itself.
#[test]
fn g1_identity_image() {
    let tree = Tree::new("g1id", &[("a.cpp", "#include \"h.h\"\n"), ("h.h", "int a = 1;\n")]);
    let o = tree.observer();
    tree.map(&o);
    let params = Params { image: Image::identity(), ..tree.params(Declared::none()) };
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(kind(&v), VerdictKind::Verified);
    assert!(v.inputs.as_ref().unwrap().iter().any(|f| f.path == bytes(&tree.subject.join("h.h"))));
}

// §5.3 R1: the subject no longer parses at step 4.
#[test]
fn r1_pre_image_no_longer_parses() {
    let tree = Tree::new("r1", &[("a.cpp", "int a = 1;\n")]);
    write(&tree.post.join("a.cpp"), "int a = 2;\n");
    let o = tree.observer();
    tree.map(&o);
    write(&tree.subject.join("a.cpp"), "int a = ;\n");
    let broken = MapTask::new().run(&tree.job(&o, Phase::Map, 5)).unwrap();
    assert_eq!(broken.outcome.status, Status::Diagnosed);
    let v = tree.verify(&o);
    assert_eq!(
        reason(&v),
        format!("pre-image: no longer parses (diagnosed): {}", broken.outcome.message)
    );
    assert_eq!(counter(&v, "verify.reparsed"), Some(1));
    check_post_shard(&v);
}

// §5.3 G2: a header of the subject edited after the map phase, with the
// identity image ("the tree now" against "the tree as planned") and with
// a post tree.
#[test]
fn g2_header_edited() {
    let tree =
        Tree::new("g2", &[("a.cpp", "#include \"h.h\"\nint b = a;\n"), ("h.h", "int a = 1;\n")]);
    let o = tree.observer();
    tree.map(&o);
    write(&tree.subject.join("h.h"), "int a = 2;\n");
    let expect = format!("pre-image: {} changed since the map phase", tree.path("h.h"));
    let params = Params { image: Image::identity(), ..tree.params(Declared::none()) };
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!((kind(&v), reason(&v)), (VerdictKind::Unverifiable, expect.as_str()));
    check_post_shard(&v);
    write(&tree.post.join("h.h"), "int a = 3;\n");
    let v = tree.verify(&o);
    assert_eq!(reason(&v), expect);
}

// §5.3 G2: a file in one list only, after every file in both (path
// order): a header the subject's `__has_include` finds only after the
// map phase, and one it found then that is gone.
#[test]
fn g2_header_added_and_removed() {
    let main = "#if __has_include(\"zz.h\")\n#include \"zz.h\"\n#endif\nint a = 1;\n";
    for added in [true, false] {
        let tree = Tree::new("g2zz", &[("a.cpp", main)]);
        write(&tree.post.join("a.cpp"), "int a = 2;\n");
        if !added {
            write(&tree.subject.join("zz.h"), "int z = 1;\n");
        }
        let o = tree.observer();
        tree.map(&o);
        if added {
            write(&tree.subject.join("zz.h"), "int z = 1;\n");
        } else {
            std::fs::remove_file(tree.subject.join("zz.h")).unwrap();
        }
        let v = tree.verify(&o);
        let expect = format!("pre-image: {} changed since the map phase", tree.path("zz.h"));
        assert_eq!(reason(&v), expect, "added {added}");
    }
}

// §5.3 G2's note: a subject edited after the map phase without a change
// of digest is verified at the sums; G2 is not reached.
#[test]
fn g2_not_reached_at_the_sums() {
    let tree = Tree::new("g2sums", &[("a.cpp", "#include \"h.h\"\n"), ("h.h", "int a = 1;\n")]);
    let o = tree.observer();
    tree.map(&o);
    write(&tree.subject.join("h.h"), "// a comment\nint a = 1;\n");
    let params = Params { image: Image::identity(), ..tree.params(Declared::none()) };
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(kind(&v), VerdictKind::Verified);
}

// WP-483. Require a real populated entry before changing a single input.
// A guard that always misses cannot establish the positive control alone,
// so the unit tests also observe the cached walk and the front-end count.
fn pre_entries(tree: &Tree) -> usize {
    std::fs::read_dir(tree.store.enable_verify_pre().unwrap()).map_or(0, Iterator::count)
}

fn warm_pre(tree: &Tree, o: &Observer, params: &Params) -> Shard {
    // Supply the same checked hint as a migration pool. The executable
    // remains the running test program for the lifetime of these jobs.
    #[cfg(target_os = "linux")]
    {
        use slip_exec::worker::ImageIdentity;
        use std::os::unix::fs::MetadataExt;
        use std::sync::OnceLock;
        static HINT: OnceLock<ImageIdentity> = OnceLock::new();
        let hint = HINT.get_or_init(|| {
            let meta = std::fs::metadata("/proc/self/exe").unwrap();
            let digest =
                slip_model::hash::content_digest(&std::fs::read("/proc/self/exe").unwrap());
            ImageIdentity { dev: meta.dev(), ino: meta.ino(), digest }
        });
        PhaseTask::new(64, 16).coordinator_image(*hint);
    }
    tree.store.enable_verify_pre().unwrap();
    tree.map(o);
    let cold = tree.verify_with(o, params).unwrap();
    assert_eq!(kind(&cold), VerdictKind::Mismatch, "{}", reason(&cold));
    assert_eq!(counter(&cold, "verify.reparsed"), Some(1));
    assert_eq!(pre_entries(tree), usize::from(cfg!(target_os = "linux")));
    assert_eq!(tree.verify_with(o, params).unwrap().to_bytes(), cold.to_bytes());
    cold
}

#[test]
fn wp483_same_size_pre_edit_invalidates_the_warm_unit() {
    let tree = Tree::new("warm-edit", &[("a.cpp", "#include \"h.h\"\n"), ("h.h", "int a = 1;\n")]);
    write(&tree.post.join("h.h"), "int a = 2;\n");
    let o = tree.observer();
    warm_pre(&tree, &o, &tree.params(Declared::none()));
    write(&tree.subject.join("h.h"), "int a = 2;\n");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    assert_eq!(reason(&v), changed(&tree.subject.join("h.h")));
}

// An identity image skips the ordinary post guards N1 and N2. The
// namespace rule forces comparison even before any lookup changes.
fn wp483_identity(tree: &Tree) -> Params {
    Params {
        image: Image::identity(),
        ..tree.params(declared_of(tree, rename_ns("fresh", "old"), &[]))
    }
}

#[test]
fn wp483_missed_include_now_present_invalidates_the_warm_unit() {
    let source = "#if __has_include(\"late.h\")\n#include \"late.h\"\n#endif\nnamespace fresh { int a = 1; }\n";
    let tree = Tree::new("warm-miss", &[("a.cpp", source)]);
    let o = tree.observer();
    let params = wp483_identity(&tree);
    warm_pre(&tree, &o, &params);
    write(&tree.subject.join("late.h"), "int newly_here;\n");
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    assert_eq!(reason(&v), changed(&tree.subject.join("late.h")));
}

#[test]
fn wp483_redirected_lookup_to_identical_bytes_invalidates_the_warm_unit() {
    let source = "#include \"which.h\"\nnamespace fresh { int a = 1; }\n";
    let tree =
        Tree::new("warm-hit", &[("a.cpp", source), ("b.h", "int b;\n"), ("c.h", "int b;\n")]);
    let alias = tree.subject.join("which.h");
    std::os::unix::fs::symlink("b.h", &alias).unwrap();
    let o = tree.observer();
    let params = wp483_identity(&tree);
    warm_pre(&tree, &o, &params);
    std::fs::remove_file(&alias).unwrap();
    std::os::unix::fs::symlink("c.h", &alias).unwrap();
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    assert_eq!(reason(&v), changed(&tree.subject.join("b.h")));
}

#[test]
fn wp483_changed_command_uses_its_own_pre_unit() {
    let tree = Tree::new("warm-command", &[("a.cpp", "int a = VALUE;\n")]);
    write(&tree.post.join("a.cpp"), "int a = 2;\n");
    let first = tree.observer_of("a.cpp", &["-DVALUE=1"]);
    let second = tree.observer_of("a.cpp", &["-DVALUE=3"]);
    let a = warm_pre(&tree, &first, &tree.params(Declared::none()));
    tree.map(&second);
    let b = tree.verify(&second);
    assert_eq!(kind(&b), VerdictKind::Mismatch, "{}", reason(&b));
    assert_eq!(pre_entries(&tree), if cfg!(target_os = "linux") { 2 } else { 0 });
    let pre = |v: &Shard| v.verdict.as_ref().unwrap().findings[0].pre.unwrap();
    assert_ne!(pre(&a), pre(&b));
}

#[test]
fn wp483_changed_rules_use_their_own_pre_unit() {
    let tree = Tree::new("warm-rule", &[("a.cpp", RELOCATE_PRE)]);
    write(&tree.post.join("a.cpp"), &RELOCATE_POST.replace("return 1", "return 2"));
    let o = tree.observer();
    let params = |to| tree.params(declared_of(&tree, rename_ns("fresh", to), &[]));
    let a = warm_pre(&tree, &o, &params("old"));
    let b = tree.verify_with(&o, &params("other")).unwrap();
    assert_eq!(kind(&b), VerdictKind::Mismatch, "{}", reason(&b));
    assert_eq!(pre_entries(&tree), if cfg!(target_os = "linux") { 2 } else { 0 });
    assert_ne!(a.verdict.unwrap().findings, b.verdict.unwrap().findings);
}

// §5.3 R2, by editing the store: a stored group sum (and so `tu`) that a
// parse of the same inputs does not give. A front end that is a function
// of its inputs never gives this from real parses alone.
#[test]
fn r2_digests_not_those_of_the_map_shard() {
    let tree = Tree::new("r2", &[("a.cpp", "int a = 1;\n")]);
    let o = tree.observer();
    let mut m = tree.map(&o);
    let d = m.digests.as_mut().unwrap();
    d.groups[0].digest = Digest([5; 32]);
    d.tu = tu_digest(&d.groups);
    tree.put_map(&o, &m);
    let v = tree.verify(&o);
    let of = |digest| format!("{digest} (1 units, 0 indeterminate)");
    let sound = tree.map(&o).digests.unwrap().groups[0].digest;
    let said = format!(
        "pre-image: its digests are not those of the map shard (first: declared {file}; \
         1 differ)\ndeclared {file}: {} in the map shard, {} in this job",
        of(Digest([5; 32])),
        of(sound),
        file = tree.subject.join("a.cpp").display()
    );
    assert_eq!(reason(&v), said);
    assert_eq!(counter(&v, "verify.reparsed"), Some(1));
    check_post_shard(&v);
}

// R2 of a store that an older binary wrote (WP-611): the initialiser of a
// variable that is written in source and has no pattern came into its
// `definition`. The scheme tells such a store apart; under one scheme R2 does,
// as here. The digests differ in that unit and in nothing else: they are those
// of the same file with another initialiser.
#[test]
fn r2_digests_that_differ_in_a_definition() {
    let file = |init| {
        format!(
            "template<class T> struct P {{ template<class U, int n> struct B {{ }}; }};\n\
             template<> template<class U> struct P<long>::B<U*, 3> {{ \
             static inline int w = {init}; }};\n"
        )
    };
    let [tree, other] = ["7", "9"]
        .map(|init| Tree::new(&format!("r2-definition-{init}"), &[("a.cpp", &file(init))]));
    let observer = tree.observer();
    let (mut map, newer) = (tree.map(&observer), other.map(&other.observer()));
    assert_eq!(kind(&tree.verify(&observer)), VerdictKind::Verified);
    let groups = |shard: &Shard| shard.digests.as_ref().unwrap().groups.clone();
    let (left, right) = (groups(&map), groups(&newer));
    assert_eq!(left.len(), right.len());
    let differ = left.iter().zip(&right).filter(|(a, b)| a.digest != b.digest).count();
    assert_eq!(differ, 1, "the group of the variable's definition");
    map.digests = newer.digests.map(|mut digests| {
        // The names of the groups are those of this tree.
        for (group, of) in digests.groups.iter_mut().zip(&left) {
            group.file.clone_from(&of.file);
        }
        digests.tu = tu_digest(&digests.groups);
        digests
    });
    tree.put_map(&observer, &map);
    let v = tree.verify(&observer);
    let first = "pre-image: its digests are not those of the map shard (first: ";
    let said: Vec<_> = reason(&v).lines().collect();
    assert!(said[0].starts_with(first) && said[0].ends_with("; 1 differ)"), "{said:?}");
    assert_eq!(said.len(), 2, "{said:?}");
    check_post_shard(&v);
}

// §5.3 G3, from real parses: a header of the post tree replaced, again
// and again, by a writer outside the job. Each attempt is a mismatch
// (the same post-image at both checks) or G3 (another one at step 6);
// never `verified`. G3 has to be seen within the attempts. In the second
// case the two contents differ in a space only: the `tu` digest is the
// same and the `inputs` are not, which G3 refuses too (WP-052's reading,
// spec/landed/verify/WP-052.md).
#[test]
fn g3_post_image_changed_during_the_job() {
    for (case, one, two) in
        [("tu", "int a = 1;\n", "int a = 2;\n"), ("inputs", "int a = 1;\n", "int a = 1; \n")]
    {
        g3_case(case, one, two, false);
    }
}

// §5.3 G3 and §9.1 (WP-121, review F2): under a rule table that is not
// empty, the `unverifiable` shard of G3 is an `ok` shard: it has
// `binding` and `rule_use` (step 1's, under the table's `rules_id`).
#[test]
fn g3_under_rules_keeps_the_sections() {
    g3_case("rules", "int a = 1;\n", "int a = 2;\n", true);
}

fn g3_case(case: &str, one: &'static str, two: &'static str, under_rules: bool) {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    let tree = Tree::new(&format!("g3-{case}"), &[("a.cpp", "int a = 0;\nint b = 0;\n")]);
    write(&tree.post.join("a.cpp"), "#include \"f.h\"\nint b = 1;\n");
    write(&tree.post.join("f.h"), one);
    let o = tree.observer();
    tree.map(&o);
    let stop = Arc::new(AtomicBool::new(false));
    let (dir, target, flag) = (tree.base.to_path_buf(), tree.post.join("f.h"), stop.clone());
    let writer = std::thread::spawn(move || {
        let mut n = 0u64;
        while !flag.load(Ordering::SeqCst) {
            n += 1;
            let tmp = dir.join("f.h.tmp");
            std::fs::write(&tmp, if n.is_multiple_of(2) { one } else { two }).unwrap();
            std::fs::rename(&tmp, &target).unwrap();
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
    });
    let params = if under_rules {
        tree.params(declared_of(&tree, rename_ns("fresh", "old"), &[]))
    } else {
        tree.params(Declared::none())
    };
    let mut seen = None;
    for attempt in 0..200 {
        let v = tree.verify_with(&o, &params).unwrap();
        assert_ne!(kind(&v), VerdictKind::Verified, "{case}");
        if kind(&v) == VerdictKind::Unverifiable {
            assert_eq!(reason(&v), "post-image: changed during the job", "{case}");
            if under_rules {
                check_sections_under_rules(&v, &params);
            }
            assert_eq!(counter(&v, "verify.reparsed"), Some(1));
            check_post_shard(&v);
            seen = Some(attempt);
            break;
        }
        assert_eq!(kind(&v), VerdictKind::Mismatch, "{case}");
    }
    stop.store(true, Ordering::SeqCst);
    writer.join().unwrap();
    assert!(seen.is_some(), "{case}: G3 never seen");
}

// The worker (`spec/exec.md` §8.4): `PhaseTask` by the job's phase;
// a verify job's params from `job.post` and the store.
#[test]
fn worker_phase_task() {
    let tree = Tree::new("worker", &[("a.cpp", OVERLOAD_PRE)]);
    write(&tree.post.join("a.cpp"), OVERLOAD_POST);
    let o = tree.observer();
    let mut task = PhaseTask::new(1, 0);
    let map = tree.job(&o, Phase::Map, 0);
    let shard = task.run(&map).unwrap();
    assert!(shard.verdict.is_none());
    tree.store.publish_shard(&map.plan, Phase::Map, 0, &o.id, &shard.to_bytes()).unwrap();
    let declared = Declared::none().to_bytes();
    let declared_id = tree.store.publish_declared(&declared).unwrap();
    let post = Post { pre: 0, declared: declared_id, image: tree.image().to_post() };
    let mut job = tree.job(&o, Phase::Verify, 1);

    // Jobs that do not fit their phase.
    assert_eq!(task.run(&job).unwrap_err(), "a verify job without a post");
    let mut with_transform = job.clone();
    with_transform.post = Some(post.clone());
    with_transform.transform = Some(Digest([1; 32]));
    assert_eq!(task.run(&with_transform).unwrap_err(), "a verify job with a transform");
    let mut map_with_post = map.clone();
    map_with_post.post = Some(post.clone());
    assert_eq!(task.run(&map_with_post).unwrap_err(), "a map job with a post");

    // The declared changes: missing, not a DECL, another id.
    let missing = Post { declared: Digest([3; 32]), ..post.clone() };
    job.post = Some(missing);
    let e = task.run(&job).unwrap_err();
    assert!(
        e.starts_with(&format!("the declared changes {} are not in the store", Digest([3; 32]))),
        "{e}"
    );
    let other = Digest([4; 32]);
    std::fs::write(tree.store.declared_path(&other), shard.to_bytes()).unwrap();
    job.post = Some(Post { declared: other, ..post.clone() });
    let e = task.run(&job).unwrap_err();
    assert!(e.contains("is not a valid DECL file"), "{e}");
    std::fs::write(tree.store.declared_path(&other), &declared).unwrap();
    let e = task.run(&job).unwrap_err();
    assert!(e.ends_with(&format!("has the content id {declared_id}, not {other}")), "{e}");

    // The overlay image (WP-074): one that is not in the store fails the
    // job.
    job.post = Some(Post { image: PostImage::Overlay(Digest([2; 32])), ..post.clone() });
    let e = task.run(&job).unwrap_err();
    assert!(e.starts_with(&format!("the overlay {} is not in the store", Digest([2; 32]))), "{e}");

    // A good job: the worker's `--findings 1 --locate 0`.
    job.post = Some(post.clone());
    let v = task.run(&job).unwrap();
    v.validate().unwrap();
    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Mismatch);
    assert!(verdict.findings.len() <= 1 && verdict.findings.iter().all(|f| f.name.is_empty()));
    assert_eq!(counter(&v, "verify.reparsed"), Some(1));
    // Again, with the params kept; with another pre round; with another
    // image (the identity: the subject against itself), not the kept one.
    assert_eq!(task.run(&job).unwrap(), v);
    job.post = Some(Post { pre: 9, ..post.clone() });
    assert_eq!(reason(&task.run(&job).unwrap()), "pre-image: no map shard");
    job.post = Some(Post { image: Image::identity().to_post(), ..post });
    assert_eq!(kind(&task.run(&job).unwrap()), VerdictKind::Verified);
}

// The worker (`spec/exec.md` §8.4, `spec/verify.md` §9.1; WP-121, review
// F1): under a `DECL` container with a rule, the shard's `binding` is
// made from the job's `post`: `declared` its content id, `pre` its round.
#[test]
fn worker_binding_from_the_post() {
    let tree = Tree::new("worker-rules", &[("a.cpp", RELOCATE_PRE)]);
    write(&tree.post.join("a.cpp"), RELOCATE_POST);
    let o = tree.observer();
    let mut task = PhaseTask::new(64, 0);
    let map = tree.job(&o, Phase::Map, 0);
    let shard = task.run(&map).unwrap();
    tree.store.publish_shard(&map.plan, Phase::Map, 0, &o.id, &shard.to_bytes()).unwrap();
    let declared = declared_of(&tree, rename_ns("fresh", "old"), &[]);
    let declared_id = tree.store.publish_declared(&declared.to_bytes()).unwrap();
    let post = Post { pre: 0, declared: declared_id, image: tree.image().to_post() };
    let mut job = tree.job(&o, Phase::Verify, 1);
    for pre in [0, 9] {
        job.post = Some(Post { pre, ..post.clone() });
        let v = task.run(&job).unwrap();
        v.validate().unwrap();
        let want = if pre == 0 { VerdictKind::Verified } else { VerdictKind::Unverifiable };
        assert_eq!(kind(&v), want, "{}", reason(&v));
        let binding = slip_model::Binding { overlay: None, declared: declared_id, pre };
        assert_eq!(v.binding, Some(binding));
        assert_eq!(v.rule_use.as_ref().map(|u| u.rules), Some(declared.rules_id()));
    }
}

// §5.2: `verify` itself refuses a job of phase map and one with a
// transform.
#[test]
fn s5_2_verify_refuses_other_jobs() {
    let tree = Tree::new("refuse", &[("a.cpp", "int a = 1;\n")]);
    let o = tree.observer();
    let params = tree.params(Declared::none());
    let job = tree.job(&o, Phase::Map, 1);
    assert_eq!(
        verify(&tree.store, &job, &params).unwrap_err(),
        "the verify task runs phase verify only; the job is of phase map"
    );
    let mut job = tree.job(&o, Phase::Verify, 1);
    job.transform = Some(Digest([1; 32]));
    assert_eq!(verify(&tree.store, &job, &params).unwrap_err(), "a verify job with a transform");
}

/// The wrong-`verified` sweep: small trees, and single-token edits of
/// each. `(tree, pre text, from, to)`: the post-image is the pre text with
/// the first `from` replaced by `to`.
const SWEEP: &[(&str, &str, &str, &str)] = &[
    ("calls", CALLS, "g(1)", "g(2)"),
    ("calls", CALLS, "g(1)", "g(1L)"),
    ("calls", CALLS, "return g(1)", "return n::g(1)"),
    ("calls", CALLS, "a = 3", "a = 4"),
    ("calls", CALLS, "int f()", "long f()"),
    ("calls", CALLS, "k()", "k(3)"),
    ("struct", STRUCT, "a = 1", "a = 2"),
    ("struct", STRUCT, "short b", "long b"),
    ("struct", STRUCT, "return a;", "return b;"),
    ("struct", STRUCT, "S s", "const S s"),
    ("templates", TEMPLATES, "id(1)", "id(2)"),
    ("templates", TEMPLATES, "id(1)", "id(1L)"),
    ("templates", TEMPLATES, "T t;", "T t; int u;"),
    ("adl", ADL, "h(2)", "h(3)"),
    ("adl", ADL, "return h(x)", "return ::h(x)"),
    ("adl", ADL, "return h(x)", "return a::h(x)"),
    ("adl", ADL, "+ r(x)", "+ a::r(x)"),
    ("adl", ADL, "+ q(y)", "+ ::q(y)"),
    ("struct", STRUCT, "use(S s)", "use(::S s)"),
    ("adl", ADL, "struct X {}", "struct X { int q; }"),
    ("adl", ADL, "int h(long)", "int h(int)"),
    ("constants", CONSTANTS, "k = 3", "k = 4"),
    ("constants", CONSTANTS, "k + e1", "k + e0"),
    ("constants", CONSTANTS, "e1 }", "e1, e2 }"),
    ("constants", CONSTANTS, "unsigned char", "signed char"),
    ("macros", MACROS, "V 1", "V 2"),
    ("macros", MACROS, "W(x) x", "W(x) (x + 1)"),
    ("header", "#include \"h.h\"\nint f() { return q(1); }\n", "q(1)", "q(1.0)"),
];

const CALLS: &str = "int g(int);\nint g(long);\nnamespace n { int g(int); }\n\
int k(int a = 3);\nint f() { return g(1) + k(); }\n";
const STRUCT: &str = "struct S { int a = 1; short b; int m() const { return a; } };\n\
int use(S s) { return s.m() + s.b; }\n";
const TEMPLATES: &str = "template <class T> T id(T t) { return t; }\n\
template <class T> struct B { T t; };\nint f() { return id(1); }\n";
const ADL: &str = "namespace a { struct X {}; int h(X); template <class T> int r(T);\n\
struct Y { operator long() const { return 0; } }; int q(Y); }\n\
int h(a::X, long);\nint h(long);\nint r(a::X);\nint q(long);\n\
int f() { a::X x; a::Y y; return h(x) + h(2) + r(x) + q(y); }\n";
const CONSTANTS: &str = "enum E { e0, e1 };\nconstexpr int k = 3;\nunsigned char c = 200;\n\
int f() { return k + e1; }\n";
const MACROS: &str = "#define V 1\n#define W(x) x\nint f() { return W(V); }\n";

/// The edits of the sweep that verify, each argued from the standard.
///
/// - `h(x)` to `a::h(x)`: the unqualified call finds `::h(a::X, long)`
///   and `::h(long)` by ordinary lookup and `a::h(X)` by argument-dependent
///   lookup ([basic.lookup.argdep]); only `a::h(X)` is viable (one
///   argument, and no conversion from `a::X` to `long`), so it is called
///   ([over.match.viable]). `a::h` is looked up in `a`
///   ([basic.lookup.qual.general]) and finds `a::h(X)` alone. The same
///   function, the same argument and the same initialisation of its
///   parameter: only the written form of the callee differs (its
///   qualifier, `DeclRefExtra.qualifier`, and the call's `adl` bit,
///   `CallExpr.bits-adl`, both `out`). Every unit of the two images is
///   equal. Before WP-045 it was a mismatch for another reason: the
///   implicit constructors of `a::X` were indeterminate (`pending.demand`)
///   on both sides, with or without an edit; no unit differed then either.
/// - `use(S s)` to `use(::S s)`: `::S` is looked up in the global
///   namespace ([basic.lookup.qual.general]) and names the class `S` that
///   `S` names; the parameter type, and so the function's type
///   ([dcl.fct]), and its body are the same. Nothing that resolves
///   through the declaration changes.
///
/// Requalifications that change the meaning, and are a mismatch: `n::g(1)`
/// (another function); `a::r(x)` (the qualified name finds only the
/// template `a::r`, where the unqualified call chose the non-template
/// `::r(a::X)`, [over.match.best] p2.4); `::q(y)` (qualifying suppresses
/// argument-dependent lookup, [basic.lookup.argdep] p1, and with it the
/// better `a::q(Y)`: `::q(long)` through a user-defined conversion is
/// called instead). `h(x)` to `::h(x)` does not parse (no `::h` is
/// viable).
const SWEEP_VERIFIES: &[(&str, &str)] = &[("adl", "return h(x)"), ("struct", "use(S s)")];

/// The requalifications above that change the meaning: each must be a
/// mismatch (`(tree, to)`).
const SWEEP_MISMATCHES: &[(&str, &str)] =
    &[("calls", "return n::g(1)"), ("adl", "+ a::r(x)"), ("adl", "+ ::q(y)")];

#[test]
fn sweep_no_wrong_verified() {
    let mut verified = Vec::new();
    for &(name, pre, from, to) in SWEEP {
        assert!(pre.contains(from), "{name}: {from:?}");
        let post = pre.replacen(from, to, 1);
        let mut files = vec![("a.cpp", pre)];
        if name == "header" {
            files.push(("h.h", "int q(int);\nint q(double);\n"));
        }
        let tree = Tree::new(&format!("sweep-{name}"), &files);
        write(&tree.post.join("a.cpp"), &post);
        let o = tree.observer();
        let m = tree.map(&o);
        assert_eq!(m.outcome.status, Status::Ok, "{name}: {:?}", m.outcome);
        let v = tree.verify(&o);
        let got = v.verdict.as_ref().map(|v| (v.kind, v.reason.clone()));
        eprintln!("SWEEP {name} {from:?} -> {to:?}: {:?} {got:?}", v.outcome.status);
        if SWEEP_MISMATCHES.contains(&(name, to)) {
            assert_eq!(got.as_ref().map(|g| g.0), Some(VerdictKind::Mismatch), "{name}: {to:?}");
        }
        if got.as_ref().is_some_and(|(k, _)| *k == VerdictKind::Verified) {
            verified.push((name, from));
        }
    }
    assert_eq!(verified, SWEEP_VERIFIES, "edits that verify");
}

// §5.2 step 1 (A7): the post-image is digested under the declared rules.
// A renamed namespace under its rule is verified; without it, mismatch.
#[test]
fn s5_2_rules_applied_to_the_post_image() {
    let pre = "namespace old { int f() { return 1; } }\nint g() { return old::f(); }\n";
    let post = "namespace fresh { int f() { return 1; } }\nint g() { return fresh::f(); }\n";
    let tree = Tree::new("rules-post", &[("a.cpp", pre)]);
    write(&tree.post.join("a.cpp"), post);
    let o = tree.observer();
    tree.map(&o);
    let declared = Declared::new(vec![rename_ns("fresh", "old")], vec![], vec![], vec![]).unwrap();
    let declared = declared.with_files(Some(tree.files(&[])));
    let with = tree.verify_with(&o, &tree.params(declared.clone())).unwrap();
    assert_eq!(kind(&with), VerdictKind::Verified);
    assert_eq!(with.verdict.as_ref().unwrap().rules, declared.rules_id());
    assert_ne!(declared.rules_id(), declared.rules().id());
    assert_eq!(kind(&tree.verify(&o)), VerdictKind::Mismatch);
    // WP-110: the post walk takes the run's files. With `a.cpp` read-only
    // the namespace is a dependency entity, no rule maps it: mismatch.
    // Without files every file is read-only (knowing less never accepts
    // more): mismatch.
    let read_only = declared.clone().with_files(Some(tree.files(&["a.cpp"])));
    let v = tree.verify_with(&o, &tree.params(read_only)).unwrap();
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
    let v = tree.verify_with(&o, &tree.params(declared.with_files(None))).unwrap();
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
}

// §5.2 step 4 (B6): the pre-image is digested with no rules. Two
// namespaces swapped under rules and one real difference: one finding.
// Rules applied to the pre-image would swap it too (R2, or more findings).
#[test]
fn s5_2_pre_image_without_rules_at_step_4() {
    let pre = "namespace aa { int f() { return 1; } }\nnamespace bb { int h() { return 2; } }\n\
               int g() { return aa::f() + bb::h(); }\nint k() { return 1; }\n";
    let post = "namespace bb { int f() { return 1; } }\nnamespace aa { int h() { return 2; } }\n\
                int g() { return bb::f() + aa::h(); }\nint k() { return 2; }\n";
    let tree = Tree::new("rules-pre", &[("a.cpp", pre)]);
    write(&tree.post.join("a.cpp"), post);
    let o = tree.observer();
    tree.map(&o);
    let rules = RuleTable::new(vec![rename_ns("bb", "aa"), rename_ns("aa", "bb")]).unwrap();
    let declared = Declared::new(rules.rules().to_vec(), vec![], vec![], vec![]).unwrap();
    let declared = declared.with_files(Some(tree.files(&[])));
    let v = tree.verify_with(&o, &tree.params(declared)).unwrap();
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
    assert_eq!(v.verdict.as_ref().unwrap().total, 1);
}

// §5.1 (B4): `directory` is rewritten. An include directory relative to
// it, in a word the rewrite does not resolve (`-Wp,`), then names the
// post tree: the edited header is compared (with `directory` kept, the
// post parse would read the subject's, and G1 refuse).
#[test]
fn s5_1_directory_rewritten() {
    let tree = Tree::new(
        "dir",
        &[("a.cpp", "#include <h.h>\nint f() { return k; }\n"), ("inc/h.h", "const int k = 1;\n")],
    );
    write(&tree.post.join("inc/h.h"), "const int k = 2;\n");
    let o = tree.observer_of("a.cpp", &["-Wp,-Iinc"]);
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
}

// F1 (review): a failed `__has_include` into the subject through `-I`
// relative to a `directory` outside every root. The rewrite resolves the
// word to the post tree, where the edit added the header: mismatch, as the
// truth is.
#[test]
fn f1_failed_probe_into_the_subject() {
    let main =
        "#if __has_include(<x.h>)\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";
    let tree = Tree::new("f1", &[("a.cpp", main)]);
    std::fs::create_dir_all(tree.subject.join("inc")).unwrap();
    write(&tree.post.join("inc/x.h"), "\n");
    let o = tree.observer_in(&tree.base.join("build"), &["-I../s/inc".to_owned()]);
    let m = tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
    assert!(tree.truth_differs(&o, &m));
}

// F1b (review): the same word, shadowing: the edit adds `inc/x.h`, which in
// the post-image comes before `ext/x.h`.
#[test]
fn f1b_shadowing_header_added() {
    let tree = Tree::new("f1b", &[("a.cpp", "#include <x.h>\nint f() { return X; }\n")]);
    std::fs::create_dir_all(tree.subject.join("inc")).unwrap();
    write(&tree.base.join("ext/x.h"), "#define X 1\n");
    write(&tree.post.join("inc/x.h"), "#define X 2\n");
    let ext = arg("-I", &tree.base.join("ext"));
    let o = tree.observer_in(&tree.base.join("build"), &["-I../s/inc".to_owned(), ext]);
    let m = tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
    assert!(tree.truth_differs(&o, &m));
}

// §5.3 L1: F1 through a word the rewrite does not resolve (`-Wp,`): the
// failed probe looked in a directory of the subject; refused, naming it.
#[test]
fn l1_failed_probe_through_a_word_not_resolved() {
    let main =
        "#if __has_include(<x.h>)\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";
    let tree = Tree::new("l1-probe", &[("a.cpp", main)]);
    std::fs::create_dir_all(tree.subject.join("inc")).unwrap();
    write(&tree.post.join("inc/x.h"), "\n");
    let o = tree.observer_in(&tree.base.join("build"), &["-Wp,-I../s/inc".to_owned()]);
    tree.map(&o);
    let v = tree.verify(&o);
    let s = tree.subject.to_str().unwrap();
    assert_eq!(
        reason(&v),
        format!("post-image: searches ../s/inc: {s} is a directory of the subject")
    );
    check_post_shard(&v);
}

// §5.3 L1: a lookup that succeeded, after trying a place in the subject
// reached through a symbolic link of an include directory outside both
// roots (`a/sub` -> `s/x`). The list's directories are outside the
// subject; only the place tried shows it. The edit adds `x/q.h`, which in
// the post-image is found first.
#[test]
fn l1_successful_lookup_tried_the_subject() {
    let tree = Tree::new("l1-tried", &[("a.cpp", "#include <sub/q.h>\nint f() { return Q; }\n")]);
    std::fs::create_dir_all(tree.subject.join("x")).unwrap();
    std::fs::create_dir_all(tree.post.join("x")).unwrap();
    std::fs::create_dir_all(tree.base.join("a")).unwrap();
    std::os::unix::fs::symlink(tree.subject.join("x"), tree.base.join("a/sub")).unwrap();
    write(&tree.base.join("b/sub/q.h"), "#define Q 1\n");
    write(&tree.post.join("x/q.h"), "#define Q 2\n");
    let flags = [arg("-I", &tree.base.join("a")), arg("-I", &tree.base.join("b"))];
    let o = tree.observer_in(&tree.subject, &flags);
    let m = tree.map(&o);
    let v = tree.verify(&o);
    let a = tree.base.join("a");
    assert_eq!(
        reason(&v),
        format!(
            "post-image: looked for sub/q.h in {}: {} is a directory of the subject",
            a.display(),
            tree.subject.display()
        )
    );
    assert!(tree.truth_differs(&o, &m));
}

// §5.3 L1: a lookup from a header outside both roots (`ext/e.h`) into the
// subject by a relative name; the search list is outside the subject, the
// includer's directory is where the name is looked for.
#[test]
fn l1_lookup_from_a_file_outside_both_roots() {
    let main = "#include <e.h>\nint f() { return E; }\n";
    let tree = Tree::new("l1-outside", &[("a.cpp", main)]);
    std::fs::create_dir_all(tree.subject.join("inc")).unwrap();
    write(
        &tree.base.join("ext/e.h"),
        "#if __has_include(\"../s/inc/z.h\")\n#define E 2\n#else\n#define E 1\n#endif\n",
    );
    write(&tree.post.join("inc/z.h"), "\n");
    let ext = tree.base.join("ext");
    let o = tree.observer_in(&tree.subject, &[arg("-I", &ext)]);
    let m = tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(
        reason(&v),
        format!(
            "post-image: looked for ../s/inc/z.h in {}: {} is a directory of the subject",
            ext.display(),
            tree.subject.display()
        )
    );
    assert!(tree.truth_differs(&o, &m));
}

// §5.3 L1: the includer's directory, on its own. The probe is in
// `ext/sub/y.h`; `ext/sub` is not in the search list, and the name from
// `ext` (the list) is outside both roots: only the includer's directory
// reaches the subject.
#[test]
fn l1_includer_directory_only() {
    let main = "#include <e.h>\nint f() { return E; }\n";
    let tree = Tree::new("l1-includer", &[("a.cpp", main)]);
    std::fs::create_dir_all(tree.subject.join("inc")).unwrap();
    write(&tree.base.join("ext/e.h"), "#include \"sub/y.h\"\n");
    write(
        &tree.base.join("ext/sub/y.h"),
        "#if __has_include(\"../../s/inc/z.h\")\n#define E 2\n#else\n#define E 1\n#endif\n",
    );
    write(&tree.post.join("inc/z.h"), "\n");
    let ext = tree.base.join("ext");
    let o = tree.observer_in(&tree.subject, &[arg("-I", &ext)]);
    let m = tree.map(&o);
    let v = tree.verify(&o);
    let r = reason(&v);
    assert!(r.starts_with("post-image: looked for ../../s/inc/z.h in "), "{r}");
    assert!(r.ends_with(&format!("sub: {} is a directory of the subject", tree.subject.display())));
    assert!(tree.truth_differs(&o, &m));
}

// F2 (review), §5.3 G4: a response file the driver would read is a word
// slip cannot examine; refused, the map job unchanged. Relative from a
// directory outside the roots, and absolute in the subject.
// Since WP-148 fix round 1 sets `FrontEndOptions::response_files = false`,
// a bare `@file` word is rejected at parse time as an extra input; passing it
// as a non-path option value (`-MT @...`) still parses cleanly so G4 is
// exercised.
#[test]
fn g4_response_file() {
    let tree = Tree::new("g4", &[("a.cpp", "int f() { return 1; }\n"), ("flags.rsp", "-DV=1\n")]);
    write(&tree.post.join("flags.rsp"), "-DV=2\n");
    for (dir, word) in [
        (tree.base.join("build"), "@../s/flags.rsp".to_owned()),
        (tree.subject.clone(), arg("@", &tree.subject.join("flags.rsp"))),
    ] {
        let flags = ["-MT".to_owned(), word.clone()];
        let o = tree.observer_in(&dir, &flags);
        let m = tree.map(&o);
        assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
        let v = tree.verify(&o);
        let shown = image_word(&tree, &word);
        assert_eq!(
            reason(&v),
            format!(
                "post-image: the command names the response file {shown}, whose words slip cannot examine"
            )
        );
    }
}

/// `word` as the post command writes it (the textual rule).
fn image_word(tree: &Tree, word: &str) -> String {
    word.replace(tree.subject.to_str().unwrap(), tree.post.to_str().unwrap())
}

// F3 (review): an include directory spelled with another case than the
// subject root, on a file system that ignores case. The rewrite resolves
// it by identity, and the post prefix it gives is the main file's, spelled
// another way: guard G5 (the truth differs). Skipped, visibly, where the
// file system is case-sensitive.
#[test]
fn f3_case_insensitive_spelling() {
    let tree = Tree::new_under(
        case_scratch::Scratch::from_root(common::folding_root, "wp052-f3").unwrap(),
        "s",
        "post-tree",
        &[("a.cpp", "#include <h.h>\nint f() { return k; }\n"), ("inc/h.h", "const int k = 1;\n")],
    );
    write(&tree.post.join("inc/h.h"), "const int k = 2;\n");
    let upper = tree.base.join("S").join("inc");
    // test-scratch: never written: this use reads the volume capability and discards the root.
    if common::folding_volume("f3_case_insensitive_spelling").is_none() {
        return;
    }
    assert!(std::fs::metadata(&upper).is_ok(), "{} does not fold", upper.display());
    let o = tree.observer_in(&tree.subject, &[arg("-I", &upper)]);
    let m = tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    let g5 = format!(
        "post-image: -I{} and {} spell the files under",
        upper.display(),
        tree.path("a.cpp")
    );
    assert!(reason(&v).starts_with(&g5), "{}", reason(&v));
    // Through a word the rewrite does not resolve: G1, by identity.
    let o2 = tree.observer_in(&tree.subject, &[arg("-Wp,-I", &upper)]);
    tree.map(&o2);
    let v2 = tree.verify(&o2);
    assert!(reason(&v2).starts_with("post-image: read "), "{}", reason(&v2));
    assert!(reason(&v2).ends_with("/inc/h.h, a file of the subject"), "{}", reason(&v2));
    assert!(tree.truth_differs(&o, &m));
}

// F3, the symbolic-link form (runs everywhere): `link` -> `s`. Resolved by
// the rewrite, to the post prefix the main file has by another spelling:
// G5 (F6s of the re-check); through a word it does not resolve: L1.
#[test]
fn f3_symbolic_link_to_the_subject() {
    let tree = Tree::new(
        "f3link",
        &[("a.cpp", "#include <h.h>\nint f() { return k; }\n"), ("inc/h.h", "const int k = 1;\n")],
    );
    write(&tree.post.join("inc/h.h"), "const int k = 2;\n");
    std::os::unix::fs::symlink(&tree.subject, tree.base.join("link")).unwrap();
    let inc = tree.base.join("link/inc");
    let o = tree.observer_in(&tree.subject, &[arg("-I", &inc)]);
    let m = tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    let g5 =
        format!("post-image: -I{} and {} spell the files under", inc.display(), tree.path("a.cpp"));
    assert!(reason(&v).starts_with(&g5), "{}", reason(&v));
    let o2 = tree.observer_in(&tree.subject, &[arg("-Wp,-I", &inc)]);
    tree.map(&o2);
    let v2 = tree.verify(&o2);
    assert_eq!(kind(&v2), VerdictKind::Unverifiable);
    assert!(tree.truth_differs(&o, &m));
}

// §5.1: a word the rewrite resolved keeps its spelling: `__FILE__` in a
// header found through `-I../s/inc` from outside the roots is `../s/inc/h.h`
// in the post-image too (the added `-fmacro-prefix-map=` word). No edit:
// verified at the sums.
#[test]
fn s5_1_resolved_word_keeps_its_spelling() {
    let h = "static_assert(sizeof(__FILE__) == sizeof(\"../s/inc/h.h\"));\nconst int k = 1;\n";
    let tree = Tree::new(
        "spelling",
        &[("a.cpp", "#include <h.h>\nint f() { return k; }\n"), ("inc/h.h", h)],
    );
    let o = tree.observer_in(&tree.base.join("build"), &["-I../s/inc".to_owned()]);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    let v = tree.verify(&o);
    assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
}

// F4 (review), §5.3 O2 for the tree form: a header outside both roots
// changed between the map phase and the job (same size), with a post edit
// that compensates. Refused as G2 refuses a changed input, before the sums.
#[test]
fn o2_outside_drift_at_the_sums() {
    let pre = "#include <cfg.h>\n#if USE_NEW\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";
    let post = "#include <cfg.h>\n#if !USE_NEW\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";
    let tree = Tree::new("o2", &[("a.cpp", pre)]);
    write(&tree.post.join("a.cpp"), post);
    let cfg = tree.base.join("ext/cfg.h");
    write(&cfg, "#define USE_NEW 0\n");
    let o = tree.observer_in(&tree.subject, &[arg("-I", &tree.base.join("ext"))]);
    tree.map(&o);
    write(&cfg, "#define USE_NEW 1\n");
    let v = tree.verify(&o);
    assert_eq!(reason(&v), format!("pre-image: {} changed since the map phase", cfg.display()));
    check_post_shard(&v);
}

/// The F6 tree of the re-check: `x.h` in `s/inc` holds `head` and an array
/// whose length is that of `spelling` (a file's spelling, as a constant);
/// the pre-image includes `<x.h>` through `-I../s/inc` from `build/`, the
/// edit `"inc/x.h"` from the includer's directory. The main file is
/// absolute, or `../s/a.cpp` when `relative_main`. The verdict and whether
/// the truth differs.
fn two_routes(name: &str, head: &str, spelling: &str, relative_main: bool) -> (Tree, Shard, bool) {
    let xh = format!("{head}\ninline char where[__builtin_strlen({spelling}) + 1] = {{}};\n");
    let tree = Tree::new(
        name,
        &[("a.cpp", "#include <x.h>\nint f() { return sizeof(where); }\n"), ("inc/x.h", &xh)],
    );
    write(&tree.post.join("a.cpp"), "#include \"inc/x.h\"\nint f() { return sizeof(where); }\n");
    let mut o = tree.observer_in(&tree.base.join("build"), &["-I../s/inc".to_owned()]);
    if relative_main {
        *o.command.argv.last_mut().unwrap() = b"../s/a.cpp".to_vec();
        o.id = o.command.observer_id();
    }
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    let v = tree.verify(&o);
    let truth = tree.truth_differs(&o, &m);
    (tree, v, truth)
}

/// A hand-written `std::source_location` of the shape Kiln's
/// `__builtin_source_location` asks for.
const SOURCE_LOCATION: &str = "namespace std { struct source_location {
  struct __impl { const char* _M_file_name; const char* _M_function_name; unsigned _M_line; unsigned _M_column; };
  static consteval source_location current(decltype(__builtin_source_location()) p = __builtin_source_location()) noexcept {
    source_location s; s.p_ = static_cast<const __impl*>(p); return s; }
  constexpr const char* file_name() const noexcept { return p_->_M_file_name; }
  const __impl* p_ = nullptr;
}; }";

// F6 (re-check), §5.1 1(b): two routes to one file, `-I../s/inc` and the
// includer's directory. The relative word stays relative
// (`../post-tree/inc`), so its post prefix is not related to the main
// file's (`<post>/`) and each route keeps its own spelling: the edit's
// change of spelling is seen, mismatch, as the truth is. Each channel of a
// file's spelling (§5.1, "Spellings"): `__FILE__`, `__builtin_FILE()`,
// `std::source_location::current().file_name()` show the change;
// `__FILE_NAME__` (the last component) and `__BASE_FILE__` (the main
// file's) have none to show, and verify, as the truth does not differ.
#[test]
fn f6_two_routes_to_one_file() {
    for (name, head, spelling) in [
        ("f6-file", "", "__FILE__"),
        ("f6-builtin", "", "__builtin_FILE()"),
        ("f6-srcloc", SOURCE_LOCATION, "std::source_location::current().file_name()"),
    ] {
        let (_tree, v, truth) = two_routes(name, head, spelling, false);
        assert_eq!(kind(&v), VerdictKind::Mismatch, "{name}: {}", reason(&v));
        assert!(truth, "{name}");
    }
    for (name, spelling, relative_main) in [
        ("f6-file-name", "__FILE_NAME__", false),
        ("f6-base-file", "__BASE_FILE__", false),
        ("f6-base-file-rel", "__BASE_FILE__", true),
    ] {
        let (_tree, v, truth) = two_routes(name, "", spelling, relative_main);
        assert_eq!(kind(&v), VerdictKind::Verified, "{name}: {}", reason(&v));
        assert!(!truth, "{name}");
    }
}

// F6s (re-check), §5.3 G5: the same two routes, the include directory
// through a symbolic link to the subject (absolute). Its post prefix is
// the main file's, `<post>/`, written two ways: refused, naming both words.
#[test]
fn f6s_two_routes_through_a_link() {
    let xh = "inline char where[sizeof(__FILE__)] = {};\n";
    let tree = Tree::new(
        "f6s",
        &[("a.cpp", "#include <x.h>\nint f() { return sizeof(where); }\n"), ("inc/x.h", xh)],
    );
    write(&tree.post.join("a.cpp"), "#include \"inc/x.h\"\nint f() { return sizeof(where); }\n");
    std::os::unix::fs::symlink(&tree.subject, tree.base.join("link")).unwrap();
    let inc = tree.base.join("link/inc");
    let o = tree.observer_in(&tree.subject, &[arg("-I", &inc)]);
    let m = tree.map(&o);
    let v = tree.verify(&o);
    let (b, sp, pp) = (tree.base.display(), tree.subject.display(), tree.post.display());
    assert_eq!(
        reason(&v),
        format!(
            "post-image: -I{b}/link/inc and {sp}/a.cpp spell the files under {pp}/ differently \
             ({pp}/={b}/link/ and {pp}/={sp}/)"
        )
    );
    assert!(tree.truth_differs(&o, &m));
}

// Z1 (re-check of fix round 2), §5.3 G5 (e): a word spelled through the
// subject that leaves it, by `..`, to a directory under no root. Its pair
// would map every spelling under that directory, also one reached through
// another word (`-I<b>/s2`, kept as written): refused, naming the word.
#[test]
fn z1_word_leaves_the_subject() {
    let xh = "inline char where[sizeof(__FILE__)] = {};\n";
    let tree = Tree::new("z1", &[("a.cpp", "#include <x.h>\nint f() { return sizeof(where); }\n")]);
    write(&tree.base.join("s2/inc/x.h"), xh);
    write(&tree.post.join("a.cpp"), "#include <inc/x.h>\nint f() { return sizeof(where); }\n");
    let up = tree.subject.join("../s2/inc");
    let o = tree.observer_in(&tree.subject, &[arg("-I", &up), arg("-I", &tree.base.join("s2"))]);
    let m = tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    assert_eq!(reason(&v), leaves(&up, &tree.base));
    assert!(tree.truth_differs(&o, &m));
}

// Z2: the same word alone, the post-image naming the header by its
// absolute path: refused.
#[test]
fn z2_word_leaves_the_subject_absolute_include() {
    let xh = "inline char where[sizeof(__FILE__)] = {};\n";
    let tree = Tree::new("z2", &[("a.cpp", "#include <x.h>\nint f() { return sizeof(where); }\n")]);
    let header = tree.base.join("s2/inc/x.h");
    write(&header, xh);
    let post = format!("#include \"{}\"\nint f() {{ return sizeof(where); }}\n", header.display());
    write(&tree.post.join("a.cpp"), &post);
    let up = tree.subject.join("../s2/inc");
    let o = tree.observer_in(&tree.subject, &[arg("-I", &up)]);
    let m = tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    assert_eq!(reason(&v), leaves(&up, &tree.base));
    assert!(tree.truth_differs(&o, &m));
}

/// G5's reason (e) for the word `-I<up>`, whose post prefix is `<b>/s2/inc/`.
fn leaves(up: &Path, b: &Path) -> String {
    format!(
        "post-image: -I{} is spelled through the subject and leaves it ({}/s2/inc/ is under no \
         post root)",
        up.display(),
        b.display()
    )
}

// Z controls: a word that goes through `..` and stays in the subject.
// Relative, from the subject: its pair `inc/=inc/../inc/` is under the post
// root; no edit verifies, an edit is a mismatch. Absolute: its pair
// `<post>/inc/=<s>/inc/../inc/` disagrees with the root pair `<post>/=<s>/`
// (a file under `<post>/inc` reached from the main file's directory would
// be spelled through the word): G5 (b), as before this round.
#[test]
fn z_control_word_stays_in_the_subject() {
    let xh = "inline char where[sizeof(__FILE__)] = {};\n";
    let main = "#include <x.h>\nint f() { return sizeof(where); }\n";
    let tree = Tree::new("zc", &[("a.cpp", main), ("inc/x.h", xh)]);
    let o = tree.observer_in(&tree.subject, &["-Iinc/../inc".to_owned()]);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    assert_eq!(kind(&tree.verify(&o)), VerdictKind::Verified, "{}", reason(&tree.verify(&o)));
    write(&tree.post.join("a.cpp"), "#include <x.h>\nint f() { return sizeof(where) + 1; }\n");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
    let inc = tree.subject.join("inc/../inc");
    let o = tree.observer_in(&tree.subject, &[arg("-I", &inc)]);
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    let (sp, pp) = (tree.subject.display(), tree.post.display());
    assert!(
        reason(&v).ends_with(&format!(
            "spell the files under {pp}/inc/ differently ({pp}/={sp}/ and {pp}/inc/={}/)",
            inc.display()
        )),
        "{}",
        reason(&v)
    );
}

// Z, another root: a word leaving one subject root by `..` into another.
// It is rewritten to the other root's post tree, and its pair
// `<post3>/inc/=<s>/../s3/inc/` disagrees with that root's pair
// `<post3>/=<s3>/` (the files under `<post3>/inc` reached by another route
// are spelled `<s3>/inc/...` in the real post-image): G5 (b).
#[test]
fn z_word_leaves_into_another_root() {
    let xh = "inline char where[sizeof(__FILE__)] = {};\n";
    let tree = Tree::new("zr", &[("a.cpp", "#include <x.h>\nint f() { return sizeof(where); }\n")]);
    let (s3, p3) = (tree.base.join("s3"), tree.base.join("post3"));
    write(&s3.join("inc/x.h"), xh);
    write(&p3.join("inc/x.h"), xh);
    let image = Image::new(vec![
        RootMap { subject: bytes(&tree.subject), post: bytes(&tree.post) },
        RootMap { subject: bytes(&s3), post: bytes(&p3) },
    ])
    .unwrap();
    let up = tree.subject.join("../s3/inc");
    let o = tree.observer_in(&tree.subject, &[arg("-I", &up)]);
    let post = image.post_command(&o.command);
    assert_eq!(post.command.argv[2], arg("-I", &p3.join("inc")).into_bytes());
    tree.map(&o);
    let params = Params { image, ..tree.params(Declared::none()) };
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    let (s3, p3) = (s3.display(), p3.display());
    assert!(
        reason(&v).ends_with(&format!(
            "spell the files under {p3}/inc/ differently ({p3}/={s3}/ and {p3}/inc/={}/)",
            up.display()
        )),
        "{}",
        reason(&v)
    );
}

// A3 (re-check of fix round 3), §5.3 G5 (e): the command's directory
// `<s>/a/w` is a directory in the subject; the edit makes `<post>/a/w` a
// link to `<b>/z/w`. The word `-I../../../s2/inc` names `<b>/s2/inc` from
// the subject's directory; the rewrite writes it from the post
// directory's real place, `../../s2/inc`, whose pair is, by real paths,
// under no post root: refused. The real post-image (the link in the
// subject's place) does not find the header at all.
#[test]
fn a3_post_directory_becomes_a_link() {
    let xh = "inline char where[sizeof(__FILE__)] = {};\n";
    let main = "#include <x.h>\nint f() { return sizeof(where); }\n";
    let tree = Tree::new("a3", &[("a.cpp", main)]);
    write(&tree.base.join("s2/inc/x.h"), xh);
    std::fs::create_dir_all(tree.base.join("z/w")).unwrap();
    std::fs::create_dir_all(tree.post.join("a")).unwrap();
    std::os::unix::fs::symlink(tree.base.join("z/w"), tree.post.join("a/w")).unwrap();
    let o = tree.observer_in(&tree.subject.join("a/w"), &["-I../../../s2/inc".to_owned()]);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    assert_eq!(
        reason(&v),
        "post-image: -I../../../s2/inc is spelled through the subject and leaves it \
         (../../s2/inc/ is under no post root)"
    );
    // The truth: the link in the subject's place.
    std::fs::remove_dir_all(tree.subject.join("a/w")).unwrap();
    std::os::unix::fs::symlink(tree.base.join("z/w"), tree.subject.join("a/w")).unwrap();
    let now = MapTask::new().run(&tree.job(&o, Phase::Map, 0)).unwrap();
    assert_ne!(now.outcome.status, Status::Ok, "the real post-image finds no x.h");
}

// A3, the link deeper in the word: the directory `<s>/a` is the same in
// both trees; `-Iw/../inc` walks `<s>/a/w`, a directory in the subject and
// a link to `<b>/z/w` in the post tree. The rewrite (`inc`, from the
// subject's walk) stays in the post root, so G5 (e) holds; the real
// post-image reads `<b>/z/inc/x.h` instead: G5 (f).
#[test]
fn a3_link_deeper_in_the_word() {
    let main = "#include <x.h>\nint f() { return k; }\n";
    let tree = Tree::new("a3w", &[("a.cpp", main), ("a/inc/x.h", "inline int k = 1;\n")]);
    std::fs::create_dir_all(tree.subject.join("a/w")).unwrap();
    write(&tree.base.join("z/inc/x.h"), "inline int k = 2;\n");
    std::fs::create_dir_all(tree.base.join("z/w")).unwrap();
    std::os::unix::fs::symlink(tree.base.join("z/w"), tree.post.join("a/w")).unwrap();
    let o = tree.observer_in(&tree.subject.join("a"), &["-Iw/../inc".to_owned()]);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    assert_eq!(
        reason(&v),
        format!(
            "post-image: -Iw/../inc walks {}, which is a directory in the subject and a link \
             to {} in the post tree",
            tree.subject.join("a/w").display(),
            tree.base.join("z/w").display()
        )
    );
    std::fs::remove_dir_all(tree.subject.join("a/w")).unwrap();
    std::os::unix::fs::symlink(tree.base.join("z/w"), tree.subject.join("a/w")).unwrap();
    let now = MapTask::new().run(&tree.job(&o, Phase::Map, 0)).unwrap();
    assert_eq!(now.outcome.status, Status::Ok, "{:?}", now.outcome);
    assert_ne!(now.digests, m.digests, "the real post-image reads another x.h");
}

// F6r (re-check): the two routes with no edit, from outside the roots and
// from the subject: verified (the back-maps refuse nothing they need not).
#[test]
fn f6r_two_routes_no_edit() {
    // One variable per inclusion: the file has no guard, and is included
    // twice.
    let xh = "#define CAT(a, b) a##b\n#define NAME(n) CAT(where, n)\n\
              inline char NAME(__COUNTER__)[sizeof(__FILE__)] = {};\n#undef CAT\n#undef NAME\n";
    let main = "#include <x.h>\n#include \"inc/x.h\"\n\
                int f() { return sizeof(where0) + sizeof(where1); }\n";
    let tree = Tree::new("f6r", &[("a.cpp", main), ("inc/x.h", xh)]);
    for (dir, flag) in [
        (tree.base.join("build"), "-I../s/inc".to_owned()),
        (tree.subject.clone(), "-Iinc".to_owned()),
        (tree.subject.clone(), arg("-I", &tree.subject.join("inc"))),
    ] {
        let o = tree.observer_in(&dir, std::slice::from_ref(&flag));
        let m = tree.map(&o);
        assert_eq!(m.outcome.status, Status::Ok, "{flag}: {:?}", m.outcome);
        let v = tree.verify(&o);
        assert_eq!(v.outcome.status, Status::Ok, "{flag}: {:?}", v.outcome);
        assert_eq!(kind(&v), VerdictKind::Verified, "{flag}: {}", reason(&v));
    }
}

// Q3 (re-check), §5.3 G5: the command's own prefix map over a prefix the
// rewrite maps, no edit (it was a mismatch with no reason): refused,
// naming the option, before and after the word.
#[test]
fn g5_command_prefix_map() {
    let xh = "inline char where[sizeof(__FILE__)] = {};\n";
    let tree = Tree::new(
        "g5",
        &[("a.cpp", "#include <x.h>\nint f() { return sizeof(where); }\n"), ("inc/x.h", xh)],
    );
    let user = "-fmacro-prefix-map=../s/=SRC/".to_owned();
    for flags in [[user.clone(), "-I../s/inc".to_owned()], ["-I../s/inc".to_owned(), user.clone()]]
    {
        let o = tree.observer_in(&tree.base.join("build"), &flags);
        tree.map(&o);
        let v = tree.verify(&o);
        assert_eq!(
            reason(&v),
            format!(
                "post-image: {user} maps ../s/, which overlaps ../s/ of -I../s/inc; \
                 slip does not compose prefix maps"
            ),
            "{flags:?}"
        );
    }
}

// §5.3 G5, `#line`: a name the source writes is kept by the real
// post-image, but the post command's pairs apply to it. An edit that
// writes the post prefix of `-I../s/inc` in a `#line` name would map back
// to the pre-image's name: refused. A plain change of name: mismatch.
#[test]
fn g5_line_name() {
    let main = |name: &str| {
        format!("#include <h.h>\n#line 1 \"{name}\"\ninline char where[sizeof(__FILE__)] = {{}};\n")
    };
    let tree = Tree::new("g5-line", &[("a.cpp", &main("../s/z.h")), ("inc/h.h", "\n")]);
    write(&tree.post.join("a.cpp"), &main("../post-tree/z.h"));
    let o = tree.observer_in(&tree.base.join("build"), &["-I../s/inc".to_owned()]);
    let m = tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(
        reason(&v),
        "post-image: the #line name ../post-tree/z.h begins with ../post-tree/, which the post \
         command maps"
    );
    assert!(tree.truth_differs(&o, &m));
    // A name the post command does not map: no refusal.
    drop(tree);
    let tree = Tree::new("g5-line2", &[("a.cpp", &main("z.h")), ("inc/h.h", "\n")]);
    write(&tree.post.join("a.cpp"), &main("zz.h"));
    let o = tree.observer_in(&tree.base.join("build"), &["-I../s/inc".to_owned()]);
    tree.map(&o);
    assert_eq!(kind(&tree.verify(&o)), VerdictKind::Mismatch);
}

// F7 (re-check): an absolute `__has_include` of a file under the subject
// root; the edit adds the file. Kiln's lookup log records an absolute
// name since Kiln WP-2620 (in the pin since WP-066), so `Lookups::of`
// lists the name where it is and L1 refuses, with no new code.
#[test]
fn f7_absolute_has_include() {
    let tree = Tree::new("f7", &[]);
    let main = format!(
        "#if __has_include(\"{}\")\nint f() {{ return 2; }}\n#else\nint f() {{ return 1; }}\n#endif\n",
        tree.path("new.h")
    );
    write(&tree.subject.join("a.cpp"), &main);
    write(&tree.post.join("a.cpp"), &main);
    write(&tree.post.join("new.h"), "\n");
    let o = tree.observer();
    let m = tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(
        reason(&v),
        format!(
            "post-image: looked for {} in /: {} is a directory of the subject",
            tree.path("new.h"),
            tree.subject.display()
        )
    );
    assert!(tree.truth_differs(&o, &m));
}

// ----- N1 (§5.3, work package WP-117): no file has appeared, outside the
// subject roots, where the map parse looked for one and found none.

const CFG_PRE: &str =
    "#include <cfg.h>\n#if USE_NEW\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";
/// The edit that compensates `USE_NEW` going from 0 to 1.
const CFG_POST: &str =
    "#include <cfg.h>\n#if !USE_NEW\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";

fn appeared(p: &Path) -> String {
    format!("pre-image: {} appeared since the map phase", p.display())
}

/// The case of most attacks: `a.cpp` is `pre` in the subject and `post` in
/// the post tree, compiled from the subject with `-I` each of `dirs`
/// (under the tree's base); `ext/cfg.h` holds `USE_NEW 0`; the map shard
/// is published.
fn cfg_tree(name: &str, pre: &str, post: &str, dirs: &[&str]) -> (Tree, Observer, Shard) {
    cfg_tree_with(name, pre, post, dirs, |_| {})
}

/// As [`cfg_tree`], with `setup` run on the tree before the map phase.
fn cfg_tree_with(
    name: &str,
    pre: &str,
    post: &str,
    dirs: &[&str],
    setup: impl Fn(&Tree),
) -> (Tree, Observer, Shard) {
    let tree = Tree::new(name, &[("a.cpp", pre)]);
    write(&tree.post.join("a.cpp"), post);
    write(&tree.base.join("ext/cfg.h"), "#define USE_NEW 0\n");
    setup(&tree);
    let flags: Vec<String> = dirs.iter().map(|d| arg("-I", &tree.base.join(d))).collect();
    let o = tree.observer_in(&tree.subject, &flags);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    (tree, o, m)
}

// F4b (re-check), item 5: a header added outside both roots after the map
// phase, in a directory searched before the one the map read it from, with
// an edit that compensates (the sums agree). Refused by N1, before the
// sums. The pair: without the drift the edit is seen, mismatch.
#[test]
fn f4b_outside_header_added_after_the_map() {
    let mk = |t: &Tree| std::fs::create_dir_all(t.base.join("ext2")).unwrap();
    let (tree, o, _) = cfg_tree_with("f4b", CFG_PRE, CFG_POST, &["ext2", "ext"], mk);
    write(&tree.base.join("ext2/cfg.h"), "#define USE_NEW 1\n");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), appeared(&tree.base.join("ext2/cfg.h")));
    check_post_shard(&v);
}

#[test]
fn f4b_pair_without_the_drift() {
    let mk = |t: &Tree| std::fs::create_dir_all(t.base.join("ext2")).unwrap();
    let (tree, o, _) = cfg_tree_with("f4b-pair", CFG_PRE, CFG_POST, &["ext2", "ext"], mk);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
}

// N1 is checked whatever the comparison finds: the same drift with no edit,
// so that the sums differ, is refused the same way.
#[test]
fn n1_checked_when_the_sums_differ() {
    let (tree, o, _) = cfg_tree("n1-differ", CFG_PRE, CFG_PRE, &["ext2", "ext"]);
    write(&tree.base.join("ext2/cfg.h"), "#define USE_NEW 1\n");
    let v = tree.verify(&o);
    assert_eq!(reason(&v), appeared(&tree.base.join("ext2/cfg.h")));
}

// N1 names the first path in path order, not in the order of the search:
// `ext-b` is searched first, `ext-a` is named.
#[test]
fn n1_first_in_path_order() {
    let (tree, o, _) = cfg_tree("n1-order", CFG_PRE, CFG_POST, &["ext-b", "ext-a", "ext"]);
    write(&tree.base.join("ext-b/cfg.h"), "#define USE_NEW 1\n");
    write(&tree.base.join("ext-a/cfg.h"), "#define USE_NEW 1\n");
    let v = tree.verify(&o);
    assert_eq!(reason(&v), appeared(&tree.base.join("ext-a/cfg.h")));
}

// Item 3: a file the transform added under a subject root is the edit, not
// a drift. The map parse looked for `new.h` beside `a.cpp` (a negative
// under the subject root); the file now exists there and in the post tree
// (empty: the sums agree). Not refused: verified.
#[test]
fn n1_subject_root_file_is_not_refused() {
    let main = "#if __has_include(\"new.h\")\n#include \"new.h\"\n#endif\nint f() { return 1; }\n";
    let tree = Tree::new("n1-subject", &[("a.cpp", main)]);
    let o = tree.observer();
    let m = tree.map(&o);
    let negatives = m.negatives.as_ref().expect("negatives in a map shard");
    assert!(negatives.contains(&bytes(&tree.subject.join("new.h"))), "{negatives:?}");
    write(&tree.subject.join("new.h"), "\n");
    write(&tree.post.join("new.h"), "\n");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
}

// Item 3, "exists" is Kiln's test: a dangling symbolic link at a negative
// is no file (Kiln's open fails): not refused; the edit is seen.
#[test]
fn n1_dangling_link_is_no_file() {
    let (tree, o, _) = cfg_tree("n1-dangling", CFG_PRE, CFG_POST, &["ext2", "ext"]);
    link("nowhere.h", &tree.base.join("ext2/cfg.h"));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
}

// Item 3: a directory of that name is no file (Kiln refuses to read a
// directory and searches on): not refused.
#[test]
fn n1_directory_is_no_file() {
    let (tree, o, _) = cfg_tree("n1-dir", CFG_PRE, CFG_POST, &["ext2", "ext"]);
    std::fs::create_dir_all(tree.base.join("ext2/cfg.h")).unwrap();
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
}

// Item 3: a file that cannot be opened is no file for Kiln, which searches
// on; one that can is a file. Mode 000 cannot be opened except by root,
// who can: the test follows whichever this process is.
#[test]
fn n1_unreadable_file() {
    use std::os::unix::fs::PermissionsExt;
    let (tree, o, _) = cfg_tree("n1-unreadable", CFG_PRE, CFG_POST, &["ext2", "ext"]);
    let cfg = tree.base.join("ext2/cfg.h");
    write(&cfg, "#define USE_NEW 1\n");
    std::fs::set_permissions(&cfg, std::fs::Permissions::from_mode(0o000)).unwrap();
    let readable = std::fs::File::open(&cfg).is_ok();
    let v = tree.verify(&o);
    std::fs::set_permissions(&cfg, std::fs::Permissions::from_mode(0o644)).unwrap();
    if readable {
        assert_eq!(reason(&v), appeared(&cfg));
    } else {
        assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
    }
}

// Item 3: a pre shard without the section, fail closed.
#[test]
fn n1_pre_shard_without_negatives() {
    let (tree, o, m) = cfg_tree("n1-none", CFG_PRE, CFG_PRE, &["ext"]);
    tree.put_map(&o, &Shard { negatives: None, ..m });
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    assert_eq!(
        reason(&v),
        "pre-image: the map shard has no negative inputs (run `slip parse` again)"
    );
}

// Item 3: the identity image is treated as O2 treats it: N1 does not
// apply (every change since the map phase is the edit compared). The
// drift is then seen by the comparison: not verified.
#[test]
fn n1_identity_image() {
    let (tree, o, _) = cfg_tree("n1-identity", CFG_PRE, CFG_PRE, &["ext2", "ext"]);
    write(&tree.base.join("ext2/cfg.h"), "#define USE_NEW 1\n");
    let params = Params { image: Image::identity(), ..tree.params(Declared::none()) };
    let v = tree.verify_with(&o, &params).unwrap();
    assert!(!reason(&v).contains("appeared"), "{}", reason(&v));
    assert_ne!(kind(&v), VerdictKind::Verified);
}

// Item 5: a file added in the includer's directory for a quoted include
// the map found on the list. The includer `wrap/w.h` is outside the roots
// and its directory is not on the list (`a.cpp` reaches it as
// `"../wrap/w.h"`), so only the includer's-directory rule records it. Its
// place, `s/../wrap/cfg.h`, is spelled through the subject root: N1 must
// decide "under a subject root" from the real path of the file now there,
// not from the spelling (which once verified this case wrongly).
#[test]
fn n1_quoted_include_beside_the_includer() {
    let pre = CFG_PRE.replace("<cfg.h>", "\"../wrap/w.h\"");
    let post = CFG_POST.replace("<cfg.h>", "\"../wrap/w.h\"");
    let (tree, o, _) = cfg_tree_with("n1-beside", &pre, &post, &["ext"], |t| {
        write(&t.base.join("wrap/w.h"), "#include \"cfg.h\"\n");
    });
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "pair: {}", reason(&v));
    write(&tree.base.join("wrap/cfg.h"), "#define USE_NEW 1\n");
    let v = tree.verify(&o);
    assert_eq!(reason(&v), appeared(&tree.subject.join("../wrap/cfg.h")));
}

const HAS_PRE: &str =
    "#if __has_include(<cfg2.h>)\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";
const HAS_POST: &str =
    "#if !__has_include(<cfg2.h>)\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";

// Item 5: `__has_include` false at the map phase and true now, with an
// edit that compensates. The pair: mismatch.
#[test]
fn n1_has_include_now_true() {
    let (tree, o, _) = cfg_tree("n1-has", HAS_PRE, HAS_POST, &["ext"]);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "pair: {}", reason(&v));
    write(&tree.base.join("ext/cfg2.h"), "\n");
    let v = tree.verify(&o);
    assert_eq!(reason(&v), appeared(&tree.base.join("ext/cfg2.h")));
}

// Item 5: `#include_next` with a file added between the includer's
// directory and the one the map found it in.
#[test]
fn n1_include_next_between() {
    let pre = CFG_PRE.replace("<cfg.h>", "<n.h>");
    let post = CFG_POST.replace("<cfg.h>", "<n.h>");
    let (tree, o, _) = cfg_tree_with("n1-next", &pre, &post, &["one", "two", "three"], |t| {
        write(&t.base.join("one/n.h"), "#include_next <n.h>\n");
        write(&t.base.join("three/n.h"), "#define USE_NEW 0\n");
        std::fs::create_dir_all(t.base.join("two")).unwrap();
    });
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "pair: {}", reason(&v));
    write(&tree.base.join("two/n.h"), "#define USE_NEW 1\n");
    let v = tree.verify(&o);
    assert_eq!(reason(&v), appeared(&tree.base.join("two/n.h")));
}

// Item 5: a search directory that did not exist at the map phase (Kiln
// left it out of the list) and now exists with the header.
#[test]
fn n1_directory_created_since() {
    let (tree, o, m) = cfg_tree("n1-created", CFG_PRE, CFG_POST, &["later", "ext"]);
    let negatives = m.negatives.as_ref().unwrap();
    assert!(negatives.contains(&bytes(&tree.base.join("later/cfg.h"))), "{negatives:?}");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "pair: {}", reason(&v));
    write(&tree.base.join("later/cfg.h"), "#define USE_NEW 1\n");
    let v = tree.verify(&o);
    assert_eq!(reason(&v), appeared(&tree.base.join("later/cfg.h")));
}

// Fix round, F2: a search directory missing at the map phase that comes
// after the directory the lookup found its file in. Created since with the
// header, it is not searched: no negative, and the verdict is the pair's.
#[test]
fn n1_directory_created_after_the_hit() {
    let (tree, o, m) = cfg_tree("n1-created-after", CFG_PRE, CFG_POST, &["ext", "gen"]);
    let negatives = m.negatives.as_ref().unwrap();
    assert!(!negatives.contains(&bytes(&tree.base.join("gen/cfg.h"))), "{negatives:?}");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "pair: {}", reason(&v));
    write(&tree.base.join("gen/cfg.h"), "#define USE_NEW 1\n");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
}

// ----- O2's second part (§5.3, WP-117 fix round F1): every input of the
// map shard under no subject root that the post-image parse did not read
// is still a regular file of its size and content.

fn left(p: &Path, how: &str) -> String {
    format!("pre-image: {} {how} since the map phase (run `slip parse` again)", p.display())
}

/// `-Iext-a -Iext`: the map reads `ext-a/cfg.h` (`USE_NEW 0`); `ext/cfg.h`
/// (`USE_NEW 1`) is there behind it.
fn found_first(name: &str) -> (Tree, Observer, Shard) {
    cfg_tree_with(name, CFG_PRE, CFG_POST, &["ext-a", "ext"], |t| {
        write(&t.base.join("ext-a/cfg.h"), "#define USE_NEW 0\n");
        write(&t.base.join("ext/cfg.h"), "#define USE_NEW 1\n");
    })
}

// F1 case A: the header the map read is deleted; the search now finds the
// one behind it, and the edit compensates. The negatives are empty: N1
// has nothing to check. Refused by O2's second part.
#[test]
fn o2_found_outside_header_deleted() {
    let (tree, o, m) = found_first("o2-deleted");
    assert_eq!(m.negatives.as_deref(), Some(&[][..]), "{:?}", m.negatives);
    let cfg = tree.base.join("ext-a/cfg.h");
    std::fs::remove_file(&cfg).unwrap();
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), left(&cfg, "is gone"));
}

#[test]
fn o2_found_outside_header_deleted_pair() {
    let (tree, o, _) = found_first("o2-deleted-pair");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
}

// F1 case B: `__has_include` true at the map phase (the file is in the pre
// shard's `inputs`), the file deleted since, the edit compensating.
#[test]
fn o2_has_include_true_then_deleted() {
    let mk = |t: &Tree| write(&t.base.join("ext/cfg2.h"), "\n");
    let (tree, o, m) = cfg_tree_with("o2-has-gone", HAS_PRE, HAS_POST, &["ext"], mk);
    let cfg2 = tree.base.join("ext/cfg2.h");
    let inputs = m.inputs.as_ref().unwrap();
    assert!(inputs.iter().any(|f| f.path == bytes(&cfg2)), "{inputs:?}");
    std::fs::remove_file(&cfg2).unwrap();
    let v = tree.verify(&o);
    assert_eq!(reason(&v), left(&cfg2, "is gone"));
}

#[test]
fn o2_has_include_true_then_deleted_pair() {
    let mk = |t: &Tree| write(&t.base.join("ext/cfg2.h"), "\n");
    let (tree, o, _) = cfg_tree_with("o2-has-gone-pair", HAS_PRE, HAS_POST, &["ext"], mk);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
}

/// The pre `a.cpp` includes `<old.h>`, which the post `a.cpp` no longer
/// does: the post parse does not read `ext/old.h`.
const OLD_PRE: &str = "#include <old.h>\nint f() { return 1; }\n";
const OLD_POST: &str = "int f() { return 1; }\n";

fn dropped_include(name: &str) -> (Tree, Observer, Shard) {
    cfg_tree_with(name, OLD_PRE, OLD_POST, &["ext"], |t| {
        write(&t.base.join("ext/old.h"), "// v1\n");
    })
}

// F1: a file of the map parse's `inputs` that no post parse reads, whose
// bytes changed since (same size: the digest decides).
#[test]
fn o2_unread_input_changed() {
    let (tree, o, _) = dropped_include("o2-unread-changed");
    let old = tree.base.join("ext/old.h");
    write(&old, "// v2\n");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), left(&old, "changed"));
}

// F1: unchanged, it is not refused: the verdict is the comparison's.
#[test]
fn o2_unread_input_unchanged() {
    let (tree, o, _) = dropped_include("o2-unread-same");
    let v = tree.verify(&o);
    assert_ne!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
}

// Item 5: a file added and removed again before the job: nothing exists,
// nothing is refused; the edit is seen.
#[test]
fn n1_added_and_removed() {
    let (tree, o, _) = cfg_tree("n1-gone", CFG_PRE, CFG_POST, &["ext2", "ext"]);
    let cfg = tree.base.join("ext2/cfg.h");
    write(&cfg, "#define USE_NEW 1\n");
    std::fs::remove_file(&cfg).unwrap();
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
}

// Item 5: a name with `..` components, through a directory missing at the
// map phase: the place keeps them (`ext/sub/../../ext2/cfg.h`), which
// exists only once `ext/sub` does, as for Kiln.
#[test]
fn n1_dot_dot_components() {
    let (tree, o, m) = cfg_tree("n1-dotdot", CFG_PRE, CFG_POST, &["ext/sub/../../ext2", "ext"]);
    let place = tree.base.join("ext/sub/../../ext2/cfg.h");
    assert!(m.negatives.as_ref().unwrap().contains(&bytes(&place)), "{:?}", m.negatives);
    write(&tree.base.join("ext2/cfg.h"), "#define USE_NEW 1\n");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "pair, `ext/sub` missing: {}", reason(&v));
    std::fs::create_dir_all(tree.base.join("ext/sub")).unwrap();
    let v = tree.verify(&o);
    assert_eq!(reason(&v), appeared(&place));
}

// Item 5: two spellings of one directory are one place.
#[test]
fn n1_two_spellings_of_one_directory() {
    let (tree, o, m) = cfg_tree("n1-spellings", CFG_PRE, CFG_POST, &["ext2", "ext2/./", "ext"]);
    let n = m.negatives.as_ref().unwrap();
    let place = bytes(&tree.base.join("ext2/cfg.h"));
    assert_eq!(n.iter().filter(|p| **p == place).count(), 1, "{n:?}");
    assert!(!n.iter().any(|p| p.ends_with(b"./cfg.h")), "{n:?}");
    write(&tree.base.join("ext2/cfg.h"), "#define USE_NEW 1\n");
    let v = tree.verify(&o);
    assert_eq!(reason(&v), appeared(&tree.base.join("ext2/cfg.h")));
}

// Item 5: a negative under a post root reached by a symbolic link: the
// place is `lnk/cfg.h` as written; it is not under a subject root
// (`Resolver::under_subject`: the region of its directory by identity, the
// nearest root, here the post root), so it is checked.
#[test]
fn n1_negative_under_a_post_root_by_a_link() {
    let (tree, o, _) = {
        let tree = Tree::new("n1-postlink", &[("a.cpp", CFG_PRE)]);
        write(&tree.post.join("a.cpp"), CFG_POST);
        write(&tree.base.join("ext/cfg.h"), "#define USE_NEW 0\n");
        std::fs::create_dir_all(tree.post.join("inc")).unwrap();
        link(tree.post.join("inc").to_str().unwrap(), &tree.base.join("lnk"));
        let flags = [arg("-I", &tree.base.join("lnk")), arg("-I", &tree.base.join("ext"))];
        let o = tree.observer_in(&tree.subject, &flags);
        let m = tree.map(&o);
        (tree, o, m)
    };
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "pair: {}", reason(&v));
    write(&tree.post.join("inc/cfg.h"), "#define USE_NEW 1\n");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), appeared(&tree.base.join("lnk/cfg.h")));
}

// Item 5: a symbolic link outside the roots retargeted after the map
// phase: `lnk` led to `ext-a` (no `cfg.h`) and now leads to `ext-b`, which
// has one. The place is `lnk/cfg.h` as written, followed when N1 looks.
#[test]
fn n1_link_retargeted_since() {
    let tree = Tree::new("n1-retarget", &[("a.cpp", CFG_PRE)]);
    write(&tree.post.join("a.cpp"), CFG_POST);
    write(&tree.base.join("ext/cfg.h"), "#define USE_NEW 0\n");
    std::fs::create_dir_all(tree.base.join("ext-a")).unwrap();
    write(&tree.base.join("ext-b/cfg.h"), "#define USE_NEW 1\n");
    link("ext-a", &tree.base.join("lnk"));
    let flags = [arg("-I", &tree.base.join("lnk")), arg("-I", &tree.base.join("ext"))];
    let o = tree.observer_in(&tree.subject, &flags);
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "pair: {}", reason(&v));
    std::fs::remove_file(tree.base.join("lnk")).unwrap();
    link("ext-b", &tree.base.join("lnk"));
    let v = tree.verify(&o);
    assert_eq!(reason(&v), appeared(&tree.base.join("lnk/cfg.h")));
}

// Beyond N1 (WP-135's first attack): a symbolic link outside the roots
// through which the map parse FOUND `cfg.h`, retargeted after the map
// phase to a directory with another `cfg.h`. The place was found, so it is
// no negative; O2 compares the files both parses read by real path, and
// the post parse reads `ext-b/cfg.h`, which the map parse did not. With an
// edit that compensates, the sums agree. N2 (i) refuses: the found place
// `lnk/cfg.h` now leads to `ext-b/cfg.h`, not to the input it led to.
#[test]
fn o2_link_to_a_found_header_retargeted() {
    let tree = Tree::new("o2-retarget", &[("a.cpp", CFG_PRE)]);
    write(&tree.post.join("a.cpp"), CFG_POST);
    write(&tree.base.join("ext-a/cfg.h"), "#define USE_NEW 0\n");
    write(&tree.base.join("ext-b/cfg.h"), "#define USE_NEW 1\n");
    link("ext-a", &tree.base.join("lnk"));
    let o = tree.observer_in(&tree.subject, &[arg("-I", &tree.base.join("lnk"))]);
    let m = tree.map(&o);
    let found = m.found.as_ref().expect("found in a map shard");
    let inputs = m.inputs.as_ref().unwrap();
    let place = found.places.iter().find(|p| p.path == bytes(&tree.base.join("lnk/cfg.h")));
    let place = place.unwrap_or_else(|| panic!("{found:?}"));
    assert_eq!(inputs[place.input as usize].path, bytes(&tree.base.join("ext-a/cfg.h")));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "pair: {}", reason(&v));
    std::fs::remove_file(tree.base.join("lnk")).unwrap();
    link("ext-b", &tree.base.join("lnk"));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    let b = &tree.base;
    assert_eq!(
        reason(&v),
        led(&b.join("lnk/cfg.h"), &b.join("ext-b/cfg.h"), &b.join("ext-a/cfg.h"))
    );
    check_post_shard(&v);
}

// ----- N2 (§5.3, work package WP-135): every found lookup of the map parse
// leads where it led, and the inputs that were one file are one file.

fn led(place: &Path, now: &Path, then: &Path) -> String {
    format!(
        "pre-image: {} now leads to {}, not to {} (run `slip parse` again)",
        place.display(),
        now.display(),
        then.display()
    )
}

fn merged(a: &Path, b: &Path) -> String {
    format!(
        "pre-image: {} and {} are one file now, two at the map phase (run `slip parse` again)",
        a.display(),
        b.display()
    )
}

fn separated(a: &Path, b: &Path) -> String {
    format!(
        "pre-image: {} and {} were one file at the map phase, two now (run `slip parse` again)",
        a.display(),
        b.display()
    )
}

/// `lnk` (outside the roots) leads to `ext-a` at the map phase; `a.cpp`
/// includes `<cfg.h>` with `-I` the path `dir`, which reaches `lnk`.
fn retarget_tree(name: &str, dir: impl Fn(&Tree) -> PathBuf) -> (Tree, Observer) {
    let tree = Tree::new(name, &[("a.cpp", CFG_PRE)]);
    write(&tree.post.join("a.cpp"), CFG_POST);
    write(&tree.base.join("ext-a/cfg.h"), "#define USE_NEW 0\n");
    write(&tree.base.join("ext-b/cfg.h"), "#define USE_NEW 1\n");
    link("ext-a", &tree.base.join("lnk"));
    let o = tree.observer_in(&tree.subject, &[arg("-I", &dir(&tree))]);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    (tree, o)
}

// A link retargeted to another link that leads to the same directory: the
// place leads to the same real file. Not refused (no edit: verified).
#[test]
fn n2_link_retargeted_to_the_same_file() {
    let tree = Tree::new("n2-same", &[("a.cpp", CFG_PRE)]);
    write(&tree.base.join("ext-a/cfg.h"), "#define USE_NEW 0\n");
    link("ext-a", &tree.base.join("lnk"));
    link("ext-a", &tree.base.join("lnk2"));
    let o = tree.observer_in(&tree.subject, &[arg("-I", &tree.base.join("lnk"))]);
    tree.map(&o);
    std::fs::remove_file(tree.base.join("lnk")).unwrap();
    link("lnk2", &tree.base.join("lnk"));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
}

// A link in the subject root that leads outside, retargeted after the map
// phase in both trees (so G6 sees the same link in each): the place is
// under the subject root as written and is checked all the same.
#[test]
fn n2_place_under_the_subject_root_retargeted() {
    let tree = Tree::new("n2-subject-link", &[("a.cpp", CFG_PRE)]);
    write(&tree.post.join("a.cpp"), CFG_POST);
    write(&tree.base.join("ext-a/cfg.h"), "#define USE_NEW 0\n");
    write(&tree.base.join("ext-b/cfg.h"), "#define USE_NEW 1\n");
    // Relative targets: the same bytes in both trees.
    let to = |d: &str| format!("../{d}");
    link(&to("ext-a"), &tree.subject.join("lnk"));
    link(&to("ext-a"), &tree.post.join("lnk"));
    let o = tree.observer_in(&tree.subject, &[arg("-I", &tree.subject.join("lnk"))]);
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "pair: {}", reason(&v));
    for root in [&tree.subject, &tree.post] {
        std::fs::remove_file(root.join("lnk")).unwrap();
        link(&to("ext-b"), &root.join("lnk"));
    }
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    let (s, b) = (&tree.subject, &tree.base);
    assert_eq!(
        reason(&v),
        led(&s.join("lnk/cfg.h"), &b.join("ext-b/cfg.h"), &b.join("ext-a/cfg.h"))
    );
}

// The place spelled through the subject root, `s/../lnk/cfg.h` (the
// source's `"../lnk/cfg.h"` beside `s/a.cpp`; a command word spelled so is
// G5's to refuse): under it as written, outside it in fact. Refused.
#[test]
fn n2_place_spelled_through_the_subject_root() {
    let main = |c: &str| CFG_PRE.replace("<cfg.h>", "\"../lnk/cfg.h\"").replace("USE_NEW\n", c);
    let tree = Tree::new("n2-dotdot", &[("a.cpp", main("USE_NEW\n").as_str())]);
    write(&tree.post.join("a.cpp"), &main("!USE_NEW\n"));
    write(&tree.base.join("ext-a/cfg.h"), "#define USE_NEW 0\n");
    write(&tree.base.join("ext-b/cfg.h"), "#define USE_NEW 1\n");
    link("ext-a", &tree.base.join("lnk"));
    let o = tree.observer();
    let m = tree.map(&o);
    let place = tree.subject.join("../lnk/cfg.h");
    let found = m.found.as_ref().unwrap();
    assert!(found.places.iter().any(|p| p.path == bytes(&place)), "{found:?}");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "pair: {}", reason(&v));
    std::fs::remove_file(tree.base.join("lnk")).unwrap();
    link("ext-b", &tree.base.join("lnk"));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    let b = &tree.base;
    assert_eq!(reason(&v), led(&place, &b.join("ext-b/cfg.h"), &b.join("ext-a/cfg.h")));
}

// A link outside the roots retargeted into the subject root (which has a
// `cfg.h` there and in the post tree): refused, by whichever guard first.
#[test]
fn n2_link_retargeted_into_the_subject() {
    let (tree, o) = retarget_tree("n2-into", |t| t.base.join("lnk"));
    write(&tree.subject.join("inc/cfg.h"), "#define USE_NEW 1\n");
    write(&tree.post.join("inc/cfg.h"), "#define USE_NEW 1\n");
    std::fs::remove_file(tree.base.join("lnk")).unwrap();
    link(tree.subject.join("inc").to_str().unwrap(), &tree.base.join("lnk"));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
}

// A link outside the roots that led into the subject root, retargeted out
// of it: refused.
#[test]
fn n2_link_retargeted_out_of_the_subject() {
    let tree = Tree::new("n2-out", &[("a.cpp", CFG_PRE), ("inc/cfg.h", "#define USE_NEW 0\n")]);
    write(&tree.post.join("a.cpp"), CFG_POST);
    write(&tree.base.join("ext-b/cfg.h"), "#define USE_NEW 1\n");
    link(tree.subject.join("inc").to_str().unwrap(), &tree.base.join("lnk"));
    let o = tree.observer_in(&tree.subject, &[arg("-I", &tree.base.join("lnk"))]);
    tree.map(&o);
    std::fs::remove_file(tree.base.join("lnk")).unwrap();
    link("ext-b", &tree.base.join("lnk"));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
}

// Without the record, fail closed.
#[test]
fn n2_map_shard_without_found() {
    let (tree, o, mut m) = cfg_tree("n2-none", CFG_PRE, CFG_PRE, &["ext"]);
    assert!(m.found.is_some());
    m.found = None;
    tree.put_map(&o, &m);
    let v = tree.verify(&o);
    assert_eq!(
        reason(&v),
        "pre-image: the map shard has no record of where its lookups led (run `slip parse` again)"
    );
}

// An absolute name the front end first read through another spelling:
// `Lookups::read` holds the first spelling only, but Kiln's log records a
// lookup by an absolute name since Kiln WP-2620 (in the pin since
// WP-066), so the absolute place is in `found` and its link retargeted is
// seen.
#[test]
fn n2_absolute_name_first_read_through_another_spelling() {
    let tree = Tree::new("n2-absolute", &[]);
    let abs = tree.base.join("lnk/cfg.h");
    let main = |cond: &str| {
        format!(
            "#include <cfg.h>\n#include \"{}\"\n#if {cond}\nint f() {{ return 2; }}\n#else\nint f() {{ return 1; }}\n#endif\n",
            abs.display()
        )
    };
    write(&tree.subject.join("a.cpp"), &main("USE_NEW"));
    write(&tree.post.join("a.cpp"), &main("!USE_NEW"));
    write(&tree.base.join("ext-a/cfg.h"), "#undef USE_NEW\n#define USE_NEW 0\n");
    write(&tree.base.join("ext-b/cfg.h"), "#undef USE_NEW\n#define USE_NEW 1\n");
    link("ext-a", &tree.base.join("lnk"));
    let o = tree.observer_in(&tree.subject, &[arg("-I", &tree.base.join("ext-a"))]);
    tree.map(&o);
    std::fs::remove_file(tree.base.join("lnk")).unwrap();
    link("ext-b", &tree.base.join("lnk"));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
}

// ----- G6 (§5.3): the links along the post parse's routes are the subject's

const G6_DEP: &str = "#pragma once\nnamespace old { struct D { int a; }; }\n";
const G6_MAIN: &str = "#include \"inc/d.h\"\nint f(old::D *d) { return d->a; }\n";

fn link(target: &str, at: &Path) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(target, at).unwrap();
}

/// A tree whose `a.cpp` includes `inc/d.h`; the subject's `inc` is made by
/// `subject`, the post tree's by `post`. The map shard is published.
fn g6_tree(name: &str, subject: impl Fn(&Path), post: impl Fn(&Path)) -> (Tree, Observer) {
    let tree = Tree::new(name, &[("a.cpp", G6_MAIN)]);
    subject(&tree.subject);
    post(&tree.post);
    let o = tree.observer();
    tree.map(&o);
    (tree, o)
}

fn dep_through_link(root: &Path) {
    write(&root.join("dep/d.h"), G6_DEP);
    link("dep", &root.join("inc"));
}

fn dep_as_directory(root: &Path) {
    write(&root.join("dep/d.h"), G6_DEP);
    write(&root.join("inc/d.h"), G6_DEP);
}

fn show(p: &Path) -> String {
    p.to_str().unwrap().to_owned()
}

// The review's probe (F1): `inc` a link in the subject, a real directory in
// the post tree (a copy that dereferenced links). The post file
// `post/inc/d.h` stands for `s/inc/d.h`, which is no real path of the
// subject: refused by G6 (ii), under rules and without.
#[test]
fn g6_link_in_subject_directory_in_post() {
    let (tree, o) = g6_tree("g6-probe", dep_through_link, dep_as_directory);
    let want = format!(
        "post-image: {} stands for {}, which the subject reaches through the link {}",
        show(&tree.post.join("inc/d.h")),
        show(&tree.subject.join("inc/d.h")),
        show(&tree.subject.join("inc"))
    );
    let v = tree.verify(&o);
    assert_eq!((kind(&v), reason(&v)), (VerdictKind::Unverifiable, want.as_str()));
    // The dependency's namespace relocated too, under a rule with `dep`
    // read-only: the shard that said `verified` before G6.
    write(&tree.post.join("inc/d.h"), &G6_DEP.replace("old", "fresh"));
    write(&tree.post.join("a.cpp"), &G6_MAIN.replace("old::", "fresh::"));
    let declared = Declared::new(vec![rename_ns("fresh", "old")], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(&["dep"])));
    let v = tree.verify_with(&o, &tree.params(declared)).unwrap();
    assert_eq!((kind(&v), reason(&v)), (VerdictKind::Unverifiable, want.as_str()));
}

// The mirror: a real directory in the subject, a link in the post tree:
// the post parse follows `post/inc`, which is a directory in the subject.
#[test]
fn g6_directory_in_subject_link_in_post() {
    let (tree, o) = g6_tree("g6-mirror", dep_as_directory, dep_through_link);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    let r = reason(&v);
    assert!(r.starts_with("post-image: "), "{r}");
    assert!(
        r.ends_with(&format!(
            " follows the link {}, which is a directory in the subject",
            show(&tree.post.join("inc"))
        )),
        "{r}"
    );
}

// One link in both trees, with one target: verified (no refusal).
#[test]
fn g6_same_link_in_both() {
    let (tree, o) = g6_tree("g6-same", dep_through_link, dep_through_link);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
}

// One link name, another target.
#[test]
fn g6_same_link_other_target() {
    let (tree, o) = g6_tree("g6-target", dep_through_link, |p: &Path| {
        write(&p.join("dep2/d.h"), G6_DEP);
        link("dep2", &p.join("inc"));
    });
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    let r = reason(&v);
    assert!(
        r.ends_with(&format!(
            " follows the link {}, which is a link to dep in the subject",
            show(&tree.post.join("inc"))
        )),
        "{r}"
    );
}

// A link the post tree adds where the subject has nothing: the subject
// includes `dep/d.h`, the post tree `inc/d.h` through a new link.
#[test]
fn g6_link_only_in_post() {
    let tree = Tree::new("g6-added", &[("a.cpp", &G6_MAIN.replace("inc/", "dep/"))]);
    write(&tree.subject.join("dep/d.h"), G6_DEP);
    dep_through_link(&tree.post);
    write(&tree.post.join("a.cpp"), G6_MAIN);
    let o = tree.observer();
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    let r = reason(&v);
    assert!(
        r.ends_with(&format!(
            " follows the link {}, which is missing in the subject",
            show(&tree.post.join("inc"))
        )),
        "{r}"
    );
}

// A link at the file itself: `inc/d.h -> ../dep/d.h`. The same link in
// both trees verifies; the post tree's real file at `inc/d.h` stands for a
// subject path that is the link: refused by (ii).
#[test]
fn g6_file_level_link() {
    let file_link = |root: &Path| {
        write(&root.join("dep/d.h"), G6_DEP);
        link("../dep/d.h", &root.join("inc/d.h"));
    };
    let (tree, o) = g6_tree("g6-file", file_link, file_link);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
    // One `Tree` at a time: each holds the tests' lock.
    drop(tree);
    let (tree, o) = g6_tree("g6-file-copy", file_link, dep_as_directory);
    let v = tree.verify(&o);
    assert_eq!(
        reason(&v),
        format!(
            "post-image: {} stands for {}, which the subject reaches through the link {}",
            show(&tree.post.join("inc/d.h")),
            show(&tree.subject.join("inc/d.h")),
            show(&tree.subject.join("inc/d.h"))
        )
    );
}

// A link on the main file's route: the observer compiles `s/src/a.cpp`,
// `src` a link to `real` in the subject and a real directory in the post
// tree.
#[test]
fn g6_link_on_the_main_route() {
    let main = "int f() { return 1; }\n";
    let tree = Tree::new("g6-main", &[]);
    write(&tree.subject.join("real/a.cpp"), main);
    link("real", &tree.subject.join("src"));
    write(&tree.post.join("real/a.cpp"), main);
    write(&tree.post.join("src/a.cpp"), main);
    let o = tree.observer_of("src/a.cpp", &[]);
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    let r = reason(&v);
    assert!(r.contains(&show(&tree.subject.join("src"))), "{r}");
}

// A link outside both roots (an include directory reached through a link,
// as system and build trees have them) is not G6's: the post parse follows
// it as the pre parse did, and the image verifies.
#[test]
fn g6_link_outside_the_roots() {
    let tree = Tree::new("g6-outside", &[("a.cpp", "#include <e.h>\nint f() { return E; }\n")]);
    write(&tree.base.join("ext-real/e.h"), "#define E 1\n");
    link("ext-real", &tree.base.join("ext"));
    let o = tree.observer_of("a.cpp", &[&arg("-I", &tree.base.join("ext"))]);
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
}

// A created file in a created directory: no refusal (its subject path does
// not exist, under real directories).
#[test]
fn g6_created_file_in_a_created_directory() {
    let tree = Tree::new("g6-created", &[("a.cpp", "int f() { return 1; }\n")]);
    write(&tree.post.join("new/dir/n.h"), "#pragma once\nint n();\n");
    write(&tree.post.join("a.cpp"), "#include \"new/dir/n.h\"\nint f() { return 1; }\n");
    let o = tree.observer();
    tree.map(&o);
    let v = tree.verify(&o);
    assert_ne!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
}

// WP-121 with G6: a G6 `unverifiable` shard under rules carries `binding`
// and `rule_use`, as G1's does (`g1_under_rules_keeps_the_sections`).
#[test]
fn g6_under_rules_keeps_the_sections() {
    let (tree, o) = g6_tree("g6-rules", dep_through_link, dep_as_directory);
    let params = tree.params(declared_of(&tree, rename_ns("fresh", "old"), &["dep"]));
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    assert!(reason(&v).contains(" which the subject reaches through the link "), "{}", reason(&v));
    check_sections_under_rules(&v, &params);
}

// ----- G6 (iii) (§5.3): a route that leaves a post root ends where the
// subject's does

/// The reviewer's layout (G6-F1, G6-F2): the subject `a/s`, the post tree
/// `b/post`, each with an outside directory `ext` beside it whose `k.h`
/// defines another macro; `a.cpp` is `main`.
fn g6_apart(name: &str, main: &str, flags: &[&str]) -> (Tree, Observer) {
    let tree = Tree::new_in(name, "a/s", "b/post", &[("a.cpp", main)]);
    write(&tree.base.join("a/ext/k.h"), "#pragma once\n#define K 1\n");
    write(&tree.base.join("b/ext/k.h"), "#pragma once\n#define K 1\n#define K2 1\n");
    let o = tree.observer_of("a.cpp", flags);
    (tree, o)
}

fn leaves_at(tree: &Tree, what: &str, here: &str, there: &str) -> String {
    format!(
        "post-image: {what}, which leaves the post root: {} here, {} from the subject",
        show(&tree.base.join(here)),
        show(&tree.base.join(there))
    )
}

// G6-F1: `inc -> ../ext` in both trees, the same bytes, two places.
#[test]
fn g6_relative_link_leaving_the_root() {
    let (tree, o) = g6_apart("g6-leave-link", "#include \"inc/k.h\"\nint f() { return K; }\n", &[]);
    link("../ext", &tree.subject.join("inc"));
    link("../ext", &tree.post.join("inc"));
    tree.map(&o);
    write(&tree.post.join("a.cpp"), "#include \"inc/k.h\"\nint f() { return K2; }\n");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    let what = format!("looks for inc/k.h in {}", show(&tree.post));
    assert_eq!(reason(&v), leaves_at(&tree, &what, "b/ext/k.h", "a/ext/k.h"));
}

// G6-F2: the same without a link: `#include "../ext/k.h"`.
#[test]
fn g6_relative_include_leaving_the_root() {
    let (tree, o) =
        g6_apart("g6-leave-inc", "#include \"../ext/k.h\"\nint f() { return K; }\n", &[]);
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    let what = format!("looks for ../ext/k.h in {}", show(&tree.post));
    assert_eq!(reason(&v), leaves_at(&tree, &what, "b/ext/k.h", "a/ext/k.h"));
}

// The sibling layout: `s` and `post-tree` side by side reach one `ext` by
// `../ext`, through a link and by an `#include`: one real path, verified.
#[test]
fn g6_sibling_reaches_the_same_outside() {
    let main = "#include \"inc/k.h\"\n#include \"../ext/j.h\"\nint f() { return K + J; }\n";
    let tree = Tree::new("g6-sibling", &[("a.cpp", main)]);
    write(&tree.base.join("ext/k.h"), "#pragma once\n#define K 1\n");
    write(&tree.base.join("ext/j.h"), "#pragma once\n#define J 1\n");
    link("../ext", &tree.subject.join("inc"));
    link("../ext", &tree.post.join("inc"));
    let o = tree.observer_of("a.cpp", &["-I../ext"]);
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
}

// A location tried and missing, which exists beside the subject only
// (`__has_include` reads nothing), then beside the post tree only: the
// place differs either way.
#[test]
fn g6_tried_location_beside_one_tree() {
    let main = "#if __has_include(\"../opt/o.h\")\nint f() { return 1; }\n#else\nint f() { return 2; }\n#endif\n";
    for (n, beside) in [(0, "a/opt/o.h"), (1, "b/opt/o.h")] {
        let (tree, o) = g6_apart(&format!("g6-tried-{n}"), main, &[]);
        write(&tree.base.join(beside), "#define O 1\n");
        tree.map(&o);
        let v = tree.verify(&o);
        assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
        let what = format!("looks for ../opt/o.h in {}", show(&tree.post));
        assert_eq!(reason(&v), leaves_at(&tree, &what, "b/opt/o.h", "a/opt/o.h"));
    }
}

// A directory of the search list that leaves the root through a link
// (`-Iinc`, `inc -> ../ext`), which no lookup reaches: `k.h` is found in
// `.` first. (A word of the command that leaves by `..` is rewritten to
// the subject's place, §5.1, and does not leave.)
#[test]
fn g6_search_directory_leaving_the_root() {
    let main = "#include <k.h>\nint f() { return K; }\n";
    let (tree, o) = g6_apart("g6-list", main, &["-I.", "-Iinc"]);
    for root in [&tree.subject, &tree.post] {
        write(&root.join("k.h"), "#define K 1\n");
        link("../ext", &root.join("inc"));
    }
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), leaves_at(&tree, "searches inc", "b/ext", "a/ext"));
}

// A link chain that leaves the root and comes back in: `inc -> ../ext/back`
// and `ext/back -> ../<root>/real` beside each tree. Back into its own
// tree on each side: verified. Back into the post tree's name from the
// subject's side (where no such directory is): refused.
#[test]
fn g6_link_chain_leaves_and_comes_back() {
    for (n, back) in [(0, None), (1, Some("../post/real"))] {
        let main = "#include \"inc/k.h\"\nint f() { return K; }\n";
        let (tree, o) = g6_apart(&format!("g6-back-{n}"), main, &[]);
        for (root, name) in [(&tree.subject, "s"), (&tree.post, "post")] {
            write(&root.join("real/k.h"), "#pragma once\n#define K 1\n");
            link("../ext/back", &root.join("inc"));
            let outside = root.parent().unwrap().join("ext/back");
            link(back.unwrap_or(&format!("../{name}/real")), &outside);
        }
        // What the subject's chain reaches when it names the post tree.
        write(&tree.base.join("a/post/real/k.h"), "#pragma once\n#define K 1\n");
        tree.map(&o);
        let v = tree.verify(&o);
        if back.is_none() {
            assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
        } else {
            assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
            let what = format!("looks for inc/k.h in {}", show(&tree.post));
            assert_eq!(reason(&v), leaves_at(&tree, &what, "b/post/real/k.h", "a/post/real/k.h"));
        }
    }
}

// A header in a subdirectory leaves through `..`: `sub/h.h` includes
// `../../ext/k.h`.
#[test]
fn g6_header_leaves_through_dot_dot() {
    let main = "#include \"sub/h.h\"\nint f() { return K; }\n";
    let (tree, o) = g6_apart("g6-sub", main, &[]);
    write(&tree.subject.join("sub/h.h"), "#include \"../../ext/k.h\"\n");
    write(&tree.post.join("sub/h.h"), "#include \"../../ext/k.h\"\n");
    tree.map(&o);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    let r = reason(&v);
    assert!(r.contains("../../ext/k.h"), "{r}");
    assert!(
        r.ends_with(&format!(
            " which leaves the post root: {} here, {} from the subject",
            show(&tree.base.join("b/ext/k.h")),
            show(&tree.base.join("a/ext/k.h"))
        )),
        "{r}"
    );
}

// Under rules, a G6 (iii) refusal keeps `binding` and `rule_use`.
#[test]
fn g6_leaving_under_rules_keeps_the_sections() {
    let main = "#include \"../ext/k.h\"\nnamespace old { int f() { return K; } }\n";
    let (tree, o) = g6_apart("g6-leave-rules", main, &[]);
    tree.map(&o);
    write(&tree.post.join("a.cpp"), &main.replace("old", "fresh"));
    let params = tree.params(declared_of(&tree, rename_ns("fresh", "old"), &[]));
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(kind(&v), VerdictKind::Unverifiable);
    assert!(reason(&v).contains(", which leaves the post root: "), "{}", reason(&v));
    check_sections_under_rules(&v, &params);
}

// ---------------------------------------------------------------------------
// WP-121: `binding` and `rule_use` under rules (spec/verify.md §9.1, §5.4)

/// A golden of `crates/slip_cli/tests/golden/`; `SLIP_BLESS=1` rewrites it.
fn golden(name: &str, actual: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name);
    if std::env::var_os("SLIP_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}; run with SLIP_BLESS=1 to create", path.display()));
    assert_eq!(actual, expected, "{name} differs from its golden; SLIP_BLESS=1 rewrites it");
}

/// The JSON rendering of a verify shard with what does not depend on this
/// crate taken out: the tree's directory is `<base>`, the map shard's
/// content id `<pre>`, the observer's id (a hash of a command naming
/// `<base>`) `<observer>`, the counters those of §7.2 only (the parse's and
/// the walk's are Kiln's and `slip_digest`'s), and no `digests` (the
/// walk's). Every section the shard has is in it, by name. A finding's
/// key and unit digests are the walk's too: a change of the digest scheme
/// moves them, and is re-blessed with it.
fn shard_view(tree: &Tree, v: &Shard, pre: Option<Digest>) -> String {
    let mut s = v.clone();
    s.counters.retain(|c| c.name.starts_with("verify."));
    s.digests = None;
    s.names = None;
    let mut text = slip_model::json::write_pretty(&s.to_json()).unwrap();
    text = text.replace(tree.base.to_str().unwrap(), "<base>");
    text = text.replace(&v.observer.to_string(), "<observer>");
    if let Some(pre) = pre {
        text = text.replace(&pre.to_string(), "<pre>");
    }
    text
}

// spec/verify.md §4 step 3, §7.2 (WP-155, fix round): a requalified call
// that no longer considers a candidate whose default argument
// instantiated `Tr<lib::X>::r = note()` gives `derived_only_pre`; the
// edit the other way gives `derived_only_post`. Each kind's counter, and
// its `.emitted` one, is exactly the side's: swapping the two fails.
#[test]
fn s4_3_emitted_counters_by_side() {
    const Q4: &str = "inline int note() { return 0; }\n\
        template <class T> struct Tr { static int r; };\n\
        template <class T> int Tr<T>::r = note();\n\
        namespace lib {\n\
        struct X {};\n\
        template <class T> auto probe() { return (void)&Tr<T>::r, 1; }\n\
        template <class T, int = sizeof(probe<T>())> void f(T, char);\n\
        }\n\
        void f(lib::X, long) {}\n\
        void use() { CALL(lib::X(), 0); }\n";
    let cases = [
        ("emitted-pre", "f", "::f", FindingKind::DerivedOnlyPre, [1, 0]),
        ("emitted-post", "::f", "f", FindingKind::DerivedOnlyPost, [0, 1]),
    ];
    for (name, pre, post, kind, [n_pre, n_post]) in cases {
        let tree = Tree::new(name, &[("a.cpp", &Q4.replace("CALL", pre))]);
        write(&tree.post.join("a.cpp"), &Q4.replace("CALL", post));
        let o = tree.observer();
        tree.map(&o);
        let v = tree.verify(&o);
        let verdict = v.verdict.as_ref().unwrap();
        assert_eq!(verdict.kind, VerdictKind::Mismatch, "{name}");
        let found: Vec<_> = verdict.findings.iter().filter(|f| f.kind == kind).collect();
        assert_eq!(found.len(), 1, "{name}: {:?}", verdict.findings);
        assert_eq!(found[0].name, "Tr<lib::X>::r::<definition>", "{name}");
        assert_eq!(counter(&v, "verify.findings.derived_only_pre"), Some(n_pre), "{name}");
        assert_eq!(counter(&v, "verify.findings.derived_only_post"), Some(n_post), "{name}");
        assert_eq!(counter(&v, "verify.derived.only_pre.emitted"), Some(n_pre), "{name}");
        assert_eq!(counter(&v, "verify.derived.only_post.emitted"), Some(n_post), "{name}");
    }
}

// §5.4, §9.1 (WP-121 item 3, WP-114 item 2): a job whose rule table is
// empty writes the shard it wrote before WP-121 with one section more,
// `binding` (WP-114): no `rule_use`, for each outcome. The golden was
// blessed on `main` before WP-121's code changed
// (spec/landed/verify/WP-121.md §3) and moved at WP-114 by exactly the
// `binding` member of each shard (spec/landed/verify/WP-114.md §2).
#[test]
fn s9_1_no_rules_shard_unchanged() {
    const PRE: &str = "int f() { return 1; }\nint g() { return f(); }\n";
    let cases: [(&str, Option<&str>, bool); 4] = [
        ("verified", None, true),
        ("mismatch", Some("int f() { return 2; }\nint g() { return f(); }\n"), true),
        ("diagnosed", Some("int f( { return 1; }\n"), true),
        ("unverifiable", None, false),
    ];
    let mut out = String::new();
    for (name, post, map) in cases {
        let tree = Tree::new(&format!("norules-{name}"), &[("a.cpp", PRE)]);
        if let Some(post) = post {
            write(&tree.post.join("a.cpp"), post);
        }
        let o = tree.observer();
        let pre = map.then(|| {
            tree.map(&o);
            tree.stored_map(&o).1
        });
        // `Declared::none()` (no `--declared`) and one with an exemption
        // and no rule (files need a rule, `spec/verify.md` §2).
        let exempting = Declared::new(vec![], vec![Digest([1; 32])], vec![], vec![]).unwrap();
        for declared in [Declared::none(), exempting] {
            let params = tree.params(declared);
            let v = tree.verify_with(&o, &params).unwrap();
            let want = slip_model::Binding { overlay: None, declared: params.declared_id, pre: 0 };
            assert_eq!(v.binding, Some(want), "{name}");
            assert!(v.rule_use.is_none(), "{name}");
        }
        let v = tree.verify(&o);
        out.push_str(name);
        out.push('\n');
        out.push_str(&shard_view(&tree, &v, pre));
        out.push('\n');
    }
    golden("verify-no-rules.txt", &out);
}

/// The declared changes of one rule, the subject owned, with
/// `readonly` files of it read-only.
fn declared_of(tree: &Tree, rule: Rule, readonly: &[&str]) -> Declared {
    Declared::new(vec![rule], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(readonly)))
}

const RELOCATE_PRE: &str =
    "namespace old { int f() { return 1; } }\nint g() { return old::f(); }\n";
const RELOCATE_POST: &str =
    "namespace fresh { int f() { return 1; } }\nint g() { return fresh::f(); }\n";

// §9.1, §5.4 (WP-121 items 1 and 2): under a rule table that is not
// empty, every shard the job writes has `binding` (no overlay, the
// declared changes' content id, the pre round), whatever its outcome; an
// `ok` one has `rule_use` (the rules' id, the walk's counts), a
// `diagnosed` one has none; a job that fails writes no shard (the
// coordinator's `failed` shard has no binding).
#[test]
fn s9_1_sections_per_outcome() {
    let rule = rename_ns("fresh", "old");
    let relocated = |tree: &Tree| declared_of(tree, rule.clone(), &[]);
    let used = vec![slip_model::agreement::Use { rule: 0, via: 1, direct: 0, kept_via: 0 }];
    let check = |tree: &Tree, v: &Shard, params: &Params, rule_use: bool| {
        let id = content_id(&params.declared.to_bytes()).unwrap();
        let want = slip_model::Binding { overlay: None, declared: id, pre: params.pre };
        assert_eq!(v.binding, Some(want), "{:?}", v.outcome);
        match &v.rule_use {
            Some(u) if rule_use => {
                assert_eq!(u.rules, params.declared.rules_id());
                assert_eq!(u.uses, used, "{}", tree.base.display());
            }
            None if !rule_use => {}
            other => panic!("rule_use {other:?} in {:?}", v.outcome),
        }
    };

    // `ok`, verified.
    let tree = Tree::new("sec-verified", &[("a.cpp", RELOCATE_PRE)]);
    write(&tree.post.join("a.cpp"), RELOCATE_POST);
    let o = tree.observer();
    tree.map(&o);
    let params = tree.params(relocated(&tree));
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
    check(&tree, &v, &params, true);
    // `ok`, unverifiable by a guard (P1: no map shard of round 5); the
    // binding names that round.
    let params5 = Params { closed_world: false, pre: 5, ..params.clone() };
    let v = tree.verify_with(&o, &params5).unwrap();
    assert_eq!(reason(&v), "pre-image: no map shard");
    check(&tree, &v, &params5, true);
    // A job that fails (the map shard altered): no shard at all.
    let path = tree.store.shard_path(&Digest([7; 32]), Phase::Map, 0, &o.id);
    let mut stored = std::fs::read(&path).unwrap();
    let last = stored.len() - 40;
    stored[last] ^= 1;
    std::fs::write(&path, &stored).unwrap();
    assert!(tree.verify_with(&o, &params).is_err());
    drop(tree);

    // `ok`, mismatch: the relocation and a changed body.
    let tree = Tree::new("sec-mismatch", &[("a.cpp", RELOCATE_PRE)]);
    write(&tree.post.join("a.cpp"), &RELOCATE_POST.replace("return 1", "return 2"));
    let o = tree.observer();
    tree.map(&o);
    let params = tree.params(relocated(&tree));
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(kind(&v), VerdictKind::Mismatch);
    check(&tree, &v, &params, true);
    drop(tree);

    // `diagnosed`: binding, no rule_use, no verdict.
    let tree = Tree::new("sec-diagnosed", &[("a.cpp", RELOCATE_PRE)]);
    write(&tree.post.join("a.cpp"), "namespace fresh { int f( { return 1; } }\n");
    let o = tree.observer();
    tree.map(&o);
    let params = tree.params(relocated(&tree));
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(v.outcome.status, Status::Diagnosed);
    assert!(v.verdict.is_none());
    check(&tree, &v, &params, false);
}

/// The exit status of `slip verify` for a run's verdict
/// (`spec/exec.md` §8.7).
fn exit_status(v: slip_verify::run::RunVerdict) -> u8 {
    match v {
        slip_verify::run::RunVerdict::Verified => 0,
        slip_verify::run::RunVerdict::NotVerified => 1,
        slip_verify::run::RunVerdict::Incomplete => 4,
    }
}

/// The run's report over the verify shards of `observers` (round 1, pre
/// round 0), each added with its map shard's status, as `slip verify`
/// adds them (`spec/exec.md` §8.7): what `slip verify` prints, short of
/// the executable (WP-053).
fn run_report(
    tree: &Tree,
    params: &Params,
    shards: &[(Observer, Shard)],
) -> slip_verify::run::Report {
    use slip_cli::ownership_fold::OwnershipFolder;
    use slip_verify::run::{Header, Report};
    let header = Header {
        plan: Digest([7; 32]),
        round: 1,
        declared: params.declared_id,
        rules: params.declared.rules_id(),
        image: vec![(bytes(&tree.subject), bytes(&tree.post))],
        limit: params.limit as u64,
        locate: params.locate as u64,
        plan_observers: shards.len() as u64,
        run: b"runs/0001.run".to_vec(),
    };
    let mut r = Report::new(header, &params.declared);
    let mut folder = r.has_rules().then(|| OwnershipFolder::new(&tree.store));
    for (pos, (o, v)) in shards.iter().enumerate() {
        let (map, id) = tree.stored_map(o);
        let map = slip_verify::run::MapShard::Read { status: map.outcome.status, id };
        if let Some(f) = folder.as_mut() {
            f.add_observer(&mut r, pos as u64, &o.id, &o.main.path, Some(v), Some(map))
                .expect("ownership fold add_observer");
        } else {
            r.add_at(pos as u64, &o.id, &o.main.path, Some(v), Some(map));
        }
    }
    if let Some(f) = folder {
        let peak = f
            .finish(&mut r, params.limit, &|pos| {
                shards.get(pos as usize).map_or_else(Vec::new, |(o, _)| o.main.path.clone())
            })
            .expect("ownership fold finish");
        r.set_ownership_counters(peak.counters());
    }
    r
}

const RELOCATE_HEADER_PRE: &str =
    "namespace old { struct S { int x; }; inline int f(S s) { return s.x; } }\n";
const RELOCATE_U0: &str = "#include \"a.h\"\nint u0() { old::S s{1}; return f(s); }\n";
const RELOCATE_U1: &str = "#include \"a.h\"\nint u1() { return old::f(old::S{2}); }\n";

/// A relocation of `old` to `fresh` over two observers sharing `a.h`;
/// with `wrong`, `u1`'s edit also changes a value. Each observer's verify
/// shard, under the rule with `readonly` files of the subject read-only.
fn relocation(
    name: &str,
    wrong: bool,
    readonly: &[&str],
) -> (Tree, Params, Vec<(Observer, Shard)>) {
    let tree = Tree::new(
        name,
        &[("a.h", RELOCATE_HEADER_PRE), ("u0.cpp", RELOCATE_U0), ("u1.cpp", RELOCATE_U1)],
    );
    let fresh = |s: &str| s.replace("old", "fresh");
    write(&tree.post.join("a.h"), &fresh(RELOCATE_HEADER_PRE));
    write(&tree.post.join("u0.cpp"), &fresh(RELOCATE_U0));
    let u1 = fresh(RELOCATE_U1);
    write(&tree.post.join("u1.cpp"), &if wrong { u1.replace("S{2}", "S{3}") } else { u1 });
    let params = tree.params(declared_of(&tree, rename_ns("fresh", "old"), readonly));
    let mut shards = Vec::new();
    for main in ["u0.cpp", "u1.cpp"] {
        let o = tree.observer_of(main, &[]);
        tree.map(&o);
        let v = tree.verify_with(&o, &params).unwrap();
        shards.push((o, v));
    }
    (tree, params, shards)
}

// WP-121 item 5, §9.2, §9.3, `spec/exec.md` §8.7: a namespace relocation
// over two observers is `verified` in each, and the run is verified
// (status 0). WP-111: no observer is stale for the rule (nothing owned is
// left in `old`, nothing is kept: `direct` and `kept_via` 0), and no line
// says it is not checked (until WP-111 the rule was listed `unchecked`,
// which did not change the verdict). Before WP-121 both were `failed` (no
// `binding`, no `rule_use`) and the run incomplete (status 4). The wrong
// edit beside it: `mismatch`, not verified (status 1).
#[test]
fn s9_3_relocation_verified_over_two_observers() {
    use slip_verify::run::{RunVerdict, State};
    let (tree, params, shards) = relocation("reloc-right", false, &[]);
    for (o, v) in &shards {
        assert_eq!(kind(v), VerdictKind::Verified, "{}: {}", o.main.path.escape_ascii(), reason(v));
        let u = v.rule_use.as_ref().unwrap();
        assert!(u.uses.iter().all(|u| u.via > 0 && u.direct == 0 && u.kept_via == 0));
        assert!(u.kept.is_empty());
    }
    let r = run_report(&tree, &params, &shards);
    assert_eq!(r.states()[0], 2, "{}", r.error_lines());
    assert_eq!(r.verdict(), RunVerdict::Verified);
    assert_eq!(exit_status(r.verdict()), 0);
    assert_eq!((r.stale(), r.unused()), (&[][..], vec![]));
    let text = r.to_text();
    assert!(text.contains("agreement rules 1 stale 0 unused 0\n"), "{text}");
    assert!(!text.contains("not checked"), "{text}");
    assert_eq!(r.verdict_line(), "verdict verified");
    assert_eq!(r.error_lines(), "");
    drop(tree);

    let (tree, params, shards) = relocation("reloc-wrong", true, &[]);
    assert_eq!(kind(&shards[0].1), VerdictKind::Verified);
    assert_eq!(kind(&shards[1].1), VerdictKind::Mismatch);
    let r = run_report(&tree, &params, &shards);
    let at = |s: State| r.states()[State::ALL.iter().position(|&x| x == s).unwrap()];
    assert_eq!((at(State::Verified), at(State::Mismatch)), (1, 1));
    assert_eq!(r.verdict(), RunVerdict::NotVerified);
    assert_eq!(exit_status(r.verdict()), 1);
}

// WP-121 item 5, §2.1, §9.2: the job-level counterpart of WP-053's
// `s2_1_rule_naming_a_dependency_entity_matches_nothing`. The namespace
// is declared in a read-only file: no rule reaches a dependency entity,
// so the relocation is a real change in each observer (`mismatch`), the
// rule matched nothing (`unused`), and the run is not verified (status
// 1). Before WP-121 the observers were `failed` and the run incomplete
// (status 4) for want of `rule_use`, which hid the mismatches.
#[test]
fn s2_1_rule_on_a_dependency_entity_not_verified() {
    use slip_verify::run::{RunVerdict, State};
    let (tree, params, shards) = relocation("reloc-dep", false, &["a.h"]);
    for (_, v) in &shards {
        assert_eq!(kind(v), VerdictKind::Mismatch, "{}", reason(v));
    }
    let r = run_report(&tree, &params, &shards);
    let at = |s: State| r.states()[State::ALL.iter().position(|&x| x == s).unwrap()];
    assert_eq!((at(State::Mismatch), at(State::Failed)), (2, 0));
    assert_eq!(r.unused(), [0]);
    assert_eq!(r.verdict(), RunVerdict::NotVerified);
    assert_eq!(exit_status(r.verdict()), 1);
}

// WP-140 row (e), §2.1, §9.2: a relocation of `old` into `fresh`, which a
// read-only header also opens, over two observers: `u0` includes that
// header itself, `u1` sees its opening of `fresh` only through another
// read-only header. `fresh` has a unit in the owned view (keyed `old`, the
// namespace's one digest), so each observer is `verified`, with the same
// counts (`via` 1: the owned view's key matched the rule), and the run is
// verified. Until WP-140 each was `mismatch` (`removed old`, `via` 0).
#[test]
fn wp140_relocation_into_a_namespace_a_dependency_opens_over_two_observers() {
    use slip_verify::run::RunVerdict;
    let u0 = "#include \"dep/d.h\"\nnamespace old { inline int f0() { return 0; } }\nint u0() { return old::f0(); }\n";
    let u1 = "#include \"dep/w.h\"\nnamespace old { inline int f1() { return 1; } }\nint u1() { return old::f1(); }\n";
    let tree = Tree::new(
        "wp140-two-observers",
        &[
            ("dep/d.h", "namespace fresh { struct D {}; }\n"),
            ("dep/w.h", "#include \"d.h\"\n"),
            ("u0.cpp", u0),
            ("u1.cpp", u1),
        ],
    );
    write(&tree.post.join("u0.cpp"), &u0.replace("old", "fresh"));
    write(&tree.post.join("u1.cpp"), &u1.replace("old", "fresh"));
    let params = tree.params(declared_of(&tree, rename_ns("fresh", "old"), &["dep"]));
    let mut shards = Vec::new();
    for main in ["u0.cpp", "u1.cpp"] {
        let o = tree.observer_of(main, &[]);
        tree.map(&o);
        let v = tree.verify_with(&o, &params).unwrap();
        assert_eq!(kind(&v), VerdictKind::Verified, "{main}: {}", reason(&v));
        let u = v.rule_use.as_ref().unwrap();
        assert_eq!(
            u.uses,
            [slip_model::agreement::Use { rule: 0, via: 1, direct: 0, kept_via: 0 }]
        );
        shards.push((o, v));
    }
    let r = run_report(&tree, &params, &shards);
    assert_eq!(r.verdict(), RunVerdict::Verified, "{}", r.error_lines());
    assert_eq!((r.stale(), r.unused()), (&[][..], vec![]));
}

// WP-140 review F3: observers the edit did not touch that open the
// dependency's `fresh` only to specialise its template, or with an empty
// opening, hold nothing owned there: no owned view, so each is verified
// beside the observer that moves `old` (before the fix, `added fresh`).
#[test]
fn wp140_untouched_observers_that_open_the_dependency_namespace() {
    use slip_verify::run::RunVerdict;
    let u0 = "#include \"dep/d.h\"\nnamespace old { inline int f0() { return 0; } }\nint u0() { return old::f0(); }\n";
    let u1 = "#include \"dep/d.h\"\nnamespace fresh { template <> struct Trait<int> { static const int v = 2; }; }\nint u1() { return fresh::Trait<int>::v; }\n";
    let u2 = "#include \"dep/d.h\"\nnamespace fresh { }\nint u2() { return sizeof(fresh::D); }\n";
    let tree = Tree::new(
        "wp140-untouched",
        &[
            (
                "dep/d.h",
                "namespace fresh { struct D {}; template <class T> struct Trait { static const int v = 1; }; }\n",
            ),
            ("u0.cpp", u0),
            ("u1.cpp", u1),
            ("u2.cpp", u2),
        ],
    );
    write(&tree.post.join("u0.cpp"), &u0.replace("old", "fresh"));
    let params = tree.params(declared_of(&tree, rename_ns("fresh", "old"), &["dep"]));
    let mut shards = Vec::new();
    for (main, via) in [("u0.cpp", 1), ("u1.cpp", 0), ("u2.cpp", 0)] {
        let o = tree.observer_of(main, &[]);
        tree.map(&o);
        let v = tree.verify_with(&o, &params).unwrap();
        assert_eq!(kind(&v), VerdictKind::Verified, "{main}: {}", reason(&v));
        // A rule an observer did not use has no `Use` there.
        let want: Vec<_> = (via > 0)
            .then_some(slip_model::agreement::Use { rule: 0, via, direct: 0, kept_via: 0 })
            .into_iter()
            .collect();
        assert_eq!(v.rule_use.as_ref().unwrap().uses, want, "{main}");
        shards.push((o, v));
    }
    let r = run_report(&tree, &params, &shards);
    assert_eq!(r.verdict(), RunVerdict::Verified, "{}", r.error_lines());
    assert_eq!((r.stale(), r.unused()), (&[][..], vec![]));
}

// WP-140 review F1, pending WP-146: ownership differs between observers.
// `dep/d.h` declares `old::hook`, which u1 defines; u1 does not include the
// header, so there `hook` is owned and moves with `old` to `fresh::hook`,
// while u0, which includes it, calls the dependency's `old::hook`. Each
// observer is verified alone and the run is `Verified` today, but the
// program no longer links (`old::hook` has no definition). The run must
// not be verified. Rules cases `views/hook-definer-without-dependency`
// and `hook-user-with-dependency` hold each observer's answer.
#[test]
fn wp146_ownership_differs_between_observers_is_not_verified() {
    use slip_verify::run::RunVerdict;
    let u0 = "#include \"dep/d.h\"\nnamespace old { inline int f0() { return 0; } }\nint u0() { return old::f0() + old::hook(1); }\n";
    let u1 = "namespace old { int hook(int x) { return x; } }\n";
    let tree = Tree::new(
        "wp146-hook",
        &[
            ("dep/d.h", "namespace old { int hook(int); }\nnamespace fresh { struct D {}; }\n"),
            ("u0.cpp", u0),
            ("u1.cpp", u1),
        ],
    );
    write(
        &tree.post.join("u0.cpp"),
        "#include \"dep/d.h\"\nnamespace fresh { inline int f0() { return 0; } }\nint u0() { return fresh::f0() + old::hook(1); }\n",
    );
    write(&tree.post.join("u1.cpp"), &u1.replace("old", "fresh"));
    let params = tree.params(declared_of(&tree, rename_ns("fresh", "old"), &["dep"]));
    let mut shards = Vec::new();
    for main in ["u0.cpp", "u1.cpp"] {
        let o = tree.observer_of(main, &[]);
        tree.map(&o);
        let v = tree.verify_with(&o, &params).unwrap();
        shards.push((o, v));
    }
    let r = run_report(&tree, &params, &shards);
    assert_eq!(r.verdict(), RunVerdict::NotVerified, "{}", r.error_lines());
    let own = r.ownership().expect("ownership fold result");
    assert_eq!(own.total_conflicts, 1, "{}", r.to_text());
    assert_eq!(own.conflicts[0].kind, slip_verify::ownership::ConflictKind::Split);
    assert_eq!(own.conflicts[0].name, "old::hook(int)");
}

// WP-111 review, mutant R5: the job walks with `Declared.kept` (§9.2). An
// owned member left in `old` counts `direct` unless its key is kept; kept,
// it counts none and its key is seen. A job that passed no kept key would
// count `direct` 1 in both, and the kept run would be stale.
#[test]
fn s9_2_the_job_walks_with_kept() {
    use slip_model::keys::Key;
    let pre =
        "namespace old { int f() { return 1; } int g; }\nint u0() { return old::f() + old::g; }\n";
    let tree = Tree::new("kept-job", &[("u0.cpp", pre)]);
    write(
        &tree.post.join("u0.cpp"),
        "namespace fresh { int f() { return 1; } }\nnamespace old { int g; }\nint u0() { return fresh::f() + old::g; }\n",
    );
    let old =
        Key { parent: Parent::Root, kind: KeyKind::Namespace, name: ident("old"), disc: None };
    let g = Key {
        parent: Parent::Unit(old.id()),
        kind: KeyKind::Variable,
        name: ident("g"),
        disc: None,
    };
    for kept in [false, true] {
        let mut declared = declared_of(&tree, rename_ns("fresh", "old"), &[]);
        if kept {
            declared = declared.with_kept(vec![g.id()]).unwrap();
        }
        let params = tree.params(declared);
        let o = tree.observer_of("u0.cpp", &[]);
        tree.map(&o);
        let v = tree.verify_with(&o, &params).unwrap();
        assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
        let u = v.rule_use.as_ref().unwrap();
        let want =
            slip_model::agreement::Use { rule: 0, via: 1, direct: u64::from(!kept), kept_via: 0 };
        assert_eq!(u.uses, [want], "kept {kept}");
        let held = slip_model::agreement::KeptUse { index: 0, held: 1, via: 0, unfit: 0 };
        assert_eq!(u.kept, if kept { vec![held] } else { vec![] }, "kept {kept}");
    }
}

/// The rule renaming the class `from_post` at the root of the post-image
/// to `to_pre` of the pre-image.
fn rename_class(from_post: &str, to_pre: &str) -> Rule {
    Rule { kind: KeyKind::Class, ..rename_ns(from_post, to_pre) }
}

// WP-121 item 5, §9.2: a rename (a rule of kind `class`) over two
// observers, one of which still declares the old name itself and was not
// edited: each observer is `verified`, the second is stale for the rule
// (its `direct` is 1), and the run is not verified (status 1). The wrong
// edit beside it: `mismatch`.
#[test]
fn s9_2_rename_with_a_stale_observer() {
    use slip_verify::run::{RunVerdict, Stale, State};
    for wrong in [false, true] {
        let u0_pre = "#include \"a.h\"\nint u0() { S s{1}; return s.x; }\n";
        let u1 = "struct S { int y; };\nint u1() { S s{2}; return s.y; }\n";
        let tree = Tree::new(
            &format!("rename-{wrong}"),
            &[("a.h", "struct S { int x; };\n"), ("u0.cpp", u0_pre), ("u1.cpp", u1)],
        );
        write(&tree.post.join("a.h"), "struct T { int x; };\n");
        let u0_post = u0_pre.replace("S s", "T s");
        write(
            &tree.post.join("u0.cpp"),
            &if wrong { u0_post.replace("{1}", "{3}") } else { u0_post },
        );
        let params = tree.params(declared_of(&tree, rename_class("T", "S"), &[]));
        let mut shards = Vec::new();
        for main in ["u0.cpp", "u1.cpp"] {
            let o = tree.observer_of(main, &[]);
            tree.map(&o);
            shards.push((o.clone(), tree.verify_with(&o, &params).unwrap()));
        }
        let uses = |i: usize| shards[i].1.rule_use.as_ref().unwrap().uses.clone();
        let use_of = |via, direct| slip_model::agreement::Use { rule: 0, via, direct, kept_via: 0 };
        assert_eq!(uses(0), [use_of(1, 0)]);
        assert_eq!(uses(1), [use_of(0, 1)]);
        let want0 = if wrong { VerdictKind::Mismatch } else { VerdictKind::Verified };
        assert_eq!(kind(&shards[0].1), want0, "{}", reason(&shards[0].1));
        assert_eq!(kind(&shards[1].1), VerdictKind::Verified, "{}", reason(&shards[1].1));
        let r = run_report(&tree, &params, &shards);
        let at = |s: State| r.states()[State::ALL.iter().position(|&x| x == s).unwrap()];
        assert_eq!(at(State::Mismatch), u64::from(wrong));
        assert_eq!(
            r.stale(),
            [Stale { rule: 0, observer: shards[1].0.id, direct: 1, kept_via: 0 }]
        );
        assert!(r.unused().is_empty());
        assert!(r.to_text().contains("agreement rules 1 stale 1 unused 0\n"));
        assert_eq!(r.verdict(), RunVerdict::NotVerified);
        assert_eq!(exit_status(r.verdict()), 1);
    }
}

// ----- O2's second part, re-check round of WP-117: a recorded input is
// still its own real path (R1a), and the subject filter judges the path as
// recorded (R2).

const MERGE_HDR: &str =
    "#pragma once\n#ifndef SEEN\n#define SEEN\n#define V 1\n#else\n#undef V\n#define V 2\n#endif\n";
const MERGE_PRE: &str = "#include <a.h>\n#include <b.h>\n#if V == 2\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";
/// The edit that compensates `a.h` and `b.h` becoming one file (the
/// second include then skipped by `#pragma once`: `V` stays 1).
const MERGE_POST: &str = "#include <a.h>\n#include <b.h>\n#if V == 1\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";

/// `ext/a.h` and `ext/b.h` are two files of the same bytes, both read.
fn merge_tree(name: &str) -> (Tree, Observer, Shard) {
    cfg_tree_with(name, MERGE_PRE, MERGE_POST, &["ext"], |t| {
        write(&t.base.join("ext/a.h"), MERGE_HDR);
        write(&t.base.join("ext/b.h"), MERGE_HDR);
    })
}

fn moved(p: &Path, real: &Path) -> String {
    format!(
        "pre-image: {} now leads to {}, not the file the map parse read (run `slip parse` again)",
        p.display(),
        real.display()
    )
}

// R1, the pair: nothing changed since the map phase; the edit is seen.
#[test]
fn o2_merged_inputs_pair() {
    let (tree, o, _) = merge_tree("o2-merge-pair");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
}

// R1a: `ext/a.h` replaced by a symbolic link to the identical `ext/b.h`:
// same size and bytes, but its real path is now `ext/b.h`.
#[test]
fn o2_input_merged_by_symbolic_link() {
    let (tree, o, _) = merge_tree("o2-merge-symlink");
    let a = tree.base.join("ext/a.h");
    std::fs::remove_file(&a).unwrap();
    link("b.h", &a);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), moved(&a, &tree.base.join("ext/b.h")));
}

// R1b (WP-135's second attack): `ext/a.h` replaced by a hard link of the
// identical `ext/b.h`. Its path, size and bytes are as recorded, and the
// edit compensates the two becoming one file (the sums agree). N2 (ii)
// refuses: two inputs the map phase recorded as two files are one now.
#[test]
fn o2_inputs_merged_by_hard_link() {
    let (tree, o, m) = merge_tree("o2-merge-hardlink");
    assert_eq!(m.found.as_ref().unwrap().classes, Vec::<Vec<u64>>::new());
    let a = tree.base.join("ext/a.h");
    std::fs::remove_file(&a).unwrap();
    // Two names of one file (identity); neither is replaced afterwards
    // (spec/harness.md §11.4).
    std::fs::hard_link(tree.base.join("ext/b.h"), &a).unwrap();
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), merged(&a, &tree.base.join("ext/b.h")));
}

/// `a.cpp` embeds `ext/a.h` and `ext/b.h`, a hard link of it at the map
/// phase: two inputs (each a consulted path of its own real path; a hard
/// link of a file the preprocessor entered is that file's buffer, so only
/// consulted paths make two inputs of one file), one class.
const CONSULT: &str =
    "const char a[] = {\n#embed <a.h>\n};\nconst char b[] = {\n#embed <b.h>\n};\n";

fn hard_linked_tree(name: &str, main: &str) -> (Tree, Observer, Shard) {
    let tree = Tree::new(name, &[("a.cpp", main)]);
    write(&tree.base.join("ext/a.h"), MERGE_HDR);
    // Two names of one file (identity). The tests that separate them
    // replace `ext/b.h` by a new file of the same bytes, so a read of
    // `ext/a.h` that returns the new file's bytes on a mount that confuses
    // the names (spec/harness.md §11.4) returns the bytes it expects.
    std::fs::hard_link(tree.base.join("ext/a.h"), tree.base.join("ext/b.h")).unwrap();
    let ext = tree.base.join("ext");
    let o = tree.observer_in(&tree.subject, &[arg("-I", &ext), arg("--embed-dir=", &ext)]);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    (tree, o, m)
}

// Two inputs that are hard links of one another at the map phase and stay
// so: legitimate (deduplicated stores), verified.
#[test]
fn n2_hard_linked_inputs_that_stay() {
    let (tree, o, m) = hard_linked_tree("n2-hard-stay", CONSULT);
    let inputs = m.inputs.as_ref().unwrap();
    let at = |p: &str| inputs.iter().position(|f| f.path == bytes(&tree.base.join(p))).unwrap();
    let pair = (at("ext/a.h") as u64, at("ext/b.h") as u64);
    let class = vec![pair.0.min(pair.1), pair.0.max(pair.1)];
    assert_eq!(m.found.as_ref().unwrap().classes, vec![class]);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
}

// As above, the two separated after the map phase (a copy of equal bytes):
// refused by N2 (ii).
#[test]
fn n2_hard_linked_inputs_separated() {
    let (tree, o, _) = hard_linked_tree("n2-hard-split", CONSULT);
    let b = tree.base.join("ext/b.h");
    std::fs::remove_file(&b).unwrap();
    write(&b, MERGE_HDR);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), separated(&tree.base.join("ext/a.h"), &b));
}

// A hard link the front end read as one buffer (`#pragma once` skips the
// second include): one input, and the place `ext/b.h` led to it by
// identity. Kept: verified. Separated (equal bytes): refused by N2 (i).
#[test]
fn n2_hard_link_read_as_one_buffer() {
    let (tree, o, map) = hard_linked_tree("n2-hard-one", MERGE_PRE);
    let (a, b) = (tree.base.join("ext/a.h"), tree.base.join("ext/b.h"));
    let inputs = map.inputs.as_ref().unwrap();
    assert!(!inputs.iter().any(|f| f.path == bytes(&b)), "{inputs:?}");
    let found = map.found.as_ref().unwrap();
    let place = found.places.iter().find(|p| p.path == bytes(&b)).expect("ext/b.h found");
    assert_eq!(inputs[place.input as usize].path, bytes(&a));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
    std::fs::remove_file(&b).unwrap();
    write(&b, MERGE_HDR);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), led(&b, &b, &a));
}

/// The post tree's `x.h` stands for `#include "x.h"` and `#include <y.h>`
/// read as two files of `MERGE_HDR` (the second sets `V` to 2).
const SO_POST_HDR: &str = "#pragma once\n#define SEEN\n#define V 2\n";
const SO_MAIN: &str = "#include \"x.h\"\n#include <y.h>\n#if V == 2\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";

/// `s/x.h` (a subject input) and `ext/y.h` (an outside input), two files
/// of equal bytes at the map phase.
fn subject_outside_tree(name: &str) -> (Tree, Observer) {
    let tree = Tree::new(name, &[("a.cpp", SO_MAIN), ("x.h", MERGE_HDR)]);
    write(&tree.post.join("x.h"), SO_POST_HDR);
    write(&tree.base.join("ext/y.h"), MERGE_HDR);
    let o = tree.observer_in(&tree.subject, &[arg("-I", &tree.base.join("ext"))]);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    (tree, o)
}

/// The identity image's reason when its parse of the pre-image now does
/// not read `p` as the map parse did (R2: the parse now is not the map
/// phase's).
fn changed(p: &Path) -> String {
    format!("pre-image: {} changed since the map phase", p.display())
}

fn identity_params(tree: &Tree) -> Params {
    Params { image: Image::identity(), ..tree.params(Declared::none()) }
}

// The review's first finding: after the map phase `ext/y.h` is made a hard
// link of `s/x.h`. Where the post parse reads them (`post-tree/x.h` and
// `ext/y.h`) they are still two files; at the recorded paths, the
// pre-image now, they are one, and a map parse now enters one of them
// (the identity image's run, a parse of the pre-image now, finds that it
// does not read `ext/y.h` as the map parse did). N2 (ii) at the recorded
// paths refuses. Kills "the merge check skips a pair with a subject input".
#[test]
fn n2_outside_input_made_one_file_with_a_subject_input() {
    let (tree, o) = subject_outside_tree("n2-so-merge");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "pair: {}", reason(&v));
    let y = tree.base.join("ext/y.h");
    std::fs::remove_file(&y).unwrap();
    // Two names of one file (identity); neither is replaced afterwards
    // (spec/harness.md §11.4).
    std::fs::hard_link(tree.subject.join("x.h"), &y).unwrap();
    let pre_now = tree.verify_with(&o, &identity_params(&tree)).unwrap();
    assert_eq!(reason(&pre_now), changed(&y));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), merged(&y, &tree.subject.join("x.h")));
}

// A subject input and an outside one, one class at the map phase (both
// consulted by `#embed`); the post tree's `x.h` a copy: where the post
// parse reads them they are two files. Refused (decision (c)).
#[test]
fn n2_one_class_subject_and_outside_post_copy() {
    let main = "const char a[] = {\n#embed \"x.h\"\n};\nconst char b[] = {\n#embed <y.h>\n};\n";
    let tree = Tree::new("n2-so-class", &[("a.cpp", main), ("x.h", "abc\n")]);
    std::fs::create_dir_all(tree.base.join("ext")).unwrap();
    let y = tree.base.join("ext/y.h");
    // Two names of one file (identity); neither is replaced afterwards
    // (spec/harness.md §11.4).
    std::fs::hard_link(tree.subject.join("x.h"), &y).unwrap();
    let o = tree.observer_in(&tree.subject, &[arg("--embed-dir=", &tree.base.join("ext"))]);
    let m = tree.map(&o);
    assert_eq!(m.found.as_ref().unwrap().classes.len(), 1, "{:?}", m.found);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), separated(&y, &tree.subject.join("x.h")));
}

// Two subject inputs, `s/b.h` made a hard link of `s/a.h` (equal bytes)
// after the map phase. Their content checks pass and the post tree's two
// files are as they were, but a map parse now enters one of them (the
// identity image's run finds that it does not read `s/b.h` as the map
// parse did): the map shard is not what a map parse of the pre-image
// gives now. N2 (ii) at the recorded paths
// compares every pair, two subject inputs too, and refuses.
#[test]
fn n2_two_subject_inputs_made_one_file() {
    let main = MERGE_PRE.replace("<a.h>", "\"a.h\"").replace("<b.h>", "\"b.h\"");
    let tree = Tree::new(
        "n2-ss-merge",
        &[("a.cpp", main.as_str()), ("a.h", MERGE_HDR), ("b.h", MERGE_HDR)],
    );
    let o = tree.observer();
    let map = tree.map(&o);
    assert_eq!(map.outcome.status, Status::Ok, "{:?}", map.outcome);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "pair: {}", reason(&v));
    let (a, b) = (tree.subject.join("a.h"), tree.subject.join("b.h"));
    std::fs::remove_file(&b).unwrap();
    // Two names of one file (identity); neither is replaced afterwards
    // (spec/harness.md §11.4).
    std::fs::hard_link(&a, &b).unwrap();
    let pre_now = tree.verify_with(&o, &identity_params(&tree)).unwrap();
    assert_eq!(reason(&pre_now), changed(&b));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), merged(&a, &b));
}

// The re-check's third tree: after the map phase `ext/y.h` is made a hard
// link of the post tree's `x.h` (equal bytes: the edit is in `a.cpp`
// alone), the subject's `s/x.h` untouched: two files at the recorded
// paths, one where the post parse reads them.
// Refused by N2 (ii) where the post parse reads. Kills "the one-file-now
// check made only at the recorded paths".
#[test]
fn n2_outside_input_made_one_file_with_the_post_counterpart() {
    let tree = Tree::new("n2-so-post", &[("a.cpp", SO_MAIN), ("x.h", MERGE_HDR)]);
    write(&tree.base.join("ext/y.h"), MERGE_HDR);
    let o = tree.observer_in(&tree.subject, &[arg("-I", &tree.base.join("ext"))]);
    let map = tree.map(&o);
    assert_eq!(map.outcome.status, Status::Ok, "{:?}", map.outcome);
    let y = tree.base.join("ext/y.h");
    std::fs::remove_file(&y).unwrap();
    // Two names of one file (identity); neither is replaced afterwards
    // (spec/harness.md §11.4).
    std::fs::hard_link(tree.post.join("x.h"), &y).unwrap();
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), merged(&y, &tree.subject.join("x.h")));
}

// The re-check's fourth tree: `s/a.h` and `s/b.h`, two files of equal
// bytes (`#pragma once`); in the post tree `b.h` is a hard link of `a.h`
// and the edit compensates (`V == 1`). The post tree as verified must be
// the post tree as delivered, and a delivery that copies bytes makes them
// two files again: refused by N2 (ii) where the post parse reads, every
// pair. Kills "the post side compares only pairs with an outside member".
#[test]
fn n2_two_subject_inputs_made_one_file_in_the_post_tree() {
    let quoted = |t: &str| t.replace("<a.h>", "\"a.h\"").replace("<b.h>", "\"b.h\"");
    let (pre, post) = (quoted(MERGE_PRE), quoted(MERGE_POST));
    let tree =
        Tree::new("n2-ss-post", &[("a.cpp", pre.as_str()), ("a.h", MERGE_HDR), ("b.h", MERGE_HDR)]);
    write(&tree.post.join("a.cpp"), &post);
    let o = tree.observer();
    let map = tree.map(&o);
    assert_eq!(map.outcome.status, Status::Ok, "{:?}", map.outcome);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "pair: {}", reason(&v));
    std::fs::remove_file(tree.post.join("b.h")).unwrap();
    // Two names of one file (identity); neither is replaced afterwards
    // (spec/harness.md §11.4).
    std::fs::hard_link(tree.post.join("a.h"), tree.post.join("b.h")).unwrap();
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), merged(&tree.subject.join("a.h"), &tree.subject.join("b.h")));
}

// The re-check's first tree: `s/a.cpp` edited in place after the map
// phase, the post tree the planned edit of the subject as the map phase
// read it. Verified, rightly: the claim of a tree-form verdict is about
// the subject as the map phase read it (`spec/verify.md` §5.1, "The
// claim"); whether the subject on disk is still that subject is not part
// of it. The identity image, which parses the subject on disk, refuses.
#[test]
fn n2_subject_edited_in_place_after_the_map_phase() {
    let tree = Tree::new("n2-subject-edited", &[("a.cpp", "int f() { return 1; }\n")]);
    let o = tree.observer();
    tree.map(&o);
    let main = tree.subject.join("a.cpp");
    write(&main, "int f() { return 7; }\n");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
    let pre_now = tree.verify_with(&o, &identity_params(&tree)).unwrap();
    assert_eq!(reason(&pre_now), changed(&main));
}

// The re-check's second tree: a `cfg.h` created in the subject beside
// `a.cpp` after the map phase, where the map parse looked first and found
// nothing, shadowing `ext/cfg.h`. Verified, rightly (§5.1, "The claim": the
// subject as the map phase read it has nothing there). The identity image
// parses the subject on disk, which reads `s/cfg.h` where the map parse
// read `ext/cfg.h`: R2 refuses, "ext/cfg.h changed since the map phase"
// (the input the map parse read is not read as it was).
#[test]
fn n2_subject_header_created_after_the_map_phase() {
    let pre = format!("#include \"cfg.h\"\n{SEL_PRE}");
    let tree = Tree::new("n2-subject-created", &[("a.cpp", pre.as_str())]);
    write(&tree.base.join("ext/cfg.h"), "#define USE_NEW 0\n");
    let o = tree.observer_in(&tree.subject, &[arg("-I", &tree.base.join("ext"))]);
    tree.map(&o);
    write(&tree.subject.join("cfg.h"), "#define USE_NEW 1\n");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
    let pre_now = tree.verify_with(&o, &identity_params(&tree)).unwrap();
    assert_eq!(reason(&pre_now), changed(&tree.base.join("ext/cfg.h")));
}

// The review's second tree: `cfg.h` first spelled `w/ext-a/cfg.h`, then
// `w/lnk/cfg.h` (one buffer); `w/lnk` retargeted from `ext-a` to `ext-c`,
// whose `cfg.h` is a link to `ext-a/cfg.h` and whose `sub.h` differs. The
// edit swaps the includes and inverts the `#if`. Verified, and rightly:
// the verdict is about the trees now, and the pre-image now still reads
// `ext-a/sub.h` beside the first spelling (the identity image's run, the
// pre-image now against the map shard, is verified), while the post now
// reads `ext-c/sub.h` beside its first spelling `w/lnk/cfg.h`; the
// inverted `#if` gives `f` the same body in both.
#[test]
fn n2_first_spelling_moved_by_the_edit() {
    let pre = "#include <cfg.h>\n#include <lnk/cfg.h>\n#if USE_NEW\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";
    let post = "#include <lnk/cfg.h>\n#include <cfg.h>\n#if !USE_NEW\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";
    let tree = Tree::new("n2-first", &[("a.cpp", pre)]);
    write(&tree.post.join("a.cpp"), post);
    write(&tree.base.join("w/ext-a/cfg.h"), "#pragma once\n#include \"sub.h\"\n");
    write(&tree.base.join("w/ext-a/sub.h"), "#define USE_NEW 0\n");
    write(&tree.base.join("w/ext-c/sub.h"), "#define USE_NEW 1\n");
    link(tree.base.join("w/ext-a/cfg.h").to_str().unwrap(), &tree.base.join("w/ext-c/cfg.h"));
    link("ext-a", &tree.base.join("w/lnk"));
    let w = tree.base.join("w");
    let o = tree.observer_in(&tree.subject, &[arg("-I", &w.join("ext-a")), arg("-I", &w)]);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    std::fs::remove_file(w.join("lnk")).unwrap();
    link("ext-c", &w.join("lnk"));
    let pre_now = tree.verify_with(&o, &identity_params(&tree)).unwrap();
    assert_eq!(kind(&pre_now), VerdictKind::Verified, "{}", reason(&pre_now));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
}

const SEL_PRE: &str = "#if USE_NEW\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";
const SEL_POST: &str =
    "#if !USE_NEW\nint f() { return 2; }\n#else\nint f() { return 1; }\n#endif\n";

// A `__has_include` hit through a link retargeted since to a directory
// without the header: refused by N2 (i).
#[test]
fn n2_has_include_hit_retargeted_to_absent() {
    let cond = |c: &str| SEL_PRE.replace("USE_NEW", c);
    let tree = Tree::new("n2-hasinc", &[("a.cpp", cond("__has_include(<cfg.h>)").as_str())]);
    write(&tree.post.join("a.cpp"), &cond("!__has_include(<cfg.h>)"));
    write(&tree.base.join("ext-a/cfg.h"), "\n");
    std::fs::create_dir_all(tree.base.join("ext-b")).unwrap();
    link("ext-a", &tree.base.join("lnk"));
    let o = tree.observer_in(&tree.subject, &[arg("-I", &tree.base.join("lnk"))]);
    tree.map(&o);
    std::fs::remove_file(tree.base.join("lnk")).unwrap();
    link("ext-b", &tree.base.join("lnk"));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    let base = &tree.base;
    assert_eq!(
        reason(&v),
        led(&base.join("lnk/cfg.h"), &base.join("ext-b/cfg.h"), &base.join("ext-a/cfg.h"))
    );
}

/// `ext-a/cfg.h` and `ext-b/cfg.h` set `USE_NEW` to 0 and 1; `lnk` leads
/// to `ext-a` at the map phase and to `ext-b` after it.
fn retarget_after_map(tree: &Tree, o: &Observer, cfg: (&str, &str), file: &str) {
    write(&tree.base.join("ext-a").join(file), cfg.0);
    write(&tree.base.join("ext-b").join(file), cfg.1);
    link("ext-a", &tree.base.join("lnk"));
    let m = tree.map(o);
    assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
    std::fs::remove_file(tree.base.join("lnk")).unwrap();
    link("ext-b", &tree.base.join("lnk"));
}

// An absolute name that is its file's first spelling (a place from
// `Lookups::read`), through a link retargeted since: refused by N2 (i).
#[test]
fn n2_absolute_name_first_spelling() {
    let tree = Tree::new("n2-abs-first", &[]);
    let abs = tree.base.join("lnk/cfg.h");
    let main = |s: &str| format!("#include \"{}\"\n{s}", abs.display());
    write(&tree.subject.join("a.cpp"), &main(SEL_PRE));
    write(&tree.post.join("a.cpp"), &main(SEL_POST));
    let o = tree.observer();
    retarget_after_map(&tree, &o, ("#define USE_NEW 0\n", "#define USE_NEW 1\n"), "cfg.h");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    let base = &tree.base;
    assert_eq!(reason(&v), led(&abs, &base.join("ext-b/cfg.h"), &base.join("ext-a/cfg.h")));
}

// A quote name found beside the includer that is not its file's first
// spelling (a place from the log's `Found::Includer`), through a link
// retargeted since: refused by N2 (i).
#[test]
fn n2_includer_second_spelling() {
    let main = |s: &str| format!("#include <cfg.h>\n#include \"../lnk/cfg.h\"\n{s}");
    let tree = Tree::new("n2-inc-second", &[]);
    write(&tree.subject.join("a.cpp"), &main(SEL_PRE));
    write(&tree.post.join("a.cpp"), &main(SEL_POST));
    let o = tree.observer_in(&tree.subject, &[arg("-I", &tree.base.join("ext-a"))]);
    let cfg = ("#undef USE_NEW\n#define USE_NEW 0\n", "#undef USE_NEW\n#define USE_NEW 1\n");
    retarget_after_map(&tree, &o, cfg, "cfg.h");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    let base = &tree.base;
    let place = tree.subject.join("../lnk/cfg.h");
    assert_eq!(reason(&v), led(&place, &base.join("ext-b/cfg.h"), &base.join("ext-a/cfg.h")));
}

// A header the front end entered, `#embed`ed again by another spelling
// through a link retargeted since: the consulted path is the entered
// file's buffer, so it is no input and not in `Lookups::read`; the place
// is the log's `Found::Embed` alone. Refused by N2 (i). (An `#embed` of a
// resource not entered is a consulted path, in `Lookups::read` too.)
#[test]
fn n2_embed_of_an_entered_header_by_another_spelling() {
    let main = |n: &str| {
        format!(
            "#include <r.h>\nconst char b[] = {{\n#embed \"../lnk/r.h\"\n}};\nint g() {{ return {n}; }}\n"
        )
    };
    let tree = Tree::new("n2-embed-entered", &[]);
    write(&tree.subject.join("a.cpp"), &main("sizeof b"));
    write(&tree.post.join("a.cpp"), &main("sizeof b - 1"));
    let o = tree.observer_in(&tree.subject, &[arg("-I", &tree.base.join("ext-a"))]);
    retarget_after_map(&tree, &o, ("//\n", "///\n"), "r.h");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    let base = &tree.base;
    let place = tree.subject.join("../lnk/r.h");
    assert_eq!(reason(&v), led(&place, &base.join("ext-b/r.h"), &base.join("ext-a/r.h")));
}

// A place that leads to none of the inputs fails the map task's record.
#[test]
fn n2_record_place_to_no_input() {
    let r = slip_cli::negatives::record(vec![b"/nonexistent-n2/x.h".to_vec()], &[]);
    assert!(r.is_err(), "{r:?}");
}

// R2: the directory of an unread input (named by an `-I` word) replaced by
// a link to the subject root: G5 refuses the post parse's route.
#[test]
fn o2_unread_input_directory_linked_to_the_subject() {
    let (tree, o, _) = dropped_include("o2-unread-link-subject");
    let ext = tree.base.join("ext");
    std::fs::rename(&ext, tree.base.join("ext-old")).unwrap();
    link(tree.subject.to_str().unwrap(), &ext);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
}

// R2b: as R2, the link to a directory under the subject root.
#[test]
fn o2_unread_input_directory_linked_under_the_subject() {
    let (tree, o, _) = dropped_include("o2-unread-link-subject-dir");
    std::fs::create_dir_all(tree.subject.join("inc")).unwrap();
    std::fs::create_dir_all(tree.post.join("inc")).unwrap();
    let ext = tree.base.join("ext");
    std::fs::rename(&ext, tree.base.join("ext-old")).unwrap();
    link(tree.subject.join("inc").to_str().unwrap(), &ext);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
}

// R2's control: the directory removed: `is gone`.
#[test]
fn o2_unread_input_directory_removed() {
    let (tree, o, _) = dropped_include("o2-unread-dir-removed");
    std::fs::rename(tree.base.join("ext"), tree.base.join("ext-old")).unwrap();
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), left(&tree.base.join("ext/old.h"), "is gone"));
}

/// `a.cpp` reads `../ext/old.h` by name (no command word); the post
/// `a.cpp` no longer does.
const RELATIVE_PRE: &str = "#include \"../ext/old.h\"\nint f() { return 1; }\n";

// R2c: the directory replaced by a link to a directory under the subject
// root: `is gone` (and the pair, and the same with the link removed).
#[test]
fn o2_unread_relative_input_directory_linked_under_the_subject() {
    let (tree, o, _) =
        cfg_tree_with("o2-relative-link-subject-dir", RELATIVE_PRE, OLD_POST, &[], |t| {
            write(&t.base.join("ext/old.h"), "// v1\n");
            std::fs::create_dir_all(t.subject.join("inc")).unwrap();
        });
    std::fs::create_dir_all(tree.post.join("inc")).unwrap();
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Verified, "pair: {}", reason(&v));
    let ext = tree.base.join("ext");
    let gone = left(&ext.join("old.h"), "is gone");
    std::fs::rename(&ext, tree.base.join("ext-old")).unwrap();
    link(tree.subject.join("inc").to_str().unwrap(), &ext);
    let v = tree.verify(&o);
    assert_eq!((kind(&v), reason(&v)), (VerdictKind::Unverifiable, gone.as_str()));
    std::fs::remove_file(&ext).unwrap();
    let v = tree.verify(&o);
    assert_eq!((kind(&v), reason(&v)), (VerdictKind::Unverifiable, gone.as_str()));
}

// R2d: as R2c, the link to the subject root itself. Judged through the
// link, `ext/old.h` would be under the subject and skipped; it is judged
// as recorded, under no root, and it is gone.
#[test]
fn o2_unread_relative_input_directory_linked_to_the_subject() {
    let (tree, o, _) =
        cfg_tree_with("o2-relative-link-subject", RELATIVE_PRE, OLD_POST, &[], |t| {
            write(&t.base.join("ext/old.h"), "// v1\n");
        });
    let ext = tree.base.join("ext");
    std::fs::rename(&ext, tree.base.join("ext-old")).unwrap();
    link(tree.subject.to_str().unwrap(), &ext);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), left(&ext.join("old.h"), "is gone"));
}

// ----- N1, re-check round of WP-117 (R3): a search directory Kiln dropped
// as a duplicate of a listed one is a place as an absent one is.

/// `-Ia -Ilnk -Iext`, `lnk -> a` at the map phase (Kiln drops `lnk`);
/// `b/cfg.h` (`USE_NEW 1`) is there for a retarget.
fn duplicate_tree(name: &str) -> (Tree, Observer, Shard) {
    cfg_tree_with(name, CFG_PRE, CFG_POST, &["a", "lnk", "ext"], |t| {
        std::fs::create_dir_all(t.base.join("a")).unwrap();
        write(&t.base.join("b/cfg.h"), "#define USE_NEW 1\n");
        link("a", &t.base.join("lnk"));
    })
}

#[test]
fn n1_duplicate_directory_pair() {
    let (tree, o, m) = duplicate_tree("n1-duplicate-pair");
    let negatives = m.negatives.as_ref().unwrap();
    assert!(negatives.contains(&bytes(&tree.base.join("lnk/cfg.h"))), "{negatives:?}");
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{}", reason(&v));
}

// R3: `lnk` retargeted to `b` after the map phase: `lnk/cfg.h` appeared.
#[test]
fn n1_duplicate_directory_retargeted() {
    let (tree, o, _) = duplicate_tree("n1-duplicate-retargeted");
    std::fs::remove_file(tree.base.join("lnk")).unwrap();
    link("b", &tree.base.join("lnk"));
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), appeared(&tree.base.join("lnk/cfg.h")));
}

// ----- WP-114: `binding` in every shard, whatever the rules (spec/verify.md
// §9.1, §9.3)

/// The content id of the empty `DECL` container, `Declared::none()`'s
/// bytes: what `slip verify` with nothing declared publishes and gives
/// every job of the run as `Job.post.declared` (`spec/landed/verify/WP-114.md`
/// §1). A function of the format alone: it moves only with `DECL`'s.
const EMPTY_DECLARED: &str = "1df101a21fe96c2dbac45dc569ef03a35b2a1eed5ba122510a0f7413b44c1d6e";

/// Each job's shard as the worker returns it, published to the store and
/// read back (`spec/exec.md` §8.4): `pre` is the job's pre round.
fn worker_shard(tree: &Tree, o: &Observer, post: &Post) -> Shard {
    let mut task = PhaseTask::new(64, 16);
    let mut job = tree.job(o, Phase::Verify, 1);
    job.post = Some(post.clone());
    let v = task.run(&job).unwrap();
    tree.store.publish_shard(&job.plan, Phase::Verify, 1, &o.id, &v.to_bytes()).unwrap();
    let back = tree.store.read_shard(&job.plan, Phase::Verify, 1, &o.id).unwrap().unwrap();
    let back = Shard::from_bytes(&back).unwrap();
    back.validate().unwrap();
    assert_eq!(back, v);
    back
}

/// A case of `s9_1_binding_in_every_shard_read_back`.
type Case<'a> = (&'a str, &'a str, Option<&'a str>, Status, Option<VerdictKind>, u64);

// §9.1 (WP-114 item 1): every shard the task writes has `binding`, with or
// without rules, for every outcome (`ok` verified, mismatch and
// unverifiable, `diagnosed`, `rejected`): `overlay` absent, `declared` the
// job's `DECL`, `pre` the job's pre round. `rule_use` only in an `ok`
// shard under a rule table that is not empty. Read back from the store.
// With nothing declared, `declared` is the empty container's id, the same
// in every job.
#[test]
fn s9_1_binding_in_every_shard_read_back() {
    let empty = content_id(&Declared::none().to_bytes()).unwrap();
    assert_eq!(empty.to_string(), EMPTY_DECLARED);
    // (post-image before the relocation the rule declares, which is made
    // when there is a rule; extra flag; expected status and verdict kind;
    // pre round)
    let changed = RELOCATE_PRE.replace("return 1", "return 2");
    let cases: [Case; 5] = [
        ("verified", RELOCATE_PRE, None, Status::Ok, Some(VerdictKind::Verified), 0),
        ("mismatch", &changed, None, Status::Ok, Some(VerdictKind::Mismatch), 0),
        ("unverifiable", RELOCATE_PRE, None, Status::Ok, Some(VerdictKind::Unverifiable), 9),
        ("diagnosed", "namespace old { int f( }\n", None, Status::Diagnosed, None, 0),
        ("rejected", RELOCATE_PRE, Some("-fdiagnostics-color=bogus"), Status::Rejected, None, 0),
    ];
    for (name, post, flag, status, verdict, pre) in cases {
        for rules in [false, true] {
            let tree = Tree::new(&format!("every-{name}-{rules}"), &[("a.cpp", RELOCATE_PRE)]);
            let post = if rules { post.replace("old", "fresh") } else { post.to_owned() };
            write(&tree.post.join("a.cpp"), &post);
            let o = match flag {
                Some(f) => tree.observer_of("a.cpp", &[f]),
                None => tree.observer(),
            };
            tree.map(&o);
            let declared = if rules {
                declared_of(&tree, rename_ns("fresh", "old"), &[])
            } else {
                Declared::none()
            };
            let id = tree.store.publish_declared(&declared.to_bytes()).unwrap();
            if !rules {
                assert_eq!(id, empty);
            }
            let job = Post { pre, declared: id, image: tree.image().to_post() };
            let v = worker_shard(&tree, &o, &job);
            let what = format!("{name}, rules {rules}: {:?}", v.outcome);
            assert_eq!(v.outcome.status, status, "{what}");
            assert_eq!(v.verdict.as_ref().map(|v| v.kind), verdict, "{what}");
            let want = slip_model::Binding { overlay: None, declared: id, pre };
            assert_eq!(v.binding, Some(want), "{what}");
            let counted = rules && status == Status::Ok;
            assert_eq!(v.rule_use.is_some(), counted, "{what}");
            if let Some(u) = &v.rule_use {
                assert_eq!(u.rules, declared.rules_id(), "{what}");
            }
            assert!(v.spellings.is_none(), "{what}");
        }
    }
}

// §9.1, §9.3 (WP-114): the jobs of one run, each for another observer and
// each made by its own worker, write one `declared` and one `pre`, with
// and without rules.
#[test]
fn s9_1_jobs_of_one_run_write_one_binding() {
    for rules in [false, true] {
        let tree = Tree::new(
            &format!("one-binding-{rules}"),
            &[("a.h", RELOCATE_HEADER_PRE), ("u0.cpp", RELOCATE_U0), ("u1.cpp", RELOCATE_U1)],
        );
        let declared = if rules {
            declared_of(&tree, rename_ns("fresh", "old"), &[])
        } else {
            Declared::none()
        };
        let id = tree.store.publish_declared(&declared.to_bytes()).unwrap();
        let post = Post { pre: 0, declared: id, image: tree.image().to_post() };
        let mut bindings = Vec::new();
        for main in ["u0.cpp", "u1.cpp"] {
            let o = tree.observer_of(main, &[]);
            tree.map(&o);
            bindings.push(worker_shard(&tree, &o, &post).binding);
        }
        let want = slip_model::Binding { overlay: None, declared: id, pre: 0 };
        assert_eq!(bindings, [Some(want), Some(want)], "rules {rules}");
    }
}

// §9.3 (WP-114): the agreement accepts the task's own shards, under a
// rule table and under none; a shard of another run (another `declared`
// in the run's header) is `failed`, with the reason. Without rules the run
// is verified (status 0), its report M1's.
#[test]
fn s9_3_agreement_takes_the_jobs_own_shards() {
    use slip_verify::run::{RunVerdict, State};
    for rules in [false, true] {
        let tree = Tree::new(
            &format!("agree-{rules}"),
            &[("a.h", RELOCATE_HEADER_PRE), ("u0.cpp", RELOCATE_U0), ("u1.cpp", RELOCATE_U1)],
        );
        if rules {
            let fresh = |s: &str| s.replace("old", "fresh");
            write(&tree.post.join("a.h"), &fresh(RELOCATE_HEADER_PRE));
            write(&tree.post.join("u0.cpp"), &fresh(RELOCATE_U0));
            write(&tree.post.join("u1.cpp"), &fresh(RELOCATE_U1));
        }
        let declared = if rules {
            declared_of(&tree, rename_ns("fresh", "old"), &[])
        } else {
            Declared::none()
        };
        let params = tree.params(declared);
        let mut shards = Vec::new();
        for main in ["u0.cpp", "u1.cpp"] {
            let o = tree.observer_of(main, &[]);
            tree.map(&o);
            let v = tree.verify_with(&o, &params).unwrap();
            assert!(v.binding.is_some());
            shards.push((o, v));
        }
        let r = run_report(&tree, &params, &shards);
        assert_eq!(r.states()[0], 2, "rules {rules}: {}", r.error_lines());
        assert_eq!(r.verdict(), RunVerdict::Verified);
        assert_eq!(exit_status(r.verdict()), 0);
        assert_eq!(r.to_text().contains("agreement"), rules);

        // Another run: other declared changes (another content id).
        let other = Params { declared_id: Digest([0x5a; 32]), ..params.clone() };
        let r = run_report(&tree, &other, &shards);
        assert_eq!(r.states()[State::ALL.len() - 1], 2, "rules {rules}");
        assert_eq!(r.verdict(), RunVerdict::Incomplete);
        let mains: Vec<String> =
            shards.iter().map(|(o, _)| String::from_utf8(o.main.path.clone()).unwrap()).collect();
        assert_eq!(
            r.error_lines(),
            format!(
                "slip: failed: {}: the shard's binding is not this run's: its declared changes\n\
                 slip: failed: {}: the shard's binding is not this run's: its declared changes\n",
                mains[0], mains[1]
            )
        );
    }
}

// §9.3 (WP-114 item 5): a map shard republished between the job and the
// report (`Store::publish` renames over it; here a map shard of the same
// observer and round with other bytes): the verdict names the map shard
// it compared against, which the run no longer reads; the observer is
// `failed`, with the reason, and the run incomplete. Put back, the
// observer is `verified` again.
#[test]
fn s9_3_map_shard_republished_between_job_and_report() {
    use slip_verify::run::RunVerdict;
    let tree = Tree::new("map-republished", &[("a.cpp", RELOCATE_PRE)]);
    let o = tree.observer();
    tree.map(&o);
    let params = tree.params(Declared::none());
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(kind(&v), VerdictKind::Verified, "{}", reason(&v));
    let (map, was) = tree.stored_map(&o);
    let shards = [(o.clone(), v)];
    assert_eq!(run_report(&tree, &params, &shards).verdict(), RunVerdict::Verified);

    // The same map shard but for one counter: another content id.
    let mut other = map.clone();
    other.counters.push(slip_model::Counter { name: "zz.republished".to_owned(), value: 1 });
    other.counters.sort();
    let now = tree.put_map(&o, &other);
    assert_ne!(now, was);
    let r = run_report(&tree, &params, &shards);
    assert_eq!(r.verdict(), RunVerdict::Incomplete);
    assert_eq!(exit_status(r.verdict()), 4);
    let short = |d: &Digest| d.to_string()[..16].to_owned();
    assert_eq!(
        r.error_lines(),
        format!(
            "slip: failed: {}: the shard's verdict is verified: it was made against map shard \
             {}, not the run's {}\n",
            String::from_utf8(o.main.path.clone()).unwrap(),
            short(&was),
            short(&now)
        )
    );
    tree.put_map(&o, &map);
    assert_eq!(run_report(&tree, &params, &shards).verdict(), RunVerdict::Verified);
}

// WP-163 fix round 1 (F6): an `#embed` whose resolution differs between
// the pre- and the post-image. `--embed-dir=s/e --embed-dir=ext`: at the
// map phase `s/e` holds no `x.bin` and the embed reads `ext/x.bin`; the
// edit creates `e/x.bin` in the post tree, so the post parse reads it
// through the first `--embed-dir` (Kiln's lookup log records it as
// `Found::EmbedDir` since WP-2829, `slip_kiln::lookups::embed_read`).
// With other bytes the embedded array differs: the digests compare
// unequal (§5.2, the comparison of the sums), a mismatch, never
// `verified`; the truth (the edit applied to the subject) differs too.
// With the same bytes the program is the same and `verified` is right:
// G6 admits `post-tree/e/x.bin` as a created path under a real directory
// of the subject, and the comparison finds the sums equal.
#[test]
fn f6_embed_resolved_through_another_embed_dir() {
    for (post_bytes, expect) in [("2\n", VerdictKind::Mismatch), ("1\n", VerdictKind::Verified)] {
        let main = "const char a[] = {\n#embed <x.bin>\n};\nint f() { return a[0]; }\n";
        let tree = Tree::new("f6-embed-dir", &[("a.cpp", main)]);
        std::fs::create_dir_all(tree.subject.join("e")).unwrap();
        std::fs::create_dir_all(tree.post.join("e")).unwrap();
        write(&tree.base.join("ext/x.bin"), "1\n");
        let flags = [
            arg("--embed-dir=", &tree.subject.join("e")),
            arg("--embed-dir=", &tree.base.join("ext")),
        ];
        let o = tree.observer_in(&tree.subject, &flags);
        let m = tree.map(&o);
        assert_eq!(m.outcome.status, Status::Ok, "{:?}", m.outcome);
        write(&tree.post.join("e/x.bin"), post_bytes);
        let v = tree.verify(&o);
        assert_eq!(kind(&v), expect, "{post_bytes:?}: {}", reason(&v));
        assert_eq!(tree.truth_differs(&o, &m), expect == VerdictKind::Mismatch, "{post_bytes:?}");
    }
}

// §2.1 (WP-164): `still_there` and `as_recorded` resolve recorded paths
// through `slip_spelling::real_path`, so on a folding volume a recorded
// spelling that does not match disk is reported as moved (`still_there`) and
// is not skipped as a subject file (`as_recorded`).
#[test]
fn s2_1_still_there_and_as_recorded_on_folding_volume() {
    // test-scratch: one case owner: only this fixture creates a unique child of the checked root.
    let Some(root) = common::folding_volume("s2_1_still_there_and_as_recorded_on_folding_volume")
    else {
        return;
    };
    let tree = Tree::new_under(
        case_scratch::Scratch::new(&root, "wp052-wp164-still-there").unwrap(),
        "s",
        "post-tree",
        &[("a.cpp", "int f() { return 1; }\n")],
    );
    let o = tree.observer();
    let (map, _) = {
        tree.map(&o);
        tree.stored_map(&o)
    };

    // 1. `still_there`: outside file `ext/H.h` recorded under `ext/h.h`.
    let ext_disk = tree.base.join("ext/H.h");
    let ext_bytes = b"int h;\n";
    write(&ext_disk, std::str::from_utf8(ext_bytes).unwrap());
    let ext_lower = tree.base.join("ext/h.h");
    assert!(ext_lower.exists(), "the tree does not fold");
    let mut pre = map.clone();
    add_input(&mut pre, &ext_lower, ext_bytes);
    tree.put_map(&o, &pre);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), moved(&ext_lower, &ext_disk));

    // 2. `as_recorded`: subject file `s/Sub/x.h` recorded under `s/sub/x.h`.
    // `under_subject` is true by identity, so only `as_recorded` returning
    // false sends it to `still_there`.
    let sub_disk = tree.subject.join("Sub/x.h");
    let sub_bytes = b"int x;\n";
    write(&sub_disk, std::str::from_utf8(sub_bytes).unwrap());
    let sub_lower = tree.subject.join("sub/x.h");
    assert!(sub_lower.exists(), "the tree does not fold");
    let mut pre = map;
    add_input(&mut pre, &sub_lower, sub_bytes);
    tree.put_map(&o, &pre);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    assert_eq!(reason(&v), moved(&sub_lower, &sub_disk));
}

// `spec/edits.md` §2.1 (WP-1059): a new directory that gets the inode number
// of a removed one (ext4 gives it out again at once) is not read by the
// removed one's listing: `new<i>/h.h` is `new<i>/H.h` on disk, though the
// directory of its number listed `h.h`. Every round is checked, whichever
// number it gets: another test may take the number first.
#[test]
fn s2_1_new_directory_of_an_old_inode_on_folding() {
    // test-scratch: one case owner: only this fixture creates a unique child of the checked root.
    let Some(root) = common::folding_volume("s2_1_new_directory_of_an_old_inode_on_folding") else {
        return;
    };
    let scratch = case_scratch::Scratch::new(&root, "wp1059-inode").unwrap();
    let base = scratch.canonicalized().unwrap();
    for i in 0..16 {
        let old = base.join(format!("old{i}"));
        write(&old.join("h.h"), "int a;\n");
        assert_eq!(slip_spelling::real_path(&old.join("H.h")).unwrap(), old.join("h.h"));
        std::fs::remove_dir_all(&old).unwrap();
        let new = base.join(format!("new{i}"));
        write(&new.join("H.h"), "int b;\n");
        assert_eq!(slip_spelling::real_path(&new.join("h.h")).unwrap(), new.join("H.h"));
    }
}

// §2.1 (WP-164): `negatives::record` resolves places through
// `slip_spelling::real_path`, so on a folding volume a place in another case
// still matches the on-disk-spelled input by path rather than falling back to
// `by_id`'s first entry.
#[test]
fn s2_1_negatives_record_on_folding_volume() {
    use slip_cli::negatives::record;
    use slip_model::hash::content_digest;
    // test-scratch: one case owner: only this fixture creates a unique child of the checked root.
    let Some(root) = common::folding_volume("s2_1_negatives_record_on_folding_volume") else {
        return;
    };
    let tree = Tree::new_under(
        case_scratch::Scratch::new(&root, "wp052-wp164-neg-record").unwrap(),
        "s",
        "post-tree",
        &[("a.cpp", "int f() { return 0; }\n")],
    );
    let disk = tree.base.join("Sub/a.h");
    write(&disk, "int a;\n");
    let upper = tree.base.join("Sub/A.h");
    let lower = tree.base.join("sub/a.h");
    assert!(upper.exists() && lower.exists(), "the tree does not fold");
    let fref = |p: &Path| FileRef { path: bytes(p), size: 7, content: content_digest(b"int a;\n") };
    // Sorted by bytes: `Sub/A.h` (index 0) < `Sub/a.h` (index 1).
    let inputs = vec![fref(&upper), fref(&disk)];
    assert!(inputs[0].path < inputs[1].path);
    let found = record(vec![bytes(&lower)], &inputs).unwrap();
    assert_eq!(found.places.len(), 1);
    assert_eq!(found.places[0].input, 1, "must match on-disk spelling by path, not by_id[0]");
}

// §2.1 (WP-164): `negatives::found_moved` (`walk`) resolves both existing
// paths and deepest existing prefixes through `slip_spelling::real_path`.
#[test]
fn s2_1_negatives_walk_on_folding_volume() {
    use slip_cli::negatives::found_moved;
    use slip_model::hash::content_digest;
    use slip_model::{Found, FoundPlace};
    // test-scratch: one case owner: only this fixture creates a unique child of the checked root.
    let Some(root) = common::folding_volume("s2_1_negatives_walk_on_folding_volume") else {
        return;
    };
    let tree = Tree::new_under(
        case_scratch::Scratch::new(&root, "wp052-wp164-neg-walk").unwrap(),
        "s",
        "post-tree",
        &[("a.cpp", "int f() { return 0; }\n")],
    );
    let sub_a = tree.base.join("Sub/a.h");
    let other_b = tree.base.join("Other/b.h");
    write(&sub_a, "int a;\n");
    write(&other_b, "int b;\n");
    let other_b_lower = tree.base.join("other/b.h");
    assert!(other_b_lower.exists(), "the tree does not fold");
    let image =
        Image::new(vec![RootMap { subject: bytes(&tree.subject), post: bytes(&tree.post) }])
            .unwrap();

    // 1. Existing path: `other/b.h` leads to a different file, and the
    // refusal names its on-disk spelling `Other/b.h`.
    let inputs =
        vec![FileRef { path: bytes(&sub_a), size: 7, content: content_digest(b"int a;\n") }];
    let found = Found {
        places: vec![FoundPlace { path: bytes(&other_b_lower), input: 0 }],
        classes: Vec::new(),
    };
    let reason = found_moved(&mut image.resolver(), &found, &inputs).unwrap();
    assert!(
        reason.contains(&format!("now leads to {},", other_b.display())),
        "expected on-disk spelling {}: {reason}",
        other_b.display()
    );

    // 2. Deepest existing prefix: `Sub/gone.h` does not exist, and
    // `sub/gone.h` walks its existing prefix `Sub` to match `Sub/gone.h`.
    let sub_gone = tree.base.join("Sub/gone.h");
    let sub_gone_lower = tree.base.join("sub/gone.h");
    assert!(!sub_gone.exists());
    let inputs = vec![FileRef { path: bytes(&sub_gone), size: 0, content: content_digest(b"") }];
    let found = Found {
        places: vec![FoundPlace { path: bytes(&sub_gone_lower), input: 0 }],
        classes: Vec::new(),
    };
    assert_eq!(found_moved(&mut image.resolver(), &found, &inputs), None);
}

// §2.1 (WP-164 fix round 1): on an unlistable directory (`chmod 0o311`, with
// a non-ASCII file name so `slip_spelling` must list it even on a trusted
// non-folding volume), `still_there` reports `cannot be resolved` (naming the
// listing error, not "is gone") and `as_recorded` returns `false` so a subject
// file in an unlistable directory is refused rather than skipped.
#[test]
fn s2_1_still_there_and_as_recorded_on_unlistable_dir() {
    use std::os::unix::fs::PermissionsExt;

    struct Restore(PathBuf);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }

    let tree = Tree::new("wp164-unlistable", &[("a.cpp", "int f() { return 1; }\n")]);
    let o = tree.observer();
    tree.map(&o);
    let (map, _) = tree.stored_map(&o);

    // 1. Outside file in an unlistable directory: `still_there` reports the
    // real_path error detail, not "is gone".
    let ext_dir = tree.base.join("ext");
    let ext_file = ext_dir.join("caf\u{e9}.h");
    let ext_bytes = b"int h;\n";
    write(&ext_file, std::str::from_utf8(ext_bytes).unwrap());
    let mut pre = map.clone();
    add_input(&mut pre, &ext_file, ext_bytes);
    // On every host (WP-1058): each place leads to the input it led to, now one further on.
    let leads_to = |of: &Shard| -> Vec<Vec<u8>> {
        let (found, inputs) = (of.found.as_ref().unwrap(), of.inputs.as_ref().unwrap());
        found.places.iter().map(|p| inputs[p.input as usize].path.clone()).collect()
    };
    assert!(!leads_to(&map).is_empty());
    assert_eq!(leads_to(&pre), leads_to(&map), "the places were not moved with their inputs");
    let _g1 = Restore(ext_dir.clone());
    std::fs::set_permissions(&ext_dir, std::fs::Permissions::from_mode(0o311)).unwrap();
    if std::fs::read_dir(&ext_dir).is_ok() {
        eprintln!(
            "s2_1_still_there_and_as_recorded_on_unlistable_dir: skipped: uid can list chmod 0311"
        );
        return;
    }

    tree.put_map(&o, &pre);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    let r = reason(&v);
    assert!(
        r.contains("cannot be resolved:") && r.contains("cannot be listed"),
        "expected unlistable detail, got: {r}"
    );
    assert!(!r.contains("is gone since the map phase"), "{r}");

    // 2. Subject file in an unlistable directory: `under_subject` is true by
    // identity, and `as_recorded` returns false on the listing error so
    // `left_behind` checks it via `still_there` and refuses instead of
    // skipping.
    let sub_dir = tree.subject.join("unlisted");
    let sub_file = sub_dir.join("caf\u{e9}.h");
    let sub_bytes = b"int x;\n";
    write(&sub_file, std::str::from_utf8(sub_bytes).unwrap());
    let _g2 = Restore(sub_dir.clone());
    std::fs::set_permissions(&sub_dir, std::fs::Permissions::from_mode(0o311)).unwrap();

    let mut pre = map;
    add_input(&mut pre, &sub_file, sub_bytes);
    tree.put_map(&o, &pre);
    let v = tree.verify(&o);
    assert_eq!(kind(&v), VerdictKind::Unverifiable, "{}", reason(&v));
    let r = reason(&v);
    assert!(
        r.contains("cannot be resolved:") && r.contains("cannot be listed"),
        "expected unlistable detail, got: {r}"
    );
}

// WP-144 (against a wrong `verified`, test 1): `a.cpp` has the listed
// program-wide `acme::x`, `b.cpp` moves an external `legacy::x` to `acme::x`;
// the run is `NotVerified` (a mechanism that decided per observer or per file
// would wrongly verify it).
#[test]
fn wp144_existing_and_moved_collide_across_observers_is_not_verified() {
    use slip_cli::image::Side;
    use slip_model::ExistingUse;
    use slip_verify::run::{Header, MapShard, Report, RunVerdict};

    let tree = Tree::new(
        "wp144-collide",
        &[
            (
                "a.cpp",
                "namespace acme { int x() { return 1; } }\nnamespace legacy { int g() { return 2; } }\n",
            ),
            ("b.cpp", "namespace legacy { int x() { return 3; } int h() { return 4; } }\n"),
        ],
    );
    write(
        &tree.post.join("a.cpp"),
        "namespace acme { int x() { return 1; } int g() { return 2; } }\n",
    );
    write(
        &tree.post.join("b.cpp"),
        "namespace acme { int x() { return 3; } int h() { return 4; } }\n",
    );
    let oa = tree.observer_of("a.cpp", &[]);
    let ob = tree.observer_of("b.cpp", &[]);
    tree.map(&oa);
    tree.map(&ob);
    let (ma, first_map_id) = tree.stored_map(&oa);
    let (mb, second_map_id) = tree.stored_map(&ob);

    // Pre-image key of `acme::x()` from `a.cpp`.
    let x_key = tree
        .image()
        .parse(&oa, Side::Pre, Phase::Map, 0, |input| {
            slip_digest::records::records(
                input,
                &RuleTable::empty(),
                slip_digest::ReadOnly::EVERY_FILE,
                &[],
                &[],
                &[],
            )
            .unwrap()
        })
        .unwrap()
        .1
        .unwrap()
        .into_iter()
        .find(|r| r.name == "acme::x()")
        .expect("acme::x()")
        .id;

    let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(&[])))
        .with_existing(vec![x_key], vec![])
        .unwrap();
    declared.validate().unwrap();
    let params = tree.params(declared.clone());
    let va = tree.verify_with(&oa, &params).unwrap();
    let vb = tree.verify_with(&ob, &params).unwrap();

    assert_eq!(kind(&va), VerdictKind::Verified);
    assert_eq!(va.existing_use, Some(ExistingUse { existing: vec![0], local: Vec::new() }));
    assert_eq!(kind(&vb), VerdictKind::Mismatch);
    assert_eq!(vb.existing_use, Some(ExistingUse { existing: vec![0], local: Vec::new() }));

    let header = Header {
        plan: Digest([7; 32]),
        round: 1,
        declared: params.declared_id,
        rules: declared.rules_id(),
        image: Vec::new(),
        limit: 64,
        locate: 16,
        plan_observers: 2,
        run: Vec::new(),
    };
    let mut report = Report::new(header, &declared);
    report.add(
        &oa.id,
        &oa.main.path,
        Some(&va),
        Some(MapShard::Read { status: ma.outcome.status, id: first_map_id }),
    );
    report.add(
        &ob.id,
        &ob.main.path,
        Some(&vb),
        Some(MapShard::Read { status: mb.outcome.status, id: second_map_id }),
    );
    assert_eq!(report.verdict(), RunVerdict::NotVerified);
}

// WP-144 (against a wrong `verified`, test 3): the same shape as
// `wp144_existing_and_moved_collide_across_observers_is_not_verified` with
// `static` (`existing_local` naming `(key, a.cpp)`): both observers verify
// and the run is `Verified`.
#[test]
fn wp144_existing_local_two_observers_verified() {
    use slip_cli::image::Side;
    use slip_model::ExistingUse;
    use slip_model::declared::ExistingLocal;
    use slip_verify::run::{Header, MapShard, Report, RunVerdict};

    let tree = Tree::new(
        "wp144-local-ok",
        &[
            (
                "a.cpp",
                "namespace acme { static int x() { return 1; } }\nnamespace legacy { int g() { return 2; } }\nint ua() { return acme::x() + legacy::g(); }\n",
            ),
            (
                "b.cpp",
                "namespace legacy { static int x() { return 3; } int h() { return 4; } }\nint ub() { return legacy::x() + legacy::h(); }\n",
            ),
        ],
    );
    write(
        &tree.post.join("a.cpp"),
        "namespace acme { static int x() { return 1; } int g() { return 2; } }\nint ua() { return acme::x() + acme::g(); }\n",
    );
    write(
        &tree.post.join("b.cpp"),
        "namespace acme { static int x() { return 3; } int h() { return 4; } }\nint ub() { return acme::x() + acme::h(); }\n",
    );
    let oa = tree.observer_of("a.cpp", &[]);
    let ob = tree.observer_of("b.cpp", &[]);
    tree.map(&oa);
    tree.map(&ob);
    let (ma, first_map_id) = tree.stored_map(&oa);
    let (mb, second_map_id) = tree.stored_map(&ob);

    let x_key = tree
        .image()
        .parse(&oa, Side::Pre, Phase::Map, 0, |input| {
            slip_digest::records::records(
                input,
                &RuleTable::empty(),
                slip_digest::ReadOnly::EVERY_FILE,
                &[],
                &[],
                &[],
            )
            .unwrap()
        })
        .unwrap()
        .1
        .unwrap()
        .into_iter()
        .find(|r| r.name == "acme::x()")
        .expect("acme::x()")
        .id;

    let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(&[])))
        .with_existing(
            vec![],
            vec![ExistingLocal { key: x_key, file: bytes(&tree.subject.join("a.cpp")) }],
        )
        .unwrap();
    declared.validate().unwrap();
    let params = tree.params(declared.clone());
    let va = tree.verify_with(&oa, &params).unwrap();
    let vb = tree.verify_with(&ob, &params).unwrap();

    assert_eq!(kind(&va), VerdictKind::Verified);
    assert_eq!(va.existing_use, Some(ExistingUse { existing: Vec::new(), local: vec![0] }));
    assert_eq!(kind(&vb), VerdictKind::Verified);
    assert_eq!(vb.existing_use, None);

    let header = Header {
        plan: Digest([7; 32]),
        round: 1,
        declared: params.declared_id,
        rules: declared.rules_id(),
        image: Vec::new(),
        limit: 64,
        locate: 16,
        plan_observers: 2,
        run: Vec::new(),
    };
    let mut report = Report::new(header, &declared);
    report.add(
        &oa.id,
        &oa.main.path,
        Some(&va),
        Some(MapShard::Read { status: ma.outcome.status, id: first_map_id }),
    );
    report.add(
        &ob.id,
        &ob.main.path,
        Some(&vb),
        Some(MapShard::Read { status: mb.outcome.status, id: second_map_id }),
    );
    assert_eq!(report.verdict(), RunVerdict::Verified);
}

// WP-144 W1 + SF1 + WP-208 (regression test): a probe that aborts at
// `DEPTH_LIMIT` must NOT answer "not existing" and let a colliding
// `legacy::x(T65****) -> acme::x(T65****)` verify — AND under WP-208's
// height-checked memos, warming `y1..y65` in `a.cpp` cannot bypass
// `DEPTH_LIMIT` either. Instead, `x`'s key receives the probe-abort cause
// (`walk/depth`), making `a.cpp`, `b.cpp`, and `c.cpp` indeterminate on
// `x(T65****)` and the run `NotVerified`.
// - In `a.cpp`, even with `y1..y65` in `acme`, `acme::x(T65****)` fails closed
//   with `Mismatch` (WP-208: memo warming cannot bypass `DEPTH_LIMIT`).
// - In `b.cpp`, `acme` has no clean existing member or read-only opening, so
//   `acme`'s own classification (`stays`) also depends on `x`'s aborted probe:
//   `legacy`, `legacy::g()`, and `legacy::x(...)` are indeterminate while
//   unrelated global `w1..w65` are not.
// - In `c.cpp`, `acme` is cleanly decided by existing `acme::k()` and moved
//   `acme::g()`: ONLY `legacy::x(...)` is indeterminate — `acme`, `acme::k()`,
//   `legacy::g()`, `u()`, and `w1..w65` are NOT indeterminate (MF1 / SF1).
#[test]
#[allow(clippy::too_many_lines, reason = "3-observer end-to-end W1 + MF1 verify-job test")]
fn wp144_probe_abort_at_depth_limit_is_not_verified() {
    use slip_cli::image::Side;
    use slip_verify::run::{Header, MapShard, Report, RunVerdict};
    use std::fmt::Write as _;

    // `S<...<int>>` adds 3 depth levels per wrapper (`T1..T65` fit cleanly
    // under `DEPTH_LIMIT = 200`; `T65****` adds 4 pointer levels past
    // `DEPTH_LIMIT` deterministically without introducing an extra deep
    // template specialisation or making `w1..w65` / `T1..T65` indeterminate).
    let mut common = String::from("template<class T> struct S{};\ntypedef S<int> T1;\n");
    for i in 2..=65 {
        writeln!(common, "typedef S<T{}> T{i};", i - 1).unwrap();
    }
    for i in 1..=65 {
        writeln!(common, "void w{i}(T{i});").unwrap();
    }
    let mut ys = String::new();
    for i in 1..=65 {
        writeln!(ys, "  void y{i}(T{i});").unwrap();
    }

    let a_pre = format!(
        "{common}namespace legacy {{\n{ys}}}\nnamespace acme {{\n  int k() {{ return 7; }}\n  inline int x(T65****) {{ return 1; }}\n}}\n"
    );
    let a_post = format!(
        "{common}namespace acme {{\n{ys}  int k() {{ return 7; }}\n  inline int x(T65****) {{ return 1; }}\n}}\n"
    );
    let b_pre = format!(
        "{common}namespace legacy {{\n  inline int x(T65****) {{ return 3; }}\n  int g() {{ return 2; }}\n}}\n"
    );
    let b_post = format!(
        "{common}namespace acme {{\n  inline int x(T65****) {{ return 3; }}\n  int g() {{ return 2; }}\n}}\n"
    );
    let c_pre = format!(
        "{common}namespace acme {{\n  int k() {{ return 7; }}\n}}\nnamespace legacy {{\n  inline int x(T65****) {{ return 3; }}\n  int g() {{ return 2; }}\n}}\nint u() {{ return acme::k() + legacy::g(); }}\n"
    );
    let c_post = format!(
        "{common}namespace acme {{\n  int k() {{ return 7; }}\n  inline int x(T65****) {{ return 3; }}\n  int g() {{ return 2; }}\n}}\nint u() {{ return acme::k() + acme::g(); }}\n"
    );

    let tree =
        Tree::new("wp144-w1-depth", &[("a.cpp", &a_pre), ("b.cpp", &b_pre), ("c.cpp", &c_pre)]);
    write(&tree.post.join("a.cpp"), &a_post);
    write(&tree.post.join("b.cpp"), &b_post);
    write(&tree.post.join("c.cpp"), &c_post);
    let oa = tree.observer_of("a.cpp", &[]);
    let ob = tree.observer_of("b.cpp", &[]);
    let oc = tree.observer_of("c.cpp", &[]);
    tree.map(&oa);
    tree.map(&ob);
    tree.map(&oc);
    let (ma, first_map_id) = tree.stored_map(&oa);
    let (mb, second_map_id) = tree.stored_map(&ob);
    let (mc, third_map_id) = tree.stored_map(&oc);

    // Pre-image keys of `acme::x(T70)` and `acme::k()` from `a.cpp`.
    let a_recs = tree
        .image()
        .parse(&oa, Side::Pre, Phase::Map, 0, |input| {
            slip_digest::records::records(
                input,
                &RuleTable::empty(),
                slip_digest::ReadOnly::EVERY_FILE,
                &[],
                &[],
                &[],
            )
            .unwrap()
        })
        .unwrap()
        .1
        .unwrap();
    let x_key = a_recs.iter().find(|r| r.name.starts_with("acme::x(")).expect("acme::x(T70)").id;
    let k_key = a_recs.iter().find(|r| r.name == "acme::k()").expect("acme::k()").id;
    let mut existing = vec![x_key, k_key];
    existing.sort();

    let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(tree.files(&[])))
        .with_existing(existing, vec![])
        .unwrap();
    declared.validate().unwrap();
    let params = tree.params(declared.clone());
    let va = tree.verify_with(&oa, &params).unwrap();
    let vb = tree.verify_with(&ob, &params).unwrap();
    let vc = tree.verify_with(&oc, &params).unwrap();

    // WP-208: `y1..y65` cannot warm `T67` past `DEPTH_LIMIT`, so `a.cpp` also
    // fails closed with `Mismatch` (indeterminate on `acme::x(...)`).
    assert_eq!(kind(&va), VerdictKind::Mismatch, "{}", reason(&va));

    // `b.cpp` must NOT verify: probing `acme::x(T70)` aborts at `DEPTH_LIMIT`,
    // and `acme`'s own `stays` depended on it (`legacy`, `legacy::g()`, and
    // `legacy::x(...)` are indeterminate; unrelated `w1..w70` are not).
    assert_ne!(kind(&vb), VerdictKind::Verified, "W1: b.cpp must not verify!");
    assert_eq!(kind(&vb), VerdictKind::Mismatch, "{}", reason(&vb));
    let b_indet: Vec<&str> = vb
        .verdict
        .as_ref()
        .unwrap()
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::Indeterminate)
        .map(|f| f.name.as_str())
        .collect();
    assert!(
        b_indet.iter().any(|n| n.starts_with("legacy::x(")),
        "expected legacy::x(...) indeterminate in b.cpp, got: {b_indet:?}"
    );
    assert!(
        b_indet.contains(&"legacy") && b_indet.contains(&"legacy::g()"),
        "expected legacy and legacy::g() indeterminate in b.cpp (acme classification depended on abort), got: {b_indet:?}"
    );
    assert!(
        !b_indet.iter().any(|n| n.starts_with('w')),
        "unrelated global w* must not be indeterminate in b.cpp, got: {b_indet:?}"
    );

    // `c.cpp` must NOT verify either, and because `acme` is cleanly decided
    // (`acme::k()` sets `stays`/`holds[0]`, `acme::g()` sets `clean_holds_mapped`),
    // ONLY `legacy::x(...)` is indeterminate — NOT `acme`, `acme::k()`,
    // `legacy::g()`, or `u()`.
    assert_eq!(kind(&vc), VerdictKind::Mismatch, "{}", reason(&vc));
    let c_findings = &vc.verdict.as_ref().unwrap().findings;
    let c_indet: Vec<&str> = c_findings
        .iter()
        .filter(|f| f.kind == FindingKind::Indeterminate)
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(
        c_indet.len(),
        1,
        "expected ONLY legacy::x(...) indeterminate in c.cpp, got findings: {c_findings:?}"
    );
    assert!(
        c_indet[0].starts_with("legacy::x("),
        "expected legacy::x(...) indeterminate in c.cpp, got: {c_indet:?}"
    );
    assert_eq!(c_findings.len(), 1, "expected no other findings in c.cpp, got: {c_findings:?}");

    let header = Header {
        plan: Digest([7; 32]),
        round: 1,
        declared: params.declared_id,
        rules: declared.rules_id(),
        image: Vec::new(),
        limit: 64,
        locate: 16,
        plan_observers: 3,
        run: Vec::new(),
    };
    let mut report = Report::new(header, &declared);
    report.add(
        &oa.id,
        &oa.main.path,
        Some(&va),
        Some(MapShard::Read { status: ma.outcome.status, id: first_map_id }),
    );
    report.add(
        &ob.id,
        &ob.main.path,
        Some(&vb),
        Some(MapShard::Read { status: mb.outcome.status, id: second_map_id }),
    );
    report.add(
        &oc.id,
        &oc.main.path,
        Some(&vc),
        Some(MapShard::Read { status: mc.outcome.status, id: third_map_id }),
    );
    assert_eq!(report.verdict(), RunVerdict::NotVerified);
}

// WP-136 fix round 1 (item 3): `digest.invalid.unmarked > 0` on the pre-image
// map shard only (post-image = 0) is carried into the verify shard as
// `verify.invalid.unmarked.pre` and reported in `Report`'s text and JSON.
#[test]
fn wp136_pre_image_unmarked_invalid_reaches_report() {
    let tree = Tree::new("wp136_pre_unmarked", &[("a.cpp", "int f() { return 1; }\n")]);
    let o = tree.observer();
    tree.map(&o);
    let (mut map, _) = tree.stored_map(&o);
    if let Some(c) = map.counters.iter_mut().find(|c| c.name == "digest.invalid.unmarked") {
        c.value = 2;
    } else {
        map.counters
            .push(slip_model::Counter { name: "digest.invalid.unmarked".to_owned(), value: 2 });
        map.counters.sort();
    }
    tree.put_map(&o, &map);

    let params = tree.params(Declared::none());
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(kind(&v), VerdictKind::Verified);
    assert_eq!(counter(&v, "digest.invalid.unmarked"), Some(0));
    assert_eq!(counter(&v, "verify.invalid.unmarked.pre"), Some(2));

    let r = run_report(&tree, &params, &[(o, v)]);
    let text = r.to_text();
    assert!(
        text.contains("defect: unmarked invalid declarations: 2 in 1 observer(s)\n"),
        "expected unmarked invalid line in text report:\n{text}"
    );
    let j = slip_model::json::write_pretty(&r.to_json()).unwrap();
    assert!(
        j.contains("\"unmarked_invalid\"")
            && j.contains("\"observers\": 1")
            && j.contains("\"declarations\": 2"),
        "expected unmarked_invalid in JSON report:\n{j}"
    );
}

// WP-187 (and FR1 SF5): step-4 recording options are gated on both a relaxed
// site kind being enabled (`Relax::any_site_enabled()`) and a namespace rule
// being present in `Declared`. In production WP-187 (no site kind enabled),
// `step4_parse_options` leaves `written` and `pp_record` off so zero recording
// overhead is paid; when `sites_enabled == true`, a namespace rule enables both.
#[test]
fn wp187_step4_parse_options_and_production_invariance() {
    let empty = Declared::none();
    let ns_decl = Declared::new(vec![rename_ns("fresh", "old")], vec![], vec![], vec![]).unwrap();
    let cls_rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Class,
        name: Name::Identifier(b"B".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"A".to_vec()),
    };
    let cls_decl = Declared::new(vec![cls_rule], vec![], vec![], vec![]).unwrap();

    // WP-188 and WP-189: G-str and G-pat are on (`string_sites_enabled()` and
    // `set_sites_enabled()` are `true`). With no site kind enabled
    // (`sites_enabled == false`, e.g. tree form), `job_parse_options_for` leaves
    // `written` and `pp_record` off (SF5 / S2, kills B6).
    assert!(slip_digest::Relax::string_sites_enabled());
    assert!(slip_digest::Relax::set_sites_enabled());
    assert!(slip_digest::Relax::any_site_enabled());
    for decl in [&empty, &ns_decl, &cls_decl] {
        assert!(
            !slip_cli::verify_job::relaxed_active_for(decl, false),
            "relaxed_active_for(false) must be off (B6)"
        );
        let p = slip_cli::verify_job::job_parse_options_for(
            decl,
            slip_kiln::ParseOptions::default(),
            false,
        );
        assert!(
            !p.written && !p.written_refs && !p.decl_extents_only && !p.pp_record,
            "job_parse_options_for(false) leaves recording off (B6)"
        );
        let s4 = slip_cli::verify_job::step4_parse_options_for(decl, false);
        assert!(
            !s4.written && !s4.written_refs && !s4.decl_extents_only && !s4.pp_record,
            "with no site kind on, step4 leaves recording off"
        );
    }

    // With a site kind enabled (`sites_enabled == true`): on iff namespace rule present.
    assert!(!slip_cli::verify_job::relaxed_active_for(&empty, true));
    assert!(slip_cli::verify_job::relaxed_active_for(&ns_decl, true));
    assert!(!slip_cli::verify_job::relaxed_active_for(&cls_decl, true));
    let e_none = slip_cli::verify_job::job_parse_options_for(
        &empty,
        slip_kiln::ParseOptions::default(),
        true,
    );
    assert!(
        !e_none.written && !e_none.written_refs && !e_none.decl_extents_only && !e_none.pp_record
    );
    let e_ns = slip_cli::verify_job::job_parse_options_for(
        &ns_decl,
        slip_kiln::ParseOptions::default(),
        true,
    );
    assert!(!e_ns.written && !e_ns.decl_extents_only && e_ns.written_refs && e_ns.pp_record);
    let e_cls = slip_cli::verify_job::job_parse_options_for(
        &cls_decl,
        slip_kiln::ParseOptions::default(),
        true,
    );
    assert!(!e_cls.written && !e_cls.written_refs && !e_cls.decl_extents_only && !e_cls.pp_record);

    // Production (`set_sites_enabled() == true`, WP-189; WP-482 drops unused
    // `decl_extents`): step 4 records `written_refs` and `pp_record` iff a
    // namespace rule is present.
    let p_none = slip_cli::verify_job::step4_parse_options(&empty);
    assert!(
        !p_none.written && !p_none.written_refs && !p_none.decl_extents_only && !p_none.pp_record
    );
    let p_ns = slip_cli::verify_job::step4_parse_options(&ns_decl);
    assert!(!p_ns.written && !p_ns.decl_extents_only && p_ns.written_refs && p_ns.pp_record);
    let p_cls = slip_cli::verify_job::step4_parse_options(&cls_decl);
    assert!(!p_cls.written && !p_cls.written_refs && !p_cls.decl_extents_only && !p_cls.pp_record);

    // End-to-end verify job with a namespace rule, a StringLiteral (so B7's
    // forced `relax_on = true` in `post_walk` with `pp_record = false` emits
    // `digest.relax.no_tables.pp_record`), and a genuine mismatch (entering
    // step 4): production Relax admits no sites, writes no section 58, emits
    // no relax/relaxed counters, and keeps the verdict. The callee is in
    // parentheses, which is no site.
    let pre = "namespace old { void f(int); }\n\
               void sink(const char*);\n\
               template <class T> void pat(T x) { (old::f)(x); sink(\"hi\"); }\n\
               void g() { pat(1); }\n";
    let post = "namespace fresh { void f(int); void f(double); }\n\
                void sink(const char*);\n\
                template <class T> void pat(T x) { (fresh::f)(x); sink(\"hi\"); }\n\
                void g() { pat(1); }\n";
    let verdict = |name: &str, pre: &str, post: &str| {
        let tree = Tree::new(name, &[("a.cpp", pre)]);
        write(&tree.post.join("a.cpp"), post);
        let o = tree.observer();
        tree.map(&o);
        let declared = declared_of(&tree, rename_ns("fresh", "old"), &[]);
        let params = tree.params(declared);
        let v = tree.verify_with(&o, &params).unwrap();
        v.validate().unwrap();
        assert_eq!(kind(&v), VerdictKind::Mismatch);
        assert!(v.relaxed.is_none(), "production Relax must not write section 58");
        v
    };
    let v = verdict("wp187_prod", pre, post);
    assert!(
        v.counters
            .iter()
            .all(|c| !c.name.starts_with("digest.relax.") && !c.name.starts_with("verify.relaxed.")),
        "production Relax must not emit relax counters: {:?}",
        v.counters
    );

    // WP-973: a callee with a path is a site, since the other image can have it bare. An
    // image is digested without the other, so this is counted, and nothing else changes.
    let written = |text: &str| text.replace("(old::f)", "old::f").replace("(fresh::f)", "fresh::f");
    let v = verdict("wp973_prod", &written(pre), &written(post));
    let sites = v.counters.iter().find(|c| c.name == "digest.relax.sites.sets");
    assert_eq!(sites.map(|c| c.value), Some(1), "{:?}", v.counters);
}

// WP-189 end-to-end `slip_cli::verify_job::verify` test:
// - Observer 1 does not instantiate `pat` -> verify shard is `Verified` with section 58
//   `relaxed` carrying `rows == 0`, so `Report` alone reports 1 unwitnessed site!
// - Observer 2 instantiates `pat(adl::S{})` -> verify shard is `Verified` with section 58
//   carrying `rows >= 1`, and folding BOTH observers covers the header pattern!
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "end-to-end two-observer verify_job, cross-observer witness fold, and conclude test"
)]
fn wp189_verify_job_gpat_end_to_end_and_cross_observer_witness() {
    let dep = "namespace adl { struct S {}; int f(S) { return 7; } }\n\
               namespace acme { struct D {}; int f(D) { return 9; } }\n";
    let hdr_pre = "#include \"dep.h\"\n\
                   namespace legacy {\n\
                     template <class T> int pat(T x) { return f(x); }\n\
                   }\n";
    let hdr_post = "#include \"dep.h\"\n\
                    namespace acme {\n\
                      template <class T> int pat(T x) { return f(x); }\n\
                    }\n";
    let obs1_pre = "#include \"hdr.h\"\nint a() { return 1; }\n";
    let obs1_post = obs1_pre;
    let obs2_pre = "#include \"hdr.h\"\nint b() { return legacy::pat(adl::S{}); }\n";
    let obs2_post = "#include \"hdr.h\"\nint b() { return acme::pat(adl::S{}); }\n";

    let tree = Tree::new(
        "wp189_e2e",
        &[("dep.h", dep), ("hdr.h", hdr_pre), ("a.cpp", obs1_pre), ("b.cpp", obs2_pre)],
    );
    write(&tree.post.join("hdr.h"), hdr_post);
    write(&tree.post.join("a.cpp"), obs1_post);
    write(&tree.post.join("b.cpp"), obs2_post);

    let o1 = tree.observer_of("a.cpp", &[]);
    let o2 = tree.observer_of("b.cpp", &[]);
    let m1 = tree.map(&o1);
    let m2 = tree.map(&o2);
    let m1_id = content_id(&m1.to_bytes()).unwrap();
    let m2_id = content_id(&m2.to_bytes()).unwrap();

    let owned_files = Ownership {
        owned: vec![
            tree.subject.join("hdr.h").to_str().unwrap().as_bytes().to_vec(),
            tree.subject.join("a.cpp").to_str().unwrap().as_bytes().to_vec(),
            tree.subject.join("b.cpp").to_str().unwrap().as_bytes().to_vec(),
        ],
        readonly: vec![tree.subject.join("dep.h").to_str().unwrap().as_bytes().to_vec()],
    };
    let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(owned_files));
    let params = tree.params(declared.clone());
    let v1 = tree.verify_with(&o1, &params).unwrap();
    let v2 = tree.verify_with(&o2, &params).unwrap();
    v1.validate().unwrap();
    v2.validate().unwrap();

    assert_eq!(kind(&v1), VerdictKind::Verified, "uninstantiated observer verifies via step 2r");
    assert_eq!(kind(&v2), VerdictKind::Verified, "instantiated observer verifies via step 2r");
    let r1 = v1.relaxed.as_ref().expect("v1 has section 58 relaxed");
    let r2 = v2.relaxed.as_ref().expect("v2 has section 58 relaxed");
    assert_eq!(r1.len(), 1);
    assert_eq!(r2.len(), 1);
    assert_eq!(r1[0].changed[0].rows, 0, "observer 1 did not instantiate pat");
    assert!(r2[0].changed[0].rows >= 1, "observer 2 instantiated pat");
    assert_eq!(r1[0].pattern, r2[0].pattern, "same header pattern digest across observers");

    // Fold observer 1 alone -> unwitnessed == 1.
    let header1 = slip_verify::run::Header {
        plan: Digest([0; 32]),
        round: 1,
        declared: params.declared_id,
        rules: declared.rules_id(),
        image: vec![],
        limit: params.limit as u64,
        locate: params.locate as u64,
        plan_observers: 1,
        run: b"/run".to_vec(),
    };
    let mut rep1 = slip_verify::run::Report::new(header1, &declared);
    rep1.add_at(
        0,
        &v1.observer,
        &o1.main.path,
        Some(&v1),
        Some(slip_verify::run::MapShard::Read { status: Status::Ok, id: m1_id }),
    );
    assert!(rep1.has_unwitnessed_patterns());
    assert_eq!(rep1.patterns().unwitnessed.len(), 1);

    // Fold BOTH observers -> unwitnessed == 0!
    let header2 = slip_verify::run::Header {
        plan: Digest([0; 32]),
        round: 1,
        declared: params.declared_id,
        rules: declared.rules_id(),
        image: vec![],
        limit: params.limit as u64,
        locate: params.locate as u64,
        plan_observers: 2,
        run: b"/run".to_vec(),
    };
    let mut rep2 = slip_verify::run::Report::new(header2, &declared);
    rep2.add_at(
        0,
        &v1.observer,
        &o1.main.path,
        Some(&v1),
        Some(slip_verify::run::MapShard::Read { status: Status::Ok, id: m1_id }),
    );
    rep2.add_at(
        1,
        &v2.observer,
        &o2.main.path,
        Some(&v2),
        Some(slip_verify::run::MapShard::Read { status: Status::Ok, id: m2_id }),
    );
    assert!(!rep2.has_unwitnessed_patterns(), "observer 2 witnesses observer 1's header pattern");
    assert_eq!(rep2.patterns().accepted, 1);
    assert_eq!(rep2.patterns().observers, 2);
    // SF4: end-to-end verify_job report emits per-key `pattern_accepted` note.
    assert_eq!(rep2.patterns().notes.len(), 1);
    assert_eq!(rep2.patterns().notes[0].observers, 2);
    let txt2 = rep2.to_text();
    assert!(
        txt2.contains("note: pattern_accepted:"),
        "SF4 per-key note missing in e2e report:\n{txt2}"
    );
}

/// WP-189 FR1 MF1 (WA1) end-to-end `verify_job` test:
/// 1. Read-only `dep.h` declares `legacy::f(int)` + global `::f(long)` while
///    owned `hdr.h` moves `g(T)` from `legacy` to `acme` -> `VerdictKind::Mismatch`.
/// 2. Owned-but-pinned `pin.h` keeps `legacy::f(int)` in `legacy` while owned
///    `hdr.h` moves `g(T)` to `acme` -> `VerdictKind::Mismatch`.
/// 3. A read-only stayer in `dep.h` loses a mover (`own.h` moves
///    `legacy::f(M)` -> `acme::f(M)`): FR1 accepted it, WP-189 FR2 MF2 (WA-S)
///    refuses it, since the stayer's context did not move and an instantiation
///    outside the run (a `T` convertible to `M`) would lose `f(M)` ->
///    `VerdictKind::Mismatch`.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "end-to-end WA1 read-only, owned-pinned, and stayer-loses-mover verify_job cases"
)]
fn wp189_fr1_wa1_non_moving_source_members_refused_e2e() {
    // (1) Read-only source member (WA1 `a2.cpp` shape) -> Mismatch.
    {
        let dep = "namespace legacy { inline int f(int) { return 1; } }\n\
                   inline int f(long) { return 2; }\n\
                   namespace adl { struct S {}; inline int f(S) { return 3; } }\n";
        let hdr_pre = "#include \"dep.h\"\n\
                       namespace legacy { template <class T> int g(T t) { return f(t); } }\n";
        let hdr_post = "#include \"dep.h\"\n\
                        namespace acme { template <class T> int g(T t) { return f(t); } }\n";
        let main_pre = "#include \"hdr.h\"\nint u() { return legacy::g(adl::S{}); }\n";
        let main_post = "#include \"hdr.h\"\nint u() { return acme::g(adl::S{}); }\n";
        let tree = Tree::new(
            "wp189_fr1_wa1_ro",
            &[("dep.h", dep), ("hdr.h", hdr_pre), ("main.cpp", main_pre)],
        );
        write(&tree.post.join("hdr.h"), hdr_post);
        write(&tree.post.join("main.cpp"), main_post);
        let obs = tree.observer_of("main.cpp", &[]);
        let _ = tree.map(&obs);
        let owned = Ownership {
            owned: vec![
                tree.subject.join("hdr.h").to_str().unwrap().as_bytes().to_vec(),
                tree.subject.join("main.cpp").to_str().unwrap().as_bytes().to_vec(),
            ],
            readonly: vec![tree.subject.join("dep.h").to_str().unwrap().as_bytes().to_vec()],
        };
        let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(owned));
        let params = tree.params(declared);
        let v = tree.verify_with(&obs, &params).unwrap();
        v.validate().unwrap();
        assert_eq!(
            kind(&v),
            VerdictKind::Mismatch,
            "WA1 read-only source member must be Mismatch end-to-end"
        );
    }

    // (2) Owned-but-pinned source member -> Mismatch.
    {
        let dep = "inline int f(long) { return 2; }\n\
                   namespace adl { struct S {}; inline int f(S) { return 3; } }\n";
        let pin = "namespace legacy { inline int f(int) { return 1; } }\n";
        let hdr_pre = "#include \"dep.h\"\n#include \"pin.h\"\n\
                       namespace legacy { template <class T> int g(T t) { return f(t); } }\n";
        let hdr_post = "#include \"dep.h\"\n#include \"pin.h\"\n\
                        namespace acme { template <class T> int g(T t) { return f(t); } }\n";
        let main_pre = "#include \"hdr.h\"\nint u() { return legacy::g(adl::S{}); }\n";
        let main_post = "#include \"hdr.h\"\nint u() { return acme::g(adl::S{}); }\n";
        let tree = Tree::new(
            "wp189_fr1_wa1_pin",
            &[("dep.h", dep), ("pin.h", pin), ("hdr.h", hdr_pre), ("main.cpp", main_pre)],
        );
        write(&tree.post.join("hdr.h"), hdr_post);
        write(&tree.post.join("main.cpp"), main_post);
        let obs = tree.observer_of("main.cpp", &[]);
        let _ = tree.map(&obs);
        let owned = Ownership {
            owned: vec![
                tree.subject.join("pin.h").to_str().unwrap().as_bytes().to_vec(),
                tree.subject.join("hdr.h").to_str().unwrap().as_bytes().to_vec(),
                tree.subject.join("main.cpp").to_str().unwrap().as_bytes().to_vec(),
            ],
            readonly: vec![tree.subject.join("dep.h").to_str().unwrap().as_bytes().to_vec()],
        };
        let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(owned));
        let params = tree.params(declared);
        let v = tree.verify_with(&obs, &params).unwrap();
        v.validate().unwrap();
        assert_eq!(
            kind(&v),
            VerdictKind::Mismatch,
            "WA1 owned-but-pinned source member must be Mismatch end-to-end"
        );
    }

    // (3) Stayer loses a mover -> Mismatch (WP-189 FR2 MF2).
    {
        let dep = "namespace adl { struct S {}; inline int f(S) { return 3; } }\n\
                   namespace legacy { template <class T> int stayer(T t) { return f(t); } }\n";
        let own_pre = "namespace legacy { struct M {}; inline int f(M) { return 1; } }\n";
        let own_post = "namespace acme { struct M {}; inline int f(M) { return 1; } }\n";
        let main_pre = "#include \"own.h\"\n#include \"dep.h\"\n\
                        int u(legacy::M m) { return legacy::stayer(adl::S{}) + legacy::f(m); }\n";
        let main_post = "#include \"own.h\"\n#include \"dep.h\"\n\
                         int u(acme::M m) { return legacy::stayer(adl::S{}) + acme::f(m); }\n";
        let tree = Tree::new(
            "wp189_fr1_wa1_mover",
            &[("dep.h", dep), ("own.h", own_pre), ("main.cpp", main_pre)],
        );
        write(&tree.post.join("own.h"), own_post);
        write(&tree.post.join("main.cpp"), main_post);
        let obs = tree.observer_of("main.cpp", &[]);
        let _ = tree.map(&obs);
        let owned = Ownership {
            owned: vec![
                tree.subject.join("own.h").to_str().unwrap().as_bytes().to_vec(),
                tree.subject.join("main.cpp").to_str().unwrap().as_bytes().to_vec(),
            ],
            readonly: vec![tree.subject.join("dep.h").to_str().unwrap().as_bytes().to_vec()],
        };
        let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(owned));
        let params = tree.params(declared);
        let v = tree.verify_with(&obs, &params).unwrap();
        v.validate().unwrap();
        assert_eq!(
            kind(&v),
            VerdictKind::Mismatch,
            "a stayer that loses a mover must be refused end-to-end (MF2)"
        );
    }
}

/// WP-189 FR2 N-a end-to-end (re-check b's Y2 shape through `verify_job`). A read-only
/// `legacy::f(int)` in `dep.h` is held by the pre-image set of a moved
/// template; the edit drops that include and declares an owned `acme::f(int)`
/// (the same mapped key, so in `moved_keys`) after the template. The member
/// is read-only in the pre-image, so it is `scoped` 3 and the pair is
/// refused (in a header); were the pre-image to treat `dep.h` as owned, the
/// lost element would be `scoped` 2 and accepted. Out of the run `g(1)` binds
/// `legacy::f(int)` before and finds no `f` after.
#[test]
fn wp189_fr2_n_a_read_only_member_with_moved_key_refused_e2e() {
    let dep = "namespace legacy { inline int f(int) { return 1; } }\n";
    let adl = "namespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let tpl_pre = "#include \"dep.h\"\n#include \"adl.h\"\n\
                   namespace legacy { template <class T> int g(T t) { return f(t); } }\n";
    let tpl_post = "#include \"adl.h\"\n\
                    namespace acme { template <class T> int g(T t) { return f(t); } }\n\
                    namespace acme { inline int f(int) { return 1; } }\n";
    let main_pre = "#include \"tpl.h\"\nint u() { return legacy::g(adl::S{}); }\n";
    let main_post = "#include \"tpl.h\"\nint u() { return acme::g(adl::S{}); }\n";
    let tree = Tree::new(
        "wp189_fr2_n_a",
        &[("dep.h", dep), ("adl.h", adl), ("tpl.h", tpl_pre), ("main.cpp", main_pre)],
    );
    write(&tree.post.join("tpl.h"), tpl_post);
    write(&tree.post.join("main.cpp"), main_post);
    let obs = tree.observer_of("main.cpp", &[]);
    let _ = tree.map(&obs);
    let path = |f: &str| tree.subject.join(f).to_str().unwrap().as_bytes().to_vec();
    let owned = Ownership {
        owned: vec![path("tpl.h"), path("main.cpp")],
        readonly: vec![path("dep.h"), path("adl.h")],
    };
    let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(owned));
    let params = tree.params(declared);
    let v = tree.verify_with(&obs, &params).unwrap();
    v.validate().unwrap();
    let findings = &v.verdict.as_ref().expect("a verdict").findings;
    assert_eq!(kind(&v), VerdictKind::Mismatch, "N-a end-to-end: {findings:?}");
    assert!(
        findings.iter().any(|f| f.kind == FindingKind::Changed && f.name.contains("g(")),
        "the template's changed finding: {findings:?}"
    );
    assert!(
        !v.relaxed.as_ref().is_some_and(|r| r.iter().any(|a| a.name.contains("g("))),
        "the template is not accepted: {:?}",
        v.relaxed
    );
}

/// One `verify_job` run of `files` (pre) against `post` (the files that
/// change), observer `main.cpp`; `w.h` read-only, the rest owned.
fn wp189_fr3_run(name: &str, files: &[(&str, &str)], post: &[(&str, &str)]) -> (Tree, Shard) {
    let tree = Tree::new(name, files);
    for (f, text) in post {
        write(&tree.post.join(f), text);
    }
    let obs = tree.observer_of("main.cpp", &[]);
    let _ = tree.map(&obs);
    let path = |f: &str| tree.subject.join(f).to_str().unwrap().as_bytes().to_vec();
    let owned = Ownership {
        owned: files.iter().filter(|(f, _)| *f != "w.h").map(|(f, _)| path(f)).collect(),
        readonly: vec![path("w.h")],
    };
    let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(owned));
    let params = tree.params(declared);
    let v = tree.verify_with(&obs, &params).unwrap();
    v.validate().unwrap();
    (tree, v)
}

/// WP-189 FR3: the pre-image ownership `verify_job` passes to G-pat (kills
/// re-check b's Y3, `ReadOnlyFiles` not passed to the pre-image digest), and
/// the reorder case end to end.
///
/// FR3 makes a lost class-2 element (a mover, pre-image ownership known) pass
/// exactly where a lost class-3 one (a non-moving member) does: in the main
/// file only. So a lost element at a moved context no longer tells Y3 apart.
/// The kill is at a stayer instead: there pre-image ownership decides between
/// class 4 (an owned mover lost at a stayer: never passes) and class 3 (what
/// Y3 makes of it, every pre-image file read-only: passes in the main file).
/// 1. A stayer template in `main.cpp` (it stays in `legacy`) loses the owned
///    mover `f(int)` from `own.h`: out of the run `g(1)` binds `f(int)` 1
///    before and `::f(long)` 2 after -> `Mismatch`. Under Y3 it is accepted
///    by the main-file exemption -> `Verified`.
/// 2. The reorder shape (`.build/impl-189-fr2/cxx/reorder_mover.cpp`): the
///    template moves and the owned mover is declared after it instead of
///    before. In an owned header -> `Mismatch` (FR3 fails closed); in the main
///    file -> `Verified`, the changed site flagged `CHANGED_MAIN_FILE`.
#[test]
fn wp189_fr3_lost_mover_needs_pre_ownership_and_main_file_e2e() {
    use slip_model::relaxed::CHANGED_MAIN_FILE;
    let w = "inline int f(long) { return 2; }\n\
             namespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let not_accepted =
        |v: &Shard| !v.relaxed.as_ref().is_some_and(|r| r.iter().any(|a| a.name.contains("g(")));

    // (1) A stayer in the main file loses an owned mover.
    let stay = "#include \"own.h\"\n#include \"w.h\"\n\
                namespace legacy { template <class T> int g(T t) { return f(t); } }\n\
                int u() { return legacy::g(adl::S{}); }\n";
    let (_tree, v) = wp189_fr3_run(
        "wp189_fr3_stayer",
        &[
            ("w.h", w),
            ("own.h", "namespace legacy { inline int f(int) { return 1; } }\n"),
            ("main.cpp", stay),
        ],
        &[("own.h", "namespace acme { inline int f(int) { return 1; } }\n")],
    );
    let findings = &v.verdict.as_ref().expect("a verdict").findings;
    assert_eq!(kind(&v), VerdictKind::Mismatch, "stayer losing a mover: {findings:?}");
    assert!(not_accepted(&v), "the stayer is not accepted: {:?}", v.relaxed);

    // (2) The reorder shape, in an owned header and in the main file.
    let tpl_pre = "#include \"w.h\"\n\
                   namespace legacy { inline int f(int) { return 1; } }\n\
                   namespace legacy { template <class T> int g(T t) { return f(t); } }\n";
    let tpl_post = "#include \"w.h\"\n\
                    namespace acme { template <class T> int g(T t) { return f(t); } }\n\
                    namespace acme { inline int f(int) { return 1; } }\n";
    let use_pre = "int u() { return legacy::g(adl::S{}); }\n";
    let use_post = "int u() { return acme::g(adl::S{}); }\n";
    let (hdr_pre, hdr_post) =
        (format!("#include \"own.h\"\n{use_pre}"), format!("#include \"own.h\"\n{use_post}"));
    let (_tree, v) = wp189_fr3_run(
        "wp189_fr3_reorder_header",
        &[("w.h", w), ("own.h", tpl_pre), ("main.cpp", &hdr_pre)],
        &[("own.h", tpl_post), ("main.cpp", &hdr_post)],
    );
    let findings = &v.verdict.as_ref().expect("a verdict").findings;
    assert_eq!(kind(&v), VerdictKind::Mismatch, "reorder in a header: {findings:?}");
    assert!(
        findings.iter().any(|f| f.kind == FindingKind::Changed && f.name.contains("g(")),
        "the template's changed finding: {findings:?}"
    );
    assert!(not_accepted(&v), "the header template is not accepted: {:?}", v.relaxed);

    let (main_pre, main_post) = (format!("{tpl_pre}{use_pre}"), format!("{tpl_post}{use_post}"));
    let (_tree, v) = wp189_fr3_run(
        "wp189_fr3_reorder_main",
        &[("w.h", w), ("main.cpp", &main_pre)],
        &[("main.cpp", &main_post)],
    );
    let findings = &v.verdict.as_ref().expect("a verdict").findings;
    assert_eq!(kind(&v), VerdictKind::Verified, "reorder in the main file: {findings:?}");
    let r = v.relaxed.as_ref().expect("the relaxed section");
    assert!(
        r.iter()
            .any(|a| a.name.contains("g(")
                && a.changed.iter().any(|c| c.flags & CHANGED_MAIN_FILE != 0)),
        "accepted by the main-file exemption: {r:?}"
    );
}

/// One `verify_job` run of `files` (pre) against `post` (the files that
/// change), observer `main` compiled with `flags` (`-x`, `-include`, ...);
/// `w.h` read-only, the rest owned. `links`: `(link, target)` symbolic links
/// made in both trees.
fn wp189_fr4_run(
    name: &str,
    files: &[(&str, &str)],
    post: &[(&str, &str)],
    links: &[(&str, &str)],
    main: &str,
    flags: &[&str],
) -> (Tree, Shard) {
    let tree = Tree::new(name, files);
    for (f, text) in post {
        write(&tree.post.join(f), text);
    }
    for (link, target) in links {
        std::os::unix::fs::symlink(target, tree.subject.join(link)).unwrap();
        std::os::unix::fs::symlink(target, tree.post.join(link)).unwrap();
    }
    let flags: Vec<String> = flags
        .iter()
        .map(|f| {
            f.strip_prefix('@').map_or_else(
                || (*f).to_owned(),
                |rel| tree.subject.join(rel).to_str().unwrap().to_owned(),
            )
        })
        .collect();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let obs = tree.observer_of(main, &flags);
    let _ = tree.map(&obs);
    let path = |f: &str| tree.subject.join(f).to_str().unwrap().as_bytes().to_vec();
    let owned = Ownership {
        owned: files.iter().filter(|(f, _)| *f != "w.h").map(|(f, _)| path(f)).collect(),
        readonly: vec![path("w.h")],
    };
    let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(owned));
    let params = tree.params(declared);
    let v = tree.verify_with(&obs, &params).unwrap();
    v.validate().unwrap();
    (tree, v)
}

/// WP-189 FR4 ruling 1 end-to-end: the bug class "an exemption that rests on
/// who can see the main file", by build shape. The reorder shape (a lost
/// mover) is written in one owned file; each row is the observer that
/// compiles it, and the verdict. Clang proofs:
/// `.build/impl-189-fr2/cxx/fr4/run_fr4.log` (every out-of-run `g(1)` binds
/// 1 before, 2 after).
/// - `lib.cpp` compiled alone: `Verified` (the exemption; control).
/// - `all.cpp`, a database TU that `#include`s `lib.cpp` (V1): `Mismatch`.
/// - `main2.cpp` with `-include lib.cpp` (V2): `Mismatch`.
/// - `r.h` with `-x c++-header`, `-xc++-header`, `-x c++` (WA-c1), and with
///   `-x c++-header ... -o r.h.pch`: `Mismatch`.
/// - `link.cpp`, a symbolic link to `r.h` (V5): `Mismatch` (real path).
/// - `m.cppm` (module interface, WA-c2; the importer `-fmodule-file=m=` is
///   V4), `-x c++-module mi.cpp`: `Mismatch`.
#[test]
#[allow(clippy::too_many_lines, reason = "one row per build shape")]
fn wp189_fr4_main_file_exposure_by_build_shape_e2e() {
    use std::fmt::Write as _;

    use slip_model::relaxed::CHANGED_MAIN_FILE;

    type Row<'a> = (&'a str, &'a str, &'a str, &'a [&'a str], bool);
    let w = "#pragma once\ninline int f(long) { return 2; }\n\
             namespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let pre = "namespace legacy { inline int f(int) { return 1; } }\n\
               namespace legacy { template <class T> int g(T t) { return f(t); } }\n";
    let post = "namespace acme { template <class T> int g(T t) { return f(t); } }\n\
                namespace acme { inline int f(int) { return 1; } }\n";
    let src = |body: &str, ns: &str| {
        format!("#include \"w.h\"\n{body}inline int in_run() {{ return {ns}::g(adl::S{{}}); }}\n")
    };
    let hdr = |body: &str, ns: &str| format!("#pragma once\n{}", src(body, ns));
    let module = |body: &str, ns: &str| {
        format!(
            "module;\n#include \"w.h\"\nexport module m;\n{}export int in_run() {{ return {ns}::g(adl::S{{}}); }}\n",
            body.replace("namespace ", "export namespace ")
        )
    };
    let (lp, lq) = (src(pre, "legacy"), src(post, "acme"));
    let (hp, hq) = (hdr(pre, "legacy"), hdr(post, "acme"));
    let (mp, mq) = (module(pre, "legacy"), module(post, "acme"));
    let all = "#include \"lib.cpp\"\nint all() { return 0; }\n";
    let main2 = "int main2() { return 0; }\n";
    let rows: [Row<'_>; 10] = [
        ("lib-alone", "lib", "lib.cpp", &[], true),
        ("v1-included", "lib", "all.cpp", &[], false),
        ("v2-forced", "lib", "main2.cpp", &["-include", "@lib.cpp"], false),
        ("c1-xheader", "hdr", "r.h", &["-x", "c++-header"], false),
        ("c1-xheader-joined", "hdr", "r.h", &["-xc++-header"], false),
        ("c1-xcxx", "hdr", "r.h", &["-x", "c++"], false),
        ("c1-pch", "hdr", "r.h", &["-x", "c++-header", "-o", "@r.h.pch"], false),
        ("v5-symlink", "hdr", "link.cpp", &[], false),
        ("c2-module", "mod", "m.cppm", &[], false),
        ("c2-xmodule", "mod", "mi.cpp", &["-x", "c++-module"], false),
    ];
    let mut table = String::new();
    for (label, shape, main, flags, verified) in rows {
        let (file, p, q): (&str, &str, &str) = match shape {
            "lib" => ("lib.cpp", &lp, &lq),
            "hdr" => ("r.h", &hp, &hq),
            _ => (main, &mp, &mq),
        };
        let mut files = vec![("w.h", w), (file, p), ("all.cpp", all), ("main2.cpp", main2)];
        files.dedup_by(|a, b| a.0 == b.0);
        let links: &[(&str, &str)] = if main == "link.cpp" { &[("link.cpp", "r.h")] } else { &[] };
        let (_tree, v) =
            wp189_fr4_run(&format!("wp189_fr4_{label}"), &files, &[(file, q)], links, main, flags);
        let findings = &v.verdict.as_ref().expect("a verdict").findings;
        let by_main = v.relaxed.as_ref().is_some_and(|r| {
            r.iter().any(|a| a.changed.iter().any(|c| c.flags & CHANGED_MAIN_FILE != 0))
        });
        writeln!(table, "{label}\t{main} {flags:?}\t{:?}\tby_main={by_main}", kind(&v)).unwrap();
        if verified {
            assert_eq!(kind(&v), VerdictKind::Verified, "{label}: {findings:?}");
            assert!(by_main, "{label}: accepted by the main-file exemption: {:?}", v.relaxed);
        } else {
            assert_eq!(kind(&v), VerdictKind::Mismatch, "{label}: {findings:?}\n{table}");
            assert!(
                findings.iter().any(|f| f.kind == FindingKind::Changed && f.name.contains("g(")),
                "{label}: the template's changed finding: {findings:?}"
            );
            assert!(!by_main, "{label}: no exemption: {:?}", v.relaxed);
        }
    }
    println!("{table}");
}

/// WP-189 FR5 ruling 1 end-to-end (re-check d WA-d1, its shape): an owned
/// `extern "C"` mover declared after the template in the pre-image and
/// before it in the post-image. Its key does not change under the rule (C
/// linkage), yet it is a mover. Clang (`.build/review-189/d/cxx/q2c_use.cpp`):
/// out of the run `g(1)` binds 2 before and 1 after.
/// - In an owned header `tpl.h`: `Mismatch` (was `Verified`, class 5).
/// - In the main file: `Verified` by the main-file exemption.
/// - Control, the same with C++ linkage in the header: `Mismatch`.
#[test]
fn wp189_fr5_extern_c_gained_mover_e2e() {
    use slip_model::relaxed::CHANGED_MAIN_FILE;
    let w = "#pragma once\ninline int f(long) { return 2; }\n\
             namespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let tpl = |ns: &str, c: &str, gained: bool| {
        let t = format!("namespace {ns} {{ template <class T> int g(T t) {{ return f(t); }} }}\n");
        let m = format!("namespace {ns} {{ {c}inline int f(int) {{ return 1; }} }}\n");
        if gained { format!("{m}{t}") } else { format!("{t}{m}") }
    };
    let call = |ns: &str| format!("int in_run() {{ return {ns}::g(adl::S{{}}); }}\n");
    let by_main = |v: &Shard| {
        v.relaxed.as_ref().is_some_and(|r| {
            r.iter().any(|a| a.changed.iter().any(|c| c.flags & CHANGED_MAIN_FILE != 0))
        })
    };
    for (label, c) in [("c", "extern \"C\" "), ("cxx", "")] {
        let hp = format!("#pragma once\n#include \"w.h\"\n{}", tpl("legacy", c, false));
        let hq = format!("#pragma once\n#include \"w.h\"\n{}", tpl("acme", c, true));
        let (mp, mq) = (
            format!("#include \"tpl.h\"\n{}", call("legacy")),
            format!("#include \"tpl.h\"\n{}", call("acme")),
        );
        let (_tree, v) = wp189_fr4_run(
            &format!("wp189_fr5_{label}_header"),
            &[("w.h", w), ("tpl.h", &hp), ("main.cpp", &mp)],
            &[("tpl.h", &hq), ("main.cpp", &mq)],
            &[],
            "main.cpp",
            &[],
        );
        let findings = &v.verdict.as_ref().expect("a verdict").findings;
        assert_eq!(kind(&v), VerdictKind::Mismatch, "{label} header: {findings:?} {:?}", v.relaxed);
        assert!(
            findings.iter().any(|f| f.kind == FindingKind::Changed && f.name.contains("g(")),
            "{label} header: the template's changed finding: {findings:?}"
        );
    }
    let c = "extern \"C\" ";
    let ap = format!("#include \"w.h\"\n{}{}", tpl("legacy", c, false), call("legacy"));
    let aq = format!("#include \"w.h\"\n{}{}", tpl("acme", c, true), call("acme"));
    let (_tree, v) = wp189_fr4_run(
        "wp189_fr5_c_main",
        &[("w.h", w), ("main.cpp", &ap)],
        &[("main.cpp", &aq)],
        &[],
        "main.cpp",
        &[],
    );
    let findings = &v.verdict.as_ref().expect("a verdict").findings;
    assert_eq!(kind(&v), VerdictKind::Verified, "c main: {findings:?}");
    assert!(by_main(&v), "c main: accepted by the main-file exemption: {:?}", v.relaxed);
}

/// WP-189 FR5 (WA-fr5-u) end-to-end, a hider in one observer only: the
/// edit moves `using ::f;` in front of the template in the owned `tpl.h`;
/// `hide.h` (owned) declares the hider `NS::f(double)` and only `a.cpp`
/// includes it, before `tpl.h`.
/// - `a.cpp`: the pre-image's hider hides the globals, and the post-image
///   gains `::f(long)` and `::f(int)` through the moved using-declaration,
///   so the image that has them is not `clear`: `Mismatch`. Clang
///   (`.build/impl-189-fr5/cxxh/one-observer-a/`): out of the run `g(1)`
///   is 4 before and 1 after.
/// - `b.cpp`: no hider; both images find the globals: `Verified`
///   (`cxxh/one-observer-b/`: 1 and 1).
#[test]
fn wp189_fr5_hider_in_one_observer_e2e() {
    let w = "#pragma once\ninline int f(long) { return 2; }\n\
             namespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let gl = "#pragma once\ninline int f(int) { return 1; }\n";
    let hide = |ns: &str| {
        format!("#pragma once\nnamespace {ns} {{ inline int f(double) {{ return 4; }} }}\n")
    };
    let tpl = |ns: &str, using_first: bool| {
        let t = format!("namespace {ns} {{ template <class T> int g(T t) {{ return f(t); }} }}\n");
        let u = format!("namespace {ns} {{ using ::f; }}\n");
        let body = if using_first { format!("{u}{t}") } else { format!("{t}{u}") };
        format!("#pragma once\n#include \"w.h\"\n#include \"gl.h\"\n{body}")
    };
    let call = |ns: &str| format!("int in_run() {{ return {ns}::g(adl::S{{}}); }}\n");
    let a = |ns: &str| format!("#include \"hide.h\"\n#include \"tpl.h\"\n{}", call(ns));
    let b = |ns: &str| format!("#include \"tpl.h\"\n{}", call(ns));
    let tree = Tree::new(
        "wp189_fr5_hider_one_observer",
        &[
            ("w.h", w),
            ("gl.h", gl),
            ("hide.h", &hide("legacy")),
            ("tpl.h", &tpl("legacy", false)),
            ("a.cpp", &a("legacy")),
            ("b.cpp", &b("legacy")),
        ],
    );
    write(&tree.post.join("hide.h"), &hide("acme"));
    write(&tree.post.join("tpl.h"), &tpl("acme", true));
    write(&tree.post.join("a.cpp"), &a("acme"));
    write(&tree.post.join("b.cpp"), &b("acme"));
    let path = |f: &str| tree.subject.join(f).to_str().unwrap().as_bytes().to_vec();
    let owned = Ownership {
        owned: ["hide.h", "tpl.h", "a.cpp", "b.cpp"].iter().map(|f| path(f)).collect(),
        readonly: vec![path("w.h"), path("gl.h")],
    };
    let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
        .unwrap()
        .with_files(Some(owned));
    let params = tree.params(declared);
    for (main, want) in [("a.cpp", VerdictKind::Mismatch), ("b.cpp", VerdictKind::Verified)] {
        let obs = tree.observer_of(main, &[]);
        let _ = tree.map(&obs);
        let v = tree.verify_with(&obs, &params).unwrap();
        v.validate().unwrap();
        let findings = &v.verdict.as_ref().expect("a verdict").findings;
        assert_eq!(kind(&v), want, "{main}: {findings:?} {:?}", v.relaxed);
        if want == VerdictKind::Mismatch {
            assert!(
                findings.iter().any(|f| f.kind == FindingKind::Changed && f.name.contains("g(")),
                "{main}: the template's changed finding: {findings:?}"
            );
        }
    }
}

/// WP-189 FR6 (re-check e WE1, N-E1) end-to-end: the moved template in an
/// owned header `tpl.h`, with a read-only `dep.h`. The image that has the
/// differing globals (`scoped` 1) reaches the other image's hider through
/// the global scope, so a differing `scoped` 1 element must not pass:
/// `Mismatch`. Clang++-19 (`.build/impl-189-fr6/cxx/<label>/`, in-run
/// `g(adl::S{})` and out-of-run `g(1)`, before -> after):
/// - `dir`, `udecl` (`we1-dir`, `we1-udecl`): `legacy::f(double)` and a
///   global `using namespace legacy;` or `using legacy::f;`: 3, 4 -> 3, 1;
/// - `transitive`, `inline-ns`: the directive through `zz2` or an inline
///   namespace: 3, 4 -> 3, 1;
/// - `owned-kept`, `owned-added`: the directive in `tpl.h`, kept by the edit
///   or added by it: 3, 4 -> 3, 1;
/// - `ne1` (`ne1-dest-hider-global-dir`): `acme::f(double)` and a global
///   `using namespace acme;`: 3, 1 -> 3, 4.
///
/// Control (`ctl-dest-hider-unrelated-dir`): `acme::f(double)` with a global
/// directive that does not reach it (3, 1 -> 3, 4, the §8 limit): `Verified`.
#[test]
fn wp189_fr6_global_using_keeps_the_hider_e2e() {
    let w = "#pragma once\ninline int f(long) { return 2; }\n\
             namespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let gl = "#pragma once\ninline int f(int) { return 1; }\n";
    let l = "#pragma once\nnamespace legacy { inline int f(double) { return 4; } }\n";
    let a = "#pragma once\nnamespace acme { inline int f(double) { return 4; } }\n";
    let od = "using namespace ::legacy;\n";
    let dir = format!("{l}using namespace legacy;\n");
    let udecl = format!("{l}using legacy::f;\n");
    let trans = format!("{l}namespace zz2 {{ using namespace legacy; }}\nusing namespace zz2;\n");
    let inl = format!("{l}inline namespace compat {{ using namespace legacy; }}\n");
    let ne1 = format!("{a}using namespace acme;\n");
    let ctl = format!(
        "{a}namespace zz3 {{ inline int other(int) {{ return 9; }} }}\nusing namespace zz3;\n"
    );
    // (label, dep.h, the directive in tpl.h before / after, the verdict)
    let rows: [(&str, &str, &str, &str, VerdictKind); 8] = [
        ("dir", &dir, "", "", VerdictKind::Mismatch),
        ("udecl", &udecl, "", "", VerdictKind::Mismatch),
        ("transitive", &trans, "", "", VerdictKind::Mismatch),
        ("inline-ns", &inl, "", "", VerdictKind::Mismatch),
        ("owned-kept", l, od, od, VerdictKind::Mismatch),
        ("owned-added", l, "", od, VerdictKind::Mismatch),
        ("ne1", &ne1, "", "", VerdictKind::Mismatch),
        ("ctl", &ctl, "", "", VerdictKind::Verified),
    ];
    let tpl = |ns: &str, pre: &str| {
        format!(
            "#pragma once\n#include \"w.h\"\n#include \"gl.h\"\n#include \"dep.h\"\n{pre}\
             namespace {ns} {{ template <class T> int g(T t) {{ return f(t); }} }}\n"
        )
    };
    let call =
        |ns: &str| format!("#include \"tpl.h\"\nint in_run() {{ return {ns}::g(adl::S{{}}); }}\n");
    for (label, dep, before, after, want) in rows {
        let tree = Tree::new(
            &format!("wp189_fr6_we1_{label}"),
            &[
                ("w.h", w),
                ("gl.h", gl),
                ("dep.h", dep),
                ("tpl.h", &tpl("legacy", before)),
                ("a.cpp", &call("legacy")),
            ],
        );
        write(&tree.post.join("tpl.h"), &tpl("acme", after));
        write(&tree.post.join("a.cpp"), &call("acme"));
        let path = |f: &str| tree.subject.join(f).to_str().unwrap().as_bytes().to_vec();
        let owned = Ownership {
            owned: ["tpl.h", "a.cpp"].iter().map(|f| path(f)).collect(),
            readonly: vec![path("w.h"), path("gl.h"), path("dep.h")],
        };
        let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(owned));
        let params = tree.params(declared);
        let obs = tree.observer_of("a.cpp", &[]);
        let _ = tree.map(&obs);
        let v = tree.verify_with(&obs, &params).unwrap();
        v.validate().unwrap();
        let findings = &v.verdict.as_ref().expect("a verdict").findings;
        assert_eq!(kind(&v), want, "{label}: {findings:?} {:?}", v.relaxed);
        if want == VerdictKind::Mismatch {
            assert!(
                findings.iter().any(|f| f.kind == FindingKind::Changed && f.name.contains("g(")),
                "{label}: the template's changed finding: {findings:?}"
            );
        }
    }
}

/// WP-189 FR2 MF3 end-to-end (probe R1): `w == 0` in a moved `ELFT` template
/// whose found set loses a read-only `legacy::operator==`.
/// 1. The template is written in `a.cpp`, the observer's main file, and no
///    other observer includes it -> `Verified`, the changed site flagged
///    `CHANGED_MAIN_FILE`; a run of that observer alone is verified.
/// 2. The same template in an owned header `isz.h` -> `Mismatch`.
/// 3. A second observer `b.cpp` that `#include`s `a.cpp` -> `Mismatch` for it,
///    and the run of both is not verified.
#[test]
#[allow(clippy::too_many_lines, reason = "three end-to-end MF3 cases and a two-observer run")]
fn wp189_fr2_mf3_main_file_pattern_e2e() {
    use slip_model::relaxed::CHANGED_MAIN_FILE;
    let adt = "namespace legacy { struct StringRef {}; \
               inline bool operator==(StringRef, StringRef) { return true; } }\n\
               struct ELF32 { using Word = unsigned; };\n";
    let body = |ns: &str| {
        format!(
            "namespace {ns} {{ namespace objcopy {{ template <class ELFT> bool \
             isz(typename ELFT::Word w) {{ return w == 0; }} \
             template bool isz<ELF32>(unsigned); }} }}\n"
        )
    };
    let owned_of = |tree: &Tree, owned: &[&str]| Ownership {
        owned: owned
            .iter()
            .map(|f| tree.subject.join(f).to_str().unwrap().as_bytes().to_vec())
            .collect(),
        readonly: vec![tree.subject.join("adt.h").to_str().unwrap().as_bytes().to_vec()],
    };

    // (1) and (3): `a.cpp` holds the template; `b.cpp` includes `a.cpp`.
    {
        let a = |ns: &str| format!("#include \"adt.h\"\n{}", body(ns));
        let b = "#include \"a.cpp\"\nint b() { return 0; }\n";
        let tree = Tree::new(
            "wp189_fr2_mf3_main",
            &[("adt.h", adt), ("a.cpp", &a("legacy")), ("b.cpp", b)],
        );
        write(&tree.post.join("a.cpp"), &a("acme"));
        let o1 = tree.observer_of("a.cpp", &[]);
        let o2 = tree.observer_of("b.cpp", &[]);
        let m1 = tree.map(&o1);
        let m2 = tree.map(&o2);
        let m1_id = content_id(&m1.to_bytes()).unwrap();
        let m2_id = content_id(&m2.to_bytes()).unwrap();
        let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(owned_of(&tree, &["a.cpp", "b.cpp"])));
        let params = tree.params(declared.clone());
        let v1 = tree.verify_with(&o1, &params).unwrap();
        let v2 = tree.verify_with(&o2, &params).unwrap();
        v1.validate().unwrap();
        v2.validate().unwrap();
        assert_eq!(kind(&v1), VerdictKind::Verified, "R1 in the main file verifies");
        let r1 = v1.relaxed.as_ref().expect("v1 has the relaxed section");
        assert!(
            r1.iter().any(|a| a.changed.iter().any(|c| c.flags & CHANGED_MAIN_FILE != 0)),
            "the accept used the main-file exemption: {r1:?}"
        );
        assert_eq!(
            kind(&v2),
            VerdictKind::Mismatch,
            "an observer that includes the .cpp sees the pattern in an inclusion: refused"
        );
        let run_header = |n: u64| slip_verify::run::Header {
            plan: Digest([0; 32]),
            round: 1,
            declared: params.declared_id,
            rules: declared.rules_id(),
            image: vec![],
            limit: params.limit as u64,
            locate: params.locate as u64,
            plan_observers: n,
            run: b"/run".to_vec(),
        };
        let mut alone = slip_verify::run::Report::new(run_header(1), &declared);
        alone.add_at(
            0,
            &v1.observer,
            &o1.main.path,
            Some(&v1),
            Some(slip_verify::run::MapShard::Read { status: Status::Ok, id: m1_id }),
        );
        assert_eq!(alone.verdict(), slip_verify::run::RunVerdict::Verified);
        assert_eq!(alone.patterns().notes.len(), 1, "a main-file accept still gets its note");
        let mut both = slip_verify::run::Report::new(run_header(2), &declared);
        both.add_at(
            0,
            &v1.observer,
            &o1.main.path,
            Some(&v1),
            Some(slip_verify::run::MapShard::Read { status: Status::Ok, id: m1_id }),
        );
        both.add_at(
            1,
            &v2.observer,
            &o2.main.path,
            Some(&v2),
            Some(slip_verify::run::MapShard::Read { status: Status::Ok, id: m2_id }),
        );
        assert_eq!(both.verdict(), slip_verify::run::RunVerdict::NotVerified);
    }

    // (2): the template in an owned header.
    {
        let h = |ns: &str| format!("#include \"adt.h\"\n{}", body(ns));
        let main = "#include \"isz.h\"\nint m() { return 0; }\n";
        let tree = Tree::new(
            "wp189_fr2_mf3_header",
            &[("adt.h", adt), ("isz.h", &h("legacy")), ("m.cpp", main)],
        );
        write(&tree.post.join("isz.h"), &h("acme"));
        let o = tree.observer_of("m.cpp", &[]);
        let _ = tree.map(&o);
        let declared = Declared::new(vec![rename_ns("acme", "legacy")], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(owned_of(&tree, &["isz.h", "m.cpp"])));
        let params = tree.params(declared);
        let v = tree.verify_with(&o, &params).unwrap();
        v.validate().unwrap();
        assert_eq!(kind(&v), VerdictKind::Mismatch, "R1 in a header is refused");
    }
}

fn assert_one_sided_report_contains(
    v: &Shard,
    m_id: Digest,
    o: &Observer,
    params: &Params,
    declared: &Declared,
) {
    let header = slip_verify::run::Header {
        plan: Digest([7; 32]),
        round: 1,
        declared: params.declared_id,
        rules: declared.rules_id(),
        image: vec![],
        limit: params.limit as u64,
        locate: params.locate as u64,
        plan_observers: 1,
        run: b"/run".to_vec(),
    };
    let mut report = slip_verify::run::Report::new(header, declared);
    report.add_at(
        0,
        &v.observer,
        &o.main.path,
        Some(v),
        Some(slip_verify::run::MapShard::Read { status: Status::Ok, id: m_id }),
    );
    // The shard verifies using the whole-entity declaration for pick().
    // Its one-sided keys remain visible at the by-outcome tier.
    assert_eq!(report.verdict(), slip_verify::run::RunVerdict::NotVerified);
    assert_eq!(report.acceptance().run, slip_verify::run::acceptance::Tier::ByOutcome);
    let json = report.to_json();
    let os = json.get("one_sided_derived").expect("one_sided_derived in report JSON");
    let listed = os.get("listed").and_then(slip_model::json::Value::as_array).unwrap();
    for (side, needle) in [("only_pre", "PreOnlyTrait<int>"), ("only_post", "PostOnlyTrait<int>")] {
        assert!(
            listed.iter().any(|e| {
                e.get("side").and_then(slip_model::json::Value::as_str) == Some(side)
                    && e.get("name")
                        .and_then(slip_model::json::Value::as_str)
                        .is_some_and(|n| n.contains(needle))
            }),
            "JSON missing {side} {needle}: {listed:?}"
        );
    }
    let text = report.to_text();
    for (side, needle) in [("only_pre", "PreOnlyTrait<int>"), ("only_post", "PostOnlyTrait<int>")] {
        let prefix = format!("one_sided_derived {side} ");
        let matched = text.lines().any(|l| l.starts_with(&prefix) && l.contains(needle));
        assert!(matched, "missing line starting with {prefix:?} containing {needle:?} in:\n{text}");
    }
}

#[test]
fn one_sided_derived_named_and_located_on_verified_verdict() {
    use slip_model::formats::content_id;
    use slip_model::verdict::OneSidedSide;

    let hdr = "\
template <class T>
struct PreOnlyTrait {
    static constexpr int value = 1;
};

template <class T>
struct PostOnlyTrait {
    static constexpr int value = 1;
};
";
    let pre_src = "#include \"traits.h\"\nint pick() { return PreOnlyTrait<int>::value; }\n";
    let post_src = "#include \"traits.h\"\nint pick() { return PostOnlyTrait<int>::value; }\n";

    let tree = Tree::new("one_sided_derived_report", &[("traits.h", hdr), ("a.cpp", pre_src)]);
    write(&tree.post.join("a.cpp"), post_src);
    let o = tree.observer();
    let m = tree.map(&o);
    let m_id = content_id(&m.to_bytes()).unwrap();

    // Exempt `pick()` so the comparison has zero findings and a Verified
    // verdict, leaving only the unmarked one-sided derived keys of
    // `PreOnlyTrait<int>` (pre-only) and `PostOnlyTrait<int>` (post-only).
    let base = tree.verify(&o);
    let pick_key = base
        .verdict
        .as_ref()
        .unwrap()
        .findings
        .iter()
        .find(|f| f.name.contains("pick"))
        .and_then(|f| f.key)
        .expect("pick finding key");
    let declared = Declared::new(vec![], vec![pick_key], vec![], vec![]).unwrap();
    let params = tree.params(declared.clone());
    let v = tree.verify_with(&o, &params).unwrap();
    v.validate().unwrap();

    let verdict = v.verdict.as_ref().unwrap();
    assert_eq!(verdict.kind, VerdictKind::Verified);
    assert_eq!(verdict.total, 0);
    assert!(verdict.only_pre >= 1, "expected pre-only derived keys, got {verdict:?}");
    assert!(verdict.only_post >= 1, "expected post-only derived keys, got {verdict:?}");

    let sec = v.one_sided_derived.as_ref().expect("section 68 populated");
    let pre_entries: Vec<_> = sec.entries.iter().filter(|e| e.side == OneSidedSide::Pre).collect();
    let post_entries: Vec<_> =
        sec.entries.iter().filter(|e| e.side == OneSidedSide::Post).collect();
    assert!(
        pre_entries.iter().any(|e| {
            e.name.contains("PreOnlyTrait<int>")
                && String::from_utf8_lossy(&e.site_file).ends_with("traits.h")
                && (2..=4).contains(&e.line)
        }),
        "expected PreOnlyTrait<int> at traits.h:2..=4 under only_pre, got {pre_entries:?}"
    );
    assert!(pre_entries.iter().all(|e| !e.name.contains("PostOnlyTrait")), "{pre_entries:?}");
    assert!(
        post_entries.iter().any(|e| {
            e.name.contains("PostOnlyTrait<int>")
                && String::from_utf8_lossy(&e.site_file).ends_with("traits.h")
                && (7..=9).contains(&e.line)
        }),
        "expected PostOnlyTrait<int> at traits.h:7..=9 under only_post, got {post_entries:?}"
    );
    assert!(post_entries.iter().all(|e| !e.name.contains("PreOnlyTrait")), "{post_entries:?}");

    assert_one_sided_report_contains(&v, m_id, &o, &params, &declared);
}

#[path = "../../../tests/common/oracle.rs"]
mod oracle;

#[path = "../../../tests/common/proc.rs"]
mod proc;

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

#[path = "verify_job/default_arguments.rs"]
mod default_arguments;

#[path = "verify_job/default_argument_operands.rs"]
mod default_argument_operands;

#[path = "verify_job/default_argument_uses.rs"]
mod default_argument_uses;

#[path = "verify_job/wp493.rs"]
mod wp493;

#[path = "verify_job/wp487.rs"]
mod wp487;

#[path = "verify_job/wp539.rs"]
mod wp539;

#[path = "verify_job/wp540.rs"]
mod wp540;

#[path = "verify_job/wp526.rs"]
mod wp526;
