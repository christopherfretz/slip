//! Normative tests for multi-pass flat edit set composition (`spec/edits.md`
//! §8, M4; WP-464):
//! - All four cases of §4.1 (`flatten(F, ES)`).
//! - Option A conditions 1–7 (zero-width flat edits, single settling through
//!   `compose`, same-offset / zero-width-adjacency ordering, provenance union,
//!   insertions bound to tokens written by `F`, empty files, and 3-pass bridge
//!   prelude insertion -> respelling -> prelude deletion).
//! - §4.2 downstream consumers (`slip_apply::patch`, `Declared.tokens` via
//!   `dependent_landings`).
//! - Deterministic Invariant I4 property test with shrinker covering insertions
//!   at the same offset, deletions, consecutive deletions, edits nested in
//!   written text, straddles, empty files, edits at file end, `Copy` pieces
//!   used in two destinations, and `Copy`-source modifications.

use std::collections::BTreeMap;
use std::io;

use slip_apply::flatten::{
    assert_i4, build_flat, flatten, flatten_with_rungs, post_file_refs, settle_to_flat,
};
use slip_apply::{Files, patch};
use slip_model::edits::{MacroSite, Piece, Place, SCHEME, Side, TokenRange, tiers};
use slip_model::editset::{
    Edit, EditProvenance, EditSet, FIRST_MAX, FlatSet, InsertEdit, SetInsertions, SetState,
};
use slip_model::formats::content_id;
use slip_model::hash::content_digest;
use slip_model::landings::dependent_landings;
use slip_model::{Digest, FileRef};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

#[derive(Clone, Default)]
struct MemFiles(BTreeMap<Vec<u8>, Vec<u8>>);

impl MemFiles {
    fn from_pairs(pairs: &[(&[u8], &[u8])]) -> Self {
        let mut map = BTreeMap::new();
        for (p, b) in pairs {
            map.insert(p.to_vec(), b.to_vec());
        }
        Self(map)
    }

    fn file_ref(&self, path: &[u8]) -> FileRef {
        let bytes = self.0.get(path).expect("file present");
        FileRef { path: path.to_vec(), size: bytes.len() as u64, content: content_digest(bytes) }
    }
}

impl Files for MemFiles {
    fn read(&self, path: &[u8]) -> io::Result<Vec<u8>> {
        self.0.get(path).cloned().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }

    fn identity(&self, _path: &[u8]) -> io::Result<Option<(u64, u64)>> {
        Ok(None)
    }
}

fn make_edit(file: u64, lo: u64, hi: u64, pieces: Vec<Piece>) -> Edit {
    Edit {
        file,
        lo,
        hi,
        pieces,
        subjects: Vec::new(),
        tiers: tiers::T0,
        macro_site: None,
        notes: Vec::new(),
        observers: 1,
        votes: 1,
        first: vec![d(0x11)],
    }
}

fn make_insert(
    file: u64,
    at: u64,
    side: Side,
    rank: u32,
    token: TokenRange,
    pieces: Vec<Piece>,
) -> InsertEdit {
    InsertEdit {
        file,
        at,
        side,
        rank,
        token,
        pieces,
        subjects: vec![d(0x99)],
        tiers: tiers::T0,
        macro_site: None,
        notes: Vec::new(),
        observers: 1,
        votes: 1,
        first: vec![d(0x11)],
    }
}

fn make_set(
    round: u64,
    files: Vec<FileRef>,
    edits: Vec<Edit>,
    insert_edits: Vec<InsertEdit>,
) -> EditSet {
    let mut set = EditSet {
        scheme: SCHEME,
        plan: d(1),
        round,
        transform: d(2),
        basis: d(round as u8),
        state: SetState::Accepted,
        files,
        subjects: Vec::new(),
        rules: Vec::new(),
        edits,
        groups: Vec::new(),
        changed: Vec::new(),
        kept: Vec::new(),
        unresolved: Vec::new(),
        unresolved_reasons: Vec::new(),
        refusals: Vec::new(),
        reports: Vec::new(),
        failures: Vec::new(),
        unparsed: Vec::new(),
        counters: Vec::new(),
        instances: Vec::new(),
        insertions: SetInsertions { edits: insert_edits, ..SetInsertions::default() },
        pins: Vec::new(),
        residue: Vec::new(),
        flat: None,
    };
    set.edits.sort_by_key(|e| (e.file, e.lo, e.hi));
    set.insertions.edits.sort_by_key(|e| (e.file, e.at, e.side as u8, e.rank));
    // Prune unused files so every EditSet obeys §6.1 `named_violation`.
    let mut used = vec![false; set.files.len()];
    for e in &set.edits {
        used[e.file as usize] = true;
        for p in &e.pieces {
            if let Piece::Copy(c) = p {
                used[c.file as usize] = true;
            }
        }
    }
    for ie in &set.insertions.edits {
        used[ie.file as usize] = true;
        for p in &ie.pieces {
            if let Piece::Copy(c) = p {
                used[c.file as usize] = true;
            }
        }
    }
    let mut remap = vec![0u64; set.files.len()];
    let mut kept_files = Vec::new();
    for (i, f) in set.files.into_iter().enumerate() {
        if used[i] {
            remap[i] = kept_files.len() as u64;
            kept_files.push(f);
        }
    }
    set.files = kept_files;
    for e in &mut set.edits {
        e.file = remap[e.file as usize];
        for p in &mut e.pieces {
            if let Piece::Copy(c) = p {
                c.file = remap[c.file as usize];
            }
        }
    }
    for ie in &mut set.insertions.edits {
        ie.file = remap[ie.file as usize];
        for p in &mut ie.pieces {
            if let Piece::Copy(c) = p {
                c.file = remap[c.file as usize];
            }
        }
    }
    set.edits.sort_by_key(|e| (e.file, e.lo, e.hi));
    set.insertions.edits.sort_by_key(|e| (e.file, e.at, e.side as u8, e.rank));
    set
}

fn make_flat_set(round: u64, files: Vec<FileRef>, edits: Vec<Edit>) -> EditSet {
    let mut set = make_set(round, files, edits, Vec::new());
    let provenance = set.edits.iter().map(|e| EditProvenance::from_edit(round, 0, e)).collect();
    set.flat = Some(FlatSet { cancelled: Vec::new(), provenance });
    set
}

fn apply_map(set: &EditSet, files: &dyn Files) -> BTreeMap<Vec<u8>, Vec<u8>> {
    let built = build_flat(set, files).expect("build_flat");
    let blobs: BTreeMap<Digest, Vec<u8>> = built.blobs.into_iter().collect();
    let mut out = BTreeMap::new();
    for f in &built.overlay.files {
        out.insert(f.path.clone(), blobs[&f.post.content].clone());
    }
    out
}

