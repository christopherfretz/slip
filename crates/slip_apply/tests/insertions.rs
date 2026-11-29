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

use slip_apply::{ApplyError, Files, build, patch, plan};
use slip_model::edits::{Piece, Place, Side, TokenRange, tiers};
use slip_model::editset::{Edit, EditSet, InsertEdit, SCHEME, SetInsertions, SetState};
use slip_model::formats;
use slip_model::hash::content_digest;
use slip_model::landings::{LayoutError, dependent_landings, landings, layout};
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
///    independent `TravelOracle`, and the own-line invariant.
#[test]
#[allow(clippy::too_many_lines)]
fn zz_inner_copy_of_unrelated_edit_suppresses_travel() {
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
    assert_eq!(post_base, "aa zz cc;\naa \nINS\nzz cc;\nYY;\n");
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
    assert_eq!(post_x, "aa zz cc;\naa \nINS\nzz cc;\nINS\nbb;\n");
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
                    if rng.below(3) == 0 && (thi as usize) < prop_pre.len() {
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
            // Oracle 3: every emitted insertion begins its line after `[ \t]*`
            // (for insertions whose marker is the first piece; `SP_M` is preceded by `uk{ii} `).
            if !marker.starts_with("SP_M") {
                for (pos, _) in post.match_indices(marker.as_str()) {
                    let ls = post[..pos].rfind('\n').map_or(0, |j| j + 1);
                    assert!(
                        post[ls..pos].bytes().all(|b| b == b' ' || b == b'\t'),
                        "case {case}: {marker} not on own line: {post:?}"
                    );
                }
            }
        }
        tested += 1;
    }
    assert!(tested >= 250, "expected >= 250 valid generated cases, ran {tested}");
}

/// WP-174 FR1 (S1): an expansion starting with an insertion must judge BOL
/// from the post-image, never the empty expansion scratch buffer.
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
    assert_eq!(post1, "return\ng\n foo;\n");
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
    assert!(!post2.contains("x = g;"), "must break line before `g;`: {post2:?}");
    assert_eq!(post2, "x = \ng;\nfoo;\n");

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
    assert_eq!(post3, "h\nfoo;\nx = \nh\nfoo;;\n");
    let ob_ranges: Vec<(usize, usize)> =
        built3.overlay.spellings.iter().map(|o| (o.lo as usize, o.hi as usize)).collect();
    let h_ranges: Vec<(usize, usize)> =
        post3.match_indices('h').map(|(i, s)| (i, i + s.len())).collect();
    assert_eq!(ob_ranges, h_ranges);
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
/// with a copy containing `m`.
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
    assert_eq!(post1, "int renamed;\n// AFTER_M_HI\nint next;\nSLOT\n");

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
    assert_eq!(post2, "int renamed;\nint next;\nint renamed;\n// AFTER_M_HI\n\n");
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
/// copy paths, LF and CRLF, with and without indentation).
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
    assert_eq!(post_root, "x = \\\n\ng;\nfoo;\n");
    assert!(!post_root.contains("\\\ng;"));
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
    assert_eq!(post_crlf_root, "x = \\\r\n\r\ng;\r\nfoo;\r\n");
    assert!(!post_crlf_root.contains("\\\r\ng;"));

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
    assert_eq!(post_ind_root, "x = \\\n\n  g;\n  foo;\n");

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
    assert_eq!(post_r, "  g;\n  foo;\n");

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
    assert_eq!(post_both, "  G1;\n  G2;\n  foo + TAIL;\n");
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
    assert_eq!(post_t, "\tg;\n\tfoo;\n\tg;\n\tfoo;\n");

    // 4. SF3 (B8): `;` before a copied token is code, NOT whitespace.
    let pre_semi = ";foo;\n";
    let (ss, ids, ms) = make_set(
        b"/src/a.cc",
        pre_semi.as_bytes(),
        vec![rep(1, 4, vec![Piece::Copy(Place { file: 0, lo: 1, hi: 4 })])],
        vec![ins(1, Side::Before, 0, (1, 4), lit("g;"))],
    );
    let post_s = String::from_utf8(build(&ss, ids, &ms).unwrap().blobs[0].1.clone()).unwrap();
    assert_eq!(post_s, ";\ng;\nfoo;\n", "`;` before copy must break line, not count as whitespace");
}

/// WP-174 FR2 (SF3 — kills B3 and B7): `handled_by_inner_copy` requires the
/// inner copy to contain the WHOLE bound token (`ie.token.hi <= c2.hi`, B3),
/// and consults EVERY carried replace (not only the first, B7).
#[test]
fn zzb_inner_copy_conjuncts() {
    let pre = "aa bb cc;\nXX;\nYY;\n";
    let key = d(0x99);
    let insb =
        || ins(3, Side::Before, 0, (3, 5), vec![Piece::Spelled { key, text: b"INS".to_vec() }]);
    let check_exact = |post: &str, built: &slip_apply::Built| {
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
