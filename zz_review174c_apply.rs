//! Review-C probes for WP-174 FR2 (MF1 fail closed, decision 7 after
//! SF1/SF2 and the sweep fixes, root/copy agreement). Not part of the PR.

#![forbid(unsafe_code)]
#![allow(clippy::all, clippy::pedantic)]

use std::collections::BTreeMap;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};

use slip_apply::{ApplyError, Files, build, plan};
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

fn mk_multi(files: &[&[u8]], mut edits: Vec<Edit>, mut insertions: Vec<InsertEdit>) -> Option<(EditSet, Digest, Mem)> {
    edits.sort_by_key(|e| (e.file, e.lo, e.hi));
    insertions.sort_by_key(|e| (e.file, e.at, e.side, e.rank));
    let paths: Vec<Vec<u8>> = (0..files.len()).map(|i| format!("/src/f{i}.cc").into_bytes()).collect();
    let set = EditSet {
        scheme: SCHEME,
        plan: d(1),
        round: 1,
        transform: d(2),
        basis: d(3),
        state: SetState::Accepted,
        files: files
            .iter()
            .zip(&paths)
            .map(|(b, p)| FileRef { path: p.clone(), size: b.len() as u64, content: content_digest(b) })
            .collect(),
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
        insertions: SetInsertions { edits: insertions, groups: vec![], kept: vec![], unresolved: vec![], refusals: vec![] },
    };
    if let Err(e) = set.validate() {
        eprintln!("invalid: {e}");
        return None;
    }
    let id = formats::content_id(&set.to_bytes()).ok()?;
    let mem = Mem(paths.into_iter().zip(files.iter().map(|b| b.to_vec())).collect());
    Some((set, id, mem))
}

fn mk_set(pre: &[u8], edits: Vec<Edit>, insertions: Vec<InsertEdit>) -> Option<(EditSet, Digest, Mem)> {
    mk_multi(&[pre], edits, insertions)
}