// ---------------------------------------------------------------------------
// §4.1 Cases 1–4

#[test]
fn m4_case1_edit_in_original_gap() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"int alpha = 1;\nint beta = 2;\n")]);
    // Pass 1: replace "alpha" (4..9) -> "first_name" (grows by 5 bytes).
    let es1 = make_set(
        1,
        vec![t0.file_ref(b"/s/a.cc")],
        vec![make_edit(0, 4, 9, vec![Piece::Literal(b"first_name".to_vec())])],
        Vec::new(),
    );
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let t1_refs = post_file_refs(&f1, &t0).unwrap();
    // In T1: "int first_name = 1;\nint beta = 2;\n"; "beta" is at 24..28 (was 19..23 in T0).
    let es2 = make_set(
        2,
        t1_refs,
        vec![make_edit(0, 24, 28, vec![Piece::Literal(b"second_name".to_vec())])],
        Vec::new(),
    );
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    assert_i4(&f1, &es2, &f2, &t0).unwrap();
    let out = apply_map(&f2, &t0);
    assert_eq!(out[b"/s/a.cc".as_slice()], b"int first_name = 1;\nint second_name = 2;\n");
    assert_eq!(f2.edits.len(), 2);
    assert_eq!((f2.edits[1].lo, f2.edits[1].hi), (19, 23));
    let prov = &f2.flat.as_ref().unwrap().provenance;
    assert_eq!(prov[0].origins[0].pass, 1);
    assert_eq!(prov[1].origins[0].pass, 2);
}

#[test]
fn m4_case2_edit_inside_written_text_and_settled_insertion() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"int old_fn() { return 0; }\n")]);
    // Pass 1: replace "old_fn" (4..10) with "ns::mid_fn", and insert a prelude before "int" (0..3).
    let es1 = make_set(
        1,
        vec![t0.file_ref(b"/s/a.cc")],
        vec![make_edit(0, 4, 10, vec![Piece::Literal(b"ns::mid_fn".to_vec())])],
        vec![make_insert(
            0,
            0,
            Side::Before,
            0,
            TokenRange { lo: 0, hi: 3 },
            vec![Piece::Literal(b"using old_ns::mid_fn;".to_vec())],
        )],
    );
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let t1_bytes = apply_map(&f1, &t0)[b"/s/a.cc".as_slice()].clone();
    let t1_str = String::from_utf8(t1_bytes.clone()).unwrap();
    // Locate "old_ns" inside settled insertion and "mid_fn" inside pass-1 written text.
    let old_ns_lo = t1_str.find("old_ns").unwrap() as u64;
    let second_mid_lo = t1_str.rfind("mid_fn").unwrap() as u64;
    let es2 = make_set(
        2,
        post_file_refs(&f1, &t0).unwrap(),
        vec![
            make_edit(0, old_ns_lo, old_ns_lo + 6, vec![Piece::Literal(b"new_ns".to_vec())]),
            make_edit(
                0,
                second_mid_lo,
                second_mid_lo + 6,
                vec![Piece::Literal(b"final_fn".to_vec())],
            ),
        ],
        Vec::new(),
    );
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    assert_i4(&f1, &es2, &f2, &t0).unwrap();
    let final_bytes = apply_map(&f2, &t0)[b"/s/a.cc".as_slice()].clone();
    let final_str = String::from_utf8(final_bytes).unwrap();
    assert!(final_str.contains("using new_ns::mid_fn;"), "got: {final_str}");
    assert!(final_str.contains("int ns::final_fn()"), "got: {final_str}");
    // Condition 2: no re-settling occurred; pass-1 insertion provenance still present.
    assert!(f2.has_insertions());
}

#[test]
fn m4_case3_edit_inside_copy_used_in_two_destinations() {
    // Source file `/s/src.h` contains "hello_world", copied into TWO distinct
    // destinations in `/s/dst.cc` by pass 1. Pass 2 edits ONLY destination 1's
    // "world" -> "earth". Destination 2 MUST remain "hello_world" untouched!
    let t0 = MemFiles::from_pairs(&[(b"/s/dst.cc", b"AAA\nBBB\n"), (b"/s/src.h", b"hello_world")]);
    let es1 = make_set(
        1,
        vec![t0.file_ref(b"/s/dst.cc"), t0.file_ref(b"/s/src.h")],
        vec![
            make_edit(0, 0, 3, vec![Piece::Copy(Place { file: 1, lo: 0, hi: 11 })]),
            make_edit(0, 4, 7, vec![Piece::Copy(Place { file: 1, lo: 0, hi: 11 })]),
        ],
        Vec::new(),
    );
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    assert_eq!(apply_map(&f1, &t0)[b"/s/dst.cc".as_slice()], b"hello_world\nhello_world\n");

    // In T1, `/s/dst.cc` is "hello_world\nhello_world\n":
    // dest 1's "world" is bytes 6..11; dest 2's "world" is bytes 18..23.
    let es2 = make_set(
        2,
        post_file_refs(&f1, &t0).unwrap(),
        vec![make_edit(0, 6, 11, vec![Piece::Literal(b"earth".to_vec())])],
        Vec::new(),
    );
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    assert_i4(&f1, &es2, &f2, &t0).unwrap();
    let out = apply_map(&f2, &t0);
    assert_eq!(
        out[b"/s/dst.cc".as_slice()],
        b"hello_earth\nhello_world\n",
        "only destination 1 changes; destination 2's Copy must stay untouched"
    );
    // Destination 1 kept a Copy of "hello_" (0..6) plus "earth"; destination 2 kept Copy(0..11).
    assert_eq!(
        f2.edits[0].pieces,
        vec![Piece::Copy(Place { file: 1, lo: 0, hi: 6 }), Piece::Literal(b"earth".to_vec())]
    );
    assert_eq!(f2.edits[1].pieces, vec![Piece::Copy(Place { file: 1, lo: 0, hi: 11 })]);
}

