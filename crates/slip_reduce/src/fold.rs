//! Namespace migration fold engine, `basis_stale` check and consulted-entry
//! invalidation (`spec/migrate.md` §4–§6, work package WP-175).
//!
//! Pure over model types: no Kiln dependency. Streams map shards one at a time,
//! counts fact-blob multiplicities, reads each distinct blob once in sorted
//! content-digest order, seeds and propagates the stay set (S1–S8 and pluggable
//! [`FoldRule`]s), computes block dispositions (M1–M3) and
//! file-byte stayer runs, and emits the canonical content-addressed basis.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use slip_model::Digest;
use slip_model::designator::{self, Designator, qualify_display_with_designator};
use slip_model::hash::content_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    BASIS_EXT_BRINGER_HOLDERS, BASIS_EXT_DESTINATION, BASIS_EXT_DIRECTIVE_FALLBACK,
    BASIS_FILE_EXT_MACRO_ROOT_CUTS, BarrierKind, BasisFilePartRef, BasisPartLoader, BasisRoot,
    BlockDecision, BlockDisposition, BlockRefusal, BlockRefusalKind, BringerHolders, Consulted,
    DefinedFact, DestinationExtension, DestinationFact, DestinationKind, DestinationPrefix,
    DirectiveFallback, ExistingEntry, ExistingFact, FACT_KIND_DEFINED, FACT_KIND_DESTINATION,
    FACT_KIND_EXISTING, FACT_KIND_LOOKUP_HOLDS, FACT_KIND_MEMBERS, FACT_KIND_ODR_USES,
    FACT_KIND_ORDINARY_LOOKUP, FACT_KIND_OWNED_REFS, FACT_KIND_OWNERSHIP,
    FACT_KIND_PHYSICAL_FRIENDS, FACT_KIND_PRIMARIES, FACT_KIND_READING,
    FACT_KIND_USED_DECLARED_ONLY, FactBlob, FactRow, FileBasisPart, HoldClass, HoldRoute, HoldRow,
    LocalResident, LookupHoldsFact, MacroRootCut, MacroRootCuts, MemberBarrier, MemberUnit,
    MembersFact, MigrateRule, NamespaceOpening, OdrUsesFact, OpeningRole, OwnedRefsFact,
    OwnershipFact, PinsPart, Policy, PolicyEntry, PolicyKind, PrimariesFact, ReadingFact,
    ResidentsPart, RoleGap, RootMoverSet, RootMovers, RouteKind, StayEntry, StayReason,
    StaySetPart, StayerRun, UnitRef, UnkeyedUnit, UnnamedUnit, UsedDeclaredOnlyFact,
    consult_block_key, consult_file_ext_key, consult_pin_key, consult_resident_key,
    consult_resident_local_key, consult_root_ext_key, consult_stay_key, is_wildcard_target,
    local_unit_key, normalise_signature, parse_namespace_path,
};
use slip_model::migrate::{FACT_KIND_MACRO_OPENINGS, MacroOpeningUse};
use slip_model::refused_unit;
use slip_model::transform::{FileClass, Ownership};
use slip_model::unit_ref::{self, Resolution};
use slip_model::{Counter, Phase, Shard, Status};

use crate::Shards;
use crate::aliases::U3Aliases;
use crate::directives::U1Directives;

mod body;
mod frozen;
mod macro_openings;
pub use body::{Bodies, Body};
mod plan_gaps;
pub use plan_gaps::{LeftOut, PlanGap, PlanGapKind, left_out};
mod physical;
pub use physical::{DeclarationRoot, Physical, Written};

use frozen::{BlobSeeds, explain_observer, unvouched_files};
pub use frozen::{FrozenExplain, FrozenFile, FrozenMapFailure, FrozenObserver};

/// Default maximum number of iterations permitted for the stay-set fixed-point
/// loop before failing closed with [`FoldError::FixedPointLimit`].
pub const DEFAULT_MAX_FIXED_POINT_STEPS: u64 = 10_000;

// ---------------------------------------------------------------------------
// Traits for reading blobs and source files

/// Read-only store of content-addressed fact blobs (`spec/migrate.md` §2).
pub trait BlobStore: Sync {
    /// Returns the raw bytes of blob `id`, or `None` if absent.
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String>;
}

impl BlobStore for BTreeMap<Digest, Vec<u8>> {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        Ok(self.get(id).cloned())
    }
}

/// Access to pre-image owned file bytes. The fold reads none (design 194r §2.3: runs
/// are decided from member rows only, WP-300); the parameter of [`fold`] and
/// [`verify_basis`] is kept for their callers and ignored, its removal a mechanical
/// follow-up.
pub trait FileSource: Sync {
    /// Returns the bytes of `path`, or `None` when not supplied.
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String>;
}

/// A [`FileSource`] that supplies no file bytes (synthetic tests without source text).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoFiles;

impl FileSource for NoFiles {
    fn read_file(&self, _path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }
}

impl FileSource for BTreeMap<Vec<u8>, Vec<u8>> {
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(self.get(path).cloned())
    }
}

// ---------------------------------------------------------------------------
// Pluggable fold rules (WP-175 decisions 3 & 4)

/// Observed metadata for one entity under `--from`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "independent observed entity ownership flags")]
pub struct EntityInfo {
    pub key: Digest,
    pub kind: KeyKind,
    pub name: String,
    pub namespace_path: Vec<Vec<u8>>,
    /// Structured policy designator built from Kiln records (`spec/migrate.md` §2.2, 224r §1.1).
    pub designator: Option<Designator>,
    /// True if any observer/file saw this entity as a dependency entity (S1).
    pub ever_dependency: bool,
    /// True if any observer/file saw this entity as owned.
    pub ever_owned: bool,
    /// True if any observer/file saw this entity declared in a root opening
    /// written in a `--rebuilt` file (OWN-G3, `S1g` while derived edits are unwired).
    pub ever_rebuilt_opening: bool,
    /// True if any observer/file saw this entity as its own namespace-scope unit
    /// (`OwnershipEntry::is_unit`; WP-175 fix round 7, SF-G2).
    pub ever_unit: bool,
    /// SF-I2 (WP-175 FR9): the units whose text writes the entity, as the observers that
    /// saw it as no unit of its own recorded them (`OwnershipEntry::unit`).
    pub units: BTreeSet<Digest>,
}

/// Read-only view of fold state passed to each [`FoldRule`] during the
/// fixed-point stay-set loop and per-file finalisation.
#[derive(Debug)]
pub struct FoldContext<'a> {
    pub rule: &'a MigrateRule,
    pub policy: &'a Policy,
    pub stay_set: &'a BTreeMap<Digest, BTreeSet<StayReason>>,
    pub entities: &'a BTreeMap<Digest, EntityInfo>,
    pub local_entities: &'a BTreeMap<(Digest, Vec<u8>), EntityInfo>,
    pub residents: &'a BTreeMap<Digest, ExistingEntry>,
    pub local_residents: &'a BTreeMap<(Digest, Vec<u8>), ExistingEntry>,
}

/// Extension trait through which later packages (S4 ADL, S5 collision, …) add
/// new fact kinds and fold rules without editing the fold engine.
pub trait FoldRule {
    /// Human-readable rule name for diagnostics.
    fn name(&self) -> &'static str;

    /// Fact kind IDs (`FactRow::kind`) this rule reads from each distinct blob.
    fn fact_kinds(&self) -> &[u64];

    /// Resets any per-fold state before a new [`fold`] run begins.
    fn reset(&mut self) {}

    /// Ingests one row of a declared fact kind from `file`.
    ///
    /// Called once per distinct `FactBlob` (in ascending content-digest order)
    /// with the number of observers that referenced that blob (`multiplicity`).
    fn ingest(
        &mut self,
        file: &[u8],
        kind: u64,
        payload: &[u8],
        multiplicity: u64,
    ) -> Result<(), String>;

    /// One step of the fixed-point stay-set computation.
    ///
    /// Returns `(entity_key, reason)` pairs to insert into the stay set. The
    /// engine repeats until a full round adds nothing.
    fn step_stay(&mut self, ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String>;

    /// Why the rule added `key` to the stay set, for the stay explanation
    /// ([`FoldOutput::stay_why`]; WP-295): the arm, the staying keys it came through,
    /// and a witnessing `(file, offset)`. `None` by default.
    fn explain(&self, _key: &Digest) -> Option<StayLink> {
        None
    }

    /// Optional report lines emitted into [`FoldOutput::notes`] once the stay set
    /// has converged.
    fn report_notes(&mut self, _ctx: &FoldContext<'_>) -> Vec<String> {
        Vec::new()
    }

    /// Optional per-file basis extension rows emitted into `FileBasisPart::extensions`
    /// once the stay set has converged.
    fn finish_file(
        &mut self,
        _file: &[u8],
        _ctx: &FoldContext<'_>,
    ) -> Result<Vec<FactRow>, String> {
        Ok(Vec::new())
    }

    /// Optional root-level basis extension rows emitted into `BasisRoot::extensions`
    /// once the stay set has converged.
    fn finish_root(&mut self, _ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
        Ok(Vec::new())
    }
}

// ---------------------------------------------------------------------------
// Options, errors and output

/// Whether derived edits for `--rebuilt` files are wired (`docs/design/notes/195ka-h-at-fold-names-macros.md` §5, OWN-G3).
///
/// Intentionally has no `Default`: every caller of [`FoldOptions::new`] chooses
/// explicitly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Derived {
    /// Derived edits (M4-G1) are not wired: a unit with a declaration that is a
    /// member of a root opening written in a `--rebuilt` file stays with
    /// [`StayReason::S1gGenerated`].
    Unwired,
    /// Derived edits are wired: rebuilt root openings are planned and no `S1g`
    /// hold is applied.
    Wired,
}

/// Whether the plan writes wraps around stayer runs (design 195-Ka §2.2, rule H-F).
///
/// There is no default: every caller says which. Production passes [`Wraps::Wired`]
/// (WP-300: the map writes the plain wrap of design 194r, or refuses the root);
/// [`Wraps::Unwired`] is a test mode, the plan main had before. Rule H-F is the same in
/// both; the mode only says whether a stayer run counts as covering its stayers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wraps {
    /// No wrap is written: no stayer of a renamed root is covered, so every `Mixed` root
    /// refuses `stay_not_honoured`.
    Unwired,
    /// The map wraps every stayer run of the basis: a stayer inside a run of its own
    /// opening, which is not refused, is covered.
    Wired,
}

/// Inputs to [`fold`].
#[allow(clippy::struct_excessive_bools, reason = "independent switches of a run")]
pub struct FoldOptions {
    /// Ladder pass. Lookup rows are consulted only after a judge refutation.
    pub physical_only: bool,
    /// The replan passes only pins already established by the judge.
    pub judged_pins: bool,
    /// The migration rule (`--from`, `--to`).
    pub rule: MigrateRule,
    /// Parsed policy file (S3, `moves`, etc.).
    pub policy: Policy,
    /// Pinned entity keys from refusals of earlier rounds (S6).
    pub pins: Vec<Digest>,
    /// Sticky map failures of selected observers, supplied by the caller (S8).
    pub frozen: BTreeMap<Digest, FrozenMapFailure>,
    /// WP-361: the run's directive fallback set from earlier rounds, written as root
    /// extension row 33 when not empty.
    pub directive_fallback: DirectiveFallback,
    /// WP-264: the units whose names P0 walks with every bringer held, written
    /// as root extension row 34 when not empty.
    pub bringer_holders: BringerHolders,
    /// Pluggable rules for later packages (S4, S5, …).
    pub rules: Vec<Box<dyn FoldRule>>,
    /// Maximum fixed-point iterations before failing closed (`DEFAULT_MAX_FIXED_POINT_STEPS`).
    pub max_fixed_point_steps: u64,
    /// The run's ownership (WP-193 K2; not optional from K3, review K finding 8):
    /// every owned input of every shard must have a blob with a `ReadingFact`, or
    /// the fold fails `MissingReading` (`spec/migrate.md` §4.3). A missing reading
    /// would otherwise read as "did not read the file".
    pub ownership: Ownership,
    /// Whether stayer runs are wrapped (rule H-F, `spec/migrate.md` §4.4; WP-252). No
    /// default: production passes [`Wraps::Wired`].
    pub wraps: Wraps,
    /// Whether derived edits for `--rebuilt` files are wired (OWN-G3, no default).
    pub derived: Derived,
    /// OWN-G2: when `false` (the default), a file covered by none of `ownership`'s
    /// three lists (`owned`, `readonly`, `rebuilt`) that declares an entity under
    /// `--from` fails the fold with [`FoldError::UnlistedDeclaringFiles`]. Setting
    /// `true` (`--unlisted-readonly`) restores the old read-only default and records
    /// those files in [`FoldOutput::unlisted_root_files`].
    pub unlisted_readonly: bool,
    /// The shards are every unit of a closed world (`spec/migrate.md` §1.1), so a
    /// class allocation function that only constructor and destructor definitions use
    /// does not hold its class (WP-780). `false`, the default, holds it.
    pub closed_world: bool,
    /// Go on past a unit that cannot be placed (`spec/landed/migrate/WP-992.md`), and
    /// say so in [`FoldOutput::plan_gaps`]. `false`, the default, fails the fold. Only
    /// a run that then publishes nothing may set it.
    pub list_plan_gaps: bool,
}

impl fmt::Debug for FoldOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.rules.iter().map(|r| r.name()).collect();
        f.debug_struct("FoldOptions")
            .field("physical_only", &self.physical_only)
            .field("judged_pins", &self.judged_pins)
            .field("rule", &self.rule)
            .field("policy", &self.policy)
            .field("pins", &self.pins)
            .field("frozen", &self.frozen)
            .field("directive_fallback", &self.directive_fallback)
            .field("bringer_holders", &self.bringer_holders)
            .field("rules", &names)
            .field("max_fixed_point_steps", &self.max_fixed_point_steps)
            .field("ownership", &self.ownership)
            .field("wraps", &self.wraps)
            .field("derived", &self.derived)
            .field("unlisted_readonly", &self.unlisted_readonly)
            .field("closed_world", &self.closed_world)
            .field("list_plan_gaps", &self.list_plan_gaps)
            .finish()
    }
}

impl FoldOptions {
    /// Creates options for the run's `rule`, `ownership`, `wraps` mode and `derived` mode,
    /// with no policy, no pins or frozen observers, strict unlisted-file checking
    /// (`unlisted_readonly: false`)
    /// and the default built-in rules ([`S4Adl`], [`U1Directives`], [`U3Aliases`]).
    pub fn new(rule: MigrateRule, ownership: Ownership, wraps: Wraps, derived: Derived) -> Self {
        FoldOptions {
            physical_only: false,
            judged_pins: false,
            rule,
            policy: Policy::empty(),
            pins: Vec::new(),
            frozen: BTreeMap::new(),
            directive_fallback: DirectiveFallback::default(),
            bringer_holders: BringerHolders::default(),
            rules: vec![
                Box::new(S4Adl::new()),
                Box::new(U1Directives::new()),
                Box::new(U3Aliases::new()),
            ],
            max_fixed_point_steps: DEFAULT_MAX_FIXED_POINT_STEPS,
            ownership,
            wraps,
            derived,
            unlisted_readonly: false,
            closed_world: false,
            list_plan_gaps: false,
        }
    }
}

/// One observer whose parse reported error diagnostics (`09-namespace-migration.md` §3.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObserverError {
    pub observer: Digest,
    /// Observer file path (from `Shards::observer_file`, diagnostic message, or observer digest).
    pub file: String,
    /// Error count reported on the shard (`Outcome::errors`).
    pub errors: u64,
    /// First error diagnostic (`Outcome::message`).
    pub first_error: String,
}

/// One unit matched by an ambiguous policy entry (`spec/migrate.md` §4.2, WP-224).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicyMatch {
    /// Unit id of the matched unit (raw `KeyId` for program-wide, `local_unit_key` for TU-local).
    pub key: Digest,
    /// Observed display name of the matched unit.
    pub name: String,
}

/// How a `stay`, `moves` or `only` policy entry bound to its units (`spec/migrate.md` §4.2, 224r §1.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PolicyTargetForm {
    /// `@<hex>`: 16 to 64 digit prefix of a unit id.
    Key,
    /// `<namespace>::*`: namespace prefix wildcard.
    Wildcard,
    /// Name target: matched one or more entities by [`Designator`] rendering.
    Name,
    /// Label target (interim): matched one unit by normalised display name.
    Label,
}

/// The unit ids bound by one `stay`, `moves` or `only` policy entry (`spec/migrate.md` §4.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicyBinding {
    pub entry: PolicyEntry,
    pub form: PolicyTargetForm,
    /// Distinct unit ids bound by this entry (after SF-I2 unit mapping), sorted ascending.
    pub units: Vec<Digest>,
}

/// WP-980. How the steps policy can name a pinned unit, by the lookup that binds the
/// policy's own entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinNames {
    /// The entry `stay <name>` with the unit's display name, and every unit that it binds.
    /// `None` if the policy does not read the name back as it is, or refuses the entry.
    pub by_name: Option<(PolicyEntry, BTreeSet<Digest>)>,
    /// Whether `stay @<unit id>` binds this unit and no other.
    pub by_id: bool,
}

/// Errors returned by [`fold`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FoldError {
    /// Invalid migration rule or policy in `FoldOptions`.
    InvalidOptions(String),
    /// One or more observers reported error diagnostics (`09` §3.1, status 3).
    ObserverErrors { observers: Vec<ObserverError> },
    /// An observer in the plan has no shard (`None`) or no `facts` section.
    MissingObserver { observer: Digest, detail: String },
    /// A shard could not be read or decoded, or its header disagreed with the plan.
    BadShard { observer: Digest, detail: String },
    /// A shard's `facts.rule` disagrees with `FoldOptions::rule`.
    RuleMismatch { observer: Digest },
    /// A referenced fact blob is absent, corrupted, or fails hash/format checks.
    BadBlob { blob: Digest, detail: String },
    /// A fact blob carried an ownership entry written before designator metadata existed
    /// (neither `has_designator` nor `no_designator` set) while the policy contains a
    /// non-`@`, non-wildcard target (`spec/migrate.md` §2.2, 224r §1.1).
    BlobWithoutDesignators { file: Vec<u8> },
    /// A policy entry named no entity observed in any shard (`09` §3.1, `WP-175` decision 8).
    PolicyNamesNothing { entry: PolicyEntry, hint: Option<String> },
    /// A single-unit policy entry (label target, `@<hex>` prefix, or a name target that also
    /// hits a label outside its designator set) matched two or more distinct units
    /// (`spec/migrate.md` §4.2, WP-224).
    PolicyAmbiguous {
        entry: PolicyEntry,
        /// Every matching unit, in ascending unit-id order (length >= 2).
        matches: Vec<PolicyMatch>,
    },
    /// A pluggable [`FoldRule`] returned an error.
    RuleError { rule: &'static str, detail: String },
    /// The stay-set fixed-point loop exceeded `FoldOptions::max_fixed_point_steps`.
    FixedPointLimit { limit: u64 },
    /// An owned stay-set key was not recorded as a unit in any `MembersFact` (`spec/migrate.md` §4.3, WA3).
    UnitUnknown { key: Digest, name: Option<String> },
    /// An owned moving key (an owned entity under `from` outside the stay set) was not
    /// recorded as a unit in any `MembersFact`: its uses would be requalified with nothing
    /// moving its text (`spec/migrate.md` §4.3, the mirror of WA3; WP-175 fix round 6).
    MoverUnknown { key: Digest, name: Option<String> },
    /// A file read from [`FileSource`] failed or was absent for a mixed block.
    FileRead { file: Vec<u8>, detail: String },
    /// After the fixed point, a tie link (a friend-first tie of `09` §7 U4, a block-scope
    /// declaration's tie of `spec/migrate.md` §2.2 (WP-175 FR8), or any S7 link: the fold
    /// cannot tell them apart) has one end staying and the other moving
    /// (`friend_first_declaration`, `spec/migrate.md` §4.3). Unreachable by S7's iff; the
    /// fail-closed guard of a fold that would not hold it.
    FriendFirstDeclaration { dependent: Digest, primary: Digest },
    /// After the fixed point, a `lookup_holds` row (fact kind 7) has no live route
    /// (`adl_hold`, `spec/migrate.md` §4.3, F1-ADL §3.3). Fires if a fold runs without
    /// [`S4Adl`] (e.g. a custom `FoldOptions::rules` omitting it), if `check_holds` is
    /// called directly on a degenerate/unrepairable row (empty `routes`, empty `bringers`,
    /// or missing `holder` on an ordinary route), or if any post-fixpoint bug leaves a
    /// hold row without a live route.
    AdlHold { file: Vec<u8>, site: u64, class: HoldClass },
    /// WP-193 FR2 (`09` §4 S5): the destination path `--to`, or one of its prefixes,
    /// names something other than a namespace in some observer (`struct acme {}`, a
    /// typedef, a variable, a function, a namespace alias, a namespace reached through
    /// an inline namespace): no opening of it can be written. Refused at the rule,
    /// before any edit (`to_not_namespace`). The least such declaration by
    /// `(prefix, file, offset, what)` is named.
    ToNotNamespace { prefix: String, what: String, file: Vec<u8>, offset: u64 },
    /// WP-193 FR3 (WC1, `09` §4 S5): a component of `--to` is an object-like macro
    /// (a `#define` or `-D`) defined, in some observer, at an opening the plan
    /// rewrites: the renamed opening would expand it. Refused at the rule, before
    /// any edit (`to_is_macro`), as `rename`'s `name_taken`. The least such opening
    /// by `(file, offset)` is named, with the least component defined there.
    ToIsMacro { component: String, file: Vec<u8>, offset: u64 },
    /// WP-193 package K1: `--to` writes more than one component past the parent
    /// of `--from` (`legacy => acme::v2`). Whether an opening can take such a tail
    /// (`inline namespace a::b` and `namespace [[attr]] a::b` are ill-formed) is a
    /// question of the opening's header: refused at the rule, before any edit
    /// (`to_tail`, cause `kiln/opening-header`). Kiln records the header now
    /// (`NamespaceDef`, WP-298's `openings::plain_opening`); lifting the refusal on
    /// it is Slip debt (ex-ledger row 38).
    ToTail { tail: String },
    /// WP-394 (`spec/migrate.md` §4.6): a multi-component `--from` renames its last
    /// component in place, so `--to` keeps the parent of `--from`. A `--to` under
    /// another parent, or no longer than that parent (`outer::legacy => other::acme`,
    /// `outer::legacy => acme`), is a cross-parent move, which no block disposition
    /// writes: refused at the rule, before any map job (`to_parent`).
    ToParent { parent: String, to: String },
    /// WP-193 K2 (`spec/migrate.md` §4.3): a reading the fold must account for has no
    /// record. An owned input of `observer`'s shard has no blob with a `ReadingFact`
    /// (`file`), the shard lists no inputs (`file` empty), or a blob of `file` records
    /// a namespace opening and no `ReadingFact` (`observer` `None`). A missing row would
    /// read as "did not read the file", so the fold fails closed.
    MissingReading { observer: Option<Digest>, file: Vec<u8>, why: &'static str },
    /// WP-254 (OWN-G2, `spec/migrate.md` §10): one or more files covered by none
    /// of `--owned`, `--readonly` or `--rebuilt` declared an entity under `--from`
    /// while `FoldOptions::unlisted_readonly` is `false`. Lists the canonical
    /// paths of every such file, sorted ascending.
    UnlistedDeclaringFiles { files: Vec<Vec<u8>> },
    /// WP-232 (design 232r §5.5, the fallback): two content-keyed units of one unit id
    /// `id` lie across a stay/move split. Verify maps a key to one side, and a pin or a
    /// kept root can change a using-directive's side through the stay fixed point, where
    /// no record lists the directive's users, so the fold settles no collision. Names a
    /// staying and a moving copy by `(file, offset)`. Raised only in a round with no block
    /// refusal (WP-243); a refused round records its collisions in
    /// `FoldOutput::provisional_collisions` instead.
    ContentKeySplit { id: Digest, staying: (Vec<u8>, u64), moving: (Vec<u8>, u64) },
}

impl FoldError {
    /// `FoldError::MissingReading`'s text.
    fn missing_reading(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let FoldError::MissingReading { observer, file, why } = self else { return Ok(()) };
        write!(f, "fold: missing_reading: {why}: {}", String::from_utf8_lossy(file))?;
        if let Some(o) = observer {
            write!(f, " (observer {o})")?;
        }
        Ok(())
    }

    /// `FoldError::PolicyAmbiguous`'s text.
    fn policy_ambiguous(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let FoldError::PolicyAmbiguous { entry, matches } = self else { return Ok(()) };
        writeln!(
            f,
            "policy: {} {} is ambiguous: matches {} units:",
            entry.kind.directive(),
            entry.target,
            matches.len()
        )?;
        for m in matches {
            writeln!(f, "  {} (@{})", m.name, m.key)?;
        }
        write!(f, "disambiguate with `{} @<key>`", entry.kind.directive())
    }
}

impl fmt::Display for FoldError {
    #[allow(clippy::too_many_lines, reason = "one display arm per FoldError variant")]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FoldError::InvalidOptions(s) => write!(f, "fold: invalid options: {s}"),
            FoldError::ObserverErrors { observers } => {
                for (i, obs) in observers.iter().enumerate() {
                    if i > 0 {
                        writeln!(f)?;
                    }
                    if obs.first_error.is_empty() {
                        write!(f, "observer {} has errors", obs.file)?;
                    } else {
                        write!(f, "observer {} has errors: {}", obs.file, obs.first_error)?;
                    }
                }
                Ok(())
            }
            FoldError::MissingObserver { observer, detail } => {
                write!(f, "fold: missing observer {observer}: {detail}")
            }
            FoldError::BadShard { observer, detail } => {
                write!(f, "fold: bad shard for observer {observer}: {detail}")
            }
            FoldError::RuleMismatch { observer } => {
                write!(f, "fold: observer {observer} facts rule does not match fold rule")
            }
            FoldError::BadBlob { blob, detail } => {
                write!(f, "fold: bad fact blob {blob}: {detail}")
            }
            FoldError::BlobWithoutDesignators { file } => write!(
                f,
                "fold: blob_without_designators: fact blob for {} carries ownership entries \
                 without designator metadata (re-extract with a current map writer, or use \
                 `@<key>` / `::*` targets)",
                String::from_utf8_lossy(file)
            ),
            FoldError::PolicyNamesNothing { entry, hint } => {
                write!(f, "policy: {} {} names no entity", entry.kind.directive(), entry.target)?;
                if let Some(h) = hint {
                    write!(f, "\n{h}")?;
                }
                Ok(())
            }
            FoldError::PolicyAmbiguous { .. } => self.policy_ambiguous(f),
            FoldError::RuleError { rule, detail } => write!(f, "fold rule `{rule}`: {detail}"),
            FoldError::FixedPointLimit { limit } => {
                write!(f, "fold: stay-set fixed-point loop exceeded {limit} iterations")
            }
            FoldError::UnitUnknown { key, name } => match name {
                Some(n) => write!(
                    f,
                    "fold: unit_unknown: owned stay-set unit {n} ({key}) is not in any members fact"
                ),
                None => write!(
                    f,
                    "fold: unit_unknown: owned stay-set unit {key} is not in any members fact"
                ),
            },
            FoldError::MoverUnknown { key, name } => match name {
                Some(n) => write!(
                    f,
                    "fold: unit_unknown: owned moving unit {n} ({key}) is not in any members fact"
                ),
                None => write!(
                    f,
                    "fold: unit_unknown: owned moving unit {key} is not in any members fact"
                ),
            },
            FoldError::FileRead { file, detail } => {
                write!(f, "fold: reading {}: {detail}", String::from_utf8_lossy(file))
            }
            FoldError::ToNotNamespace { prefix, what, file, offset } => {
                let article =
                    if what.starts_with(['a', 'e', 'i', 'o', 'u']) && !what.starts_with("using") {
                        "an"
                    } else {
                        "a"
                    };
                write!(
                    f,
                    "fold: to_not_namespace: `{prefix}` is {article} {what} at {}@{offset}, not a namespace: no opening of the destination can be written",
                    String::from_utf8_lossy(file)
                )
            }
            FoldError::ToIsMacro { component, file, offset } => write!(
                f,
                "fold: to_is_macro: `{component}` is an object-like macro defined at the opening at {}@{offset}: the renamed opening would expand it",
                String::from_utf8_lossy(file)
            ),
            FoldError::ToTail { tail } => write!(
                f,
                "fold: to_tail: `--to` writes `{tail}` past the parent of `--from`; a tail of more than one component is refused until Kiln records each opening's header (kiln/opening-header)"
            ),
            FoldError::ToParent { parent, to } => write!(
                f,
                "fold: to_parent: `--to` `{to}` is not under `{parent}`, the parent of `--from`; a multi-component `--from` renames its last component in place, so `--to` is `{parent}::<name>`"
            ),
            FoldError::MissingReading { .. } => self.missing_reading(f),
            FoldError::UnlistedDeclaringFiles { files } => {
                let list: Vec<_> = files.iter().map(|p| String::from_utf8_lossy(p)).collect();
                write!(
                    f,
                    "fold: unlisted_declaring_file: {} not in --owned, --readonly or --rebuilt \
                     declares an entity under `--from` (list under --owned, --readonly or \
                     --rebuilt, or pass --unlisted-readonly)",
                    list.join(", ")
                )
            }
            FoldError::ContentKeySplit { id, staying, moving } => write!(
                f,
                "fold: content_key_split: unit {id} stays at {}@{} and moves at {}@{}, and the \
                 fold settles no such split (design 232r §5.5): remove one copy by hand, or \
                 make the two blocks end on one side by policy",
                String::from_utf8_lossy(&staying.0),
                staying.1,
                String::from_utf8_lossy(&moving.0),
                moving.1,
            ),
            FoldError::FriendFirstDeclaration { dependent, primary } => write!(
                f,
                "fold: friend_first_declaration: tie {dependent} -> {primary} (a friend-first or block-scope declaration, or an S7 link) has one end staying and one moving"
            ),
            FoldError::AdlHold { file, site, class } => write!(
                f,
                "fold: adl_hold: lookup hold ({}) at {}@{site} has no live route after the stay-set fixed point",
                class.name(),
                String::from_utf8_lossy(file),
            ),
        }
    }
}

impl std::error::Error for FoldError {}

