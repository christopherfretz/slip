//! WP-174 FR4 re-check (review e): hand probes. Prints each image and writes
//! it to `$ZZ174E_OUT/<case>.cc` for clang.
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
            if let Some(dir) = std::env::var_os("ZZ174E_OUT") {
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

/// Meeting runs whose claims' order differs from the order the copies
/// place them in: an exchange, and a duplicated token.
#[test]
fn zze_exchange_and_duplicate() {
    // Exchange `M -` -> `- M`: B before M, A after `-`.
    let pre = "int v = M -;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let inss = vec![
        ins_in(0, 8, Side::Before, 0, (8, 9), lit("#define M 1")),
        ins_in(0, 11, Side::After, 0, (10, 11), lit("#undef M")),
    ];
    for (name, pieces) in [
        ("xchg-space", vec![cp(0, 10, 11), Piece::Literal(b" ".to_vec()), cp(0, 8, 9)]),
        ("xchg-adjacent", vec![cp(0, 10, 11), cp(0, 8, 9)]),
    ] {
        run(name, f, vec![rep_in(0, 8, 11, pieces)], inss.clone(), A);
    }
    // Plain order only.
    let inss2 = vec![
        ins_in(0, 8, Side::Before, 0, (8, 9), lit("int before_M;")),
        ins_in(0, 11, Side::After, 0, (10, 11), lit("int after_minus;")),
    ];
    run("xchg-order", f, vec![rep_in(0, 8, 11, vec![cp(0, 10, 11), Piece::Literal(b" ".to_vec()), cp(0, 8, 9)])], inss2.clone(), A);
    // Each copy alone, for reference.
    run("xchg-ref-minus", f, vec![rep_in(0, 8, 11, vec![cp(0, 10, 11)])], vec![inss2[1].clone()], A);
    run("xchg-ref-M", f, vec![rep_in(0, 8, 11, vec![cp(0, 8, 9)])], vec![inss2[0].clone()], A);

    // Duplicate: `Z` -> `G G`.
    let pre = "int x = G 0;\nint y = Z 0;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let z = find(pre, "Z");
    let inss = vec![
        ins_in(0, 8, Side::Before, 0, (8, 9), lit("#define G 1 +")),
        ins_in(0, 9, Side::After, 0, (8, 9), lit("#undef G")),
    ];
    run("dup-root", f, vec![], inss.clone(), A);
    run("dup-space", f, vec![rep_in(0, z, z + 1, vec![cp(0, 8, 9), Piece::Literal(b" ".to_vec()), cp(0, 8, 9)])], inss.clone(), A);
}

/// Runs that meet across a splice or a `/**/` (root and copies).
#[test]
fn zze_meet_across_splice_and_comment() {
    for (name, pre) in [("splice", "int x = 1;\\\nint y = 2;\n"), ("blockc", "int x = 1;/**/int y = 2;\n"), ("blockc-sp", "int x = 1; /**/ int y = 2;\n")] {
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let semi = find(pre, ";");
        let y = find(pre, "int y");
        let inss = vec![
            ins_in(0, semi + 1, Side::After, 0, (semi, semi + 1), lit("#define G 1")),
            ins_in(0, y, Side::Before, 0, (y, y + 3), lit("int g = G;")),
        ];
        let n = pre.len() as u64 - 1;
        run(&format!("meet-{name}-root"), f, vec![], inss.clone(), A);
        run(&format!("meet-{name}-c1"), f, nest(0, &[(0, semi + 1)]), inss.clone(), A);
        run(&format!("meet-{name}-c2"), f, nest(0, &[(y, n)]), inss.clone(), A);
        run(&format!("meet-{name}-c12"), f, nest(0, &[(0, semi + 1), (y, n)]), inss.clone(), A);
        run(&format!("meet-{name}-outer"), f, nest(0, &[(0, n), (0, semi + 1), (y, n)]), inss.clone(), A);
        // Copies whose edge is within the white space between.
        run(&format!("meet-{name}-c1b"), f, nest(0, &[(0, y)]), inss.clone(), A);
        run(&format!("meet-{name}-c2b"), f, nest(0, &[(semi + 1, n)]), inss.clone(), A);
    }
}

