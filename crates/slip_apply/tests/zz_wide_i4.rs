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
    set.flat = Some(FlatSet { provenance });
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
// Review probe: a wider I4 generator than the PR's (ES with Copy pieces,
// F with edits nested inside copy sources, copies whose source a later pass
// edits, three passes). Every case is filtered by validate + layout, then
// sequential and flattened images are built through the real `build`.

thread_local! { static NO_COPY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

fn rand_copy(rng: &mut Rng, files: &[FileRef]) -> Option<Piece> {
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

fn wide_pieces(rng: &mut Rng, files: &[FileRef], allow_dep: bool) -> Vec<Piece> {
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
                if NO_COPY.with(|c| c.get()) { continue; }
                if let Some(c) = rand_copy(rng, files) {
                    push_coalesced(&mut pieces, c);
                }
            }
        }
    }
    pieces
}

fn gen_wide(
    rng: &mut Rng,
    round: u64,
    files: &[FileRef],
    file_bytes: &[Vec<u8>],
    with_inserts: bool,
) -> EditSet {
    let mut edits: Vec<Edit> = Vec::new();
    let mut inserts = Vec::new();
    let with_inserts = with_inserts && std::env::var("ZZ_NO_INS").is_err();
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
            let hi = (lo + 1 + rng.range(((sz - lo) as usize).min(8)) as u64).min(sz);
            edits.push(make_edit(fi as u64, lo, hi, wide_pieces(rng, files, allow_dep)));
            tops.push((lo, hi));
            cursor = if rng.range(2) == 0 { hi } else { hi + 1 };
        }
        // Nested edits strictly inside a top edit (only visible where a copy carries them).
        for &(lo, hi) in &tops {
            if hi - lo >= 3 && rng.range(2) == 0 {
                let a = lo + 1 + rng.range((hi - lo - 2) as usize) as u64;
                let b = a + 1 + rng.range((hi - a - 1).max(1) as usize) as u64;
                if b <= hi && (a, b) != (lo, hi) {
                    edits.push(make_edit(fi as u64, a, b, wide_pieces(rng, files, allow_dep)));
                    outers.push((fi as u64, lo, hi));
                }
            }
        }
        if with_inserts {
            let toks = ident_tokens(&file_bytes[fi]);
            for _ in 0..rng.range(3) {
                if toks.is_empty() {
                    break;
                }
                let tok = toks[rng.range(toks.len())];
                let side = if rng.range(2) == 0 { Side::Before } else { Side::After };
                let at = if side == Side::Before { tok.lo } else { tok.hi };
                if tops.iter().any(|&(lo, hi)| (lo < at && at < hi) || (lo < tok.hi && tok.lo < hi)) {
                    continue;
                }
                let mut t = rand_ident(rng, 4);
                t.push(b';');
                let rank = inserts.len() as u32;
                inserts.push(make_insert(fi as u64, at, side, rank, tok, vec![Piece::Literal(t)]));
            }
        }
    }
    // Move: copy each outer range (with its nested edit) into an edit elsewhere,
    // sometimes into two destinations.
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

fn usable(set: &EditSet, files: &MemFiles) -> bool {
    set.validate().is_ok()
        && slip_model::landings::layout(set).is_ok()
        && build_flat(set, files).is_ok()
}

fn refs_and_bytes(set: &EditSet, t0: &MemFiles, all: &[Vec<u8>]) -> (Vec<FileRef>, Vec<Vec<u8>>, MemFiles) {
    let post = apply_map(set, t0);
    let mut map = t0.0.clone();
    for (p, b) in post {
        map.insert(p, b);
    }
    let mem = MemFiles(map);
    let refs: Vec<FileRef> = all.iter().map(|p| mem.file_ref(p)).collect();
    let bytes = all.iter().map(|p| mem.0[p].clone()).collect();
    (refs, bytes, mem)
}

fn image(set: &EditSet, base: &MemFiles) -> BTreeMap<Vec<u8>, Vec<u8>> {
    let mut map = base.0.clone();
    for (p, b) in apply_map(set, base) {
        map.insert(p, b);
    }
    map
}

