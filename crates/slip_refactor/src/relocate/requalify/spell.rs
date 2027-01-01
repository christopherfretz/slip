//! The written form of an edit P0 proposes (`spec/migrate.md` §11.5; design
//! 195-K §2.5): the pieces that replace a written name's whole claim site, from
//! its first component (or its `::`) through its anchor (R12).
//!
//! **Interim of Kiln KR-5 (ledger rows 111 and 112, closed by K4).** Until Kiln
//! returns the identifiers of a respelled name and says whether a name may be
//! respelled at all, this module reads them from Kiln's records it already has:
//!
//! - **The namespace path derivation (row 111).** A view's components are the
//!   names of the namespaces that hold it (`Decl::ctx`, through linkage and
//!   `export` blocks), each read from the namespace declaration's own name; a
//!   path is accepted only if Kiln's `resolve_ns_path` names the view by it from
//!   the translation unit (for a view that moves, under the counterfactual that
//!   gives the root's content to `--to`).
//! - **The respellable allow-list (row 112).** A name is respelled only when its
//!   anchor ends the claim site and is one plain tier-0 identifier of an owned
//!   file (tier 1 when the site is argument text, every component then at tier
//!   1: `Row::landing`; tier 2 when it is replacement-list text, every
//!   component then a tier-2 token of an owned file: `Row::body`), a plain
//!   tier-0 or tier-1 operator or literal-operator declarator-id or expression
//!   with a selected namespace route (WP-306, WP-766),
//!   a file or replacement-list operator using-declarator checked by Kiln
//!   (WP-5230), or a qualified identifier using-declarator with the same proof
//!   in a replacement list. An unqualified identifier also starts its site.
//!   Every written component before the anchor names a namespace. No
//!   component of the view is unnamed, or inline without
//!   the row writing it (R4, item 8: always a refusal, `inline_view`, decided
//!   from Kiln's `is_inline` flag; whether a shorter spelling names the same
//!   set is lookup, Kiln's KR-5, never decided here).
//! - **Only white space inside the name (ledger row 110, WP-904).** Where the
//!   recorded tokens are not separated by exactly a `::`'s two bytes, Kiln's
//!   `qualified_name_gaps` says what lies between them. White space is copied
//!   to the same side of the same `::` ([`gap_space`], [`separators`]), so every
//!   token from the anchor on keeps its line; anything else is
//!   `refuse(comment_in_name)`. The gaps' bytes are never read for a decision.
//!
//! Kiln supplies the names. The source range checks only confirm their exact
//! spelling and that the edit can be placed.

use std::collections::HashSet;

use slip_digest::query::Keys;
use slip_digest::spelling::{
    Requirement, definition_set_key, definition_set_key_after_move, unmoved_definition_set_key,
};
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{
    QualLink, REF_DEPENDENT, REF_INEXACT, REF_UNRESOLVED, RefRole, RouteKind, WrittenRef,
    WrittenRefId, WrittenRefs,
};
use slip_kiln::kiln::ast::{Ast, NewNs, NsCounterfactual, NsRef, NsViewError, resolve_ns_path};
use slip_kiln::kiln::definition_lookup::{
    DeclIdentityMove, DefinitionCandidates, NamespaceRename, definition_candidates,
};
use slip_kiln::kiln::name_gaps::NameGap;
use slip_kiln::kiln::pp::Place;
use slip_kiln::kiln::requal::{
    LandingReason, MemberDeclaratorForm, RequalReason, RequalSession, SplitSegmentRefusal,
    UnchangedDeclarator, placement_certificate, projected_respell_target, respell_admissible,
    respell_admissible_projected, respell_member_declarator_admissible,
    respell_member_declarator_in_place, respell_namespace_declarator_admissible,
    respell_out_of_line_in_place, respell_stringized_argument_admissible,
};
use slip_kiln::kiln::source::symbol::Symbol;
use slip_kiln::kiln::source::{FileId, Span};
use slip_kiln::ranges::{Tier, body_range, file_range_of_span_in, token_range_or_why};
use slip_kiln::sites::{Located, Sites};
use slip_kiln::whole_sets::WholeSets as _;
use slip_model::Digest;
use slip_model::edits::{Piece, Reason, tiers};

use super::rejected::{SpellRejected as R, Why};
use slip_model::migrate::MigrateRule;

use crate::relocate::NsCache;

use super::rows::{Site, found_decls};
use super::world::{Side, World};

/// Bound on a namespace's depth and on a qualifier chain's length.
const MAX_DEPTH: usize = 256;

/// Rows that do not provide one exact, selected binding for C-post.
const INCOMPLETE_BINDING: u8 = REF_DEPENDENT | REF_INEXACT | REF_UNRESOLVED;

/// Which written form an edit takes (195-K §2.5, J0's fixed rungs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rung {
    /// Rung 1 for a `Reroot`: the root's own components respelled under `--to`,
    /// nothing else of the name changes (253r §2.3 row 3).
    Reroot,
    /// Rung 1 for a qualified `Spell`: the written qualifier with its changed
    /// components replaced, `::` kept if written.
    Written,
    /// Rung 3: the full path with `::`.
    Full,
}

/// The physical rungs of D-1 (§11.4). J0's counters keep their own numbering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum JudgeRung {
    Keep = 0,
    Reroot = 1,
    Relative = 2,
    Full = 3,
    Rooted = 4,
}

/// A binding that can be checked at this spelling's exact range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExpectedBinding {
    pub key: Digest,
    pub requirement: Requirement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostReason {
    /// The nominal image path did not receive a plan-time lookup certificate.
    LookupRefused(Why),
    /// The unrooted full spelling starts lookup from the written site.
    UnrootedFull,
    /// The original vote to keep did not establish a binding certificate.
    UncertifiedKeep,
    /// A later rung changes the bytes of P0's keep vote.
    KeepAlternative,
    /// The candidate must preserve the complete definition-time set.
    DefinitionCandidates,
    /// The name's routes are those of its definition context only: a
    /// specialization can look it up again (Kiln `spec/ast.md` §18.16.9).
    DefinitionOnlyRoutes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SpellingCheck {
    Plan,
    Post { expected: ExpectedBinding, reason: PostReason },
}

pub(super) struct JudgeSpelling {
    pub(super) spelling: Spelled,
    pub(super) check: SpellingCheck,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Reroot,
    Written,
    FullUnrooted,
    FullRooted,
}

impl From<Rung> for Form {
    fn from(rung: Rung) -> Self {
        match rung {
            Rung::Reroot => Self::Reroot,
            Rung::Written => Self::Written,
            Rung::Full => Self::FullRooted,
        }
    }
}

impl Form {
    const fn rung(self) -> JudgeRung {
        match self {
            Self::Reroot => JudgeRung::Reroot,
            Self::Written => JudgeRung::Relative,
            Self::FullUnrooted => JudgeRung::Full,
            Self::FullRooted => JudgeRung::Rooted,
        }
    }
}

struct BuiltSpelling {
    rung: JudgeRung,
    candidate: JudgeSpelling,
}

impl BuiltSpelling {
    fn certified(spelling: Spelled, rung: JudgeRung) -> Self {
        Self { rung, candidate: JudgeSpelling { spelling, check: SpellingCheck::Plan } }
    }

    fn declarator(spelling: Spelled) -> Self {
        let rung = match &spelling {
            Spelled::KeepCertified(_) => JudgeRung::Keep,
            Spelled::Replace(r) if r.rung == 3 => JudgeRung::Rooted,
            Spelled::Replace(_) => JudgeRung::Relative,
        };
        Self::certified(spelling, rung)
    }
}

/// What an edit wrote: its pieces and the rung it took (a rung 1 that can only
/// be written absolutely is counted as rung 3).
pub(super) enum Spelled {
    Replace(Replacement),
    KeepCertified(Digest),
}

pub(super) struct Replacement {
    pub(super) pieces: Vec<Piece>,
    pub(super) rung: u8,
    /// The anchor carries no key (`Piece::Identifier` without one).
    pub(super) unkeyed: bool,
}

impl Replacement {
    /// The exact bytes sent to the splice check and to the D-1 site join.
    pub(super) fn bytes(&self) -> Option<Vec<u8>> {
        text_of(&self.pieces)
    }
}

/// The bytes of `pieces`. None if one is a copy of source text.
pub(super) fn text_of(pieces: &[Piece]) -> Option<Vec<u8>> {
    let mut text = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Literal(bytes) => text.extend_from_slice(bytes),
            Piece::Spelled { text: t, .. }
            | Piece::Identifier { text: t, .. }
            | Piece::Dependent { text: t, .. } => text.extend_from_slice(t),
            Piece::Copy(_) => return None,
        }
    }
    Some(text)
}

/// One namespace of a view's path, outermost first.
#[derive(Clone, Copy, Debug)]
struct Component {
    /// The namespace (its primary declaration).
    ns: DeclId,
    /// Its name; `None` for an unnamed namespace.
    name: Option<Symbol>,
    inline: bool,
}

/// The namespaces holding `view` (itself included), outermost first: Kiln's
/// `ctx` chain through linkage and `export` blocks to the translation unit
/// (row 111). `None` when the chain meets anything else or never ends.
fn view_path(ast: &Ast, view: DeclId) -> Option<Vec<Component>> {
    let mut out = Vec::new();
    let mut cur = ast.primary_context(ast.redecl_context(view));
    for _ in 0..MAX_DEPTH {
        match ast.decls.get(cur).kind() {
            DeclKind::TranslationUnit => {
                out.reverse();
                return Some(out);
            }
            DeclKind::Namespace => {
                let anon = ast.is_anonymous_namespace(cur);
                let name = if anon { None } else { ast.decls.get(cur).name().as_ident() };
                if !anon && name.is_none() {
                    return None;
                }
                out.push(Component { ns: cur, name, inline: ast.is_inline_namespace(cur) });
                let parent = ast.decls.get(cur).ctx()?;
                cur = ast.primary_context(ast.redecl_context(parent));
            }
            _ => return None,
        }
    }
    None
}

/// The namespace a qualifier component names (its found declaration, an alias
/// followed by Kiln), and whether it was written as an alias.
fn component_namespace(ast: &Ast, d: DeclId) -> Option<(DeclId, bool)> {
    match ast.decls.get(d).kind() {
        DeclKind::Namespace => Some((ast.primary_context(d), false)),
        DeclKind::NamespaceAlias => {
            let t = ast.resolve_alias(d);
            (ast.decls.get(t).kind() == DeclKind::Namespace).then(|| (ast.primary_context(t), true))
        }
        _ => None,
    }
}

/// The written name's components, leader first, and whether `::` leads it.
fn chain(ast: &Ast, anchor: WrittenRefId) -> Result<(Vec<WrittenRefId>, bool), Why> {
    let wr = &ast.written_refs;
    let mut out = vec![anchor];
    let mut cur = anchor;
    for _ in 0..MAX_DEPTH {
        match wr.get(cur).qualifier.link() {
            QualLink::Entry(q) => {
                out.push(q);
                cur = q;
            }
            QualLink::None => {
                out.reverse();
                return Ok((out, false));
            }
            QualLink::Global => {
                out.reverse();
                return Ok((out, true));
            }
            // `decltype(x)::f`, a splice: nothing to respell from.
            QualLink::Specifier => return Err(R::SpecifierQualifier.into()),
        }
    }
    Err(R::QualifierTooDeep.into())
}

/// Which declarations move, for the definition set of a dependent name when not
/// the whole namespace is renamed.
#[derive(Clone, Copy)]
pub(super) enum Movement<'a> {
    /// The set is not asked for.
    Unasked,
    /// The declarations of this reader give no selective move.
    Unplanned,
    Selected(&'a DeclIdentityMove<'a>),
}

/// The inputs of one spelling.
pub(super) struct Ask<'a> {
    pub(super) unit: &'a Unit<'a>,
    pub(super) rule: &'a MigrateRule,
    pub(super) sites: &'a Sites<'a, 'a>,
    pub(super) world: &'a World<'a>,
    pub(super) partial_move: Movement<'a>,
    pub(super) requal: Option<&'a RequalSession<'a, 'static>>,
    pub(super) retained: Option<Result<&'a RequalSession<'a, 'static>, &'a SplitSegmentRefusal>>,
    /// The plan's projection with its certified directive retargets, which
    /// certifies no spelling but a using-declarator's: a retained declarator
    /// without `retained` takes from it Kiln's keep-as-written verdict alone
    /// ([`projected_keep`], WP-252).
    pub(super) keep_verdict: Option<&'a RequalSession<'a, 'static>>,
    pub(super) refuse_wrapped_retained: bool,
    /// A file-written reference across a macro-opened root's split.
    pub(super) split_reference: bool,
    /// The anchor row.
    pub(super) anchor: WrittenRefId,
    /// The terminal row that identifies the entity being declared.
    pub(super) terminal: WrittenRefId,
    /// Its claim site (the whole written name, R12).
    pub(super) site: Site,
    /// The site's tier: plain file text (`Tier::File`), argument text
    /// (`Tier::MacroArgument`, `Row::landing`: every component located at
    /// tier 1) or replacement-list text (`Tier::MacroBody`, `Row::body`:
    /// every component a tier-2 token, `Sites::body_token`).
    pub(super) tier: Tier,
    /// The namespace declarations each component before the anchor found
    /// (`Classifier::found`), leader first.
    pub(super) qualifiers: Vec<Vec<DeclId>>,
    /// `site` is a head site's (`Row::head`; design macro-viability §3.1,
    /// H2): the head's bytes, leader through the last qualifier component,
    /// without the `::` before the anchor. The spelling is the rooted path
    /// of the view alone ([`head_pieces`]); the anchor is not written.
    pub(super) head: bool,
}

impl<'a> Ask<'a> {
    /// `retained` as a session.
    fn retained_session(&self) -> Option<&'a RequalSession<'a, 'static>> {
        self.retained.and_then(Result::ok)
    }
}

/// The pieces of a `Spell` toward `view` on `side` at `rung` (`Written` or
/// `Full`), or of a `Reroot` (`Rung::Reroot`, `view` unread).
///
/// # Errors
///
/// The reason the name is not respelled: `spell_rejected`, a [`Why::Spell`] of its code (the
/// allow-list, row 112, or the path derivation, row 111),
/// [`Reason::CommentInName`] (row 110), [`Reason::UnnamedView`] or
/// [`Reason::InlineView`] (R4). `spell_rejected` too when the
/// written pieces would not lex as written where they stand ([`spliced`]), or
/// when Kiln refuses any respelling of the name ([`respellable`]).
pub(super) fn spell(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    rung: Rung,
    side: Side,
    view: DeclId,
) -> Result<Spelled, Why> {
    let out = pieces_of(ask, keys, rung.into(), side, view, None)?;
    checked(ask, out.candidate).map(|candidate| candidate.spelling)
}

/// The concrete split session retries only an image lookup refusal.
pub(super) fn may_retry_split_lookup(planned: &Result<Spelled, Why>) -> bool {
    matches!(planned, Err(Why::Spell(R::AdmitImageLookupFailed)))
}

/// Whether the exact split query can replace the nominal lookup check.
pub(super) fn split_lookup_site(ask: &Ask<'_>) -> bool {
    let terminal = ask.unit.ast().written_refs.get(ask.terminal);
    !ask.head
        && !ask.refuse_wrapped_retained
        && !matches!(
            terminal.role,
            RefRole::Redecl
                | RefRole::SpecTarget
                | RefRole::UsingDirective
                | RefRole::NamespaceAlias
        )
}

/// Certify a reference against the concrete edits in the block plan.
pub(super) fn split_lookup_spelling(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    session: &RequalSession<'_, '_>,
    judge_enabled: bool,
) -> Result<(Spelled, bool), Why> {
    let (components, _) = chain(ask.unit.ast(), ask.anchor)?;
    if components.len() != ask.qualifiers.len() + 1 {
        return Err(R::QualifierCountMismatch.into());
    }
    let anchor = anchor_piece(ask, keys, false)?;
    let replaced = u8::try_from(ask.qualifiers.len()).map_err(|_| R::MacroSplitTooDeep)?;
    let (prefix, stringized) =
        match respell_admissible_projected(session, ask.anchor, replaced, true) {
            Err(RequalReason::Landing(LandingReason::Stringized))
                if judge_enabled && ask.tier == Tier::MacroArgument =>
            {
                let target = projected_respell_target(session, ask.anchor, replaced)
                    .map_err(|_| R::MacroSplitKilnRefused)?;
                // The ordinary argument-fate join and G-str still have to account
                // for every copy of this edit and for its changed diagnostic literal.
                respell_stringized_argument_admissible(session, ask.anchor, replaced, target, true)
                    .map(|(prefix, _)| (prefix, true))
            }
            answer => answer.map(|prefix| (prefix, false)),
        }
        .map_err(|_| R::MacroSplitKilnRefused)?;
    let symbols = ask.unit.ast().symbols();
    let path = prefix.iter().map(|part| part.as_str(symbols).as_bytes().to_vec()).collect();
    let candidate = BuiltSpelling::certified(
        Spelled::Replace(spelled(true, path, anchor, 3)),
        JudgeRung::Rooted,
    );
    checked(ask, candidate.candidate).map(|candidate| (candidate.spelling, stringized))
}

/// WP-263: the claim for a written using-directive nomination whose
/// required edit is the whole respelling to the moved nominee
/// ([`super::retained::moved_nomination`]). It writes exactly that rooted
/// path over exactly that site, keeping the written terminal, so the claim
/// and the requirement the session checks are one answer from Kiln.
pub(super) fn moved_nomination_spelling(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    session: &RequalSession<'_, '_>,
    (image, kept_rooted): (&super::udir::AfterImage, &[(DeclId, Vec<DeclId>)]),
) -> Option<Spelled> {
    let refs = &ask.unit.ast().written_refs;
    if ask.head
        || ask.tier != Tier::File
        || ask.anchor != ask.terminal
        || refs.get(ask.terminal).role != RefRole::UsingDirective
    {
        return None;
    }
    let (site, path) =
        super::retained::moved_nomination(ask.unit, session, image, kept_rooted, ask.anchor)?;
    let anchor = anchor_piece(ask, keys, false).ok()?;
    let symbols = ask.unit.ast().symbols();
    let (terminal, prefix) = path.split_last()?;
    let (Piece::Identifier { text, .. } | Piece::Spelled { text, .. }) = &anchor.piece else {
        return None;
    };
    if site != ask.site || text.as_slice() != terminal.as_str(symbols).as_bytes() {
        return None;
    }
    let prefix = prefix.iter().map(|part| part.as_str(symbols).as_bytes().to_vec()).collect();
    let candidate = BuiltSpelling::certified(
        Spelled::Replace(spelled(true, prefix, anchor, 3)),
        JudgeRung::Rooted,
    );
    checked(ask, candidate.candidate).ok().map(|candidate| candidate.spelling)
}

/// Produce P0's candidate and the later rungs for one reader. A refused
/// rung carries the existing reason. A `Post` candidate is geometry-checked
/// and may be written only to the judge overlay. The global namespace has no
/// path without its `::`: that form is the bare name.
pub(super) fn judge_spellings(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    p0: Rung,
    target: Option<(Side, DeclId)>,
    expected: Option<ExpectedBinding>,
) -> Vec<(JudgeRung, Result<JudgeSpelling, Why>)> {
    debug_assert!(target.is_some() || p0 == Rung::Reroot);
    let global = ask.unit.ast().tu;
    let (side, view) = target.unwrap_or((Side::S, global));
    let mut build = |form: Form| match pieces_of(ask, keys, form, side, view, expected) {
        Ok(built) => (built.rung, checked(ask, built.candidate)),
        Err(reason) => (form.rung(), Err(reason)),
    };
    let initial = build(p0.into());
    let start = initial.0;
    let mut out = vec![initial];
    for form in [Form::Written, Form::FullUnrooted, Form::FullRooted] {
        let rung = form.rung();
        let written = form != Form::FullUnrooted || (expected.is_some() && view != global);
        if target.is_some() && rung > start && written {
            let candidate = build(form);
            if candidate.0 == rung {
                out.push(candidate);
            }
        }
    }
    out
}

/// The binding of an exact independently editable tier-0 name, including a
/// keep that does not have replacement bytes.
pub(super) fn judge_binding(ask: &Ask<'_>, keys: &mut Keys<'_>) -> Option<ExpectedBinding> {
    if !provisional_site(ask) {
        return None;
    }
    exact_binding(ask, keys)
}

/// [`judge_binding`] for a name that keeps its text.
///
/// The verifier needs the expected binding of a site from every reader of a
/// changed file, or from none. A call of a set that already stands in the
/// destination has a key only in a reader that has a selective move
/// ([`Ask::partial_move`]). A reader with nothing to move has none, and neither
/// has one whose own move collides. So no reader states that key, as none does
/// when the whole namespace is renamed. The comparison of the two images covers
/// the call: a lookup in the template that finds another set is a `Changed` row
/// of the lookup, and an instance that calls another function is a
/// `DerivedChanged` row of the reference.
pub(super) fn keep_binding(ask: &Ask<'_>, keys: &mut Keys<'_>) -> Option<ExpectedBinding> {
    judge_binding(ask, keys).filter(|expected| {
        expected.requirement != Requirement::DefinitionCandidates
            || ask.world.whole_namespace_renamed()
            || !stands_in_destination(ask)
    })
}

/// Whether the call's closed set is outside `--from` and has no key when the
/// whole namespace is renamed. Both answers are properties of the set Kiln
/// recorded, so all readers with this set agree. A set outside both roots has
/// the same key under every selection, and keeps it.
fn stands_in_destination(ask: &Ask<'_>) -> bool {
    let ast = ask.unit.ast();
    let Some(set) = closed_set(ask.unit, ask.terminal) else { return false };
    let mut namespaces = NsCache::new(ask.rule);
    if set
        .iter()
        .any(|&(d, found)| namespaces.under_from(ast, d) || namespaces.under_from(ast, found))
    {
        return false;
    }
    namespace_paths(ask.rule).is_some_and(|(from, to)| {
        let rename = NamespaceRename { from: &from, to: &to };
        definition_set_key(ask.unit, ask.terminal, rename).is_none()
    })
}

/// The candidates of the call's closed set, each with the declaration found.
fn closed_set(unit: &Unit<'_>, id: WrittenRefId) -> Option<Vec<(DeclId, DeclId)>> {
    match definition_candidates(unit.ast(), unit.sm(), id, None) {
        Ok(DefinitionCandidates::Closed(set)) => {
            Some(set.into_iter().map(|c| (c.decl, c.found)).collect())
        }
        _ => None,
    }
}

/// Whether a using-declaration that moves can answer in place of what the call
/// found. In `acme::f(v)` that `namespace acme { using namespace third; }`
/// answers, a moved `using third::f;` stands in `acme` and is found first. The
/// function is the same and the way to it is not, which neither the rename of
/// the whole namespace nor that of nothing shows. A member of the namespace
/// that the call names is found first in any case. In a namespace of the old
/// root such a declaration would have answered before the move too.
fn moved_name_can_answer(
    unit: &Unit<'_>,
    id: WrittenRefId,
    rule: &MigrateRule,
    named: &HashSet<DeclId>,
) -> bool {
    if named.is_empty() {
        return false;
    }
    let ast = unit.ast();
    let mut namespaces = NsCache::new(rule);
    let refs = &ast.written_refs;
    let qualifier = match refs.get(id).qualifier.link() {
        QualLink::Entry(q) => found_decls(refs, q, refs.get(q)),
        QualLink::None | QualLink::Global | QualLink::Specifier => None,
    };
    let qualifier = qualifier.and_then(|found| found.first().copied());
    if qualifier.is_some_and(|q| namespaces.under_from(ast, q)) {
        return false;
    }
    closed_set(unit, id).is_some_and(|set| {
        set.iter().any(|&(d, found)| {
            named.contains(&ast.entity_key(d))
                && !qualifier.is_some_and(|q| is_member_of(ast, found, q))
        })
    })
}

