//! The `edits` section, id 17 of a map shard (`spec/edits.md` §4): what
//! one run of a transform over one observer produced. Work package WP-060.
//!
//! Plain data, and [`Edits::normalise`], which a producer calls to put
//! its records in the form §4.7 requires. The binary and JSON forms and
//! the invariants are in `formats` (`spec/landed/edits/WP-060.md`).

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::editset::InsertSite;
use crate::keys::Rule;
use crate::{Digest, FileRef};

/// An entity's key id in an observer (`spec/digest.md` §3).
pub type KeyId = Digest;

/// The scheme of the section this crate reads and writes (§4).
pub const SCHEME: u64 = 1;

/// The note of a refused claim with an offer beside it because its lookup had no
/// answer (WP-885). The write chosen for a macro argument takes that claim's record.
pub const OFFERED_NOTE: &[u8] = b"offered: lookup_unanswered";

/// The note of an edit no observer claims (`spec/edits.md` §8.4, WP-947): in a
/// closed world, of a place every reader's preprocessor dropped.
pub const UNJUDGED_NOTE: &[u8] = b"unjudged: compiled in no build";

/// The note of an edit of a macro argument that a macro also pastes
/// (`spec/edits.md` §2.2, WP-1102).
pub const PASTED_NOTE: &[u8] = b"pasted: a macro makes another token of it";

/// A range of one of the section's `files` (§4): `file` is an index into
/// them; `lo <= hi <=` the file's size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    pub file: u64,
    pub lo: u64,
    pub hi: u64,
}

/// What a subject is to the transform (§4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// The request names it (§9.1).
    Seed = 0,
    /// It must change if an entity it is linked to does (§9.2).
    Candidate = 1,
    /// Its key changes because of the entities in `of` (§9.2).
    Follower = 2,
}

/// The bits of `Subject::flags` (§4.1). Bits above 3 are 0.
pub mod subject_flags {
    /// Some declaration of the entity is in a read-only file.
    pub const READ_ONLY: u64 = 1;
    /// The transform cannot change an entity of this kind (§9.5).
    pub const UNSUPPORTED: u64 = 2;
    /// The scope already declares the new name (§9.5).
    pub const NAME_TAKEN: u64 = 4;
    /// The entity is referenced where the transform cannot find the name (§9.5).
    pub const UNREACHABLE: u64 = 8;
    /// Every bit that may be set.
    pub const ALL: u64 = 15;
}

/// An entity the transform is about, as far as this observer sees it (§4.1).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Subject {
    /// The entity's key id in this observer, with no rules.
    pub id: KeyId,
    /// The rule that undoes what the transform does to the entity's key
    /// (`spec/verify.md` §2.1); absent if its key does not change.
    pub rule: Option<Rule>,
    pub role: Role,
    /// For a follower: the entities it follows; sorted, not empty. Else empty.
    pub of: Vec<KeyId>,
    /// [`subject_flags`].
    pub flags: u64,
    /// The entity as a person would write it; for reports only.
    pub display: String,
}

/// Two subjects that change together or not at all (§4.1): `a < b`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Link {
    pub a: KeyId,
    pub b: KeyId,
}

/// What a claim says of its bytes (§4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stance {
    /// These bytes become the text of `pieces`.
    Replace = 0,
    /// These bytes denote something the transform must not change.
    Keep = 1,
    /// These bytes would have to change and cannot.
    Refuse = 2,
    /// These bytes may denote a subject; this observer cannot tell.
    Unresolved = 3,
}

/// A part of a replacement (§4.2, `spec/api.md` §7.1). Tags 0, 1, 2, 3, 4.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Piece {
    /// Its bytes; not empty.
    Literal(Vec<u8>),
    /// The text of the range in the result of the run; `lo < hi`.
    Copy(Place),
    /// `text`, written as a name meant to denote the entity `key`; `text`
    /// not empty.
    Spelled { key: KeyId, text: Vec<u8> },
    /// `text`, one plain identifier (`spec/api.md` §6.1 rule 1), written
    /// as a name; with `key`, at a reference to an entity declared renamed
    /// to `text`, meant to denote that entity (`spec/api.md` §7.2). Added
    /// by WP-132.
    Identifier { text: Vec<u8>, key: Option<KeyId> },
    /// `text`, one plain identifier (`spec/api.md` §6.1 rule 1), written as
    /// a dependent name that was spelled `was` (another plain identifier,
    /// `text != was`). Carries no key and gives no spelled-entity obligation;
    /// each landing derives a declared token (`spec/landed/edits/WP-154.md`
    /// §5.2). Added by WP-154.
    Dependent { text: Vec<u8>, was: Vec<u8> },
}

