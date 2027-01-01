//! The row classes and the proposer's outcome P0 (`spec/migrate.md` §11.3;
//! design 195-K §2.3, §2.5; WP-248; design 253r §2).
//!
//! **RQ-2.** Every written-reference row is in exactly one class, by the first
//! that matches in the order L, X, O, A, T, D, N; the role match has no default
//! arm, and a row that fits no class is an error that stops the work.
//!
//! **RQ-3** (replaced by design 253r §2.6; RQ-19, 253r2 §2.3). P0 reads
//! placements (π); the declarations on the routes Kiln records whole for each
//! walked component (a route set's found declaration and `qual_steps`, or the
//! first-path record's directives; a using-shadow, a namespace alias); and the
//! written form of an alias's or directive's target. Kiln's `using_directive`
//! link is the innermost directive only: it cross-checks the first-path record
//! (guards G1, G2), never a path. P0 computes no lookup set, decides for no
//! declaration off a recorded route whether it is visible or hides another,
//! and reads no overload.
//!
//! **RQ-4.** A side is taken from the found declaration, not from its entity.
//!
//! **RQ-14** (design 195-Ka §3.1, amended by 253r §2.6). A written name is one
//! qualifier chain of Kiln's rows (leader to terminal, `qualifier` entry links),
//! and its anchor is the first component, from the leader, whose found
//! declarations are not all namespaces or namespace aliases (an alias is a
//! step, not an anchor; since Kiln K-g one lookup may retain a namespace and an
//! alias of it, one step with two routes). A row before the anchor proposes nothing
//! (`Proposal::Prefix`): a namespace has openings on both sides, so it is never
//! asked for a side. A row after the anchor is found in the anchor's scope and
//! proposes nothing either (`Proposal::Tail`). Only the anchor has a claim site.
//! A chain that forks is unclassified (RQ-2).
//!
//! **RQ-15, RQ-16** (253r §2.2, §2.3; 253r2 §2.2, §2.6). P0 is the outcome of
//! the route walk W ([`walk`]) over every component from the leader through the
//! anchor: `keep` when the walk is alive as written, `reroot` when it is alive
//! with the root's own name respelled, else the direct spelling of the anchor's
//! found view. A route Kiln does not show is `unseen`, never `keep`, and carries
//! its [`Cause`] (`m4.rq.unseen.<cause>`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_kiln::Tokens;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::linkage::LanguageLinkage;
use slip_kiln::kiln::ast::written_refs::{
    AdlSet, DefOnlyRoutes, DefOnlySite, DependentBaseAnswer, DependentLookupKind, QualLink,
    QualStep, REF_BUILTIN, REF_DEPENDENT, REF_INEXACT, ROUTES_AMBIGUOUS, RefLookup, RefRole,
    RefUdirPath, Route, RouteKind, RouteState, WrittenRef, WrittenRefId, WrittenRefs,
};
use slip_kiln::kiln::lex::{Punct, TokKind};
use slip_kiln::kiln::pp::{DefIx, Origin};
use slip_kiln::kiln::source::{FileId, Span};
use slip_kiln::ranges::{self, Tier};
use slip_kiln::sites::{Located, Sites};
use slip_kiln::whole_sets::{Whole, WholeSets as _};
use slip_model::Digest;
use slip_model::edits::tiers;
use slip_model::migrate::{DirectiveAfter, MigrateRule};
use slip_model::transform::FileClass;

use super::super::holder;
use super::super::moved_places::MovedPlaces;
use super::super::{FileCache, NsCache, namespace_scope_unit_by};
use super::nsalias::MovedAliases;
use super::world::{Side, World};

/// A written name's file and byte range.
pub type Site = (FileId, u32, u32);

/// Kiln's body site of a name written in a replacement list (tier 2,
/// `PpRecord::written_range`'s `Place::Body`; design macro-sites §1.4): the
/// definition and its first and last body token the name's bytes cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BodyKey {
    pub def: DefIx,
    pub toks: (u32, u32),
}

/// The head of a head site (design macro-viability §3.1, H1 (b)): a name
/// whose anchor is not written where its namespace qualifier is (an argument
/// used in a replacement list, or a `##` result), its qualifier written in
/// one replacement list; or whose anchor a macro after the qualifier spells,
/// its qualifier plain file text (WP-1034). The site is the qualifier's
/// bytes; the anchor is never edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeadAnchor {
    /// The last row of the qualifier (the anchor's `qualifier` entry).
    pub head: WrittenRefId,
    /// The end of the anchor's carrier in the head's file (design §3.4):
    /// the body token of the parameter that delivered it, or the body
    /// tokens of its paste chain (also when the right operand of a paste of
    /// two was empty, WP-897), in the head's definition, from Kiln's
    /// `PpRecord::origin` and `PpRecord::body_tokens` (KM-5). `None` for a
    /// qualifier in file text: no macro expansion shares it, so it has no head
    /// obligation.
    pub carrier_hi: Option<u32>,
}

/// The operands of the paste of two whose left operand is body token `tok`,
/// from the token's `PpRecord::paste_chain` (WP-897,
/// `spec/landed/migrate/WP-897.md`): when the copy of such a token is
/// delivered as it is written, the right operand was empty. `None` for a
/// token in no paste, for a right operand and in a longer chain: there the
/// results of different expansions end at different operands, so their
/// carriers would be of two head obligations, neither of them answered by
/// every expansion.
fn empty_paste(chain: (u32, u32), tok: u32) -> Option<(u32, u32)> {
    (chain.0 == tok && chain.1 == tok + 2).then_some(chain)
}

/// Bound on every walk up a context or qualifier chain.
const MAX_CHAIN: usize = 1024;

/// The class of a row (`spec/migrate.md` §11.3), in first-match order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowClass {
    /// Local: found in a block, parameter, class, template-parameter or
    /// enumeration scope.
    L,
    /// Read-only or uneditable: in a file the request does not own, or a written
    /// name that is not plain file text (a macro, an inexact range).
    X,
    /// Operators and literal suffixes.
    O,
    /// Found by argument-dependent lookup, or a dependent row that may be.
    A,
    /// A declaring tag: an elaborated-type-specifier that declares.
    T,
    /// A declarative name: directive and alias targets, using-declarators,
    /// friend declarators, qualified declarator-ids, base specifiers,
    /// specialisation targets.
    D,
    /// A named reference: everything else.
    N,
}

impl RowClass {
    /// Every class, in first-match order.
    pub const ALL: [RowClass; 7] =
        [RowClass::L, RowClass::X, RowClass::O, RowClass::A, RowClass::T, RowClass::D, RowClass::N];

    /// The lower-case name used in counters and reports.
    pub fn name(self) -> &'static str {
        match self {
            RowClass::L => "l",
            RowClass::X => "x",
            RowClass::O => "o",
            RowClass::A => "a",
            RowClass::T => "t",
            RowClass::D => "d",
            RowClass::N => "n",
        }
    }
}

/// What P0 proposes for a row (`spec/migrate.md` §11.3, design 253r §2.3).
/// Computed and counted; K1 writes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Proposal {
    /// The walk is alive as written (`W(name, S)`): the written name stays as it
    /// is.
    Keep,
    /// The walk is alive once the root's own components are respelled under
    /// `--to` (`W(name, M)`, through the root's name): rung 1, nothing else of
    /// the name changes (253r §2.3 row 3, RQ-17).
    Reroot,
    /// Respell toward the namespace view holding the anchor's found declarations
    /// (the direct spelling, 253r §2.3 row 4): the side and that namespace (its
    /// first `Namespace` declaration, Kiln's `Ast::enclosing_namespace`), held by
    /// every found declaration. With side `Out` the view is not under the root.
    Spell {
        /// The side of the found declarations.
        side: Side,
        /// The namespace that holds them.
        view: DeclId,
    },
    /// Some walked component's route is one Kiln's record does not show (a
    /// using-directive on a qualified route, routes Kiln marks incomplete, an
    /// alias whose target cannot be walked): never `keep`, never an edit (RQ-16;
    /// K2 refuses it).
    Unseen,
    /// The found declarations are on more than one side: nothing is proposed.
    Split,
    /// The found declarations are on one side, which differs from the written
    /// side, but no one namespace holds them all: the view is undefined, and
    /// nothing is proposed (WP-248 FR3, F2). WP-249 refuses or holds it.
    ViewSplit,
    /// Nothing found (an unresolved or dependent row with no found set, routes
    /// Kiln marks incomplete), or a found declaration that is a namespace at an
    /// anchor: nothing is proposed.
    None,
    /// A component of a written name before its anchor (it names a namespace),
    /// or any component of a name with no anchor (a using-directive or alias
    /// target, which the fold decides): no proposal, no site, never a contest
    /// (RQ-14).
    Prefix,
    /// A component of a written name after its anchor (found in the anchor's
    /// scope): the name proposes at the anchor; no proposal here, no site
    /// (RQ-14).
    Tail,
}

impl Proposal {
    /// The lower-case name used in counters.
    pub fn name(self) -> &'static str {
        match self {
            Proposal::Keep => "keep",
            Proposal::Reroot => "reroot",
            Proposal::Unseen => "unseen",
            Proposal::Spell { side: Side::M, .. } => "spell_m",
            Proposal::Spell { side: Side::S, .. } => "spell_s",
            Proposal::Spell { side: Side::Out, .. } => "spell_out",
            Proposal::Split => "split",
            Proposal::ViewSplit => "view_split",
            Proposal::None => "none",
            Proposal::Prefix => "prefix",
            Proposal::Tail => "tail",
        }
    }
}

/// One classified row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Kiln's id of the row.
    pub id: WrittenRefId,
    /// The terminal of the written qualifier chain that contains this row.
    pub(super) terminal: WrittenRefId,
    /// Its class.
    pub class: RowClass,
    /// P0's outcome.
    pub proposal: Proposal,
    /// The file the written name is in (its expansion file for a macro), and
    /// its byte offset there; `None` for a row in no file.
    pub at: Option<(FileId, u32)>,
    /// The claim site, for the anchor of a class D or N written name only
    /// (RQ-14): the anchor's whole written name (its qualifier included), plain
    /// tier-0 text of an owned file, or tier-1 argument text of one
    /// ([`Self::landing`]).
    pub site: Option<Site>,
    /// On the row that carries its name's outcome, whatever its class: the
    /// name's tier-1 site when the whole written name (through the anchor) is
    /// argument text of one macro invocation in an owned file, every component
    /// located there ([`Classifier::argument_site`]). Each such name is one
    /// landing of that site in this observer (`spec/migrate.md` §11.8,
    /// `spec/landed/migrate/WP-366.md`, design macro-sites §1.3); or its
    /// tier-2 site when the whole written name is consecutive tokens of one
    /// macro's replacement list in an owned file ([`Self::body`],
    /// [`Classifier::body_site`]; design macro-sites §1.4). `None` for a name
    /// written at tier 0 or class X.
    pub landing: Option<Site>,
    /// With [`Self::landing`] at tier 2: Kiln's body site of the name.
    pub body: Option<BodyKey>,
    /// With [`Self::landing`] at a head site (design macro-viability §3.1,
    /// H1 (b)): the head, and the end of the anchor's carrier. The site and
    /// [`Self::body`] are then the qualifier's, not the whole name's.
    pub head: Option<HeadAnchor>,
    /// On the row that carries its name's outcome: the sides of every `need` of
    /// its walk, `Out` included (design 253r §3, `contested_split`; WP-253 FR1
    /// ruling 2), sorted, each once; empty on every other row.
    pub demanded: Vec<Side>,
    /// Why the outcome is `unseen` (design 253r2 §2.6), on the row that carries
    /// an `unseen` outcome; `None` on every other row.
    pub unseen: Option<Cause>,
    /// On the row that carries its name's outcome: the using-declarations
    /// (Kiln `shadow_using`) whose shadows the walk trusted through `carried`
    /// (RQ-24), sorted, each once. When WP-249 declines one of their declarator
    /// claims, this name is refused in the same round (A-applied, 253r3 §4).
    /// Empty on every other row.
    pub through: Vec<DeclId>,
    /// On the row that carries an `unseen` outcome of cause `shadow_dead` or
    /// `step_disagree`, or a `spell` outcome: every declaration on the routes
    /// the walk read (each route's found declaration, its written directive
    /// steps, an alias a component found, and the using-declaration of a found
    /// using-shadow), sorted, each once: their units are the refusal's pins
    /// (253r3 §7 item 9, 253r2 §2.6; for `spell`, of an `inline_view` refusal,
    /// WP-249 FR1). Empty otherwise.
    pub route_decls: Vec<DeclId>,
    /// Of those, the namespace-scope carriers of the entities that bring an
    /// argument-dependent route's namespace to the call (WP-398), sorted, each
    /// once: a refusal of the name pins their units, as staying a moving
    /// bringer keeps its route alive. Empty when `route_decls` is.
    pub bringers: Vec<DeclId>,
    /// On the row that carries its name's outcome: a `keep` that holds only
    /// because its dead routes died at a bringer (WP-264). Verify's rejection
    /// of the unit that holds the name makes that unit a bringer holder
    /// ([`super::Survey::brought`]).
    pub past_bringer: bool,
    /// On an `unseen` row of cause `route_missing`: what P0 would propose if the
    /// name found in every specialization what it finds in its definition context
    /// ([`Classifier::definition_only`]). A proposal and nothing else: only the
    /// offers of a judged site read it. The claim stays the refusal, and no
    /// certificate, keep or pin may rest on it.
    pub(super) definition_only: Option<Proposal>,
    /// Where the name of a written template-id stands, by Kiln's record (`spec/ast.md`
    /// §18.18), or the plain callee of a dependent call ([`Classifier::first_form`]),
    /// if it is plain tier-0 text of an owned file, in a declaration that moves. In
    /// class A it is the bare callee of a call whose function an argument can find. That
    /// gets the path that the row proposes, for the judged search alone
    /// (`spec/landed/migrate/WP-973.md`, `spec/landed/migrate/WP-1038.md`).
    pub template_id: Option<Site>,
    /// Whether the name at `template_id` is the first form there, and the path is tried
    /// only where a judgment refuses it ([`FirstForm::Name`]).
    pub(super) name_first: bool,
}

/// Which form of the callee of a dependent call is first (WP-973, WP-1038).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FirstForm {
    Path,
    Name,
}

/// Why a written name is `unseen` (design 253r2 §2.3, §2.6; counted per cause as
/// `m4.rq.unseen.<cause>` over class D and N names).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cause {
    /// Kiln marks a component's route set incomplete or ambiguous, or its lookup
    /// sets as not whole.
    RouteIncomplete,
    /// A namespace-qualified component found something and has no route set (a
    /// Kiln defect: §18.16.1 presence).
    RouteMissing,
    /// Kiln's first-path record of an unqualified component fails closed.
    PathFailClosed,
    /// Two Kiln records that must agree disagree (guards G1, G2).
    RecordDisagree,
    /// A component after `decltype(…)::` or a splice whose anchor is not local.
    Specifier,
    /// A declaration on the route whose side and holding namespace part (θ of a
    /// found declaration, π of an alias, directive or shadow: `Out` under the
    /// root, or `S`/`M` outside it), or whose θ exceeds the chain bound (253r3
    /// §5).
    Placement,
    /// A namespace alias or using-directive whose target is not alive as written
    /// (dead, a cycle, no rows, a terminal row that found something that is not a
    /// namespace or alias): `denotes` (253r2 §3, 253r3 §3).
    AliasDead,
    /// A using-shadow on the route whose using-declarator's own outcome does not
    /// keep its entity: `carried` (253r3 §4, RQ-24).
    ShadowDead,
    /// A step denoting a non-root namespace under the root, reached from a moving
    /// view, whose lookup is unqualified and has no route set (exposure (a),
    /// 253r2 §2.4; Kiln K-g ends it).
    StepMulti,
    /// A step denoting a non-root namespace under the root, reached from a moving
    /// view, through a qualified route set with a written directive step
    /// (exposure (b), 253r2 §2.4; Kiln K-h would end it).
    StepPaths,
    /// A step whose alive routes leave different views (253r3 §6, RQ-26).
    StepDisagree,
}

impl Cause {
    /// Every cause, in counter order.
    pub const ALL: [Cause; 11] = [
        Cause::RouteIncomplete,
        Cause::RouteMissing,
        Cause::PathFailClosed,
        Cause::RecordDisagree,
        Cause::Specifier,
        Cause::Placement,
        Cause::AliasDead,
        Cause::ShadowDead,
        Cause::StepMulti,
        Cause::StepPaths,
        Cause::StepDisagree,
    ];

    /// The lower-case name used in counters.
    pub fn name(self) -> &'static str {
        match self {
            Cause::RouteIncomplete => "route_incomplete",
            Cause::RouteMissing => "route_missing",
            Cause::PathFailClosed => "path_fail_closed",
            Cause::RecordDisagree => "record_disagree",
            Cause::Specifier => "specifier",
            Cause::Placement => "placement",
            Cause::AliasDead => "alias_dead",
            Cause::ShadowDead => "shadow_dead",
            Cause::StepMulti => "step_multi",
            Cause::StepPaths => "step_paths",
            Cause::StepDisagree => "step_disagree",
        }
    }
}

/// What [`Classifier::rows`] returns.
#[derive(Clone, Debug, Default)]
pub(in crate::relocate) struct RowsOut {
    /// The independent spelling rows, in `WrittenRefId` order.
    pub(in crate::relocate) rows: Vec<Row>,
    /// A linked destructor type binding that the primary spelling cannot carry.
    pub(super) dtor_conflicts: Vec<DtorBindingConflict>,
    /// Written names (one per terminal row).
    pub(in crate::relocate) names: u64,
    /// Written names with an unqualified component whose using-directive link
    /// lies under the root on a side other than its holder's
    /// (`m4.rq.hold_gap_udir`, design 253r §4).
    pub(in crate::relocate) hold_gap_udir: u64,
    /// U1 (WP-305): after-image directives a directive's or alias's target name
    /// could not be walked through in the image (ambiguous or missing there); the
    /// caller walks again with them kept.
    pub(in crate::relocate) demote: Vec<DeclId>,
    /// WP-361: directives the image keeps whose target is written from the global
    /// namespace, so that it walks through none of the after-image's directives,
    /// each with the after-image directives its target as written was found
    /// through (the pairs it keeps).
    pub(in crate::relocate) kept_rooted: Vec<(DeclId, Vec<DeclId>)>,
    /// WP-361: the sites of using-directive targets this observer keeps as
    /// written because they nominate a namespace outside the rule's: a `keep`
    /// there contests another observer's edit of the same text (an includer of
    /// the same header for which it nominates the rule's namespace).
    pub(in crate::relocate) foreign_targets: Vec<(WrittenRefId, Site)>,
    /// WP-361: directives of the plan's fallback set whose nominee (Kiln's
    /// terminal row of the target: a namespace under the root, or the root) the
    /// image declares on no stayers' opening in this unit
    /// ([`Classifier::fallen_without_stayers`]), each with its nominee's path.
    /// WP-1036: an alias with two targets can be here too, since it is in that
    /// set. It is never read.
    pub(in crate::relocate) fallen_unseen: Vec<(DeclId, Vec<Vec<u8>>)>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct DtorBindingConflict {
    pub(super) companion: WrittenRefId,
    /// For a qualified lookup, keeping the primary qualifier's anchor may
    /// cure the disagreement even when the alias and the holder already stay.
    pub(super) qualifier_anchor: Option<WrittenRefId>,
}

/// A row that fits no class (RQ-2): the work stops.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unclassified {
    /// Kiln's id of the row.
    pub id: WrittenRefId,
    /// Its role.
    pub role: RefRole,
    /// Where it is, for a person.
    pub at: String,
}

/// Classifies rows and computes P0 for one unit.
pub(in crate::relocate) struct Classifier<'u, 'c> {
    unit: &'u Unit<'u>,
    ast: &'u Ast,
    rule: &'c MigrateRule,
    tokens: Tokens<'u>,
    /// Pattern entries with a `SpecRef` whose lookup was argument-dependent
    /// (built once).
    spec_adl: HashSet<WrittenRefId>,
    /// Pattern entries with a `SpecRef` whose function ordinary lookup found, alone or as
    /// the arguments did too (built once).
    spec_definition: HashSet<WrittenRefId>,
    /// Each namespace alias's and using-directive's target name: the terminal
    /// row of role `ns-alias` or `using-directive` the declaration holds
    /// (`enclosing`, Kiln §18.3), built once (design 253r2 §3).
    targets: HashMap<DeclId, WrittenRefId>,
    /// Each using-declaration's declarator names: the terminal rows of role
    /// `using-decl` it holds (`enclosing`, Kiln §18.3), built once (253r3 §4).
    /// More than one for one declaration is "more than one name": not carried.
    declarators: HashMap<DeclId, Vec<WrittenRefId>>,
    /// U1's after-image directive set (WP-305, [`super::udir`]): each directive the
    /// image retargets or pairs. Every other directive is as written.
    udirs: HashMap<DeclId, DirectiveAfter>,
    /// WP-351: the paired directives of `udirs` whose target the image writes from
    /// the global namespace (`using namespace sys;` becomes `using namespace
    /// ::legacy::sys;`, [`Self::rooted_view`]): their target walks through no
    /// directive.
    rooted: HashSet<DeclId>,
    /// The `--from`-rooted canonical paths of every `Pair`/`PairGuarded` directive
    /// in `udirs`: each declares (via its guard) or requires (via its image
    /// directive) the destination namespace and every prefix under `--from` on `M`.
    pair_paths: Vec<Vec<Vec<u8>>>,
    /// WP-361: the directives of the plan's directive fallback set (a contest
    /// between includers over one of them, [`super::udir::fallback_set`]): a kept
    /// one is never written from the global namespace ([`Self::kept_rooted_view`]).
    /// WP-1036: and the aliases with two targets ([`super::nsalias`]), kept as written.
    fallback: HashSet<DeclId>,
    /// WP-264: the holders (`enclosing`) of written names whose unit is in the
    /// plan's bringer holders ([`super::bringer_holders`]): their names are
    /// walked with every bringer held, as under WP-398.
    bringer_holders: HashSet<DeclId>,
    /// U3: the aliases that name the movers' view in the image, each with the units
    /// that hold it there. Every other alias is as written.
    aliases: MovedAliases,
    /// Which places the move touches, for the lookups that left some unsearched.
    moved: MovedPlaces<'u, 'c>,
    /// Per-TU cache for canonical holder resolution (`relocate::holder`).
    holders: std::cell::RefCell<holder::HolderCache>,
}

/// One event of a component's route (design 253r §2.2, 253r2 §2.2),
/// hand-buildable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Event {
    /// `need(p)`: alive iff `p` is `Out` or the current view's side.
    Need(Side),
    /// `need(π(d))` of a written using-directive `d` on the route: as `Need`,
    /// and a walk that dies here died at a directive (`m4.rq.hold_gap_udir`).
    Udir(Side),
    /// `cur := v`: what an alias or directive denotes (`denotes`, its target
    /// walked as written), or `Out` at a found namespace outside the root. A
    /// [`View`] is built only in those two places (RQ-23, I-1).
    Enter(View),
    /// `cur := v` at an entity that brings a selected argument-dependent route's
    /// namespace (WP-398): as `Enter`, and a `need` that fails after it on the
    /// route is a death at a bringer ([`Death::Brought`], WP-264).
    Bring(View),
    /// The root namespace: `cur := root_side`, and the walk used the root.
    Root,
    /// Kiln's record does not show the route (static: the whole walk is
    /// unseen, with this cause).
    Unseen(Cause),
    /// The step's route set is not exhaustive (253r2 §2.4): unseen, with this
    /// cause, when reached with `cur == M`.
    Exposed(Cause),
    /// C4 (253r2 §2.1): an unqualified component through a directive at `M`
    /// that denotes `S` (its names appear outside the root in the image): dead
    /// when reached, at a directive.
    Shift,
    /// U1 `pair` (WP-305): the route passed a directive the image keeps and pairs
    /// with its image directive, so the walk sees both views until the next `need`
    /// (or [`Event::NsStep`]) picks the one the found declaration is on. `home`: π
    /// of the directive for an unqualified lookup when it is under the root; a pick
    /// of the other side is dead there (C4: the names would appear in another
    /// namespace).
    EnterPair {
        /// π of the directive, for an unqualified lookup under the root.
        home: Option<Side>,
    },
    /// U1 (WP-305): a namespace under the root, not the root, found on the route:
    /// whether the image declares it on `S` and on `M` in this unit. Read only in
    /// a view an after-image directive gave: in a paired view it picks the side
    /// (both: ambiguous, dead at a directive); otherwise the current side must
    /// declare it.
    NsStep {
        /// Some opening of it is placed `S`.
        s: bool,
        /// Some opening of it is placed `M`.
        m: bool,
        /// Every route of this step found this one namespace (Kiln's route records,
        /// each found declaration canonical): a route whose view's side does not
        /// declare it reaches nothing in the image, and is no view of the step.
        one: bool,
    },
}

/// The view a walk is in after an `Enter` (RQ-23, I-1, design 253r3 §2.2):
/// built only by `denotes` ([`View::walked`]) and at a found namespace outside
/// the root ([`View::outside_namespace`]). The type lives in a private module
/// so that no other code of `rows.rs` makes a view from a side it concluded.
mod view {
    use super::super::world::Side;

    /// A view the walk entered, and whether an after-image directive gave it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub(in crate::relocate::requalify) struct View(Side, bool);

    impl View {
        /// What `denotes` read from the walk of a target name as written.
        pub(in crate::relocate::requalify) fn walked(side: Side) -> View {
            View(side, false)
        }

        /// A found namespace outside the root (lemma N): `Out`.
        pub(in crate::relocate::requalify) fn outside_namespace() -> View {
            View(Side::Out, false)
        }

        /// An argument-dependent route's namespace as the entity that brings it
        /// places it (WP-398): the bringer's θ.
        pub(in crate::relocate::requalify) fn brought(side: Side) -> View {
            View(side, false)
        }

        /// U1 `retarget` (WP-305): the fold's decision for the directive, the third
        /// maker of a view. The image directive nominates the movers' view (`M`).
        pub(in crate::relocate::requalify) fn after_image() -> View {
            View(Side::M, true)
        }

        /// A view for hand-built events.
        #[cfg(test)]
        pub(in crate::relocate::requalify) fn test(side: Side) -> View {
            View(side, false)
        }

        /// The view's side.
        pub(in crate::relocate::requalify) fn side(self) -> Side {
            self.0
        }

        /// Whether an after-image directive gave the view.
        pub(in crate::relocate::requalify) fn image(self) -> bool {
            self.1
        }
    }
}

pub(super) use view::View;

/// One walked component: its routes, each its events in order. Each route is
/// run from the same view; the component's result is the first row of the
/// total combination of 253r3 §6 that matches ([`walk`]).
pub(super) type Component = Vec<Vec<Event>>;

/// Where a walk died (design 253r2 §2.2, §2.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Death {
    /// A `need` of a found declaration, an alias or a shadow failed.
    Need,
    /// A `need` failed on a selected argument-dependent route after a bringer
    /// gave its view ([`Event::Bring`]): the bringer and the found declaration
    /// part in the image (WP-264). At the anchor it does not kill the name when
    /// another route holds ([`combine`]).
    Brought,
    /// A written using-directive's `need` failed, or a `Shift` was reached, in
    /// the component of this index (leader 0).
    Directive(usize),
}

/// Where a walk starts (design 253r §2.2): at the global scope (`Out`) when the
/// leader follows `::`, else at the holder's side (`None`: no holder, asked only
/// when a `need` reads it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Start {
    /// The leader follows `::`.
    Global,
    /// π of the holder.
    Holder(Option<Side>),
}

/// The result of the walk W (design 253r §2.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Walk {
    /// Every `need` held. `used_root`: some component was the root's own name;
    /// `cur`: the side of the view the walk ended in (`None`: the holder's,
    /// never read).
    Alive {
        /// The root's own name was walked.
        used_root: bool,
        /// The view the walk ended in.
        cur: Option<Side>,
    },
    /// Some `need` failed or a `Shift` was reached.
    Dead(Death),
    /// Some walked component is unseen: statically, by exposure, or a step whose
    /// alive routes left different views (`step_disagree`).
    Unseen(Cause),
}

/// P0's outcome with what the census counts beside it (253r2 §2.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Outcome {
    /// The outcome.
    pub(super) proposal: Proposal,
    /// Why it is `unseen`, when it is.
    pub(super) unseen: Option<Cause>,
    /// `W(name, S)` died at a written directive in this component.
    pub(super) died_at_directive: Option<usize>,
    /// `keep`, and the anchor held only because its dead routes died at a
    /// bringer (WP-264): a candidate the image adds through the moved bringer
    /// is verify's to find, and its rejection pins the bringer.
    pub(super) past_bringer: bool,
}

