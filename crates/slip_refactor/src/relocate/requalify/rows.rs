//! The row classes and the proposer's outcome P0 (`spec/migrate.md` §11.3;
//! design 195-K §2.3, §2.5; WP-248; design 253r §2).
//!
//! **RQ-2.** Every written-reference row is in exactly one class, by the first
//! that matches in the order L, X, O, A, T, D, N; the role match has no default
//! arm, and a row that fits no class is an error that stops the work.
//!
//! **RQ-3** (replaced by design 253r §2.6). P0 reads placements (π); the
//! declarations on Kiln's recorded route of each walked component (the found
//! declaration, a using-shadow, a namespace alias; a using-directive only as
//! Kiln's `using_directive` link, which on today's pin makes the component
//! `unseen`); and the written form of an alias's target. It computes no lookup
//! set, decides for no declaration off the recorded route whether it is visible
//! or hides another, and reads no overload.
//!
//! **RQ-4.** A side is taken from the found declaration, not from its entity.
//!
//! **RQ-14** (design 195-Ka §3.1, amended by 253r §2.6). A written name is one
//! qualifier chain of Kiln's rows (leader to terminal, `qualifier` entry links),
//! and its anchor is the first component, from the leader, whose found
//! declarations are neither all namespaces nor all namespace aliases (an alias
//! is a step, not an anchor). A row before the anchor proposes nothing
//! (`Proposal::Prefix`): a namespace has openings on both sides, so it is never
//! asked for a side. A row after the anchor is found in the anchor's scope and
//! proposes nothing either (`Proposal::Tail`). Only the anchor has a claim site.
//! A chain that forks is unclassified (RQ-2).
//!
//! **RQ-15, RQ-16** (253r §2.2, §2.3). P0 is the outcome of the route walk W
//! ([`walk`]) over every component from the leader through the anchor: `keep`
//! when the walk is alive as written, `reroot` when it is alive with the root's
//! own name respelled, else the direct spelling of the anchor's found view. A
//! route Kiln does not show is `unseen`, never `keep`.

use std::collections::{HashMap, HashSet};

use slip_kiln::Tokens;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, FriendKind};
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
    /// Its class.
    pub class: RowClass,
    /// P0's outcome.
    pub proposal: Proposal,
    /// The file the written name is in (its expansion file for a macro), and
    /// its byte offset there; `None` for a row in no file.
    pub at: Option<(FileId, u32)>,
    /// The claim site, for the anchor of a class D or N written name only
    /// (RQ-14): the anchor's whole written name (its qualifier included), plain
    /// tier-0 text of an owned file.
    pub site: Option<Site>,
    /// On the row that carries its name's outcome: the sides of every `need` of
    /// its walk, `Out` included (design 253r §3, `contested_split`; WP-253 FR1
    /// ruling 2), sorted, each once; empty on every other row.
    pub demanded: Vec<Side>,
}

/// What [`Classifier::rows`] returns.
#[derive(Clone, Debug, Default)]
pub(in crate::relocate) struct RowsOut {
    /// Every row, in `WrittenRefId` order.
    pub(in crate::relocate) rows: Vec<Row>,
    /// Written names (one per terminal row).
    pub(in crate::relocate) names: u64,
    /// Written names with an unqualified component whose using-directive link
    /// lies under the root on a side other than its holder's
    /// (`m4.rq.hold_gap_udir`, design 253r §4).
    pub(in crate::relocate) hold_gap_udir: u64,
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
    /// Each namespace alias's target name: the terminal row of role `ns-alias`
    /// the alias holds (`enclosing`, Kiln §18.3), built once.
    alias_targets: HashMap<DeclId, WrittenRefId>,
}

/// One event of a component's route (design 253r §2.2), hand-buildable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Event {
    /// `need(p)`: alive iff `p` is `Out` or the current view's side.
    Need(Side),
    /// `cur := s`: what an alias denotes, or `Out` for one whose target is
    /// outside the root.
    Enter(Side),
    /// The root namespace: `cur := root_side`, and the walk used the root.
    Root,
    /// Kiln's record does not show the route.
    Unseen,
}