/// Why one stay-set entry stays (WP-295; `spec/harness.md` §6.6): the arm of its first
/// (lowest) rule that put it there, and the keys and file it came through. Diagnostic
/// only: nothing reads it back, and it is no part of the basis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StayWhy {
    pub key: Digest,
    /// The entity's name, as the fold knows it (empty for an unnamed unit).
    pub name: String,
    /// The entry's first (lowest) reason.
    pub rule: Option<StayReason>,
    /// The arm: `dependency` (S1); `rebuilt_opening` (S1g); `declared_only` (S2, a
    /// namespace-scope unit); `member[virtual=…,used=…,incomplete=…]` (S2, the class
    /// held by its declared-only members, counted by the first arm that holds each:
    /// virtual, used by some observer, or counted as used by an observer whose use
    /// record is incomplete); `policy` or `outside_only` (S3); `pin` (S6); `primary_to_dependent`,
    /// `dependent_to_primary`, `unit_text` or `unnamed_positional` (S7),
    /// `physical_friend` (shared friend text); a rule's own
    /// (S4: `adl:<hold class>`).
    pub arm: String,
    /// The keys it came through, with their names: the holding members (S2, at most
    /// three, those of the first arm by name), the neighbour (S7), the row's staying
    /// units (S4).
    pub via: Vec<(Digest, String)>,
    /// How many keys hold it under the arm (S2: members).
    pub via_count: u64,
    /// Where it was recorded: S2, the least file that declares it (or its first member)
    /// only; S4, the witnessing site; S7 `unnamed_positional`, the unit's file and offset.
    pub at: Option<(Vec<u8>, u64)>,
}

/// What a [`FoldRule`] says about a key it added to the stay set (WP-295): the arm, the
/// staying keys it came through and a witnessing `(file, offset)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StayLink {
    pub arm: String,
    pub via: Vec<Digest>,
    pub at: Option<(Vec<u8>, u64)>,
}

/// WP-407: the potential argument-dependent reach of a non-member function from one of
/// its parameter types (an `h_reach` row of fact kind 7) that the fold let go: the
/// function stays and the type moves. A use of the function in the run has its own row.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AdlReachLost {
    /// The function's unit (`pinned` for a keyless one) and name (empty when the fold
    /// knows none).
    pub function: UnitRef,
    pub function_name: String,
    /// The moving bringer and its name.
    pub from: Digest,
    pub from_name: String,
    /// The row's site.
    pub file: Vec<u8>,
    pub site: u64,
}

/// Where a fixed-point addition came from (WP-295): a neighbour over an edge, or the
/// index of the rule that added it.
#[derive(Clone, Copy, Debug)]
enum Came {
    Edge(Digest, &'static str),
    Rule(usize),
}

/// Where a stay reason came from, before names are resolved (WP-295).
#[derive(Clone, Debug)]
struct Prov {
    arm: String,
    via: Vec<Digest>,
    via_count: u64,
    at: Option<(Vec<u8>, u64)>,
}

impl Prov {
    fn arm(arm: &str) -> Self {
        Prov { arm: arm.to_owned(), via: Vec::new(), via_count: 0, at: None }
    }
}

fn note_least(map: &mut BTreeMap<Digest, Vec<u8>>, key: Digest, file: &[u8]) {
    match map.get_mut(&key) {
        Some(cur) if file < cur.as_slice() => file.clone_into(cur),
        Some(_) => {}
        None => {
            map.insert(key, file.to_vec());
        }
    }
}

/// Exact work counters recorded during [`fold`] (test and diagnostic use only, WP-235).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FoldWork {
    /// Number of `Shards::open` calls.
    pub shard_opens: u64,
    /// Number of `FactBlob::from_bytes` decodes (one per distinct blob, not per shard ref).
    pub blob_decodes: u64,
    /// Number of `FactRow` visits across decoded blobs.
    pub row_visits: u64,
}

/// The complete output of [`fold`]: the basis root, its canonical parts, the
/// encoded part blobs ready to publish, and accounting counters.
#[derive(Clone, Debug)]
pub struct FoldOutput {
    /// Pass-local evidence, outside the serialized basis.
    pub physical: Option<Physical>,
    pub basis: BasisRoot,
    pub root_digest: Digest,
    pub stay_set: StaySetPart,
    pub residents: ResidentsPart,
    pub pins: PinsPart,
    pub file_parts: BTreeMap<Vec<u8>, FileBasisPart>,
    /// Encoded bytes for `stay_set`, `residents`, `pins` and every `FileBasisPart`,
    /// keyed by their content digest.
    pub parts_bytes: BTreeMap<Digest, Vec<u8>>,
    /// Observers whose `Facts.pp_complete` was `false`, sorted.
    pub incomplete_observers: Vec<Digest>,
    /// Number of distinct fact blobs read.
    pub distinct_blobs: u64,
    /// Sum of blob references across all observers.
    pub total_blob_refs: u64,
    /// Number of fixed-point iterations executed.
    pub fixed_point_steps: u64,
    /// Distinct pairs constrained by a friend declaration's physical text (WP-304).
    pub physical_friend_links: u64,
    /// Exact work counters recorded during `fold` (WP-235).
    #[doc(hidden)]
    pub work: FoldWork,
    /// What each `stay` / `moves` / `only` policy entry bound to, in policy order (`spec/migrate.md` §4.2).
    pub bindings: Vec<PolicyBinding>,
    /// WP-980. How a `stay` line can name each unit that a judged run pins. Diagnostic, as
    /// `stay_why` is.
    pub pin_names: BTreeMap<Digest, PinNames>,
    /// What the fold did that the plan should say, in order: policy entries naming an
    /// entity that is no unit of its own (SF-I2, WP-175 FR9); a name target binding two
    /// or more units (`224r` §1.3); each root block kept under its old name for a unit
    /// with no unit key (`refuse(unkeyed_unit)`, WP-175 FR10); and rule report lines
    /// (including each `S4Adl` stayer with one witnessing site, WP-226); and each unit an
    /// `only` entry binds that stays, with its rule and arm (`spec/migrate.md` §4.3).
    pub notes: Vec<String>,
    /// Distinct pin keys by the cause of a macro-body block refusal this round.
    pub macro_block_pins: BTreeMap<&'static str, BTreeSet<Digest>>,
    /// Root blocks that hold a unit with no unit key (`NamespaceOpening::unkeyed`) and so
    /// keep their name (WP-175 FR10): the plan's count of `unkeyed_unit` pins.
    pub unkeyed_blocks: u64,
    /// Review 243 SF-2: in a round with a block refusal, the content-key collisions Pass 5b
    /// reads there (by the logic that fails a round with no block refusal), in id order.
    /// They are provisional: such a round applies nothing, and its sides may change once
    /// its pins are added. Empty in a round with no block refusal, where a collision fails
    /// the fold (`FoldError::ContentKeySplit`). `slip migrate survey` reports them
    /// (`spec/migrate.md` §10); whoever applies an accepted round can raise the error from
    /// them (SF-1).
    pub provisional_collisions: Vec<ContentKeyCollision>,
    /// WP-254 (OWN-G2): canonical paths of files covered by none of `--owned`,
    /// `--readonly` or `--rebuilt` that declared an entity under `--from`,
    /// sorted ascending (non-empty only when `FoldOptions::unlisted_readonly` is
    /// `true`; otherwise [`fold`] returns [`FoldError::UnlistedDeclaringFiles`]).
    pub unlisted_root_files: Vec<Vec<u8>>,
    /// WP-193 K2: `m4.fold.unaccounted` (blocks some reading lexes and records no
    /// opening at, or whose readings disagree on the name token),
    /// `m4.fold.opaque_reading` (blocks in a file with an opaque reading) and
    /// `m4.fold.macro_name`; WP-252: `m4.fold.stay_not_honoured` (root openings refused
    /// by rule H-F) and `m4.fold.mixed_roots` (root openings whose disposition is
    /// `Mixed`; under `Wraps::Unwired` the two are equal); WP-254:
    /// `m4.fold.generated_held` and `m4.fold.unlisted_root_files`; WP-295: `m4.fold.movers`
    /// and `m4.fold.stayers` (owned units under `--from` the stay set does not, resp. does,
    /// hold).
    pub counters: Vec<Counter>,
    /// WP-295: why each stay-set entry stays, in `stay_set.entries` order (the stay
    /// explanation, `spec/harness.md` §6.6).
    pub stay_why: Vec<StayWhy>,
    /// WP-397: the owned units under `--from` the stay set does not hold (the movers,
    /// `m4.fold.movers` of them), sorted. Diagnostic, as `stay_why` is: no part of the
    /// basis.
    pub mover_units: Vec<Digest>,
    /// Sole namespace unit recorded for each non-unit entity. Used to
    /// attribute post-image findings to movers, never to seed a plan.
    pub member_owners: BTreeMap<Digest, Digest>,
    /// Each mover of one file (`local_unit_key`) as `(its entity's key, the
    /// file)`: verify knows a TU-local entity by its key alone.
    pub local_movers: BTreeSet<(Digest, Vec<u8>)>,
    /// WP-404: the owned units under `--from` the stay set holds (the stayers,
    /// `m4.fold.stayers` of them), sorted. Diagnostic, as `mover_units` is.
    pub stayer_units: Vec<Digest>,
    /// WP-407: each potential argument-dependent reach the fold let go (an `h_reach`
    /// row whose function stays while every bringer moves), one entry per function and
    /// bringer, sorted. Diagnostic, as `stay_why` is.
    pub adl_reach_lost: Vec<AdlReachLost>,
    /// WP-295: the files whose use record (`used_declared_only`) is incomplete, sorted.
    pub incomplete_use_files: Vec<Vec<u8>>,
    /// Declared-only entities ODR-used in some observer and defined in none.
    pub t2_entities: Vec<T2Entity>,
    /// Design 11 §1.7: frozen observers and their direct S8 evidence.
    pub frozen_explain: FrozenExplain,
    /// WP-992: what this plan was made without, observers first. Never filled without
    /// [`FoldOptions::list_plan_gaps`]. A plan with one is not to be published.
    pub plan_gaps: Vec<PlanGap>,
    /// WP-1007: the entries of the policy that name nothing in the facts, where a reader
    /// among `plan_gaps` has none. Without such a reader they are an error.
    pub unbound: Vec<PolicyEntry>,
}

// ---------------------------------------------------------------------------
// Internal accumulator for one namespace block

/// An ODR-used entity with no definition in the observed program.
#[derive(Clone, Debug)]
pub struct T2Entity {
    pub key: Digest,
    pub name: String,
    pub declaration: Vec<u8>,
}

/// Per-opening intermediate fold state before Pass 5b's cross-file content-key
/// collision check (WP-232, design 232r Rule C).
struct PendingOpening<'a> {
    open_offset: u64,
    acc: &'a BlockAcc,
    root: usize,
    disposition: BlockDisposition,
    block_refused: bool,
    runs: Vec<StayerRun>,
    refusal_map: BTreeMap<(u64, u64, BlockRefusalKind), BTreeSet<Digest>>,
}

/// Per-file intermediate fold state before Pass 5b finalisation.
struct PendingFile<'a> {
    file: &'a Vec<u8>,
    openings: Vec<PendingOpening<'a>>,
    extensions: Vec<FactRow>,
}

/// Whether an unnamed unit of `op` stays: its text stays, in an `AllStayers` root or in a
/// stayer run of its `Mixed` opening that is not refused (`spec/migrate.md` §2.2). Its
/// side is positional; it has no stay reason of its own.
fn unnamed_stays(pf: &PendingFile<'_>, op: &PendingOpening<'_>, u: &UnnamedUnit) -> bool {
    pf.openings[op.root].disposition == BlockDisposition::AllStayers
        || (op.disposition == BlockDisposition::Mixed
            && !op.block_refused
            // The run can be that of an opening around `op` (WP-932).
            && pf
                .openings
                .iter()
                .filter(|other| other.root == op.root)
                .any(|other| other.runs.iter().any(|run| run.lo <= u.lo && u.hi <= run.hi)))
}

/// A content-key collision Pass 5b reads (design 232r §5.5): two copies of unit `id`, one
/// staying and one moving, named by `(file, offset)` as `FoldError::ContentKeySplit`
/// names them (the first staying and the first moving copy of `id`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentKeyCollision {
    pub id: Digest,
    pub staying: (Vec<u8>, u64),
    pub moving: (Vec<u8>, u64),
}

impl ContentKeyCollision {
    /// The fold's error for this collision.
    fn into_error(self) -> FoldError {
        FoldError::ContentKeySplit { id: self.id, staying: self.staying, moving: self.moving }
    }
}

