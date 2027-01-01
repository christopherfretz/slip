//! The names of a unit as the programmer wrote them (work package WP-067):
//! Kiln's written-reference table (Kiln `spec/ast.md` §18) and its
//! declaration-extent table (§19), read once, in the form `spec/edits.md`
//! §9.3 and §9.7 and `spec/verify.md` §10.2 read them. Three consumers, one
//! reading: the native rename, the spelled-entity check of the trusted
//! base and the subject of a programmable transform.
//!
//! Both tables are on only when the unit was parsed with
//! [`ParseOptions::written`](crate::ParseOptions::written) ([`recorded`]);
//! otherwise every function here returns nothing.
//!
//! **What is given.** Spans are Kiln's token spans (`[start of the first
//! token, end of the last)`, macro provenance intact); a consumer maps one
//! to bytes of a file with `slip_kiln::ranges` (WP-084), and this module
//! does not. Nothing that is not in either table is invented here: a name
//! the front end records nowhere (a designator, an overloaded operator
//! used as an operator, a using-declaration's name as a reference) is
//! absent, and is the rename's `unreachable` (`spec/edits.md` §9.5); the
//! exact list is `spec/landed/edits/WP-067.md`.
//!
//! **Order.** "Unit order" is `slip_kiln::ranges::unit_order` (WP-084)
//! once that package is on `main`; until then it is the table's own order
//! (the written-reference table's recording order, the declaration-extent
//! table's declaration-id order). The order is the one argument [`ORDER`]
//! of the functions that build the lists, so WP-084 changes one line.
//!
//! **Repeated entries.** Entries equal in role, range and referent are
//! one reference, the first kept (`docs/design/notes/kiln-landed-2026-11.md`
//! §5.3 expected Kiln to repeat the names of a default member initialiser
//! or a default argument; at this pin it records them once, so the
//! joining does not fire).
//!
//! **Dependent entries with a referent.** An entry flagged `REF_DEPENDENT`
//! that has an entity is a reference. At this pin there is none: Kiln
//! clears the flag when it patches an entity in
//! (`kiln_ast/src/written_refs.rs:270-277`). The rule is kept for when
//! Kiln records one.
//!
//! **Roles left out and the full adapter (WP-176).** Kiln WP-2820 F1
//! (`20794f7ed`, in the pin since WP-163) records an overloaded operator used
//! as an operator (`RefRole::Operator`) and a user-defined literal's suffix
//! (`RefRole::UdSuffix`). Existing callers (`written_refs`, `dependent_names`,
//! `instances` — rename, digest spelling, script) keep leaving them out via
//! [`left_out`] so their behaviour is unchanged. The full adapter for
//! namespace migration (`docs/wp/WP-176.md`, `docs/design/09-namespace-migration.md`
//! §6.1, rule R6b) adds:
//!
//! - [`all_written_refs`] (`Vec<DetailedRef>`), [`all_dependent_names`], and
//!   [`all_instances`]: include `Operator` and `UdSuffix`, and expose `how`,
//!   the using-directive, the found-in scope ([`FoundScope`] / [`LocalScope`]),
//!   using-shadow details ([`UsingShadow`]), ADL associated sets
//!   ([`AssocSet`]), closing tokens, and `rewritten` / `reversed` flags;
//! - `associated_set` / `associated_set_of_types` (hidden; test and
//!   diagnostic use only): the walk's associated set from canonical types
//!   under `[basic.lookup.argdep]/3`, failing closed with
//!   [`AssocSetResult::Unknown`] on any dependent or unknown type, never
//!   cross-checked against Kiln's;
//! - [`operator_exprs`] (`Vec<OperatorExpr>`): walks the written AST for every
//!   operator expression with a class, enumeration, or dependent-overloadable
//!   operand (built-in selections included), pairing with Kiln's rows where
//!   present and verifying agreement.
//!
//! **Destructors** are declaration names (the identifier after `~`); the
//! **origin** of a template's pattern is the template ([`origin`]).

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::Unit;
use crate::kiln::ast::decl::{DeclKind, FriendKind, FriendTarget};
use crate::kiln::ast::friend_form::{FriendBindingRule, FriendFormFlags, FriendFormKind};
use crate::kiln::ast::ids::TemplateNameId;
use crate::kiln::ast::names::{DeclNameKind as NameKind, DeclNameView};
use crate::kiln::ast::templates::SpecKind;
use crate::kiln::ast::types::{Nns, TemplateName, TypeView};
/// The id of an entry in `Ast::written_refs`.
pub use crate::kiln::ast::written_refs::WrittenRefId;
use crate::kiln::ast::written_refs::{
    QualLink, REF_BUILTIN, REF_DEPENDENT, REF_REVERSED, REF_REWRITTEN, REF_UNRESOLVED, RefUdirPath,
    SPEC_BUILTIN, SpecRef, UdirPath, WrittenRef as Entry, WrittenRefs,
};
use crate::kiln::ast::{Ast, DeclId, QualType};
use crate::kiln::lex::{LexMode, LexOptions, Lexer, Punct, TokKind};
use crate::kiln::source::symbol::Symbol;
use crate::kiln::source::{Loc, Span};
use crate::whole_sets::WholeSets as _;

pub use crate::written_assoc::{
    AssocSet, AssocSetResult, AssocUnknown, associated_set, associated_set_counted,
    associated_set_of_types, collect_operand_types, is_uninstantiated_specialization,
};
pub use crate::written_ops::{
    CAUSE_DEPENDENT_OPERATOR_CALL, CAUSE_KILN_WALK_DISAGREEMENT, CAUSE_NO_EXTENT,
    CAUSE_NO_KILN_ROW, CAUSE_UNEXPECTED_KILN_ROW, CAUSE_UNPLACEABLE_KILN_ROW,
    CAUSE_UNRESOLVED_CALLEE, CAUSE_UNWALKED_DEPENDENT_ROW, CAUSE_UNWALKED_MAIN_ROW,
    CAUSE_UNWALKED_SPEC_ROW, OperatorCallee, OperatorExpr, OperatorKind, operator_expr_operands,
    operator_exprs,
};

/// The syntactic role of a written name: Kiln's `RefRole`
/// (`kiln_ast/src/written_refs.rs:43`, Kiln `spec/ast.md` §18.4).
pub use crate::kiln::ast::written_refs::RefRole as Role;

/// Whether entries of role `role` are left out of everything this module
/// gives (module documentation, "Roles left out"): `Operator` and
/// `UdSuffix`, which Kiln records since WP-2820 F1 and Slip does not read
/// yet. A caller that reads Kiln's table itself asks this first.
pub fn left_out(role: Role) -> bool {
    matches!(role, Role::Operator | Role::UdSuffix)
}

/// A written reference that has a referent (Kiln's entry with an `entity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrittenRef {
    /// The syntactic role.
    pub role: Role,
    /// The span of the name alone: for a qualified name its last
    /// component; for an operator-function-id all its tokens; for `~T`
    /// the `T` (Kiln `spec/ast.md` §18.2).
    pub name: Span,
    /// The first token of the whole written name, qualifiers included:
    /// the start of the outermost qualifier component the table links
    /// to. A leading `::` is not a component: `global` says it is there,
    /// and `first` is the component after it. A component the table does
    /// not link (the one after `decltype(x)::`) ends the chain.
    pub first: Loc,
    /// What the name denotes after resolution: the table's `entity`, the
    /// function overload resolution selected (a specialisation, for a
    /// template), the underlying declaration through a using-shadow.
    pub referent: DeclId,
    /// The written name starts with `::`.
    pub global: bool,
    /// Lookup found a using-shadow (the table's `found` is a `UsingShadow`
    /// or a `ConstructorUsingShadow`). The shadow's target is not checked
    /// against the referent (Kiln records `found` only when it differs
    /// from the referent). A shadow comes from a using-declaration
    /// (`using a::f;`) **or** a using-enum-declaration: an enumerator
    /// named after `using enum E;` is `via_using`.
    pub via_using: bool,
    /// What leads the written name before `first`, as Kiln records it
    /// (Kiln `spec/ast.md` §18.11.2).
    pub lead: Lead,
    /// The `~` of a destructor name `~T` (whose `name` is `T`'s): Kiln's
    /// `WrittenRefs::tilde` of the entry, when recorded.
    pub tilde: Option<Loc>,
}

/// What leads a written name before its first component
/// ([`WrittenRef::first`]): Kiln's record of the chain's head
/// (`WrittenRefs::global_colon` and `WrittenRefs::specifier_lo`, Kiln
/// `spec/ast.md` §18.11.2). Slip reads no byte to find these tokens
/// (`docs/wp/WP-216.md` task 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lead {
    /// Nothing: the written name starts at `first` (an unqualified name,
    /// or one whose every qualifier component is an entry).
    First,
    /// A leading `::`: where Kiln recorded it (`global_colon` of the
    /// chain's head entry), `None` when it recorded no location.
    Global(Option<Loc>),
    /// A `decltype(...)::` or splice specifier, which has no entry: its
    /// first token as Kiln recorded it (`specifier_lo` of the chain's head
    /// entry: the `decltype`, the `[:`, or the `template` of
    /// `template [: r :]<...>::`), `None` when it recorded none.
    Specifier(Option<Loc>),
    /// A qualifier entry recorded after the entry it qualifies (never
    /// seen; Kiln `spec/ast.md` §18.2 says each precedes): where the name
    /// starts is not known.
    Unknown,
}

