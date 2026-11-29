//! The declared writer over bases a test builds (WP-197, `spec/migrate.md`
//! §8): the rules not in the fold yet (S4, M4-R2; S5, WP-196) through a test
//! `FoldRule` that carries their reasons, the names reader, every refusal,
//! and the interface for 08. These tests have no images, so the lines are
//! named and read back by [`Fake`], a stand-in for `slip declare`'s resolver
//! over the fact names; pipeline cases over real sources, `slip declare`'s
//! own resolver (`slip_cli::declare::readback`) and the real verifier are
//! `crates/slip_cli/tests/declared_writer.rs`.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::declared::{Declared, ExistingLocal};
use slip_model::hash::content_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    ExistingEntry, ExistingFact, FactBlob, FactRow, Facts, MemberUnit, MembersFact, MigrateRule,
    NamespaceOpening, OwnershipEntry, OwnershipFact, StayReason, local_unit_key,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Outcome, Phase, Shard, Status};
use slip_reduce::Shards;
use slip_reduce::declare_writer::{
    Basis, CheckedCollisions, Collision, Collisions, Declaration, DeclaredLines, EntityNames,
    EntityRef, LineEntity, LineKeys, LineResolver, LineSet, NameOf, NamesError, ReadBack,
    ReadBackError, WriteError, entity_names, undoing_rule, write,
};
use slip_reduce::fold::{FoldContext, FoldOptions, FoldOutput, FoldRule, NoFiles, fold};

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

fn files() -> Ownership {
    Ownership {
        owned: vec![b"/src".to_vec()],
        readonly: vec![b"/src/dep".to_vec()],
        rebuilt: vec![],
    }
}

struct VecShards {
    items: Vec<(Digest, Vec<u8>)>,
}

impl Shards for VecShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.items[index].1.clone()))
    }
    fn len(&self) -> usize {
        self.items.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.items[index].0
    }
}

fn shard(observer: Digest, mut blobs: Vec<Digest>) -> Vec<u8> {
    blobs.sort();
    blobs.dedup();
    Shard {
        observer,
        phase: Phase::Map,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: None,
        counters: Vec::new(),
        digests: None,
        verdict: None,
        edits: None,
        binding: None,
        rule_use: None,
        spellings: None,
        names: None,
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        facts: Some(Facts { rule: rule(), pp_complete: true, blobs }),
        consulted: None,
        relaxed: None,
        owned_lists: None,
    }
    .to_bytes()
}

/// One entity of a kind 1 row.
#[derive(Clone)]
struct E {
    key: Digest,
    kind: KeyKind,
    name: &'static str,
    dependency: bool,
}

fn owned(key: Digest, kind: KeyKind, name: &'static str) -> E {
    E { key, kind, name, dependency: false }
}

fn dep(key: Digest, kind: KeyKind, name: &'static str) -> E {
    E { key, kind, name, dependency: true }
}

fn entry(e: &E) -> OwnershipEntry {
    OwnershipEntry {
        key: e.key,
        kind: e.kind,
        dependency: e.dependency,
        name: e.name.to_owned(),
        namespace_path: vec![b"legacy".to_vec()],
    }
}