#[test]
fn m4_case4_edit_straddling_written_and_original_bytes() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"foo::bar::baz()")]);
    // Pass 1 replaces "bar" (5..8) -> "mid_ns" (so T1 = "foo::mid_ns::baz()").
    let mut e1 = make_edit(0, 5, 8, vec![Piece::Literal(b"mid_ns".to_vec())]);
    e1.subjects = vec![d(0x01)];
    e1.notes = vec![b"pass1-note".to_vec()];
    let es1 = make_set(1, vec![t0.file_ref(b"/s/a.cc")], vec![e1], Vec::new());
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();

    // Pass 2 straddles written text "mid_ns" (5..11) AND original "::baz" (11..16):
    // replaces "ns::baz" (9..16) -> "final_fn".
    let mut e2 = make_edit(0, 9, 16, vec![Piece::Literal(b"final_fn".to_vec())]);
    e2.subjects = vec![d(0x02)];
    e2.notes = vec![b"pass2-note".to_vec()];
    let es2 = make_set(2, post_file_refs(&f1, &t0).unwrap(), vec![e2], Vec::new());

    let f2 = flatten_with_rungs(&f1, &es2, 2, &[4], &[], &t0).unwrap();
    assert_i4(&f1, &es2, &f2, &t0).unwrap();
    assert_eq!(apply_map(&f2, &t0)[b"/s/a.cc".as_slice()], b"foo::mid_final_fn()");
    // Single merged edit over [5, 13) carrying provenance from BOTH pass 1 and pass 2.
    assert_eq!(f2.edits.len(), 1);
    assert_eq!((f2.edits[0].lo, f2.edits[0].hi), (5, 13));
    let prov = &f2.flat.as_ref().unwrap().provenance[0];
    assert_eq!(prov.origins.len(), 2);
    assert_eq!(prov.origins[0].pass, 1);
    assert_eq!(prov.origins[1].pass, 2);
    assert_eq!(prov.origins[1].rung, 4);
    assert_eq!(prov.subjects, vec![d(0x01), d(0x02)]);
    assert_eq!(prov.notes, vec![b"pass1-note".to_vec(), b"pass2-note".to_vec()]);
}

// ---------------------------------------------------------------------------
// Option A Conditions 1–7

#[test]
fn m4_cond1_one_pass_edts_ovly_patch_byte_identical() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"int foo() { return 1; }\n")]);
    let es = make_set(
        1,
        vec![t0.file_ref(b"/s/a.cc")],
        vec![make_edit(0, 4, 7, vec![Piece::Literal(b"bar".to_vec())])],
        Vec::new(),
    );
    assert!(!es.is_flat());
    let edts_bytes = es.to_bytes();
    assert!(
        slip_model::container::Reader::open(&edts_bytes, *b"EDTS", 6).unwrap().section(5).is_none(),
        "one-pass non-flat EDTS must not carry section 5"
    );
    let id = content_id(&edts_bytes).unwrap();
    let built_one_pass = slip_apply::build(&es, id, &t0).unwrap();
    let flat = settle_to_flat(&es, 1, &t0).unwrap();
    let built_flat = build_flat(&flat, &t0).unwrap();
    // Overlay file bytes and unified patch are byte-identical!
    assert_eq!(built_one_pass.blobs, built_flat.blobs);
    let mut p1 = Vec::new();
    let mut p2 = Vec::new();
    let map1: BTreeMap<Digest, Vec<u8>> = built_one_pass.blobs.iter().cloned().collect();
    let map2: BTreeMap<Digest, Vec<u8>> = built_flat.blobs.iter().cloned().collect();
    patch(&built_one_pass.overlay, &t0, &|k| Ok(map1[&k].clone()), Some(b"/s"), &mut p1).unwrap();
    patch(&built_flat.overlay, &t0, &|k| Ok(map2[&k].clone()), Some(b"/s"), &mut p2).unwrap();
    assert_eq!(p1, p2);
}

#[test]
fn m4_cond2_single_settling_no_re_settling() {
    // Non-inline insertion (multi-line -> `inline == false`) settled once
    // through `compose::settle` (never re-settled when pass 2 edits inside the
    // settled insertion bytes!).
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"int a = 1;\nint b = 2;\n")]);
    let es1 = make_set(
        1,
        vec![t0.file_ref(b"/s/a.cc")],
        Vec::new(),
        vec![make_insert(
            0,
            11,
            Side::Before,
            0,
            TokenRange { lo: 11, hi: 14 },
            vec![Piece::Literal(b"int bridge_x = 0;\nint bridge_z = 1;".to_vec())],
        )],
    );
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    assert!(f1.insertions.edits.is_empty(), "settled flat set has empty insertions.edits");
    assert_eq!(f1.edits.len(), 1);
    assert!(
        !f1.flat.as_ref().unwrap().provenance[0].origins[0].insertion.unwrap().inline,
        "multi-line insertion must settle non-inline"
    );
    let t1 = apply_map(&f1, &t0)[b"/s/a.cc".as_slice()].clone();
    let t1_str = String::from_utf8(t1.clone()).unwrap();
    let pos = t1_str.find("bridge_x").unwrap() as u64;
    let es2 = make_set(
        2,
        post_file_refs(&f1, &t0).unwrap(),
        vec![make_edit(0, pos, pos + 8, vec![Piece::Literal(b"bridge_y".to_vec())])],
        Vec::new(),
    );
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    assert_i4(&f1, &es2, &f2, &t0).unwrap();
    let t2 = apply_map(&f2, &t0)[b"/s/a.cc".as_slice()].clone();
    assert_eq!(t2, b"int a = 1;\nint bridge_y = 0;\nint bridge_z = 1;\n#line 2\nint b = 2;\n");
    assert_eq!(
        std::str::from_utf8(&t2).unwrap().matches("#line").count(),
        1,
        "settling must run exactly once (no second #line on pass 2)"
    );
}

