//! The row classes and the proposer's outcome P0 (`spec/migrate.md` §11.3;
//! design 195-K §2.3, §2.5; WP-248).
//!
//! **RQ-2.** Every written-reference row is in exactly one class, by the first
//! that matches in the order L, X, O, A, T, D, N; the role match has no default
//! arm, and a row that fits no class is an error that stops the work.
//!
//! **RQ-3.** P0 reads placements (π) and Kiln's `found` only: the found
//! declarations of the row's routes, else the declaration the row records; the
//! qualifier chain's leader; the holder (`enclosing`). It never reads a scope, a
//! directive, a hiding relation or an overload.
//!
//! **RQ-4.** A side is taken from the found declaration, not from its entity.

use std::collections::HashSet;

use slip_kiln::Tokens;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, FriendKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{
    QualLink, REF_DEPENDENT, REF_INEXACT, RefLookup, RefRole, RouteState, WrittenRef, WrittenRefId,
    WrittenRefs,
};
use slip_kiln::kiln::source::{FileId, Span};
use slip_kiln::ranges::{self, Tier};
use slip_model::migrate::MigrateRule;
use slip_model::transform::FileClass;

use super::super::{FileCache, NsCache};
use super::world::{Side, World};

/// A written name's file and byte range.
pub type Site = (FileId, u32, u32);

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

/// What P0 proposes for a row (`spec/migrate.md` §11.3, design §2.5). Computed and
/// counted; K1 writes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Proposal {
    /// `side_found ∈ {Out, side_text}`: the written name stays as it is.
    Keep,
    /// Respell toward the namespace view holding the found declarations: the
    /// side (`M` or `S`) and that namespace (its first `Namespace` declaration,
    /// Kiln's `Ast::enclosing_namespace`), held by every found declaration.
    Spell {
        /// The side of the found declarations.
        side: Side,
        /// The namespace that holds them.
        view: DeclId,
    },
    /// The found declarations are on more than one side: nothing is proposed.
    Split,
    /// The found declarations are on one side, which differs from the written
    /// side, but no one namespace holds them all: the view is undefined, and
    /// nothing is proposed (WP-248 FR3, F2). WP-249 refuses or holds it.
    ViewSplit,
    /// Nothing found (an unresolved or dependent row with no found set, routes
    /// Kiln marks incomplete): nothing is proposed.
    None,
}

impl Proposal {
    /// The lower-case name used in counters.
    pub fn name(self) -> &'static str {
        match self {
            Proposal::Keep => "keep",
            Proposal::Spell { side: Side::M, .. } => "spell_m",
            Proposal::Spell { side: Side::S, .. } => "spell_s",
            Proposal::Spell { side: Side::Out, .. } => "spell_out",
            Proposal::Split => "split",
            Proposal::ViewSplit => "view_split",
            Proposal::None => "none",
        }
    }
}

/// One classified row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Kiln's id of the row.
    pub id: WrittenRefId,
    /// Its class.
    pub class: RowClass,
    /// P0's outcome.
    pub proposal: Proposal,
    /// The file the written name is in (its expansion file for a macro), and
    /// its byte offset there; `None` for a row in no file.
    pub at: Option<(FileId, u32)>,
    /// The whole written name's file range at tier 0 in an owned file, when it
    /// has one (the site a claim would be written at).
    pub site: Option<Site>,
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
}

impl<'u, 'c> Classifier<'u, 'c> {
    /// A classifier for `unit` under `rule`.
    pub(in crate::relocate) fn new(
        unit: &'u Unit<'u>,
        rule: &'c MigrateRule,
    ) -> Classifier<'u, 'c> {
        let ast = unit.ast();
        let spec_adl = spec_adl_entries(&ast.written_refs);
        Classifier { unit, ast, rule, tokens: unit.tokens(), spec_adl }
    }

