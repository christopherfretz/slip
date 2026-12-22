//! `cargo xtask transform` (spec/harness.md §6.2 to §6.4), against the
//! stand-in `fake-slip` (`xtask/src/bin/fake-slip.rs`), which does what
//! the `fake.txt` of the test's tree says. Every test writes its transform
//! test under a fixture's `tests/transform/rename/<name>/` and works in
//! the fixture's `target/transform/rename/<name>/`. The records a run
//! leaves in its store (edit set, declared changes, overlay, result) are
//! built here with `slip_model`, consistent with each other, and published
//! by the fake; the runner reads them back (`run::read_record`). The parse
//! tests also read the committed fixtures of `xtask/tests/transform/`.

#![cfg(target_os = "linux")]
#![allow(
    clippy::many_single_char_names,
    clippy::too_many_lines,
    clippy::format_collect,
    clippy::format_push_string,
    reason = "a case is a table of short names and scripts built as text"
)]

mod common;

use common::Fixture;
use slip_exec::store::{Access, Object, Store};
use slip_model::declared::Declared;
use slip_model::edits::{MacroSite, Piece, Place};
use slip_model::editset::{Edit, EditSet, SetState};
use slip_model::hash::content_digest;
use slip_model::overlay::{Content, Obligation, Overlay, OverlayFile};
use slip_model::result::{self, Category, Residue, RunVerdict, State, Tally, TransformResult};
use slip_model::{Digest, FileRef, formats};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use xtask::transform::mutate::{self, mutations};
use xtask::transform::oracles::parse_depfile;
use xtask::transform::run::{
    Bounded, Lines, check_output, cmdline, first_line_difference, normalise, read_commands,
    run_bounded_with,
};
use xtask::transform::tree;
use xtask::transform::{
    Allow, Capability, Expected, Note, Oracle, Outcome, Report, Symlink, Test, clang_lint_one,
    discover, find_clang, parse_args, parse_test, run_one, run_test,
};

const FAKE: &str = env!("CARGO_BIN_EXE_fake-slip");

const PRE: &str = "namespace a { int f(); }\nint x = a::f();\n";
const POST: &str = "namespace a { int g(); }\nint x = a::g();\n";
/// The key of the spelled pieces of [`tree_set`].
const KEY: u8 = 0x10;

fn hex(n: u8) -> String {
    format!("{n:02x}").repeat(32)
}
fn d(n: u8) -> Digest {
    Digest([n; 32])
}

/// `\n` escaped for a `fake.txt` line.
fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n")
}

/// `text` with every maximal run of exactly 64 lower-case hexadecimal
/// digits made `<id>`, as the runner normalises.
fn ids(text: &str) -> String {
    let b = text.as_bytes();
    let hexdigit = |c: u8| c.is_ascii_digit() || (b'a'..=b'f').contains(&c);
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        let mut j = i;
        while j < b.len() && hexdigit(b[j]) {
            j += 1;
        }
        if j > i {
            out.push_str(if j - i == 64 { "<id>" } else { &text[i..j] });
            i = j;
        } else {
            let mut k = i;
            while k < b.len() && !hexdigit(b[k]) {
                k += 1;
            }
            out.push_str(&text[i..k]);
            i = k;
        }
    }
    out
}

// ---------------------------------------------------------------- a case

/// A transform test in a fixture: `tests/transform/rename/<name>/`.
struct Case {
    _fixture: Fixture,
    name: String,
    /// The fixture's root, canonical.
    root: PathBuf,
    /// `$SLIP_TEST_ROOT` of the run, if set: the work directory is then
    /// under it (spec/harness.md §11.5), not under the fixture's target.
    test_root: Option<PathBuf>,
}

impl Case {
    fn new(name: &str) -> Case {
        let f = Fixture::empty(&format!("transform-{name}"));
        let root = f.root().canonicalize().unwrap();
        Case { _fixture: f, name: name.to_owned(), root, test_root: None }
    }
    /// [`Case::new`], run with `$SLIP_TEST_ROOT` set to `test_root`.
    fn under(name: &str, test_root: &Path) -> Case {
        Case { test_root: Some(test_root.to_owned()), ..Case::new(name) }
    }
    fn dir(&self) -> PathBuf {
        self.root.join("tests/transform/rename").join(&self.name)
    }
    fn write(&self, rel: &str, text: &str) {
        let p = self.dir().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    fn read(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.dir().join(rel)).ok()
    }
    fn work(&self) -> PathBuf {
        let base = match &self.test_root {
            None => self.root.join("target/transform"),
            Some(t) => t.join("transform").join(self.root.file_name().unwrap()),
        };
        base.join("rename").join(&self.name)
    }
    fn tree(&self) -> PathBuf {
        self.work().join("tree")
    }
    fn test(&self) -> Test {
        parse_test(&self.dir()).unwrap()
    }
    fn run(&self) -> Outcome {
        run_one(&self.test(), Path::new(FAKE), &self.work(), None, false)
    }
    fn run_with(&self, clang: Option<&Path>, bless: bool) -> Outcome {
        run_one(&self.test(), Path::new(FAKE), &self.work(), clang, bless)
    }
    fn report(&self, clang: Option<&Path>) -> Report {
        run_test(&self.test(), Path::new(FAKE), &self.work(), clang, false)
    }
    /// The invocations the fake logged in `<work>/<store>/`.
    fn log(&self, store: &str) -> Vec<String> {
        let p = self.work().join(store).join("fake-slip.log");
        std::fs::read_to_string(p).unwrap_or_default().lines().map(str::to_owned).collect()
    }
    /// A file the fake publishes from, outside the test.
    fn object(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.root.join("objects").join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        p
    }
    /// The tree's path of `rel`, as the records name it.
    fn tree_path(&self, rel: &str) -> Vec<u8> {
        self.tree().join(rel).to_string_lossy().as_bytes().to_vec()
    }
}

// ---------------------------------------------------------------- the records

fn file(path: &[u8], size: u64) -> FileRef {
    FileRef { path: path.to_vec(), size, content: d(0x99) }
}

fn spelled(key: u8, text: &str) -> Piece {
    Piece::Spelled { key: d(key), text: text.as_bytes().to_vec() }
}

fn edit(file: u64, lo: u64, hi: u64, pieces: Vec<Piece>) -> Edit {
    Edit {
        file,
        lo,
        hi,
        pieces,
        subjects: Vec::new(),
        tiers: 1,
        macro_site: None,
        notes: Vec::new(),
        observers: 1,
        votes: 1,
        first: vec![d(0xa0)],
    }
}

fn empty_set() -> EditSet {
    EditSet {
        scheme: 1,
        plan: d(0x11),
        round: 1,
        transform: d(0x22),
        basis: d(0x03),
        state: SetState::Accepted,
        files: Vec::new(),
        subjects: Vec::new(),
        rules: Vec::new(),
        edits: Vec::new(),
        groups: Vec::new(),
        changed: Vec::new(),
        kept: Vec::new(),
        unresolved: Vec::new(),
        refusals: Vec::new(),
        reports: Vec::new(),
        failures: Vec::new(),
        unparsed: Vec::new(),
        counters: Vec::new(),
        instances: Vec::new(),
        unresolved_reasons: Vec::new(),
        insertions: slip_model::editset::SetInsertions::default(),
        pins: Vec::new(),
        residue: Vec::new(),
        flat: None,
    }
}

/// An accepted edit set over the tree's `a.cpp`: edits at the two `f`s,
/// spelled pieces of [`KEY`], and the `a` of `a::f` kept.
fn tree_set(c: &Case) -> EditSet {
    let mut s = empty_set();
    s.files = vec![FileRef {
        path: c.tree_path("a.cpp"),
        size: PRE.len() as u64,
        content: content_digest(PRE.as_bytes()),
    }];
    s.edits =
        vec![edit(0, 18, 19, vec![spelled(KEY, "g")]), edit(0, 36, 37, vec![spelled(KEY, "g")])];
    s.kept = vec![Place { file: 0, lo: 33, hi: 34 }];
    assert_eq!(s.validate(), Ok(()));
    s
}

/// The overlay of `set` (whose edits are of the tree's `a.cpp`, one byte
/// for one byte): `a.cpp` from `PRE` to `POST`, an obligation at each
/// spelled piece's place, of its key.
fn overlay_of(c: &Case, set: &EditSet) -> Overlay {
    overlay_with(c, set, &[("a.cpp", PRE, POST)])
}

/// The overlay of `set` with the files `(path, pre, post)`, in path order
/// (the first `a.cpp`, which the obligations are of).
fn overlay_with(c: &Case, set: &EditSet, files: &[(&str, &str, &str)]) -> Overlay {
    let id = formats::content_id(&set.to_bytes()).unwrap();
    let mut spellings: Vec<Obligation> = set
        .edits
        .iter()
        .flat_map(|e| {
            e.pieces.iter().filter_map(move |p| match p {
                Piece::Spelled { key, .. } => {
                    Some(Obligation { file: 0, lo: e.lo, hi: e.lo + 1, key: *key })
                }
                _ => None,
            })
        })
        .collect();
    spellings.sort();
    spellings.dedup();
    let o = Overlay {
        edits: id,
        files: files
            .iter()
            .map(|(path, pre, post)| OverlayFile {
                path: c.tree_path(path),
                pre: Content { size: pre.len() as u64, content: content_digest(pre.as_bytes()) },
                post: Content { size: post.len() as u64, content: content_digest(post.as_bytes()) },
                spans: Vec::new(),
            })
            .collect(),
        spellings,
        heads: Vec::new(),
        spelling_roles: Vec::new(),
        residue: Vec::new(),
    };
    assert_eq!(o.validate(), Ok(()));
    o
}

/// A result of `state` over the edit set `edits`, consistent as
/// `spec/edits.md` §8.5 and `slip_verify::conclude::permits` read it: a
/// `verified` or `verified_with_residue` one permits writing (the latter
/// with `allow: residue`, once residue is added).
fn result_of(
    state: State,
    edits: Digest,
    declared: Digest,
    overlay: Digest,
    obligations: u64,
) -> TransformResult {
    let refused = state == State::Refused;
    let (verdict, tally) = match state {
        State::Verified | State::VerifiedWithResidue => {
            (Some(RunVerdict::Verified), Tally { selected: 1, verified: 1, ..Tally::default() })
        }
        State::NotVerified => {
            (Some(RunVerdict::NotVerified), Tally { selected: 1, mismatch: 1, ..Tally::default() })
        }
        State::VerifiedByOutcome => (
            Some(RunVerdict::NotVerified),
            Tally { selected: 1, mismatch: 1, by_outcome: 1, ..Tally::default() },
        ),
        State::Incomplete => {
            (Some(RunVerdict::Incomplete), Tally { selected: 1, failed: 1, ..Tally::default() })
        }
        State::Refused => (None, Tally { selected: 1, ..Tally::default() }),
    };
    let obligations = if refused { 0 } else { obligations };
    TransformResult {
        unparsed_observers: Vec::new(),
        allowance_unused: Vec::new(),
        unverified_by_unparsed: Vec::new(),
        scheme: 1,
        plan: d(0x11),
        round: 1,
        transform: d(0x22),
        edits,
        declared: (!refused).then_some(declared),
        overlay: (!refused).then_some(overlay),
        state,
        partial: false,
        allow_unparsed: false,
        verdict,
        tally,
        agreement: Vec::new(),
        unused: Vec::new(),
        spellings: result::Spellings { obligations, passed: obligations, failed: Vec::new() },
        residue: Vec::new(),
        exempt: Vec::new(),
        tokens: result::Tokens::default(),
        unwitnessed_patterns: Vec::new(),
        run_reasons: Vec::new(),
        limits: Vec::new(),
    }
}

fn residue_at(path: Vec<u8>, category: Category, lo: u64, hi: u64) -> Residue {
    Residue { category, file: path, lo, hi, line: 1, column: lo + 1, reasons: 0 }
}

/// The records of a run, written outside the test, and the fake's actions
/// that publish them into the store it is given.
struct Records {
    set: EditSet,
    state: State,
    edits: String,
    declared: Option<String>,
    overlay: Option<String>,
    result: String,
    obligations: usize,
    publish: String,
}

impl Case {
    /// Publishes `set`, no declared change, its overlay and a result of
    /// `state` (changed by `tweak`), as files named `<tag>.*`.
    fn records(
        &self,
        tag: &str,
        set: &EditSet,
        state: State,
        tweak: impl FnOnce(&mut TransformResult),
    ) -> Records {
        self.records_ov(tag, set, state, tweak, &overlay_of(self, set))
    }

    /// [`Case::records`] with the overlay `ov`.
    fn records_ov(
        &self,
        tag: &str,
        set: &EditSet,
        state: State,
        tweak: impl FnOnce(&mut TransformResult),
        ov: &Overlay,
    ) -> Records {
        let set_bytes = set.to_bytes();
        let set_id = formats::content_id(&set_bytes).unwrap();
        let decl = Declared::none().to_bytes();
        let decl_id = formats::content_id(&decl).unwrap();
        let ov_bytes = ov.to_bytes();
        let ov_id = formats::content_id(&ov_bytes).unwrap();
        let mut r = result_of(state, set_id, decl_id, ov_id, ov.spellings.len() as u64);
        tweak(&mut r);
        assert_eq!(r.validate(), Ok(()), "{tag}");
        let r_bytes = r.to_bytes();
        let r_id = formats::content_id(&r_bytes).unwrap();
        let mut publish = format!(
            "publish edits {}\n",
            self.object(&format!("{tag}.edts"), &set_bytes).display()
        );
        if r.declared.is_some() {
            publish.push_str(&format!(
                "publish declared {}\npublish overlay {}\n",
                self.object(&format!("{tag}.decl"), &decl).display(),
                self.object(&format!("{tag}.ovly"), &ov_bytes).display()
            ));
        }
        publish.push_str(&format!(
            "publish result {}\n",
            self.object(&format!("{tag}.rslt"), &r_bytes).display()
        ));
        Records {
            set: set.clone(),
            state: r.state,
            edits: set_id.to_string(),
            declared: r.declared.map(|d| d.to_string()),
            overlay: r.overlay.map(|d| d.to_string()),
            result: r_id.to_string(),
            obligations: ov.spellings.len(),
            publish,
        }
    }

    /// [`tree_set`] with a result of `state`.
    fn tree_records(&self, state: State, tweak: impl FnOnce(&mut TransformResult)) -> Records {
        self.records("run", &tree_set(self), state, tweak)
    }
}

/// The main run's output for `r`: plan, transform, round, edit set,
/// declared, overlay, result, with the result's state.
fn main_out(r: &Records) -> Vec<String> {
    let set_state = if r.set.state == SetState::Accepted { "accepted" } else { "refused" };
    let mut v = vec![
        format!("plan {}", hex(0x11)),
        format!("transform {}", hex(0x22)),
        "round 1".into(),
        "map: selected 1, ok 1, not ok 0, failed runs 0".into(),
        format!("edits {}", r.edits),
        format!("state {set_state}"),
    ];
    if let (Some(dc), Some(ov)) = (&r.declared, &r.overlay) {
        v.push(format!("declared {dc}: rules 0, exempt 0"));
        v.push(format!("overlay {ov}: files 1, spellings {}", r.obligations));
    }
    v.push(format!("result {}", r.result));
    v.push(format!("state {}", r.state.name()));
    v
}

/// The golden of an output: ids made `<id>`.
fn golden(lines: &[String]) -> String {
    lines.iter().map(|l| format!("{}\n", ids(l))).collect()
}

fn outs(lines: &[String]) -> String {
    lines.iter().map(|l| ["out ", l, "\n"].concat()).collect()
}

/// A script for a run that publishes `r`, prints its output and writes
/// `POST`; whose inverse writes `PRE` back; and whose `check` gives the
/// run's result.
fn good_script(r: &Records) -> String {
    let main = outs(&main_out(r));
    format!(
        "== rename * --from a::g\n{main}write a.cpp {pre}\n\
         == rename *\n{publish}{main}write a.cpp {post}\n\
         == check 0\nout result {id}\nout state {state}\n",
        publish = r.publish,
        pre = esc(PRE),
        post = esc(POST),
        id = r.result,
        state = r.state.name()
    )
}

const TEST_TXT: &str = "spec: harness §6.3\nrun: rename --from a::f --to g\nstate: verified\n\
                        oracle: no-mutation the case answers no mutated check\n";

/// The standard passing test: `verified` records, `script` made from
/// [`good_script`] by `edit`.
fn standard(name: &str, test_txt: &str, edit: impl FnOnce(String) -> String) -> (Case, Records) {
    standard_ov(name, test_txt, &[("a.cpp", PRE, POST)], edit)
}

/// [`standard`] with a verified overlay of the files `(path, pre, post)`.
fn standard_ov(
    name: &str,
    test_txt: &str,
    files: &[(&str, &str, &str)],
    edit: impl FnOnce(String) -> String,
) -> (Case, Records) {
    standard_in(Case::new(name), test_txt, files, edit)
}

/// [`standard_ov`] for the case `c`.
fn standard_in(
    c: Case,
    test_txt: &str,
    files: &[(&str, &str, &str)],
    edit: impl FnOnce(String) -> String,
) -> (Case, Records) {
    let set = tree_set(&c);
    let r = c.records_ov("run", &set, State::Verified, |_| {}, &overlay_with(&c, &set, files));
    let script = edit(good_script(&r));
    c.write("test.txt", test_txt);
    c.write("pre/a.cpp", PRE);
    c.write("pre/fake.txt", &script);
    c.write("post/a.cpp", POST);
    c.write("expect.txt", &golden(&main_out(&r)));
    (c, r)
}

/// A test that writes nothing: `state` records (not permitting a write),
/// no post/.
fn unwritten(name: &str, test_txt: &str, state: State) -> (Case, Records) {
    let c = Case::new(name);
    let r = c.tree_records(state, |_| {});
    let script = good_script(&r).replace(
        &format!("{}write a.cpp {}\n", outs(&main_out(&r)), esc(POST)),
        &outs(&main_out(&r)),
    );
    c.write("test.txt", test_txt);
    c.write("pre/a.cpp", PRE);
    c.write("pre/fake.txt", &script);
    c.write("expect.txt", &golden(&main_out(&r)));
    (c, r)
}

/// `s` refused: no edit, a `no_edit` refusal.
fn refuse(s: &mut EditSet) {
    use slip_model::edits::Reason;
    use slip_model::editset::{Cause, Refusal};
    s.state = SetState::Refused;
    s.edits.clear();
    s.refusals.push(Refusal {
        cause: Cause::NoEdit,
        file: None,
        lo: 0,
        hi: 0,
        reason: Reason::None,
        subject: None,
        display: None,
        macro_site: None,
        other: None,
        observers: 0,
        first: Vec::new(),
    });
}

/// A change of a script.
type ScriptEdit = Box<dyn FnOnce(String) -> String>;

fn fail_message(o: &Outcome) -> &str {
    match o {
        Outcome::Fail(m) => m,
        other => panic!("not a FAIL: {other:?}"),
    }
}

/// The skips of a report, `(oracle, reason)`.
fn skips(r: &Report) -> Vec<(Oracle, String)> {
    r.notes.iter().filter(|n| !n.off).map(|n| (n.oracle, n.reason.clone())).collect()
}

// ---------------------------------------------------------------- parse_test (§6.2)

fn fixture_dir(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/transform").join(rel)
}

// §6.2: every directive, read from a committed fixture.
#[test]
fn s6_2_parse_every_directive() {
    let t = parse_test(&fixture_dir("rename/every-directive")).unwrap();
    assert_eq!((t.area.as_str(), t.name.as_str()), ("rename", "every-directive"));
    assert_eq!(t.spec, ["edits §9.3", "harness §6.2"]);
    assert_eq!(t.run, ["rename", "--from", "a::f", "--to", "g", "--kind", "function"]);
    assert_eq!(t.state, Expected::VerifiedWithResidue);
    assert_eq!(t.exit, 1);
    assert_eq!(t.std, "c++26");
    assert_eq!(t.args, ["-DX=1", "-fno-exceptions"]);
    assert_eq!(t.tu, ["b.cpp", "a.cpp"]);
    assert_eq!(t.owned, ["a.cpp", "inc"]);
    assert_eq!(t.readonly, ["dep"]);
    assert_eq!(t.allow, [Allow::Residue, Allow::Partial, Allow::Errors]);
    assert_eq!(t.unparsed, ["b.cpp"]);
    assert_eq!(
        t.oracle_off,
        [
            (Oracle::Back, "the inverse is refused".to_owned()),
            (Oracle::Clang, "kiln only".to_owned())
        ]
    );
    assert_eq!(t.xfail.as_deref(), Some("not yet"));
    assert_eq!((t.timeout, t.post_none), (30, false));
    assert!(t.may_write(), "verified_with_residue with allow: residue");
    assert!(t.cdb && t.expect);
    assert!(!t.oracle_on(Oracle::Back) && t.oracle_on(Oracle::Verify));
}

// §6.2: the defaults: exit of the state, c++20, no args, every *.cpp not
// under dep/ in byte order, owned `.`, readonly `dep` when pre/dep exists,
// every oracle on.
#[test]
fn s6_2_parse_defaults() {
    let t = parse_test(&fixture_dir("rename/defaults")).unwrap();
    assert_eq!(t.spec, ["edits §9.1"]);
    assert_eq!(t.state, Expected::NotVerified);
    assert_eq!(t.exit, 1);
    assert_eq!(t.std, "c++20");
    assert!(t.args.is_empty());
    assert_eq!(t.tu, ["B.cpp", "a.cpp", "sub/c.cpp"]);
    assert_eq!(t.owned, ["."]);
    assert_eq!(t.readonly, ["dep"]);
    assert!(t.allow.is_empty() && t.oracle_off.is_empty() && t.xfail.is_none());
    assert!(!t.cdb && !t.expect);
    assert_eq!((t.timeout, t.post_none), (600, false));
    // The default exit of each state.
    for (state, exit) in [
        ("verified", 0),
        ("verified_with_residue", 1),
        ("not_verified", 1),
        ("refused", 1),
        ("usage", 2),
        ("input", 3),
        ("incomplete", 4),
    ] {
        let c = Case::new("defaults");
        c.write(
            "test.txt",
            &format!(
                "spec: edits §1\nrun: rename --from f --to g\nstate: {state}\n{}",
                if state == "verified" { "post: none\n" } else { "" }
            ),
        );
        c.write("pre/a.cpp", "");
        let t = c.test();
        assert_eq!((t.exit, t.state.name()), (exit, state));
        assert!(t.readonly.is_empty(), "no pre/dep, no default readonly");
    }
}

// §6.2: each malformed form is an error naming the line.
#[test]
fn s6_2_parse_malformed() {
    let base = "spec: edits §1\nrun: rename --from f --to g\nstate: not_verified\n";
    let cases: &[(&str, &str)] = &[
        ("nonsense\n", "test.txt:4: `nonsense` is not `<name>: <value>`"),
        ("colour: red\n", "test.txt:4: unknown directive `colour`"),
        ("std:c++20\n", "test.txt:4: `std:c++20` is not `<name>: <value>`"),
        ("std:  c++20\n", "test.txt:4: `std`: the value is empty or has white space"),
        ("std: c++20 \n", "test.txt:4: `std`: the value is empty or has white space"),
        ("spec: edits 9.3\n", "test.txt:4: spec: `edits 9.3` is not a section"),
        ("spec: Edits §9\n", "test.txt:4: spec: `Edits §9` is not a section"),
        ("spec: edits §9.\n", "test.txt:4: spec: `edits §9.` is not a section"),
        ("run: rename --from f --to h\n", "test.txt:4: `run` given twice"),
        ("state: refused\n", "test.txt:4: `state` given twice"),
        ("state: done\n", "test.txt:4: state: `done` is not a state"),
        ("exit: 256\n", "test.txt:4: exit: `256` is not a status 0 to 255"),
        ("exit: -1\n", "test.txt:4: exit: `-1` is not a status 0 to 255"),
        ("exit: 1\nexit: 1\n", "test.txt:5: `exit` given twice"),
        ("std: c++20\nstd: c++23\n", "test.txt:5: `std` given twice"),
        ("std: c++ 20\n", "test.txt:4: std: `c++ 20` is not one word"),
        ("args: -DX\nargs: -DY\n", "test.txt:5: `args` given twice"),
        ("args: -DX  -DY\n", "test.txt:4: two spaces in a row"),
        ("tu: b.cpp\n", "test.txt:4: tu: `b.cpp` is not a file of pre/"),
        ("tu: a.cpp a.cpp\n", "test.txt:4: tu: `a.cpp` given twice"),
        ("tu: ../a.cpp\n", "test.txt:4: `../a.cpp` is not a path relative to the tree"),
        ("owned: /abs\n", "test.txt:4: `/abs` is not a path relative to the tree"),
        ("owned: nowhere\n", "test.txt:4: owned: `nowhere` is not a file or directory of pre/"),
        ("readonly: a.cpp\nreadonly: a.cpp\n", "test.txt:5: readonly: `a.cpp` given twice"),
        ("allow: all\n", "test.txt:4: allow: `all` is not residue"),
        ("allow: unparsed\n", "test.txt:4: allow: `unparsed` is not residue"),
        ("allow: unparsed b.cpp\n", "test.txt:4: allow: `b.cpp` is not a file of pre/"),
        ("allow: unparsed ../a.cpp\n", "test.txt:4: `../a.cpp` is not a path relative to the tree"),
        (
            "allow: unparsed a.cpp\nallow: unparsed a.cpp\n",
            "test.txt:5: allow: `unparsed a.cpp` given twice",
        ),
        ("allow: residue\nallow: residue\n", "test.txt:5: allow: `residue` given twice"),
        ("oracle: no-speed fast\n", "test.txt:4: oracle: `no-speed` is not no-determinism"),
        ("oracle: back x\n", "test.txt:4: oracle: `back` is not no-determinism"),
        ("oracle: no-back\n", "test.txt:4: oracle: `no-back` needs a reason"),
        ("oracle: no-back a\noracle: no-back b\n", "test.txt:5: oracle: `no-back` given twice"),
        ("xfail: a\nxfail: b\n", "test.txt:5: `xfail` given twice"),
        ("post: some\n", "test.txt:4: post: `some` is not `none`"),
        ("post: none\npost: none\n", "test.txt:5: `post` given twice"),
        ("timeout: 0\n", "test.txt:4: timeout: `0` is not a number of seconds 1 to 86400"),
        ("timeout: 86401\n", "test.txt:4: timeout: `86401` is not a number of seconds 1 to"),
        ("timeout: +5\n", "test.txt:4: timeout: `+5` is not a number of seconds"),
        ("timeout: 9999999999999999999999\n", "test.txt:4: timeout: `9999999999999999999999`"),
        ("timeout: 5\ntimeout: 5\n", "test.txt:5: `timeout` given twice"),
        ("require: magic\n", "test.txt:4: require: `magic` is not `case-insensitive`"),
        (
            "require: case-insensitive\nrequire: case-insensitive\n",
            "test.txt:5: require: `case-insensitive` given twice",
        ),
        ("symlink: noarrow\n", "test.txt:4: symlink: `noarrow` is not `<link> -> <target>`"),
        ("symlink: a -> b c\n", "test.txt:4: symlink: `a -> b c` is not `<link> -> <target>`"),
        ("symlink: /abs -> a.cpp\n", "test.txt:4: `/abs` is not a path relative to the tree"),
        ("symlink: ../up -> a.cpp\n", "test.txt:4: `../up` is not a path relative to the tree"),
        ("symlink: a.cpp -> b.cpp\n", "test.txt:4: symlink: `a.cpp` is already in pre/"),
        ("symlink: l -> a.cpp\nsymlink: l -> a.cpp\n", "test.txt:5: symlink: `l` given twice"),
        (
            "symlink: a.cpp/x -> ../a.cpp\n",
            "test.txt:4: symlink: `a.cpp/x` sits under file `a.cpp` of pre/",
        ),
        (
            "symlink: l -> a.cpp\nsymlink: l/x -> ../a.cpp\n",
            "test.txt:5: symlink: `l/x` sits under symlink `l`",
        ),
        (
            "symlink: l/x -> ../a.cpp\nsymlink: l -> a.cpp\n",
            "test.txt:5: symlink: `l` is a prefix of another symlink",
        ),
        ("symlink: l -> /abs\n", "test.txt:4: symlink: target `/abs` is not a relative path"),
        ("symlink: l -> ../out\n", "test.txt:4: symlink: target `../out` escapes the tree"),
        ("symlink: l -> .\n", "test.txt:4: symlink: target `.` names the tree root"),
        (
            "symlink: a/b/up -> ../../c\nsymlink: z -> a/b/up/../..\n",
            "test.txt:5: symlink: target `a/b/up/../..` passes through declared symlink `a/b/up`",
        ),
        (
            "symlink: z -> a/b/up/../..\nsymlink: a/b/up -> ../../c\n",
            "test.txt:4: symlink: target `a/b/up/../..` passes through declared symlink `a/b/up`",
        ),
        (
            "symlink: l -> l\n",
            "test.txt:4: symlink: target `l` passes through declared symlink `l`",
        ),
    ];
    for (extra, want) in cases {
        let c = Case::new("malformed");
        c.write("test.txt", &format!("{base}{extra}"));
        c.write("pre/a.cpp", "");
        c.write("pre/c/x.h", "");
        let e = parse_test(&c.dir()).unwrap_err();
        assert!(e.starts_with(want), "{extra:?}: {e}");
    }
    let whole: &[(&str, &str)] = &[
        ("run: rename --from f --to g\nstate: verified\n", "test.txt: no `spec` directive"),
        ("spec: edits §1\nstate: verified\n", "test.txt: no `run` directive"),
        ("spec: edits §1\nrun: rename --from f --to g\n", "test.txt: no `state` directive"),
        (
            "spec: edits §1\nrun: map --from f --to g\nstate: verified\n",
            "test.txt: `run` is `map`, which is not the transform of its area `rename`",
        ),
    ];
    for (text, want) in whole {
        let c = Case::new("malformed");
        c.write("test.txt", text);
        c.write("pre/a.cpp", "");
        assert_eq!(parse_test(&c.dir()).unwrap_err(), *want);
    }
    // The options the runner gives itself.
    for opt in [
        "--write",
        "--store x",
        "--db=x",
        "-j 4",
        "-j4",
        "--allow-residue",
        "--allow-unparsed a.cpp",
        "--allow-unparsed-file=list",
        "--patch p",
    ] {
        let c = Case::new("malformed");
        c.write("test.txt", &format!("spec: edits §1\nrun: rename {opt}\nstate: verified\n"));
        c.write("pre/a.cpp", "");
        let e = parse_test(&c.dir()).unwrap_err();
        assert!(e.contains("is an option the runner gives"), "{opt}: {e}");
    }
    // Comments and blank lines are skipped; a test needs pre/ and test.txt,
    // has no other entry, and a pre/ with a main file.
    let c = Case::new("comments");
    c.write("test.txt", &format!("# a comment\n\n{base}"));
    c.write("pre/a.cpp", "");
    assert!(parse_test(&c.dir()).is_ok());
    c.write("notes.txt", "");
    assert!(parse_test(&c.dir()).unwrap_err().starts_with("`notes.txt` is not an entry of a test"));
    std::fs::remove_file(c.dir().join("notes.txt")).unwrap();
    // F11 of the review: no entry of a test is a symbolic link (a post/
    // that is one would lead --bless out of the test), nor of another kind.
    let elsewhere = c.root.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("a.cpp"), "y").unwrap();
    std::os::unix::fs::symlink(&elsewhere, c.dir().join("post")).unwrap();
    assert_eq!(parse_test(&c.dir()).unwrap_err(), "`post` is a symbolic link");
    std::fs::remove_file(c.dir().join("post")).unwrap();
    std::os::unix::fs::symlink(elsewhere.join("a.cpp"), c.dir().join("expect.txt")).unwrap();
    assert_eq!(parse_test(&c.dir()).unwrap_err(), "`expect.txt` is a symbolic link");
    std::fs::remove_file(c.dir().join("expect.txt")).unwrap();
    std::fs::create_dir(c.dir().join("expect.txt")).unwrap();
    assert_eq!(parse_test(&c.dir()).unwrap_err(), "`expect.txt` is not a regular file");
    std::fs::remove_dir(c.dir().join("expect.txt")).unwrap();
    std::fs::write(c.dir().join("post"), "").unwrap();
    assert_eq!(parse_test(&c.dir()).unwrap_err(), "`post` is not a directory");
    std::fs::remove_file(c.dir().join("post")).unwrap();
    // ... and nothing under pre/ or post/ is a link.
    std::os::unix::fs::symlink(&elsewhere, c.dir().join("pre/inc")).unwrap();
    assert_eq!(
        parse_test(&c.dir()).unwrap_err(),
        "pre/: inc: a symbolic link, not a regular file or a directory"
    );
    std::fs::remove_file(c.dir().join("pre/inc")).unwrap();
    assert!(parse_test(&c.dir()).is_ok());
    let c = Case::new("nopre");
    c.write("test.txt", base);
    assert_eq!(parse_test(&c.dir()).unwrap_err(), "no pre/ directory");
    let c = Case::new("notu");
    c.write("test.txt", base);
    c.write("pre/dep/x.cpp", "");
    assert!(parse_test(&c.dir()).unwrap_err().starts_with("pre/ has no *.cpp outside dep/"));
    let c = Case::new("notxt");
    c.write("pre/a.cpp", "");
    assert_eq!(parse_test(&c.dir()).unwrap_err(), "no test.txt");
}