/// The key that a reader without a movement states for the call at `id`.
/// `named` is [`named_by_old_root`](super::world::named_by_old_root).
pub(super) fn unplanned_key(
    unit: &Unit<'_>,
    id: WrittenRefId,
    rule: &MigrateRule,
    rename: NamespaceRename<'_>,
    named: &HashSet<DeclId>,
) -> Option<Digest> {
    let key = unmoved_definition_set_key(unit, id, rename)?;
    (!moved_name_can_answer(unit, id, rule, named)).then_some(key)
}

/// Whether `d` is a member of `namespace` or of an inline namespace in it.
fn is_member_of(ast: &Ast, d: DeclId, namespace: DeclId) -> bool {
    let mut parent = ast.semantic_parent(d);
    while let Some(p) = parent {
        if ast.primary_context(p) == ast.primary_context(namespace) {
            return true;
        }
        if !ast.decls.namespace(ast.first(p)).is_some_and(NamespaceData::is_inline) {
            return false;
        }
        parent = ast.semantic_parent(p);
    }
    false
}

fn exact_binding(ask: &Ask<'_>, keys: &mut Keys<'_>) -> Option<ExpectedBinding> {
    let row = ask.unit.ast().written_refs.get(ask.anchor);
    let terminal = ask.unit.ast().written_refs.get(ask.terminal);
    let dependent = terminal.flags & REF_DEPENDENT != 0 && !resolved_qualifier(ask);
    if !dependent && row.flags & INCOMPLETE_BINDING != 0 {
        return None;
    }
    let definition = if dependent { Some(dependent_binding(ask)?) } else { None };
    let anchor = anchor_piece(ask, keys, dependent).ok()?;
    definition.or(match anchor.piece {
        Piece::Spelled { key, .. } => {
            Some(ExpectedBinding { key, requirement: Requirement::Role(row.role) })
        }
        _ => None,
    })
}

/// Whether the edit ends at a resolved qualifier of a dependent name: `Base` in
/// `Base<T>::f()`. The template that it names is known where it is written, and
/// that is what the image has to find there. The edit leaves the dependent name
/// as it is.
fn resolved_qualifier(ask: &Ask<'_>) -> bool {
    let refs = &ask.unit.ast().written_refs;
    ask.anchor != ask.terminal
        && refs.get(ask.terminal).flags & REF_DEPENDENT != 0
        && refs.get(ask.anchor).flags & INCOMPLETE_BINDING == 0
}

/// Whether `view` has a path in the image and only the lookup of that path was
/// refused, without an answer. Such a refusal says nothing about the text, so a
/// judged image may have it. A refusal of the structure stays one.
pub(super) fn lookup_unanswered(ask: &Ask<'_>, side: Side, view: DeclId, why: Why) -> bool {
    why == Why::from(R::AdmitImageLookupFailed)
        && image_path(ask, side, view)
            .is_ok_and(|image| matches!(image.lookup, Err(ImageLookupError::Lookup(_))))
}

/// The rooted spelling of `view` for a name in a macro body whose image lookup
/// gave no answer. The refusal comes after every check of the written tokens,
/// so only the new text is checked here.
///
/// The same where the lookup was refused for a macro at a paste that no edit makes
/// ([`ImageLookupError::PastedMacro`]), unless the name is also made a string.
pub(super) fn body_rooted(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    (side, view): (Side, DeclId),
    stringized: bool,
    why: Why,
) -> Option<Replacement> {
    let refs = &ask.unit.ast().written_refs;
    // Kiln answers `DependentName` for `REF_DEPENDENT`, which ends here, and for
    // `REF_WOULD_BE_DEPENDENT`, which only a member of the current instantiation
    // or a parameter or local of a template has. So `argument_writable` would
    // admit nothing more for a name that gets past here. A dependent call is
    // [`body_qualifier`]'s.
    if why != Why::from(R::AdmitImageLookupFailed)
        || [ask.anchor, ask.terminal].iter().any(|&id| refs.get(id).flags & INCOMPLETE_BINDING != 0)
    {
        return None;
    }
    let image = image_path(ask, side, view).ok()?;
    match image.lookup {
        Err(ImageLookupError::Structure(_)) => return None,
        Err(ImageLookupError::PastedMacro(_)) if stringized => return None,
        _ => {}
    }
    let (_, path) = image_spelling(ask, Form::FullRooted, false, (view, &image.components)).ok()?;
    let replacement = if ask.head {
        let (qualifiers, global) = chain(ask.unit.ast(), ask.anchor).ok()?;
        let qualifiers = &qualifiers[..qualifiers.len() - 1];
        head_replacement(true, path, gap_space(ask, qualifiers, global, None).ok()?)
    } else {
        spelled(true, path, anchor_piece(ask, keys, false).ok()?, 3)
    };
    writable(ask, &replacement).ok()?;
    Some(replacement)
}

/// The rooted spelling of a dependent call in a macro body that no declaration can
/// be named for (WP-1105): its written qualifier with the root renamed. Like
/// [`body_rooted`] it is for the judged search alone, which reads the image.
pub(super) fn body_qualifier(ask: &Ask<'_>, keys: &mut Keys<'_>, why: Why) -> Option<Replacement> {
    if ask.tier != Tier::MacroBody || ask.head || why != Why::from(R::AnchorUnnamed) {
        return None;
    }
    let (renamed, rooted) = renamed_qualifier(ask, keys, argument_writable)?;
    // No second form is given for a name that is rooted already, and none for one
    // whose rooted form is refused. Only the first may be written here.
    let leads = |r: &Replacement| matches!(r.pieces.first(), Some(Piece::Literal(lead)) if lead.starts_with(b"::"));
    let rooted = rooted.or_else(|| leads(&renamed).then_some(renamed))?;
    Some(Replacement { rung: 3, ..rooted })
}

/// A refused argument has no mapped write. Ask for P0's physical form
/// without its lookup prediction. The judge checks the anchor at every
/// delivery of the resulting range, including the stringized copy.
pub(super) fn argument_offer(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    rung: Rung,
    view: DeclId,
    why: Why,
) -> Option<super::judge::Offer> {
    let expected = exact_binding(ask, keys)?;
    let (components, global) = chain(ask.unit.ast(), ask.anchor).ok()?;
    let anchor = anchor_piece(ask, keys, false).ok()?;
    let form = Form::from(rung);
    let image = image_path(ask, Side::M, view).ok()?;
    let (lead, path) =
        image_spelling(ask, form, !global && components.len() > 1, (view, &image.components))
            .ok()?;
    let spelling = JudgeSpelling {
        spelling: Spelled::Replace(spelled(lead, path, anchor, if lead { 3 } else { 1 })),
        check: SpellingCheck::Post { expected, reason: PostReason::LookupRefused(why) },
    };
    let rank = if lead { JudgeRung::Rooted } else { form.rung() };
    super::judge::Offer::from_edit(vec![(rank, checked(ask, spelling))], expected)
}

/// WP-471. A refused lookup or placement is evidence about the order
/// of proposals. It says nothing about the post-parse binding. Keep the
/// same token, key, role and splice requirements as the ordinary offers.
pub(super) fn refused_spellings(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    target: Option<(Side, DeclId)>,
    why: PostReason,
) -> Option<super::judge::Offer> {
    let refs = &ask.unit.ast().written_refs;
    if ask.tier != Tier::File
        || ask.head
        || [ask.anchor, ask.terminal]
            .iter()
            .any(|&id| refs.get(id).flags & (REF_INEXACT | REF_UNRESOLVED) != 0)
    {
        return None;
    }
    let expected = exact_binding(ask, keys)?;
    let (components, global) = chain(ask.unit.ast(), ask.anchor).ok()?;
    if components.len() != ask.qualifiers.len() + 1 {
        return None;
    }
    let definition = expected.requirement == Requirement::DefinitionCandidates;
    let anchor = anchor_piece(ask, keys, definition).ok()?;
    let mut spellings = Vec::new();
    let mut add = |rung, lead, path, anchor| {
        let reason = if definition { PostReason::DefinitionCandidates } else { why };
        let candidate = JudgeSpelling {
            spelling: Spelled::Replace(spelled(lead, path, anchor, 3)),
            check: SpellingCheck::Post { expected, reason },
        };
        spellings.push((rung, checked(ask, candidate)));
    };
    if let Ok((lead, path)) = reroot(ask, global) {
        add(JudgeRung::Reroot, lead, path, anchor.clone());
    }
    if let Some((side, view)) = target
        && let Ok(image) = image_path(ask, side, view)
    {
        // The rooted form of a tag's head is its full form ([`unrooted_head`]).
        let rooted = (!defines_tag(ask.unit.ast(), ask.terminal)).then_some(Form::FullRooted);
        for form in std::iter::once(Form::FullUnrooted).chain(rooted) {
            if let Ok((lead, mut path)) =
                image_spelling(ask, form, false, (view, &image.components))
            {
                let mut anchor = anchor.clone();
                if names_nominee(ask, view, &image.components)
                    && take_nominee(&mut path, &mut anchor).is_err()
                {
                    continue;
                }
                add(form.rung(), lead, path, anchor);
            }
        }
    } else if let Ok((lead, path)) = reroot(ask, true) {
        add(JudgeRung::Rooted, lead, path, anchor);
    }
    super::judge::Offer::from_edit(spellings, expected)
}

/// Rung 1 for a dependent terminal whose written qualifier names the
/// migration root. Preserve the terminal's token and require KJ-1 to
/// certify its definition-time set in the resulting image.
pub(super) fn judge_unnamed_reroot(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
) -> Option<(ExpectedBinding, Replacement, Option<Replacement>)> {
    let row = ask.unit.ast().written_refs.get(ask.anchor);
    if !provisional_site(ask) || row.found.or(row.entity).is_some() {
        return None;
    }
    let expected = dependent_binding(ask)?;
    // For the call of a closed definition-time set, which `dependent_binding`
    // needs, Kiln names the owner (`closed_qualified_call`) and never answers
    // `DependentName`. So `argument_writable` would admit nothing more here.
    let (replacement, rooted) = renamed_qualifier(ask, keys, writable)?;
    Some((expected, replacement, rooted))
}