/// A file's blob: its program-wide and local entities (each recorded as a
/// unit of its own opening), and its residents (program-wide, local).
#[derive(Clone, Default)]
struct FileFacts {
    file: &'static str,
    entities: Vec<E>,
    local: Vec<E>,
    residents: Vec<(Digest, KeyKind, &'static str)>,
    local_residents: Vec<(Digest, KeyKind, &'static str)>,
}

fn blob(f: &FileFacts) -> FactBlob {
    let mut rows = Vec::new();
    let mut ents: Vec<OwnershipEntry> = f.entities.iter().map(entry).collect();
    ents.sort_by_key(|e| e.key);
    let mut locs: Vec<OwnershipEntry> = f.local.iter().map(entry).collect();
    locs.sort_by_key(|e| e.key);
    if !ents.is_empty() || !locs.is_empty() {
        rows.push(OwnershipFact { entities: ents, local: locs }.into_row());
        let file = f.file.as_bytes();
        let units: Vec<Digest> = f
            .entities
            .iter()
            .map(|e| e.key)
            .chain(f.local.iter().map(|e| local_unit_key(&e.key, file)))
            .collect();
        let openings = units
            .iter()
            .enumerate()
            .map(|(i, &key)| {
                let base = (i as u64) * 10;
                NamespaceOpening {
                    namespace_path: vec![b"legacy".to_vec()],
                    is_inline: false,
                    open_offset: base,
                    body_lo: base + 1,
                    body_hi: base + 8,
                    close_offset: base + 9,
                    members: vec![MemberUnit { lo: base + 2, hi: base + 7, key }],
                    barriers: Vec::new(),
                    has_skipped_group: false,
                    in_included_root: false,
                }
            })
            .collect();
        rows.push(MembersFact { openings, outside: Vec::new() }.into_row());
    }
    if !f.residents.is_empty() || !f.local_residents.is_empty() {
        let mk = |v: &[(Digest, KeyKind, &str)]| {
            let mut out: Vec<ExistingEntry> = v
                .iter()
                .map(|&(key, kind, name)| ExistingEntry { key, kind, name: name.to_owned() })
                .collect();
            out.sort_by_key(|e| e.key);
            out
        };
        rows.push(
            ExistingFact { program_wide: mk(&f.residents), local: mk(&f.local_residents) }
                .into_row(),
        );
    }
    rows.sort_by_key(|r: &FactRow| r.kind);
    FactBlob::new(f.file.as_bytes().to_vec(), rows)
}

/// The blobs and shards of observers, each a list of files.
struct Built {
    store: BTreeMap<Digest, Vec<u8>>,
    shards: VecShards,
}

fn build(observers: &[&[FileFacts]]) -> Built {
    let mut store = BTreeMap::new();
    let mut items = Vec::new();
    for (i, files) in observers.iter().enumerate() {
        let mut ids = Vec::new();
        for f in *files {
            let bytes = blob(f).to_bytes();
            let id = content_digest(&bytes);
            store.entry(id).or_insert(bytes);
            ids.push(id);
        }
        let obs = d(0xA0 + i as u8);
        items.push((obs, shard(obs, ids)));
    }
    Built { store, shards: VecShards { items } }
}

/// A test rule adding `reason` to `keys`: the reasons of rules not in the
/// fold yet (S4, M4-R2; S5, WP-196).
struct Reason {
    keys: Vec<Digest>,
    reason: StayReason,
}

impl FoldRule for Reason {
    fn name(&self) -> &'static str {
        "test-reason"
    }
    fn fact_kinds(&self) -> &[u64] {
        &[]
    }
    fn ingest(&mut self, _: &[u8], _: u64, _: &[u8], _: u64) -> Result<(), String> {
        Ok(())
    }
    fn step_stay(&mut self, _: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String> {
        Ok(self.keys.iter().map(|&k| (k, self.reason)).collect())
    }
    fn finish_file(&mut self, _: &[u8], _: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
        Ok(Vec::new())
    }
    fn finish_root(&mut self, _: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
        Ok(Vec::new())
    }
}

fn fold_with(b: &Built, extra: Vec<Reason>) -> FoldOutput {
    let mut opts = FoldOptions::new(rule());
    for r in extra {
        opts.rules.push(Box::new(r));
    }
    fold(&b.shards, &b.store, &NoFiles, &mut opts).unwrap()
}

/// The text without its first line (the basis's digest).
fn body(text: &str) -> String {
    let mut lines = text.lines();
    assert!(lines.next().unwrap().starts_with("# slip declare lines of the migration basis "));
    lines.flat_map(|l| [l, "\n"]).collect()
}

// ---------------------------------------------------------------------------
// A stand-in for `slip declare`'s resolver

/// `slip declare`'s resolver as these tests model it, over the fact names
/// (no images here): a text names every key that has it (and the kind, if
/// the line gives one), and `read_back` reads `kept` and `existing` lines.
/// `wrong` gives a key another key's text, to show what the writer does
/// with a line that reads back to another entity; `drop_kept` makes the
/// whole text read back without its `kept` list.
struct Fake {
    units: Vec<(Digest, NameOf)>,
    residents: BTreeSet<Digest>,
    local_residents: BTreeMap<Digest, Vec<Vec<u8>>>,
    wrong: BTreeMap<Digest, Digest>,
    drop_kept: bool,
}

impl Fake {
    fn new(n: &EntityNames) -> Fake {
        let mut units: Vec<(Digest, NameOf)> = Vec::new();
        units.extend(n.entities.iter().map(|(k, v)| (*k, v.clone())));
        units.extend(n.local.iter().map(|((k, _), v)| (*k, v.clone())));
        units.extend(n.residents.iter().map(|(k, v)| (*k, v.clone())));
        units.extend(n.local_residents.iter().map(|((k, _), v)| (*k, v.clone())));
        units.sort();
        units.dedup();
        let mut local_residents: BTreeMap<Digest, Vec<Vec<u8>>> = BTreeMap::new();
        for (k, f) in n.local_residents.keys() {
            local_residents.entry(*k).or_default().push(f.clone());
        }
        Fake {
            units,
            residents: n.residents.keys().copied().collect(),
            local_residents,
            wrong: BTreeMap::new(),
            drop_kept: false,
        }
    }

    fn named(&self, text: &str, kind: Option<KeyKind>) -> BTreeSet<(Digest, KeyKind)> {
        self.units
            .iter()
            .filter(|(_, n)| n.name == text && kind.is_none_or(|k| n.kind == k))
            .map(|(k, n)| (*k, n.kind))
            .collect()
    }
}

impl LineResolver for Fake {
    fn entity(&self, _: LineSet, key: Digest, kind: KeyKind) -> Result<LineEntity, String> {
        let shown = self.wrong.get(&key).copied().unwrap_or(key);
        let Some((_, n)) = self.units.iter().find(|(k, n)| *k == shown && n.kind == kind) else {
            return Err(format!("no unit has the key {key}"));
        };
        if self.named(&n.name, Some(kind)).len() > 1 {
            return Err(format!("`{}` names two units", n.name));
        }
        let with_kind = self.named(&n.name, None).len() > 1;
        Ok(LineEntity { kind, with_kind, text: n.name.clone() })
    }

    fn read_back(&self, text: &str) -> Result<ReadBack, ReadBackError> {
        let (mut kept, mut existing, mut local) = (BTreeSet::new(), BTreeSet::new(), Vec::new());
        let mut lines = BTreeMap::new();
        for (i, l) in text.lines().enumerate() {
            let n = i as u64 + 1;
            let bad = |detail: &str| ReadBackError { line: n, detail: detail.to_owned() };
            let Some((word, rest)) = l.split_once(' ') else { continue };
            if !matches!(word, "kept" | "existing") {
                continue;
            }
            let (kind, name) = match rest.strip_prefix('[').and_then(|r| r.split_once("] ")) {
                Some((k, name)) => (KeyKind::ALL.into_iter().find(|x| x.name() == k), name),
                None => (None, rest),
            };
            let named = self.named(name, kind);
            let mut it = named.iter();
            let (Some(&(k, kk)), None) = (it.next(), it.next()) else {
                return Err(bad("no unit, or two, of that name"));
            };
            let mut keys = LineKeys { keys: vec![(k, kk)], local: vec![] };
            if word == "kept" {
                kept.insert(k);
            } else if self.residents.contains(&k) {
                existing.insert(k);
            } else if let Some(files) = self.local_residents.get(&k) {
                for f in files {
                    keys.local.push((k, f.clone()));
                    local.push(ExistingLocal { key: k, file: f.clone() });
                }
            } else {
                return Err(bad("not a resident"));
            }
            lines.insert(n, keys);
        }
        if self.drop_kept {
            kept.clear();
        }
        local.sort();
        let declared = Declared::new(vec![undoing_rule(&rule())], vec![], vec![], vec![])
            .and_then(|d| d.with_kept(kept.into_iter().collect()))
            .and_then(|d| d.with_existing(existing.into_iter().collect(), local))
            .map_err(|e| ReadBackError { line: 0, detail: e.to_string() })?;
        Ok(ReadBack { declared, lines })
    }
}

/// The writer over `out`, with [`Fake`] over the names.
fn w(
    out: &FoldOutput,
    names: &EntityNames,
    c: Collisions<'_>,
) -> Result<DeclaredLines, WriteError> {
    write(Basis::of(out), names, &files(), c, &Fake::new(names))
}

fn checked(list: &[Collision]) -> Collisions<'_> {
    Collisions::Checked(CheckedCollisions::unproven_for_tests(list))
}

// ---------------------------------------------------------------------------
// `kept-s4`

#[test]
fn kept_s4() {
    // `legacy::op` stays by S4 (the reason a test rule carries); `legacy::M`
    // moves. kept is the S4 stayer, and nothing else.
    let (op, m) = (d(1), d(2));
    let b = build(&[&[FileFacts {
        file: "/src/a.h",
        entities: vec![
            owned(op, KeyKind::Function, "legacy::operator<<(int, legacy::M)"),
            owned(m, KeyKind::Class, "legacy::M"),
        ],
        ..FileFacts::default()
    }]]);
    let out = fold_with(&b, vec![Reason { keys: vec![op], reason: StayReason::S4Adl }]);
    assert_eq!(out.stay_set.get(&op), Some(&[StayReason::S4Adl][..]));
    let names = entity_names(&b.shards, &b.store).unwrap();
    let lines = w(&out, &names, Collisions::NotChecked).unwrap();
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nkept legacy::operator<<(int, legacy::M)\n"
    );
    assert_eq!(lines.declared().kept(), &[op]);
    assert!(lines.declared().existing().is_empty());
    assert_eq!(lines.declared().files(), Some(&files()));
    let r = &lines.declared().rules().rules()[0];
    assert_eq!(r.kind, KeyKind::Namespace);
    assert_eq!(r.name, slip_model::keys::Name::Identifier(b"acme".to_vec()));
    assert_eq!(r.to_name, slip_model::keys::Name::Identifier(b"legacy".to_vec()));
    let at = lines.declared_as(EntityRef::Key(op)).unwrap();
    assert_eq!((at.declaration, at.line), (Declaration::Kept, 3));
    let at = lines.declared_as(EntityRef::Key(m)).unwrap();
    assert_eq!(
        (at.declaration, at.line, at.text),
        (Declaration::Relocated, 2, "relocate legacy => :: acme")
    );
}

