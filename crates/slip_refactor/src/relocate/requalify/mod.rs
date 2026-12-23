//! The requalification engine (`spec/migrate.md` §11; design 195-K,
//! `docs/design/notes/195k-requalify-propose-then-judge.md`).
//!
//! Package K1 (WP-248) builds its base and writes nothing: the placement world π
//! ([`world`]), the closed row classes and P0's outcome per row ([`rows`]), and the
//! counters `m4.rq.*` ([`survey`]). [`ContestTally`] counts, across observers, the
//! sites in shared headers where observers' P0 proposals differ.

mod bodies;
pub mod claims;
mod judge;
mod landings;
pub mod propose;
pub mod recheck;
pub mod rejected;
pub(super) mod retained;
pub mod rows;
mod s2_linkage;
mod spell;
pub(super) mod udir;
pub mod world;

use std::collections::{BTreeMap, HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::ast::written_refs::{QualLink, RefRole};
use slip_kiln::kiln::source::{FileId, Span};
use slip_kiln::ranges;
use slip_kiln::sites::{Located, Reason as SiteReason, Sites};
use slip_model::migrate::{
    BASIS_EXT_BRINGER_HOLDERS, BasisLookup, BasisPartLoader, BasisRoot, BringerHolders, MigrateRule,
};
use slip_model::transform::{FileClass, Ownership};
use slip_model::{Counter, Digest, FileRef};

pub use claims::{write_claims, write_claims_declining};
pub use judge::{
    ExpectedBinding, JudgeAction, JudgeCandidate, JudgeCertificate, JudgeRung, JudgeSite,
    PostReason,
};
pub use propose::Judge;
pub use rows::{Cause, Proposal, Row, RowClass, Site, Unclassified};
use rows::{Classifier, RowsError, RowsOut};
pub use udir::{VISIBILITY_NOTE, VisibilityArm, guarded_nomination};
pub use world::{HViolation, RefusedRoot, Side, World};

use super::blocks::{MigrateClaimBuilder, plan_blocks};
use super::holder;
use super::members::text_pin;
use super::{FileCache, NsCache, namespace_scope_unit, unit_key};

/// What K1 learns about one unit: its rows, the breaks of H, and the counters.
#[derive(Clone, Debug, Default)]
pub struct Survey {
    /// Every written-reference row, in `WrittenRefId` order.
    pub rows: Vec<Row>,
    /// The breaks of H (`spec/migrate.md` §11.2).
    pub h_violations: Vec<HViolation>,
    /// Kiln's token-less selections (class O, never a written name).
    pub token_less: u64,
    /// The claim sites of class D and N written names (owned, tier 0, at their
    /// anchors: RQ-14) with P0's proposal, for [`ContestTally`].
    pub sites: Vec<SiteProposal>,
    /// The owned macro-body sites whose P0 is an edit (design 195-Ka §4), for
    /// [`ContestTally::add_body`].
    pub body_sites: Vec<BodySite>,
    /// Whether the unit's plan holds a `refuse` claim: its round is not
    /// refusal-free (WP-253, `m4.rq.round.refused_tus`).
    pub refused: bool,
    /// The root openings the plan refuses (WP-253, `m4.rq.round.refused_roots`).
    pub refused_roots: Vec<RefusedRoot>,
    /// The nested openings the plan refuses (WP-253, `m4.rq.round.refused_nested`).
    pub refused_nested: Vec<RefusedRoot>,
    /// Basis refusals `plan_blocks` does not plan, left unclaimed by
    /// [`survey_unit`] (`m4.rq.unplanned_waived`): such a round is not
    /// refusal-free either (WP-253 F5, `m4.rq.round.unplanned_waived`).
    pub unplanned_waived: u64,
    /// `m4.rq.*`, sorted by name.
    pub counters: Vec<Counter>,
    /// WP-264: the keys of the units holding a name P0 kept only because its
    /// dead routes died at a bringer, sorted, each once. When verify rejects
    /// the image with a finding on one of them, the run makes it a bringer
    /// holder for the next round rather than freezing the observer
    /// (`spec/migrate.md` §11.3).
    pub brought: Vec<Digest>,
    /// The refusal-chain census of the unit's plan (`spec/harness.md` §6.6,
    /// [`crate::relocate::chains`]): empty unless census mode is on.
    pub chains: Vec<crate::relocate::chains::Chain>,
}

/// P0's proposal at one claim site, as one observer sees it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SiteProposal {
    /// The file's canonical path.
    pub path: Vec<u8>,
    /// The whole written name's byte range.
    pub lo: u32,
    /// End of the range.
    pub hi: u32,
    /// The proposal as the bytes an observer would write (RQ-18, design 253r
    /// §3): `keep`, `reroot`, `unseen`, `split`, `view_split`, `none`, or
    /// `spell_<side> <namespace path>` with the path's inline and unnamed
    /// components removed.
    pub proposal: String,
    /// Namespace-scope unit declared at this written name, if any.
    pub declaration: Option<Digest>,
    /// The original binding of an emitted identifier keep.
    pub retained_spelling: Option<Digest>,
    /// Whether a declaration P0 found here breaks H in this observer (its π is
    /// not its unit's σ): a contest at such a site is a broken basis, counted as
    /// `m4.rq.contested_h`.
    pub found_breaks_h: bool,
    /// The found declarations at the anchor, observer-independent: each one's
    /// entity key (`Keys::key_id`; `None` when it has none) and π, sorted,
    /// without duplicates. [`ContestTally`] reads them to tell a contest between
    /// overload sets on two sides (`contested_split`) from one entity with a
    /// declaration on each side (`contested_side`).
    pub found: Vec<(Option<Digest>, Side)>,
    /// The entities of the found declarations, each with its π, sorted, without
    /// duplicates: `first(strip_shadow(d))` in Kiln's terms. `found` has the
    /// declaration lookup sees, a using-shadow included.
    pub entities: Vec<(Option<Digest>, Side)>,
    /// Some found declaration lies in an opening the plan refuses (WP-253): π read
    /// there (`S`) is not the round's answer, and a contest at such a site is
    /// counted as `m4.rq.contested_refused` only.
    pub found_refused: bool,
    /// The sides the name's walk demanded (π of each `need`, `Out` included;
    /// design 253r §3, WP-253 FR1 ruling 2), sorted, each once:
    /// [`ContestTally`] reads them for `contested_split`.
    pub demanded: Vec<Side>,
    /// At a head site (design macro-viability §3.1): this landing's member of
    /// the site's head obligation (§3.4). A run whose accepted set replaces
    /// the site gives the overlay the obligation.
    pub head: Option<HeadProposal>,
}

impl SiteProposal {
    /// The keys a decision about this name concerns: the entities it names, also
    /// where lookup sees a using-declaration of one. Only an entity can be held.
    pub fn concerns(&self) -> impl Iterator<Item = Digest> + '_ {
        self.entities.iter().filter_map(|&(key, _)| key)
    }
}

/// One landing's share of a head obligation (design macro-viability §3.4,
/// `spec/landed/verify/WP-385.md`): the end of its anchor's carrier in the
/// site's file, the anchor's spelling and the key of the entity it denotes
/// in the pre-image.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HeadProposal {
    pub hi: u32,
    pub ident: Vec<u8>,
    pub key: Digest,
}

/// An owned macro-body site whose P0 is an edit (`Spell` or `Reroot`; design
/// 195-Ka §4, the K2 shape): a class X written name spelled wholly in one
/// replacement list of an owned file, as one observer sees one expansion of it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BodySite {
    /// The canonical path of the file the macro is defined in.
    pub path: Vec<u8>,
    /// The written name's bytes in the replacement list (`ranges::body_range`).
    pub lo: u32,
    /// End of the range.
    pub hi: u32,
    /// The units a refusal would pin (§4): the movers among the found
    /// declarations' units, and the holder's unit when the name is not rooted
    /// by its spelling; unit ids, sorted, without duplicates.
    pub pins: Vec<Digest>,
}

