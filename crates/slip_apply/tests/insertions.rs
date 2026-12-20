//! WP-174: apply, overlay, directive check, indentation, travel with copy,
//! spelled obligations, and patch tests for insertion edits (`spec/edits.md` §7).
//!
//! Named tests from `docs/wp/WP-174.md`:
//! - `insert_before_after_order` (`insert-before-after-order`)
//! - `insert_rank_order` (`insert-rank-order`)
//! - `insert_travels_with_copy` (`insert-travels-with-copy`)
//! - `insert_at_directive_refused` (`insert-at-directive-refused`)
//! - `insert_indent_own_line` (`insert-indent-own-line`)
//! - `insert_patch_form` (`insert-patch-form`)

#![forbid(unsafe_code)]

#[allow(dead_code, reason = "a part of the shared helper")]
#[path = "../../slip_kiln/tests/common/work_root.rs"]
mod work_root;

#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::collections::BTreeMap;
use std::io;

use slip_apply::{ApplyError, Built, Files, build as apply_build, patch, plan};
use slip_model::edits::{Piece, Place, Side, TokenRange, tiers};
use slip_model::editset::{Edit, EditSet, InsertEdit, SCHEME, SetInsertions, SetState};
use slip_model::formats;
use slip_model::hash::content_digest;
use slip_model::landings::{LayoutError, dependent_landings, landings, layout};
use slip_model::overlay::OverlaySpan;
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

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn make_set(
    path: &[u8],
    pre: &[u8],
    edits: Vec<Edit>,
    mut insertions: Vec<InsertEdit>,
) -> (EditSet, Digest, Mem) {
    insertions.sort_by_key(|e| (e.file, e.at, e.side, e.rank));
    let set = EditSet {
        scheme: SCHEME,
        plan: d(1),
        round: 1,
        transform: d(2),
        basis: d(3),
        state: SetState::Accepted,
        files: vec![FileRef {
            path: path.to_vec(),
            size: pre.len() as u64,
            content: content_digest(pre),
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
            edits: insertions,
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
    let mem = Mem(BTreeMap::from([(path.to_vec(), pre.to_vec())]));
    (set, id, mem)
}

fn ins(at: u64, side: Side, rank: u32, tok: (u64, u64), pieces: Vec<Piece>) -> InsertEdit {
    InsertEdit {
        file: 0,
        at,
        side,
        rank,
        token: TokenRange { lo: tok.0, hi: tok.1 },
        pieces,
        subjects: vec![d(0x10)],
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        observers: 1,
        votes: 1,
        first: vec![d(0xa0)],
    }
}

fn rep(lo: u64, hi: u64, pieces: Vec<Piece>) -> Edit {
    Edit {
        file: 0,
        lo,
        hi,
        pieces,
        subjects: vec![],
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        observers: 1,
        votes: 1,
        first: vec![d(0xa0)],
    }
}

fn lit(s: &str) -> Vec<Piece> {
    vec![Piece::Literal(s.as_bytes().to_vec())]
}

/// WP-390: apply's build, and every accepted image checked line-neutral
/// ([`line_neutral`]) for each file whose replacement edits keep their
/// line count ([`edits_keep_lines`]).
fn build(set: &EditSet, id: Digest, files: &dyn Files) -> Result<Built, ApplyError> {
    let built = apply_build(set, id, files)?;
    for f in &built.overlay.files {
        let pre = files.read(&f.path).expect("an overlay file is in the pre-image");
        let post = &built.blobs.iter().find(|(c, _)| *c == f.post.content).unwrap().1;
        let file = set.files.iter().position(|r| r.path == f.path).unwrap() as u64;
        if edits_keep_lines(set, files, file) {
            line_neutral(&String::from_utf8_lossy(&f.path), &pre, post, &f.spans);
        }
    }
    Ok(built)
}

/// The line breaks of `b` as clang counts them: `\n`, and `\r` not followed
/// by `\n`.
fn line_breaks_in(b: &[u8]) -> usize {
    (0..b.len())
        .filter(|&i| b[i] == b'\n' || (b[i] == b'\r' && b.get(i + 1) != Some(&b'\n')))
        .count()
}

/// Whether each replacement edit of `file` writes as many line breaks as
/// the bytes it replaces: then no line moves but by an insertion.
fn edits_keep_lines(set: &EditSet, files: &dyn Files, file: u64) -> bool {
    let read = |f: u64| files.read(&set.files[f as usize].path).unwrap();
    let pre = read(file);
    set.edits.iter().filter(|e| e.file == file).all(|e| {
        let written: usize = e
            .pieces
            .iter()
            .map(|p| match p {
                Piece::Literal(b) | Piece::Spelled { text: b, .. } => line_breaks_in(b),
                Piece::Copy(c) => line_breaks_in(&read(c.file)[c.lo as usize..c.hi as usize]),
                _ => 0,
            })
            .sum();
        written == line_breaks_in(&pre[e.lo as usize..e.hi as usize])
    })
}

/// The line number `N` of a line that is exactly `#line N`, then
/// `[ \t]*` (the white space that ended the line before a run of
/// insertions moves after its `#line`).
fn line_directive(line: &[u8]) -> Option<u64> {
    let n = line.strip_prefix(b"#line ")?;
    let n = &n[..n.iter().rposition(|&b| b != b' ' && b != b'\t').map_or(0, |i| i + 1)];
    if n.is_empty() || !n.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(n).ok()?.parse().ok()
}

/// The presumed line of each byte of `b`: `\n`, and `\r` not followed by
/// `\n`, end a line (a line ending is on the line it ends), and a line that
/// is exactly `#line N` (before its `\r\n`, `\n` or `\r`) makes the next
/// line `N`. Independent of `slip_apply`'s own code.
fn presumed_lines(b: &[u8]) -> Vec<u64> {
    let mut out = Vec::with_capacity(b.len());
    let (mut line, mut start) = (1u64, 0usize);
    for i in 0..b.len() {
        out.push(line);
        if b[i] == b'\n' || (b[i] == b'\r' && b.get(i + 1) != Some(&b'\n')) {
            let mut text = &b[start..i];
            if b[i] == b'\n' {
                text = text.strip_suffix(b"\r").unwrap_or(text);
            }
            line = line_directive(text).unwrap_or(line + 1);
            start = i + 1;
        }
    }
    out
}

/// WP-390: the post-image is line-neutral. Outside the overlay's `spans`
/// (`OVLY` v2) each pre-image byte is in `post`, shifted, and each one that
/// is not white space has the same presumed line ([`presumed_lines`]) there
/// as in `pre` (a line ending, or `[ \t]*` before it, after a run that
/// ends its line, ends the run's `#line` instead).
fn line_neutral(name: &str, pre: &[u8], post: &[u8], spans: &[OverlaySpan]) {
    let (lp, lq) = (presumed_lines(pre), presumed_lines(post));
    let mut gaps = Vec::new();
    let (mut a, mut b) = (0usize, 0usize);
    for s in spans {
        gaps.push((a, s.pre_lo as usize, b, s.post_lo as usize));
        (a, b) = (s.pre_hi as usize, s.post_hi as usize);
    }
    gaps.push((a, pre.len(), b, post.len()));
    for (plo, phi, qlo, qhi) in gaps {
        assert_eq!(phi - plo, qhi - qlo, "{name}: an unchanged gap changed size: {spans:?}");
        for k in 0..phi - plo {
            let (i, j) = (plo + k, qlo + k);
            assert!(
                pre[i] == post[j]
                    && (matches!(pre[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
                        || lp[i] == lq[j]),
                "{name}: pre byte {i} (line {}) is post byte {j} (line {}): not line-neutral\n\
                 pre:  {:?}\npost: {:?}",
                lp[i],
                lq[j],
                String::from_utf8_lossy(pre),
                String::from_utf8_lossy(post)
            );
        }
    }
}

/// WP-390: each text occurs in `post`.
fn texts_in(name: &str, post: &[u8], texts: &[&str]) {
    for t in texts {
        assert!(
            post.windows(t.len().max(1)).any(|w| w == t.as_bytes()),
            "{name}: {t:?} not in {:?}",
            String::from_utf8_lossy(post)
        );
    }
}

/// WP-174 named test: `insert-before-after-order` (also kills mutation 2).
/// WP-390: #line fallback (`//` text is not plain).
#[test]
fn insert_before_after_order() {
    let pre = "int a;\nint b;\n";
    // Offset 7 is right after "int a;\n" and right before "int b;".
    let pos = 7u64;
    let tok_a = (5u64, 6u64); // `;`
    let tok_b = (7u64, 10u64); // `int`
    let (set, id, mem) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![],
        vec![
            ins(pos, Side::Before, 0, tok_b, lit("// BEFORE_B")),
            ins(pos, Side::After, 0, tok_a, lit("// AFTER_A")),
        ],
    );
    let built = build(&set, id, &mem).unwrap();
    let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
    assert_eq!(post, "int a;\n// AFTER_A\n// BEFORE_B\n#line 2\nint b;\n");
}

/// WP-174 named test: `insert-rank-order` (also kills mutation 1).
/// WP-390: #line fallback.
#[test]
fn insert_rank_order() {
    let pre = "int x;\n";
    let (set, id, mem) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![],
        vec![
            ins(0, Side::Before, 20, (0, 3), lit("// THIRD")),
            ins(0, Side::Before, 0, (0, 3), lit("// FIRST")),
            ins(0, Side::Before, 5, (0, 3), lit("// SECOND")),
        ],
    );
    let built = build(&set, id, &mem).unwrap();
    let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
    assert_eq!(post, "// FIRST\n// SECOND\n// THIRD\n#line 1\nint x;\n");

    // Two insertions with different `at` clamped to the same copy boundary `c.lo`
    // where `at_1 < at_2` has `rank_1 > rank_2`: the copy keeps the root's
    // order, by offset first (FR3, SF-D; `rank` orders one offset only).
    let pre2 = "  int x;\nSLOT\n";
    let slot_lo = pre2.find("SLOT").unwrap() as u64;
    let slot_hi = slot_lo + 4;
    let (set2, id2, mem2) = make_set(
        b"/src/b.cc",
        pre2.as_bytes(),
        vec![
            rep(0, 9, vec![]),
            rep(slot_lo, slot_hi, vec![Piece::Copy(Place { file: 0, lo: 2, hi: 9 })]),
        ],
        vec![
            ins(0, Side::Before, 10, (2, 5), lit("// RANK_10")),
            ins(1, Side::Before, 2, (2, 5), lit("// RANK_2")),
        ],
    );
    let built2 = build(&set2, id2, &mem2).unwrap();
    let post2 = String::from_utf8(built2.blobs[0].1.clone()).unwrap();
    let p2 = post2.find("// RANK_2").unwrap();
    let p10 = post2.find("// RANK_10").unwrap();
    assert!(p10 < p2, "offset 0 must precede offset 1 in the copy: {post2:?}");
    let (set3, id3, mem3) = make_set(
        b"/src/b.cc",
        pre2.as_bytes(),
        vec![],
        vec![
            ins(0, Side::Before, 10, (2, 5), lit("// RANK_10")),
            ins(1, Side::Before, 2, (2, 5), lit("// RANK_2")),
        ],
    );
    let root = String::from_utf8(build(&set3, id3, &mem3).unwrap().blobs[0].1.clone()).unwrap();
    assert_eq!(root, "  // RANK_10\n  // RANK_2\n#line 1\n  int x;\nSLOT\n");
    // The copy starts after the indentation, which it does not hold.
    assert_eq!(post2, "  // RANK_10\n  // RANK_2\n#line 1\nint x;\n\n");
}

/// WP-174 named test: `insert-travels-with-copy` (also kills mutation 4).
/// WP-390: #line fallback (the line in the text without runs).
#[test]
fn insert_travels_with_copy() {
    // Move `int target;` from line 1 to line 3 (replacing line 1 with `""`,
    // and replacing `PLACEHOLDER` on line 3 with a Copy of line 1).
    let pre = "int target;\nint mid;\nPLACEHOLDER\n";
    let line1_lo = 0u64;
    let line1_hi = "int target;\n".len() as u64;
    let ph_lo = pre.find("PLACEHOLDER").unwrap() as u64;
    let ph_hi = ph_lo + "PLACEHOLDER".len() as u64;
    let tok_target_lo = pre.find("target").unwrap() as u64;
    let tok_target_hi = tok_target_lo + "target".len() as u64;

    // 1. Insertion strictly inside copied range (`Before` `target`).
    let (set, id, mem) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![
            rep(line1_lo, line1_hi, vec![]),
            rep(ph_lo, ph_hi, vec![Piece::Copy(Place { file: 0, lo: line1_lo, hi: line1_hi })]),
        ],
        vec![ins(
            tok_target_lo,
            Side::Before,
            0,
            (tok_target_lo, tok_target_hi),
            lit("// TRAVELS"),
        )],
    );
    let built = build(&set, id, &mem).unwrap();
    let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
    assert!(!post.starts_with("// TRAVELS"), "insertion must not remain at old offset: {post:?}");
    assert_eq!(post.matches("// TRAVELS").count(), 1, "must appear once in copy: {post:?}");
    let mid_pos = post.find("int mid;").unwrap();
    let trav_pos = post.find("// TRAVELS").unwrap();
    assert!(trav_pos > mid_pos, "must travel after mid to the copy site: {post:?}");

    // 2. Insertion at the start boundary (`at == 0`, `Before` `int`) of the moved range
    //    must ALSO travel with the copy and NOT stay behind at offset 0!
    let (set2, id2, mem2) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![
            rep(line1_lo, line1_hi, vec![]),
            rep(ph_lo, ph_hi, vec![Piece::Copy(Place { file: 0, lo: line1_lo, hi: line1_hi })]),
        ],
        vec![ins(0, Side::Before, 0, (0, 3), lit("// HEAD_TRAVELS"))],
    );
    let built2 = build(&set2, id2, &mem2).unwrap();
    let post2 = String::from_utf8(built2.blobs[0].1.clone()).unwrap();
    assert_eq!(post2, "int mid;\n// HEAD_TRAVELS\n#line 2\nint target;\n\n");
}

/// WP-174 named test: `insert-at-directive-refused` (also kills mutation 7).
/// WP-390: #line fallback in the positive control.
#[test]
fn insert_at_directive_refused() {
    // 1. `#define` between `at` and bound token (`Side::Before`).
    let pre = "#define FOO 1\nint x;\n";
    let tok_x = (pre.find("int").unwrap() as u64, pre.find("int").unwrap() as u64 + 3);
    let (set, id, mem) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![],
        vec![ins(0, Side::Before, 0, tok_x, lit("// bad"))],
    );
    let err = build(&set, id, &mem).unwrap_err();
    match err {
        ApplyError::Invalid(msg) => assert!(msg.contains("directive"), "{msg}"),
        other => panic!("expected Invalid for directive gap, got {other:?}"),
    }

    // 2. `#ifdef` between bound token and `at` (`Side::After`).
    let pre2 = "int x;\n#ifdef BAR\nint y;\n#endif\n";
    let semi = pre2.find(';').unwrap() as u64;
    let after_ifdef = (pre2.find("int y").unwrap()) as u64;
    let (set2, id2, mem2) = make_set(
        b"/src/a.cc",
        pre2.as_bytes(),
        vec![],
        vec![ins(after_ifdef, Side::After, 0, (semi, semi + 1), lit("// bad2"))],
    );
    assert!(matches!(build(&set2, id2, &mem2), Err(ApplyError::Invalid(_))));

    // 3. Offset strictly inside a directive.
    let pre3 = "#define FOO 1\n";
    let foo = pre3.find("FOO").unwrap() as u64;
    let (set3, id3, mem3) = make_set(
        b"/src/a.cc",
        pre3.as_bytes(),
        vec![],
        vec![ins(foo, Side::Before, 0, (foo, foo + 3), lit("// bad3"))],
    );
    assert!(matches!(build(&set3, id3, &mem3), Err(ApplyError::Invalid(_))));

    // 4. Positive control: `#` inside a comment or raw string literal is NOT a directive.
    // (FR4: the offset is before the comment and the bound token is the
    // first one after it: tokens between the two are refused since fix
    // round 4, `spec/edits.md` §4.2, so the gap no longer holds the raw
    // string; the second insertion sits after it.)
    // FR5 (SF-3): the raw-string half again: a third insertion, `after`,
    // bound to the raw string literal itself, its offset past the two
    // spaces that follow it. The `#define` inside the literal is no
    // directive, so the gap is clean and the set builds.
    let pre4 = "int a;\n// #define NOT_A_DIRECTIVE\nconst char* s = R\"(\n#define ALSO_NOT\n)\"  ;\nint b;\n";
    let before_comment = pre4.find("//").unwrap() as u64;
    let konst = pre4.find("const").unwrap() as u64;
    let raw_lo = pre4.find("R\"(").unwrap() as u64;
    let raw_hi = pre4.find(")\"").unwrap() as u64 + 2;
    let raw_end = pre4.find(";\nint b").unwrap() as u64 + 1;
    let int_b = pre4.find("int b").unwrap() as u64;
    assert_eq!(&pre4.as_bytes()[raw_hi as usize..raw_hi as usize + 3], b"  ;");
    let (set4, id4, mem4) = make_set(
        b"/src/a.cc",
        pre4.as_bytes(),
        vec![],
        vec![
            ins(before_comment, Side::Before, 0, (konst, konst + 5), lit("// ok")),
            ins(raw_end, Side::Before, 0, (int_b, int_b + 3), lit("// ok2")),
        ],
    );
    let built4 = build(&set4, id4, &mem4).unwrap();
    let post4 = String::from_utf8(built4.blobs[0].1.clone()).unwrap();
    assert_eq!(
        post4,
        "int a;\n// ok\n#line 2\n// #define NOT_A_DIRECTIVE\nconst char* s = R\"(\n#define ALSO_NOT\n)\"  ;\n// ok2\n#line 6\nint b;\n"
    );
    // Fix round 12 (WA-l2): in ISO C there are no raw strings, so `R"(`
    // is `R` and a string to the line's end, `#define ALSO_NOT` is a
    // directive, and `"  ;` a string: the raw string's end is inside it,
    // and the insertion bound to the raw string is refused. (Apply does not
    // know the file is never read as C.)
    let (set5, id5, mem5) = make_set(
        b"/src/a.cc",
        pre4.as_bytes(),
        vec![],
        vec![ins(raw_hi + 2, Side::After, 0, (raw_lo, raw_hi), lit("/* ok3 */"))],
    );
    assert!(
        matches!(build(&set5, id5, &mem5), Err(ApplyError::Invalid(m)) if m.contains("inside a comment, a literal or a token"))
    );
}

/// WP-174 named test: `insert-indent-own-line`. WP-390: inline (each text
/// is plain and written at its bound token, so on that token's line).
#[test]
fn insert_indent_own_line() {
    let pre = "namespace acme {\n    int stayer;\n\tusing namespace legacy;\n}\n";
    let stayer_lo = pre.find("int stayer").unwrap() as u64;
    let stayer_semi = pre.find("stayer;").unwrap() as u64 + "stayer;".len() as u64;
    let using_semi = pre.find("legacy;").unwrap() as u64 + "legacy;".len() as u64;

    let (set, id, mem) = make_set(
        b"/src/a.h",
        pre.as_bytes(),
        vec![],
        vec![
            ins(
                stayer_lo,
                Side::Before,
                0,
                (stayer_lo, stayer_lo + 3),
                lit("} namespace legacy {"),
            ),
            ins(
                stayer_semi,
                Side::After,
                0,
                (stayer_semi - 1, stayer_semi),
                lit("} namespace acme {"),
            ),
            ins(
                using_semi,
                Side::After,
                0,
                (using_semi - 1, using_semi),
                lit("using namespace acme;"),
            ),
        ],
    );
    let built = build(&set, id, &mem).unwrap();
    let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
    let expected = "\
namespace acme {
    } namespace legacy { int stayer; } namespace acme {
\tusing namespace legacy; using namespace acme;
}
";
    assert_eq!(post, expected);
}

/// WP-174 named test: `insert-patch-form`. WP-390: #line fallback.
#[test]
fn insert_patch_form() {
    let pre = "namespace acme {\n  int a;\n  int b;\n}\n";
    let b_lo = pre.find("int b").unwrap() as u64;
    let (set, id, mem) = make_set(
        b"/repo/a.h",
        pre.as_bytes(),
        vec![],
        vec![ins(
            b_lo,
            Side::Before,
            0,
            (b_lo, b_lo + 3),
            lit("  // inserted")
                .into_iter()
                .map(|p| match p {
                    Piece::Literal(_) => Piece::Literal(b"// inserted".to_vec()),
                    other => other,
                })
                .collect(),
        )],
    );
    let built = build(&set, id, &mem).unwrap();
    let post = built.blobs[0].1.clone();
    assert_eq!(
        String::from_utf8_lossy(&post),
        "namespace acme {\n  int a;\n  // inserted\n#line 3\n  int b;\n}\n"
    );

    let mut diff = Vec::new();
    let blobs: BTreeMap<Digest, Vec<u8>> = built.blobs.iter().cloned().collect();
    patch(
        &built.overlay,
        &mem,
        &|digest| {
            blobs.get(&digest).cloned().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
        },
        Some(b"/repo"),
        &mut diff,
    )
    .unwrap();
    let diff_str = String::from_utf8(diff.clone()).unwrap();
    assert!(diff_str.contains("--- a.h\n+++ a.h\n"), "{diff_str}");
    assert!(diff_str.contains("+  // inserted\n"), "{diff_str}");

    // Apply with `patch -p0` (gate prerequisite, WP-240) and check exact post-image bytes.
    assert!(
        proc::tool("patch").arg("--version").output().is_ok_and(|o| o.status.success()),
        "patch(1) is required (checked by `cargo xtask ci` preflight)"
    );
    let dir =
        case_scratch::Scratch::from_cargo_root(work_root::work_root_or, "wp174-patch").unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.h"), pre.as_bytes()).unwrap();
    std::fs::write(dir.join("ins.patch"), &diff).unwrap();
    let status =
        proc::tool("patch").args(["-p0", "-i", "ins.patch"]).current_dir(&dir).status().unwrap();
    assert!(status.success(), "patch(1) failed on insertion diff:\n{diff_str}");
    let patched = std::fs::read(dir.join("a.h")).unwrap();
    assert_eq!(patched, post);
}

/// Checks that `Piece::Spelled` in an insertion (both at root and carried
/// through a `Copy`) lands at the exact post-image byte range in `Overlay.spellings`.
#[test]
fn insert_spelled_obligation_ranges() {
    let pre = "namespace n {\n  int f();\n  int g() { return 0; }\n}\n";
    let g_lo = pre.find("int g").unwrap() as u64;
    let key = d(0x99);
    // 1. Root insertion.
    let (set, id, mem) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![],
        vec![ins(
            g_lo,
            Side::Before,
            0,
            (g_lo, g_lo + 3),
            vec![
                Piece::Literal(b"int h() { return ".to_vec()),
                Piece::Spelled { key, text: b"n::f".to_vec() },
                Piece::Literal(b"(); }".to_vec()),
            ],
        )],
    );
    let built = build(&set, id, &mem).unwrap();
    let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
    assert_eq!(built.overlay.spellings.len(), 1);
    let ob = built.overlay.spellings[0];
    assert_eq!(ob.file, 0);
    assert_eq!(ob.key, key);
    assert_eq!(&post[ob.lo as usize..ob.hi as usize], "n::f");

    // 2. Carried through a Copy (both moved and duplicated into two slots).
    let pre2 = "int a;\nSLOT1\nSLOT2\n";
    let slot1 = pre2.find("SLOT1").unwrap() as u64;
    let slot2 = pre2.find("SLOT2").unwrap() as u64;
    let (set2, id2, mem2) = make_set(
        b"/src/b.cc",
        pre2.as_bytes(),
        vec![
            rep(0, 7, vec![]),
            rep(slot1, slot1 + 5, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 6 })]),
            rep(slot2, slot2 + 5, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 6 })]),
        ],
        vec![ins(
            0,
            Side::Before,
            0,
            (0, 3),
            vec![
                Piece::Literal(b"// call ".to_vec()),
                Piece::Spelled { key, text: b"n::f".to_vec() },
            ],
        )],
    );
    let built2 = build(&set2, id2, &mem2).unwrap();
    let post2 = String::from_utf8(built2.blobs[0].1.clone()).unwrap();
    assert_eq!(built2.overlay.spellings.len(), 2, "expected 2 carried obligations: {post2:?}");
    let mut found_positions = Vec::new();
    for ob in &built2.overlay.spellings {
        assert_eq!(ob.file, 0);
        assert_eq!(ob.key, key);
        assert_eq!(&post2[ob.lo as usize..ob.hi as usize], "n::f");
        found_positions.push((ob.lo as usize, ob.hi as usize));
    }
    let expected_positions: Vec<(usize, usize)> =
        post2.match_indices("n::f").map(|(i, s)| (i, i + s.len())).collect();
    assert_eq!(found_positions, expected_positions, "post2={post2:?}");
}

/// Independent reference travel interpreter for property tests (`spec/edits.md`
/// §7.1), structurally independent of `slip_model::landings`.
struct TravelOracle<'a> {
    edits: &'a [Edit],
    ins: &'a [InsertEdit],
}

impl TravelOracle<'_> {
    fn within(a: (u64, u64), b: (u64, u64)) -> bool {
        b.0 <= a.0 && a.1 <= b.1
    }

    fn edit_range(&self, e: usize) -> (u64, u64) {
        (self.edits[e].lo, self.edits[e].hi)
    }

    fn copies(&self, node: usize) -> Vec<(u64, u64)> {
        let pieces = if node < self.edits.len() {
            &self.edits[node].pieces
        } else {
            &self.ins[node - self.edits.len()].pieces
        };
        pieces
            .iter()
            .filter_map(|p| if let Piece::Copy(pl) = p { Some((pl.lo, pl.hi)) } else { None })
            .collect()
    }

    fn carried_root(&self) -> Vec<usize> {
        (0..self.edits.len())
            .filter(|&e| {
                !(0..self.edits.len())
                    .any(|f| f != e && Self::within(self.edit_range(e), self.edit_range(f)))
            })
            .collect()
    }

    fn carried_copy(&self, c: (u64, u64)) -> Vec<usize> {
        let inner: Vec<usize> = (0..self.edits.len())
            .filter(|&e| Self::within(self.edit_range(e), c) && self.edit_range(e) != c)
            .collect();
        inner
            .iter()
            .copied()
            .filter(|&e| {
                !inner
                    .iter()
                    .any(|&f| f != e && Self::within(self.edit_range(e), self.edit_range(f)))
            })
            .collect()
    }

    fn copy_carries(&self, c: (u64, u64), i: usize) -> bool {
        let ie = &self.ins[i];
        let tok = (ie.token.lo, ie.token.hi);
        if !Self::within(tok, c) {
            return false;
        }
        let inner = self.carried_copy(c);
        if inner.iter().any(|&m| self.edits[m].lo < ie.at && ie.at < self.edits[m].hi) {
            return false;
        }
        !inner.iter().any(|&m| {
            Self::within(tok, self.edit_range(m))
                && self.copies(m).iter().any(|&c2| Self::within(tok, c2))
        })
    }

    fn carried_anywhere(&self, i: usize) -> bool {
        (0..self.edits.len() + self.ins.len())
            .any(|n| self.copies(n).iter().any(|&c| self.copy_carries(c, i)))
    }

    fn root_emits(&self, i: usize) -> bool {
        let ie = &self.ins[i];
        let tok = (ie.token.lo, ie.token.hi);
        let roots = self.carried_root();
        if roots.iter().any(|&m| self.edits[m].lo < ie.at && ie.at < self.edits[m].hi) {
            return false;
        }
        !(roots.iter().any(|&m| Self::within(tok, self.edit_range(m))) && self.carried_anywhere(i))
    }

    fn add(dst: &mut [u64], src: &[u64]) {
        for (a, b) in dst.iter_mut().zip(src) {
            *a += *b;
        }
    }

    fn eval_node(&self, n: usize, depth: usize) -> Vec<u64> {
        assert!(depth < 64);
        let mut v = vec![0u64; self.ins.len()];
        for c in self.copies(n) {
            let reps = self.carried_copy(c);
            let emitted: Vec<usize> =
                (0..self.ins.len()).filter(|&i| self.copy_carries(c, i)).collect();
            Self::add(&mut v, &self.eval_text(&reps, &emitted, depth + 1));
        }
        v
    }

    fn eval_text(&self, reps: &[usize], emitted: &[usize], depth: usize) -> Vec<u64> {
        let mut v = vec![0u64; self.ins.len()];
        for &i in emitted {
            v[i] += 1;
            Self::add(&mut v, &self.eval_node(self.edits.len() + i, depth));
        }
        for &m in reps {
            Self::add(&mut v, &self.eval_node(m, depth));
        }
        v
    }

    fn total(&self) -> Vec<u64> {
        let emitted: Vec<usize> = (0..self.ins.len()).filter(|&i| self.root_emits(i)).collect();
        self.eval_text(&self.carried_root(), &emitted, 0)
    }
}

/// WP-174 FR1 (W1): `handled_by_inner_copy` must inspect only edit `m`'s own
/// copy indices, never an unrelated edit's copy.
///
/// 1. Exact reproduction probe from PR #26 review.
/// 2. Property check over generated edit sets with insertion copies,
///    token-cutting copies, multi-replace copies, copies of copies, gaps, and
///    keyed identifiers: checked against Decision 7 obligations, the
///    independent `TravelOracle`, and (WP-390, in place of the own-line
///    invariant) line neutrality, checked by [`build`]. WP-390: inline.
#[test]
#[allow(clippy::too_many_lines)]
fn inner_copy_of_unrelated_edit_suppresses_travel() {
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 33
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() as usize) % n
        }
    }

    let pre = "aa bb cc;\nXX;\nYY;\n";
    let key = d(0x77);
    let ins_bb =
        ins(3, Side::Before, 0, (3, 5), vec![Piece::Spelled { key, text: b"INS".to_vec() }]);

    // Baseline without X: Y copies 0..8 which carries rep(3,5,"zz") and INS.
    let (set_base, id_base, mem_base) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![rep(3, 5, lit("zz")), rep(10, 12, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 8 })])],
        vec![ins_bb.clone()],
    );
    let built_base = build(&set_base, id_base, &mem_base).unwrap();
    let post_base = String::from_utf8(built_base.blobs[0].1.clone()).unwrap();
    assert_eq!(post_base, "aa zz cc;\naa INS zz cc;\nYY;\n");
    assert_eq!(built_base.overlay.spellings.len(), 1);
    let ob = built_base.overlay.spellings[0];
    assert_eq!(&post_base[ob.lo as usize..ob.hi as usize], "INS");

    // Adding unrelated X = rep(14, 16, copy 3..5) must NOT suppress INS from Y's copy!
    let (set_x, id_x, mem_x) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![
            rep(3, 5, lit("zz")),
            rep(10, 12, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 8 })]),
            rep(14, 16, vec![Piece::Copy(Place { file: 0, lo: 3, hi: 5 })]),
        ],
        vec![ins_bb],
    );
    let built_x = build(&set_x, id_x, &mem_x).unwrap();
    let post_x = String::from_utf8(built_x.blobs[0].1.clone()).unwrap();
    assert_eq!(post_x, "aa zz cc;\naa INS zz cc;\nINS bb;\n");
    let ob_ranges: Vec<(usize, usize, Digest)> =
        built_x.overlay.spellings.iter().map(|o| (o.lo as usize, o.hi as usize, o.key)).collect();
    let text_ranges: Vec<(usize, usize, Digest)> =
        post_x.match_indices("INS").map(|(i, s)| (i, i + s.len(), key)).collect();
    assert_eq!(ob_ranges.len(), 2, "both Y and X must keep INS and its obligation: {post_x:?}");
    assert_eq!(ob_ranges, text_ranges, "obligations must match INS occurrences 1-to-1");

    // Property check over generated edit sets with insertion copies, token-cutting
    // copy ranges, multiple replaces per copy, copies of copies, gaps between
    // `at` and `token`, `;`-prefixed copy sites, and keyed identifiers.
    // Verified against three independent oracles:
    //   1. Decision 7: obligations match spelled/keyed-identifier text 1-to-1.
    //   2. Reference travel count oracle (independent of `slip_model::landings`).
    //   3. Own-line invariant: every emitted insertion has only `[ \t]*` before
    //      it on its line and is never joined to a preceding `\` line splice.

    // Pre-image with 5 disjoint token slots (including indented and `;`-prefixed
    // lines) and 3 copy target slots (including `;S2` to exercise `append` after `;`).
    // Tokens `aa`, `bb`, `cc`, `dd`, `ee` never collide with generated markers.
    let prop_pre = "aa bb cc;\n  dd ee;\nS0;\nS1;\n;S2;\n";
    let tok_ranges: [(u64, u64); 5] = [
        (prop_pre.find("aa").unwrap() as u64, prop_pre.find("aa").unwrap() as u64 + 2),
        (prop_pre.find("bb").unwrap() as u64, prop_pre.find("bb").unwrap() as u64 + 2),
        (prop_pre.find("cc").unwrap() as u64, prop_pre.find("cc").unwrap() as u64 + 2),
        (prop_pre.find("dd").unwrap() as u64, prop_pre.find("dd").unwrap() as u64 + 2),
        (prop_pre.find("ee").unwrap() as u64, prop_pre.find("ee").unwrap() as u64 + 2),
    ];
    let s0_lo = prop_pre.find("S0").unwrap() as u64;
    let s1_lo = prop_pre.find("S1").unwrap() as u64;
    let s2_lo = prop_pre.find("S2").unwrap() as u64;
    // Includes full-token, multi-token, token-cutting (B3!), and slot-copying ranges.
    let copy_ranges: [(u64, u64); 11] = [
        (tok_ranges[0].0, tok_ranges[2].1), // aa bb cc (carries up to 3 replaces -> B7!)
        (tok_ranges[1].0, tok_ranges[1].1), // bb
        (tok_ranges[1].0, tok_ranges[1].0 + 1), // first byte of bb (cuts token -> B3!)
        (tok_ranges[1].0 + 1, tok_ranges[1].1), // second byte of bb (cuts token -> B3!)
        (tok_ranges[0].0, tok_ranges[1].0 + 1), // aa + half of bb (cuts token -> B3!)
        (tok_ranges[0].0, tok_ranges[1].1), // aa bb
        (tok_ranges[3].0, tok_ranges[4].1), // dd ee
        (tok_ranges[4].0, tok_ranges[4].0 + 1), // first byte of ee (cuts token)
        (tok_ranges[0].0, tok_ranges[4].1), // aa bb cc;\n  dd ee (carries up to 5 replaces!)
        (s0_lo, s0_lo + 3),                 // S0; (copy of a copy!)
        (tok_ranges[3].0 - 2, tok_ranges[3].1), // "  dd"
    ];
    let slots: [(u64, u64); 3] = [(s0_lo, s0_lo + 2), (s1_lo, s1_lo + 2), (s2_lo, s2_lo + 2)];

    let mut rng = Lcg(0x05ee_d174);
    let mut tested = 0usize;
    for case in 0..800usize {
        let mut edits = Vec::new();
        let mut insertions = Vec::new();
        let mut markers: Vec<(String, Digest)> = Vec::new();
        let mut ins_markers: Vec<(u64, Side, u32, String)> = Vec::new();

        // Optional replace on base tokens (literal, spelled, full self-copy, or
        // token-cutting inner copy so B3 and B7 are exercised inside multi-replace copies).
        for (ti, &(lo, hi)) in tok_ranges.iter().enumerate() {
            match rng.below(6) {
                0 => {
                    edits.push(rep(lo, hi, lit(&format!("r{ti}"))));
                }
                1 => {
                    let marker = format!("SP_R{ti}");
                    let k = d(0x20 + ti as u8);
                    markers.push((marker.clone(), k));
                    edits.push(rep(
                        lo,
                        hi,
                        vec![Piece::Spelled { key: k, text: marker.into_bytes() }],
                    ));
                }
                2 => {
                    edits.push(rep(
                        lo,
                        hi,
                        vec![Piece::Literal(b"<".to_vec()), Piece::Copy(Place { file: 0, lo, hi })],
                    ));
                }
                3 => {
                    // Partial/token-cutting self-copy (covers only first byte of token).
                    edits.push(rep(lo, hi, vec![Piece::Copy(Place { file: 0, lo, hi: lo + 1 })]));
                }
                _ => {}
            }
        }
        // Populate 1..3 slots with copies of `copy_ranges` (some with keyed identifiers).
        for (si, &(slo, shi)) in slots.iter().enumerate() {
            if rng.below(5) == 0 {
                continue;
            }
            let (clo, chi) = copy_ranges[rng.below(copy_ranges.len())];
            let mut pieces = vec![Piece::Copy(Place { file: 0, lo: clo, hi: chi })];
            if rng.below(3) == 0 {
                let marker = format!("ID_S{si}");
                let k = d(0x40 + si as u8);
                markers.push((marker.clone(), k));
                pieces.push(Piece::Literal(b" ".to_vec()));
                pieces.push(Piece::Identifier { text: marker.into_bytes(), key: Some(k) });
            }
            edits.push(rep(slo, shi, pieces));
        }
        edits.sort_by_key(|e| (e.file, e.lo, e.hi));

        // Add 1..4 insertions on base tokens (with optional gaps between `at` and `token`).
        let n_ins = 1 + rng.below(4);
        for ii in 0..n_ins {
            let ti = rng.below(tok_ranges.len());
            let (tlo, thi) = tok_ranges[ti];
            let side = if rng.below(2) == 0 { Side::Before } else { Side::After };
            let at = match side {
                Side::Before => {
                    if rng.below(3) == 0 && tlo > 0 {
                        tlo - 1
                    } else {
                        tlo
                    }
                }
                Side::After => {
                    // FR4: only over white space (a token between the offset
                    // and the bound token is refused, `spec/edits.md` §4.2).
                    if rng.below(3) == 0 && prop_pre.as_bytes().get(thi as usize) == Some(&b' ') {
                        thi + 1
                    } else {
                        thi
                    }
                }
            };
            let rank = ii as u32;
            let mut pieces = Vec::new();
            let marker: String;
            match rng.below(4) {
                0 => {
                    marker = format!("SP_I{ii}");
                    let k = d(0x60 + ii as u8);
                    markers.push((marker.clone(), k));
                    pieces.push(Piece::Spelled { key: k, text: marker.clone().into_bytes() });
                }
                1 => {
                    marker = format!("ID_I{ii}");
                    let k = d(0x80 + ii as u8);
                    markers.push((marker.clone(), k));
                    pieces.push(Piece::Identifier {
                        text: marker.clone().into_bytes(),
                        key: Some(k),
                    });
                }
                2 => {
                    marker = format!("ID_C{ii}");
                    let k = d(0xa0 + ii as u8);
                    markers.push((marker.clone(), k));
                    let (clo, chi) = copy_ranges[rng.below(copy_ranges.len())];
                    pieces.push(Piece::Identifier {
                        text: marker.clone().into_bytes(),
                        key: Some(k),
                    });
                    pieces.push(Piece::Literal(b" ".to_vec()));
                    pieces.push(Piece::Copy(Place { file: 0, lo: clo, hi: chi }));
                }
                _ => {
                    // Unkeyed identifier + spelled piece.
                    marker = format!("SP_M{ii}");
                    let k = d(0xc0 + ii as u8);
                    markers.push((marker.clone(), k));
                    pieces.push(Piece::Identifier {
                        text: format!("uk{ii}").into_bytes(),
                        key: None,
                    });
                    pieces.push(Piece::Literal(b" ".to_vec()));
                    pieces.push(Piece::Spelled { key: k, text: marker.clone().into_bytes() });
                }
            }
            ins_markers.push((at, side, rank, marker));
            insertions.push(ins(at, side, rank, (tlo, thi), pieces));
        }
        insertions.sort_by_key(|e| (e.file, e.at, e.side, e.rank));
        ins_markers.sort_by_key(|(at, side, rank, _)| (*at, *side, *rank));

        let set = EditSet {
            scheme: SCHEME,
            plan: d(1),
            round: 1,
            transform: d(2),
            basis: d(3),
            state: SetState::Accepted,
            files: vec![FileRef {
                path: b"/src/p.cc".to_vec(),
                size: prop_pre.len() as u64,
                content: content_digest(prop_pre.as_bytes()),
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
                edits: insertions,
                groups: vec![],
                kept: vec![],
                unresolved: vec![],
                refusals: vec![],
            },
            pins: Vec::new(),
            residue: Vec::new(),
            flat: None,
        };
        if set.validate().is_err() || plan(&set).is_err() {
            continue;
        }
        let id = formats::content_id(&set.to_bytes()).unwrap();
        let mem = Mem(BTreeMap::from([(b"/src/p.cc".to_vec(), prop_pre.as_bytes().to_vec())]));
        let built = build(&set, id, &mem).unwrap();
        let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();

        // Oracle 1 (Decision 7): exact 1-to-1 spelling obligations.
        let mut want: Vec<(u64, u64, Digest)> = Vec::new();
        for (marker, k) in &markers {
            for (pos, m) in post.match_indices(marker.as_str()) {
                want.push((pos as u64, (pos + m.len()) as u64, *k));
            }
        }
        want.sort_unstable();
        let got: Vec<(u64, u64, Digest)> =
            built.overlay.spellings.iter().map(|o| (o.lo, o.hi, o.key)).collect();
        assert_eq!(got, want, "case {case}: obligations mismatch\npost={post:?}");

        // Oracle 2: independent travel count oracle (catches lost/duplicated insertions).
        let expected_counts =
            TravelOracle { edits: &set.edits, ins: &set.insertions.edits }.total();
        for (idx, (_, _, _, marker)) in ins_markers.iter().enumerate() {
            let count = post.matches(marker.as_str()).count() as u64;
            assert_eq!(
                count, expected_counts[idx],
                "case {case}: insertion {marker} count {count} != oracle {}\npost={post:?}\nedits={:?}\nins={:?}",
                expected_counts[idx], set.edits, set.insertions.edits
            );
            // Oracle 3 (WP-390): the image is line-neutral, checked by
            // `build` when the edits keep their line count; no insertion
            // need begin its line.
        }
        tested += 1;
    }
    assert!(tested >= 250, "expected >= 250 valid generated cases, ran {tested}");
}

/// WP-174 FR1 (S1): an expansion starting with an insertion must judge BOL
/// from the post-image, never the empty expansion scratch buffer.
/// WP-390: inline (the run no longer breaks the line; it must still not
/// merge with the code before it).
#[test]
fn insert_expansion_after_code_breaks_line() {
    // 1. `return foo;` with `rep[6,10)=copy(6,10)` and a spelled `g` before `foo`.
    let pre1 = "return foo;\n";
    let key = d(0x88);
    let foo_lo = pre1.find("foo").unwrap() as u64;
    let (set1, id1, mem1) = make_set(
        b"/src/a.cc",
        pre1.as_bytes(),
        vec![rep(6, 10, vec![Piece::Copy(Place { file: 0, lo: 6, hi: 10 })])],
        vec![ins(
            foo_lo,
            Side::Before,
            0,
            (foo_lo, foo_lo + 3),
            vec![Piece::Spelled { key, text: b"g".to_vec() }],
        )],
    );
    let built1 = build(&set1, id1, &mem1).unwrap();
    let post1 = String::from_utf8(built1.blobs[0].1.clone()).unwrap();
    assert!(!post1.contains("returng"), "must not merge `return` and `g`: {post1:?}");
    assert_eq!(post1, "return g foo;\n");
    assert_eq!(built1.overlay.spellings.len(), 1);
    let ob = built1.overlay.spellings[0];
    assert_eq!(&post1[ob.lo as usize..ob.hi as usize], "g");

    // 2. `x = foo;` with `rep[4,7)=copy(4,7)` and a literal `g;` before `foo`.
    let pre2 = "x = foo;\n";
    let (set2, id2, mem2) = make_set(
        b"/src/b.cc",
        pre2.as_bytes(),
        vec![rep(4, 7, vec![Piece::Copy(Place { file: 0, lo: 4, hi: 7 })])],
        vec![ins(4, Side::Before, 0, (4, 7), lit("g;"))],
    );
    let built2 = build(&set2, id2, &mem2).unwrap();
    let post2 = String::from_utf8(built2.blobs[0].1.clone()).unwrap();
    // WP-390: written inline, the space before `foo` stays where it is.
    assert_eq!(post2, "x = g; foo;\n");

    // 3. Nested copy chain spliced after code propagates leading_insert_eol.
    let pre3 = "foo;\nx = BAR;\n";
    let bar_lo = pre3.find("BAR").unwrap() as u64;
    let (set3, id3, mem3) = make_set(
        b"/src/c.cc",
        pre3.as_bytes(),
        vec![
            rep(0, 3, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 3 })]),
            rep(bar_lo, bar_lo + 3, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 4 })]),
        ],
        vec![ins(0, Side::Before, 0, (0, 3), vec![Piece::Spelled { key, text: b"h".to_vec() }])],
    );
    let built3 = build(&set3, id3, &mem3).unwrap();
    let post3 = String::from_utf8(built3.blobs[0].1.clone()).unwrap();
    assert_eq!(post3, "h foo;\nx = h foo;;\n");
    let ob_ranges: Vec<(usize, usize)> =
        built3.overlay.spellings.iter().map(|o| (o.lo as usize, o.hi as usize)).collect();
    let h_ranges: Vec<(usize, usize)> =
        post3.match_indices('h').map(|(i, s)| (i, i + s.len())).collect();
    assert_eq!(ob_ranges, h_ranges);
}

/// WP-174 FR7 merge with WP-188: with insertions, each top-level edit and
/// batch of insertions keeps a span of its own, as the post-image is
/// written once the line structure is settled. A run's span starts at the
/// white space it moves after it; runs that meet are one span. WP-390:
/// inline (an inline run's span is its own text), then #line fallback.
#[test]
fn fr7_ovly2_spans_with_insertions() {
    use slip_model::overlay::OverlaySpan;
    let span = |pre_lo, pre_hi, post_lo, post_hi| OverlaySpan { pre_lo, pre_hi, post_lo, post_hi };
    let pre = "x = foo; y = bar;\n";
    let (set, id, mem) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![rep(13, 16, lit("baz"))],
        vec![ins(4, Side::Before, 0, (4, 7), lit("g;"))],
    );
    let built = build(&set, id, &mem).unwrap();
    assert_eq!(built.blobs[0].1, b"x = g; foo; y = baz;\n");
    assert_eq!(built.overlay.files[0].spans, vec![span(4, 4, 4, 7), span(13, 16, 16, 19)]);

    // Two batches with only a space between them meet: one run, one span.
    let pre = "f(a, b);\n";
    let (set, id, mem) = make_set(
        b"/src/b.cc",
        pre.as_bytes(),
        vec![rep(0, 1, lit("h"))],
        vec![
            ins(4, Side::After, 0, (3, 4), lit("// A")),
            ins(5, Side::Before, 0, (5, 6), lit("// B")),
        ],
    );
    let built = build(&set, id, &mem).unwrap();
    assert_eq!(built.blobs[0].1, b"h(a,\n// A\n// B\n#line 1\n b);\n");
    assert_eq!(built.overlay.files[0].spans, vec![span(0, 1, 0, 1), span(4, 5, 4, 24)]);
}

/// WP-174 FR1 (S2 D4): a keyed `Piece::Identifier` in an insertion records an
/// exact spelling obligation (both at root and carried by a copy); an unkeyed
/// `Piece::Identifier` records none.
#[test]
fn insert_keyed_identifier_obligation() {
    let pre = "int target;\nSLOT\n";
    let slot_lo = pre.find("SLOT").unwrap() as u64;
    let key = d(0x42);
    // 1. Root insertion with keyed and unkeyed identifier pieces.
    let (set1, id1, mem1) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![],
        vec![ins(
            0,
            Side::Before,
            0,
            (0, 3),
            vec![
                Piece::Identifier { text: b"unkeyed_fn".to_vec(), key: None },
                Piece::Literal(b"(".to_vec()),
                Piece::Identifier { text: b"keyed_sym".to_vec(), key: Some(key) },
                Piece::Literal(b");".to_vec()),
            ],
        )],
    );
    let built1 = build(&set1, id1, &mem1).unwrap();
    let post1 = String::from_utf8(built1.blobs[0].1.clone()).unwrap();
    assert_eq!(built1.overlay.spellings.len(), 1);
    let ob = built1.overlay.spellings[0];
    assert_eq!(ob.key, key);
    assert_eq!(&post1[ob.lo as usize..ob.hi as usize], "keyed_sym");

    // 2. Carried through a Copy.
    let (set2, id2, mem2) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![
            rep(0, 12, vec![]),
            rep(slot_lo, slot_lo + 4, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 11 })]),
        ],
        vec![ins(
            0,
            Side::Before,
            0,
            (0, 3),
            vec![
                Piece::Literal(b"int r = ".to_vec()),
                Piece::Identifier { text: b"keyed_sym".to_vec(), key: Some(key) },
                Piece::Literal(b";".to_vec()),
            ],
        )],
    );
    let built2 = build(&set2, id2, &mem2).unwrap();
    let post2 = String::from_utf8(built2.blobs[0].1.clone()).unwrap();
    assert_eq!(built2.overlay.spellings.len(), 1);
    let ob2 = built2.overlay.spellings[0];
    assert_eq!(ob2.key, key);
    assert_eq!(&post2[ob2.lo as usize..ob2.hi as usize], "keyed_sym");
}

/// WP-174 FR1 (S2 X5): an `after` insertion at `m.hi` (exact upper boundary of
/// a replace edit `m`) lands right after `m`'s expansion at root and travels
/// with a copy containing `m`. WP-390: #line fallback.
#[test]
fn insert_after_at_edit_hi() {
    let pre = "int old;\nint next;\nSLOT\n";
    let old_hi = pre.find("old;").unwrap() as u64 + 4; // 8, right after `;`
    let slot_lo = pre.find("SLOT").unwrap() as u64;

    // 1. At root: `m = rep(0, 8, "int renamed;")` with `After` at `m.hi = 8`.
    let (set1, id1, mem1) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![rep(0, old_hi, lit("int renamed;"))],
        vec![ins(old_hi, Side::After, 0, (old_hi - 1, old_hi), lit("// AFTER_M_HI"))],
    );
    let built1 = build(&set1, id1, &mem1).unwrap();
    let post1 = String::from_utf8(built1.blobs[0].1.clone()).unwrap();
    assert_eq!(post1, "int renamed;\n// AFTER_M_HI\n#line 2\nint next;\nSLOT\n");

    // 2. Carried by copy of `0..9` (`int old;\n`).
    let (set2, id2, mem2) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![
            rep(0, old_hi, lit("int renamed;")),
            rep(slot_lo, slot_lo + 4, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 9 })]),
        ],
        vec![ins(old_hi, Side::After, 0, (old_hi - 1, old_hi), lit("// AFTER_M_HI"))],
    );
    let built2 = build(&set2, id2, &mem2).unwrap();
    let post2 = String::from_utf8(built2.blobs[0].1.clone()).unwrap();
    assert_eq!(post2, "int renamed;\nint next;\nint renamed;\n// AFTER_M_HI\n#line 4\n\n");
}

/// WP-174 FR1: `POST_MAX` is checked before building the post-image (an
/// exponential doubling chain of insertion copies fails in `plan`/`build` with
/// `ApplyError::TooLarge` without reading any file bytes).
#[test]
fn insert_copy_chain_exceeding_post_max_rejected_before_build() {
    struct PanicFiles;
    impl Files for PanicFiles {
        fn read(&self, _: &[u8]) -> io::Result<Vec<u8>> {
            panic!("build must reject POST_MAX overflow before reading file bytes");
        }
        fn identity(&self, _: &[u8]) -> io::Result<Option<(u64, u64)>> {
            Ok(None)
        }
    }

    // 32 non-overlapping 6-byte slots `" abcd "`; edit i replaces `[i*6+1, i*6+5)`
    // with two copies of slot `i+1` (`[(i+1)*6, (i+1)*6+6)`), so edit `i+1` is
    // properly inside edit `i`'s copies; insertion at slot 31 adds `"XX"` ->
    // 2^31 * (6 + 3) > POST_MAX.
    let pre = " abcd ".repeat(32);
    let mut edits = Vec::new();
    for i in 0..31u64 {
        let lo = i * 6 + 1;
        let next_slot = (i + 1) * 6;
        edits.push(rep(
            lo,
            lo + 4,
            vec![
                Piece::Copy(Place { file: 0, lo: next_slot, hi: next_slot + 6 }),
                Piece::Copy(Place { file: 0, lo: next_slot, hi: next_slot + 6 }),
            ],
        ));
    }
    let last_tok = 31 * 6 + 1;
    let insertions = vec![ins(last_tok, Side::Before, 0, (last_tok, last_tok + 4), lit("XX"))];
    let (set, id, _) = make_set(b"/src/big.cc", pre.as_bytes(), edits, insertions);
    assert!(matches!(plan(&set), Err(ApplyError::TooLarge(_))));
    assert!(matches!(build(&set, id, &PanicFiles), Err(ApplyError::TooLarge(_))));
}

/// WP-174 FR2 (MF1): dependent landings with insertions fail closed with
/// `LayoutError::DependentWithInsertions` (never panic, never return shifted
/// or missing tokens), whether the `Dependent` piece is in a replace edit or
/// inside an insertion.
#[test]
fn zzb_dependent_landings_with_insertions() {
    let pre = "int a;\nint b = foo(x);\n";
    let foo = pre.find("foo").unwrap() as u64;
    let (set, id, mem) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![rep(
            foo,
            foo + 3,
            vec![Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() }],
        )],
        vec![ins(0, Side::Before, 0, (0, 3), lit("using n::y;"))],
    );
    assert_eq!(layout(&set).unwrap_err(), LayoutError::DependentWithInsertions);
    assert_eq!(dependent_landings(&set).unwrap_err(), LayoutError::DependentWithInsertions);
    assert_eq!(landings(&set).unwrap_err(), LayoutError::DependentWithInsertions);
    assert!(matches!(plan(&set), Err(ApplyError::Invalid(_))));
    assert!(matches!(build(&set, id, &mem), Err(ApplyError::Invalid(_))));

    // Dependent piece inside an insertion.
    let (set2, id2, mem2) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![],
        vec![ins(
            7,
            Side::Before,
            0,
            (7, 10),
            vec![
                Piece::Literal(b"auto c = ".to_vec()),
                Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() },
                Piece::Literal(b"(x);".to_vec()),
            ],
        )],
    );
    assert_eq!(layout(&set2).unwrap_err(), LayoutError::DependentWithInsertions);
    assert_eq!(dependent_landings(&set2).unwrap_err(), LayoutError::DependentWithInsertions);
    assert_eq!(landings(&set2).unwrap_err(), LayoutError::DependentWithInsertions);
    assert!(matches!(plan(&set2), Err(ApplyError::Invalid(_))));
    assert!(matches!(build(&set2, id2, &mem2), Err(ApplyError::Invalid(_))));
}

/// WP-174 FR2 (MF1): dependent landings with insertions fail closed on the
/// non-fast (copy) path too — never panic in debug or return shifted offsets.
#[test]
fn zzb_dependent_landings_copy_path() {
    let pre = "int a;\nint b = foo(x);\nSLOT;\n";
    let foo = pre.find("foo").unwrap() as u64;
    let slot = pre.find("SLOT").unwrap() as u64;
    let (set, id, mem) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![
            rep(
                foo,
                foo + 3,
                vec![Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() }],
            ),
            rep(slot, slot + 4, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 5 })]),
        ],
        vec![ins(0, Side::Before, 0, (0, 3), lit("using n::y;"))],
    );
    assert_eq!(layout(&set).unwrap_err(), LayoutError::DependentWithInsertions);
    assert_eq!(dependent_landings(&set).unwrap_err(), LayoutError::DependentWithInsertions);
    assert_eq!(landings(&set).unwrap_err(), LayoutError::DependentWithInsertions);
    assert!(matches!(build(&set, id, &mem), Err(ApplyError::Invalid(_))));
}

/// WP-174 FR2 (MF1): a dependent piece inside an insertion fails closed with
/// `LayoutError::DependentWithInsertions` (never silently dropped).
#[test]
fn zzb_dependent_piece_in_insertion_has_no_landing() {
    let pre = "int a;\nint b = foo(x);\n";
    let (set, id, mem) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![],
        vec![ins(
            7,
            Side::Before,
            0,
            (7, 10),
            vec![
                Piece::Literal(b"auto c = ".to_vec()),
                Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() },
                Piece::Literal(b"(x);".to_vec()),
            ],
        )],
    );
    assert_eq!(layout(&set).unwrap_err(), LayoutError::DependentWithInsertions);
    assert_eq!(dependent_landings(&set).unwrap_err(), LayoutError::DependentWithInsertions);
    assert_eq!(landings(&set).unwrap_err(), LayoutError::DependentWithInsertions);
    assert!(matches!(build(&set, id, &mem), Err(ApplyError::Invalid(_))));
}

/// WP-174 FR2 (SF1): an own-line insertion immediately after a C/C++
/// backslash-newline line splice (`\\\n` or `\\\r\n`) breaks the spliced line
/// so the insertion does not join the preceding logical line (both root and
/// copy paths, LF and CRLF, with and without indentation). WP-390: inline
/// (plain text at its bound token joins the spliced line, as the token
/// does; nothing breaks it).
#[test]
fn insert_after_backslash_newline_splice_stays_on_own_line() {
    let key = d(0x91);
    let sp = |s: &str| vec![Piece::Spelled { key, text: s.as_bytes().to_vec() }];

    // 1. LF root and copy path.
    let pre_lf = "x = \\\nfoo;\n";
    let (s_root, id_root, m_root) = make_set(
        b"/src/a.cc",
        pre_lf.as_bytes(),
        vec![],
        vec![ins(6, Side::Before, 0, (6, 9), sp("g;"))],
    );
    let b_root = build(&s_root, id_root, &m_root).unwrap();
    let post_root = String::from_utf8(b_root.blobs[0].1.clone()).unwrap();
    assert_eq!(post_root, "x = \\\ng; foo;\n");
    assert_eq!(b_root.overlay.spellings.len(), 1);
    let ob = b_root.overlay.spellings[0];
    assert_eq!(&post_root[ob.lo as usize..ob.hi as usize], "g;");

    let (s_copy, id_copy, m_copy) = make_set(
        b"/src/a.cc",
        pre_lf.as_bytes(),
        vec![rep(6, 9, vec![Piece::Copy(Place { file: 0, lo: 6, hi: 9 })])],
        vec![ins(6, Side::Before, 0, (6, 9), sp("g;"))],
    );
    let b_copy = build(&s_copy, id_copy, &m_copy).unwrap();
    let post_copy = String::from_utf8(b_copy.blobs[0].1.clone()).unwrap();
    assert_eq!(post_copy, post_root, "copy path after LF splice must match root");
    assert_eq!(b_copy.overlay.spellings, b_root.overlay.spellings);

    // 2. CRLF root and copy path.
    let pre_crlf = "x = \\\r\nfoo;\r\n";
    let (crlf_root_set, crlf_root_id, crlf_root_mem) = make_set(
        b"/src/a.cc",
        pre_crlf.as_bytes(),
        vec![],
        vec![ins(7, Side::Before, 0, (7, 10), lit("g;"))],
    );
    let post_crlf_root = String::from_utf8(
        build(&crlf_root_set, crlf_root_id, &crlf_root_mem).unwrap().blobs[0].1.clone(),
    )
    .unwrap();
    assert_eq!(post_crlf_root, "x = \\\r\ng; foo;\r\n");

    let (crlf_copy_set, crlf_copy_id, crlf_copy_mem) = make_set(
        b"/src/a.cc",
        pre_crlf.as_bytes(),
        vec![rep(7, 10, vec![Piece::Copy(Place { file: 0, lo: 7, hi: 10 })])],
        vec![ins(7, Side::Before, 0, (7, 10), lit("g;"))],
    );
    let post_crlf_copy = String::from_utf8(
        build(&crlf_copy_set, crlf_copy_id, &crlf_copy_mem).unwrap().blobs[0].1.clone(),
    )
    .unwrap();
    assert_eq!(post_crlf_copy, post_crlf_root, "copy path after CRLF splice must match root");

    // 3. Indented continuation line after splice: root and copy paths match.
    let pre_ind = "x = \\\n  foo;\n";
    let (ind_root_set, ind_root_id, ind_root_mem) = make_set(
        b"/src/a.cc",
        pre_ind.as_bytes(),
        vec![],
        vec![ins(8, Side::Before, 0, (8, 11), lit("g;"))],
    );
    let post_ind_root = String::from_utf8(
        build(&ind_root_set, ind_root_id, &ind_root_mem).unwrap().blobs[0].1.clone(),
    )
    .unwrap();
    assert_eq!(post_ind_root, "x = \\\n  g; foo;\n");

    let (ind_copy_set, ind_copy_id, ind_copy_mem) = make_set(
        b"/src/a.cc",
        pre_ind.as_bytes(),
        vec![rep(8, 11, vec![Piece::Copy(Place { file: 0, lo: 8, hi: 11 })])],
        vec![ins(8, Side::Before, 0, (8, 11), lit("g;"))],
    );
    let post_ind_copy = String::from_utf8(
        build(&ind_copy_set, ind_copy_id, &ind_copy_mem).unwrap().blobs[0].1.clone(),
    )
    .unwrap();
    assert_eq!(post_ind_copy, post_ind_root, "indented copy path after splice must match root");
}

/// WP-174 FR2 (SF2 & SF3 B8): the copy path moves leading `[ \t]*` past the
/// leading insertion batch identically to the root path, shifts obligations on
/// both sides of the split accurately, and never treats `;` as whitespace.
/// WP-390: inline (the copy path still matches the root).
#[test]
fn insert_copy_indent_matches_root() {
    let k1 = d(0xa1);
    let k2 = d(0xa2);

    // 1. Spaces: `  foo;\n` root vs `rep[2,5)=copy(2,5)`.
    let pre = "  foo;\n";
    let (sr, idr, mr) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![],
        vec![ins(
            2,
            Side::Before,
            0,
            (2, 5),
            vec![Piece::Spelled { key: k1, text: b"g;".to_vec() }],
        )],
    );
    let br = build(&sr, idr, &mr).unwrap();
    let post_r = String::from_utf8(br.blobs[0].1.clone()).unwrap();
    assert_eq!(post_r, "  g; foo;\n");

    let (sc, idc, mc) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![rep(2, 5, vec![Piece::Copy(Place { file: 0, lo: 2, hi: 5 })])],
        vec![ins(
            2,
            Side::Before,
            0,
            (2, 5),
            vec![Piece::Spelled { key: k1, text: b"g;".to_vec() }],
        )],
    );
    let bc = build(&sc, idc, &mc).unwrap();
    let post_c = String::from_utf8(bc.blobs[0].1.clone()).unwrap();
    assert_eq!(post_c, post_r, "copy path indent must match root");
    assert_eq!(bc.overlay.spellings, br.overlay.spellings);
    let ob = bc.overlay.spellings[0];
    assert_eq!(&post_c[ob.lo as usize..ob.hi as usize], "g;");

    // 2. Spelled piece inside insertion AND spelled piece after copy in same
    //    expansion: both obligation ranges stay exact when `pending_ws` moves
    //    between the leading insertion batch and the rest of the expansion.
    let (s_both, id_both, m_both) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![rep(
            2,
            5,
            vec![
                Piece::Copy(Place { file: 0, lo: 2, hi: 5 }),
                Piece::Literal(b" + ".to_vec()),
                Piece::Spelled { key: k2, text: b"TAIL".to_vec() },
            ],
        )],
        vec![
            ins(
                2,
                Side::Before,
                0,
                (2, 5),
                vec![Piece::Spelled { key: k1, text: b"G1;".to_vec() }],
            ),
            ins(2, Side::Before, 1, (2, 5), lit("G2;")),
        ],
    );
    let b_both = build(&s_both, id_both, &m_both).unwrap();
    let post_both = String::from_utf8(b_both.blobs[0].1.clone()).unwrap();
    assert_eq!(post_both, "  G1; G2; foo + TAIL;\n");
    assert_eq!(b_both.overlay.spellings.len(), 2);
    for ob in &b_both.overlay.spellings {
        let slice = &post_both[ob.lo as usize..ob.hi as usize];
        if ob.key == k1 {
            assert_eq!(slice, "G1;");
        } else {
            assert_eq!(ob.key, k2);
            assert_eq!(slice, "TAIL");
        }
    }

    // 3. Tab indent + nested copy chain.
    let pre_tab = "\tfoo;\n\tBAR;\n";
    let bar = pre_tab.find("BAR").unwrap() as u64;
    let (st, idt, mt) = make_set(
        b"/src/a.cc",
        pre_tab.as_bytes(),
        vec![
            rep(1, 4, vec![Piece::Copy(Place { file: 0, lo: 1, hi: 4 })]),
            rep(bar, bar + 3, vec![Piece::Copy(Place { file: 0, lo: 1, hi: 4 })]),
        ],
        vec![ins(1, Side::Before, 0, (1, 4), lit("g;"))],
    );
    let post_t = String::from_utf8(build(&st, idt, &mt).unwrap().blobs[0].1.clone()).unwrap();
    assert_eq!(post_t, "\tg; foo;\n\tg; foo;\n");

    // 4. SF3 (B8): `;` before a copied token is code, NOT whitespace.
    let pre_semi = ";foo;\n";
    let (ss, ids, ms) = make_set(
        b"/src/a.cc",
        pre_semi.as_bytes(),
        vec![rep(1, 4, vec![Piece::Copy(Place { file: 0, lo: 1, hi: 4 })])],
        vec![ins(1, Side::Before, 0, (1, 4), lit("g;"))],
    );
    let post_s = String::from_utf8(build(&ss, ids, &ms).unwrap().blobs[0].1.clone()).unwrap();
    assert_eq!(post_s, "; g; foo;\n", "`;` before copy must be separated, not count as whitespace");
}

/// WP-174 FR2 (SF3 — kills B3 and B7): `handled_by_inner_copy` requires the
/// inner copy to contain the WHOLE bound token (`ie.token.hi <= c2.hi`, B3),
/// and consults EVERY carried replace (not only the first, B7).
#[test]
fn inner_copy_conjuncts() {
    let pre = "aa bb cc;\nXX;\nYY;\n";
    let key = d(0x99);
    let insb =
        || ins(3, Side::Before, 0, (3, 5), vec![Piece::Spelled { key, text: b"INS".to_vec() }]);
    let check_exact = |post: &str, built: &Built| {
        let got: Vec<(usize, usize, Digest)> =
            built.overlay.spellings.iter().map(|o| (o.lo as usize, o.hi as usize, o.key)).collect();
        let want: Vec<(usize, usize, Digest)> =
            post.match_indices("INS").map(|(i, s)| (i, i + s.len(), key)).collect();
        assert_eq!(got, want, "obligations must match INS occurrences 1-to-1 in {post:?}");
    };

    // 1. Kills B3: `m`'s copy covers only the first byte of `bb` (3..4): it
    //    does NOT contain the whole token (3..5), so both Y and Z must still
    //    carry INS (root drops it).
    let (s1, id1, m1) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![
            rep(3, 5, vec![Piece::Copy(Place { file: 0, lo: 3, hi: 4 })]),
            rep(10, 12, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 8 })]),
            rep(14, 16, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 8 })]),
        ],
        vec![insb()],
    );
    let b1 = build(&s1, id1, &m1).unwrap();
    let post1 = String::from_utf8(b1.blobs[0].1.clone()).unwrap();
    check_exact(&post1, &b1);
    assert_eq!(post1.matches("INS").count(), 2, "partial inner copy (B3): {post1:?}");

    // 2. Kills B7: Y carries two replaces (`rep(0,2)` and `rep(3,5)`); the
    //    second restates `bb` through its own copy `copy(3,5)`.
    let (s2, id2, m2) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![
            rep(0, 2, lit("x")),
            rep(
                3,
                5,
                vec![Piece::Literal(b"<".to_vec()), Piece::Copy(Place { file: 0, lo: 3, hi: 5 })],
            ),
            rep(10, 12, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 8 })]),
        ],
        vec![insb()],
    );
    let b2 = build(&s2, id2, &m2).unwrap();
    let post2 = String::from_utf8(b2.blobs[0].1.clone()).unwrap();
    check_exact(&post2, &b2);
    assert_eq!(post2.matches("INS").count(), 2, "second carried rep (B7): {post2:?}");
}

fn make_multi_set(
    files: &[(&[u8], &[u8])],
    mut edits: Vec<Edit>,
    mut insertions: Vec<InsertEdit>,
) -> (EditSet, Digest, Mem) {
    edits.sort_by_key(|e| (e.file, e.lo, e.hi));
    insertions.sort_by_key(|e| (e.file, e.at, e.side, e.rank));
    let file_refs = files
        .iter()
        .map(|(path, bytes)| FileRef {
            path: path.to_vec(),
            size: bytes.len() as u64,
            content: content_digest(bytes),
        })
        .collect();
    let set = EditSet {
        scheme: SCHEME,
        plan: d(1),
        round: 1,
        transform: d(2),
        basis: d(3),
        state: SetState::Accepted,
        files: file_refs,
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
            edits: insertions,
            groups: vec![],
            kept: vec![],
            unresolved: vec![],
            refusals: vec![],
        },
        pins: Vec::new(),
        residue: Vec::new(),
        flat: None,
    };
    set.validate().unwrap_or_else(|e| panic!("invalid multi-file set: {e}"));
    let id = formats::content_id(&set.to_bytes()).unwrap();
    let mem = Mem(files.iter().map(|(p, b)| (p.to_vec(), b.to_vec())).collect());
    (set, id, mem)
}

fn ins_in(
    file: u64,
    at: u64,
    side: Side,
    rank: u32,
    tok: (u64, u64),
    pieces: Vec<Piece>,
) -> InsertEdit {
    InsertEdit { file, ..ins(at, side, rank, tok, pieces) }
}

fn rep_in(file: u64, lo: u64, hi: u64, pieces: Vec<Piece>) -> Edit {
    Edit { file, ..rep(lo, hi, pieces) }
}

/// Adversarial sweep (Axis 1 + Axis 5, MF1): dependent piece in one file with
/// insertion in another file (both orders), cross-file copy carrying dependent
/// piece, and same-file insertion before vs after dependent edit all fail
/// closed with `LayoutError::DependentWithInsertions`.
#[test]
fn adv_cross_file_dependent_with_insertions() {
    let pre_a = b"int a = foo(x);\n";
    let pre_b = b"int b = 0;\nSLOT;\n";
    let foo = 8u64;
    let dep = vec![Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() }];

    let assert_refused = |set: &EditSet, id: Digest, mem: &Mem, label: &str| {
        assert_eq!(layout(set).unwrap_err(), LayoutError::DependentWithInsertions, "{label}");
        assert_eq!(
            dependent_landings(set).unwrap_err(),
            LayoutError::DependentWithInsertions,
            "{label}"
        );
        assert_eq!(landings(set).unwrap_err(), LayoutError::DependentWithInsertions, "{label}");
        assert!(matches!(plan(set), Err(ApplyError::Invalid(_))), "{label}");
        assert!(matches!(build(set, id, mem), Err(ApplyError::Invalid(_))), "{label}");
    };

    // 1a. Dependent in file 0, insertion in file 1.
    let (s1, id1, m1) = make_multi_set(
        &[(b"/src/a.h", pre_a), (b"/src/b.cc", pre_b)],
        vec![rep_in(0, foo, foo + 3, dep.clone())],
        vec![ins_in(1, 0, Side::Before, 0, (0, 3), lit("using n::y;"))],
    );
    assert_refused(&s1, id1, &m1, "dep in file 0, ins in file 1");

    // 1b. Insertion in file 0, dependent in file 1 (reversed file order).
    let (s2, id2, m2) = make_multi_set(
        &[(b"/src/a.cc", pre_b), (b"/src/b.h", pre_a)],
        vec![rep_in(1, foo, foo + 3, dep.clone())],
        vec![ins_in(0, 0, Side::Before, 0, (0, 3), lit("using n::y;"))],
    );
    assert_refused(&s2, id2, &m2, "ins in file 0, dep in file 1");

    // 1c. Cross-file copy carrying dependent edit from file 0 into file 1 + insertion in file 1.
    let (s3, id3, m3) = make_multi_set(
        &[(b"/src/a.h", pre_a), (b"/src/b.cc", pre_b)],
        vec![
            rep_in(0, foo, foo + 3, dep.clone()),
            rep_in(1, 11, 15, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 15 })]),
        ],
        vec![ins_in(1, 0, Side::Before, 0, (0, 3), lit("using n::y;"))],
    );
    assert_refused(&s3, id3, &m3, "cross-file copy with dep + ins");

    // 1d. Same file: insertion AFTER dependent edit (at > dep.hi) vs BEFORE (at < dep.lo).
    let pre_both = b"int x = foo(y);\nint z;\n";
    let z_lo = 16u64;
    let (s4, id4, m4) = make_set(
        b"/src/c.cc",
        pre_both,
        vec![rep(foo, foo + 3, dep)],
        vec![ins(z_lo, Side::Before, 0, (z_lo, z_lo + 3), lit("using n::z;"))],
    );
    assert_refused(&s4, id4, &m4, "same file: ins after dep");
}

/// Adversarial sweep (Axis 1, SF1 + SF2 + SF3): cross-file copy with CRLF/LF
/// splices, indentation restoration, spelling obligations, and `c2.file == c.file`
/// inner-copy guard. WP-390: inline (no line ending of the source file is
/// written into the other one).
#[test]
fn adv_cross_file_copy_splice_indent_and_inner_copy() {
    let k1 = d(0xb1);
    let k2 = d(0xb2);

    // 1. Cross-file copy of a token with a leading insertion from a CRLF spliced
    //    header into an LF spliced & tab-indented source file.
    let pre_a = b"x = \\\r\n  foo;\r\n";
    let pre_b = b"y = \\\n\tSLOT;\n";
    let (s1, id1, m1) = make_multi_set(
        &[(b"/src/a.h", pre_a), (b"/src/b.cc", pre_b)],
        vec![rep_in(
            1,
            7,
            11,
            vec![
                Piece::Copy(Place { file: 0, lo: 9, hi: 12 }),
                Piece::Literal(b" + ".to_vec()),
                Piece::Spelled { key: k2, text: b"TAIL".to_vec() },
            ],
        )],
        vec![ins_in(
            0,
            9,
            Side::Before,
            0,
            (9, 12),
            vec![Piece::Spelled { key: k1, text: b"G1;".to_vec() }],
        )],
    );
    let b1 = build(&s1, id1, &m1).unwrap();
    let post_a = String::from_utf8(b1.blobs[0].1.clone()).unwrap();
    let post_b = String::from_utf8(b1.blobs[1].1.clone()).unwrap();
    assert_eq!(post_a, "x = \\\r\n  G1; foo;\r\n");
    assert_eq!(post_b, "y = \\\n\tG1; foo + TAIL;\n");
    // Obligations across BOTH files must match 1-to-1.
    let mut got_a = Vec::new();
    let mut got_b = Vec::new();
    for ob in &b1.overlay.spellings {
        if ob.file == 0 {
            got_a.push((&post_a[ob.lo as usize..ob.hi as usize], ob.key));
        } else {
            assert_eq!(ob.file, 1);
            got_b.push((&post_b[ob.lo as usize..ob.hi as usize], ob.key));
        }
    }
    assert_eq!(got_a, vec![("G1;", k1)]);
    assert_eq!(got_b, vec![("G1;", k1), ("TAIL", k2)]);

    // 2. Cross-file inner-copy guard (`c2.file == c.file`): edit `m` in file 0
    //    replaces `bb` (3..5) with a copy of `3..5` in FILE 1 (different file!).
    //    An outer copy in file 1 of `file 0 [0..8)` MUST still carry `INS` (not
    //    treat `m`'s copy of file 1 as handling file 0's token).
    let fa = b"aa bb cc;\n";
    let fb = b"aa bb cc;\nSLOT;\n";
    let (s2, id2, m2) = make_multi_set(
        &[(b"/src/a.h", fa), (b"/src/b.cc", fb)],
        vec![
            rep_in(0, 3, 5, vec![Piece::Copy(Place { file: 1, lo: 3, hi: 5 })]),
            rep_in(1, 10, 14, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 8 })]),
        ],
        vec![ins_in(
            0,
            3,
            Side::Before,
            0,
            (3, 5),
            vec![Piece::Spelled { key: k1, text: b"INS".to_vec() }],
        )],
    );
    let b2 = build(&s2, id2, &m2).unwrap();
    let pa2 = String::from_utf8(b2.blobs[0].1.clone()).unwrap();
    let pb2 = String::from_utf8(b2.blobs[1].1.clone()).unwrap();
    assert_eq!(pa2.matches("INS").count(), 0, "root drops INS when carried by copy: {pa2:?}");
    assert_eq!(pb2.matches("INS").count(), 1, "outer copy must carry INS: {pb2:?}");
    assert_eq!(b2.overlay.spellings.len(), 1);
    let ob = b2.overlay.spellings[0];
    assert_eq!(ob.file, 1);
    assert_eq!(&pb2[ob.lo as usize..ob.hi as usize], "INS");
}

/// Adversarial sweep (Axis 2, SF1): chained line splices (`\\\n\\\n`,
/// `\\\r\n\\\r\n`), multiline `#define` splice boundaries, double backslash
/// before newline (`\\\\\n` per C++ phase 2), replace-produced splice, and
/// back-to-back batch insertions where the first ends with `\`.
/// WP-390: inline for plain text after a splice, #line fallback otherwise.
#[test]
#[allow(clippy::too_many_lines)]
fn adv_line_splice_chains_macros_and_double_backslash() {
    let key = d(0xb3);
    let sp = |s: &str| vec![Piece::Spelled { key, text: s.as_bytes().to_vec() }];

    // 1. Double/chained LF line splice: root and copy match.
    {
        let pre_dbl_lf = "x = \\\n\\\nfoo;\n";
        let foo_lf = pre_dbl_lf.find("foo").unwrap() as u64;
        let (root_set, root_id, root_mem) = make_set(
            b"/src/a.cc",
            pre_dbl_lf.as_bytes(),
            vec![],
            vec![ins(foo_lf, Side::Before, 0, (foo_lf, foo_lf + 3), sp("g;"))],
        );
        let root_built = build(&root_set, root_id, &root_mem).unwrap();
        let root_post = String::from_utf8(root_built.blobs[0].1.clone()).unwrap();
        assert_eq!(root_post, "x = \\\n\\\ng; foo;\n");
        let ob = root_built.overlay.spellings[0];
        assert_eq!(&root_post[ob.lo as usize..ob.hi as usize], "g;");

        let (copy_set, copy_id, copy_mem) = make_set(
            b"/src/a.cc",
            pre_dbl_lf.as_bytes(),
            vec![rep(
                foo_lf,
                foo_lf + 3,
                vec![Piece::Copy(Place { file: 0, lo: foo_lf, hi: foo_lf + 3 })],
            )],
            vec![ins(foo_lf, Side::Before, 0, (foo_lf, foo_lf + 3), sp("g;"))],
        );
        let copy_built = build(&copy_set, copy_id, &copy_mem).unwrap();
        assert_eq!(copy_built.blobs[0].1, root_built.blobs[0].1);
        assert_eq!(copy_built.overlay.spellings, root_built.overlay.spellings);
    }

    // 2. Double/chained CRLF line splice with indent: root and copy match.
    {
        let pre_dbl_crlf = "x = \\\r\n\\\r\n  foo;\r\n";
        let foo_crlf = pre_dbl_crlf.find("foo").unwrap() as u64;
        let (root_set, root_id, root_mem) = make_set(
            b"/src/a.cc",
            pre_dbl_crlf.as_bytes(),
            vec![],
            vec![ins(foo_crlf, Side::Before, 0, (foo_crlf, foo_crlf + 3), lit("g;"))],
        );
        let root_post =
            String::from_utf8(build(&root_set, root_id, &root_mem).unwrap().blobs[0].1.clone())
                .unwrap();
        assert_eq!(root_post, "x = \\\r\n\\\r\n  g; foo;\r\n");

        let (copy_set, copy_id, copy_mem) = make_set(
            b"/src/a.cc",
            pre_dbl_crlf.as_bytes(),
            vec![rep(
                foo_crlf,
                foo_crlf + 3,
                vec![Piece::Copy(Place { file: 0, lo: foo_crlf, hi: foo_crlf + 3 })],
            )],
            vec![ins(foo_crlf, Side::Before, 0, (foo_crlf, foo_crlf + 3), lit("g;"))],
        );
        let copy_post =
            String::from_utf8(build(&copy_set, copy_id, &copy_mem).unwrap().blobs[0].1.clone())
                .unwrap();
        assert_eq!(copy_post, root_post);
    }

    // 3. Multiline `#define` with line splice: insertion inside continuation
    //    line is refused; insertion after the directive succeeds on its own line.
    {
        let pre_mac = "#define M(x) \\\n    ((x) + 1)\nint a;\n";
        let body_lo = pre_mac.find("((").unwrap() as u64;
        let int_lo = pre_mac.find("int a").unwrap() as u64;
        let (bad_set, bad_id, bad_mem) = make_set(
            b"/src/m.cc",
            pre_mac.as_bytes(),
            vec![],
            vec![ins(body_lo, Side::Before, 0, (body_lo, body_lo + 2), lit("// bad"))],
        );
        assert!(matches!(build(&bad_set, bad_id, &bad_mem), Err(ApplyError::Invalid(_))));
        let (ok_set, ok_id, ok_mem) = make_set(
            b"/src/m.cc",
            pre_mac.as_bytes(),
            vec![],
            vec![ins(int_lo, Side::Before, 0, (int_lo, int_lo + 3), lit("// ok"))],
        );
        let post_mac =
            String::from_utf8(build(&ok_set, ok_id, &ok_mem).unwrap().blobs[0].1.clone()).unwrap();
        assert_eq!(post_mac, "#define M(x) \\\n    ((x) + 1)\n// ok\n#line 3\nint a;\n");
    }

    // 4. Double backslash before newline (`\\\\\n` and `\\\\\r\n`): in C++
    //    [lex.phases] translation phase 2, `\` immediately before `\n` ALWAYS
    //    splices the next line (even after another `\`), so `foo;` is part of
    //    the comment. FR4: an insertion bound to it would make it code (the
    //    line break the insertion needs ends the comment), so the set is
    //    refused at the root and through the copy (`spec/edits.md` §4.2).
    {
        let pre_bs2 = "// comment \\\\\nfoo;\n";
        let foo_bs2 = pre_bs2.find("foo").unwrap() as u64;
        let (root_set, root_id, root_mem) = make_set(
            b"/src/bs2.cc",
            pre_bs2.as_bytes(),
            vec![],
            vec![ins(foo_bs2, Side::Before, 0, (foo_bs2, foo_bs2 + 3), lit("g;"))],
        );
        let root = build(&root_set, root_id, &root_mem);
        assert!(
            matches!(&root, Err(ApplyError::Invalid(m)) if m.contains("inside a comment")),
            "{root:?}"
        );

        let (copy_set, copy_id, copy_mem) = make_set(
            b"/src/bs2.cc",
            pre_bs2.as_bytes(),
            vec![rep(
                foo_bs2,
                foo_bs2 + 3,
                vec![Piece::Copy(Place { file: 0, lo: foo_bs2, hi: foo_bs2 + 3 })],
            )],
            vec![ins(foo_bs2, Side::Before, 0, (foo_bs2, foo_bs2 + 3), lit("g;"))],
        );
        let copy = build(&copy_set, copy_id, &copy_mem);
        assert!(
            matches!(&copy, Err(ApplyError::Invalid(m)) if m.contains("inside a comment")),
            "{copy:?}"
        );
    }

    // 5. Replace edit whose output ends with `\\\n` immediately before an
    //    `After` insertion at `m.hi`, AND two insertions in the same batch
    //    where the first ends with `\`: the following insertion must never join
    //    a spliced line.
    {
        let pre_rep_sp = "old;foo;\n";
        let (set, id, mem) = make_set(
            b"/src/rs.cc",
            pre_rep_sp.as_bytes(),
            vec![rep(0, 4, lit("x = \\\n"))],
            vec![
                ins(4, Side::After, 0, (3, 4), lit("// ends with \\")),
                ins(4, Side::Before, 0, (4, 7), sp("g;")),
            ],
        );
        let built = build(&set, id, &mem).unwrap();
        let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
        assert!(
            !post.contains("\\\n// ends"),
            "first insertion must break replace splice: {post:?}"
        );
        assert!(
            !post.contains("\\\ng;"),
            "second insertion must break first insertion splice: {post:?}"
        );
        assert_eq!(post, "x = \\\n\n// ends with \\\n\ng;\n#line 2\nfoo;\n");
        let ob = built.overlay.spellings[0];
        assert_eq!(&post[ob.lo as usize..ob.hi as usize], "g;");
    }
}

/// Adversarial sweep (Axis 3, SF1 + SF2 + SF3): depth-3 nested copies with
/// indentation, CRLF line splice, `;` boundary (B8), and exact spelling
/// obligations. WP-390: inline (each copy keeps the run on its line).
#[test]
fn adv_nested_copies_depth3_indent_splice_and_semicolon() {
    let k1 = d(0xc1);
    let k2 = d(0xc2);

    // Depth-3 copy chain (copy of copy of copy) where each copy properly
    // contains the inner edit (by including its trailing `;`), carrying the
    // leading insertion batch and spelled tail across 3 levels of copies into
    // indented, CRLF-spliced, and `;`-prefixed lines.
    let pre = "  foo;\n    SLOT1;\n\tSLOT2;\nx = \\\r\n\t SLOT3;\r\n;SLOT4;\n";
    let foo = pre.find("foo").unwrap() as u64;
    let s1_lo = pre.find("SLOT1").unwrap() as u64;
    let s2_lo = pre.find("SLOT2").unwrap() as u64;
    let s3_lo = pre.find("SLOT3").unwrap() as u64;
    let s4_lo = pre.find("SLOT4").unwrap() as u64;
    let (set, id, mem) = make_set(
        b"/src/d3.cc",
        pre.as_bytes(),
        vec![
            rep(
                foo,
                foo + 3,
                vec![
                    Piece::Copy(Place { file: 0, lo: foo, hi: foo + 3 }),
                    Piece::Literal(b" + ".to_vec()),
                    Piece::Spelled { key: k2, text: b"T1".to_vec() },
                ],
            ),
            // Depth 1: copies `foo;` (properly contains rep(foo, foo+3)).
            rep(s1_lo, s1_lo + 6, vec![Piece::Copy(Place { file: 0, lo: foo, hi: foo + 4 })]),
            // Depth 2: copies `SLOT1;\n`? Copy `SLOT1;` properly inside a 7-byte range?
            // Replace `SLOT2` (5 bytes), copy `    SLOT1;`? Better: include the preceding space or trailing `;`.
            // Actually `rep(s1_lo, s1_lo + 5)` replaces `SLOT1` and `s1_lo..s1_lo+6` includes `;`!
            rep(
                s2_lo,
                s2_lo + 6,
                vec![Piece::Copy(Place { file: 0, lo: s1_lo - 1, hi: s1_lo + 6 })],
            ),
            // Depth 3 into CRLF spliced + tab+space indented line.
            rep(
                s3_lo,
                s3_lo + 6,
                vec![Piece::Copy(Place { file: 0, lo: s2_lo - 1, hi: s2_lo + 6 })],
            ),
            // Depth 3 into `;`-prefixed line (B8).
            rep(
                s4_lo,
                s4_lo + 6,
                vec![Piece::Copy(Place { file: 0, lo: s2_lo - 1, hi: s2_lo + 6 })],
            ),
        ],
        vec![
            ins(
                foo,
                Side::Before,
                0,
                (foo, foo + 3),
                vec![Piece::Spelled { key: k1, text: b"G1;".to_vec() }],
            ),
            ins(foo, Side::Before, 1, (foo, foo + 3), lit("G2;")),
        ],
    );
    let built = build(&set, id, &mem).unwrap();
    let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
    let expected = concat!(
        "  G1; G2; foo + T1;\n",
        "    G1; G2; foo + T1;\n",
        "\t G1; G2; foo + T1;\n",
        "x = \\\r\n\t \t G1; G2; foo + T1;\r\n",
        ";\t G1; G2; foo + T1;\n",
    );
    assert_eq!(post, expected);
    let mut want: Vec<(u64, u64, Digest)> = post
        .match_indices("G1;")
        .map(|(i, s)| (i as u64, (i + s.len()) as u64, k1))
        .chain(post.match_indices("T1").map(|(i, s)| (i as u64, (i + s.len()) as u64, k2)))
        .collect();
    want.sort_unstable();
    let got: Vec<(u64, u64, Digest)> =
        built.overlay.spellings.iter().map(|o| (o.lo, o.hi, o.key)).collect();
    assert_eq!(got, want, "depth-3 obligations mismatch: {post:?}");
}

/// Adversarial sweep (Axis 3, SF2): consecutive leading insertions inside a
/// single copy (when an inner replace deletes the token between them) and across
/// two consecutive copies in one expansion must advance `leading_insert`'s
/// split past ALL leading insertions so outer indentation lands after the
/// entire leading insertion block, matching root. WP-390: inline.
#[test]
#[allow(clippy::too_many_lines)]
fn adv_consecutive_leading_insertions_in_copy_matches_root() {
    let k1 = d(0xc1);
    let k2 = d(0xc2);
    let k3 = d(0xc3);

    // 1. Consecutive leading insertions in a single copy when an inner replace
    //    deletes the token between them: copy path MUST match root indent and
    //    obligations (never splice outer indentation between G1 and G2!).
    {
        let pre_seq = "  aa;\n";
        let ins_seq = vec![
            ins(
                2,
                Side::Before,
                0,
                (2, 4),
                vec![Piece::Spelled { key: k1, text: b"G1;".to_vec() }],
            ),
            ins(
                4,
                Side::Before,
                0,
                (4, 5),
                vec![Piece::Spelled { key: k2, text: b"G2;".to_vec() }],
            ),
        ];
        let (root_set, root_id, root_mem) =
            make_set(b"/src/seq.cc", pre_seq.as_bytes(), vec![rep(2, 4, vec![])], ins_seq.clone());
        let root_built = build(&root_set, root_id, &root_mem).unwrap();
        let root_post = String::from_utf8(root_built.blobs[0].1.clone()).unwrap();
        assert_eq!(root_post, "  G1; G2; ;\n");

        let (copy_set, copy_id, copy_mem) = make_set(
            b"/src/seq.cc",
            pre_seq.as_bytes(),
            vec![rep(2, 4, vec![]), rep(2, 5, vec![Piece::Copy(Place { file: 0, lo: 2, hi: 5 })])],
            ins_seq,
        );
        let copy_built = build(&copy_set, copy_id, &copy_mem).unwrap();
        let copy_post = String::from_utf8(copy_built.blobs[0].1.clone()).unwrap();
        assert_eq!(copy_post, root_post, "consecutive leading insertions in copy must match root");
        assert_eq!(copy_built.overlay.spellings, root_built.overlay.spellings);
    }

    // 2. Two consecutive copies in one expansion where the first copy emits a
    //    leading insertion + empty body and the second copy emits another
    //    leading insertion + code + spelled tail.
    let pre_two = "  aa;\n  bb;\n    SLOT;\n";
    let slot = pre_two.find("SLOT").unwrap() as u64;
    let (s_two, id_two, m_two) = make_set(
        b"/src/two.cc",
        pre_two.as_bytes(),
        vec![
            rep(2, 4, vec![]),
            rep(
                slot,
                slot + 4,
                vec![
                    Piece::Copy(Place { file: 0, lo: 1, hi: 4 }),
                    Piece::Copy(Place { file: 0, lo: 8, hi: 10 }),
                    Piece::Literal(b" + ".to_vec()),
                    Piece::Spelled { key: k3, text: b"T2".to_vec() },
                ],
            ),
        ],
        vec![
            ins(
                2,
                Side::Before,
                0,
                (2, 4),
                vec![Piece::Spelled { key: k1, text: b"G1;".to_vec() }],
            ),
            ins(
                8,
                Side::Before,
                0,
                (8, 10),
                vec![Piece::Spelled { key: k2, text: b"G2;".to_vec() }],
            ),
        ],
    );
    let b_two = build(&s_two, id_two, &m_two).unwrap();
    let post_two = String::from_utf8(b_two.blobs[0].1.clone()).unwrap();
    assert_eq!(
        post_two, "  ;\n  G2; bb;\n     G1; G2; bb + T2;\n",
        "outer indent must move past BOTH leading copies: {post_two:?}"
    );
    let mut want_two: Vec<(u64, u64, Digest)> = post_two
        .match_indices("G1;")
        .map(|(i, s)| (i as u64, (i + s.len()) as u64, k1))
        .chain(post_two.match_indices("G2;").map(|(i, s)| (i as u64, (i + s.len()) as u64, k2)))
        .chain(post_two.match_indices("T2").map(|(i, s)| (i as u64, (i + s.len()) as u64, k3)))
        .collect();
    want_two.sort_unstable();
    let got_two: Vec<(u64, u64, Digest)> =
        b_two.overlay.spellings.iter().map(|o| (o.lo, o.hi, o.key)).collect();
    assert_eq!(got_two, want_two);

    // 3. Two carried replace edits (each with `leading_insert`) back-to-back
    //    inside an outer copy (exercises `Expansion::append` extending
    //    `self.leading_insert` when `prev_split == line_start`).
    let pre_app = "  aa;\n  bb;\n  XXYY;\n    SLOT;\n";
    let xx = pre_app.find("XX").unwrap() as u64;
    let yy = pre_app.find("YY").unwrap() as u64;
    let slot_app = pre_app.find("SLOT").unwrap() as u64;
    let (s_app, id_app, m_app) = make_set(
        b"/src/app.cc",
        pre_app.as_bytes(),
        vec![
            rep(2, 4, vec![]),
            rep(xx, xx + 2, vec![Piece::Copy(Place { file: 0, lo: 1, hi: 4 })]),
            rep(
                yy,
                yy + 2,
                vec![
                    Piece::Copy(Place { file: 0, lo: 8, hi: 10 }),
                    Piece::Literal(b" + ".to_vec()),
                    Piece::Spelled { key: k3, text: b"T2".to_vec() },
                ],
            ),
            rep(slot_app, slot_app + 4, vec![Piece::Copy(Place { file: 0, lo: xx, hi: yy + 3 })]),
        ],
        vec![
            ins(
                2,
                Side::Before,
                0,
                (2, 4),
                vec![Piece::Spelled { key: k1, text: b"G1;".to_vec() }],
            ),
            ins(
                8,
                Side::Before,
                0,
                (8, 10),
                vec![Piece::Spelled { key: k2, text: b"G2;".to_vec() }],
            ),
        ],
    );
    let b_app = build(&s_app, id_app, &m_app).unwrap();
    let post_app = String::from_utf8(b_app.blobs[0].1.clone()).unwrap();
    assert_eq!(
        post_app,
        concat!("  ;\n", "  G2; bb;\n", "   G1; G2; bb + T2;\n", "     G1; G2; bb + T2;;\n",),
        "Expansion::append must extend leading_insert across carried edits: {post_app:?}"
    );
    let mut want_app: Vec<(u64, u64, Digest)> = post_app
        .match_indices("G1;")
        .map(|(i, s)| (i as u64, (i + s.len()) as u64, k1))
        .chain(post_app.match_indices("G2;").map(|(i, s)| (i as u64, (i + s.len()) as u64, k2)))
        .chain(post_app.match_indices("T2").map(|(i, s)| (i as u64, (i + s.len()) as u64, k3)))
        .collect();
    want_app.sort_unstable();
    let got_app: Vec<(u64, u64, Digest)> =
        b_app.overlay.spellings.iter().map(|o| (o.lo, o.hi, o.key)).collect();
    assert_eq!(got_app, want_app);
}

/// Adversarial sweep (Axis 4, SF1 + SF2): byte 0, EOF without trailing newline,
/// tab+space indentation, mixed CRLF/LF, whitespace-only preceding line, and
/// multi-insertion back-to-back batches at one landing point. WP-390:
/// inline at the bound token, #line fallback away from it.
#[test]
#[allow(clippy::too_many_lines)]
fn adv_boundaries_byte0_eof_mixed_eol_ws_and_multi_batch() {
    let k1 = d(0xd1);
    let k2 = d(0xd2);
    let k3 = d(0xd3);
    let k4 = d(0xd4);

    // 1. Byte 0 + EOF without trailing newline.
    {
        let pre_eof = "int x;";
        let (set, id, mem) = make_set(
            b"/src/eof.cc",
            pre_eof.as_bytes(),
            vec![],
            vec![
                ins(
                    0,
                    Side::Before,
                    0,
                    (0, 3),
                    vec![Piece::Spelled { key: k1, text: b"G0;".to_vec() }],
                ),
                ins(
                    6,
                    Side::After,
                    0,
                    (5, 6),
                    vec![Piece::Spelled { key: k2, text: b"GEOF;".to_vec() }],
                ),
            ],
        );
        let built = build(&set, id, &mem).unwrap();
        let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
        assert_eq!(post, "G0; int x; GEOF;");
        assert_eq!(
            &post[built.overlay.spellings[0].lo as usize..built.overlay.spellings[0].hi as usize],
            "G0;"
        );
        assert_eq!(
            &post[built.overlay.spellings[1].lo as usize..built.overlay.spellings[1].hi as usize],
            "GEOF;"
        );
    }

    // 2. Tab+space indent at EOF without newline: root and copy paths match.
    {
        let tab_space_pre = "\t  int x;";
        let (root_set, root_id, root_mem) = make_set(
            b"/src/ts.cc",
            tab_space_pre.as_bytes(),
            vec![],
            vec![ins(
                3,
                Side::Before,
                0,
                (3, 6),
                vec![Piece::Spelled { key: k1, text: b"G;".to_vec() }],
            )],
        );
        let root_built = build(&root_set, root_id, &root_mem).unwrap();
        let root_post = String::from_utf8(root_built.blobs[0].1.clone()).unwrap();
        assert_eq!(root_post, "\t  G; int x;");

        let (copy_set, copy_id, copy_mem) = make_set(
            b"/src/ts.cc",
            tab_space_pre.as_bytes(),
            vec![rep(3, 6, vec![Piece::Copy(Place { file: 0, lo: 3, hi: 6 })])],
            vec![ins(
                3,
                Side::Before,
                0,
                (3, 6),
                vec![Piece::Spelled { key: k1, text: b"G;".to_vec() }],
            )],
        );
        let copy_built = build(&copy_set, copy_id, &copy_mem).unwrap();
        assert_eq!(copy_built.blobs[0].1, root_built.blobs[0].1);
        assert_eq!(copy_built.overlay.spellings, root_built.overlay.spellings);
    }

    // 3. Mixed CRLF and LF lines with multi-insertion batch at the line boundary
    //    (After rank 0, After rank 5, Before rank 0, Before rank 2).
    {
        let pre_mix = "  int a;\r\n\tint b;\n";
        let b_off = pre_mix.find("\tint").unwrap() as u64; // 10, right after \r\n
        let (set, id, mem) = make_set(
            b"/src/mix.cc",
            pre_mix.as_bytes(),
            vec![],
            vec![
                ins(
                    b_off,
                    Side::After,
                    5,
                    (7, 8),
                    vec![Piece::Spelled { key: k2, text: b"A5;".to_vec() }],
                ),
                ins(
                    b_off,
                    Side::After,
                    0,
                    (7, 8),
                    vec![Piece::Spelled { key: k1, text: b"A0;".to_vec() }],
                ),
                ins(
                    b_off,
                    Side::Before,
                    2,
                    (b_off + 1, b_off + 4),
                    vec![Piece::Spelled { key: k4, text: b"B2;".to_vec() }],
                ),
                ins(
                    b_off,
                    Side::Before,
                    0,
                    (b_off + 1, b_off + 4),
                    vec![Piece::Spelled { key: k3, text: b"B0;".to_vec() }],
                ),
            ],
        );
        let built = build(&set, id, &mem).unwrap();
        let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
        assert_eq!(post, "  int a;\r\n  A0;\r\n  A5;\r\n\tB0;\n\tB2;\n#line 2\n\tint b;\n");
        let got: Vec<(&str, Digest)> = built
            .overlay
            .spellings
            .iter()
            .map(|o| (&post[o.lo as usize..o.hi as usize], o.key))
            .collect();
        assert_eq!(got, vec![("A0;", k1), ("A5;", k2), ("B0;", k3), ("B2;", k4)]);
    }

    // 4. Whitespace-only line before bound token: insertion lands cleanly on its
    //    own line without corrupting indentation.
    {
        let ws_line_pre = "   \t\n  int x;\n";
        let x_lo = ws_line_pre.find("int").unwrap() as u64;
        let (set, id, mem) = make_set(
            b"/src/ws.cc",
            ws_line_pre.as_bytes(),
            vec![],
            vec![ins(4, Side::Before, 0, (x_lo, x_lo + 3), lit("G;"))],
        );
        let post = String::from_utf8(build(&set, id, &mem).unwrap().blobs[0].1.clone()).unwrap();
        assert_eq!(post, "  G;\n#line 1\n   \t\n  int x;\n");
    }
}

// ===================================================================
// WP-174 fix round 3: one line structure for the root and every copy.
//
// The bug class: an insertion whose line structure differs between the
// root path and a copy path, so that clang reads the two images
// differently. Each test builds the root image (insertions only) and the
// same insertions reached through identity copies cut at the shapes that
// broke it, asserts the images and their obligations are byte-identical,
// that the image is line-neutral (WP-390, checked by `build`; an
// insertion no longer starts a line of its own), and that clang 19
// accepts the image.
// ===================================================================

const CLANG: &str = "clang++-19";

/// A post-image and its obligations `(lo, hi, key)`.
type Fr3Image = (Vec<u8>, Vec<(u64, u64, Digest)>);

/// The post-image of file `of` and its obligations.
fn fr3_image(
    files: &[(&[u8], &[u8])],
    edits: Vec<Edit>,
    inss: Vec<InsertEdit>,
    of: usize,
) -> Result<Fr3Image, ApplyError> {
    let (set, id, mem) = make_multi_set(files, edits, inss);
    let built = build(&set, id, &mem)?;
    let ofile = built
        .overlay
        .files
        .iter()
        .position(|f| f.path == files[of].0)
        .expect("the file has an edit or an insertion");
    let content = built.overlay.files[ofile].post.content;
    let post = built.blobs.iter().find(|(c, _)| *c == content).unwrap().1.clone();
    let spells = built
        .overlay
        .spellings
        .iter()
        .filter(|o| o.file == ofile as u64)
        .map(|o| (o.lo, o.hi, o.key))
        .collect();
    Ok((post, spells))
}

/// Identity copies, one per range: `[lo, hi)` replaced by a copy of itself.
fn fr3_nest(file: u64, ranges: &[(u64, u64)]) -> Vec<Edit> {
    ranges
        .iter()
        .map(|&(lo, hi)| rep_in(file, lo, hi, vec![Piece::Copy(Place { file, lo, hi })]))
        .collect()
}

/// A spelled piece keyed by `k`.
fn fr3_sp(k: u8, text: &str) -> Vec<Piece> {
    vec![Piece::Spelled { key: d(k), text: text.as_bytes().to_vec() }]
}

/// The root image of `pre` with `inss`, and the same through each wrapping
/// of identity copies: byte-identical images, identical obligations, each
/// at exactly its spelled text, and each insertion's text in the image
/// (WP-390: line-neutral, checked by [`build`], no longer on a line of its
/// own). Returns the root image.
fn fr3_same(name: &str, pre: &[u8], inss: &[InsertEdit], wraps: &[Vec<Edit>]) -> Vec<u8> {
    let files: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre)];
    let (root, root_spells) = fr3_image(files, vec![], inss.to_vec(), 0)
        .unwrap_or_else(|e| panic!("{name}: root: {e:?}"));
    let mut texts = Vec::new();
    let mut want_spells = 0;
    for ie in inss {
        for p in &ie.pieces {
            match p {
                Piece::Literal(b) => texts.push(String::from_utf8(b.clone()).unwrap()),
                Piece::Spelled { text, .. } => {
                    texts.push(String::from_utf8(text.clone()).unwrap());
                    want_spells += 1;
                }
                _ => {}
            }
        }
    }
    assert_eq!(root_spells.len(), want_spells, "{name}: root obligations");
    for &(lo, hi, key) in &root_spells {
        let text = inss
            .iter()
            .flat_map(|ie| &ie.pieces)
            .find_map(|p| match p {
                Piece::Spelled { key: k, text } if *k == key => Some(text.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(root[lo as usize..hi as usize], text[..], "{name}: obligation range");
    }
    let text_refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    texts_in(name, &root, &text_refs);
    for (w, edits) in wraps.iter().enumerate() {
        let (post, spells) = fr3_image(files, edits.clone(), inss.to_vec(), 0)
            .unwrap_or_else(|e| panic!("{name}: wrap {w}: {e:?}"));
        assert_eq!(
            String::from_utf8_lossy(&post),
            String::from_utf8_lossy(&root),
            "{name}: wrap {w} {:?} differs from the root",
            edits.iter().map(|e| (e.lo, e.hi)).collect::<Vec<_>>()
        );
        assert_eq!(spells, root_spells, "{name}: wrap {w}: obligations");
    }
    root
}

/// `clang++-19 -fsyntax-only <args> <main>` over `files` written to a
/// directory of their own accepts the program. Gate prerequisite (WP-240).
fn fr3_clang(name: &str, files: &[(&str, &[u8])], args: &[&str]) {
    let scratch =
        case_scratch::Scratch::from_cargo_root(work_root::work_root_or, "wp174-fr3").unwrap();
    let dir = scratch.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, bytes) in files {
        std::fs::write(dir.join(path), bytes).unwrap();
    }
    let out = oracle::oracle()
        .compile()
        .args(["-fsyntax-only", "-Wno-backslash-newline-escape", "-Wno-trigraphs"])
        .args(args)
        .arg(files[0].0)
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{name}: {CLANG} {args:?} refuses {:?}:\n{}",
        String::from_utf8_lossy(files[0].1),
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

fn fr3_find(pre: &str, needle: &str) -> u64 {
    pre.find(needle).unwrap_or_else(|| panic!("{needle:?} in {pre:?}")) as u64
}

/// FR3 SF-A (and the depth-3 variant): a copy that starts at the line
/// ending of a backslash-newline, LF, CRLF and a cut between `\r` and
/// `\n`, at depth 1, 2 and 3, writes the insertion bound to the next line's
/// first token as the root does: on a line of its own, never spliced to
/// the line before. WP-390: #line fallback.
#[test]
fn fr3_copy_from_splice_newline_matches_root() {
    for eol in ["\n", "\r\n"] {
        let pre = format!("int a = 1; \\{eol}int b = 2;{eol}int c = G + b;{eol}");
        let tok = fr3_find(&pre, "int b");
        let hi = fr3_find(&pre, "int c");
        let inss = vec![ins(tok, Side::Before, 0, (tok, tok + 3), fr3_sp(0x51, "#define G 2"))];
        let bs = fr3_find(&pre, "\\");
        // The copy starts at the line ending: its `\r`, and, in CRLF, its `\n`.
        let starts: Vec<u64> = if eol == "\n" { vec![bs + 1] } else { vec![bs + 1, bs + 2] };
        for lo in starts {
            let wraps = vec![
                fr3_nest(0, &[(lo, hi)]),
                fr3_nest(0, &[(0, hi), (lo, hi)]),
                fr3_nest(0, &[(lo, hi), (lo, tok + 3)]),
                fr3_nest(0, &[(0, hi), (lo, hi), (lo, tok + 3)]),
            ];
            let name = format!("splice-copy-from-{lo}-{}", eol.len());
            let root = fr3_same(&name, pre.as_bytes(), &inss, &wraps);
            assert_eq!(
                String::from_utf8(root.clone()).unwrap(),
                format!(
                    "int a = 1; \\{eol}{eol}#define G 2{eol}#line 2{eol}int b = 2;{eol}int c = G + b;{eol}"
                )
            );
            fr3_clang(&name, &[("a.cc", &root)], &["-std=c++20"]);
        }
    }
}

/// FR3 SF-B and the form-feed/vertical-tab variant: a backslash, then
/// `[ \t\f\v]+`, then a line ending is a splice (clang and Kiln read one),
/// before a lone insertion and inside a run, LF and CRLF, at the root and
/// through copies cut after the backslash and at the line ending.
#[test]
fn fr3_spaced_splice_is_a_splice() {
    for ws in [" ", " \t ", "\x0c", "\x0b", "\t\x0c "] {
        for eol in ["\n", "\r\n"] {
            let pre = format!("int a = 1; \\{ws}{eol}int b = 2;{eol}int c = G + H + b;{eol}");
            let tok = fr3_find(&pre, "int b");
            let hi = fr3_find(&pre, "int c");
            let bs = fr3_find(&pre, "\\");
            let nl = bs + 1 + ws.len() as u64;
            let lone = vec![
                ins(tok, Side::Before, 0, (tok, tok + 3), fr3_sp(0x52, "#define G 2")),
                ins(tok, Side::Before, 1, (tok, tok + 3), fr3_sp(0x53, "#define H 3")),
            ];
            let wraps = vec![
                fr3_nest(0, &[(bs + 1, hi)]),
                fr3_nest(0, &[(nl, hi)]),
                fr3_nest(0, &[(0, hi), (bs + 1, hi)]),
            ];
            let name = format!("spaced-splice-{}-{}", ws.escape_debug(), eol.len());
            let root = fr3_same(&name, pre.as_bytes(), &lone, &wraps);
            fr3_clang(&name, &[("a.cc", &root)], &["-std=c++20"]);
            // Inside a run: the first insertion of two ends in a spaced splice.
            let pre2 = format!("int b = 2;{eol}int c = G + H + b;{eol}");
            let c2 = fr3_find(&pre2, "int c");
            let run = vec![
                ins(
                    c2,
                    Side::Before,
                    0,
                    (c2, c2 + 3),
                    fr3_sp(0x54, &format!("int s = 1; // t \\{ws}")),
                ),
                ins(c2, Side::Before, 1, (c2, c2 + 3), fr3_sp(0x55, "#define G 2")),
                ins(c2, Side::Before, 2, (c2, c2 + 3), fr3_sp(0x56, "#define H s")),
            ];
            let end2 = c2 + 5;
            let root2 = fr3_same(
                &format!("{name}-run"),
                pre2.as_bytes(),
                &run,
                &[fr3_nest(0, &[(c2, end2)]), fr3_nest(0, &[(0, end2), (c2, end2)])],
            );
            fr3_clang(&format!("{name}-run"), &[("a.cc", &root2)], &["-std=c++20"]);
        }
    }
}

/// FR3 SF-C (picked: an extra line ending, not a refusal): when the text of
/// the last insertion of a run, or of a lone one, ends in `\` (with or
/// without white space after it), a line ending follows it and a second
/// one closes the splice, so the bound token's line is not joined to it;
/// at the start of a line, after code, as an `after` insertion just before
/// a line ending (where the line ending is otherwise left out), LF and
/// CRLF, at the root and in copies, all identical.
#[test]
fn fr3_splice_after_last_insertion_is_closed() {
    for eol in ["\n", "\r\n"] {
        for tail in ["\\", "\\ ", "\\\t\x0c"] {
            let tag = format!("{}-{}", tail.len(), eol.len());
            // Lone, at the start of a line.
            let pre = format!("int b = 2;{eol}int c = b;{eol}int d = c + s;{eol}");
            let c = fr3_find(&pre, "int c");
            let lone = vec![ins(
                c,
                Side::Before,
                0,
                (c, c + 3),
                fr3_sp(0x61, &format!("int s = 1; // tail {tail}")),
            )];
            let hi = fr3_find(&pre, "int d");
            let root = fr3_same(
                &format!("last-lone-{tag}"),
                pre.as_bytes(),
                &lone,
                &[fr3_nest(0, &[(c, hi)]), fr3_nest(0, &[(0, hi), (c, hi)])],
            );
            fr3_clang(&format!("last-lone-{tag}"), &[("a.cc", &root)], &["-std=c++20"]);
            // The last of a run, after code.
            let pre = format!("int b = 2; int c = b;{eol}int d = c + s + t;{eol}");
            let c = fr3_find(&pre, "int c");
            let run = vec![
                ins(c, Side::Before, 0, (c, c + 3), fr3_sp(0x62, "int t = 0;")),
                ins(
                    c,
                    Side::Before,
                    1,
                    (c, c + 3),
                    fr3_sp(0x63, &format!("int s = 1; // tail {tail}")),
                ),
            ];
            let hi = fr3_find(&pre, "int d");
            let root = fr3_same(
                &format!("last-run-{tag}"),
                pre.as_bytes(),
                &run,
                &[fr3_nest(0, &[(c, hi)]), fr3_nest(0, &[(0, c + 3)])],
            );
            fr3_clang(&format!("last-run-{tag}"), &[("a.cc", &root)], &["-std=c++20"]);
            // An `after` insertion just before a line ending.
            let pre = format!("int b = 2;{eol}int c = b;{eol}int d = c + s;{eol}");
            let semi = fr3_find(&pre, ";");
            let after = vec![ins(
                semi + 1,
                Side::After,
                0,
                (semi, semi + 1),
                fr3_sp(0x64, &format!("int s = 1; // tail {tail}")),
            )];
            let root = fr3_same(
                &format!("last-after-{tag}"),
                pre.as_bytes(),
                &after,
                &[fr3_nest(0, &[(0, semi + 1)]), fr3_nest(0, &[(0, fr3_find(&pre, "int d"))])],
            );
            fr3_clang(&format!("last-after-{tag}"), &[("a.cc", &root)], &["-std=c++20"]);
        }
    }
}

/// FR3 SF-D: a copy keeps the root's order, `(at, side, rank)`, when two
/// insertions at different offsets bound to one token clamp to one offset
/// of the copy (the use after the definition). WP-390: #line fallback.
#[test]
fn fr3_copy_keeps_root_order_across_clamped_offsets() {
    for eol in ["\n", "\r\n"] {
        let pre = format!("  int b = 2;{eol}int c = s62 + b;{eol}");
        let inss = vec![
            ins(0, Side::Before, 1, (2, 5), fr3_sp(0x71, "#define G 1")),
            ins(2, Side::Before, 0, (2, 5), fr3_sp(0x72, "int s62 = G;")),
        ];
        let end = fr3_find(&pre, ";") + 1;
        let root = fr3_same(
            &format!("order-{}", eol.len()),
            pre.as_bytes(),
            &inss,
            &[fr3_nest(0, &[(2, end)]), fr3_nest(0, &[(1, end), (2, 5)]), fr3_nest(0, &[(2, 5)])],
        );
        assert_eq!(
            String::from_utf8(root.clone()).unwrap(),
            format!(
                "  #define G 1{eol}  int s62 = G;{eol}#line 1{eol}  int b = 2;{eol}int c = s62 + b;{eol}"
            )
        );
        fr3_clang(&format!("order-{}", eol.len()), &[("a.cc", &root)], &["-std=c++20"]);
    }
}

/// FR3 N-1: an `after` insertion at a copy's end, just before a line
/// ending, gets no extra blank line in the copy (the line ending after the
/// copy ends its line, as at the root); also at the end of a file.
/// WP-390: inline.
#[test]
fn fr3_after_at_copy_end_before_line_end_matches_root() {
    let pre = "  aa;\n  bb;\n";
    let inss = vec![ins(5, Side::After, 0, (4, 5), fr3_sp(0x81, "G1;"))];
    let root = fr3_same(
        "after-at-copy-hi",
        pre.as_bytes(),
        &inss,
        &[fr3_nest(0, &[(2, 5)]), fr3_nest(0, &[(0, 5), (2, 5)])],
    );
    assert_eq!(root, b"  aa; G1;\n  bb;\n");
    for pre in ["int b = 2;\n", "int b = 2;\r\n", "int b = 2;"] {
        let inss = vec![ins(10, Side::After, 0, (9, 10), fr3_sp(0x82, "int s5c = b;"))];
        let root = fr3_same(
            &format!("eof-{}", pre.len()),
            pre.as_bytes(),
            &inss,
            &[fr3_nest(0, &[(0, 10)]), fr3_nest(0, &[(4, 10)])],
        );
        fr3_clang(&format!("eof-{}", pre.len()), &[("a.cc", &root)], &["-std=c++20"]);
    }
}

/// FR3 N-2: white space placement is the root's when a copy that begins
/// with white space follows code, and when an insertion's offset lies in
/// the white space before the copy (the `[ \t]*` ending the line before an
/// insertion moves after it, wherever in that white space the insertion
/// lands). WP-390: inline (no white space moves).
#[test]
fn fr3_copy_starting_with_space_after_code_matches_root() {
    let pre = "  bb ) ;\n  cc;\n";
    let inss = vec![ins(5, Side::Before, 0, (5, 6), fr3_sp(0x91, "Q1z;"))];
    let root = fr3_same(
        "space-copy-after-code",
        pre.as_bytes(),
        &inss,
        &[fr3_nest(0, &[(4, 15), (4, 5)]), fr3_nest(0, &[(4, 8)]), fr3_nest(0, &[(5, 8)])],
    );
    assert_eq!(root, b"  bb Q1z; ) ;\n  cc;\n");
    // The offset before the white space, the copy after it.
    let pre = "int a = 1;  int b = a;\nint c = s + b;\n";
    let b = fr3_find(pre, "int b");
    let inss = vec![ins(10, Side::Before, 0, (b, b + 3), fr3_sp(0x92, "int s = 2;"))];
    let root = fr3_same(
        "at-before-copy-lo",
        pre.as_bytes(),
        &inss,
        &[fr3_nest(0, &[(b, b + 10)]), fr3_nest(0, &[(11, b + 10)])],
    );
    fr3_clang("at-before-copy-lo", &[("a.cc", &root)], &["-std=c++20"]);
}

/// FR3 variant: a splice inside a macro argument before the bound token;
/// the copies start at the splice's line ending.
#[test]
fn fr3_splice_in_macro_argument() {
    for eol in ["\n", "\r\n"] {
        let pre = format!(
            "#define ID(...) __VA_ARGS__{eol}constexpr int v = ID(1 + \\{eol}2);{eol}static_assert(v == 2, \"\");{eol}"
        );
        let two = fr3_find(&pre, "2);");
        let bs = fr3_find(&pre, "\\");
        let inss = vec![ins(two, Side::Before, 0, (two, two + 1), fr3_sp(0xa1, "3 -"))];
        let end = two + 2;
        let root = fr3_same(
            &format!("macro-arg-{}", eol.len()),
            pre.as_bytes(),
            &inss,
            &[
                fr3_nest(0, &[(bs + 1, end)]),
                fr3_nest(0, &[(bs + 1, end), (bs + 1, two + 1)]),
                fr3_nest(0, &[(fr3_find(&pre, "ID(1"), end), (bs + 1, two + 1)]),
            ],
        );
        fr3_clang(&format!("macro-arg-{}", eol.len()), &[("a.cc", &root)], &["-std=c++20"]);
    }
}

/// FR3 variant: a splice at the end of a header reached through
/// `#include`, with an `after` insertion at the header's end; the header's
/// own post-image and its copy into another file are the same text.
/// WP-390: #line fallback; the texts differ only in the `#line` number,
/// which counts the lines of the file it is in.
#[test]
fn fr3_splice_at_end_of_included_file() {
    for eol in ["\n", "\r\n"] {
        let h = format!("int a = 1;{eol}int b = a; \\{eol}");
        let main = format!("namespace n {{{eol}SLOT{eol}}}{eol}int d = n::c + n::b;{eol}");
        let semi = fr3_find(&h, "a;") + 1;
        let end = h.len() as u64;
        let slot = fr3_find(&main, "SLOT");
        let inss =
            vec![ins_in(0, end, Side::After, 0, (semi, semi + 1), fr3_sp(0xb1, "int c = b;"))];
        let files: &[(&[u8], &[u8])] =
            &[(b"/src/h.h", h.as_bytes()), (b"/src/main.cc", main.as_bytes())];
        let edits =
            vec![rep_in(1, slot, slot + 4, vec![Piece::Copy(Place { file: 0, lo: 0, hi: end })])];
        let (hpost, hspells) = fr3_image(files, edits.clone(), inss.clone(), 0).unwrap();
        let (mpost, mspells) = fr3_image(files, edits, inss, 1).unwrap();
        let hs = String::from_utf8(hpost.clone()).unwrap();
        assert_eq!(
            hs,
            format!("int a = 1;{eol}int b = a; \\{eol}{eol}int c = b;{eol}#line 3{eol}")
        );
        assert_eq!(
            String::from_utf8(mpost.clone()).unwrap(),
            format!(
                "namespace n {{{eol}{}{eol}}}{eol}int d = n::c + n::b;{eol}",
                hs.replace("#line 3", "#line 4")
            )
        );
        let shift = slot;
        assert_eq!(hspells.len(), 1);
        assert_eq!(mspells, vec![(hspells[0].0 + shift, hspells[0].1 + shift, hspells[0].2)]);
        texts_in("include-end", &hpost, &["int c = b;"]);
        fr3_clang(
            &format!("include-h-{}", eol.len()),
            &[
                ("a.cc", format!("#include \"h.h\"{eol}int d = c + b;{eol}").as_bytes()),
                ("h.h", &hpost),
            ],
            &["-std=c++20"],
        );
        fr3_clang(&format!("include-main-{}", eol.len()), &[("main.cc", &mpost)], &["-std=c++20"]);
    }
}

/// FR3 variant: `??/` then a line ending is a splice when trigraphs are on
/// (C++14 with `-trigraphs`; Kiln has the option), and only text when they
/// are off (C++17 and later); apply does not know which, so it closes the
/// line either way, and both readings put the insertion on a line of its
/// own. FR4: the splice is in macro arguments, not after a `//` comment: a
/// line a `//` comment continues by `??/` is comment text under trigraphs,
/// and an insertion bound to a token there is refused (it would make the
/// line code). WP-390: inline (the text joins the line after `??/` under
/// either reading, as its bound token does).
#[test]
fn fr3_trigraph_splice() {
    for eol in ["\n", "\r\n"] {
        let pre =
            format!("#define IGN(...) 0{eol}int b = IGN(1 ??/{eol}) + 2;{eol}int d = b;{eol}");
        let close = fr3_find(&pre, ") +");
        let hi = fr3_find(&pre, "int d");
        let q = fr3_find(&pre, "??/");
        let inss = vec![ins(close, Side::Before, 0, (close, close + 1), fr3_sp(0xc1, "int s;"))];
        let name = format!("trigraph-{}", eol.len());
        let root = fr3_same(
            &name,
            pre.as_bytes(),
            &inss,
            &[fr3_nest(0, &[(q + 3, hi)]), fr3_nest(0, &[(0, hi), (q + 3, hi)])],
        );
        assert_eq!(
            String::from_utf8_lossy(&root),
            format!(
                "#define IGN(...) 0{eol}int b = IGN(1 ??/{eol}int s; ) + 2;{eol}int d = b;{eol}"
            ),
            "{name}"
        );
        fr3_clang(&name, &[("a.cc", &root)], &["-std=c++14", "-trigraphs"]);
        fr3_clang(&name, &[("a.cc", &root)], &["-std=c++20"]);
        // The comment form: `int c` is comment text under trigraphs.
        let pre = format!("int b = 2;{eol}int a = 1; // c ??/{eol}int c = 3;{eol}");
        let c = fr3_find(&pre, "int c");
        let inss = vec![ins(c, Side::Before, 0, (c, c + 3), lit("int s;"))];
        let files: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
        match fr3_image(files, vec![], inss, 0) {
            Err(ApplyError::Invalid(m)) => assert!(m.contains("inside a comment"), "{m}"),
            other => panic!("{name}: comment form not refused: {other:?}"),
        }
    }
}

/// FR3 variant: a copy that starts in the middle of one CRLF (at its `\n`)
/// and ends in the middle of another (before its `\n`), with insertions
/// before the next line's token and after the last token.
#[test]
fn fr3_copy_cut_mid_crlf_at_both_ends() {
    let pre = "int a = 1; \\\r\nint b = 2;\r\nint c = G + b + t;\r\n";
    let tok = fr3_find(pre, "int b");
    let semi = fr3_find(pre, "2;") + 1;
    let lo = fr3_find(pre, "\\") + 2;
    let hi = semi + 2;
    // Fix round 12, SF-l1: an offset between the `\r` and the `\n` is
    // refused.
    let f: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
    let ie = ins(semi + 2, Side::After, 0, (semi, semi + 1), lit("int t = 0;"));
    fr9_refused("mid-crlf-at", f, vec![], vec![ie], &[FR12_CRLF]);
    {
        let at_after = semi + 1;
        let inss = vec![
            ins(tok, Side::Before, 0, (tok, tok + 3), fr3_sp(0xd1, "#define G 2")),
            ins(at_after, Side::After, 0, (semi, semi + 1), fr3_sp(0xd2, "int t = 0;")),
        ];
        let name = format!("mid-crlf-{at_after}");
        let root = fr3_same(
            &name,
            pre.as_bytes(),
            &inss,
            &[
                fr3_nest(0, &[(lo, hi)]),
                fr3_nest(0, &[(0, hi), (lo, hi)]),
                fr3_nest(0, &[(lo - 1, hi + 1), (lo, hi)]),
            ],
        );
        fr3_clang(&name, &[("a.cc", &root)], &["-std=c++20"]);
    }
}

/// FR3 variants: two runs meeting at one offset (an `after` insertion
/// ending a copy and a `before` one starting the next), and `before` and
/// `after` insertions at one offset at the root and in one copy.
#[test]
fn fr3_runs_meeting_at_one_offset() {
    for eol in ["\n", "\r\n"] {
        for gap in ["", " "] {
            let pre = format!("int a = 1;{gap}int b = 2;{eol}int c = s1 + s2 + b;{eol}");
            let m = fr3_find(&pre, "int b");
            let semi = fr3_find(&pre, ";");
            let at = semi + 1;
            let end = fr3_find(&pre, "2;") + 2;
            let inss = vec![
                ins(at, Side::After, 0, (semi, semi + 1), fr3_sp(0xe1, "int s1 = a;")),
                ins(at, Side::Before, 0, (m, m + 3), fr3_sp(0xe2, "int s2 = 3;")),
            ];
            let split = vec![rep(
                0,
                end,
                vec![
                    Piece::Copy(Place { file: 0, lo: 0, hi: at }),
                    Piece::Copy(Place { file: 0, lo: at, hi: end }),
                ],
            )];
            let name = format!("meet-{}-{}", gap.len(), eol.len());
            let root = fr3_same(
                &name,
                pre.as_bytes(),
                &inss,
                &[
                    split,
                    fr3_nest(0, &[(0, at), (at, end)]),
                    fr3_nest(0, &[(0, end)]),
                    fr3_nest(0, &[(0, end), (semi, m + 3)]),
                ],
            );
            fr3_clang(&name, &[("a.cc", &root)], &["-std=c++20"]);
        }
    }
}

/// FR3 variant: an insertion whose own bytes hold a splice in the middle
/// (a directive continued on a second line, and a declaration split by a
/// CRLF splice) is written as given, at the root and in copies.
#[test]
fn fr3_insertion_with_inner_splice() {
    for eol in ["\n", "\r\n"] {
        let pre = format!("int a = 1; \\{eol}int b = 2;{eol}int c = G + s + b;{eol}");
        let tok = fr3_find(&pre, "int b");
        let hi = fr3_find(&pre, "int c");
        let inss = vec![
            ins(tok, Side::Before, 0, (tok, tok + 3), fr3_sp(0xf1, "#define G \\\n  2")),
            ins(tok, Side::Before, 1, (tok, tok + 3), fr3_sp(0xf2, "int s = 1 + \\\r\n 1;")),
        ];
        let name = format!("inner-splice-{}", eol.len());
        let root = fr3_same(
            &name,
            pre.as_bytes(),
            &inss,
            &[fr3_nest(0, &[(tok - eol.len() as u64, hi)]), fr3_nest(0, &[(0, hi), (tok, hi)])],
        );
        fr3_clang(&name, &[("a.cc", &root)], &["-std=c++20"]);
    }
}

/// FR3 (SF-B in the directive check, the lone `\r`, and `??/`): a directive
/// continued by a spaced splice, by `\` and a lone `\r`, or by `??/` (under
/// trigraphs, which apply cannot rule out), and a directive after a lone
/// `\r`, are directives for the check: an insertion inside one, or with
/// one between it and its token, is refused.
#[test]
fn fr3_directive_continuations_refused() {
    let cases: &[(&str, &str, bool)] = &[
        ("spaced", "#define A 1 \\ \nint b = 2;\n", true),
        ("spaced-crlf", "#define A 1 \\\t\r\nint b = 2;\r\n", true),
        ("lone-cr-splice", "#define A 1 \\\rint b = 2;\n", true),
        ("trigraph", "#define A 1 ??/\nint b = 2;\n", true),
        ("after-lone-cr", "int a;\r#define A 1\nint b = 2;\n", false),
    ];
    for &(name, pre, inside) in cases {
        let tok = fr3_find(pre, "int b");
        let at = if inside { tok } else { 6 };
        let inss = vec![ins(at, Side::Before, 0, (tok, tok + 3), lit("int s;"))];
        let files: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
        match fr3_image(files, vec![], inss, 0) {
            Err(ApplyError::Invalid(m)) => assert!(m.contains("directive"), "{name}: {m}"),
            other => panic!("{name}: not refused: {other:?}"),
        }
    }
    // Controls: the same shapes with nothing continued are accepted.
    for pre in ["#define A 1\nint b = 2;\n", "#define A 1 ?? /\nint b = 2;\n"] {
        let tok = fr3_find(pre, "int b");
        let files: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
        fr3_image(files, vec![], vec![ins(tok, Side::Before, 0, (tok, tok + 3), lit("int s;"))], 0)
            .unwrap_or_else(|e| panic!("{pre:?}: {e:?}"));
    }
}

/// FR3 N-3: `Layout::landings` and `Layout::for_each_spelled` refuse a
/// layout with insertions, as the free `landings` does, and call nothing.
#[test]
fn fr3_layout_landings_refuse_insertions() {
    let pre = "int a;\nint b = foo(x);\n";
    let foo = fr3_find(pre, "foo");
    let (set, _, _) = make_set(
        b"/src/a.cc",
        pre.as_bytes(),
        vec![rep(foo, foo + 3, fr3_sp(1, "bar"))],
        vec![ins(0, Side::Before, 0, (0, 3), lit("g;"))],
    );
    let lay = layout(&set).unwrap();
    assert!(matches!(lay.landings(), Err(LayoutError::Invalid(m)) if m.contains("insertions")));
    let mut called = false;
    let r = lay.for_each_spelled(|_| called = true);
    assert!(matches!(r, Err(LayoutError::Invalid(m)) if m.contains("insertions")));
    assert!(!called);
    assert!(matches!(landings(&set), Err(LayoutError::Invalid(m)) if m.contains("insertions")));
    // Without insertions both answer.
    let (set, _, _) =
        make_set(b"/src/a.cc", pre.as_bytes(), vec![rep(foo, foo + 3, fr3_sp(1, "bar"))], vec![]);
    let lay = layout(&set).unwrap();
    assert_eq!(lay.landings().unwrap().spelled.len(), 1);
    let mut n = 0;
    lay.for_each_spelled(|_| n += 1).unwrap();
    assert_eq!(n, 1);
}

/// FR3 (the mutation sweep's C6'): white space that ends spelled text is
/// the spelled text, not white space that ends the line: it stays where it
/// is, before the run of insertions that follows it, and its obligation
/// covers exactly its bytes, at the root and in a copy. WP-390: #line
/// fallback.
#[test]
fn fr3_spelled_white_space_before_a_run_stays() {
    let pre = "int y = f(v);\n";
    let v = fr3_find(pre, "v)");
    let replace = rep(v, v + 1, fr3_sp(0x31, "w  "));
    let insertion = ins(v + 1, Side::Before, 0, (v + 1, v + 2), lit("/* I */"));
    let files: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
    let want = "int y = f(w  \n/* I */\n#line 1\n);\n";
    for (w, mut edits) in [vec![], fr3_nest(0, &[(0, v + 2)])].into_iter().enumerate() {
        edits.push(replace.clone());
        edits.sort_by_key(|e| (e.lo, std::cmp::Reverse(e.hi)));
        let (post, spells) = fr3_image(files, edits, vec![insertion.clone()], 0)
            .unwrap_or_else(|e| panic!("wrap {w}: {e:?}"));
        assert_eq!(String::from_utf8_lossy(&post), want, "wrap {w}");
        assert_eq!(spells.len(), 1, "wrap {w}");
        let (lo, hi, _) = spells[0];
        assert_eq!(&post[lo as usize..hi as usize], b"w  ", "wrap {w}");
    }
}

/// FR3 (the mutation sweep's R1): two runs that meet at one offset are one
/// run. Two copies meet right after code and right before a line ending;
/// the first carries an `after` insertion, the second a `before` one. As
/// at the root, the run ends the line, with no empty line after it.
/// WP-390: #line fallback (the `before` insertion is not at its token).
#[test]
fn fr3_runs_meeting_before_a_line_ending_are_one_run() {
    for eol in ["\n", "\r\n"] {
        let pre = format!("int a = 1;{eol}int b = 2;{eol}");
        let semi = fr3_find(&pre, ";");
        let at = semi + 1;
        let m = fr3_find(&pre, "int b");
        let end = pre.len() as u64;
        let inss = vec![
            ins(at, Side::After, 0, (semi, at), fr3_sp(0x41, "int s1 = a;")),
            ins(at, Side::Before, 0, (m, m + 3), fr3_sp(0x42, "int s2 = 3;")),
        ];
        let split = vec![rep(
            0,
            end,
            vec![
                Piece::Copy(Place { file: 0, lo: 0, hi: at }),
                Piece::Copy(Place { file: 0, lo: at, hi: end }),
            ],
        )];
        let name = format!("meet-eol-{}", eol.len());
        let root = fr3_same(
            &name,
            pre.as_bytes(),
            &inss,
            &[split, fr3_nest(0, &[(0, at), (at, end)]), fr3_nest(0, &[(0, end), (0, at)])],
        );
        let want =
            format!("int a = 1;{eol}int s1 = a;{eol}int s2 = 3;{eol}#line 2{eol}int b = 2;{eol}");
        assert_eq!(String::from_utf8_lossy(&root), want, "{name}");
        fr3_clang(&name, &[("a.cc", &root)], &["-std=c++20"]);
    }
}

/// FR3 (the mutation sweep's R2): a run at the very end of an insertion's
/// own text (a copy inside the insertion carries an `after` insertion to the
/// copy's end) follows code, and the insertion that holds it ends the line:
/// the run writes no line ending of its own, so no empty line follows.
/// WP-390: inline for the inner runs, #line fallback for the insertion
/// that holds one.
#[test]
fn fr3_run_at_the_end_of_an_insertion_ends_no_line_of_its_own() {
    for eol in ["\n", "\r\n"] {
        let pre = format!("int a;{eol}int b;{eol}");
        let semi = fr3_find(&pre, ";");
        let b = fr3_find(&pre, "int b");
        let inss = vec![
            ins(semi + 1, Side::After, 0, (semi, semi + 1), lit("int j;")),
            ins(
                b,
                Side::Before,
                0,
                (b, b + 3),
                vec![Piece::Copy(Place { file: 0, lo: 0, hi: semi + 1 })],
            ),
        ];
        let (post, _) = fr3_image(&[(b"/src/a.cc", pre.as_bytes())], vec![], inss, 0)
            .unwrap_or_else(|e| panic!("eol {}: {e:?}", eol.len()));
        let want = format!("int a; int j;{eol}int a; int j;{eol}#line 2{eol}int b;{eol}");
        assert_eq!(String::from_utf8_lossy(&post), want, "eol {}", eol.len());
    }
}

// ===================================================================
// WP-174 fix round 4: runs that meet keep the claims' order (MF-1), a
// copy clamps an insertion only across spaces and tabs (MF-2), every
// directive spelling (SF-1), no line start that makes a directive (N-2).
// ===================================================================

/// `clang++-19 -E <args>` of `src` (gate prerequisite, WP-240).
fn fr4_preprocess(name: &str, src: &[u8], args: &[&str]) -> (case_scratch::Scratch, String) {
    let scratch =
        case_scratch::Scratch::from_cargo_root(work_root::work_root_or, "wp174-fr4").unwrap();
    fr4_preprocess_in(scratch, name, src, args)
}

fn fr4_preprocess_in(
    scratch: case_scratch::Scratch,
    name: &str,
    src: &[u8],
    args: &[&str],
) -> (case_scratch::Scratch, String) {
    let dir = scratch.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.cc"), src).unwrap();
    let out = oracle::oracle()
        .compile()
        .args(["-E", "-P", "-Wno-trigraphs"])
        .args(args)
        .arg("a.cc")
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{name}: {CLANG} -E: {}", String::from_utf8_lossy(&out.stderr));
    (scratch, String::from_utf8(out.stdout).unwrap())
}

/// The helper's source remains available when an assertion in its caller fails.
#[test]
fn wp289_preprocessor_caller_failure_keeps_source() {
    const SOURCE: &[u8] = b"int evidence = 17;\n";
    let parent = case_scratch::Scratch::in_temp("wp289-preprocessor-retention").unwrap();
    let mut evidence = None;
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let scratch = case_scratch::Scratch::new(&parent, "wp174-fr4").unwrap();
        let (scratch, preprocessed) = fr4_preprocess_in(scratch, "caller", SOURCE, &["-std=c++20"]);
        evidence = Some(scratch.join("caller/a.cc"));
        assert!(preprocessed.contains("int evidence = 18;"), "caller proof assertion");
    }));
    let failure = failure.expect_err("the caller assertion must fail");
    assert_eq!(failure.downcast_ref::<&str>(), Some(&"caller proof assertion"));
    assert_eq!(
        std::fs::read(evidence.expect("the helper returned its source path")).unwrap(),
        SOURCE
    );
}

/// The set is refused, `Invalid` with a message holding `needle`.
fn fr4_refused(
    name: &str,
    files: &[(&[u8], &[u8])],
    edits: Vec<Edit>,
    inss: Vec<InsertEdit>,
    of: usize,
    needle: &str,
) {
    match fr3_image(files, edits, inss, of) {
        Err(ApplyError::Invalid(m)) => assert!(m.contains(needle), "{name}: {m}"),
        Ok((post, _)) => panic!("{name}: not refused: {:?}", String::from_utf8_lossy(&post)),
        Err(e) => panic!("{name}: refused otherwise: {e:?}"),
    }
}

const FR4_CLAMP: &str = "not only spaces and tabs outside comments and literals";
const FR4_TOKEN: &str = "a token lies between the insertion offset and its bound token";
const FR4_INSIDE: &str = "inside a comment, a literal or a token";
/// The cause of a run refused right after a leading `>` of a post-image
/// `>>`, `>=` or `>>=` (fix round 8, rule (A)).
const FR8_SPLIT: &str = "where a Kiln split is never honoured";
const FR4_LINE: &str = "would start a line with text that then begins a directive";

/// FR4 MF-1, the review's WA-1: a `before` insertion at 10 and an `after`
/// insertion at 11 in one gap, each copy edge between them. Every copy
/// writes the root's order (the `#define` first, as `(at, side, rank)`
/// orders them), and clang reads `G` as defined. WP-390: #line fallback.
#[test]
fn fr4_crossed_sides_across_a_copy_edge_keep_the_root_order() {
    let pre = "int x = 1; int y = 2;\n";
    let inss = vec![
        ins(10, Side::Before, 0, (11, 14), fr3_sp(0xd1, "#define G 1")),
        ins(11, Side::After, 0, (9, 10), fr3_sp(0xd2, "int g = G;")),
    ];
    let root = fr3_same(
        "wa1",
        pre.as_bytes(),
        &inss,
        &[
            fr3_nest(0, &[(0, 10)]),
            fr3_nest(0, &[(11, 21)]),
            fr3_nest(0, &[(0, 10), (10, 21)]),
            fr3_nest(0, &[(0, 11), (11, 21)]),
            fr3_nest(0, &[(0, 21), (0, 10)]),
            fr3_nest(0, &[(0, 21), (1, 10), (2, 10)]),
            fr3_nest(0, &[(0, 21), (11, 21)]),
            fr3_nest(0, &[(0, 22), (11, 21), (11, 14)]),
            fr3_nest(0, &[(0, 21), (0, 10), (11, 21)]),
        ],
    );
    assert_eq!(root, b"int x = 1;\n#define G 1\nint g = G;\n#line 1\n int y = 2;\n");
    fr3_clang("wa1", &[("a.cc", &root)], &["-std=c++20"]);
    let (_scratch, e) = fr4_preprocess("wa1", &root, &["-std=c++20"]);
    assert!(e.contains("int g = 1;"), "wa1: {e}");
}

/// FR4 MF-1 variants: three and four insertions with mixed sides meeting
/// across copy edges (one copy, two adjacent copies, nested at depth 2 and
/// 3), and `before`/`after` pairs at one offset and at adjacent offsets.
/// WP-390: #line fallback.
#[test]
fn fr4_runs_meeting_at_a_copy_edge_variants() {
    // Four insertions at 10, 11, 11, 12, in two spaces.
    let pre = "int x = 1;  int y = 2;\n";
    let inss = vec![
        ins(10, Side::Before, 0, (12, 15), fr3_sp(0xd3, "#define G 1")),
        ins(11, Side::After, 0, (9, 10), fr3_sp(0xd4, "int g = G;")),
        ins(11, Side::Before, 0, (12, 15), fr3_sp(0xd5, "int h = g;")),
        ins(12, Side::After, 0, (9, 10), fr3_sp(0xd6, "int k = h;")),
    ];
    let root = fr3_same(
        "mixed4",
        pre.as_bytes(),
        &inss,
        &[
            fr3_nest(0, &[(0, 10)]),
            fr3_nest(0, &[(12, 22)]),
            fr3_nest(0, &[(0, 10), (12, 22)]),
            fr3_nest(0, &[(0, 10), (10, 22)]),
            fr3_nest(0, &[(0, 11), (11, 22)]),
            fr3_nest(0, &[(0, 12), (12, 22)]),
            fr3_nest(0, &[(0, 22), (0, 10)]),
            fr3_nest(0, &[(0, 23), (1, 10), (2, 10)]),
            fr3_nest(0, &[(0, 23), (12, 22), (12, 15)]),
            fr3_nest(0, &[(0, 22), (0, 10), (12, 22)]),
        ],
    );
    assert_eq!(
        root,
        b"int x = 1;\n#define G 1\nint g = G;\nint h = g;\nint k = h;\n#line 1\n  int y = 2;\n"
    );
    fr3_clang("mixed4", &[("a.cc", &root)], &["-std=c++20"]);
    // Pairs: one offset (`after` orders first), and adjacent offsets.
    let pre = "int x = 1; int y = 2;\n";
    for (name, a_at, b_at) in [("pair-equal", 10, 10), ("pair-adjacent", 10, 11)] {
        let inss = vec![
            ins(a_at, Side::After, 0, (9, 10), fr3_sp(0xd7, "#define G 1")),
            ins(b_at, Side::Before, 0, (11, 14), fr3_sp(0xd8, "int g = G;")),
        ];
        let root = fr3_same(
            name,
            pre.as_bytes(),
            &inss,
            &[
                fr3_nest(0, &[(0, 10)]),
                fr3_nest(0, &[(11, 21)]),
                fr3_nest(0, &[(0, 10), (10, 21)]),
                fr3_nest(0, &[(0, 10), (11, 21)]),
                fr3_nest(0, &[(0, 11), (11, 21)]),
                fr3_nest(0, &[(0, 22), (1, 10), (2, 10)]),
            ],
        );
        assert_eq!(root, b"int x = 1;\n#define G 1\nint g = G;\n#line 1\n int y = 2;\n", "{name}");
        fr3_clang(name, &[("a.cc", &root)], &["-std=c++20"]);
    }
    // Same side, ranks: three `before` insertions split over two copies.
    let inss = vec![
        ins(10, Side::Before, 0, (11, 14), fr3_sp(0xd9, "#define G 1")),
        ins(10, Side::Before, 1, (11, 14), fr3_sp(0xda, "int g = G;")),
        ins(11, Side::Before, 0, (11, 14), fr3_sp(0xdb, "int h = g;")),
    ];
    let root = fr3_same(
        "ranks",
        pre.as_bytes(),
        &inss,
        &[
            fr3_nest(0, &[(11, 21)]),
            fr3_nest(0, &[(0, 10), (10, 21)]),
            fr3_nest(0, &[(0, 21), (11, 21)]),
        ],
    );
    assert_eq!(root, b"int x = 1;\n#define G 1\nint g = G;\nint h = g;\n#line 1\n int y = 2;\n");
}

/// FR4 MF-1 variant: include copies. A header's insertions carried by two
/// copies of it into another file meet across a space in that file and
/// keep the header's order. (FR5: insertions of two files meeting at one
/// place come from two source gaps, so the copies' order places them; the
/// FR4 refusal is gone, and the shape lands as the rearranged root does.)
/// WP-390: #line fallback.
#[test]
fn fr4_include_copies_keep_order_and_two_files_land_in_copy_order() {
    let h = "int x = 1; int y = 2;\n";
    let main = "namespace n {\nA B\n}\nint d = n::g + n::x + n::y;\n";
    let inss = vec![
        ins_in(0, 10, Side::Before, 0, (11, 14), fr3_sp(0xe1, "#define G 1")),
        ins_in(0, 11, Side::After, 0, (9, 10), fr3_sp(0xe2, "int g = G;")),
    ];
    let a = fr3_find(main, "A");
    let files: &[(&[u8], &[u8])] =
        &[(b"/src/h.h", h.as_bytes()), (b"/src/main.cc", main.as_bytes())];
    let edits = vec![
        rep_in(1, a, a + 1, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 10 })]),
        rep_in(1, a + 2, a + 3, vec![Piece::Copy(Place { file: 0, lo: 11, hi: 21 })]),
    ];
    let (hpost, _) = fr3_image(files, edits.clone(), inss.clone(), 0).unwrap();
    let (mpost, mspells) = fr3_image(files, edits, inss.clone(), 1).unwrap();
    assert_eq!(hpost, b"int x = 1;\n#define G 1\nint g = G;\n#line 1\n int y = 2;\n");
    assert_eq!(
        String::from_utf8_lossy(&mpost),
        "namespace n {\nint x = 1;\n#define G 1\nint g = G;\n#line 2\n int y = 2;\n}\nint d = n::g + n::x + n::y;\n"
    );
    assert_eq!(mspells.len(), 2);
    fr3_clang("include-two-copies", &[("main.cc", &mpost)], &["-std=c++20"]);
    // The whole header copied in one piece.
    let edits = vec![rep_in(1, a, a + 3, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 21 })])];
    let (mpost, _) = fr3_image(files, edits, inss, 1).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&mpost),
        "namespace n {\nint x = 1;\n#define G 1\nint g = G;\n#line 2\n int y = 2;\n}\nint d = n::g + n::x + n::y;\n"
    );
    // A header insertion carried to a copy's end meets the main file's own.
    let main = "SLOT int z;\n";
    let files: &[(&[u8], &[u8])] =
        &[(b"/src/h.h", h.as_bytes()), (b"/src/main.cc", main.as_bytes())];
    let inss = vec![
        ins_in(0, 11, Side::After, 0, (9, 10), lit("int g = 1;")),
        ins_in(1, 4, Side::Before, 0, (5, 8), lit("int w = 0;")),
    ];
    let two = fr5_oracle(
        "two-files",
        files,
        1,
        (0, 4),
        vec![Piece::Copy(Place { file: 0, lo: 0, hi: 10 })],
        &inss,
    );
    assert_eq!(
        String::from_utf8_lossy(&two),
        "int x = 1;\nint g = 1;\nint w = 0;\n#line 1\n int z;\n"
    );
    fr3_clang("two-files", &[("main.cc", &two)], &["-std=c++20"]);
}

/// `(name, pre, at, side, bound token, copy)` for the clamp cases.
type ClampCase<'s> = (&'s str, &'s str, u64, Side, (u64, u64), (u64, u64));

/// FR4 MF-2 (the review's WA-2 and WA-3, and the variants): a copy that
/// clamps an insertion across anything but spaces and tabs (a comment or
/// part of one, a line ending, a splice), at a copy's start and at its end,
/// is refused; the root alone is accepted. A token or a literal between an
/// offset and its bound token (a string, a character, a raw string, a
/// digraph, `x + y`), or an offset inside a comment or a literal, is
/// refused at the root (§4.2), and so through a copy. WP-390: #line
/// fallback in the control.
#[test]
fn fr4_clamp_gaps_and_insertion_gaps_refused() {
    let a: &[u8] = b"/src/a.cc";
    // (name, pre, at, side, bound token, copy): root accepted, copy refused.
    let clamp: &[ClampCase] = &[
        ("line-comment-cut", "int a; // note x\nint b;\n", 16, Side::After, (5, 6), (0, 10)),
        ("block-comment-cut-end", "int a; /* note */\nint b;\n", 17, Side::After, (5, 6), (0, 10)),
        (
            "block-comment-cut-start",
            "int a; /* note */ int b;\n",
            6,
            Side::Before,
            (18, 21),
            (12, 24),
        ),
        ("whole-block-comment-end", "int a; /* c */ int b;\n", 14, Side::After, (5, 6), (0, 6)),
        (
            "whole-block-comment-start",
            "int a; /* c */ int b;\n",
            6,
            Side::Before,
            (15, 18),
            (15, 21),
        ),
        ("line-comment-end", "int a; // c\nint b;\n", 11, Side::After, (5, 6), (0, 6)),
        ("line-ending-start", "int a;\nint b;\n", 6, Side::Before, (7, 10), (7, 13)),
        ("line-ending-end", "int a;\nint b;\n", 7, Side::After, (5, 6), (0, 6)),
        ("splice-start", "int a; \\\nint b;\n", 6, Side::Before, (9, 12), (9, 15)),
        ("splice-end", "int a; \\\nint b;\n", 9, Side::After, (5, 6), (0, 6)),
        ("trailing-ws-line-end", "int a;  \nint b;\n", 7, Side::Before, (9, 12), (9, 15)),
    ];
    for &(name, pre, at, side, tok, (lo, hi)) in clamp {
        let files: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
        let inss = vec![ins(at, side, 0, tok, lit("int g = 1;"))];
        let (root, _) = fr3_image(files, vec![], inss.clone(), 0)
            .unwrap_or_else(|e| panic!("{name}: root: {e:?}"));
        fr3_clang(name, &[("a.cc", &root)], &["-std=c++20"]);
        fr4_refused(name, files, fr3_nest(0, &[(lo, hi)]), inss.clone(), 0, FR4_CLAMP);
        fr4_refused(
            name,
            files,
            fr3_nest(0, &[(0, pre.len() as u64 - 1), (lo, hi)]),
            inss,
            0,
            FR4_CLAMP,
        );
    }
    // (name, pre, needle in pre at which the offset is, side, bound token needle, needle)
    let root: &[(&str, &str, &str, Side, &str, &str)] = &[
        ("x-plus-y", "int a = x + y;\n", "x +", Side::Before, "y;", FR4_TOKEN),
        ("string", "auto s = \"a\" ;\n", "\"a\"", Side::Before, ";", FR4_TOKEN),
        ("char", "auto c = 'a' ;\n", "'a'", Side::Before, ";", FR4_TOKEN),
        ("raw-string", "auto r = R\"x( )x\" ;\n", "R\"", Side::Before, ";", FR4_TOKEN),
        ("u8-raw-string", "auto r = u8R\"( )\" ;\n", "u8R", Side::Before, ";", FR4_TOKEN),
        ("digraph", "int v[] = <% 1 %> ;\n", "<%", Side::Before, "1", FR4_TOKEN),
        ("after-string", "auto s = \"a\" ;\n", "\" ;", Side::After, "=", FR4_TOKEN),
        ("in-string", "auto s = \"a b\" ;\n", " b\"", Side::After, "=", FR4_INSIDE),
        ("in-raw-string", "auto r = R\"( ) \" )\" ;\n", " \" )", Side::After, "=", FR4_INSIDE),
        ("in-block-comment", "int a; /* c */\n", " c */", Side::After, ";", FR4_INSIDE),
        ("in-line-comment", "int a; // c\nint b;\n", " c\n", Side::After, ";", FR4_INSIDE),
        ("in-token", "int abc;\n", "bc;", Side::Before, ";", FR4_INSIDE),
    ];
    for &(name, pre, at_n, side, tok_n, needle) in root {
        let files: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
        let at = fr3_find(pre, at_n);
        let t = fr3_find(pre, tok_n);
        let tok = (t, t + 1);
        let at = if side == Side::After && at_n.starts_with('"') { at + 1 } else { at };
        let inss = vec![ins(at, side, 0, tok, lit("int g = 1;"))];
        fr4_refused(name, files, vec![], inss.clone(), 0, needle);
        fr4_refused(name, files, fr3_nest(0, &[(t, t + 1)]), inss, 0, needle);
    }
    // Controls: only spaces and tabs between, root and copies identical.
    let pre = "int a;  \t int b;\n";
    let inss = vec![
        ins(7, Side::Before, 0, (10, 13), fr3_sp(0xe3, "int g = 1;")),
        ins(8, Side::After, 0, (5, 6), fr3_sp(0xe4, "int h = 2;")),
    ];
    let root = fr3_same(
        "blank-gap",
        pre.as_bytes(),
        &inss,
        &[fr3_nest(0, &[(10, 16)]), fr3_nest(0, &[(0, 6)]), fr3_nest(0, &[(0, 6), (10, 16)])],
    );
    assert_eq!(root, b"int a;\nint g = 1;\nint h = 2;\n#line 1\n  \t int b;\n");
}

/// FR4 SF-1 and SF-3: an insertion inside a directive spelled `??=` (read
/// with trigraphs on), `%:` (also through a splice and after white space),
/// or `%:%:` (taken as a directive: the wider reading) is refused; so is
/// one inside a directive that only the trigraphs-off reading sees (a
/// `// … ??/` comment ends before it with trigraphs off).
#[test]
fn fr4_directive_spellings_refused() {
    let cases: &[(&str, &str)] = &[
        ("trigraph", "??=define G 1\nint b = G;\n"),
        ("digraph", "%:define G 1\nint b = G;\n"),
        ("digraph-spaced", "  %: define G 1\nint b = G;\n"),
        ("digraph-splice", "%\\\n:define G 1\nint b = G;\n"),
        ("digraph-pair", "%:%:define G 1\nint b = G;\n"),
        ("trigraphs-off-only", "int a; // c ??/\n#define G 1\nint b = G;\n"),
    ];
    for &(name, pre) in cases {
        let one = fr3_find(pre, "1\n");
        let inss = vec![ins(one, Side::Before, 0, (one, one + 1), lit("+ 0"))];
        let files: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
        fr4_refused(name, files, vec![], inss.clone(), 0, "directive");
        fr4_refused(name, files, fr3_nest(0, &[(one, one + 1)]), inss, 0, "directive");
    }
    // clang reads `??=define` as a directive with trigraphs on, the `??/`
    // comment form as continued only with them on.
    let (_scratch, e) =
        fr4_preprocess("trigraph", cases[0].1.as_bytes(), &["-std=c++14", "-trigraphs"]);
    assert!(e.contains("int b = 1;"), "{e}");
    let (_scratch, e) = fr4_preprocess("trigraphs-off", cases[5].1.as_bytes(), &["-std=c++20"]);
    assert!(e.contains("int b = 1;"), "{e}");
    // Controls: no directive, accepted.
    for pre in ["int b = 1 % 2;\n", "int b = 1 ?: 2;\n"] {
        let one = fr3_find(pre, "2");
        let files: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
        fr3_image(files, vec![], vec![ins(one, Side::Before, 0, (one, one + 1), lit("0 +"))], 0)
            .unwrap_or_else(|e| panic!("{pre:?}: {e:?}"));
    }
}

/// FR4 N-2: a run that ends a line where the text after it begins a
/// directive (`#`, `%:` or `??=` in macro arguments or at file level, an
/// `import`, `export import`, `module` or `export module` line) would make
/// that text a directive; the set is refused, at the root and through
/// copies. An insertion inside an `import` line is inside a directive.
/// WP-390: inline. A run of plain text at its bound token no longer ends
/// a line: it is accepted, line-neutral, and the text after it stays
/// mid-line. A run that keeps its own lines (text that is not plain) is
/// still refused.
#[test]
fn fr4_text_after_a_run_would_begin_a_directive_refused() {
    let cases: &[(&str, &str, &str, u64)] = &[
        ("hash-arg", "#define IGN(...) 0\nint v = IGN(a # b);\n", "# b", 1),
        ("digraph-arg", "#define IGN(...) 0\nint v = IGN(a %: b);\n", "%: b", 2),
        ("trigraph-arg", "#define IGN(...) 0\nint v = IGN(a ??= b);\n", "??= b", 3),
        ("hash-file", "int a; # x\n", "# x", 1),
        ("import", "int a; import x;\n", "import", 6),
        ("import-header", "int a; import <x>;\n", "import", 6),
        ("import-partition", "int a; import :p;\n", "import", 6),
        ("export-import", "int a; export import x;\n", "export", 6),
        ("module", "int a; module;\n", "module", 6),
        ("export-module", "int a; export module m;\n", "export", 6),
    ];
    for &(name, pre, at_n, len) in cases {
        let t = fr3_find(pre, at_n);
        let files: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
        // The token before, one space before `t`.
        let prev = t - 2;
        // Either side, the text lands between the token before and `t`.
        let want = format!("{}int s = 0; {}", &pre[..t as usize], &pre[t as usize..]);
        for (side, at, tok) in
            [(Side::Before, t, (t, t + len)), (Side::After, t - 1, (prev, prev + 1))]
        {
            let inss = vec![ins(at, side, 0, tok, lit("int s = 0;"))];
            let label = format!("{name}-{side:?}");
            let whole = (0, pre.len() as u64 - 1);
            for edits in [vec![], fr3_nest(0, &[tok]), fr3_nest(0, &[whole, tok])] {
                let (post, _) = fr3_image(files, edits, inss.clone(), 0)
                    .unwrap_or_else(|e| panic!("{label}: {e:?}"));
                assert_eq!(String::from_utf8_lossy(&post), want, "{label}");
                fr4_mid_line(&label, &post, at_n);
            }
            let own = vec![ins(at, side, 0, tok, lit("/* s */"))];
            fr4_refused(&label, files, vec![], own.clone(), 0, FR4_LINE);
            fr4_refused(&label, files, fr3_nest(0, &[tok]), own.clone(), 0, FR4_LINE);
            fr4_refused(&label, files, fr3_nest(0, &[whole, tok]), own, 0, FR4_LINE);
        }
    }
    // Inside an `import` line: refused as inside a directive.
    let pre = "export module m;\nimport n;\nint z;\n";
    let n = fr3_find(pre, "n;");
    let files: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
    fr4_refused(
        "in-import",
        files,
        vec![],
        vec![ins(n, Side::Before, 0, (n, n + 1), lit("int s;"))],
        0,
        "directive",
    );
    // Controls: the text after the run begins no directive.
    for (name, pre, at_n, len, text) in [
        ("ctl-plus-arg", "#define IGN(...) 0\nint v = IGN(a + b);\n", "+ b", 1, "int s = 0;"),
        ("ctl-module-plus", "int module = 0; int v = module + 1;\n", "module +", 6, "0 +"),
        ("ctl-import-semi", "int import = 0; int v = import;\n", "import;", 6, "0 +"),
        ("ctl-exports", "int exports = 0; int v = exports;\n", "exports;", 7, "0 +"),
    ] {
        let t = fr3_find(pre, at_n);
        let files: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
        let inss = vec![ins(t, Side::Before, 0, (t, t + len), lit(text))];
        let (post, _) =
            fr3_image(files, vec![], inss, 0).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        fr3_clang(name, &[("a.cc", &post)], &["-std=c++20"]);
    }
}

/// WP-390: each occurrence of `text` in `post` has code before it on its
/// line (it begins no line, so no directive).
fn fr4_mid_line(name: &str, post: &[u8], text: &str) {
    let t = text.as_bytes();
    let hits: Vec<usize> = (0..post.len()).filter(|&i| post[i..].starts_with(t)).collect();
    assert!(!hits.is_empty(), "{name}: {text:?} not in {:?}", String::from_utf8_lossy(post));
    for i in hits {
        let start = post[..i].iter().rposition(|&b| b == b'\n' || b == b'\r').map_or(0, |j| j + 1);
        assert!(
            post[start..i].iter().any(|&b| !matches!(b, b' ' | b'\t' | 0x0b | 0x0c)),
            "{name}: {text:?} begins a line in {:?}",
            String::from_utf8_lossy(post)
        );
    }
}

/// FR4 SF-2: an offset inside the trailing `[ \t]` of a line, the copy edge
/// after it (or before it, for `after`): root and copies are identical.
/// WP-390: #line fallback (the trailing `[ \t]` moves after the `#line`).
#[test]
fn fr4_trailing_white_space_matches_root() {
    let pre = "int a;  \nint b;\n";
    let inss = vec![ins(7, Side::After, 0, (5, 6), fr3_sp(0xe5, "int g = 1;"))];
    let root = fr3_same(
        "trail-after",
        pre.as_bytes(),
        &inss,
        &[fr3_nest(0, &[(0, 6)]), fr3_nest(0, &[(0, 8)])],
    );
    assert_eq!(root, b"int a;\nint g = 1;\n#line 2  \nint b;\n");
    let inss = vec![ins(7, Side::Before, 0, (9, 12), fr3_sp(0xe6, "int g = 1;"))];
    let root = fr3_same(
        "trail-before",
        pre.as_bytes(),
        &inss,
        &[fr3_nest(0, &[(8, 15)]), fr3_nest(0, &[(0, 15), (8, 15)])],
    );
    assert_eq!(root, b"int a;\nint g = 1;\n#line 2  \nint b;\n");
}

/// FR4 SF-3 (the review's mutant D5): a directive only the trigraphs-off
/// reading sees (with trigraphs on, `??/` continues the `//` comment over
/// it); an insertion inside it is refused.
#[test]
fn directive_found_only_with_trigraphs_off() {
    let pre = b"int a; // c ??/\n#define G 1\nint b = G;\n";
    let files: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre)];
    let inss = vec![ins(26, Side::Before, 0, (26, 27), lit("+ 0"))];
    fr4_refused("trigraphs-off-only", files, vec![], inss, 0, "directive");
}

// ===================================================================
// WP-174 fix round 5: runs ordered by claim only within one source gap
// (MF-1), no run inside a directive, a comment or a literal of the
// post-image (MF-2), no bound-token edge inside a punctuator (SF-1), the
// N-2 check's survivors (SF-2), and the controls that pin them.
// ===================================================================

/// `Piece::Copy` of `[lo, hi)` of `file`.
fn fr5_cp(file: u64, lo: u64, hi: u64) -> Piece {
    Piece::Copy(Place { file, lo, hi })
}

/// `Piece::Literal`.
fn fr5_lit(s: &str) -> Piece {
    Piece::Literal(s.as_bytes().to_vec())
}

/// `s` without white space, for `-E` comparisons.
fn fr5_tokens(s: &str) -> String {
    s.split_whitespace().collect()
}

/// An insertion of the rearranged root: `(at', side, token', pieces,
/// order within one offset and side)`.
type Moved = (u64, Side, (u64, u64), Vec<Piece>, (usize, u64, u32));

/// The rearranged-root oracle. Replacing `[lo, hi)` of file `of` with
/// `pieces` (literals and copies) lands as the root does on the file
/// rewritten with the pieces' bytes, each copy's carried insertions (bound
/// token inside the copy) moved with it, their offsets clamped to the
/// copy's edges, and renumbered per offset and side in the copies' order;
/// the other insertions of `of` stay where they are. Both images, and
/// their obligations, are identical. Returns the image.
fn fr5_oracle(
    name: &str,
    files: &[(&[u8], &[u8])],
    of: usize,
    (lo, hi): (u64, u64),
    pieces: Vec<Piece>,
    inss: &[InsertEdit],
) -> Vec<u8> {
    let pre = files[of].1;
    let mut new = pre[..lo as usize].to_vec();
    let mut moved: Vec<Moved> = Vec::new();
    for (k, p) in pieces.iter().enumerate() {
        let o = new.len() as u64;
        match p {
            Piece::Literal(b) => new.extend_from_slice(b),
            Piece::Copy(c) => {
                new.extend_from_slice(&files[c.file as usize].1[c.lo as usize..c.hi as usize]);
                for ie in inss
                    .iter()
                    .filter(|ie| ie.file == c.file && c.lo <= ie.token.lo && ie.token.hi <= c.hi)
                {
                    let at = ie.at.clamp(c.lo, c.hi) - c.lo + o;
                    let tok = (ie.token.lo - c.lo + o, ie.token.hi - c.lo + o);
                    moved.push((at, ie.side, tok, ie.pieces.clone(), (1 + k, ie.at, ie.rank)));
                }
            }
            _ => panic!("{name}: the oracle takes literals and copies"),
        }
    }
    let grow = new.len() as i64 - hi as i64;
    new.extend_from_slice(&pre[hi as usize..]);
    let shift = |x: u64| if x <= lo { x } else { (x as i64 + grow) as u64 };
    for ie in inss.iter().filter(|ie| ie.file == of as u64) {
        if ie.token.hi <= lo || ie.token.lo >= hi {
            assert!(ie.at <= lo || ie.at >= hi, "{name}: an offset inside the replaced range");
            let key = (if ie.at <= lo { 0 } else { usize::MAX }, ie.at, ie.rank);
            let tok = (shift(ie.token.lo), shift(ie.token.hi));
            moved.push((shift(ie.at), ie.side, tok, ie.pieces.clone(), key));
        }
    }
    moved.sort_by_key(|m| (m.0, m.1, m.4));
    let mut root_ins = Vec::new();
    for (i, m) in moved.iter().enumerate() {
        let rank = moved[..i].iter().filter(|p| (p.0, p.1) == (m.0, m.1)).count() as u32;
        root_ins.push(ins(m.0, m.1, rank, m.2, m.3.clone()));
    }
    let path = files[of].0;
    let (root, root_spells) = fr3_image(&[(path, &new)], vec![], root_ins, 0)
        .unwrap_or_else(|e| panic!("{name}: rearranged root: {e:?}"));
    let (post, spells) =
        fr3_image(files, vec![rep_in(of as u64, lo, hi, pieces)], inss.to_vec(), of)
            .unwrap_or_else(|e| panic!("{name}: copies: {e:?}"));
    assert_eq!(
        String::from_utf8_lossy(&post),
        String::from_utf8_lossy(&root),
        "{name}: the copies differ from the rearranged root"
    );
    assert_eq!(spells, root_spells, "{name}: obligations");
    post
}

/// clang accepts `img` and `-E` of it holds `want` (tokens).
fn fr5_clang_e(name: &str, img: &[u8], args: &[&str], want: &str) {
    fr3_clang(name, &[("a.cc", img)], args);
    let (_scratch, e) = fr4_preprocess(name, img, args);
    assert!(fr5_tokens(&e).contains(&fr5_tokens(want)), "{name}: {want:?} not in {e:?}");
}

/// FR5 MF-1 (the review's WA-1): an exchange `M -` to `- M` puts the
/// `after` run of `-` before the `before` run of `M`. The two come from
/// two source gaps, so the copies' order places them, not the claim's:
/// `#undef M` then `#define M 1`, and `M` reads as `1`. The same with the
/// copies adjacent, and for order alone. Each lands as the rearranged root.
/// WP-390: #line fallback for the directives, inline for plain text.
#[test]
fn fr5_exchange_keeps_the_copies_order() {
    let pre = "int v = M -;\n";
    let f: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
    let inss = vec![
        ins(8, Side::Before, 0, (8, 9), lit("#define M 1")),
        ins(11, Side::After, 0, (10, 11), lit("#undef M")),
    ];
    let xchg = fr5_oracle(
        "xchg",
        f,
        0,
        (8, 11),
        vec![fr5_cp(0, 10, 11), fr5_lit(" "), fr5_cp(0, 8, 9)],
        &inss,
    );
    assert_eq!(xchg, b"int v = -\n#undef M\n#define M 1\n#line 1\n M;\n");
    fr5_clang_e("xchg", &xchg, &["-std=c++20"], "int v = - 1 ;");
    let adj =
        fr5_oracle("xchg-adjacent", f, 0, (8, 11), vec![fr5_cp(0, 10, 11), fr5_cp(0, 8, 9)], &inss);
    assert_eq!(adj, b"int v = -\n#undef M\n#define M 1\n#line 1\nM;\n");
    fr5_clang_e("xchg-adjacent", &adj, &["-std=c++20"], "int v = - 1 ;");
    let inss = vec![
        ins(8, Side::Before, 0, (8, 9), lit("int before_M;")),
        ins(11, Side::After, 0, (10, 11), lit("int after_minus;")),
    ];
    let order = fr5_oracle(
        "xchg-order",
        f,
        0,
        (8, 11),
        vec![fr5_cp(0, 10, 11), fr5_lit(" "), fr5_cp(0, 8, 9)],
        &inss,
    );
    assert_eq!(order, b"int v = - int after_minus; int before_M; M;\n");
}

/// FR5 MF-1 (the review's duplicate): `Z` to `G G`, each copy of `G`
/// carrying `#define G 1 +` before it and `#undef G` after it. The second
/// copy's `#define` follows the first's `#undef` (copy order, two source
/// gaps); `y` reads `1 + 1 + 0`. WP-390: #line fallback.
#[test]
fn fr5_duplicate_keeps_the_copies_order() {
    let pre = "int x = G 0;\nint y = Z 0;\n";
    let f: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
    let z = fr3_find(pre, "Z");
    let inss = vec![
        ins(8, Side::Before, 0, (8, 9), lit("#define G 1 +")),
        ins(9, Side::After, 0, (8, 9), lit("#undef G")),
    ];
    let dup = fr5_oracle(
        "dup",
        f,
        0,
        (z, z + 1),
        vec![fr5_cp(0, 8, 9), fr5_lit(" "), fr5_cp(0, 8, 9)],
        &inss,
    );
    assert_eq!(
        String::from_utf8_lossy(&dup),
        "int x =\n#define G 1 +\n#line 1\n G\n#undef G\n#line 1\n 0;\nint y =\n#define G 1 +\n\
         #line 2\n G\n#undef G\n#define G 1 +\n#line 2\n G\n#undef G\n#line 2\n 0;\n"
    );
    fr5_clang_e("dup", &dup, &["-std=c++20"], "int x = 1 + 0 ; int y = 1 + 1 + 0 ;");
}

/// FR5 MF-1 variants, each landing as the rearranged root and read by
/// clang: three copies rotated; an exchange whose copies carry insertions
/// on both sides; an exchange copied from a header; an exchange across
/// lines; a duplicate holding rank 0 and 1 insertions; and copies out of
/// order with a splice between, in a literal and in the source.
#[test]
fn fr5_rearrangement_variants() {
    let a: &[u8] = b"/src/a.cc";
    let both = |name: &str, at: u64, n: &str| {
        vec![
            ins(at, Side::Before, 0, (at, at + 1), lit(&format!("#define {name} {n} +"))),
            ins(at + 1, Side::After, 0, (at, at + 1), lit(&format!("#undef {name}"))),
        ]
    };
    // Three copies rotated: `A B C` to `B C A`.
    let pre = "int v = A B C 0;\n";
    let inss = [both("A", 8, "1"), both("B", 10, "2"), both("C", 12, "3")].concat();
    let img = fr5_oracle(
        "rotate3",
        &[(a, pre.as_bytes())],
        0,
        (8, 13),
        vec![fr5_cp(0, 10, 11), fr5_lit(" "), fr5_cp(0, 12, 13), fr5_lit(" "), fr5_cp(0, 8, 9)],
        &inss,
    );
    fr5_clang_e("rotate3", &img, &["-std=c++20"], "int v = 2 + 3 + 1 + 0 ;");
    // An exchange whose copies carry insertions on both sides, spaced and
    // adjacent.
    let pre = "int v = A B 0;\n";
    let inss = [both("A", 8, "1"), both("B", 10, "2")].concat();
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    let pieces = vec![fr5_cp(0, 10, 11), fr5_lit(" "), fr5_cp(0, 8, 9)];
    let img = fr5_oracle("xchg-both", f, 0, (8, 11), pieces, &inss);
    fr5_clang_e("xchg-both", &img, &["-std=c++20"], "int v = 2 + 1 + 0 ;");
    // Adjacent, `BA` is one identifier: the run between would cut it (the
    // rearranged root refuses the same insertions as inside a token).
    let pieces = vec![fr5_cp(0, 10, 11), fr5_cp(0, 8, 9)];
    fr4_refused("xchg-both-adjacent", f, vec![rep(8, 11, pieces)], inss.clone(), 0, FR5_CODE);
    // An exchange copied from a header into its includer.
    let h = "int v = A B 0;\n";
    let main = "int w = SLOT 0;\n";
    let files: &[(&[u8], &[u8])] =
        &[(b"/src/h.h", h.as_bytes()), (b"/src/main.cc", main.as_bytes())];
    let inss: Vec<InsertEdit> = [both("A", 8, "1"), both("B", 10, "2")]
        .concat()
        .into_iter()
        .map(|ie| InsertEdit { file: 0, ..ie })
        .collect();
    let img = fr5_oracle(
        "xchg-include",
        files,
        1,
        (8, 12),
        vec![fr5_cp(0, 10, 11), fr5_lit(" "), fr5_cp(0, 8, 9)],
        &inss,
    );
    fr5_clang_e("xchg-include", &img, &["-std=c++20"], "int w = 2 + 1 + 0 ;");
    // An exchange of two ranges on two lines.
    let pre = "int a = A 0;\nint b = B 0;\n";
    let b = fr3_find(pre, "B");
    let inss = [both("A", 8, "1"), both("B", b, "2")].concat();
    let img = fr5_oracle(
        "xchg-lines",
        &[(a, pre.as_bytes())],
        0,
        (8, b + 1),
        vec![fr5_cp(0, b, b + 1), fr5_lit(" 0;\nint b = "), fr5_cp(0, 8, 9)],
        &inss,
    );
    fr5_clang_e("xchg-lines", &img, &["-std=c++20"], "int a = 2 + 0 ; int b = 1 + 0 ;");
    // A duplicate of a range holding rank 0 and 1 `before` insertions: the
    // `#undef` (rank 0) before the `#define` (rank 1) in each copy.
    let pre = "int x = G 0;\nint y = Z 0;\n";
    let zed = fr3_find(pre, "Z");
    let inss = vec![
        ins(8, Side::Before, 0, (8, 9), lit("#undef G")),
        ins(8, Side::Before, 1, (8, 9), lit("#define G 1 +")),
        ins(9, Side::After, 0, (8, 9), lit("#undef G")),
    ];
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    let pieces = vec![fr5_cp(0, 8, 9), fr5_lit(" "), fr5_cp(0, 8, 9)];
    let img = fr5_oracle("dup-ranks", f, 0, (zed, zed + 1), pieces, &inss);
    fr5_clang_e("dup-ranks", &img, &["-std=c++20"], "int y = 1 + 1 + 0 ;");
    let pieces = vec![fr5_cp(0, 8, 9), fr5_cp(0, 8, 9)];
    fr4_refused("dup-ranks-adjacent", f, vec![rep(zed, zed + 1, pieces)], inss, 0, FR5_CODE);
    // Copies out of order with a splice between: in a literal, and in the
    // source.
    let pre = "int v = A B 0;\n";
    let inss = [both("A", 8, "1"), both("B", 10, "2")].concat();
    // The splice joins the first run's line ending to the second run's
    // `#define`: N-2 refuses, at the rearranged root and through copies.
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    let pieces = vec![fr5_cp(0, 10, 11), fr5_lit(" \\\n "), fr5_cp(0, 8, 9)];
    fr4_refused("xchg-splice-literal", f, vec![rep(8, 11, pieces)], inss, 0, FR4_LINE);
    let root = "int v = B \\\n A 0;\n";
    let moved = vec![
        ins(8, Side::Before, 0, (8, 9), lit("#define B 2 +")),
        ins(9, Side::After, 0, (8, 9), lit("#undef B")),
        ins(13, Side::Before, 0, (13, 14), lit("#define A 1 +")),
        ins(14, Side::After, 0, (13, 14), lit("#undef A")),
    ];
    fr4_refused("xchg-splice-literal-root", &[(a, root.as_bytes())], vec![], moved, 0, FR4_LINE);
    let pre = "int v = A \\\nB 0;\n";
    let b = fr3_find(pre, "B");
    let inss = [both("A", 8, "1"), both("B", b, "2")].concat();
    let img = fr5_oracle(
        "xchg-splice-source",
        &[(a, pre.as_bytes())],
        0,
        (8, b + 1),
        vec![fr5_cp(0, b, b + 1), fr5_lit(" "), fr5_cp(0, 8, 9)],
        &inss,
    );
    fr5_clang_e("xchg-splice-source", &img, &["-std=c++20"], "int v = 2 + 1 + 0 ;");
    // The source's splice copied between the exchanged copies.
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    let pieces = vec![fr5_cp(0, b, b + 1), fr5_cp(0, 9, b), fr5_cp(0, 8, 9)];
    fr4_refused("xchg-splice-copied", f, vec![rep(8, b + 1, pieces)], inss, 0, FR4_LINE);
}

/// The message of a run landing inside a directive of the post-image.
const FR5_DIR: &str = "would land inside a preprocessing directive of the post-image";
/// The message of a run landing inside a comment, a literal or a token.
const FR5_CODE: &str = "would land inside a comment, a literal or a token of the post-image";

/// FR5 MF-2 (the review's WA-2): a copy carries an insertion into a
/// directive (its line breaks would end it), a `//` comment or a string
/// literal of the post-image (its text would not be code): refused. And
/// the variants: `#if`, `#pragma`, `#error`, a directive continued over a
/// splice (also `??/`), a `??=` directive, a multi-line `/* */` (after
/// code and at a line start), raw strings with and without a delimiter,
/// `u8`, `L` and character literals, the end of a `//` line, a `//`
/// comment continued by `??/`, and a string only trigraphs make.
#[test]
fn fr5_runs_inside_a_directive_comment_or_literal_refused() {
    let a: &[u8] = b"/src/a.cc";
    // The review's four shapes.
    let pre = "int x = 1;\n#define M int y = 2;\nnamespace n { M }\n";
    let iy = fr3_find(pre, "int y");
    let end = fr3_find(pre, "2;") + 2;
    let b4 = vec![ins(0, Side::Before, 0, (0, 3), lit("static_assert(1);"))];
    let af = vec![ins(10, Side::After, 0, (9, 10), lit("int q = 0;"))];
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    fr3_image(f, vec![], b4.clone(), 0).unwrap();
    fr3_image(f, vec![], af.clone(), 0).unwrap();
    let into = vec![rep(iy, end, vec![fr5_cp(0, 0, 10)])];
    fr4_refused("ctx-dir-before", f, into.clone(), b4.clone(), 0, FR5_DIR);
    fr4_refused("ctx-dir-after", f, into, af, 0, FR5_DIR);
    let pre = "int x = 1;\nint y = 2;\n";
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    let iy = fr3_find(pre, "int y");
    let edit = rep(iy, iy + 10, vec![fr5_lit("int y = 2; // was: "), fr5_cp(0, 0, 10)]);
    fr4_refused("ctx-line-comment", f, vec![edit], b4.clone(), 0, FR5_CODE);
    let pre = "int x = 1;\nconst char* s = \"old\";\n";
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    let o = fr3_find(pre, "\"old\"");
    let edit = rep(o, o + 5, vec![fr5_lit("\""), fr5_cp(0, 0, 10), fr5_lit("\"")]);
    fr4_refused("ctx-string", f, vec![edit], b4, 0, FR5_CODE);
    // Variants: `X` carries `#define X x` before it.
    let x = vec![ins(4, Side::Before, 0, (4, 5), lit("#define X x"))];
    let cases: &[(&str, &str, &str, &[&str], &str)] = &[
        // (name, text after `int X = 1;\n`, replaced needle, pieces with
        // `@` for the copy of `X`, refusal)
        ("if", "#if 1\n#endif\n", "1\n#endif", &["@"], FR5_DIR),
        ("pragma", "#pragma P\n", "P\n", &["@"], FR5_DIR),
        ("error", "#if 0\n#error E\n#endif\n", "E\n", &["@"], FR5_DIR),
        ("define-splice", "#define M \\\n  1\n", "1\n", &["@"], FR5_DIR),
        ("define-trigraph-splice", "#define M ??/\n  1\n", "1\n", &["@"], FR5_DIR),
        ("trigraph-define", "??=define M 1\n", "1\n", &["@"], FR5_DIR),
        ("digraph-define", "%:define M 1\n", "1\n", &["@"], FR5_DIR),
        (
            "block-after-code",
            "int y = 2;\n",
            "int y = 2;",
            &["int y = 2; /* was ", "@", "\n */"],
            FR5_CODE,
        ),
        (
            "block-line-start",
            "int y = 2;\n",
            "int y = 2;",
            &["int y = 2; /* was\n", "@", " */"],
            FR5_CODE,
        ),
        ("raw", "const char* s = \"o\";\n", "\"o\"", &["R\"(", "@", ")\""], FR5_CODE),
        ("raw-delim", "const char* s = \"o\";\n", "\"o\"", &["R\"xy(", "@", ")xy\""], FR5_CODE),
        ("u8", "const char* s = \"o\";\n", "\"o\"", &["u8\"", "@", "\""], FR5_CODE),
        ("wide", "const wchar_t* s = L\"o\";\n", "L\"o\"", &["L\"", "@", "\""], FR5_CODE),
        ("char", "char c = 'o';\n", "'o'", &["'", "@", "'"], FR5_CODE),
        ("line-end", "int y = 2;\n", "int y = 2;", &["int y = 2; // was", "@"], FR5_CODE),
        (
            "line-trigraph",
            "int y = 2;\n",
            "int y = 2;",
            &["int y = 2; // was ??/\n", "@"],
            FR5_CODE,
        ),
        ("string-trigraph", "int y = 2;\n", "2", &["\"??/\" ", "@", " \"\""], FR5_CODE),
        ("join", "int y = 2;\n", "y", &["@", "@"], FR5_CODE),
    ];
    for &(name, tail, needle, pieces, why) in cases {
        let pre = format!("int X = 1;\n{tail}");
        let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
        fr3_image(f, vec![], x.clone(), 0).unwrap_or_else(|e| panic!("{name}: root: {e:?}"));
        let lo = fr3_find(&pre[11..], needle) + 11;
        let hi = lo + needle.len() as u64 - u64::from(needle.ends_with('\n'));
        let hi = if needle.contains("\n#endif") { lo + 1 } else { hi };
        let pieces: Vec<Piece> =
            pieces.iter().map(|&p| if p == "@" { fr5_cp(0, 4, 5) } else { fr5_lit(p) }).collect();
        fr4_refused(name, f, vec![rep(lo, hi, pieces)], x.clone(), 0, why);
    }
    // Controls: a line break between the `//` comment and the run, and a
    // run after a whole block comment, are accepted and read by clang.
    let pre = "int X = 1;\nint y = 2;\n";
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    let iy = fr3_find(pre, "int y");
    for (name, head, args) in [
        ("line-then-break", "int y = 2; // was\nint z = ", &["-std=c++20"][..]),
        (
            "line-trigraph-off",
            "int y = 2; // was ??/ x\nint z = ",
            &["-std=c++14", "-trigraphs"][..],
        ),
        ("block-closed", "int y = 2; /* was */ int z = ", &["-std=c++20"][..]),
    ] {
        let edit = rep(iy, iy + 10, vec![fr5_lit(head), fr5_cp(0, 4, 5), fr5_lit(";")]);
        let (img, _) =
            fr3_image(f, vec![edit], x.clone(), 0).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        fr5_clang_e(name, &img, args, "int z = x ;");
    }
}

/// FR5 MF-2 at the root: a run after a directive's last token, at the end
/// of its line, would be inside the directive: refused, as through a
/// copy. A run after a `//` comment's line (the line ending between) and
/// one after a token followed by a `//` comment are accepted. WP-390:
/// inline (still refused inside the directive).
#[test]
fn fr5_root_run_after_a_directive_line_refused() {
    let a: &[u8] = b"/src/a.cc";
    let pre = "#define M 1\nint b = M;\n";
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    let inss = vec![ins(11, Side::After, 0, (10, 11), lit("int s = 0;"))];
    fr4_refused("root-dir-after", f, vec![], inss, 0, FR5_DIR);
    let pre = "int a; // c\nint b;\n";
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    let inss = vec![
        ins(6, Side::After, 0, (5, 6), lit("int s = 0;")),
        ins(12, Side::Before, 0, (12, 15), lit("int t = 0;")),
    ];
    let (img, _) = fr3_image(f, vec![], inss, 0).unwrap();
    assert_eq!(img, b"int a; int s = 0; // c\nint t = 0; int b;\n");
    fr3_clang("root-comment-lines", &[("a.cc", &img)], &["-std=c++20"]);
}

/// FR5 SF-1: a bound token's edge inside a punctuator ([lex.operators],
/// read maximally, through a splice and as trigraphs) cuts the
/// punctuator: refused at every inner offset, `before` and `after`, at the
/// root and through an identity copy; so is an edge inside an alternative
/// token or a UCN. The review's cases by name. A cut right after a leading
/// `>` (`>>`, `>=`, `>>=`, where Kiln splits one closing a template) passes
/// the source check, and the run there is refused by the post-image's
/// (fix round 8: a split is never honoured), with its own cause.
#[test]
fn fr5_bound_token_edge_inside_a_punctuator_refused() {
    let a: &[u8] = b"/src/a.cc";
    let puncts = [
        "%:%:", "...", "<=>", "->*", "<<=", ">>=", "::", ".*", "->", "++", "--", "<<", ">>", "<=",
        ">=", "==", "!=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=", "##", "<:",
        ":>", "<%", "%>", "%:", "and", "or", "xor", "not", "bitand", "bitor", "compl", "and_eq",
        "or_eq", "xor_eq", "not_eq", "<\\\n=", "-\\\n>", "??=??=", "??!??!", "??'=", "??-",
    ];
    let mut cuts = 0;
    for p in puncts {
        let pre = format!("int v = a {p} b;\n");
        let s = 10u64;
        let len = p.len() as u64;
        let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
        for k in 1..len {
            let split = p.as_bytes()[..k as usize].iter().all(|&c| c == b'>');
            for (side, tok) in [(Side::After, (s, s + k)), (Side::Before, (s + k, s + len))] {
                let name = format!("{p:?}-{k}-{side:?}");
                let inss = vec![ins(s + k, side, 0, tok, lit("int s = 0;"))];
                for edits in [vec![], fr3_nest(0, &[(0, pre.len() as u64 - 1)])] {
                    if split {
                        fr4_refused(&name, f, edits, inss.clone(), 0, FR8_SPLIT);
                    } else {
                        fr4_refused(&name, f, edits, inss.clone(), 0, FR4_INSIDE);
                        cuts += 1;
                    }
                }
            }
        }
    }
    assert!(cuts > 200, "{cuts}");
    // The review's cases.
    let cases: &[(&str, &str, &str, u64, Side, u64)] = &[
        ("le-after-first", "bool v = 1 <= 2;\n", "<=", 1, Side::After, 1),
        ("spaceship", "auto v = 1 <=> 2;\n", "<=>", 2, Side::After, 2),
        (
            "arrowstar",
            "struct S { int m; }; int S::*pm = &S::m; S s; S* ps = &s; int v = ps->*pm;\n",
            "->*",
            2,
            Side::After,
            2,
        ),
        ("ellipsis", "void f(int, ...);\n", "...", 1, Side::After, 1),
        ("digraph-cut", "int v[] = <% 1 %>;\n", "<%", 1, Side::After, 1),
        (
            "ucn-inside",
            "int caf\\u00e9 = 1; int w = caf\\u00e9;\n",
            "\\u00e9 = 1",
            1,
            Side::After,
            1,
        ),
        ("ucn-upper", "int caf\\U000000e9 = 1;\n", "\\U", 1, Side::After, 1),
    ];
    for &(name, pre, needle, len, side, rel) in cases {
        let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
        let t = fr3_find(pre, needle);
        let inss = vec![ins(t + rel, side, 0, (t, t + len), lit("/*INS*/"))];
        fr4_refused(name, f, vec![], inss, 0, FR4_INSIDE);
    }
    // An offset inside a UCN identifier, bound to the next token.
    let pre = "int caf\\u00e9 = 1;\n";
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    let eq = fr3_find(pre, "=");
    for n in ["\\u", "u00", "e9"] {
        let at = fr3_find(pre, n);
        let inss = vec![ins(at, Side::Before, 0, (eq, eq + 1), lit("/*INS*/"))];
        fr4_refused(&format!("ucn-at-{n}"), f, vec![], inss, 0, FR4_INSIDE);
    }
    // Kiln's split of `>>` closing two templates: accepted by the source
    // check, refused by the post-image's (fix round 8; FR5 to FR7
    // accepted it), at the root and through copies.
    let pre = "template <class T> struct A {};\nA<A<int>> x;\n";
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    let g = fr3_find(pre, ">> x");
    for (side, at, tok) in [(Side::After, g + 1, (g, g + 1)), (Side::Before, g + 1, (g + 1, g + 2))]
    {
        let inss = vec![ins(at, side, 0, tok, lit("#define Q 1"))];
        for edits in
            [vec![], fr3_nest(0, &[(0, pre.len() as u64 - 1)]), fr3_nest(0, &[(g - 5, g + 2)])]
        {
            fr4_refused(&format!("kiln-split-{side:?}"), f, edits, inss.clone(), 0, FR8_SPLIT);
        }
    }
}

/// FR5 SF-2 (the review's survivors E3, E5, E6): a run after `a` in
/// `IGN(a /\⏎* c */ # b)` and `IGN(a /* c */ # b)` (also `before` at the
/// comment) would start a line whose text begins a directive: refused.
/// Three line-start shapes stay accepted: `before` a directive's `#` at a
/// line start, and `after ;` with the offset at the next line's start
/// before `#define` and before `#include`. WP-390: inline for `after a`
/// (the `#` stays mid-line; a run of its own lines is still refused), and
/// #line fallback for the line-start shapes (a run before a directive's
/// `#` must keep its own line: written inline, the directive is lost).
#[test]
fn fr5_comment_before_a_hash_and_line_start_shapes() {
    let a: &[u8] = b"/src/a.cc";
    for (name, pre) in [
        ("e3-spliced-opener", "#define IGN(...) 0\nint v = IGN(a /\\\n* c */ # b);\n"),
        ("e6-comment-then-hash", "#define IGN(...) 0\nint v = IGN(a /* c */ # b);\n"),
    ] {
        let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
        let x = fr3_find(pre, "a /");
        let h = fr3_find(pre, "# b");
        // WP-390: inline, at its bound token `a`: the `#` stays mid-line.
        let after = vec![ins(x + 1, Side::After, 0, (x, x + 1), lit("int s = 0;"))];
        let want = format!("{}int s = 0; {}", &pre[..x as usize + 2], &pre[x as usize + 2..]);
        for edits in [vec![], fr3_nest(0, &[(x, x + 1)])] {
            let (post, _) =
                fr3_image(f, edits, after.clone(), 0).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert_eq!(String::from_utf8_lossy(&post), want, "{name}");
            fr4_mid_line(name, &post, "# b");
        }
        // A run that keeps its own lines is still refused.
        let after = vec![ins(x + 1, Side::After, 0, (x, x + 1), lit("/* s */"))];
        fr4_refused(name, f, vec![], after.clone(), 0, FR4_LINE);
        fr4_refused(name, f, fr3_nest(0, &[(x, x + 1)]), after, 0, FR4_LINE);
        let before = vec![ins(x + 2, Side::Before, 0, (h, h + 1), lit("int s = 0;"))];
        fr4_refused(name, f, vec![], before, 0, FR4_LINE);
    }
    let cases: &[(&str, &str, bool)] = &[
        ("e5-before-hash", "int a;\n#define G 1\nint b = G;\n", false),
        ("e5-after-before-define", "int a;\n#define G 1\nint b = G;\n", true),
        ("e5-after-before-include", "int a;\n#include \"h.h\"\nint b = G;\n", true),
    ];
    for &(name, pre, after) in cases {
        let h = fr3_find(pre, "#");
        let ie = if after {
            ins(h, Side::After, 0, (5, 6), fr3_sp(0xf1, "int s = 0;"))
        } else {
            ins(h, Side::Before, 0, (h, h + 1), fr3_sp(0xf1, "int s = 0;"))
        };
        let root = fr3_same(
            name,
            pre.as_bytes(),
            &[ie],
            &[fr3_nest(0, &[(0, pre.len() as u64 - 1)]), fr3_nest(0, &[(0, 7)])],
        );
        assert_eq!(
            String::from_utf8_lossy(&root),
            pre.replacen('#', "int s = 0;\n#line 2\n#", 1),
            "{name}"
        );
        fr3_clang(name, &[("a.cc", &root), ("h.h", b"#define G 1\n")], &["-std=c++20"]);
    }
}

/// FR5 N-2 (the review's E1): two runs on either side of a splice keep the
/// splice's line where the source has it (an empty line after it, the
/// second run's own line), at the root and through copies. WP-390: #line
/// fallback for the first run, the second inline after the splice.
#[test]
fn fr5_runs_either_side_of_a_splice_root_bytes() {
    let pre = "int x = 1;\\\nint y = 2;\n";
    let inss = vec![
        ins(10, Side::After, 0, (9, 10), fr3_sp(0xf2, "#define G 1")),
        ins(12, Side::Before, 0, (12, 15), fr3_sp(0xf3, "int g = G;")),
    ];
    let root = fr3_same(
        "splice-between",
        pre.as_bytes(),
        &inss,
        &[fr3_nest(0, &[(0, 10)]), fr3_nest(0, &[(12, 22)]), fr3_nest(0, &[(0, 22), (0, 10)])],
    );
    assert_eq!(
        String::from_utf8_lossy(&root),
        "int x = 1;\n#define G 1\n#line 1\n\\\nint g = G; int y = 2;\n"
    );
    fr3_clang("splice-between", &[("a.cc", &root)], &["-std=c++20"]);
}

/// FR5 MF-2 (found by the differential): two `after` insertions bound to a
/// literal, one at its end and one two spaces on, and a `before` there:
/// the runs meet, and the second's bound token still ends at the literal's
/// end (a run between holds none of the file's text). Accepted, at the
/// root and through copies; the context check knows where each bound
/// token is. WP-390: #line fallback.
#[test]
fn fr5_after_insertions_bound_across_a_run_meet() {
    let pre = "const char* s = \"a\"  ;\n";
    let (l, h) = (fr3_find(pre, "\""), fr3_find(pre, "  ;"));
    let semi = h + 2;
    let inss = vec![
        ins(h, Side::After, 0, (l, h), fr3_sp(0xf4, "#define P1 1")),
        ins(semi, Side::After, 0, (l, h), fr3_sp(0xf5, "#define P2 2")),
        ins(semi, Side::Before, 0, (semi, semi + 1), fr3_sp(0xf6, "#define P3 3")),
    ];
    let root = fr3_same(
        "after-across-a-run",
        pre.as_bytes(),
        &inss,
        &[fr3_nest(0, &[(0, h)]), fr3_nest(0, &[(0, semi + 1)]), fr3_nest(0, &[(l, h)])],
    );
    assert_eq!(
        String::from_utf8_lossy(&root),
        "const char* s = \"a\"\n#define P1 1\n#define P2 2\n#define P3 3\n#line 1\n  ;\n"
    );
    fr3_clang("after-across-a-run", &[("a.cc", &root)], &["-std=c++20"]);
}

/// FR5 MF-2 (found by the differential, case c02004): an `after` insertion
/// bound to `;`, its offset past the line comment after it, with that
/// comment (and the text before it) copied to itself. The context check
/// knows where the bound token is across the copies (they are measured by
/// what they write), so the run after the comment is not refused: each
/// lands as the root does. WP-390: #line fallback.
#[test]
fn fr5_after_anchor_known_across_a_copy() {
    let pre = "int v = 2; // cm\nint w;\n";
    let semi = fr3_find(pre, ";");
    let at = fr3_find(pre, "\n");
    let inss = vec![ins(at, Side::After, 0, (semi, semi + 1), lit("int s4 = 4;"))];
    let root = fr3_same(
        "anchor-across-a-copy",
        pre.as_bytes(),
        &inss,
        &[
            fr3_nest(0, &[(semi + 1, at)]),
            fr3_nest(0, &[(0, semi), (semi + 1, at)]),
            fr3_nest(0, &[(semi + 1, semi + 2), (semi + 2, at)]),
            // The file's own text between the copy and the run.
            fr3_nest(0, &[(semi + 1, semi + 2)]),
        ],
    );
    assert_eq!(String::from_utf8_lossy(&root), "int v = 2; // cm\nint s4 = 4;\n#line 2\nint w;\n");
    fr3_clang("anchor-across-a-copy", &[("a.cc", &root)], &["-std=c++20"]);
}

/// FR5 SF-1, the far edge: the bound token's end away from the run (its
/// start for `after`, its end for `before`) inside a punctuator, read
/// maximally, through a splice and as trigraphs, is refused at every inner
/// offset, at the root and through an identity copy. Under the
/// trigraphs-off reading `??=??=` and `??!??!` are single characters, so
/// only the trigraphs-on reading refuses those. And an identifier that
/// starts with a UCN, cut inside it.
#[test]
fn fr5_bound_token_far_edge_inside_a_punctuator_refused() {
    let a: &[u8] = b"/src/a.cc";
    let mut cuts = 0;
    for p in ["<=>", "->*", "<<=", "...", "%:%:", "<\\\n=", "??=??=", "??!??!"] {
        let pre = format!("int v = a {p} b;\n");
        let (s, len) = (10u64, p.len() as u64);
        let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
        for k in 1..len {
            for (side, at, tok) in
                [(Side::After, s + len, (s + k, s + len)), (Side::Before, s, (s, s + k))]
            {
                let name = format!("far-{p:?}-{k}-{side:?}");
                let inss = vec![ins(at, side, 0, tok, lit("int s = 0;"))];
                for edits in [vec![], fr3_nest(0, &[(0, pre.len() as u64 - 1)])] {
                    fr4_refused(&name, f, edits, inss.clone(), 0, FR4_INSIDE);
                    cuts += 1;
                }
            }
        }
    }
    assert_eq!(cuts, 4 * (2 + 2 + 2 + 2 + 3 + 3 + 5 + 5));
    // An identifier that starts with a UCN, cut after its `\`, both sides.
    let pre = "int \\u00e9t = 1;\n";
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    let t = fr3_find(pre, "\\u");
    let end = fr3_find(pre, " = ");
    for (side, at, tok) in [(Side::After, t + 1, (t, t + 1)), (Side::Before, t + 1, (t + 1, end))] {
        let inss = vec![ins(at, side, 0, tok, lit("/*INS*/"))];
        fr4_refused(&format!("ucn-start-{side:?}"), f, vec![], inss, 0, FR4_INSIDE);
    }
}

/// The post-image context check's refusal of a run inside an element.
const FR6_POST: &str = "inside a comment, a literal or a token of the post-image";

/// `Piece::Spelled` keyed by `k`.
fn fr6_sp(k: u8, s: &str) -> Piece {
    Piece::Spelled { key: d(k), text: s.as_bytes().to_vec() }
}

/// A punctuator formed by an edit: its name, the source ranges of its
/// left and right halves (apart), and where the source has the whole
/// punctuator: its start and the cut.
type Fr6Shape<'s> = (&'s str, (u64, u64), (u64, u64), (u64, u64));

/// FR6 WA-1 (the re-check's WA-1, and the variants): Kiln splits a `>>`,
/// `>=` or `>>=` it reads in a source text, so a run is allowed after a
/// punctuator's leading `>` only when the punctuator's bytes were written
/// from one contiguous source text: one piece, its bytes in order. When
/// the edit forms the punctuator (a literal, a copy or spelled text on
/// either side of the cut, two copies, adjacent in the source or not, a
/// nested copy), the run would split a token no source has split, and the
/// set is refused: `>>`, `>=` and `>>=` (cut after either `>`), `before`
/// and `after` wherever a run can land at the cut. Fix round 8: refused
/// with the split's own cause, as every run there is.
#[test]
fn fr6_greater_formed_by_the_edit_refused() {
    let path: &[u8] = b"/src/a.cc";
    let pre = "bool c = 3 > 2;\nbool d = 4 > 1;\nint e = 5;\nbool f = 6 >= 2;\n\
               int s = 8 >> 1;\nint t = 9;\nvoid g() { t >>= 1; }\nint v = 8 Q 1;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let at = |n: &str| fr3_find(pre, n);
    let (gt1, gt2, eq, ge) = (at("> 2"), at("> 1;"), at("= 5"), at(">= 2"));
    let (shr, sha, q) = (at(">> 1"), at(">>= 1"), at("Q"));
    let shapes: &[Fr6Shape] = &[
        (">>", (gt1, gt1 + 1), (gt2, gt2 + 1), (shr, shr + 1)),
        (">=", (gt1, gt1 + 1), (eq, eq + 1), (ge, ge + 1)),
        (">>= at 1", (gt1, gt1 + 1), (ge, ge + 2), (sha, sha + 1)),
        (">>= at 2", (shr, shr + 2), (eq, eq + 1), (sha, sha + 2)),
    ];
    let bytes = |r: (u64, u64)| pre[r.0 as usize..r.1 as usize].to_string();
    let mut refused = 0;
    for &(p, l, r, (s_lo, cut)) in shapes {
        let s_hi = s_lo + p.split(' ').next().unwrap().len() as u64;
        let (lb, rb) = (bytes(l), bytes(r));
        assert_eq!(format!("{lb}{rb}"), p.split(' ').next().unwrap(), "{p}");
        let before = |r: (u64, u64)| ins(r.0, Side::Before, 0, r, lit("/*INS*/"));
        let after = |l: (u64, u64)| ins(l.1, Side::After, 0, l, lit("/*INS*/"));
        let cp = |r: (u64, u64)| fr5_cp(0, r.0, r.1);
        let (la, ra) = ((s_lo, cut), (cut, s_hi));
        // (name, Q's pieces, other edits, the insertion)
        let cases: Vec<(&str, Vec<Piece>, Vec<Edit>, InsertEdit)> = vec![
            ("literal+copy, before", vec![fr5_lit(&lb), cp(r)], vec![], before(r)),
            ("copy+literal, after", vec![cp(l), fr5_lit(&rb)], vec![], after(l)),
            ("copy+copy, before", vec![cp(l), cp(r)], vec![], before(r)),
            ("copy+copy, after", vec![cp(l), cp(r)], vec![], after(l)),
            ("adjacent copies, before", vec![cp(la), cp(ra)], vec![], before(ra)),
            ("adjacent copies, after", vec![cp(la), cp(ra)], vec![], after(la)),
            ("nested copy, before", vec![fr5_lit(&lb), cp(r)], fr3_nest(0, &[r]), before(r)),
            ("nested copy, after", vec![cp(l), fr5_lit(&rb)], fr3_nest(0, &[l]), after(l)),
            ("spelled+copy, before", vec![fr6_sp(0xc1, &lb), cp(r)], vec![], before(r)),
            ("copy+spelled, after", vec![cp(l), fr6_sp(0xc1, &rb)], vec![], after(l)),
        ];
        for (name, pieces, mut edits, ie) in cases {
            // Without the run the set builds, and writes the punctuator.
            let mut plain = edits.clone();
            plain.push(rep(q, q + 1, pieces.clone()));
            let (img, _) = fr3_image(f, plain, vec![], 0).unwrap();
            let want = format!("int v = 8 {} 1;\n", p.split(' ').next().unwrap());
            assert!(String::from_utf8_lossy(&img).ends_with(&want), "{p} {name}");
            edits.push(rep(q, q + 1, pieces));
            fr4_refused(&format!("{p} {name}"), f, edits, vec![ie], 0, FR8_SPLIT);
            refused += 1;
        }
    }
    assert_eq!(refused, 40);
    // The re-check's repro, by its bytes.
    let pre = "bool c = 3 > 2;\nint v = 8 Q 1;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let (gt, q) = (fr3_find(pre, ">"), fr3_find(pre, "Q"));
    let gg = vec![rep(q, q + 1, vec![fr5_lit(">"), fr5_cp(0, gt, gt + 1)])];
    let b4 = vec![ins(gt, Side::Before, 0, (gt, gt + 1), lit("/*INS*/"))];
    fr4_refused("recheck-gg", f, gg, b4, 0, FR8_SPLIT);
    let ge = vec![rep(q, q + 1, vec![fr5_cp(0, gt, gt + 1), fr5_lit("=")])];
    let af = vec![ins(gt + 1, Side::After, 0, (gt, gt + 1), lit("/*INS*/"))];
    fr4_refused("recheck-ge", f, ge, af, 0, FR8_SPLIT);
    // One piece, its bytes apart: a deletion joins `>` and `>` (or `=`)
    // of the file's own text, with the run at the join, at the root and
    // through an identity copy of the line.
    for (name, pre) in [("del-gg", "int v = 8 > X > 1;\n"), ("del-ge", "bool v = 8 > X = 1;\n")] {
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let g = fr3_find(pre, "> X");
        let h = fr3_find(pre, "X ") + 2;
        let del = rep(g + 1, h, vec![]);
        let (img, _) = fr3_image(f, vec![del.clone()], vec![], 0).unwrap();
        assert!(String::from_utf8_lossy(&img).contains("8 >"), "{name}");
        let line = (0, pre.len() as u64 - 1);
        for side in [Side::Before, Side::After] {
            let ie = match side {
                Side::Before => ins(h, side, 0, (h, h + 1), lit("/*INS*/")),
                Side::After => ins(g + 1, side, 0, (g, g + 1), lit("/*INS*/")),
            };
            for wrap in [vec![], fr3_nest(0, &[line])] {
                let mut edits = wrap;
                edits.push(del.clone());
                fr4_refused(&format!("{name}-{side:?}"), f, edits, vec![ie.clone()], 0, FR8_SPLIT);
            }
        }
    }
}

/// FR6 WA-1's controls, refused from fix round 8 (rule (A)): Kiln's split
/// of a `>>` closing two template argument lists, with a run between the
/// two `>`, `before` and `after`. FR6 and FR7 accepted it at the root,
/// through a copy holding the whole `>>`, through identity copies with an
/// edge at the cut, and through an identity copy in a macro's argument.
/// Whether the `>` closes a template argument list depends on a parse of
/// the post-image, which any edit or insertion of the set can change
/// (the re-check's WA-h1), so each is refused with the split's cause.
/// Without the run each set builds and clang reads it. A header copied
/// into its includer (FR7's named over-refusal) is refused the same way,
/// and so is the header's own run.
#[test]
fn fr6_kiln_split_refused_from_one_text() {
    let pre = "template <class T> struct A {};\nA<A<int>> x;\n";
    let f: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
    let g = fr3_find(pre, ">> x");
    let end = pre.len() as u64 - 1;
    let sides = [(Side::After, (g, g + 1)), (Side::Before, (g + 1, g + 2))];
    let layouts = [
        vec![],
        fr3_nest(0, &[(0, end)]),
        fr3_nest(0, &[(g - 5, g + 2)]),
        fr3_nest(0, &[(0, end), (g - 5, g + 2)]),
        fr3_nest(0, &[(g - 5, g + 1)]),
        fr3_nest(0, &[(g + 1, end)]),
        fr3_nest(0, &[(g - 5, g + 1), (g + 1, end)]),
        vec![rep(g - 5, end, vec![fr5_cp(0, g - 5, g + 1), fr5_cp(0, g + 1, end)])],
        vec![rep(g, g + 2, vec![fr5_cp(0, g, g + 1), fr5_cp(0, g + 1, g + 2)])],
    ];
    for (side, tok) in sides {
        let inss = vec![ins(g + 1, side, 0, tok, lit("/*INS*/"))];
        for (k, edits) in layouts.iter().enumerate() {
            if !edits.is_empty() {
                let (plain, _) = fr3_image(f, edits.clone(), vec![], 0).unwrap();
                assert_eq!(plain, pre.as_bytes(), "split-{side:?}-{k}");
            }
            fr4_refused(
                &format!("split-{side:?}-{k}"),
                f,
                edits.clone(),
                inss.clone(),
                0,
                FR8_SPLIT,
            );
        }
    }
    fr5_clang_e("split-root", pre.as_bytes(), &["-std=c++20"], "A<A<int>> x;");
    // A copy in a macro's argument.
    let pre = "#define ID(...) __VA_ARGS__\ntemplate <class T> struct A {};\nID(A<A<int>>) x;\n";
    let f: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
    let g = fr3_find(pre, ">>)");
    let arg = fr3_find(pre, "A<A<");
    for (side, tok) in [(Side::After, (g, g + 1)), (Side::Before, (g + 1, g + 2))] {
        let inss = vec![ins(g + 1, side, 0, tok, lit("/*INS*/"))];
        for edits in
            [vec![], fr3_nest(0, &[(arg, g + 2)]), fr3_nest(0, &[(arg - 3, g + 3), (arg, g + 2)])]
        {
            let name = format!("split-macro-{side:?}");
            fr4_refused(&name, f, edits, inss.clone(), 0, FR8_SPLIT);
        }
    }
    // A copy of a header into its includer.
    let h = "A<A<int>> x;\n";
    let main = "template <class T> struct A {};\nSLOT\n";
    let g = fr3_find(h, ">>");
    let slot = fr3_find(main, "SLOT");
    let files: &[(&[u8], &[u8])] =
        &[(b"/src/h.h", h.as_bytes()), (b"/src/main.cc", main.as_bytes())];
    let hl = h.len() as u64;
    for (side, tok) in [(Side::After, (g, g + 1)), (Side::Before, (g + 1, g + 2))] {
        let inss = vec![ins_in(0, g + 1, side, 0, tok, lit("/*INS*/"))];
        let whole = vec![rep_in(1, slot, slot + 4, vec![fr5_cp(0, 0, hl)])];
        fr4_refused(
            &format!("split-header-{side:?}"),
            &files[..1],
            vec![],
            inss.clone(),
            0,
            FR8_SPLIT,
        );
        let (plain, _) = fr3_image(files, whole.clone(), vec![], 1).unwrap();
        assert!(String::from_utf8_lossy(&plain).ends_with("\nA<A<int>> x;\n\n"));
        let halves =
            vec![rep_in(1, slot, slot + 4, vec![fr5_cp(0, 0, g + 1), fr5_cp(0, g + 1, hl)])];
        for (name, edits) in [("split-include", whole), ("split-include-cut", halves)] {
            fr4_refused(&format!("{name}-{side:?}"), files, edits, inss.clone(), 1, FR8_SPLIT);
        }
    }
}

/// FR6 SF-1 (the re-check's survivors H2, H4, H6).
///
/// - H2: the post-image is lexed under the trigraphs-off reading too. A
///   run that is inside a character literal, or a `#define`, only when
///   trigraphs are off (`??'` is `^`, `??/` then a line ending a splice,
///   when they are on) is refused.
/// - H6: a tab is white space of a source gap. `int v = t\t\t\tu;` (and
///   ` \t `) with `before u` and `after t` in one gap is written in the
///   claims' order through every copy layout, as at the root.
/// - H4: a copy or edit in an `after` insertion's gap is measured by what
///   it writes. A comment there shrunk to `/**/` (by a literal or by two
///   copies), before a `//` comment or at the line's end, with the run at
///   the line end, is accepted.
///
/// WP-390: #line fallback in H6 and H4.
#[test]
fn fr6_trigraphs_off_reading_tab_gaps_and_measured_edits() {
    let a: &[u8] = b"/src/a.cc";
    // H2.
    let int0 = vec![ins(0, Side::Before, 0, (0, 3), lit("int s = 0;"))];
    for (name, pre, needle) in [
        ("h2-char", "int x = 1;\nint v = 1 ??' Q ' ;\n", FR6_POST),
        ("h2-define", "int x = 1;\nint v = 1; ??/\n#define D Q\n", FR5_DIR),
    ] {
        let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
        let q = fr3_find(pre, "Q");
        let copy = vec![rep(q, q + 1, vec![fr5_cp(0, 0, 10)])];
        fr4_refused(name, f, copy, int0.clone(), 0, needle);
    }
    // H6.
    for gap in ["\t\t\t", " \t "] {
        let pre = format!("int v = t{gap}u;\n");
        let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
        let inss = vec![
            ins(9, Side::Before, 0, (12, 13), lit("/*before_u*/")),
            ins(12, Side::After, 0, (8, 9), lit("/*after_t*/")),
        ];
        let want = |g: &str| format!("int v = t\n/*before_u*/\n/*after_t*/\n#line 1\n{g}u;\n");
        let layouts: Vec<(Vec<Edit>, String)> = vec![
            (vec![], want(gap)),
            (
                vec![rep(8, 13, vec![fr5_cp(0, 8, 10), fr5_lit(" "), fr5_cp(0, 11, 13)])],
                want(&format!("{} {}", &gap[..1], &gap[2..])),
            ),
            (vec![rep(8, 13, vec![fr5_cp(0, 8, 10), fr5_cp(0, 10, 13)])], want(gap)),
            (fr3_nest(0, &[(8, 10), (10, 13)]), want(gap)),
        ];
        for (k, (edits, want)) in layouts.into_iter().enumerate() {
            let (img, _) = fr3_image(f, edits, inss.clone(), 0).unwrap();
            assert_eq!(String::from_utf8_lossy(&img), want, "h6 {gap:?} layout {k}");
            fr3_clang("h6", &[("a.cc", &img)], &["-std=c++20", "-Dt=1", "-Du=+1"]);
        }
    }
    // H4.
    for (name, pre, semi) in [
        ("h4-before-line-comment", "int a; /* a long comment here */ // d\nint b;\n", "; /*"),
        ("h4-at-line-end", "int a = 1 ; /* a long comment here */\nint b;\n", "; /*"),
    ] {
        let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
        let semi = fr3_find(pre, semi);
        let (c, ce) = (fr3_find(pre, "/* a"), fr3_find(pre, "here */") + 7);
        let nl = fr3_find(pre, "\n");
        let inss = vec![ins(nl, Side::After, 0, (semi, semi + 1), lit("int s = 0;"))];
        let want = |comment: &str| {
            format!(
                "{}{comment}{}\nint s = 0;\n#line 2\nint b;\n",
                &pre[..c as usize],
                &pre[ce as usize..nl as usize]
            )
        };
        for (edits, comment) in [
            (vec![], "/* a long comment here */"),
            (vec![rep(c, ce, lit("/**/"))], "/**/"),
            (vec![rep(c, ce, vec![fr5_cp(0, c, c + 2), fr5_cp(0, ce - 2, ce)])], "/**/"),
            (
                vec![rep(c, ce, lit("/* a much much much longer comment here */"))],
                "/* a much much much longer comment here */",
            ),
        ] {
            let (img, _) = fr3_image(f, edits, inss.clone(), 0)
                .unwrap_or_else(|e| panic!("{name} {comment:?}: {e:?}"));
            assert_eq!(String::from_utf8_lossy(&img), want(comment), "{name} {comment:?}");
            fr3_clang(name, &[("a.cc", &img)], &["-std=c++20"]);
        }
    }
}

/// A line-end shape: its name, the source with `\n`, the text at the
/// offset, the side, the bound token's text and length, and whether it
/// is accepted.
type Fr6LineEnd<'s> = (&'s str, &'s str, &'s str, Side, (&'s str, usize), bool);

/// FR6 SF-2 (the bug class: a line-end reading that treats `\r\n`
/// differently from `\n`). Every shape is built with LF and with CRLF:
/// `before` and `after`, at a code line's end, at a directive's end (with
/// and without a `//` comment) and at a line splice (before it, and after
/// it). Each is accepted with CRLF exactly when it is with LF, and the
/// images are the same but for the line endings; clang reads each. The
/// pinned outcomes: an `after` insertion bound to a directive's last
/// token, at the line's end, is refused (it would be in the directive;
/// producers bind it at the next line start, `spec/edits.md` §4.2, which
/// is accepted, with CRLF too: the review's `#include` wrap); a `before`
/// insertion there is accepted (the re-check's `dle-crlf-before-at-eol`).
#[test]
fn fr6_crlf_line_ends_read_as_lf() {
    let path: &[u8] = b"/src/a.cc";
    let cases: &[Fr6LineEnd] = &[
        (
            "code-eol-before",
            "int a = 1;\nint b = 2;\n",
            "\nint b",
            Side::Before,
            ("int b", 3),
            true,
        ),
        ("code-eol-after", "int a = 1;\nint b = 2;\n", "\nint b", Side::After, (";\n", 1), true),
        (
            "dir-eol-before",
            "#define M 1\nint y = M;\n",
            "\nint y",
            Side::Before,
            ("int y", 3),
            true,
        ),
        ("dir-eol-after", "#define M 1\nint y = M;\n", "\nint y", Side::After, ("1\n", 1), false),
        (
            "dir-comment-before",
            "#define M 1 // c\nint y = M;\n",
            "\nint y",
            Side::Before,
            ("int y", 3),
            true,
        ),
        (
            "dir-comment-after",
            "#define M 1 // c\nint y = M;\n",
            "\nint y",
            Side::After,
            ("1 //", 1),
            false,
        ),
        ("dir-next-bol-after", "#define M 1\nint y = M;\n", "int y", Side::After, ("1\n", 1), true),
        (
            "include-next-bol-after",
            "namespace legacy {\n#include \"h.h\"\n}\n",
            "}\n",
            Side::After,
            ("\"h.h\"", 5),
            true,
        ),
        (
            "include-eol-after",
            "namespace legacy {\n#include \"h.h\"\n}\n",
            "\n}",
            Side::After,
            ("\"h.h\"", 5),
            false,
        ),
        (
            "splice-before-bs",
            "int a = 1 + \\\n2;\nint b;\n",
            "\\\n2",
            Side::Before,
            ("2;", 1),
            true,
        ),
        (
            "splice-after-bs",
            "int a = 1 + \\\n2;\nint b;\n",
            "\\\n2",
            Side::After,
            ("+ \\", 1),
            true,
        ),
        ("splice-before-next", "int a = 1 + \\\n2;\nint b;\n", "2;", Side::Before, ("2;", 1), true),
        ("splice-after-next", "int a = 1 + \\\n2;\nint b;\n", "2;", Side::After, ("+ \\", 1), true),
    ];
    for &(name, lf, at, side, (tok, len), accepted) in cases {
        let mut images = Vec::new();
        for eol in ["\n", "\r\n"] {
            let pre = lf.replace('\n', eol);
            let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
            let at = fr3_find(&pre, &at.replace('\n', eol));
            let t = fr3_find(&pre, &tok.replace('\n', eol));
            // Mid-expression at a splice: text that is code there.
            let text = if name.starts_with("splice") { "0 +" } else { "int s = 0;" };
            let ie = ins(at, side, 0, (t, t + len as u64), lit(text));
            let got = fr3_image(f, vec![], vec![ie.clone()], 0);
            let copy = fr3_image(f, fr3_nest(0, &[(0, pre.len() as u64 - 1)]), vec![ie], 0);
            match (got, copy) {
                (Ok((img, _)), Ok((c, _))) => {
                    assert_eq!(c, img, "{name} {eol:?}: the copy differs from the root");
                    fr3_clang(name, &[("a.cc", &img), ("h.h", b"int h;\n")], &["-std=c++20"]);
                    images.push(Some(String::from_utf8(img).unwrap().replace("\r\n", "\n")));
                }
                (Err(ApplyError::Invalid(_)), Err(ApplyError::Invalid(_))) => images.push(None),
                (r, c) => panic!("{name} {eol:?}: root {r:?}, copy {c:?}"),
            }
        }
        assert_eq!(images[0], images[1], "{name}: LF and CRLF differ");
        assert_eq!(images[0].is_some(), accepted, "{name}: {:?}", images[0]);
    }
}

/// The two sides a run can take at a split after the `>` at `g`: an
/// `after` insertion bound to that `>`, a `before` insertion bound to the
/// next one.
fn fr7_sides(g: u64) -> [(Side, (u64, u64)); 2] {
    [(Side::After, (g, g + 1)), (Side::Before, (g + 1, g + 2))]
}

/// FR7 R1, refused from fix round 8: the bytes of a split `>>` written
/// from one file at consecutive offsets, from any pieces of identity
/// copies (copy edges at the split in a macro's argument), landed as the
/// root does; the requalifying wrap `[l("::"), copy(A<int>)]` of the inner
/// template-id, whose copy ends at the split, was refused as a copy an
/// edit makes. Every one is now refused with the split's cause; without
/// the run the wrap writes `A<::A<int>> x;`.
#[test]
fn fr7_split_written_through_identity_copies() {
    let pre = "template <class T> struct A {};\nA<A<int>> x;\n";
    let f: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
    let g = fr3_find(pre, ">> x");
    let inner = fr3_find(pre, "A<int>");
    for (side, tok) in fr7_sides(g) {
        let inss = vec![ins(g + 1, side, 0, tok, lit("/*INS*/"))];
        let wrap = vec![rep(inner, g + 1, vec![fr5_lit("::"), fr5_cp(0, inner, g + 1)])];
        let (plain, _) = fr3_image(f, wrap.clone(), vec![], 0).unwrap();
        assert!(String::from_utf8_lossy(&plain).ends_with("A<::A<int>> x;\n"));
        fr4_refused(&format!("wrap-{side:?}"), f, wrap, inss, 0, FR8_SPLIT);
    }
    let pre = "#define ID(...) __VA_ARGS__\ntemplate <class T> struct A {};\nID(A<A<int>>) x;\n";
    let f: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
    let g = fr3_find(pre, ">>)");
    let arg = fr3_find(pre, "A<A<");
    for (side, tok) in fr7_sides(g) {
        let inss = vec![ins(g + 1, side, 0, tok, lit("/*INS*/"))];
        for edits in [
            fr3_nest(0, &[(arg, g + 1)]),
            fr3_nest(0, &[(g + 1, g + 3)]),
            vec![rep(arg, g + 2, vec![fr5_cp(0, arg, g + 1), fr5_cp(0, g + 1, g + 2)])],
        ] {
            fr4_refused(&format!("fr7-macro-{side:?}"), f, edits, inss.clone(), 0, FR8_SPLIT);
        }
    }
}

/// A `fr7_split_must_be_the_sources` case: (name, source, the run's cut,
/// the insertion's side, the edits, whether the root builds).
type Fr7SourceCase = (&'static str, String, u64, Side, Vec<Edit>, bool);

/// FR7 R2 (the re-check's WA-g2 and SF-g1): an edit that cuts a
/// punctuator, or the token before it, so that the post-image reads a
/// `>>` the source does not have, is refused, at the root and through a
/// copy of the line: `operator->>` with `-` deleted, `a<:0:>>1` with
/// `<:0:` rewritten `[0]`, a copy of a `>>` followed by a literal `=`,
/// ` 0 ` deleted in `v > 0 >= 1`, and the `=` of a split `>>=` deleted.
/// Without the edit each set builds when the run is between two tokens of
/// the source (`->` `>`, `:>` `>`); fix round 8: the roots whose run is at
/// a source split are refused too. Each refusal has the split's cause.
#[test]
fn fr7_split_must_be_the_sources() {
    let path: &[u8] = b"/src/a.cc";
    let line_of = |pre: &str, at: u64| {
        let lo = pre[..at as usize].rfind('\n').map_or(0, |i| i + 1) as u64;
        let hi = pre[at as usize..].find('\n').map_or(pre.len(), |i| at as usize + i) as u64;
        fr3_nest(0, &[(lo, hi)])
    };
    // (name, source, the run's cut, the insertion's side, the edits,
    // whether the root builds)
    let mut cases: Vec<Fr7SourceCase> = Vec::new();
    let pre = "struct S { int* operator->(); bool operator>>(int); };\n\
               template <auto F> struct X {};\nX<&S::operator->> x;\n"
        .to_string();
    let arrow = fr3_find(&pre, "->>");
    let del = vec![rep(arrow, arrow + 1, vec![])];
    cases.push(("arrow-cut", pre.clone(), arrow + 2, Side::Before, del, true));
    let pre = "int a[1] = {4};\nbool b = a<:0:>>1;\n".to_string();
    let close = fr3_find(&pre, ":>>");
    let open = fr3_find(&pre, "<:");
    let bracket = vec![rep(open, close + 1, lit("[0]"))];
    cases.push(("digraph-cut", pre.clone(), close + 2, Side::Before, bracket, true));
    let pre = "template <class T> struct A {};\nA<A<int>> x;\nint v = 8;\nvoid f() { v Q 1; }\n"
        .to_string();
    let g = fr3_find(&pre, ">>");
    let q = fr3_find(&pre, "Q");
    let joined = vec![rep(q, q + 1, vec![fr5_cp(0, g, g + 2), fr5_lit("=")])];
    cases.push(("copy-then-eq", pre.clone(), g + 1, Side::Before, joined, false));
    let pre = "int v = 8;\nvoid f() { v > 0 >= 1; }\n".to_string();
    let g2 = fr3_find(&pre, ">=");
    let g1 = fr3_find(&pre, "> 0");
    let del = vec![rep(g1 + 1, g2, vec![])];
    cases.push(("del-join", pre.clone(), g2 + 1, Side::After, del, false));
    let pre = "template <class T> constexpr int t = 0;\nbool b = t<int>>=0;\n".to_string();
    let g = fr3_find(&pre, ">>=");
    let del = vec![rep(g + 2, g + 3, vec![])];
    cases.push(("eq-deleted", pre.clone(), g + 1, Side::After, del, false));
    for (name, pre, cut, side, edits, root_builds) in cases {
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let tok = match side {
            Side::Before => (cut, cut + 1),
            Side::After => (cut - 1, cut),
        };
        let ie = ins(cut, side, 0, tok, lit("/*INS*/"));
        if root_builds {
            fr3_image(f, vec![], vec![ie.clone()], 0)
                .unwrap_or_else(|e| panic!("{name}: root: {e:?}"));
        } else {
            fr4_refused(&format!("{name}-root"), f, vec![], vec![ie.clone()], 0, FR8_SPLIT);
        }
        fr3_image(f, edits.clone(), vec![], 0).unwrap_or_else(|e| panic!("{name}: edit: {e:?}"));
        for wrap in [vec![], line_of(&pre, cut)] {
            let mut all = wrap;
            all.extend(edits.iter().cloned());
            fr4_refused(name, f, all, vec![ie.clone()], 0, FR8_SPLIT);
        }
    }
}

/// FR7 R2 (the re-check's WA-g1, the shapes that do not carry the token
/// before the split): a copy of a split `>>`, `>>=` or `>=` alone, or of
/// its two halves, placed in an expression (and inside an insertion's own
/// text), is refused, `before` and `after`; so is an edit that deletes,
/// replaces or cuts the token before the split (`int`, a `)`), at the root
/// and through a copy of the line. FR7 accepted the roots, and SF-g2's two
/// renames around a real split that leave the token before it alone,
/// alike at the root and through a copy. Fix round 8: every one is
/// refused with the split's cause; the renames alone build and clang
/// reads them.
#[test]
fn fr7_split_keeps_the_token_before() {
    let path: &[u8] = b"/src/a.cc";
    let pre = "template <class T> struct A {};\nA<A<int>> x;\nint v = 8 Q 1;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let g = fr3_find(pre, ">>");
    let q = fr3_find(pre, "Q");
    for (side, tok) in fr7_sides(g) {
        let ie = ins(g + 1, side, 0, tok, lit("/*INS*/"));
        for pieces in
            [vec![fr5_cp(0, g, g + 2)], vec![fr5_cp(0, g, g + 1), fr5_cp(0, g + 1, g + 2)]]
        {
            let edits = vec![rep(q, q + 1, pieces)];
            let (img, _) = fr3_image(f, edits.clone(), vec![], 0).unwrap();
            assert!(String::from_utf8_lossy(&img).ends_with("int v = 8 >> 1;\n"));
            fr4_refused(&format!("copy-gg-{side:?}"), f, edits, vec![ie.clone()], 0, FR8_SPLIT);
        }
        // Inside an insertion's own text. The root (the run at the
        // source's `>>`) now refuses first with the same cause (fix round
        // 8), so this case no longer reaches the check on insertion texts:
        // `fr9_insertion_text_is_checked` tests that check.
        let iv = fr3_find(pre, "int v");
        let own = ins(
            iv,
            Side::Before,
            0,
            (iv, iv + 3),
            vec![fr5_lit("int w = 8 "), fr5_cp(0, g, g + 2), fr5_lit(" 1;")],
        );
        fr4_refused(&format!("in-text-{side:?}"), f, vec![], vec![ie.clone(), own], 0, FR8_SPLIT);
    }
    // `>>=` and `>=`, split in the source, copied into an expression.
    for (pre, punct) in [
        (
            "template <class T> constexpr int t = 0;\nbool b = t<int>>=0;\nint v = 8;\nvoid f() { v Q 1; }\n",
            ">>=",
        ),
        ("template <class T> int t = 0;\nvoid f() { t<int>=1; }\nbool c = 2 Q 1;\n", ">="),
    ] {
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let g = fr3_find(pre, punct);
        let q = fr3_find(pre, "Q");
        let ie = ins(g + 1, Side::After, 0, (g, g + 1), lit("/*INS*/"));
        fr4_refused(&format!("root-{punct}"), f, vec![], vec![ie.clone()], 0, FR8_SPLIT);
        let edits = vec![rep(q, q + 1, vec![fr5_cp(0, g, g + punct.len() as u64)])];
        fr4_refused(&format!("copy-{punct}"), f, edits, vec![ie], 0, FR8_SPLIT);
    }
    // The token before the split deleted, replaced or cut.
    let pre = "template <class T> struct A {};\nint f();\nA<A<int>> x;\nA<A<decltype(f())>> y;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let g = fr3_find(pre, ">> x");
    let int = fr3_find(pre, "int>>");
    let paren = fr3_find(pre, ">> y");
    let line = |at: u64| {
        let lo = pre[..at as usize].rfind('\n').unwrap() as u64 + 1;
        let hi = at + pre[at as usize..].find('\n').unwrap() as u64;
        fr3_nest(0, &[(lo, hi)])
    };
    let shapes: Vec<(&str, u64, Edit)> = vec![
        ("int-deleted", g, rep(int, int + 3, vec![])),
        ("int-replaced", g, rep(int, int + 3, lit("long"))),
        ("int-cut", g, rep(int + 1, int + 3, lit("nt"))),
        ("paren-deleted", paren, rep(paren - 1, paren, vec![])),
    ];
    for (name, at, edit) in shapes {
        for (side, tok) in fr7_sides(at) {
            let ie = ins(at + 1, side, 0, tok, lit("/*INS*/"));
            fr4_refused(
                &format!("{name}-root-{side:?}"),
                f,
                vec![],
                vec![ie.clone()],
                0,
                FR8_SPLIT,
            );
            for wrap in [vec![], line(at)] {
                let mut edits = wrap;
                edits.push(edit.clone());
                fr4_refused(&format!("{name}-{side:?}"), f, edits, vec![ie.clone()], 0, FR8_SPLIT);
            }
        }
    }
    // SF-g2: renames of the outer template's name and of the declarator.
    let pre = "template <class T> struct A {};\ntemplate <class T> struct B {};\nA<A<int>> x;\n";
    let g = fr3_find(pre, ">> x");
    let outer = fr3_find(pre, "A<A");
    let x = fr3_find(pre, "x;");
    let line = (outer, pre.len() as u64 - 1);
    let renames = vec![rep(outer, outer + 1, lit("B")), rep(x, x + 1, lit("y"))];
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let (plain, _) = fr3_image(f, renames.clone(), vec![], 0).unwrap();
    assert!(String::from_utf8_lossy(&plain).ends_with("\nB<A<int>> y;\n"));
    fr5_clang_e("fr7-renames", &plain, &["-std=c++20"], "B<A<int>> y;");
    for (side, tok) in fr7_sides(g) {
        let inss = vec![ins(g + 1, side, 0, tok, lit("/*INS*/"))];
        fr4_refused(&format!("renames-{side:?}"), f, renames.clone(), inss.clone(), 0, FR8_SPLIT);
        let mut copied = renames.clone();
        copied.extend(fr3_nest(0, &[line]));
        fr4_refused(&format!("renames-copied-{side:?}"), f, copied, inss, 0, FR8_SPLIT);
    }
}

/// FR7 SF-g3 (the re-check's J3): a split `>>=` whose middle `>` is copied
/// from another file at the same offset, in one edit with copies of the
/// rest, writes the source's bytes but not from one file: refused. FR7
/// accepted the root and the same three copies from the file itself; fix
/// round 8 refuses all three with the split's cause.
#[test]
fn fr7_split_from_two_files_refused() {
    let a = "template <class T> int t = 0;\ntemplate <class T> struct A {};\n\
             void f() { t<A<int>>=1; }\n";
    let g = fr3_find(a, ">>=");
    let b = format!("{}>\n", " ".repeat(g as usize + 1));
    let files: &[(&[u8], &[u8])] = &[(b"/src/a.cc", a.as_bytes()), (b"/src/b.h", b.as_bytes())];
    let inss = vec![ins_in(0, g + 2, Side::Before, 0, (g + 2, g + 3), lit("/*INS*/"))];
    let three = |mid: u64| {
        vec![rep_in(
            0,
            g,
            g + 3,
            vec![fr5_cp(0, g, g + 1), fr5_cp(mid, g + 1, g + 2), fr5_cp(0, g + 2, g + 3)],
        )]
    };
    fr4_refused("root", &files[..1], vec![], inss.clone(), 0, FR8_SPLIT);
    fr4_refused("same-file", &files[..1], three(0), inss.clone(), 0, FR8_SPLIT);
    let (plain, _) = fr3_image(files, three(1), vec![], 0).unwrap();
    assert_eq!(String::from_utf8_lossy(&plain), a);
    fr4_refused("two-files", files, three(1), inss, 0, FR8_SPLIT);
}

/// FR7 R1 and R2 (the round's I3 and J1 mutants): the split's second `>`
/// replaced by a copy of another `>` of the same file, and `int` before
/// it replaced by the literal `int` or by a copy of another `int`, write
/// the source's text but not its bytes: refused. FR7 accepted the root
/// and each replaced by a copy of itself; fix round 8 refuses every one
/// with the split's cause, and each edit alone writes the source.
#[test]
fn fr7_split_bytes_consecutive() {
    let path: &[u8] = b"/src/a.cc";
    let pre = "template <class T> struct A {};\nA<A<int>> x;\nbool b = 1 > 0;\nint w = 0;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let g = fr3_find(pre, ">>");
    let gt = fr3_find(pre, "> 0");
    let int = fr3_find(pre, "int>>");
    let other = fr3_find(pre, "int w");
    let ie = ins(g + 1, Side::After, 0, (g, g + 1), lit("/*INS*/"));
    fr4_refused("root", f, vec![], vec![ie.clone()], 0, FR8_SPLIT);
    for (name, lo, hi, own, foreign) in [
        ("second-gt", g + 1, g + 2, vec![fr5_cp(0, g + 1, g + 2)], vec![fr5_cp(0, gt, gt + 1)]),
        ("int-literal", int, int + 3, vec![fr5_cp(0, int, int + 3)], lit("int")),
        (
            "int-other",
            int,
            int + 3,
            vec![fr5_cp(0, int, int + 3)],
            vec![fr5_cp(0, other, other + 3)],
        ),
    ] {
        let own = vec![rep(lo, hi, own)];
        fr4_refused(&format!("{name}-own"), f, own, vec![ie.clone()], 0, FR8_SPLIT);
        let edits = vec![rep(lo, hi, foreign)];
        let (plain, _) = fr3_image(f, edits.clone(), vec![], 0).unwrap();
        assert_eq!(String::from_utf8_lossy(&plain), pre, "{name}");
        fr4_refused(name, f, edits, vec![ie.clone()], 0, FR8_SPLIT);
    }
}

/// FR7 SF-g4 (the re-check's splice shapes): a split `>>` spelled across
/// a splice, `>\⏎>` or `>??/⏎>`. A run at the splice's ends, `after` the
/// first `>` at its end and `before` the second `>` at its start, was
/// accepted as the source's split; fix round 8 refuses it, at the root and
/// through a copy of the line, with the split's cause (the post-image
/// reads one `>>` through the splice). A run inside the splice, or `after`
/// the first `>` at the second's start, is refused before the context
/// check ("a token lies between").
#[test]
fn fr7_split_through_a_splice() {
    let path: &[u8] = b"/src/a.cc";
    for (pre, gap) in [
        ("template <class T> struct A {};\nA<A<int>\\\n> x;\n", 2u64),
        ("template <class T> struct A {};\nA<A<int>??/\n> x;\n", 4),
    ] {
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let g = fr3_find(pre, "int>") + 3;
        let far = g + 1 + gap;
        let line = fr3_nest(0, &[(fr3_find(pre, "A<A"), pre.len() as u64 - 1)]);
        let after = (g, g + 1);
        let before = (far, far + 1);
        for (at, side, tok) in [(g + 1, Side::After, after), (far, Side::Before, before)] {
            let inss = vec![ins(at, side, 0, tok, lit("/*INS*/"))];
            for edits in [vec![], line.clone()] {
                fr4_refused(&format!("{pre:?} {side:?}"), f, edits, inss.clone(), 0, FR8_SPLIT);
            }
        }
        for (at, side, tok) in [(g + 1, Side::Before, before), (far, Side::After, after)] {
            let inss = vec![ins(at, side, 0, tok, lit("/*INS*/"))];
            for edits in [vec![], line.clone()] {
                fr4_refused(&format!("{pre:?} {side:?}"), f, edits, inss.clone(), 0, FR4_TOKEN);
            }
        }
    }
}

/// FR7 R3's shapes, refused with R3's cause in FR7 and with the split's
/// cause from fix round 8, `before` and `after`: an identity copy of
/// `n>>` carried inside a copy of `c<n>>` an edit makes elsewhere; an
/// edit of `c<n>>` whose copies of its own file end where it ends but do
/// not start where they should (one `<` written twice); an edit of `>> `
/// written by a copy of `>>` alone, which does not reach the edit's end.
#[test]
fn fr7_in_place_means_identity_copies() {
    let path: &[u8] = b"/src/a.cc";
    let pre = "template <int> struct B {};\ntemplate <int> constexpr int c = 0;\n\
               constexpr int n = 4;\nB<c<n>> y;\nint v = 8 + Q 1;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let g = fr3_find(pre, ">> y");
    let q = fr3_find(pre, "Q");
    let shapes: Vec<(&str, Vec<Edit>)> = vec![
        (
            "identity inside a displaced copy",
            vec![
                rep(q, q + 1, vec![fr5_cp(0, g - 3, g + 2)]),
                rep(g - 1, g + 2, vec![fr5_cp(0, g - 1, g + 2)]),
            ],
        ),
        (
            "copies not where they start",
            vec![rep(
                g - 3,
                g + 2,
                vec![fr5_cp(0, g - 3, g - 1), fr5_cp(0, g - 2, g - 1), fr5_cp(0, g - 1, g + 2)],
            )],
        ),
        ("copies short of the end", vec![rep(g, g + 3, vec![fr5_cp(0, g, g + 2)])]),
    ];
    for (side, tok) in fr7_sides(g) {
        let inss = vec![ins(g + 1, side, 0, tok, lit("/*INS*/"))];
        for (name, edits) in &shapes {
            fr3_image(f, edits.clone(), vec![], 0).unwrap();
            let name = format!("{name} {side:?}");
            fr4_refused(&name, f, edits.clone(), inss.clone(), 0, FR8_SPLIT);
        }
    }
}

/// FR7 R3 (the re-check's WA-g1): a split of the source kept whole with
/// its token before, written through a copy an edit makes, `before` and
/// `after`, wherever the copy lands: copies of `n>>`, `<n>>`, `c<n>>` and
/// a whole `B<c<n>>`, into an expression and into a template argument
/// list. FR7 accepted the same bytes in place, at the root and through an
/// identity copy of the line; fix round 8 refuses those too. Every one has
/// the split's cause, and every edit alone builds.
#[test]
fn fr7_split_through_a_copy_refused() {
    let path: &[u8] = b"/src/a.cc";
    let pre = "template <int> struct B {};\ntemplate <int> constexpr int c = 0;\n\
               constexpr int n = 4;\nB<c<n>> y;\nint v = 8 + Q 1;\nB<c<R y2;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let g = fr3_find(pre, ">> y");
    let line = fr3_find(pre, "B<c<n");
    let (q, r) = (fr3_find(pre, "Q"), fr3_find(pre, "R"));
    for (side, tok) in fr7_sides(g) {
        let inss = vec![ins(g + 1, side, 0, tok, lit("/*INS*/"))];
        fr4_refused(&format!("root-{side:?}"), f, vec![], inss.clone(), 0, FR8_SPLIT);
        let id = fr3_nest(0, &[(line, g + 4)]);
        fr4_refused(&format!("id-line-{side:?}"), f, id, inss.clone(), 0, FR8_SPLIT);
        for (name, lo) in [("n", g - 1), ("lt-n", g - 2), ("c-n", g - 3), ("whole", line)] {
            for (ctx, at) in [("expr", q), ("tmpl", r)] {
                let edits = vec![rep(at, at + 1, vec![fr5_cp(0, lo, g + 2)])];
                fr3_image(f, edits.clone(), vec![], 0).unwrap();
                let name = format!("{name}-{ctx}-{side:?}");
                fr4_refused(&name, f, edits, inss.clone(), 0, FR8_SPLIT);
            }
        }
    }
}

/// The insertion texts of fix round 8's tests: an operand, which keeps a
/// wrong image compiling (the re-check's WA-h1), and a comment.
const FR8_TEXTS: [&str; 2] = ["0", "/*INS*/"];

/// Fix round 8 (the re-check's WA-h1, rule (A)): an insertion bound at a
/// Kiln `>` split, every byte around it in place, and a change elsewhere
/// that turns the `<` before the split from a template argument list into
/// a less-than: FR7 accepted each, and with the operand `0` the image
/// compiled as `c < n > 0 > 1` where the edits alone read a shift. Each is
/// refused with the split's cause, `before` and `after`, with the operand
/// and with a comment, and each set without its run builds:
///
/// - h1, h2, h3: the line itself rewritten (`B<c<` to `bool v = a<`, to
///   `int z = 8 + `, and `B<` to `bool v = a<`, which keeps the list: an
///   over-refusal);
/// - h4: the `static_cast<` context replaced by a call `f(m<`;
/// - h5: another line, the variable template made a variable, and its
///   control (no edit), refused too;
/// - h6: the declaration edited in another file (a header), each file's
///   post-image asked for;
/// - h7: insertions only, a wrap that shadows `c`.
#[test]
fn fr8_context_changed_elsewhere_refused() {
    let file: &[u8] = b"/src/a.cc";
    for text in FR8_TEXTS {
        let pre = "template <int N> constexpr int c = N;\ntemplate <int N> struct B {};\n\
                   constexpr int n = 4;\nint a = 1;\nB<c<n>> y;\n";
        let f: &[(&[u8], &[u8])] = &[(file, pre.as_bytes())];
        let g = fr3_find(pre, ">> y");
        let b = fr3_find(pre, "B<c<n");
        let one = || rep(g + 2, g + 4, lit(" 1"));
        let shapes = [
            ("h1", vec![rep(b, b + 4, lit("bool v = a<")), one()]),
            ("h2", vec![rep(b, b + 4, lit("int z = 8 + ")), one()]),
            ("h3", vec![rep(b, b + 2, lit("bool v = a<")), one()]),
        ];
        for (side, tok) in fr7_sides(g) {
            let inss = vec![ins(g + 1, side, 0, tok, lit(text))];
            for (name, edits) in &shapes {
                fr3_image(f, edits.clone(), vec![], 0).unwrap();
                let name = format!("{name}-{text}-{side:?}");
                fr4_refused(&name, f, edits.clone(), inss.clone(), 0, FR8_SPLIT);
            }
        }
        // h4.
        let pre = "template <int N> struct B { B(int) {} };\nconstexpr int n = 4;\n\
                   int y = 1, m = 2;\nint f(bool);\nauto k = static_cast<B<n>>(y);\n";
        let f: &[(&[u8], &[u8])] = &[(file, pre.as_bytes())];
        let g = fr3_find(pre, ">>(y)");
        let cast = fr3_find(pre, "static_cast<B<");
        let edits = vec![rep(cast, cast + 14, lit("f(m<")), rep(g + 4, g + 5, lit("))"))];
        fr3_image(f, edits.clone(), vec![], 0).unwrap();
        for (side, tok) in fr7_sides(g) {
            let inss = vec![ins(g + 1, side, 0, tok, lit(text))];
            let name = format!("h4-{text}-{side:?}");
            fr4_refused(&name, f, edits.clone(), inss, 0, FR8_SPLIT);
        }
        // h5 and h7.
        let pre =
            "template <int N> constexpr int c = N;\nconstexpr int n = 4;\nbool z = c<n>> 1;\n";
        let f: &[(&[u8], &[u8])] = &[(file, pre.as_bytes())];
        let g = fr3_find(pre, ">> 1");
        let l1 = fr3_find(pre, "constexpr int n");
        let remote = vec![rep(0, l1 - 1, lit("constexpr int c = 0;"))];
        fr3_image(f, remote.clone(), vec![], 0).unwrap();
        let bl = fr3_find(pre, "bool z");
        let semi = pre.len() as u64 - 2;
        let wrap = vec![
            ins(bl, Side::Before, 0, (bl, bl + 4), lit("namespace q { constexpr int c = 0;")),
            ins(semi + 1, Side::After, 0, (semi, semi + 1), lit("}")),
        ];
        fr3_image(f, vec![], wrap.clone(), 0).unwrap();
        for (side, tok) in fr7_sides(g) {
            let inss = vec![ins(g + 1, side, 0, tok, lit(text))];
            fr4_refused(&format!("h5-ctl-{text}-{side:?}"), f, vec![], inss.clone(), 0, FR8_SPLIT);
            let name = format!("h5-{text}-{side:?}");
            fr4_refused(&name, f, remote.clone(), inss.clone(), 0, FR8_SPLIT);
            let mut all = inss;
            all.extend(wrap.iter().cloned());
            fr4_refused(&format!("h7-{text}-{side:?}"), f, vec![], all, 0, FR8_SPLIT);
        }
        // h6.
        let hdr = "template <int N> constexpr int c = N;\n";
        let main = "#include \"h.h\"\nconstexpr int n = 4;\nbool z = c<n>> 1;\n";
        let files: &[(&[u8], &[u8])] =
            &[(b"/src/h.h", hdr.as_bytes()), (b"/src/main.cc", main.as_bytes())];
        let g = fr3_find(main, ">> 1");
        let hdr_edit = vec![rep_in(0, 0, hdr.len() as u64 - 1, lit("constexpr int c = 0;"))];
        fr3_image(&files[..1], hdr_edit.clone(), vec![], 0).unwrap();
        for (side, tok) in fr7_sides(g) {
            let inss = vec![ins_in(1, g + 1, side, 0, tok, lit(text))];
            for of in [0, 1] {
                let name = format!("h6-{of}-{text}-{side:?}");
                fr4_refused(&name, files, hdr_edit.clone(), inss.clone(), of, FR8_SPLIT);
            }
        }
    }
}

/// Fix round 8 (the re-check's WA-h2 and S1, the shapes of its surviving
/// mutants H2 and H4): made-in-id, `A<A< int>⏎INS⏎> x` where the token
/// before the split comes from an edit-made copy inside an identity copy
/// of the line; and a copy of `n>>` from a header into another file at the
/// same offsets, carrying the header's insertion at the split, each
/// file's post-image asked for. Refused with the split's cause, `before`
/// and `after`, with the operand and with a comment.
#[test]
fn fr8_made_in_id_and_cross_file_copy_refused() {
    let pre = "template <class T> struct A {};\nA<A<int>> x;\nQ;\n";
    let f: &[(&[u8], &[u8])] = &[(b"/src/a.cc", pre.as_bytes())];
    let g = fr3_find(pre, ">>");
    let line = fr3_find(pre, "A<A<");
    let end = fr3_find(pre, " x;") + 3;
    let int = fr3_find(pre, "int>>");
    let mut made = fr3_nest(0, &[(line, end)]);
    made.push(rep(int, int + 3, vec![fr5_lit(" "), fr5_cp(0, int, int + 3)]));
    let (plain, _) = fr3_image(f, made.clone(), vec![], 0).unwrap();
    assert!(String::from_utf8_lossy(&plain).contains("\nA<A< int>> x;\n"));
    let hdr = "template <int N> constexpr int c = N;\ntemplate <int N> struct B {};\n\
               constexpr int n = 4;\nB<c<n>> y;\n";
    let h = fr3_find(hdr, ">> y");
    let lead = "int z = 8 + ";
    let k = (h - 1) as usize - lead.len();
    let main = format!("//{}\n{lead}QQQ 1;\n", "x".repeat(k - 3));
    assert_eq!(fr3_find(&main, "QQQ"), h - 1);
    let files: &[(&[u8], &[u8])] =
        &[(b"/src/h.h", hdr.as_bytes()), (b"/src/main.cc", main.as_bytes())];
    let cross = vec![rep_in(1, h - 1, h + 2, vec![fr5_cp(0, h - 1, h + 2)])];
    let (plain, _) = fr3_image(files, cross.clone(), vec![], 1).unwrap();
    assert!(String::from_utf8_lossy(&plain).ends_with("int z = 8 + n>> 1;\n"));
    for text in FR8_TEXTS {
        for (side, tok) in fr7_sides(g) {
            let inss = vec![ins(g + 1, side, 0, tok, lit(text))];
            let name = format!("made-in-id-{text}-{side:?}");
            fr4_refused(&name, f, made.clone(), inss, 0, FR8_SPLIT);
        }
        for (side, tok) in fr7_sides(h) {
            let inss = vec![ins_in(0, h + 1, side, 0, tok, lit(text))];
            for of in [0, 1] {
                let name = format!("cross-file-{of}-{text}-{side:?}");
                fr4_refused(&name, files, cross.clone(), inss.clone(), of, FR8_SPLIT);
            }
        }
    }
}

/// What a fix-round-8 variant must give: accepted, or refused with a cause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fr8Want {
    Accept,
    Refuse(&'static str),
}

/// A `fr8_split_variants` case: (name, source, needle, its offset in the
/// needle to `at`, side, the bound token's offsets from the needle's start,
/// an edit replacing needle-relative bytes, what it gives).
type Fr8Variant = (
    &'static str,
    &'static str,
    &'static str,
    u64,
    Side,
    (u64, u64),
    Option<(u64, u64, &'static str)>,
    Fr8Want,
);

/// Fix round 8's variants: insertions bound at a `>` split and around
/// one, in LF and CRLF, `after` and `before`, with the operand `0` and
/// with a comment. Every run strictly inside a post-image `>>`, `>=` or
/// `>>=` right after a leading `>` is refused with the split's cause:
/// `>>`, `>=`, `>>=` (both cuts), a `>>` after a digraph `:>`, a `>>`
/// through a trigraph splice `>??/⏎>` and after `int??/⏎`, and a `>>` in a
/// macro's argument. A run inside the digraph `:>` is refused by the
/// source check. Accepted, with LF and CRLF images alike: a run touching
/// a punctuator's edge but not inside it (before the `>>`, `>=` or `>>=`
/// and after it, bound to the punctuator's half or to the token beyond),
/// a run between `:>` and `>` (`a<:0:>>1` is `a[0] > 1`: no split, N1),
/// and a run at a source split that an edit undoes (the second `>`
/// rewritten ` >`, so the post-image has no `>>` there). WP-390: #line
/// fallback for the comment.
#[test]
#[allow(clippy::too_many_lines)]
fn fr8_split_variants() {
    use Fr8Want::{Accept, Refuse};
    let a: &[u8] = b"/src/a.cc";
    let gg = "template <class T> struct A {};\nA<A<int>> x;\n";
    let ge = "template <class T> int t = 0;\nvoid f() { t<int>=1; }\n";
    let gge1 = "template <class T> constexpr int t = 0;\nbool b = t<int>>=0;\n";
    let gge2 = "template <class T> int t = 0;\ntemplate <class T> struct A {};\n\
                void f() { t<A<int>>=1; }\n";
    let n1 = "int a[1] = {4};\nbool b = a<:0:>>1;\n";
    let dg = "template <class T> struct A {};\nA<A<int<:2:>>> x;\n";
    let tg = "template <class T> struct A {};\nA<A<int>??/\n> x;\n";
    let tg_before = "template <class T> struct A {};\nA<A<int??/\n>> x;\n";
    let mac = "#define ID(...) __VA_ARGS__\ntemplate <class T> struct A {};\nID(A<A<int>>) x;\n";
    // (name, source, needle, its offset in the needle to `at`, side, the
    // bound token's offsets from the needle's start, an edit replacing
    // needle-relative bytes, what it gives)
    let split = Refuse(FR8_SPLIT);
    let cases: Vec<Fr8Variant> = vec![
        ("gg-after", gg, ">> x", 1, Side::After, (0, 1), None, split),
        ("gg-before", gg, ">> x", 1, Side::Before, (1, 2), None, split),
        ("ge-after", ge, ">=1", 1, Side::After, (0, 1), None, split),
        ("ge-before", ge, ">=1", 1, Side::Before, (1, 2), None, split),
        ("gge1-after", gge1, ">>=", 1, Side::After, (0, 1), None, split),
        ("gge1-before", gge1, ">>=", 1, Side::Before, (1, 3), None, split),
        ("gge2-after", gge2, ">>=", 2, Side::After, (1, 2), None, split),
        ("gge2-before", gge2, ">>=", 2, Side::Before, (2, 3), None, split),
        ("digraph-gg-after", dg, ">> x", 1, Side::After, (0, 1), None, split),
        ("digraph-gg-before", dg, ">> x", 1, Side::Before, (1, 2), None, split),
        ("digraph-inside-after", n1, ":>>", 1, Side::After, (0, 1), None, Refuse(FR4_INSIDE)),
        ("digraph-inside-before", n1, ":>>", 1, Side::Before, (1, 2), None, Refuse(FR4_INSIDE)),
        ("trigraph-after", tg, ">??/", 1, Side::After, (0, 1), None, split),
        ("trigraph-before", tg, ">??/", 5, Side::Before, (5, 6), None, split),
        ("trigraph-prev-after", tg_before, ">> x", 1, Side::After, (0, 1), None, split),
        ("trigraph-prev-before", tg_before, ">> x", 1, Side::Before, (1, 2), None, split),
        ("macro-after", mac, ">>)", 1, Side::After, (0, 1), None, split),
        ("macro-before", mac, ">>)", 1, Side::Before, (1, 2), None, split),
        // Edges.
        ("gg-edge-lo-before", gg, ">> x", 0, Side::Before, (0, 1), None, Accept),
        ("gg-edge-lo-after", gg, "int>> x", 3, Side::After, (0, 3), None, Accept),
        ("gg-edge-hi-after", gg, ">> x", 2, Side::After, (1, 2), None, Accept),
        ("gg-edge-hi-before", gg, ">> x", 2, Side::Before, (3, 4), None, Accept),
        ("ge-edge-lo-before", ge, ">=1", 0, Side::Before, (0, 1), None, Accept),
        ("ge-edge-hi-after", ge, ">=1", 2, Side::After, (1, 2), None, Accept),
        ("gge1-edge-lo-before", gge1, ">>=", 0, Side::Before, (0, 1), None, Accept),
        ("gge1-edge-hi-after", gge1, ">>=", 3, Side::After, (1, 3), None, Accept),
        ("macro-edge-hi-after", mac, ">>)", 2, Side::After, (1, 2), None, Accept),
        ("n1-after", n1, ":>>", 2, Side::After, (0, 2), None, Accept),
        ("n1-before", n1, ":>>", 2, Side::Before, (2, 3), None, Accept),
        ("digraph-gg-edge-before", dg, ">> x", 0, Side::Before, (0, 1), None, Accept),
        // A split undone by an edit of its second `>`.
        ("gg-undone-after", gg, ">> x", 1, Side::After, (0, 1), Some((1, 2, " >")), Accept),
        ("gg-undone-before", gg, ">> x", 1, Side::Before, (1, 2), Some((1, 2, " >")), Accept),
    ];
    let mut results = Vec::new();
    for &(name, lf, needle, rel, side, (t_lo, t_hi), edit, want) in &cases {
        for text in FR8_TEXTS {
            let mut images = Vec::new();
            for eol in ["\n", "\r\n"] {
                let pre = lf.replace('\n', eol);
                let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
                // Offsets in the LF source, moved past each `\r` added
                // before them (fix round 12: `trigraph-before` had put its
                // offset between a `\r` and its `\n`).
                let n = fr3_find(lf, needle);
                let at = |x: u64| {
                    x + (eol.len() as u64 - 1) * lf[..x as usize].matches('\n').count() as u64
                };
                let ie = ins(at(n + rel), side, 0, (at(n + t_lo), at(n + t_hi)), lit(text));
                let edits: Vec<Edit> =
                    edit.iter().map(|&(lo, hi, by)| rep(at(n + lo), at(n + hi), lit(by))).collect();
                let label = format!("{name} {eol:?} {text}");
                let got = match fr3_image(f, edits, vec![ie], 0) {
                    Ok((img, _)) => {
                        images.push(String::from_utf8(img).unwrap().replace("\r\n", "\n"));
                        Accept
                    }
                    Err(ApplyError::Invalid(m)) => {
                        let cause = [FR8_SPLIT, FR4_INSIDE, FR4_TOKEN]
                            .into_iter()
                            .find(|c| m.contains(c))
                            .unwrap_or_else(|| panic!("{label}: {m}"));
                        Refuse(cause)
                    }
                    Err(e) => panic!("{label}: {e:?}"),
                };
                println!("RES {label}: {got:?}");
                results.push((label.clone(), got));
                assert_eq!(got, want, "{label}");
            }
            if want == Accept {
                assert_eq!(images[0], images[1], "{name} {text}: LF and CRLF differ");
            }
        }
    }
    assert_eq!(results.len(), cases.len() * 4);
    // The accepted comment images compile, and the run stays out of the
    // punctuator.
    let pre = gg;
    let f: &[(&[u8], &[u8])] = &[(a, pre.as_bytes())];
    let g = fr3_find(pre, ">> x");
    for (name, ie, edits, want) in [
        ("edge-lo", ins(g, Side::Before, 0, (g, g + 1), lit("/*INS*/")), vec![], "A<A<int>> x;"),
        (
            "edge-hi",
            ins(g + 2, Side::After, 0, (g + 1, g + 2), lit("/*INS*/")),
            vec![],
            "A<A<int>> x;",
        ),
        (
            "undone",
            ins(g + 1, Side::After, 0, (g, g + 1), lit("/*INS*/")),
            vec![rep(g + 1, g + 2, lit(" >"))],
            "A<A<int> > x;",
        ),
    ] {
        let (img, _) = fr3_image(f, edits, vec![ie], 0).unwrap();
        fr5_clang_e(&format!("fr8-{name}"), &img, &["-std=c++20"], want);
    }
    let f: &[(&[u8], &[u8])] = &[(a, n1.as_bytes())];
    let m = fr3_find(n1, ":>>");
    let ie = ins(m + 2, Side::Before, 0, (m + 2, m + 3), lit("/*INS*/"));
    let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&img),
        "int a[1] = {4};\nbool b = a<:0:>\n/*INS*/\n#line 2\n>1;\n"
    );
    fr5_clang_e("fr8-n1", &img, &["-std=c++20"], "bool b = a<:0:> >1;");
}

/// The set is refused, `Invalid`, with one of `needles` in the message.
fn fr9_refused(
    name: &str,
    files: &[(&[u8], &[u8])],
    edits: Vec<Edit>,
    inss: Vec<InsertEdit>,
    needles: &[&str],
) {
    match fr3_image(files, edits, inss, 0) {
        Err(ApplyError::Invalid(m)) => {
            assert!(needles.iter().any(|n| m.contains(n)), "{name}: {m}");
        }
        Ok((post, _)) => panic!("{name}: not refused: {:?}", String::from_utf8_lossy(&post)),
        Err(e) => panic!("{name}: refused otherwise: {e:?}"),
    }
}

/// The causes of a run refused inside a token of the post-image, or of an
/// insertion refused at the source (§4.2).
const FR9_CAUSES: [&str; 3] = [FR8_SPLIT, FR6_POST, "(spec/edits.md §4.2)"];

/// Fix round 9, WA-i1 (the re-check's `zz_i_q1_lf_cr_splice` and
/// `zz_i_q1_lf_cr_others`): clang reads `\` (or `??/` with trigraphs),
/// `[ \t\f\v]*` and `\n\r` as one line splice, where Kiln and GCC end the
/// splice at the `\n` and read the `\r` as a line ending. So clang reads
/// `n>\⏎␍>1` as `n >> 1`, and FR8 accepted `0` inserted between the two
/// `>`s, an image clang compiled as `n > 0 > 1`. Each shape is refused,
/// with the operand and with a comment, for `>>`, `<<`, `&&` and `||`,
/// a spaced splice and `??/` (trigraphs on); the CRLF control stays
/// refused, and so do splices with a form feed or a vertical tab (fix
/// round 10, SF-j1). A `\⏎␍` between two tokens is accepted, and the image keeps
/// clang's tokens.
#[test]
fn fr9_lf_cr_splice_read_as_clang_reads_it() {
    let path: &[u8] = b"/src/a.cc";
    for text in FR8_TEXTS {
        // Fix round 10, SF-j1: a form feed and a vertical tab in the
        // splice's white space (mutant MQ1 read neither).
        for mid in ["\\\n\r", "\\ \n\r", "??/\n\r", "\\\r\n", "\\ \x0c\n", "\\ \x0b\n\r"] {
            let pre = format!(
                "constexpr int n = 8;\nconstexpr int z = 8 + n>{mid}>1;\n\
                 static_assert(z == 8, \"shift\");\n"
            );
            let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
            let g = fr3_find(&pre, &format!(">{mid}"));
            let ml = mid.len() as u64;
            let g2 = g + 1 + ml;
            let shapes = [
                ("after-at-gt", Side::After, g + 1, (g, g + 1)),
                ("after-at-end", Side::After, g2, (g, g + 1)),
                ("after-mid", Side::After, g + ml, (g, g + 1)),
                ("before-at-gt2", Side::Before, g2, (g2, g2 + 1)),
                ("before-at-gt", Side::Before, g + 1, (g2, g2 + 1)),
            ];
            for (shape, side, at, tok) in shapes {
                let name = format!("gg-{mid:?}-{shape}-{text}");
                fr9_refused(&name, f, vec![], vec![ins(at, side, 0, tok, lit(text))], &FR9_CAUSES);
            }
        }
        for op in ["<", "&", "|", ">"] {
            for mid in ["\\\n\r", "\\ \n\r", "??/\n\r"] {
                let pre =
                    format!("constexpr int a = 2, b = 3;\nconstexpr int z = a {op}{mid}{op} b;\n");
                let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
                let g = fr3_find(&pre, &format!("{op}{mid}"));
                let g2 = g + 1 + mid.len() as u64;
                let after = ins(g + 1, Side::After, 0, (g, g + 1), lit(text));
                let before = ins(g2, Side::Before, 0, (g2, g2 + 1), lit(text));
                for (side, ie) in [("after", after), ("before", before)] {
                    let name = format!("{op}{op}-{mid:?}-{side}-{text}");
                    fr9_refused(&name, f, vec![], vec![ie], &FR9_CAUSES);
                }
            }
        }
    }
    // A `\⏎␍` between two tokens: clang reads `constexpr int`, and each
    // insertion lands between them.
    for mid in ["\\\n\r", "\\ \n\r", "??/\n\r"] {
        let pre = format!("int a = 1;\nconstexpr {mid}int k = 1;\nstatic_assert(k == 1);\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let c = fr3_find(&pre, "constexpr");
        let i = fr3_find(&pre, "int k");
        for text in ["/*INS*/", "inline"] {
            for ie in [
                ins(c + 10, Side::After, 0, (c, c + 9), lit(text)),
                ins(i, Side::Before, 0, (i, i + 3), lit(text)),
            ] {
                let (img, _) = fr3_image(f, vec![], vec![ie], 0)
                    .unwrap_or_else(|e| panic!("between {mid:?} {text}: {e:?}"));
                let name = format!("fr9-between-{}-{text}", mid.len());
                fr3_clang(&name, &[("a.cc", &img)], &["-std=c++20", "-trigraphs"]);
                let (_scratch, e) = fr4_preprocess(&name, &img, &["-std=c++20", "-trigraphs"]);
                let want = format!("constexpr {} int k = 1;", text.replace("/*INS*/", ""));
                assert!(fr5_tokens(&e).contains(&fr5_tokens(&want)), "{name}: {e:?}");
            }
        }
    }
}

/// Fix round 9, WA-i1's class beyond punctuators, and the source checks
/// read the wide splice too: an identifier, a number, a string and a line
/// comment that clang continues through a `\⏎␍`, and a block comment that
/// clang closes at `*\⏎␍/`, so that `+ 2` after it is code in the gap of
/// an insertion. Each is refused; with the narrow reading alone each was
/// accepted.
#[test]
fn fr9_lf_cr_splice_continues_elements() {
    let path: &[u8] = b"/src/a.cc";
    for text in FR8_TEXTS {
        for mid in ["\\\n\r", "??/\n\r"] {
            let ml = mid.len() as u64;
            for (fam, pre, needle) in [
                ("ident", format!("int ab = 1;\nint z = a{mid}b;\n"), "a"),
                ("num", format!("int z = 1{mid}0;\n"), "1"),
            ] {
                let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
                let g = pre.rfind(&format!("{needle}{mid}")).unwrap() as u64;
                let g2 = g + 1 + ml;
                for (side, ie) in [
                    ("after", ins(g + 1, Side::After, 0, (g, g + 1), lit(text))),
                    ("before", ins(g2, Side::Before, 0, (g2, g2 + 1), lit(text))),
                ] {
                    let name = format!("{fam}-{mid:?}-{side}-{text}");
                    fr9_refused(&name, f, vec![], vec![ie], &FR9_CAUSES);
                }
            }
            let pre = format!("const char *s = \"ab{mid}cd\";\n");
            let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
            let c = fr3_find(&pre, "cd");
            let ie = ins(c, Side::Before, 0, (c, c + 2), lit(text));
            fr9_refused(&format!("str-{mid:?}-{text}"), f, vec![], vec![ie], &FR9_CAUSES);
            let pre = format!("int a = 1; // c{mid}int b = 2;\nint c = 3;\n");
            let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
            let c = fr3_find(&pre, "int b");
            let ie = ins(c, Side::Before, 0, (c, c + 3), lit(text));
            fr9_refused(&format!("lcmt-{mid:?}-{text}"), f, vec![], vec![ie], &FR9_CAUSES);
        }
        let pre = "int a = 1 /* x *\\\n\r/ + 2 /* */;\n";
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let one = fr3_find(pre, "1 /*");
        let semi = fr3_find(pre, ";");
        for (side, ie) in [
            ("after", ins(semi, Side::After, 0, (one, one + 1), lit(text))),
            ("before", ins(one + 1, Side::Before, 0, (semi, semi + 1), lit(text))),
        ] {
            fr4_refused(&format!("gap-{side}-{text}"), f, vec![], vec![ie], 0, FR4_TOKEN);
        }
    }
}

/// Fix round 9, SF-i1 (the re-check's `zz_i_q3_in_text_level`): the
/// check on an insertion's own text. I2 sits before the `>` of `w = 2 >1`,
/// which the root accepts; I1's text is `q = 8 + n>`, a copy of `>1` that
/// carries I2, and `;`, so I2 lands between the two `>`s of the text's
/// `>>`. The set is refused with the split's cause; with the check on
/// insertion texts removed (mutant IQ1) it built `8 + n>⏎0⏎>1;`, which
/// clang reads `8 + n > 0 > 1`. Each insertion alone builds.
#[test]
fn fr9_insertion_text_is_checked() {
    let path: &[u8] = b"/src/a.cc";
    let pre = "constexpr int n = 8;\nconstexpr int w = 2 >1;\nconstexpr int y = 0;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let g = fr3_find(pre, ">1;");
    let y = fr3_find(pre, "constexpr int y");
    for text in FR8_TEXTS {
        let i2 = ins(g, Side::Before, 0, (g, g + 1), lit(text));
        let i1 = ins(
            y,
            Side::Before,
            0,
            (y, y + 9),
            vec![fr5_lit("constexpr int q = 8 + n>"), fr5_cp(0, g, g + 2), fr5_lit(";")],
        );
        fr4_refused(&format!("both-{text}"), f, vec![], vec![i1.clone(), i2.clone()], 0, FR8_SPLIT);
        fr3_image(f, vec![], vec![i2], 0).unwrap_or_else(|e| panic!("I2 alone: {e:?}"));
        fr3_image(f, vec![], vec![i1], 0).unwrap_or_else(|e| panic!("I1 alone: {e:?}"));
    }
}

/// Fix round 9 part b: a directive that clang sees and the narrow reading
/// does not. In `int a = 1 /* x *\⏎␍/⏎#define X 1⏎/* */;` clang closes the
/// first comment at `*\⏎␍/`, so `#define X 1` is a directive between `1`
/// and `;`. The narrow reading (Kiln's) sees one comment there. An
/// insertion bound after `1` and placed before `;`, or bound to `;` and
/// placed after `1`, has that directive in its gap (§4.2, decision 4):
/// refused, for each text. Controls: the CRLF form, where both readings
/// close the comment, stays refused; a gap of two plain comments stays
/// accepted, and clang compiles its images.
///
/// And text after a run that clang reads as a directive: `int a = 1;\⏎␍`
/// then `#define X 1`. Clang joins the two lines, so `#define` is not a
/// directive there; a run after `;` puts it at a line start, behind the
/// splice, where clang reads one. Refused (`starts_directive` under the
/// wide reading); the CRLF form, a directive start for both readings,
/// stays refused. WP-390: inline for the plain text `0`: the run starts no
/// line, the bytes after it are the pre-image's, read as before, and the
/// set is accepted; the comment keeps its own line and is still refused.
#[test]
fn fr9b_directive_only_clang_sees_refused() {
    const DIR: &str = "a preprocessing directive lies between the insertion offset";
    let path: &[u8] = b"/src/a.cc";
    let gap_cases = |pre: &str, text: &str| {
        let one = fr3_find(pre, "1 /*");
        let semi = fr3_find(pre, ";");
        [
            ("after-one", ins(semi, Side::After, 0, (one, one + 1), lit(text))),
            ("before-semi", ins(one + 1, Side::Before, 0, (semi, semi + 1), lit(text))),
        ]
    };
    for text in ["* 3", "/*INS*/", "+ X"] {
        for eol in ["\n\r", "\r\n"] {
            let pre = format!("int a = 1 /* x *\\{eol}/\n#define X 1\n/* */;\n");
            let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
            for (shape, ie) in gap_cases(&pre, text) {
                fr4_refused(&format!("gap-{eol:?}-{shape}-{text}"), f, vec![], vec![ie], 0, DIR);
            }
        }
        let pre = "int a = 1 /* x */ /* */;\n";
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        for (shape, ie) in gap_cases(pre, text) {
            let (img, _) = fr3_image(f, vec![], vec![ie], 0)
                .unwrap_or_else(|e| panic!("control-{shape}-{text}: {e:?}"));
            if text != "+ X" {
                fr3_clang(&format!("fr9b-control-{shape}"), &[("a.cc", &img)], &["-std=c++20"]);
            }
        }
    }
    for eol in ["\n\r", "\r\n"] {
        let pre = format!("int a = 1;\\{eol}#define X 1\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let semi = fr3_find(&pre, ";");
        for text in FR8_TEXTS {
            let ie = ins(semi + 1, Side::After, 0, (semi, semi + 1), lit(text));
            let label = format!("line-{eol:?}-{text}");
            if text == "0" {
                let (img, _) =
                    fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{label}: {e:?}"));
                let s = semi as usize + 1;
                let want = format!("{} 0 {}", &pre[..s], &pre[s..]);
                assert_eq!(String::from_utf8_lossy(&img), want, "{label}");
            } else {
                fr4_refused(&label, f, vec![], vec![ie], 0, FR4_LINE);
            }
        }
    }
}

/// The cause of an offset between the `\r` and the `\n` of a CRLF (fix
/// round 12, SF-l1).
const FR12_CRLF: &str = "between the `\\r` and the `\\n` of a line ending";

/// The cause of a run refused inside a directive of the post-image, and of
/// an insertion with a directive in its gap.
const FR10_DIRS: [&str; 2] = [
    "inside a preprocessing directive of the post-image",
    "a preprocessing directive lies between the insertion offset",
];

/// Fix round 10, WA-j1 (the re-check's `q1-prefix-*` and `q1-udl-*`): an
/// encoding prefix (`L`, `u`, `U`, `u8`) and the string or character
/// literal right after it are one token for clang, and so are a literal
/// and its ud-suffix (C++11 and later). FR9 lexed them as two and accepted
/// `,` between them: `f(L"x")` became `f(L, "x")`, which clang compiled
/// with another overload. Each cut is refused, also through a splice, and
/// so is a cut of a pp-number before a universal character name (its
/// ud-suffix). The whole literal takes an insertion after it, and clang
/// compiles the image. Look-alikes that are no prefix (`Lx`, `l`, `U8`,
/// `u8L`, `LL`) are an identifier and a literal, and a digit after a
/// literal is no suffix: each takes an insertion between the two. Fix
/// round 11 (SF-k1) adds suffixes with no `_`: `"x"s`, `"x"sv`, `u8"a"s`,
/// `R"(a)"s` and `'a'x`.
#[test]
fn fr10_prefixed_literals_and_ud_suffixes_are_one_token() {
    let path: &[u8] = b"/src/a.cc";
    let decls = "constexpr int operator\"\"_s(const char *, decltype(sizeof 0)) { return 1; }\n\
                 constexpr int operator\"\"_c(char) { return 2; }\n\
                 constexpr int operator\"\"s(const char *, decltype(sizeof 0)) { return 3; }\n\
                 constexpr int operator\"\"sv(const char *, decltype(sizeof 0)) { return 4; }\n\
                 constexpr int operator\"\"s(const char8_t *, decltype(sizeof 0)) { return 5; }\n";
    for (k, (lit_, cut)) in [
        ("L\"x\"", 1),
        ("u\"x\"", 1),
        ("U\"x\"", 1),
        ("u8\"x\"", 2),
        ("L'x'", 1),
        ("u'x'", 1),
        ("U'x'", 1),
        ("u8'x'", 2),
        ("L\\\n\"x\"", 1),
        ("u8\\\n'x'", 2),
        ("\"ab\"_s", 4),
        ("'a'_c", 3),
        ("R\"(x)\"_s", 6),
        ("\"ab\"\\\n_s", 4),
        ("u8\"ab\"_s", 6),
        ("L'a'_c", 4),
        // Fix round 11, SF-k1 (mutant MK1 joined only `_`, UCN and UTF-8
        // suffixes): a suffix that starts with an ASCII letter.
        ("\"x\"s", 3),
        ("\"x\"sv", 3),
        ("\"x\"sv", 4),
        ("u8\"a\"s", 5),
        ("R\"(a)\"s", 6),
        ("'a'x", 3),
    ]
    .into_iter()
    .enumerate()
    {
        let pre = format!("{decls}auto v = {lit_};\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let lo = fr3_find(&pre, "= ") + 2;
        let hi = pre.rfind(';').unwrap() as u64;
        let c = lo + cut;
        for text in [",", "/*INS*/"] {
            for (side, ie) in [
                ("after", ins(c, Side::After, 0, (lo, c), lit(text))),
                ("before", ins(c, Side::Before, 0, (c, hi), lit(text))),
            ] {
                fr9_refused(&format!("{lit_:?}-{side}-{text}"), f, vec![], vec![ie], &FR9_CAUSES);
            }
        }
        // `u8"ab"_s` and `L'a'_c` name no operator declared here. Clang
        // reads `'a'x` as `'a'` and `x`, an error by default (a suffix with
        // no `_` that is not a standard one, `reserved-user-defined-literal`):
        // apply's one token only refuses more.
        let ie = ins(hi, Side::After, 0, (lo, hi), lit("/*INS*/"));
        let (img, _) =
            fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{lit_:?} whole: {e:?}"));
        if !matches!(lit_, "u8\"ab\"_s" | "L'a'_c" | "'a'x") {
            let args = ["-std=c++20", "-Wno-user-defined-literals"];
            fr3_clang(&format!("fr10-lit-{k}"), &[("a.cc", &img)], &args);
        }
    }
    let pre = "auto v = 1_\\u00e9;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let lo = fr3_find(pre, "1_");
    let ie = ins(lo + 2, Side::After, 0, (lo, lo + 2), lit("/*INS*/"));
    fr9_refused("pp-number-ucn", f, vec![], vec![ie], &FR9_CAUSES);
    for (k, (id, lit_)) in
        [("Lx", "\"y\""), ("l", "\"y\""), ("U8", "\"y\""), ("u8L", "\"y\""), ("LL", "'y'")]
            .into_iter()
            .enumerate()
    {
        let pre = format!("#define {id}\nauto v = {id}{lit_};\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let lo = fr3_find(&pre, "= ") + 2;
        let c = lo + id.len() as u64;
        let hi = c + lit_.len() as u64;
        for ie in [
            ins(c, Side::After, 0, (lo, c), lit("/*INS*/")),
            ins(c, Side::Before, 0, (c, hi), lit("/*INS*/")),
        ] {
            let (img, _) =
                fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{id}: {e:?}"));
            fr3_clang(&format!("fr10-not-prefix-{k}"), &[("a.cc", &img)], &["-std=c++20"]);
        }
    }
    let pre = "const char *s[] = {\"x\"1};\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let q = fr3_find(pre, "1}");
    let ie = ins(q, Side::Before, 0, (q, q + 1), lit("/*INS*/"));
    fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("digit after a literal: {e:?}"));
}

/// Fix round 10, WA-j2 and OR-j1 (the re-check's `q1-lead-*`, `q2-sd-*`,
/// `x-if0-*` and `xb-*`): white space clang skips besides `[ \t\f\v]`.
/// That is a NUL, Unicode white space (clang 19's set; here U+00A0, U+2003
/// and U+3000) in UTF-8 or as a universal character name (` `,
/// `\U000000A0`, `\u{A0}`, `\N{NO-BREAK SPACE}`), and a BOM at the start
/// of the file. A `#` or `%:` behind it at a line start begins a directive
/// (clang compiles the source, `X` defined), which FR9 read as code: it
/// accepted text after the directive's `1` or `X`, and `|| 1` after `#if
/// 0`. Each is refused, as is text after a run that then begins such a
/// directive. Unicode white space ends an identifier and a pp-number, so
/// an insertion right after one is accepted, and clang compiles the image.
/// In a BOM file the first token and a line-1 directive take an insertion
/// as in a file without one, and the images compile; an offset before or
/// inside the BOM is refused (text there would move the BOM off the
/// start, where clang rejects it). WP-390: inline for plain text after
/// `;` (the directive-like text stays mid-line, accepted; a run of its own
/// lines is still refused); #line fallback for a run bound to a directive
/// (inline, the text would end or join the directive).
#[test]
#[allow(clippy::too_many_lines, reason = "one table of white space shapes")]
fn fr10_white_space_clang_skips() {
    let path: &[u8] = b"/src/a.cc";
    let leads = [
        "\0",
        "\u{a0}",
        "\u{2003}",
        "\u{3000}",
        "\\u00A0",
        "\\U000000A0",
        "\\u{A0}",
        "\\N{NO-BREAK SPACE}",
        "\\N{IDEOGRAPHIC SPACE}",
    ];
    for (k, lead) in leads.into_iter().enumerate() {
        for (j, dir) in ["#define X 1", "%:define X 1"].into_iter().enumerate() {
            let pre = format!("int q;\n{lead}{dir}\nint a = X;\n");
            let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
            let one = fr3_find(&pre, "1\n");
            let x = fr3_find(&pre, "X 1");
            for (shape, ie) in [
                ("after-one", ins(one + 1, Side::After, 0, (one, one + 1), lit("int b = 2;"))),
                ("after-x", ins(x + 1, Side::After, 0, (x, x + 1), lit("int b = 2;"))),
            ] {
                fr9_refused(&format!("{lead:?}-{dir}-{shape}"), f, vec![], vec![ie], &FR10_DIRS);
            }
            fr3_clang(&format!("fr10-lead-{k}-{j}"), &[("a.cc", pre.as_bytes())], &["-std=c++23"]);
        }
        let pre = format!("int a = 1; {lead}#define Y 1\nint b;\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let semi = fr3_find(&pre, ";");
        let ie = ins(semi + 1, Side::After, 0, (semi, semi + 1), lit("int c;"));
        let (img, _) =
            fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{lead:?}-line: {e:?}"));
        let s = semi as usize + 1;
        assert_eq!(String::from_utf8_lossy(&img), format!("{} int c;{}", &pre[..s], &pre[s..]));
        fr4_mid_line(&format!("{lead:?}-line"), &img, "#define Y");
        let ie = ins(semi + 1, Side::After, 0, (semi, semi + 1), lit("/* c */"));
        fr4_refused(&format!("{lead:?}-line"), f, vec![], vec![ie], 0, FR4_LINE);
        let pre = format!(
            "int q;\n{lead}#if 0\nconstexpr int a = 1;\n#else\nconstexpr int a = 2;\n#endif\n"
        );
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let z = fr3_find(&pre, "0\n");
        let ie = ins(z + 1, Side::After, 0, (z, z + 1), lit("|| 1"));
        fr9_refused(&format!("{lead:?}-if0"), f, vec![], vec![ie], &FR10_DIRS);
    }
    for (k, sp) in ["\u{a0}", "\u{3000}", "\\u00A0", "\\N{EM SPACE}", "\0"].into_iter().enumerate()
    {
        let pre = format!(
            "constexpr int a = 1, b = 2;\nconstexpr int z = a{sp}+ b;\n\
             constexpr int y = 1{sp}+ b;\nstatic_assert(z == 3 && y == 3);\n"
        );
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let a = fr3_find(&pre, "= a") + 2;
        let one = pre.rfind("= 1").unwrap() as u64 + 2;
        for text in ["/*INS*/", "* 1"] {
            for (shape, ie) in [
                ("ident", ins(a + 1, Side::After, 0, (a, a + 1), lit(text))),
                ("number", ins(one + 1, Side::After, 0, (one, one + 1), lit(text))),
            ] {
                let (img, _) = fr3_image(f, vec![], vec![ie], 0)
                    .unwrap_or_else(|e| panic!("{sp:?} {shape} {text}: {e:?}"));
                fr3_clang(&format!("fr10-ends-{k}-{shape}"), &[("a.cc", &img)], &["-std=c++23"]);
            }
        }
    }
    let bom = "\u{feff}";
    let pre = format!("{bom}int a = 1;\nint c = a;\n");
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    for ie in [
        ins(3, Side::Before, 0, (3, 6), lit("int b = 2;")),
        ins(6, Side::After, 0, (3, 6), lit("/*INS*/")),
    ] {
        let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("bom: {e:?}"));
        assert!(img.starts_with(bom.as_bytes()), "{:?}", String::from_utf8_lossy(&img));
        fr3_clang("fr10-bom-int", &[("a.cc", &img)], &["-std=c++20"]);
    }
    for at in 0..3 {
        let ie = ins(at, Side::Before, 0, (3, 6), lit("int b = 2;"));
        fr9_refused(&format!("bom-at-{at}"), f, vec![], vec![ie], &[FR4_TOKEN, FR4_INSIDE]);
    }
    for (k, dir) in ["#pragma once\n", "#ifndef G\n#define G\n#endif\n"].into_iter().enumerate() {
        let pre = format!("{bom}{dir}int a = 1;\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let dh = 3 + dir.find('\n').unwrap() as u64;
        let ie = ins(3, Side::Before, 0, (3, dh), lit("int b;"));
        let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{dir}: {e:?}"));
        assert_eq!(
            String::from_utf8_lossy(&img),
            format!("{bom}int b;\n#line 1\n{dir}int a = 1;\n"),
            "bom-dir-{k}"
        );
        fr3_clang(&format!("fr10-bom-dir-{k}"), &[("a.cc", &img)], &["-std=c++20"]);
        let ie = ins(dh, Side::After, 0, (3, dh), lit("int b;"));
        let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{dir}: {e:?}"));
        let (line, rest) = dir.split_at(dh as usize - 3);
        assert_eq!(
            String::from_utf8_lossy(&img),
            format!("{bom}{line}\nint b;\n#line 2{rest}int a = 1;\n"),
            "bom-dir-after-{k}"
        );
        fr3_clang(&format!("fr10-bom-dir-after-{k}"), &[("a.cc", &img)], &["-std=c++20"]);
    }
    // Fix round 11, SF-k2 (mutant MK2 read Unicode white space as a token,
    // the re-check's `k6-nbsp-dir-at3` and `k7-nbsp-dir-at-line-start`): a
    // no-break space between the offset and a directive bound `before` is
    // white space, in a BOM file at offset 3 and at a line start.
    for (k, (lead, dir)) in
        [(bom, "\u{a0}#define G 1\n"), ("int q;\n", "\u{a0}#define G 1\n")].into_iter().enumerate()
    {
        let pre = format!("{lead}{dir}int a = G;\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let at = lead.len() as u64;
        let (h, dh) = (fr3_find(&pre, "#"), fr3_find(&pre, "\nint a"));
        let ie = ins(at, Side::Before, 0, (h, dh), lit("int b;"));
        let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{k}: {e:?}"));
        let n = lead.matches('\n').count() + 1;
        assert_eq!(
            String::from_utf8_lossy(&img),
            format!("{lead}int b;\n#line {n}\n{dir}int a = G;\n")
        );
        fr3_clang(&format!("fr11-nbsp-dir-{k}"), &[("a.cc", &img)], &["-std=c++23"]);
    }
}

/// Fix round 10, WA-j3 (the re-check's `q1-bcnul-*`): clang's
/// `isEndOfBlockCommentWithEscapedNewLine` skips NULs as well as
/// horizontal white space between the `\` (or `??/`) and the line ending,
/// so `*\<NUL>⏎/` closes a block comment for clang, and `+ 2` after it is
/// code, in the gap of an insertion bound after `1` and placed before `;`
/// (or bound to `;` and placed after `1`). Kiln's `block_comment` keeps
/// the comment open (the narrow reading). Refused for each shape; the
/// controls `*<NUL>/` (no splice) and `*\<NUL>⏎⏎/` (two line endings)
/// close nothing for clang either: accepted, and clang compiles them.
#[test]
fn fr10_nul_in_a_block_comment_closer() {
    let path: &[u8] = b"/src/a.cc";
    for mid in ["\\\0\n", "\\ \0\t\n", "\\\0\r\n", "\\\0\n\r", "\\\0\r", "\\\0\n\\\0\n", "??/\0\n"]
    {
        let pre = format!("constexpr int a = 1 /* x *{mid}/ + 2 /* */;\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let one = fr3_find(&pre, "1 /*");
        let semi = fr3_find(&pre, ";");
        for text in ["* 3", "/*INS*/"] {
            for (side, ie) in [
                ("after", ins(semi, Side::After, 0, (one, one + 1), lit(text))),
                ("before", ins(one + 1, Side::Before, 0, (semi, semi + 1), lit(text))),
            ] {
                fr4_refused(&format!("{mid:?}-{side}-{text}"), f, vec![], vec![ie], 0, FR4_TOKEN);
            }
        }
    }
    for (k, mid) in ["\0", "\\\0\n\n"].into_iter().enumerate() {
        let pre = format!("constexpr int a = 1 /* x *{mid}/ + 2 /* */;\nstatic_assert(a == 1);\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let one = fr3_find(&pre, "1 /*");
        let semi = fr3_find(&pre, ";");
        for ie in [
            ins(semi, Side::After, 0, (one, one + 1), lit("* 1")),
            ins(one + 1, Side::Before, 0, (semi, semi + 1), lit("* 1")),
        ] {
            let (img, _) =
                fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{mid:?}: {e:?}"));
            fr3_clang(&format!("fr10-bc-control-{k}"), &[("a.cc", &img)], &["-std=c++20"]);
        }
    }
}

/// Fix round 10, SF-j2 and MQ3. A comment before a `#` at a line start
/// leaves the line start, so `/* c */ #define X 1` is a directive for
/// clang and Kiln: text inserted after `1` or after `X` is refused (mutant
/// MQ2 let the comment end the line start). And a directive only the
/// narrow reading (Kiln's and GCC's) sees: in `int a = 1; // c \⏎␍#define
/// X 1`, clang continues the comment through `\⏎␍`, while Kiln ends the
/// splice at the `\n` and the comment at the `\r`, so that `#define X 1`
/// is a directive between `;` and its line's end. An insertion bound after
/// `;` and placed at that line's end has it in its gap: refused (mutant
/// MQ3 made the source checks of a `\n\r` file under clang's reading
/// alone). Without the `\r` neither reading sees a directive there, and
/// the insertion is accepted.
#[test]
fn fr10_comment_before_a_hash_and_a_directive_only_kiln_sees() {
    let path: &[u8] = b"/src/a.cc";
    for (k, lead) in ["/* c */ ", "/* c */", "/**/ /* d */ "].into_iter().enumerate() {
        let pre = format!("int q;\n{lead}#define X 1\nint a = X;\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let one = fr3_find(&pre, "1\n");
        let x = fr3_find(&pre, "X 1");
        for (shape, ie) in [
            ("after-one", ins(one + 1, Side::After, 0, (one, one + 1), lit("int b = 2;"))),
            ("after-x", ins(x + 1, Side::After, 0, (x, x + 1), lit("int b = 2;"))),
        ] {
            fr9_refused(&format!("{lead:?}-{shape}"), f, vec![], vec![ie], &FR10_DIRS);
        }
        fr3_clang(&format!("fr10-comment-hash-{k}"), &[("a.cc", pre.as_bytes())], &["-std=c++20"]);
    }
    for eol in ["\n\r", "\n"] {
        let pre = format!("int a = 1; // c \\{eol}#define X 1\nint b = a;\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let semi = fr3_find(&pre, ";");
        let end = fr3_find(&pre, "1\nint b") + 1;
        let ie = ins(end, Side::After, 0, (semi, semi + 1), lit("int c = 3;"));
        if eol == "\n\r" {
            fr9_refused("narrow-only", f, vec![], vec![ie], &FR10_DIRS[1..]);
        } else {
            let (img, _) =
                fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("control: {e:?}"));
            fr3_clang("fr10-narrow-control", &[("a.cc", &img)], &["-std=c++20"]);
        }
    }
}

/// The three insertions of a fix round 11 directive probe around `op` on
/// the directive's second line (` /* c⏎*/ + 1`): `/*INS*/` before and
/// after `op`, and `int c = 3;` after the `1` that follows it.
fn fr11_three(pre: &str, op: &str) -> [(&'static str, InsertEdit); 3] {
    let o = fr3_find(pre, op);
    let n = op.len() as u64;
    [
        ("before-op", ins(o, Side::Before, 0, (o, o + n), lit("/*INS*/"))),
        ("after-op", ins(o + n, Side::After, 0, (o, o + n), lit("/*INS*/"))),
        ("after-1", ins(o + n + 2, Side::After, 0, (o + n + 1, o + n + 2), lit("int c = 3;"))),
    ]
}

/// Fix round 11, WA-k1 (the re-check's `k5-*`): `directive_end` read
/// literals with its own logic, apart from `scan`'s readers. It read a raw
/// string as an ordinary one that ends at the line's end, and the `'` of a
/// digit separator as a quote, so it ended a directive at its first line
/// where clang continues it: through a raw string over lines (`#define X
/// R"(` … `)"`, text inserted inside it changed the string), or through a
/// comment after `R"(a"b)"` or `1'000` (`/* c⏎*/ + 1` is part of the
/// directive). It now reads each element with `scan`'s readers. Each
/// shape is refused, for each raw prefix and delimiter (one of 16
/// characters, a `"`, a `$`), a raw string with a ud-suffix, through a
/// splice, holding `//`, `'` or `"`; digit separators in decimal, hex,
/// binary, floating and hex floating pp-numbers, with a ud-suffix and
/// through splices; prefixed character and string literals holding the
/// other quote; ud-suffixes (`"a"_s`, `"a"sv`); and a raw string after a
/// literal (`"a"R"(b'c)"`, two literals, not a literal and its suffix).
/// The control without the separator stays refused. A `//` after a raw
/// string, a `/*` inside one and a `//` after one holding a `"` end the
/// directive at its first line: accepted, and clang compiles the images.
#[test]
fn fr11_directive_end_reads_literals_as_scan_does() {
    let path: &[u8] = b"/src/a.cc";
    let refused = |name: &str, pre: &str, ie: InsertEdit| {
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        fr9_refused(name, f, vec![], vec![ie], &FR10_DIRS);
    };
    for (m, open) in [("R", "R\"("), ("u8R", "u8R\"("), ("LR", "LR\"("), ("Rd", "R\"d(")] {
        let close = if m == "Rd" { ")d\"" } else { ")\"" };
        let pre = format!("#define X {open}\nint b = 2;\n{close}\nint a = 1;\n");
        let two = fr3_find(&pre, "2;");
        let ib = fr3_find(&pre, "int b");
        refused(
            &format!("k5-raw-{m}-after2"),
            &pre,
            ins(two + 1, Side::After, 0, (two, two + 1), lit("/*INS*/")),
        );
        refused(
            &format!("k5-raw-{m}-aftersemi"),
            &pre,
            ins(two + 2, Side::After, 0, (two + 1, two + 2), lit("int c = 3;")),
        );
        refused(
            &format!("k5-raw-{m}-beforeint"),
            &pre,
            ins(ib, Side::Before, 0, (ib, ib + 3), lit("int c = 3;")),
        );
    }
    let pre = "#define X R\"(a\"b)\" /* c\n*/ + 1\nconstexpr const char* x = X;\nint a = 1;\n";
    for (shape, ie) in &fr11_three(pre, "+")[..2] {
        refused(&format!("k5-rawq-comment-{shape}"), pre, ie.clone());
    }
    for (m, d) in
        [("define", "#define N 1'000"), ("if", "#if 1'000 > 2"), ("hex", "#define N 0x1'0")]
    {
        let pre = format!("{d} /* c\n*/ + 1\nconstexpr int n = 1;\n#if 1\n#endif\n");
        let pre = if m == "if" {
            pre.replace("+ 1\n", "+ 1\nconstexpr int k = 1;\n#endif\n")
        } else {
            pre
        };
        for (shape, ie) in fr11_three(&pre, "+") {
            refused(&format!("k5-sep-{m}-{shape}"), &pre, ie);
        }
    }
    let pre = "#define N 1000 /* c\n*/ + 1\nconstexpr int n = N;\n";
    refused("k5-nosep-before-op", pre, fr11_three(pre, "+")[0].1.clone());
    for body in [
        "#define X uR\"(a)\"",
        "#define X UR\"(a)\"",
        "#define X R\"abcdefghijklmnop(a)abcdefghijklmnop\"",
        "#define X R\"\"(a)\"\"",
        "#define X R\"$(a)$\"",
        "#define X R\"(a)\"_s",
        "#define X R\\\n\"(a)\"",
        "#define X R\"(a//b)\"",
        "#define X R\"(a'b)\"",
        "#define X R\"(a\"b)\" R\"(c'd)\"",
        "#define N 0b1'0",
        "#define N 1'0.5",
        "#define N 1.5'0e+1'0",
        "#define N .5'0",
        "#define N 0x1'0.8p+1'0",
        "#define N 1'0_km",
        "#define N 1\\\n'0",
        "#define N 1'\\\n0",
        "#define C u8'a'",
        "#define C L'\\''",
        "#define C u'\"'",
        "#define C U'\\\\'",
        "#define C '\"'",
        "#define C \"'\"",
        "#define C L\"'\"",
        "#define C x1'b'",
        "#define S \"a\"_s",
        "#define S 'a'_c",
        "#define S \"a\"sv",
        "#define S u8\"a\"_s",
        "#define S \"a\"R\"(b'c)\"",
    ] {
        let pre = format!("{body} /* c\n*/ + 1\nint z = 0;\n");
        for (shape, ie) in fr11_three(&pre, "+") {
            refused(&format!("{body:?}-{shape}"), &pre, ie);
        }
    }
    for (k, pre) in [
        "#define X R\"(a)\" // c\nint b = 2;\n",
        "#define X R\"(a/*b)\" + 1\nint b = 2;\n",
        "#define X R\"(a\"b)\" // c\nint b = 2;\n",
    ]
    .into_iter()
    .enumerate()
    {
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let ib = fr3_find(pre, "int b");
        let ie = ins(ib, Side::Before, 0, (ib, ib + 3), lit("int c = 3;"));
        let (img, _) =
            fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{pre:?}: {e:?}"));
        fr3_clang(&format!("fr11-raw-control-{k}"), &[("a.cc", &img)], &["-std=c++20"]);
    }
}

/// Fix round 11, variants of WA-k1 found by this round's own probes
/// (`zz_r11_directive_bodies`). Clang reads two things in a directive
/// differently from code, and `directive_end` takes the later end of
/// each pair:
///
/// - A header name: after `#include`, `#include_next`, `#import` (`%:`
///   too, and a comment before it), after `__has_include`,
///   `__has_include_next` and `__has_embed` (or their `(`) in `#if`,
///   after `#pragma GCC dependency`, and as either argument of `#pragma
///   include_alias` (MS extensions), `<a'b.h>` is one token, so a `/*`
///   after it opens a comment that continues the directive. Apply read
///   the `'` as a character literal to the line's end, and accepted text
///   on the second line, which clang reads as part of the directive
///   (`#if __has_include(<a'c.h>) /* c⏎*/ || 1` is true for clang).
/// - Digit separators exist in C++14 and later and C23 only: in C++11,
///   `#define N 1'0 '` is `1` and the character literal `'0 '`, and a
///   comment after it continues the directive.
///
/// Each is refused. Where clang reads a `'` after an identifier as a
/// literal, or `<` with no `>` after it as a punctuator (`#if 1 <a'b`),
/// the directive ends at its first line, and the insertions on the
/// second line are accepted. (Until fix round 12, `<a'b.h>` as the second
/// name of `#include` was read as a punctuator only and accepted; it is
/// read both ways now, WA-l1. Round 12 read it both ways in `#define` too;
/// fix round 13 reads it as clang does there, a punctuator.) In a skipped
/// group
/// (`#if 0`) and in `#warning`, clang ends the directive at the first line
/// too, but apply reads the header name or the comment, so it refuses
/// (conservative).
#[test]
fn fr11_header_names_and_both_separator_readings() {
    let path: &[u8] = b"/src/a.cc";
    let tail = " /* c\n*/ + 1\nint z = 0;\n";
    let tail_if = " /* c\n*/ || 1\n#define Y 1\n#endif\nint z = 0;\n";
    for (body, tail, op) in [
        ("#include <a'b.h>", tail, "+"),
        ("#include <a\"b.h>", tail, "+"),
        ("#include <a//b.h>", tail, "+"),
        ("#include_next <a'b.h>", tail, "+"),
        ("#import <a'b.h>", tail, "+"),
        ("%:include <a'b.h>", tail, "+"),
        ("#include /* x */ <a'b.h>", tail, "+"),
        ("#pragma GCC dependency <a'b.h>", tail, "+"),
        ("#pragma include_alias(<a'b.h>, <a'c.h>)", tail, "+"),
        ("#pragma include_alias(<x.h>, <a'b.h>)", tail, "+"),
        ("#define N 1'0 '", tail, "+"),
        ("#if __has_include(<a'c.h>)", tail_if, "||"),
        ("#if __has_include_next(<a'c.h>)", tail_if, "||"),
        ("#if __has_embed(<a'c.h>)", tail_if, "||"),
        ("#if 1'0 > 2", tail_if, "||"),
        ("#if 0\n#include <a'b.h>", " /* c\n*/ + 1\n#endif\nint z = 0;\n", "+"),
        ("#warning a", tail, "+"),
        // Fix round 12 (WA-l1): every `<` with a `>` after it on its line
        // is read as a header name too, so this is refused now
        // (conservative: clang reads `<` here as a punctuator).
        ("#include <a.h> <a'b.h>", tail, "+"),
    ] {
        let pre = format!("{body}{tail}");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        for (shape, ie) in fr11_three(&pre, op) {
            fr9_refused(&format!("{body:?}-{shape}"), f, vec![], vec![ie], &FR10_DIRS);
        }
    }
    // Fix round 13: never in a `#define`, whose body clang lexes as
    // tokens, so `'b.h> /* c` is a character literal cut off at the line's
    // end, and the directive ends there (fix round 12 refused these).
    for body in
        ["#define A x1'000", "#if 1 <a'b", "#define H <a'b.h>", "#define H __has_include(<a'b.h>)"]
    {
        let pre = format!("{body}{tail}");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        for (shape, ie) in fr11_three(&pre, "+") {
            fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{body:?}-{shape}: {e:?}"));
        }
    }
}

/// Fix round 11, variants of WA-k1 in `raw_string_end` (this round's
/// `zz_r11_raw_lines`). A raw string's delimiter is at most 16 characters
/// of `!` to `~` other than `(`, `)` and `\`, a `"` included, as clang
/// reads it. With no `(` after it, clang reads one token from the
/// delimiter to the next `"` (or the file's end), where apply read an
/// ordinary string to the line's end. In a skipped group that token can
/// cover a `#else` (`#if 0⏎R"a b⏎#else⏎// "`: no `#else` for clang), so
/// text with a `"` inserted before that `#else` changes which group is
/// kept. A delimiter of a byte clang rejects (`é`, a control character)
/// ends at it too, so the `#else` after it is a directive, and an
/// insertion before it is accepted (apply read a raw string to `)é"`).
/// And a word that is a prefix right before a quote, after a literal,
/// begins a new literal (`"a"R"(`), so the raw string continues over
/// lines in code as in a directive. Each raw string over lines is refused,
/// with each prefix and delimiter.
#[test]
fn fr11_raw_string_delimiters_as_clang_reads_them() {
    let path: &[u8] = b"/src/a.cc";
    for (open, close) in [
        ("uR\"(", ")\""),
        ("UR\"(", ")\""),
        ("R\"abcdefghijklmnop(", ")abcdefghijklmnop\""),
        ("R\"\"(", ")\"\""),
        ("R\"~(", ")~\""),
        ("R\"a b(", ")a b\""),
        ("R\"abcdefghijklmnopq(", ")abcdefghijklmnopq\""),
        ("R\"", "\""),
    ] {
        let pre = format!("#define X {open}\nint b = 2;\n{close}\nint a = 1;\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let two = fr3_find(&pre, "2;");
        let ib = fr3_find(&pre, "int b");
        for ie in [
            ins(two + 1, Side::After, 0, (two, two + 1), lit("/*INS*/")),
            ins(ib, Side::Before, 0, (ib, ib + 3), lit("int c = 3;")),
        ] {
            fr9_refused(&format!("{open:?}"), f, vec![], vec![ie], &FR10_DIRS);
        }
    }
    for lead in ["\"a\"R", "'a'R", "\"a\"u8R"] {
        let pre = format!("const char *s = {lead}\"(\nint b = 2;\n)\";\nint a = 1;\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let ib = fr3_find(&pre, "int b");
        let ie = ins(ib, Side::Before, 0, (ib, ib + 3), lit("int c = 3;"));
        fr9_refused(&format!("{lead:?}"), f, vec![], vec![ie], &[FR4_INSIDE]);
    }
    for d in ["a b", "abcdefghijklmnopq"] {
        let pre = format!("#if 0\nR\"{d}\n#else\n// \"\n#define Y 1\n#endif\nint r = 0;\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let q = fr3_find(&pre, "R\"") + 1;
        let e = fr3_find(&pre, "\n#else");
        let ie = ins(e, Side::After, 0, (q, e), lit("/*\"*/"));
        fr9_refused(&format!("{d:?}"), f, vec![], vec![ie], &[FR4_INSIDE]);
    }
    // Mutant K1j: 17 characters are no delimiter, so the bad token ends
    // at the `"` and `#else` is seen.
    for (k, d) in ["\u{e9}", "\u{1}", "abcdefghijklmnopq"].into_iter().enumerate() {
        let pre = format!("#if 0\nR\"{d}(a\"\n#else\n#define Y 1\n#endif\n// ){d}\"\nint r = Y;\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let h = fr3_find(&pre, "#else");
        let ie = ins(h, Side::Before, 0, (h, h + 5), lit("/*INS*/"));
        let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{d:?}: {e:?}"));
        fr3_clang(&format!("fr11-badraw-{k}"), &[("a.cc", &img)], &["-std=c++20"]);
    }
}

/// Fix round 11 (neon's report on WP-194): an `after` insertion bound to
/// the last token of a directive with a trailing comment (`#include
/// <a.h> // c`), `at` at the next line's start. The directive runs to its
/// line's end, comment included (as clang reads it), so it lay in the gap
/// `[token.hi, at)` and the set was refused. The bound token's own
/// directive is no directive "between" when `at` lies after its end: the
/// tail is white space and comments, which the gap rule checks. Accepted
/// with a `//` comment, a `/* */` comment, one over two lines (`at` after
/// its end), a `//` comment continued by a splice (`at` after the
/// continuation), white space before the comment, a CRLF line ending, and
/// a `#define`'s last token; clang compiles each image. Still refused:
/// `at` inside the comment (after the first of its lines), `at` at the
/// line's end (the run would be inside the directive), a token after the
/// comment in the directive's tail, and another directive in the gap.
/// WP-390: #line fallback.
#[test]
fn fr11_trailing_comment_after_a_directive() {
    let path: &[u8] = b"/src/a.cc";
    // The bound token: `>` of `<a.h>`, the whole `"a.h"`, or `1`.
    let bound = |pre: &str| -> (u64, u64) {
        if let Some(p) = pre.find("a.h>") {
            (p as u64 + 3, p as u64 + 4)
        } else if let Some(p) = pre.find("\"a.h\"") {
            (p as u64, p as u64 + 5)
        } else {
            let p = fr3_find(pre, "X 1") + 2;
            (p, p + 1)
        }
    };
    for (k, (line, rest)) in [
        ("#include <a.h> // trailing comment\n", ""),
        ("#include <a.h> /* c */\n", ""),
        ("#include <a.h> /* c\n */\n", ""),
        ("#include <a.h> // c \\\n more\n", ""),
        ("#include <a.h> \t /* c */ \t// d\n", ""),
        ("#include <a.h> // c\r\n", ""),
        ("#include <a.h>\n", ""),
        ("#include \"a.h\" // c\n", ""),
        ("#define X 1 // c\n", "int y = X;\n"),
        ("#define X 1 /* c\n*/\n", "int y = X;\n"),
    ]
    .into_iter()
    .enumerate()
    {
        let pre = format!("{line}{rest}int x;\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let at = line.len() as u64;
        let ie = ins(at, Side::After, 0, bound(&pre), lit("int b;"));
        let (img, _) =
            fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{line:?}: {e:?}"));
        let eol = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
        let n = line.matches('\n').count() + 1;
        assert_eq!(
            String::from_utf8_lossy(&img),
            format!("{line}int b;{eol}#line {n}{eol}{rest}int x;\n")
        );
        let files: &[(&str, &[u8])] = &[("a.cc", &img), ("a.h", b"")];
        fr3_clang(&format!("fr11-dir-tail-{k}"), files, &["-std=c++20", "-I."]);
    }
    let causes = [FR10_DIRS[0], FR10_DIRS[1], FR4_INSIDE, FR4_TOKEN];
    for (line, at_in) in [
        ("#include <a.h> /* c\n */\n", "c\n"),
        ("#include <a.h> // c \\\n more\n", "\\\n"),
        ("#include <a.h> // c\n", "\n"),
        ("#include <a.h> /* c\n */ int y;\n", ";\n"),
    ] {
        let pre = format!("{line}#define Q 1\nint x;\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let p = fr3_find(&pre, at_in);
        // After the first line ending of the tail, and at the line's end
        // (before its line ending).
        let at = if at_in == "\n" { p } else { p + at_in.len() as u64 };
        let ie = ins(at, Side::After, 0, bound(&pre), lit("int b;"));
        // At the line's end the source check refuses it, not only the
        // post-image's (mutant K4c).
        let needles: &[&str] = if at_in == "\n" { &FR10_DIRS[1..] } else { &causes };
        fr9_refused(&format!("{line:?}-at-{at}"), f, vec![], vec![ie], needles);
        // Over the next directive too.
        let at = fr3_find(&pre, "int x");
        let ie = ins(at, Side::After, 0, bound(&pre), lit("int b;"));
        fr9_refused(&format!("{line:?}-over-define"), f, vec![], vec![ie], &causes);
    }
    // Mutant K4d: a reading of the directive with a token after the bound
    // one refuses, though clang's reading has only a comment there. Without
    // digit separators (C++11), `1'0 // c '` is `1` and the character
    // literal `'0 // c '`; without header names (a skipped group),
    // `<a'b.h> // c` holds a character literal to the line's end.
    for line in ["#define N 1'0 // c '\n", "#include <a'b.h> // c\n"] {
        let pre = format!("{line}int x;\n");
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let t = if line.contains('>') { fr3_find(&pre, ">") } else { fr3_find(&pre, "0 //") };
        let at = line.len() as u64;
        let ie = ins(at, Side::After, 0, (t, t + 1), lit("int b;"));
        fr9_refused(&format!("{line:?}-one-reading"), f, vec![], vec![ie], &FR10_DIRS[1..]);
    }
}

/// Fix round 11 (mutant K1e): in a skipped group clang lexes `<` as a
/// punctuator, so in `#if 0⏎#include <a/*.h>⏎#else⏎*/ x y` the `/*`
/// opens a comment that hides `#else`, and the skipped `#include` line
/// runs through `*/ x y` (clang defines no `Y` after it). Apply does not
/// know which groups are skipped, so it reads the directive both ways
/// and takes the later end: an insertion between `x` and `y` is strictly
/// inside a directive, and refused. (The header-name reading alone ends
/// the directive at its first line and accepts it.)
#[test]
fn fr11_header_name_off_in_a_skipped_group() {
    let path: &[u8] = b"/src/a.cc";
    let pre = "#if 0\n#include <a/*.h>\n#else\n*/ x y\n#define Y 1\n#endif\nint r = 0;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let x = fr3_find(pre, "x y");
    let ie = ins(x + 1, Side::After, 0, (x, x + 1), lit("int c = 3;"));
    fr9_refused("skipped-include-tail", f, vec![], vec![ie], &FR10_DIRS);
}

/// Fix round 12, WA-l1 (the re-check's `lwa-*`): clang lexes a header
/// name wherever `__has_include` (`__has_include_next`, `__has_embed`) and
/// its `(`, or `include`, came before the `<`, from the file or from a
/// macro, with an empty macro or none between. Apply read one only right
/// after the literal words, so `#if HI(<q'z.h>) /* c⏎*/ || 1` (`HI` a
/// macro for `__has_include`) ended at its first line for apply, at its
/// second for clang, and text inserted before `||` cut the `#if` (the
/// group dropped out silently). Every `<` with a `>` after it on its line
/// is now read both as a header name and as a punctuator, and the latest
/// end taken, each `<` on its own: one header name and another `<`
/// (`HI(<q'z.h>) < /* >⏎*/ 0 || 1`) is clang's reading too. Each shape is
/// refused, with `'`, `"` and `//` in the name. A `<` with no `>`, or
/// with only white space and comments that do not span lines in between,
/// ends the directive where it did: the insertion on the next line is
/// accepted, and clang compiles the image. WP-390: inline in the controls.
#[test]
fn fr12_header_names_after_a_macro() {
    let path: &[u8] = b"/src/a.cc";
    let tail = " /* c\n*/ || 1\nint a = 1;\n#endif\nint z = 0;\n";
    let mut cases: Vec<(String, &str)> = Vec::new();
    for (m, name) in
        [("__has_include", "q'z.h"), ("__has_include_next", "q'z.h"), ("__has_embed", "q'z.h")]
            .into_iter()
            .chain([("__has_include", "q\"z.h"), ("__has_include", "q//z.h")])
    {
        cases.push((format!("#define HI {m}\n#if HI(<{name}>){tail}"), "||"));
    }
    for body in [
        "#define HI __has_include\n#if defined(HI) && HI(<q'z.h>)",
        "#define HI __has_include\n#if HI /**/ (<q'z.h>)",
        "#define E\n#if __has_include(E <q'z.h>)",
        "#define E\n#if __has_include E (<q'z.h>)",
    ] {
        cases.push((format!("{body}{tail}"), "||"));
    }
    for name in ["a'b.h", "a\"b.h", "a//b.h"] {
        cases.push((
            format!("#define E\n#include E <{name}> /* c\n*/ int q = 1;\nint z = 0;\n"),
            "int",
        ));
    }
    for body in ["#if HI(<q'z.h>) < /* > \n*/ 0", "#if HI(<q'z.h>) && 1 < /* > \n*/ 0"] {
        cases.push((
            format!("#define HI __has_include\n{body} || 1\nint a = 1;\n#endif\nint z = 0;\n"),
            "||",
        ));
    }
    for (pre, op) in &cases {
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let o = fr3_find(pre, op);
        let n = if *op == "int" { 3 } else { 2 };
        for text in ["/*INS*/", "int ins = 3;"] {
            let ie = ins(o, Side::Before, 0, (o, o + n), lit(text));
            fr9_refused(&format!("{pre:?}-{text}"), f, vec![], vec![ie], &FR10_DIRS);
        }
    }
    for (k, pre) in [
        "#if a < b // c\nint x;\n#endif\n",
        "#if a < b && c > d /* x */\nint x;\n#endif\n",
        "#define LT(a, b) ((a) < (b)) // it's\nint x;\n",
        "#define CMP(a, b) a < b > c // don't\nint x;\n",
        "#define T(x) V<x> /* a'b */\nint x;\n",
    ]
    .into_iter()
    .enumerate()
    {
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let x = fr3_find(pre, "int x");
        let ie = ins(x, Side::Before, 0, (x, x + 3), lit("int ins = 3;"));
        let (img, _) =
            fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{pre:?}: {e:?}"));
        assert_eq!(String::from_utf8_lossy(&img), pre.replace("int x;", "int ins = 3; int x;"));
        fr3_clang(&format!("fr12-lt-control-{k}"), &[("a.cc", &img)], &["-std=c++20"]);
    }
}

/// Fix round 12, mutant K4d': the own directive's tail is exempt only if
/// every reading's last element ends at the bound token, not only the
/// reading whose last element ends furthest. In `#include E < " >//" x
/// // c` (`E` empty) clang reads the header name `< " >` and then a
/// comment, so `x` is no token; the punctuator reading has `<`, the
/// string `" >//"`, `x` and the comment `// c`. An insertion bound after
/// `x` at the next line's start (the comment in its gap) is refused, in
/// `#include` and in `#if` after a macro for `__has_include`.
#[test]
fn fr12_own_directive_tail_under_every_reading() {
    let path: &[u8] = b"/src/a.cc";
    for pre in [
        "#define E\n#include E < \" >//\" x // c\nint z;\n",
        "#define HI __has_include\n#if HI(< \" >//\") || x // c\nint z;\n#endif\n",
    ] {
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let x = fr3_find(pre, "x //");
        let at = fr3_find(pre, "int z");
        let ie = ins(at, Side::After, 0, (x, x + 1), lit("int b;"));
        fr9_refused(&format!("{pre:?}"), f, vec![], vec![ie], &FR10_DIRS);
    }
}

/// Fix round 12, WA-l2 (the re-check's `l1d-c17-*`): clang 19 has no raw
/// strings in ISO C (`-std=c89` to `c23`; the GNU C modes from gnu99 have
/// them), where `R"x(a" /* ")x"` is `R`, the string `"x(a"` and a comment
/// that runs to a later `*/`. Apply read a raw string in every dialect, so
/// text inserted before `int b` on the next line was accepted, and the C
/// compile swallowed it into that comment. Without raw strings is now a
/// reading too: in a `#define`, in code, and in a skipped group (where the
/// comment hides `#else`); with each raw prefix and through a splice,
/// each refused. A raw string on one line whose ordinary reading ends at
/// the same place takes an insertion after it: accepted, and clang
/// compiles the image as C++ and as C.
#[test]
fn fr12_raw_strings_off_in_iso_c() {
    let path: &[u8] = b"/src/a.cc";
    let causes = [FR10_DIRS[0], FR10_DIRS[1], FR4_INSIDE, FR4_TOKEN];
    for p in ["R", "uR", "u8R", "LR", "R\\\n"] {
        for pre in [
            format!("#define X {p}\"x(a\" /* \")x\"\nint b = 1;\n// */\nint c = 2;\n"),
            format!(
                "#define R\n#define uR\n#define u8R\n#define LR\n\
                 const char *s = {p}\"x(a\" /* \")x\";\nint b = 1;\n// */;\nint c = 2;\n"
            ),
            format!("#if 0\n{p}\"x(a\" /* \")x\"\n#else\nint b = 1;\n// */\n#endif\nint c = 2;\n"),
        ] {
            let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
            let ib = fr3_find(&pre, "int b");
            for text in ["int ins = 3;", "/*INS*/"] {
                let ie = ins(ib, Side::Before, 0, (ib, ib + 3), lit(text));
                fr9_refused(&format!("{pre:?}-{text}"), f, vec![], vec![ie], &causes);
            }
        }
    }
    let pre = "#define R\nconst char *s = R\"(x)\";\nint b = 1;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let semi = fr3_find(pre, ";\nint b");
    let ie = ins(semi + 1, Side::After, 0, (semi, semi + 1), lit("int ins = 3;"));
    let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{e:?}"));
    fr3_clang("fr12-raw-control-cc", &[("a.cc", &img)], &["-std=c++20"]);
    fr3_clang("fr12-raw-control-c", &[("a.cc", &img)], &["-x", "c", "-std=c17"]);
}

/// Fix round 12, WA-l3 (the re-check's `l3-cxx11-cm-afternum-t`): digit
/// separators exist in C++14 and later and in C23 only. In C++11, C17 and
/// gnu17, `S(1'0 /* ')` holds `1` and the character literal `'0 /* '`,
/// and an insertion after `1'0` lands inside it: the comment then opens
/// and swallows `int b = 1;` (clang compiles it with a warning only, so
/// the earlier "always loud" premise was false). Without separators is
/// now a reading in code as in directives: refused, after `1'0`,
/// `1e+'0`, `0x1p-'0`, `1.'0`, a UCN before the `'`, a splice before
/// it, and in `S(1'0 '⏎)`. The cost, in C++14 code: an `after` insertion
/// bound to a token on a line after a separator, the line's rest a
/// character literal for C++11, is refused; one bound to the next line's
/// token is accepted, and clang compiles it. WP-390: inline.
#[test]
fn fr12_digit_separators_off_in_code() {
    let path: &[u8] = b"/src/a.cc";
    let causes = [FR4_INSIDE, FR4_TOKEN, FR10_DIRS[0], FR10_DIRS[1]];
    for num in ["1'0", "1e+'0", "0x1p-'0", "1.'0", "1\\u00e9'0", "1\\u{e9}'0", "1\\\n'0"] {
        for tail in [" /* ');\nint b = 1;\n// */ );\nint z = 0;\n", " '\n);\nint z = 0;\n"] {
            let pre = format!("#define S(x) #x\nconst char *s = S({num}{tail}");
            let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
            let l = fr3_find(&pre, "= S(") + 4;
            let e = l + num.len() as u64;
            for text in ["/*INS*/", "int ins;"] {
                let ie = ins(e, Side::After, 0, (l, e), lit(text));
                fr9_refused(&format!("{pre:?}-{text}"), f, vec![], vec![ie], &causes);
            }
        }
    }
    let pre = "const int k = 1'000;\nint x;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let semi = fr3_find(pre, ";\n");
    for at in [semi + 1, semi + 2] {
        let ie = ins(at, Side::After, 0, (semi, semi + 1), lit("int ins;"));
        fr9_refused(&format!("cost-{at}"), f, vec![], vec![ie], &causes);
    }
    let x = fr3_find(pre, "int x");
    let ie = ins(x, Side::Before, 0, (x, x + 3), lit("int ins;"));
    let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(String::from_utf8_lossy(&img), "const int k = 1'000;\nint ins; int x;\n");
    fr3_clang("fr12-sep-control", &[("a.cc", &img)], &["-std=c++17"]);
}

/// Fix round 12, SF-l1 (the re-check's `l2-crlf-mid` and `lcr-*`): an
/// offset between the `\r` and the `\n` of a CRLF, after a directive or
/// in code, with or without a comment, is refused; clang read the same
/// tokens, but the image had a lone `\r` line and mixed line endings. The
/// offset after the `\n` is accepted. WP-390: #line fallback.
#[test]
fn fr12_offset_inside_a_crlf_refused() {
    let path: &[u8] = b"/src/a.cc";
    for (pre, tok, at_in) in [
        ("#include <a.h> // c\r\nint x;\r\n", ">", "c\r"),
        ("#include <a.h>\r\nint x;\r\n", ">", ">\r"),
        ("#define X 1 // c\r\nint y = X;\r\n", "1", "c\r"),
        ("#define X 1 // c \\\r\nint x;\r\nint y = X;\r\n", "1", "\\\r"),
        ("int a; // c\r\nint x;\r\n", ";", "c\r"),
        ("int a;\r\nint x;\r\n", ";", ";\r"),
    ] {
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let t = fr3_find(pre, tok);
        let at = fr3_find(pre, at_in) + at_in.len() as u64;
        let ie = ins(at, Side::After, 0, (t, t + 1), lit("int ins;"));
        fr9_refused(&format!("{pre:?}"), f, vec![], vec![ie], &[FR12_CRLF]);
        if !at_in.starts_with('\\') {
            let ie = ins(at + 1, Side::After, 0, (t, t + 1), lit("int ins;"));
            let (img, _) =
                fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{pre:?}: {e:?}"));
            let line = &pre[..=(at as usize)];
            assert_eq!(
                String::from_utf8_lossy(&img),
                format!("{line}int ins;\r\n#line 2\r\n{}", &pre[line.len()..])
            );
        }
    }
    // A `before` insertion there too.
    let pre = "int a;\r\nint x;\r\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let x = fr3_find(pre, "int x");
    let ie = ins(x - 1, Side::Before, 0, (x, x + 3), lit("int ins;"));
    fr9_refused("before-mid-crlf", f, vec![], vec![ie], &[FR12_CRLF]);
}

/// The causes a fix round 13 refusal may name: a directive, an element or a
/// token across the offset or in the gap.
const FR13_CAUSES: [&str; 4] = [FR10_DIRS[0], FR10_DIRS[1], FR4_INSIDE, FR4_TOKEN];

/// `int INSM = 7;` and `/*INS*/`, each inserted before the `int` of `int
/// ins_t`, are refused.
fn fr13_refused_before_ins_t(name: &str, pre: &str) {
    let path: &[u8] = b"/src/a.cc";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let t = fr3_find(pre, "int ins_t");
    for text in ["int INSM = 7;", "/*INS*/"] {
        let ie = ins(t, Side::Before, 0, (t, t + 3), lit(text));
        fr9_refused(&format!("{name} {pre:?} {text}"), f, vec![], vec![ie], &FR13_CAUSES);
    }
}

/// `int INSM = 7;` inserted before the `int` of `int ins_t` is accepted,
/// written on its line (WP-390: inline), and clang compiles the image
/// under each of `dialects`.
fn fr13_accepted_before_ins_t(name: &str, pre: &str, dialects: &[&[&str]]) {
    let path: &[u8] = b"/src/a.cc";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let t = fr3_find(pre, "int ins_t");
    let ie = ins(t, Side::Before, 0, (t, t + 3), lit("int INSM = 7;"));
    let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let t = t as usize;
    assert_eq!(String::from_utf8_lossy(&img), format!("{}int INSM = 7; {}", &pre[..t], &pre[t..]));
    for (k, args) in dialects.iter().enumerate() {
        fr3_clang(&format!("fr13-{name}-{k}"), &[("a.cc", &img)], args);
    }
}

/// Fix round 13 (re-check m, WA-m1 and WA-m3): round 12 read a directive
/// every way clang may (header names or not, raw strings and digit
/// separators on and off) and took the latest end, which it took to refuse
/// only more. It does not: clang reads the bytes between its own, earlier
/// end and that later one as code, and a comment it opens there can run
/// past the later end. Apply then went on in code inside clang's comment,
/// and accepted `int INSM = 7;` before `int ins_t`, which clang swallows
/// (each source compiles, and `clang -E` of each image has no `INSM`).
/// Now each end is a state of its own, and an offset is accepted only
/// where every state reads code. Each shape is refused: a raw string in
/// ISO C, a digit separator in C++11 and C17, a header name after
/// `__has_include` and `__has_embed` (also from a macro, and with a raw
/// string in it), and round 12's own header names in a `#define` and an
/// `#if` comparison.
#[test]
fn fr13_each_directive_end_is_a_state_of_its_own() {
    let hide = "const char *s = \"*/\"; /*\nint ins_t; */\nint z;\n";
    let cases = [
        ("raw", "#define X R\"x(\nint a; /* )x\"\nint ins_t; */\nint z;\n".to_string()),
        ("raw-u8", "#define X u8R\"x(\nint a; /* )x\"\nint ins_t; */\nint z;\n".to_string()),
        ("sep", format!("#define N 1'0 /*\n{hide}")),
        ("sep-if", format!("#if 1'0 /*\n*/ > 0\n#endif\n{hide}")),
        ("hn", format!("#if __has_include(<q/*.h>) || 1\nint a = 1;\n#endif\n{hide}")),
        (
            "hn-macro",
            format!("#define HI __has_include\n#if HI(<q/*.h>) || 1\nint a = 1;\n#endif\n{hide}"),
        ),
        (
            "hn-raw",
            "#if __has_include(<qR\"x(.h>) || 1\nint a = 1;\n#endif\nint b; /* )x\"\nint ins_t; \
             */\nint z;\n"
                .to_string(),
        ),
        ("embed", format!("#if __has_embed(<q/*.h>) || 1\nint a = 1;\n#endif\n{hide}")),
        ("def-real", format!("#define CMP(a) a < 0 ? \"> /* x\" : \"ok\"\n{hide}")),
        ("def-dq", format!("#define X <a\"> /* x\n{hide}")),
        ("def-sq", format!("#define X <a'> /* x\n{hide}")),
        ("def-raw", format!("#define X <R\"q(> /* x\n{hide}")),
        ("if-dq", "#if 1 <a\"> /* x\nconst char *s = \"*/\"; /*\nint ins_t; */\n#endif\n".into()),
        ("undef-dq", format!("#undef X <a\"> /* x\n{hide}")),
        ("dial-raw-sep", format!("#define X 1'0 R\"a(\n{hide}")),
        ("raw-two", "#define X R\"a(\")a\" \" /* \"\nint ins_t; // */\n".into()),
    ];
    for (name, pre) in &cases {
        fr13_refused_before_ins_t(name, pre);
    }
}

/// Fix round 13: paths of a directive that end apart rejoin as one state,
/// so code after them takes insertions. In `#if __has_include(<q/*.h>) ||
/// 1` the header-name path ends on the first line and the punctuator path
/// at the `*/` of the `#define` after it; both read the next line alike.
/// Seventeen such directives in a row are 18 states unless they rejoin
/// (more than the bound). A `#define` body is never read with a header name
/// (clang lexes it as tokens: `#define X(a) a < 0 ? "> /*" : "x"` is one
/// line, and `clang -E -dM` prints it whole), so the line after it takes
/// an insertion (round 12 refused it). And a directive whose elements are
/// read in one dialect throughout ends on its line in each: `1'2 3'4
/// '/*'` is `1'2`, `3'4` and `'/*'` with digit separators, and `1`,
/// `'2 3'`, `4` and `'/*'` without; only a mix of the two (round 12's
/// `directive_reach`) opens a comment. Clang compiles each image in each
/// dialect named. WP-390: inline.
#[test]
fn fr13_paths_rejoin_and_read_one_dialect() {
    let cxx17: &[&str] = &["-std=c++17"];
    let c17: &[&str] = &["-x", "c", "-std=c17"];
    let cxx11: &[&str] = &["-std=c++11", "-Wno-multichar"];
    let one = "#if __has_include(<q/*.h>) || 1\n#define ZZ */\n#undef ZZ\n#endif\n";
    fr13_accepted_before_ins_t("rejoin", &format!("{one}int ins_t = 1;\n"), &[cxx17, c17]);
    fr13_accepted_before_ins_t(
        "rejoin17",
        &format!("{}int ins_t = 1;\n", one.repeat(17)),
        &[cxx17],
    );
    fr13_accepted_before_ins_t(
        "define",
        "#define X(a) a < 0 ? \"> /*\" : \"x\"\nint ins_t = 0; // */\nconst char *y = X(1);\n",
        &[cxx17, c17],
    );
    fr13_accepted_before_ins_t(
        "dialects",
        "#define X 1'2 3'4 '/*'\nint ins_t; // */\n",
        &[cxx17, cxx11, &["-x", "c", "-std=c23"], c17],
    );
    fr13_accepted_before_ins_t(
        "def-tpl",
        "#define X a<b'c> /* x\nint ins_t; // */\nint z;\n",
        &[cxx17, c17],
    );
    fr13_accepted_before_ins_t(
        "hn-ok",
        "#if __has_include(<q//x.h>) || 1\nint ins_t;\n#endif\n",
        &[cxx17, c17],
    );
}

/// Fix round 13 (re-check m, WA-m2): in a group clang takes, `#error`,
/// `#warning` and `#pragma mark` read the rest of their line raw
/// (`ReadToEndOfLine`: no comments, no literals); in a skipped group clang
/// lexes them as tokens. Apply read them as tokens only, so a `/*` on such
/// a line opened a comment for apply that clang never saw, and the
/// insertion before `int ins_t` (in clang's comment) was accepted. Both
/// readings are paths now. Refused: `#warning` with a comment, a raw
/// string, a quote; `%:warning`; `#error`; `#pragma mark`, with a comment
/// before `mark`; a splice in the word. A line whose two readings end
/// alike still takes an insertion after it. WP-390: inline.
#[test]
fn fr13_lines_read_raw_and_as_tokens() {
    let hide = "const char *s = \"*/\"; /*\nint ins_t; */\nint z;\n";
    for (name, pre) in [
        ("warn", format!("#warning w /* x\n{hide}")),
        ("warn-raw", "#warning R\"x(\nint a; /* )x\"\nint ins_t; */\nint z;\n".to_string()),
        ("warn-q", "#warning don\"t /* x\nint a; /* \"\nint ins_t; */\nint z;\n".to_string()),
        ("warn-pct", format!("%:warning w /* x\n{hide}")),
        ("warn-sp", format!("#  warning w /* x\n{hide}")),
        ("warn-splice", format!("#warn\\\ning w /* x\n{hide}")),
        ("error", format!("#error w /* x\n{hide}")),
        ("pmark", format!("#pragma mark w /* x\n{hide}")),
        ("pmark-cm", format!("#pragma /* c */ mark w /* x\n{hide}")),
        ("warn-sk", format!("#if 0\n#warning w /* x\n#endif\n{hide}")),
        ("err-sk", format!("#if 0\n#error w /* x\n#endif\n{hide}")),
        ("warn-lt", format!("#warning <a /* >\n{hide}")),
        ("pgcc-warn", format!("#pragma GCC warning \"w /* x\"\n{hide}")),
        (
            "hn-then-warn",
            format!("#if __has_include(<q/*.h>) || 1\n#warning */ w /* x\n#endif\n{hide}"),
        ),
    ] {
        fr13_refused_before_ins_t(name, &pre);
    }
    let cxx17: &[&str] = &["-std=c++17"];
    let c17: &[&str] = &["-x", "c", "-std=c17"];
    for (name, pre) in [
        ("warn-1line", "#warning a /* b */ c\nint ins_t;\nint z;\n"),
        ("warn-apos", "#warning don't /* x\nint ins_t;\nint z;\n"),
        ("warn-it", "#warning it's /* x\nint ins_t;\nint z;\n"),
        ("warn-raw-ok", "#warning R\"x( /* )x\" */\nint ins_t;\n"),
        ("pmark-1line", "#pragma mark - a /* b */\nint ins_t;\n"),
    ] {
        fr13_accepted_before_ins_t(name, pre, &[cxx17, c17]);
    }
}

/// Fix round 13 (re-check m, SF-m2): clang reads a header name through
/// splices (`LexAngledStringLiteral` reads characters as `getCharAndSize`
/// does), so in `#include <q\⏎//.h> /* c⏎*/ int ins_t;` the `/*` opens a
/// comment that continues the directive, and `int ins_t;` is its extra
/// tokens (discarded with a warning). Re-check m's mutant MM2 (no splices
/// in a header name) read `//.h> /* c` as a line comment and accepted the
/// insertion. Refused, with `\`, `\` and spaces, CRLF, and `??/`.
#[test]
fn fr13_header_names_read_through_splices() {
    for (name, splice) in
        [("bs", "\\\n"), ("bs-sp", "\\  \n"), ("crlf", "\\\r\n"), ("tri", "??/\n")]
    {
        fr13_refused_before_ins_t(name, &format!("#include <q{splice}//.h> /* c\n*/ int ins_t;\n"));
    }
}

/// Fix round 13 (re-check m, Q4): `<=>` is one token from C++20 on; before
/// it, `<=>=` is `<=` and `>=` (`&operator<=>=fp` compiles in C++17). An
/// offset between a `<=>` and a `=` right after it is inside `>=` there,
/// and is refused, bound to either side. An insertion after a `<=>` that
/// no `=` follows is accepted, and clang compiles it as C++20. WP-390:
/// #line fallback.
#[test]
fn fr13_spaceship_then_equals_refused() {
    let path: &[u8] = b"/src/a.cc";
    let pre = "struct S {};\nbool operator<=(S, S);\nusing F = bool (*)(S, S);\nF fp, q, r;\n\
               bool z = &operator<=>=fp;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let s = fr3_find(pre, "<=>");
    for text in ["/*INS*/", "fp ? q : r"] {
        let ie = ins(s + 3, Side::After, 0, (s, s + 3), lit(text));
        fr9_refused(&format!("after {text}"), f, vec![], vec![ie], &[FR4_INSIDE]);
        let ie = ins(s + 3, Side::Before, 0, (s + 3, s + 4), lit(text));
        fr9_refused(&format!("before {text}"), f, vec![], vec![ie], &[FR4_INSIDE]);
    }
    // The same through a splice between the `<=>` and the `=`.
    let pre = pre.replace("<=>=", "<=>\\\n=");
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let ie = ins(s + 3, Side::After, 0, (s, s + 3), lit("/*INS*/"));
    fr9_refused("after, spliced", f, vec![], vec![ie], &[FR4_INSIDE, FR4_TOKEN]);
    let pre = "#include <compare>\nauto c = (1 <=> 2);\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let s = fr3_find(pre, "<=>");
    let ie = ins(s + 3, Side::After, 0, (s, s + 3), lit("/*INS*/"));
    let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(String::from_utf8_lossy(&img), pre.replace("<=> ", "<=>\n/*INS*/\n#line 2\n "));
    fr3_clang("fr13-spaceship", &[("a.cc", &img)], &["-std=c++20"]);
}

/// Fix round 13: a lone `\r` ends a directive, as it ends a line for clang
/// and Kiln. Round 6 read on past it (N-4), taking the wider span to
/// refuse only more; but after `#define X 1⏎` with a lone `\r`, clang reads
/// `#warning w /* x` as a directive of its own, raw, so the `/*` on it is
/// no comment, and `int ins_t;` lies in the comment the next line opens.
/// Apply read that `/*` as a comment of the `#define` and accepted. Now
/// refused; and code after a directive's lone `\r` takes an insertion,
/// which clang compiles, after a `#warning` line read raw too. WP-390:
/// inline (no line ending is written after the lone `\r`).
#[test]
fn fr13_lone_cr_ends_a_directive() {
    fr13_refused_before_ins_t(
        "cr",
        "#define X 1\r#warning w /* x\nconst char *s = \"*/\"; /*\nint ins_t; */\nint z;\n",
    );
    fr13_refused_before_ins_t(
        "cr-inc",
        "#define X 1\r#if __has_include(<q/*.h>) || 1\n#endif\nconst char *s = \"*/\"; /*\nint \
         ins_t; */\nint z;\n",
    );
    let path: &[u8] = b"/src/a.cc";
    let pre = "#define X 1 // c\rint ins_t = X;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let t = fr3_find(pre, "int ins_t");
    let ie = ins(t, Side::Before, 0, (t, t + 3), lit("int INSM = 7;"));
    let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(String::from_utf8_lossy(&img), "#define X 1 // c\rint INSM = 7; int ins_t = X;\n");
    fr3_clang("fr13-lone-cr", &[("a.cc", &img)], &["-std=c++17"]);
    let pre = "#warning w\rint ins_t = 1;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let t = fr3_find(pre, "int ins_t");
    let ie = ins(t, Side::Before, 0, (t, t + 3), lit("int INSM = 7;"));
    let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(String::from_utf8_lossy(&img), "#warning w\rint INSM = 7; int ins_t = 1;\n");
    fr3_clang("fr13-lone-cr-warning", &[("a.cc", &img)], &["-std=c++17"]);
    let pre = "#include <stddef.h> /* c */\rint ins_t = 1;\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let t = fr3_find(pre, "int ins_t");
    let ie = ins(t, Side::Before, 0, (t, t + 3), lit("int INSM = 7;"));
    let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        String::from_utf8_lossy(&img),
        "#include <stddef.h> /* c */\rint INSM = 7; int ins_t = 1;\n"
    );
    fr3_clang("fr13-lone-cr-include", &[("a.cc", &img)], &["-std=c++17"]);
}

/// Fix round 13: where more than 16 readings of a file are live at once,
/// apply refuses every offset from the earliest to the latest of them
/// until they are 16 or fewer again. Sixteen `#include <R"dj(>` lines are
/// each read with a header name to their `>`, and as a `<` and a raw
/// string literal to a `// )dj"` line below; the header-name reading reads
/// those lines as comments. After the last, 17 readings are live; they
/// collapse once the first `// )d0"` line is read, when the latest stands
/// at the end of the last `// )d15"` line. Every reading reads that offset
/// as the end of a comment or a directive, before a line ending; it is
/// refused all the same (the stretch is defense in depth: a reading past
/// an offset in it took one element or directive over it, which refuses
/// it already, but at its end).
#[test]
fn fr13_offsets_while_many_readings_are_live_refused() {
    let lines = (0..16).map(|j| format!("#include <R\"d{j}(>\n"));
    let closers = (0..16).map(|j| format!("// )d{j}\"\n"));
    let pre = lines.chain(closers).collect::<String>() + "int ins_t;\n";
    let path: &[u8] = b"/src/a.cc";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let t = fr3_find(&pre, "int ins_t");
    let ie = ins(t - 1, Side::Before, 0, (t, t + 3), lit("int INSM = 7;"));
    fr9_refused("blind", f, vec![], vec![ie], &["readings of the file at once"]);
    // With fifteen, the same offset is taken.
    let pre = pre.replacen("#include <R\"d15(>\n", "", 1).replacen("// )d15\"\n", "", 1);
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let t = fr3_find(&pre, "int ins_t");
    let ie = ins(t - 1, Side::Before, 0, (t, t + 3), lit("int INSM = 7;"));
    fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("fifteen: {e:?}"));
}

/// Re-check m, OR-m1 (recorded, not fixed): in `#if 1 < 2 // x >` the
/// header-name way reads `< 2 // x >` as the directive's last element, so
/// an `after` insertion bound to the `2` at the next line's start is
/// refused, though clang reads no header name after a pp-number there. A
/// pin of the over-refusal: a fix flips it to an accept with clang's
/// proof.
#[test]
fn fr13_header_name_after_a_number_still_refused() {
    let path: &[u8] = b"/src/a.cc";
    let pre = "#if 1 < 2 // x >\nint a = 1;\n#endif\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let two = fr3_find(pre, "2 //");
    let at = fr3_find(pre, "int a");
    let ie = ins(at, Side::After, 0, (two, two + 1), lit("int INSM = 7;"));
    fr9_refused("or-m1", f, vec![], vec![ie], &FR13_CAUSES);
}

/// Re-check m, SF-m1: round 12 read a header name from every `<` of a
/// directive to its far `>`, so a directive of many `<` cost its length
/// squared (2.57 s for 10,000 characters in a debug build). Header-name
/// scans are now shared, and 40,000 characters of `<1` (a header name
/// from each `<` to the `>`), and of `<'"` in a `#define`, take linear
/// directive-scan work (exact work counter, WP-235; squared would be
/// ~400,000,000 header-name character steps).
#[test]
fn fr13_many_angles_in_a_directive_cost_linear_time() {
    let path: &[u8] = b"/src/a.cc";
    let lt_many = format!("#if 1{} > 0\nint a = 1;\n#endif\nint z = 0;\n", "<1".repeat(20_000));
    let lt_quotes = format!("#define X {}>\nint a = 1;\nint z = 0;\n", "<'\"".repeat(13_334));
    for (name, pre, max_pops_mult, max_hdr_mult) in [
        // Measured: lt-many len=40039 -> directive_pops=160036 (~4*len),
        // header_name_chars=160004 (~4*len); tighten to ~2.5x measured (WP-235 N-8).
        ("lt-many", lt_many, 10u64, Some(10u64)),
        // Measured: lt-quotes len=40036 -> directive_pops=53356 (~1.33*len),
        // header_name_chars=0; tighten to ~3x measured (WP-235 N-8).
        ("lt-quotes", lt_quotes, 4u64, None),
    ] {
        let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
        let z = fr3_find(&pre, "int z");
        let ie = ins(z, Side::Before, 0, (z, z + 3), lit("int INSM = 7;"));
        let _ = slip_apply::take_directive_scan_work();
        let r = fr3_image(f, vec![], vec![ie], 0);
        let work = slip_apply::take_directive_scan_work();
        assert!(r.is_ok(), "{name}: {:?}", r.err());
        let len = pre.len() as u64;
        eprintln!(
            "fr13 {name}: len={len} directive_pops={} header_name_chars={}",
            work.directive_pops, work.header_name_chars
        );
        // `compose::scan` evaluates each file under the fixed set of readings
        // (<= 8 dialects), so linear work is bounded by a small constant * len.
        let pop_budget = len * max_pops_mult;
        assert!(
            work.directive_pops > 0 && work.directive_pops <= pop_budget,
            "{name}: directive_pops={} exceeds linear budget <= {pop_budget} (len={len})",
            work.directive_pops,
        );
        if let Some(hdr_mult) = max_hdr_mult {
            let hdr_budget = len * hdr_mult;
            assert!(
                work.header_name_chars > 0 && work.header_name_chars <= hdr_budget,
                "{name}: header_name_chars={} exceeds linear budget <= {hdr_budget} (len={len}; \
                 unshared scan is quadratic ~len^2/4)",
                work.header_name_chars,
            );
        } else {
            assert_eq!(
                work.header_name_chars, 0,
                "{name}: #define must not scan header names, got {}",
                work.header_name_chars,
            );
        }
    }
}

/// Re-check n's mutant M13-3 (a stepped state never merged with an equal
/// one) source: `n` lines `#include <R"dj(>`, each a header name to its
/// `>` and a `<` then a raw string to a `// )dj"` line below; the closers,
/// the second (`closer1_block`) opening a block comment, then `// */`,
/// `int ins_t;` and `int z;`.
fn i0_m133_src(n: usize, closer1_block: bool) -> String {
    let mut s = String::new();
    for j in 0..n {
        s.push_str("#include <R\"d");
        s.push_str(&j.to_string());
        s.push_str("(>\n");
    }
    for j in 0..n {
        if j == 1 && closer1_block {
            s.push_str("/* )d1\"\n");
        } else {
            s.push_str("// )d");
            s.push_str(&j.to_string());
            s.push_str("\"\n");
        }
    }
    s + "// */\nint ins_t;\nint z;\n"
}

/// WP-174 I0, re-check n SF-n1 (kills M13-3): with 16 `#include <R"dj(>`
/// lines, 17 readings are live and collapse to 16 once the readings that
/// are alike merge. `/*INS*/` at the line ending before `int ins_t`
/// (bound to its `int`) is accepted: every reading reads code there, and
/// clang reads the same tokens. M13-3 keeps a merged state twice, counts
/// 17 and refuses it ("more than 16 readings"). WP-390: #line fallback.
#[test]
fn i0_states_alike_are_counted_once() {
    let path: &[u8] = b"/src/a.cc";
    let pre = i0_m133_src(16, true);
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let t = fr3_find(&pre, "int ins_t");
    let ie = ins(t - 1, Side::Before, 0, (t, t + 3), lit("/*INS*/"));
    let (img, _) = fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("m133: {e:?}"));
    let t = t as usize;
    let n = pre[..t].matches('\n').count() + 1;
    assert_eq!(
        String::from_utf8_lossy(&img),
        format!("{}/*INS*/\n#line {n}\n{}", &pre[..t], &pre[t..])
    );
}

/// WP-174 I0, re-check n SF-n2 (kills MN1 and MN2; each would ship a
/// silent wrong answer). MN1 forks a header name only in `#` directives:
/// a line-start `import <a".h>;` reads `<a".h>` as a header name in clang
/// (a C++20 header unit), so `/* x"` opens a comment that swallows the
/// insertion. MN2 drops `\` as an escape in a header name: clang's
/// `LexAngledStringLiteral` skips the character after it, so `\>` does
/// not end `<a\>"/*>`, and the `/*` after the `"` opens no comment for the
/// header-name reading while the other reading's does. Both are refused.
#[test]
fn i0_line_start_import_and_escaped_header_name_refused() {
    fr13_refused_before_ins_t("mn1", "import <a\".h>; /* x\"\nint ins_t; */\nint z;\n");
    fr13_refused_before_ins_t(
        "mn2",
        "#if !__has_include(<a\\>\"/*>) /* x\"\nint ins_t; */\nint z;\n#endif\n",
    );
}

/// WP-174 I0, re-check n SF-n3 (kills MN4, an over-refusal): a lone `\r`
/// ends a header name, as it ends a line for clang (vertical white
/// space). In `#if 0 < 1\r int ins_t; // >` the header-name reading of
/// `< 1\r int ins_t; // >` stops at the `\r`, so the insertion before
/// `int ins_t` is accepted. MN4 reads the header name on to the `>` and
/// refuses it. WP-390: inline for plain text, #line fallback for the
/// comment.
#[test]
fn i0_lone_cr_ends_a_header_name() {
    let path: &[u8] = b"/src/a.cc";
    let pre = "#if 0 < 1\r int ins_t; // >\nint z;\n#endif\n";
    let f: &[(&[u8], &[u8])] = &[(path, pre.as_bytes())];
    let t = fr3_find(pre, "int ins_t");
    for text in ["int INSM = 7;", "/*INS*/"] {
        let ie = ins(t, Side::Before, 0, (t, t + 3), lit(text));
        let (img, _) =
            fr3_image(f, vec![], vec![ie], 0).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let img = String::from_utf8_lossy(&img);
        let want = if text == "/*INS*/" {
            format!("#if 0 < 1\r\n{text}\n#line 2\n int ins_t; // >\nint z;\n#endif\n")
        } else {
            format!("#if 0 < 1\r {text} int ins_t; // >\nint z;\n#endif\n")
        };
        assert_eq!(img, want, "{text}");
        fr3_clang(&format!("i0-mn4-{}", text.len()), &[("a.cc", img.as_bytes())], &["-std=c++17"]);
    }
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