// ---------------------------------------------------------------------------
// `resident-collides-with-mover-pinned`

fn collision_basis() -> (Built, Digest, Digest) {
    let (m, r) = (d(1), d(2));
    let b = build(&[&[FileFacts {
        file: "/src/a.h",
        entities: vec![owned(m, KeyKind::Class, "legacy::W")],
        residents: vec![(r, KeyKind::Class, "acme::W")],
        ..FileFacts::default()
    }]]);
    (b, m, r)
}

#[test]
fn resident_collides_with_mover_pinned() {
    // S5 (a test rule's reason) keeps the mover `legacy::W`, which collides
    // with the resident `acme::W`: both are listed, the mover as kept.
    let (b, m, r) = collision_basis();
    let out = fold_with(&b, vec![Reason { keys: vec![m], reason: StayReason::S5Collision }]);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let c = [Collision { mover: m, resident: r }];
    let lines = w(&out, &names, checked(&c)).unwrap();
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nkept legacy::W\nexisting acme::W\n"
    );
    assert_eq!(lines.declared().kept(), &[m]);
    assert_eq!(lines.declared().existing(), &[r]);
    let at = lines.declared_as(EntityRef::Key(r)).unwrap();
    assert_eq!((at.declaration, at.line), (Declaration::Existing, 4));
}

