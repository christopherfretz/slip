//! The native rename (`spec/edits.md` §9, `docs/wp/WP-071.md` "Tests").
//!
//! Every directory of `tests/rename/` is one case: `test.txt` (the
//! request: `spec:` lines naming what it covers, `from: a::b::f`, `to:
//! g`, `kind: function|variable|any`, an optional `args:` line of extra
//! front-end words), the files of a small tree (`slip_kiln::tree`; the
//! main file is `main.cpp`; everything under `dep/` is read-only, and
//! everything under `gen/` rebuilt, WP-118), and
//! `expect.txt`, a text rendering of the `Edits`:
//!
//! ```text
//! subjects:
//!   <key, 8 digits> <role> <flags> rule=<yes|no> <display>      (follower: of=<keys>)
//! links:
//!   <a> <b>
//! claims:
//!   <file>:<line>:<column>+<length> <stance> <pieces> <tiers> votes=<n> <reason> [<subjects>] (macro=<name>@<offset>)
//! changed:
//!   <key> <file>:<line>:<column>+<length> <reason>
//! instances:                                                    (only when there is one)
//!   <file>:<line>:<column>+<length> <spec key, 8 digits, or -> <spec display> [<subjects>]
//! ```
//!
//! A `dependent: offer|refuse|leave` line of `test.txt` sets the request's
//! `dependent` (`docs/wp/WP-139.md` item 4); the default is the request's,
//! `leave` (WP-139's second review). The directories decided by row 2 of
//! §9.4 say `offer`.
//!
//! a piece being `"text"` or `spell(<key, 8 digits>, "text")`. A unit with
//! errors renders as `diagnosed` (the worker does not run a transform on
//! it; `run_on_a_diagnosed_unit_does_not_panic` checks the rule).
//! `SLIP_BLESS=1` rewrites `expect.txt`; every one is reviewed by hand.
//!
//! Keys are computed with subject paths relative to the tree's root, so
//! that they do not depend on where the tree is written.

mod common;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use slip_digest::query::{Keys, NoKey};
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::decl::FriendKind;
use slip_kiln::tree::Tree;
use slip_kiln::written;
use slip_kiln::{ParseOptions, Unit};
use slip_model::edits::{Edits, Piece, Reason, Role, Stance, subject_flags, tiers};
use slip_model::keys::{Name, RuleTable};
use slip_model::transform::{Dependent, Ownership, Rename, TargetKind, TransformKind};
use slip_model::{Digest, Status, Transform};

// ---------------------------------------------------------------------
// A case.

/// One directory.
#[derive(Debug)]
struct Case {
    name: String,
    dir: PathBuf,
    target: Vec<Vec<u8>>,
    kind: TargetKind,
    new_name: Vec<u8>,
    args: Vec<String>,
    dependent: Dependent,
    /// Relative path and bytes; `test.txt` and `expect.txt` left out.
    files: Vec<(String, Vec<u8>)>,
}

fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("rename")
}

/// Every directory, by name.
fn cases() -> Vec<Case> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(cases_dir())
        .expect("tests/rename")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    // `SLIP_CASE=<name>` runs one directory.
    if let Some(only) = std::env::var_os("SLIP_CASE") {
        dirs.retain(|d| d.file_name() == Some(only.as_os_str()));
    }
    dirs.into_iter().map(|d| read_case(&d)).collect()
}

fn read_case(dir: &Path) -> Case {
    let name = dir.file_name().unwrap().to_string_lossy().into_owned();
    let text = std::fs::read_to_string(dir.join("test.txt"))
        .unwrap_or_else(|e| panic!("{name}: test.txt: {e}"));
    let (mut target, mut kind, mut new_name, mut args, mut spec) =
        (None, None, None, Vec::new(), 0);
    // The request's default (`offer`) unless the case names one.
    let mut dependent = Dependent::default();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let (k, v) = line.split_once(':').unwrap_or_else(|| panic!("{name}: bad line {line:?}"));
        let v = v.trim();
        match k.trim() {
            "spec" => spec += 1,
            "from" => target = Some(v.split("::").map(|c| c.as_bytes().to_vec()).collect()),
            "to" => new_name = Some(v.as_bytes().to_vec()),
            "kind" => {
                kind = Some(match v {
                    "function" => TargetKind::Function,
                    "variable" => TargetKind::Variable,
                    "class" => TargetKind::Class,
                    "any" => TargetKind::Any,
                    "any_with_class" => TargetKind::AnyWithClass,
                    _ => panic!("{name}: kind {v:?}"),
                });
            }
            "args" => args = v.split_whitespace().map(str::to_owned).collect(),
            "dependent" => {
                dependent = match v {
                    "offer" => Dependent::Offer,
                    "refuse" => Dependent::Refuse,
                    "leave" => Dependent::Leave,
                    _ => panic!("{name}: dependent {v:?}"),
                };
            }
            _ => panic!("{name}: unknown key {k:?}"),
        }
    }
    assert!(spec > 0, "{name}: test.txt names no section (`spec:`)");
    let mut files = Vec::new();
    collect_files(dir, dir, &mut files);
    files.retain(|(p, _)| p != "test.txt" && p != "expect.txt");
    files.sort();
    assert!(files.iter().any(|(p, _)| p == "main.cpp"), "{name}: no main.cpp");
    Case {
        name: name.clone(),
        dir: dir.to_owned(),
        target: target.unwrap_or_else(|| panic!("{name}: no from:")),
        kind: kind.unwrap_or_else(|| panic!("{name}: no kind:")),
        new_name: new_name.unwrap_or_else(|| panic!("{name}: no to:")),
        args,
        dependent,
        files,
    }
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    let mut entries: Vec<PathBuf> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_files(root, &p, out);
        } else {
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().into_owned();
            out.push((rel, std::fs::read(&p).unwrap()));
        }
    }
}

fn written_options() -> ParseOptions<'static> {
    let mut o = ParseOptions::default();
    o.written = true;
    o.pp_record = true;
    o
}

/// The request's id as the worker passes it: the content id of the
/// `TRFM` bytes, here those of `t`'s encoding (no ignorable section).
fn request_id(t: &Transform) -> Digest {
    slip_model::formats::content_id(&t.to_bytes()).expect("a TRFM has a content id")
}

fn transform(case: &Case, root: &str) -> Transform {
    Transform {
        kind: TransformKind::Rename,
        ownership: Ownership {
            owned: vec![root.as_bytes().to_vec()],
            readonly: vec![format!("{root}/dep").into_bytes()],
            // WP-118: `gen/` is rebuilt in a case that has it; no list
            // otherwise, so every other case keeps its request.
            rebuilt: if case.files.iter().any(|(p, _)| p.starts_with("gen/")) {
                vec![format!("{root}/gen").into_bytes()]
            } else {
                Vec::new()
            },
        },
        indivisible: true,
        rename: Some(Rename {
            target: case.target.clone(),
            kind: case.kind,
            new_name: case.new_name.clone(),
            dependent: case.dependent,
            free_in: Vec::new(),
        }),
        script: None,
        batch: Vec::new(),
    }
}

/// What a run of a case gave.
enum Ran {
    Diagnosed,
    Edits(Box<Edits>),
}

/// Writes `files` as a tree, parses `main.cpp` with the written tables on
/// and, if the unit has no error, calls `f` with the unit, its keys (no
/// rules; subject paths relative to the root) and the root.
fn with_unit<R: Send>(
    name: &str,
    files: &[(String, Vec<u8>)],
    args: &[String],
    f: impl FnOnce(&Unit<'_>, &mut Keys<'_>, &str) -> R + Send,
) -> (case_scratch::Scratch, Tree, Option<R>) {
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, name, &refs).unwrap();
    let root = tree.root().to_str().unwrap().to_owned();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let obs = tree.observer("main.cpp", "c++20", &args);
    let (shard, r) = tree
        .parse(&obs, &written_options(), |u| {
            if u.errors() > 0 {
                return None;
            }
            let prefix = format!("{root}/");
            let subject = |p: &[u8]| p.strip_prefix(prefix.as_bytes()).unwrap_or(p).to_vec();
            let r = slip_digest::map::with_input(u, &subject, |input| {
                let mut keys = Keys::new(input);
                f(u, &mut keys, &root)
            });
            Some(r.unwrap_or_else(|e| panic!("{name}: {e}")))
        })
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(
        matches!(shard.outcome.status, Status::Ok | Status::Diagnosed),
        "{name}: {:?}",
        shard.outcome
    );
    (tree_parent, tree, r.expect("a parse happened"))
}

fn run_case(case: &Case) -> (case_scratch::Scratch, Tree, Ran) {
    let (scratch, tree, out) = with_unit(&case.name, &case.files, &case.args, |u, keys, root| {
        let t = transform(case, root);
        let ownership = t.ownership.clone();
        let sites = slip_kiln::sites::Sites::new(u, &ownership);
        let (edits, counters) =
            slip_refactor::run_counted(&t, request_id(&t), u, keys, &|f| sites.file_ref(f))
                .expect("run");
        check_counters(&case.name, &edits, &counters);
        edits.validate_against(&case.name);
        // Paths relative to the root, for the rendering.
        let mut edits = edits;
        for f in &mut edits.files {
            f.path = f.path.strip_prefix(format!("{root}/").as_bytes()).unwrap_or(&f.path).to_vec();
        }
        edits
    });
    (scratch, tree, out.map_or(Ran::Diagnosed, |e| Ran::Edits(Box::new(e))))
}

/// §4.7 through the shard's own check, and the rename's own promises
/// (§9.6).
trait Validate {
    fn validate_against(&self, name: &str);
}

impl Validate for Edits {
    fn validate_against(&self, name: &str) {
        let mut e = self.clone();
        e.normalise();
        assert_eq!(&e, self, "{name}: the section is not normalised");
        assert!(self.failure.is_none() && self.groups.is_empty(), "{name}");
        assert!(self.renamed.is_empty(), "{name}");
        let has_note_refusal = self.claims.iter().any(|c| {
            c.stance == Stance::Refuse
                && matches!(c.reason, Reason::CapturedAtInstance | Reason::UnsupportedRole)
        });
        assert!(
            self.reports.is_empty()
                || (has_note_refusal
                    && self
                        .reports
                        .iter()
                        .all(|r| r.severity == slip_model::edits::Severity::Note)),
            "{name}: unexpected reports {:?}",
            self.reports
        );
        let ids: BTreeSet<Digest> = self.subjects.iter().map(|s| s.id).collect();
        for c in &self.claims {
            for s in &c.subjects {
                assert!(ids.contains(s), "{name}: a claim names a non-subject");
            }
            for p in &c.pieces {
                if let Piece::Spelled { key, .. } = p {
                    assert!(ids.contains(key), "{name}: a spelled key is no subject");
                }
            }
            match c.stance {
                Stance::Keep => assert!(c.subjects.is_empty(), "{name}: keep with subjects"),
                Stance::Refuse => assert!(!c.subjects.is_empty(), "{name}: refuse without"),
                _ => {}
            }
        }
    }
}

fn check_counters(name: &str, edits: &Edits, counters: &[slip_model::Counter]) {
    let get = |n: &str| counters.iter().find(|c| c.name == n).map(|c| c.value);
    assert_eq!(get("edits.claims"), Some(edits.claims.len() as u64), "{name}");
    assert_eq!(get("edits.subjects"), Some(edits.subjects.len() as u64), "{name}");
    let names: Vec<&str> = counters.iter().map(|c| c.name.as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted, "{name}: counters not sorted");
}

// ---------------------------------------------------------------------
// The rendering.

fn short(d: &Digest) -> String {
    d.to_string()[..8].to_owned()
}

fn quoted(b: &[u8]) -> String {
    format!("{:?}", String::from_utf8_lossy(b))
}

fn role(r: Role) -> &'static str {
    match r {
        Role::Seed => "seed",
        Role::Candidate => "candidate",
        Role::Follower => "follower",
    }
}

fn flags(f: u64) -> String {
    let names = [
        (subject_flags::READ_ONLY, "read_only"),
        (subject_flags::UNSUPPORTED, "unsupported"),
        (subject_flags::NAME_TAKEN, "name_taken"),
        (subject_flags::UNREACHABLE, "unreachable"),
    ];
    let set: Vec<&str> = names.iter().filter(|(b, _)| f & b != 0).map(|(_, n)| *n).collect();
    if set.is_empty() { "-".to_owned() } else { set.join("|") }
}

fn tier_names(t: u64) -> String {
    let names = [
        (tiers::T0, "t0"),
        (tiers::T1, "t1"),
        (tiers::T2, "t2"),
        (tiers::T3, "t3"),
        (tiers::X, "x"),
    ];
    names.iter().filter(|(b, _)| t & b != 0).map(|(_, n)| *n).collect::<Vec<_>>().join("|")
}

/// `file:line:column+length`, from the case's own bytes of the file.
fn place(case: &Case, path: &[u8], lo: u64, hi: u64) -> String {
    let path = String::from_utf8_lossy(path).into_owned();
    let bytes = case.files.iter().find(|(p, _)| *p == path).map(|(_, b)| b.as_slice());
    let (line, column) = bytes.map_or((0, 0), |b| {
        let before = &b[..(lo as usize).min(b.len())];
        let line = before.split(|&c| c == b'\n').count();
        let start = before.iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1);
        (line, before.len() - start + 1)
    });
    format!("{path}:{line}:{column}+{}", hi - lo)
}

fn render(case: &Case, ran: &Ran) -> String {
    let Ran::Edits(e) = ran else { return "diagnosed\n".to_owned() };
    let mut s = String::from("subjects:\n");
    for x in &e.subjects {
        let _ = write!(
            s,
            "  {} {} {} rule={} {}",
            short(&x.id),
            role(x.role),
            flags(x.flags),
            if x.rule.is_some() { "yes" } else { "no" },
            x.display
        );
        if !x.of.is_empty() {
            let of: Vec<String> = x.of.iter().map(short).collect();
            let _ = write!(s, " of={}", of.join(","));
        }
        s.push('\n');
    }
    s.push_str("links:\n");
    for l in &e.links {
        let _ = writeln!(s, "  {} {}", short(&l.a), short(&l.b));
    }
    s.push_str("claims:\n");
    for c in &e.claims {
        let path = &e.files[c.file as usize].path;
        let stance = match c.stance {
            Stance::Replace => "replace",
            Stance::Keep => "keep",
            Stance::Refuse => "refuse",
            Stance::Unresolved => "unresolved",
        };
        let pieces: Vec<String> = c
            .pieces
            .iter()
            .map(|p| match p {
                Piece::Literal(b) => quoted(b),
                Piece::Spelled { key, text } => format!("spell({}, {})", short(key), quoted(text)),
                Piece::Copy(p) => format!("copy({}, {}, {})", p.file, p.lo, p.hi),
                Piece::Identifier { text, key: None } => format!("identifier({})", quoted(text)),
                Piece::Identifier { text, key: Some(key) } => {
                    format!("identifier({}, {})", short(key), quoted(text))
                }
                Piece::Dependent { text, was } => {
                    format!("dependent({}, {})", quoted(text), quoted(was))
                }
            })
            .collect();
        let _ = write!(
            s,
            "  {} {stance}{}{} {} votes={} {}",
            place(case, path, c.lo, c.hi),
            if pieces.is_empty() { "" } else { " " },
            pieces.join(" "),
            tier_names(c.tiers),
            c.votes,
            c.reason.name(),
        );
        if !c.subjects.is_empty() {
            let subs: Vec<String> = c.subjects.iter().map(short).collect();
            let _ = write!(s, " [{}]", subs.join(","));
        }
        if let Some(m) = &c.macro_site {
            let _ = write!(s, " macro={}@{}", String::from_utf8_lossy(&m.name), m.name_start);
        }
        s.push('\n');
    }
    s.push_str("changed:\n");
    for c in &e.changed {
        let path = &e.files[c.place.file as usize].path;
        let _ = writeln!(
            s,
            "  {} {} {}",
            short(&c.key),
            place(case, path, c.place.lo, c.place.hi),
            String::from_utf8_lossy(&c.reason)
        );
    }
    if !e.instances.is_empty() {
        s.push_str("instances:\n");
    }
    for i in &e.instances {
        let path = &e.files[i.place.file as usize].path;
        let subs: Vec<String> = i.subjects.iter().map(short).collect();
        let _ = writeln!(
            s,
            "  {} {} {} [{}]",
            place(case, path, i.place.lo, i.place.hi),
            i.spec.as_ref().map_or_else(|| "-".to_owned(), short),
            i.display,
            subs.join(",")
        );
    }
    s
}

// ---------------------------------------------------------------------
// The tests.

/// Every directory against its `expect.txt`.
#[test]
fn directories() {
    let bless = std::env::var_os("SLIP_BLESS").is_some();
    let mut failed = Vec::new();
    let mut failed_fixtures = Vec::new();
    let all = cases();
    assert!(!all.is_empty());
    let mut pending = Vec::new();
    for case in &all {
        let (scratch, tree, ran) = run_case(case);
        let got = render(case, &ran);
        let path = case.dir.join("expect.txt");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        // `# pending` (as `crates/slip_digest/tests` mark them): the
        // lines that are not comments are what the rename should give once
        // the hole named in the comments is closed. It is run, not
        // compared, and never blessed; giving it already is a failure, so
        // that the mark is taken off when the hole closes.
        if is_pending(case) {
            let mut want = String::new();
            for l in text.lines().filter(|l| !l.starts_with('#')) {
                want.push_str(l);
                want.push('\n');
            }
            if got == want {
                failed_fixtures.push((tree, scratch));
                failed.push(format!(
                    "--- {}: marked # pending, and gives what it expects",
                    case.name
                ));
            }
            pending.push(case.name.clone());
            continue;
        }
        let want = text;
        if got != want {
            if bless {
                std::fs::write(&path, &got).unwrap();
            } else {
                failed_fixtures.push((tree, scratch));
                failed.push(format!("--- {}\n{}\n+++ got\n{}", case.name, want, got));
            }
        }
    }
    if !pending.is_empty() {
        eprintln!("pending ({}): {}", pending.len(), pending.join(", "));
    }
    assert!(
        failed.is_empty(),
        "{} of {} directories differ:\n{}",
        failed.len(),
        all.len(),
        failed.join("\n")
    );
}

/// Two parses of one tree give equal `Edits` (§9.7: `run` is a function
/// of the unit). Each parse writes the tree to a directory of its own, so
/// the request (its ownership names the root) and its id differ; nothing
/// else may.
#[test]
fn run_is_a_function_of_the_unit() {
    for case in cases() {
        let ((_a_scratch, _a_tree, Ran::Edits(a)), (_b_scratch, _b_tree, Ran::Edits(mut b))) =
            (run_case(&case), run_case(&case))
        else {
            continue;
        };
        b.transform = a.transform;
        assert_eq!(a, b, "{}", case.name);
    }
}

/// `docs/wp/WP-071.md` "Tests", the last paragraph: for every directory,
/// each subject's rule, applied by a walk of the post-image (the tree
/// with every `replace` claim spliced in), gives the subject's id. Asked
/// of each subject that has a rule, in a directory with no flagged
/// subject, no `# pending` mark, and claims that are all `replace` or
/// `keep` and agree at every range: anything else is not a run that
/// would be applied (a flagged subject refuses the run, §5.2).
#[test]
fn rules_give_the_ids_in_the_post_image() {
    let mut checked = 0;
    for case in cases() {
        if is_pending(&case) {
            continue;
        }
        let (_scratch, _tree, Ran::Edits(e)) = run_case(&case) else { continue };
        // A run with a flagged subject is refused (§5.2): nothing of it is
        // applied, so there is no post-image to ask.
        let applicable = e.subjects.iter().all(|s| s.flags == 0)
            && e.claims.iter().all(|c| matches!(c.stance, Stance::Replace | Stance::Keep))
            && e.claims
                .windows(2)
                .all(|w| (w[0].file, w[0].lo, w[0].hi) != (w[1].file, w[1].lo, w[1].hi));
        // Reduce's selection (§5.2) over this one observer: a run with a
        // follower partly selected (`mixed_follower`) is refused, and only
        // the selected subjects are renamed.
        let Some(selected) = selection(&e) else { continue };
        let want: Vec<Digest> = e
            .subjects
            .iter()
            .filter(|s| s.rule.is_some() && s.flags == 0 && selected.contains(&s.id))
            .map(|s| s.id)
            .collect();
        if !applicable || want.is_empty() {
            continue;
        }
        let rules: Vec<_> = e.subjects.iter().filter_map(|s| s.rule.clone()).collect();
        let table = RuleTable::new(rules).expect("a rule table");
        let files = post_image(&case, &e);
        let name = format!("{}-post", case.name);
        let new_name = case.new_name.clone();
        let (_post_scratch, _post_tree, got) =
            with_unit(&name, &files, &case.args, |u, _, root| {
                let prefix = format!("{root}/");
                let subject = |p: &[u8]| p.strip_prefix(prefix.as_bytes()).unwrap_or(p).to_vec();
                slip_digest::map::with_input(u, &subject, |input| {
                    // Every file owned: a run with a subject declared in a
                    // read-only file is flagged `read_only` and skipped above.
                    let mut keys = Keys::with_rules(
                        input,
                        &table,
                        slip_digest::ReadOnly::NO_FILE,
                        &[],
                        &[],
                        &[],
                    );
                    let mut ids = BTreeSet::new();
                    let mut insert = |keys: &mut Keys<'_>, e: DeclId| match keys.key_id(e) {
                        Ok(id) => {
                            ids.insert(id);
                        }
                        Err(NoKey::Indeterminate(c)) => {
                            panic!("{name}: a declaration's key is indeterminate: {c:?}")
                        }
                        Err(_) => {}
                    };
                    let ast = u.ast();
                    for d in written::decl_names(u) {
                        let e = written::origin(u, d.decl);
                        if named(u, e, &new_name) {
                            insert(&mut keys, e);
                            // The followers that have no name token of their
                            // own (WP-072): a using-declaration's shadows, and
                            // an unnamed class or enumeration the declaration
                            // names.
                            for s in ast.using_shadows(d.decl) {
                                insert(&mut keys, s);
                            }
                            if let Some(t) = ast.decls.get(e).ty().and_then(|q| unnamed_tag(u, q)) {
                                insert(&mut keys, t);
                            }
                        }
                    }
                    // The followers no written name stands for: the members
                    // of instantiated specialisations (`docs/wp/WP-119.md`
                    // item 4: no longer flagged, so their rules are asked
                    // here, under which their keys must be determinate and
                    // their ids those of the post-image).
                    for d in ast.decls.ids() {
                        if named(u, d, &new_name) {
                            let e = keys.entity(d);
                            insert(&mut keys, e);
                        }
                    }
                    ids
                })
                .expect("with_input")
            });
        let got = got.unwrap_or_else(|| panic!("{}: the post-image has errors", case.name));
        for id in &want {
            assert!(
                got.contains(id),
                "{}: no declaration in the post-image has {}",
                case.name,
                short(id)
            );
        }
        checked += 1;
    }
    assert!(checked > 0, "no directory was checked");
}

/// The subjects reduce selects in one observer's `e` (§5.2: the seeds,
/// closed under the links, and every follower all of whose `of` is
/// selected), or `None` when a follower is partly selected
/// (`mixed_follower`).
fn selection(e: &Edits) -> Option<BTreeSet<Digest>> {
    let mut selected: BTreeSet<Digest> =
        e.subjects.iter().filter(|s| s.role == Role::Seed).map(|s| s.id).collect();
    loop {
        let before = selected.len();
        for l in &e.links {
            if selected.contains(&l.a) || selected.contains(&l.b) {
                selected.insert(l.a);
                selected.insert(l.b);
            }
        }
        for s in e.subjects.iter().filter(|s| s.role == Role::Follower) {
            if !s.of.is_empty() && s.of.iter().all(|o| selected.contains(o)) {
                selected.insert(s.id);
            }
        }
        if selected.len() == before {
            break;
        }
    }
    let mixed = e.subjects.iter().filter(|s| s.role == Role::Follower).any(|s| {
        s.of.iter().any(|o| selected.contains(o)) && !s.of.iter().all(|o| selected.contains(o))
    });
    if mixed { None } else { Some(selected) }
}

/// Whether the directory's `expect.txt` is marked `# pending`.
fn is_pending(case: &Case) -> bool {
    std::fs::read_to_string(case.dir.join("expect.txt"))
        .is_ok_and(|t| t.lines().any(|l| l.trim() == "# pending"))
}

/// The unnamed class or enumeration a declaration of type `q` declares
/// an object of, through pointers, references and arrays.
fn unnamed_tag(u: &Unit<'_>, q: slip_kiln::kiln::ast::QualType) -> Option<DeclId> {
    use slip_kiln::kiln::ast::types::TypeView;
    let ast = u.ast();
    let mut q = ast.types.canonical(q);
    for _ in 0..64 {
        match ast.types.view(q.ty()) {
            TypeView::Record(d) | TypeView::Enum(d) => {
                let d = ast.first(d);
                return ast.decls.get(d).name().is_empty().then_some(d);
            }
            TypeView::Pointer(x) | TypeView::LValueRef(x) | TypeView::RValueRef(x) => {
                q = ast.types.canonical(x);
            }
            TypeView::ConstantArray(a) => q = ast.types.canonical(a.elem),
            TypeView::IncompleteArray(x) => q = ast.types.canonical(x),
            _ => return None,
        }
    }
    None
}

/// Whether the AST names `d` (an identifier) `name`.
fn named(u: &Unit<'_>, d: DeclId, name: &[u8]) -> bool {
    let ast = u.ast();
    ast.decls.get(d).name().as_ident().is_some_and(|s| ast.symbols().as_str(s).as_bytes() == name)
}

/// The case's files with every `replace` claim of `e` spliced in.
fn post_image(case: &Case, e: &Edits) -> Vec<(String, Vec<u8>)> {
    let mut files = case.files.clone();
    for (p, bytes) in &mut files {
        let mut edits: Vec<(usize, usize, Vec<u8>)> = e
            .claims
            .iter()
            .filter(|c| {
                c.stance == Stance::Replace && e.files[c.file as usize].path == p.as_bytes()
            })
            .map(|c| {
                let text: Vec<u8> = c
                    .pieces
                    .iter()
                    .flat_map(|p| match p {
                        Piece::Literal(b)
                        | Piece::Spelled { text: b, .. }
                        | Piece::Identifier { text: b, .. }
                        | Piece::Dependent { text: b, .. } => b.clone(),
                        Piece::Copy(_) => panic!("{}: a copy piece", case.name),
                    })
                    .collect();
                (c.lo as usize, c.hi as usize, text)
            })
            .collect();
        edits.sort_by_key(|e| std::cmp::Reverse(e.0));
        for (lo, hi, text) in edits {
            bytes.splice(lo..hi, text);
        }
    }
    files
}

/// The worker's rule (`docs/wp/WP-071.md` "Tests", the last bullet): a
/// diagnosed unit is not given to the rename; called on one all the same,
/// `run` returns without panicking.
#[test]
fn run_on_a_diagnosed_unit_does_not_panic() {
    let files =
        [("main.cpp", &b"namespace n { void f(); }\nvoid g() { n::f(); undeclared(); }\n"[..])];
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, "diagnosed-run", &files).unwrap();
    let root = tree.root().to_str().unwrap().to_owned();
    let obs = tree.observer("main.cpp", "c++20", &[]);
    let case = Case {
        name: "diagnosed-run".into(),
        dir: PathBuf::new(),
        target: vec![b"n".to_vec(), b"f".to_vec()],
        kind: TargetKind::Function,
        new_name: b"g2".to_vec(),
        args: Vec::new(),
        dependent: Dependent::Offer,
        files: Vec::new(),
    };
    let t = transform(&case, &root);
    let (_, r) = tree
        .parse(&obs, &written_options(), |u| {
            assert!(u.errors() > 0);
            let subject = |p: &[u8]| p.to_vec();
            slip_digest::map::with_input(u, &subject, |input| {
                let mut keys = Keys::new(input);
                let sites = slip_kiln::sites::Sites::new(u, &t.ownership);
                slip_refactor::run(&t, request_id(&t), u, &mut keys, &|f| sites.file_ref(f))
                    .map(|e| e.subjects.len())
            })
        })
        .unwrap();
    let r = r.expect("parsed").expect("with_input");
    assert_eq!(r, Ok(1), "the seed is found in the diagnosed unit");
}

/// `Err` is a failure of Slip, never a fact about the subject: a request
/// that is not a rename, one that breaks §3 (a keyword new name, a new
/// name with a universal-character-name), a unit parsed without
/// `written` or without the preprocessing record.
#[test]
fn requests_the_rename_does_not_run() {
    let files = [("main.cpp", &b"namespace n { void f(); }\n"[..])];
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, "requests", &files).unwrap();
    let root = tree.root().to_str().unwrap().to_owned();
    let obs = tree.observer("main.cpp", "c++20", &[]);
    let case = |new: &[u8]| Case {
        name: "requests".into(),
        dir: PathBuf::new(),
        target: vec![b"n".to_vec(), b"f".to_vec()],
        kind: TargetKind::Function,
        new_name: new.to_vec(),
        args: Vec::new(),
        dependent: Dependent::Offer,
        files: Vec::new(),
    };
    let good = transform(&case(b"g"), &root);
    let keyword = transform(&case(b"delete"), &root);
    let ucn = transform(&case(b"caf\\u00e9"), &root);
    let mut script = good.clone();
    script.kind = TransformKind::Script;
    let results = |options: ParseOptions| {
        let (_, r) = tree
            .parse(&obs, &options, |u| {
                let subject = |p: &[u8]| p.to_vec();
                slip_digest::map::with_input(u, &subject, |input| {
                    let sites = slip_kiln::sites::Sites::new(u, &good.ownership);
                    let files = |f| sites.file_ref(f);
                    // Each is refused before its id is read; an invalid
                    // request has no encoding, so the id is a placeholder.
                    [&good, &keyword, &ucn, &script].map(|t| {
                        let id = if t == &good { request_id(t) } else { Digest([0x1d; 32]) };
                        slip_refactor::run(t, id, u, &mut Keys::new(input), &files).err()
                    })
                })
            })
            .unwrap();
        r.unwrap().unwrap()
    };
    let [good_r, keyword_r, ucn_r, script_r] = results(written_options());
    assert_eq!(good_r, None);
    assert!(keyword_r.unwrap().contains("a keyword of C++"));
    assert!(ucn_r.unwrap().contains("not an identifier"));
    assert!(script_r.unwrap().contains("runs a rename"));
    let [plain, ..] = results(ParseOptions::default());
    assert!(plain.unwrap().contains("without ParseOptions::written"));
    // `name_taken` needs the preprocessing record (§9.5): a unit parsed
    // without it is refused, not run with the macro check skipped.
    let mut no_record = written_options();
    no_record.pp_record = false;
    let [no_record_r, ..] = results(no_record);
    assert!(no_record_r.unwrap().contains("without the preprocessing record"));
}

