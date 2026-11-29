//! Review-B probes for WP-174 FR1 (W1, decision 7, S1). Not part of the PR.

#![forbid(unsafe_code)]
#![allow(clippy::all, clippy::pedantic)]

use std::collections::{BTreeMap, BTreeSet};
use std::io;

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

fn mk_set(pre: &[u8], mut edits: Vec<Edit>, mut insertions: Vec<InsertEdit>) -> Option<(EditSet, Digest, Mem)> {
    edits.sort_by_key(|e| (e.file, e.lo, e.hi));
    insertions.sort_by_key(|e| (e.file, e.at, e.side, e.rank));
    let set = EditSet {
        scheme: SCHEME,
        plan: d(1),
        round: 1,
        transform: d(2),
        basis: d(3),
        state: SetState::Accepted,
        files: vec![FileRef { path: b"/src/a.cc".to_vec(), size: pre.len() as u64, content: content_digest(pre) }],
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
    if set.validate().is_err() {
        return None;
    }
    let id = formats::content_id(&set.to_bytes()).ok()?;
    let mem = Mem(BTreeMap::from([(b"/src/a.cc".to_vec(), pre.to_vec())]));
    Some((set, id, mem))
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

fn cp(lo: u64, hi: u64) -> Piece {
    Piece::Copy(Place { file: 0, lo, hi })
}
fn lit(s: &str) -> Piece {
    Piece::Literal(s.as_bytes().to_vec())
}
fn sp(k: u8, s: &str) -> Piece {
    Piece::Spelled { key: d(k), text: s.as_bytes().to_vec() }
}

fn run(pre: &str, edits: Vec<Edit>, insertions: Vec<InsertEdit>) -> (String, Vec<(usize, usize, u8)>) {
    let (set, id, mem) = mk_set(pre.as_bytes(), edits, insertions).expect("valid set");
    let built = build(&set, id, &mem).unwrap_or_else(|e| panic!("build: {e:?}"));
    let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
    let obs = built.overlay.spellings.iter().map(|o| (o.lo as usize, o.hi as usize, o.key.0[0])).collect();
    (post, obs)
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

// ---------------------------------------------------------------- Q1: W1

#[test]
fn zzb_w1_exact_and_neighbourhood() {
    let pre = "aa bb cc;\nXX;\nYY;\nZZ;\nWW;\n";
    // offsets: aa 0..2, bb 3..5, cc 6..8, XX 10..12, YY 14..16, ZZ 18..20, WW 22..24
    let insb = || ins(3, Side::Before, 0, (3, 5), vec![sp(9, "INS")]);
    let mut report = Vec::new();
    let mut fails = Vec::new();
    let mut case = |name: &str, edits: Vec<Edit>, inss: Vec<InsertEdit>, want_ins: usize| {
        let (post, obs) = run(pre, edits, inss);
        let n = post.matches("INS").count();
        report.push(format!("{name}: {n} INS (want {want_ins}) {post:?}"));
        if n != want_ins {
            fails.push(format!("{name}: {n} INS, want {want_ins}: {post:?}"));
        }
        if let Err(e) = exact(&post, &obs, &[(9, "INS")]) {
            fails.push(format!("{name}: {e}"));
        }
    };
    // exact W1, without and with the unrelated X
    case("w1-no-x", vec![rep(3, 5, vec![lit("zz")]), rep(10, 12, vec![cp(0, 8)])], vec![insb()], 1);
    case("w1-with-x", vec![rep(3, 5, vec![lit("zz")]), rep(10, 12, vec![cp(0, 8)]), rep(14, 16, vec![cp(3, 5)])], vec![insb()], 2);
    // copy of a copy: Z copies "XX;" (10..13) which carries Y = rep(10,12, copy 0..8)
    case(
        "copy-of-copy",
        vec![rep(3, 5, vec![lit("zz")]), rep(10, 12, vec![cp(0, 8)]), rep(14, 16, vec![cp(9, 13)])],
        vec![insb()],
        2,
    );
    case(
        "copy-of-copy+x",
        vec![rep(3, 5, vec![lit("zz")]), rep(10, 12, vec![cp(0, 8)]), rep(14, 16, vec![cp(9, 13)]), rep(18, 20, vec![cp(3, 5)])],
        vec![insb()],
        3,
    );
    // depth-2 inner copy: m restates bb through its own copy
    case(
        "inner-copy-depth2",
        vec![rep(3, 5, vec![lit("<"), cp(3, 5)]), rep(10, 12, vec![cp(0, 8)]), rep(14, 16, vec![cp(9, 13)])],
        vec![insb()],
        3,
    );
    case(
        "inner-copy-depth2+x",
        vec![rep(3, 5, vec![lit("<"), cp(3, 5)]), rep(10, 12, vec![cp(0, 8)]), rep(14, 16, vec![cp(9, 13)]), rep(18, 20, vec![cp(3, 5)])],
        vec![insb()],
        4,
    );
    // m inside a copied wider edit, whose own copy restates bb
    case(
        "inner-copy-of-nested",
        vec![rep(0, 8, vec![cp(0, 8)]), rep(3, 5, vec![lit("<"), cp(3, 5)]), rep(10, 12, vec![cp(0, 8)])],
        vec![insb()],
        2,
    );
    // two edits copying the same source range
    case("two-copies-same-range", vec![rep(3, 5, vec![lit("zz")]), rep(10, 12, vec![cp(0, 8)]), rep(14, 16, vec![cp(0, 8)])], vec![insb()], 2);
    case(
        "two-copies-same-range+x",
        vec![rep(3, 5, vec![lit("zz")]), rep(10, 12, vec![cp(0, 8)]), rep(14, 16, vec![cp(0, 8)]), rep(18, 20, vec![cp(3, 5)])],
        vec![insb()],
        3,
    );
    // two edits copying the same range, one of them inside a replaced edit that is itself copied
    case(
        "copy-of-replaced-copier",
        vec![rep(3, 5, vec![lit("zz")]), rep(10, 14, vec![lit("q;\n")]), rep(10, 12, vec![cp(0, 8)]), rep(18, 20, vec![cp(10, 14)])],
        vec![insb()],
        1,
    );
    // insertion at a copy's exact edge, before and after (no replace on the token)
    case("edge-before", vec![rep(10, 12, vec![cp(3, 5)])], vec![insb()], 2);
    case(
        "edge-after",
        vec![rep(10, 12, vec![cp(3, 5)])],
        vec![ins(5, Side::After, 0, (3, 5), vec![sp(9, "INS")])],
        2,
    );
    case(
        "edge-before-gap",
        vec![rep(10, 12, vec![cp(3, 8)])],
        vec![ins(2, Side::Before, 0, (3, 5), vec![sp(9, "INS")])],
        2,
    );
    case(
        "edge-after-gap",
        vec![rep(10, 12, vec![cp(0, 5)])],
        vec![ins(6, Side::After, 0, (3, 5), vec![sp(9, "INS")])],
        2,
    );
    // site in a copy of an edit that is itself replaced (the copy carries m, m is replaced at root by nothing else)
    case(
        "site-in-copy-of-replaced",
        vec![rep(0, 10, vec![lit("gone;\n")]), rep(3, 5, vec![lit("zz")]), rep(10, 12, vec![cp(0, 8)]), rep(14, 16, vec![cp(3, 5)])],
        vec![insb()],
        2,
    );
    eprintln!("{}", report.join("\n"));
    assert!(fails.is_empty(), "W1 neighbourhood:\n{}", fails.join("\n"));
}

// --------------------------------------------- generated sets, independent oracles

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

type R = (u64, u64);
fn within(a: R, b: R) -> bool {
    b.0 <= a.0 && a.1 <= b.1
}

struct Oracle<'a> {
    edits: &'a [Edit],
    ins: &'a [InsertEdit],
}

impl Oracle<'_> {
    fn er(&self, e: usize) -> R {
        (self.edits[e].lo, self.edits[e].hi)
    }
    fn copies(&self, node: usize) -> Vec<R> {
        let pieces = if node < self.edits.len() { &self.edits[node].pieces } else { &self.ins[node - self.edits.len()].pieces };
        pieces.iter().filter_map(|p| if let Piece::Copy(pl) = p { Some((pl.lo, pl.hi)) } else { None }).collect()
    }
    fn carried_root(&self) -> Vec<usize> {
        (0..self.edits.len()).filter(|&e| !(0..self.edits.len()).any(|f| f != e && within(self.er(e), self.er(f)))).collect()
    }
    fn carried_copy(&self, c: R) -> Vec<usize> {
        let inner: Vec<usize> = (0..self.edits.len()).filter(|&e| within(self.er(e), c) && self.er(e) != c).collect();
        inner.iter().copied().filter(|&e| !inner.iter().any(|&f| f != e && within(self.er(e), self.er(f)))).collect()
    }
    fn carries(&self, c: R, i: usize) -> bool {
        let ie = &self.ins[i];
        let tok = (ie.token.lo, ie.token.hi);
        if !within(tok, c) {
            return false;
        }
        let carried = self.carried_copy(c);
        if carried.iter().any(|&m| self.edits[m].lo < ie.at && ie.at < self.edits[m].hi) {
            return false;
        }
        !carried.iter().any(|&m| within(tok, self.er(m)) && self.copies(m).iter().any(|&c2| within(tok, c2)))
    }
    fn carried_anywhere(&self, i: usize) -> bool {
        (0..self.edits.len() + self.ins.len()).any(|n| self.copies(n).iter().any(|&c| self.carries(c, i)))
    }
    fn root_emits(&self, i: usize) -> bool {
        let ie = &self.ins[i];
        let tok = (ie.token.lo, ie.token.hi);
        let roots = self.carried_root();
        if roots.iter().any(|&m| self.edits[m].lo < ie.at && ie.at < self.edits[m].hi) {
            return false;
        }
        !(roots.iter().any(|&m| within(tok, self.er(m))) && self.carried_anywhere(i))
    }
    fn add(a: &mut [u64], b: &[u64]) {
        for (x, y) in a.iter_mut().zip(b) {
            *x += y;
        }
    }
    fn node(&self, n: usize, depth: usize) -> Vec<u64> {
        assert!(depth < 64);
        let mut v = vec![0; self.ins.len()];
        for c in self.copies(n) {
            let carried = self.carried_copy(c);
            let emits: Vec<usize> = (0..self.ins.len()).filter(|&i| self.carries(c, i)).collect();
            Self::add(&mut v, &self.text(&carried, &emits, depth + 1));
        }
        v
    }
    fn text(&self, carried: &[usize], emits: &[usize], depth: usize) -> Vec<u64> {
        let mut v = vec![0; self.ins.len()];
        for &i in emits {
            v[i] += 1;
            Self::add(&mut v, &self.node(self.edits.len() + i, depth));
        }
        for &m in carried {
            Self::add(&mut v, &self.node(m, depth));
        }
        v
    }
    fn total(&self) -> Vec<u64> {
        let emits: Vec<usize> = (0..self.ins.len()).filter(|&i| self.root_emits(i)).collect();
        self.text(&self.carried_root(), &emits, 0)
    }
}

fn gen_pre(crlf: bool) -> String {
    let s = "t00 t01 t02;\n  t03 t04;\n\tt05 t06;\nt07 t08;\n";
    if crlf { s.replace('\n', "\r\n") } else { s.to_string() }
}

#[test]
fn zzb_generated_travel_counts_and_obligations() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let mut stats: BTreeMap<&str, u64> = BTreeMap::new();
    let mut fails: BTreeMap<&str, (u64, String)> = BTreeMap::new();
    let mut fail = |k: &'static str, msg: String| {
        let e = fails.entry(k).or_insert((0, msg));
        e.0 += 1;
    };
    for round in 0..40000u32 {
        let pre = gen_pre(round % 5 == 4);
        let b = pre.as_bytes();
        // tokens: t\d\d and ';'
        let mut toks: Vec<R> = Vec::new();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b't' {
                toks.push((i as u64, i as u64 + 3));
                i += 3;
            } else if b[i] == b';' {
                toks.push((i as u64, i as u64 + 1));
                i += 1;
            } else {
                i += 1;
            }
        }
        let mut cands: Vec<R> = Vec::new();
        for a in 0..toks.len() {
            for z in a..(a + 3).min(toks.len()) {
                cands.push((toks[a].0, toks[z].1));
            }
            if toks[a].0 > 0 {
                cands.push((toks[a].0 - 1, toks[a].1));
            }
        }
        let mut ls = 0usize;
        for (j, &c) in b.iter().enumerate() {
            if c == b'\n' {
                cands.push((ls as u64, j as u64 + 1));
                ls = j + 1;
            }
        }
        cands.sort();
        cands.dedup();
        let mut k = 0u8;
        let mut keys: Vec<(u8, String)> = Vec::new();
        let mut key = |pfx: char, keys: &mut Vec<(u8, String)>| -> (u8, String) {
            k += 1;
            let t = format!("{pfx}{k:03}");
            keys.push((k, t.clone()));
            (k, t)
        };
        let mut edits = Vec::new();
        let mut used = BTreeSet::new();
        for _ in 0..rng.below(5) {
            let r = cands[rng.below(cands.len())];
            if !used.insert(r) {
                continue;
            }
            let mut pieces = Vec::new();
            for _ in 0..(1 + rng.below(3)) {
                match rng.below(5) {
                    0 => pieces.push(lit("x")),
                    1 => {
                        let (kk, t) = key('R', &mut keys);
                        pieces.push(Piece::Spelled { key: d(kk), text: t.into_bytes() });
                    }
                    2 => {
                        let (kk, t) = key('J', &mut keys);
                        pieces.push(Piece::Identifier { text: t.into_bytes(), key: Some(d(kk)) });
                    }
                    _ => {
                        let c = cands[rng.below(cands.len())];
                        pieces.push(cp(c.0, c.1));
                    }
                }
            }
            edits.push(rep(r.0, r.1, pieces));
        }
        let mut insertions = Vec::new();
        let mut ins_marker: Vec<String> = Vec::new();
        let mut sites = BTreeSet::new();
        for _ in 0..(1 + rng.below(4)) {
            let ti = rng.below(toks.len());
            let t = toks[ti];
            let side = if rng.below(2) == 0 { Side::Before } else { Side::After };
            let at = match side {
                Side::Before => {
                    if rng.below(2) == 0 || ti == 0 { t.0 } else { toks[ti - 1].1 }
                }
                Side::After => {
                    if rng.below(2) == 0 || ti + 1 == toks.len() { t.1 } else { toks[ti + 1].0 }
                }
            };
            let rank = rng.below(2) as u32;
            if !sites.insert((at, side, rank)) {
                continue;
            }
            let (kk, txt) = key('I', &mut keys);
            let mut pieces = vec![Piece::Spelled { key: d(kk), text: txt.clone().into_bytes() }];
            if rng.below(3) == 0 {
                pieces.push(lit(";"));
            }
            if rng.below(4) == 0 {
                let c = cands[rng.below(cands.len())];
                pieces.push(cp(c.0, c.1));
            }
            if rng.below(4) == 0 {
                let (kk, t) = key('J', &mut keys);
                pieces.push(Piece::Identifier { text: t.into_bytes(), key: Some(d(kk)) });
            }
            ins_marker.push(txt);
            insertions.push(ins(at, side, rank, t, pieces));
        }
        let Some((set, id, mem)) = mk_set(b, edits, insertions) else {
            *stats.entry("invalid").or_default() += 1;
            continue;
        };
        let built = match build(&set, id, &mem) {
            Ok(x) => x,
            Err(_) => {
                *stats.entry("build refused").or_default() += 1;
                continue;
            }
        };
        *stats.entry("built").or_default() += 1;
        if !set.edits.is_empty() && set.edits.iter().any(|e| e.pieces.iter().any(|p| matches!(p, Piece::Copy(_)))) {
            *stats.entry("built with a replace copy").or_default() += 1;
        }
        let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
        // markers in insertion order of the sorted set
        let marker_of = |ie: &InsertEdit| -> String {
            if let Some(Piece::Spelled { text, .. }) = ie.pieces.first() { String::from_utf8(text.clone()).unwrap() } else { unreachable!() }
        };
        let _ = &ins_marker;
        // decision 7: obligations exactly the occurrences of every key text
        let obs: Vec<(usize, usize, u8)> = built.overlay.spellings.iter().map(|o| (o.lo as usize, o.hi as usize, o.key.0[0])).collect();
        let keyrefs: Vec<(u8, &str)> = keys.iter().map(|(k, t)| (*k, t.as_str())).collect();
        if let Err(e) = exact(&post, &obs, &keyrefs) {
            fail("decision7: obligation != text", format!("{e}\nset: {:?}\n{:?}", set.edits, set.insertions.edits));
        }
        // oracle B: reference travel interpreter (counts per insertion)
        let oracle = Oracle { edits: &set.edits, ins: &set.insertions.edits };
        let want = oracle.total();
        for (i, ie) in set.insertions.edits.iter().enumerate() {
            let m = marker_of(ie);
            let got = post.matches(m.as_str()).count() as u64;
            if got != want[i] {
                let k = if got < want[i] { "oracleB: fewer emissions (lost)" } else { "oracleB: more emissions" };
                fail(k, format!("{m}: got {got} want {}\npost={post:?}\nedits={:?}\nins={:?}", want[i], set.edits, set.insertions.edits));
            }
            if got == 0 {
                fail("insertion absent from post-image", format!("{m}\npost={post:?}\nedits={:?}\nins={:?}", set.edits, set.insertions.edits));
            }
            // oracle A: token untouched by any edit -> one emission per token text occurrence
            let span = (ie.at.min(ie.token.lo), ie.at.max(ie.token.hi));
            let clear = set.edits.iter().all(|e| !(e.lo < span.1 && span.0 < e.hi) && !(e.lo < ie.at && ie.at < e.hi));
            let ttoks: Vec<R> = toks.iter().copied().filter(|t| t.1 - t.0 == 3).collect();
            let cuts = |x: u64| ttoks.iter().any(|t| t.0 < x && x < t.1);
            let mut bounds: Vec<u64> = Vec::new();
            for e in &set.edits {
                bounds.extend([e.lo, e.hi]);
                for p in &e.pieces { if let Piece::Copy(pl) = p { bounds.extend([pl.lo, pl.hi]); } }
            }
            for e in &set.insertions.edits {
                for p in &e.pieces { if let Piece::Copy(pl) = p { bounds.extend([pl.lo, pl.hi]); } }
            }
            let no_cut = !bounds.iter().any(|&x| cuts(x));
            if clear && no_cut && ie.token.hi - ie.token.lo == 3 {
                *stats.entry("oracleA cases").or_default() += 1;
                let tt = &pre[ie.token.lo as usize..ie.token.hi as usize];
                let n = post.matches(tt).count() as u64;
                if n != got {
                    fail("oracleA: emissions != token occurrences", format!("{m} on {tt}: {got} vs {n}\npost={post:?}\nedits={:?}\nins={:?}", set.edits, set.insertions.edits));
                }
            }
            // own line: every emission starts its line (after [ \t]*), and the previous line is not spliced
            for (pos, _) in post.match_indices(m.as_str()) {
                let ls = post[..pos].rfind('\n').map_or(0, |j| j + 1);
                if !post[ls..pos].bytes().all(|c| c == b' ' || c == b'\t') {
                    fail("own line: insertion after code on its line", format!("{m}\npost={post:?}\nedits={:?}\nins={:?}", set.edits, set.insertions.edits));
                }
            }
        }
    }
    eprintln!("zzb stats: {stats:?}");
    for (k, (n, ex)) in &fails {
        eprintln!("FAIL {k}: {n} cases; first:\n{ex}\n");
    }
    assert!(stats.get("built").copied().unwrap_or(0) > 2000);
    assert!(fails.is_empty(), "failures: {:?}", fails.keys().collect::<Vec<_>>());
}

