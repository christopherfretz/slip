//! Review probe (WP-390): the `#line` fallback against presumed lines the
//! pre-image already sets. Copied helpers of `wp390_lines.rs`.
//!
//! WP-390 (orig. header): apply is line-neutral (`spec/landed/edits/WP-390.md`). An
//! insertion written right at its bound token, with plain text, joins the
//! line it is on; any other run of insertions takes lines of its own and a
//! `#line` after it gives the text that follows its line back. Each fixture
//! is compiled and run with the Clang oracle: the post-image keeps every
//! `__LINE__`.

#![forbid(unsafe_code)]

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::collections::BTreeMap;
use std::io;

use slip_apply::{Files, LineCounts, build_counted};
use slip_model::edits::{Piece, Side, TokenRange, tiers};
use slip_model::editset::{Edit, EditSet, InsertEdit, SCHEME, SetInsertions, SetState};
use slip_model::formats;
use slip_model::hash::content_digest;
use slip_model::{Digest, FileRef};

struct Mem(BTreeMap<Vec<u8>, Vec<u8>>);

impl Files for Mem {
    fn read(&self, path: &[u8]) -> io::Result<Vec<u8>> {
        self.0.get(path).cloned().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
    fn identity(&self, _: &[u8]) -> io::Result<Option<(u64, u64)>> {
        Ok(None)
    }
}

/// An insertion of `text` at `at`, bound to the token `[lo, hi)`.
fn ins(at: usize, side: Side, (lo, hi): (usize, usize), text: &str) -> InsertEdit {
    InsertEdit {
        file: 0,
        at: at as u64,
        side,
        rank: 0,
        token: TokenRange { lo: lo as u64, hi: hi as u64 },
        pieces: vec![Piece::Literal(text.as_bytes().to_vec())],
        subjects: vec![Digest([0x10; 32])],
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        observers: 1,
        votes: 1,
        first: vec![Digest([0xa0; 32])],
    }
}

/// The post-image of `pre` with `inss`, and what apply did to its lines.
fn apply(pre: &str, inss: Vec<InsertEdit>) -> (String, LineCounts) {
    apply_edits(pre, vec![], inss)
}

/// The post-image of `pre` with `edits` and `inss`, and what apply did to
/// its lines.
fn apply_edits(pre: &str, mut edits: Vec<Edit>, mut inss: Vec<InsertEdit>) -> (String, LineCounts) {
    edits.sort_by_key(|e| (e.file, e.lo, e.hi));
    inss.sort_by_key(|e| (e.file, e.at, e.side, e.rank));
    let path = b"/src/a.cc".to_vec();
    let set = EditSet {
        scheme: SCHEME,
        plan: Digest([1; 32]),
        round: 1,
        transform: Digest([2; 32]),
        basis: Digest([3; 32]),
        state: SetState::Accepted,
        files: vec![FileRef {
            path: path.clone(),
            size: pre.len() as u64,
            content: content_digest(pre.as_bytes()),
        }],
        subjects: vec![],
        rules: vec![],
        edits,
        groups: vec![],
        changed: vec![],
        kept: vec![],
        unresolved: vec![],
        refusals: vec![],
        reports: vec![],
        failures: vec![],
        unparsed: vec![],
        counters: vec![],
        instances: vec![],
        unresolved_reasons: vec![],
        insertions: SetInsertions {
            edits: inss,
            groups: vec![],
            kept: vec![],
            unresolved: vec![],
            refusals: vec![],
        },
        pins: Vec::new(),
    };
    set.validate().unwrap_or_else(|e| panic!("invalid set: {e}"));
    let id = formats::content_id(&set.to_bytes()).unwrap();
    let mem = Mem(BTreeMap::from([(path, pre.as_bytes().to_vec())]));
    let mut post = Vec::new();
    let (_, counts) = build_counted(&set, id, &mem, &[], &[], &mut |_, bytes| {
        post = bytes.to_vec();
        Ok(())
    })
    .unwrap_or_else(|e| panic!("apply refused {pre:?}: {e:?}"));
    (String::from_utf8(post).unwrap(), counts)
}

/// The exit code of `src`, compiled and linked with the Clang oracle.
fn run(name: &str, src: &str) -> i32 {
    let scratch =
        case_scratch::Scratch::from_root(common::work_root, &format!("zz-wp390-{name}")).unwrap();
    let main = scratch.join("a.cc");
    let program = scratch.join("a.out");
    std::fs::write(&main, src).unwrap();
    let out = oracle::oracle()
        .link()
        .arg("-std=c++20")
        .arg(&main)
        .arg("-o")
        .arg(&program)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{name}: clang refuses {src:?}:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    proc::program(&program).status().unwrap().code().unwrap()
}


/// The pre-image sets its own presumed line with `#line 100`. A fallback
/// run (a `//` text is not plain) is followed by `#line N`, `N` counted from
/// the physical lines of the text without runs (3), not from the presumed
/// line the pre-image gives the text after the run (101): `__LINE__` below
/// changes from 101 to 3, and the program's exit code changes.
#[test]
fn zz_fallback_after_a_line_directive_keeps_line() {
    let pre = "#line 100\n\
               int a = 1;\n\
               int main() { return __LINE__ == 101 ? 0 : 1; }\n";
    let semi = pre.find("1;").unwrap() + 2;
    let (post, counts) = apply(pre, vec![ins(semi, Side::After, (semi - 1, semi), "// x")]);
    assert_eq!(counts.directives, 1, "{post}");
    assert_eq!(run("line-pre", pre), 0);
    assert_eq!(run("line-post", &post), 0, "the post-image changed __LINE__:\n{post}");
}

/// The same with a GNU line marker (`# 100 "a.cc"`), as a preprocessed or
/// generated source carries.
#[test]
fn zz_fallback_after_a_line_marker_keeps_line() {
    let pre = "# 100 \"a.cc\"\n\
               int a = 1;\n\
               int main() { return __LINE__ == 101 ? 0 : 1; }\n";
    let semi = pre.find("1;").unwrap() + 2;
    let (post, counts) = apply(pre, vec![ins(semi, Side::After, (semi - 1, semi), "// x")]);
    assert_eq!(counts.directives, 1, "{post}");
    assert_eq!(run("marker-pre", pre), 0);
    assert_eq!(run("marker-post", &post), 0, "the post-image changed __LINE__:\n{post}");
}

/// A fallback run in a group the preprocessor skips: its `#line` is skipped
/// with it (spec WP-390 §3 says so), so the run's own line shifts every line
/// after the group.
#[test]
fn zz_fallback_in_a_skipped_group_keeps_line() {
    let pre = "#if 0\n\
               int a = 1;\n\
               #endif\n\
               int main() { return __LINE__ == 4 ? 0 : 1; }\n";
    let semi = pre.find("1;").unwrap() + 2;
    let (post, counts) = apply(pre, vec![ins(semi, Side::After, (semi - 1, semi), "// x")]);
    assert_eq!(counts.directives, 1, "{post}");
    assert_eq!(run("skip-pre", pre), 0);
    assert_eq!(run("skip-post", &post), 0, "the post-image changed __LINE__:\n{post}");
}

/// Mutant MA (the splice walk of `inline_run` removed: the logical line is
/// taken as the physical one) survives the suite. A directive continued by a
/// splice, with a plain insertion written at its end and bound to the whole
/// directive (as `fr10`'s `bom-dir-after` binds one): the run must fall back
/// (inline, `int b = 0;` would be read into `G`'s replacement list).
#[test]
fn zz_inline_run_at_the_end_of_a_spliced_directive_falls_back() {
    let pre = "#define G \\\n 1\nint a = G;\nint main() { return a + b == 1 && __LINE__ == 4 ? 0 : 1; }\n";
    let dh = pre.find("\nint a").unwrap();
    let (post, counts) = apply(pre, vec![ins(dh, Side::After, (0, dh), "int b = 0;")]);
    assert_eq!(
        post,
        "#define G \\\n 1\nint b = 0;\n#line 3\nint a = G;\nint main() { return a + b == 1 && __LINE__ == 4 ? 0 : 1; }\n"
    );
    assert_eq!(counts.directives, 1);
    assert_eq!(run("splice-dir", &post), 0, "{post}");
}

/// Mutant MD (`plain_text` without its `import`/`module`/`export` clause)
/// survives the suite: no test writes such a text. Before a line-start
/// token, a `module` text would begin a module line: it falls back.
#[test]
fn zz_module_word_text_falls_back() {
    let pre = "int a = 1;\nint b = a;\n";
    let b = pre.find("int b").unwrap();
    let (post, counts) = apply(pre, vec![ins(b, Side::Before, (b, b + 3), "module m;")]);
    assert_eq!(post, "int a = 1;\nmodule m;\n#line 2\nint b = a;\n");
    assert_eq!(counts.directives, 1);
}

/// Mutant MH (no `out.bytes != BOM` test: a space written between the BOM
/// and an inline run at the file's first token) survives the suite: `fr10`
/// checks the BOM image compiles but not its bytes.
#[test]
fn zz_inline_run_after_a_bom_has_no_space_before() {
    let pre = "\u{feff}int a = 1;\n";
    let (post, counts) = apply(pre, vec![ins(3, Side::Before, (3, 6), "int b = 2;")]);
    assert_eq!(post, "\u{feff}int b = 2; int a = 1;\n");
    assert_eq!(counts, LineCounts::default());
}