/// K1 over a unit whose plan `builder` already holds (`plan_blocks`' output),
/// walked with the directives the requalifier's claims leave unpaired
/// (WP-351, `builder.unpaired`).
///
/// # Errors
///
/// A world that cannot be built ([`World::build`]), a basis part that fails to
/// load, or a row that fits no class (RQ-2: `unclassified row …`).
pub fn survey<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    builder: &MigrateClaimBuilder,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<Survey, String> {
    let mut world = World::build(unit, rule, ownership, builder)?;
    let mut file_cache = FileCache::new(ownership, subject_path);
    let h_violations = world.h_violations(unit, keys, basis, &mut file_cache)?;
    let mut ns_cache = NsCache::new(rule);
    let holders = bringer_holders(unit, keys, basis, &mut file_cache)?;
    let (classifier, RowsOut { rows, names, hold_gap_udir, .. }, _, udir_counters) =
        udir::classify(
            unit,
            rule,
            basis,
            &mut world,
            (&mut file_cache, &mut ns_cache),
            &builder.unpaired,
            &holders,
        )?;
    let token_less = unit.ast().written_refs.token_less_selections().count() as u64;

    let ast = unit.ast();
    let sites =
        claim_sites(unit, &rows, &classifier, &mut world, keys, &h_violations, &mut file_cache)?;
    // WP-264: the units holding a keep past a bringer.
    let holders: Vec<DeclId> = rows
        .iter()
        .filter(|row| row.past_bringer)
        .filter_map(|row| classifier.writer_unit_of(keys, row.id))
        .collect();
    let mut brought: Vec<Digest> = holders
        .into_iter()
        .filter_map(|u| unit_key(ast, unit.sm(), keys, &mut file_cache, u))
        .collect();
    brought.sort_unstable();
    brought.dedup();
    let refused = builder.refuse_sites().next().is_some();
    let (refused_roots, refused_nested) = world.refused_openings(unit, &mut file_cache);
    let body_sites = body_sites(
        unit,
        ownership,
        &rows,
        &classifier,
        &mut world,
        keys,
        basis,
        &mut file_cache,
        &mut ns_cache,
    )?;

    let mut c: BTreeMap<String, u64> = BTreeMap::new();
    c.insert("m4.rq.rows".to_owned(), rows.len() as u64);
    c.insert("m4.rq.names".to_owned(), names);
    for class in RowClass::ALL {
        c.insert(format!("m4.rq.rows.{}", class.name()), 0);
    }
    for cause in Cause::ALL {
        c.insert(format!("m4.rq.unseen.{}", cause.name()), 0);
    }
    for row in &rows {
        *c.entry(format!("m4.rq.rows.{}", row.class.name())).or_default() += 1;
        *c.entry(format!("m4.rq.p0.{}.{}", row.class.name(), row.proposal.name())).or_default() +=
            1;
        // Design 253r2 §2.6: `unseen` per cause over class D and N names.
        if let (RowClass::D | RowClass::N, Some(cause)) = (row.class, row.unseen) {
            *c.entry(format!("m4.rq.unseen.{}", cause.name())).or_default() += 1;
        }
    }
    c.insert("m4.rq.token_less".to_owned(), token_less);
    c.insert("m4.rq.h_violation".to_owned(), h_violations.len() as u64);
    c.insert("m4.rq.sites".to_owned(), sites.len() as u64);
    // Spells whose view is undefined (WP-248 FR3, F2): WP-249 refuses or holds them.
    let view_split = rows.iter().filter(|row| row.proposal == Proposal::ViewSplit).count();
    c.insert("m4.rq.view_split".to_owned(), view_split as u64);
    c.insert("m4.rq.names_namespace".to_owned(), names_namespace(ast, &rows));
    // WP-343: kept directives whose target is written toward its nominee directly.
    let respelled = rows
        .iter()
        .filter(|row| {
            matches!(row.proposal, Proposal::Spell { .. })
                && ast.written_refs.get(row.id).role == RefRole::UsingDirective
        })
        .count();
    c.insert("m4.rq.udir.target_respelled".to_owned(), respelled as u64);
    // Unqualified names whose walk died at a written directive's `need` or a
    // `Shift` (design 253r2 §2.6, 253r §4), and, until fix round 2 phase B's
    // reader, those whose using-directive link is on the other side from their
    // holder: the fold's holds should tie them; 0 once WP-245 holds whole paths.
    c.insert("m4.rq.hold_gap_udir".to_owned(), hold_gap_udir);
    // The round this unit measured (WP-253; design 195-Ka §3.3): with a refusal in
    // the plan, H is not checked at the refused openings and π there is not the
    // round's answer.
    c.insert("m4.rq.round.refused_tus".to_owned(), u64::from(refused));
    c.insert("m4.rq.round.refused_roots".to_owned(), refused_roots.len() as u64);
    c.insert("m4.rq.round.refused_nested".to_owned(), refused_nested.len() as u64);
    for (name, n) in udir_counters {
        c.insert(name.to_owned(), n);
    }
    let counters = c.into_iter().map(|(name, value)| Counter { name, value }).collect();
    Ok(Survey {
        rows,
        h_violations,
        token_less,
        sites,
        body_sites,
        refused,
        refused_roots,
        refused_nested,
        unplanned_waived: 0,
        counters,
        brought,
        chains: Vec::new(),
    })
}

/// The error of a unit whose rows cannot be classified (RQ-2) or proposed.
fn rows_error(e: RowsError) -> String {
    match e {
        RowsError::Unclassified(u) => format!(
            "unclassified row (RQ-2): role `{}` at {} (row {:?})",
            u.role.spelling(),
            u.at,
            u.id
        ),
        RowsError::NoHolder { id, at } => format!(
            "requalify: row {id:?} at {at} has no holder (Kiln spec/ast.md §18.2); its \
             side_text is undefined (§11.3)"
        ),
        RowsError::Chain { id, at, why } => {
            format!("unclassified row (RQ-2): {why} at {at} (row {id:?}; RQ-14)")
        }
    }
}

/// Rows whose recorded declaration (`found`, else `entity`) is a namespace
/// (RQ-14: each is a `Prefix`); a namespace alias is not one
/// (`m4.rq.names_namespace`).
fn names_namespace(ast: &Ast, rows: &[Row]) -> u64 {
    rows.iter()
        .filter(|row| {
            let r = ast.written_refs.get(row.id);
            r.found.or(r.entity).is_some_and(|d| ast.decls.get(d).kind() == DeclKind::Namespace)
        })
        .count() as u64
}

/// A site's proposal as the key of a contest (RQ-18, design 253r §3): `keep`,
/// `reroot`, `unseen`, `split`, `view_split`, `none`, or `spell_<side>
/// <path>` with the view's path as [`key_path`] gives it (inline and unnamed
/// components removed). Two observers agree at a site iff they would write the
/// same bytes there: the bytes written are a function of the site's text, the
/// side and this path, and `reroot`'s of the text alone. Never a `DeclId`.
/// `prefix` and `tail` rows have no site.
fn site_text(proposal: Proposal, path: impl FnOnce(DeclId) -> Vec<Vec<u8>>) -> String {
    match proposal {
        Proposal::Spell { side, view } => {
            let p: Vec<String> =
                path(view).iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect();
            format!("spell_{} {}", side.name(), p.join("::"))
        }
        Proposal::Keep
        | Proposal::Reroot
        | Proposal::Unseen
        | Proposal::Split
        | Proposal::ViewSplit
        | Proposal::None
        | Proposal::Prefix
        | Proposal::Tail => proposal.name().to_owned(),
    }
}