#[test]
fn zz_wide_i4_generator() {
    let paths: Vec<Vec<u8>> = vec![b"/s/a.cc".to_vec(), b"/s/b.cc".to_vec(), b"/s/c.h".to_vec()];
    let trials: usize = std::env::var("ZZ_TRIALS").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
    let seed: u64 = std::env::var("ZZ_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0x5eed);
    let mut rng = Rng(seed);
    let mut stats: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut failures: Vec<String> = Vec::new();
    let mut best: Option<(usize, String)> = None;
    let mut best_err: Option<(usize, String)> = None;
    let mut lost_ex: Option<String> = None;
    for trial in 0..trials {
        let mut t0 = BTreeMap::new();
        for (i, p) in paths.iter().enumerate() {
            let b = if (trial + i) % 11 == 0 { Vec::new() } else { rand_source(&mut rng, 8) };
            t0.insert(p.clone(), b);
        }
        let t0m = MemFiles(t0.clone());
        let refs0: Vec<FileRef> = paths.iter().map(|p| t0m.file_ref(p)).collect();
        let bytes0: Vec<Vec<u8>> = paths.iter().map(|p| t0[p].clone()).collect();
        let ins1 = rng.range(3) == 0 && std::env::var("ZZ_NO_F_INS").is_err();
        let es1 = gen_wide(&mut rng, 1, &refs0, &bytes0, ins1);
        NO_COPY.with(|c| c.set(false));
        if !usable(&es1, &t0m) {
            *stats.entry("skip_es1").or_default() += 1;
            continue;
        }
        let f1 = match settle_to_flat(&es1, 1, &t0m) {
            Ok(f) => f,
            Err(_) => {
                *stats.entry("skip_settle1").or_default() += 1;
                continue;
            }
        };
        let (refs1, bytes1, t1m) = refs_and_bytes(&es1, &t0m, &paths);
        let ins2 = rng.range(3) == 0;
        NO_COPY.with(|c| c.set(std::env::var("ZZ_NO_ES_COPY").is_ok()));
        let es2 = gen_wide(&mut rng, 2, &refs1, &bytes1, ins2);
        if !usable(&es2, &t1m) {
            *stats.entry("skip_es2").or_default() += 1;
            continue;
        }
        let _x = 0; let es2_has_copy = es2.edits.iter().any(|e| e.pieces.iter().any(|p| matches!(p, Piece::Copy(_))));
        let es2_nested = es2.edits.windows(2).any(|w| w[0].file == w[1].file && w[1].lo < w[0].hi);
        let f1_nested = f1.edits.windows(2).any(|w| w[0].file == w[1].file && w[1].lo < w[0].hi);
        let seq2 = image(&es2, &t1m);
        let f2 = match flatten(&f1, &es2, 2, &t0m) {
            Ok(f) => f,
            Err(e) => {
                failures.push(format!("trial {trial}: flatten error {e:?}\n t0={t0:?}\n es1={:?}\n es1.ins={:?}\n es2={:?}\n es2.ins={:?}", es1.edits, es1.insertions.edits, es2.edits, es2.insertions.edits));
                *stats.entry("flatten_err").or_default() += 1;
                let size: usize = es1.edits.iter().chain(&es2.edits).map(|e| 1 + e.pieces.len() + (e.hi - e.lo) as usize).sum::<usize>() + t0.values().map(|v| v.len()).sum::<usize>() / 4;
                if best_err.as_ref().is_none_or(|(b, _)| size < *b) {
                    best_err = Some((size, format!("{e:?}\n t0={:?}\n es1={:?}\n es2={:?}\n f1={:?}",
                        t0.iter().map(|(k,v)| (String::from_utf8_lossy(k).into_owned(), String::from_utf8_lossy(v).into_owned())).collect::<Vec<_>>(),
                        es1.edits.iter().map(|e| (e.file, e.lo, e.hi, &e.pieces)).collect::<Vec<_>>(),
                        es2.edits.iter().map(|e| (e.file, e.lo, e.hi, &e.pieces)).collect::<Vec<_>>(),
                        f1.edits.iter().map(|e| (e.file, e.lo, e.hi, &e.pieces)).collect::<Vec<_>>())));
                }
                continue;
            }
        };
        let flat2 = image(&f2, &t0m);
        *stats.entry("tested2").or_default() += 1;
        if es2_has_copy { *stats.entry("tested2_es_copy").or_default() += 1; }
        if es2_nested { *stats.entry("tested2_es_nested").or_default() += 1; }
        if f1_nested { *stats.entry("tested2_f_nested").or_default() += 1; }
        if seq2 != flat2 {
            *stats.entry("I4_FAIL_2").or_default() += 1;
            let size: usize = es1.edits.iter().chain(&es2.edits).map(|e| 1 + e.pieces.len() + (e.hi - e.lo) as usize).sum::<usize>() + es1.insertions.edits.len() * 3 + t0.values().map(|v| v.len()).sum::<usize>() / 4;
            if best.as_ref().is_none_or(|(b, _)| size < *b) {
                best = Some((size, format!("t0={:?}\n es1={:?}\n es1.ins={:?}\n es2={:?}\n f1={:?}\n f2={:?}\n seq={:?}\n flat={:?}",
                    t0.iter().map(|(k,v)| (String::from_utf8_lossy(k).into_owned(), String::from_utf8_lossy(v).into_owned())).collect::<Vec<_>>(),
                    es1.edits.iter().map(|e| (e.file, e.lo, e.hi, &e.pieces)).collect::<Vec<_>>(),
                    es1.insertions.edits.iter().map(|e| (e.file, e.at, e.side, &e.pieces)).collect::<Vec<_>>(),
                    es2.edits.iter().map(|e| (e.file, e.lo, e.hi, &e.pieces)).collect::<Vec<_>>(),
                    f1.edits.iter().map(|e| (e.file, e.lo, e.hi, &e.pieces)).collect::<Vec<_>>(),
                    f2.edits.iter().map(|e| (e.file, e.lo, e.hi, &e.pieces)).collect::<Vec<_>>(),
                    seq2.iter().map(|(k,v)| (String::from_utf8_lossy(k).into_owned(), String::from_utf8_lossy(v).into_owned())).collect::<Vec<_>>(),
                    flat2.iter().map(|(k,v)| (String::from_utf8_lossy(k).into_owned(), String::from_utf8_lossy(v).into_owned())).collect::<Vec<_>>())));
            }
            if failures.len() < 6 {
                failures.push(format!("trial {trial}: I4 2-pass mismatch\n t0={t0:?}\n es1={:?}\n es1.ins={:?}\n es2={:?}\n es2.ins={:?}\n f1={:?}\n f2={:?}\n seq={:?}\n flat={:?}",
                    es1.edits, es1.insertions.edits, es2.edits, es2.insertions.edits, f1.edits, f2.edits,
                    seq2.iter().map(|(k,v)| (String::from_utf8_lossy(k).into_owned(), String::from_utf8_lossy(v).into_owned())).collect::<Vec<_>>(),
                    flat2.iter().map(|(k,v)| (String::from_utf8_lossy(k).into_owned(), String::from_utf8_lossy(v).into_owned())).collect::<Vec<_>>()));
            }
            continue;
        }
        if assert_i4(&f1, &es2, &f2, &t0m).is_err() {
            *stats.entry("assert_i4_disagrees").or_default() += 1;
        }
        // Provenance: every pass-2 root site appears in some flat edit's origins.
        let prov = &f2.flat.as_ref().unwrap().provenance;
        let origins: Vec<(u64, u64, u64)> = prov.iter().flat_map(|p| p.origins.iter()).filter(|o| o.insertion.is_none()).map(|o| (o.pass, o.lo, o.hi)).collect();
        for e in &es2.edits {
            if !origins.iter().any(|&(p, lo, hi)| p == 2 && lo == e.lo && hi == e.hi) {
                *stats.entry("prov_lost_pass2_edit").or_default() += 1;
            }
        }
        for e in &f1.edits {
            if !origins.iter().any(|&(p, lo, hi)| p == 1 && lo == e.lo && hi == e.hi) {
                let nested = f1.edits.iter().any(|o| o.file == e.file && o.lo <= e.lo && e.hi <= o.hi && (o.lo, o.hi) != (e.lo, e.hi) && o.lo < o.hi);
                *stats.entry(if nested { "prov_lost_pass1_nested" } else { "prov_lost_pass1_ROOT" }).or_default() += 1;
                if !nested && lost_ex.is_none() {
                    lost_ex = Some(format!("lost {:?}\n f1={:?}\n es2={:?}\n f2={:?}\n prov={:?}", (e.file, e.lo, e.hi),
                        f1.edits.iter().map(|e| (e.file, e.lo, e.hi, &e.pieces)).collect::<Vec<_>>(),
                        es2.edits.iter().map(|e| (e.file, e.lo, e.hi, &e.pieces)).collect::<Vec<_>>(),
                        f2.edits.iter().map(|e| (e.file, e.lo, e.hi, &e.pieces)).collect::<Vec<_>>(),
                        f2.flat.as_ref().unwrap().provenance.iter().map(|p| p.origins.iter().map(|o| (o.pass, o.file, o.lo, o.hi)).collect::<Vec<_>>()).collect::<Vec<_>>()));
                }
            }
        }
        // Third pass.
        let (refs2, bytes2, t2m) = {
            let mut map = t0.clone();
            for (p, b) in flat2.clone() { map.insert(p, b); }
            let mem = MemFiles(map);
            let refs: Vec<FileRef> = paths.iter().map(|p| mem.file_ref(p)).collect();
            let bytes = paths.iter().map(|p| mem.0[p].clone()).collect::<Vec<_>>();
            (refs, bytes, mem)
        };
        let ins3 = rng.range(3) == 0;
        let es3 = gen_wide(&mut rng, 3, &refs2, &bytes2, ins3);
        if !usable(&es3, &t2m) {
            *stats.entry("skip_es3").or_default() += 1;
            continue;
        }
        let seq3 = image(&es3, &t2m);
        match flatten(&f2, &es3, 3, &t0m) {
            Ok(f3) => {
                *stats.entry("tested3").or_default() += 1;
                if image(&f3, &t0m) != seq3 {
                    *stats.entry("I4_FAIL_3").or_default() += 1;
                    if failures.len() < 6 {
                        failures.push(format!("trial {trial}: I4 3-pass mismatch\n t0={t0:?}\n f2={:?}\n es3={:?}\n es3.ins={:?}", f2.edits, es3.edits, es3.insertions.edits));
                    }
                }
            }
            Err(e) => {
                *stats.entry("flatten3_err").or_default() += 1;
                if failures.len() < 6 {
                    failures.push(format!("trial {trial}: flatten3 error {e:?}\n t0={t0:?}\n f2={:?}\n es3={:?}", f2.edits, es3.edits));
                }
            }
        }
    }
    eprintln!("STATS {stats:?}");
    if let Some((n, b)) = &best { eprintln!("SMALLEST({n}) {b}"); }
    if let Some(l) = &lost_ex { eprintln!("LOST_EX {l}"); }
    if let Some((n, b)) = &best_err { eprintln!("SMALLEST_ERR({n}) {b}"); }
    for f in &failures {
        eprintln!("FAIL {f}");
    }
    assert!(failures.is_empty(), "{} failures; stats {stats:?}", failures.len());
}

/// Review probe: a pass-1 insertion carried by a copy used in two destinations
/// (in place, and at the copy's destination). How many times does the flat
/// set count it?
#[test]
fn zz_insertion_count_carried_insertion() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"aa bb cc\n")]);
    let refs = vec![t0.file_ref(b"/s/a.cc")];
    let es1 = make_set(
        1,
        refs,
        vec![make_edit(0, 6, 8, vec![Piece::Copy(Place { file: 0, lo: 3, hi: 5 })])],
        vec![make_insert(0, 3, Side::Before, 0, TokenRange { lo: 3, hi: 5 }, vec![Piece::Literal(b"ns::".to_vec())])],
    );
    es1.validate().unwrap();
    let seq = apply_map(&es1, &t0);
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let flat = apply_map(&f1, &t0);
    eprintln!("seq={:?} flat={:?}", String::from_utf8_lossy(&seq[b"/s/a.cc".as_slice()]), String::from_utf8_lossy(&flat[b"/s/a.cc".as_slice()]));
    eprintln!("f1.edits={:?}", f1.edits);
    eprintln!("prov={:?}", f1.flat.as_ref().unwrap().provenance);
    eprintln!("insertion_count one-pass={} flat={}", es1.insertion_count(), f1.insertion_count());
    assert_eq!(seq, flat);
    assert_eq!(es1.insertion_count(), f1.insertion_count(), "settling changes the insertion count");
}

