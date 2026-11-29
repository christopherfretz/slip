//! WP-174 FR5 re-check (review f): hand probes. Prints each image and writes
//! it to `$ZZ174F_OUT/<case>.cc` for clang.
#![forbid(unsafe_code)]
#![allow(clippy::all, dead_code, unused)]

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;

use slip_apply::{Files, build};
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
fn dk(k: u32) -> Digest {
    let mut a = [0x5au8; 32];
    a[..4].copy_from_slice(&k.to_le_bytes());
    Digest(a)
}

fn mk(
    files: &[(&[u8], &[u8])],
    mut edits: Vec<Edit>,
    mut insertions: Vec<InsertEdit>,
) -> Result<(EditSet, Digest, Mem), String> {
    edits.sort_by_key(|e| (e.file, e.lo, e.hi));
    insertions.sort_by_key(|e| (e.file, e.at, e.side, e.rank));
    let set = EditSet {
        scheme: SCHEME,
        plan: d(1),
        round: 1,
        transform: d(2),
        basis: d(3),
        state: SetState::Accepted,
        files: files
            .iter()
            .map(|(p, b)| FileRef { path: p.to_vec(), size: b.len() as u64, content: content_digest(b) })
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
        insertions: SetInsertions {
            edits: insertions,
            groups: vec![],
            kept: vec![],
            unresolved: vec![],
            refusals: vec![],
        },
    };
    set.validate().map_err(|e| format!("validate: {e}"))?;
    let id = formats::content_id(&set.to_bytes()).unwrap();
    let mem = Mem(files.iter().map(|(p, b)| (p.to_vec(), b.to_vec())).collect());
    Ok((set, id, mem))
}