#[test]
fn m4_cond3_mixed_same_offset_insertions_deterministic_order() {
    // Condition 3 mixed same-offset example:
    // Pass 1 inserts a NON-INLINE insertion (`using a = int;\nusing b = int;`,
    // multi-line -> `inline == false`) at offset 7 before `foo`.
    // Pass 2 inserts an INLINE insertion (`using c = int;`, single-line ->
    // `inline == true`) right before `foo` at the EXACT same T(0) offset 7!
    // Both become ONE flat edit at T(0) offset 7 with pieces in exact
    // deterministic order, provenance preserving both InsertionOrigins
    // (`inline: false` and `inline: true`), and byte-identical to sequential apply.
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"int x; foo();\n")]);
    let es1 = make_set(
        1,
        vec![t0.file_ref(b"/s/a.cc")],
        Vec::new(),
        vec![make_insert(
            0,
            7,
            Side::Before,
            10,
            TokenRange { lo: 7, hi: 10 },
            vec![Piece::Literal(b"using a = int;\nusing b = int;".to_vec())],
        )],
    );
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    assert!(
        !f1.flat.as_ref().unwrap().provenance[0].origins[0].insertion.unwrap().inline,
        "pass 1 multi-line insertion must be non-inline"
    );
    let t1 = apply_map(&f1, &t0)[b"/s/a.cc".as_slice()].clone();
    let t1_str = String::from_utf8(t1.clone()).unwrap();
    let foo_lo = t1_str.find("foo").unwrap() as u64;
    let es2 = make_set(
        2,
        post_file_refs(&f1, &t0).unwrap(),
        Vec::new(),
        vec![make_insert(
            0,
            foo_lo,
            Side::Before,
            20,
            TokenRange { lo: foo_lo, hi: foo_lo + 3 },
            vec![Piece::Literal(b"using c = int;".to_vec())],
        )],
    );
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    assert_i4(&f1, &es2, &f2, &t0).unwrap();
    assert_eq!(f2.edits.len(), 1, "same-offset mixed insertions become one flat edit");
    let t2 = apply_map(&f2, &t0)[b"/s/a.cc".as_slice()].clone();
    let t2_str = String::from_utf8(t2).unwrap();
    let pos_a = t2_str.find("using a = int;").unwrap();
    let pos_b = t2_str.find("using b = int;").unwrap();
    let pos_c = t2_str.find("using c = int;").unwrap();
    let pos_foo = t2_str.find("foo();").unwrap();
    assert!(pos_a < pos_b && pos_b < pos_c && pos_c < pos_foo, "got: {t2_str:?}");
    let origins = &f2.flat.as_ref().unwrap().provenance[0].origins;
    assert_eq!(origins.len(), 2);
    assert_eq!(origins[0].pass, 1);
    assert!(!origins[0].insertion.unwrap().inline);
    assert_eq!(origins[1].pass, 2);
    assert!(origins[1].insertion.unwrap().inline);
}

#[test]
fn m4_cond3_zero_width_meeting_replace_merges_over_union() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"0 234 6789")]);
    // Pass 1 replaces [2, 5) ("234") -> "XX".
    let es1 = make_set(
        1,
        vec![t0.file_ref(b"/s/a.cc")],
        vec![make_edit(0, 2, 5, vec![Piece::Literal(b"XX".to_vec())])],
        Vec::new(),
    );
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    // T1 = "0 XX 6789". Pass 2 binds insertions to both edges of XX.
    let token = TokenRange { lo: 2, hi: 4 };
    let es2 = make_set(
        2,
        post_file_refs(&f1, &t0).unwrap(),
        vec![],
        vec![
            make_insert(0, 2, Side::Before, 0, token, vec![Piece::Literal(b"(".to_vec())]),
            make_insert(0, 4, Side::After, 0, token, vec![Piece::Literal(b")".to_vec())]),
        ],
    );
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    assert_i4(&f1, &es2, &f2, &t0).unwrap();
    assert_eq!(f2.edits.len(), 1, "zero-width edits meeting replace merge into one flat edit");
    assert_eq!((f2.edits[0].lo, f2.edits[0].hi), (2, 5));
    assert_eq!(apply_map(&f2, &t0)[b"/s/a.cc".as_slice()], b"0 ( XX ) 6789");
}

#[test]
fn m4_cond4_provenance_unions_origins_insertions_macros_and_uncapped_notes() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"0123456789")]);
    let mut e1 = make_edit(0, 2, 6, vec![Piece::Literal(b"abcdef".to_vec())]);
    e1.subjects = vec![d(1)];
    e1.tiers = tiers::T0 | tiers::T1;
    e1.macro_site = Some(MacroSite { name_start: 2, name: b"M1".to_vec() });
    e1.notes = (0..6).map(|i| format!("n1-{i}").into_bytes()).collect();
    let es1 = make_set(1, vec![t0.file_ref(b"/s/a.cc")], vec![e1], Vec::new());
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();

    let mut e2 = make_edit(0, 3, 7, vec![Piece::Literal(b"XYZ".to_vec())]);
    e2.subjects = vec![d(2)];
    e2.tiers = tiers::T2;
    e2.macro_site = Some(MacroSite { name_start: 3, name: b"M2".to_vec() });
    e2.notes = (0..6).map(|i| format!("n2-{i}").into_bytes()).collect();
    let es2 = make_set(2, post_file_refs(&f1, &t0).unwrap(), vec![e2], Vec::new());

    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    assert_i4(&f1, &es2, &f2, &t0).unwrap();
    assert_eq!(f2.edits[0].notes.len(), FIRST_MAX, "Edit.notes stays within FIRST_MAX");
    let prov = &f2.flat.as_ref().unwrap().provenance[0];
    assert_eq!(prov.notes.len(), 12, "EditProvenance.notes is uncapped");
    assert_eq!(prov.macro_sites.len(), 2, "EditProvenance keeps every macro site");
    assert_eq!(prov.subjects, vec![d(1), d(2)]);
    assert_eq!(prov.tiers, tiers::T0 | tiers::T1 | tiers::T2);
}

#[test]
fn m4_cond5_insert_bound_to_token_written_by_base() {
    // Pass 1 writes token `fresh_tok` inside a replace edit; Pass 2 has an
    // `InsertEdit` bound to `fresh_tok` in T(1) coordinates (NOT a T(0) token).
    // `compose::check_file_insertions` validates the token against T(1) bytes;
    // no T(0) token is invented.
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"int x = old();\n")]);
    let es1 = make_set(
        1,
        vec![t0.file_ref(b"/s/a.cc")],
        vec![make_edit(0, 8, 11, vec![Piece::Literal(b"fresh_tok".to_vec())])],
        Vec::new(),
    );
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    // T1 = "int x = fresh_tok();\n"; `fresh_tok` is at 8..17.
    let es2 = make_set(
        2,
        post_file_refs(&f1, &t0).unwrap(),
        Vec::new(),
        vec![make_insert(
            0,
            8,
            Side::Before,
            0,
            TokenRange { lo: 8, hi: 17 },
            vec![Piece::Literal(b"using t = int;".to_vec())],
        )],
    );
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    assert_i4(&f1, &es2, &f2, &t0).unwrap();
    // Provenance records the T(1) token binding without inventing a T(0) token.
    let ins_origin = f2.flat.as_ref().unwrap().provenance[0]
        .origins
        .iter()
        .find_map(|o| o.insertion)
        .expect("insertion origin preserved");
    assert_eq!(ins_origin.token, TokenRange { lo: 8, hi: 17 });
}