// §6.2: "A post/ file equal to its pre/ file, or with no pre/ file, is an
// error of the test. A test whose state does not permit writing has no
// post/."
#[test]
fn s6_2_post_errors() {
    let base = "spec: edits §1\nrun: rename --from f --to g\nstate: verified\n";
    // F3 of the review: a test whose run may write has a post/ or says
    // `post: none`.
    let c = Case::new("post");
    c.write("test.txt", base);
    c.write("pre/a.cpp", "x");
    assert_eq!(
        parse_test(&c.dir()).unwrap_err(),
        "the run may write (state `verified`): the test needs a post/, or `post: none` if the \
         run writes nothing"
    );
    c.write("test.txt", &format!("{base}post: none\n"));
    assert!(c.test().post_none);
    c.write("post/a.cpp", "y");
    assert_eq!(parse_test(&c.dir()).unwrap_err(), "the test has a post/ and says `post: none`");
    c.write("test.txt", &base.replace("verified", "refused\npost: none"));
    std::fs::remove_dir_all(c.dir().join("post")).unwrap();
    assert_eq!(
        parse_test(&c.dir()).unwrap_err(),
        "`post: none` is for a run that may write, and the state `refused` with these `allow` \
         lines cannot"
    );
    // An empty post/ (a directory, no file) says nothing.
    c.write("test.txt", base);
    std::fs::create_dir_all(c.dir().join("post/sub")).unwrap();
    assert_eq!(
        parse_test(&c.dir()).unwrap_err(),
        "post/ holds no file (a run that writes nothing says `post: none`)"
    );
    std::fs::remove_dir_all(c.dir().join("post")).unwrap();
    // F2 (P01): verified_with_residue permits writing only with `allow:
    // residue` or `allow: errors`.
    let vwr = base.replace("verified", "verified_with_residue");
    c.write("test.txt", &vwr);
    c.write("post/a.cpp", "y");
    assert_eq!(
        parse_test(&c.dir()).unwrap_err(),
        "the state `verified_with_residue` permits writing only with `allow: residue` or \
         `allow: errors`, and the test has a post/"
    );
    for allow in ["residue", "errors"] {
        c.write("test.txt", &format!("{vwr}allow: {allow}\n"));
        assert!(c.test().may_write(), "{allow}");
    }
    c.write("test.txt", &format!("{vwr}allow: unparsed a.cpp\nallow: partial\n"));
    assert!(parse_test(&c.dir()).is_err());
    // A mode is part of a file: post/ differing only in mode is a change.
    c.write("test.txt", base);
    c.write("post/a.cpp", "x");
    std::fs::set_permissions(c.dir().join("post/a.cpp"), std::fs::Permissions::from_mode(0o755))
        .unwrap();
    assert!(c.test().may_write());
    std::fs::remove_dir_all(c.dir().join("post")).unwrap();
    c.write("post/a.cpp", "y");
    std::fs::create_dir_all(c.dir().join("post/a.cpp.d")).unwrap();
    assert_eq!(parse_test(&c.dir()).unwrap_err(), "post/a.cpp.d has no pre/ file");
    let c = Case::new("post");
    c.write("test.txt", base);
    c.write("pre/a.cpp", "x");
    c.write("post/a.cpp", "x");
    assert_eq!(parse_test(&c.dir()).unwrap_err(), "post/a.cpp is equal to its pre/ file");
    c.write("post/a.cpp", "y");
    c.write("post/b.cpp", "y");
    assert_eq!(parse_test(&c.dir()).unwrap_err(), "post/b.cpp has no pre/ file");
    let c = Case::new("post");
    c.write("test.txt", &base.replace("verified", "not_verified"));
    c.write("pre/a.cpp", "x");
    c.write("post/a.cpp", "y");
    assert_eq!(
        parse_test(&c.dir()).unwrap_err(),
        "the state `not_verified` does not permit writing, and the test has a post/"
    );
}

// ---------------------------------------------------------------- the run (§6.3)

// §6.3: a passing test, and the command lines the runner gave.
#[test]
fn s6_3_passing_test_and_its_command_lines() {
    let (c, r) = standard("pass", TEST_TXT, |s| s);
    let report = c.report(None);
    assert_eq!(report.outcome, Outcome::Pass);
    assert!(report.clang_skipped, "the tree was written and there is no clang");
    let (work, tree) = (c.work(), c.tree());
    let (w, t) = (work.display(), tree.display());
    assert_eq!(
        c.log("store"),
        [
            format!(
                "rename --from a::f --to g --db {w}/cdb.json --owned {t} --store {w}/store \
                 --relative-to {t} --write -j 2"
            ),
            format!(
                "check --plan {} --round 1 --edits {} --store {w}/store -j 2",
                hex(0x11),
                r.edits
            ),
        ]
    );
    assert_eq!(
        c.log("back/store"),
        [format!(
            "rename --from a::g --to f --db {w}/cdb.json --owned {t} --store {w}/back/store \
             --relative-to {t} --write -j 2"
        )]
    );
    assert_eq!(
        c.log("determinism/store"),
        [format!(
            "rename --from a::f --to g --db {w}/cdb.json --owned {t} --store \
             {w}/determinism/store --relative-to {t} --write -j 1"
        )]
    );
    // The default database (§6.2).
    let db = std::fs::read_to_string(work.join("cdb.json")).unwrap();
    assert_eq!(
        read_commands(&db).unwrap(),
        [(
            tree.clone(),
            ["kiln", "-std=c++20", &format!("-I{t}"), &format!("-I{t}/dep"), "-c", "a.cpp"]
                .map(str::to_owned)
                .to_vec()
        )]
    );
    assert!(db.contains("\"file\": \"a.cpp\""), "{db}");
    // Nothing was written into the test's directory.
    assert_eq!(c.read("expect.txt").unwrap(), golden(&main_out(&r)));
    assert!(!c.dir().join("pre/store").exists());
    // F8: the oracle turned off and the one skipped are in the report.
    assert_eq!(
        report.notes,
        [
            Note {
                oracle: Oracle::Mutation,
                off: true,
                reason: "the case answers no mutated check".into()
            },
            Note {
                oracle: Oracle::Clang,
                off: false,
                reason: "no compiler (none found, or --no-clang)".into()
            },
        ]
    );
}

// §6.3: an allowance only for a named path. A named path may lose it, for any
// reason but `not_named` (`spec/verify.md` §7.4), and then the whole run has none.
#[test]
fn wp545_transform_checks_each_unparsed_path() {
    use result::Withheld::{MainEdited, MapFailed, NotNamed, UncoveredEdit};
    let c = Case::new("unparsed-paths");
    c.write("test.txt", "spec: harness §6.3\nrun: rename --from a::f --to g\nstate: incomplete\nallow: unparsed left/b.cpp\n");
    c.write("pre/a.cpp", PRE);
    c.write("pre/left/b.cpp", "int b(;");
    c.write("pre/right/b.cpp", "int b(;");
    for (left, right, wrong) in [
        (None, Some(NotNamed), None),
        (Some(MainEdited), Some(NotNamed), None),
        (Some(UncoveredEdit), Some(NotNamed), None),
        (Some(MapFailed), Some(NotNamed), None),
        (Some(NotNamed), Some(NotNamed), Some(("not_named", "left/b.cpp, which the test names"))),
        (None, None, Some(("unparsed_allowed", "right/b.cpp, which the test does not name"))),
        (None, Some(MapFailed), Some(("map_failed", "right/b.cpp, which the test does not name"))),
    ] {
        let r = c.tree_records(State::Incomplete, |r| {
            r.tally = Tally { selected: 3, unparsed: 2, verified: 1, ..Tally::default() };
            r.allow_unparsed = left.is_none() && right.is_none();
            for (id, path, withheld) in [(1, "left/b.cpp", left), (2, "right/b.cpp", right)] {
                r.unparsed_observers.push(result::UnparsedObserver {
                    observer: d(id),
                    main: c.tree_path(path),
                    diagnostic: "expected expression".into(),
                    withheld,
                });
                if matches!(withheld, Some(MainEdited | UncoveredEdit)) {
                    r.unverified_by_unparsed.push(c.tree_path(path));
                }
            }
        });
        let mut output = main_out(&r);
        output[3] = "map: selected 3, ok 1, not ok 2, failed runs 0".into();
        c.write("pre/fake.txt", &format!("== rename *\n{}{}exit 4\n", r.publish, outs(&output)));
        c.write("expect.txt", &golden(&output));
        let outcome = c.run();
        if let Some((says, whose)) = wrong {
            let message = fail_message(&outcome);
            assert!(message.contains(&format!("the result says {says} for ")), "{message}");
            assert!(message.contains(whose), "{message}");
        } else {
            assert_eq!(outcome, Outcome::Pass, "{left:?}");
        }
    }
}

// §6.3: with every gap named, the run's flag follows the rows, not the names.
#[test]
fn wp545_transform_expects_no_flag_when_a_named_allowance_is_withheld() {
    let c = Case::new("unparsed-withheld");
    c.write("test.txt", "spec: harness §6.3\nrun: rename --from a::f --to g\nstate: not_verified\nallow: unparsed b.cpp\n");
    c.write("pre/a.cpp", PRE);
    c.write("pre/b.cpp", "int b(;");
    let r = c.tree_records(State::NotVerified, |r| {
        r.tally = Tally { selected: 2, unparsed: 1, verified: 1, ..Tally::default() };
        r.unparsed_observers.push(result::UnparsedObserver {
            observer: d(1),
            main: c.tree_path("b.cpp"),
            diagnostic: "expected expression".into(),
            withheld: Some(result::Withheld::UncoveredEdit),
        });
        r.unverified_by_unparsed.push(c.tree_path("a.cpp"));
    });
    let mut output = main_out(&r);
    output[3] = "map: selected 2, ok 1, not ok 1, failed runs 0".into();
    c.write("pre/fake.txt", &format!("== rename *\n{}{}exit 1\n", r.publish, outs(&output)));
    c.write("expect.txt", &golden(&output));
    assert_eq!(c.run(), Outcome::Pass);
}

// §6.2, §6.3: std, args, tu, owned, readonly and allow reach the command
// lines; `check` gets `--allow-unparsed`; cdb.json has @ROOT@ replaced.
#[test]
fn s6_3_directives_reach_the_command_lines() {
    let txt = "spec: harness §6.3\nrun: rename --from a::f --to g --kind function\nstate: verified\n\
               std: c++26\nargs: -DX -DY\ntu: b.cpp a.cpp\nowned: a.cpp\nowned: b.cpp\n\
               allow: unparsed b.cpp\nallow: unparsed a.cpp\nallow: residue\noracle: no-mutation none\noracle: no-back none\n";
    let c = Case::new("lines");
    let r = c.tree_records(State::Verified, |r| {
        r.allow_unparsed = true;
        r.allowance_unused = vec![c.tree_path("a.cpp"), c.tree_path("b.cpp")];
    });
    c.write("test.txt", txt);
    c.write("pre/a.cpp", PRE);
    c.write("pre/b.cpp", "int b;\n");
    c.write("pre/dep/d.h", "int d;\n");
    c.write("pre/fake.txt", &good_script(&r));
    c.write("post/a.cpp", POST);
    c.write("expect.txt", &golden(&main_out(&r)));
    assert_eq!(c.run(), Outcome::Pass);
    let (work, tree) = (c.work(), c.tree());
    let (w, t) = (work.display(), tree.display());
    let log = c.log("store");
    assert_eq!(
        log[0],
        format!(
            "rename --from a::f --to g --kind function --db {w}/cdb.json --owned {t}/a.cpp \
             --owned {t}/b.cpp --readonly {t}/dep --store {w}/store --relative-to {t} --write -j 2 \
             --allow-residue --allow-unparsed {t}/a.cpp --allow-unparsed {t}/b.cpp"
        )
    );
    assert!(
        log[1].ends_with(&format!(" -j 2 --allow-unparsed {t}/a.cpp --allow-unparsed {t}/b.cpp")),
        "{}",
        log[1]
    );
    let db = std::fs::read_to_string(work.join("cdb.json")).unwrap();
    let cmds = read_commands(&db).unwrap();
    let files: Vec<&str> = cmds.iter().map(|(_, a)| a.last().unwrap().as_str()).collect();
    assert_eq!(files, ["b.cpp", "a.cpp"]);
    assert_eq!(&cmds[0].1[..4], ["kiln", "-std=c++26", "-DX", "-DY"]);
    // The result must say what the run was given: allow_unparsed.
    let r2 = c.tree_records(State::Verified, |_| {});
    c.write("pre/fake.txt", &good_script(&r2));
    c.write("expect.txt", &golden(&main_out(&r2)));
    assert!(
        fail_message(&c.run()).starts_with(
            "store: the result says allow_unparsed false, expected true from its rows"
        )
    );

    // A test's cdb.json, with @ROOT@ for the tree.
    let (c, _) = standard("cdb", TEST_TXT, |s| s);
    c.write(
        "cdb.json",
        "[{\"directory\": \"@ROOT@\", \"command\": \"cc -I'@ROOT@/my inc' -c a.cpp\", \"file\": \"a.cpp\"}]\n",
    );
    assert_eq!(c.run(), Outcome::Pass);
    let t = c.tree();
    let db = std::fs::read_to_string(c.work().join("cdb.json")).unwrap();
    assert!(!db.contains("@ROOT@"));
    assert_eq!(
        read_commands(&db).unwrap(),
        [(
            t.clone(),
            vec!["cc".into(), format!("-I{}/my inc", t.display()), "-c".into(), "a.cpp".into()]
        )]
    );
}

/// The main section's line that writes `POST`, after its output.
fn post_write() -> String {
    format!("out state verified\nwrite a.cpp {}", esc(POST))
}

// §6.3 step 3: each single difference is a FAIL naming it.
#[test]
fn s6_3_each_difference_fails() {
    let cases: Vec<(&str, ScriptEdit, &str)> = vec![
        (
            "status",
            Box::new(|g: String| {
                g.replacen(&post_write(), &format!("{}\nexit 1", post_write()), 2)
            }),
            "exit status 1, expected 0",
        ),
        (
            "state",
            Box::new(|g: String| {
                g.replace("out state verified\nwrite", "out state not_verified\nwrite")
            }),
            "store: the run printed state not_verified, its result record says verified; \
             state not_verified, expected verified",
        ),
        (
            "line",
            Box::new(|g: String| g.replace("out map: selected 1", "out map: selected 2")),
            "output line 4: expected `map: selected 1, ok 1, not ok 0, failed runs 0`, got \
             `map: selected 2, ok 1, not ok 0, failed runs 0`",
        ),
        (
            "extra",
            Box::new(|g: String| {
                g.replace(&post_write(), &format!("{}\nout written 1 file(s)", post_write()))
            }),
            "output line 11: expected the end, got `written 1 file(s)`",
        ),
        (
            "different",
            Box::new(|g: String| g.replace(&esc(POST), &esc(&POST.replace("g()", "h()")))),
            "tree differs from the verified overlay: file a.cpp has size 41 digest ",
        ),
        (
            "added",
            Box::new(|g: String| {
                g.replace(&post_write(), &format!("{}\nwrite b.cpp new", post_write()))
            }),
            "tree differs from the verified overlay: file b.cpp added",
        ),
        (
            "missing",
            Box::new(|g: String| {
                g.replace(&post_write(), &format!("{}\nremove a.cpp", post_write()))
            }),
            "tree differs from the verified overlay: file a.cpp missing",
        ),
        // F5 (P02): the mode is compared.
        (
            "mode",
            Box::new(|g: String| {
                g.replace(&post_write(), &format!("{}\nchmod a.cpp 755", post_write()))
            }),
            "tree differs from the verified overlay: file a.cpp mode 755, pre/'s 644",
        ),
        // F5 (P04a): a new directory, even an empty one.
        (
            "emptydir",
            Box::new(|g: String| {
                g.replace(&post_write(), &format!("{}\nmkdir new/sub", post_write()))
            }),
            "tree differs from the verified overlay: directory new added",
        ),
        // F5 (P04b): a symbolic link in place of a file is a FAIL, not an
        // ERROR.
        (
            "symlink",
            Box::new(|g: String| {
                g.replace(
                    &post_write(),
                    &format!("{}\nremove a.cpp\nsymlink b a.cpp", post_write()),
                )
            }),
            "tree differs from the verified overlay: a.cpp is a symbolic link, pre/'s is a file",
        ),
    ];
    for (name, edit, want) in cases {
        let (c, _) = standard(name, TEST_TXT, edit);
        let o = c.run();
        assert!(fail_message(&o).starts_with(want), "{name}: {o:?}");
    }
    // The same shapes against the expected post-image: a result that does
    // not permit writing expects pre/, so each shape is first a
    // difference of the tree.
    let nv = "spec: harness §6.3\nrun: rename --from a::f --to g\nstate: not_verified\nexit: 0\n";
    for (name, extra, want) in [
        (
            "nv-different",
            format!("write a.cpp {}", esc(POST)),
            "file a.cpp differs (first at byte 18)",
        ),
        ("nv-added", "write b.cpp new".into(), "file b.cpp added"),
        ("nv-missing", "remove a.cpp".into(), "file a.cpp missing"),
        ("nv-mode", "chmod a.cpp 755".into(), "file a.cpp mode 755, expected 644"),
        ("nv-emptydir", "mkdir new/sub".into(), "directory new added"),
        ("nv-symlink", "remove a.cpp\nsymlink b a.cpp".into(), "file a.cpp is now a symbolic link"),
    ] {
        let (c, r) = unwritten(name, nv, State::NotVerified);
        let script = c.read("pre/fake.txt").unwrap();
        let main = outs(&main_out(&r));
        c.write(
            "pre/fake.txt",
            &script.replacen(
                &format!("{}{main}", r.publish),
                &format!("{}{main}{extra}\n", r.publish),
                1,
            ),
        );
        let o = c.run();
        assert!(fail_message(&o).starts_with(&format!("tree: {want}")), "{name}: {o:?}");
    }
    // A post/ that is not the overlay's post-image, the tree that is.
    let (c, _) = standard("post-wrong", TEST_TXT, |g| g);
    c.write("post/a.cpp", &POST.replace("g()", "h()"));
    assert_eq!(fail_message(&c.run()), "tree: file a.cpp differs (first at byte 18)");
    // A state needs a result line; its absence shows standard error.
    let (c, r) = standard("noresult", TEST_TXT, |s| s);
    let script = c.read("pre/fake.txt").unwrap();
    c.write(
        "pre/fake.txt",
        &script.replace(&format!("out result {}\n", r.result), "err slip: it broke\n"),
    );
    let o = c.run();
    assert!(
        fail_message(&o)
            .starts_with("the run printed no result line; standard error:\nslip: it broke"),
        "{o:?}"
    );
    // R13: the newline at the end of the output is compared.
    let (c, r) = standard("newline", TEST_TXT, |s| s);
    let g = golden(&main_out(&r));
    c.write("expect.txt", g.trim_end());
    assert_eq!(fail_message(&c.run()), "output line 10: the newline at its end differs");
}

// F5 (P03, P03b): a run that writes in the work directory outside its
// tree, or into the test's directory, fails; so does any later run.
#[test]
fn s6_3_writes_outside_the_tree() {
    let up = "../../../../..";
    for (name, extra, want) in [
        ("stray", "write ../stray x".to_owned(), "wrote outside its tree: @WORK@/stray"),
        ("stray-dir", "mkdir ../d".to_owned(), "wrote outside its tree: @WORK@/d"),
        (
            "stray-store",
            "mkdir ../back\nwrite ../back/x y".to_owned(),
            "wrote outside its tree: @WORK@/back/x",
        ),
        (
            "plant",
            format!("write {up}/tests/transform/rename/plant/pre/x y"),
            "changed the test's directory: file pre/x added",
        ),
        (
            "plant-expect",
            format!("write {up}/tests/transform/rename/plant-expect/expect.txt y"),
            "changed the test's directory: file expect.txt differs (first at byte 0)",
        ),
    ] {
        let (c, _) = standard(name, TEST_TXT, |g| {
            g.replace(&post_write(), &format!("{}\n{extra}", post_write()))
        });
        let o = c.run();
        let want = want.replace("@WORK@", &c.work().display().to_string());
        assert!(
            fail_message(&o).starts_with("`slip rename --from a::f --to g")
                && fail_message(&o).ends_with(&want),
            "{name}: {o:?}"
        );
    }
    // The back oracle's run, too.
    let (c, _) = standard("stray-back", TEST_TXT, |g| {
        g.replacen(
            &format!("write a.cpp {}\n", esc(PRE)),
            &format!("write a.cpp {}\nwrite ../z z\n", esc(PRE)),
            1,
        )
    });
    let o = c.run();
    assert!(
        fail_message(&o).starts_with("`slip rename --from a::g --to f")
            && fail_message(&o)
                .ends_with(&format!("wrote outside its tree: {}/z", c.work().display())),
        "{o:?}"
    );
}

// §6.3 step 3: ids become <id>, the tree's path @ROOT@ and the store's
// @STORE@.
#[test]
fn s6_3_normalisation() {
    let tree = Path::new("/w/t/tree");
    let store = Path::new("/w/t/store");
    let id = hex(0xab);
    let out = format!(
        "edits {id}\nfile /w/t/tree/a.cpp\nmore (slip dump /w/t/store/x)\n{id}0 x{id}\nab12\n"
    );
    assert_eq!(
        normalise(&out, tree, store),
        format!("edits <id>\nfile @ROOT@/a.cpp\nmore (slip dump @STORE@/x)\n{id}0 x<id>\nab12\n")
    );
    // Through a run: the fake prints the tree's absolute path.
    let (c, r) = standard("normalise", TEST_TXT, |g| {
        g.replace(
            "out state verified\nwrite a.cpp",
            "out state verified\nout residue mention: @CWD@/a.cpp:1:1\nwrite a.cpp",
        )
    });
    let mut lines = main_out(&r);
    lines.push("residue mention: @ROOT@/a.cpp:1:1".into());
    c.write("expect.txt", &golden(&lines));
    assert_eq!(c.run(), Outcome::Pass);
    assert_eq!(
        first_line_difference("a\nb\n", "a\nc\n").unwrap(),
        "output line 2: expected `b`, got `c`"
    );
    assert_eq!(first_line_difference("a\n", "a\n"), None);
    // The ids are read from the lines of spec/edits.md §10.5.
    let l = Lines::read(&format!(
        "plan {a}\ntransform {a}\nround 3\nedits {a}\nstate accepted\ndeclared {b}: rules 1\n\
         overlay {b}: files 1\nresult {c}\nstate verified\nedits {b}\n",
        a = hex(1),
        b = hex(2),
        c = hex(3)
    ));
    assert_eq!(l.round.as_deref(), Some("3"));
    assert_eq!(l.edits, Some(hex(1)), "the first edits line");
    assert_eq!(l.declared, Some(hex(2)));
    assert_eq!(l.overlay, Some(hex(2)));
    assert_eq!(l.result, Some(hex(3)));
    assert_eq!(l.state.as_deref(), Some("verified"), "the last state line");
}

// F10 (P14): the output's structure is checked before it is compared or
// blessed.
#[test]
fn s6_3_output_structure() {
    let (e, r, s) = (hex(1), hex(2), "state verified");
    let ok = format!("edits {e}\nstate accepted\nresult {r}\n{s}\n");
    assert_eq!(check_output(&ok, true), Ok(()));
    assert_eq!(check_output("plan x\n", true), Ok(()), "no result: the state check says so");
    for (out, want) in [
        (
            format!("{ok}{s}\n"),
            "output line 5: a `state` line that is neither the edit set's nor the result's",
        ),
        (format!("{ok}result {r}\n{s}\n"), "the output has 2 `result` lines"),
        (format!("edits {e}\nstate accepted\nedits {e}\n"), "the output has 2 `edits` lines"),
        (
            format!("edits {e}\nstate done\nresult {r}\n{s}\n"),
            "output line 2: the edit set's state `done` is not accepted or refused",
        ),
        (
            format!("result {r}\nstate Verified\n"),
            "output line 2: `Verified` is not a state of spec/edits.md §8.5",
        ),
        (
            format!("result {r}\nstate verified \n"),
            "output line 2: `verified ` is not a state of spec/edits.md §8.5",
        ),
        (
            format!("result {r}\nx\n"),
            "the `result` line is not followed by the result's `state` line",
        ),
        (
            format!("result {r}\n{s}\nedits {e}\nstate accepted\n"),
            "the result's `state` line is not the last `state` line",
        ),
        (format!("result {r}\nstate\n"), "output line 2: `state` without a value"),
    ] {
        assert_eq!(check_output(&out, true), Err(want.to_owned()), "{out}");
    }
    assert_eq!(
        check_output(&format!("result {r}\n"), false),
        Err("the output has a `result` line, and the run ends without a result".into())
    );
    assert!(check_output(&ok, false).is_err(), "no state line but the edit set's");
    assert_eq!(check_output(&format!("edits {e}\nstate refused\n"), false), Ok(()));
    // Through a run, and under --bless: nothing is blessed.
    let (c, _) = standard("structure", TEST_TXT, |g| {
        g.replacen(&post_write(), &format!("{}\nout state verified", post_write()), 1)
    });
    assert_eq!(
        fail_message(&c.run()),
        "output: output line 11: a `state` line that is neither the edit set's nor the result's"
    );
    c.write("expect.txt", "stale\n");
    assert_eq!(
        fail_message(&c.run_with(None, true)),
        "output: output line 11: a `state` line that is neither the edit set's nor the result's"
    );
    assert_eq!(c.read("expect.txt").unwrap(), "stale\n");
}

// F1 of the review (P07, P09): the run's result record, its edit set, its
// declared changes and its overlay are read from the store and must be
// what the run printed.
#[test]
fn s6_3_the_store_is_the_output() {
    type StoreEdit = Box<dyn Fn(&Case, &Records, String) -> String>;
    let cases: Vec<(&str, StoreEdit, String)> = vec![
        (
            // P07: nothing published.
            "empty",
            Box::new(|_, r, g| g.replace(&r.publish, "")),
            "store: the store has no result @R@".into(),
        ),
        (
            // P09: a printed state that is not the record's.
            "state",
            Box::new(|c, r, g| {
                let nv = c.records("nv", &r.set, State::NotVerified, |_| {});
                g.replace(&r.publish, &nv.publish).replace(
                    &format!("out result {}\n", r.result),
                    &format!("out result {}\n", nv.result),
                )
            }),
            "store: the run printed state verified, its result record says not_verified".into(),
        ),
        (
            "edits",
            Box::new(|_, r, g| {
                g.replace(&format!("out edits {}", r.edits), &format!("out edits {}", hex(0x33)))
            }),
            format!("store: the run printed edits {}, its result record says @E@", hex(0x33)),
        ),
        (
            "declared",
            Box::new(|_, r, g| {
                g.replace(
                    &format!("out declared {}: rules 0, exempt 0\n", r.declared.as_ref().unwrap()),
                    "",
                )
            }),
            "store: the run printed declared none, its result record says @D@".into(),
        ),
        (
            "overlay",
            Box::new(|_, r, g| {
                g.replace(
                    &format!("out overlay {}", r.overlay.as_ref().unwrap()),
                    &format!("out overlay {}", hex(0x55)),
                )
            }),
            format!("store: the run printed overlay {}, its result record says @O@", hex(0x55)),
        ),
        (
            "plan",
            Box::new(|_, _, g| {
                g.replace(&format!("out plan {}", hex(0x11)), &format!("out plan {}", hex(0x12)))
            }),
            format!(
                "store: the run printed plan {}, its result record says {}",
                hex(0x12),
                hex(0x11)
            ),
        ),
        (
            "round",
            Box::new(|_, _, g| g.replace("out round 1\n", "out round 2\n")),
            "store: the run printed round 2, its result record says 1".into(),
        ),
        (
            "no-set",
            Box::new(|_, r, g| {
                g.replace(
                    &r.publish,
                    &r.publish.lines().skip(1).map(|l| format!("{l}\n")).collect::<String>(),
                )
            }),
            "store: the store has no edit set @E@".into(),
        ),
        (
            "no-declared",
            Box::new(|_, r, g| {
                g.replace(
                    &r.publish,
                    &r.publish
                        .lines()
                        .filter(|l| !l.starts_with("publish declared"))
                        .map(|l| format!("{l}\n"))
                        .collect::<String>(),
                )
            }),
            "store: the store has no declared changes @D@".into(),
        ),
        (
            "no-overlay",
            Box::new(|_, r, g| {
                g.replace(
                    &r.publish,
                    &r.publish
                        .lines()
                        .filter(|l| !l.starts_with("publish overlay"))
                        .map(|l| format!("{l}\n"))
                        .collect::<String>(),
                )
            }),
            "store: the store has no overlay @O@".into(),
        ),
        (
            "bad-set",
            Box::new(|_, r, g| {
                g.replacen(
                    "out plan",
                    &format!("write ../store/edits/{}.edts garbage\nout plan", r.edits),
                    2,
                )
            }),
            "store: the edit set @E@: ".into(),
        ),
        (
            "journal",
            Box::new(|_, _, g| {
                g.replacen("out plan", "write ../store/write.journal x\nout plan", 2)
            }),
            "store: the store holds write.journal: a write was left unfinished".into(),
        ),
    ];
    for (name, edit, want) in cases {
        let c = Case::new(name);
        let r = c.tree_records(State::Verified, |_| {});
        let script = edit(&c, &r, good_script(&r));
        c.write("test.txt", &format!("{TEST_TXT}oracle: no-determinism the store is changed\n"));
        c.write("pre/a.cpp", PRE);
        c.write("pre/fake.txt", &script);
        c.write("post/a.cpp", POST);
        c.write("expect.txt", &ids(&golden(&main_out(&r))));
        let want = want
            .replace("@R@", &r.result)
            .replace("@E@", &r.edits)
            .replace("@D@", r.declared.as_ref().unwrap())
            .replace("@O@", r.overlay.as_ref().unwrap());
        let o = c.run();
        assert!(fail_message(&o).starts_with(&want), "{name}: {o:?}");
        // The written tree is then unpermitted as well.
        assert!(fail_message(&o).contains("does not permit writing"), "{name}: {o:?}");
        // And --bless refuses.
        c.write("expect.txt", "stale\n");
        let o = c.run_with(None, true);
        assert!(fail_message(&o).starts_with("cannot bless: "), "{name}: {o:?}");
        assert_eq!(c.read("expect.txt").unwrap(), "stale\n", "{name}");
    }
}

// H3 of the second review (N3): the records are of this tree. Every file
// of the edit set and of the overlay is a file of pre/ under the tree's
// path, with pre/'s size and digest; and the overlay is of the result's
// edit set.
#[test]
fn s6_3_the_records_are_of_the_tree() {
    type Change = Box<dyn Fn(&Case, &mut EditSet, &mut Overlay)>;
    let cases: Vec<(&str, Change, String)> = vec![
        (
            "set-elsewhere",
            Box::new(|_, s, _| s.files[0].path = b"/elsewhere/a.cpp".to_vec()),
            "store: the edit set names /elsewhere/a.cpp, not a file of the test's tree".into(),
        ),
        (
            // The tree's path as a prefix of another directory's.
            "set-sibling",
            Box::new(|c, s, _| {
                s.files[0].path = format!("{}2/a.cpp", c.tree().display()).into_bytes();
            }),
            "store: the edit set names @T@2/a.cpp, not a file of the test's tree".into(),
        ),
        (
            "set-pre",
            Box::new(|_, s, _| s.files[0].content = d(9)),
            format!(
                "store: the edit set gives a.cpp the pre-image of size 41 digest {}, not pre/'s \
                 (size 41, digest {})",
                hex(9),
                content_digest(PRE.as_bytes())
            ),
        ),
        (
            "set-not-in-pre",
            Box::new(|c, s, _| s.files[0].path = c.tree_path("gone.cpp")),
            "store: the edit set names gone.cpp, which is not a file of pre/".into(),
        ),
        (
            "overlay-elsewhere",
            Box::new(|_, _, o| o.files[0].path = b"/elsewhere/a.cpp".to_vec()),
            "store: the overlay names /elsewhere/a.cpp, not a file of the test's tree".into(),
        ),
        (
            "overlay-pre",
            Box::new(|_, _, o| o.files[0].pre.size = 40),
            format!(
                "store: the overlay gives a.cpp the pre-image of size 40 digest {}, not pre/'s \
                 (size 41, digest {})",
                content_digest(PRE.as_bytes()),
                content_digest(PRE.as_bytes())
            ),
        ),
        (
            // R29 of the second review's mutations: a verified result over
            // a refused set.
            "set-refused",
            Box::new(|_, s, _| refuse(s)),
            "store: the result is verified and its edit set @E@ is not accepted".into(),
        ),
        (
            // N3 of the mutations: the overlay of another edit set.
            "overlay-other-set",
            Box::new(|_, _, o| o.edits = d(0x77)),
            format!("store: the overlay @O@ is of the edit set {}, the result's is @E@", hex(0x77)),
        ),
    ];
    for (name, change, want) in cases {
        let c = Case::new(name);
        let mut set = tree_set(&c);
        let mut ov = overlay_of(&c, &set);
        change(&c, &mut set, &mut ov);
        if !name.starts_with("overlay") {
            ov = overlay_of(&c, &set);
        }
        assert_eq!((set.validate(), ov.validate()), (Ok(()), Ok(())), "{name}");
        let r = c.records_ov("run", &set, State::Verified, |_| {}, &ov);
        c.write("test.txt", TEST_TXT);
        c.write("pre/a.cpp", PRE);
        c.write("pre/fake.txt", &good_script(&r));
        c.write("post/a.cpp", POST);
        c.write("expect.txt", &golden(&main_out(&r)));
        let want = want
            .replace("@T@", &c.tree().display().to_string())
            .replace("@E@", &r.edits)
            .replace("@O@", r.overlay.as_ref().unwrap());
        let o = c.run();
        assert!(fail_message(&o).starts_with(&want), "{name}: {o:?}");
        c.write("expect.txt", "stale\n");
        assert!(fail_message(&c.run_with(None, true)).starts_with("cannot bless: "), "{name}");
        assert_eq!(c.read("expect.txt").unwrap(), "stale\n", "{name}");
    }
}