// ---------------------------------------------------------------- Q2: decision 7 around the inserted EOL

#[test]
fn zzb_eol_before_inside_after_spelled() {
    let mut fails = Vec::new();
    let mut chk = |name: &str, pre: &str, edits: Vec<Edit>, inss: Vec<InsertEdit>, keys: &[(u8, &str)]| {
        let (post, obs) = run(pre, edits, inss);
        eprintln!("{name}: {post:?} {obs:?}");
        if let Err(e) = exact(&post, &obs, keys) {
            fails.push(format!("{name}: {e}"));
        }
        let ls_ok = post.match_indices("INS").all(|(p, _)| {
            let ls = post[..p].rfind('\n').map_or(0, |j| j + 1);
            post[ls..p].bytes().all(|c| c == b' ' || c == b'\t')
        });
        if !ls_ok {
            fails.push(format!("{name}: INS not on own line: {post:?}"));
        }
    };
    let pre = "return foo;\nx = bar;\n";
    // foo 7..10, bar 16..19
    // EOL before a spelled piece: the expansion starts with an insertion whose first piece is spelled
    chk("before", pre, vec![rep(6, 10, vec![cp(6, 10)])], vec![ins(7, Side::Before, 0, (7, 10), vec![sp(1, "INS"), lit("();")])], &[(1, "INS")]);
    // EOL between a replace's spelled piece and a copy that starts with an insertion
    chk(
        "after-spelled-in-same-expansion",
        pre,
        vec![rep(6, 10, vec![sp(2, "SPA"), cp(7, 10)])],
        vec![ins(7, Side::Before, 0, (7, 10), vec![sp(1, "INS")])],
        &[(1, "INS"), (2, "SPA")],
    );
    // EOL inside a chain: Y = [spelled, copy of a line whose edit starts with an insertion]
    chk(
        "inside-chain",
        pre,
        vec![rep(6, 10, vec![cp(6, 10)]), rep(16, 19, vec![sp(3, "SPB"), cp(0, 11)])],
        vec![ins(7, Side::Before, 0, (7, 10), vec![sp(1, "INS"), sp(4, "SPC")])],
        &[(1, "INS"), (3, "SPB"), (4, "SPC")],
    );
    // EOL after a spelled piece: insertion after the token at the copy's end, then a spelled piece follows
    chk(
        "after-insertion-then-spelled",
        pre,
        vec![rep(7, 10, vec![cp(7, 10), sp(5, "SPD")])],
        vec![ins(10, Side::After, 0, (7, 10), vec![sp(1, "INS")])],
        &[(1, "INS"), (5, "SPD")],
    );
    // nested leading insertion propagated twice (expansion of an expansion), spliced after code
    chk(
        "propagated-twice",
        "foo;\nx = BAR; y = BAZ;\n",
        vec![rep(0, 3, vec![cp(0, 3)]), rep(9, 12, vec![cp(0, 3)]), rep(18, 21, vec![cp(9, 13)])],
        vec![ins(0, Side::Before, 0, (0, 3), vec![sp(1, "INS")])],
        &[(1, "INS")],
    );
    // CRLF
    chk("crlf", "return foo;\r\nx = bar;\r\n", vec![rep(6, 10, vec![cp(6, 10)])], vec![ins(7, Side::Before, 0, (7, 10), vec![sp(1, "INS")])], &[(1, "INS")]);
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

// ---------------------------------------------------------------- Q3: S1 shapes

#[test]
fn zzb_s1_shapes() {
    let mut out = Vec::new();
    let mut show = |name: &str, pre: &str, edits: Vec<Edit>, inss: Vec<InsertEdit>| -> String {
        let (post, _) = run(pre, edits, inss);
        out.push(format!("{name}: {pre:?} -> {post:?}"));
        post
    };
    let a = show("return-foo", "return foo;\n", vec![rep(6, 10, vec![cp(6, 10)])], vec![ins(7, Side::Before, 0, (7, 10), vec![sp(1, "g")])]);
    let b = show("x-eq-foo", "x = foo;\n", vec![rep(4, 7, vec![cp(4, 7)])], vec![ins(4, Side::Before, 0, (4, 7), vec![lit("g;")])]);
    let c = show("crlf", "x = foo;\r\n", vec![rep(4, 7, vec![cp(4, 7)])], vec![ins(4, Side::Before, 0, (4, 7), vec![lit("g;")])]);
    let first = show("first-byte", "foo;\n", vec![rep(0, 3, vec![cp(0, 3)])], vec![ins(0, Side::Before, 0, (0, 3), vec![lit("g;")])]);
    let cmt = show("after-comment", "/* c */ foo;\n", vec![rep(8, 11, vec![cp(8, 11)])], vec![ins(8, Side::Before, 0, (8, 11), vec![lit("g;")])]);
    let cmt_nl = show("after-multiline-comment", "/* c\n */foo;\n", vec![rep(8, 11, vec![cp(8, 11)])], vec![ins(8, Side::Before, 0, (8, 11), vec![lit("g;")])]);
    let ws = show("indent-ws", "  foo;\n", vec![rep(2, 5, vec![cp(2, 5)])], vec![ins(2, Side::Before, 0, (2, 5), vec![lit("g;")])]);
    let ws_root = show("indent-ws-root", "  foo;\n", vec![], vec![ins(2, Side::Before, 0, (2, 5), vec![lit("g;")])]);
    let splice = show("after-splice-copy", "x = \\\nfoo;\n", vec![rep(6, 9, vec![cp(6, 9)])], vec![ins(6, Side::Before, 0, (6, 9), vec![lit("g;")])]);
    let splice_root = show("after-splice-root", "x = \\\nfoo;\n", vec![], vec![ins(6, Side::Before, 0, (6, 9), vec![lit("g;")])]);
    let splice_crlf = show("after-splice-crlf-root", "x = \\\r\nfoo;\r\n", vec![], vec![ins(7, Side::Before, 0, (7, 10), vec![lit("g;")])]);
    eprintln!("{}", out.join("\n"));
    assert!(!a.contains("returng"));
    assert!(!b.starts_with("x = g;"));
    assert!(c.contains("\r\ng;\r\n"), "crlf {c:?}");
    assert_eq!(first, "g;\nfoo;\n");
    assert!(cmt.contains("*/ \ng;\n"), "{cmt:?}");
    assert!(cmt_nl.contains("*/\n g;\n"), "{cmt_nl:?}");
    eprintln!("ws copy vs root equal: {}", ws == ws_root);
    // own line after a backslash-newline: the inserted line is spliced onto `x = `
    let spliced = |p: &str| p.contains("\\\ng;") || p.contains("\\\r\ng;");
    eprintln!("splice copy spliced={} root spliced={} crlf spliced={}", spliced(&splice), spliced(&splice_root), spliced(&splice_crlf));
}

// ---------------------------------------------------------------- Q2 adjacent: dependent landings with insertions

#[test]
fn zzb_dependent_landings_with_insertions() {
    let pre = "int a;\nint b = foo(x);\n";
    let foo = pre.find("foo").unwrap() as u64;
    let (set, id, mem) = mk_set(
        pre.as_bytes(),
        vec![rep(foo, foo + 3, vec![Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() }])],
        vec![ins(0, Side::Before, 0, (0, 3), vec![lit("using n::y;")])],
    )
    .unwrap();
    let built = build(&set, id, &mem).unwrap();
    let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
    let dl = slip_model::landings::dependent_landings(&set).unwrap();
    let got: Vec<String> = dl.iter().map(|l| post.get(l.lo as usize..l.hi as usize).unwrap_or("<oob>").to_string()).collect();
    eprintln!("dependent: post={post:?} landings={:?} text at landings={got:?}", dl.iter().map(|l| (l.lo, l.hi)).collect::<Vec<_>>());
    // a dependent piece inside an insertion
    let (set2, id2, mem2) = mk_set(
        pre.as_bytes(),
        vec![],
        vec![ins(7, Side::Before, 0, (7, 10), vec![lit("auto c = "), Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() }, lit("(x);")])],
    )
    .unwrap();
    let built2 = build(&set2, id2, &mem2).unwrap();
    let post2 = String::from_utf8(built2.blobs[0].1.clone()).unwrap();
    let dl2 = slip_model::landings::dependent_landings(&set2).unwrap();
    eprintln!("dependent in insertion: post={post2:?} landings={}", dl2.len());
    assert!(got.iter().all(|t| t == "bar"), "a dependent landing misses its text: {got:?} in {post:?}");
    assert_eq!(dl2.len(), post2.matches("bar").count(), "a dependent piece in an insertion has no landing");
}

