//! Local entities (`spec/digest.md` §4.1, §4.3, `spec/digest-kinds.md`
//! §2.4, §10.4): the ordinals of local objects, the declarations walked in
//! place, local types and their owners, the numbering of an owner, the
//! units under a local type and `Ref::outer`.
//!
//! # Numbering an owner
//!
//! The number `n` of a local type's key `local(n)` is its position among
//! the local types its owner's stream declares. [`numbering`] finds it by
//! walking the owner's stream (`Walk::decl_stream` from the declaration
//! `units::write` reads) in **numbering mode** ([`numbering_mode`]): the
//! walk is the ordinary one, statement and expression walk included, but
//! `Walk::key`, `Walk::type_digest`, `Walk::write_ref` and `value::value`
//! return at once without reading or memoising anything, the stream is a
//! sink, and [`write_decl`] records instead of numbering: a local type or
//! local object whose owner is the one being numbered is appended to the
//! record, and the members of a local type are not entered. So the
//! numbering meets declarations in the order the walk does because it is
//! the walk: nothing the mode skips decides which child comes next (the
//! one order by keys, `members-other` of a local class, orders members,
//! whose streams the numbering does not enter).
//!
//! A numbering runs with the walk's depth counters at zero and puts them
//! back after: its result is a function of the owner alone, memoised once
//! per walk. A numbering never starts another (nothing that numbers runs
//! in the mode), so the stack holds at most one numbering on top of the
//! walk that asked for it (`lib.rs` "What bounds the stack"). A numbering
//! that reaches a depth limit is **cut**: every number asked of it is
//! [`TOO_DEEP`].

use std::collections::{HashMap, HashSet};

use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, Defaulted, LetData};
use slip_kiln::kiln::ast::expr::{ExprKind, NonOdrUse};
use slip_kiln::kiln::ast::lambda::{LambdaCapture, LambdaData, LambdaMangling};
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::types::{ArgView, TypeView};
use slip_kiln::kiln::ast::{DeclId, ExprId, LambdaId, QualType, StmtId};
use slip_model::Digest;
use slip_model::keys::Parent;

use crate::Cause;
use crate::keys::{KeyRes, Role, info};
use crate::stream::{FlagWord, Stream};
use crate::tables::{capture_default, capture_kind, walk_row};
use crate::walk::{TOO_DEEP, Walk, WorkStack};

/// A closure whose owner is a namespace, a class, an enumeration, the
/// translation unit, or a parameter linked to no function: no stream
/// numbers it (digest-kinds §10.4).
pub(crate) const CLOSURE_OWNER: Cause = Cause::Unsupported("local/closure-owner");
/// A declaration `Ast::closure_owner` answers, or a scope a local entity
/// is declared in, that §10.4 does not name.
pub(crate) const BAD_OWNER: Cause = Cause::Unaccounted("local/owner");
/// A local type the walk declares that its owner's numbering lacks or
/// has at another position.
pub(crate) const NUMBERING: Cause = Cause::Unaccounted("local/numbering");
/// A lambda-expression walked inside a key (digest §4.3).
pub(crate) const LAMBDA_IN_KEY: Cause = Cause::Unsupported("local/lambda-in-key");
/// A lambda-expression walked inside a type digest (digest §4.3).
pub(crate) const LAMBDA_IN_TYPE: Cause = Cause::Unsupported("local/lambda-in-type");
/// An entity a requires-expression's parameter scope declares: the
/// profile package's (WP-036), not an owner's.
pub(crate) const REQUIRES_SCOPE: Cause = Cause::Unsupported("local/requires-scope");
/// A function name a program reads (`__func__`) met while the stream's
/// local state is put aside ([`detached`]): the names around it are the
/// holder's, which a type memoised across units must not read.
pub(crate) const DETACHED_SCOPE_NAMES: Cause = Cause::Unsupported("local/detached-scope-names");
/// A numbering asked for after [`number_all`] (never, the pair tests
/// check).
pub(crate) const LATE: Cause = Cause::Unaccounted("local/late-numbering");
/// A numbering asked for while it is being computed: its owner's stream
/// source needs its own numbering.
pub(crate) const CYCLE: Cause = Cause::Unaccounted("local/numbering-cycle");
/// What a number asked for while numbering is (never: the mode returns
/// before anything asks).
pub(crate) const IN_NUMBERING: Cause = Cause::Unaccounted("local/in-numbering");
/// The parent a content-keyed owner's local types have inside the
/// owner's own content digest (digest §4.3): that owner, whose key is
/// the digest being computed.
const SELF_KEY: Digest = Digest(*b"slip/digest/local/content-self!!");
/// A local member whose deferred specification does not establish
/// that it was unneeded (a destructor or a member of a dependent or
/// invalid class, `decl.rs` `own_exception_spec`).
pub(crate) const DEFERRED_EXCEPTION_SPEC: Cause =
    Cause::Unsupported("local/deferred-exception-spec");
/// How far a chain of contexts or owners is followed.
const CHAIN_LIMIT: u32 = 4096;

/// What numbering an owner found (digest §4.3 "Numbering an owner"): its
/// local types and its local objects, each in order.
#[derive(Debug, Default)]
pub(crate) struct Numbering {
    /// The local types, by declaration (`Ast::first`).
    pub types: Vec<DeclId>,
    type_index: HashMap<DeclId, u64>,
    /// The local objects in the order of `Ref::outer`'s index: the
    /// variables an init-capture declares, then the parameters, then the
    /// others in the order the numbering meets their declarations.
    pub objects: Vec<DeclId>,
    object_index: HashMap<DeclId, u64>,
    /// No number is read from it: a depth limit was reached
    /// ([`TOO_DEEP`]), or it is the empty numbering of an owner that could
    /// not be numbered (a cycle, or one asked for after [`number_all`]:
    /// [`LATE`]).
    pub cut: Option<Cause>,
}

impl Numbering {
    /// The position of local type `t`.
    pub(crate) fn type_of(&self, t: DeclId) -> Result<u64, Cause> {
        if let Some(c) = self.cut {
            return Err(c);
        }
        self.type_index.get(&t).copied().ok_or(Cause::UndeclaredLocal)
    }

    /// The index of local object `d` (`Ref::outer`).
    pub(crate) fn object_of(&self, d: DeclId) -> Result<u64, Cause> {
        if let Some(c) = self.cut {
            return Err(c);
        }
        self.object_index.get(&d).copied().ok_or(Cause::UndeclaredLocal)
    }
}

/// The record a numbering builds while it walks; its owner is the mode.
#[derive(Debug, Default)]
struct Record {
    owner: Option<DeclId>,
    types: WorkStack<DeclId>,
    seen: HashSet<DeclId>,
    params: WorkStack<DeclId>,
    others: WorkStack<DeclId>,
    objects_seen: HashSet<DeclId>,
    /// The local type of an operand whose stream is being walked
    /// ([`LocalState::operand_types`]).
    operand: Option<DeclId>,
}

/// The walk's state for local entities: the memo of numberings and what
/// the numbering under way records.
#[derive(Debug, Default)]
pub(crate) struct LocalState {
    record: Record,
    numberings: crate::walk::FastMap<DeclId, Numbering>,
    /// First local type position of each instantiated default argument
    /// that follows types in the body or earlier arguments (zero if absent).
    default_starts: crate::walk::FastMap<(DeclId, u64), u64>,
    /// Owners whose numbering is being computed (an owner whose stream
    /// source needs a key that needs its own numbering).
    in_progress: crate::walk::FastSet<DeclId>,
    /// What [`numbering`] answers when it cannot number: cut.
    empty: Numbering,
    /// How many owners were numbered (computed, not read from the memo).
    pub numbered: u64,
    /// [`number_all`] has run: no numbering starts inside a unit's walk.
    sealed: bool,
    /// Numberings asked for after [`number_all`] (none: a test checks).
    pub late: u64,
    /// The local types that only an operand of their owner declares (a
    /// lambda in a written type or a template argument, digest §4.3 "A
    /// local type in an operand"), each to itself, and the owner's other
    /// local types their streams declare, each to the one around it.
    operand_types: crate::walk::FastMap<DeclId, DeclId>,
    /// How many type digests are being written ([`LAMBDA_IN_TYPE`]).
    pub in_type: u32,
    /// The template of each template parameter, built on first use.
    param_templates: Option<crate::walk::FastMap<DeclId, DeclId>>,
    /// How many keys were computed under [`SELF_KEY`]: a key, type or
    /// value computed while it grows is not memoised for other units.
    pub self_rooted: u64,
    /// The consteval block at each location, built with
    /// `param_templates`: `None` for a location two blocks share.
    blocks: crate::walk::FastMap<slip_kiln::kiln::source::Loc, Option<DeclId>>,
    /// [`unit_of`], memoised.
    units: crate::walk::FastMap<DeclId, Option<DeclId>>,
    /// Per function and Kiln local index, the one variable that has it, or
    /// `None` when several do ([`key_outer`]); built on first use.
    local_indices: Option<crate::walk::FastMap<(DeclId, u32), Option<DeclId>>>,
    /// Where the declarations with a `using-decl` row stand
    /// (`operands::unnamed_using_enum`).
    pub(crate) named_using_enums: Option<HashSet<slip_kiln::kiln::source::Loc>>,
    /// Per member function, the classes its noexcept-specifier first declares
    /// ([`crate::placed::by_signature`]); of [`number_all`].
    signature_types: crate::walk::FastMap<DeclId, Vec<DeclId>>,
    /// Tests only: each local type the walk declared in place, with its
    /// owner, in the order written.
    #[cfg(test)]
    pub written: Vec<(DeclId, DeclId)>,
}

/// The local state of the stream being written, put aside with the unit
/// (`Walk::take_unit`).
#[derive(Debug, Default)]
pub(crate) struct UnitLocals {
    /// The unit whose stream this is (`Ref::outer`): `None` for a stream
    /// that is no unit's own (a content digest).
    pub holder: Option<DeclId>,
    /// The content entity whose digest this stream is (`Walk::content_hash`),
    /// which has no holder: what `own_spelling::templated_at` asks of it.
    pub content: Option<DeclId>,
    /// The innermost declaration being written, for Kiln's ABI call evidence.
    pub call_owner: Option<DeclId>,
    /// The local types this stream declared: met again, `n` alone.
    written: crate::walk::FastSet<DeclId>,
    /// Per owner, the number the next local type it declares must have.
    next: crate::walk::FastMap<DeclId, u64>,
    /// The named local types whose streams are being written in place,
    /// outermost first ([`write_scope_names`]).
    pub(crate) scopes: WorkStack<DeclId>,
    /// How many generic lambdas' closure types are being written in
    /// place ([`lambda_expr`]): their bodies are templated whatever the
    /// holder is (`own_spelling::templated_at`).
    pub generic: u32,
    /// The state above is put aside ([`detached`]).
    pub detached: bool,
}

impl UnitLocals {
    /// Resets all fields for reuse in `Walk::unit_pool` (WP-210).
    /// The destructuring names every field, so one added to the struct
    /// fails to compile here until its reset is written.
    pub(crate) fn clear_for_pool(&mut self) {
        let UnitLocals { holder, content, call_owner, written, next, scopes, generic, detached } =
            self;
        *holder = None;
        *content = None;
        *call_owner = None;
        if written.capacity() > 64 {
            *written = crate::walk::FastSet::default();
        } else {
            written.clear();
        }
        if next.capacity() > 64 {
            *next = crate::walk::FastMap::default();
        } else {
            next.clear();
        }
        if scopes.capacity() > 64 {
            *scopes = WorkStack::empty();
        } else {
            scopes.clear();
        }
        *generic = 0;
        *detached = false;
    }
}

/// The numbering mode is on: what the mode skips returns at once.
pub(crate) fn numbering_mode(w: &Walk<'_>) -> bool {
    w.local.record.owner.is_some()
}

/// `d` is a closure type.
pub(crate) fn is_closure(w: &Walk<'_>, d: DeclId) -> bool {
    w.ast.decls.record(d).is_some_and(|r| r.lambda.is_some())
}

/// `d` is a local type (digest §4.3): a closure type, or a class or
/// enumeration declared in a scope whose declarations are local (a
/// function body; Kiln gives a local class the function as its context
/// whatever block declares it). A class nested in a local class is a
/// member of it, not a local type.
pub(crate) fn is_local_type(w: &Walk<'_>, d: DeclId) -> bool {
    let ast = w.ast;
    if is_closure(w, d) {
        return true;
    }
    let n = ast.decls.get(d);
    let kind = n.kind();
    if kind != DeclKind::CXXRecord && kind != DeclKind::Enum {
        return false;
    }
    n.ctx().is_some_and(|c| info(ast.decls.get(c).kind()).local_scope)
}

/// The owner of the local entity `d` (digest §4.3): the entity with a
/// key whose own stream holds its declaration. `None` when no stream
/// numbers it (digest-kinds §10.4).
pub(crate) fn owner(w: &Walk<'_>, d: DeclId) -> Option<DeclId> {
    owner_res(w, d).ok()
}

/// [`owner`], with the cause when there is none.
pub(crate) fn owner_res(w: &Walk<'_>, d: DeclId) -> Result<DeclId, Cause> {
    let ast = w.ast;
    if is_closure(w, d) {
        let r = ast.first(d);
        let Some(o) = ast.closure_owner(r) else { return Err(BAD_OWNER) };
        return closure_owner(w, r, o);
    }
    let Some(c) = ast.decls.get(d).ctx() else { return Err(BAD_OWNER) };
    scope_owner(w, c)
}

/// The owner of closure `r` whose `Ast::closure_owner` is `o`, taken to
/// the entity with a key (digest-kinds §10.4): a parameter's function, a
/// template parameter's template, and otherwise the declaration's entity
/// (the template of a pattern).
#[allow(clippy::match_same_arms, reason = "one arm per rule of §10.4")]
fn closure_owner(w: &Walk<'_>, r: DeclId, o: DeclId) -> Result<DeclId, Cause> {
    let ast = w.ast;
    let kind = ast.decls.get(o).kind();
    // A consteval block's lambda: owned by the block, a unit of its own.
    if let Some(b) = consteval_block(w, r, o) {
        return Ok(b);
    }
    match kind {
        DeclKind::ParmVar => match ast.decls.get(o).ctx() {
            Some(f) if info(ast.decls.get(f).kind()).function => Ok(w.entity(f)),
            Some(_) | None => Err(CLOSURE_OWNER),
        },
        DeclKind::TemplateTypeParm
        | DeclKind::NonTypeTemplateParm
        | DeclKind::TemplateTemplateParm => {
            param_template(w, o).map(|t| w.entity(t)).ok_or(CLOSURE_OWNER)
        }
        DeclKind::Field
        | DeclKind::Var
        | DeclKind::VarTemplateSpecialization
        | DeclKind::VarTemplatePartialSpecialization
        | DeclKind::TypeAlias
        | DeclKind::Typedef
        | DeclKind::Function
        | DeclKind::CXXMethod
        | DeclKind::CXXConstructor
        | DeclKind::CXXDestructor
        | DeclKind::CXXConversion
        | DeclKind::CXXDeductionGuide
        | DeclKind::Concept
        | DeclKind::FunctionTemplate
        | DeclKind::VarTemplate
        | DeclKind::TypeAliasTemplate
        | DeclKind::ClassTemplate => Ok(w.entity(o)),
        // A class is an owner only as the pattern a template head's
        // requires-clause belongs to (Kiln sets it); as the closure's
        // context it has no stream that numbers the closure.
        DeclKind::CXXRecord
        | DeclKind::ClassTemplateSpecialization
        | DeclKind::ClassTemplatePartialSpecialization => {
            let templated = ast.described_template(o).is_some()
                || kind == DeclKind::ClassTemplatePartialSpecialization;
            if templated && o != ast.closure_owner_default(r) {
                Ok(w.entity(o))
            } else {
                Err(CLOSURE_OWNER)
            }
        }
        DeclKind::TranslationUnit
        | DeclKind::Namespace
        | DeclKind::LinkageSpec
        | DeclKind::Export
        | DeclKind::Enum => Err(CLOSURE_OWNER),
        DeclKind::EnumConstant
        | DeclKind::IndirectField
        | DeclKind::Binding
        | DeclKind::Label
        | DeclKind::ContractResultName
        | DeclKind::StaticAssert
        | DeclKind::ConstevalBlock
        | DeclKind::LifetimeExtendedTemporary
        | DeclKind::Friend
        | DeclKind::AccessSpec
        | DeclKind::Empty
        | DeclKind::FileScopeAsm
        | DeclKind::NamespaceAlias
        | DeclKind::Using
        | DeclKind::UsingShadow
        | DeclKind::ConstructorUsingShadow
        | DeclKind::UnresolvedUsingValue
        | DeclKind::UnresolvedUsingTypename
        | DeclKind::UnresolvedUsingIfExists
        | DeclKind::UsingEnum
        | DeclKind::UsingDirective
        | DeclKind::UsingPack
        | DeclKind::FriendTemplate
        | DeclKind::ImplicitParam
        | DeclKind::ImplicitConceptSpecialization
        | DeclKind::BuiltinTemplate
        | DeclKind::RequiresExprBody
        | DeclKind::TemplateParamObject => Err(BAD_OWNER),
    }
}

/// The owner of what scope `c` declares (a local class or enumeration, a
/// local object): a function's entity (the call operator for a lambda's
/// body, the template of a pattern), or the variable, field or concept
/// whose initialiser holds it.
#[allow(clippy::match_same_arms, reason = "one arm per kind of scope")]
fn scope_owner(w: &Walk<'_>, c: DeclId) -> Result<DeclId, Cause> {
    let ast = w.ast;
    match ast.decls.get(c).kind() {
        DeclKind::Function
        | DeclKind::CXXMethod
        | DeclKind::CXXConstructor
        | DeclKind::CXXDestructor
        | DeclKind::CXXConversion
        | DeclKind::CXXDeductionGuide
        | DeclKind::Var
        | DeclKind::VarTemplateSpecialization
        | DeclKind::VarTemplatePartialSpecialization
        | DeclKind::Field
        | DeclKind::Concept => Ok(w.entity(c)),
        DeclKind::RequiresExprBody => Err(REQUIRES_SCOPE),
        DeclKind::TranslationUnit
        | DeclKind::Namespace
        | DeclKind::LinkageSpec
        | DeclKind::Export
        | DeclKind::CXXRecord
        | DeclKind::ClassTemplateSpecialization
        | DeclKind::ClassTemplatePartialSpecialization
        | DeclKind::Enum
        | DeclKind::EnumConstant
        | DeclKind::IndirectField
        | DeclKind::ParmVar
        | DeclKind::Binding
        | DeclKind::Label
        | DeclKind::ContractResultName
        | DeclKind::StaticAssert
        | DeclKind::ConstevalBlock
        | DeclKind::LifetimeExtendedTemporary
        | DeclKind::Friend
        | DeclKind::AccessSpec
        | DeclKind::Empty
        | DeclKind::FileScopeAsm
        | DeclKind::NamespaceAlias
        | DeclKind::Using
        | DeclKind::UsingShadow
        | DeclKind::ConstructorUsingShadow
        | DeclKind::UnresolvedUsingValue
        | DeclKind::UnresolvedUsingTypename
        | DeclKind::UnresolvedUsingIfExists
        | DeclKind::UsingEnum
        | DeclKind::UsingDirective
        | DeclKind::UsingPack
        | DeclKind::FriendTemplate
        | DeclKind::ImplicitParam
        | DeclKind::ImplicitConceptSpecialization
        | DeclKind::BuiltinTemplate
        | DeclKind::TemplateParamObject
        | DeclKind::Typedef
        | DeclKind::TypeAlias
        | DeclKind::FunctionTemplate
        | DeclKind::ClassTemplate
        | DeclKind::VarTemplate
        | DeclKind::TypeAliasTemplate
        | DeclKind::TemplateTypeParm
        | DeclKind::NonTypeTemplateParm
        | DeclKind::TemplateTemplateParm => Err(BAD_OWNER),
    }
}

