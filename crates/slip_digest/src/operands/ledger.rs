//! The ledger of written names (WP-156 fix round 3, Layer L: L1, L2, L6):
//! Kiln's written-reference table (Kiln `spec/ast.md` §18) indexed by the
//! unit that holds each entry, and what each unit's `finish` decided of
//! it. The decisions are [`super::finish`]'s (L3, L5); the sweep after
//! the queue is drained is [`Ledger::sweep`]. A specialisation's own
//! per-specialisation rows (Kiln §18.9) are rows of the specialisation's
//! unit (WP-156 fix round 4, the coordinator's ruling 1).

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;

use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, FriendTarget, VarPlaceholder};
use slip_kiln::kiln::ast::expr::ExprKind as K;
use slip_kiln::kiln::ast::friend_form::{FriendFormAnswer, FriendFormFlags, FriendFormKind};
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::types::{TemplateName, TypeView};
use slip_kiln::kiln::ast::written_refs::{
    REF_DEPENDENT, REF_UNRESOLVED, RefRole, SPEC_BUILTIN, SpecMissFrame, SpecRef, SpecRefId,
    WrittenRef, WrittenRefId, WrittenRefs,
};
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId, QualType, RawId};
use slip_kiln::kiln::source::Loc;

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
/// L4's ranges per holder; the Kiln misses each unit owes, and their
/// cause ([`super::miss_cause`]: [`super::SPEC_MISS_DISCARDED`] when every
/// miss the unit owes is in a discarded substitution, else
/// [`super::SPEC_MISS`]).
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
    /// Miss conservation (design 231r §4): the units some
    /// [`WrittenRefs::spec_misses`] entry maps to, every entry and no
    /// filter, each with whether it is paid and whether every miss it owes
    /// is in a discarded substitution ([`Gap`]). [`Ledger::pay_gap`] pays
    /// one when the unit's `decide` emits its cause
    /// ([`super::miss_cause`]); [`Ledger::order_gaps`] pays every one left
    /// at `<order>`.
    gaps: FastMap<DeclId, Gap>,
    /// The misses that map to no unit, `<order>`'s from the start: `None`
    /// when there is none, else whether every one is in a discarded
    /// substitution ([`super::discarded`]).
    order_miss: Option<bool>,
    /// `<order>`'s gap causes, computed once by [`Ledger::order_gaps`]
    /// after every unit is decided, so that the second writing
    /// (`operands::order_again`) reads the same answer.
    order_gaps: Option<Vec<Cause>>,
}

/// What one unit owes of Kiln's misses ([`Ledger::gaps`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gap {
    /// Whether the unit's `decide` paid it ([`Ledger::pay_gap`]).
    paid: bool,
    /// Whether every miss the unit owes is in a discarded substitution
    /// ([`super::discarded`], read from each miss's Kiln frame).
    discarded: bool,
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

/// Why a holder's written text is kept in Kiln's written-reference table
/// alone: no stream of any unit reads it as written, so a row it holds
/// that no join takes reaches no unit unless one of L4's triggers writes
/// it ([`unread_holder`]; `spec/landed/digest/WP-383.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unread {
    /// The written declaration of an explicit instantiation directive, or
    /// a parameter adopted onto it (Kiln `spec/ast.md` §18.3, WP-5011):
    /// the unit writes the specialisation, never the directive's
    /// decl-specifiers, declarator, template-id or exception
    /// specification (T6).
    ExplicitInstantiation,
    /// A friend whose form is `Specialization`, or a prototype parameter
    /// it owns (Kiln WP-4018): its declarator is linked to no function
    /// (T5).
    FriendSpecialisation,
}

