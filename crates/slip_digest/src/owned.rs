//! Ownership under rules (`spec/verify.md` §2.1 "Rules rename owned
//! entities only", `spec/digest.md` §3.4 "Ownership"). Work package
//! WP-110.
//!
//! Under a non-empty rule table the walk is given [`ReadOnly`], a
//! predicate over the image's files. An entity is a **dependency entity**
//! if one of its declarations lies in a read-only file (by its expansion
//! location; no location in a file is read-only; a file entered through
//! an include chain that passes through a read-only file is read-only)
//! or has its name token spelled in one (a dependency macro's body), if
//! it is a specialisation, or an implicit deduction guide, of a dependency
//! template, or if it is an implicitly declared member of a dependency
//! class; otherwise it is **owned** ([`Walk::owned`], once per entity).
//! A rule matches an owned entity only (`Walk::rule_applies`, rule 1),
//! and the namespaces around a member are keyed from the member's point
//! of view (`Walk::namespace_parent` in `keys.rs`, rule 2).
//!
//! Under an empty table nothing here is read: [`Walk::rule_applies`] is
//! `false` before it asks, and `namespace_parent` is `unit_parent`.
//!
//! **Rebuilt files** (WP-118, `spec/verify.md` §2.1). A file has one of
//! three classes ([`Class`]): owned, rebuilt (a file the build writes
//! again from source in the run), or read-only. For every question asked
//! here a rebuilt file answers as an owned one does, on its own path and
//! on an include chain, with one exception (R2.2): a declaration of an
//! entity with C language linkage that lies in a rebuilt file lies in a
//! read-only file. The chain of an inclusion has three answers
//! ([`Chain`]): read-only, or clear with the set of the `rebuilt` entries
//! on it; the set is accounting only (`rule_use.rs`, R6.4), so the
//! decisions read two states as before.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use slip_kiln::inclusions::{InclusionOutcome, PpEventKind, SkippedTarget};
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::linkage::Linkage;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::source::{FileId, FileOrigin, Loc, SourceManager};
use slip_model::Digest;
use slip_model::keys::KeyKind;
use slip_model::ownership::{SkippedGroup, SkippedInclude, SkippedIncludes};
use slip_model::transform::{FileClass, Ownership};

use crate::openers::{self, Asked, BeforeImage, Id, Opener};

use crate::Cause;
use crate::keys::{KEY_CYCLE, KeyRes, Role, info};
use crate::pure::{Filter, InProgress};
use crate::units::REDECL_LIMIT;
use crate::walk::{TOO_DEEP, Walk};

/// The class of one file of the image (`spec/verify.md` §2.1, WP-118):
/// what the walk is told of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    /// The run owns it.
    Owned,
    /// The build writes it again from source in the run; the index of the
    /// longest entry that covers it in `Ownership.rebuilt`.
    Rebuilt(u32),
    /// Read-only: a dependency's.
    ReadOnly,
}

/// Which files of the image are read-only (`spec/edits.md` §2.1), for the
/// walk under a non-empty rule table: `true` for a file the run may not
/// edit. With [`ReadOnlyFiles`], each file's [`Class`] (WP-118).
///
/// A predicate over Kiln's file ids, made by the caller: the walk knows
/// neither the run's `Ownership` (in subject paths) nor how the image's
/// files map to subject paths (the verify job's roots, `spec/verify.md`
/// §5.1); the caller knows both, and [`ReadOnlyFiles`] is the one way
/// this crate offers to join them. Borrowed, so that `Options` stays
/// `Copy`; `Sync`, so that it stays `Sync` (a worker shares one across
/// its threads). The walk asks each file it reaches once
/// (`OwnedState::files`).
#[derive(Clone, Copy)]
pub struct ReadOnly<'a> {
    files: Inner<'a>,
    /// [`Self::with_skipped_includes`].
    skipped: Option<&'a SkippedIncludePolicy<'a>>,
}

/// What the caller knows of the skipped `#include`s of read-only files, for
/// limit (iii) of `spec/verify.md` §2.1 (WP-242): given to the walk whose
/// ownership answer the run judges, with
/// [`ReadOnly::with_skipped_includes`].
#[derive(Clone, Copy)]
pub struct SkippedIncludePolicy<'a> {
    /// The run declares its closed world: a skipped include of an owned
    /// file is listed and refuses nothing, and neither does a group that an
    /// owned macro skips.
    pub closed_world: bool,
    /// The change and the image before it: an opener that the change gives
    /// another outcome refuses, in either world. `None` for a reader without
    /// a before image: none of its openers can be said to turn, and verify
    /// compares nothing of it.
    pub before: Option<&'a dyn BeforeImage>,
    /// An owned or rebuilt file whose path ends with a header name (its
    /// whole components), for a name the front end found no file for.
    pub owned_named: &'a (dyn Fn(&str) -> Option<Vec<u8>> + Sync),
}

#[derive(Clone, Copy)]
enum Inner<'a> {
    Every,
    NoFile,
    Files(&'a ReadOnlyFiles),
    Fn(&'a (dyn Fn(FileId) -> bool + Sync)),
}

impl std::fmt::Debug for SkippedIncludePolicy<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SkippedIncludePolicy(closed_world: {})", self.closed_world)
    }
}

impl<'a> ReadOnly<'a> {
    /// Every file is read-only: every entity is a dependency entity, no
    /// rule matches, and every key is the key of the empty table. What
    /// the walk is given when ownership is not known (the map phase,
    /// whose table is empty, and any caller without a run's files):
    /// knowing less never accepts more.
    pub const EVERY_FILE: ReadOnly<'static> = ReadOnly { files: Inner::Every, skipped: None };

    /// No file is read-only: every entity with a location in a file is
    /// owned (WP-103's behaviour, for tests that compare with it).
    pub const NO_FILE: ReadOnly<'static> = ReadOnly { files: Inner::NoFile, skipped: None };

    /// The files [`ReadOnlyFiles`] decided: the verify job's.
    pub fn files(files: &'a ReadOnlyFiles) -> ReadOnly<'a> {
        ReadOnly { files: Inner::Files(files), skipped: None }
    }

    /// With the check of the skipped `#include`s of read-only files
    /// (`spec/verify.md` §2.1 limit (iii), WP-242). A walk without it (the
    /// map phase, a survey, the pre-image) says nothing of them.
    #[must_use]
    pub fn with_skipped_includes(self, policy: &'a SkippedIncludePolicy<'a>) -> ReadOnly<'a> {
        ReadOnly { skipped: Some(policy), ..self }
    }

    /// Any predicate (a test's).
    pub fn new(f: &'a (dyn Fn(FileId) -> bool + Sync)) -> ReadOnly<'a> {
        ReadOnly { files: Inner::Fn(f), skipped: None }
    }

    /// The class of `file`: [`Self::EVERY_FILE`] answers read-only,
    /// [`Self::NO_FILE`] owned, a predicate owned or read-only; only
    /// [`ReadOnlyFiles`] answers rebuilt.
    pub fn class(&self, file: FileId) -> Class {
        match self.files {
            Inner::Files(f) => f.class(file),
            Inner::Every => Class::ReadOnly,
            Inner::Fn(f) if f(file) => Class::ReadOnly,
            Inner::NoFile | Inner::Fn(_) => Class::Owned,
        }
    }

    /// Whether `file` is read-only (its class is [`Class::ReadOnly`]).
    pub fn read_only(&self, file: FileId) -> bool {
        self.class(file) == Class::ReadOnly
    }

    /// Every file is read-only ([`Self::EVERY_FILE`]).
    pub(crate) fn is_every_file(&self) -> bool {
        matches!(self.files, Inner::Every)
    }

    /// No file is read-only ([`Self::NO_FILE`]).
    pub(crate) fn is_no_file(&self) -> bool {
        matches!(self.files, Inner::NoFile)
    }
}

impl std::fmt::Debug for ReadOnly<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self.files {
            Inner::Every => "EVERY_FILE",
            Inner::NoFile => "NO_FILE",
            Inner::Files(_) => "files",
            Inner::Fn(_) => "fn",
        };
        match self.skipped {
            None => write!(f, "ReadOnly({what})"),
            Some(policy) => write!(f, "ReadOnly({what}, {policy:?})"),
        }
    }
}

/// The read-only files of one image, decided once per buffer of its
/// source manager (`spec/verify.md` §2.1, §5.1): what the verify job
/// gives the walk of an image under a non-empty rule table, through
/// [`ReadOnly::files`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadOnlyFiles {
    /// By `FileId::index`.
    classes: Vec<Class>,
}

impl ReadOnlyFiles {
    /// A buffer is read-only unless `files` is given, the image maps it to
    /// a subject path (`subject_path`, the walk's `Input::subject_path`:
    /// empty for a buffer that is no file), and an entry covers the path
    /// (`Ownership::class_of`: the longest covering entry decides; a path
    /// that is not absolute is covered by none). Owned or rebuilt by the
    /// list of that entry (WP-118).
    pub fn new(
        files: Option<&Ownership>,
        sm: &SourceManager,
        subject_path: &dyn Fn(FileId) -> Vec<u8>,
    ) -> ReadOnlyFiles {
        let classes = sm
            .file_ids()
            .map(|f| match files {
                None => Class::ReadOnly,
                Some(o) => {
                    let path = subject_path(f);
                    if path.is_empty() {
                        return Class::ReadOnly;
                    }
                    match o.class_of(&path) {
                        (FileClass::Owned, _) => Class::Owned,
                        (FileClass::Rebuilt, Some(i)) => match u32::try_from(i) {
                            Ok(i) => Class::Rebuilt(i),
                            Err(_) => Class::ReadOnly,
                        },
                        (FileClass::Rebuilt | FileClass::ReadOnly, _) => Class::ReadOnly,
                    }
                }
            })
            .collect();
        ReadOnlyFiles { classes }
    }

    /// The class of `file`; a buffer made after [`Self::new`] is read-only.
    pub fn class(&self, file: FileId) -> Class {
        self.classes.get(file.index()).copied().unwrap_or(Class::ReadOnly)
    }

    /// Whether `file` is read-only; a buffer made after [`Self::new`] is.
    pub fn read_only(&self, file: FileId) -> bool {
        self.class(file) == Class::ReadOnly
    }
}

/// The include chain of one inclusion (`spec/verify.md` §2.1, WP-118
/// R3.1): a file on it is read-only by its own path (or it is longer than
/// `INCLUDE_CHAIN_LIMIT`), or none is, with the set of the `rebuilt`
/// entries that cover a file on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chain {
    ReadOnly,
    Clear(SetId),
}

/// Where a file location is (WP-118): read-only (its file by its own path,
/// or its chain), or clear, with the set of the `rebuilt` entries of its
/// chain and of its own file, and its own file when that is rebuilt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum At {
    ReadOnly,
    Clear { set: SetId, own: Option<FileId> },
}

/// A set of indices into `Ownership.rebuilt`, interned
/// ([`Sets`]); `SetId(0)` is the empty set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct SetId(u32);

impl SetId {
    pub(crate) const EMPTY: SetId = SetId(0);
}

/// The sets of `rebuilt` entries the walk met, interned. With no rebuilt
/// file only the empty set exists.
pub(crate) struct Sets {
    list: Vec<Vec<u32>>,
    ids: HashMap<Vec<u32>, SetId>,
}

impl Default for Sets {
    fn default() -> Sets {
        Sets { list: vec![Vec::new()], ids: HashMap::from([(Vec::new(), SetId::EMPTY)]) }
    }
}

impl Sets {
    /// The entries of `s`, ascending.
    pub(crate) fn get(&self, s: SetId) -> &[u32] {
        self.list.get(s.0 as usize).map_or(&[], Vec::as_slice)
    }

    /// `s` with `i` added.
    fn with(&mut self, s: SetId, i: u32) -> SetId {
        let mut v = self.get(s).to_vec();
        match v.binary_search(&i) {
            Ok(_) => return s,
            Err(at) => v.insert(at, i),
        }
        self.intern(v)
    }

    /// The union of `a` and `b`.
    fn union(&mut self, a: SetId, b: SetId) -> SetId {
        if a == b || b == SetId::EMPTY {
            return a;
        }
        if a == SetId::EMPTY {
            return b;
        }
        let mut v: Vec<u32> = self.get(a).to_vec();
        v.extend_from_slice(self.get(b));
        v.sort_unstable();
        v.dedup();
        self.intern(v)
    }

    fn intern(&mut self, v: Vec<u32>) -> SetId {
        if let Some(&id) = self.ids.get(&v) {
            return id;
        }
        let id = SetId(u32::try_from(self.list.len()).unwrap_or(u32::MAX));
        self.list.push(v.clone());
        self.ids.insert(v, id);
        id
    }
}

/// Computed state of the translation unit's inclusion table (`spec/verify.md`
/// §2.1, WP-180).
#[derive(Default)]
enum SkippedInclusions {
    /// Not yet read from `Walk::inclusions`.
    #[default]
    Unread,
    /// Read:
    /// - `tainted`: files tainted read-only in this translation unit (by a
    ///   skipped or body-not-read read-only inclusion or its transitive
    ///   closure), mapped to the first read-only file that cut the chain
    ///   (for WP-118 hints and WP-150 `Fixed.through`).
    /// - `tainted_cutters`: every read-only file on any read-only include chain
    ///   that seeded or transitively propagated taint to a file, for section 64
    ///   (`read_only_cuts`, WA1). Never read for ownership or verdict decisions.
    /// - `skipped_rebuilt`: non-tainted files that would have been tainted
    ///   had a rebuilt includer (directly or transitively) been read-only,
    ///   mapped to the union of those rebuilt entries (WP-180 S1 `relied`).
    Ready {
        tainted: HashMap<FileId, Option<FileId>>,
        tainted_cutters: HashMap<FileId, BTreeSet<FileId>>,
        skipped_rebuilt: HashMap<FileId, SetId>,
    },
    /// Fail closed (Decision 5): absent/incomplete record or unmatched target;
    /// every file answers read-only (never owned by default) and `<order>` is
    /// tainted.
    Unmatched,
}

/// Whether an inclusion directive site lies on a read-only chain (with the
/// first read-only cutter file) or a clear chain (with the set of `rebuilt`
/// entries covering the includer and its chain).
#[derive(Clone, Copy)]
enum SiteChain {
    ReadOnly(Option<FileId>),
    Clear(SetId),
}

/// Read-only skipped conditional groups hidden by a command-line `-D` or `-U`,
/// keyed by `(subject_path, line, column)` to `(occurrence_count, macro_names)`.
type CmdlineSkippedMap = BTreeMap<(Vec<u8>, u64, u64), (u64, BTreeSet<String>)>;

type PendingPlace = Option<(Vec<u8>, u64, u64, u64)>;

#[derive(Default)]
struct PendingEvidence {
    directive_end: Option<u64>,
    causes: Vec<Cause>,
    definitions: BTreeSet<(Vec<u8>, u64, u64)>,
    unknown_definition: bool,
    include: Option<SkippedInclude>,
}