/// A view's namespace path as a contest key writes it (design 253r §3): the
/// names of the namespaces that hold it, outermost first, the view's own
/// included, without inline and unnamed ones ([`key_segments`]).
fn key_path(ast: &Ast, view: DeclId) -> Vec<Vec<u8>> {
    let mut segments = Vec::new();
    let mut cur = Some(view);
    for _ in 0..MAX_NS_DEPTH {
        let Some(x) = cur else { break };
        match ast.decls.get(x).kind() {
            DeclKind::TranslationUnit => break,
            DeclKind::Namespace => {
                let elided = ast.is_inline_namespace(x) || ast.is_anonymous_namespace(x);
                let mut name = String::new();
                if !elided {
                    ast.write_decl_name(x, false, &mut name);
                }
                segments.push((name.into_bytes(), elided));
            }
            _ => {}
        }
        cur = ast.decls.get(x).ctx();
    }
    segments.reverse();
    key_segments(segments)
}

/// Bound on a namespace's depth.
const MAX_NS_DEPTH: usize = 256;

/// The components of a key path (outermost first), each with whether it is an
/// inline or unnamed namespace, without those (design 253r §3: which inline
/// components appear is decided by what the row wrote, so the elided path is
/// exact).
fn key_segments(segments: Vec<(Vec<u8>, bool)>) -> Vec<Vec<u8>> {
    segments.into_iter().filter(|(_, elided)| !elided).map(|(name, _)| name).collect()
}

/// The movers among some declarations, as pin keys (`spec/migrate.md` §11.9).
#[derive(Debug, Default)]
pub(super) struct Movers {
    /// The keys and display names, sorted, deduped.
    pub(super) keys: Vec<(Digest, String)>,
    /// Whether a moving declaration was left out because it is no unit
    /// ([`no_unit`]): a namespace or the translation unit (WP-378), or a
    /// `using enum`'s shadow (WP-580).
    pub(super) set_aside: bool,
    /// Whether a unit was left out because it stays without a pin: the basis keeps
    /// it, or it is a read-only file's using-declaration or namespace alias
    /// ([`World::only_read_only`], WP-625). A pin set with no mover and this set can
    /// name no pin that would cure its site (WP-378, `m4.rq.pin_none.units_stay`).
    pub(super) stayed: bool,
}

/// The movers among `units` (a unit inside the root, π not `Out`, the basis does
/// not keep), as pin keys: the one place the requalifier turns declarations into
/// pins (claims, by every stance and arm, and the macro-body sites). A namespace, the
/// translation unit or a `using enum`'s shadow is never one ([`no_unit`], WP-378,
/// `spec/landed/migrate/WP-378.md`): no
/// members fact records it as a unit, so the next fold would stop on its key
/// (`unit_unknown`). One that moves is reported in [`Movers::set_aside`], and a
/// unit that stays without a pin in [`Movers::stayed`], so a site left with no pin names
/// its cause. A namespace-scope `using enum` or `static_assert` that writes a refused
/// name is the pin when the name has no other ([`text_pin`], WP-625): the fold keeps
/// its text.
/// Nor is a closure type ever one (WP-569): the pin is the unit whose
/// text holds the lambda ([`World::text_unit`]), and there is none when Slip knows
/// no such unit.
pub(super) fn movers<L: BasisPartLoader>(
    unit: &Unit<'_>,
    world: &mut World<'_>,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    file_cache: &mut FileCache<'_>,
    units: impl Iterator<Item = DeclId>,
) -> Result<Movers, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut out: BTreeMap<Digest, String> = BTreeMap::new();
    let mut texts: BTreeMap<Digest, String> = BTreeMap::new();
    let mut set_aside = false;
    let mut stayed = false;
    for e in units {
        let Some(e) = world.text_unit(keys, e) else { continue };
        if world.side(e) == Side::Out {
            continue;
        }
        let Some(k) = unit_key(ast, sm, keys, file_cache, e) else {
            if let Some((k, scope)) = text_pin(ast, keys, e)
                && scope
                    .is_none_or(|file| world.root_path(sm, file_cache, e) == Some(file.as_slice()))
                && !basis.is_stay(&k)?
            {
                texts.insert(k, slip_digest::display_name(ast, e));
            }
            continue;
        };
        if out.contains_key(&k) {
            continue;
        }
        if basis.is_stay(&k)? {
            stayed = true;
            continue;
        }
        if no_unit(ast, e) {
            set_aside = true;
            continue;
        }
        if world.side(e) == Side::S && world.only_read_only(keys, file_cache, e, &k) {
            stayed = true;
            continue;
        }
        out.insert(k, slip_digest::display_name(ast, e));
    }
    let keys = if out.is_empty() { texts } else { out };
    Ok(Movers { keys: keys.into_iter().collect(), set_aside, stayed })
}

/// The plan's bringer holders (WP-264, basis root extension 34) seen from
/// `unit`: the holders (`enclosing`) of its written names whose unit's key is in
/// the set, the unit [`holder::writer_unit_of`] names (as for the units a survey
/// offers, `brought`). Empty when the basis has none.
///
/// # Errors
///
/// An extension row that does not decode.
pub(super) fn bringer_holders<L: BasisPartLoader>(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    file_cache: &mut FileCache<'_>,
) -> Result<HashSet<DeclId>, String> {
    let set = basis
        .root_extension(BASIS_EXT_BRINGER_HOLDERS)
        .map(BringerHolders::from_bytes)
        .transpose()
        .map_err(|e| format!("basis extension 34: {e}"))?
        .unwrap_or_default();
    if set.units.is_empty() {
        return Ok(HashSet::new());
    }
    let ast = unit.ast();
    let mut holders = holder::HolderCache::default();
    let mut seen: HashMap<DeclId, bool> = HashMap::new();
    for (id, _) in ast.written_refs.iter() {
        let Some(d) = holder::writer_of(ast, id, &mut holders) else { continue };
        if seen.contains_key(&d) {
            continue;
        }
        let held = holder::writer_unit_of(ast, keys, id, &mut holders)
            .and_then(|u| unit_key(ast, unit.sm(), keys, file_cache, u))
            .is_some_and(|k| set.contains(&k));
        seen.insert(d, held);
    }
    Ok(seen.into_iter().filter_map(|(d, held)| held.then_some(d)).collect())
}

/// A declaration the members fact keys no unit for, whatever `unit_key` gives it
/// (WP-378): a namespace (its openings are blocks, its members the units), the
/// translation unit, or a name a `using enum` introduces (WP-580: the fact lists it
/// where the declaration is, not as a member unit, and no `stay` entry designates
/// one).
fn no_unit(ast: &Ast, d: DeclId) -> bool {
    match ast.decls.get(d).kind() {
        DeclKind::Namespace | DeclKind::TranslationUnit => true,
        DeclKind::UsingShadow => {
            ast.shadow_using(d).is_some_and(|u| ast.decls.get(u).kind() == DeclKind::UsingEnum)
        }
        _ => false,
    }
}