impl WrittenRef {
    /// The first token of the whole written name (`spec/api.md` §6.6 rule
    /// 2: the first token of its qualifier, a leading `::` included), as
    /// Kiln records it: the leading `::`, the first token of an unlinked
    /// `decltype(...)::` or splice specifier, else `first`; for an
    /// unqualified destructor name (`destructor`: the referent is a
    /// destructor), its `~`. `None` when Kiln recorded no such token
    /// (never a start that might be too late).
    pub fn written_start(&self, destructor: bool) -> Option<Loc> {
        match self.lead {
            Lead::Global(at) | Lead::Specifier(at) => at,
            Lead::Unknown => None,
            Lead::First if destructor && self.first == self.name.lo => self.tilde,
            Lead::First => Some(self.first),
        }
    }
}

/// A written name without a referent: a dependent name of a template
/// pattern (`REF_DEPENDENT`, Kiln `kiln_ast/src/written_refs.rs`) or a name
/// whose lookup or overload resolution failed (`REF_UNRESOLVED`).
///
/// [`DependentName::entry`] is the [`WrittenRefId`] in `Ast::written_refs`,
/// through which callers read Kiln's definition-time lookup set
/// (`WrittenRefs::found_at_definition`, `spec/edits.md` §9.4 row 1) and
/// entry flags (`REF_DEPENDENT_CALL`, qualifier link).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DependentName {
    /// Its entry in `Ast::written_refs`.
    pub entry: WrittenRefId,
    /// The syntactic role.
    pub role: Role,
    /// The span of the name alone, as for [`WrittenRef::name`].
    pub name: Span,
    /// The innermost declaration whose extent holds the name (Kiln
    /// `spec/ast.md` §18.3).
    pub enclosing: Option<DeclId>,
    /// Resolution failed (`REF_UNRESOLVED`) rather than waiting for an
    /// instantiation.
    pub unresolved: bool,
}

/// How lookup found a name: Kiln's `RefLookup` (Kiln `spec/ast.md`
/// §18.7.2).
pub use crate::kiln::ast::written_refs::RefLookup as Lookup;

/// The id of an interned argument-dependent lookup set (Kiln `spec/ast.md`
/// §18.7.4), read through `Ast::written_refs.adl_set_of`.
pub use crate::kiln::ast::written_refs::AdlSetId;

/// What one instantiation made a dependent name denote: a row of Kiln's
/// per-specialisation table (stage 4, Kiln WP-1933, `spec/ast.md` §18.9;
/// in the pin since WP-066), as `docs/wp/WP-139.md` item 9 reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Instance {
    /// The specialisation whose instantiation resolved the name (Kiln
    /// §18.9.2): a function template's specialisation, a member of a class
    /// template's specialisation, a variable template's specialisation; for
    /// an alias template, a default template argument or a constraint, the
    /// template or the constrained declaration.
    pub spec: DeclId,
    /// What the name denotes there (§18.2's `entity`: the underlying
    /// declaration through a using-shadow, a specialisation for a
    /// template). `None`: the name stayed unresolved in that instantiation
    /// (Kiln §18.9.3).
    pub entity: Option<DeclId>,
    /// What lookup found, when it differs from `entity` (the template of a
    /// specialisation, a using-shadow).
    pub found: Option<DeclId>,
    /// How the instantiation's lookup found it.
    pub how: Lookup,
    /// The associated namespaces, classes and enumerations of an
    /// argument-dependent lookup in this specialisation (Kiln §18.7.4,
    /// §18.9.1; `docs/wp/WP-152.md`).
    pub adl: Option<AdlSetId>,
}

/// Classification of a non-namespace scope in which a written reference was
/// found (`docs/wp/WP-176.md` decision 2; `docs/design/09-namespace-migration.md`
/// §6.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LocalScope {
    /// Function body, compound block, or `requires`-expression body (including
    /// a block-scope `extern` declaration found by unqualified lookup).
    Block,
    /// Function parameter scope (including implicit parameters and contract
    /// result names).
    FunctionParams,
    /// Class scope: own member, inherited base-class member, or
    /// injected-class-name.
    ClassOrBase,
    /// Template parameter scope.
    TemplateParams,
    /// Lambda closure scope: lambda parameters, init-captures, or declarations
    /// inside the lambda's call operator.
    Lambda,
    /// Enumeration scope: a scoped enumerator, or an unscoped enumerator
    /// referenced inside its own enumeration or qualified by it.
    Enumeration,
}

/// The scope in which a written reference was found (`docs/wp/WP-176.md`
/// decision 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FoundScope {
    /// A namespace scope (`ast.tu` for the global namespace, or the primary
    /// namespace declaration `ast.primary_context(ns)`).
    Namespace(DeclId),
    /// A non-namespace (local) scope.
    Local(LocalScope),
}

impl FoundScope {
    /// Whether the name was found in a local (non-namespace) scope.
    pub fn is_local(self) -> bool {
        matches!(self, Self::Local(_))
    }

    /// The namespace declaration, if the name was found in a namespace scope.
    pub fn namespace(self) -> Option<DeclId> {
        match self {
            Self::Namespace(ns) => Some(ns),
            Self::Local(_) => None,
        }
    }
}

/// Details of a name found through a using-declaration or `using enum`
/// (`docs/wp/WP-176.md` decision 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UsingShadow {
    /// The `UsingShadow` or `ConstructorUsingShadow` declaration found by
    /// lookup (`entry.found`).
    pub shadow: DeclId,
    /// The `Using` or `UsingEnum` declaration that introduced `shadow`
    /// (`Ast::shadow_using`).
    pub using_decl: Option<DeclId>,
    /// The underlying declaration reached through `shadow`
    /// (`Ast::strip_shadow`, matching `Ast::using_named`).
    pub underlying: DeclId,
}

/// A written reference with full lookup provenance, including `Role::Operator`
/// and `Role::UdSuffix` (`docs/wp/WP-176.md` decisions 1 and 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailedRef {
    /// The Kiln written-reference entry id.
    pub id: WrittenRefId,
    /// The syntactic role (all roles, `Operator` and `UdSuffix` included).
    pub role: Role,
    /// The span of the name or operator token alone (Kiln `spec/ast.md` §18.2,
    /// §18.13).
    pub name: Span,
    /// The first token of the whole written name, qualifiers included.
    pub first: Loc,
    /// What the name denotes after resolution (`entry.entity`).
    pub referent: DeclId,
    /// What lookup found when it differs from `referent` (`entry.found`).
    pub found: Option<DeclId>,
    /// The innermost declaration whose extent holds the name.
    pub enclosing: Option<DeclId>,
    /// The written name starts with `::`.
    pub global: bool,
    /// How lookup found the name (`entry.how`, Kiln `spec/ast.md` §18.7.2).
    pub how: Lookup,
    /// The using-directives the name was found through: Kiln's first verified path
    /// and its status (Kiln `spec/ast.md` §18.16.4, WP-4004), entry directive first
    /// ([`DirectivePath::directives`]). Kiln's innermost link (`using_directive`,
    /// §18.7.3) is not read for decisions (WP-245, DU-1).
    pub udir_path: DirectivePath,
    /// The scope in which the name was found (namespace or local scope).
    pub found_in: FoundScope,
    /// For a name found through a using-declaration or `using enum`, the
    /// shadow, introducing declaration, and underlying declaration.
    pub using_shadow: Option<UsingShadow>,
    /// For `Adl` and `Both` entries that carry a Kiln ADL set (Kiln §18.7.4),
    /// the associated namespaces, classes, and enumerations copied from Kiln.
    ///
    /// **Known limit before Kiln WP-3730 (pin `fd3b10ed0`):** this is Kiln's
    /// recorded `AdlSet`, which is too small under Kiln WP-3730 (fixed in Kiln
    /// `e9d3c680`, not yet in Slip's pin) when a class is first added as an
    /// enclosing class, base class, member enum's class, or template-template
    /// argument's class before being reached as a type. Consumers MUST use
    /// [`OperatorExpr::assoc`] (which cross-checks Kiln's set against Slip's
    /// walk and fails closed on disagreement) instead of
    /// `DetailedRef::adl` until Slip's Kiln pin holds WP-3730.
    /// [`AssocSetResult::Unknown`] when Kiln marks the set as not whole
    /// ([`crate::whole_sets`]).
    pub adl: Option<AssocSetResult>,
    /// The closing `]` or `)` location for `Role::Operator` subscript or call
    /// operators (Kiln §18.13).
    pub close: Option<Loc>,
    /// Whether an operator was selected via a rewritten comparison candidate
    /// (`REF_REWRITTEN`, Kiln §18.13).
    pub rewritten: bool,
    /// Whether an operator was selected via a reversed synthesized candidate
    /// (`REF_REVERSED`, Kiln §18.13).
    pub reversed: bool,
}

