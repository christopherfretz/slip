//! The ledger of written names (WP-156 fix round 3, Layer L: L1, L2, L6):
//! Kiln's written-reference table (Kiln `spec/ast.md` §18) indexed by the
//! unit that holds each entry, and what each unit's `finish` decided of
//! it. The decisions are [`super::finish`]'s (L3, L5); the sweep after
//! the queue is drained is [`Ledger::sweep`]. A specialisation's own
//! per-specialisation rows (Kiln §18.9) are rows of the specialisation's
//! unit (WP-156 fix round 4, the coordinator's ruling 1).

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;

use slip_kiln::kiln::ast::decl::{DeclKind, FriendTarget, VarPlaceholder};
use slip_kiln::kiln::ast::expr::ExprKind as K;
use slip_kiln::kiln::ast::friend_form::{FriendFormAnswer, FriendFormFlags, FriendFormKind};
use slip_kiln::kiln::ast::types::{TemplateName, TypeView};
use slip_kiln::kiln::ast::written_refs::{
    REF_DEPENDENT, REF_UNRESOLVED, RefRole, SPEC_BUILTIN, SpecRef, SpecRefId, WrittenRef,
    WrittenRefId,
};
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId, QualType, RawId, TemplateParamListId};
use slip_kiln::kiln::source::{Loc, SourceManager};

use crate::Cause;
use crate::walk::{NodeHasher, Walk};

/// Fast hash map keyed by AST ids (`NodeHasher`, same as `Walk::NodeMemo`).
pub(crate) type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<NodeHasher>>;
type FastSet<K> = HashSet<K, BuildHasherDefault<NodeHasher>>;

/// The part of a unit an entry is deferred to (L3): the part's stream,
/// not the unit's own, walks the expression of its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PartOf {
    /// The resolved unit `exception_spec` (digest-kinds §11.2): the
    /// `noexcept` operand of a function whose specification is
    /// deferrable.
    ExceptionSpec,
    /// The `default_argument` unit of a parameter, by index (0 for a
    /// field; digest-kinds §11.4).
    DefaultArgument(u64),
    /// The resolved unit `definition` (digest-kinds §11.9) of a unit of
    /// the definition class: the instantiated body or initialiser, where
    /// a specialisation's own rows that its unit's stream did not walk
    /// are decided (WP-156 fix round 4).
    Definition,
    /// Any other part: nothing is deferred to it.
    Other,
}

/// What the units decided of one row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Claim {
    /// No `finish` of its unit has run.
    Open,
    /// Decided by its unit's `finish`: met, or written at site 9.
    Claimed,
    /// Its unit's `finish` left it to the part.
    Deferred(PartOf),
    /// Decided by the part's `finish`.
    ByPart(PartOf),
}

/// Packed `joined` flag + [`Claim`] in 4 bytes (WP-210): shrinks [`Row`]
/// from 48 bytes to 24 bytes.
///
/// Layout:
/// - bit 31: `joined`
/// - bits 27..30: claim tag (`0..=9`)
/// - bits 0..26: `DefaultArgument` parameter index (fits up to 2^27 - 1)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowState(u32);

impl RowState {
    const JOINED_BIT: u32 = 1 << 31;
    const TAG_SHIFT: u32 = 27;
    const TAG_MASK: u32 = 0xF << Self::TAG_SHIFT;
    const PAYLOAD_MASK: u32 = (1 << Self::TAG_SHIFT) - 1;

    const OPEN: u32 = 0;
    const CLAIMED: u32 = 1;
    const DEF_EXC: u32 = 2;
    const DEF_DEF: u32 = 3;
    const DEF_OTHER: u32 = 4;
    const DEF_ARG: u32 = 5;
    const PART_EXC: u32 = 6;
    const PART_DEF: u32 = 7;
    const PART_OTHER: u32 = 8;
    const PART_ARG: u32 = 9;

    /// The payload of a default argument's index `i`: in every build, an
    /// index past [`Self::PAYLOAD_MASK`] (2^27 - 1) stops the walk, which
    /// the worker reports as the observer failed, rather than alias another
    /// index (WP-210 fix round 2, note 3). No function has 2^27 parameters
    /// (an implementation's limit is far lower), so it costs one compare.
    #[inline]
    fn arg_payload(i: u64) -> u32 {
        assert!(
            i <= u64::from(Self::PAYLOAD_MASK),
            "operands/row-state: default argument index {i} does not fit the row state"
        );
        i as u32
    }

    #[inline]
    pub(crate) fn new(joined: bool, claim: Claim) -> Self {
        let mut s = Self(if joined { Self::JOINED_BIT } else { 0 });
        s.set_claim(claim);
        s
    }

    #[inline]
    pub(crate) const fn is_joined(self) -> bool {
        (self.0 & Self::JOINED_BIT) != 0
    }

    #[inline]
    pub(crate) const fn claim(self) -> Claim {
        let tag = (self.0 & Self::TAG_MASK) >> Self::TAG_SHIFT;
        let payload = (self.0 & Self::PAYLOAD_MASK) as u64;
        match tag {
            Self::CLAIMED => Claim::Claimed,
            Self::DEF_EXC => Claim::Deferred(PartOf::ExceptionSpec),
            Self::DEF_DEF => Claim::Deferred(PartOf::Definition),
            Self::DEF_OTHER => Claim::Deferred(PartOf::Other),
            Self::DEF_ARG => Claim::Deferred(PartOf::DefaultArgument(payload)),
            Self::PART_EXC => Claim::ByPart(PartOf::ExceptionSpec),
            Self::PART_DEF => Claim::ByPart(PartOf::Definition),
            Self::PART_OTHER => Claim::ByPart(PartOf::Other),
            Self::PART_ARG => Claim::ByPart(PartOf::DefaultArgument(payload)),
            _ => Claim::Open,
        }
    }

    #[inline]
    pub(crate) fn set_claim(&mut self, claim: Claim) {
        let (tag, payload) = match claim {
            Claim::Open => (Self::OPEN, 0),
            Claim::Claimed => (Self::CLAIMED, 0),
            Claim::Deferred(PartOf::ExceptionSpec) => (Self::DEF_EXC, 0),
            Claim::Deferred(PartOf::Definition) => (Self::DEF_DEF, 0),
            Claim::Deferred(PartOf::Other) => (Self::DEF_OTHER, 0),
            Claim::Deferred(PartOf::DefaultArgument(i)) => (Self::DEF_ARG, Self::arg_payload(i)),
            Claim::ByPart(PartOf::ExceptionSpec) => (Self::PART_EXC, 0),
            Claim::ByPart(PartOf::Definition) => (Self::PART_DEF, 0),
            Claim::ByPart(PartOf::Other) => (Self::PART_OTHER, 0),
            Claim::ByPart(PartOf::DefaultArgument(i)) => (Self::PART_ARG, Self::arg_payload(i)),
        };
        self.0 = (self.0 & Self::JOINED_BIT) | (tag << Self::TAG_SHIFT) | payload;
    }
}