/// Pass 5b (design 232r §5.5, the fallback): two copies of one unit id collide when one
/// stays and one moves. Verify maps a key to one side, and no pin or kept root can be
/// shown to leave every using-directive on its side (a pin spreads through the stay
/// fixed point into other roots, re-check c WA 1), so in a round with no refusal the
/// first collision (the smallest colliding id) fails the fold with
/// `FoldError::ContentKeySplit`. Refusing the minimum is design work (232r CS-1).
/// Returns every colliding id in id order, each with its first staying and first moving
/// copy.
fn unnamed_collisions(files: &[PendingFile<'_>]) -> Vec<ContentKeyCollision> {
    let mut staying: BTreeMap<Digest, (usize, u64)> = BTreeMap::new();
    let mut moving: BTreeMap<Digest, (usize, u64)> = BTreeMap::new();
    for (fi, pf) in files.iter().enumerate() {
        for op in &pf.openings {
            for u in &op.acc.unnamed {
                let id = u.unit_id(pf.file);
                let side = if unnamed_stays(pf, op, u) { &mut staying } else { &mut moving };
                side.entry(id).or_insert((fi, u.lo));
            }
        }
    }
    moving
        .iter()
        .filter_map(|(id, &(mf, mlo))| {
            let &(sf, slo) = staying.get(id)?;
            Some(ContentKeyCollision {
                id: *id,
                staying: (files[sf].file.clone(), slo),
                moving: (files[mf].file.clone(), mlo),
            })
        })
        .collect()
}

/// Whether the round refuses: some opening of some file records a block refusal (its
/// `BlockDecision::refusals`, the fold's only refusals). Such a round applies nothing; the
/// driver pins its refusals' keys and folds again (`spec/migrate.md` §4.4, WP-243).
fn round_refuses(files: &[PendingFile<'_>]) -> bool {
    files.iter().any(|pf| pf.openings.iter().any(|op| !op.refusal_map.is_empty()))
}

struct BlockAcc {
    body_lo: u64,
    body_hi: u64,
    close_offset: u64,
    members: BTreeSet<MemberUnit>,
    barriers: BTreeSet<MemberBarrier>,
    /// FR10: units with no unit key written at member level, across observers.
    unkeyed: BTreeSet<UnkeyedUnit>,
    /// WP-232: keyed unnamed/content-keyed units written at member level, across observers.
    unnamed: BTreeSet<UnnamedUnit>,
    /// Distinct `(namespace_path, in_included_root)` views observed across all blobs (WA2).
    views: BTreeSet<(Vec<Vec<u8>>, bool)>,
    /// SF-F1 (FR6): readings disagree on the bounds of the opening at this offset (a
    /// close brace at different places by configuration); the bounds are their union.
    bounds_conflict: bool,
    /// WP-932: in some reading a namespace that the opening names is inline, by this
    /// opening or by another one.
    inline: bool,
}

// ---------------------------------------------------------------------------
// Fold engine

/// Summary collected by streaming shards in Pass 1 (one shard open per observer).
struct Pass1Summary {
    observers: BTreeSet<Digest>,
    incomplete_observers: BTreeSet<Digest>,
    /// Distinct blobs sorted by `Digest`: `(blob_id, multiplicity, interned_id)`.
    blob_counts: BTreeMap<Digest, (u64, u32)>,
    /// Per-observer interned blob indices for per-observer `incomplete` scoping (SF2').
    observer_blobs: Vec<Vec<u32>>,
    /// The observer of each `observer_blobs` entry (WP-193 K2: notes and completeness).
    observer_ids: Vec<Digest>,
    /// WP-193 K2: each observer's owned inputs (`FoldOptions::ownership`), in
    /// `observer_blobs` order.
    owned_inputs: Vec<Vec<Vec<u8>>>,
    total_blob_refs: u64,
    shard_opens: u64,
    /// Whether the run lists a reader that has no facts (WP-1007).
    refused: bool,
}

/// True if `path` ends with a C/C++/ObjC/CUDA translation-unit source extension.
fn is_tu_source_path(path: &[u8]) -> bool {
    let Some(dot) = path.iter().rposition(|&b| b == b'.') else {
        return false;
    };
    matches!(
        &path[dot + 1..],
        b"cpp"
            | b"cc"
            | b"cxx"
            | b"c++"
            | b"cp"
            | b"cppm"
            | b"ixx"
            | b"C"
            | b"c"
            | b"m"
            | b"mm"
            | b"cu"
    )
}

/// Extracts the observer file name for `ObserverErrors` (`09` §3.1, SF-A): prefers
/// `Shards::observer_file`, then the shard's main input path from `shard.inputs`
/// (preferring a unique source file over included headers, else `inputs[0]`), then
/// a `<file>:<line>:<col>:` prefix from the first error diagnostic, falling back to
/// the observer digest.
fn observer_error_file(shards: &dyn Shards, index: usize, shard: &Shard, obs: Digest) -> String {
    if let Some(f) = shards.observer_file(index)
        && !f.is_empty()
    {
        return f;
    }
    if let Some(inputs) = &shard.inputs
        && !inputs.is_empty()
    {
        let mut sources = inputs.iter().filter(|inp| is_tu_source_path(&inp.path));
        if let Some(first_src) = sources.next()
            && sources.next().is_none()
        {
            return String::from_utf8_lossy(&first_src.path).into_owned();
        }
        return String::from_utf8_lossy(&inputs[0].path).into_owned();
    }
    let place =
        split_place(&shard.outcome.message).0.and_then(|place| place.rsplitn(3, ':').last());
    place.map_or_else(|| obs.to_string(), str::to_owned)
}

/// The first error of a shard as its `<file>:<line>:<col>`, if it has one, and its text.
#[must_use]
pub fn split_place(message: &str) -> (Option<&str>, &str) {
    let number = |part: Option<&str>| {
        part.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    message
        .split_once(": ")
        .filter(|(place, _)| {
            let mut parts = place.rsplitn(3, ':');
            number(parts.next())
                && number(parts.next())
                && parts.next().is_some_and(|file| !file.is_empty())
        })
        .map_or((None, message), |(place, text)| (Some(place), text))
}

/// Folds the raw facts of every observer in `shards` into a canonical basis
/// (`spec/migrate.md` §4).
///
/// Shards are streamed one by one and dropped immediately; each distinct fact
/// blob is fetched and decoded once in ascending content-digest order.
pub fn fold(
    shards: &dyn Shards,
    blobs: &dyn BlobStore,
    _files: &dyn FileSource,
    options: &mut FoldOptions,
) -> Result<FoldOutput, FoldError> {
    validate_options(options)?;

    // Pass 1: stream shards one by one, checking for observer errors (09 §3.1),
    // collecting observer set, distinct blob multiplicities, and compact per-observer
    // blob index lists (SF2').
    let mut observers: BTreeSet<Digest> = BTreeSet::new();
    let mut incomplete_observers: BTreeSet<Digest> = BTreeSet::new();
    let mut blob_counts: BTreeMap<Digest, (u64, u32)> = BTreeMap::new();
    let mut observer_blobs: Vec<Vec<u32>> = Vec::with_capacity(shards.len());
    let mut observer_ids: Vec<Digest> = Vec::with_capacity(shards.len());
    let mut owned_inputs: Vec<Vec<Vec<u8>>> = Vec::with_capacity(shards.len());
    let mut errored_observers: Vec<ObserverError> = Vec::new();
    let mut next_blob_idx: u32 = 0;
    let mut total_blob_refs: u64 = 0;
    let (mut shard_opens, mut refused) = (0u64, Vec::new());

    for i in 0..shards.len() {
        let expected_obs = shards.observer(i);
        shard_opens += 1;
        let raw = shards
            .open(i)
            .map_err(|detail| FoldError::BadShard { observer: expected_obs, detail })?;
        let Some(bytes) = raw else {
            return Err(FoldError::MissingObserver {
                observer: expected_obs,
                detail: "no shard present".to_owned(),
            });
        };
        let shard = Shard::from_bytes(&bytes)
            .map_err(|e| FoldError::BadShard { observer: expected_obs, detail: e.to_string() })?;
        if shard.observer != expected_obs {
            return Err(FoldError::BadShard {
                observer: expected_obs,
                detail: format!("shard header names observer {}", shard.observer),
            });
        }
        if shard.phase != Phase::Map {
            return Err(FoldError::BadShard {
                observer: expected_obs,
                detail: "shard phase is not map".to_owned(),
            });
        }
        // SF2' (`09` §3.1): an observer with error diagnostics fails the fold, naming
        // every such observer and its first error.
        if let Some(gap) = PlanGap::of_observer(options, shards, i, &shard) {
            refused.push(gap);
            continue;
        }
        if shard.outcome.status != Status::Ok || shard.outcome.errors > 0 {
            errored_observers.push(ObserverError {
                observer: expected_obs,
                file: observer_error_file(shards, i, &shard, expected_obs),
                errors: shard.outcome.errors,
                first_error: refused_unit::words(&shard.outcome.message).to_owned(),
            });
            continue;
        }
        let Some(facts) = shard.facts else {
            return Err(FoldError::MissingObserver {
                observer: expected_obs,
                detail: "shard has no facts section".to_owned(),
            });
        };
        if facts.rule != options.rule {
            return Err(FoldError::RuleMismatch { observer: expected_obs });
        }
        if !observers.insert(expected_obs) {
            return Err(FoldError::BadShard {
                observer: expected_obs,
                detail: "duplicate observer in shard list".to_owned(),
            });
        }
        if !facts.pp_complete {
            incomplete_observers.insert(expected_obs);
        }
        let mut obs_ids = Vec::with_capacity(facts.blobs.len());
        for b in facts.blobs {
            let entry = blob_counts.entry(b).or_insert_with(|| {
                let id = next_blob_idx;
                next_blob_idx = next_blob_idx.saturating_add(1);
                (0, id)
            });
            entry.0 += 1;
            obs_ids.push(entry.1);
            total_blob_refs += 1;
        }
        observer_blobs.push(obs_ids);
        observer_ids.push(expected_obs);
        note_owned_inputs(options, shard.inputs.as_ref(), expected_obs, &mut owned_inputs)?;
        // `shard` drops here — memory stays O(distinct blobs + entities), not O(observers * sites).
    }

    if !errored_observers.is_empty() {
        errored_observers
            .sort_by(|a, b| a.file.cmp(&b.file).then_with(|| a.observer.cmp(&b.observer)));
        return Err(FoldError::ObserverErrors { observers: errored_observers });
    }

    let summary = Pass1Summary {
        observers,
        incomplete_observers,
        blob_counts,
        observer_blobs,
        observer_ids,
        owned_inputs,
        total_blob_refs,
        shard_opens,
        refused: !refused.is_empty(),
    };
    fold_from_summary(summary, blobs, options).map(|out| plan_gaps::with_readers(out, refused))
}

/// WP-193 K2: appends `observer`'s owned inputs (`FoldOptions::ownership`), the
/// files whose readings the fold must see (`spec/migrate.md` §4.3).
fn note_owned_inputs(
    options: &FoldOptions,
    inputs: Option<&Vec<slip_model::FileRef>>,
    observer: Digest,
    lists: &mut Vec<Vec<Vec<u8>>>,
) -> Result<(), FoldError> {
    let own = &options.ownership;
    let Some(inputs) = inputs else {
        return Err(FoldError::MissingReading {
            observer: Some(observer),
            file: Vec::new(),
            why: "the shard lists no inputs",
        });
    };
    lists.push(
        inputs
            .iter()
            .filter(|inp| own.class(&inp.path) == FileClass::Owned)
            .map(|inp| inp.path.clone())
            .collect(),
    );
    Ok(())
}

fn validate_options(options: &FoldOptions) -> Result<(), FoldError> {
    if let Err(e) = options.rule.validate() {
        return Err(FoldError::InvalidOptions(e.to_owned()));
    }
    if let Err((i, e)) = options.policy.validate() {
        return Err(FoldError::InvalidOptions(format!("policy[{i}]: {e}")));
    }
    // WP-394: `--to` keeps the parent of `--from` and names one more component
    // (`rule.validate` has checked that `--from` is not empty). A root `--from` has
    // the empty parent, which every `--to` keeps.
    let parent = &options.rule.from[..options.rule.from.len() - 1];
    if options.rule.to.len() <= parent.len() || !options.rule.to.starts_with(parent) {
        return Err(FoldError::ToParent {
            parent: MigrateRule::format_path(parent),
            to: MigrateRule::format_path(&options.rule.to),
        });
    }
    // K1: the components `--to` writes past the parent of `--from`.
    let tail = options.rule.to.len().saturating_sub(options.rule.from.len() - 1);
    if tail > 1 {
        let tail = MigrateRule::format_path(&options.rule.to[options.rule.from.len() - 1..]);
        return Err(FoldError::ToTail { tail });
    }
    if options.max_fixed_point_steps == 0 {
        return Err(FoldError::InvalidOptions("max_fixed_point_steps must be >= 1".to_owned()));
    }
    Ok(())
}

#[allow(
    clippy::too_many_lines,
    reason = "streaming fold passes over blobs, fixed-point stay set, nested blocks and basis parts"
)]
fn fold_from_summary(
    summary: Pass1Summary,
    blobs: &dyn BlobStore,
    options: &mut FoldOptions,
) -> Result<FoldOutput, FoldError> {
    let Pass1Summary {
        observers,
        incomplete_observers,
        blob_counts,
        observer_blobs,
        observer_ids,
        owned_inputs,
        total_blob_refs,
        shard_opens,
        refused,
    } = summary;

    if let Some(observer) = options.frozen.keys().find(|id| !observers.contains(*id)) {
        return Err(FoldError::InvalidOptions(format!(
            "frozen observer {observer} is absent from the round-zero facts"
        )));
    }
    let unvouched = unvouched_files(&observer_ids, &owned_inputs, &options.frozen);
    let mut frozen_blobs = HashMap::new();

    // Reset per-fold state on every registered rule so reusing `FoldOptions` never leaks rows.
    for rule in &mut options.rules {
        rule.reset();
    }

    // Pass 2: read each distinct blob once in ascending content-digest order.
    let mut entities: BTreeMap<Digest, EntityInfo> = BTreeMap::new();
    // MF-B: TU-local (internal-linkage / unnamed-namespace) entities keyed by `(raw_key, decl_file)`.
    let mut local_entities: BTreeMap<(Digest, Vec<u8>), EntityInfo> = BTreeMap::new();
    // 224r §1.1: files whose blobs carried ownership entries written before designator metadata
    // existed (neither `has_designator` nor `no_designator` set).
    let mut blobs_without_designators: BTreeSet<Vec<u8>> = BTreeSet::new();
    // Interim (ledger row 73): entity keys whose winning `name` came from a blob where the
    // entity has `no_designator`, `is_unit == true`, and every prefix of its `namespace_path`
    // is inline in THAT blob (from `OpeningRole::inline` or `Designator::scope` only; never
    // across observers and never scanning printed text).
    let mut inline_root_labels: HashSet<Digest> = HashSet::new();
    // Maps file-scoped `local_unit_key(raw_key, decl_file)` back to `(raw_key, decl_file)`.
    let mut scoped_to_local: BTreeMap<Digest, (Digest, Vec<u8>)> = BTreeMap::new();
    let mut all_defined: BTreeSet<Digest> = BTreeSet::new();
    let mut all_declared_only: BTreeSet<Digest> = BTreeSet::new();
    // member_key -> (enclosing_unit_key, is_virtual)
    let mut all_declared_only_members: BTreeMap<Digest, (Digest, bool)> = BTreeMap::new();
    // WP-406: a declared-only member's display name, for the stay explanation only (the
    // least across observers, so the text does not depend on blob order).
    let mut member_names: BTreeMap<Digest, String> = BTreeMap::new();
    let mut all_used_declared_only: BTreeSet<Digest> = BTreeSet::new();
    let mut odr_used: BTreeMap<Digest, String> = BTreeMap::new();
    // The keys of `odr_used` that hold their unit as members (WP-780).
    let mut holding_uses: BTreeSet<Digest> = BTreeSet::new();
    let mut odr_unknown = BTreeSet::new();
    let mut legacy_virtual_members = BTreeSet::new();
    // WA3: every unit key recorded in at least one `MembersFact`, as a member of an
    // opening or (MF3) as a unit written outside every opening (`outside_opening`).
    let mut outside = BTreeMap::<Vec<u8>, BTreeSet<Digest>>::new();
    let mut all_member_units: HashSet<Digest> = HashSet::new();
    // SF2': per-blob declared-only members and incomplete flags so `incomplete` applies
    // ONLY per observer to the declared-only members that observer saw.
    let mut blob_doms: HashMap<u32, Vec<Digest>> = HashMap::new();
    let mut incomplete_blob_ids: HashSet<u32> = HashSet::new();
    // WP-295 stay explanation: the least file each declared-only key or member was
    // recorded in, the files whose use record is incomplete, and the members only an
    // incomplete use record counts as used.
    let mut declared_only_file: BTreeMap<Digest, Vec<u8>> = BTreeMap::new();
    let mut incomplete_use_files: BTreeSet<Vec<u8>> = BTreeSet::new();
    let mut used_by_incomplete: BTreeSet<Digest> = BTreeSet::new();
    let mut blocks_by_file: BTreeMap<Vec<u8>, BTreeMap<u64, BlockAcc>> = BTreeMap::new();
    let mut primary_to_dependents: BTreeMap<Digest, BTreeSet<Digest>> = BTreeMap::new();
    // WA4: reverse map for S7 "iff" propagation (dependent -> primary).
    let mut dependent_to_primaries: BTreeMap<Digest, BTreeSet<Digest>> = BTreeMap::new();
    let mut physical_friends: HashSet<(Digest, Digest)> = HashSet::new();
    let mut residents: BTreeMap<Digest, ExistingEntry> = BTreeMap::new();
    let mut local_residents: BTreeMap<(Digest, Vec<u8>), ExistingEntry> = BTreeMap::new();
    let mut all_lookup_holds: Vec<(Vec<u8>, HoldRow)> = Vec::new();
    let mut ordinary_edges = BTreeMap::<Digest, BTreeSet<Digest>>::new();
    let mut ordinary_seeds = BTreeMap::new();
    let mut touched_files: BTreeSet<Vec<u8>> = BTreeSet::new();
    // WP-193 FR2: the destination's namespaces (depth -> (inline, non-inline)) and the
    // least declaration at a prefix of `--to` that is not a namespace.
    let mut dest_prefixes: BTreeMap<u64, (bool, bool)> = BTreeMap::new();
    let mut dest_conflict: Option<(u64, Vec<u8>, u64, String)> = None;
    // WP-193 FR4 (WD1): the least declaration that the new prefix of `--to` would be
    // found together with, or would hide (`to_ambiguous`).
    let mut dest_ambiguous: Option<(u64, Vec<u8>, u64, String)> = None;
    // WP-193 FR3 (WC1, WC3): the openings of `--from` some observer records as
    // forbidding a multi-component tail, and the least `--to` component that is an
    // object-like macro there (`0`: none), by `(file, open offset)`.
    let mut dest_openings: BTreeMap<(Vec<u8>, u64), (bool, u64)> = BTreeMap::new();
    // WP-193 K2: each file's distinct readings (`ReadingFact`s), each with the first
    // blob that carries it, and the file of every blob that carries one.
    let mut file_readings: BTreeMap<Vec<u8>, Vec<(ReadingFact, u32)>> = BTreeMap::new();
    let mut bodies = Bodies::default();
    let mut shared_text = BTreeSet::new();
    let mut macro_opening_facts = macro_openings::Facts::default();
    let mut reading_blob_file: HashMap<u32, Vec<u8>> = HashMap::new();
    // WP-254 (OWN-G2): canonical paths of files in none of `--owned`, `--readonly` or
    // `--rebuilt` that carry an ownership row declaring an entity under `--from`.
    let mut unlisted_root_files: BTreeSet<Vec<u8>> = BTreeSet::new();
    let mut blob_decodes: u64 = 0;
    let mut row_visits: u64 = 0;

    for (&blob_id, &(multiplicity, blob_idx)) in &blob_counts {
        let bytes = blobs
            .get(&blob_id)
            .map_err(|detail| FoldError::BadBlob { blob: blob_id, detail })?
            .ok_or_else(|| FoldError::BadBlob {
                blob: blob_id,
                detail: "blob not found in store".to_owned(),
            })?;
        // Verify content addressing: a blob MUST be named by its content digest.
        let actual = content_digest(&bytes);
        if actual != blob_id {
            return Err(FoldError::BadBlob {
                blob: blob_id,
                detail: format!("blob bytes hash to {actual}, not {blob_id}"),
            });
        }
        blob_decodes += 1;
        let blob = FactBlob::from_bytes(&bytes)
            .map_err(|e| FoldError::BadBlob { blob: blob_id, detail: e.to_string() })?;
        let mut frozen_blob = unvouched
            .get(blob.file.as_slice())
            .map(|&file| BlobSeeds { file, ..BlobSeeds::default() });
        touched_files.insert(blob.file.clone());
        // WP-193 K2: a blob that records an opening carries the file's readings,
        // decoded first so its openings can be checked against its role rows (K3).
        let blob_reading = match blob.rows.iter().find(|r| r.kind == FACT_KIND_READING) {
            Some(row) => Some(ReadingFact::from_bytes(&row.payload).map_err(|e| {
                FoldError::BadBlob { blob: blob_id, detail: format!("reading row: {e}") }
            })?),
            None => None,
        };
        let has_reading = blob_reading.is_some();
        if has_reading {
            reading_blob_file.insert(blob_idx, blob.file.clone());
        }
        let mut blob_reading = blob_reading;
        // WP-193 close (re-check l finding 4): the cross-check runs both ways. A
        // complete role row with no block row in this blob is malformed too, so a
        // blob with no kind 3 row may hold no complete role row.
        let role_with_no_block = blob_reading.as_ref().and_then(|rf| {
            if blob.rows.iter().any(|r| r.kind == FACT_KIND_MEMBERS) {
                return None;
            }
            first_complete_role(rf, &[]).map(|r| r.open)
        });
        if let Some(open) = role_with_no_block {
            return Err(FoldError::BadBlob {
                blob: blob_id,
                detail: format!(
                    "reading row: the complete role row at {open} has no opening in the \
                     members row"
                ),
            });
        }

        // Per-blob inline namespace paths (structured Kiln metadata only), used to decide
        // whether a `no_designator` unit's `name` in THIS blob omitted its inline root.
        let mut blob_inline_ns: HashSet<Vec<Vec<u8>>> = HashSet::new();
        if let Some(rf) = &blob_reading {
            for inst in &rf.instances {
                for role in &inst.roles {
                    if role.inline {
                        blob_inline_ns.insert(rf.path_of(role).to_vec());
                    }
                }
            }
        }

        let mut blob_primaries = Vec::new();
        for row in &blob.rows {
            row_visits += 1;
            match row.kind {
                FACT_KIND_OWNERSHIP => {
                    let fact = OwnershipFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob { blob: blob_id, detail: format!("ownership row: {e}") }
                    })?;
                    if let Some(seeds) = &mut frozen_blob {
                        seeds.declares(&fact);
                    }
                    if (!fact.entities.is_empty() || !fact.local.is_empty())
                        && !options.ownership.is_listed(&blob.file)
                    {
                        unlisted_root_files.insert(blob.file.clone());
                    }
                    for ent in fact.entities.iter().chain(fact.local.iter()) {
                        if let Some(d) = &ent.designator {
                            note_inline_from_designator(d, &mut blob_inline_ns);
                        }
                    }
                    for ent in fact.entities {
                        if !ent.designator_known {
                            blobs_without_designators.insert(blob.file.clone());
                        }
                        let ent_inline_root = ent.designator.is_none()
                            && ent.is_unit
                            && !ent.namespace_path.is_empty()
                            && (1..=ent.namespace_path.len())
                                .all(|len| blob_inline_ns.contains(&ent.namespace_path[..len]));
                        entities
                            .entry(ent.key)
                            .and_modify(|cur| {
                                cur.ever_dependency |= ent.dependency;
                                cur.ever_owned |= !ent.dependency;
                                cur.ever_rebuilt_opening |= ent.rebuilt_opening;
                                cur.ever_unit |= ent.is_unit;
                                cur.units.extend(ent.unit);
                                if ent.name < cur.name {
                                    cur.name.clone_from(&ent.name);
                                    if ent_inline_root {
                                        inline_root_labels.insert(ent.key);
                                    } else {
                                        inline_root_labels.remove(&ent.key);
                                    }
                                    if ent.designator.is_some() {
                                        cur.designator.clone_from(&ent.designator);
                                    }
                                } else {
                                    if ent.name == cur.name && ent_inline_root {
                                        inline_root_labels.insert(ent.key);
                                    }
                                    if cur.designator.is_none() && ent.designator.is_some() {
                                        cur.designator.clone_from(&ent.designator);
                                    }
                                }
                                if ent.namespace_path < cur.namespace_path {
                                    cur.namespace_path.clone_from(&ent.namespace_path);
                                }
                            })
                            .or_insert_with(|| {
                                if ent_inline_root {
                                    inline_root_labels.insert(ent.key);
                                }
                                EntityInfo {
                                    key: ent.key,
                                    kind: ent.kind,
                                    name: ent.name,
                                    namespace_path: ent.namespace_path,
                                    designator: ent.designator,
                                    ever_dependency: ent.dependency,
                                    ever_owned: !ent.dependency,
                                    ever_rebuilt_opening: ent.rebuilt_opening,
                                    ever_unit: ent.is_unit,
                                    units: ent.unit.into_iter().collect(),
                                }
                            });
                    }
                    // MF-B: internal-linkage units are keyed by `(raw_key, blob.file)`.
                    for ent in fact.local {
                        if !ent.designator_known {
                            blobs_without_designators.insert(blob.file.clone());
                        }
                        let ent_inline_root = ent.designator.is_none()
                            && ent.is_unit
                            && !ent.namespace_path.is_empty()
                            && (1..=ent.namespace_path.len())
                                .all(|len| blob_inline_ns.contains(&ent.namespace_path[..len]));
                        let scoped = local_unit_key(&ent.key, &blob.file);
                        let local_key = (ent.key, blob.file.clone());
                        scoped_to_local.entry(scoped).or_insert_with(|| local_key.clone());
                        local_entities
                            .entry(local_key)
                            .and_modify(|cur| {
                                cur.ever_dependency |= ent.dependency;
                                cur.ever_owned |= !ent.dependency;
                                cur.ever_rebuilt_opening |= ent.rebuilt_opening;
                                cur.ever_unit |= ent.is_unit;
                                cur.units.extend(ent.unit);
                                if ent.name < cur.name {
                                    cur.name.clone_from(&ent.name);
                                    if ent_inline_root {
                                        inline_root_labels.insert(scoped);
                                    } else {
                                        inline_root_labels.remove(&scoped);
                                    }
                                    if ent.designator.is_some() {
                                        cur.designator.clone_from(&ent.designator);
                                    }
                                } else {
                                    if ent.name == cur.name && ent_inline_root {
                                        inline_root_labels.insert(scoped);
                                    }
                                    if cur.designator.is_none() && ent.designator.is_some() {
                                        cur.designator.clone_from(&ent.designator);
                                    }
                                }
                                if ent.namespace_path < cur.namespace_path {
                                    cur.namespace_path.clone_from(&ent.namespace_path);
                                }
                            })
                            .or_insert_with(|| {
                                if ent_inline_root {
                                    inline_root_labels.insert(scoped);
                                }
                                EntityInfo {
                                    key: ent.key,
                                    kind: ent.kind,
                                    name: ent.name,
                                    namespace_path: ent.namespace_path,
                                    designator: ent.designator,
                                    ever_dependency: ent.dependency,
                                    ever_owned: !ent.dependency,
                                    ever_rebuilt_opening: ent.rebuilt_opening,
                                    ever_unit: ent.is_unit,
                                    units: ent.unit.into_iter().collect(),
                                }
                            });
                    }
                }
                FACT_KIND_DEFINED => {
                    let fact = DefinedFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob { blob: blob_id, detail: format!("defined row: {e}") }
                    })?;
                    all_defined.extend(fact.defined);
                    for k in &fact.declared_only {
                        note_least(&mut declared_only_file, *k, &blob.file);
                    }
                    for dm in &fact.declared_only_members {
                        note_least(&mut declared_only_file, dm.member, &blob.file);
                    }
                    if let Some(payload) = blob.row(FACT_KIND_ODR_USES) {
                        let evidence =
                            OdrUsesFact::from_bytes(payload).map_err(|e| FoldError::BadBlob {
                                blob: blob_id,
                                detail: format!("odr_uses row: {e}"),
                            })?;
                        if evidence
                            .used
                            .iter()
                            .map(|entry| &entry.key)
                            .chain(&evidence.unknown)
                            .any(|key| {
                                fact.declared_only.binary_search(key).is_err()
                                    && fact
                                        .declared_only_members
                                        .binary_search_by_key(key, |m| m.member)
                                        .is_err()
                            })
                        {
                            return Err(FoldError::BadBlob {
                                blob: blob_id,
                                detail: "ODR use without a matching declared-only entity"
                                    .to_owned(),
                            });
                        }
                        holding_uses.extend(evidence.used.iter().map(|entry| entry.key).filter(
                            |key| {
                                !options.closed_world
                                    || evidence.class_allocation.binary_search(key).is_err()
                            },
                        ));
                        for entry in evidence.used {
                            match odr_used.entry(entry.key) {
                                std::collections::btree_map::Entry::Occupied(mut name) => {
                                    if entry.name < *name.get() {
                                        name.insert(entry.name);
                                    }
                                }
                                std::collections::btree_map::Entry::Vacant(name) => {
                                    name.insert(entry.name);
                                }
                            }
                        }
                        odr_unknown.extend(evidence.unknown);
                    } else {
                        // Kind 6 never recorded uses of namespace-scope declarations.
                        odr_unknown.extend(fact.declared_only.iter().copied());
                        legacy_virtual_members.extend(
                            fact.declared_only_members
                                .iter()
                                .filter(|dm| dm.is_virtual)
                                .map(|dm| dm.member),
                        );
                    }
                    all_declared_only.extend(fact.declared_only);
                    if blob.row(FACT_KIND_ODR_USES).is_none()
                        && !fact.declared_only_members.is_empty()
                    {
                        let members_here: Vec<Digest> =
                            fact.declared_only_members.iter().map(|dm| dm.member).collect();
                        blob_doms.insert(blob_idx, members_here);
                    }
                    for dm in fact.declared_only_members {
                        match member_names.entry(dm.member) {
                            std::collections::btree_map::Entry::Vacant(v) => {
                                v.insert(dm.name);
                            }
                            std::collections::btree_map::Entry::Occupied(mut o) => {
                                if dm.name < *o.get() {
                                    o.insert(dm.name);
                                }
                            }
                        }
                        all_declared_only_members
                            .entry(dm.member)
                            .and_modify(|cur| {
                                cur.1 |= dm.is_virtual;
                                if dm.unit < cur.0 {
                                    cur.0 = dm.unit;
                                }
                            })
                            .or_insert((dm.unit, dm.is_virtual));
                    }
                }
                FACT_KIND_ODR_USES => {
                    if blob.row(FACT_KIND_DEFINED).is_none() {
                        return Err(FoldError::BadBlob {
                            blob: blob_id,
                            detail: "ODR-use row without a defined row".to_owned(),
                        });
                    }
                }
                FACT_KIND_USED_DECLARED_ONLY => {
                    let fact = UsedDeclaredOnlyFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob {
                            blob: blob_id,
                            detail: format!("used_declared_only row: {e}"),
                        }
                    })?;
                    all_used_declared_only.extend(fact.used);
                    if fact.incomplete {
                        incomplete_blob_ids.insert(blob_idx);
                        incomplete_use_files.insert(blob.file.clone());
                    }
                }
                FACT_KIND_MEMBERS => {
                    let fact = MembersFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob { blob: blob_id, detail: format!("members row: {e}") }
                    })?;
                    all_member_units.extend(fact.outside.iter().copied());
                    if options.physical_only && !fact.outside.is_empty() {
                        outside.entry(blob.file.clone()).or_default().extend(fact.outside);
                    }
                    if !has_reading && !fact.openings.is_empty() {
                        return Err(FoldError::MissingReading {
                            observer: None,
                            file: blob.file.clone(),
                            why: "a blob records a namespace opening and no reading",
                        });
                    }
                    // WP-193 K3 (design revisit §3.1): one writer writes both rows, so
                    // every block row has a complete role row in the same blob with
                    // its offset, name and path, unless its reading is opaque (which
                    // the guard refuses anyway). Otherwise the blob is malformed.
                    if let Some(rf) = &blob_reading
                        && let Some(op) = fact.openings.iter().find(|op| !has_role_row(rf, op))
                    {
                        return Err(FoldError::BadBlob {
                            blob: blob_id,
                            detail: format!(
                                "members row: the opening at {} has no complete role row in \
                                 the reading row",
                                op.open_offset
                            ),
                        });
                    }
                    if let Some(rf) = &blob_reading
                        && let Some(r) = first_complete_role(rf, &fact.openings)
                    {
                        return Err(FoldError::BadBlob {
                            blob: blob_id,
                            detail: format!(
                                "reading row: the complete role row at {} has no opening in \
                                 the members row",
                                r.open
                            ),
                        });
                    }
                    let file_blocks = blocks_by_file.entry(blob.file.clone()).or_default();
                    for op in fact.openings {
                        let acc = file_blocks.entry(op.open_offset).or_insert_with(|| BlockAcc {
                            body_lo: op.body_lo,
                            body_hi: op.body_hi,
                            close_offset: op.close_offset,
                            members: BTreeSet::new(),
                            barriers: BTreeSet::new(),
                            unkeyed: BTreeSet::new(),
                            unnamed: BTreeSet::new(),
                            views: BTreeSet::new(),
                            bounds_conflict: false,
                            inline: false,
                        });
                        acc.inline |=
                            blob_reading.iter().flat_map(|rf| &rf.instances).any(|reading| {
                                reading.roles_at(op.open_offset).iter().any(|r| r.inline)
                            });
                        // SF-F1: one opening whose bounds differ by reading is one text
                        // nested two ways: the union of its bounds, and a nesting split
                        // at its root (below), never a hard error.
                        if acc.body_lo != op.body_lo
                            || acc.body_hi != op.body_hi
                            || acc.close_offset != op.close_offset
                        {
                            acc.bounds_conflict = true;
                            acc.body_lo = acc.body_lo.min(op.body_lo);
                            acc.body_hi = acc.body_hi.max(op.body_hi);
                            acc.close_offset = acc.close_offset.max(op.close_offset);
                        }
                        for m in &op.members {
                            all_member_units.insert(m.key);
                        }
                        acc.members.extend(op.members);
                        acc.barriers.extend(op.barriers);
                        acc.unkeyed.extend(op.unkeyed);
                        acc.unnamed.extend(op.unnamed);
                        // WA2: retain `(namespace_path, in_included_root)` per view.
                        acc.views.insert((op.namespace_path, op.in_included_root));
                    }
                }
                FACT_KIND_READING => {
                    let Some(fact) = blob_reading.take() else { continue };
                    let seen = file_readings.entry(blob.file.clone()).or_default();
                    let group = seen.iter().position(|(f, _)| *f == fact).unwrap_or_else(|| {
                        let group = seen.len();
                        seen.push((fact, blob_idx));
                        group
                    });
                    macro_opening_facts.reading(&blob.file, blob_idx, group);
                }
                slip_model::migrate::body::FACT_KIND_BODY if options.physical_only => {
                    let uses = slip_model::migrate::body::BodyUse::read(&row.payload)
                        .map_err(|e| FoldError::BadBlob { blob: blob_id, detail: e.to_string() })?;
                    bodies.read(&blob.file, blob_idx, uses);
                }
                FACT_KIND_MACRO_OPENINGS => {
                    let uses = MacroOpeningUse::read_row(&row.payload).map_err(|e| {
                        FoldError::BadBlob {
                            blob: blob_id,
                            detail: format!("macro openings row: {e}"),
                        }
                    })?;
                    macro_opening_facts.read(&blob.file, blob_idx, uses);
                }
                FACT_KIND_PRIMARIES => {
                    let fact = PrimariesFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob { blob: blob_id, detail: format!("primaries row: {e}") }
                    })?;
                    for link in &fact.links {
                        primary_to_dependents
                            .entry(link.primary)
                            .or_default()
                            .insert(link.dependent);
                        dependent_to_primaries
                            .entry(link.dependent)
                            .or_default()
                            .insert(link.primary);
                    }
                    blob_primaries = fact.links;
                }
                FACT_KIND_PHYSICAL_FRIENDS => {
                    let fact = PrimariesFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob {
                            blob: blob_id,
                            detail: format!("physical friends row: {e}"),
                        }
                    })?;
                    for link in fact.links {
                        if blob_primaries.binary_search(&link).is_err() {
                            return Err(FoldError::BadBlob {
                                blob: blob_id,
                                detail: format!(
                                    "physical friends row: link {} -> {} is missing from this blob's primaries row",
                                    link.dependent, link.primary
                                ),
                            });
                        }
                        physical_friends.insert(unordered_link(link.dependent, link.primary));
                    }
                }
                FACT_KIND_EXISTING => {
                    let fact = ExistingFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob { blob: blob_id, detail: format!("existing row: {e}") }
                    })?;
                    for ent in fact.program_wide {
                        residents
                            .entry(ent.key)
                            .and_modify(|cur| {
                                if ent.name < cur.name {
                                    cur.name.clone_from(&ent.name);
                                }
                            })
                            .or_insert(ent);
                    }
                    for ent in fact.local {
                        local_residents
                            .entry((ent.key, blob.file.clone()))
                            .and_modify(|cur| {
                                if ent.name < cur.name {
                                    cur.name.clone_from(&ent.name);
                                }
                            })
                            .or_insert(ent);
                    }
                }
                FACT_KIND_LOOKUP_HOLDS => {
                    let fact = LookupHoldsFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob {
                            blob: blob_id,
                            detail: format!("lookup_holds row: {e}"),
                        }
                    })?;
                    for hold_row in fact.rows {
                        all_lookup_holds.push((blob.file.clone(), hold_row));
                    }
                }
                FACT_KIND_OWNED_REFS => {
                    if let Some(seeds) = &mut frozen_blob {
                        let fact = OwnedRefsFact::from_bytes(&row.payload).map_err(|e| {
                            FoldError::BadBlob {
                                blob: blob_id,
                                detail: format!("owned_refs row: {e}"),
                            }
                        })?;
                        seeds.names(blob_id, fact);
                    }
                }
                FACT_KIND_ORDINARY_LOOKUP => {
                    let fact =
                        LookupHoldsFact::from_ordinary_lookup_bytes(&row.payload).map_err(|e| {
                            FoldError::BadBlob {
                                blob: blob_id,
                                detail: format!("ordinary_lookup row: {e}"),
                            }
                        })?;
                    for hold in fact.rows {
                        if options.physical_only {
                            all_lookup_holds.push((blob.file.clone(), hold));
                            continue;
                        }
                        let holder = hold.holder.expect("ordinary route has a holder");
                        let found = hold.routes[0].found;
                        match (holder, found) {
                            (UnitRef::Keyed(a), UnitRef::Keyed(b)) if a != b => {
                                ordinary_edges.entry(a).or_default().insert(b);
                                ordinary_edges.entry(b).or_default().insert(a);
                            }
                            (UnitRef::Keyed(key), UnitRef::Pinned | UnitRef::Fixed)
                            | (UnitRef::Pinned | UnitRef::Fixed, UnitRef::Keyed(key)) => {
                                ordinary_seeds.entry(key).or_insert((blob.file.clone(), hold.site));
                            }
                            _ => {}
                        }
                        all_lookup_holds.push((blob.file.clone(), hold));
                    }
                }
                FACT_KIND_DESTINATION => {
                    let fact = DestinationFact::from_bytes(&row.payload).map_err(|e| {
                        FoldError::BadBlob {
                            blob: blob_id,
                            detail: format!("destination row: {e}"),
                        }
                    })?;
                    let to_len = options.rule.to.len() as u64;
                    for decl in fact.decls {
                        if decl.depth > to_len {
                            return Err(FoldError::BadBlob {
                                blob: blob_id,
                                detail: format!(
                                    "destination row: depth {} exceeds `--to`'s {to_len} components",
                                    decl.depth
                                ),
                            });
                        }
                        match decl.kind {
                            DestinationKind::Namespace => {
                                dest_prefixes.entry(decl.depth).or_default().1 = true;
                            }
                            DestinationKind::InlineNamespace => {
                                dest_prefixes.entry(decl.depth).or_default().0 = true;
                            }
                            DestinationKind::NotNamespace => {
                                let cand = (decl.depth, blob.file.clone(), decl.offset, decl.what);
                                if dest_conflict.as_ref().is_none_or(|cur| cand < *cur) {
                                    dest_conflict = Some(cand);
                                }
                            }
                            DestinationKind::Ambiguous => {
                                let cand = (decl.depth, blob.file.clone(), decl.offset, decl.what);
                                if dest_ambiguous.as_ref().is_none_or(|cur| cand < *cur) {
                                    dest_ambiguous = Some(cand);
                                }
                            }
                        }
                    }
                    for op in fact.openings {
                        if op.macro_depth > to_len {
                            return Err(FoldError::BadBlob {
                                blob: blob_id,
                                detail: format!(
                                    "destination row: macro depth {} exceeds `--to`'s {to_len} components",
                                    op.macro_depth
                                ),
                            });
                        }
                        // WD4 (FR4): keyed by the close, which every reading shares.
                        let e = dest_openings.entry((blob.file.clone(), op.close)).or_default();
                        e.0 |= op.forbids_tail;
                        if op.macro_depth > 0 && (e.1 == 0 || op.macro_depth < e.1) {
                            e.1 = op.macro_depth;
                        }
                    }
                }
                _ => {}
            }

            // Dispatch to every pluggable FoldRule subscribed to this fact kind.
            for rule in &mut options.rules {
                if rule.fact_kinds().contains(&row.kind) {
                    rule.ingest(&blob.file, row.kind, &row.payload, multiplicity)
                        .map_err(|detail| FoldError::RuleError { rule: rule.name(), detail })?;
                }
            }
        }
        if let Some(seeds) = frozen_blob {
            frozen_blobs.insert(blob_idx, seeds);
        }
    }

    // SF2' (`09` §4 S2): an observer with an incomplete use record counts as using
    // ONLY the declared-only members that observer saw; never pooled across observers.
    if !incomplete_blob_ids.is_empty() && !blob_doms.is_empty() {
        for obs_blobs in &observer_blobs {
            if obs_blobs.iter().any(|b| incomplete_blob_ids.contains(b)) {
                for b in obs_blobs {
                    if let Some(members_here) = blob_doms.get(b) {
                        for &m in members_here {
                            if all_used_declared_only.insert(m) {
                                used_by_incomplete.insert(m);
                            }
                        }
                    }
                }
            }
        }
    }
    // WP-193 K2 (`spec/migrate.md` §4.3): every owned input of every shard has a blob
    // with a `ReadingFact`, or a missing row would read as "did not read the file".
    for ((obs, obs_blobs), owned) in observer_ids.iter().zip(&observer_blobs).zip(&owned_inputs) {
        let read: HashSet<&[u8]> =
            obs_blobs.iter().filter_map(|b| reading_blob_file.get(b).map(Vec::as_slice)).collect();
        if let Some(p) = owned.iter().find(|p| !read.contains(p.as_slice())) {
            return Err(FoldError::MissingReading {
                observer: Some(*obs),
                file: p.clone(),
                why: "an owned input has no reading",
            });
        }
    }
    // WP-193 K2: an observer of each blob with a reading, for the guard's notes.
    let mut reading_observer: HashMap<u32, Digest> = HashMap::new();
    for (obs, obs_blobs) in observer_ids.iter().zip(&observer_blobs) {
        for b in obs_blobs {
            if reading_blob_file.contains_key(b) {
                reading_observer.entry(*b).or_insert(*obs);
            }
        }
    }
    let mut frozen_observers = Vec::new();
    let mut direct_pins = BTreeMap::<Digest, usize>::new();
    for ((&id, inputs), blobs) in observer_ids.iter().zip(&owned_inputs).zip(&observer_blobs) {
        if let Some(failure) = options.frozen.get(&id) {
            let entry = explain_observer(id, failure, inputs, &unvouched, blobs, &frozen_blobs);
            for &key in entry.units.keys() {
                *direct_pins.entry(key).or_default() += 1;
            }
            frozen_observers.push(entry);
        }
    }
    drop(frozen_blobs);
    drop(observer_blobs);
    drop(reading_blob_file);
    drop(blob_doms);
    drop(incomplete_blob_ids);

    // WP-254 (OWN-G2): a file in none of `--owned`, `--readonly` or `--rebuilt` that
    // declares an entity under `--from` is an input error naming every such file,
    // unless `--unlisted-readonly` (`options.unlisted_readonly`) restores the old
    // read-only default.
    if !unlisted_root_files.is_empty() && !options.unlisted_readonly {
        return Err(FoldError::UnlistedDeclaringFiles {
            files: unlisted_root_files.into_iter().collect(),
        });
    }

    // WP-193 FR2 (`09` §4 S5): the destination and each of its prefixes must name a
    // namespace or nothing in every observer; refused at the rule, before any edit.
    if let Some((depth, file, offset, what)) = dest_conflict {
        let prefix = MigrateRule::format_path(&options.rule.to[..depth as usize]);
        return Err(FoldError::ToNotNamespace { prefix, what, file, offset });
    }

    // Pass 3: resolve policy entries against observed entities (program-wide and file-local).
    let judged_pins: &[Digest] =
        if options.physical_only && options.judged_pins { &options.pins } else { &[] };
    let (resolved, pin_names) = resolve_policy(
        (&options.policy, refused),
        judged_pins,
        &entities,
        &local_entities,
        &blobs_without_designators,
        &inline_root_labels,
    )?;
    let Resolved {
        stay: policy_stay,
        moves: policy_moves,
        only: policy_only,
        bindings,
        unbound,
        mut notes,
    } = resolved;
    if let Some((depth, file, offset, what)) = &dest_ambiguous {
        let depth = *depth as usize;
        notes.push(format!(
            "to_ambiguous: a new `{}` would be found together with, or hide, `{}` ({what}) at \
             {}@{offset}: every opening of `{}` that would be renamed {}",
            MigrateRule::format_path(&options.rule.to[..depth]),
            String::from_utf8_lossy(&options.rule.to[depth - 1]),
            String::from_utf8_lossy(file),
            MigrateRule::format_path(&options.rule.from),
            if options.physical_only { "requires judgement" } else { "refuses" },
        ));
    }

    // WP-992: the units that the run lists instead of failing. They stay, and nothing
    // else is said of them.
    let mut unplaced: BTreeSet<Digest> = BTreeSet::new();
    // Those of them that a row of `lookup_holds` names. The fold would end at the row.
    let mut unknown_in_rows: BTreeSet<Digest> = BTreeSet::new();
    if options.list_plan_gaps {
        let locals =
            local_entities.iter().map(|((raw, file), info)| (local_unit_key(raw, file), info));
        let all = entities.iter().map(|(key, info)| (*key, info)).chain(locals);
        // An opening of a rebuilt file has no members fact, and is held by S1g.
        let unknown = all.filter(|(key, info)| {
            info.ever_owned
                && info.ever_unit
                && !info.ever_rebuilt_opening
                && !all_member_units.contains(key)
        });
        unplaced.extend(unknown.map(|(key, _)| key));
    }

    // Pre-fixpoint unit check on kind 7 `lookup_holds` (`spec/migrate.md` §4.3, WP-226 FR1 F1):
    // every `UnitRef::Keyed(k)` in `holder`, `found`, `ord_udir.directive` and `adl_ns.bringers`
    // must name a known fold unit (in `all_member_units` with `ever_unit != false`, or an
    // all-observer dependency unit with `ever_unit == true`). Never map a non-unit member to its
    // enclosing unit and never silently treat an unknown key as a mover.
    if !all_lookup_holds.is_empty() {
        sort_hold_rows(&mut all_lookup_holds);
        let entity_info_of = |k: &Digest| {
            entities.get(k).or_else(|| scoped_to_local.get(k).and_then(|lp| local_entities.get(lp)))
        };
        let is_known_hold_unit = |k: &Digest| -> bool {
            if let Some(info) = entity_info_of(k) {
                if !info.ever_unit {
                    return false;
                }
                if (info.ever_dependency && !info.ever_owned)
                    || (options.derived == Derived::Unwired && info.ever_rebuilt_opening)
                {
                    return true;
                }
                all_member_units.contains(k)
            } else {
                all_member_units.contains(k)
            }
        };
        let name_of = |k: &Digest| entity_info_of(k).map(|i| i.name.clone());
        if options.list_plan_gaps {
            unknown_in_rows = unknown_hold_units(&all_lookup_holds, &is_known_hold_unit);
            unplaced.extend(&unknown_in_rows);
        } else {
            check_hold_units(&all_lookup_holds, &is_known_hold_unit, &name_of)?;
        }
    }

    // Pass 4: compute stay set to a fixed point (S1, S2, S3, S6, S7 + pluggable rules).
    let mut stay_set: BTreeMap<Digest, BTreeSet<StayReason>> = BTreeMap::new();
    // WP-295: where each (key, reason) came from, the first time it was added.
    let mut prov: BTreeMap<(Digest, StayReason), Prov> = BTreeMap::new();

    if options.physical_only {
        bodies.join(options, &file_readings, &macro_opening_facts, |file| {
            incomplete_observers.is_empty() && !unvouched.contains(file)
        });
        // Join each specialisation to its primary before adding the edges
        // between different expansions. A primary is a subject of this
        // write, not another entity declared by the invocation.
        for body in bodies.sites.values_mut() {
            let primaries: BTreeSet<_> = body
                .subjects
                .iter()
                .filter_map(|key| dependent_to_primaries.get(key))
                .flatten()
                .copied()
                .collect();
            body.subjects.extend(primaries);
        }
        for body in bodies.sites.values().filter(|b| b.reason.is_none()) {
            // A single name controls every enclosed declaration. Keep this
            // physical link distinct from lookup holds.
            if let Some(&first) = body.subjects.first() {
                for &key in body.subjects.iter().skip(1) {
                    if primary_to_dependents.entry(first).or_default().insert(key) {
                        shared_text.insert(unordered_link(first, key));
                    }
                    dependent_to_primaries.entry(key).or_default().insert(first);
                }
            }
        }
    }
    // S1: dependency entity in any observer (program-wide and file-scoped TU-local; MF-B).
    for (key, info) in &entities {
        if info.ever_dependency {
            stay_set.entry(*key).or_default().insert(StayReason::S1Dependency);
        }
    }
    for ((raw_key, file), info) in &local_entities {
        if info.ever_dependency {
            stay_set
                .entry(local_unit_key(raw_key, file))
                .or_default()
                .insert(StayReason::S1Dependency);
        }
    }
    // S1g (WP-254, OWN-G3): while derived edits are unwired, any unit with a declaration
    // that is a member of a root opening written in a `--rebuilt` file stays, fixed in
    // every observer like S1 (never overridden by policy `moves`). A non-unit member
    // (`!info.ever_unit`, such as a class method `KS::m()`) is never itself a stay-set
    // unit; its enclosing namespace-scope unit(s) in `info.units` stay instead (N2).
    let mut generated_held: u64 = 0;
    if options.derived == Derived::Unwired {
        for (key, info) in &entities {
            if !info.ever_rebuilt_opening {
                continue;
            }
            if info.ever_unit {
                if stay_set.entry(*key).or_default().insert(StayReason::S1gGenerated) {
                    generated_held += 1;
                }
            } else {
                for &u in &info.units {
                    if stay_set.entry(u).or_default().insert(StayReason::S1gGenerated) {
                        generated_held += 1;
                    }
                }
            }
        }
        for ((raw_key, file), info) in &local_entities {
            if !info.ever_rebuilt_opening {
                continue;
            }
            if info.ever_unit {
                if stay_set
                    .entry(local_unit_key(raw_key, file))
                    .or_default()
                    .insert(StayReason::S1gGenerated)
                {
                    generated_held += 1;
                }
            } else {
                for &u in &info.units {
                    if stay_set.entry(u).or_default().insert(StayReason::S1gGenerated) {
                        generated_held += 1;
                    }
                }
            }
        }
    }
    for (key, reasons) in &stay_set {
        for (r, arm) in [
            (StayReason::S1Dependency, "dependency"),
            (StayReason::S1gGenerated, "rebuilt_opening"),
        ] {
            if reasons.contains(&r) {
                prov.entry((*key, r)).or_insert_with(|| Prov::arm(arm));
            }
        }
    }
    // S2 joins the ODR-use and definition evidence across observers.
    let t2_entities = odr_used
        .iter()
        .filter(|(key, _)| !all_defined.contains(*key))
        .filter_map(|(key, name)| {
            Some(T2Entity {
                key: *key,
                name: name.clone(),
                declaration: declared_only_file.get(key)?.clone(),
            })
        })
        .collect();
    for key in &all_declared_only {
        if (odr_used.contains_key(key)
            || odr_unknown.contains(key)
            || all_used_declared_only.contains(key))
            && !all_defined.contains(key)
            && !policy_moves.contains(key)
        {
            stay_set.entry(*key).or_default().insert(StayReason::S2DeclaredOnly);
            let mut p = Prov::arm("declared_only");
            p.at = declared_only_file.get(key).map(|f| (f.clone(), 0));
            prov.entry((*key, StayReason::S2DeclaredOnly)).or_insert(p);
        }
    }
    // S2 (class members, hidden friends, template instantiations, `09` §4 S2, WA3 & WA5):
    // An ODR-used or unknown member holds its enclosing class or primary template,
    // unless defined or declared at namespace scope in an observer. In a closed world
    // the use of a class allocation function by a constructor or destructor definition
    // alone is none: no code of the program refers to it (WP-780).
    // WP-295: the members holding each unit, by arm (0 virtual, 1 used, 2 incomplete).
    let mut member_holds: BTreeMap<Digest, Vec<(u8, Digest)>> = BTreeMap::new();
    for (member, &(unit, is_virtual)) in &all_declared_only_members {
        if all_defined.contains(member) || all_declared_only.contains(member) {
            continue;
        }
        if (holding_uses.contains(member)
            || odr_unknown.contains(member)
            || legacy_virtual_members.contains(member)
            || all_used_declared_only.contains(member))
            && !policy_moves.contains(member)
            && !policy_moves.contains(&unit)
        {
            stay_set.entry(unit).or_default().insert(StayReason::S2DeclaredOnly);
            let arm = if is_virtual {
                0
            } else if !holding_uses.contains(member)
                && (odr_unknown.contains(member) || used_by_incomplete.contains(member))
            {
                2
            } else {
                1
            };
            member_holds.entry(unit).or_default().push((arm, *member));
        }
    }
    for (unit, holds) in &member_holds {
        let mut counts = [0u64; 3];
        for (arm, _) in holds {
            counts[usize::from(*arm)] += 1;
        }
        let first = holds.iter().map(|(a, _)| *a).min().unwrap_or(0);
        let via: Vec<Digest> = holds.iter().filter(|(a, _)| *a == first).map(|(_, m)| *m).collect();
        let at = via.iter().find_map(|m| declared_only_file.get(m)).map(|f| (f.clone(), 0));
        prov.entry((*unit, StayReason::S2DeclaredOnly)).or_insert(Prov {
            arm: format!(
                "member[virtual={},used={},incomplete={}]",
                counts[0], counts[1], counts[2]
            ),
            via,
            via_count: holds.len() as u64,
            at,
        });
    }
    drop(member_holds);
    // S3: policy `stay` (including `stay <namespace>::*`).
    for key in &policy_stay {
        stay_set.entry(*key).or_default().insert(StayReason::S3Policy);
        prov.entry((*key, StayReason::S3Policy)).or_insert_with(|| Prov::arm("policy"));
    }
    // S3, arm `outside_only` (`spec/migrate.md` §4.3): with an `only` entry, every owned
    // unit under `--from` that no `only` entry binds stays. `stay` wins over `only`: its
    // units are seeded above, with the arm `policy`. A unit an `only` entry binds is
    // seeded by nothing here; S1-S8 still apply to it.
    let mut outside_only: u64 = 0;
    if let Some(only) = &policy_only {
        let locals =
            local_entities.iter().map(|((raw, file), info)| (local_unit_key(raw, file), info));
        for (key, info) in entities.iter().map(|(k, i)| (*k, i)).chain(locals) {
            if !(info.ever_owned && info.ever_unit) || only.contains(&key) {
                continue;
            }
            outside_only += 1;
            stay_set.entry(key).or_default().insert(StayReason::S3Policy);
            prov.entry((key, StayReason::S3Policy)).or_insert_with(|| Prov::arm("outside_only"));
        }
    }
    let mut physical = options.physical_only.then(Physical::default);
    if let Some(table) = &mut physical {
        table.bodies = bodies;
        table.outside = outside;
        // A macro opening with a WP-426 file cut is writable. Check
        // only the availability of this edit kind here. The actual
        // first mover and cut follow the completed physical closure.
        let writable = macro_opening_facts.clone().decide(
            &file_readings,
            |_, _| Some(true),
            |file| incomplete_observers.is_empty() && !unvouched.contains(file),
        );
        table.record_links(&entities, &primary_to_dependents, &shared_text, &physical_friends);
        for (key, at) in table.record(
            options,
            &writable,
            &blocks_by_file,
            &file_readings,
            &entities,
            &all_lookup_holds,
        ) {
            stay_set.entry(key).or_default().insert(StayReason::S1gGenerated);
            prov.entry((key, StayReason::S1gGenerated))
                .or_insert(Prov { at: Some(at), ..Prov::arm("unwritable_opening") });
        }
        table.name_locals(local_entities.iter().map(|((raw, file), info)| {
            (local_unit_key(raw, file), (*raw, &file[..]), info.kind, info.name.clone())
        }));
        table.name_residents(
            residents
                .values()
                .chain(local_residents.values())
                .map(|e| (e.key, e.kind, e.name.clone())),
        );
    }
    // S6: pins from earlier rounds.
    let mut pins_sorted =
        if options.physical_only && !options.judged_pins { vec![] } else { options.pins.clone() };
    pins_sorted.sort();
    pins_sorted.dedup();
    for key in &pins_sorted {
        stay_set.entry(*key).or_default().insert(StayReason::S6Pin);
        prov.entry((*key, StayReason::S6Pin)).or_insert_with(|| Prov::arm("pin"));
    }

    for key in &unplaced {
        stay_set.entry(*key).or_default().insert(StayReason::S6Pin);
        prov.entry((*key, StayReason::S6Pin)).or_insert_with(|| Prov::arm("unit_unknown"));
    }

    for (key, at) in ordinary_seeds {
        if stay_set.entry(key).or_default().insert(StayReason::S6Pin) {
            prov.insert(
                (key, StayReason::S6Pin),
                Prov { at: Some(at), ..Prov::arm("ordinary_lookup") },
            );
        }
    }

    // S8: seed only from unvouched files. Explicit `moves` can override S2 alone.
    for &key in direct_pins.keys() {
        stay_set.entry(key).or_default().insert(StayReason::S8Frozen);
        prov.entry((key, StayReason::S8Frozen)).or_insert_with(|| Prov::arm("frozen"));
    }

    // A pair annotated in any observer is physical in both directions.
    let edge_reason = |from, to, s7_arm| {
        if !physical_friends.is_empty() && physical_friends.contains(&unordered_link(from, to)) {
            (StayReason::PhysicalFriend, "physical_friend")
        } else {
            (StayReason::S7Primary, s7_arm)
        }
    };
    // Fixed-point loop: bidirectional links (worklist, O(V + E) total, WA4)
    // and pluggable rules, with an explicit iteration cap that fails closed.
    let mut s7_frontier: Vec<Digest> = stay_set.keys().copied().collect();
    let mut s7_propagated: BTreeSet<Digest> = s7_frontier.iter().copied().collect();
    let mut fixed_point_steps: u64 = 0;
    loop {
        fixed_point_steps += 1;
        if fixed_point_steps > options.max_fixed_point_steps {
            return Err(FoldError::FixedPointLimit { limit: options.max_fixed_point_steps });
        }
        // WP-295: each addition with where it came from (a neighbour over an edge, or
        // the index of the rule that added it).
        let mut additions: Vec<(Digest, StayReason, Came)> = Vec::new();

        // Propagate same-side constraints in both directions, including S7
        // template links and friend declarations written by a class's text.
        for node in std::mem::take(&mut s7_frontier) {
            // A key that already stays (for any reason) gets no S7 reason from its
            // neighbour: so a dependent pinned by S2 is `[S2]`, not `[S2, S7]` (FR4 note).
            if let Some(dependents) = primary_to_dependents.get(&node) {
                for &dep in dependents {
                    if !stay_set.contains_key(&dep) {
                        let (reason, arm) = edge_reason(node, dep, "primary_to_dependent");
                        additions.push((dep, reason, Came::Edge(node, arm)));
                    }
                }
            }
            if let Some(primaries) = dependent_to_primaries.get(&node) {
                for &prim in primaries {
                    if !stay_set.contains_key(&prim) {
                        let (reason, arm) = edge_reason(node, prim, "dependent_to_primary");
                        additions.push((prim, reason, Came::Edge(node, arm)));
                    }
                }
            }
            if let Some(neighbors) = ordinary_edges.get(&node) {
                for &other in neighbors {
                    if !stay_set.contains_key(&other) {
                        additions.push((
                            other,
                            StayReason::S6Pin,
                            Came::Edge(node, "ordinary_lookup"),
                        ));
                    }
                }
            }
        }

        // The ladder pass makes no lookup predictions here.
        if !options.physical_only {
            let ctx = FoldContext {
                rule: &options.rule,
                policy: &options.policy,
                stay_set: &stay_set,
                entities: &entities,
                local_entities: &local_entities,
                residents: &residents,
                local_residents: &local_residents,
            };
            for (i, rule) in options.rules.iter_mut().enumerate() {
                let extra = rule
                    .step_stay(&ctx)
                    .map_err(|detail| FoldError::RuleError { rule: rule.name(), detail })?;
                additions.extend(extra.into_iter().map(|(k, r)| (k, r, Came::Rule(i))));
            }
        }

        let mut changed = false;
        for (key, reason, came) in additions {
            if stay_set.entry(key).or_default().insert(reason) {
                changed = true;
                let p = match came {
                    Came::Edge(from, edge) => {
                        Prov { arm: edge.to_owned(), via: vec![from], via_count: 1, at: None }
                    }
                    Came::Rule(i) => match options.rules[i].explain(&key) {
                        Some(StayLink { arm, via, at }) => {
                            Prov { arm, via_count: via.len() as u64, via, at }
                        }
                        None => Prov::arm(options.rules[i].name()),
                    },
                };
                prov.entry((key, reason)).or_insert(p);
            }
            if s7_propagated.insert(key) {
                s7_frontier.push(key);
            }
        }
        if !changed {
            break;
        }
    }

    // SF-E3 (`09` §7 U4 `friend_first_declaration`): every tie link has both ends on one
    // side after the fixed point; fail closed otherwise.
    check_ties(&primary_to_dependents, &|k: &Digest| stay_set.contains_key(k))?;

    // SF-I2 (WP-175 FR9): an entity no observer saw as its own unit (an anonymous union's
    // member, a member specialisation) is written by its unit's text, so it stays exactly
    // when that unit does: its uses keep their spelling with it (S7, the unit's tie). Its
    // units all on one side, or the fold fails closed as a split tie would.
    let mut joined: Vec<Digest> = Vec::new();
    let locals = local_entities.iter().map(|((raw, file), info)| (local_unit_key(raw, file), info));
    for (key, info) in entities.iter().map(|(k, i)| (*k, i)).chain(locals) {
        if info.ever_unit || info.units.is_empty() {
            continue;
        }
        let staying = info.units.iter().filter(|u| stay_set.contains_key(*u)).count();
        if staying == 0 {
            continue;
        }
        if staying < info.units.len() {
            let moving = info.units.iter().find(|u| !stay_set.contains_key(*u)).copied();
            return Err(FoldError::FriendFirstDeclaration {
                dependent: key,
                primary: moving.unwrap_or(key),
            });
        }
        joined.push(key);
    }
    for key in joined {
        stay_set.entry(key).or_default().insert(StayReason::S7Primary);
        let via: Vec<Digest> = entities
            .get(&key)
            .or_else(|| scoped_to_local.get(&key).and_then(|lp| local_entities.get(lp)))
            .map(|i| i.units.iter().copied().collect())
            .unwrap_or_default();
        prov.entry((key, StayReason::S7Primary)).or_insert(Prov {
            arm: "unit_text".to_owned(),
            via_count: via.len() as u64,
            via,
            at: None,
        });
    }

    // Post-fixpoint `adl_hold` guard (`spec/migrate.md` §4.3, F1-ADL §3.3):
    // every `lookup_holds` row must have at least one live route; fail closed otherwise.
    // WP-407: an `h_reach` row whose function stays and whose bringers all move is
    // let go, not violated; it is reported below.
    if !options.physical_only {
        check_holds(&all_lookup_holds, &|k| stay_set.contains_key(k))?;
    }
    // The units check below takes such an entity through its units (including enclosing
    // namespace-scope units held by S1g in a rebuilt root opening).
    let is_held_rebuilt_unit = |k: &Digest| {
        options.derived == Derived::Unwired
            && entities
                .get(k)
                .or_else(|| scoped_to_local.get(k).and_then(|lp| local_entities.get(lp)))
                .is_some_and(|i| i.ever_rebuilt_opening && i.ever_unit)
    };
    let units_known = |k: &Digest| {
        let info = entities
            .get(k)
            .or_else(|| scoped_to_local.get(k).and_then(|lp| local_entities.get(lp)));
        info.is_some_and(|i| {
            !i.ever_unit
                && !i.units.is_empty()
                && i.units.iter().all(|u| all_member_units.contains(u) || is_held_rebuilt_unit(u))
        })
    };

    // Pass 5: validate stayers/movers and build canonical parts and root.
    // `StaySetPart` is finalised after `file_parts` so its kept export (single source for
    // `stayer` lines and `slip declare`'s cover; WP-232) also includes every keyed unnamed
    // unit of a block or stayer run the image keeps in place.
    let mut entries_map: BTreeMap<Digest, Vec<StayReason>> = BTreeMap::new();
    let mut kept_set: BTreeSet<Digest> = BTreeSet::new();
    let mut local_kept_set: BTreeSet<LocalResident> = BTreeSet::new();
    for (key, reasons) in &stay_set {
        let reasons_list: Vec<StayReason> = reasons.iter().copied().collect();
        // `09` §4 (SF1): `kept` / `local_kept` exclude entities that are dependency in every
        // observer that declares them, regardless of any other stay reasons.
        let local_pair = scoped_to_local.get(key);
        let entity_info =
            entities.get(key).or_else(|| local_pair.and_then(|lp| local_entities.get(lp)));
        let dep_in_every_observer =
            entity_info.is_some_and(|info| info.ever_dependency && !info.ever_owned);
        // N2: the `held_in_rebuilt_opening` bypass of WA3 is for real namespace-scope
        // units (`info.ever_unit`, `is_held_rebuilt_unit`).
        let held_in_rebuilt_opening = is_held_rebuilt_unit(key);
        if unplaced.contains(key) {
            // WP-992: listed. The kept export names only what a members fact holds.
        } else if !dep_in_every_observer {
            // WA3: an owned stay-set key that no `MembersFact` records as a unit is a
            // fail-closed error (`unit_unknown`), never a silent move. Units held by S1g
            // in an unedited `--rebuilt` root opening have no owned `MembersFact` row
            // (rebuilt files are not in `MembersFact`), and MUST still be exported into
            // `kept` / `local_kept` so `slip verify` treats them as kept stayers and
            // guard RB stays quiet.
            let unknown =
                !all_member_units.contains(key) && !units_known(key) && !held_in_rebuilt_opening;
            if unknown && options.list_plan_gaps {
                unplaced.insert(*key);
                entries_map.insert(*key, reasons_list);
                continue;
            }
            if unknown {
                return Err(FoldError::UnitUnknown {
                    key: *key,
                    name: entity_info.map(|info| info.name.clone()),
                });
            }
            // Design 254r §3.2 (class C): the claimant decides nothing about a key. Every
            // owned stayer is exported, a rebuilt root's as an owned block's; what a
            // non-unit key means is `cover()`'s answer and verify's (verify §9.2).
            if let Some((raw_key, file)) = local_pair {
                local_kept_set.insert(LocalResident { key: *raw_key, file: file.clone() });
            } else {
                kept_set.insert(*key);
            }
        }
        entries_map.insert(*key, reasons_list);
    }
    // MF-F1 (FR6), the mirror of WA3: an owned mover that no `MembersFact` records as a
    // unit (in an opening or in `outside`) would be requalified at its uses with nothing
    // moving its text (a root opening written by included headers). Fail closed. SF-G2
    // (FR7): every kind is checked; an entry the ownership fact marks as no unit of its own
    // (a member specialisation `template <> void S<int>::f<int>()`, whose unit is its
    // class) is not. The extract's completeness check is the first line (`spec/migrate.md`
    // §2.2, kind 3); this is the second.
    let checked = |info: &EntityInfo| info.ever_owned && info.ever_unit;
    // WP-295 (D-C): the owned units under `--from`, split by the stay set, for the pin
    // budget and the convergence history (`m4.fold.movers`, `m4.fold.stayers`).
    // WP-397: the movers themselves, for the run summary's sides and policy report.
    let (mut mover_units, mut stayer_units) = (BTreeSet::new(), BTreeSet::new());
    for (key, info) in &entities {
        if !checked(info) {
            continue;
        }
        if stay_set.contains_key(key) {
            stayer_units.insert(*key);
        } else if all_member_units.contains(key) {
            mover_units.insert(*key);
        } else {
            return Err(FoldError::MoverUnknown { key: *key, name: Some(info.name.clone()) });
        }
    }
    for ((raw_key, file), info) in &local_entities {
        if !checked(info) {
            continue;
        }
        let scoped = local_unit_key(raw_key, file);
        if stay_set.contains_key(&scoped) {
            stayer_units.insert(scoped);
        } else if all_member_units.contains(&scoped) {
            mover_units.insert(scoped);
        } else {
            return Err(FoldError::MoverUnknown { key: scoped, name: Some(info.name.clone()) });
        }
    }
    let (movers, stayers) = (mover_units.len() as u64, stayer_units.len() as u64);
    // The seed of WP-992 has its own arm, so what else keeps such a unit shows.
    let unplaced = unplaced.into_iter().map(|key| {
        let local = scoped_to_local.get(&key);
        let info = entities.get(&key).or_else(|| local.and_then(|at| local_entities.get(at)));
        let seeded =
            prov.get(&(key, StayReason::S6Pin)).is_some_and(|prov| prov.arm == "unit_unknown");
        let stays = !seeded
            || unknown_in_rows.contains(&key)
            || stay_set.get(&key).is_some_and(|reasons| reasons.len() > 1);
        (key, (info.map(|info| info.name.clone()), stays))
    });
    let plan_gaps = plan_gaps::of_units(unplaced.collect(), blob_counts.keys().copied(), blobs)?;

    let residents_part = ResidentsPart {
        existing: residents.keys().copied().collect(),
        existing_local: local_residents
            .keys()
            .map(|(key, file)| LocalResident { key: *key, file: file.clone() })
            .collect(),
    };

    let pins_part = PinsPart { pins: pins_sorted };

    let mut parts_bytes: BTreeMap<Digest, Vec<u8>> = BTreeMap::new();

    let res_bytes = residents_part.to_bytes();
    let res_digest = content_digest(&res_bytes);
    parts_bytes.insert(res_digest, res_bytes);

    let pins_bytes = pins_part.to_bytes();
    let pins_digest = content_digest(&pins_bytes);
    parts_bytes.insert(pins_digest, pins_bytes);

    // Per-file parts: nested block dispositions (B1) + mandatory-file-bytes M3 runs (SF3)
    // + pluggable extensions. Collected into `pending_files` first so Pass 5b can detect
    // cross-block / cross-file content-key collisions (WP-232 FR1 R3) before finalising
    // `FileBasisPart`s and `StaySetPart`.
    let mut file_parts: BTreeMap<Vec<u8>, FileBasisPart> = BTreeMap::new();
    let mut file_refs: Vec<BasisFilePartRef> = Vec::new();
    let mut pending_files: Vec<PendingFile<'_>> = Vec::with_capacity(touched_files.len());
    let ctx = FoldContext {
        rule: &options.rule,
        policy: &options.policy,
        stay_set: &stay_set,
        entities: &entities,
        local_entities: &local_entities,
        residents: &residents,
        local_residents: &local_residents,
    };

    let mut unkeyed_blocks: u64 = 0;
    let mut unaccounted_blocks: u64 = 0;
    let mut opaque_blocks: u64 = 0;
    let mut macro_name_blocks: u64 = 0;
    let mut stay_not_honoured_roots: u64 = 0;
    let mut hf_uncovered_stayers = 0;
    let mut hf_uncovered_macro_stayers = 0;
    let mut hf_span_roots = 0;
    let mut mixed_roots: u64 = 0;
    let macro_openings = macro_opening_facts.decide(
        &file_readings,
        |file, offset| {
            let blocks = blocks_by_file.get(file)?;
            let root = blocks.get(&offset)?;
            if !root
                .views
                .iter()
                .any(|(path, included)| path.starts_with(&options.rule.from) && !included)
            {
                return None;
            }
            Some(
                blocks
                    .range(offset..root.close_offset)
                    .filter(|&(&open, block)| {
                        open == offset
                            || (root.body_lo <= open && block.close_offset <= root.body_hi)
                    })
                    .all(|(_, block)| {
                        block.unkeyed.is_empty()
                            && block
                                .members
                                .iter()
                                .all(|member| !stay_set.contains_key(&member.key))
                    }),
            )
        },
        |file| incomplete_observers.is_empty() && !unvouched.contains(file),
    );
    for file in &touched_files {
        let mut pending_openings: Vec<PendingOpening<'_>> = Vec::new();
        let mut root_movers: Vec<RootMoverSet> = Vec::new();
        let mut macro_cuts = Vec::new();
        if let Some(blocks) = blocks_by_file.get(file) {
            // MF2: an opening that no observer sees under `--from` (every view is a
            // context-dependent view outside it) is not a block of the migration.
            let ordered: Vec<(u64, &BlockAcc)> = blocks
                .iter()
                .filter(|(_, a)| a.views.iter().any(|(p, _)| p.starts_with(&options.rule.from)))
                .map(|(&o, a)| (o, a))
                .collect();
            let n = ordered.len();

            // Partition each opening's direct members into stayers and movers.
            let mut direct_stayers: Vec<Vec<&MemberUnit>> = Vec::with_capacity(n);
            let mut direct_movers: Vec<Vec<&MemberUnit>> = Vec::with_capacity(n);
            for &(_, acc) in &ordered {
                let mut st = Vec::new();
                let mut mv = Vec::new();
                for m in &acc.members {
                    if stay_set.contains_key(&m.key) {
                        st.push(m);
                    } else {
                        mv.push(m);
                    }
                }
                direct_stayers.push(st);
                direct_movers.push(mv);
            }

            // B1: count stayers and movers across nested openings in the same file by offset
            // containment (`parent.body_lo <= child.open_offset && child.close_offset <= parent.body_hi`).
            let mut total_stayers = vec![0usize; n];
            let mut total_movers = vec![0usize; n];
            let mut subtree_movers: Vec<BTreeSet<Digest>> = vec![BTreeSet::new(); n];
            let mut nested_spans: Vec<Vec<(u64, u64)>> = vec![Vec::new(); n];
            let mut enclosing: Vec<Option<usize>> = vec![None; n];

            for i in 0..n {
                let (oi, ai) = ordered[i];
                total_stayers[i] = direct_stayers[i].len();
                total_movers[i] = direct_movers[i].len();
                subtree_movers[i].extend(direct_movers[i].iter().map(|m| m.key));
                for j in (i + 1)..n {
                    let (oj, aj) = ordered[j];
                    if oj >= ai.body_hi {
                        break;
                    }
                    if ai.body_lo <= oj && aj.close_offset <= ai.body_hi {
                        total_stayers[i] += direct_stayers[j].len();
                        total_movers[i] += direct_movers[j].len();
                        subtree_movers[i].extend(direct_movers[j].iter().map(|m| m.key));
                        nested_spans[i].push((oj, aj.close_offset));
                        // Since `ordered` is ascending by `open_offset`, later `i` is a tighter
                        // enclosing opening for `j`.
                        enclosing[j] = Some(i);
                    }
                }
                let _ = oi;
            }

            // Compute base dispositions, then propagate Mixed down to nested openings that hold
            // stayers (so their direct stayers are wrapped at the innermost level up to the root).
            // D-skip (design 195-Ka §2.3, 195r §2.2; WP-252): from parsed members only. A
            // skipped group no reading read decides nothing: it goes where the bytes around
            // it go (an all-stayer block is kept, skipped group or not), and the survey
            // reports it `uncovered`.
            let mut dispositions: Vec<BlockDisposition> = Vec::with_capacity(n);
            for i in 0..n {
                let mut disp = if total_stayers[i] == 0 {
                    BlockDisposition::AllMovers
                } else if total_movers[i] == 0 {
                    BlockDisposition::AllStayers
                } else {
                    BlockDisposition::Mixed
                };
                if let Some(parent) = enclosing[i]
                    && dispositions[parent] == BlockDisposition::Mixed
                    && total_stayers[i] > 0
                {
                    disp = BlockDisposition::Mixed;
                }
                dispositions.push(disp);
            }

            // MF-A: find each opening's root opening in this file.
            let root_of: Vec<usize> = (0..n)
                .map(|i| {
                    let mut r = i;
                    while let Some(p) = enclosing[r] {
                        r = p;
                    }
                    r
                })
                .collect();

            // MF-E1 (FR5): one text read two ways through the nesting of openings. A nested
            // or inline opening present in one reading and not in another (`#ifdef`, or a
            // macro written as `namespace v2 {` or as nothing) makes one member text a direct
            // member of different blocks in different readings: a wrap written for one
            // reading lands inside, or outside, an opening of the other.
            let mut nesting_split = nesting_split_roots(
                &ordered,
                &enclosing,
                &root_of,
                &total_stayers,
                &|k: &Digest| stay_set.contains_key(k),
            );
            // MF-F1 (FR6): an opening that holds, or sits inside, a namespace whose text
            // is in no one file (`foreign_opening`) flags its root: the fold does not see
            // that namespace's braces, so no wrap is written in the root's subtree and the
            // root is kept whole once its movers are pinned. SF-F1: an opening whose
            // bounds differ by reading flags its root when the root's subtree holds a
            // stayer (with none, no wrap is written).
            for i in 0..n {
                let acc = ordered[i].1;
                let r = root_of[i];
                if acc.barriers.iter().any(|b| b.kind == BarrierKind::ForeignOpening)
                    || (acc.bounds_conflict && total_stayers[r] > 0)
                {
                    nesting_split[r] = true;
                }
            }

            // Rule M keeps the macro header. The first file-text mover starts
            // the moved segment. The map asks Kiln to certify this cut and any
            // later wrap edges in each reading.
            let mut first_mover = vec![None; n];
            for i in 0..n {
                let root = root_of[i];
                for member in &direct_movers[i] {
                    let first = &mut first_mover[root];
                    *first = Some(first.map_or(member.lo, |offset: u64| offset.min(member.lo)));
                }
            }
            let macro_cut: Vec<Option<u64>> = ordered
                .iter()
                .enumerate()
                .map(|(i, &(open, acc))| {
                    if root_of[i] != i
                        || physical.as_ref().is_some_and(|table| table.bodies.writes(file, open))
                        || options.wraps != Wraps::Wired
                        || options.rule.from.len() != 1
                        || options.rule.to.len() != 1
                        || !matches!(
                            macro_openings.cause(file, open),
                            "wrap_projection" | "rename_projection"
                        )
                    {
                        return None;
                    }
                    first_mover[i].filter(|&at| open < at && at < acc.body_hi)
                })
                .collect();
            // W1 / W2 / N2 / N3 / WA2 / MF-A: compute block-level and member-level refusals
            // across all openings in this file first so a nested block's `macro_body` refusal
            // attaches to its root opening with the root's subtree movers and suppresses wraps
            // along the ancestor chain.
            let mut refusal_maps: Vec<BTreeMap<(u64, u64, BlockRefusalKind), BTreeSet<Digest>>> =
                vec![BTreeMap::new(); n];
            let mut refused_spans_all: Vec<BTreeSet<(u64, u64)>> = vec![BTreeSet::new(); n];
            let mut block_refused: Vec<bool> = vec![false; n];

            for i in 0..n {
                let (open_offset, acc) = ordered[i];
                let disposition = dispositions[i];

                let include_spans: BTreeSet<(u64, u64)> = acc
                    .barriers
                    .iter()
                    .filter(|b| b.kind == BarrierKind::Include && b.lo < b.hi)
                    .map(|b| (b.lo, b.hi))
                    .collect();
                let macro_spans: BTreeSet<(u64, u64)> = acc
                    .barriers
                    .iter()
                    .filter(|b| b.kind == BarrierKind::MacroExpansion && b.lo < b.hi)
                    .map(|b| (b.lo, b.hi))
                    .collect();

                if !include_spans.is_empty() || !macro_spans.is_empty() {
                    let mut stayer_spans: BTreeSet<(u64, u64)> = BTreeSet::new();
                    for s in &direct_stayers[i] {
                        stayer_spans.insert((s.lo, s.hi));
                    }
                    let mut movers_by_span: BTreeMap<(u64, u64), BTreeSet<Digest>> =
                        BTreeMap::new();
                    for mv in &direct_movers[i] {
                        movers_by_span.entry((mv.lo, mv.hi)).or_default().insert(mv.key);
                    }
                    // W1: mixed `#include` at member level -> `refuse(include_split)`.
                    for &(lo, hi) in &include_spans {
                        if stayer_spans.contains(&(lo, hi))
                            && let Some(mvs) = movers_by_span.get(&(lo, hi))
                        {
                            refusal_maps[i]
                                .entry((lo, hi, BlockRefusalKind::IncludeSplit))
                                .or_default()
                                .extend(mvs.iter().copied());
                            refused_spans_all[i].insert((lo, hi));
                        }
                    }
                    // W2: mixed macro invocation at member level -> `refuse(macro_body)`.
                    for &(lo, hi) in &macro_spans {
                        if stayer_spans.contains(&(lo, hi))
                            && let Some(mvs) = movers_by_span.get(&(lo, hi))
                        {
                            notes.push(format!(
                                "member {}@{lo}..{hi}: refuse(macro_body): one invocation contains a mover and a stayer (cause mixed_member_invocation)",
                                String::from_utf8_lossy(file)
                            ));
                            refusal_maps[i]
                                .entry((lo, hi, BlockRefusalKind::MacroBody))
                                .or_default()
                                .extend(mvs.iter().copied());
                            refused_spans_all[i].insert((lo, hi));
                        }
                    }
                }

                // MF1 (FR4): one member text read as a stayer and as a mover (several
                // inclusions of one header in one TU, or several observers) that no
                // `#include` or macro barrier explains: no wrap can split one text, so
                // `refuse(include_split)` pinning the movers at that span.
                {
                    let stayer_spans: BTreeSet<(u64, u64)> =
                        direct_stayers[i].iter().map(|s| (s.lo, s.hi)).collect();
                    for mv in &direct_movers[i] {
                        let sp = (mv.lo, mv.hi);
                        if stayer_spans.contains(&sp)
                            && !include_spans.contains(&sp)
                            && !macro_spans.contains(&sp)
                        {
                            refusal_maps[i]
                                .entry((mv.lo, mv.hi, BlockRefusalKind::IncludeSplit))
                                .or_default()
                                .insert(mv.key);
                            refused_spans_all[i].insert(sp);
                        }
                    }
                }

                // N2: an owned included file's Mixed block whose root opening is in the
                // includer must refuse `include_split`, pinning the block's subtree movers
                // across every view. (WA2's "the views disagree" moved onto the reading
                // guard below, WP-193 K3: agreement is read from the role rows only.)
                let any_included_root = acc.views.iter().any(|(_, inc)| *inc);
                if any_included_root && disposition == BlockDisposition::Mixed {
                    refusal_maps[i]
                        .entry((open_offset, acc.close_offset, BlockRefusalKind::IncludeSplit))
                        .or_default()
                        .extend(subtree_movers[i].iter().copied());
                    block_refused[i] = true;
                }

                // N3 & MF-A: macro-written braces (`body_lo == open_offset` or
                // `body_hi == close_offset`) on a Mixed block or a root AllMovers block must
                // refuse `macro_body`, recorded on the root opening and pinning the root's
                // subtree movers so the whole block stays intact (`09` §5.3). WP-193 K3
                // An owned macro header can keep its spelling through a checked
                // file cut. Without such a cut these braces pin the root's movers.
                if macro_cut[root_of[i]].is_none()
                    && !physical
                        .as_ref()
                        .is_some_and(|table| table.bodies.writes(file, ordered[root_of[i]].0))
                    && (acc.body_lo == open_offset || acc.body_hi == acc.close_offset)
                    && (disposition == BlockDisposition::Mixed
                        || (disposition == BlockDisposition::AllMovers && enclosing[i].is_none()))
                {
                    let root = root_of[i];
                    let (root_open, root_acc) = ordered[root];
                    let cause = macro_openings.cause(file, root_open);
                    notes.push(format!(
                        "block {}@{root_open}..{}: refuse(macro_body): macro-written braces (cause kiln/token-uses:{cause})",
                        String::from_utf8_lossy(file), root_acc.close_offset
                    ));
                    refusal_maps[root]
                        .entry((root_open, root_acc.close_offset, BlockRefusalKind::MacroBody))
                        .or_default()
                        .extend(subtree_movers[root].iter().copied());
                    let mut cur = Some(i);
                    while let Some(idx) = cur {
                        block_refused[idx] = true;
                        cur = enclosing[idx];
                    }
                }
            }

            // MF-E1: refuse `include_split` at the root with the root's subtree movers and
            // write no wrap anywhere in the root's subtree.
            for r in 0..n {
                if nesting_split[r] && root_of[r] == r {
                    let (root_open, root_acc) = ordered[r];
                    refusal_maps[r]
                        .entry((root_open, root_acc.close_offset, BlockRefusalKind::IncludeSplit))
                        .or_default()
                        .extend(subtree_movers[r].iter().copied());
                    for b in 0..n {
                        if root_of[b] == r {
                            block_refused[b] = true;
                        }
                    }
                }
            }

            // WP-193 K2/K3, the reading guard (WA-K1, WA-K3; `spec/migrate.md` §4.3):
            // every reading of the file must account for each block the map may write
            // inside, by skipping its extent (S) or by recording, at its offset, the same
            // complete role list as every other reading that lexes it (A′, design revisit
            // §3.2): the same components, absolute paths, name ranges, spelled bits and
            // flags, each row written with the block row. A reading that lexes the extent
            // and records nothing there, or another role, or an incomplete one, is not
            // shown to read the bytes as this block: `refuse(include_split)` on the root
            // opening, pinning the root's subtree movers (the empty-pin rule below keeps
            // a root with none whole). An opaque reading (an import, an `#embed`, a
            // record with a gap) refuses the same way, with cause
            // `kiln/per-inclusion-reading`. When the lists agree but the row of `--from`
            // has no name spelled in the file (a macro writes it, in every reading), the
            // edit would be to a macro body token: `refuse(macro_body)`, cause
            // `kiln/token-uses` (I-b).
            let readings = file_readings.get(file).map_or(&[][..], Vec::as_slice);
            let short = |d: &Digest| d.to_string().chars().take(12).collect::<String>();
            let reader = |b: u32| reading_observer.get(&b).map_or_else(String::new, short);
            for i in 0..n {
                if dispositions[i] == BlockDisposition::AllStayers {
                    continue;
                }
                let (open_offset, acc) = ordered[i];
                let (lo, hi) = (open_offset, acc.close_offset);
                let mut opaque: Option<String> = None;
                let mut first: Option<(String, Vec<RoleKey<'_>>)> = None;
                let mut fault: Option<String> = None;
                for (rf, b) in readings {
                    for (k, r) in rf.instances.iter().enumerate() {
                        let who = format!("reading {k} of observer {}", reader(*b));
                        if r.opaque {
                            opaque.get_or_insert(who);
                            continue;
                        }
                        if !r.lexes(lo, hi) {
                            continue;
                        }
                        let list: Vec<RoleKey<'_>> =
                            r.roles_at(lo).iter().map(|x| RoleKey::of(rf, x)).collect();
                        if fault.is_some() {
                            continue;
                        }
                        if list.is_empty() {
                            fault = Some(format!(
                                "{who} lexes the opening's text and records no opening there"
                            ));
                        } else if let Some(gap) = list.iter().find_map(|x| x.complete) {
                            fault = Some(format!(
                                "{who} records the opening with an incomplete role ({})",
                                gap.name()
                            ));
                        } else if let Some((w0, l0)) = &first {
                            if *l0 != list {
                                fault = Some(format!(
                                    "{who} and {w0} record different roles there ({})",
                                    role_diff(l0, &list)
                                ));
                            }
                        } else {
                            first = Some((who, list));
                        }
                    }
                }
                let at = format!("block {}@{lo}..{hi}", String::from_utf8_lossy(file));
                let unspelled = fault.is_none()
                    && opaque.is_none()
                    && first.as_ref().is_some_and(|(_, l)| {
                        l.iter().any(|x| x.path == options.rule.from.as_slice() && !x.spelled)
                    });
                let kind = if unspelled
                    && macro_cut[root_of[i]].is_none()
                    && !physical
                        .as_ref()
                        .is_some_and(|table| table.bodies.writes(file, ordered[root_of[i]].0))
                {
                    BlockRefusalKind::MacroBody
                } else if opaque.is_some() || fault.is_some() {
                    BlockRefusalKind::IncludeSplit
                } else {
                    continue;
                };
                let r = root_of[i];
                let (root_open, root_acc) = ordered[r];
                refusal_maps[r]
                    .entry((root_open, root_acc.close_offset, kind))
                    .or_default()
                    .extend(subtree_movers[r].iter().copied());
                for b in 0..n {
                    if root_of[b] == r {
                        block_refused[b] = true;
                    }
                }
                let rec = first.map_or_else(|| "no reading".to_owned(), |(w, _)| w);
                if let Some(who) = opaque {
                    opaque_blocks += 1;
                    notes.push(format!(
                        "{at}: refuse(include_split): {who} is not recorded (cause \
                         kiln/per-inclusion-reading); {rec} records the opening"
                    ));
                } else if let Some(why) = fault {
                    unaccounted_blocks += 1;
                    notes.push(format!("{at}: refuse(include_split): {why}; {rec} records it"));
                } else {
                    macro_name_blocks += 1;
                    notes.push(format!(
                        "{at}: refuse(macro_body): the name of `{}` is not spelled in the file \
                         in any reading (cause kiln/token-uses:{})",
                        MigrateRule::format_path(&options.rule.from),
                        macro_openings.cause(file, open_offset)
                    ));
                }
            }

            // WP-193 FR3 (WC1): an opening the plan rewrites, at which some observer has
            // an object-like macro named like a component of `--to`, refuses the rule.
            // WC3: one that cannot take a multi-component `--to` tail (`inline`, an
            // attribute) refuses `nested_opening` with its subtree's movers across every
            // observer, as `macro_body` does, so an observer with no local mover there
            // still writes the refusal (`09` §5.3); with no mover anywhere, the empty-pin
            // rule below keeps the root whole.
            for i in 0..n {
                let (open_offset, acc) = ordered[i];
                if dispositions[i] == BlockDisposition::AllStayers {
                    continue;
                }
                let Some(&(forbids_tail, macro_depth)) =
                    dest_openings.get(&(file.clone(), acc.close_offset))
                else {
                    continue;
                };
                if macro_depth > 0 {
                    let component =
                        String::from_utf8_lossy(&options.rule.to[(macro_depth - 1) as usize])
                            .into_owned();
                    return Err(FoldError::ToIsMacro {
                        component,
                        file: file.clone(),
                        offset: open_offset,
                    });
                }
                if forbids_tail {
                    refusal_maps[i]
                        .entry((open_offset, acc.close_offset, BlockRefusalKind::NestedOpening))
                        .or_default()
                        .extend(subtree_movers[i].iter().copied());
                    for b in 0..n {
                        if root_of[b] == root_of[i] {
                            block_refused[b] = true;
                        }
                    }
                }
            }

            // WP-193 FR4 (WD1): some observer declares the last component of a prefix of
            // `--to` where the new namespace would also be found, or which it would hide
            // (`to_ambiguous`). Any rename of the root declares the new name, so every
            // opening of `--from` that would be renamed refuses, with its subtree's movers
            // across every observer; with none, the empty-pin rule below keeps it whole.
            // WP-471: the existing opening edit is a proposal in the
            // ladder driver. Judge its effect on the actual readers.
            if dest_ambiguous.is_some() && !options.physical_only {
                for i in 0..n {
                    let (open_offset, acc) = ordered[i];
                    if dispositions[i] == BlockDisposition::AllStayers
                        || !acc.views.iter().any(|(p, _)| *p == options.rule.from)
                    {
                        continue;
                    }
                    refusal_maps[i]
                        .entry((open_offset, acc.close_offset, BlockRefusalKind::ToAmbiguous))
                        .or_default()
                        .extend(subtree_movers[i].iter().copied());
                    for b in 0..n {
                        if root_of[b] == root_of[i] {
                            block_refused[b] = true;
                        }
                    }
                }
            }

            // MF-E1 / SF-E1: a refusal must pin something or it never converges. A
            // block-level refusal whose pin set is empty (the block holds no mover: it is
            // `Mixed` for a skipped group or for its enclosing `Mixed` opening, or it is
            // empty) cannot be met by pinning:
            // - when the root's subtree holds movers, the refusal is recorded at the root
            //   with them, so the root is kept whole once they are pinned (`09` §5.3);
            // - otherwise the root and every block inside it are kept as they are
            //   (`AllStayers`, skipped groups or not): nothing in their text changes, so a
            //   disagreement of views or of nesting cannot break them.
            let mut keep_whole = vec![false; n];
            for i in 0..n {
                let (open_offset, acc) = ordered[i];
                let empty: Vec<(u64, u64, BlockRefusalKind)> = refusal_maps[i]
                    .iter()
                    .filter(|((lo, hi, _), pins)| {
                        *lo == open_offset && *hi == acc.close_offset && pins.is_empty()
                    })
                    .map(|(k, _)| *k)
                    .collect();
                for key in empty {
                    refusal_maps[i].remove(&key);
                    let r = root_of[i];
                    if subtree_movers[r].is_empty() {
                        keep_whole[r] = true;
                        continue;
                    }
                    let (root_open, root_acc) = ordered[r];
                    refusal_maps[r]
                        .entry((root_open, root_acc.close_offset, key.2))
                        .or_default()
                        .extend(subtree_movers[r].iter().copied());
                    let mut cur = Some(i);
                    while let Some(idx) = cur {
                        block_refused[idx] = true;
                        cur = enclosing[idx];
                    }
                }
            }
            // WP-175 FR10: a unit under `--from` with no unit key (`unkeyed`) moves with its
            // block's text, and nothing can requalify or track its uses: its block, and so
            // its root (a wrap reopens the old name only around stayers, and a renamed
            // ancestor renames it), keeps its name. `refuse(unkeyed_unit)` at the root pins
            // the root's subtree movers, which then stay by the pinned-block rules; with no
            // mover the root is kept whole. The cost is that root block, not the extract.
            let mut unkeyed_roots: BTreeMap<usize, Vec<&UnkeyedUnit>> = BTreeMap::new();
            for i in 0..n {
                if !ordered[i].1.unkeyed.is_empty() {
                    unkeyed_roots
                        .entry(root_of[i])
                        .or_default()
                        .extend(ordered[i].1.unkeyed.iter());
                }
            }
            for (&r, held) in &unkeyed_roots {
                let (root_open, root_acc) = ordered[r];
                if subtree_movers[r].is_empty() {
                    keep_whole[r] = true;
                } else {
                    refusal_maps[r]
                        .entry((root_open, root_acc.close_offset, BlockRefusalKind::UnkeyedUnit))
                        .or_default()
                        .extend(subtree_movers[r].iter().copied());
                    for b in 0..n {
                        if root_of[b] == r {
                            block_refused[b] = true;
                        }
                    }
                }
                unkeyed_blocks += 1;
                for u in held {
                    notes.push(format!(
                        "block {}@{}..{}: refuse(unkeyed_unit): `{}` at {}..{} has no unit key \
                         ({}); the block keeps its name",
                        String::from_utf8_lossy(file),
                        root_open,
                        root_acc.close_offset,
                        u.name,
                        u.lo,
                        u.hi,
                        u.cause
                    ));
                }
            }
            for i in 0..n {
                if keep_whole[root_of[i]] {
                    dispositions[i] = BlockDisposition::AllStayers;
                    block_refused[i] = true;
                }
            }

            // The stayer runs a `Wired` plan would wrap (design 194r §2.3): decided from the
            // basis' member rows only, never from file bytes. Under `Unwired` no run is
            // written, so none is computed: rule H-F below refuses every root that would
            // need one.
            let mut runs_all: Vec<Vec<StayerRun>> = vec![Vec::new(); n];
            let mut enclosing_holds: Vec<EnclosingHolds> =
                (0..n).map(|_| EnclosingHolds::default()).collect();
            if options.wraps == Wraps::Wired {
                for i in 0..n {
                    if dispositions[i] != BlockDisposition::Mixed || block_refused[i] {
                        continue;
                    }
                    let acc = ordered[i].1;
                    let stayer_runs = compute_stayer_runs(
                        &direct_stayers[i],
                        &direct_movers[i],
                        acc,
                        &refused_spans_all[i],
                        &nested_spans[i],
                    );
                    let (runs, holds) = enclose_stayers(
                        &direct_stayers[i],
                        &direct_movers[i],
                        acc,
                        &refused_spans_all[i],
                        &nested_spans[i],
                        stayer_runs,
                    );
                    runs_all[i] = runs;
                    enclosing_holds[i] = holds;
                }
            }

            // Rule H-F (design 195-Ka §2.2, `spec/migrate.md` §4.4; WP-252), after every
            // other root refusal: a root opening the plan would rename (`AllMovers` or
            // `Mixed`: not kept) must leave every stayer of its subtree in place. A direct
            // stayer of any opening `b` of the subtree (the members fact merged over every
            // observer and reading) is covered only when wraps are wired, `b` is not
            // refused, and a run of `b` itself holds its extent. One that is not refuses
            // the root `stay_not_honoured` at its extent, pinning its subtree movers across
            // every view (never empty: after D-skip a root with a stayer and no mover is
            // `AllStayers`), and no block of the subtree keeps a run. It is recorded beside
            // any other refusal of the root: a site refused for two reasons says both.
            // Every stayer of a root that is not kept thus gets a run or a refusal.
            let mut subtrees: Vec<Vec<usize>> = vec![Vec::new(); n];
            for b in 0..n {
                subtrees[root_of[b]].push(b);
            }
            for (r, subtree) in subtrees.iter().enumerate() {
                if root_of[r] != r || dispositions[r] == BlockDisposition::AllStayers {
                    continue;
                }
                let mut uncovered = false;
                for &b in subtree {
                    for m in &direct_stayers[b] {
                        let runs = &runs_all[b];
                        let spans = &enclosing_holds[b].spans;
                        let covered = options.wraps == Wraps::Wired
                            && !block_refused[b]
                            && (runs
                                .get(runs.partition_point(|r| r.hi < m.hi))
                                .is_some_and(|r| r.lo <= m.lo)
                                || spans
                                    .get(spans.partition_point(|&(_, hi)| hi < m.hi))
                                    .is_some_and(|&(lo, _)| lo <= m.lo));
                        if !covered {
                            uncovered = true;
                            hf_uncovered_stayers += 1;
                            if ordered[b].1.barriers.contains(&MemberBarrier {
                                lo: m.lo,
                                hi: m.hi,
                                kind: BarrierKind::MacroExpansion,
                            }) {
                                hf_uncovered_macro_stayers += 1;
                            }
                        }
                    }
                }
                let local_pins: BTreeSet<_> =
                    subtree.iter().flat_map(|&b| enclosing_holds[b].pins.iter().copied()).collect();
                if !uncovered && local_pins.is_empty() {
                    continue;
                }
                if subtree_movers[r].is_empty() {
                    // Unreachable after D-skip (a stayer and no mover is `AllStayers`), kept
                    // as the empty-pin rule's answer: nothing in the root's text changes.
                    for &b in subtree {
                        dispositions[b] = BlockDisposition::AllStayers;
                        block_refused[b] = true;
                        runs_all[b].clear();
                    }
                    continue;
                }
                let (root_open, root_acc) = ordered[r];
                refusal_maps[r]
                    .entry((root_open, root_acc.close_offset, BlockRefusalKind::StayNotHonoured))
                    .or_default()
                    .extend(
                        if uncovered { &subtree_movers[r] } else { &local_pins }.iter().copied(),
                    );
                for &b in subtree {
                    block_refused[b] = true;
                    runs_all[b].clear();
                }
                stay_not_honoured_roots += 1;
                hf_span_roots += u64::from(!uncovered);
            }
            // WP-932: an opening whose every row is in one run moves nothing, so the cuts
            // go around it and the moved side does not reopen it empty.
            release_whole_openings(
                &ordered,
                &enclosing,
                &direct_movers,
                &nested_spans,
                &mut runs_all,
            );
            mixed_roots += (0..n)
                .filter(|&r| root_of[r] == r && dispositions[r] == BlockDisposition::Mixed)
                .count() as u64;

            // Kind 41 (design 194r §2.6): the pin set of the one wrap refusal, per root
            // whose subtree keeps a run: the root's subtree movers, and the openings of
            // the subtree that hold runs. A function of the basis and the root only, so
            // every observer refuses a root with the same pins.
            for (r, subtree) in subtrees.iter().enumerate() {
                if root_of[r] != r {
                    continue;
                }
                let blocks: Vec<u64> = subtree
                    .iter()
                    .filter(|&&b| !runs_all[b].is_empty())
                    .map(|&b| ordered[b].0)
                    .collect();
                let first_cut = macro_cut[r]
                    .filter(|_| !block_refused[r] && !subtree_movers[r].is_empty())
                    .map(|at| first_cut_around(at, r, &ordered, &enclosing, &nested_spans));
                // The census needs *every* declaration, including a root
                // where no reader will propose a write. A nested namespace
                // moves with the outer component selected by the rule.
                if let Some(table) = &mut physical
                    && !subtree_movers[r].is_empty()
                {
                    let (open, acc) = ordered[r];
                    let sites = if let Some(at) = first_cut {
                        BTreeSet::from([(at, at)])
                    } else {
                        let mut names = BTreeSet::new();
                        for (rf, _) in readings {
                            for reading in &rf.instances {
                                for role in reading.roles_at(open) {
                                    if rf.path_of(role) == options.rule.from
                                        && let Some(name) = role.name
                                    {
                                        names.insert(name);
                                    }
                                }
                            }
                        }
                        names
                    };
                    table.roots.entry(file.clone()).or_default().push(DeclarationRoot {
                        open,
                        end: acc.close_offset,
                        sites,
                        units: subtree_movers[r].clone(),
                    });
                }
                if blocks.is_empty() && first_cut.is_none() {
                    continue;
                }
                let mut blocks = blocks;
                blocks.sort_unstable();
                let root = RootMoverSet {
                    open_offset: ordered[r].0,
                    movers: subtree_movers[r].iter().copied().collect(),
                    blocks,
                };
                if let Some(first_mover) = first_cut {
                    macro_cuts.push(MacroRootCut { first_mover, root });
                } else {
                    root_movers.push(root);
                }
            }

            for (i, runs) in runs_all.into_iter().enumerate() {
                let (open_offset, acc) = ordered[i];
                pending_openings.push(PendingOpening {
                    open_offset,
                    acc,
                    root: root_of[i],
                    disposition: dispositions[i],
                    block_refused: block_refused[i],
                    runs,
                    refusal_map: std::mem::take(&mut refusal_maps[i]),
                });
            }
        }

        let mut ext_map: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
        // The built-in kind 41 row, before any pluggable rule's, so a rule that emits
        // kind 41 is a duplicate.
        if !root_movers.is_empty() {
            root_movers.sort_by_key(|r| r.open_offset);
            let row = RootMovers { roots: root_movers }.into_row();
            ext_map.insert(row.kind, row.payload);
        }
        if let Some(offsets) = physical.as_ref().and_then(|p| p.bodies.openings.get(file)) {
            use slip_model::migrate::body::{BODY_OPENINGS, encode_offsets};
            ext_map.insert(BODY_OPENINGS, encode_offsets(offsets));
        }
        if !macro_cuts.is_empty() {
            macro_cuts.sort_by_key(|cut| cut.root.open_offset);
            let row = MacroRootCuts(macro_cuts).into_row();
            ext_map.insert(BASIS_FILE_EXT_MACRO_ROOT_CUTS, row.payload);
        }
        for rule in &mut options.rules {
            let rows = rule
                .finish_file(file, &ctx)
                .map_err(|detail| FoldError::RuleError { rule: rule.name(), detail })?;
            for row in rows {
                if row.kind == 0 {
                    return Err(FoldError::RuleError {
                        rule: rule.name(),
                        detail: "extension row kind 0 is reserved".to_owned(),
                    });
                }
                if ext_map.insert(row.kind, row.payload).is_some() {
                    return Err(FoldError::RuleError {
                        rule: rule.name(),
                        detail: format!("duplicate extension row kind {}", row.kind),
                    });
                }
            }
        }
        let extensions: Vec<FactRow> =
            ext_map.into_iter().map(|(kind, payload)| FactRow { kind, payload }).collect();

        if !pending_openings.is_empty() || !extensions.is_empty() {
            pending_files.push(PendingFile { file, openings: pending_openings, extensions });
        }
    }

    // Pass 5b (WP-232, design 232r §5.5): content-key collisions across every file and
    // opening, decided from the extract's records only (no lookup, no name). In a round
    // with no block refusal, any collision fails the fold, so no colliding id reaches an
    // applied plan. WP-243 (check d N-1): a round with a block refusal applies nothing,
    // and its sides are provisional (for example, a unit in a refused span or a
    // `block_refused` opening reads as moving, although its refusal's pins keep it in
    // place next round; and a pin reaches other blocks through the stay fixed point), so
    // its collisions, read by the same logic, are only recorded
    // (`FoldOutput::provisional_collisions`, which the survey reports, review 243 SF-2):
    // the driver adds the pins and folds again, and the first round with no block refusal
    // is checked. A refusal the map writes (`inline_mismatch`) is no
    // block refusal, so such a round is still checked: it fails closed (review 243 SF-1).
    let collisions = unnamed_collisions(&pending_files);
    let provisional_collisions = if round_refuses(&pending_files) {
        collisions
    } else {
        if let Some(c) = collisions.into_iter().next() {
            return Err(c.into_error());
        }
        Vec::new()
    };

    // Pass 5c: export the staying unnamed units (to `kept` by key, or to `local_kept` by
    // `(key, scope_file)` when TU-local; design 232r §3.1), and build the `FileBasisPart`s.
    let mut macro_block_pins = BTreeMap::<_, BTreeSet<_>>::new();
    for pf in pending_files {
        let stays: Vec<Vec<bool>> = pf
            .openings
            .iter()
            .map(|op| op.acc.unnamed.iter().map(|u| unnamed_stays(&pf, op, u)).collect())
            .collect();
        let mut block_decisions: Vec<BlockDecision> = Vec::with_capacity(pf.openings.len());
        for (op, stays) in pf.openings.into_iter().zip(stays) {
            for (u, stays) in op.acc.unnamed.iter().zip(stays) {
                if !stays {
                    continue;
                }
                let id = u.unit_id(pf.file);
                entries_map.entry(id).or_insert_with(|| vec![StayReason::S7Primary]);
                prov.entry((id, StayReason::S7Primary)).or_insert_with(|| Prov {
                    at: Some((pf.file.clone(), u.lo)),
                    ..Prov::arm("unnamed_positional")
                });
                if let Some(scope) = u.scope_file(pf.file) {
                    local_kept_set.insert(LocalResident { key: u.key, file: scope.to_vec() });
                } else {
                    kept_set.insert(u.key);
                }
            }
            for (&(lo, _, kind), pins) in &op.refusal_map {
                if kind == BlockRefusalKind::MacroBody {
                    let cause = if lo == op.open_offset {
                        macro_openings.cause(pf.file, lo)
                    } else {
                        "mixed_member_invocation"
                    };
                    macro_block_pins.entry(cause).or_default().extend(pins.iter().copied());
                }
            }
            let refusals: Vec<BlockRefusal> = op
                .refusal_map
                .into_iter()
                .map(|((lo, hi, kind), pins)| BlockRefusal {
                    lo,
                    hi,
                    kind,
                    pins: pins.into_iter().collect(),
                })
                .collect();
            block_decisions.push(BlockDecision {
                open_offset: op.open_offset,
                body_lo: op.acc.body_lo,
                body_hi: op.acc.body_hi,
                close_offset: op.acc.close_offset,
                disposition: op.disposition,
                runs: op.runs,
                refusals,
            });
        }
        let part = FileBasisPart {
            file: pf.file.clone(),
            blocks: block_decisions,
            extensions: pf.extensions,
        };
        let bytes = part.to_bytes();
        let digest = content_digest(&bytes);
        parts_bytes.insert(digest, bytes);
        file_refs.push(BasisFilePartRef { file: pf.file.clone(), part: digest });
        file_parts.insert(pf.file.clone(), part);
    }

    let stay_part = StaySetPart {
        entries: entries_map.into_iter().map(|(key, reasons)| StayEntry { key, reasons }).collect(),
        kept: kept_set.into_iter().collect(),
        local_kept: local_kept_set.into_iter().collect(),
    };
    let stay_bytes = stay_part.to_bytes();
    let stay_digest = content_digest(&stay_bytes);
    parts_bytes.insert(stay_digest, stay_bytes);

    // Root-level basis extensions (SF4).
    let mut root_ext_map: BTreeMap<u64, Vec<u8>> = BTreeMap::new();
    // WP-193 FR2: the built-in destination row (kind 32), before any pluggable rule's,
    // so a rule that emits kind 32 is a duplicate.
    if !dest_prefixes.is_empty() {
        let ext = DestinationExtension {
            prefixes: dest_prefixes
                .iter()
                .map(|(&depth, &(inline, non_inline))| DestinationPrefix {
                    depth,
                    inline,
                    non_inline,
                })
                .collect(),
        };
        root_ext_map.insert(BASIS_EXT_DESTINATION, ext.to_bytes());
    }
    // WP-361: the directive fallback set (kind 33), built in like kind 32.
    if !options.directive_fallback.sites.is_empty() {
        root_ext_map.insert(BASIS_EXT_DIRECTIVE_FALLBACK, options.directive_fallback.to_bytes());
    }
    // WP-264: the bringer holders (kind 34), built in like kind 33.
    if !options.bringer_holders.units.is_empty() {
        root_ext_map.insert(BASIS_EXT_BRINGER_HOLDERS, options.bringer_holders.to_bytes());
    }
    for rule in &mut options.rules {
        let rows = rule
            .finish_root(&ctx)
            .map_err(|detail| FoldError::RuleError { rule: rule.name(), detail })?;
        for row in rows {
            if row.kind == 0 {
                return Err(FoldError::RuleError {
                    rule: rule.name(),
                    detail: "root extension row kind 0 is reserved".to_owned(),
                });
            }
            if root_ext_map.insert(row.kind, row.payload).is_some() {
                return Err(FoldError::RuleError {
                    rule: rule.name(),
                    detail: format!("duplicate root extension row kind {}", row.kind),
                });
            }
        }
        notes.extend(rule.report_notes(&ctx));
    }
    let root_extensions: Vec<FactRow> =
        root_ext_map.into_iter().map(|(kind, payload)| FactRow { kind, payload }).collect();

    let basis = BasisRoot {
        rule: options.rule.clone(),
        policy: options.policy.clone(),
        observers: observers.into_iter().collect(),
        stay_set: stay_digest,
        residents: res_digest,
        pins: pins_digest,
        files: file_refs,
        extensions: root_extensions,
    };
    let root_digest = basis.root_digest();

    let unlisted_root_files: Vec<Vec<u8>> = unlisted_root_files.into_iter().collect();
    let unlisted_root_files_count = unlisted_root_files.len() as u64;
    // WP-295: the stay explanation, one row per stay-set entry.
    let name_of = |k: &Digest| {
        entities
            .get(k)
            .or_else(|| scoped_to_local.get(k).and_then(|lp| local_entities.get(lp)))
            .map(|i| i.name.clone())
            .or_else(|| member_names.get(k).cloned())
            .unwrap_or_default()
    };
    for entry in &mut frozen_observers {
        for (key, name) in &mut entry.units {
            *name = name_of(key);
            entry.marginal_units += usize::from(direct_pins.get(key) == Some(&1));
        }
    }
    frozen_observers.sort_by(|a, b| {
        b.marginal_units
            .cmp(&a.marginal_units)
            .then_with(|| a.failure.main_file.cmp(&b.failure.main_file))
    });
    let s8_units = direct_pins
        .keys()
        .filter(|key| stay_set.get(*key).is_some_and(|reasons| reasons.len() == 1))
        .count() as u64;
    let stay_why: Vec<StayWhy> = stay_part
        .entries
        .iter()
        .map(|e| {
            let rule = e.reasons.first().copied();
            let p = rule.and_then(|r| prov.get(&(e.key, r)));
            let mut via: Vec<(Digest, String)> =
                p.map(|p| p.via.iter().map(|k| (*k, name_of(k))).collect()).unwrap_or_default();
            via.sort_by(|a, b| (&a.1, a.0).cmp(&(&b.1, b.0)));
            via.truncate(3);
            StayWhy {
                key: e.key,
                name: name_of(&e.key),
                rule,
                arm: p.map_or_else(|| "unrecorded".to_owned(), |p| p.arm.clone()),
                via,
                via_count: p.map_or(0, |p| p.via_count),
                at: p.and_then(|p| p.at.clone()),
            }
        })
        .collect();
    drop(prov);
    let adl_reach_lost = if let Some(table) = &mut physical {
        table.reach_lost(&|key| stay_set.contains_key(key))
    } else {
        collect_reach(&all_lookup_holds, &|key| stay_set.contains_key(key), &name_of, false)
    };
    // `spec/migrate.md` §4.3: every unit an `only` entry binds that stays has a line in
    // the report, with the rule and arm that keep it.
    only_stayer_notes(&bindings, &stay_why, &mut notes);
    let physical_friend_links = physical_friends.len() as u64;
    Ok(FoldOutput {
        physical,
        basis,
        root_digest,
        stay_set: stay_part,
        residents: residents_part,
        pins: pins_part,
        file_parts,
        parts_bytes,
        incomplete_observers: incomplete_observers.into_iter().collect(),
        distinct_blobs: blob_counts.len() as u64,
        total_blob_refs,
        fixed_point_steps,
        physical_friend_links,
        work: FoldWork { shard_opens, blob_decodes, row_visits },
        bindings,
        pin_names,
        notes,
        macro_block_pins,
        unkeyed_blocks,
        provisional_collisions,
        unlisted_root_files,
        stay_why,
        local_movers: local_entities
            .into_keys()
            .filter(|(key, file)| mover_units.contains(&local_unit_key(key, file)))
            .collect(),
        mover_units: mover_units.into_iter().collect(),
        member_owners: entities
            .iter()
            .filter(|(_, e)| !e.ever_unit && e.units.len() == 1)
            .map(|(key, e)| (*key, *e.units.first().unwrap()))
            .collect(),
        stayer_units: stayer_units.into_iter().collect(),
        adl_reach_lost,
        incomplete_use_files: incomplete_use_files.into_iter().collect(),
        t2_entities,
        frozen_explain: FrozenExplain { observers: frozen_observers, movers, stayers, s8_units },
        plan_gaps,
        unbound,
        counters: [
            Counter { name: "m4.fold.unaccounted".to_owned(), value: unaccounted_blocks },
            Counter { name: "m4.fold.opaque_reading".to_owned(), value: opaque_blocks },
            Counter { name: "m4.fold.macro_name".to_owned(), value: macro_name_blocks },
            Counter { name: "m4.fold.generated_held".to_owned(), value: generated_held },
            Counter {
                name: "m4.fold.unlisted_root_files".to_owned(),
                value: unlisted_root_files_count,
            },
            Counter {
                name: "m4.fold.stay_not_honoured".to_owned(),
                value: stay_not_honoured_roots,
            },
            Counter {
                name: "m4.fold.hf_uncovered_stayers".to_owned(),
                value: hf_uncovered_stayers,
            },
            Counter {
                name: "m4.fold.hf_uncovered_macro_stayers".to_owned(),
                value: hf_uncovered_macro_stayers,
            },
            Counter { name: "m4.fold.hf_span_roots".to_owned(), value: hf_span_roots },
            Counter { name: "m4.fold.mixed_roots".to_owned(), value: mixed_roots },
            Counter { name: "m4.fold.movers".to_owned(), value: movers },
            Counter { name: "m4.fold.stayers".to_owned(), value: stayers },
            Counter { name: "m4.fold.s8_units".to_owned(), value: s8_units },
        ]
        .into_iter()
        .chain((physical_friend_links > 0).then(|| Counter {
            name: "m4.fold.physical_friend_links".to_owned(),
            value: physical_friend_links,
        }))
        .chain(
            policy_only
                .is_some()
                .then(|| Counter { name: "m4.fold.outside_only".to_owned(), value: outside_only }),
        )
        .collect(),
    })
}