/// The written qualifier of a dependent call with the root renamed, and the
/// rooted spelling to try after it unless it is rooted already. Each must pass
/// `check`: [`writable`] or [`argument_writable`].
pub(super) fn renamed_qualifier(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    check: impl Fn(&Ask<'_>, &Replacement) -> Result<(), Why>,
) -> Option<(Replacement, Option<Replacement>)> {
    let (components, global) = chain(ask.unit.ast(), ask.anchor).ok()?;
    if components.len() != ask.qualifiers.len() + 1 {
        return None;
    }
    let anchor = anchor_piece(ask, keys, true).ok()?;
    let (lead, path) = reroot(ask, global).ok()?;
    let rooted = if lead {
        None
    } else {
        let (lead, full) = reroot(ask, true).ok()?;
        let replacement = spelled(lead, full, anchor.clone(), 3);
        check(ask, &replacement).ok().map(|()| replacement)
    };
    let replacement = spelled(lead, path, anchor, 1);
    check(ask, &replacement).ok()?;
    Some((replacement, rooted))
}

/// The path of `view` for the bare callee of a dependent call `name<...>(...)`, and
/// the name as it is written (`spec/landed/migrate/WP-973.md`). The path has the
/// conditions that a callee with one function has: the lookup of it must answer.
/// `None` where it has none, and then the name stays as it is.
pub(super) fn dependent_callee(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    side: Side,
    view: DeclId,
) -> Option<(Replacement, Vec<u8>)> {
    let anchor = anchor_piece(ask, keys, true).ok()?;
    let Piece::Identifier { text, .. } = &anchor.piece else { return None };
    let bare = text.clone();
    let image = image_path(ask, side, view).ok()?;
    image.lookup.ok()?;
    let (lead, path) =
        image_spelling(ask, Form::FullRooted, false, (view, &image.components)).ok()?;
    let replacement = spelled(lead, path, anchor, 3);
    argument_writable(ask, &replacement).ok()?;
    Some((replacement, bare))
}

pub(super) fn namespace_paths(rule: &MigrateRule) -> Option<(Vec<&str>, Vec<&str>)> {
    fn parts(path: &[Vec<u8>]) -> Option<Vec<&str>> {
        path.iter().map(|part| std::str::from_utf8(part).ok()).collect()
    }
    Some((parts(&rule.from)?, parts(&rule.to)?))
}

fn dependent_binding(ask: &Ask<'_>) -> Option<ExpectedBinding> {
    if ask.terminal != ask.anchor {
        return None;
    }
    let span = slip_kiln::written::expression_name_span(ask.unit, ask.terminal)?;
    let range = file_range_of_span_in(&ask.unit.tokens(), span)?;
    if range.tier != Tier::File || (range.file, range.lo, range.hi) != ask.site {
        return None;
    }
    let (from, to) = namespace_paths(ask.rule)?;
    let rename = NamespaceRename { from: &from, to: &to };
    let key = if ask.world.whole_namespace_renamed() {
        definition_set_key(ask.unit, ask.terminal, rename)?
    } else {
        match ask.partial_move {
            Movement::Unasked => return None,
            // The reader still knows the set when no candidate depends on
            // what moves.
            Movement::Unplanned => {
                let named = ask.world.named_by_old_root(ask.rule);
                unplanned_key(ask.unit, ask.terminal, ask.rule, rename, named)?
            }
            Movement::Selected(movement) => definition_set_key_after_move(movement, ask.terminal)?,
        }
    };
    Some(ExpectedBinding { key, requirement: Requirement::DefinitionCandidates })
}

/// The candidate as it may be written. Every claim spelling passes here.
fn checked(ask: &Ask<'_>, mut candidate: JudgeSpelling) -> Result<JudgeSpelling, Why> {
    if let Spelled::Replace(r) = &mut candidate.spelling {
        unrooted_head(ask, r);
        writable(ask, r)?;
    }
    Ok(candidate)
}

/// Drops the leading `::` of a replacement for the name that a class or enum
/// definition declares ([`defines_tag`]). GCC rejects such a head:
/// `struct ::n::S { };` is "global qualification of class name is invalid",
/// and `enum class ::n::E { };` is an unnamed enum to it. Clang takes both,
/// and every compiler takes the head without the `::`. The lookup of what is
/// left starts at the head, where another name can be nearer. The check of
/// the image finds that, as for every other spelling.
fn unrooted_head(ask: &Ask<'_>, r: &mut Replacement) {
    // White space of the written name can follow the `::` in the same piece.
    let Some(Piece::Literal(lead)) = r.pieces.first_mut() else { return };
    if !lead.starts_with(b"::") || !defines_tag(ask.unit.ast(), ask.terminal) {
        return;
    }
    lead.drain(..2);
    if lead.is_empty() {
        r.pieces.remove(0);
    }
    if !spliced(ask, r) {
        // `struct::n::S { };`: the `::` also parted the name from the keyword.
        match r.pieces.first_mut() {
            Some(Piece::Literal(lead)) => lead.insert(0, b' '),
            _ => r.pieces.insert(0, Piece::Literal(b" ".to_vec())),
        }
    }
}

/// Whether `pieces` may be written over the claim site: the one check every
/// replacement passes, whichever rung or session built it. Its pieces must lex
/// as written where they stand ([`spliced`]), and Kiln must admit a respelling
/// of the name at all ([`respellable`]).
fn writable(ask: &Ask<'_>, pieces: &Replacement) -> Result<(), Why> {
    if !spliced(ask, pieces) {
        return Err(R::SpliceJoinsTokens.into());
    }
    respellable(ask)
}

/// [`writable`] for the candidate of a dependent call in a macro argument
/// (WP-603), which only the judged search writes: a refusal that
/// [`judge_decides`] does not block it.
pub(super) fn argument_writable(ask: &Ask<'_>, pieces: &Replacement) -> Result<(), Why> {
    match writable(ask, pieces) {
        Err(why) if judge_decides(why) => Ok(()),
        other => other,
    }
}

/// Whether the judge decides on a spelling that is refused with `why`. Kiln's
/// [`RequalReason::DependentName`] says only that it cannot tell who owns the
/// name, and the re-parsed image can. Any other refusal holds the name, above
/// all [`RequalReason::DependentMemberQualifier`], a defect the judge cannot
/// see.
fn judge_decides(why: Why) -> bool {
    why == R::RequalDependentName.into()
}

/// Kiln's requalification answer for the written name, asked before any
/// respelling of it. An image path shows that the new spelling names the view
/// from the translation unit; it does not show that the written name was looked
/// up there. After `.` or `->` on a type-dependent object the qualifier is
/// looked up in the object's class at instantiation
/// ([basic.lookup.qual.general]/2, /4), and Kiln refuses every respelling
/// ([`RequalReason::DependentMemberQualifier`]).
///
/// A refusal is no licence to write: each holds the name with its own reason
/// ([`requal_refusal`]), but for one, [`RequalReason::QualifierUnstable`].
fn respellable(ask: &Ask<'_>) -> Result<(), Why> {
    let session =
        ask.requal.or_else(|| ask.retained.and_then(Result::ok)).ok_or(R::RequalNoSession)?;
    match session.projected_ref_owner(ask.anchor) {
        Ok(_) => Ok(()),
        Err(reason) => requal_refusal(reason).map_or(Ok(()), |held| Err(held.into())),
    }
}

/// The code a name is held with when Kiln answers `reason` for its owner;
/// `None` when it may still be written.
///
/// `QualifierUnstable` alone may: the declarations the name finds, or the
/// redeclarations of the one it names, belong to more than one namespace (an
/// overload set widened by a using-declaration, a C-linkage function declared
/// in two namespaces). The name has no one owner. Holding it would lose the
/// many such names whose new spelling is right, so it is written.
///
/// That is a proposal, not a proof: nothing here shows that the new spelling
/// finds what the written name found. P0 refuses a name whose found
/// declarations are on two sides ([`super::rows::Proposal::Split`],
/// `found_split`), but where Kiln records the one function chosen (an address,
/// an argument) only its side counts, though the rest of the set can matter
/// too. And the target namespace can redeclare a C-linkage function with other
/// default arguments. Only verify decides, and the run can publish such an
/// image as unverified. Both known wrong spellings are tests:
/// `wp567_known_limit_*` in `migrate_run`.
///
/// Every reason is listed, so a new one in Kiln does not compile until it is
/// decided here.
const fn requal_refusal(reason: RequalReason) -> Option<R> {
    use RequalReason as Q;
    match reason {
        Q::QualifierUnstable => None,
        // Both are the lookup in the object's class at instantiation: it can find
        // something else, or it did in this unit or is not known to have not.
        Q::DependentMemberQualifier | Q::ObjectClassLookup => Some(R::DependentMemberQualifier),
        Q::DependentName => Some(R::RequalDependentName),
        Q::InjectedClassName => Some(R::RequalInjectedClassName),
        Q::NoEvidence => Some(R::RequalNoEvidence),
        Q::NotNamespaceMember => Some(R::RequalNotNamespaceMember),
        Q::FriendDeclares => Some(R::RequalFriendDeclares),
        Q::DeclaratorId => Some(R::RequalDeclaratorId),
        // Returned before the name is read, or only of a session with edits.
        Q::LayoutNotRecorded
        | Q::NoNameToken
        | Q::Forwarder
        | Q::DirectiveNomination
        | Q::DirectivePairs(_)
        | Q::DirectiveRespelling(_)
        // Answers to other queries: the owner query returns none of them.
        | Q::NotLeader
        | Q::InsideMacroInvocation
        | Q::Landing(_)
        | Q::HiddenEntity
        | Q::DeclaresTag
        | Q::FindsMovedTag
        | Q::FriendMemberDeclarator
        | Q::KeptClassRedeclaration
        | Q::MemberSpecialization
        | Q::ConversionTypeLookup
        | Q::DeclarativeRow
        | Q::SignatureUnstable
        | Q::GccPortability
        | Q::QualifierGlues
        | Q::QualifierIsMacro(_)
        | Q::TriviaInExtent
        | Q::UnsupportedForm
        | Q::TrailingReturnForm
        | Q::TrailingReturnLookup
        | Q::DirectiveSite
        | Q::Unchanged(_) => Some(R::RequalUnanswered),
    }
}

/// Whether `pieces`, written over the claim site, leave every token where
/// it is: Kiln's lexer lexes the token before the site, the pieces' bytes and
/// the token after the site as it lexes each alone
/// (`Tokens::splice_keeps_tokens`). A rooted spelling joins a `:` written
/// right before the site (`c?0:legacy::f()` would become `c?0:::acme::f()`,
/// which lexes `::` `:`), at every tier. A `<` joins only before `:::` or
/// `::>` (the digraph rule, [lex.pptoken]/3.2: `<::` followed by anything
/// else lexes `<` `::`), which a rooted spelling, `::` then an identifier,
/// never is; the lexer is asked all the same. The end of a
/// spelling is the anchor as written, so nothing joins there, and the lexer
/// is asked about both ends alike. A site that fails is refused
/// `spell_rejected`, the spelling's own reason, rather than written with a
/// separating blank: a blank is no part of a name's spelling (a stringized
/// copy of a body token would change with it), and a site written so is
/// rare.
fn spliced(ask: &Ask<'_>, replacement: &Replacement) -> bool {
    let (file, lo, hi) = ask.site;
    replacement
        .bytes()
        .is_some_and(|text| ask.unit.tokens().splice_keeps_tokens(file, lo, hi, &text))
}

/// Plain typed names may be considered for post-parse lookup. Head, macro
/// and declarator claims have separate placement or landing proof obligations.
fn provisional_site(ask: &Ask<'_>) -> bool {
    let terminal = ask.unit.ast().written_refs.get(ask.terminal);
    ask.tier == Tier::File
        && !ask.head
        && !ask.split_reference
        && !ask.refuse_wrapped_retained
        && ask.retained.is_none()
        && !matches!(terminal.role, RefRole::Redecl | RefRole::SpecTarget)
        && terminal.flags & (REF_INEXACT | REF_UNRESOLVED) == 0
        && (terminal.flags & REF_DEPENDENT == 0 || terminal.role == RefRole::Expr)
        && ask.unit.ast().written_refs.get(ask.anchor).flags & (REF_INEXACT | REF_UNRESOLVED) == 0
}

fn macro_split_spelling(
    ask: &Ask<'_>,
    anchor: AnchorPiece,
    qualifiers: usize,
) -> Result<BuiltSpelling, Why> {
    let Some(session) = ask.retained_session() else {
        return Err(R::MacroSplitNoSession.into());
    };
    let replaced = u8::try_from(qualifiers).map_err(|_| R::MacroSplitTooDeep)?;
    let prefix = respell_admissible_projected(session, ask.anchor, replaced, true)
        .map_err(|_| R::MacroSplitKilnRefused)?;
    let symbols = ask.unit.ast().symbols();
    let path = prefix.iter().map(|part| part.as_str(symbols).as_bytes().to_vec()).collect();
    Ok(BuiltSpelling::certified(
        Spelled::Replace(spelled(true, path, anchor, 3)),
        JudgeRung::Rooted,
    ))
}

/// [`spell`] before its pieces are checked where they stand.
fn pieces_of(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    form: Form,
    side: Side,
    view: DeclId,
    expected: Option<ExpectedBinding>,
) -> Result<BuiltSpelling, Why> {
    let ast = ask.unit.ast();
    let (components, global) = chain(ast, ask.anchor)?;
    if components.len() != ask.qualifiers.len() + 1 {
        return Err(R::QualifierCountMismatch.into());
    }
    if ask.head {
        return head_spelling(ask, &components[..components.len() - 1], global, form, (side, view));
    }
    let definition =
        expected.filter(|binding| binding.requirement == Requirement::DefinitionCandidates);
    let mut anchor = anchor_piece(ask, keys, definition.is_some())?;
    if ask.anchor == ask.terminal
        && checked_using(ast, ast.written_refs.get(ask.anchor), ask.tier == Tier::MacroBody)
    {
        return checked_using_spelling(ask, components.len() - 1, anchor)
            .map(BuiltSpelling::declarator);
    }
    if ask.split_reference {
        return macro_split_spelling(ask, anchor, components.len() - 1);
    }
    let unqualified = components.len() == 1 && !global;
    let is_declarator = function_or_variable_declarator(ast, ask.terminal);
    let is_moving_declarator = side == Side::M && is_declarator;
    let needs_declarator_proof = is_moving_declarator && !global;
    let exact_spelling = |anchor: AnchorPiece| {
        exact_declarator_spelling(
            ask,
            view,
            &components,
            anchor,
            is_moving_declarator,
            needs_declarator_proof,
        )
    };
    // WP-404: when the in-place fallback does not apply, preserve the
    // refusal of the image path.
    let in_place_or_image_error = |anchor, image: Why| match exact_spelling(anchor) {
        Err(Why::Spell(R::InPlaceNotRedecl)) => Err(image),
        other => other.map(BuiltSpelling::declarator),
    };
    let (lead, path, post) = match form {
        Form::Reroot => {
            let (lead, path) = reroot(ask, global)?;
            (lead, path, None)
        }
        Form::Written | Form::FullUnrooted | Form::FullRooted => {
            let image = match image_path(ask, side, view) {
                Ok(image) => image,
                Err(Why::Spell(image)) if side == Side::M => {
                    return in_place_or_image_error(anchor, image.into());
                }
                Err(reason) => return Err(reason),
            };
            let post = match (image.lookup, expected) {
                (Err(why), Some(expected))
                    if !matches!(
                        why,
                        ImageLookupError::Structure(_) | ImageLookupError::PastedMacro(_)
                    ) =>
                {
                    Some((expected, PostReason::LookupRefused(why.reason())))
                }
                (Err(image), _) if side == Side::M => {
                    return in_place_or_image_error(anchor, image.reason());
                }
                (Err(reason), _) => return Err(reason.reason()),
                (Ok(()), expected) if form == Form::FullUnrooted => {
                    Some((expected.ok_or(R::JudgeBindingUnkeyed)?, PostReason::UnrootedFull))
                }
                (Ok(()), _) => None,
            };
            let (lead, mut path) =
                image_spelling(ask, form, !unqualified && !global, (view, &image.components))?;
            if names_nominee(ask, view, &image.components) {
                take_nominee(&mut path, &mut anchor)?;
            }
            (lead, path, post)
        }
    };
    if lead && needs_declarator_proof {
        return exact_spelling(anchor).map(BuiltSpelling::declarator);
    }
    if lead
        && !global
        && let Some(rooted) =
            new_root_spelling(ask, side, view, &components, &anchor, is_declarator)
    {
        return rooted;
    }
    let rung_n = match (form, lead && !global) {
        (Form::Reroot, _) | (Form::Written, false) => 1,
        (Form::Written, true) | (Form::FullUnrooted | Form::FullRooted, _) => 3,
    };
    let rung = if form == Form::Written && lead { JudgeRung::Rooted } else { form.rung() };
    let post = post.or_else(|| definition.map(|key| (key, PostReason::DefinitionCandidates)));
    let check = match post {
        Some((expected, reason)) => SpellingCheck::Post { expected, reason },
        None => SpellingCheck::Plan,
    };
    let spelling = Spelled::Replace(spelled(lead, path, anchor, rung_n));
    Ok(BuiltSpelling { rung, candidate: JudgeSpelling { spelling, check } })
}

/// A spelling that would add a leading `::` the site does not write: the
/// retained side's proofs, or `None` when the row 111 spelling may add it
/// (not a function or variable declarator, and no projection).
fn new_root_spelling(
    ask: &Ask<'_>,
    side: Side,
    view: DeclId,
    components: &[WrittenRefId],
    anchor: &AnchorPiece,
    is_declarator: bool,
) -> Option<Result<BuiltSpelling, Why>> {
    if is_declarator && let Some(session) = ask.keep_verdict {
        return Some(
            projected_keep(ask, session, view, components.len() - 1, anchor)
                .map(BuiltSpelling::declarator)
                .map_err(Why::from),
        );
    }
    if ask.refuse_wrapped_retained {
        return Some(Err(Reason::DeclaratorPlacementUnknown.into()));
    }
    if ask.retained.is_some() {
        let Some(session) = ask.retained_session() else {
            return Some(Err(Reason::DeclaratorPlacementUnknown.into()));
        };
        return Some(
            split_declarator(ask, session, side, view, components.len() - 1, anchor.clone())
                .map(BuiltSpelling::declarator)
                .map_err(Why::from),
        );
    }
    // A new leading `::` before a declarator-id can continue the type
    // specifier's nested-name (`Expected<T> ::ns::f()`), on either side. Only
    // Kiln's exact-site proof admits it, or Kiln's verdict keeps the
    // declarator as written.
    is_declarator.then(|| {
        exact_declarator_spelling(ask, view, components, anchor.clone(), false, true)
            .map(BuiltSpelling::declarator)
    })
}

/// Whether `view`, whose path is `components`, is the namespace the ask's anchor names, not
/// the one that holds it: the target of a namespace alias, whose nominee can be the root
/// itself. The anchor is the terminal, which alone has that role; the comparison is for safety.
/// Where the target is itself an alias, `L` in `namespace M = L;`, and the view is not what `L`
/// names, the view holds `L`, which keeps its name (WP-1036). So does the target of a
/// using-directive, where the view is the namespace that it names (WP-1045).
fn names_nominee(ask: &Ask<'_>, view: DeclId, components: &[ImageComponent]) -> bool {
    let ast = ask.unit.ast();
    let anchor = ast.written_refs.get(ask.anchor);
    let named = anchor.found.or(anchor.entity).and_then(|d| component_namespace(ast, d));
    let is_view = |ns| ns == ast.primary_context(view);
    !components.is_empty()
        && ask.anchor == ask.terminal
        && match anchor.role {
            RefRole::NamespaceAlias => named.is_none_or(|(ns, alias)| !alias || is_view(ns)),
            RefRole::UsingDirective => named.is_some_and(|(ns, _)| is_view(ns)),
            _ => false,
        }
}

/// Splits the image `path` of a namespace that a target names ([`names_nominee`]): the last
/// component is the anchor's name, which a renamed root changes.
fn take_nominee(path: &mut Vec<Vec<u8>>, anchor: &mut AnchorPiece) -> Result<(), R> {
    let name = path.pop().ok_or(R::RerootEmptySpelling)?;
    let (Piece::Identifier { text, .. } | Piece::Spelled { text, .. }) = &anchor.piece else {
        return Err(R::AnchorUnnamed);
    };
    if *text != name {
        anchor.piece = Piece::Identifier { text: name, key: None };
    }
    Ok(())
}

fn image_spelling(
    ask: &Ask<'_>,
    form: Form,
    has_relative_leader: bool,
    (view, components): (DeclId, &[ImageComponent]),
) -> Result<(bool, Vec<Vec<u8>>), Why> {
    let names: Vec<_> = components.iter().map(|c| c.text.clone()).collect();
    let (lead, dropped) = match form {
        Form::FullUnrooted => (false, 0),
        Form::Written if has_relative_leader => relative(ask, &names)?,
        _ => (true, 0),
    };
    // R4: a component the leader's lookup supplies is not passed over.
    // Everywhere else, only an inline component already written in the name
    // can be spelled. This applies even to a candidate needing C-post.
    let ast = ask.unit.ast();
    let written: Vec<_> =
        ask.qualifiers.iter().filter_map(|set| one_namespace(ast, set).map(|(ns, _)| ns)).collect();
    // The anchor writes the last component of a nominee's own path.
    let prefix = components.len() - usize::from(names_nominee(ask, view, components));
    if components[dropped..prefix].iter().any(|c| c.inline && !written.contains(&c.ns)) {
        return Err(Reason::InlineView.into());
    }
    Ok((lead, names.into_iter().skip(dropped).collect()))
}

/// Certifies a moving declarator via the concrete split session when the
/// opening is wrapped or directives are paired, and otherwise via Kiln's
/// in-place query.
fn exact_declarator_spelling(
    ask: &Ask<'_>,
    view: DeclId,
    components: &[WrittenRefId],
    anchor: AnchorPiece,
    is_moving_declarator: bool,
    needs_declarator_proof: bool,
) -> Result<Spelled, Why> {
    if is_moving_declarator && ask.retained.is_some() {
        let session =
            ask.retained_session().ok_or(Why::from(Reason::DeclaratorPlacementUnknown))?;
        return split_declarator(ask, session, Side::M, view, components.len() - 1, anchor)
            .map_err(Why::from);
    }
    let ast = ask.unit.ast();
    if needs_declarator_proof && ast.written_refs.get(ask.anchor).role == RefRole::Nns {
        return in_place_member_path(ask, view, components, anchor.lo)
            .map(|path| Spelled::Replace(spelled(false, path, anchor, 1)))
            .map_err(Why::from);
    }
    match in_place_path(ask, view) {
        Ok(InPlace::Path(path)) => Ok(Spelled::Replace(spelled(true, path, anchor, 3))),
        Ok(InPlace::Unchanged) => kept_as_written(ask, &anchor).map_err(Why::from),
        Err(why) => {
            if needs_declarator_proof {
                Err(Reason::DeclaratorPlacementUnknown.into())
            } else {
                Err(why)
            }
        }
    }
}

/// Adding a leading `::` to these declarators requires exact-site proof.
/// Their type specifier can fuse with the new qualifier.
pub(super) fn function_or_variable_declarator(ast: &Ast, id: WrittenRefId) -> bool {
    let refs = &ast.written_refs;
    let terminal = refs.get(id);
    if matches!(terminal.role, RefRole::Redecl | RefRole::SpecTarget) {
        return refs.declared(id).is_some_and(|definition| {
            let kind = ast.decls.get(definition).kind();
            kind.is_function()
                || matches!(
                    kind,
                    DeclKind::FunctionTemplate
                        | DeclKind::Var
                        | DeclKind::VarTemplate
                        | DeclKind::VarTemplateSpecialization
                        | DeclKind::VarTemplatePartialSpecialization
                )
        });
    }
    false
}

/// Whether the name at `id` is the class-head-name or enum-head-name of a
/// definition. Read from Kiln's records alone: the declaration written at the
/// name, and the braces of the extent that declares it there. An explicit
/// instantiation, a specialization that is only declared, an opaque enum
/// declaration, a friend and a use have none.
///
/// It says nothing about whether the name may take a qualifier at all. A check
/// of that reads the same declaration, and should share this one.
fn defines_tag(ast: &Ast, id: WrittenRefId) -> bool {
    let refs = &ast.written_refs;
    let name = refs.get(id).range.lo;
    refs.declared(id).is_some_and(|d| {
        matches!(ast.decls.get(d).kind(), DeclKind::CXXRecord | DeclKind::Enum)
            // Each written redeclaration has its own declaration and row: a guard only.
            && ast.decl_extents.rows_of(d).any(|e| e.name.lo == name && e.body.is_valid())
    })
}

/// Verifies that `target`'s projected namespace path in `session` matches
/// `view`'s moved path under `rule` (`from -> to`), using Kiln's recorded
/// namespace chain alone.
fn projected_path_matches_moved_view(
    ast: &Ast,
    rule: &MigrateRule,
    session: &RequalSession<'_, '_>,
    view: DeclId,
    target: NsRef,
) -> bool {
    let Some(view_components) = view_path(ast, view) else {
        return false;
    };
    let from = &rule.from;
    if view_components.len() < from.len()
        || view_components.iter().any(|c| c.name.is_none())
        || view_components[..from.len()]
            .iter()
            .zip(from)
            .any(|(c, f)| c.name.map(|s| ast.symbols().as_str(s).as_bytes()) != Some(f.as_slice()))
    {
        return false;
    }
    let mut expected: Vec<&[u8]> = rule.to.iter().map(Vec::as_slice).collect();
    expected.extend(
        view_components[from.len()..]
            .iter()
            .filter_map(|c| c.name.map(|s| ast.symbols().as_str(s).as_bytes())),
    );
    let mut actual: Vec<&[u8]> = Vec::new();
    let mut cur = target;
    for _ in 0..MAX_DEPTH {
        let Ok(ns) = session.projected_namespace(cur) else {
            return false;
        };
        let Some(parent) = ns.parent else {
            actual.reverse();
            return actual == expected;
        };
        if ns.anonymous {
            return false;
        }
        let Some(name) = ns.name else {
            return false;
        };
        actual.push(ast.symbols().as_str(name).as_bytes());
        cur = parent;
    }
    false
}

/// Writes the path returned by the exact-site query for a retained (`Side::S`)
/// or moving (`Side::M`) out-of-line declarator. For a member anchor the
/// untouched suffix, including the member, lies outside this claim.
fn split_declarator(
    ask: &Ask<'_>,
    session: &RequalSession<'_, '_>,
    side: Side,
    view: DeclId,
    replaced: usize,
    anchor: AnchorPiece,
) -> Result<Spelled, Reason> {
    let refuse = Reason::DeclaratorPlacementUnknown;
    let ast = ask.unit.ast();
    let replaced = u8::try_from(replaced).map_err(|_| refuse)?;
    let declaration = ast.written_refs.declared(ask.terminal).ok_or(refuse)?;
    let member = ast.decls.get(declaration).ctx().is_some_and(|c| ast.decls.record(c).is_some());
    let target = match side {
        Side::S => NsRef::Real(ast.primary_context(view)),
        Side::M => {
            let target_row = if member { ask.anchor } else { ask.terminal };
            let target =
                projected_respell_target(session, target_row, replaced).map_err(|_| refuse)?;
            if target == NsRef::Real(ast.primary_context(view))
                || !projected_path_matches_moved_view(ast, ask.rule, session, view, target)
            {
                return Err(refuse);
            }
            target
        }
        Side::Out => return Err(refuse),
    };
    let names = |prefix: Vec<Symbol>| {
        prefix.iter().map(|s| s.as_str(ast.symbols()).as_bytes().to_vec()).collect()
    };
    let query = |form| {
        if member {
            respell_member_declarator_admissible(session, ask.terminal, replaced, target, form)
        } else {
            respell_namespace_declarator_admissible(session, ask.terminal, replaced, target, form)
        }
    };
    let (file, lo, hi) = ask.site;
    let sm = ask.unit.sm();
    let unrooted = query(MemberDeclaratorForm::Unrooted);
    if side == Side::S
        && let Ok(edit) = &unrooted
        && let Some(UnchangedDeclarator::CLanguageLinkage(_)) = edit.unchanged
    {
        // Kiln WP-4731 certifies the written declarator-id. Keep its
        // original binding obligation at that exact site without an edit.
        return match anchor.piece {
            Piece::Spelled { key, .. }
                if anchor.lo == lo
                    && sm.offset_of(edit.declarator_id.lo) == Some((file, lo))
                    && sm.offset_of(edit.declarator_id.hi) == Some((file, hi)) =>
            {
                Ok(Spelled::KeepCertified(key))
            }
            _ => Err(refuse),
        };
    }
    match respell_admissible(session, ask.terminal, replaced, target, true) {
        Ok(prefix) => return Ok(Spelled::Replace(spelled(true, names(prefix), anchor, 3))),
        // Kiln WP-5408: a retained C-language-linkage definition has no rooted
        // spelling; it is kept as written.
        Err(RequalReason::Unchanged(UnchangedDeclarator::CLanguageLinkage(_))) => {
            return kept_as_written(ask, &anchor);
        }
        Err(_) => {}
    }
    if let Ok(edit) = unrooted
        && !edit.is_unchanged()
        && sm.offset_of(edit.declarator_id.lo) == Some((file, lo))
        && sm.offset_of(edit.declarator_id.hi).is_some_and(|(f, end)| f == file && end >= hi)
    {
        return Ok(Spelled::Replace(spelled(false, names(edit.namespace_prefix), anchor, 1)));
    }
    if let Ok(edit) = query(MemberDeclaratorForm::ParenthesizedRooted)
        && !edit.is_unchanged()
        && sm.offset_of(edit.declarator_id.lo) == Some((file, lo))
        && sm.offset_of(edit.declarator_id.hi) == Some((file, hi))
    {
        let mut out = spelled(true, names(edit.namespace_prefix), anchor, 3);
        let Some(Piece::Literal(leading)) = out.pieces.first_mut() else { return Err(refuse) };
        leading.insert(0, b'(');
        out.pieces.push(Piece::Literal(b")".to_vec()));
        return Ok(Spelled::Replace(out));
    }
    Err(refuse)
}

/// Kiln's keep-as-written verdict for a declarator
/// (`RequalReason::Unchanged`, WP-5408): no edit. The name keeps its binding
/// obligation at the exact site, so the site must be the keyed anchor alone;
/// any other site refuses.
fn kept_as_written(ask: &Ask<'_>, anchor: &AnchorPiece) -> Result<Spelled, Reason> {
    match &anchor.piece {
        Piece::Spelled { key, .. } if anchor.lo == ask.site.1 => Ok(Spelled::KeepCertified(*key)),
        _ => Err(Reason::DeclaratorPlacementUnknown),
    }
}

/// A retained declarator under the plan's projection with directive
/// retargets ([`Ask::keep_verdict`]): Kiln's keep-as-written verdict for the
/// rooted spelling (WP-5408) keeps it as written; anything else refuses, since
/// that projection certifies no declarator spelling.
fn projected_keep(
    ask: &Ask<'_>,
    session: &RequalSession<'_, '_>,
    view: DeclId,
    replaced: usize,
    anchor: &AnchorPiece,
) -> Result<Spelled, Reason> {
    let refuse = Reason::DeclaratorPlacementUnknown;
    let replaced = u8::try_from(replaced).map_err(|_| refuse)?;
    let target = NsRef::Real(ask.unit.ast().primary_context(view));
    match respell_admissible(session, ask.terminal, replaced, target, true) {
        Err(RequalReason::Unchanged(UnchangedDeclarator::CLanguageLinkage(_))) => {
            kept_as_written(ask, anchor)
        }
        _ => Err(refuse),
    }
}

fn spelled(lead: bool, path: Vec<Vec<u8>>, anchor: AnchorPiece, rung: u8) -> Replacement {
    let mut pieces = Vec::with_capacity(path.len() * 2 + 2);
    let (colons, left) = separators(path.len() + usize::from(lead), lead, anchor.space);
    let mut colons = colons.into_iter().map(Piece::Literal);
    if lead {
        pieces.extend(colons.next());
    }
    for (comp, colons) in path.into_iter().zip(colons) {
        pieces.push(Piece::Identifier { text: comp, key: None });
        pieces.push(colons);
    }
    let unkeyed = matches!(anchor.piece, Piece::Identifier { key: None, .. } | Piece::Literal(_));
    push_literal(&mut pieces, left);
    match anchor.piece {
        Piece::Literal(tail) => push_literal(&mut pieces, tail),
        piece => pieces.push(piece),
    }
    Replacement { pieces, rung, unkeyed }
}

/// The `count` separators of a replacement, the first a leading `::` with `lead`, each
/// with the white space of the written name: the last gap of the name is at the last
/// separator, and so on towards the front, each on the side of the `::` where it was. The
/// white space of the gaps that the replacement has no separator for stands before that
/// of its first one. Without a separator it is left, for the front of the anchor.
fn separators(count: usize, lead: bool, space: Vec<Space>) -> (Vec<Vec<u8>>, Vec<u8>) {
    let plain = count.saturating_sub(space.len());
    let surplus = space.len().saturating_sub(count);
    let mut space = space.into_iter();
    let mut left: Vec<u8> = space.by_ref().take(surplus).flatten().flatten().collect();
    let mut out = Vec::with_capacity(count);
    for at in 0..count {
        let [before, after] = if at < plain { None } else { space.next() }.unwrap_or_default();
        let mut text = std::mem::take(&mut left);
        text.extend(before);
        // Nothing of the replacement stands before a leading `::`.
        let colons = if lead && at == 0 { 0 } else { text.len() };
        text.splice(colons..colons, *b"::");
        text.extend(after);
        out.push(text);
    }
    (out, left)
}

/// Appends `text`. No literal piece is empty and no two are neighbours
/// (`spec/edits.md`).
fn push_literal(pieces: &mut Vec<Piece>, text: Vec<u8>) {
    if text.is_empty() {
        return;
    }
    match pieces.last_mut() {
        Some(Piece::Literal(prev)) => prev.extend_from_slice(&text),
        _ => pieces.push(Piece::Literal(text)),
    }
}

/// Kiln's answer for a declarator at its written position.
enum InPlace {
    /// The certified path, written after a leading `::`.
    Path(Vec<Vec<u8>>),
    /// `RequalReason::Unchanged`: keep the declarator as written (WP-5408).
    Unchanged,
}

/// The whole-namespace view may need to move an unrelated reopening.
/// Kiln can instead check the declarator at its written position using
/// exactly the lexical openings that the plan renames in place.
fn in_place_path(ask: &Ask<'_>, view: DeclId) -> Result<InPlace, Why> {
    let ast = ask.unit.ast();
    let refs = &ast.written_refs;
    let ([_], [new_root]) = (ask.rule.from.as_slice(), ask.rule.to.as_slice()) else {
        return Err(R::InPlaceRuleNotSimple.into());
    };
    if refs.get(ask.anchor).role != RefRole::Redecl {
        return Err(R::InPlaceNotRedecl.into());
    }
    let definition = refs.declared(ask.anchor).ok_or(R::InPlaceNoDeclaration)?;
    let decl = ast.decls.get(definition);
    let member = ast.decls.lexical_ctx(definition) == Some(ast.tu)
        && decl.ctx().is_some_and(|owner| {
            ast.decls.get(owner).kind() == DeclKind::Namespace
                && ast.primary_context(owner) == ast.primary_context(view)
        });
    let query = || -> Result<Result<Vec<Symbol>, RequalReason>, Why> {
        let openings = ask.world.in_place_openings(view).ok_or(R::InPlaceOpeningsUnknown)?;
        if openings.is_empty() {
            return Err(R::InPlaceNoOpenings.into());
        }
        let session = ask.requal.ok_or(R::InPlaceNoSession)?;
        let name = std::str::from_utf8(new_root).map_err(|_| R::InPlaceToNotUtf8)?;
        Ok(respell_out_of_line_in_place(session, ask.anchor, &openings, ast.symbols().intern(name)))
    };
    // Not a refusal (Kiln WP-5408): an unqualified C-language-linkage
    // definition outside the renamed openings names the same entity as written
    // (`[dcl.link]/6-7`), and a rooted declarator-id would remove its own
    // binding. Its name binds where it is written, so it is no member of the
    // view's namespace; only Kiln's verdict keeps it.
    let kept = |answer: &Result<Vec<Symbol>, RequalReason>| {
        matches!(answer, Err(RequalReason::Unchanged(UnchangedDeclarator::CLanguageLinkage(_))))
    };
    if !member {
        return match query() {
            Ok(answer) if kept(&answer) => Ok(InPlace::Unchanged),
            _ => Err(R::InPlaceNotNamespaceMember.into()),
        };
    }
    match query()? {
        Ok(path) => Ok(InPlace::Path(
            path.into_iter().map(|part| ast.symbols().as_str(part).as_bytes().to_vec()).collect(),
        )),
        answer if kept(&answer) => Ok(InPlace::Unchanged),
        Err(_) => Err(R::InPlaceKilnRefused.into()),
    }
}

/// A class-name anchor can replace the certified namespace prefix while
/// leaving the rest of the declarator verbatim. Kiln certifies the terminal
/// redeclaration from its original scope under the selected root openings.
fn in_place_member_path(
    ask: &Ask<'_>,
    view: DeclId,
    components: &[WrittenRefId],
    anchor_lo: u32,
) -> Result<Vec<Vec<u8>>, Reason> {
    let refusal = Reason::DeclaratorPlacementUnknown;
    let ast = ask.unit.ast();
    let refs = &ast.written_refs;
    let ([_], [new_root]) = (ask.rule.from.as_slice(), ask.rule.to.as_slice()) else {
        return Err(refusal);
    };
    let session = ask.requal.ok_or(refusal)?;
    let openings = ask.world.in_place_openings(view).ok_or(refusal)?;
    let name = std::str::from_utf8(new_root).map_err(|_| refusal)?;
    let edit = respell_member_declarator_in_place(
        session,
        ask.terminal,
        &openings,
        ast.symbols().intern(name),
        MemberDeclaratorForm::Unrooted,
    )
    .map_err(|_| refusal)?;

    // The block plan is fixed here. Reference edits in other macro arguments
    // have not been joined, so their coverage cannot certify this declarator.
    if !edit.macro_argument_edits.is_empty()
        || edit
            .renamed_headers
            .iter()
            .any(|header| !ask.world.renames_at(header.opening, header.site))
    {
        return Err(refusal);
    }

    let prefix = edit.replace_namespace;
    let (file, lo, _) = ask.site;
    let first = refs.get(*components.first().ok_or(refusal)?);
    let class = refs.get(ask.anchor);
    if prefix.lo != first.range.lo
        || prefix.hi != class.range.lo
        || ask.unit.sm().offset_of(prefix.lo) != Some((file, lo))
        || ask.unit.sm().offset_of(prefix.hi) != Some((file, anchor_lo))
    {
        return Err(refusal);
    }
    Ok(edit
        .declarator
        .namespace_prefix
        .into_iter()
        .map(|part| ast.symbols().as_str(part).as_bytes().to_vec())
        .collect())
}

/// The white space of a gap between two components of a written name, or of the one
/// behind a leading `::`: before its `::` and after it.
type Space = [Vec<u8>; 2];

/// The anchor's piece and the byte where it starts inside the claim.
#[derive(Clone)]
struct AnchorPiece {
    piece: Piece,
    lo: u32,
    /// The white space between the components of the written name, in source
    /// order; none if it has none.
    space: Vec<Space>,
}

/// Whether `row` is a qualified namespace operator or literal-operator
/// redeclaration or expression whose multi-token name `operator_anchor` can
/// spell (WP-306, WP-766).
pub(super) fn qualified_operator_anchor(ast: &Ast, id: WrittenRefId, row: &WrittenRef) -> bool {
    let refs = &ast.written_refs;
    if !matches!(row.role, RefRole::Redecl | RefRole::Expr) {
        return false;
    }
    let require_selected = row.entity.is_some();
    let named = row
        .found
        .or(row.entity)
        .or_else(|| refs.whole_definition_set(id)?.ok()?.decls.first().map(|c| c.found));
    let is_operator = named.is_some_and(|decl| {
        let name = ast.decls.get(decl).name();
        name.as_operator().is_some() || name.as_literal_operator().is_some()
    });
    is_operator
        && refs.routes(id).iter().any(|route| {
            matches!(route.kind, RouteKind::Qualified { .. })
                && (!require_selected || refs.route_selected(id, route))
        })
}

/// The multi-token using-declarators for which Kiln checks the nominated
/// namespace, terminal spelling and complete introduced set (WP-5230).
pub(super) fn operator_using(ast: &Ast, row: &WrittenRef) -> bool {
    row.role == RefRole::UsingDecl
        && row.found.or(row.entity).is_some_and(|decl| {
            let name = ast.decls.get(decl).name();
            name.as_operator().is_some() || name.as_literal_operator().is_some()
        })
}

/// Ordinary qualified identifier using-declarations need this proof only
/// when a claim would rewrite replacement-list text shared by expansions.
pub(super) fn checked_using(ast: &Ast, row: &WrittenRef, body: bool) -> bool {
    operator_using(ast, row)
        || body
            && matches!(row.qualifier.link(), QualLink::Entry(_))
            && super::super::holder::using_decl_of_row(ast, row).is_some()
            && row
                .found
                .or(row.entity)
                .is_some_and(|decl| ast.decls.get(decl).name().as_ident().is_some())
}

fn checked_using_spelling(
    ask: &Ask<'_>,
    qualifiers: usize,
    anchor: AnchorPiece,
) -> Result<Spelled, Why> {
    let refuse = if ask.tier == Tier::MacroBody {
        Reason::MacroBody
    } else {
        Reason::DeclaratorPlacementUnknown
    };
    let ast = ask.unit.ast();
    let row = ast.written_refs.get(ask.anchor);
    let session = ask.retained_session().ok_or(refuse)?;
    let named = ast.strip_shadow(row.found.or(row.entity).ok_or(refuse)?);
    let target = session.projected_owner(named).map_err(|_| refuse)?;
    let replaced = u8::try_from(qualifiers).map_err(|_| refuse)?;
    if ask.tier == Tier::MacroBody {
        if !matches!(anchor.piece, Piece::Spelled { .. }) {
            return Err(refuse.into());
        }
        check_using_body(session, ask.anchor, replaced, target, ask.site)?;
    }
    // Kiln's keep-as-written verdict (WP-5408) is for a C-language-linkage
    // definition, never a using-declarator: every `Err` refuses.
    let prefix =
        respell_admissible(session, ask.anchor, replaced, target, true).map_err(|_| refuse)?;
    let path =
        prefix.into_iter().map(|sym| ast.symbols().as_str(sym).as_bytes().to_vec()).collect();
    Ok(Spelled::Replace(spelled(true, path, anchor, 3)))
}

/// Require the placement certificate's recorded body site to match the edit
/// site. Per-landing admissibility (including `row` itself) is enforced by
/// `respell_admissible` via Kiln's `landing::certify`.
fn check_using_body(
    session: &RequalSession<'_, '_>,
    row: WrittenRefId,
    replaced: u8,
    target: NsRef,
    site: Site,
) -> Result<(), Reason> {
    let cert = placement_certificate(session, row, replaced, target, true)
        .map_err(|_| Reason::MacroBody)?;
    if (cert.site.file, cert.site.lo, cert.site.hi) != site
        || !matches!(cert.site.place, Place::Body { .. })
    {
        return Err(Reason::MacroBody);
    }
    Ok(())
}

/// The first declaration the lookup at the template definition found for `anchor`;
/// none when Kiln marks what it found as not whole.
fn definition_candidate(refs: &WrittenRefs, anchor: WrittenRefId) -> Option<DeclId> {
    refs.whole_definition_set(anchor)?.ok()?.decls.first().map(|c| c.found)
}

/// An identifier, a recorded namespace operator or literal-operator
/// redeclaration or expression, or a namespace operator using-declarator.
/// Resolved operator anchors retain their key; definition-set operator
/// anchors are written unkeyed (`Piece::Literal`).
///
/// The anchor carries the white space of the written name ([`gap_space`]).
fn anchor_piece(ask: &Ask<'_>, keys: &mut Keys<'_>, definition: bool) -> Result<AnchorPiece, Why> {
    let mut anchor = anchor_token(ask, keys, definition)?;
    let (components, global) = chain(ask.unit.ast(), ask.anchor)?;
    let qualifiers = &components[..components.len() - 1];
    anchor.space = gap_space(ask, qualifiers, global, Some(anchor.lo))?;
    Ok(anchor)
}

/// [`anchor_piece`] before the text around it is checked.
fn anchor_token(ask: &Ask<'_>, keys: &mut Keys<'_>, definition: bool) -> Result<AnchorPiece, Why> {
    let ast = ask.unit.ast();
    let refs = &ast.written_refs;
    let r = refs.get(ask.anchor);
    let named = if definition {
        // The closed-set obligation proves the binding. Use a recorded candidate
        // only for the terminal identifier's spelling, checked at the token.
        definition_candidate(refs, ask.anchor)
    } else {
        r.found.or(r.entity)
    };
    let name = ast.decls.get(named.ok_or(R::AnchorUnnamed)?).name();
    let key = if definition {
        None
    } else {
        r.entity.and_then(|e| keys.key_id(slip_kiln::written::origin(ask.unit, e)).ok())
    };
    if let Some(sym) = name.as_ident() {
        // The declarator of a using-declaration that names an overload set
        // has no one entity to key: its row's entity is the first target
        // this reader saw, and the set can differ by reader. Its anchor is
        // written unkeyed; the digest comparison of the using-declaration and
        // of every use through it carries what the set denotes
        // (spec/migrate.md §11.5). A macro body's anchor keeps its key: where
        // its landings have different ones, they combine into one edit without a key
        // (WP-1055).
        let overload_set = ask.tier != Tier::MacroBody && names_overload_set(ast, r);
        let key = key.filter(|_| !overload_set);
        let text = ast.symbols().as_str(sym).as_bytes().to_vec();
        let (file, lo, hi) = ask.site;
        let (f, l, h) = if ask.tier == Tier::MacroBody {
            let (f, l, h) =
                ask.sites.body_token(r.range, &text).ok_or(R::AnchorBodyTokenUnlocated)?;
            (f, u64::from(l), u64::from(h))
        } else {
            anchor_token_at(&ask.sites.name_token(r.range, &text), ask.tier)?
        };
        let l = u32::try_from(l).map_err(|_| R::AnchorOffsetOverflow)?;
        if f != file || h != u64::from(hi) || l < lo {
            return Err(R::AnchorOutsideSite.into());
        }
        if !matches!(r.qualifier.link(), QualLink::Entry(_) | QualLink::Global) && l != lo {
            return Err(R::AnchorNotAtSiteStart.into());
        }
        let piece = match key {
            Some(key) => Piece::Spelled { key, text },
            None => Piece::Identifier { text, key: None },
        };
        return Ok(AnchorPiece { piece, lo: l, space: Vec::new() });
    }

    if ask.anchor == ask.terminal && operator_using(ast, r) {
        return using_operator_anchor(ask, r, key.ok_or(R::OperatorUnkeyed)?);
    }

    let refs = &ast.written_refs;
    let is_operator = name.as_operator().is_some() || name.as_literal_operator().is_some();
    if !matches!(r.role, RefRole::Redecl | RefRole::Expr)
        || !is_operator
        || !refs.routes(ask.anchor).iter().any(|route| {
            matches!(route.kind, RouteKind::Qualified { .. })
                && (definition || refs.route_selected(ask.anchor, route))
        })
    {
        return Err(R::OperatorNotQualifiedRedecl.into());
    }
    let (lo, text) = operator_anchor(ask, r)?;
    let piece = if definition {
        Piece::Literal(text)
    } else {
        Piece::Spelled { key: key.ok_or(R::OperatorUnkeyed)?, text }
    };
    Ok(AnchorPiece { piece, lo, space: Vec::new() })
}

/// Whether `row` is the declarator of a using-declaration (Kiln makes the
/// `Using` its enclosing declaration) that names an overload set, read from
/// Kiln's record of what it names (`Ast::using_named`): more than one target,
/// or a function or function template target (another reader may see more
/// members of its set). A using-declaration of one class, variable or
/// enumerator, a `using enum` and a using-directive are not one.
fn names_overload_set(ast: &Ast, row: &WrittenRef) -> bool {
    let Some(using) = super::super::holder::using_decl_of_row(ast, row) else {
        return false;
    };
    // `using_named` lists the enumerators a `using enum` introduces; its row
    // names the enumeration, one entity (WP-580).
    if ast.decls.get(using).kind() == DeclKind::UsingEnum {
        return false;
    }
    let mut targets = ast.using_named(using);
    targets.len() > 1
        || targets.any(|named| {
            let kind = ast.decls.get(named.target).kind();
            kind.is_function() || kind == DeclKind::FunctionTemplate
        })
}

/// Copy the compiler's terminal span verbatim. Spelling and placement are
/// checked by Kiln before the claim is written.
fn using_operator_anchor(ask: &Ask<'_>, row: &WrittenRef, key: Digest) -> Result<AnchorPiece, Why> {
    let (file, lo, hi) = ask.site;
    let terminal = match ask.tier {
        Tier::File => file_range_of_span_in(&ask.unit.tokens(), row.range),
        Tier::MacroBody => body_range(ask.unit, row.range).map(|body| body.range),
        Tier::MacroArgument => None,
    }
    .ok_or(R::OperatorRangeUnlocated)?;
    let keyword_end = ask.unit.token_end(row.range.lo).ok_or(R::OperatorKeywordEndUnknown)?;
    let keyword = Span::new(row.range.lo, keyword_end);
    let clean = match ask.tier {
        Tier::MacroBody => ask
            .sites
            .body_token(keyword, b"operator")
            .is_some_and(|(f, start, _)| f == file && start == terminal.lo),
        Tier::File => matches!(
            ask.sites.name_token(keyword, b"operator"),
            Located::At { file: f, lo: start, tier: tiers::T0, macro_site: None, .. }
                if f == file && start == u64::from(terminal.lo)
        ),
        Tier::MacroArgument => false,
    };
    if !clean
        || terminal.file != file
        || terminal.tier != ask.tier
        || terminal.lo < lo
        || terminal.hi != hi
    {
        return Err(R::OperatorRangeMismatch.into());
    }
    let text = ask
        .unit
        .sm()
        .text(file)
        .as_bytes()
        .get(terminal.lo as usize..hi as usize)
        .ok_or(R::OperatorRangeMismatch)?
        .to_vec();
    let piece = Piece::Spelled { key, text };
    Ok(AnchorPiece { piece, lo: terminal.lo, space: Vec::new() })
}

/// Copies the compiler's multi-token operator name verbatim from its recorded
/// range. The `operator` keyword goes through the same file, ownership and
/// macro checks as an identifier; copying the recorded terminal bytes preserves
/// valid spellings such as `operator +`, `operator and`, `operator"" _x`, and
/// comments inside the operator-id without token walking.
fn operator_anchor(ask: &Ask<'_>, row: &WrittenRef) -> Result<(u32, Vec<u8>), Why> {
    let (file, lo, hi) = ask.site;
    let keyword_end = ask.unit.token_end(row.range.lo).ok_or(R::OperatorKeywordEndUnknown)?;
    let keyword = Span::new(row.range.lo, keyword_end);
    let (keyword_file, keyword_lo) = match ask.sites.name_token(keyword, b"operator") {
        Located::At { file, lo, tier: tiers::T0, macro_site: None, .. }
            if ask.tier == Tier::File =>
        {
            (file, lo)
        }
        Located::At { file, lo, tier: tiers::T1, .. } if ask.tier == Tier::MacroArgument => {
            (file, lo)
        }
        _ => return Err(R::OperatorKeywordUnlocated.into()),
    };
    let range =
        file_range_of_span_in(&ask.unit.tokens(), row.range).ok_or(R::OperatorRangeUnlocated)?;
    let hi_tier_ok = match ask.tier {
        Tier::File => !row.range.hi.is_macro(),
        Tier::MacroArgument => row.range.hi.is_macro(),
        Tier::MacroBody => false,
    };
    if keyword_file != file
        || range.file != file
        || range.tier != ask.tier
        || !hi_tier_ok
        || u64::from(range.lo) != keyword_lo
        || range.lo < lo
        || range.hi != hi
    {
        return Err(R::OperatorRangeMismatch.into());
    }
    let text = ask
        .unit
        .sm()
        .text(file)
        .as_bytes()
        .get(range.lo as usize..hi as usize)
        .ok_or(R::OperatorRangeMismatch)?
        .to_vec();
    Ok((range.lo, text))
}

/// Row 110 (WP-249 FR1, WP-904): the white space between the components of the
/// written name, which the replacement writes again ([`separators`]). The claim site holds the
/// name's recorded tokens and, between them, a `::` with nothing or white space
/// around it; a respelling replaces the whole site, so it would drop anything
/// else (`a::/*c*/b`), and such a site is refused `comment_in_name`.
///
/// Kiln records each component's token (`range`) and a leading `::` (the site's
/// start). Where each gap between them is as long as its `::` (the leading gap 2
/// bytes with a leading `::` and 0 without), there is nothing to keep. Any other
/// site is asked of Kiln once ([`written_space`]).
fn gap_space(
    ask: &Ask<'_>,
    qualifiers: &[WrittenRefId],
    global: bool,
    anchor_lo: Option<u32>,
) -> Result<Vec<Space>, Why> {
    let ast = ask.unit.ast();
    let (file, lo, hi) = ask.site;
    let mut components = Vec::with_capacity(qualifiers.len() + 1);
    // Whether a gap holds more than its `::`. From there on every refusal is
    // `comment_in_name`.
    let mut loose = false;
    let held = |loose: bool, why: R| if loose { Reason::CommentInName.into() } else { why.into() };
    let mut at = lo;
    for (i, &c) in qualifiers.iter().enumerate() {
        let r = token_range_or_why(ask.unit, ast.written_refs.get(c).range)
            .map_err(|_| held(loose, R::QualifierTokenUnlocated))?;
        if r.file != file || r.tier != ask.tier || r.lo < lo || r.hi > hi {
            return Err(held(loose, R::QualifierTokenOutsideSite));
        }
        loose |= r.lo.checked_sub(at) != Some(if i > 0 || global { 2 } else { 0 });
        components.push((r.lo, r.hi));
        at = r.hi;
    }
    if let Some(anchor_lo) = anchor_lo {
        let want = if !qualifiers.is_empty() || global { 2 } else { 0 };
        loose |= anchor_lo.checked_sub(at) != Some(want);
        components.push((anchor_lo, hi));
    } else if qualifiers.is_empty() || at != hi {
        // A head site ends at its last qualifier component (H2).
        return Err(held(loose, R::HeadExtentMismatch));
    }
    if !loose {
        return Ok(Vec::new());
    }
    written_space(ask, &components, global).ok_or_else(|| Reason::CommentInName.into())
}

/// The bytes of every gap of the claim site on each side of its `::`, in
/// source order, when Kiln answers `WhiteSpace` for each gap. Kiln also says
/// where the `::` stands. The bytes are copied and never read.
fn written_space(ask: &Ask<'_>, components: &[(u32, u32)], global: bool) -> Option<Vec<Space>> {
    let (file, lo, hi) = ask.site;
    let gaps = ask.unit.name_gaps(file, (lo, hi), components, global).ok()?;
    // Each gap's end is the start of a component: of all, or of all but the first.
    let (starts, mut at) =
        if global { (components, lo) } else { (components.get(1..)?, components.first()?.1) };
    if gaps.len() != starts.len() {
        return None;
    }
    let text = ask.unit.sm().text(file).as_bytes();
    let mut space = Vec::new();
    for (gap, &(start, end)) in gaps.iter().zip(starts) {
        let (NameGap::WhiteSpace, Some((from, to))) = (gap.kind, gap.colons) else { return None };
        let bytes = |lo: u32, hi: u32| text.get(lo as usize..hi as usize).map(<[u8]>::to_vec);
        space.push([bytes(at, from)?, bytes(to, start)?]);
        at = end;
    }
    Some(space)
}

/// H2 (design macro-viability §3.1): the pieces of a head site, the rooted
/// path of `view` on `side` (`::` and its components, each an identifier
/// without a key), always rung 3; for a `Reroot` (`rung`), the written
/// head with its root respelled, led by `::`. The head's tokens are the site's alone,
/// separated by a `::` and white space ([`gap_space`]); an inline component the
/// head does not write is `inline_view` (R4), as for a whole name. The
/// anchor's identity is the head obligation's (§3.4), not a piece's.
fn head_pieces(
    ask: &Ask<'_>,
    qualifiers: &[WrittenRefId],
    global: bool,
    form: Form,
    side: Side,
    view: DeclId,
) -> Result<Spelled, Why> {
    let ast = ask.unit.ast();
    let space = gap_space(ask, qualifiers, global, None)?;
    if form == Form::Reroot {
        // The written head is rooted by its spelling (its leader names the
        // root or a namespace above it): its root respelled, led by `::`.
        let (_, path) = reroot(ask, true)?;
        return Ok(Spelled::Replace(head_replacement(true, path, space)));
    }
    let image = image_path(ask, side, view)?;
    image.lookup.map_err(ImageLookupError::reason)?;
    let image = image.components;
    let written: Vec<DeclId> =
        ask.qualifiers.iter().filter_map(|set| one_namespace(ast, set).map(|(ns, _)| ns)).collect();
    if image.iter().any(|c| c.inline && !written.contains(&c.ns)) {
        return Err(Reason::InlineView.into());
    }
    let path = image.into_iter().map(|c| c.text).collect();
    Ok(Spelled::Replace(head_replacement(true, path, space)))
}

/// The spelling of a head site, whose qualifier is `qualifiers`.
fn head_spelling(
    ask: &Ask<'_>,
    qualifiers: &[WrittenRefId],
    global: bool,
    form: Form,
    (side, view): (Side, DeclId),
) -> Result<BuiltSpelling, Why> {
    if ask.tier == Tier::File {
        return file_head_pieces(ask, qualifiers, global, form, (side, view));
    }
    // This head's replacement is always led by `::`, and Kiln has no
    // exact-site declarator proof for a head site.
    if !global && function_or_variable_declarator(ask.unit.ast(), ask.terminal) {
        return Err(Reason::DeclaratorPlacementUnknown.into());
    }
    let rung = if form == Form::Reroot { JudgeRung::Reroot } else { JudgeRung::Rooted };
    head_pieces(ask, qualifiers, global, form, side, view)
        .map(|spelling| BuiltSpelling::certified(spelling, rung))
}

/// WP-1034: the pieces of a head in file text, the path that the whole name
/// would get if its anchor were file text too, without the anchor.
fn file_head_pieces(
    ask: &Ask<'_>,
    qualifiers: &[WrittenRefId],
    global: bool,
    form: Form,
    (side, view): (Side, DeclId),
) -> Result<BuiltSpelling, Why> {
    let space = gap_space(ask, qualifiers, global, None)?;
    let (lead, path) = if form == Form::Reroot {
        reroot(ask, global)?
    } else {
        let image = image_path(ask, side, view)?;
        image.lookup.map_err(ImageLookupError::reason)?;
        image_spelling(ask, form, !global, (view, &image.components))?
    };
    let rung = if form == Form::Written && lead { JudgeRung::Rooted } else { form.rung() };
    let mut replacement = head_replacement(lead, path, space);
    if form == Form::Reroot || form == Form::Written && (global || !lead) {
        replacement.rung = 1;
    }
    Ok(BuiltSpelling::certified(Spelled::Replace(replacement), rung))
}

/// A head's pieces: the components of `path`, each an identifier without a
/// key, with `::` between them and, with `lead`, before the first, and the
/// white space of the written head; rung 3.
fn head_replacement(lead: bool, path: Vec<Vec<u8>>, space: Vec<Space>) -> Replacement {
    let mut pieces = Vec::with_capacity(path.len() * 2);
    let (colons, left) = separators(path.len() - usize::from(!lead), lead, space);
    let mut colons = colons.into_iter();
    for (i, text) in path.into_iter().enumerate() {
        if lead || i > 0 {
            pieces.extend(colons.next().map(Piece::Literal));
        }
        pieces.push(Piece::Identifier { text, key: None });
    }
    push_literal(&mut pieces, left);
    Replacement { pieces, rung: 3, unkeyed: false }
}

/// The single namespace a qualifier component's found set names, if one.
fn one_namespace(ast: &Ast, set: &[DeclId]) -> Option<(DeclId, bool)> {
    let mut out: Option<(DeclId, bool)> = None;
    for &d in set {
        let (ns, alias) = component_namespace(ast, d)?;
        match out {
            Some((n, _)) if n != ns => return None,
            Some((n, a)) => out = Some((n, a || alias)),
            None => out = Some((ns, alias)),
        }
    }
    out
}

/// A component of the image path: the namespace it names now (`None` for a
/// namespace `--to` creates) and its text.
struct ImageComponent {
    ns: DeclId,
    text: Vec<u8>,
    inline: bool,
}

struct ImagePath {
    components: Vec<ImageComponent>,
    lookup: Result<(), ImageLookupError>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImageLookupError {
    Lookup(R),
    Structure(R),
    /// A macro in the text of a moved opening is not the same at every place where
    /// the question pastes that opening ([`admit_moved_verdict`]). The edit pastes
    /// nothing. Only the name in a macro body goes on from here (WP-1113).
    PastedMacro(R),
    /// The view moves with an unnamed namespace, which no path names. The path is
    /// that of the named namespaces around it, and qualified lookup goes on
    /// from the last one into the unnamed one only where it finds no member of
    /// that name first ([namespace.qual]). Nothing here says whether it does,
    /// so only a judged image can take such a spelling (WP-858).
    Unnamed,
}

impl ImageLookupError {
    /// The legacy code groups lookup and counterfactual layout failures.
    /// `Unanswerable` supplies no verdict on the actual rendered image. A
    /// typed structural or placement refusal still stops this candidate.
    fn query(reason: R, error: NsViewError) -> Self {
        match error {
            NsViewError::Unanswerable(_) => Self::Lookup(reason),
            NsViewError::NotPlainText(_)
            | NsViewError::NoSuchDecl(_)
            | NsViewError::NoSuchNewNs(_)
            | NsViewError::NotANamespace(_)
            | NsViewError::RehomeNotNamespace(_)
            | NsViewError::InvalidRename(_)
            | NsViewError::OverlappingRename(_)
            | NsViewError::MacroNamespaceName { .. }
            | NsViewError::SharedMacroToken { .. }
            | NsViewError::MacroOperatorOrDirective(_)
            | NsViewError::ImportedOrPchNamespace(_)
            | NsViewError::RenameComposedWithEdit
            | NsViewError::NamespaceInAddRemove(_)
            | NsViewError::NotAMember { .. }
            | NsViewError::ParentCycle(_)
            | NsViewError::MacroStateDiffers(_)
            | NsViewError::MacroStateUnknown
            | NsViewError::InlineNamespaceCollision(_)
            | NsViewError::SplitRedeclaration(_)
            | NsViewError::PositionBuiltin
            | NsViewError::InvalidAddedDirective(_)
            | NsViewError::InvalidDirectivePairs(_)
            | NsViewError::InvalidDirectiveRespelling(_)
            | NsViewError::InvalidSynthetic(_)
            | NsViewError::Forwarder(_)
            | NsViewError::UsingNamesNothing(_)
            | NsViewError::LayoutNotRecorded => Self::Structure(reason),
        }
    }

    fn reason(self) -> Why {
        match self {
            Self::Lookup(reason) | Self::Structure(reason) | Self::PastedMacro(reason) => {
                reason.into()
            }
            Self::Unnamed => Reason::UnnamedView.into(),
        }
    }
}

/// Whether the site uses an entity that stays and is not local to the translation
/// unit ([`slip_digest::query::is_tu_local`]), and found it in an unnamed namespace.
/// One of the declarations that the name found, as the front end recorded them for this
/// use, has to be in one: the others of the entity do not count, because another
/// reader of the file can have them in another order. Without that record the
/// entity's first declaration answers. A declarator is no use, it keeps its name.
fn uses_shared_stayer(ask: &Ask<'_>, side: Side) -> bool {
    let ast = ask.unit.ast();
    let refs = &ast.written_refs;
    let row = refs.get(ask.anchor);
    side == Side::S
        && !function_or_variable_declarator(ast, ask.terminal)
        && row.entity.is_some_and(|entity| {
            !slip_digest::query::is_tu_local(ast, entity)
                && match found_decls(refs, ask.anchor, row) {
                    Some(found) => found.iter().any(|&d| ast.in_anonymous_namespace(d)),
                    None => ast.in_anonymous_namespace(ast.first(entity)),
                }
        })
}

/// The bare name of a use that has its path from [`uses_shared_stayer`], if the entity
/// is declared outside the unnamed namespace first. The path can name an overload that
/// stays beside the block, and the name can find the outer declaration then. It is the
/// form after the path, for the judge.
pub(super) fn shared_stayer_name(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    side: Side,
) -> Option<Vec<u8>> {
    let ast = ask.unit.ast();
    let first = ast.first(ast.written_refs.get(ask.anchor).entity?);
    if !uses_shared_stayer(ask, side) || ast.in_anonymous_namespace(first) {
        return None;
    }
    let (_, lo, hi) = ask.site;
    match anchor_piece(ask, keys, false).ok()?.piece {
        Piece::Spelled { text, .. } | Piece::Identifier { text, .. } => {
            (u32::try_from(text.len()).ok()? == hi.checked_sub(lo)?).then_some(text)
        }
        _ => None,
    }
}

/// The view's path in the image (row 111): its own names for a view that
/// stays (`S`) or is outside the root (`Out`); `--to` and the names below the
/// root for a view that moves (`M`). An unnamed namespace has no component
/// ([`ImageLookupError::Unnamed`]), and a view in one that does not move has
/// a path here only for [`uses_shared_stayer`]. The path and its lookup are separate so D-1 can pass a known
/// spelling to the post-parse judge.
fn image_path(ask: &Ask<'_>, side: Side, view: DeclId) -> Result<ImagePath, Why> {
    let ast = ask.unit.ast();
    let mut path = view_path(ast, view).ok_or(R::ImageViewPathUnknown)?;
    let unnamed = path.iter().any(|c| c.name.is_none());
    if unnamed && side != Side::M && !uses_shared_stayer(ask, side) {
        return Err(Reason::UnnamedView.into());
    }
    path.retain(|c| c.name.is_some());
    let text = |c: &Component| -> Vec<u8> {
        c.name.map(|s| ast.symbols().as_str(s).as_bytes().to_vec()).unwrap_or_default()
    };
    let target = NsRef::Real(ast.primary_context(ast.redecl_context(view)));
    match side {
        Side::S | Side::Out => {
            let syms: Vec<Symbol> = path.iter().filter_map(|c| c.name).collect();
            let lookup = if unnamed {
                Err(ImageLookupError::Unnamed)
            } else {
                resolve_ns_path(ast, &NsCounterfactual::NONE, NsRef::Real(ast.tu), &syms)
                    .map_err(|error| ImageLookupError::query(R::ImageLookupFailed, error))
                    .and_then(|got| image_verdict(got, target).map_err(ImageLookupError::Lookup))
            };
            let components = path
                .iter()
                .map(|c| ImageComponent { ns: c.ns, text: text(c), inline: c.inline })
                .collect();
            Ok(ImagePath { components, lookup })
        }
        Side::M => {
            let from = &ask.rule.from;
            let to = &ask.rule.to;
            // The root's position on the view's path: the view is the root or
            // under it.
            if path.len() < from.len()
                || path[..from.len()].iter().zip(from).any(|(c, f)| text(c) != *f)
            {
                return Err(R::MovedViewOutsideFrom.into());
            }
            let below = &path[from.len()..];
            // The image's components: `--to` (which names no namespace of the
            // unit's path), then the ones below the root.
            let mut syms: Vec<Symbol> = to
                .iter()
                .map(|t| std::str::from_utf8(t).map(|s| ast.symbols().intern(s)))
                .collect::<Result<_, _>>()
                .map_err(|_| R::MovedToNotUtf8)?;
            syms.extend(below.iter().filter_map(|c| c.name));
            let lookup = if unnamed {
                Err(ImageLookupError::Unnamed)
            } else {
                resolve_ns_path(ast, &NsCounterfactual::NONE, NsRef::Real(ast.tu), &syms)
                    .map_err(|error| ImageLookupError::query(R::MovedLookupFailed, error))
                    .and_then(|got| {
                        if got.is_some() {
                            Ok(())
                        } else {
                            admit_moved(ast, &path, from.len(), &syms[..to.len()], &syms, target)
                        }
                    })
            };
            // `--to`'s components are never inline here: the root keeps its own
            // inline-ness (WB1) and is not one of the view's written components.
            let mut out: Vec<ImageComponent> = to
                .iter()
                .map(|t| ImageComponent { ns: ast.tu, text: t.clone(), inline: false })
                .collect();
            out.extend(below.iter().map(|c| ImageComponent {
                ns: c.ns,
                text: text(c),
                inline: c.inline,
            }));
            Ok(ImagePath { components: out, lookup })
        }
    }
}

/// Admits a moved view's image path when it names no namespace of the unit
/// yet: under the counterfactual that creates the missing components of
/// `--to` and gives it the root's child on the view's path (or, for the root
/// itself, the new `--to`), the path must name the view (or `--to`).
fn admit_moved(
    ast: &Ast,
    path: &[Component],
    root_len: usize,
    to: &[Symbol],
    image: &[Symbol],
    target: NsRef,
) -> Result<(), ImageLookupError> {
    let tu = NsRef::Real(ast.tu);
    // The longest prefix of `--to` that exists.
    let mut parent = tu;
    let mut new_ns: Vec<NewNs> = Vec::new();
    for (i, &sym) in to.iter().enumerate() {
        if new_ns.is_empty() {
            let got = resolve_ns_path(ast, &NsCounterfactual::NONE, tu, &to[..=i])
                .map_err(|error| ImageLookupError::query(R::AdmitToLookupFailed, error))?;
            if let Some(n) = got {
                parent = n;
                continue;
            }
        }
        new_ns.push(NewNs { parent, name: sym, inline: false });
        parent = NsRef::New(
            u32::try_from(new_ns.len() - 1)
                .map_err(|_| ImageLookupError::Structure(R::AdmitNewNsOverflow))?,
        );
    }
    let to_ref = parent;
    let rehome: Vec<(DeclId, NsRef)> =
        path.get(root_len).map(|child| vec![(child.ns, to_ref)]).unwrap_or_default();
    let expected = if path.len() == root_len { to_ref } else { target };
    let cf = NsCounterfactual { new_ns: &new_ns, rehome_ns: &rehome, ..NsCounterfactual::NONE };
    let result = resolve_ns_path(ast, &cf, tu, image);
    let child_opening = |opening: DeclId| match rehome.as_slice() {
        [(child, _)] => ast.primary_context(opening) == ast.primary_context(*child),
        _ => false,
    };
    // `namespace` and `--to` are the only words that the renamed openings add.
    let added = |name: Symbol| {
        to.contains(&name) || matches!(ast.symbols().as_str(name), "namespace" | "inline")
    };
    admit_moved_verdict(result, expected, child_opening, added)
}

/// The verdict on [`admit_moved`]'s lookup. `child_opening` tells whether a
/// declaration is an opening of the re-homed child (false when no child is
/// re-homed), and `added` whether a word is one that the renamed openings are
/// written with.
///
/// The lookup models a physical re-home of every opening of the child and a
/// paste of a new opening of `--to` at a place it does not give. An actual
/// migration renames the individually planned openings in place, at their
/// written tokens. Two refusals concern only that modelled text, so they
/// supply no lookup answer for the image (`Lookup`):
/// - a refusal to cut a whole opening of the child (`NotPlainText` of it);
///   the reducer still requires all actual placement claims;
/// - a position-dependent builtin that the paste or cut would shift
///   (`PositionBuiltin`).
///
/// A third concerns it too: a macro in the child's text that is not the same at
/// every place of the paste (`MacroStateDiffers`). The edit leaves that text where
/// the macro is what it was (`PastedMacro`). A macro that is a word of the new
/// opening stays structural: the edit writes that word.
///
/// Every other result goes to [`admit_verdict`]. Any other refusal stays
/// structural, except `Unanswerable`.
fn admit_moved_verdict(
    result: Result<Option<NsRef>, NsViewError>,
    expected: NsRef,
    child_opening: impl Fn(DeclId) -> bool,
    added: impl Fn(Symbol) -> bool,
) -> Result<(), ImageLookupError> {
    match result {
        Err(NsViewError::NotPlainText(opening)) if child_opening(opening) => {
            Err(ImageLookupError::Lookup(R::AdmitImageLookupFailed))
        }
        Err(NsViewError::PositionBuiltin) => {
            Err(ImageLookupError::Lookup(R::AdmitImageLookupFailed))
        }
        Err(NsViewError::MacroStateDiffers(name)) if !added(name) => {
            Err(ImageLookupError::PastedMacro(R::AdmitImageLookupFailed))
        }
        result => admit_verdict(result, expected),
    }
}

/// WP-404: the anchor's name token where the site's tier allows it: a tier-0
/// token outside every macro for a file site, a tier-1 token for a macro
/// argument site. A token Kiln refuses is `anchor_token_refused`; a located one
/// at another tier is `anchor_token_unlocated`.
fn anchor_token_at(located: &Located, tier: Tier) -> Result<(FileId, u64, u64), R> {
    match *located {
        Located::At { file, lo, hi, tier: tiers::T0, macro_site: None } if tier == Tier::File => {
            Ok((file, lo, hi))
        }
        Located::At { file, lo, hi, tier: tiers::T1, .. } if tier == Tier::MacroArgument => {
            Ok((file, lo, hi))
        }
        Located::Refused { .. } => Err(R::AnchorTokenRefused),
        Located::At { .. } => Err(R::AnchorTokenUnlocated),
    }
}

/// WP-404: a staying view's path, looked up from the translation unit, must
/// name its namespace: another namespace is `image_names_other`, none is
/// `image_names_nothing`.
fn image_verdict(got: Option<NsRef>, target: NsRef) -> Result<(), R> {
    match got {
        Some(got) if got == target => Ok(()),
        Some(_) => Err(R::ImageNamesOther),
        None => Err(R::ImageNamesNothing),
    }
}

/// WP-404: a moving view's image path under the admitting counterfactual must
/// name `expected`: another namespace is `admit_names_other`, none
/// `admit_names_nothing`, a refused lookup `admit_image_lookup_failed`.
fn admit_verdict(
    got: Result<Option<NsRef>, NsViewError>,
    expected: NsRef,
) -> Result<(), ImageLookupError> {
    match got {
        Ok(Some(got)) if got == expected => Ok(()),
        Ok(Some(_)) => Err(ImageLookupError::Lookup(R::AdmitNamesOther)),
        Ok(None) => Err(ImageLookupError::Lookup(R::AdmitNamesNothing)),
        Err(error) => Err(ImageLookupError::query(R::AdmitImageLookupFailed, error)),
    }
}

/// Rung 1 of a qualified `Spell` not led by `::`: when the written leader
/// names the root or a namespace above it (`legacy::…`, `outer::legacy::…`:
/// rooted by its spelling), the image path without the path of the namespace
/// that holds the leader, when the image path starts with it (only the
/// changed components replaced); else the absolute form (`lead`), counted as
/// rung 3. A leader below the root, an alias or no namespace takes the
/// absolute form: its lookup starts at the holder, whose scope the move may
/// change (the reference rewriter's rule; review `detail` on both sides).
fn relative(ask: &Ask<'_>, image: &[Vec<u8>]) -> Result<(bool, usize), Why> {
    let ast = ask.unit.ast();
    let Some((c0, alias)) = ask.qualifiers.first().and_then(|set| one_namespace(ast, set)) else {
        return Ok((true, 0));
    };
    if alias {
        return Ok((true, 0));
    }
    let leader_path = view_path(ast, c0).ok_or(R::LeaderViewPathUnknown)?;
    if leader_path.iter().any(|c| c.name.is_none()) {
        return Ok((true, 0));
    }
    let leader_names: Vec<Vec<u8>> = leader_path
        .iter()
        .filter_map(|c| c.name.map(|s| ast.symbols().as_str(s).as_bytes().to_vec()))
        .collect();
    if leader_names.len() > ask.rule.from.len()
        || ask.rule.from[..leader_names.len()] != leader_names[..]
    {
        return Ok((true, 0));
    }
    let base: Vec<Vec<u8>> = leader_names[..leader_names.len() - 1].to_vec();
    if image.len() > base.len() && image[..base.len()] == base[..] {
        Ok((false, base.len()))
    } else {
        Ok((true, 0))
    }
}

/// Rung 1 of a `Reroot`: the written components that name the root and the
/// namespaces above it, replaced by `--to` relative to where the leader is
/// looked up (or absolutely when `--to` is not under it, or `::` was
/// written); the components after the root re-emitted from their namespaces'
/// own names.
fn reroot(ask: &Ask<'_>, global: bool) -> Result<(bool, Vec<Vec<u8>>), Why> {
    let ast = ask.unit.ast();
    let from = &ask.rule.from;
    let to = &ask.rule.to;
    let mut named: Vec<DeclId> = Vec::with_capacity(ask.qualifiers.len());
    for set in &ask.qualifiers {
        match one_namespace(ast, set) {
            Some((ns, false)) => named.push(ns),
            // An alias, or a component naming no one namespace: not respelled.
            Some((_, true)) => return Err(R::RerootQualifierAlias.into()),
            None => return Err(R::RerootQualifierNotNamespace.into()),
        }
    }
    let paths: Vec<Vec<Component>> = named
        .iter()
        .map(|&ns| view_path(ast, ns).ok_or(Why::from(R::RerootViewPathUnknown)))
        .collect::<Result<_, _>>()?;
    let text = |c: &Component| -> Option<Vec<u8>> {
        c.name.map(|s| ast.symbols().as_str(s).as_bytes().to_vec())
    };
    // The component that names the root.
    let j = paths
        .iter()
        .position(|p| {
            p.len() == from.len() && p.iter().zip(from).all(|(c, f)| text(c).as_ref() == Some(f))
        })
        .ok_or(R::RerootNoRootComponent)?;
    // Components 0..=j name `from[len - (j + 1)..]`, each the previous one's
    // child.
    if j + 1 > from.len() {
        return Err(R::RerootRootTooDeep.into());
    }
    for i in 1..=j {
        let parent = paths[i].len().checked_sub(2).map(|k| paths[i][k].ns);
        if parent != Some(named[i - 1]) {
            return Err(R::RerootChainBrokenAbove.into());
        }
    }
    let base = &from[..from.len() - (j + 1)];
    let (lead, mut out) = if global || !to.starts_with(base) {
        (true, to.clone())
    } else {
        (false, to[base.len()..].to_vec())
    };
    if out.is_empty() {
        return Err(R::RerootEmptySpelling.into());
    }
    for (i, p) in paths.iter().enumerate().skip(j + 1) {
        let parent = p.len().checked_sub(2).map(|k| p[k].ns);
        if parent != Some(named[i - 1]) {
            return Err(R::RerootChainBrokenBelow.into());
        }
        let last = p.last().ok_or(R::RerootEmptyPath)?;
        out.push(text(last).ok_or(Why::from(Reason::UnnamedView))?);
    }
    Ok((lead, out))
}

#[cfg(test)]
mod judge_tests {
    fn judge_spellings(
        ask: &Ask<'_>,
        keys: &mut Keys<'_>,
        p0: Rung,
        target: Option<(Side, DeclId)>,
    ) -> Vec<(JudgeRung, Result<JudgeSpelling, Why>)> {
        let expected = judge_binding(ask, keys);
        super::judge_spellings(ask, keys, p0, target, expected)
    }

    use slip_kiln::{ParseOptions, tree::Tree};
    use slip_model::transform::Ownership;

    use super::*;
    use crate::case_scratch::Scratch;
    use crate::relocate::blocks::MigrateClaimBuilder;
    use crate::relocate::requalify::judge::JudgeAction;

    fn with_name(
        source: &str,
        name: &str,
        from: &str,
        to: &str,
        test: impl FnOnce(&mut Ask<'_>, &mut Keys<'_>, DeclId) + Send,
    ) {
        with_name_in(true, source, name, from, to, test);
    }

    /// [`with_name`] in a unit with or without a preprocessing record.
    fn with_name_in(
        record: bool,
        source: &str,
        name: &str,
        from: &str,
        to: &str,
        test: impl FnOnce(&mut Ask<'_>, &mut Keys<'_>, DeclId) + Send,
    ) {
        with_anchor(record, source, name, from, to, false, test);
    }

    /// [`with_name_in`], or with `name` as the last qualifier of a longer name.
    fn with_anchor(
        record: bool,
        source: &str,
        name: &str,
        from: &str,
        to: &str,
        qualifier: bool,
        test: impl FnOnce(&mut Ask<'_>, &mut Keys<'_>, DeclId) + Send,
    ) {
        let scratch = Scratch::in_test_root_or_temp("judge-spell").unwrap();
        let tree = Tree::new(&scratch, "names", &[("t.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("t.cpp", "c++20", &[]);
        let mut options = ParseOptions::default();
        options.pp_record = record;
        options.written = true;
        let rule = MigrateRule::parse(from, to).unwrap();
        let own = Ownership {
            owned: vec![tree.root().as_os_str().as_encoded_bytes().to_vec()],
            readonly: Vec::new(),
        };
        let (_, result) = tree
            .parse(&observer, &options, |unit| {
                assert_eq!(unit.errors(), 0);
                let ast = unit.ast();
                let file = unit.main_file().unwrap();
                let lo = u32::try_from(source.find(name).unwrap()).unwrap();
                let hi = lo + u32::try_from(name.len()).unwrap();
                let (anchor, _) = ast
                    .written_refs
                    .iter()
                    .find(|(_, r)| {
                        (r.role == RefRole::Nns) == qualifier
                            && unit.sm().offset_of(r.range.hi) == Some((file, hi))
                    })
                    .unwrap();
                let ends_in = |r: &WrittenRef| matches!(r.qualifier.link(), QualLink::Entry(q) if q == anchor);
                let terminal = if qualifier {
                    ast.written_refs.iter().find(|(_, r)| ends_in(r)).unwrap().0
                } else {
                    anchor
                };
                let (chain, _) = chain(ast, anchor).unwrap();
                let qualifiers: Vec<Vec<DeclId>> = chain[..chain.len() - 1]
                    .iter()
                    .map(|&id| {
                        let row = ast.written_refs.get(id);
                        vec![row.found.or(row.entity).unwrap()]
                    })
                    .collect();
                let view =
                    qualifiers.last().map_or(ast.tu, |set| one_namespace(ast, set).unwrap().0);
                let builder = MigrateClaimBuilder::new();
                let world = World::build(unit, &rule, &own, &builder).unwrap();
                let sites = Sites::new(unit, &own);
                let session = unit
                    .pp_record()
                    .map(|pp| RequalSession::new(ast, unit.sm(), pp, &NsCounterfactual::NONE));
                let mut ask = Ask {
                    unit,
                    rule: &rule,
                    sites: &sites,
                    world: &world,
                    partial_move: Movement::Unasked,
                    requal: session.as_ref(),
                    retained: None,
                    keep_verdict: None,
                    split_reference: false,
                    refuse_wrapped_retained: false,
                    anchor,
                    terminal,
                    site: (file, lo, hi),
                    tier: Tier::File,
                    qualifiers,
                    head: false,
                };
                let path = |f| unit.real_path(f).unwrap_or_default().to_vec();
                let input = slip_digest::Input {
                    ast,
                    sm: unit.sm(),
                    subject_path: &path,
                    inclusions: unit.inclusions(),
                };
                test(&mut ask, &mut Keys::new(&input), view);
            })
            .unwrap();
        result.unwrap();
    }

    fn replacement(spelling: &Spelled) -> &Replacement {
        let Spelled::Replace(replacement) = spelling else { panic!("expected a replacement") };
        replacement
    }

    #[test]
    fn m4_identifier_using_rejects_a_mismatched_body_range() {
        let source = "namespace legacy::detail { int any() { return 1; } }
#define ENABLE() using ::legacy::detail::any;
namespace use_site { ENABLE() }
";
        let scratch = Scratch::in_test_root_or_temp("m4-identifier-using-range").unwrap();
        let tree = Tree::new(&scratch, "names", &[("t.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("t.cpp", "c++20", &[]);
        let mut options = ParseOptions::default();
        options.pp_record = true;
        options.written = true;
        let (_, result) = tree
            .parse(&observer, &options, |unit| {
                assert_eq!(unit.errors(), 0);
                let ast = unit.ast();
                let root = ast.namespace_defs().find(|op| op.parent == ast.tu).unwrap();
                let session = RequalSession::with_retained_openings(
                    ast,
                    unit.sm(),
                    unit.pp_record().unwrap(),
                    &[root.decl],
                    ast.symbols().intern("acme"),
                    &[],
                )
                .unwrap();
                let refs = &ast.written_refs;
                let (id, row) =
                    refs.iter().find(|(_, row)| row.role == RefRole::UsingDecl).unwrap();
                assert!(checked_using(ast, row, true));
                let span = Span::new(refs.qualified_lo(id), row.range.hi);
                let range = body_range(unit, span).unwrap().range;
                let (chain, _) = chain(ast, id).unwrap();
                let replaced = u8::try_from(chain.len() - 1).unwrap();
                let target = session
                    .projected_owner(ast.strip_shadow(row.found.or(row.entity).unwrap()))
                    .unwrap();
                let (file, lo, hi) = (range.file, range.lo, range.hi);
                assert_eq!(
                    check_using_body(&session, id, replaced, target, (file, lo, hi)),
                    Ok(())
                );
                assert_eq!(
                    check_using_body(&session, id, replaced, target, (file, lo + 1, hi)),
                    Err(Reason::MacroBody)
                );
            })
            .unwrap();
        result.unwrap();
    }

    #[test]
    fn wp218_split_lookup_requires_the_nominal_lookup_failure() {
        let nominal = Err(R::AdmitImageLookupFailed.into());
        let trivia = Err(Reason::CommentInName.into());
        let geometry = Err(R::QualifierCountMismatch.into());
        assert!(may_retry_split_lookup(&nominal));
        assert!(!may_retry_split_lookup(&trivia));
        assert!(!may_retry_split_lookup(&geometry));
    }

    #[test]
    fn wp218_split_lookup_refuses_a_redeclaration_and_guarded_sites() {
        with_name(
            "namespace n { int v(); } int n::v() { return 0; }",
            "n::v",
            "n",
            "acme",
            |ask, _, _| {
                assert_eq!(ask.unit.ast().written_refs.get(ask.terminal).role, RefRole::Redecl);
                assert!(!split_lookup_site(ask));
            },
        );
        with_name(
            "namespace n { int v; } int f() { return n::v; }",
            "n::v",
            "n",
            "acme",
            |ask, _, _| {
                assert!(split_lookup_site(ask));
                ask.head = true;
                assert!(!split_lookup_site(ask));
                ask.head = false;
                ask.refuse_wrapped_retained = true;
                assert!(!split_lookup_site(ask));
            },
        );
    }

    #[test]
    fn wp218_split_lookup_preserves_intervening_trivia() {
        with_name(
            "namespace n { int v; } int f() { return n::/* keep */v; }",
            "n::/* keep */v",
            "n",
            "acme",
            |ask, keys, _| {
                let unit = ask.unit;
                let session = RequalSession::new(
                    unit.ast(),
                    unit.sm(),
                    unit.pp_record().unwrap(),
                    &NsCounterfactual::NONE,
                );
                assert_eq!(
                    split_lookup_spelling(ask, keys, &session, true).err(),
                    Some(Reason::CommentInName.into()),
                );
            },
        );
    }

    #[test]
    fn wp218_split_lookup_requires_the_recorded_number_of_qualifiers() {
        with_name(
            "namespace n { int v; } int f() { return n::v; }",
            "n::v",
            "n",
            "acme",
            |ask, keys, _| {
                let unit = ask.unit;
                let session = RequalSession::new(
                    unit.ast(),
                    unit.sm(),
                    unit.pp_record().unwrap(),
                    &NsCounterfactual::NONE,
                );
                assert_eq!(ask.qualifiers.len(), 1);
                ask.qualifiers.clear();
                assert_eq!(
                    split_lookup_spelling(ask, keys, &session, true).err(),
                    Some(R::QualifierCountMismatch.into()),
                );
            },
        );
    }

    #[test]
    fn judge_rungs_follow_p0_physical_spelling() {
        with_name(
            "namespace outer { namespace n { int v; } int f() { return n::v; } }",
            "n::v",
            "outer::n",
            "outer::acme",
            |ask, keys, view| {
                let strict = spell(ask, keys, Rung::Written, Side::M, view).unwrap();
                let rungs = judge_spellings(ask, keys, Rung::Written, Some((Side::M, view)));
                let candidates: Vec<_> =
                    rungs.into_iter().map(|(rung, candidate)| (rung, candidate.unwrap())).collect();
                let [(relative, first), (full, second), (rooted, third)] = &candidates[..] else {
                    panic!("expected three rungs")
                };
                assert_eq!(
                    (*relative, *full, *rooted),
                    (JudgeRung::Relative, JudgeRung::Full, JudgeRung::Rooted)
                );
                assert_eq!(replacement(&strict).pieces, replacement(&first.spelling).pieces);
                assert_eq!(replacement(&first.spelling).bytes().unwrap(), b"acme::v");
                assert_eq!(replacement(&second.spelling).bytes().unwrap(), b"outer::acme::v");
                assert_eq!(replacement(&third.spelling).bytes().unwrap(), b"::outer::acme::v");
                assert_eq!(first.check, SpellingCheck::Plan);
                assert_eq!(third.check, SpellingCheck::Plan);
                assert!(matches!(
                    second.check,
                    SpellingCheck::Post { reason: PostReason::UnrootedFull, .. }
                ));
            },
        );
        with_name(
            "namespace n { int v; } int f() { return ::n::v; }",
            "::n::v",
            "n",
            "acme",
            |ask, keys, view| {
                let written = judge_spellings(ask, keys, Rung::Written, Some((Side::M, view)));
                assert!(matches!(&written[..], [(JudgeRung::Rooted, Ok(_))]));
                let reroot = judge_spellings(ask, keys, Rung::Reroot, Some((Side::M, view)));
                assert_eq!(reroot[0].0, JudgeRung::Reroot);
                let first = reroot[0].1.as_ref().unwrap();
                assert_eq!(replacement(&first.spelling).bytes().unwrap(), b"::acme::v");
                assert_eq!(first.check, SpellingCheck::Plan);
            },
        );
    }

    /// WP-677. A name that defines no tag keeps the rooted form.
    #[test]
    fn the_head_of_a_tag_definition_has_no_rooted_form() {
        let full = |ask: &mut Ask<'_>, keys: &mut Keys<'_>, view| {
            let full = spell(ask, keys, Rung::Full, Side::M, view).unwrap();
            replacement(&full).bytes().unwrap()
        };
        for (name, source) in [
            ("n::S", "namespace outer { namespace n { struct S; } struct n::S { }; }"),
            (
                "::outer::n::S",
                "namespace outer { namespace n { enum class S; } }\nenum class ::outer::n::S { };",
            ),
        ] {
            with_name(source, name, "outer::n", "outer::acme", |ask, keys, view| {
                assert_eq!(full(ask, keys, view), b"outer::acme::S", "{source}");
                // With site ladders a refused head is offered the full form, once.
                let why = PostReason::LookupRefused(Reason::DeclaratorPlacementUnknown.into());
                let offer = refused_spellings(ask, keys, Some((Side::M, view)), why).unwrap();
                let texts = offer.candidates.iter().map(|c| match &c.action {
                    JudgeAction::Replace(text) => String::from_utf8(text.clone()).unwrap(),
                    JudgeAction::Keep => panic!("{source}"),
                });
                let texts: Vec<_> = texts.collect();
                assert!(!texts.iter().any(|t| t.starts_with("::")), "{source}: {texts:?}");
                assert_eq!(offer.candidates.last().unwrap().rung, JudgeRung::Full, "{source}");
            });
        }
        // A space where only the `::` ended the keyword.
        let glued = "namespace n { struct S; }\nstruct::n::S { };";
        with_name(glued, "::n::S", "n", "acme", |ask, keys, view| {
            assert_eq!(full(ask, keys, view), b" acme::S");
        });
        let variable = "namespace outer { namespace n { struct S { }; } struct n::S v; }";
        with_name(variable, "n::S", "outer::n", "outer::acme", |ask, keys, view| {
            assert_eq!(full(ask, keys, view), b"::outer::acme::S");
        });
    }

    #[test]
    fn wp471_refused_spellings_exclude_heads_even_with_an_exact_binding() {
        with_name(
            "namespace n { int v; } struct acme {}; int f() { return n::v; }",
            "n::v",
            "n",
            "acme",
            |ask, keys, view| {
                let why = spell(ask, keys, Rung::Written, Side::M, view).err().unwrap();
                assert_eq!(why, Why::from(R::AdmitImageLookupFailed));
                let target = Some((Side::M, view));
                assert!(
                    refused_spellings(ask, keys, target, PostReason::LookupRefused(why)).is_some()
                );
                ask.head = true;
                assert!(
                    refused_spellings(ask, keys, target, PostReason::LookupRefused(why)).is_none()
                );
            },
        );
    }

    #[test]
    fn judge_keeps_lookup_refusal_and_checks_the_splice() {
        with_name(
            "namespace n { int v; } struct acme {}; int f(int x) { return x?0:n::v; }",
            "n::v",
            "n",
            "acme",
            |ask, keys, view| {
                let refusal = spell(ask, keys, Rung::Written, Side::M, view).err().unwrap();
                assert_eq!(refusal, Why::from(R::AdmitImageLookupFailed));
                let rungs = judge_spellings(ask, keys, Rung::Written, Some((Side::M, view)));
                let [(JudgeRung::Relative, Ok(candidate)), _, (JudgeRung::Rooted, Err(rooted))] =
                    &rungs[..]
                else {
                    panic!("expected provisional relative and lexically refused rooted spellings")
                };
                assert_eq!(*rooted, Why::from(R::SpliceJoinsTokens));
                let replacement = replacement(&candidate.spelling);
                assert_eq!(replacement.bytes().unwrap(), b"acme::v");
                let Some(Piece::Spelled { key, .. }) = replacement.pieces.last() else {
                    panic!("expected keyed anchor")
                };
                assert_eq!(
                    candidate.check,
                    SpellingCheck::Post {
                        expected: ExpectedBinding {
                            key: *key,
                            requirement: Requirement::Role(RefRole::Expr)
                        },
                        reason: PostReason::LookupRefused(refusal),
                    }
                );
            },
        );
    }

    #[test]
    fn judge_keeps_dependent_and_placement_boundaries() {
        with_name(
            "namespace n { int v(int); int v(long); } template<class T> int f(T x) { return n::v(x); }",
            "n::v",
            "n",
            "acme",
            |ask, keys, view| {
                assert!(judge_binding(ask, keys).is_none());
                let rungs = judge_spellings(ask, keys, Rung::Written, Some((Side::M, view)));
                assert!(rungs.iter().all(|(_, candidate)| {
                    candidate.as_ref().ok().is_none_or(|c| c.check == SpellingCheck::Plan)
                }));
            },
        );
        with_name(
            "namespace n { int v(); } int n::v() { return 0; }",
            "n::v",
            "n",
            "acme",
            |ask, keys, view| {
                let rungs = judge_spellings(ask, keys, Rung::Full, Some((Side::M, view)));
                assert!(matches!(
                    &rungs[..],
                    [(JudgeRung::Rooted, Err(Why::Other(Reason::DeclaratorPlacementUnknown)))]
                ));
            },
        );
    }

    /// WP-885. The qualifier of a dependent name has a binding of its own, and with it
    /// the full path unrooted and rooted. Kiln calls the dependent name dependent and
    /// not unresolved, and the qualifier neither.
    #[test]
    fn wp885_a_resolved_qualifier_of_a_dependent_name_is_offered_its_path() {
        let source = |f: &str| {
            format!(
                "namespace n {{ template <class T> struct Base : T {{ int f() {{ return 0; }} }}; }}
struct acme {{}};
template <class T> struct D : n::Base<T> {{ {f} }};"
            )
        };
        let texts = |ask: &Ask<'_>, keys: &mut Keys<'_>, view| {
            let why = spell(ask, keys, Rung::Written, Side::M, view).err().unwrap();
            assert!(lookup_unanswered(ask, Side::M, view, why));
            let target = Some((Side::M, view));
            let offer = refused_spellings(ask, keys, target, PostReason::LookupRefused(why))?;
            let role = Requirement::Role(RefRole::Nns);
            assert!(offer.candidates.iter().all(|c| c.expected.requirement == role));
            let texts = offer.candidates.into_iter().map(|c| match c.action {
                JudgeAction::Replace(text) => String::from_utf8(text).unwrap(),
                JudgeAction::Keep => panic!("a keep"),
            });
            Some(texts.collect::<Vec<_>>())
        };
        let call = source("int g() { return n::Base<T>::f() ; }");
        // The head of the class has the same text first, and nothing qualified by it.
        let call = call.replacen("struct D : n::Base<T>", "struct D : n:: Base<T>", 1);
        with_anchor(true, &call, "n::Base", "n", "acme", true, |ask, keys, view| {
            let refs = &ask.unit.ast().written_refs;
            assert_eq!(refs.get(ask.terminal).flags & INCOMPLETE_BINDING, REF_DEPENDENT);
            assert_eq!(refs.get(ask.anchor).flags & INCOMPLETE_BINDING, 0);
            let offered = texts(ask, keys, view).unwrap();
            assert_eq!(offered, ["acme::Base", "acme::Base", "::acme::Base"]);
        });
    }

    /// WP-964. The global namespace has one path, `::`. Without it the form is the text that
    /// the name has already, and it is not offered beside that.
    #[test]
    fn wp964_a_global_name_is_offered_from_the_root_alone() {
        // The call is the first place with the text of the name.
        let source = "#define JOIN(a, b) a##b
int JOIN(pi, ck)();
namespace old { int f() { return pick(); } }";
        with_name(source, "pick", "old", "neu", |ask, keys, view| {
            assert_eq!(view, ask.unit.ast().tu);
            let spellings = judge_spellings(ask, keys, Rung::Reroot, Some((Side::Out, view)));
            let offered: Vec<_> = spellings
                .into_iter()
                .filter_map(|(rung, spelling)| match spelling.ok()?.spelling {
                    Spelled::Replace(text) => Some((rung, text.bytes()?)),
                    Spelled::KeepCertified(_) => panic!("a keep"),
                })
                .collect();
            assert_eq!(offered, [(JudgeRung::Rooted, b"::pick".to_vec())]);
        });
    }

    /// WP-885. A name whose lookup is refused for the structure of the image has the
    /// same reason as one whose lookup has no answer, and is no such name. Here a
    /// macro in the text of the namespace is defined anew further on.
    #[test]
    fn wp885_a_refusal_of_the_structure_is_not_an_unanswered_lookup() {
        for (end, unanswered) in
            [("int line = __LINE__;", true), ("#undef FIRST\n#define FIRST c", false)]
        {
            let source = format!(
                "#define FIRST a
namespace legacy {{ namespace tok {{ enum Kind {{ FIRST, b }}; }} }}
int f() {{ return sizeof(legacy::tok::Kind); }}
{end}
"
            );
            with_name(&source, "legacy::tok::Kind", "legacy", "acme", |ask, keys, view| {
                let why = spell(ask, keys, Rung::Written, Side::M, view).err().unwrap();
                assert_eq!(why, Why::from(R::AdmitImageLookupFailed));
                assert_eq!(lookup_unanswered(ask, Side::M, view, why), unanswered, "{end}");
                assert!(!lookup_unanswered(ask, Side::M, view, R::MacroSplitKilnRefused.into()));
            });
        }
    }

    /// WP-1113: a macro in the text of the namespace is not the same at every place of a
    /// paste that no edit makes. Such a refusal leaves the rooted name of a macro body to the
    /// judged image, unless the name is also made a string. A macro with the name of the new
    /// root is a refusal of the written text.
    #[test]
    fn wp1113_a_macro_at_the_modelled_paste_leaves_a_body_name_to_the_judge() {
        for (to, stringized, written) in
            [("acme", false, true), ("acme", true, false), ("FIRST", false, false)]
        {
            let source = "#define FIRST a
namespace legacy { namespace tok { enum Kind { FIRST, b }; } }
int f() { return sizeof(legacy::tok::Kind); }
";
            with_name(source, "legacy::tok::Kind", "legacy", to, |ask, keys, view| {
                let why = spell(ask, keys, Rung::Full, Side::M, view).err().unwrap();
                assert_eq!(why, Why::from(R::AdmitImageLookupFailed));
                let rooted = body_rooted(ask, keys, (Side::M, view), stringized, why);
                let text = rooted.map(|replacement| {
                    let bytes = replacement.pieces.iter().flat_map(|piece| match piece {
                        Piece::Literal(text)
                        | Piece::Identifier { text, .. }
                        | Piece::Spelled { text, .. } => text.clone(),
                        Piece::Copy(_) | Piece::Dependent { .. } => panic!("{piece:?}"),
                    });
                    String::from_utf8(bytes.collect()).unwrap()
                });
                let want = written.then(|| "::acme::tok::Kind".to_owned());
                assert_eq!(text, want, "{to}, {stringized}");
            });
        }
    }

    /// WP-1113 §2: a macro with the name of a word that the edit writes. `namespace` is a macro
    /// after the last opening, so a new opening there would be another text. `inline` is one
    /// that the text of the namespace uses. Neither name is left to the judged image.
    #[test]
    fn wp1113_a_macro_named_as_a_keyword_of_an_opening_is_refused() {
        for source in [
            "namespace legacy { namespace tok { enum Kind { a, b }; } }
#define namespace namespace
int f() { return sizeof(legacy::tok::Kind); }
",
            "#define inline static
namespace legacy { namespace tok { enum Kind { a, b }; inline int g() { return 0; } } }
int f() { return sizeof(legacy::tok::Kind); }
",
        ] {
            with_name(source, "legacy::tok::Kind", "legacy", "acme", |ask, keys, view| {
                let why = spell(ask, keys, Rung::Full, Side::M, view).err().unwrap();
                assert_eq!(why, Why::from(R::AdmitImageLookupFailed), "{source}");
                let rooted = body_rooted(ask, keys, (Side::M, view), false, why);
                assert!(rooted.is_none(), "{source}");
            });
        }
    }

    /// WP-1113 §1: a name in file text whose lookup was refused for a macro at the modelled
    /// paste is not offered to the judge, in any form. One whose lookup has no answer is.
    #[test]
    fn wp1113_a_macro_at_the_modelled_paste_offers_no_name_in_file_text() {
        for (first, offered) in [("__LINE__", true), ("FIRST", false)] {
            let source = format!(
                "#define FIRST 1
namespace legacy {{ namespace tok {{ enum Kind {{ a = {first}, b }}; }} }}
int f() {{ return sizeof(legacy::tok::Kind); }}
"
            );
            with_name(&source, "legacy::tok::Kind", "legacy", "acme", |ask, keys, view| {
                assert!(judge_binding(ask, keys).is_some(), "{first}");
                let rungs = judge_spellings(ask, keys, Rung::Written, Some((Side::M, view)));
                let refused = PostReason::LookupRefused(R::AdmitImageLookupFailed.into());
                let asked = |c: &JudgeSpelling| matches!(c.check, SpellingCheck::Post { reason, .. } if reason == refused);
                let all = rungs.iter().all(|(_, c)| c.as_ref().is_ok_and(asked));
                let none = rungs.iter().all(|(_, c)| c.is_err());
                let checks: Vec<_> =
                    rungs.iter().map(|(_, c)| c.as_ref().map(|c| c.check)).collect();
                assert_eq!((all, none), (offered, !offered), "{first}: {checks:?}");
            });
        }
    }

    /// WP-567: a replacement is written only after Kiln admits a respelling of
    /// the name, so without a session to ask there is none, in a plan or as a
    /// judge's candidate.
    #[test]
    fn wp567_no_replacement_without_the_requalification_answer() {
        let source = "namespace n { int v(); } int f() { return n::v(); }";
        with_name(source, "n::v", "n", "acme", |ask, keys, view| {
            assert!(matches!(spell(ask, keys, Rung::Full, Side::M, view), Ok(Spelled::Replace(_))));
            ask.requal = None;
            assert!(matches!(
                spell(ask, keys, Rung::Full, Side::M, view),
                Err(Why::Spell(R::RequalNoSession))
            ));
            let rungs = judge_spellings(ask, keys, Rung::Written, Some((Side::M, view)));
            assert!(!rungs.is_empty() && rungs.iter().all(|(_, c)| c.is_err()));
        });
    }

    /// WP-567: the names Kiln gives no one owner because what they find belongs
    /// to two namespaces. They are written, which the answer alone does not
    /// justify: the `migrate_run` twins check these images, and
    /// `wp567_known_limit_*` there record two names for which it is wrong.
    #[test]
    fn wp567_a_set_of_two_namespaces_is_unstable_and_respellable() {
        let set = "namespace other { inline int h(double) { return 2; } }
namespace legacy { inline int h(int) { return 1; } using other::h; }
";
        for tail in [
            "int main() { int (*p)(int) = &legacy::h; return p(1); }",
            "namespace app { template <class T> int f(T t) { return legacy::h(t); } }",
            "namespace app { using legacy::h; }",
            "int call(int (*p)(int)) { return p(1); } int main() { return call(legacy::h); }",
        ] {
            with_name(&format!("{set}{tail}"), "legacy::h", "legacy", "acme", |ask, _, _| {
                let answer = ask.requal.unwrap().projected_ref_owner(ask.anchor);
                assert_eq!(answer, Err(RequalReason::QualifierUnstable), "{tail}");
                assert_eq!(respellable(ask), Ok(()), "{tail}");
            });
        }
    }

    /// WP-567: the other answers Kiln gives for a name of these programs hold it.
    #[test]
    fn wp567_a_name_kiln_refuses_is_held_with_its_reason() {
        let source = "namespace legacy { template <class T> int f(T x) { return x; }
template <class T> int call(T x) { return (f)(x); }
struct B { B *next; }; }
int v = sizeof(legacy::B);
";
        with_name(source, "legacy::B", "legacy", "acme", |ask, _, _| {
            assert_eq!(respellable(ask), Ok(()));
            let refs = &ask.unit.ast().written_refs;
            let row = |text: &str, skip: usize| {
                let at = ask.unit.main_file().unwrap();
                let lo = u32::try_from(source.find(text).unwrap() + skip).unwrap();
                refs.iter()
                    .find(|(_, r)| ask.unit.sm().offset_of(r.range.lo) == Some((at, lo)))
                    .unwrap()
                    .0
            };
            let (dependent, injected) = (row("(f)(x)", 1), row("B *next", 0));
            for (anchor, answer, held) in [
                (dependent, RequalReason::DependentName, R::RequalDependentName),
                (injected, RequalReason::InjectedClassName, R::RequalInjectedClassName),
            ] {
                ask.anchor = anchor;
                assert_eq!(ask.requal.unwrap().projected_ref_owner(anchor), Err(answer));
                assert_eq!(respellable(ask), Err(held.into()));
            }
        });
    }

    /// WP-567: what each refusal of the owner query does to the name. The last
    /// ones cannot be returned for a row of a session without edits.
    #[test]
    fn wp567_every_other_refusal_holds() {
        use RequalReason as Q;
        for (reason, held) in [
            (Q::QualifierUnstable, None),
            (Q::DependentMemberQualifier, Some(R::DependentMemberQualifier)),
            (Q::ObjectClassLookup, Some(R::DependentMemberQualifier)),
            (Q::DependentName, Some(R::RequalDependentName)),
            (Q::InjectedClassName, Some(R::RequalInjectedClassName)),
            (Q::NoEvidence, Some(R::RequalNoEvidence)),
            (Q::NotNamespaceMember, Some(R::RequalNotNamespaceMember)),
            (Q::FriendDeclares, Some(R::RequalFriendDeclares)),
            (Q::DeclaratorId, Some(R::RequalDeclaratorId)),
            (Q::LayoutNotRecorded, Some(R::RequalUnanswered)),
            (Q::NoNameToken, Some(R::RequalUnanswered)),
            (Q::Forwarder, Some(R::RequalUnanswered)),
            (Q::DirectiveNomination, Some(R::RequalUnanswered)),
        ] {
            assert_eq!(requal_refusal(reason), held, "{reason:?}");
        }
    }

    /// WP-603: of all refusals, the judge decides only on the one that says
    /// Kiln cannot tell.
    #[test]
    fn wp603_the_judge_decides_only_where_kiln_cannot_tell() {
        use RequalReason as Q;
        let held = [
            Q::DependentMemberQualifier,
            Q::ObjectClassLookup,
            Q::DependentName,
            Q::InjectedClassName,
            Q::NoEvidence,
            Q::NotNamespaceMember,
            Q::FriendDeclares,
            Q::DeclaratorId,
            Q::LayoutNotRecorded,
        ];
        for reason in held {
            let why = requal_refusal(reason).unwrap().into();
            assert_eq!(judge_decides(why), reason == Q::DependentName, "{reason:?}");
        }
        for why in [R::RequalNoSession, R::SpliceJoinsTokens, R::AnchorUnnamed] {
            assert!(!judge_decides(why.into()), "{why:?}");
        }
    }

    /// WP-603: Kiln refuses a qualifier after `->` on a dependent object for a
    /// defect of its own, so an argument's candidate is held there. It is not
    /// held for a name whose template argument Kiln cannot tell. Every other
    /// spelling is held for both.
    #[test]
    fn wp603_a_member_qualifier_is_held_in_an_argument() {
        let source = "namespace legacy { struct B { int k(); }; }
int v = sizeof(legacy::B);
template <class T> int f(T *p) { return p->legacy::B::k(); }
template <class T> int call(T x) { return (f)(x); }
";
        with_name(source, "legacy::B", "legacy", "acme", |ask, keys, view| {
            let Ok(Spelled::Replace(write)) = spell(ask, keys, Rung::Full, Side::M, view) else {
                panic!("no spelling")
            };
            assert_eq!(argument_writable(ask, &write), Ok(()));
            let named = ask.anchor;
            let at = ask.unit.main_file().unwrap();
            let refs = &ask.unit.ast().written_refs;
            for (text, skip, plan, argument) in [
                ("B::k", 0, R::DependentMemberQualifier, Err(R::DependentMemberQualifier.into())),
                ("(f)(x)", 1, R::RequalDependentName, Ok(())),
            ] {
                let lo = u32::try_from(source.find(text).unwrap() + skip).unwrap();
                let row = refs
                    .iter()
                    .find(|(_, r)| ask.unit.sm().offset_of(r.range.lo) == Some((at, lo)));
                ask.anchor = named;
                let spelling = spell(ask, keys, Rung::Full, Side::M, view).unwrap();
                let planned = JudgeSpelling { spelling, check: SpellingCheck::Plan };
                ask.anchor = row.unwrap().0;
                assert_eq!(writable(ask, &write), Err(plan.into()), "{text}");
                assert_eq!(checked(ask, planned).err(), Some(plan.into()), "{text}");
                assert_eq!(argument_writable(ask, &write), argument, "{text}");
            }
        });
    }

    /// WP-904, WP-929: every rung and a head site keep the white space of the written
    /// name at its `::`, and a class head that loses its leading `::` keeps it too.
    #[test]
    fn wp904_every_rung_keeps_the_white_space() {
        let source = "namespace n { namespace d { int v; } } int f() { return n::\n d ::v; }";
        with_name(source, "n::\n d ::v", "n", "acme", |ask, keys, view| {
            let text = |s: Result<Spelled, Why>| {
                let bytes = s.ok().and_then(|s| replacement(&s).bytes()).unwrap();
                String::from_utf8(bytes).unwrap()
            };
            let mut at = |ask: &Ask<'_>, rung| text(spell(ask, keys, rung, Side::M, view));
            assert_eq!(at(ask, Rung::Reroot), "acme::\n d ::v");
            assert_eq!(at(ask, Rung::Written), "acme::\n d ::v");
            assert_eq!(at(ask, Rung::Full), "::acme::\n d ::v");
            let (file, lo, hi) = ask.site;
            ask.site = (file, lo, hi - 4);
            ask.head = true;
            assert_eq!(at(ask, Rung::Full), "::acme::\n d");
        });
        // Through an alias: the replacement has two qualifiers less than the name.
        let source = "namespace n { int v; } namespace o { namespace p { namespace al = n; } }
int f() { return o::\n p\t::al:: v; }";
        with_name(source, "o::\n p\t::al:: v", "n", "acme", |ask, keys, view| {
            let spelling = spell(ask, keys, Rung::Full, Side::M, view).ok().unwrap();
            assert_eq!(replacement(&spelling).bytes().unwrap(), b"::\n \tacme:: v");
        });
        let source = "namespace n { struct S; } struct n::\n S { int v; };";
        with_name(source, "n::\n S", "n", "acme", |ask, keys, view| {
            let spelling = spell(ask, keys, Rung::Full, Side::M, view).ok().unwrap();
            assert_eq!(replacement(&spelling).bytes().unwrap(), b"acme::\n S");
        });
        // A class of the global namespace: nothing is left before the white space.
        let source = "struct S; struct ::\n S { int v; };";
        with_name(source, "::\n S", "n", "acme", |ask, keys, view| {
            let spelling =
                spell(ask, keys, Rung::Full, Side::S, view).unwrap_or_else(|why| panic!("{why:?}"));
            assert_eq!(replacement(&spelling).bytes().unwrap(), b"\n S");
        });
    }

    /// WP-929: each gap stays at its separator, counted from the last one. What the
    /// replacement has no separator for goes to its first one, and nothing stands before
    /// a leading `::`. No byte is lost, and the order is the one of the source.
    #[test]
    fn wp929_the_white_space_stays_at_its_separator() {
        let gap = |before: &str, after: &str| [before.into(), after.into()];
        let three = || vec![gap("a", "b"), gap("c", "d"), gap("e", "f")];
        for (count, lead, space, want, left) in [
            (2, false, vec![], &["::", "::"][..], ""),
            (2, false, vec![gap("a", "b")], &["::", "a::b"], ""),
            (3, true, vec![gap("a", "b")], &["::", "::", "a::b"], ""),
            (3, false, three(), &["a::b", "c::d", "e::f"], ""),
            (3, true, three(), &["::ab", "c::d", "e::f"], ""),
            (2, false, three(), &["abc::d", "e::f"], ""),
            (2, true, three(), &["::abcd", "e::f"], ""),
            (1, true, three(), &["::abcdef"], ""),
            (0, false, three(), &[], "abcdef"),
        ] {
            let (got, rest) = separators(count, lead, space);
            let got: Vec<_> = got.into_iter().map(|s| String::from_utf8(s).unwrap()).collect();
            assert_eq!(got, want, "{count} {lead}");
            assert_eq!(rest, left.as_bytes(), "{count} {lead}");
        }
    }

    /// WP-904: where Kiln has no answer (here because the last range is not the one of
    /// a token), the name is refused as with a comment.
    #[test]
    fn wp904_an_error_of_the_query_refuses() {
        with_name(
            "namespace n { int value; } int f() { return n::\nvalue; }",
            "n::\nvalue",
            "n",
            "acme",
            |ask, _, _| {
                let (components, global) = chain(ask.unit.ast(), ask.anchor).unwrap();
                let (_, lo, _) = ask.site;
                let space = |at| gap_space(ask, &components[..1], global, Some(lo + at));
                assert_eq!(space(4), Ok(vec![[vec![], b"\n".to_vec()]]));
                assert_eq!(space(5), Err(Reason::CommentInName.into()));
            },
        );
    }

    /// WP-904: in a unit without a preprocessing record no token of a name has a range, so
    /// no name is respelled there, with white space or without.
    #[test]
    fn wp904_a_unit_without_a_record_respells_no_name() {
        for name in ["n::value", "n::\nvalue"] {
            let source = format!("namespace n {{ int value; }} int f() {{ return {name}; }}");
            with_name_in(false, &source, name, "n", "acme", |ask, keys, view| {
                assert!(ask.unit.pp_record().is_none());
                let spelling = spell(ask, keys, Rung::Full, Side::M, view);
                assert_eq!(spelling.err(), Some(R::AnchorTokenRefused.into()));
            });
        }
    }

    /// The declarator of the WP-252 cases: a return type that ends in a
    /// template argument list, so a new leading `::` before the declarator-id
    /// would continue its nested-name (`legacy::E<int> ::legacy::f()`).
    const GLUED: &str = "namespace legacy { template <class T> struct E { T v; }; E<int> f(); }
legacy::E<int> legacy::f() { return {1}; }
";

    /// WP-252 (`spec/migrate.md` §11.5): a retained (`Side::S`) declarator is
    /// rooted only with Kiln's exact-site proof, as a moving one is. With no
    /// projection and no in-place session there is none, so the full rung
    /// refuses `declarator_placement_unknown`, never the row 111 spelling
    /// `::legacy::f`.
    #[test]
    fn wp252_retained_rooted_declarator_needs_kiln_proof() {
        with_name(GLUED, "legacy::f", "legacy", "acme", |ask, keys, view| {
            ask.requal = None;
            assert!(ask.retained.is_none());
            let full = spell(ask, keys, Rung::Full, Side::S, view);
            assert!(
                matches!(full, Err(Why::Other(Reason::DeclaratorPlacementUnknown))),
                "{:?}",
                full.map(|s| replacement(&s).bytes())
            );
        });
    }

    /// WP-252: a multi-component reroot writes `--to` absolutely when the
    /// leader's base is not under it (`legacy::f` inside `outer`, rule
    /// `outer::legacy` -> `acme`: `::acme::f`). That new `::` before a
    /// declarator-id needs Kiln's proof too; the in-place query takes a
    /// single-component rule only, so the reroot refuses.
    #[test]
    fn wp252_multi_component_reroot_of_a_declarator_needs_kiln_proof() {
        let source = "namespace outer { namespace legacy { template <class T> struct E { T v; }; E<int> f(); }
legacy::E<int> legacy::f() { return {1}; } }
";
        with_name(source, "legacy::f", "outer::legacy", "acme", |ask, keys, _| {
            let tu = ask.unit.ast().tu;
            let reroot = spell(ask, keys, Rung::Reroot, Side::S, tu);
            assert!(
                matches!(reroot, Err(Why::Other(Reason::DeclaratorPlacementUnknown))),
                "{:?}",
                reroot.map(|s| replacement(&s).bytes())
            );
        });
    }

    /// WP-252: a head site's replacement is always led by `::` (H2) and Kiln
    /// has no exact-site proof for a head, so the head of a function or
    /// variable declarator refuses `declarator_placement_unknown`. (A head
    /// site in a replacement list is also refused by the tier-2 declarative
    /// guard before it is spelled; this is the spelling's own rule.) A head in
    /// file text is no such site: it is proposed, and the judge decides (WP-1034).
    #[test]
    fn wp252_declarator_head_is_never_rooted() {
        with_name(GLUED, "legacy::f", "legacy", "acme", |ask, keys, view| {
            let (file, lo, _) = ask.site;
            ask.site = (file, lo, lo + 6);
            ask.head = true;
            ask.tier = Tier::MacroBody;
            for side in [Side::M, Side::S] {
                for rung in [Rung::Full, Rung::Written, Rung::Reroot] {
                    let head = spell(ask, keys, rung, side, view);
                    assert!(
                        matches!(head, Err(Why::Other(Reason::DeclaratorPlacementUnknown))),
                        "{side:?} {rung:?}: {:?}",
                        head.map(|s| replacement(&s).bytes())
                    );
                }
            }
        });
    }
}

#[cfg(test)]
mod definition_candidate_tests {
    use slip_kiln::kiln::ast::written_refs::{
        FOUND_INCOMPLETE_UNMAPPED, FoundDecl, RefLookup, RefQualifier,
    };
    use slip_kiln::kiln::source::Loc;

    use super::*;

    /// WP-802: a set that Kiln marks as not whole names no candidate to spell. Made by
    /// hand: no program is known whose definition-time set has a mark.
    #[test]
    fn a_marked_definition_set_names_no_candidate() {
        const FOUND: DeclId = DeclId::new(20);
        for (mark, want) in [(0, Some(FOUND)), (FOUND_INCOMPLETE_UNMAPPED, None)] {
            let mut refs = WrittenRefs::default();
            refs.set_on(true);
            let row = WrittenRef {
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
            let id = refs.push(row).expect("push written ref");
            let candidate = [FoundDecl { decl: FOUND, found: FOUND }];
            let set = refs.intern_found(&candidate, RefLookup::Unqualified, mark);
            refs.set_found(id, set);
            assert_eq!(definition_candidate(&refs, id), want, "mark {mark}");
        }
    }

    /// The other reader of that set, for a qualified operator: with two candidates the
    /// row names no declaration, and what a marked set holds does not say that the name
    /// is an operator.
    #[test]
    fn wp802_a_marked_definition_set_names_no_operator() {
        use slip_kiln::snippet::{Extra, Snippet, mark_lookup_sets, parse_amended};
        let text = "namespace legacy { struct C {}; struct E {}; int operator+(C, C); int operator+(E, E); }\n\
                    template <class T> int go(T a, T b) { return legacy::operator+(a, b); }\n";
        for (mark, want) in [(0, 1), (FOUND_INCOMPLETE_UNMAPPED, 0)] {
            let operators = parse_amended(
                &Snippet { files: &[("m.cpp", text)], main: "m.cpp", include: &[""], std: "c++20" },
                &Extra::default(),
                |ast| {
                    if mark != 0 {
                        mark_lookup_sets(ast, mark);
                    }
                },
                |parsed| {
                    let ast = parsed.ast;
                    ast.written_refs
                        .iter()
                        .filter(|(id, row)| {
                            row.role == RefRole::Expr
                                && row.found.or(row.entity).is_none()
                                && qualified_operator_anchor(ast, *id, row)
                        })
                        .count()
                },
            );
            assert_eq!(operators, Ok(want), "mark {mark}");
        }
    }
}

#[cfg(test)]
mod wp404_tests {
    use super::*;
    use slip_kiln::kiln::source::SourceManager;
    use slip_kiln::sites::Reason as SiteReason;
    use slip_kiln::{ParseOptions, tree::Tree};
    use slip_model::FileRef;
    use slip_model::transform::Ownership;

    use crate::case_scratch::Scratch;
    use crate::relocate::blocks::MigrateClaimBuilder;

    fn world_with_file_header_rename<'u>(
        unit: &'u Unit<'u>,
        rule: &MigrateRule,
        ownership: &Ownership,
        name: Span,
        main: &FileRef,
    ) -> World<'u> {
        let Located::At { file, lo, hi, tier: tiers::T0, macro_site: None } =
            Sites::new(unit, ownership).name_token(name, b"legacy")
        else {
            panic!("the moving opening has a file-written name")
        };
        assert_eq!(unit.main_file(), Some(file));
        let mut builder = MigrateClaimBuilder::new();
        builder
            .push_replace(
                file,
                lo,
                hi,
                vec![Piece::Literal(b"acme".to_vec())],
                Vec::new(),
                tiers::T0,
                None,
                &|candidate| (file == candidate).then(|| main.clone()),
            )
            .unwrap();
        World::build(unit, rule, ownership, &builder).unwrap()
    }

    fn check_member_edit_case(
        unit: &Unit<'_>,
        rule: &MigrateRule,
        ownership: &Ownership,
        main: &FileRef,
        tag: &str,
        argument: bool,
    ) {
        assert_eq!(unit.errors(), 0, "{tag}");
        let ast = unit.ast();
        let sm = unit.sm();
        let file = unit.main_file().unwrap();
        let roots: Vec<_> = ast.namespace_defs().collect();
        let [_, moving] = roots.as_slice() else { panic!("{tag}: expected two root openings") };
        let sites = Sites::new(unit, ownership);
        let world =
            world_with_file_header_rename(unit, rule, ownership, moving.name.unwrap(), main);
        let session =
            RequalSession::new(ast, sm, unit.pp_record().unwrap(), &NsCounterfactual::NONE);
        let (terminal, row) = ast
            .written_refs
            .iter()
            .find(|(_, row)| {
                row.role == RefRole::Redecl
                    && row.entity.is_some_and(|decl| {
                        ast.decls.get(decl).name().as_ident() == Some(ast.symbols().intern("get"))
                    })
            })
            .unwrap();
        let (components, global) = chain(ast, terminal).unwrap();
        let [root, class, _] = components.as_slice() else { panic!("{tag}: {components:?}") };
        assert!(!global, "{tag}");
        let start = sm.offset_of(ast.written_refs.get(*root).range.lo).unwrap().1;
        let class_lo = sm.offset_of(ast.written_refs.get(*class).range.lo).unwrap().1;
        let end = sm.offset_of(row.range.hi).unwrap().1;
        let edit = respell_member_declarator_in_place(
            &session,
            terminal,
            &[moving.decl],
            ast.symbols().intern("acme"),
            MemberDeclaratorForm::Unrooted,
        )
        .unwrap();
        assert_eq!(edit.renamed_headers.len(), 1, "{tag}");
        assert_eq!(edit.macro_argument_edits.len(), usize::from(argument), "{tag}");
        let ask = Ask {
            unit,
            rule,
            sites: &sites,
            world: &world,
            partial_move: Movement::Unasked,
            requal: Some(&session),
            retained: None,
            keep_verdict: None,
            refuse_wrapped_retained: false,
            split_reference: false,
            anchor: *class,
            terminal,
            site: (file, start, end),
            tier: Tier::File,
            qualifiers: vec![vec![moving.decl]],
            head: false,
        };
        let answer = in_place_member_path(&ask, moving.decl, &components[..2], class_lo);
        let expected = if argument {
            Err(Reason::DeclaratorPlacementUnknown)
        } else {
            Ok(vec![b"acme".to_vec()])
        };
        assert_eq!(answer, expected, "{tag}");
    }

    #[test]
    fn wp426_in_place_member_requires_all_certified_edits() {
        let scratch = Scratch::in_test_root_or_temp("wp426-member-edits").unwrap();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let mut options = ParseOptions::default();
        options.pp_record = true;
        options.written = true;
        for (tag, open, argument) in [
            ("plain", "namespace legacy {", false),
            ("brace", "namespace legacy LB", false),
            ("brace-argument", "namespace legacy LB", true),
            ("keyword-argument", "NSKW legacy {", true),
        ] {
            let source = format!(
                "using StringRef = int;\n\
                 namespace legacy {{ inline int stays() {{ return 0; }} }}\n\
                 #include \"lookup.h\"\n#define LB {{\n#define NSKW namespace\n#define ID(x) x\n\
                 {open} struct X {{ StringRef get(); }}; {} }}\n\
                 StringRef legacy::X::get() {{ return 7; }}\n\
                 int main() {{ return legacy::X{{}}.get() - 7 + stays(); }}\n",
                if argument { "ID(legacy::X) *px = nullptr;" } else { "" },
            );
            let tree = Tree::new(
                &scratch,
                tag,
                &[("m.cpp", source.as_bytes()), ("dep/lookup.h", b"using namespace legacy;\n")],
            )
            .unwrap();
            let ownership = Ownership {
                owned: vec![tree.root().as_os_str().as_encoded_bytes().to_vec()],
                readonly: vec![tree.root().join("dep").as_os_str().as_encoded_bytes().to_vec()],
            };
            let observer = tree.observer("m.cpp", "c++17", &[]);
            let (_, result) = tree
                .parse(&observer, &options, |unit| {
                    check_member_edit_case(unit, &rule, &ownership, &observer.main, tag, argument);
                })
                .unwrap();
            result.unwrap();
        }
    }

    /// Both sides of each split, and the accepted case.
    #[test]
    fn wp404_admit_verdicts() {
        let (want, other) = (NsRef::New(0), NsRef::New(1));
        assert_eq!(admit_verdict(Ok(Some(want)), want), Ok(()));
        assert_eq!(
            admit_verdict(Ok(Some(other)), want),
            Err(ImageLookupError::Lookup(R::AdmitNamesOther))
        );
        assert_eq!(
            admit_verdict(Ok(None), want),
            Err(ImageLookupError::Lookup(R::AdmitNamesNothing))
        );
        assert_eq!(
            admit_verdict(Err(NsViewError::ParentCycle(other)), want),
            Err(ImageLookupError::Structure(R::AdmitImageLookupFailed))
        );
    }

    /// WP-259: only a cut of the child's opening and a position builtin are
    /// lookup refusals of the moved admission; `Unanswerable` is one through
    /// [`ImageLookupError::query`]. A macro of the
    /// child's text that differs at the paste is a class of its own (WP-1113).
    /// Every other Kiln error stays structural.
    /// The match has no wildcard, so a new `NsViewError` variant must be
    /// classified here.
    #[test]
    fn wp259_admit_moved_verdicts() {
        use slip_kiln::kiln::ast::ns_lookup::{
            SplitDirectivePairConflict, SplitDirectiveRespellingConflict,
        };
        use slip_kiln::kiln::source::Loc;
        let (want, other) = (NsRef::New(0), NsRef::New(1));
        let (child, elsewhere) = (DeclId::new(3), DeclId::new(4));
        let child_opening = |d: DeclId| d == child;
        let (used, written) = (Symbol::from_index(1), Symbol::from_index(2));
        let added = |name: Symbol| name == written;
        let lookup = Err(ImageLookupError::Lookup(R::AdmitImageLookupFailed));
        let structure = Err(ImageLookupError::Structure(R::AdmitImageLookupFailed));
        let expected = |error: &NsViewError| match error {
            NsViewError::PositionBuiltin | NsViewError::Unanswerable(_) => lookup,
            NsViewError::NotPlainText(d) if *d == child => lookup,
            NsViewError::MacroStateDiffers(name) if *name == used => {
                Err(ImageLookupError::PastedMacro(R::AdmitImageLookupFailed))
            }
            NsViewError::NotPlainText(_)
            | NsViewError::NoSuchDecl(_)
            | NsViewError::NoSuchNewNs(_)
            | NsViewError::NotANamespace(_)
            | NsViewError::RehomeNotNamespace(_)
            | NsViewError::InvalidRename(_)
            | NsViewError::OverlappingRename(_)
            | NsViewError::MacroNamespaceName { .. }
            | NsViewError::SharedMacroToken { .. }
            | NsViewError::MacroOperatorOrDirective(_)
            | NsViewError::ImportedOrPchNamespace(_)
            | NsViewError::RenameComposedWithEdit
            | NsViewError::NamespaceInAddRemove(_)
            | NsViewError::NotAMember { .. }
            | NsViewError::ParentCycle(_)
            | NsViewError::MacroStateDiffers(_)
            | NsViewError::MacroStateUnknown
            | NsViewError::InlineNamespaceCollision(_)
            | NsViewError::SplitRedeclaration(_)
            | NsViewError::InvalidAddedDirective(_)
            | NsViewError::InvalidDirectivePairs(_)
            | NsViewError::InvalidDirectiveRespelling(_)
            | NsViewError::InvalidSynthetic(_)
            | NsViewError::Forwarder(_)
            | NsViewError::UsingNamesNothing(_)
            | NsViewError::LayoutNotRecorded => structure,
        };
        let errors = [
            NsViewError::PositionBuiltin,
            NsViewError::Unanswerable(elsewhere),
            NsViewError::NotPlainText(child),
            NsViewError::NotPlainText(elsewhere),
            NsViewError::NoSuchDecl(elsewhere),
            NsViewError::NoSuchNewNs(7),
            NsViewError::NotANamespace(elsewhere),
            NsViewError::RehomeNotNamespace(elsewhere),
            NsViewError::InvalidRename(elsewhere),
            NsViewError::OverlappingRename(elsewhere),
            NsViewError::MacroNamespaceName { decl: elsewhere, at: Loc::INVALID },
            NsViewError::SharedMacroToken { at: Loc::INVALID, other: Loc::INVALID },
            NsViewError::MacroOperatorOrDirective(Loc::INVALID),
            NsViewError::ImportedOrPchNamespace(elsewhere),
            NsViewError::RenameComposedWithEdit,
            NsViewError::NamespaceInAddRemove(elsewhere),
            NsViewError::NotAMember { ns: other, decl: elsewhere },
            NsViewError::ParentCycle(other),
            NsViewError::MacroStateDiffers(used),
            NsViewError::MacroStateDiffers(written),
            NsViewError::MacroStateUnknown,
            NsViewError::InlineNamespaceCollision(elsewhere),
            NsViewError::SplitRedeclaration(elsewhere),
            NsViewError::InvalidAddedDirective(Loc::INVALID),
            NsViewError::InvalidDirectivePairs(SplitDirectivePairConflict::Empty),
            NsViewError::InvalidDirectiveRespelling(
                SplitDirectiveRespellingConflict::NotADirective(elsewhere),
            ),
            NsViewError::InvalidSynthetic(1),
            NsViewError::Forwarder(1),
            NsViewError::UsingNamesNothing(elsewhere),
            NsViewError::LayoutNotRecorded,
        ];
        for error in errors {
            assert_eq!(
                admit_moved_verdict(Err(error), want, child_opening, added),
                expected(&error),
                "{error:?}"
            );
        }
        // The child's opening is a lookup refusal only when a child is re-homed.
        assert_eq!(
            admit_moved_verdict(Err(NsViewError::NotPlainText(child)), want, |_| false, added),
            structure
        );
        // Answers go to `admit_verdict` unchanged.
        assert_eq!(admit_moved_verdict(Ok(Some(want)), want, child_opening, added), Ok(()));
        assert_eq!(
            admit_moved_verdict(Ok(Some(other)), want, child_opening, added),
            Err(ImageLookupError::Lookup(R::AdmitNamesOther))
        );
        assert_eq!(
            admit_moved_verdict(Ok(None), want, child_opening, added),
            Err(ImageLookupError::Lookup(R::AdmitNamesNothing))
        );
    }

    #[test]
    fn wp404_image_verdicts() {
        let (want, other) = (NsRef::New(0), NsRef::New(1));
        assert_eq!(image_verdict(Some(want), want), Ok(()));
        assert_eq!(image_verdict(Some(other), want), Err(R::ImageNamesOther));
        assert_eq!(image_verdict(None, want), Err(R::ImageNamesNothing));
    }

    #[test]
    fn wp404_anchor_token_verdicts() {
        let file = SourceManager::new().add_virtual("t.cpp", String::new()).unwrap();
        let at = |tier, macro_site| Located::At { file, lo: 1, hi: 2, tier, macro_site };
        assert_eq!(anchor_token_at(&at(tiers::T0, None), Tier::File), Ok((file, 1, 2)));
        assert_eq!(anchor_token_at(&at(tiers::T1, None), Tier::MacroArgument), Ok((file, 1, 2)));
        // Located, at another tier than the site's.
        assert_eq!(anchor_token_at(&at(tiers::T1, None), Tier::File), Err(R::AnchorTokenUnlocated));
        assert_eq!(
            anchor_token_at(&at(tiers::T0, None), Tier::MacroArgument),
            Err(R::AnchorTokenUnlocated)
        );
        // Refused by Kiln.
        let refused = Located::Refused {
            reason: SiteReason::MacroBody,
            tier: tiers::T0,
            at: None,
            macro_site: None,
        };
        assert_eq!(anchor_token_at(&refused, Tier::File), Err(R::AnchorTokenRefused));
    }

    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "exercises moving, staying, and specialization declarators on one split session"
    )]
    fn split_moving_declarators_certify_members_and_namespace_decls_and_fail_closed_on_stayers() {
        use slip_kiln::kiln::requal::{AddedUsingDirective, OpeningWrapSegment, SplitSide};
        use slip_model::transform::Ownership;

        const HEADER: &[u8] = b"#pragma once
namespace legacy {
namespace yaml {
struct Stayer { Stayer(); void stay(); };
struct Node {};
struct IO {
  IO(int x);
  ~IO();
  void set(int x);
  Node *get();
  Node val();
  static int count;
};
template <class T> struct ScalarTraits {};
template <> struct ScalarTraits<int> { static void output(int x); };
template <class T> struct Seq {};
}
namespace cl {
void stayer();
void mover();
extern int flag;
}
}
#define REOPEN(T) namespace legacy { namespace yaml { template <> struct Seq<T> {}; } }
REOPEN(int)
REOPEN(long)
";
        const MAIN: &[u8] = b"#include \"h.h\"
using namespace legacy;
using namespace yaml;
using namespace cl;
Stayer::Stayer() {}
void Stayer::stay() {}
IO::IO(int x) { (void)x; }
IO::~IO() {}
void IO::set(int x) { (void)x; }
Node *IO::get() { return nullptr; }
Node IO::val() { return Node{}; }
int IO::count = 0;
void ScalarTraits<int>::output(int x) { (void)x; }
void cl::stayer() {}
void cl::mover() {}
int cl::flag = 1;
";
        let scratch = Scratch::in_test_root_or_temp("split-moving-decl-unit").unwrap();
        let tree = Tree::new(&scratch, "u", &[("h.h", HEADER), ("m.cpp", MAIN)]).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let (_, res) = tree
            .parse(&observer, &opts, |unit| {
                assert_eq!(unit.errors(), 0);
                let ast = unit.ast();
                let sm = unit.sm();
                let pp = unit.pp_record().unwrap();
                let acme = ast.symbols().intern("acme");
                let yaml = ast.symbols().intern("yaml");
                let cl = ast.symbols().intern("cl");
                let mut defs = ast.namespace_defs();
                let root = defs.next().unwrap().decl;
                let ns_yaml = defs.next().unwrap().decl;
                let ns_cl = defs.next().unwrap().decl;
                let stayer_cls = ast.decls.members(ns_yaml).next().unwrap();
                let stayer_ext = ast.decl_extents.get(stayer_cls).unwrap().full;
                let cl_stayer = ast.decls.members(ns_cl).next().unwrap();
                let cl_stayer_ext = ast.decl_extents.get(cl_stayer).unwrap().full;
                let segments = vec![
                    OpeningWrapSegment {
                        opening: root,
                        start: None,
                        end: Some(stayer_ext.lo),
                        side: SplitSide::Moved,
                    },
                    OpeningWrapSegment {
                        opening: root,
                        start: Some(stayer_ext.lo),
                        end: Some(stayer_ext.hi),
                        side: SplitSide::Retained,
                    },
                    OpeningWrapSegment {
                        opening: root,
                        start: Some(stayer_ext.hi),
                        end: Some(cl_stayer_ext.lo),
                        side: SplitSide::Moved,
                    },
                    OpeningWrapSegment {
                        opening: root,
                        start: Some(cl_stayer_ext.lo),
                        end: Some(cl_stayer_ext.hi),
                        side: SplitSide::Retained,
                    },
                    OpeningWrapSegment {
                        opening: root,
                        start: Some(cl_stayer_ext.hi),
                        end: None,
                        side: SplitSide::Moved,
                    },
                    OpeningWrapSegment {
                        opening: ns_yaml,
                        start: None,
                        end: Some(stayer_ext.lo),
                        side: SplitSide::Moved,
                    },
                    OpeningWrapSegment {
                        opening: ns_yaml,
                        start: Some(stayer_ext.lo),
                        end: Some(stayer_ext.hi),
                        side: SplitSide::Retained,
                    },
                    OpeningWrapSegment {
                        opening: ns_yaml,
                        start: Some(stayer_ext.hi),
                        end: None,
                        side: SplitSide::Moved,
                    },
                    OpeningWrapSegment {
                        opening: ns_cl,
                        start: None,
                        end: Some(cl_stayer_ext.lo),
                        side: SplitSide::Moved,
                    },
                    OpeningWrapSegment {
                        opening: ns_cl,
                        start: Some(cl_stayer_ext.lo),
                        end: Some(cl_stayer_ext.hi),
                        side: SplitSide::Retained,
                    },
                    OpeningWrapSegment {
                        opening: ns_cl,
                        start: Some(cl_stayer_ext.hi),
                        end: None,
                        side: SplitSide::Moved,
                    },
                ];
                let dirs: Vec<_> = ast
                    .written_refs
                    .iter()
                    .filter(|(_, r)| r.role == RefRole::UsingDirective)
                    .map(|(_, r)| r.enclosing.unwrap())
                    .collect();
                let p0 = [acme];
                let p1 = [acme, yaml];
                let p2 = [acme, cl];
                let additions = [
                    AddedUsingDirective {
                        at: ast.decl_extents.get(dirs[0]).unwrap().semi().unwrap().hi,
                        written: &p0,
                        rooted: true,
                        target: &p0,
                        at_boundary: None,
                    },
                    AddedUsingDirective {
                        at: ast.decl_extents.get(dirs[1]).unwrap().semi().unwrap().hi,
                        written: &p1,
                        rooted: true,
                        target: &p1,
                        at_boundary: None,
                    },
                    AddedUsingDirective {
                        at: ast.decl_extents.get(dirs[2]).unwrap().semi().unwrap().hi,
                        written: &p2,
                        rooted: true,
                        target: &p2,
                        at_boundary: None,
                    },
                ];
                let session = RequalSession::with_split_segments(
                    ast,
                    sm,
                    pp,
                    &[root, ns_yaml, ns_cl],
                    &segments,
                    acme,
                    &additions,
                )
                .unwrap();
                let own = Ownership {
                    owned: unit.inputs().iter().map(|f| f.path.clone()).collect(),
                    readonly: vec![],
                };
                let sites = Sites::new(unit, &own);
                let builder = MigrateClaimBuilder::new();
                let world = World::build(unit, &rule, &own, &builder).unwrap();
                let main_file = unit.main_file().unwrap();
                let mut seen = std::collections::BTreeMap::new();
                for (id, row) in ast.written_refs.iter() {
                    if !matches!(row.role, RefRole::Redecl | RefRole::SpecTarget) {
                        continue;
                    }
                    let Some(decl) = ast.written_refs.declared(id) else { continue };
                    let member =
                        ast.decls.get(decl).ctx().is_some_and(|c| ast.decls.record(c).is_some());
                    let anchor_id = if member {
                        let QualLink::Entry(q) = row.qualifier.link() else { continue };
                        q
                    } else {
                        id
                    };
                    let (comps, _) = chain(ast, anchor_id).unwrap();
                    let first = ast.written_refs.get(comps[0]).range.lo;
                    let last = ast.written_refs.get(anchor_id).range.hi;
                    let Some((file, lo)) = sm.offset_of(first) else { continue };
                    let Some((f2, hi)) = sm.offset_of(last) else { continue };
                    if file != main_file || f2 != main_file {
                        continue;
                    }
                    let anchor_lo =
                        sm.offset_of(ast.written_refs.get(anchor_id).range.lo).unwrap().1;
                    let view = if member {
                        ast.decls.get(ast.decls.get(decl).ctx().unwrap()).ctx().unwrap()
                    } else {
                        ast.decls.get(decl).ctx().unwrap()
                    };
                    let ask = Ask {
                        unit,
                        rule: &rule,
                        sites: &sites,
                        world: &world,
                        partial_move: Movement::Unasked,
                        requal: None,
                        retained: Some(Ok(&session)),
                        keep_verdict: None,
                        refuse_wrapped_retained: false,
                        split_reference: false,
                        anchor: anchor_id,
                        terminal: id,
                        site: (file, lo, hi),
                        tier: Tier::File,
                        qualifiers: vec![vec![]; comps.len() - 1],
                        head: false,
                    };
                    let anchor_text =
                        sm.text(file).as_bytes()[anchor_lo as usize..hi as usize].to_vec();
                    let anchor_piece = AnchorPiece {
                        piece: Piece::Identifier { text: anchor_text, key: None },
                        lo: anchor_lo,
                        space: Vec::new(),
                    };
                    let decl_entry = ast.decls.get(decl);
                    let label = match decl_entry.kind() {
                        DeclKind::CXXConstructor => {
                            let cls = ast.decls.get(decl_entry.ctx().unwrap()).name();
                            ast.names
                                .simple_spelling(cls, ast.symbols())
                                .unwrap_or_else(|| format!("{cls:?}"))
                        }
                        DeclKind::CXXDestructor => {
                            let cls = ast.decls.get(decl_entry.ctx().unwrap()).name();
                            format!(
                                "~{}",
                                ast.names
                                    .simple_spelling(cls, ast.symbols())
                                    .unwrap_or_else(|| format!("{cls:?}"))
                            )
                        }
                        _ => ast
                            .names
                            .simple_spelling(decl_entry.name(), ast.symbols())
                            .unwrap_or_else(|| format!("{:?}", decl_entry.name())),
                    };
                    // Side::Out always fails closed.
                    assert_eq!(
                        split_declarator(
                            &ask,
                            &session,
                            Side::Out,
                            view,
                            comps.len() - 1,
                            anchor_piece.clone(),
                        )
                        .err(),
                        Some(Reason::DeclaratorPlacementUnknown)
                    );
                    let res = split_declarator(
                        &ask,
                        &session,
                        Side::M,
                        view,
                        comps.len() - 1,
                        anchor_piece,
                    );
                    let got = match res {
                        Ok(Spelled::Replace(r)) => {
                            Ok(String::from_utf8(r.bytes().unwrap()).unwrap())
                        }
                        Ok(Spelled::KeepCertified(_)) => panic!("Side::M must not keep certified"),
                        Err(e) => Err(e),
                    };
                    seen.insert(label, got);
                }
                assert_eq!(seen.get("IO"), Some(&Ok("::acme::yaml::IO".to_owned())));
                assert_eq!(seen.get("~IO"), Some(&Ok("::acme::yaml::IO".to_owned())));
                assert_eq!(seen.get("set"), Some(&Ok("::acme::yaml::IO".to_owned())));
                assert_eq!(seen.get("get"), Some(&Ok("::acme::yaml::IO".to_owned())));
                assert_eq!(seen.get("val"), Some(&Ok("acme::yaml::IO".to_owned())));
                assert_eq!(seen.get("count"), Some(&Ok("::acme::yaml::IO".to_owned())));
                assert_eq!(seen.get("mover"), Some(&Ok("::acme::cl::mover".to_owned())));
                assert_eq!(seen.get("flag"), Some(&Ok("::acme::cl::flag".to_owned())));
                // Kiln WP-5273 certifies out-of-line member spellings of explicit
                // specializations (`ScalarTraits<int>::output`).
                assert_eq!(seen.get("output"), Some(&Ok("::acme::yaml::ScalarTraits".to_owned())));
                // Stayers still fail closed under Side::M.
                assert_eq!(seen.get("Stayer"), Some(&Err(Reason::DeclaratorPlacementUnknown)));
                assert_eq!(seen.get("stay"), Some(&Err(Reason::DeclaratorPlacementUnknown)));
                assert_eq!(seen.get("stayer"), Some(&Err(Reason::DeclaratorPlacementUnknown)));
            })
            .unwrap();
        res.unwrap();
    }

    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "sets up split session and checks both C-linkage forms under Side::M"
    )]
    fn split_declarator_refuses_side_m_unchanged_c_linkage_on_both_forms() {
        use slip_kiln::kiln::requal::{OpeningWrapSegment, SplitSide};
        use slip_model::transform::Ownership;

        const HEADER: &[u8] = b"#pragma once\nnamespace legacy {\nint stay_sibling();\nnamespace a { extern \"C\" int c_fn(); }\n}\n";
        const MAIN: &[u8] =
            b"#include \"h.h\"\nnamespace legacy {\nnamespace a { extern \"C\" int c_fn() { return 1; } }\n}\n";
        let scratch = Scratch::in_test_root_or_temp("split-moving-c-linkage-unit").unwrap();
        let tree = Tree::new(&scratch, "u", &[("h.h", HEADER), ("m.cpp", MAIN)]).unwrap();
        let observer = tree.observer("m.cpp", "c++17", &[]);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let (_, res) = tree
            .parse(&observer, &opts, |unit| {
                assert_eq!(unit.errors(), 0);
                let (ast, sm, pp) = (unit.ast(), unit.sm(), unit.pp_record().unwrap());
                let acme = ast.symbols().intern("acme");
                let mut defs = ast.namespace_defs();
                let (h_root, ns_a, m_root, m_ns_a) = (
                    defs.next().unwrap().decl,
                    defs.next().unwrap().decl,
                    defs.next().unwrap().decl,
                    defs.next().unwrap().decl,
                );
                let stayer = ast.decls.members(h_root).next().unwrap();
                let ext = ast.decl_extents.get(stayer).unwrap().full;
                let seg =
                    |opening, start, end, side| OpeningWrapSegment { opening, start, end, side };
                let segments = vec![
                    seg(h_root, None, Some(ext.lo), SplitSide::Moved),
                    seg(h_root, Some(ext.lo), Some(ext.hi), SplitSide::Retained),
                    seg(h_root, Some(ext.hi), None, SplitSide::Moved),
                    seg(ns_a, None, None, SplitSide::Moved),
                    seg(m_root, None, None, SplitSide::Moved),
                    seg(m_ns_a, None, None, SplitSide::Moved),
                ];
                let session = RequalSession::with_split_segments(
                    ast,
                    sm,
                    pp,
                    &[h_root, ns_a, m_root, m_ns_a],
                    &segments,
                    acme,
                    &[],
                )
                .unwrap();
                let own = Ownership {
                    owned: unit.inputs().iter().map(|f| f.path.clone()).collect(),
                    readonly: vec![],
                };
                let (sites, builder) = (Sites::new(unit, &own), MigrateClaimBuilder::new());
                let world = World::build(unit, &rule, &own, &builder).unwrap();
                let main_file = unit.main_file().unwrap();
                let mut tested = false;
                for (id, row) in ast.written_refs.iter() {
                    if row.role != RefRole::Redecl {
                        continue;
                    }
                    let Some(decl) = ast.written_refs.declared(id) else {
                        continue;
                    };
                    if ast.decls.get(decl).kind() != DeclKind::Function {
                        continue;
                    }
                    let (Some((file, lo)), Some((f2, hi))) =
                        (sm.offset_of(row.range.lo), sm.offset_of(row.range.hi))
                    else {
                        continue;
                    };
                    if file != main_file || f2 != main_file {
                        continue;
                    }
                    let target = projected_respell_target(&session, id, 0).unwrap();
                    for form in
                        [MemberDeclaratorForm::Unrooted, MemberDeclaratorForm::ParenthesizedRooted]
                    {
                        let edit =
                            respell_namespace_declarator_admissible(&session, id, 0, target, form)
                                .unwrap();
                        assert!(edit.is_unchanged(), "{form:?}: {edit:?}");
                    }
                    let ask = Ask {
                        unit,
                        rule: &rule,
                        sites: &sites,
                        world: &world,
                        partial_move: Movement::Unasked,
                        requal: None,
                        retained: Some(Ok(&session)),
                        keep_verdict: None,
                        refuse_wrapped_retained: false,
                        split_reference: false,
                        anchor: id,
                        terminal: id,
                        site: (file, lo, hi),
                        tier: Tier::File,
                        qualifiers: vec![],
                        head: false,
                    };
                    let text = sm.text(file).as_bytes()[lo as usize..hi as usize].to_vec();
                    let piece = AnchorPiece {
                        piece: Piece::Identifier { text, key: None },
                        lo,
                        space: Vec::new(),
                    };
                    assert_eq!(
                        split_declarator(&ask, &session, Side::M, ns_a, 0, piece).err(),
                        Some(Reason::DeclaratorPlacementUnknown)
                    );
                    tested = true;
                }
                assert!(tested, "expected unqualified extern \"C\" redeclaration in m.cpp");
            })
            .unwrap();
        res.unwrap();
    }
}

/// The rows [`defines_tag`] reads. `@` stands before the name asked about and
/// is not part of the source.
#[cfg(test)]
mod defines_tag_tests {
    use super::*;
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

    const DECLARED: &str = "namespace n {
struct X { struct I; union U; enum class E : int; enum F : int; void f(); struct K { }; static int s;
  template<class T> struct M; };
struct S; union W; enum class G : int;
template<class T> struct V { struct I; enum class E : int; };
template<class T> struct P;
template<class T> int v = 0;
int g();
}
";

    fn answer(standard: &str, marked: &str) -> bool {
        let marked = format!("{DECLARED}{marked}");
        let at = marked.find('@').unwrap();
        let source = marked.replacen('@', "", 1);
        assert!(!source.contains('@'), "{marked}");
        let snippet =
            Snippet { files: &[("m.cpp", &source)], main: "m.cpp", include: &[], std: standard };
        parse_with_tables(&snippet, &Extra::default(), |parsed| {
            assert_eq!(parsed.errors, 0, "{marked}: {}", parsed.diagnostics);
            let sm = parsed.sm;
            let mut rows = parsed.ast.written_refs.iter().filter(|(_, row)| {
                sm.offset_of(sm.spelling_loc(row.range.lo)).is_some_and(|(_, lo)| lo as usize == at)
            });
            let (id, _) = rows.next().unwrap_or_else(|| panic!("no row: {marked}"));
            assert!(rows.next().is_none(), "{marked}");
            defines_tag(parsed.ast, id)
        })
        .unwrap()
    }

    #[test]
    fn the_head_of_a_class_or_enum_definition_defines_its_tag() {
        for source in [
            "struct n::@S { };",
            "struct ::n::@S { };",
            "union n::@W { int a; };",
            "enum class n::@G : int { a };",
            "struct n::X::@I { };",
            "struct [[maybe_unused]] n::X::@I final : n::X::K { };",
            "struct alignas(8) n::X::@I { };",
            "union n::X::@U { int a; };",
            "enum class n::X::@E : int { a };",
            "enum n::X::@F : int { a };",
            "template<class T> struct n::@P { };",
            "template<class T> struct n::X::@M { };",
            "template<class T> struct n::V<T>::@I { };",
            "template<class T> enum class n::V<T>::@E : int { a };",
            "template<> struct n::V<int>::@I { };",
            "template<> enum class n::V<int>::@E : int { a };",
            "template<> struct n::@V<int> { };",
            "template<class T> struct n::@V<T *> { };",
            "using namespace n; struct X::@I { };",
            "namespace n { struct @S { }; }",
            "#define HEAD(x) struct x { }\nHEAD(n::X::@I);",
            "#define HEAD struct n::X::@I { }\nHEAD;",
            "#define NAME(x) x\nstruct n::X::NAME(@I) { };",
        ] {
            for standard in ["c++17", "c++20", "c++23"] {
                assert!(answer(standard, source), "{standard}: {source}");
            }
        }
    }

    #[test]
    fn a_name_that_defines_no_tag_is_not_such_a_head() {
        for source in [
            "template<> struct n::@V<int>;",
            "template<> struct n::@V<int>; template<> struct n::V<int> { };",
            "template<> struct n::V<int> { }; template<> struct n::@V<int>;",
            "template<class T> struct n::@V<T *>;",
            "template<> enum class n::V<int>::@E : int;",
            "template struct n::@V<int>;",
            "extern template struct n::@V<int>;",
            "template<> struct n::V<int> { }; template struct n::@V<int>;",
            "namespace n { struct @S; }",
            "struct Q { friend struct n::@S; };",
            "struct Q { friend struct n::X::@K; };",
            "struct Q { template<class T> friend struct n::@V; };",
            "struct n::X::@K v;",
            "n::X::@K v;",
            "enum n::X::@F *p;",
            "void n::X::@f() { }",
            "int n::X::@s = 1;",
            "int n::@g() { return 1; }",
            "template<> int n::@v<int> = 1;",
        ] {
            for standard in ["c++17", "c++20", "c++23"] {
                assert!(!answer(standard, source), "{standard}: {source}");
            }
        }
    }
}