/// Review probe: flatten(empty, ES) against settle_to_flat(ES) (the one-pass
/// corpus switch checks only the latter).
#[test]
fn zz_flatten_from_empty_base_equals_settle() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"aa bb cc\n")]);
    let refs = vec![t0.file_ref(b"/s/a.cc")];
    let es1 = make_set(1, refs.clone(), vec![make_edit(0, 3, 5, vec![Piece::Literal(b"XY".to_vec())])], vec![]);
    let empty = make_flat_set(0, refs, vec![]);
    let f = flatten(&empty, &es1, 1, &t0);
    eprintln!("flatten(empty, es) = {:?}", f.as_ref().map(|s| s.edits.clone()));
    let f = f.unwrap();
    assert_eq!(apply_map(&f, &t0), apply_map(&es1, &t0));
}

/// Review probe (minimal): a pass-2 edit copies T(1) bytes that begin with a
/// pass-1 insertion. Sequential: "aa ns:: bb ns:: bb\n".
#[test]
fn zz_es_copy_starting_at_pass1_insertion() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"aa bb cc\n")]);
    let refs = vec![t0.file_ref(b"/s/a.cc")];
    let es1 = make_set(
        1,
        refs,
        vec![],
        vec![make_insert(0, 3, Side::Before, 0, TokenRange { lo: 3, hi: 5 }, vec![Piece::Literal(b"ns::".to_vec())])],
    );
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let t1 = image(&f1, &t0);
    let t1m = MemFiles(t1.clone());
    eprintln!("T1={:?}", String::from_utf8_lossy(&t1[b"/s/a.cc".as_slice()]));
    // T1 = "aa ns:: bb cc\n": replace "cc" (11..13) by a copy of "ns:: bb" (3..10).
    let es2 = make_set(2, vec![t1m.file_ref(b"/s/a.cc")], vec![make_edit(0, 11, 13, vec![Piece::Copy(Place { file: 0, lo: 3, hi: 10 })])], vec![]);
    let seq = image(&es2, &t1m);
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    let flat = image(&f2, &t0);
    eprintln!("f2.edits={:?}", f2.edits);
    eprintln!("seq={:?}\nflat={:?}", String::from_utf8_lossy(&seq[b"/s/a.cc".as_slice()]), String::from_utf8_lossy(&flat[b"/s/a.cc".as_slice()]));
    eprintln!("assert_i4 says {:?}", assert_i4(&f1, &es2, &f2, &t0));
    assert_eq!(seq, flat, "I4: flatten differs from sequential apply");
}