/// Two copies of two files meeting at one edge, each carrying its file's
/// insertion; and a copy of a header next to the includer's own run.
#[test]
fn zze_two_files_edge() {
    let h1 = "int p = 1;\n";
    let h2 = "int q = 2;\n";
    let main = "AB\n";
    let f: &[(&[u8], &[u8])] = &[(b"/src/h1.h", h1.as_bytes()), (b"/src/h2.h", h2.as_bytes()), (b"/src/main.cc", main.as_bytes())];
    let inss = vec![
        ins_in(0, 10, Side::After, 0, (9, 10), lit("int after_p;")),
        ins_in(1, 0, Side::Before, 0, (0, 3), lit("int before_q;")),
    ];
    run("twofiles-edge", f, vec![rep_in(2, 0, 2, vec![cp(0, 0, 10), Piece::Literal(b" ".to_vec()), cp(1, 0, 10)])], inss.clone(), b"/src/main.cc");
    run("twofiles-edge-nl", f, vec![rep_in(2, 0, 2, vec![cp(0, 0, 10), Piece::Literal(b"\n".to_vec()), cp(1, 0, 10)])], inss.clone(), b"/src/main.cc");
    // Migration-like: a header's wrap insertion carried into an includer
    // next to the includer's own using-directive insertion.
    let h = "namespace legacy {\nint f();\n}\n";
    let m = "X\nint g = acme::f();\n";
    let f: &[(&[u8], &[u8])] = &[(b"/src/h.h", h.as_bytes()), (b"/src/m.cc", m.as_bytes())];
    let n = h.len() as u64;
    let inss = vec![
        ins_in(0, n - 1, Side::After, 0, (n - 2, n - 1), lit("namespace acme = legacy;")),
        ins_in(1, 2, Side::Before, 0, (2, 5), lit("using namespace acme;")),
    ];
    run("twofiles-header-includer", f, vec![rep_in(1, 0, 1, vec![cp(0, 0, n - 1)])], inss, b"/src/m.cc");
}

/// Directive and module line starts after a run.
#[test]
fn zze_line_starts() {
    let cases: &[(&str, &str, &str)] = &[
        // (name, pre, needle of the bound token; the insertion is `before` it, after code)
        ("export-splice-import", "int a; export \\\nimport x;\n", "export"),
        ("export-alone", "int a; export int f();\n", "export"),
        ("export-brace", "int a; export { int f(); }\n", "export"),
        ("int-module", "int a; int module;\n", "int module"),
        ("module-assign", "int module; int b; module = 1;\n", "module ="),
        ("module-semi", "int module; int f() { return module; }\n", "module;"),
        ("module-dot", "struct S { int x; } module; int f() { return module.x; }\n", "module.x"),
        ("pragma-hash", "int a; _Pragma(\"message(\\\"# x\\\")\") int b;\n", "_Pragma"),
        ("string-digraph", "int a; const char* s = \"%:x\";\n", "\"%:"),
        ("comment-then-hash", "#define IGN(...) 0\nint v = IGN(a /* c */ # b);\n", "/* c"),
        ("lcomment-hash", "#define IGN(...) 0\nint v = IGN(a /* c\n */ # b);\n", "/* c"),
        ("import-ident", "int import; int f() { return import; }\n", "import;"),
        ("import-ident-x", "int import, x; int f() { return import\n, x; }\n", "import\n"),
    ];
    for &(name, pre, needle) in cases {
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let t = find(pre, needle);
        // bound token: the first token at or after t that is not a comment
        let mut tok = t;
        if pre[t as usize..].starts_with("/*") {
            tok = t + pre[t as usize..].find("*/").unwrap() as u64 + 2;
            while pre.as_bytes()[tok as usize] == b' ' || pre.as_bytes()[tok as usize] == b'\n' {
                tok += 1;
            }
        }
        let inss = vec![ins_in(0, t, Side::Before, 0, (tok, tok + 1), lit("int s = 0;"))];
        run(&format!("ls-{name}"), f, vec![], inss.clone(), A);
    }
}

