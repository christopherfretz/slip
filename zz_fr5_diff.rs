//! WP-174 FR3 re-check (review d): root-against-copy differential with
//! macro arguments, cross-file (include) copies at depth 1 and 2, nested
//! identity copies to depth 3, CRLF, mixed and lone-`\r` files, `\f`/`\v`,
//! splices in the gaps and in the insertions, two runs at one offset,
//! `before`/`after` at one offset, byte 0 and EOF. Writes the images to
//! `$ZZ174D_OUT` for a clang token comparison (`tokcmp.py`).
#![forbid(unsafe_code)]
#![allow(clippy::all)]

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
fn at_bol(b: &[u8]) -> bool {
    [(true, true), (true, false), (false, true), (false, false)].iter().all(|&(clang, tri)| {
        let (mut i, mut bol) = (0, true);
        while i < b.len() {
            let after = if b[i] == b'\\' {
                Some(i + 1)
            } else if tri && b[i..].starts_with(b"??/") {
                Some(i + 3)
            } else {
                None
            };
            if let Some(a) = after {
                let mut q = a;
                while q < b.len() && matches!(b[q], b' ' | b'\t' | 0x0b | 0x0c) {
                    q += 1;
                }
                if q < b.len() && matches!(b[q], b'\n' | b'\r') {
                    let pair = q + 1 < b.len()
                        && ((b[q] == b'\r' && b[q + 1] == b'\n') || (clang && b[q] == b'\n' && b[q + 1] == b'\r'));
                    i = q + 1 + usize::from(pair);
                    continue;
                }
            }
            match b[i] {
                b'\n' | b'\r' => bol = true,
                b' ' | b'\t' | 0x0b | 0x0c => {}
                _ => bol = false,
            }
            i += 1;
        }
        bol
    })
}

fn text_of(ie: &InsertEdit) -> Vec<u8> {
    let mut v = Vec::new();
    for p in &ie.pieces {
        match p {
            Piece::Literal(b) => v.extend_from_slice(b),
            Piece::Spelled { text, .. } => v.extend_from_slice(text),
            _ => {}
        }
    }
    v
}

/// Problems with an image: obligations not one per spelled piece at its
/// exact text; an insertion text missing or not at a logical line start.
fn check_image(post: &[u8], spells: &[(u64, u64, Digest)], inss: &[InsertEdit], expect_present: bool) -> Vec<String> {
    let mut bad = Vec::new();
    let mut want: BTreeMap<Digest, Vec<u8>> = BTreeMap::new();
    for ie in inss {
        for p in &ie.pieces {
            if let Piece::Spelled { key, text } = p {
                want.insert(*key, text.clone());
            }
        }
    }
    let mut seen: BTreeMap<Digest, usize> = BTreeMap::new();
    for &(lo, hi, k) in spells {
        *seen.entry(k).or_default() += 1;
        match want.get(&k) {
            Some(t) if post.get(lo as usize..hi as usize) == Some(&t[..]) => {}
            _ => bad.push(format!("obligation {lo}..{hi} wrong")),
        }
    }
    if expect_present {
        for (k, _) in &want {
            if seen.get(k) != Some(&1) {
                bad.push(format!("obligation count {:?}", seen.get(k)));
            }
        }
        for ie in inss {
            let t = text_of(ie);
            let hits: Vec<usize> = (0..post.len()).filter(|&i| post[i..].starts_with(&t)).collect();
            if hits.is_empty() {
                bad.push(format!("text {:?} missing", String::from_utf8_lossy(&t)));
            }
            for i in hits {
                if !at_bol(&post[..i]) {
                    bad.push(format!("text {:?} joined", String::from_utf8_lossy(&t)));
                }
            }
        }
    }
    bad
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn n(&mut self, k: u64) -> u64 {
        self.next() % k
    }
    fn p(&mut self, pct: u64) -> bool {
        self.n(100) < pct
    }
    fn pick<'a>(&mut self, v: &[&'a str]) -> &'a str {
        v[self.n(v.len() as u64) as usize]
    }
}

struct Gen {
    b: Vec<u8>,
    toks: Vec<(u64, u64, bool)>,
    safe: BTreeSet<u64>,
    mode: u64,
}
impl Gen {
    fn ws(&mut self, s: &str) {
        for i in 0..=s.len() {
            self.safe.insert((self.b.len() + i) as u64);
        }
        self.b.extend_from_slice(s.as_bytes());
    }
    fn opaque(&mut self, s: &str) {
        self.safe.insert(self.b.len() as u64);
        self.b.extend_from_slice(s.as_bytes());
        self.safe.insert(self.b.len() as u64);
    }
    fn tok(&mut self, s: &str, bindable: bool) {
        let lo = self.b.len() as u64;
        self.opaque(s);
        self.toks.push((lo, self.b.len() as u64, bindable));
    }
    fn eol(&self, r: &mut Rng) -> &'static str {
        match self.mode {
            0 => "\n",
            1 => "\r\n",
            2 => {
                if r.p(50) {
                    "\n"
                } else {
                    "\r\n"
                }
            }
            _ => "\r",
        }
    }
}

const INDENTS: &[&str] = &["", "  ", "\t", " \t", "    ", "\x0c ", " \x0b", "\x0b"];

fn sep(g: &mut Gen, r: &mut Rng, may_abut: bool) {
    match r.n(16) {
        0..=5 => g.ws(" "),
        6 if may_abut => g.ws(""),
        7 => g.ws("  "),
        8 => {
            g.ws(" ");
            g.opaque("/*c*/");
            g.ws(" ");
        }
        9 | 10 => {
            let w = r.pick(&["", " ", "\t", "\x0c", " \x0b"]);
            let e = g.eol(r);
            let i = r.pick(INDENTS);
            g.ws(&format!(" \\{w}{e}{i}"));
        }
        11 | 12 => {
            let e = g.eol(r);
            let i = r.pick(INDENTS);
            g.ws(&format!("{e}{i}"));
        }
        13 if g.mode != 3 => {
            g.ws(" ");
            g.opaque("// cm");
            let e = g.eol(r);
            let i = r.pick(INDENTS);
            g.ws(&format!("{e}{i}"));
        }
        _ => g.ws(" "),
    }
}