/// `text`, the spelling of a name, as what stands before its last identifier and that
/// identifier. The second is empty if `text` does not end with one.
pub fn split_name(mut text: Vec<u8>) -> (Vec<u8>, Vec<u8>) {
    let part = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$' | 0x80..);
    let at = text.iter().rposition(|b| !part(b)).map_or(0, |at| at + 1);
    let name = text.get(at).is_some_and(|b| !b.is_ascii_digit());
    let name = if name { text.split_off(at) } else { Vec::new() };
    (text, name)
}

/// Why a claim refuses (§2.3, §4.2), or why an `unresolved` claim was left
/// (`OutcomeOnly`). `None` for `Replace` and `Keep`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reason {
    None = 0,
    MacroBody = 1,
    Pasted = 2,
    Crossing = 3,
    NotAFile = 4,
    NotOwned = 5,
    FileRecoded = 6,
    NotPlain = 7,
    MixedSet = 8,
    MixedInstances = 9,
    /// The range holds a directive or part of a skipped group (§2.3).
    /// Added by WP-068.
    Directive = 10,
    /// A dependent name that an instantiation the observer made binds to a
    /// subject, under a request whose `dependent` is `refuse` (§9.4).
    /// Added by WP-139, item 8: `mixed_instances` is the name some
    /// instantiations bind to a subject and some to another declaration.
    Instantiated = 11,
    // 12 is unlisted: an interim build gave it to `no_holder`, removed
    // before any release; no value gets two meanings (§4.2). 13 is
    // retired (WP-1021).
    /// A dependent name edited on instances would be captured in an
    /// instantiation by a non-subject declaration named like the new name
    /// (§9.4). Added by WP-152, without a change of version.
    CapturedAtInstance = 14,
    /// A written reference to a subject in a syntactic role the rename's
    /// table does not serve for that target kind (§9.3, §9.5). Added by
    /// WP-149, without a change of version.
    UnsupportedRole = 15,
    /// A dependent name whose rows all bind a subject, of which some row has
    /// no witness in this observer (`spec/landed/edits/WP-154.md` §5.2). The
    /// one reason a claim of stance `unresolved` may carry. Added by WP-154.
    OutcomeOnly = 16,
    /// A namespace block or included header is split across `#include`
    /// boundaries or read under disagreeing views (`09-namespace-migration.md`
    /// §5.3). Added by WP-193.
    IncludeSplit = 24,
    /// A multi-component `--to` tail cannot be written directly onto an
    /// `inline` or attributed namespace opening (`inline namespace a::b` and
    /// `namespace [[attr]] a::b` are ill-formed in C++). Added by WP-193.
    NestedOpening = 25,
    /// A namespace opening holds a unit under `from` with no unit key
    /// (`09-namespace-migration.md` §5.3, WP-175 FR10). Added by WP-193.
    UnkeyedUnit = 26,
    /// The root opening being renamed and a declaration of the destination
    /// namespace that some observer sees disagree on `inline`
    /// (`09-namespace-migration.md` §5.3, the root form). Added by WP-193
    /// fix round 2.
    InlineMismatch = 27,
    /// Renaming the opening declares a prefix of the destination in a scope
    /// where its name would also be found as another declaration, or would
    /// hide one, so a name that resolves today becomes ambiguous or resolves
    /// to the new namespace (`spec/migrate.md` §4.6, `to_ambiguous`). Added by
    /// WP-193 fix round 4.
    ToAmbiguous = 28,
    // 29 is reserved (`inline_unknown`, WP-193 package K1 to WP-298): Kiln records
    // whether each opening is written `inline` (WP-3850), so it is never unknown.
    // Not reused.
    // 30 is reserved (`content_key_split`, WP-232 fix rounds 1 and 2): a content-key
    // collision is a fold error now (design 232r §5.5). Not reused.
    /// A root opening the plan would rename holds a stayer that no stayer run
    /// covers, so the rename would move what must stay (rule H-F, design 195-Ka
    /// §2.2; `migrate.md` §4.4). The fold's `BlockRefusalKind::StayNotHonoured`,
    /// pinning the root's subtree movers. Added by WP-252 (31: design 195-Ka
    /// named 30, which is reserved).
    StayNotHonoured = 31,
    // 32 to 39 are WP-194's (wraps, design 195-Ka K6a).
    /// A written name whose route Kiln's records do not show whole (P0
    /// `unseen`, `spec/migrate.md` §11.3, RQ-16); its cause is counted as
    /// `m4.rq.unseen.<cause>`. Added by WP-249 (195-K K2).
    RouteUnseen = 40,
    /// A written name whose found declarations are on more than one side (P0
    /// `split`): no one spelling keeps them all (`migrate.md` §11.9). Added by
    /// WP-249.
    FoundSplit = 41,
    /// A written name whose found declarations are on one side, held by no one
    /// namespace (P0 `view_split`): its view is undefined (§11.3). Added by
    /// WP-249.
    ViewSplit = 42,
    /// A declaring elaborated-type-specifier (class T) whose spelling would have
    /// to change: a qualified one declares nothing, so it is never qualified
    /// (RQ-5; Kiln RQ1, RQ2). Added by WP-249.
    TagDeclares = 43,
    /// The proposed spelling is not admitted (`migrate.md` §11.5): its path does
    /// not name the target namespace, or the name is not on the respellable
    /// list (interim, until Kiln KR-4/KR-5). Added by WP-249.
    SpellRejected = 44,
    /// The target view's path holds an inline namespace the written name did not
    /// write: any spelling would write past it, and whether a shorter one names
    /// the same set is lookup (Kiln KR-5), so it is refused (R4, `migrate.md`
    /// §11.5). Added by WP-249.
    InlineView = 45,
    /// The target view's path holds an unnamed namespace, which no spelling can
    /// write (R4, `migrate.md` §11.4). Added by WP-249.
    UnnamedView = 46,
    /// The name is trusted through a using-declaration whose own claim this plan
    /// declines (A-applied, RQ-24, `migrate.md` §11.8). Added by WP-249.
    ShadowDeclined = 47,
    /// The written name's file text holds something other than its tokens, `::`
    /// and whitespace between them (a comment, a line splice): a respelling of
    /// the whole name would drop it (`migrate.md` §11.5, interim until Kiln
    /// records the name's trivia). Added by WP-249 fix round 1.
    CommentInName = 48,
    /// A using-directive needs evidence about prior lexical openings of its
    /// nominated namespace, beyond the observer's direct-member sample (WP-319).
    DirectiveVisibilityUnknown = 49,
    /// A new leading global qualifier on a function or variable declarator
    /// lacks exact-site placement evidence (WP-323).
    DeclaratorPlacementUnknown = 50,
    /// The landings of one name written in a macro argument need different
    /// text in one observer, also when rooted: no one spelling of the written
    /// bytes is right for every use of the argument (`migrate.md` §11.8, design
    /// macro-sites §1.3 rule 4). Added by WP-366.
    UsesDisagree = 51,
    /// A staying declared-only (`S2:declared_only`) external-linkage entity's
    /// mangled linkage identity would change under the plan because a type or
    /// template argument in its signature moves, breaking linkage against an
    /// unseen provider. Pins the moving entities that change its identity.
    LinkageIdentity = 52,
}