// ---------------------------------------------------------------------------
// Policy resolution (SF6: normalised signature spelling + O(1) name index)

/// What [`resolve_policy`] binds: the units of the `stay` entries, of the `moves` entries,
/// and of the `only` entries (`None` when the policy has no `only` entry, so the
/// allow-list is off), the bindings in policy order, and the notes.
struct Resolved {
    stay: BTreeSet<Digest>,
    moves: BTreeSet<Digest>,
    only: Option<BTreeSet<Digest>>,
    bindings: Vec<PolicyBinding>,
    unbound: Vec<PolicyEntry>,
    notes: Vec<String>,
}

/// WP-193 K3: one role row of a reading with its path resolved, the tuple (A′)
/// compares across readings (`spec/migrate.md` §4.3). The offset is the key the
/// rows were selected by and is left out.
#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the role row's independent facts, compared whole"
)]
struct RoleKey<'a> {
    component: (u64, u64),
    path: &'a [Vec<u8>],
    name: Option<(u64, u64)>,
    spelled: bool,
    inline: bool,
    in_included_root: bool,
    under_from: bool,
    complete: Option<RoleGap>,
}

impl<'a> RoleKey<'a> {
    fn of(rf: &'a ReadingFact, r: &OpeningRole) -> Self {
        RoleKey {
            component: r.component,
            path: rf.path_of(r),
            name: r.name,
            spelled: r.spelled,
            inline: r.inline,
            in_included_root: r.in_included_root,
            under_from: r.under_from,
            complete: r.complete,
        }
    }
}