/// Whether `d` is the written declaration of an explicit instantiation
/// directive, the declaration that holds its written parts (Kiln
/// `spec/ast.md` §18.3, WP-5011, read from Kiln's records alone): a
/// per-directive redeclaration (`DeclMisc::expl_inst_directive`, a
/// function, variable, member or member class directive, WP-4738), a
/// class redeclaration of a directive that follows an explicit
/// specialisation (`DeclMisc::expl_inst_dump_kind`), or a declaration of
/// a specialisation whose kind is an explicit instantiation (the
/// specialisation the directive named, `take_explicit_inst_named`).
pub(crate) fn explicit_instantiation_holder(ast: &Ast, d: DeclId) -> bool {
    let misc = ast.decls.get(d).misc();
    misc.expl_inst_directive()
        || misc.expl_inst_dump_kind().is_some()
        || ast.spec_info(d).is_some_and(|(_, i)| {
            // `ExplicitInstantiationDeclaration` decides a lone
            // `extern template` of a class: Kiln makes that directive's
            // written declaration the specialisation itself, with no
            // directive flag and no dump kind (Kiln `spec/ast.md` §4.1),
            // and holds the directive's written rows on it (§18.3).
            matches!(
                i.kind,
                SpecKind::ExplicitInstantiationDeclaration
                    | SpecKind::ExplicitInstantiationDefinition
            )
        })
}

