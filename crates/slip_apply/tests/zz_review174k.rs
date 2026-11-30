//! WP-174 re-check k (FR10): probes (not for merge). Writes sources and images to $ZZ174K_OUT.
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
            .map(|(p, b)| FileRef {
                path: p.to_vec(),
                size: b.len() as u64,
                content: content_digest(b),
            })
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

fn ins_in(
    file: u64,
    at: u64,
    side: Side,
    rank: u32,
    tok: (u64, u64),
    pieces: Vec<Piece>,
) -> InsertEdit {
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

fn image(
    files: &[(&[u8], &[u8])],
    edits: Vec<Edit>,
    inss: Vec<InsertEdit>,
    of: &[u8],
) -> Result<Img, String> {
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

fn out(name: &str, kind: &str, b: &[u8]) {
    if let Some(dir) = std::env::var_os("ZZ174K_OUT") {
        let safe: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        std::fs::write(PathBuf::from(dir).join(format!("{safe}.{kind}.cc")), b).unwrap();
    }
}

const A: &[u8] = b"/src/a.cc";

fn pos(s: &[u8], n: &[u8]) -> u64 {
    s.windows(n.len()).position(|w| w == n).unwrap_or_else(|| {
        panic!("{:?} in {:?}", String::from_utf8_lossy(n), String::from_utf8_lossy(s))
    }) as u64
}
fn posn(s: &[u8], n: &[u8], k: usize) -> u64 {
    let mut seen = 0;
    for i in 0..=s.len() - n.len() {
        if &s[i..i + n.len()] == n {
            if seen == k {
                return i as u64;
            }
            seen += 1;
        }
    }
    panic!("{:?} #{k}", String::from_utf8_lossy(n))
}
fn after(tok: (u64, u64), text: &str) -> InsertEdit {
    ins_in(0, tok.1, Side::After, 0, tok, lit(text))
}
fn after_at(at: u64, tok: (u64, u64), text: &str) -> InsertEdit {
    ins_in(0, at, Side::After, 0, tok, lit(text))
}
fn before(at: u64, tok: (u64, u64), text: &str) -> InsertEdit {
    ins_in(0, at, Side::Before, 0, tok, lit(text))
}

fn one(name: &str, expect: &str, src: &[u8], inss: Vec<InsertEdit>) {
    let files: &[(&[u8], &[u8])] = &[(A, src)];
    out(name, "src", src);
    let where_ = inss
        .iter()
        .map(|ie| {
            let txt: Vec<u8> = ie
                .pieces
                .iter()
                .flat_map(|p| match p {
                    Piece::Literal(b) => b.clone(),
                    _ => vec![],
                })
                .collect();
            let hex: String = txt.iter().map(|b| format!("{b:02x}")).collect();
            format!(
                "{}:{}:{}:{}:{}",
                ie.at,
                ie.token.lo,
                ie.token.hi,
                if ie.side == Side::Before { "b" } else { "a" },
                hex
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    match image(files, vec![], inss, A) {
        Ok((b, _)) => {
            out(name, "img", &b);
            println!(
                "RES {name} expect={expect} got=ACCEPT at={where_} {:?}",
                String::from_utf8_lossy(&b)
            );
        }
        Err(e) => println!(
            "RES {name} expect={expect} got=REFUSE at={where_} {}",
            e.chars().take(150).collect::<String>()
        ),
    }
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

const PRE: &str = "using sz = decltype(sizeof 0);\nconstexpr int operator\"\"_s(const char*, sz) { return 1; }\nconstexpr int operator\"\"_s(const char8_t*, sz) { return 2; }\nconstexpr int operator\"\"_s(const wchar_t*, sz) { return 5; }\nconstexpr int operator\"\"_cc(char) { return 3; }\nconstexpr int operator\"\"_x(long double) { return 4; }\n#define S(...) #__VA_ARGS__\n";

/// Q1 literals from the brief.
#[test]
fn zz_k_literals() {
    // (name, literal, cuts as byte counts into the literal that must be refused)
    for (m, lit_, cuts) in [
        ("raw-udl", "R\"(x)\"_s", &[1usize, 2, 5, 6, 7][..]),
        ("raw-d-udl", "R\"d(x)d\"_s", &[1, 3, 7, 8, 9]),
        ("u8raw", "u8R\"(x)\"", &[1, 2, 3, 4]),
        ("u8raw-udl", "u8R\"(x)\"_s", &[2, 3, 8, 9]),
        ("u-splice-8raw-udl", "u\\\n8R\"(x)\"_s", &[1, 3, 4, 5, 10]),
        ("u8-splice-raw-udl", "u8\\\nR\"(x)\"_s", &[2, 4, 5, 10]),
        ("uR-splice-q", "u8R\\\n\"(x)\"_s", &[3, 5, 11]),
        ("chr-udl-multi", "'a'_cc", &[1, 3, 4, 5]),
        ("chr-esc-quote", "'\\''", &[1, 2, 3]),
        ("str-bsbs", "\"a\\\\\"", &[1, 2, 3, 4]),
        ("hexflt-udl", "0x1.p+3_x", &[1, 3, 4, 5, 6, 7, 8]),
        ("L-udl", "L\"x\"_s", &[1, 2, 4, 5]),
        ("Lraw-udl", "LR\"(x)\"_s", &[1, 2, 7, 8]),
    ] {
        let src = format!("{PRE}auto v = {lit_};\nint q = 0;\n");
        let b = src.as_bytes();
        let l = pos(b, b"auto v = ") + 9;
        let e = l + lit_.len() as u64;
        for &c in cuts {
            let c = l + c as u64;
            one(&format!("k1-{m}-cut{}", c - l), "REFUSE", b, vec![after((l, c), "/*INS*/")]);
            one(&format!("k1-{m}-bef{}", c - l), "REFUSE", b, vec![before(c, (c, e + 1), "/*INS*/")]);
        }
        one(&format!("k1-{m}-whole"), "ACCEPT", b, vec![after((l, e), "/*INS*/")]);
        one(&format!("k1-{m}-before"), "ACCEPT", b, vec![before(l, (l, e), "/*INS*/")]);
    }
    // pp-numbers that are not valid numbers: in a stringized macro argument.
    for (m, num, cuts) in [
        ("1dot2", "1..2", &[1usize, 2, 3][..]),
        ("1dote", "1.e", &[1, 2]),
        ("1dote+", "1.e+", &[1, 2, 3]),
        ("1p+3", "1p+3", &[1, 2, 3]),
        ("sep-chr", "1'a'", &[1, 2, 3]),
        ("sep-sep", "1'0'0", &[1, 2, 3, 4]),
    ] {
        let src = format!("{PRE}const char* s = S({num});\nint q = 0;\n");
        let b = src.as_bytes();
        let l = pos(b, b"S(") + 2;
        let e = l + num.len() as u64;
        for &c in cuts {
            let c = l + c as u64;
            one(&format!("k1-num-{m}-cut{}", c - l), "REFUSE", b, vec![after((l, c), "/*INS*/")]);
        }
    }
    // Digit separators next to a character literal.
    let src = format!("{PRE}int a[] = {{1'000,'a'}};\nint b[] = {{1'000+'a'}};\n");
    let b = src.as_bytes();
    let l = pos(b, b"{1'") + 1;
    one("k1-sep-then-chr-cut1", "REFUSE", b, vec![after((l, l + 1), "/*INS*/")]);
    one("k1-sep-then-chr-whole", "ACCEPT", b, vec![after((l, l + 5), "/*INS*/")]);
    let q = pos(b, b",'a'") + 1;
    one("k1-sep-then-chr-before-chr", "ACCEPT", b, vec![before(q, (q, q + 3), "/*INS*/")]);
    let l2 = pos(b, b"{1'000+") + 1;
    one("k1-sep-plus-chr-whole", "ACCEPT", b, vec![after((l2, l2 + 5), "/*INS*/")]);
    // `...`, `. ..`, `.. .`
    let src = format!("{PRE}template <class... T> constexpr int f(T... t) {{ return (0 + ... + t); }}\nint q = 0;\n");
    let b = src.as_bytes();
    let d = pos(b, b"... +");
    one("k1-ellipsis-cut1", "REFUSE", b, vec![after((d, d + 1), "/*INS*/")]);
    one("k1-ellipsis-cut2", "REFUSE", b, vec![after((d, d + 2), "/*INS*/")]);
    one("k1-ellipsis-whole", "ACCEPT", b, vec![after((d, d + 3), "/*INS*/")]);
    let src = format!("{PRE}const char* s = S(. ..);\nconst char* t = S(.. .);\n");
    let b = src.as_bytes();
    let d = pos(b, b". ..") + 2;
    one("k1-dot-dotdot-cut", "ACCEPT-STR", b, vec![after((d, d + 1), "/*INS*/")]);
    let d = pos(b, b".. .");
    one("k1-dotdot-dot-cut", "ACCEPT-STR", b, vec![after((d, d + 1), "/*INS*/")]);
    // Unterminated character literal at a line end, in a skipped group and in a directive.
    let src = b"#if 0\nit's here\n#endif\n#define Q '\nint a = 1;\n";
    let it = pos(src, b"it's");
    one("k1-unterm-skipped-after-it", "ACCEPT", src, vec![after((it, it + 2), "/*INS*/")]);
    one("k1-unterm-skipped-after-s", "REFUSE", src, vec![after((it + 3, it + 4), "/*INS*/")]);
    let qq = pos(src, b"Q '");
    one("k1-unterm-dir-after-Q", "REFUSE", src, vec![after((qq, qq + 1), "/*INS*/")]);
    let a = pos(src, b"int a");
    one("k1-unterm-dir-next-line", "ACCEPT", src, vec![before(a, (a, a + 3), "/*INS*/")]);
    // `'` alone in code: clang reads an invalid token (error), not a literal.
    let src = b"int a = 1; '\nint b = 2;\n";
    let s = pos(src, b";");
    one("k1-lone-quote-code-after-semi", "ANY", src, vec![after((s, s + 1), "/*INS*/")]);
}

/// Q1 identifiers.
#[test]
fn zz_k_identifiers() {
    for (m, id, cut) in [
        ("dollar", "a$b", 1usize),
        ("dollar-lead", "$ab", 1),
        ("dollar-tail", "ab$", 2),
        ("ucn-nonxid", "a\\u200Bb", 1),
        ("ucn-nonxid2", "a\\u200Bb", 7),
        ("N-bad", "a\\N{NOT A NAME}b", 1),
        ("N-bad2", "a\\N{NOT A NAME}b", 15),
        ("N-alias", "a\\N{NBSP}b", 1),
        ("utf8-zwsp", "a\u{200b}b", 1),
        ("utf8-zwsp2", "a\u{200b}b", 4),
    ] {
        let src = format!("int {id} = 1;\nint z = {id};\n");
        let b = src.as_bytes();
        let z = pos(b, b"z = ") + 4;
        let e = z + id.len() as u64;
        one(&format!("k2-{m}-cut"), "REFUSE", b, vec![after((z, z + cut as u64), "/*INS*/")]);
        one(&format!("k2-{m}-whole"), "ACCEPT", b, vec![after((z, e), "/*INS*/")]);
    }
    // A UCN that names a space, written as an alias clang does not accept.
    let src = b"int q;\n\\N{NBSP}#define X 1\nint a = X;\n";
    let one_ = pos(src, b"1\n");
    one("k2-N-alias-lead-afterone", "ANY", src, vec![after((one_, one_ + 1), "int b = 2;")]);
}

/// Q1 white space.
#[test]
fn zz_k_white_space() {
    for (m, l) in [
        ("nel", "\u{85}".as_bytes()),
        ("feff-mid", "\u{feff}".as_bytes()),
        ("zwsp", "\u{200b}".as_bytes()),
        ("invalid-ff", &b"\xff"[..]),
        ("invalid-c2", b"\xc2"),
        ("overlong-nbsp", b"\xe0\x82\xa0"),
        ("overlong-sp", b"\xc0\xa0"),
        ("nbsp-ucn-tri", b"??/u00A0"),
        ("nbsp-U-splice", b"\\U0000\\\n00A0"),
        ("N-splice", b"\\N{NO-BREAK\\\n SPACE}"),
        ("u-brace-zeros", b"\\u{00000a0}"),
    ] {
        let src = cat(&[b"int q;\n", l, b"#define X 1\nint a = X;\n"]);
        let one_ = pos(&src, b"1\n");
        one(&format!("k3-lead-{m}-afterone"), "ANY", &src, vec![after((one_, one_ + 1), "int b = 2;")]);
        let src = cat(&[b"int q;\nint a = 1", l, b"+ 2;\n"]);
        let o = pos(&src, b"= 1") + 2;
        one(&format!("k3-mid-{m}-after1"), "ANY", &src, vec![after((o, o + 1), "/*INS*/")]);
    }
    // Unicode white space before a directive in a skipped group: clang lexes raw
    // there and reads no directive.
    for (m, l) in [("nbsp", "\u{a0}".as_bytes()), ("ucn", &b"\\u00A0"[..]), ("nul", b"\x00")] {
        let src = cat(&[b"#if 0\n", l, b"#else\nconstexpr int a = 1;\n#endif\nint z = 0;\n"]);
        let one_ = pos(&src, b"1;");
        one(&format!("k3-skip-{m}-after1"), "ANY", &src, vec![after((one_, one_ + 1), "/*INS*/")]);
        let e = pos(&src, b"else");
        one(&format!("k3-skip-{m}-afterelse"), "ANY", &src, vec![after((e, e + 4), "/*INS*/")]);
    }
}

/// Q1 comments.
#[test]
fn zz_k_comments() {
    let src = b"const char* s = \"/*\"; int a = 1; // */\nint b = 2;\n";
    let one_ = pos(src, b"1;");
    one("k4-str-opener-after1", "ACCEPT", src, vec![after((one_, one_ + 1), "/*INS*/")]);
    let src = b"const char* s = \"*/\"; /* c \"*/ int a = 1; // \"\nint b = 2;\n";
    let one_ = pos(src, b"1;");
    one("k4-str-closer-after1", "ACCEPT", src, vec![after((one_, one_ + 1), "/*INS*/")]);
    for (m, mid) in [("tri", &b"??/\n"[..]), ("tri-sp", b"??/ \n"), ("tri-crlf", b"??/\r\n"), ("tri-chain", b"??/\n\\\n")] {
        let src = cat(&[b"constexpr int a = 1 /* x *", mid, b"/ + 2 /* */;\nstatic_assert(a == 1 || a == 3);\n"]);
        let one_ = pos(&src, b"1 /*");
        let semi = pos(&src, b";");
        one(&format!("k4-tri-{m}-after1"), "REFUSE", &src, vec![after_at(semi, (one_, one_ + 1), "* 3")]);
        one(&format!("k4-tri-{m}-beforesemi"), "REFUSE", &src, vec![before(one_ + 1, (semi, semi + 1), "* 3")]);
    }
    // `//` comment whose splice is a trigraph.
    let src = b"int f() { int b = 0; // c ??/\nb = 2;\nreturn b; }\n";
    let bb = pos(src, b"b = 2");
    one("k4-tri-lc-beforeb", "REFUSE", src, vec![before(bb, (bb, bb + 1), "/*INS*/")]);
}

/// Directive ends: a raw string or a digit separator in a directive.
#[test]
fn zz_k_directive_ends() {
    for (m, lit_) in [("R", "R\"("), ("u8R", "u8R\"("), ("LR", "LR\"("), ("Rd", "R\"d(")] {
        let close = if m == "Rd" { ")d\"" } else { ")\"" };
        let src = format!("#define X {lit_}\nint b = 2;\n{close}\nint a = 1;\n");
        let b = src.as_bytes();
        let two = pos(b, b"2;");
        one(&format!("k5-raw-{m}-after2"), "REFUSE", b, vec![after((two, two + 1), "/*INS*/")]);
        let semi = two + 1;
        one(&format!("k5-raw-{m}-aftersemi"), "REFUSE", b, vec![after((semi, semi + 1), "int c = 3;")]);
        let ib = pos(b, b"int b");
        one(&format!("k5-raw-{m}-beforeint"), "REFUSE", b, vec![before(ib, (ib, ib + 3), "int c = 3;")]);
    }
    // A raw string with a `"` in it, then a comment over two lines.
    let src = b"#define X R\"(a\"b)\" /* c\n*/ + 1\nconstexpr const char* x = X;\nint a = 1;\n";
    let plus = pos(src, b"+ 1");
    one("k5-rawq-comment-beforeplus", "REFUSE", src, vec![before(plus, (plus, plus + 1), "/*INS*/")]);
    one("k5-rawq-comment-afterplus", "REFUSE", src, vec![after((plus, plus + 1), "/*INS*/")]);
    // A digit separator, then a comment over two lines.
    for (m, d) in [("define", "#define N 1'000"), ("if", "#if 1'000 > 2"), ("hex", "#define N 0x1'0")] {
        let src = format!("{d} /* c\n*/ + 1\nconstexpr int n = 1;\n#if 1\n#endif\n");
        let src = if m == "if" { src.replace("+ 1\n", "+ 1\nconstexpr int k = 1;\n#endif\n") } else { src };
        let b = src.as_bytes();
        let plus = pos(b, b"+ 1");
        one(&format!("k5-sep-{m}-beforeplus"), "REFUSE", b, vec![before(plus, (plus, plus + 1), "/*INS*/")]);
        one(&format!("k5-sep-{m}-afterplus"), "REFUSE", b, vec![after((plus, plus + 1), "/*INS*/")]);
        one(&format!("k5-sep-{m}-after1"), "REFUSE", b, vec![after((plus + 2, plus + 3), "int c = 3;")]);
    }
    // Control: the same without the separator.
    let src = b"#define N 1000 /* c\n*/ + 1\nconstexpr int n = N;\n";
    let plus = pos(src, b"+ 1");
    one("k5-nosep-beforeplus", "REFUSE", src, vec![before(plus, (plus, plus + 1), "/*INS*/")]);
}

/// Q3: the BOM, settle, and an included file.
#[test]
fn zz_k_bom() {
    let bom: &[u8] = b"\xef\xbb\xbf";
    for (m, d) in [
        ("pragma-sp", &b"  #pragma once\n"[..]),
        ("splice-dir", b"\\\n#define G 1\n"),
        ("comment-dir", b"/* c */ #define G 1\n"),
        ("nbsp-dir", "\u{a0}#define G 1\n".as_bytes()),
    ] {
        let src = cat(&[bom, d, b"int a = 1;\n"]);
        let h = pos(&src, b"#");
        let dh = pos(&src, b"\nint a");
        one(&format!("k6-{m}-before-hash"), "ACCEPT", &src, vec![before(h, (h, dh), "int b;")]);
        one(&format!("k6-{m}-at3"), "ACCEPT", &src, vec![before(3, (h, dh), "int b;")]);
        one(&format!("k6-{m}-after-dir"), "ACCEPT", &src, vec![after((h, dh), "int b;")]);
    }
    // BOM then code then a directive on line 1 after a run.
    let src = cat(&[bom, b"int a = 1; #define Q\nint z;\n"]);
    let semi = pos(&src, b";");
    one("k6-code-hash-after-semi", "REFUSE", &src, vec![after((semi, semi + 1), "int b;")]);
    // BOM only file and BOM + newline.
    let src = cat(&[bom, b"\n#pragma once\nint a;\n"]);
    let h = pos(&src, b"#");
    one("k6-bom-nl-at3", "ACCEPT", &src, vec![before(3, (h, h + 12), "int b;")]);
}

/// Q3: a BOM in an included header: the header's insertions are checked with
/// its own BOM; the images go to $ZZ174K_OUT/inc-<name>/.
#[test]
fn zz_k_bom_included() {
    let bom: &[u8] = b"\xef\xbb\xbf";
    const H: &[u8] = b"/src/h.h";
    let a_src: &[u8] = b"#include \"h.h\"\nint a = h;\n";
    for (m, h_body, text, side) in [
        ("pragma-before", &b"#pragma once\nint h = 1;\n"[..], "int b = 2;", 0),
        ("pragma-after", b"#pragma once\nint h = 1;\n", "int b = 2;", 1),
        ("ifndef-before", b"#ifndef H\n#define H\nint h = 1;\n#endif\n", "int b = 2;", 0),
        ("int-before", b"int h = 1;\n", "int b = 2;", 0),
        ("int-at0", b"int h = 1;\n", "int b = 2;", 2),
    ] {
        let h_src = cat(&[bom, h_body]);
        let eol = pos(&h_src, b"\n");
        let ie = match side {
            0 => ins_in(0, 3, Side::Before, 0, (3, eol), lit(text)),
            1 => ins_in(0, eol, Side::After, 0, (3, eol), lit(text)),
            _ => ins_in(0, 0, Side::Before, 0, (3, 6), lit(text)),
        };
        let files: &[(&[u8], &[u8])] = &[(H, &h_src)];
        let r = image(files, vec![], vec![ie], H);
        let dir = std::env::var_os("ZZ174K_OUT").map(|d| PathBuf::from(d).join(format!("inc-{m}")));
        match r {
            Ok((img, _)) => {
                if let Some(dir) = &dir {
                    std::fs::create_dir_all(dir).unwrap();
                    std::fs::write(dir.join("h.h"), &img).unwrap();
                    std::fs::write(dir.join("a.cc"), a_src).unwrap();
                    std::fs::write(dir.join("h.src.h"), &h_src).unwrap();
                }
                println!("INC {m} ACCEPT {:?}", String::from_utf8_lossy(&img));
            }
            Err(e) => println!("INC {m} REFUSE {}", e.chars().take(150).collect::<String>()),
        }
    }
}

/// Controls for the BOM probes: the same shapes without a BOM.
#[test]
fn zz_k_bom_controls() {
    for (m, d) in [
        ("splice-dir", &b"int q;\n\\\n#define G 1\n"[..]),
        ("comment-dir", b"int q;\n/* c */ #define G 1\n"),
        ("nbsp-dir", "int q;\n\u{a0}#define G 1\n".as_bytes()),
        ("ff-dir", b"int q;\n\x0c#define G 1\n"),
    ] {
        let src = cat(&[d, b"int a = 1;\n"]);
        let h = pos(&src, b"#");
        let dh = pos(&src, b"\nint a");
        one(&format!("k7-{m}-before-hash"), "ANY", &src, vec![before(h, (h, dh), "int b;")]);
        let ls = pos(&src, b"q;\n") + 3;
        one(&format!("k7-{m}-at-line-start"), "ANY", &src, vec![before(ls, (h, dh), "int b;")]);
    }
}

const PRE_STD: &str = "using sz = decltype(sizeof 0);\nconstexpr int operator\"\"s(const char*, sz) { return 1; }\nconstexpr int operator\"\"sv(const char*, sz) { return 2; }\nconstexpr int operator\"\"s(const char8_t*, sz) { return 3; }\nconstexpr int operator\"\"x(char) { return 4; }\n";

/// MK1's shape: suffixes that start with an ASCII letter (the standard ones,
/// `"x"s`, `"x"sv`), which clang lexes as part of the literal.
#[test]
fn zz_k_std_suffix() {
    for (m, lit_, cut) in [
        ("str-s", "\"a\"s", 3usize),
        ("str-sv", "\"a\"sv", 3),
        ("str-sv-mid", "\"a\"sv", 4),
        ("u8-s", "u8\"a\"s", 5),
        ("raw-s", "R\"(a)\"s", 6),
        ("chr-x", "'a'x", 3),
    ] {
        let src = format!("{PRE_STD}auto v = {lit_};\nint q = 0;\n");
        let b = src.as_bytes();
        let l = pos(b, b"auto v = ") + 9;
        let e = l + lit_.len() as u64;
        let c = l + cut as u64;
        one(&format!("k8-{m}-cut"), "REFUSE", b, vec![after((l, c), "/*INS*/")]);
        one(&format!("k8-{m}-bef"), "REFUSE", b, vec![before(c, (c, e), "/*INS*/")]);
        one(&format!("k8-{m}-whole"), "ACCEPT", b, vec![after((l, e), "/*INS*/")]);
    }
}