/// The first field two role lists differ in, for the refusal note.
fn role_diff(a: &[RoleKey<'_>], b: &[RoleKey<'_>]) -> &'static str {
    if a.len() != b.len() {
        return "the number of components";
    }
    for (x, y) in a.iter().zip(b) {
        let field = if x.component != y.component {
            "component"
        } else if x.path != y.path {
            "path"
        } else if x.name != y.name {
            "name range"
        } else if x.spelled != y.spelled {
            "spelled"
        } else if x.inline != y.inline {
            "inline"
        } else if x.in_included_root != y.in_included_root {
            "in_included_root"
        } else if x.under_from != y.under_from {
            "under_from"
        } else {
            continue;
        };
        return field;
    }
    "role"
}

/// WP-193 K3 (design revisit §3.1): the blob's reading row has a complete role
/// row for `op`, with its offset, name range and path. A reading with an opaque
/// instance carries no roles there, and the guard refuses such a block anyway.
fn has_role_row(rf: &ReadingFact, op: &NamespaceOpening) -> bool {
    rf.instances.iter().any(|i| i.opaque)
        || rf.instances.iter().any(|i| {
            i.roles_at(op.open_offset).iter().any(|r| {
                r.complete.is_none()
                    && r.name == op.name
                    && rf.path_of(r) == op.namespace_path.as_slice()
            })
        })
}