impl Outcome {
    /// `proposal`, with nothing beside it.
    fn of(proposal: Proposal) -> Self {
        Self { proposal, unseen: None, died_at_directive: None, past_bringer: false }
    }
}

/// The anchor's selected found declarations, for P0's direct spelling (design
/// 253r §2.3 row 4): each one's π (`None` for a namespace or an alias) and the
/// namespace that holds it.
pub(super) struct AnchorFound {
    /// π of each found declaration.
    pub(super) sides: Vec<Option<Side>>,
    /// The namespace holding each found declaration.
    pub(super) views: Vec<Option<DeclId>>,
}

/// The routes [`Classifier::routes_of`] reads for one component: each one's
/// found declaration and namespace steps, and the exposure cause a step read
/// from them carries (253r2 §2.4).
enum Read {
    /// Lookup through a type-valued qualifier, in the named class.
    Member(Vec<DeclId>),
    Namespace {
        /// Each route: its found declaration, its steps in path order, and for
        /// an argument-dependent route the entities that bring its namespace.
        routes: Vec<(DeclId, Vec<QualStep>, Option<Vec<DeclId>>)>,
        /// The routes are the anchor's selected ones (Kiln's `route_selected`):
        /// all of them reach the declaration the lookup or overload resolution
        /// selected.
        selected: bool,
        /// `step_multi` for the first-path record, `step_paths` for a `Qualified`
        /// set with a written directive step, else `None`.
        exposure: Option<Cause>,
    },
}

impl<'u, 'c> Classifier<'u, 'c> {
    /// A classifier for `unit` under `rule` that walks with U1's after-image
    /// directive set `udirs` (WP-305; empty: every directive as written).
    #[allow(clippy::too_many_arguments, reason = "what the after-image decides, one field each")]
    pub(in crate::relocate) fn with_after_image(
        unit: &'u Unit<'u>,
        rule: &'c MigrateRule,
        udirs: HashMap<DeclId, DirectiveAfter>,
        rooted: HashSet<DeclId>,
        pair_paths: Vec<Vec<Vec<u8>>>,
        fallback: HashSet<DeclId>,
        bringer_holders: HashSet<DeclId>,
        aliases: MovedAliases,
        closed_world: bool,
    ) -> Classifier<'u, 'c> {
        let ast = unit.ast();
        let spec_adl = spec_adl_entries(&ast.written_refs);
        let spec_definition =
            spec_entries(&ast.written_refs, &[RefLookup::Unqualified, RefLookup::Both]);
        let targets = targets(ast);
        let declarators = declarators(ast);
        Classifier {
            unit,
            ast,
            rule,
            tokens: unit.tokens(),
            spec_adl,
            spec_definition,
            targets,
            declarators,
            udirs,
            rooted,
            pair_paths,
            fallback,
            bringer_holders,
            aliases,
            moved: MovedPlaces::new(ast, rule, closed_world),
            holders: std::cell::RefCell::new(holder::HolderCache::default()),
        }
    }

