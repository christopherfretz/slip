//! WP-390: apply is line-neutral (`spec/landed/edits/WP-390.md`). An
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
        residue: Vec::new(),
        flat: None,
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
        case_scratch::Scratch::from_root(common::work_root, &format!("wp390-{name}")).unwrap();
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

/// A line that ends in a `//` comment: the insertion written at its bound
/// `;` joins the line, before the comment; the one whose offset is after
/// the comment (the comment in its gap) is no plain join, since its text
/// would be commented out there, and takes a line of its own and a `#line`.
/// `__LINE__` below is kept.
#[test]
fn wp390_line_ending_in_a_comment() {
    let pre = "inline int report(int line) { return line; }\n\
               int a = 1; // one\n\
               int main() { return report(__LINE__) == 3 && c == 2 && d == 4 ? 0 : 1; }\n";
    let semi = pre.find("1;").unwrap() + 2;
    let eol = pre.find(" // one").unwrap() + " // one".len();
    let (post, counts) = apply(
        pre,
        vec![
            ins(semi, Side::After, (semi - 1, semi), "static_assert(__LINE__ == 2); int c = 2;"),
            ins(eol, Side::After, (semi - 1, semi), "int d = 4;"),
        ],
    );
    assert_eq!(
        post,
        "inline int report(int line) { return line; }\n\
         int a = 1; static_assert(__LINE__ == 2); int c = 2; // one\n\
         int d = 4;\n\
         #line 3\n\
         int main() { return report(__LINE__) == 3 && c == 2 && d == 4 ? 0 : 1; }\n"
    );
    assert_eq!(counts, LineCounts { directives: 1, shifted_edits: 0 });
    assert_eq!(run("comment", &post), 0, "{post}");
}

/// Next to a directive line: the plain insertion at the first token of the
/// line after `#define G 1` joins that token's line; the one whose offset is
/// the directive line's end would be read as part of the directive, and the
/// directive written as an insertion (`#define K 5`) is no plain text: both
/// take lines of their own, each run followed by its `#line`.
#[test]
fn wp390_adjacent_directive() {
    let pre = "inline int report(int line) { return line; }\n\
               #define G 1\n\
               int b = G;\n\
               int main() { return report(__LINE__) == 4 && b + g + h + K == 11 ? 0 : 1; }\n";
    let b = pre.find("int b").unwrap();
    let dir_end = pre.find("G 1\n").unwrap() + 3;
    let main = pre.find("int main").unwrap();
    let (post, counts) = apply(
        pre,
        vec![
            ins(b, Side::Before, (b, b + 3), "int g = 2;"),
            ins(dir_end, Side::Before, (b, b + 3), "int h = 3;"),
            ins(main, Side::Before, (main, main + 3), "#define K 5"),
        ],
    );
    assert_eq!(
        post,
        "inline int report(int line) { return line; }\n\
         #define G 1\n\
         int h = 3;\n\
         #line 3\n\
         int g = 2; int b = G;\n\
         #define K 5\n\
         #line 4\n\
         int main() { return report(__LINE__) == 4 && b + g + h + K == 11 ? 0 : 1; }\n"
    );
    assert_eq!(counts, LineCounts { directives: 2, shifted_edits: 0 });
    assert_eq!(run("directive", &post), 0, "{post}");
}

/// The fallback: an insertion whose offset is not at its bound token (here
/// the start of the line after it) joins no line. It is written on a line of
/// its own as before WP-390, and a `#line` gives the next line its number
/// back: `__LINE__` after it is unchanged, and the directive is counted.
#[test]
fn wp390_line_directive_fallback() {
    let pre = "inline int report(int line) { return line; }\n\
               int a = 1;\n\
               int b = 2;\n\
               int main() { return report(__LINE__) == 4 && a + b + c == 6 ? 0 : 1; }\n";
    let semi = pre.find("1;").unwrap() + 1;
    let next = pre.find("int b").unwrap();
    let (post, counts) = apply(pre, vec![ins(next, Side::After, (semi, semi + 1), "int c = 3;")]);
    assert_eq!(
        post,
        "inline int report(int line) { return line; }\n\
         int a = 1;\n\
         int c = 3;\n\
         #line 3\n\
         int b = 2;\n\
         int main() { return report(__LINE__) == 4 && a + b + c == 6 ? 0 : 1; }\n"
    );
    assert_eq!(counts, LineCounts { directives: 1, shifted_edits: 0 });
    assert_eq!(run("fallback", &post), 0, "{post}");
}

/// A replace edit whose text holds another number of line breaks than the
/// bytes it replaces shifts every line after it: apply writes it as it is
/// (a migration writes none) and counts it; one that keeps the count is not
/// counted.
#[test]
fn wp390_line_shifting_edit_is_counted() {
    let pre = "int a = 1;\nint b = 2;\nint c = 3;\n";
    let at = |s: &str| pre.find(s).unwrap() as u64;
    let edits = vec![
        common::edit(0, at("1;"), at("1;") + 1, vec![common::lit(b"1 +\n0")]),
        common::edit(0, at("2;"), at("2;") + 1, vec![common::lit(b"4")]),
        common::edit(0, at(";\nint c"), at("int c"), vec![common::lit(b"; ")]),
    ];
    let (post, counts) = apply_edits(pre, edits, vec![]);
    assert_eq!(post, "int a = 1 +\n0;\nint b = 4; int c = 3;\n");
    assert_eq!(counts, LineCounts { directives: 0, shifted_edits: 2 });
}