/// The key a rename's rule maps to has the old name (a sanity check of
/// the rule's direction, `spec/verify.md` §2.1).
#[test]
fn a_rule_maps_the_new_name_to_the_old() {
    let case = read_case(&cases_dir().join("s9_3-declaration"));
    let (_scratch, _tree, Ran::Edits(e)) = run_case(&case) else { panic!("diagnosed") };
    let rule = e.subjects[0].rule.as_ref().expect("a rule");
    assert_eq!(rule.name, Name::Identifier(case.new_name.clone()));
    assert_eq!(rule.to_name, Name::Identifier(case.target.last().unwrap().clone()));
}

fn edits_of(dir: &str) -> (case_scratch::Scratch, Tree, Edits) {
    let case = read_case(&cases_dir().join(dir));
    let (scratch, tree, Ran::Edits(e)) = run_case(&case) else { panic!("{dir}: diagnosed") };
    (scratch, tree, *e)
}

/// Review of WP-071, A4 (`spec/digest.md` §3.4): a friend declaration that
/// does not define the function is not followed by `origin`, so a header's
/// use spells the same key in a unit that instantiates the template before
/// the header and in one that instantiates it after. Two observers giving
/// two pieces at one range would make the reduce divergent.
#[test]
fn a_friend_that_does_not_define_gives_one_piece() {
    let at = |e: &Edits| {
        let c = e
            .claims
            .iter()
            .find(|c| e.files[c.file as usize].path == b"use.h")
            .expect("a claim in use.h");
        (c.lo, c.hi, c.stance, c.pieces.clone(), c.subjects.clone())
    };
    let (_before_scratch, _before_tree, before) =
        edits_of("wp103-friend-not-defining-instantiated-before-use");
    let (_after_scratch, _after_tree, after) =
        edits_of("wp103-friend-not-defining-instantiated-after-use");
    assert_eq!(at(&before), at(&after));
    let seed = before.subjects.iter().find(|s| s.role == Role::Seed).unwrap().id;
    assert!(matches!(&at(&before).3[..], [Piece::Spelled { key, .. }] if *key == seed));
}

/// Review of WP-071, A5 (`spec/edits.md` §9.2): whether a subject carries
/// a rule is a function of its key and the request, never of what else
/// the observer saw. The seed has its rule (an equal one) in the unit that
/// instantiates the class template defining it as a friend and in the one
/// that does not. Where its key follows the pattern member it is no longer
/// `unsupported` (`docs/wp/WP-119.md` item 4): the digest accepts the rule.
#[test]
fn a_seed_rule_does_not_depend_on_instantiation() {
    let seed = |e: &Edits| e.subjects.iter().find(|s| s.role == Role::Seed).unwrap().clone();
    let (_inst_scratch, _inst_tree, inst) = edits_of("wp103-friend-defining-instantiated");
    let inst = seed(&inst);
    let (_not_scratch, _not_tree, not) = edits_of("wp103-friend-defining-not-instantiated");
    let not = seed(&not);
    assert_eq!(inst.id, not.id);
    assert!(inst.rule.is_some());
    assert_eq!(inst.rule, not.rule);
    assert_eq!(inst.flags, 0);
    assert_eq!(not.flags, 0);
}

/// `docs/wp/WP-149.md` item 3 (WP-066 F4, WP-073 F3, `spec/edits.md` §9.3):
/// the explicit instantiation after the member's explicit specialisation is
/// now reached (`s9_3-member-explicit-instantiation-after-specialisation`,
/// unmarked): all three tokens are claimed, the follower carries no flag,
/// the rename verifies end to end by the digest, and leaving the explicit
/// instantiation behind fails to compile.
#[test]
fn f3_explicit_instantiation_after_specialisation_verifies() {
    let case = cases()
        .into_iter()
        .find(|c| c.name == "s9_3-member-explicit-instantiation-after-specialisation")
        .expect("the F3 directory");
    let (_scratch, _tree, Ran::Edits(e)) = run_case(&case) else { panic!("F3 diagnosed") };
    assert!(e.subjects.iter().all(|s| s.flags == 0), "{:?}", e.subjects);
    let files = post_image(&case, &e);
    let main = &files.iter().find(|(p, _)| p == "main.cpp").unwrap().1;
    assert!(main.ends_with(b"template void S<int>::g(); }\n"), "{}", String::from_utf8_lossy(main));
    let src: Vec<(&str, &[u8])> =
        case.files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    let r = end_to_end("wp149-f3-e2e", &src, &["main.cpp"], &["n", "S", "f"], "g", &right);
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        end_to_end("wp149-f3-left-behind", &src, &["main.cpp"], &["n", "S", "f"], "g", &|post| {
            edit_back(post, "main.cpp", "template void S<int>::g();", "template void S<int>::f();");
        })
    }));
    assert!(failed.is_err(), "leaving explicit instantiation behind must fail verification");
}

/// `docs/wp/WP-073.md` part C and `docs/wp/WP-119.md` item 4
/// (`spec/edits.md` §9.2, `spec/digest.md` §3.4): the followers of a member
/// of a class template carry no flag. In the post-image of every directory
/// of WP-073 (its `test.txt` names a part of the package or its fix round)
/// with followers and no flag, the seeds' rules alone give each subject's
/// id to a declaration named like the new name (the instantiated member
/// takes the pattern member's name as the rules map it); and with the
/// followers' own rules added, which the digest now accepts, no key is
/// indeterminate and every subject's id is still given (until WP-119 those
/// rules made it `key/rule-on-instantiated-member`, and the followers were
/// `unsupported` for it).
#[test]
#[allow(clippy::too_many_lines, reason = "compares each fixture under two rule tables")]
fn followers_of_class_template_members_map_with_their_seed() {
    let mut checked = 0;
    for case in cases() {
        let request = std::fs::read_to_string(case.dir.join("test.txt")).unwrap();
        if is_pending(&case) || !(request.contains("WP-073 part") || request.contains("WP-073 fix"))
        {
            continue;
        }
        let (_scratch, _tree, Ran::Edits(e)) = run_case(&case) else { continue };
        let followers: Vec<_> = e.subjects.iter().filter(|s| s.role == Role::Follower).collect();
        let only_this_flag = !followers.is_empty()
            && e.subjects.iter().all(|s| s.flags == 0)
            && e.claims.iter().all(|c| matches!(c.stance, Stance::Replace | Stance::Keep));
        if !only_this_flag {
            continue;
        }
        let rules = |with_followers: bool| {
            let r: Vec<_> = e
                .subjects
                .iter()
                .filter(|s| with_followers || s.role != Role::Follower)
                .filter_map(|s| s.rule.clone())
                .collect();
            RuleTable::new(r).expect("a rule table")
        };
        let files = post_image(&case, &e);
        let new_name = case.new_name.clone();
        let walk = |table: RuleTable, tag: &str| {
            let name = format!("{}-{tag}", case.name);
            let (scratch, tree, result) = with_unit(&name, &files, &case.args, |u, _, root| {
                let prefix = format!("{root}/");
                let subject = |p: &[u8]| p.strip_prefix(prefix.as_bytes()).unwrap_or(p).to_vec();
                slip_digest::map::with_input(u, &subject, |input| {
                    let mut keys = Keys::with_rules(
                        input,
                        &table,
                        slip_digest::ReadOnly::NO_FILE,
                        &[],
                        &[],
                        &[],
                    );
                    let mut ids = BTreeSet::new();
                    let mut causes = Vec::new();
                    for d in u.ast().decls.ids() {
                        if !named(u, d, &new_name) {
                            continue;
                        }
                        match keys.key_id(keys.entity(d)) {
                            Ok(id) => {
                                ids.insert(id);
                            }
                            Err(NoKey::Indeterminate(c)) => {
                                // Whether the entity is a friend a class
                                // template defines, instantiated here.
                                let ast = u.ast();
                                let friend = ast.redecls_of(keys.entity(d)).any(|x| {
                                    ast.instantiated_from(x).is_some()
                                        && ast.decls.get(x).misc().friend() != FriendKind::None
                                });
                                let tag = if friend { " (instantiated friend)" } else { "" };
                                causes.push(format!("{c:?}{tag}"));
                            }
                            Err(_) => {}
                        }
                    }
                    (ids, causes)
                })
                .expect("with_input")
            });
            let result =
                result.unwrap_or_else(|| panic!("{}: the post-image has errors", case.name));
            (scratch, tree, result)
        };
        // Where the seed is itself an instantiated member (a friend the
        // class template defines, redeclared at namespace scope: F4), the
        // seeds' rules alone put a rule on an instantiated member with none
        // on its pattern: indeterminate, as it should be, only for that
        // cause and only on such a friend; the pattern's rule (a
        // follower's) beside it, below, makes it the key following gives.
        let (_post_scratch, _post_tree, (ids, causes)) = walk(rules(false), "seeds");
        if causes.is_empty() {
            for s in &e.subjects {
                assert!(ids.contains(&s.id), "{}: no declaration has {}", case.name, short(&s.id));
            }
        } else {
            assert!(
                causes.iter().all(|c| {
                    c.contains("rule-on-instantiated-member")
                        && c.ends_with("(instantiated friend)")
                }),
                "{}: indeterminate under the seeds' rules: {causes:?}",
                case.name
            );
        }
        let (_post_scratch, _post_tree, (ids, causes)) = walk(rules(true), "all");
        assert!(
            causes.is_empty(),
            "{}: indeterminate under every subject's rule: {causes:?}",
            case.name
        );
        for s in &e.subjects {
            assert!(
                ids.contains(&s.id),
                "{}: with every rule, no declaration has {}",
                case.name,
                short(&s.id)
            );
        }
        checked += 1;
    }
    assert!(checked >= 6, "only {checked} directories with followers were checked");
}

/// `docs/wp/WP-073.md` part C, with §4.1: a seed that is a member of a
/// class template has one rule and no flag whether or not the observer
/// instantiates the class; the followers come only where it does.
#[test]
fn a_class_template_member_seed_does_not_depend_on_instantiation() {
    let (_inst_scratch, _inst_tree, inst) = edits_of("s9_2-class-template-member-function");
    let (_not_scratch, _not_tree, not) = edits_of("s9_2-class-template-member-not-instantiated");
    let seed = |e: &Edits| e.subjects.iter().find(|s| s.role == Role::Seed).unwrap().clone();
    let (a, b) = (seed(&inst), seed(&not));
    assert_eq!((a.id, &a.rule, a.flags), (b.id, &b.rule, b.flags));
    assert!(a.rule.is_some() && a.flags == 0);
    let followers = |e: &Edits| e.subjects.iter().filter(|s| s.role == Role::Follower).count();
    assert_eq!((followers(&inst), followers(&not)), (1, 0));
    assert!(inst.subjects.iter().all(|s| s.role != Role::Follower || s.of == [a.id]));
}

// ---------------------------------------------------------------------
// Families across observers (`docs/wp/WP-072.md` "Tests", the last
// paragraph): two observers' sections reduced (`slip_reduce`, §5.2).

/// The shards of `mains`, each parsed as an observer of one tree of
/// `files`, with the run of `t` over it as its `edits` section.
fn map_shards(
    name: &str,
    files: &[(&str, &[u8])],
    mains: &[&str],
    std: &str,
    t: &dyn Fn(&str) -> Transform,
) -> (case_scratch::Scratch, Tree, Transform, Vec<slip_model::Shard>) {
    let scratch = case_scratch::Scratch::from_root(common::work_root, name).unwrap();
    let (tree, transform, shards) = map_shards_in(&scratch, name, files, mains, std, t);
    (scratch, tree, transform, shards)
}

/// `map_shards` with the tree under `base`: the folding root for a test
/// about spelling on a volume that folds (`common::folding_root`).
fn map_shards_in(
    base: &case_scratch::Scratch,
    name: &str,
    files: &[(&str, &[u8])],
    mains: &[&str],
    std: &str,
    t: &dyn Fn(&str) -> Transform,
) -> (Tree, Transform, Vec<slip_model::Shard>) {
    let tree = Tree::new(base, name, files).unwrap();
    let root = tree.root().to_str().unwrap().to_owned();
    let t = t(&root);
    let mut shards = Vec::new();
    for main in mains {
        let obs = tree.observer(main, std, &[]);
        let (mut shard, r) = tree
            .parse(&obs, &written_options(), |u| {
                assert_eq!(u.errors(), 0, "{name}: {main} has errors");
                let prefix = format!("{root}/");
                let subject = |p: &[u8]| p.strip_prefix(prefix.as_bytes()).unwrap_or(p).to_vec();
                slip_digest::map::with_input(u, &subject, |input| {
                    let mut keys = Keys::new(input);
                    let sites = slip_kiln::sites::Sites::new(u, &t.ownership);
                    slip_refactor::run(&t, request_id(&t), u, &mut keys, &|f| sites.file_ref(f))
                        .expect("run")
                })
                .expect("with_input")
            })
            .unwrap();
        shard.edits = Some(r.expect("parsed"));
        shards.push(shard);
    }
    (tree, t, shards)
}

/// The shards in plan order (`slip_reduce::Shards`).
struct Plan(Vec<slip_model::Shard>);

impl slip_reduce::Shards for Plan {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(index).map(slip_model::Shard::to_bytes))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.0[index].observer
    }
}

/// Reduces the shards of `t`.
fn reduced(
    name: &str,
    t: &Transform,
    shards: Vec<slip_model::Shard>,
) -> (case_scratch::Scratch, slip_reduce::Reduced) {
    let id = slip_model::formats::content_id(&t.to_bytes()).unwrap();
    let scratch =
        case_scratch::Scratch::from_root(common::work_root, &format!("{name}-scratch")).unwrap();
    let options = slip_reduce::Options::new(scratch.to_path_buf());
    let r = slip_reduce::reduce(t, id, Digest([0x50; 32]), 1, &Plan(shards), &options)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    (scratch, r)
}

/// Two observers that share only the base class: one sees the seed
/// `D1::f` overriding `B::f`, the other `D2::f` overriding `B::f` and an
/// unrelated `X::f`. The request names `n::D1::f`.
fn family_over_two_observers(
    name: &str,
) -> (
    case_scratch::Scratch,
    Tree,
    case_scratch::Scratch,
    Vec<slip_model::Shard>,
    slip_reduce::Reduced,
) {
    let files: [(&str, &[u8]); 3] = [
        ("base.h", b"namespace n { struct B { virtual void f(); }; }\n"),
        ("a.cpp", b"#include \"base.h\"\nnamespace n { struct D1 : B { void f() override; }; }\nvoid ha(n::D1& d) { d.f(); }\n"),
        ("b.cpp", b"#include \"base.h\"\nnamespace n { struct D2 : B { void f() override; }; }\nnamespace n { struct X { virtual void f(); }; }\nvoid hb(n::B& b, n::X& x) { b.f(); x.f(); }\n"),
    ];
    let case = |root: &str| {
        let c = Case {
            name: name.into(),
            dir: PathBuf::new(),
            target: vec![b"n".to_vec(), b"D1".to_vec(), b"f".to_vec()],
            kind: TargetKind::Function,
            new_name: b"g".to_vec(),
            args: Vec::new(),
            dependent: Dependent::Offer,
            files: Vec::new(),
        };
        transform(&c, root)
    };
    let (map_scratch, tree, t, shards) =
        map_shards(name, &files, &["a.cpp", "b.cpp"], "c++20", &case);
    let (reduce_scratch, r) = reduced(name, &t, shards.clone());
    (map_scratch, tree, reduce_scratch, shards, r)
}

/// The subject of `shard` displayed as `display`.
fn subject_named(shard: &slip_model::Shard, display: &str) -> slip_model::edits::Subject {
    let e = shard.edits.as_ref().unwrap();
    e.subjects.iter().find(|s| s.display == display).unwrap_or_else(|| panic!("{display}")).clone()
}

/// The family is selected whole: the second observer has no seed, and its
/// `D2::f` is reached from the seed through `B::f`, which both observers
/// link. Every declaration of the three is edited.
#[test]
fn a_family_split_over_two_observers_is_selected_whole() {
    let (_map_scratch, _tree, _reduce_scratch, shards, r) =
        family_over_two_observers("family-two-observers-whole");
    let (a, b) = (&shards[0], &shards[1]);
    let d1 = subject_named(a, "n::D1::f()");
    let base = subject_named(a, "n::B::f()");
    let d2 = subject_named(b, "n::D2::f()");
    assert_eq!(d1.role, Role::Seed);
    assert_eq!(subject_named(b, "n::B::f()").role, Role::Candidate);
    assert!(!b.edits.as_ref().unwrap().subjects.iter().any(|s| s.role == Role::Seed));
    let set = &r.edits;
    assert_eq!(set.state, slip_model::editset::SetState::Accepted, "{:?}", set.refusals);
    let selected: BTreeSet<Digest> = set.subjects.iter().map(|s| s.id).collect();
    for id in [d1.id, base.id, d2.id] {
        assert!(selected.contains(&id), "{} not selected", short(&id));
    }
    // Each of the three is renamed where it is declared.
    for (path, id) in [("base.h", base.id), ("a.cpp", d1.id), ("b.cpp", d2.id)] {
        let edited = set.edits.iter().any(|e| {
            set.files[e.file as usize].path.ends_with(format!("/{path}").as_bytes())
                && e.subjects.contains(&id)
        });
        assert!(edited, "{path}: no edit of {}", short(&id));
    }
    assert!(r.declared.is_some());
}

/// An unrelated family is not selected: `X::f` is a candidate of the
/// second observer with no link to the seed's family, so its claims are
/// `keep`s of the edit set and nothing of it is edited or ruled.
#[test]
fn an_unrelated_family_is_not_selected_and_kept() {
    let (_map_scratch, _tree, _reduce_scratch, shards, r) =
        family_over_two_observers("family-two-observers-unrelated");
    let b = &shards[1];
    let x = subject_named(b, "n::X::f()");
    assert_eq!(x.role, Role::Candidate);
    let eb = b.edits.as_ref().unwrap();
    assert!(!eb.links.iter().any(|l| l.a == x.id || l.b == x.id), "X::f is linked");
    let set = &r.edits;
    assert_eq!(set.state, slip_model::editset::SetState::Accepted, "{:?}", set.refusals);
    assert!(!set.subjects.iter().any(|s| s.id == x.id), "X::f selected");
    assert!(!set.edits.iter().any(|e| e.subjects.contains(&x.id)), "X::f edited");
    // Every claim the second observer made for X::f is kept.
    let file = |i: u64| eb.files[i as usize].path.clone();
    let mut claimed = 0;
    for c in eb.claims.iter().filter(|c| c.subjects.contains(&x.id)) {
        claimed += 1;
        let kept = set.kept.iter().any(|p| {
            set.files[p.file as usize].path == file(c.file) && (p.lo, p.hi) == (c.lo, c.hi)
        });
        assert!(kept, "the claim at {}..{} is not kept", c.lo, c.hi);
    }
    assert_eq!(claimed, 2, "X::f's declaration and its call");
    let rules = r.declared.as_ref().map(|d| d.rules().rules().len());
    assert_eq!(rules, Some(3), "the three functions of the family, and no other");
}

// ---------------------------------------------------------------------
// End to end (`docs/wp/WP-120.md` "Tests"): the shards of every observer
// reduced, the accepted edits applied, and each observer's pre-image
// (digested with no rule) compared with its post-image (digested under
// the run's rules), unit by unit, as verification compares them
// (`spec/verify.md` §1, `spec/digest.md` §3.4).

/// What one end-to-end run gave.
#[derive(Debug)]
struct EndToEnd {
    _trees: Vec<(Tree, case_scratch::Scratch)>,
    _reduce_scratch: case_scratch::Scratch,
    /// Reduce's refusals of subjects (`cause display`) and of sites
    /// (`cause`), sorted.
    refusals: Vec<String>,
    /// Per observer (`main: kind name`): the units whose digest differs,
    /// is only on one side, or is indeterminate on either. Empty: the
    /// rename verifies.
    differences: Vec<String>,
    /// The set's accepted edits (`<path>:<lo>`), its kept and unresolved
    /// ranges, and its instances (`<edited|refused> <path>:<lo> <spec
    /// display> <subject displays> x<observers>`, WP-139).
    edits: Vec<String>,
    kept: usize,
    unresolved: usize,
    instances: Vec<String>,
    /// The set's reports (`<severity>: <message>`, WP-152: naming the
    /// specialisation and declaration found for `captured_at_instance`).
    reports: Vec<String>,
    /// The keys of the units the set exempts (its `changed` in force).
    /// No row of §9.4 exempts a unit since WP-139's second review: always
    /// 0, asserted where a dependent name is edited.
    exempt: usize,
    /// The declared tokens the run's cover check finds not instantiated
    /// (`<token> in <main>`, WP-294, `slip_verify::tokens`): an entry with
    /// no row in its observer that no other observer without differences
    /// vouches for the same copy. Residue `not_instantiated`, not
    /// verified.
    not_instantiated: Vec<String>,
}

/// A tree's files: path and bytes.
type Image = Vec<(String, Vec<u8>)>;

/// The shards of `mains` over `files`, reduced, applied, and verified;
/// `wrong` changes the post-image before it is digested (the wrong edit
/// beside a right one). Every rule of the run is kept: a rule on a member
/// of an instantiated specialisation is the digest's to accept
/// (`docs/wp/WP-119.md` item 1; until then the tests ran with those rules
/// deleted, `Wp119::Simulated`). Besides the units, each observer's rule
/// use is checked: a rule whose `direct` is not 0 there makes the
/// observer stale (`spec/verify.md` §9.2), a difference `stale <name>`.
fn end_to_end(
    name: &str,
    files: &[(&str, &[u8])],
    mains: &[&str],
    target: &[&str],
    new: &str,
    wrong: &dyn Fn(&mut Image),
) -> EndToEnd {
    end_to_end_with(name, files, mains, target, new, Dependent::Offer, "c++20", wrong)
}

/// [`end_to_end`] with the request's `dependent` and the observers'
/// language standard `std` (`c++23` for an explicit object parameter,
/// item 7). The units the set
/// exempts (`changed` in force, §6.2) are left out of the comparison, as
/// verification leaves them out; a rename exempts none (§9.4, "No holder
/// is exempt").
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "the harness: the request, the run and its verification in one place"
)]
fn end_to_end_with(
    name: &str,
    files: &[(&str, &[u8])],
    mains: &[&str],
    target: &[&str],
    new: &str,
    dependent: Dependent,
    std: &str,
    wrong: &dyn Fn(&mut Image),
) -> EndToEnd {
    end_to_end_kind(name, files, mains, target, TargetKind::Function, new, dependent, std, wrong)
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "the harness: the request, the run and its verification in one place"
)]
fn end_to_end_kind(
    name: &str,
    files: &[(&str, &[u8])],
    mains: &[&str],
    target: &[&str],
    kind: TargetKind,
    new: &str,
    dependent: Dependent,
    std: &str,
    wrong: &dyn Fn(&mut Image),
) -> EndToEnd {
    let request = |root: &str| {
        let c = Case {
            name: name.into(),
            dir: PathBuf::new(),
            target: target.iter().map(|c| c.as_bytes().to_vec()).collect(),
            kind,
            new_name: new.as_bytes().to_vec(),
            args: Vec::new(),
            dependent,
            files: Vec::new(),
        };
        transform(&c, root)
    };
    let (map_scratch, tree, t, shards) = map_shards(name, files, mains, std, &request);
    let (reduce_scratch, r) = reduced(name, &t, shards);
    let set = &r.edits;
    let display = |id: &Digest| {
        set.subjects.iter().find(|s| s.id == *id).map_or_else(|| short(id), |s| s.display.clone())
    };
    let mut refusals: Vec<String> = set
        .refusals
        .iter()
        .map(|x| {
            let reason = if x.reason == Reason::None {
                String::new()
            } else {
                format!(" {}", x.reason.name())
            };
            match &x.subject {
                Some(id) => format!("{:?}{reason} {}", x.cause, display(id)),
                None => format!("{:?}{reason}", x.cause),
            }
        })
        .collect();
    refusals.sort();
    refusals.dedup();
    let at = |file: u64, lo: u64| {
        let path = String::from_utf8_lossy(&set.files[file as usize].path).into_owned();
        format!("{}:{lo}", path.rsplit('/').next().unwrap_or_default())
    };
    let edits: Vec<String> = set.edits.iter().map(|e| at(e.file, e.lo)).collect();
    let instances: Vec<String> = set
        .instances
        .iter()
        .map(|x| {
            let i = &x.instance;
            let p = &i.place;
            let edited = set.edits.iter().any(|e| (e.file, e.lo, e.hi) == (p.file, p.lo, p.hi));
            let subs: Vec<String> = i.subjects.iter().map(display).collect();
            format!(
                "{} {} {} [{}] x{}",
                if edited { "edited" } else { "refused" },
                at(p.file, p.lo),
                i.display,
                subs.join(","),
                x.observers
            )
        })
        .collect();
    let reports: Vec<String> = set
        .reports
        .iter()
        .map(|x| {
            format!("{}: {}", x.report.severity.name(), String::from_utf8_lossy(&x.report.message))
        })
        .collect();
    let exempt: BTreeSet<Digest> =
        set.changed.iter().filter(|c| c.in_force).map(|c| c.key).collect();
    let mut trees = vec![(tree, map_scratch)];
    let out = EndToEnd {
        _trees: Vec::new(),
        _reduce_scratch: reduce_scratch,
        refusals,
        differences: Vec::new(),
        edits,
        kept: set.kept.len(),
        unresolved: set.unresolved.len(),
        instances,
        reports,
        exempt: exempt.len(),
        not_instantiated: Vec::new(),
    };
    if set.state != slip_model::editset::SetState::Accepted {
        return EndToEnd { _trees: trees, ..out };
    }
    let mut post = applied(name, set, files);
    wrong(&mut post);
    let rules: Vec<_> = set.subjects.iter().filter_map(|s| s.rule.clone()).collect();
    let table = RuleTable::new(rules).expect("a rule table");
    let none = RuleTable::new(Vec::new()).unwrap();
    let pre: Vec<(String, Vec<u8>)> =
        files.iter().map(|(p, b)| ((*p).to_owned(), b.to_vec())).collect();
    let tokens = declared_tokens(set, files);
    let mut differences = Vec::new();
    let mut homes = Vec::new();
    for main in mains {
        let before = differences.len();
        let (pre_scratch, pre_tree, (a, _, _)) =
            digest_units(&format!("{name}-pre"), &pre, main, std, &none, &[]);
        let (post_scratch, post_tree, (b, uses, token_homes)) =
            digest_units(&format!("{name}-post"), &post, main, std, &table, &tokens);
        trees.extend([(pre_tree, pre_scratch), (post_tree, post_scratch)]);
        for u in uses.iter().filter(|u| u.direct != 0) {
            let rule = &table.rules()[usize::try_from(u.rule).unwrap()];
            if rule.kind != slip_model::keys::KeyKind::Namespace {
                differences.push(format!("{main}: stale {:?}", rule.to_name));
            }
        }
        for (key, (digest, indeterminate, n)) in &a {
            if exempt.contains(key) {
                continue;
            }
            match b.get(key) {
                None => differences.push(format!("{main}: removed {n}")),
                Some((d2, i2, _)) if d2 != digest || *indeterminate || *i2 => {
                    differences.push(format!("{main}: changed {n}"));
                }
                Some(_) => {}
            }
        }
        for (key, (_, _, n)) in &b {
            if !a.contains_key(key) && !exempt.contains(key) {
                differences.push(format!("{main}: added {n}"));
            }
        }
        homes.push((differences.len() == before, token_homes));
    }
    // The run's cover check (`spec/verify.md` §9.4): an observer is
    // `verified` here when it has no difference.
    let observed: Vec<slip_verify::tokens::Observed<'_>> = homes
        .iter()
        .map(|(verified, t)| slip_verify::tokens::Observed { verified: *verified, tokens: t })
        .collect();
    let not_instantiated = slip_verify::tokens::cover(&observed)
        .iter()
        .flat_map(|c| {
            c.not_instantiated.iter().map(move |&i| format!("{} in {}", c.token, mains[i]))
        })
        .collect();
    EndToEnd { _trees: trees, differences, not_instantiated, ..out }
}

/// The tokens the set declares (`Declared.tokens`, from the landings of
/// its dependent pieces, as `slip_reduce::declared` derives them), with
/// each file given by its path in the tree, as [`digest_units`] gives the
/// walk's subject paths.
fn declared_tokens(
    set: &slip_model::editset::EditSet,
    files: &[(&str, &[u8])],
) -> Vec<slip_model::declared::Token> {
    let landings = slip_model::landings::dependent_landings(set).expect("a layout");
    landings
        .into_iter()
        .map(|l| {
            let path = &set.files[l.file].path;
            let file = files
                .iter()
                .map(|(p, _)| *p)
                .find(|p| path.ends_with(format!("/{p}").as_bytes()))
                .expect("a file of the tree");
            slip_model::declared::Token {
                file: file.as_bytes().to_vec(),
                lo: l.lo,
                hi: l.hi,
                was: l.was,
                now: l.now,
            }
        })
        .collect()
}

