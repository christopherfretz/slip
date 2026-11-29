//! The declared writer (WP-197, M4-V1; **trusted base**;
//! `spec/migrate.md` §8, `docs/design/09-namespace-migration.md` §12.1).
//!
//! From a basis (its root, its stay set and its residents), the names of its
//! entities read from the same fact blobs, and the run's files, the one
//! writer of a migration's declared changes: the rule that undoes
//! `relocate <from> => <to>` (`spec/verify.md` §2.1), the run's files,
//! `kept` (09 §4: the basis's `kept` and the raw keys of its `local_kept`),
//! `existing` and `existing_local` (the residents, WP-144's two classes).
//! It gives them twice, as one value: the [`Declared`] it means, built from
//! keys, and the `slip declare` lines (`spec/verify.md` §2.3) that render it
//! for a person to read and run again. [`DeclaredLines::declared_as`] is the
//! interface 08's `expect_relocated`, `expect_kept` and `expect_existing`
//! call (API-R1a).
//!
//! It refuses, naming the cause, every basis for which the lines would
//! not mean what the basis says: a key kept beside a mover of the same key
//! (`spec/verify.md` §9.2, "TU-local entities of one name"), a resident
//! beside a mover it collides with (09 §12.1, S5), residents and movers
//! with no collision check, a name that cannot be written or that two
//! entities share, and parts that are not the root's.
//!
//! Linear in the stay set, the residents and the ownership entries; one
//! pass over the shards and one read of each distinct fact blob for the
//! names. Pure over model types (no Kiln, no transform host).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use slip_model::Digest;
use slip_model::declared::{Declared, ExistingLocal};
use slip_model::hash::content_digest;
use slip_model::keys::{KeyKind, Name, Rule};
use slip_model::migrate::{
    BasisRoot, ExistingFact, FACT_KIND_EXISTING, FACT_KIND_OWNERSHIP, FactBlob, MigrateRule,
    OwnershipFact, ResidentsPart, StaySetPart, local_unit_key, namespace_parent,
};
use slip_model::transform::Ownership;
use slip_model::{Phase, Shard, Status};

use crate::Shards;
use crate::fold::{BlobStore, FoldOutput};

// ---------------------------------------------------------------------------
// The names reader

/// An entity's kind and display name, as its fact row gives them
/// (`OwnershipEntry` or `ExistingEntry`: `slip_digest::display_name`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NameOf {
    pub kind: KeyKind,
    pub name: String,
}

/// The names of a basis's entities by key, read from the fact blobs of the
/// shards it was folded from (`spec/migrate.md` §8.1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntityNames {
    /// The observers read, strictly ascending (the basis's `observers`).
    pub observers: Vec<Digest>,
    /// The rule every shard's facts were collected for.
    pub rule: Option<MigrateRule>,
    /// Program-wide entities under `from` (kind 1 `entities`), by key.
    pub entities: BTreeMap<Digest, NameOf>,
    /// TU-local entities under `from` (kind 1 `local`), by raw key and the
    /// file of the blob that lists them.
    pub local: BTreeMap<(Digest, Vec<u8>), NameOf>,
    /// Program-wide residents (kind 5 `program_wide`), by key.
    pub residents: BTreeMap<Digest, NameOf>,
    /// Local residents (kind 5 `local`), by raw key and file.
    pub local_residents: BTreeMap<(Digest, Vec<u8>), NameOf>,
}

/// Why [`entity_names`] read no names. Every cause fails closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NamesError {
    /// A shard could not be read or decoded, or is not a map shard of the
    /// observer the plan names, or reported errors (the fold refuses it).
    BadShard { observer: Digest, detail: String },
    /// An observer has no shard, or its shard has no `facts` section.
    MissingFacts { observer: Digest },
    /// Two shards' facts were collected for different rules.
    RuleMismatch { observer: Digest },
    /// A fact blob is absent, does not hash to its id, or does not decode.
    BadBlob { blob: Digest, detail: String },
    /// One key (and file, for a local entity) has two different names or
    /// kinds across observers (`two_names`).
    TwoNames { key: Digest, file: Option<Vec<u8>>, first: NameOf, second: NameOf },
}