/// The bits of `Claim::tiers` (§2.2, §4.2): bit t for tier t, bit 4 for X.
pub mod tiers {
    pub const T0: u64 = 1;
    pub const T1: u64 = 2;
    pub const T2: u64 = 4;
    pub const T3: u64 = 8;
    pub const X: u64 = 16;
    /// Every bit that may be set.
    pub const ALL: u64 = 31;
}

/// The outermost macro invocation a claim's bytes are an argument of or
/// were produced by (§4.2).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MacroSite {
    /// Offset, in the claim's file, of the invocation's name token.
    pub name_start: u64,
    /// That macro's name.
    pub name: Vec<u8>,
}

/// A claim on bytes of a file (§4.2).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Claim {
    /// Index into the section's `files`.
    pub file: u64,
    pub lo: u64,
    /// `lo <= hi <=` the file's size; `lo < hi` for `Replace`.
    pub hi: u64,
    pub stance: Stance,
    /// The replacement; empty unless the stance is `Replace`.
    pub pieces: Vec<Piece>,
    /// The subjects the bytes denote here; sorted, no two equal.
    pub subjects: Vec<KeyId>,
    pub reason: Reason,
    /// [`tiers`]: the tiers the claim was derived at.
    pub tiers: u64,
    /// Absent if `tiers` is bit 0 alone. `macro` in the spec.
    pub macro_site: Option<MacroSite>,
    /// Times this observer derived the claim; at least 1.
    pub votes: u64,
    /// Shown beside the edit in reports; sorted, no two equal.
    pub notes: Vec<Vec<u8>>,
}

/// Which neighbouring token an insertion binds to (`spec/edits.md` §4.2,
/// `docs/design/09-namespace-migration.md` §5.4).
///
/// Ordered `After` before `Before`: at one offset, insertions bound to the
/// token before the offset are written before those bound to the token
/// after it (§7.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// Binds to a token ending at or before `at`.
    After = 0,
    /// Binds to a token starting at or after `at`.
    Before = 1,
}