#[test]
fn resident_and_colliding_mover_refused() {
    // Mutation 5: the same basis without S5's pin. The mover would move onto
    // the resident; the writer refuses.
    let (b, m, r) = collision_basis();
    let out = fold_with(&b, vec![]);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let c = [Collision { mover: m, resident: r }];
    let err = w(&out, &names, checked(&c)).unwrap_err();
    assert_eq!(err, WriteError::ResidentCollidesWithMover { mover: m, resident: r });
    assert!(err.to_string().contains("resident_collides_with_mover"), "{err}");
}

#[test]
fn residents_and_movers_without_collision_check_refused() {
    let (b, _, _) = collision_basis();
    let out = fold_with(&b, vec![]);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let err = w(&out, &names, Collisions::NotChecked).unwrap_err();
    assert_eq!(err, WriteError::CollisionsNotChecked { residents: 1, movers: 1 });
    // S5 ran and found nothing: accepted.
    let lines = w(&out, &names, checked(&[])).unwrap();
    assert_eq!(body(lines.checked_text()), "relocate legacy => :: acme\nexisting acme::W\n");
}

// ---------------------------------------------------------------------------
// kept beside a mover of one key (`spec/verify.md` §9.2)

#[test]
fn local_kept_beside_local_mover_refused() {
    // `static int h()` in two files, one pinned (S6 by a test rule's
    // reason), one moving: one key kept and moved.
    let h = d(5);
    let b = build(&[
        &[FileFacts {
            file: "/src/a.cpp",
            local: vec![owned(h, KeyKind::Function, "legacy::h()")],
            ..FileFacts::default()
        }],
        &[FileFacts {
            file: "/src/b.cpp",
            local: vec![owned(h, KeyKind::Function, "legacy::h()")],
            ..FileFacts::default()
        }],
    ]);
    let pinned = local_unit_key(&h, b"/src/a.cpp");
    let out = fold_with(&b, vec![Reason { keys: vec![pinned], reason: StayReason::S6Pin }]);
    assert_eq!(out.stay_set.local_kept.len(), 1);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let err = w(&out, &names, Collisions::NotChecked).unwrap_err();
    assert_eq!(
        err,
        WriteError::KeptBesideMover {
            key: h,
            kept_file: Some(b"/src/a.cpp".to_vec()),
            mover_file: Some(b"/src/b.cpp".to_vec()),
        }
    );
    assert!(err.to_string().contains("spec/verify.md §9.2"), "{err}");
}