/// A row's using-directive path as Kiln records it (Kiln `spec/ast.md` §18.16.4,
/// WP-4004; WP-245, DU-1): its status, and Kiln's handle to the directives. The
/// directives are Kiln's slice, entry directive first and the directive nominating the
/// namespace that holds `found` last ([`DirectivePath::directives`]); nothing here
/// rebuilds a path from Kiln's innermost link, extends a `FailClosed` path or runs a
/// lookup. A mirror of Kiln's `RefUdirPath` that is `Hash` (an operator callee is).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DirectivePath {
    /// Lookup found the name through no using-directive.
    #[default]
    Absent,
    /// One complete, verified path (Kiln's handle; [`DirectivePath::directives`]).
    Complete(UdirPath),
    /// Lookup reached the name through a directive, but Kiln could not verify the
    /// whole path: no directive is known. A consumer fails closed (never "no
    /// directive").
    FailClosed,
}

impl DirectivePath {
    /// The path of Kiln's status record (`Ast::udir_path_status`,
    /// `Ast::spec_udir_path_status`, `Ast::subst_udir_path_status`).
    #[must_use]
    pub fn from_kiln(p: RefUdirPath) -> Self {
        match p {
            RefUdirPath::Absent => DirectivePath::Absent,
            RefUdirPath::Complete(path) => DirectivePath::Complete(path),
            RefUdirPath::FailClosed => DirectivePath::FailClosed,
        }
    }

    /// The directives, entry first (Kiln's slice; empty for `Absent` and
    /// `FailClosed`, which [`DirectivePath::is_fail_closed`] tells apart).
    #[must_use]
    pub fn directives<'a>(&'a self, ast: &'a Ast) -> &'a [DeclId] {
        match self {
            DirectivePath::Complete(p) => ast.written_refs.udir_path(p),
            DirectivePath::Absent | DirectivePath::FailClosed => &[],
        }
    }

    /// Whether Kiln could not verify the path (`RefUdirPath::FailClosed`).
    #[must_use]
    pub fn is_fail_closed(&self) -> bool {
        matches!(self, DirectivePath::FailClosed)
    }
}

impl DetailedRef {
    /// Whether lookup found a using-shadow (`self.using_shadow.is_some()`).
    pub fn via_using(&self) -> bool {
        self.using_shadow.is_some()
    }
}

/// For the span of every dependent name ([`dependent_names`]), the rows of
/// Kiln's per-specialisation table of every main-table entry with that
/// span (whatever its role), each once, sorted by `(spec, entity, found,
/// how)` so that the order of instantiation does not show (Kiln §18.9.1,
/// "Order independence"). A span absent from the map has no row: no
/// instantiation this unit made resolved it, or the table has no row for
/// its shape. Empty when the unit was parsed without `written`.
pub fn instances(unit: &Unit<'_>) -> HashMap<Span, Vec<Instance>> {
    let ast = unit.ast();
    instances_of(&ast.written_refs, left_out, |spec, at| in_template_head(ast, spec, at))
}

/// Like [`instances`], but includes `Role::Operator` and `Role::UdSuffix`
/// dependent entries (`docs/wp/WP-176.md` decision 1).
pub fn all_instances(unit: &Unit<'_>) -> HashMap<Span, Vec<Instance>> {
    let ast = unit.ast();
    instances_of(&ast.written_refs, |_| false, |spec, at| in_template_head(ast, spec, at))
}

/// Whether `at` lies in the template parameter list of the function
/// template whose specialisation `spec` is: a default template argument
/// (or a parameter's type) that a deduction substituted. Kiln records rows for
/// such a name since Kiln WP-3520 (`4401d1644`, in the pin since WP-163);
/// before, the deduction's frame dropped them. [`instances`] leaves them
/// out, the one place, so that such a name stays `unresolved` as it was
/// (parity): what an edit of one changes is not verified (the digest sees
/// a default template argument by its value), and reading these rows is
/// WP-154's.
pub fn in_template_head(ast: &Ast, spec: DeclId, at: Span) -> bool {
    let Some((_, info)) = ast.spec_info(spec) else { return false };
    if ast.decls.get(info.template).kind() != DeclKind::FunctionTemplate {
        return false;
    }
    let Some(t) = ast.template_info(info.template) else { return false };
    let list = ast.templates.param_list(t.params);
    list.l_angle <= at.lo && at.hi <= list.r_angle
}

fn instances_of(
    table: &WrittenRefs,
    skip: impl Fn(Role) -> bool,
    head: impl Fn(DeclId, Span) -> bool,
) -> HashMap<Span, Vec<Instance>> {
    let mut out: HashMap<Span, Vec<Instance>> = HashMap::new();
    for (_, r) in table.specs() {
        let e = table.get(r.entry);
        if e.entity.is_some() || skip(e.role) || head(r.spec, e.range) {
            // A row's entry is a dependent one (Kiln §18.9.1); an entry
            // that has an entity is a written reference, not read here.
            continue;
        }
        out.entry(e.range).or_default().push(Instance {
            spec: r.spec,
            entity: r.entity,
            found: r.found,
            how: r.how,
            adl: r.adl,
        });
    }
    let key = |i: &Instance| {
        (
            i.spec.index(),
            i.entity.map(DeclId::index),
            i.found.map(DeclId::index),
            i.how as u8,
            i.adl,
        )
    };
    for v in out.values_mut() {
        v.sort_by_key(key);
        v.dedup();
    }
    out
}

/// What kind of declaration a name declares, as far as a rename must tell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeclNameKind {
    /// An ordinary declaration or definition (a partial specialisation
    /// included).
    Declaration,
    /// A using-declaration (`using a::f;`, a dependent one included): the
    /// name is the member it names.
    UsingDeclaration,
    /// An explicit specialisation (`template <> void f<int>(int)`), of a
    /// template or of a member of a class template specialisation.
    ExplicitSpecialisation,
    /// An explicit instantiation, a definition or a declaration
    /// (`template void f<int>(int);`, `extern template …`).
    ExplicitInstantiation,
    /// A using-directive (`using namespace n;`): its row's name is the
    /// namespace it nominates, not a name it declares. Only from [`row`].
    UsingDirective,
    /// A using-enum-declaration (`using enum E;`): its row's name is the
    /// enumeration it names, not a name it declares. Only from [`row`].
    UsingEnum,
}

/// The name of one declaration as written at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeclName {
    /// The declaration (the template, for a template: Kiln shares one row
    /// between a template and its pattern, and the pattern is left out).
    pub decl: DeclId,
    /// The identifier token of its declarator-id or declared name: for a
    /// qualified name the last component (`void N::C::f() {}`: `f`); for a
    /// specialisation written as a template-id, the template's name
    /// without its arguments; for a destructor (`~C();`, `S::~S() {}`) the
    /// identifier after `~` (as [`WrittenRef::name`] is for `~T`): a
    /// rename of the class edits it, as it edits a constructor's name; for
    /// an inheriting constructor's using-declaration the last component
    /// as written (`using AT::AT;`: the second `AT`).
    pub name: Span,
    /// What kind of declaration it is.
    pub kind: DeclNameKind,
}