thread_local! {
    /// The tree's paths the post-image's walk reads as read-only
    /// ([`with_post_read_only`]); empty: every file is owned.
    static POST_READ_ONLY: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// `f` with the post-image walks of [`digest_units`] (those under rules)
/// reading the files `paths` of the tree as read-only (a dependency's
/// headers, `spec/verify.md` §2.1): their entities are not mapped.
fn with_post_read_only<R>(paths: &[&str], f: impl FnOnce() -> R) -> R {
    POST_READ_ONLY.with(|r| *r.borrow_mut() = paths.iter().map(|p| (*p).to_owned()).collect());
    let out = f();
    POST_READ_ONLY.with(|r| r.borrow_mut().clear());
    out
}

/// The units of an observer: key to digest, whether it is indeterminate,
/// and its name.
type Units = std::collections::BTreeMap<Digest, (Digest, bool, String)>;

/// Every unit of observer `main` of the tree `files`, digested under
/// `rules` (every file owned) and the declared `tokens` (the post-image's,
/// `spec/digest.md` §8.2), how each rule was used
/// (`spec/verify.md` §9.1), and the homes of the tokens it compared mapped
/// (section 39, WP-294).
fn digest_units(
    name: &str,
    files: &[(String, Vec<u8>)],
    main: &str,
    std: &str,
    rules: &RuleTable,
    tokens: &[slip_model::declared::Token],
) -> (
    case_scratch::Scratch,
    Tree,
    (Units, Vec<slip_model::agreement::Use>, Vec<slip_model::TokenHomes>),
) {
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    let read_only_paths: Vec<String> =
        if rules.is_empty() { Vec::new() } else { POST_READ_ONLY.with(|r| r.borrow().clone()) };
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, name, &refs).unwrap();
    let root = tree.root().to_str().unwrap().to_owned();
    let obs = tree.observer(main, std, &[]);
    let (_, r) = tree
        .parse(&obs, &written_options(), |u| {
            assert_eq!(u.errors(), 0, "{name}: {main} has errors");
            let prefix = format!("{root}/");
            let subject = |p: &[u8]| p.strip_prefix(prefix.as_bytes()).unwrap_or(p).to_vec();
            slip_digest::map::with_input(u, &subject, |input| {
                let read_only_ids: Vec<slip_kiln::kiln::source::FileId> = input
                    .sm
                    .file_ids()
                    .filter(|f| {
                        let p = (input.subject_path)(*f);
                        read_only_paths.iter().any(|r| p == r.as_bytes())
                    })
                    .collect();
                let is_read_only = |f: slip_kiln::kiln::source::FileId| read_only_ids.contains(&f);
                let out = slip_digest::digest(
                    input,
                    &slip_digest::Options {
                        rules,
                        read_only: if read_only_ids.is_empty() {
                            slip_digest::ReadOnly::NO_FILE
                        } else {
                            slip_digest::ReadOnly::new(&is_read_only)
                        },
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: slip_digest::Detail::All,
                        names: true,
                        rule_use: !rules.is_empty(),
                        reach_net: false,
                        tokens,
                        owned_lists: false,
                        symbols: None,
                    },
                );
                let names: std::collections::BTreeMap<Digest, String> =
                    out.names.into_iter().collect();
                let mut units = std::collections::BTreeMap::new();
                for g in &out.digests.groups {
                    for unit in g.units.as_deref().unwrap_or(&[]) {
                        let n = names.get(&unit.key).cloned().unwrap_or_else(|| short(&unit.key));
                        units.insert(unit.key, (unit.digest, unit.is_indeterminate(), n));
                    }
                }
                (units, out.rule_use, out.token_homes)
            })
            .expect("with_input")
        })
        .unwrap();
    (tree_parent, tree, r.expect("parsed"))
}

/// The post-image: every accepted edit of `set` spliced into its file.
fn applied(name: &str, set: &slip_model::editset::EditSet, files: &[(&str, &[u8])]) -> Image {
    let mut post: Image = files.iter().map(|(p, b)| ((*p).to_owned(), b.to_vec())).collect();
    for (path, bytes) in &mut post {
        let suffix = format!("/{path}");
        let mut edits: Vec<(usize, usize, Vec<u8>)> = set
            .edits
            .iter()
            .filter(|e| set.files[e.file as usize].path.ends_with(suffix.as_bytes()))
            .map(|e| {
                let text: Vec<u8> = e
                    .pieces
                    .iter()
                    .flat_map(|p| match p {
                        Piece::Literal(b)
                        | Piece::Spelled { text: b, .. }
                        | Piece::Identifier { text: b, .. }
                        | Piece::Dependent { text: b, .. } => b.clone(),
                        Piece::Copy(_) => panic!("{name}: a copy piece"),
                    })
                    .collect();
                (e.lo as usize, e.hi as usize, text)
            })
            .collect();
        edits.sort_by_key(|e| std::cmp::Reverse(e.0));
        for (lo, hi, text) in edits {
            bytes.splice(lo..hi, text);
        }
    }
    post
}

/// No change to the post-image.
fn right(_: &mut Image) {}

/// In `path` of the post-image, `from` (once) replaced by `to`.
fn edit_back(post: &mut [(String, Vec<u8>)], path: &str, from: &str, to: &str) {
    let (_, bytes) = post.iter_mut().find(|(p, _)| p == path).expect(path);
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains(from), "{path}: no {from:?} in {text}");
    *bytes = text.replacen(from, to, 1).into_bytes();
}

/// `docs/wp/WP-120.md` item 1 (a), end to end: `struct D : B<int>` and an
/// observer that sees the base only. The rename verifies in both observers
/// with every rule kept, those of the members of `B<int>` and `B<long>`
/// included (`docs/wp/WP-119.md` item 1: until then WP-073's flag refused
/// the run, `SubjectUnsupported n::B<int>::f()` and `n::B<long>::f()`); and
/// the overrider left behind (the wrong edit) is a difference: the digest
/// writes what a function overrides (`spec/digest-kinds.md` `overrides`).
#[test]
fn wp120_override_of_an_instantiated_member_end_to_end() {
    let files: [(&str, &[u8]); 3] = [
        ("b.h", b"namespace n { template <class T> struct B { virtual void f(); }; }\n"),
        ("d.cpp", b"#include \"b.h\"\nnamespace n { struct D : B<int> { void f() override; }; }\nvoid h(n::D& d, n::B<int>& b) { d.f(); b.f(); }\n"),
        ("base.cpp", b"#include \"b.h\"\nvoid k(n::B<long>* b) { b->f(); }\n"),
    ];
    let run = |name: &str, wrong: &dyn Fn(&mut Image)| {
        end_to_end(name, &files, &["d.cpp", "base.cpp"], &["n", "D", "f"], "g", wrong)
    };
    let r = run("wp120-a-right", &right);
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    let w = run("wp120-a-wrong", &|post| {
        edit_back(post, "d.cpp", "void g() override;", "void f();");
    });
    assert!(w.differences.iter().any(|d| d.contains("n::D")), "{w:?}");
}

/// Item 1 (b), end to end: an overrider in a class template with a base
/// that is not dependent; one observer instantiates it, one sees the base
/// only. Not instantiated, it verifies; instantiated, it verifies too, with
/// the rule of `E<int>::f` kept (`docs/wp/WP-119.md` item 1: until then
/// refused, `SubjectUnsupported n::E<int>::f()`).
#[test]
fn wp120_override_in_a_class_template_end_to_end() {
    let base: (&str, &[u8]) = ("base.h", b"namespace n { struct Base { virtual void f(); }; }\n");
    let e: (&str, &[u8]) = ("e.h", b"#include \"base.h\"\nnamespace n { template <class T> struct E : Base { void f() override; }; }\n");
    let files = [
        base,
        e,
        ("use.cpp", b"#include \"e.h\"\nvoid h(n::E<int>& x, n::Base& b) { x.f(); b.f(); }\n"),
        ("only.cpp", b"#include \"base.h\"\nvoid k(n::Base& b) { b.f(); }\n"),
        ("pattern.cpp", b"#include \"e.h\"\n"),
    ];
    let target = ["n", "Base", "f"];
    let not = end_to_end("wp120-b-not", &files, &["pattern.cpp", "only.cpp"], &target, "g", &right);
    assert!(not.refusals.is_empty() && not.differences.is_empty(), "{not:?}");
    let r = end_to_end("wp120-b-right", &files, &["use.cpp", "only.cpp"], &target, "g", &right);
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    let w = end_to_end("wp120-b-wrong", &files, &["pattern.cpp"], &target, "g", &|post| {
        edit_back(post, "e.h", "void g() override;", "void f();");
    });
    assert!(!w.differences.is_empty(), "{w:?}");
}

/// Item 1 (c), end to end: a using-declaration in a class template's
/// pattern. Instantiated, the using-declaration of `F<int>` follows the
/// pattern's, with a rule the digest accepts (`docs/wp/WP-119.md` item 1:
/// until then refused, `SubjectUnsupported n::F<int>::f`), and its shadow,
/// not linked by Kiln, has a rule of its own. Both observers verify.
#[test]
fn wp120_using_declaration_in_a_class_template_end_to_end() {
    let files: [(&str, &[u8]); 3] = [
        ("f.h", b"namespace n { struct Base { void f(); }; template <class T> struct F : Base { using Base::f; }; }\n"),
        ("use.cpp", b"#include \"f.h\"\nvoid h(n::F<int>& x) { x.f(); }\n"),
        ("pattern.cpp", b"#include \"f.h\"\n"),
    ];
    let target = ["n", "Base", "f"];
    let not = end_to_end("wp120-c-not", &files, &["pattern.cpp"], &target, "g", &right);
    assert!(not.refusals.is_empty() && not.differences.is_empty(), "{not:?}");
    let r = end_to_end("wp120-c-right", &files, &["use.cpp", "pattern.cpp"], &target, "g", &right);
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
}

/// Item 1, the dependent base: one observer instantiates `G<B>` (the
/// pattern's name replaced), one sees the pattern only (kept): reduce sees
/// the disagreement (`contested`), and nothing else since
/// `docs/wp/WP-119.md` item 1 (before it the member of `G<n::B>` added
/// WP-073's flag, `SubjectUnsupported n::G<n::B>::f()`).
#[test]
fn wp120_dependent_base_over_two_observers_is_contested() {
    let files: [(&str, &[u8]); 3] = [
        ("g.h", b"namespace n { struct B { virtual void f(); }; template <class T> struct G : T { void f() override; }; }\n"),
        ("use.cpp", b"#include \"g.h\"\nvoid h(n::G<n::B>& x) { x.f(); }\n"),
        ("pattern.cpp", b"#include \"g.h\"\n"),
    ];
    let r =
        end_to_end("wp120-g", &files, &["use.cpp", "pattern.cpp"], &["n", "B", "f"], "g", &right);
    assert_eq!(r.refusals, ["Contested n::G::f()"], "{r:?}");
}

/// The refusals of a run as their causes, sorted, without subjects.
fn causes(r: &EndToEnd) -> Vec<&str> {
    let mut c: Vec<&str> =
        r.refusals.iter().map(|x| x.split(' ').next().unwrap_or_default()).collect();
    c.dedup();
    c
}

/// WP-120 fix round, F1 and F2, under `docs/wp/WP-119.md` item 6: a hidden
/// shadow follows its target and the member that hides it, renamed together
/// or neither. F1 (the using-declaration renamed, `using B::g;`, target and
/// hider not) is accepted and verifies (it was `mixed_follower` while the
/// digest wrote hidden shadows); F2 (the hider renamed and the target not,
/// or the reverse) stays refused (`mixed_follower`): the hidden declaration
/// would become visible.
#[test]
fn wp120_hidden_shadow_target_and_hider_end_to_end() {
    let f1: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n {\nstruct A { virtual void f(); };\nstruct B : A { void f() override; void f(int); };\nstruct D : B { using B::f; void f(int); };\n}\nvoid h(n::D& d) { d.f(); d.f(1); }\n",
    )];
    let r = end_to_end("wp120-f1", &f1, &["main.cpp"], &["n", "A", "f"], "g", &right);
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    let f2: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n {\nstruct B { void f(); void f(int); };\nstruct D : B { using B::f; void f(); };\n}\nvoid h(n::D& d) { d.f(); d.f(1); }\n",
    )];
    for (name, target) in
        [("wp120-f2-derived", ["n", "D", "f"]), ("wp120-f2-base", ["n", "B", "f"])]
    {
        let r = end_to_end(name, &f2, &["main.cpp"], &target, "g", &right);
        assert_eq!(causes(&r), ["MixedFollower"], "{name}: {r:?}");
    }
}

/// WP-120 fix round, question 3: a dependent using-declaration
/// instantiated with a base whose `f()` hides `X::f(int)`. Renamed alone,
/// the kept `using Base<T>::f;` (its name `unresolved`) would name
/// `X::f(int)`. Refused as `mixed_follower` on the instantiated
/// using-declaration (it follows the pattern's, which is not renamed),
/// with no WP-073 flag since `docs/wp/WP-119.md` item 4 (the review saw it
/// accepted with that flag lifted, and the digest show the shadow changed).
#[test]
fn wp120_dependent_using_partly_selected_end_to_end() {
    let files: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n {\nstruct X { void f(int); };\ntemplate <class U> struct Base : X { void f(); };\ntemplate <class T> struct F : Base<T> { using Base<T>::f; };\n}\nvoid h(n::F<int>& x) { x.f(); }\n",
    )];
    let r = end_to_end("wp120-q3", &files, &["main.cpp"], &["n", "Base", "f"], "g", &right);
    assert!(causes(&r).contains(&"MixedFollower"), "{r:?}");
}

/// WP-120 fix round, F4: a local class deriving from `T`, in a function
/// template and in a member function of an instantiated class template,
/// instantiated with a base in the family in one observer and not in the
/// other: kept in one, replaced in the other (`contested`).
#[test]
fn wp120_local_class_dependent_base_over_two_observers_is_contested() {
    let ft: [(&str, &[u8]); 3] = [
        ("t.h", b"namespace n { struct B { virtual void f(); }; }\ntemplate <class T> int t() { struct L : T { void f() override {} }; L l; l.f(); return 0; }\n"),
        ("use.cpp", b"#include \"t.h\"\nint u = t<n::B>();\n"),
        ("pattern.cpp", b"#include \"t.h\"\n"),
    ];
    let mt: [(&str, &[u8]); 3] = [
        ("t.h", b"namespace n { struct B { virtual void f(); }; }\ntemplate <class T> struct S { int t() { struct L : T { void f() override {} }; L l; l.f(); return 0; } };\n"),
        ("use.cpp", b"#include \"t.h\"\nint u = S<n::B>().t();\n"),
        ("pattern.cpp", b"#include \"t.h\"\nS<n::B> s;\n"),
    ];
    for (name, files) in [("wp120-f4-ft", &ft), ("wp120-f4-mt", &mt)] {
        let r = end_to_end(name, files, &["use.cpp", "pattern.cpp"], &["n", "B", "f"], "g", &right);
        assert_eq!(causes(&r), ["Contested"], "{name}: {r:?}");
        let one = end_to_end(
            &format!("{name}-one"),
            files,
            &["pattern.cpp"],
            &["n", "B", "f"],
            "g",
            &right,
        );
        assert!(one.refusals.is_empty() && one.differences.is_empty(), "{name}: {one:?}");
    }
}

/// Item 3, end to end: the unhide idiom renamed from the base verifies,
/// and the overrider left behind is a difference; renamed from the derived
/// class it verifies too since `docs/wp/WP-119.md` item 6 (the hidden
/// shadow follows `B::f()` and its hider, both renamed; before, the kept
/// using-declaration made it `mixed_follower`), and, with the override
/// declared before the using-declaration, it verifies.
#[test]
fn wp120_unhide_idiom_end_to_end() {
    let idiom: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n {\nstruct B { virtual void f(); void f(int); };\nstruct D : B { using B::f; void f() override; };\n}\nvoid h(n::D& d) { d.f(); d.f(1); }\n",
    )];
    let base = end_to_end("wp120-u-base", &idiom, &["main.cpp"], &["n", "B", "f"], "g", &right);
    assert!(base.refusals.is_empty() && base.differences.is_empty(), "{base:?}");
    let wrong =
        end_to_end("wp120-u-wrong", &idiom, &["main.cpp"], &["n", "B", "f"], "g", &|post| {
            edit_back(post, "main.cpp", "void g() override;", "void f();");
        });
    assert!(!wrong.differences.is_empty(), "{wrong:?}");
    let derived =
        end_to_end("wp120-u-derived", &idiom, &["main.cpp"], &["n", "D", "f"], "g", &right);
    // The hidden shadow follows `B::f()` and its hider `D::f()`, both
    // renamed (`docs/wp/WP-119.md` item 6; it was `mixed_follower` while
    // the kept using-declaration was a party).
    assert!(derived.refusals.is_empty() && derived.differences.is_empty(), "{derived:?}");
    let before: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n {\nstruct B { virtual void f(); void f(int); };\nstruct D : B { void f() override; using B::f; };\n}\nvoid h(n::D& d) { d.f(); d.f(1); }\n",
    )];
    let b = end_to_end("wp120-u-before", &before, &["main.cpp"], &["n", "D", "f"], "g", &right);
    assert!(b.refusals.is_empty() && b.differences.is_empty(), "{b:?}");
    // A second derived class in which B::f() is not hidden: refused.
    let second: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n {\nstruct B { virtual void f(); void f(int); };\nstruct D : B { void f() override; using B::f; };\nstruct E : B { using B::f; };\n}\nvoid h(n::E& e) { e.f(); e.f(1); }\n",
    )];
    let s = end_to_end("wp120-u-second", &second, &["main.cpp"], &["n", "D", "f"], "g", &right);
    assert!(s.refusals.len() == 1 && s.refusals[0].starts_with("MixedFollower "), "{s:?}");
}

/// Item 4, the pair under the digest: a local class of a variable
/// template's initialiser, one of a function template and one of a
/// member function of a class template, each instantiated twice, are renamed with the pattern's candidate alone and
/// verify (the instantiated local classes' members follow the pattern
/// member, `spec/digest.md` §3.4); leaving the local class's name behind is
/// a difference.
#[test]
fn wp120_local_classes_of_templates_end_to_end() {
    let vt: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n { struct B { virtual void f(); }; }\ntemplate <class T> int v = [] { struct L : n::B { void f() override {} }; L l; l.f(); return 0; }();\nint x = v<int> + v<long>;\n",
    )];
    let ft: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n { struct B { virtual void f(); }; }\ntemplate <class T> int t() { struct L : n::B { void f() override {} }; L l; l.f(); return 0; }\nint u = t<int>() + t<long>();\n",
    )];
    let mt: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n { struct B { virtual void f(); }; }\ntemplate <class T> struct S { int t() { struct L : n::B { void f() override {} }; L l; l.f(); return 0; } };\nint u = S<int>().t() + S<long>().t();\n",
    )];
    for (name, files) in [("wp120-vt", &vt), ("wp120-ft", &ft), ("wp120-mt", &mt)] {
        let r = end_to_end(name, files, &["main.cpp"], &["n", "B", "f"], "g", &right);
        assert!(r.refusals.is_empty() && r.differences.is_empty(), "{name}: {r:?}");
        let w = end_to_end(
            &format!("{name}-wrong"),
            files,
            &["main.cpp"],
            &["n", "B", "f"],
            "g",
            &|post| {
                edit_back(post, "main.cpp", "void g() override {}", "void f() {}");
                edit_back(post, "main.cpp", "l.g()", "l.f()");
            },
        );
        assert!(!w.differences.is_empty(), "{name}: {w:?}");
    }
}

/// The differences of a run without the unit of the friend an instantiation
/// defines, which is one in every image, right or wrong (WP-631).
fn besides_friends(r: &EndToEnd) -> Vec<&str> {
    let of_friend = |d: &str| d.ends_with("::<injected_friend>");
    r.differences.iter().map(String::as_str).filter(|d| !of_friend(d)).collect()
}

/// `docs/wp/WP-119.md` item 4 (b): a namespace-scope redeclaration of a
/// friend the class template defines, before or after the instantiation
/// (WP-073 fix round F4). Both orders rename with every rule kept, and both
/// images are right. WP-631 refuses them all the same, a known loss with the
/// cause `effects/injected-friend`: where the class defines the friend is not
/// known (`spec/verify.md` §4 step 1b). `slip_cli`'s `rename/wp631.rs` has
/// their values.
/// That is their only difference; the redeclaration left behind is another
/// one in both.
#[test]
fn wp119_friend_redeclared_both_orders_end_to_end() {
    let after: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n { template <class T> struct S { friend void f(S) {} };\nS<int> s; void f(S<int>); void u() { f(s); } }\n",
    )];
    let before: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n { template <class T> struct S { friend void f(S) {} };\nvoid f(S<int>); S<int> s; void u() { f(s); } }\n",
    )];
    for (name, files) in [("wp119-f4-after", &after), ("wp119-f4-before", &before)] {
        let r = end_to_end(name, files, &["main.cpp"], &["n", "f"], "g", &right);
        assert!(r.refusals.is_empty(), "{name}: {r:?}");
        assert_eq!(r.differences, ["main.cpp: changed n::f(n::S<int>)::<injected_friend>"]);
        let w =
            end_to_end(&format!("{name}-wrong"), files, &["main.cpp"], &["n", "f"], "g", &|post| {
                edit_back(post, "main.cpp", "void g(S<int>);", "void f(S<int>);");
            });
        assert!(!besides_friends(&w).is_empty(), "{name}: {w:?}");
    }
}

/// `docs/wp/WP-119.md` item 5, end to end: a friend the class template
/// defines, redeclared at namespace scope, seen by an observer that does
/// not instantiate the class (A) and one that does and calls it (B, where
/// a global template `f` would take the call if it were left behind).
/// Renamed, both images are right, and A verifies. B is a known loss: it
/// instantiates the class, and WP-631 refuses it for that cause alone, as in
/// the test above. Each wrong edit is another difference.
#[test]
fn wp119_friend_over_two_observers_end_to_end() {
    const LOST: [&str; 1] = ["b.cpp: changed n::f(n::S<int>)::<injected_friend>"];
    let files: [(&str, &[u8]); 3] = [
        (
            "s.h",
            b"namespace n { template <class T> struct S { friend int f(S) { return 0; } };\nint f(S<int>); }\n",
        ),
        ("a.cpp", b"#include \"s.h\"\n"),
        (
            "b.cpp",
            b"#include \"s.h\"\ntemplate <class T> int f(T) { return 1; }\nint u() { n::S<int> s; return f(s); }\n",
        ),
    ];
    let mains = ["a.cpp", "b.cpp"];
    let r = end_to_end("wp119-i5", &files, &mains, &["n", "f"], "g", &right);
    assert!(r.refusals.is_empty(), "{r:?}");
    assert_eq!(r.differences, LOST);
    let wrongs: [(&str, &str, &str, &str); 3] = [
        ("wp119-i5-namespace-kept", "s.h", "int g(S<int>);", "int f(S<int>);"),
        ("wp119-i5-friend-kept", "s.h", "friend int g(S)", "friend int f(S)"),
        ("wp119-i5-call-kept", "b.cpp", "return g(s);", "return f(s);"),
    ];
    for (name, path, from, to) in wrongs {
        let w = end_to_end(name, &files, &mains, &["n", "f"], "g", &|post| {
            edit_back(post, path, from, to);
        });
        let others = besides_friends(&w);
        let stale_a = others.iter().any(|d| d.starts_with("a.cpp: stale"));
        let b_differs = others.iter().any(|d| d.starts_with("b.cpp: ") && !d.contains("stale"));
        match name {
            // A keeps `f(S<int>)` (or the friend pattern) under the name the
            // rule says was renamed: stale; B shows the function changed.
            "wp119-i5-namespace-kept" | "wp119-i5-friend-kept" => {
                assert!(stale_a && b_differs, "{name}: {w:?}");
            }
            // The call finds the global template: `u()` changed in B.
            _ => assert!(w.differences.iter().any(|d| d == "b.cpp: changed u()"), "{name}: {w:?}"),
        }
    }
    // The call left as `f` where no other `f` is found (ADL finds the
    // renamed `g` only): the post-image does not compile, which
    // verification refuses (the parse's errors; here the helper's assert).
    let alone: [(&str, &[u8]); 3] = [
        files[0],
        files[1],
        ("b.cpp", b"#include \"s.h\"\nint u() { n::S<int> s; return f(s); }\n"),
    ];
    let r = end_to_end("wp119-i5-alone", &alone, &mains, &["n", "f"], "g", &right);
    assert!(r.refusals.is_empty(), "{r:?}");
    assert_eq!(r.differences, LOST);
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        end_to_end("wp119-i5-alone-call-kept", &alone, &mains, &["n", "f"], "g", &|post| {
            edit_back(post, "b.cpp", "return g(s);", "return f(s);");
        })
    }));
    let Err(e) = failed else {
        panic!("the post-image with the call left as `f` compiles: {:?}", failed.unwrap());
    };
    let m = e.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(m.contains("b.cpp has errors"), "{m}");
}

/// `docs/wp/WP-119.md` item 6 under WP-120's N4: an instantiated
/// dependent using-declaration is looked at when a subject hides what it
/// names. `D<int>::f()` (a follower of the seed `n::D::f`) hides the
/// shadow of `Base<int>::f()`; renaming the hider and not the target would
/// make `Base<int>::f()` visible in `D<int>`: refused (`mixed_follower`).
#[test]
fn wp119_instantiated_using_hidden_by_a_subject_end_to_end() {
    let files: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n {\ntemplate <class T> struct Base { void f(); void f(int); };\ntemplate <class T> struct D : Base<T> { using Base<T>::f; void f(); };\n}\nvoid h(n::D<int>& d) { d.f(); d.f(1); }\n",
    )];
    let r = end_to_end("wp119-n4-inst", &files, &["main.cpp"], &["n", "D", "f"], "g", &right);
    assert!(causes(&r).contains(&"MixedFollower"), "{r:?}");
}

// `docs/wp/WP-139.md`: dependent names decided from Kiln's
// per-specialisation table (§9.4 row 2), end to end.

/// The classes the WP-139 cases instantiate with: `n::S<int>`, whose `f`
/// is the renamed `n::S::f`, and `n::R`, whose `f` is no subject. `Base`
/// has an `f` that `S::f` hides, so that a rename that edited the
/// pattern's name in the wrong instantiation would still compile.
const WP139_CLASSES: &str = "namespace n {\nstruct Base { int f() { return 2; } static int s() { return 0; } };\ntemplate <class T> struct S : Base { int f() { return 1; } static int s() { return 1; } template <class U> int t() { return 0; } };\nstruct R { int f() { return 3; } static int s() { return 3; } template <class U> int t() { return 3; } };\n}\n";

/// One pattern with its uses: the case's name, the target's last
/// component, the pattern, the use with `n::S<int>`. The use with `n::R`
/// is the same text with `n::R`.
type Form = (&'static str, &'static str, &'static str, &'static str);

/// Item 1 over the forms of `docs/wp/WP-139.md` "Tests": `t.f()`,
/// `T::f()`, `&T::f`, `t->f()`, `this->f()` with a dependent base, a
/// pattern that is a member of a class template. (A template name is
/// item 6's: a member template is no target, §9.1.)
const WP139_FORMS: [Form; 6] = [
    ("call", "f", "template <class T> int call(T t) { return t.f(); }\n", "call(n::S<int>())"),
    ("static", "s", "template <class T> int call() { return T::s(); }\n", "call<n::S<int>>()"),
    (
        "address",
        "f",
        "template <class T> int call(T t) { int (T::*p)() = &T::f; return (t.*p)(); }\n",
        "call(n::S<int>())",
    ),
    ("arrow", "f", "template <class T> int call(T t) { return (&t)->f(); }\n", "call(n::S<int>())"),
    (
        "this-dependent-base",
        "f",
        "template <class T> struct D : T { int g() { return this->f(); } };\n",
        "D<n::S<int>>().g()",
    ),
    (
        "member-of-class-template",
        "f",
        "template <class T> struct W { T t; int g() { return t.f(); } };\n",
        "W<n::S<int>>().g()",
    ),
];

/// Accepted and verified: no refusal, no unit exempt, no difference. A
/// dependent name edited (`dependent: offer`) is a declared token, and its
/// holder is compared with the name mapped (`spec/digest.md` §8.2, WP-294).
fn verified(r: &EndToEnd) -> bool {
    r.refusals.is_empty()
        && r.exempt == 0
        && r.differences.is_empty()
        && r.not_instantiated.is_empty()
}

/// Accepted, no difference, and a declared token no observer instantiates
/// (WP-294): the edit is written, the run is `verified_with_residue`,
/// residue `not_instantiated` (`spec/edits.md` §8.4).
fn not_instantiated(r: &EndToEnd) -> bool {
    r.refusals.is_empty()
        && r.exempt == 0
        && r.differences.is_empty()
        && !r.not_instantiated.is_empty()
}

/// Accepted and not verified, loudly: no refusal, no unit exempt, and
/// every difference a `changed` unit. WP-139's second review: no unit is
/// withdrawn from the comparison for a token, so a holder whose other
/// names change, or whose edited name is not compared mapped (a row binds
/// something no rule renames, the name is inside a type or a key), differs.
fn holder_differs(r: &EndToEnd) -> bool {
    r.refusals.is_empty()
        && r.exempt == 0
        && !r.differences.is_empty()
        && r.differences.iter().all(|d| d.contains(": changed "))
}

/// Item 1, row by row, for every form, under `dependent: offer`: every
/// instantiation binds a subject, `replace` (accepted, the pattern's name
/// edited, and verified: its holder compared mapped, WP-294); none does and
/// one binds `n::R`'s, `keep` (accepted, nothing edited there, and it
/// verifies); both, `refuse(mixed_instances)`.
#[test]
fn wp139_dependent_name_per_form_and_row() {
    for (name, member, pattern, use_s) in WP139_FORMS {
        let use_r = use_s.replace("n::S<int>", "n::R");
        let target = ["n", "S", member];
        // Not `g`: `D::g` and `W::g` would capture `this->g()` and
        // `t.g()` (`wp139_new_name_captured_in_an_instantiation_is_not_verified`).
        let new = "h";
        let run = |tag: &str, uses: &str| {
            let text = format!("{WP139_CLASSES}{pattern}int u() {{ return {uses}; }}\n");
            let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
            let n = format!("wp139-{name}-{tag}");
            let r = end_to_end(&n, &files, &["main.cpp"], &target, new, &right);
            (n, r)
        };
        let (n, r) = run("subjects", use_s);
        let kept = r.kept;
        // The holder compared with the name mapped (WP-294).
        assert!(verified(&r), "{n}: {r:?}");
        // The declaration of the member and the pattern's name.
        assert_eq!(r.edits.len(), 2, "{n}: {r:?}");
        assert!(
            !r.instances.is_empty() && r.instances.iter().all(|i| i.starts_with("edited ")),
            "{n}: {r:?}"
        );
        let (n, r) = run("elsewhere", &use_r);
        assert!(r.refusals.is_empty() && r.differences.is_empty(), "{n}: {r:?}");
        // The pattern's name kept, beside what `subjects` keeps (the
        // declarations of `Base` and `R`).
        assert_eq!((r.edits.len(), r.kept, r.exempt), (1, kept + 1, 0), "{n}: {r:?}");
        let (n, r) = run("mixed", &format!("{use_s} + {use_r}"));
        assert_eq!(causes(&r), ["SiteRefused"], "{n}: {r:?}");
        assert!(r.refusals[0].starts_with("SiteRefused mixed_instances"), "{n}: {r:?}");
        // The refusal names both specialisations (item 5).
        assert_eq!(r.instances.len(), 2, "{n}: {r:?}");
        assert!(r.instances.iter().all(|i| i.starts_with("refused ")), "{n}: {r:?}");
    }
}

