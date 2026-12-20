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

fn zz_image(set: &EditSet, base: &MemFiles) -> BTreeMap<Vec<u8>, Vec<u8>> {
    let mut map = base.0.clone();
    for (p, b) in apply_map(set, base) {
        map.insert(p, b);
    }
    map
}

/// Pass 1 deletes "bb " inside a range that pass 2 copies to another file.
/// The destination holds the same bytes whether or not pass 2 also has an
/// unrelated insertion in a third file (which makes settlement materialize
/// every copy). Spec 8.7.2: the writer check "applies equally when
/// settlement materializes the copy". The destination's provenance should
/// therefore not depend on that unrelated insertion.
#[test]
fn zz_deleted_writer_attribution_is_path_independent() {
    let t0 = MemFiles::from_pairs(&[
        (b"/s/a.cc", b"aa bb cc\n"),
        (b"/s/b.cc", b"zz\n"),
        (b"/s/c.cc", b"yy\n"),
    ]);
    let mut del = make_edit(0, 3, 6, vec![]);
    del.subjects = vec![d(0x55)];
    let es1 = make_set(1, vec![t0.file_ref(b"/s/a.cc")], vec![del], vec![]);
    let f1 = settle_to_flat(&es1, 1, &t0).unwrap();
    let t1 = MemFiles(zz_image(&f1, &t0));
    assert_eq!(t1.0[b"/s/a.cc".as_slice()], b"aa cc\n");
    let insert = make_insert(
        2,
        0,
        Side::Before,
        0,
        TokenRange { lo: 0, hi: 2 },
        vec![Piece::Literal(b"int ".to_vec())],
    );
    let mut seen = Vec::new();
    for (name, inserts) in [("no-insertion", vec![]), ("insertion-in-c", vec![insert])] {
        let mut dest = make_edit(1, 0, 2, vec![Piece::Copy(Place { file: 0, lo: 0, hi: 5 })]);
        dest.subjects = vec![d(0x77)];
        let es2 = make_set(
            2,
            vec![t1.file_ref(b"/s/a.cc"), t1.file_ref(b"/s/b.cc"), t1.file_ref(b"/s/c.cc")],
            vec![dest],
            inserts,
        );
        let f2 = flatten(&f1, &es2, 2, &t0).unwrap();
        let img = zz_image(&f2, &t0);
        assert_eq!(img, zz_image(&es2, &t1));
        assert_eq!(img[b"/s/b.cc".as_slice()], b"aa cc\n");
        let b = f2.file_index(b"/s/b.cc").unwrap();
        let i = f2.edits.iter().position(|e| e.file == b).expect("destination edit");
        let prov = f2.flat.as_ref().unwrap().provenance[i].clone();
        let origins: Vec<_> = prov.origins.iter().map(|o| (o.pass, o.lo, o.hi)).collect();
        eprintln!(
            "{name}: destination origins {origins:?} subjects {:?} edit.subjects {:?}",
            prov.subjects.iter().map(|s| s.0[0]).collect::<Vec<_>>(),
            f2.edits[i].subjects.iter().map(|s| s.0[0]).collect::<Vec<_>>()
        );
        seen.push((name, origins, prov.subjects.clone(), f2.edits[i].subjects.clone()));
    }
    assert_eq!(
        (&seen[0].1, &seen[0].2, &seen[0].3),
        (&seen[1].1, &seen[1].2, &seen[1].3),
        "destination provenance depends on an unrelated insertion: {} vs {}",
        seen[0].0,
        seen[1].0
    );
}