/// The first complete role row of `rf` that no opening of `openings` accounts
/// for (WP-193 close, re-check l finding 4: the reverse of [`has_role_row`]). A
/// complete row wrote its block row, so an opening has its `open`, `name` and
/// path; an outer component of a nested-name definition (`index + 1 < count`)
/// may instead be accounted for by an inner component's opening at its offset,
/// whose path extends its own (the members writer keeps the innermost). Opaque
/// instances hold no rows.
fn first_complete_role<'a>(
    rf: &'a ReadingFact,
    openings: &[NamespaceOpening],
) -> Option<&'a OpeningRole> {
    rf.instances.iter().flat_map(|i| i.roles.iter()).filter(|r| r.complete.is_none()).find(|r| {
        let path = rf.path_of(r);
        let outer = r.component.0 + 1 < r.component.1;
        !openings.iter().any(|op| {
            op.open_offset == r.open
                && ((op.name == r.name && op.namespace_path.as_slice() == path)
                    || (outer
                        && op.namespace_path.len() > path.len()
                        && op.namespace_path.starts_with(path)))
        })
    })
}

/// Records every named inline-namespace prefix of `d.scope` into `out`
/// (structured metadata only; never inspects printed names).
fn note_inline_from_designator(d: &Designator, out: &mut HashSet<Vec<Vec<u8>>>) {
    let mut path = Vec::with_capacity(d.scope.len());
    for seg in &d.scope {
        if seg.unnamed {
            break;
        }
        path.push(seg.name.clone());
        if seg.inline {
            out.insert(path.clone());
        }
    }
}

/// Interim (ledger row 73; removed in P-c once Kiln KQ2 / WP-3872 lands): the
/// normalised display label of `info` for label-target matching.
///
/// Reads ONLY structured [`Designator`] and per-blob inline-namespace metadata —
/// never parses or scans printed text. When `info.designator` is present,
/// delegates to [`qualify_display_with_designator`] (so leading elidable inline
/// namespaces before an unnamed namespace prepend ONLY those inline segments,
/// never `(anonymous)`). For a `no_designator` unit whose winning `name` came
/// from a blob where every prefix of `namespace_path` was inline, prepends
/// `namespace_path`.
fn label_for_entity(
    key: Digest,
    info: &EntityInfo,
    inline_root_labels: &HashSet<Digest>,
) -> String {
    if let Some(d) = &info.designator {
        return normalise_signature(&qualify_display_with_designator(&info.name, d));
    }
    if inline_root_labels.contains(&key) && !info.namespace_path.is_empty() {
        let mut qualified = String::new();
        for seg in &info.namespace_path {
            qualified.push_str(&String::from_utf8_lossy(seg));
            qualified.push_str("::");
        }
        qualified.push_str(&info.name);
        normalise_signature(&qualified)
    } else {
        normalise_signature(&info.name)
    }
}

/// SF-I2 (WP-175 FR9, 224r §3): maps entity keys to the distinct unit ids they
/// govern (mapping non-unit entities with known `units` to those units, leaving
/// units and unmapped entities as themselves).
fn map_to_units<'a>(
    keys: &[Digest],
    info_of: &impl Fn(&Digest) -> Option<&'a EntityInfo>,
) -> BTreeSet<Digest> {
    let mut out = BTreeSet::new();
    for k in keys {
        match info_of(k) {
            Some(info) if !info.ever_unit && !info.units.is_empty() => {
                out.extend(info.units.iter().copied());
            }
            _ => {
                out.insert(*k);
            }
        }
    }
    out
}

/// Emits SF-I2 notes for non-unit entities mapped to their enclosing units.
fn emit_sf_i2_notes<'a>(
    entry: &PolicyEntry,
    keys: &[Digest],
    info_of: &impl Fn(&Digest) -> Option<&'a EntityInfo>,
    notes: &mut Vec<String>,
) {
    if is_wildcard_target(&entry.target) {
        return;
    }
    for k in keys {
        if let Some(info) = info_of(k)
            && !info.ever_unit
            && !info.units.is_empty()
        {
            let units: Vec<String> = info
                .units
                .iter()
                .map(|u| info_of(u).map_or_else(|| u.to_string(), |i| i.name.clone()))
                .collect();
            notes.push(format!(
                "policy: {} {}: `{}` is a member of unit {}; the policy applies to the unit",
                entry.kind.directive(),
                entry.target,
                info.name,
                units.join(", ")
            ));
        }
    }
}

/// `spec/migrate.md` §4.3: one note per unit an `only` entry binds that ends in the stay
/// set, in policy order then unit id order: `policy: only <target>: <name> (@<id>) stays
/// (<reasons>; arm <arm>)`, the arm being the first reason's (`stay_why`).
fn only_stayer_notes(bindings: &[PolicyBinding], stay_why: &[StayWhy], notes: &mut Vec<String>) {
    for b in bindings.iter().filter(|b| b.entry.kind == PolicyKind::Only) {
        let labels = unit_ref::short_labels(&b.units);
        for u in &b.units {
            let Ok(i) = stay_why.binary_search_by(|w| w.key.cmp(u)) else { continue };
            let w = &stay_why[i];
            let lbl = labels.get(u).map_or_else(|| u.to_string(), String::clone);
            let name = if w.name.is_empty() { String::new() } else { format!("{} ", w.name) };
            let rule = w.rule.map_or_else(|| "-".to_owned(), |r| format!("{r:?}"));
            notes.push(format!(
                "policy: only {}: {name}(@{lbl}) stays ({rule}; arm {})",
                b.entry.target, w.arm
            ));
        }
    }
}

/// Emits the `224r` §1.3 multi-unit binding note when a name target binds two or
/// more distinct units, using `unit_ref::short_labels` (16 digits, or 64 on collision).
fn emit_multi_unit_note<'a>(
    entry: &PolicyEntry,
    units: &[Digest],
    info_of: &impl Fn(&Digest) -> Option<&'a EntityInfo>,
    notes: &mut Vec<String>,
) {
    let labels = unit_ref::short_labels(units);
    let items: Vec<String> = units
        .iter()
        .map(|u| {
            let lbl = labels.get(u).map_or_else(|| u.to_string(), String::clone);
            match info_of(u) {
                Some(info) => format!("{} (@{lbl})", info.name),
                None => format!("@{lbl}"),
            }
        })
        .collect();
    notes.push(format!(
        "policy: {} {} binds {} units: {}",
        entry.kind.directive(),
        entry.target,
        units.len(),
        items.join(", ")
    ));
}

fn make_ambiguous<'a>(
    entry: &PolicyEntry,
    unit_ids: BTreeSet<Digest>,
    info_of: &impl Fn(&Digest) -> Option<&'a EntityInfo>,
) -> FoldError {
    let matches: Vec<PolicyMatch> = unit_ids
        .into_iter()
        .map(|key| PolicyMatch {
            key,
            name: info_of(&key).map_or_else(|| key.to_string(), |i| i.name.clone()),
        })
        .collect();
    FoldError::PolicyAmbiguous { entry: entry.clone(), matches }
}

/// `224r` §2: when `@<hex>` matches no unit id, checks whether `hex` prefixes the
/// raw `KeyId` of any TU-local unit(s) and formats a hint naming their unit ids and files.
fn tu_local_raw_key_hint(
    hex: &str,
    local_entities: &BTreeMap<(Digest, Vec<u8>), EntityInfo>,
) -> Option<String> {
    let hits: Vec<(Digest, &[u8])> = local_entities
        .keys()
        .filter(|(raw_key, _)| unit_ref::matches_prefix(raw_key, hex))
        .map(|(raw_key, file)| (local_unit_key(raw_key, file), file.as_slice()))
        .collect();
    if hits.is_empty() {
        return None;
    }
    let mut lines = Vec::with_capacity(hits.len() + 1);
    lines.push(
        "hint: this prefix matches the raw KeyId of TU-local unit(s); use their unit id instead:"
            .to_owned(),
    );
    for (unit_id, file) in hits {
        lines.push(format!("  @{unit_id} ({})", String::from_utf8_lossy(file)));
    }
    Some(lines.join("\n"))
}

/// What the policy's targets are looked up in: every entity that the fold observed.
struct PolicyIndex<'a> {
    entities: &'a BTreeMap<Digest, EntityInfo>,
    local_entities: &'a BTreeMap<(Digest, Vec<u8>), EntityInfo>,
    local_by_key: HashMap<Digest, &'a EntityInfo>,
    designators: designator::Index,
    by_label: HashMap<String, Vec<Digest>>,
    /// Empty unless an entry of the policy is a wildcard.
    by_ns: HashMap<Vec<Vec<u8>>, Vec<Digest>>,
    all_unit_ids: Vec<Digest>,
}

impl<'a> PolicyIndex<'a> {
    fn new(
        need_ns: bool,
        entities: &'a BTreeMap<Digest, EntityInfo>,
        local_entities: &'a BTreeMap<(Digest, Vec<u8>), EntityInfo>,
        inline_root_labels: &HashSet<Digest>,
    ) -> Self {
        let mut designators = designator::Index::new();
        let mut by_label: HashMap<String, Vec<Digest>> =
            HashMap::with_capacity(entities.len() + local_entities.len());
        let mut by_ns: HashMap<Vec<Vec<u8>>, Vec<Digest>> = HashMap::new();
        let mut all_unit_ids: BTreeSet<Digest> = BTreeSet::new();

        let mut index_one = |key: Digest, info: &EntityInfo| {
            all_unit_ids.insert(key);
            if let Some(d) = &info.designator {
                designators.insert(key, d);
            }
            let lbl = label_for_entity(key, info, inline_root_labels);
            by_label.entry(lbl).or_default().push(key);
            if need_ns {
                for len in 1..=info.namespace_path.len() {
                    by_ns.entry(info.namespace_path[..len].to_vec()).or_default().push(key);
                }
            }
        };

        for (&key, info) in entities {
            index_one(key, info);
        }
        let mut local_by_key: HashMap<Digest, &EntityInfo> = HashMap::new();
        for ((raw_key, file), info) in local_entities {
            let scoped = local_unit_key(raw_key, file);
            index_one(scoped, info);
            local_by_key.insert(scoped, info);
        }
        let all_unit_ids = all_unit_ids.into_iter().collect();
        Self { entities, local_entities, local_by_key, designators, by_label, by_ns, all_unit_ids }
    }

    fn info(&self, key: &Digest) -> Option<&'a EntityInfo> {
        self.entities.get(key).or_else(|| self.local_by_key.get(key).copied())
    }

    /// The units that a `stay`, `moves` or `only` entry binds.
    fn bind(
        &self,
        entry: &PolicyEntry,
        notes: &mut Vec<String>,
    ) -> Result<PolicyBinding, FoldError> {
        let info_of = |k: &Digest| self.info(k);
        let bound = |form, units: BTreeSet<Digest>| PolicyBinding {
            entry: entry.clone(),
            form,
            units: units.into_iter().collect(),
        };

        // Step 1 (`224r` §1.3 & §2): `@<hex>` unit-id prefix (16..=64 lower-case hex digits).
        if let Some(hex) = entry.target_key_prefix() {
            return match unit_ref::resolve(hex, &self.all_unit_ids) {
                Resolution::One(key) => {
                    emit_sf_i2_notes(entry, &[key], &info_of, notes);
                    Ok(bound(PolicyTargetForm::Key, map_to_units(&[key], &info_of)))
                }
                Resolution::Many(keys) => {
                    let units: BTreeSet<Digest> = keys.into_iter().collect();
                    Err(make_ambiguous(entry, units, &info_of))
                }
                Resolution::None => {
                    let hint = tu_local_raw_key_hint(hex, self.local_entities);
                    Err(FoldError::PolicyNamesNothing { entry: entry.clone(), hint })
                }
            };
        }

        // Step 2 (`224r` §1.3): `<path>::*` namespace wildcard (`stay` and `only`).
        if entry.kind.takes_wildcard()
            && is_wildcard_target(&entry.target)
            && let Some(ns_part) = entry.target.strip_suffix("::*")
        {
            let prefix = parse_namespace_path(ns_part).map_err(FoldError::InvalidOptions)?;
            let Some(keys) = self.by_ns.get(&prefix) else {
                return Err(FoldError::PolicyNamesNothing { entry: entry.clone(), hint: None });
            };
            return Ok(bound(PolicyTargetForm::Wildcard, map_to_units(keys, &info_of)));
        }

        // Steps 3 & 4 (`224r` §1.3 & §3): name target via `designator::Index`, then interim
        // label target via `by_label`. No parsing of printed names.
        let name_hits = self.designators.lookup(entry.target.as_bytes());
        let norm = normalise_signature(&entry.target);
        let label_hits = self.by_label.get(&norm).map_or(&[][..], Vec::as_slice);

        if !name_hits.is_empty() {
            let name_units = map_to_units(name_hits, &info_of);
            if !label_hits.is_empty() {
                let label_units = map_to_units(label_hits, &info_of);
                if !label_units.is_subset(&name_units) {
                    let mut all = name_units;
                    all.extend(label_units);
                    return Err(make_ambiguous(entry, all, &info_of));
                }
            }
            emit_sf_i2_notes(entry, name_hits, &info_of, notes);
            let binding = bound(PolicyTargetForm::Name, name_units);
            if binding.units.len() >= 2 {
                emit_multi_unit_note(entry, &binding.units, &info_of, notes);
            }
            Ok(binding)
        } else if !label_hits.is_empty() {
            let label_units = map_to_units(label_hits, &info_of);
            if label_hits.len() >= 2 && label_units.len() >= 2 {
                return Err(make_ambiguous(entry, label_units, &info_of));
            }
            emit_sf_i2_notes(entry, label_hits, &info_of, notes);
            Ok(bound(PolicyTargetForm::Label, label_units))
        } else {
            Err(FoldError::PolicyNamesNothing { entry: entry.clone(), hint: None })
        }
    }

    /// WP-980. How a `stay` line can name the unit `key`.
    fn names(&self, key: &Digest, old_blob: bool) -> PinNames {
        let units = |line: &str| {
            let read = Policy::parse(line).ok()?.entries;
            let [entry] = &read[..] else { return None };
            // Such an entry fails the fold (`FoldError::BlobWithoutDesignators`).
            if entry.to_string() != line || old_blob && needs_designators(entry) {
                return None;
            }
            // A refused entry binds nothing.
            let bound = self.bind(entry, &mut Vec::new()).ok()?;
            Some((entry.clone(), bound.units.into_iter().collect::<BTreeSet<_>>()))
        };
        PinNames {
            by_name: self.info(key).and_then(|info| units(&format!("stay {}", info.name))),
            by_id: units(&format!("stay @{key}")).is_some_and(|(_, of)| of.iter().eq([key])),
        }
    }
}

/// Whether an entry is looked up by the designators of the entities.
fn needs_designators(e: &PolicyEntry) -> bool {
    matches!(e.kind, PolicyKind::Stay | PolicyKind::Moves | PolicyKind::Only)
        && e.target_key_prefix().is_none()
        && !is_wildcard_target(&e.target)
}

/// What the entries of `policy` bind, and how an entry could name each of `pins`. An entry
/// that names nothing is an error, unless a reader is `refused`: it can name what only that
/// reader declares (WP-1007).
fn resolve_policy(
    (policy, refused): (&Policy, bool),
    pins: &[Digest],
    entities: &BTreeMap<Digest, EntityInfo>,
    local_entities: &BTreeMap<(Digest, Vec<u8>), EntityInfo>,
    blobs_without_designators: &BTreeSet<Vec<u8>>,
    inline_root_labels: &HashSet<Digest>,
) -> Result<(Resolved, BTreeMap<Digest, PinNames>), FoldError> {
    let mut stay = BTreeSet::new();
    let mut moves = BTreeSet::new();
    // `only` (`spec/migrate.md` §4.2): the allow-list is on iff the policy has an entry.
    let mut only = policy.entries.iter().any(|e| e.kind == PolicyKind::Only).then(BTreeSet::new);
    let (mut bindings, mut unbound) = (Vec::new(), Vec::new());
    let mut notes = Vec::new();
    if policy.entries.is_empty() && pins.is_empty() {
        return Ok((Resolved { stay, moves, only, bindings, unbound, notes }, BTreeMap::new()));
    }

    // 224r §1.1: fail closed when any blob carried ownership entries without designator
    // metadata and the policy contains a non-`@`, non-wildcard `stay`, `moves` or `only`
    // target.
    if let Some(old_file) = blobs_without_designators.first()
        && policy.entries.iter().any(needs_designators)
    {
        return Err(FoldError::BlobWithoutDesignators { file: old_file.clone() });
    }

    let need_ns =
        policy.entries.iter().any(|e| e.kind.takes_wildcard() && is_wildcard_target(&e.target));
    let index = PolicyIndex::new(need_ns, entities, local_entities, inline_root_labels);

    for entry in &policy.entries {
        let out = match entry.kind {
            PolicyKind::Stay => &mut stay,
            PolicyKind::Moves => &mut moves,
            PolicyKind::Only => only.get_or_insert_with(BTreeSet::new),
            PolicyKind::AdlHook => {
                // ADL hook names are identifier hooks consulted by S4, not specific entities.
                continue;
            }
        };
        let binding = match index.bind(entry, &mut notes) {
            Err(FoldError::PolicyNamesNothing { entry, .. }) if refused => {
                unbound.push(entry);
                continue;
            }
            bound => bound?,
        };
        out.extend(binding.units.iter().copied());
        bindings.push(binding);
    }

    notes.dedup();
    let old_blob = !blobs_without_designators.is_empty();
    let pins = pins.iter().map(|key| (*key, index.names(key, old_blob))).collect();
    Ok((Resolved { stay, moves, only, bindings, unbound, notes }, pins))
}

fn unordered_link(a: Digest, b: Digest) -> (Digest, Digest) {
    (a.min(b), a.max(b))
}