    /// The associated set of the entry `id`, or why it is not whole for the move.
    fn adl_for_move(&self, id: WrittenRefId) -> Option<Whole<&'u AdlSet>> {
        let wr = &self.ast.written_refs;
        let r = wr.get(id);
        let entity = if r.flags & REF_BUILTIN != 0 { None } else { r.entity };
        wr.adl_set_id(id).map(|set| self.moved.whole_for_move(wr, set, entity))
    }

    /// The entities that bring an argument-dependent route's namespace to the call
    /// (Kiln's ADL set, `spec/ast.md` §18.7.4): `Some` for an `AdlNamespace` route
    /// whose namespace has bringers, else `None` (the route is read as before WP-398:
    /// the found declaration alone, from the holder's view).
    fn adl_bringers(&self, id: WrittenRefId, rt: &Route) -> Option<Vec<DeclId>> {
        let RouteKind::AdlNamespace { ns } = rt.kind else { return None };
        let bringers = self.adl_for_move(id)?.ok()?.bringers(ns);
        (!bringers.is_empty()).then(|| bringers.to_vec())
    }

    /// The units that hold the alias whose target is `id` at the movers' view.
    pub(super) fn alias_subjects(&self, id: WrittenRefId) -> Option<&[(Digest, String)]> {
        let d = holder::namespace_alias_of(self.ast, id)?;
        self.aliases.get(&d).map(|alias| alias.subjects.as_slice())
    }

    /// Whether the target of `d`, a using-directive or an alias, names a turned alias
    /// ([`WalkCx::turned`]).
    fn through_turned_alias(&self, d: DeclId, cx: &WalkCx<'_, '_, '_, '_>) -> bool {
        let chain = self.targets.get(&d).and_then(|&target| self.chain_of(target).ok());
        chain.into_iter().flatten().any(|id| {
            let found = self.found(id, self.ast.written_refs.get(id));
            found.is_some_and(|f| f.iter().any(|d| cx.turned.contains(d)))
        })
    }

    /// The aliases and the written using-directives that the name ending at `terminal`
    /// goes through, and those that their targets go through in turn.
    pub(super) fn led_through(&self, terminal: WrittenRefId) -> BTreeSet<DeclId> {
        let wr = &self.ast.written_refs;
        let (mut out, mut names) = (BTreeSet::new(), vec![terminal]);
        while let Some(name) = names.pop() {
            for id in self.chain_of(name).into_iter().flatten() {
                let routes = wr.routes(id);
                let steps = routes.iter().flat_map(|route| self.ast.qual_steps(route));
                let directives = steps.filter_map(|&step| self.written_udir(step));
                let found = self.found(id, wr.get(id)).unwrap_or_default();
                let alias = |d: &DeclId| self.ast.decls.get(*d).kind() == DeclKind::NamespaceAlias;
                for d in directives.chain(found.into_iter().filter(alias)) {
                    if out.insert(d) {
                        names.extend(self.targets.get(&d));
                    }
                }
            }
        }
        out
    }

    /// The unit whose text writes reference `id` ([`holder::writer_unit_of`]).
    pub(super) fn writer_unit_of(
        &self,
        keys: &slip_digest::query::Keys<'_>,
        id: WrittenRefId,
    ) -> Option<DeclId> {
        holder::writer_unit_of(self.ast, keys, id, &mut self.holders.borrow_mut())
    }

    /// Whether P0 dismisses a route dead at a bringer for the name with row
    /// `id` (WP-264): not in a bringer holder, where every bringer must hold
    /// (WP-398).
    fn dismisses(&self, id: WrittenRefId) -> bool {
        !holder::writer_of(self.ast, id, &mut self.holders.borrow_mut())
            .is_some_and(|d| self.bringer_holders.contains(&d))
    }

    /// The independent spelling rows, in `WrittenRefId` order, classified and proposed,
    /// the number of written names (RQ-14) and of hold gaps (253r §4).
    ///
    /// # Errors
    ///
    /// The first written name (by its terminal's id) with a row that fits no
    /// class (RQ-2), or whose P0 needs a holder its anchor does not have
    /// ([`NoHolder`]); a qualifier chain that forks or never ends (RQ-2).
    pub(in crate::relocate) fn rows(
        &self,
        world: &mut World<'_>,
        file_cache: &mut FileCache<'_>,
        ns_cache: &mut NsCache<'_>,
    ) -> Result<RowsOut, RowsError> {
        let wr = &self.ast.written_refs;
        let n = wr.len();
        // Kiln links the written Type companion to the destructor's primary
        // row. It supplies type evidence, but has no separate spelling.
        let names_in = || wr.iter().filter(|&(id, _)| !wr.is_dtor_companion(id));
        // Each row's successors: the rows whose `qualifier` is an entry link to it.
        // A row with two is a fork (§11.3: a written name is one chain).
        let mut succ = vec![0u8; n];
        for (_, r) in names_in() {
            if let QualLink::Entry(q) = r.qualifier.link() {
                let s = &mut succ[q.index()];
                if *s != 0 {
                    return Err(RowsError::Chain {
                        id: q,
                        at: self.describe(wr.get(q)),
                        why: "the qualifier chain forks",
                    });
                }
                *s = 1;
            }
        }
        let mut slots: Vec<Option<Row>> = vec![None; n];
        let mut names = 0u64;
        let mut dtor_conflicts = Vec::new();
        let mut hold_gap_udir = 0u64;
        let mut cx = WalkCx {
            world,
            ns_cache,
            file_cache,
            denotes: HashMap::new(),
            carried: HashMap::new(),
            through: Vec::new(),
            route_decls: Vec::new(),
            bringers: Vec::new(),
            presence: None,
            applied: Vec::new(),
            demote: BTreeSet::new(),
            respell: HashMap::new(),
            turned: HashSet::new(),
            kept_rooted: BTreeMap::new(),
            foreign_targets: Vec::new(),
        };
        for (terminal, _) in names_in() {
            if succ[terminal.index()] != 0 {
                continue;
            }
            names += 1;
            let chain = self.chain_of(terminal)?;
            let (rows, hold_gap) = self.name(&chain, &mut cx)?;
            hold_gap_udir += u64::from(hold_gap);
            dtor_conflicts.extend(self.dtor_binding_conflict(terminal, &rows, &mut cx)?);
            for row in rows {
                let slot = row.id.index();
                slots[slot] = Some(row);
            }
        }
        let mut out = Vec::with_capacity(n);
        for (id, r) in names_in() {
            // A row on no chain that ends in a name (a cycle of qualifier links).
            let Some(row) = slots[id.index()].take() else {
                return Err(RowsError::Chain {
                    id,
                    at: self.describe(r),
                    why: "the row is on no qualifier chain that ends in a name",
                });
            };
            out.push(row);
        }
        let fallen_unseen = self.fallen_without_stayers(&mut cx);
        Ok(RowsOut {
            rows: out,
            dtor_conflicts,
            names,
            hold_gap_udir,
            demote: cx.demote.into_iter().collect(),
            kept_rooted: cx.kept_rooted.into_iter().collect(),
            foreign_targets: cx.foreign_targets,
            fallen_unseen,
        })
    }

    /// WP-361: the directives, and since WP-1036 the aliases, of the plan's
    /// fallback set (`fallback`: the fallen directives and the aliases with two
    /// targets) whose
    /// nominee (Kiln's terminal row of the target, as [`Self::rooted_view`] reads
    /// it) is the root or a namespace under it that the image declares on no
    /// stayers' opening in this unit ([`Self::presence`], the openings'
    /// placement). Kept as written there, such a directive would name a namespace
    /// the unit's image no longer declares on the stayers' side, which the pair
    /// the fallback withholds was the only image directive to answer. An alias in
    /// the result is never read.
    fn fallen_without_stayers(
        &self,
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> Vec<(DeclId, Vec<Vec<u8>>)> {
        let ast = self.ast;
        let mut out: Vec<(DeclId, Vec<Vec<u8>>)> = self
            .fallback
            .iter()
            .filter_map(|&d| {
                let r = ast.written_refs.get(*self.targets.get(&d)?);
                let n = ast.first(r.found.or(r.entity)?);
                if ast.decls.get(n).kind() != DeclKind::Namespace {
                    return None;
                }
                let path = cx.ns_cache.path_with_anon(ast, n);
                (path.starts_with(&self.rule.from) && !self.presence(&path, cx).0)
                    .then_some((d, path))
            })
            .collect();
        out.sort_unstable();
        out
    }

    /// Check the companion's actual lookup route (Kiln §18.4). A lexical
    /// lookup after a written qualifier has no qualifier on the Type row.
    /// A class lookup carried by the primary chain has the same anchor.
    /// A namespace-qualified lookup must agree with the primary spelling
    /// at their shared qualifier. Only the primary chain owns an edit.
    fn dtor_binding_conflict(
        &self,
        primary: WrittenRefId,
        rows: &[Row],
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> Result<Option<DtorBindingConflict>, RowsError> {
        let wr = &self.ast.written_refs;
        let Some(companion) = wr.dtor_companion(primary) else { return Ok(None) };
        let r = wr.get(companion);
        if !matches!(r.how, RefLookup::Unqualified | RefLookup::Qualified) {
            return Ok(None);
        }

        let chain = self.chain_of(companion)?;
        let binding = self.name_outcome(&chain, cx)?;
        if binding.class == RowClass::L {
            return Ok(None);
        }
        let proposal = binding.outcome.proposal;
        if r.how == RefLookup::Unqualified {
            return Ok((proposal != Proposal::Keep)
                .then_some(DtorBindingConflict { companion, qualifier_anchor: None }));
        }

        let anchor =
            rows.iter().find(|row| !matches!(row.proposal, Proposal::Prefix | Proposal::Tail));
        let carried = anchor.is_some_and(|row| {
            row.id == chain[binding.last]
                || (proposal == row.proposal && carries(proposal, row.site.is_some()))
        });
        Ok((!carried).then_some(DtorBindingConflict {
            companion,
            qualifier_anchor: anchor.map(|row| row.id),
        }))
    }

    /// The written name ending at `terminal`, from its leader (RQ-14).
    fn chain_of(&self, terminal: WrittenRefId) -> Result<Vec<WrittenRefId>, RowsError> {
        let wr = &self.ast.written_refs;
        let mut chain = Vec::new();
        let mut cur = terminal;
        for _ in 0..MAX_CHAIN {
            chain.push(cur);
            match wr.get(cur).qualifier.link() {
                QualLink::Entry(q) => cur = q,
                QualLink::None | QualLink::Global | QualLink::Specifier => break,
            }
        }
        if let QualLink::Entry(_) = wr.get(cur).qualifier.link() {
            return Err(RowsError::Chain {
                id: terminal,
                at: self.describe(wr.get(terminal)),
                why: "the qualifier chain has no leader",
            });
        }
        chain.reverse();
        Ok(chain)
    }

    /// The anchor's found declarations as P0 reads them (`found`: those of the
    /// routes its component read, the selected ones when any is selected, 253r2
    /// §2.2): each one's side, θ (253r3 §5; `None` for a namespace or an alias,
    /// or when θ exceeds its bound), and its holding namespace.
    fn anchor_found(&self, found: &[DeclId], cx: &mut WalkCx<'_, '_, '_, '_>) -> AnchorFound {
        AnchorFound {
            sides: found
                .iter()
                .map(|&d| if is_step_decl(self.ast, d) { None } else { cx.world.found_side(d) })
                .collect(),
            views: found.iter().map(|&d| holding_namespace(self.ast, d)).collect(),
        }
    }

    /// The rows of one written name, `chain` from its leader to its terminal
    /// (RQ-14, RQ-15, `spec/migrate.md` §11.3), and whether it has a hold gap
    /// (253r §4).
    fn name(
        &self,
        chain: &[WrittenRefId],
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> Result<(Vec<Row>, bool), RowsError> {
        let wr = &self.ast.written_refs;
        let named = self.name_outcome(chain, cx)?;
        let Named {
            classes,
            last,
            outcome,
            demanded,
            site,
            class,
            hold_gap,
            through,
            route_decls,
            bringers,
            head,
            definition_only,
            template_id,
            name_first,
        } = named;
        // A name written wholly in one macro argument, or in one macro's
        // replacement list: its row is a landing of that tier-1 or tier-2
        // site (§11.8), whatever its class but X.
        let (landing, body) = if class == RowClass::X {
            (None, None)
        } else if let Some((site, key, _)) = head {
            // H1 (b): the landing of the head's site. A head in file text is a
            // claim site of its own, not a landing.
            (key.map(|_| site), key)
        } else {
            let (id, r) = (chain[last], wr.get(chain[last]));
            match self.argument_site(id, r, cx.file_cache) {
                Some(site) => (Some(site), None),
                None => match self.body_site(id, r, cx.file_cache) {
                    Some((site, key)) => (Some(site), Some(key)),
                    None => (None, None),
                },
            }
        };
        let proposal = outcome.proposal;
        // The routes' records stay with a row that can refuse through them.
        let routed = matches!(outcome.unseen, Some(Cause::ShadowDead | Cause::StepDisagree))
            || matches!(proposal, Proposal::Spell { .. });
        let terminal = chain[chain.len() - 1];
        if proposal == Proposal::Prefix && class == RowClass::D {
            self.note_foreign_target(terminal, classes[last].1, cx);
        }
        let rows = chain
            .iter()
            .zip(&classes)
            .enumerate()
            .map(|(i, (&id, &(row_class, _)))| {
                let at = self.at(wr.get(id));
                let other = |proposal| Row {
                    id,
                    terminal,
                    class: row_class,
                    proposal,
                    at,
                    site: None,
                    landing: None,
                    body: None,
                    head: None,
                    demanded: Vec::new(),
                    unseen: None,
                    through: Vec::new(),
                    route_decls: Vec::new(),
                    bringers: Vec::new(),
                    past_bringer: false,
                    definition_only: None,
                    template_id: None,
                    name_first: false,
                };
                match i.cmp(&last) {
                    std::cmp::Ordering::Less => other(Proposal::Prefix),
                    std::cmp::Ordering::Equal if proposal == Proposal::Prefix => {
                        other(Proposal::Prefix)
                    }
                    std::cmp::Ordering::Equal => Row {
                        id,
                        terminal,
                        class,
                        proposal,
                        at,
                        site,
                        landing,
                        body,
                        head: head.filter(|_| class != RowClass::X).map(|(_, _, h)| h),
                        demanded: demanded.clone(),
                        unseen: outcome.unseen,
                        through: through.clone(),
                        route_decls: if routed { route_decls.clone() } else { Vec::new() },
                        bringers: if routed { bringers.clone() } else { Vec::new() },
                        past_bringer: outcome.past_bringer,
                        definition_only,
                        template_id: template_id.filter(|_| landing.is_none() && head.is_none()),
                        name_first,
                    },
                    std::cmp::Ordering::Greater => other(Proposal::Tail),
                }
            })
            .collect();
        Ok((rows, hold_gap))
    }

    /// The walk and outcome of one written name (`chain`, leader to terminal):
    /// each row's own class and editable range, the row that carries the
    /// outcome, P0's outcome, the sides its walk demands, the name's class and
    /// claim site, and whether it has a hold gap. [`Self::name`] makes the rows;
    /// `carried` asks a using-declarator's outcome and site (253r3 §4).
    fn name_outcome(
        &self,
        chain: &[WrittenRefId],
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> Result<Named, RowsError> {
        let wr = &self.ast.written_refs;
        // This name's own share of the walk's records (a nested `carried` walk of
        // a using-declarator takes its own share out before this one resumes).
        let mark_through = cx.through.len();
        let mark_route = cx.route_decls.len();
        let mark_bringers = cx.bringers.len();
        let mark_applied = cx.applied.len();
        let mut classes = Vec::with_capacity(chain.len());
        let mut steps = Vec::with_capacity(chain.len());
        for &id in chain {
            let r = wr.get(id);
            classes.push(self.classify(id, r, cx.file_cache).map_err(RowsError::Unclassified)?);
            steps.push(is_step(self.ast, self.found(id, r).as_deref()));
        }
        let terminal = chain[chain.len() - 1];
        let tr = wr.get(terminal);
        let anchor = anchor_of(&steps);
        if anchor.is_none() && !ends_in_namespace(tr.role, wr.is_reflect_operand(terminal)) {
            // No anchor: the name ends in a namespace, a using-directive's or an
            // alias's target, which the fold decides (class D), or the operand of
            // a `^^` (class N); any other role there stops the work (RQ-2).
            return Err(RowsError::Unclassified(Unclassified {
                id: terminal,
                role: tr.role,
                at: self.describe(tr),
            }));
        }
        // The row that carries the name's outcome: its anchor, or the terminal of
        // a name with no anchor (253r §2.3: it has an outcome only when its walk
        // has a `need`).
        let last = anchor.unwrap_or(chain.len() - 1);
        let or = wr.get(chain[last]);
        // The qualifier's operand has separate written rows. Kiln can certify
        // the member lookup scope even though this pattern has no entity yet.
        if anchor == Some(0)
            && or.qualifier.link() == QualLink::Specifier
            && or.dependent_lookup_kind() == Some(DependentLookupKind::TypeMember)
            && route_set_unseen(
                wr.route_state(chain[last]) == RouteState::Incomplete,
                wr.route_flags(chain[last]) & ROUTES_AMBIGUOUS != 0,
            )
            .is_none()
        {
            return Ok(Named::member_scope(classes, last));
        }
        let fail = |NoHolder| RowsError::NoHolder { id: chain[last], at: self.describe(or) };
        let start = self.start_of(chain[0], chain[last], cx);
        let mut components = Vec::with_capacity(last + 1);
        let mut anchor_read = Vec::new();
        for (i, &id) in chain[..=last].iter().enumerate() {
            let (c, found) = self.component(id, anchor == Some(i), cx);
            components.push(c);
            if anchor == Some(i) {
                anchor_read = found;
            }
        }
        let (demanded, has_need) = demanded(&components);
        let found_set = anchor.map(|_| self.anchor_found(&anchor_read, cx));
        let outcome = if anchor.is_none() && !has_need {
            Outcome::of(Proposal::Prefix)
        } else {
            let ast = self.ast;
            let from = &self.rule.from;
            let ns_cache = &mut *cx.ns_cache;
            let dismiss = self.dismisses(chain[last]);
            outcome(&components, start, found_set.as_ref(), dismiss, |v| {
                ns_cache.path_with_anon(ast, v).starts_with(from)
            })
            .map_err(fail)?
        };
        let outcome = self.kept_where_it_declares(outcome, terminal, cx);
        // WP-343: a kept directive's target that lost its nominee respells.
        let applied: Vec<DeclId> = cx.applied.drain(mark_applied..).collect();
        let walked = outcome.proposal;
        let outcome = self.target_respell(anchor, terminal, &applied, cx).unwrap_or(outcome);
        // 253r2 §2.6: an unqualified name whose walk died at a written
        // directive's `need` or a `Shift` (its leader's lookup) is a hold gap; its
        // outcome is the direct spelling.
        let unqualified = matches!(wr.get(chain[0]).qualifier.link(), QualLink::None);
        let hold_gap =
            unqualified && outcome.died_at_directive == Some(0) && outcome.unseen.is_none();
        // H1 (design macro-viability §3.1): the tail never decides.
        let head = anchor.and_then(|a| self.head_of(chain, a, &mut classes, cx.file_cache));
        let uneditable = classes[..=last].iter().any(|&(c, _)| c == RowClass::X);
        let class = name_class(classes[last].0, uneditable, self.is_d_terminal(tr));
        let site = match (outcome.proposal, class) {
            (Proposal::Prefix, _)
            | (_, RowClass::L | RowClass::X | RowClass::O | RowClass::A | RowClass::T) => None,
            (_, RowClass::D | RowClass::N) => classes[last].1,
        };
        let written = self.written(site, outcome.proposal, class, chain[last], cx.file_cache);
        self.demote_after_walk(anchor, terminal, walked, applied, written, cx);
        let through = drain_sorted(&mut cx.through, mark_through);
        let route_decls = drain_sorted(&mut cx.route_decls, mark_route);
        let bringers = drain_sorted(&mut cx.bringers, mark_bringers);
        let definition_only = self.definition_only(chain, anchor, outcome.unseen, start, cx);
        // WP-973: text that stays keeps the bare name. Verify can refuse the path in the
        // signature of a declaration that stays, and no unit that moves leads back from it.
        let moves = start == Start::Holder(Some(Side::M));
        let first = moves.then(|| self.first_form(terminal)).flatten();
        let template_id = classes[last].1.filter(|_| first.is_some());
        Ok(Named {
            classes,
            last,
            outcome,
            demanded,
            site,
            class,
            hold_gap,
            through,
            route_decls,
            bringers,
            head,
            definition_only,
            template_id,
            name_first: first == Some(FirstForm::Name),
        })
    }

    /// `outcome`, or the name as it is written if it would get the path of an entity that
    /// moves and only declares where it stands ([`Self::declares_outside`]).
    fn kept_where_it_declares(
        &self,
        outcome: Outcome,
        terminal: WrittenRefId,
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> Outcome {
        let to_moved = matches!(outcome.proposal, Proposal::Spell { side: Side::M, .. });
        if to_moved && self.declares_outside(terminal, cx) {
            return Outcome::of(Proposal::Keep);
        }
        outcome
    }

    /// The name of a declaration that stands outside `--from` (WP-1075). Without a qualifier
    /// it looks nothing up: it declares in the namespace where it is written. With one it
    /// finds the declaration of the namespace that it names, which does not move, so it gets
    /// no path anyway (WP-1085). Its entity can have a declaration under `--from` too if it
    /// has C language linkage ([dcl.link]/7), and that one moves without this text. If that
    /// one stays, the name goes on to the front end's certificate and its obligation in the
    /// overlay (WP-329).
    fn declares_outside(&self, terminal: WrittenRefId, cx: &mut WalkCx<'_, '_, '_, '_>) -> bool {
        let wr = &self.ast.written_refs;
        let r = wr.get(terminal);
        r.role == RefRole::Redecl
            && wr.declared(terminal).is_some_and(|d| {
                self.ast.language_linkage(d) == LanguageLinkage::C
                    && !cx.ns_cache.under_from(self.ast, d)
            })
    }

    /// The form that is judged first for the dependent callee `terminal`: the path for
    /// `name<...>`, the name for a plain one.
    ///
    /// WP-1038: a plain callee keeps its name until a judgment refuses it, and only then gets
    /// the path. It has one where an instance in this unit selected a function that the
    /// definition found, by Kiln's record of these (`spec/ast.md` §18.12.8). `None` where the
    /// unit has no such record: nothing is proposed, and the other units decide.
    fn first_form(&self, terminal: WrittenRefId) -> Option<FirstForm> {
        let wr = &self.ast.written_refs;
        if wr.template_id_recognition(terminal).is_some() {
            return Some(FirstForm::Path);
        }
        wr.get(terminal).held_by_mangled_type()?;
        self.spec_definition.contains(&terminal).then_some(FirstForm::Name)
    }

    /// Where the walk of a name starts that is written from `first` to the row `last`.
    fn start_of(
        &self,
        first: WrittenRefId,
        last: WrittenRefId,
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> Start {
        match self.ast.written_refs.get(first).qualifier.link() {
            QualLink::Global => Start::Global,
            QualLink::None | QualLink::Specifier | QualLink::Entry(_) => Start::Holder(
                holder::lexical_writer_of(self.ast, last, &mut self.holders.borrow_mut())
                    .map(|h| self.holder_side(h, cx)),
            ),
        }
    }

    /// What P0 would propose for a name that Kiln gives no route because a
    /// specialization can look it up again: the qualifier after `.` or `->` on an
    /// object whose class is dependent or has a dependent base (Kiln
    /// `spec/ast.md` §18.16.9). The walk reads the routes of the definition
    /// context, of every component up to the anchor. They prove nothing about a
    /// specialization, so the answer is a proposal ([`Row::definition_only`]).
    ///
    /// `None` when the name was not refused for a missing route (`unseen`) or has no
    /// anchor, when a component has no such record, or one that gives no proposal
    /// ([`definition_routes`]), and when the walk ends in no edit.
    fn definition_only(
        &self,
        chain: &[WrittenRefId],
        anchor: Option<usize>,
        unseen: Option<Cause>,
        start: Start,
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> Option<Proposal> {
        // Another cause says that Kiln could not verify the path of the first component,
        // or that two of its records disagree: nothing is tried then. No program is
        // known that has one beside these records. They exist only where Kiln stores no
        // route set, so a qualified component answers with a missing route. A name
        // without a cause is not refused, and this answer is read for refused ones only.
        let last = anchor.filter(|_| unseen == Some(Cause::RouteMissing))?;
        let chain = &chain[..=last];
        let marks = (cx.through.len(), cx.route_decls.len(), cx.bringers.len(), cx.applied.len());
        let mut components = Vec::with_capacity(chain.len());
        let mut found_set = None;
        for (i, &id) in chain.iter().enumerate() {
            let read = self
                .ast
                .written_refs
                .def_only_routes(id)
                .and_then(|set| definition_routes(set, |s| self.written_udir(s).is_some()));
            let Some(read) = read else { break };
            let (component, found) = self.read_component(id, read, cx);
            components.push(component);
            if i == last {
                found_set = Some(self.anchor_found(&found, cx));
            }
        }
        let proposal = found_set.and_then(|found| {
            let ast = self.ast;
            let from = &self.rule.from;
            let ns_cache = &mut *cx.ns_cache;
            outcome(&components, start, Some(&found), false, |v| {
                ns_cache.path_with_anon(ast, v).starts_with(from)
            })
            .ok()
        });
        // These routes are no evidence for the claim's pins or for A-applied. The order
        // sees to that: the row's own entries were drained before this walk, and each
        // later row reads from marks of its own. Cutting these off only tidies up.
        cx.through.truncate(marks.0);
        cx.route_decls.truncate(marks.1);
        cx.bringers.truncate(marks.2);
        cx.applied.truncate(marks.3);
        proposal
            .map(|o| o.proposal)
            .filter(|p| matches!(p, Proposal::Spell { .. } | Proposal::Reroot))
    }

    /// H1 (b) (design macro-viability §3.1): a name whose anchor `chain[a]`
    /// (class X) is not written where its head is, the head written in one
    /// replacement list or as file text ([`Self::file_head`]), is a head site:
    /// its anchor's class is its role's (D or N), its site the head's bytes,
    /// set in `classes`.
    fn head_of(
        &self,
        chain: &[WrittenRefId],
        a: usize,
        classes: &mut [(RowClass, Option<Site>)],
        file_cache: &mut FileCache<'_>,
    ) -> Option<(Site, Option<BodyKey>, HeadAnchor)> {
        if a == 0 || classes[a].0 != RowClass::X {
            return None;
        }
        let (site, key, h) = self
            .head_site(chain, a, file_cache)
            .map(|(site, key, h)| (site, Some(key), h))
            .or_else(|| self.file_head(chain, a, file_cache).map(|(site, h)| (site, None, h)))?;
        let class = self.class_by_role(chain[a], self.ast.written_refs.get(chain[a])).ok()?;
        matches!(class, RowClass::D | RowClass::N).then(|| {
            classes[a] = (class, Some(site));
            (site, key, h)
        })
    }

    /// H1 (b) (design macro-viability §3.1): the head site of the name
    /// `chain` whose anchor is `chain[a]`. The head (leader through
    /// `chain[a - 1]`) is consecutive tokens of one replacement list in an
    /// owned file ([`Self::body_site`] of the head's last row), and the
    /// anchor is not written there: Kiln's `origin` of its token is an
    /// argument substituted for a parameter of that definition
    /// (`Origin::Arg`) or a token a paste in it made (`Origin::Made`),
    /// following argument substitutions inward; or it is the body token
    /// left of a `##` whose right operand was empty ([`empty_paste`],
    /// WP-897). The carrier (that parameter's body token, or the paste's
    /// operands) is Kiln's `PpRecord::body_tokens`, after the head in its
    /// file. Anything else is no head site.
    fn head_site(
        &self,
        chain: &[WrittenRefId],
        a: usize,
        file_cache: &mut FileCache<'_>,
    ) -> Option<(Site, BodyKey, HeadAnchor)> {
        let wr = &self.ast.written_refs;
        let head = chain[a - 1];
        let (site, key) = self.body_site(head, wr.get(head), file_cache)?;
        let pp = self.unit.pp_record()?;
        let sm = self.unit.sm();
        let mut at = wr.get(chain[a]).range.lo;
        for _ in 0..MAX_CHAIN {
            if !at.is_macro() {
                return None;
            }
            let carrier = match pp.origin(sm, at) {
                Origin::Arg { exp, use_tok, .. } if pp.exp(exp).def == key.def => {
                    pp.body_tokens(sm, key.def, use_tok, use_tok)?
                }
                Origin::Arg { from, .. } if from != at => {
                    at = from;
                    continue;
                }
                Origin::Made { exp: Some(exp), body: Some((first, last)), .. }
                    if pp.exp(exp).def == key.def =>
                {
                    pp.body_tokens(sm, key.def, first, last)?
                }
                Origin::Body { exp, tok } if pp.exp(exp).def == key.def => {
                    let (first, last) = empty_paste(pp.paste_chain(key.def, tok)?, tok)?;
                    pp.body_tokens(sm, key.def, first, last)?
                }
                _ => return None,
            };
            let (file, _, hi) = site;
            return (carrier.file == file && carrier.lo >= hi).then_some((
                site,
                key,
                HeadAnchor { head, carrier_hi: Some(carrier.hi) },
            ));
        }
        None
    }

    /// WP-1034 (`spec/landed/migrate/WP-1034.md`): the head of the name `chain`
    /// whose anchor is `chain[a]`, when the head (leader through
    /// `chain[a - 1]`) is plain file text of an owned file and a macro invoked
    /// after the `::` that follows it spells the anchor. Each place is Kiln's:
    /// the head's range, the outermost invocation that gives the anchor's first
    /// token, and the two tokens its lexer finds before that invocation, the
    /// `::` and the head's last one. A `::` that a macro gives, a `template`
    /// between them, or an invocation in another file makes no such site.
    fn file_head(
        &self,
        chain: &[WrittenRefId],
        a: usize,
        file_cache: &mut FileCache<'_>,
    ) -> Option<(Site, HeadAnchor)> {
        let wr = &self.ast.written_refs;
        let (head, anchor) = (chain[a - 1], wr.get(chain[a]).range.lo);
        if !anchor.is_macro() {
            return None;
        }
        let r = wr.get(head);
        let site =
            self.editable_span(Span::new(wr.qualified_lo(head), r.range.hi), r, file_cache)?;
        let colons = self.tokens.token_before(self.unit.sm().expansion_loc(anchor))?;
        if self.tokens.kind_of(colons.lo) != Some(TokKind::Punct(Punct::ColonColon)) {
            return None;
        }
        let last = self.tokens.token_before(colons.lo)?;
        (last.hi == r.range.hi).then_some((site, HeadAnchor { head, carrier_hi: None }))
    }

    /// The routes of one walked component as events, and the found declaration
    /// of each route read (design 253r2 §2.2, §2.3): [`Self::routes_of`] reads
    /// the routes from the one Kiln record that says it is whole; each route's
    /// steps and found declaration become events ([`Self::route_events`]). An
    /// anchor (`anchor`) reads its selected routes, or every route when none is
    /// selected; a step reads every route. A record that does not show the
    /// route is one `Unseen` event with its cause.
    fn component(
        &self,
        id: WrittenRefId,
        anchor: bool,
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> (Component, Vec<DeclId>) {
        match self.routes_of(id, anchor) {
            Ok(read) => self.read_component(id, read, cx),
            Err(cause) => (vec![vec![Event::Unseen(cause)]], Vec::new()),
        }
    }

    /// [`Self::component`] from the routes read for it.
    fn read_component(
        &self,
        id: WrittenRefId,
        read: Read,
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> (Component, Vec<DeclId>) {
        let unqualified = matches!(self.ast.written_refs.get(id).qualifier.link(), QualLink::None);
        let (read_routes, exposure, selected) = match read {
            // Class lookup has no namespace placement needs. The written names
            // in the type-valued qualifier have their own P0 outcomes.
            Read::Member(found) => return (vec![Vec::new()], found),
            Read::Namespace { routes, exposure, selected } => (routes, exposure, selected),
        };
        let step = is_step(self.ast, self.found(id, self.ast.written_refs.get(id)).as_deref());
        let mut routes = Vec::with_capacity(read_routes.len());
        let mut found = Vec::with_capacity(read_routes.len());
        for (f, steps, bringers) in read_routes {
            let exposed = if step { exposure } else { None };
            let events = self.route_events(f, &steps, unqualified, exposed, cx);
            routes.push(match bringers {
                Some(bringers) => self.adl_route(&bringers, &events, selected, cx),
                None => events,
            });
            found.push(f);
        }
        // WP-300 with U1: a step whose routes all found one namespace (Kiln's route
        // records, canonically) marks its `NsStep`s so ([`walk`]).
        if step && found.len() > 1 {
            let first = self.ast.entity_key(found[0]);
            if found.iter().all(|&f| self.ast.entity_key(f) == first) {
                for e in routes.iter_mut().flatten() {
                    if let Event::NsStep { one, .. } = e {
                        *one = true;
                    }
                }
            }
        }
        (routes, found)
    }

    /// The routes of a component as Kiln records them (design 253r2 §2.3, one
    /// reader): a route set (`Complete`: each route's found declaration and
    /// `qual_steps`, `Ordinary` and `Qualified` alike; at an anchor the selected
    /// routes only, when any is selected); else, for an unqualified lookup, the
    /// first-path record of each found declaration (the row's, or each candidate
    /// of a dependent row's definition set), cross-checked by guards G1 and G2.
    /// A route set Kiln marks incomplete or ambiguous, a namespace lookup that
    /// found something with no set, a specifier whose anchor is not local, a
    /// first path Kiln fails closed, or two records that disagree is `Err` with
    /// its cause. A complete set with no route reads the found declarations
    /// [`Self::found`] gives as a set with none (its fallback sources).
    fn routes_of(&self, id: WrittenRefId, anchor: bool) -> Result<Read, Cause> {
        let ast = self.ast;
        let wr = &ast.written_refs;
        let r = wr.get(id);
        let state = wr.route_state(id);
        if let Some(cause) = route_set_unseen(
            state == RouteState::Incomplete,
            wr.route_flags(id) & ROUTES_AMBIGUOUS != 0,
        ) {
            return Err(cause);
        }
        // The routes name what the lookup found; Kiln says here that more can be.
        if matches!(self.adl_for_move(id), Some(Err(_))) {
            return Err(Cause::RouteIncomplete);
        }
        let set = wr.routes(id);
        if state == RouteState::Complete && !set.is_empty() {
            // A using-declarator introduces every declaration its lookup found
            // ([namespace.udecl]/1), so its row reads every route: Kiln marks
            // one route selected there today (ledger row 107,
            // `docs/requests/kiln-workarounds.md`; deleted when Kiln WP-4236 is
            // on the pin; `rq_shadow_split_declarator_overload_bound_by_call_not_keep`).
            let selected: Vec<&Route> = if anchor && r.role != RefRole::UsingDecl {
                set.iter().filter(|rt| wr.route_selected(id, rt)).collect()
            } else {
                Vec::new()
            };
            let any_selected = !selected.is_empty();
            let read = if any_selected { selected } else { set.iter().collect() };
            if set.iter().all(|rt| matches!(rt.kind, RouteKind::Member { .. })) {
                return Ok(Read::Member(read.into_iter().map(|rt| rt.found).collect()));
            }
            let paths = set.iter().any(|rt| {
                matches!(rt.kind, RouteKind::Qualified { .. })
                    && ast.qual_steps(rt).iter().any(|&s| self.written_udir(s).is_some())
            });
            return Ok(Read::Namespace {
                routes: read
                    .into_iter()
                    .map(|rt| (rt.found, ast.qual_steps(rt).to_vec(), self.adl_bringers(id, rt)))
                    .collect(),
                exposure: exposure(false, paths),
                selected: any_selected,
            });
        }
        // Kiln's spec/ast.md §18.7.2 records an unqualified mem-initializer's
        // base or delegating class as an injected class name found in class scope,
        // and §18.2 (Kiln WP-5069) any other name that class-scope lookup finds as a
        // base's injected-class-name: a friend, a class-key friend, a
        // using-declaration's qualifier, a type, or the template name of a
        // template-id ([temp.local]/1). Each is a class-scope find, written as is.
        if r.how == RefLookup::Injected
            && matches!(r.qualifier.link(), QualLink::None)
            && let Some(found) = r.found.or(r.entity)
        {
            return Ok(Read::Member(vec![found]));
        }
        let lookup = match r.qualifier.link() {
            QualLink::None => Lookup::Unqualified,
            QualLink::Global | QualLink::Entry(_) => Lookup::Namespace,
            QualLink::Specifier => Lookup::Specifier,
        };
        let found = self.found(id, r).unwrap_or_default();
        let local = found.iter().any(|&d| is_local(ast, d));
        if let Some(cause) = not_in_scope_unseen(lookup, !found.is_empty(), local) {
            return Err(cause);
        }
        if lookup != Lookup::Unqualified {
            return Ok(Read::Namespace {
                routes: found.into_iter().map(|f| (f, Vec::new(), None)).collect(),
                exposure: None,
                selected: false,
            });
        }
        // Kiln gives a definition set to a dependent row only (§18.12), and keeps
        // its candidates' first paths by canonical declaration (§18.16.4).
        let candidates = match wr.whole_definition_set(id) {
            Some(Ok(set)) => !set.decls.is_empty(),
            Some(Err(_)) => return Err(Cause::RouteIncomplete),
            None => false,
        };
        let mut routes = Vec::with_capacity(found.len());
        for f in found {
            let (status, path, link) = if candidates {
                let key = ast.first(ast.strip_shadow(f));
                (
                    wr.pattern_udir_path_status(id, key),
                    wr.pattern_udir_path(id, key),
                    wr.pattern_udir(id, key),
                )
            } else {
                (ast.udir_path_status(id), ast.udir_path(id), wr.using_directive(id))
            };
            let path = match status {
                RefUdirPath::FailClosed => FirstPath::FailClosed,
                RefUdirPath::Absent => FirstPath::Absent,
                RefUdirPath::Complete(_) => FirstPath::Complete(path),
            };
            let link = link.filter(|&d| !is_unnamed_namespace_directive(ast, d));
            let steps = first_path_steps(path, link)?;
            routes.push((f, steps.into_iter().map(QualStep::Udir).collect(), None));
        }
        Ok(Read::Namespace { routes, exposure: exposure(true, false), selected: false })
    }

    /// The directive of a written using-directive step. Inline and unnamed
    /// namespace steps are transparent. An anonymous record has a placement
    /// but contributes no using-directive.
    fn written_udir(&self, step: QualStep) -> Option<DeclId> {
        match step {
            QualStep::Udir(d) if !is_unnamed_namespace_directive(self.ast, d) => Some(d),
            QualStep::Udir(_) | QualStep::Inline(_) | QualStep::AnonRecord(_) => None,
        }
    }

    /// One route's events (design 253r2 §2.2, 253r3 §3–§5): `Exposed` first when
    /// the component is an exposed step (`exposed`) and `f` is a non-root
    /// namespace under the root or any namespace alias (§2.4, 253r3 §2.2 row 2);
    /// then each written directive step `Udir(d)`: `need(π(d))`, `Shift` when the
    /// lookup is `unqualified`, π(`d`) is `M` and `d` denotes `S` (C4), and the
    /// view `denotes(d)` (wherever its target lies). An anonymous record step
    /// requires the record's placement and preserves the namespace view. Then
    /// the found declaration:
    /// the root (`Root`), a namespace outside it (`Enter(Out)`), another
    /// namespace (nothing), an alias (`need(π)`, then `denotes`), a using-shadow
    /// (`need(π)`, then `carried`, else `shadow_dead`), anything else
    /// (`need(θ)`).
    fn route_events(
        &self,
        f: DeclId,
        steps: &[QualStep],
        unqualified: bool,
        exposed: Option<Cause>,
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> Vec<Event> {
        let ast = self.ast;
        let mut route = Vec::new();
        if let Some(cause) = exposed
            && self.exposed_found(f, cx)
        {
            route.push(Event::Exposed(cause));
        }
        cx.route_decls.push(f);
        for &s in steps {
            if let QualStep::AnonRecord(d) = s {
                let placement = self.need_found(d, cx);
                route.push(placement);
                if matches!(placement, Event::Unseen(_)) {
                    return route;
                }
                continue;
            }
            let Some(d) = self.written_udir(s) else { continue };
            cx.route_decls.push(d);
            let side = match self.need_placed(d, cx) {
                Event::Need(side) => side,
                other => {
                    route.push(other);
                    return route;
                }
            };
            route.push(Event::Udir(side));
            match self.denotes(d, cx) {
                // U1 (WP-305): the image retargets the directive or pairs it. Its
                // written target denotes the stayers' view (`S`); any other view
                // means its name follows another directive's image, and it is
                // walked as written.
                Ok(t) if t.side() == Side::S && self.udirs.contains_key(&d) => {
                    cx.applied.push(d);
                    match self.udirs[&d] {
                        DirectiveAfter::Pair | DirectiveAfter::PairGuarded => {
                            route.push(Event::EnterPair {
                                home: (unqualified && side != Side::Out).then_some(side),
                            });
                        }
                        DirectiveAfter::Retarget => {
                            // C4 mirrored: a directive placed `S` whose image nominates
                            // `M` makes its names appear in another namespace.
                            if unqualified && side == Side::S {
                                route.push(Event::Shift);
                            }
                            route.push(Event::Enter(View::after_image()));
                        }
                        DirectiveAfter::Keep | DirectiveAfter::RefuseVisibility => {
                            route.push(Event::Enter(t));
                        }
                    }
                }
                Ok(t) => {
                    // Mirrored for a turned alias only: the names found through a directive that
                    // was itself respelled to the movers' view stay as written.
                    let shifts = match (side, t.side()) {
                        (Side::M, Side::S) => true,
                        (Side::S, Side::M) => self.through_turned_alias(d, cx),
                        _ => false,
                    };
                    if unqualified && shifts {
                        route.push(Event::Shift);
                    }
                    route.push(Event::Enter(t));
                }
                Err(cause) => {
                    route.push(Event::Unseen(cause));
                    return route;
                }
            }
        }
        match ast.decls.get(f).kind() {
            DeclKind::Namespace => {
                let path = cx.ns_cache.path_with_anon(ast, f);
                if path == self.rule.from {
                    route.push(Event::Root);
                } else if !path.starts_with(&self.rule.from) {
                    route.push(Event::Enter(View::outside_namespace()));
                } else if !self.udirs.is_empty() {
                    let (s, m) = self.presence(&path, cx);
                    route.push(Event::NsStep { s, m, one: false });
                }
            }
            DeclKind::NamespaceAlias => {
                route.push(self.need_placed(f, cx));
                route.push(match self.denotes(f, cx) {
                    Ok(view) => Event::Enter(view),
                    Err(cause) => Event::Unseen(cause),
                });
            }
            DeclKind::UsingShadow | DeclKind::ConstructorUsingShadow => {
                route.push(self.need_placed(f, cx));
                let u = ast.shadow_using(f);
                if let Some(u) = u {
                    cx.route_decls.push(u);
                }
                if self.carried(f, cx) {
                    // A-applied (253r3 §4): this name trusts `u`'s declarator claim.
                    if let Some(u) = u {
                        cx.through.push(u);
                    }
                } else {
                    route.push(Event::Unseen(Cause::ShadowDead));
                }
            }
            _ => route.push(self.need_found(f, cx)),
        }
        route
    }

    /// An argument-dependent route (Kiln's `AdlNamespace { ns }`, WP-398): its
    /// lookup is made in `ns` as each entity that brings `ns` to the call places
    /// it ([basic.lookup.argdep]/2), never from the call's holder. For each
    /// bringer the route enters the view of θ of the bringer's namespace-scope
    /// carrier (its unit, [`namespace_scope_unit_by`]; no θ: `unseen`, `placement`)
    /// and runs the found declaration's events `found` there; the route holds
    /// when every bringer does. On a `selected` route a bringer's view is an
    /// [`Event::Bring`], so a death there is [`Death::Brought`] and does not
    /// kill an anchor another route holds (WP-264); on a route of a row that
    /// selected nothing it is an `Enter`. This is the lookup hold's `adl_ns`
    /// route read for one written name (`spec/migrate.md` kind 7).
    fn adl_route(
        &self,
        bringers: &[DeclId],
        found: &[Event],
        selected: bool,
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> Vec<Event> {
        let mut route = Vec::with_capacity(bringers.len() * (found.len() + 1));
        for &b in bringers {
            let b =
                namespace_scope_unit_by(self.ast, &|d| slip_digest::query::entity(self.ast, d), b);
            cx.route_decls.push(b);
            cx.bringers.push(b);
            match self.need_found(b, cx) {
                Event::Need(side) => {
                    let view = View::brought(side);
                    route.push(if selected { Event::Bring(view) } else { Event::Enter(view) });
                }
                other => {
                    route.push(other);
                    return route;
                }
            }
            route.extend(found.iter().copied());
        }
        route
    }

    /// `need(π(d))` for an alias, a written directive or a using-shadow on the
    /// route (none is redeclared outside its namespace), or `unseen`
    /// (`placement`) when π and the namespace holding `d` part (design 253r2
    /// §2.2): π `Out` with the holding namespace under the root, or π `S`/`M`
    /// with it outside.
    fn need_placed(&self, d: DeclId, cx: &mut WalkCx<'_, '_, '_, '_>) -> Event {
        let side = self.placed_side(d, cx);
        self.need_checked(d, Some(side), cx)
    }

    /// A block using-directive starts on the side of its recorded function.
    /// That function can have a definition outside its namespace.
    fn placed_side(&self, d: DeclId, cx: &mut WalkCx<'_, '_, '_, '_>) -> Side {
        if let Some((holder, _)) = self.ast.using_directive_scopes(d)
            && self.ast.decls.get(holder).kind().is_function()
        {
            return self.holder_side(holder, cx);
        }
        cx.world.side(d)
    }

    /// A block using-directive: Kiln records a function as its scope.
    fn block_directive(&self, d: DeclId) -> bool {
        self.ast
            .using_directive_scopes(d)
            .is_some_and(|(holder, _)| self.ast.decls.get(holder).kind().is_function())
    }

    /// U1 (WP-305): whether the image declares the namespace `path` (under the
    /// root, not the root) on `S` and on `M` in this unit: some opening of it placed
    /// on that side (π of the opening). Built once per unit.
    /// The side a written name's walk starts on from its holder `h`: π of `h`,
    /// except where `h` sits in a declaration written at namespace scope outside
    /// its semantic context (an out-of-line member, `T C::x = ...;` or
    /// `int C<int>::f() {...}` at file scope). Lookup there continues in the
    /// semantic context's scopes, so the walk starts on θ of that declaration
    /// (the side its entity is found on), not on the lexical `Out` of the
    /// translation unit (WP-305, conv-plan-2 F2). A lambda in such a declaration
    /// is written in its text ([`World::text_ctx`]), whatever scope the closure
    /// type belongs to (WP-569).
    fn holder_side(&self, h: DeclId, cx: &mut WalkCx<'_, '_, '_, '_>) -> Side {
        let side = cx.world.side(h);
        if side != Side::Out {
            return side;
        }
        let ast = self.ast;
        let mut x = h;
        for _ in 0..MAX_CHAIN {
            let mut l = cx.world.text_ctx(x);
            while let Some(c) = l.filter(|&c| ast.is_transparent(c)) {
                l = ast.decls.lexical_ctx(c);
            }
            let Some(l) = l else { return side };
            if matches!(ast.decls.get(l).kind(), DeclKind::Namespace | DeclKind::TranslationUnit) {
                if ast.decls.get(x).ctx() == ast.decls.lexical_ctx(x) {
                    return side;
                }
                return cx.world.found_side(x).unwrap_or(side);
            }
            x = l;
        }
        side
    }

    fn presence(&self, path: &[Vec<u8>], cx: &mut WalkCx<'_, '_, '_, '_>) -> (bool, bool) {
        if cx.presence.is_none() {
            let ast = self.ast;
            let mut map: HashMap<Vec<Vec<u8>>, (bool, bool)> = HashMap::new();
            for d in ast.decls.ids() {
                if ast.decls.get(d).kind() != DeclKind::Namespace {
                    continue;
                }
                let p = cx.ns_cache.path_with_anon(ast, d);
                // The root too: a directive of the fallback set may nominate it
                // ([`Self::fallen_without_stayers`]).
                if !p.starts_with(&self.rule.from) {
                    continue;
                }
                // WP-300: an opening a wrap splits is declared on both sides. A root
                // opening's own wraps reopen it on `S` (WP-361).
                let (s, m) = if p.len() == self.rule.from.len() {
                    cx.world.root_opening_sides(d).unwrap_or_else(|| cx.world.opening_sides(d))
                } else {
                    cx.world.opening_sides(d)
                };
                let e = map.entry(p).or_default();
                e.0 |= s;
                e.1 |= m;
            }
            add_pair_presence(&mut map, &self.rule.from, &self.pair_paths);
            cx.presence = Some(map);
        }
        cx.presence.as_ref().and_then(|m| m.get(path).copied()).unwrap_or((false, false))
    }

    /// `need(θ(f))` for a found declaration (design 253r3 §5, RQ-25): its side is
    /// θ, never π of a redeclaration written outside its namespace; the
    /// placement check runs on θ, and no θ (the chain bound) is `placement`.
    fn need_found(&self, f: DeclId, cx: &mut WalkCx<'_, '_, '_, '_>) -> Event {
        let side = cx.world.found_side(f);
        self.need_checked(f, side, cx)
    }

    fn need_checked(
        &self,
        d: DeclId,
        side: Option<Side>,
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> Event {
        let under = holding_namespace(self.ast, d)
            .is_some_and(|v| cx.ns_cache.path_with_anon(self.ast, v).starts_with(&self.rule.from));
        match side {
            Some(side) if placement_agrees(side, under) => Event::Need(side),
            Some(_) | None => Event::Unseen(Cause::Placement),
        }
    }

    /// Whether found declaration `f` makes an exposed step `Exposed` (design
    /// 253r2 §2.4 as amended by 253r3 §2.2 row 2): it is a non-root namespace
    /// under the root (its own path), or it is a namespace alias, whatever it
    /// denotes. No rule reads an alias's resolved target (RQ-23).
    fn exposed_found(&self, f: DeclId, cx: &mut WalkCx<'_, '_, '_, '_>) -> bool {
        let ast = self.ast;
        let kind = match ast.decls.get(f).kind() {
            DeclKind::Namespace => {
                let path = cx.ns_cache.path_with_anon(ast, f);
                if path == self.rule.from {
                    FoundKind::RootNamespace
                } else if path.starts_with(&self.rule.from) {
                    FoundKind::InnerNamespace
                } else {
                    FoundKind::OutsideNamespace
                }
            }
            DeclKind::NamespaceAlias => FoundKind::Alias,
            _ => FoundKind::Other,
        };
        exposes(kind)
    }

    /// `denotes(d)` for every namespace alias and written using-directive `d`,
    /// wherever its target lies (design 253r2 §3, 253r3 §3): the view the walk
    /// of `d`'s own target name, as written, ends in, `W(T, S)` started at `Out`
    /// when `T` follows `::`, else at π(`d`). Only a target that is alive as
    /// written is read: a dead target walk, no rows, a cycle, or a terminal row
    /// whose found declarations are not all namespaces or aliases is
    /// `alias_dead`; an unseen target walk passes its own cause. There is no
    /// "passes through the root" arm and no "outside the root" arm: the walk
    /// decides both. Always with `root_side = S`. Memoised. The only maker of a
    /// walked [`View`] (RQ-23, I-1).
    fn denotes(&self, d: DeclId, cx: &mut WalkCx<'_, '_, '_, '_>) -> Result<View, Cause> {
        if let Some(&memo) = cx.denotes.get(&d) {
            return memo;
        }
        // A cycle reads the mark: dead.
        cx.denotes.insert(d, Err(Cause::AliasDead));
        let answer = self.denotes_walk(d, cx).map(View::walked);
        cx.denotes.insert(d, answer);
        answer
    }

    fn denotes_walk(&self, d: DeclId, cx: &mut WalkCx<'_, '_, '_, '_>) -> Result<Side, Cause> {
        let ast = self.ast;
        // WP-351: a rooted directive's target is `::<from>::<rest>` in the image: it
        // denotes the stayers' part of its nominee, through no directive.
        if self.rooted.contains(&d) {
            return self.rooted_view(d, cx).map(|_| Side::S).ok_or(Cause::AliasDead);
        }
        let wr = &ast.written_refs;
        let &terminal = self.targets.get(&d).ok_or(Cause::AliasDead)?;
        if !is_step(ast, self.found(terminal, wr.get(terminal)).as_deref()) {
            return Err(Cause::AliasDead);
        }
        let chain = self.chain_of(terminal).map_err(|_| Cause::AliasDead)?;
        let start = match wr.get(chain[0]).qualifier.link() {
            QualLink::Global => Start::Global,
            QualLink::None | QualLink::Specifier | QualLink::Entry(_) => {
                Start::Holder(Some(self.placed_side(d, cx)))
            }
        };
        let mut components = Vec::with_capacity(chain.len());
        let mut found = Vec::with_capacity(chain.len());
        let mark_applied = cx.applied.len();
        for &id in &chain {
            let (c, f) = self.component(id, false, cx);
            components.push(c);
            found.push(f);
        }
        // The target's own walk is its name's (U1 demotion reads that name's share).
        let via: Vec<DeclId> = cx.applied.drain(mark_applied..).collect();
        let walked = denoted(walk(&components, start, Side::S, false));
        if let Some(alias) = self.aliases.get(&d) {
            // U3: the image's target names the movers' view, as written where its
            // own walk already ends there (relative in moved text, or through
            // another such alias), else respelled whole.
            if walked != Ok(Side::M) {
                cx.respell.insert(d, Ok((Side::M, alias.view)));
                cx.turned.insert(d);
            } else if self.through_turned_alias(d, cx) {
                cx.turned.insert(d);
            }
            return Ok(Side::M);
        }
        if !via.is_empty()
            && matches!(walked, Err(_) | Ok(Side::S))
            && let Some(view) = self.kept_rooted_view(d, cx)
        {
            cx.kept_rooted.insert(d, via);
            cx.respell.insert(d, Ok((Side::S, view)));
            return Ok(Side::S);
        }
        // An alias that is not in `aliases` keeps its text, at any scope, as a block
        // directive does: both take their target from the namespace it names. One that
        // names two namespaces in two readers keeps its text whatever it finds.
        let alias =
            ast.decls.get(d).kind() == DeclKind::NamespaceAlias && !self.fallback.contains(&d);
        let kept = alias || (self.block_directive(d) && !self.udirs.contains_key(&d));
        let side = walked?;
        if kept && let Some(respell) = self.nominee_respell(&components, &found, (start, alias), cx)
        {
            cx.respell.insert(d, respell);
            return respell.map(|(side, _)| side);
        }
        Ok(side)
    }

    /// WP-361: a directive the image keeps (U1's `keep`, or any block directive)
    /// whose target as written is found through one of the after-image's
    /// directives and so follows that directive's image: e.g.
    /// `using namespace yaml;` after `using namespace legacy;`, where the pair
    /// `using namespace ::acme;` would make `yaml` find both `legacy::yaml` and an
    /// opening of `acme::yaml`. When that walk finds no one namespace, or finds the
    /// stayers' view, its target is written from the global namespace toward its
    /// nominee ([`Self::rooted_view`]: Kiln's terminal row of the target, declared
    /// on `S` in the image), so it nominates what it did, walks through no
    /// directive, and the pair is kept. `None` when it cannot be: the pair is
    /// demoted, as before.
    ///
    /// A header's directive too, in every includer that can write it so: its
    /// includers agree on the text unless one binds it otherwise (a namespace
    /// outside the rule's, another namespace inside it, or a pair withheld for a
    /// declarator). Then one includer's respelling is contested by
    /// another's `keep`, or one's pair by another's demotion; no pin cures that,
    /// since the conflict is over what the text nominates in the other includer,
    /// not over which units move. The contest adds the directive to the plan's
    /// fallback set (`fallback`), and from the next round every includer keeps it
    /// as written and demotes the pair: verify reports the dropped nomination.
    fn kept_rooted_view(&self, d: DeclId, cx: &mut WalkCx<'_, '_, '_, '_>) -> Option<DeclId> {
        if self.ast.decls.get(d).kind() != DeclKind::UsingDirective
            || self.udirs.contains_key(&d)
            || self.fallback.contains(&d)
        {
            return None;
        }
        self.rooted_view(d, cx)
    }

    /// A block using-directive (namespace-scope ones are U1's), or a namespace alias at
    /// any scope that U3 does not turn (`alias`, WP-1036), whose target, as written,
    /// no longer finds its nominee (WP-343): some namespace under the root, not the
    /// root, that a component of the target found (Kiln's route records) is not
    /// declared in the image on the side the walk is on there (its openings'
    /// placement), so the target's lookup changes; e.g.
    /// `using namespace sys::fs;` in the body of a function that moves, where
    /// `sys` would find the moved part of `sys` first. `None` when every step is
    /// declared on its side. Else the nominee (the one namespace the last
    /// component found) is written directly toward the one side that declares
    /// it in the image: its side, and its holding namespace or, for an alias, the
    /// nominee itself; a nominee declared on both sides (each directive would
    /// nominate one part), on neither, or not one namespace under the root cannot be
    /// written exactly: `alias_dead`.
    fn nominee_respell(
        &self,
        components: &[Component],
        found: &[Vec<DeclId>],
        (start, alias): (Start, bool),
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> Option<Result<(Side, DeclId), Cause>> {
        let ast = self.ast;
        let mut lost = false;
        for (i, found) in found.iter().enumerate() {
            let Ok(Walk::Alive { cur: Some(side @ (Side::S | Side::M)), .. }) =
                walk(&components[..=i], start, Side::S, false)
            else {
                continue;
            };
            for &f in found {
                let Some(path) = self.under_root_namespace(f, cx) else { continue };
                let (s, m) = self.presence(&path, cx);
                lost |= if side == Side::S { !s } else { !m };
            }
        }
        if !lost {
            return None;
        }
        let nominee = found.last().and_then(|f| {
            let first = ast.first(*f.first()?);
            f.iter().all(|&g| ast.first(g) == first).then_some(first)
        });
        let written = nominee.and_then(|n| {
            let path = self.under_root_namespace(n, cx)?;
            let side = match self.presence(&path, cx) {
                (true, false) => Side::S,
                (false, true) => Side::M,
                (true, true) | (false, false) => return None,
            };
            // The path that an alias's target is written with ends at the view.
            if alias {
                return Some((side, ast.primary_context(n)));
            }
            let parent = ast.enclosing_namespace(ast.decls.get(n).ctx()?);
            (ast.decls.get(parent).kind() == DeclKind::Namespace).then_some((side, parent))
        });
        Some(written.ok_or(Cause::AliasDead))
    }

    /// The path of `f` when it is a namespace under the root, not the root.
    fn under_root_namespace(
        &self,
        f: DeclId,
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> Option<Vec<Vec<u8>>> {
        if self.ast.decls.get(f).kind() != DeclKind::Namespace {
            return None;
        }
        let path = cx.ns_cache.path_with_anon(self.ast, f);
        (path.len() > self.rule.from.len() && path.starts_with(&self.rule.from)).then_some(path)
    }

    /// Whether the image writes the name whose outcome row is `id`: it has a
    /// claim site and P0 spells it. WP-373: a declarative name written in a
    /// replacement list is never written (its landing is refused
    /// `declarative`), so a directive's target there keeps the directive as
    /// written, as when the name was class X.
    fn written(
        &self,
        site: Option<Site>,
        proposal: Proposal,
        class: RowClass,
        id: WrittenRefId,
        file_cache: &mut FileCache<'_>,
    ) -> bool {
        site.is_some()
            && matches!(proposal, Proposal::Spell { .. })
            && !(class == RowClass::D
                && self.body_site(id, self.ast.written_refs.get(id), file_cache).is_some())
    }

    /// U1 (WP-305): a name with no anchor (a directive's or alias's target) whose walk
    /// (`walked`) the after-image directives it went through (`applied`) leave
    /// ambiguous or undeclared demotes them. WP-351: a rooted directive's target
    /// walks through no directive in the image, so it demotes none; the directive
    /// itself is kept as written when its target is not `written` from the global
    /// namespace here (no view, or no site to write it at).
    fn demote_after_walk(
        &self,
        anchor: Option<usize>,
        terminal: WrittenRefId,
        walked: Proposal,
        applied: Vec<DeclId>,
        written: bool,
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) {
        if let Some(d) = self.rooted_target(anchor, terminal) {
            if !written {
                cx.demote.insert(d);
            }
        } else if anchor.is_none() && !matches!(walked, Proposal::Keep | Proposal::Prefix) {
            // WP-361: a kept directive's target written from the global namespace
            // walks through none of them.
            if written && self.kept_rooted_target(terminal, cx) {
                return;
            }
            cx.demote.extend(applied);
        }
    }

    /// WP-361: a using-directive's target kept as written (`terminal`, editable at
    /// `at`) that nominates a namespace outside the rule's
    /// ([`RowsOut::foreign_targets`]).
    fn note_foreign_target(
        &self,
        terminal: WrittenRefId,
        at: Option<Site>,
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) {
        let tr = self.ast.written_refs.get(terminal);
        if tr.role == RefRole::UsingDirective
            && let Some(at) = at
            && let Some(nominee) = tr.found.or(tr.entity)
            && !cx.ns_cache.path_with_anon(self.ast, nominee).starts_with(&self.rule.from)
        {
            cx.foreign_targets.push((terminal, at));
        }
    }

    /// WP-361: `terminal` is the target of a kept directive written from the global
    /// namespace ([`Self::kept_rooted_view`]).
    fn kept_rooted_target(&self, terminal: WrittenRefId, cx: &WalkCx<'_, '_, '_, '_>) -> bool {
        holder::using_directive_of(self.ast, terminal).is_some_and(|d| {
            self.targets.get(&d) == Some(&terminal) && cx.kept_rooted.contains_key(&d)
        })
    }

    /// WP-351: the rooted directive whose target name ends at `terminal` (Kiln's
    /// `using-directive` row the directive holds), for a name with no anchor.
    fn rooted_target(&self, anchor: Option<usize>, terminal: WrittenRefId) -> Option<DeclId> {
        if anchor.is_some() {
            return None;
        }
        let d = holder::using_directive_of(self.ast, terminal)?;
        (self.rooted.contains(&d) && self.targets.get(&d) == Some(&terminal)).then_some(d)
    }

    /// WP-351: where a rooted directive `d`'s target is written from: what Kiln's
    /// terminal row of the target found (first declaration) is a namespace, not an
    /// alias, under the root and not the root, that the image declares on `S` in
    /// this unit (its openings' placement), and the namespace holding it is the view
    /// the target is spelled toward (`::legacy::sys` for the nominee `legacy::sys`).
    /// `None` otherwise, which keeps the directive as written (this is the only
    /// check that a rooted target names a namespace).
    fn rooted_view(&self, d: DeclId, cx: &mut WalkCx<'_, '_, '_, '_>) -> Option<DeclId> {
        let ast = self.ast;
        let r = ast.written_refs.get(*self.targets.get(&d)?);
        let n = ast.first(r.found.or(r.entity)?);
        let path = self.under_root_namespace(n, cx)?;
        if !self.presence(&path, cx).0 {
            return None;
        }
        let parent = ast.enclosing_namespace(ast.decls.get(n).ctx()?);
        (ast.decls.get(parent).kind() == DeclKind::Namespace).then_some(parent)
    }

    /// [`Self::nominee_respell`]'s answer, as P0's outcome, for a name with no
    /// anchor that is a written using-directive's target (Kiln's
    /// `using-directive` row the directive holds), or a namespace alias's target
    /// (U3's at the movers' view, or `nominee_respell`'s): `spell` toward the nominee,
    /// or `unseen` with its cause.
    fn target_respell(
        &self,
        anchor: Option<usize>,
        terminal: WrittenRefId,
        applied: &[DeclId],
        cx: &mut WalkCx<'_, '_, '_, '_>,
    ) -> Option<Outcome> {
        if anchor.is_some() {
            return None;
        }
        let alias = holder::namespace_alias_of(self.ast, terminal);
        let d = alias.or_else(|| holder::using_directive_of(self.ast, terminal))?;
        if self.targets.get(&d) != Some(&terminal) {
            return None;
        }
        if self.rooted.contains(&d) {
            return Some(match self.rooted_view(d, cx) {
                Some(view) => Outcome {
                    proposal: Proposal::Spell { side: Side::S, view },
                    unseen: None,
                    died_at_directive: None,
                    past_bringer: false,
                },
                None => Outcome {
                    proposal: Proposal::Unseen,
                    unseen: Some(Cause::AliasDead),
                    died_at_directive: None,
                    past_bringer: false,
                },
            });
        }
        // A namespace-scope directive's target is written only when U1 keeps it,
        // its name was walked through an after-image directive (`applied`),
        // and that walk wrote it from the root (WP-361, `kept_rooted`: the only
        // maker of a namespace-scope directive's `respell`). Any other
        // is not walked here: `denotes` leaves its route's declarations to the
        // first name that walks through the directive.
        let block = self.block_directive(d);
        if !block && alias.is_none() && (self.udirs.contains_key(&d) || applied.is_empty()) {
            return None;
        }
        // `denotes` walks the target once and records the answer; that walk's
        // records are the directive's, not this name's share.
        let (through, route, brought) = (cx.through.len(), cx.route_decls.len(), cx.bringers.len());
        let _ = self.denotes(d, cx);
        cx.through.truncate(through);
        cx.route_decls.truncate(route);
        cx.bringers.truncate(brought);
        Some(match *cx.respell.get(&d)? {
            Ok((side, view)) => Outcome {
                proposal: Proposal::Spell { side, view },
                unseen: None,
                died_at_directive: None,
                past_bringer: false,
            },
            Err(cause) => Outcome {
                proposal: Proposal::Unseen,
                unseen: Some(cause),
                died_at_directive: None,
                past_bringer: false,
            },
        })
    }

    /// `carried(s)` for a using-shadow `s` found on a route (design 253r3 §4,
    /// RQ-24): `u` is the using-declaration or `using enum` that introduced it
    /// (Kiln `shadow_using`) and `U` the one name whose rows `u` holds with terminal
    /// role `using-decl`. True when P0's outcome for `U` keeps its entity:
    /// `keep`, or `reroot`/`spell` with a claim site (an edit Slip writes,
    /// A-applied). No such name, two, a walk of `U` in progress, no holder, or
    /// any other outcome (`split`, `view_split`, `none`, `unseen`, an edit with
    /// no site) is false. Memoised by `u`.
    fn carried(&self, s: DeclId, cx: &mut WalkCx<'_, '_, '_, '_>) -> bool {
        let Some(u) = self.ast.shadow_using(s) else { return false };
        if let Some(&memo) = cx.carried.get(&u) {
            return memo;
        }
        // A walk of `U` that reaches its own shadow reads the mark: false.
        cx.carried.insert(u, false);
        let (mark_through, mark_route, mark_bringers) =
            (cx.through.len(), cx.route_decls.len(), cx.bringers.len());
        let answer = carried_by(self.declarators.get(&u).map(Vec::as_slice), |terminal| {
            let chain = self.chain_of(terminal).ok()?;
            let named = self.name_outcome(&chain, cx).ok()?;
            Some((named.outcome.proposal, named.site.is_some()))
        });
        // The declarator's own walk is its name's, never the asking name's.
        cx.through.truncate(mark_through);
        cx.route_decls.truncate(mark_route);
        cx.bringers.truncate(mark_bringers);
        cx.carried.insert(u, answer);
        answer
    }

    /// The file and offset of the expansion location of the row's start.
    fn at(&self, r: &WrittenRef) -> Option<(FileId, u32)> {
        let sm = self.unit.sm();
        let lo = if r.range.lo.is_macro() { sm.expansion_loc(r.range.lo) } else { r.range.lo };
        sm.offset_of(lo)
    }

    fn describe(&self, r: &WrittenRef) -> String {
        let sm = self.unit.sm();
        match self.at(r) {
            Some((file, off)) => format!("{}+{off}", sm.file_name(file)),
            None => "<no file>".to_owned(),
        }
    }

    /// The row's whole written name (its qualifier included) as plain tier-0
    /// text of an owned file with an exact range, as tier-1 argument text of
    /// one ([`Self::argument_site`]), or as tier-2 replacement-list text of one
    /// ([`Self::body_site`]), or `None` (§11.3 X).
    pub(in crate::relocate) fn editable(
        &self,
        id: WrittenRefId,
        r: &WrittenRef,
        file_cache: &mut FileCache<'_>,
    ) -> Option<Site> {
        let whole = Span::new(self.ast.written_refs.qualified_lo(id), r.range.hi);
        self.editable_span(whole, r, file_cache)
            .or_else(|| self.argument_site(id, r, file_cache))
            .or_else(|| self.body_site(id, r, file_cache).map(|(site, _)| site))
    }

    /// Tier 2 (`spec/migrate.md` §11.3, §11.8; `spec/edits.md` §2.2; design
    /// macro-sites §1.4): the row's whole written name (its qualifier
    /// included) when it is consecutive tokens of one macro's replacement
    /// list in an owned file, and Kiln's body site of it. Every fact is
    /// Kiln's: the whole name's range is `PpRecord::written_range`'s
    /// `Place::Body` ([`ranges::body_range`]: both ends in one replacement
    /// list, the definition and the body tokens covered; Slip infers no
    /// contiguity), the row's range exact; and each component from the leader
    /// through the row is one token of that range at tier 2, its bytes its
    /// spelling in a clean owned file (`Sites::body_token`). An operator
    /// using-declarator terminal can span several recorded body tokens;
    /// its edit needs Kiln's exact-site certificate. A component that
    /// is a parameter (argument text), made by `#` or `##`, or written in
    /// another definition gives no `Place::Body` for the whole name (`Mixed`,
    /// `Made`): the name is class X.
    pub(in crate::relocate) fn body_site(
        &self,
        id: WrittenRefId,
        r: &WrittenRef,
        file_cache: &mut FileCache<'_>,
    ) -> Option<(Site, BodyKey)> {
        let wr = &self.ast.written_refs;
        let whole = Span::new(wr.qualified_lo(id), r.range.hi);
        if r.flags & REF_INEXACT != 0 || !whole.lo.is_macro() || !whole.hi.is_macro() {
            return None;
        }
        let body = ranges::body_range(self.unit, whole)?;
        let fr = body.range;
        if file_cache.class(fr.file) != FileClass::Owned {
            return None;
        }
        let sites = Sites::new(self.unit, file_cache.ownership);
        let mut cur = id;
        for _ in 0..MAX_CHAIN {
            let comp = wr.get(cur);
            if comp.flags & REF_INEXACT != 0 {
                return None;
            }
            let tok = if cur == id && super::spell::operator_using(self.ast, comp) {
                let terminal = ranges::body_range(self.unit, comp.range)?;
                if terminal.def != body.def
                    || terminal.toks.0 < body.toks.0
                    || terminal.toks.1 != body.toks.1
                {
                    return None;
                }
                terminal.range
            } else {
                ranges::token_range_or_why(self.unit, comp.range).ok()?
            };
            if tok.file != fr.file
                || tok.tier != Tier::MacroBody
                || tok.lo < fr.lo
                || tok.hi > fr.hi
            {
                return None;
            }
            let ident = comp
                .found
                .or(comp.entity)
                .or_else(|| found_decls(wr, cur, comp).and_then(|set| set.first().copied()))
                .and_then(|d| self.ast.decls.get(d).name().as_ident());
            if let Some(sym) = ident {
                let text = self.ast.symbols().as_str(sym).as_bytes();
                if sites.body_token(comp.range, text) != Some((tok.file, tok.lo, tok.hi)) {
                    return None;
                }
            }
            match comp.qualifier.link() {
                QualLink::Entry(q) => cur = q,
                QualLink::None | QualLink::Global | QualLink::Specifier => {
                    return Some((
                        (fr.file, fr.lo, fr.hi),
                        BodyKey { def: body.def, toks: body.toks },
                    ));
                }
            }
        }
        None
    }

    /// Tier 1 (`spec/migrate.md` §11.3; `spec/edits.md` §2.2; design
    /// macro-sites §1.3): the row's whole written name (its qualifier included)
    /// when it is argument text of one macro invocation in an owned file. Every
    /// fact is Kiln's: the whole name's range is Kiln's written range in one
    /// argument ([`Tier::MacroArgument`], `PpRecord::written_range`'s
    /// `Place::Arg`, WP-369; both ends macro locations, the row's range
    /// exact), and each component from the leader through the row is one
    /// token of that range at tier 1 ([`ranges::token_range_or_why`]), located
    /// there by `Sites::name_token` when it names an identifier — or, at the
    /// terminal of a qualified operator or literal-operator expression/redecl,
    /// its multi-token argument range starting at the `operator` keyword token
    /// (WP-766). A component written in a replacement list, made by `#` or
    /// `##`, or in another argument has no such range: the name is class X.
    pub(in crate::relocate) fn argument_site(
        &self,
        id: WrittenRefId,
        r: &WrittenRef,
        file_cache: &mut FileCache<'_>,
    ) -> Option<Site> {
        let wr = &self.ast.written_refs;
        let whole = Span::new(wr.qualified_lo(id), r.range.hi);
        if r.flags & REF_INEXACT != 0 || !whole.lo.is_macro() || !whole.hi.is_macro() {
            return None;
        }
        let fr = ranges::file_range_or_why_in(&self.tokens, whole).ok()?;
        if fr.tier != Tier::MacroArgument || file_cache.class(fr.file) != FileClass::Owned {
            return None;
        }
        let sites = Sites::new(self.unit, file_cache.ownership);
        let mut cur = id;
        for _ in 0..MAX_CHAIN {
            let c = wr.get(cur);
            if c.flags & REF_INEXACT != 0 {
                return None;
            }
            let terminal_op =
                cur == id && super::spell::qualified_operator_anchor(self.ast, cur, c);
            let t = if terminal_op {
                ranges::file_range_or_why_in(&self.tokens, c.range).ok()?
            } else {
                ranges::token_range_or_why(self.unit, c.range).ok()?
            };
            if t.file != fr.file || t.tier != Tier::MacroArgument || t.lo < fr.lo || t.hi > fr.hi {
                return None;
            }
            if terminal_op {
                let keyword_end = self.unit.token_end(c.range.lo)?;
                match sites.name_token(Span::new(c.range.lo, keyword_end), b"operator") {
                    Located::At { file, tier: tiers::T1, .. } if file == fr.file => {}
                    _ => return None,
                }
            }
            let ident = c
                .found
                .or(c.entity)
                .or_else(|| found_decls(wr, cur, c).and_then(|set| set.first().copied()))
                .and_then(|d| self.ast.decls.get(d).name().as_ident());
            if let Some(sym) = ident {
                let text = self.ast.symbols().as_str(sym).as_bytes();
                // Beyond the range: the token's bytes are its spelling (not a
                // line splice or a UCN) in a clean owned file.
                match sites.name_token(c.range, text) {
                    Located::At { file, tier: tiers::T1, .. } if file == fr.file => {}
                    _ => return None,
                }
            }
            match c.qualifier.link() {
                QualLink::Entry(q) => cur = q,
                QualLink::None | QualLink::Global | QualLink::Specifier => {
                    return Some((fr.file, fr.lo, fr.hi));
                }
            }
        }
        None
    }

    pub(super) fn editable_span(
        &self,
        span: Span,
        row: &WrittenRef,
        file_cache: &mut FileCache<'_>,
    ) -> Option<Site> {
        if row.flags & REF_INEXACT != 0 || span.lo.is_macro() || span.hi.is_macro() {
            return None;
        }
        match ranges::file_range_or_why_in(&self.tokens, span) {
            Ok(fr) if fr.tier == Tier::File && file_cache.class(fr.file) == FileClass::Owned => {
                Some((fr.file, fr.lo, fr.hi))
            }
            Ok(_) | Err(_) => None,
        }
    }

    /// The row's own class (§11.3, first match L, X, O, A, T, D, N) and, unless
    /// it is L or X, its whole written name's editable range ([`Self::editable`]),
    /// which is the name's claim site when the row is its anchor.
    fn classify(
        &self,
        id: WrittenRefId,
        r: &WrittenRef,
        file_cache: &mut FileCache<'_>,
    ) -> Result<(RowClass, Option<Site>), Unclassified> {
        let ast = self.ast;
        let wr = &ast.written_refs;
        // L: what the row found (else denotes) is bound in a local scope. A row with
        // no record of its own (a dependent row) reads its found declarations
        // (`found_decls`, the sources P0 reads): it is L when one of them is bound
        // in a local scope (WP-248 FR4, F1). Roles that only ever name a member of a
        // class, a designated member or a label are found in such a scope whether
        // or not this row resolved.
        let local = match r.found.or(r.entity) {
            Some(d) => is_local(ast, d),
            None => match found_decls(wr, id, r) {
                Some(set) => set.iter().any(|&d| is_local(ast, d)),
                None => matches!(r.role, RefRole::Member | RefRole::Designator | RefRole::Label),
            },
        };
        if local {
            return Ok((RowClass::L, None));
        }
        // X: the whole written name (qualifier included) is plain tier-0 text of
        // an owned file, with an exact range; otherwise read-only or uneditable.
        let Some(site) = self.editable(id, r, file_cache) else {
            return Ok((RowClass::X, None));
        };
        Ok((self.class_by_role(id, r)?, Some(site)))
    }

    /// O, A, T, D, N by Kiln's role and lookup kind (§11.3); no default arm
    /// (RQ-2).
    fn class_by_role(&self, id: WrittenRefId, r: &WrittenRef) -> Result<RowClass, Unclassified> {
        let ast = self.ast;
        let wr = &ast.written_refs;
        if matches!(r.role, RefRole::Operator | RefRole::UdSuffix) {
            return Ok(RowClass::O);
        }
        if is_adl(wr, id, r, &self.spec_adl) {
            return Ok(RowClass::A);
        }
        let class = match r.role {
            RefRole::Elaborated => {
                if is_friend_declarator(ast, r) {
                    RowClass::D
                } else {
                    RowClass::T
                }
            }
            RefRole::UsingDecl
            | RefRole::UsingDirective
            | RefRole::NamespaceAlias
            | RefRole::Redecl
            | RefRole::SpecTarget
            | RefRole::Base => RowClass::D,
            RefRole::Expr
            | RefRole::Member
            | RefRole::Type
            | RefRole::Template
            | RefRole::Nns
            | RefRole::MemInit
            | RefRole::Concept => RowClass::N,
            // Classed O above.
            RefRole::Operator | RefRole::UdSuffix => RowClass::O,
            // Classed L above when they found something, or found nothing.
            RefRole::Designator | RefRole::Label => {
                return Err(Unclassified { id, role: r.role, at: self.describe(r) });
            }
        };
        Ok(class)
    }

    /// Whether a name's terminal row makes the name class D (§11.3, RQ-14): a
    /// declarative role (a declarator-id, a base, a specialisation target, a
    /// using-declarator, a directive or alias target), or a friend declarator.
    fn is_d_terminal(&self, r: &WrittenRef) -> bool {
        match r.role {
            RefRole::UsingDecl
            | RefRole::UsingDirective
            | RefRole::NamespaceAlias
            | RefRole::Redecl
            | RefRole::SpecTarget
            | RefRole::Base => true,
            RefRole::Elaborated => is_friend_declarator(self.ast, r),
            RefRole::Expr
            | RefRole::Member
            | RefRole::Type
            | RefRole::Template
            | RefRole::Nns
            | RefRole::MemInit
            | RefRole::Concept
            | RefRole::Operator
            | RefRole::UdSuffix
            | RefRole::Designator
            | RefRole::Label => false,
        }
    }

    /// The found declarations of a row (§11.3): its routes' when Kiln has them
    /// complete, else the definition's found set of a dependent row, else the
    /// declaration the row records (a using-shadow counts as itself). `None` when
    /// nothing is known.
    pub(in crate::relocate) fn found(
        &self,
        id: WrittenRefId,
        r: &WrittenRef,
    ) -> Option<Vec<DeclId>> {
        found_decls(&self.ast.written_refs, id, r)
    }

    /// The rooted target of a landing (`spec/landed/migrate/WP-366.md` §3 rule 3, RQ-17):
    /// the side and the namespace view holding the anchor's found declarations,
    /// read as P0 reads its direct spelling (each one's π, and the one namespace
    /// that holds them all); `None` when they are on two sides, held by no one
    /// namespace, or not all placed.
    pub(in crate::relocate) fn found_view(
        &self,
        id: WrittenRefId,
        world: &mut World<'_>,
    ) -> Option<(Side, DeclId)> {
        let found = self.found(id, self.ast.written_refs.get(id))?;
        let mut side = None;
        for &d in &found {
            let s = world.found_side(d)?;
            if side.is_some_and(|t| t != s) {
                return None;
            }
            side = Some(s);
        }
        match spell_toward(side?, found.iter().map(|&d| holding_namespace(self.ast, d))) {
            Proposal::Spell { side, view } => Some((side, view)),
            _ => None,
        }
    }

    /// The target of the later D-1 rungs of a kept name: its [`found_view`](Self::found_view). For
    /// what is outside the root it is also the global namespace, which no namespace holds and
    /// for which P0 has no path, and it is never an unnamed namespace but the one around it,
    /// whose names include those (`spec/landed/migrate/WP-964.md`). A name declared in both can
    /// be another one with a path: the judge decides that.
    pub(in crate::relocate) fn judge_view(
        &self,
        id: WrittenRefId,
        world: &mut World<'_>,
    ) -> Option<(Side, DeclId)> {
        let ast = self.ast;
        let view = self.found_view(id, world);
        if view.is_some_and(|(side, view)| side != Side::Out || !ast.is_anonymous_namespace(view)) {
            return view;
        }
        let mut around = None;
        for d in self.found(id, ast.written_refs.get(id))? {
            if world.found_side(d) != Some(Side::Out) {
                return None;
            }
            let mut holder = ast.enclosing_namespace(d);
            while ast.is_anonymous_namespace(holder) {
                holder = ast.enclosing_namespace(ast.semantic_parent(holder)?);
            }
            if around.is_some_and(|other| other != holder) {
                return None;
            }
            around = Some(holder);
        }
        around.map(|view| (Side::Out, view))
    }

    /// Whether a written name is rooted by its spelling (§11.3, the macro-body
    /// pins of 195-Ka §4): its leader is `::`, or names a namespace whose path is
    /// a prefix of `--from` (`::…`, `legacy::…`, `outer::legacy::…`).
    pub(in crate::relocate) fn rooted(&self, id: WrittenRefId, ns_cache: &mut NsCache<'_>) -> bool {
        let ast = self.ast;
        match leader_namespace(ast, id) {
            Leader::Global => true,
            Leader::Namespace(d) => self.rule.from.starts_with(&ns_cache.path_with_anon(ast, d)),
            Leader::Other => false,
        }
    }
}

/// What the leader of a written name is: `::`, a namespace (Kiln's found
/// declaration, else its entity), or anything else.
pub(super) enum Leader {
    Global,
    Namespace(DeclId),
    Other,
}

/// The leader of the written name ending at `id` (its qualifier chain's first
/// component), as [`Leader`].
pub(super) fn leader_namespace(ast: &Ast, id: WrittenRefId) -> Leader {
    let wr = &ast.written_refs;
    let mut leader = id;
    for _ in 0..MAX_CHAIN {
        match wr.get(leader).qualifier.link() {
            QualLink::Entry(q) => leader = q,
            QualLink::Global => return Leader::Global,
            QualLink::None | QualLink::Specifier => break,
        }
    }
    let lr = wr.get(leader);
    match lr.found.or(lr.entity) {
        Some(d) if ast.decls.get(d).kind() == DeclKind::Namespace => Leader::Namespace(d),
        _ => Leader::Other,
    }
}

/// Marks the movers' side (`m`) present for each paired directive's destination
/// namespace and every prefix down to `from`, leaving stayers' presence (`s`)
/// untouched.
fn add_pair_presence(map: &mut NsPresence, from: &[Vec<u8>], pair_paths: &[Vec<Vec<u8>>]) {
    for p in pair_paths {
        if !p.starts_with(from) {
            continue;
        }
        for len in from.len()..=p.len() {
            map.entry(p[..len].to_vec()).or_default().1 = true;
        }
    }
}

/// The mutable state of one unit's walks: π and θ, namespace paths, file
/// classes, and the memos of `denotes` and `carried`.
struct WalkCx<'w, 'u, 'n, 'f> {
    world: &'w mut World<'u>,
    ns_cache: &'w mut NsCache<'n>,
    file_cache: &'w mut FileCache<'f>,
    /// `denotes` of each alias or directive asked; `Err(alias_dead)` is also the
    /// mark of a walk in progress, so a cycle is dead.
    denotes: HashMap<DeclId, Result<View, Cause>>,
    /// `carried` of each using-declaration asked; `false` is also the mark of a
    /// walk of its declarator in progress (253r3 §4).
    carried: HashMap<DeclId, bool>,
    /// The using-declarations whose shadows a walk trusted (`carried` true), in
    /// the order met; each name takes its own share ([`Named::through`]).
    through: Vec<DeclId>,
    /// The declarations on the routes walked, in the order met; each name takes
    /// its own share ([`Named::route_decls`]).
    route_decls: Vec<DeclId>,
    /// Of those, the bringers' carriers ([`Named::bringers`]).
    bringers: Vec<DeclId>,
    /// U1 (WP-305): for each namespace under the root, not the root, whether some
    /// opening of it is placed `S` and some `M` in this unit (built on first use).
    presence: Option<NsPresence>,
    /// U1: the after-image directives the routes walked used, in the order met;
    /// each name takes its own share.
    applied: Vec<DeclId>,
    /// U1: after-image directives a name with no anchor (a directive's or alias's
    /// target) could not be walked through in the image: the unit keeps them.
    demote: BTreeSet<DeclId>,
    /// WP-343: each kept directive whose target, as written, no longer finds its
    /// nominee in the image: the side and holding namespace it is written toward,
    /// or why it cannot be ([`Classifier::nominee_respell`]).
    respell: HashMap<DeclId, Result<(Side, DeclId), Cause>>,
    /// U3: the aliases at the movers' view whose text, as written, does not lead there
    /// without another alias's new target.
    turned: HashSet<DeclId>,
    /// WP-361: kept directives whose target, as written, is found through the
    /// after-image's directives: written from the global namespace toward their
    /// nominee (their `respell` is its view on `S`), each with the after-image
    /// directives it was found through.
    kept_rooted: BTreeMap<DeclId, Vec<DeclId>>,
    /// WP-361: directive targets kept as written that nominate a namespace
    /// outside the rule's ([`RowsOut::foreign_targets`]).
    foreign_targets: Vec<(WrittenRefId, Site)>,
}

/// U1: per namespace path, whether some opening is placed `S`, some `M`.
type NsPresence = HashMap<Vec<Vec<u8>>, (bool, bool)>;

/// One written name's walk and outcome ([`Classifier::name_outcome`]).
struct Named {
    /// Each row's own class and editable range.
    classes: Vec<(RowClass, Option<Site>)>,
    /// The index of the row that carries the outcome.
    last: usize,
    /// P0's outcome.
    outcome: Outcome,
    /// The sides the walk's `need`s demand.
    demanded: Vec<Side>,
    /// The name's claim site (class D or N, not a prefix).
    site: Option<Site>,
    /// The name's class.
    class: RowClass,
    /// Whether the name has a hold gap.
    hold_gap: bool,
    /// The using-declarations whose shadows the walk trusted (`carried`).
    through: Vec<DeclId>,
    /// Every declaration on the routes the walk read.
    route_decls: Vec<DeclId>,
    /// The carriers of the bringers of its argument-dependent routes (WP-398).
    bringers: Vec<DeclId>,
    /// A head site (H1 (b)): its range, Kiln's body site of the head, and the
    /// head.
    head: Option<(Site, Option<BodyKey>, HeadAnchor)>,
    /// [`Row::definition_only`].
    definition_only: Option<Proposal>,
    /// [`Row::template_id`].
    template_id: Option<Site>,
    /// [`Row::name_first`].
    name_first: bool,
}

impl Named {
    /// A name whose anchor is its leader, a member of its qualifier's
    /// operand's scope (`T::type` with `T` dependent): kept, class L, no
    /// site.
    fn member_scope(classes: Vec<(RowClass, Option<Site>)>, last: usize) -> Named {
        Named {
            classes,
            last,
            outcome: Outcome::of(Proposal::Keep),
            demanded: Vec::new(),
            site: None,
            class: RowClass::L,
            hold_gap: false,
            through: Vec::new(),
            route_decls: Vec::new(),
            bringers: Vec::new(),
            head: None,
            definition_only: None,
            template_id: None,
            name_first: false,
        }
    }
}

/// Each namespace alias's and written using-directive's target name (design
/// 253r §2.1, 253r2 §3): the terminal row of role `ns-alias` held by the alias,
/// or of role `using-directive` held by the directive (`enclosing == d`, Kiln
/// §18.3).
fn targets(ast: &Ast) -> HashMap<DeclId, WrittenRefId> {
    let mut out = HashMap::new();
    for (id, _) in ast.written_refs.iter() {
        if let Some(h) =
            holder::namespace_alias_of(ast, id).or_else(|| holder::using_directive_of(ast, id))
        {
            out.insert(h, id);
        }
    }
    out
}

/// Each using-declaration's declarator names (design 253r3 §4): the terminal
/// rows (no row names them as its qualifier) of role `using-decl` held by a
/// `Using` declaration (`enclosing == u`, Kiln §18.3), or by a `UsingEnum`,
/// whose one name is the enumeration (WP-580).
fn declarators(ast: &Ast) -> HashMap<DeclId, Vec<WrittenRefId>> {
    let wr = &ast.written_refs;
    let mut qualifiers = HashSet::new();
    for (_, r) in wr.iter() {
        if let QualLink::Entry(q) = r.qualifier.link() {
            qualifiers.insert(q);
        }
    }
    let mut out: HashMap<DeclId, Vec<WrittenRefId>> = HashMap::new();
    for (id, _) in wr.iter() {
        if let Some(u) = holder::using_decl_of(ast, id)
            && !qualifiers.contains(&id)
        {
            out.entry(u).or_default().push(id);
        }
    }
    out
}

/// `carried` over hand-buildable inputs (design 253r3 §4): the declarator
/// names a using-declaration holds (`names`: none, or more than one, is
/// false), and the outcome and whether it has a claim site of the one name
/// (`outcome`: `None` when it has none to give: a walk in progress, no holder,
/// an unclassified row).
pub(super) fn carried_by<T: Copy>(
    names: Option<&[T]>,
    outcome: impl FnOnce(T) -> Option<(Proposal, bool)>,
) -> bool {
    match names {
        Some(&[name]) => outcome(name).is_some_and(|(proposal, site)| carries(proposal, site)),
        Some(_) | None => false,
    }
}

/// Whether a using-declarator's outcome keeps its entity (design 253r3 §4,
/// `carried`): `keep`, or an edit (`reroot`, `spell`) at a claim site
/// (`site`). Every other outcome is not carried.
pub(super) fn carries(proposal: Proposal, site: bool) -> bool {
    match proposal {
        Proposal::Keep => true,
        Proposal::Reroot | Proposal::Spell { .. } => site,
        Proposal::Unseen
        | Proposal::Split
        | Proposal::ViewSplit
        | Proposal::None
        | Proposal::Prefix
        | Proposal::Tail => false,
    }
}

/// Whether using-directive `d` is the implicit directive of an unnamed
/// namespace (Kiln marks it `IMPLICIT`; its nominee is unnamed): not a link the
/// walk reads (design 253r §2.1, `Udir` of an unnamed namespace is transparent).
fn is_unnamed_namespace_directive(ast: &Ast, d: DeclId) -> bool {
    ast.decls.get(d).has(DeclFlags::IMPLICIT)
        && ast.using_target(d).is_some_and(|n| ast.is_anonymous_namespace(n))
}

/// Whether a component is a step, not an anchor (RQ-14 as amended by 253r
/// §2.1 and 253r2 §2.2): every found declaration is a namespace or a namespace
/// alias. With Kiln K-g one lookup can retain a namespace and an alias of it
/// (`t2`): that is one step with two routes, which must agree. Nothing found is
/// not a step.
fn is_step(ast: &Ast, found: Option<&[DeclId]>) -> bool {
    found.is_some_and(|set| !set.is_empty() && set.iter().all(|&d| is_step_decl(ast, d)))
}

/// Whether a found declaration is a namespace or a namespace alias: it has no
/// side at an anchor (RQ-14).
fn is_step_decl(ast: &Ast, d: DeclId) -> bool {
    matches!(ast.decls.get(d).kind(), DeclKind::Namespace | DeclKind::NamespaceAlias)
}

/// Whether a written name with no anchor may end in a row of `role` (RQ-14): a
/// using-directive's or a namespace alias's target, a namespace the fold
/// decides (class D), or a namespace that is the operand of a `^^` (`reflected`,
/// WP-802). That accepts the row: the namespace it names is equal after the move's
/// mapping, which the judge compares. To rewrite such an operand (`^^legacy::n` to
/// `^^acme::n`) is not done, and it keeps its text. Any other role is unclassified
/// (RQ-2). No parsed name reaches the other arm (WP-253 probes: qualified operators,
/// literal operators, constructors, destructors, conversions, `template` and concept
/// names, `decltype` qualifiers, friend and using declarations, `using enum`), so it
/// is pinned here.
fn ends_in_namespace(role: RefRole, reflected: bool) -> bool {
    matches!(role, RefRole::UsingDirective | RefRole::NamespaceAlias)
        || (reflected && role == RefRole::Nns)
}

/// A written name's anchor (RQ-14): the first component, from the leader, that
/// is not a step (`steps[i]`, [`is_step`]); `None` when every one is.
fn anchor_of(steps: &[bool]) -> Option<usize> {
    steps.iter().position(|&step| !step)
}

/// A written name's class (§11.3, RQ-14) from its anchor row's own class, whether
/// a component from the leader through the anchor, or the whole name, is not
/// plain editable text (`uneditable`), and whether its terminal row is
/// declarative (`terminal_d`). In the row order: L when the anchor is local
/// (nothing of it is written), X when the name cannot be edited, D when the
/// terminal declares, else the anchor's class. Rows after the anchor do not
/// decide, except that a declarative terminal makes the name D.
fn name_class(anchor: RowClass, uneditable: bool, terminal_d: bool) -> RowClass {
    if anchor == RowClass::L {
        RowClass::L
    } else if uneditable {
        RowClass::X
    } else if terminal_d {
        RowClass::D
    } else {
        anchor
    }
}

/// A row whose P0 needs its holder's side has no holder (`spec/migrate.md`
/// §11.3): the census fails closed (WP-248 FR4, N2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::relocate) struct NoHolder;

/// Why [`Classifier::rows`] stops.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::relocate) enum RowsError {
    /// A row that fits no class (RQ-2).
    Unclassified(Unclassified),
    /// A row whose P0 needs its holder's side has no holder ([`NoHolder`]).
    NoHolder {
        /// Kiln's id of the row.
        id: WrittenRefId,
        /// Where it is, for a person.
        at: String,
    },
    /// The written names are not chains (RQ-2, RQ-14): a row two rows name as
    /// their qualifier (a fork), or a chain with no leader.
    Chain {
        /// Kiln's id of the row.
        id: WrittenRefId,
        /// Where it is, for a person.
        at: String,
        /// What is wrong.
        why: &'static str,
    },
}

/// The sides a walk's `need`s demand, `Out` included (design 253r §3, WP-253
/// FR1 ruling 2; a written directive's `need` too), sorted, each once; and
/// whether the walk has a `need` or an `unseen` (253r §2.3: a name with no
/// anchor has an outcome only then).
fn demanded(components: &[Component]) -> (Vec<Side>, bool) {
    let events = || components.iter().flatten().flatten();
    let mut sides: Vec<Side> = events()
        .filter_map(|e| match e {
            Event::Need(p) | Event::Udir(p) => Some(*p),
            Event::Enter(_)
            | Event::Bring(_)
            | Event::Root
            | Event::Unseen(_)
            | Event::Exposed(_)
            | Event::Shift
            | Event::EnterPair { .. }
            | Event::NsStep { .. } => None,
        })
        .collect();
    sides.sort_unstable();
    sides.dedup();
    let has_need =
        events().any(|e| matches!(e, Event::Need(_) | Event::Udir(_) | Event::Unseen(_)));
    (sides, has_need)
}

/// What a component's found declaration is, for exposure (design 253r3 §2.2
/// row 2): read from its own kind and, for a namespace, its own path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FoundKind {
    /// The root namespace.
    RootNamespace,
    /// A namespace under the root, not the root.
    InnerNamespace,
    /// A namespace outside the root.
    OutsideNamespace,
    /// A namespace alias, whatever it denotes.
    Alias,
    /// Anything else.
    Other,
}

/// Whether a found declaration on an exposed step makes it `Exposed` (design
/// 253r2 §2.4, amended by 253r3 §2.2 row 2): a non-root namespace under the
/// root, or any namespace alias (no rule reads its resolved target, RQ-23). The
/// root and a namespace outside it, found as themselves, have one view.
pub(super) fn exposes(kind: FoundKind) -> bool {
    matches!(kind, FoundKind::InnerNamespace | FoundKind::Alias)
}

/// Whether the definition context's routes may be proposed, by the form Kiln
/// records for the object (`spec/ast.md` §18.16.9). The qualifier of an image that
/// names them is not looked up in the object's class again, so a base that hides the
/// written one there turns into another value.
///
/// - The current instantiation (`this->`): yes. This is safe where the front end's
///   binding equals that of the compiler that judges. Both agree for `this` and for a
///   pointer or a reference to it, and GCC 13 and 14 for every form tried. Clang looks the
///   qualifier up in a dependent base again when the object is a data member of a
///   member or a local class of the template: `h.p->`, `(h.p)->`, `(*h.p).`, `hp->p->`,
///   `h.a[0]->`, `H{this}.p->`, `l.p->` with a local class, and `h.r.` with a
///   reference. A base that hides the name there makes the image wrong under Clang
///   (known wrong, `docs/wp/WP-630.md`). Nothing here reads how the object is spelled.
/// - A local or a member class of a template: only when Kiln says that this class has
///   no dependent base. A base of an explicit specialization is not covered.
/// - An object of a dependent type: no. Its class is any class.
fn proposable(site: DefOnlySite, dependent_base: DependentBaseAnswer) -> bool {
    match site {
        DefOnlySite::DependentBase => true,
        DefOnlySite::TemplatedClass => dependent_base == DependentBaseAnswer::No,
        DefOnlySite::DependentObject => false,
    }
}

/// The definition context's routes of one component, for a proposal
/// ([`Classifier::definition_only`]): `None` when they may not be proposed
/// ([`proposable`]), when Kiln could not compute one exactly, when the lookup was
/// ambiguous, and when it found nothing. `written` tells a written using-directive
/// step.
fn definition_routes(set: &DefOnlyRoutes, written: impl Fn(QualStep) -> bool) -> Option<Read> {
    if !proposable(set.site, set.object_dependent_base)
        || !set.complete
        || set.ambiguous
        || set.routes.is_empty()
    {
        return None;
    }
    let paths = set.routes.iter().any(|r| r.steps.iter().any(|&s| written(s)));
    Some(Read::Namespace {
        routes: set.routes.iter().map(|r| (r.found, r.steps.to_vec(), None)).collect(),
        exposure: exposure(false, paths),
        selected: false,
    })
}

/// Whether π of a declaration on the route (`side`) agrees with whether the
/// namespace holding it is under the root (`under_root`): `Out` exactly when it
/// is not (design 253r2 §2.2, the placement check).
pub(super) fn placement_agrees(side: Side, under_root: bool) -> bool {
    (side != Side::Out) == under_root
}

/// Whether a step whose found declaration denotes a non-root namespace under
/// the root is exposed (design 253r2 §2.4), and with which cause: routes read
/// from the first-path record of an unqualified lookup (`first_path`) are (a),
/// `step_multi`; a `Qualified` route set in which some route has a written
/// directive step (`qualified_udir`) is (b), `step_paths`. An `Ordinary` set
/// lists every distinct route (Kiln §18.16.4 C2), and a `Qualified` set with no
/// written directive step every retained declaration: not exposed.
pub(super) fn exposure(first_path: bool, qualified_udir: bool) -> Option<Cause> {
    if first_path {
        Some(Cause::StepMulti)
    } else if qualified_udir {
        Some(Cause::StepPaths)
    } else {
        None
    }
}

/// The view `denotes` reads from the walk of a target name (design 253r2 §3, as
/// ruled for fix round 2 phase B): the walk's view when it is alive as written;
/// `alias_dead` when it is dead; an unseen walk's own cause.
pub(super) fn denoted(w: Result<Walk, NoHolder>) -> Result<Side, Cause> {
    match w {
        Ok(Walk::Alive { cur: Some(side), .. }) => Ok(side),
        Ok(Walk::Unseen(cause)) => Err(cause),
        Ok(Walk::Alive { cur: None, .. } | Walk::Dead(_)) | Err(NoHolder) => Err(Cause::AliasDead),
    }
}

/// What one route of a component gives when run from a view (design 253r3 §6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RouteResult {
    /// Every `need` held; the view the route left (`None`: the holder's, never
    /// read).
    Alive(Option<Side>),
    /// A `need` failed or a `Shift` was reached.
    Dead(Death),
    /// An `Exposed` event was reached with `cur == M`, or an `Unseen` event.
    Unseen(Cause),
}

/// The result of a whole component from its routes' results (design 253r3 §6,
/// RQ-26), by the first rule that matches: some route is unseen, the first such
/// route's cause (Kiln's route order); a step (`step`) whose alive routes left
/// different views, `step_disagree`; an anchor some route holds whose dead
/// routes all died at a bringer ([`Death::Brought`], WP-264), the view it
/// started in; some route is dead, the first such route's death; else, for a step, the alive routes' one view, and for an anchor, the
/// view it started in (`cur`). Total: every list of results matches exactly one
/// rule. A pure function of hand-buildable results.
pub(super) fn combine(results: &[RouteResult], step: bool, cur: Option<Side>) -> RouteResult {
    combine_by(results, step, cur, true)
}

/// [`combine`], with `dismiss` false: no route dead at a bringer is dismissed.
fn combine_by(
    results: &[RouteResult],
    step: bool,
    cur: Option<Side>,
    dismiss: bool,
) -> RouteResult {
    if let Some(cause) = results.iter().find_map(|r| match r {
        RouteResult::Unseen(cause) => Some(*cause),
        RouteResult::Alive(_) | RouteResult::Dead(_) => None,
    }) {
        return RouteResult::Unseen(cause);
    }
    let mut views = results.iter().filter_map(|r| match r {
        RouteResult::Alive(v) => Some(*v),
        RouteResult::Dead(_) | RouteResult::Unseen(_) => None,
    });
    let first_view = views.next();
    if step
        && let Some(v) = first_view
        && views.any(|w| w != v)
    {
        return RouteResult::Unseen(Cause::StepDisagree);
    }
    if let Some(death) = results.iter().find_map(|r| match r {
        RouteResult::Dead(death) => Some(*death),
        RouteResult::Alive(_) | RouteResult::Unseen(_) => None,
    }) {
        // WP-264: an anchor some route holds is alive when every dead route died
        // at a bringer: the selected declaration is still found, and a candidate
        // the dead route would have added is no better than it.
        if dismiss
            && !step
            && first_view.is_some()
            && results.iter().all(|r| !matches!(r, RouteResult::Dead(d) if *d != Death::Brought))
        {
            return RouteResult::Alive(cur);
        }
        return RouteResult::Dead(death);
    }
    match first_view {
        Some(v) if step => RouteResult::Alive(v),
        Some(_) | None => RouteResult::Alive(cur),
    }
}

/// One route's events run from `cur` (design 253r2 §2.2): `need(p)` (and a
/// directive's) is alive iff `p` is `Out` or `cur`; the root's own name sets
/// `cur` to `root_side` (and `used_root`); `Exposed` is unseen when reached with
/// `cur == M`; `Shift` is dead; `component` is the component's index, for a
/// death at a directive.
fn run_route(
    route: &[Event],
    mut c: Option<Side>,
    root_side: Side,
    component: usize,
    used_root: &mut bool,
    image: &mut bool,
) -> Result<RouteResult, NoHolder> {
    // U1 (WP-305): `Some(home)` while the route is in a paired view.
    let mut pair: Option<Option<Side>> = None;
    // WP-264: the current view is a bringer's on a selected argument-dependent route.
    let mut brought = false;
    let at_directive = RouteResult::Dead(Death::Directive(component));
    for &event in route {
        // In a paired view, a `need` of `S` or `M` (or a namespace step declared on
        // one side only) picks that side; C4 at the pair's home.
        let pick = match (pair, event) {
            (Some(home), Event::Need(p) | Event::Udir(p)) if p != Side::Out => Some((home, p)),
            (Some(home), Event::NsStep { s, m, .. }) => match (s, m) {
                (true, false) => Some((home, Side::S)),
                (false, true) => Some((home, Side::M)),
                // Ambiguous in the image, or declared on neither side.
                (true, true) | (false, false) => return Ok(at_directive),
            },
            _ => None,
        };
        if let Some((home, p)) = pick {
            if home.is_some_and(|h| h != p) {
                return Ok(at_directive);
            }
            c = Some(p);
            pair = None;
            continue;
        }
        match event {
            Event::Need(Side::Out) | Event::Udir(Side::Out) => {}
            Event::Need(p) => {
                if c.ok_or(NoHolder)? != p {
                    return Ok(RouteResult::Dead(if brought {
                        Death::Brought
                    } else {
                        Death::Need
                    }));
                }
            }
            Event::Udir(p) => {
                if c.ok_or(NoHolder)? != p {
                    return Ok(at_directive);
                }
            }
            Event::Enter(view) | Event::Bring(view) => {
                c = Some(view.side());
                pair = None;
                *image |= view.image();
                brought = matches!(event, Event::Bring(_));
            }
            Event::EnterPair { home } => {
                pair = Some(home);
                *image = true;
                brought = false;
            }
            Event::NsStep { s, m, .. } => {
                // Outside a paired view: in an after-image view, the current side
                // must declare the namespace.
                let declared = match c {
                    Some(Side::S) => s,
                    Some(Side::M) => m,
                    Some(Side::Out) | None => true,
                };
                if *image && !declared {
                    return Ok(at_directive);
                }
            }
            Event::Root => {
                c = Some(root_side);
                *used_root = true;
                pair = None;
                *image = false;
                brought = false;
            }
            Event::Exposed(cause) => {
                if c.ok_or(NoHolder)? == Side::M {
                    return Ok(RouteResult::Unseen(cause));
                }
            }
            Event::Shift => return Ok(at_directive),
            Event::Unseen(cause) => return Ok(RouteResult::Unseen(cause)),
        }
    }
    // A route that ends still paired picked no side: dead at its directive.
    if pair.is_some() {
        return Ok(at_directive);
    }
    Ok(RouteResult::Alive(c))
}

/// The walk W (design 253r §2.2, 253r2 §2.2, 253r3 §6) over the components of
/// a written name, leader through anchor (`anchored`: the last component is the
/// anchor): any `Unseen` event, anywhere, makes the walk unseen with the first
/// one's cause. Else `cur` starts at `start`; each route of a component is run
/// from the same `cur` ([`run_route`]) and the component's result is
/// [`combine`]'s: unseen or dead ends the walk, alive sets `cur` (a step) or
/// leaves it (the anchor). A pure function of hand-buildable events.
///
/// # Errors
///
/// [`NoHolder`] when a `need` of `S` or `M`, or an `Exposed`, reads the
/// holder's side and there is none.
pub(super) fn walk(
    components: &[Component],
    start: Start,
    root_side: Side,
    anchored: bool,
) -> Result<Walk, NoHolder> {
    walk_by(components, start, root_side, anchored, true)
}

/// [`walk`], with `dismiss` false: the anchor's routes combined without
/// WP-264's dismissal of a route dead at a bringer (each must hold, as before).
fn walk_by(
    components: &[Component],
    start: Start,
    root_side: Side,
    anchored: bool,
    dismiss: bool,
) -> Result<Walk, NoHolder> {
    let first_unseen = components.iter().flatten().flatten().find_map(|e| match e {
        Event::Unseen(cause) => Some(*cause),
        _ => None,
    });
    if let Some(cause) = first_unseen {
        return Ok(Walk::Unseen(cause));
    }
    let mut cur = match start {
        Start::Global => Some(Side::Out),
        Start::Holder(h) => h,
    };
    let anchor = if anchored { components.len().checked_sub(1) } else { None };
    let mut used_root = false;
    // U1 (WP-305): the walk is in a view an after-image directive gave (any route's).
    let mut image = false;
    for (i, component) in components.iter().enumerate() {
        let mut results = Vec::with_capacity(component.len());
        let mut image_after = false;
        for route in component {
            let mut route_image = image;
            results.push(run_route(route, cur, root_side, i, &mut used_root, &mut route_image)?);
            image_after |= route_image;
        }
        image = image_after;
        let step = anchor != Some(i);
        let mut result = combine_by(&results, step, cur, dismiss);
        if result == RouteResult::Unseen(Cause::StepDisagree) {
            result = without_absent_routes(component, &results, cur).unwrap_or(result);
        }
        match result {
            RouteResult::Alive(v) => cur = v,
            RouteResult::Dead(death) => return Ok(Walk::Dead(death)),
            RouteResult::Unseen(cause) => return Ok(Walk::Unseen(cause)),
        }
    }
    Ok(Walk::Alive { used_root, cur })
}

/// A step's disagreement less its absent routes (WP-300 with U1): when the step's
/// routes all found one namespace (`NsStep`'s `one`), an alive route whose view's
/// side does not declare that namespace in the image finds nothing there, so it is
/// left out and the rest are combined again. `None` when no route is absent, or no
/// alive route is left: the disagreement stands. Every other disagreement refuses.
fn without_absent_routes(
    component: &[Vec<Event>],
    results: &[RouteResult],
    cur: Option<Side>,
) -> Option<RouteResult> {
    let absent = |route: &[Event], result: RouteResult| {
        let RouteResult::Alive(Some(side @ (Side::S | Side::M))) = result else { return false };
        route.iter().rev().find_map(|e| match *e {
            Event::NsStep { s, m, one: true } => Some(if side == Side::S { !s } else { !m }),
            _ => None,
        }) == Some(true)
    };
    let kept: Vec<RouteResult> = component
        .iter()
        .zip(results)
        .filter(|&(route, &result)| !absent(route, result))
        .map(|(_, &result)| result)
        .collect();
    let alive = kept.iter().any(|r| matches!(r, RouteResult::Alive(_)));
    (kept.len() < results.len() && alive).then(|| combine(&kept, true, cur))
}

/// P0's proposal alone ([`outcome`]), for the hand-built tests.
///
/// # Errors
///
/// [`NoHolder`] when the walk needs the holder's side and there is none.
#[cfg(test)]
pub(super) fn p0(
    components: &[Component],
    start: Start,
    anchor: Option<&AnchorFound>,
    under_root: impl FnMut(DeclId) -> bool,
) -> Result<Proposal, NoHolder> {
    outcome(components, start, anchor, true, under_root).map(|o| o.proposal)
}

/// P0 (design 253r §2.3, 253r2 §2.6) from the walk of a written name and its
/// anchor's found declarations (`None` for a name with no anchor), in the
/// table's order: `Unseen` when `W(name, S)` is unseen (statically or by
/// exposure), or when it is dead, the name passes the root's own name and
/// `W(name, M)` is unseen; `None` when the anchor found nothing or found a
/// namespace or alias among other declarations; `Keep` when `W(name, S)` is
/// alive; `Reroot` when `W(name, M)` is alive through the root's name; else the
/// direct spelling of the anchor's found declarations (one side `s` and one
/// view `V`, `V` not under the root (`under_root`) when `s` is `Out`), `Split`
/// when they are on two sides, `ViewSplit` or `None` as [`spell_toward`] says.
/// Every input is read as a set: no order of the found declarations changes
/// the answer. Also returns the `unseen` cause and whether `W(name, S)` died at
/// a written directive.
///
/// `dismiss` is false for a name in a unit of the plan's bringer holders
/// (WP-264, basis root extension 34): no route dead at a bringer is
/// dismissed there, as under WP-398.
///
/// # Errors
///
/// [`NoHolder`] when the walk needs the holder's side and there is none.
pub(super) fn outcome(
    components: &[Component],
    start: Start,
    anchor: Option<&AnchorFound>,
    dismiss: bool,
    mut under_root: impl FnMut(DeclId) -> bool,
) -> Result<Outcome, NoHolder> {
    let anchored = anchor.is_some();
    let unseen = |cause| Outcome {
        proposal: Proposal::Unseen,
        unseen: Some(cause),
        died_at_directive: None,
        past_bringer: false,
    };
    let ws = walk_by(components, start, Side::S, anchored, dismiss)?;
    if let Walk::Unseen(cause) = ws {
        return Ok(unseen(cause));
    }
    let passes_root = components.iter().flatten().flatten().any(|&e| e == Event::Root);
    let wm = match ws {
        Walk::Dead(_) if passes_root => {
            Some(walk_by(components, start, Side::M, anchored, dismiss)?)
        }
        Walk::Dead(_) | Walk::Alive { .. } | Walk::Unseen(_) => None,
    };
    if let Some(Walk::Unseen(cause)) = wm {
        return Ok(unseen(cause));
    }
    let died_at_directive = match ws {
        Walk::Dead(Death::Directive(i)) => Some(i),
        Walk::Dead(Death::Need | Death::Brought) | Walk::Alive { .. } | Walk::Unseen(_) => None,
    };
    let done =
        |proposal| Ok(Outcome { proposal, unseen: None, died_at_directive, past_bringer: false });
    if let Some(a) = anchor
        && (a.sides.is_empty() || a.sides.iter().any(Option::is_none))
    {
        // Nothing found, or a namespace among the found declarations: it has no
        // side, so nothing is proposed (whatever else was found, in any order).
        return done(Proposal::None);
    }
    if let Walk::Alive { .. } = ws {
        // WP-264: kept only by a route dead at a bringer's dismissal.
        let strict = walk_by(components, start, Side::S, anchored, false)?;
        let past_bringer = dismiss && !matches!(strict, Walk::Alive { .. });
        return Ok(Outcome {
            proposal: Proposal::Keep,
            unseen: None,
            died_at_directive,
            past_bringer,
        });
    }
    if let Some(Walk::Alive { used_root: true, .. }) = wm {
        return done(Proposal::Reroot);
    }
    let Some(a) = anchor else { return done(Proposal::None) };
    let Some(&Some(side)) = a.sides.first() else { return done(Proposal::None) };
    if a.sides.iter().any(|&s| s != Some(side)) {
        return done(Proposal::Split);
    }
    match spell_toward(side, a.views.iter().copied()) {
        Proposal::Spell { side: Side::Out, view } if under_root(view) => done(Proposal::None),
        p => done(p),
    }
}

/// The spell P0 proposes toward `side` (§11.3) given the namespace that holds
/// each found declaration. Every view is read before deciding, so the answer is
/// a function of the set of views: `None` when any found declaration is held by
/// no namespace (the view is undefined there); otherwise `Spell` when one
/// namespace holds them all, and `ViewSplit` when two differ (no order of the
/// found declarations picks one).
fn spell_toward(side: Side, views: impl IntoIterator<Item = Option<DeclId>>) -> Proposal {
    let mut view = None;
    let mut unheld = false;
    let mut split = false;
    for v in views {
        match (v, view) {
            (None, _) => unheld = true,
            (Some(v), None) => view = Some(v),
            (Some(v), Some(w)) => split |= v != w,
        }
    }
    match view {
        _ if unheld => Proposal::None,
        _ if split => Proposal::ViewSplit,
        Some(view) => Proposal::Spell { side, view },
        None => Proposal::None,
    }
}

/// Entries with a per-specialisation row (`SpecRef`, Kiln §18.9) whose lookup
/// was argument-dependent.
fn spec_adl_entries(wr: &WrittenRefs) -> HashSet<WrittenRefId> {
    spec_entries(wr, &[RefLookup::Adl])
}

/// Entries with a per-specialisation row whose function was found in one of the ways `how`.
fn spec_entries(wr: &WrittenRefs, how: &[RefLookup]) -> HashSet<WrittenRefId> {
    wr.specs().filter(|(_, s)| how.contains(&s.how)).map(|(_, s)| s.entry).collect()
}

/// The records `v` took from `mark` on (a name's own share), sorted, each once.
fn drain_sorted(v: &mut Vec<DeclId>, mark: usize) -> Vec<DeclId> {
    let mut out: Vec<DeclId> = v.drain(mark..).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Class A's sources (§11.3): the row was found by argument-dependent lookup;
/// it is dependent and its definition's found set allows it (Kiln §18.12.2);
/// or a specialisation's row of it was found so (`spec_adl`, from
/// [`spec_adl_entries`]). By Kiln §18.12.4 ("`r.how == Adl` implies `S` has
/// `ADL`") the last source adds nothing to the second for an entry with a
/// definition set; it is kept as the record Kiln gives, and pinned on hand-built
/// rows. Keyed substitution rows (`SubstRef`, §18.14) are recorded in a Slip
/// parse since WP-267 turned the keys on; this test does not read them
/// (`holds.rs` step 3 does). Kiln §18.14.8: keys on add no `specs()` row and
/// remove none, so what this test reads is what it read with keys off.
fn is_adl(
    wr: &WrittenRefs,
    id: WrittenRefId,
    r: &WrittenRef,
    spec_adl: &HashSet<WrittenRefId>,
) -> bool {
    r.how == RefLookup::Adl
        || (r.flags & REF_DEPENDENT != 0
            // A set that is not whole can grow at an instantiation as well.
            && wr.whole_definition_set(id).is_some_and(|f| f.map_or(true, |f| f.adl())))
        || spec_adl.contains(&id)
}

/// True if `d` is bound in a local scope (§11.3 L): a template or function
/// parameter or a label, or a declaration whose semantic context, past linkage and `export` blocks and
/// unscoped enumerations, is neither a namespace nor the translation unit.
pub(super) fn is_local(ast: &Ast, d: DeclId) -> bool {
    match ast.decls.get(d).kind() {
        DeclKind::TemplateTypeParm
        | DeclKind::NonTypeTemplateParm
        | DeclKind::TemplateTemplateParm
        | DeclKind::ParmVar
        | DeclKind::ImplicitParam
        | DeclKind::Label => return true,
        _ => {}
    }
    let mut ctx = ast.decls.get(d).ctx();
    for _ in 0..MAX_CHAIN {
        let Some(c) = ctx else { return false };
        if ast.is_transparent(c) {
            ctx = ast.decls.get(c).ctx();
            continue;
        }
        return !matches!(ast.decls.get(c).kind(), DeclKind::Namespace | DeclKind::TranslationUnit);
    }
    false
}

/// True if an `Elaborated` row that is not local is a friend declarator:
/// `friend void f();` is held by the friend's own declaration, which Kiln marks a
/// friend; `friend class F;` is held by the class granting friendship (Kiln
/// `spec/ast.md` §18.3: "a friend's tag names (held by the class granting
/// friendship)"), whereas `class X;` is held by the tag it declares, a
/// declaration of the row's own entity. (A non-friend `class X;` inside a class
/// declares a member, found in class scope: class L before this is asked.)
fn is_friend_declarator(ast: &Ast, r: &WrittenRef) -> bool {
    holder::is_friend_declarator(ast, r)
}

/// The namespace that holds `d` semantically: Kiln's `Ast::enclosing_namespace`
/// (the innermost enclosing namespace's first declaration, `d`'s own if it is
/// one), `None` for the global namespace.
fn holding_namespace(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let ns = ast.enclosing_namespace(d);
    (ast.decls.get(ns).kind() == DeclKind::Namespace).then_some(ns)
}

/// [`Classifier::found`] over Kiln's table alone, so the order of its sources
/// can be pinned on hand-built rows (`spec/migrate.md` §11.3).
pub(super) fn found_decls(
    wr: &WrittenRefs,
    id: WrittenRefId,
    r: &WrittenRef,
) -> Option<Vec<DeclId>> {
    match wr.route_state(id) {
        RouteState::Complete => {
            let routes = wr.routes(id);
            if !routes.is_empty() {
                return Some(routes.iter().map(|rt| rt.found).collect());
            }
        }
        RouteState::Incomplete => return None,
        RouteState::NotInScope => {}
    }
    // Kiln gives a definition set to a dependent row only (§18.12).
    match wr.whole_definition_set(id) {
        Some(Ok(set)) if !set.decls.is_empty() => {
            return Some(set.decls.iter().map(|f| f.found).collect());
        }
        Some(Err(_)) => return None,
        Some(Ok(_)) | None => {}
    }
    r.found.or(r.entity).map(|d| vec![d])
}

// Design 253r2 §2.3, the reader's rules that are independent of Kiln's record
// types, kept pure so they are pinned on hand-built inputs; `Classifier::
// routes_of` applies them to Kiln's records (`route_state`, `ROUTES_AMBIGUOUS`,
// `udir_path_status`, `pattern_udir_path_status`, `using_directive`).

/// A route set Kiln marks incomplete or ambiguous is `unseen`
/// (`route_incomplete`, 253r2 §2.3; Kiln `RouteState::Incomplete`,
/// `ROUTES_AMBIGUOUS`).
pub(super) fn route_set_unseen(incomplete: bool, ambiguous: bool) -> Option<Cause> {
    (incomplete || ambiguous).then_some(Cause::RouteIncomplete)
}

/// How a component with no route set (`NotInScope`) was looked up (§11.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lookup {
    /// The leader, with no `::` before it.
    Unqualified,
    /// In a namespace, or after `::`.
    Namespace,
    /// After `decltype(…)::` or a splice.
    Specifier,
}

/// 253r2 §2.3, the `NotInScope` branch before the first-path record: a
/// component looked up in a namespace or the global scope that found something
/// has no route set only by a Kiln defect (§18.16.1 presence), `route_missing`;
/// one after a specifier whose anchor is not local is `specifier`; an
/// unqualified one reads the first-path record ([`first_path_steps`]).
pub(super) fn not_in_scope_unseen(lookup: Lookup, found_any: bool, local: bool) -> Option<Cause> {
    match lookup {
        Lookup::Namespace if found_any => Some(Cause::RouteMissing),
        Lookup::Specifier if !local => Some(Cause::Specifier),
        Lookup::Namespace | Lookup::Specifier | Lookup::Unqualified => None,
    }
}

/// Kiln's first-path record of an unqualified component (Kiln §18.16.4,
/// `Ast::udir_path_status`), as 253r2 §2.3 reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FirstPath<'a> {
    /// Kiln could not verify every directive of the path (`FailClosed`).
    FailClosed,
    /// Lookup reached the declaration through no using-directive.
    Absent,
    /// The path's directives, outermost first (the implicit directive of an
    /// unnamed namespace included: a transparent step).
    Complete(&'a [DeclId]),
}

/// The directive steps of an unqualified component's route from its first-path
/// record (253r2 §2.3), cross-checked against Kiln's `using_directive` link
/// (`written_link`: the link when it names a written directive, not the
/// implicit directive of an unnamed namespace). Guard G1: no path, but the link
/// names a written directive. Guard G2: a path that does not hold the written
/// directive the link names. Either is `record_disagree`, a Kiln defect to
/// report, never a choice between the two records; a path Kiln fails closed is
/// `path_fail_closed`.
pub(super) fn first_path_steps(
    path: FirstPath<'_>,
    written_link: Option<DeclId>,
) -> Result<Vec<DeclId>, Cause> {
    match path {
        FirstPath::FailClosed => Err(Cause::PathFailClosed),
        FirstPath::Absent if written_link.is_some() => Err(Cause::RecordDisagree),
        FirstPath::Absent => Ok(Vec::new()),
        FirstPath::Complete(p) => match written_link {
            Some(d) if !p.contains(&d) => Err(Cause::RecordDisagree),
            Some(_) | None => Ok(p.to_vec()),
        },
    }
}

#[cfg(test)]
mod tests {
    //! The order of `found`'s sources, class A's sources, the holder rule and the
    //! spell's view (§11.3) on hand-built rows. Through the
    //! pipeline a dependent pattern row never carries a route set (its
    //! definition-time routes are kept per candidate, Kiln spec/ast.md §18.16),
    //! and a row with an incomplete one fails the extract before the survey
    //! (spec/migrate.md §2.2, kind 7), so neither order is observable there.

    use slip_kiln::kiln::ast::ids::DeclId;
    use slip_kiln::kiln::ast::written_refs::{
        DefOnlyRoute, DefOnlyRoutes, DefOnlySite, DependentBaseAnswer, FOUND_ADL,
        FOUND_INCOMPLETE_UNMAPPED, FoundDecl, QualPath, REF_DEPENDENT, ROUTES_COMPLETE, RefLookup,
        RefQualifier, RefRole, Route, RouteKind, SpecRef, WrittenRef, WrittenRefs,
    };
    use slip_kiln::kiln::source::{Loc, Span};

    use super::super::world::Side;
    use super::RowClass;
    use super::{
        AnchorFound, Cause, Component, Death, Event, FirstPath, FoundKind, Lookup, NoHolder,
        Outcome, Proposal, Read, Start, View, Walk, anchor_of, carried_by, carries,
        definition_routes, denoted, ends_in_namespace, exposes, exposure, first_path_steps,
        found_decls, is_adl, name_class, not_in_scope_unseen, outcome, p0, placement_agrees,
        route_set_unseen, spec_adl_entries, spell_toward, walk,
    };

    /// `Event::Enter` of a hand-built view.
    #[allow(non_snake_case)]
    fn Enter(side: Side) -> Event {
        Event::Enter(View::test(side))
    }

    /// `Event::Bring` of a hand-built view: a bringer of a selected
    /// argument-dependent route.
    #[allow(non_snake_case)]
    fn Bring(side: Side) -> Event {
        Event::Bring(View::test(side))
    }

    /// The anchor's component and found set for found declarations of `sides`
    /// (`None`: a namespace) held by `views`: one route per declaration, a
    /// `need` of its side.
    fn anchor(sides: &[Option<Side>], views: &[Option<DeclId>]) -> (Component, AnchorFound) {
        let routes =
            sides.iter().map(|s| s.map(|s| vec![Event::Need(s)]).unwrap_or_default()).collect();
        (routes, AnchorFound { sides: sides.to_vec(), views: views.to_vec() })
    }

    /// [`p0`] of an unrooted name whose only component is its anchor, held on
    /// side `holder`, over found declarations that are not namespaces.
    fn p0s(
        sides: &[Side],
        holder: Option<Side>,
        views: impl IntoIterator<Item = Option<DeclId>>,
    ) -> Result<Proposal, NoHolder> {
        let sides: Vec<Option<Side>> = sides.iter().map(|&s| Some(s)).collect();
        let views: Vec<Option<DeclId>> = views.into_iter().collect();
        let (c, a) = anchor(&sides, &views);
        p0(&[c], Start::Holder(holder), Some(&a), |_| false)
    }

    const ROUTED: DeclId = DeclId::new(10);
    const DEFINED: DeclId = DeclId::new(20);
    const RECORDED: DeclId = DeclId::new(30);
    const ENTITY: DeclId = DeclId::new(40);

    /// A call row of `flags` recording `RECORDED`/`ENTITY`, with a definition set
    /// `{DEFINED}` and, when given, a route set of `routes` (flags, founds).
    fn row(flags: u8, routes: Option<(u8, &[DeclId])>) -> Option<Vec<DeclId>> {
        let mut wr = WrittenRefs::default();
        wr.set_on(true);
        let r = WrittenRef {
            range: Span::new(Loc::INVALID, Loc::INVALID),
            entity: Some(ENTITY),
            found: Some(RECORDED),
            enclosing: None,
            qualifier: RefQualifier::NONE,
            role: RefRole::Expr,
            flags,
            // Kiln WP-3933 (`would-be-dep`, #1090): none in these rows.
            extra_flags: 0,
            how: RefLookup::Unqualified,
        };
        let id = wr.push(r).expect("push written ref");
        let set = wr.intern_found(
            &[FoundDecl { decl: DEFINED, found: DEFINED }],
            RefLookup::Unqualified,
            0,
        );
        wr.set_found(id, set);
        if let Some((route_flags, founds)) = routes {
            let routes: Vec<Route> = founds
                .iter()
                .map(|&found| Route {
                    found,
                    kind: RouteKind::Ordinary { scope: ENTITY, udir: None, path: QualPath::EMPTY },
                })
                .collect();
            let rs = wr.intern_routes(&[], &routes, route_flags);
            wr.set_routes(id, rs);
        }
        found_decls(&wr, id, &r)
    }

    fn dependent_row(route_flags: Option<u8>) -> Option<Vec<DeclId>> {
        row(REF_DEPENDENT, route_flags.map(|f| (f, &[ROUTED][..])))
    }

    #[test]
    fn rq_found_complete_routes_before_definition_set() {
        assert_eq!(dependent_row(Some(ROUTES_COMPLETE)), Some(vec![ROUTED]));
    }

    #[test]
    fn rq_found_incomplete_routes_are_unknown() {
        assert_eq!(dependent_row(Some(0)), None);
    }

    #[test]
    fn rq_found_definition_set_before_record() {
        assert_eq!(dependent_row(None), Some(vec![DEFINED]));
    }

    /// Complete routes that are empty (a member or built-in winner, Kiln §18.16)
    /// say nothing: the next source answers.
    #[test]
    fn rq_found_empty_complete_routes_fall_through() {
        assert_eq!(row(REF_DEPENDENT, Some((ROUTES_COMPLETE, &[]))), Some(vec![DEFINED]));
        assert_eq!(row(0, Some((ROUTES_COMPLETE, &[]))), Some(vec![RECORDED]));
    }

    /// Kiln gives the definition set of a dependent row only; any other row gives
    /// its recorded found declaration before its entity.
    #[test]
    fn rq_found_record_found_before_entity() {
        assert_eq!(row(0, None), Some(vec![RECORDED]));
    }

    /// Class A's three sources (§11.3) on hand-built rows: a call row of `flags`
    /// and `how`, with a definition set of `set_flags` when given, and a
    /// specialisation's row of lookup `spec_how` when given.
    fn adl(flags: u8, how: RefLookup, set_flags: Option<u8>, spec_how: Option<RefLookup>) -> bool {
        let mut wr = WrittenRefs::default();
        wr.set_on(true);
        let r = WrittenRef {
            range: Span::new(Loc::INVALID, Loc::INVALID),
            entity: None,
            found: None,
            enclosing: None,
            qualifier: RefQualifier::NONE,
            role: RefRole::Expr,
            flags,
            // Kiln WP-3933 (`would-be-dep`, #1090): none in these rows.
            extra_flags: 0,
            how,
        };
        let id = wr.push(r).expect("push written ref");
        if let Some(set_flags) = set_flags {
            let set = wr.intern_found(
                &[FoundDecl { decl: DEFINED, found: DEFINED }],
                RefLookup::Unqualified,
                set_flags,
            );
            wr.set_found(id, set);
        }
        if let Some(how) = spec_how {
            wr.push_spec(SpecRef {
                entry: id,
                spec: ENTITY,
                entity: Some(ROUTED),
                found: None,
                adl: None,
                udir: None,
                naming_class: None,
                routes: None,
                flags: 0,
                how,
                unkeyed: 0,
            });
        }
        is_adl(&wr, id, &r, &spec_adl_entries(&wr))
    }

    /// Each source alone makes a row class A; without them it is not. The
    /// specialisation source is redundant on a parsed unit (Kiln §18.12.4:
    /// `r.how == Adl` implies the definition set has `ADL`), so only a hand-built
    /// row isolates it (WP-248 FR3, F1: N4).
    #[test]
    fn rq_class_a_sources() {
        use RefLookup::{Adl, None as NoLookup, Unqualified};
        // Found by argument-dependent lookup.
        assert!(adl(0, Adl, None, None));
        assert!(!adl(0, Unqualified, None, None));
        // A dependent row whose definition set allows it (N3); a closed set does
        // not, and a set on a row that is not dependent is not read.
        assert!(adl(REF_DEPENDENT, NoLookup, Some(FOUND_ADL), None));
        assert!(!adl(REF_DEPENDENT, NoLookup, Some(0), None));
        assert!(!adl(0, Unqualified, Some(FOUND_ADL), None));
        // A specialisation's row found by ADL (N4), alone; one found otherwise
        // does not count.
        assert!(adl(REF_DEPENDENT, NoLookup, Some(0), Some(Adl)));
        assert!(adl(REF_DEPENDENT, NoLookup, None, Some(Adl)));
        assert!(!adl(REF_DEPENDENT, NoLookup, Some(0), Some(Unqualified)));
        // A set Kiln marks as not whole is not a closed one. Made by hand: no program is
        // known whose definition-time set has a mark.
        assert!(adl(REF_DEPENDENT, NoLookup, Some(FOUND_INCOMPLETE_UNMAPPED), None));
    }

    /// WP-802: what a set that Kiln marks as not whole found is unknown, not the
    /// declarations it still names. Made by hand, as above; the same row without the
    /// mark is known.
    #[test]
    fn rq_found_marked_definition_set_is_unknown() {
        for (mark, want) in [(0, Some(vec![DEFINED])), (FOUND_INCOMPLETE_UNMAPPED, None)] {
            let mut wr = WrittenRefs::default();
            wr.set_on(true);
            let r = WrittenRef {
                range: Span::new(Loc::INVALID, Loc::INVALID),
                entity: None,
                found: None,
                enclosing: None,
                qualifier: RefQualifier::NONE,
                role: RefRole::Expr,
                flags: REF_DEPENDENT,
                extra_flags: 0,
                how: RefLookup::None,
            };
            let id = wr.push(r).expect("push written ref");
            let candidate = [FoundDecl { decl: DEFINED, found: DEFINED }];
            let set = wr.intern_found(&candidate, RefLookup::Unqualified, mark);
            wr.set_found(id, set);
            assert_eq!(found_decls(&wr, id, &r), want, "mark {mark}");
        }
    }

    /// What the classifier reads for the names spelled `name` in `src`, by whether each is
    /// known; `mark` is set by hand on every lookup set.
    fn reads(src: &str, name: &str, mark: u8, closed_world: bool) -> Vec<Option<Cause>> {
        use std::collections::{HashMap, HashSet};

        use slip_kiln::snippet::{Extra, Snippet, mark_lookup_sets, parse_amended};
        let files = [("m.cpp", src)];
        let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std: "c++20" };
        let amend = |ast: &mut slip_kiln::kiln::ast::Ast| {
            if mark != 0 {
                mark_lookup_sets(ast, mark);
            }
        };
        parse_amended(&snippet, &Extra::default(), amend, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let rule = slip_model::migrate::MigrateRule::parse("legacy", "acme").unwrap();
            let classifier = super::Classifier::with_after_image(
                p.unit(),
                &rule,
                HashMap::new(),
                HashSet::new(),
                Vec::new(),
                HashSet::new(),
                HashSet::new(),
                HashMap::new(),
                closed_world,
            );
            let at = |loc| p.sm.offset_of(loc).expect("a place in a file").1 as usize;
            let rows = p.ast.written_refs.iter().filter(|(_, r)| {
                r.role == RefRole::Expr && src[at(r.range.lo)..].starts_with(name)
            });
            rows.map(|(id, _)| classifier.routes_of(id, true).err()).collect()
        })
        .unwrap()
    }

    /// WP-802: a call whose associated set Kiln marks as not whole is unknown before its
    /// routes are read, which name only what the lookup found. The friend, of a
    /// namespace that is not associated, is what makes Kiln set the mark. It stands for
    /// nothing if the move does not touch that namespace (WP-905).
    #[test]
    fn wp802_a_marked_associated_set_makes_the_routes_unknown() {
        for (place, friend, want) in [
            ("o", false, None),
            ("o", true, None),
            ("legacy", false, None),
            ("legacy", true, Some(Cause::RouteIncomplete)),
            ("acme", true, Some(Cause::RouteIncomplete)),
        ] {
            let friend = if friend {
                format!("friend int {place}::touch(const int &, ...);")
            } else {
                String::new()
            };
            let src = format!(
                "int touch(...); namespace {place} {{ int touch(const int &, ...); }} \
                 struct F {{ {friend} }}; int a = touch(F{{}});"
            );
            assert_eq!(reads(&src, "touch(F", 0, false), [want], "{place}: {friend}");
        }
    }

    /// In a closed world a touched place makes the routes unknown only if it holds a function
    /// of the name (`spec/migrate.md` §2.2, kind 7, item (8); WP-1006).
    #[test]
    fn a_touched_place_makes_the_routes_unknown_by_name() {
        let unknown = Some(Cause::RouteIncomplete);
        for (closed_world, other, want) in [
            (false, "", unknown),
            (true, "", None),
            (true, "struct check {};", None),
            (true, "int check(int);", unknown),
        ] {
            let src = format!(
                "template <class T> int check(void (T::*)()); \
                 namespace legacy {{ struct Node {{ void f(); void f() const; }}; {other} }} \
                 int a = check(&legacy::Node::f);"
            );
            let read = reads(&src, "check(&", 0, closed_world);
            assert_eq!(read, [want], "{closed_world}: {other}");
        }
    }

    /// WP-802: the same for the definition-time set of a dependent name. Marked by hand:
    /// no program is known whose set Kiln marks.
    #[test]
    fn wp802_a_marked_definition_set_makes_the_routes_unknown() {
        let src = "namespace legacy { struct S {}; int fn(S); \
                   template <class T> int g(T t) { return fn(t); } }";
        for (mark, want) in [(0, None), (FOUND_INCOMPLETE_UNMAPPED, Some(Cause::RouteIncomplete))] {
            assert_eq!(reads(src, "fn(t", mark, false), [want], "mark {mark}");
        }
    }

    /// The holder rule: the walk of an unrooted name starts at π of the holder;
    /// without one it fails closed as soon as a `need` of `S` or `M` reads it,
    /// rather than guess a side. Kiln gives every row of a parsed unit a holder
    /// (§18.2), so only a hand-built row reaches that arm (WP-248 FR3 N6; FR4
    /// N2).
    #[test]
    fn rq_holder_side_none_fails_closed() {
        const V: DeclId = DeclId::new(70);
        for side in [Side::M, Side::S] {
            assert_eq!(p0s(&[side], None, [Some(V)]), Err(NoHolder));
            assert_eq!(p0s(&[Side::Out, side], None, [Some(V); 2]), Err(NoHolder));
        }
        // `need(Out)` never reads it: no side is guessed.
        assert_eq!(p0s(&[Side::Out], None, [None]), Ok(Proposal::Keep));
        // A rooted name reads the root's side, not the holder's.
        let (c, a) = anchor(&[Some(Side::M)], &[Some(V)]);
        assert_eq!(
            p0(&[vec![vec![Event::Root]], c], Start::Holder(None), Some(&a), |_| false),
            Ok(Proposal::Reroot)
        );
        assert_eq!(
            p0s(&[Side::S], Some(Side::M), [Some(V)]),
            Ok(Proposal::Spell { side: Side::S, view: V })
        );
    }

    /// P0's outcome reads its found declarations as a set: `Split` for two sides
    /// the walk cannot both hold, in either order (`Out` included when the holder
    /// is on neither of the others' sides), `Keep` when every found side is `Out`
    /// or the holder's (design 253r §2.3 rows 2 and 5).
    #[test]
    fn rq_p0_found_sides_are_a_set() {
        const V: DeclId = DeclId::new(70);
        for (sides, holder) in [
            (&[Side::M, Side::S][..], Side::S),
            (&[Side::S, Side::M], Side::M),
            (&[Side::Out, Side::M], Side::S),
            (&[Side::M, Side::Out], Side::S),
            (&[Side::S, Side::Out], Side::M),
            (&[Side::M, Side::M, Side::S], Side::Out),
            (&[Side::S, Side::M, Side::M], Side::S),
            (&[Side::Out, Side::Out, Side::S], Side::M),
        ] {
            assert_eq!(p0s(sides, Some(holder), [Some(V); 3]), Ok(Proposal::Split), "{sides:?}");
        }
        assert_eq!(p0s(&[], Some(Side::S), []), Ok(Proposal::None));
        assert_eq!(p0s(&[Side::Out, Side::Out], Some(Side::M), [None, None]), Ok(Proposal::Keep));
        assert_eq!(p0s(&[Side::M, Side::M], Some(Side::M), [Some(V)]), Ok(Proposal::Keep));
        // Every need holds: `Out` beside the holder's side keeps, in either order.
        assert_eq!(p0s(&[Side::Out, Side::M], Some(Side::M), [Some(V); 2]), Ok(Proposal::Keep));
        assert_eq!(p0s(&[Side::S, Side::Out], Some(Side::S), [Some(V); 2]), Ok(Proposal::Keep));
        assert_eq!(
            p0s(&[Side::M, Side::M], Some(Side::Out), [Some(V), Some(V)]),
            Ok(Proposal::Spell { side: Side::M, view: V })
        );
    }

    /// The spell's view reads every view before deciding (§11.3, WP-248 FR4 F2):
    /// one declaration held by no namespace gives `None` whatever the order,
    /// also beside two different namespaces (review-248 d's three orders).
    #[test]
    fn rq_spell_view_order_independent() {
        const A: DeclId = DeclId::new(50);
        const B: DeclId = DeclId::new(60);
        for order in [
            [Some(A), Some(B), None],
            [None, Some(A), Some(B)],
            [Some(A), None, Some(B)],
            [Some(B), Some(A), None],
            [None, None, Some(A)],
            [Some(A), Some(A), None],
        ] {
            assert_eq!(spell_toward(Side::M, order), Proposal::None, "{order:?}");
        }
        for order in
            [[Some(A), Some(B), Some(B)], [Some(B), Some(A), Some(B)], [Some(B), Some(B), Some(A)]]
        {
            assert_eq!(spell_toward(Side::S, order), Proposal::ViewSplit, "{order:?}");
        }
    }

    /// The spell's view (§11.3, WP-248 FR3 F2): defined only when one namespace
    /// holds every found declaration, whatever their order; `ViewSplit` when two
    /// differ; `None` when one is held by no namespace.
    #[test]
    fn rq_spell_view_needs_one_namespace() {
        const A: DeclId = DeclId::new(50);
        const B: DeclId = DeclId::new(60);
        assert_eq!(
            spell_toward(Side::M, [Some(A), Some(A)]),
            Proposal::Spell { side: Side::M, view: A }
        );
        assert_eq!(spell_toward(Side::S, [Some(B)]), Proposal::Spell { side: Side::S, view: B });
        assert_eq!(spell_toward(Side::S, [Some(A), Some(B)]), Proposal::ViewSplit);
        assert_eq!(spell_toward(Side::S, [Some(B), Some(A)]), Proposal::ViewSplit);
        assert_eq!(spell_toward(Side::S, [Some(A), Some(A), Some(B)]), Proposal::ViewSplit);
        assert_eq!(spell_toward(Side::M, [Some(A), None]), Proposal::None);
        assert_eq!(spell_toward(Side::M, []), Proposal::None);
    }

    /// RQ-14: the anchor is the first component, from the leader, that does not
    /// name a namespace; a name whose every component does has none (195-Ka §3.1).
    /// Mutants: the anchor at the leader (the old rule), at the terminal.
    #[test]
    fn rq_name_anchor_of() {
        assert_eq!(anchor_of(&[false]), Some(0));
        assert_eq!(anchor_of(&[true, false]), Some(1));
        assert_eq!(anchor_of(&[true, true, false, false]), Some(2));
        assert_eq!(anchor_of(&[false, false, false]), Some(0));
        assert_eq!(anchor_of(&[true, false, true]), Some(1));
        assert_eq!(anchor_of(&[true]), None);
        assert_eq!(anchor_of(&[true, true]), None);
        assert_eq!(anchor_of(&[]), None);
    }

    /// RQ-14 (§11.1 "Anchor"): a name with no anchor ends in a using-directive's
    /// or a namespace alias's target, or in the namespace a `^^` names; any other
    /// role there is unclassified (RQ-2), never a default. Mutant W9: the check
    /// removed.
    #[test]
    fn rq_name_no_anchor_roles() {
        assert!(ends_in_namespace(RefRole::UsingDirective, false));
        assert!(ends_in_namespace(RefRole::NamespaceAlias, false));
        assert!(ends_in_namespace(RefRole::Nns, true));
        for role in [
            RefRole::Nns,
            RefRole::Expr,
            RefRole::Type,
            RefRole::Template,
            RefRole::UsingDecl,
            RefRole::Redecl,
            RefRole::Member,
            RefRole::Elaborated,
        ] {
            assert!(!ends_in_namespace(role, false), "{role:?}");
            assert!(role == RefRole::Nns || !ends_in_namespace(role, true), "{role:?}");
        }
    }

    /// RQ-14: a name's class, in the row order. L when the anchor is local, X
    /// when the name cannot be edited, D when the terminal declares, else the
    /// anchor's class (never the terminal's own: a member after the anchor is L
    /// and does not decide).
    #[test]
    fn rq_name_class_rules() {
        use RowClass::{A, D, L, N, O, T, X};
        for c in RowClass::ALL {
            assert_eq!(name_class(L, c == X, c == D), L, "{c:?}");
        }
        for anchor in [X, O, A, T, D, N] {
            assert_eq!(name_class(anchor, true, true), X, "{anchor:?}");
            assert_eq!(name_class(anchor, true, false), X, "{anchor:?}");
        }
        for anchor in [O, A, T, D, N] {
            assert_eq!(name_class(anchor, false, true), D, "{anchor:?}");
            assert_eq!(name_class(anchor, false, false), anchor, "{anchor:?}");
        }
    }

    /// RQ-14: a namespace among the found declarations has no side, so P0
    /// proposes nothing at it, whatever the other sides and their order.
    #[test]
    fn rq_p0_namespace_has_no_side() {
        const V: DeclId = DeclId::new(70);
        for sides in [
            &[None][..],
            &[None, Some(Side::M)],
            &[Some(Side::M), None],
            &[Some(Side::S), Some(Side::M), None],
            &[Some(Side::Out), None],
        ] {
            let (c, a) = anchor(sides, &[Some(V); 3][..sides.len()]);
            for holder in [Side::M, Side::S, Side::Out] {
                assert_eq!(
                    p0(std::slice::from_ref(&c), Start::Holder(Some(holder)), Some(&a), |_| false),
                    Ok(Proposal::None),
                    "{sides:?}"
                );
            }
        }
    }

    /// [`p0`] over hand-built components (the last one the anchor, whose found
    /// declarations are the `need`s of its routes, all held by `V`).
    fn p0e(components: &[Component], start: Start) -> Proposal {
        use Event::Need;
        const V: DeclId = DeclId::new(70);
        let last = components.last().expect("an anchor");
        let sides: Vec<Option<Side>> = last
            .iter()
            .map(|r| match r.last() {
                Some(&Need(s)) => Some(s),
                _ => None,
            })
            .collect();
        let a = AnchorFound { views: vec![Some(V); sides.len()], sides };
        p0(components, start, Some(&a), |_| false).expect("a holder")
    }

    fn spell(side: Side) -> Proposal {
        Proposal::Spell { side, view: DeclId::new(70) }
    }

    /// Design 253r §2.3 and §2.4, row by row, on hand-built events. `legacy::…`
    /// starts with the root's name (`Root`); a directive or alias is `Need(π)`
    /// then `Enter(denotes)`. Mutants W5 (an alias does not reset `cur`), W6
    /// (`denotes` always `S`) and W11 are killed here too, on events.
    #[test]
    fn rq_walk_keep_reroot_spell() {
        use Event::{Need, Root, Unseen};
        use Side::{M, Out, S};
        let h = |s| Start::Holder(Some(s));
        let root = || vec![vec![Root]];
        let need = |s| vec![vec![Need(s)]];
        let hop = |at, then| vec![vec![Need(at), Enter(then)]];
        // §2.3 row 1: some component unseen, whatever else holds.
        let unseen = || vec![vec![Unseen(Cause::RouteIncomplete)]];
        assert_eq!(p0e(&[root(), unseen(), need(S)], h(S)), Proposal::Unseen);
        assert_eq!(p0e(&[unseen(), need(Out)], h(Out)), Proposal::Unseen);
        // Row 2: alive as written. `legacy::f` with `f` staying or outside.
        assert_eq!(p0e(&[root(), need(S)], h(M)), Proposal::Keep);
        assert_eq!(p0e(&[root(), need(Out)], h(M)), Proposal::Keep);
        // Row 3: alive with the root respelled. `legacy::f`, `f` moving.
        assert_eq!(p0e(&[root(), need(M)], h(S)), Proposal::Reroot);
        // Row 4: the direct spelling. Unrooted `f` moving, held by a stayer.
        assert_eq!(p0e(&[need(M)], h(S)), spell(M));
        assert_eq!(p0e(&[need(S)], h(M)), spell(S));
        // §2.4 first hop stays, alive as written: keep (`p5`), wherever the found
        // declaration lives.
        assert_eq!(p0e(&[root(), hop(S, S), need(Out)], h(Out)), Proposal::Keep);
        // First hop moves, the rest alive: reroot (F1, `p2`, `p6`, `p11`).
        assert_eq!(p0e(&[root(), hop(M, Out), need(Out)], h(Out)), Proposal::Reroot);
        assert_eq!(p0e(&[root(), hop(M, M), need(M)], h(S)), Proposal::Reroot);
        assert_eq!(p0e(&[root(), hop(M, M), hop(M, M), need(M)], h(S)), Proposal::Reroot);
        // First hop stays, a later hop on the other side of what it denotes:
        // the direct name (`p4`, `p12`, `p7`).
        assert_eq!(p0e(&[root(), hop(S, S), need(M)], h(Out)), spell(M));
        assert_eq!(p0e(&[hop(Out, S), need(M)], h(Out)), spell(M));
        // First hop moves and the same: the direct name.
        assert_eq!(p0e(&[root(), hop(M, S), need(M)], h(Out)), spell(M));
        // An alias of the root's name denotes `S` as written: a mover through
        // it is spelled directly, never rerooted (no root on the walked name).
        assert_eq!(p0e(&[hop(Out, S), need(M)], h(M)), spell(M));
        // An unrooted name never reroots (§2.4 last line), even when `M` holds.
        assert_eq!(p0e(&[hop(M, M), need(M)], h(M)), Proposal::Keep);
        assert_eq!(p0e(&[hop(M, M), need(M)], h(S)), spell(M));
        // `spell_out` (`p8`, `p9`): a found declaration outside the root reached
        // through a hop on the other side.
        assert_eq!(p0e(&[hop(M, Out), need(Out)], h(S)), spell(Out));
        // Two selected declarations that demand two sides: split.
        assert_eq!(p0e(&[root(), vec![vec![Need(S)], vec![Need(M)]]], h(S)), Proposal::Split);
        // `::f` starts outside: a mover there is spelled.
        assert_eq!(p0e(&[need(M)], Start::Global), spell(M));
        assert_eq!(p0e(&[need(Out)], Start::Global), Proposal::Keep);
    }

    /// WP-398: an argument-dependent route enters the view of each entity that
    /// brings its namespace, then needs the found declaration there; it never
    /// reads the holder. The pasted `initializeDomPass(Registry)` at file scope
    /// (holder `Out`): the ordinary route through the directive and the route
    /// brought by `PassRegistry` (`S`) both hold, so it is kept. A route holds
    /// when every bringer does.
    ///
    /// WP-264 (`spec/migrate.md` §11.3, RQ-26): a selected route that dies at a
    /// bringer (`Bring`) does not kill an anchor another route holds, so the same
    /// call is kept when `PassRegistry` moves (before, it was spelled, and the
    /// pasted call refused `crossing`). It still dies alone, at a step, and beside
    /// a route that died otherwise; an unselected route's bringer (`Enter`) keeps
    /// the old rule.
    #[test]
    fn rq_walk_adl_route_from_bringer() {
        use Event::{Need, Shift};
        use Side::{M, Out, S};
        let h = |s| Start::Holder(Some(s));
        let adl = |bringers: &[Side], found| {
            bringers.iter().flat_map(|&b| [Bring(b), Need(found)]).collect::<Vec<_>>()
        };
        let unselected = |bringers: &[Side], found| {
            bringers.iter().flat_map(|&b| [Enter(b), Need(found)]).collect::<Vec<_>>()
        };
        let ordinary = vec![Need(Out), Enter(S), Need(S)];
        assert_eq!(p0e(&[vec![ordinary.clone(), adl(&[S], S)]], h(Out)), Proposal::Keep);
        assert_eq!(p0e(&[vec![adl(&[S], S)]], h(Out)), Proposal::Keep);
        assert_eq!(p0e(&[vec![adl(&[M], M)]], h(S)), Proposal::Keep);
        assert_eq!(p0e(&[vec![adl(&[Out], Out)]], h(M)), Proposal::Keep);
        // The bringer moves away from the staying callee: the ordinary route holds.
        assert_eq!(p0e(&[vec![ordinary.clone(), adl(&[M], S)]], h(Out)), Proposal::Keep);
        assert_eq!(p0e(&[vec![adl(&[M], S), ordinary.clone()]], h(Out)), Proposal::Keep);
        assert_eq!(p0e(&[vec![ordinary.clone(), adl(&[S, M], S)]], h(Out)), Proposal::Keep);
        // No other route holds: every bringer of the route must.
        assert_eq!(p0e(&[vec![adl(&[M], S)]], h(S)), spell(S));
        assert_eq!(p0e(&[vec![adl(&[S, M], S)]], h(S)), spell(S));
        assert_eq!(p0e(&[vec![adl(&[M, S], S)]], h(S)), spell(S));
        assert_eq!(p0e(&[vec![adl(&[M], S), adl(&[M], S)]], h(S)), spell(S));
        // The other route died otherwise: a `need` from the holder, or a directive.
        assert_eq!(p0e(&[vec![vec![Need(S)], adl(&[M], S)]], h(M)), spell(S));
        assert_eq!(p0e(&[vec![vec![Need(S)], adl(&[S], S)]], h(M)), spell(S));
        assert_eq!(
            p0e(&[vec![vec![Shift, Need(S)], ordinary.clone(), adl(&[M], S)]], h(S)),
            spell(S)
        );
        // A row that selected nothing reads its bringers as before.
        assert_eq!(p0e(&[vec![ordinary.clone(), unselected(&[M], S)]], h(Out)), spell(S));
        // A step never dismisses a dead route.
        assert_eq!(
            walk(&[vec![ordinary.clone(), adl(&[M], S)], vec![vec![Need(S)]]], h(Out), S, true),
            Ok(Walk::Dead(Death::Brought))
        );
        // A keep that holds only by dismissing a route dead at a bringer says
        // so: verify's rejection at its holder pins the bringer (§11.3).
        let past = |components: &[Component], start| {
            let o = oe(components, start);
            (o.proposal, o.past_bringer)
        };
        assert_eq!(past(&[vec![ordinary.clone(), adl(&[M], S)]], h(Out)), (Proposal::Keep, true));
        assert_eq!(past(&[vec![ordinary.clone(), adl(&[S], S)]], h(Out)), (Proposal::Keep, false));
        assert_eq!(past(&[vec![ordinary.clone()]], h(Out)), (Proposal::Keep, false));
        assert_eq!(past(&[vec![adl(&[M], S)]], h(S)), (spell(S), false));
        // In a bringer holder (verify rejected such a keep there), every
        // bringer must hold again: the call is spelled, as under WP-398.
        let held = |components: &[Component], start| {
            let o = oe_by(components, start, false);
            (o.proposal, o.past_bringer)
        };
        assert_eq!(held(&[vec![ordinary.clone(), adl(&[M], S)]], h(Out)), (spell(S), false));
        assert_eq!(held(&[vec![ordinary.clone(), adl(&[S], S)]], h(Out)), (Proposal::Keep, false));
    }

    /// `need(Out)` is alive whatever the view (mutant W11), and never reads the
    /// holder.
    #[test]
    fn rq_walk_need_out_always_alive() {
        use Event::{Need, Root};
        use Side::{M, Out, S};
        for start in [
            Start::Holder(Some(M)),
            Start::Holder(Some(S)),
            Start::Holder(Some(Out)),
            Start::Holder(None),
            Start::Global,
        ] {
            assert_eq!(
                walk(&[vec![vec![Need(Out)]]], start, S, true),
                Ok(Walk::Alive {
                    used_root: false,
                    cur: match start {
                        Start::Holder(h) => h,
                        Start::Global => Some(Out),
                    }
                }),
                "{start:?}"
            );
        }
        for rs in [M, S] {
            assert!(matches!(
                walk(&[vec![vec![Root]], vec![vec![Need(Out)]]], Start::Global, rs, true),
                Ok(Walk::Alive { used_root: true, .. })
            ));
        }
    }

    /// The combination of a component's routes is total (design 253r3 §6,
    /// RQ-26; replaces `rq_walk_two_routes_must_agree`): unseen, then a step's
    /// disagreement (`step_disagree`), then dead, then alive; an anchor's alive
    /// routes are not compared (mutants X1, X2, X3).
    #[test]
    fn rq_walk_step_combination_is_total() {
        use Event::{Exposed, Need};
        use Side::{M, Out, S};
        // Design 253r3 §6: each route is run from the same `cur` (here `M`) and
        // the component takes the first row that matches. Every list of one to
        // three results over Alive(S), Alive(M), Alive(Out), Dead, Unseen, as a
        // step and as an anchor.
        #[derive(Clone, Copy, Debug, PartialEq)]
        enum R {
            AS,
            AM,
            AOut,
            Dead,
            Unseen,
        }
        let events = |r: R| match r {
            R::AS => vec![Enter(S)],
            R::AM => vec![Need(M)],
            R::AOut => vec![Enter(Out)],
            R::Dead => vec![Need(S)],
            R::Unseen => vec![Exposed(Cause::StepPaths)],
        };
        let all = [R::AS, R::AM, R::AOut, R::Dead, R::Unseen];
        let mut lists: Vec<Vec<R>> = all.iter().map(|&a| vec![a]).collect();
        for _ in 0..2 {
            let longer: Vec<Vec<R>> = lists
                .iter()
                .filter(|l| l.len() == lists.last().map_or(0, Vec::len))
                .flat_map(|l| {
                    all.iter().map(move |&a| {
                        let mut l = l.clone();
                        l.push(a);
                        l
                    })
                })
                .collect();
            lists.extend(longer);
        }
        assert_eq!(lists.len(), 5 + 25 + 125);
        let h = Start::Holder(Some(M));
        for list in &lists {
            let component: Component = list.iter().map(|&r| events(r)).collect();
            let views: Vec<Side> = list
                .iter()
                .filter_map(|r| match r {
                    R::AS => Some(S),
                    R::AM => Some(M),
                    R::AOut => Some(Out),
                    R::Dead | R::Unseen => None,
                })
                .collect();
            let unseen = list.contains(&R::Unseen);
            let disagree = views.windows(2).any(|w| w[0] != w[1]);
            let dead = list.contains(&R::Dead);
            for anchored in [false, true] {
                let want = if unseen {
                    Walk::Unseen(Cause::StepPaths)
                } else if !anchored && disagree {
                    Walk::Unseen(Cause::StepDisagree)
                } else if dead {
                    Walk::Dead(Death::Need)
                } else if anchored {
                    Walk::Alive { used_root: false, cur: Some(M) }
                } else {
                    Walk::Alive { used_root: false, cur: Some(views[0]) }
                };
                assert_eq!(
                    walk(std::slice::from_ref(&component), h, S, anchored),
                    Ok(want),
                    "{list:?} anchored {anchored}"
                );
            }
        }
    }

    /// The order inside the total combination (design 253r3 §6): the first
    /// unseen route's cause and the first dead route's death, in Kiln's route
    /// order; a disagreement beside a dead route; a step before an anchor, the
    /// view restored between routes, the root and `Enter` (mutants X2, X3).
    #[test]
    fn rq_walk_step_combination_order() {
        use Event::{Exposed, Need, Udir};
        use Side::{M, Out, S};
        let h = Start::Holder(Some(M));
        // Rule 1 reads the first unseen route's cause, rule 3 the first dead
        // route's death, in Kiln's route order.
        let two_unseen =
            vec![vec![Need(S)], vec![Exposed(Cause::StepMulti)], vec![Exposed(Cause::StepPaths)]];
        assert_eq!(walk(&[two_unseen], h, S, false), Ok(Walk::Unseen(Cause::StepMulti)));
        let two_dead = vec![vec![Need(M)], vec![Udir(S)], vec![Need(S)]];
        assert_eq!(walk(&[two_dead], h, S, false), Ok(Walk::Dead(Death::Directive(0))));
        // A dead route beside two alive ones that disagree is a disagreement.
        assert_eq!(
            walk(&[vec![vec![Need(S)], vec![Need(M)], vec![Enter(S)]]], h, S, false),
            Ok(Walk::Unseen(Cause::StepDisagree))
        );
        // A step before an anchor still is compared; `cur` is restored between
        // routes; the root sets the view for what follows, an `Enter` resets it.
        let s = Start::Holder(Some(S));
        assert_eq!(
            walk(
                &[vec![vec![Need(S), Enter(M)], vec![Need(S), Enter(S)]], vec![vec![Need(Out)]]],
                s,
                S,
                true
            ),
            Ok(Walk::Unseen(Cause::StepDisagree))
        );
        assert_eq!(
            walk(&[vec![vec![Need(S), Enter(M)], vec![Need(S), Enter(M)]]], s, S, false),
            Ok(Walk::Alive { used_root: false, cur: Some(M) })
        );
        assert_eq!(
            walk(
                &[vec![vec![Event::Root]], vec![vec![Need(M), Enter(S)]], vec![vec![Need(S)]]],
                s,
                M,
                true
            ),
            Ok(Walk::Alive { used_root: true, cur: Some(S) })
        );
        assert_eq!(
            walk(
                &[vec![vec![Event::Root]], vec![vec![Need(M), Enter(S)]], vec![vec![Need(M)]]],
                s,
                M,
                true
            ),
            Ok(Walk::Dead(Death::Need))
        );
    }

    /// [`outcome`] over hand-built components, the last one the anchor (as
    /// [`p0e`]).
    fn oe(components: &[Component], start: Start) -> Outcome {
        oe_by(components, start, true)
    }

    /// [`oe`], with `dismiss` as for a name in a bringer holder when false.
    fn oe_by(components: &[Component], start: Start, dismiss: bool) -> Outcome {
        use Event::Need;
        const V: DeclId = DeclId::new(70);
        let last = components.last().expect("an anchor");
        let sides: Vec<Option<Side>> = last
            .iter()
            .map(|r| match r.last() {
                Some(&Need(s)) => Some(s),
                _ => None,
            })
            .collect();
        let a = AnchorFound { views: vec![Some(V); sides.len()], sides };
        outcome(components, start, Some(&a), dismiss, |_| false).expect("a holder")
    }

    /// Design 253r2 §3 (mutants M3, M4), as ruled for fix round 2 phase B:
    /// `denotes` reads a target walk only when it is alive as written, and then
    /// its view. A dead target is `unseen` (`alias_dead`) in every position:
    /// through the root's name (`M2 = legacy::L` with `L` a moving alias, `a1`;
    /// `L2 = ::legacy::L`, `a1b`), relative, or an alias at `Out`/`S` naming an
    /// alias at `M`. An unseen target (an exposed step, a static unseen) passes
    /// its own cause. There is no "passes through the root" arm: a target
    /// through the root is `S` because the root's name sets the view. The rule's
    /// other rows (no rows, a cycle, a target that is not a namespace) are the
    /// reader's and give `alias_dead` before any walk.
    #[test]
    fn rq_denotes_dead_or_unseen_target_is_unseen() {
        use Event::{Exposed, Need, Root, Unseen};
        use Side::{M, Out, S};
        const DEAD: Result<Side, Cause> = Err(Cause::AliasDead);
        let at = |s| Start::Holder(Some(s));
        let d = |components: &[Component], start| denoted(walk(components, start, S, false));
        // Alive as written: the view the walk ends in.
        assert_eq!(d(&[vec![vec![Root]], vec![vec![]]], Start::Global), Ok(S));
        assert_eq!(d(&[vec![vec![Root]], vec![vec![]]], at(M)), Ok(S));
        assert_eq!(d(&[vec![vec![]]], at(M)), Ok(M));
        assert_eq!(d(&[vec![vec![Need(M), Enter(M)]]], at(M)), Ok(M));
        assert_eq!(d(&[vec![vec![Root]], vec![vec![Need(S), Enter(S)]]], at(Out)), Ok(S));
        // `a1`: `M2 = legacy::L`, `L` an alias in a moving opening: dead through
        // the root (M3 returned `S`; M4 the dead walk's last view, `S`).
        assert_eq!(d(&[vec![vec![Root]], vec![vec![Need(M), Enter(M)]]], at(Out)), DEAD);
        // `a1b`: `L2 = ::legacy::L` inside the moving opening: the same.
        assert_eq!(d(&[vec![vec![Root]], vec![vec![Need(M), Enter(M)]]], Start::Global), DEAD);
        // A relative target whose hop is on the other side.
        assert_eq!(d(&[vec![vec![Need(S), Enter(S)]]], at(M)), DEAD);
        // An alias at `Out` or `S` naming an alias at `M`.
        assert_eq!(d(&[vec![vec![Need(M), Enter(M)]]], at(Out)), DEAD);
        assert_eq!(d(&[vec![vec![Need(M), Enter(M)]]], at(S)), DEAD);
        // An alias at `M` naming `::legacy::X` with `X` staying denotes `S`.
        assert_eq!(d(&[vec![vec![Root]], vec![vec![]]], at(M)), Ok(S));
        // Unseen, with the target's own cause: an exposed step from `M`
        // (`namespace L = a;` in a moving opening before Kiln K-g), a static
        // unseen; an exposed step from `S` is read.
        let exposed = vec![vec![Exposed(Cause::StepMulti)]];
        assert_eq!(d(std::slice::from_ref(&exposed), at(M)), Err(Cause::StepMulti));
        assert_eq!(d(std::slice::from_ref(&exposed), at(S)), Ok(S));
        assert_eq!(
            d(&[vec![vec![Unseen(Cause::RouteIncomplete)]]], at(S)),
            Err(Cause::RouteIncomplete)
        );
        assert_eq!(denoted(Err(NoHolder)), DEAD);
        // Through a parsed alias: the name reading it is `unseen` with cause
        // `alias_dead` (the reader's `Need(π), Unseen(alias_dead)`).
        let o =
            oe(&[vec![vec![Need(Out), Unseen(Cause::AliasDead)]], vec![vec![Need(S)]]], at(Out));
        assert_eq!((o.proposal, o.unseen), (Proposal::Unseen, Some(Cause::AliasDead)));
    }

    /// Design 253r2 §2.2, §2.4 (mutants M7, M8): `Exposed` is unseen, with its
    /// cause, only when reached with `cur == M`; from `S` or `Out` it is
    /// nothing. It is read where it is reached: after the root's name it reads
    /// the root's side, so `W(name, M)` can be unseen where `W(name, S)` is not,
    /// and then P0 is `unseen` when `W(name, S)` is dead (§2.6 row 1).
    #[test]
    fn rq_walk_exposed_only_from_m() {
        use Event::{Exposed, Need, Root};
        use Side::{M, Out, S};
        let h = |s| Start::Holder(Some(s));
        let step = |c| vec![vec![Exposed(c)]];
        for c in [Cause::StepMulti, Cause::StepPaths] {
            assert_eq!(walk(&[step(c), vec![vec![Need(M)]]], h(M), S, true), Ok(Walk::Unseen(c)));
            for s in [S, Out] {
                assert_eq!(
                    walk(&[step(c), vec![vec![Need(s)]]], h(s), S, true),
                    Ok(Walk::Alive { used_root: false, cur: Some(s) })
                );
            }
        }
        // `a::gm()` in a moving opening, `a` a namespace under the root:
        // `unseen` (`step_multi`); from a staying holder, `keep`.
        let o = oe(&[step(Cause::StepMulti), vec![vec![Need(M)]]], h(M));
        assert_eq!((o.proposal, o.unseen), (Proposal::Unseen, Some(Cause::StepMulti)));
        assert_eq!(p0e(&[step(Cause::StepMulti), vec![vec![Need(S)]]], h(S)), Proposal::Keep);
        // With no holder an exposed step fails closed rather than guess.
        assert_eq!(walk(&[step(Cause::StepMulti)], Start::Holder(None), S, false), Err(NoHolder));
        // After the root's name: read with `root_side`. `legacy::q::a::f` from a
        // staying holder, `f` moving: `W(S)` dead, `W(M)` reaches the exposed
        // step at `M`: `unseen`, not `reroot`.
        let name = [vec![vec![Root]], step(Cause::StepPaths), vec![vec![Need(M)]]];
        assert_eq!(walk(&name, h(S), S, true), Ok(Walk::Dead(Death::Need)));
        assert_eq!(walk(&name, h(S), M, true), Ok(Walk::Unseen(Cause::StepPaths)));
        let o = oe(&name, h(S));
        assert_eq!((o.proposal, o.unseen), (Proposal::Unseen, Some(Cause::StepPaths)));
        // `W(S)` alive keeps whatever `W(M)` would say.
        let name = [vec![vec![Root]], step(Cause::StepPaths), vec![vec![Need(S)]]];
        assert_eq!(p0e(&name, h(M)), Proposal::Keep);
    }

    /// Design 253r2 §2.1 C4, §2.2 (mutants M5, M6 on events): `Shift` is dead
    /// wherever it is reached, at a directive, so an unqualified name through a
    /// directive at `M` that denotes `S` (`sh`, `sv`) is spelled directly and
    /// counted as a hold gap (§2.6); without it the walk would enter `S` and
    /// keep. A qualified component through the same directive carries no
    /// `Shift` (C4 is for unqualified lookup): it is walked.
    #[test]
    fn rq_walk_shift_is_dead() {
        use Event::{Need, Shift, Udir};
        use Side::{M, Out, S};
        let h = |s| Start::Holder(Some(s));
        for start in [h(M), h(S), h(Out), Start::Global] {
            assert_eq!(
                walk(&[vec![vec![Shift]], vec![vec![Need(Out)]]], start, S, true),
                Ok(Walk::Dead(Death::Directive(0)))
            );
        }
        // `sv`: `v` through `using namespace ::legacy::q::det;` at `M`, found
        // `det::v` on `S`, held at `M`.
        let shifted = [vec![vec![Udir(M), Shift, Enter(S), Need(S)]]];
        let o = oe(&shifted, h(M));
        assert_eq!(o.proposal, Proposal::Spell { side: S, view: DeclId::new(70) });
        assert_eq!((o.unseen, o.died_at_directive), (None, Some(0)));
        // The same route without `Shift` keeps (M5's wrong answer).
        assert_eq!(p0e(&[vec![vec![Udir(M), Enter(S), Need(S)]]], h(M)), Proposal::Keep);
        // A directive's own `need` failing is a death at a directive too.
        let o = oe(&[vec![vec![Udir(S), Enter(Out), Need(Out)]]], h(M));
        assert_eq!(o.proposal, Proposal::Spell { side: Out, view: DeclId::new(70) });
        assert_eq!(o.died_at_directive, Some(0));
        // A found declaration's `need` failing is not.
        assert_eq!(oe(&[vec![vec![Need(S)]]], h(M)).died_at_directive, None);
    }

    /// Design 253r2 §2.6, §8 (renamed from FR1's `…_is_unseen`): an unqualified
    /// name whose walk dies at a written directive's `need` (the directive under
    /// the root on a side other than the view the walk is in) is spelled
    /// directly, not `unseen`, and is a hold gap (the survey counts
    /// `died_at_directive == Some(0)` on an unqualified leader as
    /// `m4.rq.hold_gap_udir`).
    #[test]
    fn rq_unqualified_udir_other_side_is_dead_and_counted() {
        use Event::{Need, Udir};
        use Side::{M, Out, S};
        let h = |s| Start::Holder(Some(s));
        for (link, holder) in [(S, M), (M, S), (M, Out), (S, Out)] {
            let o = oe(&[vec![vec![Udir(link), Enter(Out), Need(Out)]]], h(holder));
            assert_eq!(o.proposal, Proposal::Spell { side: Out, view: DeclId::new(70) });
            assert_eq!((o.unseen, o.died_at_directive), (None, Some(0)), "{link:?} {holder:?}");
        }
        // On the holder's side, or outside the root, it holds.
        for (link, holder) in [(S, S), (M, M), (Out, M), (Out, S)] {
            let o = oe(&[vec![vec![Udir(link), Enter(Out), Need(Out)]]], h(holder));
            assert_eq!((o.proposal, o.died_at_directive), (Proposal::Keep, None));
        }
    }

    /// Design 253r2 §2.2, §2.3 (mutant M11's walk half): every route of the
    /// anchor must hold; one route that dies at its directive kills the walk
    /// whichever order the routes come in (the parsed shape has no fold
    /// basis: `rq_walk_every_selected_route_is_read`).
    #[test]
    fn rq_walk_anchor_every_route_must_hold() {
        use Event::{Need, Udir};
        use Side::{M, Out, S};
        let holds = vec![Udir(S), Enter(Out), Need(Out)];
        let dies = vec![Udir(M), Enter(Out), Need(Out)];
        for routes in [vec![holds.clone(), dies.clone()], vec![dies, holds]] {
            let o = oe(&[routes], Start::Holder(Some(S)));
            assert_eq!(o.proposal, Proposal::Spell { side: Out, view: DeclId::new(70) });
        }
    }

    /// Design 253r proofs `p8`, `p9` (hand-built: no fold basis lets the
    /// holder and the directive part, the S4 hold ties them; parsed,
    /// `rq_route_unqualified_udir_held_caller_keeps`): unqualified `f(1)`
    /// found outside the root through one directive under the root. `p8`: the
    /// holder moves, the directive stays; `p9`: the mirror. Each walk dies at
    /// the directive: the direct spelling `spell_out x`.
    #[test]
    fn rq_route_unqualified_udir_stays_holder_moves() {
        use Event::{Need, Udir};
        use Side::{M, Out, S};
        let o = oe(&[vec![vec![Udir(S), Enter(Out), Need(Out)]]], Start::Holder(Some(M)));
        assert_eq!(o.proposal, Proposal::Spell { side: Out, view: DeclId::new(70) });
        assert_eq!((o.unseen, o.died_at_directive), (None, Some(0)));
    }

    /// See `rq_route_unqualified_udir_stays_holder_moves` (`p9`).
    #[test]
    fn rq_route_unqualified_udir_moves_holder_stays() {
        use Event::{Need, Udir};
        use Side::{M, Out, S};
        let o = oe(&[vec![vec![Udir(M), Enter(Out), Need(Out)]]], Start::Holder(Some(S)));
        assert_eq!(o.proposal, Proposal::Spell { side: Out, view: DeclId::new(70) });
        assert_eq!((o.unseen, o.died_at_directive), (None, Some(0)));
    }

    /// Design 253r §6, 253r2 §2.3 (W8): a component whose route set Kiln marks
    /// incomplete is `unseen` (`route_incomplete`), never `keep`, wherever it
    /// stands in the name and whatever the rest of the walk would say.
    #[test]
    fn rq_route_incomplete_is_unseen() {
        use Event::{Need, Root, Unseen};
        use Side::{M, S};
        assert_eq!(route_set_unseen(true, false), Some(Cause::RouteIncomplete));
        let gap = vec![vec![Unseen(Cause::RouteIncomplete)]];
        for comps in [
            vec![gap.clone()],
            vec![vec![vec![Root]], gap.clone()],
            vec![gap.clone(), vec![vec![Need(S)]]],
        ] {
            let o = oe(&comps, Start::Holder(Some(M)));
            assert_eq!(o.proposal, Proposal::Unseen, "{comps:?}");
            assert_eq!(o.unseen, Some(Cause::RouteIncomplete), "{comps:?}");
        }
    }

    /// Design 253r2 §2.2: a namespace outside the root sets the view to `Out`
    /// (the reader's `Enter(Out)`), so a step after it is read from `Out`: an
    /// exposed step there is not unseen although the holder moves.
    #[test]
    fn rq_walk_namespace_outside_root_sets_out() {
        use Event::{Exposed, Need};
        use Side::{M, Out};
        let h = Start::Holder(Some(M));
        let x = vec![vec![Enter(Out)]];
        let a = vec![vec![Exposed(Cause::StepPaths)]];
        assert_eq!(
            walk(&[x.clone(), a.clone(), vec![vec![Need(Out)]]], h, Out, true),
            Ok(Walk::Alive { used_root: false, cur: Some(Out) })
        );
        // Without it the view would still be the holder's.
        assert_eq!(
            walk(&[vec![vec![]], a, vec![vec![Need(Out)]]], h, Out, true),
            Ok(Walk::Unseen(Cause::StepPaths))
        );
        assert_eq!(walk(&[x], h, Out, false), Ok(Walk::Alive { used_root: false, cur: Some(Out) }));
    }

    /// Design 253r2 §2.2, the placement check: π and the namespace holding a
    /// declaration on the route must agree (π `Out` exactly when the holding
    /// namespace is not under the root); where they part the component is
    /// `unseen` (`placement`), first in the walk, whatever else holds.
    #[test]
    fn rq_placement_view_mismatch_is_unseen() {
        use Event::{Need, Root, Unseen};
        use Side::{M, Out, S};
        assert!(placement_agrees(Out, false));
        assert!(placement_agrees(S, true));
        assert!(placement_agrees(M, true));
        assert!(!placement_agrees(Out, true));
        assert!(!placement_agrees(S, false));
        assert!(!placement_agrees(M, false));
        let o = oe(
            &[vec![vec![Root]], vec![vec![Unseen(Cause::Placement)], vec![Need(S)]]],
            Start::Holder(Some(S)),
        );
        assert_eq!((o.proposal, o.unseen), (Proposal::Unseen, Some(Cause::Placement)));
        // The first unseen event names the cause.
        let o = oe(
            &[vec![vec![Unseen(Cause::AliasDead)]], vec![vec![Unseen(Cause::Placement)]]],
            Start::Holder(Some(M)),
        );
        assert_eq!(o.unseen, Some(Cause::AliasDead));
    }

    /// Design 253r2 §2.4 (mutant M9): a step is exposed when its routes are
    /// not an exhaustive set: (a) read from the first-path record of an
    /// unqualified lookup (`step_multi`); (b) a `Qualified` set with a written
    /// directive step on some route (`step_paths`). A route set otherwise is
    /// not.
    #[test]
    fn rq_step_exposure_rule() {
        assert_eq!(exposure(true, false), Some(Cause::StepMulti));
        assert_eq!(exposure(false, true), Some(Cause::StepPaths));
        assert_eq!(exposure(false, false), None);
    }

    /// Design 253r2 §2.3: a route set Kiln marks incomplete or ambiguous is
    /// `unseen` (`route_incomplete`).
    #[test]
    fn rq_route_ambiguous_set_is_unseen() {
        assert_eq!(route_set_unseen(false, true), Some(Cause::RouteIncomplete));
        assert_eq!(route_set_unseen(true, false), Some(Cause::RouteIncomplete));
        assert_eq!(route_set_unseen(true, true), Some(Cause::RouteIncomplete));
        assert_eq!(route_set_unseen(false, false), None);
    }

    /// A record that found [`ROUTED`] once, without a step.
    fn definition_only((site, base): (DefOnlySite, DependentBaseAnswer)) -> DefOnlyRoutes {
        let route = DefOnlyRoute { found: ROUTED, scope: ENTITY, steps: Box::default() };
        DefOnlyRoutes {
            site,
            object_dependent_base: base,
            complete: true,
            ambiguous: false,
            routes: Box::new([route]),
        }
    }

    /// The records that may be proposed: the current instantiation, whatever Kiln says
    /// of its bases, and an object of a local or a member class without a dependent base.
    const PROPOSABLE: [(DefOnlySite, DependentBaseAnswer); 4] = [
        (DefOnlySite::DependentBase, DependentBaseAnswer::Yes),
        (DefOnlySite::DependentBase, DependentBaseAnswer::No),
        (DefOnlySite::DependentBase, DependentBaseAnswer::Unknown),
        (DefOnlySite::TemplatedClass, DependentBaseAnswer::No),
    ];

    /// What the definition context found is read for a proposal at these records and at
    /// no other (Kiln `spec/ast.md` §18.16.9). A base that Kiln cannot tell counts as a
    /// dependent one. "Can hide" is by the front end's binding; Clang's differs for some
    /// objects of the current instantiation ([`proposable`]).
    #[test]
    fn wp630_definition_only_routes_are_proposed_where_no_base_can_hide_the_name() {
        for site in DefOnlySite::ALL {
            for base in DependentBaseAnswer::ALL {
                let read = definition_routes(&definition_only((site, base)), |_| false);
                let may = PROPOSABLE.contains(&(site, base));
                assert_eq!(read.is_some(), may, "{site:?} {base:?}");
                let Some(read) = read else { continue };
                let Read::Namespace { routes, exposure: None, selected: false } = read else {
                    panic!("{site:?} {base:?}")
                };
                assert_eq!(routes.iter().map(|r| r.0).collect::<Vec<_>>(), [ROUTED], "{site:?}");
            }
        }
    }

    /// Kiln could not compute a route exactly. It lists none then; a listed one
    /// changes nothing.
    #[test]
    fn wp630_incomplete_definition_only_routes_give_no_proposal() {
        for record in PROPOSABLE {
            let listed = DefOnlyRoutes { complete: false, ..definition_only(record) };
            let none = DefOnlyRoutes { routes: Box::default(), ..listed.clone() };
            for set in [listed, none] {
                assert!(definition_routes(&set, |_| false).is_none(), "{set:?}");
            }
        }
    }

    /// An ambiguous lookup named no single declaration, and an empty record none.
    #[test]
    fn wp630_ambiguous_definition_only_routes_give_no_proposal() {
        for record in PROPOSABLE {
            let ambiguous = DefOnlyRoutes { ambiguous: true, ..definition_only(record) };
            let empty = DefOnlyRoutes { routes: Box::default(), ..definition_only(record) };
            for set in [ambiguous, empty] {
                assert!(definition_routes(&set, |_| false).is_none(), "{set:?}");
            }
        }
    }

    /// Design 253r2 §2.3: a component looked up in a namespace or after `::`
    /// that found something and has no route set is `unseen` (`route_missing`,
    /// a Kiln defect); one after a specifier whose anchor is not local is
    /// `unseen` (`specifier`); an unqualified one goes to the first-path record.
    #[test]
    fn rq_route_missing_on_qualified_component_is_unseen() {
        use Lookup::{Namespace, Specifier, Unqualified};
        assert_eq!(not_in_scope_unseen(Namespace, true, false), Some(Cause::RouteMissing));
        assert_eq!(not_in_scope_unseen(Namespace, false, false), None);
        assert_eq!(not_in_scope_unseen(Specifier, true, false), Some(Cause::Specifier));
        assert_eq!(not_in_scope_unseen(Specifier, true, true), None);
        for found in [false, true] {
            for local in [false, true] {
                assert_eq!(not_in_scope_unseen(Unqualified, found, local), None);
            }
        }
    }

    /// Design 253r2 §2.3: a first-path record Kiln fails closed is `unseen`
    /// (`path_fail_closed`), whatever the link says.
    #[test]
    fn rq_route_path_fail_closed_is_unseen() {
        for link in [None, Some(DeclId::new(5))] {
            assert_eq!(first_path_steps(FirstPath::FailClosed, link), Err(Cause::PathFailClosed));
        }
    }

    /// Design 253r2 §2.3, guards G1 and G2 (mutant M12): the first-path record
    /// and Kiln's `using_directive` link must agree. No path while the link
    /// names a written directive (G1), or a path without that directive (G2), is
    /// `unseen` (`record_disagree`), never a choice between them; the implicit
    /// directive of an unnamed namespace is not a written link, so the caller
    /// passes none for it and the path is read whole (`un`).
    #[test]
    fn rq_route_record_disagreement_is_unseen() {
        let (x, a2, unnamed) = (DeclId::new(1), DeclId::new(2), DeclId::new(3));
        // G1.
        assert_eq!(first_path_steps(FirstPath::Absent, Some(x)), Err(Cause::RecordDisagree));
        assert_eq!(first_path_steps(FirstPath::Absent, None), Ok(Vec::new()));
        // G2: the link is the innermost directive, which the path must hold.
        let path = [a2, x];
        assert_eq!(first_path_steps(FirstPath::Complete(&path), Some(x)), Ok(vec![a2, x]));
        assert_eq!(
            first_path_steps(FirstPath::Complete(&path), Some(DeclId::new(9))),
            Err(Cause::RecordDisagree)
        );
        assert_eq!(
            first_path_steps(FirstPath::Complete(&[a2]), Some(x)),
            Err(Cause::RecordDisagree)
        );
        // `un`: `[legacy→x, x→(unnamed) implicit]` with the link naming the
        // implicit directive (Kiln K-j): no written link, the whole path is read.
        let un = [x, unnamed];
        assert_eq!(first_path_steps(FirstPath::Complete(&un), None), Ok(vec![x, unnamed]));
    }

    /// RQ-23 (design 253r3 §2.3): outside its tests, `rows.rs` reads no resolved
    /// alias target, Kiln's `using_target` once (to identify the implicit
    /// directive of an unnamed namespace, row 7 of 253r3 §2.2's table) and
    /// `strip_shadow` once (a key into Kiln's per-candidate first-path record,
    /// row 8). A change that needs another read changes a count and must argue
    /// it against the table in review (mutant E1).
    #[test]
    fn rq_inv_rows_reads_no_resolved_target() {
        let text = include_str!("rows.rs");
        let code = &text[..text.find("#[cfg(test)]\nmod tests {").expect("the tests module")];
        let count = |needle: &str| code.matches(needle).count();
        assert_eq!(count(concat!("resolve_", "alias(")), 0);
        assert_eq!(count(concat!("using_", "target(")), 1);
        assert_eq!(count(concat!("strip_", "shadow(")), 1);
    }

    /// `denotes` (design 253r3 §3's table): the walk of a target name `T` as
    /// written, started at π(d) (here `M`, or `S`), or at `Out` after `::`;
    /// its events, and what `denotes` reads from them. Rows 11 (a splice, a
    /// cycle, no rows) are `denotes`' own, before any walk: the parsed
    /// `rq_denotes_dead_target_positions` and `rq_route_cycle_is_first_path`.
    #[test]
    fn rq_denotes_table() {
        use Event::{Exposed, Need, Root, Shift, Udir, Unseen};
        use Side::{M, Out, S};
        const DEAD: Result<Side, Cause> = Err(Cause::AliasDead);
        let d = |components: &[Component], start| denoted(walk(components, start, S, false));
        let at = |s| Start::Holder(Some(s));
        // 1: a namespace outside the root by its own name (`x`, `::x`, `q::x`).
        assert_eq!(d(&[vec![vec![Enter(Out)]]], at(M)), Ok(Out));
        assert_eq!(d(&[vec![vec![Enter(Out)]]], Start::Global), Ok(Out));
        assert_eq!(d(&[vec![vec![Enter(Out)]], vec![vec![Enter(Out)]]], at(S)), Ok(Out));
        // 2: through an alias declared outside the root (`need(Out)`, then what it denotes).
        assert_eq!(d(&[vec![vec![Need(Out), Enter(Out)]]], at(M)), Ok(Out));
        // 3: a root alias on side h, found from h: what it denotes.
        assert_eq!(d(&[vec![vec![Need(M), Enter(Out)]]], at(M)), Ok(Out));
        assert_eq!(d(&[vec![vec![Need(S), Enter(Out)]]], at(S)), Ok(Out));
        // 4: the same alias on the other side: dead as written (e1, e2, e4, d8).
        assert_eq!(d(&[vec![vec![Need(S), Enter(Out)]]], at(M)), DEAD);
        assert_eq!(d(&[vec![vec![Need(M), Enter(Out)]]], at(S)), DEAD);
        // 5: through the root's name, the alias staying (d7).
        assert_eq!(d(&[vec![vec![Root]], vec![vec![Need(S), Enter(Out)]]], at(M)), Ok(Out));
        // 6: the alias moving (from any start); `w::AL` from a staying holder with
        // `legacy::w::AL` moving (e5).
        assert_eq!(d(&[vec![vec![Root]], vec![vec![Need(M), Enter(Out)]]], at(M)), DEAD);
        assert_eq!(d(&[vec![vec![]], vec![vec![Need(M), Enter(Out)]]], at(S)), DEAD);
        // 7: the leader found through a written directive `d2` in the root (d5):
        // dead when π(d2) is the other side, or on `Shift`; else it continues.
        assert_eq!(d(&[vec![vec![Udir(S), Enter(S), Need(S), Enter(Out)]]], at(M)), DEAD);
        assert_eq!(d(&[vec![vec![Udir(M), Shift, Enter(S), Need(S), Enter(Out)]]], at(M)), DEAD);
        assert_eq!(d(&[vec![vec![Udir(M), Enter(M), Need(M), Enter(Out)]]], at(M)), Ok(Out));
        // 8: through an inline namespace of the root: transparent, as rows 3, 4 (d6).
        assert_eq!(d(&[vec![vec![Need(S), Enter(Out)]]], at(M)), DEAD);
        // 9: a non-root namespace under the root, relative (`h`) or through the root (`S`).
        assert_eq!(d(&[vec![vec![]]], at(M)), Ok(M));
        assert_eq!(d(&[vec![vec![Root]], vec![vec![]]], at(M)), Ok(S));
        // 10: the root.
        assert_eq!(d(&[vec![vec![Root]]], Start::Global), Ok(S));
        // 12: a component unseen statically, exposed from `M`, or whose routes
        // disagree: its own cause.
        assert_eq!(
            d(&[vec![vec![Unseen(Cause::RouteIncomplete)]]], at(M)),
            Err(Cause::RouteIncomplete)
        );
        assert_eq!(d(&[vec![vec![Exposed(Cause::StepMulti)]]], at(M)), Err(Cause::StepMulti));
        assert_eq!(
            d(&[vec![vec![Need(M)], vec![Need(M), Enter(S)]]], at(M)),
            Err(Cause::StepDisagree)
        );
    }

    /// Exposure (design 253r3 §2.2 row 2): an alias found on an exposed step is
    /// exposed whatever it denotes; a namespace under the root (not the root) is;
    /// the root and a namespace outside it, found as themselves, are not; nor is
    /// anything else (mutant X4 on a parsed unit:
    /// `rq_step_exposure_alias_of_outside_namespace`).
    #[test]
    fn rq_step_exposure_any_alias() {
        assert!(exposes(FoundKind::Alias));
        assert!(exposes(FoundKind::InnerNamespace));
        assert!(!exposes(FoundKind::RootNamespace));
        assert!(!exposes(FoundKind::OutsideNamespace));
        assert!(!exposes(FoundKind::Other));
    }

    /// `carried` (design 253r3 §4): every outcome, with and without a claim
    /// site; no name, two names; a name with no outcome to give (a walk of it in
    /// progress, no holder, an unclassified row). Mutants C1, C2.
    #[test]
    fn rq_carried_rule() {
        const V: DeclId = DeclId::new(70);
        let all = [
            Proposal::Keep,
            Proposal::Reroot,
            Proposal::Spell { side: Side::M, view: V },
            Proposal::Spell { side: Side::S, view: V },
            Proposal::Spell { side: Side::Out, view: V },
            Proposal::Unseen,
            Proposal::Split,
            Proposal::ViewSplit,
            Proposal::None,
            Proposal::Prefix,
            Proposal::Tail,
        ];
        for p in all {
            for site in [false, true] {
                let want = match p {
                    Proposal::Keep => true,
                    Proposal::Reroot | Proposal::Spell { .. } => site,
                    _ => false,
                };
                assert_eq!(carries(p, site), want, "{p:?} site {site}");
                assert_eq!(carried_by(Some(&[1u32][..]), |_| Some((p, site))), want, "{p:?}");
                assert!(!carried_by(Some(&[1u32, 2][..]), |_| Some((p, site))));
                assert!(!carried_by(Some(&[][..]), |_: u32| Some((p, site))));
                assert!(!carried_by(None, |_: u32| Some((p, site))));
            }
        }
        assert!(!carried_by(Some(&[1u32][..]), |_| None));
    }

    /// θ (design 253r3 §5.2): in context, its π whatever it redeclares (mutant
    /// T2); one and two `prev` links to an in-context declaration; a chain that
    /// ends at a declaration written out of context with no earlier one (its
    /// π); no `prev` (its π); the bound (`None`). `in_own_opening`: an opening of
    /// its namespace, a reopened opening (compared by namespace, never by
    /// context: mutant T3), through a transparent context, a class, the
    /// translation unit for a namespace member and for a global.
    #[test]
    fn rq_found_side_chain_rule() {
        use super::super::world::{found_side_chain, in_own_opening};
        use Side::{M, Out, S};
        let id = DeclId::new;
        let (d, p1, p2) = (id(1), id(2), id(3));
        let pi = |x: DeclId| match x.index() {
            1 => M,
            2 => Out,
            _ => S,
        };
        let theta = |ctx: &[DeclId], prev: &[(DeclId, DeclId)]| {
            found_side_chain(
                d,
                |x| ctx.contains(&x),
                |x| prev.iter().find(|&&(a, _)| a == x).map(|&(_, b)| b),
                pi,
            )
        };
        assert_eq!(theta(&[d], &[(d, p2)]), Some(M));
        assert_eq!(theta(&[p2], &[(d, p2)]), Some(S));
        assert_eq!(theta(&[p2], &[(d, p1), (p1, p2)]), Some(S));
        assert_eq!(theta(&[], &[(d, p1)]), Some(Out));
        assert_eq!(theta(&[], &[]), Some(M));
        assert_eq!(theta(&[], &[(d, p1), (p1, d)]), None);

        // Contexts: a namespace `N` with openings `L1` (primary) and `L2`; a
        // linkage block `X` in `L2`; a class `C` in `L1`; the translation unit.
        let (n_l1, l2, x, c, tu) = (id(10), id(11), id(12), id(13), id(14));
        let lexical = |of: &[(DeclId, DeclId)]| {
            let of = of.to_vec();
            move |y: DeclId| of.iter().find(|&&(a, _)| a == y).map(|&(_, b)| b)
        };
        let transparent = |y: DeclId| y == x;
        let opening = |y: DeclId| y == n_l1 || y == l2 || y == tu;
        let enclosing = |global: bool| {
            move |y: DeclId| {
                if y == tu || (y == d && global) { tu } else { n_l1 }
            }
        };
        let own = |of: &[(DeclId, DeclId)], global: bool| {
            in_own_opening(d, lexical(of), transparent, opening, enclosing(global))
        };
        assert!(own(&[(d, n_l1)], false));
        assert!(own(&[(d, l2)], false));
        assert!(own(&[(d, x), (x, l2)], false));
        assert!(!own(&[(d, c), (c, n_l1)], false));
        assert!(!own(&[(d, tu)], false));
        assert!(own(&[(d, tu)], true));
        assert!(!own(&[], false));
    }

    #[test]
    fn pair_presence_marks_nominee_and_prefixes_under_from_on_side_m_only() {
        use std::collections::HashMap;

        use super::{NsPresence, add_pair_presence};

        let from = vec![b"legacy".to_vec()];
        let a = vec![b"legacy".to_vec(), b"a".to_vec()];
        let ab = vec![b"legacy".to_vec(), b"a".to_vec(), b"b".to_vec()];
        let ac = vec![b"legacy".to_vec(), b"a".to_vec(), b"c".to_vec()];
        let outside = vec![b"other".to_vec(), b"a".to_vec()];
        let mut map: NsPresence = HashMap::from([
            (from.clone(), (true, false)),
            (a.clone(), (true, false)),
            (ab.clone(), (true, false)),
            (ac.clone(), (true, false)),
        ]);
        add_pair_presence(&mut map, &from, &[ab.clone(), outside.clone()]);
        assert_eq!(map.get(&from), Some(&(true, true)));
        assert_eq!(map.get(&a), Some(&(true, true)));
        assert_eq!(map.get(&ab), Some(&(true, true)));
        assert_eq!(map.get(&ac), Some(&(true, false)));
        assert_eq!(map.get(&outside), None);

        // Missing entries gain only `m = true` (`s` stays `false`).
        let mut empty = HashMap::new();
        add_pair_presence(&mut empty, &from, std::slice::from_ref(&ab));
        assert_eq!(empty.get(&from), Some(&(false, true)));
        assert_eq!(empty.get(&a), Some(&(false, true)));
        assert_eq!(empty.get(&ab), Some(&(false, true)));
    }
}