// §6.3: --bless rewrites expect.txt and post/ and not test.txt; it refuses
// when the state or the exit status differ.
#[test]
fn s6_3_bless() {
    let (c, r) = standard("bless", TEST_TXT, |g| {
        g.replace(&post_write(), &format!("{}\nout written 1 file(s)", post_write()))
    });
    c.write("expect.txt", "stale\n");
    c.write("post/a.cpp", "old post\n");
    let txt = c.read("test.txt").unwrap();
    assert_eq!(c.run_with(None, true), Outcome::Pass);
    let mut lines = main_out(&r);
    lines.push("written 1 file(s)".into());
    let expect = golden(&lines);
    assert_eq!(c.read("expect.txt").unwrap(), expect);
    assert_eq!(c.read("post/a.cpp").unwrap(), POST);
    assert_eq!(c.read("test.txt").unwrap(), txt);
    // And the blessed test now passes without --bless.
    assert_eq!(c.run(), Outcome::Pass);
    // Without expect.txt, bless writes it; a plain run is an ERROR.
    std::fs::remove_file(c.dir().join("expect.txt")).unwrap();
    assert_eq!(c.run(), Outcome::Error("no expect.txt (`--bless` writes it)".into()));
    assert_eq!(c.run_with(None, true), Outcome::Pass);
    assert_eq!(c.read("expect.txt").unwrap(), expect);

    // A post/ file the run no longer changes is removed.
    let (c, _) = standard("bless-remove", TEST_TXT, |g| g);
    c.write("pre/b.cpp", "b\n");
    c.write("post/b.cpp", "b changed\n");
    assert_eq!(c.run_with(None, true), Outcome::Pass);
    assert!(!c.dir().join("post/b.cpp").exists());
    assert_eq!(c.read("post/a.cpp").unwrap(), POST);
    assert_eq!(c.run(), Outcome::Pass);
    // H2 of the second review (N2): a run that writes other bytes than the
    // overlay's post-image is not blessed into post/, though post/ was
    // made from the run; a mode the overlay does not give is not either.
    for (name, edit, want) in [
        (
            "bless-other",
            Box::new(|g: String| g.replace(&esc(POST), &esc(&POST.replace("g()", "h()"))))
                as ScriptEdit,
            "file a.cpp has size 41 digest ",
        ),
        (
            "bless-mode",
            Box::new(|g: String| {
                g.replace(&post_write(), &format!("{}\nchmod a.cpp 755", post_write()))
            }),
            "file a.cpp mode 755, pre/'s 644",
        ),
    ] {
        let (c, _) = standard(name, TEST_TXT, edit);
        c.write("post/a.cpp", "old post\n");
        let o = c.run_with(None, true);
        assert!(
            fail_message(&o).starts_with(&format!(
                "cannot bless: tree differs from the verified overlay: {want}"
            )),
            "{name}: {o:?}"
        );
        assert_eq!(c.read("post/a.cpp").unwrap(), "old post\n", "{name}");
    }

    for (name, edit, want) in [
        (
            "bless-state",
            Box::new(|g: String| {
                g.replace("out state verified\nwrite", "out state not_verified\nwrite")
            }) as ScriptEdit,
            "cannot bless: state not_verified, expected verified; store: the run printed state \
             not_verified, its result record says verified; the result does not permit writing \
             (spec/edits.md §8.5)",
        ),
        (
            "bless-status",
            Box::new(|g: String| {
                g.replacen(&post_write(), &format!("{}\nexit 3", post_write()), 2)
            }),
            "cannot bless: exit status 3, expected 0",
        ),
        (
            "bless-added",
            Box::new(|g: String| {
                g.replace(&post_write(), &format!("{}\nwrite new.cpp x", post_write()))
            }),
            "cannot bless: tree differs from the verified overlay: file new.cpp added",
        ),
        (
            "bless-dir",
            Box::new(|g: String| g.replace(&post_write(), &format!("{}\nmkdir e", post_write()))),
            "cannot bless: tree differs from the verified overlay: directory e added",
        ),
        (
            "bless-link",
            Box::new(|g: String| {
                g.replace(
                    &post_write(),
                    &format!("{}\nremove a.cpp\nsymlink x a.cpp", post_write()),
                )
            }),
            "cannot bless: tree differs from the verified overlay: a.cpp is a symbolic link, pre/'s is a file",
        ),
        (
            "bless-nothing",
            Box::new(|g: String| g.replace(&post_write(), "out state verified")),
            "cannot bless: tree differs from the verified overlay: permitted and not written: the overlay changes a.cpp, the tree is pre/",
        ),
    ] {
        let (c, _) = standard(name, TEST_TXT, edit);
        c.write("expect.txt", "stale\n");
        let o = c.run_with(None, true);
        assert_eq!(fail_message(&o), want, "{name}");
        assert_eq!(c.read("expect.txt").unwrap(), "stale\n", "{name}: nothing rewritten");
        assert_eq!(c.read("post/a.cpp").unwrap(), POST);
    }
    // H1 (N1): `post: none` under a result that permits a change, the run
    // writing or not.
    for (name, edit) in [
        ("bless-none", Box::new(|g: String| g) as ScriptEdit),
        (
            "bless-none-unwritten",
            Box::new(|g: String| g.replace(&post_write(), "out state verified")),
        ),
    ] {
        let (c, _) = standard(name, &format!("{TEST_TXT}post: none\n"), edit);
        std::fs::remove_dir_all(c.dir().join("post")).unwrap();
        c.write("expect.txt", "stale\n");
        assert_eq!(
            fail_message(&c.run_with(None, true)),
            "cannot bless: test.txt says `post: none`, and the result permits writing the \
             overlay's change to a.cpp: the test is malformed against its own record",
            "{name}"
        );
        assert!(!c.dir().join("post").exists());
        assert_eq!(c.read("expect.txt").unwrap(), "stale\n", "{name}");
    }
    // A result that does not permit writing, and a run that writes
    // nothing: bless asks for `post: none` (an `allow: errors` test may
    // write; its record, with residue, does not permit it).
    let vwr = "spec: harness §6.3\nrun: rename --from a::f --to g\n\
               state: verified_with_residue\nexit: 0\nallow: errors\noracle: no-mutation none\n";
    let c = Case::new("bless-ask-none");
    let path = c.tree_path("a.cpp");
    let r = c.tree_records(State::VerifiedWithResidue, |r| {
        r.residue = vec![residue_at(path, Category::NotCompiled, 0, 9)];
    });
    c.write("test.txt", vwr);
    c.write("pre/a.cpp", PRE);
    c.write("post/a.cpp", POST);
    c.write(
        "pre/fake.txt",
        &good_script(&r).replace(&format!("\nwrite a.cpp {}\n", esc(POST)), "\n"),
    );
    c.write("expect.txt", "stale\n");
    assert_eq!(
        fail_message(&c.run_with(None, true)),
        "cannot bless: the run wrote nothing: say `post: none` in test.txt"
    );
}

// F2 of the review (P01, R22): whether the run may write is
// `slip_verify::conclude::permits` over its records and the test's
// `allow` lines, never the expected state's name; the check and --bless
// refuse an unpermitted write.
#[test]
fn s6_3_write_without_permission() {
    // A verified result whose tally has a mismatch: the state's name says
    // verified, the record does not permit writing.
    let c = Case::new("unpermitted");
    let r = c.tree_records(State::Verified, |r| {
        r.tally.verified = 0;
        r.tally.mismatch = 1;
    });
    c.write("test.txt", TEST_TXT);
    c.write("pre/a.cpp", PRE);
    c.write("pre/fake.txt", &good_script(&r));
    c.write("post/a.cpp", POST);
    c.write("expect.txt", &golden(&main_out(&r)));
    assert_eq!(
        fail_message(&c.run()),
        "the tree was written, and the result (state verified) does not permit writing \
         (spec/edits.md §8.5): file a.cpp differs (first at byte 18)"
    );
    c.write("expect.txt", "stale\n");
    assert_eq!(
        fail_message(&c.run_with(None, true)),
        "cannot bless: the result does not permit writing (spec/edits.md §8.5)"
    );
    assert_eq!(c.read("expect.txt").unwrap(), "stale\n");

    // verified_with_residue: residue that is not a mention needs `allow:
    // residue`; with it, the record permits; a test with `allow: errors`
    // only may write, the record (residue, no error) does not permit.
    let vwr = "spec: harness §6.3\nrun: rename --from a::f --to g\nstate: verified_with_residue\n\
               oracle: no-mutation none\n";
    for (name, allow, pass) in
        [("vwr-residue", "allow: residue\n", true), ("vwr-errors", "allow: errors\n", false)]
    {
        let c = Case::new(name);
        let path = c.tree_path("a.cpp");
        let r = c.tree_records(State::VerifiedWithResidue, |r| {
            r.residue = vec![residue_at(path, Category::NotCompiled, 0, 9)];
        });
        c.write("test.txt", &format!("{vwr}{allow}"));
        c.write("pre/a.cpp", PRE);
        let post = format!("write a.cpp {}", esc(POST));
        c.write("pre/fake.txt", &good_script(&r).replace(&post, &format!("{post}\nexit 1")));
        c.write("post/a.cpp", POST);
        c.write("expect.txt", &golden(&main_out(&r)));
        let o = c.run();
        if pass {
            assert_eq!(o, Outcome::Pass, "{name}");
        } else {
            assert!(
                fail_message(&o).starts_with(
                    "the tree was written, and the result (state verified_with_residue) does not \
                     permit writing"
                ),
                "{name}: {o:?}"
            );
        }
    }

    // A not_verified test whose run writes; the same without the write
    // passes.
    let txt = "spec: harness §6.3\nrun: rename --from a::f --to g\nstate: not_verified\nexit: 0\n";
    let (c, r) = unwritten("nv-writes", txt, State::NotVerified);
    let script = c.read("pre/fake.txt").unwrap();
    let main = outs(&main_out(&r));
    c.write(
        "pre/fake.txt",
        &script.replacen(
            &format!("{}{main}", r.publish),
            &format!("{}{main}write a.cpp {}\n", r.publish, esc(POST)),
            1,
        ),
    );
    let o = c.run();
    assert_eq!(
        fail_message(&o),
        "tree: file a.cpp differs (first at byte 18); the tree was written, and the result \
         (state not_verified) does not permit writing (spec/edits.md §8.5): file a.cpp differs \
         (first at byte 18)"
    );
    let (c, _) = unwritten("nv-ok", txt, State::NotVerified);
    assert_eq!(c.run(), Outcome::Pass);
}

// 4(c) of the second review: what the runner needs of
// `slip_verify::conclude::permits`, the rule it shares with `slip`, as a
// table written from `spec/edits.md` §8.5 ("`--write` and `--patch` act
// only on ..."), not from the function.
#[test]
fn s6_3_permission_table() {
    use slip_model::edits::{Report as EditReport, Severity};
    use slip_model::editset::Reported;
    use slip_verify::conclude::{Allow as A, permits};
    type Make = Box<dyn Fn(&mut EditSet, &mut TransformResult)>;
    type Row = (&'static str, State, Make, Vec<(A, bool)>);
    let c = Case::new("permits");
    let none = A { residue: false, errors: false, partial: false };
    let residue = A { residue: true, ..none };
    let errors = A { errors: true, ..none };
    let partial = A { partial: true, ..none };
    let all = A { residue: true, errors: true, partial: true };
    let non_mention = residue_at(c.tree_path("a.cpp"), Category::NotCompiled, 0, 9);
    let mention = residue_at(c.tree_path("a.cpp"), Category::Mention, 0, 9);
    let rows: Vec<Row> = vec![
        ("verified", State::Verified, Box::new(|_, _| {}), vec![(none, true), (all, true)]),
        (
            "residue",
            State::VerifiedWithResidue,
            Box::new(move |_, r| r.residue = vec![non_mention.clone()]),
            vec![(none, false), (errors, false), (residue, true), (all, true)],
        ),
        (
            // Row 4 needs a reason; a mention is none.
            "mention only",
            State::VerifiedWithResidue,
            Box::new(move |_, r| r.residue = vec![mention.clone()]),
            vec![(residue, false), (all, false)],
        ),
        (
            "error report",
            State::VerifiedWithResidue,
            Box::new(|s, r| {
                s.reports = vec![Reported {
                    report: EditReport {
                        place: None,
                        severity: Severity::Error,
                        message: b"x".to_vec(),
                        attached: false,
                    },
                    observers: 1,
                    first: vec![d(0xa0)],
                }];
                r.tally.error_reports = 1;
            }),
            vec![(none, false), (residue, false), (errors, true), (all, true)],
        ),
        ("not_verified", State::NotVerified, Box::new(|_, _| {}), vec![(all, false)]),
        ("incomplete", State::Incomplete, Box::new(|_, _| {}), vec![(all, false)]),
        (
            "partial",
            State::Verified,
            Box::new(|_, r| r.partial = true),
            vec![(none, false), (residue, false), (partial, true)],
        ),
        (
            "another set",
            State::Verified,
            Box::new(|_, r| r.edits = d(0x44)),
            vec![(none, false), (all, false)],
        ),
        (
            "another round",
            State::Verified,
            Box::new(|s, _| s.round = 2),
            vec![(none, false), (all, false)],
        ),
        ("a refused set", State::Refused, Box::new(|s, _| refuse(s)), vec![(all, false)]),
    ];
    for (name, state, make, expect) in rows {
        let mut set = tree_set(&c);
        let mut r = result_of(state, d(0), d(1), d(2), 2);
        make(&mut set, &mut r);
        if r.edits == d(0) {
            r.edits = formats::content_id(&set.to_bytes()).unwrap();
        }
        assert_eq!(r.validate(), Ok(()), "{name}");
        for (allow, want) in expect {
            assert_eq!(permits(&r, &set, allow), want, "{name}: {allow:?}");
        }
    }
}

// F3 of the review (P05): a run that may write and writes nothing fails
// against its post/; with `post: none` it passes, and the oracles that
// need a written tree are skipped and counted.
#[test]
fn s6_3_a_run_that_writes_nothing() {
    // H2, H1 of the second review (N1): a result that permits writing a
    // change, and a run that writes nothing, fails against the overlay,
    // with `post: none` or without.
    let (c, _) = standard("nothing", TEST_TXT, |g| g.replace(&post_write(), "out state verified"));
    assert_eq!(
        fail_message(&c.run()),
        "tree differs from the verified overlay: permitted and not written: the overlay changes \
         a.cpp, the tree is pre/"
    );
    let (c, _) = standard("nothing-none-changed", &format!("{TEST_TXT}post: none\n"), |g| {
        g.replace(&post_write(), "out state verified")
    });
    std::fs::remove_dir_all(c.dir().join("post")).unwrap();
    assert_eq!(
        fail_message(&c.run()),
        "test.txt says `post: none`, and the result permits writing the overlay's change to \
         a.cpp: the test is malformed against its own record"
    );
    // An overlay that changes no file: `post: none` is the test's word.
    let (c, _) = standard_ov(
        "nothing-none",
        &format!("{TEST_TXT}post: none\n"),
        &[("a.cpp", PRE, PRE)],
        |g| g.replace(&post_write(), "out state verified"),
    );
    std::fs::remove_dir_all(c.dir().join("post")).unwrap();
    let r = c.report(None);
    assert_eq!(r.outcome, Outcome::Pass);
    assert!(!r.clang_skipped, "nothing written: not a skip for want of a compiler");
    assert_eq!(
        skips(&r),
        [
            (Oracle::Clang, "the tree was not written".to_owned()),
            (Oracle::Back, "the tree was not written".to_owned())
        ]
    );
    assert!(c.log("back/store").is_empty());
    // `post: none`, an overlay that changes nothing, and a run that
    // writes: the tree differs from the overlay.
    let (c, _) = standard_ov(
        "nothing-wrote",
        &format!("{TEST_TXT}post: none\n"),
        &[("a.cpp", PRE, PRE)],
        |g| g,
    );
    std::fs::remove_dir_all(c.dir().join("post")).unwrap();
    assert_eq!(
        fail_message(&c.run()),
        "tree differs from the verified overlay: file a.cpp differs from pre/, and the overlay \
         does not change it"
    );
    // A result that does not permit writing: `post: none` (or no post/) is
    // all a test that may write can say.
    let vwr = "spec: harness §6.3\nrun: rename --from a::f --to g\n\
               state: verified_with_residue\nexit: 0\nallow: errors\npost: none\noracle: no-mutation none\n";
    let c = Case::new("nothing-unpermitted");
    let path = c.tree_path("a.cpp");
    let r = c.tree_records(State::VerifiedWithResidue, |r| {
        r.residue = vec![residue_at(path, Category::NotCompiled, 0, 9)];
    });
    c.write("test.txt", vwr);
    c.write("pre/a.cpp", PRE);
    c.write(
        "pre/fake.txt",
        &good_script(&r).replace(&format!("\nwrite a.cpp {}\n", esc(POST)), "\n"),
    );
    c.write("expect.txt", &golden(&main_out(&r)));
    assert_eq!(c.run(), Outcome::Pass);
}

// §6: usage and input tests compare the status and the output; no state.
#[test]
fn s6_3_usage_and_input() {
    let txt = "spec: harness §6.3\nrun: rename --from a::f\nstate: usage\n";
    let c = Case::new("usage");
    c.write("test.txt", txt);
    c.write("pre/a.cpp", PRE);
    c.write("pre/fake.txt", "== rename *\nerr slip: --to is required\nexit 2\n");
    c.write("expect.txt", "");
    let r = c.report(None);
    assert_eq!(r.outcome, Outcome::Pass);
    // The determinism oracle ran; the others are skipped, with reasons.
    assert_eq!(c.log("determinism/store").len(), 1);
    assert!(!c.work().join("back").exists());
    assert_eq!(
        skips(&r),
        [
            (Oracle::Clang, "the tree was not written".to_owned()),
            (Oracle::Back, "the tree was not written".to_owned()),
            (Oracle::Verify, "the run has no result".to_owned()),
            (Oracle::Mutation, "the run has no result".to_owned()),
        ]
    );
    let c = Case::new("input");
    c.write("test.txt", &txt.replace("usage", "input"));
    c.write("pre/a.cpp", PRE);
    c.write("pre/fake.txt", "== rename *\nexit 2\n");
    c.write("expect.txt", "");
    assert_eq!(fail_message(&c.run()), "exit status 2, expected 3");
    // A usage run that prints a result fails on the structure.
    c.write(
        "pre/fake.txt",
        &format!("== rename *\nout result {}\nout state refused\nexit 3\n", hex(1)),
    );
    assert_eq!(
        fail_message(&c.run()),
        "output: output line 2: a `state` line that is neither the edit set's nor the result's"
    );
}

// §6: KILLED, never masked by xfail.
#[test]
fn s6_killed() {
    let txt = format!("{TEST_TXT}xfail: known\n");
    let (c, _) = standard("killed", &txt, |_| "== rename *\nout plan x\nkill\n".into());
    match c.run() {
        Outcome::Killed(m) => assert!(m.contains("killed by signal 9"), "{m}"),
        o => panic!("{o:?}"),
    }
}

// F6 of the review: each invocation has a timeout (600 s, or `timeout:`);
// at its end the process group is killed and the test is KILLED, also
// when a grandchild holds the output open. Every potentially blocking call
// runs under [`within_backstop`] (`rx.recv_timeout`, WP-263 SF-1) so a
// hang backstop fires *while* the call is blocked rather than only after
// it returns.

/// Result of running a blocking call on a worker thread with a real hang
/// backstop (`rx.recv_timeout`, WP-263 SF-1).
enum Backstop<T> {
    Done(T),
    Hung { handle: std::thread::JoinHandle<()>, rx: std::sync::mpsc::Receiver<T> },
}

fn run_with_backstop<T: Send + 'static>(
    backstop: std::time::Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> Backstop<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let out = f();
        let _ = tx.send(out);
    });
    match rx.recv_timeout(backstop) {
        Ok(val) => {
            let _ = handle.join();
            Backstop::Done(val)
        }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Backstop::Hung { handle, rx },
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => match handle.join() {
            Ok(()) => panic!("backstop worker exited without sending a value"),
            Err(payload) => std::panic::resume_unwind(payload),
        },
    }
}

fn within_backstop<T: Send + 'static>(
    backstop: std::time::Duration,
    msg: &str,
    f: impl FnOnce() -> T + Send + 'static,
) -> T {
    match run_with_backstop(backstop, f) {
        Backstop::Done(v) => v,
        Backstop::Hung { .. } => panic!("{msg}"),
    }
}

const CLEANUP_TOKEN_ENV: &str = "SLIP_TRANSFORM_CLEANUP_TOKEN";

fn next_cleanup_token(tag: &str) -> String {
    static NEXT_TOKEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let seq = NEXT_TOKEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // test-scratch: atomic sequence: this process marker includes the invocation counter.
    format!("{tag}-{}-{seq}", std::process::id())
}

fn proc_state_and_pgrp(pid: &str) -> Option<(char, String)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = stat.rsplit_once(") ")?.1;
    let mut fields = rest.split_ascii_whitespace();
    let state = fields.next()?.chars().next()?;
    let _ppid = fields.next()?;
    let pgrp = fields.next()?.to_owned();
    Some((state, pgrp))
}

fn proc_state(pid: &str) -> Option<char> {
    proc_state_and_pgrp(pid).map(|(st, _)| st)
}

fn proc_is_dead(pid: &str) -> bool {
    proc_state(pid).is_none_or(|c| matches!(c, 'Z' | 'X' | 'x'))
}

fn proc_cmdline_contains(pid: &str, needle: &[u8]) -> bool {
    std::fs::read(format!("/proc/{pid}/cmdline"))
        .is_ok_and(|bytes| bytes.windows(needle.len()).any(|w| w == needle))
}

fn proc_environ_contains(pid: &str, needle: &[u8]) -> bool {
    std::fs::read(format!("/proc/{pid}/environ"))
        .is_ok_and(|bytes| bytes.windows(needle.len()).any(|w| w == needle))
}

fn wait_proc_dead(pid: &str, label: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_mins(1);
    let mut ended = proc_is_dead(pid);
    while !ended && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
        ended = proc_is_dead(pid);
    }
    assert!(ended, "{label} {pid} still runs (state: {:?})", proc_state(pid));
}

fn force_kill_group(pgid: &str) {
    let _ = Command::new(xtask::transform::run::kill_program())
        .args(["-KILL", "--", &format!("-{pgid}")])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

fn force_kill_pid(pid: &str) {
    let _ = Command::new(xtask::transform::run::kill_program())
        .args(["-KILL", pid])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> &str {
    payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
        .unwrap_or("")
}

/// WP-263 FR2 N-3: asserts `res` panicked with `expected` (exact or substring),
/// re-raising any other panic payload so unexpected assertion failures are
/// never swallowed by `catch_unwind`.
fn expect_panic_exact<T>(res: std::thread::Result<T>, expected: &str) {
    match res {
        Ok(_) => panic!("expected panic `{expected}`, but closure succeeded"),
        Err(payload) => {
            if panic_message(&*payload) != expected {
                std::panic::resume_unwind(payload);
            }
        }
    }
}

fn expect_panic_contains<T>(res: std::thread::Result<T>, expected: &str) {
    match res {
        Ok(_) => panic!("expected panic containing `{expected}`, but closure succeeded"),
        Err(payload) => {
            if !panic_message(&*payload).contains(expected) {
                std::panic::resume_unwind(payload);
            }
        }
    }
}

/// Provenance check for [`GroupCleanup`] (WP-263 FR2 N-1 & N-2): identifies
/// processes belonging to this exact test run so unrelated/recycled PIDs are
/// never signalled, even when a group's leader has already been reaped.
enum GroupIdentity {
    /// Per-test unique `SLIP_TRANSFORM_CLEANUP_TOKEN=<id>` inherited by the
    /// leader and every descendant in the process group.
    EnvToken(Vec<u8>),
    /// Per-test unique canonical working directory (`c.tree()`) plus expected
    /// command line (used for `run_one`, which sets `current_dir(&c.tree())`).
    WorkDirAndCmdline { dir: PathBuf, cmdline: &'static [u8] },
}

impl GroupIdentity {
    fn from_token(token: &str) -> Self {
        Self::EnvToken(format!("{CLEANUP_TOKEN_ENV}={token}\0").into_bytes())
    }

    fn matches(&self, pid: &str) -> bool {
        match self {
            Self::EnvToken(needle) => proc_environ_contains(pid, needle),
            Self::WorkDirAndCmdline { dir, cmdline } => {
                std::fs::read_link(format!("/proc/{pid}/cwd")).is_ok_and(|cwd| cwd == *dir)
                    && proc_cmdline_contains(pid, cmdline)
            }
        }
    }
}

/// Returns true if any live (non-`Z`/`X`/`x`) member of process group `pg`
/// matches `identity` — checking `pg` itself first, and scanning `/proc` when
/// the leader has already been reaped (WP-263 FR2 N-2).
fn group_has_matching_live_member(pg: &str, identity: &GroupIdentity) -> bool {
    if let Some((st, pgrp)) = proc_state_and_pgrp(pg)
        && !matches!(st, 'Z' | 'X' | 'x')
        && pgrp == pg
        && identity.matches(pg)
    {
        return true;
    }
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return false;
    };
    for entry in rd.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str() else {
            continue;
        };
        if !pid.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Some((st, pgrp)) = proc_state_and_pgrp(pid)
            && !matches!(st, 'Z' | 'X' | 'x')
            && pgrp == pg
            && identity.matches(pid)
        {
            return true;
        }
    }
    false
}

/// RAII cleanup so a stopped or surviving process group (or grandchild) is
/// always killed on unwind (e.g. when a backstop fires or an assertion fails).
///
/// WP-263 FR2 N-1 + N-2: verifies provenance via [`GroupIdentity`] (per-test
/// env token or per-test canonical `cwd` + cmdline) before sending any signal,
/// and restores group kill for leaderless groups whose live members still match
/// this test's provenance. Passing paths send zero signals; unrelated/recycled
/// PIDs are spared.
struct GroupCleanup {
    pgid_file: Option<PathBuf>,
    pid_file: Option<PathBuf>,
    identity: GroupIdentity,
}

impl GroupCleanup {
    fn group(group_file: PathBuf, grandchild_file: Option<PathBuf>, token: &str) -> Self {
        Self {
            pgid_file: Some(group_file),
            pid_file: grandchild_file,
            identity: GroupIdentity::from_token(token),
        }
    }

    fn grandchild_with_token(grandchild_file: PathBuf, token: &str) -> Self {
        Self {
            pgid_file: None,
            pid_file: Some(grandchild_file),
            identity: GroupIdentity::from_token(token),
        }
    }

    fn grandchild_in_dir(
        grandchild_file: PathBuf,
        work_dir: PathBuf,
        cmdline_needle: &'static [u8],
    ) -> Self {
        Self {
            pgid_file: None,
            pid_file: Some(grandchild_file),
            identity: GroupIdentity::WorkDirAndCmdline { dir: work_dir, cmdline: cmdline_needle },
        }
    }
}

impl Drop for GroupCleanup {
    fn drop(&mut self) {
        let recorded_pg = self
            .pgid_file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());

        if let Some(pg) = &recorded_pg
            && group_has_matching_live_member(pg, &self.identity)
        {
            force_kill_group(pg);
        }

        if let Some(pf) = &self.pid_file
            && let Ok(raw) = std::fs::read_to_string(pf)
        {
            let pid = raw.trim();
            if !pid.is_empty()
                && let Some((st, pgrp)) = proc_state_and_pgrp(pid)
                && !matches!(st, 'Z' | 'X' | 'x')
                && recorded_pg.as_deref().is_none_or(|pg| pgrp == pg)
                && self.identity.matches(pid)
            {
                force_kill_pid(pid);
            }
        }
    }
}

/// Independent fallback cleanup guard (WP-263 FR2 F-1 / F-4) placed *outside*
/// `catch_unwind` in tests of `GroupCleanup` itself: does not share code with
/// `GroupCleanup::drop` or `force_kill_*`, so even when a mutant makes
/// `GroupCleanup::drop` a no-op or turns its kill into signal 0, zero stray
/// processes survive the test failure.
struct FallbackTokenCleanup {
    needle: Vec<u8>,
}

impl FallbackTokenCleanup {
    fn new(token: &str) -> Self {
        Self { needle: format!("{CLEANUP_TOKEN_ENV}={token}\0").into_bytes() }
    }
}

