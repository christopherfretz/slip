//! The requalifier's claims (`spec/migrate.md` §11.4, §11.8 to §11.11; design
//! 195-K §2.4, §2.7, §2.8; 195-Ka §4; 253r3 §4, §7 items 9 and 10).
//!
//! Over the rows WP-253 classified and proposed ([`super::rows`]), one claim per
//! written name, at its claim site:
//!
//! - **D and N** (RQ-5: the only classes ever edited): `keep` for `Keep` and
//!   `None`; `replace` over the whole written name (R12) for `Reroot` and
//!   `Spell`, in structured pieces ([`super::spell`]: RQ-6); `refuse` for
//!   `Unseen`, `Split`, `ViewSplit`, and a spelling Kiln's records do not admit
//!   (R4's `inline_view` always refuses, pinning the route: WP-249 FR1).
//! - **Tier 1** (§11.8, WP-366): a D or N name written wholly in a macro
//!   argument is claimed where it is written, at tier bit 1. Its rows are the
//!   *landings* of that site ([`Row::landing`]), and the landings of one site
//!   in one observer give one claim with `votes` the landings (§11.8 rules 1
//!   to 4). The site's account is complete from Kiln's fates (WP-374,
//!   [`site_fates`]): a `replace` stands only when every delivered copy of
//!   every component is a row of this name at this site (else `crossing`,
//!   cause `use_unrecorded`) and no copy is pasted (`pasted`, cause
//!   `paste_edge`), invoked, consumed by a directive or unrecorded
//!   (`crossing`, causes `invoked`, `directive_use`, `record_gap`); a
//!   stringized copy is a `stringized <macro>` note. Each landing's own chain
//!   refuses a `__VA_OPT__` use ([`super::landings::chain`], `crossing`, cause
//!   `va_opt`), and a class D landing refuses `crossing` (cause
//!   `declarative`). Every landing the claim writes through passes these
//!   checks, a keep raised by rule 3 included ([`combine_landings`]). A row
//!   whose whole name is the same bytes read as plain code (tier 0) in this
//!   observer is one more landing of the site (WP-375, [`tier0_readings`]): an
//!   X-macro file included under a macro and again as code gives one claim,
//!   never two `replace`s that differ.
//! - **Tier 2** (§11.8, WP-373; design macro-sites §1.4): a D or N name written
//!   wholly in one macro's replacement list is claimed there, at tier bit 2,
//!   with the `#define`'s own name token as its `MacroSite`. Its rows in every
//!   expansion are the landings of that site ([`Row::body`]); they combine by
//!   rule 1 and then always at rung 3 (the rooted spelling), or refuse
//!   `uses_disagree`. The site's account is Kiln's fates of every token of the
//!   site ([`super::bodies`]), and it guards the claim as a tier-1 site's does
//!   ([`SiteFates`], [`combine_landings`]): each delivered landing a row of
//!   this name (else cause `use_unrecorded`), none pasted (`pasted`), invoked,
//!   consumed by a directive or unrecorded (`macro_body`, causes `invoked`,
//!   `directive_use`, `record_gap`), and each stringized one beside a
//!   delivered row (else `stringized_only`). A class D landing refuses
//!   `macro_body` (cause `declarative`). In the judged search a whole name
//!   whose one cause is `use_unrecorded` is written (WP-897, [`offered`]).
//! - **X** (195-Ka §4): a name P0 would edit is refused `macro_body`
//!   or `crossing` at the outermost invocation (`m4.rq.x_refused_p0`), or
//!   `not_plain` when it is a whole expansion; a name in a read-only file is
//!   the fold's (`h_ro`).
//! - **T** (RQ-5): a tag that declares is never qualified: P0's edit is
//!   `refuse(tag_declares)`.
//! - **A-applied** (253r3 §4, RQ-24): a name whose walk trusted a using-shadow
//!   ([`Row::through`]) because its using-declarator's edit would be written is
//!   refused `shadow_declined` when that declarator's claim is a refusal, to a
//!   fixed point.
//!
//! Every refusal pins by §11.9 in order (RQ-11): the units of the holder and of
//! the found declarations (or, for `shadow_dead`, `step_disagree` and
//! `inline_view`, of every declaration on the routes read, and the holder; for
//! a rooted X name, the found units only),
//! then the movers declaring a name the written name looked up, then `pin
//! none`, counted. A `replace` names the same movers (holder and found, then
//! the looked-up names) as its subjects (§11.8; WP-295 D-A), so that the
//! `contested` refusal a `keep` elsewhere makes of it pins them (§8.3, WD4).

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::written_refs::{QualLink, RefRole, WrittenRefId};
use slip_kiln::kiln::definition_lookup::NamespaceRename;
use slip_kiln::kiln::pp::{NoWritten, Place, SpelledIn};
use slip_kiln::kiln::requal::{RequalSession, SplitSegmentRefusal};
use slip_kiln::kiln::source::symbol::Symbol;
use slip_kiln::kiln::source::{FileId, Loc, Span};
use slip_kiln::ranges::{self, Tier};
use slip_kiln::sites::{Located, Reason as SiteReason, Sites};
use slip_model::edits::{
    InsertClaim, InsertStance, MacroSite, OFFERED_NOTE, Piece, Reason, Stance as EditStance,
    TokenRange, tiers,
};
use slip_model::migrate::{BasisLookup, BasisPartLoader, DirectiveAfter, MigrateRule};
use slip_model::transform::{FileClass, Ownership};
use slip_model::{Digest, FileRef};

use super::bodies;
use super::judge::{JudgeSite, NextRung, Offer};
use super::landings::{self, Combined, Fault, Want};
use super::propose::{self, Decision, Judge};
use super::rejected::{SPELL_NOTE, SpellRejected, Why};
use super::rows::{self, BodyKey, Cause, Classifier, Proposal, Row, RowClass, RowsOut, Site};
use super::spell::{self, Ask, PostReason};
use super::world::{Side, World};
use super::{MAX_NS_DEPTH, Movers, movers, retained, udir};
use crate::relocate::blocks::{
    MigrateClaimBuilder, PlaceReading, Wanted, invocation_macro_site, invocation_range, tied_movers,
};
use crate::relocate::chains::{self, Link, Outcome, Step};
use crate::relocate::fates::{self, Account, Block};
use crate::relocate::harness::{LOOKUP_BLOCKER_NOTE, STRINGIZED_SPLIT_NOTE, lookup_blocker_id};
use crate::relocate::holder;
use crate::relocate::{FileCache, FriendTies, NsCache, namespace_scope_unit, unit_key};

/// Where a claim is: its file range, tier bits and outermost invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
struct At {
    file: FileId,
    lo: u64,
    hi: u64,
    tier: u64,
    macro_site: Option<MacroSite>,
}

/// One landing of a tier-1 or tier-2 site (§11.8; design macro-sites §1.3,
/// §1.4): a row whose whole written name is the site's argument or
/// replacement-list bytes.
#[derive(Clone, Debug)]
struct Landing {
    anchor: WrittenRefId,
    at: At,
    /// Never edited (class L, O, A, or T with no edit), or its own stance.
    want: Want<Stance>,
    /// Its rooted spelling (rung 3 toward its own found view), when the site
    /// has more than one landing and one could be written, or (tier 2) when
    /// some landing of the site edits.
    rooted: Option<Vec<Piece>>,
    /// §11.9 (1) of the landing: its holder and found declarations.
    pins: Pins,
    /// What refuses the site when the combined claim writes through this
    /// landing (§11.8): a fault of its own chain, or class D at tier 1. Read
    /// for every class D or N landing, whether or not it edits on its own;
    /// [`combine_landings`] applies it to every landing the claim writes.
    guard: Option<Guard>,
    /// A head site's landing (design macro-viability §3.1, H3): its anchor's
    /// found declarations, without the holder: their movers pin a
    /// `family_split` (the landings need different heads). The holder is
    /// [`Pins::holders`]: pinned only when no anchor moves.
    family: Option<Pins>,
    /// The rooted spelling to try after its own `replace` is refuted.
    next_rung: Option<Vec<u8>>,
    /// The rooted spelling of a head that no landing here edits. It decides nothing
    /// in this reader: another one can edit the head (WP-1055).
    unasked: Option<Vec<Piece>>,
    /// It keeps its text. `want` is a refusal then where the text that another landing
    /// needs cannot be told from its own (WP-1055).
    keeps: bool,
}

/// A tier-2 site's body sites (one, or several definitions read from the same
/// bytes) and the locations the parser received for its landings' components
/// in this observer: what [`bodies::judge`]'s (C) reads.
#[derive(Clone, Debug, Default)]
struct BodySite {
    keys: BTreeSet<BodyKey>,
    received: HashSet<Loc>,
    /// A landing's components could not be read ([`components`]): the
    /// account is not closed (`record_gap`).
    gap: bool,
}

/// A landing's refusal, should the site's claim write through it (§11.8;
/// design macro-sites §6 A1): the reason and its cause note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Guard {
    reason: Reason,
    cause: &'static str,
}

/// The units a refusal pins first (§11.9 (1)), and the names its step (3)
/// reads.
#[derive(Clone, Debug, Default)]
struct Pins {
    units: Vec<DeclId>,
    names: Vec<Symbol>,
    /// Movers already keyed by U1 for paired directives on this name's route.
    paired_movers: Vec<(Digest, String)>,
    /// The route declarations [`route_pins`] leaves out because they are no unit
    /// (a namespace): the members fact keys no unit for them.
    non_units: Vec<DeclId>,
    /// Units whose movers pin only when `units` gives none, before step (3):
    /// a `family_split`'s landings' holders (design macro-viability §3.1, H3,
    /// `spec/landed/migrate/WP-387.md` §3).
    holders: Vec<DeclId>,
    /// Movers already keyed by U1 for paired directives on this name's routes
    /// that pin only when `units` and `holders` give none, before step (3): a
    /// name P0 would spell that cannot be spelled (WP-398) is kept as written
    /// once the directive's nominee is whole and the directive unpaired.
    paired_fallback: Vec<(Digest, String)>,
    /// With `paired_fallback`, the units declared in this unit in the nominee
    /// (not the root) of such a directive or below it ([`nominee_units`]): its
    /// movers, every one of which keeps the pair (U1 pairs a directive whose
    /// nominee has a movers' part), not only those U1 sampled.
    paired_units: Vec<DeclId>,
    /// The specializations that move by a `replace` alone ([`respelled_specializations`]):
    /// its subjects beside the pins. A refusal does not read them.
    respelled: Vec<(Digest, String)>,
}

impl Pins {
    /// Adds `other`'s pins to these, every field (§11.9: a refusal of readings
    /// that disagree is pinned by the union over them).
    fn union(&mut self, other: Pins) {
        self.units.extend(other.units);
        self.names.extend(other.names);
        self.paired_movers.extend(other.paired_movers);
        self.non_units.extend(other.non_units);
        self.holders.extend(other.holders);
        self.paired_fallback.extend(other.paired_fallback);
        self.paired_units.extend(other.paired_units);
        self.respelled.extend(other.respelled);
    }
}

/// One claim before it is written.
#[derive(Clone, Debug)]
enum Stance {
    Keep,
    KeepSpelling(Digest),
    /// `pins`: what the claim names as its subjects, §11.9 (1) and (3) as for a
    /// refusal of the same name (spec/migrate.md §11.8; WP-295 D-A), so that a
    /// `contested` site pins them (§8.3).
    Replace {
        pieces: Vec<Piece>,
        rung: u8,
        unkeyed: bool,
        pins: Pins,
    },
    /// `reason`: a `spell_rejected` refusal carries its code (WP-404).
    Refuse {
        reason: Why,
        pins: Pins,
    },
}

/// A refused written name's chain for the census (`spec/harness.md` §6.6),
/// kept until the walk whose claims are written is known.
struct RowChain {
    at: (FileId, u64, u64),
    name: String,
    links: Vec<Link>,
}

/// The name a chain is listed under: the declaration the written name binds,
/// else its found one.
fn chain_name(ast: &Ast, r: &slip_kiln::kiln::ast::written_refs::WrittenRef) -> String {
    r.entity.or(r.found).map_or_else(|| "?".to_owned(), |d| slip_digest::display_name(ast, d))
}

/// A refusal's reason as a chain writes it: the reason's name, and a
/// `spell_rejected` refusal's code after it.
fn why_text(why: Why) -> String {
    match why.spell() {
        Some(code) => format!("{}:{}", why.reason().name(), code.name()),
        None => why.reason().name().to_owned(),
    }
}

/// The step a written name's spelling refusal is at: Kiln's declarator
/// placement, a using or macro-split certificate, or the spelling.
fn spelling_step(why: Why, checked_using: bool) -> Step {
    match why {
        Why::Other(Reason::DeclaratorPlacementUnknown) => Step::Declarator,
        Why::Spell(
            SpellRejected::MacroSplitNoSession
            | SpellRejected::MacroSplitTooDeep
            | SpellRejected::MacroSplitKilnRefused
            | SpellRejected::InPlaceNoSession
            | SpellRejected::InPlaceKilnRefused,
        ) => Step::Certificate,
        _ if checked_using => Step::Certificate,
        _ => Step::Spell,
    }
}

/// The split session a spelling asked for, as a chain link: admitted, or
/// Kiln's refusal with the declaration it names.
fn session_link(
    ast: &Ast,
    retained: Option<Result<&RequalSession<'_, 'static>, &SplitSegmentRefusal>>,
) -> Option<Link> {
    match retained? {
        Ok(_) => Some(Link::new(Step::SplitSession, Outcome::Admitted)),
        Err(refusal) => {
            let mut link = Link::refused(
                Step::SplitSession,
                chains::kiln_reason(&format!("{:?}", refusal.reason)),
            );
            link.subject =
                refusal.decl.map(|d| slip_digest::display_name(ast, d)).unwrap_or_default();
            Some(link)
        }
    }
}

/// A written name's links after the landing: P0's decision, the split session
/// the spelling asked for, and the step its claim stands at. A spelling refused
/// for want of a refused session is blocked by it: nothing spells it without
/// one.
fn written_links(
    decision: Decision,
    declined: bool,
    stance: &Stance,
    session: Option<Link>,
    (missing_session, checked_using): (bool, bool),
) -> Vec<Link> {
    if let Decision::Refuse(reason) = decision {
        return vec![
            Link::refused(Step::P0, reason.name()),
            Link::new(Step::Spell, Outcome::BlockedBy(Step::P0)),
        ];
    }
    let mut links = vec![Link::new(Step::P0, Outcome::Admitted)];
    let session = match session {
        Some(link) => Some(link),
        None if missing_session => Some(Link::refused(Step::SplitSession, "no_session")),
        None => None,
    };
    links.extend(session);
    links.push(match stance {
        Stance::Refuse { reason, .. } if declined => Link::refused(Step::Spell, why_text(*reason)),
        Stance::Refuse { reason, .. } if missing_session => {
            Link::new(spelling_step(*reason, checked_using), Outcome::BlockedBy(Step::SplitSession))
        }
        Stance::Refuse { reason, .. } => {
            Link::refused(spelling_step(*reason, checked_using), why_text(*reason))
        }
        _ => Link::new(Step::Spell, Outcome::Admitted),
    });
    links
}

/// A directive's refused U1 rule as a chain link.
fn dvu_link(arm: udir::VisibilityArm) -> Link {
    Link::refused(
        Step::Dvu,
        format!("{}:{}", Reason::DirectiveVisibilityUnknown.name(), arm.name()),
    )
}

/// The subjects a directive's refusal pins, as the name its chain is listed
/// under.
fn subject_names(subjects: &[(Digest, String)]) -> String {
    subjects.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>().join(",")
}

/// A tag-declaring name P0 would edit: refused at P0; no spelling without it.
fn tag_links() -> Vec<Link> {
    vec![
        Link::refused(Step::P0, Reason::TagDeclares.name()),
        Link::new(Step::Spell, Outcome::BlockedBy(Step::P0)),
    ]
}

/// A name's claim: the anchor row's id and the stance at `at`.
#[derive(Clone, Debug)]
struct Claim {
    anchor: WrittenRefId,
    at: At,
    stance: Stance,
    /// The claim is the X arm's (counted `m4.rq.x_refused_p0`).
    x_arm: bool,
    /// The derivations it stands for (`spec/edits.md` §4.3): the landings of a
    /// tier-1 site (§11.8), else 1.
    votes: u64,
    /// The claim's notes (`spec/edits.md` §4.2): a tier-1 or tier-2 site's
    /// `stringized <macro>` and `cause <cause>`.
    notes: BTreeSet<Vec<u8>>,
    /// An exact split query withheld by refused opening(s) in this unit.
    lookup_blockers: Vec<Digest>,
    /// The spelling the judged search tries after this `replace`: the rooted one, or
    /// the bare name of a dependent call (WP-973). After the path that is offered for a
    /// refused view, the bare name (WP-991).
    next_rung: Option<Vec<u8>>,
}

impl Claim {
    /// One derivation's claim, with no notes.
    fn one(anchor: WrittenRefId, at: At, stance: Stance, x_arm: bool) -> Claim {
        Claim {
            anchor,
            at,
            stance,
            x_arm,
            votes: 1,
            notes: BTreeSet::new(),
            lookup_blockers: Vec::new(),
            next_rung: None,
        }
    }
}

/// [`write_claims_declining`] with no claim declined by hand: what `plan_unit`
/// runs.
///
/// # Errors
///
/// As [`write_claims_declining`].
#[allow(clippy::too_many_arguments)]
pub fn write_claims<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    builder: &mut MigrateClaimBuilder,
    judge: Judge,
) -> Result<(), String> {
    write_claims_declining(
        unit,
        rule,
        ownership,
        keys,
        basis,
        files,
        subject_path,
        builder,
        judge,
        &|_| false,
    )
}