/// Review probe (minimal, ONE pass): an after-insertion at the end of token
/// "aa" (offset 2) and a copy of [2, 5) elsewhere. The InsertEdit is not
/// carried by the copy (its token is outside it); the settled zero-width flat
/// edit at 2 is (a copy carries an edit at its lo).
#[test]
fn zz_settle_after_insertion_at_copy_lo() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"aa bb cc\n")]);
    let refs = vec![t0.file_ref(b"/s/a.cc")];
    let es1 = make_set(
        1,
        refs,
        vec![make_edit(0, 6, 8, vec![Piece::Copy(Place { file: 0, lo: 2, hi: 5 })])],
        vec![make_insert(0, 2, Side::After, 0, TokenRange { lo: 0, hi: 2 }, vec![Piece::Literal(b"::x".to_vec())])],
    );
    es1.validate().unwrap();
    let seq = image(&es1, &t0);
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let flat = image(&f1, &t0);
    eprintln!("f1.edits={:?}", f1.edits.iter().map(|e| (e.lo, e.hi, &e.pieces)).collect::<Vec<_>>());
    eprintln!("seq={:?}\nflat={:?}", String::from_utf8_lossy(&seq[b"/s/a.cc".as_slice()]), String::from_utf8_lossy(&flat[b"/s/a.cc".as_slice()]));
    assert_eq!(seq, flat, "settle_to_flat differs from apply of the same one-pass set");
}