/// An unqualified dependent call found by argument-dependent lookup at
/// instantiation (`h(t)`, no `h` visible at the definition): row 2 reads
/// the table's row (`how` is `adl`), the call is edited, and the holder
/// `call` is compared mapped: verified (WP-294).
#[test]
fn wp139_dependent_call_found_by_adl() {
    let text = "namespace m { struct A {}; int h(A) { return 1; } }\ntemplate <class T> int call(T t) { return h(t); }\nint u() { return call(m::A()); }\n";
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r = end_to_end("wp139-adl", &files, &["main.cpp"], &["m", "h"], "k", &right);
    assert!(verified(&r), "{r:?}");
    assert_eq!(r.edits.len(), 2, "{r:?}");
    assert!(r.differences.iter().all(|d| d.contains("call")), "{r:?}");
}

/// The files of the two-observer cases: the pattern in a header, one
/// observer per instantiation, and one that does not instantiate.
fn wp139_observers() -> [(&'static str, Vec<u8>); 4] {
    let header = format!("{WP139_CLASSES}template <class T> int call(T t) {{ return t.f(); }}\n");
    [
        ("t.h", header.into_bytes()),
        ("s.cpp", b"#include \"t.h\"\nint us() { return call(n::S<int>()); }\n".to_vec()),
        ("r.cpp", b"#include \"t.h\"\nint ur() { return call(n::R()); }\n".to_vec()),
        ("none.cpp", b"#include \"t.h\"\nint un() { return n::S<int>().f(); }\n".to_vec()),
    ]
}

/// Item 1: two observers that instantiate differently (`replace` in one,
/// `keep` in the other) disagree at reduce, in both orders: `contested`.
/// Three observers of which one does not instantiate: the same. The
/// mutation "`keep` not claimed when no instantiation binds a subject"
/// makes the second observer `unresolved`, the edit accepted, and its
/// instantiation `call<n::R>` fail to compile (`R` has no `g`).
#[test]
fn wp139_two_observers_that_instantiate_differently_are_contested() {
    let files = wp139_observers();
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    for mains in [
        vec!["s.cpp", "r.cpp"],
        vec!["r.cpp", "s.cpp"],
        vec!["s.cpp", "none.cpp", "r.cpp"],
        vec!["none.cpp", "r.cpp", "s.cpp"],
    ] {
        let n = format!("wp139-two-{}", mains.join("-").replace(".cpp", ""));
        let r = end_to_end(&n, &files, &mains, &["n", "S", "f"], "g", &right);
        assert_eq!(causes(&r), ["Contested"], "{n}: {r:?}");
        // The refusal names the specialisation that bound the name to the
        // subject, and the observer that made it (item 5).
        assert!(
            r.instances.iter().any(|i| i.starts_with("refused t.h:") && i.ends_with("x1")),
            "{n}: {r:?}"
        );
    }
    // The observer that instantiates with a subject and the one that does
    // not instantiate: `replace` and `unresolved`, accepted, and not
    // verified: the holder is compared mapped in both observers (WP-294).
    for mains in [["s.cpp", "none.cpp"], ["none.cpp", "s.cpp"]] {
        let n = format!("wp139-live-{}", mains[0].trim_end_matches(".cpp"));
        let r = end_to_end(&n, &files, &mains, &["n", "S", "f"], "g", &right);
        assert!(verified(&r), "{n}: {r:?}");
        assert_eq!(r.instances.len(), 1, "{n}: {r:?}");
        assert!(r.instances[0].ends_with(" x1"), "{n}: {r:?}");
    }
}

/// Items 3 and 5 over observers: the specialisation each observer made,
/// with the number of observers that made it, joined at reduce. Two
/// observers that both instantiate `call<n::S<int>>` give one instance of
/// two observers; the mutation "the specialisations of the first observer
/// only" gives one.
#[test]
fn wp139_instances_are_counted_over_observers() {
    let mut files = wp139_observers().to_vec();
    files.push(("s2.cpp", b"#include \"t.h\"\nint us2() { return call(n::S<int>()); }\n".to_vec()));
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    for mains in [["s.cpp", "s2.cpp"], ["s2.cpp", "s.cpp"]] {
        let n = format!("wp139-count-{}", mains[0].trim_end_matches(".cpp"));
        let r = end_to_end(&n, &files, &mains, &["n", "S", "f"], "g", &right);
        // The holder compared with the name mapped (WP-294).
        assert!(verified(&r), "{n}: {r:?}");
        assert_eq!(r.instances.len(), 1, "{n}: {r:?}");
        assert!(r.instances[0].starts_with("edited t.h:"), "{n}: {r:?}");
        assert!(r.instances[0].ends_with(" [n::S::f()] x2"), "{n}: {r:?}");
    }
}

/// Item 4: under `dependent: refuse` the name every instantiation binds
/// to a subject is refused, `refuse(instantiated)` (item 8: not
/// `mixed_instances`), the refusing form of WP-127; a name no
/// instantiation binds to a subject is claimed as under `offer`. The
/// mutation "the flag ignored" accepts the first.
#[test]
fn wp139_dependent_refuse_is_the_refusing_form() {
    let text = format!(
        "{WP139_CLASSES}template <class T> int call(T t) {{ return t.f(); }}\nint u() {{ return call(n::S<int>()); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r = end_to_end_with(
        "wp139-refuse",
        &files,
        &["main.cpp"],
        &["n", "S", "f"],
        "g",
        Dependent::Refuse,
        "c++20",
        &right,
    );
    assert_eq!(r.refusals, ["SiteRefused instantiated n::S::f()"], "{r:?}");
    assert!(r.instances.iter().all(|i| i.starts_with("refused main.cpp:")), "{r:?}");
    assert_eq!(r.instances.len(), 1, "{r:?}");
    let kept = r.kept;
    let text = text.replace("call(n::S<int>())", "call(n::R())");
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r = end_to_end_with(
        "wp139-refuse-elsewhere",
        &files,
        &["main.cpp"],
        &["n", "S", "f"],
        "g",
        Dependent::Refuse,
        "c++20",
        &right,
    );
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    // The pattern's name kept, beside the declarations of `Base` and `R`.
    assert_eq!(r.kept, kept + 1, "{r:?}");
}

/// The wrong edit beside the right one: the pattern's name edited, the
/// instantiation's member left as it was (`n::S::f` declared under its
/// old name in the post-image) does not compile, so the run is not
/// verified: the instantiation is compared as every unit is
/// (`spec/edits.md` §9.4).
#[test]
fn wp139_an_instantiation_left_behind_is_not_verified() {
    let text = format!(
        "{WP139_CLASSES}template <class T> int call(T t) {{ return t.f(); }}\nint u() {{ return call(n::S<int>()); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        end_to_end("wp139-left-behind", &files, &["main.cpp"], &["n", "S", "f"], "g", &|post| {
            edit_back(post, "main.cpp", "int g() { return 1; }", "int f() { return 1; }");
        })
    }));
    let Err(e) = failed else {
        panic!("the post-image with `S::f` left compiles: {:?}", failed.unwrap());
    };
    let m = e.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(m.contains("main.cpp has errors"), "{m}");
}

/// `docs/wp/WP-127.md` item 1 (was WP-119's known mismatch F2): the
/// using-declaration is read by what its declarator names, not by its
/// shadows, so the order of the members does not matter. Every named
/// declaration renamed (`B::f()`, with its overrider `D::f()`): rewritten
/// to `using B::g;` and verifies, the overrider before the
/// using-declaration or after it.
#[test]
fn wp127_using_named_set_all_renamed_both_orders() {
    let member_first: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n {\nstruct A { void f(int); };\nstruct B : A { virtual void f(); };\nstruct D : B { void f() override; using B::f; };\n}\nvoid h(n::D& d) { d.f(); }\n",
    )];
    let using_first: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n {\nstruct A { void f(int); };\nstruct B : A { virtual void f(); };\nstruct D : B { using B::f; void f() override; };\n}\nvoid h(n::D& d) { d.f(); }\n",
    )];
    for seed in ["B", "D"] {
        for (order, files) in [("mf", &member_first), ("uf", &using_first)] {
            let n = format!("wp127-f2-{order}-{seed}");
            let r = end_to_end(&n, files, &["main.cpp"], &["n", seed, "f"], "g", &right);
            assert!(r.refusals.is_empty() && r.differences.is_empty(), "{n}: {r:?}");
        }
    }
}

/// Item 1, some named declarations renamed and some not: the name would
/// mean two things. Refused as `mixed_follower`, in both member orders:
/// (a) `B::f()` renamed through its family and `B::f(int)` not, both
/// introduced (the using-declaration's `of` holds both); (b) a
/// non-virtual `B::f()` hidden by `D::f()`: renaming one of them unhides
/// it (`D::f` or `B::f` the seed).
#[test]
fn wp127_using_named_set_mixed_both_orders() {
    let family = |d: &str| {
        format!(
            "namespace n {{\nstruct A {{ virtual void f(); }};\nstruct B : A {{ void f() override; void f(int); }};\nstruct D : B {{ {d} }};\n}}\nvoid h(n::D& d) {{ d.f(); d.f(1); }}\n"
        )
    };
    let hidden = |d: &str| {
        format!(
            "namespace n {{\nstruct B {{ void f(); void f(int); }};\nstruct D : B {{ {d} }};\n}}\nvoid h(n::D& d) {{ d.f(); d.f(1); }}\n"
        )
    };
    let cases = [
        ("a-mf", family("void f(long); using B::f;"), ["n", "A", "f"]),
        ("a-uf", family("using B::f; void f(long);"), ["n", "A", "f"]),
        ("b-mf-d", hidden("void f(); using B::f;"), ["n", "D", "f"]),
        ("b-uf-d", hidden("using B::f; void f();"), ["n", "D", "f"]),
        ("b-mf-b", hidden("void f(); using B::f;"), ["n", "B", "f"]),
        ("b-uf-b", hidden("using B::f; void f();"), ["n", "B", "f"]),
    ];
    for (tag, text, target) in &cases {
        let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
        let n = format!("wp127-mixed-{tag}");
        let r = end_to_end(&n, &files, &["main.cpp"], target, "g", &right);
        assert_eq!(causes(&r), ["MixedFollower"], "{n}: {r:?}");
    }
}

/// Item 1 in a class template whose using-declaration names a dependent
/// base (`docs/wp/WP-120.md`'s rule: the pattern's name is `unresolved`,
/// the instantiated using-declaration follows the pattern's): the hider
/// `D<int>::f()` renamed, both member orders, refused (`mixed_follower`).
#[test]
fn wp127_using_named_set_dependent_base_both_orders() {
    for (tag, d) in [("mf", "void f(); using Base<T>::f;"), ("uf", "using Base<T>::f; void f();")] {
        let text = format!(
            "namespace n {{\ntemplate <class T> struct Base {{ void f(); void f(int); }};\ntemplate <class T> struct D : Base<T> {{ {d} }};\n}}\nvoid h(n::D<int>& d) {{ d.f(); d.f(1); }}\n"
        );
        let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
        let n = format!("wp127-dep-base-{tag}");
        let r = end_to_end(&n, &files, &["main.cpp"], &["n", "D", "f"], "g", &right);
        assert!(causes(&r).contains(&"MixedFollower"), "{n}: {r:?}");
    }
}

/// The classes of the review's F1 and F3 (`spec/landed/edits/WP-127.md`):
/// `C`'s lookup of `f` is decided by dominance through the virtual base
/// `A` ([class.member.lookup]/6), which `member_lookup` does not
/// implement, so what `using C::f;` names cannot be told. `b1` is `B1`'s
/// members, `d` `D`'s.
fn dominance(b1: &str, d: &str, calls: &str) -> String {
    format!(
        "namespace n {{\nstruct A {{ void f(); }};\nstruct B1 : virtual A {{ {b1} }};\nstruct B2 : virtual A {{}};\nstruct C : B1, B2 {{}};\nstruct D : C {{ {d} }};\n}}\nvoid h(n::D& d) {{ {calls} }}\n"
    )
}

/// A chain `C0 <- C1 <- ... <- C65` deeper than `member_lookup`'s cap
/// (64), `C0` with `f()` and `f(int)`, `D : C65` with `d`.
fn deep_chain(d: &str) -> String {
    use std::fmt::Write as _;
    let mut s = String::from("namespace n {\nstruct C0 { void f(); void f(int); };\n");
    for i in 1..=65 {
        writeln!(s, "struct C{i} : C{} {{}};", i - 1).unwrap();
    }
    writeln!(s, "struct D : C65 {{ {d} }};\n}}\nvoid h(n::D& d) {{ d.f(); d.f(1); }}").unwrap();
    s
}

/// The review's F1: a using-declaration whose named set cannot be told
/// (bases give different sets; the depth cap) and a member of its class
/// named like it a subject is refused in both member orders. Member first
/// it was accepted and did not verify (`added n::D::<shadow n::B1::f()>`):
/// the follower was flagged `unsupported` but its `of` held the shadows
/// only, so it was never selected. Now the class's members named like it
/// are in `of` too.
#[test]
fn wp127_unknown_named_set_refused_both_orders() {
    let both = "void f(); void f(int);";
    let longs = "void f(long); void f(int);";
    let cases: [(&str, String, [&str; 3]); 8] = [
        (
            "dominance-mf",
            dominance(both, "void f(); using C::f;", "d.f(); d.f(1);"),
            ["n", "D", "f"],
        ),
        (
            "dominance-uf",
            dominance(both, "using C::f; void f();", "d.f(); d.f(1);"),
            ["n", "D", "f"],
        ),
        (
            "dominance-mf-b1",
            dominance(both, "void f(); using C::f;", "d.f(); d.f(1);"),
            ["n", "B1", "f"],
        ),
        (
            "dominance-uf-b1",
            dominance(both, "using C::f; void f();", "d.f(); d.f(1);"),
            ["n", "B1", "f"],
        ),
        (
            "long-mf",
            dominance(longs, "void f(long); using C::f;", "d.f(1L); d.f(1);"),
            ["n", "D", "f"],
        ),
        (
            "long-uf",
            dominance(longs, "using C::f; void f(long);", "d.f(1L); d.f(1);"),
            ["n", "D", "f"],
        ),
        ("deep-mf", deep_chain("void f(); using C65::f;"), ["n", "D", "f"]),
        ("deep-uf", deep_chain("using C65::f; void f();"), ["n", "D", "f"]),
    ];
    for (tag, text, target) in &cases {
        let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
        let n = format!("wp127-unknown-{tag}");
        let r = end_to_end(&n, &files, &["main.cpp"], target, "g", &right);
        assert_eq!(causes(&r), ["MixedFollower"], "{n}: {r:?}");
    }
}

/// F1's shape in an instantiated class whose dependent base is the
/// dominance hierarchy (`instantiated_unfollowed_using` with a set that
/// cannot be told): refused in both member orders.
#[test]
fn wp127_unknown_named_set_instantiated_refused_both_orders() {
    for (tag, e) in [("mf", "void f(); using T::f;"), ("uf", "using T::f; void f();")] {
        let text = format!(
            "namespace n {{\nstruct A {{ void f(); }};\nstruct B1 : virtual A {{ void f(); void f(int); }};\nstruct B2 : virtual A {{}};\nstruct C : B1, B2 {{}};\ntemplate <class T> struct E : T {{ {e} }};\n}}\nvoid h(n::E<n::C>& e) {{ e.f(); e.f(1); }}\n"
        );
        let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
        let n = format!("wp127-unknown-inst-{tag}");
        let r = end_to_end(&n, &files, &["main.cpp"], &["n", "E", "f"], "g", &right);
        assert_eq!(causes(&r), ["MixedFollower"], "{n}: {r:?}");
    }
}

/// The review's F2: a member hides a declaration the using-declarator
/// names only if it corresponds to it ([namespace.udecl]/14); where both
/// are non-template non-static member functions with non-dependent types
/// that is told exactly. `D::f(int)` (renamed with `A::f(int)`) does not
/// correspond to `B::f()` and is no hider of it, so the answer is one in
/// both orders: accepted, and it verifies (member first it was
/// `MixedFollower`).
#[test]
fn wp127_hider_corresponds_both_orders() {
    for (tag, d) in [
        ("mf", "void f(int) override; void f(); using B::f;"),
        ("uf", "using B::f; void f(int) override; void f();"),
    ] {
        let text = format!(
            "namespace n {{\nstruct A {{ virtual void f(int); }};\nstruct B {{ void f(); }};\nstruct D : A, B {{ {d} }};\n}}\nvoid h(n::D& d) {{ d.f(); d.f(1); }}\n"
        );
        let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
        let n = format!("wp127-corresponds-{tag}");
        let r = end_to_end(&n, &files, &["main.cpp"], &["n", "A", "f"], "g", &right);
        assert!(r.refusals.is_empty() && r.differences.is_empty(), "{n}: {r:?}");
    }
}

/// The review's F3, a limit: lookup in `C` finds `B1::f()` by dominance,
/// which `member_lookup` does not implement, so renaming `n::B1::f` is
/// refused (the right edit is `using C::g;`). Recorded so that the day it
/// is built this test changes.
#[test]
fn wp127_dominance_limit_refused() {
    for (tag, d) in [("uf", "using C::f; void f(int);"), ("mf", "void f(int); using C::f;")] {
        let text = dominance("void f();", d, "d.f(); d.f(1);");
        let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
        let n = format!("wp127-dominance-limit-{tag}");
        let r = end_to_end(&n, &files, &["main.cpp"], &["n", "B1", "f"], "g", &right);
        assert_eq!(causes(&r), ["MixedFollower"], "{n}: {r:?}");
    }
}

/// Item 1 over two observers in both orders, one of which includes the
/// using-declaration's class and uses it, the other the header only; and
/// a class template instantiated in one observer only. A class's members
/// and bases are in its definition, which is one in every observer that
/// sees it (ODR), so a non-template class's named set is one; what can
/// differ is whether an observer instantiates a template, and the
/// refusal of the one that does holds.
#[test]
fn wp127_named_set_two_observers() {
    let header = "namespace n {\nstruct A { void f(); };\nstruct B1 : virtual A { void f(); void f(int); };\nstruct B2 : virtual A {};\nstruct C : B1, B2 {};\nstruct D : C { void f(); using C::f; };\ntemplate <class T> struct E : T { void f(); using T::f; };\n}\n";
    for (tag, use_) in [
        ("class", "#include \"t.h\"\nvoid h(n::D& d) { d.f(); d.f(1); }\n"),
        ("template", "#include \"t.h\"\nvoid h(n::E<n::C>& e) { e.f(); e.f(1); }\n"),
    ] {
        let target: [&str; 3] = if tag == "class" { ["n", "D", "f"] } else { ["n", "E", "f"] };
        let files: [(&str, &[u8]); 3] = [
            ("t.h", header.as_bytes()),
            ("use.cpp", use_.as_bytes()),
            ("other.cpp", b"#include \"t.h\"\nint k() { return 0; }\n"),
        ];
        for mains in [["use.cpp", "other.cpp"], ["other.cpp", "use.cpp"]] {
            let n = format!("wp127-named-two-{tag}-{}", mains[0].trim_end_matches(".cpp"));
            let r = end_to_end(&n, &files, &mains, &target, "g", &right);
            assert_eq!(causes(&r), ["MixedFollower"], "{n}: {r:?}");
        }
    }
}

/// F1's family with `C : B2, B1` (the first base gives `A::f()`, the
/// second `B1::f()`) and `B1` declaring `f()` only, hidden by `D::f()`:
/// what `using C::f;` names is unknown (the bases give different sets).
/// From `n::D::f` it is refused in both orders, `mixed_follower`: the
/// follower's `of` is its shadows' targets and `D::f()` (`spec/edits.md`
/// "What a using-declaration names"), and the hidden shadow of the kept
/// `B1::f()` is in it. (Until WP-163 member first was `unsupported`:
/// Kiln made no shadow at all there, so the `of` was `D::f()` alone,
/// renamed; since Kiln WP-3145 (`690711450`) it makes the hidden shadow in
/// either order, and the spec's rule gives `mixed_follower`.) From
/// `n::A::f` nothing of the rename is near it: it is kept, and the rename
/// verifies in both orders.
#[test]
fn wp127_unknown_named_set_nothing_shadowed() {
    let text = |d: &str| {
        format!(
            "namespace n {{\nstruct A {{ void f(); }};\nstruct B1 : virtual A {{ void f(); }};\nstruct B2 : virtual A {{}};\nstruct C : B2, B1 {{}};\nstruct D : C {{ {d} }};\n}}\nvoid h(n::D& d) {{ d.f(); }}\n"
        )
    };
    let mf = text("void f(); using C::f;");
    let uf = text("using C::f; void f();");
    for (tag, src, want) in [("mf", &mf, "MixedFollower"), ("uf", &uf, "MixedFollower")] {
        let files: [(&str, &[u8]); 1] = [("main.cpp", src.as_bytes())];
        let n = format!("wp127-unknown-empty-{tag}");
        let r = end_to_end(&n, &files, &["main.cpp"], &["n", "D", "f"], "g", &right);
        assert_eq!(causes(&r), [want], "{n}: {r:?}");
        let n = format!("wp127-unknown-empty-{tag}-a");
        let r = end_to_end(&n, &files, &["main.cpp"], &["n", "A", "f"], "g", &right);
        assert!(r.refusals.is_empty() && r.differences.is_empty(), "{n}: {r:?}");
    }
}

/// A declaration without a shadow that no member of the class could hide
/// (`named_set`'s "introduced" arm): `using B2::f;` names `A::f()`, which
/// `using B1::f;` introduced before it, and `B2::f(int)`. It is in the
/// using-declaration's `of`, so renaming `B2::f(int)` and not `A::f()` is
/// `mixed_follower` (conservative: `A::f()` stays introduced by `using
/// B1::f;`, so `using B2::g;` would also be right).
#[test]
fn wp127_second_using_declarator_introduced_arm() {
    let text = "namespace n {\nstruct A { void f(); };\nstruct B1 : virtual A {};\nstruct B2 : virtual A { void f(int); using A::f; };\nstruct D : B1, B2 { using B1::f; using B2::f; };\n}\nvoid h(n::D& d) { d.f(); d.f(1); }\n";
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r = end_to_end("wp127-second-using", &files, &["main.cpp"], &["n", "B2", "f"], "g", &right);
    assert_eq!(causes(&r), ["MixedFollower"], "{r:?}");
}

/// `docs/wp/WP-139.md` item 7, end to end: the shapes of
/// `followers::tests::hiding_signature_shapes` (a ref-qualifier on one
/// side, an explicit object parameter on either side or both, a trailing
/// requires-clause on either side or both, in a class template's
/// instantiation), in both member orders, renamed from the base's `f` and
/// from the derived class's. Each is refused, or is accepted and verifies.
#[test]
fn wp139_hiding_shapes_refused_or_verified_both_orders() {
    let shapes: [(&str, &str, &str, &str, &str); 8] = [
        ("ref-on-base", "struct B { void f() &; };", "struct D : B", "using B::f;", "void f();"),
        ("ref-on-derived", "struct B { void f(); };", "struct D : B", "using B::f;", "void f() &;"),
        (
            "object-on-base",
            "struct B { void f(this B&); };",
            "struct D : B",
            "using B::f;",
            "void f();",
        ),
        (
            "object-on-derived",
            "struct B { void f(); };",
            "struct D : B",
            "using B::f;",
            "void f(this D&);",
        ),
        (
            "object-both",
            "struct B { void f(this B&); };",
            "struct D : B",
            "using B::f;",
            "void f(this D&);",
        ),
        (
            "requires-on-base",
            "template <class T> struct B { void f() requires (sizeof(T) > 0); };",
            "struct D : B<int>",
            "using B<int>::f;",
            "void f();",
        ),
        (
            "requires-on-derived",
            "struct B { void f(); };",
            "template <class T> struct D : B",
            "using B::f;",
            "void f() requires (sizeof(T) > 0);",
        ),
        (
            "requires-on-both",
            "template <class T> struct B { void f() requires (sizeof(T) > 0); };",
            "template <class T> struct D : B<int>",
            "using B<int>::f;",
            "void f() requires (sizeof(T) > 1);",
        ),
    ];
    let mut accepted = 0;
    for (name, base, head, using, m) in shapes {
        for after in [true, false] {
            let body = if after { format!("{using} {m}") } else { format!("{m} {using}") };
            let d = if head.starts_with("template") { "n::D<int>" } else { "n::D" };
            let text = format!(
                "namespace n {{\n{base}\n{head} {{ {body} }};\n}}\nint u() {{ {d} d; (void)d; return 0; }}\n"
            );
            let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
            for class in ["B", "D"] {
                let n = format!(
                    "wp139-hiding-{name}-{}-{class}",
                    if after { "after" } else { "before" }
                );
                let target = ["n", class, "f"];
                let r = end_to_end_with(
                    &n,
                    &files,
                    &["main.cpp"],
                    &target,
                    "g",
                    Dependent::Offer,
                    "c++23",
                    &right,
                );
                if r.refusals.is_empty() {
                    assert!(r.differences.is_empty(), "{n}: accepted and not verified: {r:?}");
                    accepted += 1;
                }
            }
        }
    }
    // Not every shape is refused: the test reaches verification.
    assert!(accepted > 0);
}

/// The classes of the item 6 cases: `WP139_CLASSES` with a nested class
/// `f2` in `S`, a class template `Q` whose nested class has a static
/// member `z`, and static and non-static data members.
const WP139_MORE: &str = "namespace n {\nstruct Base { int f() { return 2; } static int s() { return 0; } };\ntemplate <class T> struct S : Base { int f() { return 1; } static int s() { return 1; } template <class U> int t() { return 0; } struct f2 { int k = 0; }; using base = Base; int v = 4; static int sv; };\ntemplate <class T> int S<T>::sv = 5;\ntemplate <class T> struct Q { struct f2 { static int z; }; };\ntemplate <class T> int Q<T>::f2::z = 6;\nstruct R { int f() { return 3; } static int s() { return 3; } template <class U> int t() { return 3; } int f2() { return 7; } };\n}\n";