/// The selected routes of one walked component, each its events in order.
pub(super) type Component = Vec<Vec<Event>>;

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
    /// Some `need` failed, or two routes of one component left different views.
    Dead,
    /// Some walked component is unseen.
    Unseen,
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

impl<'u, 'c> Classifier<'u, 'c> {
    /// A classifier for `unit` under `rule`.
    pub(in crate::relocate) fn new(
        unit: &'u Unit<'u>,
        rule: &'c MigrateRule,
    ) -> Classifier<'u, 'c> {
        let ast = unit.ast();
        let spec_adl = spec_adl_entries(&ast.written_refs);
        let alias_targets = alias_targets(ast);
        Classifier { unit, ast, rule, tokens: unit.tokens(), spec_adl, alias_targets }
    }

    /// Every row of the unit, in `WrittenRefId` order, classified and proposed,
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
        // Each row's successors: the rows whose `qualifier` is an entry link to it.
        // A row with two is a fork (§11.3: a written name is one chain).
        let mut succ = vec![0u8; n];
        for (_, r) in wr.iter() {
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
        let mut hold_gap_udir = 0u64;
        let mut cx = WalkCx { world, ns_cache, denotes: HashMap::new() };
        for (terminal, _) in wr.iter() {
            if succ[terminal.index()] != 0 {
                continue;
            }
            names += 1;
            let chain = self.chain_of(terminal)?;
            let (rows, hold_gap) = self.name(&chain, &mut cx, file_cache)?;
            hold_gap_udir += u64::from(hold_gap);
            for row in rows {
                let slot = row.id.index();
                slots[slot] = Some(row);
            }
        }
        let mut out = Vec::with_capacity(n);
        for (id, r) in wr.iter() {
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
        Ok(RowsOut { rows: out, names, hold_gap_udir })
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

    /// The rows of one written name, `chain` from its leader to its terminal
    /// (RQ-14, RQ-15, `spec/migrate.md` §11.3), and whether it has a hold gap
    /// (253r §4).
    fn name(
        &self,
        chain: &[WrittenRefId],
        cx: &mut WalkCx<'_, '_, '_>,
        file_cache: &mut FileCache<'_>,
    ) -> Result<(Vec<Row>, bool), RowsError> {
        let wr = &self.ast.written_refs;
        let mut classes = Vec::with_capacity(chain.len());
        let mut steps = Vec::with_capacity(chain.len());
        for &id in chain {
            let r = wr.get(id);
            classes.push(self.classify(id, r, file_cache).map_err(RowsError::Unclassified)?);
            steps.push(is_step(self.ast, self.found(id, r).as_deref()));
        }
        let terminal = chain[chain.len() - 1];
        let tr = wr.get(terminal);
        let anchor = anchor_of(&steps);
        if anchor.is_none() && !ends_in_namespace_target(tr.role) {
            // No anchor: the name ends in a namespace, a using-directive's or an
            // alias's target, which the fold decides (class D); any other role
            // there stops the work (RQ-2).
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
        let fail = |NoHolder| RowsError::NoHolder { id: chain[last], at: self.describe(or) };
        let start = match wr.get(chain[0]).qualifier.link() {
            QualLink::Global => Start::Global,
            QualLink::None | QualLink::Specifier | QualLink::Entry(_) => {
                Start::Holder(or.enclosing.map(|h| cx.world.side(h)))
            }
        };
        let mut components = Vec::with_capacity(last + 1);
        let mut hold_gap = false;
        for &id in &chain[..=last] {
            let (c, gap) = self.component(id, start, cx).map_err(fail)?;
            hold_gap |= gap;
            components.push(c);
        }
        let (demanded, has_need) = demanded(&components);
        let found_set = anchor.map(|a| {
            let found = self.found(chain[a], wr.get(chain[a])).unwrap_or_default();
            AnchorFound {
                sides: found
                    .iter()
                    .map(|&d| (!is_step_decl(self.ast, d)).then(|| cx.world.side(d)))
                    .collect(),
                views: found.iter().map(|&d| holding_namespace(self.ast, d)).collect(),
            }
        });
        let proposal = if anchor.is_none() && !has_need {
            Proposal::Prefix
        } else {
            let ast = self.ast;
            let from = &self.rule.from;
            let ns_cache = &mut *cx.ns_cache;
            p0(&components, start, found_set.as_ref(), |v| {
                ns_cache.path_with_anon(ast, v).starts_with(from)
            })
            .map_err(fail)?
        };
        let uneditable = classes[..=last].iter().any(|&(c, _)| c == RowClass::X)
            || self.editable(terminal, tr, file_cache).is_none();
        let class = name_class(classes[last].0, uneditable, self.is_d_terminal(tr));
        let site = match (proposal, class) {
            (Proposal::Prefix, _)
            | (_, RowClass::L | RowClass::X | RowClass::O | RowClass::A | RowClass::T) => None,
            (_, RowClass::D | RowClass::N) => classes[last].1,
        };
        let rows = chain
            .iter()
            .zip(&classes)
            .enumerate()
            .map(|(i, (&id, &(row_class, _)))| {
                let at = self.at(wr.get(id));
                let other = |proposal| Row {
                    id,
                    class: row_class,
                    proposal,
                    at,
                    site: None,
                    demanded: Vec::new(),
                };
                match i.cmp(&last) {
                    std::cmp::Ordering::Less => other(Proposal::Prefix),
                    std::cmp::Ordering::Equal if proposal == Proposal::Prefix => {
                        other(Proposal::Prefix)
                    }
                    std::cmp::Ordering::Equal => {
                        Row { id, class, proposal, at, site, demanded: demanded.clone() }
                    }
                    std::cmp::Ordering::Greater => other(Proposal::Tail),
                }
            })
            .collect();
        Ok((rows, hold_gap))
    }

    /// The selected routes of one walked component as events (design 253r §2.2,
    /// §7 FR1 item 2), and whether it is a hold gap (§4). On today's pin a route
    /// is read from the found declarations alone (Kiln records no route steps for
    /// a qualified lookup); a component Kiln says it found through a
    /// using-directive (`using_directive`, Kiln §18.7.3) is unseen when its
    /// lookup is qualified or global, and, when it is unqualified, when the
    /// directive lies under the root on a side other than the holder's (a hold
    /// gap). The implicit directive of an unnamed namespace is not a link.
    ///
    /// # Errors
    ///
    /// [`NoHolder`] when the unqualified rule needs the holder's side and the row
    /// has none.
    fn component(
        &self,
        id: WrittenRefId,
        start: Start,
        cx: &mut WalkCx<'_, '_, '_>,
    ) -> Result<(Component, bool), NoHolder> {
        let ast = self.ast;
        let wr = &ast.written_refs;
        let r = wr.get(id);
        if wr.route_state(id) == RouteState::Incomplete {
            return Ok((vec![vec![Event::Unseen]], false));
        }
        if let Some(d) = wr.using_directive(id)
            && !is_unnamed_namespace_directive(ast, d)
        {
            let qualified = !matches!(r.qualifier.link(), QualLink::None);
            if let Some(gap) = directive_link(qualified, cx.world.side(d), start)? {
                return Ok((vec![vec![Event::Unseen]], gap));
            }
        }
        let found = self.found(id, r).unwrap_or_default();
        let mut routes = Vec::with_capacity(found.len());
        for f in found {
            let route = match ast.decls.get(f).kind() {
                DeclKind::Namespace => {
                    if cx.ns_cache.path_with_anon(ast, f) == self.rule.from {
                        vec![Event::Root]
                    } else {
                        Vec::new()
                    }
                }
                DeclKind::NamespaceAlias => {
                    let need = Event::Need(cx.world.side(f));
                    match self.alias_enters(f, cx) {
                        Some(side) => vec![need, Event::Enter(side)],
                        None => vec![need, Event::Unseen],
                    }
                }
                _ => vec![Event::Need(cx.world.side(f))],
            };
            routes.push(route);
        }
        Ok((routes, false))
    }

    /// The view a walk enters through namespace alias `f` (design 253r §2.2):
    /// `Out` when its target is outside the root, else [`Self::denotes`];
    /// `None` when that is unseen.
    fn alias_enters(&self, f: DeclId, cx: &mut WalkCx<'_, '_, '_>) -> Option<Side> {
        let ast = self.ast;
        let target = ast.using_target(f).map(|t| ast.resolve_alias(t))?;
        if ast.decls.get(target).kind() != DeclKind::Namespace {
            return None;
        }
        if !cx.ns_cache.path_with_anon(ast, target).starts_with(&self.rule.from) {
            return Some(Side::Out);
        }
        self.denotes(f, cx)
    }

    /// `denotes(d)` for a namespace alias `d` whose target is under the root
    /// (design 253r §2.1): the side on which the walk of `d`'s own target name
    /// ends, as written (`S` when it passes through the root's name, else the
    /// side the walk reaches; for a relative target, π(`d`)). `None` (unseen)
    /// for a target with no rows, a cycle, a target walk that is unseen, or one
    /// that is dead and does not pass through the root's name. Memoised.
    fn denotes(&self, d: DeclId, cx: &mut WalkCx<'_, '_, '_>) -> Option<Side> {
        if let Some(&memo) = cx.denotes.get(&d) {
            return memo;
        }
        // A cycle reads the mark as unseen.
        cx.denotes.insert(d, None);
        let answer = self.denotes_walk(d, cx);
        cx.denotes.insert(d, answer);
        answer
    }

    fn denotes_walk(&self, d: DeclId, cx: &mut WalkCx<'_, '_, '_>) -> Option<Side> {
        let wr = &self.ast.written_refs;
        let &terminal = self.alias_targets.get(&d)?;
        let chain = self.chain_of(terminal).ok()?;
        let start = match wr.get(chain[0]).qualifier.link() {
            QualLink::Global => Start::Global,
            QualLink::None | QualLink::Specifier | QualLink::Entry(_) => {
                Start::Holder(Some(cx.world.side(d)))
            }
        };
        let mut components = Vec::with_capacity(chain.len());
        for &id in &chain {
            components.push(self.component(id, start, cx).ok()?.0);
        }
        match walk(&components, start, Side::S) {
            Ok(Walk::Unseen) | Err(NoHolder) => None,
            // As written: a target through the root's own name stands on `S`
            // (until WP-245 gives the fold's decision), whatever its later hops.
            Ok(_) if components.iter().flatten().flatten().any(|&e| e == Event::Root) => {
                Some(Side::S)
            }
            Ok(Walk::Alive { cur, .. }) => cur,
            Ok(Walk::Dead) => None,
        }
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
    /// text of an owned file with an exact range, or `None` (§11.3 X).
    fn editable(
        &self,
        id: WrittenRefId,
        r: &WrittenRef,
        file_cache: &mut FileCache<'_>,
    ) -> Option<Site> {
        let whole = Span::new(self.ast.written_refs.qualified_lo(id), r.range.hi);
        if r.flags & REF_INEXACT != 0 || whole.lo.is_macro() || whole.hi.is_macro() {
            return None;
        }
        match ranges::file_range_or_why_in(&self.tokens, whole) {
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
        // O, A, T, D, N by Kiln's role and lookup kind; no default arm (RQ-2).
        if matches!(r.role, RefRole::Operator | RefRole::UdSuffix) {
            return Ok((RowClass::O, Some(site)));
        }
        if is_adl(wr, id, r, &self.spec_adl) {
            return Ok((RowClass::A, Some(site)));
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
        Ok((class, Some(site)))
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

    /// Whether a written name is rooted by its spelling (§11.3, the macro-body
    /// pins of 195-Ka §4): its leader is `::`, or names a namespace whose path is
    /// a prefix of `--from` (`::…`, `legacy::…`, `outer::legacy::…`).
    pub(in crate::relocate) fn rooted(&self, id: WrittenRefId, ns_cache: &mut NsCache<'_>) -> bool {
        let ast = self.ast;
        let wr = &ast.written_refs;
        let mut leader = id;
        for _ in 0..MAX_CHAIN {
            match wr.get(leader).qualifier.link() {
                QualLink::Entry(q) => leader = q,
                QualLink::Global => return true,
                QualLink::None | QualLink::Specifier => break,
            }
        }
        let lr = wr.get(leader);
        if let Some(d) = lr.found.or(lr.entity)
            && ast.decls.get(d).kind() == DeclKind::Namespace
        {
            let path = ns_cache.path_with_anon(ast, d);
            return self.rule.from.starts_with(&path);
        }
        false
    }
}

/// The mutable state of one unit's walks: π, namespace paths, and the memo of
/// `denotes`.
struct WalkCx<'w, 'u, 'n> {
    world: &'w mut World<'u>,
    ns_cache: &'w mut NsCache<'n>,
    /// `denotes` of each alias asked; `None` is unseen (also the mark of a walk in
    /// progress, so a cycle is unseen).
    denotes: HashMap<DeclId, Option<Side>>,
}

/// Each namespace alias's target name (design 253r §2.1): the terminal row of
/// role `ns-alias` held by the alias (`enclosing == d`, Kiln §18.3).
fn alias_targets(ast: &Ast) -> HashMap<DeclId, WrittenRefId> {
    let wr = &ast.written_refs;
    let mut out = HashMap::new();
    for (id, r) in wr.iter() {
        if r.role == RefRole::NamespaceAlias
            && let Some(h) = r.enclosing
            && ast.decls.get(h).kind() == DeclKind::NamespaceAlias
        {
            out.insert(h, id);
        }
    }
    out
}

/// Whether using-directive `d` is the implicit directive of an unnamed
/// namespace (Kiln marks it `IMPLICIT`; its nominee is unnamed): not a link the
/// walk reads (design 253r §2.1, `Udir` of an unnamed namespace is transparent).
fn is_unnamed_namespace_directive(ast: &Ast, d: DeclId) -> bool {
    ast.decls.get(d).has(DeclFlags::IMPLICIT)
        && ast.using_target(d).is_some_and(|n| ast.is_anonymous_namespace(n))
}

/// Whether a component is a step, not an anchor (RQ-14 as amended by 253r
/// §2.1): its found declarations are all namespaces, or all namespace aliases.
/// Nothing found is not a step.
fn is_step(ast: &Ast, found: Option<&[DeclId]>) -> bool {
    let kind = |d: DeclId| ast.decls.get(d).kind();
    found.is_some_and(|set| {
        !set.is_empty()
            && (set.iter().all(|&d| kind(d) == DeclKind::Namespace)
                || set.iter().all(|&d| kind(d) == DeclKind::NamespaceAlias))
    })
}

/// Whether a found declaration is a namespace or a namespace alias: it has no
/// side at an anchor (RQ-14).
fn is_step_decl(ast: &Ast, d: DeclId) -> bool {
    matches!(ast.decls.get(d).kind(), DeclKind::Namespace | DeclKind::NamespaceAlias)
}

/// Whether a written name with no anchor may end in a row of `role` (RQ-14): a
/// using-directive's or a namespace alias's target, a namespace the fold
/// decides (class D). Any other role is unclassified (RQ-2). No parsed name
/// reaches the other arm (WP-253 probes: qualified operators, literal operators,
/// constructors, destructors, conversions, `template` and concept names,
/// `decltype` qualifiers, friend and using declarations, `using enum`), so it is
/// pinned here.
fn ends_in_namespace_target(role: RefRole) -> bool {
    matches!(role, RefRole::UsingDirective | RefRole::NamespaceAlias)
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

/// Whether a component Kiln found through a written using-directive placed on
/// `link` is unseen on today's pin (design 253r §7 FR1 item 2), and if so
/// whether it is a hold gap (§4): `Some(false)` when its lookup is `qualified`
/// (in a namespace, or global: Kiln records no route steps there); for an
/// unqualified lookup, `Some(true)` when the directive is under the root
/// (`link` not `Out`) on a side other than the holder's (`start`), else `None`
/// (the walk goes on from the found declarations). Reads one record and
/// assumes nothing about the length of the directive path.
///
/// # Errors
///
/// [`NoHolder`] when an unqualified lookup's directive is under the root and the
/// row has no holder.
pub(super) fn directive_link(
    qualified: bool,
    link: Side,
    start: Start,
) -> Result<Option<bool>, NoHolder> {
    if qualified {
        return Ok(Some(false));
    }
    if link == Side::Out {
        return Ok(None);
    }
    let holder = match start {
        Start::Holder(h) => h.ok_or(NoHolder)?,
        Start::Global => Side::Out,
    };
    Ok((link != holder).then_some(true))
}

/// The sides a walk's `need`s demand, `Out` included (design 253r §3, WP-253
/// FR1 ruling 2), sorted, each once; and whether the walk has a `need` or an
/// `unseen` (253r §2.3: a name with no anchor has an outcome only then).
fn demanded(components: &[Component]) -> (Vec<Side>, bool) {
    let events = || components.iter().flatten().flatten();
    let mut sides: Vec<Side> = events()
        .filter_map(|e| match e {
            Event::Need(p) => Some(*p),
            Event::Enter(_) | Event::Root | Event::Unseen => None,
        })
        .collect();
    sides.sort_unstable();
    sides.dedup();
    (sides, events().any(|e| matches!(e, Event::Need(_) | Event::Unseen)))
}

/// The walk W (design 253r §2.2) over the components of a written name, leader
/// through anchor: `cur` starts at `start`; each component's selected routes
/// must each hold, and all must leave the same view (`cur` is restored between
/// routes); `need(p)` is alive iff `p` is `Out` or `cur`; the root's own name
/// sets `cur` to `root_side`. Any `Unseen` event, anywhere, makes the walk
/// unseen. A pure function of hand-buildable events.
///
/// # Errors
///
/// [`NoHolder`] when a `need` of `S` or `M` reads the holder's side and there
/// is none.
pub(super) fn walk(
    components: &[Component],
    start: Start,
    root_side: Side,
) -> Result<Walk, NoHolder> {
    if components.iter().flatten().flatten().any(|&e| e == Event::Unseen) {
        return Ok(Walk::Unseen);
    }
    let mut cur = match start {
        Start::Global => Some(Side::Out),
        Start::Holder(h) => h,
    };
    let mut used_root = false;
    for component in components {
        let mut after: Option<Option<Side>> = None;
        for route in component {
            let mut c = cur;
            for &event in route {
                match event {
                    Event::Need(Side::Out) => {}
                    Event::Need(p) => {
                        if c.ok_or(NoHolder)? != p {
                            return Ok(Walk::Dead);
                        }
                    }
                    Event::Enter(side) => c = Some(side),
                    Event::Root => {
                        c = Some(root_side);
                        used_root = true;
                    }
                    Event::Unseen => return Ok(Walk::Unseen),
                }
            }
            match after {
                None => after = Some(c),
                Some(a) if a != c => return Ok(Walk::Dead),
                Some(_) => {}
            }
        }
        if let Some(a) = after {
            cur = a;
        }
    }
    Ok(Walk::Alive { used_root, cur })
}

/// P0 (design 253r §2.3) from the walk of a written name and its anchor's
/// found declarations (`None` for a name with no anchor), in the table's order:
/// `Unseen` when some walked component is; `None` when the anchor found nothing
/// or found a namespace or alias among other declarations; `Keep` when
/// `W(name, S)` is alive; `Reroot` when `W(name, M)` is alive through the root's
/// name; else the direct spelling of the anchor's found declarations (one side
/// `s` and one view `V`, `V` not under the root (`under_root`) when `s` is
/// `Out`), `Split` when they are on two sides, `ViewSplit` or `None` as
/// [`spell_toward`] says. Every input is read as a set: no order of the found
/// declarations changes the answer.
///
/// # Errors
///
/// [`NoHolder`] when the walk needs the holder's side and there is none.
pub(super) fn p0(
    components: &[Component],
    start: Start,
    anchor: Option<&AnchorFound>,
    mut under_root: impl FnMut(DeclId) -> bool,
) -> Result<Proposal, NoHolder> {
    if walk(components, start, Side::S)? == Walk::Unseen {
        return Ok(Proposal::Unseen);
    }
    if let Some(a) = anchor
        && (a.sides.is_empty() || a.sides.iter().any(Option::is_none))
    {
        // Nothing found, or a namespace among the found declarations: it has no
        // side, so nothing is proposed (whatever else was found, in any order).
        return Ok(Proposal::None);
    }
    if let Walk::Alive { .. } = walk(components, start, Side::S)? {
        return Ok(Proposal::Keep);
    }
    if let Walk::Alive { used_root: true, .. } = walk(components, start, Side::M)? {
        return Ok(Proposal::Reroot);
    }
    let Some(a) = anchor else { return Ok(Proposal::None) };
    let Some(&Some(side)) = a.sides.first() else { return Ok(Proposal::None) };
    if a.sides.iter().any(|&s| s != Some(side)) {
        return Ok(Proposal::Split);
    }
    match spell_toward(side, a.views.iter().copied()) {
        Proposal::Spell { side: Side::Out, view } if under_root(view) => Ok(Proposal::None),
        p => Ok(p),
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
    wr.specs().filter(|(_, s)| s.how == RefLookup::Adl).map(|(_, s)| s.entry).collect()
}

/// Class A's sources (§11.3): the row was found by argument-dependent lookup;
/// it is dependent and its definition's found set allows it (Kiln §18.12.2);
/// or a specialisation's row of it was found so (`spec_adl`, from
/// [`spec_adl_entries`]). By Kiln §18.12.4 ("`r.how == Adl` implies `S` has
/// `ADL`") the last source adds nothing to the second for an entry with a
/// definition set; it is kept as the record Kiln gives, and pinned on hand-built
/// rows. Keyed substitution rows (`SubstRef`, §18.14) are never recorded in a
/// Slip parse: Slip does not turn `written_ref_keys` on and refuses
/// `-fkiln-written-ref-keys` (`slip_kiln::check`).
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
        FOUND_ADL, FoundDecl, REF_DEPENDENT, ROUTES_COMPLETE, RefLookup, RefQualifier, RefRole,
        Route, RouteKind, SpecRef, WrittenRef, WrittenRefs,
    };
    use slip_kiln::kiln::source::{Loc, Span};

    use super::super::world::Side;
    use super::RowClass;
    use super::{
        AnchorFound, Component, Event, NoHolder, Proposal, Start, Walk, anchor_of, directive_link,
        ends_in_namespace_target, found_decls, is_adl, name_class, p0, spec_adl_entries,
        spell_toward, walk,
    };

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
                    kind: RouteKind::Ordinary { scope: ENTITY, udir: None },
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
    /// or a namespace alias's target; any other role there is unclassified
    /// (RQ-2), never a default. Mutant W9: the check removed.
    #[test]
    fn rq_name_no_anchor_roles() {
        assert!(ends_in_namespace_target(RefRole::UsingDirective));
        assert!(ends_in_namespace_target(RefRole::NamespaceAlias));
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
            assert!(!ends_in_namespace_target(role), "{role:?}");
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
        use Event::{Enter, Need, Root, Unseen};
        use Side::{M, Out, S};
        let h = |s| Start::Holder(Some(s));
        let root = || vec![vec![Root]];
        let need = |s| vec![vec![Need(s)]];
        let hop = |at, then| vec![vec![Need(at), Enter(then)]];
        // §2.3 row 1: some component unseen, whatever else holds.
        assert_eq!(p0e(&[root(), vec![vec![Unseen]], need(S)], h(S)), Proposal::Unseen);
        assert_eq!(p0e(&[vec![vec![Unseen]], need(Out)], h(Out)), Proposal::Unseen);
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
                walk(&[vec![vec![Need(Out)]]], start, S),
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
                walk(&[vec![vec![Root]], vec![vec![Need(Out)]]], Start::Global, rs),
                Ok(Walk::Alive { used_root: true, .. })
            ));
        }
    }

    /// Each selected route of a component must hold, and all must leave the same
    /// view (`cur` restored between routes); otherwise the walk is dead.
    #[test]
    fn rq_walk_two_routes_must_agree() {
        use Event::{Enter, Need, Root};
        use Side::{M, Out, S};
        let h = Start::Holder(Some(S));
        // Two routes, the second dead.
        assert_eq!(walk(&[vec![vec![Need(S)], vec![Need(M)]]], h, S), Ok(Walk::Dead));
        // Two routes alive, leaving two views.
        assert_eq!(
            walk(&[vec![vec![Need(S), Enter(M)], vec![Need(S), Enter(S)]]], h, S),
            Ok(Walk::Dead)
        );
        // `cur` is restored between routes: the first route's `Enter(M)` does not
        // decide the second's `need`.
        assert_eq!(
            walk(&[vec![vec![Need(S), Enter(M)], vec![Need(S), Enter(M)]]], h, S),
            Ok(Walk::Alive { used_root: false, cur: Some(M) })
        );
        // Alive and agreeing.
        assert_eq!(
            walk(&[vec![vec![Need(S)], vec![Need(Out)]], vec![vec![Need(S)]]], h, S),
            Ok(Walk::Alive { used_root: false, cur: Some(S) })
        );
        // The root sets the view for what follows; an `Enter` then resets it.
        assert_eq!(
            walk(&[vec![vec![Root]], vec![vec![Need(M), Enter(S)]], vec![vec![Need(S)]]], h, M),
            Ok(Walk::Alive { used_root: true, cur: Some(S) })
        );
        assert_eq!(
            walk(&[vec![vec![Root]], vec![vec![Need(M), Enter(S)]], vec![vec![Need(M)]]], h, M),
            Ok(Walk::Dead)
        );
    }
    /// Design 253r §6, §7 FR1 item 2 (hand-built world, §4: no fold basis makes
    /// one today): an unqualified row whose using-directive link is under the
    /// root on the other side from its holder is `unseen` and a hold gap; on
    /// the holder's side, or outside the root, the walk goes on; a qualified or
    /// global lookup through a directive is `unseen` whatever the sides; with no
    /// holder the rule fails closed.
    #[test]
    fn rq_unqualified_udir_other_side_is_unseen() {
        use Side::{M, Out, S};
        let h = |s| Start::Holder(Some(s));
        assert_eq!(directive_link(false, S, h(M)), Ok(Some(true)));
        assert_eq!(directive_link(false, M, h(S)), Ok(Some(true)));
        assert_eq!(directive_link(false, M, h(Out)), Ok(Some(true)));
        assert_eq!(directive_link(false, S, h(S)), Ok(None));
        assert_eq!(directive_link(false, M, h(M)), Ok(None));
        assert_eq!(directive_link(false, Out, h(M)), Ok(None));
        assert_eq!(directive_link(false, Out, Start::Holder(None)), Ok(None));
        assert_eq!(directive_link(false, S, Start::Holder(None)), Err(NoHolder));
        for link in [M, S, Out] {
            assert_eq!(directive_link(true, link, h(link)), Ok(Some(false)));
            assert_eq!(directive_link(true, link, Start::Global), Ok(Some(false)));
        }
        // The unseen component makes the name `unseen`, never `keep`, though the
        // found declaration is on the holder's side.
        let (c, a) = anchor(&[Some(M)], &[Some(DeclId::new(7))]);
        assert_eq!(
            p0(&[vec![vec![Event::Unseen]]], h(M), Some(&a), |_| false),
            Ok(Proposal::Unseen)
        );
        assert_eq!(p0(&[c], h(M), Some(&a), |_| false), Ok(Proposal::Keep));
    }
}