#[test]
fn kept_local_in_both_files_one_line() {
    // Both files' `h` stay: one `kept` line for the raw key.
    let h = d(5);
    let b = build(&[
        &[FileFacts {
            file: "/src/a.cpp",
            local: vec![owned(h, KeyKind::Function, "legacy::h()")],
            ..FileFacts::default()
        }],
        &[FileFacts {
            file: "/src/b.cpp",
            local: vec![owned(h, KeyKind::Function, "legacy::h()")],
            ..FileFacts::default()
        }],
    ]);
    let keys = vec![local_unit_key(&h, b"/src/a.cpp"), local_unit_key(&h, b"/src/b.cpp")];
    let out = fold_with(&b, vec![Reason { keys, reason: StayReason::S6Pin }]);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let lines = w(&out, &names, Collisions::NotChecked).unwrap();
    assert_eq!(body(lines.checked_text()), "relocate legacy => :: acme\nkept legacy::h()\n");
    assert_eq!(lines.declared().kept(), &[h]);
    let at = lines.declared_as(EntityRef::Local { key: h, file: b"/src/b.cpp" }).unwrap();
    assert_eq!(at.declaration, Declaration::Kept);
}

// ---------------------------------------------------------------------------
// Residents: program-wide by key, local by key and file

#[test]
fn residents_local_by_file_program_wide_by_key() {
    // Mutation 3 (a local resident listed program-wide): `acme::s()` is local
    // in two files, `acme::P` program-wide. One line each; the local one's
    // entries are by file.
    let (s, p) = (d(7), d(8));
    let b = build(&[
        &[FileFacts {
            file: "/src/a.cpp",
            local_residents: vec![(s, KeyKind::Function, "acme::s()")],
            residents: vec![(p, KeyKind::Class, "acme::P")],
            ..FileFacts::default()
        }],
        &[FileFacts {
            file: "/src/b.cpp",
            local_residents: vec![(s, KeyKind::Function, "acme::s()")],
            ..FileFacts::default()
        }],
    ]);
    let out = fold_with(&b, vec![]);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let lines = w(&out, &names, Collisions::NotChecked).unwrap();
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nexisting acme::P\nexisting acme::s()\n"
    );
    assert_eq!(lines.declared().existing(), &[p]);
    let local: Vec<(Digest, Vec<u8>)> =
        lines.declared().existing_local().iter().map(|e| (e.key, e.file.clone())).collect();
    assert_eq!(local, vec![(s, b"/src/a.cpp".to_vec()), (s, b"/src/b.cpp".to_vec())]);
    for f in [&b"/src/a.cpp"[..], b"/src/b.cpp"] {
        let at = lines.declared_as(EntityRef::Local { key: s, file: f }).unwrap();
        assert_eq!((at.declaration, at.text), (Declaration::Existing, "existing acme::s()"));
    }
    assert_eq!(lines.declared_as(EntityRef::Key(s)), None);
}

// ---------------------------------------------------------------------------
// The interface: what no line declares