fn ins_f(file: u64, at: u64, side: Side, rank: u32, tok: (u64, u64), pieces: Vec<Piece>) -> InsertEdit {
    InsertEdit {
        file,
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
fn ins(at: u64, side: Side, rank: u32, tok: (u64, u64), pieces: Vec<Piece>) -> InsertEdit {
    ins_f(0, at, side, rank, tok, pieces)
}

fn rep_f(file: u64, lo: u64, hi: u64, pieces: Vec<Piece>) -> Edit {
    Edit {
        file,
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
fn rep(lo: u64, hi: u64, pieces: Vec<Piece>) -> Edit {
    rep_f(0, lo, hi, pieces)
}
fn cp(lo: u64, hi: u64) -> Piece {
    Piece::Copy(Place { file: 0, lo, hi })
}
fn lit(s: &str) -> Piece {
    Piece::Literal(s.as_bytes().to_vec())
}
fn sp(k: u8, s: &str) -> Piece {
    Piece::Spelled { key: d(k), text: s.as_bytes().to_vec() }
}
fn dep(t: &str, w: &str) -> Piece {
    Piece::Dependent { text: t.as_bytes().to_vec(), was: w.as_bytes().to_vec() }
}

fn try_run(pre: &str, edits: Vec<Edit>, insertions: Vec<InsertEdit>) -> Result<(String, Vec<(usize, usize, u8)>), String> {
    let (set, id, mem) = mk_set(pre.as_bytes(), edits, insertions).ok_or("invalid set")?;
    let built = build(&set, id, &mem).map_err(|e| format!("{e:?}"))?;
    let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
    let obs = built.overlay.spellings.iter().map(|o| (o.lo as usize, o.hi as usize, o.key.0[0])).collect();
    Ok((post, obs))
}
fn run(pre: &str, edits: Vec<Edit>, insertions: Vec<InsertEdit>) -> (String, Vec<(usize, usize, u8)>) {
    try_run(pre, edits, insertions).unwrap_or_else(|e| panic!("build: {e}"))
}

/// obligations are exactly the occurrences of each key's text
fn exact(post: &str, obs: &[(usize, usize, u8)], keys: &[(u8, &str)]) -> Result<(), String> {
    let mut want: Vec<(usize, usize, u8)> = Vec::new();
    for &(k, t) in keys {
        for (i, _) in post.match_indices(t) {
            want.push((i, i + t.len(), k));
        }
    }
    want.sort();
    let mut got = obs.to_vec();
    got.sort();
    if got == want { Ok(()) } else { Err(format!("obligations {got:?} != text {want:?} in {post:?}")) }
}

/// Every occurrence of each text starts its own logical line: only [ \t]* before
/// it on its physical line, and the previous physical line does not end in a
/// backslash (a line splice).
fn own_line(post: &str, texts: &[&str]) -> Result<(), String> {
    let b = post.as_bytes();
    for t in texts {
        for (i, _) in post.match_indices(t) {
            let ls = b[..i].iter().rposition(|&c| c == b'\n').map_or(0, |j| j + 1);
            if !b[ls..i].iter().all(|&c| c == b' ' || c == b'\t') {
                return Err(format!("{t} after code in {post:?}"));
            }
            if ls > 0 {
                let mut p = ls - 1;
                if p > 0 && b[p - 1] == b'\r' {
                    p -= 1;
                }
                if p > 0 && b[p - 1] == b'\\' {
                    return Err(format!("{t} joined to a spliced line in {post:?}"));
                }
            }
        }
    }
    Ok(())
}

fn out_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("ZZC_OUT").map(std::path::PathBuf::from)
}
fn write_out(name: &str, post: &str) {
    if let Some(dir) = out_dir() {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{name}.cpp")), post).unwrap();
    }
}

// ============================================================ Q1: MF1

fn assert_mf1(label: &str, set: &EditSet, id: Digest, mem: &Mem) {
    let r = catch_unwind(AssertUnwindSafe(|| {
        assert_eq!(layout(set).err(), Some(LayoutError::DependentWithInsertions), "{label}: layout");
        assert_eq!(dependent_landings(set).err(), Some(LayoutError::DependentWithInsertions), "{label}: dependent_landings");
        assert_eq!(landings(set).err(), Some(LayoutError::DependentWithInsertions), "{label}: landings");
        match plan(set) {
            Err(ApplyError::Invalid(m)) => assert!(m.contains("dependent"), "{label}: plan msg {m}"),
            o => panic!("{label}: plan {o:?}"),
        }
        match build(set, id, mem) {
            Err(ApplyError::Invalid(m)) => assert!(m.contains("dependent"), "{label}: build msg {m}"),
            Ok(_) => panic!("{label}: build accepted"),
            Err(e) => panic!("{label}: build {e:?}"),
        }
    }));
    assert!(r.is_ok(), "{label}: panicked");
}

#[test]
fn zzc_mf1_fr1_probes_now_fail_closed() {
    // FR1 zzb_dependent_landings_with_insertions
    let pre = "int a;\nint b = foo(x);\n";
    let foo = pre.find("foo").unwrap() as u64;
    let (s, i, m) = mk_set(pre.as_bytes(), vec![rep(foo, foo + 3, vec![dep("bar", "foo")])], vec![ins(0, Side::Before, 0, (0, 3), vec![lit("using n::y;")])]).unwrap();
    assert_mf1("fast", &s, i, &m);
    // FR1 zzb_dependent_landings_copy_path
    let pre2 = "int a;\nint b = foo(x);\nSLOT;\n";
    let foo2 = pre2.find("foo").unwrap() as u64;
    let slot = pre2.find("SLOT").unwrap() as u64;
    let (s, i, m) = mk_set(
        pre2.as_bytes(),
        vec![rep(foo2, foo2 + 3, vec![dep("bar", "foo")]), rep(slot, slot + 4, vec![cp(0, 5)])],
        vec![ins(0, Side::Before, 0, (0, 3), vec![lit("using n::y;")])],
    )
    .unwrap();
    assert_mf1("copy", &s, i, &m);
    // FR1 zzb_dependent_piece_in_insertion_has_no_landing
    let (s, i, m) = mk_set(pre.as_bytes(), vec![], vec![ins(7, Side::Before, 0, (7, 10), vec![lit("auto c = "), dep("bar", "foo"), lit("(x);")])]).unwrap();
    assert_mf1("in-insertion", &s, i, &m);
}

#[test]
fn zzc_mf1_variants() {
    let pre = "int a;\nint b = foo(x);\nSLOT;\n";
    let foo = pre.find("foo").unwrap() as u64;
    let slot = pre.find("SLOT").unwrap() as u64;
    // dependent in a replace that is only reached through a copy (nested, carried)
    let (s, i, m) = mk_set(
        pre.as_bytes(),
        vec![rep(foo, foo + 3, vec![dep("bar", "foo")]), rep(7, 23, vec![lit("/*x*/")]), rep(slot, slot + 4, vec![cp(7, 23)])],
        vec![ins(0, Side::Before, 0, (0, 3), vec![lit("g;")])],
    )
    .unwrap();
    assert_mf1("carried-only", &s, i, &m);
    // dependent piece in an insertion that is carried by a copy only (root drops it)
    let (s, i, m) = mk_set(
        pre.as_bytes(),
        vec![rep(7, 10, vec![cp(7, 10)])],
        vec![ins(7, Side::Before, 0, (7, 10), vec![dep("bar", "foo")])],
    )
    .unwrap();
    assert_mf1("dep-in-carried-insertion", &s, i, &m);
    // an insertion whose own Copy piece draws a dependent replace into it
    let (s, i, m) = mk_set(
        pre.as_bytes(),
        vec![rep(foo, foo + 3, vec![dep("bar", "foo")])],
        vec![ins(0, Side::Before, 0, (0, 3), vec![lit("auto q = "), cp(foo - 1, foo + 7), lit(";")])],
    )
    .unwrap();
    assert_mf1("insertion-copies-dependent", &s, i, &m);
    // second piece of a multi-piece replace, dependent; insertion in another file
    let a: &[u8] = b"int z;\n";
    let (s, i, m) = mk_multi(
        &[a, pre.as_bytes()],
        vec![rep_f(1, foo, foo + 3, vec![lit("::"), dep("bar", "foo")])],
        vec![ins_f(0, 0, Side::Before, 0, (0, 3), vec![lit("g;")])],
    )
    .unwrap();
    assert_mf1("cross-file", &s, i, &m);
    // control: dependent without insertions still lands exactly
    let (s, _, _) = mk_set(pre.as_bytes(), vec![rep(foo, foo + 3, vec![lit("::"), dep("bar", "foo")])], vec![]).unwrap();
    let dl = dependent_landings(&s).unwrap();
    assert_eq!(dl.len(), 1);
    assert_eq!((dl[0].lo, dl[0].hi), (foo + 2, foo + 5));
    // control: insertions without dependent: layout ok, dependent_landings empty
    let (s, _, _) = mk_set(pre.as_bytes(), vec![rep(foo, foo + 3, vec![lit("bar")])], vec![ins(0, Side::Before, 0, (0, 3), vec![lit("g;")])]).unwrap();
    assert!(layout(&s).is_ok());
    assert_eq!(dependent_landings(&s).unwrap().len(), 0);
    eprintln!("landings() on insertions without dependent: {:?}", landings(&s).err());
}

/// The public `Layout` methods stay callable on a layout with insertions.
#[test]
fn zzc_layout_methods_with_insertions() {
    let pre = "int a;\nint b = foo(x);\n";
    let foo = pre.find("foo").unwrap() as u64;
    let (s, _, _) = mk_set(pre.as_bytes(), vec![rep(foo, foo + 3, vec![sp(1, "bar")])], vec![ins(0, Side::Before, 0, (0, 3), vec![lit("g;")])]).unwrap();
    let lay = layout(&s).unwrap();
    let r = catch_unwind(AssertUnwindSafe(|| {
        let l = lay.landings();
        l.spelled.iter().map(|x| (x.lo, x.hi)).collect::<Vec<_>>()
    }));
    eprintln!("Layout::landings() with insertions: {r:?} (post has bar at {})", 7 + 3 + foo);
    let r2 = catch_unwind(AssertUnwindSafe(|| {
        let mut v = Vec::new();
        lay.for_each_spelled(|x| v.push((x.lo, x.hi)));
        v
    }));
    eprintln!("Layout::for_each_spelled() with insertions: {r2:?}");
}

// ============================================================ Q2: decision 7 shapes

struct Case {
    name: &'static str,
    pre: String,
    edits: Vec<Edit>,
    inss: Vec<InsertEdit>,
    keys: Vec<(u8, &'static str)>,
}

fn crlf(s: &str) -> String {
    s.replace('\n', "\r\n")
}
fn off(pre: &str, needle: &str) -> u64 {
    pre.find(needle).unwrap_or_else(|| panic!("{needle} in {pre:?}")) as u64
}
fn nth(pre: &str, needle: &str, n: usize) -> u64 {
    pre.match_indices(needle).nth(n).unwrap().0 as u64
}

fn q2_cases(eol_crlf: bool) -> Vec<Case> {
    let t = |s: &str| if eol_crlf { crlf(s) } else { s.to_string() };
    let mut v = Vec::new();
    // 1. splice before, root, directive insertion
    {
        let pre = t("int a = 1; \\\nint b = 2;\nint c = G + b;\n");
        let b = off(&pre, "int b");
        v.push(Case { name: "splice-root", edits: vec![], inss: vec![ins(b, Side::Before, 0, (b, b + 3), vec![lit("#define G 2")])], keys: vec![], pre });
    }
    // 1b. splice before, copy path (identity copy of the declaration)
    {
        let pre = t("int a = 1; \\\nint b = 2;\nint c = G + b;\n");
        let b = off(&pre, "int b");
        let e = off(&pre, "2;") + 2;
        v.push(Case { name: "splice-copy", edits: vec![rep(b, e, vec![cp(b, e)])], inss: vec![ins(b, Side::Before, 0, (b, b + 3), vec![lit("#define G 2")])], keys: vec![], pre });
    }
    // 1c. splice before, depth-2 copy (outer copy of line, inner copy of the declaration)
    {
        let pre = t("int a = 1; \\\nint b = 2; int d = 4;\nint c = G + b + d;\n");
        let b = off(&pre, "int b");
        let e = off(&pre, "2;") + 2;
        let le = off(&pre, "4;") + 2;
        v.push(Case {
            name: "splice-copy-depth2",
            edits: vec![rep(b, le, vec![cp(b, le)]), rep(b, e, vec![cp(b, e)])],
            inss: vec![ins(b, Side::Before, 0, (b, b + 3), vec![lit("#define G 2")]), ins(b, Side::Before, 1, (b, b + 3), vec![sp(0x52, "int s52 = 0;")])],
            keys: vec![(0x52, "int s52 = 0;")],
            pre,
        });
    }
    // 1d. splice with indentation and tabs
    {
        let pre = t("\tint a = 1; \\\n\t  int b = 2;\nint c = G + b;\n");
        let b = off(&pre, "int b");
        v.push(Case { name: "splice-tab-root", edits: vec![], inss: vec![ins(b, Side::Before, 0, (b, b + 3), vec![lit("#define G 2")])], keys: vec![], pre: pre.clone() });
        let e = off(&pre, "2;") + 2;
        v.push(Case { name: "splice-tab-copy", edits: vec![rep(b, e, vec![cp(b, e)])], inss: vec![ins(b, Side::Before, 0, (b, b + 3), vec![lit("#define G 2")])], keys: vec![], pre });
    }
    // 1e. splice with whitespace between backslash and newline (clang still splices)
    {
        let pre = t("int a = 1; \\ \nint b = 2;\nint c = G + b;\n");
        let b = off(&pre, "int b");
        v.push(Case { name: "splice-bs-space-root", edits: vec![], inss: vec![ins(b, Side::Before, 0, (b, b + 3), vec![lit("#define G 2")])], keys: vec![], pre });
    }
    // 2. consecutive leading insertions in a copy, depth 1
    {
        let pre = t("void f() {\n  int a = 1;\n  int b = a;\n}\nvoid h() {\n  SLOT;\n}\n");
        let a = off(&pre, "int a");
        let bb = off(&pre, "int b");
        let bend = off(&pre, "= a;") + 4;
        let slot = off(&pre, "SLOT");
        v.push(Case {
            name: "leading-copy-depth1",
            edits: vec![rep(slot, slot + 5, vec![cp(a, bend)])],
            inss: vec![
                ins(a, Side::Before, 0, (a, a + 3), vec![sp(0x53, "int s53 = 0;")]),
                ins(a, Side::Before, 1, (a, a + 3), vec![sp(0x54, "int s54 = 0;")]),
                ins(bb, Side::Before, 0, (bb, bb + 3), vec![sp(0x55, "int s55 = 0;")]),
            ],
            keys: vec![(0x53, "int s53 = 0;"), (0x54, "int s54 = 0;"), (0x55, "int s55 = 0;")],
            pre,
        });
    }
    // 2b. depth 2: outer copy of h's body draws a copy of f's declaration
    {
        let pre = t("void f() {\n  int a = 1;\n}\nvoid h() {\n    XX;\n}\nvoid k() {\n\tSLOT;\n}\n");
        let a = off(&pre, "int a");
        let aend = off(&pre, "1;") + 2;
        let xx = off(&pre, "XX");
        let slot = off(&pre, "SLOT");
        v.push(Case {
            name: "leading-copy-depth2",
            edits: vec![rep(xx, xx + 3, vec![cp(a, aend)]), rep(slot, slot + 5, vec![cp(xx - 4, xx + 3)])],
            inss: vec![
                ins(a, Side::Before, 0, (a, a + 3), vec![sp(0x56, "int s56 = 0;")]),
                ins(a, Side::Before, 1, (a, a + 3), vec![sp(0x57, "int s57 = 0;")]),
            ],
            keys: vec![(0x56, "int s56 = 0;"), (0x57, "int s57 = 0;")],
            pre,
        });
    }
    // 2c. two consecutive leading copies, after code on the line
    {
        let pre = t("void f() {\n  int a = 1;\n  int b = 2;\n}\nvoid h() { SLOT; }\n");
        let a = off(&pre, "int a");
        let aend = off(&pre, "1;") + 2;
        let bb = off(&pre, "int b");
        let bend = off(&pre, "2;") + 2;
        let slot = off(&pre, "SLOT");
        v.push(Case {
            name: "two-leading-copies-after-code",
            edits: vec![rep(slot, slot + 5, vec![cp(a, aend), lit(" "), cp(bb, bend)])],
            inss: vec![
                ins(a, Side::Before, 0, (a, a + 3), vec![sp(0x58, "int s58 = 0;")]),
                ins(bb, Side::Before, 0, (bb, bb + 3), vec![sp(0x59, "int s59 = 0;")]),
            ],
            keys: vec![(0x58, "int s58 = 0;"), (0x59, "int s59 = 0;")],
            pre,
        });
    }
    // 3. byte 0, root and copy
    {
        let pre = t("int b = G;\n");
        v.push(Case { name: "byte0-root", edits: vec![], inss: vec![ins(0, Side::Before, 0, (0, 3), vec![lit("#define G 1")])], keys: vec![], pre: pre.clone() });
        v.push(Case { name: "byte0-copy", edits: vec![rep(0, 10, vec![cp(0, 10)])], inss: vec![ins(0, Side::Before, 0, (0, 3), vec![lit("#define G 1"), ]), ins(0, Side::Before, 1, (0, 3), vec![sp(0x5a, "int s5a = G;")])], keys: vec![(0x5a, "int s5a = G;")], pre });
    }
    // 4. EOF: after the last token, with and without a final newline
    {
        let pre = t("int b = 2;");
        v.push(Case { name: "eof-nonl-root", edits: vec![], inss: vec![ins(10, Side::After, 0, (9, 10), vec![sp(0x5b, "int s5b = b;")])], keys: vec![(0x5b, "int s5b = b;")], pre: pre.clone() });
        v.push(Case { name: "eof-nonl-copy", edits: vec![rep(0, 10, vec![cp(0, 10)])], inss: vec![ins(10, Side::After, 0, (9, 10), vec![sp(0x5b, "int s5b = b;")])], keys: vec![(0x5b, "int s5b = b;")], pre });
        let pre = t("int b = 2;\n");
        v.push(Case { name: "eof-nl-root", edits: vec![], inss: vec![ins(10, Side::After, 0, (9, 10), vec![sp(0x5c, "int s5c = b;")])], keys: vec![(0x5c, "int s5c = b;")], pre: pre.clone() });
        v.push(Case { name: "eof-nl-copy", edits: vec![rep(0, 10, vec![cp(0, 10)])], inss: vec![ins(10, Side::After, 0, (9, 10), vec![sp(0x5c, "int s5c = b;")])], keys: vec![(0x5c, "int s5c = b;")], pre });
    }
    // 5. batch of 3, middle ends in a backslash (root and copy)
    {
        let pre = t("int b = 2;\nint c = G3 + b;\n");
        let mk = || {
            vec![
                ins(0, Side::Before, 0, (0, 3), vec![sp(0x5d, "int s5d = 1;")]),
                ins(0, Side::Before, 1, (0, 3), vec![sp(0x5e, "int s5e = 2;"), lit(" \\")]),
                ins(0, Side::Before, 2, (0, 3), vec![lit("#define G3 3")]),
            ]
        };
        v.push(Case { name: "batch3-mid-bs-root", edits: vec![], inss: mk(), keys: vec![(0x5d, "int s5d = 1;"), (0x5e, "int s5e = 2;")], pre: pre.clone() });
        v.push(Case { name: "batch3-mid-bs-copy", edits: vec![rep(0, 10, vec![cp(0, 10)])], inss: mk(), keys: vec![(0x5d, "int s5d = 1;"), (0x5e, "int s5e = 2;")], pre: pre.clone() });
        // last one ends in a backslash: joins the bound token's line
        let mk2 = || {
            vec![
                ins(0, Side::Before, 0, (0, 3), vec![sp(0x5d, "int s5d = 1;")]),
                ins(0, Side::Before, 1, (0, 3), vec![sp(0x5e, "int s5e = 2;"), lit(" // tail \\")]),
            ]
        };
        let pre2 = t("int b = 2;\nint c = b;\n");
        v.push(Case { name: "batch2-last-bs-root", edits: vec![], inss: mk2(), keys: vec![(0x5d, "int s5d = 1;"), (0x5e, "int s5e = 2;")], pre: pre2 });
        // middle ends in backslash AFTER code: started_after_code batch
        let pre3 = t("int b = 2; int c = G3 + b;\n");
        let c = off(&pre3, "int c");
        v.push(Case {
            name: "batch3-mid-bs-after-code",
            edits: vec![],
            inss: vec![
                ins(c, Side::Before, 0, (c, c + 3), vec![sp(0x5d, "int s5d = 1;")]),
                ins(c, Side::Before, 1, (c, c + 3), vec![sp(0x5e, "int s5e = 2;"), lit(" \\")]),
                ins(c, Side::Before, 2, (c, c + 3), vec![lit("#define G3 3")]),
            ],
            keys: vec![(0x5d, "int s5d = 1;"), (0x5e, "int s5e = 2;")],
            pre: pre3,
        });
    }
    // 6. two insertions at different offsets with only whitespace between (both bound to b)
    {
        let pre = t("void f() {\n    int b = 2;\n}\nvoid h() {\n  SLOT;\n}\n");
        let b = off(&pre, "int b");
        let ls = nth(&pre, "\n", 0) + 1;
        let slot = off(&pre, "SLOT");
        let mk = || vec![ins(ls + 1, Side::Before, 0, (b, b + 3), vec![sp(0x60, "int s60 = 0;")]), ins(ls + 3, Side::Before, 0, (b, b + 3), vec![sp(0x61, "int s61 = 0;")])];
        v.push(Case { name: "ws-gap-root", edits: vec![], inss: mk(), keys: vec![(0x60, "int s60 = 0;"), (0x61, "int s61 = 0;")], pre: pre.clone() });
        let bend = off(&pre, "2;") + 2;
        v.push(Case { name: "ws-gap-copy", edits: vec![rep(slot, slot + 5, vec![cp(ls, bend)])], inss: mk(), keys: vec![(0x60, "int s60 = 0;"), (0x61, "int s61 = 0;")], pre });
    }
    // 7. copy whose range starts at the newline of a splice (backslash outside the copy)
    {
        let pre = t("int a = 1; \\\nint b = 2;\nint c = G + b;\n");
        let nlpos = off(&pre, "\\") + 1;
        let b = off(&pre, "int b");
        let e = off(&pre, "2;") + 2;
        v.push(Case { name: "splice-copy-from-newline", edits: vec![rep(nlpos, e, vec![cp(nlpos, e)])], inss: vec![ins(b, Side::Before, 0, (b, b + 3), vec![lit("#define G 2")])], keys: vec![], pre });
    }
    // 8. two insertions at two offsets bound to one token; copy collapses them
    {
        let pre = t("  int b = 2;\n");
        let mk = || vec![ins(0, Side::Before, 1, (2, 5), vec![lit("#define G 1")]), ins(2, Side::Before, 0, (2, 5), vec![sp(0x62, "int s62 = G;")])];
        v.push(Case { name: "order-root", edits: vec![], inss: mk(), keys: vec![(0x62, "int s62 = G;")], pre: pre.clone() });
        v.push(Case { name: "order-copy", edits: vec![rep(2, 12, vec![cp(2, 12)])], inss: mk(), keys: vec![(0x62, "int s62 = G;")], pre });
    }
    v
}

#[test]
fn zzc_q2_shapes() {
    let mut fails = Vec::new();
    for crlf_mode in [false, true] {
        for c in q2_cases(crlf_mode) {
            let name = format!("{}{}", c.name, if crlf_mode { "-crlf" } else { "" });
            match try_run(&c.pre, c.edits, c.inss) {
                Ok((post, obs)) => {
                    eprintln!("{name}: {:?}\n    -> {post:?}", c.pre);
                    if let Err(e) = exact(&post, &obs, &c.keys) {
                        fails.push(format!("{name}: {e}"));
                    }
                    for (k, t) in &c.keys {
                        if !post.contains(t) {
                            fails.push(format!("{name}: key {k:x} lost"));
                        }
                    }
                    write_out(&name, &post);
                }
                Err(e) => fails.push(format!("{name}: build error {e}")),
            }
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

// ============================================================ Q3: root vs copy differential

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, pct: u64) -> bool {
        self.below(100) < pct
    }
}

#[derive(Clone, Copy, Debug)]
struct Tok {
    lo: u64,
    hi: u64,
    line_start: u64,
    first: bool,
}

fn gen_pre(r: &mut Rng) -> (String, Vec<Tok>, Vec<(u64, u64)>) {
    let crlf = r.chance(40);
    let mixed = r.chance(15);
    let indents = ["", "  ", "\t", " \t", "    "];
    let words = ["aa", "bb", "cc", ";", "(", ")"];
    let mut s = String::new();
    let mut toks = Vec::new();
    let mut lines = Vec::new();
    let nl = 1 + r.below(4);
    for _ in 0..nl {
        let ls = s.len() as u64;
        s.push_str(indents[r.below(indents.len() as u64) as usize]);
        let k = 1 + r.below(3);
        for j in 0..k {
            if j > 0 && r.chance(60) {
                s.push(' ');
            }
            let w = words[r.below(words.len() as u64) as usize];
            let lo = s.len() as u64;
            s.push_str(w);
            toks.push(Tok { lo, hi: s.len() as u64, line_start: ls, first: j == 0 });
        }
        if r.chance(15) {
            s.push_str(" \\");
        }
        let le = s.len() as u64;
        lines.push((ls, le));
        let use_crlf = if mixed { r.chance(50) } else { crlf };
        s.push_str(if use_crlf { "\r\n" } else { "\n" });
    }
    if r.chance(15) {
        // drop the final newline
        while s.ends_with('\n') || s.ends_with('\r') {
            s.pop();
        }
    }
    (s, toks, lines)
}

#[derive(Clone)]
struct GIns {
    at: u64,
    side: Side,
    rank: u32,
    tok: Tok,
    key: u8,
    text: String,
}

fn gen_ins(r: &mut Rng, toks: &[Tok]) -> Vec<GIns> {
    let n = 1 + r.below(4);
    let mut out: Vec<GIns> = Vec::new();
    for i in 0..n {
        let t = toks[r.below(toks.len() as u64) as usize];
        let (at, side) = if r.chance(30) {
            (t.hi, Side::After)
        } else if t.first && t.lo > t.line_start && r.chance(40) {
            (t.line_start + r.below(t.lo - t.line_start + 1), Side::Before)
        } else {
            (t.lo, Side::Before)
        };
        let rank = r.below(3) as u32;
        if out.iter().any(|g| g.at == at && g.side == side && g.rank == rank) {
            continue;
        }
        let key = 0x40 + i as u8;
        out.push(GIns { at, side, rank, tok: t, key, text: format!("Q{i}z;") });
    }
    out
}

fn to_ins(g: &[GIns]) -> Vec<InsertEdit> {
    g.iter().map(|g| ins(g.at, g.side, g.rank, (g.tok.lo, g.tok.hi), vec![sp(g.key, &g.text)])).collect()
}
fn keys_of(g: &[GIns]) -> Vec<(u8, &str)> {
    g.iter().map(|g| (g.key, g.text.as_str())).collect()
}

/// The token-aligned cut points of the pre-image: token edges and line starts/ends.
fn cuts(pre: &str, toks: &[Tok], lines: &[(u64, u64)]) -> Vec<u64> {
    let mut c: Vec<u64> = toks.iter().flat_map(|t| [t.lo, t.hi]).chain(lines.iter().flat_map(|l| [l.0, l.1])).collect();
    c.push(pre.len() as u64);
    c.sort();
    c.dedup();
    c
}

#[test]
fn zzc_q3_root_vs_copy_differential() {
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    let mut stats: BTreeMap<String, u64> = BTreeMap::new();
    let mut examples: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut hard = Vec::new();
    let bump = |stats: &mut BTreeMap<String, u64>, k: &str| *stats.entry(k.to_string()).or_default() += 1;
    for _ in 0..20000 {
        let (pre, toks, lines) = gen_pre(&mut r);
        let g = gen_ins(&mut r, &toks);
        let keys = keys_of(&g);
        let root = match try_run(&pre, vec![], to_ins(&g)) {
            Ok(x) => x,
            Err(e) => {
                hard.push(format!("root build failed {e} for {pre:?}"));
                continue;
            }
        };
        if let Err(e) = exact(&root.0, &root.1, &keys) {
            hard.push(format!("root obligations: {e}"));
        }
        let texts: Vec<&str> = g.iter().map(|g| g.text.as_str()).collect();
        if let Err(e) = own_line(&root.0, &texts) {
            hard.push(format!("root own line: {e}"));
        }
        for gg in &g {
            if root.0.matches(&gg.text).count() != 1 {
                hard.push(format!("root count for {} in {:?}", gg.text, root.0));
            }
        }
        let cs = cuts(&pre, &toks, &lines);
        // shape
        let shape = r.below(4);
        let pick = |r: &mut Rng| -> (u64, u64) {
            let a = cs[r.below(cs.len() as u64) as usize];
            let b = cs[r.below(cs.len() as u64) as usize];
            (a.min(b), a.max(b))
        };
        let mut edits = Vec::new();
        let label;
        match shape {
            0 => {
                let (lo, hi) = pick(&mut r);
                if lo == hi {
                    continue;
                }
                edits.push(rep(lo, hi, vec![cp(lo, hi)]));
                label = "single";
            }
            1 => {
                let (lo, hi) = pick(&mut r);
                let (a, b) = pick(&mut r);
                if lo == hi || a == b || !(lo <= a && b <= hi) || (a, b) == (lo, hi) {
                    continue;
                }
                edits.push(rep(lo, hi, vec![cp(lo, hi)]));
                edits.push(rep(a, b, vec![cp(a, b)]));
                label = "nested";
            }
            2 => {
                let (lo, hi) = pick(&mut r);
                let inner: Vec<u64> = cs.iter().copied().filter(|&m| lo < m && m < hi).collect();
                if inner.is_empty() {
                    continue;
                }
                let m = inner[r.below(inner.len() as u64) as usize];
                edits.push(rep(lo, hi, vec![cp(lo, m), cp(m, hi)]));
                label = "split";
            }
            _ => {
                let (a, b) = pick(&mut r);
                let (c, e) = pick(&mut r);
                if a == b || c == e || !(b <= c || e <= a) {
                    continue;
                }
                edits.push(rep(a, b, vec![cp(a, b)]));
                edits.push(rep(c, e, vec![cp(c, e)]));
                label = "two";
            }
        }
        bump(&mut stats, &format!("{label}.tried"));
        let res = try_run(&pre, edits.clone(), to_ins(&g));
        let (post, obs) = match res {
            Ok(x) => x,
            Err(e) => {
                bump(&mut stats, &format!("{label}.refused"));
                let k = format!("refused:{}", e.rsplit(": ").next().unwrap_or(""));
                let ex = examples.entry(k).or_default();
                if ex.len() < 3 {
                    ex.push(format!("{pre:?} edits={:?} ins={:?} -> {e}", edits.iter().map(|e| (e.lo, e.hi)).collect::<Vec<_>>(), g.iter().map(|g| (g.at, g.side, g.tok.lo, g.tok.hi)).collect::<Vec<_>>()));
                }
                continue;
            }
        };
        bump(&mut stats, &format!("{label}.built"));
        // decision 7 on the wrapped variant
        if let Err(e) = exact(&post, &obs, &keys) {
            hard.push(format!("{label} obligations: {e}"));
        }
        if let Err(e) = own_line(&post, &texts) {
            bump(&mut stats, &format!("{label}.OWNLINE-VIOLATION"));
            bump(&mut stats, "all.OWNLINE-VIOLATION");
            let ex = examples.entry("OWNLINE-VIOLATION".into()).or_default();
            if ex.len() < 6 {
                ex.push(format!("{e} edits={:?}", edits.iter().map(|e| (e.lo, e.hi, e.pieces.iter().filter_map(|p| if let Piece::Copy(pl) = p { Some((pl.lo, pl.hi)) } else { None }).collect::<Vec<_>>())).collect::<Vec<_>>()));
            }
        }
        for gg in &g {
            let n = post.matches(&gg.text).count();
            if n != 1 {
                hard.push(format!("{label}: count {n} for {} pre={pre:?} post={post:?} edits={:?} ins={:?}", gg.text, edits.iter().map(|e| (e.lo, e.hi)).collect::<Vec<_>>(), g.iter().map(|g| (g.at, g.side, g.tok.lo, g.tok.hi)).collect::<Vec<_>>()));
            }
        }
        if post == root.0 {
            bump(&mut stats, &format!("{label}.identical"));
            if obs != root.1 {
                hard.push(format!("{label}: same text, different obligations"));
            }
        } else {
            // classify: does any carried insertion have at == the copy's hi (after-edge)?
            let edge_after = g.iter().any(|gg| {
                edits.iter().any(|e| {
                    e.pieces.iter().any(|p| matches!(p, Piece::Copy(pl) if pl.lo <= gg.tok.lo && gg.tok.hi <= pl.hi && gg.at == pl.hi))
                })
            });
            let edge_lo = g.iter().any(|gg| {
                edits.iter().any(|e| {
                    e.pieces.iter().any(|p| matches!(p, Piece::Copy(pl) if pl.lo <= gg.tok.lo && gg.tok.hi <= pl.hi && gg.at < pl.lo))
                })
            });
            let strip = |s: &str| s.replace([' ', '\t'], "");
            let unblank = |s: &str| {
                let mut t = strip(s).replace("\r\n", "\n");
                while t.contains("\n\n") {
                    t = t.replace("\n\n", "\n");
                }
                t
            };
            let sorted = |s: &str| {
                let mut v: Vec<String> = unblank(s).split('\n').map(str::to_string).collect();
                v.sort();
                v
            };
            let shape = if strip(&post) == strip(&root.0) {
                "ws"
            } else if unblank(&post) == unblank(&root.0) {
                "blank-line"
            } else if sorted(&post) == sorted(&root.0) {
                "order"
            } else {
                hard.push(format!("{label}: SEMANTIC diff pre={pre:?} root={:?} copy={post:?}", root.0));
                "semantic"
            };
            let cls = format!("diff.{shape}.{}", if edge_after { "after-at-copy-hi" } else if edge_lo { "at-before-copy-lo" } else { "other" });
            bump(&mut stats, &format!("{label}.{cls}"));
            bump(&mut stats, &format!("all.{cls}"));
            let ex = examples.entry(format!("{cls}")).or_default();
            if ex.len() < 3 {
                ex.push(format!(
                    "pre={pre:?}\n      edits={:?} ins={:?}\n      root={:?}\n      copy={post:?}",
                    edits.iter().map(|e| (e.lo, e.hi, e.pieces.iter().filter_map(|p| if let Piece::Copy(pl) = p { Some((pl.lo, pl.hi)) } else { None }).collect::<Vec<_>>())).collect::<Vec<_>>(),
                    g.iter().map(|g| (g.at, g.side, g.rank, g.tok.lo, g.tok.hi)).collect::<Vec<_>>(),
                    root.0
                ));
            }
        }
    }
    eprintln!("stats: {stats:#?}");
    for (k, v) in &examples {
        eprintln!("== {k}");
        for e in v {
            eprintln!("   {e}");
        }
    }
    hard.truncate(20);
    assert!(hard.is_empty(), "{}", hard.join("\n"));
}

// ============================================================ Q3: hand-written differentials

#[test]
fn zzc_q3_hand_differentials() {
    let mut fails = Vec::new();
    let mut cmp = |name: &str, pre: &str, edits: Vec<Edit>, inss: Vec<InsertEdit>| {
        let (r, ro) = run(pre, vec![], inss.clone());
        match try_run(pre, edits, inss) {
            Ok((c, co)) => {
                eprintln!("{name}:\n   root={r:?}\n   copy={c:?}");
                if r != c || ro != co {
                    fails.push(format!("{name}: root {r:?} != copy {c:?}"));
                }
            }
            Err(e) => fails.push(format!("{name}: copy build {e}")),
        }
    };
    // tabs + spaces, insertion offset in the indentation, copy starts at the token
    let pre = "\t  foo;\n";
    cmp("at-in-indent-copy-at-token", pre, vec![rep(3, 7, vec![cp(3, 7)])], vec![ins(1, Side::Before, 0, (3, 6), vec![sp(1, "G1;")])]);
    // copy starts mid-indentation
    cmp("copy-mid-indent", pre, vec![rep(1, 7, vec![cp(1, 7)])], vec![ins(3, Side::Before, 0, (3, 6), vec![sp(1, "G1;")])]);
    // copy covers the whole line incl. indentation and eol
    cmp("copy-whole-line", pre, vec![rep(0, 8, vec![cp(0, 8)])], vec![ins(3, Side::Before, 0, (3, 6), vec![sp(1, "G1;")])]);
    // nested: outer whole line, inner just the token; CRLF
    let pre = "  aa bb;\r\n  cc;\r\n";
    cmp("nested-crlf", pre, vec![rep(0, 17, vec![cp(0, 17)]), rep(5, 7, vec![cp(5, 7)])], vec![ins(5, Side::Before, 0, (5, 7), vec![sp(1, "G1;")]), ins(12, Side::Before, 0, (12, 14), vec![sp(2, "G2;")])]);
    // split copy at the token with two batches either side
    let pre = "  aa;bb;\n";
    cmp("split-at-adjacent", pre, vec![rep(0, 9, vec![cp(0, 5), cp(5, 9)])], vec![ins(5, Side::After, 0, (4, 5), vec![sp(1, "G1;")]), ins(5, Side::Before, 0, (5, 7), vec![sp(2, "G2;")])]);
    // after-insertion at the copy's hi before an EOL
    let pre = "  aa;\n  bb;\n";
    cmp("after-at-copy-hi-before-eol", pre, vec![rep(2, 5, vec![cp(2, 5)])], vec![ins(5, Side::After, 0, (4, 5), vec![sp(1, "G1;")])]);
    // after-insertion at the copy's hi mid-line
    let pre = "  aa; bb;\n";
    cmp("after-at-copy-hi-mid-line", pre, vec![rep(2, 5, vec![cp(2, 5)])], vec![ins(5, Side::After, 0, (4, 5), vec![sp(1, "G1;")])]);
    // depth 2 with a splice before and indentation
    let pre = "x = 1; \\\n   aa bb;\n";
    cmp("depth2-splice", pre, vec![rep(9, 18, vec![cp(9, 18)]), rep(12, 14, vec![cp(12, 14)])], vec![ins(12, Side::Before, 0, (12, 14), vec![sp(1, "G1;")]), ins(12, Side::Before, 1, (12, 14), vec![sp(2, "G2;")])]);
    // a copy whose range starts at the newline of a backslash-newline
    let pre = "x = 1; \\\nfoo;\n";
    cmp("copy-starts-at-splice-newline", pre, vec![rep(8, 13, vec![cp(8, 13)])], vec![ins(9, Side::Before, 0, (9, 12), vec![sp(1, "G1;")])]);
    let pre = "x = 1; \\\r\nfoo;\r\n";
    cmp("copy-starts-at-splice-cr", pre, vec![rep(8, 15, vec![cp(8, 15)])], vec![ins(10, Side::Before, 0, (10, 13), vec![sp(1, "G1;")])]);
    cmp("copy-starts-at-splice-lf-of-crlf", pre, vec![rep(9, 15, vec![cp(9, 15)])], vec![ins(10, Side::Before, 0, (10, 13), vec![sp(1, "G1;")])]);
    // two insertions at different offsets, one token: order by offset at the root
    let pre = "  foo;\n";
    cmp("order-two-offsets", pre, vec![rep(2, 6, vec![cp(2, 6)])], vec![ins(0, Side::Before, 1, (2, 5), vec![sp(1, "G1;")]), ins(2, Side::Before, 0, (2, 5), vec![sp(2, "G2;")])]);
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}