fn gen_pre(r: &mut Rng) -> Gen {
    let mode = match r.n(20) {
        0..=7 => 0,
        8..=13 => 1,
        14..=17 => 2,
        _ => 3,
    };
    let mut g = Gen { b: vec![], toks: vec![], safe: BTreeSet::new(), mode };
    let has_f = mode != 3 && r.p(50);
    if r.p(30) {
        let i = r.pick(INDENTS);
        g.ws(i);
    }
    if has_f {
        g.tok("#define F(a, b) ((a) + (b))", false);
        let e = g.eol(r);
        g.ws(e);
    }
    let n = 2 + r.n(4);
    let mut v = 0;
    for s in 0..n {
        let i = r.pick(INDENTS);
        g.ws(i);
        let kind = r.n(if has_f { 3 } else { 2 });
        v += 1;
        let name = format!("v{v}");
        match kind {
            0 => {
                g.tok("int", true);
                sep(&mut g, r, false);
                g.tok(&name, true);
                sep(&mut g, r, true);
                g.tok("=", true);
                sep(&mut g, r, true);
                g.tok("1", true);
                sep(&mut g, r, true);
                g.tok("+", true);
                sep(&mut g, r, true);
                g.tok("2", true);
                sep(&mut g, r, true);
                g.tok(";", true);
            }
            1 if has_f => {
                g.tok("int", true);
                sep(&mut g, r, false);
                g.tok(&name, true);
                sep(&mut g, r, true);
                g.tok("=", true);
                sep(&mut g, r, true);
                g.tok("F", true);
                sep(&mut g, r, true);
                g.tok("(", true);
                sep(&mut g, r, true);
                g.tok("3", true);
                sep(&mut g, r, true);
                g.tok(",", true);
                sep(&mut g, r, true);
                g.tok("4", true);
                sep(&mut g, r, true);
                g.tok(")", true);
                sep(&mut g, r, true);
                g.tok(";", true);
            }
            _ => {
                g.tok("auto", true);
                sep(&mut g, r, false);
                g.tok(&name, true);
                sep(&mut g, r, true);
                g.tok("=", true);
                sep(&mut g, r, true);
                let e = g.eol(r);
                g.tok(&format!("R\"d(a  {e} b\\)d\""), true);
                sep(&mut g, r, true);
                g.tok(";", true);
            }
        }
        if s + 1 < n {
            match r.n(6) {
                0 => g.ws(" "),
                1 if g.mode != 3 => {
                    g.ws(" ");
                    g.opaque("// tail");
                    let e = g.eol(r);
                    g.ws(e);
                }
                2 => {
                    g.ws(" ");
                    g.opaque("/*b*/");
                    let e = g.eol(r);
                    g.ws(e);
                }
                3 => {
                    let e = g.eol(r);
                    let e2 = g.eol(r);
                    g.ws(&format!("{e}{e2}"));
                }
                _ => {
                    let e = g.eol(r);
                    g.ws(e);
                }
            }
        }
    }
    if r.p(80) {
        let e = g.eol(r);
        let tail = if r.p(20) { r.pick(&["  ", "\t"]) } else { "" };
        g.ws(&format!("{tail}{e}"));
    }
    g
}

fn ins_pieces(r: &mut Rng, k: u32) -> Vec<Piece> {
    let s = |x: String| vec![Piece::Literal(x.into_bytes())];
    match r.n(14) {
        0 | 1 => s(format!("int s{k} = {k};")),
        2 => s(format!("#define G{k} {k}")),
        3 | 4 => vec![
            Piece::Literal(b"int ".to_vec()),
            Piece::Spelled { key: dk(k), text: format!("s{k}").into_bytes() },
            Piece::Literal(format!(" = {k};").into_bytes()),
        ],
        5 => s(format!("int s{k} = 1 + \\\n {k};")),
        6 => s(format!("int s{k} = {k}; // t \\")),
        7 => s(format!("int s{k} = {k}; \\")),
        8 => s(format!("/* i{k} */")),
        9 => s(format!("int s{k} = {k}; ??/")),
        10 => s(format!("int s{k} = {k}; \\ \t")),
        11 => s(format!("int s{k} = {k}; \\\r")),
        12 => s(format!("int s{k} = {k}; // c{k}")),
        _ => vec![
            Piece::Spelled { key: dk(k), text: format!("s{k}").into_bytes() },
            Piece::Literal(format!(" = {k};").into_bytes()),
        ],
    }
}

/// Insertions: 1..4, sometimes an `after`/`before` pair at one offset.
fn gen_ins(r: &mut Rng, g: &Gen) -> Vec<InsertEdit> {
    let bind: Vec<usize> = (0..g.toks.len()).filter(|&i| g.toks[i].2).collect();
    let mut out: Vec<InsertEdit> = Vec::new();
    let mut keys = BTreeSet::new();
    let n = 1 + r.n(4);
    let mut k = 0u32;
    let len = g.b.len() as u64;
    for _ in 0..n {
        let ti = bind[r.n(bind.len() as u64) as usize];
        let (lo, hi, _) = g.toks[ti];
        let pair = ti > 0 && g.toks[ti - 1].2 && r.p(20);
        let before = pair || r.p(70);
        let (glo, ghi) = if before {
            (if ti == 0 { 0 } else { g.toks[ti - 1].1 }, lo)
        } else {
            (hi, if ti + 1 < g.toks.len() { g.toks[ti + 1].0 } else { len })
        };
        let cands: Vec<u64> = g.safe.range(glo..=ghi).copied().collect();
        let at = if r.p(40) {
            if before { lo } else { hi }
        } else {
            cands[r.n(cands.len() as u64) as usize]
        };
        let side = if before { Side::Before } else { Side::After };
        let rank = r.n(3) as u32;
        if keys.insert((at, side, rank)) {
            k += 1;
            out.push(ins_in(0, at, side, rank, (lo, hi), ins_pieces(r, k)));
        }
        if pair {
            let (plo, phi, _) = g.toks[ti - 1];
            if plo < phi && phi <= at && g.safe.range(phi..=at).count() > 0 {
                let rank = r.n(3) as u32;
                if keys.insert((at, Side::After, rank)) {
                    k += 1;
                    out.push(ins_in(0, at, Side::After, rank, (plo, phi), ins_pieces(r, k)));
                }
            }
        }
    }
    out
}