/// The claim sites of `rows` with what each observer found there (RQ-14, design
/// 195-Ka §3.3): the [`ContestTally`]'s input from this unit.
fn claim_sites(
    unit: &Unit<'_>,
    rows: &[Row],
    classifier: &Classifier<'_, '_>,
    world: &mut World<'_>,
    keys: &mut Keys<'_>,
    h_violations: &[HViolation],
    file_cache: &mut FileCache<'_>,
) -> Result<Vec<SiteProposal>, String> {
    // σ of every unit that breaks H: a found declaration breaks H when its unit is
    // one of them and its π is not that σ (WP-248 FR1, F6).
    let h_units: HashMap<DeclId, Side> = h_violations.iter().map(|v| (v.entity, v.sigma)).collect();
    let ast = unit.ast();
    let mut sites = Vec::new();
    for row in rows {
        let Some((file, lo, hi)) = row.site else { continue };
        // A site is given in an owned file only, and a file without a path is
        // read-only (`FileCache`): fail closed rather than drop it.
        let Some(path) = file_cache.path(file).map(<[u8]>::to_vec) else {
            return Err(format!(
                "requalify: row {:?} has a claim site in a file with no path",
                row.id
            ));
        };
        let proposal = site_text(row.proposal, |view| key_path(ast, view));
        let found_decls =
            classifier.found(row.id, ast.written_refs.get(row.id)).unwrap_or_default();
        let found_breaks_h = !h_units.is_empty()
            && found_decls.iter().any(|&d| {
                let e = namespace_scope_unit(ast, keys, d);
                h_units.get(&e).is_some_and(|&sigma| world.side(d) != sigma)
            });
        // The found sides are θ (design 253r3 §5, RQ-25): a header declaration in
        // one observer and a file-scope definition of it in another are one side.
        // θ past its bound (the row is `unseen`, `placement`) falls back to π.
        let mut found: Vec<(Option<Digest>, Side)> = found_decls
            .iter()
            .map(|&d| (keys.key_id(d).ok(), world.found_side(d).unwrap_or_else(|| world.side(d))))
            .collect();
        found.sort_unstable();
        found.dedup();
        let mut entities: Vec<(Option<Digest>, Side)> = found_decls
            .iter()
            .map(|&d| {
                let d = ast.first(ast.strip_shadow(d));
                (keys.key_id(d).ok(), world.found_side(d).unwrap_or_else(|| world.side(d)))
            })
            .collect();
        entities.sort_unstable();
        entities.dedup();
        let found_refused = found_decls.iter().any(|&d| world.in_refused(d));
        let declaration = ast.written_refs.declared(row.terminal).and_then(|d| {
            let u = namespace_scope_unit(ast, keys, d);
            unit_key(ast, unit.sm(), keys, file_cache, u)
        });
        sites.push(SiteProposal {
            declaration,
            path,
            lo,
            hi,
            proposal,
            retained_spelling: None,
            found_breaks_h,
            found,
            entities,
            found_refused,
            demanded: row.demanded.clone(),
            head: row.head.and_then(|h| {
                claims::head_member(unit, ast, keys, row).map(|(ident, key)| HeadProposal {
                    hi: h.carrier_hi,
                    ident,
                    key,
                })
            }),
        });
    }
    Ok(sites)
}

/// The owned macro-body sites of a unit whose P0 is an edit (`Spell` or
/// `Reroot`; design 195-Ka §4, counters `m4.rq.x.body_sites` and
/// `m4.rq.x.body_pins`): every anchor row of a
/// class X written name whose components, from the leader through the anchor,
/// are each written in a macro's replacement list (`Sites::name_token`'s rule
/// 1, `macro_body`), and whose bytes there (`ranges::body_range`) are in an
/// owned file. Its pins (§4): the movers among the units of the found
/// declarations, and the holder's unit when the name is not rooted by its
/// spelling ([`movers`]: never a namespace, WP-378).
#[allow(clippy::too_many_arguments)]
fn body_sites<L: BasisPartLoader>(
    unit: &Unit<'_>,
    ownership: &Ownership,
    rows: &[Row],
    classifier: &Classifier<'_, '_>,
    world: &mut World<'_>,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    file_cache: &mut FileCache<'_>,
    ns_cache: &mut NsCache<'_>,
) -> Result<Vec<BodySite>, String> {
    let ast = unit.ast();
    let wr = &ast.written_refs;
    let sites = Sites::new(unit, ownership);
    let mut out = Vec::new();
    for row in rows {
        if row.class != RowClass::X
            || !matches!(row.proposal, Proposal::Spell { .. } | Proposal::Reroot)
        {
            continue;
        }
        let r = wr.get(row.id);
        let mut in_body = true;
        let mut cur = row.id;
        for _ in 0..rows.len() {
            let c = wr.get(cur);
            if !matches!(
                sites.name_token(c.range, b""),
                Located::Refused { reason: SiteReason::MacroBody, .. }
            ) {
                in_body = false;
                break;
            }
            match c.qualifier.link() {
                QualLink::Entry(q) => cur = q,
                QualLink::None | QualLink::Global | QualLink::Specifier => break,
            }
        }
        if !in_body {
            continue;
        }
        let whole = Span::new(wr.qualified_lo(row.id), r.range.hi);
        let Some(body) = ranges::body_range(unit, whole) else { continue };
        let (file, lo, hi) = (body.range.file, body.range.lo, body.range.hi);
        if file_cache.class(file) != FileClass::Owned {
            continue;
        }
        let Some(path) = file_cache.path(file).map(<[u8]>::to_vec) else { continue };
        let mut units: Vec<DeclId> = classifier
            .found(row.id, r)
            .unwrap_or_default()
            .iter()
            .map(|&d| namespace_scope_unit(ast, keys, d))
            .collect();
        if !classifier.rooted(row.id, ns_cache)
            && let Some(u) = classifier.writer_unit_of(keys, row.id)
        {
            units.push(u);
        }
        let pins = movers(unit, world, keys, basis, file_cache, units.into_iter())?;
        let pins = pins.keys.into_iter().map(|(k, _)| k).collect();
        out.push(BodySite { path, lo, hi, pins });
    }
    Ok(out)
}

/// [`survey`] after `plan_blocks` (the plan K2 will extend): the census of one
/// unit. H is counted, not enforced ([`census_unit`] enforces it). Basis refusals
/// `plan_blocks` does not plan yet (`unplanned_refusal`, WP-194's) leave their
/// block unclaimed instead of failing ([`MigrateClaimBuilder::waive_unplanned`]),
/// counted as `m4.rq.unplanned_waived`: on `main` they would fail most units of a
/// real codebase, and a census of nothing measures nothing.
///
/// # Errors
///
/// `plan_blocks`' other errors and [`survey`]'s.
pub fn survey_unit<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    basis_root: &BasisRoot,
    part_loader: &L,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<Survey, String> {
    plan_and_survey(unit, rule, ownership, basis_root, part_loader, files, subject_path, true)
}

#[allow(clippy::too_many_arguments)]
fn plan_and_survey<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    basis_root: &BasisRoot,
    part_loader: &L,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    waive_unplanned: bool,
) -> Result<Survey, String> {
    let input = slip_digest::Input {
        ast: unit.ast(),
        sm: unit.sm(),
        subject_path,
        inclusions: unit.inclusions(),
    };
    let mut keys = Keys::new(&input);
    let mut basis = BasisLookup::new(basis_root, part_loader);
    let mut builder = MigrateClaimBuilder::new();
    if waive_unplanned {
        builder.waive_unplanned();
    }
    plan_blocks(unit, rule, ownership, &mut keys, &mut basis, files, subject_path, &mut builder)?;
    let mut s = survey(unit, rule, ownership, &mut keys, &mut basis, &builder, subject_path)?;
    if let Some(n) = builder.unplanned_waived() {
        s.unplanned_waived = n;
        s.counters.push(Counter { name: "m4.rq.unplanned_waived".to_owned(), value: n });
        s.counters.sort_by(|a, b| a.name.cmp(&b.name));
    }
    Ok(s)
}

/// `plan_blocks` and [`survey`] with H as a precondition (RQ-1): a unit with σ ≠ π
/// fails the map as a broken basis. Nothing is waived: an unplanned basis refusal
/// fails it as it fails `plan_unit`.
///
/// # Errors
///
/// `plan_blocks`' and [`survey`]'s, and `h_violation: …` naming every unit that
/// breaks H.
pub fn census_unit<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    basis_root: &BasisRoot,
    part_loader: &L,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<Survey, String> {
    let s = plan_and_survey(
        unit,
        rule,
        ownership,
        basis_root,
        part_loader,
        files,
        subject_path,
        false,
    )?;
    if s.h_violations.is_empty() {
        return Ok(s);
    }
    let names: Vec<String> = s
        .h_violations
        .iter()
        .map(|v| format!("{} (π {}, σ {})", v.unit, v.pi.name(), v.sigma.name()))
        .collect();
    Err(format!("h_violation: broken basis (RQ-1): {}", names.join(", ")))
}