/// The requalifier's claims for one unit, added to `builder` after
/// `plan_blocks`' (which π is read from: the world is built before any of
/// these is added, §11.2).
///
/// `decline` is for tests only (FU-1): an anchor it names whose claim would be
/// `keep` or `replace` is refused `spell_rejected` instead, as a spelling Kiln
/// does not admit would be, so that A-applied can be shown on a shape whose
/// declarator is otherwise always admitted. No product path declines.
///
/// # Errors
///
/// A world that cannot be built, a unit that breaks H (`h_violation`, RQ-1), a
/// row that fits no class (RQ-2), a basis part that fails to load, a file a
/// claim names that is not an input, or a `replace` that meets a claim of the
/// block plan (fail closed). Two readings of one site that need different text
/// are a refusal, not an error (§11.8, WP-375: [`combine_landings`],
/// [`settle`]).
#[doc(hidden)]
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one pass over the rows, one arm per class (spec/migrate.md §11.4)"
)]
pub fn write_claims_declining<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    builder: &mut MigrateClaimBuilder,
    judge: Judge,
    decline: &dyn Fn(WrittenRefId) -> bool,
) -> Result<(), String> {
    let ast = unit.ast();
    // π from `plan_blocks`' claims, before any claim of ours is added (§11.2).
    let mut world = World::build(unit, rule, ownership, builder)?;
    let has_refused_openings = world.has_refused_openings();
    let split_blockers: Vec<Digest> =
        if rule.from.len() == 1 && rule.to.len() == 1 && unit.pp_record().is_some() {
            world
                .split_blockers(unit)
                .and_then(|anchors| {
                    anchors
                        .into_iter()
                        .map(|(file, lo, hi)| Some(lookup_blocker_id(&files(file)?.path, lo, hi)))
                        .collect::<Option<Vec<_>>>()
                })
                .map(|mut ids| {
                    ids.sort_unstable();
                    ids.dedup();
                    ids
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
    let mut file_cache = FileCache::new(ownership, subject_path);
    let h = world.h_violations(unit, keys, basis, &mut file_cache)?;
    if !h.is_empty() {
        let names: Vec<String> = h
            .iter()
            .map(|v| format!("{} (π {}, σ {})", v.unit, v.pi.name(), v.sigma.name()))
            .collect();
        return Err(format!("h_violation: broken basis (RQ-1): {}", names.join(", ")));
    }
    let partial_paths = if builder.judge_sites.is_some() && !world.whole_namespace_renamed() {
        spell::namespace_paths(rule)
    } else {
        None
    };
    let partial_move = partial_paths
        .as_ref()
        .and_then(|(from, to)| world.identity_move(NamespaceRename { from, to }));
    let movement = match &partial_move {
        Some(selected) => spell::Movement::Selected(selected),
        // The guard keeps the change to the judged modes (WP-798). It decides
        // nothing: no program is known that ends otherwise without it.
        None if partial_paths.is_some() => spell::Movement::Unplanned,
        None => spell::Movement::Unasked,
    };
    let mut ns_cache = NsCache::new(rule);
    // The units each paired nominee holds ([`nominee_units_of`]), built on first use.
    let mut nominee_units: HashMap<(DeclId, bool), Vec<DeclId>> = HashMap::new();
    let macro_names: OnceCell<HashSet<Vec<u8>>> = OnceCell::new();
    let sites = Sites::new(unit, ownership);
    let main = unit.main_file().ok_or("unit has no main file")?;

    // U1 (WP-305): the rows are walked with the after-image directive set, whose
    // edits are written last (an insertion after every claim of the world's).
    // WP-351: a function or variable declarator on the stayers' side that Kiln
    // does not certify (`declarator_placement_unknown`) through a pair is walked
    // again with that pair not written (`unpaired`): pinning the pair's subjects
    // cannot cure it, since a pair stands while its nominee has a movers' part.
    let mut unpaired: HashSet<DeclId> = HashSet::new();
    let mut allow_covered_nominations = true;
    // WP-264: the holders whose names are walked with every bringer held.
    let holders = super::bringer_holders(unit, keys, basis, &mut file_cache)?;
    // The refusal-chain census (`spec/harness.md` §6.6): each refused written
    // name's chain, of the walk whose claims are written.
    let census = builder.census();
    let mut row_chains: Vec<RowChain> = Vec::new();
    let (
        classifier,
        rows,
        dtor_conflicts,
        udir::Image { set: after_image, withheld, demoted, sites: dir_sites },
        udir_counters,
        mut claims,
        notes,
        t1_counters,
        rooted_via,
        fallen_unseen,
        mut judge_offers,
        readings,
    ) = loop {
        row_chains.clear();
        let (
            classifier,
            RowsOut { rows, dtor_conflicts, kept_rooted, foreign_targets, fallen_unseen, .. },
            image,
            udir_counters,
        ) = udir::classify(
            unit,
            rule,
            basis,
            &mut world,
            (&mut file_cache, &mut ns_cache),
            &unpaired,
            &holders,
        )?;
        // Plain `RequalSession::new` uses `NsCounterfactual::NONE` (no split cuts or
        // added directives), so Kiln never reads placement options on this session.
        // Fail closed (same as missing `pp_record`) if the namespace layout was declined.
        let requal = (!ast.written_refs.ns_layout_declined())
            .then(|| unit.pp_record())
            .flatten()
            .map(|pp| {
                RequalSession::new(
                    ast,
                    unit.sm(),
                    pp,
                    &slip_kiln::kiln::ast::NsCounterfactual::NONE,
                )
            });
        let after_image = &image.set;
        let retained_requal = OnceCell::new();
        let mut claims: Vec<Claim> = Vec::new();
        let mut notes = Vec::new();
        let mut unpair: Vec<DeclId> = Vec::new();
        // §11.8 (design macro-sites §1.3): the landings of each tier-1 site in
        // this observer, combined after every row is read.
        let mut landings_at: BTreeMap<Site, Vec<Landing>> = BTreeMap::new();
        let mut readings: BTreeSet<PlaceReading> = BTreeSet::new();
        let mut t1_counters: BTreeMap<String, u64> = BTreeMap::new();
        let mut landing_count: HashMap<Site, usize> = HashMap::new();
        // Tier 2 (design macro-sites §1.4): each site's body sites and the
        // locations the parser received for its landings' components (what
        // the fates' (C) reads), and the sites some landing would edit.
        let mut bodies_at: HashMap<Site, BodySite> = HashMap::new();
        let mut body_edits: HashSet<Site> = HashSet::new();
        let mut judge_offers = HashMap::new();
        let mut argument_offers = HashMap::new();
        for row in &rows {
            if let Some(site) = row.landing
                && !matches!(row.proposal, Proposal::Prefix | Proposal::Tail)
            {
                *landing_count.entry(site).or_default() += 1;
                if let Some(key) = row.body {
                    let b = bodies_at.entry(site).or_default();
                    b.keys.insert(key);
                    // H4: a head site's fates are its head tokens' alone.
                    match components(ast, row.head.map_or(row.id, |h| h.head)) {
                        Some(cs) => {
                            b.received.extend(cs.iter().map(|&c| ast.written_refs.get(c).range.lo));
                        }
                        None => b.gap = true,
                    }
                    if propose::proposes_edit(row.proposal) {
                        body_edits.insert(site);
                    }
                }
            }
        }
        // WP-375 (§11.8): a reading of a tier-1 site's bytes as plain text in
        // this observer (an X-macro file included under a macro and again as
        // code) is one more landing of that site.
        let t0_readings = tier0_readings(&classifier, ast, &rows, &landing_count, &mut file_cache);
        for site in t0_readings.values() {
            *landing_count.entry(*site).or_default() += 1;
        }
        // Whether a landing asks its rooted spelling: rule 3 at tier 1 (the
        // site has more than one landing), always at tier 2 when the site has
        // an edit.
        let asks_rooted = |row: &Row, site: Site| {
            if row.body.is_some() {
                body_edits.contains(&site)
            } else {
                landing_count.get(&site).copied().unwrap_or(0) > 1
            }
        };
        // A head that every landing here keeps can be one that another reader edits.
        // What it wants there is told to the run, and decides nothing here (WP-1055).
        let only_told =
            |row: &Row, site: Site| builder.judged && row.head.is_some() && !asks_rooted(row, site);
        // §11.8 (C) and (P) (WP-374): what Kiln's fates show of each tier-1
        // site's written tokens, over every landing of it in this observer.
        let mut site_anchors: BTreeMap<Site, Vec<WrittenRefId>> = BTreeMap::new();
        for row in &rows {
            if let Some(site) = row.landing
                && row.body.is_none()
                && !matches!(row.proposal, Proposal::Prefix | Proposal::Tail)
            {
                site_anchors.entry(site).or_default().push(row.id);
            }
        }
        let mut site_reads: HashMap<Site, SiteFates> = site_anchors
            .iter()
            .map(|(&site, anchors)| (site, site_fates(unit, ast, anchors)))
            .collect();
        // Tier 2 (WP-373): the same account of each body site, from Kiln's
        // fates of its replacement-list tokens ([`body_fates`]).
        for (&site, body) in &bodies_at {
            site_reads.insert(site, body_fates(unit, body));
        }
        // Rule 3 reads each landing's found view (π), asked before the rows'
        // spellings borrow the world.
        let mut found_views: HashMap<WrittenRefId, (Side, DeclId)> = HashMap::new();
        for row in &rows {
            if let Some(site) = row.landing.or_else(|| t0_readings.get(&row.id).copied())
                && (asks_rooted(row, site) || only_told(row, site))
                && let Some(v) = classifier.found_view(row.id, &mut world)
            {
                found_views.insert(row.id, v);
            }
        }
        // Later D-1 rungs need the recorded view even when P0's keep or
        // reroot did not need one. Ask before the requalifier borrows π.
        let mut judge_views = HashMap::new();
        if builder.judge_sites.is_some() {
            for row in &rows {
                if (matches!(row.proposal, Proposal::Keep | Proposal::None | Proposal::Reroot)
                    || row.definition_only == Some(Proposal::Reroot))
                    && row.head.is_none()
                    && row.site.is_some()
                    && row.site != row.landing
                    && !t0_readings.contains_key(&row.id)
                    && let Some(view) = match row.proposal {
                        Proposal::Keep | Proposal::None => {
                            classifier.judge_view(row.id, &mut world)
                        }
                        _ => classifier.found_view(row.id, &mut world),
                    }
                {
                    judge_views.insert(row.id, view);
                }
            }
        }
        let retained_session = |checked_using| {
            retained_requal
                .get_or_init(|| {
                    retained::session(
                        unit,
                        rule,
                        &world,
                        &rows,
                        (after_image, &kept_rooted),
                        allow_covered_nominations,
                    )
                })
                .as_ref()
                .map_err(|defect| format!("requalify: {defect}"))
                .map(|proof| {
                    proof.as_ref().and_then(|projection| projection.for_spelling(checked_using))
                })
        };
        let retained_keep_session = || {
            retained_requal
                .get_or_init(|| {
                    retained::session(
                        unit,
                        rule,
                        &world,
                        &rows,
                        (after_image, &kept_rooted),
                        allow_covered_nominations,
                    )
                })
                .as_ref()
                .map_err(|defect| format!("requalify: {defect}"))
                .map(|proof| proof.as_ref().and_then(retained::PlanSession::for_keep_verdict))
        };
        let judge_enabled = builder.judge_sites.is_some();
        let spell_reference =
            |ask: &Ask<'_>, keys: &mut Keys<'_>, rung, side, view, notes: &mut Vec<_>| {
                let planned = spell::spell(ask, keys, rung, side, view);
                retry_split_lookup(planned, ask.site, notes, || {
                    if spell::split_lookup_site(ask)
                        && let Some(Ok(session)) = retained_session(false)?
                    {
                        return Ok(
                            spell::split_lookup_spelling(ask, keys, session, judge_enabled).ok()
                        );
                    }
                    if ask.terminal == ask.anchor
                        && ast.written_refs.get(ask.terminal).role == RefRole::UsingDirective
                        && let Some(Ok(session)) = retained_session(false)?
                    {
                        let image = (after_image, kept_rooted.as_slice());
                        return Ok(spell::moved_nomination_spelling(ask, keys, session, image)
                            .map(|spelling| (spelling, false)));
                    }
                    Ok(None)
                })
            };
        for row in &rows {
            if matches!(row.proposal, Proposal::Prefix | Proposal::Tail) {
                continue;
            }
            if holder::using_directive_of(ast, row.terminal)
                .and_then(|d| after_image.get(&d))
                .is_some_and(|applied| {
                    matches!(applied.edit, udir::UdirEdit::Retarget { pair: Some(_), .. })
                })
            {
                // A retarget owns its entire nomination in this observer.
                continue;
            }
            let r = ast.written_refs.get(row.id);
            if row.landing.is_some() {
                let name = match (row.head, row.body) {
                    (Some(_), _) => "m4.rq.head.landings",
                    (None, Some(_)) => "m4.rq.t2.landings",
                    (None, None) => "m4.rq.t1.landings",
                };
                *t1_counters.entry(name.to_owned()).or_default() += 1;
            }
            match row.class {
                RowClass::D | RowClass::N => {
                    let Some(site) = row.site else { continue };
                    let (file, lo, hi) = site;
                    let body = row.body.filter(|_| row.landing == Some(site));
                    let argument = row.landing == Some(site) && body.is_none();
                    let checked_using = !argument
                        && row.id == row.terminal
                        && spell::checked_using(ast, r, body.is_some());
                    let tier = match (body, argument) {
                        (Some(_), _) => Tier::MacroBody,
                        (None, true) => Tier::MacroArgument,
                        (None, false) => Tier::File,
                    };
                    let at = if let Some(key) = body {
                        body_at(unit, site, key)
                    } else if argument {
                        argument_at(unit, r.range.lo, site)
                    } else {
                        At {
                            file,
                            lo: u64::from(lo),
                            hi: u64::from(hi),
                            tier: tiers::T0,
                            macro_site: None,
                        }
                    };
                    let mut guard = None;
                    if argument {
                        // What the landing's own chain shows (§11.8): a
                        // `__VA_OPT__` use or a chain that does not reach the
                        // file refuses `crossing`; and a declarative name at
                        // tier 1 refuses `crossing` until Kiln certifies
                        // placement inside an invocation (KM-3). It is read for
                        // a landing that keeps too: rule 3 may raise it, and
                        // `combine_landings` refuses the site when the claim
                        // writes through a guarded landing. The site's fates
                        // (paste edges, invocations, directives, copies that are
                        // no row) are [`site_fates`]', applied to the claim.
                        guard = match landing_chain(unit, ast, row.id) {
                            Err(fault) => Some(Guard::of(fault)),
                            Ok(()) => (row.class == RowClass::D).then_some(Guard {
                                reason: Reason::Crossing,
                                cause: "declarative",
                            }),
                        };
                    } else if body.is_some() {
                        // Tier 2: what each landing is, Kiln's fates say when
                        // the site is written (`combine_landings`); a declarative
                        // name in a replacement list needs Kiln's placement
                        // certificates per landing (KM-3).
                        guard = (row.class == RowClass::D && !checked_using)
                            .then_some(Guard { reason: Reason::MacroBody, cause: "declarative" });
                    }
                    // A landing the guard refuses is walked on in the census
                    // as if admitted, and nothing of that walk is kept.
                    let mut census_landing = None;
                    if argument || body.is_some() {
                        // A landing P0 would edit writes through itself: it is
                        // refused here, never spelled.
                        if let Some(g) = guard
                            && propose::proposes_edit(row.proposal)
                        {
                            let pins = with_bringers(
                                row,
                                holder_and_found(&classifier, ast, keys, row.id, false),
                            );
                            landings_at.entry(site).or_default().push(Landing {
                                anchor: row.id,
                                at: at.clone(),
                                want: Want::Claim(Stance::Refuse {
                                    reason: g.reason.into(),
                                    pins: pins.clone(),
                                }),
                                rooted: None,
                                pins,
                                guard,
                                family: None,
                                next_rung: None,
                                unasked: None,
                                keeps: false,
                            });
                            if !census {
                                continue;
                            }
                            census_landing = Some(Link::refused(
                                Step::Landing,
                                format!("{}:{}", g.reason.name(), g.cause),
                            ));
                        }
                    }
                    let census_only = census_landing.is_some();
                    let (notes_len, unpair_len) = (notes.len(), unpair.len());
                    let chain_at = (at.file, at.lo, at.hi);
                    let mut census_session = None;
                    let mut census_blocked = false;
                    // `?`, except that a census-only walk's error ends its
                    // chain, blocked by the landing it walks past.
                    macro_rules! row_try {
                        ($e:expr) => {
                            match $e {
                                Ok(v) => v,
                                Err(e) => {
                                    let Some(landing) = census_landing.take() else {
                                        return Err(e);
                                    };
                                    notes.truncate(notes_len);
                                    unpair.truncate(unpair_len);
                                    row_chains.push(RowChain {
                                        at: chain_at,
                                        name: chain_name(ast, r),
                                        links: vec![
                                            landing,
                                            Link::new(Step::P0, Outcome::Admitted),
                                            Link::new(
                                                Step::Spell,
                                                Outcome::BlockedBy(Step::Landing),
                                            ),
                                        ],
                                    });
                                    continue;
                                }
                            }
                        };
                    }
                    let decision = propose::decide(row, propose::qualified(r.qualifier.link()));
                    let declined =
                        decline(row.id) && matches!(decision, Decision::Keep | Decision::Edit(_));
                    let collect = builder.judge_sites.is_some()
                        && tier == Tier::File
                        && file_cache.class(file) == FileClass::Owned
                        && row.head.is_none()
                        && !t0_readings.contains_key(&row.id);
                    let mut offer = None;
                    let mut lookup_blockers = Vec::new();
                    let mut next_rung = None;
                    let refusal_pins = |row: &Row, keys: &mut Keys<'_>| match row.unseen {
                        // 253r2 §2.6: every declaration on the routes read, and
                        // the holder.
                        Some(Cause::ShadowDead | Cause::StepDisagree) => {
                            route_pins(&classifier, ast, keys, row)
                        }
                        _ => holder_and_found(&classifier, ast, keys, row.id, false),
                    };
                    let stance = match decision {
                        _ if declined => Stance::Refuse {
                            reason: SpellRejected::DeclinedByHand.into(),
                            pins: refusal_pins(row, keys),
                        },
                        Decision::Nothing => continue,
                        Decision::Keep => {
                            if collect {
                                let target = judge_views.get(&row.id).copied();
                                let ask = Ask {
                                    unit,
                                    rule,
                                    sites: &sites,
                                    world: &world,
                                    partial_move: movement,
                                    requal: requal.as_ref(),
                                    retained: None,
                                    keep_verdict: None,
                                    split_reference: false,
                                    refuse_wrapped_retained: false,
                                    anchor: row.id,
                                    terminal: row.terminal,
                                    site,
                                    tier,
                                    qualifiers: qualifier_sets(&classifier, ast, row.id),
                                    head: false,
                                    missing_session: std::cell::Cell::new(false),
                                };
                                offer = spell::keep_binding(&ask, keys).map(|expected| {
                                    let alternatives = target.and_then(|target| {
                                        let spellings = spell::judge_spellings(
                                            &ask,
                                            keys,
                                            spell::Rung::Reroot,
                                            Some(target),
                                            Some(expected),
                                        );
                                        Offer::from_edit(spellings, expected)
                                    });
                                    Offer::keep(
                                        expected,
                                        row.proposal == Proposal::Keep,
                                        alternatives,
                                    )
                                });
                            }
                            Stance::Keep
                        }
                        Decision::Edit(rung) => {
                            // H2: a head site's edit is always rooted (a
                            // reroot's written head led by `::`).
                            let rung = head_rung(row, rung);
                            let (view_side, view) = match row.proposal {
                                Proposal::Spell { side, view } => (side, view),
                                // A reroot reads no view.
                                _ => (Side::S, ast.tu),
                            };
                            let qualifiers = qualifier_sets(&classifier, ast, row.id);
                            let is_declarator = rung != spell::Rung::Reroot
                                && spell::function_or_variable_declarator(ast, row.terminal);
                            let retained_declarator = view_side == Side::S && is_declarator;
                            let moving_declarator = view_side == Side::M && is_declarator;
                            let split_reference = tier == Tier::File
                                && row.head.is_none()
                                && rung != spell::Rung::Reroot
                                && !spell::function_or_variable_declarator(ast, row.terminal)
                                && world.has_macro_cut_for(view);
                            let wrapped = retained_declarator && world.has_wrapped_openings();
                            let wrapped_cures = if wrapped && !has_refused_openings {
                                paired_route_movers(row, after_image)
                            } else {
                                Vec::new()
                            };
                            let retained = if retained_declarator
                                || split_reference
                                || checked_using
                                || (moving_declarator
                                    && (world.in_place_openings(view).is_none()
                                        || !after_image.is_empty()))
                            {
                                row_try!(retained_session(checked_using))
                            } else {
                                None
                            };
                            // Refused openings must cure before the exact-site query.
                            // Pinning a pair now could stop an unrelated mover in
                            // every subsequent round.
                            let wrapped_fallback = wrapped && !matches!(retained, Some(Ok(_)));
                            let mut ask = Ask {
                                unit,
                                rule,
                                sites: &sites,
                                world: &world,
                                partial_move: movement,
                                requal: requal.as_ref(),
                                retained: if wrapped_fallback { None } else { retained },
                                keep_verdict: None,
                                split_reference,
                                refuse_wrapped_retained: wrapped_fallback
                                    && !wrapped_cures.is_empty(),
                                anchor: row.id,
                                terminal: row.terminal,
                                site,
                                tier,
                                qualifiers,
                                head: row.head.is_some(),
                                missing_session: std::cell::Cell::new(false),
                            };
                            let mut planned = row_try!(spell_reference(
                                &ask, keys, rung, view_side, view, &mut notes
                            ));
                            if moving_declarator
                                && ask.retained.is_none()
                                && !has_refused_openings
                                && matches!(
                                    planned,
                                    Err(Why::Other(Reason::DeclaratorPlacementUnknown))
                                )
                                && let Some(session) = row_try!(retained_session(false))
                            {
                                ask.retained = Some(session);
                                planned = row_try!(spell_reference(
                                    &ask, keys, rung, view_side, view, &mut notes
                                ));
                            }
                            // WP-252: a retained declarator with no projection for
                            // its spelling asks the plan's projection with its
                            // directive retargets for Kiln's keep-as-written
                            // verdict alone.
                            if retained_declarator
                                && ask.retained.is_none()
                                && matches!(
                                    planned,
                                    Err(Why::Other(Reason::DeclaratorPlacementUnknown))
                                )
                                && let Some(session) = row_try!(retained_keep_session())
                            {
                                ask.keep_verdict = Some(session);
                                planned = row_try!(spell_reference(
                                    &ask, keys, rung, view_side, view, &mut notes
                                ));
                            }
                            if census {
                                census_session = session_link(ast, ask.retained.or(retained));
                                census_blocked = ask.missing_session.get();
                            }
                            let lookup_deferred = matches!(
                                planned,
                                Err(Why::Spell(SpellRejected::AdmitImageLookupFailed))
                            ) && spell::split_lookup_site(&ask);
                            let declarator_deferred = matches!(
                                planned,
                                Err(Why::Other(Reason::DeclaratorPlacementUnknown))
                            ) && is_declarator
                                && tier == Tier::File
                                && row.head.is_none()
                                && has_refused_openings;
                            if lookup_deferred || declarator_deferred {
                                lookup_blockers.clone_from(&split_blockers);
                            }
                            // A refused lookup without an answer: only an image shows
                            // what the name finds (WP-885).
                            let unanswered = builder.judged
                                && matches!(row.proposal, Proposal::Spell { .. })
                                && matches!(&planned, Err(why) if spell::lookup_unanswered(
                                    &ask, view_side, view, *why
                                ));
                            // WP-513. Only a direct spelling has a lookup prediction
                            // to relax. A reroot already uses the written path and
                            // the same token and splice checks as the offer.
                            if builder.site_ladders
                                && builder.judge_sites.is_some()
                                && let Err(why) = &planned
                                && let Proposal::Spell { side, view } = row.proposal
                                && site_reads
                                    .get(&site)
                                    .is_some_and(|s| s.argument_offer(tier, side, unanswered))
                                && let Some(mut candidate) =
                                    spell::argument_offer(&ask, keys, rung, view, *why)
                            {
                                candidate.unanswered = unanswered;
                                argument_offers.insert(row.id, candidate);
                            }
                            // The judged search reads every image it keeps, so a name
                            // no lookup here can answer for may be tried there.
                            if builder.judged
                                && body.is_some()
                                && let Err(why) = planned
                                && let Some(write) =
                                    spell::body_rooted(&ask, keys, (view_side, view), why)
                            {
                                planned = Ok(spell::Spelled::Replace(write));
                            }
                            if builder.judged
                                && tier == Tier::MacroArgument
                                && matches!(planned, Err(Why::Spell(SpellRejected::AnchorUnnamed)))
                                && !site_reads.get(&site).is_some_and(SiteFates::stringized)
                                && let Some((write, rooted)) =
                                    spell::renamed_qualifier(&ask, keys, spell::argument_writable)
                            {
                                planned = Ok(spell::Spelled::Replace(write));
                                next_rung = rooted.and_then(|r| r.bytes());
                            }
                            if builder.judged
                                && matches!(planned, Err(Why::Other(Reason::UnnamedView)))
                            {
                                next_rung = spell::shared_stayer_name(&ask, keys, view_side);
                            }
                            if collect {
                                let judge_target = if rung == spell::Rung::Reroot {
                                    judge_views.get(&row.id).copied()
                                } else {
                                    Some((view_side, view))
                                };
                                offer = if matches!(
                                    planned,
                                    Err(Why::Spell(SpellRejected::AnchorUnnamed))
                                ) && let Some((expected, replacement, rooted)) =
                                    spell::judge_unnamed_reroot(&ask, keys)
                                {
                                    Offer::unnamed_reroot(expected, &replacement, rooted)
                                } else if let Some(expected) = spell::judge_binding(&ask, keys) {
                                    let spellings = spell::judge_spellings(
                                        &ask,
                                        keys,
                                        rung,
                                        judge_target,
                                        Some(expected),
                                    );
                                    Offer::from_edit(spellings, expected)
                                } else {
                                    None
                                };
                                if builder.site_ladders
                                    && let Err(why) = &planned
                                    && let Some(more) = spell::refused_spellings(
                                        &ask,
                                        keys,
                                        judge_target,
                                        PostReason::LookupRefused(*why),
                                    )
                                {
                                    if let Some(current) = &mut offer {
                                        current.supplement(more);
                                    } else {
                                        offer = Some(more);
                                    }
                                }
                                if let Some(offer) = &mut offer {
                                    offer.unanswered = unanswered;
                                }
                            }
                            match planned {
                                Ok(spell::Spelled::Replace(s)) => Stance::Replace {
                                    pieces: s.pieces,
                                    rung: s.rung,
                                    unkeyed: s.unkeyed,
                                    pins: holder_and_found(&classifier, ast, keys, row.id, false),
                                },
                                Ok(spell::Spelled::KeepCertified(key)) => Stance::KeepSpelling(key),
                                // R4 (WP-249 FR1, MF-1): the route the name binds
                                // through (an alias, a directive, a using-declaration)
                                // may move with the root, so the refusal pins every
                                // declaration on it, and the holder, as `shadow_dead`.
                                Err(Why::Other(Reason::InlineView)) => Stance::Refuse {
                                    reason: Reason::InlineView.into(),
                                    pins: route_pins(&classifier, ast, keys, row),
                                },
                                Err(reason @ Why::Other(Reason::DeclaratorPlacementUnknown))
                                    if retained_declarator =>
                                {
                                    if wrapped && let Some(Err(refusal)) = retained {
                                        notes.push((
                                            file,
                                            u64::from(lo),
                                            u64::from(hi),
                                            format!("split_projection: {refusal:?}").into_bytes(),
                                        ));
                                    }
                                    let pins = if wrapped && !wrapped_cures.is_empty() {
                                        Pins { paired_movers: wrapped_cures, ..Pins::default() }
                                    } else {
                                        let mut pins =
                                            holder_and_found(&classifier, ast, keys, row.id, false);
                                        if !has_refused_openings {
                                            pins.paired_movers =
                                                paired_route_movers(row, after_image);
                                        }
                                        pins
                                    };
                                    // WP-351: the pairs on its routes are not written.
                                    if !pins.paired_movers.is_empty() {
                                        unpair.extend(route_pairs(row, after_image));
                                    }
                                    Stance::Refuse { reason, pins }
                                }
                                // WP-398: a pair on its routes splits the
                                // namespace the name finds through the
                                // directive; staying the pair's movers keeps
                                // the name as written. Only when no other
                                // pin would (`paired_fallback`), so a refused
                                // opening elsewhere in the unit does not hold
                                // it back: the refusal would pin nothing.
                                Err(reason) => {
                                    let mut pins =
                                        holder_and_found(&classifier, ast, keys, row.id, false);
                                    let leader = match rows::leader_namespace(ast, row.id) {
                                        rows::Leader::Namespace(n) => Some(n),
                                        rows::Leader::Global | rows::Leader::Other => None,
                                    };
                                    for d in route_pairs(row, after_image) {
                                        let scope = ast.using_target(d).and_then(|nominee| {
                                            paired_scope(
                                                ast,
                                                &mut ns_cache,
                                                &rule.from,
                                                nominee,
                                                leader,
                                            )
                                        });
                                        let Some((ns, root)) = scope else {
                                            pins.paired_fallback
                                                .extend(pair_subjects(after_image, d));
                                            continue;
                                        };
                                        // The root's U1 keys are a sample of the
                                        // root's movers: a root pair pins the
                                        // root openings that hold the namespace
                                        // its leader names instead.
                                        if !root {
                                            pins.paired_fallback
                                                .extend(pair_subjects(after_image, d));
                                        }
                                        pins.paired_units.extend(
                                            nominee_units
                                                .entry((ns, root))
                                                .or_insert_with(|| {
                                                    if root {
                                                        root_scope_units(
                                                            ast,
                                                            keys,
                                                            &world,
                                                            &mut ns_cache,
                                                            ns,
                                                        )
                                                    } else {
                                                        nominee_units_of(
                                                            ast,
                                                            keys,
                                                            &mut ns_cache,
                                                            ns,
                                                        )
                                                    }
                                                })
                                                .iter()
                                                .copied(),
                                        );
                                    }
                                    Stance::Refuse { reason, pins }
                                }
                            }
                        }
                        Decision::Refuse(reason) => {
                            // The claim is the refusal. What the definition context
                            // found gives the judge something to try, and only the
                            // judged image says whether it is right.
                            if collect
                                && builder.site_ladders
                                && let Some(proposal) = row.definition_only
                            {
                                let target = match proposal {
                                    Proposal::Spell { side, view } => Some((side, view)),
                                    _ => judge_views.get(&row.id).copied(),
                                };
                                let ask = Ask {
                                    unit,
                                    rule,
                                    sites: &sites,
                                    world: &world,
                                    // Such a name ends in a member of the
                                    // object, never in a call that a
                                    // definition-time set answers.
                                    partial_move: spell::Movement::Unasked,
                                    requal: requal.as_ref(),
                                    retained: None,
                                    keep_verdict: None,
                                    split_reference: false,
                                    refuse_wrapped_retained: false,
                                    anchor: row.id,
                                    terminal: row.terminal,
                                    site,
                                    tier,
                                    qualifiers: qualifier_sets(&classifier, ast, row.id),
                                    head: false,
                                    missing_session: std::cell::Cell::new(false),
                                };
                                let why = PostReason::DefinitionOnlyRoutes;
                                offer = spell::refused_spellings(&ask, keys, target, why);
                            }
                            Stance::Refuse { reason: reason.into(), pins: refusal_pins(row, keys) }
                        }
                    };
                    if census && (census_only || matches!(stance, Stance::Refuse { .. })) {
                        let mut links: Vec<Link> = census_landing.take().into_iter().collect();
                        links.extend(written_links(
                            decision,
                            declined,
                            &stance,
                            census_session,
                            (census_blocked, checked_using),
                        ));
                        row_chains.push(RowChain { at: chain_at, name: chain_name(ast, r), links });
                    }
                    if census_only {
                        notes.truncate(notes_len);
                        unpair.truncate(unpair_len);
                        continue;
                    }
                    let stance = rooted_target_pins(ast, row, after_image, stance);
                    let stance = kept_rooted_pins(ast, row, &kept_rooted, stance);
                    if let Some(off) = kept_rooted_site(ast, row, &kept_rooted, &image.sites)
                        && matches!(stance, Stance::Replace { .. })
                    {
                        notes.push((file, at.lo, at.hi, fallback_note(off)));
                    }
                    if !argument && body.is_none() && !t0_readings.contains_key(&row.id) {
                        if let Some(offer) = offer {
                            judge_offers.insert(row.id, offer);
                        }
                        let mut claim = Claim::one(row.id, at, stance, false);
                        claim.next_rung = next_rung;
                        claim.lookup_blockers = lookup_blockers;
                        claims.push(claim);
                        continue;
                    }
                    // Rule 3's rooted spelling, asked only when the site has
                    // more than one landing (tier 1), or some landing edits
                    // (tier 2, always rung 3).
                    let mut cause = None;
                    let told = only_told(row, site);
                    let notes_len = notes.len();
                    let rooted = if (told || asks_rooted(row, site))
                        && !matches!(stance, Stance::Refuse { .. })
                    {
                        let target = match row.proposal {
                            Proposal::Spell { side, view } => Some((side, view)),
                            Proposal::Reroot if row.head.is_some() => Some((Side::S, ast.tu)),
                            _ => found_views.get(&row.id).copied(),
                        };
                        let retained = if checked_using { retained_session(true)? } else { None };
                        Some(match target {
                            Some((target_side, view)) => {
                                let ask = Ask {
                                    unit,
                                    rule,
                                    sites: &sites,
                                    world: &world,
                                    partial_move: spell::Movement::Unasked,
                                    requal: requal.as_ref(),
                                    retained,
                                    keep_verdict: None,
                                    split_reference: false,
                                    refuse_wrapped_retained: false,
                                    anchor: row.id,
                                    terminal: row.terminal,
                                    site,
                                    tier,
                                    qualifiers: qualifier_sets(&classifier, ast, row.id),
                                    head: row.head.is_some(),
                                    missing_session: std::cell::Cell::new(false),
                                };
                                let rung = head_rung(row, spell::Rung::Full);
                                let planned = spell_reference(
                                    &ask,
                                    keys,
                                    rung,
                                    target_side,
                                    view,
                                    &mut notes,
                                );
                                let planned = match planned {
                                    Err(_) if told => Err(Reason::MacroBody.into()),
                                    planned => planned?,
                                };
                                // An argument's lookup can fail here only where its
                                // landing renames the root, which asks for none. All
                                // such landings agree, and this spelling is not read.
                                let planned = match planned {
                                    Err(why)
                                        if builder.judged
                                            && let Some(write) = spell::body_rooted(
                                                &ask,
                                                keys,
                                                (target_side, view),
                                                why,
                                            ) =>
                                    {
                                        Ok(spell::Spelled::Replace(write))
                                    }
                                    other => other,
                                };
                                match planned {
                                    // H5, before the pieces join into one.
                                    Ok(spell::Spelled::Replace(s))
                                        if body.is_some_and(|key| {
                                            let inserted = match row.head {
                                                Some(_) => &s.pieces[..],
                                                // The anchor's piece, last, is
                                                // written there already.
                                                None => s
                                                    .pieces
                                                    .split_last()
                                                    .map_or(&[][..], |(_, q)| q),
                                            };
                                            captured(unit, key, inserted, &macro_names)
                                        }) =>
                                    {
                                        cause = Some("captured");
                                        Err(Reason::MacroBody.into())
                                    }
                                    Ok(spell::Spelled::Replace(s)) => Ok(one_obligation(s.pieces)),
                                    Ok(spell::Spelled::KeepCertified(_)) => {
                                        Err(SpellRejected::RootedKeepCertified.into())
                                    }
                                    Err(reason) => Err(reason),
                                }
                            }
                            None => Err(SpellRejected::RootedNoTarget.into()),
                        })
                    } else {
                        None
                    };
                    let (rooted, unasked) = if told {
                        notes.truncate(notes_len);
                        cause = None;
                        (None, rooted.and_then(Result::ok))
                    } else {
                        (rooted, None)
                    };
                    // A tier-2 landing whose rooted spelling cannot be written
                    // refuses with the spelling's reason (it would be written
                    // through); at tier 1 rule 4 reads it as no rooted spelling.
                    // A tier-2 landing pins its holder only when the name is not
                    // rooted as written (195-Ka §4, `mb1`): a refusal leaves the
                    // body's bytes as they are.
                    let written_rooted = body.is_some() && classifier.rooted(row.id, &mut ns_cache);
                    // H5 (design macro-viability §3.1; also every tier-2 site,
                    // a finding on WP-373): no identifier the rooted spelling
                    // writes into a replacement list is a parameter of the
                    // definition or a macro's name (`captured`). A head
                    // site's anchor needs a key for its head obligation
                    // (§3.4): without one, `record_gap`.
                    let rooted = match (rooted, body) {
                        (Some(Ok(_)), Some(_))
                            if row.head.is_some()
                                && head_member(unit, ast, keys, row).is_none() =>
                        {
                            cause = Some("record_gap");
                            Some(Err(Reason::MacroBody.into()))
                        }
                        (r, _) => r,
                    };
                    let guard = match cause {
                        Some(cause) => Some(Guard { reason: Reason::MacroBody, cause }),
                        None => guard,
                    };
                    let keeps = matches!(stance, Stance::Keep);
                    let (stance, rooted) = match rooted {
                        Some(Err(reason)) if body.is_some() => (
                            Stance::Refuse {
                                reason,
                                pins: holder_and_found(
                                    &classifier,
                                    ast,
                                    keys,
                                    row.id,
                                    written_rooted,
                                ),
                            },
                            None,
                        ),
                        Some(r) => (stance, r.ok()),
                        None => (stance, None),
                    };
                    let stance = match stance {
                        Stance::Replace { pieces, rung, unkeyed, pins } => {
                            Stance::Replace { pieces: one_obligation(pieces), rung, unkeyed, pins }
                        }
                        other => other,
                    };
                    let pins = holder_and_found(&classifier, ast, keys, row.id, written_rooted);
                    let family = row.head.map(|_| {
                        let mut family = holder_and_found(&classifier, ast, keys, row.id, true);
                        family.holders =
                            classifier.writer_unit_of(keys, row.id).into_iter().collect();
                        family
                    });
                    landings_at.entry(site).or_default().push(Landing {
                        anchor: row.id,
                        at,
                        want: Want::Claim(stance),
                        rooted,
                        pins,
                        guard,
                        family,
                        next_rung,
                        unasked,
                        keeps,
                    });
                }
                RowClass::X => {
                    if !propose::proposes_edit(row.proposal) {
                        continue;
                    }
                    let Some((at, reason)) =
                        x_arm(unit, &sites, &mut file_cache, &classifier, row.id, main)
                    else {
                        continue;
                    };
                    let rooted = classifier.rooted(row.id, &mut ns_cache);
                    let pins = with_bringers(
                        row,
                        holder_and_found(&classifier, ast, keys, row.id, rooted),
                    );
                    // Design macro-viability §3.1, R1: why a name with a head
                    // is no head site, a named cause; a head made by a paste
                    // or an argument also pasted is `pasted`.
                    let head = head_cause(unit, ast, row.id);
                    let reason = if head == Some("pasted") { Reason::Pasted } else { reason };
                    if census {
                        row_chains.push(RowChain {
                            at: (at.file, at.lo, at.hi),
                            name: chain_name(ast, r),
                            links: vec![
                                Link::new(Step::P0, Outcome::Admitted),
                                Link::refused(Step::Located, reason.name()),
                            ],
                        });
                    }
                    let mut claim = Claim::one(
                        row.id,
                        at,
                        Stance::Refuse { reason: reason.into(), pins },
                        true,
                    );
                    if let Some(cause) = head {
                        note_cause("head", cause, &mut t1_counters, &mut claim.notes);
                    }
                    claims.push(claim);
                }
                RowClass::T => {
                    let edit = propose::proposes_edit(row.proposal);
                    if let Some((site, at)) = reading(unit, row, r, &t0_readings) {
                        let pins = holder_and_found(&classifier, ast, keys, row.id, false);
                        if edit && census {
                            row_chains.push(RowChain {
                                at: (at.file, at.lo, at.hi),
                                name: chain_name(ast, r),
                                links: tag_links(),
                            });
                        }
                        let want = if edit {
                            Want::Claim(Stance::Refuse {
                                reason: Reason::TagDeclares.into(),
                                pins: pins.clone(),
                            })
                        } else {
                            Want::Never
                        };
                        landings_at.entry(site).or_default().push(Landing {
                            anchor: row.id,
                            at,
                            want,
                            rooted: None,
                            pins,
                            guard: None,
                            family: None,
                            next_rung: None,
                            unasked: None,
                            keeps: false,
                        });
                        continue;
                    }
                    if !edit {
                        continue;
                    }
                    let Some(at) =
                        refusal_at(unit, &sites, &mut file_cache, &classifier, row.id, main)
                    else {
                        continue;
                    };
                    let pins = holder_and_found(&classifier, ast, keys, row.id, false);
                    if census {
                        row_chains.push(RowChain {
                            at: (at.file, at.lo, at.hi),
                            name: chain_name(ast, r),
                            links: tag_links(),
                        });
                    }
                    claims.push(Claim::one(
                        row.id,
                        at,
                        Stance::Refuse { reason: Reason::TagDeclares.into(), pins },
                        false,
                    ));
                }
                // Never edited, never voted under J0: the judge is clang and verify.
                // A landing of a tier-1 site still counts for §11.8 rule 1.
                RowClass::L | RowClass::O | RowClass::A => {
                    // WP-973: the callee of a dependent call gets the path of what
                    // its definition found. An instantiation can choose another
                    // function, and only a judged image shows that, so the bare
                    // name is the next form.
                    if builder.judged
                        && let Some(site) = row.template_id
                        && let Proposal::Spell { side, view } = row.proposal
                    {
                        let ask = Ask {
                            unit,
                            rule,
                            sites: &sites,
                            world: &world,
                            partial_move: spell::Movement::Unasked,
                            requal: requal.as_ref(),
                            retained: None,
                            keep_verdict: None,
                            split_reference: false,
                            refuse_wrapped_retained: false,
                            anchor: row.id,
                            terminal: row.terminal,
                            site,
                            tier: Tier::File,
                            qualifiers: Vec::new(),
                            head: false,
                            missing_session: std::cell::Cell::new(false),
                        };
                        if let Some((path, bare)) = spell::dependent_callee(&ask, keys, side, view)
                        {
                            let stance = Stance::Replace {
                                pieces: path.pieces,
                                rung: path.rung,
                                unkeyed: path.unkeyed,
                                pins: holder_and_found(&classifier, ast, keys, row.id, false),
                            };
                            let mut claim = Claim::one(row.id, plain_at(site), stance, false);
                            claim.next_rung = Some(bare);
                            claims.push(claim);
                            continue;
                        }
                    }
                    if let Some((site, at)) = reading(unit, row, r, &t0_readings) {
                        landings_at.entry(site).or_default().push(Landing {
                            anchor: row.id,
                            at,
                            want: Want::Never,
                            rooted: None,
                            pins: holder_and_found(&classifier, ast, keys, row.id, false),
                            guard: None,
                            family: None,
                            next_rung: None,
                            unasked: None,
                            keeps: false,
                        });
                    }
                }
            }
        }
        for (site, landings) in &landings_at {
            let stage = if landings.iter().any(|l| l.family.is_some()) {
                Stage::Head
            } else if bodies_at.contains_key(site) {
                Stage::T2
            } else {
                Stage::T1
            };
            let reads = site_reads.get(site);
            let told = |l: &Landing| {
                let refuses = matches!(l.want, Want::Claim(Stance::Refuse { .. }));
                l.family.is_some() || l.keeps && refuses
            };
            if builder.judged && (landings.iter().any(told) || disagree(landings, reads, stage)) {
                let wants = landings.iter().filter_map(|l| reading_of(unit, keys, l));
                let (file, lo, hi) = *site;
                readings.extend(wants.map(|(unit, name, text, edits)| {
                    let (lo, hi) = (lo.into(), hi.into());
                    PlaceReading { path: subject_path(file), lo, hi, unit, name, text, edits }
                }));
            }
            if let Some(mut c) =
                combine_landings(landings, reads, stage, builder.judged, &mut t1_counters)?
            {
                if c.at.tier == tiers::T1
                    && matches!(c.stance, Stance::Refuse { .. })
                    && let Some(anchor) = landings
                        .iter()
                        .map(|l| l.anchor)
                        .find(|id| argument_offers.contains_key(id))
                {
                    if argument_agrees(landings, &argument_offers, &argument_offers[&anchor]) {
                        if let Some(offer) = argument_offers.remove(&anchor) {
                            judge_offers.insert(c.anchor, offer);
                        }
                    } else {
                        note_cause("t1", "uses_disagree", &mut t1_counters, &mut c.notes);
                    }
                }
                claims.push(c);
            }
        }
        // WP-361: a directive target this observer keeps because it nominates a
        // namespace outside the rule's is kept here, so another includer's edit of
        // the same text (one that nominates the rule's namespace there) is
        // contested rather than written over this observer's meaning.
        for &(anchor, (file, lo, hi)) in &foreign_targets {
            let at = At {
                file,
                lo: u64::from(lo),
                hi: u64::from(hi),
                tier: tiers::T0,
                macro_site: None,
            };
            claims.push(Claim::one(anchor, at, Stance::Keep, false));
        }
        if unpair.iter().any(|d| !unpaired.contains(d)) {
            unpaired.extend(unpair);
            continue;
        }
        if let Some(Ok(Some(projection))) = retained_requal.get()
            && let Some(Ok(session)) = projection.for_spelling(true)
        {
            // WP-263: a directive the session requires respelled whole that
            // this observer's rows keep (at namespace scope the written path
            // still names the nominee) is claimed with that same respelling.
            for &id in &projection.retained_nominations {
                let Some(((file, lo, hi), _)) =
                    retained::moved_nomination(unit, session, after_image, &kept_rooted, id)
                else {
                    continue;
                };
                let Some(row) = rows.iter().find(|row| row.id == id) else { continue };
                let respelled = respell_kept_nomination(&mut claims, id, (file, lo, hi), || {
                    let ask = Ask {
                        unit,
                        rule,
                        sites: &sites,
                        world: &world,
                        partial_move: movement,
                        requal: requal.as_ref(),
                        retained: Some(Ok(session)),
                        keep_verdict: None,
                        split_reference: false,
                        refuse_wrapped_retained: false,
                        anchor: id,
                        terminal: row.terminal,
                        site: (file, lo, hi),
                        tier: Tier::File,
                        qualifiers: qualifier_sets(&classifier, ast, id),
                        head: row.head.is_some(),
                        missing_session: std::cell::Cell::new(false),
                    };
                    let image = (after_image, kept_rooted.as_slice());
                    let Some(spell::Spelled::Replace(s)) =
                        spell::moved_nomination_spelling(&ask, keys, session, image)
                    else {
                        return None;
                    };
                    Some(Stance::Replace {
                        pieces: s.pieces,
                        rung: s.rung,
                        unkeyed: s.unkeyed,
                        pins: holder_and_found(&classifier, ast, keys, id, false),
                    })
                });
                if respelled {
                    judge_offers.remove(&id);
                }
            }
            let guarded_delivered =
                projection.guarded_pair.as_ref().is_none_or(|(id, site, spelling)| {
                    independent_nomination(&rows, *id)
                        && delivers_nomination(*id, *site, spelling, &claims, builder)
                });
            let respelled_delivered = projection.retained_nominations.iter().copied().all(|id| {
                // A-applied can later withdraw a claim that relied on a using-shadow.
                independent_nomination(&rows, id)
                    && retained::required_nomination(unit, session, after_image, &kept_rooted, id)
                        .is_some_and(|(site, spelling)| {
                            delivers_nomination(id, site, &spelling, &claims, builder)
                        })
            });
            if !guarded_delivered || !respelled_delivered {
                // Regenerate the claims without assuming undeclared edits. In
                // particular, a candidate that failed to spell does not count.
                allow_covered_nominations = false;
                continue;
            }
        }
        break (
            classifier,
            rows,
            dtor_conflicts,
            image,
            udir_counters,
            claims,
            notes,
            t1_counters,
            kept_rooted.into_iter().flat_map(|(_, via)| via).collect::<HashSet<DeclId>>(),
            fallen_unseen.into_iter().collect::<HashMap<DeclId, Vec<Vec<u8>>>>(),
            judge_offers,
            readings,
        );
    };
    builder.readings = readings;
    for (file, lo, hi, note) in notes {
        builder.push_note(file, lo, hi, note);
    }
    for chain in row_chains {
        builder.record_chain(chain.at, chain.name, chain.links, files);
    }
    builder.unpaired = unpaired;
    let mut counters: BTreeMap<String, u64> = t1_counters;
    // Design macro-sites §6 A3: owned argument text whose every copy is only
    // stringized (or dropped) gets no row and no claim in this observer; an
    // edit another observer writes there is verify's (§8). Counted, by run.
    let pp = unit.pp_record();
    let stringize_only = fates::argument_runs(
        unit,
        |f| file_cache.class(f) == FileClass::Owned,
        |t| Account::of(pp, unit.sm(), t).stringize_only(),
    )
    .len() as u64;
    if stringize_only > 0 {
        *counters.entry("m4.rq.t1.stringize_only_runs".to_owned()).or_default() += stringize_only;
    }

    for binding in dtor_conflicts {
        let id = binding.companion;
        let r = ast.written_refs.get(id);
        let at =
            classifier.editable_span(r.range, r, &mut file_cache).map(plain_at).or_else(|| {
                x_arm(unit, &sites, &mut file_cache, &classifier, id, main).map(|(at, _)| at)
            });
        let Some(at) = at else { continue };
        let mut pins = holder_and_found(&classifier, ast, keys, id, false);
        if let Some(anchor) = binding.qualifier_anchor {
            pins.units.extend(holder_and_found(&classifier, ast, keys, anchor, false).units);
        }
        claims.push(Claim::one(
            id,
            at,
            Stance::Refuse { reason: SpellRejected::DestructorConflict.into(), pins },
            false,
        ));
    }

    let mut movers_by_name: Option<HashMap<Symbol, Vec<DeclId>>> = None;
    a_applied(unit, &sites, &mut file_cache, &classifier, keys, &rows, &mut claims, main);

    let caches = (&mut file_cache, &mut ns_cache);
    let ties = Arc::clone(&builder.ties);
    let respelled =
        respelled_specializations(unit, (rule, &ties), &rows, &mut world, keys, basis, caches)?;
    for moving in respelled.values() {
        if let Some(&(of, _)) = moving.first() {
            let written = builder.specializations.entry(of).or_default();
            written.extend(moving.iter().map(|(key, _)| *key));
        }
    }
    let directives = attach_respelled(ast, &classifier, respelled, &mut claims);

    // WP-249 FR1 (review N, mutant `nospellcheck`): the "every `replace` sits at
    // an edited row's site" check is gone. It recomputed the guard of the D/N
    // arm above from the same rows (a `replace` is only ever made there, from a
    // row whose P0 is `spell` or `reroot`, at that row's site), so it could
    // never fire. The arm itself is the guarantee, and `Stance::Replace` is
    // built nowhere else.

    // One claim per site: refuse over replace over keep (pins unioned), the
    // `replace`s that differ first refused (WP-375).
    let mut groups: BTreeMap<(FileId, u64, u64), Vec<Claim>> = BTreeMap::new();
    for c in claims {
        // Keep the qualifier evidence before a refusal merges unrelated
        // pins at the same extent. In particular, class X has no SiteProposal.
        if builder.site_ladders {
            record_old_name(&classifier, unit, keys, &mut ns_cache, &c, subject_path, builder);
        }
        groups.entry((c.at.file, c.at.lo, c.at.hi)).or_default().push(c);
    }
    let mut by_site: BTreeMap<(FileId, u64, u64), Claim> = BTreeMap::new();
    // WP-898: what a refusal merges, by name.
    let mut names_at: BTreeMap<(FileId, u64, u64), BTreeSet<Vec<u8>>> = BTreeMap::new();
    for (k, group) in groups {
        let edits = |c: &&Claim| matches!(c.stance, Stance::Refuse { .. } | Stance::Replace { .. });
        let edited: Vec<_> = group.iter().filter(edits).map(|c| c.anchor).collect();
        if !judge_offers.is_empty() && group.len() != 1 {
            for claim in &group {
                judge_offers.remove(&claim.anchor);
            }
        }
        if let Some(c) = settle(group, &mut counters)? {
            // `settle` also refuses edits that differ.
            if builder.judged && matches!(c.stance, Stance::Refuse { .. }) {
                let names = edited.into_iter().map(|anchor| spelled_name(ast, anchor));
                names_at.insert(k, names.collect());
            }
            by_site.insert(k, c);
        }
    }

    // A rejected round will query the retained declarator again after its
    // independent cures. Pinning the paired directive now would carry those
    // unrelated stayers into the next round.
    let mut curing_sites = Vec::new();
    if by_site
        .values()
        .any(|c| matches!(&c.stance, Stance::Refuse { pins, .. } if !pins.paired_movers.is_empty()))
    {
        for (&site, c) in &by_site {
            let Stance::Refuse { pins, .. } = &c.stance else { continue };
            if pins.units.is_empty() && pins.names.is_empty() && pins.holders.is_empty() {
                continue;
            }
            let independent = Pins {
                units: pins.units.clone(),
                names: pins.names.clone(),
                holders: pins.holders.clone(),
                ..Pins::default()
            };
            if !resolve_pins(
                unit,
                &mut world,
                keys,
                basis,
                &mut file_cache,
                &independent,
                &mut movers_by_name,
            )?
            .keys
            .is_empty()
            {
                curing_sites.push(site);
                if curing_sites.len() == 2 {
                    break;
                }
            }
        }
        for applied in after_image.values() {
            if curing_sites.len() == 2 {
                break;
            }
            if let udir::UdirEdit::RefuseVisibility { file, lo, hi, ref subjects, .. } =
                applied.edit
                && !subjects.is_empty()
                && !curing_sites.contains(&(file, lo, hi))
            {
                curing_sites.push((file, lo, hi));
            }
        }
    }

    *counters.entry("m4.rq.uncertified".to_owned()).or_default() +=
        u64::from(judge == Judge::Deferred);
    for c in by_site.into_values() {
        let At { file, lo, hi, tier, macro_site } = c.at;
        let (votes, claim_notes) = (c.votes, c.notes);
        // The votes and notes of the claim just pushed (`spec/edits.md` §4.3).
        let finish = |builder: &mut MigrateClaimBuilder, counters: &mut BTreeMap<String, u64>| {
            builder.set_last_votes(votes);
            if claim_notes.iter().any(|n| n.starts_with(b"stringized ")) {
                let name = if tier & tiers::T2 != 0 {
                    "m4.rq.t2.stringized"
                } else {
                    "m4.rq.t1.stringized"
                };
                *counters.entry(name.to_owned()).or_default() += 1;
            }
            for n in &claim_notes {
                builder.note_last_claim(n.clone());
            }
        };
        // A site `plan_blocks` already claims (an invocation both anchor a
        // refusal at): a keep there adds nothing.
        let taken = !builder.stances_at(file, lo, hi).is_empty();
        let original = match &c.stance {
            Stance::Keep | Stance::KeepSpelling(_) => EditStance::Keep,
            Stance::Replace { .. } => EditStance::Replace,
            Stance::Refuse { .. } => EditStance::Refuse,
        };
        let offer = judge_offers.remove(&c.anchor).filter(|_| {
            !taken
                && ((tier == tiers::T0 && votes == 1) || tier == tiers::T1)
                && !matches!(
                    &c.stance,
                    Stance::Refuse { reason: Why::Other(Reason::ShadowDeclined), .. }
                )
        });
        // A view through an unnamed namespace is refused, and its path is an offer.
        let next_rung = c.next_rung.filter(|_| match &c.stance {
            Stance::Replace { .. } => true,
            Stance::Refuse { reason: Why::Other(Reason::UnnamedView), .. } => offer.is_some(),
            _ => false,
        });
        match c.stance {
            Stance::Keep | Stance::KeepSpelling(_) => {
                if taken {
                    continue;
                }
                builder.push_keep(file, lo, hi, tier, macro_site, files)?;
                finish(builder, &mut counters);
                if let Stance::KeepSpelling(key) = c.stance {
                    builder.retained_spellings.insert((file, lo, hi), key);
                }
                *counters.entry("m4.rq.keep".to_owned()).or_default() += 1;
            }
            Stance::Replace { pieces, rung, unkeyed, pins } => {
                if taken {
                    return Err(format!(
                        "requalify: a replace at {file:?}+{lo}..{hi} meets a claim of the \
                         block plan (fail closed)"
                    ));
                }
                // §11.8 (WP-295 D-A): a `replace` names the movers its refusal would
                // pin, so a `contested` site pins them (§8.3, WD4).
                let mut subjects: BTreeMap<Digest, String> = resolve_pins(
                    unit,
                    &mut world,
                    keys,
                    basis,
                    &mut file_cache,
                    &pins,
                    &mut movers_by_name,
                )?
                .keys
                .into_iter()
                .collect();
                subjects.extend(pins.respelled);
                for (k, disp) in &subjects {
                    builder.ensure_subject(*k, disp.clone());
                }
                let subjects: Vec<Digest> = subjects.into_keys().collect();
                builder.push_replace(file, lo, hi, pieces, subjects, tier, macro_site, files)?;
                finish(builder, &mut counters);
                *counters.entry(format!("m4.rq.edits.rung{rung}")).or_default() += 1;
                if unkeyed {
                    *counters.entry("m4.rq.edits.unkeyed".to_owned()).or_default() += 1;
                }
            }
            Stance::Refuse { reason: why, mut pins } => {
                let reason = why.reason();
                let deferred = !pins.paired_movers.is_empty()
                    && curing_sites.iter().any(|site| *site != (file, lo, hi));
                if deferred {
                    pins.paired_movers.clear();
                }
                let Movers { keys: keys_pinned, set_aside, stayed } = resolve_pins(
                    unit,
                    &mut world,
                    keys,
                    basis,
                    &mut file_cache,
                    &pins,
                    &mut movers_by_name,
                )?;
                if deferred && keys_pinned.is_empty() {
                    continue;
                }
                let mut none_cause = None;
                if keys_pinned.is_empty() {
                    // WP-300: a refusal whose only movers on its routes are no unit
                    // (a namespace) has no pin the fold can key; a named map error,
                    // never a silent `pin none`.
                    if !pins.non_units.is_empty()
                        && movers(
                            unit,
                            &mut world,
                            keys,
                            basis,
                            &mut file_cache,
                            pins.non_units.iter().copied(),
                        )?
                        .set_aside
                    {
                        return Err(format!(
                            "requalify: route_pins_empty: a `{}` refusal at {file:?}+{lo}..{hi} \
                             finds only namespaces to pin",
                            reason.name()
                        ));
                    }
                    // WP-378: the site stays refused for its reason, with no pin; its
                    // cause is counted and noted at the site, never silent.
                    // `no_unit_holder`: its holder (or a found declaration) is a moving
                    // namespace or a moving `using enum`'s shadow (WP-580), which was
                    // pinned before and stopped the next fold (`unit_unknown`).
                    // `units_stay`: every unit it names stays
                    // already, so no pin cures it (a name Kiln holds by a declaration
                    // whose unit stays, though the text moves: an explicit
                    // instantiation's parameter types until Kiln WP-5011).
                    none_cause = pin_none_cause(set_aside, stayed);
                    if let Some(cause) = none_cause {
                        *counters.entry(format!("m4.rq.pin_none.{cause}")).or_default() += 1;
                    }
                    *counters.entry("m4.rq.pin_none".to_owned()).or_default() += 1;
                }
                for &(k, ref disp) in &keys_pinned {
                    builder.ensure_subject(k, disp.clone());
                }
                let pin_keys: Vec<Digest> = keys_pinned.iter().map(|(k, _)| *k).collect();
                builder.push_refuse(
                    file,
                    lo,
                    hi,
                    reason,
                    pin_keys.clone(),
                    pin_keys,
                    tier,
                    macro_site,
                    files,
                )?;
                if let Some(names) = names_at.remove(&(file, lo, hi)) {
                    builder.set_last_names(names);
                }
                if let Some(cause) = none_cause {
                    builder.push_note(file, lo, hi, format!("{PIN_NONE_NOTE}{cause}").into_bytes());
                }
                // WP-404: the `spell_rejected` code, noted at the site for the run's
                // explanation (diagnostic only).
                if let Some(code) = why.spell() {
                    builder.push_note(
                        file,
                        lo,
                        hi,
                        format!("{SPELL_NOTE}{}", code.name()).into_bytes(),
                    );
                }
                if let Some(note) = lookup_blocker_note(why, &c.lookup_blockers, taken) {
                    builder.push_note(file, lo, hi, note);
                }
                finish(builder, &mut counters);
                *counters.entry(format!("m4.rq.refused.{}", reason.name())).or_default() += 1;
                if c.x_arm {
                    *counters.entry("m4.rq.x_refused_p0".to_owned()).or_default() += 1;
                }
            }
        }
        if let Some(text) = next_rung
            && let (Some(file), Ok(lo), Ok(hi)) =
                (files(file), u32::try_from(lo), u32::try_from(hi))
        {
            builder.next_rungs.push(NextRung { file, lo, hi, text });
        }
        if let (Some(offer), Some(sites)) = (offer, &mut builder.judge_sites)
            && let (Some(file), Ok(lo), Ok(hi)) =
                (files(file), u32::try_from(lo), u32::try_from(hi))
        {
            let unanswered = offer.unanswered;
            sites.push(JudgeSite {
                file,
                lo,
                hi,
                original,
                start: offer.start,
                candidates: offer.candidates,
            });
            if unanswered {
                builder.note_last_claim(OFFERED_NOTE.to_vec());
            }
        }
    }
    let image = (&after_image, &withheld, &demoted, &dir_sites);
    let more = (&rooted_via, &fallen_unseen);
    write_directive_edits(image, more, &directives, builder, files, &mut counters)?;
    udir::refuse_unwritten_moved_targets(
        unit,
        rule,
        &mut world,
        (&after_image, &dir_sites),
        &sites,
        builder,
        files,
    )?;
    // It only adds refusals, and asks for no placement.
    if builder.wanted == Wanted::Claims {
        super::s2_linkage::check(
            unit,
            rule,
            &mut world,
            basis,
            keys,
            &mut file_cache,
            files,
            builder,
            &mut counters,
        )?;
    }
    for (name, n) in udir_counters {
        *counters.entry(name.to_owned()).or_default() += n;
    }
    for name in ["m4.rq.keep", "m4.rq.edits.rung1", "m4.rq.edits.rung3", "m4.rq.pin_none"] {
        counters.entry(name.to_owned()).or_default();
    }
    for (name, n) in counters {
        builder.add_counter(&name, n);
    }
    Ok(())
}

/// The specializations that the edit of a directive moves, by directive.
type Respelled = HashMap<DeclId, Vec<(Digest, String)>>;

/// `subjects` of a directive's edit and the specializations it moves.
fn with_respelled(
    subjects: &[(Digest, String)],
    respelled: Option<&Vec<(Digest, String)>>,
) -> BTreeMap<Digest, String> {
    subjects.iter().chain(respelled.into_iter().flatten()).cloned().collect()
}

/// U1's directive edits (WP-305, [`udir`]), in declaration order: a `retarget` is a
/// `replace` of the target's root components; a `pair` is an insertion after the
/// directive's `;`, bound to it, rank 2 (design 09 §7). A `retarget` whose range the
/// plan already claims fails closed. A pair `withheld` (WP-351: unpaired for a
/// declarator Kiln does not certify through it; WP-361: in the plan's directive
/// fallback set) is a `keep` claim at its insertion site, so an observer of the
/// same directive that writes the pair contests it and the plan settles one image
/// for the directive's file. So is a pair the walks `demoted` (WP-361): its
/// directive is kept as written here, and another includer's pair would change
/// what it nominates. Its claim carries the fallback note ([`fallback_note`]), so
/// that contest adds the directive to the fallback set rather than pinning. So
/// does the insertion of a pair a kept directive's target written from the global
/// namespace was found through (`rooted_via`): this observer keeps that pair only
/// because it writes the target so. A pair withheld for the fallback set whose
/// nominee has no stayers' opening in this unit's image (`fallen_unseen`) is
/// refused ([`write_kept_pairs`]). `respelled`: the specializations that move by a
/// directive's edit alone, subjects of it too.
fn write_directive_edits(
    (after_image, withheld, demoted, sites): (
        &udir::AfterImage,
        &udir::AfterImage,
        &udir::AfterImage,
        &udir::DirectiveSites,
    ),
    (rooted_via, fallen_unseen): (&HashSet<DeclId>, &HashMap<DeclId, Vec<Vec<u8>>>),
    respelled: &Respelled,
    builder: &mut MigrateClaimBuilder,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    counters: &mut BTreeMap<String, u64>,
) -> Result<(), String> {
    let mut edits: Vec<(&DeclId, &udir::Applied)> = after_image.iter().collect();
    edits.sort_unstable_by_key(|(d, _)| **d);
    for (d, applied) in edits {
        match &applied.edit {
            udir::UdirEdit::Retarget { file, lo, hi, pieces, pair } => {
                if !builder.stances_at(*file, *lo, *hi).is_empty() {
                    return Err(format!(
                        "requalify: a directive retarget at {file:?}+{lo}..{hi} meets a claim \
                         of the plan (fail closed)"
                    ));
                }
                let paired = pair.as_ref().map_or(&[][..], |p| p.subjects.as_slice());
                let subjects = with_respelled(paired, respelled.get(d));
                for (key, name) in &subjects {
                    builder.ensure_subject(*key, name.clone());
                }
                builder.push_replace(
                    *file,
                    *lo,
                    *hi,
                    pieces.clone(),
                    subjects.into_keys().collect(),
                    tiers::T0,
                    None,
                    files,
                )?;
                if pair.as_ref().is_some_and(|p| p.fallback)
                    && let Some((_, off)) = sites.get(d)
                {
                    builder.push_note(*file, *lo, *hi, fallback_note(*off));
                }
                *counters.entry("m4.rq.udir.edits.retarget".to_owned()).or_default() += 1;
            }
            udir::UdirEdit::RefuseVisibility { file, lo, hi, subjects, arm } => {
                for (key, name) in subjects {
                    builder.ensure_subject(*key, name.clone());
                }
                let pins: Vec<_> = subjects.iter().map(|(key, _)| *key).collect();
                let reason = Reason::DirectiveVisibilityUnknown;
                builder.push_refuse(
                    *file,
                    *lo,
                    *hi,
                    reason,
                    pins.clone(),
                    pins,
                    tiers::T0,
                    None,
                    files,
                )?;
                // Which rule refused it, for the pin explanation (diagnostic only).
                builder.push_note(*file, *lo, *hi, arm.note());
                if builder.census() {
                    builder.record_chain(
                        (*file, *lo, *hi),
                        subject_names(subjects),
                        vec![dvu_link(*arm)],
                        files,
                    );
                }
                *counters.entry(format!("m4.rq.refused.{}", reason.name())).or_default() += 1;
            }
            udir::UdirEdit::Pair { file, at, semi_lo, pieces, subjects, old_site, .. } => {
                keep_old_leg(builder, files, *old_site)?;
                let subjects = with_respelled(subjects, respelled.get(d));
                for (k, name) in &subjects {
                    builder.ensure_subject(*k, name.clone());
                }
                let (side, rank) = udir::PAIR_ORDER;
                let notes = sites
                    .get(d)
                    .filter(|_| applied.after == DirectiveAfter::PairGuarded)
                    .map(|(_, offset)| format!("{GUARDED_PAIR_NOTE}{offset}").into_bytes())
                    .into_iter()
                    .collect();
                let claim = InsertClaim {
                    file: 0,
                    at: *at,
                    side,
                    rank,
                    stance: InsertStance::Insert,
                    token: Some(TokenRange { lo: *semi_lo, hi: *at }),
                    pieces: pieces.clone(),
                    subjects: subjects.into_keys().collect(),
                    reason: Reason::None,
                    tiers: tiers::T0,
                    macro_site: None,
                    votes: 1,
                    notes,
                };
                builder.push_insertion(*file, claim, None, files)?;
                if rooted_via.contains(d)
                    && let Some((_, off)) = sites.get(d)
                {
                    builder.push_note(*file, *semi_lo, *at, fallback_note(*off));
                }
                *counters.entry("m4.rq.udir.edits.pair".to_owned()).or_default() += 1;
            }
        }
    }
    write_kept_pairs((withheld, demoted, sites), fallen_unseen, builder, files, counters)
}

/// WP-351/361: a `keep` at the insertion site of each pair this unit withholds
/// (unpaired, or its directive in the plan's fallback set) or the walks demote,
/// so another includer's pair there is contested. A demoted pair's `keep` also
/// carries the fallback note naming its directive.
///
/// WP-361: a pair withheld for the fallback set whose directive's nominee has no
/// stayers' opening in this unit's image (`fallen_unseen`) is also refused at the
/// directive's `;` (`directive_visibility_unknown`), pinning the pair's subjects:
/// kept as written and unpaired, the directive would name a namespace this
/// unit's image no longer declares on the stayers' side. The pins keep the
/// subjects, and so a stayers' opening, in place. A pair with no subjects has no
/// pin to offer and is only kept (verify reports what the image then lacks).
/// Nor is one refused whose nominee holds another refused pair's nominee
/// (`legacy` over `legacy::sys`): a stayers' opening of the inner namespace is
/// one of the outer, so the inner pair's pins answer both.
fn write_kept_pairs(
    (withheld, demoted, sites): (&udir::AfterImage, &udir::AfterImage, &udir::DirectiveSites),
    fallen_unseen: &HashMap<DeclId, Vec<Vec<u8>>>,
    builder: &mut MigrateClaimBuilder,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    counters: &mut BTreeMap<String, u64>,
) -> Result<(), String> {
    let mut kept: Vec<(&DeclId, &udir::Applied, bool)> = withheld
        .iter()
        .map(|(d, a)| (d, a, false))
        .chain(demoted.iter().map(|(d, a)| (d, a, true)))
        .collect();
    kept.sort_unstable_by_key(|(d, _, _)| **d);
    let refusable: Vec<&Vec<Vec<u8>>> = withheld
        .iter()
        .filter(|(_, a)| matches!(&a.edit, udir::UdirEdit::Pair { subjects, .. } if !subjects.is_empty()))
        .filter_map(|(d, _)| fallen_unseen.get(d))
        .collect();
    let refused = |d: &DeclId| {
        fallen_unseen.get(d).is_some_and(|path| {
            !refusable.iter().any(|other| other.len() > path.len() && other.starts_with(path))
        })
    };
    for (d, applied, demoted) in kept {
        let udir::UdirEdit::Pair { file, at, semi_lo, subjects, old_site, .. } = &applied.edit
        else {
            continue;
        };
        keep_old_leg(builder, files, *old_site)?;
        if !demoted && refused(d) && !subjects.is_empty() {
            for (k, name) in subjects {
                builder.ensure_subject(*k, name.clone());
            }
            let pins: Vec<_> = subjects.iter().map(|(k, _)| *k).collect();
            let reason = Reason::DirectiveVisibilityUnknown;
            builder.push_refuse(
                *file,
                *semi_lo,
                *at,
                reason,
                pins.clone(),
                pins,
                tiers::T0,
                None,
                files,
            )?;
            builder.push_note(*file, *semi_lo, *at, udir::VisibilityArm::FallbackUnseen.note());
            if builder.census() {
                builder.record_chain(
                    (*file, *semi_lo, *at),
                    subject_names(subjects),
                    vec![dvu_link(udir::VisibilityArm::FallbackUnseen)],
                    files,
                );
            }
            *counters.entry("m4.rq.udir.fallback_refused".to_owned()).or_default() += 1;
            *counters.entry(format!("m4.rq.refused.{}", reason.name())).or_default() += 1;
        }
        let (side, rank) = udir::PAIR_ORDER;
        let claim = InsertClaim {
            file: 0,
            at: *at,
            side,
            rank,
            stance: InsertStance::Keep,
            token: None,
            pieces: Vec::new(),
            subjects: Vec::new(),
            reason: Reason::None,
            tiers: tiers::T0,
            macro_site: None,
            votes: 1,
            notes: Vec::new(),
        };
        builder.push_insertion(*file, claim, None, files)?;
        if !demoted {
            *counters.entry("m4.rq.udir.edits.pair_kept".to_owned()).or_default() += 1;
            continue;
        }
        if let Some((_, off)) = sites.get(d) {
            builder.push_note(*file, *semi_lo, *at, fallback_note(*off));
        }
        *counters.entry("m4.rq.udir.edits.pair_demoted".to_owned()).or_default() += 1;
    }
    Ok(())
}

fn keep_old_leg(
    builder: &mut MigrateClaimBuilder,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    site: Option<ranges::FileRange>,
) -> Result<(), String> {
    if let Some(site) = site {
        let (lo, hi) = (u64::from(site.lo), u64::from(site.hi));
        if builder.stances_at(site.file, lo, hi).is_empty() {
            builder.push_keep(site.file, lo, hi, tiers::T0, None, files)?;
        }
    }
    Ok(())
}

/// WP-361: the note on a claim whose contest adds the directive at `offset` of
/// the claim's file to the plan's directive fallback set: a kept directive's
/// target written from the global namespace (at the target's site), a pair such a
/// target was found through, and a pair demoted by the walks (both at the
/// directive's `;`). The run reads it from the
/// edit set ([`crate::relocate::harness::directive_contests`]).
pub(in crate::relocate) fn fallback_note(offset: u64) -> Vec<u8> {
    format!("{FALLBACK_NOTE}{offset}").into_bytes()
}

/// The prefix of a guarded insertion’s original directive offset.
pub(in crate::relocate) const GUARDED_PAIR_NOTE: &str = "guarded_directive_pair: ";

/// The prefix of [`fallback_note`]'s message.
pub(in crate::relocate) const FALLBACK_NOTE: &str = "directive_fallback: ";

/// The prefix of the note a `pin none` refusal carries at its site, followed by
/// its cause (WP-378; [`pin_none_cause`]): `pins-explain` shows it.
pub(in crate::relocate) const PIN_NONE_NOTE: &str = "pin_none: ";

/// The cause of a refusal left with no pin (WP-378), from what [`movers`] left
/// out of its pin set: `no_unit_holder` when a moving namespace, translation
/// unit or `using enum`'s shadow (WP-580) was set aside (it would have been the
/// pin, but is no unit),
/// `units_stay` when a unit it names stays already (the basis keeps it, so no
/// pin cures the site). `None`: neither (no unit inside the root to name).
fn pin_none_cause(set_aside: bool, stayed: bool) -> Option<&'static str> {
    if set_aside {
        Some("no_unit_holder")
    } else if stayed {
        Some("units_stay")
    } else {
        None
    }
}

/// WP-361: the place of the kept directive whose target `row` writes from the
/// global namespace ([`kept_rooted_pins`]), if it is one.
fn kept_rooted_site(
    ast: &Ast,
    row: &Row,
    kept_rooted: &[(DeclId, Vec<DeclId>)],
    sites: &udir::DirectiveSites,
) -> Option<u64> {
    let d = holder::using_directive_of(ast, row.id)
        .filter(|d| kept_rooted.iter().any(|(k, _)| k == d))?;
    sites.get(&d).map(|(_, off)| *off)
}

/// Both the initial and the rooted landing query must record a stringized
/// certificate at the written site before returning its spelling.
fn retry_split_lookup(
    planned: Result<spell::Spelled, Why>,
    (file, lo, hi): Site,
    notes: &mut Vec<(FileId, u64, u64, Vec<u8>)>,
    retry: impl FnOnce() -> Result<Option<(spell::Spelled, bool)>, String>,
) -> Result<Result<spell::Spelled, Why>, String> {
    if spell::may_retry_split_lookup(&planned)
        && let Some((spelling, stringized)) = retry()?
    {
        if stringized {
            notes.push((file, u64::from(lo), u64::from(hi), STRINGIZED_SPLIT_NOTE.to_vec()));
        }
        return Ok(Ok(spelling));
    }
    Ok(planned)
}

fn lookup_blocker_note(why: Why, blockers: &[Digest], taken: bool) -> Option<Vec<u8>> {
    let deferrable = why.spell() == Some(SpellRejected::AdmitImageLookupFailed)
        || why == Why::Other(Reason::DeclaratorPlacementUnknown);
    if !deferrable || taken || blockers.is_empty() {
        return None;
    }
    let list = blockers.iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
    Some(format!("{LOOKUP_BLOCKER_NOTE}{list}").into_bytes())
}

/// The claims of one site as one (§11.8). Tier-0 `replace`s that write
/// different text (one file's bytes read twice as code in this observer, in
/// two lookup contexts) are first one `refuse(uses_disagree)`, pinned by the
/// union of their pins, `votes` their sum, counted `m4.rq.t0_clash`, as a
/// tier-1 site's landings that disagree are (rule 4; WP-375): no one text is
/// right for both readings, and staying what either names cures it. Never an
/// error, never one reading's text. A tier-1 site's readings, tier 0
/// included, are already one claim ([`combine_landings`]). Then [`merge`].
fn settle(
    mut group: Vec<Claim>,
    counters: &mut BTreeMap<String, u64>,
) -> Result<Option<Claim>, String> {
    let texts: Vec<&Vec<Piece>> = group
        .iter()
        .filter_map(|c| match &c.stance {
            Stance::Replace { pieces, .. } => Some(pieces),
            _ => None,
        })
        .collect();
    if texts.windows(2).any(|w| w[0] != w[1]) {
        let at = group.iter().position(|c| matches!(c.stance, Stance::Replace { .. }));
        let mut refusal: Option<Claim> = None;
        let mut rest = Vec::with_capacity(group.len());
        for c in group {
            let Stance::Replace { pins: p, .. } = c.stance else {
                rest.push(c);
                continue;
            };
            let Some(r) = refusal.as_mut() else {
                let stance = Stance::Refuse { reason: Reason::UsesDisagree.into(), pins: p };
                refusal = Some(Claim { stance, x_arm: false, ..c });
                continue;
            };
            r.votes += c.votes;
            r.notes.extend(c.notes);
            if let Stance::Refuse { pins, .. } = &mut r.stance {
                pins.union(p);
            }
        }
        // The refusal stands where the first `replace` was.
        let Some(refusal) = refusal else { unreachable!("two replaces differ") };
        rest.insert(at.unwrap_or(0).min(rest.len()), refusal);
        group = rest;
        *counters.entry("m4.rq.t0_clash".to_owned()).or_default() += 1;
    }
    let mut claims = group.into_iter();
    let Some(mut prev) = claims.next() else { return Ok(None) };
    for c in claims {
        prev.lookup_blockers.clear();
        merge(&mut prev, c)?;
    }
    Ok(Some(prev))
}

/// Merges a second claim at one site: refuse over replace over keep, pins
/// unioned. Two `replace`s here write the same text ([`settle`]); two that
/// differ fail closed.
fn merge(prev: &mut Claim, c: Claim) -> Result<(), String> {
    prev.notes.extend(c.notes);
    prev.votes = prev.votes.max(c.votes);
    let rank = |s: &Stance| match s {
        Stance::Keep => 0,
        Stance::KeepSpelling(_) => 1,
        Stance::Replace { .. } => 2,
        Stance::Refuse { .. } => 3,
    };
    match (&mut prev.stance, c.stance) {
        (Stance::KeepSpelling(a), Stance::KeepSpelling(b)) if *a != b => {
            return Err(format!(
                "requalify: two retained names at {:?}+{}..{} mean different entities",
                prev.at.file, prev.at.lo, prev.at.hi
            ));
        }
        (Stance::Refuse { pins: a, .. }, Stance::Refuse { pins: b, .. }) => {
            a.union(b);
            prev.x_arm |= c.x_arm;
        }
        (
            Stance::Replace { pieces: a, pins: pa, .. },
            Stance::Replace { pieces: b, pins: pb, .. },
        ) => {
            // [`settle`] refused every site whose `replace`s differ: two here
            // would be a defect, never one silently written over the other.
            if *a != b {
                return Err(format!(
                    "requalify: two names write different text at {:?}+{}..{} (fail closed)",
                    prev.at.file, prev.at.lo, prev.at.hi
                ));
            }
            pa.units.extend(pb.units);
            pa.names.extend(pb.names);
            pa.respelled.extend(pb.respelled);
        }
        (_, s) => {
            if rank(&s) > rank(&prev.stance) {
                prev.stance = s;
                prev.anchor = c.anchor;
                prev.x_arm = c.x_arm;
                prev.at = c.at;
            }
        }
    }
    Ok(())
}

/// A leading global qualifier is allowed, but it alone proves nothing.
/// Check every component of the old root against Kiln's namespace chain.
fn record_old_name(
    classifier: &Classifier<'_, '_>,
    input: &Unit<'_>,
    keys: &mut Keys<'_>,
    ns: &mut NsCache<'_>,
    claim: &Claim,
    path: &dyn Fn(FileId) -> Vec<u8>,
    builder: &mut MigrateClaimBuilder,
) {
    let ast = input.ast();
    let wr = &ast.written_refs;
    let Some(chain) = components(ast, claim.anchor) else { return };
    let n = ns.rule.from.len();
    if chain.len() <= n
        || !chain.iter().rev().take(n).enumerate().all(|(i, &id)| {
            let part = wr.get(id);
            let Some(d) = part.found.or(part.entity) else { return false };
            ast.decls.get(d).kind() == DeclKind::Namespace
                && ns.path_with_anon(ast, d) == ns.rule.from[..=i]
        })
    {
        return;
    }
    // A claim may cover only its first token. Join a diagnostic
    // on any other component of the same written chain to that claim.
    let components: Vec<_> = chain
        .iter()
        .filter_map(|&id| {
            let range = wr.get(id).range;
            let (file, lo) = input.sm().offset_of(range.lo)?;
            let (last, hi) = input.sm().offset_of(range.hi)?;
            (file == claim.at.file && file == last && lo < hi && u64::from(lo) >= claim.at.hi)
                .then_some((u64::from(lo), u64::from(hi)))
        })
        .collect();
    let anchor = wr.get(claim.anchor);
    for d in classifier.found(claim.anchor, anchor).unwrap_or_default() {
        let owner = namespace_scope_unit(ast, keys, d);
        let (Ok(entity), Ok(unit)) = (keys.key_id(d), keys.unit_id(owner)) else { continue };
        builder.old_names.insert(crate::relocate::blocks::OldName {
            path: path(claim.at.file),
            lo: claim.at.lo,
            hi: claim.at.hi,
            entity,
            unit,
            components: components.clone(),
            enumerator: (ast.decls.get(d).kind() == DeclKind::EnumConstant)
                .then(|| keys.designator(d))
                .flatten(),
        });
    }
}

/// The namespaces each component before the anchor found, leader first.
fn qualifier_sets(
    classifier: &Classifier<'_, '_>,
    ast: &Ast,
    anchor: WrittenRefId,
) -> Vec<Vec<DeclId>> {
    let wr = &ast.written_refs;
    let mut out = Vec::new();
    let mut cur = anchor;
    for _ in 0..MAX_NS_DEPTH {
        match wr.get(cur).qualifier.link() {
            QualLink::Entry(q) => {
                out.push(classifier.found(q, wr.get(q)).unwrap_or_default());
                cur = q;
            }
            QualLink::None | QualLink::Global | QualLink::Specifier => break,
        }
    }
    out.reverse();
    out
}

/// The names a written name looked up, for §11.9 (3): Kiln's looked-up names
/// (`lookup_names`, §18.16) of every component from the anchor to the leader;
/// for a component with none recorded, the name of its recorded declaration.
fn row_names(ast: &Ast, anchor: WrittenRefId) -> Vec<Symbol> {
    let wr = &ast.written_refs;
    let mut out = Vec::new();
    let mut cur = anchor;
    for _ in 0..MAX_NS_DEPTH {
        let looked: Vec<Symbol> =
            wr.lookup_names(cur).iter().filter_map(|n| n.as_ident()).collect();
        if looked.is_empty() {
            out.extend(anchor_name(ast, cur));
        } else {
            out.extend(looked);
        }
        match wr.get(cur).qualifier.link() {
            QualLink::Entry(q) => cur = q,
            QualLink::None | QualLink::Global | QualLink::Specifier => break,
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The name `anchor` as it is written, with its qualifier: the first of Kiln's
/// looked-up names of each component. A name that is no identifier, such as that of
/// an operator, is the display of its declaration.
fn spelled_name(ast: &Ast, anchor: WrittenRefId) -> Vec<u8> {
    let wr = &ast.written_refs;
    let mut parts = Vec::new();
    let mut cur = anchor;
    for _ in 0..MAX_NS_DEPTH {
        let written = match wr.lookup_names(cur).first() {
            Some(name) => name.as_ident(),
            None => anchor_name(ast, cur),
        };
        parts.push(written.map_or_else(
            || chain_name(ast, wr.get(cur)),
            |name| ast.symbols().as_str(name).to_owned(),
        ));
        match wr.get(cur).qualifier.link() {
            QualLink::Entry(q) => cur = q,
            QualLink::Global => {
                parts.push(String::new());
                break;
            }
            QualLink::None | QualLink::Specifier => break,
        }
    }
    parts.reverse();
    parts.join("::").into_bytes()
}

/// A component's recorded declaration's name.
fn anchor_name(ast: &Ast, anchor: WrittenRefId) -> Option<Symbol> {
    let r = ast.written_refs.get(anchor);
    r.found.or(r.entity).and_then(|d| ast.decls.get(d).name().as_ident())
}

/// §11.9 (1) for `shadow_dead`, `step_disagree` (253r2 §2.6) and
/// `inline_view` (WP-249 FR1): the units of every declaration on the routes
/// the walk read ([`Row::route_decls`]) and the holder's.
///
/// Only units are pins (WP-300): a namespace on a route is no unit of the members
/// fact, so it is left out (`non_units`), never pinned.
fn route_pins(classifier: &Classifier<'_, '_>, ast: &Ast, keys: &Keys<'_>, row: &Row) -> Pins {
    if let Some(subjects) = classifier.alias_subjects(row.id) {
        return Pins { paired_fallback: subjects.to_vec(), ..Pins::default() };
    }
    let mut units: Vec<DeclId> =
        row.route_decls.iter().map(|&d| namespace_scope_unit(ast, keys, d)).collect();
    if let Some(u) = classifier.writer_unit_of(keys, row.id) {
        units.push(u);
    }
    let (units, non_units) =
        units.into_iter().partition(|&u| ast.decls.get(u).kind() != DeclKind::Namespace);
    Pins { units, names: row_names(ast, row.id), non_units, ..Pins::default() }
}

/// WP-398: `pins` and the units of the carriers of the entities that bring an
/// argument-dependent route's namespace to `row`'s name ([`Row::bringers`]). A
/// name P0 would edit because a moving bringer took its route away is refused
/// (`crossing`, `pasted`) with a pin that cures it: staying the bringer keeps
/// the route. [`route_pins`] has them already (they are on the routes read).
fn with_bringers(row: &Row, mut pins: Pins) -> Pins {
    pins.units.extend(row.bringers.iter().copied());
    pins
}

/// WP-351: the directives on `row`'s routes that the after-image pairs (Kiln's
/// recorded routes), which the claims walk again unpaired when `row` is a
/// declarator Kiln does not certify through them.
fn route_pairs(row: &Row, after_image: &udir::AfterImage) -> Vec<DeclId> {
    row.route_decls
        .iter()
        .copied()
        .filter(|d| {
            matches!(after_image.get(d).map(|a| &a.edit), Some(udir::UdirEdit::Pair { .. }))
        })
        .collect()
}

/// Pin the movers of an actual paired directive on Kiln's recorded route.
/// A later fold can drop the pair when those units stay.
fn paired_route_movers(row: &Row, after_image: &udir::AfterImage) -> Vec<(Digest, String)> {
    row.route_decls
        .iter()
        .filter_map(|decl| match &after_image.get(decl)?.edit {
            udir::UdirEdit::Pair { subjects, .. } => Some(subjects),
            _ => None,
        })
        .flatten()
        .cloned()
        .collect()
}

/// The movers U1 keyed for pair `d`.
fn pair_subjects(after_image: &udir::AfterImage, d: DeclId) -> Vec<(Digest, String)> {
    match after_image.get(&d).map(|a| &a.edit) {
        Some(udir::UdirEdit::Pair { subjects, .. }) => subjects.clone(),
        _ => Vec::new(),
    }
}

/// WP-398: the namespace whose movers a spelling refusal through a pair of
/// `nominee` pins, and whether `nominee` is the root (`from`). Below the root,
/// the nominee. The root itself would pin every mover of the root (staying them
/// all keeps it whole): the namespace under the root that the written name's
/// leader names, through the root's directive, instead; none when the leader
/// names none (U1's keys then pin).
fn paired_scope(
    ast: &Ast,
    ns_cache: &mut NsCache,
    from: &[Vec<u8>],
    nominee: DeclId,
    leader: Option<DeclId>,
) -> Option<(DeclId, bool)> {
    let path = ns_cache.path_with_anon(ast, nominee);
    if !path.starts_with(from) {
        return None;
    }
    if path.as_slice() == from {
        let n = leader?;
        let p = ns_cache.path_with_anon(ast, n);
        return (p.len() > from.len() && p.starts_with(from)).then_some((n, true));
    }
    Some((nominee, false))
}

/// WP-398: the units declared in this unit in the root openings that hold an
/// opening of `ns` (a namespace under the root) or of a namespace below it. Such
/// an opening, in a root opening the plan splits, is opened on both sides (the
/// wrap renames its opening, the stayers are wrapped back), so staying `ns`'s
/// own movers leaves it in the movers' part and the name its leader writes
/// ambiguous through the root's pair; with every unit of those root openings
/// staying, they are not split. A unit as [`namespace_scope_unit`] reads it.
fn root_scope_units(
    ast: &Ast,
    keys: &Keys<'_>,
    world: &World<'_>,
    ns_cache: &mut NsCache,
    ns: DeclId,
) -> Vec<DeclId> {
    let path = ns_cache.path_with_anon(ast, ns);
    let roots: HashSet<DeclId> = ast
        .decls
        .ids()
        .filter(|&d| {
            ast.decls.get(d).kind() == DeclKind::Namespace
                && ns_cache.path_with_anon(ast, d).starts_with(&path)
        })
        .filter_map(|d| world.root_of(d))
        .collect();
    let mut units: Vec<DeclId> = ast
        .decls
        .ids()
        .filter(|&d| {
            ast.decls.get(d).kind() != DeclKind::Namespace
                && ast
                    .decls
                    .get(d)
                    .ctx()
                    .is_some_and(|p| ast.decls.get(p).kind() == DeclKind::Namespace)
                && world.root_of(d).is_some_and(|r| roots.contains(&r))
        })
        .map(|d| namespace_scope_unit(ast, keys, d))
        .collect();
    units.sort_unstable();
    units.dedup();
    units
}

/// WP-398: the units declared in this unit in namespace `ns` or below it. A
/// namespace member's unit ([`namespace_scope_unit`]); which of them move is
/// [`movers`]'.
fn nominee_units_of(ast: &Ast, keys: &Keys<'_>, ns_cache: &mut NsCache, ns: DeclId) -> Vec<DeclId> {
    let path = ns_cache.path_with_anon(ast, ns);
    let mut units: Vec<DeclId> = ast
        .decls
        .ids()
        .filter(|&d| {
            ast.decls.get(d).kind() != DeclKind::Namespace
                && ast.decls.get(d).ctx().is_some_and(|p| {
                    ast.decls.get(p).kind() == DeclKind::Namespace
                        && ns_cache.path_with_anon(ast, p).starts_with(&path)
                })
        })
        .map(|d| namespace_scope_unit(ast, keys, d))
        .collect();
    units.sort_unstable();
    units.dedup();
    units
}

/// Defence in depth: every `UsingDirective` target row is `RowClass::D` with
/// empty `through` (using-declarations cannot name a namespace) unless
/// pre-empted by `X`/`L`/`A`/`O`, which cannot deliver a `T0` non-macro
/// `Replace` claim at the directive's span.
fn independent_nomination(rows: &[Row], id: WrittenRefId) -> bool {
    rows.binary_search_by_key(&id, |row| row.id)
        .is_ok_and(|index| rows[index].class == RowClass::D && rows[index].through.is_empty())
}

/// WP-263 (`spec/migrate.md` §11.5): the claim writer's keep of a directive
/// the session requires respelled whole becomes that respelling. Only an
/// ordinary keep at exactly the required tier-0 file range is replaced: a
/// refused claim stays refused, so the delivery check fails and the session
/// is not used. Returns whether the claim was respelled.
fn respell_kept_nomination(
    claims: &mut [Claim],
    id: WrittenRefId,
    (file, lo, hi): Site,
    spelling: impl FnOnce() -> Option<Stance>,
) -> bool {
    let Some(claim) = claims.iter_mut().find(|claim| {
        claim.anchor == id
            && (claim.at.file, claim.at.lo, claim.at.hi) == (file, u64::from(lo), u64::from(hi))
            && claim.at.tier == tiers::T0
            && claim.at.macro_site.is_none()
            && matches!(claim.stance, Stance::Keep)
    }) else {
        return false;
    };
    let Some(stance) = spelling() else { return false };
    claim.stance = stance;
    true
}

fn delivers_nomination(
    id: WrittenRefId,
    (file, lo, hi): Site,
    spelling: &[u8],
    claims: &[Claim],
    builder: &MigrateClaimBuilder,
) -> bool {
    let (lo, hi) = (u64::from(lo), u64::from(hi));
    let overlaps = |f, l, h| f == file && l < hi && lo < h;
    if builder.replace_sites().chain(builder.refuse_sites()).any(|(f, l, h)| overlaps(f, l, h)) {
        return false;
    }
    let mut found = claims.iter().filter(|claim| overlaps(claim.at.file, claim.at.lo, claim.at.hi));
    let Some(claim) = found.next() else { return false };
    if found.next().is_some()
        || claim.anchor != id
        || claim.at.lo != lo
        || claim.at.hi != hi
        || claim.at.tier != tiers::T0
        || claim.at.macro_site.is_some()
    {
        return false;
    }
    let Stance::Replace { pieces, .. } = &claim.stance else { return false };
    pieces
        .iter()
        .try_fold(spelling, |rest, piece| match piece {
            Piece::Literal(text) | Piece::Identifier { text, .. } | Piece::Spelled { text, .. } => {
                rest.strip_prefix(text.as_slice())
            }
            Piece::Copy(_) | Piece::Dependent { .. } => None,
        })
        .is_some_and(<[u8]>::is_empty)
}

/// WP-351: the target of a directive whose pair writes it from the global
/// namespace names no unit (its found declaration is a namespace, its holder the
/// directive): its claim pins the pair's subjects, the movers U1 keyed for it, so
/// a `contested` site (a header whose includers write it differently) pins units
/// the fold knows.
fn rooted_target_pins(
    ast: &Ast,
    row: &Row,
    after_image: &udir::AfterImage,
    mut stance: Stance,
) -> Stance {
    let Some(udir::UdirEdit::Pair { subjects, rooted: true, .. }) =
        holder::using_directive_of(ast, row.id).and_then(|d| after_image.get(&d)).map(|a| &a.edit)
    else {
        return stance;
    };
    if let Stance::Replace { pins, .. } | Stance::Refuse { pins, .. } = &mut stance {
        *pins = Pins { paired_movers: subjects.clone(), ..Pins::default() };
    }
    stance
}

/// WP-361: a kept directive's target written from the global namespace names no
/// unit the fold knows (its found declaration is a namespace, its holder the
/// directive), so its claim pins nothing: pinning the subjects of the pairs it was
/// found through cannot cure a contest over it (another mover keys the pair each
/// round). Its claim carries the fallback note ([`fallback_note`]), so another
/// includer's `keep` there adds the directive to the plan's fallback set, and from
/// the next round every includer keeps it as written ([`super::rows`]).
fn kept_rooted_pins(
    ast: &Ast,
    row: &Row,
    kept_rooted: &[(DeclId, Vec<DeclId>)],
    mut stance: Stance,
) -> Stance {
    if !holder::using_directive_of(ast, row.id)
        .is_some_and(|d| kept_rooted.iter().any(|(k, _)| *k == d))
    {
        return stance;
    }
    if let Stance::Replace { pins, .. } | Stance::Refuse { pins, .. } = &mut stance {
        *pins = Pins::default();
    }
    stance
}

/// §11.9 (1): the holder's unit (unless `rooted`: 195-Ka §4, `mb1`) and the
/// units of the found declarations.
///
/// Either can be a namespace (WP-378): Kiln's holder (`enclosing`, spec/ast.md
/// §18.3) is one when no declaration holds the name (an explicit instantiation of
/// a function or variable declares nothing, so its names are the namespace's), a
/// found declaration when the name is a namespace's (`legacy` in `legacy::f`).
/// [`movers`] never makes either a pin.
///
/// The target of an alias at the movers' view names no unit: its pins are the units
/// that hold the alias there (U3), so refuting the target turns the alias back.
fn holder_and_found(
    classifier: &Classifier<'_, '_>,
    ast: &Ast,
    keys: &Keys<'_>,
    id: WrittenRefId,
    rooted: bool,
) -> Pins {
    if let Some(subjects) = classifier.alias_subjects(id) {
        return Pins { paired_fallback: subjects.to_vec(), ..Pins::default() };
    }
    let r = ast.written_refs.get(id);
    let mut units: Vec<DeclId> = classifier
        .found(id, r)
        .unwrap_or_default()
        .iter()
        .map(|&d| namespace_scope_unit(ast, keys, d))
        .collect();
    if !rooted && let Some(u) = classifier.writer_unit_of(keys, id) {
        units.push(u);
    }
    Pins { units, names: row_names(ast, id), ..Pins::default() }
}

/// The pin set of a refusal (§11.9, RQ-11): the movers among the units of (1);
/// if none, the movers among [`Pins::holders`] (a `family_split` whose anchors
/// all stay: staying the moving holders lands every landing on a keep); if
/// none, the movers declaring the anchor's name (3); if none, empty
/// (`pin none`). A mover is a unit inside the root (π not `Out`) the basis does
/// not keep in place; `(2)` is the judge's (K3).
fn resolve_pins<L: BasisPartLoader>(
    unit: &Unit<'_>,
    world: &mut World<'_>,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    file_cache: &mut FileCache<'_>,
    pins: &Pins,
    movers_by_name: &mut Option<HashMap<Symbol, Vec<DeclId>>>,
) -> Result<Movers, String> {
    let ast = unit.ast();
    let mut first = movers(unit, world, keys, basis, file_cache, pins.units.iter().copied())?;
    if !pins.paired_movers.is_empty() {
        first.keys.extend(pins.paired_movers.iter().cloned());
        first.keys.sort_by_key(|(key, _)| *key);
        first.keys.dedup_by_key(|(key, _)| *key);
    }
    if first.keys.is_empty() && !pins.holders.is_empty() {
        let held = movers(unit, world, keys, basis, file_cache, pins.holders.iter().copied())?;
        if !held.keys.is_empty() {
            return Ok(Movers {
                keys: held.keys,
                set_aside: first.set_aside || held.set_aside,
                stayed: first.stayed || held.stayed,
            });
        }
    }
    if first.keys.is_empty() && !(pins.paired_fallback.is_empty() && pins.paired_units.is_empty()) {
        let paired =
            movers(unit, world, keys, basis, file_cache, pins.paired_units.iter().copied())?;
        let mut keys = paired.keys;
        keys.extend(pins.paired_fallback.iter().cloned());
        keys.sort_by_key(|(key, _)| *key);
        keys.dedup_by_key(|(key, _)| *key);
        if !keys.is_empty() {
            return Ok(Movers { keys, set_aside: first.set_aside, stayed: first.stayed });
        }
    }
    if !first.keys.is_empty() || pins.names.is_empty() {
        return Ok(first);
    }
    let index = movers_by_name.get_or_insert_with(|| {
        let mut m: HashMap<Symbol, Vec<DeclId>> = HashMap::new();
        for d in ast.decls.ids() {
            let decl = ast.decls.get(d);
            if matches!(decl.kind(), DeclKind::Namespace | DeclKind::TranslationUnit) {
                continue;
            }
            if let Some(s) = decl.name().as_ident() {
                m.entry(s).or_default().push(d);
            }
        }
        m
    });
    let named: Vec<DeclId> = pins
        .names
        .iter()
        .filter_map(|n| index.get(n))
        .flatten()
        .map(|&d| namespace_scope_unit(ast, keys, d))
        .collect();
    let named = movers(unit, world, keys, basis, file_cache, named.into_iter())?;
    Ok(Movers {
        keys: named.keys,
        set_aside: first.set_aside || named.set_aside,
        stayed: first.stayed || named.stayed,
    })
}

/// The identifier a component's found declaration is named by, if one.
fn component_ident(
    classifier: &Classifier<'_, '_>,
    ast: &Ast,
    id: WrittenRefId,
) -> Option<Vec<u8>> {
    let r = ast.written_refs.get(id);
    let d = r
        .found
        .or(r.entity)
        .or_else(|| classifier.found(id, r).and_then(|set| set.first().copied()))?;
    let s = ast.decls.get(d).name().as_ident()?;
    Some(ast.symbols().as_str(s).as_bytes().to_vec())
}

/// The X arm (195-Ka §4): why a class X name P0 would edit cannot be edited,
/// and where its refusal is anchored. `None` when the name is written in a
/// read-only file (the fold's `h_ro`) or a component is in one.
fn x_arm(
    unit: &Unit<'_>,
    sites: &Sites<'_, '_>,
    file_cache: &mut FileCache<'_>,
    classifier: &Classifier<'_, '_>,
    anchor: WrittenRefId,
    main: FileId,
) -> Option<(At, Reason)> {
    let ast = unit.ast();
    let sm = unit.sm();
    let wr = &ast.written_refs;
    let r = wr.get(anchor);
    let (_, class) = file_cache.expansion_class(sm, r.range.lo)?;
    if class == FileClass::ReadOnly {
        return None;
    }
    let mut chain = vec![anchor];
    let mut cur = anchor;
    for _ in 0..MAX_NS_DEPTH {
        match wr.get(cur).qualifier.link() {
            QualLink::Entry(q) => {
                chain.push(q);
                cur = q;
            }
            QualLink::None | QualLink::Global | QualLink::Specifier => break,
        }
    }
    chain.reverse();
    let mut reason = None;
    let mut refused_at = None;
    for &c in &chain {
        let spelling = component_ident(classifier, ast, c).unwrap_or_default();
        match sites.name_token(wr.get(c).range, &spelling) {
            Located::At { .. } => {}
            Located::Refused { reason: why, at, .. } => {
                reason = Some(match why {
                    SiteReason::MacroBody => Reason::MacroBody,
                    SiteReason::NotOwned => return None,
                    _ => Reason::Crossing,
                });
                refused_at = at;
                break;
            }
        }
    }
    // A name whose tokens Kiln writes in more than one place (`MK(T)` with
    // body `legacy::T`): `crossing`, not the place of its first component
    // (design macro-sites §1.4, §8; Kiln's `NoWritten::Mixed`).
    let whole = Span::new(wr.qualified_lo(anchor), r.range.hi);
    if reason == Some(Reason::MacroBody)
        && unit
            .pp_record()
            .is_some_and(|pp| matches!(pp.written_range(sm, whole), Err(NoWritten::Mixed)))
    {
        reason = Some(Reason::Crossing);
    }
    // Every component located (each a token of a file): the name is X only as
    // a whole. Kiln's range of the whole name (KM-2's `written_range`) is the
    // invocation's bytes at tier 0 when the name is a whole expansion that is
    // no one argument's text (`not_plain`, design macro-sites §8; a whole
    // expansion of one argument, `ID(legacy::x)`, is that argument's bytes at
    // tier 1); otherwise its components are written in more than one place
    // (`crossing`).
    let reason =
        reason.unwrap_or_else(|| match ranges::file_range_or_why_in(&unit.tokens(), whole) {
            Ok(fr) if fr.tier == Tier::File && (whole.lo.is_macro() || whole.hi.is_macro()) => {
                Reason::NotPlain
            }
            _ => Reason::Crossing,
        });
    let at = anchor_at(unit, r.range.lo, reason, refused_at, main);
    Some((at, reason))
}

/// Where a refusal of a name that has no editable range is anchored (09
/// §11.2): the outermost invocation when the name came from an expansion,
/// else the range the site check gave, else the main file's start.
fn anchor_at(
    unit: &Unit<'_>,
    lo: Loc,
    reason: Reason,
    refused_at: Option<(FileId, u64, u64)>,
    main: FileId,
) -> At {
    if let Some((file, ilo, ihi)) = invocation_range(unit, lo) {
        let tier = if reason == Reason::MacroBody { tiers::T2 } else { tiers::X };
        return At {
            file,
            lo: ilo,
            hi: ihi,
            tier,
            macro_site: invocation_macro_site(unit, lo, file),
        };
    }
    if let Some((file, alo, ahi)) = refused_at {
        let tier = if reason == Reason::Crossing { tiers::X } else { tiers::T0 };
        return At { file, lo: alo, hi: ahi, tier, macro_site: None };
    }
    At { file: main, lo: 0, hi: 0, tier: tiers::X, macro_site: None }
}

/// Where a refusal of a name that is not class D or N is anchored: its
/// editable range when it has one, else as [`x_arm`]'s.
fn refusal_at(
    unit: &Unit<'_>,
    sites: &Sites<'_, '_>,
    file_cache: &mut FileCache<'_>,
    classifier: &Classifier<'_, '_>,
    anchor: WrittenRefId,
    main: FileId,
) -> Option<At> {
    let r = unit.ast().written_refs.get(anchor);
    if let Some((site, key)) = classifier.body_site(anchor, r, file_cache) {
        return Some(body_at(unit, site, key));
    }
    classifier
        .editable(anchor, r, file_cache)
        .map(|site| editable_at(unit, r.range.lo, site))
        .or_else(|| x_arm(unit, sites, file_cache, classifier, anchor, main).map(|(at, _)| at))
}

fn plain_at((file, lo, hi): Site) -> At {
    At { file, lo: u64::from(lo), hi: u64::from(hi), tier: tiers::T0, macro_site: None }
}

/// The site a row is a landing of, and its claim there: its tier-1 or tier-2
/// site ([`Row::landing`], [`landing_at`]), or the tier-1 site its plain text
/// is also read as in this observer ([`tier0_readings`], tier 0).
fn reading(
    unit: &Unit<'_>,
    row: &Row,
    r: &slip_kiln::kiln::ast::written_refs::WrittenRef,
    t0_readings: &HashMap<WrittenRefId, Site>,
) -> Option<(Site, At)> {
    match row.landing {
        Some(site) => Some((site, landing_at(unit, r.range.lo, row, site))),
        None => t0_readings.get(&row.id).map(|&site| (site, plain_at(site))),
    }
}

/// WP-375 (`spec/migrate.md` §11.8): the rows whose whole written name is
/// plain tier-0 text with the very range of a tier-1 site of this observer
/// (`sites`, by landings): the same bytes, read once as argument text and once
/// as code, as an X-macro file is when it is included under a macro and again
/// as plain code. Each is one more landing of that site, so the site's rules 1
/// to 4 read every reading of its bytes. A class D or N anchor's range is its
/// claim site; another class's is Kiln's editable range of its whole name
/// ([`Classifier::editable`]), asked only for a row that starts inside a site.
fn tier0_readings(
    classifier: &Classifier<'_, '_>,
    ast: &Ast,
    rows: &[Row],
    sites: &HashMap<Site, usize>,
    file_cache: &mut FileCache<'_>,
) -> HashMap<WrittenRefId, Site> {
    let mut out = HashMap::new();
    if sites.is_empty() {
        return out;
    }
    let mut by_file: HashMap<FileId, Vec<(u32, u32)>> = HashMap::new();
    for &(file, lo, hi) in sites.keys() {
        by_file.entry(file).or_default().push((lo, hi));
    }
    for row in rows {
        if row.landing.is_some()
            || row.class == RowClass::X
            || matches!(row.proposal, Proposal::Prefix | Proposal::Tail)
        {
            continue;
        }
        let site = match row.class {
            RowClass::D | RowClass::N => row.site,
            _ => {
                let Some((file, off)) = row.at else { continue };
                let inside = by_file
                    .get(&file)
                    .is_some_and(|v| v.iter().any(|&(lo, hi)| lo <= off && off < hi));
                if !inside {
                    continue;
                }
                classifier.editable(row.id, ast.written_refs.get(row.id), file_cache)
            }
        };
        if let Some(site) = site
            && sites.contains_key(&site)
        {
            out.insert(row.id, site);
        }
    }
    out
}

/// A claim at a tier-1 site (`Row::landing`): tier bit 1, and the outermost
/// invocation the bytes are an argument of (`spec/edits.md` §4.2).
fn argument_at(unit: &Unit<'_>, lo_loc: Loc, site: Site) -> At {
    let (file, lo, hi) = site;
    At {
        file,
        lo: u64::from(lo),
        hi: u64::from(hi),
        tier: tiers::T1,
        macro_site: invocation_macro_site(unit, lo_loc, file),
    }
}

/// A row's claim at its editable range: tier 0 for file text, tier 1 for an
/// argument's (a macro location).
fn editable_at(unit: &Unit<'_>, lo_loc: Loc, site: Site) -> At {
    if lo_loc.is_macro() { argument_at(unit, lo_loc, site) } else { plain_at(site) }
}

/// A claim at a tier-2 site (`Row::body`): tier bit 2, and the `#define`'s
/// own name token as its `MacroSite` (`spec/edits.md` §4.2; design
/// macro-sites §1.4), read from Kiln's definition.
fn body_at(unit: &Unit<'_>, site: Site, key: BodyKey) -> At {
    let (file, lo, hi) = site;
    let macro_site = unit.pp_record().and_then(|pp| {
        let name = pp.def(key.def).def.span();
        let sm = unit.sm();
        let (f, nlo) = sm.offset_of(name.lo)?;
        let (g, nhi) = sm.offset_of(name.hi)?;
        let text = sm.text(f).as_bytes().get(nlo as usize..nhi as usize)?;
        (f == file && g == file)
            .then(|| MacroSite { name_start: u64::from(nlo), name: text.to_vec() })
    });
    At { file, lo: u64::from(lo), hi: u64::from(hi), tier: tiers::T2, macro_site }
}

/// Where a landing of `site` is claimed: tier 2 for a row written in a
/// replacement list, else tier 1.
fn landing_at(unit: &Unit<'_>, lo_loc: Loc, row: &Row, site: Site) -> At {
    match row.body {
        Some(key) => body_at(unit, site, key),
        None => argument_at(unit, lo_loc, site),
    }
}

/// The moving explicit and partial specializations that a written name declares, by the
/// name's terminal: the key of each, and after it those of the movers that its text
/// writes ([`tied_movers`]), such as a friend. Such a unit has no opening, and its name
/// names the template: only what respells the name moves it and them.
fn respelled_specializations<L: BasisPartLoader>(
    unit: &Unit<'_>,
    (rule, ties): (&MigrateRule, &FriendTies),
    rows: &[Row],
    world: &mut World<'_>,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    (file_cache, ns_cache): (&mut FileCache<'_>, &mut NsCache<'_>),
) -> Result<BTreeMap<WrittenRefId, Vec<(Digest, String)>>, String> {
    let ast = unit.ast();
    let mut out = BTreeMap::new();
    for row in rows {
        let name = row.terminal;
        let Some(d) = ast.written_refs.declared(name).filter(|_| !out.contains_key(&name)) else {
            continue;
        };
        let explicit = SpecKind::ExplicitSpecialization;
        let whole = ast.spec_info(d).filter(|(_, i)| i.kind == explicit).map(|(_, i)| i.template);
        let partial = || ast.partial_spec_info(d).map(|(_, i)| i.template);
        let Some(of) = whole.or_else(partial) else { continue };
        // The text of `d` is outside the root: it is where its template is.
        if world.side(of) != Side::M {
            continue;
        }
        let u = namespace_scope_unit(ast, keys, d);
        let Some(key) = unit_key(ast, unit.sm(), keys, file_cache, u) else { continue };
        // For safety: the fold's S7 keeps a specialization on the side of its template,
        // which moves here.
        if !basis.is_stay(&key)? {
            let mut moving = vec![(key, slip_digest::display_name(ast, u))];
            let mut seen = BTreeSet::from([key]);
            moving.extend(tied_movers(ast, keys, ns_cache, rule, ties, basis, key, &mut seen)?);
            out.insert(name, moving);
        }
    }
    Ok(out)
}

/// Give each of `respelled` to the `replace` of its own name, else to those of the
/// targets of the aliases that the name goes through. Returns those of names that go
/// through a using-directive, by directive. One that no edit gets is written by none.
fn attach_respelled(
    ast: &Ast,
    classifier: &Classifier<'_, '_>,
    respelled: BTreeMap<WrittenRefId, Vec<(Digest, String)>>,
    claims: &mut [Claim],
) -> Respelled {
    let mut through = Respelled::new();
    for (name, moving) in respelled {
        let chain = components(ast, name).unwrap_or_default();
        let mut own = false;
        for claim in claims.iter_mut().filter(|c| chain.contains(&c.anchor)) {
            if let Stance::Replace { pins, .. } = &mut claim.stance {
                pins.respelled.extend(moving.iter().cloned());
                own = true;
            }
        }
        if !own {
            for d in classifier.led_through(name) {
                through.entry(d).or_default().extend(moving.iter().cloned());
            }
        }
    }
    if through.is_empty() {
        return through;
    }
    for claim in claims {
        if let Stance::Replace { pins, .. } = &mut claim.stance
            // The rewritten target of a directive names what stays (`rooted_view`). What
            // moves is found through the insertion beside it ([`with_respelled`]).
            && let Some(d) = holder::namespace_alias_of(ast, claim.anchor)
            && let Some(moving) = through.get(&d)
        {
            pins.respelled.extend(moving.iter().cloned());
        }
    }
    through
}

/// The components of the written name `anchor` heads, anchor first, back to
/// its leader (`qualifier` entry links); `None` past [`MAX_NS_DEPTH`].
fn components(ast: &Ast, anchor: WrittenRefId) -> Option<Vec<WrittenRefId>> {
    let wr = &ast.written_refs;
    let mut out = Vec::new();
    let mut cur = anchor;
    for _ in 0..MAX_NS_DEPTH {
        out.push(cur);
        match wr.get(cur).qualifier.link() {
            QualLink::Entry(q) => cur = q,
            QualLink::None | QualLink::Global | QualLink::Specifier => return Some(out),
        }
    }
    None
}

/// The chain of every component of the written name `anchor` heads (leader
/// through anchor) back to its argument bytes ([`landings::chain`]): the
/// first fault.
fn landing_chain(unit: &Unit<'_>, ast: &Ast, anchor: WrittenRefId) -> Result<(), Fault> {
    let wr = &ast.written_refs;
    for c in components(ast, anchor).ok_or(Fault::RecordGap)? {
        landings::chain(unit, wr.get(c).range.lo)?;
    }
    Ok(())
}

impl Guard {
    /// The refusal a chain fault gives (design macro-sites §6 A1).
    fn of(fault: Fault) -> Guard {
        Guard { reason: Reason::Crossing, cause: fault.name() }
    }

    /// The refusal a site's fates give (design macro-sites §1.2 (P), §6 A3).
    fn of_block(block: Block) -> Guard {
        match block {
            Block::Pasted => Guard { reason: Reason::Pasted, cause: "paste_edge" },
            Block::Invoked => Guard { reason: Reason::Crossing, cause: "invoked" },
            Block::Directive => Guard { reason: Reason::Crossing, cause: "directive_use" },
            Block::Unrecorded => Guard { reason: Reason::Crossing, cause: "record_gap" },
        }
    }

    /// §1.2 (C): a delivered copy that is no row of this name at this site.
    const USE_UNRECORDED: Guard = Guard { reason: Reason::Crossing, cause: "use_unrecorded" };
}

/// What Kiln's fates show of one tier-1 site (WP-374) or tier-2 site
/// (WP-373, [`body_fates`]) in one observer (design macro-sites §1.2 (C),
/// (P), (S), §6 A3, §1.4).
#[derive(Clone, Debug, Default)]
struct SiteFates {
    /// Why a `replace` here would write a copy that is not a proved name.
    guard: Option<Guard>,
    /// The further causes, after the guard's, a tier-2 site's fates give:
    /// noted and counted wherever the guard's cause is (empty at tier 1).
    also: Vec<&'static str>,
    /// `stringized <macro>`: the macros whose `#` made a string of the site's
    /// tokens.
    notes: BTreeSet<Vec<u8>>,
}

impl SiteFates {
    // Both arguments and replacement-list tokens can carry a stringizer.
    // Only argument records with all copies accounted for can supply a write.
    // `unanswered`: the lookup of the write was refused without an answer.
    fn argument_offer(&self, tier: Tier, side: Side, unanswered: bool) -> bool {
        tier == Tier::MacroArgument
            && side == Side::M
            && self.guard.is_none()
            && (self.stringized() || unanswered)
    }

    fn stringized(&self) -> bool {
        self.notes.iter().any(|n| n.starts_with(b"stringized "))
    }
}

/// The fates of every written token of a tier-1 site: each component (leader
/// through anchor) of each landing `anchors` names is a location the parser
/// received; Kiln's `spelled_in` gives the argument token it was written as,
/// and `fates` every copy of that token. (P): a pasted, invoked, directive or
/// unrecorded copy refuses ([`Block`]). (C): each delivered copy must be one
/// of the landings' component locations, else `use_unrecorded`. A landing
/// location that is no `Delivered` of its written token, or that Kiln does
/// not place in argument text, is a record that disagrees: `record_gap`.
/// Stringized copies give the notes (§1.2 (S), verify's G-str proves them).
fn site_fates(unit: &Unit<'_>, ast: &Ast, anchors: &[WrittenRefId]) -> SiteFates {
    let wr = &ast.written_refs;
    let sm = unit.sm();
    let pp = unit.pp_record();
    let mut rows: HashSet<Loc> = HashSet::new();
    let mut written: BTreeMap<Loc, Vec<Loc>> = BTreeMap::new();
    let mut gap = pp.is_none();
    for &a in anchors {
        let Some(cs) = components(ast, a) else {
            gap = true;
            continue;
        };
        for c in cs {
            let l = wr.get(c).range.lo;
            rows.insert(l);
            match pp.map(|pp| pp.spelled_in(sm, l)) {
                Some(SpelledIn::Arg(at)) => written.entry(at).or_default().push(l),
                _ => gap = true,
            }
        }
    }
    let mut out = SiteFates::default();
    let mut block: Option<Block> = None;
    let mut unrowed = false;
    for (&at, received) in &written {
        let account = Account::of(pp, sm, at);
        if let Some(b) = account.block() {
            block = Some(block.map_or(b, |c| c.min(b)));
        }
        let delivered: HashSet<Loc> = account.delivered.iter().map(|&(_, l)| l).collect();
        if received.iter().any(|l| !delivered.contains(l)) {
            gap = true;
        }
        if delivered.iter().any(|l| !rows.contains(l)) {
            unrowed = true;
        }
        if let Some(pp) = pp {
            for &(_, made) in &account.stringized {
                if let Some(def) = fates::stringizer(pp, sm, made) {
                    let mut note = b"stringized ".to_vec();
                    note.extend_from_slice(ast.symbols().as_str(pp.def(def).def.name()).as_bytes());
                    out.notes.insert(note);
                }
            }
        }
    }
    out.guard = match block {
        Some(b) => Some(Guard::of_block(b)),
        None if gap => Some(Guard::of_block(Block::Unrecorded)),
        None if unrowed => Some(Guard::USE_UNRECORDED),
        None => None,
    };
    out
}

/// Compare the entire keyed spelling across deliveries. A keep, an
/// unrecorded landing or a refusal without the same offer cannot vote
/// for this write. A successful landing already has its one obligation.
fn argument_agrees(
    landings: &[Landing],
    offers: &HashMap<WrittenRefId, Offer>,
    proposed: &Offer,
) -> bool {
    let first = &proposed.candidates[0];
    landings.iter().all(|l| match &l.want {
        Want::Claim(Stance::Refuse { .. }) => offers.get(&l.anchor).is_some_and(|offer| {
            let other = &offer.candidates[0];
            other.expected == first.expected && other.action == first.action
        }),
        Want::Claim(Stance::Replace { pieces, .. }) => matches!(
            (pieces.as_slice(), &first.action),
            ([Piece::Spelled { key, text }], super::judge::JudgeAction::Replace(bytes))
                if *key == first.expected.key && text == bytes
        ),
        _ => false,
    })
}

/// A tier-1 respelling as one spelled piece: the whole name's text, keyed by
/// its anchor (`edits.md` §4.2), when every piece before the anchor's is a
/// literal or an identifier without a key. Its spelled obligation is then the
/// whole edited range (one obligation per site, design macro-sites §2), which
/// is what makes the edit *markable* for G-str when the argument is also
/// stringized (`digest.md` §9 condition 5). The obligation still ends where
/// the anchor's did, so verify answers it by the same references (§10.2).
/// Any other form is kept as it is.
fn one_obligation(pieces: Vec<Piece>) -> Vec<Piece> {
    let Some((Piece::Spelled { key, text: last }, head)) = pieces.split_last() else {
        return pieces;
    };
    let mut text = Vec::new();
    for p in head {
        match p {
            Piece::Literal(t) | Piece::Identifier { text: t, key: None } => {
                text.extend_from_slice(t);
            }
            _ => return pieces,
        }
    }
    text.extend_from_slice(last);
    vec![Piece::Spelled { key: *key, text }]
}

/// What Kiln's fates show of one tier-2 site in this observer (WP-373;
/// design macro-sites §1.2 (C), (P), (S), §1.4), as a tier-1 site's
/// [`SiteFates`]: (C), (P) and (S) over the fates of every token of the site
/// ([`bodies::judge`]). The first cause is the site's guard (`pasted` for a
/// paste, else `macro_body`); every other cause is noted and counted with it.
/// An admitted stringized landing notes its stringizing macro.
fn body_fates(unit: &Unit<'_>, body: &BodySite) -> SiteFates {
    let judged = if body.gap {
        Err(bodies::Cause::RecordGap)
    } else {
        bodies::site_fates(unit, &body.keys).map(|t| bodies::judge(&t, &body.received))
    };
    let mut out = SiteFates::default();
    let causes = match judged {
        Err(cause) => BTreeSet::from([cause]),
        Ok(j) => {
            for m in bodies::stringizers(unit, &j.stringized) {
                let mut note = b"stringized ".to_vec();
                note.extend(m);
                out.notes.insert(note);
            }
            j.causes
        }
    };
    let mut causes = causes.into_iter();
    out.guard = causes.next().map(|c| Guard { reason: c.reason(), cause: c.name() });
    out.also = causes.map(bodies::Cause::name).collect();
    out
}

/// Why a class X name with a namespace head is no head site (design
/// macro-viability §3.1, H1; §3.5): `pasted` when a head component is made
/// by a paste, or is an argument token a paste also reads (R1, proof p6b;
/// Kiln's `spelled_in` and fates); else where Kiln writes the head:
/// `mixed_head` when not in one place, `arg_head` / `file_head` when in one
/// argument or as file text (not head sites in this package). `None` for a
/// name with no head, or a head written in one replacement list (the name
/// is X for another reason).
fn head_cause(unit: &Unit<'_>, ast: &Ast, anchor: WrittenRefId) -> Option<&'static str> {
    let wr = &ast.written_refs;
    let QualLink::Entry(head) = wr.get(anchor).qualifier.link() else { return None };
    let pp = unit.pp_record()?;
    let sm = unit.sm();
    for c in components(ast, head)? {
        let l = wr.get(c).range.lo;
        if !l.is_macro() {
            continue;
        }
        let pasted = match pp.spelled_in(sm, l) {
            SpelledIn::Made(..) => true,
            SpelledIn::Arg(at) => Account::of(Some(pp), sm, at).block() == Some(Block::Pasted),
            _ => false,
        };
        if pasted {
            return Some("pasted");
        }
    }
    let span = Span::new(wr.qualified_lo(head), wr.get(head).range.hi);
    match pp.written_range(sm, span).map(|w| w.place) {
        Ok(Place::Body { .. }) => None,
        Ok(Place::Arg { .. }) => Some("arg_head"),
        Ok(Place::File) => Some("file_head"),
        Err(_) => Some("mixed_head"),
    }
}

/// One landing's vote for [`landings::combine`]: its claim's stance (a
/// spelled keep is a keep), its rooted spelling and whether a guard holds it.
fn vote(l: &Landing) -> landings::Vote<Vec<Piece>> {
    landings::Vote {
        want: match &l.want {
            Want::Never => Want::Never,
            Want::Claim(Stance::Keep | Stance::KeepSpelling(_)) => {
                Want::Claim(landings::Stance::Keep)
            }
            Want::Claim(Stance::Refuse { .. }) => Want::Claim(landings::Stance::Refuse),
            Want::Claim(Stance::Replace { pieces, .. }) => {
                Want::Claim(landings::Stance::Replace(pieces.clone()))
            }
        },
        rooted: l.rooted.clone(),
        guarded: l.guard.is_some(),
    }
}

/// H2: the rung a head site's spelling takes: a reroot's written head led
/// by `::` (`Rung::Reroot` in head mode), else the full path; a whole name's
/// is `rung`.
fn head_rung(row: &Row, rung: spell::Rung) -> spell::Rung {
    match (row.head, row.proposal) {
        (None, _) => rung,
        (Some(_), Proposal::Reroot) => spell::Rung::Reroot,
        (Some(_), _) => spell::Rung::Full,
    }
}

/// Which kind of site [`combine_landings`] combines: its counters'
/// `m4.rq.<stage>.*` prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Argument text (tier 1).
    T1,
    /// Replacement-list text, the whole name (tier 2).
    T2,
    /// A head site (design macro-viability §3.1): replacement-list text, the
    /// head alone.
    Head,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Stage::T1 => "t1",
            Stage::T2 => "t2",
            Stage::Head => "head",
        }
    }
}

/// H5 (design macro-viability §3.1): whether an identifier `pieces` insert
/// into the replacement list of `key`'s definition would not stay inert
/// there: the name of one of its parameters (it would be substituted), or
/// of a macro the unit's record defines anywhere (it could be expanded; a
/// superset of the macros defined at a landing). Both are Kiln's records.
fn captured(
    unit: &Unit<'_>,
    key: BodyKey,
    pieces: &[Piece],
    macro_names: &OnceCell<HashSet<Vec<u8>>>,
) -> bool {
    let Some(pp) = unit.pp_record() else { return true };
    let syms = unit.ast().symbols();
    let names = macro_names.get_or_init(|| {
        pp.defs().iter().map(|d| syms.as_str(d.def.name()).as_bytes().to_vec()).collect()
    });
    let params = pp.def(key.def).def.params();
    pieces.iter().any(|p| match p {
        Piece::Identifier { text, .. } => {
            names.contains(text) || params.iter().any(|&s| syms.as_str(s).as_bytes() == &text[..])
        }
        _ => false,
    })
}

/// A head site's member (design macro-viability §3.4): the anchor's
/// spelling, Kiln's row's identifier, and the key of the anchor's entity
/// in the pre-image key space. `None` when either is missing.
pub(super) fn head_member(
    unit: &Unit<'_>,
    ast: &Ast,
    keys: &mut Keys<'_>,
    row: &Row,
) -> Option<(Vec<u8>, Digest)> {
    let r = ast.written_refs.get(row.id);
    let named = r.found.or(r.entity)?;
    let text = ast.symbols().as_str(ast.decls.get(named).name().as_ident()?).as_bytes().to_vec();
    let key = keys.key_id(slip_kiln::written::origin(unit, r.entity?)).ok()?;
    Some((text, key))
}

/// Whether the landings of a site need different text ([`Combined::Disagree`]).
fn disagree(landings: &[Landing], site: Option<&SiteFates>, stage: Stage) -> bool {
    let guarding = site.filter(|s| offered(s, stage).is_none());
    let site_guarded = guarding.is_some_and(|s| s.guard.is_some());
    let votes: Vec<_> = landings.iter().map(vote).collect();
    let shape = landings::Shape { body: stage != Stage::T1, site_guarded };
    matches!(landings::combine(&votes, shape), Combined::Disagree)
}

/// What a landing wants at its place ([`PlaceReading`]): the unit of its entity, the
/// entity's name, the text and whether that is an edit. None if a landing refuses, or
/// if one of these is not known.
fn reading_of(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    landing: &Landing,
) -> Option<(Digest, String, Option<Vec<u8>>, bool)> {
    let ast = unit.ast();
    let r = ast.written_refs.get(landing.anchor);
    let entity = slip_kiln::written::origin(unit, r.entity.or(r.found)?);
    let owner = namespace_scope_unit(ast, keys, entity);
    let key = keys.unit_id(owner).ok().or_else(|| keys.key_id(entity).ok())?;
    let rooted = landing.rooted.as_ref().or(landing.unasked.as_ref());
    let (pieces, edits) = match &landing.want {
        Want::Never => (None, false),
        Want::Claim(Stance::Replace { pieces, .. }) => (Some(rooted.unwrap_or(pieces)), true),
        Want::Claim(Stance::Keep) if landing.family.is_some() => (Some(rooted?), false),
        Want::Claim(Stance::Keep) => (rooted, false),
        Want::Claim(Stance::Refuse { .. }) if landing.keeps => (None, false),
        Want::Claim(Stance::Refuse { .. } | Stance::KeepSpelling(_)) => return None,
    };
    let text = match pieces {
        Some(pieces) => Some(spell::text_of(pieces)?),
        None => None,
    };
    Some((key, slip_digest::display_name(ast, entity), text, edits))
}

fn is_unkeyed_piece(piece: Option<&Piece>) -> bool {
    matches!(piece, Some(Piece::Identifier { key: None, .. } | Piece::Literal(_)))
}

/// The one cause of the guard of a whole name in a body that the judged search
/// does not refuse for (WP-897, `spec/landed/migrate/WP-897.md`): a delivered
/// copy that is no row of this name says nothing about the image, and every
/// reader of the image is parsed again. Beside another cause it refuses as that
/// one does. At a head site it refuses always: verify holds a head only when
/// every expansion of the definition gives a name that ends at the anchor
/// (WP-385 §4), and such a copy gives none, so the whole image would not be
/// published.
fn offered(site: &SiteFates, stage: Stage) -> Option<&'static str> {
    let cause = site.guard?.cause;
    let alone = cause == bodies::Cause::UseUnrecorded.name() && site.also.is_empty();
    (stage == Stage::T2 && alone).then_some(cause)
}

/// The movers among the landings' anchor entities: what a head site that needs
/// different heads is pinned by.
fn family_pins(landings: &[Landing]) -> Pins {
    let mut family = Pins::default();
    for l in landings {
        family.union(l.family.clone().unwrap_or_else(|| l.pins.clone()));
    }
    family
}

/// Notes and counts readings of one site at tier 0 and at tier 1 that need
/// different text (WP-375), with the macro whose argument the bytes are.
fn note_clash(at: &At, counters: &mut BTreeMap<String, u64>, notes: &mut BTreeSet<Vec<u8>>) {
    *counters.entry("m4.rq.t1.tier_clash".to_owned()).or_default() += 1;
    let mut note = b"tier_clash ".to_vec();
    note.extend(at.macro_site.as_ref().map_or(&[][..], |m| &m.name[..]));
    notes.insert(note);
}

/// The landings of one tier-1 or tier-2 site in one observer as one claim
/// (§11.8 rules 1 to 4, [`landings::combine`]; tier 2, `body`, always at rung
/// 3): `votes` the landings, notes their union,
/// `tiers` the union of their tiers and `macro` the least (`spec/edits.md`
/// §4.3; tier 0 is a reading of the bytes as plain code, WP-375). Readings at
/// both tiers that disagree are noted `tier_clash <macro>` and counted. A
/// refusal of any landing refuses the site with every refusing landing's
/// pins; `uses_disagree` pins the union over every landing (§11.9). A
/// `replace` writes through every claiming landing: when one is guarded (its
/// chain, its class), the site refuses with the first guard's reason and
/// cause notes and counters, pinned by the union over every landing. The
/// site's fates (`site`, WP-374) are a guard on the claim itself: a `replace`
/// that no landing's own guard refuses is refused by the site's guard,
/// counted once, pinned by the union; beside a landing's own refusal, or a
/// write through a guarded landing, it adds its cause (and to an own refusal
/// the union) to that refusal. The site's `stringized <macro>`
/// notes are the claim's. In the judged search (`judged`) a guard that
/// [`offered`] lifts is none, and a claim written without it says so.
fn combine_landings(
    landings: &[Landing],
    site: Option<&SiteFates>,
    stage: Stage,
    judged: bool,
    counters: &mut BTreeMap<String, u64>,
) -> Result<Option<Claim>, String> {
    let body = stage != Stage::T1;
    let lifted = site.filter(|_| judged).and_then(|s| offered(s, stage));
    let guarding = site.filter(|_| lifted.is_none());
    let stage = stage.name();
    let votes: Vec<landings::Vote<Vec<Piece>>> = landings.iter().map(vote).collect();
    let site_guard = guarding.and_then(|s| s.guard);
    let shape = landings::Shape { body, site_guarded: site_guard.is_some() };
    let combined = landings::combine(&votes, shape);
    // The guards that refuse: a landing that edits on its own was refused
    // unspelled; a `replace` the landings combine to writes through every
    // claiming landing, a keep raised to rung 3 by rule 3 included
    // (`Refused { through }`).
    let through = matches!(combined, Combined::Refused { by: landings::By::Through });
    let fired = |l: &Landing| {
        l.guard.filter(|_| through || matches!(l.want, Want::Claim(Stance::Refuse { .. })))
    };
    let (Some(first), Some(at)) = (landings.first(), claim_at(landings)) else { return Ok(None) };
    let two_tiers = at.tier.count_ones() > 1;
    let n = landings.len() as u64;
    let mut notes = site.map(|s| s.notes.clone()).unwrap_or_default();
    let mut all = Pins::default();
    for l in landings {
        all.units.extend(l.pins.units.iter().copied());
        all.names.extend(l.pins.names.iter().copied());
        if let Some(g) = fired(l) {
            note_cause(stage, g.cause, counters, &mut notes);
        }
    }
    let claimed = |l: &Landing| match &l.want {
        Want::Claim(s) => Some(s.clone()),
        Want::Never => None,
    };
    let stance = match combined {
        Combined::Nothing => return Ok(None),
        // The edit is refused because it would write through a guarded keep:
        // the first guard's reason, pinned like `uses_disagree` by the union
        // over every landing (the edits' subjects cure it, by keeping).
        Combined::Refused { by: landings::By::Through } => {
            let Some(g) = landings.iter().find_map(fired) else { return Ok(None) };
            // The site's fates refuse the edit too (§1.2 (C), (P)): their
            // cause is one more cause of the refusal, counted and noted.
            note_site(stage, guarding, counters, &mut notes);
            Stance::Refuse { reason: g.reason.into(), pins: all }
        }
        // The edit would write a copy of the site that is not a proved name
        // (§1.2 (C), (P)): the site's guard, counted once, pinned like
        // `uses_disagree` by the union over every landing.
        Combined::Refused { by: landings::By::Site } => {
            let Some(g) = site_guard else { return Ok(None) };
            note_site(stage, guarding, counters, &mut notes);
            Stance::Refuse { reason: g.reason.into(), pins: all }
        }
        Combined::Refused { by: landings::By::Own } => {
            let mut refusals = landings.iter().filter_map(|l| match claimed(l) {
                Some(Stance::Refuse { reason, pins }) => Some((reason, pins)),
                _ => None,
            });
            let Some((reason, mut pins)) = refusals.next() else { return Ok(None) };
            for (_, p) in refusals {
                pins.union(p);
            }
            // The site's fates refuse it as well (§1.2 (C), (P)): their cause
            // is one more cause of the refusal, counted and noted, and the
            // refusal is pinned by the union over every landing, as
            // `By::Site`'s is (a landing's cure leaves the site's guard).
            if site_guard.is_some() {
                note_site(stage, guarding, counters, &mut notes);
                pins.union(all);
            }
            Stance::Refuse { reason, pins }
        }
        Combined::Keep => kept(landings, &at)?,
        Combined::Replace { pieces, rooted: false } => {
            let Some(Stance::Replace { pieces: _, rung, unkeyed, pins: _ }) =
                landings.iter().filter_map(claimed).find(|s| matches!(s, Stance::Replace { .. }))
            else {
                return Ok(None);
            };
            Stance::Replace { pieces, rung, unkeyed, pins: all }
        }
        Combined::Replace { pieces, rooted: true } => {
            let written = if stage == "head" { "written" } else { "rung3" };
            *counters.entry(format!("m4.rq.{stage}.{written}")).or_default() += 1;
            let unkeyed = is_unkeyed_piece(pieces.last());
            Stance::Replace { pieces, rung: 3, unkeyed, pins: all }
        }
        // H3 (design macro-viability §3.1): the landings of a head site need
        // different heads (or one is never edited): `family_split`, refused
        // `macro_body` and pinned by the movers among the landings' anchor
        // entities, so that the family lands on one side (proof p6a).
        Combined::Disagree if stage == "head" => {
            note_cause(stage, "family_split", counters, &mut notes);
            Stance::Refuse { reason: Reason::MacroBody.into(), pins: family_pins(landings) }
        }
        // WP-375: readings at tier 0 and at tier 1 that need different text
        // refuse the site as landings do, noted with the macro whose argument
        // the bytes are, and counted.
        Combined::Disagree => {
            if two_tiers {
                note_clash(&at, counters, &mut notes);
            }
            Stance::Refuse { reason: Reason::UsesDisagree.into(), pins: all }
        }
    };
    if matches!(stance, Stance::Replace { .. }) {
        notes.extend(lifted.map(|cause| format!("offered: {cause}").into_bytes()));
        if two_tiers {
            *counters.entry("m4.rq.t1.tier_unified".to_owned()).or_default() += 1;
        }
    }
    *counters.entry(format!("m4.rq.{stage}.sites")).or_default() += 1;
    Ok(Some(Claim {
        anchor: first.anchor,
        at,
        stance,
        x_arm: false,
        votes: n,
        notes,
        lookup_blockers: Vec::new(),
        // Landings that write the same bytes step to the same bytes.
        next_rung: first.next_rung.clone(),
    }))
}

/// Every cause a site's fates give, its guard's first (a tier-2 site can give
/// more than one, [`SiteFates::also`]), each as [`note_cause`].
fn note_site(
    stage: &str,
    site: Option<&SiteFates>,
    counters: &mut BTreeMap<String, u64>,
    notes: &mut BTreeSet<Vec<u8>>,
) {
    let Some(s) = site else { return };
    for c in s.guard.iter().map(|g| g.cause).chain(s.also.iter().copied()) {
        note_cause(stage, c, counters, notes);
    }
}

/// A requalifier refusal's cause: counted (`m4.rq.<stage>.<cause>`, `t1` or
/// `t2`) and noted (`cause <cause>`).
fn note_cause(
    stage: &str,
    cause: &str,
    counters: &mut BTreeMap<String, u64>,
    notes: &mut BTreeSet<Vec<u8>>,
) {
    *counters.entry(format!("m4.rq.{stage}.{cause}")).or_default() += 1;
    notes.insert(format!("cause {cause}").into_bytes());
}

/// The keep of a site whose landings keep. A certified retained spelling
/// (`KeepSpelling`) is Kiln's certificate that an unqualified C-linkage
/// redeclarator keeps its spelling (WP-329, Kiln WP-4731). Kiln gives none at a
/// declarator whose bytes are also read as macro argument text: the tier-0
/// reading is refused `declarator_placement_unknown`
/// (`rq_t1_claim_c_linkage_declarator_also_argument_text_uncertified`), and a
/// declarator read at tier 1 is refused `crossing` (`rq_t1_claim_raised_keep_declarative`).
/// So no landing of a site carries one: one here is a defect, never written as a
/// plain keep (which drops its spelling obligation) nor as one reading's key, and
/// the map fails closed, as [`merge`]'s "two names write different text" (WP-375
/// review F2).
fn kept(landings: &[Landing], at: &At) -> Result<Stance, String> {
    if landings.iter().any(|l| matches!(l.want, Want::Claim(Stance::KeepSpelling(_)))) {
        return Err(format!(
            "requalify: a retained spelling at {:?}+{}..{} also read as macro argument \
             text (fail closed)",
            at.file, at.lo, at.hi
        ));
    }
    Ok(Stance::Keep)
}

/// Where the landings of one site claim (`spec/edits.md` §4.3): the site, the
/// union of their tiers and the least invocation. Only a site whose bytes are
/// also read as plain code (WP-375) has two tiers.
fn claim_at(landings: &[Landing]) -> Option<At> {
    let (first, rest) = landings.split_first()?;
    let mut at = first.at.clone();
    for l in rest {
        at.tier |= l.at.tier;
        at.macro_site = match (at.macro_site.take(), l.at.macro_site.clone()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }
    Some(at)
}

/// A-applied (253r3 §4, RQ-24; WP-249 item 9): every name that trusted a
/// using-shadow because its using-declarator's edit would be written is
/// refused `shadow_declined` when that declarator's claim refuses; a refused
/// name that is itself a using-declarator declines in turn, to a fixed point.
#[allow(clippy::too_many_arguments)]
fn a_applied(
    unit: &Unit<'_>,
    sites: &Sites<'_, '_>,
    file_cache: &mut FileCache<'_>,
    classifier: &Classifier<'_, '_>,
    keys: &Keys<'_>,
    rows: &[Row],
    claims: &mut Vec<Claim>,
    main: FileId,
) {
    let ast = unit.ast();
    let wr = &ast.written_refs;
    // Each using-declaration's declarator anchors: the anchor of every name whose
    // terminal row is a `using-decl` the declaration holds.
    let proposal_of = |id| {
        let i = rows.binary_search_by_key(&id, |row| row.id).expect("classified qualifier row");
        rows[i].proposal
    };
    let mut declarator_of: HashMap<WrittenRefId, DeclId> = HashMap::new();
    for row in rows {
        let Some(u) = holder::using_decl_of(ast, row.id) else { continue };
        let mut cur = row.id;
        for _ in 0..MAX_NS_DEPTH {
            if proposal_of(cur) != Proposal::Tail {
                break;
            }
            match wr.get(cur).qualifier.link() {
                QualLink::Entry(q) => cur = q,
                QualLink::None | QualLink::Global | QualLink::Specifier => break,
            }
        }
        if proposal_of(cur) != Proposal::Prefix {
            declarator_of.insert(cur, u);
        }
    }
    if declarator_of.is_empty() {
        return;
    }
    let mut index: HashMap<WrittenRefId, usize> =
        claims.iter().enumerate().map(|(i, c)| (c.anchor, i)).collect();
    // The declined using-declarations, each with its declarator's pins (what
    // cures the declarator cures the names through its shadows).
    let mut declined: HashMap<DeclId, Pins> = HashMap::new();
    for (anchor, &u) in &declarator_of {
        if let Some(&i) = index.get(anchor)
            && let Stance::Refuse { pins, .. } = &claims[i].stance
        {
            let e = declined.entry(u).or_default();
            e.units.extend(pins.units.iter().copied());
            e.names.extend(pins.names.iter().copied());
        }
    }
    let mut changed = !declined.is_empty();
    while changed {
        changed = false;
        for row in rows {
            if row.through.is_empty() || !row.through.iter().any(|u| declined.contains_key(u)) {
                continue;
            }
            if index
                .get(&row.id)
                .is_some_and(|&i| matches!(claims[i].stance, Stance::Refuse { .. }))
            {
                continue;
            }
            // Pins: the units of the declined using-declarations and their
            // declarators' pins, the holder and the found declarations.
            let mut pins = holder_and_found(classifier, ast, keys, row.id, false);
            for u in &row.through {
                if let Some(dp) = declined.get(u) {
                    pins.units.insert(0, namespace_scope_unit(ast, keys, *u));
                    pins.units.extend(dp.units.iter().copied());
                    pins.names.extend(dp.names.iter().copied());
                }
            }
            let own = pins.clone();
            let stance = Stance::Refuse { reason: Reason::ShadowDeclined.into(), pins };
            if let Some(&i) = index.get(&row.id) {
                claims[i].stance = stance;
            } else {
                let at = if let Some(site) = row.site {
                    match row.body.filter(|_| row.landing == Some(site)) {
                        Some(key) => body_at(unit, site, key),
                        None => editable_at(unit, wr.get(row.id).range.lo, site),
                    }
                } else {
                    let Some(at) = refusal_at(unit, sites, file_cache, classifier, row.id, main)
                    else {
                        continue;
                    };
                    at
                };
                index.insert(row.id, claims.len());
                claims.push(Claim::one(row.id, at, stance, false));
            }
            if let Some(&u) = declarator_of.get(&row.id)
                && !declined.contains_key(&u)
            {
                declined.insert(u, own);
                changed = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `spec/harness.md` §6.6: a written name's census links after its landing.
    /// A spelling refused for want of the split session it asked for is blocked
    /// by that session, and a name P0 refuses has no spelling to ask: neither is
    /// given an answer of its own.
    #[test]
    fn requal_chains_written_links_block_on_the_refused_step() {
        let declarator = || Stance::Refuse {
            reason: Reason::DeclaratorPlacementUnknown.into(),
            pins: Pins::default(),
        };
        let session = Link::refused(Step::SplitSession, "Landing/Stringized");
        assert_eq!(
            written_links(
                Decision::Keep,
                false,
                &declarator(),
                Some(session.clone()),
                (true, false)
            ),
            [
                Link::new(Step::P0, Outcome::Admitted),
                session,
                Link::new(Step::Declarator, Outcome::BlockedBy(Step::SplitSession)),
            ]
        );
        // No session to name (the exact-site query waits on refused openings).
        assert_eq!(
            written_links(Decision::Keep, false, &declarator(), None, (true, false)),
            [
                Link::new(Step::P0, Outcome::Admitted),
                Link::refused(Step::SplitSession, "no_session"),
                Link::new(Step::Declarator, Outcome::BlockedBy(Step::SplitSession)),
            ]
        );
        // With its session, the declarator's own refusal is the answer.
        let admitted = Link::new(Step::SplitSession, Outcome::Admitted);
        assert_eq!(
            written_links(
                Decision::Keep,
                false,
                &declarator(),
                Some(admitted.clone()),
                (false, false)
            ),
            [
                Link::new(Step::P0, Outcome::Admitted),
                admitted,
                Link::refused(Step::Declarator, Reason::DeclaratorPlacementUnknown.name()),
            ]
        );
        assert_eq!(
            written_links(
                Decision::Refuse(Reason::TagDeclares),
                false,
                &declarator(),
                None,
                (true, false)
            ),
            [
                Link::refused(Step::P0, Reason::TagDeclares.name()),
                Link::new(Step::Spell, Outcome::BlockedBy(Step::P0)),
            ]
        );
    }

    #[test]
    fn wp218_split_retry_preserves_non_lookup_refusals_without_querying_kiln() {
        with_anchor(|_, file| {
            let mut notes = vec![];
            for why in [Reason::CommentInName.into(), SpellRejected::QualifierCountMismatch.into()]
            {
                let result = retry_split_lookup(Err(why), (file, 10, 16), &mut notes, || {
                    panic!("a non-lookup refusal must never reach the split query")
                })
                .unwrap();
                assert!(matches!(result, Err(reason) if reason == why));
            }
            assert!(notes.is_empty());
        });
    }

    #[test]
    fn wp218_rooted_landing_alone_records_the_stringized_split() {
        with_anchor(|_, file| {
            let mut notes = vec![];
            let site = (file, 10, 16);
            let key = pin_key("target").0;
            let initial = retry_split_lookup(
                Ok(spell::Spelled::KeepCertified(key)),
                site,
                &mut notes,
                || panic!("the initial lookup succeeded"),
            )
            .unwrap();
            assert!(initial.is_ok());
            assert!(notes.is_empty());
            let rooted = retry_split_lookup(
                Err(SpellRejected::AdmitImageLookupFailed.into()),
                site,
                &mut notes,
                || {
                    let rooted = spell::Replacement {
                        pieces: vec![Piece::Literal(b"::acme::target".to_vec())],
                        rung: 3,
                        unkeyed: false,
                    };
                    Ok(Some((spell::Spelled::Replace(rooted), true)))
                },
            )
            .unwrap();
            assert!(matches!(rooted, Ok(spell::Spelled::Replace(_))));
            assert_eq!(notes, [(file, 10, 16, STRINGIZED_SPLIT_NOTE.to_vec())]);
        });
    }

    #[test]
    fn wp218_lookup_blocker_note_requires_an_unclaimed_site() {
        let blocker = pin_key("opening").0;
        let second = pin_key("opening2").0;
        let why = SpellRejected::AdmitImageLookupFailed.into();
        assert_eq!(
            lookup_blocker_note(why, &[blocker], false),
            Some(format!("{LOOKUP_BLOCKER_NOTE}{blocker}").into_bytes()),
        );
        assert_eq!(
            lookup_blocker_note(
                Reason::DeclaratorPlacementUnknown.into(),
                &[blocker, second],
                false
            ),
            Some(format!("{LOOKUP_BLOCKER_NOTE}{blocker},{second}").into_bytes()),
        );
        assert!(lookup_blocker_note(why, &[], false).is_none());
        assert!(lookup_blocker_note(why, &[blocker], true).is_none());
        assert!(lookup_blocker_note(Reason::CommentInName.into(), &[blocker], false).is_none());
    }

    #[test]
    fn wp218_joined_claims_do_not_inherit_an_individual_opening_blocker() {
        with_anchor(|id, file| {
            let at = At { file, lo: 10, hi: 16, tier: tiers::T0, macro_site: None };
            let mut blocked = Claim::one(
                id,
                at.clone(),
                Stance::Refuse {
                    reason: SpellRejected::AdmitImageLookupFailed.into(),
                    pins: Pins::default(),
                },
                false,
            );
            blocked.lookup_blockers = vec![pin_key("opening").0];
            let other = Claim::one(id, at, Stance::Keep, false);
            let mut counters = BTreeMap::new();
            let lone = settle(vec![blocked.clone()], &mut counters).unwrap().unwrap();
            assert_eq!(lone.lookup_blockers, blocked.lookup_blockers);
            let joined = settle(vec![blocked, other], &mut counters).unwrap().unwrap();
            assert!(joined.lookup_blockers.is_empty());
        });
    }

    /// WP-263 (`spec/migrate.md` §11.5): the namespace-scope respelling
    /// replaces only the claim writer's keep of the directive. A claim that
    /// refuses the directive's range stays refused, and the delivery check
    /// then fails, so the session's undeclared edit is never assumed.
    #[test]
    fn wp263_a_refused_directive_claim_is_not_respelled() {
        const SOURCE: &[u8] = b"namespace legacy { int stays(); }
namespace legacy { namespace fs { int h(); } }
using namespace legacy::fs;
";
        retained::tests::with_renamed_second_root(
            "wp263-refused-claim",
            SOURCE,
            |unit, rule, world, _| {
                let image = udir::AfterImage::new();
                let plan = retained::session(unit, rule, world, &[], (&image, &[]), true)
                    .unwrap()
                    .unwrap();
                let session = plan.for_spelling(false).unwrap().unwrap();
                let [id] = plan.retained_nominations[..] else {
                    panic!("one respelled directive: {:?}", plan.retained_nominations)
                };
                let (site, _) = retained::moved_nomination(unit, session, &image, &[], id).unwrap();
                let (required, spelling) =
                    retained::required_nomination(unit, session, &image, &[], id).unwrap();
                assert_eq!(required, site);
                assert_eq!(spelling, b"::mason::fs");
                let (file, lo, hi) = site;
                let at =
                    At { file, lo: lo.into(), hi: hi.into(), tier: tiers::T0, macro_site: None };
                let respelled = || {
                    Some(Stance::Replace {
                        pieces: vec![Piece::Literal(spelling.clone())],
                        rung: 3,
                        unkeyed: true,
                        pins: Pins::default(),
                    })
                };
                let builder = MigrateClaimBuilder::new();

                let mut kept = vec![Claim::one(id, at.clone(), Stance::Keep, false)];
                assert!(respell_kept_nomination(&mut kept, id, site, respelled));
                assert!(delivers_nomination(id, site, &spelling, &kept, &builder));

                let refuse = Stance::Refuse {
                    reason: SpellRejected::AdmitImageLookupFailed.into(),
                    pins: Pins::default(),
                };
                let mut refused = vec![Claim::one(id, at, refuse, false)];
                assert!(!respell_kept_nomination(&mut refused, id, site, respelled));
                assert!(matches!(refused[0].stance, Stance::Refuse { .. }));
                assert!(!delivers_nomination(id, site, &spelling, &refused, &builder));
            },
        );
    }

    #[test]
    fn wp448_checks_the_actual_rooted_nomination_claim() {
        with_anchor(|id, file| {
            let mut builder = MigrateClaimBuilder::new();
            let site = (file, 10, 16);
            let old_leg = b"::legacy::detail";
            let at = At { file, lo: 10, hi: 16, tier: tiers::T0, macro_site: None };
            let replace = |text: &[u8]| Stance::Replace {
                pieces: vec![Piece::Literal(text.to_vec())],
                rung: 3,
                unkeyed: true,
                pins: Pins::default(),
            };
            let claim = Claim::one(id, at.clone(), replace(old_leg), false);
            assert!(delivers_nomination(id, site, old_leg, std::slice::from_ref(&claim), &builder));
            let keep = Claim::one(id, at.clone(), Stance::Keep, false);
            assert!(!delivers_nomination(
                id,
                site,
                old_leg,
                &[claim.clone(), keep.clone()],
                &builder
            ));
            assert!(!delivers_nomination(id, site, old_leg, &[keep], &builder));
            let truncated = Claim::one(id, at.clone(), replace(b"::legacy"), false);
            assert!(!delivers_nomination(id, site, old_leg, &[truncated], &builder));
            let wrong = Claim::one(id, at, replace(b"::acme::detail"), false);
            assert!(!delivers_nomination(id, site, old_leg, &[wrong], &builder));

            let mut argument = claim.clone();
            argument.at.tier = tiers::T1;
            assert!(!delivers_nomination(id, site, old_leg, &[argument], &builder));
            let mut macro_claim = claim.clone();
            macro_claim.at.macro_site = Some(MacroSite { name_start: 8, name: b"NAME".to_vec() });
            assert!(!delivers_nomination(id, site, old_leg, &[macro_claim], &builder));

            let source = FileRef { path: b"a.cpp".to_vec(), size: 20, content: pin_key("a.cpp").0 };
            let files = |id| (id == file).then(|| source.clone());
            builder.push_replace(file, 9, 12, vec![], vec![], tiers::T0, None, &files).unwrap();
            assert!(!delivers_nomination(
                id,
                site,
                old_leg,
                std::slice::from_ref(&claim),
                &builder
            ));
            let mut builder = MigrateClaimBuilder::new();
            builder
                .push_refuse(
                    file,
                    15,
                    18,
                    Reason::Crossing,
                    vec![],
                    vec![],
                    tiers::T0,
                    None,
                    &files,
                )
                .unwrap();
            assert!(!delivers_nomination(id, site, old_leg, &[claim], &builder));
        });
    }

    /// Two openings or directives that are refused at one place are two, unless they
    /// are refused for the same entities. A written name is one more.
    #[test]
    fn wp898_refusals_without_a_name_are_told_apart_by_what_they_are_for() {
        with_anchor(|_, file| {
            let files = |_| {
                let content = slip_model::hash::content_digest(b"");
                Some(FileRef { path: b"/src/a.cpp".to_vec(), size: 0, content })
            };
            let mut builder = MigrateClaimBuilder::new();
            let refuse = |builder: &mut MigrateClaimBuilder, of: u8| {
                let of = vec![Digest([of; 32])];
                let (reason, tier) = (Reason::DirectiveVisibilityUnknown, tiers::T0);
                builder
                    .push_refuse(file, 4, 7, reason, of.clone(), of, tier, None, &files)
                    .unwrap();
            };
            refuse(&mut builder, 1);
            assert!(builder.refused_names().is_empty(), "the judged search only");
            builder.judged = true;
            refuse(&mut builder, 1);
            assert_eq!(builder.refused_names().len(), 1);
            refuse(&mut builder, 2);
            assert_eq!(builder.refused_names().len(), 2);
            refuse(&mut builder, 1);
            builder.set_last_names(BTreeSet::from([b"app::x".to_vec()]));
            let rows = builder.refused_names();
            assert_eq!(rows.len(), 3);
            let place = |row: &super::super::super::blocks::RefusedName| (row.lo, row.hi);
            assert!(rows.iter().all(|row| place(row) == (4, 7)));
            assert!(rows.iter().any(|row| row.name == b"app::x"));
        });
    }

    #[test]
    fn wp448_requires_a_directive_claim_independent_of_using_shadows() {
        with_anchor(|id, _| {
            let mut row = Row {
                id,
                terminal: id,
                class: RowClass::D,
                proposal: Proposal::Prefix,
                at: None,
                site: None,
                landing: None,
                body: None,
                head: None,
                demanded: vec![],
                unseen: None,
                through: vec![],
                route_decls: vec![],
                bringers: vec![],
                past_bringer: false,
                definition_only: None,
                template_id: None,
            };
            assert!(independent_nomination(std::slice::from_ref(&row), id));
            row.through.push(DeclId::new(1));
            assert!(!independent_nomination(std::slice::from_ref(&row), id));
            row.through.clear();
            row.class = RowClass::N;
            assert!(!independent_nomination(&[row], id));
        });
    }

    #[test]
    fn wp513_only_a_recorded_stringized_argument_can_offer() {
        let plain = SiteFates::default();
        assert!(!plain.argument_offer(Tier::MacroArgument, Side::M, false));
        let mut stringized = SiteFates::default();
        stringized.notes.insert(b"stringized CHECK".to_vec());
        // WP-885: without a stringizer, only for a lookup without an answer.
        for (mut fates, unanswered) in
            [(stringized.clone(), false), (stringized, true), (plain, true)]
        {
            let offers =
                |fates: &SiteFates, tier, side| fates.argument_offer(tier, side, unanswered);
            assert!(offers(&fates, Tier::MacroArgument, Side::M));
            assert!(!offers(&fates, Tier::MacroBody, Side::M));
            assert!(!offers(&fates, Tier::File, Side::M));
            for side in [Side::S, Side::Out] {
                assert!(!offers(&fates, Tier::MacroArgument, side));
            }
            for block in [Block::Pasted, Block::Invoked, Block::Directive, Block::Unrecorded] {
                fates.guard = Some(Guard::of_block(block));
                assert!(!offers(&fates, Tier::MacroArgument, Side::M), "{block:?}");
            }
            fates.guard = Some(Guard::USE_UNRECORDED);
            assert!(!offers(&fates, Tier::MacroArgument, Side::M));
        }
    }

    // Each chain fault's refusal and cause (design macro-sites §6 A1). A record
    // gap cannot be made by a case that compiles (`REGROUPED` is error recovery;
    // a restored or imported state needs a PCH or a module; truncation needs
    // 2^28 expansions), so its guard is pinned here, and
    // `landings::rq_t1_combine_guards_every_landing_written` pins that any guard
    // refuses a landing the claim writes through.
    #[test]
    fn rq_t1_guard_of_each_fault() {
        let got = |f| {
            let g = Guard::of(f);
            (g.reason, g.cause)
        };
        assert_eq!(got(Fault::VaOpt), (Reason::Crossing, "va_opt"));
        assert_eq!(got(Fault::RecordGap), (Reason::Crossing, "record_gap"));
    }

    // Each site fate's refusal and cause (design macro-sites §1.2 (C), (P),
    // §6 A3). An `Unrecorded` fate needs a regrouped invocation (error
    // recovery), a restored state (a PCH) or an exhausted record, which no
    // case that compiles makes, so its guard is pinned here.
    #[test]
    fn rq_t1_guard_of_each_site_fate() {
        let got = |b| {
            let g = Guard::of_block(b);
            (g.reason, g.cause)
        };
        assert_eq!(got(Block::Pasted), (Reason::Pasted, "paste_edge"));
        assert_eq!(got(Block::Invoked), (Reason::Crossing, "invoked"));
        assert_eq!(got(Block::Directive), (Reason::Crossing, "directive_use"));
        assert_eq!(got(Block::Unrecorded), (Reason::Crossing, "record_gap"));
        let g = Guard::USE_UNRECORDED;
        assert_eq!((g.reason, g.cause), (Reason::Crossing, "use_unrecorded"));
    }

    // WP-375 review F2 (`settle`): the refusal of tier-0 `replace`s that differ
    // is pinned by the union of their pins, every field ([`Pins::union`]).
    // `rq_claim_tier0_twice_two_texts_refuse_uses_disagree` pins the units; no
    // case that compiles gives two such `replace`s different paired movers (a
    // `replace` has them only as a rooted pair's subjects, and the fold decides a
    // directive once for its written bytes, `udir`, so every reading carries the
    // same) or any route namespace (only a refusal has them), so those fields
    // are pinned here.
    #[test]
    fn rq_t0_clash_pins_union_every_field() {
        let key = |s: &str| (slip_model::hash::content_digest(s.as_bytes()), s.to_owned());
        let (a, b) = (Symbol::from_index(1), Symbol::from_index(2));
        let mut pins = Pins {
            units: vec![DeclId::new(1)],
            names: vec![a],
            paired_movers: vec![key("a")],
            non_units: vec![DeclId::new(3)],
            holders: vec![DeclId::new(5)],
            paired_fallback: vec![key("c")],
            paired_units: vec![DeclId::new(7)],
            respelled: vec![key("e")],
        };
        pins.union(Pins {
            units: vec![DeclId::new(2)],
            names: vec![b],
            paired_movers: vec![key("b")],
            non_units: vec![DeclId::new(4)],
            holders: vec![DeclId::new(6)],
            paired_fallback: vec![key("d")],
            paired_units: vec![DeclId::new(8)],
            respelled: vec![key("f")],
        });
        assert_eq!(pins.units, [DeclId::new(1), DeclId::new(2)]);
        assert_eq!(pins.names, [a, b]);
        assert_eq!(pins.paired_movers, [key("a"), key("b")]);
        assert_eq!(pins.non_units, [DeclId::new(3), DeclId::new(4)]);
        assert_eq!(pins.holders, [DeclId::new(5), DeclId::new(6)]);
        assert_eq!(pins.paired_fallback, [key("c"), key("d")]);
        assert_eq!(pins.paired_units, [DeclId::new(7), DeclId::new(8)]);
        assert_eq!(pins.respelled, [key("e"), key("f")]);
    }

    fn pin_key(s: &str) -> (Digest, String) {
        (slip_model::hash::content_digest(s.as_bytes()), s.to_owned())
    }

    /// A refusal whose pins hold one entry in every field.
    fn refuse_every_field(unit: u32, name: Symbol, mover: &str, non_unit: u32) -> Stance {
        Stance::Refuse {
            reason: Reason::UsesDisagree.into(),
            pins: Pins {
                units: vec![DeclId::new(unit)],
                names: vec![name],
                paired_movers: vec![pin_key(mover)],
                non_units: vec![DeclId::new(non_unit)],
                holders: vec![DeclId::new(non_unit + 2)],
                paired_fallback: vec![pin_key(&format!("{mover}f"))],
                paired_units: vec![DeclId::new(non_unit + 4)],
                respelled: vec![pin_key(&format!("{mover}r"))],
            },
        }
    }

    /// Runs `f` with a real written-ref id and file from a parsed snippet.
    fn with_anchor(f: impl FnOnce(WrittenRefId, FileId)) {
        use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
        let snippet = Snippet {
            files: &[("m.cpp", "namespace n { int v; } int w = n::v;\n")],
            main: "m.cpp",
            include: &[],
            std: "c++17",
        };
        parse_with_tables(&snippet, &Extra::default(), |parsed| {
            let (anchor, _) = parsed.ast.written_refs.iter().next().expect("a written ref");
            f(anchor, parsed.main_file);
        })
        .expect("parses");
    }

    fn assert_every_pin_field(pins: &Pins, a: Symbol, b: Symbol) {
        assert_eq!(pins.units, [DeclId::new(1), DeclId::new(2)]);
        assert_eq!(pins.names, [a, b]);
        assert_eq!(pins.paired_movers, [pin_key("a"), pin_key("b")]);
        assert_eq!(pins.non_units, [DeclId::new(3), DeclId::new(4)]);
        assert_eq!(pins.holders, [DeclId::new(5), DeclId::new(6)]);
        assert_eq!(pins.paired_fallback, [pin_key("af"), pin_key("bf")]);
        assert_eq!(pins.paired_units, [DeclId::new(7), DeclId::new(8)]);
        assert_eq!(pins.respelled, [pin_key("ar"), pin_key("br")]);
    }

    /// Two refusals of one site merge to the union of their pins, every field:
    /// units, names, paired movers and route namespaces (`non_units`) all
    /// survive (WP-375 review: `merge` unions through [`Pins::union`]).
    #[test]
    fn rq_merge_refuse_refuse_keeps_every_pin_field() {
        let (a, b) = (Symbol::from_index(1), Symbol::from_index(2));
        with_anchor(|anchor, file| {
            let at = At { file, lo: 0, hi: 1, tier: 0, macro_site: None };
            let mut prev = Claim::one(anchor, at.clone(), refuse_every_field(1, a, "a", 3), false);
            merge(&mut prev, Claim::one(anchor, at, refuse_every_field(2, b, "b", 4), false))
                .expect("merges");
            let Stance::Refuse { pins, .. } = prev.stance else { panic!("still a refusal") };
            assert_every_pin_field(&pins, a, b);
        });
    }

    /// `combine_landings`' refusal loop (refusals not routed through a pair)
    /// keeps every field of every refusing landing (WP-375 review:
    /// `combine_landings` unions through [`Pins::union`]).
    #[test]
    fn rq_combine_landings_refusals_keep_every_pin_field() {
        let (a, b) = (Symbol::from_index(1), Symbol::from_index(2));
        with_anchor(|anchor, file| {
            let landing = |tier: u64, want: Stance| Landing {
                anchor,
                at: At { file, lo: 0, hi: 1, tier, macro_site: None },
                want: Want::Claim(want),
                rooted: None,
                pins: Pins::default(),
                guard: None,
                family: None,
                next_rung: None,
                unasked: None,
                keeps: false,
            };
            let landings = [
                landing(0b10, refuse_every_field(1, a, "a", 3)),
                landing(0b10, refuse_every_field(2, b, "b", 4)),
            ];
            let mut counters = BTreeMap::new();
            let c = combine_landings(&landings, None, Stage::T1, false, &mut counters)
                .expect("combines")
                .expect("a claim");
            let Stance::Refuse { pins, .. } = c.stance else { panic!("a refusal") };
            assert_every_pin_field(&pins, a, b);
        });
    }

    /// A tier-2 site whose fates give more than one cause (WP-373 merged with
    /// WP-374): the site refuses with the first cause's reason, and every
    /// cause is noted and counted at `t2`, by the site (`By::Site`) and beside
    /// a landing's own refusal (`By::Own`).
    #[test]
    fn rq_t2_site_notes_every_cause() {
        let a = Symbol::from_index(1);
        with_anchor(|anchor, file| {
            let landing = |want: Stance| Landing {
                anchor,
                at: At { file, lo: 0, hi: 1, tier: tiers::T2, macro_site: None },
                want: Want::Claim(want),
                rooted: Some(Vec::new()),
                pins: Pins::default(),
                guard: None,
                family: None,
                next_rung: None,
                unasked: None,
                keeps: false,
            };
            let edit = || Stance::Replace {
                pieces: Vec::new(),
                rung: 3,
                unkeyed: false,
                pins: Pins::default(),
            };
            let site = SiteFates {
                guard: Some(Guard { reason: Reason::Pasted, cause: "pasted" }),
                also: vec!["use_unrecorded"],
                notes: BTreeSet::new(),
            };
            let cases = [
                ([landing(edit()), landing(edit())], Reason::Pasted),
                (
                    [landing(refuse_every_field(1, a, "a", 3)), landing(edit())],
                    Reason::UsesDisagree,
                ),
            ];
            for (landings, want) in cases {
                let mut counters = BTreeMap::new();
                let c = combine_landings(&landings, Some(&site), Stage::T2, false, &mut counters)
                    .expect("combines")
                    .expect("a claim");
                let Stance::Refuse { reason, .. } = c.stance else { panic!("a refusal") };
                assert_eq!(reason, Why::from(want));
                for cause in ["pasted", "use_unrecorded"] {
                    assert!(c.notes.contains(format!("cause {cause}").as_bytes()), "{cause}");
                    assert_eq!(counters.get(&format!("m4.rq.t2.{cause}")), Some(&1), "{cause}");
                }
            }
        });
    }

    /// WP-897: in the judged search a whole name in a body whose fates give the
    /// one cause `use_unrecorded` is written as its landings say, with a note,
    /// and neither refused nor counted for it. Any further cause, any other
    /// cause, a head site, tier 1 and every other mode refuse as before, and a
    /// landing's own refusal stands.
    #[test]
    fn wp897_an_unrecorded_copy_alone_refuses_no_whole_name_in_the_judged_search() {
        let a = Symbol::from_index(1);
        with_anchor(|anchor, file| {
            let landing = |tier: u64, want: Stance| Landing {
                anchor,
                at: At { file, lo: 0, hi: 1, tier, macro_site: None },
                want: Want::Claim(want),
                rooted: Some(Vec::new()),
                pins: Pins::default(),
                guard: None,
                family: None,
                next_rung: None,
                unasked: None,
                keeps: false,
            };
            let edit = || Stance::Replace {
                pieces: Vec::new(),
                rung: 3,
                unkeyed: false,
                pins: Pins::default(),
            };
            let fates = |cause, also: &[&'static str]| SiteFates {
                guard: Some(Guard { reason: Reason::MacroBody, cause }),
                also: also.to_vec(),
                notes: BTreeSet::new(),
            };
            let combine = |landings: &[Landing], site: &SiteFates, stage, judged| {
                let mut counters = BTreeMap::new();
                let claim = combine_landings(landings, Some(site), stage, judged, &mut counters);
                (claim.expect("combines").expect("a claim"), counters)
            };
            let alone = fates("use_unrecorded", &[]);
            let more = fates("use_unrecorded", &["stringized_only"]);
            for (stage, tier) in
                [(Stage::T2, tiers::T2), (Stage::Head, tiers::T2), (Stage::T1, tiers::T1)]
            {
                let edits = [landing(tier, edit()), landing(tier, edit())];
                let refused = |site: &SiteFates, judged| {
                    let (c, counters) = combine(&edits, site, stage, judged);
                    let Stance::Refuse { reason, .. } = c.stance else { panic!("{stage:?}") };
                    assert_eq!(reason, Why::from(Reason::MacroBody), "{stage:?}");
                    let cause = site.guard.expect("a guard").cause;
                    assert!(c.notes.contains(format!("cause {cause}").as_bytes()), "{stage:?}");
                    let counter = format!("m4.rq.{}.{cause}", stage.name());
                    assert_eq!(counters.get(&counter), Some(&1), "{stage:?}");
                };
                refused(&alone, false);
                refused(&more, true);
                for cause in ["pasted", "invoked", "directive_use", "record_gap"] {
                    refused(&fates(cause, &[]), true);
                }
                if stage != Stage::T2 {
                    refused(&alone, true);
                    continue;
                }
                let (c, counters) = combine(&edits, &alone, stage, true);
                assert!(matches!(c.stance, Stance::Replace { rung: 3, .. }), "{stage:?}");
                assert_eq!(c.notes, BTreeSet::from([b"offered: use_unrecorded".to_vec()]));
                let counter = format!("m4.rq.{}.use_unrecorded", stage.name());
                assert_eq!(counters.get(&counter), None);

                let own = [landing(tier, refuse_every_field(1, a, "a", 3)), landing(tier, edit())];
                let (c, _) = combine(&own, &alone, stage, true);
                let Stance::Refuse { reason, .. } = c.stance else { panic!("{stage:?}") };
                assert_eq!(reason, Why::from(Reason::UsesDisagree), "{stage:?}");
                assert!(c.notes.is_empty(), "{stage:?}: {:?}", c.notes);
            }
        });
    }

    /// When a guarded-pair directive's retained-leg nomination (`::legacy::detail`)
    /// is declined (undelivered), `claims` must not accept the guarded session's
    /// certificate for `int detail::stays()`: it regenerates without covered
    /// nominations so neither `::legacy::detail::stays` nor the unpaired root
    /// directive edit `using namespace ::acme;` is emitted.
    #[test]
    #[allow(clippy::too_many_lines, reason = "in-process fold and declined-nomination check")]
    fn wp448_declined_guarded_pair_nomination_regenerates_without_guarded_session() {
        use slip_kiln::ParseOptions;
        use slip_kiln::tree::Tree;
        use slip_reduce::Shards;
        use slip_reduce::fold::{BlobStore, FileSource, FoldOptions, Wraps, fold};

        use crate::case_scratch::Scratch;
        use crate::relocate::blocks::plan_blocks;
        use crate::relocate::{BlobSink, extract_facts, publish_facts};

        #[derive(Default)]
        struct MemBlobs(BTreeMap<Digest, Vec<u8>>);
        impl BlobSink for MemBlobs {
            fn has_blob(&self, id: &Digest) -> Result<bool, String> {
                Ok(self.0.contains_key(id))
            }
            fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
                self.0.insert(*id, bytes.to_vec());
                Ok(())
            }
        }
        impl BlobStore for MemBlobs {
            fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
                Ok(self.0.get(id).cloned())
            }
        }
        struct MemFiles(BTreeMap<Vec<u8>, Vec<u8>>);
        impl FileSource for MemFiles {
            fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
                Ok(self.0.get(path).cloned())
            }
        }
        struct MemShards(Vec<(Digest, Vec<u8>)>);
        impl Shards for MemShards {
            fn open(&self, i: usize) -> Result<Option<Vec<u8>>, String> {
                Ok(Some(self.0[i].1.clone()))
            }
            fn len(&self) -> usize {
                self.0.len()
            }
            fn observer(&self, i: usize) -> Digest {
                self.0[i].0
            }
        }
        struct MemParts(BTreeMap<Digest, Vec<u8>>);
        impl BasisPartLoader for MemParts {
            fn load_part(&self, id: &Digest) -> Result<Vec<u8>, String> {
                self.0.get(id).cloned().ok_or_else(|| "missing part".to_owned())
            }
        }

        let dep = "namespace legacy { namespace detail { int stays(); } }\n";
        let m_cpp = "#include \"dep/h.h\"\n\
                     namespace legacy { int mover() { return 1; } }\n\
                     using namespace legacy;\n\
                     using namespace detail;\n\
                     int detail::stays() { return mover(); }\n";
        let other = "namespace legacy { namespace detail { int other_mover() { return 2; } } }\n";
        let files_map = [("dep/h.h", dep), ("m.cpp", m_cpp), ("other.cpp", other)];
        let scratch = Scratch::in_test_root_or_temp("wp448-declined-guarded").unwrap();
        let pairs: Vec<(&str, &[u8])> = files_map.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
        let tree = Tree::new(&scratch, "case", &pairs).unwrap();
        let root = tree.root().to_string_lossy().into_owned();
        let ownership = Ownership {
            owned: vec![root.as_bytes().to_vec()],
            readonly: vec![format!("{root}/dep").into_bytes()],
        };
        let rule = MigrateRule { from: vec![b"legacy".to_vec()], to: vec![b"acme".to_vec()] };
        let inc = format!("-I{root}");
        let m_obs = tree.observer("m.cpp", "c++20", &[&inc]);
        let other_obs = tree.observer("other.cpp", "c++20", &[&inc]);
        let mut opts = ParseOptions::default();
        opts.written = true;
        opts.pp_record = true;
        let mut store = MemBlobs::default();
        let mut shards = Vec::new();
        for obs in [&m_obs, &other_obs] {
            let (mut shard, facts) = tree
                .parse(obs, &opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    extract_facts(unit, &rule, &ownership, &sp)
                })
                .unwrap();
            let facts = facts.unwrap().unwrap();
            shard.facts = Some(publish_facts(&facts, &mut store).unwrap());
            shards.push((obs.id, shard.to_bytes()));
        }
        let mem_files = MemFiles(
            files_map
                .iter()
                .map(|&(k, v)| (format!("{root}/{k}").into_bytes(), v.as_bytes().to_vec()))
                .collect(),
        );
        let mut fopts = FoldOptions::new(rule.clone(), ownership.clone(), Wraps::Wired);
        let folded = fold(&MemShards(shards), &store, &mem_files, &mut fopts).unwrap();

        let run_claims = |decline_detail_udir: bool| -> Vec<String> {
            let parts = MemParts(folded.parts_bytes.clone());
            let (_, texts) = tree
                .parse(&m_obs, &opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    let sites = Sites::new(unit, &ownership);
                    let fref = |f: FileId| sites.file_ref(f);
                    let input = slip_digest::Input {
                        ast: unit.ast(),
                        sm: unit.sm(),
                        subject_path: &sp,
                        inclusions: unit.inclusions(),
                    };
                    let mut keys = Keys::new(&input);
                    let mut basis = BasisLookup::new(&folded.basis, &parts);
                    let mut builder = MigrateClaimBuilder::new();
                    plan_blocks(
                        unit,
                        &rule,
                        &ownership,
                        &mut keys,
                        &mut basis,
                        &fref,
                        &sp,
                        &mut builder,
                    )
                    .unwrap();
                    let ast = unit.ast();
                    let detail_udir = ast
                        .written_refs
                        .iter()
                        .filter_map(|(id, r)| (r.role == RefRole::UsingDirective).then_some(id))
                        .nth(1)
                        .unwrap();
                    write_claims_declining(
                        unit,
                        &rule,
                        &ownership,
                        &mut keys,
                        &mut basis,
                        &fref,
                        &sp,
                        &mut builder,
                        Judge::Deferred,
                        &|id| decline_detail_udir && id == detail_udir,
                    )
                    .unwrap();
                    let (edits, _, _) = builder.finish(Digest([0; 32]));
                    let render = |pieces: &[Piece]| -> String {
                        pieces
                            .iter()
                            .filter_map(|p| match p {
                                Piece::Literal(b)
                                | Piece::Identifier { text: b, .. }
                                | Piece::Spelled { text: b, .. } => {
                                    Some(String::from_utf8_lossy(b).into_owned())
                                }
                                _ => None,
                            })
                            .collect()
                    };
                    edits
                        .claims
                        .iter()
                        .filter(|c| c.stance == slip_model::edits::Stance::Replace)
                        .map(|r| render(&r.pieces))
                        .chain(
                            edits
                                .insertions
                                .iter()
                                .filter(|i| i.stance == InsertStance::Insert)
                                .map(|i| render(&i.pieces)),
                        )
                        .collect::<Vec<_>>()
                })
                .unwrap();
            texts.unwrap()
        };

        // Control: delivered nomination uses the guarded session and emits both
        // `::legacy::detail` and `::legacy::detail::` (on `detail::stays`).
        let delivered = run_claims(false);
        assert!(
            delivered.iter().any(|t| t == "::legacy::detail"),
            "control must deliver ::legacy::detail: {delivered:?}"
        );
        assert!(
            delivered.iter().any(|t| t.contains("::legacy::detail::stays")),
            "control must certify ::legacy::detail::stays via guarded session: {delivered:?}"
        );

        // Declined nomination: guarded session MUST NOT be accepted; claims
        // regenerate without covered nominations so `::legacy::detail::stays`
        // is NOT emitted and the root pair `using namespace ::acme;` is unpaired.
        let declined = run_claims(true);
        assert!(
            !declined.iter().any(|t| t.contains("::legacy::detail::stays")),
            "undelivered guarded nomination must not emit guarded-session declarator edit: {declined:?}"
        );
        assert!(
            !declined.iter().any(|t| t.contains("using namespace ::acme;")),
            "undelivered guarded nomination must regenerate and unpair root directive: {declined:?}"
        );
    }
}