/// Identity-copy wrappings of file 0: (kind, ranges).
fn gen_wraps(r: &mut Rng, g: &Gen) -> Vec<(&'static str, Vec<(u64, u64)>)> {
    let cuts: Vec<u64> = g.safe.iter().copied().collect();
    let mut pick = |r: &mut Rng, m: usize| -> Vec<u64> {
        let mut v: Vec<u64> = (0..m).map(|_| cuts[r.n(cuts.len() as u64) as usize]).collect();
        v.sort_unstable();
        v
    };
    let mut out = Vec::new();
    for _ in 0..6 {
        let v = pick(r, 2);
        if v[0] < v[1] {
            out.push(("single", vec![(v[0], v[1])]));
        }
    }
    for _ in 0..3 {
        let v = pick(r, 4);
        if v[1] < v[2] && (v[0], v[3]) != (v[1], v[2]) {
            out.push(("nest2", vec![(v[0], v[3]), (v[1], v[2])]));
        }
        let v = pick(r, 6);
        if v[2] < v[3] && (v[0], v[5]) != (v[1], v[4]) && (v[1], v[4]) != (v[2], v[3]) {
            out.push(("nest3", vec![(v[0], v[5]), (v[1], v[4]), (v[2], v[3])]));
        }
        let v = pick(r, 3);
        if v[0] < v[1] && v[1] < v[2] {
            out.push(("split", vec![(v[0], v[1]), (v[1], v[2])]));
            out.push(("split-in-outer", vec![(v[0], v[2]), (v[0], v[1]), (v[1], v[2])]));
        }
        let v = pick(r, 4);
        if v[0] < v[1] && v[1] < v[2] && v[2] < v[3] {
            out.push(("two", vec![(v[0], v[1]), (v[2], v[3])]));
        }
    }
    // Copies cut at every insertion offset (two runs meeting).
    let mut ats: Vec<u64> = Vec::new();
    let len = g.b.len() as u64;
    for &c in &cuts {
        if c > 0 && c < len && r.p(5) {
            ats.push(c);
        }
    }
    if let Some(&m) = ats.first() {
        out.push(("split-full", vec![(0, m), (m, len)]));
    }
    out
}

/// The insertion is carried by a copy with its offset outside the copied
/// range and non-`[ \t]` bytes between (spec §7.1's one differing shape).
fn exceptional(pre: &[u8], inss: &[InsertEdit], copies: &[(u64, u64)]) -> bool {
    inss.iter().any(|ie| {
        copies.iter().any(|&(lo, hi)| {
            lo <= ie.token.lo
                && ie.token.hi <= hi
                && ((ie.at < lo && !pre[ie.at as usize..lo as usize].iter().all(|&b| b == b' ' || b == b'\t'))
                    || (ie.at > hi && !pre[hi as usize..ie.at as usize].iter().all(|&b| b == b' ' || b == b'\t')))
        })
    })
}

/// The naive reference: at each offset, `\n\n`, then each text and `\n\n`.
fn reference(pre: &[u8], inss: &[InsertEdit]) -> Vec<u8> {
    let mut v: Vec<&InsertEdit> = inss.iter().collect();
    v.sort_by_key(|e| (e.at, e.side, e.rank));
    let mut out = Vec::new();
    let mut cur = 0usize;
    let mut i = 0;
    while i < v.len() {
        let at = v[i].at as usize;
        out.extend_from_slice(&pre[cur..at]);
        cur = at;
        out.extend_from_slice(b"\n\n");
        while i < v.len() && v[i].at as usize == at {
            out.extend_from_slice(&text_of(v[i]));
            out.extend_from_slice(b"\n\n");
            i += 1;
        }
    }
    out.extend_from_slice(&pre[cur..]);
    out
}

fn out_dir() -> Option<PathBuf> {
    std::env::var_os("ZZ174D_OUT").map(PathBuf::from)
}

fn write(dir: &Option<PathBuf>, case: &str, name: &str, b: &[u8]) {
    if let Some(o) = dir {
        let p = o.join(case);
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join(name), b).unwrap();
    }
}

const A: &[u8] = b"/src/a.cc";
const B: &[u8] = b"/src/b.h";
const C: &[u8] = b"/src/c.h";