/// What an insertion claim says at its insertion site (§4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InsertStance {
    /// Write `pieces` at `at`.
    Insert = 0,
    /// No insertion may land at this site.
    Keep = 1,
    /// An insertion would be needed here and cannot be made.
    Refuse = 2,
    /// This observer cannot tell.
    Unresolved = 3,
}

/// The byte range `[lo, hi)` of the token an insertion binds to, in the
/// insertion's file (`lo < hi <=` the file's size; §4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenRange {
    pub lo: u64,
    pub hi: u64,
}

/// A claim at an insertion site `(file, at, side, rank)` (§4.2, WP-174).
///
/// Stored in the shard's `insertions` section (id 38, `spec/model.md` §8)
/// alongside `edits` (id 32) so that shards without insertions keep their
/// exact bytes and content ids.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InsertClaim {
    /// Index into `Edits::files`.
    pub file: u64,
    /// File byte offset (`lo = hi = at <=` the file's size).
    pub at: u64,
    /// Which neighbouring token the text binds to.
    pub side: Side,
    /// Order among insertions at one `(file, at, side)`.
    pub rank: u32,
    pub stance: InsertStance,
    /// The bound token's range in `file`; present iff `stance == Insert`.
    /// When `side == Before`: `at <= token.lo`; when `side == After`:
    /// `token.hi <= at`.
    pub token: Option<TokenRange>,
    /// The inserted text; non-empty for `Insert`, empty for other stances.
    pub pieces: Vec<Piece>,
    /// The subjects this claim serves; sorted, no two equal.
    pub subjects: Vec<KeyId>,
    /// `Reason::None` unless `stance == Refuse`.
    pub reason: Reason,
    /// [`tiers`]: tier 0 alone (`tiers::T0`) for `Insert`, `Keep` and
    /// `Unresolved`; any valid tier bits for `Refuse`.
    pub tiers: u64,
    /// Absent if `tiers` is bit 0 alone. `macro` in the spec.
    pub macro_site: Option<MacroSite>,
    /// Times this observer derived the claim; at least 1.
    pub votes: u64,
    /// Shown beside the edit in reports; sorted, no two equal.
    pub notes: Vec<Vec<u8>>,
}

/// One member of an atomic group that involves an insertion (§4.4, WP-174):
/// either a `replace` claim/edit or an `insert` claim/edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GroupMember {
    /// Index into `Edits::claims` (or `EditSet::edits`).
    Replace(u64),
    /// Index into `Edits::insertions` (or `EditSet::insertions.edits`).
    Insert(u64),
}

/// Site key of a refusal's pin set (`spec/migrate.md` §8, WP-193).
///
/// Ordered `Range` before `Insert`, then by the site's natural order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PinSite {
    /// A range-claim site `(file, lo, hi)` (`edits.claims` / `EditSet.refusals`).
    Range(Place),
    /// An insertion site `(file, at, side, rank)` (`edits.insertions` / `EditSet.insertions.refusals`).
    Insert(InsertSite),
}

/// Pin set attached to one refused site (`docs/design/09-namespace-migration.md`
/// §11.3, `spec/migrate.md` §8; WP-193).
///
/// Carried in shard section **46** (`pins`) and edit-set section **EDTS 3** (`pins`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PinEntry {
    /// The refused site's key.
    pub site: PinSite,
    /// Strictly ascending pre-image entity keys (`KeyId`) whose staying would
    /// cure the refusal; empty means `pin none` (`09` §11.3).
    pub pins: Vec<KeyId>,
    /// Strictly ascending, not empty, none `none` or `outcome_only`: every
    /// reason a refusal at the site was given, by any refusing claim of any
    /// observer, so a site refused for two reasons says both (WP-193 FR2, N-B2).
    pub reasons: Vec<Reason>,
}

/// How much a report matters (§4.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Note = 0,
    Review = 1,
    Error = 2,
}

/// A report of the run (§4.5). The derived order is the section's:
/// `(place, severity, message, attached)`, an absent place first.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Report {
    /// Absent: the subject unit as a whole.
    pub place: Option<Place>,
    pub severity: Severity,
    pub message: Vec<u8>,
    /// The place is the nearest the producer could name, not the place
    /// meant (`spec/api.md` §7.4 rule 3).
    pub attached: bool,
}

/// A unit whose digest is meant to differ (§4.5). The derived order is the
/// section's: `(key, place, reason)`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Changed {
    pub key: KeyId,
    /// `lo < hi`: the bytes whose edit is the reason.
    pub place: Place,
    pub reason: Vec<u8>,
}