#[test]
fn declared_as_dependency_everywhere_is_none() {
    // `legacy::D` is a dependency's in the one observer that declares it: it
    // stays, is not kept and no line declares it. The namespace `legacy`
    // itself is declared relocated.
    let (dk, m) = (d(1), d(2));
    let b = build(&[&[FileFacts {
        file: "/src/a.h",
        entities: vec![dep(dk, KeyKind::Class, "legacy::D"), owned(m, KeyKind::Class, "legacy::M")],
        ..FileFacts::default()
    }]]);
    let out = fold_with(&b, vec![]);
    assert!(out.stay_set.contains(&dk));
    let names = entity_names(&b.shards, &b.store).unwrap();
    let lines = w(&out, &names, Collisions::NotChecked).unwrap();
    assert_eq!(body(lines.checked_text()), "relocate legacy => :: acme\n");
    assert_eq!(lines.declared_as(EntityRef::Key(dk)), None);
    assert_eq!(lines.declared_as(EntityRef::Key(d(99))), None);
    let slip_model::keys::Parent::Unit(legacy) =
        slip_model::migrate::namespace_parent(&[b"legacy".to_vec()])
    else {
        unreachable!()
    };
    assert_eq!(
        lines.declared_as(EntityRef::Key(legacy)).unwrap().declaration,
        Declaration::Relocated
    );
    assert_eq!(
        lines.args(),
        vec![b"--owned".to_vec(), b"/src".to_vec(), b"--readonly".to_vec(), b"/src/dep".to_vec()]
    );
}

// ---------------------------------------------------------------------------
// Names

#[test]
fn names_two_names_for_one_key_fail_closed() {
    let k = d(3);
    let b = build(&[
        &[FileFacts {
            file: "/src/a.h",
            entities: vec![owned(k, KeyKind::Class, "legacy::A")],
            ..FileFacts::default()
        }],
        &[FileFacts {
            file: "/src/b.h",
            entities: vec![owned(k, KeyKind::Class, "legacy::B")],
            ..FileFacts::default()
        }],
    ]);
    let err = entity_names(&b.shards, &b.store).unwrap_err();
    assert!(matches!(&err, NamesError::TwoNames { key, file: None, .. } if *key == k), "{err}");
    assert!(err.to_string().contains("two_names"), "{err}");
}

#[test]
fn names_kind_prefix_and_refusals() {
    // The resolver says when a text names units of other kinds: the line
    // gives its kind. A text that starts with `[` gets its kind too.
    let (c, f, sb) = (d(1), d(2), d(3));
    let b = build(&[&[FileFacts {
        file: "/src/a.h",
        entities: vec![
            owned(c, KeyKind::Class, "legacy::X"),
            owned(f, KeyKind::Variable, "legacy::X"),
            owned(sb, KeyKind::Variable, "[legacy::a, legacy::b]"),
        ],
        ..FileFacts::default()
    }]]);
    let out = fold_with(&b, vec![Reason { keys: vec![c, f, sb], reason: StayReason::S3Policy }]);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let lines = w(&out, &names, Collisions::NotChecked).unwrap();
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nkept [class] legacy::X\nkept [variable] [legacy::a, legacy::b]\n\
         kept [variable] legacy::X\n"
    );

    // No text names the key alone: `no_text`, naming the key.
    let b = build(&[&[FileFacts {
        file: "/src/a.h",
        entities: vec![
            owned(c, KeyKind::Class, "legacy::X"),
            owned(f, KeyKind::Class, "legacy::X"),
        ],
        ..FileFacts::default()
    }]]);
    let out = fold_with(&b, vec![Reason { keys: vec![c], reason: StayReason::S3Policy }]);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let err = w(&out, &names, Collisions::NotChecked).unwrap_err();
    assert!(matches!(&err, WriteError::NoText { key, file: None, .. } if *key == c), "{err}");
    assert!(err.to_string().contains("no_text"), "{err}");

    // Texts that cannot be one line.
    for bad in [" legacy::Y", "legacy::Y ", "legacy::Y\nkept legacy::Z"] {
        let name: &'static str = Box::leak(bad.to_owned().into_boxed_str());
        let b = build(&[&[FileFacts {
            file: "/src/a.h",
            entities: vec![owned(c, KeyKind::Class, name)],
            ..FileFacts::default()
        }]]);
        let out = fold_with(&b, vec![Reason { keys: vec![c], reason: StayReason::S3Policy }]);
        let Ok(names) = entity_names(&b.shards, &b.store) else { continue };
        let err = w(&out, &names, Collisions::NotChecked).unwrap_err();
        assert!(matches!(err, WriteError::NameNotWritable { .. }), "{bad:?}: {err}");
    }
}

// ---------------------------------------------------------------------------
// MF1 (FR1): every line is read back, and one that names another entity is
// refused

/// `legacy::K` stays (S3), `legacy::L` and `legacy::M` move.
fn readback_basis() -> (Built, Digest, Digest) {
    let (k, l, m) = (d(1), d(2), d(3));
    let b = build(&[&[FileFacts {
        file: "/src/a.h",
        entities: vec![
            owned(k, KeyKind::Class, "legacy::K"),
            owned(l, KeyKind::Class, "legacy::L"),
            owned(m, KeyKind::Function, "legacy::m()"),
        ],
        ..FileFacts::default()
    }]]);
    (b, k, l)
}