#[test]
fn m4_cond6_empty_file_and_delete_then_repopulate() {
    let t0 = MemFiles::from_pairs(&[(b"/s/clear.h", b"legacy;\n"), (b"/s/empty.h", b"")]);
    // Pass 1: flat zero-width edit at 0..0 on empty.h; delete all bytes of clear.h.
    let f1 = make_flat_set(
        1,
        vec![t0.file_ref(b"/s/clear.h"), t0.file_ref(b"/s/empty.h")],
        vec![
            make_edit(0, 0, 8, Vec::new()),
            make_edit(1, 0, 0, vec![Piece::Literal(b"int a;\n".to_vec())]),
        ],
    );
    let t1_out = apply_map(&f1, &t0);
    assert_eq!(t1_out[b"/s/empty.h".as_slice()], b"int a;\n");
    assert_eq!(t1_out[b"/s/clear.h".as_slice()], b"");

    // Pass 2: repopulate clear.h (now empty in T1!) via zero-width edit at 0..0,
    // and append to empty.h at offset 7..7.
    let es2 = make_flat_set(
        2,
        post_file_refs(&f1, &t0).unwrap(),
        vec![
            make_edit(0, 0, 0, vec![Piece::Literal(b"int fresh;\n".to_vec())]),
            make_edit(1, 7, 7, vec![Piece::Literal(b"int b;\n".to_vec())]),
        ],
    );
    // A raw insertion must bind a real token. An empty file has none,
    // so this second image is independently flat, outside flatten's domain.
    let t2_out = apply_map(&es2, &MemFiles(t1_out));
    assert!(matches!(flatten(&f1, &es2, 2, &t0), Err(slip_apply::ApplyError::Invalid(_))));
    assert_eq!(t2_out[b"/s/clear.h".as_slice()], b"int fresh;\n");
    assert_eq!(t2_out[b"/s/empty.h".as_slice()], b"int a;\nint b;\n");
}

#[test]
fn m4_cond7_three_pass_bridge_prelude_dependent_rename_respell_delete_prelude() {
    // Condition 7 end-to-end 3-pass bridge removal fixture:
    // Pass 1: inserts bridge prelude (`InsertEdit`) + dependent rename
    //   (`Piece::Dependent`) in the SAME file -> F(1).
    // Pass 2: respells a qualifier inside the same file -> F(2).
    // Pass 3: deletes the pass-1 bridge prelude completely -> F(3).
    // Check:
    //   1) apply(F(3), T0) == apply(ES3, apply(ES2, apply(ES1, T0))) byte-for-byte
    //   2) Declared.tokens (`dependent_landings(&F(3))`) lands on the exact
    //      `Piece::Dependent` bytes in T(3) unchanged
    //   3) `slip_apply::patch` on F(3) applies cleanly to T(0).
    let t0_src =
        b"namespace ns { template<class T> void run(T& x) { x.old_dep(); ns::helper(); } }\n";
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", t0_src)]);
    let dep_lo = std::str::from_utf8(t0_src).unwrap().find("old_dep").unwrap() as u64;
    let dep_hi = dep_lo + 7;

    let prelude = b"namespace ns { using bridge_t = int; }";
    let es1 = make_set(
        1,
        vec![t0.file_ref(b"/s/a.cc")],
        vec![make_edit(
            0,
            dep_lo,
            dep_hi,
            vec![Piece::Dependent { text: b"new_dep".to_vec(), was: b"old_dep".to_vec() }],
        )],
        vec![make_insert(
            0,
            0,
            Side::Before,
            0,
            TokenRange { lo: 0, hi: 9 },
            vec![Piece::Literal(prelude.to_vec())],
        )],
    );
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let t1_bytes = apply_map(&f1, &t0)[b"/s/a.cc".as_slice()].clone();
    let t1_str = String::from_utf8(t1_bytes.clone()).unwrap();
    let prelude_end = t1_str.find("namespace ns { template").unwrap() as u64;
    assert!(prelude_end > 0, "settled prelude must precede original text: {t1_str:?}");
    assert!(t1_str.contains("x.new_dep();"));

    // Pass 2: respell `ns::helper` -> `::ns::helper`.
    let helper_lo = t1_str.find("ns::helper").unwrap() as u64;
    let es2 = make_set(
        2,
        post_file_refs(&f1, &t0).unwrap(),
        vec![make_edit(
            0,
            helper_lo,
            helper_lo + 10,
            vec![Piece::Spelled { key: d(0x42), text: b"::ns::helper".to_vec() }],
        )],
        Vec::new(),
    );
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    assert_i4(&f1, &es2, &f2, &t0).unwrap();
    let t2_bytes = apply_map(&f2, &t0)[b"/s/a.cc".as_slice()].clone();

    // Pass 3: delete the pass-1 prelude (`0..prelude_end`).
    let es3 = make_set(
        3,
        post_file_refs(&f2, &t0).unwrap(),
        vec![make_edit(0, 0, prelude_end, Vec::new())],
        Vec::new(),
    );
    let f3 = flatten(&f2, &es3, 3, &t0).unwrap();
    assert_i4(&f2, &es3, &f3, &t0).unwrap();

    // Exact 3-pass sequential comparison against T(0).
    let t3_flat = apply_map(&f3, &t0)[b"/s/a.cc".as_slice()].clone();
    let t2_mem = MemFiles::from_pairs(&[(b"/s/a.cc", &t2_bytes)]);
    let t3_seq = apply_map(&es3, &t2_mem)[b"/s/a.cc".as_slice()].clone();
    assert_eq!(t3_flat, t3_seq);
    assert_eq!(
        t3_flat,
        b"namespace ns { template<class T> void run(T& x) { x.new_dep(); ::ns::helper(); } }\n"
    );

    // Zero-width prelude edit was completely deleted and pruned from F(3)!
    assert!(
        f3.edits.iter().all(|e| !(e.lo == 0 && e.hi == 0)),
        "deleted zero-width prelude edit must be pruned"
    );

    // Declared.tokens (`dependent_landings`) reads F(3) unchanged!
    let tokens = dependent_landings(&f3).expect("dependent_landings on F(3)");
    assert_eq!(tokens.len(), 1);
    assert_eq!(f3.files[tokens[0].file].path, b"/s/a.cc");
    assert_eq!(tokens[0].was, b"old_dep");
    assert_eq!(
        &t3_flat[tokens[0].lo as usize..tokens[0].hi as usize],
        b"new_dep",
        "Declared.tokens must point to exact new_dep bytes in T(3)"
    );

    // Final patch from F(3) builds cleanly against T(0).
    let built3 = build_flat(&f3, &t0).unwrap();
    let blobs3: BTreeMap<Digest, Vec<u8>> = built3.blobs.iter().cloned().collect();
    let mut diff_out = Vec::new();
    patch(&built3.overlay, &t0, &|k| Ok(blobs3[&k].clone()), Some(b"/s"), &mut diff_out).unwrap();
    let diff_str = String::from_utf8(diff_out).unwrap();
    assert!(diff_str.contains(
        "-namespace ns { template<class T> void run(T& x) { x.old_dep(); ns::helper(); } }"
    ));
    assert!(diff_str.contains(
        "+namespace ns { template<class T> void run(T& x) { x.new_dep(); ::ns::helper(); } }"
    ));
}

