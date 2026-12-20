#![allow(unused, clippy::all, clippy::pedantic)]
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
    if set.is_flat() && !set.has_edits() {
        return BTreeMap::new();
    }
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

// ---------------------------------------------------------------------------
// Review probe (round 2): the reviewer's wide I4 generator, re-run against the
// head, with switches the permanent test does not have:
//   ZZ_TRIALS, ZZ_SEED, ZZ_PASSES (default 3)
//   ZZ_NO_INS        no insertions in any pass
//   ZZ_INS_ALL       insertions in every pass (default: one pass in three)
//   ZZ_DEPTH2        edits nested two deep inside moved ranges
//   ZZ_PUNCT         punctuation tokens, so After(a) and Before(b) share an offset
//   ZZ_INS_PIECES    insertion text may hold copies and spelled pieces
// Checks per pass: bytes against sequential apply (through the real build),
// assert_i4 agreement, wire round trip, every earlier and new origin kept in
// live or cancelled provenance, insertion count of a settled one-pass set,
// and every cancelled record naming two passes.

fn env_on(name: &str) -> bool {
    std::env::var(name).is_ok()
}

fn zz_source(rng: &mut Rng, max_tokens: usize) -> Vec<u8> {
    if !env_on("ZZ_PUNCT") {
        return rand_source(rng, max_tokens);
    }
    let n = 1 + rng.range(max_tokens.max(1));
    let mut out = Vec::new();
    for i in 0..n {
        if i > 0 {
            let sep: &[u8] = match rng.range(6) {
                0 => b"\n",
                1 => b";",
                2 => b"(",
                3 => b"::",
                4 => b");",
                _ => b" ",
            };
            out.extend_from_slice(sep);
        }
        out.extend_from_slice(&rand_ident(rng, 4));
    }
    if rng.range(2) == 0 {
        out.push(b'\n');
    }
    out
}

fn zz_tokens(bytes: &[u8]) -> Vec<TokenRange> {
    let mut out = ident_tokens(bytes);
    if env_on("ZZ_PUNCT") {
        for (i, b) in bytes.iter().enumerate() {
            if b";():".contains(b) {
                out.push(TokenRange { lo: i as u64, hi: i as u64 + 1 });
            }
        }
        out.sort_by_key(|t| (t.lo, t.hi));
    }
    out
}

fn zz_copy(rng: &mut Rng, files: &[FileRef]) -> Option<Piece> {
    let nz: Vec<usize> = (0..files.len()).filter(|&i| files[i].size >= 1).collect();
    if nz.is_empty() {
        return None;
    }
    let f = nz[rng.range(nz.len())];
    let sz = files[f].size;
    let a = rng.range(sz as usize) as u64;
    let b = a + 1 + rng.range(((sz - a) as usize).min(8)) as u64;
    Some(Piece::Copy(Place { file: f as u64, lo: a, hi: b.min(sz) }))
}

fn zz_pieces(rng: &mut Rng, files: &[FileRef], allow_dep: bool) -> Vec<Piece> {
    let count = rng.range(4);
    let mut pieces = Vec::new();
    for _ in 0..count {
        match rng.range(7) {
            0 | 1 => push_coalesced(&mut pieces, Piece::Literal(rand_ident(rng, 5))),
            2 => push_coalesced(
                &mut pieces,
                Piece::Spelled { key: d((rng.range(5) + 1) as u8), text: rand_ident(rng, 4) },
            ),
            3 if allow_dep => push_coalesced(
                &mut pieces,
                Piece::Dependent { text: rand_ident(rng, 4), was: b"was".to_vec() },
            ),
            _ => {
                if let Some(c) = zz_copy(rng, files) {
                    push_coalesced(&mut pieces, c);
                }
            }
        }
    }
    pieces
}