/// One entry that takes part (L1), under one unit that holds it (L2).
/// Kept at 24 bytes (WP-210) so the per-TU ledger stays compact.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Row {
    /// The unit's entity; `None` for the translation unit's `<order>`.
    pub unit: Option<DeclId>,
    /// The main table's entry; for a per-specialisation row, its
    /// pattern's entry (Kiln §18.9.1), whose role and location the row
    /// has.
    pub entry: WrittenRefId,
    /// The per-specialisation row (Kiln §18.9), `None` for an entry of
    /// the main table.
    pub spec: Option<SpecRefId>,
    /// The declaration that holds the entry (the first of its group's in
    /// this unit for a `REF_GROUP` entry); `None` when nothing holds it.
    /// For a per-specialisation row of a class, the member of the
    /// specialisation instantiated from the pattern's holder
    /// ([`spec_holder`]); `None` for any other per-specialisation row
    /// (the pattern's declaration holds its entry). L4's ranges are a
    /// holder's entries of the main table.
    pub holder: Option<DeclId>,
    /// The entry's entity; `None` for a per-specialisation row that
    /// names none ([`Bare`]: a built-in operator, or unresolved there;
    /// WP-156 fix round 5, the coordinator's ruling 1).
    pub entity: Option<DeclId>,
    /// Packed `joined` flag and [`Claim`] ([`RowState`]).
    state: RowState,
}

impl Row {
    #[inline]
    pub(crate) const fn is_joined(&self) -> bool {
        self.state.is_joined()
    }

    #[inline]
    pub(crate) const fn claim(&self) -> Claim {
        self.state.claim()
    }

    #[inline]
    pub(crate) fn set_claim(&mut self, claim: Claim) {
        self.state.set_claim(claim);
    }
}

/// Precomputed slice and summary flags of one unit's rows in [`Ledger::rows`]
/// (WP-210): gives O(1) slice lookup and lets `operands::begin`/`mark` skip
/// mark collection when a unit has no joined or bare rows.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct UnitSlice {
    pub lo: u32,
    pub hi: u32,
    pub flags: u8,
}

impl UnitSlice {
    pub(crate) const HAS_JOINED: u8 = 1;
    pub(crate) const HAS_BARE: u8 = 2;
    pub(crate) const HAS_UNJOINED: u8 = 4;

    #[inline]
    pub(crate) const fn range(self) -> std::ops::Range<usize> {
        self.lo as usize..self.hi as usize
    }

    #[inline]
    pub(crate) const fn has_joined(self) -> bool {
        (self.flags & Self::HAS_JOINED) != 0
    }

    #[inline]
    pub(crate) const fn has_bare(self) -> bool {
        (self.flags & Self::HAS_BARE) != 0
    }

    #[inline]
    pub(crate) const fn has_unjoined(self) -> bool {
        (self.flags & Self::HAS_UNJOINED) != 0
    }
}

/// The index of the translation unit, built once ([`build`]): its rows
/// sorted by unit, then entry (table order); an O(1) per-unit slice index;
/// L4's ranges per holder; the units that fail closed, with their cause
/// ([`super::PLACEHOLDER_CONSTRAINT`], [`super::TEMPLATE_HEAD`]).
#[derive(Debug, Default)]
pub(crate) struct Ledger {
    pub rows: Vec<Row>,
    /// End index of `<order>`'s rows (`unit == None`, which sort at `0..order_end`).
    order_end: u32,
    /// Per-unit slice into `rows`, with summary flags (`HAS_JOINED`,
    /// `HAS_BARE`, `HAS_UNJOINED`).
    by_unit: FastMap<DeclId, UnitSlice>,
    /// L4's triggers T2, T4 and T5 per holder ([`super::Triggers`]): the
    /// table indexes of the holder's entries they cover, first through
    /// last, and the trigger's name. Read from every entry of the main
    /// table, so that a specialisation's own row is decided on its pattern
    /// entry's holder (WP-156 fix round 5, the coordinator's ruling 2).
    pub ranges: FastMap<DeclId, Range>,
    /// The units of the declarations instantiated from a gap holder of
    /// [`holder_ranges`] (Kiln WP-3920: a pattern whose deduced placeholder's
    /// type-constraint names a dependent type or template with no
    /// per-specialisation row; Kiln WP-3919: a member template enclosed by a
    /// templated class whose template-head holds an unrowed `DEPENDENT`
    /// entry): each fails closed for the cause given.
    pub gaps: FastMap<DeclId, Cause>,
}

/// L4 trigger tag (1 byte; WP-210).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Trigger {
    T1b,
    T2,
    T4,
    T5,
}

/// One of L4's ranges: the first and last table index it covers, and the
/// trigger's kind (12 bytes; WP-210).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Range {
    pub lo: u32,
    pub hi: u32,
    pub which: Trigger,
}

/// L1: the entity of entry `r` when it takes part: an entry with an
/// entity, neither `DEPENDENT` nor `UNRESOLVED`, whose entity is no
/// namespace and no namespace alias.
pub(crate) fn takes_part(ast: &Ast, r: &WrittenRef) -> Option<DeclId> {
    let e = r.entity?;
    if r.flags & (REF_DEPENDENT | REF_UNRESOLVED) != 0 {
        return None;
    }
    match ast.decls.get(e).kind() {
        DeclKind::Namespace | DeclKind::NamespaceAlias => None,
        _ => Some(e),
    }
}

/// What a per-specialisation row with no entity says (Kiln §18.9.1,
/// §18.13.6): the specialisation selected a built-in candidate or applied
/// no operator (`SPEC_BUILTIN`), or the name is unresolved there
/// (`UNRESOLVED`). Written at site 9 as an entry of its own when no
/// stream of its unit walked it (WP-156 fix round 5, the coordinator's
/// ruling 1), so that a built-in or unresolved use on one side against an
/// entity on the other is a difference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Bare {
    /// `SPEC_BUILTIN`: written as 1.
    Builtin = 1,
    /// `UNRESOLVED`, or no entity and no flag: written as 2.
    Unresolved = 2,
}

/// L1 for a per-specialisation row (Kiln §18.9.1), as [`takes_part`]'s:
/// `Some(Some(e))` for a row with entity `e`, not `UNRESOLVED`, that is
/// no namespace and no namespace alias; `Some(None)` for a row that names
/// nothing ([`Bare`]: a built-in operator, or unresolved there, WP-156
/// fix round 5); `None` for a row of a namespace or namespace alias.
#[allow(
    clippy::option_option,
    reason = "whether the row takes part, then its entity: none names nothing"
)]
pub(crate) fn spec_takes_part(ast: &Ast, r: &SpecRef) -> Option<Option<DeclId>> {
    let Some(e) = r.entity.filter(|_| r.flags & REF_UNRESOLVED == 0) else {
        return Some(None);
    };
    match ast.decls.get(e).kind() {
        DeclKind::Namespace | DeclKind::NamespaceAlias => None,
        _ => Some(Some(e)),
    }
}

/// [`Bare`] of per-specialisation row `r`, which names nothing.
pub(crate) fn bare(r: &SpecRef) -> Bare {
    if r.flags & SPEC_BUILTIN != 0 { Bare::Builtin } else { Bare::Unresolved }
}