/// How two names of one unit are ordered. Stable sorting with it keeps
/// the table's order among names it calls equal.
pub(crate) type Order = fn(&Unit<'_>, Span, Span) -> Ordering;

/// The order of every list here: the table's own, until
/// `slip_kiln::ranges::unit_order` (WP-084) is on `main` and takes its
/// place.
pub(crate) const ORDER: Order = table_order;

/// The table's own order: every name equal, so a stable sort changes
/// nothing.
fn table_order(_: &Unit<'_>, _: Span, _: Span) -> Ordering {
    Ordering::Equal
}

/// Whether both tables were recorded for the unit
/// ([`ParseOptions::written`](crate::ParseOptions::written)).
pub fn recorded(unit: &Unit<'_>) -> bool {
    let ast = unit.ast();
    ast.written_refs.is_on() && ast.decl_extents.is_on()
}

/// The written references of a unit that have a referent, deduplicated,
/// in unit order (module documentation, "Order"). Empty when the unit was
/// parsed without `written`.
pub fn written_refs(unit: &Unit<'_>) -> Vec<WrittenRef> {
    written_refs_in(unit, ORDER)
}

fn written_refs_in(unit: &Unit<'_>, order: Order) -> Vec<WrittenRef> {
    let ast = unit.ast();
    let shadow = |d: DeclId| {
        matches!(ast.decls.get(d).kind(), DeclKind::UsingShadow | DeclKind::ConstructorUsingShadow)
    };
    let mut out = refs_of(&ast.written_refs, shadow);
    out.sort_by(|a, b| order(unit, a.name, b.name));
    out
}

/// Whether `e` is a well-formed Kiln built-in operator entry (`REF_BUILTIN`,
/// `how == Lookup::Builtin`, `role == Role::Operator`, no entity; Kiln WP-3701,
/// `spec/ast.md` §18.13).
pub fn is_builtin_operator_entry(e: &Entry) -> bool {
    e.entity.is_none()
        && e.found.is_none()
        && e.role == Role::Operator
        && e.how == Lookup::Builtin
        && (e.flags & REF_BUILTIN != 0)
        && (e.flags & (REF_DEPENDENT | REF_UNRESOLVED) == 0)
}

/// Whether `r`, a specialisation's row of the pattern entry `entry`, is a
/// well-formed Kiln built-in operator resolution: the entry is an operator,
/// and in this specialisation overload resolution chose a built-in
/// candidate (`SPEC_BUILTIN`, `how == Lookup::Builtin`, no entity, no
/// `found`, not unresolved; Kiln `spec/ast.md` §18.13.6).
pub fn is_builtin_operator_spec_row(entry: &Entry, r: &SpecRef) -> bool {
    entry.role == Role::Operator
        && r.entity.is_none()
        && r.found.is_none()
        && r.how == Lookup::Builtin
        && (r.flags & SPEC_BUILTIN != 0)
        && (r.flags & REF_UNRESOLVED == 0)
}

/// The entries of `table` that have a referent, deduplicated, in the
/// table's order; `shadow` says whether a declaration is a using-shadow.
fn refs_of(table: &WrittenRefs, shadow: impl Fn(DeclId) -> bool) -> Vec<WrittenRef> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (id, e) in table.iter() {
        if e.flags & REF_BUILTIN != 0 {
            // Built-in candidates carry no entity (WP-191 item 2, Kiln WP-3701).
            continue;
        }
        let Some(referent) = e.entity else { continue };
        if left_out(e.role) {
            continue;
        }
        if !seen.insert((e.role, span_key(e.range), referent)) {
            continue;
        }
        let (first, lead) = first_of(table, id, e);
        let global = matches!(lead, Lead::Global(_));
        let via_using = e.found.is_some_and(&shadow);
        let tilde = table.tilde(id);
        out.push(WrittenRef {
            role: e.role,
            name: e.range,
            first,
            referent,
            global,
            via_using,
            lead,
            tilde,
        });
    }
    out
}

/// All written references of `unit` that have a referent — including
/// [`Role::Operator`] and [`Role::UdSuffix`] — with full lookup provenance
/// (`docs/wp/WP-176.md` decisions 1 and 2), deduplicated, in unit order.
/// Empty when the unit was parsed without `written`.
pub fn all_written_refs(unit: &Unit<'_>) -> Vec<DetailedRef> {
    all_written_refs_where(unit, |_, _| true)
}

/// Like [`all_written_refs`], but tests `keep(id, entry)` before deduplicating
/// or computing qualifier chains, found-in scopes, and associated sets.
pub fn all_written_refs_where(
    unit: &Unit<'_>,
    keep: impl FnMut(WrittenRefId, &Entry) -> bool,
) -> Vec<DetailedRef> {
    all_written_refs_in(unit, ORDER, keep)
}

fn all_written_refs_in(
    unit: &Unit<'_>,
    order: Order,
    mut keep: impl FnMut(WrittenRefId, &Entry) -> bool,
) -> Vec<DetailedRef> {
    let ast = unit.ast();
    let table = &ast.written_refs;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (id, e) in table.iter() {
        if e.flags & REF_BUILTIN != 0 {
            // Built-in candidates carry no entity (WP-191 item 2, Kiln WP-3701).
            continue;
        }
        let Some(referent) = e.entity else { continue };
        if !keep(id, e) {
            continue;
        }
        if !seen.insert((e.role, span_key(e.range), referent)) {
            continue;
        }
        let (first, lead) = first_of(table, id, e);
        let global = matches!(lead, Lead::Global(_));
        let using_shadow = using_shadow_of(ast, e.found);
        let udir_path = DirectivePath::from_kiln(ast.udir_path_status(id));
        let found_in = found_scope_of(ast, table, id, e, referent);
        let adl = table.whole_adl_set(id).map(AssocSetResult::from_kiln);
        let close = table.lead(id).map(|l| l.close).filter(|l| l.is_valid());
        let rewritten = e.flags & REF_REWRITTEN != 0;
        let reversed = e.flags & REF_REVERSED != 0;
        out.push(DetailedRef {
            id,
            role: e.role,
            name: e.range,
            first,
            referent,
            found: e.found,
            enclosing: e.enclosing,
            global,
            how: e.how,
            udir_path,
            found_in,
            using_shadow,
            adl,
            close,
            rewritten,
            reversed,
        });
    }
    out.sort_by(|a, b| order(unit, a.name, b.name));
    out
}

/// If `found` is a using-shadow (`UsingShadow` or `ConstructorUsingShadow`),
/// returns its [`UsingShadow`] details (the shadow, introducing `Using` /
/// `UsingEnum` declaration, and underlying declaration).
pub(crate) fn using_shadow_of(ast: &Ast, found: Option<DeclId>) -> Option<UsingShadow> {
    let shadow = found?;
    if !matches!(
        ast.decls.get(shadow).kind(),
        DeclKind::UsingShadow | DeclKind::ConstructorUsingShadow
    ) {
        return None;
    }
    Some(UsingShadow {
        shadow,
        using_decl: ast.shadow_using(shadow),
        underlying: ast.strip_shadow(shadow),
    })
}

/// Classifies the scope in which written-reference entry `e` (with resolved
/// `referent`) was found (`docs/wp/WP-176.md` decision 2).
pub(crate) fn found_scope_of(
    ast: &Ast,
    table: &WrittenRefs,
    _id: WrittenRefId,
    e: &Entry,
    referent: DeclId,
) -> FoundScope {
    let qual_entity = match e.qualifier.link() {
        QualLink::Entry(q) => table.get(q).entity,
        QualLink::None | QualLink::Global | QualLink::Specifier => None,
    };
    let target = e.found.unwrap_or(referent);
    scope_of_decl(ast, target, e.how, e.enclosing, qual_entity)
}

/// Classifies the scope in which `decl` (`entry.found.unwrap_or(referent)`)
/// was found under lookup mode `how`.
pub(super) fn scope_of_decl(
    ast: &Ast,
    decl: DeclId,
    how: Lookup,
    enclosing: Option<DeclId>,
    qual_entity: Option<DeclId>,
) -> FoundScope {
    match how {
        Lookup::Injected => return FoundScope::Local(LocalScope::ClassOrBase),
        Lookup::Builtin => return FoundScope::Namespace(ast.tu),
        Lookup::Member => {
            if let Some(c) = ast.decls.get(decl).ctx()
                && is_lambda_record(ast, c)
            {
                return FoundScope::Local(LocalScope::Lambda);
            }
            return FoundScope::Local(LocalScope::ClassOrBase);
        }
        Lookup::Adl => return adl_scope_of_decl(ast, decl),
        Lookup::None | Lookup::Unqualified | Lookup::Qualified | Lookup::Both => {}
    }

    let node = ast.decls.get(decl);
    match node.kind() {
        DeclKind::TemplateTypeParm
        | DeclKind::NonTypeTemplateParm
        | DeclKind::TemplateTemplateParm => return FoundScope::Local(LocalScope::TemplateParams),
        DeclKind::ParmVar | DeclKind::ImplicitParam | DeclKind::ContractResultName => {
            if let Some(c) = node.ctx()
                && ast.call_op_lambda(c).is_some()
            {
                return FoundScope::Local(LocalScope::Lambda);
            }
            return FoundScope::Local(LocalScope::FunctionParams);
        }
        DeclKind::EnumConstant => {
            if let Some(enum_decl) = node.ctx()
                && ast.decls.get(enum_decl).kind() == DeclKind::Enum
            {
                let enum_first = ast.first(enum_decl);
                let in_enum_scope = !ast.is_transparent(enum_decl)
                    || enclosing.is_some_and(|enc| {
                        ast.first(enc) == enum_first
                            || ast.decls.get(enc).ctx().is_some_and(|c| ast.first(c) == enum_first)
                    })
                    || (how == Lookup::Qualified
                        && qual_entity.is_some_and(|q| ast.first(q) == enum_first));
                if in_enum_scope {
                    return FoundScope::Local(LocalScope::Enumeration);
                }
                // Unscoped enumerator found via its transparent enclosing scope.
                return scope_of_ctx(ast, ast.decls.get(enum_decl).ctx());
            }
            return FoundScope::Local(LocalScope::Enumeration);
        }
        DeclKind::Label => {
            if let Some(c) = node.ctx()
                && ast.call_op_lambda(c).is_some()
            {
                return FoundScope::Local(LocalScope::Lambda);
            }
            return FoundScope::Local(LocalScope::Block);
        }
        DeclKind::Var | DeclKind::Function
            if node.misc().local_extern() && how != Lookup::Qualified =>
        {
            if let Some(lex) = ast.decls.lexical_ctx(decl) {
                return scope_of_ctx(ast, Some(lex));
            }
            return FoundScope::Local(LocalScope::Block);
        }
        _ => {}
    }

    scope_of_ctx(ast, node.ctx())
}