/// The template whose head declares template parameter `p` (Kiln gives a
/// template parameter the template's context, not the template), from
/// the map [`param_templates`] builds.
pub(crate) fn param_template(w: &Walk<'_>, p: DeclId) -> Option<DeclId> {
    w.local.param_templates.as_ref().and_then(|m| m.get(&p).copied())
}

/// Builds the map [`param_template`] reads, once per walk, when the
/// first closure owned by a template parameter needs it.
pub(crate) fn param_templates(w: &mut Walk<'_>) {
    if w.local.param_templates.is_some() {
        return;
    }
    let ast = w.ast;
    let mut m = crate::walk::FastMap::default();
    let mut blocks = crate::walk::FastMap::default();
    for d in ast.decls.ids() {
        if crate::units::in_failed_substitution(ast, d) {
            continue;
        }
        if ast.decls.get(d).kind() == DeclKind::ConstevalBlock {
            blocks
                .entry(ast.decls.get(d).loc())
                .and_modify(|b: &mut Option<DeclId>| *b = None)
                .or_insert(Some(d));
        }
        let list = ast
            .template_info(d)
            .map(|i| i.params)
            .or_else(|| ast.partial_spec_info(d).map(|(_, i)| i.params));
        if let Some(l) = list {
            for x in ast.lists.iter::<DeclId>(ast.templates.param_list(l).params) {
                m.entry(x).or_insert(d);
            }
        }
    }
    w.local.param_templates = Some(m);
    w.local.blocks = blocks;
}

/// The consteval block whose synthesized lambda ([dcl.pre], P3289R1)
/// closure `r` is, when Kiln gives it the block's scope as its owner:
/// both of the lambda's brackets are at the block's `consteval`
/// (`Sema::consteval_block_closure`), and the block is in scope `o`.
#[allow(
    clippy::many_single_char_names,
    reason = "the names of digest-kinds: s stream, d declaration, e entity, n number, o owner, t type"
)]
fn consteval_block(w: &Walk<'_>, r: DeclId, o: DeclId) -> Option<DeclId> {
    let ast = w.ast;
    let l = ast.decls.record(r)?.lambda?;
    let data = ast.exprs.lambdas.get(l);
    if !data.lbracket.is_valid() || data.lbracket != data.rbracket {
        return None;
    }
    let b = (*w.local.blocks.get(&data.lbracket)?)?;
    (ast.decls.get(b).ctx() == Some(o) && !w.is_local(b)).then_some(b)
}

/// [`owner_res`], with what it needs built first.
fn owner_of(w: &mut Walk<'_>, d: DeclId) -> Result<DeclId, Cause> {
    if w.local.param_templates.is_none() && is_closure(w, d) {
        param_templates(w);
    }
    owner_res(w, d)
}

/// The parent of local type `e`'s key: its owner's key (digest §4.3).
pub(crate) fn local_parent(
    w: &mut Walk<'_>,
    e: DeclId,
) -> Result<(Parent, Option<Cause>), Option<Cause>> {
    let o = owner_of(w, e).map_err(Some)?;
    if w.content_in_progress.check(o) {
        // Inside the owner's own content digest, which is its key (a
        // consteval block's closure): the owner is `SELF_KEY`, which
        // means the unit being digested; what depends on it is not
        // memoised (`LocalState::self_rooted`).
        w.local.self_rooted += 1;
        return Ok((Parent::Unit(SELF_KEY), None));
    }
    match w.key(o) {
        KeyRes::Key { id, cause, .. } => Ok((Parent::Unit(id), cause)),
        KeyRes::None(c) => Err(Some(c.unwrap_or(BAD_OWNER))),
    }
}

/// What numbering `owner` found: its local types and its local objects,
/// each in order. Memoised in the walk.
pub(crate) fn numbering<'a>(w: &'a mut Walk<'_>, owner: DeclId) -> &'a Numbering {
    if !w.local.numberings.contains_key(&owner) {
        if w.local.sealed {
            // Not among the owners `number_all` numbered: never numbered
            // inside a unit's walk, where the stack holds that walk.
            w.local.late += 1;
            w.local.empty.cut = Some(LATE);
            return &w.local.empty;
        }
        if numbering_mode(w) || !w.local.in_progress.insert(owner) {
            // Never while numbering; a cycle through the owner's stream
            // source: nothing to number from.
            w.local.empty.cut = Some(CYCLE);
            return &w.local.empty;
        }
        let n = compute(w, owner);
        w.local.in_progress.remove(&owner);
        w.local.numberings.insert(owner, n);
    }
    &w.local.numberings[&owner]
}

/// Numbers, before any unit is written and outside every walk, each owner
/// a unit's walk can ask a number of: the owner of every local type; the
/// call operator of every closure (whose init-capture variables a
/// specialisation's body names by `Ref::outer`); and the owners whose
/// variables a specialisation names because Kiln shares a node of its
/// pattern with it (an expanded expansion statement's variable, a
/// lifetime-extended temporary's `extending`, an unevaluated local use). Then seals the memo: a
/// numbering is never started inside a unit's walk, so the stack holds
/// one walk's budget at most (`lib.rs` "What bounds the stack"). A
/// translation unit without such references or local types numbers nothing.
pub(crate) fn number_all(w: &mut Walk<'_>) {
    let ast = w.ast;
    for (f, t) in crate::placed::by_signature(ast) {
        let f = w.entity(f);
        w.local.signature_types.entry(f).or_default().push(t);
    }
    for d in ast.decls.ids() {
        if crate::units::in_failed_substitution(ast, d) {
            continue;
        }
        // The owner of the variable a lifetime-extended temporary extends,
        // when it is in a template: Kiln shares a non-dependent temporary
        // of a pattern's body with its instantiations (a range-`for` over
        // a prvalue), so a specialisation's resolved unit `definition`
        // names the pattern's variable by `Ref::outer` (`LetData`
        // `extending`, `decl_func::let_data`).
        if ast.decls.get(d).kind() == DeclKind::LifetimeExtendedTemporary
            && let Some(&LetData { extending, mangling_index: _, value: _ }) =
                ast.decls.lifetime_extended(d)
            && w.is_local(extending)
            && let Ok(o) = owner_of(w, ast.first(extending))
            && in_template(w, o)
        {
            let _ = numbering(w, o);
        }
        if ast.first(d) != d || !is_local_type(w, d) {
            continue;
        }
        if let Ok(o) = owner_of(w, d) {
            let _ = numbering(w, o);
        }
        let op = ast
            .decls
            .record(d)
            .and_then(|r| r.lambda)
            .and_then(|l| ast.exprs.lambdas.get(l).call_op);
        if let Some(op) = op {
            let e = w.entity(op);
            let _ = numbering(w, e);
        }
    }
    // The owner of the variable of each expanded expansion statement:
    // Kiln keeps the statement's pattern parts in an instantiated body
    // (`ExpansionData`), so the resolved unit `definition` of a function
    // template's specialisation names its pattern's variable by
    // `Ref::outer`, the pattern's template being its owner.
    for i in 1..=u32::try_from(ast.stmts.len()).unwrap_or(0) {
        let st = StmtId::new(i);
        if ast.stmts.get(st).kind() != StmtKind::CXXExpansionStmt
            || !ast.stmts.expansion_expanded(st)
        {
            continue;
        }
        let v = ast.stmts.expansion_data(st).decl;
        if let Ok(o) = owner_of(w, ast.first(v)) {
            let _ = numbering(w, o);
        }
    }
    // An instantiated type operand can still name a pattern local:
    // Kiln shares the non-dependent expression of e.g. decltype(V).
    // Reserve the actual target's owner before the seal. A direct
    // parameter already has an index without a numbering (direct_param).
    for x in crate::walk::all_exprs(ast) {
        let n = ast.exprs.get(x);
        if n.kind() == ExprKind::DeclRefExpr
            && ast.exprs.non_odr_use(x) == NonOdrUse::Unevaluated
            && let Some(d) = DeclId::try_new(n.a())
            && matches!(ast.decls.get(d).kind(), DeclKind::Var | DeclKind::Binding)
            && w.is_local(d)
            && !crate::units::in_failed_substitution(ast, d)
            && let Ok(o) = owner_of(w, ast.first(d))
            && in_template(w, o)
        {
            let _ = numbering(w, o);
        }
    }
    w.local.sealed = true;
    // The units it found among the local types, classified before as none.
    let units: Vec<DeclId> = w.local.operand_types.keys().copied().collect();
    for t in units {
        crate::units::forget_class(w, t);
    }
}

/// `o`, or a declaration on its semantic context chain, is a template, a
/// template's pattern or a partial specialisation: code whose
/// non-dependent nodes Kiln shares with the instantiations
/// ([`number_all`]). A chain that does not end within the bound counts as
/// one: numbering an owner no unit asks of costs a walk, never a number.
fn in_template(w: &Walk<'_>, o: DeclId) -> bool {
    let ast = w.ast;
    let templates = [
        DeclKind::ClassTemplate,
        DeclKind::FunctionTemplate,
        DeclKind::VarTemplate,
        DeclKind::ClassTemplatePartialSpecialization,
        DeclKind::VarTemplatePartialSpecialization,
    ];
    let mut c = Some(o);
    for _ in 0..CHAIN_LIMIT {
        let Some(x) = c else { return false };
        if templates.contains(&ast.decls.get(x).kind())
            || ast.described_template(x).is_some()
            || ast.partial_spec_info(x).is_some()
        {
            return true;
        }
        c = ast.decls.get(x).ctx();
    }
    true
}

/// Each instantiated default argument has fresh unit state but continues
/// its owner's local type sequence. Save the prefix in numbering mode and
/// start the ordinary declaration-order check at that position on replay.
pub(crate) fn start_default(w: &mut Walk<'_>, owner: DeclId, index: u64) {
    if numbering_mode(w) {
        let next = w.local.record.types.len() as u64;
        if next != 0 {
            w.local.default_starts.insert((owner, index), next);
        }
    } else if let Some(&next) = w.local.default_starts.get(&(owner, index)) {
        w.unit.local.next.insert(owner, next);
    }
}

/// Numbers `owner`: walks its stream in numbering mode.
fn compute(w: &mut Walk<'_>, owner: DeclId) -> Numbering {
    let ast = w.ast;
    w.local.numbered += 1;
    // The declaration the owner's stream is read from, as `units::write`
    // and `member` read it: found before the mode starts, since it may
    // need keys.
    let from = stream_source(w, owner);
    // The variables the owner's init-captures declare, if it is a call
    // operator: first in `Ref::outer`'s order (digest §4.3).
    let pattern = ast.template_info(owner).and_then(|i| i.pattern).unwrap_or(owner);
    let mut inits: Vec<DeclId> = Vec::new();
    if let Some(l) = ast.call_op_lambda(pattern) {
        for c in &ast.exprs.lambdas.get(l).captures {
            if let Some(v) = c.var
                && c.init
                && owner_res(w, v) == Ok(owner)
            {
                inits.push(ast.first(v));
            }
        }
    }
    let saved = w.take_unit();
    let (depth, max_depth, node_depth, in_key, in_type) =
        (w.depth, w.max_depth, w.node_depth, w.in_key, w.local.in_type);
    let (aborts, cycle_aborts, node_aborts, bytes) =
        (w.aborts, w.cycle_aborts, w.node_aborts, w.bytes);
    w.depth = 0;
    w.max_depth = 0;
    w.node_depth = 0;
    w.in_key = 0;
    w.local.in_type = 0;
    w.local.record = Record { owner: Some(owner), ..Record::default() };
    let mut sink = Stream::new();
    // The operands its operand unit walks (`operands.rs`, WP-156): the
    // local types and objects in them are the owner's too.
    crate::operands::begin(w, owner, Some(from));
    w.decl_stream(&mut sink, from, owner);
    crate::operands::number(w);
    // Then the streams of its units that hold what the own stream leaves
    // out (`demand::number_parts`).
    crate::demand::number_parts(w, &mut sink, owner);
    let record = std::mem::take(&mut w.local.record);
    let cut = (w.aborts != aborts).then_some(TOO_DEEP);
    w.unit = saved;
    w.depth = depth;
    w.max_depth = max_depth;
    w.node_depth = node_depth;
    w.in_key = in_key;
    w.local.in_type = in_type;
    // A numbering is a function of its owner: its own aborts do not stop
    // the memo of what asked for it, and it writes no bytes.
    w.aborts = aborts;
    w.cycle_aborts = cycle_aborts;
    w.node_aborts = node_aborts;
    w.bytes = bytes;
    let mut n = Numbering { cut, ..Numbering::default() };
    for (i, &t) in record.types.iter().enumerate() {
        n.type_index.insert(t, i as u64);
    }
    w.bump_local_steps(
        record
            .types
            .take_visits()
            .saturating_add(record.params.take_visits())
            .saturating_add(record.others.take_visits()),
    );
    n.types = record.types.into_vec();
    for d in inits.into_iter().chain(record.params.into_vec()).chain(record.others.into_vec()) {
        w.bump_local_steps(1);
        if let std::collections::hash_map::Entry::Vacant(v) = n.object_index.entry(d) {
            v.insert(n.objects.len() as u64);
            n.objects.push(d);
        }
    }
    n
}

/// The declaration the stream of entity `e` is read from, as
/// `units::write` reads a unit's: the canonical declaration of an entity
/// declared only by instantiations outside their classes, else
/// `units::read_decl`.
pub(crate) fn stream_source(w: &mut Walk<'_>, e: DeclId) -> DeclId {
    if crate::units::outside_only(w, e) {
        crate::units::canonical_decl(w, e)
    } else {
        crate::units::read_decl(w, e)
    }
}

/// `local(n)` of the local type `t`; `Err` with the cause when it has
/// no number (no owner, or its owner's numbering does not find it).
pub(crate) fn type_number(w: &mut Walk<'_>, t: DeclId) -> Result<u64, Cause> {
    if numbering_mode(w) {
        return Err(IN_NUMBERING);
    }
    let t = w.ast.first(t);
    let o = owner_of(w, t)?;
    numbering(w, o).type_of(t)
}

/// The classes `ds` a statement's node of the locating tree holds in place of
/// nodes of their own ([`crate::placed`]): the row, then each as
/// [`write_decl`] writes it. The tree writes the other local types in nodes,
/// so the order [`local_type`] checks starts at each.
pub(crate) fn write_placed(w: &mut Walk<'_>, s: &mut Stream, ds: &[DeclId]) {
    if ds.is_empty() {
        return;
    }
    s.uv(u64::from(walk_row::PLACED)).count(ds.len());
    for &d in ds {
        if let (Ok(n), Ok(o)) = (type_number(w, d), owner_res(w, d)) {
            let _ = w.unit.local.next.insert(o, n);
        }
        write_decl(w, s, d);
    }
}

/// The classes that the noexcept-specifier of function `f` first declares.
pub(crate) fn placed_in_signature(w: &mut Walk<'_>, f: DeclId) -> Vec<DeclId> {
    let f = w.entity(f);
    w.local.signature_types.get(&f).cloned().unwrap_or_default()
}

/// The number of local type `t` if its owner is numbered already (for
/// names: reads the memo, numbers nothing).
pub(crate) fn known_number(w: &Walk<'_>, t: DeclId) -> Option<(DeclId, u64)> {
    let t = w.ast.first(t);
    let o = owner_res(w, t).ok()?;
    let n = w.local.numberings.get(&o)?.type_of(t).ok()?;
    Some((o, n))
}

/// Local type `t` has no number: no owner, or its owner's numbering did
/// not find it. An owner that nothing numbered says neither, so `t` is
/// not numberless then (the count of the bodies must not excuse one).
pub(crate) fn numberless(w: &Walk<'_>, t: DeclId) -> bool {
    let t = w.ast.first(t);
    match owner_res(w, t) {
        Ok(o) => w.local.numberings.get(&o).is_some_and(|n| n.type_of(t).is_err()),
        Err(_) => true,
    }
}

/// The unit whose stream holds the declaration of the local entity `d`:
/// its owner, or the owner's own unit when the owner is written in
/// place.
pub(crate) fn unit_of(w: &mut Walk<'_>, d: DeclId) -> Option<DeclId> {
    let d = w.ast.first(d);
    if let Some(u) = w.local.units.get(&d) {
        return *u;
    }
    let u = find_unit(w, d);
    w.local.units.insert(d, u);
    u
}

fn find_unit(w: &mut Walk<'_>, d: DeclId) -> Option<DeclId> {
    let ast = w.ast;
    if let Some(u) = operand_home(w, d) {
        return Some(u);
    }
    let mut x = owner_of(w, d).ok()?;
    for _ in 0..CHAIN_LIMIT {
        if crate::units::unit_class(w, x).is_some() {
            return Some(x);
        }
        // Written in place: a member of a local type, or of a class
        // nested in one.
        let c = w.entity(ast.decls.get(x).ctx()?);
        if is_local_type(w, c) {
            if let Some(u) = operand_home(w, c) {
                return Some(u);
            }
            x = owner_of(w, c).ok()?;
        } else if ast.decls.record(c).is_some() && w.is_local(c) {
            x = c;
        } else {
            return None;
        }
    }
    None
}

/// The unit that holds local type `t` when an operand declares it
/// ([`LocalState::operand_types`]): `t` itself, or the one around it.
fn operand_home(w: &Walk<'_>, t: DeclId) -> Option<DeclId> {
    w.local.operand_types.get(&w.ast.first(t)).copied()
}

/// `t` is a local type that only an operand of its owner declares: a unit
/// of its own (digest §4.3 "A local type in an operand"). An operand unit
/// says what a lookup found, and a use of the type evaluates its bodies.
pub(crate) fn operand_type(w: &Walk<'_>, t: DeclId) -> bool {
    operand_home(w, t).is_some_and(|u| u == w.ast.first(t))
}

/// The unit that holds the declaration `d`, or where that is an operand's
/// local type ([`operand_type`]), a derived unit, the unit that declares it.
pub(crate) fn declaring_unit(w: &mut Walk<'_>, d: DeclId) -> Option<DeclId> {
    let mut u = crate::units::holding_unit(w, d)?;
    for _ in 0..CHAIN_LIMIT {
        if !operand_type(w, u) {
            return Some(u);
        }
        let owner = owner_of(w, u).ok()?;
        u = crate::units::holding_unit(w, owner)?;
    }
    None
}

/// The state of the unit of `e` before its stream, in both of its
/// writings: `e` holds it, and an operand's local type ([`operand_type`]),
/// which is a closure, leaves what [`local_type`] and [`lambda_expr`] leave
/// for one written in place. A type that a statement declares, the only one
/// with a name, is in the stream of what declares it.
pub(crate) fn begin_unit(w: &mut Walk<'_>, e: DeclId) {
    w.unit.local.holder = Some(e);
    if !operand_type(w, e) {
        return;
    }
    let t = w.ast.first(e);
    if let (Ok(o), Ok(n)) = (owner_of(w, t), type_number(w, t)) {
        w.unit.local.next.insert(o, n + 1);
    }
    if is_closure(w, t) && generic_closure(w, t) {
        w.unit.has_templated_stream = true;
        w.unit.local.generic += 1;
    }
}

/// `e` is an entity under a local type that is a derived unit all the
/// same (digest §4.3): a specialisation of a member template of a local
/// type (a generic lambda's call operator, conversion function or
/// invoker), an implicit member of a local class (a special member,
/// a closure's conversion function or invoker), which `units::unit_class`
/// makes a unit once defined or used, or a member defaulted on its first
/// declaration ([`defaulted_member`]). A closure's capture fields are not
/// units.
pub(crate) fn derived_under_local(w: &Walk<'_>, e: DeclId) -> bool {
    let ast = w.ast;
    let n = ast.decls.get(e);
    let kind = n.kind();
    if kind == DeclKind::Field || kind == DeclKind::IndirectField {
        return false;
    }
    let Some(c) = n.ctx() else { return false };
    if ast.decls.record(c).is_none() || !w.is_local(c) {
        return false;
    }
    ast.spec_info(e).is_some()
        || w.redecls(e).iter().all(|&x| ast.decls.get(x).has(DeclFlags::IMPLICIT))
        || defaulted_member(w, e)
}