/// Whether L3 joins entry `r`: a name expression, a member access, an
/// operator use, a literal operator's suffix (Kiln §18.11.1, §18.13.7);
/// a concept-id (its `ConceptSpecializationExpr`, at the concept's name);
/// a class template named for argument deduction in an expression (its
/// functional cast, temporary object or unresolved construction, at the
/// name's qualified start), which `ctad` lists (WP-156 fix round 4, the
/// coordinator's ruling 2). Every other role is named, each with why it
/// is not joined (WP-156 fix round 5, principle 6). A specialisation's
/// row that names nothing ([`Bare`]) is joined whatever its role
/// ([`build`]).
pub(crate) fn joined(refs_r: &WrittenRef, qualified_lo: Loc, ctad: &CtadSet) -> bool {
    match refs_r.role {
        RefRole::Expr
        | RefRole::Member
        | RefRole::Operator
        | RefRole::UdSuffix
        | RefRole::Concept => true,
        RefRole::Template => {
            refs_r.entity.is_some_and(|d| ctad.binary_search(&(qualified_lo, d)).is_ok())
        }
        // Not joined: no expression holds the name, so no stream's mark
        // can meet it (L4's triggers write it where a type does not).
        // A type name: types are interned, with no location.
        RefRole::Type
        // A qualifier component: a type or namespace, held by no expression.
        | RefRole::Nns
        // A base-specifier's class: a type of the class's bases list.
        | RefRole::Base
        // A mem-initializer-id: the initialiser's base or member, no
        // expression.
        | RefRole::MemInit
        // A using-declaration's name: the using-shadow's target, no
        // expression.
        | RefRole::UsingDecl
        // A using-directive's namespace, a namespace alias's target: a
        // namespace never takes part (L1).
        | RefRole::UsingDirective
        | RefRole::NamespaceAlias
        // An elaborated or friend reference: a type or a friend's target.
        | RefRole::Elaborated
        // An explicit specialisation's or instantiation's target: the
        // declaration's own key.
        | RefRole::SpecTarget
        // A designator: the field of an initialiser list, held by no
        // name expression (the `InitListExpr` writes it by position).
        | RefRole::Designator
        // A qualified declarator-id: the redeclared entity itself.
        | RefRole::Redecl
        // A label use (`goto l`, `&&l`, `asm goto`, Kiln WP-3688): a local
        // label walked by `GotoStmt` / `AddrLabelExpr` / `GCCAsmStmt`, never
        // an operand of a written type.
        | RefRole::Label => false,
    }
}

/// The class template argument deductions in expressions of the
/// translation unit, sorted: each one's location (the template name's
/// qualified start) and template ([`ctad_template`]).
pub(crate) type CtadSet = Vec<(Loc, DeclId)>;

/// The template a class template argument deduction in expression `e`
/// names (`Wr{1}`, `Wr(1)`, `n::Q{1}`, `T{t}` in a pattern): the
/// template of the `DeducedTemplateSpecialization` its type as written
/// holds, for a functional cast, a temporary object and an unresolved
/// construction. Its location is the name's qualified start.
pub(crate) fn ctad_template(ast: &Ast, e: ExprId) -> Option<DeclId> {
    let n = ast.exprs.get(e);
    let q: QualType = match n.kind() {
        K::CXXFunctionalCastExpr => ast.exprs.cast_written_type(e)?,
        K::CXXTemporaryObjectExpr => n.ty(),
        K::CXXUnresolvedConstructExpr => ast.exprs.unresolved_construct_type(e),
        _ => return None,
    };
    let TypeView::DeducedTemplateSpecialization { name, .. } = ast.types.view(q.ty()) else {
        return None;
    };
    match ast.types.template_name_view(ast.types.canonical_template_name(name)) {
        TemplateName::Template(d) => Some(d),
        _ => None,
    }
}