/// Review probe (minimal, no insertions): pass 1 moves a[0,8) into c and
/// rewrites a[2,3) (inside the moved range) as a copy of b[0,3). Pass 2 edits
/// b[1,2) in place. Sequentially c keeps T(0)'s "bbb"; the flat set keeps the
/// nested edit's Copy(b 0..3), which now carries pass 2's edit.
#[test]
fn zz_pass2_source_edit_leaks_into_nested_pass1_copy() {
    let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"01234567\n"), (b"/s/b.cc", b"bbbb\n"), (b"/s/c.cc", b"C\n")]);
    let paths: Vec<Vec<u8>> = vec![b"/s/a.cc".to_vec(), b"/s/b.cc".to_vec(), b"/s/c.cc".to_vec()];
    let refs: Vec<FileRef> = paths.iter().map(|p| t0.file_ref(p)).collect();
    let es1 = make_set(
        1,
        refs,
        vec![
            make_edit(0, 0, 8, vec![]),
            make_edit(0, 2, 3, vec![Piece::Copy(Place { file: 1, lo: 0, hi: 3 })]),
            make_edit(2, 0, 1, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 8 })]),
        ],
        vec![],
    );
    es1.validate().unwrap();
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let t1 = image(&f1, &t0);
    let t1m = MemFiles(t1.clone());
    let es2 = make_set(2, vec![t1m.file_ref(b"/s/b.cc")], vec![make_edit(0, 1, 2, vec![Piece::Literal(b"Q".to_vec())])], vec![]);
    let seq = image(&es2, &t1m);
    let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
    let flat = image(&f2, &t0);
    for p in &paths {
        eprintln!("{}: seq={:?} flat={:?}", String::from_utf8_lossy(p), String::from_utf8_lossy(&seq[p]), String::from_utf8_lossy(&flat[p]));
    }
    eprintln!("assert_i4 says {:?}", assert_i4(&f1, &es2, &f2, &t0));
    assert_eq!(seq, flat, "I4: a pass-2 edit leaked into a pass-1 copy");
}