/// `e` is a member of a local class explicitly defaulted on its first
/// declaration, in no pattern. Kiln makes its body when it is used, as an
/// implicit member's, so the stream that holds the class writes the
/// declaration with no body (`demand::definition_class`), and the member
/// is a derived unit whose `definition` holds it (digest §2.2 "Every body
/// is in at least one unit"). A unit used or not: what a reference to one of its
/// parameters is ([`outer`]) must not depend on a use (digest §1 rule 5).
/// In a pattern Kiln makes none: each instantiation's member has its own.
pub(crate) fn defaulted_member(w: &Walk<'_>, e: DeclId) -> bool {
    let ast = w.ast;
    let first = w.representative(e);
    let n = ast.decls.get(first);
    w.is_local(e)
        && n.ctx().is_some_and(|c| ast.decls.record(c).is_some())
        && !n.has(DeclFlags::DEPENDENT_CTX)
        && !n.has(DeclFlags::IMPLICIT)
        && ast.decls.function(first).is_some_and(|f| f.spec.defaulted() == Defaulted::Explicit)
}

/// The ordinal of a local entity of the unit being written: the next
/// one when the walk first meets it, by its declaration or by an earlier
/// reference (a `goto` before its label).
pub(crate) fn ordinal(w: &mut Walk<'_>, d: DeclId) -> u64 {
    let d = w.ast.first(d);
    if let Some(&n) = w.unit.locals.get(&d) {
        return n;
    }
    let n = w.unit.next_local;
    w.unit.next_local += 1;
    w.unit.locals.insert(d, n);
    n
}

/// What `Ref::outer` writes: the owner's key, the index, the key's cause.
pub(crate) type Outer = (Digest, u64, Option<Cause>);

/// What a reference to the local object `d` is in the stream being
/// written: `None` for `Ref::local` (the stream is its unit's, or no
/// unit's), else `Ref::outer`'s owner key, index and the key's cause
/// (digest §4.3 "Local objects of another unit").
pub(crate) fn outer(w: &mut Walk<'_>, d: DeclId) -> Option<Result<Outer, Cause>> {
    let holder = w.unit.local.holder?;
    let u = unit_of(w, d)?;
    if u == w.entity(holder) {
        return None;
    }
    let d = w.ast.first(d);
    let r = owner_of(w, d).and_then(|o| {
        let index = match direct_param(w, o, d) {
            Some(i) if w.local.sealed && !w.local.numberings.contains_key(&o) => i,
            Some(_) | None => numbering(w, o).object_of(d)?,
        };
        match w.key(o) {
            KeyRes::Key { id, cause, .. } => Ok((id, index, cause)),
            KeyRes::None(c) => Err(c.unwrap_or(BAD_OWNER)),
        }
    });
    Some(r)
}

/// `Ref::outer` in a key: the local object has no Kiln local index (a
/// label, an init-capture, a variable Kiln synthesised), or its owner is
/// not the function that numbers it (`spec/landed/digest/WP-354.md` "The form.").
pub(crate) const KEY_LOCAL_REF: Cause = Cause::Unaccounted("key/local-ref");
/// `Ref::outer` in a key: another variable of the same function has the
/// same Kiln local index (the copies of one variable a `template for`
/// expansion makes), so the index names no single entity.
pub(crate) const KEY_LOCAL_SHARED: Cause = Cause::Unaccounted("key/local-shared");

/// `Ref::outer`'s index form in a key: a variable, by `Ast::local_index`.
pub(crate) const KEY_LOCAL_VAR: u64 = 0;
/// A structured binding: its decomposition variable's `Ast::local_index`,
/// then its position among that variable's bindings.
pub(crate) const KEY_LOCAL_BINDING: u64 = 1;
/// A parameter of the function's own prototype: its `ParamData` index.
pub(crate) const KEY_LOCAL_PARAM: u64 = 2;

/// A reference to the local object `d` inside a key (digest §4.3 "Local
/// objects in a key", WP-354): `Ref::outer`, the key of `d`'s owner, then
/// the index form and the index Kiln gives `d` within the function that
/// declares it. A key is no unit's stream, so it uses no ordinal and no
/// numbering: Kiln's index is a function of the declaration alone, the
/// same in a pattern and its instantiations, so the key does not depend
/// on which unit asks for it. What Kiln gives no index is
/// [`KEY_LOCAL_REF`].
///
/// The form is still a reference to a local object, written only in a
/// key: a type that holds it is written with `Ref::local` or the body's
/// `Ref::outer` in a unit's stream. It raises `local_uses`, so such a
/// type is memoised for the key's computation alone (which runs with the
/// unit put aside), never in the parse-wide memo that a unit's stream
/// reads.
pub(crate) fn key_outer(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    w.unit.local_uses += 1;
    match key_local(w, d) {
        Ok((owner, form, index)) => match w.key(owner) {
            KeyRes::Key { id, cause, .. } => {
                s.uv(crate::refs::REF_OUTER).digest(&id).uv(form);
                for i in index {
                    s.uv(u64::from(i));
                }
                s.absorb(cause);
            }
            KeyRes::None(cause) => {
                s.uv(crate::refs::REF_NONE).indeterminate(cause.unwrap_or(BAD_OWNER));
            }
        },
        Err(cause) => {
            s.uv(crate::refs::REF_NONE).indeterminate(cause);
        }
    }
}

/// The owner, index form and Kiln index of the local object `d` in a key
/// ([`key_outer`]). The function Kiln numbers `d` in is `d`'s semantic
/// context (Kiln gives an index only to a variable whose context is the
/// function whose body declares it), and the owner is that function's
/// entity.
fn key_local(w: &mut Walk<'_>, d: DeclId) -> Result<(DeclId, u64, Vec<u32>), Cause> {
    let ast = w.ast;
    let d = ast.first(d);
    match ast.decls.get(d).kind() {
        DeclKind::Var => {
            let index = ast.local_index(d).ok_or(KEY_LOCAL_REF)?;
            let owner = indexed_by(w, d, index)?;
            Ok((owner, KEY_LOCAL_VAR, vec![index]))
        }
        DeclKind::Binding => {
            let decomp = ast.first(ast.decls.binding_decomp(d).ok_or(KEY_LOCAL_REF)?);
            let index = ast.local_index(decomp).ok_or(KEY_LOCAL_REF)?;
            let list = ast.decls.decomp_bindings(decomp).ok_or(KEY_LOCAL_REF)?;
            let pos = ast.lists.iter::<DeclId>(list).position(|b| ast.first(b) == d);
            let pos = pos.and_then(|p| u32::try_from(p).ok()).ok_or(KEY_LOCAL_REF)?;
            let owner = indexed_by(w, decomp, index)?;
            Ok((owner, KEY_LOCAL_BINDING, vec![index, pos]))
        }
        DeclKind::ParmVar => {
            let param = ast.decls.param(d).ok_or(KEY_LOCAL_REF)?;
            let func = ast.decls.get(d).ctx().ok_or(KEY_LOCAL_REF)?;
            if param.scope_depth() != 0 || !info(ast.decls.get(func).kind()).function {
                return Err(KEY_LOCAL_REF);
            }
            let owner = scope_owner(w, func).map_err(|_| KEY_LOCAL_REF)?;
            Ok((owner, KEY_LOCAL_PARAM, vec![u32::from(param.index)]))
        }
        _ => Err(KEY_LOCAL_REF),
    }
}

/// The owner of variable `var`, whose Kiln local index is `index`: the
/// entity of its context, a function. [`KEY_LOCAL_SHARED`] when another
/// variable of that function has the same index.
fn indexed_by(w: &mut Walk<'_>, var: DeclId, index: u32) -> Result<DeclId, Cause> {
    let ast = w.ast;
    let func = ast.decls.get(var).ctx().ok_or(KEY_LOCAL_REF)?;
    if !info(ast.decls.get(func).kind()).function {
        return Err(KEY_LOCAL_REF);
    }
    let map = w.local.local_indices.get_or_insert_with(|| {
        let mut by_index: crate::walk::FastMap<(DeclId, u32), Option<DeclId>> =
            crate::walk::FastMap::default();
        for decl in ast.decls.ids() {
            if ast.decls.get(decl).kind() != DeclKind::Var {
                continue;
            }
            let (Some(at), Some(ctx)) = (ast.local_index(decl), ast.decls.get(decl).ctx()) else {
                continue;
            };
            let first = ast.first(decl);
            by_index
                .entry((ctx, at))
                .and_modify(|one| *one = one.filter(|&other| other == first))
                .or_insert(Some(first));
        }
        by_index
    });
    if map.get(&(func, index)).copied().flatten() != Some(var) {
        return Err(KEY_LOCAL_SHARED);
    }
    scope_owner(w, func).map_err(|_| KEY_LOCAL_REF)
}

/// The index among `o`'s local objects of `d` when `d` is a parameter of
/// `o`'s own prototype and `o` is not a call operator: its position, since
/// no init-capture variable comes before it and the prototype is walked
/// before anything else that declares an object (digest §4.3). What a
/// specialisation's unit names of its pattern (a parameter, in an
/// expansion statement's pattern) without its owner numbered by
/// [`number_all`]: an owner without local types.
#[allow(
    clippy::many_single_char_names,
    reason = "the names of digest-kinds: s stream, d declaration, e entity, n number, o owner, t type"
)]
fn direct_param(w: &Walk<'_>, o: DeclId, d: DeclId) -> Option<u64> {
    let ast = w.ast;
    if ast.decls.get(d).kind() != DeclKind::ParmVar {
        return None;
    }
    let p = ast.decls.param(d)?;
    let f = ast.decls.get(d).ctx()?;
    if p.scope_depth() != 0
        || !info(ast.decls.get(f).kind()).function
        || ast.call_op_lambda(f).is_some()
        || scope_owner(w, f) != Ok(o)
    {
        return None;
    }
    Some(u64::from(p.index))
}

/// `d` is a using-declaration of a local class that is not dependent. Its
/// shadows are units and hold what it brings in, so it writes nothing.
pub(crate) fn has_shadow_units(w: &Walk<'_>, d: DeclId) -> bool {
    let decls = &w.ast.decls;
    let node = decls.get(d);
    node.kind() == DeclKind::Using
        && node.ctx().is_some_and(|c| decls.get(c).kind() == DeclKind::CXXRecord)
}

/// Declaration `d` that only makes names visible (§2.4): its kind, then
/// what it names. A using-directive, a namespace alias and a `using enum`
/// name the namespace or enumeration, through any alias; a using-declaration
/// the set it brings in, or where its qualifier is dependent the qualifier
/// and the name.
pub(crate) fn write_nominee(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    let kind = ast.decls.get(d).kind();
    if has_shadow_units(w, d) {
        return;
    }
    crate::nominee::note(w, d);
    s.tag(crate::tables::decl_kind::row(&kind));
    match kind {
        DeclKind::Using => using_targets(w, s, d),
        DeclKind::UnresolvedUsingValue | DeclKind::UnresolvedUsingTypename => {
            match ast.using_qualifier(d) {
                Some(qualifier) => {
                    // What its spelling holds beyond is `using_qualifier`'s.
                    w.spelling_off += 1;
                    w.write_canonical_nns(s, qualifier);
                    w.spelling_off -= 1;
                }
                None => {
                    s.indeterminate(Cause::Unaccounted("DeclNode/using-qualifier"));
                }
            }
            w.write_name(s, d);
        }
        _ => w.write_data_target(s, d, kind),
    }
}

/// The entities using-declaration `d` brings in (§2.4): in a block it has no
/// shadow units, so the unit it stands in compares them. A set, whose order
/// and repetitions mean nothing.
fn using_targets(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    let targets: Vec<DeclId> = ast
        .using_shadows(d)
        .map(|x| ast.strip_shadow(x))
        // `using_if_exists` that found nothing names nothing.
        .filter(|&t| ast.decls.get(t).kind() != DeclKind::UnresolvedUsingIfExists)
        .collect();
    if let &[target] = targets.as_slice() {
        // The same bytes; written straight, a finding can name the target.
        s.count(1);
        w.write_ref(s, target);
    } else {
        w.write_refs_sorted(s, &targets);
    }
}

/// `decl`: a declaration met inside a unit, walked in place (§2.4).
///
/// A variable, parameter, binding or label writes its ordinal and then
/// its stream (§5.1); a block-scope variable with linkage a `ref`, and a
/// block-scope function a `ref` and what its parameters hold; a
/// `static_assert`, a `consteval` block, a template parameter and a
/// lifetime-extended temporary their stream, with no ordinal (§9, §5.2
/// "parent"); a typedef or alias its ordinal and stream; a
/// using-declaration, using-directive, `using enum` or namespace alias what
/// it names; an empty declaration nothing. A local class, enumeration or
/// closure type its number and its stream ([`local_type`]); a member of one its key
/// and its stream ([`member`]). A kind §2.4 does not name is
/// `Unaccounted`.
#[allow(clippy::match_same_arms, reason = "one arm per rule of §2.4")]
pub(crate) fn write_decl(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    let kind = ast.decls.get(d).kind();
    match kind {
        DeclKind::Var if w.is_local_extern(d) => w.write_ref(s, d),
        DeclKind::Function => {
            w.write_ref(s, d);
            block_defaults(w, s, d);
        }
        DeclKind::Var
        | DeclKind::ParmVar
        | DeclKind::Binding
        | DeclKind::Label
        | DeclKind::ContractResultName => {
            if numbering_mode(w) {
                record_object(w, d, kind == DeclKind::ParmVar);
            }
            let n = ordinal(w, d);
            s.uv(n);
            w.decl_stream(s, d, ast.first(d));
        }
        DeclKind::StaticAssert
        | DeclKind::ConstevalBlock
        | DeclKind::TemplateTypeParm
        | DeclKind::NonTypeTemplateParm
        | DeclKind::TemplateTemplateParm
        | DeclKind::LifetimeExtendedTemporary => w.decl_stream(s, d, d),
        // Its aliased type, with what its spelling holds beyond the
        // profile (digest-kinds §4.4 "Spellings", rule 4): an unused
        // alias's lookup is still the function's.
        DeclKind::Typedef | DeclKind::TypeAlias => {
            // A site-9 row or an aligned type can name the alias itself.
            // Assign its identity here, before any use, so switching
            // between aliases of the same type changes the reference.
            s.uv(ordinal(w, d));
            w.decl_stream(s, d, d);
        }
        // What a qualifier or an enumeration's name holds as written
        // (digest-kinds §4.4 "Spellings", rule 11).
        DeclKind::Using => {
            crate::own_spelling::using_qualifier(w, s, d);
            write_nominee(w, s, d);
        }
        DeclKind::UnresolvedUsingValue | DeclKind::UnresolvedUsingTypename => {
            crate::own_spelling::using_qualifier(w, s, d);
            write_nominee(w, s, d);
        }
        DeclKind::NamespaceAlias | DeclKind::UsingDirective => write_nominee(w, s, d),
        DeclKind::UsingEnum => {
            write_nominee(w, s, d);
            crate::own_spelling::using_enum(w, s, d);
        }
        DeclKind::UsingShadow
        | DeclKind::ConstructorUsingShadow
        | DeclKind::UnresolvedUsingIfExists
        | DeclKind::Empty
        | DeclKind::AccessSpec => {}
        DeclKind::CXXRecord | DeclKind::Enum if is_local_type(w, d) => local_type(w, s, d),
        // What a local type's lists name: a member of a local class or of
        // a class nested in one, an enumerator of a local enumeration.
        DeclKind::CXXRecord
        | DeclKind::Enum
        | DeclKind::EnumConstant
        | DeclKind::Field
        | DeclKind::IndirectField
        | DeclKind::CXXMethod
        | DeclKind::CXXConstructor
        | DeclKind::CXXDestructor
        | DeclKind::CXXConversion
        | DeclKind::Friend
        | DeclKind::FunctionTemplate => member(w, s, d),
        DeclKind::UsingPack => unsupported(s, "DeclKind/UsingPack"),
        DeclKind::FriendTemplate => unsupported(s, "DeclKind/FriendTemplate"),
        DeclKind::ImplicitParam => unsupported(s, "DeclKind/ImplicitParam"),
        DeclKind::ImplicitConceptSpecialization => {
            unsupported(s, "DeclKind/ImplicitConceptSpecialization");
        }
        // Nothing of these is declared in a block (§5.2).
        DeclKind::TranslationUnit
        | DeclKind::Namespace
        | DeclKind::LinkageSpec
        | DeclKind::Export
        | DeclKind::FileScopeAsm
        | DeclKind::ClassTemplateSpecialization
        | DeclKind::ClassTemplatePartialSpecialization
        | DeclKind::CXXDeductionGuide
        | DeclKind::VarTemplateSpecialization
        | DeclKind::VarTemplatePartialSpecialization
        | DeclKind::ClassTemplate
        | DeclKind::VarTemplate
        | DeclKind::TypeAliasTemplate
        | DeclKind::Concept
        | DeclKind::BuiltinTemplate
        | DeclKind::RequiresExprBody
        | DeclKind::TemplateParamObject => {
            s.uv(0).indeterminate(NOT_IN_BLOCK);
        }
    }
}

/// While numbering: the local object `d`, if the owner being numbered
/// declares it.
fn record_object(w: &mut Walk<'_>, d: DeclId, param: bool) {
    let d = w.ast.first(d);
    let mine = w.local.record.owner.is_some_and(|o| owner_res(w, d) == Ok(o));
    if !mine || !w.local.record.objects_seen.insert(d) {
        return;
    }
    if param {
        w.local.record.params.push(d);
    } else {
        w.local.record.others.push(d);
    }
}

/// A local class, enumeration or closure type at its declaration
/// (digest-kinds §2.4): `uv` its number, then its stream, which holds
/// its members' through its lists; met again in the same stream, the
/// number alone. While numbering: recorded if the owner being numbered
/// declares it, and its stream walked, which enters none of its members.
#[allow(
    clippy::many_single_char_names,
    reason = "the names of digest-kinds: s stream, d declaration, e entity, n number, o owner, t type"
)]
fn local_type(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    w.bump_local_steps(1);
    let t = w.ast.first(d);
    if numbering_mode(w) {
        #[cfg(test)]
        if tests::RESCAN_TYPES.with(std::cell::Cell::get) {
            std::hint::black_box(w.local.record.types.iter().any(|&x| x == t));
        }
        w.bump_local_steps(w.local.record.types.take_visits());
        if !w.local.record.seen.insert(t) {
            return;
        }
        let mine = owner_of(w, t);
        // What the stream of an operand's local type declares is that
        // type's, not the operand's; its own operands are entries again.
        let writing = std::mem::take(&mut w.unit.operands.writing);
        let around = w.local.record.operand;
        if w.local.record.owner.is_some_and(|o| mine == Ok(o)) {
            w.local.record.types.push(t);
            if writing > 0 {
                w.local.operand_types.insert(t, t);
                w.local.record.operand = Some(t);
            } else if let Some(u) = around {
                w.local.operand_types.insert(t, u);
            }
        }
        let from = crate::units::read_decl(w, t);
        w.decl_stream(s, from, t);
        w.local.record.operand = around;
        w.unit.operands.writing = writing;
        return;
    }
    let n = match type_number(w, t) {
        Ok(n) => n,
        Err(Cause::UndeclaredLocal) => {
            // The walk declares it and its owner's numbering does not.
            s.uv(0).indeterminate(NUMBERING);
            w.hold_type(t);
            crate::nominee::note_unwritten(w, t);
            return;
        }
        Err(c) => {
            s.uv(0).indeterminate(c);
            w.hold_type(t);
            crate::nominee::note_unwritten(w, t);
            return;
        }
    };
    s.uv(n);
    if !w.unit.local.written.insert(t) {
        return;
    }
    // A unit of its own, which writes what the type is. The operand's type
    // entry has queued it.
    if w.unit.operands.writing > 0 && operand_type(w, t) {
        return;
    }
    if let Ok(o) = owner_res(w, t) {
        let next = w.unit.local.next.entry(o).or_insert(0);
        if *next != n {
            s.indeterminate(NUMBERING);
        }
        *next = n + 1;
        #[cfg(test)]
        w.local.written.push((o, t));
    }
    let from = crate::units::read_decl(w, t);
    let named = is_named_local(w, t);
    if named {
        w.unit.local.scopes.push(t);
    }
    // Its members' bodies (a closure's call operator, a local class's
    // member functions) are evaluation contexts of their own, also where
    // the type is written inside a constant expression (digest §9
    // "Defaults at a use"): a use of a default in them is not an operand
    // of the immediate invocation around the lambda-expression.
    let in_constant = std::mem::replace(&mut w.in_constant, 0);
    w.decl_stream(s, from, t);
    w.in_constant = in_constant;
    if named {
        w.unit.local.scopes.pop();
        w.bump_local_steps(w.unit.local.scopes.take_visits());
    }
}