/// SF-E3: the `friend_first_declaration` guard (`09` §7 U4). Every primaries link (a
/// friend-first tie or an S7 link) must have both ends on one side once the stay set is at
/// its fixed point. `O(E log V)`.
pub fn check_ties(
    primary_to_dependents: &BTreeMap<Digest, BTreeSet<Digest>>,
    stays: &dyn Fn(&Digest) -> bool,
) -> Result<(), FoldError> {
    for (primary, dependents) in primary_to_dependents {
        let p = stays(primary);
        for dependent in dependents {
            if stays(dependent) != p {
                return Err(FoldError::FriendFirstDeclaration {
                    dependent: *dependent,
                    primary: *primary,
                });
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// S4Adl fold rule and `adl_hold` post-fixpoint guard (`spec/migrate.md` §4.3, F1-ADL §3.3)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnitSide {
    Stay,
    Move,
}

fn unit_side(u: UnitRef, stays: &dyn Fn(&Digest) -> bool) -> UnitSide {
    match u {
        UnitRef::Keyed(k) => {
            if stays(&k) {
                UnitSide::Stay
            } else {
                UnitSide::Move
            }
        }
        UnitRef::Pinned | UnitRef::Fixed => UnitSide::Stay,
    }
}

/// Returns `true` iff `route` is alive under `stays` (`spec/migrate.md` §4.3, F1-ADL §3.3):
/// - `adl_ns(B)`: `σ(found) ∈ σ(B)`
/// - `ord_ns`: `σ(found) = σ(holder)`
/// - `ord_udir(D)`: `σ(found) = σ(D) = σ(holder)`
fn route_is_alive(
    route: &HoldRoute,
    holder: Option<UnitRef>,
    stays: &dyn Fn(&Digest) -> bool,
) -> bool {
    let found_side = unit_side(route.found, stays);
    match &route.kind {
        RouteKind::AdlNs { bringers } => {
            bringers.iter().any(|&b| unit_side(b, stays) == found_side)
        }
        RouteKind::OrdNs => holder.is_some_and(|h| unit_side(h, stays) == found_side),
        RouteKind::OrdUdir { directives } => holder.is_some_and(|h| {
            let h_side = unit_side(h, stays);
            found_side == h_side && directives.iter().all(|&d| unit_side(d, stays) == h_side)
        }),
    }
}

fn row_is_alive(row: &HoldRow, stays: &dyn Fn(&Digest) -> bool) -> bool {
    row.routes.iter().any(|r| route_is_alive(r, row.holder, stays))
}

/// Smallest set of moving keyed units to add to the stay set so `route` becomes alive,
/// sorted strictly ascending (`spec/migrate.md` §4.3, F1-ADL §3.3).
fn route_repair(
    route: &HoldRoute,
    holder: Option<UnitRef>,
    stays: &dyn Fn(&Digest) -> bool,
) -> Option<Vec<Digest>> {
    match &route.kind {
        RouteKind::AdlNs { bringers } => {
            if bringers.is_empty() {
                return None;
            }
            match unit_side(route.found, stays) {
                UnitSide::Move => match route.found {
                    UnitRef::Keyed(k) => Some(vec![k]),
                    UnitRef::Pinned | UnitRef::Fixed => None,
                },
                UnitSide::Stay => bringers
                    .iter()
                    .filter_map(|&b| match b {
                        UnitRef::Keyed(k) if !stays(&k) => Some(k),
                        _ => None,
                    })
                    .min()
                    .map(|k| vec![k]),
            }
        }
        RouteKind::OrdNs => {
            let h = holder?;
            let mut movers = BTreeSet::new();
            for u in [route.found, h] {
                if let UnitRef::Keyed(k) = u
                    && !stays(&k)
                {
                    movers.insert(k);
                }
            }
            if movers.is_empty() { None } else { Some(movers.into_iter().collect()) }
        }
        RouteKind::OrdUdir { directives } => {
            let h = holder?;
            let mut movers = BTreeSet::new();
            for &u in [route.found, h].iter().chain(directives) {
                if let UnitRef::Keyed(k) = u
                    && !stays(&k)
                {
                    movers.insert(k);
                }
            }
            if movers.is_empty() { None } else { Some(movers.into_iter().collect()) }
        }
    }
}

fn route_kind_rank(kind: &RouteKind) -> u8 {
    match kind {
        RouteKind::AdlNs { .. } => 0,
        RouteKind::OrdNs => 1,
        RouteKind::OrdUdir { .. } => 2,
    }
}

fn collect_reach(
    rows: &[(Vec<u8>, HoldRow)],
    stays: &dyn Fn(&Digest) -> bool,
    name_of: &dyn Fn(&Digest) -> String,
    both_sides: bool,
) -> Vec<AdlReachLost> {
    let mut lost = Vec::new();
    for (file, row) in rows {
        if row.class != HoldClass::HReach
            || row_is_alive(row, stays)
            || (!both_sides && !reach_is_lost(row, stays))
        {
            continue;
        }
        for route in &row.routes {
            if let RouteKind::AdlNs { bringers } = &route.kind {
                for b in bringers {
                    if let UnitRef::Keyed(from) = *b {
                        lost.push(AdlReachLost {
                            function: route.found,
                            function_name: match route.found {
                                UnitRef::Keyed(k) => name_of(&k),
                                UnitRef::Pinned | UnitRef::Fixed => String::new(),
                            },
                            from,
                            from_name: name_of(&from),
                            file: file.clone(),
                            site: row.site,
                        });
                    }
                }
            }
        }
    }
    lost.sort();
    lost.dedup_by(|b, a| {
        a.function == b.function
            && a.from == b.from
            && (matches!(a.function, UnitRef::Keyed(_)) || (a.file == b.file && a.site == b.site))
    });
    lost
}

/// Whether `row` is a potential reach the fold lets go (WP-407): an `h_reach` row with no
/// live route whose function stays. It is forward-only: the function follows its
/// bringers (a moving function is repaired by staying), and a staying function holds
/// none of them.
fn reach_is_lost(row: &HoldRow, stays: &dyn Fn(&Digest) -> bool) -> bool {
    row.class == HoldClass::HReach
        && !row_is_alive(row, stays)
        && row.routes.iter().all(|r| unit_side(r.found, stays) == UnitSide::Stay)
}

/// Chooses the repair for a violated `row`: fewest units, ties broken by route order
/// (ADL first) then least key (`spec/migrate.md` §4.3, F1-ADL §3.3). A lost reach
/// (`reach_is_lost`, WP-407) has none.
fn choose_row_repair(row: &HoldRow, stays: &dyn Fn(&Digest) -> bool) -> Option<Vec<Digest>> {
    if reach_is_lost(row, stays) {
        return None;
    }
    let mut best: Option<(usize, u8, Vec<Digest>)> = None;
    for route in &row.routes {
        let Some(repair) = route_repair(route, row.holder, stays) else {
            continue;
        };
        let rank = route_kind_rank(&route.kind);
        let cand = (repair.len(), rank, repair);
        let better = match &best {
            None => true,
            Some(cur) => (cand.0, cand.1, &cand.2) < (cur.0, cur.1, &cur.2),
        };
        if better {
            best = Some(cand);
        }
    }
    best.map(|(_, _, keys)| keys)
}

fn sort_hold_rows(rows: &mut Vec<(Vec<u8>, HoldRow)>) {
    rows.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.site.cmp(&b.1.site))
            .then_with(|| a.1.class.cmp(&b.1.class))
            .then_with(|| a.1.routes.cmp(&b.1.routes))
            .then_with(|| a.1.holder.cmp(&b.1.holder))
    });
    rows.dedup();
}

/// One witnessing site for a unit kept by [`S4Adl`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct S4AdlWitness {
    pub file: Vec<u8>,
    pub site: u64,
    pub class: HoldClass,
    /// The row's keyed units that stayed when the rule added the unit: what killed the
    /// row's routes (the stay explanation, WP-295).
    pub staying: Vec<Digest>,
}

/// The keyed units of `row` that stay under `stays`, sorted (WP-295).
fn row_staying_units(row: &HoldRow, stays: &dyn Fn(&Digest) -> bool) -> Vec<Digest> {
    let mut out: BTreeSet<Digest> = BTreeSet::new();
    let mut note = |u: UnitRef| {
        if let UnitRef::Keyed(k) = u
            && stays(&k)
        {
            out.insert(k);
        }
    };
    if let Some(h) = row.holder {
        note(h);
    }
    for r in &row.routes {
        note(r.found);
        match &r.kind {
            RouteKind::AdlNs { bringers } => bringers.iter().for_each(|&b| note(b)),
            RouteKind::OrdNs => {}
            RouteKind::OrdUdir { directives } => directives.iter().for_each(|&d| note(d)),
        }
    }
    out.into_iter().collect()
}

/// Fold rule `S4Adl` (`spec/migrate.md` §4.3, F1-ADL §3.3).
///
/// Reads fact kind 7 (`lookup_holds`). A hold row is a disjunction over its routes:
/// while any route is alive under the current stay set, no unit is added. For each
/// violated row, picks the smallest repair (fewest units, ties broken by ADL-first
/// route order then least key), adds the chosen units with [`StayReason::S4Adl`], and
/// records one canonical witnessing site per stayer for the fold report.
#[derive(Clone, Debug, Default)]
pub struct S4Adl {
    rows: Vec<(Vec<u8>, HoldRow)>,
    sorted: bool,
    witnesses: BTreeMap<Digest, S4AdlWitness>,
}

impl S4Adl {
    /// Creates an empty `S4Adl` fold rule.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the first canonical witnessing site recorded for each unit added by `S4Adl`.
    pub fn witnesses(&self) -> &BTreeMap<Digest, S4AdlWitness> {
        &self.witnesses
    }
}

impl FoldRule for S4Adl {
    fn name(&self) -> &'static str {
        "s4-adl"
    }

    fn fact_kinds(&self) -> &[u64] {
        &[FACT_KIND_LOOKUP_HOLDS]
    }

    fn reset(&mut self) {
        self.rows.clear();
        self.sorted = false;
        self.witnesses.clear();
    }

    fn ingest(
        &mut self,
        file: &[u8],
        kind: u64,
        payload: &[u8],
        _multiplicity: u64,
    ) -> Result<(), String> {
        if kind != FACT_KIND_LOOKUP_HOLDS {
            return Ok(());
        }
        let fact = LookupHoldsFact::from_bytes(payload).map_err(|e| e.to_string())?;
        for row in fact.rows {
            self.rows.push((file.to_vec(), row));
        }
        self.sorted = false;
        Ok(())
    }

    fn step_stay(&mut self, ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String> {
        if self.rows.is_empty() {
            return Ok(Vec::new());
        }
        if !self.sorted {
            sort_hold_rows(&mut self.rows);
            self.sorted = true;
        }
        let stays = |k: &Digest| ctx.stay_set.contains_key(k);
        let mut to_add: BTreeSet<Digest> = BTreeSet::new();
        for (file, row) in &self.rows {
            if row_is_alive(row, &stays) {
                continue;
            }
            if let Some(repair) = choose_row_repair(row, &stays) {
                for key in repair {
                    if !ctx.stay_set.contains_key(&key) {
                        to_add.insert(key);
                        self.witnesses.entry(key).or_insert_with(|| S4AdlWitness {
                            file: file.clone(),
                            site: row.site,
                            class: row.class,
                            staying: row_staying_units(row, &stays),
                        });
                    }
                }
            }
        }
        Ok(to_add.into_iter().map(|k| (k, StayReason::S4Adl)).collect())
    }

    fn explain(&self, key: &Digest) -> Option<StayLink> {
        let w = self.witnesses.get(key)?;
        Some(StayLink {
            arm: format!("adl:{}", w.class.name()),
            via: w.staying.clone(),
            at: Some((w.file.clone(), w.site)),
        })
    }

    fn report_notes(&mut self, ctx: &FoldContext<'_>) -> Vec<String> {
        if self.witnesses.is_empty() {
            return Vec::new();
        }
        let local_names: HashMap<Digest, &str> = ctx
            .local_entities
            .iter()
            .map(|((raw, file), info)| (local_unit_key(raw, file), info.name.as_str()))
            .collect();
        let mut out = Vec::new();
        for (key, w) in &self.witnesses {
            let Some(reasons) = ctx.stay_set.get(key) else {
                continue;
            };
            if !reasons.contains(&StayReason::S4Adl) {
                continue;
            }
            let file_s = String::from_utf8_lossy(&w.file);
            let name = ctx
                .entities
                .get(key)
                .map(|i| i.name.as_str())
                .or_else(|| local_names.get(key).copied());
            let line = match name {
                Some(n) => {
                    format!(
                        "s4_adl: `{n}` ({key}) stays via {} at {file_s}@{}",
                        w.class.name(),
                        w.site
                    )
                }
                None => {
                    format!("s4_adl: {key} stays via {} at {file_s}@{}", w.class.name(), w.site)
                }
            };
            out.push(line);
        }
        out
    }
}

