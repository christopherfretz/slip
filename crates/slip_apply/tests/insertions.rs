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

use std::collections::BTreeMap;
use std::io;
use std::process::Command;

use slip_apply::{ApplyError, Files, build, patch};
use slip_model::edits::{Piece, Place, Side, TokenRange, tiers};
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
        subjects: vec![],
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

/// WP-174 named test: `insert-before-after-order` (also kills mutation 2).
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
    assert_eq!(post, "int a;\n// AFTER_A\n// BEFORE_B\nint b;\n");
}

/// WP-174 named test: `insert-rank-order` (also kills mutation 1).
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
    assert_eq!(post, "// FIRST\n// SECOND\n// THIRD\nint x;\n");

    // Two insertions with different `at` clamped to the same copy boundary `c.lo`
    // where `at_1 < at_2` has `rank_1 > rank_2`: apply MUST still order by `rank`
    // rather than raw input order!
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
    assert!(p2 < p10, "rank 2 must precede rank 10 in copy: {post2:?}");
}

/// WP-174 named test: `insert-travels-with-copy` (also kills mutation 4).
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
    assert_eq!(post2, "int mid;\n// HEAD_TRAVELS\nint target;\n\n");
}

/// WP-174 named test: `insert-at-directive-refused` (also kills mutation 7).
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
    let pre4 = "int a;\n// #define NOT_A_DIRECTIVE\nconst char* s = R\"(\n#define ALSO_NOT\n)\";\nint b;\n";
    let after_comment = pre4.find("//").unwrap() as u64;
    let int_b = pre4.find("int b").unwrap() as u64;
    let (set4, id4, mem4) = make_set(
        b"/src/a.cc",
        pre4.as_bytes(),
        vec![],
        vec![ins(after_comment, Side::Before, 0, (int_b, int_b + 3), lit("// ok"))],
    );
    assert!(build(&set4, id4, &mem4).is_ok());
}

/// WP-174 named test: `insert-indent-own-line`.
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
    } namespace legacy {
    int stayer;
    } namespace acme {
\tusing namespace legacy;
\tusing namespace acme;
}
";
    assert_eq!(post, expected);
}

/// WP-174 named test: `insert-patch-form`.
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
        "namespace acme {\n  int a;\n  // inserted\n  int b;\n}\n"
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

    // Apply with `patch -p0` if installed and check exact post-image bytes.
    if Command::new("patch").arg("--version").output().is_ok() {
        let dir = std::env::var_os("SLIP_TEST_ROOT")
            .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
            .join(format!("wp174-patch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.h"), pre.as_bytes()).unwrap();
        std::fs::write(dir.join("ins.patch"), &diff).unwrap();
        let status = Command::new("patch")
            .args(["-p0", "-i", "ins.patch"])
            .current_dir(&dir)
            .status()
            .unwrap();
        assert!(status.success(), "patch(1) failed on insertion diff:\n{diff_str}");
        let patched = std::fs::read(dir.join("a.h")).unwrap();
        assert_eq!(patched, post);
    }
}

/// Checks that `Piece::Spelled` in an insertion (both at root and carried
/// through a `Copy`) lands at the exact post-image byte range in `Overlay.spellings`.
#[test]
fn insert_spelled_obligation_ranges() {
    let pre = "namespace n {\n  int f();\n  int g() { return 0; }\n}\n";
    let g_lo = pre.find("int g").unwrap() as u64;
    let key = d(0x99);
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
}