/// Cross-observer count of contested sites in shared headers (WP-248 scope 4):
/// a site is shared when two or more observers propose at it, and contested when
/// their proposals differ. Fed one observer at a time; order-independent.
///
/// A contested site is in exactly one of six kinds, the first that matches
/// (§11.3, design 195-Ka §3.3, WP-253 item 6, design 253r §3, 253r2 §4):
/// `contested_refused` (some observer's found declaration lies under an opening
/// its plan refuses, a root or a nested one: π there is not the round's
/// answer); `contested_h` (some observer's found declaration breaks H);
/// `contested_unseen` (some observer's outcome is `unseen`); `contested_side`
/// (one entity, by its key, is found on two sides: the C-linkage shape);
/// `contested_split` (the sides the observers' walks demanded, `Out` included,
/// over every observer, are two or more); `contested_view` (they are at most
/// one: the observers agree on the side and differ in the namespace or the
/// route). Kinds 5 and 6 are complements, so `contested` is the sum of the six
/// kinds, on every round ([`TallySite::kind`]). It also counts the
/// distinct owned macro-body sites whose P0 is an edit and their pin closure
/// ([`ContestTally::add_body`]), and labels the round with its refusals
/// ([`ContestTally::add_round`], [`ContestTally::add_waived`]):
/// `m4.rq.round.refused_tus` (observers whose plan refuses something),
/// `m4.rq.round.refused_roots` (distinct refused root openings),
/// `m4.rq.round.refused_nested` (distinct refused nested openings) and
/// `m4.rq.round.unplanned_waived` (unplanned refusals the census left
/// unclaimed, over every observer).
///
/// K1 writes no claims, so reduce has nothing of this to compare; the tally sits
/// with the census tool until package K5 designs the wire form (design §2.9).
#[derive(Debug, Default)]
pub struct ContestTally {
    paths: HashMap<Vec<u8>, u32>,
    proposals: HashMap<String, u32>,
    entities: HashMap<Digest, u32>,
    /// (path, lo, hi) → what the observers proposed there.
    sites: HashMap<(u32, u32, u32), TallySite>,
    /// Distinct macro-body sites: (path, lo, hi).
    body_sites: HashSet<(u32, u32, u32)>,
    /// The union of the body sites' pins.
    body_pins: HashSet<Digest>,
    /// Observers whose plan refuses something.
    refused_tus: u64,
    /// Distinct refused root openings: (path, offset).
    refused_roots: HashSet<(u32, u64)>,
    /// Distinct refused nested openings: (path, offset).
    refused_nested: HashSet<(u32, u64)>,
    /// Unplanned refusals the observers' census left unclaimed.
    unplanned_waived: u64,
}

/// What some observer saw at a [`TallySite`], each sticky once set.
#[derive(Clone, Copy, Debug, Default)]
struct Marks {
    /// Some observer's found declaration here breaks H.
    breaks_h: bool,
    /// Some observer's found declaration here lies in a refused opening.
    refused: bool,
    /// Some observer's outcome here is `unseen`.
    unseen: bool,
}

/// One site of a [`ContestTally`].
#[derive(Debug)]
struct TallySite {
    /// The first proposal seen.
    proposal: u32,
    /// Observers that proposed here.
    observers: u32,
    /// Two proposals differ here.
    contested: bool,
    /// What some observer saw here.
    marks: Marks,
    /// The sides the observers' walks demanded here (bits of [`side_bit`]).
    demanded: u8,
    /// Each keyed entity found here, with the sides it was found on.
    entity_sides: Vec<(u32, u8)>,
}

impl TallySite {
    fn new(proposal: u32) -> TallySite {
        TallySite {
            proposal,
            observers: 0,
            contested: false,
            marks: Marks::default(),
            demanded: 0,
            entity_sides: Vec::new(),
        }
    }

    fn is_contested(&self) -> bool {
        self.observers >= 2 && self.contested
    }

    /// One entity found here on two sides.
    fn one_entity_two_sides(&self) -> bool {
        self.entity_sides.iter().any(|&(_, s)| s.count_ones() >= 2)
    }

    /// The kind of a contested site, the first whose predicate holds (design
    /// 253r2 §4); `None` when the site is not contested. Total by construction:
    /// the last two predicates are complements.
    fn kind(&self) -> Option<Kind> {
        if !self.is_contested() {
            return None;
        }
        Some(contest_kind(self.marks, self.one_entity_two_sides(), self.demanded))
    }
}

/// The kind of a contested site (design 253r2 §4), first match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Some found declaration lies in a refused opening.
    Refused,
    /// Some found declaration breaks H.
    H,
    /// Some key is `unseen`.
    Unseen,
    /// One keyed entity is found on two sides.
    Side,
    /// The union of the walks' demanded sides has two or more sides.
    Split,
    /// That union has at most one side: same side, different view or route.
    View,
}

/// [`TallySite::kind`] of a contested site from its marks, whether one keyed
/// entity is found on two sides, and the demanded sides' bits.
fn contest_kind(marks: Marks, one_entity_two_sides: bool, demanded: u8) -> Kind {
    if marks.refused {
        Kind::Refused
    } else if marks.breaks_h {
        Kind::H
    } else if marks.unseen {
        Kind::Unseen
    } else if one_entity_two_sides {
        Kind::Side
    } else if demanded.count_ones() >= 2 {
        Kind::Split
    } else {
        Kind::View
    }
}

/// The bit of a side in [`TallySite::sides`].
fn side_bit(s: Side) -> u8 {
    match s {
        Side::M => 1,
        Side::S => 2,
        Side::Out => 4,
    }
}

impl ContestTally {
    /// Adds one observer's sites.
    pub fn add(&mut self, sites: &[SiteProposal]) {
        let mut mine: HashMap<(u32, u32, u32), u32> = HashMap::new();
        for s in sites {
            let next = self.paths.len() as u32;
            let path = *self.paths.entry(s.path.clone()).or_insert(next);
            let next = self.proposals.len() as u32;
            let prop = *self.proposals.entry(s.proposal.clone()).or_insert(next);
            let key = (path, s.lo, s.hi);
            let mut found = Vec::with_capacity(s.found.len());
            for &(entity, side) in &s.found {
                let entity = entity.map(|d| {
                    let next = self.entities.len() as u32;
                    *self.entities.entry(d).or_insert(next)
                });
                found.push((entity, side_bit(side)));
            }
            let site = self.sites.entry(key).or_insert_with(|| TallySite::new(prop));
            site.marks.breaks_h |= s.found_breaks_h;
            site.marks.refused |= s.found_refused;
            site.marks.unseen |= s.proposal == Proposal::Unseen.name();
            for &side in &s.demanded {
                site.demanded |= side_bit(side);
            }
            for (entity, bit) in found {
                let Some(entity) = entity else { continue };
                match site.entity_sides.iter_mut().find(|(x, _)| *x == entity) {
                    Some((_, bits)) => *bits |= bit,
                    None => site.entity_sides.push((entity, bit)),
                }
            }
            match mine.get(&key) {
                // One observer, two proposals at one site: contested on its own.
                Some(&prev) if prev != prop => {
                    site.contested = true;
                    continue;
                }
                Some(_) => continue,
                None => {
                    mine.insert(key, prop);
                }
            }
            site.observers += 1;
            if site.proposal != prop {
                site.contested = true;
            }
        }
    }

    /// Adds one observer's macro-body sites.
    pub fn add_body(&mut self, sites: &[BodySite]) {
        for s in sites {
            let n = self.paths.len() as u32;
            let p = *self.paths.entry(s.path.clone()).or_insert(n);
            self.body_sites.insert((p, s.lo, s.hi));
            self.body_pins.extend(s.pins.iter().copied());
        }
    }