/// `docs/wp/WP-139.md` item 6 and the shapes beside it, read from Kiln's
/// table (`spec/landed/edits/WP-139.md`, "What Kiln records"): the name,
/// the target, the new name, the pattern and use, and what the run gives:
/// `true`, accepted and verified with the pattern's name edited; `false`,
/// accepted and verified with it kept.
type Shape = (&'static str, &'static [&'static str], &'static str, bool);

const WP139_SHAPES: [Shape; 12] = [
    // A nested-name-specifier's component (`base`, a type: its row is no
    // subject and decides nothing) and the name after it (`s`, `Base::s`).
    (
        "nns-component",
        &["n", "Base", "s"],
        "template <class T> int call() { return T::base::s(); }\nint u() { return call<n::S<int>>(); }\n",
        true,
    ),
    // A type name named like the old name: `typename T::f2` is `S<int>`'s
    // class, no subject; renaming `R::f2()` keeps it (and `R::f2` is
    // renamed where it is declared).
    (
        "type-name",
        &["n", "R", "f2"],
        "template <class T> int call() { typename T::f2 x; return x.k; }\nint u() { return call<n::S<int>>(); }\n",
        false,
    ),
    // A mem-initializer's argument.
    (
        "mem-initializer",
        &["n", "S", "s"],
        "template <class T> struct M { int x; M() : x(T::s()) {} };\nint u() { return M<n::S<int>>().x; }\n",
        true,
    ),
    (
        "nsdmi",
        &["n", "S", "s"],
        "template <class T> struct M { int x = T::s(); };\nint u() { M<n::S<int>> m; return m.x; }\n",
        true,
    ),
    (
        "static-assert",
        &["n", "S", "s"],
        "template <class T> int call() { static_assert(sizeof(T::s()) > 0); return 0; }\nint u() { return call<n::S<int>>(); }\n",
        true,
    ),
    (
        "noexcept",
        &["n", "S", "f"],
        "template <class T> void call(T t) noexcept(noexcept(t.f())) { }\nint u() { call(n::S<int>()); return 0; }\n",
        true,
    ),
    (
        "explicit-instantiation",
        &["n", "S", "f"],
        "template <class T> int call(T t) { return t.f(); }\ntemplate int call<n::S<int>>(n::S<int>);\nint u() { return 0; }\n",
        true,
    ),
    (
        "lambda-in-template",
        &["n", "S", "f"],
        "template <class T> int call(T t) { auto l = [&] { return t.f(); }; return l(); }\nint u() { return call(n::S<int>()); }\n",
        true,
    ),
    (
        "friend-defined-in-class",
        &["n", "S", "f"],
        "template <class T> struct F { friend int fr(F, T t) { return t.f(); } };\nint u() { return fr(F<n::S<int>>(), n::S<int>()); }\n",
        true,
    ),
    (
        "dependent-base-qualified",
        &["n", "S", "f"],
        "template <class T> struct D : T { int g() { return D::f(); } };\nint u() { return D<n::S<int>>().g(); }\n",
        true,
    ),
    (
        "overloaded-arrow",
        &["n", "S", "f"],
        "template <class T> int call(T t) { return t->f(); }\nstruct PP { n::S<int> s; n::S<int>* operator->() { return &s; } };\nint u() { return call(PP()); }\n",
        true,
    ),
    (
        "pointer-to-member-argument",
        &["n", "S", "f"],
        "template <class T, int (T::*)()> struct P {};\ntemplate <class T> int call() { P<T, &T::f> p; (void)p; return 0; }\nint u() { return call<n::S<int>>(); }\n",
        true,
    ),
];

/// Item 6: each shape that WP-127's join by token location missed, and
/// those beside it, now read from Kiln's table (`dependent: offer`):
/// accepted, the pattern's name edited and compared mapped, and verified
/// (WP-294), but for a name inside a template argument, whose holder
/// differs; or kept, for a type named like the old name, and verified.
#[test]
fn wp139_shapes_the_join_missed() {
    let mut wrong = Vec::new();
    for (name, target, pattern, edited) in WP139_SHAPES {
        let text = format!("{WP139_MORE}{pattern}");
        let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
        let n = format!("wp139-shape-{name}");
        let r = end_to_end(&n, &files, &["main.cpp"], target, "h", &right);
        let at_pattern = r.instances.iter().any(|i| i.starts_with("edited "));
        // A name in a template argument is inside a type, which the walk
        // writes as spelled (`spec/digest.md` §8.2): its holder differs.
        let outcome = if edited && name == "pointer-to-member-argument" {
            holder_differs(&r)
        } else {
            r.refusals.is_empty() && r.differences.is_empty()
        };
        if !(outcome && r.unresolved == 0 && at_pattern == edited) {
            wrong.push(format!("{n}: {r:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Item 6: data members read through a dependent name (`t.v`, `T::sv`)
/// have their rows in Kiln's table (the entity `n::S<int>::v`, `::sv`),
/// but a data member is no target of this rename (§9.1): refused at the
/// target.
#[test]
fn wp139_data_members_are_refused_at_the_target() {
    for (member, pattern) in [
        (
            "v",
            "template <class T> int call(T t) { return t.v; }\nint u() { return call(n::S<int>()); }\n",
        ),
        (
            "sv",
            "template <class T> int call() { return T::sv; }\nint u() { return call<n::S<int>>(); }\n",
        ),
    ] {
        let text = format!("{WP139_MORE}{pattern}");
        let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
        let n = format!("wp139-data-{member}");
        let r = end_to_end(&n, &files, &["main.cpp"], &["n", "S", member], "h", &right);
        assert_eq!(r.refusals, [format!("SubjectUnsupported n::S::{member}")], "{n}: {r:?}");
    }
}

/// Item 6: a template name (`t.template t<int>()`). Kiln's table has its
/// row (the entity `n::S<int>::t<int>()`, `found` the member template), but
/// a member template is no target of this rename (§9.1): refused at the
/// target, before row 2 is read.
#[test]
fn wp139_template_name_is_refused_at_the_target() {
    let text = format!(
        "{WP139_MORE}template <class T> int call(T t) {{ return t.template t<int>(); }}\nint u() {{ return call(n::S<int>()); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r = end_to_end("wp139-template-name", &files, &["main.cpp"], &["n", "S", "t"], "g", &right);
    assert_eq!(r.refusals, ["SubjectUnsupported n::S::t"], "{r:?}");
}

/// Item 6, where the rename is given no row: a dependent name in a
/// default template argument (`template <class T, int = sizeof(T::s())>`),
/// which the call `call<n::R>()` substitutes. (Kiln records the row since
/// WP-3520; `slip_kiln::written::instances` leaves it out since WP-163,
/// parity, so this guard stays tested.) The name is `unresolved` (and
/// residue `dependent`); the rename is accepted, and the post-image, whose
/// `T::s` names nothing in `R`, does not compile: verification fails
/// loudly, never `verified` (the harness's post-image parse asserts no
/// error). "For Kiln" in `spec/landed/edits/WP-139.md`; the same shape
/// where the old name has a fallback is
/// `wp139_no_row_with_a_fallback_is_residue`.
#[test]
fn wp139_no_row_fails_verification_loudly() {
    let text = format!(
        "{WP139_MORE}template <class T, int = sizeof(T::s())> int call() {{ return 0; }}\nint u() {{ return call<n::R>(); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        end_to_end("wp139-no-row", &files, &["main.cpp"], &["n", "R", "s"], "h", &right)
    }));
    let Err(e) = failed else { panic!("the post-image compiled: {:?}", failed.unwrap()) };
    let m = e.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(m.contains("main.cpp has errors"), "{m}");
}

/// The shape with no row given (left out at the boundary since WP-163, as
/// above), where the old name has a fallback. With `n::S<int>` (whose base `Base` declares a static `s`),
/// renaming `n::S::s` leaves `T::s` in the default template argument
/// `unresolved` (no evidence: the right claim), and in the post-image it
/// binds `Base::s`. This helper runs the rename and the digest only. The
/// token is covered by an `unresolved` range, residue `dependent` (§8.4).
/// Since WP-156 fix round 4 the digest also sees what the name bound:
/// the specialisation's own row (Kiln §18.9) is a site-9 entry of
/// `call<n::S<int>, 4>`'s definition's operand unit, so the moved binding
/// is a difference and the run is not verified (§9.4, "What the digest
/// sees of a substitution"; it was `verified` before). The command-level
/// test is a later package's (the commands are WP-076's).
#[test]
fn wp139_no_row_with_a_fallback_is_residue() {
    let text = format!(
        "{WP139_MORE}template <class T, int = sizeof(T::s())> int call() {{ return 0; }}\nint u() {{ return call<n::S<int>>(); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r =
        end_to_end("wp139-no-row-fallback", &files, &["main.cpp"], &["n", "S", "s"], "h", &right);
    assert!(r.refusals.is_empty(), "{r:?}");
    assert_eq!(
        r.differences,
        ["main.cpp: changed call<n::S<int>, 4>()::<definition>::<operands>"],
        "{r:?}"
    );
    assert_eq!(r.unresolved, 1, "{r:?}");
}

/// WP-139 finding 1, resolved by WP-152 (`spec/edits.md` §9.4): the new
/// name captured at an instantiation. In
/// `template <class T> struct D : T { int g() { return this->f(); } }`,
/// renaming `n::S::f` to `g` would write `this->g()`, which finds `D::g`.
/// The per-instance capture check refuses it (`captured_at_instance`),
/// naming the specialisation and the declaration found.
#[test]
fn wp139_new_name_captured_in_an_instantiation_is_not_verified() {
    let text = format!(
        "{WP139_CLASSES}template <class T> struct D : T {{ int g() {{ return this->f(); }} }};\nint u() {{ return D<n::S<int>>().g(); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r = end_to_end("wp139-captured", &files, &["main.cpp"], &["n", "S", "f"], "g", &right);
    assert_eq!(causes(&r), ["SiteRefused"], "{r:?}");
    assert!(r.refusals[0].starts_with("SiteRefused captured_at_instance "), "{r:?}");
    assert!(
        r.instances
            .iter()
            .any(|i| i.starts_with("refused main.cpp:") && i.contains("D<n::S<int>>::g()")),
        "{r:?}"
    );
    assert!(
        r.reports.iter().any(|m| {
            m.contains("D<n::S<int>>::g()") && m.contains("new name 'g' finds D<n::S<int>>::g()")
        }),
        "{r:?}"
    );
}

// ---------------------------------------------------------------------
// WP-152 (`spec/edits.md` §9.4, §9.5): per-instance capture check for
// every row-2 `replace`.

/// WP-152 item 1 (`spec/edits.md` §9.4): member access (`t.f()`,
/// `(&t)->f()`, `t->f()` via `operator->`, `this->f()` with an inherited
/// capture, and a sibling base in multiple inheritance). Each pattern's
/// own context has no `g`, so checking the pattern's context instead of
/// the instance's misses all of them.
#[test]
fn wp152_member_access_capture_refused() {
    let defs = format!(
        "{WP139_CLASSES}\
template <class T> struct Der : T {{ int g() {{ return 9; }} }};\n\
template <class T> struct Other {{ int g() {{ return 8; }} }};\n"
    );
    let cases: [(&str, &str, &str, &str); 5] = [
        (
            "dot",
            "template <class T> int call(T t) { return t.f(); }\nint u() { return call(Der<n::S<int>>()); }\n",
            "call<Der<n::S<int>>>",
            "Der<n::S<int>>::g()",
        ),
        (
            "arrow",
            "template <class T> int call(T t) { return (&t)->f(); }\nint u() { return call(Der<n::S<int>>()); }\n",
            "call<Der<n::S<int>>>",
            "Der<n::S<int>>::g()",
        ),
        (
            "smart-arrow",
            "struct PP { Der<n::S<int>> d; Der<n::S<int>>* operator->() { return &d; } };\ntemplate <class T> int call(T t) { return t->f(); }\nint u() { return call(PP()); }\n",
            "call<PP>",
            "Der<n::S<int>>::g()",
        ),
        (
            "this-inherited-capture",
            "template <class T> struct Wrap : T { int run() { return this->f(); } };\nint u() { return Wrap<Der<n::S<int>>>().run(); }\n",
            "Wrap<Der<n::S<int>>>::run()",
            "Der<n::S<int>>::g()",
        ),
        (
            "sibling-base",
            "template <class T, class U> struct Mix : T, U { int run() { return this->f(); } };\nint u() { return Mix<n::S<int>, Other<int>>().run(); }\n",
            "Mix<n::S<int>, Other<int>>::run()",
            "Other<int>::g()",
        ),
    ];
    for (tag, body, want_spec, want_decl) in cases {
        let text = format!("{defs}{body}");
        let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
        let n = format!("wp152-member-{tag}");
        let r = end_to_end(&n, &files, &["main.cpp"], &["n", "S", "f"], "g", &right);
        assert_eq!(causes(&r), ["SiteRefused"], "{n}: {r:?}");
        assert!(r.refusals[0].starts_with("SiteRefused captured_at_instance "), "{n}: {r:?}");
        assert!(
            r.instances.iter().any(|i| i.starts_with("refused ") && i.contains(want_spec)),
            "{n}: {r:?}"
        );
        assert!(
            r.reports.iter().any(|m| m.contains(want_spec) && m.contains(want_decl)),
            "{n}: expected spec `{want_spec}` and decl `{want_decl}` in {:?}",
            r.reports
        );
    }
}

/// WP-152 item 1 (`spec/edits.md` §9.4): qualified name (`T::s()`,
/// `&T::f`, `D::f()`, constructor mem-initializer and default member
/// initializer).
#[test]
fn wp152_qualified_name_capture_refused() {
    let defs = format!(
        "{WP139_CLASSES}\
template <class T> struct Der : T {{ int g() {{ return 9; }} static int sg() {{ return 9; }} }};\n"
    );
    let cases: [(&str, &str, &str, &str, &str, &str); 5] = [
        (
            "static-qual",
            "s",
            "sg",
            "template <class T> int call() { return T::s(); }\nint u() { return call<Der<n::S<int>>>(); }\n",
            "call<Der<n::S<int>>>()",
            "Der<n::S<int>>::sg()",
        ),
        (
            "ptr-to-member",
            "f",
            "g",
            "template <class T> int call(T t) { int (T::*p)() = &T::f; return (t.*p)(); }\nint u() { return call(Der<n::S<int>>()); }\n",
            "call<Der<n::S<int>>>",
            "Der<n::S<int>>::g()",
        ),
        (
            "derived-qual",
            "f",
            "g",
            "template <class T> struct D : T { int g() { return 9; } int run() { return D::f(); } };\nint u() { return D<n::S<int>>().run(); }\n",
            "D<n::S<int>>::run()",
            "D<n::S<int>>::g()",
        ),
        (
            "mem-init",
            "s",
            "sg",
            "template <class T> struct M { int x; M() : x(T::s()) {} };\nint u() { M<Der<n::S<int>>> m; return m.x; }\n",
            "M<Der<n::S<int>>>::M()",
            "Der<n::S<int>>::sg()",
        ),
        (
            "default-member-init",
            "s",
            "sg",
            "template <class T> struct M { int x = T::s(); };\nint u() { M<Der<n::S<int>>> m; return m.x; }\n",
            "M<Der<n::S<int>>>::x",
            "Der<n::S<int>>::sg()",
        ),
    ];
    for (tag, member, new, body, want_spec, want_decl) in cases {
        let text = format!("{defs}{body}");
        let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
        let n = format!("wp152-qual-{tag}");
        let r = end_to_end(&n, &files, &["main.cpp"], &["n", "S", member], new, &right);
        assert_eq!(causes(&r), ["SiteRefused"], "{n}: {r:?}");
        assert!(r.refusals[0].starts_with("SiteRefused captured_at_instance "), "{n}: {r:?}");
        assert!(
            r.instances.iter().any(|i| i.starts_with("refused ") && i.contains(want_spec)),
            "{n}: {r:?}"
        );
        assert!(
            r.reports.iter().any(|m| m.contains(want_spec) && m.contains(want_decl)),
            "{n}: expected spec `{want_spec}` and decl `{want_decl}` in {:?}",
            r.reports
        );
    }
}

/// WP-152 item 1 (`spec/edits.md` §9.4): argument-dependent lookup
/// (`RefLookup::Adl`, read directly from `SpecRef::adl`). Captures: a
/// function in another associated namespace (via a base class or a second
/// argument), and a hidden friend of an associated class. Non-captures: a
/// hidden friend of a non-associated class in an associated namespace, and
/// a non-function type named `new_name` in an associated namespace.
#[test]
fn wp152_adl_capture_refused_and_non_captures_accepted() {
    let run = |tag: &str, src: &str| {
        end_to_end(tag, &[("main.cpp", src.as_bytes())], &["main.cpp"], &["m", "f"], "g", &right)
    };
    let refused: [(&str, &str, &str, &str); 4] = [
        (
            "wp152-adl-base-ns",
            "namespace other { struct Base {}; int g(Base) { return 2; } }\n\
             namespace m { struct A : other::Base {}; int f(A) { return 1; } }\n\
             template <class T> int call(T t) { return f(t); }\n\
             int u() { return call(m::A()); }\n",
            "call<m::A>",
            "other::g(other::Base)",
        ),
        (
            "wp152-adl-two-arg",
            "namespace other { struct B {}; int g(B, B) { return 2; } }\n\
             namespace m { struct A {}; int f(A, other::B) { return 1; } }\n\
             template <class T, class U> int call(T t, U u) { return f(t, u); }\n\
             int u() { return call(m::A(), other::B()); }\n",
            "call<m::A, other::B>",
            "other::g(",
        ),
        (
            "wp152-adl-hidden-friend",
            "namespace other { struct Base { friend int g(Base) { return 2; } }; }\n\
             namespace m { struct A : other::Base {}; int f(A) { return 1; } }\n\
             template <class T> int call(T t) { return f(t); }\n\
             int u() { return call(m::A()); }\n",
            "call<m::A>",
            "other::g(other::Base)",
        ),
        (
            "wp152-adl-both",
            "namespace other { struct Base {}; int g(Base) { return 2; } }\n\
             namespace m { struct A : other::Base {}; int f(A) { return 1; }\n\
             template <class T> int call(T t) { return f(t); } }\n\
             int u() { return m::call(m::A()); }\n",
            "m::call<m::A>",
            "other::g(other::Base)",
        ),
    ];
    for (tag, src, want_spec, want_decl) in refused {
        let r = run(tag, src);
        assert_eq!(causes(&r), ["SiteRefused"], "{tag}: {r:?}");
        assert!(r.refusals[0].starts_with("SiteRefused captured_at_instance "), "{tag}: {r:?}");
        assert!(
            r.reports.iter().any(|m| m.contains(want_spec) && m.contains(want_decl)),
            "{tag}: {r:?}"
        );
    }

    // Non-captures: hidden friend of a non-associated class, and a non-function type.
    for (tag, src) in [
        (
            "wp152-adl-unassoc-friend",
            "namespace other { struct Base {}; struct Unrelated { friend int g(Unrelated) { return 2; } }; }\n\
             namespace m { struct A : other::Base {}; int f(A) { return 1; } }\n\
             template <class T> int call(T t) { return f(t); }\n\
             int u() { return call(m::A()); }\n",
        ),
        (
            "wp152-adl-non-fn",
            "namespace other { struct Base {}; struct g {}; }\n\
             namespace m { struct A : other::Base {}; int f(A) { return 1; } }\n\
             template <class T> int call(T t) { return f(t); }\n\
             int u() { return call(m::A()); }\n",
        ),
    ] {
        let r = run(tag, src);
        assert!(verified(&r), "{tag} falsely refused: {r:?}");
        assert!(r.differences.iter().all(|d| !d.contains("call<m::A>")), "{tag}: {r:?}");
    }
}

/// WP-152 across two observers: observer A instantiates without capture
/// (`replace`), observer B instantiates with capture (`refuse(captured_at_instance)`).
/// Reduce refuses in both plan orders and keeps both specialisations and
/// the capture note report.
#[test]
fn wp152_capture_in_one_of_two_observers_refuses() {
    let header = format!(
        "{WP139_CLASSES}\
template <class T> struct Der : T {{ int g() {{ return 9; }} }};\n\
template <class T> int call(T t) {{ return t.f(); }}\n"
    );
    let files: [(&str, &[u8]); 3] = [
        ("t.h", header.as_bytes()),
        ("clean.cpp", b"#include \"t.h\"\nint uc() { return call(n::S<int>()); }\n"),
        ("cap.cpp", b"#include \"t.h\"\nint ucap() { return call(Der<n::S<int>>()); }\n"),
    ];
    for mains in [["clean.cpp", "cap.cpp"], ["cap.cpp", "clean.cpp"]] {
        let n = format!("wp152-two-obs-{}", mains[0].trim_end_matches(".cpp"));
        let r = end_to_end(&n, &files, &mains, &["n", "S", "f"], "g", &right);
        assert_eq!(causes(&r), ["SiteRefused"], "{n}: {r:?}");
        assert!(r.refusals[0].starts_with("SiteRefused captured_at_instance "), "{n}: {r:?}");
        assert_eq!(r.instances.len(), 2, "{n}: {r:?}");
        assert!(
            r.reports
                .iter()
                .any(|m| m.contains("call<Der<n::S<int>>>") && m.contains("Der<n::S<int>>::g()")),
            "{n}: {r:?}"
        );
    }
}

/// WP-152 item 2 (`spec/edits.md` §9.4): a declaration named `new_name`
/// that is directly hidden by the renamed entity (in a proper base of the
/// renamed entity's class), or in an unrelated enclosing class (`W::g`
/// beside `t.f()`), or bypassed by a qualified member access
/// (`this->T::f()`), is NOT a capture: it is edited, every instantiation
/// compares equal (and the pattern, compared mapped since WP-294), and a
/// non-dependent call verifies with zero differences. Both virtual and
/// non-virtual diamonds where another base path reaches `V::g` are refused
/// `captured_at_instance` (virtual-base dominance removed in fix round 1).
#[test]
fn wp152_hidden_new_name_is_not_a_capture() {
    let run = |tag: &str, src: &str, target: &[&str], new: &str| {
        end_to_end(tag, &[("main.cpp", src.as_bytes())], &["main.cpp"], target, new, &right)
    };
    // Base-class `g` / `sg` hidden by `S::f` / `S::s`, plus a non-dependent call.
    let base_hidden = "\
namespace n {\n\
template <class U> struct Base { int g() { return 10; } static int sg() { return 10; } };\n\
template <class U> struct S : Base<U> { int f() { return 1; } static int s() { return 1; } };\n\
}\n\
template <class T> struct D : T { int run() { return this->f(); } };\n\
template <class T> int call_mem(T t) { return t.f(); }\n\
template <class T> int call_qual() { return T::s(); }\n\
int u() { return D<n::S<int>>().run() + call_mem(n::S<int>()) + call_qual<n::S<int>>() + n::S<int>().f(); }\n";
    for (tag, member, new) in
        [("wp152-hidden-base-member", "f", "g"), ("wp152-hidden-base-qual", "s", "sg")]
    {
        let r = run(tag, base_hidden, &["n", "S", member], new);
        assert!(verified(&r), "{tag}: hidden base falsely refused: {r:?}");
        assert!(
            r.differences.iter().all(|d| !d.contains("<n::S<int>>") && !d.contains(" u()")),
            "{tag}: an instantiation or non-dependent caller differed: {r:?}"
        );
    }

    // Non-dependent caller alone with hidden `Base<int>::g` verifies completely.
    let non_dep = "\
namespace n {\n\
template <class U> struct Base { int g() { return 10; } };\n\
template <class U> struct S : Base<U> { int f() { return 1; } };\n\
}\n\
int u() { return n::S<int>().f(); }\n";
    let plain = run("wp152-hidden-base-nondep-verifies", non_dep, &["n", "S", "f"], "g");
    assert!(plain.refusals.is_empty() && plain.differences.is_empty(), "{plain:?}");

    // Enclosing `W::g` beside `t.f()` and qualified `this->T::f()` beside `D::g`:
    // neither is in the class searched by the dependent lookup.
    for (tag, pat) in [
        (
            "wp152-enclosing-class-not-object",
            "template <class T> struct W { T t; int g() { return t.f(); } };\nint u() { return W<n::S<int>>().g(); }\n",
        ),
        (
            "wp152-qualified-member-bypasses-derived",
            "template <class T> struct D : T { int g() { return this->T::f(); } };\nint u() { return D<n::S<int>>().g(); }\n",
        ),
    ] {
        let src = format!("{WP139_CLASSES}{pat}");
        let r = run(tag, &src, &["n", "S", "f"], "g");
        assert!(verified(&r), "{tag} falsely refused: {r:?}");
        assert!(r.differences.iter().all(|d| !d.contains("<n::S<int>>")), "{tag}: {r:?}");
    }

    // Virtual diamond and non-virtual diamond: virtual-base dominance was
    // removed in WP-152 fix round 1 (any non-subject provider reached
    // through any virtual base counts as a capture and refuses).
    let virt_diamond = "\
namespace n {\n\
template <class U> struct V { int g() { return 10; } };\n\
template <class U> struct L : virtual V<U> { int f() { return 1; } };\n\
template <class U> struct R : virtual V<U> {};\n\
template <class U> struct Diamond : L<U>, R<U> {};\n\
}\n\
template <class T> int call(T t) { return t.f(); }\n\
int u() { return call(n::Diamond<int>()); }\n";
    let virt = run("wp152-virtual-diamond-refused", virt_diamond, &["n", "L", "f"], "g");
    assert_eq!(causes(&virt), ["SiteRefused"], "{virt:?}");
    assert!(virt.refusals[0].starts_with("SiteRefused captured_at_instance "), "{virt:?}");
    assert!(virt.reports.iter().any(|m| m.contains("n::V<int>::g()")), "{virt:?}");

    let nonvirt_diamond = virt_diamond.replace("virtual ", "");
    let nonvirt =
        run("wp152-nonvirtual-diamond-ambiguous", &nonvirt_diamond, &["n", "L", "f"], "g");
    assert_eq!(causes(&nonvirt), ["SiteRefused"], "{nonvirt:?}");
    assert!(nonvirt.refusals[0].starts_with("SiteRefused captured_at_instance "), "{nonvirt:?}");
}

/// WP-152 fix round 1 item 1 (and mutants O6, O14): virtual-base dominance
/// is removed; any non-subject provider reached through a virtual base
/// refuses `captured_at_instance` (probes `d1`, `d5`, and a direct virtual
/// base provider).
#[test]
fn wp152_virtual_base_providers_refused() {
    let run = |tag: &str, src: &str, target: &[&str]| {
        end_to_end(tag, &[("main.cpp", src.as_bytes())], &["main.cpp"], target, "g", &right)
    };
    let cases: [(&str, &str, &[&str], &str); 3] = [
        (
            "wp152-probe-d1",
            "namespace n {\n\
             template <class U> struct V { int g() { return 10; } };\n\
             template <class U> struct X : V<U> {};\n\
             template <class U> struct L : virtual V<U> { int f() { return 1; } };\n\
             template <class U> struct D : virtual X<U>, L<U> {};\n\
             }\n\
             template <class T> int call(T t) { return t.f(); }\n\
             int u() { return call(n::D<int>()); }\n",
            &["n", "L", "f"],
            "n::V<int>::g()",
        ),
        (
            "wp152-probe-d5",
            "namespace n {\n\
             template <class U> struct V { int g() { return 10; } };\n\
             template <class U> struct M : virtual V<U> { using V<U>::g; };\n\
             template <class U> struct L : virtual V<U> { int f() { return 1; } };\n\
             template <class U> struct D : L<U>, M<U> {};\n\
             }\n\
             template <class T> int call(T t) { return t.f(); }\n\
             int u() { return call(n::D<int>()); }\n",
            &["n", "L", "f"],
            "n::V<int>::g()",
        ),
        (
            "wp152-direct-virtual-base-provider",
            "namespace n {\n\
             template <class U> struct V { int g() { return 10; } };\n\
             template <class U> struct S { int f() { return 1; } };\n\
             template <class U> struct D : virtual V<U>, S<U> {};\n\
             }\n\
             template <class T> int call(T t) { return t.f(); }\n\
             int u() { return call(n::D<int>()); }\n",
            &["n", "S", "f"],
            "n::V<int>::g()",
        ),
    ];
    for (tag, src, target, want_decl) in cases {
        let r = run(tag, src, target);
        assert_eq!(causes(&r), ["SiteRefused"], "{tag}: {r:?}");
        assert!(r.refusals[0].starts_with("SiteRefused captured_at_instance "), "{tag}: {r:?}");
        assert!(
            r.reports.iter().any(|m| m.contains(want_decl)),
            "{tag}: expected `{want_decl}` in {:?}",
            r.reports
        );
    }
}

/// WP-152 fix round 1 item 2 (probe `a2`, mutant `M_icn`): a class on the
/// lookup path whose own name is `new_name` (injected-class-name) is a
/// non-subject provider and refuses `captured_at_instance` naming that class;
/// a non-matching new name still accepts.
#[test]
fn wp152_injected_class_name_refused() {
    let text = format!(
        "{WP139_CLASSES}\
template <class T> struct Der : T {{ int run() {{ return this->f(); }} }};\n\
int u() {{ return Der<n::S<int>>().run(); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let r = end_to_end("wp152-icn-refused", &files, &["main.cpp"], &["n", "S", "f"], "Der", &right);
    assert_eq!(causes(&r), ["SiteRefused"], "{r:?}");
    assert!(r.refusals[0].starts_with("SiteRefused captured_at_instance "), "{r:?}");
    assert!(
        r.reports.iter().any(|m| {
            m.contains("Der<n::S<int>>::run()")
                && m.contains("injected-class-name")
                && m.contains("Der<n::S<int>>")
        }),
        "{r:?}"
    );

    // Non-matching new name still accepts.
    let ok = end_to_end("wp152-icn-ok", &files, &["main.cpp"], &["n", "S", "f"], "h", &right);
    assert!(verified(&ok), "non-matching class name falsely refused: {ok:?}");
    assert!(ok.differences.iter().all(|d| !d.contains("Der<n::S<int>>::run()")), "{ok:?}");
}

/// WP-152 fix round 1 item 3 (probes `a3`, `a4`, mutants `M_unrec`, `M_limit`):
/// when no lookup class is recovered or `BASE_DEPTH_LIMIT` is hit, the
/// rename refuses `captured_at_instance` with a note — with the one
/// exception that if no class in the TU declares a member named `new_name`
/// and no class is itself named `new_name`, it accepts.
#[test]
fn wp152_unrecovered_context_and_limits_refuse() {
    // Probe a3: default argument `int x = T::s()` when `Der::sg` exists -> REFUSED.
    let a3_refuse = format!(
        "{WP139_CLASSES}\
template <class T> struct Der : T {{ static int sg() {{ return 9; }} }};\n\
template <class T> int call(int x = T::s()) {{ return x; }}\n\
int u() {{ return call<Der<n::S<int>>>(); }}\n"
    );
    let r_a3 = end_to_end(
        "wp152-a3-default-arg-refuse",
        &[("main.cpp", a3_refuse.as_bytes())],
        &["main.cpp"],
        &["n", "S", "s"],
        "sg",
        &right,
    );
    assert_eq!(causes(&r_a3), ["SiteRefused"], "{r_a3:?}");
    assert!(r_a3.refusals[0].starts_with("SiteRefused captured_at_instance "), "{r_a3:?}");
    assert!(r_a3.reports.iter().any(|m| m.contains("context was not recovered")), "{r_a3:?}");

    // Probe a3 under the one exception: `sg` is interned (a free function),
    // but no class in the TU has a member named `sg` or is named `sg` -> ACCEPTED.
    let a3_accept = format!(
        "{WP139_CLASSES}\
int sg() {{ return 9; }}\n\
template <class T> struct Der : T {{}};\n\
template <class T> int call(int x = T::s()) {{ return x; }}\n\
int u() {{ return call<Der<n::S<int>>>(); }}\n"
    );
    let r_a3_ok = end_to_end(
        "wp152-a3-default-arg-exception",
        &[("main.cpp", a3_accept.as_bytes())],
        &["main.cpp"],
        &["n", "S", "s"],
        "sg",
        &right,
    );
    assert!(verified(&r_a3_ok), "one-exception case falsely refused: {r_a3_ok:?}");

    // Injected-class-name safety for the one exception: a class named `sg`
    // in the TU (even with no member `sg`) still causes refusal.
    let a3_class_named = format!(
        "{WP139_CLASSES}\
struct sg {{}};\n\
template <class T> struct Der : T {{}};\n\
template <class T> int call(int x = T::s()) {{ return x; }}\n\
int u() {{ return call<Der<n::S<int>>>(); }}\n"
    );
    let r_a3_cls = end_to_end(
        "wp152-a3-default-arg-class-named",
        &[("main.cpp", a3_class_named.as_bytes())],
        &["main.cpp"],
        &["n", "S", "s"],
        "sg",
        &right,
    );
    assert_eq!(causes(&r_a3_cls), ["SiteRefused"], "{r_a3_cls:?}");
    assert!(r_a3_cls.refusals[0].starts_with("SiteRefused captured_at_instance "), "{r_a3_cls:?}");

    // Probe a4: `using R = decltype(T::s());` in a body -> REFUSED.
    let a4 = format!(
        "{WP139_CLASSES}\
template <class T> struct Der : T {{ static long sg() {{ return 9; }} }};\n\
template <class T> int call() {{ using R = decltype(T::s()); return (int)sizeof(R); }}\n\
int u() {{ return call<Der<n::S<int>>>(); }}\n"
    );
    let r_a4 = end_to_end(
        "wp152-a4-decltype-alias-in-body",
        &[("main.cpp", a4.as_bytes())],
        &["main.cpp"],
        &["n", "S", "s"],
        "sg",
        &right,
    );
    assert_eq!(causes(&r_a4), ["SiteRefused"], "{r_a4:?}");
    assert!(r_a4.refusals[0].starts_with("SiteRefused captured_at_instance "), "{r_a4:?}");
    assert!(r_a4.reports.iter().any(|m| m.contains("context was not recovered")), "{r_a4:?}");

    // `BASE_DEPTH_LIMIT` (64) exceeded -> REFUSED with limit note.
    let mut deep = String::from("namespace n {\nstruct B0 { int f() { return 1; } };\n");
    for i in 1..=65 {
        use std::fmt::Write as _;
        let _ = writeln!(deep, "struct B{i} : B{} {{}};", i - 1);
    }
    deep.push_str(
        "}\nstruct Other { int g() { return 9; } };\n\
         template <class T> int call(T t) { return t.f(); }\n\
         int u() { return call(n::B65()); }\n",
    );
    let r_depth = end_to_end(
        "wp152-base-depth-limit",
        &[("main.cpp", deep.as_bytes())],
        &["main.cpp"],
        &["n", "B0", "f"],
        "g",
        &right,
    );
    assert_eq!(causes(&r_depth), ["SiteRefused"], "{r_depth:?}");
    assert!(r_depth.refusals[0].starts_with("SiteRefused captured_at_instance "), "{r_depth:?}");
    assert!(r_depth.reports.iter().any(|m| m.contains("base-class depth limit")), "{r_depth:?}");
}

/// WP-152 fix round 1 item 5 (probe `b1`): a non-viable ADL candidate
/// (`o::g(int)` cannot take `(m::A, o::X)`) is deliberately refused
/// `captured_at_instance` (no overload resolution in Slip, pending Kiln's
/// overload facts), with a note naming `o::g`.
#[test]
fn wp152_adl_non_viable_candidate_refused() {
    let b1 = "\
namespace o { struct X {}; int g(int) { return 2; } }\n\
namespace m { struct A {}; int f(A, o::X) { return 1; } }\n\
template <class T, class U> int call(T t, U x) { return f(t, x); }\n\
int u() { return call(m::A(), o::X()); }\n";
    let r = end_to_end(
        "wp152-probe-b1",
        &[("main.cpp", b1.as_bytes())],
        &["main.cpp"],
        &["m", "f"],
        "g",
        &right,
    );
    assert_eq!(causes(&r), ["SiteRefused"], "{r:?}");
    assert!(r.refusals[0].starts_with("SiteRefused captured_at_instance "), "{r:?}");
    assert!(r.reports.iter().any(|m| m.contains("o::g(int)")), "{r:?}");
}

/// WP-152 fix round 1 item 6 (probes `c7` and `c16`, mutant O2):
/// `unpeel_object_base` peels implicit derived-to-base casts only, never
/// explicit casts: `static_cast<B&>(t).f()` where `B = n::S<int>` accepts
/// (`c7`), while `static_cast<M&>(t).f()` where `M = Mid<n::S<int>>`
/// declares `g()` refuses (`c16`).
#[test]
fn wp152_explicit_cast_not_peeled() {
    let c7 = format!(
        "{WP139_CLASSES}\
template <class T> struct Der : T {{ int g() {{ return 9; }} }};\n\
template <class T, class B> int call(T t) {{ return static_cast<B&>(t).f(); }}\n\
int u() {{ return call<Der<n::S<int>>, n::S<int>>(Der<n::S<int>>()); }}\n"
    );
    let r_c7 = end_to_end(
        "wp152-probe-c7",
        &[("main.cpp", c7.as_bytes())],
        &["main.cpp"],
        &["n", "S", "f"],
        "g",
        &right,
    );
    assert!(verified(&r_c7), "c7 falsely refused: {r_c7:?}");
    assert!(
        r_c7.differences.iter().all(|d| !d.contains("<Der<n::S<int>>, n::S<int>>")),
        "{r_c7:?}"
    );

    let c16 = format!(
        "{WP139_CLASSES}\
template <class T> struct Mid : T {{ int g() {{ return 9; }} }};\n\
template <class T> struct Der : Mid<T> {{}};\n\
template <class T, class M> int call(T t) {{ return static_cast<M&>(t).f(); }}\n\
int u() {{ return call<Der<n::S<int>>, Mid<n::S<int>>>(Der<n::S<int>>()); }}\n"
    );
    let r_c16 = end_to_end(
        "wp152-probe-c16",
        &[("main.cpp", c16.as_bytes())],
        &["main.cpp"],
        &["n", "S", "f"],
        "g",
        &right,
    );
    assert_eq!(causes(&r_c16), ["SiteRefused"], "{r_c16:?}");
    assert!(r_c16.refusals[0].starts_with("SiteRefused captured_at_instance "), "{r_c16:?}");
    assert!(r_c16.reports.iter().any(|m| m.contains("Mid<n::S<int>>::g()")), "{r_c16:?}");
}

/// WP-152 fix round 1 item 4 (mutant `M_gap2`): both Kiln gaps now fail
/// closed (`SiteRefused captured_at_instance`):
/// 1. `Member` / `Qualified` whose substituted expression is not kept in
///    `spec` (alias templates, substituted signatures) refuse when `new_name`
///    is declared as a member or name of any class in the TU.
/// 2. Ordinary unqualified lookup along the pattern's enclosing scopes
///    refuses when a non-subject `new_name` is found (`::g(m::A)` in the
///    global namespace, or a local variable `g` in the pattern).
#[test]
fn wp152_kiln_gaps_fail_closed() {
    // Gap 1a: alias template `using A = decltype(T::s());` where `Der::sg()`
    // exists in TU -> context not recovered -> REFUSED.
    let alias_gap = format!(
        "{WP139_CLASSES}\
template <class T> struct Der : T {{ static long sg() {{ return 0; }} }};\n\
template <class T> using A = decltype(T::s());\n\
int u() {{ A<Der<n::S<int>>> x = 0; return (int)sizeof(x); }}\n"
    );
    let r_alias = end_to_end(
        "wp152-gap-alias",
        &[("main.cpp", alias_gap.as_bytes())],
        &["main.cpp"],
        &["n", "S", "s"],
        "sg",
        &right,
    );
    assert_eq!(causes(&r_alias), ["SiteRefused"], "{r_alias:?}");
    assert!(r_alias.refusals[0].starts_with("SiteRefused captured_at_instance "), "{r_alias:?}");
    assert!(
        r_alias
            .reports
            .iter()
            .any(|m| m.contains("in A:") && m.contains("context was not recovered")),
        "{r_alias:?}"
    );

    // Gap 1b: substituted signature `auto call() -> decltype(T::s())` where
    // the rebuilt expression is not kept in `spec` -> REFUSED.
    let sig_gap = format!(
        "{WP139_CLASSES}\
template <class T> struct Der : T {{ static long sg() {{ return 0; }} }};\n\
template <class T> auto call() -> decltype(T::s()) {{ return 0; }}\n\
int u() {{ return (int)sizeof(call<Der<n::S<int>>>()); }}\n"
    );
    let r_sig = end_to_end(
        "wp152-gap-signature",
        &[("main.cpp", sig_gap.as_bytes())],
        &["main.cpp"],
        &["n", "S", "s"],
        "sg",
        &right,
    );
    assert_eq!(causes(&r_sig), ["SiteRefused"], "{r_sig:?}");
    assert!(r_sig.refusals[0].starts_with("SiteRefused captured_at_instance "), "{r_sig:?}");
    assert!(r_sig.reports.iter().any(|m| m.contains("context was not recovered")), "{r_sig:?}");

    // Gap 2a: ordinary unqualified lookup at the pattern's definition finds
    // `::g(m::A)` in the global namespace (outside `m::A`'s associated set) -> REFUSED.
    let unqual_gap = "\
namespace m { struct A {}; int f(A) { return 1; } }\n\
int g(m::A) { return 2; }\n\
template <class T> int call(T t) { return f(t); }\n\
int u() { return call(m::A()); }\n";
    let r_unqual = end_to_end(
        "wp152-gap-unqual-def",
        &[("main.cpp", unqual_gap.as_bytes())],
        &["main.cpp"],
        &["m", "f"],
        "g",
        &right,
    );
    assert_eq!(causes(&r_unqual), ["SiteRefused"], "{r_unqual:?}");
    assert!(r_unqual.refusals[0].starts_with("SiteRefused captured_at_instance "), "{r_unqual:?}");
    assert!(
        r_unqual.reports.iter().any(|m| m.contains("call<m::A>") && m.contains("g(m::A)")),
        "{r_unqual:?}"
    );

    // Gap 2b: block-scope local variable `g` in the pattern -> REFUSED.
    let local_gap = "\
namespace m { struct A {}; int f(A) { return 1; } }\n\
template <class T> int call(T t) { int g = 2; return f(t) + g; }\n\
int u() { return call(m::A()); }\n";
    let r_local = end_to_end(
        "wp152-gap-unqual-local",
        &[("main.cpp", local_gap.as_bytes())],
        &["main.cpp"],
        &["m", "f"],
        "g",
        &right,
    );
    assert_eq!(causes(&r_local), ["SiteRefused"], "{r_local:?}");
    assert!(r_local.refusals[0].starts_with("SiteRefused captured_at_instance "), "{r_local:?}");
}

/// A dependent name whose enclosing declaration the front end records as
/// the translation unit (an alias template's pattern, a requires-clause),
/// under `dependent: offer`: every instantiation binds it to the subject,
/// the name is edited, and the run is not verified. The first ruling
/// refused it (`no_holder`) because no holder could be exempt; since the
/// second review no holder is (§9.4, "No holder is exempt"), so the
/// reason is dropped and the shape is one more that WP-154 turns around.
#[test]
fn wp139_name_with_no_holder_is_not_verified() {
    for (name, pattern) in [
        (
            "alias-template",
            "template <class T> using A = decltype(T::s());\nint u() { A<n::S<int>> a = 0; return a; }\n",
        ),
        (
            "requires-clause",
            "template <class T> requires (sizeof(T::s()) > 0) int call() { return 0; }\nint u() { return call<n::S<int>>(); }\n",
        ),
    ] {
        let text = format!("{WP139_MORE}{pattern}");
        let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
        let n = format!("wp139-no-holder-{name}");
        let r = end_to_end(&n, &files, &["main.cpp"], &["n", "S", "s"], "h", &right);
        assert!(r.refusals.is_empty() && r.exempt == 0, "{n}: {r:?}");
        assert!(!r.differences.is_empty(), "{n}: verified: {r:?}");
        assert!(!r.instances.is_empty(), "{n}: {r:?}");
        assert!(r.instances.iter().all(|i| i.starts_with("edited main.cpp:")), "{n}: {r:?}");
    }
}

/// `docs/wp/WP-139.md` "Tests", re-pointed by the second review: each
/// directory decided by row 2 of §9.4 (`dependent: offer`), a function's
/// rename without arguments, run end to end. Accepted, with a dependent
/// name edited or not: verified, the holder compared with the edited name
/// mapped (WP-294), but for the shape named below that differs and the
/// two whose name no instantiation reaches (residue `not_instantiated`).
#[test]
fn wp139_directories_decided_by_row_2() {
    let (mut edited, mut unedited, mut residue) = (Vec::new(), Vec::new(), Vec::new());
    for case in cases() {
        if is_pending(&case)
            || case.kind != TargetKind::Function
            || !case.args.is_empty()
            || case.dependent != Dependent::Offer
            || !case.name.starts_with("s9_4-")
            || case.name.starts_with("s9_4-row1-")
        {
            continue;
        }
        let files: Vec<(&str, &[u8])> =
            case.files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
        let target: Vec<&str> =
            case.target.iter().map(|c| std::str::from_utf8(c).unwrap()).collect();
        let new = std::str::from_utf8(&case.new_name).unwrap();
        let n = format!("wp139-dir-{}", case.name);
        let r = end_to_end_with(
            &n,
            &files,
            &["main.cpp"],
            &target,
            new,
            case.dependent,
            "c++20",
            &right,
        );
        if !r.refusals.is_empty() {
            continue;
        }
        // Keeping `f(x)` (because `n::t(q::Q())` binds `q::f` by ADL)
        // removes `n::f` from `n::t`'s definition-time lookup set, so
        // `n::t`'s pattern genuinely changes.
        let holder_expected_to_differ = case.name == "s9_4-dependent-call-adl-finds-another";
        if holder_expected_to_differ {
            assert!(holder_differs(&r), "{n}: {r:?}");
        } else if r.not_instantiated.is_empty() {
            // A dependent name edited is compared mapped (WP-294).
            assert!(verified(&r), "{n}: {r:?}");
        } else {
            // Edited where `main.cpp` instantiates nothing that depends on
            // it, and the only observer: residue `not_instantiated`.
            assert!(not_instantiated(&r), "{n}: {r:?}");
            residue.push(case.name.clone());
        }
        if r.instances.iter().any(|i| i.starts_with("edited ")) {
            edited.push(case.name);
        } else {
            unedited.push(case.name);
        }
    }
    assert!(edited.len() >= 2 && !unedited.is_empty(), "{edited:?} {unedited:?}");
    // WP-294 cover: the two directories whose edited dependent name no
    // instantiation reaches (WP-154 §6.7 as ruled; until round 2 they
    // passed on an entry with no row).
    assert_eq!(
        residue,
        ["s9_4-dependent-call-all-subjects", "s9_4-dependent-call-holder-without-key"],
        "{edited:?}"
    );
}

/// FINDING (`spec/landed/edits/WP-139.md`, "Findings" 4): a dependent
/// name inside its holder's key: a trailing return type, a parameter type,
/// a trailing requires-clause (`digest-kinds.md` §3.3, §3.4). The edit
/// changes the holder's own key (no holder is exempt since the second
/// review, and no mapped comparison of the holder could cover it): the
/// post-image has a template the pre-image did not, and the
/// specialisation's key moves with it. Accepted and not verified (loud).
/// Not refused: telling a name in the key from one in the body before the
/// claim needs the extents of the body, of each default argument and of
/// the exception specification (`noexcept(...)` is in the declarator and
/// not in the key: that shape verifies), which is not cheap at the pin;
/// the supervisor takes it from here.
#[test]
fn wp139_finding_name_in_the_holders_key_is_not_verified() {
    for (name, pattern) in [
        (
            "trailing-return",
            "template <class T> auto f() -> decltype(T::s()) { return T::s(); }\nint u() { return f<n::S<int>>(); }\n",
        ),
        (
            "parameter-type",
            "template <class T> int f(T, decltype(T::s()) x) { return x; }\nint u() { return f(n::S<int>(), 0); }\n",
        ),
        (
            "trailing-requires",
            "template <class T> int f() requires (sizeof(T::s()) > 0) { return 0; }\nint u() { return f<n::S<int>>(); }\n",
        ),
    ] {
        let text = format!("{WP139_MORE}{pattern}");
        let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
        let n = format!("wp139-in-key-{name}");
        let r = end_to_end(&n, &files, &["main.cpp"], &["n", "S", "s"], "h", &right);
        assert!(r.refusals.is_empty() && r.exempt == 0, "{n}: {r:?}");
        assert!(
            r.differences.iter().any(|d| d.starts_with("main.cpp: added template <class>")),
            "{n}: verified: {r:?}"
        );
    }
}

// ---------------------------------------------------------------------
// WP-139's second review (`spec/landed/edits/WP-139.md`, "Second
// review"): the shapes that hid a rebinding behind the holder's
// exemption, now loud. Each is accepted under `dependent: offer` and not
// verified, the holder a `changed` unit, for the new name that rebinds
// another name of the holder (`h`). Since WP-294 the holder is compared
// with the edited name mapped (`spec/digest.md` §8.2): the twin
// (`*_wp154`) asserts the run differs for `h` and verifies for `k`.

/// The run of one reviewer shape, `main.cpp` only, under `offer`.
fn rv139(name: &str, text: &str, target: &[&str], new: &str) -> EndToEnd {
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    end_to_end(&format!("{name}-{new}"), &files, &["main.cpp"], target, new, &right)
}

/// B1: a generic lambda in a non-template member function holds the
/// dependent name `t.f`; `h(0)` beside it binds `::h` and, renamed to
/// `h`, would bind `S::h`.
const RV139_LAMBDA_MEMBER: &str = "int h(int) { return 10; }\nnamespace n {\nstruct S { static int f(int) { return 1; } };\nstruct U : S { int u() { auto l = [](auto t) { return t.f(1); }; return l(S()) + h(0); } };\n}\nint w() { return n::U().u(); }\n";

/// B1, the namespace form: `n::f(A)` and `n::f(int)` renamed; `h(0)` in
/// `n::u` would move from `::h(int)` to `n::h(int)`.
const RV139_LAMBDA_NAMESPACE: &str = "int h(int) { return 10; }\nnamespace n {\nstruct A {};\nint f(A) { return 1; }\nint f(int) { return 2; }\nint u() { auto l = [](auto t) { return f(t); }; return l(A()) + h(0); }\n}\nint w() { return n::u(); }\n";

/// B2: `h(0)` in an `if constexpr` branch no instantiation keeps.
const RV139_DISCARDED: &str = "int h(int) { return 10; }\nnamespace n {\nstruct S {\n  static int f(int) { return 1; }\n  template <class T> static int call(T) { if constexpr (sizeof(T) > 100) return h(0); else return T::f(1); }\n};\n}\nint w() { return n::S::call(n::S()); }\n";

/// B2: `h(0)` in a default argument no call uses.
const RV139_DEFAULT_ARGUMENT: &str = "int h(int) { return 10; }\nnamespace n {\nstruct S {\n  static int f(int) { return 1; }\n  template <class T> static int call(T, int k = h(0)) { return T::f(1) + k; }\n};\n}\nint w() { return n::S::call(n::S(), 3); }\n";

/// B2: another observer's preprocessing of the holder: `b.cpp` defines
/// `B_SIDE`, whose `h(0)` only it sees, and instantiates nothing.
fn rv139_other_observer() -> [(&'static str, Vec<u8>); 3] {
    let header = "int h(int) { return 10; }\nnamespace n {\nstruct S {\n  static int f(int) { return 1; }\n  template <class T> static int call(T) {\n#ifdef B_SIDE\n    return h(0) + T::f(1);\n#else\n    return T::f(1);\n#endif\n  }\n};\n}\n";
    [
        ("t.h", header.as_bytes().to_vec()),
        ("a.cpp", b"#include \"t.h\"\nint a() { return n::S::call(n::S()); }\n".to_vec()),
        ("b.cpp", b"#define B_SIDE\n#include \"t.h\"\nint b() { return 0; }\n".to_vec()),
    ]
}

/// The single-file shapes: name, text, target, the holder's display.
const RV139_SHAPES: [(&str, &str, &[&str], &str); 4] = [
    ("rv139-lambda-member", RV139_LAMBDA_MEMBER, &["n", "S", "f"], "n::U::u()"),
    ("rv139-lambda-namespace", RV139_LAMBDA_NAMESPACE, &["n", "f"], "n::u()"),
    ("rv139-discarded", RV139_DISCARDED, &["n", "S", "f"], "call"),
    ("rv139-default-argument", RV139_DEFAULT_ARGUMENT, &["n", "S", "f"], "call"),
];

/// B1 and B2, the single-file shapes: not verified, the holder `changed`,
/// for the rebinding new name.
#[test]
fn wp139_second_review_shapes_are_not_verified() {
    for (name, text, target, holder) in RV139_SHAPES {
        let r = rv139(name, text, target, "h");
        assert!(holder_differs(&r), "{name}: {r:?}");
        assert!(
            r.differences.iter().any(|d| d.starts_with("main.cpp: changed ") && d.contains(holder)),
            "{name}: {r:?}"
        );
        assert!(r.instances.iter().any(|i| i.starts_with("edited ")), "{name}: {r:?}");
    }
}

/// WP-154's twin of [`wp139_second_review_shapes_are_not_verified`]: the
/// holder compared mapped (WP-294), the rebinding still differs and the
/// rename that rebinds nothing verifies.
#[test]
fn wp139_second_review_shapes_are_not_verified_wp154() {
    for (name, text, target, holder) in RV139_SHAPES {
        let r = rv139(name, text, target, "h");
        assert!(r.differences.iter().any(|d| d.contains(holder)), "{name} h: {r:?}");
        let r = rv139(name, text, target, "k");
        assert!(r.refusals.is_empty() && r.differences.is_empty(), "{name} k: {r:?}");
    }
}

/// B1's control: the lambda takes `S`, so `t.f` is not dependent and is
/// edited as any name is. Renamed to `h`, `h(0)` rebinds and `n::U::u()`
/// differs, as it should; renamed to `k`, the run verifies. The shape
/// WP-154 must make of the generic lambda.
#[test]
fn wp139_second_review_control() {
    let text = RV139_LAMBDA_MEMBER.replace("[](auto t)", "[](S t)");
    let r = rv139("rv139-control", &text, &["n", "S", "f"], "h");
    assert!(r.refusals.is_empty() && r.instances.is_empty(), "{r:?}");
    assert!(r.differences.iter().any(|d| d.contains("n::U::u()")), "{r:?}");
    let r = rv139("rv139-control", &text, &["n", "S", "f"], "k");
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
}

/// B2, the other observer, in both orders: `a.cpp` instantiates and the
/// name (in the `#else` branch) is edited; `b.cpp` instantiates nothing,
/// so its `T::f` (in the `B_SIDE` branch) is `unresolved`. For `h`,
/// `b.cpp`'s `call` differs (its `h(0)` binds `S::h`), which no
/// exemption may hide, and `a.cpp`'s does not: the edited name is compared
/// mapped (WP-294). For `k` the run verifies
/// ([`wp139_second_review_other_observer_is_not_verified_wp154`]).
#[test]
fn wp139_second_review_other_observer_is_not_verified() {
    let files = rv139_other_observer();
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    for mains in [["a.cpp", "b.cpp"], ["b.cpp", "a.cpp"]] {
        let n = format!("rv139-other-{}-h", mains[0].trim_end_matches(".cpp"));
        let r = end_to_end(&n, &files, &mains, &["n", "S", "f"], "h", &right);
        assert!(holder_differs(&r), "{n}: {r:?}");
        assert!(r.differences.iter().all(|d| d.starts_with("b.cpp: changed ")), "{n}: {r:?}");
    }
}

/// WP-154's twin of [`wp139_second_review_other_observer_is_not_verified`]:
/// `b.cpp` differs for `h`; `k` verifies.
#[test]
fn wp139_second_review_other_observer_is_not_verified_wp154() {
    let files = rv139_other_observer();
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    for mains in [["a.cpp", "b.cpp"], ["b.cpp", "a.cpp"]] {
        let n = format!("rv139-other-{}-h", mains[0].trim_end_matches(".cpp"));
        let r = end_to_end(&n, &files, &mains, &["n", "S", "f"], "h", &right);
        assert!(r.differences.iter().any(|d| d.starts_with("b.cpp: ")), "{n}: {r:?}");
        let n = format!("rv139-other-{}-k", mains[0].trim_end_matches(".cpp"));
        let r = end_to_end(&n, &files, &mains, &["n", "S", "f"], "k", &right);
        assert!(r.refusals.is_empty() && r.differences.is_empty(), "{n}: {r:?}");
    }
}

// ---------------------------------------------------------------------
// WP-294: the holder of a declared dependent token is compared with the
// name mapped (`spec/digest.md` §8.2): only the name at the token, only
// where every row of its entry binds a subject a rule renames from the
// old name to the new one. The wrong twins below stay not verified.

/// The classes of the WP-294 shapes: `S::f` is renamed to `k`; `V` has
/// an `f` and a `k` of its own, neither renamed.
const WP294_CLASSES: &str = "namespace n {\nstruct S { static int f(int) { return 1; } };\nstruct V { static int f(int) { return 2; } static int k(int) { return 3; } };\n";

/// The new name written at a dependent name the rename did not edit (a
/// discarded `if constexpr` branch, which no instantiation reads, so its
/// entry has no row): not at a declared token, so it is written as
/// spelled and the pattern differs. The right run verifies. Mutant
/// "respell any node named `now` whose rows pass, wherever it is" (no
/// place check): the wrong twin verifies.
#[test]
fn wp294_new_name_beside_the_token_differs() {
    let text = format!(
        "{WP294_CLASSES}template <class T, class U> int call(T, U) {{ if constexpr (sizeof(T) > 100) return U::f(2); else return T::f(1); }}\n}}\nint w() {{ return n::call(n::S(), n::V()); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let target = ["n", "S", "f"];
    let r = end_to_end("wp294-beside", &files, &["main.cpp"], &target, "k", &right);
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    assert_eq!(r.edits.len(), 2, "{r:?}");
    let wrong = |post: &mut Image| edit_back(post, "main.cpp", "U::f(2)", "U::k(2)");
    let r = end_to_end("wp294-beside-wrong", &files, &["main.cpp"], &target, "k", &wrong);
    assert!(r.refusals.is_empty(), "{r:?}");
    assert_eq!(
        r.differences,
        [
            "main.cpp: changed template <class, class> int n::call(type-parameter-0-0, type-parameter-0-1)"
        ],
        "{r:?}"
    );
}

/// Another name written at the token's place (`T::q` for `T::k`, one
/// byte each, so the token stays where it is). `a.cpp` instantiates
/// `call<S>`, so its row binds `S::q`, which no rule renames; `b.cpp`
/// instantiates nothing, so its entry has no row: only the spelling check
/// (the node's name is not the token's `now`) leaves `b.cpp`'s pattern
/// different. With the right post-image `b.cpp`'s entry is covered by
/// `a.cpp`'s rows (the same copy, WP-154 §6.7): verified. Mutants "a node
/// at the token's place is respelled whatever its name" (the spelling
/// check at its call site in `init_respell`): `b.cpp` compares equal; "an
/// entry with no row is not respelled": the right run differs.
#[test]
fn wp294_another_name_at_the_token_differs() {
    let header = "namespace n {\nstruct S { static int f(int) { return 1; } static int q(int) { return 5; } };\ntemplate <class T> int call(T) { return T::f(1); }\n}\n";
    let files: [(&str, &[u8]); 3] = [
        ("t.h", header.as_bytes()),
        ("a.cpp", b"#include \"t.h\"\nint a() { return n::call(n::S()); }\n".as_slice()),
        ("b.cpp", b"#include \"t.h\"\nint b() { return 0; }\n".as_slice()),
    ];
    let target = ["n", "S", "f"];
    let mains = ["a.cpp", "b.cpp"];
    let r = end_to_end("wp294-spelling", &files, &mains, &target, "k", &right);
    assert!(verified(&r), "{r:?}");
    let wrong = |post: &mut Image| edit_back(post, "t.h", "T::k(1)", "T::q(1)");
    let r = end_to_end("wp294-spelling-wrong", &files, &mains, &target, "k", &wrong);
    assert!(r.refusals.is_empty(), "{r:?}");
    assert!(
        r.differences
            .iter()
            .any(|d| d == "b.cpp: changed template <class> int n::call(type-parameter-0-0)"),
        "{r:?}"
    );
}

/// A row of the token's entry binds an entity no rule renames (`V::k`,
/// which was always named `k`): the name is written as spelled and the
/// pattern differs, beside the specialisations that differ. Mutant "no
/// row check": the pattern compares equal. (A wrong post-image here moves
/// no byte before a token, so the tokens stay where they are.)
#[test]
fn wp294_a_row_binding_another_entity_leaves_the_pattern_changed() {
    let text = format!(
        "{WP294_CLASSES}template <class T> int call(T) {{ return T::f(1); }}\n}}\nint w() {{ return n::call(n::S()); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let target = ["n", "S", "f"];
    let r = end_to_end("wp294-row", &files, &["main.cpp"], &target, "k", &right);
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    let wrong =
        |post: &mut Image| edit_back(post, "main.cpp", "n::call(n::S())", "n::call(n::V())");
    let r = end_to_end("wp294-row-wrong", &files, &["main.cpp"], &target, "k", &wrong);
    assert!(
        r.differences
            .iter()
            .any(|d| d == "main.cpp: changed template <class> int n::call(type-parameter-0-0)"),
        "{r:?}"
    );
}

/// Two dependent names of one holder edited, one of which binds, after
/// the edit, an entity no rule renames: each token is decided on its own
/// rows, so the holder differs. Mutant "one answer for every token of
/// the walk (the first's)": the holder compares equal.
#[test]
fn wp294_two_tokens_one_wrong_differs() {
    let text = format!(
        "{WP294_CLASSES}struct W : S {{ static int z(int) {{ return 4; }} }};\ntemplate <class T, class U> int call(T, U) {{ return T::f(1) + U::f(2); }}\n}}\nint w() {{ return n::call(n::S(), n::W()); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let target = ["n", "S", "f"];
    let r = end_to_end("wp294-two", &files, &["main.cpp"], &target, "k", &right);
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    assert_eq!(r.edits.len(), 3, "{r:?}");
    // `W`'s `z` becomes a `k` of its own, and no byte moves, so the tokens
    // stay where they are: `U::k` binds `W::k`, `T::k` still binds `S::k`.
    let wrong = |post: &mut Image| edit_back(post, "main.cpp", "int z(int)", "int k(int)");
    let r = end_to_end("wp294-two-wrong", &files, &["main.cpp"], &target, "k", &wrong);
    assert!(
        r.differences.iter().any(|d| {
            d == "main.cpp: changed template <class, class> int n::call(type-parameter-0-0, type-parameter-0-1)"
        }),
        "{r:?}"
    );
}

/// The mapped name also occurs, unedited, in the holder, binding an
/// entity of its own (`U::k`, `V::k`): only the node at the token is
/// respelled, so the run verifies, and a wrong edit that moves the
/// unedited one differs. Mutant "respell every node named `now` in the
/// holder" (a spelling rule over the holder): the right run differs.
#[test]
fn wp294_mapped_name_also_unedited() {
    let text = format!(
        "{WP294_CLASSES}template <class T, class U> int call(T, U) {{ return T::f(1) + U::k(2); }}\n}}\nint w() {{ return n::call(n::S(), n::V()); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let target = ["n", "S", "f"];
    let r = end_to_end("wp294-also", &files, &["main.cpp"], &target, "k", &right);
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    assert_eq!(r.edits.len(), 2, "{r:?}");
    let wrong = |post: &mut Image| edit_back(post, "main.cpp", "U::k(2)", "U::f(2)");
    let r = end_to_end("wp294-also-wrong", &files, &["main.cpp"], &target, "k", &wrong);
    assert!(!r.differences.is_empty(), "{r:?}");
}

/// The reduced shape of experiment B's findings (`DenseSetImpl`'s two
/// constructors calling `PowerOf2Ceil` unqualified with a dependent
/// argument, one observer per constructor, one observer that calls it
/// directly): verified, nothing exempt.
/// WP-294 first review's shapes (WP-139's second review, §1.2), each a
/// dependent name no observer of the run instantiates: `(name, t.h, the
/// observers' files)`. Renaming `n::f` to `k`.
fn wp294_not_instantiated_shapes(big: bool) -> Vec<(&'static str, Vec<(&'static str, String)>)> {
    const HEAD: &str = "namespace n {\nstruct A {};\nint f(A) { return 1; }\n";
    // The wrongness demonstration: a class whose own `k` the renamed name
    // would find (pre 1, post 9) were the token taken as verified.
    const BIG: &str =
        "namespace q { struct Big : n::A { char pad[200]; }; int k(Big) { return 9; } }\n";
    let arg = if big { "q::Big()" } else { "n::A()" };
    let more = if big { BIG } else { "" };
    vec![
        (
            "if-constexpr",
            vec![
                (
                    "t.h",
                    format!(
                        "{HEAD}template <class T> int call(T t) {{\n  if constexpr (sizeof(T) > 100) \
                         return f(t);\n  else return 0;\n}}\n}}\n"
                    ),
                ),
                (
                    "a.cpp",
                    format!("#include \"t.h\"\n{more}int w() {{ return n::call({arg}); }}\n"),
                ),
            ],
        ),
        (
            "default-argument",
            vec![
                (
                    "t.h",
                    format!(
                        "{HEAD}template <class T> int call(T t, int d = f(T())) {{ return d; }}\n}}\n"
                    ),
                ),
                (
                    "a.cpp",
                    format!(
                        "#include \"t.h\"\n{more}int w() {{ return n::call({arg}{}); }}\n",
                        if big { "" } else { ", 3" }
                    ),
                ),
            ],
        ),
        (
            "ifdef",
            vec![
                (
                    "t.h",
                    format!(
                        "{HEAD}template <class T> int call(T t) {{\n#ifdef B_SIDE\n  return f(t);\n\
                         #else\n  return 0;\n#endif\n}}\n}}\n"
                    ),
                ),
                ("a.cpp", "#include \"t.h\"\nint w() { return n::call(n::A()); }\n".to_owned()),
                (
                    "b.cpp",
                    format!(
                        "#define B_SIDE\n#include \"t.h\"\n{more}int v() {{ return {}; }}\n",
                        if big { "n::call(q::Big())" } else { "0" }
                    ),
                ),
            ],
        ),
    ]
}

/// The shapes above: accepted, the edit written, no unit differs, and the
/// token residue `not_instantiated` in the observer that reads the name
/// (WP-154 §6.7 as ruled). With `q::Big` in the run the name is
/// instantiated and `k` would find `q::k`: the site is refused
/// (`captured_at_instance`). Mutant: the
/// cover check counts an entry with no row as vouched (verified).
#[test]
fn wp294_names_no_observer_instantiates_are_residue() {
    for big in [false, true] {
        for (shape, files) in wp294_not_instantiated_shapes(big) {
            let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_bytes())).collect();
            let mains: Vec<&str> = files
                .iter()
                .map(|(p, _)| *p)
                .filter(|p| p.rsplit('.').next() == Some("cpp"))
                .collect();
            let n = format!("wp294-na-{shape}{}", if big { "-big" } else { "" });
            let r = end_to_end(&n, &files, &mains, &["n", "f"], "k", &right);
            if big {
                assert!(
                    r.refusals.iter().any(|x| x.starts_with("SiteRefused captured_at_instance")),
                    "{n}: {r:?}"
                );
            } else {
                let reader = if shape == "ifdef" { "b.cpp" } else { "a.cpp" };
                assert!(not_instantiated(&r), "{n}: {r:?}");
                assert_eq!(r.not_instantiated, [format!("0 in {reader}")], "{n}: {r:?}");
            }
        }
    }
}

/// Cover across the places a pattern is written (WP-294): `a.cpp`
/// instantiates, `b.cpp` reads the same copy and instantiates nothing, so
/// `b.cpp`'s entry is covered by `a.cpp`'s rows: verified. Each shape's
/// holder is finished at another place of the walk, which records the
/// unit as the home of the name written in it; a place that records none
/// leaves the entry without a home, and it is residue instead.
#[test]
fn wp294_cover_reaches_each_place_a_pattern_is_written() {
    const HEAD: &str = "namespace n {\nstruct A {};\nint f(A) { return 1; }\n";
    for (shape, body, call) in [
        (
            "generic-lambda",
            "template <class T> int call(T t) { auto l = [](auto x) { return f(x); }; return l(t); }\n",
            "n::call(n::A())",
        ),
        (
            "class-member",
            "template <class T> struct H { int g(T t) { return f(t); } };\n",
            "n::H<n::A>().g(n::A())",
        ),
        (
            "member-template",
            "template <class T> struct H { template <class U> int g(U u) { return f(u); } };\n",
            "n::H<int>().g(n::A())",
        ),
        (
            "nested-class",
            "template <class T> struct H { struct I { int g(T t) { return f(t); } }; };\n",
            "typename n::H<n::A>::I().g(n::A())",
        ),
    ] {
        let t = format!("{HEAD}{body}}}\n");
        let a = format!("#include \"t.h\"\nint w() {{ return {call}; }}\n");
        let files: [(&str, &[u8]); 3] = [
            ("t.h", t.as_bytes()),
            ("a.cpp", a.as_bytes()),
            ("b.cpp", b"#include \"t.h\"\nint v() { return 0; }\n"),
        ];
        let n = format!("wp294-cover-{shape}");
        let r = end_to_end(&n, &files, &["a.cpp", "b.cpp"], &["n", "f"], "k", &right);
        assert!(verified(&r), "{n}: {r:?}");
    }
}

// A row that binds an entity whose key a rule gives but which is not
// mapped (WP-294 F1): `::f` is declared and defined only in `dep.h`,
// which the post-image's walk reads as read-only, so no rule applies to
// it there (`spec/verify.md` §2.1 rule 1), although its key (`Root`
// parent, no namespace view) is the one the rule matches. The token is
// not compared mapped: the pattern `call` is `changed`. `dep.h` comes
// after the template, so the definition's lookup finds no `f` and the
// token is the pattern's one difference. Mutant: `renamed_by_rule`
// without its `rule_applies` check (the name is respelled, and the
// pattern compares equal; the specialisation still differs).
#[test]
fn wp294_a_row_binding_a_read_only_entity_leaves_the_pattern_changed() {
    let dep: &[u8] = b"inline int f(A) { return 1; }\n";
    let main: &[u8] = b"struct A {};\ntemplate <class T> int call(T t) { return f(t); }\n\
#include \"dep.h\"\nint w() { return call(A()); }\n";
    let files: [(&str, &[u8]); 2] = [("dep.h", dep), ("main.cpp", main)];
    let r = with_post_read_only(&["dep.h"], || {
        end_to_end("wp294-read-only-row", &files, &["main.cpp"], &["f"], "k", &right)
    });
    assert!(r.refusals.is_empty() && r.exempt == 0, "{r:?}");
    assert!(r.edits.iter().any(|e| e.starts_with("main.cpp:")), "{r:?}");
    assert!(
        r.differences
            .iter()
            .any(|d| d == "main.cpp: changed template <class> int call(type-parameter-0-0)"),
        "{r:?}"
    );
    // The control: every file owned, the token compared mapped.
    let owned = end_to_end("wp294-read-only-row-owned", &files, &["main.cpp"], &["f"], "k", &right);
    assert!(verified(&owned), "{owned:?}");
}

#[test]
fn wp294_dependent_call_in_class_template_constructors_verifies() {
    let math = "namespace llvm {\ninline unsigned long PowerOf2Ceil(unsigned long A) { return A + 1; }\n}\n";
    let set = "#include \"math.h\"\nnamespace llvm { namespace detail {\ntemplate <class V> struct Impl {\n  unsigned n;\n  explicit Impl(unsigned r = 0) : n(r) {}\n  template <class I> Impl(const I &b, const I &e) : Impl(PowerOf2Ceil(e - b)) {}\n  Impl(const V *p, unsigned c) : Impl(PowerOf2Ceil(c + sizeof(*p))) {}\n};\n} }\n";
    let files: [(&str, &[u8]); 5] = [
        ("math.h", math.as_bytes()),
        ("set.h", set.as_bytes()),
        ("a.cpp", b"#include \"set.h\"\nint a() { int v = 1; llvm::detail::Impl<int> s(&v, 3u); return (int)s.n; }\n"),
        ("b.cpp", b"#include \"set.h\"\nint b() { int v[2] = {1, 2}; llvm::detail::Impl<int> s(v + 0, v + 2); return (int)s.n; }\n"),
        ("c.cpp", b"#include \"math.h\"\nint c() { return (int)llvm::PowerOf2Ceil(3); }\n"),
    ];
    for mains in [["a.cpp", "b.cpp", "c.cpp"], ["c.cpp", "b.cpp", "a.cpp"]] {
        let n = format!("wp294-dense-{}", mains[0].trim_end_matches(".cpp"));
        let r = end_to_end(&n, &files, &mains, &["llvm", "PowerOf2Ceil"], "powerOf2CeilX", &right);
        assert!(r.refusals.is_empty() && r.exempt == 0, "{n}: {r:?}");
        assert_eq!(r.edits.len(), 4, "{n}: {r:?}");
        // Each constructor is instantiated in one observer; the other two
        // read the same copy with no row and are covered (WP-154 §6.7).
        assert!(verified(&r), "{n}: {r:?}");
    }
}

/// The default is `dependent: offer` (`spec/edits.md` §3, §9.4), which
/// proposes the dependent edit and records the instance; explicit
/// `dependent: leave` leaves the dependent name `unresolved` (residue
/// `dependent`) with no instance and only edits the member's declaration.
#[test]
fn wp139_default_offers_and_leave_keeps_dependent_name_unresolved() {
    assert_eq!(Dependent::default(), Dependent::Offer);
    let text = format!(
        "{WP139_CLASSES}template <class T> int call(T t) {{ return t.f(); }}\nint u() {{ return call(n::S<int>()); }}\n"
    );
    let files: [(&str, &[u8]); 1] = [("main.cpp", text.as_bytes())];
    let offered = end_to_end_with(
        "wp139-default-offer",
        &files,
        &["main.cpp"],
        &["n", "S", "f"],
        "h",
        Dependent::default(),
        "c++20",
        &right,
    );
    assert!(offered.refusals.is_empty() && offered.exempt == 0, "{offered:?}");
    assert_eq!((offered.edits.len(), offered.unresolved), (2, 0), "{offered:?}");
    assert!(offered.instances.iter().any(|i| i.starts_with("edited ")), "{offered:?}");

    let left = end_to_end_with(
        "wp139-leave",
        &files,
        &["main.cpp"],
        &["n", "S", "f"],
        "h",
        Dependent::Leave,
        "c++20",
        &right,
    );
    assert!(left.refusals.is_empty() && left.exempt == 0, "{left:?}");
    assert_eq!((left.edits.len(), left.unresolved), (1, 1), "{left:?}");
    assert!(left.instances.is_empty(), "{left:?}");
    assert!(left.differences.iter().any(|d| d.contains("call")), "{left:?}");
}

/// The second review's S2 (R2): a row with no entity is no evidence
/// (§9.4). Kiln records one where an instantiation fails
/// (`kiln/spec/ast.md` §18.9.3: "a member the class does not declare"),
/// which makes the unit ill-formed; the worker does not run a rename on
/// such a unit, so the rename is run here directly. `call<n::S<int>>`
/// binds `t.f()` to the subject and `call<n::Z>` fails (`Z` has no `f`):
/// the name is `replace`, not `refuse(mixed_instances)`. The mutation "a
/// row with no entity counted as a non-subject row" refuses it.
#[test]
fn wp139_row_with_no_entity_is_no_evidence() {
    let text = format!(
        "{WP139_CLASSES}namespace n {{ struct Z {{}}; }}\ntemplate <class T> int call(T t) {{ return t.f(); }}\nint u() {{ return call(n::S<int>()) + call(n::Z()); }}\n"
    );
    let at = u64::try_from(text.find("t.f()").unwrap() + 2).unwrap();
    let files = [("main.cpp", text.as_bytes())];
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, "wp139-no-entity", &files).unwrap();
    let root = tree.root().to_str().unwrap().to_owned();
    let obs = tree.observer("main.cpp", "c++20", &[]);
    let case = Case {
        name: "wp139-no-entity".into(),
        dir: PathBuf::new(),
        target: vec![b"n".to_vec(), b"S".to_vec(), b"f".to_vec()],
        kind: TargetKind::Function,
        new_name: b"h".to_vec(),
        args: Vec::new(),
        dependent: Dependent::Offer,
        files: Vec::new(),
    };
    let t = transform(&case, &root);
    let (_, r) = tree
        .parse(&obs, &written_options(), |u| {
            assert!(u.errors() > 0, "`call<n::Z>` is ill-formed");
            let subject = |p: &[u8]| p.to_vec();
            slip_digest::map::with_input(u, &subject, |input| {
                let mut keys = Keys::new(input);
                let sites = slip_kiln::sites::Sites::new(u, &t.ownership);
                slip_refactor::run(&t, request_id(&t), u, &mut keys, &|f| sites.file_ref(f))
                    .map(|e| e.claims.iter().map(|c| (c.lo, c.stance)).collect::<Vec<_>>())
            })
        })
        .unwrap();
    let claims = r.expect("parsed").expect("with_input").expect("run");
    let here: Vec<_> = claims.iter().filter(|(lo, _)| *lo == at).map(|(_, s)| *s).collect();
    assert_eq!(here, [Stance::Replace], "{claims:?}");
}

// ---------------------------------------------------------------------
// WP-147 item 1 (`spec/landed/edits/WP-147.md`, rows R1 and R2): the
// package's end-to-end case through the map phase's rename and reduce,
// on this workspace's volume, which finds a name in any case and keeps
// the spelling it was asked with. Apply's half is
// `crates/slip_cli/tests/stages.rs`
// `s2_1_another_case_of_a_readonly_directory_refused` (it refuses,
// `not_canonical`).

/// Whether the tests below run: through `common::folding_volume`, which
/// panics on the gate's host when the folding root does not fold and says
/// when a test skips.
fn volume_folds(test: &str) -> bool {
    // test-scratch: never written: this use reads the volume capability and discards the root.
    common::folding_volume(test).is_some()
}

/// `n::f` renamed to `h` under a request owning the tree with `dep/`
/// read-only; `f` is declared in `dep/x.h`, which `a.cpp` includes as
/// `include`.
fn rename_of_a_dependency(
    name: &str,
    include: &str,
) -> (case_scratch::Scratch, Tree, case_scratch::Scratch, String, slip_reduce::Reduced) {
    let main = format!("#include \"{include}\"\nvoid g() {{ n::f(); }}\n");
    let files: [(&str, &[u8]); 2] =
        [("dep/x.h", b"namespace n { void f(); }\n"), ("a.cpp", main.as_bytes())];
    let root = std::cell::RefCell::new(String::new());
    let t = |r: &str| {
        r.clone_into(&mut root.borrow_mut());
        Transform {
            kind: TransformKind::Rename,
            ownership: Ownership {
                owned: vec![r.as_bytes().to_vec()],
                readonly: vec![format!("{r}/dep").into_bytes()],
                rebuilt: Vec::new(),
            },
            indivisible: true,
            rename: Some(Rename {
                target: vec![b"n".to_vec(), b"f".to_vec()],
                kind: TargetKind::Function,
                new_name: b"h".to_vec(),
                dependent: Dependent::default(),
                free_in: Vec::new(),
            }),
            batch: Vec::new(),
            script: None,
        }
    };
    let scratch = case_scratch::Scratch::from_root(common::folding_root, name).unwrap();
    let (tree, t, shards) = map_shards_in(&scratch, name, &files, &["a.cpp"], "c++20", &t);
    let (reduce_scratch, r) = reduced(name, &t, shards);
    (scratch, tree, reduce_scratch, root.into_inner(), r)
}

/// The edit set's files under `<root>/dep`, in any case (on this volume,
/// files the request makes read-only).
fn read_only_edited(root: &str, r: &slip_reduce::Reduced) -> Vec<String> {
    let dep = format!("{root}/dep/");
    let set = &r.edits;
    set.edits
        .iter()
        .map(|e| String::from_utf8_lossy(&set.files[e.file as usize].path).into_owned())
        .filter(|p| p.len() > dep.len() && p[..dep.len()].eq_ignore_ascii_case(&dep))
        .collect()
}

/// `spec/edits.md` §2.1, §9.5 (the control): `f` is declared in a file the
/// request makes read-only, and no edit of the edit set is in one.
#[test]
fn s2_1_rename_of_a_dependency_by_its_spelling() {
    if !volume_folds("s2_1_rename_of_a_dependency_by_its_spelling") {
        return;
    }
    let (_map_scratch, _tree, _reduce_scratch, root, r) =
        rename_of_a_dependency("one-spelling-dep", "dep/x.h");
    assert_eq!(read_only_edited(&root, &r), Vec::<String>::new(), "{:?}", r.edits.refusals);
}

/// `spec/edits.md` §2.1 (row R1): the same with `#include "Dep/x.h"`. Before WP-147
/// the rename claims `f` in `<root>/Dep/x.h` as owned (its real path is
/// not under `<root>/dep`), reduce accepts the edit set, and it edits the
/// dependency's header; only apply refuses it (`not_canonical`).
#[test]
fn s2_1_rename_of_a_dependency_through_another_case() {
    if !volume_folds("s2_1_rename_of_a_dependency_through_another_case") {
        return;
    }
    let (_map_scratch, _tree, _reduce_scratch, root, r) =
        rename_of_a_dependency("one-spelling-dep-case", "Dep/x.h");
    assert_eq!(read_only_edited(&root, &r), Vec::<String>::new(), "{:?}", r.edits.state);
}

/// `spec/edits.md` §5.1 (row R2): one owned header reached by two
/// observers under two spellings is one file of the edit set. Before WP-147 it was
/// two (`<root>/h.h` and `<root>/H.h`, the same edits in each): reduce
/// compares bytes, so the two are never checked against each other, the
/// overlay holds one file twice (Kiln refuses such an overlay: two
/// entries of one file), and apply refuses the second spelling.
#[test]
fn s5_1_one_header_under_two_spellings_is_one_file_of_the_edit_set() {
    if !volume_folds("s5_1_one_header_under_two_spellings_is_one_file_of_the_edit_set") {
        return;
    }
    let files: [(&str, &[u8]); 3] = [
        ("h.h", b"namespace n { void f(); }\n"),
        ("a.cpp", b"#include \"h.h\"\nvoid ga() { n::f(); }\n"),
        ("b.cpp", b"#include \"H.h\"\nvoid gb() { n::f(); }\n"),
    ];
    let t = |r: &str| Transform {
        kind: TransformKind::Rename,
        ownership: Ownership {
            owned: vec![r.as_bytes().to_vec()],
            readonly: Vec::new(),
            rebuilt: Vec::new(),
        },
        indivisible: true,
        rename: Some(Rename {
            target: vec![b"n".to_vec(), b"f".to_vec()],
            kind: TargetKind::Function,
            new_name: b"h".to_vec(),
            dependent: Dependent::default(),
            free_in: Vec::new(),
        }),
        batch: Vec::new(),
        script: None,
    };
    let name = "one-spelling-two";
    let scratch = case_scratch::Scratch::from_root(common::folding_root, name).unwrap();
    let (_tree, t, shards) =
        map_shards_in(&scratch, name, &files, &["a.cpp", "b.cpp"], "c++20", &t);
    let (_reduce_scratch, r) = reduced(name, &t, shards);
    let files: Vec<String> =
        r.edits.files.iter().map(|f| String::from_utf8_lossy(&f.path).into_owned()).collect();
    let headers: Vec<&String> =
        files.iter().filter(|p| p.to_ascii_lowercase().ends_with("/h.h")).collect();
    assert_eq!(headers.len(), 1, "one name for the header: {files:?}");
}

// ---------------------------------------------------------------------
// WP-149: every Kiln written-reference role decided against §9,
// end-to-end tests per applicable row (Function & Variable), and
// explicit refusals naming the role and place for unserved roles.

/// Asserts that `wrong` (leaving a renamed name behind) either fails to
/// compile or produces a digest difference (never `verified`).
fn assert_not_verified(
    name: &str,
    files: &[(&str, &[u8])],
    target: &[&str],
    kind: TargetKind,
    new: &str,
    wrong: &(dyn Fn(&mut Image) + std::panic::RefUnwindSafe),
) {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        end_to_end_kind(
            name,
            files,
            &["main.cpp"],
            target,
            kind,
            new,
            Dependent::Leave,
            "c++20",
            wrong,
        )
    }));
    match res {
        Err(_) => {}
        Ok(r) => assert!(
            !r.refusals.is_empty() || !r.differences.is_empty(),
            "{name}: leaving the name behind must not verify: {r:?}"
        ),
    }
}

/// `spec/edits.md` §9.3 (`Role::Expr`, WP-149): id-expressions for Function
/// and Variable targets are edited and verified by the digest; leaving one
/// behind fails verification.
#[test]
fn wp149_role_expr_end_to_end() {
    let fn_src: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n { int f(int x) { return x + 1; } }\nint u() { int (*p)(int) = &n::f; return n::f(1) + p(2); }\n",
    )];
    let r = end_to_end_kind(
        "wp149-expr-fn",
        &fn_src,
        &["main.cpp"],
        &["n", "f"],
        TargetKind::Function,
        "g",
        Dependent::Leave,
        "c++20",
        &right,
    );
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    assert_not_verified(
        "wp149-expr-fn-wrong",
        &fn_src,
        &["n", "f"],
        TargetKind::Function,
        "g",
        &|post| {
            edit_back(post, "main.cpp", "n::g(1)", "n::f(1)");
        },
    );

    let var_src: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n { int v = 7; }\nint u() { int* p = &n::v; return n::v + *p; }\n",
    )];
    let r = end_to_end_kind(
        "wp149-expr-var",
        &var_src,
        &["main.cpp"],
        &["n", "v"],
        TargetKind::Variable,
        "w",
        Dependent::Leave,
        "c++20",
        &right,
    );
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    assert_not_verified(
        "wp149-expr-var-wrong",
        &var_src,
        &["n", "v"],
        TargetKind::Variable,
        "w",
        &|post| {
            edit_back(post, "main.cpp", "return n::w", "return n::v");
        },
    );
}

/// `spec/edits.md` §9.3 (`Role::Member`, WP-149): member access for member
/// functions and static data members is edited and verified by the digest.
#[test]
fn wp149_role_member_end_to_end() {
    let fn_src: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n { struct S { int f() { return 1; } }; }\nint u(n::S* p) { n::S s; return s.f() + p->f(); }\n",
    )];
    let r = end_to_end_kind(
        "wp149-member-fn",
        &fn_src,
        &["main.cpp"],
        &["n", "S", "f"],
        TargetKind::Function,
        "g",
        Dependent::Leave,
        "c++20",
        &right,
    );
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    assert_not_verified(
        "wp149-member-fn-wrong",
        &fn_src,
        &["n", "S", "f"],
        TargetKind::Function,
        "g",
        &|post| edit_back(post, "main.cpp", "s.g()", "s.f()"),
    );

    let var_src: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n { struct S { static inline int v = 3; }; }\nint u(n::S* p) { n::S s; return s.v + p->v; }\n",
    )];
    let r = end_to_end_kind(
        "wp149-member-var",
        &var_src,
        &["main.cpp"],
        &["n", "S", "v"],
        TargetKind::Variable,
        "w",
        Dependent::Leave,
        "c++20",
        &right,
    );
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    assert_not_verified(
        "wp149-member-var-wrong",
        &var_src,
        &["n", "S", "v"],
        TargetKind::Variable,
        "w",
        &|post| edit_back(post, "main.cpp", "s.w", "s.v"),
    );
}