/// Walks a declaration context chain to the nearest semantic scope owner
/// (namespace or local scope), skipping transparent `LinkageSpec` / `Export`
/// wrappers and template wrappers.
fn scope_of_ctx(ast: &Ast, start: Option<DeclId>) -> FoundScope {
    let mut cur = start;
    for _ in 0..ORIGIN_LIMIT {
        let Some(c) = cur else { return FoundScope::Namespace(ast.tu) };
        let node = ast.decls.get(c);
        match node.kind() {
            DeclKind::TranslationUnit => return FoundScope::Namespace(ast.tu),
            DeclKind::Namespace => return FoundScope::Namespace(ast.primary_context(c)),
            DeclKind::CXXRecord
            | DeclKind::ClassTemplateSpecialization
            | DeclKind::ClassTemplatePartialSpecialization => {
                if is_lambda_record(ast, c) {
                    return FoundScope::Local(LocalScope::Lambda);
                }
                return FoundScope::Local(LocalScope::ClassOrBase);
            }
            DeclKind::Function
            | DeclKind::CXXMethod
            | DeclKind::CXXConstructor
            | DeclKind::CXXDestructor
            | DeclKind::CXXConversion
            | DeclKind::CXXDeductionGuide => {
                if ast.call_op_lambda(c).is_some() {
                    return FoundScope::Local(LocalScope::Lambda);
                }
                return FoundScope::Local(LocalScope::Block);
            }
            DeclKind::RequiresExprBody => return FoundScope::Local(LocalScope::Block),
            DeclKind::Enum => return FoundScope::Local(LocalScope::Enumeration),
            // Transparent wrappers (`LinkageSpec`, `Export`), template
            // declarations, and any other intermediate contexts walk upward.
            _ => {
                cur = node.ctx();
            }
        }
    }
    FoundScope::Namespace(ast.tu)
}

/// Scope of an ADL-found declaration: its innermost enclosing namespace (for
/// namespace-scope functions and hidden friends of namespace-scope classes),
/// or the local class/block scope for a hidden friend of a local class.
fn adl_scope_of_decl(ast: &Ast, decl: DeclId) -> FoundScope {
    let mut cur = ast.decls.get(decl).ctx();
    let mut saw_record = false;
    for _ in 0..ORIGIN_LIMIT {
        let Some(c) = cur else { return FoundScope::Namespace(ast.tu) };
        let node = ast.decls.get(c);
        match node.kind() {
            DeclKind::TranslationUnit => return FoundScope::Namespace(ast.tu),
            DeclKind::Namespace => return FoundScope::Namespace(ast.primary_context(c)),
            DeclKind::CXXRecord
            | DeclKind::ClassTemplateSpecialization
            | DeclKind::ClassTemplatePartialSpecialization => {
                saw_record = true;
                cur = node.ctx();
            }
            DeclKind::Function
            | DeclKind::CXXMethod
            | DeclKind::CXXConstructor
            | DeclKind::CXXDestructor
            | DeclKind::CXXConversion
            | DeclKind::CXXDeductionGuide
            | DeclKind::RequiresExprBody => {
                return FoundScope::Local(if saw_record {
                    LocalScope::ClassOrBase
                } else {
                    LocalScope::Block
                });
            }
            _ => cur = node.ctx(),
        }
    }
    FoundScope::Namespace(ast.tu)
}

/// Whether `d` is a lambda's closure `CXXRecord`.
fn is_lambda_record(ast: &Ast, d: DeclId) -> bool {
    matches!(
        ast.decls.get(d).kind(),
        DeclKind::CXXRecord
            | DeclKind::ClassTemplateSpecialization
            | DeclKind::ClassTemplatePartialSpecialization
    ) && ast.decls.record(d).is_some_and(|r| r.lambda.is_some())
}

/// The entries without a referent, deduplicated (equal in role, range and
/// `unresolved`; the first entry's `enclosing` kept), in unit order.
pub fn dependent_names(unit: &Unit<'_>) -> Vec<DependentName> {
    dependent_names_in(unit, left_out, ORDER)
}

/// Like [`dependent_names`], but includes [`Role::Operator`] and
/// [`Role::UdSuffix`] (`docs/wp/WP-176.md` decision 1).
pub fn all_dependent_names(unit: &Unit<'_>) -> Vec<DependentName> {
    dependent_names_in(unit, |_| false, ORDER)
}

fn dependent_names_in(
    unit: &Unit<'_>,
    skip: impl Fn(Role) -> bool,
    order: Order,
) -> Vec<DependentName> {
    let mut out = dependents_of_filtered(&unit.ast().written_refs, skip);
    out.sort_by(|a, b| order(unit, a.name, b.name));
    out
}

/// The entries of `table` without a referent (excluding [`left_out`] roles),
/// deduplicated, in the table's order.
#[cfg(test)]
fn dependents_of(table: &WrittenRefs) -> Vec<DependentName> {
    dependents_of_filtered(table, left_out)
}

/// The entries of `table` without a referent, excluding roles for which `skip`
/// returns true, deduplicated, in the table's order.
fn dependents_of_filtered(table: &WrittenRefs, skip: impl Fn(Role) -> bool) -> Vec<DependentName> {
    let mut seen: HashMap<(Role, (u32, u32), bool), usize> = HashMap::new();
    let mut out: Vec<DependentName> = Vec::new();
    for (id, e) in table.iter() {
        if e.entity.is_some() || skip(e.role) {
            continue;
        }
        // Kiln WP-3701 (`REF_BUILTIN`): a built-in operator candidate on a
        // class or enumeration operand has no entity (`how == Builtin`) and is
        // not a dependent or unresolved name (WP-191 item 2, WP-176 SF2).
        if is_builtin_operator_entry(e) {
            continue;
        }
        // Fail closed on any entity-less entry that is neither `REF_DEPENDENT`
        // nor a well-formed `REF_BUILTIN` (e.g. a malformed `REF_BUILTIN` or an
        // unmapped flag): classify as `unresolved: true`, never silently treat
        // as a normal dependent name or crash.
        let unresolved = (e.flags & REF_UNRESOLVED != 0) || (e.flags & REF_DEPENDENT == 0);
        let key = (e.role, span_key(e.range), unresolved);
        if let Some(&idx) = seen.get(&key) {
            if !table.has_definition_set(out[idx].entry) && table.has_definition_set(id) {
                out[idx].entry = id;
            }
            continue;
        }
        seen.insert(key, out.len());
        out.push(DependentName {
            entry: id,
            role: e.role,
            name: e.range,
            enclosing: e.enclosing,
            unresolved,
        });
    }
    out
}

/// The name of every declaration that has an extent and a name written
/// as one identifier token (a destructor's is the identifier after `~`),
/// in unit order. A declaration without one (unnamed, an operator, a
/// conversion function, a literal operator) is absent; so are the rows that name another declaration
/// rather than declare a name (a using-directive's namespace, the enum of
/// `using enum`), a friend declaration's own row (the function or class
/// it declares has the same one), and the pattern of a template (it
/// shares the template's row).
pub fn decl_names(unit: &Unit<'_>) -> Vec<DeclName> {
    decl_names_in(unit, ORDER)
}

/// Whether declaration `d` has a row in the declaration-extent table, and
/// of which kind: read from the table for every row, those
/// [`decl_names`] leaves out included (a template's pattern, a friend
/// declaration's own row, an unnamed declaration, an operator, a
/// conversion function, a using-directive, a `using enum`). `None` when
/// `d` has no row (or the unit was parsed without `written`).
pub fn row(unit: &Unit<'_>, d: DeclId) -> Option<DeclNameKind> {
    let ast = unit.ast();
    ast.decl_extents.get(d)?;
    Some(decl_name_kind(ast, d, ast.decls.get(d).kind()))
}

fn decl_names_in(unit: &Unit<'_>, order: Order) -> Vec<DeclName> {
    let ast = unit.ast();
    let extents = &ast.decl_extents;
    let mut out = Vec::new();
    for (d, e) in extents.iter() {
        if !e.name.lo.is_valid() {
            continue;
        }
        let node = ast.decls.get(d);
        let kind = node.kind();
        if matches!(
            kind,
            DeclKind::UsingDirective
                | DeclKind::UsingEnum
                | DeclKind::Friend
                | DeclKind::FriendTemplate
                | DeclKind::LinkageSpec
                | DeclKind::Export
        ) {
            continue;
        }
        // The pattern of a template shares the template's rows (all of
        // them: since Kiln WP-2470 `iter` gives every row of a declaration
        // written more than once under one id, and `get` only the last).
        if let Some(t) = ast.described_template(d)
            && extents.shares(d, t)
        {
            continue;
        }
        let Some(ident) = identifier(unit, d) else { continue };
        let destructor = node.name().kind() == NameKind::Destructor;
        let Some(name) = identifier_span(unit, e.name, ident, destructor) else { continue };
        out.push(DeclName { decl: d, name, kind: decl_name_kind(ast, d, kind) });
    }
    out.sort_by(|a, b| order(unit, a.name, b.name));
    out
}