/// `t` is a local class or enumeration with a name of its own (not a
/// closure, not unnamed): what a printed name shows of it.
pub(crate) fn is_named_local(w: &Walk<'_>, t: DeclId) -> bool {
    !is_closure(w, t) && !w.ast.decls.get(t).name().is_empty()
}

/// Runs `f` with the stream's local state put aside (WP-123): the
/// holder, the content entity, the local types it declared, the scopes
/// written in place and the generic lambdas around. What `f` writes then
/// reads nothing of the unit it is written for: a rule-11 check takes the
/// answer of a stream with no holder (`own_spelling::templated_at`), and
/// a function name a program reads, which would print the names around
/// the holder, is [`DETACHED_SCOPE_NAMES`]. A reference to a local object
/// of the unit still takes the unit's ordinal and raises `local_uses`
/// (`expr_dep::profile_local`): the unit's ordinals are not this state.
pub(crate) fn detached<R>(w: &mut Walk<'_>, f: impl FnOnce(&mut Walk<'_>) -> R) -> R {
    let saved = std::mem::take(&mut w.unit.local);
    w.unit.local.detached = true;
    let r = f(w);
    w.unit.local = saved;
    r
}

/// The names of the named local types around the code being written,
/// outermost first: those around the unit's entity (a unit under a local
/// type, such as a generic call operator's specialisation), then those
/// whose streams are being written in place. What a function name a
/// program reads (`__func__`, `__PRETTY_FUNCTION__`,
/// `source_location::function_name`) prints of them, and no rule maps,
/// since a local entity has no key (digest §4.3 "Names a program reads").
pub(crate) fn write_scope_names(w: &mut Walk<'_>, s: &mut Stream) {
    if w.unit.local.detached {
        s.count(0).indeterminate(DETACHED_SCOPE_NAMES);
        return;
    }
    let ast = w.ast;
    let mut around = Vec::new();
    let mut c = w.unit.local.holder.and_then(|h| ast.decls.get(h).ctx());
    for _ in 0..CHAIN_LIMIT {
        let Some(x) = c else { break };
        if !w.is_local(x) && !is_local_type(w, x) {
            break;
        }
        if is_local_type(w, x) && is_named_local(w, x) {
            around.push(x);
        }
        c = ast.decls.get(x).ctx();
    }
    around.reverse();
    let all: Vec<DeclId> = around.into_iter().chain(w.unit.local.scopes.iter().copied()).collect();
    w.bump_local_steps(w.unit.local.scopes.take_visits());
    s.count(all.len());
    for t in all {
        w.write_name(s, t);
    }
}

/// The names of the named local types around entity `d`, outermost
/// first: what a function name of `d` prints of them, and a reference to
/// `d` does not hold, since a local entity has no key (digest §9: they
/// are part of a name-derived value's identity, in both modes).
pub(crate) fn write_names_around(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    let mut around = Vec::new();
    let mut next = ast.decls.get(d).ctx();
    for _ in 0..CHAIN_LIMIT {
        let Some(x) = next else { break };
        if !w.is_local(x) && !is_local_type(w, x) {
            break;
        }
        if is_local_type(w, x) && is_named_local(w, x) {
            around.push(x);
        }
        next = ast.decls.get(x).ctx();
    }
    around.reverse();
    s.count(around.len());
    for t in around {
        w.write_name(s, t);
    }
}

/// The types a function's printed signature is made of
/// ([`write_signature_names`]): its pattern's parameter types and its own
/// and its pattern's declared types, with their sugar, and its template
/// arguments.
fn signature_types(w: &Walk<'_>, f: DeclId) -> Vec<QualType> {
    let ast = w.ast;
    let pattern = ast.function_pattern(f);
    let mut roots: Vec<QualType> = Vec::new();
    if let Some(fd) = ast.decls.function(pattern) {
        for p in ast.lists.iter::<DeclId>(fd.params) {
            roots.extend(ast.decls.get(p).ty());
        }
    }
    roots.extend(ast.decls.get(pattern).ty());
    roots.extend(ast.decls.get(f).ty());
    if let Some((_, si)) = ast.spec_info(f) {
        for a in ast.types.args(ast.types.canonical_args(si.args)) {
            if let ArgView::Type(t) = a.view() {
                roots.push(t);
            }
        }
    }
    roots
}

/// The names of the named local types, and of the block-scope aliases,
/// that the printed signature of function `f` mentions, in the order
/// met: what a pretty function name prints of them (Kiln's
/// `pretty_function`: the parameter types of the pattern and its return
/// type as written, the template arguments canonical) and no rule maps,
/// since a local entity has no key. Part of a pretty name's identity
/// beside [`write_names_around`] (digest §9; WP-115 item 5, H1). The
/// types are walked with their sugar, an alias's underlying type and a
/// type's canonical form included, so it may name more than is printed,
/// never less.
pub(crate) fn write_signature_names(w: &mut Walk<'_>, s: &mut Stream, f: DeclId) {
    let roots = signature_types(w, f);
    write_names_in(w, s, roots);
}

/// The names a reflection of type `q` can read, by the walk of
/// [`write_signature_names`] (digest §4.3 "Names a program reads").
pub(crate) fn write_reflected_names(w: &mut Walk<'_>, s: &mut Stream, q: QualType) {
    write_names_in(w, s, vec![q]);
}