fn zz_gen(
    rng: &mut Rng,
    round: u64,
    files: &[FileRef],
    file_bytes: &[Vec<u8>],
    with_inserts: bool,
) -> EditSet {
    let mut edits: Vec<Edit> = Vec::new();
    let mut inserts = Vec::new();
    let allow_dep = !with_inserts;
    let mut outers: Vec<(u64, u64, u64)> = Vec::new();
    for (fi, f) in files.iter().enumerate() {
        let sz = f.size;
        if sz == 0 {
            continue;
        }
        let mut cursor = 0u64;
        let mut tops: Vec<(u64, u64)> = Vec::new();
        for _ in 0..(1 + rng.range(4)) {
            if cursor >= sz {
                break;
            }
            let lo = cursor + rng.range(((sz - cursor) as usize).min(5)) as u64;
            if lo >= sz {
                break;
            }
            let hi = (lo + 1 + rng.range(((sz - lo) as usize).min(9)) as u64).min(sz);
            edits.push(make_edit(fi as u64, lo, hi, zz_pieces(rng, files, allow_dep)));
            tops.push((lo, hi));
            cursor = if rng.range(2) == 0 { hi } else { hi + 1 };
        }
        for &(lo, hi) in &tops {
            if hi - lo >= 3 && rng.range(2) == 0 {
                let a = lo + 1 + rng.range((hi - lo - 2) as usize) as u64;
                let b = a + 1 + rng.range((hi - a - 1).max(1) as usize) as u64;
                if b <= hi && (a, b) != (lo, hi) {
                    edits.push(make_edit(fi as u64, a, b, zz_pieces(rng, files, allow_dep)));
                    outers.push((fi as u64, lo, hi));
                    if env_on("ZZ_DEPTH2") && b - a >= 3 && rng.range(2) == 0 {
                        let x = a + 1 + rng.range((b - a - 2) as usize) as u64;
                        let y = x + 1 + rng.range((b - x - 1).max(1) as usize) as u64;
                        if y <= b && (x, y) != (a, b) {
                            edits.push(make_edit(fi as u64, x, y, zz_pieces(rng, files, allow_dep)));
                            if rng.range(2) == 0 {
                                outers.push((fi as u64, a, b));
                            }
                        }
                    }
                }
            }
        }
        if with_inserts {
            let toks = zz_tokens(&file_bytes[fi]);
            for _ in 0..rng.range(4) {
                if toks.is_empty() {
                    break;
                }
                let tok = toks[rng.range(toks.len())];
                let side = if rng.range(2) == 0 { Side::Before } else { Side::After };
                let at = if side == Side::Before { tok.lo } else { tok.hi };
                if tops.iter().any(|&(lo, hi)| (lo < at && at < hi) || (lo < tok.hi && tok.lo < hi)) {
                    continue;
                }
                let pieces = if env_on("ZZ_INS_PIECES") && rng.range(2) == 0 {
                    let p = zz_pieces(rng, files, false);
                    if p.is_empty() { vec![Piece::Literal(b"q;".to_vec())] } else { p }
                } else {
                    let mut t = rand_ident(rng, 4);
                    t.push(b';');
                    vec![Piece::Literal(t)]
                };
                let rank = inserts.len() as u32;
                inserts.push(make_insert(fi as u64, at, side, rank, tok, pieces));
            }
        }
    }
    for &(of, lo, hi) in &outers {
        for _ in 0..(1 + rng.range(2)) {
            let cands: Vec<usize> = (0..edits.len()).filter(|&i| edits[i].file != of).collect();
            if cands.is_empty() || rng.range(4) == 0 {
                continue;
            }
            let i = cands[rng.range(cands.len())];
            let at = rng.range(edits[i].pieces.len() + 1);
            edits[i].pieces.insert(at, Piece::Copy(Place { file: of, lo, hi }));
        }
    }
    make_set(round, files.to_vec(), edits, inserts)
}

fn zz_usable(set: &EditSet, files: &MemFiles) -> bool {
    set.validate().is_ok()
        && slip_model::landings::layout(set).is_ok()
        && build_flat(set, files).is_ok()
}

fn zz_image(set: &EditSet, base: &MemFiles) -> BTreeMap<Vec<u8>, Vec<u8>> {
    let mut map = base.0.clone();
    for (p, b) in apply_map(set, base) {
        map.insert(p, b);
    }
    map
}