/// The walk's ownership state: entities by ownership, and the keys of
/// namespaces seen from a member of the other ownership (rule 2).
#[derive(Default)]
pub(crate) struct OwnedState {
    memo: HashMap<DeclId, bool>,
    in_progress: HashSet<DeclId>,
    /// Files by class, as `ReadOnly` answered.
    files: HashMap<FileId, Class>,
    /// Inclusions, by the location of the `#include` that entered them:
    /// their include chain (WP-118: read-only, or clear with its set) and
    /// the first read-only cutter file on a read-only chain.
    inclusions: HashMap<Loc, (Chain, Option<FileId>)>,
    /// Read-only inclusion closure from `Walk::inclusions` (WP-180).
    skipped: SkippedInclusions,
    /// When `<order>` is tainted with `SKIPPED_GROUP_IN_TAINTED` (WP-180 W1),
    /// the `(subject_path, line, column)` of the skipped group's opener.
    pub(crate) skipped_group_opener: Option<(Vec<u8>, u64, u64)>,
    /// The skipped-group `<order>` causes (`SKIPPED_GROUP_IN_TAINTED`,
    /// `SKIPPED_GROUP_READS_OWNED_MACRO`) and their opener, pending until
    /// the walk knows whether a rule matched a key of the translation unit
    /// (`spec/digest.md` §3.4, WP-180 fix round 3; `Walk::apply_pending_taints`).
    pub(crate) pending: Vec<Cause>,
    /// The first directive that the change turned: then the pending causes
    /// hold though no rule matched a key.
    pub(crate) turned: Option<Loc>,
    pending_opener: Option<(Vec<u8>, u64, u64)>,
    pending_groups: BTreeMap<PendingPlace, PendingEvidence>,
    /// The pending causes were applied.
    pub(crate) pending_applied: bool,
    /// WP-180 limit (iii) option (c): read-only skipped conditional groups
    /// whose condition (or an earlier branch) read a command-line `-D`
    /// definition or `-U` undefine, and which were not already refused by
    /// rule (2). Keyed by `(subject_path, line, column)` -> `(count, macros)`.
    cmdline_skipped_groups: CmdlineSkippedMap,
    /// WP-242 (limit (iii)): what the skipped `#include`s of read-only files
    /// name ([`Walk::check_skipped_includes`]).
    pub(crate) skipped_includes: SkippedIncludes,
    /// WP-247 fix round 1 (limit (iii)): guard and once skips of read-only
    /// files whose Kiln provenance has `CMDLINE`, not the rule (2) opener:
    /// counted, not refused.
    cmdline_skips: u64,
    /// The sets of `rebuilt` entries of the chains (WP-118).
    pub(crate) sets: Sets,
    /// The read-only files that cut a chain (WP-118 R1.3 rule 3): the
    /// first read-only file met above an inclusion of a file that is not
    /// read-only by its own path. For the hints.
    pub(crate) cutters: BTreeSet<FileId>,
    /// Detailed read-only cuts for section 64 (`read_only_cuts`): per cutter,
    /// `(entered boundary non-RO files, WP-180 guard-skip tainted non-RO files)`.
    pub(crate) cut_details: BTreeMap<FileId, (BTreeSet<FileId>, BTreeSet<FileId>)>,
    /// Memo for `(file, include_loc)` sites already recorded into `cut_details`.
    cut_site_seen: HashSet<(FileId, Loc)>,
    /// Cycles met (an entity asked again while its ownership is being
    /// decided): what is decided while one is met is not memoised.
    pub(crate) cycles: u64,
    /// Set by `records::facts` (`slip declare`), which asks ownership
    /// after a walk under the empty table: ownership does not depend on
    /// the table, and that walk's keys are not read for it.
    pub query: bool,
    /// The key of a namespace (its entity) under the view `.1` (`true`:
    /// owned, rules apply along the chain) when that is not the
    /// namespace's own ownership, paired with intrinsic `DEPTH_LIMIT` height
    /// (WP-208).
    pub views: HashMap<(DeclId, bool), (KeyRes, u32)>,
    /// Set when the walk forms its lists of ownership (`own_lists.rs`,
    /// WP-146): `ns_parents` and `keyed` are kept.
    pub record_parents: bool,
    /// The namespace (its entity) each entity (its entity) was keyed
    /// under, in any view (`Walk::namespace_parent`): the chain of
    /// namespaces `own_lists.rs` climbs. Kept only with `record_parents`.
    pub ns_parents: HashMap<DeclId, DeclId>,
    /// Each entity whose own key `Walk::keys` memoises: whether the key
    /// was formed under the rules (`Walk::rule_applies` as `Walk::key_in`
    /// asked it: owned), and the key before the table. Kept only with
    /// `record_parents`, beside the memo, so that the lists read the
    /// ownership the key was formed under, not `Walk::owned` again
    /// (WP-146 ruling 2, F5).
    pub keyed: HashMap<DeclId, (bool, slip_model::keys::Key)>,
}

/// A skipped inclusion in a read-only chain named a file that could not be
/// matched to an entered file (`spec/verify.md` §2.1, WP-180 Decision 5).
const UNMATCHED_SKIPPED: Cause = Cause::Unaccounted("owned/unmatched-skipped-inclusion");

/// Kiln's inclusion table was truncated or ran out of location space
/// (`RecordFlags::TRUNCATED` / `LOC_SPACE_EXHAUSTED`, WP-180 Decision 5).
const INCOMPLETE_INCLUSIONS: Cause = Cause::Unaccounted("owned/incomplete-inclusions");

/// A walk under rules with per-file ownership was given no inclusion table
/// (`Input::inclusions` is `None`, WP-180 fail closed).
const NO_INCLUSIONS: Cause = Cause::Unaccounted("owned/no-inclusions");

/// Interim fail-closed guard (WP-180 fix round 1, W1): a tainted file's
/// entered instance contains a skipped conditional group whose hidden
/// directives Kiln's preprocessing record does not yet record.
const SKIPPED_GROUP_IN_TAINTED: Cause =
    Cause::Unsupported("ownership/skipped-group-in-tainted-file");

/// Interim fail-closed guard (WP-180 fix round 2, WA1–WA3): a skipped
/// conditional group in a read-only file or in an instance on a read-only
/// include chain read a macro definition located in a non-read-only file.
pub const SKIPPED_GROUP_READS_OWNED_MACRO: Cause =
    Cause::Unsupported("ownership/skipped-group-reads-owned-macro");

/// Limit (iii) (`spec/verify.md` §2.1; WP-242): a skipped `#include` in a
/// read-only file names an owned or rebuilt file. A build with other flags
/// may take the group and read that file, so `<order>` is indeterminate,
/// whatever decided the group in this run.
const SKIPPED_INCLUDE_OF_OWNED: Cause =
    Cause::Unsupported("ownership/skipped-include-of-owned-file");

/// Limit (iii) (WP-242): the same for a skipped `#include` whose operand is
/// a macro. Kiln names no file for it, so it may be an owned one.
const SKIPPED_INCLUDE_OF_MACRO: Cause = Cause::Unsupported("ownership/skipped-include-of-macro");

/// A probe key could not be formed without a more specific cause.
const PROBE_ABORT: Cause = Cause::Unaccounted("existing/probe");

/// The result of forming a probe key `U(e)` (WP-144 amendment 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProbeKey {
    /// Probe key formed cleanly without cause or abort.
    Key(Digest),
    /// Probe could not be formed cleanly (depth limit, cycle, or a cause):
    /// the candidate entity's own key receives this cause so its unit is
    /// indeterminate (never `Verified`).
    Aborted(Cause),
}

/// Depth-aborted `listed` or `existing` answers with their filters, keyed
/// by `(entity, entry_depth, probe writing)`.
type AbortAnswers = HashMap<(DeclId, u32, bool), ((bool, Option<Cause>), Filter)>;

/// The walk's state for `Declared.existing` and `Declared.existing_local`
/// (`spec/verify.md` §2.1, WP-144).
#[derive(Default)]
pub(crate) struct ExistingState {
    /// Whether a namespace entity is listed (directly or through an
    /// enclosing namespace), and any probe-abort cause if not listed.
    /// Whether a namespace is listed (`Walk::existing`), paired with any
    /// probe-abort cause and its intrinsic `DEPTH_LIMIT` height (WP-208).
    listed: HashMap<DeclId, (bool, Option<Cause>, u32)>,
    /// Depth-aborted `listed_res` results, keyed by `(entity, entry_depth,
    /// probe writing)` (WP-208 FR1), with their filters (`pure.rs`). Not
    /// swapped in probe writing, so the mode is in the key: out of it, the
    /// probe keys a computation checks are in a set that starts empty;
    /// in it, they are in the probe's own (fix round 3).
    listed_abort: AbortAnswers,
    pub(crate) listed_in_progress: InProgress,
    /// Whether an owned non-namespace entity is existing (`Walk::existing`),
    /// paired with any probe-abort cause and its intrinsic `DEPTH_LIMIT`
    /// height (WP-208).
    memo: HashMap<DeclId, (bool, Option<Cause>, u32)>,
    /// Depth-aborted `existing_res` results, keyed by `(entity, entry_depth,
    /// probe writing)` as `listed_abort` (WP-208 FR1, fix round 3).
    existing_abort: AbortAnswers,
    pub(crate) in_progress: InProgress,
    /// Cycles met while deciding `listed` or `existing`: nothing decided
    /// above one is memoised.
    cycles: u64,
    /// Memo of probe keys `U(e)` (amendment 2), by entity, paired with
    /// intrinsic `DEPTH_LIMIT` height (WP-208).
    pub(crate) probe_u: HashMap<DeclId, (ProbeKey, u32)>,
    /// Depth-aborted probe keys `U(e)`, keyed by `(entity, entry_depth)`
    /// (WP-208 FR1).
    /// Always computed in probe writing, so its filter is of the probe's
    /// sets.
    pub(crate) probe_u_abort: HashMap<(DeclId, u32), (ProbeKey, Filter)>,
    /// Probe-abort causes recorded at top level (`depth == 0`) or during
    /// `ns_table` construction, so an entity whose probe aborted remains
    /// indeterminate even if `probe_memos` warms up later.
    pub(crate) probe_causes: HashMap<DeclId, Cause>,
    /// Indices into `Walk::existing` matched by some entity (section 34).
    pub(crate) used_existing: BTreeSet<usize>,
    /// Indices into `Walk::existing_local` matched by some entity (section 34).
    pub(crate) used_local: BTreeSet<usize>,
    /// Counterfactual oracle override (`records::key_agreement`): when
    /// `Some((default, flipped))`, any probe abort (including `KEY_CYCLE`)
    /// resolves cleanly with no cause as `!default` if the entity is in
    /// `flipped`, else `default`, and records the entity in `override_hits`.
    pub(crate) probe_override: Option<(bool, HashSet<DeclId>)>,
    /// Entities whose probe aborted while `probe_override` was active.
    pub(crate) override_hits: BTreeSet<DeclId>,
}