    /// Adds one observer's round label: whether its plan refuses something, and
    /// the root and nested openings it refuses.
    pub fn add_round(&mut self, refused: bool, roots: &[RefusedRoot], nested: &[RefusedRoot]) {
        self.refused_tus += u64::from(refused);
        for r in roots {
            let n = self.paths.len() as u32;
            let p = *self.paths.entry(r.path.clone()).or_insert(n);
            self.refused_roots.insert((p, r.offset));
        }
        for r in nested {
            let n = self.paths.len() as u32;
            let p = *self.paths.entry(r.path.clone()).or_insert(n);
            self.refused_nested.insert((p, r.offset));
        }
    }

    /// Adds one observer's unplanned refusals that its census left unclaimed
    /// ([`Survey::unplanned_waived`]): a round with any is not refusal-free
    /// (WP-253 F5).
    pub fn add_waived(&mut self, n: u64) {
        self.unplanned_waived += n;
    }

    /// [`ContestTally::add`], [`ContestTally::add_body`],
    /// [`ContestTally::add_round`] and [`ContestTally::add_waived`] of one
    /// observer's survey.
    pub fn add_survey(&mut self, s: &Survey) {
        self.add(&s.sites);
        self.add_body(&s.body_sites);
        self.add_round(s.refused, &s.refused_roots, &s.refused_nested);
        self.add_waived(s.unplanned_waived);
    }

    /// Sites two or more observers proposed at.
    pub fn shared(&self) -> u64 {
        self.sites.values().filter(|e| e.observers >= 2).count() as u64
    }

    /// Shared sites where the observers' proposals differ.
    pub fn contested(&self) -> u64 {
        self.sites.values().filter(|e| e.is_contested()).count() as u64
    }

    /// WP-463. Report contests without giving a disagreement a veto.
    pub fn is_contested_at(&self, path: &[u8], lo: u32, hi: u32) -> bool {
        self.paths
            .get(path)
            .and_then(|&id| self.sites.get(&(id, lo, hi)))
            .is_some_and(TallySite::is_contested)
    }

    fn kind_count(&self, kind: Kind) -> u64 {
        self.sites.values().filter(|e| e.kind() == Some(kind)).count() as u64
    }

    /// Contested sites where some observer's found declaration lies in an opening
    /// its plan refuses (WP-253 item 6): the contest is the refused round's, not a
    /// requalification question; it is in no other kind.
    pub fn contested_refused(&self) -> u64 {
        self.kind_count(Kind::Refused)
    }

    /// Contested sites, not `contested_refused`, where some observer's found
    /// declaration breaks H (the contest is a broken basis, not a requalification
    /// question).
    pub fn contested_h(&self) -> u64 {
        self.kind_count(Kind::H)
    }

    /// Contested sites, neither `contested_refused` nor `contested_h`, where some
    /// observer's outcome is `unseen` (design 253r §3): Kiln's record does not
    /// show that observer's route, so its outcome is no answer to compare.
    pub fn contested_unseen(&self) -> u64 {
        self.kind_count(Kind::Unseen)
    }

    /// Contested sites, none of `contested_refused`, `contested_h` or
    /// `contested_unseen`, where one entity is found on two sides (design 195-Ka
    /// §3.3, the C-linkage shape of 195-K §4.4).
    pub fn contested_side(&self) -> u64 {
        self.kind_count(Kind::Side)
    }

    /// Contested sites, none of the kinds above, where the sides the observers'
    /// walks demanded (π of each `need`, `Out` included: WP-253 FR1 ruling 2),
    /// over every observer, are not one side (design 253r §3: observers see
    /// different overload sets, or reach the name through hops on different
    /// sides; `Out` against `M` covers the old meaning).
    pub fn contested_split(&self) -> u64 {
        self.kind_count(Kind::Split)
    }

    /// Contested sites, none of the kinds above: the demanded sides, over every
    /// observer, are at most one (design 253r2 §4, lemma V). The observers agree
    /// on the side and differ in the namespace or the route (`spell_m legacy::a`
    /// against `spell_m legacy::b`): a true contest, handled downstream as
    /// `contested_split` is.
    pub fn contested_view(&self) -> u64 {
        self.kind_count(Kind::View)
    }

    /// Unplanned refusals the observers' census left unclaimed
    /// (`m4.rq.round.unplanned_waived`).
    pub fn unplanned_waived(&self) -> u64 {
        self.unplanned_waived
    }

    /// Distinct owned macro-body sites whose P0 is an edit (`Spell`, `Reroot`).
    pub fn body_sites(&self) -> u64 {
        self.body_sites.len() as u64
    }

    /// Distinct units the body sites' refusals would pin.
    pub fn body_pins(&self) -> u64 {
        self.body_pins.len() as u64
    }

    /// `m4.rq.contested`, `m4.rq.contested_h`, `m4.rq.contested_refused`,
    /// `m4.rq.contested_side`, `m4.rq.contested_split`,
    /// `m4.rq.contested_unseen`, `m4.rq.contested_view`,
    /// `m4.rq.round.refused_nested`,
    /// `m4.rq.round.refused_roots`, `m4.rq.round.refused_tus`,
    /// `m4.rq.round.unplanned_waived`, `m4.rq.shared_sites`,
    /// `m4.rq.x.body_pins` and `m4.rq.x.body_sites`, sorted by name.
    pub fn counters(&self) -> Vec<Counter> {
        vec![
            Counter { name: "m4.rq.contested".to_owned(), value: self.contested() },
            Counter { name: "m4.rq.contested_h".to_owned(), value: self.contested_h() },
            Counter { name: "m4.rq.contested_refused".to_owned(), value: self.contested_refused() },
            Counter { name: "m4.rq.contested_side".to_owned(), value: self.contested_side() },
            Counter { name: "m4.rq.contested_split".to_owned(), value: self.contested_split() },
            Counter { name: "m4.rq.contested_unseen".to_owned(), value: self.contested_unseen() },
            Counter { name: "m4.rq.contested_view".to_owned(), value: self.contested_view() },
            Counter {
                name: "m4.rq.round.refused_nested".to_owned(),
                value: self.refused_nested.len() as u64,
            },
            Counter {
                name: "m4.rq.round.refused_roots".to_owned(),
                value: self.refused_roots.len() as u64,
            },
            Counter { name: "m4.rq.round.refused_tus".to_owned(), value: self.refused_tus },
            Counter {
                name: "m4.rq.round.unplanned_waived".to_owned(),
                value: self.unplanned_waived,
            },
            Counter { name: "m4.rq.shared_sites".to_owned(), value: self.shared() },
            Counter { name: "m4.rq.x.body_pins".to_owned(), value: self.body_pins() },
            Counter { name: "m4.rq.x.body_sites".to_owned(), value: self.body_sites() },
        ]
    }
}

#[cfg(test)]
mod tests {
    //! [`ContestTally`]'s rules (§11.3 counters) on hand-built sites.

    use slip_model::Digest;

    use super::{
        BodySite, ContestTally, Kind, Marks, RefusedRoot, Side, SiteProposal, contest_kind,
        key_segments, side_bit,
    };

    fn site(lo: u32, proposal: &str, found_breaks_h: bool) -> SiteProposal {
        SiteProposal {
            path: b"/h.h".to_vec(),
            lo,
            hi: lo + 1,
            proposal: proposal.to_owned(),
            declaration: None,
            retained_spelling: None,
            found_breaks_h,
            found: Vec::new(),
            entities: Vec::new(),
            found_refused: false,
            demanded: Vec::new(),
            head: None,
        }
    }

    fn counts(observers: &[&[SiteProposal]]) -> (u64, u64, u64) {
        let mut t = ContestTally::default();
        for o in observers {
            t.add(o);
        }
        (t.shared(), t.contested(), t.contested_h())
    }