type Key = (u64, Vec<u8>, u64, u64, Option<(u8, u32, u64, u64)>);

fn recorded(flat: &EditSet) -> std::collections::BTreeSet<Key> {
    let s = flat.flat.as_ref().unwrap();
    s.provenance
        .iter()
        .chain(&s.cancelled)
        .flat_map(|p| &p.origins)
        .map(|o| {
            (
                o.pass,
                flat.files[o.file as usize].path.clone(),
                o.lo,
                o.hi,
                o.insertion.map(|i| (i.side as u8, i.rank, i.token.lo, i.token.hi)),
            )
        })
        .collect()
}

fn show(m: &BTreeMap<Vec<u8>, Vec<u8>>) -> Vec<(String, String)> {
    m.iter()
        .map(|(k, v)| (String::from_utf8_lossy(k).into_owned(), String::from_utf8_lossy(v).into_owned()))
        .collect()
}

fn brief(set: &EditSet) -> String {
    format!(
        "files={:?} edits={:?} ins={:?}",
        set.files.iter().map(|f| String::from_utf8_lossy(&f.path).into_owned()).collect::<Vec<_>>(),
        set.edits.iter().map(|e| (e.file, e.lo, e.hi, &e.pieces)).collect::<Vec<_>>(),
        set.insertions
            .edits
            .iter()
            .map(|e| (e.file, e.at, e.side, e.rank, (e.token.lo, e.token.hi), &e.pieces))
            .collect::<Vec<_>>()
    )
}