impl Walk<'_> {
    /// Whether either entity-level `existing` list (`existing` or
    /// `existing_local`) is non-empty. `existing_openings` is presence-only
    /// for namespaces and never makes any non-namespace entity existing.
    pub(crate) fn has_existing_entities(&self) -> bool {
        !self.existing.is_empty() || !self.existing_local.is_empty()
    }

    /// Whether any `existing` list (`existing`, `existing_local`, or
    /// `existing_openings`) is non-empty.
    pub(crate) fn has_existing(&self) -> bool {
        self.has_existing_entities() || !self.existing_openings.is_empty()
    }

    /// The subject path of declaration `d`'s expansion location (`file(d)` of
    /// WP-144 and WP-172): `None` when the expansion location lies in no file
    /// ([`Walk::buffer_of`]) or its subject path is empty.
    pub(crate) fn decl_file(&self, d: DeclId) -> Option<Vec<u8>> {
        let loc = self.sm.expansion_loc(self.ast.decls.get(d).loc());
        let fid = self.buffer_of(loc)?;
        let path = (self.subject_path)(fid);
        (!path.is_empty()).then_some(path)
    }

    /// Whether non-namespace entity `e` of key kind `kind` is program-wide
    /// (WP-144 amendment 1, shared with `own_lists.rs` `candidate` less
    /// its deduction-guide clause): not a namespace, not repeatable, not a
    /// part (`resolved`/`default_argument`) or an operand unit (WP-156),
    /// not internal linkage, not in
    /// or under an unnamed namespace.
    pub(crate) fn is_program_wide(&self, e: DeclId, kind: KeyKind) -> bool {
        if kind == KeyKind::Namespace
            || crate::units::repeatable(kind)
            || matches!(
                kind,
                KeyKind::Resolved
                    | KeyKind::DefaultArgument
                    | KeyKind::Substitution
                    | KeyKind::Operands
                    | KeyKind::Nominee
                    | KeyKind::InjectedFriend
            )
        {
            return false;
        }
        let rep = self.representative(e);
        self.ast.linkage(rep) != Linkage::Internal && !self.ast.in_anonymous_namespace(rep)
    }

    /// The `KeyKind` entity `e` has, structurally without forming its key.
    /// Called only when `key_namespace(e)` is `Some`, so specialisations
    /// and non-unit roles are already excluded.
    pub(crate) fn key_kind_of(&self, e: DeclId) -> Option<KeyKind> {
        let r = self.representative(e);
        match info(self.ast.decls.get(r).kind()).role {
            Role::Entity(KeyKind::Variable) if self.ast.decls.is_decomposition(r) => {
                Some(KeyKind::Decomposition)
            }
            Role::Entity(k) | Role::Content(k) => Some(k),
            Role::Unsupported(_)
            | Role::Nothing
            | Role::Transparent
            | Role::Root
            | Role::Local
            | Role::InParent => None,
        }
    }

    /// A pure abort of `U(e)` at this depth that may be served here
    /// (`pure.rs`).
    fn probe_u_abort_hit(&mut self, e: DeclId) -> Option<ProbeKey> {
        let (u, f) = self.existing_state.probe_u_abort.get(&(e, self.depth))?;
        if !self.pure_serves(f) {
            return None;
        }
        let (u, f) = (*u, f.clone());
        self.pure_hit(&f);
        self.aborts += 1;
        self.max_depth = self.max_depth.max(crate::walk::DEPTH_LIMIT);
        Some(u)
    }

    /// Probe key `U(e)` (WP-144 amendment 2): `e`'s key formed as a
    /// dependency entity's (namespace parents in dependency view, no rule
    /// on own key) in probe writing (no R1, no R2, no `ns_table`).
    /// Returns [`ProbeKey::Aborted`] if it cannot be formed or carries a
    /// cause (fail closed: the candidate entity's own key receives the
    /// cause so its unit is indeterminate).
    pub(crate) fn probe_u(&mut self, e: DeclId) -> ProbeKey {
        let e = self.entity(e);
        if let Some(&(u, height)) = self.existing_state.probe_u.get(&e)
            && self.fits_depth(height)
        {
            return u;
        }
        let saved_probe = self.enter_probe();
        let h_mark = self.start_height();
        let res = if self.keys_in_progress.check(e) {
            self.aborts += 1;
            self.cycle_aborts += 1;
            ProbeKey::Aborted(KEY_CYCLE)
        } else if let Some(u) = self.probe_u_abort_hit(e) {
            u
        } else if !self.enter() {
            ProbeKey::Aborted(TOO_DEEP)
        } else {
            let aborts = self.aborts;
            let cycle_aborts = self.cycle_aborts;
            let node_aborts = self.node_aborts;
            let rooted = self.local.self_rooted;
            let mark = self.pure_start();
            self.keys_in_progress.insert(e);
            let saved = self.take_unit();
            let types = self.take_types();
            self.in_key += 1;
            let computed = self.compute_key_in(self.representative(e), Some(false));
            self.in_key -= 1;
            self.restore_types(types);
            self.unit = saved;
            self.keys_in_progress.remove(e);
            self.leave();
            let height = self.finish_height(h_mark);
            let filter = self.pure_end(mark, self.aborts == aborts);
            let out = match computed {
                Ok((key, None)) if self.aborts == aborts => ProbeKey::Key(key.id()),
                Ok((_, Some(c))) | Err(Some(c)) => ProbeKey::Aborted(c),
                Ok((_, None)) | Err(None) => ProbeKey::Aborted(PROBE_ABORT),
            };
            if self.local.self_rooted == rooted {
                if self.aborts == aborts {
                    self.existing_state.probe_u.insert(e, (out, height));
                } else if self.cycle_aborts == cycle_aborts && self.node_aborts == node_aborts {
                    self.existing_state.probe_u_abort.insert((e, h_mark.1), (out, filter));
                }
            }
            self.leave_probe(saved_probe);
            return out;
        };
        let _ = self.finish_height(h_mark);
        self.leave_probe(saved_probe);
        res
    }

    /// Resolves a `ProbeKey::Aborted(c)` for entity `e`: under the
    /// counterfactual oracle (`records::key_agreement`), restores `self.aborts`
    /// to `aborts`, records `e` in `override_hits`, and returns the forced
    /// classification cleanly; in normal walks, returns `(false, Some(c))`.
    fn resolve_probe_abort(&mut self, e: DeclId, c: Cause, aborts: u64) -> (bool, Option<Cause>) {
        if let Some((default, flipped)) = &self.existing_state.probe_override {
            let forced = if flipped.contains(&e) { !*default } else { *default };
            self.existing_state.override_hits.insert(e);
            self.aborts = aborts;
            (forced, None)
        } else {
            (false, Some(c))
        }
    }

    /// Merges any previously recorded top-level probe-abort cause for `e`
    /// when `!ans` (so a later memo warm-up cannot drop an earlier abort
    /// cause) and records `cause` at top level or during `ns_table` build.
    ///
    /// Called by both `listed_res` and `existing_res`; the `existing_res`
    /// fallback is belt-and-braces alongside `listed_res` and consumers'
    /// `probe_causes` reads.
    fn finish_probe_cause(&mut self, e: DeclId, ans: bool, cause: Option<Cause>) -> Option<Cause> {
        if ans {
            return None;
        }
        let cause = cause.or_else(|| self.existing_state.probe_causes.get(&e).copied());
        if let Some(c) = cause
            && (self.ns_refs.building || self.depth == 0)
        {
            self.existing_state.probe_causes.entry(e).or_insert(c);
        }
        cause
    }

    /// `listed(n)` (WP-144 amendment 4, M1): for any named namespace `n`
    /// (owned or not), `U(n)` is in `existing`, or the namespace it is
    /// keyed under is listed. An unnamed namespace is listed only through
    /// an enclosing namespace. Returns `(is_listed, probe_abort_cause)`.
    pub(crate) fn listed_res(&mut self, d: DeclId) -> (bool, Option<Cause>) {
        if self.existing.is_empty() || self.rules.is_empty() {
            return (false, None);
        }
        let n = self.entity(d);
        if self.ast.decls.get(n).kind() != DeclKind::Namespace {
            return (false, None);
        }
        if let Some(&(ans, cause, height)) = self.existing_state.listed.get(&n)
            && self.fits_depth(height)
        {
            return (ans, cause);
        }
        if !self.existing_state.listed_in_progress.check_insert(n) {
            self.cycle_aborts += 1;
            if let Some((default, flipped)) = &self.existing_state.probe_override {
                let forced = if flipped.contains(&n) { !*default } else { *default };
                self.existing_state.override_hits.insert(n);
                self.existing_state.cycles += 1;
                return (forced, None);
            }
            self.existing_state.cycles += 1;
            self.aborts += 1;
            return (false, Some(KEY_CYCLE));
        }
        let at = (n, self.depth, self.probe > 0);
        if self.existing_state.probe_override.is_none()
            && let Some(((ans, cause), f)) = self.existing_state.listed_abort.get(&at)
            && self.pure_serves(f)
        {
            let ((ans, cause), f) = ((*ans, *cause), f.clone());
            self.pure_hit(&f);
            self.existing_state.listed_in_progress.remove(n);
            self.aborts += 1;
            self.max_depth = self.max_depth.max(crate::walk::DEPTH_LIMIT);
            let cause = self.finish_probe_cause(n, ans, cause);
            return (ans, cause);
        }
        let cycles = self.existing_state.cycles;
        let (aborts, cycle_aborts, node_aborts, rooted) =
            (self.aborts, self.cycle_aborts, self.node_aborts, self.local.self_rooted);
        let h_mark = self.start_height();
        let mark = self.pure_start();
        let unnamed =
            matches!(self.ast.names.view(self.ast.decls.get(n).name()), DeclNameView::Empty);
        let (direct, direct_cause) = if unnamed {
            (false, None)
        } else {
            match self.probe_u(n) {
                ProbeKey::Key(u) => {
                    if let Ok(idx) = self.existing.binary_search(&u) {
                        if self.aborts == aborts {
                            self.existing_state.used_existing.insert(idx);
                        }
                        (true, None)
                    } else {
                        (false, None)
                    }
                }
                ProbeKey::Aborted(c) => self.resolve_probe_abort(n, c, aborts),
            }
        };
        let (ans, cause) = if direct {
            (true, None)
        } else if let Some(p) = self.key_namespace(n) {
            let (p_listed, p_cause) = self.listed_res(p);
            if p_listed { (true, None) } else { (false, direct_cause.or(p_cause)) }
        } else {
            (false, direct_cause)
        };
        let height = self.finish_height(h_mark);
        let filter = self.pure_end(mark, self.aborts == aborts);
        self.existing_state.listed_in_progress.remove(n);
        let cause = self.finish_probe_cause(n, ans, cause);
        if self.existing_state.cycles == cycles {
            if self.aborts == aborts {
                self.existing_state.listed.insert(n, (ans, cause, height));
            } else if self.existing_state.probe_override.is_none()
                && self.cycle_aborts == cycle_aborts
                && self.node_aborts == node_aborts
                && self.local.self_rooted == rooted
            {
                let at = (n, h_mark.1, self.probe > 0);
                self.existing_state.listed_abort.insert(at, ((ans, cause), filter));
            }
        }
        (ans, cause)
    }

    /// Whether namespace `d` has an owned opening in a file listed for its
    /// probe key `U(n)` in `Declared.existing_openings` (`spec/verify.md` §2.1,
    /// WP-223). Presence-only: sets `stays` and `holds[0]` for `n` in
    /// `ns_table`, never sets `listed`, and never makes any entity existing.
    /// `openings` holds every `Namespace` declaration belonging to entity `n`.
    pub(crate) fn has_existing_opening_res(
        &mut self,
        d: DeclId,
        openings: &[DeclId],
    ) -> (bool, Option<Cause>) {
        if self.existing_openings.is_empty() || self.rules.is_empty() {
            return (false, None);
        }
        let n = self.entity(d);
        if self.ast.decls.get(n).kind() != DeclKind::Namespace {
            return (false, None);
        }
        if !openings.iter().any(|&decl| self.in_owned_file(decl)) {
            return (false, None);
        }
        let aborts = self.aborts;
        match self.probe_u(n) {
            ProbeKey::Key(u) => {
                let start = self.existing_openings.partition_point(|x| x.key < u);
                if start == self.existing_openings.len() || self.existing_openings[start].key != u {
                    return (false, None);
                }
                let end = start + self.existing_openings[start..].partition_point(|x| x.key == u);
                let slice = &self.existing_openings[start..end];
                for &decl in openings {
                    if !self.in_owned_file(decl) {
                        continue;
                    }
                    let Some(path) = self.decl_file(decl) else {
                        continue;
                    };
                    if slice.binary_search_by(|x| x.file.as_slice().cmp(path.as_slice())).is_ok() {
                        return (true, None);
                    }
                }
                (false, None)
            }
            ProbeKey::Aborted(c) => self.resolve_probe_abort(n, c, aborts),
        }
    }

    /// `existing(e)` for an entity `e` every declaration of which was made
    /// by instantiation (an instantiated hidden friend), whose namespace is
    /// not listed: no list names it (WP-172), and it is existing iff the
    /// class template every one of them was instantiated from is
    /// (`instantiating_class`, WP-172 S1). A friend of a moved template is
    /// moved with it, one of an existing template stays with it, and one
    /// that a moved template declares too is moved. `n_cause` is the
    /// namespace's probe abort cause.
    fn instantiated_existing_res(
        &mut self,
        e: DeclId,
        n_cause: Option<Cause>,
    ) -> (bool, Option<Cause>) {
        let mut cause = n_cause;
        let chain = self.chain(e);
        let mut all = !chain.is_empty();
        for d in chain {
            let Some(t) = self.instantiating_class(d) else {
                all = false;
                break;
            };
            let (t_existing, t_cause) = self.existing_res(t);
            if !t_existing {
                all = false;
                cause = cause.or(t_cause);
                break;
            }
        }
        if all { (true, None) } else { (false, cause) }
    }

    /// `existing(e)` (WP-144): for an owned non-namespace entity `e` whose
    /// key's parent is a namespace `n`, `listed(n)`; or `e` is program-wide
    /// and `U(e)` is in `existing`; or `e` is local and `(U(e), file(d))`
    /// is in `existing_local` for every declaration `d` of `e`. Returns
    /// `(is_existing, probe_abort_cause)`.
    pub(crate) fn existing_res(&mut self, d: DeclId) -> (bool, Option<Cause>) {
        if !self.has_existing_entities() || self.rules.is_empty() {
            return (false, None);
        }
        let e = self.entity(d);
        if self.ast.decls.get(e).kind() == DeclKind::Namespace {
            return (false, None);
        }
        if let Some(&(ans, cause, height)) = self.existing_state.memo.get(&e)
            && self.fits_depth(height)
        {
            return (ans, cause);
        }
        if !self.owned(e) {
            return (false, None);
        }
        let Some(n) = self.key_namespace(e) else {
            return (false, None);
        };
        if !self.existing_state.in_progress.check_insert(e) {
            self.cycle_aborts += 1;
            if let Some((default, flipped)) = &self.existing_state.probe_override {
                let forced = if flipped.contains(&e) { !*default } else { *default };
                self.existing_state.override_hits.insert(e);
                self.existing_state.cycles += 1;
                return (forced, None);
            }
            self.existing_state.cycles += 1;
            self.aborts += 1;
            return (false, Some(KEY_CYCLE));
        }
        let at = (e, self.depth, self.probe > 0);
        if self.existing_state.probe_override.is_none()
            && let Some(((ans, cause), f)) = self.existing_state.existing_abort.get(&at)
            && self.pure_serves(f)
        {
            let ((ans, cause), f) = ((*ans, *cause), f.clone());
            self.pure_hit(&f);
            self.existing_state.in_progress.remove(e);
            self.aborts += 1;
            self.max_depth = self.max_depth.max(crate::walk::DEPTH_LIMIT);
            let cause = self.finish_probe_cause(e, ans, cause);
            return (ans, cause);
        }
        let cycles = self.existing_state.cycles;
        let (aborts, cycle_aborts, node_aborts, rooted) =
            (self.aborts, self.cycle_aborts, self.node_aborts, self.local.self_rooted);
        let h_mark = self.start_height();
        let mark = self.pure_start();
        let (ans, cause) = self.existing_res_body(e, n, aborts);
        let height = self.finish_height(h_mark);
        let filter = self.pure_end(mark, self.aborts == aborts);
        self.existing_state.in_progress.remove(e);
        let cause = self.finish_probe_cause(e, ans, cause);
        if self.existing_state.cycles == cycles {
            if self.aborts == aborts {
                self.existing_state.memo.insert(e, (ans, cause, height));
            } else if self.existing_state.probe_override.is_none()
                && self.cycle_aborts == cycle_aborts
                && self.node_aborts == node_aborts
                && self.local.self_rooted == rooted
            {
                let at = (e, h_mark.1, self.probe > 0);
                self.existing_state.existing_abort.insert(at, ((ans, cause), filter));
            }
        }
        (ans, cause)
    }

    fn existing_res_body(&mut self, e: DeclId, n: DeclId, aborts: u64) -> (bool, Option<Cause>) {
        let (n_listed, n_cause) = self.listed_res(n);
        if n_listed {
            (true, None)
        } else if self.candidate_namespace(e).is_none() {
            self.instantiated_existing_res(e, n_cause)
        } else if let Some(kind) = self.key_kind_of(e) {
            if self.is_program_wide(e, kind) {
                if self.existing.is_empty() {
                    (false, n_cause)
                } else {
                    match self.probe_u(e) {
                        ProbeKey::Key(u) => {
                            if let Ok(idx) = self.existing.binary_search(&u) {
                                if self.aborts == aborts {
                                    self.existing_state.used_existing.insert(idx);
                                }
                                (true, None)
                            } else {
                                (false, n_cause)
                            }
                        }
                        ProbeKey::Aborted(c) => self.resolve_probe_abort(e, c, aborts),
                    }
                }
            } else if self.existing_local.is_empty() {
                (false, n_cause)
            } else {
                match self.probe_u(e) {
                    ProbeKey::Key(u) => {
                        let chain = self.chain(e);
                        let mut idxs = Vec::with_capacity(chain.len());
                        let mut all = true;
                        for decl in chain {
                            let Some(path) = self.decl_file(decl) else {
                                all = false;
                                break;
                            };
                            if let Ok(idx) = self.existing_local.binary_search_by(|x| {
                                (&x.key, x.file.as_slice()).cmp(&(&u, path.as_slice()))
                            }) {
                                idxs.push(idx);
                            } else {
                                all = false;
                                break;
                            }
                        }
                        if all {
                            if self.aborts == aborts {
                                self.existing_state.used_local.extend(idxs);
                            }
                            (true, None)
                        } else {
                            (false, n_cause)
                        }
                    }
                    ProbeKey::Aborted(c) => self.resolve_probe_abort(e, c, aborts),
                }
            }
        } else {
            (false, n_cause)
        }
    }

    /// `mapped(e) := owned(e) && !existing(e)` (WP-144 amendment 5),
    /// returning any probe-abort cause.
    pub(crate) fn mapped_res(&mut self, d: DeclId) -> (bool, Option<Cause>) {
        let e = self.entity(d);
        if !self.owned(e) {
            return (false, None);
        }
        let (ex, cause) = self.existing_res(e);
        (!ex, cause)
    }

    /// The view of entity `d` (`true`: mapped/owned; `false`:
    /// unmapped/dependency): for a namespace, its own view (`ns_own_view`,
    /// which is `owned && !stays`); for any other entity, `mapped`.
    pub(crate) fn entity_view(&mut self, d: DeclId) -> bool {
        self.entity_view_res(d).0
    }

    /// [`Walk::entity_view`], returning any probe-abort cause.
    pub(crate) fn entity_view_res(&mut self, d: DeclId) -> (bool, Option<Cause>) {
        let e = self.entity(d);
        if self.ast.decls.get(e).kind() == DeclKind::Namespace {
            debug_assert_eq!(self.probe, 0, "namespace queried without explicit view in probe");
            if self.probe > 0 {
                return (false, None);
            }
            self.ns_own_view_res(e)
        } else {
            self.mapped_res(e)
        }
    }

    /// Whether a rule may apply to the key of `d`'s entity (rule 1 of
    /// `spec/verify.md` §2.1): the table is not empty and the entity is
    /// mapped (owned and not existing; for a namespace, its own view); for
    /// a namespace keyed in a member's view, the view.
    pub(crate) fn rule_applies(&mut self, d: DeclId, view: Option<bool>) -> bool {
        if self.rules.is_empty() {
            return false;
        }
        match view {
            Some(b) => b,
            None => self.entity_view(d),
        }
    }

    /// No ownership decision is under way: `owned` computes nothing
    /// memoised with a depth (no key, type or content), so its
    /// in-progress set is never part of an abort entry's context
    /// (`pure.rs`).
    pub(crate) fn owned_state_idle(&self) -> bool {
        self.owned_state.in_progress.is_empty()
    }

    /// `d`'s entity is owned (`spec/verify.md` §2.1, the three bullets).
    /// Once per entity. A cycle is a dependency entity, not memoised.
    pub(crate) fn owned(&mut self, d: DeclId) -> bool {
        debug_assert!(
            !self.rules.is_empty() || self.owned_state.query,
            "ownership is not consulted under no rule"
        );
        let e = self.entity(d);
        if let Some(&o) = self.owned_state.memo.get(&e) {
            return o;
        }
        if !self.owned_state.in_progress.insert(e) {
            self.owned_state.cycles += 1;
            return false;
        }
        let cycles = self.owned_state.cycles;
        let o = self.decide_owned(e);
        self.owned_state.in_progress.remove(&e);
        if self.owned_state.cycles == cycles {
            self.owned_state.memo.insert(e, o);
        }
        o
    }

    fn decide_owned(&mut self, e: DeclId) -> bool {
        let ast = self.ast;
        // Bullet 1: every declaration, by its expansion location.
        let chain = self.chain(e);
        if chain.len() > REDECL_LIMIT {
            return false;
        }
        // WP-118 R6.4, with the accounting on: R(e), the `rebuilt` entries
        // on the declarations' chains and of their own files; D(e), the
        // rebuilt files a declaration lies in.
        let counting = self.rule_use.is_some();
        let mut through = SetId::EMPTY;
        let mut lies: Vec<FileId> = Vec::new();
        for d in chain {
            if !self.in_owned_file(d) {
                return false;
            }
            if counting {
                for at in self.ats_of(d).into_iter().flatten() {
                    if let At::Clear { set, own } = at {
                        through = self.owned_state.sets.union(through, set);
                        lies.extend(own);
                    }
                }
            }
        }
        // Bullet 2: a specialisation (explicit, partial or implicit) of a
        // dependency template, read where `compute_key` reads its
        // template; an implicit deduction guide of one.
        let r = self.representative(e);
        let template = match ast.templ_link(r).get() {
            Some((TemplLinkKind::Specialization, _)) => ast.spec_info(r).map(|(_, si)| si.template),
            Some((TemplLinkKind::PartialSpecialization, _)) => {
                ast.partial_spec_info(r).map(|(_, pi)| pi.template)
            }
            Some((TemplLinkKind::Pattern | TemplLinkKind::MemberOfSpecialization, _)) | None => {
                None
            }
        };
        if let Some(t) = template
            && !self.owned(t)
        {
            return false;
        }
        if let Some(t) = self.implicit_guide_template(e)
            && !self.owned(t)
        {
            return false;
        }
        // Bullet 3: an implicitly declared member of a dependency class.
        if ast.decls.get(r).has(DeclFlags::IMPLICIT)
            && let Some(class) = ast.decls.get(r).ctx()
            && ast.decls.record(class).is_some()
            && !self.owned(class)
        {
            return false;
        }
        if through != SetId::EMPTY || !lies.is_empty() {
            lies.sort_unstable();
            lies.dedup();
            let set = self.owned_state.sets.get(through).to_vec();
            crate::rule_use::through(self, e, set, lies);
        }
        true
    }

    /// The template an implicit deduction guide (or the function template
    /// of one) is made from; `None` for any other entity.
    fn implicit_guide_template(&self, e: DeclId) -> Option<DeclId> {
        self.guide(e)
            .filter(|&g| self.ast.decls.get(g).has(DeclFlags::IMPLICIT))
            .and_then(|g| self.template_of_guide(g))
    }

    /// The template a deduction guide (or the function template of one),
    /// implicit or written, deduces; `None` for any other entity.
    pub(crate) fn guide_template(&self, e: DeclId) -> Option<DeclId> {
        self.guide(e).and_then(|g| self.template_of_guide(g))
    }

    /// `e` as a deduction guide: itself, or the pattern of a function
    /// template that is one.
    fn guide(&self, e: DeclId) -> Option<DeclId> {
        let ast = self.ast;
        let guide = match ast.decls.get(e).kind() {
            DeclKind::CXXDeductionGuide => e,
            DeclKind::FunctionTemplate => ast.template_info(e).and_then(|i| i.pattern)?,
            _ => return None,
        };
        (ast.decls.get(guide).kind() == DeclKind::CXXDeductionGuide).then_some(guide)
    }

    fn template_of_guide(&self, guide: DeclId) -> Option<DeclId> {
        match self.ast.names.view(self.ast.decls.get(guide).name()) {
            DeclNameView::DeductionGuide(t) => Some(t),
            _ => None,
        }
    }

    /// `d`'s entity is a dependency entity only by the per-inclusion rule
    /// (WP-111 review F2, `spec/verify.md` §9.2): it is not owned, yet
    /// every declaration is in a file (its expansion location; a name
    /// token spelled in a file, in that file too) that is not read-only by
    /// its own path. So some declaration was entered through an include
    /// chain that passes through a read-only file. Asked only to count a
    /// namespace rule's use.
    pub(crate) fn only_by_inclusion(&mut self, d: DeclId) -> bool {
        let e = self.entity(d);
        if self.owned(e) {
            return false;
        }
        let chain = self.chain(e);
        if chain.len() > REDECL_LIMIT {
            return false;
        }
        for d in chain {
            let loc = self.ast.decls.get(d).loc();
            match self.buffer_of(self.sm.expansion_loc(loc)) {
                Some(f) if !self.file_read_only(f) => {}
                _ => return false,
            }
            if self.has_name_token(d)
                && !self.using_at_namespace_scope(d)
                && let Some(f) = self.buffer_of(self.sm.spelling_loc(loc))
                && self.file_read_only(f)
            {
                return false;
            }
            // WP-118 R2.2: a C-linkage declaration lying in a rebuilt file
            // is read-only by its own path.
            if self.c_linkage_in_rebuilt(d) {
                return false;
            }
        }
        true
    }

    /// Declaration `d` lies in a file the run owns (`spec/verify.md`
    /// §2.1, bullet 1): its expansion location (the outermost macro
    /// invocation that produced it, else where it is written) is in an
    /// owned file, and its name token, if it has one, is not spelled in a
    /// read-only file (a dependency macro's body that spells the name). A
    /// name spelled in no file (made by `##`, in scratch space) is decided
    /// by the expansion location alone, and so is a using-declaration at
    /// namespace scope, whoever spells its name.
    ///
    /// A rebuilt file answers as an owned one (WP-118), except that a
    /// declaration of an entity with C language linkage that lies in a
    /// rebuilt file (its expansion location's file, or its name token's
    /// spelling file, is rebuilt by its own path) lies in a read-only
    /// file (R2.2, per declaration).
    pub(crate) fn in_owned_file(&mut self, d: DeclId) -> bool {
        let [expansion, spelling] = self.ats_of(d);
        if !matches!(expansion, Some(At::Clear { .. }))
            || (spelling == Some(At::ReadOnly) && !self.using_at_namespace_scope(d))
        {
            return false;
        }
        let lies =
            [expansion, spelling].iter().any(|a| matches!(a, Some(At::Clear { own: Some(_), .. })));
        !(lies && self.c_linkage_entity(d))
    }

    /// `d` is a using-declaration at namespace scope (WP-783). It declares
    /// no entity and has no linkage, so no binary holds the name that it
    /// spells. Its shadows are implicit and have no name token.
    fn using_at_namespace_scope(&self, d: DeclId) -> bool {
        let n = self.ast.decls.get(d);
        n.kind() == DeclKind::Using
            && n.ctx().is_some_and(|c| {
                let scope = self.ast.redecl_context(c);
                let kind = self.ast.decls.get(scope).kind();
                matches!(kind, DeclKind::Namespace | DeclKind::TranslationUnit)
            })
    }

    /// Where `d` is: its expansion location, and its name token's
    /// spelling location when it has a name token (`None` when it has
    /// none, or the location is in no file).
    pub(crate) fn ats_of(&mut self, d: DeclId) -> [Option<At>; 2] {
        let loc = self.ast.decls.get(d).loc();
        let expansion = self.read_only_at(self.sm.expansion_loc(loc));
        let spelling = if self.has_name_token(d) {
            self.read_only_at(self.sm.spelling_loc(loc))
        } else {
            None
        };
        [expansion, spelling]
    }

    /// `d`'s entity is keyed under `c_linkage` (`Walk::keyed_c_linkage`,
    /// as the key's parent is decided).
    fn c_linkage_entity(&self, d: DeclId) -> bool {
        let e = self.entity(d);
        self.keyed_c_linkage(e)
    }

    /// WP-118 R2.2: `d` declares an entity with C language linkage and
    /// lies in a rebuilt file by its own path (its expansion location's
    /// file, or its name token's spelling file).
    pub(crate) fn c_linkage_in_rebuilt(&mut self, d: DeclId) -> bool {
        let loc = self.ast.decls.get(d).loc();
        let mut files = vec![self.buffer_of(self.sm.expansion_loc(loc))];
        if self.has_name_token(d) {
            files.push(self.buffer_of(self.sm.spelling_loc(loc)));
        }
        let lies =
            files.into_iter().flatten().any(|f| matches!(self.file_class(f), Class::Rebuilt(_)));
        lies && self.c_linkage_entity(d)
    }

    /// Whether `d` has a name token of its own: not an implicit
    /// declaration, and its name is not empty.
    fn has_name_token(&self, d: DeclId) -> bool {
        let n = self.ast.decls.get(d);
        if n.has(DeclFlags::IMPLICIT) {
            return false;
        }
        match self.ast.names.view(n.name()) {
            DeclNameView::Empty => false,
            DeclNameView::Identifier(_)
            | DeclNameView::Operator(_)
            | DeclNameView::Constructor(_)
            | DeclNameView::Destructor(_)
            | DeclNameView::Conversion(_)
            | DeclNameView::LiteralOperator(_)
            | DeclNameView::DeductionGuide(_) => true,
        }
    }

    /// Reads the translation unit's inclusion table once (`spec/verify.md`
    /// §2.1, WP-180) and computes the transitive closure of files that have
    /// a read-only inclusion in this translation unit.
    ///
    /// - Under `ReadOnly::EVERY_FILE` every file is already read-only;
    ///   nothing can become more read-only and empty-table equivalence holds.
    /// - Under `ReadOnly::NO_FILE` no file is read-only anywhere; skipped
    ///   inclusions in owned chains change nothing (Decision 3).
    /// - Rebuilt files are not read-only by path and pass nothing on
    ///   (Decision 4, WP-118), unless themselves entered through a read-only
    ///   chain or tainted by the closure.
    /// - Where the record is absent or incomplete under per-file ownership,
    ///   or a read-only inclusion's target cannot be matched to an entered
    ///   file (Decision 5), every file answers read-only (never owned by
    ///   default) and `<order>` is tainted indeterminate.
    pub(crate) fn init_inclusions(&mut self) {
        if !matches!(self.owned_state.skipped, SkippedInclusions::Unread) {
            return;
        }
        if self.read_only.is_every_file() || self.read_only.is_no_file() {
            self.owned_state.skipped = SkippedInclusions::Ready {
                tainted: HashMap::new(),
                tainted_cutters: HashMap::new(),
                skipped_rebuilt: HashMap::new(),
            };
            return;
        }
        let Some(inc) = self.inclusions else {
            self.owned_state.skipped = SkippedInclusions::Unmatched;
            self.taints.push((None, NO_INCLUSIONS));
            return;
        };
        if inc.incomplete {
            self.owned_state.skipped = SkippedInclusions::Unmatched;
            self.taints.push((None, INCOMPLETE_INCLUSIONS));
            return;
        }
        if inc.rows.is_empty()
            && inc.main_skipped_conds.is_empty()
            && inc.imported_skipped_conds.is_empty()
            // A directive that the change turns may stand in one file alone.
            && (self.rules.is_empty() || self.read_only.skipped.is_none())
        {
            self.owned_state.skipped = SkippedInclusions::Ready {
                tainted: HashMap::new(),
                tainted_cutters: HashMap::new(),
                skipped_rebuilt: HashMap::new(),
            };
            return;
        }

        let (entered, entered_count) = Self::collect_entered(inc);
        let body_not_read = Self::entered_body_not_read(inc, &entered_count);
        let mut row_sites: Vec<SiteChain> = Vec::with_capacity(inc.rows.len());
        let mut edges: HashMap<FileId, Vec<usize>> = HashMap::new();
        let mut tainted: HashMap<FileId, Option<FileId>> = HashMap::new();
        let mut tainted_cutters: HashMap<FileId, BTreeSet<FileId>> = HashMap::new();
        let mut queue: VecDeque<(FileId, Option<FileId>)> = VecDeque::new();
        let mut rebuilt_seeds: Vec<(FileId, SetId)> = Vec::new();
        let mut unmatched = false;

        for (idx, row) in inc.rows.iter().enumerate() {
            if row.outcome == InclusionOutcome::Other {
                row_sites.push(SiteChain::Clear(SetId::EMPTY));
                continue;
            }
            let (includer, site_loc, site) = self.inclusion_site(inc, row);
            row_sites.push(site);
            if let Some(from) = includer {
                edges.entry(from).or_default().push(idx);
            }
            // MF2: an `Entered` row produced by a header-unit `import` seeds
            // just like `Imported`, because its locations do not chain back
            // to the import site.
            let is_seed = row.outcome.is_skipped() || row.is_header_import || body_not_read[idx];
            match site {
                SiteChain::ReadOnly(site_cutter) if is_seed => match row.file {
                    Some(target) if entered.contains(&target) => {
                        if self.file_class(target) != Class::ReadOnly {
                            if let Entry::Vacant(e) = tainted.entry(target) {
                                e.insert(site_cutter);
                                queue.push_back((target, site_cutter));
                            }
                            let all = self.all_ro_cutters_on_chain(includer, site_loc);
                            tainted_cutters.entry(target).or_default().extend(all);
                        }
                    }
                    _ => unmatched = true,
                },
                SiteChain::Clear(rebuilt_set)
                    if is_seed
                        && rebuilt_set != SetId::EMPTY
                        && let Some(target) = row.file
                        && entered.contains(&target)
                        && self.file_class(target) != Class::ReadOnly =>
                {
                    rebuilt_seeds.push((target, rebuilt_set));
                }
                SiteChain::ReadOnly(_) | SiteChain::Clear(_) => {}
            }
        }

        if !self.close_tainted(inc, &entered, &edges, &mut tainted, &mut queue) || unmatched {
            self.owned_state.skipped = SkippedInclusions::Unmatched;
            self.taints.push((None, UNMATCHED_SKIPPED));
            return;
        }

        self.close_tainted_cutters(inc, &entered, &edges, &mut tainted_cutters);
        let skipped_rebuilt =
            self.propagate_skipped_rebuilt(inc, &entered, &edges, &tainted, rebuilt_seeds);
        let mut walk = None;
        self.check_tainted_skipped_groups(inc, &tainted, &row_sites, &mut walk);
        self.check_read_only_skipped_groups(inc, &row_sites, &tainted, walk);
        self.check_skipped_includes(inc, &tainted);
        self.owned_state.skipped =
            SkippedInclusions::Ready { tainted, tainted_cutters, skipped_rebuilt };
    }

    /// Decision 2: transitive closure over every inclusion (entered or
    /// skipped) written inside a tainted file. Returns `false` if any
    /// transitive edge targets no file or an unentered file (Decision 5).
    fn close_tainted(
        &mut self,
        inc: &slip_kiln::inclusions::Inclusions,
        entered: &HashSet<FileId>,
        edges: &HashMap<FileId, Vec<usize>>,
        tainted: &mut HashMap<FileId, Option<FileId>>,
        queue: &mut VecDeque<(FileId, Option<FileId>)>,
    ) -> bool {
        let mut all_matched = true;
        while let Some((from, cutter)) = queue.pop_front() {
            let Some(out) = edges.get(&from) else { continue };
            for &idx in out {
                match inc.rows[idx].file {
                    Some(target) if entered.contains(&target) => {
                        if self.file_class(target) != Class::ReadOnly
                            && let Entry::Vacant(e) = tainted.entry(target)
                        {
                            e.insert(cutter);
                            queue.push_back((target, cutter));
                        }
                    }
                    _ => all_matched = false,
                }
            }
        }
        all_matched
    }

    /// Propagates every read-only cutter on a seeding chain across the same
    /// `edges` graph for section 64 (`read_only_cuts`, WA1). Never affects
    /// `tainted` or any ownership decision.
    fn close_tainted_cutters(
        &mut self,
        inc: &slip_kiln::inclusions::Inclusions,
        entered: &HashSet<FileId>,
        edges: &HashMap<FileId, Vec<usize>>,
        tainted_cutters: &mut HashMap<FileId, BTreeSet<FileId>>,
    ) {
        let mut queue: VecDeque<(FileId, FileId)> = VecDeque::new();
        for (&target, cutters) in tainted_cutters.iter() {
            for &c in cutters {
                queue.push_back((target, c));
            }
        }
        while let Some((from, cutter)) = queue.pop_front() {
            let Some(out) = edges.get(&from) else { continue };
            for &idx in out {
                if let Some(target) = inc.rows[idx].file
                    && entered.contains(&target)
                    && self.file_class(target) != Class::ReadOnly
                    && tainted_cutters.entry(target).or_default().insert(cutter)
                {
                    queue.push_back((target, cutter));
                }
            }
        }
    }

    /// Every read-only file on the include chain of a directive site
    /// `(includer, site_loc)` (WA1), from nearest to outermost.
    fn all_ro_cutters_on_chain(&mut self, includer: Option<FileId>, site_loc: Loc) -> Vec<FileId> {
        let mut out = Vec::new();
        if let Some(f) = includer
            && self.file_class(f) == Class::ReadOnly
        {
            out.push(f);
        }
        let mut at = if site_loc.is_valid() { self.sm.include_loc(site_loc) } else { Loc::INVALID };
        for _ in 0..=INCLUDE_CHAIN_LIMIT {
            if !at.is_valid() {
                break;
            }
            if let Some(f) = self.buffer_of(at)
                && self.file_class(f) == Class::ReadOnly
                && !out.contains(&f)
            {
                out.push(f);
            }
            at = self.sm.include_loc(at);
        }
        out
    }

    /// Collects the entered file set and per-file entry counts from `inc`.
    fn collect_entered(
        inc: &slip_kiln::inclusions::Inclusions,
    ) -> (HashSet<FileId>, HashMap<FileId, usize>) {
        let mut entered: HashSet<FileId> = HashSet::new();
        let mut entered_count: HashMap<FileId, usize> = HashMap::new();
        if let Some(main) = inc.main_file {
            entered.insert(main);
            *entered_count.entry(main).or_default() += 1;
        }
        for row in &inc.rows {
            if matches!(row.outcome, InclusionOutcome::Entered { .. })
                && let Some(f) = row.file
            {
                entered.insert(f);
                *entered_count.entry(f).or_default() += 1;
            }
        }
        (entered, entered_count)
    }

    /// WP-180 M1 / fix round 2 MF1: marks each `Entered` row whose body was
    /// not read — an instance of a file entered more than once whose skipped
    /// conditional read a macro defined in an earlier entered instance of the
    /// same file (`skipped_by_own_macro`).
    fn entered_body_not_read(
        inc: &slip_kiln::inclusions::Inclusions,
        entered_count: &HashMap<FileId, usize>,
    ) -> Vec<bool> {
        inc.rows
            .iter()
            .map(|row| {
                matches!(row.outcome, InclusionOutcome::Entered { .. })
                    && row.skipped_by_own_macro
                    && row.file.is_some_and(|f| entered_count.get(&f).copied().unwrap_or(0) >= 2)
            })
            .collect()
    }

    /// WP-180 S1: propagates `rebuilt` entries for skipped/body-not-read rows
    /// whose rebuilt includer (or rebuilt ancestor) is why they did not seed.
    fn propagate_skipped_rebuilt(
        &mut self,
        inc: &slip_kiln::inclusions::Inclusions,
        entered: &HashSet<FileId>,
        edges: &HashMap<FileId, Vec<usize>>,
        tainted: &HashMap<FileId, Option<FileId>>,
        rebuilt_seeds: Vec<(FileId, SetId)>,
    ) -> HashMap<FileId, SetId> {
        let mut skipped_rebuilt: HashMap<FileId, SetId> = HashMap::new();
        let mut rqueue: VecDeque<FileId> = VecDeque::new();
        for (target, rset) in rebuilt_seeds {
            if tainted.contains_key(&target) {
                continue;
            }
            let prev = skipped_rebuilt.get(&target).copied().unwrap_or(SetId::EMPTY);
            let next = self.owned_state.sets.union(prev, rset);
            if next != prev {
                skipped_rebuilt.insert(target, next);
                rqueue.push_back(target);
            }
        }
        while let Some(from) = rqueue.pop_front() {
            let from_set = skipped_rebuilt[&from];
            let Some(out) = edges.get(&from) else { continue };
            for &idx in out {
                let Some(target) = inc.rows[idx].file else { continue };
                if !entered.contains(&target) || tainted.contains_key(&target) {
                    continue;
                }
                let prev = skipped_rebuilt.get(&target).copied().unwrap_or(SetId::EMPTY);
                let next = self.owned_state.sets.union(prev, from_set);
                if next != prev {
                    skipped_rebuilt.insert(target, next);
                    rqueue.push_back(target);
                }
            }
        }
        skipped_rebuilt
    }

    /// WP-180 W1 (narrowed with Kiln WP-3728): if any tainted file's
    /// instance (excluding only `skipped_by_own_macro` instances) — or an
    /// imported-unit skipped conditional on a read-only chain or in a tainted
    /// file — has a skipped conditional group that contains a skipped
    /// inclusion directive (`has_skipped_inc`), marks `<order>` indeterminate
    /// with the opener's `file:line`.
    fn check_tainted_skipped_groups(
        &mut self,
        inc: &slip_kiln::inclusions::Inclusions,
        tainted: &HashMap<FileId, Option<FileId>>,
        row_sites: &[SiteChain],
        walk: &mut Option<crate::macro_walk::WalkResult>,
    ) {
        let mut groups = Vec::new();
        if !tainted.is_empty() {
            if inc.main_file.is_some_and(|m| tainted.contains_key(&m)) {
                groups.extend(
                    inc.main_skipped_conds
                        .iter()
                        .filter(|c| c.has_skipped_inc)
                        .map(|c| (c.hash, c.cond)),
                );
            }
            for row in &inc.rows {
                if matches!(
                    row.outcome,
                    InclusionOutcome::Entered { .. } | InclusionOutcome::Imported
                ) && !row.skipped_by_own_macro
                    && row.file.is_some_and(|f| tainted.contains_key(&f))
                {
                    groups.extend(
                        row.skipped_conds
                            .iter()
                            .filter(|c| c.has_skipped_inc)
                            .map(|c| (c.hash, c.cond)),
                    );
                }
            }
        }
        for ic in &inc.imported_skipped_conds {
            if !ic.has_skipped_inc {
                continue;
            }
            let in_tainted = ic.file.is_some_and(|f| tainted.contains_key(&f));
            let ro_imported_non_ro = self.import_site_is_ro(ic.import_at, tainted)
                && ic.file.is_none_or(|f| self.file_class(f) != Class::ReadOnly);
            if in_tainted || ro_imported_non_ro {
                groups.push((ic.hash, ic.cond));
            }
        }
        if let Some(&(loc, _)) = groups.first() {
            self.owned_state.pending.push(SKIPPED_GROUP_IN_TAINTED);
            self.record_skipped_group_opener(loc);
            if !self.rules.is_empty() {
                let res = walk.get_or_insert_with(|| self.run_macro_walk(inc, row_sites, tainted));
                for (hash, cond) in groups {
                    self.record_pending_group(
                        hash,
                        SKIPPED_GROUP_IN_TAINTED,
                        inc,
                        res.owned_defs.get(&cond),
                    );
                }
            }
        }
    }

    /// Evaluates one skipped conditional in a read-only file or on a
    /// read-only chain: adds it to `hits` when `can_refuse` holds and the
    /// condition read an owned/influenced macro; otherwise, when
    /// `inc.stream.has_cmdline` holds, records it for
    /// `cmdline_skipped_groups` if it read a `-D`/`-U` macro.
    #[allow(
        clippy::too_many_arguments,
        reason = "shared per-conditional body for check_read_only_skipped_groups"
    )]
    fn visit_ro_skipped_cond(
        &mut self,
        walk: &mut Option<crate::macro_walk::WalkResult>,
        hits: &mut Vec<(Id, Loc)>,
        inc: &slip_kiln::inclusions::Inclusions,
        row_sites: &[SiteChain],
        tainted: &HashMap<FileId, Option<FileId>>,
        can_refuse: bool,
        cond: u32,
        hash: Loc,
        read_def_files: &[FileId],
        exempt_self: Option<FileId>,
    ) {
        let track_cmdline = inc.stream.has_cmdline;
        if !can_refuse && !track_cmdline {
            return;
        }
        let hit = can_refuse
            && self.skipped_hit(walk, inc, row_sites, tainted, cond, read_def_files, exempt_self);
        if hit {
            hits.push((Id::Cond(cond), hash));
            return;
        }
        if track_cmdline {
            if walk.is_none() && cond != slip_kiln::inclusions::NO_COND && !inc.stream.unordered {
                *walk = Some(self.run_macro_walk(inc, row_sites, tainted));
            }
            self.maybe_record_cmdline_skipped(walk.as_ref(), inc, cond, hash);
        }
    }

    /// WP-180 fix rounds 2 and 3 (WA1, WA2, WA3, WA-C1, WA-C2), narrowed
    /// with Kiln WP-3728, plus limit (iii): in every instance whose site is
    /// on a read-only chain, and in every instance of a read-only file, a
    /// skipped group whose condition — or an earlier branch of the same
    /// conditional — read an owned or influenced macro definition, or tested
    /// an undefined name an owned `#undef` / `pop_macro` cleared
    /// ([`crate::macro_walk`]), makes `<order>` indeterminate with
    /// `ownership/skipped-group-reads-owned-macro`. For a read-only file
    /// (`is_ro_file`), only skipped groups containing a skipped inclusion
    /// directive (`has_skipped_inc`, Kiln WP-3728) trigger refusal; a
    /// non-read-only file on a read-only chain can hide its own declarations
    /// directly without an `#include`, so all its skipped groups stay checked.
    /// Any other skipped group there whose condition (or an earlier branch)
    /// read a command-line `-D` definition or `-U` undefine is recorded for
    /// the `verify.ownership.cmdline_skipped_groups` counter and per-site
    /// notes, and refuses nothing: what a skipped group could bring in is
    /// judged by the files its includes name
    /// ([`Self::check_skipped_includes`], WP-242).
    fn check_read_only_skipped_groups(
        &mut self,
        inc: &slip_kiln::inclusions::Inclusions,
        row_sites: &[SiteChain],
        tainted: &HashMap<FileId, Option<FileId>>,
        mut walk: Option<crate::macro_walk::WalkResult>,
    ) {
        let mut hits = Vec::new();
        if inc.main_file.is_some_and(|m| self.file_class(m) == Class::ReadOnly) {
            for cond in &inc.main_skipped_conds {
                self.visit_ro_skipped_cond(
                    &mut walk,
                    &mut hits,
                    inc,
                    row_sites,
                    tainted,
                    cond.has_skipped_inc,
                    cond.cond,
                    cond.hash,
                    &cond.read_def_files,
                    None,
                );
            }
        }
        for (idx, row) in inc.rows.iter().enumerate() {
            if row.skipped_conds.is_empty() {
                continue;
            }
            let on_ro_chain = matches!(row_sites[idx], SiteChain::ReadOnly(_));
            let is_ro_file = row.file.is_some_and(|f| self.file_class(f) == Class::ReadOnly);
            if !on_ro_chain && !is_ro_file {
                continue;
            }
            let row_tainted = row.file.is_some_and(|f| tainted.contains_key(&f));
            for cond in &row.skipped_conds {
                // A non-MI own-macro guard skip (`reads_earlier_self`)
                // already seeded its file into `tainted`, so reading its
                // own file's macro is not a foreign-macro skip — but any
                // OTHER non-read-only file's macro (or owned `#undef` of a
                // non-owned macro) in the same condition still triggers.
                let exempt_self =
                    if cond.reads_earlier_self && row_tainted { row.file } else { None };
                self.visit_ro_skipped_cond(
                    &mut walk,
                    &mut hits,
                    inc,
                    row_sites,
                    tainted,
                    !is_ro_file || cond.has_skipped_inc,
                    cond.cond,
                    cond.hash,
                    &cond.read_def_files,
                    exempt_self,
                );
            }
        }
        for ic in &inc.imported_skipped_conds {
            let is_ro_file = ic.file.is_some_and(|f| self.file_class(f) == Class::ReadOnly);
            let on_ro_chain = self.import_site_is_ro(ic.import_at, tainted);
            if !is_ro_file && !on_ro_chain {
                continue;
            }
            self.visit_ro_skipped_cond(
                &mut walk,
                &mut hits,
                inc,
                row_sites,
                tainted,
                !is_ro_file || ic.has_skipped_inc,
                ic.cond,
                ic.hash,
                &ic.read_def_files,
                None,
            );
        }
        let mut first = self.inclusion_hit(&mut walk, inc, row_sites, tainted);
        first = hits.first().map(|&(_, loc)| loc).or(first);
        if self.rules.is_empty() {
            // Without a rule the cause refuses nothing: it is the limit
            // `open_configuration`, about a build that the run does not read,
            // and in the closed world there is none.
            if self.closed_world() {
                first = None;
            }
        } else {
            let mut refused: Vec<(Loc, Vec<u32>)> = Vec::new();
            let res = walk.get_or_insert_with(|| self.run_macro_walk(inc, row_sites, tainted));
            let row = |&(row, _): &(u32, _)| Some((Id::Row(row), inc.rows.get(row as usize)?.hash));
            hits.extend(res.inclusions.iter().filter_map(row));
            let mut turned = self.turned_openers(inc, res, &hits);
            self.owned_state.turned = turned.first().map(|t| t.1);
            for (id, loc) in hits {
                let read = turned.iter().position(|t| t.0 == id).map(|i| turned.remove(i).2);
                if read.is_none() && self.closed_world() {
                    self.let_group_through(loc);
                    continue;
                }
                let mut roots = res.roots_of(id);
                roots.extend(read.unwrap_or_default());
                roots.sort_unstable();
                roots.dedup();
                refused.push((loc, roots));
            }
            refused.extend(turned.into_iter().map(|(_, loc, read)| (loc, read)));
            first = refused.first().map(|r| r.0);
            for (loc, roots) in refused {
                self.record_pending_group(loc, SKIPPED_GROUP_READS_OWNED_MACRO, inc, Some(&roots));
            }
        }
        self.count_cmdline_skips(inc, first);
        if let Some(loc) = first {
            self.owned_state.pending.push(SKIPPED_GROUP_READS_OWNED_MACRO);
            self.record_skipped_group_opener(loc);
        }
    }

    /// The openers that the change gives another outcome, or that cannot be
    /// compared, each with its `#` and the edited definitions it read
    /// (`spec/verify.md` §2.1 rule (2)). What a group says is not looked at.
    ///
    /// Two preprocessings of one text part first at a directive that both
    /// reach and that reads a definition the change edited, so only those are
    /// asked for, in owned and in read-only text. Where the change wrote a
    /// directive of its own, the openers of read-only text that an owned macro
    /// decides are asked for too (`hits` and [`WalkResult::decided`]), and
    /// where it may have taken one away, all that owned text can decide
    /// ([`openers::asked`]).
    ///
    /// [`WalkResult::decided`]: crate::macro_walk::WalkResult::decided
    fn turned_openers(
        &mut self,
        inc: &slip_kiln::inclusions::Inclusions,
        res: &crate::macro_walk::WalkResult,
        hits: &[(Id, Loc)],
    ) -> Vec<(Id, Loc, Vec<u32>)> {
        let Some(before) = self.read_only.skipped.and_then(|policy| policy.before) else {
            return Vec::new();
        };
        let (sm, path) = (self.sm, self.subject_path);
        let mut owned = |file: FileId| self.file_class(file) != Class::ReadOnly;
        let found = openers::asked(inc, sm, path, before, &mut owned);
        let (mut asked, mut others) = (found.read, found.others);
        if found.wrote_directive {
            for id in hits.iter().map(|h| h.0).chain(res.decided.iter().map(|&c| Id::Cond(c))) {
                asked.entry(id).or_insert_with(|| res.roots_of(id));
            }
        }
        if asked.is_empty() && others.is_empty() {
            return Vec::new();
        }
        others.extend(asked.keys().map(|&id| (id, Asked::Always)));
        // An opener without a place is refused only where it had to be found.
        let ids = others;
        let (found, openers): (Vec<Id>, Vec<Opener>) =
            openers::decided(inc, sm, path, ids).into_iter().unzip();
        let answers = if openers.is_empty() { Vec::new() } else { before.same(&openers) };
        for (id, same) in found.into_iter().zip(answers) {
            if same {
                asked.remove(&id);
            } else {
                asked.entry(id).or_insert_with(|| res.roots_of(id));
            }
        }
        let mut turned: Vec<(Id, Loc, Vec<u32>)> = Vec::new();
        for event in &inc.stream.events {
            let id = match event.kind {
                PpEventKind::Cond { cond, .. } => Id::Cond(cond),
                PpEventKind::Inc { row } => Id::Row(row),
                _ => continue,
            };
            if let Some(read) = asked.remove(&id) {
                turned.push((id, event.at, read));
            }
        }
        // A row that no event has lies where the record saw nothing entered.
        let mut rest: Vec<(Id, Vec<u32>)> = asked.into_iter().collect();
        rest.sort_unstable();
        for (id, read) in rest {
            let row = if let Id::Row(row) = id { inc.rows.get(row as usize) } else { None };
            turned.push((id, row.map_or(Loc::INVALID, |r| r.hash), read));
        }
        turned
    }

    /// Limit (iii) (`spec/verify.md` §2.1; WP-242): every `#include` or
    /// `#embed` a skipped group of a read-only file holds, by the file
    /// Kiln's record says it names, whatever decided the group. One that
    /// names an owned or rebuilt file is a pending row of its own, unless
    /// the run declares its closed world. A name Kiln found no file for
    /// counts when an owned file's path ends with it, unless a header of the
    /// C++ library or of the compiler holds the directive (it asks for a
    /// file of the compiler's build). A found read-only file this unit did
    /// not read is only listed: what it would include is unknown.
    ///
    /// The holding file is judged per inclusion, as everywhere in §2.1: an
    /// owned header that a read-only one includes is compiled by the
    /// library's own build too, and with the library's flags.
    ///
    /// A macro operand names no file in Kiln's record, so it is a row
    /// wherever it is written, with a cause of its own. An operand the record
    /// calls malformed has no entry here. Most name no file in any build; one
    /// does, `<GT` where the macro `GT` closes the header name, and it is
    /// missed (`spec/landed/verify/WP-242.md` §6).
    fn check_skipped_includes(
        &mut self,
        inc: &slip_kiln::inclusions::Inclusions,
        tainted: &HashMap<FileId, Option<FileId>>,
    ) {
        let Some(policy) = self.read_only.skipped.filter(|_| !self.rules.is_empty()) else {
            return;
        };
        let mut unread: BTreeSet<Vec<u8>> = BTreeSet::new();
        // By cause, the first include that makes the order indeterminate.
        let mut first: Vec<(Cause, Loc)> = Vec::new();
        for x in &inc.skipped_incs {
            if !self.in_read_only_inclusion(x, tainted) {
                continue;
            }
            let (target, found) = match x.target {
                SkippedTarget::Computed => (Vec::new(), false),
                SkippedTarget::Found(f) if self.file_class(f) != Class::ReadOnly => {
                    ((self.subject_path)(f), true)
                }
                _ if inc.in_compiler_header(x) => continue,
                SkippedTarget::Found(f) => {
                    if self.sm.file_origin(f) == FileOrigin::Identified {
                        unread.insert((self.subject_path)(f));
                    }
                    continue;
                }
                SkippedTarget::Missing => match (policy.owned_named)(x.header_name()) {
                    Some(target) => (target, false),
                    None => continue,
                },
            };
            let (file, line, column) = self.place(x.hash);
            let row = SkippedInclude {
                file,
                line,
                column,
                embed: x.embed,
                written: x.written.to_string(),
                target,
                found,
                refused: !policy.closed_world,
            };
            if row.refused {
                let cause = if x.target == SkippedTarget::Computed {
                    SKIPPED_INCLUDE_OF_MACRO
                } else {
                    SKIPPED_INCLUDE_OF_OWNED
                };
                if !first.iter().any(|&(c, _)| c == cause) {
                    first.push((cause, x.hash));
                }
                self.record_pending_group(x.hash, cause, inc, None);
                if let Some(group) = self.pending_group_at(x.hash) {
                    group.include.get_or_insert_with(|| row.clone());
                }
            }
            self.owned_state.skipped_includes.named.push(row);
        }
        let said = &mut self.owned_state.skipped_includes;
        said.named.sort();
        said.named.dedup();
        said.unread = unread.into_iter().filter(|p| !p.is_empty()).collect();
        for (cause, loc) in first {
            self.owned_state.pending.push(cause);
            self.record_skipped_group_opener(loc);
        }
    }

    /// Whether a build of a read-only file reads `x`: a read-only file
    /// holds it, or the inclusion of its file, or of one on that chain, is
    /// written in one, also where a guard or `#pragma once` skipped that
    /// inclusion (`tainted`) or an imported image holds it. A directive in
    /// no known file counts as one.
    fn in_read_only_inclusion(
        &mut self,
        x: &slip_kiln::inclusions::SkippedInc,
        tainted: &HashMap<FileId, Option<FileId>>,
    ) -> bool {
        x.file.is_none_or(|f| self.file_class(f) == Class::ReadOnly || tainted.contains_key(&f))
            || matches!(self.site_chain_of_loc(x.hash), SiteChain::ReadOnly(_))
            || x.import_at.is_some_and(|at| self.import_site_is_ro(at, tainted))
    }

    /// Rule (2)(g) and (h) (design 180r3 G3, G4): the `#` of the first
    /// inclusion directive in a read-only context whose operand was
    /// computed (or is malformed), else of the first guard skip of a
    /// read-only file, in any context, whose guard macro is disturbed, else
    /// of the first `#pragma once`/`#import` skip of a read-only file, in
    /// any context, that an inclusion entered, or whose `#pragma once` took
    /// effect, under influence (P1c fix round; WP-247). Each refuses
    /// the translation unit with rule (2)'s cause and deferral, whatever
    /// it judges. Runs the walk ([`crate::macro_walk`]) when a row could
    /// be one, ordered or not (neither reads a position).
    fn inclusion_hit(
        &mut self,
        walk: &mut Option<crate::macro_walk::WalkResult>,
        inc: &slip_kiln::inclusions::Inclusions,
        row_sites: &[SiteChain],
        tainted: &HashMap<FileId, Option<FileId>>,
    ) -> Option<Loc> {
        if !inc.stream.incs.iter().any(|x| x.computed || x.outcome.is_skip()) {
            return None;
        }
        let res = match walk {
            Some(r) => r,
            None => walk.insert(self.run_macro_walk(inc, row_sites, tainted)),
        };
        let row = res.computed_include.or(res.disturbed_guard).or(res.once_skip)?;
        inc.rows.get(row as usize).map(|r| r.hash)
    }

    /// Limit (iii), WP-247 fix round 1: counts every guard or once skip
    /// (`SkippedGuard`, `SkippedOnce`) of a read-only file, in any context,
    /// whose row Kiln's provenance marks `CMDLINE` (a `-D`, `-U` or forced
    /// include decided it: `Inclusion::provenance`, which a skip inherits
    /// from the guard definition or the `#pragma once`/`#import` that
    /// marked the file). Another build's flags may enter the file. Read
    /// from Kiln's record alone; counted, not refused; the row rule (2)
    /// refused with (`refused`) is not counted.
    fn count_cmdline_skips(
        &mut self,
        inc: &slip_kiln::inclusions::Inclusions,
        refused: Option<Loc>,
    ) {
        for (x, row) in inc.stream.incs.iter().zip(&inc.rows) {
            if x.cmdline
                && x.outcome.is_skip()
                && refused != Some(row.hash)
                && x.file.is_some_and(|f| self.file_class(f) == Class::ReadOnly)
            {
                self.owned_state.cmdline_skips += 1;
            }
        }
    }

    /// Records a read-only skipped conditional group that was not refused by
    /// rule (2) when [`crate::macro_walk`] flagged it with [`CMDLINE`]
    /// (`spec/verify.md` §2.1 limit (iii); WP-180 limit (iii)), for the
    /// counter and the notes.
    fn maybe_record_cmdline_skipped(
        &mut self,
        walk: Option<&crate::macro_walk::WalkResult>,
        inc: &slip_kiln::inclusions::Inclusions,
        cond: u32,
        hash: Loc,
    ) {
        let Some(res) = walk else { return };
        let bits = res.bits.get(cond as usize).copied().unwrap_or(0);
        if bits & crate::macro_walk::CMDLINE == 0 {
            return;
        }
        let Some(name_ids) = res.cmdline_macros.get(&cond) else { return };
        let (file, line, col) = self.sm.line_col(hash).map_or_else(
            || (Vec::new(), 0, 0),
            |p| {
                let (l, c) = (u64::from(p.line), u64::from(p.col));
                let (l, c) = if l == 0 || c == 0 { (0, 0) } else { (l, c) };
                ((self.subject_path)(p.file), l, c)
            },
        );
        let entry = self.owned_state.cmdline_skipped_groups.entry((file, line, col)).or_default();
        entry.0 += 1;
        for &id in name_ids {
            if let Some(s) = inc.stream.name_strs.get(id as usize) {
                entry.1.insert(s.to_string());
            }
        }
    }

    /// Whether skipped conditional `cond` (on a read-only chain or in a
    /// read-only file) read an owned or influenced macro: a definition its
    /// own condition read lies in a non-read-only file other than
    /// `exempt_self`, or the TU-order walk ([`crate::macro_walk`], run once
    /// on the first question) says it or an earlier branch read an owned
    /// or influenced definition or a cleared name. A stream that could
    /// not be ordered answers yes (fail closed).
    #[allow(
        clippy::too_many_arguments,
        reason = "the walk's inputs, computed once in init_inclusions"
    )]
    fn skipped_hit(
        &mut self,
        walk: &mut Option<crate::macro_walk::WalkResult>,
        inc: &slip_kiln::inclusions::Inclusions,
        row_sites: &[SiteChain],
        tainted: &HashMap<FileId, Option<FileId>>,
        cond: u32,
        read_def_files: &[FileId],
        exempt_self: Option<FileId>,
    ) -> bool {
        if read_def_files
            .iter()
            .any(|&df| self.file_class(df) != Class::ReadOnly && exempt_self != Some(df))
        {
            return true;
        }
        if cond == slip_kiln::inclusions::NO_COND {
            return false;
        }
        if inc.stream.unordered {
            return true;
        }
        let res = match walk {
            Some(r) => r,
            None => walk.insert(self.run_macro_walk(inc, row_sites, tainted)),
        };
        let bits = res.bits.get(cond as usize).copied().unwrap_or(0);
        if bits & crate::macro_walk::EVALUATED == 0 {
            return false;
        }
        let want = if exempt_self.is_some() {
            crate::macro_walk::HIT_EXEMPT
        } else {
            crate::macro_walk::HIT
        };
        bits & want != 0
    }

    /// Runs [`crate::macro_walk::run`] over the translation unit's stream.
    fn run_macro_walk(
        &mut self,
        inc: &slip_kiln::inclusions::Inclusions,
        row_sites: &[SiteChain],
        tainted: &HashMap<FileId, Option<FileId>>,
    ) -> crate::macro_walk::WalkResult {
        let row_ro: Vec<bool> = inc
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                matches!(row_sites.get(i), Some(SiteChain::ReadOnly(_)))
                    || row.file.is_some_and(|f| {
                        tainted.contains_key(&f) || self.file_class(f) == Class::ReadOnly
                    })
            })
            .collect();
        let main_ro = inc
            .main_file
            .is_some_and(|m| tainted.contains_key(&m) || self.file_class(m) == Class::ReadOnly);
        let detail = !self.rules.is_empty();
        let mut file_nonro = |f: FileId| self.file_class(f) != Class::ReadOnly;
        let mut classes =
            crate::macro_walk::Classes { file_nonro: &mut file_nonro, row_ro: &row_ro, main_ro };
        let res = crate::macro_walk::run(&inc.stream, &mut classes, detail);
        self.bump_macro_steps(res.work_steps);
        res
    }

    /// Whether an import site `import_at` lies on a read-only chain or in a
    /// skip-tainted file.
    fn import_site_is_ro(
        &mut self,
        import_at: Loc,
        tainted: &HashMap<FileId, Option<FileId>>,
    ) -> bool {
        if matches!(self.site_chain_of_loc(import_at), SiteChain::ReadOnly(_)) {
            return true;
        }
        import_at.is_valid()
            && self
                .buffer_of(self.sm.expansion_loc(import_at))
                .is_some_and(|f| tainted.contains_key(&f))
    }

    fn pending_place(&self, loc: Loc) -> PendingPlace {
        let p = self.sm.line_col(loc)?;
        let (file, offset) = self.sm.offset_of(loc)?;
        let path = (self.subject_path)(file);
        (p.file == file && !path.is_empty()).then_some((
            path,
            u64::from(p.line),
            u64::from(p.col),
            u64::from(offset),
        ))
    }

    fn pending_group_at(&mut self, loc: Loc) -> Option<&mut PendingEvidence> {
        let place = self.pending_place(loc);
        self.owned_state.pending_groups.get_mut(&place)
    }

    /// The run's closed world holds: it reads every build there is, so what a
    /// group one of them skips would say in another is in the run too, and
    /// `ownership/skipped-group-reads-owned-macro` is left for the openers
    /// that the change gives another outcome ([`Self::turned_openers`]).
    fn closed_world(&self) -> bool {
        self.read_only.skipped.is_some_and(|policy| policy.closed_world)
    }

    /// Lists an opener the closed world lets through.
    fn let_group_through(&mut self, loc: Loc) {
        if self.rules.is_empty() {
            return;
        }
        let (file, line, column) = self.place(loc);
        let groups = &mut self.owned_state.skipped_includes.groups;
        let group = SkippedGroup { file, line, column };
        if let Err(at) = groups.binary_search(&group) {
            groups.insert(at, group);
        }
    }

    /// Subject path, line and column of `loc`; empty and 0 when unknown.
    fn place(&self, loc: Loc) -> (Vec<u8>, u64, u64) {
        self.sm.line_col(loc).map_or_else(
            || (Vec::new(), 0, 0),
            |p| ((self.subject_path)(p.file), u64::from(p.line), u64::from(p.col)),
        )
    }

    /// Accumulate the evidence for a site independently of the aggregate
    /// first opener used by the digest and existing diagnostics.
    fn record_pending_group(
        &mut self,
        loc: Loc,
        cause: Cause,
        inc: &slip_kiln::inclusions::Inclusions,
        roots: Option<&Vec<u32>>,
    ) {
        if self.rules.is_empty() {
            return;
        }
        let place = self.pending_place(loc);
        let end = inc.directive_ends.get(&loc).and_then(|&end| {
            let (file, lo) = self.sm.offset_of(loc)?;
            let (end_file, hi) = self.sm.offset_of(end)?;
            (file == end_file && lo < hi).then_some(u64::from(hi))
        });
        let group = self.owned_state.pending_groups.entry(place).or_default();
        group.directive_end = end;
        if !group.causes.contains(&cause) {
            group.causes.push(cause);
        }
        for &id in roots.into_iter().flatten() {
            let range = inc.stream.defs.get(id as usize).and_then(|def| {
                let (file, lo) = self.sm.offset_of(def.directive.0)?;
                let (end_file, hi) = self.sm.offset_of(def.directive.1)?;
                let path = (self.subject_path)(file);
                (file == end_file && lo < hi && !path.is_empty()).then_some((
                    path,
                    u64::from(lo),
                    u64::from(hi),
                ))
            });
            if let Some(range) = range {
                group.definitions.insert(range);
            } else {
                group.unknown_definition = true;
            }
        }
    }

    fn record_skipped_group_opener(&mut self, loc: Loc) {
        if self.owned_state.pending_opener.is_none()
            && let Some(p) = self.sm.line_col(loc)
        {
            self.owned_state.pending_opener =
                Some(((self.subject_path)(p.file), u64::from(p.line), u64::from(p.col)));
        }
    }

    /// Applies the pending skipped-group causes to `<order>` and keeps
    /// their opener, as they were applied when found before the deferral
    /// (`units::apply_taints` reads `Walk::taints`). Once.
    pub(crate) fn apply_pending_taints(&mut self) {
        if self.owned_state.pending_applied {
            return;
        }
        self.owned_state.pending_applied = true;
        for &c in &self.owned_state.pending {
            self.taints.push((None, c));
        }
        if self.owned_state.skipped_group_opener.is_none() {
            self.owned_state.skipped_group_opener = self.owned_state.pending_opener.clone();
        }
    }

    /// What makes the owned lists (`owned_lists::lists`, WP-172) incomplete
    /// on the ownership side (WP-180 fix round 4, M2 of WP-172 stage 2's
    /// review): every inclusion taint of the walk (`owned/no-inclusions`,
    /// `owned/incomplete-inclusions`, `owned/unmatched-skipped-inclusion`),
    /// whenever it was pushed, and [`NO_INCLUSIONS`] for an `Unmatched`
    /// state without one (every file answers read-only there, so the lists
    /// would be short with no cause); and every pending skipped-group cause
    /// (the lists are formed under the empty table, where no rule matches,
    /// so they are never applied).
    pub(crate) fn list_causes(&self) -> Vec<Cause> {
        let inclusion = [NO_INCLUSIONS, INCOMPLETE_INCLUSIONS, UNMATCHED_SKIPPED];
        let mut out: Vec<Cause> =
            self.taints.iter().map(|&(_, c)| c).filter(|c| inclusion.contains(c)).collect();
        if matches!(self.owned_state.skipped, SkippedInclusions::Unmatched) && out.is_empty() {
            out.push(NO_INCLUSIONS);
        }
        out.extend(self.owned_state.pending.iter().copied());
        out
    }

    /// Preserve actual group inputs independently of whether their
    /// causes applied to the order unit or were deferred (WP-553).
    pub(crate) fn pending_evidence(&self) -> Option<crate::OwnershipPending> {
        if self.owned_state.pending.is_empty() {
            return None;
        }
        let mut causes: Vec<Cause> = Vec::new();
        for &c in &self.owned_state.pending {
            if !causes.contains(&c) {
                causes.push(c);
            }
        }
        let groups = self
            .owned_state
            .pending_groups
            .iter()
            .map(|(opener, group)| crate::PendingGroup {
                opener: opener.clone(),
                directive_end: group.directive_end,
                causes: group.causes.clone(),
                definitions: group.definitions.iter().cloned().collect(),
                unknown_definition: group.unknown_definition,
                include: group.include.clone(),
            })
            .collect();
        Some(crate::OwnershipPending {
            causes,
            opener: self.owned_state.pending_opener.clone(),
            groups,
            turned_alone: self.owned_state.turned.is_some() && !self.rule_matched.get(),
        })
    }

    /// Guard and once skips of read-only files that a command-line macro or
    /// forced include decided (`spec/verify.md` §2.1 limit (iii); WP-247
    /// fix round 1).
    pub(crate) fn cmdline_skips(&self) -> u64 {
        self.owned_state.cmdline_skips
    }

    /// Read-only skipped conditional groups hidden by a command-line `-D`
    /// definition or `-U` undefine (`spec/verify.md` §2.1 limit (iii);
    /// WP-180 limit (iii)), sorted strictly ascending by `(file, line, column)`.
    pub(crate) fn cmdline_skipped_groups(&self) -> Vec<crate::CmdlineSkippedGroup> {
        self.owned_state
            .cmdline_skipped_groups
            .iter()
            .map(|((file, line, column), (count, macros))| crate::CmdlineSkippedGroup {
                file: file.clone(),
                line: *line,
                column: *column,
                count: *count,
                macros: macros.iter().cloned().collect(),
            })
            .collect()
    }

    /// The includer file of `row`, its directive site location, and whether its
    /// directive site is on a read-only chain (with the first read-only cutter
    /// file) or a clear chain (with the `rebuilt` entries of the includer and
    /// its chain).
    fn inclusion_site(
        &mut self,
        inc: &slip_kiln::inclusions::Inclusions,
        row: &slip_kiln::inclusions::InclusionRow,
    ) -> (Option<FileId>, Loc, SiteChain) {
        let raw_loc = self.sm.expansion_loc(row.hash);
        let (includer, site_loc) = match self.buffer_of(raw_loc) {
            Some(f) => (Some(f), raw_loc),
            None => match row.parent.and_then(|p| inc.rows.get(p as usize)) {
                Some(pr) => {
                    let base = match pr.outcome {
                        InclusionOutcome::Entered { base } => base,
                        _ => raw_loc,
                    };
                    (pr.file, base)
                }
                None => (None, raw_loc),
            },
        };
        let chain = self.site_chain_of_file(includer, site_loc);
        (includer, site_loc, chain)
    }

    fn site_chain_of_loc(&mut self, loc: Loc) -> SiteChain {
        if !loc.is_valid() {
            return SiteChain::Clear(SetId::EMPTY);
        }
        let exp = self.sm.expansion_loc(loc);
        let file = self.buffer_of(exp);
        self.site_chain_of_file(file, exp)
    }

    fn site_chain_of_file(&mut self, file: Option<FileId>, site_loc: Loc) -> SiteChain {
        match file {
            Some(f) => match self.file_class(f) {
                Class::ReadOnly => SiteChain::ReadOnly(Some(f)),
                Class::Rebuilt(i) => match self.include_chain_info(self.sm.include_loc(site_loc)) {
                    (Chain::ReadOnly, cutter) => SiteChain::ReadOnly(cutter),
                    (Chain::Clear(set), _) => SiteChain::Clear(self.owned_state.sets.with(set, i)),
                },
                Class::Owned => match self.include_chain_info(self.sm.include_loc(site_loc)) {
                    (Chain::ReadOnly, cutter) => SiteChain::ReadOnly(cutter),
                    (Chain::Clear(set), _) => SiteChain::Clear(set),
                },
            },
            None => SiteChain::Clear(SetId::EMPTY),
        }
    }

    /// The first read-only cutter file for `file` if `file` is tainted by a
    /// skipped read-only inclusion (WP-180 S2), else `None`.
    pub(crate) fn skipped_cutter(&mut self, file: FileId) -> Option<FileId> {
        if matches!(self.owned_state.skipped, SkippedInclusions::Unread) {
            self.init_inclusions();
        }
        match &self.owned_state.skipped {
            SkippedInclusions::Ready { tainted, .. } => tainted.get(&file).copied().flatten(),
            SkippedInclusions::Unread | SkippedInclusions::Unmatched => None,
        }
    }

    /// For a file location: `None` if it is in no file (invalid, scratch
    /// space, a buffer whose name begins with `<`); else read-only if its
    /// file is read-only, has a skipped read-only inclusion in this
    /// translation unit (or its transitive closure, WP-180), or was entered
    /// through an include chain that passes through a read-only file, and
    /// clear otherwise, with the set of the `rebuilt` entries of its chain,
    /// of its own file, and of any rebuilt-includer skipped chain that kept
    /// it owned (WP-118 R3.1, WP-180 S1), and its own file when that is
    /// rebuilt.
    pub(crate) fn read_only_at(&mut self, loc: Loc) -> Option<At> {
        let file = self.buffer_of(loc)?;
        let class = self.file_class(file);
        if class == Class::ReadOnly {
            return Some(At::ReadOnly);
        }
        if matches!(self.owned_state.skipped, SkippedInclusions::Unread) {
            self.init_inclusions();
        }
        let mut skipped_rebuilt_set = SetId::EMPTY;
        match &self.owned_state.skipped {
            SkippedInclusions::Unmatched => return Some(At::ReadOnly),
            SkippedInclusions::Ready { tainted, skipped_rebuilt, .. } => {
                if let Some(&cutter) = tainted.get(&file) {
                    if let Some(c) = cutter {
                        self.owned_state.cutters.insert(c);
                    }
                    self.record_cut_details_for(file, loc, true);
                    return Some(At::ReadOnly);
                }
                if let Some(&rset) = skipped_rebuilt.get(&file) {
                    skipped_rebuilt_set = rset;
                }
            }
            SkippedInclusions::Unread => {}
        }
        let inc = self.sm.include_loc(loc);
        match self.include_chain_info(inc) {
            (Chain::ReadOnly, cutter) => {
                if let Some(c) = cutter {
                    self.owned_state.cutters.insert(c);
                }
                self.record_cut_details_for(file, loc, false);
                Some(At::ReadOnly)
            }
            (Chain::Clear(set), _) => {
                let set = self.owned_state.sets.union(set, skipped_rebuilt_set);
                Some(match class {
                    Class::Rebuilt(i) => {
                        At::Clear { set: self.owned_state.sets.with(set, i), own: Some(file) }
                    }
                    Class::Owned | Class::ReadOnly => At::Clear { set, own: None },
                })
            }
        }
    }

    /// The buffer of file location `loc`, if it is a file
    /// ([`is_file_buffer`]): not the scratch space, and not a buffer Kiln
    /// made in memory under a name of its own (`<built-in>`,
    /// `<command line>`, `<stdin>`), until Kiln records a buffer's kind
    /// (`docs/requests/kiln-workarounds.md` rows 41 and 85, KR21).
    pub(crate) fn buffer_of(&self, loc: Loc) -> Option<FileId> {
        if self.sm.is_written_in_scratch_space(loc) {
            return None;
        }
        let (file, _) = self.sm.offset_of(loc)?;
        is_file_buffer(self.sm, file).then_some(file)
    }

    /// Whether `file` is read-only by its own path (its class is
    /// [`Class::ReadOnly`]; a rebuilt file is not, WP-118).
    pub(crate) fn file_read_only(&mut self, file: FileId) -> bool {
        self.file_class(file) == Class::ReadOnly
    }

    /// The class of `file`, as `ReadOnly` answers, once per file.
    pub(crate) fn file_class(&mut self, file: FileId) -> Class {
        if let Some(&c) = self.owned_state.files.get(&file) {
            return c;
        }
        let c = self.read_only.class(file);
        self.owned_state.files.insert(file, c);
        c
    }

    /// The include chain of the inclusion entered by the `#include` at
    /// `inc` (WP-118 R3.1): read-only if a file on it (the file holding
    /// `inc`, or one further up) is read-only by its own path, else clear
    /// with the set of the `rebuilt` entries covering a file on it. An
    /// includer that is no file (the command line) decides nothing. Returns
    /// the chain and the first read-only cutter file met (R1.3), without
    /// mutating `cutters` directly so `init_inclusions` can query chains
    /// without recording unused cutters. Memoised per inclusion.
    fn include_chain_info(&mut self, inc: Loc) -> (Chain, Option<FileId>) {
        // Each `#include` location walked, with the entry of its file
        // when that is rebuilt.
        let mut path: Vec<(Loc, Option<u32>)> = Vec::new();
        let mut at = inc;
        let mut end = (Chain::Clear(SetId::EMPTY), None);
        while at.is_valid() {
            if let Some(&c) = self.owned_state.inclusions.get(&at) {
                end = c;
                break;
            }
            let class = self.buffer_of(at).map(|f| (f, self.file_class(f)));
            match class {
                Some((f, Class::ReadOnly)) => {
                    path.push((at, None));
                    end = (Chain::ReadOnly, Some(f));
                    break;
                }
                Some((_, Class::Rebuilt(i))) => path.push((at, Some(i))),
                Some((_, Class::Owned)) | None => path.push((at, None)),
            }
            // A chain longer than any the preprocessor allows is taken as
            // passing through a read-only file.
            if path.len() > INCLUDE_CHAIN_LIMIT {
                end = (Chain::ReadOnly, None);
                break;
            }
            at = self.sm.include_loc(at);
        }
        let (Chain::Clear(mut set), _) = end else {
            for (p, _) in path {
                self.owned_state.inclusions.insert(p, end);
            }
            return end;
        };
        for &(p, entry) in path.iter().rev() {
            if let Some(i) = entry {
                set = self.owned_state.sets.with(set, i);
            }
            self.owned_state.inclusions.insert(p, (Chain::Clear(set), None));
        }
        (Chain::Clear(set), None)
    }

    /// Records section 64 (`read_only_cuts`) details for a non-read-only `file`
    /// accessed at `loc` (memoised per `(file, include_loc)`).
    ///
    /// - Climbs the ENTIRE include chain above `loc` (WA1), naming every
    ///   read-only file on the chain with the non-read-only boundary file below
    ///   it (`entered`).
    /// - When `from_taint` is true, records `file` under `tainted` only for
    ///   taint cutters NOT already on `loc`'s direct include chain (WA5: an
    ///   include cycle under a read-only file is reported as `entered`, not
    ///   falsely as WP-180 guard-skip taint).
    fn record_cut_details_for(&mut self, file: FileId, loc: Loc, from_taint: bool) {
        let inc = self.sm.include_loc(loc);
        if !self.owned_state.cut_site_seen.insert((file, inc)) {
            return;
        }
        let mut direct_cutters: Vec<FileId> = Vec::new();
        let mut last_non_ro = file;
        let mut at = inc;
        for _ in 0..=INCLUDE_CHAIN_LIMIT {
            if !at.is_valid() {
                break;
            }
            if let Some(f) = self.buffer_of(at) {
                if self.file_class(f) == Class::ReadOnly {
                    self.owned_state.cut_details.entry(f).or_default().0.insert(last_non_ro);
                    direct_cutters.push(f);
                } else {
                    last_non_ro = f;
                }
            }
            at = self.sm.include_loc(at);
        }
        if from_taint {
            let OwnedState { skipped, cut_details, .. } = &mut self.owned_state;
            if let SkippedInclusions::Ready { tainted_cutters, .. } = skipped
                && let Some(cutters) = tainted_cutters.get(&file)
            {
                for &tc in cutters {
                    if !direct_cutters.contains(&tc) {
                        cut_details.entry(tc).or_default().1.insert(file);
                    }
                }
            }
        }
    }
}