/// `spec/edits.md` §9.3 (`Role::Template`, WP-149): template-ids for
/// function templates and variable templates (including `a.template f<int>()`,
/// which Kiln records with `Role::Template`, and `n::f<int>(1)` / `n::v<int>`)
/// are edited and verified.
#[test]
fn wp149_role_template_end_to_end() {
    let fn_src: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n { struct S { template <class T> T f(T x) { return x; } }; }\nint u() { n::S s; return s.template f<int>(1); }\n",
    )];
    let r = end_to_end_kind(
        "wp149-tmpl-fn",
        &fn_src,
        &["main.cpp"],
        &["n", "S", "f"],
        TargetKind::Function,
        "g",
        Dependent::Leave,
        "c++20",
        &right,
    );
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    assert_not_verified(
        "wp149-tmpl-fn-wrong",
        &fn_src,
        &["n", "S", "f"],
        TargetKind::Function,
        "g",
        &|post| edit_back(post, "main.cpp", "s.template g<int>(1)", "s.template f<int>(1)"),
    );

    let var_src: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n { template <class T> T v = T(5); }\nint u() { return n::v<int>; }\n",
    )];
    let r = end_to_end_kind(
        "wp149-tmpl-var",
        &var_src,
        &["main.cpp"],
        &["n", "v"],
        TargetKind::Variable,
        "w",
        Dependent::Leave,
        "c++20",
        &right,
    );
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    assert_not_verified(
        "wp149-tmpl-var-wrong",
        &var_src,
        &["n", "v"],
        TargetKind::Variable,
        "w",
        &|post| edit_back(post, "main.cpp", "n::w<int>", "n::v<int>"),
    );
}