impl fmt::Display for NamesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NamesError::BadShard { observer, detail } => {
                write!(f, "names: bad shard for observer {observer}: {detail}")
            }
            NamesError::MissingFacts { observer } => {
                write!(f, "names: observer {observer} has no facts")
            }
            NamesError::RuleMismatch { observer } => {
                write!(f, "names: observer {observer} facts are for another rule")
            }
            NamesError::BadBlob { blob, detail } => {
                write!(f, "names: bad fact blob {blob}: {detail}")
            }
            NamesError::TwoNames { key, file, first, second } => {
                write!(
                    f,
                    "names: two_names: the key {key}{} is `{}` ({}) and `{}` ({})",
                    file.as_ref().map_or_else(String::new, |p| format!(
                        " in {}",
                        String::from_utf8_lossy(p)
                    )),
                    first.name,
                    first.kind.name(),
                    second.name,
                    second.kind.name()
                )
            }
        }
    }
}

impl std::error::Error for NamesError {}

fn insert_name<K: Ord + Clone>(
    map: &mut BTreeMap<K, NameOf>,
    k: K,
    name: NameOf,
    key: Digest,
    file: Option<&[u8]>,
) -> Result<(), NamesError> {
    match map.get(&k) {
        Some(cur) if *cur != name => Err(NamesError::TwoNames {
            key,
            file: file.map(<[u8]>::to_vec),
            first: cur.clone().min(name.clone()),
            second: cur.clone().max(name),
        }),
        Some(_) => Ok(()),
        None => {
            map.insert(k, name);
            Ok(())
        }
    }
}

