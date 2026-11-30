//! The ledger of written names (WP-156 fix round 3, Layer L: L1, L2, L6):
//! Kiln's written-reference table (Kiln `spec/ast.md` §18) indexed by the
//! unit that holds each entry, and what each unit's `finish` decided of
//! it. The decisions are [`super::finish`]'s (L3, L5); the sweep after
//! the queue is drained is [`Ledger::sweep`]. A specialisation's own
//! per-specialisation rows (Kiln §18.9) are rows of the specialisation's
//! unit (WP-156 fix round 4, the coordinator's ruling 1).

use std::collections::{HashMap, HashSet};

use slip_kiln::kiln::ast::decl::{DeclKind, FriendTarget, VarPlaceholder};
use slip_kiln::kiln::ast::expr::ExprKind as K;
use slip_kiln::kiln::ast::friend_form::{FriendFormAnswer, FriendFormFlags, FriendFormKind};
use slip_kiln::kiln::ast::types::{TemplateName, TypeView};
use slip_kiln::kiln::ast::written_refs::{
    REF_DEPENDENT, REF_UNRESOLVED, RefRole, SPEC_BUILTIN, SpecRef, SpecRefId, WrittenRef,
    WrittenRefId,
};
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId, QualType, TemplateParamListId};
use slip_kiln::kiln::source::{Loc, SourceManager};

use crate::Cause;
use crate::walk::Walk;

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

/// One entry that takes part (L1), under one unit that holds it (L2).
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
    /// Its role is one L3 joins ([`joined`]).
    pub joined: bool,
    pub claim: Claim,
}

/// The index of the translation unit, built once ([`build`]): its rows
/// sorted by unit, then entry (table order); L4's ranges per holder; the
/// units that fail closed, with their cause ([`super::PLACEHOLDER_CONSTRAINT`],
/// [`super::TEMPLATE_HEAD`]).
#[derive(Debug, Default)]
pub(crate) struct Ledger {
    pub rows: Vec<Row>,
    /// L4's triggers T2, T4 and T5 per holder ([`super::Triggers`]): the
    /// table indexes of the holder's entries they cover, first through
    /// last, and the trigger's name. Read from every entry of the main
    /// table, so that a specialisation's own row is decided on its pattern
    /// entry's holder (WP-156 fix round 5, the coordinator's ruling 2).
    pub ranges: HashMap<DeclId, Range>,
    /// The units of the declarations instantiated from a gap holder of
    /// [`holder_ranges`] (a pattern whose placeholder's type-constraint,
    /// template-head or explicit-specifier names a dependent type or
    /// template that has no per-specialisation row): each fails closed,
    /// for the cause given.
    pub gaps: HashMap<DeclId, Cause>,
}