/// The identifier a declaration's name is written as: its own; a
/// constructor's or a destructor's class name; for an inheriting
/// constructor's using-declaration, the name its qualifier's last
/// component is written with; a deduction guide's template name. `None`
/// for an unnamed declaration and for a name that is not one identifier.
fn identifier<'r>(unit: &Unit<'r>, d: DeclId) -> Option<&'r str> {
    let ast = unit.ast();
    let name = ast.decls.get(d).name();
    let sym = match name.kind() {
        NameKind::Identifier => name.as_ident()?,
        // An inheriting constructor's using-declaration (`using A::A;`,
        // `using AT::AT;`, `using B<T>::B;`): Kiln names it as a
        // constructor of the class that declares it; what is written is
        // the name of the qualifier's last component as written (a
        // typedef's, an alias's, a template's), not the record it
        // resolves to.
        NameKind::Constructor
            if matches!(
                ast.decls.get(d).kind(),
                DeclKind::Using
                    | DeclKind::UnresolvedUsingValue
                    | DeclKind::UnresolvedUsingTypename
            ) =>
        {
            let nns = ast.using_qualifier(d)?;
            let Nns::Type { ty, .. } = ast.types.nns_view(nns) else { return None };
            written_type_name(ast, ty)?
        }
        NameKind::Constructor | NameKind::Destructor => match ast.names.view(name) {
            DeclNameView::Constructor(class) | DeclNameView::Destructor(class) => {
                let class = ast.types.as_record(QualType::unqual(class))?;
                ast.decls.get(class).name().as_ident()?
            }
            _ => return None,
        },
        NameKind::DeductionGuide => match ast.names.view(name) {
            DeclNameView::DeductionGuide(template) => ast.decls.get(template).name().as_ident()?,
            _ => return None,
        },
        NameKind::Operator | NameKind::Conversion | NameKind::LiteralOperator => return None,
    };
    let text = ast.symbols().as_str(sym);
    (!text.is_empty()).then_some(text)
}

/// For an inheriting constructor's using-declaration (`using A::A;`), whether
/// what is written is the name of a typedef or an alias of the class
/// (`using AT::AT;`): the reference the front end records there (role
/// `using-decl`) denotes the class's constructor all the same. `false` for
/// every other declaration.
pub fn inherits_through_alias(ast: &Ast, d: DeclId) -> bool {
    let node = ast.decls.get(d);
    if node.name().kind() != NameKind::Constructor || node.kind() != DeclKind::Using {
        return false;
    }
    let Some(nns) = ast.using_qualifier(d) else { return false };
    let Nns::Type { ty, .. } = ast.types.nns_view(nns) else { return false };
    let mut ty = ty;
    loop {
        match ast.types.view(ty.ty()) {
            TypeView::Typedef { .. } => return true,
            TypeView::Using { shadow, .. } => return is_alias(ast, ast.strip_shadow(shadow)),
            TypeView::Elaborated { named, .. } | TypeView::Paren(named) => ty = named,
            _ => return false,
        }
    }
}

fn is_alias(ast: &Ast, d: DeclId) -> bool {
    matches!(ast.decls.get(d).kind(), DeclKind::Typedef | DeclKind::TypeAlias)
}

/// The spans of the destructor names written with a typedef's or an alias's
/// name (`p->~Alias()`): the reference there denotes the class's destructor,
/// and its companion of role `type` (Kiln `spec/ast.md` §18.4) says which
/// type the token names.
pub fn destructors_by_alias(unit: &Unit<'_>) -> HashSet<(u32, u32)> {
    let ast = unit.ast();
    let table = &ast.written_refs;
    table
        .iter()
        .filter(|&(id, e)| {
            table.is_dtor_companion(id) && e.entity.is_some_and(|t| is_alias(ast, t))
        })
        .map(|(_, e)| span_key(e.range))
        .collect()
}

/// The constructors and destructors that friend declarations name
/// (`friend T::T();`, `friend T::~T();`), by where the name starts (Kiln's
/// `FriendForm::name_loc`, a destructor's at its `~`). Such a friend declares
/// nothing, so no row of [`decl_names`] gives its name, and the entry of the
/// written-reference table has no referent.
pub fn befriended_special_members(unit: &Unit<'_>) -> HashMap<u32, DeclId> {
    let ast = unit.ast();
    let mut out = HashMap::new();
    for fd in ast.decls.ids().filter(|&d| ast.decls.get(d).kind() == DeclKind::Friend) {
        let Some(row) = ast.friend_form(fd).row() else { continue };
        if matches!(row.kind(), FriendFormKind::Constructor | FriendFormKind::Destructor)
            && let FriendTarget::Decl(member) = friend_target(ast, fd)
        {
            out.insert(row.form().name_loc.to_raw(), member);
        }
    }
    out
}

/// The names of class friends that declare what they name
/// (`friend class X;`), by span: the entries of role `elaborated` that the
/// front end gives to a `Friend` whose name it looked up in the innermost
/// enclosing namespace alone ([namespace.memdef]/3; Kiln's
/// `FriendBindingRule::InnermostNamespace`, Kiln `spec/ast.md` §23.7). In a
/// unit that declares no such class before it, the same line is the class's
/// first declaration: no entry of the table, and a row of [`decl_names`].
///
/// Absent: a friend without a class-key (`friend X;`), a qualified one, and one
/// that names a class of an enclosing class, of an inline namespace or through
/// a using-declaration. None of them is the first declaration of that class in
/// any unit.
pub fn declaring_class_friends(unit: &Unit<'_>) -> HashSet<(u32, u32)> {
    let ast = unit.ast();
    let table = &ast.written_refs;
    table
        .iter()
        .filter(|&(id, e)| {
            e.role == Role::Elaborated
                && table.declared(id).is_some_and(|fd| {
                    if ast.decls.get(fd).kind() != DeclKind::Friend {
                        return false;
                    }
                    let binding = ast.friend_binding(fd);
                    binding.rule == FriendBindingRule::InnermostNamespace && binding.via.is_none()
                })
        })
        .map(|(_, e)| span_key(e.range))
        .collect()
}

/// The identifier type `ty` is written with, read from its sugar: a
/// typedef's or alias's name, the template's name of a template-id, a
/// class's or enumeration's name, a dependent name's identifier. `None`
/// for a type that is not written as one name.
fn written_type_name(ast: &Ast, ty: QualType) -> Option<Symbol> {
    let named = |d: DeclId| ast.decls.get(d).name().as_ident();
    match ast.types.view(ty.ty()) {
        TypeView::Typedef { decl, .. } => named(decl),
        TypeView::Using { shadow, .. } => named(shadow),
        TypeView::Record(d) | TypeView::Enum(d) | TypeView::TemplateTypeParm(d) => named(d),
        TypeView::InjectedClassName { pattern, .. } => named(pattern),
        TypeView::Elaborated { named: inner, .. } | TypeView::Paren(inner) => {
            written_type_name(ast, inner)
        }
        TypeView::TemplateSpecialization { name, .. } => written_template_name(ast, name),
        TypeView::DependentName { name, .. }
        | TypeView::DependentTemplateSpecialization { name, .. } => Some(name),
        _ => None,
    }
}

/// The identifier template name `n` is written with.
fn written_template_name(ast: &Ast, n: TemplateNameId) -> Option<Symbol> {
    match ast.types.template_name_view(n) {
        TemplateName::Template(d) | TemplateName::TemplateTemplateParm { decl: d, .. } => {
            ast.decls.get(d).name().as_ident()
        }
        TemplateName::Qualified { underlying, .. } => written_template_name(ast, underlying),
        TemplateName::DependentIdentifier { name, .. } => Some(name),
        _ => None,
    }
}

/// The span of the identifier `ident` in `name` (a declaration's
/// `DeclExtent::name`), the token as written: the token that starts at
/// `name.lo` when Kiln's lexer lexes it as the identifier `ident` (its
/// symbol: universal-character-names resolved, line splices removed) and
/// it ends at or before `name.hi` (`name` itself; or a specialisation's
/// template-id, `S<int>`, whose first token it is); for a destructor
/// (`~T`, `~ T`), the token after the `~` that starts `name`, when it is
/// the identifier `ident` and ends at `name.hi`. `None` otherwise: nothing
/// is guessed.
///
/// The identifier is compared as Kiln's symbol, not as the span's text,
/// so that a name written `caf\u00e9` or split by a line splice is
/// given with the span of its token; `slip_kiln::sites` refuses it
/// `not_plain` (its bytes are not its spelling). Before the WP-068
/// review such a declaration was left out without a word
/// (`spec/landed/edits/WP-067.md`, "Corrections").
fn identifier_span(unit: &Unit<'_>, name: Span, ident: &str, destructor: bool) -> Option<Span> {
    let symbols = unit.ast().symbols();
    let is_ident = |t: TokKind| matches!(t, TokKind::Identifier(s) if symbols.as_str(s) == ident);
    let (kind, lo, hi) = token_at(unit, name.lo)?;
    if lo != name.lo {
        return None;
    }
    if destructor {
        if kind != TokKind::Punct(Punct::Tilde) {
            return None;
        }
        let (kind, lo, end) = token_at(unit, hi)?;
        return (is_ident(kind) && end == name.hi).then_some(Span::new(lo, end));
    }
    (is_ident(kind) && hi.to_raw() <= name.hi.to_raw()).then_some(Span::new(lo, hi))
}