/// The names of every entity of the ownership (kind 1) and existing (kind 5)
/// rows of the fact blobs of `shards` (`spec/migrate.md` §8.1). Each
/// distinct blob is read once, in ascending id order, and checked against
/// its id. A key (with its file, for a local one) named two ways fails
/// closed with [`NamesError::TwoNames`].
pub fn entity_names(shards: &dyn Shards, blobs: &dyn BlobStore) -> Result<EntityNames, NamesError> {
    let mut out = EntityNames::default();
    let mut ids: BTreeSet<Digest> = BTreeSet::new();
    let mut observers: BTreeSet<Digest> = BTreeSet::new();
    for i in 0..shards.len() {
        let observer = shards.observer(i);
        let bad = |detail: String| NamesError::BadShard { observer, detail };
        let Some(bytes) = shards.open(i).map_err(bad)? else {
            return Err(NamesError::MissingFacts { observer });
        };
        let shard = Shard::from_bytes(&bytes).map_err(|e| bad(e.to_string()))?;
        if shard.observer != observer {
            return Err(bad(format!("shard header names observer {}", shard.observer)));
        }
        if shard.phase != Phase::Map {
            return Err(bad("shard phase is not map".to_owned()));
        }
        if shard.outcome.status != Status::Ok || shard.outcome.errors > 0 {
            return Err(bad("the observer has errors".to_owned()));
        }
        let Some(facts) = shard.facts else {
            return Err(NamesError::MissingFacts { observer });
        };
        match &out.rule {
            Some(r) if *r != facts.rule => return Err(NamesError::RuleMismatch { observer }),
            Some(_) => {}
            None => out.rule = Some(facts.rule),
        }
        if !observers.insert(observer) {
            return Err(bad("duplicate observer in shard list".to_owned()));
        }
        ids.extend(facts.blobs);
    }
    out.observers = observers.into_iter().collect();
    for id in ids {
        let bytes =
            blobs.get(&id).map_err(|detail| NamesError::BadBlob { blob: id, detail })?.ok_or_else(
                || NamesError::BadBlob { blob: id, detail: "blob not found in store".to_owned() },
            )?;
        let actual = content_digest(&bytes);
        if actual != id {
            return Err(NamesError::BadBlob {
                blob: id,
                detail: format!("blob bytes hash to {actual}, not {id}"),
            });
        }
        let blob = FactBlob::from_bytes(&bytes)
            .map_err(|e| NamesError::BadBlob { blob: id, detail: e.to_string() })?;
        let bad_row = |what: &str, e: String| NamesError::BadBlob {
            blob: id,
            detail: format!("{what} row: {e}"),
        };
        if let Some(p) = blob.row(FACT_KIND_OWNERSHIP) {
            let fact =
                OwnershipFact::from_bytes(p).map_err(|e| bad_row("ownership", e.to_string()))?;
            for e in fact.entities {
                let n = NameOf { kind: e.kind, name: e.name };
                insert_name(&mut out.entities, e.key, n, e.key, None)?;
            }
            for e in fact.local {
                let n = NameOf { kind: e.kind, name: e.name };
                insert_name(
                    &mut out.local,
                    (e.key, blob.file.clone()),
                    n,
                    e.key,
                    Some(&blob.file),
                )?;
            }
        }
        if let Some(p) = blob.row(FACT_KIND_EXISTING) {
            let fact =
                ExistingFact::from_bytes(p).map_err(|e| bad_row("existing", e.to_string()))?;
            for e in fact.program_wide {
                let n = NameOf { kind: e.kind, name: e.name };
                insert_name(&mut out.residents, e.key, n, e.key, None)?;
            }
            for e in fact.local {
                let n = NameOf { kind: e.kind, name: e.name };
                let k = (e.key, blob.file.clone());
                insert_name(&mut out.local_residents, k, n, e.key, Some(&blob.file))?;
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// The writer's input

/// A basis as the writer reads it: its root and the two parts it names.
#[derive(Clone, Copy, Debug)]
pub struct Basis<'a> {
    pub root: &'a BasisRoot,
    pub stay_set: &'a StaySetPart,
    pub residents: &'a ResidentsPart,
}

impl<'a> Basis<'a> {
    /// The basis a fold made.
    pub fn of(out: &'a FoldOutput) -> Basis<'a> {
        Basis { root: &out.basis, stay_set: &out.stay_set, residents: &out.residents }
    }
}

/// A destination collision S5 found (09 §4 S5): `mover`, in the stay set's
/// key space (a program-wide key, or `local_unit_key` of a local one), and
/// the raw key of the resident it collides with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Collision {
    pub mover: Digest,
    pub resident: Digest,
}

/// Whether the basis's movers were checked against its residents (S5,
/// WP-196). Not in the fold yet: until it is, a basis with both residents
/// and movers is refused unless the caller gives S5's complete list from
/// the fold that made the basis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Collisions<'a> {
    NotChecked,
    /// S5's complete list for this basis (empty: S5 ran and found none).
    Checked(&'a [Collision]),
}

// ---------------------------------------------------------------------------
// The writer's output

/// What a line declares about an entity (08's `expect_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Declaration {
    /// A member of `from` that the rule moves (or `from` itself): the
    /// `relocate` line.
    Relocated,
    /// In `Declared.kept`: a `kept` line.
    Kept,
    /// In `Declared.existing` or `Declared.existing_local`: an `existing` line.
    Existing,
}

/// An entity as [`DeclaredLines::declared_as`] takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityRef<'a> {
    /// A program-wide entity (or a namespace) by its pre-image key.
    Key(Digest),
    /// A TU-local entity by its raw key and the file that declares it.
    Local { key: Digest, file: &'a [u8] },
}

/// The answer of [`DeclaredLines::declared_as`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeclaredAs<'a> {
    pub declaration: Declaration,
    /// The line's number in [`DeclaredLines::text`], from 1.
    pub line: u64,
    /// The line, without its end of line.
    pub text: &'a str,
}

/// The declared changes the writer means, and their `slip declare` text.
#[derive(Clone, Debug)]
pub struct DeclaredLines {
    /// The declared changes, with the run's files: what verification uses.
    pub declared: Declared,
    /// The `slip declare` text (`spec/verify.md` §2.3) of `declared` but
    /// its files, which the command takes as [`DeclaredLines::args`].
    pub text: String,
    /// The run's files.
    pub files: Ownership,
    lines: Vec<String>,
    relocate_line: usize,
    from_key: Digest,
    kept: BTreeMap<Digest, usize>,
    existing: BTreeMap<Digest, usize>,
    existing_local: BTreeMap<(Digest, Vec<u8>), usize>,
    movers: BTreeSet<Digest>,
    local_movers: BTreeSet<(Digest, Vec<u8>)>,
}

impl DeclaredLines {
    /// The options that give `slip declare` the run's files: `--owned`,
    /// `--readonly` and `--rebuilt`, each followed by one path, in that
    /// order and each list's order. One argument per element, unquoted.
    pub fn args(&self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for (opt, list) in [
            ("--owned", &self.files.owned),
            ("--readonly", &self.files.readonly),
            ("--rebuilt", &self.files.rebuilt),
        ] {
            for p in list {
                out.push(opt.as_bytes().to_vec());
                out.push(p.clone());
            }
        }
        out
    }

    /// Whether `entity` is declared relocated, kept or existing, and by
    /// which line (`spec/migrate.md` §8.4). `None`: no line declares it (a
    /// dependency's entity in every observer that declares it, which stays
    /// and is not listed; or an entity the basis does not have).
    pub fn declared_as(&self, entity: EntityRef<'_>) -> Option<DeclaredAs<'_>> {
        let at = |declaration, i: usize| DeclaredAs {
            declaration,
            line: i as u64 + 1,
            text: self.lines[i].as_str(),
        };
        match entity {
            EntityRef::Key(k) => {
                if let Some(&i) = self.kept.get(&k) {
                    Some(at(Declaration::Kept, i))
                } else if let Some(&i) = self.existing.get(&k) {
                    Some(at(Declaration::Existing, i))
                } else if k == self.from_key || self.movers.contains(&k) {
                    Some(at(Declaration::Relocated, self.relocate_line))
                } else {
                    None
                }
            }
            EntityRef::Local { key, file } => {
                let pair = (key, file.to_vec());
                if let Some(&i) = self.existing_local.get(&pair) {
                    Some(at(Declaration::Existing, i))
                } else if self.local_movers.contains(&pair) {
                    Some(at(Declaration::Relocated, self.relocate_line))
                } else {
                    // A local stayer is kept by its raw key (`Declared.kept`
                    // holds raw keys); the writer refused a mover of a kept key.
                    self.kept.get(&key).map(|&i| at(Declaration::Kept, i))
                }
            }
        }
    }
}

/// Why the writer wrote nothing. Every cause names what it refuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteError {
    /// The basis's rule is not valid.
    BadRule(String),
    /// A part is not the one the root names (`part_mismatch`), or fails
    /// its invariants.
    BadPart { part: &'static str, detail: String },
    /// The names were read from other observers or another rule than the
    /// basis's (`names_mismatch`).
    NamesMismatch(String),
    /// A key to be written has no name in the facts (`no_name`).
    NoName { key: Digest, file: Option<Vec<u8>> },
    /// A name that `slip declare` cannot read back as written
    /// (`name_not_writable`).
    NameNotWritable { key: Digest, name: String, why: &'static str },
    /// One text and kind name two keys that lines would write
    /// (`ambiguous_name`): `slip declare` resolves a name to one key.
    AmbiguousName { name: String, kind: KeyKind, first: Digest, second: Digest },
    /// A kept key that is also the key of a mover (`kept_beside_mover`):
    /// a local stayer and a mover of the same key in another file, or a
    /// stayer and a mover of one key. `spec/verify.md` §9.2 "A stated
    /// limit: TU-local entities of one name": one observer is stale
    /// whether or not the key is kept, so the edit cannot be declared.
    KeptBesideMover { key: Digest, kept_file: Option<Vec<u8>>, mover_file: Option<Vec<u8>> },
    /// A resident is listed while a mover that collides with it moves
    /// (`resident_collides_with_mover`; 09 §12.1, S5: the mover must stay).
    ResidentCollidesWithMover { mover: Digest, resident: Digest },
    /// The basis has residents and movers and no collision check was given
    /// (`collisions_not_checked`): S5 (WP-196) is not in the fold.
    CollisionsNotChecked { residents: usize, movers: usize },
    /// A key both a program-wide and a local resident
    /// (`resident_in_two_classes`): `slip declare` refuses such an entity.
    ResidentInTwoClasses { key: Digest },
    /// The `Declared` the lists make is refused by the model.
    Declared(String),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = |p: &Option<Vec<u8>>| {
            p.as_ref().map_or_else(
                || "program-wide".to_owned(),
                |p| String::from_utf8_lossy(p).into_owned(),
            )
        };
        match self {
            WriteError::BadRule(s) => write!(f, "declared writer: bad rule: {s}"),
            WriteError::BadPart { part, detail } => {
                write!(f, "declared writer: part_mismatch: {part}: {detail}")
            }
            WriteError::NamesMismatch(s) => write!(f, "declared writer: names_mismatch: {s}"),
            WriteError::NoName { key, file } => {
                write!(f, "declared writer: no_name: the key {key} ({}) has no name", path(file))
            }
            WriteError::NameNotWritable { key, name, why } => {
                write!(f, "declared writer: name_not_writable: `{name}` ({key}): {why}")
            }
            WriteError::AmbiguousName { name, kind, first, second } => write!(
                f,
                "declared writer: ambiguous_name: `[{}] {name}` names {first} and {second}",
                kind.name()
            ),
            WriteError::KeptBesideMover { key, kept_file, mover_file } => write!(
                f,
                "declared writer: kept_beside_mover: the key {key} stays ({}) and moves ({}); \
                 an edit that keeps one entity of a key and moves another cannot be declared \
                 (spec/verify.md §9.2, TU-local entities of one name)",
                path(kept_file),
                path(mover_file)
            ),
            WriteError::ResidentCollidesWithMover { mover, resident } => write!(
                f,
                "declared writer: resident_collides_with_mover: the resident {resident} is \
                 listed and the mover {mover} that collides with it moves (09 §12.1, S5)"
            ),
            WriteError::CollisionsNotChecked { residents, movers } => write!(
                f,
                "declared writer: collisions_not_checked: {residents} resident(s) and \
                 {movers} mover(s) and no destination collision check (S5, WP-196)"
            ),
            WriteError::ResidentInTwoClasses { key } => write!(
                f,
                "declared writer: resident_in_two_classes: the resident {key} is program-wide \
                 and local"
            ),
            WriteError::Declared(s) => write!(f, "declared writer: declared: {s}"),
        }
    }
}

impl std::error::Error for WriteError {}

// ---------------------------------------------------------------------------
// The writer

fn ident_name(path: &[Vec<u8>]) -> String {
    MigrateRule::format_path(path)
}

/// The rule of `spec/verify.md` §2.1 that undoes `rule`: its match is the
/// namespace `to` (a post-image key), its result `from`.
pub fn undoing_rule(rule: &MigrateRule) -> Rule {
    let (from_leaf, from_prefix) = rule.from.split_last().expect("validated rule");
    let (to_leaf, to_prefix) = rule.to.split_last().expect("validated rule");
    Rule {
        parent: namespace_parent(to_prefix),
        kind: KeyKind::Namespace,
        name: Name::Identifier(to_leaf.clone()),
        disc: None,
        to_parent: namespace_parent(from_prefix),
        to_name: Name::Identifier(from_leaf.clone()),
    }
}

/// Whether `name` can be written as a line's `<text>` and read back by
/// `slip declare` as itself (`spec/verify.md` §2.3); `Err` says why not.
fn check_writable(key: Digest, name: &str) -> Result<(), WriteError> {
    let refuse = |why| Err(WriteError::NameNotWritable { key, name: name.to_owned(), why });
    if name.is_empty() {
        return refuse("empty");
    }
    if name.contains(['\n', '\r']) {
        return refuse("holds an end of line");
    }
    if name.starts_with([' ', '\t']) || name.ends_with([' ', '\t']) {
        return refuse("starts or ends with a blank, which `slip declare` trims");
    }
    if name == format!("{key}") {
        return refuse("the facts have no display name for it, only its key");
    }
    if name.contains("(unnamed)") {
        return refuse(
            "a display name of an unnamed entity, which `slip declare`'s records name otherwise",
        );
    }
    Ok(())
}

/// One entity line to write: its keyword, its name and the keys it stands
/// for.
struct Pending {
    keyword: &'static str,
    name: NameOf,
    key: Digest,
}

/// The lines of the basis (`spec/migrate.md` §8.2, §8.3).
///
/// `files` are the run's files (the ones the basis's shards were made
/// under). `collisions` is S5's result for this basis.
#[allow(clippy::too_many_lines, reason = "one writer: each check is a named refusal")]
pub fn write(
    basis: Basis<'_>,
    names: &EntityNames,
    files: &Ownership,
    collisions: Collisions<'_>,
) -> Result<DeclaredLines, WriteError> {
    let root = basis.root;
    let rule = &root.rule;
    rule.validate().map_err(|e| WriteError::BadRule(e.to_owned()))?;
    // The parts are the root's.
    for (part, bytes, want) in [
        ("stay_set", basis.stay_set.to_bytes(), root.stay_set),
        ("residents", basis.residents.to_bytes(), root.residents),
    ] {
        let got = content_digest(&bytes);
        if got != want {
            return Err(WriteError::BadPart {
                part,
                detail: format!("the part hashes to {got}; the root names {want}"),
            });
        }
    }
    basis
        .stay_set
        .validate()
        .map_err(|e| WriteError::BadPart { part: "stay_set", detail: e.to_owned() })?;
    basis
        .residents
        .validate()
        .map_err(|e| WriteError::BadPart { part: "residents", detail: e.to_owned() })?;
    if names.observers != root.observers {
        return Err(WriteError::NamesMismatch(format!(
            "the names were read from {} observer(s), the basis folds {}",
            names.observers.len(),
            root.observers.len()
        )));
    }
    if names.rule.as_ref().is_some_and(|r| r != rule) {
        return Err(WriteError::NamesMismatch("the names' facts are for another rule".to_owned()));
    }

    let stays = |k: &Digest| basis.stay_set.contains(k);

    // The movers: every ownership entry outside the stay set. S1 holds
    // every entity some observer reads as a dependency's, so each is owned
    // in every observer that declares it.
    let movers: BTreeSet<Digest> = names.entities.keys().filter(|k| !stays(k)).copied().collect();
    let local_movers: BTreeSet<(Digest, Vec<u8>)> =
        names.local.keys().filter(|(k, f)| !stays(&local_unit_key(k, f))).cloned().collect();
    // Raw key -> a file it moves in (None: program-wide).
    let mut mover_of_raw: BTreeMap<Digest, Option<Vec<u8>>> = BTreeMap::new();
    for k in &movers {
        mover_of_raw.entry(*k).or_insert(None);
    }
    for (k, f) in &local_movers {
        mover_of_raw.entry(*k).or_insert_with(|| Some(f.clone()));
    }

    // kept: the basis's `kept`, and the raw keys of its `local_kept`.
    let mut kept_names: BTreeMap<Digest, NameOf> = BTreeMap::new();
    for k in &basis.stay_set.kept {
        let Some(n) = names.entities.get(k) else {
            return Err(WriteError::NoName { key: *k, file: None });
        };
        if let Some(mf) = mover_of_raw.get(k) {
            return Err(WriteError::KeptBesideMover {
                key: *k,
                kept_file: None,
                mover_file: mf.clone(),
            });
        }
        kept_names.insert(*k, n.clone());
    }
    for lr in &basis.stay_set.local_kept {
        let Some(n) = names.local.get(&(lr.key, lr.file.clone())) else {
            return Err(WriteError::NoName { key: lr.key, file: Some(lr.file.clone()) });
        };
        if let Some(mf) = mover_of_raw.get(&lr.key) {
            return Err(WriteError::KeptBesideMover {
                key: lr.key,
                kept_file: Some(lr.file.clone()),
                mover_file: mf.clone(),
            });
        }
        if let Some(cur) = kept_names.get(&lr.key) {
            if cur != n {
                return Err(WriteError::NamesMismatch(format!(
                    "the kept key {} is `{}` and `{}`",
                    lr.key, cur.name, n.name
                )));
            }
        } else {
            kept_names.insert(lr.key, n.clone());
        }
    }

    // Residents: program-wide by key, local by key and file.
    let mut existing_names: BTreeMap<Digest, NameOf> = BTreeMap::new();
    for k in &basis.residents.existing {
        let Some(n) = names.residents.get(k) else {
            return Err(WriteError::NoName { key: *k, file: None });
        };
        existing_names.insert(*k, n.clone());
    }
    let mut local_existing_names: BTreeMap<Digest, NameOf> = BTreeMap::new();
    for lr in &basis.residents.existing_local {
        if existing_names.contains_key(&lr.key) {
            return Err(WriteError::ResidentInTwoClasses { key: lr.key });
        }
        let Some(n) = names.local_residents.get(&(lr.key, lr.file.clone())) else {
            return Err(WriteError::NoName { key: lr.key, file: Some(lr.file.clone()) });
        };
        if let Some(cur) = local_existing_names.get(&lr.key) {
            if cur != n {
                return Err(WriteError::NamesMismatch(format!(
                    "the resident {} is `{}` and `{}`",
                    lr.key, cur.name, n.name
                )));
            }
        } else {
            local_existing_names.insert(lr.key, n.clone());
        }
    }

    // S5's consequence (09 §12.1): a resident and a mover that collides with
    // it are never both listed.
    let has_residents = !existing_names.is_empty() || !local_existing_names.is_empty();
    let n_movers = movers.len() + local_movers.len();
    match collisions {
        Collisions::NotChecked => {
            if has_residents && n_movers > 0 {
                return Err(WriteError::CollisionsNotChecked {
                    residents: basis.residents.existing.len()
                        + basis.residents.existing_local.len(),
                    movers: n_movers,
                });
            }
        }
        Collisions::Checked(list) => {
            for c in list {
                let listed = existing_names.contains_key(&c.resident)
                    || local_existing_names.contains_key(&c.resident);
                if listed && !stays(&c.mover) {
                    return Err(WriteError::ResidentCollidesWithMover {
                        mover: c.mover,
                        resident: c.resident,
                    });
                }
            }
        }
    }

    // The names: each writable, and one key per (text, kind) among every
    // name the facts give (the lines' entities are resolved by name).
    let mut by_text: BTreeMap<&str, BTreeMap<KeyKind, BTreeSet<Digest>>> = BTreeMap::new();
    for (k, n) in names
        .entities
        .iter()
        .chain(names.residents.iter())
        .chain(names.local.iter().map(|((k, _), n)| (k, n)))
        .chain(names.local_residents.iter().map(|((k, _), n)| (k, n)))
    {
        by_text.entry(n.name.as_str()).or_default().entry(n.kind).or_default().insert(*k);
    }
    let mut pending: Vec<Pending> = Vec::new();
    for (k, n) in &kept_names {
        pending.push(Pending { keyword: "kept", name: n.clone(), key: *k });
    }
    for (k, n) in existing_names.iter().chain(local_existing_names.iter()) {
        pending.push(Pending { keyword: "existing", name: n.clone(), key: *k });
    }
    let mut rendered: Vec<(String, &'static str, Digest)> = Vec::with_capacity(pending.len());
    for p in &pending {
        check_writable(p.key, &p.name.name)?;
        let kinds = by_text.get(p.name.name.as_str()).expect("every pending name is a fact's");
        let same_kind = &kinds[&p.name.kind];
        if same_kind.len() > 1 {
            let mut it = same_kind.iter();
            let (a, b) = (*it.next().unwrap(), *it.next().unwrap());
            return Err(WriteError::AmbiguousName {
                name: p.name.name.clone(),
                kind: p.name.kind,
                first: a,
                second: b,
            });
        }
        let needs_kind = kinds.len() > 1 || p.name.name.starts_with('[');
        let entity = if needs_kind {
            format!("[{}] {}", p.name.kind.name(), p.name.name)
        } else {
            p.name.name.clone()
        };
        rendered.push((format!("{} {entity}", p.keyword), p.keyword, p.key));
    }
    // Order: `relocate`, then `kept`, then `existing`; within each, by text.
    rendered.sort_by(|a, b| (a.1 != "kept", &a.0).cmp(&(b.1 != "kept", &b.0)));

    let (to_leaf, to_prefix) = rule.to.split_last().expect("validated rule");
    let mut lines: Vec<String> = vec![
        format!(
            "# slip declare lines of the migration basis {} (WP-197); the run's files are the \
             command's --owned, --readonly and --rebuilt",
            root.root_digest()
        ),
        if to_prefix.is_empty() {
            format!(
                "relocate {} => :: {}",
                ident_name(&rule.from),
                String::from_utf8_lossy(to_leaf)
            )
        } else {
            format!(
                "relocate {} => {} :: {}",
                ident_name(&rule.from),
                ident_name(to_prefix),
                String::from_utf8_lossy(to_leaf)
            )
        },
    ];
    let relocate_line = 1;
    let mut kept_line = BTreeMap::new();
    let mut existing_line = BTreeMap::new();
    for (text, keyword, key) in rendered {
        let i = lines.len();
        lines.push(text);
        if keyword == "kept" {
            kept_line.insert(key, i);
        } else {
            existing_line.insert(key, i);
        }
    }
    let mut existing_local_line = BTreeMap::new();
    let mut existing_pw_line = BTreeMap::new();
    for (k, i) in existing_line {
        if existing_names.contains_key(&k) {
            existing_pw_line.insert(k, i);
        } else {
            for lr in &basis.residents.existing_local {
                if lr.key == k {
                    existing_local_line.insert((lr.key, lr.file.clone()), i);
                }
            }
        }
    }

    let existing_local: Vec<ExistingLocal> = basis
        .residents
        .existing_local
        .iter()
        .map(|lr| ExistingLocal { key: lr.key, file: lr.file.clone() })
        .collect();
    let declared = Declared::new(vec![undoing_rule(rule)], vec![], vec![], vec![])
        .and_then(|d| d.with_kept(kept_names.keys().copied().collect()))
        .and_then(|d| d.with_existing(basis.residents.existing.clone(), existing_local))
        .map_err(|e| WriteError::Declared(e.to_string()))?
        .with_files(Some(files.clone()));
    declared.validate().map_err(|e| WriteError::Declared(e.to_string()))?;

    let from_key = match namespace_parent(&rule.from) {
        slip_model::keys::Parent::Unit(id) => id,
        _ => unreachable!("a non-empty path names a namespace"),
    };
    let mut text = String::new();
    for l in &lines {
        text.push_str(l);
        text.push('\n');
    }
    Ok(DeclaredLines {
        declared,
        text,
        files: files.clone(),
        lines,
        relocate_line,
        from_key,
        kept: kept_line,
        existing: existing_pw_line,
        existing_local: existing_local_line,
        movers,
        local_movers,
    })
}