impl Drop for FallbackTokenCleanup {
    fn drop(&mut self) {
        // test-scratch: not a path: the PID identifies the process or group this case checks.
        let own_pg = proc_state_and_pgrp(&std::process::id().to_string()).map(|(_, pg)| pg);
        let Ok(rd) = std::fs::read_dir("/proc") else {
            return;
        };
        let mut killed = Vec::new();
        for entry in rd.flatten() {
            let name = entry.file_name();
            let Some(pid) = name.to_str() else {
                continue;
            };
            if !pid.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            if let Some((st, pgrp)) = proc_state_and_pgrp(pid)
                && !matches!(st, 'Z' | 'X' | 'x')
                && proc_environ_contains(pid, &self.needle)
            {
                if own_pg.as_deref() != Some(pgrp.as_str()) {
                    let _ = Command::new(xtask::transform::run::kill_program())
                        .args(["-KILL", "--", &format!("-{pgrp}")])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                    let _ = Command::new(xtask::transform::run::kill_program())
                        .args(["-CONT", "--", &format!("-{pgrp}")])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
                let _ = Command::new(xtask::transform::run::kill_program())
                    .args(["-KILL", pid])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
                killed.push(pid.to_owned());
            }
        }
        let dl = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while killed.iter().any(|p| !proc_is_dead(p)) && std::time::Instant::now() < dl {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

/// Independent 60 s watchdog for `-STOP` backstop tests (WP-263 FR2 F-3):
/// if a broken `run_with_backstop` (mutant R1) blocks in `handle.join()` on a
/// stopped child, the watchdog sends `SIGKILL` + `SIGCONT` to the recorded group
/// after `after` so the test fails cleanly in ~60 s instead of hanging forever.
/// Cancelled immediately on drop in passing runs.
struct GroupWatchdog {
    cancel: Option<std::sync::mpsc::Sender<()>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl GroupWatchdog {
    fn start(pgid_file: PathBuf, token: &str, after: std::time::Duration) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let identity = GroupIdentity::from_token(token);
        let handle = std::thread::spawn(move || {
            if matches!(rx.recv_timeout(after), Err(std::sync::mpsc::RecvTimeoutError::Timeout))
                && let Ok(raw) = std::fs::read_to_string(&pgid_file)
            {
                let pg = raw.trim();
                if !pg.is_empty() && group_has_matching_live_member(pg, &identity) {
                    let _ = Command::new(xtask::transform::run::kill_program())
                        .args(["-KILL", "--", &format!("-{pg}")])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                    let _ = Command::new(xtask::transform::run::kill_program())
                        .args(["-CONT", "--", &format!("-{pg}")])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
            }
        });
        Self { cancel: Some(tx), handle: Some(handle) }
    }
}

impl Drop for GroupWatchdog {
    fn drop(&mut self) {
        if let Some(tx) = self.cancel.take() {
            let _ = tx.send(());
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// A kill program that stops the process group (`-STOP`) instead of killing it,
/// recording the group id to `pgid_file` and exiting 0.
fn make_stop_kill_program(f: &Fixture, name: &str, pgid_file: &Path) -> PathBuf {
    let p = f.path(name);
    common::write_executable(
        &p,
        format!(
            "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n\
             pg=${{3#-}}\n\
             '{kill}' -STOP -- \"-$pg\"\n\
             printf '%s' \"$pg\" > '{pg}'\n\
             exit 0\n",
            kill = xtask::transform::run::kill_program(),
            pg = pgid_file.display(),
        ),
    )
    .unwrap();
    p
}

#[derive(Clone, Copy)]
enum FakeState {
    /// Fake has already ended (`Z`/`X`/gone) while grandchild holds stdout open.
    Ended,
    /// Both fake and grandchild are live when the group kill fires (WP-263 N-1).
    Alive,
}

#[test]
fn s6_timeout() {
    let txt = format!("{TEST_TXT}timeout: 1\nxfail: known\n");
    let (c, _) = standard("sleeps", &txt, |_| "== rename *\nout plan x\nsleep 120\n".into());
    match within_backstop(
        std::time::Duration::from_mins(1),
        "s6_timeout hung (60s backstop)",
        move || c.run(),
    ) {
        Outcome::Killed(m) => assert!(
            m.starts_with("`slip rename --from a::f --to g")
                && m.ends_with("did not end within 1 s; its process group was killed"),
            "{m}"
        ),
        o => panic!("{o:?}"),
    }
    // The fake ends at once; its grandchild keeps standard output open.
    // KILLED whether or not the deadline came before the fake reached
    // `spawn-sleep`; that the group kill takes the grandchild is shown
    // below, with the kill held until the grandchild runs.
    // WP-263 SF-2b + FR2 N-1: `_grandchild_cleanup` is declared AFTER `c` so on
    // failure (e.g. mutant M4 leaving `sleep 120` alive) it verifies the live
    // process's `cwd == c.tree()` and cmdline `sleep 120` BEFORE `c`'s
    // `Fixture::drop` removes the tree.
    let (c, _) = standard("grandchild", &txt, |_| {
        "== rename *\nout plan x\nspawn-sleep 120 pid.txt\nexit 0\n".into()
    });
    let _grandchild_cleanup =
        GroupCleanup::grandchild_in_dir(c.tree().join("pid.txt"), c.tree(), b"sleep\x00120\0");
    let test = c.test();
    let work = c.work();
    let outcome = within_backstop(
        std::time::Duration::from_mins(1),
        "s6_timeout grandchild hung (60s backstop)",
        move || run_one(&test, Path::new(FAKE), &work, None, false),
    );
    assert!(matches!(outcome, Outcome::Killed(m) if m.ends_with("its process group was killed")));
    // WP-262: the kill at the deadline takes the whole group, including a
    // grandchild that holds standard output open after the fake ended. The
    // verdict must not depend on how fast the fake reaches `spawn-sleep`
    // (under load the deadline came first, and there was no `pid.txt`), so
    // the kill program the run is given holds the kill until the fake has
    // written the grandchild's pid and ended. A fake slow before or after
    // `spawn-sleep` (2 s, past the 1 s timeout) shows it.
    for (k, (before, after)) in [("", ""), ("sleep 2\n", ""), ("", "sleep 2\n")].iter().enumerate()
    {
        let script =
            format!("== rename *\nout plan x\n{before}spawn-sleep 300 pid.txt\n{after}exit 0\n");
        held_group_kill(&c, k, &script, FakeState::Ended);
    }
    // The default.
    assert_eq!(standard("default-timeout", TEST_TXT, |g| g).0.test().timeout, 600);
}

// WP-263 N-1: held variants that kill the process group while BOTH the fake
// and the grandchild are live (`sleep 300` after `spawn-sleep`, longer than
// every backstop here, with and without a 2 s pre-delay before `spawn-sleep`).
// Verifies that `run_bounded_with` kills and reaps the live fake AND kills
// its live grandchild in the same process group.
#[test]
fn s6_timeout_held_live_fake_and_grandchild() {
    let txt = format!("{TEST_TXT}timeout: 1\nxfail: known\n");
    let (c, _) = standard("live-both", &txt, |g| g);
    for (k, before) in ["", "sleep 2\n"].iter().enumerate() {
        let script = format!(
            "== rename *\nout plan x\n{before}spawn-sleep 300 pid.txt\nsleep 300\nexit 0\n"
        );
        held_group_kill(&c, k, &script, FakeState::Alive);
    }
}

/// Runs the fake with `script` under [`run_bounded_with`] (1 s), its kill
/// program a wrapper of the real one that waits (a hang backstop of 60 s)
/// until `pid.txt` is written, the grandchild runs, and the fake is in
/// `fake_state` ([`FakeState::Ended`] or [`FakeState::Alive`]); then asserts
/// that both the fake and the grandchild are dead. The grandchild (and live
/// fake) sleeps 300 s, longer than every backstop here, so one the kill
/// missed is seen running.
fn held_group_kill(c: &Case, k: usize, script: &str, fake_state: FakeState) {
    let dir = c.root.join(format!("held-{k}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("fake.txt"), script).unwrap();
    let grandchild_file = dir.join("pid.txt");
    let group_file = dir.join("pgid.txt");
    let held = dir.join("held");
    let token = next_cleanup_token(&format!("held-{k}"));
    let _cleanup = GroupCleanup::group(group_file.clone(), Some(grandchild_file.clone()), &token);
    let kill = c.root.join(format!("bin/held-kill-{k}"));
    let fake_cond = match fake_state {
        FakeState::Ended => r#"dead "$pg""#,
        FakeState::Alive => r#"! dead "$pg""#,
    };
    common::write_executable(
        &kill,
        format!(
            "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\n\
             dead() {{ case \"$(cat /proc/$1/stat 2>/dev/null)\" in\n\
             ''|*') Z '*|*') X '*|*') x '*) return 0;; esac; return 1; }}\n\
             pg=${{3#-}}\nprintf '%s' \"$pg\" > '{pg}'\ni=0\n\
             while [ $i -lt 6000 ]; do\n\
             if [ -s '{p}' ] && {fake_cond} && ! dead \"$(cat '{p}')\"; then : > '{h}'; break; fi\n\
             i=$((i+1)); sleep 0.01\n\
             done\nexec '{kill}' \"$@\"\n",
            pg = group_file.display(),
            p = grandchild_file.display(),
            h = held.display(),
            kill = xtask::transform::run::kill_program(),
        ),
    )
    .unwrap();
    let mut cmd = Command::new(FAKE);
    cmd.args(["rename", "--store"])
        .arg(dir.join("store"))
        .current_dir(&dir)
        .env(CLEANUP_TOKEN_ENV, &token);
    let kill_for_thread = kill.clone();
    let got = within_backstop(
        std::time::Duration::from_mins(2),
        &format!("{k}: held run hung (120s backstop)"),
        move || run_bounded_with(cmd, std::time::Duration::from_secs(1), &kill_for_thread),
    );
    assert!(matches!(got, Err(Bounded::TimedOut { group: true })), "{k}: {got:?}");
    assert!(
        held.exists(),
        "{k}: the kill was not held for the expected fake and live grandchild state"
    );
    let leader = std::fs::read_to_string(&group_file).unwrap();
    let grandchild = std::fs::read_to_string(&grandchild_file).unwrap();
    wait_proc_dead(leader.trim(), &format!("{k}: the fake"));
    wait_proc_dead(grandchild.trim(), &format!("{k}: the grandchild"));
}

// WP-263 SF-1 + FR2 F-3: when the kill program sends `-STOP` instead of `-KILL`
// and exits 0, `run_bounded_with` blocks forever in `child.wait()`. The thread
// hang backstop MUST fire while the call is blocked (not hang), and each part
// has a 60 s watchdog that SIGKILLs + SIGCONTs the stopped group so a broken
// `run_with_backstop` (mutant R1) fails cleanly at ~60 s with zero strays.
#[test]
fn s6_timeout_backstop_fires_when_kill_stops_instead_of_killing() {
    let f = Fixture::empty("transform-stop-kill");

    // Part 1: verify `run_with_backstop` returns `Hung` while `run_bounded_with`
    // is blocked on the stopped group, then kill the stopped group and verify
    // `run_bounded_with` unblocks cleanly.
    let pgid_file = f.path("stopped1.pid");
    let token1 = next_cleanup_token("stop-kill-1");
    let _fallback1 = FallbackTokenCleanup::new(&token1);
    let _cleanup1 = GroupCleanup::group(pgid_file.clone(), None, &token1);
    let _watchdog1 =
        GroupWatchdog::start(pgid_file.clone(), &token1, std::time::Duration::from_mins(1));
    let stop_kill = make_stop_kill_program(&f, "bin/stop-kill-1", &pgid_file);
    let tok1_child = token1.clone();
    let (handle, rx) = match run_with_backstop(std::time::Duration::from_secs(1), move || {
        let mut cmd = Command::new("sleep");
        cmd.arg("300").env(CLEANUP_TOKEN_ENV, tok1_child);
        run_bounded_with(cmd, std::time::Duration::from_millis(200), &stop_kill)
    }) {
        Backstop::Done(got) => panic!("expected hang backstop to fire on -STOP kill, got {got:?}"),
        Backstop::Hung { handle, rx } => (handle, rx),
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_mins(1);
    let pg = loop {
        if let Ok(s) = std::fs::read_to_string(&pgid_file) {
            let s = s.trim().to_owned();
            if !s.is_empty() && proc_state(&s) == Some('T') {
                break s;
            }
        }
        assert!(
            std::time::Instant::now() < deadline,
            "hung waiting for -STOP kill program to stop the child"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert!(
        matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)),
        "run_bounded_with returned while process group {pg} was still stopped"
    );
    force_kill_group(&pg);
    let got = rx
        .recv_timeout(std::time::Duration::from_mins(1))
        .expect("run_bounded_with hung even after SIGKILL to stopped group");
    let _ = handle.join();
    assert!(matches!(got, Err(Bounded::TimedOut { group: true })), "{got:?}");
    wait_proc_dead(&pg, "stopped group leader");

    // Part 2: verify `within_backstop` (the exact helper used by `s6_timeout`)
    // fails cleanly by panicking instead of hanging.
    let pgid_file2 = f.path("stopped2.pid");
    let token2 = next_cleanup_token("stop-kill-2");
    let _fallback2 = FallbackTokenCleanup::new(&token2);
    let _cleanup2 = GroupCleanup::group(pgid_file2.clone(), None, &token2);
    let _watchdog2 =
        GroupWatchdog::start(pgid_file2.clone(), &token2, std::time::Duration::from_mins(1));
    let stop_kill2 = make_stop_kill_program(&f, "bin/stop-kill-2", &pgid_file2);
    let tok2_child = token2.clone();
    let panicked = std::panic::catch_unwind(move || {
        within_backstop(std::time::Duration::from_secs(1), "stop-kill backstop fired", move || {
            let mut cmd = Command::new("sleep");
            cmd.arg("300").env(CLEANUP_TOKEN_ENV, tok2_child);
            run_bounded_with(cmd, std::time::Duration::from_millis(200), &stop_kill2)
        })
    });
    expect_panic_contains(panicked, "stop-kill backstop fired");
    let deadline2 = std::time::Instant::now() + std::time::Duration::from_mins(1);
    while std::fs::read_to_string(&pgid_file2).is_ok_and(|s| s.trim().is_empty())
        || !pgid_file2.exists()
    {
        assert!(
            std::time::Instant::now() < deadline2,
            "hung waiting for stop-kill-2 to record pgid"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let pg2 = std::fs::read_to_string(&pgid_file2).unwrap();
    force_kill_group(pg2.trim());
    wait_proc_dead(pg2.trim(), "stopped group leader 2");
}

// WP-263 FR1 MF-1 + FR2 F-1/F-3/F-4/N-3 (kills R2, GC-sig0-group, GC-sig0-pid,
// and R1 cleanly in ~60 s with 0 strays):
// `GroupCleanup` alone MUST kill a stopped process group and a live grandchild
// when the scope unwinds on panic. Exact panic payloads are matched (N-3) so
// unexpected panics (such as R1 failing the `Backstop::Hung` check) re-raise.
#[test]
fn s6_timeout_group_cleanup_kills_on_unwind() {
    // 1. Stopped group leader killed solely by `GroupCleanup::drop` on unwind.
    let f = Fixture::empty("transform-group-cleanup");
    let pgid_file = f.path("stopped.pid");
    let token = next_cleanup_token("gc-unwind-group");
    let _fallback = FallbackTokenCleanup::new(&token);
    let watchdog =
        GroupWatchdog::start(pgid_file.clone(), &token, std::time::Duration::from_mins(1));
    let kill = make_stop_kill_program(&f, "bin/stop-kill", &pgid_file);
    let pf = pgid_file.clone();
    let tok_inner = token.clone();
    let unwound = std::panic::catch_unwind(move || {
        let _cleanup = GroupCleanup::group(pf.clone(), None, &tok_inner);
        let tok_cmd = tok_inner.clone();
        let hung = run_with_backstop(std::time::Duration::from_secs(1), move || {
            let mut cmd = Command::new("sleep");
            cmd.arg("300").env(CLEANUP_TOKEN_ENV, tok_cmd);
            run_bounded_with(cmd, std::time::Duration::from_millis(200), &kill)
        });
        assert!(matches!(hung, Backstop::Hung { .. }), "the -STOP kill must hang the call");
        let deadline = std::time::Instant::now() + std::time::Duration::from_mins(1);
        loop {
            let s = std::fs::read_to_string(&pf).unwrap_or_default();
            if !s.trim().is_empty() && proc_state(s.trim()) == Some('T') {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "the group never stopped");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the backstop fired");
    });
    // Cancel the R1 watchdog before checking `wait_proc_dead`, so it cannot
    // kill a process that a broken `GroupCleanup` (R2 / signal-0) left alive.
    drop(watchdog);
    expect_panic_exact(unwound, "the backstop fired");
    let pg = std::fs::read_to_string(&pgid_file).unwrap();
    wait_proc_dead(pg.trim(), "GroupCleanup left the stopped group leader");

    // 2. SF-2b / F-4 shape: `GroupCleanup::grandchild_with_token` kills a
    // matching live grandchild on unwind (kills GC-sig0-pid with 0 strays).
    let gc_pid_file = f.path("gc.pid");
    let gc_token = next_cleanup_token("gc-unwind-pid");
    let _gc_fallback = FallbackTokenCleanup::new(&gc_token);
    let mut gc_child = Command::new("sleep")
        .arg("300")
        .env(CLEANUP_TOKEN_ENV, &gc_token)
        .stdin(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let gc_pid = gc_child.id().to_string();
    let gc_needle = format!("{CLEANUP_TOKEN_ENV}={gc_token}\0").into_bytes();
    let dl = std::time::Instant::now() + std::time::Duration::from_mins(1);
    while !proc_environ_contains(&gc_pid, &gc_needle) {
        assert!(std::time::Instant::now() < dl, "hung waiting for /proc/{gc_pid}/environ");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    std::fs::write(&gc_pid_file, &gc_pid).unwrap();
    let gc_pf = gc_pid_file.clone();
    let gc_tok_inner = gc_token.clone();
    let unwound_gc = std::panic::catch_unwind(move || {
        let _cleanup = GroupCleanup::grandchild_with_token(gc_pf, &gc_tok_inner);
        panic!("simulated assertion failure");
    });
    expect_panic_exact(unwound_gc, "simulated assertion failure");
    wait_proc_dead(&gc_pid, "GroupCleanup::grandchild_with_token left grandchild alive");
    let _ = gc_child.wait();
}

/// Ends `child` with `SIGTERM` (if still alive) and returns the signal it died
/// of: `Some(9)` means something else sent `SIGKILL` first, `Some(15)` means it
/// was still alive and spared.
fn end_and_signal(mut child: std::process::Child) -> Option<i32> {
    use std::os::unix::process::ExitStatusExt as _;
    if matches!(child.try_wait(), Ok(None)) {
        let _ = Command::new(xtask::transform::run::kill_program())
            .args(["-TERM", &child.id().to_string()])
            .status();
    }
    child.wait().unwrap().signal()
}

fn spawn_sleep_leader(arg: &str) -> std::process::Child {
    use std::os::unix::process::CommandExt as _;
    let mut c = Command::new("sleep");
    c.arg(arg).process_group(0).stdin(std::process::Stdio::null());
    c.spawn().unwrap()
}

fn wait_sleep_running(pid: &str) {
    let dl = std::time::Instant::now() + std::time::Duration::from_mins(1);
    while !proc_cmdline_contains(pid, b"sleep\0") {
        assert!(std::time::Instant::now() < dl, "{pid} never exec'd sleep");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

// WP-263 FR2 N-1 (from `review-probes/263r1`): the pgid file names a live
// group leader NOT belonging to the guarded run (the shape of a recycled PID).
// `GroupCleanup::group` MUST spare it (`sig == Some(15)`).
#[test]
fn s6_timeout_group_cleanup_spares_an_unrelated_group_leader() {
    let f = Fixture::empty("transform-recycled-leader");
    let pgid_file = f.path("pgid.txt");
    let other = spawn_sleep_leader("300");
    let other_pid = other.id().to_string();
    wait_sleep_running(&other_pid);
    std::fs::write(&pgid_file, &other_pid).unwrap();
    let token = next_cleanup_token("unrelated-leader");
    drop(GroupCleanup::group(pgid_file, None, &token));
    let sig = end_and_signal(other);
    assert_eq!(sig, Some(15), "GroupCleanup::group SIGKILLed unrelated group leader {other_pid}");
}

// WP-263 FR2 N-1 (from `review-probes/263r1`): an unrelated `sleep 120` in a
// different working directory (and without this guard's token) MUST be spared
// by `GroupCleanup::grandchild_in_dir` and `GroupCleanup::grandchild_with_token`.
#[test]
fn s6_timeout_grandchild_only_spares_an_unrelated_sleep_120() {
    let f = Fixture::empty("transform-recycled-gc");
    let pid_file = f.path("pid.txt");
    let other = spawn_sleep_leader("120");
    let other_pid = other.id().to_string();
    wait_sleep_running(&other_pid);
    std::fs::write(&pid_file, &other_pid).unwrap();
    let guarded_dir = f.path("guarded-tree");
    std::fs::create_dir_all(&guarded_dir).unwrap();
    drop(GroupCleanup::grandchild_in_dir(
        pid_file.clone(),
        guarded_dir.canonicalize().unwrap(),
        b"sleep\x00120\0",
    ));
    let token = next_cleanup_token("unrelated-gc");
    drop(GroupCleanup::grandchild_with_token(pid_file, &token));
    let sig = end_and_signal(other);
    assert_eq!(sig, Some(15), "grandchild cleanup SIGKILLed unrelated `sleep 120` {other_pid}");
}

// WP-263 FR2 N-2 (from `review-probes/263r1`): once the group leader has exited
// and been reaped, `GroupCleanup::group` MUST still kill live members of that
// recorded group that carry this test's provenance token (not listed in
// `pid_file`), while still sparing unrelated groups.
#[test]
fn s6_timeout_group_cleanup_kills_members_after_leader_is_reaped() {
    use std::os::unix::process::CommandExt as _;
    let f = Fixture::empty("transform-leaderless");
    let pgid_file = f.path("pgid.txt");
    let token = next_cleanup_token("leaderless-group");
    let _fallback = FallbackTokenCleanup::new(&token);
    let mut leader = Command::new("sh");
    leader
        .args(["-c", "read -r _"])
        .process_group(0)
        .env(CLEANUP_TOKEN_ENV, &token)
        .stdin(std::process::Stdio::piped());
    let mut leader = leader.spawn().unwrap();
    let pg = leader.id();
    let mut member = Command::new("sleep");
    member
        .arg("300")
        .process_group(i32::try_from(pg).unwrap())
        .env(CLEANUP_TOKEN_ENV, &token)
        .stdin(std::process::Stdio::null());
    let member = member.spawn().unwrap();
    let member_pid = member.id().to_string();
    wait_sleep_running(&member_pid);
    drop(leader.stdin.take());
    leader.wait().unwrap();
    assert!(proc_is_dead(&pg.to_string()));
    std::fs::write(&pgid_file, pg.to_string()).unwrap();
    drop(GroupCleanup::group(pgid_file, None, &token));
    let sig = end_and_signal(member);
    assert_eq!(
        sig,
        Some(9),
        "GroupCleanup left group {pg} member {member_pid} alive (leader reaped)"
    );
}

// WP-263 FR1 SF-3 + FR2 F-3 (kills mutant R1): `run_with_backstop` and
// `within_backstop` MUST fire *while* the call is still blocked — both for a
// channel-blocked worker and for a stopped (`-STOP`) child process (F-3 variant
// probe). Independent 60 s watchdogs release/kill the blocked call so R1 fails
// cleanly at ~60 s instead of hanging forever.
#[test]
fn s6_timeout_backstop_fires_before_the_call_returns() {
    // 1. Channel-blocked worker under `run_with_backstop`.
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let watchdog_tx = release_tx.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_mins(1));
        let _ = watchdog_tx.send(());
    });
    let got = run_with_backstop(std::time::Duration::from_millis(100), move || {
        let _ = release_rx.recv();
        "released"
    });
    let _ = release_tx.send(());
    match got {
        Backstop::Hung { handle, rx } => {
            assert_eq!(rx.recv_timeout(std::time::Duration::from_mins(1)), Ok("released"));
            handle.join().unwrap();
        }
        Backstop::Done(v) => panic!("the backstop did not fire while the call blocked: {v}"),
    }

    // 2. Channel-blocked worker under `within_backstop`.
    let (send_unblock, recv_unblock) = std::sync::mpsc::channel::<()>();
    let watchdog_unblock = send_unblock.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_mins(1));
        let _ = watchdog_unblock.send(());
    });
    let res = std::panic::catch_unwind(move || {
        within_backstop(std::time::Duration::from_millis(100), "within_backstop fired", move || {
            let _ = recv_unblock.recv();
            "released"
        })
    });
    let _ = send_unblock.send(());
    expect_panic_exact(res, "within_backstop fired");

    // 3. Class F-3 variant probe: stopped (not sleeping) child whose wait
    // blocks forever until the 60 s watchdog SIGKILLs + SIGCONTs its group.
    let f = Fixture::empty("transform-backstop-stopped-child");
    let pgid_file = f.path("stopped.pid");
    let token = next_cleanup_token("backstop-stopped");
    let _fallback = FallbackTokenCleanup::new(&token);
    let _watchdog =
        GroupWatchdog::start(pgid_file.clone(), &token, std::time::Duration::from_mins(1));
    let stop_kill = make_stop_kill_program(&f, "bin/stop-kill", &pgid_file);
    let tok_child = token.clone();
    let got_stopped = run_with_backstop(std::time::Duration::from_secs(1), move || {
        let mut cmd = Command::new("sleep");
        cmd.arg("300").env(CLEANUP_TOKEN_ENV, tok_child);
        run_bounded_with(cmd, std::time::Duration::from_millis(200), &stop_kill)
    });
    match got_stopped {
        Backstop::Hung { handle, rx } => {
            let dl = std::time::Instant::now() + std::time::Duration::from_mins(1);
            let pg = loop {
                if let Ok(s) = std::fs::read_to_string(&pgid_file) {
                    let s = s.trim().to_owned();
                    if !s.is_empty() && proc_state(&s) == Some('T') {
                        break s;
                    }
                }
                assert!(std::time::Instant::now() < dl, "stopped child never reached state T");
                std::thread::sleep(std::time::Duration::from_millis(10));
            };
            force_kill_group(&pg);
            let done = rx
                .recv_timeout(std::time::Duration::from_mins(1))
                .expect("stopped child did not unblock after SIGKILL");
            handle.join().unwrap();
            assert!(matches!(done, Err(Bounded::TimedOut { group: true })), "{done:?}");
            wait_proc_dead(&pg, "backstop stopped child");
        }
        Backstop::Done(v) => {
            panic!("the backstop did not fire while waiting on a stopped child: {v:?}")
        }
    }
}

// 4(a) of the second review: with no `kill` program (or one that fails),
// the child alone is killed, the wait ends, and the timeout says the group
// was not killed.
#[test]
fn s6_timeout_without_a_kill_program() {
    for kill in ["/nonexistent/kill", "/bin/false"] {
        let got = within_backstop(
            std::time::Duration::from_mins(1),
            "run_bounded_with hung (60s backstop)",
            move || {
                let mut cmd = Command::new("sleep");
                cmd.arg("120");
                run_bounded_with(cmd, std::time::Duration::from_millis(200), Path::new(kill))
            },
        );
        assert!(matches!(got, Err(Bounded::TimedOut { group: false })), "{kill}: {got:?}");
    }
    let got = within_backstop(
        std::time::Duration::from_mins(1),
        "run_bounded_with (/bin/kill) hung (60s backstop)",
        || {
            let mut cmd = Command::new("sleep");
            cmd.arg("120");
            run_bounded_with(cmd, std::time::Duration::from_millis(200), Path::new("/bin/kill"))
        },
    );
    assert!(matches!(got, Err(Bounded::TimedOut { group: true })), "{got:?}");
}

// §6: xfail turns FAIL into XFAIL and PASS into XPASS; an ERROR stays.
#[test]
fn s6_xfail() {
    let txt = format!("{TEST_TXT}xfail: the rename is not written yet\n");
    let (c, _) =
        standard("xfail", &txt, |g| g.replace("out map: selected 1", "out map: selected 2"));
    assert_eq!(c.run(), Outcome::XFail);
    let (c, _) = standard("xpass", &txt, |g| g);
    assert_eq!(c.run(), Outcome::XPass);
    let (c, _) = standard("xerror", &txt, |g| g);
    std::fs::remove_file(c.dir().join("expect.txt")).unwrap();
    assert!(matches!(c.run(), Outcome::Error(_)));
}

// §6.3: the work directory must be <target>/transform/<area>/<name>; it is
// removed and made again for each run.
#[test]
fn s6_3_work_directory() {
    let (c, _) = standard("workdir", TEST_TXT, |g| g);
    let t = c.test();
    for bad in [
        c.root.join("target/other/rename/workdir"),
        c.root.join("target/transform/rename/other"),
        c.root.join("target/transform/area/workdir"),
        c.root.join("target/transform/rename/../rename/workdir"),
        PathBuf::from("target/transform/rename/workdir"),
        c.dir().join("transform/rename/workdir"),
    ] {
        match run_one(&t, Path::new(FAKE), &bad, None, false) {
            Outcome::Error(m) => {
                assert!(m.starts_with("the work directory"), "{}: {m}", bad.display());
            }
            o => panic!("{}: {o:?}", bad.display()),
        }
    }
    assert!(!c.root.join("target/other").exists());
    // A stale file in the work directory is gone after a run.
    std::fs::create_dir_all(c.work()).unwrap();
    std::fs::write(c.work().join("stale"), "x").unwrap();
    assert_eq!(c.run(), Outcome::Pass);
    assert!(!c.work().join("stale").exists());
}

// ---------------------------------------------------------------- oracles (§6.4)

// §6.4 determinism: a different id, output or written tree with -j 1
// fails; no-determinism.
#[test]
fn s6_4_determinism() {
    // Another result under -j 1.
    let c = Case::new("det");
    let r = c.tree_records(State::Verified, |_| {});
    let other = c.records("other2", &r.set, State::Verified, |t| {
        t.tally = Tally { selected: 2, verified: 2, ..Tally::default() };
    });
    let j1 = format!(
        "== rename * -j 1\n{}{}write a.cpp {}\n",
        other.publish,
        outs(&main_out(&other)),
        esc(POST)
    );
    c.write("test.txt", TEST_TXT);
    c.write("pre/a.cpp", PRE);
    c.write("pre/fake.txt", &format!("{j1}{}", good_script(&r)));
    c.write("post/a.cpp", POST);
    c.write("expect.txt", &golden(&main_out(&r)));
    let o = c.run();
    let m = fail_message(&o);
    assert!(
        m.starts_with(&format!(
            "determinism: the result id is {} with -j 1, {} with -j 2",
            other.result, r.result
        )),
        "{m}"
    );
    assert!(m.contains("determinism: with -j 1, output line 9"), "{m}");
    let (c, r) = standard("det-out", TEST_TXT, |g| g);
    let j1 = format!(
        "== rename * -j 1\n{}{}out extra\nwrite a.cpp {}\n",
        r.publish,
        outs(&main_out(&r)),
        esc(POST)
    );
    c.write("pre/fake.txt", &format!("{j1}{}", good_script(&r)));
    assert_eq!(
        fail_message(&c.run()),
        "determinism: with -j 1, output line 11: expected the end, got `extra`"
    );
    let (c, r) = standard("det-exit", TEST_TXT, |g| g);
    let j1 = format!("== rename * -j 1\n{}{}exit 1\n", r.publish, outs(&main_out(&r)));
    c.write("pre/fake.txt", &format!("{j1}{}", c.read("pre/fake.txt").unwrap()));
    let m = c.run();
    assert!(
        fail_message(&m).starts_with("determinism: exit status 1 with -j 1, 0 with -j 2"),
        "{m:?}"
    );
    // F7 (P06): the same output and a different tree.
    let (c, r) = standard("det-tree", TEST_TXT, |g| g);
    let j1 = format!(
        "== rename * -j 1\n{}{}write a.cpp {}\n",
        r.publish,
        outs(&main_out(&r)),
        esc(&format!("{POST}// -j 1\n"))
    );
    c.write("pre/fake.txt", &format!("{j1}{}", good_script(&r)));
    assert_eq!(
        fail_message(&c.run()),
        format!(
            "determinism: the tree written with -j 1 is not the first run's: file a.cpp differs \
             (first at byte {})",
            POST.len()
        )
    );
    // Each store's path is the same `@STORE@`.
    let line = "out more (slip dump @STORE@/edits/x.edts)\n";
    let (c, r) = standard("det-store", TEST_TXT, |g| {
        g.replace("out round 1\n", &format!("out round 1\n{line}"))
    });
    let mut lines = main_out(&r);
    lines.insert(3, "more (slip dump @STORE@/edits/x.edts)".into());
    c.write("expect.txt", &golden(&lines));
    assert_eq!(c.run(), Outcome::Pass);
    // Turned off.
    let (c, r) = standard(
        "det-off",
        &format!("{TEST_TXT}oracle: no-determinism j1 is known to differ\n"),
        |g| g,
    );
    let j1 = format!("== rename * -j 1\n{}exit 1\n", outs(&main_out(&r)));
    c.write("pre/fake.txt", &format!("{j1}{}", good_script(&r)));
    let rep = c.report(None);
    assert_eq!(rep.outcome, Outcome::Pass);
    assert!(c.log("determinism/store").is_empty());
    assert!(rep.notes.contains(&Note {
        oracle: Oracle::Determinism,
        off: true,
        reason: "j1 is known to differ".into()
    }));
}

// §6.4 verify: slip check over the run's own edit set gives the run's
// result; no-verify; F4: it runs for verified and verified_with_residue
// results only, and is a counted skip otherwise.
#[test]
fn s6_4_verify() {
    let (c, r) = standard("verify", TEST_TXT, |g| g);
    let script = c.read("pre/fake.txt").unwrap();
    c.write(
        "pre/fake.txt",
        &script.replace(
            &format!("== check 0\nout result {}", r.result),
            &format!("== check 0\nout result {}", hex(0x67)),
        ),
    );
    assert_eq!(
        fail_message(&c.run()),
        format!("verify: slip check gives result {}, the run {}", hex(0x67), r.result)
    );
    c.write(
        "pre/fake.txt",
        &script.replace(
            &format!("== check 0\nout result {}\n", r.result),
            "== check 0\nerr no\nexit 3\n",
        ),
    );
    assert_eq!(fail_message(&c.run()), "verify: slip check printed no result line (exit 3): no");
    // The state check printed is the record's.
    c.write(
        "pre/fake.txt",
        &script.replace(
            &format!("== check 0\nout result {}\nout state verified", r.result),
            &format!("== check 0\nout result {}\nout state not_verified", r.result),
        ),
    );
    assert_eq!(
        fail_message(&c.run()),
        "verify: slip check printed state not_verified, its result record says verified"
    );
    // Its output's structure.
    c.write(
        "pre/fake.txt",
        &script.replace(
            &format!("== check 0\nout result {}\n", r.result),
            &format!("== check 0\nout result {0}\nout result {0}\n", r.result),
        ),
    );
    assert_eq!(
        fail_message(&c.run()),
        "verify: slip check's output: the output has 2 `result` lines"
    );
    let (c, _) = standard("verify-off", &format!("{TEST_TXT}oracle: no-verify none\n"), |g| {
        g.replace("== check 0", "== check 9")
    });
    assert_eq!(c.run(), Outcome::Pass);
    assert_eq!(c.log("store").len(), 1, "no check ran");
    // A not_verified, an incomplete and a refused result run no check
    // (P10, P11), and say so.
    for (name, state) in [
        ("verify-nv", State::NotVerified),
        ("verify-inc", State::Incomplete),
        ("verify-ref", State::Refused),
    ] {
        let txt = format!(
            "spec: harness §6.4\nrun: rename --from a::f --to g\nstate: {}\nexit: 0\n",
            state.name()
        );
        let (c, _) = unwritten(name, &txt, state);
        let r = c.report(None);
        assert_eq!(r.outcome, Outcome::Pass, "{name}");
        assert_eq!(c.log("store").len(), 1, "{name}");
        let why = format!("the result is {}", state.name());
        assert_eq!(
            skips(&r)[2..],
            [(Oracle::Verify, why.clone()), (Oracle::Mutation, why)],
            "{name}"
        );
    }
}

// §6.4 back: the inverse ends in the same state and leaves pre/; no-back.
#[test]
fn s6_4_back() {
    let first = format!("write a.cpp {}\n== rename *\n", esc(PRE));
    let (c, _) = standard("back", TEST_TXT, |g| {
        g.replacen(&first, &format!("write a.cpp {}\n== rename *\n", esc("int y;\n")), 1)
    });
    assert_eq!(
        fail_message(&c.run()),
        "back: the tree is not pre/ again: file a.cpp differs (first at byte 0)"
    );
    let (c, _) = standard("back-state", TEST_TXT, |g| {
        g.replacen("out state verified\n", "out state not_verified\n", 1)
    });
    assert_eq!(
        fail_message(&c.run()),
        "back: `rename --from a::g --to f` ends in state not_verified, the run in verified"
    );
    let (c, _) = standard(
        "back-off",
        &format!("{TEST_TXT}oracle: no-back the inverse is ambiguous\n"),
        |g| g.replacen(&first, "exit 1\n== rename *\n", 1),
    );
    assert_eq!(c.run(), Outcome::Pass);
    assert!(c.log("back/store").is_empty());
    // A run that has no inverse cannot be judged.
    let (c, _) = standard(
        "back-none",
        &TEST_TXT.replace("--from a::f --to g", "--from a::f --to b::g"),
        |g| g,
    );
    assert!(
        matches!(c.run(), Outcome::Error(m) if m.starts_with("the back oracle has no inverse"))
    );
    assert_eq!(
        cmdline::inverse(
            &["rename", "--from", "::a::b::f", "--to", "g", "--kind", "function"].map(String::from)
        ),
        Some(
            ["rename", "--from", "::a::b::g", "--to", "f", "--kind", "function"]
                .map(String::from)
                .to_vec()
        )
    );
    assert_eq!(
        cmdline::inverse(&["rename", "--from", "f", "--to", "g"].map(String::from)),
        Some(["rename", "--from", "g", "--to", "f"].map(String::from).to_vec())
    );
    assert_eq!(cmdline::inverse(&["rename", "--from", "f"].map(String::from)), None);
    assert_eq!(
        cmdline::inverse(&["rename", "--from", "f", "--to", "g", "--to", "h"].map(String::from)),
        None
    );

    // WP-160 item 3: back accepts verified <-> verified_with_residue modulo
    // residue on one side, and still rejects not_verified / refused.
    let (c, _) = standard("back-res-reverse", TEST_TXT, |g| {
        g.replacen("out state verified\n", "out state verified_with_residue\n", 1)
    });
    assert_eq!(c.run(), Outcome::Pass, "forward verified + backward verified_with_residue passes");

    let res_txt = "spec: harness §6.4\nrun: rename --from a::f --to g\n\
                   state: verified_with_residue\nallow: residue\n\
                   oracle: no-mutation the case answers no mutated check\n";
    let c = Case::new("back-res-forward");
    let set = tree_set(&c);
    let r = c.records_ov(
        "run",
        &set,
        State::VerifiedWithResidue,
        |res| {
            res.residue.push(Residue {
                category: Category::NotCompiled,
                file: c.tree().join("a.cpp").to_str().unwrap().as_bytes().to_vec(),
                lo: 0,
                hi: 1,
                line: 1,
                column: 1,
                reasons: 0,
            });
        },
        &overlay_with(&c, &set, &[("a.cpp", PRE, POST)]),
    );
    // Forward is verified_with_residue (exit 1); inverse (`--from a::g`) ends verified (exit 0).
    let script = good_script(&r)
        .replacen("out state verified_with_residue\n", "out state verified\n", 1)
        .replacen("== check 0\n", "exit 1\n== check 0\n", 1);
    c.write("test.txt", res_txt);
    c.write("pre/a.cpp", PRE);
    c.write("pre/fake.txt", &script);
    c.write("post/a.cpp", POST);
    c.write("expect.txt", &golden(&main_out(&r)));
    assert_eq!(c.run(), Outcome::Pass, "forward verified_with_residue + backward verified passes");

    // Still fails if backward is refused.
    let (c, _) = standard("back-refused", TEST_TXT, |g| {
        g.replacen("out state verified\n", "out state refused\n", 1)
    });
    assert_eq!(
        fail_message(&c.run()),
        "back: `rename --from a::g --to f` ends in state refused, the run in verified"
    );
}

/// A stand-in clang that logs `<dir> <args>`, rejects a main file that
/// holds `CLANG_REJECTS`, and with `-MF <file>` writes there that it read
/// its main file (`dep: <file>`).
fn fake_clang(c: &Case) -> PathBuf {
    let p = c.root.join("bin/clang");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let log = c.root.join("clang.log");
    common::write_executable(
        &p,
        format!(
            "#!/bin/sh\nPATH=/usr/bin:/bin\n[ \"$1\" = --probe ] && exit 0\necho \"$(pwd -P) $*\" >> '{}'\n\
             prev=; mf=; for a in \"$@\"; do [ \"$prev\" = -c ] && f=$a; [ \"$prev\" = -MF ] && mf=$a; prev=$a; done\n\
             if grep -q CLANG_REJECTS \"$f\"; then echo \"$f: rejected\" >&2; exit 1; fi\n\
             [ -n \"$mf\" ] && printf 'dep: %s \\\\\\n  %s\\n' \"$f\" \"$CLANG_ALSO\" > \"$mf\"\nexit 0\n",
            log.display()
        ),
    )
    .unwrap();
    p
}

// §6.4 clang: on the pre-image (ERROR) and on the written tree (FAIL),
// with the compiler replaced and -fsyntax-only added; skipped and counted
// without one; no-clang. The item-13 rule: every file the run changed is
// read by some command (from its -MD dependency file), else FAIL.
#[test]
fn s6_4_clang() {
    let (c, _) = standard("clang", TEST_TXT, |g| g);
    let clang = fake_clang(&c);
    let r = c.report(Some(&clang));
    assert_eq!(r.outcome, Outcome::Pass);
    assert!(!r.clang_skipped && skips(&r).is_empty(), "{r:?}");
    let (t, w) = (c.tree(), c.work());
    let (t, w) = (t.display(), w.display());
    let line = format!(
        "{t} --no-default-config -std=c++20 -I{t} -I{t}/dep -c a.cpp -fsyntax-only -fno-crash-diagnostics"
    );
    assert_eq!(
        std::fs::read_to_string(c.root.join("clang.log")).unwrap(),
        format!("{line}\n{line} -MD -MF {w}/clang/0.d -MT dep\n")
    );

    let (c, _) = standard("clang-pre", TEST_TXT, |g| g);
    c.write("pre/a.cpp", &format!("{PRE}// CLANG_REJECTS\n"));
    c.write("post/a.cpp", &format!("{POST}// x\n"));
    let clang = fake_clang(&c);
    match c.run_with(Some(&clang), false) {
        Outcome::Error(m) => {
            assert!(m.starts_with("the pre-image is not accepted by clang: `"), "{m}");
        }
        o => panic!("{o:?}"),
    }
    assert!(c.log("store").is_empty(), "the run never started");
    // An ERROR is never blessed away.
    c.write("expect.txt", "stale\n");
    assert!(matches!(c.run_with(Some(&clang), true), Outcome::Error(_)));
    assert_eq!(c.read("expect.txt").unwrap(), "stale\n");

    let post = format!("{POST}// CLANG_REJECTS\n");
    let (c, _) = standard_ov("clang-post", TEST_TXT, &[("a.cpp", PRE, &post)], |g| {
        g.replace(&esc(POST), &esc(&post))
    });
    c.write("post/a.cpp", &post);
    let clang = fake_clang(&c);
    let o = c.run_with(Some(&clang), false);
    assert!(fail_message(&o).starts_with("clang: the written tree is not accepted: `"), "{o:?}");
    assert!(fail_message(&o).contains("a.cpp: rejected"), "{o:?}");

    // P08: a changed file that no command read.
    let txt = format!("{TEST_TXT}oracle: no-back the inverse keeps b.h\n");
    let (c, _) = standard_ov(
        "clang-unread",
        &txt,
        &[("a.cpp", PRE, POST), ("b.h", "b\n", "changed")],
        |g| g.replace(&post_write(), &format!("{}\nwrite b.h changed", post_write())),
    );
    c.write("pre/b.h", "b\n");
    c.write("post/b.h", "changed");
    let clang = fake_clang(&c);
    assert_eq!(
        fail_message(&c.run_with(Some(&clang), false)),
        "clang: post-image not compiled: b.h"
    );
    // A file the dependency file names (with a space, as `\ `) counts.
    assert_eq!(
        parse_depfile("dep: a.cpp \\\n  my\\ inc/b.h x$$y.h\n"),
        ["a.cpp", "my inc/b.h", "x$y.h"]
    );

    // Turned off: no clang runs, nothing is counted as skipped.
    let (c, _) =
        standard("clang-off", &format!("{TEST_TXT}oracle: no-clang kiln extension\n"), |g| g);
    let clang = fake_clang(&c);
    let r = c.report(Some(&clang));
    assert_eq!((r.outcome, r.clang_skipped), (Outcome::Pass, false));
    let r = c.report(None);
    assert!(!r.clang_skipped);
    assert!(!c.root.join("clang.log").exists());
    assert!(r.notes.iter().any(|n| n.oracle == Oracle::Clang && n.off));
}

// §6.4 / §11.5 / WP-167: clang invocations isolate TMPDIR inside `<work>/clang/tmp`
// (cleaned up with the case) and pass `-fno-crash-diagnostics`; a crashing clang
// is reported as ERROR (pre-image) or FAIL (post-image) and leaves zero entries in
// the inherited TMPDIR given to `cargo xtask transform`.
#[test]
fn s6_4_clang_tmp_isolated_and_crash_reported() {
    let (c, _) = standard("clang-tmp-pass", TEST_TXT, |g| g);
    let isolated_tmp = c.root.join("isolated-tmp");
    std::fs::create_dir_all(&isolated_tmp).unwrap();

    // Stand-in clang that requires `-fno-crash-diagnostics`, writes a marker
    // file into `$TMPDIR`, and succeeds normally.
    let clang_ok = c.root.join("bin/clang-tmp");
    std::fs::create_dir_all(clang_ok.parent().unwrap()).unwrap();
    common::write_executable(
        &clang_ok,
        "#!/bin/sh\n\
         [ \"$1\" = --probe ] && exit 0\n\
         [ \"$2\" = --version ] && { echo 'fake clang 19'; exit 0; }\n\
         no_crash=; prev=; mf=; f=\n\
         for a in \"$@\"; do\n\
           [ \"$a\" = -fno-crash-diagnostics ] && no_crash=1\n\
           [ \"$prev\" = -c ] && f=$a\n\
           [ \"$prev\" = -MF ] && mf=$a\n\
           prev=$a\n\
         done\n\
         [ -n \"$no_crash\" ] || { echo 'missing -fno-crash-diagnostics' >&2; exit 99; }\n\
         if [ -n \"$f\" ] && [ -f \"$f\" ]; then\n\
           while IFS= read -r line; do\n\
             case \"$line\" in *'not an int'*) exit 1 ;; esac\n\
           done < \"$f\"\n\
         fi\n\
         : > \"$TMPDIR/main-deadbe.cpp\"\n\
         [ -n \"$mf\" ] && printf 'dep: %s\\n' \"$f\" > \"$mf\"\n\
         exit 0\n",
    )
    .unwrap();

    let (code, out, err) = xtask_env(
        &c.root,
        &["--slip", FAKE],
        &[("TMPDIR", isolated_tmp.to_str().unwrap()), ("SLIP_CLANG", clang_ok.to_str().unwrap())],
    );
    assert_eq!(code, Some(0), "stdout:\n{out}\nstderr:\n{err}");
    let leaked: Vec<_> = std::fs::read_dir(&isolated_tmp)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.file_name()))
        .collect();
    assert!(leaked.is_empty(), "xtask transform leaked into inherited TMPDIR: {leaked:?}");
    assert!(!c.work().exists(), "passing test work dir should be removed");

    // Stand-in clang that simulates a crash (exit 139) and writes to `$TMPDIR`
    // when triggered by `CLANG_CRASH` in the source file.
    let make_crash_clang = |case: &Case| -> PathBuf {
        let p = case.root.join("bin/clang-crash");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        common::write_executable(
            &p,
            "#!/bin/sh\n\
             [ \"$1\" = --probe ] && exit 0\n\
             [ \"$2\" = --version ] && { echo 'fake clang 19'; exit 0; }\n\
             prev=; mf=; f=\n\
             for a in \"$@\"; do\n\
               [ \"$prev\" = -c ] && f=$a\n\
               [ \"$prev\" = -MF ] && mf=$a\n\
               prev=$a\n\
             done\n\
             crash=\n\
             while IFS= read -r line; do\n\
               case \"$line\" in *'not an int'*) exit 1 ;; esac\n\
               case \"$line\" in *CLANG_CRASH*) crash=1 ;; esac\n\
             done < \"$f\"\n\
             if [ -n \"$crash\" ]; then\n\
               : > \"$TMPDIR/main-crash0.cpp\"\n\
               echo 'clang++-19: error: clang frontend command failed with exit code 139' >&2\n\
               exit 139\n\
             fi\n\
             [ -n \"$mf\" ] && printf 'dep: %s\\n' \"$f\" > \"$mf\"\n\
             exit 0\n",
        )
        .unwrap();
        p
    };

    // Crash on pre-image -> ERROR with exit 139 + stderr, nothing in isolated TMPDIR.
    let (c_pre, _) = standard("clang-crash-pre", TEST_TXT, |g| g);
    c_pre.write("pre/a.cpp", &format!("{PRE}// CLANG_CRASH\n"));
    c_pre.write("post/a.cpp", &format!("{POST}// x\n"));
    let crash_pre = make_crash_clang(&c_pre);
    let iso_pre = c_pre.root.join("isolated-tmp");
    std::fs::create_dir_all(&iso_pre).unwrap();
    let (code, out, _) = xtask_env(
        &c_pre.root,
        &["--slip", FAKE],
        &[("TMPDIR", iso_pre.to_str().unwrap()), ("SLIP_CLANG", crash_pre.to_str().unwrap())],
    );
    assert_eq!(code, Some(1), "{out}");
    assert!(out.contains("ERROR rename/clang-crash-pre:"), "{out}");
    assert!(out.contains("exit 139"), "{out}");
    assert!(out.contains("clang frontend command failed"), "{out}");
    assert!(std::fs::read_dir(&iso_pre).unwrap().next().is_none());

    // Crash on post-image -> FAIL with exit 139 + stderr, nothing in isolated TMPDIR.
    let post = format!("{POST}// CLANG_CRASH\n");
    let (c_post, _) = standard_ov("clang-crash-post", TEST_TXT, &[("a.cpp", PRE, &post)], |g| {
        g.replace(&esc(POST), &esc(&post))
    });
    c_post.write("post/a.cpp", &post);
    let crash_post = make_crash_clang(&c_post);
    let iso_post = c_post.root.join("isolated-tmp");
    std::fs::create_dir_all(&iso_post).unwrap();
    let (code, out, _) = xtask_env(
        &c_post.root,
        &["--slip", FAKE],
        &[("TMPDIR", iso_post.to_str().unwrap()), ("SLIP_CLANG", crash_post.to_str().unwrap())],
    );
    assert_eq!(code, Some(1), "{out}");
    assert!(out.contains("FAIL rename/clang-crash-post:"), "{out}");
    assert!(out.contains("exit 139"), "{out}");
    assert!(out.contains("clang frontend command failed"), "{out}");
    assert!(std::fs::read_dir(&iso_post).unwrap().next().is_none());
}

// §6.4: the compiler is $SLIP_CLANG, else clang++-19, else clang++ on PATH.
#[test]
fn s6_4_find_clang() {
    let f = Fixture::empty("findclang");
    let (a, b) = (f.path("a"), f.path("b"));
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    let executable = |path: &Path| {
        std::fs::write(path, "").unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    executable(&b.join("clang++"));
    let path = std::env::join_paths([&a, &b]).unwrap();
    let env = |vars: Vec<(&'static str, std::ffi::OsString)>| {
        move |n: &str| vars.iter().find(|(k, _)| *k == n).map(|(_, v)| v.clone())
    };
    assert_eq!(find_clang(&env(vec![("PATH", path.clone())])), Some(b.join("clang++")));
    executable(&a.join("clang++-19"));
    assert_eq!(find_clang(&env(vec![("PATH", path.clone())])), Some(a.join("clang++-19")));
    executable(&b.join("clang++-19"));
    std::fs::set_permissions(a.join("clang++-19"), std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(find_clang(&env(vec![("PATH", path.clone())])), Some(b.join("clang++-19")));
    assert_eq!(
        find_clang(&env(vec![("PATH", path.clone()), ("SLIP_CLANG", "/x/clang".into())])),
        Some(PathBuf::from("/x/clang"))
    );
    assert_eq!(
        find_clang(&env(vec![("PATH", path), ("SLIP_CLANG", "".into())])),
        Some(b.join("clang++-19"))
    );
    assert_eq!(find_clang(&env(vec![("PATH", f.path("none").into_os_string())])), None);
    assert_eq!(find_clang(&env(vec![])), None);
}

// ---------------------------------------------------------------- mutation (§6.4)

/// `n` edits of `/s/a.cc` at `10i..10i+3`, `kept` kept ranges at
/// `5000+10k..+3`, and `spelled` spelled pieces, two to an edit from the
/// first.
fn synthetic(n: u64, kept: u64, spelled_pieces: u64) -> EditSet {
    let mut s = empty_set();
    s.files = vec![file(b"/s/a.cc", 10_000)];
    for i in 0..n {
        let mut pieces = vec![Piece::Literal(b"x".to_vec())];
        for k in 0..2 {
            if 2 * i + k < spelled_pieces {
                pieces.push(spelled((2 * i + k) as u8, "g"));
            }
        }
        s.edits.push(edit(0, 10 * i, 10 * i + 3, pieces));
    }
    s.kept = (0..kept).map(|k| Place { file: 0, lo: 5000 + 10 * k, hi: 5003 + 10 * k }).collect();
    assert_eq!(s.validate(), Ok(()));
    s
}

// §6.4: the mutated sets, their count and labels, in the order of §6.4.
#[test]
fn s6_4_mutation_sample() {
    let labels = |s: &EditSet| mutations(s).into_iter().map(|(l, _)| l).collect::<Vec<_>>();
    assert_eq!(labels(&synthetic(1, 0, 0)), ["drop edit 0"]);
    assert_eq!(
        labels(&synthetic(1, 1, 1)),
        ["drop edit 0", "add edit at kept 0", "change key of edit 0 piece 1"]
    );
    let eight = labels(&synthetic(8, 0, 0));
    assert_eq!(eight, (0..8).map(|i| format!("drop edit {i}")).collect::<Vec<_>>());
    let twenty = labels(&synthetic(20, 6, 6));
    let mut want: Vec<String> =
        [0, 2, 5, 7, 10, 12, 15, 17].iter().map(|i| format!("drop edit {i}")).collect();
    want.extend((0..4).map(|k| format!("add edit at kept {k}")));
    want.extend(
        [
            "change key of edit 0 piece 1",
            "change key of edit 0 piece 2",
            "change key of edit 1 piece 1",
            "change key of edit 1 piece 2",
        ]
        .map(String::from),
    );
    assert_eq!(twenty, want);
    assert_eq!(mutate::dropped_indices(100), [0, 12, 25, 37, 50, 62, 75, 87]);
    assert_eq!(mutate::dropped_indices(9), [0, 1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(labels(&synthetic(2, 1, 0)).len(), 3);
    assert!(labels(&synthetic(1, 6, 0)).iter().filter(|l| l.starts_with("add")).count() == 4);
    // Every mutated set validates as EDTS and reads back.
    for s in [synthetic(1, 1, 1), synthetic(8, 6, 6), synthetic(20, 6, 6)] {
        for (label, m) in mutations(&s) {
            assert_eq!(m.validate(), Ok(()), "{label}");
            let bytes = m.to_bytes();
            assert_eq!(EditSet::from_bytes(&bytes).unwrap(), m, "{label}");
            assert!(formats::content_id(&bytes).is_ok());
        }
    }
}

// §6.4: the added edit has the pieces of the first edit at the kept range;
// a changed key is the bitwise complement and nothing else differs; a
// dropped edit is gone, the only one leaves a refused set.
#[test]
fn s6_4_mutation_shapes() {
    let mut s = synthetic(3, 1, 2);
    // The first edit is of a macro's invocation and carries a note: the
    // added edit takes the note and not the invocation, which is of the
    // first edit's place.
    s.edits[0].tiers = 3;
    s.edits[0].macro_site = Some(MacroSite { name_start: 0, name: b"M".to_vec() });
    s.edits[0].notes = vec![b"n".to_vec()];
    assert_eq!(s.validate(), Ok(()));
    let all = mutate::all(&s);
    let add = all.iter().find(|m| m.label == "add edit at kept 0").unwrap();
    let added = add.set.edits.iter().find(|e| (e.lo, e.hi) == (5000, 5003)).unwrap();
    assert_eq!(added.pieces, s.edits[0].pieces);
    assert_eq!((added.tiers, &added.notes), (3, &s.edits[0].notes));
    assert_eq!(added.macro_site, None);
    assert_eq!(add.set.edits.len(), 4);
    assert_eq!(add.set.edits[3], *added, "sorted by range");
    let key = all.iter().find(|m| m.label == "change key of edit 0 piece 2").unwrap();
    let mut back = key.set.clone();
    if let Piece::Spelled { key, .. } = &mut back.edits[0].pieces[2] {
        assert_eq!(key.0, [!1u8; 32]);
        *key = d(1);
    }
    assert_eq!(back, s, "only that key differs");
    let drop = all.iter().find(|m| m.label == "drop edit 1").unwrap();
    assert_eq!(drop.set.edits.len(), 2);
    assert_eq!((drop.set.edits[1].lo, drop.set.state), (20, SetState::Accepted));
    assert_eq!(
        drop.kind,
        mutate::Kind::Dropped { index: 1, file: b"/s/a.cc".to_vec(), lo: 10, hi: 13 }
    );
    let one = mutate::all(&synthetic(1, 0, 0));
    assert_eq!(one[0].set.state, SetState::Refused);
    assert_eq!(one[0].set.validate(), Ok(()));

    // A kept range at which no edit can stand (crossing an edit, or empty)
    // is passed over.
    let mut s = synthetic(1, 0, 0);
    s.kept = vec![
        Place { file: 0, lo: 0, hi: 3 },
        Place { file: 0, lo: 1, hi: 2 },
        Place { file: 0, lo: 2, hi: 5 },
        Place { file: 0, lo: 7, hi: 7 },
    ];
    assert_eq!(s.validate(), Ok(()));
    let labels: Vec<String> = mutations(&s).into_iter().map(|(l, _)| l).collect();
    assert_eq!(labels, ["drop edit 0", "add edit at kept 1"]);

    // A dropped edit takes its file, groups and in_force with it.
    let mut s = synthetic(3, 0, 0);
    s.files.push(file(b"/s/b.cc", 100));
    s.edits.push(edit(1, 0, 4, vec![Piece::Literal(b"y".to_vec())]));
    s.groups = vec![vec![0, 3], vec![1, 2]];
    s.changed = vec![slip_model::editset::Exempt {
        key: d(5),
        place: Place { file: 1, lo: 1, hi: 2 },
        reason: b"r".to_vec(),
        in_force: true,
        observers: 1,
        first: vec![],
    }];
    s.kept = vec![Place { file: 1, lo: 50, hi: 51 }];
    assert_eq!(s.validate(), Ok(()));
    let m = mutate::all(&s);
    let d3 = m.iter().find(|m| m.label == "drop edit 3").unwrap();
    assert_eq!(d3.set.validate(), Ok(()));
    assert_eq!(d3.set.groups, [vec![1, 2]]);
    assert!(!d3.set.changed[0].in_force);
    let d0 = m.iter().find(|m| m.label == "drop edit 0").unwrap();
    assert_eq!(d0.set.groups, [vec![0, 1]]);
    assert_eq!(d0.set.validate(), Ok(()));
    // Only the edit of b.cc and a kept range of it: dropping the edit keeps
    // the file (the kept range names it); without the kept range it goes.
    s.kept.clear();
    s.changed.clear();
    let d3 = mutate::all(&s).into_iter().find(|m| m.label == "drop edit 3").unwrap();
    assert_eq!(d3.set.files.len(), 1);
    assert_eq!(d3.set.validate(), Ok(()));
}

/// A check's answer to a mutated set: the state, the residue `(category,
/// file of the tree, lo, hi)`, and the obligations (indices into the
/// overlay of the mutated set) that failed.
type Answer = (State, Vec<(Category, &'static str, u64, u64)>, Vec<u64>);

/// A check section that publishes, for the mutated set `m`, its overlay
/// and a result of `state`, and prints it.
fn check_section(c: &Case, n: usize, m: &EditSet, declared: &str, a: &Answer) -> String {
    let (state, res, failed) = a;
    let ov = overlay_of(c, m);
    let ov_bytes = ov.to_bytes();
    let ov_id = formats::content_id(&ov_bytes).unwrap();
    let set_id = formats::content_id(&m.to_bytes()).unwrap();
    let dc = Digest::from_hex(declared).unwrap();
    let mut r = result_of(*state, set_id, dc, ov_id, ov.spellings.len() as u64);
    r.residue =
        res.iter().map(|(cat, f, lo, hi)| residue_at(c.tree_path(f), *cat, *lo, *hi)).collect();
    if !failed.is_empty() {
        r.spellings.passed -= failed.len() as u64;
        r.spellings.failed = failed
            .iter()
            .map(|&i| result::FailedSpelling {
                obligation: i,
                why: result::Why::DenotesOther,
                observers: 1,
                first: Some(d(0xa0)),
                found: Some(d(0x12)),
                name: "g".into(),
            })
            .collect();
    }
    assert_eq!(r.validate(), Ok(()), "check {n}");
    let bytes = r.to_bytes();
    let id = formats::content_id(&bytes).unwrap();
    let p = c.object(&format!("r{n}.rslt"), &bytes);
    let po = c.object(&format!("o{n}.ovly"), &ov_bytes);
    format!(
        "== check {n}\npublish overlay {}\npublish result {}\nout result {id}\nout state {}\n",
        po.display(),
        p.display(),
        state.name()
    )
}

/// The mutation case: the run publishes `set` (default [`tree_set`]) with
/// a verified result and answers checks 1 to n (for [`tree_set`]: drop 0,
/// drop 1, add at kept 0, key 0, key 1) with `answers`.
fn mutation_case_of(
    name: &str,
    set: impl FnOnce(&Case) -> EditSet,
    answers: &[Answer],
) -> (Case, Records) {
    let c = Case::new(name);
    let set = set(&c);
    let r = c.records("run", &set, State::Verified, |_| {});
    let mut script = good_script(&r);
    let declared = r.declared.clone().unwrap();
    for (i, ((_, m), a)) in mutations(&set).iter().zip(answers).enumerate() {
        script.push_str(&check_section(&c, i + 1, m, &declared, a));
    }
    c.write(
        "test.txt",
        &TEST_TXT.replace("oracle: no-mutation the case answers no mutated check\n", ""),
    );
    c.write("pre/a.cpp", PRE);
    c.write("pre/fake.txt", &script);
    c.write("post/a.cpp", POST);
    c.write("expect.txt", &golden(&main_out(&r)));
    (c, r)
}

fn mutation_case(name: &str, answers: &[Answer]) -> (Case, Records) {
    mutation_case_of(name, tree_set, answers)
}

fn good_answers() -> Vec<Answer> {
    vec![
        (State::VerifiedWithResidue, vec![(Category::NotCompiled, "a.cpp", 18, 19)], vec![]),
        (State::NotVerified, vec![], vec![]),
        (State::NotVerified, vec![], vec![]),
        // The key of edit 0 is obligation 0 of its overlay, of edit 1
        // obligation 1.
        (State::NotVerified, vec![], vec![0]),
        (State::NotVerified, vec![], vec![1]),
    ]
}

// §6.4 mutation: every mutation rejected passes; the checks were given
// the mutated sets, published in the store, with the original's declared.
#[test]
fn s6_4_mutation_passes() {
    let (c, r) = mutation_case("mut-pass", &good_answers());
    assert_eq!(c.run(), Outcome::Pass);
    let log = c.log("store");
    assert_eq!(log.len(), 7, "{log:#?}");
    let store = Store::open(&c.work().join("store"), Access::Shared).unwrap();
    for (i, (label, m)) in mutations(&r.set).into_iter().enumerate() {
        let id = formats::content_id(&m.to_bytes()).unwrap();
        let path = store.object_path(Object::EditSet, &id);
        let w = c.work();
        assert_eq!(
            log[i + 2],
            format!(
                "check --plan {} --round 1 --edits {} --declared {} --store {}/store -j 2",
                hex(0x11),
                path.display(),
                r.declared.as_ref().unwrap(),
                w.display()
            ),
            "{label}"
        );
        assert!(path.is_file());
    }
}

// §6.4 mutation: a mutation reported `verified` fails with its label;
// `verified_with_residue` passes for a dropped edit only with the dropped
// range in the residue (not a mention, of the dropped edit's file); it
// fails for an added edit and a changed key; a changed key needs a failed
// spelling obligation of the changed key itself (R29 of the review); a
// refused check is right only for a refused mutated set (R6).
#[test]
fn s6_4_mutation_failures() {
    let with = |i: usize, a: Answer| -> Vec<Answer> {
        let mut v = good_answers();
        v[i] = a;
        v
    };
    let cases: Vec<(&str, Vec<Answer>, &str)> = vec![
        (
            "mut-verified",
            with(1, (State::Verified, vec![], vec![])),
            "mutation `drop edit 1`: verified: an edit was lost or invented and nothing noticed",
        ),
        (
            "mut-elsewhere",
            with(
                0,
                (
                    State::VerifiedWithResidue,
                    vec![(Category::NotCompiled, "a.cpp", 36, 37)],
                    vec![],
                ),
            ),
            "mutation `drop edit 0`: verified_with_residue without the dropped range",
        ),
        (
            // R3: the right range of another file.
            "mut-other-file",
            with(
                0,
                (
                    State::VerifiedWithResidue,
                    vec![(Category::NotCompiled, "b.cpp", 18, 19)],
                    vec![],
                ),
            ),
            "mutation `drop edit 0`: verified_with_residue without the dropped range",
        ),
        (
            "mut-mention",
            with(
                0,
                (State::VerifiedWithResidue, vec![(Category::Mention, "a.cpp", 18, 19)], vec![]),
            ),
            "mutation `drop edit 0`: verified_with_residue without the dropped range",
        ),
        (
            "mut-wider",
            with(
                0,
                (State::VerifiedWithResidue, vec![(Category::Dependent, "a.cpp", 17, 19)], vec![]),
            ),
            "mutation `drop edit 0`: verified_with_residue without the dropped range",
        ),
        (
            "mut-add",
            with(
                2,
                (
                    State::VerifiedWithResidue,
                    vec![(Category::NotCompiled, "a.cpp", 33, 34)],
                    vec![],
                ),
            ),
            "mutation `add edit at kept 0`: verified_with_residue, expected not_verified",
        ),
        (
            "mut-key",
            with(
                3,
                (
                    State::VerifiedWithResidue,
                    vec![(Category::NotCompiled, "a.cpp", 18, 19)],
                    vec![],
                ),
            ),
            "mutation `change key of edit 0 piece 0`: verified_with_residue, expected not_verified",
        ),
        (
            "mut-key-spelling",
            with(4, (State::NotVerified, vec![], vec![])),
            "mutation `change key of edit 1 piece 0`: not_verified, but by no failed spelling \
             obligation of the changed key",
        ),
        (
            // R29: a failed obligation, of the key that was not changed.
            "mut-key-other",
            with(4, (State::NotVerified, vec![], vec![0])),
            "mutation `change key of edit 1 piece 0`: not_verified, but by no failed spelling \
             obligation of the changed key",
        ),
        (
            "mut-incomplete",
            with(1, (State::Incomplete, vec![], vec![])),
            "mutation `drop edit 1`: incomplete, expected not_verified or verified_with_residue",
        ),
        (
            // R6: refused for a set that is not refused.
            "mut-refused",
            with(1, (State::Refused, vec![], vec![])),
            "mutation `drop edit 1`: refused, expected not_verified or verified_with_residue",
        ),
        (
            "mut-add-refused",
            with(2, (State::Refused, vec![], vec![])),
            "mutation `add edit at kept 0`: refused, expected not_verified",
        ),
        (
            "mut-key-verified",
            with(4, (State::Verified, vec![], vec![])),
            "mutation `change key of edit 1 piece 0`: verified: an edit was lost",
        ),
    ];
    for (name, answers, want) in cases {
        let (c, _) = mutation_case(name, &answers);
        let o = c.run();
        assert!(fail_message(&o).starts_with(want), "{name}: {o:?}");
    }
    // A printed state other than the record's fails.
    let (c, _) = mutation_case("mut-printed", &good_answers());
    let script = c.read("pre/fake.txt").unwrap();
    c.write(
        "pre/fake.txt",
        &script.replacen("out state verified_with_residue\n", "out state not_verified\n", 1),
    );
    assert!(fail_message(&c.run()).starts_with(
        "mutation `drop edit 0`: slip check printed state not_verified, its result record says verified_with_residue"
    ));
    // No result line.
    let (c, _) = mutation_case("mut-noresult", &good_answers());
    let script = c.read("pre/fake.txt").unwrap();
    let cut = script.find("== check 2").unwrap();
    c.write(
        "pre/fake.txt",
        &format!("{}== check 2\nerr refused\nexit 3\n{}", &script[..cut], &script[cut..]),
    );
    assert!(fail_message(&c.run()).starts_with(
        "mutation `drop edit 1`: slip check printed no result line (exit 3): refused"
    ));
    // A result the store does not have.
    let (c, _) = mutation_case("mut-unpublished", &good_answers());
    let script = c.read("pre/fake.txt").unwrap();
    let cut = script.find("== check 2").unwrap();
    c.write(
        "pre/fake.txt",
        &format!(
            "{}== check 2\nout result {}\nout state not_verified\n{}",
            &script[..cut],
            hex(0x68),
            &script[cut..]
        ),
    );
    assert_eq!(
        fail_message(&c.run()),
        format!("mutation `drop edit 1`: the store has no result {}", hex(0x68))
    );
    // Turned off.
    let (c, _) = mutation_case("mut-off", &with(1, (State::Verified, vec![], vec![])));
    c.write(
        "test.txt",
        &TEST_TXT.replace("the case answers no mutated check", "the dropped edit changes nothing"),
    );
    assert_eq!(c.run(), Outcome::Pass);
    assert_eq!(c.log("store").len(), 2);
}

// §6.4 mutation: the drop of the only edit makes a refused set, which must
// end `refused`.
#[test]
fn s6_4_mutation_single_edit() {
    let one = |c: &Case| {
        let mut set = tree_set(c);
        set.edits.truncate(1);
        set.kept.clear();
        set
    };
    let (c, _) = mutation_case_of(
        "mut-one",
        one,
        &[(State::Refused, vec![], vec![]), (State::NotVerified, vec![], vec![0])],
    );
    assert_eq!(c.run(), Outcome::Pass);
    let (c, _) = mutation_case_of(
        "mut-one-nv",
        one,
        &[(State::NotVerified, vec![], vec![]), (State::NotVerified, vec![], vec![0])],
    );
    assert!(
        fail_message(&c.run())
            .starts_with("mutation `drop edit 0`: not_verified, expected refused")
    );
}

// F4 of the review (P10, P11, R29): the mutation oracle runs only for a
// verified or verified_with_residue result; otherwise it is a counted
// skip and no check runs. R23: a run whose output names no declared
// changes, while its result does, fails on the store before any mutation.
#[test]
fn s6_4_mutation_runs_for_verified_results_only() {
    for (name, state) in [
        ("mut-nv", State::NotVerified),
        ("mut-inc", State::Incomplete),
        ("mut-ref", State::Refused),
    ] {
        let txt = format!(
            "spec: harness §6.4\nrun: rename --from a::f --to g\nstate: {}\nexit: 0\n",
            state.name()
        );
        let (c, _) = unwritten(name, &txt, state);
        let r = c.report(None);
        assert_eq!(r.outcome, Outcome::Pass, "{name}");
        assert_eq!(c.log("store").len(), 1, "{name}: no check");
        assert!(
            skips(&r).contains(&(Oracle::Mutation, format!("the result is {}", state.name()))),
            "{name}"
        );
    }
    // A verified_with_residue result does run it.
    let c = Case::new("mut-vwr");
    let path = c.tree_path("a.cpp");
    let r = c.tree_records(State::VerifiedWithResidue, |r| {
        r.residue = vec![residue_at(path, Category::NotCompiled, 0, 9)];
    });
    let mut script = good_script(&r);
    for (i, ((_, m), a)) in mutations(&r.set).iter().zip(&good_answers()).enumerate() {
        script.push_str(&check_section(&c, i + 1, m, r.declared.as_ref().unwrap(), a));
    }
    c.write(
        "test.txt",
        "spec: harness §6.4\nrun: rename --from a::f --to g\nstate: verified_with_residue\nexit: 0\n\
         allow: residue\n",
    );
    c.write("pre/a.cpp", PRE);
    c.write("pre/fake.txt", &script);
    c.write("post/a.cpp", POST);
    c.write("expect.txt", &golden(&main_out(&r)));
    assert_eq!(c.run(), Outcome::Pass);
    assert_eq!(c.log("store").len(), 7);
    // R23.
    let (c, r) = mutation_case("mut-nodecl", &good_answers());
    let script = c.read("pre/fake.txt").unwrap();
    c.write(
        "pre/fake.txt",
        &script.replace(
            &format!("out declared {}: rules 0, exempt 0\n", r.declared.as_ref().unwrap()),
            "",
        ),
    );
    assert!(fail_message(&c.run()).starts_with("store: the run printed declared none"));
    assert_eq!(c.log("store").len(), 1, "no check ran");
}

// ---------------------------------------------------------------- the command (§6.3)

/// Runs `xtask transform` over the fixture of `c` (its root through
/// `CARGO_MANIFEST_DIR`), with no clang on `PATH` and the environment
/// `env`.
fn xtask_env(root: &Path, args: &[&str], env: &[(&str, &str)]) -> (Option<i32>, String, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
    cmd.arg("transform")
        .args(args)
        .env("CARGO_MANIFEST_DIR", root.join("xtask"))
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env("PATH", root.join("no-such-bin"))
        .env_remove("SLIP_TEST_ROOT")
        .env_remove("SLIP_CLANG")
        .env_remove("SLIP_REQUIRE_ALL");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn xtask(root: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    xtask_env(root, args, &[])
}

// §6.3: the outcome lines, the summary, the oracles off and skipped, the
// clang skips and the exit status; a failing test's directory is kept and
// printed, a passing one's removed; --only, --verbose, SLIP_REQUIRE_ALL.
#[test]
fn s6_3_the_command() {
    let (a, _) = standard("a-pass", TEST_TXT, |g| g);
    let root = a.root.clone();
    let dir = root.join("tests/transform/rename");
    // More tests in the same fixture: the same tree path is not theirs,
    // so each has records of its own.
    let add = |name: &str, txt: &str, edit: &dyn Fn(String) -> String| {
        let c = Case {
            _fixture: Fixture::empty("unused"),
            name: name.to_owned(),
            root: root.clone(),
            test_root: None,
        };
        let r = c.records(name, &tree_set(&c), State::Verified, |_| {});
        c.write("test.txt", txt);
        c.write("pre/a.cpp", PRE);
        c.write("pre/fake.txt", &edit(good_script(&r)));
        c.write("post/a.cpp", POST);
        c.write("expect.txt", &golden(&main_out(&r)));
    };
    let off = format!("{TEST_TXT}oracle: no-clang none\n");
    let round2 = |g: String| g.replace("out map: selected 1", "out map: selected 2");
    add("b-fail", &off, &round2);
    add("c-xfail", &format!("{off}xfail: known\n"), &round2);
    add("d-xpass", &format!("{off}xfail: fixed\n"), &|g| g);
    std::fs::create_dir_all(dir.join("e-error")).unwrap();
    add("f-killed", &off, &|_| "== rename *\nkill\n".into());

    let (code, out, _) = xtask(&root, &["--slip", FAKE]);
    let work = root.join("target/transform/rename");
    let w = work.display();
    assert_eq!(code, Some(1));
    let got = |out: &str| {
        // The killed run's command line names its paths: shown up to them.
        out.lines()
            .map(|l| match l.split_once(" --db ") {
                Some((head, _)) if l.starts_with("KILLED") => format!("{head} …"),
                _ => l.to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(
        got(&out),
        format!(
            "FAIL rename/b-fail: output line 4: expected `map: selected 1, ok 1, not ok 0, failed \
             runs 0`, got `map: selected 2, ok 1, not ok 0, failed runs 0`\n  kept {w}/b-fail\n\
             XFAIL rename/c-xfail: xfail: known\n\
             XPASS rename/d-xpass: xfail: fixed\n  kept {w}/d-xpass\n\
             ERROR rename/e-error: no test.txt\n\
             KILLED rename/f-killed: `slip rename --from a::f --to g …\n  kept {w}/f-killed\n\
             transform: 1 passed, 1 failed, 1 xfail, 1 xpass, 1 error, 1 killed\n\
             oracles: 9 off, 1 skipped (--verbose names them)\n\
             clang oracle skipped: 1 (no compiler: $SLIP_CLANG, clang++-19 and clang++ not found)"
        )
    );
    assert!(!work.join("a-pass").exists() && !work.join("c-xfail").exists());
    assert!(work.join("b-fail/tree/a.cpp").is_file());
    // R19 of the review: a KILLED test alone fails the gate.
    let (code, out, _) = xtask(&root, &["--slip", FAKE, "--only", "f-killed"]);
    assert_eq!(code, Some(1), "{out}");
    assert!(out.contains("transform: 0 passed, 0 failed, 1 killed\n"), "{out}");

    // --only, and the clang skip alone failing the gate unless --no-clang;
    // --verbose names each oracle that did not run.
    let (code, out, _) =
        xtask(&root, &["--slip", FAKE, "--only", "a-pass", "-j", "1", "--verbose"]);
    assert_eq!(
        (code, out.as_str()),
        (
            Some(1),
            "  rename/a-pass: oracle mutation off: the case answers no mutated check\n  \
             rename/a-pass: oracle clang skipped: no compiler (none found, or --no-clang)\n\
             transform: 1 passed, 0 failed\noracles: 1 off, 1 skipped (--verbose names them)\n\
             clang oracle skipped: 1 (no compiler: $SLIP_CLANG, clang++-19 and clang++ not found)\n"
        )
    );
    let (code, out, _) = xtask(&root, &["--slip", FAKE, "--only", "a-pass", "--no-clang"]);
    assert_eq!(
        (code, out.as_str()),
        (
            Some(0),
            "transform: 1 passed, 0 failed\noracles: 1 off, 1 skipped (--verbose names them)\n\
             clang oracle skipped: 1 (--no-clang)\n"
        )
    );
    // SLIP_REQUIRE_ALL=1: a clang oracle skipped for want of a compiler is
    // an ERROR; with --no-clang it is not.
    let (code, out, _) =
        xtask_env(&root, &["--slip", FAKE, "--only", "a-pass"], &[("SLIP_REQUIRE_ALL", "1")]);
    assert_eq!(code, Some(1));
    assert!(
        out.starts_with(
            "ERROR rename/a-pass: the clang oracle was skipped: no compiler (SLIP_REQUIRE_ALL=1)\n"
        ),
        "{out}"
    );
    let (code, _, _) = xtask_env(
        &root,
        &["--slip", FAKE, "--only", "a-pass", "--no-clang"],
        &[("SLIP_REQUIRE_ALL", "1")],
    );
    assert_eq!(code, Some(0));
    let (code, out, _) = xtask(&root, &["--slip", FAKE, "--only", "c-x", "--only", "d-x"]);
    assert_eq!(code, Some(1));
    assert!(out.contains("transform: 0 passed, 0 failed, 1 xfail, 1 xpass\n"), "{out}");
    let (code, out, _) = xtask(&root, &["--slip", FAKE, "--only", "c-x"]);
    assert_eq!(
        (code, out.as_str()),
        (
            Some(0),
            "XFAIL rename/c-xfail: xfail: known\ntransform: 0 passed, 0 failed, 1 xfail\n\
             oracles: 2 off, 0 skipped (--verbose names them)\n"
        )
    );
    // F9 (P13a): --only that selects nothing is an error; nothing is built
    // or run.
    let (code, out, _) = xtask(&root, &["--only", "nothing", "--only", "else"]);
    assert_eq!(
        (code, out.as_str()),
        (Some(1), "transform: --only nothing --only else matches no test\n")
    );
}

// F9 of the review (P13b, P13c): a symbolic link, or a file, among the
// areas or the tests is an error of discovery, not passed over.
#[test]
fn s6_3_discovery() {
    let f = Fixture::empty("transform-discover");
    let root = f.root().canonicalize().unwrap();
    let base = root.join("tests/transform");
    assert_eq!(discover(&root), Ok(vec![]));
    std::fs::create_dir_all(base.join("rename/t")).unwrap();
    std::fs::create_dir_all(base.join("empty")).unwrap();
    assert_eq!(discover(&root), Ok(vec![base.join("rename/t")]), "an empty area is allowed");
    std::fs::write(base.join("rename/test.txt"), "").unwrap();
    assert_eq!(
        discover(&root).unwrap_err(),
        "tests/transform/rename/test.txt: not a directory (tests are tests/transform/<area>/<name>/)"
    );
    std::fs::remove_file(base.join("rename/test.txt")).unwrap();
    std::os::unix::fs::symlink(base.join("rename/t"), base.join("rename/u")).unwrap();
    assert_eq!(
        discover(&root).unwrap_err(),
        "tests/transform/rename/u: a symbolic link, not a test or an area directory"
    );
    std::fs::remove_file(base.join("rename/u")).unwrap();
    std::os::unix::fs::symlink(base.join("rename"), base.join("again")).unwrap();
    assert_eq!(
        discover(&root).unwrap_err(),
        "tests/transform/again: a symbolic link, not a test or an area directory"
    );
    std::fs::remove_file(base.join("again")).unwrap();
    std::fs::write(base.join("README"), "").unwrap();
    assert!(discover(&root).unwrap_err().starts_with("tests/transform/README: not a directory"));
    // Through the command.
    let (code, out, _) = xtask(&root, &[]);
    assert_eq!(
        (code, out.as_str()),
        (
            Some(1),
            "transform: tests/transform/README: not a directory (tests are \
             tests/transform/<area>/<name>/)\n"
        )
    );
}

// §6.3: the command line.
#[test]
fn s6_3_usage() {
    let o = parse_args(
        &[
            "--only",
            "a",
            "--only",
            "b",
            "--bless",
            "-j",
            "3",
            "--no-clang",
            "--slip",
            "/s",
            "--verbose",
        ]
        .map(String::from),
    )
    .unwrap();
    assert_eq!(o.only, ["a", "b"]);
    assert!(o.bless && o.no_clang && o.verbose);
    assert!(!parse_args(&[]).unwrap().verbose);
    assert_eq!((o.jobs, o.slip.as_deref()), (Some(3), Some(Path::new("/s"))));
    for (args, want) in [
        (&["-j"][..], "`-j` needs a value"),
        (&["-j", "0"], "-j: `0` is not a positive integer"),
        (&["-j", "+1"], "-j: `+1` is not a positive integer"),
        (&["-j", "1", "-j", "2"], "`-j` given twice"),
        (&["--slip", "a", "--slip", "b"], "`--slip` given twice or empty"),
        (&["--only"], "`--only` needs a value"),
        (&["--frob"], "unexpected argument `--frob`"),
    ] {
        assert_eq!(
            parse_args(&args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()).unwrap_err(),
            want
        );
    }
    let f = Fixture::empty("transform-usage");
    let (code, _, err) = xtask(f.root(), &["--frob"]);
    assert_eq!(code, Some(2));
    assert!(
        err.starts_with(
            "xtask transform: unexpected argument `--frob`\nusage: cargo xtask transform"
        ),
        "{err}"
    );
}

// ---------------------------------------------------------------- work directories (§11.5)

// §11.5: the base of the work directories: `$SLIP_TEST_ROOT/transform/
// <checkout>` when set and not empty, else `<target>/transform`; a
// relative value is refused.
#[test]
fn s11_5_work_base() {
    use std::ffi::OsStr;
    use xtask::transform::{target_dir, work_base};
    let root = Path::new("/r/checkout-a");
    let target = target_dir(root).join("transform");
    assert_eq!(work_base(root, None), Ok(target.clone()));
    assert_eq!(work_base(root, Some(OsStr::new(""))), Ok(target));
    assert_eq!(
        work_base(root, Some(OsStr::new("/t"))),
        Ok(PathBuf::from("/t/transform/checkout-a"))
    );
    assert_eq!(
        work_base(root, Some(OsStr::new("t"))),
        Err("SLIP_TEST_ROOT=t: not an absolute path".to_owned())
    );
}

// §11.5: with SLIP_TEST_ROOT set, every work directory is under
// `$SLIP_TEST_ROOT/transform/<checkout>/`, nothing is made under the
// target directory, a passing test's is removed and a failing one's kept
// and printed at that path; unset, they are under the target directory
// (`s6_3_the_command`).
#[test]
fn s11_5_work_directories_under_slip_test_root() {
    let t = Fixture::empty("transform-test-root");
    let test_root = t.root().canonicalize().unwrap();
    let (a, _) = standard_in(
        Case::under("a-pass", &test_root),
        &format!("{TEST_TXT}oracle: no-clang none\n"),
        &[("a.cpp", PRE, POST)],
        |g| g,
    );
    let root = a.root.clone();
    // A second test in the same fixture.
    let b = Case {
        _fixture: Fixture::empty("unused"),
        name: "b-fail".into(),
        root: root.clone(),
        test_root: Some(test_root.clone()),
    };
    let r = b.records("b-fail", &tree_set(&b), State::Verified, |_| {});
    b.write("test.txt", &format!("{TEST_TXT}oracle: no-clang none\n"));
    b.write("pre/a.cpp", PRE);
    b.write("pre/fake.txt", &good_script(&r).replace("out map: selected 1", "out map: selected 2"));
    b.write("post/a.cpp", POST);
    b.write("expect.txt", &golden(&main_out(&r)));

    // test-scratch: one case owner: the environment map supplies this fixture's private root.
    let env = [("SLIP_TEST_ROOT", test_root.to_str().unwrap())];
    let (code, out, _) = xtask_env(&root, &["--slip", FAKE, "--no-clang"], &env);
    let base = test_root.join("transform").join(root.file_name().unwrap()).join("rename");
    assert_eq!(a.work(), base.join("a-pass"));
    assert_eq!(code, Some(1), "{out}");
    assert!(
        out.starts_with(&format!(
            "FAIL rename/b-fail: output line 4: expected `map: selected 1, ok 1, not ok 0, \
             failed runs 0`, got `map: selected 2, ok 1, not ok 0, failed runs 0`\n  kept {}\n\
             transform: 1 passed, 1 failed\n",
            base.join("b-fail").display()
        )),
        "{out}"
    );
    assert!(base.join("b-fail/tree/a.cpp").is_file());
    assert!(!base.join("a-pass").exists(), "a passing test's directory is removed");
    assert!(!root.join("target").exists(), "nothing under the target directory");
    let (code, out, _) = xtask_env(&root, &["--slip", FAKE, "--no-clang", "--only", "a-"], &env);
    assert_eq!(code, Some(0), "{out}");
    // A relative value is refused before any test runs.
    // test-scratch: never written: the relative root is refused before the test writes.
    let (code, out, _) = xtask_env(&root, &["--slip", FAKE], &[("SLIP_TEST_ROOT", "rel")]);
    assert_eq!(
        (code, out.as_str()),
        (Some(1), "transform: SLIP_TEST_ROOT=rel: not an absolute path\n")
    );
    assert!(!root.join("target").exists() && !root.join("rel").exists());
}

// §6.2 (WP-160): `symlink: <link> -> <target>` creates symbolic links in the
// work tree (never stored in git), keeps them across `restore_tree` and
// `--bless`, and fails if `slip` removes or alters one.
#[test]
fn s6_2_symlink_directive() {
    let txt = format!("{TEST_TXT}symlink: sub/link.h -> ../h.h\nsymlink: link.h -> h.h\n");
    let (c, _) = standard("sym-ok", &txt, |g| g);
    c.write("pre/h.h", "int h();\n");
    let t = c.test();
    assert_eq!(
        t.symlinks,
        [
            Symlink { link: "link.h".into(), target: "h.h".into() },
            Symlink { link: "sub/link.h".into(), target: "../h.h".into() },
        ]
    );
    assert_eq!(c.run(), Outcome::Pass);
    // `--bless` succeeds with unchanged runner-made symlinks.
    assert_eq!(c.run_with(None, true), Outcome::Pass);
    // If `slip` removes a runner-made symlink, the test fails naming it.
    let (c, _) =
        standard("sym-broken", &txt, |g| g.replace("write a.cpp ", "remove link.h\nwrite a.cpp "));
    c.write("pre/h.h", "int h();\n");
    assert!(fail_message(&c.run()).contains("link.h"), "removing a runner-made symlink must fail");
}

// §6.2 & §6.3 (WP-160): `require: case-insensitive` skips on a case-sensitive
// work directory (exit 0, counted as skipped), and becomes ERROR under
// `SLIP_REQUIRE_ALL=1` (exit 1).
#[test]
fn s6_2_require_case_insensitive() {
    let t = Fixture::empty("transform-req-ci");
    let test_root = t.root().canonicalize().unwrap();
    let folds = tree::folds_case(&test_root).unwrap();
    let txt = format!("{TEST_TXT}require: case-insensitive\noracle: no-clang none\n");
    let (c, _) =
        standard_in(Case::under("req-ci", &test_root), &txt, &[("a.cpp", PRE, POST)], |g| g);
    assert_eq!(c.test().require, [Capability::CaseInsensitive]);
    // test-scratch: one case owner: the environment map supplies this fixture's private root.
    let env = [("SLIP_TEST_ROOT", test_root.to_str().unwrap())];
    if folds {
        // On a case-folding volume the test runs and passes.
        assert_eq!(c.run(), Outcome::Pass);
        let (code, out, _) = xtask_env(&c.root, &["--slip", FAKE, "--no-clang"], &env);
        assert_eq!(
            (code, out.as_str()),
            (
                Some(0),
                "transform: 1 passed, 0 failed\noracles: 2 off, 0 skipped (--verbose names them)\n"
            )
        );
    } else {
        // On a case-sensitive volume the test is SKIP (gate passes), and
        // ERROR under SLIP_REQUIRE_ALL=1 (gate fails).
        assert!(matches!(c.run(), Outcome::Skip(_)));
        let (code, out, _) = xtask_env(&c.root, &["--slip", FAKE, "--no-clang"], &env);
        assert_eq!(code, Some(0), "{out}");
        assert!(out.contains("SKIP rename/req-ci:"), "{out}");
        assert!(out.contains("transform: 0 passed, 0 failed, 1 skipped\n"), "{out}");
        assert!(!c.work().exists(), "a skipped test's work dir is removed");
        let (code, out, _) = xtask_env(
            &c.root,
            &["--slip", FAKE, "--no-clang"],
            // test-scratch: one case owner: the environment map supplies this fixture's private root.
            &[("SLIP_TEST_ROOT", test_root.to_str().unwrap()), ("SLIP_REQUIRE_ALL", "1")],
        );
        assert_eq!(code, Some(1), "{out}");
        assert!(
            out.contains("ERROR rename/req-ci:") && out.contains("(SLIP_REQUIRE_ALL=1)"),
            "{out}"
        );
        assert!(out.contains("transform: 0 passed, 0 failed, 1 error\n"), "{out}");
    }
}

// §6.2 & §6.3 (WP-177): area `migrate`, `why.md` required, `policy:` directive
// (validated and forwarded as `--policy`), and `INDEX.md` allowed in an area.
#[test]
fn s6_2_migrate_area_why_and_policy() {
    let f = Fixture::empty("transform-migrate-parse");
    let root = f.root().canonicalize().unwrap();
    let dir = root.join("tests/transform/migrate/sample");
    let write = |rel: &str, text: &str| {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    let base = "spec: namespace-migration §4\nrun: migrate --from legacy --to acme\n\
                state: verified\n";
    write("test.txt", base);
    write("pre/a.cpp", "namespace legacy { int f() { return 1; } }\n");
    write("post/a.cpp", "namespace acme { int f() { return 1; } }\n");
    write("expect.txt", "state verified\n");

    // Missing `why.md` is rejected in `migrate`.
    assert_eq!(parse_test(&dir).unwrap_err(), "no why.md (required in area `migrate`)");
    // Empty `why.md` is rejected.
    write("why.md", "   \n");
    assert_eq!(parse_test(&dir).unwrap_err(), "why.md is empty");
    // Valid `why.md` passes.
    write("why.md", "09 §5.1 M1: moves block.\n");
    let t = parse_test(&dir).unwrap();
    assert_eq!(t.area, "migrate");
    assert_eq!(t.policy, None);

    // `why.md` is still rejected in `rename` (existing area behaviour unchanged).
    let rdir = root.join("tests/transform/rename/no-why");
    std::fs::create_dir_all(rdir.join("pre")).unwrap();
    std::fs::write(
        rdir.join("test.txt"),
        "spec: edits §9.1\nrun: rename --from a::f --to g\nstate: refused\n",
    )
    .unwrap();
    std::fs::write(rdir.join("pre/a.cpp"), "int x;\n").unwrap();
    std::fs::write(rdir.join("why.md"), "not allowed in rename\n").unwrap();
    assert!(parse_test(&rdir).unwrap_err().starts_with("`why.md` is not an entry of a test"));
    std::fs::remove_dir_all(&rdir).unwrap();

    // `policy:` directive: file must exist, name must be plain & non-reserved,
    // `--policy` is forbidden in `run:`, and undeclared `policy.txt` is rejected.
    write("policy.txt", "stay legacy::f()\n");
    assert!(parse_test(&dir).unwrap_err().starts_with("`policy.txt` is not an entry of a test"));
    write("test.txt", &format!("{base}policy: policy.txt\n"));
    let t = parse_test(&dir).unwrap();
    assert_eq!(t.policy.as_deref(), Some("policy.txt"));

    std::fs::remove_file(dir.join("policy.txt")).unwrap();
    for (bad, expect) in [
        ("policy: missing.txt\n", "policy: `missing.txt` does not exist"),
        ("policy: sub/p.txt\n", "is not a plain file name"),
        ("policy: test.txt\n", "is not a plain file name"),
        ("policy: why.md\n", "is not a plain file name"),
    ] {
        write("test.txt", &format!("{base}{bad}"));
        let err = parse_test(&dir).unwrap_err();
        assert!(err.contains(expect), "for `{bad}`, got `{err}`");
    }
    write("policy.txt", "stay legacy::f()\n");
    write("test.txt", &format!("{base}policy: policy.txt\npolicy: policy.txt\n"));
    assert!(parse_test(&dir).unwrap_err().contains("`policy` given twice"));
    write(
        "test.txt",
        "spec: namespace-migration §4\nrun: migrate --from legacy --to acme --policy p\n\
         state: verified\npolicy: policy.txt\n",
    );
    assert!(parse_test(&dir).unwrap_err().contains("`--policy` is an option the runner gives"));

    // `INDEX.md` inside an area directory is skipped by `discover`, while a
    // symlink `INDEX.md` or a top-level `INDEX.md` is still an error.
    let area_index = root.join("tests/transform/migrate/INDEX.md");
    std::fs::write(&area_index, "# Index\n").unwrap();
    assert_eq!(discover(&root), Ok(vec![dir.clone()]));
    std::fs::remove_file(&area_index).unwrap();
    std::os::unix::fs::symlink(dir.join("why.md"), &area_index).unwrap();
    assert!(discover(&root).unwrap_err().contains("a symbolic link"));
    std::fs::remove_file(&area_index).unwrap();
    let top_index = root.join("tests/transform/INDEX.md");
    std::fs::write(&top_index, "# Index\n").unwrap();
    assert!(discover(&root).unwrap_err().contains("not a directory"));
    std::fs::remove_file(&top_index).unwrap();

    // `cmdline::transform` passes `--policy <absolute path>` when set.
    write("test.txt", &format!("{base}policy: policy.txt\nxfail: needs M4-C1\n"));
    write("pre/fake.txt", "== migrate *\nerr slip: unknown command `migrate`\nexit 2\n");
    let t = parse_test(&dir).unwrap();
    let work = root.join("target/transform/migrate/sample");
    assert_eq!(run_one(&t, Path::new(FAKE), &work, None, false), Outcome::XFail);
    let logged = std::fs::read_to_string(work.join("store/fake-slip.log")).unwrap();
    let want_flag = format!("--policy {}", dir.join("policy.txt").display());
    assert!(logged.contains(&want_flag), "expected `{want_flag}` in `{logged}`");
}

// §6.3 (WP-177): a missing subcommand (`slip: unknown command \`migrate\``,
// exit 2) is `XFAIL` under `xfail:` (never `ERROR`, and never a false pass on
// `state: usage`); without `xfail:` it is `FAIL`; an unexpected pass is `XPASS`
// and fails the gate.
#[test]
fn s6_3_missing_command_xfail() {
    let f = Fixture::empty("transform-missing-cmd");
    let root = f.root().canonicalize().unwrap();
    let make = |name: &str, state: &str, xfail: Option<&str>, post: bool, fake_script: &str| {
        let dir = root.join("tests/transform/migrate").join(name);
        std::fs::create_dir_all(dir.join("pre")).unwrap();
        let mut txt = format!(
            "spec: namespace-migration §4\nrun: migrate --from legacy --to acme\nstate: {state}\n"
        );
        if let Some(x) = xfail {
            txt.push_str(&format!("xfail: {x}\n"));
        }
        std::fs::write(dir.join("test.txt"), txt).unwrap();
        std::fs::write(dir.join("why.md"), "09 §4: test missing command.\n").unwrap();
        std::fs::write(dir.join("pre/a.cpp"), "namespace legacy { int f() { return 1; } }\n")
            .unwrap();
        std::fs::write(dir.join("pre/fake.txt"), fake_script).unwrap();
        if post {
            std::fs::create_dir_all(dir.join("post")).unwrap();
            std::fs::write(dir.join("post/a.cpp"), "namespace acme { int f() { return 1; } }\n")
                .unwrap();
            std::fs::write(dir.join("expect.txt"), "state verified\n").unwrap();
        } else if state == "refused" {
            std::fs::write(dir.join("expect.txt"), "refuse(macro_body) a.cpp:1:1 pin legacy::f\n")
                .unwrap();
        } else {
            std::fs::write(dir.join("expect.txt"), "").unwrap();
        }
        dir
    };
    let missing = "== migrate *\nerr slip: unknown command `migrate`\nexit 2\n";
    let d_ver = make("ver-xfail", "verified", Some("needs M4-C1"), true, missing);
    let d_ref = make("ref-xfail", "refused", Some("needs M4-M1b"), false, missing);
    let d_usg = make("usg-xfail", "usage", Some("needs M4-S0"), false, missing);
    let d_usg_no_xf = make("usg-no-xfail", "usage", None, false, missing);
    let d_usg_xpass = make(
        "usg-xpass",
        "usage",
        Some("needs M4-S0"),
        false,
        "== migrate *\nerr slip: policy: legacy::nope names no entity\nexit 2\n",
    );

    let run = |d: &Path| {
        let t = parse_test(d).unwrap();
        let work = root.join("target/transform/migrate").join(&t.name);
        run_one(&t, Path::new(FAKE), &work, None, false)
    };
    assert_eq!(run(&d_ver), Outcome::XFail);
    assert_eq!(run(&d_ref), Outcome::XFail);
    assert_eq!(run(&d_usg), Outcome::XFail, "unknown command must not falsely XPass on usage");
    assert!(
        matches!(run(&d_usg_no_xf), Outcome::Fail(m) if m.contains("does not exist yet")),
        "unknown command without xfail must fail even on state: usage"
    );
    assert_eq!(run(&d_usg_xpass), Outcome::XPass, "unexpected pass under xfail must be XPass");
    assert!(Outcome::XPass.fails_gate());
}

// §6.4 (WP-177): `--clang-lint` checks `pre/` and expected `post/` under clang
// without running `slip`, catches errors in either image and uncompiled `post/`
// files, fails when the default selection is empty, and rejects invalid CLI flag
// combinations. `judge` also checks `migrate` fixtures with clang (catching bad
// `post/` and bad `pre/` on refused cases) and records `clang_skipped` when
// clang is absent. Compiler-free assertions run first; clang-requiring checks
// panic if no clang++ is found (checked by `cargo xtask ci` preflight).
#[test]
fn s6_4_clang_lint() {
    assert!(parse_args(&["--clang-lint".into()]).unwrap().clang_lint);
    for bad in [
        &["--clang-lint", "--bless"][..],
        &["--clang-lint", "--no-clang"][..],
        &["--clang-lint", "--slip", FAKE][..],
    ] {
        let a: Vec<String> = bad.iter().map(|s| (*s).to_owned()).collect();
        assert!(parse_args(&a).is_err(), "{bad:?} must be rejected");
    }

    // SF-1: empty default `--clang-lint` selection must fail (not pass 0/0).
    // Checked before `find_clang`, so this assertion is compiler-free.
    let empty_f = Fixture::empty("transform-clang-lint-empty");
    let empty_root = empty_f.root().canonicalize().unwrap();
    let (code, out, _) = xtask_env(&empty_root, &["--clang-lint"], &[]);
    assert_eq!(code, Some(1), "empty default --clang-lint must fail: out={out}");
    assert!(out.contains("clang-lint: no migrate tests found"), "{out}");

    let f = Fixture::empty("transform-clang-lint");
    let root = f.root().canonicalize().unwrap();
    let make =
        |name: &str, txt: &str, expect: &str, pre: &[(&str, &str)], post: &[(&str, &str)]| {
            let dir = root.join("tests/transform/migrate").join(name);
            std::fs::create_dir_all(dir.join("pre")).unwrap();
            std::fs::write(dir.join("test.txt"), txt).unwrap();
            std::fs::write(dir.join("why.md"), "09 §5.1: clang lint test.\n").unwrap();
            std::fs::write(dir.join("expect.txt"), expect).unwrap();
            std::fs::write(
                dir.join("pre/fake.txt"),
                "== migrate *\nerr slip: unknown command `migrate`\nexit 2\n",
            )
            .unwrap();
            for (p, c) in pre {
                let dst = dir.join("pre").join(p);
                std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
                std::fs::write(dst, c).unwrap();
            }
            if !post.is_empty() {
                for (p, c) in post {
                    let dst = dir.join("post").join(p);
                    std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
                    std::fs::write(dst, c).unwrap();
                }
            }
            dir
        };
    let ver = "spec: namespace-migration §5.1\nrun: migrate --from legacy --to acme\n\
               state: verified\nxfail: needs M4-M1a\n";
    let refu = "spec: namespace-migration §5.3\nrun: migrate --from legacy --to acme\n\
                state: refused\nxfail: needs M4-M1b\n";
    let none = "spec: namespace-migration §5.1\nrun: migrate --from legacy --to acme\n\
                state: verified\npost: none\nxfail: needs M4-M1a\n";
    let exp_ver = "state verified\n";
    let exp_ref = "refuse(macro_body) a.cpp:1:1 pin legacy::f\n";

    let ok_dir = make(
        "ok",
        ver,
        exp_ver,
        &[(
            "a.cpp",
            "namespace legacy { constexpr int f() { return 1; } }\nstatic_assert(legacy::f() == 1);\n",
        )],
        &[(
            "a.cpp",
            "namespace acme { constexpr int f() { return 1; } }\nstatic_assert(acme::f() == 1);\n",
        )],
    );
    let ref_dir = make(
        "ref-ok",
        refu,
        exp_ref,
        &[("a.cpp", "namespace legacy { int f() { return 1; } }\n")],
        &[],
    );
    let ref_bad_pre =
        make("ref-bad-pre", refu, exp_ref, &[("a.cpp", "namespace legacy { int f( = 1; }\n")], &[]);
    let none_dir = make(
        "none-ok",
        none,
        exp_ver,
        &[("a.cpp", "namespace legacy { int f() { return 1; } }\n")],
        &[],
    );
    let bad_pre = make(
        "bad-pre",
        ver,
        exp_ver,
        &[("a.cpp", "namespace legacy { int f( = 1; }\n")],
        &[("a.cpp", "namespace acme { int f() { return 1; } }\n")],
    );
    let bad_post = make(
        "bad-post",
        ver,
        exp_ver,
        &[(
            "a.cpp",
            "namespace legacy { constexpr int f() { return 1; } }\nstatic_assert(legacy::f() == 1);\n",
        )],
        &[(
            "a.cpp",
            "namespace acme { constexpr int f() { return 2; } }\nstatic_assert(acme::f() == 1);\n",
        )],
    );
    let uncompiled_post = make(
        "uncompiled-post",
        ver,
        exp_ver,
        &[
            ("a.cpp", "namespace legacy { int f() { return 1; } }\n"),
            ("unused.h", "namespace legacy { int u() { return 1; } }\n"),
        ],
        &[("unused.h", "namespace acme { int u() { return 1; } }\n")],
    );

    let judge = |d: &Path, c: Option<&Path>| {
        let t = parse_test(d).unwrap();
        let work = root.join("target/transform/migrate").join(&t.name);
        run_test(&t, Path::new(FAKE), &work, c, false)
    };

    // MF-2: when clang is absent, `judge` sets `clang_skipped` for `migrate`
    // cases so the gate fails unless `--no-clang` was given. (Compiler-free.)
    let no_clang_rep = judge(&ok_dir, None);
    assert_eq!(no_clang_rep.outcome, Outcome::XFail);
    assert!(no_clang_rep.clang_skipped, "migrate case without clang must set clang_skipped");
    let (code, out, _) = xtask_env(
        &root,
        &["--slip", FAKE, "--only", "migrate/ok"],
        &[("SLIP_CLANG", ""), ("PATH", "")],
    );
    assert_eq!(code, Some(1), "missing clang without --no-clang must fail gate: out={out}");
    assert!(out.contains("clang oracle skipped: 1 (no compiler:"), "{out}");
    let (code, out, _) = xtask_env(
        &root,
        &["--slip", FAKE, "--only", "migrate/ok", "--no-clang"],
        &[("SLIP_CLANG", ""), ("PATH", "")],
    );
    assert_eq!(code, Some(0), "missing clang with --no-clang passes: out={out}");
    assert!(out.contains("clang oracle skipped: 1 (--no-clang)"), "{out}");

    // Gate prerequisite (WP-240): clang++ must be present; never skip.
    let clang = find_clang(&|n| std::env::var_os(n)).expect(
        "s6_4_clang_lint: no clang++ ($SLIP_CLANG, clang++-19, or clang++) (checked by `cargo xtask ci` preflight)",
    );
    let clang_env = [("SLIP_CLANG", clang.to_str().unwrap())];

    let lint = |d: &Path| {
        let t = parse_test(d).unwrap();
        let work = root.join("target/transform/migrate").join(&t.name);
        clang_lint_one(&t, &work, &clang)
    };
    assert_eq!(lint(&ok_dir), Outcome::Pass);
    assert_eq!(lint(&ref_dir), Outcome::Pass);
    assert_eq!(lint(&none_dir), Outcome::Pass);
    assert!(matches!(lint(&bad_pre), Outcome::Fail(m) if m.starts_with("pre/:")));
    assert!(matches!(lint(&bad_post), Outcome::Fail(m) if m.starts_with("post/:")));
    assert!(
        matches!(lint(&uncompiled_post), Outcome::Fail(m) if m.contains("not compiled: unused.h"))
    );

    // SF-1: `judge` (via `run_test`) with real clang catches bad expected `post/`
    // (Mutant B) and bad `pre/` on a refused case (Mutant D) as `ERROR` (never
    // masked by `xfail`).
    assert_eq!(judge(&ok_dir, Some(&clang)).outcome, Outcome::XFail);
    assert!(!judge(&ok_dir, Some(&clang)).clang_skipped);
    assert!(
        matches!(
            judge(&bad_post, Some(&clang)).outcome,
            Outcome::Error(m) if m.contains("the expected post-image is not accepted by clang")
        ),
        "judge with clang must report bad expected post/ as ERROR"
    );
    assert!(
        matches!(
            judge(&uncompiled_post, Some(&clang)).outcome,
            Outcome::Error(m) if m.contains("post-image not compiled: unused.h")
        ),
        "judge with clang must report uncompiled expected post/ as ERROR"
    );
    assert!(
        matches!(
            judge(&ref_bad_pre, Some(&clang)).outcome,
            Outcome::Error(m) if m.contains("the pre-image is not accepted by clang")
        ),
        "judge with clang must report refused case with bad pre/ as ERROR"
    );

    // End-to-end CLI invocation of `cargo xtask transform --clang-lint --only migrate/ok`.
    let path_env = std::env::var_os("PATH");
    let resolved_clang = xtask::transform::resolve_clang_path(&clang, &root, path_env.as_deref());
    let clang_ver = xtask::transform::probe_clang_version(&resolved_clang, &root, &root).unwrap();
    let expected_oracle = xtask::transform::format_clang_oracle(&resolved_clang, &clang_ver);
    let (code, out, err) = xtask_env(&root, &["--clang-lint", "--only", "migrate/ok"], &clang_env);
    assert_eq!((code, err.as_str()), (Some(0), ""), "out={out}");
    assert_eq!(out, format!("{expected_oracle}\nclang-lint: 1 passed, 0 failed\n"));
    let (code, out, _) =
        xtask_env(&root, &["--clang-lint", "--only", "migrate/bad-post"], &clang_env);
    assert_eq!(code, Some(1), "out={out}");
    assert!(out.contains("FAIL migrate/bad-post: post/:"), "{out}");
    assert!(out.contains("clang-lint: 0 passed, 1 failed\n"), "{out}");

    // N-2 (Mutant D): default `--clang-lint` with no `--only` selects area
    // `migrate` and ignores non-`migrate` areas (such as `rename`).
    let def_f = Fixture::empty("transform-clang-lint-default");
    let def_root = def_f.root().canonicalize().unwrap();
    let m_dir = def_root.join("tests/transform/migrate/ok");
    std::fs::create_dir_all(m_dir.join("pre")).unwrap();
    std::fs::create_dir_all(m_dir.join("post")).unwrap();
    std::fs::write(m_dir.join("test.txt"), ver).unwrap();
    std::fs::write(m_dir.join("why.md"), "09 §5.1: default selection test.\n").unwrap();
    std::fs::write(m_dir.join("expect.txt"), exp_ver).unwrap();
    std::fs::write(m_dir.join("pre/a.cpp"), "namespace legacy { int f() { return 1; } }\n")
        .unwrap();
    std::fs::write(m_dir.join("post/a.cpp"), "namespace acme { int f() { return 1; } }\n").unwrap();
    let r_dir = def_root.join("tests/transform/rename/non-migrate");
    std::fs::create_dir_all(r_dir.join("pre")).unwrap();
    std::fs::write(
        r_dir.join("test.txt"),
        "spec: edits §9.1\nrun: rename --from a::f --to g\nstate: refused\n",
    )
    .unwrap();
    std::fs::write(r_dir.join("expect.txt"), "").unwrap();
    std::fs::write(r_dir.join("pre/a.cpp"), "not valid c++ at all {\n").unwrap();
    let (code, out, err) = xtask_env(&def_root, &["--clang-lint"], &clang_env);
    assert_eq!((code, err.as_str()), (Some(0), ""), "out={out}");
    assert_eq!(out, format!("{expected_oracle}\nclang-lint: 1 passed, 0 failed\n"));
}

// WP-177 FR1 (MF-1, SF-2, SF-3): migrate `expect.txt` set-matching and
// normative-line validation, `--bless` refusal for `migrate`, `oracle: no-clang`
// forbidden in `migrate`, and `stderr:` required-line directive.
#[test]
fn wp177_fr1_migrate_expect_bless_no_clang_and_stderr() {
    let f = Fixture::empty("transform-wp177-fr1");
    let root = f.root().canonicalize().unwrap();
    let dir = root.join("tests/transform/migrate/sample");
    let write = |rel: &str, text: &str| {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    let base = "spec: namespace-migration §5.1\nrun: migrate --from legacy --to acme\n\
                state: refused\n";
    write("test.txt", base);
    write("why.md", "09 §5.3: refusal test.\n");
    write("pre/a.cpp", "namespace legacy { int f() { return 1; } }\n");
    write("expect.txt", "refuse(macro_body) a.cpp:1:1 pin legacy::f\n");

    // SF-2: `oracle: no-clang` is forbidden in area `migrate`.
    write("test.txt", &format!("{base}oracle: no-clang skipped\n"));
    let err = parse_test(&dir).unwrap_err();
    assert!(
        err.contains("oracle: `no-clang` is forbidden in area `migrate`"),
        "unexpected error: {err}"
    );
    write("test.txt", base);
    assert!(parse_test(&dir).is_ok());

    // MF-1 & N-3 (Mutant N8): normative `expect.txt` validation in area `migrate`.
    for bad in [
        "plan <id>\n",
        "state bogus\n",
        "refused(macro_body) a.cpp:1:1 pin legacy::f\n",
        "refuse(macro_body) a.cpp:0:1 pin legacy::f\n",
        "refuse(macro_body) a.cpp:1:0 pin legacy::f\n",
        "refuse(macro_body) a.cpp:1:1\n",
    ] {
        write("expect.txt", bad);
        assert!(parse_test(&dir).is_err(), "non-normative expect `{bad:?}` must be rejected");
    }
    // SF-A: `state: refused` requires at least one `refuse(` line in `expect.txt`.
    for no_refuse in ["", "state refused\n"] {
        write("expect.txt", no_refuse);
        let err = parse_test(&dir).unwrap_err();
        assert!(
            err.contains("requires at least one `refuse(` line"),
            "refused case without refuse( line `{no_refuse:?}` must fail: {err}"
        );
    }
    for good in [
        "refuse(macro_body) a.cpp:1:1 pin legacy::f()\n",
        "refuse(operator_unknown) a.cpp:14:65 pin none\n",
        "refuse(contested) a.cpp:7:10 pin none\n",
        "refuse(conditional_split) a.cpp:4:1 pin legacy::m1(), legacy::m2(int, int)\n",
        "refuse(macro_body) a.cpp:1:1 pin legacy::f()\nstate refused\n",
    ] {
        write("expect.txt", good);
        assert!(parse_test(&dir).is_ok(), "normative expect `{good:?}` must be accepted");
    }
    // Non-refused states accept `state ...` or empty `expect.txt` without `refuse(`.
    write(
        "test.txt",
        "spec: namespace-migration §5.1\nrun: migrate --from legacy --to acme\n\
         state: verified\npost: none\n",
    );
    for good in ["state verified\n", "state verified_with_residue\n", ""] {
        write("expect.txt", good);
        assert!(parse_test(&dir).is_ok(), "normative non-refused expect `{good:?}` must pass");
    }
    write("test.txt", base);

    // MF-1: `--bless` is refused for area `migrate` with an `ERROR` naming the
    // case (even under `xfail`), without modifying `expect.txt`.
    let oracle_text = "refuse(macro_body) a.cpp:1:1 pin legacy::f\n";
    write("expect.txt", oracle_text);
    write("test.txt", &format!("{base}xfail: needs M4-M1a\n"));
    let t = parse_test(&dir).unwrap();
    let work = root.join("target/transform/migrate/sample");
    let outcome = run_one(&t, Path::new(FAKE), &work, None, true);
    assert!(
        matches!(
            &outcome,
            Outcome::Error(m) if m.contains("--bless") && m.contains("migrate/sample")
        ),
        "expected Error naming migrate/sample, got {outcome:?}"
    );
    assert_eq!(std::fs::read_to_string(dir.join("expect.txt")).unwrap(), oracle_text);

    // MF-1: set-matching in area `migrate`: extra stdout lines (`plan`, `edits`,
    // `result`, etc.) are allowed as long as every line of `expect.txt` appears;
    // a missing line fails.
    let mut set = empty_set();
    refuse(&mut set);
    let set_bytes = set.to_bytes();
    let set_id = formats::content_id(&set_bytes).unwrap();
    let r = result_of(State::Refused, set_id, d(0), d(0), 0);
    let r_bytes = r.to_bytes();
    let r_id = formats::content_id(&r_bytes).unwrap();
    let obj_dir = root.join("objects");
    std::fs::create_dir_all(&obj_dir).unwrap();
    std::fs::write(obj_dir.join("s.edts"), &set_bytes).unwrap();
    std::fs::write(obj_dir.join("s.rslt"), &r_bytes).unwrap();

    let script_with = |extra_out: &str| {
        format!(
            "== migrate *\n\
             publish edits {}\n\
             publish result {}\n\
             out plan {}\n\
             out transform {}\n\
             out round 1\n\
             out edits {set_id}\n\
             out state refused\n\
             {extra_out}\
             out result {r_id}\n\
             out state refused\n\
             exit 1\n",
            obj_dir.join("s.edts").display(),
            obj_dir.join("s.rslt").display(),
            hex(0x11),
            hex(0x22),
        )
    };
    write("test.txt", &format!("{base}oracle: no-determinism test\n"));
    write("expect.txt", "refuse(macro_body) a.cpp:1:1 pin legacy::f\nstate refused\n");
    write("pre/fake.txt", &script_with("out refuse(macro_body) a.cpp:1:1 pin legacy::f\n"));
    let t = parse_test(&dir).unwrap();
    assert_eq!(run_one(&t, Path::new(FAKE), &work, None, false), Outcome::Pass);

    // Missing expected line in stdout fails.
    write("pre/fake.txt", &script_with("out refuse(macro_body) a.cpp:9:1 pin legacy::f\n"));
    assert!(
        matches!(
            run_one(&t, Path::new(FAKE), &work, None, false),
            Outcome::Fail(m) if m.contains("not found in stdout")
        ),
        "missing normative line must fail"
    );

    // SF-A: an unexpected extra `refuse(` line in stdout fails (refuse-set equality).
    write(
        "pre/fake.txt",
        &script_with(
            "out refuse(macro_body) a.cpp:1:1 pin legacy::f\n\
             out refuse(macro_body) a.cpp:2:1 pin legacy::g\n",
        ),
    );
    assert!(
        matches!(
            run_one(&t, Path::new(FAKE), &work, None, false),
            Outcome::Fail(m) if m.contains("unexpected refusal")
                && m.contains("refuse(macro_body) a.cpp:2:1 pin legacy::g")
        ),
        "extra unexpected refuse( line in stdout must fail"
    );

    // SF-3 / M-1: `stderr:` directive matches verbatim or after `slip: `, fails
    // when absent, including on `state: input` (exit 3) and `state: usage`.
    let udir = root.join("tests/transform/migrate/usage-stderr");
    let uwrite = |rel: &str, text: &str| {
        let p = udir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    let utxt = "spec: namespace-migration §3.1\n\
                run: migrate --from legacy --to acme\n\
                state: input\n\
                stderr: slip: policy: stay legacy::missing names no entity\n\
                oracle: no-determinism test\n";
    uwrite("test.txt", utxt);
    uwrite("why.md", "09 §3.1: policy names nothing.\n");
    uwrite("pre/a.cpp", "namespace legacy { int f() { return 1; } }\n");
    uwrite("expect.txt", "");
    let uwork = root.join("target/transform/migrate/usage-stderr");

    // Matches verbatim with `slip: ` prefix (status 3).
    uwrite(
        "pre/fake.txt",
        "== migrate *\nerr slip: policy: stay legacy::missing names no entity\nexit 3\n",
    );
    let ut = parse_test(&udir).unwrap();
    assert_eq!(ut.exit, 3);
    assert_eq!(ut.stderr, ["slip: policy: stay legacy::missing names no entity"]);
    assert_eq!(run_one(&ut, Path::new(FAKE), &uwork, None, false), Outcome::Pass);

    // Fails when stderr does not contain the required line.
    uwrite("pre/fake.txt", "== migrate *\nerr slip: some other input error\nexit 3\n");
    assert!(
        matches!(
            run_one(&ut, Path::new(FAKE), &uwork, None, false),
            Outcome::Fail(m) if m.contains("stderr: expected line `slip: policy: stay legacy::missing names no entity` not found in stderr")
        ),
        "missing stderr line must fail"
    );

    // N-3 (Mutant N7): `stderr:` without the `slip: ` prefix still matches a
    // `slip: <line>` stderr line, and fails when absent.
    let utxt_bare = "spec: namespace-migration §3.1\n\
                     run: migrate --from legacy --to acme\n\
                     state: input\n\
                     stderr: policy: stay legacy::missing names no entity\n\
                     oracle: no-determinism test\n";
    uwrite("test.txt", utxt_bare);
    uwrite(
        "pre/fake.txt",
        "== migrate *\nerr slip: policy: stay legacy::missing names no entity\nexit 3\n",
    );
    let ut_bare = parse_test(&udir).unwrap();
    assert_eq!(run_one(&ut_bare, Path::new(FAKE), &uwork, None, false), Outcome::Pass);
    uwrite("pre/fake.txt", "== migrate *\nerr slip: some other input error\nexit 3\n");
    assert!(
        matches!(
            run_one(&ut_bare, Path::new(FAKE), &uwork, None, false),
            Outcome::Fail(m) if m.contains("stderr: expected line `policy: stay legacy::missing names no entity` not found in stderr")
        ),
        "missing bare stderr line must fail"
    );
}

// ------------------------------------------------ WP-178 FR2 adversarial sweep

fn make_migrate_case(
    root: &Path,
    name: &str,
    txt: &str,
    expect: &str,
    pre: &[(&str, &str)],
    post: &[(&str, &str)],
) -> PathBuf {
    let dir = root.join("tests/transform/migrate").join(name);
    std::fs::create_dir_all(dir.join("pre")).unwrap();
    std::fs::write(dir.join("test.txt"), txt).unwrap();
    std::fs::write(dir.join("why.md"), "09 §5.1: adversarial variant fixture.\n").unwrap();
    std::fs::write(dir.join("expect.txt"), expect).unwrap();
    std::fs::write(
        dir.join("pre/fake.txt"),
        "== migrate *\nerr slip: unknown command `migrate`\nexit 2\n",
    )
    .unwrap();
    for (p, c) in pre {
        let dst = dir.join("pre").join(p);
        std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
        std::fs::write(dst, c).unwrap();
    }
    for (p, c) in post {
        let dst = dir.join("post").join(p);
        std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
        std::fs::write(dst, c).unwrap();
    }
    dir
}

fn require_clang(test_name: &str) -> PathBuf {
    find_clang(&|n| std::env::var_os(n)).unwrap_or_else(|| {
        panic!(
            "{test_name}: no clang++ ($SLIP_CLANG, clang++-19, or clang++) \
             (checked by `cargo xtask ci` preflight)"
        )
    })
}

// Adversarial variant (axis: another file / `#include`): pre/post across header
// + `.cpp`, read-only `dep/dep.h`, missing header in `pre/` vs `post/`, and
// dropped `#include` leaving a modified `post/` header uncompiled.
#[test]
fn wp178_fr2_variant_include_header_readonly_and_missing() {
    let f = Fixture::empty("transform-wp178-variant-include");
    let root = f.root().canonicalize().unwrap();
    let ver = "spec: namespace-migration §6.2\nrun: migrate --from legacy --to acme\n\
               state: verified\nxfail: needs M4-R1a\n";
    let exp = "state verified\n";
    let dep_h = "namespace legacy { struct Dep { int v; }; constexpr int dep_val(int x) { return x + 1; } }\n";

    let ok = make_migrate_case(
        &root,
        "hdr-ok",
        ver,
        exp,
        &[
            ("dep/dep.h", dep_h),
            (
                "hdr.h",
                "#include \"dep.h\"\nnamespace legacy { constexpr int f(Dep d) { return dep_val(d.v); } }\n",
            ),
            ("a.cpp", "#include \"hdr.h\"\nstatic_assert(legacy::f(legacy::Dep{4}) == 5);\n"),
        ],
        &[
            (
                "hdr.h",
                "#include \"dep.h\"\nnamespace acme { constexpr int f(legacy::Dep d) { return legacy::dep_val(d.v); } }\n",
            ),
            ("a.cpp", "#include \"hdr.h\"\nstatic_assert(acme::f(legacy::Dep{4}) == 5);\n"),
        ],
    );
    let bad_post_hdr = make_migrate_case(
        &root,
        "hdr-bad-post",
        ver,
        exp,
        &[
            ("dep/dep.h", dep_h),
            (
                "hdr.h",
                "#include \"dep.h\"\nnamespace legacy { constexpr int f(Dep d) { return dep_val(d.v); } }\n",
            ),
            ("a.cpp", "#include \"hdr.h\"\nstatic_assert(legacy::f(legacy::Dep{4}) == 5);\n"),
        ],
        &[(
            "hdr.h",
            "#include \"dep.h\"\nnamespace legacy { constexpr int f(Dep d) { return dep_val(d.v) + 1; } }\n",
        )],
    );
    let missing_pre_hdr = make_migrate_case(
        &root,
        "hdr-missing-pre",
        ver,
        exp,
        &[("a.cpp", "#include \"no_such.h\"\nnamespace legacy { int f() { return 1; } }\n")],
        &[("a.cpp", "namespace acme { int f() { return 1; } }\n")],
    );
    let missing_post_hdr = make_migrate_case(
        &root,
        "hdr-missing-post",
        ver,
        exp,
        &[
            ("hdr.h", "namespace legacy { constexpr int f() { return 1; } }\n"),
            ("a.cpp", "#include \"hdr.h\"\nstatic_assert(legacy::f() == 1);\n"),
        ],
        &[("a.cpp", "#include \"no_such.h\"\nnamespace acme { int g() { return 1; } }\n")],
    );
    let dropped_inc = make_migrate_case(
        &root,
        "hdr-dropped-include",
        ver,
        exp,
        &[
            ("hdr.h", "namespace legacy { constexpr int f() { return 1; } }\n"),
            ("a.cpp", "#include \"hdr.h\"\nstatic_assert(legacy::f() == 1);\n"),
        ],
        &[
            ("hdr.h", "namespace acme { constexpr int f() { return 1; } }\n"),
            (
                "a.cpp",
                "namespace acme { constexpr int g() { return 1; } }\nstatic_assert(acme::g() == 1);\n",
            ),
        ],
    );

    // Compiler-free: default `readonly` picks up `dep/` and `tu` excludes `dep/`.
    let parsed_ok = parse_test(&ok).unwrap();
    assert_eq!(parsed_ok.readonly, ["dep"]);
    assert_eq!(parsed_ok.tu, ["a.cpp"]);

    let clang = require_clang("wp178_fr2_variant_include_header_readonly_and_missing");
    let lint = |d: &Path| {
        let t = parse_test(d).unwrap();
        let work = root.join("target/transform/migrate").join(&t.name);
        clang_lint_one(&t, &work, &clang)
    };
    let judge = |d: &Path| {
        let t = parse_test(d).unwrap();
        let work = root.join("target/transform/migrate").join(&t.name);
        run_test(&t, Path::new(FAKE), &work, Some(&clang), false)
    };

    assert_eq!(lint(&ok), Outcome::Pass);
    assert_eq!(judge(&ok).outcome, Outcome::XFail);
    assert!(matches!(lint(&bad_post_hdr), Outcome::Fail(m) if m.starts_with("post/:")));
    assert!(matches!(
        judge(&bad_post_hdr).outcome,
        Outcome::Error(m) if m.contains("the expected post-image is not accepted by clang")
    ));
    assert!(matches!(lint(&missing_pre_hdr), Outcome::Fail(m) if m.starts_with("pre/:")));
    assert!(matches!(
        judge(&missing_pre_hdr).outcome,
        Outcome::Error(m) if m.contains("the pre-image is not accepted by clang")
    ));
    assert!(matches!(lint(&missing_post_hdr), Outcome::Fail(m) if m.starts_with("post/:")));
    assert!(matches!(
        judge(&missing_post_hdr).outcome,
        Outcome::Error(m) if m.contains("the expected post-image is not accepted by clang")
    ));
    assert!(matches!(
        lint(&dropped_inc),
        Outcome::Fail(m) if m.contains("post-image not compiled: hdr.h")
    ));
    assert!(matches!(
        judge(&dropped_inc).outcome,
        Outcome::Error(m) if m.contains("post-image not compiled: hdr.h")
    ));
}

// Adversarial variant (axis: macro expansion): macros expanding across header
// + `.cpp` in `pre/` and `post/`, wrong post-expansion result, and broken macro
// expansion in `pre/` on a refused case.
#[test]
fn wp178_fr2_variant_macro_expansion() {
    let f = Fixture::empty("transform-wp178-variant-macro");
    let root = f.root().canonicalize().unwrap();
    let ver = "spec: namespace-migration §9.3\nrun: migrate --from legacy --to acme\n\
               state: verified\nxfail: needs M4-R5\n";
    let refu = "spec: namespace-migration §5.3\nrun: migrate --from legacy --to acme\n\
                state: refused\nxfail: needs M4-M1b\n";

    let ok = make_migrate_case(
        &root,
        "macro-ok",
        ver,
        "state verified\n",
        &[
            ("m.h", "#define CALL(x) legacy::x()\n"),
            (
                "a.cpp",
                "#include \"m.h\"\nnamespace legacy { constexpr int f() { return 7; } }\n\
                 static_assert(CALL(f) == 7);\n",
            ),
        ],
        &[
            ("m.h", "#define CALL(x) acme::x()\n"),
            (
                "a.cpp",
                "#include \"m.h\"\nnamespace acme { constexpr int f() { return 7; } }\n\
                 static_assert(CALL(f) == 7);\n",
            ),
        ],
    );
    let bad_post = make_migrate_case(
        &root,
        "macro-bad-post",
        ver,
        "state verified\n",
        &[
            ("m.h", "#define CALL(x) legacy::x()\n"),
            (
                "a.cpp",
                "#include \"m.h\"\nnamespace legacy { constexpr int f() { return 7; } }\n\
                 namespace acme { constexpr int f() { return 99; } }\n\
                 static_assert(CALL(f) == 7);\n",
            ),
        ],
        &[("m.h", "#define CALL(x) acme::x()\n")],
    );
    let bad_pre_refused = make_migrate_case(
        &root,
        "macro-bad-pre-refused",
        refu,
        "refuse(macro_body) a.cpp:3:1 pin legacy::f()\n",
        &[(
            "a.cpp",
            "#define BROKEN(x) legacy::missing_##x()\n\
             namespace legacy { constexpr int f() { return 1; } }\n\
             int y = BROKEN(f);\n",
        )],
        &[],
    );

    assert!(parse_test(&ok).is_ok());
    assert!(parse_test(&bad_pre_refused).is_ok());

    let clang = require_clang("wp178_fr2_variant_macro_expansion");
    let lint = |d: &Path| {
        let t = parse_test(d).unwrap();
        let work = root.join("target/transform/migrate").join(&t.name);
        clang_lint_one(&t, &work, &clang)
    };
    let judge = |d: &Path| {
        let t = parse_test(d).unwrap();
        let work = root.join("target/transform/migrate").join(&t.name);
        run_test(&t, Path::new(FAKE), &work, Some(&clang), false)
    };

    assert_eq!(lint(&ok), Outcome::Pass);
    assert_eq!(judge(&ok).outcome, Outcome::XFail);
    assert!(matches!(lint(&bad_post), Outcome::Fail(m) if m.starts_with("post/:")));
    assert!(matches!(
        judge(&bad_post).outcome,
        Outcome::Error(m) if m.contains("the expected post-image is not accepted by clang")
    ));
    assert!(matches!(lint(&bad_pre_refused), Outcome::Fail(m) if m.starts_with("pre/:")));
    assert!(matches!(
        judge(&bad_pre_refused).outcome,
        Outcome::Error(m) if m.contains("the pre-image is not accepted by clang")
    ));
}

// Adversarial variant (axis: template / instantiation): class & function
// template defined in header, instantiated in `.cpp`, broken instantiation in
// `post/`, and template-argument pin syntax in `expect.txt`.
#[test]
fn wp178_fr2_variant_template_instantiation() {
    let f = Fixture::empty("transform-wp178-variant-template");
    let root = f.root().canonicalize().unwrap();
    let ver = "spec: namespace-migration §6.2\nrun: migrate --from legacy --to acme\n\
               state: verified\nxfail: needs M4-R6\n";
    let refu = "spec: namespace-migration §6.2\nrun: migrate --from legacy --to acme\n\
                state: refused\nxfail: needs M4-R6\n";

    let ok = make_migrate_case(
        &root,
        "tmpl-ok",
        ver,
        "state verified\n",
        &[
            (
                "tmpl.h",
                "namespace legacy { struct Tag {}; constexpr int eval(Tag) { return 3; } }\n\
                 template <class T> constexpr int run_eval(T x) { return eval(x); }\n",
            ),
            ("a.cpp", "#include \"tmpl.h\"\nstatic_assert(run_eval(legacy::Tag{}) == 3);\n"),
        ],
        &[
            (
                "tmpl.h",
                "namespace acme { struct Tag {}; constexpr int eval(Tag) { return 3; } }\n\
                 template <class T> constexpr int run_eval(T x) { return eval(x); }\n",
            ),
            ("a.cpp", "#include \"tmpl.h\"\nstatic_assert(run_eval(acme::Tag{}) == 3);\n"),
        ],
    );
    let bad_post = make_migrate_case(
        &root,
        "tmpl-bad-post",
        ver,
        "state verified\n",
        &[
            (
                "tmpl.h",
                "namespace legacy { struct Tag {}; constexpr int eval(Tag) { return 3; } }\n\
                 template <class T> constexpr int run_eval(T x) { return eval(x); }\n",
            ),
            ("a.cpp", "#include \"tmpl.h\"\nstatic_assert(run_eval(legacy::Tag{}) == 3);\n"),
        ],
        &[(
            "tmpl.h",
            "namespace legacy { struct Tag {}; }\n\
                 namespace acme { constexpr int eval(legacy::Tag) { return 3; } }\n\
                 template <class T> constexpr int run_eval(T x) { return eval(x); }\n",
        )],
    );
    let tmpl_ref = make_migrate_case(
        &root,
        "tmpl-refused-pin",
        refu,
        "refuse(dependent) inc/tmpl.h:4:12 pin legacy::Box<int>, legacy::eval(int)\n",
        &[
            (
                "inc/tmpl.h",
                "namespace legacy { template <class T> struct Box {}; int eval(int); }\n",
            ),
            ("a.cpp", "#include \"inc/tmpl.h\"\nlegacy::Box<int> b;\n"),
        ],
        &[],
    );

    // Compiler-free: template-id pin syntax accepted in `expect.txt`.
    assert!(parse_test(&tmpl_ref).is_ok());

    let clang = require_clang("wp178_fr2_variant_template_instantiation");
    let lint = |d: &Path| {
        let t = parse_test(d).unwrap();
        let work = root.join("target/transform/migrate").join(&t.name);
        clang_lint_one(&t, &work, &clang)
    };
    let judge = |d: &Path| {
        let t = parse_test(d).unwrap();
        let work = root.join("target/transform/migrate").join(&t.name);
        run_test(&t, Path::new(FAKE), &work, Some(&clang), false)
    };

    assert_eq!(lint(&ok), Outcome::Pass);
    assert_eq!(lint(&tmpl_ref), Outcome::Pass);
    assert_eq!(judge(&ok).outcome, Outcome::XFail);
    assert!(matches!(lint(&bad_post), Outcome::Fail(m) if m.starts_with("post/:")));
    assert!(matches!(
        judge(&bad_post).outcome,
        Outcome::Error(m) if m.contains("the expected post-image is not accepted by clang")
    ));
}

// Adversarial variant (axis: unnamed / inline namespace): inline namespace and
// unnamed namespace across header + `.cpp`, plus broken post-image lookup.
#[test]
fn wp178_fr2_variant_unnamed_and_inline_namespace() {
    let f = Fixture::empty("transform-wp178-variant-ns");
    let root = f.root().canonicalize().unwrap();
    let ver = "spec: namespace-migration §6.2\nrun: migrate --from legacy --to acme\n\
               state: verified\nxfail: needs M4-R1a\n";

    let ok = make_migrate_case(
        &root,
        "ns-inline-unnamed-ok",
        ver,
        "state verified\n",
        &[
            (
                "ns.h",
                "namespace legacy { inline namespace v1 { constexpr int f() { return 11; } } }\n",
            ),
            (
                "a.cpp",
                "#include \"ns.h\"\n\
                 namespace legacy { namespace { constexpr int local_v() { return f() + 1; } } }\n\
                 static_assert(legacy::local_v() == 12);\n",
            ),
        ],
        &[
            (
                "ns.h",
                "namespace acme { inline namespace v1 { constexpr int f() { return 11; } } }\n",
            ),
            (
                "a.cpp",
                "#include \"ns.h\"\n\
                 namespace acme { namespace { constexpr int local_v() { return f() + 1; } } }\n\
                 static_assert(acme::local_v() == 12);\n",
            ),
        ],
    );
    let bad_inline_post = make_migrate_case(
        &root,
        "ns-inline-dropped-post",
        ver,
        "state verified\n",
        &[
            (
                "ns.h",
                "namespace legacy { inline namespace v1 { constexpr int f() { return 11; } } }\n",
            ),
            ("a.cpp", "#include \"ns.h\"\nstatic_assert(legacy::f() == 11);\n"),
        ],
        &[
            ("ns.h", "namespace acme { namespace v1 { constexpr int f() { return 11; } } }\n"),
            ("a.cpp", "#include \"ns.h\"\nstatic_assert(acme::f() == 11);\n"),
        ],
    );
    let bad_unnamed_post = make_migrate_case(
        &root,
        "ns-unnamed-bad-post",
        ver,
        "state verified\n",
        &[(
            "a.cpp",
            "namespace legacy { namespace { constexpr int helper() { return 5; } } }\n\
             namespace legacy { constexpr int use() { return helper(); } }\n\
             static_assert(legacy::use() == 5);\n",
        )],
        &[(
            "a.cpp",
            "namespace legacy { namespace { constexpr int helper() { return 5; } } }\n\
             namespace acme { constexpr int use() { return helper(); } }\n\
             static_assert(acme::use() == 5);\n",
        )],
    );

    let clang = require_clang("wp178_fr2_variant_unnamed_and_inline_namespace");
    let lint = |d: &Path| {
        let t = parse_test(d).unwrap();
        let work = root.join("target/transform/migrate").join(&t.name);
        clang_lint_one(&t, &work, &clang)
    };
    let judge = |d: &Path| {
        let t = parse_test(d).unwrap();
        let work = root.join("target/transform/migrate").join(&t.name);
        run_test(&t, Path::new(FAKE), &work, Some(&clang), false)
    };

    assert_eq!(lint(&ok), Outcome::Pass);
    assert_eq!(judge(&ok).outcome, Outcome::XFail);
    assert!(matches!(lint(&bad_inline_post), Outcome::Fail(m) if m.starts_with("post/:")));
    assert!(matches!(
        judge(&bad_inline_post).outcome,
        Outcome::Error(m) if m.contains("the expected post-image is not accepted by clang")
    ));
    assert!(matches!(lint(&bad_unnamed_post), Outcome::Fail(m) if m.starts_with("post/:")));
    assert!(matches!(
        judge(&bad_unnamed_post).outcome,
        Outcome::Error(m) if m.contains("the expected post-image is not accepted by clang")
    ));
}

// Adversarial variant (axis: nesting): nested directories (`inc/deep/`, `src/`,
// `dep/nested/`), nested namespaces, multi-TU discovery, nested uncompiled
// `post/` header, nested `cdb.json` directory with `..` depfile path, and
// nested path in `refuse(` anchor.
#[test]
fn wp178_fr2_variant_nesting_multifile_and_dirs() {
    let f = Fixture::empty("transform-wp178-variant-nesting");
    let root = f.root().canonicalize().unwrap();
    let ver = "spec: namespace-migration §6.2\nrun: migrate --from legacy --to acme\n\
               state: verified\nxfail: needs M4-R1a\n";

    let ok = make_migrate_case(
        &root,
        "nested-ok",
        ver,
        "state verified\n",
        &[
            (
                "dep/nested/dep.h",
                "namespace legacy { namespace a { constexpr int base() { return 10; } } }\n",
            ),
            (
                "inc/deep/hdr.h",
                "#include \"nested/dep.h\"\n\
                 namespace legacy { namespace a { namespace b { constexpr int f() { return base() + 1; } } } }\n",
            ),
            (
                "src/u1.cpp",
                "#include \"inc/deep/hdr.h\"\nstatic_assert(legacy::a::b::f() == 11);\n",
            ),
            ("src/u2.cpp", "#include \"inc/deep/hdr.h\"\nint g() { return legacy::a::b::f(); }\n"),
        ],
        &[
            (
                "inc/deep/hdr.h",
                "#include \"nested/dep.h\"\n\
                 namespace acme { namespace a { namespace b { constexpr int f() { return legacy::a::base() + 1; } } } }\n",
            ),
            ("src/u1.cpp", "#include \"inc/deep/hdr.h\"\nstatic_assert(acme::a::b::f() == 11);\n"),
            ("src/u2.cpp", "#include \"inc/deep/hdr.h\"\nint g() { return acme::a::b::f(); }\n"),
        ],
    );
    let unused_nested = make_migrate_case(
        &root,
        "nested-unused-hdr",
        ver,
        "state verified\n",
        &[
            ("inc/deep/unused.h", "namespace legacy { int u() { return 1; } }\n"),
            ("src/u1.cpp", "namespace legacy { int f() { return 1; } }\n"),
        ],
        &[("inc/deep/unused.h", "namespace acme { int u() { return 1; } }\n")],
    );
    let nested_cdb = make_migrate_case(
        &root,
        "nested-cdb-dir",
        ver,
        "state verified\n",
        &[
            ("inc/deep/hdr.h", "namespace legacy { constexpr int f() { return 2; } }\n"),
            ("src/u1.cpp", "#include \"../inc/deep/hdr.h\"\nstatic_assert(legacy::f() == 2);\n"),
        ],
        &[
            ("inc/deep/hdr.h", "namespace acme { constexpr int f() { return 2; } }\n"),
            ("src/u1.cpp", "#include \"../inc/deep/hdr.h\"\nstatic_assert(acme::f() == 2);\n"),
        ],
    );
    std::fs::write(
        nested_cdb.join("cdb.json"),
        "[{\"directory\":\"@ROOT@/src\",\"arguments\":[\"kiln\",\"-std=c++20\",\"-c\",\"u1.cpp\"],\"file\":\"u1.cpp\"}]\n",
    )
    .unwrap();

    // Compiler-free: `default_tu` discovers nested `src/*.cpp` and excludes `dep/`.
    let parsed_ok = parse_test(&ok).unwrap();
    assert_eq!(parsed_ok.tu, ["src/u1.cpp", "src/u2.cpp"]);
    assert_eq!(parsed_ok.readonly, ["dep"]);

    let nested_ref = make_migrate_case(
        &root,
        "nested-refuse-anchor",
        "spec: namespace-migration §5.3\nrun: migrate --from legacy --to acme\n\
         state: refused\nxfail: needs M4-M1b\n",
        "refuse(inline_mismatch) inc/deep/hdr.h:1:1 pin legacy::a::b::f()\n",
        &[
            ("inc/deep/hdr.h", "namespace legacy { namespace a { namespace b { int f(); } } }\n"),
            ("src/u1.cpp", "#include \"inc/deep/hdr.h\"\n"),
        ],
        &[],
    );
    assert!(parse_test(&nested_ref).is_ok());

    let clang = require_clang("wp178_fr2_variant_nesting_multifile_and_dirs");
    let lint = |d: &Path| {
        let t = parse_test(d).unwrap();
        let work = root.join("target/transform/migrate").join(&t.name);
        clang_lint_one(&t, &work, &clang)
    };

    assert_eq!(lint(&ok), Outcome::Pass);
    assert_eq!(lint(&nested_cdb), Outcome::Pass);
    assert_eq!(lint(&nested_ref), Outcome::Pass);
    assert!(matches!(
        lint(&unused_nested),
        Outcome::Fail(m) if m.contains("post-image not compiled: inc/deep/unused.h")
    ));
}

// Adversarial variant (axis: both orders): refusal-set ordering and `state`
// ordering (SF-A), unexpected refusal on `verified`, multi-`stderr:` ordering
// (SF-3/N7), directive ordering (`policy:`, `oracle: no-clang`, `state:`),
// multi-observer `cdb.json` ordering, and pre-vs-post clang error ordering.
#[test]
fn wp178_fr2_variant_both_orders() {
    let f = Fixture::empty("transform-wp178-variant-orders");
    let root = f.root().canonicalize().unwrap();

    // 1. Refusal set equality in both orders + `state refused` before/after `refuse(`.
    let mut set = empty_set();
    refuse(&mut set);
    let set_bytes = set.to_bytes();
    let set_id = formats::content_id(&set_bytes).unwrap();
    let r = result_of(State::Refused, set_id, d(0), d(0), 0);
    let r_bytes = r.to_bytes();
    let r_id = formats::content_id(&r_bytes).unwrap();
    let obj_dir = root.join("objects");
    std::fs::create_dir_all(&obj_dir).unwrap();
    std::fs::write(obj_dir.join("s.edts"), &set_bytes).unwrap();
    std::fs::write(obj_dir.join("s.rslt"), &r_bytes).unwrap();

    let script_ref = |extra_out: &str| {
        format!(
            "== migrate *\n\
             publish edits {}\n\
             publish result {}\n\
             out plan {}\n\
             out transform {}\n\
             out round 1\n\
             out edits {set_id}\n\
             out state refused\n\
             {extra_out}\
             out result {r_id}\n\
             out state refused\n\
             exit 1\n",
            obj_dir.join("s.edts").display(),
            obj_dir.join("s.rslt").display(),
            hex(0x11),
            hex(0x22),
        )
    };
    let r1 = "refuse(macro_body) a.cpp:1:1 pin legacy::f()";
    let r2 = "refuse(contested) b.cpp:2:5 pin none";
    let r3 = "refuse(inline_mismatch) c.cpp:3:1 pin legacy::g()";

    let ref_dir = make_migrate_case(
        &root,
        "orders-refuse",
        "spec: namespace-migration §5.3\nrun: migrate --from legacy --to acme\n\
         state: refused\noracle: no-determinism test\n",
        &format!("{r1}\n{r2}\nstate refused\n"),
        &[("a.cpp", "namespace legacy { int f() { return 1; } }\n")],
        &[],
    );
    let ref_work = root.join("target/transform/migrate/orders-refuse");

    // Forward order `[r1, r2]` and reverse order `[r2, r1]` both pass.
    for extra in [format!("out {r1}\nout {r2}\n"), format!("out {r2}\nout {r1}\n")] {
        std::fs::write(ref_dir.join("pre/fake.txt"), script_ref(&extra)).unwrap();
        let t = parse_test(&ref_dir).unwrap();
        assert_eq!(run_one(&t, Path::new(FAKE), &ref_work, None, false), Outcome::Pass);
    }
    // `state refused` BEFORE `refuse(` lines in `expect.txt` also accepted & passes.
    std::fs::write(ref_dir.join("expect.txt"), format!("state refused\n{r2}\n{r1}\n")).unwrap();
    let t = parse_test(&ref_dir).unwrap();
    assert_eq!(run_one(&t, Path::new(FAKE), &ref_work, None, false), Outcome::Pass);

    // Extra refusal prepended OR appended both fail.
    for extra in
        [format!("out {r3}\nout {r1}\nout {r2}\n"), format!("out {r1}\nout {r2}\nout {r3}\n")]
    {
        std::fs::write(ref_dir.join("pre/fake.txt"), script_ref(&extra)).unwrap();
        assert!(matches!(
            run_one(&t, Path::new(FAKE), &ref_work, None, false),
            Outcome::Fail(m) if m.contains("unexpected refusal") && m.contains(r3)
        ));
    }
    // Missing either `r1` or `r2` fails.
    for (present, missing) in [(r1, r2), (r2, r1)] {
        std::fs::write(ref_dir.join("pre/fake.txt"), script_ref(&format!("out {present}\n")))
            .unwrap();
        assert!(matches!(
            run_one(&t, Path::new(FAKE), &ref_work, None, false),
            Outcome::Fail(m) if m.contains("not found in stdout") && m.contains(missing)
        ));
    }

    // Unexpected `refuse(` line on a `state: verified` (0 refusals expected) run fails.
    let v_pre = "namespace legacy { int f() { return 1; } }\n";
    let v_post = "namespace acme { int f() { return 1; } }\n";
    let vwork = root.join("target/transform/migrate/orders-verified-unexpected-refuse");
    let v_tree_a = vwork.join("tree/a.cpp").to_string_lossy().into_owned().into_bytes();
    let mut v_set = empty_set();
    v_set.files = vec![FileRef {
        path: v_tree_a.clone(),
        size: v_pre.len() as u64,
        content: content_digest(v_pre.as_bytes()),
    }];
    v_set.edits = vec![edit(0, 10, 16, vec![spelled(KEY, "acme")])];
    let v_set_bytes = v_set.to_bytes();
    let v_set_id = formats::content_id(&v_set_bytes).unwrap();
    let v_ov = Overlay {
        edits: v_set_id,
        files: vec![OverlayFile {
            path: v_tree_a,
            pre: Content { size: v_pre.len() as u64, content: content_digest(v_pre.as_bytes()) },
            post: Content { size: v_post.len() as u64, content: content_digest(v_post.as_bytes()) },
            spans: Vec::new(),
        }],
        spellings: vec![Obligation { file: 0, lo: 10, hi: 14, key: d(KEY) }],
        heads: Vec::new(),
        spelling_roles: Vec::new(),
        residue: Vec::new(),
    };
    let v_decl_bytes = Declared::none().to_bytes();
    let v_decl_id = formats::content_id(&v_decl_bytes).unwrap();
    let v_ov_bytes = v_ov.to_bytes();
    let v_ov_id = formats::content_id(&v_ov_bytes).unwrap();
    let v_res = result_of(State::Verified, v_set_id, v_decl_id, v_ov_id, 1);
    let v_res_bytes = v_res.to_bytes();
    let v_res_id = formats::content_id(&v_res_bytes).unwrap();
    std::fs::write(obj_dir.join("v.edts"), &v_set_bytes).unwrap();
    std::fs::write(obj_dir.join("v.decl"), &v_decl_bytes).unwrap();
    std::fs::write(obj_dir.join("v.ovly"), &v_ov_bytes).unwrap();
    std::fs::write(obj_dir.join("v.rslt"), &v_res_bytes).unwrap();
    let ver_dir = make_migrate_case(
        &root,
        "orders-verified-unexpected-refuse",
        "spec: namespace-migration §5.1\nrun: migrate --from legacy --to acme\n\
         state: verified\noracle: no-determinism test\n\
         oracle: no-verify test\noracle: no-mutation test\noracle: no-back test\n",
        "state verified\n",
        &[("a.cpp", v_pre)],
        &[("a.cpp", v_post)],
    );
    let v_script = |extra_out: &str| {
        format!(
            "== migrate *\n\
             write a.cpp {}\n\
             publish edits {}\n\
             publish declared {}\n\
             publish overlay {}\n\
             publish result {}\n\
             out plan {}\n\
             out transform {}\n\
             out round 1\n\
             out edits {v_set_id}\n\
             out state accepted\n\
             out declared {v_decl_id}\n\
             out overlay {v_ov_id}\n\
             {extra_out}\
             out result {v_res_id}\n\
             out state verified\n\
             exit 0\n",
            esc(v_post),
            obj_dir.join("v.edts").display(),
            obj_dir.join("v.decl").display(),
            obj_dir.join("v.ovly").display(),
            obj_dir.join("v.rslt").display(),
            hex(0x11),
            hex(0x22),
        )
    };
    let vt = parse_test(&ver_dir).unwrap();
    std::fs::write(ver_dir.join("pre/fake.txt"), v_script("")).unwrap();
    assert_eq!(run_one(&vt, Path::new(FAKE), &vwork, None, false), Outcome::Pass);
    std::fs::write(ver_dir.join("pre/fake.txt"), v_script(&format!("out {r3}\n"))).unwrap();
    assert!(matches!(
        run_one(&vt, Path::new(FAKE), &vwork, None, false),
        Outcome::Fail(m) if m.contains("unexpected refusal") && m.contains(r3)
    ));

    // 2. Multi-`stderr:` in both orders (one prefixed, one bare) + prefix asymmetry.
    let err_dir = make_migrate_case(
        &root,
        "orders-stderr",
        "spec: namespace-migration §3.1\nrun: migrate --from legacy --to acme\n\
         state: input\n\
         stderr: slip: first input error\n\
         stderr: second input error\n\
         oracle: no-determinism test\n",
        "",
        &[("a.cpp", "namespace legacy { int f() { return 1; } }\n")],
        &[],
    );
    let err_work = root.join("target/transform/migrate/orders-stderr");
    let err_t = parse_test(&err_dir).unwrap();
    for script in [
        "== migrate *\nerr slip: first input error\nerr slip: second input error\nexit 3\n",
        "== migrate *\nerr slip: second input error\nerr slip: first input error\nexit 3\n",
    ] {
        std::fs::write(err_dir.join("pre/fake.txt"), script).unwrap();
        assert_eq!(run_one(&err_t, Path::new(FAKE), &err_work, None, false), Outcome::Pass);
    }
    // `stderr: slip: first input error` must NOT match bare `first input error`.
    std::fs::write(
        err_dir.join("pre/fake.txt"),
        "== migrate *\nerr first input error\nerr slip: second input error\nexit 3\n",
    )
    .unwrap();
    assert!(matches!(
        run_one(&err_t, Path::new(FAKE), &err_work, None, false),
        Outcome::Fail(m) if m.contains("expected line `slip: first input error` not found")
    ));

    // 3. Directive order in `test.txt`: `policy:`, `oracle: no-clang`, `state: refused`.
    let pol_dir = make_migrate_case(
        &root,
        "orders-directives",
        "policy: pol.txt\nspec: namespace-migration §3.1\n\
         state: refused\nrun: migrate --from legacy --to acme\n",
        &format!("{r1}\n"),
        &[("a.cpp", "namespace legacy { int f() { return 1; } }\n")],
        &[],
    );
    std::fs::write(pol_dir.join("pol.txt"), "stay legacy::f()\n").unwrap();
    let t_first = parse_test(&pol_dir).unwrap();
    std::fs::write(
        pol_dir.join("test.txt"),
        "spec: namespace-migration §3.1\nrun: migrate --from legacy --to acme\n\
         state: refused\npolicy: pol.txt\n",
    )
    .unwrap();
    let t_last = parse_test(&pol_dir).unwrap();
    assert_eq!(t_first, t_last);

    // `oracle: no-clang` rejected both at start and at end of `test.txt`.
    for txt in [
        "oracle: no-clang skip\nspec: namespace-migration §3.1\n\
         run: migrate --from legacy --to acme\nstate: refused\npolicy: pol.txt\n",
        "spec: namespace-migration §3.1\nrun: migrate --from legacy --to acme\n\
         state: refused\npolicy: pol.txt\noracle: no-clang skip\n",
    ] {
        std::fs::write(pol_dir.join("test.txt"), txt).unwrap();
        assert!(parse_test(&pol_dir).unwrap_err().contains("`no-clang` is forbidden"));
    }
    // `state: refused` before `run:` still enforces `>= 1 refuse(` in `expect.txt`.
    std::fs::write(
        pol_dir.join("test.txt"),
        "state: refused\nspec: namespace-migration §3.1\n\
         run: migrate --from legacy --to acme\npolicy: pol.txt\n",
    )
    .unwrap();
    std::fs::write(pol_dir.join("expect.txt"), "state refused\n").unwrap();
    assert!(parse_test(&pol_dir).unwrap_err().contains("requires at least one `refuse(` line"));

    // 4. Multi-observer `cdb.json` ordering + pre-vs-post error reporting order (clang).
    let clang = require_clang("wp178_fr2_variant_both_orders");
    let obs1 = "{\"directory\":\"@ROOT@\",\"arguments\":[\"kiln\",\"-std=c++20\",\"-DCONF=1\",\"-I@ROOT@\",\"-c\",\"a.cpp\"],\"file\":\"a.cpp\"}";
    let obs2 = "{\"directory\":\"@ROOT@\",\"arguments\":[\"kiln\",\"-std=c++20\",\"-DCONF=2\",\"-I@ROOT@\",\"-c\",\"a.cpp\"],\"file\":\"a.cpp\"}";
    let multi_obs_dir = make_migrate_case(
        &root,
        "orders-observers",
        "spec: namespace-migration §3.4\nrun: migrate --from legacy --to acme\n\
         state: verified\nxfail: needs M4-R1a\n",
        "state verified\n",
        &[
            ("h1.h", "namespace legacy { constexpr int v1() { return 1; } }\n"),
            ("h2.h", "namespace legacy { constexpr int v2() { return 2; } }\n"),
            (
                "a.cpp",
                "#if CONF == 1\n#include \"h1.h\"\nstatic_assert(legacy::v1() == 1);\n\
                 #else\n#include \"h2.h\"\nstatic_assert(legacy::v2() == 2);\n#endif\n",
            ),
        ],
        &[
            ("h1.h", "namespace acme { constexpr int v1() { return 1; } }\n"),
            ("h2.h", "namespace acme { constexpr int v2() { return 2; } }\n"),
            (
                "a.cpp",
                "#if CONF == 1\n#include \"h1.h\"\nstatic_assert(acme::v1() == 1);\n\
                 #else\n#include \"h2.h\"\nstatic_assert(acme::v2() == 2);\n#endif\n",
            ),
        ],
    );
    let multi_obs_work = root.join("target/transform/migrate/orders-observers");
    for cdb in [format!("[{obs1},{obs2}]\n"), format!("[{obs2},{obs1}]\n")] {
        std::fs::write(multi_obs_dir.join("cdb.json"), &cdb).unwrap();
        let ot = parse_test(&multi_obs_dir).unwrap();
        assert_eq!(clang_lint_one(&ot, &multi_obs_work, &clang), Outcome::Pass);
    }
    // Break only `h2.h` in `post/`: must fail in BOTH observer orders.
    std::fs::write(
        multi_obs_dir.join("post/h2.h"),
        "namespace acme { constexpr int v2() { return 99; } }\n",
    )
    .unwrap();
    for cdb in [format!("[{obs1},{obs2}]\n"), format!("[{obs2},{obs1}]\n")] {
        std::fs::write(multi_obs_dir.join("cdb.json"), &cdb).unwrap();
        let ot = parse_test(&multi_obs_dir).unwrap();
        assert!(matches!(
            clang_lint_one(&ot, &multi_obs_work, &clang),
            Outcome::Fail(m) if m.starts_with("post/:")
        ));
    }

    // Pre vs post error reporting: when both `pre/` and `post/` fail, `pre/` wins.
    let both_bad = make_migrate_case(
        &root,
        "orders-both-bad",
        "spec: namespace-migration §5.1\nrun: migrate --from legacy --to acme\n\
         state: verified\nxfail: needs M4-M1a\n",
        "state verified\n",
        &[("a.cpp", "namespace legacy { int f( = 1; }\n")],
        &[("a.cpp", "namespace acme { int f( = 2; }\n")],
    );
    let bb_t = parse_test(&both_bad).unwrap();
    let bb_work = root.join("target/transform/migrate/orders-both-bad");
    assert!(matches!(
        clang_lint_one(&bb_t, &bb_work, &clang),
        Outcome::Fail(m) if m.starts_with("pre/:")
    ));
    assert!(matches!(
        run_test(&bb_t, Path::new(FAKE), &bb_work, Some(&clang), false).outcome,
        Outcome::Error(m) if m.contains("the pre-image is not accepted by clang")
    ));
}

// WP-246 FR1 F0: both `xtask transform` and `xtask transform --clang-lint`
// print a deterministic `clang: <resolved-abs-path> (<--version first line>)`
// oracle line naming the exact compiler they used, and `parse_clang_oracle`
// round-trips valid lines (including nested parens in clang's version string)
// while rejecting malformed lines.
#[test]
fn wp246_transform_prints_resolved_clang_oracle_line() {
    let clang = require_clang("wp246_transform_prints_resolved_clang_oracle_line");
    let path_env = std::env::var_os("PATH");
    let resolved =
        xtask::transform::resolve_clang_path(&clang, Path::new("/"), path_env.as_deref());
    let cwd = std::env::current_dir().unwrap();
    // test-scratch: never written: the version invocation performs no compilation.
    let ver = xtask::transform::probe_clang_version(&resolved, &cwd, &std::env::temp_dir())
        .expect("clang --version");
    let expected = xtask::transform::format_clang_oracle(&resolved, &ver);

    // Round-trip including nested parens in Debian/Ubuntu clang versions.
    assert_eq!(
        xtask::transform::parse_clang_oracle(&expected),
        Some((resolved.to_string_lossy().as_ref(), ver.as_str()))
    );
    for bad in [
        "",
        "clang: /usr/bin/clang++-19",
        "clang: /usr/bin/clang++-19 ()",
        "clang:  (19.1.7)",
        "not-clang: /usr/bin/clang++-19 (19.1.7)",
    ] {
        assert_eq!(xtask::transform::parse_clang_oracle(bad), None, "{bad:?}");
    }

    // `xtask transform` prints the oracle line when clang is enabled.
    let (c, _) = standard("wp246-oracle-line", TEST_TXT, |g| g);
    let (code, out, err) =
        xtask_env(&c.root, &["--slip", FAKE], &[("SLIP_CLANG", clang.to_str().unwrap())]);
    assert_eq!((code, err.as_str()), (Some(0), ""), "out={out}");
    assert_eq!(
        out.lines().next(),
        Some(expected.as_str()),
        "first line of `xtask transform` must be the clang oracle line:\n{out}"
    );

    // Wrapper script with identical `--version` reports its OWN resolved path,
    // never the underlying `clang++-19` path.
    let wrap = c.root.join("wrap/decoy-clang++");
    std::fs::create_dir_all(wrap.parent().unwrap()).unwrap();
    common::write_executable(
        &wrap,
        format!(
            "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\nexec '{}' \"$@\"\n",
            resolved.display()
        ),
    )
    .unwrap();
    let (code_w, out_w, err_w) =
        xtask_env(&c.root, &["--slip", FAKE], &[("SLIP_CLANG", wrap.to_str().unwrap())]);
    assert_eq!((code_w, err_w.as_str()), (Some(0), ""), "out={out_w}");
    let expected_wrap = xtask::transform::format_clang_oracle(&wrap, &ver);
    assert_eq!(
        out_w.lines().next(),
        Some(expected_wrap.as_str()),
        "wrapper must report its own resolved path:\n{out_w}"
    );
    assert_ne!(expected_wrap, expected);

    // A symlink directly to `clang++-19` (or `clang-19`, which shares the same
    // canonical LLVM binary on Debian/Ubuntu) stays distinct from `clang++-19`.
    let link = c.root.join("wrap/link-clang++");
    std::os::unix::fs::symlink(&resolved, &link).unwrap();
    let resolved_link = xtask::transform::resolve_clang_path(&link, &c.root, path_env.as_deref());
    assert_eq!(resolved_link, link);
    assert_ne!(resolved_link, resolved);
}

// WP-246 FR2 G1 (Design 246r §2.5 & §4): the oracle canary catches an oracle
// that accepts everything (whether via `CCC_OVERRIDE_OPTIONS="# +-E"` or an
// accept-all `SLIP_CLANG` wrapper) AND an oracle that rejects everything
// (reject-all wrapper), in BOTH normal `xtask transform` runs AND
// `xtask transform --clang-lint`, failing before any test is judged.
#[test]
#[allow(clippy::too_many_lines, reason = "tests canary across transform and clang-lint modes")]
fn wp246_clang_oracle_canary_fails_an_oracle_that_accepts_everything() {
    let clang = require_clang("wp246_clang_oracle_canary_fails_an_oracle_that_accepts_everything");
    let path_env = std::env::var_os("PATH");
    let resolved =
        xtask::transform::resolve_clang_path(&clang, Path::new("/"), path_env.as_deref());

    // Normal `xtask transform` fixture (standard valid case).
    let (c, _) = standard("wp246-canary-run", TEST_TXT, |g| g);
    // Add a `migrate` fixture under the same root for `--clang-lint`, with a
    // deliberately BROKEN post-image so an unguarded accept-all oracle would
    // falsely pass it.
    let _mig = make_migrate_case(
        &c.root,
        "broken-post",
        "spec: namespace-migration §5.1\nrun: migrate --from legacy --to acme\n\
         state: verified\nxfail: fixture only\n",
        "state verified\n",
        &[("a.cpp", "namespace legacy { int f() { return 1; } }\n")],
        &[("a.cpp", "namespace acme { int f() { int bad = \"not an int\"; return bad; } }\n")],
    );

    let accept_all = c.root.join("wrap/accept-all-clang++");
    let reject_all = c.root.join("wrap/reject-all-clang++");
    std::fs::create_dir_all(accept_all.parent().unwrap()).unwrap();
    common::write_executable(
        &accept_all,
        "#!/bin/sh\n\
         [ \"$1\" = --probe ] && exit 0\n\
         [ \"$2\" = --version ] && { echo 'fake accept-all 19'; exit 0; }\n\
         prev=; mf=; f=\n\
         for a in \"$@\"; do [ \"$prev\" = -c ] && f=$a; [ \"$prev\" = -MF ] && mf=$a; prev=$a; done\n\
         [ -n \"$mf\" ] && printf 'dep: %s\\n' \"$f\" > \"$mf\"\n\
         exit 0\n",
    )
    .unwrap();

    common::write_executable(
        &reject_all,
        "#!/bin/sh\n\
         [ \"$1\" = --probe ] && exit 0\n\
         [ \"$2\" = --version ] && { echo 'fake reject-all 19'; exit 0; }\n\
         exit 1\n",
    )
    .unwrap();

    let ccc_wrap = c.root.join("wrap/ccc-override-clang++");
    common::write_executable(
        &ccc_wrap,
        format!(
            "#!/bin/sh\n\
             [ \"$1\" = --probe ] && exit 0\n\
             [ \"$2\" = --version ] && exec '{}' --version\n\
             CCC_OVERRIDE_OPTIONS='# +-E +-Wno-unused-command-line-argument' exec '{}' \"$@\"\n",
            resolved.display(),
            resolved.display(),
        ),
    )
    .unwrap();

    let modes: &[(&str, &[&str], &str)] = &[
        ("transform", &["--slip", FAKE], "transform: "),
        ("clang-lint", &["--clang-lint"], "clang-lint: "),
    ];

    for &(step, args, summary_prefix) in modes {
        // (a) Wrapper injecting `CCC_OVERRIDE_OPTIONS="# +-E"` internally ->
        //     real clang stops checking and the canary catches it (caller-exported
        //     `CCC_OVERRIDE_OPTIONS` is already blocked by `clang_command`'s
        //     `env_clear()`, Design 257r D1).
        let (code, out, err) =
            xtask_env(&c.root, args, &[("SLIP_CLANG", ccc_wrap.to_str().unwrap())]);
        assert_eq!(code, Some(1), "{step}/ccc: expected failure:\nout={out}\nerr={err}");
        let want_not_checking = format!(
            "{step}: ERROR the clang oracle is not checking: {} accepted an ill-formed program",
            ccc_wrap.display()
        );
        assert!(
            out.contains(&want_not_checking),
            "{step}/ccc: missing `{want_not_checking}` in:\n{out}"
        );
        assert!(
            !out.contains(&format!("{summary_prefix}0 passed"))
                && !out.contains(&format!("{summary_prefix}1 passed")),
            "{step}/ccc: no test may be judged:\n{out}"
        );

        // (b) `SLIP_CLANG` pointing to an accept-all wrapper.
        let (code_a, out_a, err_a) =
            xtask_env(&c.root, args, &[("SLIP_CLANG", accept_all.to_str().unwrap())]);
        assert_eq!(
            code_a,
            Some(1),
            "{step}/accept-all: expected failure:\nout={out_a}\nerr={err_a}"
        );
        let want_accept = format!(
            "{step}: ERROR the clang oracle is not checking: {} accepted an ill-formed program",
            accept_all.display()
        );
        assert!(
            out_a.contains(&want_accept),
            "{step}/accept-all: missing `{want_accept}` in:\n{out_a}"
        );
        assert!(
            !out_a.contains(&format!("{summary_prefix}0 passed"))
                && !out_a.contains(&format!("{summary_prefix}1 passed")),
            "{step}/accept-all: no test may be judged:\n{out_a}"
        );

        // (c) `SLIP_CLANG` pointing to a reject-all wrapper -> "cannot run" line.
        let (code_r, out_r, err_r) =
            xtask_env(&c.root, args, &[("SLIP_CLANG", reject_all.to_str().unwrap())]);
        assert_eq!(
            code_r,
            Some(1),
            "{step}/reject-all: expected failure:\nout={out_r}\nerr={err_r}"
        );
        let want_reject = format!(
            "{step}: ERROR the clang oracle cannot run: {} rejected `int slip_canary = 0;`",
            reject_all.display()
        );
        assert!(
            out_r.contains(&want_reject),
            "{step}/reject-all: missing `{want_reject}` in:\n{out_r}"
        );
        assert!(
            !out_r.contains(&format!("{summary_prefix}0 passed"))
                && !out_r.contains(&format!("{summary_prefix}1 passed")),
            "{step}/reject-all: no test may be judged:\n{out_r}"
        );
    }
}

/// WP-246 FR3 N1 (kills mutant N1-M): a clang wrapper that injects
/// `-fdelayed-template-parsing` passes the well-formed canary AND still
/// rejects the top-level ill-formed canary, but accepts uninstantiated
/// template bodies — caught by the template-body canary in both `transform`
/// and `transform --clang-lint` before any test is judged.
#[test]
fn wp246_fr3_n1_template_body_canary_catches_delayed_template_parsing() {
    let clang = require_clang("wp246_fr3_n1_template_body_canary_catches_delayed_template_parsing");
    let resolved = xtask::transform::resolve_clang_path(
        &clang,
        Path::new("/"),
        std::env::var_os("PATH").as_deref(),
    );

    let (c, _) = standard("wp246-n1-tpl-run", TEST_TXT, |g| g);
    let _mig = make_migrate_case(
        &c.root,
        "one",
        "spec: namespace-migration §5.1\nrun: migrate --from legacy --to acme\n\
         state: verified\nxfail: fixture only\n",
        "state verified\n",
        &[("a.cpp", "namespace legacy { int f() { return 1; } }\n")],
        &[("a.cpp", "namespace acme { int f() { return 1; } }\n")],
    );

    let delayed_wrap = c.root.join("delayed-clang++");
    common::write_executable(
        &delayed_wrap,
        format!(
            "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\nexec '{}' -fdelayed-template-parsing \"$@\"\n",
            resolved.display()
        ),
    )
    .unwrap();

    for (step, args, summary_prefix) in [
        ("transform", &["--slip", FAKE][..], "transform: "),
        ("clang-lint", &["--clang-lint"][..], "clang-lint: "),
    ] {
        let (code, out, err) =
            xtask_env(&c.root, args, &[("SLIP_CLANG", delayed_wrap.to_str().unwrap())]);
        assert_eq!(
            code,
            Some(1),
            "{step}: -fdelayed-template-parsing must fail:\nout={out}\nerr={err}"
        );
        let want = format!(
            "{step}: ERROR the clang oracle is not checking: {} accepted an ill-formed template body",
            delayed_wrap.display()
        );
        assert!(out.contains(&want), "{step}: missing `{want}` in:\n{out}");
        assert!(
            !out.contains(&format!("{summary_prefix}0 passed"))
                && !out.contains(&format!("{summary_prefix}1 passed")),
            "{step}: no test may be judged:\n{out}"
        );
    }
}

/// The host triple, from `rustc -vV` with the test's own environment.
fn host_triple() -> String {
    let env: Vec<(std::ffi::OsString, std::ffi::OsString)> = std::env::vars_os().collect();
    xtask::test_runner::target_triple_with_env(&env).expect("rustc -vV names the host triple")
}

/// WP-256 Scope 1 and 2 (`spec/landed/harness/WP-256.md`; flips WP-246's
/// residue pin `wp246_residue_transform_slip_path_is_derived`): with real
/// cargo and a planted `<root>/target/debug/slip` that exits 99, every cargo
/// configuration that builds `slip_cli` somewhere else makes `xtask
/// transform` run the `slip` cargo reports, never the planted one:
/// `[build] target-dir`, `CARGO_BUILD_TARGET_DIR`, `[build] target` and
/// `CARGO_BUILD_TARGET` (a triple subdirectory of `<root>/target`).
/// `CARGO_TARGET_DIR` is unset in every case, so the old derivation
/// (`$CARGO_TARGET_DIR`, else `<root>/target`, then `debug/slip`) names the
/// planted binary each time. Kills the mutant that derives the path again.
#[test]
fn wp256_transform_runs_the_slip_cargo_reports() {
    // (tag, cargo config text, extra env, where cargo puts `slip`).
    type Variant = (&'static str, String, Vec<(&'static str, String)>, PathBuf);
    let triple = host_triple();
    let f = Fixture::empty("wp256-slip-from-cargo");
    let outer = f.root().canonicalize().unwrap();
    let toml_esc = |p: &Path| p.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
    let mut variants: Vec<Variant> = Vec::new();
    for tag in
        ["config-target-dir", "env-build-target-dir", "config-build-target", "env-build-target"]
    {
        let v = outer.join(tag);
        let other = v.join("other-target");
        let (cfg, env, built) = match tag {
            "config-target-dir" => (
                format!("[build]\ntarget-dir = \"{}\"\n", toml_esc(&other)),
                vec![],
                other.join("debug/slip"),
            ),
            "env-build-target-dir" => (
                String::new(),
                vec![("CARGO_BUILD_TARGET_DIR", other.to_string_lossy().into_owned())],
                other.join("debug/slip"),
            ),
            "config-build-target" => (
                format!("[build]\ntarget = \"{triple}\"\n"),
                vec![],
                v.join("repo/target").join(&triple).join("debug/slip"),
            ),
            _ => (
                String::new(),
                vec![("CARGO_BUILD_TARGET", triple.clone())],
                v.join("repo/target").join(&triple).join("debug/slip"),
            ),
        };
        variants.push((tag, cfg, env, built));
    }

    for (tag, cfg, extra_env, built) in variants {
        let v = outer.join(tag);
        let repo = v.join("repo");
        let cargo_home = v.join("cargo-home");
        std::fs::create_dir_all(repo.join("crates/slip_cli/src")).unwrap();
        std::fs::create_dir_all(repo.join("target/debug")).unwrap();
        std::fs::create_dir_all(&cargo_home).unwrap();
        std::fs::write(cargo_home.join("config.toml"), &cfg).unwrap();
        std::fs::write(
            repo.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/slip_cli\"]\nresolver = \"2\"\n",
        )
        .unwrap();
        std::fs::write(
            repo.join("crates/slip_cli/Cargo.toml"),
            "[package]\nname = \"slip_cli\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             [[bin]]\nname = \"slip\"\npath = \"src/main.rs\"\n",
        )
        .unwrap();
        // The real `slip`: satisfies the `state: usage` test (exit 2, no
        // output) and leaves a marker.
        let real_marker = v.join("real-slip.ran");
        std::fs::write(
            repo.join("crates/slip_cli/src/main.rs"),
            format!(
                "fn main() {{\n\
                     if std::env::args().nth(1).as_deref() == Some(\"--probe\") {{ return; }}\n\
                     let _ = std::fs::write(\"{}\", \"real\");\n\
                     std::process::exit(2);\n\
                 }}\n",
                toml_esc(&real_marker)
            ),
        )
        .unwrap();
        let case_dir = repo.join("tests/transform/rename/one");
        std::fs::create_dir_all(case_dir.join("pre")).unwrap();
        std::fs::write(
            case_dir.join("test.txt"),
            "spec: harness §6.2\nrun: rename --from a::f --to g\nstate: usage\nexit: 2\n",
        )
        .unwrap();
        std::fs::write(case_dir.join("pre/a.cpp"), "namespace a { int f() { return 1; } }\n")
            .unwrap();
        std::fs::write(case_dir.join("expect.txt"), "").unwrap();

        // The planted `slip` at the derived path: logs and exits 99.
        let stale_log = v.join("stale.log");
        let stale_slip = repo.join("target/debug/slip");
        common::write_executable(
            &stale_slip,
            format!(
                "#!/bin/sh\n[ \"$1\" = --probe ] && exit 0\necho \"$*\" >> '{}'\nexit 99\n",
                stale_log.display()
            ),
        )
        .unwrap();

        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
        cmd.args(["transform", "--no-clang"])
            .current_dir(&repo)
            .env("CARGO", xtask::ci::cargo())
            .env("CARGO_MANIFEST_DIR", repo.join("xtask"))
            .env("CARGO_HOME", &cargo_home)
            .env("SLIP_TEST_ROOT", &v)
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("CARGO_BUILD_TARGET_DIR")
            .env_remove("CARGO_BUILD_TARGET")
            .env_remove("MAKEFLAGS");
        for (k, val) in &extra_env {
            cmd.env(k, val);
        }
        let out = cmd.output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(built.is_file(), "{tag}: cargo must have built {}:\n{stderr}", built.display());
        assert_ne!(built, stale_slip, "{tag}: the variant must build away from the derived path");
        assert!(
            !stale_log.exists(),
            "{tag}: the planted <root>/target/debug/slip ran:\n{stdout}\n{stderr}"
        );
        assert!(real_marker.is_file(), "{tag}: the slip cargo built never ran:\n{stdout}");
        assert_eq!(out.status.code(), Some(0), "{tag}:\nstdout:\n{stdout}\nstderr:\n{stderr}");
        assert!(stdout.contains("transform: 1 passed"), "{tag}:\n{stdout}");
    }
}

/// WP-256 Scope 1 (`spec/landed/harness/WP-256.md` item 2 and 3): the `slip`
/// is the `executable` of the one `bin` artifact named `slip` in cargo's
/// messages; no such artifact, two, a failed build or a malformed stream is
/// an error, and a fresh artifact counts like a built one.
#[test]
fn wp256_slip_from_cargo_messages_takes_the_reported_executable() {
    use xtask::transform::slip_from_cargo_messages;
    let art = |name: &str, kind: &str, exe: &str, fresh: bool| {
        format!(
            r#"{{"reason":"compiler-artifact","package_id":"path+file:///w/crates/{name}#0.1.0","manifest_path":"/w/crates/{name}/Cargo.toml","target":{{"kind":["{kind}"],"name":"{name}","src_path":"/w/src/main.rs"}},"profile":{{"test":false}},"executable":{exe},"fresh":{fresh}}}"#
        )
    };
    let lib = art("slip_model", "lib", "null", true);
    let slip = art("slip", "bin", r#""/elsewhere/x86/debug/slip""#, true);
    let other_bin = art("other", "bin", r#""/elsewhere/debug/other""#, false);
    let done = r#"{"reason":"build-finished","success":true}"#;
    let stream = format!("{lib}\n{other_bin}\n{slip}\n{done}\n");
    assert_eq!(slip_from_cargo_messages(&stream), Ok(PathBuf::from("/elsewhere/x86/debug/slip")));

    let none = format!("{lib}\n{other_bin}\n{done}\n");
    let e = slip_from_cargo_messages(&none).unwrap_err();
    assert!(e.contains("reported no `slip` executable"), "{e}");

    let slip2 = art("slip", "bin", r#""/other/debug/slip""#, false)
        .replace("crates/slip\"", "crates/slip2\"")
        .replace("crates/slip#", "crates/slip2#");
    let two = format!("{slip}\n{slip2}\n{done}\n");
    let e = slip_from_cargo_messages(&two).unwrap_err();
    assert!(e.contains("more than one `slip` executable"), "{e}");

    let failed = format!("{slip}\n{{\"reason\":\"build-finished\",\"success\":false}}\n");
    assert!(slip_from_cargo_messages(&failed).is_err());
    assert!(slip_from_cargo_messages("not json\n").is_err());
    // A `slip` library (no executable) is not the executable.
    let slip_lib = art("slip", "lib", "null", false);
    assert!(slip_from_cargo_messages(&format!("{slip_lib}\n{done}\n")).is_err());
    // A `slip` example has an executable but is not the `bin` (review 256
    // N): alone it is "no `slip`", beside the bin the bin is taken.
    let slip_example = art("slip", "example", r#""/elsewhere/debug/examples/slip""#, false);
    let e = slip_from_cargo_messages(&format!("{slip_example}\n{done}\n")).unwrap_err();
    assert!(e.contains("reported no `slip` executable"), "{e}");
    for stream in
        [format!("{slip_example}\n{slip}\n{done}\n"), format!("{slip}\n{slip_example}\n{done}\n")]
    {
        assert_eq!(
            slip_from_cargo_messages(&stream),
            Ok(PathBuf::from("/elsewhere/x86/debug/slip")),
            "{stream}"
        );
    }
}

/// WP-256 fix round 1, review 256 SF (`spec/landed/harness/WP-256.md`, "The
/// build of `slip`" item 3): two `bin` artifacts named `slip` of ONE package
/// (cargo's shape for `build.target = [a, b]`) are "more than one", an
/// error, not collapsed onto the last by the parser's map. Bug class:
/// uniqueness counted over a de-duplicated map.
#[test]
fn wp256_slip_from_cargo_messages_refuses_two_slips_of_one_package() {
    use xtask::transform::slip_from_cargo_messages;
    let art = |exe: &str| {
        format!(
            r#"{{"reason":"compiler-artifact","package_id":"path+file:///w/crates/slip_cli#0.1.0","manifest_path":"/w/crates/slip_cli/Cargo.toml","target":{{"kind":["bin"],"name":"slip","src_path":"/w/src/main.rs"}},"profile":{{"test":false}},"executable":"{exe}","fresh":true}}"#
        )
    };
    let done = r#"{"reason":"build-finished","success":true}"#;
    let a = art("/t/x86_64-unknown-linux-gnu/debug/slip");
    let b = art("/t/aarch64-unknown-linux-gnu/debug/slip");
    // Different executables, either order, and the same one twice: each is
    // two artifacts.
    for stream in [
        format!("{a}\n{b}\n{done}\n"),
        format!("{b}\n{a}\n{done}\n"),
        format!("{a}\n{a}\n{done}\n"),
    ] {
        let e = slip_from_cargo_messages(&stream).unwrap_err();
        assert!(e.contains("a second `bin` artifact `slip` of package"), "{e}");
    }
    assert_eq!(
        slip_from_cargo_messages(&format!("{a}\n{done}\n")),
        Ok(PathBuf::from("/t/x86_64-unknown-linux-gnu/debug/slip"))
    );
}