// ---------------------------------------------------------------------------
// §4.2 Downstream consumers on two-pass flat sets

#[test]
fn m4_downstream_final_patch_two_pass_flat_set() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"line1 foo\nline2 bar\nline3 baz\n")]);
    let es1 = make_set(
        1,
        vec![t0.file_ref(b"/s/a.cc")],
        vec![make_edit(0, 6, 9, vec![Piece::Literal(b"FOO_LONG".to_vec())])],
        Vec::new(),
    );
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let es2 = make_set(
        2,
        post_file_refs(&f1, &t0).unwrap(),
        vec![make_edit(0, 21, 24, vec![Piece::Literal(b"BAR_2".to_vec())])],
        Vec::new(),
    );
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    let built = build_flat(&f2, &t0).unwrap();
    let blobs: BTreeMap<Digest, Vec<u8>> = built.blobs.iter().cloned().collect();
    let mut diff_out = Vec::new();
    patch(&built.overlay, &t0, &|k| Ok(blobs[&k].clone()), Some(b"/s"), &mut diff_out).unwrap();
    let diff_str = String::from_utf8(diff_out).unwrap();
    assert!(diff_str.contains("--- a.cc\n+++ a.cc\n"), "got diff:\n{diff_str}");
    assert!(diff_str.contains("+line1 FOO_LONG\n+line2 BAR_2\n"));
}

#[test]
fn m4_downstream_declared_tokens_two_pass_flat_set() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"void a() {} void b(T x) { x.old(); }\n")]);
    let old_lo = 28u64;
    let es1 = make_set(
        1,
        vec![t0.file_ref(b"/s/a.cc")],
        vec![make_edit(
            0,
            old_lo,
            old_lo + 3,
            vec![Piece::Dependent { text: b"renamed_dep".to_vec(), was: b"old".to_vec() }],
        )],
        Vec::new(),
    );
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    // Pass 2 expands `a` -> `much_longer_fn` BEFORE the dependent token!
    let es2 = make_set(
        2,
        post_file_refs(&f1, &t0).unwrap(),
        vec![make_edit(0, 5, 6, vec![Piece::Literal(b"much_longer_fn".to_vec())])],
        Vec::new(),
    );
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    let t2 = apply_map(&f2, &t0)[b"/s/a.cc".as_slice()].clone();
    let tokens = dependent_landings(&f2).unwrap();
    assert_eq!(tokens.len(), 1);
    assert_eq!(&t2[tokens[0].lo as usize..tokens[0].hi as usize], b"renamed_dep");
    assert_eq!(tokens[0].was, b"old");
}

#[test]
fn m4_copy_does_not_carry_zero_width_edit_at_hi_endpoint() {
    // Regression test for zero-width edit at `c.hi` of a surviving `Piece::Copy`:
    // File 1 has size 4 ("abcd") and a zero-width edit at offset 4 ("XY").
    // File 0 copies File 1's `[2, 4)` ("cd"). When pass 2 edits File 1 across
    // `[2, 4)`, materializing File 0's `Copy(1, 2..4)` must NOT absorb the
    // zero-width edit at offset 4 (`e.lo == c.hi` is outside `[c.lo, c.hi)`).
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"0123"), (b"/s/b.h", b"abcd")]);
    let f1 = make_flat_set(
        1,
        vec![t0.file_ref(b"/s/a.cc"), t0.file_ref(b"/s/b.h")],
        vec![
            make_edit(0, 1, 2, vec![Piece::Copy(Place { file: 1, lo: 2, hi: 4 })]),
            make_edit(1, 4, 4, vec![Piece::Literal(b"XY".to_vec())]),
        ],
    );
    assert_eq!(apply_map(&f1, &t0)[b"/s/a.cc".as_slice()], b"0cd23");
    assert_eq!(apply_map(&f1, &t0)[b"/s/b.h".as_slice()], b"abcdXY");

    let es2 = make_set(
        2,
        post_file_refs(&f1, &t0).unwrap(),
        vec![make_edit(1, 2, 4, vec![Piece::Literal(b"ZZ".to_vec())])],
        Vec::new(),
    );
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    assert_i4(&f1, &es2, &f2, &t0).unwrap();
    assert_eq!(apply_map(&f2, &t0)[b"/s/a.cc".as_slice()], b"0cd23");
    assert_eq!(apply_map(&f2, &t0)[b"/s/b.h".as_slice()], b"abZZXY");
}

// ---------------------------------------------------------------------------
// Deterministic Invariant I4 property test with automatic shrinker

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        // SplitMix64: deterministic, fast, zero external crates.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn range(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next_u64() as usize) % n }
    }
}

#[derive(Clone, Debug)]
struct PropCase {
    t0: BTreeMap<Vec<u8>, Vec<u8>>,
    es1: EditSet,
    es2: EditSet,
}

fn rand_ident(rng: &mut Rng, max_len: usize) -> Vec<u8> {
    let len = 1 + rng.range(max_len.max(1));
    let first = b"abcdefghxyz_";
    let rest = b"abcdefghxyz012_";
    let mut out = Vec::with_capacity(len);
    out.push(first[rng.range(first.len())]);
    for _ in 1..len {
        out.push(rest[rng.range(rest.len())]);
    }
    out
}

/// Generates realistic token-separated C++-like bytes so `InsertEdit` can bind
/// to genuine whole tokens while also covering spaces, semicolons, and newlines.
fn rand_source(rng: &mut Rng, max_tokens: usize) -> Vec<u8> {
    let n = 1 + rng.range(max_tokens.max(1));
    let mut out = Vec::new();
    for i in 0..n {
        if i > 0 {
            let sep = match rng.range(4) {
                0 => b"\n".as_slice(),
                1 => b";\n".as_slice(),
                _ => b" ".as_slice(),
            };
            out.extend_from_slice(sep);
        }
        out.extend_from_slice(&rand_ident(rng, 5));
    }
    if rng.range(2) == 0 {
        out.push(b'\n');
    }
    out
}