/// `spec/edits.md` §9.2, §9.3 (`Role::UsingDecl`, WP-149): using-declarators
/// for Function and Variable targets are edited and their shadows follow;
/// leaving the declarator behind fails verification.
#[test]
fn wp149_role_using_decl_end_to_end() {
    let fn_src: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace a { int f(int x) { return x; } }\nnamespace b { using a::f; int u() { return f(1); } }\n",
    )];
    let r = end_to_end_kind(
        "wp149-using-fn",
        &fn_src,
        &["main.cpp"],
        &["a", "f"],
        TargetKind::Function,
        "g",
        Dependent::Leave,
        "c++20",
        &right,
    );
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    assert_not_verified(
        "wp149-using-fn-wrong",
        &fn_src,
        &["a", "f"],
        TargetKind::Function,
        "g",
        &|post| edit_back(post, "main.cpp", "using a::g;", "using a::f;"),
    );

    let var_src: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace a { int v = 9; }\nnamespace b { using a::v; int u() { return v; } }\n",
    )];
    let r = end_to_end_kind(
        "wp149-using-var",
        &var_src,
        &["main.cpp"],
        &["a", "v"],
        TargetKind::Variable,
        "w",
        Dependent::Leave,
        "c++20",
        &right,
    );
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    assert_not_verified(
        "wp149-using-var-wrong",
        &var_src,
        &["a", "v"],
        TargetKind::Variable,
        "w",
        &|post| edit_back(post, "main.cpp", "using a::w;", "using a::v;"),
    );
}

/// `spec/edits.md` §9.3 (`Role::Elaborated`, WP-149): friend function
/// declarations (unqualified redeclaration, qualified function, qualified
/// member function, non-dependent friend template specialisation, and friend
/// of a member of every specialisation of a class template) are edited and
/// verified end to end by the digest.
#[test]
fn wp149_role_elaborated_end_to_end() {
    struct Row<'a> {
        name: &'a str,
        src: &'a [u8],
        target: &'a [&'a str],
        from_post: &'a str,
        to_old: &'a str,
    }
    let cases = [
        Row {
            name: "wp149-elab-unqual-friend",
            src: b"namespace n { int f(int x); class C { int p = 1; friend int f(int); }; int f(int x) { C c; return c.p + x; } }\n",
            target: &["n", "f"],
            from_post: "friend int g(int);",
            to_old: "friend int f(int);",
        },
        Row {
            name: "wp149-elab-qual-friend",
            src: b"namespace n { class C; int f(const C&); }\nnamespace n { class C { int p = 2; friend int n::f(const C&); }; int f(const C& c) { return c.p; } }\n",
            target: &["n", "f"],
            from_post: "friend int n::g(const C&);",
            to_old: "friend int n::f(const C&);",
        },
        Row {
            name: "wp149-elab-qual-member-friend",
            src: b"namespace n { class X; struct B { int f(const X&); }; class X { int p = 3; friend int n::B::f(const X&); }; int B::f(const X& x) { return x.p; } }\n",
            target: &["n", "B", "f"],
            from_post: "friend int n::B::g(const X&);",
            to_old: "friend int n::B::f(const X&);",
        },
        Row {
            name: "wp149-elab-friend-tmpl-spec",
            src: b"namespace n { template <class T> int f(T x) { return (int)x; } class B { friend int f<>(int); friend int f<long>(long); }; }\nint u() { return n::f(1) + n::f(2L); }\n",
            target: &["n", "f"],
            from_post: "friend int g<>(int);",
            to_old: "friend int f<>(int);",
        },
        Row {
            name: "wp149-elab-friend-dep-member",
            src: b"namespace n { template <class T> struct S { int f(T&); }; }\nclass X { int p = 4; template <class T> friend int n::S<T>::f(T&); };\ntemplate <class T> int n::S<T>::f(T& t) { return t.p; }\nint u() { X x; n::S<X> s; return s.f(x); }\n",
            target: &["n", "S", "f"],
            from_post: "friend int n::S<T>::g(T&);",
            to_old: "friend int n::S<T>::f(T&);",
        },
    ];
    for row in cases {
        let files: [(&str, &[u8]); 1] = [("main.cpp", row.src)];
        let r = end_to_end_kind(
            row.name,
            &files,
            &["main.cpp"],
            row.target,
            TargetKind::Function,
            "g",
            Dependent::Leave,
            "c++20",
            &right,
        );
        assert!(r.refusals.is_empty() && r.differences.is_empty(), "{}: {r:?}", row.name);
        assert_not_verified(
            &format!("{}-wrong", row.name),
            &files,
            row.target,
            TargetKind::Function,
            "g",
            &|post| edit_back(post, "main.cpp", row.from_post, row.to_old),
        );
    }
    check_elaborated_friend_spelling_holds();
}