/// What one instantiation the observer made bound a dependent name to
/// (§4.5, §9.4): the evidence a rename's claim at the name was made on.
/// Added by `docs/wp/WP-139.md` (items 3 and 5). The derived order is the
/// section's: `(place, spec, display, subjects)`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Instance {
    /// The name token in the pattern: `lo < hi`.
    pub place: Place,
    /// The key id of the specialisation whose instantiation bound the
    /// name; absent if it has none (a local entity's, a generic lambda's
    /// call operator).
    pub spec: Option<KeyId>,
    /// The specialisation as a person would write it; for reports only.
    pub display: String,
    /// The subjects the name denotes there; sorted, no two equal. Empty: a
    /// declaration that is no subject.
    pub subjects: Vec<KeyId>,
}

/// How a run of a programmable transform failed (§4.6, `spec/api.md` §2.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FailureKind {
    Uncaught = 0,
    NotConstant = 1,
    StepBudget = 2,
    MemoryBudget = 3,
    DepthLimit = 4,
    HostFailure = 5,
}

/// A place in the transform's source (§4.6).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SourcePlace {
    pub file: Vec<u8>,
    pub line: u64,
    pub column: u64,
}

/// The `slip::error` an uncaught exception carried (§4.6).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HostRefusal {
    pub function: String,
    /// The enumerator's name (`spec/api.md` §4).
    pub errc: String,
    pub message: String,
    pub subject: Option<Place>,
}

/// The record of a failed run (§4.6).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Failure {
    pub kind: FailureKind,
    /// The diagnostic's first line.
    pub message: String,
    /// Where in the transform's source it arose.
    pub place: Option<SourcePlace>,
    /// The diagnostics as Kiln renders them, the call stack included.
    pub rendered: String,
    /// For `Uncaught` with a `slip::error`.
    pub refusal: Option<HostRefusal>,
}

/// The `edits` section (§4).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Edits {
    /// [`SCHEME`].
    pub scheme: u64,
    /// The request id (§3).
    pub transform: Digest,
    /// The run failed (§4.6): every list but `files` is then empty.
    pub failure: Option<Failure>,
    /// The files this section names; sorted by path, no two equal.
    pub files: Vec<FileRef>,
    /// Sorted by `id`, no two equal.
    pub subjects: Vec<Subject>,
    /// Sorted by `(a, b)`, no two equal.
    pub links: Vec<Link>,
    /// Sorted by [`Claim::cmp_key`], no two equal in it.
    pub claims: Vec<Claim>,
    /// Indices of `Replace` claims applied all or none (§4.4).
    pub groups: Vec<Vec<u64>>,
    /// Sorted by `(place, severity, message, attached)`, no two equal.
    pub reports: Vec<Report>,
    /// Sorted by `(key, place, reason)`, no two equal.
    pub changed: Vec<Changed>,
    /// A rule table (`spec/verify.md` §2): sorted by the bytes of the
    /// encoded `(parent, kind, name, disc)`, no two with the same.
    pub renamed: Vec<Rule>,
    /// Sorted, no two equal (§4.5). Added by WP-139: the section's id is
    /// 32 since (`spec/model.md` §8).
    pub instances: Vec<Instance>,
    /// Insertion claims, sorted by [`InsertClaim::cmp_key`], no two equal in
    /// it (§4.2, WP-174). Serialised in shard section 38 (`insertions`) when
    /// non-empty, leaving section 32 unchanged for shards without insertions.
    pub insertions: Vec<InsertClaim>,
    /// Atomic groups of two or more claims that include at least one
    /// insertion (§4.4, WP-174). Pure `replace` groups stay in `groups`.
    /// Serialised in shard section 38 (`insertions`).
    pub insert_groups: Vec<Vec<GroupMember>>,
    /// What this observer says of the rename request's `free_in` (§9.5,
    /// WP-943); `None` when the request has none. Serialised in shard
    /// section 60 (`free_in`) when present, leaving section 32 unchanged.
    pub free_in: Option<FreeIn>,
}

/// One observer's answer to a rename's `free_in` (`spec/edits.md` §9.5,
/// WP-943). An observer that has no subject of the rename answers too, so
/// a declaration only it sees refuses the rename.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FreeIn {
    /// The indices in the request's `free_in` of the namespaces this
    /// observer declares; strictly ascending.
    pub declared: Vec<u64>,
    /// The new name is declared in one of them, or a macro named like it
    /// is defined in the unit. The places are notes in `reports`.
    pub taken: bool,
}

