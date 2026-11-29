//! WP-174 FR5 re-check (review g): hand probes. Prints each image and writes
//! it to `$ZZ174G_OUT/<case>.cc` for clang.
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
            if let Some(dir) = std::env::var_os("ZZ174G_OUT") {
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

fn ins(at: u64, side: Side, tok: (u64, u64), s: &str) -> InsertEdit {
    ins_in(0, at, side, 0, tok, lit(s))
}

/// Q1 / context: a single copy of a source's own Kiln-split `>>` (one piece,
/// consecutive offsets) placed where Kiln does not split it.
#[test]
fn zzg_copy_of_split_elsewhere() {
    let pre = "template <class T> struct A {};\nA<A<int>> x;\nint v = 8 Q 1;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let g = find(pre, ">>");
    let q = find(pre, "Q");
    let bi = vec![ins(g + 1, Side::Before, (g + 1, g + 2), "/*INS*/")];
    let ai = vec![ins(g + 1, Side::After, (g, g + 1), "/*INS*/")];
    run("ce-root-before", f, vec![], bi.clone(), A);
    run("ce-root-after", f, vec![], ai.clone(), A);
    run("ce-edit-only", f, vec![rep_in(0, q, q + 1, vec![cp(0, g, g + 2)])], vec![], A);
    run("ce-one-copy-before", f, vec![rep_in(0, q, q + 1, vec![cp(0, g, g + 2)])], bi.clone(), A);
    run("ce-one-copy-after", f, vec![rep_in(0, q, q + 1, vec![cp(0, g, g + 2)])], ai.clone(), A);
    run("ce-two-copies-before", f, vec![rep_in(0, q, q + 1, vec![cp(0, g, g + 1), cp(0, g + 1, g + 2)])], bi.clone(), A);
    run("ce-two-copies-after", f, vec![rep_in(0, q, q + 1, vec![cp(0, g, g + 1), cp(0, g + 1, g + 2)])], ai.clone(), A);
    // a copy of `int>>` (it cuts the template-argument-list open)
    let i = find(pre, "int>>");
    run("ce-copy-int-gg", f, vec![rep_in(0, q - 2, q + 3, vec![l("int w = sizeof("), cp(0, i, g + 2), l(" 1)")])], bi.clone(), A);
    // the copy carries an identity copy of the second `>` (a copy of a copy): refused
    run("ce-one-copy-inner-id", f, vec![rep_in(0, q, q + 1, vec![cp(0, g, g + 2)]), cp_from(0, g + 1, g + 2, 0)], bi.clone(), A);
    // `>>=` and `>=` split by Kiln in the source, copied into an expression
    let pre = "template <class T> constexpr int t = 0;\nbool b = t<int>>=0;\nint v = 8;\nvoid f() { v Q 1; }\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let g = find(pre, ">>=");
    let q = find(pre, "Q");
    let ai = vec![ins(g + 1, Side::After, (g, g + 1), "/*INS*/")];
    run("ce-sra-root", f, vec![], ai.clone(), A);
    run("ce-sra-edit-only", f, vec![rep_in(0, q, q + 1, vec![cp(0, g, g + 3)])], vec![], A);
    run("ce-sra-one-copy", f, vec![rep_in(0, q, q + 1, vec![cp(0, g, g + 3)])], ai.clone(), A);
    let pre = "template <class T> int t = 0;\nvoid f() { t<int>=1; }\nbool c = 2 Q 1;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let g = find(pre, ">=");
    let q = find(pre, "Q");
    let ai = vec![ins(g + 1, Side::After, (g, g + 1), "/*INS*/")];
    run("ce-ge-root", f, vec![], ai.clone(), A);
    run("ce-ge-edit-only", f, vec![rep_in(0, q, q + 1, vec![cp(0, g, g + 2)])], vec![], A);
    run("ce-ge-one-copy", f, vec![rep_in(0, q, q + 1, vec![cp(0, g, g + 2)])], ai.clone(), A);
    // inside an insertion's own text (a nested level): I2's text holds the copy
    let pre = "template <class T> struct A {};\nA<A<int>> x;\n  int z;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let g = find(pre, ">>");
    let z = find(pre, "int z");
    let i1 = ins(g + 1, Side::Before, (g + 1, g + 2), "/*INS*/");
    let i2 = ins_in(0, z, Side::Before, 0, (z, z + 3), vec![l("int w = 8 "), cp(0, g, g + 2), l(" 1;")]);
    run("ce-in-insertion", f, vec![], vec![i1.clone(), i2], A);
    let i2 = ins_in(0, z, Side::Before, 0, (z, z + 3), vec![l("int w = 8 >"), cp(0, g + 1, g + 2), l(" 1;")]);
    run("ce-in-insertion-lit", f, vec![], vec![i1.clone(), i2], A);
    let i2 = ins_in(0, z, Side::Before, 0, (z, z + 3), vec![cp(0, g + 1, g + 2), l(" int w;")]);
    run("ce-in-insertion-indent", f, vec![], vec![i1.clone(), i2], A);
}

/// Q1 / context: one contiguous source text, but the edit changes what is
/// left of it, so the post-image lexes a `>>` the source does not have.
#[test]
fn zzg_left_context() {
    let pre = "struct S { int* operator->(); bool operator>(int); bool operator>>(int); };\ntemplate <auto F> struct X {};\nX<&S::operator->> x;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let m = find(pre, "->>");
    let bi = vec![ins(m + 2, Side::Before, (m + 2, m + 3), "/*INS*/")];
    run("lc-arrow-root", f, vec![], bi.clone(), A);
    run("lc-arrow-edit-only", f, vec![rep_in(0, m, m + 1, vec![])], vec![], A);
    run("lc-arrow-del", f, vec![rep_in(0, m, m + 1, vec![])], bi.clone(), A);
    run("lc-arrow-del-copy", f, vec![rep_in(0, m, m + 1, vec![]), cp_from(0, m - 13, m + 4, 0)], bi.clone(), A);
    // digraph `:>` then `>`: a[0] > 1; the edit rewrites `<:0:` as `[0]`
    let pre = "int a[1] = {4};\nbool b = a<:0:>>1;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let m = find(pre, ":>>");
    let s = find(pre, "<:");
    let bi = vec![ins(m + 2, Side::Before, (m + 2, m + 3), "/*INS*/")];
    run("lc-digraph-root", f, vec![], bi.clone(), A);
    run("lc-digraph-edit-only", f, vec![rep_in(0, s, m + 1, lit("[0]"))], vec![], A);
    run("lc-digraph-edit", f, vec![rep_in(0, s, m + 1, lit("[0]"))], bi.clone(), A);
    // `>>` + `>` (`>>>`) with the first `>` replaced by ` >`
    let pre = "template <class T> struct A {};\nA<A<A<int>>> x;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let g = find(pre, ">>>");
    let bi = vec![ins(g + 2, Side::Before, (g + 2, g + 3), "/*INS*/")];
    run("lc-ggg-root", f, vec![], bi.clone(), A);
    run("lc-ggg-edit", f, vec![rep_in(0, g, g + 1, lit(" >"))], bi.clone(), A);
}

/// Q1: punctuators formed across pieces in the ways the 40 do not cover.
#[test]
fn zzg_formed_across_pieces() {
    // a splice inside the punctuator, from the source (Kiln's split): accepted
    let pre = "template <class T> struct A {};\nA<A<int>\\\n> x;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let g = find(pre, ">\\");
    let line = find(pre, "A<A<");
    let end = pre.len() as u64;
    for (tag, at) in [("bs", g + 1), ("after", g + 3)] {
        let bi = vec![ins(at, Side::Before, (g + 3, g + 4), "/*INS*/")];
        let ai = vec![ins(at, Side::After, (g, g + 1), "/*INS*/")];
        run(&format!("sp-{tag}-before-root"), f, vec![], bi.clone(), A);
        run(&format!("sp-{tag}-before-copy"), f, nest(0, &[(line, end)]), bi.clone(), A);
        run(&format!("sp-{tag}-before-copy-gg"), f, nest(0, &[(g, g + 4)]), bi.clone(), A);
        run(&format!("sp-{tag}-after-root"), f, vec![], ai.clone(), A);
        run(&format!("sp-{tag}-after-copy"), f, nest(0, &[(line, end)]), ai.clone(), A);
    }
    // the same with a trigraph splice `??/` (on: a splice; off: three tokens)
    let pre = "template <class T> struct A {};\nA<A<int>??/\n> x;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let g = find(pre, ">??/");
    let line = find(pre, "A<A<");
    let end = pre.len() as u64;
    for (tag, at) in [("tg", g + 1), ("tg-after", g + 5)] {
        let bi = vec![ins(at, Side::Before, (g + 5, g + 6), "/*INS*/")];
        run(&format!("sp-{tag}-before-root"), f, vec![], bi.clone(), A);
        run(&format!("sp-{tag}-before-copy"), f, nest(0, &[(line, end)]), bi.clone(), A);
    }
    // formed: a literal `>\⏎` / `>??/⏎` and a copy of a `>`; a copy of a
    // source's `>\⏎` and a copy of a `>`
    let pre = "bool c = 3 > 2;\nbool d = 3 >\\\n 2;\nint v = 8 Q 1;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let gt = find(pre, "> 2");
    let g2 = find(pre, ">\\");
    let q = find(pre, "Q");
    let bi = vec![ins(gt, Side::Before, (gt, gt + 1), "/*INS*/")];
    run("fp-lit-splice", f, vec![rep_in(0, q, q + 1, vec![l(">\\\n"), cp(0, gt, gt + 1)])], bi.clone(), A);
    run("fp-lit-trisplice", f, vec![rep_in(0, q, q + 1, vec![l(">??/\n"), cp(0, gt, gt + 1)])], bi.clone(), A);
    run("fp-copy-splice", f, vec![rep_in(0, q, q + 1, vec![cp(0, g2, g2 + 3), cp(0, gt, gt + 1)])], bi.clone(), A);
    // digraphs and <=> formed with the run at the join
    let pre = "bool c = 3 > 2;\nint v = 8 Q 1;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let gt = find(pre, ">");
    let q = find(pre, "Q");
    let bi = vec![ins(gt, Side::Before, (gt, gt + 1), "/*INS*/")];
    for (tag, s) in [("spaceship", "<="), ("pct", "%"), ("colon", ":"), ("arrow", "-"), ("gg-tri", "??"), ("le", "<"), ("ge3", ">>")] {
        run(&format!("fp-{tag}"), f, vec![rep_in(0, q, q + 1, vec![l(s), cp(0, gt, gt + 1)])], bi.clone(), A);
    }
    // `after` bound to a `<`: `<:` formed; `<::` (the [lex.pptoken] rule)
    let pre = "namespace n { struct x {}; }\ntemplate <class T> struct B {};\nbool c = 3 < 2;\nB Q y;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let lt = find(pre, "<");
    let lt = find(&pre[lt as usize + 1..], "<") + lt + 1; // the template's `<` is first; take `3 < 2`
    let lt = if &pre[lt as usize..lt as usize + 3] == "< 2" { lt } else { find(pre, "< 2") };
    let q = find(pre, "Q");
    let ai = vec![ins(lt + 1, Side::After, (lt, lt + 1), "/*INS*/")];
    run("fp-lt-colon", f, vec![rep_in(0, q, q + 1, vec![cp(0, lt, lt + 1), l(":n::x>")])], ai.clone(), A);
    run("fp-lt-coloncolon", f, vec![rep_in(0, q, q + 1, vec![cp(0, lt, lt + 1), l("::n::x>")])], ai.clone(), A);
    run("fp-lt-coloncolon-none", f, vec![rep_in(0, q, q + 1, vec![cp(0, lt, lt + 1), l("::n::x>")])], vec![], A);
    run("fp-lt-colon3", f, vec![rep_in(0, q, q + 1, vec![cp(0, lt, lt + 1), l(":::n::x>")])], ai.clone(), A);
    run("fp-lt-colon-gt", f, vec![rep_in(0, q, q + 1, vec![cp(0, lt, lt + 1), l("::>")])], ai.clone(), A);
}

/// Q1: an identity copy with an edit inside it, at a real Kiln split.
#[test]
fn zzg_identity_with_edit() {
    let pre = "template <class T> struct A {};\nA<A<int>> x;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let g = find(pre, ">>");
    let line = find(pre, "A<A<");
    let end = pre.len() as u64;
    let int = find(pre, "int>");
    let x = find(pre, "x;");
    let bi = vec![ins(g + 1, Side::Before, (g + 1, g + 2), "/*INS*/")];
    let ren = || rep_in(0, int, int + 3, lit("long"));
    run("ie-rename-root", f, vec![ren()], bi.clone(), A);
    run("ie-rename-copy", f, vec![ren(), cp_from(0, line, end, 0)], bi.clone(), A);
    run("ie-rename-x-copy", f, vec![rep_in(0, x, x + 1, lit("y")), cp_from(0, line, end, 0)], bi.clone(), A);
    run("ie-del-int-copy", f, vec![rep_in(0, int, int + 3, vec![]), cp_from(0, line, end, 0)], bi.clone(), A);
    run("ie-lit-gt-root", f, vec![rep_in(0, g + 1, g + 2, lit(">"))], bi.clone(), A);
    run("ie-lit-gt-copy", f, vec![rep_in(0, g + 1, g + 2, lit(">")), cp_from(0, line, end, 0)], bi.clone(), A);
    run("ie-inner-id-first-root", f, vec![cp_from(0, g, g + 1, 0)], bi.clone(), A);
    run("ie-inner-id-first-copy", f, vec![cp_from(0, g, g + 1, 0), cp_from(0, line, end, 0)], bi.clone(), A);
    run("ie-inner-id-second-copy", f, vec![cp_from(0, g + 1, g + 2, 0), cp_from(0, line, end, 0)], bi.clone(), A);
    // Q2: the named exception, its edges
    run("ie-edge-end-at-split", f, vec![cp_from(0, line, g + 1, 0)], bi.clone(), A);
    run("ie-edge-start-at-split", f, vec![cp_from(0, g + 1, end, 0)], bi.clone(), A);
    run("ie-two-at-split", f, vec![rep_in(0, g, g + 2, vec![cp(0, g, g + 1), cp(0, g + 1, g + 2)])], bi.clone(), A);
    // an inner template-id node as a script would copy it: `A<int>` ends at the split
    let inner = find(pre, "A<int>");
    run("ie-wrap-inner", f, vec![rep_in(0, inner, g + 1, vec![l("::"), cp(0, inner, g + 1)])], bi.clone(), A);
    run("ie-wrap-inner-none", f, vec![rep_in(0, inner, g + 1, vec![l("::"), cp(0, inner, g + 1)])], vec![], A);
}

/// Q3: line-end readings, CRLF and lone CR, at the end of the file too.
#[test]
fn zzg_crlf() {
    for (tag, eol) in [("lf", "\n"), ("crlf", "\r\n")] {
        let pre = format!("#define X 1{eol}int a = X;{eol}");
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let one = find(&pre, "1");
        let le = one + 1;
        let nb = find(&pre, "int a");
        let mut ats = vec![("eol", le), ("bol", nb)];
        if eol.len() == 2 {
            ats.push(("mid", le + 1));
        }
        for (w, at) in ats {
            let ai = vec![ins(at, Side::After, (one, one + 1), "int s = 0;")];
            let bi = vec![ins(at, Side::Before, (nb, nb + 3), "int s = 0;")];
            run(&format!("cr-{tag}-dir-after-{w}"), f, vec![], ai.clone(), A);
            run(&format!("cr-{tag}-dir-after-{w}-copy"), f, nest(0, &[(0, pre.len() as u64)]), ai.clone(), A);
            run(&format!("cr-{tag}-dir-before-{w}"), f, vec![], bi.clone(), A);
            run(&format!("cr-{tag}-dir-before-{w}-copy"), f, nest(0, &[(0, pre.len() as u64)]), bi.clone(), A);
        }
        // EOF: the last line ends in a line ending; after `;` at its end, in it, at EOF
        let pre = format!("int a = 1;{eol}");
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let semi = find(&pre, ";");
        let mut ats = vec![("eol", semi + 1), ("eof", pre.len() as u64)];
        if eol.len() == 2 {
            ats.push(("mid", semi + 2));
        }
        for (w, at) in ats {
            let ai = vec![ins(at, Side::After, (semi, semi + 1), "int s = 0;")];
            run(&format!("cr-{tag}-eof-after-{w}"), f, vec![], ai.clone(), A);
            run(&format!("cr-{tag}-eof-after-{w}-copy"), f, nest(0, &[(0, pre.len() as u64)]), ai.clone(), A);
        }
        // a directive as the last line, ending in a line ending
        let pre = format!("int a = 1;{eol}#define X 1{eol}");
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let one = find(&pre, &format!("1{eol}"));
        let ai = vec![ins(pre.len() as u64, Side::After, (one, one + 1), "int s = 0;")];
        run(&format!("cr-{tag}-eofdir-after-eof"), f, vec![], ai.clone(), A);
        let ai = vec![ins(one + 1, Side::After, (one, one + 1), "int s = 0;")];
        run(&format!("cr-{tag}-eofdir-after-eol"), f, vec![], ai.clone(), A);
        // no line ending at EOF after a CRLF/LF line
        let pre = format!("int a = 1;{eol}int b = 2;");
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let semi = pre.len() as u64 - 1;
        let ai = vec![ins(semi + 1, Side::After, (semi, semi + 1), "int s = 0;")];
        run(&format!("cr-{tag}-noeol-after"), f, vec![], ai.clone(), A);
        // a // comment at the line end, after `;` past the comment
        let pre = format!("int a = 1; // c{eol}int b;{eol}");
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let semi = find(&pre, ";");
        let ce = find(&pre, "// c") + 4;
        run(&format!("cr-{tag}-lc-after-eol"), f, vec![], vec![ins(ce, Side::After, (semi, semi + 1), "int s = 0;")], A);
        if eol.len() == 2 {
            run(&format!("cr-{tag}-lc-after-mid"), f, vec![], vec![ins(ce + 1, Side::After, (semi, semi + 1), "int s = 0;")], A);
        }
        // a splice with CRLF inside a #define, before the next line
        let pre = format!("#define M 1 + \\{eol}  2{eol}int y = M;{eol}");
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let two = find(&pre, "2");
        let iy = find(&pre, "int y");
        run(&format!("cr-{tag}-splice-dir-after-eol"), f, vec![], vec![ins(two + 1, Side::After, (two, two + 1), "int s = 0;")], A);
        run(&format!("cr-{tag}-splice-dir-before-eol"), f, vec![], vec![ins(two + 1, Side::Before, (iy, iy + 3), "int s = 0;")], A);
        run(&format!("cr-{tag}-splice-dir-before-bol"), f, vec![], vec![ins(iy, Side::Before, (iy, iy + 3), "int s = 0;")], A);
    }
    // lone CR line endings
    let pre = "#define X 1\rint a = X;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let nb = find(pre, "int a");
    run("cr-lone-dir-before", f, vec![], vec![ins(nb, Side::Before, (nb, nb + 3), "int s = 0;")], A);
    let pre = "int a = 1;\rint b = 2;\r";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let nb = find(pre, "int b");
    run("cr-lone-before-bol", f, vec![], vec![ins(nb, Side::Before, (nb, nb + 3), "int s = 0;")], A);
    run("cr-lone-after-eol", f, vec![], vec![ins(nb - 1, Side::After, (nb - 2, nb - 1), "int s = 0;")], A);
    run("cr-lone-after-eof", f, vec![], vec![ins(pre.len() as u64, Side::After, (pre.len() as u64 - 2, pre.len() as u64 - 1), "int s = 0;")], A);
    let pre = "int a = 1; // c\rint b;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let nb = find(pre, "int b");
    run("cr-lone-lc-before", f, vec![], vec![ins(nb, Side::Before, (nb, nb + 3), "int s = 0;")], A);
    let semi = find(pre, ";");
    run("cr-lone-lc-after", f, vec![], vec![ins(nb - 1, Side::After, (semi, semi + 1), "int s = 0;")], A);
    run("cr-lone-lc-after-bol", f, vec![], vec![ins(nb, Side::After, (semi, semi + 1), "int s = 0;")], A);
}

/// Shapes that tell the J mutants from the base.
#[test]
fn zzg_j_shapes() {
    // J1: a `>>=` with the literal `=` away from the cut (copy of a split `>>`, then `=`)
    let pre = "template <class T> struct A {};\nA<A<int>> x;\nint v = 8;\nvoid f() { v Q 1; }\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let g = find(pre, ">>");
    let q = find(pre, "Q");
    let bi = vec![ins(g + 1, Side::Before, (g + 1, g + 2), "/*INS*/")];
    run("j1-copy-gg-lit-eq", f, vec![rep_in(0, q, q + 1, vec![cp(0, g, g + 2), l("=")])], bi.clone(), A);
    // J1: a deletion that forms `>>=` from `> 0 >=`, the run in the `>=` part
    let pre = "int v = 8;\nvoid f() { v > 0 >= 1; }\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let g2 = find(pre, ">=");
    let g1 = find(pre, "> 0");
    run("j1-del-join-root-only", f, vec![], vec![ins(g2 + 1, Side::After, (g2, g2 + 1), "/*INS*/")], A);
    run("j1-del-join", f, vec![rep_in(0, g1 + 1, g2, vec![])], vec![ins(g2 + 1, Side::After, (g2, g2 + 1), "/*INS*/")], A);
    // J3: an identity copy of the second `>` of a source `>>=`, the run after it
    let pre = "int v = 8;\nvoid f() { v >>= 1; }\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let g = find(pre, ">>=");
    let ai = vec![ins(g + 2, Side::After, (g + 1, g + 2), "/*INS*/")];
    run("j3-root", f, vec![], ai.clone(), A);
    run("j3-inner-id", f, vec![cp_from(0, g + 1, g + 2, 0)], ai.clone(), A);
    // J3: a `>` copied from another file at the same offset forms `>>=`
    let f1 = "template <class T> int t = 0;\nvoid f() { t<int> = 1; }\n";
    let g = find(f1, "> =");
    let f2 = format!("{}>\n", " ".repeat(g as usize + 1));
    let files: &[(&[u8], &[u8])] = &[(A, f1.as_bytes()), (b"/src/b.h", f2.as_bytes())];
    let bi = vec![ins(g + 2, Side::Before, (g + 2, g + 3), "/*INS*/")];
    run("j3-two-files", files, vec![rep_in(0, g + 1, g + 2, vec![cp(1, g + 1, g + 2)])], bi.clone(), A);
    let ai = vec![ins(g + 1, Side::After, (g, g + 1), "/*INS*/")];
    run("j3-two-files-after", files, vec![rep_in(0, g + 1, g + 2, vec![cp(1, g + 1, g + 2)])], ai, A);
    run("j3-two-files-none", files, vec![rep_in(0, g + 1, g + 2, vec![cp(1, g + 1, g + 2)])], vec![], A);
    // J3: an identity copy that ends at a real Kiln split, the next text() at the next offset
    let pre = "template <class T> struct A {};\nA<A<int>> x;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let g = find(pre, ">>");
    let ai = vec![ins(g + 1, Side::After, (g, g + 1), "/*INS*/")];
    run("j3-id-end-at-split", f, vec![cp_from(0, g, g + 1, 0)], ai.clone(), A);
    let a = find(pre, "A<int>");
    run("j3-id-inner-end-at-split", f, vec![cp_from(0, a, g + 1, 0)], ai, A);
    // J3: the same, with an insertion inside the copy so the copy's text is tracked too
    let int = find(pre, "int>");
    let ai2 = vec![ins(int, Side::Before, (int, int + 3), "/*I2*/"), ins(g + 1, Side::After, (g, g + 1), "/*INS*/")];
    run("j3-id-tracked-root", f, vec![], ai2.clone(), A);
    run("j3-id-tracked-end-at-split", f, vec![cp_from(0, a, g + 1, 0)], ai2, A);
    // J4: two edits around a real Kiln split in one text, the run at the split
    let pre = "template <class T> struct A {};\nA<A<int>> x;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let g = find(pre, ">>");
    let int = find(pre, "int>");
    let x = find(pre, "x;");
    let line = find(pre, "A<A<");
    let bi = vec![ins(g + 1, Side::Before, (g + 1, g + 2), "/*INS*/")];
    let eds = || vec![rep_in(0, int, int + 3, lit("long")), rep_in(0, x, x + 1, lit("y"))];
    run("j4-two-renames-root", f, eds(), bi.clone(), A);
    let mut e = eds();
    e.push(cp_from(0, line, pre.len() as u64, 0));
    run("j4-two-renames-copy", f, e, bi.clone(), A);
}