    /// One observer with two proposals at one site counts once at it, and is a
    /// contest there as soon as the site is shared, in every observer order; a site
    /// only one observer proposes at is never shared or contested (WP-248 FR4).
    #[test]
    fn rq_tally_one_observer_two_proposals() {
        let two = [site(0, "keep", false), site(0, "spell_m legacy", false)];
        let one = [site(0, "keep", false)];
        assert_eq!(counts(&[&two]), (0, 0, 0));
        assert_eq!(counts(&[&two, &one]), (1, 1, 0));
        assert_eq!(counts(&[&one, &two]), (1, 1, 0));
        let again = [site(0, "keep", false), site(0, "keep", false)];
        assert_eq!(counts(&[&again, &one]), (1, 0, 0));
        // `contested_h` needs some observer's H break at a contested shared site.
        let broken = [site(0, "spell_m legacy", true)];
        assert_eq!(counts(&[&one, &broken]), (1, 1, 1));
        assert_eq!(counts(&[&broken, &one]), (1, 1, 1));
        assert_eq!(counts(&[&broken, &broken]), (1, 0, 0));
    }

    /// A site whose anchor found `found` (entity, π) and whose walk demanded the
    /// found sides, `Out` included (an unrooted name with no hop).
    fn found_site(lo: u32, proposal: &str, found: &[(Option<u8>, Side)]) -> SiteProposal {
        let mut s = site(lo, proposal, false);
        s.found = found.iter().map(|&(e, side)| (e.map(|b| Digest([b; 32])), side)).collect();
        s.demanded = found.iter().map(|&(_, side)| side).collect();
        s.demanded.sort_unstable();
        s.demanded.dedup();
        s
    }

    fn kinds(observers: &[&[SiteProposal]]) -> (u64, u64, u64, u64, u64) {
        let mut t = ContestTally::default();
        for o in observers {
            t.add(o);
        }
        (
            t.contested(),
            t.contested_h(),
            t.contested_side(),
            t.contested_split(),
            t.contested_view(),
        )
    }

    /// Design 195-Ka §3.3 with 253r §3 and 253r2 §4: a contested site is
    /// `contested_h`, else `contested_side` (one entity found on two sides, by its
    /// key), else `contested_split` (the sides the walks demanded, over every
    /// observer, are two), else `contested_view` (the same side, two namespace
    /// paths), in every observer order.
    #[test]
    fn rq_tally_contest_kinds() {
        use Side::{M, Out, S};
        // Two observers' sites, and (contested, contested_h, side, split, view).
        type Case<'a> = (&'a [SiteProposal], &'a [SiteProposal], (u64, u64, u64, u64, u64));
        let cases: [Case<'_>; 8] = [
            // The C-linkage shape: one entity, a declaration on each side.
            (
                &[found_site(0, "spell_s legacy", &[(Some(1), S)])],
                &[found_site(0, "keep", &[(Some(1), M)])],
                (1, 0, 1, 0, 0),
            ),
            // Different overload sets on two sides.
            (
                &[found_site(0, "spell_s legacy", &[(Some(1), S)])],
                &[found_site(0, "keep", &[(Some(2), M)])],
                (1, 0, 0, 1, 0),
            ),
            // Entities without a key are never one entity.
            (
                &[found_site(0, "spell_s legacy", &[(None, S)])],
                &[found_site(0, "keep", &[(None, M)])],
                (1, 0, 0, 1, 0),
            ),
            // `Out` counts as a demanded side for contests (WP-253 FR1 ruling
            // 2): `Out` against `M` is `contested_split`.
            (
                &[found_site(0, "keep", &[(Some(1), Out)])],
                &[found_site(0, "spell_m legacy", &[(Some(2), M)])],
                (1, 0, 0, 1, 0),
            ),
            // Two demanded sides through hops, each observer finding its own
            // entity on `M`: the walk's sides, not the found ones, decide
            // (`p13`'s shape seen through a directive).
            (
                &[SiteProposal {
                    demanded: vec![S, M],
                    ..found_site(0, "spell_m legacy", &[(Some(3), M)])
                }],
                &[found_site(0, "keep", &[(Some(4), M)])],
                (1, 0, 0, 1, 0),
            ),
            // One side, two namespace paths: `contested_view` (253r2 §4; FR1
            // left it in no kind).
            (
                &[found_site(0, "spell_m legacy::a", &[(Some(1), M)])],
                &[found_site(0, "spell_m legacy::b", &[(Some(2), M)])],
                (1, 0, 0, 0, 1),
            ),
            // Two sides but one proposal: no contest.
            (
                &[found_site(0, "keep", &[(Some(1), S)])],
                &[found_site(0, "keep", &[(Some(1), M)])],
                (0, 0, 0, 0, 0),
            ),
            // One observer's own two sides, the other agreeing with it on one.
            (
                &[found_site(0, "split", &[(Some(1), S), (Some(2), M)])],
                &[found_site(0, "keep", &[(Some(2), M)])],
                (1, 0, 0, 1, 0),
            ),
        ];
        for (a, b, want) in cases {
            assert_eq!(kinds(&[a, b]), want, "{a:?} {b:?}");
            assert_eq!(kinds(&[b, a]), want, "{b:?} {a:?}");
        }
        // H first: the same C-linkage contest with an H break is `contested_h` only.
        let mut broken = found_site(0, "keep", &[(Some(1), M)]);
        broken.found_breaks_h = true;
        let other = [found_site(0, "spell_s legacy", &[(Some(1), S)])];
        assert_eq!(kinds(&[&other, &[broken.clone()]]), (1, 1, 0, 0, 0));
        assert_eq!(kinds(&[&[broken.clone()], &other]), (1, 1, 0, 0, 0));
        // Refused before everything (WP-253 item 6): a found declaration in a
        // refused opening makes the contest `contested_refused` only, H break or
        // not, in either order; an uncontested site is never counted.
        let mut refused = found_site(0, "keep", &[(Some(1), S)]);
        refused.found_refused = true;
        let mover = [found_site(0, "spell_m legacy", &[(Some(1), M)])];
        let mut refused_h = refused.clone();
        refused_h.found_breaks_h = true;
        for r in [refused.clone(), refused_h] {
            for order in [[&mover[..], &[r.clone()][..]], [&[r.clone()][..], &mover[..]]] {
                let mut t = ContestTally::default();
                for o in order {
                    t.add(o);
                }
                let got = (
                    t.contested(),
                    t.contested_refused(),
                    t.contested_h(),
                    t.contested_side(),
                    t.contested_split(),
                );
                assert_eq!(got, (1, 1, 0, 0, 0), "{r:?}");
            }
        }
        let mut t = ContestTally::default();
        t.add(&[refused.clone()]);
        t.add(&[found_site(0, "keep", &[(Some(1), S)])]);
        assert_eq!((t.contested(), t.contested_refused()), (0, 0));
    }

    /// `contested_unseen` (design 253r §3) comes after `contested_refused` and
    /// `contested_h` and before `contested_side` and `contested_split`: a contest
    /// where some observer is `unseen` is in it alone, in either order.
    #[test]
    fn rq_tally_contested_unseen_kind() {
        use Side::{M, S};
        let unseen = found_site(0, "unseen", &[(Some(1), S)]);
        // One entity on two sides and two demanded sides: still unseen only.
        let other = found_site(0, "reroot", &[(Some(1), M)]);
        for order in [
            [&[unseen.clone()][..], &[other.clone()][..]],
            [&[other.clone()][..], &[unseen.clone()][..]],
        ] {
            let mut t = ContestTally::default();
            for o in order {
                t.add(o);
            }
            let got =
                (t.contested(), t.contested_unseen(), t.contested_side(), t.contested_split());
            assert_eq!(got, (1, 1, 0, 0), "{order:?}");
        }
        // Refused and H come first.
        let mut refused = unseen.clone();
        refused.found_refused = true;
        let mut t = ContestTally::default();
        t.add(&[refused]);
        t.add(std::slice::from_ref(&other));
        assert_eq!((t.contested_refused(), t.contested_unseen()), (1, 0));
        let mut broken = unseen.clone();
        broken.found_breaks_h = true;
        let mut t = ContestTally::default();
        t.add(&[broken]);
        t.add(std::slice::from_ref(&other));
        assert_eq!((t.contested_h(), t.contested_unseen()), (1, 0));
        // Two observers both unseen agree: no contest.
        let mut t = ContestTally::default();
        t.add(std::slice::from_ref(&unseen));
        t.add(&[unseen]);
        assert_eq!((t.contested(), t.contested_unseen()), (0, 0));
        let c: Vec<String> = t.counters().into_iter().map(|c| c.name).collect();
        assert!(c.iter().any(|n| n == "m4.rq.contested_unseen"), "{c:?}");
    }