impl Edits {
    /// The `edits.*` counters a map shard of a transform carries
    /// (`spec/edits.md` §6.3), sorted by name: `edits.changed`,
    /// `edits.claims` and one per stance, `edits.files`, `edits.groups`,
    /// `edits.links`, `edits.reports`, `edits.subjects`. A producer adds
    /// its own (the native rename's `edits.refs`, a run's `api.*`).
    pub fn section_counters(&self) -> Vec<crate::Counter> {
        let stance = |s: Stance| self.claims.iter().filter(|c| c.stance == s).count() as u64;
        [
            ("edits.changed", self.changed.len() as u64),
            ("edits.claims", self.claims.len() as u64),
            ("edits.claims.keep", stance(Stance::Keep)),
            ("edits.claims.refuse", stance(Stance::Refuse)),
            ("edits.claims.replace", stance(Stance::Replace)),
            ("edits.claims.unresolved", stance(Stance::Unresolved)),
            ("edits.files", self.files.len() as u64),
            ("edits.groups", self.groups.len() as u64),
            ("edits.links", self.links.len() as u64),
            ("edits.reports", self.reports.len() as u64),
            ("edits.subjects", self.subjects.len() as u64),
        ]
        .into_iter()
        .map(|(name, value)| crate::Counter { name: name.to_owned(), value })
        .collect()
    }
}

impl Piece {
    /// The tag of §4.2.
    pub fn tag(&self) -> u64 {
        match self {
            Piece::Literal(_) => 0,
            Piece::Copy(_) => 1,
            Piece::Spelled { .. } => 2,
            Piece::Identifier { .. } => 3,
            Piece::Dependent { .. } => 4,
        }
    }

    /// The order of §4.2: by tag, then by fields; bytes and ids by their bytes.
    pub fn cmp_key(&self, other: &Piece) -> Ordering {
        match (self, other) {
            (Piece::Literal(a), Piece::Literal(b)) => a.cmp(b),
            (Piece::Copy(a), Piece::Copy(b)) => a.cmp(b),
            (Piece::Spelled { key: ka, text: ta }, Piece::Spelled { key: kb, text: tb }) => {
                ka.as_bytes().cmp(kb.as_bytes()).then_with(|| ta.cmp(tb))
            }
            (Piece::Identifier { text: ta, key: ka }, Piece::Identifier { text: tb, key: kb }) => {
                ta.cmp(tb).then_with(|| ka.map(|k| *k.as_bytes()).cmp(&kb.map(|k| *k.as_bytes())))
            }
            (Piece::Dependent { text: ta, was: wa }, Piece::Dependent { text: tb, was: wb }) => {
                ta.cmp(tb).then_with(|| wa.cmp(wb))
            }
            _ => self.tag().cmp(&other.tag()),
        }
    }
}

impl Claim {
    /// The sort key of §4.2, `(file, lo, hi, stance, pieces)`, as an
    /// `Ordering`: `pieces` as a sequence, a proper prefix first.
    pub fn cmp_key(&self, other: &Claim) -> Ordering {
        (self.file, self.lo, self.hi, self.stance)
            .cmp(&(other.file, other.lo, other.hi, other.stance))
            .then_with(|| {
                for (a, b) in self.pieces.iter().zip(&other.pieces) {
                    match a.cmp_key(b) {
                        Ordering::Equal => {}
                        o => return o,
                    }
                }
                self.pieces.len().cmp(&other.pieces.len())
            })
    }

    /// §4.3: another derivation equal in the sort key joined into this one.
    fn join(&mut self, other: Claim) {
        self.votes = self.votes.saturating_add(other.votes);
        self.tiers |= other.tiers;
        self.macro_site = match (self.macro_site.take(), other.macro_site) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        self.reason = match (self.reason, other.reason) {
            (Reason::None, r) | (r, Reason::None) => r,
            (a, b) => a.min(b),
        };
        self.subjects.extend(other.subjects);
        sort_unique(&mut self.subjects);
        self.notes.extend(other.notes);
        sort_unique(&mut self.notes);
    }
}

impl InsertClaim {
    /// The sort key of §4.2, `(file, at, side, rank, stance, token, pieces)`,
    /// as an `Ordering`.
    pub fn cmp_key(&self, other: &InsertClaim) -> Ordering {
        (self.file, self.at, self.side, self.rank, self.stance, self.token)
            .cmp(&(other.file, other.at, other.side, other.rank, other.stance, other.token))
            .then_with(|| {
                for (a, b) in self.pieces.iter().zip(&other.pieces) {
                    match a.cmp_key(b) {
                        Ordering::Equal => {}
                        o => return o,
                    }
                }
                self.pieces.len().cmp(&other.pieces.len())
            })
    }

    /// §4.3: another derivation equal in the sort key joined into this one.
    fn join(&mut self, other: InsertClaim) {
        self.votes = self.votes.saturating_add(other.votes);
        self.tiers |= other.tiers;
        self.macro_site = match (self.macro_site.take(), other.macro_site) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        self.reason = match (self.reason, other.reason) {
            (Reason::None, r) | (r, Reason::None) => r,
            (a, b) => a.min(b),
        };
        self.subjects.extend(other.subjects);
        sort_unique(&mut self.subjects);
        self.notes.extend(other.notes);
        sort_unique(&mut self.notes);
    }
}