/// [`Unread`]: whether Kiln keeps the written text of holder `h` in the
/// written-reference table alone. A parameter is the declaration's it is
/// adopted onto (its context) or whose prototype it is (Kiln
/// `WrittenRefs::prototype_param_owner`, §18.3.2).
pub(crate) fn unread_holder(ast: &Ast, h: DeclId) -> Option<Unread> {
    let of = |d: DeclId| {
        if explicit_instantiation_holder(ast, d) {
            Some(Unread::ExplicitInstantiation)
        } else if super::friend_specialisation(ast, d) {
            Some(Unread::FriendSpecialisation)
        } else {
            None
        }
    };
    if let Some(u) = of(h) {
        return Some(u);
    }
    if ast.decls.get(h).kind() != DeclKind::ParmVar {
        return None;
    }
    ast.decls
        .get(h)
        .ctx()
        .and_then(of)
        // Kiln's record of a nested prototype parameter's owner (§18.3.2).
        // Such a parameter's redeclaration context is a namespace,
        // possibly through a linkage specification, so this branch is what
        // reaches the directive. Its rows are also written by T1
        // (`prototype_name_trigger`: a parameter whose redeclaration
        // context is a namespace or the translation unit; directives are
        // written only at namespace scope), so removing the branch alone
        // changes no row; with T1 off, this branch is what writes them.
        .or_else(|| ast.written_refs.prototype_param_owner(h).and_then(of))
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
fn joined(refs: &WrittenRefs, id: WrittenRefId, ctad: &CtadSet) -> bool {
    let row = refs.get(id);
    match row.role {
        RefRole::Expr
        | RefRole::Member
        | RefRole::Operator
        | RefRole::UdSuffix
        | RefRole::Concept => true,
        RefRole::Template => {
            row.entity.is_some_and(|d| ctad.binary_search(&(refs.qualified_lo(id), d)).is_ok())
        }
        // A destructor's written type has a tilde join (Kiln §18.4).
        // The expression marks its selected destructor, so the separate
        // type binding is written at site 9. Other types have no location.
        RefRole::Type => refs.tilde(id).is_some(),
        // Not joined: no expression holds the name, so no stream's mark
        // can meet it (L4's triggers write it where a type does not).
        // A qualifier component: a type or namespace, held by no expression.
        RefRole::Nns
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
/// §18.3.1). A prototype parameter's unit follows Kiln's recorded text
/// owner (§18.3.2); the row retains its original holder. An entry held
/// by the translation unit, or by a declaration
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

/// Whether `d` is a deduction guide Kiln synthesized (from a constructor,
/// a class or alias template, or the copy deduction candidate), a
/// specialisation of one, or the guide's function template: an implicit
/// `CXXDeductionGuide`, an on-demand unit (`units::unit_class`) that no
/// `Ref` names, so no unit of it is written (WP-218). The names the guide's
/// own constraint met are keyed by the function template (Kiln §18.9.2),
/// whose pattern is the guide (WP-774).
fn synthesized_guide(ast: &Ast, d: DeclId) -> bool {
    let guide = ast.template_info(d).and_then(|t| t.pattern).unwrap_or(d);
    let n = ast.decls.get(guide);
    n.kind() == DeclKind::CXXDeductionGuide && n.has(DeclFlags::IMPLICIT)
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
        let u = crate::units::holding_unit(w, refs.text_owner(d)).map(|u| w.entity(u));
        if let Some(slot) = unit_cache.get_mut(idx) {
            *slot = u.map_or(0, RawId::raw);
        }
        u
    };
    let mut rows = Vec::with_capacity(refs.len());
    for (id, r) in refs.iter() {
        let Some(entity) = takes_part(ast, r) else { continue };
        let joined = joined(refs, id, &ctad);
        let state = RowState::new(joined, Claim::Open);
        let row =
            |unit, holder| Row { unit, entry: id, spec: None, holder, entity: Some(entity), state };
        let holders = refs.holders(id);
        if holders.is_empty() {
            rows.push(row(None, None));
            continue;
        }
        for &d in holders {
            let u = match friends.friend_of(ast, d, id) {
                Some(f) => unit_of(w, f),
                None => unit_of(w, d),
            };
            rows.push(row(u, Some(d)));
        }
    }
    // Drop `friends` before building spec rows and `holder_ranges` to lower
    // peak memory (WP-210).
    drop(friends);
    for (sid, s) in refs.specs() {
        let Some(entity) = spec_takes_part(ast, s) else { continue };
        // A row that names nothing is decided as a joined entry is: met
        // by an expression at its location, deferred, or written.
        let joined = entity.is_none() || joined(refs, s.entry, &ctad);
        let state = RowState::new(joined, Claim::Open);
        let row =
            |unit, holder| Row { unit, entry: s.entry, spec: Some(sid), holder, entity, state };
        let mut members = refs
            .holders(s.entry)
            .iter()
            .filter_map(|&h| spec_holder(ast, s.spec, refs.text_owner(h)));
        let Some(first) = members.next() else {
            // A guide Kiln synthesized is an on-demand unit that nothing
            // refers to: its rows are `<order>`'s (T1), as a row no unit
            // holds. A specialisation of it holds the names its `explicit`
            // specifier met for the deduced arguments (WP-218), and its
            // function template those its constraint met (WP-774; both
            // Kiln §18.9.2).
            let u = unit_of(w, s.spec).filter(|&u| !synthesized_guide(ast, u));
            rows.push(row(u, None));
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
    let ranges = holder_ranges(ast);
    let (gaps, order_miss) =
        owe_misses(refs.spec_misses().iter().map(|m| (unit_of(w, m.spec), m.frame)));
    Ledger { rows, order_end, by_unit, ranges, gaps, order_miss, order_gaps: None }
}

/// Design 231r §4: every miss is owed, by the unit it maps to (unpaid
/// until that unit's `decide` pays it) or, when it maps to none, by
/// `<order>`. No filter decides whether a miss counts; its Kiln frame
/// decides only the class of the cause owed ([`super::miss_cause`]): a
/// debtor's misses are discarded only if every one is. `misses` is the
/// holding unit and the frame of each [`WrittenRefs::spec_misses`] entry.
fn owe_misses(
    misses: impl IntoIterator<Item = (Option<DeclId>, SpecMissFrame)>,
) -> (FastMap<DeclId, Gap>, Option<bool>) {
    let mut gaps: FastMap<DeclId, Gap> = FastMap::default();
    let mut order_miss: Option<bool> = None;
    for (unit, frame) in misses {
        let discarded = super::discarded(frame);
        match unit {
            Some(u) => {
                let gap = gaps.entry(u).or_insert(Gap { paid: false, discarded: true });
                gap.discarded &= discarded;
            }
            None => order_miss = Some(order_miss.unwrap_or(true) && discarded),
        }
    }
    (gaps, order_miss)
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
#[derive(Debug, Default)]
struct FriendHeads {
    /// Dense fast-path cache per `DeclId` (WP-210): `0` = unknown, `1` = no
    /// redeclaring friend and no friend head entries (99.9% of holders),
    /// `2` = check `redecl` / `heads`.
    state: Vec<u8>,
    /// A holder that is a friend's own class template redeclaration, or
    /// its pattern: the friend.
    redecl: FastMap<DeclId, DeclId>,
    /// A class: the entries of the own template-heads of its resolved
    /// friend class templates of namespace scope written with a row, each
    /// with its friend (Kiln `Ast::friend_head_refs`, WP-3782).
    heads: FastMap<DeclId, FastMap<WrittenRefId, DeclId>>,
}

impl FriendHeads {
    fn new(decl_count: usize) -> Self {
        Self { state: vec![0; decl_count], redecl: FastMap::default(), heads: FastMap::default() }
    }

    /// The friend whose unit takes entry `id` held by `d`, if any: the
    /// friend whose own template-head Kiln recorded `id` in
    /// (`Ast::friend_head_refs`), or the friend `d` is the redeclaration of.
    #[inline]
    fn friend_of(&mut self, ast: &Ast, d: DeclId, id: WrittenRefId) -> Option<DeclId> {
        let idx = (d.raw() as usize).saturating_sub(1);
        let st = self.state.get(idx).copied().unwrap_or(0);
        if st == 1 {
            // Debug builds: the slow path (WP-211's uncached reads) finds
            // no friend either (WP-210 fix round 2).
            debug_assert!(
                redeclaring_friend(ast, d).is_none()
                    && (ast.decls.record(d).is_none() || friend_head_entries(ast, d).is_empty()),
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
                let heads = friend_head_entries(ast, d);
                if !heads.is_empty() {
                    let f = heads.get(&id).copied();
                    self.heads.insert(d, heads);
                    if let Some(slot) = self.state.get_mut(idx) {
                        *slot = 2;
                    }
                    return f;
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
        self.heads.get(&d).and_then(|h| h.get(&id).copied())
    }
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
/// target is a class template whose semantic context is no class; the
/// entries of their own template-heads, each with its friend, as Kiln
/// records them (`Ast::friend_head_refs`, Kiln WP-3782), never by location.
fn friend_head_entries(ast: &Ast, r: DeclId) -> FastMap<WrittenRefId, DeclId> {
    let mut out = FastMap::default();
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
        if form.kind != FriendFormKind::Class
            || form.flags.contains(FriendFormFlags::DEPENDENT)
            || ast.lists.is_empty(form.heads)
        {
            continue;
        }
        for (id, _) in ast.friend_head_refs(m).iter() {
            out.insert(id, m);
        }
    }
    out
}

/// L4's ranges T2, T4 and T5 ([`super::Triggers`]) per holder, over every
/// entry of the main table, with the per-holder index (its first entry,
/// its last `Concept` entry, its first `Redecl` entry) built in one pass.
fn holder_ranges(ast: &Ast) -> FastMap<DeclId, Range> {
    let refs = &ast.written_refs;
    // Dense array indexed by `DeclId`: `0` = unseen, else `first_entry_index + 1`.
    let mut first: Vec<u32> = vec![0; ast.decls.len()];
    let mut candidates: Vec<DeclId> = Vec::new();
    let mut seen_cand: FastSet<DeclId> = FastSet::default();
    let mut concepts: FastMap<DeclId, u32> = FastMap::default();
    let mut redecls: FastMap<DeclId, WrittenRefId> = FastMap::default();
    for (id, r) in refs.iter() {
        let idx = id.index();
        let idx32 = u32::try_from(idx).expect("written_refs index fits in u32");
        for &h in refs.holders(id) {
            let hi = (h.raw() as usize).saturating_sub(1);
            if let Some(slot) = first.get_mut(hi)
                && *slot == 0
            {
                *slot = idx32 + 1;
                if (ast.decls.get(h).kind() == DeclKind::Friend
                    || super::friend_specialisation_param(ast, h))
                    && seen_cand.insert(h)
                {
                    candidates.push(h);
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
    for h in candidates {
        let hi_idx = (h.raw() as usize).saturating_sub(1);
        let lo = first.get(hi_idx).copied().unwrap_or(0).saturating_sub(1);
        // T5: the friend, and the prototype parameters it owns (Kiln WP-4018).
        if super::friend_specialisation(ast, h) || super::friend_specialisation_param(ast, h) {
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
        }
        if let Some(hi) = hi {
            ranges.insert(h, Range { lo, hi, which });
        }
    }
    ranges.shrink_to_fit();
    ranges
}

/// Whether a placeholder deduced the type of declaration `h` (L4's T4).
fn deduced_holder(ast: &Ast, h: DeclId) -> bool {
    ast.decls.var(h).is_some_and(|v| v.spec.placeholder() != VarPlaceholder::None)
        || ast.decls.function(h).is_some_and(|f| f.spec.return_deduced())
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
            + self.gaps.capacity() * (size_of::<DeclId>() + size_of::<Gap>() + 1)
    }

    /// The misses unit `unit` owes, paid: their cause
    /// ([`super::miss_cause`]) once its `decide` reads it (design 231r §4
    /// point 2); `None` when no miss maps to it.
    pub(crate) fn pay_gap(&mut self, unit: DeclId) -> Option<Cause> {
        let gap = self.gaps.get_mut(&unit)?;
        gap.paid = true;
        Some(super::miss_cause(gap.discarded))
    }

    /// `<order>`'s gap causes (design 231r §4 point 3): the cause
    /// ([`super::miss_cause`]) of every miss that maps to no unit or whose
    /// unit never paid it, when there is one. Computed on the first call,
    /// after every unit is decided, paying every miss left; later calls
    /// return the stored answer.
    pub(crate) fn order_gaps(&mut self) -> Vec<Cause> {
        if let Some(c) = &self.order_gaps {
            return c.clone();
        }
        let mut unpaid = self.order_miss;
        for gap in self.gaps.values_mut() {
            if !gap.paid {
                unpaid = Some(unpaid.unwrap_or(true) && gap.discarded);
            }
            gap.paid = true;
        }
        let mut c = Vec::new();
        if let Some(discarded) = unpaid {
            c.push(super::miss_cause(discarded));
        }
        self.order_gaps = Some(c.clone());
        c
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

    #[test]
    fn wp327_prototype_rows_use_the_recorded_text_owners() {
        use slip_kiln::kiln::ast::decl::DeclKind;
        use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

        let files = [(
            "main.cpp",
            "namespace N {
                using Value = int;
                struct Wrapper { void (*callback)(Value); };
                template<class> struct Traits;
                template<class R> struct Traits<R (*)(Value)> {};
                template<class P = void (*)(Value)> void defaulted(P);
                void nested(void (*)(Value));
                void ordinary(Value);
            }",
        )];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let ast = p.ast;
            let refs = &ast.written_refs;
            let path = |_| Vec::new();
            let input =
                Input { ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
            let rules = RuleTable::empty();
            let mut walk = Walk::new(&input, &rules);
            let ledger = build(&mut walk);
            let mut owners = Vec::new();
            let mut ordinary = false;
            for row in &ledger.rows {
                let Some(param) = row.holder.filter(|&h| ast.decls.param(h).is_some()) else {
                    continue;
                };
                if let Some(owner) = refs.prototype_param_owner(param) {
                    let expected = crate::units::holding_unit(&mut walk, owner);
                    assert_eq!(row.unit, expected, "{row:?}");
                    assert_ne!(
                        expected.map(|d| ast.decls.get(d).kind()),
                        Some(DeclKind::Namespace)
                    );
                    owners.push(ast.decls.get(owner).kind());
                } else {
                    let ctx = ast.decls.get(param).ctx().expect("ordinary function parent");
                    assert_eq!(ast.decls.get(ctx).kind(), DeclKind::Function);
                    assert_eq!(row.unit, Some(walk.entity(ctx)));
                    ordinary = true;
                }
            }
            assert_eq!(
                owners,
                [DeclKind::Field, DeclKind::CXXRecord, DeclKind::Function, DeclKind::Function]
            );
            assert!(ordinary);
        })
        .expect("parse");
    }

    #[test]
    fn wp327_specialized_prototype_row_follows_its_instantiated_member() {
        use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

        let files = [(
            "main.cpp",
            "struct Value { using Type = int; };
             template<class T> struct Wrapper { using Callback = void (*)(typename T::Type); };
             Wrapper<Value>::Callback callback;",
        )];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let ast = p.ast;
            let refs = &ast.written_refs;
            let path = |_| Vec::new();
            let input =
                Input { ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
            let rules = RuleTable::empty();
            let mut walk = Walk::new(&input, &rules);
            let ledger = build(&mut walk);
            let mut seen = 0;
            for row in &ledger.rows {
                let Some(sid) = row.spec else { continue };
                let entry = refs.spec(sid);
                for owner in
                    refs.holders(entry.entry).iter().filter_map(|&p| refs.prototype_param_owner(p))
                {
                    let Some(member) = ast.templates.find_member(entry.spec, owner) else {
                        continue;
                    };
                    assert_eq!(row.holder, Some(member), "{row:?}");
                    assert_eq!(row.unit, crate::units::holding_unit(&mut walk, member));
                    seen += 1;
                }
            }
            assert!(seen > 0, "the specialized prototype must reach the member map");
        })
        .expect("parse");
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

    /// SF1 of WP-231 re-check c (class C3, a miss Slip drops): a
    /// `spec_misses()` entry whose specialisation no unit holds is owed by
    /// `<order>` (design 231r §4 point 3), never dropped, beside misses a
    /// unit owes, paid or not. No Kiln record found reaches this branch
    /// today (re-check c's m10 to m13 and this round's eleven shapes all
    /// map to a unit), so the holding units are fed to the loop `build`
    /// runs (`owe_misses`).
    #[test]
    fn sf1_a_miss_no_unit_holds_is_orders() {
        use super::{Ledger, owe_misses};
        use crate::operands::SPEC_MISS;
        use slip_kiln::kiln::ast::DeclId;
        use slip_kiln::kiln::ast::written_refs::SpecMissFrame::Instantiation as I;

        let d = DeclId::try_new(7).expect("an id");
        for units in [vec![None], vec![Some(d), None], vec![None, Some(d), None]] {
            let (gaps, order_miss) = owe_misses(units.iter().map(|&u| (u, I)));
            assert_eq!(order_miss, Some(false), "{units:?}: the no-unit miss is kept");
            let mut book = Ledger { gaps, order_miss, ..Ledger::default() };
            if units.contains(&Some(d)) {
                assert_eq!(book.pay_gap(d), Some(SPEC_MISS), "{units:?}: the unit pays its own");
            }
            assert_eq!(book.order_gaps(), [SPEC_MISS], "{units:?}: <order> pays the no-unit miss");
            assert_eq!(book.order_gaps(), [SPEC_MISS], "{units:?}: stored");
        }
        // Control: misses every unit paid leave `<order>` nothing.
        let (gaps, order_miss) = owe_misses([(Some(d), I)]);
        assert_eq!(order_miss, None);
        let mut book = Ledger { gaps, order_miss, ..Ledger::default() };
        assert_eq!(book.pay_gap(d), Some(SPEC_MISS));
        assert!(book.order_gaps().is_empty(), "nothing left to sweep");
    }

    /// WP-350: Kiln's frame of each miss (WP-4788) decides only the class
    /// of the cause its debtor owes, never whether it is owed. A debtor
    /// owes the discarded class only when every miss it owes is in a
    /// discarded substitution; one miss of any other frame makes the
    /// whole debt the gate, whichever order the misses come in.
    #[test]
    fn wp350_a_debtor_owes_the_discarded_class_only_if_every_miss_is() {
        use super::{Ledger, owe_misses};
        use crate::operands::{SPEC_MISS, SPEC_MISS_DISCARDED};
        use slip_kiln::kiln::ast::DeclId;
        use slip_kiln::kiln::ast::written_refs::SpecMissFrame;

        let d = DeclId::try_new(7).expect("an id");
        let e = DeclId::try_new(8).expect("an id");
        let x = SpecMissFrame::DiscardedNoKey;
        for gate in SpecMissFrame::ALL.into_iter().filter(|&f| f != x) {
            for misses in [
                vec![(Some(d), gate)],
                vec![(Some(d), x), (Some(d), gate)],
                vec![(Some(d), gate), (Some(d), x)],
            ] {
                let (gaps, order_miss) = owe_misses(misses.iter().copied());
                let mut book = Ledger { gaps, order_miss, ..Ledger::default() };
                assert_eq!(book.pay_gap(d), Some(SPEC_MISS), "{misses:?}");
            }
            // <order>: a no-unit miss of a gate frame beside a discarded one.
            for misses in [vec![(None, x), (None, gate)], vec![(None, gate), (None, x)]] {
                let (gaps, order_miss) = owe_misses(misses.iter().copied());
                let mut book = Ledger { gaps, order_miss, ..Ledger::default() };
                assert_eq!(book.order_gaps(), [SPEC_MISS], "{misses:?}");
            }
            // <order>: an unpaid unit's gate miss beside a discarded no-unit one.
            let (gaps, order_miss) = owe_misses([(None, x), (Some(e), gate)]);
            let mut book = Ledger { gaps, order_miss, ..Ledger::default() };
            assert_eq!(book.order_gaps(), [SPEC_MISS], "{gate:?}: an unpaid gate miss");
            // A paid gate miss is the unit's: <order> owes only its own.
            let (gaps, order_miss) = owe_misses([(None, x), (Some(e), gate)]);
            let mut book = Ledger { gaps, order_miss, ..Ledger::default() };
            assert_eq!(book.pay_gap(e), Some(SPEC_MISS));
            assert_eq!(book.order_gaps(), [SPEC_MISS_DISCARDED], "{gate:?}: paid by its unit");
        }
        // Every miss discarded: the discarded class, on the unit and on <order>.
        let (gaps, order_miss) = owe_misses([(Some(d), x), (Some(d), x), (None, x), (Some(e), x)]);
        assert_eq!(order_miss, Some(true));
        let mut book = Ledger { gaps, order_miss, ..Ledger::default() };
        assert_eq!(book.pay_gap(d), Some(SPEC_MISS_DISCARDED));
        assert_eq!(book.order_gaps(), [SPEC_MISS_DISCARDED], "the no-unit miss and e's");
        // A discarded miss is still owed: nothing is dropped.
        let (gaps, order_miss) = owe_misses([(Some(e), x)]);
        let mut book = Ledger { gaps, order_miss, ..Ledger::default() };
        assert_eq!(book.order_gaps(), [SPEC_MISS_DISCARDED], "e never paid: <order> does");
    }

    /// WP-350: the frame classification names every Kiln frame, and only
    /// the discarded one is Kiln's declared incompleteness.
    #[test]
    fn wp350_only_the_discarded_frame_is_declared() {
        use slip_kiln::kiln::ast::written_refs::SpecMissFrame;
        for f in SpecMissFrame::ALL {
            assert_eq!(crate::operands::discarded(f), f == SpecMissFrame::DiscardedNoKey, "{f:?}");
        }
    }
}
