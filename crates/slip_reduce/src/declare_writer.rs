//! The declared writer (WP-197, M4-V1; **trusted base**;
//! `spec/migrate.md` §8, `docs/design/09-namespace-migration.md` §12.1).
//!
//! From a basis (its root, its stay set and its residents), the keys of its
//! entities read from the same fact blobs, and the run's files, the one
//! writer of a migration's declared changes: the rule that undoes
//! `relocate <from> => <to>` (`spec/verify.md` §2.1), the run's files,
//! `kept` (09 §4: the basis's `kept` and the raw keys of its `local_kept`),
//! `existing` and `existing_local` (the residents, WP-144's two classes).
//! It gives them twice, as one value: the [`Declared`] it means, built from
//! keys, and the `slip declare` lines (`spec/verify.md` §2.3) that render it
//! for a person to read and run again. The lines name entities by the
//! records' §6.1 names, which `slip declare`'s resolver ([`LineResolver`])
//! gives, and every line is read back through that resolver before the
//! text is given out ([`DeclaredLines::checked_text`]): a line that names
//! anything but the writer's entity is refused. [`DeclaredLines::declared_as`]
//! is the interface 08's `expect_relocated`, `expect_kept` and
//! `expect_existing` call (API-R1a).
//!
//! It refuses, naming the cause, every basis for which the lines would
//! not mean what the basis says: a key kept beside a mover of the same key
//! (`spec/verify.md` §9.2, "TU-local entities of one name"), a resident
//! beside a mover it collides with (09 §12.1, S5), residents and movers
//! with no collision check, an entity no text names alone, a text that
//! reads back wrong, and parts that are not the root's.
//!
//! Linear in the stay set, the residents and the ownership entries; one
//! pass over the shards and one read of each distinct fact blob for the
//! keys; one read-back of the text. Pure over model types (no Kiln, no
//! transform host): the resolver is the caller's.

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
/// (`OwnershipEntry` or `ExistingEntry`: `slip_digest::display_name`). The
/// writer uses the kind; the name is for diagnostics and for the
/// `two_names` check, never for a line (lines use the records' §6.1 names).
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

/// S5's complete list of destination collisions for one basis, as the fold
/// that made the basis proves it. Only this crate builds one (WP-196's fold,
/// when S5 lands); tests build one with
/// [`CheckedCollisions::unproven_for_tests`] (feature `testing`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckedCollisions<'a> {
    list: &'a [Collision],
}

impl<'a> CheckedCollisions<'a> {
    /// The collisions (empty: S5 ran and found none).
    pub fn list(&self) -> &'a [Collision] {
        self.list
    }

    /// A list no fold proved, for tests only (`testing`; never the product).
    #[cfg(feature = "testing")]
    pub fn unproven_for_tests(list: &'a [Collision]) -> CheckedCollisions<'a> {
        CheckedCollisions { list }
    }
}

/// Whether the basis's movers were checked against its residents (S5,
/// WP-196). Not in the fold yet: until it is, a basis with both residents
/// and movers is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Collisions<'a> {
    NotChecked,
    /// S5's complete list for this basis, from the fold that made it.
    Checked(CheckedCollisions<'a>),
}

// ---------------------------------------------------------------------------
// The resolver the lines are read back through

/// The images a line's text is resolved in (`spec/verify.md` §2.3): an
/// `existing` line in the pre-images, a `kept` line in the post-images
/// under the rules and `existing` lists the lines give.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LineSet {
    PreImages,
    PostMapped,
}

/// How a line names an entity: `[<kind>] <text>` when `with_kind`, else
/// `<text>` (`slip declare`'s `Entity`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineEntity {
    /// The kind of the unit the text names.
    pub kind: KeyKind,
    /// Whether the line must give the kind (the text names units of other
    /// kinds too).
    pub with_kind: bool,
    /// A unit's name as `spec/verify.md` §6.1 renders it.
    pub text: String,
}

/// What one `kept` or `existing` line read back to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineKeys {
    /// The entities the line names, with their kinds.
    pub keys: Vec<(Digest, KeyKind)>,
    /// For an `existing` line of a local entity, the `(key, file)` entries
    /// it gives `Declared.existing_local`, ascending.
    pub local: Vec<(Digest, Vec<u8>)>,
}

/// A text as `slip declare` reads it: the `Declared` (without its files),
/// and what each `kept` and `existing` line names, by line number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadBack {
    pub declared: Declared,
    pub lines: BTreeMap<u64, LineKeys>,
}