    /// Design 253r2 §4 (mutant M13): the six kinds are total and disjoint. For
    /// every combination of marks, entity-on-two-sides and demanded sides, a
    /// contested site has exactly one kind, the first that matches; through the
    /// tally `contested` is the sum of the six counters, and a site that is not
    /// contested is in none.
    #[test]
    fn rq_tally_kinds_are_total() {
        use Side::{M, Out, S};
        let all = [Kind::Refused, Kind::H, Kind::Unseen, Kind::Side, Kind::Split, Kind::View];
        for bits in 0u8..8 {
            let marks =
                Marks { refused: bits & 1 != 0, breaks_h: bits & 2 != 0, unseen: bits & 4 != 0 };
            for two in [false, true] {
                for demanded in 0u8..8 {
                    let k = contest_kind(marks, two, demanded);
                    let want = if marks.refused {
                        Kind::Refused
                    } else if marks.breaks_h {
                        Kind::H
                    } else if marks.unseen {
                        Kind::Unseen
                    } else if two {
                        Kind::Side
                    } else if demanded.count_ones() >= 2 {
                        Kind::Split
                    } else {
                        Kind::View
                    };
                    assert_eq!(k, want, "{marks:?} {two} {demanded:03b}");
                    assert_eq!(all.iter().filter(|&&x| x == k).count(), 1);
                }
            }
        }
        // Through the tally: every shape of two observers, in either order.
        let sides = [M, S, Out];
        let mut shapes = Vec::new();
        for (i, &a) in sides.iter().enumerate() {
            for &b in &sides {
                for same in [false, true] {
                    for flag in 0u8..8 {
                        let mut x = found_site(0, "spell_m legacy::a", &[(Some(1), a)]);
                        let e = if same { 1 } else { 2 };
                        let mut y = found_site(
                            0,
                            if i == 0 { "keep" } else { "spell_m legacy::b" },
                            &[(Some(e), b)],
                        );
                        x.found_refused = flag & 1 != 0;
                        y.found_breaks_h = flag & 2 != 0;
                        if flag & 4 != 0 {
                            y.proposal = "unseen".to_owned();
                        }
                        shapes.push((x, y));
                    }
                }
            }
        }
        // And one side, one view each, the same proposal: never contested.
        shapes
            .push((found_site(0, "keep", &[(Some(1), M)]), found_site(0, "keep", &[(Some(1), S)])));
        for (x, y) in &shapes {
            for order in [[x, y], [y, x]] {
                let mut t = ContestTally::default();
                for o in order {
                    t.add(std::slice::from_ref(o));
                }
                let six = [
                    t.contested_refused(),
                    t.contested_h(),
                    t.contested_unseen(),
                    t.contested_side(),
                    t.contested_split(),
                    t.contested_view(),
                ];
                assert_eq!(six.iter().sum::<u64>(), t.contested(), "{x:?} {y:?}");
                assert!(six.iter().all(|&n| n <= 1), "{x:?} {y:?}");
            }
        }
        // The bits are distinct per side, so `demanded` is a set.
        assert_eq!(side_bit(M) | side_bit(S) | side_bit(Out), 7);
    }

    /// RQ-18 (design 253r §3): the key path of a spell drops inline and unnamed
    /// components, so `legacy::v1` and `legacy::v2` (inline) and
    /// `legacy::(anonymous)` key as `legacy`; named components stay.
    #[test]
    fn rq_contest_key_elides_inline_and_unnamed() {
        let seg = |parts: &[(&str, bool)]| {
            key_segments(parts.iter().map(|&(n, e)| (n.as_bytes().to_vec(), e)).collect())
        };
        let v1 = seg(&[("legacy", false), ("v1", true)]);
        let v2 = seg(&[("legacy", false), ("v2", true)]);
        let anon = seg(&[("legacy", false), ("", true)]);
        let plain = seg(&[("legacy", false)]);
        assert_eq!(v1, plain);
        assert_eq!(v2, plain);
        assert_eq!(anon, plain);
        assert_eq!(
            seg(&[("legacy", false), ("v1", true), ("a", false)]),
            seg(&[("legacy", false), ("a", false)])
        );
        assert_ne!(seg(&[("legacy", false), ("a", false)]), plain);
    }

    /// WP-253 F5: unplanned refusals the census waived are summed over observers
    /// as `m4.rq.round.unplanned_waived`, so a round with any is labelled.
    #[test]
    fn rq_tally_unplanned_waived_label() {
        let mut t = ContestTally::default();
        t.add_waived(1);
        t.add_waived(0);
        t.add_waived(2);
        let c: Vec<(String, u64)> = t.counters().into_iter().map(|c| (c.name, c.value)).collect();
        assert!(c.contains(&("m4.rq.round.unplanned_waived".to_owned(), 3)), "{c:?}");
        assert!(c.windows(2).all(|w| w[0].0 < w[1].0), "sorted: {c:?}");
    }

    /// `m4.rq.round.refused_tus` counts observers whose plan refuses something;
    /// `m4.rq.round.refused_roots` the distinct refused root openings and
    /// `m4.rq.round.refused_nested` the distinct refused nested ones (WP-253 item
    /// 6, coordinator's ruling 3).
    #[test]
    fn rq_tally_round_labels() {
        let root = |path: &[u8], offset: u64| RefusedRoot { path: path.to_vec(), offset };
        let mut t = ContestTally::default();
        t.add_round(true, &[root(b"/s.h", 0), root(b"/t.h", 4)], &[root(b"/s.h", 20)]);
        t.add_round(true, &[root(b"/s.h", 0)], &[root(b"/s.h", 20), root(b"/u.h", 9)]);
        t.add_round(false, &[], &[]);
        let c: Vec<(String, u64)> = t.counters().into_iter().map(|c| (c.name, c.value)).collect();
        assert!(c.contains(&("m4.rq.round.refused_tus".to_owned(), 2)), "{c:?}");
        assert!(c.contains(&("m4.rq.round.refused_roots".to_owned(), 2)), "{c:?}");
        assert!(c.contains(&("m4.rq.round.refused_nested".to_owned(), 2)), "{c:?}");
        assert!(c.windows(2).all(|w| w[0].0 < w[1].0), "sorted: {c:?}");
    }

    /// `m4.rq.x.body_sites` counts distinct body sites over observers, and
    /// `m4.rq.x.body_pins` the union of their pins (design 195-Ka §4).
    #[test]
    fn rq_tally_body_sites_are_distinct() {
        let body = |lo: u32, pins: &[u8]| BodySite {
            path: b"/m.h".to_vec(),
            lo,
            hi: lo + 4,
            pins: pins.iter().map(|&b| Digest([b; 32])).collect(),
        };
        let mut t = ContestTally::default();
        t.add_body(&[body(0, &[1, 2])]);
        t.add_body(&[body(0, &[2, 3]), body(9, &[])]);
        assert_eq!((t.body_sites(), t.body_pins()), (2, 3));
        let c: Vec<(String, u64)> = t.counters().into_iter().map(|c| (c.name, c.value)).collect();
        assert!(c.contains(&("m4.rq.x.body_sites".to_owned(), 2)), "{c:?}");
        assert!(c.contains(&("m4.rq.x.body_pins".to_owned(), 3)), "{c:?}");
        assert!(c.windows(2).all(|w| w[0].0 < w[1].0), "sorted: {c:?}");
    }
}