fn ins_in(file: u64, at: u64, side: Side, rank: u32, tok: (u64, u64), pieces: Vec<Piece>) -> InsertEdit {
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
fn rep_in(file: u64, lo: u64, hi: u64, pieces: Vec<Piece>) -> Edit {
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
fn cp_from(file: u64, lo: u64, hi: u64, from: u64) -> Edit {
    rep_in(file, lo, hi, vec![Piece::Copy(Place { file: from, lo, hi })])
}
fn lit(s: &str) -> Vec<Piece> {
    vec![Piece::Literal(s.as_bytes().to_vec())]
}

type Img = (Vec<u8>, Vec<(u64, u64, Digest)>);

fn image(files: &[(&[u8], &[u8])], edits: Vec<Edit>, inss: Vec<InsertEdit>, of: &[u8]) -> Result<Img, String> {
    let (set, id, mem) = mk(files, edits, inss)?;
    let built = build(&set, id, &mem).map_err(|e| format!("{e:?}"))?;
    let Some(ofile) = built.overlay.files.iter().position(|f| f.path == of) else {
        return Err("no overlay file".into());
    };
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

/// Logical line start for every reader: clang/Kiln, trigraphs on/off.

fn sp(k: u8, s: &str) -> Vec<Piece> {
    vec![Piece::Spelled { key: d(k), text: s.as_bytes().to_vec() }]
}
fn cp(file: u64, lo: u64, hi: u64) -> Piece {
    Piece::Copy(Place { file, lo, hi })
}
fn nest(file: u64, r: &[(u64, u64)]) -> Vec<Edit> {
    r.iter().map(|&(lo, hi)| cp_from(file, lo, hi, file)).collect()
}
fn find(s: &str, n: &str) -> u64 {
    s.find(n).unwrap_or_else(|| panic!("{n:?} in {s:?}")) as u64
}

fn run(name: &str, files: &[(&[u8], &[u8])], edits: Vec<Edit>, inss: Vec<InsertEdit>, of: &[u8]) -> Option<Vec<u8>> {
    let r = image(files, edits, inss, of);
    match &r {
        Ok((b, sp)) => {
            println!("RES {name}: OK {:?} spells {:?}", String::from_utf8_lossy(b), sp.iter().map(|s| (s.0, s.1)).collect::<Vec<_>>());
            if let Some(dir) = std::env::var_os("ZZ174F_OUT") {
                let p = PathBuf::from(dir).join(format!("{name}.cc"));
                std::fs::write(p, b).unwrap();
            }
            Some(b.clone())
        }
        Err(e) => {
            println!("RES {name}: ERR {e}");
            None
        }
    }
}

const A: &[u8] = b"/src/a.cc";

fn l(s: &str) -> Piece {
    Piece::Literal(s.as_bytes().to_vec())
}

/// The rearranged-root oracle (as the implementer's `fr5_oracle`), printing
/// instead of asserting: ORACLE <name> SAME / DIFF / ROOT-ERR / COPY-ERR.
fn oracle(name: &str, files: &[(&[u8], &[u8])], of: usize, (lo, hi): (u64, u64), pieces: Vec<Piece>, inss: &[InsertEdit]) -> Option<Vec<u8>> {
    let pre = files[of].1;
    let mut new = pre[..lo as usize].to_vec();
    let mut moved: Vec<(u64, Side, (u64, u64), Vec<Piece>, (usize, u64, u32))> = Vec::new();
    for (k, p) in pieces.iter().enumerate() {
        let o = new.len() as u64;
        match p {
            Piece::Literal(b) => new.extend_from_slice(b),
            Piece::Copy(c) => {
                new.extend_from_slice(&files[c.file as usize].1[c.lo as usize..c.hi as usize]);
                for ie in inss.iter().filter(|ie| ie.file == c.file && c.lo <= ie.token.lo && ie.token.hi <= c.hi) {
                    let at = ie.at.clamp(c.lo, c.hi) - c.lo + o;
                    let tok = (ie.token.lo - c.lo + o, ie.token.hi - c.lo + o);
                    moved.push((at, ie.side, tok, ie.pieces.clone(), (1 + k, ie.at, ie.rank)));
                }
            }
            _ => panic!(),
        }
    }
    let grow = new.len() as i64 - hi as i64;
    new.extend_from_slice(&pre[hi as usize..]);
    let shift = |x: u64| if x <= lo { x } else { (x as i64 + grow) as u64 };
    for ie in inss.iter().filter(|ie| ie.file == of as u64) {
        if ie.token.hi <= lo || ie.token.lo >= hi {
            let key = (if ie.at <= lo { 0 } else { usize::MAX }, ie.at, ie.rank);
            moved.push((shift(ie.at), ie.side, (shift(ie.token.lo), shift(ie.token.hi)), ie.pieces.clone(), key));
        }
    }
    moved.sort_by_key(|m| (m.0, m.1, m.4));
    let mut root_ins = Vec::new();
    for (i, m) in moved.iter().enumerate() {
        let rank = moved[..i].iter().filter(|p| (p.0, p.1) == (m.0, m.1)).count() as u32;
        root_ins.push(ins_in(0, m.0, m.1, rank, m.2, m.3.clone()));
    }
    let path = files[of].0;
    let root = image(&[(path, &new)], vec![], root_ins, path);
    let copy = image(files, vec![rep_in(of as u64, lo, hi, pieces)], inss.to_vec(), path);
    if let Ok((b, _)) = &copy {
        if let Some(dir) = std::env::var_os("ZZ174F_OUT") {
            std::fs::write(PathBuf::from(dir).join(format!("{name}.cc")), b).unwrap();
        }
    }
    match (&root, &copy) {
        (Ok(a), Ok(b)) if a == b => println!("ORACLE {name}: SAME {:?}", String::from_utf8_lossy(&b.0)),
        (Ok(a), Ok(b)) => println!("ORACLE {name}: DIFF\n  root {:?}\n  copy {:?}", String::from_utf8_lossy(&a.0), String::from_utf8_lossy(&b.0)),
        (Err(a), Ok(b)) => println!("ORACLE {name}: ROOT-ERR {a}\n  copy {:?}", String::from_utf8_lossy(&b.0)),
        (Ok(a), Err(b)) => println!("ORACLE {name}: COPY-ERR {b}\n  root {:?}", String::from_utf8_lossy(&a.0)),
        (Err(a), Err(b)) => println!("ORACLE {name}: BOTH-ERR {a} / {b}"),
    }
    copy.ok().map(|c| c.0)
}

fn both(file: u64, name: &str, at: u64, n: &str) -> Vec<InsertEdit> {
    vec![
        ins_in(file, at, Side::Before, 0, (at, at + 1), lit(&format!("#define {name} {n} +"))),
        ins_in(file, at + 1, Side::After, 0, (at, at + 1), lit(&format!("#undef {name}"))),
    ]
}

/// MF-1: more than one gap per file with copies of two files.
#[test]
fn zzf_mf1_two_files_many_gaps() {
    let h1 = "int p = A B 0;\n";
    let h2 = "int q = C D 0;\n";
    let main = "int w = SLOT 0;\n";
    let files: &[(&[u8], &[u8])] = &[(b"/src/h1.h", h1.as_bytes()), (b"/src/h2.h", h2.as_bytes()), (b"/src/main.cc", main.as_bytes())];
    let inss = [both(0, "A", 8, "1"), both(0, "B", 10, "2"), both(1, "C", 8, "3"), both(1, "D", 10, "4")].concat();
    let m = b"/src/main.cc";
    // B D A C, spaced: expect 2 + 4 + 1 + 3 + 0
    run("mf1-2f-BDAC", files, vec![rep_in(2, 8, 12, vec![cp(0, 10, 11), l(" "), cp(1, 10, 11), l(" "), cp(0, 8, 9), l(" "), cp(1, 8, 9)])], inss.clone(), m);
    // A C B D with tabs and newlines between
    run("mf1-2f-ACBD-tab", files, vec![rep_in(2, 8, 12, vec![cp(0, 8, 9), l("\t"), cp(1, 8, 9), l("\n"), cp(0, 10, 11), l(" \t "), cp(1, 10, 11)])], inss.clone(), m);
    // adjacent: identifiers join, expect refused
    run("mf1-2f-adjacent", files, vec![rep_in(2, 8, 12, vec![cp(0, 10, 11), cp(1, 10, 11)])], inss.clone(), m);
    // a whole two-token range of each file, interleaved: (C D) (A B) (C D)
    run("mf1-2f-ranges", files, vec![rep_in(2, 8, 12, vec![cp(1, 8, 11), l(" "), cp(0, 8, 11), l(" "), cp(1, 8, 11)])], inss.clone(), m);
}

/// MF-1: the empty gap (two runs that touch) and both sides of a gap boundary.
#[test]
fn zzf_mf1_empty_gap_and_boundaries() {
    // A+B: after A and before + share offset 9 (an empty gap).
    let pre = "int v = A+B;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let t = |s: &str| lit(&format!("int {s};"));
    let inss = vec![
        ins_in(0, 8, Side::Before, 0, (8, 9), t("bA")),
        ins_in(0, 9, Side::After, 0, (8, 9), t("aA")),
        ins_in(0, 9, Side::Before, 0, (9, 10), t("bP")),
        ins_in(0, 10, Side::After, 0, (9, 10), t("aP")),
        ins_in(0, 10, Side::Before, 0, (10, 11), t("bB")),
        ins_in(0, 11, Side::After, 0, (10, 11), t("aB")),
    ];
    run("mf1-empty-root", f, vec![], inss.clone(), A);
    oracle("mf1-empty-identity", f, 0, (8, 11), vec![cp(0, 8, 9), cp(0, 9, 10), cp(0, 10, 11)], &inss);
    oracle("mf1-empty-BPA", f, 0, (8, 11), vec![cp(0, 10, 11), cp(0, 9, 10), cp(0, 8, 9)], &inss);
    oracle("mf1-empty-PAB", f, 0, (8, 11), vec![cp(0, 9, 10), cp(0, 8, 9), l(" "), cp(0, 10, 11)], &inss);
    oracle("mf1-empty-AA", f, 0, (8, 11), vec![cp(0, 8, 9), cp(0, 9, 10), cp(0, 8, 9)], &inss);
    // Three spaces t   u: B (before u) at 9, A (after t) at 12; claims B < A.
    let pre = "int v = t   u;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let inss = vec![
        ins_in(0, 9, Side::Before, 0, (12, 13), lit("int before_u;")),
        ins_in(0, 12, Side::After, 0, (8, 9), lit("int after_t;")),
    ];
    run("mf1-3sp-root", f, vec![], inss.clone(), A);
    // byte-identical file: the oracle moves the offsets to the copy edges
    oracle("mf1-3sp-split-lit", f, 0, (8, 13), vec![cp(0, 8, 10), l(" "), cp(0, 11, 13)], &inss);
    run("mf1-3sp-split-lit-img", f, vec![rep_in(0, 8, 13, vec![cp(0, 8, 10), l(" "), cp(0, 11, 13)])], inss.clone(), A);
    run("mf1-3sp-tokens-lit", f, vec![rep_in(0, 8, 13, vec![cp(0, 8, 9), l("   "), cp(0, 12, 13)])], inss.clone(), A);
    run("mf1-3sp-split", f, vec![rep_in(0, 8, 13, vec![cp(0, 8, 10), cp(0, 10, 13)])], inss.clone(), A);
    // the copies exchanged: u ... t
    oracle("mf1-3sp-xchg", f, 0, (8, 13), vec![cp(0, 12, 13), l(" "), cp(0, 8, 9)], &inss);
    // Both sides of a gap boundary: a comment ends the gap; the copies drop it.
    let pre = "int v = t /*c*/ u;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let u = find(pre, "u;");
    let inss = vec![
        ins_in(0, 9, Side::After, 0, (8, 9), lit("int after_t1;")),
        ins_in(0, 10, Side::After, 0, (8, 9), lit("int after_t2;")),
        ins_in(0, 10, Side::Before, 0, (u, u + 1), lit("int before_u_far;")),
        ins_in(0, u, Side::Before, 0, (u, u + 1), lit("int before_u;")),
        ins_in(0, u - 1, Side::After, 0, (8, 9), lit("int after_t_far;")),
    ];
    run("mf1-bnd-root", f, vec![], inss.clone(), A);
    let inss2 = vec![
        ins_in(0, 9, Side::After, 0, (8, 9), lit("int after_t1;")),
        ins_in(0, 10, Side::After, 0, (8, 9), lit("int after_t2;")),
        ins_in(0, u - 1, Side::Before, 0, (u, u + 1), lit("int before_u_far;")),
        ins_in(0, u, Side::Before, 0, (u, u + 1), lit("int before_u;")),
    ];
    run("mf1-bnd2-root", f, vec![], inss2.clone(), A);
    oracle("mf1-bnd2-drop", f, 0, (8, u + 1), vec![cp(0, 8, 9), l(" "), cp(0, u, u + 1)], &inss2);
    oracle("mf1-bnd2-drop-adj", f, 0, (8, u + 1), vec![cp(0, 8, 9), cp(0, u, u + 1)], &inss2);
    run("mf1-bnd-drop-comment", f, vec![rep_in(0, 8, u + 1, vec![cp(0, 8, 10), cp(0, u - 1, u + 1)])], inss.clone(), A);
    run("mf1-bnd-xchg", f, vec![rep_in(0, 8, u + 1, vec![cp(0, u - 1, u + 1), cp(0, 8, 10)])], inss.clone(), A);
}

/// MF-1: one copy of a file the root never includes directly, next to the
/// root's own insertions on both sides.
#[test]
fn zzf_mf1_transitive_header() {
    let h2 = "int q = B 0;\n";
    let main = "int w = SLOT;\n";
    let files: &[(&[u8], &[u8])] = &[(b"/src/deep/h2.h", h2.as_bytes()), (b"/src/main.cc", main.as_bytes())];
    let m = b"/src/main.cc";
    let inss = vec![
        ins_in(0, 8, Side::Before, 0, (8, 9), lit("int before_B;")),
        ins_in(0, 9, Side::After, 0, (8, 9), lit("int after_B;")),
        ins_in(1, 8, Side::After, 0, (6, 7), lit("int after_eq;")),
        ins_in(1, 12, Side::Before, 0, (12, 13), lit("int before_semi;")),
    ];
    oracle("mf1-trans", files, 1, (8, 12), vec![cp(0, 8, 9)], &inss);
    oracle("mf1-trans-spaced", files, 1, (8, 12), vec![cp(0, 7, 10)], &inss);
}

/// MF-2: runs carried into other directive kinds, `_Pragma`, header names,
/// `#if 0`, module and import lines, CRLF.
#[test]
fn zzf_mf2_contexts() {
    let pre = "int x = 1;\nint y = 2;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let iy = find(pre, "int y");
    let b = vec![ins_in(0, 0, Side::Before, 0, (0, 3), lit("static_assert(1);"))];
    let a = vec![ins_in(0, 10, Side::After, 0, (9, 10), lit("int q = 0;"))];
    let wraps: &[(&str, &str, &str)] = &[
        ("pragma", "\n#pragma omp parallel ", "\n"),
        ("pragma-msg", "\n#pragma message(\"", "\")\n"),
        ("error", "\n#error ", "\n"),
        ("warning", "\n#warning ", "\n"),
        ("Pragma-op", "_Pragma(\"", "\")"),
        ("Pragma-op-sp", "_Pragma( \" ", " \" )"),
        ("include-angle", "\n#include <", ">\n"),
        ("include-quote", "\n#include \"", "\"\n"),
        ("has-include", "\n#if __has_include(<", ">)\n#endif\n"),
        ("if0", "\n#if 0\n", "\n#endif\n"),
        ("if0-define", "\n#if 0\n#define Q ", "\n#endif\n"),
        ("if0-same-line", "\n#if 0\nint z; ", "\n#endif\n"),
        ("import", "\nimport ", ";\n"),
        ("export-import", "\nexport import ", ";\n"),
        ("module", "\nmodule ", ";\n"),
        ("export-module", "\nexport module ", ";\n"),
        ("dir-trailing-comment", "\n#define Q 1 /* c */ ", "\n"),
        ("dir-end-line-comment", "\n#define Q 1 // c ", "\n"),
        ("crlf-define", "\r\n#define Q ", "\r\n"),
        ("cr-define", "\r#define Q ", "\r"),
        ("line", "\n#line 10 ", "\n"),
        ("ident", "\n#ident ", "\n"),
    ];
    for &(name, open, close) in wraps {
        run(&format!("ctx-{name}-before"), f, vec![rep_in(0, iy, iy + 10, vec![l(open), cp(0, 0, 10), l(close)])], b.clone(), A);
        run(&format!("ctx-{name}-after"), f, vec![rep_in(0, iy, iy + 10, vec![l(open), cp(0, 0, 10), l(close)])], a.clone(), A);
    }
    // CRLF source, the review's shapes.
    let pre = "int x = 1;\r\n#define M int y = 2;\r\nnamespace n { M }\r\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let iy = find(pre, "int y");
    let end = find(pre, "2;") + 2;
    run("ctx-crlf-dir-before", f, vec![rep_in(0, iy, end, vec![cp(0, 0, 10)])], b.clone(), A);
    run("ctx-crlf-dir-after", f, vec![rep_in(0, iy, end, vec![cp(0, 0, 10)])], a.clone(), A);
    run("ctx-crlf-dir-before-cr", f, vec![rep_in(0, iy, end, vec![cp(0, 0, 11)])], b.clone(), A);
    run("ctx-crlf-dir-before-crlf", f, vec![rep_in(0, iy, end, vec![cp(0, 0, 12)])], b.clone(), A);
    // a run inside a pp-number, between R and its raw string, `.` and a digit, `/` and `*`
    let pre = "int x = ff; const char* s = \"(a)\"; double d = 5; int* p = &x; int m = 2 * *p;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let ff = find(pre, "ff");
    let st = find(pre, "\"(a)\"");
    let five = find(pre, "5;");
    let star = find(pre, "*p;");
    let semi = find(pre, "; int* p");
    let tgt = find(pre, "int* p");
    let bf = |lo: u64, hi: u64| vec![ins_in(0, lo, Side::Before, 0, (lo, hi), lit("int k = 0;"))];
    run("ctx-ppnum", f, vec![rep_in(0, tgt, tgt + 4, vec![l("int a = 0x"), cp(0, ff, ff + 2), l("; int*")])], bf(ff, ff + 2), A);
    run("ctx-raw-prefix", f, vec![rep_in(0, tgt, tgt + 4, vec![l("auto r = R"), cp(0, st, st + 5), l("; int*")])], bf(st, st + 5), A);
    run("ctx-dot-digit", f, vec![rep_in(0, tgt, tgt + 4, vec![l("double e = ."), cp(0, five, five + 1), l("; int*")])], bf(five, five + 1), A);
    run("ctx-slash-star", f, vec![rep_in(0, tgt, tgt + 4, vec![l("int g = 4 /"), cp(0, star, star + 2), l("; int*")])], bf(star, star + 1), A);
    let _ = semi;
}

/// MF-2: runs at a directive line's end at the root, LF and CRLF, with a
/// trailing comment; and the migration's member-level `#include` wrap.
#[test]
fn zzf_mf2_directive_line_end() {
    for (name, pre) in [
        ("lf", "#define M 1 // c\nint y = M;\n"),
        ("crlf", "#define M 1 // c\r\nint y = M;\r\n"),
        ("lf-block", "#define M 1 /* c */\nint y = M;\n"),
    ] {
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let iy = find(pre, "int y");
        let eol = find(pre, if name == "crlf" { "\r\n" } else { "\n" });
        let ins = |at: u64| vec![ins_in(0, at, Side::Before, 0, (iy, iy + 3), lit("int s = 0;"))];
        run(&format!("dle-{name}-before-at-eol"), f, vec![], ins(eol), A);
        if name == "crlf" {
            run(&format!("dle-{name}-before-mid-crlf"), f, vec![], ins(eol + 1), A);
        }
        run(&format!("dle-{name}-before-at-bol"), f, vec![], ins(iy), A);
        run(&format!("dle-{name}-before-at-eol-copy"), f, nest(0, &[(0, iy + 3)]), ins(eol), A);
    }
    // migration: a member-level #include wrapped as a unit
    let pre = "namespace legacy {\n#include <cstddef>\n}\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let h = find(pre, "#include");
    let gt = find(pre, ">\n");
    let close = find(pre, "}\n");
    let lead = ins_in(0, h, Side::Before, 0, (h, h + 1), lit("} namespace legacy {"));
    let trail = |at: u64| ins_in(0, at, Side::After, 0, (gt, gt + 1), lit("} namespace acme {"));
    run("mig-include-wrap-at-token-end", f, vec![], vec![lead.clone(), trail(gt + 1)], A);
    run("mig-include-wrap-at-next-bol", f, vec![], vec![lead.clone(), trail(gt + 2)], A);
    let _ = close;
}

/// MF-2: an `after` insertion whose bound token is replaced, with a
/// comment in its gap (anchor unknown).
#[test]
fn zzf_mf2_unknown_anchor() {
    let pre = "int OLD = 1; int v = OLD // c\n;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let o = find(pre, "OLD //");
    let nl = find(pre, "\n");
    let i = vec![ins_in(0, nl, Side::After, 0, (o, o + 3), lit("+ 0"))];
    run("unk-no-edit", f, vec![], i.clone(), A);
    run("unk-renamed", f, vec![rep_in(0, o, o + 3, lit("NEW"))], i.clone(), A);
    run("unk-renamed-copy", f, vec![rep_in(0, 0, nl, vec![cp(0, 0, nl)]), rep_in(0, o, o + 3, lit("NEW"))], i.clone(), A);
    let j = vec![ins_in(0, o + 3, Side::After, 0, (o, o + 3), lit("+ 0"))];
    run("unk-renamed-at-token-end", f, vec![rep_in(0, o, o + 3, lit("NEW"))], j, A);
    // H4: an edit in the gap that shrinks it, before a `//` comment
    let pre = "int a; /* a long comment here */ // d\nint b;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let c = find(pre, "/* a");
    let ce = find(pre, "*/ //") + 2;
    let nl = find(pre, "\n");
    let i = vec![ins_in(0, nl, Side::After, 0, (5, 6), lit("int s = 0;"))];
    run("h4-shrink", f, vec![rep_in(0, c, ce, lit("/**/"))], i.clone(), A);
    run("h4-grow", f, vec![rep_in(0, c, ce, lit("/* a much much much much longer comment here */"))], i.clone(), A);
    run("h4-shrink-copy", f, vec![rep_in(0, c, ce, vec![cp(0, c, c + 2), cp(0, ce - 2, ce)])], i.clone(), A);
}

/// SF-1: a cut right after the first `>` of a real shift, `>>=`, `>=`;
/// and a run landing between two `>`s of the post-image.
#[test]
fn zzf_sf1_greater() {
    for (name, pre, needle) in [
        ("shift", "int v = 8 >> 1;\n", ">>"),
        ("shift-assign", "int v = 8; void f() { v >>= 1; }\n", ">>="),
        ("ge", "bool b = 2 >= 1;\n", ">="),
    ] {
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let t = find(pre, needle);
        run(&format!("sf1-{name}-after-first"), f, vec![], vec![ins_in(0, t + 1, Side::After, 0, (t, t + 1), lit("/*INS*/"))], A);
        run(&format!("sf1-{name}-before-rest"), f, vec![], vec![ins_in(0, t + 1, Side::Before, 0, (t + 1, t + needle.len() as u64), lit("/*INS*/"))], A);
        run(&format!("sf1-{name}-after-first-copy"), f, nest(0, &[(0, t + 1)]), vec![ins_in(0, t + 1, Side::After, 0, (t, t + 1), lit("/*INS*/"))], A);
    }
    // the post-image join: `>` literal then a copy of a `>` carrying a before run
    let pre = "bool c = 3 > 2;\nint v = 8 Q 1;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let gt = find(pre, ">");
    let q = find(pre, "Q");
    let i = vec![ins_in(0, gt, Side::Before, 0, (gt, gt + 1), lit("/*INS*/"))];
    run("sf1-post-join-none", f, vec![rep_in(0, q, q + 1, vec![l(">"), cp(0, gt, gt + 1)])], vec![], A);
    run("sf1-post-join-gg", f, vec![rep_in(0, q, q + 1, vec![l(">"), cp(0, gt, gt + 1)])], i.clone(), A);
    oracle("sf1-post-join-gg-oracle", f, 0, (q, q + 1), vec![l(">"), cp(0, gt, gt + 1)], &i);
    let j = vec![ins_in(0, gt + 1, Side::After, 0, (gt, gt + 1), lit("/*INS*/"))];
    run("sf1-post-join-ge", f, vec![rep_in(0, q, q + 1, vec![cp(0, gt, gt + 1), l("=")])], j.clone(), A);
    // the same join with an identifier: refused
    let pre = "int c = 3 + xy;\nint v = 8 + Q;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let xy = find(pre, "xy");
    let q = find(pre, "Q");
    run("sf1-post-join-ident", f, vec![rep_in(0, q, q + 1, vec![l("a"), cp(0, xy, xy + 2)])], vec![ins_in(0, xy, Side::Before, 0, (xy, xy + 2), lit("/*INS*/"))], A);
}

/// Q3: edit-level gaps. An edit that joins a bound token to its neighbour
/// (no run at the join), cuts a splice, a CRLF, or a directive line.
#[test]
fn zzf_q3_edit_level() {
    // join: `a + b` with `+ ` deleted; the insertion is before `a` at the line start
    let pre = "int a = 1, b = 2;\nint v =\n  a + b;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let a = find(pre, "a + b");
    let b = a + 4;
    let bol = find(pre, "  a + b");
    run("q3-join-root", f, vec![rep_in(0, a + 1, b, vec![])], vec![ins_in(0, bol, Side::Before, 0, (a, a + 1), lit("int s = 0;"))], A);
    run("q3-join-after", f, vec![rep_in(0, a + 1, b, vec![])], vec![ins_in(0, a + 1, Side::After, 0, (a, a + 1), lit("+ 0"))], A);
    // an edit that puts a token into an insertion's gap
    run("q3-edit-in-gap", f, vec![rep_in(0, bol, a, lit("  -"))], vec![ins_in(0, bol, Side::Before, 0, (a, a + 1), lit("int s = 0;"))], A);
    // splice cut: the edit deletes the backslash of a splice between two lines
    let pre = "#define M 1 + \\\n  2\nint y = M;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let bs = find(pre, "\\");
    let iy = find(pre, "int y");
    let ii = vec![ins_in(0, iy, Side::Before, 0, (iy, iy + 3), lit("int s = 0;"))];
    run("q3-splice-cut", f, vec![rep_in(0, bs, bs + 1, vec![])], ii.clone(), A);
    run("q3-splice-cut-root", f, vec![], ii.clone(), A);
    // CRLF cut: a copy that ends between CR and LF, carrying an after insertion
    let pre = "int x = 1;\r\nint y = 2;\r\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let iy = find(pre, "int y");
    let ai = vec![ins_in(0, 10, Side::After, 0, (9, 10), lit("int s = 0;"))];
    run("q3-crlf-cut-root", f, vec![], ai.clone(), A);
    run("q3-crlf-cut", f, vec![rep_in(0, 0, 12, vec![cp(0, 0, 11), l("\n")])], ai.clone(), A);
    run("q3-crlf-cut2", f, vec![rep_in(0, iy, iy + 10, vec![cp(0, 0, 11), l(" int z;")])], ai.clone(), A);
    // directive line cut: an edit that removes the line ending of a directive line
    let pre = "#define M 1\nint y = M;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let nl = find(pre, "\n");
    let iy = find(pre, "int y");
    let eq = find(pre, "= M");
    run("q3-dir-cut", f, vec![rep_in(0, nl, nl + 1, lit(" "))], vec![ins_in(0, eq + 1, Side::After, 0, (eq, eq + 1), lit("0 +"))], A);
    run("q3-dir-cut-before", f, vec![rep_in(0, nl, nl + 1, lit(" "))], vec![ins_in(0, iy, Side::Before, 0, (iy, iy + 3), lit("int s = 0;"))], A);
}

/// Re-check e's line-start probes with whole bound tokens (e's used
/// one-byte ranges, which SF-1 now refuses).
#[test]
fn zzf_line_starts_whole_tokens() {
    let cases: &[(&str, &str, &str)] = &[
        ("export-splice-import", "int a; export \\\nimport x;\n", "export"),
        ("export-alone", "int a; export int f();\n", "export"),
        ("export-brace", "int a; export { int f(); }\n", "export"),
        ("int-module", "int a; int module;\n", "int module"),
        ("module-assign", "int module; int b; module = 1;\n", "module ="),
        ("module-semi", "int module; int f() { return module; }\n", "module;"),
        ("module-dot", "struct S { int x; } module; int f() { return module.x; }\n", "module.x"),
        ("pragma-hash", "int a; _Pragma(\"message(\\\"# x\\\")\") int b;\n", "_Pragma"),
        ("string-digraph", "int a; const char* s = \"%:x\";\n", "\"%:"),
        ("import-ident", "int import; int f() { return import; }\n", "import;"),
        ("import-ident-x", "int import, x; int f() { return import\n, x; }\n", "import\n"),
    ];
    for &(name, pre, needle) in cases {
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let t = find(pre, needle);
        let b = pre.as_bytes();
        let mut e = t as usize + 1;
        if b[t as usize] == b'"' {
            while b[e] != b'"' { e += 1; }
            e += 1;
        } else {
            while e < b.len() && (b[e].is_ascii_alphanumeric() || b[e] == b'_') { e += 1; }
        }
        let inss = vec![ins_in(0, t, Side::Before, 0, (t, e as u64), lit("int s = 0;"))];
        run(&format!("lsw-{name}"), f, vec![], inss.clone(), A);
        run(&format!("lsw-{name}-copy"), f, nest(0, &[(t, e as u64)]), inss.clone(), A);
    }
}

/// Shapes for the surviving mutants H2, H4, H6: run at base and under each.
#[test]
fn zzf_h_survivors() {
    // H6: the 3-space split shapes with tabs, and mixed blanks.
    for (tag, gap) in [("tab", "\t\t\t"), ("mix", " \t ")] {
        let pre = format!("int v = t{gap}u;\n");
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let inss = vec![
            ins_in(0, 9, Side::Before, 0, (12, 13), lit("int before_u;")),
            ins_in(0, 12, Side::After, 0, (8, 9), lit("int after_t;")),
        ];
        run(&format!("h6-{tag}-root"), f, vec![], inss.clone(), A);
        run(&format!("h6-{tag}-split-lit"), f, vec![rep_in(0, 8, 13, vec![cp(0, 8, 10), l(" "), cp(0, 11, 13)])], inss.clone(), A);
        run(&format!("h6-{tag}-split"), f, vec![rep_in(0, 8, 13, vec![cp(0, 8, 10), cp(0, 10, 13)])], inss.clone(), A);
        run(&format!("h6-{tag}-split-nest"), f, nest(0, &[(8, 10), (10, 13)]), inss.clone(), A);
    }
    // H2: a run that is inside a char literal only with trigraphs off.
    let pre = "int x = 1;\nint v = 1 ??' Q ' ;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let q = find(pre, "Q");
    let inss = vec![ins_in(0, 0, Side::Before, 0, (0, 3), lit("int s = 0;"))];
    run("h2-char-off-only", f, vec![rep_in(0, q, q + 1, vec![cp(0, 0, 10)])], inss.clone(), A);
    // H2: inside a directive only with trigraphs off (`??/` newline is a splice when on).
    let pre = "int x = 1;\nint v = 1; ??/\n#define D Q\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let q = find(pre, "Q");
    run("h2-dir-off-only", f, vec![rep_in(0, q, q + 1, vec![cp(0, 0, 10)])], inss.clone(), A);
    // H4: a `//` made before the bound token, a shrinking edit between it and the run.
    let pre = "int a = 1 ; /* a long comment here */\nint b;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let semi = find(pre, ";");
    let c = find(pre, "/* a");
    let ce = find(pre, "*/\n") + 2;
    let i = vec![ins_in(0, ce, Side::After, 0, (semi, semi + 1), lit("int s = 0;"))];
    run("h4-slash-none", f, vec![], i.clone(), A);
    run("h4-slash-only", f, vec![rep_in(0, semi - 1, semi, lit(" //"))], i.clone(), A);
    run("h4-slash-shrink", f, vec![rep_in(0, semi - 1, semi, lit(" //")), rep_in(0, c, ce, lit("/**/"))], i.clone(), A);
    run("h4-slash-shrink-copy", f, vec![rep_in(0, semi - 1, semi, lit(" //")), rep_in(0, c, ce, vec![cp(0, c, c + 2), cp(0, ce - 2, ce)])], i.clone(), A);
    run("h4-slash-grow", f, vec![rep_in(0, semi - 1, semi, lit(" //")), rep_in(0, c, ce, lit("/* a much much much much longer comment here */"))], i.clone(), A);
    // H4 without the `//`: the token's end inside a block comment a copy writes.
    run("h4-noslash-shrink", f, vec![rep_in(0, c, ce, lit("/**/"))], i.clone(), A);
}