/// `slip declare` refused a text: the first line it refused and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadBackError {
    pub line: u64,
    pub detail: String,
}

/// `slip declare`'s resolver over the run's images (`spec/migrate.md` §8.4):
/// the records' §6.1 names, and the reading of a text. The product's is
/// `slip_cli::declare::readback::Readback`; the writer reads back every line
/// it writes through it and refuses a line that names anything else.
pub trait LineResolver {
    /// A text that names the entity `key` (of `kind`, as the facts give it)
    /// in `set` and no other unit; `Err` says why there is none.
    fn entity(&self, set: LineSet, key: Digest, kind: KeyKind) -> Result<LineEntity, String>;
    /// The text read as `slip declare` reads it.
    fn read_back(&self, text: &str) -> Result<ReadBack, ReadBackError>;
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
    /// The line's number in [`DeclaredLines::checked_text`], from 1.
    pub line: u64,
    /// The line, without its end of line.
    pub text: &'a str,
}

/// The declared changes the writer means, and their `slip declare` text,
/// read back. Only [`write`] makes one.
#[derive(Clone, Debug)]
pub struct DeclaredLines {
    declared: Declared,
    text: String,
    files: Ownership,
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
    /// The declared changes, with the run's files: what verification uses.
    /// Authoritative.
    pub fn declared(&self) -> &Declared {
        &self.declared
    }

    /// The `slip declare` text (`spec/verify.md` §2.3) of
    /// [`DeclaredLines::declared`] but its files (the command takes them as
    /// [`DeclaredLines::args`]). Every entity line of it was read back
    /// through the resolver and named the writer's entity, and the whole
    /// text read back to `declared`.
    pub fn checked_text(&self) -> &str {
        &self.text
    }