    /// Every row of the unit, in `WrittenRefId` order, classified and proposed.
    ///
    /// # Errors
    ///
    /// The first row that fits no class (RQ-2), or whose P0 needs a holder it
    /// does not have ([`NoHolder`]).
    pub(in crate::relocate) fn rows(
        &self,
        world: &mut World<'_>,
        file_cache: &mut FileCache<'_>,
        ns_cache: &mut NsCache<'_>,
    ) -> Result<Vec<Row>, RowsError> {
        let wr = &self.ast.written_refs;
        let mut out = Vec::with_capacity(wr.len());
        for (id, r) in wr.iter() {
            let (class, site) =
                self.classify(id, r, file_cache).map_err(RowsError::Unclassified)?;
            let proposal = self
                .propose(id, r, world, ns_cache)
                .map_err(|NoHolder| RowsError::NoHolder { id, at: self.describe(r) })?;
            out.push(Row { id, class, proposal, at: self.at(r), site });
        }
        Ok(out)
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

    /// The first class of §11.3 the row is in, and its claim site (class D and N
    /// rows only).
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
        let whole = Span::new(wr.qualified_lo(id), r.range.hi);
        let site = if r.flags & REF_INEXACT != 0 || whole.lo.is_macro() || whole.hi.is_macro() {
            None
        } else {
            match ranges::file_range_or_why_in(&self.tokens, whole) {
                Ok(fr)
                    if fr.tier == Tier::File && file_cache.class(fr.file) == FileClass::Owned =>
                {
                    Some((fr.file, fr.lo, fr.hi))
                }
                Ok(_) | Err(_) => None,
            }
        };
        let Some(site) = site else { return Ok((RowClass::X, None)) };
        // O, A, T, D, N by Kiln's role and lookup kind; no default arm (RQ-2).
        if matches!(r.role, RefRole::Operator | RefRole::UdSuffix) {
            return Ok((RowClass::O, None));
        }
        if is_adl(wr, id, r, &self.spec_adl) {
            return Ok((RowClass::A, None));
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
        match class {
            RowClass::D | RowClass::N => Ok((class, Some(site))),
            RowClass::L | RowClass::X | RowClass::O | RowClass::A | RowClass::T => {
                Ok((class, None))
            }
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

    /// P0 (`spec/migrate.md` §11.3; design §2.5).
    ///
    /// # Errors
    ///
    /// [`NoHolder`] when the outcome needs `side_text` and the row has no holder.
    fn propose(
        &self,
        id: WrittenRefId,
        r: &WrittenRef,
        world: &mut World<'_>,
        ns_cache: &mut NsCache<'_>,
    ) -> Result<Proposal, NoHolder> {
        let Some(found) = self.found(id, r) else { return Ok(Proposal::None) };
        let sides: Vec<Side> = found.iter().map(|&d| world.side(d)).collect();
        p0(
            &sides,
            || self.side_text(id, r, world, ns_cache),
            found.iter().map(|&d| holding_namespace(self.ast, d)),
        )
    }

    /// `side_text`: `S` when the written name starts at the root's own name or
    /// above it (`::…`, `legacy::…`, `outer::legacy::…`), else π of the
    /// declaration that holds the row; `None` when that is asked of a row with no
    /// holder ([`holder_side`]).
    fn side_text(
        &self,
        id: WrittenRefId,
        r: &WrittenRef,
        world: &mut World<'_>,
        ns_cache: &mut NsCache<'_>,
    ) -> Option<Side> {
        let ast = self.ast;
        let wr = &ast.written_refs;
        let mut leader = id;
        for _ in 0..MAX_CHAIN {
            match wr.get(leader).qualifier.link() {
                QualLink::Entry(q) => leader = q,
                QualLink::Global => return Some(Side::S),
                QualLink::None | QualLink::Specifier => break,
            }
        }
        let lr = wr.get(leader);
        if let Some(d) = lr.found.or(lr.entity)
            && ast.decls.get(d).kind() == DeclKind::Namespace
        {
            let path = ns_cache.path_with_anon(ast, d);
            if self.rule.from.starts_with(&path) {
                return Some(Side::S);
            }
        }
        holder_side(r, |h| world.side(h))
    }
}

/// A row whose P0 needs `side_text` has no holder (`spec/migrate.md` §11.3): the
/// census fails closed (WP-248 FR4, N2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::relocate) struct NoHolder;

/// Why [`Classifier::rows`] stops.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::relocate) enum RowsError {
    /// A row that fits no class (RQ-2).
    Unclassified(Unclassified),
    /// A row whose P0 needs `side_text` has no holder ([`NoHolder`]).
    NoHolder {
        /// Kiln's id of the row.
        id: WrittenRefId,
        /// Where it is, for a person.
        at: String,
    },
}

/// P0's outcome (§11.3) from the π of each found declaration (`sides`),
/// `side_text` (asked only when the outcome depends on it) and the namespace
/// holding each found declaration (`views`). Every input is read as a set: no
/// order of the found declarations changes the answer.
///
/// # Errors
///
/// [`NoHolder`] when `side_text` is asked and has no answer.
fn p0(
    sides: &[Side],
    side_text: impl FnOnce() -> Option<Side>,
    views: impl IntoIterator<Item = Option<DeclId>>,
) -> Result<Proposal, NoHolder> {
    // side_found: the common π of the found declarations, or Split.
    let Some(&side_found) = sides.first() else { return Ok(Proposal::None) };
    if sides.iter().any(|&s| s != side_found) {
        return Ok(Proposal::Split);
    }
    if side_found == Side::Out {
        return Ok(Proposal::Keep);
    }
    if side_text().ok_or(NoHolder)? == side_found {
        return Ok(Proposal::Keep);
    }
    Ok(spell_toward(side_found, views))
}

/// π of the declaration that holds a row (§11.3 `side_text`). Kiln gives every
/// row of a parsed unit a holder (`spec/ast.md` §18.2: `enclosing` is "`None` only
/// when the table was filled without a TU"); a row without one has no
/// `side_text`, and P0 fails closed rather than guess a side (WP-248 FR4, N2).
fn holder_side(r: &WrittenRef, mut side: impl FnMut(DeclId) -> Side) -> Option<Side> {
    r.enclosing.map(&mut side)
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
    wr.specs().filter(|(_, s)| s.how == RefLookup::Adl).map(|(_, s)| s.entry).collect()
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
        || (r.flags & REF_DEPENDENT != 0 && wr.found_at_definition(id).is_some_and(|f| f.adl()))
        || spec_adl.contains(&id)
}

/// True if `d` is bound in a local scope (§11.3 L): a template or function
/// parameter or a label, or a declaration whose semantic context, past linkage and `export` blocks and
/// unscoped enumerations, is neither a namespace nor the translation unit.
fn is_local(ast: &Ast, d: DeclId) -> bool {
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
    r.enclosing.is_some_and(|h| {
        let n = ast.decls.get(h);
        let held_by_class = matches!(
            n.kind(),
            DeclKind::CXXRecord
                | DeclKind::ClassTemplateSpecialization
                | DeclKind::ClassTemplatePartialSpecialization
        ) && r.entity.is_none_or(|e| ast.first(e) != ast.first(h));
        held_by_class
            || matches!(n.kind(), DeclKind::Friend | DeclKind::FriendTemplate)
            || n.misc().friend() != FriendKind::None
    })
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
fn found_decls(wr: &WrittenRefs, id: WrittenRefId, r: &WrittenRef) -> Option<Vec<DeclId>> {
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
    if let Some(set) = wr.found_at_definition(id)
        && !set.decls.is_empty()
    {
        return Some(set.decls.iter().map(|f| f.found).collect());
    }
    r.found.or(r.entity).map(|d| vec![d])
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
        FOUND_ADL, FoundDecl, QualPath, REF_DEPENDENT, ROUTES_COMPLETE, RefLookup, RefQualifier,
        RefRole, Route, RouteKind, SpecRef, WrittenRef, WrittenRefs,
    };
    use slip_kiln::kiln::source::{Loc, Span};

    use super::super::world::Side;
    use super::{
        NoHolder, Proposal, found_decls, holder_side, is_adl, p0, spec_adl_entries, spell_toward,
    };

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
    }

    /// `side_text`'s holder rule: π of the holder; without one, no side. Kiln gives
    /// every row of a parsed unit a holder (§18.2), so only a hand-built row
    /// reaches that arm, and P0 fails closed there whenever it needs `side_text`,
    /// rather than read a silent `Out` (WP-248 FR3 N6; FR4 N2).
    #[test]
    fn rq_holder_side_none_fails_closed() {
        const V: DeclId = DeclId::new(70);
        let mut r = WrittenRef {
            range: Span::new(Loc::INVALID, Loc::INVALID),
            entity: None,
            found: None,
            enclosing: None,
            qualifier: RefQualifier::NONE,
            role: RefRole::Expr,
            flags: 0,
            // Kiln WP-3933 (`would-be-dep`, #1090): none in these rows.
            extra_flags: 0,
            how: RefLookup::Unqualified,
        };
        assert_eq!(holder_side(&r, |_| Side::S), None);
        assert_eq!(holder_side(&r, |_| Side::Out), None);
        // P0 needs `side_text` when the found side is `M` or `S`: it fails.
        for side in [Side::M, Side::S] {
            assert_eq!(p0(&[side], || holder_side(&r, |_| Side::Out), [Some(V)]), Err(NoHolder));
        }
        // It does not when the found side is `Out` or split: no side is guessed.
        assert_eq!(p0(&[Side::Out], || holder_side(&r, |_| Side::S), [None]), Ok(Proposal::Keep));
        assert_eq!(
            p0(&[Side::M, Side::S], || holder_side(&r, |_| Side::S), [Some(V), Some(V)]),
            Ok(Proposal::Split)
        );
        r.enclosing = Some(DEFINED);
        assert_eq!(
            holder_side(&r, |h| if h == DEFINED { Side::M } else { Side::S }),
            Some(Side::M)
        );
        assert_eq!(
            p0(&[Side::S], || holder_side(&r, |_| Side::M), [Some(V)]),
            Ok(Proposal::Spell { side: Side::S, view: V })
        );
    }

    /// P0's outcome (§11.3) reads its found declarations as a set: `Split` for two
    /// sides in either order (`Out` included), `Keep` when the found side is `Out`
    /// or equals `side_text`, and `side_text` is asked only when the outcome
    /// depends on it (WP-248 FR4, the bug class).
    #[test]
    fn rq_p0_found_sides_are_a_set() {
        const V: DeclId = DeclId::new(70);
        let never = || -> Option<Side> { panic!("side_text is not asked") };
        for sides in [
            &[Side::M, Side::S][..],
            &[Side::S, Side::M],
            &[Side::Out, Side::M],
            &[Side::M, Side::Out],
            &[Side::S, Side::Out],
            &[Side::M, Side::M, Side::S],
            &[Side::S, Side::M, Side::M],
            &[Side::Out, Side::Out, Side::S],
        ] {
            assert_eq!(p0(sides, never, [Some(V); 3]), Ok(Proposal::Split), "{sides:?}");
        }
        assert_eq!(p0(&[], never, []), Ok(Proposal::None));
        assert_eq!(p0(&[Side::Out, Side::Out], never, [None, None]), Ok(Proposal::Keep));
        assert_eq!(p0(&[Side::M, Side::M], || Some(Side::M), [Some(V)]), Ok(Proposal::Keep));
        assert_eq!(
            p0(&[Side::M, Side::M], || Some(Side::Out), [Some(V), Some(V)]),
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
}