/// The first token at or after `at` (blanks, splices and comments
/// skipped) within `at`'s buffer or expansion entry, as Kiln's lexer lexes
/// where `at` is spelled: its kind and its two ends, as locations of
/// `at`'s buffer or entry. `None` for an invalid location, one spelled in
/// no file, at the end of the buffer, or when the token does not lie
/// within the entry.
fn token_at(unit: &Unit<'_>, at: Loc) -> Option<(TokKind, Loc, Loc)> {
    let sm = unit.sm();
    let spelled = if at.is_macro() { sm.spelling_loc(at) } else { at };
    if !spelled.is_valid() || spelled.is_macro() {
        return None;
    }
    let (file, pos) = sm.offset_of(spelled)?;
    let len = u32::try_from(sm.text(file).len()).ok()?;
    if pos >= len {
        return None;
    }
    let base = Loc::from_raw(spelled.to_raw() - pos);
    let mut lx =
        Lexer::new_in_range(sm, unit.ast().symbols(), file, pos..len, base, LexOptions::default());
    lx.set_mode(LexMode::Normal);
    let t = lx.next();
    if t.kind == TokKind::Eof {
        return None;
    }
    // From the spelling back to `at`'s buffer or entry, by distance.
    let move_to = |l: Loc| {
        let d = sm.same_entry_distance(spelled, l)?;
        let out = Loc::from_raw(at.to_raw().checked_add(d)?);
        sm.same_entry_distance(at, out).map(|_| out)
    };
    Some((t.kind, move_to(t.span.lo)?, move_to(t.span.hi)?))
}

/// What kind of declaration `d` is, as far as a rename must tell.
fn decl_name_kind(ast: &Ast, d: DeclId, kind: DeclKind) -> DeclNameKind {
    match kind {
        DeclKind::UsingDirective => return DeclNameKind::UsingDirective,
        DeclKind::UsingEnum => return DeclNameKind::UsingEnum,
        _ => {}
    }
    if matches!(
        kind,
        DeclKind::Using
            | DeclKind::UsingPack
            | DeclKind::UnresolvedUsingValue
            | DeclKind::UnresolvedUsingTypename
            | DeclKind::UnresolvedUsingIfExists
    ) {
        return DeclNameKind::UsingDeclaration;
    }
    let spec = ast
        .spec_info(d)
        .map(|(_, s)| s.kind)
        .or_else(|| ast.member_spec_info(d).map(|(_, m)| m.kind));
    match spec {
        Some(SpecKind::ExplicitSpecialization) => DeclNameKind::ExplicitSpecialisation,
        Some(
            SpecKind::ExplicitInstantiationDeclaration | SpecKind::ExplicitInstantiationDefinition,
        ) => DeclNameKind::ExplicitInstantiation,
        Some(SpecKind::Undeclared | SpecKind::ImplicitInstantiation) | None => {
            DeclNameKind::Declaration
        }
    }
}

/// The target of `Friend` `fd` as Kiln gave it at `4a83f6e3c`. Since Kiln
/// WP-3164 (`2af5deebd`, `kiln_sema/src/class/friend.rs`, the branch of a
/// special member friend matched per specialisation) a friend naming a
/// constructor, destructor or conversion function of a dependent class
/// (`friend A<T>::X::X();`) has the function type as its target and the
/// member it names as its `FriendForm` row's candidate; before, the member
/// was the target (`FriendTarget::Decl`). This gives the member again, so
/// that the digest's stream, key and name of the friend and every other
/// reader see what they saw at the old pin (WP-163, parity). Nothing else
/// of the row is read here; reading the form is WP-126's. Every reader of
/// a friend's target asks this, not `DeclArena::friend_target`.
///
/// # Panics
/// If `fd` is not a `Friend` (as `DeclArena::friend_target`).
pub fn friend_target(ast: &Ast, fd: DeclId) -> FriendTarget {
    let target = ast.decls.friend_target(fd);
    if let FriendTarget::Type { .. } = target
        && let Some(row) = ast.friend_form(fd).row()
        && matches!(
            row.kind(),
            FriendFormKind::Constructor | FriendFormKind::Destructor | FriendFormKind::Conversion
        )
        && row.has(FriendFormFlags::DEPENDENT)
        && let Some(member) = row.form().entity
    {
        return FriendTarget::Decl(member);
    }
    target
}

/// The origin of a referent (`spec/api.md` §5.5): for a specialisation of
/// a template (implicit, explicit, or explicitly instantiated) the
/// template; for a member of an instantiated class (a member function, a
/// field, an enumerator, a member template, …) the member of the
/// template it was instantiated from; for the pattern of a template (a
/// class, function, variable or alias template: the injected-class-name
/// `W` inside `template <class T> struct W`, a function template's call
/// to itself) the template, so that `W` and `W<T>` there have one origin.
/// For a partial specialisation of a class or variable template, the
/// template: its name token spells the template (`v<T*>`), and its key's
/// parent is the template's (`spec/digest.md` §3.4).
/// Repeated until none applies, so that a specialisation of a member
/// template of an instantiated class has the member template of the
/// class template as its origin. Anything else is its own origin. One
/// function, so that the rename, the host and the check cannot disagree
/// about it.
///
/// A friend declaration of an instantiated class is not taken to the
/// friend declaration of the pattern when that one does not define the
/// function: `spec/digest.md` §3.4 does not follow such a friend
/// (`spec/landed/digest/WP-103.md`, finding 2), and the function it
/// names is its own entity, so the origin of a call does not depend on
/// whether the class template was instantiated before it.
pub fn origin(unit: &Unit<'_>, referent: DeclId) -> DeclId {
    origin_in(unit.ast(), referent)
}

/// [`origin`] over the AST alone, for a reader that holds no [`Unit`] (the
/// digest's walk, `spec/digest.md` §8.2).
pub fn origin_in(ast: &Ast, referent: DeclId) -> DeclId {
    let mut d = referent;
    for _ in 0..ORIGIN_LIMIT {
        let next = match (ast.spec_info(d), ast.partial_spec_info(d)) {
            (Some((_, s)), _) => Some(s.template),
            (None, Some((_, p))) => Some(p.template),
            (None, None) => ast.described_template(d).or_else(|| {
                ast.instantiated_from(d).filter(|&p| {
                    ast.decls.get(p).misc().friend() == FriendKind::None
                        || ast.definition(p).is_some()
                })
            }),
        };
        match next {
            Some(n) if n != d => d = n,
            _ => break,
        }
    }
    d
}

/// Steps [`origin`] takes at most (each one leaves an instantiation for
/// what it was made from, so a chain is as long as templates are nested).
const ORIGIN_LIMIT: u32 = 256;

/// The start of the first component of the whole written name of entry
/// `e` (id `id`) and what leads it ([`Lead`]): the qualifier chain walked
/// to its end, and Kiln's record of the head's leading token. Each
/// qualifier precedes the entry it qualifies (Kiln `spec/ast.md` §18.2),
/// so the walk ends.
fn first_of(table: &WrittenRefs, id: WrittenRefId, e: &Entry) -> (Loc, Lead) {
    let (mut first, mut link, mut at) = (e.range.lo, e.qualifier.link(), id);
    loop {
        match link {
            QualLink::None => return (first, Lead::First),
            // A `decltype(...)::` or splice specifier has no entry (Kiln
            // WP-2828 links it as `Specifier`; at `4a83f6e3c` the link was
            // `None`): it ends the chain, as `WrittenRef::first` says.
            QualLink::Specifier => return (first, Lead::Specifier(table.specifier_lo(at))),
            QualLink::Global => return (first, Lead::Global(table.global_colon(at))),
            QualLink::Entry(q) if q.index() < at.index() => {
                let qe = table.get(q);
                first = qe.range.lo;
                link = qe.qualifier.link();
                at = q;
            }
            QualLink::Entry(_) => {
                debug_assert!(false, "a qualifier entry after the entry it qualifies");
                return (first, Lead::Unknown);
            }
        }
    }
}

/// Complete written expression name, including its recorded qualifier and lead.
pub fn expression_name_span(unit: &Unit<'_>, id: WrittenRefId) -> Option<Span> {
    let refs = &unit.ast().written_refs;
    let row = refs.get(id);
    if row.role != Role::Expr {
        return None;
    }
    Some(Span::new(lead_start(refs, id, row)?, row.range.hi))
}

fn lead_start(refs: &WrittenRefs, id: WrittenRefId, row: &Entry) -> Option<Loc> {
    let (first, lead) = first_of(refs, id, row);
    match lead {
        Lead::First => Some(first),
        Lead::Global(lo) | Lead::Specifier(lo) => lo,
        Lead::Unknown => None,
    }
}