/// Returns all maximal identifier token ranges `[lo, hi)` in `bytes`.
fn ident_tokens(bytes: &[u8]) -> Vec<TokenRange> {
    let is_id = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if is_id(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_id(bytes[i]) {
                i += 1;
            }
            if !bytes[start].is_ascii_digit() {
                out.push(TokenRange { lo: start as u64, hi: i as u64 });
            }
        } else {
            i += 1;
        }
    }
    out
}

fn push_coalesced(pieces: &mut Vec<Piece>, piece: Piece) {
    match piece {
        Piece::Literal(b) if b.is_empty() => {}
        Piece::Literal(b) => {
            if let Some(Piece::Literal(prev)) = pieces.last_mut() {
                prev.extend_from_slice(&b);
            } else {
                pieces.push(Piece::Literal(b));
            }
        }
        other => pieces.push(other),
    }
}

fn rand_pieces(rng: &mut Rng, allow_empty: bool, copy_src: Option<(u64, u64, u64)>) -> Vec<Piece> {
    let count = if allow_empty { rng.range(4) } else { 1 + rng.range(3) };
    let mut pieces = Vec::new();
    for _ in 0..count {
        let kind = rng.range(if copy_src.is_some() { 6 } else { 4 });
        match kind {
            0 | 1 => {
                let bytes = rand_ident(rng, 6);
                push_coalesced(&mut pieces, Piece::Literal(bytes));
            }
            2 => {
                let bytes = rand_ident(rng, 5);
                push_coalesced(
                    &mut pieces,
                    Piece::Spelled { key: d((rng.range(5) + 1) as u8), text: bytes },
                );
            }
            3 => {
                let bytes = rand_ident(rng, 5);
                push_coalesced(&mut pieces, Piece::Dependent { text: bytes, was: b"was".to_vec() });
            }
            _ => {
                if let Some((sf, slo, shi)) = copy_src
                    && slo < shi
                {
                    push_coalesced(&mut pieces, Piece::Copy(Place { file: sf, lo: slo, hi: shi }));
                }
            }
        }
    }
    if !allow_empty && pieces.is_empty() {
        pieces.push(Piece::Literal(b"v".to_vec()));
    }
    pieces
}

fn gen_pass(
    rng: &mut Rng,
    round: u64,
    files: &[FileRef],
    file_bytes: &[Vec<u8>],
    allow_copies: bool,
) -> EditSet {
    let mut edits = Vec::new();
    let mut inserts = Vec::new();

    // Dedicated acyclic copy source range in the last non-empty file during
    // pass 1 (left unedited in pass 1 so Copies never cross; pass 2 DOES edit
    // that file to exercise Copy-source conflict materialization!).
    let copy_src =
        if allow_copies && round == 1 && files.len() >= 2 && files[files.len() - 1].size >= 2 {
            let sf = (files.len() - 1) as u64;
            let sz = files[files.len() - 1].size;
            let a = rng.range((sz - 1) as usize) as u64;
            let b = a + 1 + rng.range((sz - a) as usize) as u64;
            Some((sf, a, b))
        } else {
            None
        };

    for (fi, f) in files.iter().enumerate() {
        let sz = f.size;
        let is_copy_src_file = copy_src.is_some_and(|(sf, _, _)| sf == fi as u64);
        if sz == 0 || is_copy_src_file {
            continue;
        }
        let tokens = ident_tokens(&file_bytes[fi]);
        let mut cursor = 0u64;
        let max_ops = 1 + rng.range(4);
        let mut occupied: Vec<(u64, u64)> = Vec::new();
        for _ in 0..max_ops {
            let do_insert = !tokens.is_empty() && rng.range(3) == 0;
            if do_insert {
                let tok = tokens[rng.range(tokens.len())];
                let side = if rng.range(2) == 0 { Side::Before } else { Side::After };
                let at = match side {
                    Side::Before => tok.lo,
                    Side::After => tok.hi,
                };
                if occupied
                    .iter()
                    .any(|&(lo, hi)| (lo < at && at < hi) || (lo < tok.hi && tok.lo < hi))
                {
                    continue;
                }
                let rank = inserts.len() as u32;
                let text = if rng.range(3) == 0 {
                    // Multi-line non-inline insertion
                    let mut t = rand_ident(rng, 4);
                    t.extend_from_slice(b";\n");
                    t.extend_from_slice(&rand_ident(rng, 4));
                    t.push(b';');
                    t
                } else {
                    // Single-line inline insertion
                    let mut t = rand_ident(rng, 4);
                    t.push(b';');
                    t
                };
                inserts.push(make_insert(
                    fi as u64,
                    at,
                    side,
                    rank,
                    tok,
                    vec![Piece::Literal(text)],
                ));
            } else if cursor < sz {
                let lo = cursor + rng.range(((sz - cursor) as usize).min(4)) as u64;
                if lo >= sz {
                    break;
                }
                let hi = lo + 1 + rng.range(((sz - lo) as usize).min(6)) as u64;
                if inserts.iter().any(|ie| {
                    ie.file == fi as u64
                        && ((lo < ie.at && ie.at < hi) || (ie.token.lo < hi && lo < ie.token.hi))
                }) {
                    cursor = hi;
                    continue;
                }
                let pieces = rand_pieces(rng, true, copy_src);
                edits.push(make_edit(fi as u64, lo, hi, pieces));
                occupied.push((lo, hi));
                // Half the time advance cursor directly to `hi` so adjacent edits / deletions happen!
                cursor = if rng.range(2) == 0 { hi } else { hi + 1 };
            }
        }
    }
    make_set(round, files.to_vec(), edits, inserts)
}

fn check_case(case: &PropCase) -> Result<(), String> {
    let mem = MemFiles(case.t0.clone());
    let f1 = settle_to_flat(&case.es1, 1, &mem).map_err(|e| format!("settle_to_flat: {e:?}"))?;
    let f2 = flatten(&f1, &case.es2, 2, &mem).map_err(|e| format!("flatten: {e:?}"))?;
    // Verify wire round-trip of F(2) too!
    let f2_rt = EditSet::from_bytes(&f2.to_bytes()).map_err(|e| format!("EDTS round-trip: {e}"))?;
    if f2_rt != f2 {
        return Err("EDTS flat round-trip mismatch".to_owned());
    }
    assert_i4(&f1, &case.es2, &f2, &mem).map_err(|e| format!("{e:?}"))
}