/// One of L4's ranges: the first and last table index it covers, and the
/// trigger's name.
pub(crate) type Range = (usize, usize, &'static str);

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
pub(crate) fn build(w: &mut Walk<'_>) -> Ledger {
    let ast = w.ast;
    let refs = &ast.written_refs;
    let mut rows = Vec::new();
    if !refs.is_on() {
        return Ledger { rows, ..Ledger::default() };
    }
    let ctad = ctad_set(ast);
    let mut friends = FriendHeads::default();
    let mut units: HashMap<DeclId, Option<DeclId>> = HashMap::new();
    let mut unit_of = |w: &mut Walk<'_>, d: DeclId| {
        if let Some(&u) = units.get(&d) {
            u
        } else {
            let u = crate::units::holding_unit(w, d).map(|u| w.entity(u));
            units.insert(d, u);
            u
        }
    };
    for (id, r) in refs.iter() {
        let Some(entity) = takes_part(ast, r) else { continue };
        let joined = joined(r, refs.qualified_lo(id), &ctad);
        let row = |unit, holder| Row {
            unit,
            entry: id,
            spec: None,
            holder,
            entity: Some(entity),
            joined,
            claim: Claim::Open,
        };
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
    let mut with_rows = HashSet::new();
    for (sid, s) in refs.specs() {
        with_rows.insert(s.entry);
        let Some(entity) = spec_takes_part(ast, s) else { continue };
        let pattern = refs.get(s.entry);
        // A row that names nothing is decided as a joined entry is: met
        // by an expression at its location, deferred, or written.
        let joined = entity.is_none() || joined(pattern, refs.qualified_lo(s.entry), &ctad);
        let row = |unit, holder| Row {
            unit,
            entry: s.entry,
            spec: Some(sid),
            holder,
            entity,
            joined,
            claim: Claim::Open,
        };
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
    rows.sort_by_key(|r| (r.unit, r.entry, r.spec));
    rows.dedup_by_key(|r| (r.unit, r.entry, r.spec));
    let (ranges, gap, head_gap) = holder_ranges(ast, &with_rows);
    let mut gaps = HashMap::new();
    for (set, cause) in [(&gap, super::PLACEHOLDER_CONSTRAINT), (&head_gap, super::TEMPLATE_HEAD)] {
        for d in instances(ast, set) {
            if let Some(u) = unit_of(w, d) {
                gaps.entry(u).or_insert(cause);
            }
        }
    }
    // An alias template has no instances (its uses are substituted): its
    // own unit, where the rows of its uses are written, fails closed.
    for &h in &head_gap {
        let alias = |d: DeclId| ast.decls.get(d).kind() == DeclKind::TypeAliasTemplate;
        if (alias(h) || ast.described_template(h).is_some_and(alias))
            && let Some(u) = unit_of(w, h)
        {
            gaps.entry(u).or_insert(super::TEMPLATE_HEAD);
        }
    }
    Ledger { rows, ranges, gaps }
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
    /// A holder that is a friend's own class template redeclaration, or
    /// its pattern: the friend.
    redecl: HashMap<DeclId, Option<DeclId>>,
    /// A class: the heads of its resolved friend class templates of
    /// namespace scope written with a row (the first head's `template`
    /// through the befriended name, in preprocessed translation-unit order:
    /// [`tu_path`]), and the friend.
    spans: HashMap<DeclId, Vec<HeadSpan>>,
}

impl FriendHeads {
    /// The friend whose unit takes an entry at `lo` held by `d`, if any:
    /// the one friend whose head's preprocessed-stream span holds `lo`.
    /// Entries whose span is ambiguous (overlapping spans) stay with `d`
    /// (D1: fail closed).
    fn friend_of(&mut self, sm: &SourceManager, ast: &Ast, d: DeclId, lo: Loc) -> Option<DeclId> {
        if let Some(f) = *self.redecl.entry(d).or_insert_with(|| redeclaring_friend(ast, d)) {
            return Some(f);
        }
        ast.decls.record(d)?;
        let spans = self.spans.entry(d).or_insert_with(|| friend_head_spans(sm, ast, d));
        if spans.is_empty() {
            return None;
        }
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
/// and the gap holders: a holder whose type a placeholder deduced with,
/// in its T4 range, an entry that is `DEPENDENT` and has no
/// per-specialisation row. Kiln records none for a dependent type or
/// template named in a placeholder's type-constraint (`C<typename T::X>
/// auto v`, a deduced return type, a variable template, `T::template
/// Z<int>`; WP-156 fix round 5, WA-B): what it binds to in a
/// specialisation is kept only in the declaration's type as written
/// (`DeclArena::written_decl_type`, KT1 2.1), which a later package
/// reads. Until then the declarations instantiated from a gap holder
/// fail closed ([`super::PLACEHOLDER_CONSTRAINT`]).
///
/// And the head-gap holders, deduced or not (WP-156 fix round 7, the
/// coordinator's ruling on WA-1): a holder with an entry that is
/// `DEPENDENT` and has no per-specialisation row in its own
/// template-head (a non-type parameter's type, its placeholder's
/// type-constraint: [`head_spans`]) or, for a deduction guide, in its
/// explicit-specifier (before its name). Kiln records no row for those
/// either; the declarations instantiated from such a holder fail closed
/// ([`super::TEMPLATE_HEAD`]).
fn holder_ranges(
    ast: &Ast,
    with_rows: &HashSet<WrittenRefId>,
) -> (HashMap<DeclId, Range>, HashSet<DeclId>, HashSet<DeclId>) {
    let refs = &ast.written_refs;
    let mut first: HashMap<DeclId, usize> = HashMap::new();
    let mut concepts: HashMap<DeclId, usize> = HashMap::new();
    let mut redecls: HashMap<DeclId, WrittenRefId> = HashMap::new();
    let mut deduced: HashMap<DeclId, bool> = HashMap::new();
    // A deduced holder's `DEPENDENT` entries with no per-specialisation
    // row.
    let mut bare: HashMap<DeclId, Vec<usize>> = HashMap::new();
    let mut spans: HashMap<DeclId, Vec<(Loc, Loc)>> = HashMap::new();
    let mut head_gap = HashSet::new();
    for (id, r) in refs.iter() {
        let unrowed = r.flags & REF_DEPENDENT != 0 && !with_rows.contains(&id);
        for &h in refs.holders(id) {
            first.entry(h).or_insert(id.index());
            if unrowed && *deduced.entry(h).or_insert_with(|| deduced_holder(ast, h)) {
                bare.entry(h).or_default().push(id.index());
            }
            if unrowed && !head_gap.contains(&h) {
                let lo = r.range.lo;
                let guide = ast.decls.get(h).kind() == DeclKind::CXXDeductionGuide
                    && lo < ast.decls.get(h).loc();
                if guide
                    || spans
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
                    concepts.insert(h, id.index());
                }
                RefRole::Redecl => {
                    redecls.entry(h).or_insert(id);
                }
                _ => {}
            }
        }
    }
    let mut ranges = HashMap::new();
    let mut gap = HashSet::new();
    for (&h, &lo) in &first {
        // T5.
        if super::friend_specialisation(ast, h) {
            ranges.insert(h, (lo, usize::MAX, "t5"));
            continue;
        }
        let mut hi = None;
        let mut which = "t2";
        // T2.
        if let Some(&r) = redecls.get(&h) {
            hi = super::qualifier_range(ast, r);
        }
        // T4.
        if let Some(&c) = concepts.get(&h)
            && *deduced.entry(h).or_insert_with(|| deduced_holder(ast, h))
        {
            if hi.is_none_or(|x| c > x) {
                which = "t4";
            }
            hi = Some(hi.map_or(c, |x: usize| x.max(c)));
            if bare.get(&h).is_some_and(|v| v.iter().any(|&i| lo <= i && i <= c)) {
                gap.insert(h);
            }
        }
        if let Some(hi) = hi {
            ranges.insert(h, (lo, hi, which));
        }
    }
    (ranges, gap, head_gap)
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
fn instances(ast: &Ast, gap: &HashSet<DeclId>) -> Vec<DeclId> {
    let mut out = Vec::new();
    if gap.is_empty() {
        return out;
    }
    let mut of: HashSet<DeclId> = HashSet::new();
    for &h in gap {
        of.insert(h);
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
    for d in ast.decls.ids() {
        let mut x = d;
        for _ in 0..crate::operands::MAX_DEPTH {
            let Some(p) = ast.instantiated_from(x) else { break };
            if of.contains(&p) {
                out.push(d);
                break;
            }
            x = p;
        }
    }
    of.extend(out.iter().copied());
    for &p in &of {
        if let Some(t) = ast.described_template(p) {
            out.extend(ast.templates.specs_of(t).iter().copied());
        }
    }
    out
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
    /// The index range of the rows of unit `unit`.
    pub(crate) fn of(&self, unit: Option<DeclId>) -> std::ops::Range<usize> {
        let lo = self.rows.partition_point(|r| r.unit < unit);
        let hi = self.rows.partition_point(|r| r.unit <= unit);
        lo..hi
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
            match r.claim {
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

    use super::{Claim, PartOf, build};
    use crate::Input;
    use crate::walk::Walk;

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
                book.rows[0].claim = Claim::Deferred(PartOf::ExceptionSpec);
                book.rows[1].claim = Claim::ByPart(PartOf::DefaultArgument(0));
                for r in &mut book.rows[2..] {
                    r.claim = Claim::Claimed;
                }
                assert_eq!(book.sweep(), (0, 1), "one deferred to a part never written");
                book.rows[0].claim = Claim::Open;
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
                    r.claim = Claim::Claimed;
                }
                book.rows[0].claim = Claim::Open;
                w.ledger = Some(book);
                let u = crate::operands::order(&mut w, &parent).expect("an operand unit");
                assert_eq!(w.op_counts.unclaimed, 1, "the one entry no unit decided");
                assert_eq!(u.cause, Some(crate::operands::UNCLAIMED));
                if let Some(b) = w.ledger.as_mut() {
                    b.rows[0].claim = Claim::Claimed;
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