#[test]
fn text_naming_another_entity_of_the_same_kind_refused() {
    // The resolver gives `K`'s line the text of `L`, a class too: the line
    // reads back to `L`. Refused at that line, whatever the kinds say.
    let (b, k, l) = readback_basis();
    let out = fold_with(&b, vec![Reason { keys: vec![k], reason: StayReason::S3Policy }]);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let mut fake = Fake::new(&names);
    fake.wrong.insert(k, l);
    let err = write(Basis::of(&out), &names, &files(), Collisions::NotChecked, &fake).unwrap_err();
    let WriteError::TextReadsBackWrong { line, text, detail } = &err else { panic!("{err}") };
    assert_eq!((*line, text.as_str()), (Some(3), "kept legacy::L"), "{err}");
    assert!(detail.contains(&format!("{l}")) && detail.contains(&format!("{k}")), "{err}");
    assert!(err.to_string().contains("text_reads_back_wrong"), "{err}");
}

#[test]
fn text_naming_another_kind_refused() {
    // `K`'s line given the text of the function `m()` (as `[class]`, which
    // names no unit): `slip declare` refuses the line.
    let (b, k, _) = readback_basis();
    let out = fold_with(&b, vec![Reason { keys: vec![k], reason: StayReason::S3Policy }]);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let mut fake = Fake::new(&names);
    fake.wrong.insert(k, d(3));
    let err = write(Basis::of(&out), &names, &files(), Collisions::NotChecked, &fake).unwrap_err();
    assert!(matches!(err, WriteError::NoText { .. }), "{err}");
}

#[test]
fn text_reading_back_to_another_declared_refused() {
    // Every line names its entity, but the whole text reads back without
    // its `kept` list: refused, with no line.
    let (b, k, _) = readback_basis();
    let out = fold_with(&b, vec![Reason { keys: vec![k], reason: StayReason::S3Policy }]);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let mut fake = Fake::new(&names);
    fake.drop_kept = true;
    let err = write(Basis::of(&out), &names, &files(), Collisions::NotChecked, &fake).unwrap_err();
    assert!(matches!(err, WriteError::TextReadsBackWrong { line: None, .. }), "{err}");
}

#[test]
fn text_the_resolver_refuses_is_refused_at_its_line() {
    // A resident the resolver does not read as one (the real resolver's
    // `dependency entity`, say): the line is named.
    let (b, _, _) = collision_basis();
    let out = fold_with(&b, vec![Reason { keys: vec![d(1)], reason: StayReason::S5Collision }]);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let mut fake = Fake::new(&names);
    fake.residents.clear();
    let err = write(Basis::of(&out), &names, &files(), checked(&[]), &fake).unwrap_err();
    assert_eq!(
        err,
        WriteError::TextReadsBackWrong {
            line: Some(4),
            text: "existing acme::W".to_owned(),
            detail: "`slip declare` refuses it: not a resident".to_owned(),
        }
    );
}

// ---------------------------------------------------------------------------
// MF2 (FR1): the local half of the collision check, and a resident in both
// classes

#[test]
fn local_resident_and_colliding_mover_refused() {
    // The resident `acme::w()` is local (`static`) in `/src/a.cpp`; the mover
    // `legacy::w()` collides with it. Without S5's pin: refused; pinned:
    // both listed.
    let (m, r) = (d(1), d(2));
    let b = build(&[&[FileFacts {
        file: "/src/a.cpp",
        entities: vec![owned(m, KeyKind::Function, "legacy::w()")],
        local_residents: vec![(r, KeyKind::Function, "acme::w()")],
        ..FileFacts::default()
    }]]);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let c = [Collision { mover: m, resident: r }];
    let out = fold_with(&b, vec![]);
    let err = w(&out, &names, checked(&c)).unwrap_err();
    assert_eq!(err, WriteError::ResidentCollidesWithMover { mover: m, resident: r });
    let out = fold_with(&b, vec![Reason { keys: vec![m], reason: StayReason::S5Collision }]);
    let lines = w(&out, &names, checked(&c)).unwrap();
    assert_eq!(
        body(lines.checked_text()),
        "relocate legacy => :: acme\nkept legacy::w()\nexisting acme::w()\n"
    );
    assert_eq!(lines.declared().existing_local().len(), 1);
}