    /// The run's files.
    pub fn files(&self) -> &Ownership {
        &self.files
    }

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
    /// which line (`spec/migrate.md` §8.5). `None` means **unknown**, and a
    /// consumer must refuse: no line is known to declare the entity (a
    /// dependency's entity in every observer that declares it, an entity the
    /// basis does not have, or one the facts do not list, such as a nested
    /// namespace or a using-declaration under `from`).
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
    /// A text that cannot be one line (`name_not_writable`).
    NameNotWritable { key: Digest, name: String, why: &'static str },
    /// The resolver has no text that names the key alone in the images its
    /// line is resolved in (`no_text`): no unit of that key, or every name
    /// of it names another unit too.
    NoText { key: Digest, file: Option<Vec<u8>>, why: String },
    /// A line, read back through `slip declare`'s resolver, is refused or
    /// names something other than the writer's entity, or the whole text
    /// reads back to another `Declared` (`text_reads_back_wrong`; `line`
    /// `None`). The writer never writes a line that resolves to anything
    /// else (`spec/migrate.md` §8.4).
    TextReadsBackWrong { line: Option<u64>, text: String, detail: String },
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
            WriteError::NoText { key, file, why } => write!(
                f,
                "declared writer: no_text: no line can name the key {key} ({}): {why}",
                path(file)
            ),
            WriteError::TextReadsBackWrong { line, text, detail } => match line {
                Some(n) => {
                    write!(f, "declared writer: text_reads_back_wrong: line {n} `{text}`: {detail}")
                }
                None => write!(f, "declared writer: text_reads_back_wrong: {detail}"),
            },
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
    Ok(())
}

/// One entity line to write: its keyword, the key and kind it names, and
/// for a local resident the `(key, file)` entries it stands for.
struct Pending {
    keyword: &'static str,
    key: Digest,
    kind: KeyKind,
    file: Option<Vec<u8>>,
    local: Vec<(Digest, Vec<u8>)>,
}

/// The lines of the basis (`spec/migrate.md` §8.2, §8.3).
///
/// `files` are the run's files (the ones the basis's shards were made
/// under). `collisions` is S5's result for this basis. `resolver` is
/// `slip declare`'s over the run's images: it names each entity, and every
/// line written is read back through it (`spec/migrate.md` §8.4).
#[allow(clippy::too_many_lines, reason = "one writer: each check is a named refusal")]
pub fn write(
    basis: Basis<'_>,
    names: &EntityNames,
    files: &Ownership,
    collisions: Collisions<'_>,
    resolver: &dyn LineResolver,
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
        Collisions::Checked(checked) => {
            for c in checked.list() {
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

    // The lines' entities, each named by the resolver in the images its line
    // is resolved in (the records' §6.1 names).
    let mut pending: Vec<Pending> = Vec::new();
    for (k, n) in &kept_names {
        pending.push(Pending { keyword: "kept", key: *k, kind: n.kind, file: None, local: vec![] });
    }
    for (k, n) in &existing_names {
        pending.push(Pending {
            keyword: "existing",
            key: *k,
            kind: n.kind,
            file: None,
            local: vec![],
        });
    }
    for (k, n) in &local_existing_names {
        let local: Vec<(Digest, Vec<u8>)> = basis
            .residents
            .existing_local
            .iter()
            .filter(|lr| lr.key == *k)
            .map(|lr| (lr.key, lr.file.clone()))
            .collect();
        let file = local.first().map(|(_, f)| f.clone());
        pending.push(Pending { keyword: "existing", key: *k, kind: n.kind, file, local });
    }
    let mut rendered: Vec<(String, &Pending, KeyKind)> = Vec::with_capacity(pending.len());
    for p in &pending {
        let set = if p.keyword == "kept" { LineSet::PostMapped } else { LineSet::PreImages };
        let e = resolver.entity(set, p.key, p.kind).map_err(|why| WriteError::NoText {
            key: p.key,
            file: p.file.clone(),
            why,
        })?;
        check_writable(p.key, &e.text)?;
        let entity = if e.with_kind || e.text.starts_with('[') {
            format!("[{}] {}", e.kind.name(), e.text)
        } else {
            e.text.clone()
        };
        rendered.push((format!("{} {entity}", p.keyword), p, e.kind));
    }
    // Order: `relocate`, then `kept`, then `existing`; within each, by text.
    rendered.sort_by(|a, b| (a.1.keyword != "kept", &a.0).cmp(&(b.1.keyword != "kept", &b.0)));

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
    let mut existing_pw_line = BTreeMap::new();
    let mut existing_local_line = BTreeMap::new();
    // What each entity line must read back to: its line number, the key and
    // kind, and the local entries.
    let mut expect: Vec<(u64, LineKeys)> = Vec::with_capacity(rendered.len());
    for (text, p, kind) in rendered {
        let i = lines.len();
        lines.push(text);
        expect.push((i as u64 + 1, LineKeys { keys: vec![(p.key, kind)], local: p.local.clone() }));
        if p.keyword == "kept" {
            kept_line.insert(p.key, i);
        } else if p.local.is_empty() {
            existing_pw_line.insert(p.key, i);
        } else {
            for pair in &p.local {
                existing_local_line.insert(pair.clone(), i);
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
    declared.validate().map_err(|e| WriteError::Declared(e.clone()))?;

    let slip_model::keys::Parent::Unit(from_key) = namespace_parent(&rule.from) else {
        unreachable!("a non-empty path names a namespace")
    };
    let mut text = String::new();
    for l in &lines {
        text.push_str(l);
        text.push('\n');
    }
    read_back(resolver, &text, &lines, &expect, &declared)?;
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

/// Reads `text` back through `resolver` (`spec/migrate.md` §8.4): every
/// entity line must name exactly the key (and kind) and the local entries
/// the writer wrote it for, and the whole text must read back to `declared`.
fn read_back(
    resolver: &dyn LineResolver,
    text: &str,
    lines: &[String],
    expect: &[(u64, LineKeys)],
    declared: &Declared,
) -> Result<(), WriteError> {
    let line_text = |n: u64| {
        usize::try_from(n)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| lines.get(i))
            .cloned()
            .unwrap_or_default()
    };
    let back = resolver.read_back(text).map_err(|e| WriteError::TextReadsBackWrong {
        line: Some(e.line),
        text: line_text(e.line),
        detail: format!("`slip declare` refuses it: {}", e.detail),
    })?;
    for (n, want) in expect {
        let got = back.lines.get(n).cloned().unwrap_or_default();
        if got != *want {
            let show = |k: &LineKeys| {
                let keys: Vec<String> =
                    k.keys.iter().map(|(d, kind)| format!("{d} ({})", kind.name())).collect();
                format!("[{}] with {} local entries", keys.join(", "), k.local.len())
            };
            return Err(WriteError::TextReadsBackWrong {
                line: Some(*n),
                text: line_text(*n),
                detail: format!("it names {}, not {}", show(&got), show(want)),
            });
        }
    }
    let back = back.declared.with_files(declared.files().cloned());
    if back != *declared {
        return Err(WriteError::TextReadsBackWrong {
            line: None,
            text: String::new(),
            detail: "the text reads back to another `Declared` than the writer's".to_owned(),
        });
    }
    Ok(())
}