#[test]
fn zzd_root_vs_copy_differential() {
    let seed: u64 = std::env::var("ZZ174D_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0x174d_2026_1129);
    let cases: usize = std::env::var("ZZ174D_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
    let dir = out_dir();
    let mut r = Rng(seed);
    let mut stats: BTreeMap<String, usize> = BTreeMap::new();
    let mut problems: Vec<String> = Vec::new();
    let mut bump = |s: &str, stats: &mut BTreeMap<String, usize>| *stats.entry(s.to_string()).or_default() += 1;
    for case in 0..cases {
        let g = gen_pre(&mut r);
        let inss = gen_ins(&mut r, &g);
        if inss.is_empty() {
            continue;
        }
        let pre = g.b.clone();
        let cname = format!("c{case:05}");
        let files: &[(&[u8], &[u8])] = &[(A, &pre)];
        let (root, root_sp) = match image(files, vec![], inss.clone(), A) {
            Ok(x) => x,
            Err(e) => {
                bump(&format!("root refused: {}", &e[..e.len().min(60)]), &mut stats);
                if e.contains("would land") || e.contains("preprocessing direc") {
                    eprintln!("ROOTREF {cname} {e}\n ins {:?}\n pre {:?}", inss.iter().map(|e| (e.at, e.side, e.rank, e.token.lo, e.token.hi, String::from_utf8_lossy(&text_of(e)).into_owned())).collect::<Vec<_>>(), String::from_utf8_lossy(&pre));
                }
                continue;
            }
        };
        bump("root built", &mut stats);
        for p in check_image(&root, &root_sp, &inss, true) {
            problems.push(format!("{cname} root: {p}: {:?}", String::from_utf8_lossy(&root)));
        }
        write(&dir, &cname, "pre.cc", &pre);
        write(&dir, &cname, "root.cc", &root);
        write(&dir, &cname, "ref.cc", &reference(&pre, &inss));
        // Same-file identity wraps.
        for (w, (kind, ranges)) in gen_wraps(&mut r, &g).into_iter().enumerate() {
            let edits: Vec<Edit> = ranges.iter().map(|&(lo, hi)| cp_from(0, lo, hi, 0)).collect();
            let exc = exceptional(&pre, &inss, &ranges);
            match image(files, edits, inss.clone(), A) {
                Err(e) => {
                    if e.contains("would land inside") {
                        println!("CTXREF {cname} {kind} {ranges:?} {e}\n ins {:?}\n pre {:?}\n root {:?}",
                            inss.iter().map(|e| (e.at, e.side, e.rank, e.token.lo, e.token.hi, String::from_utf8_lossy(&text_of(e)).into_owned())).collect::<Vec<_>>(),
                            String::from_utf8_lossy(&pre), String::from_utf8_lossy(&root));
                    }
                    bump(&format!("{kind} refused: {}", &e[..e.len().min(70)]), &mut stats)
                }
                Ok((post, sp)) => {
                    for p in check_image(&post, &sp, &inss, true) {
                        problems.push(format!("{cname} {kind} {ranges:?}: {p}: {:?}", String::from_utf8_lossy(&post)));
                    }
                    if post == root && sp == root_sp {
                        bump(&format!("{kind} identical"), &mut stats);
                    } else if exc {
                        bump(&format!("{kind} exception-differs"), &mut stats);
                        write(&dir, &cname, &format!("w{w}-{kind}.cc"), &post);
                    } else {
                        bump(&format!("{kind} NONEXC-DIFFERS"), &mut stats);
                        problems.push(format!(
                            "{cname} {kind} {ranges:?} differs (not the exception):\n ins  {:?}\n pre  {:?}\n root {:?}\n copy {:?}",
                            inss.iter().map(|e| (e.at, e.side, e.rank, e.token.lo, e.token.hi, String::from_utf8_lossy(&text_of(e)).into_owned())).collect::<Vec<_>>(),
                            String::from_utf8_lossy(&pre),
                            String::from_utf8_lossy(&root),
                            String::from_utf8_lossy(&post)
                        ));
                        write(&dir, &cname, &format!("wNX{w}-{kind}.cc"), &post);
                    }
                }
            }
        }
        // Include copies: a.cc = b.h's bytes with [lo, hi) a copy of b.h's
        // (depth 1), and with c.h underneath (depth 2).
        let cuts: Vec<u64> = g.safe.iter().copied().collect();
        let tmin = inss.iter().map(|e| e.token.lo).min().unwrap();
        let tmax = inss.iter().map(|e| e.token.hi).max().unwrap();
        for depth in 1..=2 {
            let lo = *cuts.iter().filter(|&&c| c <= tmin).nth(0).map(|_| {
                let v: Vec<&u64> = cuts.iter().filter(|&&c| c <= tmin).collect();
                v[r.n(v.len() as u64) as usize]
            }).unwrap();
            let hiv: Vec<u64> = cuts.iter().copied().filter(|&c| c >= tmax).collect();
            let hi = hiv[r.n(hiv.len() as u64) as usize];
            let ranges = [(lo, hi)];
            let exc = exceptional(&pre, &inss, &ranges);
            let kind = if depth == 1 { "include1" } else { "include2" };
            let res = if depth == 1 {
                let ins1: Vec<InsertEdit> = inss.iter().map(|e| InsertEdit { file: 1, ..e.clone() }).collect();
                image(&[(A, &pre), (B, &pre)], vec![cp_from(0, lo, hi, 1)], ins1, A)
            } else {
                // b.h [lo,hi) = copy of c.h; a.cc [lo2,hi2) = copy of b.h, properly containing.
                let lo2v: Vec<u64> = cuts.iter().copied().filter(|&c| c <= lo).collect();
                let hi2v: Vec<u64> = cuts.iter().copied().filter(|&c| c >= hi).collect();
                let lo2 = lo2v[r.n(lo2v.len() as u64) as usize];
                let hi2 = hi2v[r.n(hi2v.len() as u64) as usize];
                if (lo2, hi2) == (lo, hi) {
                    continue;
                }
                let ins2: Vec<InsertEdit> = inss.iter().map(|e| InsertEdit { file: 2, ..e.clone() }).collect();
                image(
                    &[(A, &pre), (B, &pre), (C, &pre)],
                    vec![cp_from(0, lo2, hi2, 1), cp_from(1, lo, hi, 2)],
                    ins2,
                    A,
                )
            };
            match res {
                Err(e) => bump(&format!("{kind} refused: {}", &e[..e.len().min(70)]), &mut stats),
                Ok((post, sp)) => {
                    for p in check_image(&post, &sp, &inss, true) {
                        problems.push(format!("{cname} {kind} {ranges:?}: {p}: {:?}", String::from_utf8_lossy(&post)));
                    }
                    if post == root && sp == root_sp {
                        bump(&format!("{kind} identical"), &mut stats);
                    } else if exc {
                        bump(&format!("{kind} exception-differs"), &mut stats);
                        write(&dir, &cname, &format!("{kind}.cc"), &post);
                    } else {
                        bump(&format!("{kind} NONEXC-DIFFERS"), &mut stats);
                        problems.push(format!(
                            "{cname} {kind} {ranges:?} differs (not the exception):\n ins  {:?}\n pre  {:?}\n root {:?}\n copy {:?}",
                            inss.iter().map(|e| (e.at, e.side, e.rank, e.token.lo, e.token.hi, String::from_utf8_lossy(&text_of(e)).into_owned())).collect::<Vec<_>>(),
                            String::from_utf8_lossy(&pre),
                            String::from_utf8_lossy(&root),
                            String::from_utf8_lossy(&post)
                        ));
                        write(&dir, &cname, &format!("{kind}-NX.cc"), &post);
                    }
                }
            }
        }
    }
    for (k, v) in &stats {
        eprintln!("STAT {k}: {v}");
    }
    for p in problems.iter().take(40) {
        eprintln!("PROBLEM {p}");
    }
    eprintln!("PROBLEMS {}", problems.len());
    assert!(problems.is_empty(), "{} problems", problems.len());
}

/// Hand shapes for Q2's exception and Q4; prints images and writes them.
#[test]
fn zzd_hand_shapes() {
    let dir = out_dir();
    let show = |name: &str, r: &Result<Img, String>| {
        match r {
            Ok((p, s)) => {
                eprintln!("HAND {name}: {:?} spells {s:?}", String::from_utf8_lossy(p));
                write(&dir, "hand", &format!("{name}.cc"), p);
            }
            Err(e) => eprintln!("HAND {name}: ERR {e}"),
        }
    };
    // H1: an `after` insertion clamped to a copy's end inside a `//` comment.
    let pre = b"int a; // note x\nint b;\n";
    let semi = (5u64, 6u64);
    let at = 16u64; // end of the comment line
    let i1 = vec![ins_in(0, at, Side::After, 0, semi, lit("int g = 1;"))];
    show("h1-root", &image(&[(A, pre)], vec![], i1.clone(), A));
    show("h1-copy-ends-in-line-comment", &image(&[(A, pre)], vec![cp_from(0, 0, 10, 0)], i1.clone(), A));
    // H2: the same in a block comment: the insertion ends up in the comment.
    let pre = b"int a; /* note */\nint b;\n";
    let at = 17u64;
    let i2 = vec![ins_in(0, at, Side::After, 0, semi, lit("int g = 1;"))];
    show("h2-root", &image(&[(A, pre)], vec![], i2.clone(), A));
    show("h2-copy-ends-in-block-comment", &image(&[(A, pre)], vec![cp_from(0, 0, 10, 0)], i2.clone(), A));
    // H2b: a `before` insertion clamped to a copy start inside a block comment.
    let pre = b"int a; /* note */ int b;\n";
    let tok_int_b = (18u64, 21u64);
    let i2b = vec![ins_in(0, 6, Side::Before, 0, tok_int_b, lit("int g = 1;"))];
    show("h2b-root", &image(&[(A, pre)], vec![], i2b.clone(), A));
    show("h2b-copy-starts-in-block-comment", &image(&[(A, pre)], vec![cp_from(0, 12, 24, 0)], i2b.clone(), A));
    // H3: tokens between the offset and the bound token.
    let pre = b"int a = x + y;\n";
    let y = (12u64, 13u64);
    let i3 = vec![ins_in(0, 8, Side::Before, 0, y, lit("0 +"))];
    show("h3-root", &image(&[(A, pre)], vec![], i3.clone(), A));
    show("h3-copy-of-y", &image(&[(A, pre)], vec![cp_from(0, 12, 13, 0)], i3.clone(), A));
    // H4: Q4 root shapes: raw string before the run, `//` after, `\` at line end.
    let pre = b"auto s = R\"(a  )\"   ; int b;\n";
    let semi2 = (20u64, 21u64);
    let i4 = vec![ins_in(0, 20, Side::Before, 0, semi2, lit("+ 0"))];
    show("h4-raw-string-then-run", &image(&[(A, pre)], vec![], i4, A));
    let pre = b"int x = 1 +   // c\n  2;\n";
    let two = (21u64, 22u64);
    let i5 = vec![ins_in(0, 11, Side::Before, 0, two, lit("0 +"))];
    show("h5-run-before-line-comment", &image(&[(A, pre)], vec![], i5, A));
    // H6: the bound token is `#` inside macro arguments: it now starts a line.
    let pre = b"#define IGN(...) 0\nint v = IGN(a # b);\n";
    let hash = (33u64, 34u64);
    let i6 = vec![ins_in(0, 33, Side::Before, 0, hash, lit("c"))];
    show("h6-hash-in-macro-args", &image(&[(A, pre)], vec![], i6, A));
    // H7: C++20 module directive: an insertion inside an import line.
    let pre = b"export module m;\nimport n;\nint z;\n";
    let n_tok = (24u64, 25u64);
    let i7 = vec![ins_in(0, 24, Side::Before, 0, n_tok, lit("int q;"))];
    show("h7-inside-import", &image(&[(A, pre)], vec![], i7, A));
    // H8: insertion bytes ending in several splices and a lone CR.
    for (k, t) in ["int g = 1; \\\n\\", "int g = 1; \\\r", "int g = 1; ??/\r\n??/", "int g = 1; \\\n\\\r\n\\ "]
        .iter()
        .enumerate()
    {
        let pre = b"int a;\nint b;\n";
        let i8 = vec![ins_in(0, 7, Side::Before, 0, (7, 10), lit(t))];
        show(&format!("h8-{k}-root"), &image(&[(A, pre)], vec![], i8.clone(), A));
        show(&format!("h8-{k}-copy"), &image(&[(A, pre)], vec![cp_from(0, 7, 13, 0)], i8, A));
    }
}

/// Order across a copy edge: an `after` insertion at a later offset than a
/// `before` insertion in one white-space gap, one carried by a copy, the
/// other by the root or another copy.
#[test]
fn zzd_crossed_sides_across_copy_edge() {
    let dir = out_dir();
    let pre = b"int x = 1; int y = 2;\n";
    // `;` 9..10, space 10, `int` 11..14.
    let semi = (9u64, 10u64);
    let int_y = (11u64, 14u64);
    let inss = vec![
        ins_in(0, 10, Side::Before, 0, int_y, lit("#define G 1")),
        ins_in(0, 11, Side::After, 0, semi, lit("int g = G;")),
    ];
    let mut out = Vec::new();
    for (name, edits) in [
        ("root", vec![]),
        ("copy-x", vec![cp_from(0, 0, 10, 0)]),
        ("copy-y", vec![cp_from(0, 11, 21, 0)]),
        ("split-at-10", vec![cp_from(0, 0, 10, 0), cp_from(0, 10, 21, 0)]),
        ("split-at-11", vec![cp_from(0, 0, 11, 0), cp_from(0, 11, 21, 0)]),
    ] {
        let r = image(&[(A, pre)], edits, inss.clone(), A);
        match &r {
            Ok((p, _)) => {
                eprintln!("CROSS {name}: {:?}", String::from_utf8_lossy(p));
                write(&dir, "cross", &format!("{name}.cc"), p);
                out.push(p.clone());
            }
            Err(e) => eprintln!("CROSS {name}: ERR {e}"),
        }
    }
    // Trailing white space: offset inside it, copy edge after it.
    let pre = b"int a;  \nint b;\n";
    let inss = vec![ins_in(0, 7, Side::After, 0, (5, 6), lit("int g = 1;"))];
    for (name, edits) in [("root", vec![]), ("copy", vec![cp_from(0, 0, 6, 0)]), ("copy8", vec![cp_from(0, 0, 8, 0)])] {
        let r = image(&[(A, pre)], edits, inss.clone(), A);
        match &r {
            Ok((p, _)) => eprintln!("TRAIL {name}: {:?}", String::from_utf8_lossy(p)),
            Err(e) => eprintln!("TRAIL {name}: ERR {e}"),
        }
    }
    let inss = vec![ins_in(0, 7, Side::Before, 0, (9, 12), lit("int g = 1;"))];
    for (name, edits) in [("root", vec![]), ("copy9", vec![cp_from(0, 9, 15, 0)]), ("copy8", vec![cp_from(0, 8, 15, 0)])] {
        let r = image(&[(A, pre)], edits, inss.clone(), A);
        match &r {
            Ok((p, _)) => eprintln!("TRAILB {name}: {:?}", String::from_utf8_lossy(p)),
            Err(e) => eprintln!("TRAILB {name}: ERR {e}"),
        }
    }
}

/// Q3: a `??=` directive (a `#` when trigraphs are on, for clang and Kiln).
#[test]
fn zzd_trigraph_hash_directive() {
    let dir = out_dir();
    let pre = b"??=define G 1\nint b = G;\n";
    // `1` is 12..13, inside the directive line under the trigraph reading.
    let i = vec![ins_in(0, 12, Side::Before, 0, (12, 13), lit("+ 0"))];
    let r = image(&[(A, pre)], vec![], i, A);
    eprintln!("TRI ??= inside: {:?}", r.as_ref().map(|(p, _)| String::from_utf8_lossy(p).into_owned()));
    if let Ok((p, _)) = &r {
        write(&dir, "hand", "tri-hash.cc", p);
    }
    let pre = b"#define G 1\nint b = G;\n";
    let i = vec![ins_in(0, 10, Side::Before, 0, (10, 11), lit("+ 0"))];
    let r = image(&[(A, pre)], vec![], i, A);
    eprintln!("TRI # inside (control): {:?}", r.as_ref().map(|(p, _)| String::from_utf8_lossy(p).into_owned()));
}

/// D5: a directive only the trigraphs-off reading finds (the line after a
/// `//` comment ending in `??/`) refuses.
#[test]
fn zzd_directive_found_only_with_trigraphs_off() {
    let pre = b"int a; // c ??/\n#define G 1\nint b = G;\n";
    // `1` is 26..27.
    let i = vec![ins_in(0, 26, Side::Before, 0, (26, 27), lit("+ 0"))];
    let r = image(&[(A, pre)], vec![], i, A);
    eprintln!("D5 {:?}", r.as_ref().map(|(p, _)| String::from_utf8_lossy(p).into_owned()));
    assert!(matches!(&r, Err(e) if e.contains("directive")), "{r:?}");
}

// ===================================================================
// FR5: rearrangements (exchanges, rotations, duplicates) against the
// rearranged-root oracle, and single-token copies into a directive, a
// comment or a literal (refused whenever the copy carries an insertion).
// ===================================================================

fn cp(lo: u64, hi: u64) -> Piece {
    Piece::Copy(Place { file: 0, lo, hi })
}

/// Line endings as `\n`, horizontal white space removed: the source's
/// indentation and line-ending style a carried run keeps are not compared.
fn norm(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\r' => {
                out.push(b'\n');
                if b.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
            }
            b' ' | b'\t' | 0x0b | 0x0c => {}
            c => out.push(c),
        }
        // Empty lines not compared, except the one after a splice.
        let n = out.len();
        let splice = (n >= 3 && out[n - 3] == b'\\') || (n >= 5 && &out[n - 5..n - 2] == b"??/");
        if n >= 2 && out[n - 1] == b'\n' && out[n - 2] == b'\n' && !splice {
            out.pop();
        }
        i += 1;
    }
    out
}