fn shrink_case(mut failing: PropCase) -> PropCase {
    loop {
        let mut shrank = false;
        for i in (0..failing.es2.edits.len()).rev() {
            let mut cand = failing.clone();
            cand.es2.edits.remove(i);
            if check_case(&cand).is_err() {
                failing = cand;
                shrank = true;
                break;
            }
        }
        if shrank {
            continue;
        }
        for i in (0..failing.es2.insertions.edits.len()).rev() {
            let mut cand = failing.clone();
            cand.es2.insertions.edits.remove(i);
            if check_case(&cand).is_err() {
                failing = cand;
                shrank = true;
                break;
            }
        }
        if shrank {
            continue;
        }
        for i in (0..failing.es1.edits.len()).rev() {
            let mut cand = failing.clone();
            cand.es1.edits.remove(i);
            let mem = MemFiles(cand.t0.clone());
            if let Ok(refs) = post_file_refs(&cand.es1, &mem) {
                cand.es2.files = refs;
                if cand.es2.validate().is_ok() && check_case(&cand).is_err() {
                    failing = cand;
                    shrank = true;
                    break;
                }
            }
        }
        if !shrank {
            break;
        }
    }
    failing
}

#[test]
#[allow(clippy::too_many_lines)]
fn m4_property_invariant_i4_deterministic_with_shrinker() {
    let mut rng = Rng(0x4d34_4934_5750_4634);
    let paths: [&[u8]; 3] = [b"/s/a.cc", b"/s/b.cc", b"/s/c.h"];
    let mut tested = 0usize;

    let mut skip_reasons: BTreeMap<String, usize> = BTreeMap::new();
    let mut three_pass_tested = 0usize;
    for trial in 0..400 {
        let n_files = 1 + rng.range(3);
        let mut t0_map = BTreeMap::new();
        let mut t0_bytes = Vec::new();
        for (i, path) in paths.iter().take(n_files).enumerate() {
            let bytes = if (trial + i) % 9 == 0 { Vec::new() } else { rand_source(&mut rng, 8) };
            t0_map.insert(path.to_vec(), bytes.clone());
            t0_bytes.push(bytes);
        }
        let mem = MemFiles(t0_map.clone());
        let t0_refs: Vec<FileRef> = paths.iter().take(n_files).map(|p| mem.file_ref(p)).collect();

        let es1 = gen_pass(&mut rng, 1, &t0_refs, &t0_bytes, true);
        if let Err(e) = es1.validate() {
            *skip_reasons.entry(format!("es1.val: {e}")).or_default() += 1;
            continue;
        }
        let f1 = match settle_to_flat(&es1, 1, &mem) {
            Ok(f) => f,
            Err(e) => {
                *skip_reasons.entry(format!("f1: {e:?}")).or_default() += 1;
                continue;
            }
        };
        let t1_refs = post_file_refs(&f1, &mem).unwrap();
        let t1_overlay = apply_map(&f1, &mem);
        let t1_bytes: Vec<Vec<u8>> = t1_refs
            .iter()
            .map(|r| t1_overlay.get(&r.path).cloned().unwrap_or_else(|| mem.read(&r.path).unwrap()))
            .collect();

        let es2 = gen_pass(&mut rng, 2, &t1_refs, &t1_bytes, true);
        if let Err(e) = es2.validate() {
            *skip_reasons.entry(format!("es2.val: {e}")).or_default() += 1;
            continue;
        }
        let t1_mem = MemFiles(
            t1_refs.iter().zip(&t1_bytes).map(|(r, b)| (r.path.clone(), b.clone())).collect(),
        );
        if let Err(e) = slip_model::landings::layout_for_settle(&es2) {
            *skip_reasons.entry(format!("es2.lay: {e:?}")).or_default() += 1;
            continue;
        }
        if let Err(e) = settle_to_flat(&es2, 2, &t1_mem) {
            *skip_reasons.entry(format!("es2.settle: {e:?}")).or_default() += 1;
            continue;
        }

        let case = PropCase { t0: t0_map.clone(), es1, es2: es2.clone() };
        if let Err(err) = check_case(&case) {
            let minimal = shrink_case(case);
            panic!(
                "Invariant I4 property test failed on trial {trial}: {err}\n\
                 Minimal counterexample:\n  t0={:?}\n  es1.edits={:?}\n  es1.inserts={:?}\n  es2.edits={:?}\n  es2.inserts={:?}",
                minimal.t0,
                minimal.es1.edits,
                minimal.es1.insertions.edits,
                minimal.es2.edits,
                minimal.es2.insertions.edits,
            );
        }
        tested += 1;

        // Every 4th valid trial, compose a 3rd pass `F(2) -> F(3)` and verify I4!
        if tested.is_multiple_of(4) {
            let f2 = flatten(&f1, &es2, 2, &mem).unwrap();
            let t2_refs = post_file_refs(&f2, &mem).unwrap();
            let t2_overlay = apply_map(&f2, &mem);
            let t2_bytes: Vec<Vec<u8>> = t2_refs
                .iter()
                .map(|r| {
                    t2_overlay.get(&r.path).cloned().unwrap_or_else(|| mem.read(&r.path).unwrap())
                })
                .collect();
            let es3 = gen_pass(&mut rng, 3, &t2_refs, &t2_bytes, false);
            let t2_mem = MemFiles(
                t2_refs.iter().zip(&t2_bytes).map(|(r, b)| (r.path.clone(), b.clone())).collect(),
            );
            if es3.validate().is_ok()
                && slip_model::landings::layout_for_settle(&es3).is_ok()
                && settle_to_flat(&es3, 3, &t2_mem).is_ok()
            {
                let f3 = flatten(&f2, &es3, 3, &mem)
                    .unwrap_or_else(|e| panic!("3-pass trial {trial} flatten failed: {e:?}"));
                assert_i4(&f2, &es3, &f3, &mem).unwrap_or_else(|e| {
                    panic!(
                        "3-pass trial {trial} I4 failed: {e:?}\n  t0={:?}\n  f2.edits={:?}\n  es3.edits={:?}\n  es3.inserts={:?}\n  f3.edits={:?}",
                        t0_map, f2.edits, es3.edits, es3.insertions.edits, f3.edits
                    )
                });
                three_pass_tested += 1;
            }
        }
    }
    assert!(
        tested >= 280,
        "expected at least 280 valid random I4 trials, ran {tested}; skips={skip_reasons:?}"
    );
    assert!(
        three_pass_tested >= 40,
        "expected at least 40 valid 3-pass I4 trials, ran {three_pass_tested}"
    );
}

#[path = "flatten/wide.rs"]
mod wide;

mod common;
#[path = "flatten/normal.rs"]
mod normal;
#[path = "flatten/record_controls.rs"]
mod record_controls;
#[path = "flatten/set_records.rs"]
mod set_records;
