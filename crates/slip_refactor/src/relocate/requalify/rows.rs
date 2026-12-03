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
//!
//! **RQ-14** (design 195-Ka §3.1, WP-253). P0 is evaluated once per written
//! name, at its anchor: a written name is one qualifier chain of Kiln's rows
//! (leader to terminal, `qualifier` entry links), and its anchor is the first
//! component, from the leader, whose found declaration is not a namespace (an
//! alias is an anchor). A row before the anchor names a namespace and proposes
//! nothing (`Proposal::Prefix`): a namespace has openings on both sides, so it
//! is never asked for a side. A row after the anchor is found in the anchor's
//! scope and proposes nothing either (`Proposal::Tail`). Only the anchor has a
//! claim site. A chain that forks is unclassified (RQ-2).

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

    /// Every row of the unit, in `WrittenRefId` order, classified and proposed,
    /// and the number of written names (RQ-14).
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
    ) -> Result<(Vec<Row>, u64), RowsError> {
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
        let mut chain = Vec::new();
        for (terminal, r) in wr.iter() {
            if succ[terminal.index()] != 0 {
                continue;
            }
            names += 1;
            chain.clear();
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
                    at: self.describe(r),
                    why: "the qualifier chain has no leader",
                });
            }
            chain.reverse();
            for row in self.name(&chain, world, file_cache, ns_cache)? {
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
        Ok((out, names))
    }

    /// The rows of one written name, `chain` from its leader to its terminal
    /// (RQ-14, `spec/migrate.md` §11.3).
    fn name(
        &self,
        chain: &[WrittenRefId],
        world: &mut World<'_>,
        file_cache: &mut FileCache<'_>,
        ns_cache: &mut NsCache<'_>,
    ) -> Result<Vec<Row>, RowsError> {
        let wr = &self.ast.written_refs;
        let mut classes = Vec::with_capacity(chain.len());
        let mut namespaces = Vec::with_capacity(chain.len());
        for &id in chain {
            let r = wr.get(id);
            classes.push(self.classify(id, r, file_cache).map_err(RowsError::Unclassified)?);
            namespaces.push(names_namespace(self.ast, self.found(id, r).as_deref()));
        }
        let terminal = chain[chain.len() - 1];
        let tr = wr.get(terminal);
        let Some(a) = anchor_of(&namespaces) else {
            // No anchor: the name ends in a namespace, a using-directive's or an
            // alias's target, which the fold decides (class D); any other role
            // there stops the work (RQ-2).
            if !ends_in_namespace_target(tr.role) {
                return Err(RowsError::Unclassified(Unclassified {
                    id: terminal,
                    role: tr.role,
                    at: self.describe(tr),
                }));
            }
            return Ok(chain
                .iter()
                .zip(&classes)
                .map(|(&id, &(class, _))| Row {
                    id,
                    class,
                    proposal: Proposal::Prefix,
                    at: self.at(wr.get(id)),
                    site: None,
                })
                .collect());
        };
        let anchor = chain[a];
        let ar = wr.get(anchor);
        let uneditable = classes[..=a].iter().any(|&(c, _)| c == RowClass::X)
            || self.editable(terminal, tr, file_cache).is_none();
        let class = name_class(classes[a].0, uneditable, self.is_d_terminal(tr));
        let proposal = self
            .propose(anchor, ar, world, ns_cache)
            .map_err(|NoHolder| RowsError::NoHolder { id: anchor, at: self.describe(ar) })?;
        let site = match class {
            RowClass::D | RowClass::N => classes[a].1,
            RowClass::L | RowClass::X | RowClass::O | RowClass::A | RowClass::T => None,
        };
        Ok(chain
            .iter()
            .zip(&classes)
            .enumerate()
            .map(|(i, (&id, &(row_class, _)))| {
                let at = self.at(wr.get(id));
                match i.cmp(&a) {
                    std::cmp::Ordering::Less => {
                        Row { id, class: row_class, proposal: Proposal::Prefix, at, site: None }
                    }
                    std::cmp::Ordering::Equal => Row { id, class, proposal, at, site },
                    std::cmp::Ordering::Greater => {
                        Row { id, class: row_class, proposal: Proposal::Tail, at, site: None }
                    }
                }
            })
            .collect())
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

    /// P0 of a written name, at its anchor (`spec/migrate.md` §11.3, RQ-14;
    /// design §2.5). A found declaration that is a namespace has no side
    /// (`None`): the anchor rule never asks one.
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
        let sides: Vec<Option<Side>> = found
            .iter()
            .map(|&d| (self.ast.decls.get(d).kind() != DeclKind::Namespace).then(|| world.side(d)))
            .collect();
        p0(
            &sides,
            || self.side_text(id, r, world, ns_cache),
            found.iter().map(|&d| holding_namespace(self.ast, d)),
        )
    }

    /// Whether a written name is rooted by its spelling (§11.3 `side_text`): its
    /// leader is `::`, or names a namespace whose path is a prefix of `--from`
    /// (`::…`, `legacy::…`, `outer::legacy::…`).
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

    /// `side_text`: `S` when the written name is rooted ([`Self::rooted`]), else
    /// π of the declaration that holds the row; `None` when that is asked of a
    /// row with no holder ([`holder_side`]).
    fn side_text(
        &self,
        id: WrittenRefId,
        r: &WrittenRef,
        world: &mut World<'_>,
        ns_cache: &mut NsCache<'_>,
    ) -> Option<Side> {
        if self.rooted(id, ns_cache) {
            return Some(Side::S);
        }
        holder_side(r, |h| world.side(h))
    }
}

