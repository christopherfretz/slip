//! The ledger of written names (WP-156 fix round 3, Layer L: L1, L2, L6):
//! Kiln's written-reference table (Kiln `spec/ast.md` §18) indexed by the
//! unit that holds each entry, and what each unit's `finish` decided of
//! it. The decisions are [`super::finish`]'s (L3, L5); the sweep after
//! the queue is drained is [`Ledger::sweep`]. A specialisation's own
//! per-specialisation rows (Kiln §18.9) are rows of the specialisation's
//! unit (WP-156 fix round 4, the coordinator's ruling 1).

use std::collections::HashMap;

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::expr::ExprKind as K;
use slip_kiln::kiln::ast::types::{TemplateName, TypeView};
use slip_kiln::kiln::ast::written_refs::{
    REF_DEPENDENT, REF_UNRESOLVED, RefRole, SpecRef, SpecRefId, WrittenRef, WrittenRefId,
};
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId, QualType};
use slip_kiln::kiln::source::Loc;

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
    /// The entry's entity.
    pub entity: DeclId,
    /// Its role is one L3 joins ([`joined`]).
    pub joined: bool,
    pub claim: Claim,
}

/// The index of the translation unit, built once ([`build`]): its rows
/// sorted by unit, then entry (table order).
#[derive(Debug, Default)]
pub(crate) struct Ledger {
    pub rows: Vec<Row>,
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

/// L1 for a per-specialisation row (Kiln §18.9.1): its entity when it
/// takes part, as [`takes_part`]'s: a row with an entity, not
/// `UNRESOLVED`, whose entity is no namespace and no namespace alias. A
/// row with no entity (unresolved there, or a built-in operator,
/// `SPEC_BUILTIN`) names nothing to write.
pub(crate) fn spec_takes_part(ast: &Ast, r: &SpecRef) -> Option<DeclId> {
    let e = r.entity?;
    if r.flags & REF_UNRESOLVED != 0 {
        return None;
    }
    match ast.decls.get(e).kind() {
        DeclKind::Namespace | DeclKind::NamespaceAlias => None,
        _ => Some(e),
    }
}

/// Whether L3 joins entry `r`: a name expression, a member access, an
/// operator use, a literal operator's suffix (Kiln §18.11.1, §18.13.7);
/// a concept-id (its `ConceptSpecializationExpr`, at the concept's name);
/// a class template named for argument deduction in an expression (its
/// functional cast, temporary object or unresolved construction, at the
/// name's qualified start), which `ctad` lists (WP-156 fix round 4, the
/// coordinator's ruling 2).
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
        _ => false,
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
pub(crate) fn build(w: &mut Walk<'_>) -> Ledger {
    let ast = w.ast;
    let refs = &ast.written_refs;
    let mut rows = Vec::new();
    if !refs.is_on() {
        return Ledger { rows };
    }
    let ctad = ctad_set(ast);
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
            entity,
            joined,
            claim: Claim::Open,
        };
        let holders = refs.holders(id);
        if holders.is_empty() {
            rows.push(row(None, None));
            continue;
        }
        for &d in holders {
            let u = unit_of(w, d);
            rows.push(row(u, Some(d)));
        }
    }
    for (sid, s) in refs.specs() {
        let Some(entity) = spec_takes_part(ast, s) else { continue };
        let pattern = refs.get(s.entry);
        let joined = joined(pattern, refs.qualified_lo(s.entry), &ctad);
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
    Ledger { rows }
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
                let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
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
                let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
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
}