#[test]
fn zzb_dependent_landings_copy_path() {
    // same as above, plus an unrelated copy so the non-fast path runs
    let pre = "int a;\nint b = foo(x);\nSLOT;\n";
    let foo = pre.find("foo").unwrap() as u64;
    let slot = pre.find("SLOT").unwrap() as u64;
    let (set, id, mem) = mk_set(
        pre.as_bytes(),
        vec![
            rep(foo, foo + 3, vec![Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() }]),
            rep(slot, slot + 4, vec![cp(0, 5)]),
        ],
        vec![ins(0, Side::Before, 0, (0, 3), vec![lit("using n::y;")])],
    )
    .unwrap();
    let built = build(&set, id, &mem).unwrap();
    let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
    let r = std::panic::catch_unwind(|| slip_model::landings::dependent_landings(&set).unwrap());
    match r {
        Ok(dl) => {
            let got: Vec<String> = dl.iter().map(|l| post.get(l.lo as usize..l.hi as usize).unwrap_or("<oob>").to_string()).collect();
            eprintln!("copy path: post={post:?} landings={:?} text={got:?}", dl.iter().map(|l| (l.lo, l.hi)).collect::<Vec<_>>());
            assert!(got.iter().all(|t| t == "bar"), "dependent landing misses its text: {got:?}");
        }
        Err(_) => panic!("dependent_landings panicked on the copy path"),
    }
}