/// Pre-fixpoint unit check for kind 7 `lookup_holds` (`spec/migrate.md` §4.3, WP-226 FR1 F1).
/// Every `UnitRef::Keyed(k)` in `holder`, `found`, `ord_udir.directive`, and `adl_ns.bringers`
/// must satisfy `is_known_unit(&k)`; otherwise fails closed with [`FoldError::UnitUnknown`].
fn check_hold_units(
    rows: &[(Vec<u8>, HoldRow)],
    is_known_unit: &dyn Fn(&Digest) -> bool,
    name_of: &dyn Fn(&Digest) -> Option<String>,
) -> Result<(), FoldError> {
    let check_ref = |u: UnitRef| -> Result<(), FoldError> {
        if let UnitRef::Keyed(k) = u
            && !is_known_unit(&k)
        {
            return Err(FoldError::UnitUnknown { key: k, name: name_of(&k) });
        }
        Ok(())
    };
    for (_, row) in rows {
        if let Some(h) = row.holder {
            check_ref(h)?;
        }
        for route in &row.routes {
            check_ref(route.found)?;
            match &route.kind {
                RouteKind::AdlNs { bringers } => {
                    for &b in bringers {
                        check_ref(b)?;
                    }
                }
                RouteKind::OrdNs => {}
                RouteKind::OrdUdir { directives } => {
                    for &d in directives {
                        check_ref(d)?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// The keys for which [`check_hold_units`] fails.
fn unknown_hold_units(
    rows: &[(Vec<u8>, HoldRow)],
    is_known_unit: &dyn Fn(&Digest) -> bool,
) -> BTreeSet<Digest> {
    let mut unknown = BTreeSet::new();
    for (_, row) in rows {
        let mut refs: Vec<UnitRef> = row.holder.into_iter().collect();
        for route in &row.routes {
            refs.push(route.found);
            match &route.kind {
                RouteKind::AdlNs { bringers: more } | RouteKind::OrdUdir { directives: more } => {
                    refs.extend(more);
                }
                RouteKind::OrdNs => {}
            }
        }
        unknown.extend(refs.into_iter().filter_map(|unit| match unit {
            UnitRef::Keyed(key) if !is_known_unit(&key) => Some(key),
            _ => None,
        }));
    }
    unknown
}

/// The `adl_hold` post-fixpoint guard (`spec/migrate.md` §4.3, F1-ADL §3.3).
/// Every `lookup_holds` row must have at least one live route once the stay set is at
/// its fixed point, except a lost potential reach (an `h_reach` row whose function
/// stays, WP-407); fails closed with [`FoldError::AdlHold`] otherwise.
pub fn check_holds(
    rows: &[(Vec<u8>, HoldRow)],
    stays: &dyn Fn(&Digest) -> bool,
) -> Result<(), FoldError> {
    for (file, row) in rows {
        if !row_is_alive(row, stays) && !reach_is_lost(row, stays) {
            return Err(FoldError::AdlHold {
                file: file.clone(),
                site: row.site,
                class: row.class,
            });
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// M3 stayer runs by file bytes (09 §5.1 M3)

/// MF-E1 (`09` §5.3 `include_split`, `spec/migrate.md` §4.4): the roots of a file whose
/// openings nest differently in different readings of one text. Ascending `ordered` by
/// `open_offset`, `enclosing` its containment parents and `root_of` their roots. A root is
/// flagged when, in its subtree:
///
/// - one member span is a direct member of two different blocks (`namespace v2 {` opened
///   in one reading only, or `v1` in one reading and `v2` in another), and a member at that
///   span stays; or
/// - a direct member of block `i` lies inside the body of another opening `j` (one it does
///   not belong to in the reading that recorded it), and the member stays or `j`'s subtree
///   holds a stayer.
///
/// A span read by every reading as a mover is harmless (no wrap is written there), so it
/// does not flag. `O(M log(M + K) + M · depth)` for `M` members and `K` openings.
fn nesting_split_roots(
    ordered: &[(u64, &BlockAcc)],
    enclosing: &[Option<usize>],
    root_of: &[usize],
    total_stayers: &[usize],
    stays: &dyn Fn(&Digest) -> bool,
) -> Vec<bool> {
    let n = ordered.len();
    let mut flagged = vec![false; n];
    // The innermost opening whose body holds `[lo, hi)`: the last opening that starts
    // before `lo`, or one of its ancestors.
    let innermost = |lo: u64, hi: u64| -> Option<usize> {
        let mut k = ordered.partition_point(|(o, _)| *o < lo).checked_sub(1)?;
        loop {
            let a = ordered[k].1;
            if a.body_lo <= lo && hi <= a.body_hi {
                return Some(k);
            }
            k = enclosing[k]?;
        }
    };
    let mut span_blocks: BTreeMap<(u64, u64), (BTreeSet<usize>, bool)> = BTreeMap::new();
    for (i, &(_, acc)) in ordered.iter().enumerate() {
        for m in &acc.members {
            let st = stays(&m.key);
            let e = span_blocks.entry((m.lo, m.hi)).or_default();
            e.0.insert(i);
            e.1 |= st;
            if let Some(c) = innermost(m.lo, m.hi)
                && c != i
                && (st || total_stayers[c] > 0)
            {
                flagged[root_of[i]] = true;
                flagged[root_of[c]] = true;
            }
        }
    }
    for (blocks, any_stays) in span_blocks.values() {
        if blocks.len() > 1 && *any_stays {
            for &b in blocks {
                flagged[root_of[b]] = true;
            }
        }
    }
    flagged
}

#[derive(Default)]
struct EnclosingHolds {
    /// Checked spans with movers to pin before a retained wrap can be written.
    spans: Vec<(u64, u64)>,
    pins: BTreeSet<Digest>,
}

/// Assign the smallest checked enclosing span to a stayer that cannot use a
/// member run. The fold releases the rest of the root once these spans settle.
fn enclose_stayers(
    stayers: &[&MemberUnit],
    movers: &[&MemberUnit],
    acc: &BlockAcc,
    refused: &BTreeSet<(u64, u64)>,
    nested: &[(u64, u64)],
    normal: Vec<StayerRun>,
) -> (Vec<StayerRun>, EnclosingHolds) {
    let candidates: Vec<_> = acc
        .barriers
        .iter()
        .filter(|barrier| {
            matches!(
                barrier.kind,
                BarrierKind::ConditionalEnvelope
                    | BarrierKind::IncludeEnvelope
                    | BarrierKind::MacroEnvelope
            )
        })
        .collect();
    let mut holds = EnclosingHolds::default();
    if stayers.is_empty() || candidates.is_empty() {
        return (normal, holds);
    }

    let mut selected = BTreeSet::new();
    let mut admissible = BTreeMap::new();
    for member in stayers {
        let i = normal.partition_point(|run| run.hi < member.hi);
        let ordinary = normal.get(i).filter(|run| run.lo <= member.lo);
        let candidate = candidates
            .iter()
            .copied()
            .take_while(|span| span.lo <= member.lo)
            .filter(|span| member.hi <= span.hi)
            .filter(|span| {
                ordinary.is_none_or(|run| {
                    span.kind == BarrierKind::ConditionalEnvelope
                        && ((run.lo < span.lo && span.lo < run.hi && run.hi < span.hi)
                            || (span.lo < run.lo && run.lo < span.hi && span.hi < run.hi))
                })
            })
            .filter(|&span| {
                *admissible.entry(span).or_insert_with(|| {
                    usable_enclosure(span, stayers, movers, nested, &acc.barriers)
                })
            })
            .min_by_key(|span| (span.hi - span.lo, span.lo, span.kind));
        if let Some(span) = candidate {
            selected.insert((span.lo, std::cmp::Reverse(span.hi)));
        }
    }
    if selected.is_empty() {
        return (normal, holds);
    }

    let mut envelopes = Vec::<(u64, u64)>::new();
    for (lo, std::cmp::Reverse(hi)) in selected {
        if let Some(&(_, prior_hi)) = envelopes.last() {
            if hi <= prior_hi {
                continue;
            }
            if lo < prior_hi {
                return (normal, holds);
            }
        }
        envelopes.push((lo, hi));
    }
    let ordinary: Vec<_> = stayers
        .iter()
        .copied()
        .filter(|m| {
            let i = envelopes.partition_point(|&(lo, _)| lo <= m.lo);
            i == 0 || envelopes[i - 1].1 < m.hi
        })
        .collect();
    let obstacles: Vec<_> = nested.iter().chain(&envelopes).copied().collect();
    let mut runs = compute_stayer_runs(&ordinary, movers, acc, refused, &obstacles);
    for (lo, hi) in envelopes {
        let first = movers.partition_point(|m| m.lo < lo);
        let movers: Vec<_> =
            movers[first..].iter().take_while(|m| m.lo < hi).map(|m| m.key).collect();
        if movers.is_empty() {
            let first = stayers.partition_point(|m| m.lo < lo);
            let keys: BTreeSet<_> =
                stayers[first..].iter().take_while(|m| m.lo < hi).map(|m| m.key).collect();
            runs.push(StayerRun { lo, hi, keys: keys.into_iter().collect() });
        } else {
            holds.spans.push((lo, hi));
            holds.pins.extend(movers);
        }
    }
    runs.sort_unstable_by_key(|run| (run.lo, run.hi));
    (runs, holds)
}

fn usable_enclosure(
    span: &MemberBarrier,
    stayers: &[&MemberUnit],
    movers: &[&MemberUnit],
    nested: &[(u64, u64)],
    barriers: &BTreeSet<MemberBarrier>,
) -> bool {
    let overlaps = |lo, hi| lo < span.hi && span.lo < hi;
    let crosses = |m: &&MemberUnit| overlaps(m.lo, m.hi) && (m.lo < span.lo || span.hi < m.hi);
    !stayers.iter().chain(movers).any(crosses)
        && !nested.iter().any(|&(lo, hi)| overlaps(lo, hi))
        && !barriers.iter().any(|b| {
            overlaps(b.lo, b.hi)
                && (matches!(b.kind, BarrierKind::Unrecognised | BarrierKind::ForeignOpening)
                    || (matches!(b.kind, BarrierKind::Include | BarrierKind::MacroExpansion)
                        && (b.lo < span.lo || span.hi < b.hi)))
        })
}

/// Computes the stayer runs of one `Mixed` namespace opening from its member rows only
/// (design 194r §2.3, `spec/migrate.md` §4.4): no file byte is read.
///
/// A run is a maximal sequence of consecutive stayer rows with, between them, no mover
/// row, no nested opening, no keyless or unnamed unit row, and no barrier row other than
/// `Directive` (a `#define` between two stayers lies inside a run; conditional balance is
/// certified at map). A stayer row inside a barrier span of any other kind, or at a span
/// already refused (`refused`), is in no run; rule H-F then refuses its root. Stayer
/// rows at one range, or overlapping, are one run.
///
/// Runs in `O((S + M + B) log(M + B))` by indexing point obstacles and merged disjoint
/// obstacle intervals before sweeping stayers.
fn compute_stayer_runs(
    stayers: &[&MemberUnit],
    movers: &[&MemberUnit],
    acc: &BlockAcc,
    refused: &BTreeSet<(u64, u64)>,
    nested_spans: &[(u64, u64)],
) -> Vec<StayerRun> {
    let ending = |b: &&MemberBarrier| {
        !matches!(
            b.kind,
            BarrierKind::Directive
                | BarrierKind::ConditionalEnvelope
                | BarrierKind::IncludeEnvelope
                | BarrierKind::MacroEnvelope
        )
    };
    // Stayers a run may hold: not refused, and in no run-ending barrier's span.
    let barrier_spans: Vec<(u64, u64)> = {
        let mut v: Vec<(u64, u64)> = acc
            .barriers
            .iter()
            .filter(ending)
            .filter(|b| b.lo < b.hi)
            .map(|b| (b.lo, b.hi))
            .collect();
        v.sort_unstable();
        merge_spans(v)
    };
    let in_barrier = |m: &MemberUnit| {
        let idx = barrier_spans.partition_point(|&(lo, _)| lo <= m.lo);
        idx > 0 && m.hi <= barrier_spans[idx - 1].1
    };
    let wrappable: Vec<&MemberUnit> = stayers
        .iter()
        .copied()
        .filter(|m| !refused.contains(&(m.lo, m.hi)) && !in_barrier(m))
        .collect();
    if wrappable.is_empty() {
        return Vec::new();
    }

    // Every other row is an obstacle: a point (`lo == hi`) or a non-empty interval.
    let mut points: Vec<u64> = Vec::new();
    let mut raw_spans: Vec<(u64, u64)> = Vec::with_capacity(
        movers.len() + acc.barriers.len() + nested_spans.len() + acc.unnamed.len(),
    );
    let mut obstacle = |lo: u64, hi: u64| {
        if lo == hi {
            points.push(lo);
        } else if lo < hi {
            raw_spans.push((lo, hi));
        }
    };
    for mv in movers {
        obstacle(mv.lo, mv.hi);
    }
    for b in acc.barriers.iter().filter(ending) {
        obstacle(b.lo, b.hi);
    }
    for &(nlo, nhi) in nested_spans {
        obstacle(nlo, nhi);
    }
    for u in &acc.unnamed {
        obstacle(u.lo, u.hi);
    }
    for u in &acc.unkeyed {
        obstacle(u.lo, u.hi);
    }
    points.sort_unstable();
    points.dedup();
    raw_spans.sort_unstable();
    let span_obstacles = merge_spans(raw_spans);

    let mut runs: Vec<StayerRun> = Vec::new();
    let mut cur_lo = wrappable[0].lo;
    let mut cur_hi = wrappable[0].hi;
    let mut cur_keys: BTreeSet<Digest> = BTreeSet::new();
    cur_keys.insert(wrappable[0].key);

    for m in &wrappable[1..] {
        let merges = if m.lo <= cur_hi {
            true
        } else {
            let (gap_lo, gap_hi) = (cur_hi, m.lo);
            // Any point obstacle in `[gap_lo, gap_hi]`.
            let p_idx = points.partition_point(|&p| p < gap_lo);
            let point_between = p_idx < points.len() && points[p_idx] <= gap_hi;
            // Any interval obstacle overlapping `(gap_lo, gap_hi)`.
            let s_idx = span_obstacles.partition_point(|&(_, hi)| hi <= gap_lo);
            let span_between = s_idx < span_obstacles.len() && span_obstacles[s_idx].0 < gap_hi;
            !point_between && !span_between
        };
        if merges {
            cur_hi = cur_hi.max(m.hi);
            cur_keys.insert(m.key);
        } else {
            runs.push(StayerRun { lo: cur_lo, hi: cur_hi, keys: cur_keys.into_iter().collect() });
            cur_lo = m.lo;
            cur_hi = m.hi;
            cur_keys = BTreeSet::new();
            cur_keys.insert(m.key);
        }
    }
    runs.push(StayerRun { lo: cur_lo, hi: cur_hi, keys: cur_keys.into_iter().collect() });
    runs
}

/// Gives the run of a nested opening to the opening around it when the run holds all that
/// the opening's rows record (WP-932, `spec/migrate.md` §4.4): cuts inside such an opening
/// would leave an empty copy of it on the moved side. Works from the innermost opening
/// outwards, so a chain of openings that hold only stayers is released whole.
///
/// Called after rule H-F, so every stayer of an opening with a run is in one. `ordered` is
/// ascending by offset: an opening's nested openings come after it.
fn release_whole_openings(
    ordered: &[(u64, &BlockAcc)],
    enclosing: &[Option<usize>],
    direct_movers: &[Vec<&MemberUnit>],
    nested_spans: &[Vec<(u64, u64)>],
    runs_all: &mut [Vec<StayerRun>],
) {
    let mut released: Vec<Vec<StayerRun>> = vec![Vec::new(); ordered.len()];
    let mut barriers: BTreeMap<usize, RowSpans> = BTreeMap::new();
    for i in (0..ordered.len()).rev() {
        let (open, acc) = ordered[i];
        let mut taken = std::mem::take(&mut released[i]);
        // Nothing to join here, and no one run that could be all of the opening.
        if taken.is_empty() && runs_all[i].len() != 1 {
            continue;
        }
        taken.sort_unstable_by_key(|run| run.lo);
        let rows = rows_beside_runs(acc, &direct_movers[i], &nested_spans[i], &taken);
        if !taken.is_empty() {
            join_released_runs(&mut runs_all[i], taken, acc, &rows);
        }
        let Some(parent) = enclosing[i] else { continue };
        let [run] = runs_all[i].as_slice() else { continue };
        let around = barriers.entry(parent).or_insert_with(|| barrier_rows(ordered[parent].1));
        if can_cut_around(ordered[i], around) && rows.all_within(run.lo, run.hi) {
            let keys = std::mem::take(&mut runs_all[i]).remove(0).keys;
            released[parent].push(StayerRun { lo: open, hi: acc.close_offset, keys });
        }
    }
}

/// Where the moved segment of the macro-written root `r` starts. `first`, its first mover,
/// can be the first row of a nested opening, whose copy on the staying side would then be
/// empty (WP-932): the cut goes before the outermost such opening.
fn first_cut_around(
    first: u64,
    r: usize,
    ordered: &[(u64, &BlockAcc)],
    enclosing: &[Option<usize>],
    nested_spans: &[Vec<(u64, u64)>],
) -> u64 {
    // The innermost opening around the mover: a later one is a tighter one.
    let around = |i: &usize| ordered[*i].1.body_lo <= first && first < ordered[*i].1.body_hi;
    let mut inner = (r..ordered.len()).rev().find(around);
    let mut at = first;
    while let Some(i) = inner.filter(|&i| i != r) {
        let (open, acc) = ordered[i];
        let Some(parent) = enclosing[i] else { break };
        let first_row = acc
            .members
            .iter()
            .map(|m| m.lo)
            .chain(acc.barriers.iter().filter(|b| !is_envelope(b.kind)).map(|b| b.lo))
            .chain(acc.unnamed.iter().map(|u| u.lo))
            .chain(acc.unkeyed.iter().map(|u| u.lo))
            .chain(nested_spans[i].iter().map(|&(lo, _)| lo))
            .min();
        if first_row.is_some_and(|lo| lo < at)
            || !can_cut_around(ordered[i], &barrier_rows(ordered[parent].1))
        {
            break;
        }
        at = open;
        inner = Some(parent);
    }
    at
}

/// Whether cuts can go around an opening: it names no inline namespace, every reading has
/// it at the same bounds, both braces are written in the file, and no barrier of the opening
/// around it (`around`) shares text with it (an inclusion or a macro that writes a part of
/// it).
///
/// One opening of an inline namespace can have the `inline` that another one is written
/// without. Cuts around either could leave the two on different sides.
fn can_cut_around((open, acc): (u64, &BlockAcc), around: &RowSpans) -> bool {
    !acc.inline
        && open < acc.body_lo
        && acc.body_hi < acc.close_offset
        && !acc.bounds_conflict
        && !around.reaches_into(open, acc.close_offset)
}

/// The rows of an opening that write text of their own, with the furthest end so far.
struct RowSpans {
    spans: Vec<(u64, u64)>,
    furthest: Vec<u64>,
}

impl RowSpans {
    fn new(mut spans: Vec<(u64, u64)>) -> Self {
        spans.sort_unstable();
        let furthest = spans
            .iter()
            .scan(0, |end, &(_, hi)| {
                *end = hi.max(*end);
                Some(*end)
            })
            .collect();
        Self { spans, furthest }
    }

    /// Whether a row has text between `lo` and `hi`, or is a point strictly between them.
    fn reaches_into(&self, lo: u64, hi: u64) -> bool {
        let before = self.spans.partition_point(|&(start, _)| start < hi);
        before > 0 && self.furthest[before - 1] > lo
    }

    /// The same, a point at `lo` or `hi` included.
    fn touches(&self, lo: u64, hi: u64) -> bool {
        self.reaches_into(lo, hi)
            || [lo, hi].iter().any(|&at| self.spans.binary_search(&(at, at)).is_ok())
    }

    fn all_within(&self, lo: u64, hi: u64) -> bool {
        self.spans.first().is_none_or(|&(start, _)| lo <= start)
            && self.furthest.last().is_none_or(|&end| end <= hi)
    }
}

/// The barriers of an opening that write text of their own.
fn barrier_rows(acc: &BlockAcc) -> RowSpans {
    let own = acc.barriers.iter().filter(|b| !is_envelope(b.kind));
    RowSpans::new(own.map(|b| (b.lo, b.hi)).collect())
}

/// Every row of an opening that is no stayer, without the nested openings of `taken`, the
/// released runs in ascending order.
fn rows_beside_runs(
    acc: &BlockAcc,
    movers: &[&MemberUnit],
    nested: &[(u64, u64)],
    taken: &[StayerRun],
) -> RowSpans {
    // `nested` lists every depth: what lies inside a released opening went with it.
    let released = |lo: u64, hi: u64| {
        let next = taken.partition_point(|run| run.lo <= lo);
        next > 0 && hi <= taken[next - 1].hi
    };
    let rows = movers
        .iter()
        .map(|m| (m.lo, m.hi))
        .chain(acc.barriers.iter().filter(|b| !is_envelope(b.kind)).map(|b| (b.lo, b.hi)))
        .chain(acc.unnamed.iter().map(|u| (u.lo, u.hi)))
        .chain(acc.unkeyed.iter().map(|u| (u.lo, u.hi)))
        .chain(nested.iter().copied().filter(|&(lo, hi)| !released(lo, hi)));
    RowSpans::new(rows.collect())
}

/// Adds the `taken` runs of released openings to the runs of `acc`, the opening around
/// them. One of them and its neighbour are one run when no row lies between them. A run that
/// is an envelope keeps its own cuts: the map binds them to the envelope's directives.
fn join_released_runs(
    runs: &mut Vec<StayerRun>,
    taken: Vec<StayerRun>,
    acc: &BlockAcc,
    rows: &RowSpans,
) {
    let whole: BTreeSet<(u64, u64)> = taken.iter().map(|run| (run.lo, run.hi)).collect();
    let envelopes: BTreeSet<(u64, u64)> =
        acc.barriers.iter().filter(|b| is_envelope(b.kind)).map(|b| (b.lo, b.hi)).collect();
    runs.extend(taken);
    runs.sort_unstable_by_key(|run| (run.lo, run.hi));
    // Each run, and whether its last part was released or is an envelope.
    let mut joined: Vec<(StayerRun, bool, bool)> = Vec::with_capacity(runs.len());
    for run in std::mem::take(runs) {
        let released = whole.contains(&(run.lo, run.hi));
        let envelope = !released && envelopes.contains(&(run.lo, run.hi));
        if let Some((last, last_released, last_envelope)) = joined.last_mut()
            && (released || *last_released)
            && !envelope
            && !*last_envelope
            && !rows.touches(last.hi, run.lo)
        {
            last.hi = run.hi;
            last.keys.extend(run.keys);
            *last_released = released;
        } else {
            joined.push((run, released, envelope));
        }
    }
    runs.extend(joined.into_iter().map(|(mut run, ..)| {
        run.keys.sort_unstable();
        run.keys.dedup();
        run
    }));
}

/// Whether a barrier only offers checked cuts: it records no text of its own.
fn is_envelope(kind: BarrierKind) -> bool {
    matches!(
        kind,
        BarrierKind::ConditionalEnvelope
            | BarrierKind::IncludeEnvelope
            | BarrierKind::MacroEnvelope
    )
}

/// Merges sorted intervals that overlap or touch into disjoint ones.
fn merge_spans(sorted: Vec<(u64, u64)>) -> Vec<(u64, u64)> {
    let mut out: Vec<(u64, u64)> = Vec::with_capacity(sorted.len());
    for (lo, hi) in sorted {
        if let Some(last) = out.last_mut()
            && lo <= last.1
        {
            last.1 = last.1.max(hi);
        } else {
            out.push((lo, hi));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// `basis_stale` check & reduce-with-basis gate (WP-175 decision 6)

/// Why a round's folded facts or shards disagree with the basis it planned under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BasisStale {
    /// An observer recorded in the basis is absent (or has no shard/facts) in this round.
    ObserverMissing { observer: Digest },
    /// An observer in this round's shards is not in the basis.
    ObserverExtra { observer: Digest },
    /// An observer's preprocessing did not complete (`Facts.pp_complete == false`).
    PreprocessingIncomplete { observer: Digest },
    /// An observer's shard has no section 41 (`consulted`) and must be re-mapped.
    ConsultedMissing { observer: Digest },
    /// An observer's shard was planned under a different/older basis (`consulted.basis`)
    /// that is not known unchanged for its consulted entries and must be re-mapped.
    ConsultedBasisMismatch { observer: Digest, shard_basis: Digest, expected_basis: Digest },
    /// The folded basis differs from the named basis; `first_diff` names the first difference.
    ContentDiffers { first_diff: String },
}

impl fmt::Display for BasisStale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BasisStale::ObserverMissing { observer } => {
                write!(f, "basis_stale: observer {observer} in basis is missing from round")
            }
            BasisStale::ObserverExtra { observer } => {
                write!(f, "basis_stale: observer {observer} in round is not in basis")
            }
            BasisStale::PreprocessingIncomplete { observer } => {
                write!(f, "basis_stale: observer {observer} did not complete preprocessing")
            }
            BasisStale::ConsultedMissing { observer } => {
                write!(f, "basis_stale: observer {observer} shard has no consulted section")
            }
            BasisStale::ConsultedBasisMismatch { observer, shard_basis, expected_basis } => {
                write!(
                    f,
                    "basis_stale: observer {observer} planned under basis {shard_basis}, \
                     expected {expected_basis}"
                )
            }
            BasisStale::ContentDiffers { first_diff } => {
                write!(f, "basis_stale: {first_diff}")
            }
        }
    }
}

/// Result of checking a round against a named basis.
#[derive(Debug)]
pub enum BasisCheckOutcome {
    /// The round's fold matches `expected` exactly; edit-set reduction may proceed.
    Fresh(Box<FoldOutput>),
    /// The basis is stale; reduce yields **no edit set**.
    Stale(BasisStale),
}

/// Checks whether the round's shards reproduce `expected` (`WP-175` decision 6,
/// SF5) while opening each shard exactly once.
///
/// Yields `BasisCheckOutcome::Stale` (no edit set) when:
/// - (a) the fold differs (`basis_stale: <first differing entry>`),
/// - (b) the shards do not cover exactly `expected.observers`,
/// - (c) any observer's preprocessing did not complete, or
/// - (d) any observer lacks section 41 (`consulted`) or was planned under a
///   different basis (`consulted.basis != expected.root_digest()`).
pub fn verify_basis(
    expected: &BasisRoot,
    expected_loader: &dyn BasisPartLoader,
    shards: &dyn Shards,
    blobs: &dyn BlobStore,
    files: &dyn FileSource,
    options: &mut FoldOptions,
) -> Result<BasisCheckOutcome, FoldError> {
    let no_prior: BTreeMap<Digest, (&BasisRoot, &dyn BasisPartLoader)> = BTreeMap::new();
    verify_basis_with_prior(expected, expected_loader, &no_prior, shards, blobs, files, options)
}

/// Like [`verify_basis`], additionally permitting a reused shard whose
/// `consulted.basis` names an older basis in `prior_bases` **iff** none of its
/// consulted keys changed between that older basis and `expected`. A shard
/// planned under an older basis whose consulted keys intersect the changed set
/// — or any shard lacking section 41 — is rejected (`BasisCheckOutcome::Stale`).
///
/// Opens each shard in `shards` at most once.
pub fn verify_basis_with_prior(
    expected: &BasisRoot,
    expected_loader: &dyn BasisPartLoader,
    prior_bases: &BTreeMap<Digest, (&BasisRoot, &dyn BasisPartLoader)>,
    shards: &dyn Shards,
    blobs: &dyn BlobStore,
    _files: &dyn FileSource,
    options: &mut FoldOptions,
) -> Result<BasisCheckOutcome, FoldError> {
    verify_basis_evidence(expected, expected_loader, prior_bases, shards, None, blobs, options)
}

/// Raw survey evidence for observers whose current plans supplied no claims.
#[derive(Clone, Copy)]
pub struct FailedMapSurveys<'a> {
    /// Survey shards in the same selected observer order as the plans.
    pub shards: &'a dyn Shards,
    pub round: u64,
    pub failed: &'a BTreeSet<Digest>,
}

impl fmt::Debug for FailedMapSurveys<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FailedMapSurveys")
            .field("survey_count", &self.shards.len())
            .field("round", &self.round)
            .field("failed", self.failed)
            .finish()
    }
}

/// Verify every observer's contribution to the basis. A failed map supplies
/// the adopted survey facts and inputs. Only successful maps have consulted-entry evidence.
pub fn verify_basis_with_surveys(
    expected: &BasisRoot,
    expected_loader: &dyn BasisPartLoader,
    shards: &dyn Shards,
    surveys: FailedMapSurveys<'_>,
    blobs: &dyn BlobStore,
    options: &mut FoldOptions,
) -> Result<BasisCheckOutcome, FoldError> {
    verify_basis_evidence(
        expected,
        expected_loader,
        &BTreeMap::new(),
        shards,
        Some(surveys),
        blobs,
        options,
    )
}

#[allow(
    clippy::too_many_lines,
    reason = "single-pass shard check covering observer set, preprocessing, section 41 and fold"
)]
fn verify_basis_evidence(
    expected: &BasisRoot,
    expected_loader: &dyn BasisPartLoader,
    prior_bases: &BTreeMap<Digest, (&BasisRoot, &dyn BasisPartLoader)>,
    shards: &dyn Shards,
    surveys: Option<FailedMapSurveys<'_>>,
    blobs: &dyn BlobStore,
    options: &mut FoldOptions,
) -> Result<BasisCheckOutcome, FoldError> {
    validate_options(options)?;
    let expected_id = expected.root_digest();

    // Single pass over shards: open each shard ONCE, checking observer errors (`09` §3.1),
    // observer coverage, facts section, preprocessing completeness and section 41 (`consulted`).
    let mut observers: BTreeSet<Digest> = BTreeSet::new();
    let mut incomplete_observers: BTreeSet<Digest> = BTreeSet::new();
    let mut blob_counts: BTreeMap<Digest, (u64, u32)> = BTreeMap::new();
    let mut observer_blobs: Vec<Vec<u32>> = Vec::with_capacity(shards.len());
    let mut observer_ids: Vec<Digest> = Vec::with_capacity(shards.len());
    let mut owned_inputs: Vec<Vec<Vec<u8>>> = Vec::with_capacity(shards.len());
    let mut errored_observers: Vec<ObserverError> = Vec::new();
    let mut next_blob_idx: u32 = 0;
    let mut total_blob_refs: u64 = 0;
    let (mut shard_opens, mut refused) = (0u64, false);
    let mut consulted_missing: Option<Digest> = None;
    let mut consulted_mismatch: Option<(Digest, Digest)> = None;
    let mut prior_diff_cache: HashMap<Digest, BTreeSet<Digest>> = HashMap::new();

    for i in 0..shards.len() {
        let obs = shards.observer(i);
        let survey = surveys.filter(|s| s.failed.contains(&obs));
        let source = if let Some(survey) = survey {
            if i >= survey.shards.len() || survey.shards.observer(i) != obs {
                return Err(FoldError::BadShard {
                    observer: obs,
                    detail: "round-zero survey fallback does not match the selected observer"
                        .to_owned(),
                });
            }
            survey.shards
        } else {
            shards
        };
        shard_opens += 1;
        let raw = source.open(i).map_err(|detail| FoldError::BadShard { observer: obs, detail })?;
        let Some(bytes) = raw else {
            if expected.observers.binary_search(&obs).is_ok() {
                return Ok(BasisCheckOutcome::Stale(BasisStale::ObserverMissing { observer: obs }));
            }
            return Err(FoldError::MissingObserver {
                observer: obs,
                detail: "no shard present".to_owned(),
            });
        };
        let shard = Shard::from_bytes(&bytes)
            .map_err(|e| FoldError::BadShard { observer: obs, detail: e.to_string() })?;
        if shard.observer != obs {
            return Err(FoldError::BadShard {
                observer: obs,
                detail: format!("shard header names observer {}", shard.observer),
            });
        }
        if shard.phase != Phase::Map {
            return Err(FoldError::BadShard {
                observer: obs,
                detail: "shard phase is not map".to_owned(),
            });
        }
        if survey.is_some_and(|survey| shard.round != survey.round) {
            return Err(FoldError::BadShard {
                observer: obs,
                detail: "survey fallback is not from the adopted survey round".to_owned(),
            });
        }
        // The plan was made without it too, so it is no observer of the basis.
        if PlanGap::of_observer(options, shards, i, &shard).is_some() {
            refused = true;
            continue;
        }
        if shard.outcome.status != Status::Ok || shard.outcome.errors > 0 {
            let file = observer_error_file(shards, i, &shard, obs);
            errored_observers.push(ObserverError {
                observer: obs,
                file,
                errors: shard.outcome.errors,
                first_error: refused_unit::words(&shard.outcome.message).to_owned(),
            });
            continue;
        }
        let Some(facts) = shard.facts else {
            if expected.observers.binary_search(&obs).is_ok() {
                return Ok(BasisCheckOutcome::Stale(BasisStale::ObserverMissing { observer: obs }));
            }
            return Err(FoldError::MissingObserver {
                observer: obs,
                detail: "shard has no facts section".to_owned(),
            });
        };
        if facts.rule != options.rule {
            return Err(FoldError::RuleMismatch { observer: obs });
        }
        if !observers.insert(obs) {
            return Err(FoldError::BadShard {
                observer: obs,
                detail: "duplicate observer in shard list".to_owned(),
            });
        }
        if !facts.pp_complete {
            incomplete_observers.insert(obs);
        } else if survey.is_none() {
            // Check section 41 (`consulted`) and `consulted.basis` (SF5).
            match shard.consulted {
                None => {
                    if consulted_missing.is_none() {
                        consulted_missing = Some(obs);
                    }
                }
                Some(c) if c.basis == expected_id => {}
                Some(c) => {
                    let reused_valid = if let Some(&(old_root, old_loader)) =
                        prior_bases.get(&c.basis)
                    {
                        let changed = match prior_diff_cache.entry(c.basis) {
                            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                            std::collections::hash_map::Entry::Vacant(e) => {
                                let diff = changed_basis_entries(
                                    old_root,
                                    old_loader,
                                    expected,
                                    expected_loader,
                                )
                                .map_err(|detail| FoldError::BadShard { observer: obs, detail })?;
                                e.insert(diff)
                            }
                        };
                        !c.keys.iter().any(|k| changed.contains(k))
                    } else {
                        false
                    };
                    if !reused_valid && consulted_mismatch.is_none() {
                        consulted_mismatch = Some((obs, c.basis));
                    }
                }
            }
        }
        let mut obs_ids = Vec::with_capacity(facts.blobs.len());
        for b in facts.blobs {
            let entry = blob_counts.entry(b).or_insert_with(|| {
                let id = next_blob_idx;
                next_blob_idx = next_blob_idx.saturating_add(1);
                (0, id)
            });
            entry.0 += 1;
            obs_ids.push(entry.1);
            total_blob_refs += 1;
        }
        observer_blobs.push(obs_ids);
        observer_ids.push(obs);
        note_owned_inputs(options, shard.inputs.as_ref(), obs, &mut owned_inputs)?;
    }

    if !errored_observers.is_empty() {
        errored_observers
            .sort_by(|a, b| a.file.cmp(&b.file).then_with(|| a.observer.cmp(&b.observer)));
        return Err(FoldError::ObserverErrors { observers: errored_observers });
    }

    // Check (b): exact observer coverage.
    for &obs in &expected.observers {
        if !observers.contains(&obs) {
            return Ok(BasisCheckOutcome::Stale(BasisStale::ObserverMissing { observer: obs }));
        }
    }
    for &obs in &observers {
        if expected.observers.binary_search(&obs).is_err() {
            return Ok(BasisCheckOutcome::Stale(BasisStale::ObserverExtra { observer: obs }));
        }
    }

    // Check (c): incomplete preprocessing in any observer.
    if let Some(&observer) = incomplete_observers.first() {
        return Ok(BasisCheckOutcome::Stale(BasisStale::PreprocessingIncomplete { observer }));
    }

    // Check (d) (SF5): section 41 present and valid for `expected`.
    if let Some(observer) = consulted_missing {
        return Ok(BasisCheckOutcome::Stale(BasisStale::ConsultedMissing { observer }));
    }
    if let Some((observer, shard_basis)) = consulted_mismatch {
        return Ok(BasisCheckOutcome::Stale(BasisStale::ConsultedBasisMismatch {
            observer,
            shard_basis,
            expected_basis: expected_id,
        }));
    }

    // Fold the round's facts without re-opening any shard.
    let summary = Pass1Summary {
        observers,
        incomplete_observers,
        blob_counts,
        observer_blobs,
        observer_ids,
        owned_inputs,
        total_blob_refs,
        shard_opens,
        refused,
    };
    let folded = fold_from_summary(summary, blobs, options)?;

    // Check (a): compare folded basis with expected basis.
    if folded.root_digest == expected_id {
        return Ok(BasisCheckOutcome::Fresh(Box::new(folded)));
    }

    let first_diff =
        first_basis_diff(expected, expected_loader, &folded.basis, &folded.parts_bytes);
    Ok(BasisCheckOutcome::Stale(BasisStale::ContentDiffers { first_diff }))
}

fn first_basis_diff(
    old_root: &BasisRoot,
    old_loader: &dyn BasisPartLoader,
    new_root: &BasisRoot,
    new_loader: &dyn BasisPartLoader,
) -> String {
    if old_root.rule != new_root.rule {
        return "rule differs".to_owned();
    }
    if old_root.policy != new_root.policy {
        return "policy differs".to_owned();
    }
    if old_root.observers != new_root.observers {
        return "observer list differs".to_owned();
    }
    if old_root.stay_set != new_root.stay_set {
        if let (Ok(ob), Ok(nb)) =
            (old_loader.load_part(&old_root.stay_set), new_loader.load_part(&new_root.stay_set))
            && let (Ok(os), Ok(ns)) = (StaySetPart::from_bytes(&ob), StaySetPart::from_bytes(&nb))
        {
            let all_keys: BTreeSet<Digest> =
                os.entries.iter().chain(ns.entries.iter()).map(|e| e.key).collect();
            for k in all_keys {
                if os.get(&k) != ns.get(&k) {
                    return format!("stay_set entry {k} differs");
                }
            }
            if os.kept != ns.kept {
                return "stay_set kept list differs".to_owned();
            }
            if os.local_kept != ns.local_kept {
                return "stay_set local_kept list differs".to_owned();
            }
        }
        return "stay_set part differs".to_owned();
    }
    if old_root.residents != new_root.residents {
        if let (Ok(ob), Ok(nb)) =
            (old_loader.load_part(&old_root.residents), new_loader.load_part(&new_root.residents))
            && let (Ok(or), Ok(nr)) =
                (ResidentsPart::from_bytes(&ob), ResidentsPart::from_bytes(&nb))
        {
            let all: BTreeSet<Digest> =
                or.existing.iter().chain(nr.existing.iter()).copied().collect();
            for k in all {
                if (or.existing.binary_search(&k).is_ok())
                    != (nr.existing.binary_search(&k).is_ok())
                {
                    return format!("resident {k} differs");
                }
            }
            let all_local: BTreeSet<&LocalResident> =
                or.existing_local.iter().chain(nr.existing_local.iter()).collect();
            for lr in all_local {
                if (or.existing_local.binary_search(lr).is_ok())
                    != (nr.existing_local.binary_search(lr).is_ok())
                {
                    return format!(
                        "local resident {} in {} differs",
                        lr.key,
                        String::from_utf8_lossy(&lr.file)
                    );
                }
            }
        }
        return "residents part differs".to_owned();
    }
    if old_root.pins != new_root.pins {
        return "pins part differs".to_owned();
    }
    let all_files: BTreeSet<&[u8]> =
        old_root.files.iter().chain(new_root.files.iter()).map(|f| f.file.as_slice()).collect();
    for file in all_files {
        let op = old_root.file_part(file);
        let np = new_root.file_part(file);
        if op != np {
            return format!("file {} basis part differs", String::from_utf8_lossy(file));
        }
    }
    if old_root.extensions != new_root.extensions {
        let all_kinds: BTreeSet<u64> =
            old_root.extensions.iter().chain(new_root.extensions.iter()).map(|e| e.kind).collect();
        for kind in all_kinds {
            if old_root.extension(kind) != new_root.extension(kind) {
                return format!("root extension kind {kind} differs");
            }
        }
        return "root extensions differ".to_owned();
    }
    "basis digest differs".to_owned()
}

// ---------------------------------------------------------------------------
// Consulted-entry diff & observer remapping (WP-175 decision 7)

/// Computes the set of consulted-entry digests whose value changed between
/// `old_root` and `new_root`.
#[allow(
    clippy::too_many_lines,
    reason = "diffs stay-set, residents, pins, file blocks, and extensions across two bases"
)]
pub fn changed_basis_entries(
    old_root: &BasisRoot,
    old_loader: &dyn BasisPartLoader,
    new_root: &BasisRoot,
    new_loader: &dyn BasisPartLoader,
) -> Result<BTreeSet<Digest>, String> {
    let mut changed = BTreeSet::new();

    if old_root.stay_set != new_root.stay_set {
        let old_s = load_stay(old_loader, &old_root.stay_set)?;
        let new_s = load_stay(new_loader, &new_root.stay_set)?;
        let all_keys: BTreeSet<Digest> =
            old_s.entries.iter().chain(new_s.entries.iter()).map(|e| e.key).collect();
        for k in all_keys {
            if old_s.get(&k) != new_s.get(&k) {
                changed.insert(consult_stay_key(&k));
            }
        }
        let all_lk: BTreeSet<LocalResident> =
            old_s.local_kept.iter().chain(new_s.local_kept.iter()).cloned().collect();
        for lr in all_lk {
            if (old_s.local_kept.binary_search(&lr).is_ok())
                != (new_s.local_kept.binary_search(&lr).is_ok())
            {
                changed.insert(consult_stay_key(&local_unit_key(&lr.key, &lr.file)));
            }
        }
    }

    if old_root.residents != new_root.residents {
        let old_r = load_residents(old_loader, &old_root.residents)?;
        let new_r = load_residents(new_loader, &new_root.residents)?;
        let all_pub: BTreeSet<Digest> =
            old_r.existing.iter().chain(new_r.existing.iter()).copied().collect();
        for k in all_pub {
            if (old_r.existing.binary_search(&k).is_ok())
                != (new_r.existing.binary_search(&k).is_ok())
            {
                changed.insert(consult_resident_key(&k));
            }
        }
        let all_local: BTreeSet<LocalResident> =
            old_r.existing_local.iter().chain(new_r.existing_local.iter()).cloned().collect();
        for lr in all_local {
            if (old_r.existing_local.binary_search(&lr).is_ok())
                != (new_r.existing_local.binary_search(&lr).is_ok())
            {
                changed.insert(consult_resident_local_key(&lr.key, &lr.file));
            }
        }
    }

    if old_root.pins != new_root.pins {
        let old_p = load_pins(old_loader, &old_root.pins)?;
        let new_p = load_pins(new_loader, &new_root.pins)?;
        let all_pins: BTreeSet<Digest> =
            old_p.pins.iter().chain(new_p.pins.iter()).copied().collect();
        for k in all_pins {
            if (old_p.pins.binary_search(&k).is_ok()) != (new_p.pins.binary_search(&k).is_ok()) {
                changed.insert(consult_pin_key(&k));
            }
        }
    }

    let all_files: BTreeSet<&[u8]> =
        old_root.files.iter().chain(new_root.files.iter()).map(|f| f.file.as_slice()).collect();
    for file in all_files {
        let op = old_root.file_part(file);
        let np = new_root.file_part(file);
        if op == np {
            continue;
        }
        let old_fp = op.map(|d| load_file_part(old_loader, &d)).transpose()?;
        let new_fp = np.map(|d| load_file_part(new_loader, &d)).transpose()?;

        let mut offsets: BTreeSet<u64> = BTreeSet::new();
        if let Some(fp) = &old_fp {
            offsets.extend(fp.blocks.iter().map(|b| b.open_offset));
        }
        if let Some(fp) = &new_fp {
            offsets.extend(fp.blocks.iter().map(|b| b.open_offset));
        }
        for off in offsets {
            let ob = old_fp.as_ref().and_then(|fp| fp.block(off));
            let nb = new_fp.as_ref().and_then(|fp| fp.block(off));
            if ob != nb {
                changed.insert(consult_block_key(file, off));
            }
        }

        let mut ext_kinds: BTreeSet<u64> = BTreeSet::new();
        if let Some(fp) = &old_fp {
            ext_kinds.extend(fp.extensions.iter().map(|e| e.kind));
        }
        if let Some(fp) = &new_fp {
            ext_kinds.extend(fp.extensions.iter().map(|e| e.kind));
        }
        for kind in ext_kinds {
            let oe = old_fp.as_ref().and_then(|fp| fp.extension(kind));
            let ne = new_fp.as_ref().and_then(|fp| fp.extension(kind));
            if oe != ne {
                changed.insert(consult_file_ext_key(file, kind));
            }
        }
    }

    if old_root.extensions != new_root.extensions {
        let all_kinds: BTreeSet<u64> =
            old_root.extensions.iter().chain(new_root.extensions.iter()).map(|e| e.kind).collect();
        for kind in all_kinds {
            if old_root.extension(kind) != new_root.extension(kind) {
                changed.insert(consult_root_ext_key(kind));
            }
        }
    }

    Ok(changed)
}

/// Returns the sorted list of observers whose consulted-entry list intersects
/// the entries that changed between `old_root` and `new_root` (`WP-175`
/// decision 7).
///
/// An observer whose `Consulted.basis` is not `old_root.root_digest()` is also
/// included (it did not plan under `old_root`).
pub fn observers_to_remap(
    old_root: &BasisRoot,
    old_loader: &dyn BasisPartLoader,
    new_root: &BasisRoot,
    new_loader: &dyn BasisPartLoader,
    consulted: &[(Digest, Consulted)],
) -> Result<Vec<Digest>, String> {
    let old_id = old_root.root_digest();
    let changed = changed_basis_entries(old_root, old_loader, new_root, new_loader)?;
    let mut remap: BTreeSet<Digest> = BTreeSet::new();
    for (observer, c) in consulted {
        if c.basis != old_id || c.keys.iter().any(|k| changed.contains(k)) {
            remap.insert(*observer);
        }
    }
    Ok(remap.into_iter().collect())
}

fn load_stay(loader: &dyn BasisPartLoader, digest: &Digest) -> Result<StaySetPart, String> {
    let bytes = loader.load_part(digest)?;
    if content_digest(&bytes) != *digest {
        return Err(format!("stay_set part {digest} hash mismatch"));
    }
    StaySetPart::from_bytes(&bytes).map_err(|e| format!("stay_set part: {e}"))
}

fn load_residents(loader: &dyn BasisPartLoader, digest: &Digest) -> Result<ResidentsPart, String> {
    let bytes = loader.load_part(digest)?;
    if content_digest(&bytes) != *digest {
        return Err(format!("residents part {digest} hash mismatch"));
    }
    ResidentsPart::from_bytes(&bytes).map_err(|e| format!("residents part: {e}"))
}

fn load_pins(loader: &dyn BasisPartLoader, digest: &Digest) -> Result<PinsPart, String> {
    let bytes = loader.load_part(digest)?;
    if content_digest(&bytes) != *digest {
        return Err(format!("pins part {digest} hash mismatch"));
    }
    PinsPart::from_bytes(&bytes).map_err(|e| format!("pins part: {e}"))
}

fn load_file_part(loader: &dyn BasisPartLoader, digest: &Digest) -> Result<FileBasisPart, String> {
    let bytes = loader.load_part(digest)?;
    if content_digest(&bytes) != *digest {
        return Err(format!("file basis part {digest} hash mismatch"));
    }
    FileBasisPart::from_bytes(&bytes).map_err(|e| format!("file basis part: {e}"))
}