struct FriendInTemplateRow<'a> {
    name: &'a str,
    src: &'a [u8],
    target: &'a [&'a str],
    want_post_substr: &'a str,
    /// Negative control (WP-126 FR1 SF3): a sibling source containing another
    /// template or member `h` with the same signature; after renaming `target`
    /// to `g`, replacing `wrong_from` with `wrong_to` in the post-image leaves
    /// a valid C++ program (0 parse errors) whose friend names `h` instead of
    /// `g`, which digest verification must reject with non-empty differences.
    neg_src: &'a [u8],
    wrong_from: &'a str,
    wrong_to: &'a str,
}

fn check_elaborated_friend_in_class_template_row(row: &FriendInTemplateRow<'_>) {
    let files: [(&str, &[u8]); 1] = [("main.cpp", row.src)];
    // 1) Check the edit set and post-image text directly.
    let req = |root: &str| {
        let c = Case {
            name: row.name.into(),
            dir: PathBuf::new(),
            target: row.target.iter().map(|c| c.as_bytes().to_vec()).collect(),
            kind: TargetKind::Function,
            new_name: b"g".to_vec(),
            args: Vec::new(),
            dependent: Dependent::Leave,
            files: Vec::new(),
        };
        transform(&c, root)
    };
    let (_map_scratch, _tree, t, shards) =
        map_shards(row.name, &files, &["main.cpp"], "c++20", &req);
    let (_reduce_scratch, red) = reduced(row.name, &t, shards);
    assert_eq!(
        red.edits.state,
        slip_model::editset::SetState::Accepted,
        "{}: edit set should be accepted: {:?}",
        row.name,
        red.edits.refusals
    );
    let post = applied(row.name, &red.edits, &files);
    let post_src = String::from_utf8_lossy(&post[0].1);
    assert!(
        post_src.contains(row.want_post_substr),
        "{}: expected {:?} in post-image:\n{post_src}",
        row.name,
        row.want_post_substr
    );

    // 2) End-to-end verification parses both pre and post with 0 errors and
    //    verifies cleanly with no differences and no indeterminate units
    //    (WP-126 reads `Ast::friend_form`, closing WP-149's S1 known mismatch).
    let r = end_to_end_kind(
        row.name,
        &files,
        &["main.cpp"],
        row.target,
        TargetKind::Function,
        "g",
        Dependent::Leave,
        "c++20",
        &right,
    );
    assert!(r.refusals.is_empty(), "{}: {:?}", row.name, r.refusals);
    assert!(
        r.differences.is_empty(),
        "{}: expected verified with no differences, got {:?}",
        row.name,
        r.differences
    );

    // 3) Confirm the pre-image has no indeterminate units.
    assert_no_friend_name_indeterminate_causes(row.name, &files);

    // 4) Negative control (SF3): editing the post-image friend to name another
    //    existing template/member (`h`) parses cleanly with 0 errors and MUST
    //    fail verification with non-empty digest differences.
    let neg_files: [(&str, &[u8]); 1] = [("main.cpp", row.neg_src)];
    let wrong_r = end_to_end_kind(
        &format!("{}-wrong-target", row.name),
        &neg_files,
        &["main.cpp"],
        row.target,
        TargetKind::Function,
        "g",
        Dependent::Leave,
        "c++20",
        &|post| edit_back(post, "main.cpp", row.wrong_from, row.wrong_to),
    );
    assert!(
        wrong_r.refusals.is_empty(),
        "{}-wrong-target: unexpected refusals: {:?}",
        row.name,
        wrong_r.refusals
    );
    assert!(
        !wrong_r.differences.is_empty(),
        "{}-wrong-target: redirecting friend to another target must fail verification with differences",
        row.name
    );
}

fn assert_no_friend_name_indeterminate_causes(name: &str, files: &[(&str, &[u8])]) {
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, &format!("{name}-cause"), files).unwrap();
    let root = tree.root().to_str().unwrap().to_owned();
    let obs = tree.observer("main.cpp", "c++20", &[]);
    let (_, pre_causes) = tree
        .parse(&obs, &written_options(), |u| {
            assert_eq!(u.errors(), 0, "{name}: pre-image has errors");
            let prefix = format!("{root}/");
            let subject = |p: &[u8]| p.strip_prefix(prefix.as_bytes()).unwrap_or(p).to_vec();
            slip_digest::map::with_input(u, &subject, |input| {
                let none = RuleTable::new(Vec::new()).unwrap();
                let out = slip_digest::digest(
                    input,
                    &slip_digest::Options {
                        rules: &none,
                        read_only: slip_digest::ReadOnly::NO_FILE,
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: slip_digest::Detail::All,
                        names: true,
                        rule_use: false,
                        reach_net: false,
                        tokens: &[],
                        owned_lists: false,
                        symbols: None,
                    },
                );
                out.causes
            })
            .unwrap()
        })
        .unwrap();
    let pre_causes = pre_causes.unwrap();
    assert!(
        pre_causes.is_empty(),
        "{name}: expected no indeterminate units after WP-126, got {pre_causes:?}"
    );
}

/// WP-149 Fix round 1 (S1), closed by WP-126: `Role::Elaborated` friends
/// declared inside a **class template** produce the right edit, compile
/// cleanly, and verify cleanly with zero indeterminate units now that
/// `own_spelling::friend_name` reads `Ast::friend_form`.
#[test]
fn wp149_elaborated_friend_in_class_template_verifies() {
    let rows = [
        FriendInTemplateRow {
            name: "wp149-s1a-empty-args",
            src: b"namespace n { template <class T> int f(T x) { return (int)x; } template <class U> class B { int p = 0; friend int f<>(int); }; } int u() { n::B<char> b; return n::f(1); }\n",
            target: &["n", "f"],
            want_post_substr: "friend int g<>(int);",
            neg_src: b"namespace n { template <class T> int f(T x) { return (int)x; } template <class T> int h(T x) { return (int)x; } template <class U> class B { int p = 0; friend int f<>(int); }; } int u() { n::B<char> b; return n::f(1); }\n",
            wrong_from: "friend int g<>(int);",
            wrong_to: "friend int h<>(int);",
        },
        FriendInTemplateRow {
            name: "wp149-s1a-explicit-arg",
            src: b"namespace n { template <class T> int f(T x) { return (int)x; } template <class U> class B { int p = 0; friend int f<int>(int); }; } int u() { n::B<char> b; return n::f(1); }\n",
            target: &["n", "f"],
            want_post_substr: "friend int g<int>(int);",
            neg_src: b"namespace n { template <class T> int f(T x) { return (int)x; } template <class T> int h(T x) { return (int)x; } template <class U> class B { int p = 0; friend int f<int>(int); }; } int u() { n::B<char> b; return n::f(1); }\n",
            wrong_from: "friend int g<int>(int);",
            wrong_to: "friend int h<int>(int);",
        },
        FriendInTemplateRow {
            name: "wp149-s1b-dep-member",
            src: b"namespace n { template <class T> struct S { int f(T&); }; } template <class V> class X { int p = 4; template <class T> friend int n::S<T>::f(T&); }; template <class T> int n::S<T>::f(T& t) { return t.p; } int u() { X<int> x; n::S<X<int>> s; return s.f(x); }\n",
            target: &["n", "S", "f"],
            want_post_substr: "template <class T> friend int n::S<T>::g(T&);",
            neg_src: b"namespace n { template <class T> struct S { int f(T&); int h(T&); }; } template <class V> class X { public: int p = 4; template <class T> friend int n::S<T>::f(T&); }; template <class T> int n::S<T>::f(T& t) { return t.p; } int u() { X<int> x; n::S<X<int>> s; return s.f(x); }\n",
            wrong_from: "template <class T> friend int n::S<T>::g(T&);",
            wrong_to: "template <class T> friend int n::S<T>::h(T&);",
        },
        FriendInTemplateRow {
            name: "wp149-s1c-member-friend",
            src: b"namespace n { class X; struct B { int f(const X&); }; template <class T> class Y { int p = 3; friend int B::f(const X&); }; class X { int p = 3; friend int n::B::f(const X&); }; int B::f(const X& x) { Y<int> y; return x.p; } } int u() { n::B b; n::X* x = nullptr; return x ? b.f(*x) : 0; }\n",
            target: &["n", "B", "f"],
            want_post_substr: "friend int B::g(const X&);",
            neg_src: b"namespace n { class X; struct B { int f(const X&); int h(const X&); }; template <class T> class Y { int p = 3; friend int B::f(const X&); }; class X { int p = 3; friend int n::B::f(const X&); }; int B::f(const X& x) { Y<int> y; return x.p; } } int u() { n::B b; n::X* x = nullptr; return x ? b.f(*x) : 0; }\n",
            wrong_from: "friend int B::g(const X&);",
            wrong_to: "friend int B::h(const X&);",
        },
    ];
    for row in &rows {
        check_elaborated_friend_in_class_template_row(row);
    }
}

/// Trusted-base spelled-entity check (`spec/verify.md` §10) holds on the
/// `Role::Elaborated` spelled piece emitted for `template <class T> friend
/// int n::S<T>::f(T&);`.
fn check_elaborated_friend_spelling_holds() {
    let dep_src = b"namespace n { template <class T> struct S { int f(T&); }; }\nclass X { int p = 4; template <class T> friend int n::S<T>::f(T&); };\ntemplate <class T> int n::S<T>::f(T& t) { return t.p; }\n";
    let files: [(&str, &[u8]); 1] = [("main.cpp", dep_src)];
    let req = |root: &str| {
        let c = Case {
            name: "wp149-elab-spell".into(),
            dir: PathBuf::new(),
            target: vec![b"n".to_vec(), b"S".to_vec(), b"f".to_vec()],
            kind: TargetKind::Function,
            new_name: b"g".to_vec(),
            args: Vec::new(),
            dependent: Dependent::Leave,
            files: Vec::new(),
        };
        transform(&c, root)
    };
    let (_map_scratch, _tree, t, shards) =
        map_shards("wp149-elab-spell", &files, &["main.cpp"], "c++20", &req);
    let (_reduce_scratch, red) = reduced("wp149-elab-spell", &t, shards);
    let set = &red.edits;
    assert_eq!(set.state, slip_model::editset::SetState::Accepted);
    let spelled: Vec<_> = set
        .edits
        .iter()
        .filter_map(|e| match e.pieces.as_slice() {
            [Piece::Spelled { key, .. }] => Some((e.lo, e.hi, *key)),
            _ => None,
        })
        .collect();
    assert_eq!(spelled.len(), 1, "one spelled piece for the friend: {spelled:?}");
    let post = applied("wp149-elab-spell", set, &files);
    let rules: Vec<_> = set.subjects.iter().filter_map(|s| s.rule.clone()).collect();
    let table = RuleTable::new(rules).unwrap();
    let post_refs: Vec<(&str, &[u8])> =
        post.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, "wp149-elab-spell-post", &post_refs).unwrap();
    let root = tree.root().to_str().unwrap().to_owned();
    let obs = tree.observer("main.cpp", "c++20", &[]);
    let (_, r) = tree
        .parse(&obs, &written_options(), |u| {
            assert_eq!(u.errors(), 0);
            let prefix = format!("{root}/");
            let subject = |p: &[u8]| p.strip_prefix(prefix.as_bytes()).unwrap_or(p).to_vec();
            slip_digest::map::with_input(u, &subject, |input| {
                let obs = vec![slip_digest::spelling::Obligation {
                    file: b"main.cpp".to_vec(),
                    lo: u32::try_from(spelled[0].0).unwrap(),
                    hi: u32::try_from(spelled[0].1).unwrap(),
                    key: spelled[0].2,
                }];
                slip_digest::spelling::check_spellings(
                    u,
                    input,
                    &table,
                    slip_digest::ReadOnly::NO_FILE,
                    &[],
                    &[],
                    &[],
                    &obs,
                )
            })
            .unwrap()
        })
        .unwrap();
    assert_eq!(r.unwrap(), [slip_digest::spelling::Spelling::Holds]);
}

/// `spec/edits.md` §9.3 (`Role::SpecTarget`, WP-149): explicit
/// specialisations and explicit instantiations of function templates,
/// variable templates, and class template members (function and static data
/// member) are edited with no `unreachable` flag and verify end to end.
#[test]
fn wp149_role_spec_target_end_to_end() {
    struct Row<'a> {
        name: &'a str,
        src: &'a [u8],
        target: &'a [&'a str],
        kind: TargetKind,
        new: &'a str,
        from_post: &'a str,
        to_old: &'a str,
    }
    let cases = [
        Row {
            name: "wp149-spec-fn-tmpl",
            src: b"namespace n { template <class T> T f(T x) { return x; } }\ntemplate <> int n::f<int>(int x) { return x + 1; }\nextern template long n::f<long>(long);\ntemplate long n::f<long>(long);\nint u() { return n::f(1) + (int)n::f(2L); }\n",
            target: &["n", "f"],
            kind: TargetKind::Function,
            new: "g",
            from_post: "template long n::g<long>(long);",
            to_old: "template long n::f<long>(long);",
        },
        Row {
            name: "wp149-spec-var-tmpl",
            src: b"namespace n { template <class T> T v = T(1); }\ntemplate <> int n::v<int> = 2;\ntemplate long n::v<long>;\nint u() { return n::v<int> + (int)n::v<long>; }\n",
            target: &["n", "v"],
            kind: TargetKind::Variable,
            new: "w",
            from_post: "template long n::w<long>;",
            to_old: "template long n::v<long>;",
        },
        Row {
            name: "wp149-spec-member-fn",
            src: b"namespace n { template <class T> struct S { int f() { return 1; } };\ntemplate int S<long>::f();\nextern template int S<char>::f(); }\nint u() { n::S<long> s; return s.f(); }\n",
            target: &["n", "S", "f"],
            kind: TargetKind::Function,
            new: "g",
            from_post: "template int S<long>::g();",
            to_old: "template int S<long>::f();",
        },
        Row {
            name: "wp149-spec-member-var",
            src: b"namespace n { template <class T> struct S { static T v; };\ntemplate <class T> T S<T>::v = T(3);\ntemplate int S<int>::v; }\nint u() { return n::S<int>::v; }\n",
            target: &["n", "S", "v"],
            kind: TargetKind::Variable,
            new: "w",
            from_post: "template int S<int>::w;",
            to_old: "template int S<int>::v;",
        },
    ];
    for row in cases {
        let files: [(&str, &[u8]); 1] = [("main.cpp", row.src)];
        let r = end_to_end_kind(
            row.name,
            &files,
            &["main.cpp"],
            row.target,
            row.kind,
            row.new,
            Dependent::Leave,
            "c++20",
            &right,
        );
        assert!(r.refusals.is_empty() && r.differences.is_empty(), "{}: {r:?}", row.name);
        assert_not_verified(
            &format!("{}-wrong", row.name),
            &files,
            row.target,
            row.kind,
            row.new,
            &|post| {
                edit_back(post, "main.cpp", row.from_post, row.to_old);
            },
        );
    }
}

/// `spec/edits.md` §9.3 (`Role::Redecl`, WP-149): out-of-line qualified
/// definitions and redeclarations of functions and variables are edited and
/// verified end to end by the digest.
#[test]
fn wp149_role_redecl_end_to_end() {
    let fn_src: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n { struct S { int f(); }; }\nint n::S::f() { return 5; }\nint u() { n::S s; return s.f(); }\n",
    )];
    let r = end_to_end_kind(
        "wp149-redecl-fn",
        &fn_src,
        &["main.cpp"],
        &["n", "S", "f"],
        TargetKind::Function,
        "g",
        Dependent::Leave,
        "c++20",
        &right,
    );
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    assert_not_verified(
        "wp149-redecl-fn-wrong",
        &fn_src,
        &["n", "S", "f"],
        TargetKind::Function,
        "g",
        &|post| edit_back(post, "main.cpp", "int n::S::g()", "int n::S::f()"),
    );

    let var_src: [(&str, &[u8]); 1] = [(
        "main.cpp",
        b"namespace n { struct S { static int v; }; }\nint n::S::v = 6;\nint u() { return n::S::v; }\n",
    )];
    let r = end_to_end_kind(
        "wp149-redecl-var",
        &var_src,
        &["main.cpp"],
        &["n", "S", "v"],
        TargetKind::Variable,
        "w",
        Dependent::Leave,
        "c++20",
        &right,
    );
    assert!(r.refusals.is_empty() && r.differences.is_empty(), "{r:?}");
    assert_not_verified(
        "wp149-redecl-var-wrong",
        &var_src,
        &["n", "S", "v"],
        TargetKind::Variable,
        "w",
        &|post| edit_back(post, "main.cpp", "int n::S::w = 6;", "int n::S::v = 6;"),
    );
}

/// `spec/edits.md` §4.2, §9.3 (WP-149): non-subject names in stage-3 roles
/// (designator, `offsetof`, using-directive, namespace alias, concept,
/// elaborated class) are claimed `keep` and left untouched while the
/// target function is renamed. The concept's satisfaction also compares
/// equal under the rename (Kiln WP-4483 and Slip WP-313).
#[test]
fn wp149_non_subject_stage3_roles_kept() {
    let src = b"\
namespace n { int f() { return 1; } }
struct S { int f; };
namespace other { namespace f { int x = 2; } }
namespace use_ns { using namespace other::f; namespace a = other::f; }
namespace cns { template <class T> concept f = true; template <f T> int k(T) { return 0; } }
int u() {
  S s{.f = 3};
  int o = __builtin_offsetof(S, f);
  return n::f() + s.f + o + use_ns::a::x + cns::k(1);
}
";
    let files: [(&str, &[u8]); 1] = [("main.cpp", src)];
    let r = end_to_end_kind(
        "wp149-stage3-kept",
        &files,
        &["main.cpp"],
        &["n", "f"],
        TargetKind::Function,
        "g",
        Dependent::Leave,
        "c++20",
        &right,
    );
    assert!(r.refusals.is_empty(), "{r:?}");
    assert_eq!(r.edits, ["main.cpp:18", "main.cpp:343"], "{r:?}");
    assert!(r.differences.is_empty(), "{r:?}");
    // Every non-subject `f` (designator `.f`, `offsetof(S, f)`, `using
    // namespace other::f`, `namespace a = other::f`, `concept f`, `<f T>`,
    // `struct S { int f; }`, `s.f`, `namespace f`) is claimed `keep`.
    assert!(r.kept >= 9, "expected stage-3 non-subject keeps, got {}", r.kept);
}

struct UnservedRoleCase {
    tag: &'static str,
    src: &'static str,
    target: &'static [&'static str],
    kind: TargetKind,
    want_role: &'static str,
    needle: &'static str,
}

const UNSERVED_ROLE_CASES: &[UnservedRoleCase] = &[
    UnservedRoleCase {
        tag: "designator-agg",
        src: "struct S { int f; };\nS s{.f = 1};\n",
        target: &["S", "f"],
        kind: TargetKind::Variable,
        want_role: "designator",
        needle: ".f = 1",
    },
    UnservedRoleCase {
        tag: "designator-offsetof",
        src: "struct S { int f; };\nint o = __builtin_offsetof(S, f);\n",
        target: &["S", "f"],
        kind: TargetKind::Variable,
        want_role: "designator",
        needle: "S, f)",
    },
    UnservedRoleCase {
        tag: "type",
        src: "namespace n { struct f {}; }\nn::f x;\n",
        target: &["n", "f"],
        kind: TargetKind::Any,
        want_role: "type",
        needle: "n::f x",
    },
    UnservedRoleCase {
        tag: "nns",
        src: "namespace n { struct f { static inline int x = 1; }; }\nint u = n::f::x;\n",
        target: &["n", "f"],
        kind: TargetKind::Any,
        want_role: "nns",
        needle: "n::f::x",
    },
    UnservedRoleCase {
        tag: "base",
        src: "namespace n { struct f {}; }\nstruct D : n::f {};\n",
        target: &["n", "f"],
        kind: TargetKind::Any,
        want_role: "base",
        needle: ": n::f {}",
    },
    UnservedRoleCase {
        tag: "mem-init",
        src: "struct S { int f; S() : f(1) {} };\n",
        target: &["S", "f"],
        kind: TargetKind::Variable,
        want_role: "mem-init",
        needle: ": f(1)",
    },
    UnservedRoleCase {
        tag: "using-directive",
        src: "namespace n { namespace f { int x = 1; } }\nusing namespace n::f;\n",
        target: &["n", "f"],
        kind: TargetKind::Any,
        want_role: "using-directive",
        needle: "namespace n::f;",
    },
    UnservedRoleCase {
        tag: "ns-alias",
        src: "namespace n { namespace f { int x = 1; } }\nnamespace a = n::f;\n",
        target: &["n", "f"],
        kind: TargetKind::Any,
        want_role: "ns-alias",
        needle: "= n::f;",
    },
    UnservedRoleCase {
        tag: "concept",
        src: "namespace n { template <class T> concept f = true; }\ntemplate <n::f T> void u(T) {}\n",
        target: &["n", "f"],
        kind: TargetKind::Any,
        want_role: "concept",
        needle: "<n::f T>",
    },
    UnservedRoleCase {
        tag: "elaborated-class",
        src: "namespace n { struct f {}; }\nstruct D { friend struct n::f; };\n",
        target: &["n", "f"],
        kind: TargetKind::Any,
        want_role: "elaborated",
        needle: "struct n::f;",
    },
    UnservedRoleCase {
        tag: "spec-target-class-tmpl",
        src: "namespace n { template <class T> struct f {}; }\ntemplate struct n::f<int>;\n",
        target: &["n", "f"],
        kind: TargetKind::Any,
        want_role: "spec-target",
        needle: "struct n::f<int>;",
    },
    UnservedRoleCase {
        tag: "redecl-class",
        src: "namespace n { struct C { struct f; }; }\nstruct n::C::f {};\n",
        target: &["n", "C", "f"],
        kind: TargetKind::Any,
        want_role: "redecl",
        needle: "n::C::f {}",
    },
    UnservedRoleCase {
        tag: "template-class-tmpl",
        src: "namespace n { template <class T> struct f {}; }\nn::f<int> x;\n",
        target: &["n", "f"],
        kind: TargetKind::Any,
        want_role: "template",
        needle: "n::f<int> x;",
    },
];

/// `spec/edits.md` §9.3, §9.5 (WP-149 items 2 and 4): a name of a target in
/// any role the table does not serve is an explicit refusal
/// (`Reason::UnsupportedRole`) naming the role (via its `Severity::Note`
/// report) and the exact place of the token — never a silent skip.
#[test]
fn wp149_unserved_roles_refused_naming_role_and_place() {
    for case in UNSERVED_ROLE_CASES {
        let base = case
            .src
            .find(case.needle)
            .unwrap_or_else(|| panic!("{}: needle {:?}", case.tag, case.needle));
        let rel = case.needle.rfind('f').unwrap();
        let want_lo = (base + rel) as u64;
        let want_hi = want_lo + 1;
        let files: [(&str, &[u8]); 1] = [("main.cpp", case.src.as_bytes())];
        let name = format!("wp149-refuse-{}", case.tag);
        let request = |root: &str| {
            let c = Case {
                name: name.clone(),
                dir: PathBuf::new(),
                target: case.target.iter().map(|c| c.as_bytes().to_vec()).collect(),
                kind: case.kind,
                new_name: b"g".to_vec(),
                args: Vec::new(),
                dependent: Dependent::Leave,
                files: Vec::new(),
            };
            transform(&c, root)
        };
        let (_map_scratch, _tree, t, shards) =
            map_shards(&name, &files, &["main.cpp"], "c++20", &request);
        let (_reduce_scratch, reduced) = reduced(&name, &t, shards);
        let set = &reduced.edits;
        assert_eq!(set.state, slip_model::editset::SetState::Refused, "{}", case.tag);
        let site_refusal = set.refusals.iter().find(|r| {
            r.cause == slip_model::editset::Cause::SiteRefused
                && r.reason == Reason::UnsupportedRole
                && r.lo == want_lo
                && r.hi == want_hi
        });
        assert!(
            site_refusal.is_some(),
            "{}: expected SiteRefused(unsupported_role) at {want_lo}..{want_hi}, got {:?}",
            case.tag,
            set.refusals
        );
        let want_msg = format!("`{}`", case.want_role);
        let note = set.reports.iter().find(|r| {
            r.report.severity == slip_model::edits::Severity::Note
                && r.report.place.is_some_and(|p| p.lo == want_lo && p.hi == want_hi)
                && String::from_utf8_lossy(&r.report.message).contains(&want_msg)
        });
        assert!(
            note.is_some(),
            "{}: expected Note naming {want_msg} at {want_lo}..{want_hi}, got {:?}",
            case.tag,
            set.reports
        );
    }
}

/// §9.4 row 1 (unqualified dependent call with no instantiation rows):
/// - all definition-time candidates are subjects and no enclosing scope captures
///   `new_name` -> `replace` (literal, no instances);
/// - enclosing scope already declares `new_name` -> `refuse(captured_at_instance)`
///   with a `note` naming the template and capturing declaration;
/// - under `dependent: refuse` with no instantiation -> `unresolved`;
/// - dependent base on the enclosing class (with a dependent using-declarator)
///   -> `unresolved`;
/// - empty definition-time lookup (pure ADL, uninstantiated) -> `unresolved`.
#[test]
fn s9_4_row1_definition_time_dependent_calls() {
    // 1. Uninstantiated class-template constructor calling renamed function
    //    unqualified with a dependent argument: replaced under default `offer`,
    //    left `unresolved` under `refuse`.
    let ctor_src = b"namespace n {\n\
        unsigned compute(unsigned x) { return x + 1; }\n\
        template <class T>\n\
        struct Box {\n\
            unsigned cap;\n\
            explicit Box(T x) : cap(compute(x)) {}\n\
        };\n\
    }\n";
    let offered = end_to_end_with(
        "row1-ctor-offer",
        &[("main.cpp", ctor_src)],
        &["main.cpp"],
        &["n", "compute"],
        "calc",
        Dependent::Offer,
        "c++20",
        &right,
    );
    assert!(offered.refusals.is_empty(), "{offered:?}");
    assert_eq!((offered.edits.len(), offered.unresolved), (2, 0), "{offered:?}");
    assert!(offered.instances.is_empty(), "{offered:?}");

    let refused_mode = end_to_end_with(
        "row1-ctor-refuse",
        &[("main.cpp", ctor_src)],
        &["main.cpp"],
        &["n", "compute"],
        "calc",
        Dependent::Refuse,
        "c++20",
        &right,
    );
    assert!(refused_mode.refusals.is_empty(), "{refused_mode:?}");
    assert_eq!((refused_mode.edits.len(), refused_mode.unresolved), (1, 1), "{refused_mode:?}");

    // 2. Enclosing-scope capture: `n::calc` already exists in `namespace n`.
    let capture_src = b"namespace n {\n\
        unsigned compute(unsigned x) { return x + 1; }\n\
        unsigned calc(unsigned x) { return x + 2; }\n\
        template <class T> unsigned call(T x) { return compute(x); }\n\
    }\n";
    let captured = end_to_end_with(
        "row1-capture",
        &[("main.cpp", capture_src)],
        &["main.cpp"],
        &["n", "compute"],
        "calc",
        Dependent::Offer,
        "c++20",
        &right,
    );
    assert!(captured.refusals.iter().any(|r| r.contains("captured_at_instance")), "{captured:?}");
    assert!(
        captured.reports.iter().any(|r| r.contains("calc") && r.contains("n::calc")),
        "{captured:?}"
    );

    // 3. Dependent using-declarator in a class with the dependent base it
    //    names: Kiln's set has both `FOUND_DEPENDENT_BASE` and
    //    `FOUND_UNRESOLVED_USING`, and the first of the two guards already
    //    keeps `compute(x)` `unresolved` (the second alone:
    //    `s9_4-row1-unresolved-using`).
    let dep_using_src = b"namespace n {\n\
        unsigned compute(unsigned x) { return x + 1; }\n\
        template <class T>\n\
        struct Derived : T {\n\
            using T::compute;\n\
            unsigned m(T x) { return compute(x); }\n\
        };\n\
    }\n";
    let dep_using = end_to_end_with(
        "row1-dep-using",
        &[("main.cpp", dep_using_src)],
        &["main.cpp"],
        &["n", "compute"],
        "calc",
        Dependent::Offer,
        "c++20",
        &right,
    );
    assert!(dep_using.refusals.is_empty(), "{dep_using:?}");
    assert_eq!((dep_using.edits.len(), dep_using.unresolved), (1, 2), "{dep_using:?}");

    // 4. Empty definition-time lookup (pure ADL, uninstantiated): no element
    //    is a subject or named like the old name, so `unresolved`.
    let adl_only_src = b"namespace n { unsigned compute(unsigned x) { return x + 1; } }\n\
        template <class T> unsigned call(T x) { return compute(x); }\n";
    let adl_only = end_to_end_with(
        "row1-empty-found",
        &[("main.cpp", adl_only_src)],
        &["main.cpp"],
        &["n", "compute"],
        "calc",
        Dependent::Offer,
        "c++20",
        &right,
    );
    assert!(adl_only.refusals.is_empty(), "{adl_only:?}");
    assert_eq!((adl_only.edits.len(), adl_only.unresolved), (1, 1), "{adl_only:?}");
}

// spec/harness.md §11.5: this crate's work directories follow the rule.
#[test]
fn s11_5_work_root() {
    common::work_root::assert_work_root();
}

/// The folding tests' guard (WP-151, `spec/harness.md` §11.5): fails when
/// the source tree's volume folds and the folding root's does not, so
/// that every test about a volume that folds skipping cannot pass unseen;
/// says which kind each root is.
#[test]
fn s11_5_folding_root() {
    common::work_root::assert_folding_root();
}

use common::case_scratch;