/// The names of the named local types and block-scope aliases in `roots`.
#[allow(
    clippy::many_single_char_names,
    reason = "the names of digest-kinds: s stream, d declaration, q type"
)]
fn write_names_in(w: &mut Walk<'_>, s: &mut Stream, roots: Vec<QualType>) {
    let ast = w.ast;
    let mut found: Vec<DeclId> = Vec::new();
    let mut seen: HashSet<QualType> = HashSet::new();
    let mut stack: Vec<QualType> = roots.into_iter().rev().collect();
    let mut steps = 0u32;
    let mut cut = false;
    let add = |w: &Walk<'_>, found: &mut Vec<DeclId>, d: DeclId| {
        let d = w.ast.first(d);
        if !found.contains(&d) {
            found.push(d);
        }
    };
    while let Some(q) = stack.pop() {
        if !seen.insert(q) {
            continue;
        }
        steps += 1;
        if steps > CHAIN_LIMIT {
            cut = true;
            break;
        }
        let canon = ast.types.canonical(q);
        if canon != q {
            stack.push(canon);
        }
        match ast.types.view(q.ty()) {
            TypeView::Typedef { decl, underlying } => {
                if w.is_local(decl) {
                    add(w, &mut found, decl);
                }
                stack.push(underlying);
            }
            TypeView::Using { shadow: _, underlying }
            | TypeView::Elaborated { keyword: _, nns: _, named: underlying }
            | TypeView::Pointer(underlying)
            | TypeView::LValueRef(underlying)
            | TypeView::RValueRef(underlying)
            | TypeView::IncompleteArray(underlying)
            | TypeView::Paren(underlying)
            | TypeView::Complex(underlying)
            | TypeView::Atomic(underlying) => stack.push(underlying),
            TypeView::MemberPointer { pointee, class } => {
                stack.push(QualType::unqual(class));
                stack.push(pointee);
            }
            TypeView::ConstantArray(a) => stack.push(a.elem),
            TypeView::Function(p) => {
                for &t in ast.types.params(&p).iter().rev() {
                    stack.push(t);
                }
                stack.push(p.ret());
            }
            TypeView::Record(d) | TypeView::Enum(d) => {
                // Around it, outermost first, then itself.
                let mut chain = Vec::new();
                let mut x = Some(ast.first(d));
                for _ in 0..CHAIN_LIMIT {
                    let Some(y) = x else { break };
                    if is_local_type(w, y) && is_named_local(w, y) {
                        chain.push(y);
                    } else if !w.is_local(y) && !is_local_type(w, y) {
                        break;
                    }
                    x = ast.decls.get(y).ctx();
                }
                for t in chain.into_iter().rev() {
                    add(w, &mut found, t);
                }
                if let Some((_, si)) = ast.spec_info(d) {
                    for a in ast.types.args(ast.types.canonical_args(si.args)).iter().rev() {
                        if let ArgView::Type(t) = a.view() {
                            stack.push(t);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    s.count(found.len());
    for t in found {
        w.write_name(s, t);
    }
    if cut {
        s.indeterminate(TOO_DEEP);
    }
}

/// The names of the named local types the type `q` mentions (itself, a
/// pointee, an element, a parameter or return type, a template argument),
/// each with the named local types around it, outermost first, in the
/// order met: what `typeid(q).name()` prints of them (digest §4.3 "Names
/// a program reads").
#[allow(
    clippy::many_single_char_names,
    reason = "the names of digest-kinds: s stream, d declaration, e entity, n number, o owner, t type"
)]
pub(crate) fn write_type_names(w: &mut Walk<'_>, s: &mut Stream, q: QualType) {
    let ast = w.ast;
    let mut found: Vec<DeclId> = Vec::new();
    let mut stack = vec![ast.types.canonical(q)];
    let mut steps = 0u32;
    let mut cut = false;
    while let Some(q) = stack.pop() {
        steps += 1;
        if steps > CHAIN_LIMIT {
            cut = true;
            break;
        }
        match ast.types.view(q.ty()) {
            TypeView::Pointer(p)
            | TypeView::LValueRef(p)
            | TypeView::RValueRef(p)
            | TypeView::IncompleteArray(p)
            | TypeView::Paren(p)
            | TypeView::Complex(p)
            | TypeView::Atomic(p) => stack.push(ast.types.canonical(p)),
            TypeView::MemberPointer { pointee, class } => {
                stack.push(QualType::unqual(class));
                stack.push(ast.types.canonical(pointee));
            }
            TypeView::ConstantArray(a) => stack.push(ast.types.canonical(a.elem)),
            TypeView::Function(p) => {
                for &t in ast.types.params(&p).iter().rev() {
                    stack.push(ast.types.canonical(t));
                }
                stack.push(ast.types.canonical(p.ret()));
            }
            TypeView::Record(d) | TypeView::Enum(d) => {
                let d = ast.first(d);
                // Around it, outermost first, then itself.
                let mut chain = Vec::new();
                let mut x = Some(d);
                for _ in 0..CHAIN_LIMIT {
                    let Some(y) = x else { break };
                    if is_local_type(w, y) && is_named_local(w, y) {
                        chain.push(ast.first(y));
                    } else if !w.is_local(y) && !is_local_type(w, y) {
                        break;
                    }
                    x = ast.decls.get(y).ctx();
                }
                for t in chain.into_iter().rev() {
                    if !found.contains(&t) {
                        found.push(t);
                    }
                }
                if let Some((_, si)) = ast.spec_info(d) {
                    let args: Vec<QualType> = ast
                        .types
                        .args(ast.types.canonical_args(si.args))
                        .iter()
                        .filter_map(|a| match a.view() {
                            ArgView::Type(t) => Some(ast.types.canonical(t)),
                            _ => None,
                        })
                        .collect();
                    for t in args.into_iter().rev() {
                        stack.push(t);
                    }
                }
            }
            _ => {}
        }
    }
    s.count(found.len());
    for t in found {
        w.write_name(s, t);
    }
    if cut {
        s.indeterminate(TOO_DEEP);
    }
}

/// A member of a local type written in place (digest §4.3: it has an
/// ordinary key under the type): its key, then its stream (§5.1); a
/// member keyed by content its key alone, which holds its digest. While
/// numbering, nothing: the numbering does not enter a local type's
/// members.
fn member(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    if numbering_mode(w) {
        call_op_prototype(w, d);
        // The operands of its signature, which the writing walk gives the
        // operand unit of the unit being written (WP-156): a lambda in
        // them is the owner's (a closure's call operator's `noexcept`).
        let e = w.entity(d);
        if let Role::Entity(_) = info(w.ast.decls.get(e).kind()).role {
            crate::operands::member(w, e);
        }
        return;
    }
    let e = w.entity(d);
    match info(w.ast.decls.get(e).kind()).role {
        Role::Entity(_) => {
            w.write_key(s, e);
            let from = stream_source(w, e);
            // Rule 1 of the mark "emitted unreferenced" (WP-155).
            crate::emitted::in_place(w, e);
            w.decl_stream(s, from, e);
        }
        Role::Content(_) => w.write_key(s, e),
        Role::Nothing
        | Role::Transparent
        | Role::Root
        | Role::Local
        | Role::InParent
        | Role::Unsupported(_) => {
            s.uv(0).indeterminate(Cause::Unaccounted("local/member"));
        }
    }
}

/// While numbering, at member `d` of a local type: if `d` is a closure's
/// call operator (or its template), what of its prototype Kiln gives the
/// owner of the closure rather than the call operator (digest §4.3): its
/// parameters' default arguments, walked as its stream walks them. Its
/// body is the call operator's own; a lambda in its trailing
/// requires-clause is in its key (`LAMBDA_IN_KEY`), and one in a
/// noexcept operand is the operand unit's (`operands::member`).
fn call_op_prototype(w: &mut Walk<'_>, d: DeclId) {
    let ast = w.ast;
    let f = match ast.decls.get(d).kind() {
        DeclKind::FunctionTemplate => match ast.template_info(d).and_then(|i| i.pattern) {
            Some(f) => f,
            None => return,
        },
        DeclKind::CXXMethod => d,
        _ => return,
    };
    if ast.call_op_lambda(f).is_none() {
        return;
    }
    let params: Vec<DeclId> = ast
        .decls
        .function(f)
        .map(|x| ast.lists.iter::<DeclId>(x.params).collect())
        .unwrap_or_default();
    let mut scratch = Stream::new();
    for p in params {
        let (_, default) = crate::decl_func::written_default(w, p);
        crate::expr::child_opt(w, &mut scratch, default);
    }
}

/// A kind Kiln does not build (`Unsupported("<short name>/<row>")`).
fn unsupported(s: &mut Stream, row: &'static str) {
    s.uv(0).indeterminate(Cause::Unsupported(row));
}

/// What the parameters of a block-scope function declaration `d` hold,
/// after its `ref`: `count`, then per parameter one `child?`, its default
/// argument, and its attributes and annotations (`attrs::own_attrs`).
/// They are that declaration's own ([dcl.fct.default]/4), which the
/// entity's unit leaves out (`spec/landed/digest-kinds/WP-026.md` and
/// `WP-100.md`, additions to §2.4).
fn block_defaults(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    let params: Vec<DeclId> = ast
        .decls
        .function(d)
        .map(|f| ast.lists.iter::<DeclId>(f.params).collect())
        .unwrap_or_default();
    s.count(params.len());
    for p in params {
        let default = ast.decls.param(p).and_then(|x| x.default_arg);
        if let Some(x) = default {
            w.hold_expr(x);
        }
        crate::expr::child_opt(w, s, default);
        // Its attributes and annotations, which are not the entity's
        // either (`spec/landed/digest-kinds/WP-100.md`).
        crate::attrs::own_attrs(w, s, p);
    }
}

/// A declaration `decl` met that §2.4 does not say can be in a block.
const NOT_IN_BLOCK: Cause = Cause::Unaccounted("decl/kind");

/// `LambdaExpr` (digest-kinds §7, row `LambdaExpr.a`): the closure type,
/// by `decl` (§2.4). Inside a key or a type digest the lambda-expression
/// makes what holds it indeterminate instead (digest §4.3).
pub(crate) fn lambda_expr(w: &mut Walk<'_>, s: &mut Stream, e: ExprId) {
    let n = crate::expr::node(w, e);
    crate::expr::check_bits(s, &n, 0, Cause::Unaccounted("ExprNode/LambdaExpr.bits"));
    crate::expr::check_aux(s, &n, 0, Cause::Unaccounted("ExprNode/LambdaExpr.aux"));
    if n.b != 0 {
        s.indeterminate(Cause::Unaccounted("ExprNode/LambdaExpr.b"));
    }
    let closure = LambdaId::try_new(n.a)
        .filter(|l| l.index() as usize <= w.ast.exprs.lambdas.len())
        .map(|l| w.ast.exprs.lambdas.get(l).closure);
    let Some(closure) = closure else {
        s.uv(0).indeterminate(Cause::Unaccounted("ExprNode/LambdaExpr.a"));
        return;
    };
    if w.in_key > 0 {
        s.uv(0).indeterminate(LAMBDA_IN_KEY);
        return;
    }
    if w.local.in_type > 0 {
        s.uv(0).indeterminate(LAMBDA_IN_TYPE);
        return;
    }
    let generic = generic_closure(w, closure);
    if generic {
        w.unit.has_templated_stream = true;
    }
    w.unit.local.generic += u32::from(generic);
    write_decl(w, s, closure);
    w.unit.local.generic -= u32::from(generic);
}

/// `t` is the closure type of a generic lambda, or of one whose call
/// operator Kiln does not say.
fn generic_closure(w: &Walk<'_>, t: DeclId) -> bool {
    let ast = w.ast;
    ast.decls
        .record(t)
        .and_then(|r| r.lambda)
        .filter(|l| l.index() as usize <= ast.exprs.lambdas.len())
        .and_then(|l| ast.exprs.lambdas.get(l).call_op)
        .is_none_or(|op| ast.described_template(op).is_some())
}

/// `record LambdaData` (§10.4): the `lambda` row of a closure type's
/// `RecordData`.
pub(crate) fn lambda_data(w: &mut Walk<'_>, s: &mut Stream, l: LambdaId) {
    let ast = w.ast;
    if l.index() as usize > ast.exprs.lambdas.len() {
        s.uv(0).indeterminate(Cause::Unaccounted("LambdaData/missing"));
        return;
    }
    let LambdaData {
        closure: _,
        call_op: _,
        default,
        default_loc: _,
        ref captures,
        inits,
        body: _,
        lbracket: _,
        rbracket: _,
        explicit_params: _,
        explicit_result,
        mutable,
        mangling,
    } = *ast.exprs.lambdas.get(l);
    // default
    s.tag(capture_default::row(&default));
    // captures: record LambdaCapture*, in closure member order.
    s.count(captures.len());
    for c in captures {
        let LambdaCapture { kind, var, field, loc: _, ellipsis, implicit, init } = *c;
        s.tag(capture_kind::row(&kind));
        w.write_ref_opt(s, var);
        w.write_ref_opt(s, field);
        // ellipsis-present, implicit, init; `ellipsis-position` is out.
        s.flags(FlagWord::new().bit(ellipsis.is_valid()).bit(implicit).bit(init));
    }
    // inits: child*?
    s.opt(inits.is_some());
    if let Some(list) = inits {
        let es: Vec<ExprId> = ast.lists.iter::<ExprId>(list).collect();
        for &x in &es {
            w.hold_expr(x);
        }
        crate::expr::children(w, s, &es);
    }
    // explicit_result, mutable: one flag word.
    s.flags(FlagWord::new().bit(explicit_result).bit(mutable));
    // mangling: record LambdaMangling.
    let LambdaMangling { number, context } = mangling;
    s.uv(u64::from(number));
    w.write_ref_opt(s, context);
}

#[cfg(test)]
#[allow(
    clippy::many_single_char_names,
    reason = "the names of digest-kinds: s stream, d declaration, e entity, n number, o owner, t type"
)]
mod tests {
    use std::fmt::Write as _;

    use slip_kiln::kiln::ast::QualType;
    use slip_kiln::kiln::ast::decl::{DeclKind, FriendTarget};

    use crate::decl_func::tests::{named, of_kind, with_walk};
    use crate::keys::KeyRes;
    use crate::stream::Stream;

    fn write(w: &mut Walk<'_>, d: DeclId) -> Stream {
        let mut s = Stream::new();
        super::write_decl(w, &mut s, d);
        s
    }

    // digest-kinds §2.4, digest §4.3: a parameter writes its ordinal, the
    // next one, then its stream.
    #[test]
    fn a_parameter_writes_its_ordinal_first() {
        with_walk("void f(int a, int b);", |w| {
            let a = named(w, "a", DeclKind::ParmVar)[0];
            let b = named(w, "b", DeclKind::ParmVar)[0];
            let sa = write(w, a);
            let sb = write(w, b);
            assert_eq!(sa.as_bytes()[0], 0);
            assert_eq!(sb.as_bytes()[0], 1);
            assert_eq!(sa.as_bytes()[1..], sb.as_bytes()[1..]);
            // Met again, the same ordinal.
            assert_eq!(write(w, a).as_bytes(), sa.as_bytes());
        });
    }

    // WP-540. The definition and every use must agree on one ordinal,
    // including when the aliases have the same canonical type.
    #[test]
    fn wp540_alias_references_use_the_declaration_ordinal_only_in_its_unit() {
        with_walk("void f() { typedef int A; using B = int; }", |w| {
            let a = named(w, "A", DeclKind::Typedef)[0];
            let b = named(w, "B", DeclKind::TypeAlias)[0];
            let first = write(w, a);
            let second = write(w, b);
            assert_eq!(first.as_bytes()[0], 0);
            assert_eq!(second.as_bytes()[0], 1);
            assert_eq!(&first.as_bytes()[1..], &second.as_bytes()[1..]);
            for (entity, n) in [(b, 1), (a, 0), (b, 1)] {
                let uses = w.unit.local_uses;
                let mut r = Stream::new();
                w.write_ref(&mut r, entity);
                assert_eq!(r.cause(), None);
                assert_eq!(r.as_bytes(), &[crate::refs::REF_LOCAL as u8, n]);
                assert_eq!(w.unit.local_uses, uses + 1);
            }
            drop(w.take_unit());
            let mut other = Stream::new();
            w.write_ref(&mut other, b);
            assert_eq!(other.cause(), Some(crate::keys::LOCAL_ENTITY));
            assert!(w.unit.locals.is_empty());
        });
    }

    // Digest §4.3. Neither kind of local acquires a standalone key
    // when the declaration is assigned an ordinal in this stream.
    #[test]
    fn wp540_declaring_a_variable_or_alias_does_not_create_a_key() {
        with_walk("void f() { typedef int A; A v; }", |w| {
            for (name, kind) in [("A", DeclKind::Typedef), ("v", DeclKind::Var)] {
                let d = named(w, name, kind)[0];
                assert_eq!(write(w, d).cause(), None);
                assert_eq!(w.key(d), KeyRes::None(Some(crate::keys::LOCAL_ENTITY)));
            }
        });
    }

    // A member of a local class is written in place too. Its own key
    // takes precedence over any ordinal in the enclosing stream.
    #[test]
    fn wp540_local_class_member_alias_keeps_its_key() {
        with_walk("void f() { struct C { using A = int; }; C::A a; }", |w| {
            let a = named(w, "A", DeclKind::TypeAlias)[0];
            assert_eq!(write(w, a).cause(), None);
            let mut r = Stream::new();
            w.write_ref(&mut r, a);
            assert_eq!(r.cause(), None);
            assert_eq!(r.as_bytes()[0], crate::refs::REF_UNIT as u8);
        });
    }

    // An ordinal must never mask a distinct refusal from the key walk.
    #[test]
    fn wp540_numbered_alias_keeps_a_key_depth_failure() {
        with_walk("void f() { using A = int; }", |w| {
            let a = named(w, "A", DeclKind::TypeAlias)[0];
            assert_eq!(write(w, a).cause(), None);
            w.depth = crate::walk::DEPTH_LIMIT;
            w.max_depth = w.depth;
            let mut r = Stream::new();
            w.write_ref(&mut r, a);
            assert_eq!(r.cause(), Some(crate::walk::TOO_DEEP));
        });
    }

    // digest-kinds §2.4: a block-scope extern variable writes a `ref`; a
    // block-scope function a `ref`, then a count and one `child?` per
    // parameter, then its attributes and annotations: what that
    // declaration holds (WP-026, WP-100).
    #[test]
    fn a_block_scope_entity_with_linkage_is_a_ref() {
        let src = "void h(int, int); extern int v;\n\
                   void g() { void h(int, int = 1); extern int v; }";
        with_walk(src, |w| {
            let v = *named(w, "v", DeclKind::Var).last().expect("the block-scope v");
            let mut want = Stream::new();
            w.write_ref(&mut want, v);
            assert_eq!(write(w, v).as_bytes(), want.as_bytes());
            let h = *named(w, "h", DeclKind::Function).last().expect("the block-scope h");
            let params: Vec<_> =
                w.ast.lists.iter::<DeclId>(w.ast.decls.function(h).expect("h").params).collect();
            let second = w.ast.decls.param(params[1]).and_then(|p| p.default_arg);
            assert!(second.is_some());
            let mut want = Stream::new();
            w.write_ref(&mut want, h);
            want.count(2);
            crate::expr::child_opt(w, &mut want, None);
            crate::attrs::own_attrs(w, &mut want, params[0]);
            crate::expr::child_opt(w, &mut want, second);
            crate::attrs::own_attrs(w, &mut want, params[1]);
            assert_eq!(write(w, h).as_bytes(), want.as_bytes());
            // The namespace-scope declaration holds no default.
            let outer = named(w, "h", DeclKind::Function)[0];
            assert_ne!(write(w, outer).as_bytes(), want.as_bytes());
            assert_eq!(w.unit.next_local, 0);
        });
    }

    // digest-kinds §2.4 (WP-100): a block-scope function declaration
    // writes the attributes on its parameters, which the entity's unit
    // leaves out (`attrs::tests::s10_1_param_chain_leaves_out_block_scope`).
    #[test]
    fn a_block_scope_parameter_writes_its_attributes() {
        let block = |src: &str| {
            with_walk(src, |w| {
                let h = *named(w, "h", DeclKind::Function).last().expect("the block-scope h");
                write(w, h).as_bytes().to_vec()
            })
        };
        let with = block("void h(int *);\nvoid g() { void h(int *p __attribute__((nonnull))); }");
        let without = block("void h(int *);\nvoid g() { void h(int *p); }");
        assert_ne!(with, without);
    }

    // digest-kinds §2.4 (WP-602): a declaration that only makes names
    // visible writes its kind, so a directive and an alias of one namespace
    // differ, then what it names. A using-directive, a namespace alias and a
    // `using enum` name through any alias, and a using-declaration the set it
    // brings in, behind another using-declaration too; a typedef or alias
    // writes its rows.
    #[test]
    fn a_name_only_declaration_writes_what_it_names() {
        let src = "namespace n { int i; void f(); void f(int); enum class E { a }; }
            namespace A = n; namespace m { using n::i; }
            void g() {
                typedef int T; using U = int;
                using namespace A; namespace B = A; using enum n::E;
                using n::none __attribute__((using_if_exists)); using m::i; using n::f;
            }
            struct B { void m(); };
            void h() { struct L : B { using B::m; }; }";
        with_walk(src, |w| {
            // A stream with no holder counts as templated (§4.4, rule 11).
            w.unit.local.holder = Some(named(w, "g", DeclKind::Function)[0]);
            let in_g = |w: &Walk<'_>, kind| *of_kind(w, kind).last().unwrap();
            let refs = |w: &mut Walk<'_>, ds: &[DeclId], set: bool| {
                let mut s = Stream::new();
                if set {
                    w.write_refs_sorted(&mut s, ds);
                } else {
                    w.write_ref(&mut s, ds[0]);
                }
                assert_eq!(s.cause(), None);
                s.as_bytes().to_vec()
            };
            let n = named(w, "n", DeclKind::Namespace)[0];
            let e = named(w, "E", DeclKind::Enum)[0];
            let i = named(w, "i", DeclKind::Var)[0];
            let mut f = named(w, "f", DeclKind::Function);
            assert_eq!(f.len(), 2);
            f.reverse();
            let usings = of_kind(w, DeclKind::Using);
            let [.., none, variable, functions, member] = usings[..] else { panic!("{usings:?}") };
            let namespace = refs(w, &[n], false);
            let kind_then = |w: &Walk<'_>, d, names: Vec<u8>| {
                let mut s = Stream::new();
                s.tag(crate::tables::decl_kind::row(&w.ast.decls.get(d).kind()));
                [s.as_bytes(), &names].concat()
            };
            for (d, want) in [
                (in_g(w, DeclKind::UsingDirective), namespace.clone()),
                (in_g(w, DeclKind::NamespaceAlias), namespace),
                (in_g(w, DeclKind::UsingEnum), refs(w, &[e], false)),
                (none, refs(w, &[], true)),
                (variable, refs(w, &[i], true)),
                (functions, refs(w, &f, true)),
            ] {
                let s = write(w, d);
                let want = kind_then(w, d, want);
                assert_eq!(s.as_bytes(), want, "{:?}", w.ast.decls.get(d).kind());
                assert_eq!(s.cause(), None);
            }
            // In a local class its shadow is a unit.
            let s = write(w, member);
            assert_eq!((s.as_bytes(), s.cause()), (&[][..], None));
            for kind in [DeclKind::Typedef, DeclKind::TypeAlias] {
                let d = of_kind(w, kind)[0];
                assert!(!write(w, d).as_bytes().is_empty(), "{kind:?}");
            }
        });
    }

    // digest-kinds §2.4 (WP-602): a using-declaration whose qualifier is
    // dependent writes the qualifier and the name.
    #[test]
    fn a_dependent_using_declaration_writes_its_qualifier_and_name() {
        let stream = |name: &str| {
            let src = format!(
                "template<class T> struct X {{ enum E {{ a, b }}; }};
                template<class T> struct Y {{ enum E {{ a }}; }};
                template<class T> void g() {{ using {name}; }}"
            );
            with_walk(&src, |w| {
                w.unit.local.holder = Some(named(w, "g", DeclKind::Function)[0]);
                let d = of_kind(w, DeclKind::UnresolvedUsingValue)[0];
                let s = write(w, d);
                assert_eq!(s.cause(), None, "{name}");
                s.as_bytes().to_vec()
            })
        };
        let a = stream("X<T>::a");
        assert_eq!(a, stream("X<T>::a"));
        for other in ["Y<T>::a", "X<T*>::a", "X<T>::b"] {
            assert_ne!(a, stream(other), "{other}");
        }
    }

    // digest-kinds §2.4, digest §4.6 (WP-602): where the front end recorded
    // nothing of what is named, the unit is indeterminate, never silent.
    #[test]
    fn a_name_only_declaration_without_its_record_is_indeterminate() {
        use slip_kiln::kiln::ast::decl::{DeclFlags, DeclMisc, NewDecl, Payload};
        use slip_kiln::kiln::snap;

        with_walk("void g() { }", |w| {
            let g = named(w, "g", DeclKind::Function)[0];
            let mut ast: slip_kiln::kiln::ast::Ast =
                snap::from_bytes(&snap::to_bytes(w.ast)).expect("decode AST");
            let at = *ast.decls.get(g);
            let blank = [
                (DeclKind::UsingDirective, "DeclNode/data-target"),
                (DeclKind::NamespaceAlias, "DeclNode/data-target"),
                (DeclKind::UsingEnum, "DeclNode/data-target"),
                (DeclKind::UnresolvedUsingValue, "DeclNode/using-qualifier"),
                (DeclKind::UnresolvedUsingTypename, "DeclNode/using-qualifier"),
            ]
            .map(|(kind, cause)| {
                let new = NewDecl {
                    kind,
                    flags: DeclFlags::empty(),
                    misc: DeclMisc::default(),
                    name: at.name(),
                    ctx: Some(g),
                    loc: at.loc(),
                    ty: None,
                };
                (ast.decls.push(new, Payload::None(0)), cause)
            });
            let input = Input {
                ast: &ast,
                sm: w.sm,
                subject_path: w.subject_path,
                inclusions: w.inclusions,
            };
            let mut w = Walk::new(&input, w.rules);
            w.unit.local.holder = Some(g);
            for (d, cause) in blank {
                let mut s = Stream::new();
                super::write_nominee(&mut w, &mut s, d);
                let kind = w.ast.decls.get(d).kind();
                assert_eq!(s.cause(), Some(Cause::Unaccounted(cause)), "{kind:?}");
            }
        });
    }

    // digest-kinds §2.4, §10.4: a local class writes its number in its
    // owner's numbering, then its stream, never pending; a kind not
    // declared in a block is unaccounted, never a panic.
    #[test]
    fn local_types_are_numbered_and_strangers_unaccounted() {
        with_walk("namespace n {} void g() { struct K {}; struct L {}; }", |w| {
            let k = named(w, "K", DeclKind::CXXRecord)[0];
            let l = named(w, "L", DeclKind::CXXRecord)[0];
            assert_eq!(write(w, k).as_bytes()[0], 0);
            let s = write(w, l);
            assert_eq!(s.as_bytes()[0], 1);
            assert_eq!(s.cause(), None);
            let n = named(w, "n", DeclKind::Namespace)[0];
            assert_eq!(write(w, n).cause(), Some(super::NOT_IN_BLOCK));
        });
    }

    // digest-kinds §2.4 (WP-026): a block-scope `consteval` block, legal
    // C++26, writes its stream with no ordinal, as a `static_assert` does.
    #[test]
    fn a_consteval_block_in_a_block() {
        with_walk("void g() { consteval { } }", |w| {
            let d = of_kind(w, DeclKind::ConstevalBlock)[0];
            let mut want = Stream::new();
            w.decl_stream(&mut want, d, d);
            // The block holds a closure, which a unit writes in full once:
            // write it again in a unit of its own.
            drop(w.take_unit());
            let got = write(w, d);
            assert_eq!(got.as_bytes(), want.as_bytes());
            assert_ne!(got.cause(), Some(super::NOT_IN_BLOCK));
            assert_eq!(w.unit.next_local, 0);
        });
    }

    // digest §4.3 "An owner keyed by its content": a namespace-scope
    // consteval block owns its closure; the key of the closure's call
    // operator is the same whether it or the block's is asked for first,
    // and has no cause (inside the block's content it is under
    // `SELF_KEY`, never memoised).
    #[test]
    fn a_consteval_block_owns_its_closure() {
        let src = "consteval { int a = 1; (void)a; }";
        let key = |first_block: bool| {
            with_walk(src, |w| {
                let b = of_kind(w, DeclKind::ConstevalBlock)[0];
                let op = of_kind(w, DeclKind::CXXMethod)[0];
                let r = w.ast.decls.get(op).ctx().expect("the closure");
                assert_eq!(super::owner_of(w, r), Ok(b));
                if first_block {
                    let _ = w.key(b);
                }
                match w.key(op) {
                    KeyRes::Key { id, cause, .. } => (id, cause),
                    KeyRes::None(c) => panic!("no key: {c:?}"),
                }
            })
        };
        let (a, b) = (key(true), key(false));
        assert_eq!(a, b);
        assert_eq!(a.1, None);
    }

    // digest-kinds §2.4, §9: a static_assert in a block writes its stream
    // with no ordinal.
    #[test]
    fn a_static_assert_has_no_ordinal() {
        with_walk("void g() { static_assert(true); }", |w| {
            let d = of_kind(w, DeclKind::StaticAssert)[0];
            let mut want = Stream::new();
            w.decl_stream(&mut want, d, d);
            assert_eq!(write(w, d).as_bytes(), want.as_bytes());
            assert_eq!(w.unit.next_local, 0);
        });
    }

    // ---- WP-040: owners, numbering, local types, closures ----

    use std::collections::HashMap;

    use slip_kiln::kiln::ast::{DeclId, LambdaId};
    use slip_model::Digest;
    use slip_model::keys::RuleTable;

    use crate::units::Written;
    use crate::walk::Walk;
    use crate::{Cause, Detail, Input, Options, Output};

    /// Parses `files` (`main.cpp` first) under `std` and runs `f` on the
    /// finished walk, on a thread of `STACK_SIZE`. `None` when the source
    /// has errors.
    fn run_files<R: Send>(
        files: &[(&str, &str)],
        std: &str,
        f: impl FnOnce(&mut Walk<'_>, &[Written], &Output) -> R + Send,
    ) -> Option<R> {
        std::thread::scope(|sc| {
            std::thread::Builder::new()
                .stack_size(crate::STACK_SIZE)
                .spawn_scoped(sc, || {
                    let snippet = slip_kiln::snippet::Snippet {
                        files,
                        main: "main.cpp",
                        include: &[""],
                        std,
                    };
                    slip_kiln::snippet::parse_with_tables(
                        &snippet,
                        &slip_kiln::snippet::Extra::default(),
                        |p| {
                            if p.errors > 0 {
                                return None;
                            }
                            let path = |_| Vec::new();
                            let input = Input {
                                ast: p.ast,
                                sm: p.sm,
                                subject_path: &path,
                                inclusions: Some(p.inclusions()),
                            };
                            let rules = RuleTable::empty();
                            let options = Options {
                                rules: &rules,
                                read_only: crate::ReadOnly::NO_FILE,
                                existing: &[],
                                existing_local: &[],
                                existing_openings: &[],
                                detail: Detail::None,
                                names: true,
                                rule_use: false,
                                reach_net: false,
                                tokens: &[],
                                owned_lists: false,
                                symbols: None,
                            };
                            Some(crate::walk::run_with(&input, &options, |w, u, o| f(w, u, &o)))
                        },
                    )
                })
                .expect("a thread")
                .join()
                .expect("the walk")
                .unwrap_or_else(|e| {
                    assert!(!e.contains("panicked:"), "{e}");
                    None
                })
        })
    }

    #[test]
    #[should_panic(
        expected = "the callback panicked: assertion `left == right` failed: wp168 local sentinel"
    )]
    fn run_files_propagates_callback_panic() {
        let _ = run_files(&[("main.cpp", "int x = 1;\n")], "c++20", |_, _, _| {
            assert_eq!(1, 2, "wp168 local sentinel");
        });
    }

    /// [`run_files`] over one C++26 `main.cpp`; panics on errors.
    fn run<R: Send>(
        src: &str,
        f: impl FnOnce(&mut Walk<'_>, &[Written], &Output) -> R + Send,
    ) -> R {
        run_files(&[("main.cpp", src)], "c++26", f).expect("the snippet parses without errors")
    }

    /// `Kind name` of `d`, ` spec` for a specialisation or a member of one.
    fn describe(w: &Walk<'_>, d: DeclId) -> String {
        let ast = w.ast;
        let n = ast.decls.get(d);
        let name = n.name().as_ident().map_or("-", |s| ast.symbols().as_str(s));
        let mut out = format!("{:?} {name}", n.kind());
        let mut x = Some(d);
        let mut spec = false;
        while let Some(y) = x {
            spec |= ast.spec_info(y).is_some();
            x = ast.decls.get(y).ctx();
        }
        if spec {
            out.push_str(" spec");
        }
        out
    }

    /// Every closure's owner, by the line of its `[`, in creation order.
    fn owners(w: &mut Walk<'_>) -> Vec<(u32, String)> {
        let ast = w.ast;
        let mut out = Vec::new();
        for i in 1..=ast.exprs.lambdas.len() {
            let l = ast.exprs.lambdas.get(LambdaId::new(u32::try_from(i).expect("an index")));
            let line = w.sm.line_col(l.lbracket).map_or(0, |lc| lc.line);
            let o = match super::owner_of(w, l.closure) {
                Ok(o) => describe(w, o),
                Err(c) => format!("{c:?}"),
            };
            out.push((line, o));
        }
        out
    }

    // digest §4.3, digest-kinds §10.4: the owner of a closure in each place
    // Kiln's own test of `Ast::closure_owner` puts one
    // (`kiln/crates/kiln_parse/tests/closure_owner.rs` SRC), taken to the
    // entity with a key: a parameter's function, a template parameter's
    // template; a namespace-scope `static_assert`'s closure has none.
    #[test]
    fn the_owner_of_each_closure() {
        const SRC: &str = "struct S {\n\
          void f(int a = [] { return 1; }());\n\
          int m = [] { return 2; }();\n\
        };\n\
        inline auto iv = [] { return 3; };\n\
        template <class T> auto tv = [] { return T(); };\n\
        template <class T> auto sig(T) -> decltype([] { return T(); }()) { return {}; }\n\
        template <class T = decltype([] {})> struct D {};\n\
        void nd(decltype([] {}) p);\n\
        auto nr() -> decltype([] { return 4; }());\n\
        template <class T> requires (sizeof([] {}) > 0) void rq(T) {}\n\
        template <class T> void trq(T) requires (sizeof([] {}) > 0) {}\n\
        template <class T> using A = decltype([] {});\n\
        void fd(int x = [] { return 5; }());\n\
        auto px = [] { return 6; };\n\
        void body() { auto l = [] {}; }\n\
        inline auto nest = [] { return [] {}; };\n\
        template <class T> void tb() { auto l = [] {}; }\n\
        template <class T> struct C {\n\
          int m = [] { return 7; }();\n\
          void g(int a = [] { return 8; }()) {}\n\
        };\n\
        static_assert(sizeof([] {}) > 0);\n\
        using NA = decltype([] {});\n\
        template <class T> struct M { void h(decltype([] {}) p); };\n\
        template <class T> concept K = requires { [] {}; };\n\
        void lc() { struct L { int q = [] { return 9; }(); }; }\n\
        template <class T> requires (sizeof([] {}) > 0) struct RC {};\n\
        void use() {\n\
          tv<int>();\n\
          sig(1);\n\
          D<> d;\n\
          rq(1);\n\
          trq(1);\n\
          A<int> a;\n\
          tb<int>();\n\
          C<int> c;\n\
          c.g();\n\
          M<int> mm;\n\
          RC<int> rc;\n\
        }\n";
        let got = run(SRC, |w, _, _| owners(w));
        let want: &[(u32, &str)] = &[
            // An in-class default argument: the member function.
            (2, "CXXMethod f"),
            // A default member initialiser: the field.
            (3, "Field m"),
            // An inline variable; a variable template (its template).
            (5, "Var iv"),
            (6, "VarTemplate tv"),
            // A function template's signature: the template.
            (7, "FunctionTemplate sig"),
            // A default template argument: the template it belongs to.
            (8, "ClassTemplate D"),
            // `decltype` in a non-template signature: the function.
            (9, "Function nd"),
            (10, "Function nr"),
            // Requires-clauses: the templated function's template.
            (11, "FunctionTemplate rq"),
            (12, "FunctionTemplate trq"),
            // An alias template.
            (13, "TypeAliasTemplate A"),
            // A namespace-scope function's default argument: the function.
            (14, "Function fd"),
            (15, "Var px"),
            // A function body: the function.
            (16, "Function body"),
            // A lambda's body: the call operator.
            (17, "Var nest"),
            (17, "CXXMethod -"),
            (18, "FunctionTemplate tb"),
            (21, "CXXMethod g"),
            (20, "Field m"),
            // A namespace-scope `static_assert`: no declaration with a key
            // holds it but the content-keyed one, under which no local type
            // can be keyed (digest §4.3).
            (23, "Unsupported(\"local/closure-owner\")"),
            (24, "TypeAlias NA"),
            (25, "CXXMethod h"),
            // A requires-expression's parameter scope is passed.
            (26, "Concept K"),
            // A local class's member: the member.
            (27, "Field q"),
            (28, "ClassTemplate RC"),
            // Instantiations: the specialisation where one is instantiated,
            // else the pattern's owner.
            (6, "Var tv spec"),
            (7, "Function sig spec"),
            (8, "ClassTemplate D"),
            (11, "FunctionTemplate rq"),
            (12, "FunctionTemplate trq"),
            (13, "TypeAliasTemplate A"),
            (20, "Field m spec"),
            (21, "CXXMethod g spec"),
            (25, "CXXMethod h spec"),
            (28, "ClassTemplate RC"),
            (18, "Function tb spec"),
        ];
        let got: Vec<(u32, &str)> = got.iter().map(|(l, d)| (*l, d.as_str())).collect();
        assert_eq!(got, want);
    }

    /// The pair-test sources: each side of every `t.cpp` under
    /// `tests/{differ,equal,demand,indeterminate}` that the snippet front
    /// end parses without errors and without `// args:` or `// target:`.
    fn pair_sources() -> Vec<(String, String, bool)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
        let mut out = Vec::new();
        let mut stack: Vec<std::path::PathBuf> =
            ["differ", "equal", "demand", "indeterminate"].iter().map(|d| root.join(d)).collect();
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.file_name().is_some_and(|n| n == "t.cpp") {
                    let Ok(text) = std::fs::read_to_string(&p) else { continue };
                    let head: Vec<&str> = text.lines().take(6).collect();
                    if head.iter().any(|l| {
                        l.starts_with("// args:")
                            || l.starts_with("// target:")
                            || l.starts_with("// errors:")
                    }) {
                        continue;
                    }
                    let std = head
                        .iter()
                        .find_map(|l| l.strip_prefix("// std:"))
                        .map_or("c++20", str::trim)
                        .to_owned();
                    out.push((text.clone(), std.clone(), false));
                    out.push((text, std, true));
                }
            }
        }
        out.sort();
        out
    }

    /// WP-210 fix round 2 (SF-D, mutant M8): the one input that fills
    /// `ColdDeclData.alignment` (`define_aggregate` with `.alignment`) is in
    /// the digest: alignment 8 and 16 give two translation-unit digests.
    /// The `differ` fixture `ColdDeclData/alignment` is pending (its
    /// `meta.h` units are indeterminate), so this test is what pins it.
    #[test]
    fn a_member_alignment_is_in_the_digest() {
        let meta = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/meta.h"),
        )
        .expect("tests/support/meta.h");
        let src = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/differ/ColdDeclData/alignment/t.cpp"),
        )
        .expect("the fixture");
        let tu = |side: &str| {
            let files = [("main.cpp", src.as_str()), ("side.h", side), ("meta.h", meta.as_str())];
            run_files(&files, "c++26", |_, _, o| o.digests.tu).expect("the fixture parses")
        };
        let (a, b) = (tu(""), tu("#define B 1\n"));
        assert_ne!(a, b, "alignment 8 and 16 digest alike");
    }

    // digest §4.3 "One order": over every pair-test source, both sides, the
    // local types the walk declares in place, per owner, are its owner's
    // numbering (once per stream that writes the owner's stream), and a
    // unit with none of them numbers nothing it does not need.
    #[test]
    fn the_walk_declares_what_the_numbering_found() {
        let meta = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/meta.h"),
        )
        .unwrap_or_default();
        let mut checked = 0;
        let mut with_types = 0;
        for (src, std, b) in pair_sources() {
            let side = if b { "#define B 1\n" } else { "" };
            let files = [("main.cpp", src.as_str()), ("side.h", side), ("meta.h", meta.as_str())];
            let r = run_files(&files, &std, |w, out, _| {
                let written = std::mem::take(&mut w.local.written);
                let mut by_owner: HashMap<DeclId, Vec<DeclId>> = HashMap::new();
                for (o, t) in written {
                    by_owner.entry(o).or_default().push(t);
                }
                let mut owners: Vec<DeclId> = by_owner.keys().copied().collect();
                owners.sort();
                let mut problems = Vec::new();
                for o in owners {
                    let got = &by_owner[&o];
                    let n = super::numbering(w, o);
                    let (types, cut) = (n.types.clone(), n.cut.is_some());
                    // An operand's local type is a unit of its own (WP-611):
                    // its number is written, its stream is not in place.
                    let (units, want): (Vec<_>, Vec<_>) =
                        types.iter().partition(|&&t| super::operand_type(w, t));
                    for t in units {
                        if !out.iter().any(|u| u.entity == Some(t)) {
                            problems.push(format!("{}: no unit of {t:?}", describe(w, o)));
                        }
                    }
                    let ok = !want.is_empty()
                        && got.len().is_multiple_of(want.len())
                        && got.chunks(want.len()).all(|c| c == want.as_slice());
                    if !ok && !cut {
                        problems
                            .push(format!("{}: wrote {got:?}, numbered {want:?}", describe(w, o)));
                    }
                }
                // `direct_param` gives the index the numbering gives.
                let numbered: Vec<(DeclId, Vec<DeclId>)> =
                    w.local.numberings.iter().map(|(&o, n)| (o, n.objects.clone())).collect();
                for (o, objects) in numbered {
                    for (i, &d) in objects.iter().enumerate() {
                        if let Some(j) = super::direct_param(w, o, d)
                            && j != i as u64
                        {
                            problems.push(format!(
                                "{}: parameter {d:?} at {i}, direct {j}",
                                describe(w, o)
                            ));
                        }
                    }
                }
                (problems, !by_owner.is_empty(), w.local.late)
            });
            // Asserted out here: a panic inside the parse's callback reads
            // as a source that does not parse.
            let Some((problems, any, late)) = r else { continue };
            assert_eq!(late, 0, "a numbering inside a unit's walk:\n{src}");
            assert!(problems.is_empty(), "side {}: {problems:?}\n{src}", if b { "B" } else { "A" });
            checked += 1;
            with_types += usize::from(any);
        }
        eprintln!("{checked} sides checked, {with_types} with local types written");
        assert!(checked > 1000 && with_types > 20, "the sources were read");
    }

    // digest §4.3 "No key, no type, no reference": numbering an owner whose
    // body names the local types of ten other owners numbers one owner.
    #[test]
    fn a_numbering_numbers_one_owner() {
        let mut src = String::new();
        let mut body = String::from("void g() {\n");
        for i in 0..10 {
            let _ = writeln!(src, "auto f{i}() {{ struct L {{ int m; }}; return L{{{i}}}; }}");
            let _ = writeln!(body, "  decltype(f{i}()) x{i} = f{i}(); int y{i} = x{i}.m;");
        }
        body.push_str("  struct Own {};\n}\n");
        src.push_str(&body);
        with_walk(&src, |w| {
            let g = named(w, "g", DeclKind::Function)[0];
            let own = named(w, "Own", DeclKind::CXXRecord)[0];
            let n = super::numbering(w, g);
            assert_eq!(n.types, vec![own]);
            assert_eq!(n.cut, None);
            assert_eq!(w.local.numbered, 1);
            // Memoised: asked again, nothing more is numbered.
            let _ = super::numbering(w, g);
            assert_eq!(w.local.numbered, 1);
        });
    }

    // digest §4.3 "Linear and bounded": a translation unit without local
    // types numbers no owner, local objects or not; one with them numbers
    // each owner once, before any unit, and none inside a unit's walk.
    #[test]
    fn the_common_case_numbers_nothing() {
        let src = "int f(int a) { int b = a; for (int i = 0; i < b; ++i) b += i; return b; }\n\
                   struct S { int m; int g(int p) { int q = p; return m + q; } };\n\
                   template <class T> T h(T t) { T u = t; return u; }\nint v = h(1);\n";
        assert_eq!(run(src, |w, _, _| w.local.numbered), 0);
        let src = "int f() { struct L { int m; }; auto l = [] { return 1; }; return L{1}.m + l(); }\n\
                   auto g() { struct M {}; return M{}; }\nauto x = g();\nauto y = g();\n";
        // f, g and the call operator of f's closure.
        assert_eq!(run(src, |w, _, _| (w.local.numbered, w.local.late)), (3, 0));
    }

    // digest §4.3 "A local type in an operand": the closure is the unit of
    // every declaration in it, the types it declares too, and it is
    // templated where the lambda is generic, as the function that holds a
    // lambda written in place is.
    #[test]
    fn a_closure_in_an_operand_holds_what_it_declares() {
        for std in ["c++20", "c++23"] {
            for (params, generic) in [("int", false), ("auto", true)] {
                let lambda = format!(
                    "[]({params} x) {{ enum X {{ e }}; struct Q {{ X m; }} q; \
                     auto in = [x] {{ int b = x; return b; }}; return in(); }}"
                );
                for (of_type, src) in [
                    (false, format!("int g() {{ auto l = {lambda}; return l(7); }}")),
                    (true, format!("int g() {{ decltype({lambda}) l; return l(7); }}")),
                ] {
                    run_files(&[("main.cpp", &src)], std, |w, out, _| {
                        let g = named(w, "g", DeclKind::Function)[0];
                        let holder = out
                            .iter()
                            .find(|u| {
                                u.entity.is_some_and(|d| {
                                    if of_type { super::operand_type(w, d) } else { d == g }
                                })
                            })
                            .expect("the holder's unit");
                        for (name, kind) in [
                            ("Q", DeclKind::CXXRecord),
                            ("X", DeclKind::Enum),
                            ("q", DeclKind::Var),
                            ("in", DeclKind::Var),
                            ("b", DeclKind::Var),
                        ] {
                            let d = named(w, name, kind)[0];
                            assert_eq!(super::unit_of(w, d), holder.entity, "{std}: {name}: {src}");
                        }
                        assert_eq!(holder.templated_stream, generic, "{std}: {src}");
                    })
                    .expect("the snippet parses without errors");
                }
            }
        }
    }

    // A lambda in the capture of another is declared by the function around
    // both, and the unit of the outer one writes it.
    #[test]
    fn a_closure_in_a_capture_is_in_the_outer_closures_unit() {
        for std in ["c++20", "c++23"] {
            let src = "int g() { using L = decltype([v = [] { int c = 1; return c; }()] \
                       { return v; }); return sizeof(L); }";
            run_files(&[("main.cpp", src)], std, |w, out, _| {
                let units = out.iter().filter_map(|u| u.entity);
                let units = units.filter(|&d| super::operand_type(w, d)).collect::<Vec<_>>();
                assert_eq!(units.len(), 1, "{std}");
                let c = named(w, "c", DeclKind::Var)[0];
                assert_eq!(super::unit_of(w, c), Some(units[0]), "{std}");
                // The inner one follows the outer one in its unit too.
                for u in out {
                    assert_eq!(u.cause(), None, "{std}: {:?}", u.entity);
                }
            })
            .expect("the snippet parses without errors");
        }
    }

    // What the function declares after an operand's closure is the
    // function's again, not the closure's: in its body, and in a default
    // argument, which is numbered after the operands of the body.
    #[test]
    fn a_type_after_a_closure_in_an_operand_is_the_functions() {
        let body = "int g() { decltype([] { struct P { int m; }; return 7; }) l; \
                    struct Q { int m; } q { 1 }; return l() + q.m; }";
        let argument = "template<class T> int g(T a = [] { struct Q { int m; } q { 1 }; \
                        return T(q.m); }()) { decltype([] { struct P { int m; }; return 7; }) l; \
                        return l() + a; } int h() { return g<int>(); }";
        for (src, std) in
            [(body, "c++20"), (body, "c++23"), (argument, "c++20"), (argument, "c++23")]
        {
            run_files(&[("main.cpp", src)], std, |w, out, _| {
                let units = out.iter().filter_map(|u| u.entity);
                let units = units.filter(|&d| super::operand_type(w, d)).collect::<Vec<_>>();
                assert_eq!(units.len(), 1, "{std}: {src}");
                let owner = super::owner_of(w, units[0]).expect("the closure's owner");
                let mut of = |name| {
                    let all = named(w, name, DeclKind::CXXRecord).into_iter();
                    all.map(|d| super::unit_of(w, d)).collect::<Vec<_>>()
                };
                let (p, q) = (of("P"), of("Q"));
                assert!(p.contains(&Some(units[0])), "{std}: {src}: {p:?}");
                assert!(q.contains(&Some(owner)), "{std}: {src}: {q:?}");
                assert!(!q.contains(&Some(units[0])), "{std}: {src}: {q:?}");
            })
            .expect("the snippet parses without errors");
        }
    }

    // The unit of a generic closure in an operand is a templated stream, as
    // the closure's body is where a statement holds it: a pseudo-destructor's
    // qualifier with a dependent argument, which nothing keeps, is
    // indeterminate there and not silently left out.
    #[test]
    fn a_generic_closure_in_an_operand_is_a_templated_stream() {
        for std in ["c++20", "c++23"] {
            for (lambda, cause) in [("auto x", true), ("int x", false)] {
                let src = format!(
                    "template<class T> using A = T; template<class T, class U> using B = T; \
                     decltype([]({lambda}) {{ int n = 7; n.B<int, decltype(x)>::~A<int>(); \
                     return n; }}) l; int g() {{ return l(1); }}"
                );
                run_files(&[("main.cpp", &src)], std, |w, out, _| {
                    let unit = out
                        .iter()
                        .find(|u| u.entity.is_some_and(|d| super::operand_type(w, d)))
                        .expect("the closure's unit");
                    let expected =
                        cause.then_some(crate::own_spelling::PSEUDO_DESTRUCTOR_QUALIFIER);
                    assert_eq!(unit.cause(), expected, "{std}: {src}");
                })
                .expect("the snippet parses without errors");
            }
        }
    }

    // digest-kinds §1.7: a closure type has no symbol. A lambda in the type
    // of a namespace-scope variable has the variable's opening in the
    // variable's unit, not in its own.
    #[test]
    fn a_closure_in_an_operand_has_no_enclosing_row() {
        for std in ["c++20", "c++23"] {
            let units = |attribute: &str| {
                let src = format!("namespace {attribute} n {{ decltype([] {{ return 7; }}) v; }}");
                run_files(&[("main.cpp", &src)], std, |w, out, _| {
                    let v = named(w, "v", DeclKind::Var)[0];
                    let of = |d| out.iter().find(|u| u.entity == Some(d)).expect("a unit").digest;
                    let closure = out.iter().filter_map(|u| u.entity);
                    let closure =
                        closure.filter(|&d| super::operand_type(w, d)).collect::<Vec<_>>();
                    assert_eq!(closure.len(), 1, "{std}: {src}");
                    (of(v), of(closure[0]))
                })
                .expect("the snippet parses without errors")
            };
            let (plain, hidden) = (units(""), units("__attribute__((visibility(\"hidden\")))"));
            assert_ne!(plain.0, hidden.0, "{std}: the variable's");
            assert_eq!(plain.1, hidden.1, "{std}: the closure's");
        }
    }

    /// Every written unit's key and digest, sorted.
    fn keys_and_digests(written: &[Written]) -> Vec<(Digest, Digest, Option<Cause>)> {
        let mut v: Vec<_> = written.iter().map(|u| (u.key, u.digest, u.cause())).collect();
        v.sort();
        v
    }

    /// The walk of `run_with` by hand: `before` runs after the units are
    /// collected, and `reverse` writes the collected units last first.
    fn walk_by_hand(
        w: &mut Walk<'_>,
        before: impl FnOnce(&mut Walk<'_>),
        reverse: bool,
    ) -> Vec<(Digest, Digest, Option<Cause>)> {
        crate::units::collect(w);
        before(w);
        if reverse {
            w.queue.reverse();
        }
        let mut written = Vec::new();
        let mut i = 0;
        // `<order>`'s names once the queue is drained, then the units
        // their references demand, as `run_kept` does.
        crate::operands::ensure_ledger(w);
        let mut order_names = false;
        loop {
            if i == w.queue.len() {
                if order_names {
                    break;
                }
                order_names = true;
                crate::operands::order_names(w);
                continue;
            }
            let (e, class) = w.queue[i];
            i += 1;
            if let Some(mut u) = crate::units::write(w, e, class) {
                // Its operand unit and resolved units after it, as
                // `run_with` writes them.
                let operands = w.pending_operands.take();
                let mut resolved = Vec::new();
                crate::demand::resolved_units(w, e, &u, &mut resolved);
                crate::emitted::mark(w, e, &mut u, &mut resolved);
                let operands = operands.map(|h| crate::operands::unit(w, e, &u, h));
                written.push(u);
                written.extend(operands);
                written.append(&mut resolved);
            }
        }
        let order = crate::units::order_unit(w);
        let order_operands = crate::operands::order(w, &order);
        written.push(order);
        written.extend(order_operands);
        keys_and_digests(&written)
    }

    // digest §4.3 "Order of units does not matter": the walk numbers every
    // owner before any unit (`number_all`); the same keys and digests when
    // each owner is numbered where a unit's walk first asks (in unit
    // order and in reverse), and when numbered by type before any unit.
    #[test]
    fn the_order_of_units_does_not_matter() {
        let src = "auto mk() { struct P { int v; }; return P{1}; }\n\
                   int use() { return mk().v; }\n\
                   int f(int a, int b) {\n\
                     struct L { int m; int get() const { return m; } };\n\
                     auto l = [=, c = a](auto x) { struct In { int k; }; return In{int(c + b + x)}.k; };\n\
                     auto r = [&] { return L{a}.get(); };\n\
                     return l(1) + l(2L) + r();\n\
                   }\n\
                   inline auto iv = [](int x) { return x; };\n\
                   int k = iv(1);\n\
                   auto h() { return [] { enum E { e1, e2 }; return e2; }; }\n\
                   auto hv = h()();\n";
        let (normal, forward, backward) = std::thread::scope(|sc| {
            std::thread::Builder::new()
                .stack_size(crate::STACK_SIZE)
                .spawn_scoped(sc, || {
                    let files = [("main.cpp", src)];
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
                            let options = Options {
                                rules: &rules,
                                read_only: crate::ReadOnly::NO_FILE,
                                existing: &[],
                                existing_local: &[],
                                existing_openings: &[],
                                detail: Detail::None,
                                names: false,
                                rule_use: false,
                                reach_net: false,
                                tokens: &[],
                                owned_lists: false,
                                symbols: None,
                            };
                            let normal = crate::walk::run_with(&input, &options, |_, u, _| {
                                keys_and_digests(u)
                            });
                            let mut w = Walk::new(&input, &rules);
                            let forward = walk_by_hand(
                                &mut w,
                                |w| {
                                    let ast = w.ast;
                                    for d in ast.decls.ids() {
                                        if super::is_local_type(w, d) {
                                            let _ = super::type_number(w, d);
                                        }
                                    }
                                    assert!(w.local.numbered >= 6, "{}", w.local.numbered);
                                },
                                false,
                            );
                            let mut w = Walk::new(&input, &rules);
                            let backward = walk_by_hand(&mut w, |_| {}, true);
                            assert!(w.local.numbered >= 6, "numbered inside the walk");
                            let mut w = Walk::new(&input, &rules);
                            let lazy = walk_by_hand(&mut w, |_| {}, false);
                            assert_eq!(lazy, backward);
                            (normal, forward, backward)
                        },
                    )
                    .expect("parses")
                })
                .expect("a thread")
                .join()
                .expect("the walk")
        });
        assert!(
            normal.iter().all(|(_, _, c)| !matches!(c, Some(c) if !matches!(c, Cause::Pending(_)))),
            "{normal:?}"
        );
        assert_eq!(normal, forward);
        assert_eq!(normal, backward);
    }

    // digest-kinds §4.6 `ArgView` `Expr` (WP-123), digest §4.2: a type
    // holding an expression argument Kiln never converted (a befriended
    // specialisation in a class template) is met in the class's unit and
    // in the friend's; the units' keys and digests are the same in unit
    // order and in reverse, and the type's digest is the same whichever
    // stream holder asks first (the walk puts the unit's local state
    // aside). The explicit argument of a dependent name and the
    // range-`for` temporary a specialisation shares with its pattern
    // (`number_all`) are in the same source.
    #[test]
    fn a_written_argument_does_not_read_the_unit_that_met_it_first() {
        let src = "namespace n { constexpr int k = 0; }\n\
                   template <class T, int I> struct It;\n\
                   template <class T> struct M { friend struct It<T, n::k>; };\n\
                   template <int I, class T> int get(T);\n\
                   template <class T> int f(T t) { return get<n::k>(t); }\n\
                   struct R { int *b, *e; int *begin() const { return b; } int *end() const { return e; } };\n\
                   R make();\n\
                   template <class T> int g(T) { int s = 0; for (int x : make()) s += x; return s; }\n\
                   template int g<int>(int);\n\
                   int h() { return 0; }\n";
        let (normal, backward) = std::thread::scope(|sc| {
            std::thread::Builder::new()
                .stack_size(crate::STACK_SIZE)
                .spawn_scoped(sc, || {
                    let files = [("main.cpp", src)];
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
                            let options = Options {
                                rules: &rules,
                                read_only: crate::ReadOnly::NO_FILE,
                                existing: &[],
                                existing_local: &[],
                                existing_openings: &[],
                                detail: Detail::None,
                                names: false,
                                rule_use: false,
                                reach_net: false,
                                tokens: &[],
                                owned_lists: false,
                                symbols: None,
                            };
                            let normal = crate::walk::run_with(&input, &options, |_, u, _| {
                                keys_and_digests(u)
                            });
                            let mut w = Walk::new(&input, &rules);
                            let backward = walk_by_hand(&mut w, |_| {}, true);
                            // The friend's type, asked first from M's stream
                            // and first from h's, in fresh walks.
                            let digest_from = |holder: &str, kind: DeclKind| {
                                let mut w = Walk::new(&input, &rules);
                                let ty = befriended_type(&w);
                                let h = named(&w, holder, kind)[0];
                                w.unit.local.holder = Some(h);
                                let t = w.type_digest(ty, false);
                                assert_eq!(t.cause, None, "the friend's type is written");
                                t.digest
                            };
                            assert_eq!(
                                digest_from("M", DeclKind::ClassTemplate),
                                digest_from("h", DeclKind::Function)
                            );
                            (normal, backward)
                        },
                    )
                    .expect("parses")
                })
                .expect("a thread")
                .join()
                .expect("the walk")
        });
        assert!(normal.iter().all(|(_, _, c)| c.is_none()), "{normal:?}");
        assert_eq!(normal, backward);
    }

    // digest-kinds §4.6 `ArgView` `Expr` (WP-123): inside `detached` the
    // stream reads nothing of its unit: a rule-11 check answers as a
    // stream with no holder, and a function name a program reads is cut;
    // the unit's state is back after.
    #[test]
    fn a_detached_stream_reads_no_holder() {
        with_walk("int h() { return 0; }\n", |w| {
            let h = named(w, "h", DeclKind::Function)[0];
            w.unit.local.holder = Some(h);
            assert!(!crate::own_spelling::templated_at(w, None));
            let (templated, cause) = super::detached(w, |w| {
                let mut s = Stream::new();
                super::write_scope_names(w, &mut s);
                (crate::own_spelling::templated_at(w, None), s.cause())
            });
            assert!(templated);
            assert_eq!(cause, Some(super::DETACHED_SCOPE_NAMES));
            assert_eq!(w.unit.local.holder, Some(h));
            assert!(!w.unit.local.detached);
        });
    }

    // digest §2.2 "Every body is in one unit": a key or a content digest
    // that an argument list asks for is not the list, and the list goes on
    // after it. Asked of the state alone: no program was found whose digest
    // shows it.
    #[test]
    fn a_key_in_an_argument_list_is_not_the_list() {
        with_walk("int h() { return 0; }\n", |w| {
            w.own_args = true;
            let saved = w.take_types();
            assert!(!w.own_args);
            w.restore_types(saved);
            assert!(w.own_args);
        });
    }

    /// The type the first `friend` befriends.
    fn befriended_type(w: &Walk<'_>) -> QualType {
        let ast = w.ast;
        let f = of_kind(w, DeclKind::Friend)[0];
        match slip_kiln::written::friend_target(ast, f) {
            FriendTarget::Type { ty, owned_tag: _ } => ty,
            FriendTarget::Decl(d) => panic!("a declaration: {}", describe(w, d)),
        }
    }

    /// The specialisations of the call operator of the closure of the
    /// lambda with index `l`.
    fn call_op_specs(w: &Walk<'_>, closure: DeclId) -> Vec<DeclId> {
        let ast = w.ast;
        ast.decls
            .ids()
            .filter(|&d| {
                ast.decls.get(d).kind() == DeclKind::CXXMethod
                    && ast.spec_info(d).is_some()
                    && ast.decls.get(d).ctx() == Some(closure)
            })
            .collect()
    }

    // digest §4.1, §4.3 "Local objects of another unit": the index of a
    // local object among its owner's (init-capture variables, parameters,
    // the others), and `Ref::outer` from a unit that does not hold the
    // declaration: the owner's key and that index; `Ref::local` from the
    // one that does.
    #[test]
    fn outer_references_by_owner_and_index() {
        let src = "int f(int p, int q) {\n\
                     int o = 0;\n\
                     auto [s, t] = [] { struct R { int a, b; }; return R{1, 2}; }();\n\
                     auto l = [=, c = p](auto x) { return c + p + q + o + s + x; };\n\
                     return l(1);\n\
                   }\n";
        with_walk(src, |w| {
            let ast = w.ast;
            let f = named(w, "f", DeclKind::Function)[0];
            let one = |w: &Walk<'_>, n: &str, k: DeclKind| ast.first(named(w, n, k)[0]);
            let (p, q, o) = (
                one(w, "p", DeclKind::ParmVar),
                one(w, "q", DeclKind::ParmVar),
                one(w, "o", DeclKind::Var),
            );
            let (s, l) = (one(w, "s", DeclKind::Binding), one(w, "l", DeclKind::Var));
            let c = one(w, "c", DeclKind::Var);
            let x = one(w, "x", DeclKind::ParmVar);
            let objects = super::numbering(w, f).objects.clone();
            // The structured binding's own variable is between `o` and `s`.
            assert_eq!(objects.len(), 7, "{objects:?}");
            assert_eq!(objects[..3], [p, q, o]);
            assert!(objects.contains(&s) && objects.contains(&l));
            let closure = ast.decls.ids().find(|&d| {
                super::is_closure(w, d)
                    && ast
                        .decls
                        .record(d)
                        .and_then(|r| r.lambda)
                        .is_some_and(|li| ast.exprs.lambdas.get(li).captures.len() > 1)
            });
            let closure = closure.expect("the generic closure");
            let op = super::owner_of(w, c).expect("c's owner");
            assert_eq!(describe(w, op), "FunctionTemplate -");
            assert_eq!(super::numbering(w, op).objects, vec![c, x]);
            let spec = call_op_specs(w, closure)[0];
            assert!(super::derived_under_local(w, spec));
            assert!(crate::units::unit_class(w, spec).is_some());
            let key = |w: &mut Walk<'_>, d: DeclId| match w.key(d) {
                KeyRes::Key { id, .. } => id,
                KeyRes::None(c) => panic!("no key: {c:?}"),
            };
            let (kf, kop) = (key(w, f), key(w, op));
            // From the specialisation's stream: outer.
            w.unit.local.holder = Some(spec);
            for (d, owner, index) in [(p, kf, 0), (q, kf, 1), (o, kf, 2), (c, kop, 0)] {
                let mut got = Stream::new();
                w.write_ref(&mut got, d);
                let mut want = Stream::new();
                want.uv(crate::refs::REF_OUTER).digest(&owner).uv(index);
                assert_eq!(got.as_bytes(), want.as_bytes(), "{}", describe(w, d));
            }
            let i = super::numbering(w, f).object_of(s).expect("s is f's");
            let mut got = Stream::new();
            w.write_ref(&mut got, s);
            let mut want = Stream::new();
            want.uv(crate::refs::REF_OUTER).digest(&kf).uv(i);
            assert_eq!(got.as_bytes(), want.as_bytes());
            // From f's own stream: local, by ordinal.
            drop(w.take_unit());
            w.unit.local.holder = Some(f);
            let mut got = Stream::new();
            w.write_ref(&mut got, q);
            assert_eq!(got.as_bytes()[0], u8::try_from(crate::refs::REF_LOCAL).expect("a tag"));
            // In no unit's stream (a content digest): local.
            drop(w.take_unit());
            let mut got = Stream::new();
            w.write_ref(&mut got, q);
            assert_eq!(got.as_bytes()[0], u8::try_from(crate::refs::REF_LOCAL).expect("a tag"));
        });
    }

    // digest §4.3: what would be a derived unit were the type not local is
    // one (a closure's implicit conversion and invoker, a generic call
    // operator's specialisation, a defaulted member); a capture field and a
    // member with a written body are not.
    #[test]
    fn derived_units_under_a_local_type() {
        let src = "int g() { auto k = [] { return 1; }; int (*fp)() = k; struct L { int m; int h() { return m; } }; return k() + fp(); }\n\
                   int f(int a) { return [a] { return a; }(); }\n";
        with_walk(src, |w| {
            let ast = w.ast;
            let conv = of_kind(w, DeclKind::CXXConversion);
            assert!(!conv.is_empty());
            for d in conv {
                assert!(super::derived_under_local(w, d), "{}", describe(w, d));
            }
            let fields: Vec<_> = of_kind(w, DeclKind::Field)
                .into_iter()
                .filter(|&d| ast.decls.get(d).ctx().is_some_and(|c| w.is_local(c)))
                .collect();
            assert!(fields.len() >= 2);
            for d in fields {
                assert!(!super::derived_under_local(w, d), "{}", describe(w, d));
                assert!(crate::units::unit_class(w, d).is_none(), "{}", describe(w, d));
            }
            let h = named(w, "h", DeclKind::CXXMethod)[0];
            assert!(!super::derived_under_local(w, h));
            assert!(crate::units::unit_class(w, h).is_none());
            let ops: Vec<_> = of_kind(w, DeclKind::CXXMethod)
                .into_iter()
                .filter(|&d| ast.call_op_lambda(d).is_some())
                .collect();
            assert_eq!(ops.len(), 2);
            for d in ops {
                assert!(!super::derived_under_local(w, d), "{}", describe(w, d));
            }
        });
    }

    // digest §4.3: a member of a local class defaulted on its first
    // declaration is a derived unit, used or not; in a pattern it is none,
    // and each instantiation's is one.
    #[test]
    fn defaulted_members_under_a_local_type() {
        let src = "struct M { M(); M(const M&); };\n\
                   int used() { struct U { M m; U() = default; U(const U&) = default; }; U a, b(a); return 0; }\n\
                   int unused() { struct N { M m; N() = default; }; return sizeof(N); }\n\
                   int written() { struct W { M m; W(); }; return sizeof(W); }\n\
                   template<class T> int h() { struct P { M m; P() = default; }; P p; return 0; }\n\
                   int g() { return h<int>(); }\n";
        with_walk(src, |w| {
            let ast = w.ast;
            let of = |w: &Walk<'_>, name: &str| -> Vec<DeclId> {
                of_kind(w, DeclKind::CXXConstructor)
                    .into_iter()
                    .filter(|&d| !ast.decls.get(d).has(super::DeclFlags::IMPLICIT))
                    .filter(|&d| {
                        let class = ast.decls.get(d).ctx().expect("its class");
                        named(w, name, DeclKind::CXXRecord).contains(&class)
                    })
                    .collect()
            };
            let units = |w: &Walk<'_>, name: &str| {
                let all = of(w, name);
                for &d in &all {
                    let unit = crate::units::unit_class(w, d);
                    assert_eq!(super::derived_under_local(w, d), unit.is_some());
                    assert!(unit.is_none_or(|u| u == crate::units::UnitClass::Derived));
                }
                let n = all.iter().filter(|&&d| super::defaulted_member(w, d)).count();
                (n, all.len())
            };
            assert_eq!(units(w, "U"), (2, 2));
            assert_eq!(units(w, "N"), (1, 1));
            assert_eq!(units(w, "W"), (0, 1));
            // The pattern's, and `h<int>`'s.
            assert_eq!(units(w, "P"), (1, 2));
        });
    }

    // digest §4.3 "Lambda-expressions inside a key or a type": walked
    // inside a key or a type digest, a lambda-expression writes `0` and its
    // cause, and does not walk the closure.
    #[test]
    fn a_lambda_in_a_key_or_a_type() {
        with_walk("int f() { return [] { struct In {}; return 1; }(); }", |w| {
            let ast = w.ast;
            let e = (1..=ast.exprs.len())
                .filter_map(|i| slip_kiln::kiln::ast::ExprId::try_new(u32::try_from(i).ok()?))
                .find(|&e| {
                    ast.exprs.get(e).kind() == slip_kiln::kiln::ast::expr::ExprKind::LambdaExpr
                })
                .expect("the lambda");
            for (in_key, in_type, cause) in [
                (1, 0, super::LAMBDA_IN_KEY),
                (0, 1, super::LAMBDA_IN_TYPE),
                (1, 1, super::LAMBDA_IN_KEY),
            ] {
                w.in_key = in_key;
                w.local.in_type = in_type;
                let mut s = Stream::new();
                super::lambda_expr(w, &mut s, e);
                assert_eq!(s.as_bytes(), &[0]);
                assert_eq!(s.cause(), Some(cause));
                assert!(w.local.written.is_empty());
            }
            w.in_key = 0;
            w.local.in_type = 0;
            drop(w.take_unit());
            let mut s = Stream::new();
            super::lambda_expr(w, &mut s, e);
            assert_eq!(s.cause(), None);
            assert_eq!(w.local.written.len(), 2, "the closure and the class in its body");
        });
    }

    // digest-kinds §5.4 `flags-scope-depth` (the pair test cannot change it
    // alone): a lambda's parameter in a default argument is one prototype
    // scope deeper than one in a body, and its stream says so.
    #[test]
    fn a_lambda_parameter_in_a_default_argument_is_deeper() {
        let src = "void f(int a = [](int b) { return b; }(1));\nvoid g() { [](int c) { return c; }(1); }\n";
        with_walk(src, |w| {
            let ast = w.ast;
            let b = named(w, "b", DeclKind::ParmVar)[0];
            let c = named(w, "c", DeclKind::ParmVar)[0];
            let depth =
                |d| ast.decls.param(d).map(slip_kiln::kiln::ast::decl::ParamData::scope_depth);
            assert_eq!((depth(b), depth(c)), (Some(1), Some(0)));
            let mut sb = Stream::new();
            w.decl_stream(&mut sb, b, b);
            drop(w.take_unit());
            let mut sc = Stream::new();
            w.decl_stream(&mut sc, c, c);
            assert_ne!(sb.as_bytes(), sc.as_bytes());
        });
    }

    // digest §4.3 "Things to settle" (WP-040): the owners of the places
    // Kiln's test leaves out, and whether the owner's numbering finds the
    // closure (`true`) or not (its uses are `UndeclaredLocal`).
    #[test]
    fn the_owner_of_each_closure_more() {
        const SRC: &str = "struct T { static int s; };\n\
        int T::s = [] { return 1; }();\n\
        struct BF { int b : sizeof([] {}); };\n\
        enum EN { e1 = sizeof([] {}) };\n\
        struct BS : decltype([] {}) {};\n\
        template <class T> struct BT : decltype([] {}) {};\n\
        template <class T> void fdi(int a = [] { return 1; }()) {}\n\
        void ud() { fdi<int>(); }\n\
        template <class U, int N = sizeof([] { return 1; }())> void tf(U) {}\n\
        void ut() { tf(1); tf(2L); }\n\
        void k() { auto o = [y = [] { return 1; }] { return y(); }; static_assert(sizeof([] {}) > 0); }\n\
        int pv = [] { return 2; }();\n";
        let got = run(SRC, |w, _, _| {
            let ast = w.ast;
            let mut out = Vec::new();
            for (line, o) in owners(w) {
                out.push((line, o));
            }
            let mut found = Vec::new();
            for i in 1..=ast.exprs.lambdas.len() {
                let l = ast.exprs.lambdas.get(LambdaId::new(u32::try_from(i).expect("an index")));
                found.push(super::type_number(w, l.closure).map_err(|c| format!("{c:?}")));
            }
            (out, found)
        });
        let got: Vec<(u32, &str, String)> = got
            .0
            .iter()
            .zip(&got.1)
            .map(|((l, o), n)| (*l, o.as_str(), format!("{n:?}")))
            .collect();
        let closure_owner = "Unsupported(\"local/closure-owner\")";
        let unnumbered = "Err(\"UndeclaredLocal\")".to_owned();
        let want: Vec<(u32, &str, String)> = vec![
            // A static member defined outside its class: the variable.
            (2, "Var s", "Ok(0)".into()),
            // A bit-field width: the field.
            (3, "Field b", "Ok(0)".into()),
            // An enumerator and a base-specifier: no owner with a stream.
            (4, closure_owner, format!("Err({closure_owner:?})")),
            (5, closure_owner, format!("Err({closure_owner:?})")),
            // A class template's base-specifier: the pattern is the
            // closure's context, not an owner.
            (6, closure_owner, format!("Err({closure_owner:?})")),
            // A default argument of a template: the pattern's closure is
            // the template's; the one Kiln instantiates for `fdi<int>` is
            // the specialisation's, walked in its default_argument unit.
            (7, "FunctionTemplate fdi", "Ok(0)".into()),
            (7, "Function fdi spec", "Ok(0)".into()),
            // A default template argument: one closure for the pattern,
            // which the template's stream walks (its head's default, in
            // full, WP-036), and one per use, which no stream walks.
            (9, "FunctionTemplate tf", "Ok(0)".into()),
            (9, "FunctionTemplate tf", unnumbered.clone()),
            (9, "FunctionTemplate tf", unnumbered),
            // An init-capture's initialiser and a block-scope
            // `static_assert`: the function.
            (11, "Function k", "Ok(1)".into()),
            (11, "Function k", "Ok(0)".into()),
            (11, "Function k", "Ok(2)".into()),
            (12, "Var pv", "Ok(0)".into()),
        ];
        assert_eq!(got, want);
    }

    // digest §4.3 "Local objects of another unit": a specialisation names
    // a parameter of its pattern (an expansion statement's pattern):
    // `Ref::outer` with the parameter's position (`direct_param`), which is
    // what the numbering gives.
    #[test]
    fn a_pattern_parameter_named_by_a_specialisation() {
        let src = "struct P { int x, y; };\n\
            template <class T> void f(int a, T t) { template for (int e : t) ; }\n\
            template void f<P>(int, P);\n";
        let (late, causes, direct, numbered) = run(src, |w, _, out| {
            let ast = w.ast;
            let t = ast
                .decls
                .ids()
                .find(|&d| {
                    ast.decls.get(d).kind() == DeclKind::ParmVar
                        && ast
                            .decls
                            .get(d)
                            .name()
                            .as_ident()
                            .is_some_and(|s| ast.symbols().as_str(s) == "t")
                        && super::owner(w, d)
                            .is_some_and(|o| ast.decls.get(o).kind() == DeclKind::FunctionTemplate)
                })
                .expect("the pattern's t");
            let o = super::owner(w, t).expect("an owner");
            let late = w.local.late;
            let causes: Vec<Cause> = out.causes.iter().map(|(_, c)| *c).collect();
            let direct = super::direct_param(w, o, t);
            // Since WP-045 `number_all` numbers the owner of an expanded
            // expansion statement's variable (the specialisation's
            // `definition` names it): `direct_param` agrees with it.
            assert!(w.local.numberings.contains_key(&o), "numbered by number_all");
            w.local.sealed = false;
            let numbered = super::numbering(w, o).object_of(t).ok();
            (late, causes, direct, numbered)
        });
        assert_eq!(late, 0);
        assert!(causes.iter().all(|c| matches!(c, Cause::Pending(_))), "{causes:?}");
        assert_eq!(direct, Some(1));
        assert_eq!(numbered, Some(1));
    }

    // A shared decltype(V) reaches the pattern's V from two bodies.
    // Both Ref::outer payloads must keep its actual owner, even when
    // each specialisation has an identically named and numbered V.
    #[test]
    fn wp475_shared_operand_uses_the_pattern_key() {
        let src = "template<class T> void body() { int V = 0; decltype(V) x = V; (void)x; }
            void use() { body<int>(); body<long>(); }";
        run(src, |w, _, _| {
            assert_eq!(w.local.late, 0);
            let pattern = named(w, "body", DeclKind::FunctionTemplate)[0];
            let vars = named(w, "V", DeclKind::Var);
            assert_eq!(vars.len(), 3);
            let v = *vars.iter().find(|&&d| super::owner(w, d) == Some(pattern)).unwrap();
            let KeyRes::Key { id, cause: None, .. } = w.key(pattern) else { panic!("pattern key") };
            for &other in vars.iter().filter(|&&d| d != v) {
                let spec = super::owner(w, other).expect("specialisation");
                w.unit.local.holder = Some(spec);
                assert_eq!(super::outer(w, v), Some(Ok((id, 0, None))));
                assert_eq!(super::outer(w, other), None);
            }
        });
    }

    // A local ordinal is meaningful only together with the owner key.
    // Reversing use order must not exchange the two closures' ordinals.
    #[test]
    fn wp475_each_specialisation_starts_its_own_default_sequence() {
        for calls in ["f<int>(); f<long>();", "f<long>(); f<int>();"] {
            let src = format!(
                "template<class T> void f(int i = []{{ return 1; }}()) {{}}
                void use() {{ {calls} }}"
            );
            run(&src, |w, _, _| {
                let mut keys = Vec::new();
                for i in 1..=w.ast.exprs.lambdas.len() {
                    let t =
                        w.ast.exprs.lambdas.get(LambdaId::new(u32::try_from(i).unwrap())).closure;
                    let (owner, index) = super::known_number(w, t).expect("numbered closure");
                    assert_eq!(index, 0, "first closure of {}", describe(w, owner));
                    let KeyRes::Key { id, cause: None, .. } = w.key(t) else { panic!("local key") };
                    assert!(!keys.contains(&id), "the full key must distinguish each owner");
                    keys.push(id);
                }
                assert_eq!(keys.len(), 3, "pattern and two specialisations");
            });
        }
    }

    // `direct_param` answers for the owner's own prototype only: not for a
    // parameter of a function type in it (scope depth 1).
    #[test]
    fn a_nested_prototype_parameter_is_not_direct() {
        let got = run("void f(int a, void (*g)(int b)) {}\n", |w, _, _| {
            let ast = w.ast;
            let p = |n: &str| {
                ast.decls
                    .ids()
                    .find(|&d| {
                        ast.decls.get(d).kind() == DeclKind::ParmVar
                            && ast
                                .decls
                                .get(d)
                                .name()
                                .as_ident()
                                .is_some_and(|s| ast.symbols().as_str(s) == n)
                    })
                    .expect("the parameter")
            };
            let f = ast
                .decls
                .ids()
                .find(|&d| ast.decls.get(d).kind() == DeclKind::Function)
                .expect("f");
            let f = w.entity(f);
            [p("a"), p("g"), p("b")].map(|d| super::direct_param(w, f, d))
        });
        assert_eq!(got, [Some(0), Some(1), None]);
    }

    // WP-036's open point (WP-040 brief): Kiln gives a requires-expression's
    // parameter in a body the function-scope depth of the function's own
    // (`kiln_sema/src/decl.rs:643`: both 0 here), so `Ref::param` (depth,
    // index) of `y` and of `a` would be one; a reference to either from a
    // profile they are declared outside of must not make two different
    // bodies one digest.
    #[test]
    fn a_requires_parameter_is_not_a_function_parameter() {
        for shape in [
            "template <class T> void h(T a) {{ (void)requires(T y) {{ requires requires(T z) {{ z + {r}; }}; }}; }}\n",
            "template <class T> struct X {{}};\ntemplate <class T> void h(T a) {{ (void)requires(T y) {{ typename X<decltype({r})>; }}; }}\n",
            "template <class T> void h(T a) {{ (void)requires(T y) {{ {{ {r} + 1 }} noexcept; }}; }}\n",
            "template <class T> void h(T a) {{ (void)requires(T y) {{ sizeof(decltype({r} + 1)); }}; }}\n",
            // In the key: a trailing requires-clause (Kiln: `y` at depth 1).
            "template <class T> void h(T a) requires requires(T y) {{ requires requires(T z) {{ z + {r}; }}; }} {{}}\n",
        ] {
            let side = |r: &str| {
                let src = shape.replace("{r}", r).replace("{{", "{").replace("}}", "}");
                run(&src, |_, written, _| keys_and_digests(written))
            };
            let (a, b) = (side("y"), side("a"));
            let same: Vec<_> = a.iter().filter(|u| b.contains(u) && u.2.is_none()).collect();
            assert!(
                a.len() == b.len() && same.len() < a.len(),
                "one digest for two bodies: {shape}"
            );
        }
    }

    // WP-136 fix round 1 (M15): `number_all` skips failed substitution
    // specialisations and closures owned by them, so nothing of their partly
    // built declarations is numbered or read.
    #[test]
    fn wp136_number_all_skips_failed_substitution() {
        use slip_kiln::kiln::ast::decl::SubstFailedKind;

        let src = "template <class T> auto f(T t) -> decltype([] { return 1; }(), t.size());\n\
                   int f(...);\n\
                   int u() { return f(1); }\n";
        let (has_failed, has_closure_op) = run(src, |w, _, _| {
            let failed = w
                .ast
                .decls
                .subst_failed_decls()
                .into_iter()
                .find(|&(_, k)| k == SubstFailedKind::FunctionSignature)
                .map(|(d, _)| w.entity(d))
                .expect("failed f<int>");
            let closure = w
                .ast
                .decls
                .ids()
                .find(|&d| {
                    w.ast.decls.record(d).is_some_and(|r| r.lambda.is_some())
                        && w.ast.closure_owner(d) == Some(failed)
                })
                .expect("closure of failed f<int>");
            let op = w
                .ast
                .decls
                .record(closure)
                .and_then(|r| r.lambda)
                .and_then(|l| w.ast.exprs.lambdas.get(l).call_op)
                .map(|op| w.entity(op))
                .expect("call_op of closure");
            (w.local.numberings.contains_key(&failed), w.local.numberings.contains_key(&op))
        });
        assert!(!has_failed, "number_all must not number failed specialisation");
        assert!(!has_closure_op, "number_all must not number closure call_op of failed signature");
    }

    // WP-260 (WP-241 re-check b SF; digest-kinds §10.4): a closure owned by a
    // `ParmVar` linked to no function (a friend specialisation's prototype
    // parameter, or a parameter of a function-pointer type) has no stream that
    // numbers it and reports `Unsupported("local/closure-owner")`, not
    // `Unaccounted("local/owner")`.
    #[test]
    fn wp260_parm_var_without_function_owner_is_closure_owner() {
        let src = "struct X { int a; };\n\
                   template <class T> void ftn(T) {}\n\
                   struct FL { friend void ftn<>(int (*)[sizeof([] { return X{}; }())]); };\n\
                   void (*fp)(int (*)[sizeof([] { return X{}; }())]);\n";
        let got: Vec<Result<DeclId, Cause>> = run(src, |w, _, _| {
            let ast = w.ast;
            let mut out = Vec::new();
            for i in 1..=ast.exprs.lambdas.len() {
                let l = ast.exprs.lambdas.get(LambdaId::new(u32::try_from(i).expect("an index")));
                let owner = ast.closure_owner(ast.first(l.closure));
                assert!(
                    owner.is_some_and(|o| ast.decls.get(o).kind() == DeclKind::ParmVar),
                    "expected ParmVar closure_owner, got {owner:?}"
                );
                out.push(super::owner_res(w, l.closure));
            }
            out
        });
        assert_eq!(got, vec![Err(super::CLOSURE_OWNER), Err(super::CLOSURE_OWNER)]);
    }

    thread_local! {
        /// Test-only seam for WP-235 MF-1 (local variant of mutant X2): rescans
        /// `w.local.record.types.iter()` per local type in `local_type`.
        pub(super) static RESCAN_TYPES: std::cell::Cell<bool> =
            const { std::cell::Cell::new(false) };
    }

    /// WP-235 MF-1 permanent kill test (local variant of mutant X2): scanning
    /// `record.types.iter()` per local type in `local::local_type` must be
    /// metered by `WorkStack` so `local_steps` grows quadratically and fails
    /// the linear bound.
    #[test]
    fn wp235_mf1_local_types_rescan_is_killed_by_counter() {
        use std::fmt::Write as _;

        let make = |n: usize| {
            let mut s = String::from("int f() {\n  auto l0 = [] { return 0; };\n");
            for i in 1..n {
                let _ = writeln!(s, "  auto l{i} = [&] {{ return l{}() + 1; }};", i - 1);
            }
            let _ = write!(s, "  return l{}();\n}}\n", n - 1);
            s
        };
        let measure = |n: usize, rescan: bool| -> crate::DigestWork {
            struct Reset;
            impl Drop for Reset {
                fn drop(&mut self) {
                    RESCAN_TYPES.with(|c| c.set(false));
                }
            }
            let src = make(n);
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
                    let path = |_| Vec::new();
                    let input =
                        Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: None };
                    let rules = RuleTable::empty();
                    let opts = Options {
                        rules: &rules,
                        read_only: crate::ReadOnly::NO_FILE,
                        existing: &[],
                        existing_local: &[],
                        existing_openings: &[],
                        detail: Detail::All,
                        names: true,
                        rule_use: false,
                        reach_net: false,
                        tokens: &[],
                        owned_lists: false,
                        symbols: None,
                    };
                    RESCAN_TYPES.with(|c| c.set(rescan));
                    let _guard = Reset;
                    crate::digest_counted(&input, &opts).1
                },
            )
            .expect("parses")
        };

        let clean_small = measure(50, false);
        let clean_large = measure(500, false);
        assert!(clean_small.local_steps > 0);
        assert!(
            clean_large.local_steps <= clean_small.local_steps * 25,
            "clean local_steps must be linear: {} -> {}",
            clean_small.local_steps,
            clean_large.local_steps,
        );

        let x2_small = measure(50, true);
        let x2_large = measure(500, true);
        assert!(
            x2_large.local_steps > x2_small.local_steps * 25,
            "X2-local rescan must exceed 25x linear ratio: {} -> {}",
            x2_small.local_steps,
            x2_large.local_steps,
        );
    }

    /// What a key writes for `d` (`Walk::write_ref` with a key being
    /// computed): the bytes and the cause.
    fn in_key(w: &mut Walk<'_>, d: DeclId) -> (Vec<u8>, Option<Cause>) {
        w.in_key += 1;
        let mut s = Stream::new();
        w.write_ref(&mut s, d);
        w.in_key -= 1;
        (s.as_bytes().to_vec(), s.cause())
    }

    /// `Ref::outer` in a key: the owner's key, the form, the indices.
    fn key_outer_bytes(w: &mut Walk<'_>, owner: DeclId, form: u64, index: &[u64]) -> Vec<u8> {
        let KeyRes::Key { id, .. } = w.key(owner) else { panic!("no key") };
        let mut s = Stream::new();
        s.uv(crate::refs::REF_OUTER).digest(&id).uv(form);
        for &i in index {
            s.uv(i);
        }
        s.as_bytes().to_vec()
    }

    // `spec/landed/digest/WP-354.md` "The form." (WP-354): a key names a
    // variable by its owner's key and `Ast::local_index`, a structured
    // binding by its decomposition's index and its position, and a
    // parameter by its `ParamData` index; it takes no ordinal of the unit.
    #[test]
    fn wp354_a_key_names_a_local_by_owner_and_kiln_index() {
        let src = "struct P { int a; long b; };\n\
                   int f(int p, P q) {\n\
                     int v = 0;\n\
                     auto [s, t] = q;\n\
                     return p + v + s + int(t);\n\
                   }\n";
        with_walk(src, |w| {
            let ast = w.ast;
            let f = named(w, "f", DeclKind::Function)[0];
            let one = |w: &Walk<'_>, n: &str, k: DeclKind| named(w, n, k)[0];
            let (p, v) = (one(w, "p", DeclKind::ParmVar), one(w, "v", DeclKind::Var));
            let (s, t) = (one(w, "s", DeclKind::Binding), one(w, "t", DeclKind::Binding));
            let decomp = ast.decls.binding_decomp(s).expect("a decomposition");
            assert_eq!(ast.local_index(v), Some(0));
            assert_eq!(ast.local_index(decomp), Some(1));
            w.unit.next_local = 7;
            for (d, form, index) in [
                (v, super::KEY_LOCAL_VAR, vec![0]),
                (s, super::KEY_LOCAL_BINDING, vec![1, 0]),
                (t, super::KEY_LOCAL_BINDING, vec![1, 1]),
                (p, super::KEY_LOCAL_PARAM, vec![0]),
            ] {
                let (got, cause) = in_key(w, d);
                assert_eq!(cause, None, "{}", describe(w, d));
                assert_eq!(got, key_outer_bytes(w, f, form, &index), "{}", describe(w, d));
            }
            assert_eq!(w.unit.next_local, 7, "no ordinal taken");
            assert!(w.unit.locals.is_empty());
        });
    }

    // WP-354 review attack (1): two different locals are never keyed
    // equal. The same index in another owner (`g`'s and `h`'s `x`), a
    // shadowing variable (`h`'s inner `x`), a variable of the enclosing
    // function a lambda captures against the lambda's own (`k`), and one
    // variable of a pattern against its specialisation's (`m`).
    #[test]
    fn wp354_different_locals_have_different_keys() {
        let src = "void g() { int x = 0; (void)x; }\n\
                   void h() { int x = 0; { int x = 1; (void)x; } (void)x; }\n\
                   int k() { int c = 0; return [&] { int y = 0; return c + y; }(); }\n\
                   template <class T> int m() { int z = 0; return z; }\n\
                   int u = m<int>();\n";
        with_walk(src, |w| {
            let xs = named(w, "x", DeclKind::Var);
            assert_eq!(xs.len(), 3);
            let (c, y) = (named(w, "c", DeclKind::Var)[0], named(w, "y", DeclKind::Var)[0]);
            let zs = named(w, "z", DeclKind::Var);
            assert_eq!(zs.len(), 2, "the pattern's and the specialisation's");
            assert_eq!(w.ast.local_index(zs[0]), w.ast.local_index(zs[1]));
            assert_eq!(w.ast.local_index(c), w.ast.local_index(y));
            let mut seen: Vec<(Vec<u8>, String)> = Vec::new();
            for d in xs.into_iter().chain([c, y]).chain(zs) {
                let (bytes, cause) = in_key(w, d);
                assert_eq!(cause, None, "{}", describe(w, d));
                assert!(
                    seen.iter().all(|(b, _)| *b != bytes),
                    "{} keyed as {:?}",
                    describe(w, d),
                    seen.iter().find(|(b, _)| *b == bytes).map(|(_, n)| n)
                );
                seen.push((bytes, describe(w, d)));
            }
            // The same local, asked twice: the same bytes.
            let x = named(w, "x", DeclKind::Var)[0];
            assert_eq!(in_key(w, x), in_key(w, x));
        });
    }

    // WP-354: what Kiln gives no local index stays `key/local-ref` (an
    // init-capture variable, a label); the copies of one variable that a
    // `template for` expansion makes share their pattern's index, so the
    // index names no single variable: `key/local-shared`.
    #[test]
    fn wp354_an_unindexed_or_shared_local_is_refused() {
        let src = "struct P { int a; long b; };\n\
                   int f() { return [c = 1] { return c; }(); }\n\
                   int g() { l: return 0; }\n\
                   int h(P p) { int n = 0; template for (auto e : p) { int v = int(e); n += v; } return n; }\n";
        with_walk(src, |w| {
            let c = named(w, "c", DeclKind::Var)[0];
            assert_eq!(w.ast.local_index(c), None);
            assert_eq!(in_key(w, c).1, Some(super::KEY_LOCAL_REF));
            let l = named(w, "l", DeclKind::Label)[0];
            assert_eq!(in_key(w, l).1, Some(super::KEY_LOCAL_REF));
            let vs: Vec<DeclId> = named(w, "v", DeclKind::Var)
                .into_iter()
                .filter(|&v| {
                    w.ast.decls.get(v).ctx() == named(w, "h", DeclKind::Function).first().copied()
                })
                .collect();
            assert!(vs.len() >= 2, "the expansion's copies: {vs:?}");
            let shared: Vec<_> = vs.iter().filter(|&&v| w.ast.local_index(v).is_some()).collect();
            assert!(!shared.is_empty());
            for &v in shared {
                assert_eq!(in_key(w, v).1, Some(super::KEY_LOCAL_SHARED), "{}", describe(w, v));
            }
            // `n` has an index of its own.
            let n = named(w, "n", DeclKind::Var)[0];
            assert_eq!(in_key(w, n).1, None);
        });
    }
}