/// §4.4: `groups` (pure replace) and `insert_groups` (mixed/insert) through
/// `moved_replace` and `moved_insert` (old claim index to new), joined where
/// they share a member, groups of fewer than two members dropped, split back
/// into pure replace groups and groups holding at least one insert, sorted.
fn join_all_groups(
    groups: &[Vec<u64>],
    insert_groups: &[Vec<GroupMember>],
    moved_replace: &[u64],
    moved_insert: &[u64],
) -> (Vec<Vec<u64>>, Vec<Vec<GroupMember>>) {
    let map_member = |m: GroupMember| match m {
        GroupMember::Replace(i) => GroupMember::Replace(
            usize::try_from(i).ok().and_then(|k| moved_replace.get(k)).copied().unwrap_or(i),
        ),
        GroupMember::Insert(i) => GroupMember::Insert(
            usize::try_from(i).ok().and_then(|k| moved_insert.get(k)).copied().unwrap_or(i),
        ),
    };
    let mut parent: BTreeMap<GroupMember, GroupMember> = BTreeMap::new();
    let mut add_group = |members: Vec<GroupMember>| {
        for &m in &members {
            parent.entry(m).or_insert(m);
        }
        if let Some((&first, rest)) = members.split_first() {
            for &m in rest {
                let (a, b) = (root_member(&mut parent, first), root_member(&mut parent, m));
                if a != b {
                    parent.insert(a.max(b), a.min(b));
                }
            }
        }
    };
    for g in groups {
        add_group(g.iter().map(|&m| map_member(GroupMember::Replace(m))).collect());
    }
    for g in insert_groups {
        add_group(g.iter().map(|&m| map_member(m)).collect());
    }
    let mut sets: BTreeMap<GroupMember, Vec<GroupMember>> = BTreeMap::new();
    let members: Vec<GroupMember> = parent.keys().copied().collect();
    for m in members {
        let r = root_member(&mut parent, m);
        sets.entry(r).or_default().push(m);
    }
    let mut pure = Vec::new();
    let mut mixed = Vec::new();
    for g in sets.into_values() {
        if g.len() < 2 {
            continue;
        }
        if g.iter().any(|m| matches!(m, GroupMember::Insert(_))) {
            mixed.push(g);
        } else {
            pure.push(
                g.into_iter()
                    .map(|m| match m {
                        GroupMember::Replace(i) => i,
                        GroupMember::Insert(_) => unreachable!("checked above"),
                    })
                    .collect(),
            );
        }
    }
    pure.sort();
    mixed.sort();
    (pure, mixed)
}

/// The root of `x`'s set, compressing `x`'s own link.
fn root_member(parent: &mut BTreeMap<GroupMember, GroupMember>, x: GroupMember) -> GroupMember {
    let mut r = x;
    while let Some(&p) = parent.get(&r) {
        if p == r {
            break;
        }
        r = p;
    }
    parent.insert(x, r);
    r
}

fn sort_unique<T: Ord>(v: &mut Vec<T>) {
    v.sort();
    v.dedup();
}

/// The `(parent, kind, name, disc)` bytes rules are ordered by.
fn rule_order(a: &Rule, b: &Rule) -> Ordering {
    a.match_bytes().cmp(&b.match_bytes()).then_with(|| a.cmp(b))
}

impl Edits {
    /// Whether this section carries any insertion claims or insertion groups
    /// (written to shard section 38 when true).
    pub fn has_insertions(&self) -> bool {
        !self.insertions.is_empty() || !self.insert_groups.is_empty()
    }