/// Whether `c` lies strictly inside a line splice (`\\` or `??/`, then
/// `[ \t\f\v]*`, then a line ending) or between the bytes of a CRLF.
fn inside_splice_or_crlf(b: &[u8], c: usize) -> bool {
    if c > 0 && c < b.len() && b[c - 1] == b'\r' && b[c] == b'\n' {
        return true;
    }
    let mut i = 0;
    while i < b.len() {
        let after = if b[i] == b'\\' { Some(i + 1) } else if b[i..].starts_with(b"??/") { Some(i + 3) } else { None };
        if let Some(a) = after {
            let mut q = a;
            while q < b.len() && matches!(b[q], b' ' | b'\t' | 0x0b | 0x0c) {
                q += 1;
            }
            if q < b.len() && matches!(b[q], b'\n' | b'\r') {
                let end = q + 1 + usize::from(b[q] == b'\r' && b.get(q + 1) == Some(&b'\n'));
                if i < c && c < end {
                    return true;
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    false
}

fn blank_tab(b: &[u8]) -> bool {
    b.iter().all(|&c| c == b' ' || c == b'\t')
}

#[test]
fn zz5_rearranged_root_differential() {
    let seed: u64 = std::env::var("ZZ174F_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0x174f_2026_1129);
    let cases: usize = std::env::var("ZZ174D_CASES").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
    let mut r = Rng(seed);
    let mut stats: BTreeMap<String, usize> = BTreeMap::new();
    let mut problems: Vec<String> = Vec::new();
    let bump = |s: String, stats: &mut BTreeMap<String, usize>| *stats.entry(s).or_default() += 1;
    let short = |e: &str| {
        let e = e.split("Invalid(\"").last().unwrap_or(e);
        let e = match e.find(": ") { Some(i) if e.starts_with("sections") || e.starts_with("/src") => &e[i + 2..], _ => e };
        e[..e.len().min(60)].to_string()
    };
    for case in 0..cases {
        let g = gen_pre(&mut r);
        let inss = gen_ins(&mut r, &g);
        if inss.is_empty() {
            continue;
        }
        let pre = g.b.clone();
        let files: &[(&[u8], &[u8])] = &[(A, &pre)];
        if image(files, vec![], inss.clone(), A).is_err() {
            bump("root refused".into(), &mut stats);
            continue;
        }
        let cuts: Vec<u64> = g.safe.iter().copied().collect();
        // Rearrangements.
        for _ in 0..4 {
            let m = 2 + r.n(2) as usize;
            let mut cs: Vec<u64> = (0..=m).map(|_| cuts[r.n(cuts.len() as u64) as usize]).collect();
            cs.sort_unstable();
            cs.dedup();
            if cs.len() != m + 1 {
                continue;
            }
            // A copy edge inside a line splice or a CRLF changes the file's
            // own line structure (the edit's doing, not the insertions'):
            // the rearranged root is not comparable.
            // So does one inside or at the end of the directive line.
            let dir = pre.windows(9).position(|w| w == b"#define F").map(|d| {
                (d, d + pre[d..].iter().position(|&b| b == b'\n' || b == b'\r').unwrap_or(pre.len() - d))
            });
            if cs.iter().any(|&c| dir.is_some_and(|(d, e)| d < c as usize && c as usize <= e)) {
                bump("rearrangement skipped: a copy edge in the directive line".into(), &mut stats);
                continue;
            }
            if cs.iter().any(|&c| inside_splice_or_crlf(&pre, c as usize)) {
                bump("rearrangement skipped: a copy edge inside a splice or a CRLF".into(), &mut stats);
                continue;
            }
            let subs: Vec<(u64, u64)> = cs.windows(2).map(|w| (w[0], w[1])).collect();
            let (lo, hi) = (cs[0], cs[m]);
            let mut order: Vec<usize> = (0..m).collect();
            let kind = match r.n(3) {
                0 => {
                    order.reverse();
                    "exchange"
                }
                1 => {
                    order.rotate_left(1);
                    "rotate"
                }
                _ => {
                    let k = r.n(m as u64) as usize;
                    let at = r.n(m as u64 + 1) as usize;
                    order.insert(at, k);
                    "duplicate"
                }
            };
            let mut pieces = Vec::new();
            let mut mid: Vec<String> = Vec::new();
            for (i, &k) in order.iter().enumerate() {
                if i > 0 {
                    let s = r.pick(&["", " ", " ", "  ", "\n", " \\\n ", "\t"]);
                    mid.push(format!("{s:?}"));
                    if !s.is_empty() {
                        pieces.push(Piece::Literal(s.as_bytes().to_vec()));
                    }
                }
                pieces.push(cp(subs[k].0, subs[k].1));
            }
            // The rearranged root.
            let mut new = pre[..lo as usize].to_vec();
            let mut moved: Vec<(u64, Side, (u64, u64), Vec<Piece>, (usize, u64, u32))> = Vec::new();
            let mut skip = false;
            let mut clamp_bad = false;
            for (pi, p) in pieces.iter().enumerate() {
                let o = new.len() as u64;
                match p {
                    Piece::Literal(b) => new.extend_from_slice(b),
                    Piece::Copy(c) => {
                        new.extend_from_slice(&pre[c.lo as usize..c.hi as usize]);
                        for ie in inss.iter().filter(|ie| c.lo <= ie.token.lo && ie.token.hi <= c.hi) {
                            let gap = if ie.at < c.lo { (ie.at, c.lo) } else if ie.at > c.hi { (c.hi, ie.at) } else { (0, 0) };
                            if !blank_tab(&pre[gap.0 as usize..gap.1 as usize]) {
                                clamp_bad = true;
                            }
                            let at = ie.at.clamp(c.lo, c.hi) - c.lo + o;
                            moved.push((at, ie.side, (ie.token.lo - c.lo + o, ie.token.hi - c.lo + o), ie.pieces.clone(), (1 + pi, ie.at, ie.rank)));
                        }
                    }
                    _ => unreachable!(),
                }
            }
            let grow = new.len() as i64 - hi as i64;
            new.extend_from_slice(&pre[hi as usize..]);
            let shift = |x: u64| if x <= lo { x } else { (x as i64 + grow) as u64 };
            for ie in &inss {
                if ie.token.hi <= lo || ie.token.lo >= hi {
                    let ok = ie.at < lo
                        || ie.at > hi
                        || (ie.side == Side::After && ie.at == lo)
                        || (ie.side == Side::Before && ie.at == hi);
                    if !ok {
                        skip = true;
                    }
                    let key = (if ie.at <= lo { 0 } else { usize::MAX }, ie.at, ie.rank);
                    moved.push((shift(ie.at), ie.side, (shift(ie.token.lo), shift(ie.token.hi)), ie.pieces.clone(), key));
                }
            }
            if skip {
                bump(format!("{kind} skipped: an offset inside the range"), &mut stats);
                continue;
            }
            let carried = moved.iter().any(|m| m.4 .0 != 0 && m.4 .0 != usize::MAX);
            moved.sort_by_key(|m| (m.0, m.1, m.4));
            // One offset holding insertions whose claim order (source
            // offset, side, rank) differs from the root's (side first): the
            // rearranged root cannot write the copies' order.
            let inexpressible = moved.windows(2).any(|w| {
                let outside = |k: usize| k == 0 || k == usize::MAX;
                w[0].0 == w[1].0
                    && (w[0].4 .1, w[0].1, w[0].4 .2) > (w[1].4 .1, w[1].1, w[1].4 .2)
                    && (w[0].4 .0 == w[1].4 .0 || outside(w[0].4 .0) || outside(w[1].4 .0))
            });
            if inexpressible {
                bump(format!("{kind} skipped: a clamp merges two offsets of one gap"), &mut stats);
                continue;
            }
            let mut root_ins = Vec::new();
            for (i, mv) in moved.iter().enumerate() {
                let rank = moved[..i].iter().filter(|p| (p.0, p.1) == (mv.0, mv.1)).count() as u32;
                root_ins.push(ins_in(0, mv.0, mv.1, rank, mv.2, mv.3.clone()));
            }
            let copy = image(files, vec![rep_in(0, lo, hi, pieces.clone())], inss.clone(), A);
            let tag = if carried { kind.to_string() } else { format!("{kind} (none carried)") };
            if clamp_bad {
                match copy {
                    Err(e) => bump(format!("{tag} clamp refused: {}", short(&e)), &mut stats),
                    Ok((post, _)) => problems.push(format!("case {case} {kind}: clamp across non-blank accepted: {:?}", String::from_utf8_lossy(&post))),
                }
                continue;
            }
            let root = image(&[(A, &new)], vec![], root_ins, A);
            match (&root, &copy) {
                (Ok(a), Ok(b)) => {
                    if a == b {
                        bump(format!("{tag} identical"), &mut stats);
                    } else if norm(&a.0) == norm(&b.0) && a.1.len() == b.1.len() {
                        bump(format!("{tag} same up to indentation and line-ending style"), &mut stats);
                        let dir = out_dir();
                        let cname = format!("r{case:05}-{kind}-{}", stats.values().sum::<usize>());
                        write(&dir, &cname, "root.cc", &a.0);
                        write(&dir, &cname, "w0-rearranged.cc", &b.0);
                        for ie in &inss {
                            let t = text_of(ie);
                            for i in (0..b.0.len()).filter(|&i| b.0[i..].starts_with(&t)) {
                                if !at_bol(&b.0[..i]) {
                                    problems.push(format!("case {case} {kind}: text {:?} joined: {:?}", String::from_utf8_lossy(&t), String::from_utf8_lossy(&b.0)));
                                }
                            }
                        }
                    } else {
                        bump(format!("{tag} DIFFERS"), &mut stats);
                        problems.push(format!(
                            "case {case} {kind} {subs:?} order {order:?} mid {mid:?}:\n ins  {:?}\n pre  {:?}\n new  {:?}\n root {:?}\n copy {:?}",
                            inss.iter().map(|e| (e.at, e.side, e.rank, e.token.lo, e.token.hi, String::from_utf8_lossy(&text_of(e)).into_owned())).collect::<Vec<_>>(),
                            String::from_utf8_lossy(&pre),
                            String::from_utf8_lossy(&new),
                            String::from_utf8_lossy(&a.0),
                            String::from_utf8_lossy(&b.0)
                        ));
                    }
                }
                (Err(a), Err(b)) => bump(format!("{tag} both refused: {} / {}", short(a), short(b)), &mut stats),
                (Ok(_), Err(b)) => bump(format!("{tag} copy only refused: {}", short(b)), &mut stats),
                (Err(a), Ok((post, _))) if a.contains("its bound token lies inside a comment, a literal or a token") => {
                    // The edit joins a bound token to the text next to it:
                    // the rearranged root refuses under §4.2; listed for audit.
                    bump(format!("{tag} root only refused, the edit joins a bound token"), &mut stats);
                    eprintln!("JOIN5 case {case} {kind} {subs:?} order {order:?} mid {mid:?}:\n new  {:?}\n copy {:?}", String::from_utf8_lossy(&new), String::from_utf8_lossy(post));
                }
                (Err(a), Ok((post, _))) => {
                    bump(format!("{tag} ROOT ONLY REFUSED: {}", short(a)), &mut stats);
                    problems.push(format!(
                        "case {case} {kind} {subs:?} order {order:?} mid {mid:?}: root refused ({a}), copy accepted:\n ins {:?}\n pre  {:?}\n new  {:?}\n copy {:?}",
                        inss.iter().map(|e| (e.at, e.side, e.rank, e.token.lo, e.token.hi, String::from_utf8_lossy(&text_of(e)).into_owned())).collect::<Vec<_>>(),
                        String::from_utf8_lossy(&pre),
                        String::from_utf8_lossy(&new),
                        String::from_utf8_lossy(post)
                    ));
                }
            }
        }
        // Single-token copies into a context.
        for _ in 0..2 {
            let bound: Vec<(u64, u64)> = inss
                .iter()
                .map(|e| (e.token.lo, e.token.hi))
                .filter(|&(lo, _)| pre[lo as usize] != b'R')
                .collect();
            if bound.is_empty() {
                break;
            }
            let (lo, hi) = bound[r.n(bound.len() as u64) as usize];
            let (kind, open, close) = *[
                ("into-define", "\n#define ZZ5 ", "\n"),
                ("into-if", "\n#if ", "\n#endif\n"),
                ("into-block", " /* ", " */ "),
                ("into-line", " // ", "\n"),
                ("into-string", " \"", "\" "),
                ("into-char", " '", "' "),
                ("into-raw", " R\"q(", ")q\" "),
                ("into-u8", " u8\"", "\" "),
            ]
            .get(r.n(8) as usize)
            .unwrap();
            let pieces = vec![Piece::Literal(open.as_bytes().to_vec()), cp(lo, hi), Piece::Literal(close.as_bytes().to_vec())];
            match image(files, vec![rep_in(0, lo, hi, pieces)], inss.clone(), A) {
                Err(e) => bump(format!("{kind} refused: {}", short(&e)), &mut stats),
                Ok((post, _)) => {
                    bump(format!("{kind} ACCEPTED"), &mut stats);
                    problems.push(format!(
                        "case {case} {kind} ({lo}, {hi}): accepted with a carried insertion:\n pre  {:?}\n copy {:?}",
                        String::from_utf8_lossy(&pre),
                        String::from_utf8_lossy(&post)
                    ));
                }
            }
        }
    }
    for (k, v) in &stats {
        eprintln!("STAT5 {k}: {v}");
    }
    problems.sort_by_key(|p| !p.contains("root refused"));
    for p in problems.iter().take(30) {
        eprintln!("PROBLEM5 {p}");
    }
    eprintln!("PROBLEMS5 {}", problems.len());
    assert!(problems.is_empty(), "{} problems", problems.len());
}