/// Whether a component's found declarations name a namespace (RQ-14): every
/// one of them is a `Namespace` declaration. A namespace alias is not (it is a
/// declaration with a placement: an anchor); nothing found is not.
fn names_namespace(ast: &Ast, found: Option<&[DeclId]>) -> bool {
    found.is_some_and(|set| {
        !set.is_empty() && set.iter().all(|&d| ast.decls.get(d).kind() == DeclKind::Namespace)
    })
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
/// does not name a namespace (`namespaces[i]`); `None` when every one does.
fn anchor_of(namespaces: &[bool]) -> Option<usize> {
    namespaces.iter().position(|&ns| !ns)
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

/// P0's outcome (§11.3) from the π of each found declaration (`sides`; `None`
/// for a namespace, which has no side: RQ-14), `side_text` (asked only when the
/// outcome depends on it) and the namespace holding each found declaration
/// (`views`). Every input is read as a set: no order of the found declarations
/// changes the answer.
///
/// # Errors
///
/// [`NoHolder`] when `side_text` is asked and has no answer.
fn p0(
    sides: &[Option<Side>],
    side_text: impl FnOnce() -> Option<Side>,
    views: impl IntoIterator<Item = Option<DeclId>>,
) -> Result<Proposal, NoHolder> {
    // A namespace among the found declarations: no side is read from it, so
    // nothing is proposed (whatever else was found, in any order).
    if sides.iter().any(Option::is_none) {
        return Ok(Proposal::None);
    }
    // side_found: the common π of the found declarations, or Split.
    let Some(&Some(side_found)) = sides.first() else { return Ok(Proposal::None) };
    if sides.iter().any(|&s| s != Some(side_found)) {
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
        NoHolder, Proposal, anchor_of, ends_in_namespace_target, found_decls, holder_side, is_adl,
        name_class, p0, spec_adl_entries, spell_toward,
    };

    /// [`p0`] over found declarations that are not namespaces.
    fn p0s(
        sides: &[Side],
        side_text: impl FnOnce() -> Option<Side>,
        views: impl IntoIterator<Item = Option<DeclId>>,
    ) -> Result<Proposal, NoHolder> {
        let sides: Vec<Option<Side>> = sides.iter().map(|&s| Some(s)).collect();
        p0(&sides, side_text, views)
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
            how: RefLookup::Unqualified,
        };
        assert_eq!(holder_side(&r, |_| Side::S), None);
        assert_eq!(holder_side(&r, |_| Side::Out), None);
        // P0 needs `side_text` when the found side is `M` or `S`: it fails.
        for side in [Side::M, Side::S] {
            assert_eq!(p0s(&[side], || holder_side(&r, |_| Side::Out), [Some(V)]), Err(NoHolder));
        }
        // It does not when the found side is `Out` or split: no side is guessed.
        assert_eq!(p0s(&[Side::Out], || holder_side(&r, |_| Side::S), [None]), Ok(Proposal::Keep));
        assert_eq!(
            p0s(&[Side::M, Side::S], || holder_side(&r, |_| Side::S), [Some(V), Some(V)]),
            Ok(Proposal::Split)
        );
        r.enclosing = Some(DEFINED);
        assert_eq!(
            holder_side(&r, |h| if h == DEFINED { Side::M } else { Side::S }),
            Some(Side::M)
        );
        assert_eq!(
            p0s(&[Side::S], || holder_side(&r, |_| Side::M), [Some(V)]),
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
            assert_eq!(p0s(sides, never, [Some(V); 3]), Ok(Proposal::Split), "{sides:?}");
        }
        assert_eq!(p0s(&[], never, []), Ok(Proposal::None));
        assert_eq!(p0s(&[Side::Out, Side::Out], never, [None, None]), Ok(Proposal::Keep));
        assert_eq!(p0s(&[Side::M, Side::M], || Some(Side::M), [Some(V)]), Ok(Proposal::Keep));
        assert_eq!(
            p0s(&[Side::M, Side::M], || Some(Side::Out), [Some(V), Some(V)]),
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
    /// proposes nothing at it, whatever the other sides and their order; it never
    /// asks `side_text`.
    #[test]
    fn rq_p0_namespace_has_no_side() {
        const V: DeclId = DeclId::new(70);
        let never = || -> Option<Side> { panic!("side_text is not asked") };
        for sides in [
            &[None][..],
            &[None, Some(Side::M)],
            &[Some(Side::M), None],
            &[Some(Side::S), Some(Side::M), None],
            &[Some(Side::Out), None],
        ] {
            assert_eq!(p0(sides, never, [Some(V); 3]), Ok(Proposal::None), "{sides:?}");
        }
    }
}