/// [`WrittenRef::written_start`] of an entry that need not have a referent: the
/// first token of its whole written name, for an unqualified `~T` the `~`.
pub fn written_start_of(unit: &Unit<'_>, id: WrittenRefId) -> Option<Loc> {
    let refs = &unit.ast().written_refs;
    let row = refs.get(id);
    let start = lead_start(refs, id, row)?;
    Some(refs.tilde(id).filter(|_| start == row.range.lo).unwrap_or(start))
}

/// A span as a key of a set.
fn span_key(s: Span) -> (u32, u32) {
    (s.lo.to_raw(), s.hi.to_raw())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kiln::ast::written_refs::{REF_DEPENDENT, RefLookup, RefQualifier};

    fn entry(lo: u32, entity: Option<u32>, role: Role, qualifier: RefQualifier) -> Entry {
        let mut e = Entry {
            range: Span::new(Loc::from_raw(lo), Loc::from_raw(lo + 1)),
            entity: entity.map(DeclId::new),
            found: None,
            enclosing: Some(DeclId::new(1)),
            qualifier,
            role,
            flags: if entity.is_some() { 0 } else { REF_DEPENDENT },
            // Kiln WP-3933 (`would-be-dep`, #1090 `98d29b8f3`): none in these rows.
            extra_flags: 0,
            // Kiln WP-2130 (lookup provenance): what the other fields imply.
            how: RefLookup::None,
        };
        e.how = e.default_how();
        e
    }

    fn table(entries: &[Entry]) -> WrittenRefs {
        let mut t = WrittenRefs::default();
        t.set_on(true);
        for e in entries {
            t.push(*e);
        }
        t
    }

    // WP-067 scope 2: entries equal in role, range and referent are one,
    // WP-163: the roles Kiln records since WP-2820 F1 are left out of
    // every list, with a referent or without one, so a caller sees what it
    // saw at `4a83f6e3c`; every other role is kept.
    #[test]
    fn wp163_operator_and_ud_suffix_are_left_out() {
        let n = RefQualifier::NONE;
        let t = table(&[
            entry(10, Some(5), Role::Operator, n),
            entry(12, Some(6), Role::UdSuffix, n),
            entry(14, None, Role::Operator, n),
            entry(16, None, Role::UdSuffix, n),
            entry(18, Some(7), Role::Expr, n),
            entry(20, None, Role::Expr, n),
        ]);
        let refs: Vec<Role> = refs_of(&t, |_| false).iter().map(|r| r.role).collect();
        assert_eq!(refs, [Role::Expr]);
        let deps: Vec<Role> = dependents_of(&t).iter().map(|d| d.role).collect();
        assert_eq!(deps, [Role::Expr]);
        assert!(left_out(Role::Operator) && left_out(Role::UdSuffix));
        assert!(!left_out(Role::Expr) && !left_out(Role::Redecl) && !left_out(Role::Concept));
    }

    // the first kept; a different referent, role or range is another.
    #[test]
    fn wp067_equal_entries_are_one_reference() {
        let n = RefQualifier::NONE;
        let t = table(&[
            entry(10, Some(5), Role::Expr, n),
            entry(10, Some(5), Role::Expr, n),
            entry(10, Some(6), Role::Expr, n),
            entry(10, Some(5), Role::Member, n),
            entry(11, Some(5), Role::Expr, n),
            entry(10, Some(5), Role::Expr, n),
        ]);
        let got: Vec<(u32, u32, Role)> = refs_of(&t, |_| false)
            .iter()
            .map(|r| (r.name.lo.to_raw(), r.referent.index(), r.role))
            .collect();
        assert_eq!(
            got,
            [(10, 5, Role::Expr), (10, 6, Role::Expr), (10, 5, Role::Member), (11, 5, Role::Expr)]
        );
    }

    // WP-067 scope 3: entries without a referent, joined the same way;
    // the dependent and the unresolved are two.
    #[test]
    fn wp067_equal_dependent_entries_are_one() {
        let n = RefQualifier::NONE;
        let mut unresolved = entry(10, None, Role::Expr, n);
        unresolved.flags = REF_UNRESOLVED;
        let t = table(&[
            entry(10, None, Role::Expr, n),
            entry(10, None, Role::Expr, n),
            unresolved,
            entry(10, None, Role::Member, n),
            entry(10, Some(3), Role::Expr, n),
        ]);
        let got: Vec<(Role, bool)> =
            dependents_of(&t).iter().map(|d| (d.role, d.unresolved)).collect();
        assert_eq!(got, [(Role::Expr, false), (Role::Expr, true), (Role::Member, false)]);
        assert_eq!(refs_of(&t, |_| false).len(), 1);
    }

    // `first` and `global` walk the qualifier chain: `::a::b::f` and
    // `a::f`; `via_using` is a found using-shadow.
    #[test]
    fn wp067_first_walks_the_chain() {
        let mut t = WrittenRefs::default();
        t.set_on(true);
        let mut push = |e: Entry| RefQualifier::entry(t.push(e).expect("on"));
        let a = push(entry(10, Some(1), Role::Nns, RefQualifier::GLOBAL));
        let b = push(entry(20, Some(2), Role::Nns, a));
        let mut f = entry(30, Some(9), Role::Expr, b);
        f.found = Some(DeclId::new(8));
        push(f);
        let a2 = push(entry(40, Some(1), Role::Nns, RefQualifier::NONE));
        push(entry(50, Some(9), Role::Expr, a2));
        let got: Vec<(u32, u32, bool, bool)> = refs_of(&t, |d| d.index() == 8)
            .iter()
            .map(|r| (r.name.lo.to_raw(), r.first.to_raw(), r.global, r.via_using))
            .collect();
        assert_eq!(
            got,
            [
                (10, 10, true, false),
                (20, 10, true, false),
                (30, 10, true, true),
                (40, 40, false, false),
                (50, 40, false, false)
            ]
        );
    }

    // WP-191 item 2 (`REF_BUILTIN = 64`) & WP-176 SF2 (`all_dependent_names`):
    // a well-formed `REF_BUILTIN` operator entry makes no entity and is
    // excluded from both `refs_of` and `dependents_of_filtered` (including
    // `all_dependent_names`). Any unplaceable entity-less entry (malformed
    // `REF_BUILTIN` or missing `REF_DEPENDENT`) never panics and fails closed
    // with `unresolved == true`.
    #[test]
    fn wp191_ref_builtin_excluded_and_unplaceable_fails_closed() {
        let n = RefQualifier::NONE;
        let mut good_builtin = entry(10, None, Role::Operator, n);
        good_builtin.flags = REF_BUILTIN;
        good_builtin.how = RefLookup::Builtin;

        // Malformed: `REF_BUILTIN` on non-operator role.
        let mut bad_role_builtin = entry(20, None, Role::Expr, n);
        bad_role_builtin.flags = REF_BUILTIN;
        bad_role_builtin.how = RefLookup::Builtin;

        // Malformed: `REF_BUILTIN` with non-Builtin `how`.
        let mut bad_how_builtin = entry(30, None, Role::Operator, n);
        bad_how_builtin.flags = REF_BUILTIN;
        bad_how_builtin.how = RefLookup::Adl;

        // Unplaceable: no entity and neither `REF_DEPENDENT` nor `REF_BUILTIN`.
        let mut unplaceable = entry(40, None, Role::Expr, n);
        unplaceable.flags = 0;

        let t = table(&[good_builtin, bad_role_builtin, bad_how_builtin, unplaceable]);
        assert!(refs_of(&t, |_| false).is_empty(), "entity-less entries make no written refs");

        // `all_dependent_names` (`skip = |_| false`) must exclude the
        // well-formed `REF_BUILTIN` and fail closed (`unresolved = true`) on
        // every malformed / unplaceable entry.
        let all_deps: Vec<(u32, Role, bool)> = dependents_of_filtered(&t, |_| false)
            .iter()
            .map(|d| (d.name.lo.to_raw(), d.role, d.unresolved))
            .collect();
        assert_eq!(
            all_deps,
            [(20, Role::Expr, true), (30, Role::Operator, true), (40, Role::Expr, true)]
        );
        assert!(!left_out(Role::Label));
    }

    // Deduplication in `dependents_of_filtered`: when two dependent entries
    // share `(role, span, unresolved)` and only the later entry carries a
    // `found_at_definition` set, the kept entry upgrades to the one with it.
    #[test]
    fn dependents_of_upgrades_duplicate_entry_to_one_with_found_at_definition() {
        use kiln_ast::written_refs::FoundDecl;

        let mut t = WrittenRefs::default();
        t.set_on(true);
        let first = t.push(entry(10, None, Role::Expr, RefQualifier::NONE)).expect("first");
        let second = t.push(entry(10, None, Role::Expr, RefQualifier::NONE)).expect("second");
        let set = t.intern_found(
            &[FoundDecl { decl: DeclId::new(1), found: DeclId::new(1) }],
            RefLookup::Unqualified,
            0,
        );
        t.set_found(second, set);
        assert!(!t.has_definition_set(first));
        assert!(t.has_definition_set(second));

        let deps = dependents_of(&t);
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].entry, second);
    }
}