/// The §4.2 gap rule's edges: multi-character punctuators cut by a bound
/// token range, digraphs, UCNs, raw string delimiters, header names.
#[test]
fn zze_gap_edges() {
    let cases: &[(&str, &str, &str, u64, Side, u64)] = &[
        // (name, pre, needle of token start, token len, side, at relative to the needle)
        ("shift-after-first", "int v = 8 >> 1;\n", ">>", 1, Side::After, 1),
        ("shift-before-second", "int v = 8 >> 1;\n", ">> 1", 1, Side::Before, 1),
        ("le-after-first", "bool v = 1 <= 2;\n", "<=", 1, Side::After, 1),
        ("spaceship", "auto v = 1 <=> 2;\n", "<=>", 2, Side::After, 2),
        ("arrowstar", "struct S { int m; }; int S::*pm = &S::m; S s; S* ps = &s; int v = ps->*pm;\n", "->*", 2, Side::After, 2),
        ("ellipsis", "void f(int, ...);\n", "...", 1, Side::After, 1),
        ("digraph-cut", "int v[] = <% 1 %>;\n", "<%", 1, Side::After, 1),
        ("template-gg", "template <class T> struct A {}; A<A<int>> x;\n", ">> x", 1, Side::After, 1),
        ("ucn-inside", "int caf\\u00e9 = 1; int w = caf\\u00e9;\n", "\\u00e9 = 1", 1, Side::After, 1),
        ("utf8-ident", "int caf\u{e9} = 1;\n", "caf", 3, Side::After, 3),
        ("raw-delim", "const char* r = R\"xy( a )xy\";\n", "y( a", 1, Side::Before, 0),
    ];
    for &(name, pre, needle, len, side, rel) in cases {
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let t = find(pre, needle);
        let inss = vec![ins_in(0, t + rel, side, 0, (t, t + len), lit("/*INS*/"))];
        run(&format!("gap-{name}"), f, vec![], inss.clone(), A);
    }
    // offset inside a UCN identifier, bound to the next token.
    let pre = "int caf\\u00e9 = 1;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let eq = find(pre, "=");
    for at in [find(pre, "\\u"), find(pre, "u00"), find(pre, "e9")] {
        run(&format!("gap-ucn-at{at}"), f, vec![], vec![ins_in(0, at, Side::Before, 0, (eq, eq + 1), lit("/*INS*/"))], A);
    }
    // header name with a space, offset inside, in #include and __has_include.
    for (name, pre) in [("hdr-include", "#include <a b.h>\nint z;\n"), ("hdr-has", "#if __has_include(<a b.h>)\n#endif\nint z;\n")] {
        let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
        let at = find(pre, " b.h");
        let b = at + 1;
        run(&format!("gap-{name}"), f, vec![], vec![ins_in(0, at, Side::Before, 0, (b, b + 1), lit("/*INS*/"))], A);
    }
    // a token produced by `##`: bound to an argument of a pasting macro.
    let pre = "#define CAT(a, b) a ## b\nint xy = 1; int v = CAT(x, y);\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let y = find(pre, "y);");
    run("gap-paste-arg", f, vec![], vec![ins_in(0, y, Side::Before, 0, (y, y + 1), lit("+ 0 +"))], A);
}

/// A copy that carries an insertion into a directive line: the run's line
/// breaks end the directive.
#[test]
fn zze_copy_into_directive() {
    let pre = "int x = 1;\n#define M int y = 2;\nM\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let iy = find(pre, "int y");
    let end = find(pre, "2;") + 2;
    let inss = vec![ins_in(0, 0, Side::Before, 0, (0, 3), lit("int g = 0;"))];
    run("dir-root", f, vec![], inss.clone(), A);
    run("dir-copy", f, vec![rep_in(0, iy, end, vec![cp(0, 0, 10)])], inss.clone(), A);
    // after side, the copy ends the directive's text
    let inss = vec![ins_in(0, 10, Side::After, 0, (9, 10), lit("int g = 0;"))];
    run("dir-copy-after", f, vec![rep_in(0, iy, end, vec![cp(0, 0, 10)])], inss.clone(), A);
    // A copy into a line comment's text cannot be made (edits are not in
    // comments), but a replacement's own literal could open one.
    let pre = "int x = 1;\nint y = 2;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let iy = find(pre, "int y");
    let inss = vec![ins_in(0, 0, Side::Before, 0, (0, 3), lit("int g = 0;"))];
    run("lit-comment-copy", f, vec![rep_in(0, iy, iy + 10, vec![Piece::Literal(b"int y = 2; // was: ".to_vec()), cp(0, 0, 10)])], inss, A);
}