#[test]
fn zzb_dependent_piece_in_insertion_has_no_landing() {
    let pre = "int a;\nint b = foo(x);\n";
    let (set, id, mem) = mk_set(
        pre.as_bytes(),
        vec![],
        vec![ins(7, Side::Before, 0, (7, 10), vec![lit("auto c = "), Piece::Dependent { text: b"bar".to_vec(), was: b"foo".to_vec() }, lit("(x);")])],
    )
    .unwrap();
    let built = build(&set, id, &mem).unwrap();
    let post = String::from_utf8(built.blobs[0].1.clone()).unwrap();
    let dl = slip_model::landings::dependent_landings(&set).unwrap();
    eprintln!("dependent in insertion: post={post:?} landings={} spellings={}", dl.len(), built.overlay.spellings.len());
    assert_eq!(dl.len(), post.matches("bar").count(), "a dependent piece in an insertion has no landing");
}

/// handled_by_inner_copy: the inner copy must contain the whole token, and
/// every carried replace is consulted (not only the first).
#[test]
fn zzb_inner_copy_conjuncts() {
    let pre = "aa bb cc;\nXX;\nYY;\n";
    let insb = || ins(3, Side::Before, 0, (3, 5), vec![sp(9, "INS")]);
    // m's copy covers only the first byte of the token: it does not carry INS,
    // so both Y and Z must still carry it (root drops it).
    let (post, obs) = run(pre, vec![rep(3, 5, vec![cp(3, 4)]), rep(10, 12, vec![cp(0, 8)]), rep(14, 16, vec![cp(0, 8)])], vec![insb()]);
    eprintln!("partial inner copy: {post:?}");
    exact(&post, &obs, &[(9, "INS")]).unwrap();
    assert_eq!(post.matches("INS").count(), 2, "partial inner copy: {post:?}");
    // Y carries two replaces; the second restates bb through its own copy.
    let (post, obs) = run(pre, vec![rep(0, 2, vec![lit("x")]), rep(3, 5, vec![lit("<"), cp(3, 5)]), rep(10, 12, vec![cp(0, 8)])], vec![insb()]);
    eprintln!("second carried rep: {post:?}");
    exact(&post, &obs, &[(9, "INS")]).unwrap();
    assert_eq!(post.matches("INS").count(), 2, "second carried rep: {post:?}");
}