fn has_origin(f: &EditSet, pass: u64, lo: u64, hi: u64) -> bool {
    f.flat.as_ref().unwrap().provenance.iter().flat_map(|p| &p.origins).any(|o| o.pass == pass && o.lo == lo && o.hi == hi && o.insertion.is_none())
}

/// Review probe (provenance): pass 1 moves a[0,4) to c, rewriting a[1,2)
/// inside it; pass 2 rewrites the moved text in c. The root pass-1 edit's
/// origin survives the merge; the nested one's (a[1,2)) is dropped. With one
/// unrelated insertion in pass 1 (the other settle path), it survives.
#[test]
fn zz_nested_pass1_provenance_lost_when_pass2_overwrites() {
    for with_insert in [true, false] {
        let t0 = MemFiles::from_pairs(&[(b"/s/a.cc", b"0123 tail\n"), (b"/s/c.cc", b"C rest\n")]);
        let paths: Vec<Vec<u8>> = vec![b"/s/a.cc".to_vec(), b"/s/c.cc".to_vec()];
        let refs: Vec<FileRef> = paths.iter().map(|p| t0.file_ref(p)).collect();
        let ins = if with_insert {
            vec![make_insert(1, 2, Side::Before, 0, TokenRange { lo: 2, hi: 6 }, vec![Piece::Literal(b"k".to_vec())])]
        } else {
            vec![]
        };
        let es1 = make_set(
            1,
            refs,
            vec![
                make_edit(0, 0, 4, vec![]),
                make_edit(0, 1, 2, vec![Piece::Literal(b"N".to_vec())]),
                make_edit(1, 0, 1, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 4 })]),
            ],
            ins,
        );
        es1.validate().unwrap();
        let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
        let t1 = image(&f1, &t0);
        let t1m = MemFiles(t1.clone());
        eprintln!("with_insert={with_insert} T1 c={:?}", String::from_utf8_lossy(&t1[b"/s/c.cc".as_slice()]));
        // T1 c = "0N23 rest\n" (or with "k" inserted): replace the moved "0N23" by "Z".
        let es2 = make_set(2, vec![t1m.file_ref(b"/s/c.cc")], vec![make_edit(0, 0, 4, vec![Piece::Literal(b"Z".to_vec())])], vec![]);
        let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
        assert_eq!(image(&f2, &t0), image(&es2, &t1m));
        let root = has_origin(&f2, 1, 0, 1) || has_origin(&f2, 1, 0, 0);
        let nested = has_origin(&f2, 1, 1, 2);
        eprintln!("with_insert={with_insert}: F(2) keeps origin of root c[0,1): {root}; of nested a[1,2): {nested}");
        eprintln!("  prov={:?}", f2.flat.as_ref().unwrap().provenance.iter().map(|p| p.origins.iter().map(|o| (o.pass, o.file, o.lo, o.hi)).collect::<Vec<_>>()).collect::<Vec<_>>());
        assert!(nested, "with_insert={with_insert}: nested pass-1 edit's provenance lost in F(2)");
    }
}