/// F7: a copy edge inside a line comment's trailing blanks (after side).
#[test]
fn zze_f7_line_comment_trailing_blanks() {
    let pre = "int a; // c  \nint b;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let nl = find(pre, "\n");
    let inss = vec![ins_in(0, nl, Side::After, 0, (5, 6), lit("int g = 1;"))];
    run("f7-root", f, vec![], inss.clone(), A);
    run("f7-copy-12", f, nest(0, &[(0, nl - 1)]), inss.clone(), A);
    run("f7-copy-11", f, nest(0, &[(0, nl - 2)]), inss.clone(), A);
    let pre = "int a; // c \\  \nint b;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let nl = find(pre, "\n");
    let inss = vec![ins_in(0, nl, Side::After, 0, (5, 6), lit("int g = 1;"))];
    run("f7s-root", f, vec![], inss.clone(), A);
    run("f7s-copy", f, nest(0, &[(0, nl - 1)]), inss.clone(), A);
}

/// Refined: a copy carries an insertion into a directive, a `//` comment
/// or a string literal of the post-image.
#[test]
fn zze_copy_into_context() {
    let pre = "int x = 1;\n#define M int y = 2;\nnamespace n { M }\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let iy = find(pre, "int y");
    let end = find(pre, "2;") + 2;
    let b = vec![ins_in(0, 0, Side::Before, 0, (0, 3), lit("static_assert(1);"))];
    run("ctx-dir-before", f, vec![rep_in(0, iy, end, vec![cp(0, 0, 10)])], b.clone(), A);
    let a = vec![ins_in(0, 10, Side::After, 0, (9, 10), lit("int q = 0;"))];
    run("ctx-dir-after", f, vec![rep_in(0, iy, end, vec![cp(0, 0, 10)])], a.clone(), A);
    let pre = "int x = 1;\nint y = 2;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let iy = find(pre, "int y");
    run("ctx-line-comment", f, vec![rep_in(0, iy, iy + 10, vec![Piece::Literal(b"int y = 2; // was: ".to_vec()), cp(0, 0, 10)])], b.clone(), A);
    let pre = "int x = 1;\nconst char* s = \"old\";\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let o = find(pre, "\"old\"");
    run("ctx-string", f, vec![rep_in(0, o, o + 5, vec![Piece::Literal(b"\"".to_vec()), cp(0, 0, 10), Piece::Literal(b"\"".to_vec())])], b.clone(), A);
}

/// Survivors E3 and E5.
#[test]
fn zze_survivors() {
    let pre = "#define IGN(...) 0\nint v = IGN(a /\\\n* c */ # b);\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let a = find(pre, "a /");
    run("e3-spliced-opener", f, vec![], vec![ins_in(0, a + 1, Side::After, 0, (a, a + 1), lit("int s = 0;"))], A);
    let pre = "#define IGN(...) 0\nint v = IGN(a /* c */ # b);\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let a = find(pre, "a /");
    run("e6-after-comment-hash", f, vec![], vec![ins_in(0, a + 1, Side::After, 0, (a, a + 1), lit("int s = 0;"))], A);
    let pre = "int a;\n#define G 1\nint b = G;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let h = find(pre, "#");
    run("e5-before-hash", f, vec![], vec![ins_in(0, h, Side::Before, 0, (h, h + 1), lit("int s = 0;"))], A);
    run("e5-after-at-line-start", f, vec![], vec![ins_in(0, h, Side::After, 0, (5, 6), lit("int s = 0;"))], A);
    let pre = "int a;\n#include <cstddef>\nint b;\n";
    let f: &[(&[u8], &[u8])] = &[(A, pre.as_bytes())];
    let h = find(pre, "#");
    run("e5-after-before-include", f, vec![], vec![ins_in(0, h, Side::After, 0, (5, 6), lit("int s = 0;"))], A);
}