/// [`CtadSet`]: one pass over the expressions, when the table has an
/// entry of role `Template` (the only role it decides).
fn ctad_set(ast: &Ast) -> CtadSet {
    let refs = &ast.written_refs;
    if !refs.iter().any(|(_, r)| r.role == RefRole::Template) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 1..=u32::try_from(ast.exprs.len()).unwrap_or(u32::MAX) {
        let e = ExprId::new(i);
        if let Some(d) = ctad_template(ast, e) {
            out.push((ast.exprs.get(e).loc(), d));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// L2: the rows of the translation unit. An entry's unit is the unit that
/// holds the declaration that holds it (`units::holding_unit`), for each
/// declaration of its declarator group when it is `REF_GROUP` (Kiln
/// §18.3.1); an entry held by the translation unit, or by a declaration
/// no unit holds, is `<order>`'s. A per-specialisation row's unit is the
/// unit that holds its specialisation (Kiln §18.9.2's key: a class,
/// function or variable template specialisation, a member of one, and
/// for an alias template, a default template argument or a constraint
/// the template or declaration itself), with its pattern entry's role
/// (the coordinator's ruling 1). Empty when the table is not recorded
/// (L0 makes that a cause).
///
/// The names in a friend class template's own template-head are the
/// friend's unit's ([`FriendHeads`], WP-126 fix round 3), whichever
/// declaration Kiln makes hold them.
/// One row per `(unit, entry, spec)`, in that order: the first pushed of
/// each group (`Row::holder`'s rule). The sort is stable, so equal keys
/// keep their push order and the dedup keeps the first (WP-210 fix round
/// 2, MF-A: FR1's `sort_unstable_by_key` kept an arbitrary one).
fn first_of_each(rows: &mut Vec<Row>) {
    rows.sort_by_key(|r| (r.unit, r.entry, r.spec));
    rows.dedup_by_key(|r| (r.unit, r.entry, r.spec));
}

pub(crate) fn build(w: &mut Walk<'_>) -> Ledger {
    let ast = w.ast;
    let refs = &ast.written_refs;
    if !refs.is_on() {
        return Ledger::default();
    }
    let ctad = ctad_set(ast);
    let mut friends = FriendHeads::new(ast.decls.len());
    // Dense cache keyed by `DeclId` index (`u32::MAX` = uncomputed, `0` =
    // `None`, else `DeclId::raw()`): replaces a TU-wide `HashMap` (WP-210).
    let decl_count = ast.decls.len();
    let mut unit_cache: Vec<u32> = vec![u32::MAX; decl_count];
    let mut unit_of = |w: &mut Walk<'_>, d: DeclId| {
        let idx = (d.raw() as usize).saturating_sub(1);
        if let Some(&cached) = unit_cache.get(idx)
            && cached != u32::MAX
        {
            return DeclId::try_new(cached);
        }
        let u = crate::units::holding_unit(w, d).map(|u| w.entity(u));
        if let Some(slot) = unit_cache.get_mut(idx) {
            *slot = u.map_or(0, RawId::raw);
        }
        u
    };
    let mut rows = Vec::with_capacity(refs.len());
    for (id, r) in refs.iter() {
        let Some(entity) = takes_part(ast, r) else { continue };
        let joined = joined(r, refs.qualified_lo(id), &ctad);
        let state = RowState::new(joined, Claim::Open);
        let row =
            |unit, holder| Row { unit, entry: id, spec: None, holder, entity: Some(entity), state };
        let holders = refs.holders(id);
        if holders.is_empty() {
            rows.push(row(None, None));
            continue;
        }
        for &d in holders {
            let u = match friends.friend_of(w.sm, ast, d, refs.name_lo(id)) {
                Some(f) => unit_of(w, f),
                None => unit_of(w, d),
            };
            rows.push(row(u, Some(d)));
        }
    }
    // Drop `friends` before building spec rows and `holder_ranges` to lower
    // peak memory (WP-210).
    drop(friends);
    let mut with_rows = vec![0u64; refs.len().div_ceil(64)];
    for (sid, s) in refs.specs() {
        let wi = s.entry.index();
        if let Some(word) = with_rows.get_mut(wi >> 6) {
            *word |= 1u64 << (wi & 63);
        }
        let Some(entity) = spec_takes_part(ast, s) else { continue };
        let pattern = refs.get(s.entry);
        // A row that names nothing is decided as a joined entry is: met
        // by an expression at its location, deferred, or written.
        let joined = entity.is_none() || joined(pattern, refs.qualified_lo(s.entry), &ctad);
        let state = RowState::new(joined, Claim::Open);
        let row =
            |unit, holder| Row { unit, entry: s.entry, spec: Some(sid), holder, entity, state };
        let mut members = refs.holders(s.entry).iter().filter_map(|&h| spec_holder(ast, s.spec, h));
        let Some(first) = members.next() else {
            rows.push(row(unit_of(w, s.spec), None));
            continue;
        };
        for m in std::iter::once(first).chain(members) {
            let u = unit_of(w, m);
            rows.push(row(u, Some(m)));
        }
    }
    drop(ctad);
    first_of_each(&mut rows);
    rows.shrink_to_fit();
    let (order_end, by_unit) = index_units(&rows);
    let (ranges, gap, head_gap) = holder_ranges(ast, &with_rows);
    drop(with_rows);
    let mut gaps = FastMap::default();
    if !gap.is_empty() || !head_gap.is_empty() {
        let (gap_insts, head_insts) = instances_pair(ast, &gap, &head_gap);
        for d in gap_insts {
            if let Some(u) = unit_of(w, d) {
                gaps.entry(u).or_insert(super::PLACEHOLDER_CONSTRAINT);
            }
        }
        for d in head_insts {
            if let Some(u) = unit_of(w, d) {
                gaps.entry(u).or_insert(super::TEMPLATE_HEAD);
            }
        }
    }
    Ledger { rows, order_end, by_unit, ranges, gaps }
}

/// Builds the O(1) per-unit slice index over sorted `rows` (WP-210).
fn index_units(rows: &[Row]) -> (u32, FastMap<DeclId, UnitSlice>) {
    let mut i = 0usize;
    while i < rows.len() && rows[i].unit.is_none() {
        i += 1;
    }
    let order_end = u32::try_from(i).expect("ledger rows fit in u32");
    let mut by_unit: FastMap<DeclId, UnitSlice> = FastMap::default();
    while i < rows.len() {
        let u = rows[i].unit.expect("None rows sort before Some");
        let lo = i;
        let mut flags = 0u8;
        while i < rows.len() && rows[i].unit == Some(u) {
            let r = &rows[i];
            if r.is_joined() {
                flags |= UnitSlice::HAS_JOINED;
                if r.entity.is_none() {
                    flags |= UnitSlice::HAS_BARE;
                }
            } else {
                flags |= UnitSlice::HAS_UNJOINED;
            }
            i += 1;
        }
        by_unit.insert(
            u,
            UnitSlice {
                lo: u32::try_from(lo).expect("ledger rows fit in u32"),
                hi: u32::try_from(i).expect("ledger rows fit in u32"),
                flags,
            },
        );
    }
    by_unit.shrink_to_fit();
    (order_end, by_unit)
}

/// The friends whose own template-head's names are their unit's (WP-126
/// fix round 3, MF1). Kiln gives a name in a template-head to the
/// templated declaration (Kiln `spec/ast.md` §18.3), and a friend's
/// other names to the class granting friendship, so the names of one
/// friend class template's head have two holders depending on how it is
/// written:
///
/// - `template <class U> requires C<U> friend class X;` (unqualified,
///   `FriendFormAnswer::None`) redeclares `N::X` inside the class: the
///   redeclaration (and its pattern) holds every name of the friend
///   declaration, which would make them `N::X`'s, whose stream never
///   walks that head;
/// - `template <class U> requires C<U> friend class N::X;` (a row of
///   kind `Class`, resolved) declares nothing: the class holds them.
///
/// Both are the friend's: its unit writes that head
/// (`own_spelling::write_friend_heads_key`, the redeclaration's own head
/// on the `None` path, which Kiln has checked against the target's) and
/// meets its names there (`Walk::head_claims`). A friend of a member
/// template of a class (`friend struct In;`, `friend struct O::In;`) is
/// left to its class: Kiln keeps no head of the unqualified form (its
/// K4) and the class holds the names of both forms.
/// A friend class template's head span in preprocessed translation-unit order
/// (`[lo, hi]`) together with its `Friend` declaration.
type HeadSpan = (Vec<Loc>, Vec<Loc>, DeclId);

#[derive(Debug, Default)]
struct FriendHeads {
    /// Dense fast-path cache per `DeclId` (WP-210): `0` = unknown, `1` = no
    /// redeclaring friend and no friend head spans (99.9% of holders),
    /// `2` = check `redecl` / `spans`.
    state: Vec<u8>,
    /// A holder that is a friend's own class template redeclaration, or
    /// its pattern: the friend.
    redecl: FastMap<DeclId, DeclId>,
    /// A class: the heads of its resolved friend class templates of
    /// namespace scope written with a row (the first head's `template`
    /// through the befriended name, in preprocessed translation-unit order:
    /// [`tu_path`]), and the friend.
    spans: FastMap<DeclId, Vec<HeadSpan>>,
}

impl FriendHeads {
    fn new(decl_count: usize) -> Self {
        Self { state: vec![0; decl_count], redecl: FastMap::default(), spans: FastMap::default() }
    }

    /// The friend whose unit takes an entry at `lo` held by `d`, if any:
    /// the one friend whose head's preprocessed-stream span holds `lo`.
    /// Entries whose span is ambiguous (overlapping spans: one macro
    /// invocation that writes two such friends) stay with `d` (D1: fail
    /// closed; written where no stream meets it, never met by the wrong
    /// friend's stream: a mark is a location and an entity).
    #[inline]
    fn friend_of(&mut self, sm: &SourceManager, ast: &Ast, d: DeclId, lo: Loc) -> Option<DeclId> {
        let idx = (d.raw() as usize).saturating_sub(1);
        let st = self.state.get(idx).copied().unwrap_or(0);
        if st == 1 {
            // Debug builds: the slow path (WP-211's uncached reads) finds
            // no friend either (WP-210 fix round 2).
            debug_assert!(
                redeclaring_friend(ast, d).is_none()
                    && (ast.decls.record(d).is_none() || friend_head_spans(sm, ast, d).is_empty()),
                "operands/friend-heads: {d:?} cached as holding no friend's head"
            );
            return None;
        }
        if st == 0 {
            let kind = ast.decls.get(d).kind();
            if (kind == DeclKind::ClassTemplate || ast.described_template(d).is_some())
                && let Some(f) = redeclaring_friend(ast, d)
            {
                self.redecl.insert(d, f);
                if let Some(slot) = self.state.get_mut(idx) {
                    *slot = 2;
                }
                return Some(f);
            }
            if ast.decls.record(d).is_some() {
                let sp = friend_head_spans(sm, ast, d);
                if !sp.is_empty() {
                    self.spans.insert(d, sp);
                    if let Some(slot) = self.state.get_mut(idx) {
                        *slot = 2;
                    }
                    return self.match_span(sm, d, lo);
                }
            }
            if let Some(slot) = self.state.get_mut(idx) {
                *slot = 1;
            }
            return None;
        }
        if let Some(&f) = self.redecl.get(&d) {
            return Some(f);
        }
        self.match_span(sm, d, lo)
    }

    /// [`FriendHeads::friend_of`] for a class `d` with spans: the unique
    /// span holding `lo`'s position in translation-unit order.
    fn match_span(&self, sm: &SourceManager, d: DeclId, lo: Loc) -> Option<DeclId> {
        let spans = self.spans.get(&d)?;
        let at = tu_path(sm, lo)?;
        pick_unique_span(spans, &at)
    }
}

/// The unique friend whose span `[lo, hi]` holds `at`, or `None` when none or
/// more than one span matches (D1: fail closed on overlap).
fn pick_unique_span(spans: &[HeadSpan], at: &[Loc]) -> Option<DeclId> {
    let mut found = spans.iter().filter(|(a, b, _)| a.as_slice() <= at && at <= b.as_slice());
    match (found.next(), found.next()) {
        (Some(&(_, _, f)), None) => Some(f),
        _ => None,
    }
}

/// The position of `loc` in preprocessed translation-unit order, from the
/// outermost file inclusion down to the innermost macro expansion (WP-211,
/// MF-C and mid-head `#include`).
///
/// Two valid locations compare in the order the parser read their tokens:
/// an `#include` in the middle of a friend head lands between the enclosing
/// file's `template` and name, and several friends in one macro invocation
/// occupy disjoint intervals within that expansion entry.
fn tu_path(sm: &SourceManager, mut loc: Loc) -> Option<Vec<Loc>> {
    if !loc.is_valid() {
        return None;
    }
    let mut path = Vec::new();
    for _ in 0..crate::operands::MAX_DEPTH {
        if !loc.is_macro() {
            break;
        }
        let info = sm.expansion_info(loc)?;
        path.push(loc);
        loc = info.expansion.lo;
        if !loc.is_valid() {
            return None;
        }
    }
    if loc.is_macro() {
        return None;
    }
    for _ in 0..crate::operands::MAX_DEPTH {
        path.push(loc);
        let inc = sm.include_loc(loc);
        if !inc.is_valid() {
            path.reverse();
            return Some(path);
        }
        loc = inc;
    }
    None
}

/// [`FriendHeads`]: the `Friend` whose target is `d` (a class template,
/// or its pattern), declared by it in a class that is not its semantic
/// context, with no written form beyond the target
/// (`FriendFormAnswer::None`).
pub(crate) fn redeclaring_friend(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let t = if ast.decls.get(d).kind() == DeclKind::ClassTemplate {
        d
    } else {
        ast.described_template(d).filter(|&t| ast.decls.get(t).kind() == DeclKind::ClassTemplate)?
    };
    let r = ast.decls.lexical_ctx(t)?;
    ast.decls.record(r)?;
    if ast.decls.get(t).ctx() == Some(r) {
        return None;
    }
    ast.members(r).find(|&m| {
        ast.decls.get(m).kind() == DeclKind::Friend
            && ast.decls.friend_target(m) == FriendTarget::Decl(t)
            && matches!(ast.friend_form(m), FriendFormAnswer::None)
    })
}

/// [`FriendHeads`]: the friends of class `r` written with a row of kind
/// `Class`, resolved (not `DEPENDENT`), with a head of their own, whose
/// target is a class template whose semantic context is no class; each
/// with its span, from its first head's `template` through its name.
fn friend_head_spans(sm: &SourceManager, ast: &Ast, r: DeclId) -> Vec<HeadSpan> {
    let mut out = Vec::new();
    for m in ast.members(r) {
        if ast.decls.get(m).kind() != DeclKind::Friend {
            continue;
        }
        let FriendTarget::Decl(t) = ast.decls.friend_target(m) else { continue };
        if ast.decls.get(t).kind() != DeclKind::ClassTemplate
            || ast.decls.get(t).ctx().is_some_and(|c| ast.decls.record(c).is_some())
        {
            continue;
        }
        let FriendFormAnswer::Row(v) = ast.friend_form(m) else { continue };
        let form = v.form();
        if form.kind != FriendFormKind::Class || form.flags.contains(FriendFormFlags::DEPENDENT) {
            continue;
        }
        let Some(first) = ast.lists.iter::<TemplateParamListId>(form.heads).next() else {
            continue;
        };
        let Some(lo) = tu_path(sm, ast.templates.param_list(first).template_loc) else {
            continue;
        };
        let Some(hi) = tu_path(sm, form.name_loc) else {
            continue;
        };
        out.push((lo, hi, m));
    }
    out
}

/// L4's ranges T2, T4 and T5 ([`super::Triggers`]) per holder, over every
/// entry of the main table, with the per-holder index (its first entry,
/// its last `Concept` entry, its first `Redecl` entry) built in one pass;
/// and the two narrowed Kiln gap-holder sets:
///
/// - **Deduced placeholder constraints (Kiln WP-3920):** a holder whose type
///   a placeholder deduced with, in its T4 range, an entry that is
///   `DEPENDENT` and has no per-specialisation row (`C<typename T::X> auto v`,
///   a deduced return type, a variable template, `T::template Z<int>`;
///   WP-156 fix round 5, WA-B). Declarations instantiated from such a holder
///   fail closed ([`super::PLACEHOLDER_CONSTRAINT`]).
/// - **Member-template heads enclosed by a templated class (Kiln WP-3919):**
///   a holder with an unrowed `DEPENDENT` entry in its own template-head
///   ([`head_spans`]) that is enclosed at any depth by a templated class
///   ([`has_templated_enclosing_class`]). Top-level templates (including
///   unused alias templates such as `std::aligned_storage_t`) and
///   deduction-guide/constructor `explicit(expr)` are answered by Kiln
///   WP-3743: zero rows in `specs_of(entry)` there means unused and
///   contributes nothing. Declarations instantiated from a member-template
///   gap holder fail closed ([`super::TEMPLATE_HEAD`]).
fn holder_ranges(
    ast: &Ast,
    with_rows: &[u64],
) -> (FastMap<DeclId, Range>, FastSet<DeclId>, FastSet<DeclId>) {
    let refs = &ast.written_refs;
    // Dense array indexed by `DeclId`: `0` = unseen, else `first_entry_index + 1`.
    let mut first: Vec<u32> = vec![0; ast.decls.len()];
    let mut candidates: Vec<DeclId> = Vec::new();
    let mut seen_cand: FastSet<DeclId> = FastSet::default();
    let mut concepts: FastMap<DeclId, u32> = FastMap::default();
    let mut redecls: FastMap<DeclId, WrittenRefId> = FastMap::default();
    // A deduced holder's `DEPENDENT` entries with no per-specialisation
    // row (Kiln WP-3920).
    let mut bare: FastMap<DeclId, Vec<u32>> = FastMap::default();
    let mut spans: FastMap<DeclId, Vec<(Loc, Loc)>> = FastMap::default();
    let mut head_gap: FastSet<DeclId> = FastSet::default();
    for (id, r) in refs.iter() {
        let idx = id.index();
        let has_spec = with_rows.get(idx >> 6).is_some_and(|w| (w & (1u64 << (idx & 63))) != 0);
        let unrowed = r.flags & REF_DEPENDENT != 0 && !has_spec;
        let idx32 = u32::try_from(idx).expect("written_refs index fits in u32");
        for &h in refs.holders(id) {
            let hi = (h.raw() as usize).saturating_sub(1);
            if let Some(slot) = first.get_mut(hi)
                && *slot == 0
            {
                *slot = idx32 + 1;
                if ast.decls.get(h).kind() == DeclKind::Friend && seen_cand.insert(h) {
                    candidates.push(h);
                }
            }
            if unrowed && deduced_holder(ast, h) {
                bare.entry(h).or_default().push(idx32);
            }
            if unrowed && !head_gap.contains(&h) && has_templated_enclosing_class(ast, h) {
                let lo = r.range.lo;
                if spans
                    .entry(h)
                    .or_insert_with(|| head_spans(ast, h))
                    .iter()
                    .any(|&(a, b)| a <= lo && lo <= b)
                {
                    head_gap.insert(h);
                }
            }
            match r.role {
                RefRole::Concept => {
                    concepts.insert(h, idx32);
                    if seen_cand.insert(h) {
                        candidates.push(h);
                    }
                }
                RefRole::Redecl => {
                    redecls.entry(h).or_insert(id);
                    if seen_cand.insert(h) {
                        candidates.push(h);
                    }
                }
                _ => {}
            }
        }
    }
    let mut ranges: FastMap<DeclId, Range> = FastMap::default();
    let mut gap: FastSet<DeclId> = FastSet::default();
    for h in candidates {
        let hi_idx = (h.raw() as usize).saturating_sub(1);
        let lo = first.get(hi_idx).copied().unwrap_or(0).saturating_sub(1);
        // T5.
        if super::friend_specialisation(ast, h) {
            ranges.insert(h, Range { lo, hi: u32::MAX, which: Trigger::T5 });
            continue;
        }
        let mut hi: Option<u32> = None;
        let mut which = Trigger::T2;
        // T2.
        if let Some(&r) = redecls.get(&h) {
            hi = super::qualifier_range(ast, r)
                .map(|x| u32::try_from(x).expect("written_refs index fits in u32"));
        }
        // T4.
        if let Some(&c) = concepts.get(&h)
            && deduced_holder(ast, h)
        {
            if hi.is_none_or(|x| c > x) {
                which = Trigger::T4;
            }
            hi = Some(hi.map_or(c, |x| x.max(c)));
            if bare.get(&h).is_some_and(|v| v.iter().any(|&i| lo <= i && i <= c)) {
                gap.insert(h);
            }
        }
        if let Some(hi) = hi {
            ranges.insert(h, Range { lo, hi, which });
        }
    }
    ranges.shrink_to_fit();
    (ranges, gap, head_gap)
}

/// Whether declaration `h` is enclosed (at any depth, walking both semantic
/// `ctx` and lexical `lexical_ctx` — covering nested non-template classes,
/// class-template partial specialisations, out-of-line member templates, and
/// friend templates defined inside a class template) by a templated class
/// (Kiln WP-3919: `member.rs:714,754` rebuilds member-template NTTP types
/// and default arguments at `n.loc()`, whereas inner substitution looks up
/// `PatternNode::Type` at `use_loc` and drops the row).
fn has_templated_enclosing_class(ast: &Ast, h: DeclId) -> bool {
    let is_templated_class = |c: DeclId| {
        (ast.decls.record(c).is_some()
            && (ast.described_template(c).is_some() || ast.partial_spec_info(c).is_some()))
            || ast.decls.get(c).kind() == DeclKind::ClassTemplate
    };
    let mut stack = Vec::new();
    let mut seen: FastSet<DeclId> = FastSet::default();
    let push_parents = |d: DeclId, stack: &mut Vec<DeclId>, seen: &mut FastSet<DeclId>| {
        for p in [ast.decls.get(d).ctx(), ast.decls.lexical_ctx(d)].into_iter().flatten() {
            if seen.insert(p) {
                stack.push(p);
            }
        }
    };
    push_parents(h, &mut stack, &mut seen);
    if let Some(t) = ast.described_template(h) {
        push_parents(t, &mut stack, &mut seen);
    }
    let mut steps = 0u32;
    while let Some(c) = stack.pop() {
        if steps >= crate::operands::MAX_DEPTH {
            break;
        }
        steps += 1;
        if is_templated_class(c) {
            return true;
        }
        push_parents(c, &mut stack, &mut seen);
    }
    false
}

/// The spans, `<` through `>`, of the template-heads of declaration `h`:
/// the head of the template it is the pattern of, of the template it is,
/// or of the partial specialisation it is.
fn head_spans(ast: &Ast, h: DeclId) -> Vec<(Loc, Loc)> {
    let mut lists = Vec::new();
    for t in [Some(h), ast.described_template(h)].into_iter().flatten() {
        if let Some(i) = ast.template_info(t) {
            lists.push(i.params);
        }
    }
    if let Some((_, pi)) = ast.partial_spec_info(h) {
        lists.push(pi.params);
    }
    lists
        .into_iter()
        .map(|l| {
            let l = ast.templates.param_list(l);
            (l.l_angle, l.r_angle)
        })
        .collect()
}

/// Whether a placeholder deduced the type of declaration `h` (L4's T4).
fn deduced_holder(ast: &Ast, h: DeclId) -> bool {
    ast.decls.var(h).is_some_and(|v| v.spec.placeholder() != VarPlaceholder::None)
        || ast.decls.function(h).is_some_and(|f| f.spec.return_deduced())
}

/// The declarations instantiated from the patterns `gap` or from a
/// context of one up to its class or namespace (a local's function, which
/// Kiln instantiates with no `instantiated_from` of the local's own; a
/// lambda's closure type and its function), through any number of
/// enclosing instantiations: a
/// specialisation of the template such a pattern describes, and a
/// declaration whose pattern (Kiln `instantiated_from`: a specialisation,
/// a member of a class specialisation, a parameter) is one of them. One
/// pass over the declarations, none when `gap` is empty.
/// Expands a gap set with its enclosing non-class/non-namespace contexts.
fn expand_gap(ast: &Ast, gap: &FastSet<DeclId>) -> FastSet<DeclId> {
    let mut of: FastSet<DeclId> = FastSet::default();
    for &h in gap {
        of.insert(h);
        // An instantiated member `TypeAliasTemplate` inside a class template
        // specialisation has no `specs_of` of its own and links
        // `instantiated_from` to the outer pattern's `TypeAliasTemplate` decl
        // rather than to its underlying `TypeAlias` decl `h`. (Member
        // function/class/variable templates have their own specialisations,
        // which the `instantiated_from` walk on `h` already reaches.)
        if let Some(t) = ast.described_template(h)
            && ast.decls.get(t).kind() == DeclKind::TypeAliasTemplate
        {
            of.insert(t);
        }
        let mut x = ast.decls.get(h).ctx();
        for _ in 0..crate::operands::MAX_DEPTH {
            let Some(c) = x else { break };
            let class = ast.decls.record(c).is_some() && ast.closure_lambda(c).is_none();
            if class
                || matches!(
                    ast.decls.get(c).kind(),
                    DeclKind::Namespace
                        | DeclKind::TranslationUnit
                        | DeclKind::LinkageSpec
                        | DeclKind::Export
                )
            {
                break;
            }
            of.insert(c);
            x = ast.decls.get(c).ctx();
        }
    }
    of
}

/// Computes `instances` for both `gap` and `head_gap` in a single pass over
/// `ast.decls.ids()` (WP-210).
fn instances_pair(
    ast: &Ast,
    gap: &FastSet<DeclId>,
    head_gap: &FastSet<DeclId>,
) -> (Vec<DeclId>, Vec<DeclId>) {
    let mut of_a = expand_gap(ast, gap);
    let mut of_b = expand_gap(ast, head_gap);
    let mut out_a = Vec::new();
    let mut out_b = Vec::new();
    if !of_a.is_empty() || !of_b.is_empty() {
        for d in ast.decls.ids() {
            let mut x = d;
            let mut hit_a = false;
            let mut hit_b = false;
            for _ in 0..crate::operands::MAX_DEPTH {
                let Some(p) = ast.instantiated_from(x) else { break };
                if !hit_a && of_a.contains(&p) {
                    out_a.push(d);
                    hit_a = true;
                }
                if !hit_b && of_b.contains(&p) {
                    out_b.push(d);
                    hit_b = true;
                }
                if (hit_a || of_a.is_empty()) && (hit_b || of_b.is_empty()) {
                    break;
                }
                x = p;
            }
        }
        of_a.extend(out_a.iter().copied());
        for &p in &of_a {
            if let Some(t) = ast.described_template(p) {
                out_a.extend(ast.templates.specs_of(t).iter().copied());
            }
        }
        of_b.extend(out_b.iter().copied());
        for &p in &of_b {
            if let Some(t) = ast.described_template(p) {
                out_b.extend(ast.templates.specs_of(t).iter().copied());
            }
        }
    }
    (out_a, out_b)
}

/// The declaration of class specialisation `spec` that holds what the
/// pattern's declaration `h` holds: the member instantiated from `h`, or
/// from the nearest context of `h` that is a member (Kiln's member map,
/// `TemplateTables::find_member`): a parameter of a member function is
/// held by the instantiated member function. `None` when `spec` is no
/// class, or no member was instantiated from that chain (the row is then
/// the class's own).
fn spec_holder(ast: &Ast, spec: DeclId, h: DeclId) -> Option<DeclId> {
    ast.decls.record(spec)?;
    let mut x = Some(h);
    for _ in 0..crate::operands::MAX_DEPTH {
        let c = x?;
        if let Some(m) = ast.templates.find_member(spec, c) {
            return Some(m);
        }
        x = ast.decls.get(c).ctx();
    }
    None
}

impl Ledger {
    /// Precomputed slice and summary flags for unit `unit` (O(1); WP-210).
    #[inline]
    pub(crate) fn slice(&self, unit: DeclId) -> Option<UnitSlice> {
        self.by_unit.get(&unit).copied()
    }

    /// The index range of the rows of unit `unit`.
    pub(crate) fn of(&self, unit: Option<DeclId>) -> std::ops::Range<usize> {
        match unit {
            None => 0..self.order_end as usize,
            Some(u) => self.by_unit.get(&u).map_or(0..0, |s| s.range()),
        }
    }

    /// Estimated heap bytes retained by this ledger (`rows` + `by_unit` +
    /// `ranges` + `gaps`), for the WP-210 regression bound.
    #[cfg(test)]
    pub(crate) fn retained_bytes(&self) -> usize {
        self.rows.capacity() * size_of::<Row>()
            + self.by_unit.capacity() * (size_of::<DeclId>() + size_of::<UnitSlice>() + 1)
            + self.ranges.capacity() * (size_of::<DeclId>() + size_of::<Range>() + 1)
            + self.gaps.capacity() * (size_of::<DeclId>() + size_of::<Cause>() + 1)
    }

    /// L6: the rows no unit decided (`unclaimed`: their unit was never
    /// written, or a row deferred to the `definition` unit that was never
    /// written: its unit holds a definition, so the name is in no unit)
    /// and the rows deferred to a part that was never written
    /// (`undemanded`: their expression is in no unit, §2.2's own rule).
    pub(crate) fn sweep(&self) -> (u64, u64) {
        let mut unclaimed = 0;
        let mut undemanded = 0;
        for r in &self.rows {
            match r.claim() {
                Claim::Open | Claim::Deferred(PartOf::Definition) => unclaimed += 1,
                Claim::Deferred(_) => undemanded += 1,
                Claim::Claimed | Claim::ByPart(_) => {}
            }
        }
        (unclaimed, undemanded)
    }
}

#[cfg(test)]
mod tests {
    use slip_model::keys::RuleTable;

    use super::{Claim, PartOf, Row, build};
    use crate::Input;
    use crate::walk::Walk;

    /// WP-210: `Row` stays packed at 24 bytes (down from 48 bytes).
    #[test]
    fn row_is_compact() {
        assert_eq!(size_of::<Row>(), 24);
    }

    /// Note 3 (WP-210 fix round 2): a default argument's index round-trips
    /// through the packed row state up to its largest payload, with the
    /// joined bit kept apart; one past it stops (`RowState::arg_payload`),
    /// in release builds too, rather than alias index 0.
    #[test]
    fn a_default_argument_index_round_trips_or_stops() {
        use super::RowState;
        let max = u64::from(RowState::PAYLOAD_MASK);
        for i in [0, 1, 2, max - 1, max] {
            for joined in [false, true] {
                for claim in [
                    Claim::Deferred(PartOf::DefaultArgument(i)),
                    Claim::ByPart(PartOf::DefaultArgument(i)),
                ] {
                    let st = RowState::new(joined, claim);
                    assert_eq!(st.claim(), claim);
                    assert_eq!(st.is_joined(), joined);
                }
            }
        }
        for claim in [
            Claim::Deferred(PartOf::DefaultArgument(max + 1)),
            Claim::ByPart(PartOf::DefaultArgument(max + 1)),
        ] {
            let stopped = std::panic::catch_unwind(|| RowState::new(true, claim));
            assert!(stopped.is_err(), "{claim:?} stops");
        }
    }

    /// MF-A (WP-210 fix round 2): of the rows of one `(unit, entry, spec)`,
    /// the ledger keeps the first pushed, as `Row::holder` says. Groups of
    /// two rows whose holders are of different kinds (a class and a
    /// function), pushed in an order the sort must undo, among enough rows
    /// that an unstable sort moves equal keys.
    #[test]
    fn mf_a_the_first_holder_of_a_group_is_kept() {
        use slip_kiln::kiln::ast::decl::DeclKind;

        use std::fmt::Write as _;

        use super::{RowState, first_of_each};

        const N: usize = 400;
        let mut src = String::from("struct A {}; void f();\n");
        for i in 0..N {
            let _ = writeln!(src, "A v{i};");
        }
        let files = [("main.cpp", src.as_str())];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let ast = p.ast;
                let kind_of = |k: DeclKind| {
                    ast.decls
                        .ids()
                        .find(|&d| ast.decls.get(d).kind() == k)
                        .expect("a declaration of the kind")
                };
                let (class, function) = (kind_of(DeclKind::CXXRecord), kind_of(DeclKind::Function));
                assert_ne!(ast.decls.get(class).kind(), ast.decls.get(function).kind());
                let vars: Vec<_> =
                    ast.decls.ids().filter(|&d| ast.decls.get(d).kind() == DeclKind::Var).collect();
                let entries: Vec<_> = ast.written_refs.iter().map(|(id, _)| id).collect();
                assert!(vars.len() >= N && entries.len() >= N, "{} {}", vars.len(), entries.len());
                let state = RowState::new(true, Claim::Open);
                let row = |i: usize, holder| Row {
                    unit: Some(vars[i]),
                    entry: entries[i],
                    spec: None,
                    holder: Some(holder),
                    entity: Some(class),
                    state,
                };
                // Each group's first holder alternates; the groups are
                // pushed in a scattered order, and a group's second row
                // comes after every first one.
                let first = |i: usize| if i.is_multiple_of(2) { class } else { function };
                let other = |i: usize| if i.is_multiple_of(2) { function } else { class };
                let order: Vec<usize> = (0..N).map(|k| (k * 7919) % N).collect();
                let mut rows: Vec<Row> = Vec::new();
                for &i in &order {
                    rows.push(row(i, first(i)));
                }
                for &i in order.iter().rev() {
                    rows.push(row(i, other(i)));
                }
                first_of_each(&mut rows);
                assert_eq!(rows.len(), N);
                for r in &rows {
                    let i = vars.iter().position(|&v| Some(v) == r.unit).expect("a var");
                    assert_eq!(
                        r.holder.map(|h| ast.decls.get(h).kind()),
                        Some(ast.decls.get(first(i)).kind()),
                        "group {i}: the first holder pushed is kept"
                    );
                }
            },
        )
        .expect("parses");
    }

    /// L6 (WP-156 fix round 3): the sweep counts an entry no unit decided
    /// (`unclaimed`) and one deferred to a part never written
    /// (`undemanded`), and nothing decided.
    #[test]
    fn sweep_counts_what_no_unit_decided() {
        let files = [("main.cpp", "struct S {}; int f(S); S s; int g() { return f(s); }\n")];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |_| Vec::new();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let rules = RuleTable::empty();
                let mut w = Walk::new(&input, &rules);
                let mut book = build(&mut w);
                let n = book.rows.len() as u64;
                assert!(n >= 3, "the rows: {:?}", book.rows);
                assert_eq!(book.sweep(), (n, 0), "no unit written: every row unclaimed");
                book.rows[0].set_claim(Claim::Deferred(PartOf::ExceptionSpec));
                book.rows[1].set_claim(Claim::ByPart(PartOf::DefaultArgument(0)));
                for r in &mut book.rows[2..] {
                    r.set_claim(Claim::Claimed);
                }
                assert_eq!(book.sweep(), (0, 1), "one deferred to a part never written");
                book.rows[0].set_claim(Claim::Open);
                assert_eq!(book.sweep(), (1, 0), "one whose unit was never written");
            },
        )
        .expect("parses");
    }

    /// L6 through `operands::order` (mutation 9 of the round): with every
    /// entry decided, `<order>` has no operand unit; an entry no unit
    /// decided is counted and makes `<order>`'s operand unit indeterminate
    /// (`operands/unclaimed-name`).
    #[test]
    fn an_unclaimed_entry_makes_order_indeterminate() {
        let files = [("main.cpp", "struct S {}; int f(S); S s; int g() { return f(s); }\n")];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                assert_eq!(p.errors, 0, "{}", p.diagnostics);
                let path = |_| Vec::new();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let rules = RuleTable::empty();
                let mut w = Walk::new(&input, &rules);
                let parent = crate::units::order_unit(&mut w);
                let mut book = build(&mut w);
                for r in &mut book.rows {
                    r.set_claim(Claim::Claimed);
                }
                book.rows[0].set_claim(Claim::Open);
                w.ledger = Some(book);
                let u = crate::operands::order(&mut w, &parent).expect("an operand unit");
                assert_eq!(w.op_counts.unclaimed, 1, "the one entry no unit decided");
                assert_eq!(u.cause(), Some(crate::operands::UNCLAIMED));
                if let Some(b) = w.ledger.as_mut() {
                    b.rows[0].set_claim(Claim::Claimed);
                }
                assert!(crate::operands::order(&mut w, &parent).is_none(), "every entry decided");
                assert_eq!(w.op_counts.unclaimed, 0);
            },
        )
        .expect("parses");
    }

    /// WP-211 (D1): `pick_unique_span` returns the matching friend only when
    /// exactly one span contains `at`; overlapping spans fail closed (`None`)
    /// so an ambiguous head name is never given to the wrong friend.
    #[test]
    fn pick_unique_span_rejects_overlap() {
        use slip_kiln::kiln::ast::DeclId;
        use slip_kiln::kiln::source::Loc;

        let f1 = DeclId::new(1);
        let f2 = DeclId::new(2);
        let loc = |n: u32| Loc::from_raw(n);
        let disjoint = vec![(vec![loc(10)], vec![loc(20)], f1), (vec![loc(30)], vec![loc(40)], f2)];
        assert_eq!(super::pick_unique_span(&disjoint, &[loc(5)]), None);
        assert_eq!(super::pick_unique_span(&disjoint, &[loc(15)]), Some(f1));
        assert_eq!(super::pick_unique_span(&disjoint, &[loc(35)]), Some(f2));
        assert_eq!(super::pick_unique_span(&disjoint, &[loc(25)]), None);

        let overlapping =
            vec![(vec![loc(10)], vec![loc(30)], f1), (vec![loc(20)], vec![loc(40)], f2)];
        assert_eq!(super::pick_unique_span(&overlapping, &[loc(15)]), Some(f1));
        assert_eq!(super::pick_unique_span(&overlapping, &[loc(25)]), None);
        assert_eq!(super::pick_unique_span(&overlapping, &[loc(35)]), Some(f2));
    }
}