#[test]
fn zz_wide_i4_round2() {
    let paths: Vec<Vec<u8>> = vec![b"/s/a.cc".to_vec(), b"/s/b.cc".to_vec(), b"/s/c.h".to_vec()];
    let trials: usize = std::env::var("ZZ_TRIALS").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
    let seed: u64 = std::env::var("ZZ_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0x5eed);
    let passes: usize = std::env::var("ZZ_PASSES").ok().and_then(|s| s.parse().ok()).unwrap_or(3);
    let no_ins = env_on("ZZ_NO_INS");
    let ins_all = env_on("ZZ_INS_ALL");
    let mut rng = Rng(seed);
    let mut stats: BTreeMap<String, usize> = BTreeMap::new();
    let mut failures: Vec<String> = Vec::new();
    let mut smallest: Option<(usize, String)> = None;
    for trial in 0..trials {
        let mut t0 = BTreeMap::new();
        for (i, p) in paths.iter().enumerate() {
            let b = if (trial + i) % 11 == 0 { Vec::new() } else { zz_source(&mut rng, 8) };
            t0.insert(p.clone(), b);
        }
        let t0m = MemFiles(t0.clone());
        let mut previous = t0m.clone();
        let mut base: Option<EditSet> = None;
        for pass in 1..=passes as u64 {
            let refs: Vec<FileRef> = paths.iter().map(|p| previous.file_ref(p)).collect();
            let bytes: Vec<Vec<u8>> = paths.iter().map(|p| previous.0[p].clone()).collect();
            let ins = !no_ins && (ins_all || rng.range(3) == 0);
            let es = zz_gen(&mut rng, pass, &refs, &bytes, ins);
            if !zz_usable(&es, &previous) {
                *stats.entry(format!("skip{pass}")).or_default() += 1;
                break;
            }
            *stats.entry(format!("tested{pass}")).or_default() += 1;
            if !es.insertions.edits.is_empty() {
                *stats.entry(format!("tested{pass}_ins")).or_default() += 1;
            }
            if es.edits.iter().flat_map(|e| &e.pieces).any(|p| matches!(p, Piece::Copy(_))) {
                *stats.entry(format!("tested{pass}_copy")).or_default() += 1;
            }
            let mut fail = |kind: &str, detail: String, stats: &mut BTreeMap<String, usize>| {
                *stats.entry(format!("FAIL{pass}_{kind}")).or_default() += 1;
                let size = es.edits.iter().map(|e| 2 + e.pieces.len() + (e.hi - e.lo) as usize).sum::<usize>()
                    + es.insertions.edits.len() * 3
                    + base.as_ref().map_or(0, |b| b.edits.iter().map(|e| 2 + e.pieces.len()).sum::<usize>())
                    + t0.values().map(|v| v.len()).sum::<usize>() / 4;
                let text = format!(
                    "trial {trial} pass {pass} {kind}: {detail}\n t0={:?}\n base={}\n es={}",
                    show(&t0),
                    base.as_ref().map_or("-".to_owned(), brief),
                    brief(&es)
                );
                if smallest.as_ref().is_none_or(|(s, _)| size < *s) {
                    smallest = Some((size, text.clone()));
                }
                if failures.len() < 8 {
                    failures.push(text);
                }
            };
            let flat = match &base {
                None => settle_to_flat(&es, 1, &t0m),
                Some(b) => flatten(b, &es, pass, &t0m),
            };
            let flat = match flat {
                Ok(f) => f,
                Err(e) => {
                    fail("compose_err", format!("{e:?}"), &mut stats);
                    break;
                }
            };
            if let Err(e) = flat.validate() {
                fail("invalid", e.to_string(), &mut stats);
                break;
            }
            match EditSet::from_bytes(&flat.to_bytes()) {
                Ok(dec) if dec == flat => {}
                _ => fail("wire", String::new(), &mut stats),
            }
            let seq = zz_image(&es, &previous);
            let got = zz_image(&flat, &t0m);
            if seq != got {
                fail(
                    "bytes",
                    format!("seq={:?} flat={:?} F={}", show(&seq), show(&got), brief(&flat)),
                    &mut stats,
                );
                break;
            }
            if let Some(b) = &base
                && let Err(e) = assert_i4(b, &es, &flat, &t0m)
            {
                fail("assert_i4_disagrees", format!("{e:?}"), &mut stats);
            }
            let have = recorded(&flat);
            for e in &es.edits {
                let k: Key = (pass, es.files[e.file as usize].path.clone(), e.lo, e.hi, None);
                if !have.contains(&k) {
                    fail("lost_new_edit_origin", format!("{k:?}"), &mut stats);
                }
            }
            for i in &es.insertions.edits {
                let k: Key = (
                    pass,
                    es.files[i.file as usize].path.clone(),
                    i.at,
                    i.at,
                    Some((i.side as u8, i.rank, i.token.lo, i.token.hi)),
                );
                if !have.contains(&k) {
                    fail("lost_new_insertion_origin", format!("{k:?}"), &mut stats);
                }
            }
            if let Some(b) = &base {
                for k in recorded(b) {
                    if !have.contains(&k) {
                        fail("lost_prior_origin", format!("{k:?}"), &mut stats);
                    }
                }
            } else if es.insertion_count() != flat.insertion_count() {
                fail(
                    "insertion_count",
                    format!("es {} flat {}", es.insertion_count(), flat.insertion_count()),
                    &mut stats,
                );
            }
            for c in &flat.flat.as_ref().unwrap().cancelled {
                let passes: std::collections::BTreeSet<u64> = c.origins.iter().map(|o| o.pass).collect();
                if passes.len() < 2 {
                    fail("cancelled_one_pass", format!("{:?}", c.origins), &mut stats);
                }
            }
            if !flat.flat.as_ref().unwrap().cancelled.is_empty() {
                *stats.entry(format!("tested{pass}_cancelled")).or_default() += 1;
            }
            previous = MemFiles(seq);
            base = Some(flat);
        }
    }
    eprintln!("STATS seed={seed:#x} trials={trials} {stats:?}");
    if let Some((n, s)) = &smallest {
        eprintln!("SMALLEST({n}) {s}");
    }
    for f in &failures {
        eprintln!("FAIL {f}");
    }
    assert!(failures.is_empty(), "{} failure kinds seen; stats {stats:?}", failures.len());
}

/// Review probe: a pass-2 copy of bytes that a pass-1 edit wrote. The copy's
/// destination is made of the pass-1 site (§8.7.1: subjects are the union of
/// all contributing edits). Kills the mutant that drops prov.merge in
/// slice_base_edit.
#[test]
fn zz_copy_of_pass1_text_keeps_writer_provenance() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"aa bb cc\n")]);
    let mut e1 = make_edit(0, 3, 5, vec![Piece::Literal(b"NN".to_vec())]);
    e1.subjects = vec![d(0x55)];
    let es1 = make_set(1, vec![t0.file_ref(b"/s/a.cc")], vec![e1], vec![]);
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let t1 = MemFiles(zz_image(&f1, &t0));
    assert_eq!(t1.0[b"/s/a.cc".as_slice()], b"aa NN cc\n");
    let es2 = make_set(
        2,
        vec![t1.file_ref(b"/s/a.cc")],
        vec![make_edit(0, 6, 8, vec![Piece::Copy(Place { file: 0, lo: 3, hi: 5 })])],
        vec![],
    );
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    assert_eq!(zz_image(&f2, &t0), zz_image(&es2, &t1));
    let i = f2.edits.iter().position(|e| e.lo == 6 && e.hi == 8).expect("destination edit");
    let prov = &f2.flat.as_ref().unwrap().provenance[i];
    eprintln!("destination pieces {:?} origins {:?} subjects {:?}", f2.edits[i].pieces, prov.origins, prov.subjects);
    assert!(prov.origins.iter().any(|o| o.pass == 1 && o.lo == 3 && o.hi == 5), "writer origin missing");
    assert!(prov.subjects.contains(&d(0x55)), "writer subject missing");
    assert!(f2.edits[i].subjects.contains(&d(0x55)), "edit subjects miss the writer");
}