    /// What a producer calls before it hands the section over. Sorts
    /// every list in its order; joins claims equal in the sort key as
    /// §4.3 says (votes summed, tiers or-ed, the least `MacroSite`, the
    /// least reason other than `none`, `subjects` and `notes` united);
    /// carries `groups` through the new indices, joins groups that share
    /// a member and drops groups of one (§4.4); removes equal reports,
    /// `changed` entries and rules. The result satisfies §4.7 if the
    /// records did one by one.
    ///
    /// Also: `files` is sorted by path and equal entries are made one,
    /// every file index (claims, copy pieces, reports, `changed`, the
    /// refusal's subject) following them; equal subjects and links are
    /// made one, each link with `a < b`, each `of` sorted. What normalising
    /// cannot repair is left for [`crate::Shard::validate`] to name: two
    /// files with one path and different contents, two different subjects
    /// with one id, two rules with one match and different targets.
    #[allow(clippy::too_many_lines)]
    pub fn normalise(&mut self) {
        // Files, and every index into them.
        let mut order: Vec<usize> = (0..self.files.len()).collect();
        order.sort_by(|&a, &b| {
            let (fa, fb) = (&self.files[a], &self.files[b]);
            (&fa.path, fa.size, fa.content).cmp(&(&fb.path, fb.size, fb.content))
        });
        let mut new_index = vec![0u64; self.files.len()];
        let mut files: Vec<FileRef> = Vec::with_capacity(self.files.len());
        for old in order {
            if files.last() != Some(&self.files[old]) {
                files.push(self.files[old].clone());
            }
            new_index[old] = (files.len() - 1) as u64;
        }
        self.files = files;
        let remap = |file: &mut u64| {
            if let Some(&n) = usize::try_from(*file).ok().and_then(|i| new_index.get(i)) {
                *file = n;
            }
        };
        for c in &mut self.claims {
            remap(&mut c.file);
            for p in &mut c.pieces {
                if let Piece::Copy(place) = p {
                    remap(&mut place.file);
                }
            }
        }
        for c in &mut self.insertions {
            remap(&mut c.file);
            for p in &mut c.pieces {
                if let Piece::Copy(place) = p {
                    remap(&mut place.file);
                }
            }
        }
        for r in &mut self.reports {
            if let Some(place) = &mut r.place {
                remap(&mut place.file);
            }
        }
        for c in &mut self.changed {
            remap(&mut c.place.file);
        }
        for i in &mut self.instances {
            remap(&mut i.place.file);
        }
        if let Some(Some(place)) =
            self.failure.as_mut().map(|f| f.refusal.as_mut().and_then(|r| r.subject.as_mut()))
        {
            remap(&mut place.file);
        }

        // Subjects and links.
        for s in &mut self.subjects {
            sort_unique(&mut s.of);
        }
        self.subjects.sort_by(|a, b| {
            a.id.cmp(&b.id).then_with(|| {
                (a.role, &a.of, a.flags, &a.display, &a.rule)
                    .cmp(&(b.role, &b.of, b.flags, &b.display, &b.rule))
            })
        });
        self.subjects.dedup();
        for l in &mut self.links {
            if l.a > l.b {
                std::mem::swap(&mut l.a, &mut l.b);
            }
        }
        sort_unique(&mut self.links);

        // Claims (§4.2, §4.3), remembering where each one went.
        let claims = std::mem::take(&mut self.claims);
        let mut order: Vec<(usize, Claim)> = claims.into_iter().enumerate().collect();
        for (_, c) in &mut order {
            sort_unique(&mut c.subjects);
            sort_unique(&mut c.notes);
        }
        order.sort_by(|a, b| a.1.cmp_key(&b.1).then(a.0.cmp(&b.0)));
        let mut moved = vec![0u64; order.len()];
        let mut joined: Vec<Claim> = Vec::with_capacity(order.len());
        for (old, c) in order {
            match joined.last_mut() {
                Some(last) if last.cmp_key(&c) == Ordering::Equal => last.join(c),
                _ => joined.push(c),
            }
            moved[old] = (joined.len() - 1) as u64;
        }
        self.claims = joined;

        // Insertion claims (§4.2, §4.3), remembering where each one went.
        let insertions = std::mem::take(&mut self.insertions);
        let mut iorder: Vec<(usize, InsertClaim)> = insertions.into_iter().enumerate().collect();
        for (_, c) in &mut iorder {
            sort_unique(&mut c.subjects);
            sort_unique(&mut c.notes);
        }
        iorder.sort_by(|a, b| a.1.cmp_key(&b.1).then(a.0.cmp(&b.0)));
        let mut imoved = vec![0u64; iorder.len()];
        let mut ijoined: Vec<InsertClaim> = Vec::with_capacity(iorder.len());
        for (old, c) in iorder {
            match ijoined.last_mut() {
                Some(last) if last.cmp_key(&c) == Ordering::Equal => last.join(c),
                _ => ijoined.push(c),
            }
            imoved[old] = (ijoined.len() - 1) as u64;
        }
        self.insertions = ijoined;

        // Groups (§4.4): through the new indices, joined where they share
        // a member, groups of one dropped.
        let (pure, mixed) = join_all_groups(
            &std::mem::take(&mut self.groups),
            &std::mem::take(&mut self.insert_groups),
            &moved,
            &imoved,
        );
        self.groups = pure;
        self.insert_groups = mixed;

        if let Some(f) = &mut self.free_in {
            sort_unique(&mut f.declared);
        }

        // Reports, declarations, rules.
        sort_unique(&mut self.reports);
        sort_unique(&mut self.changed);
        self.renamed.sort_by(rule_order);
        self.renamed.dedup();
        for i in &mut self.instances {
            sort_unique(&mut i.subjects);
        }
        sort_unique(&mut self.instances);
    }
}