#[test]
fn resident_program_wide_in_one_observer_local_in_another_refused() {
    // `acme::pl` is program-wide in one observer and local in the other (a
    // `static` under a macro the observers set differently). The fold lists
    // it in both classes; `slip declare` refuses such an entity, and so
    // does the writer.
    let p = d(9);
    let b = build(&[
        &[FileFacts {
            file: "/src/r.h",
            residents: vec![(p, KeyKind::Variable, "acme::pl")],
            ..FileFacts::default()
        }],
        &[FileFacts {
            file: "/src/r.h",
            local_residents: vec![(p, KeyKind::Variable, "acme::pl")],
            ..FileFacts::default()
        }],
    ]);
    let out = fold_with(&b, vec![]);
    assert_eq!(out.residents.existing, vec![p]);
    assert_eq!(out.residents.existing_local.len(), 1);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let err = w(&out, &names, Collisions::NotChecked).unwrap_err();
    assert_eq!(err, WriteError::ResidentInTwoClasses { key: p });
    assert!(err.to_string().contains("resident_in_two_classes"), "{err}");
}

// ---------------------------------------------------------------------------
// The basis and the names are one run's

#[test]
fn part_and_names_mismatch_refused() {
    let (k, m) = (d(1), d(2));
    let one = FileFacts {
        file: "/src/a.h",
        entities: vec![
            owned(k, KeyKind::Class, "legacy::K"),
            owned(m, KeyKind::Class, "legacy::M"),
        ],
        ..FileFacts::default()
    };
    let row = std::slice::from_ref(&one);
    let b = build(&[row, row]);
    let out = fold_with(&b, vec![Reason { keys: vec![k], reason: StayReason::S3Policy }]);
    let names = entity_names(&b.shards, &b.store).unwrap();

    // A stay set that is not the root's (its kept list emptied).
    let mut tampered = out.stay_set.clone();
    tampered.kept = vec![];
    let basis = Basis { root: &out.basis, stay_set: &tampered, residents: &out.residents };
    let err =
        write(basis, &names, &files(), Collisions::NotChecked, &Fake::new(&names)).unwrap_err();
    assert!(matches!(err, WriteError::BadPart { part: "stay_set", .. }), "{err}");

    // Names from one observer of the two.
    let one_obs = VecShards { items: vec![b.shards.items[0].clone()] };
    let fewer = entity_names(&one_obs, &b.store).unwrap();
    let err = w(&out, &fewer, Collisions::NotChecked).unwrap_err();
    assert!(matches!(err, WriteError::NamesMismatch(_)), "{err}");
}

#[test]
fn every_written_set_is_ascending_and_unique() {
    // Many stayers and residents: the lists are sorted, the lines sorted by
    // text within their keyword, and each key has one line.
    let mut ents = Vec::new();
    let mut res = Vec::new();
    let mut stay = Vec::new();
    for i in 0..40u8 {
        let name: &'static str = Box::leak(format!("legacy::E{i}").into_boxed_str());
        ents.push(owned(d(i + 1), KeyKind::Class, name));
        if i % 3 == 0 {
            stay.push(d(i + 1));
        }
        if i % 5 == 0 {
            let rn: &'static str = Box::leak(format!("acme::R{i}").into_boxed_str());
            res.push((d(200 - i), KeyKind::Class, rn));
        }
    }
    let b = build(&[&[FileFacts {
        file: "/src/a.h",
        entities: ents,
        residents: res,
        ..FileFacts::default()
    }]]);
    let out = fold_with(&b, vec![Reason { keys: stay.clone(), reason: StayReason::S3Policy }]);
    let names = entity_names(&b.shards, &b.store).unwrap();
    let lines = w(&out, &names, checked(&[])).unwrap();
    let kept: BTreeSet<Digest> = stay.into_iter().collect();
    assert_eq!(lines.declared().kept(), kept.iter().copied().collect::<Vec<_>>().as_slice());
    let body = body(lines.checked_text());
    let kept_lines: Vec<&str> = body.lines().filter(|l| l.starts_with("kept ")).collect();
    let mut sorted = kept_lines.clone();
    sorted.sort_unstable();
    assert_eq!(kept_lines, sorted);
    assert_eq!(kept_lines.len(), kept.len());
    assert_eq!(body.lines().filter(|l| l.starts_with("existing ")).count(), 8);
}