/// Review probe (round 3): spec "A carried edit contributes its own sources in
/// place of the bytes it replaces". A pass-2 copy carries a pass-2 edit that
/// overwrites ALL of a pass-1 writer's bytes inside the copied range, so the
/// destination holds none of the writer's bytes and must not name it.
/// ZZ_VARIANT: with an unrelated insertion (settlement materializes the copy:
/// include_settled_writers) and without (composition slices the writer).
#[test]
fn zz_carried_overwrite_does_not_name_the_replaced_writer() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"aa bb cc dd\n"), (b"/s/b.cc", b"zz\n")]);
    let mut e1 = make_edit(0, 3, 5, vec![Piece::Literal(b"NN".to_vec())]);
    e1.subjects = vec![d(0x55)];
    let es1 = make_set(1, vec![t0.file_ref(b"/s/a.cc")], vec![e1], vec![]);
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let t1 = MemFiles(zz_image(&f1, &t0));
    assert_eq!(t1.0[b"/s/a.cc".as_slice()], b"aa NN cc dd\n");
    let insert = make_insert(1, 0, Side::Before, 0, TokenRange { lo: 0, hi: 2 }, vec![Piece::Literal(b"int ".to_vec())]);
    let mut bad = Vec::new();
    for (name, inserts) in [("no-insertion", vec![]), ("insertion", vec![insert])] {
        let mut nested = make_edit(0, 3, 5, vec![Piece::Literal(b"QQ".to_vec())]);
        nested.subjects = vec![d(0x66)];
        let mut dest = make_edit(0, 9, 11, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 8 })]);
        dest.subjects = vec![d(0x77)];
        let es2 = make_set(
            2,
            vec![t1.file_ref(b"/s/a.cc"), t1.file_ref(b"/s/b.cc")],
            vec![nested, dest],
            inserts,
        );
        let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
        let img = zz_image(&f2, &t0);
        assert_eq!(img, zz_image(&es2, &t1));
        assert_eq!(img[b"/s/a.cc".as_slice()], b"aa QQ cc aa QQ cc\n");
        let i = f2.edits.iter().position(|e| e.file == 0 && e.lo == 9 && e.hi == 11).expect("destination edit");
        let prov = &f2.flat.as_ref().unwrap().provenance[i];
        eprintln!("{name}: destination origins {:?} subjects {:?}", prov.origins, prov.subjects);
        if prov.origins.iter().any(|o| o.pass == 1) || prov.subjects.contains(&d(0x55)) {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "destination names the replaced pass-1 writer in: {bad:?}");
}