/// Past this many inclusions an include chain is taken as passing
/// through a read-only file (the conservative answer; Kiln's include
/// depth limit is far below it).
const INCLUDE_CHAIN_LIMIT: usize = 4096;

/// Whether buffer `file` is a file of the unit and not one Kiln made in
/// memory for the compile (WP-216, audit row 38): an in-memory buffer
/// (`SourceManager::is_virtual`) with a name Kiln gives those
/// (`<built-in>`, `<command line>`, `<stdin>`: `image_locs::is_predefined`;
/// and `<scratch space>`) is not. A file on disk is a file whatever its
/// name (`<o>.h`); an in-memory buffer with a file's name (a snippet's
/// file, a module's source) is one too.
pub(crate) fn is_file_buffer(sm: &SourceManager, file: FileId) -> bool {
    !(sm.is_virtual(file) && sm.file_name(file).starts_with('<'))
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::source::image_locs::is_predefined;
    use slip_kiln::kiln::source::{FileId, SourceManager};
    use slip_model::transform::Ownership;

    use super::{Class, ReadOnly, ReadOnlyFiles};

    fn p(s: &str) -> Vec<u8> {
        s.as_bytes().to_vec()
    }

    /// Buffers named `names`, in order, and their ids.
    fn buffers(names: &[&str]) -> (SourceManager, Vec<FileId>) {
        let sm = SourceManager::new();
        let ids = names.iter().map(|n| sm.add_virtual(n, String::new()).unwrap()).collect();
        (sm, ids)
    }

    /// WP-216 (audit row 38): whether a buffer is a file is Kiln's record
    /// of its origin (`SourceManager::is_virtual`) with the names Kiln
    /// gives its in-memory buffers, not the name alone: a file on disk
    /// named `<o>.h` is a file, an in-memory buffer named like a file (a
    /// snippet's) is one, and `<built-in>`, `<command line>`, `<stdin>`
    /// and `<scratch space>` made in memory are not.
    #[test]
    fn wp216_a_file_is_kilns_origin_not_its_name() {
        let root = crate::case_scratch::Scratch::in_test_root_or_temp("wp216-buffer-of").unwrap();
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("<o>.h"), "int x;\n").unwrap();
        let (sm, virt) =
            buffers(&["<built-in>", "<command line>", "<stdin>", "<scratch space>", "a.h"]);
        sm.set_work_dir(slip_kiln::kiln::source::WorkDir::at(&root).unwrap());
        let disk = sm.load_file(std::path::Path::new("<o>.h")).unwrap();
        assert!(!sm.is_virtual(disk));
        assert!(sm.file_name(disk).starts_with('<'), "{}", sm.file_name(disk));
        assert!(super::is_file_buffer(&sm, disk), "a file on disk named `<o>.h`");
        assert!(super::is_file_buffer(&sm, virt[4]), "a snippet's in-memory file");
        for &f in &virt[..4] {
            assert!(!super::is_file_buffer(&sm, f), "{}", sm.file_name(f));
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// `spec/verify.md` §2.1, §5.1: the job's files, against an ownership
    /// in subject paths and an image whose files are under a root of its
    /// own (`/post/...` for subject root `/subject/...`), as the verify
    /// job maps a post-image back (the map here is the test's).
    #[test]
    fn read_only_files_maps_through_the_subject_path() {
        let files = Ownership {
            owned: vec![p("/subject")],
            readonly: vec![p("/subject/dep"), p("/subject/src/gen")],
            rebuilt: Vec::new(),
        };
        let names = [
            "/post/src/a.h",
            "/post/dep/d.h",
            "/post/src/gen/g.h",
            "<built-in>",
            "/elsewhere/x.h",
            "rel.h",
            "/post/src/generated.h",
        ];
        let (sm, ids) = buffers(&names);
        // The root map; a buffer that is no file has the empty path.
        let subject = |f: FileId| -> Vec<u8> {
            let name = sm.file_name(f);
            match name.strip_prefix("/post/") {
                Some(rest) => p(&format!("/subject/{rest}")),
                None if is_predefined(name) => Vec::new(),
                None => p(name),
            }
        };
        let ro = ReadOnlyFiles::new(Some(&files), &sm, &subject);
        let got: Vec<bool> = ids.iter().map(|&f| ro.read_only(f)).collect();
        // a.h owned; dep read-only; gen read-only (the longest entry);
        // the built-in buffer, a file outside every entry, and a relative
        // path (covered by no entry) read-only; `generated.h` is not under
        // `/subject/src/gen` (`covers` is by component).
        assert_eq!(got, [false, true, true, true, true, true, false]);
        let r = ReadOnly::files(&ro);
        assert_eq!(ids.iter().map(|&f| r.read_only(f)).collect::<Vec<_>>(), got);
        // A buffer made later is read-only.
        let later = sm.add_virtual("/post/src/b.h", String::new()).unwrap();
        assert!(ro.read_only(later));
        // No files given: every file is read-only.
        let none = ReadOnlyFiles::new(None, &sm, &subject);
        assert!(ids.iter().all(|&f| none.read_only(f)));
    }

    /// `spec/verify.md` §2.1 (what the verify job must do): the subject
    /// path is the file's real path. `ReadOnlyFiles` decides on exactly
    /// the path it is given and normalises nothing, so a read-only file
    /// reached through a symbolic link under an owned root is read-only
    /// only when the job resolves the link. The link is modelled here
    /// (`/post/src/vendor` -> `/post/dep`); the job resolves real ones.
    #[test]
    fn read_only_files_needs_the_real_path() {
        let files = Ownership {
            owned: vec![p("/subject")],
            readonly: vec![p("/subject/dep")],
            rebuilt: Vec::new(),
        };
        let (sm, ids) = buffers(&["/post/dep/d.h", "/post/src/vendor/d.h", "/post/src/a.h"]);
        let spelled =
            |f: FileId| -> Vec<u8> { p(&sm.file_name(f).replacen("/post/", "/subject/", 1)) };
        let real = |f: FileId| -> Vec<u8> {
            let name = sm.file_name(f).replacen("/post/src/vendor/", "/post/dep/", 1);
            p(&name.replacen("/post/", "/subject/", 1))
        };
        let by_real = ReadOnlyFiles::new(Some(&files), &sm, &real);
        assert_eq!(
            ids.iter().map(|&f| by_real.read_only(f)).collect::<Vec<_>>(),
            [true, true, false]
        );
        // The spelling as the subject path: the same file, two answers.
        let by_spelling = ReadOnlyFiles::new(Some(&files), &sm, &spelled);
        assert_eq!(
            ids.iter().map(|&f| by_spelling.read_only(f)).collect::<Vec<_>>(),
            [true, false, false]
        );
    }

    /// WP-118 (`spec/verify.md` §2.1, A1, A1c, A2, A9): the class of each
    /// buffer over three lists, by the longest covering entry and the real
    /// path; a rebuilt file carries its entry's index; a buffer that is no
    /// file or made later is read-only.
    #[test]
    fn read_only_files_three_classes() {
        let files = Ownership {
            owned: vec![p("/s/src")],
            readonly: vec![p("/b"), p("/b/gen/_deps")],
            rebuilt: vec![p("/b/gen"), p("/s")],
        };
        let names = [
            "/post/s/src/a.h",      // owned (under the rebuilt /s: the longer owned entry, A9)
            "/post/s/gen/g.h",      // rebuilt, entry 1 (/s)
            "/b/gen/x.inc",         // rebuilt, entry 0 (under the read-only /b: A1c)
            "/b/gen/_deps/inc/d.h", // read-only (the longer read-only entry: A1)
            "/b/generated/y.h",     // read-only (/b/gen does not cover /b/generated)
            "/b/gen/link.h",        // a link to /opt/dep/d.h: read-only by its real path (A2)
            "/opt/dep/d.h",         // read-only (no entry)
            "<built-in>",           // no file
        ];
        let (sm, ids) = buffers(&names);
        let subject = |f: FileId| -> Vec<u8> {
            let name = sm.file_name(f);
            if is_predefined(name) {
                return Vec::new();
            }
            let real = name.replacen("/b/gen/link.h", "/opt/dep/d.h", 1);
            p(real.strip_prefix("/post").unwrap_or(&real))
        };
        let ro = ReadOnlyFiles::new(Some(&files), &sm, &subject);
        let got: Vec<Class> = ids.iter().map(|&f| ro.class(f)).collect();
        assert_eq!(
            got,
            [
                Class::Owned,
                Class::Rebuilt(1),
                Class::Rebuilt(0),
                Class::ReadOnly,
                Class::ReadOnly,
                Class::ReadOnly,
                Class::ReadOnly,
                Class::ReadOnly
            ]
        );
        let r = ReadOnly::files(&ro);
        assert_eq!(ids.iter().map(|&f| r.class(f)).collect::<Vec<_>>(), got);
        // read_only is the class ReadOnly: a rebuilt file is not.
        assert_eq!(
            ids.iter().map(|&f| ro.read_only(f)).collect::<Vec<_>>(),
            [false, false, false, true, true, true, true, true]
        );
        let later = sm.add_virtual("/post/s/gen/h.h", String::new()).unwrap();
        assert_eq!(ro.class(later), Class::ReadOnly);
        // The spelling as the subject path would make the link rebuilt (M14).
        let spelled = |f: FileId| -> Vec<u8> { p(sm.file_name(f)) };
        let by_spelling = ReadOnlyFiles::new(Some(&files), &sm, &spelled);
        assert_eq!(by_spelling.class(ids[5]), Class::Rebuilt(0));
    }

    #[test]
    fn the_two_constants_and_a_predicate() {
        let (_sm, ids) = buffers(&["a", "b"]);
        assert!(ReadOnly::EVERY_FILE.read_only(ids[0]));
        assert!(!ReadOnly::NO_FILE.read_only(ids[0]));
        let second = ids[1];
        let f = move |f: FileId| f == second;
        let r = ReadOnly::new(&f);
        assert!(!r.read_only(ids[0]) && r.read_only(ids[1]));
        assert_eq!(format!("{:?}", ReadOnly::EVERY_FILE), "ReadOnly(EVERY_FILE)");
        // WP-118: the constants and a predicate answer two classes only.
        assert_eq!(ReadOnly::EVERY_FILE.class(ids[0]), Class::ReadOnly);
        assert_eq!(ReadOnly::NO_FILE.class(ids[0]), Class::Owned);
        assert_eq!((r.class(ids[0]), r.class(ids[1])), (Class::Owned, Class::ReadOnly));
    }

    // WP-144 PR 2c N3 (pins O3): once a top-level probe abort is recorded for
    // `e`, `finish_probe_cause` preserves that cause when `!ans` and returns
    // `None` when `ans` is `true` (the stored cause is left in place).
    #[test]
    fn finish_probe_cause_respects_ans_guard_and_reuses_abort_cause() {
        let files = [("main.cpp", "namespace n { int f() { return 1; } }\n")];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = slip_model::keys::RuleTable::empty();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "parse errors: {}", p.diagnostics);
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = crate::Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let mut w = crate::walk::Walk::new(&input, &rules);
                let e = w
                    .ast
                    .decls
                    .ids()
                    .find(|&d| {
                        w.ast.decls.get(d).kind() == slip_kiln::kiln::ast::decl::DeclKind::Function
                    })
                    .expect("f");
                let c = super::PROBE_ABORT;
                assert_eq!(w.finish_probe_cause(e, false, Some(c)), Some(c));
                assert_eq!(w.finish_probe_cause(e, false, None), Some(c));
                assert_eq!(w.finish_probe_cause(e, true, None), None);
            },
        )
        .expect("the snippet parses");
    }
}
