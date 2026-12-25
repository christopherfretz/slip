//! What a block-scope declaration that only makes names visible names, as
//! a unit of its own beside its function's (`spec/digest.md` §3.4 "At block
//! scope", §11; `spec/digest-kinds.md` §2.4, §11.12; WP-602, WP-613).
//!
//! **A using-directive or a namespace alias.** In an image where a
//! dependency also opens a namespace that declarations moved into, that
//! namespace has two view keys, and the image before the move, digested with
//! no rules, wrote one of them. The function cannot write either and be the
//! same in both images, so:
//!
//! - the **holder**, a declared unit whose own stream writes a body as the
//!   source has it, writes at the declaration's place its ordinal alone
//!   ([`write`]);
//! - the **nominee unit** of that ordinal, keyed under the holder's key,
//!   holds which of the two it is and what it names ([`units`]), so an edit
//!   of either is one finding, and offers the namespace's other view
//!   keys as alternates (`ns_refs::nominee_alternates`), as a declaration at
//!   namespace scope does (WP-143);
//! - a body an **instantiation** made writes only that one stands there,
//!   when a declared unit holds the text it was made from: nothing of the
//!   declaration depends on a template argument, and that text's unit
//!   holds it;
//! - an **operand unit** and a **derived unit** that reads the source, as the
//!   unit of a closure in a type does, write only that one stands there, when
//!   a declared unit has a nominee unit for the text;
//! - every other stream (a content-keyed unit's, a type's) writes what is
//!   named in place, with no alternate.
//!
//! Which of the five applies is read from the declarations alone, never
//! from the rules or from which files are read-only, so it is the same for
//! one entity in both images.
//!
//! **Every other kind** is written in place (`local::write_nominee`), so a
//! change is the function's. An indeterminate function is never `changed`,
//! and a closure in a type is in no stream. So there a declaration of any
//! kind has a nominee unit too, with the causes of that alone.

use std::collections::HashMap;
use std::sync::Arc;

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::source::Loc;
use slip_model::digests::GroupClass;
use slip_model::keys::{Key, KeyKind};

use crate::stream::{Stream, UNIT_TAG};
use crate::units::{Written, WrittenPart};
use crate::walk::Walk;

/// The first number after the tag of a declaration [`write`] writes, after
/// the forms of `ref` (`refs.rs`, `ns_refs.rs`): in a holder's own stream,
/// then the ordinal.
const MARK_OWN: u64 = 8;
/// In an instantiated body, an operand unit or a derived unit: nothing more.
const MARK_INSTANCE: u64 = 9;

/// Instantiations of instantiations followed to the text they were made
/// from; deeper, what is named is written in place.
const PATTERN_LIMIT: u32 = 64;

/// How the stream of the unit being written writes these declarations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Form {
    /// What is named, in place.
    #[default]
    InPlace,
    /// Not decided yet ([`form`]): the declaration the stream is read
    /// from, and whether the unit is a declared one's own.
    Undecided { from: DeclId, declared: bool },
    /// The ordinal: the unit's nominee unit holds the text.
    Own,
    /// Nothing more: another unit holds the text.
    Instance,
    /// As `Instance` where a declared unit has a nominee unit for the text,
    /// else as `InPlace`: a derived unit that no instantiation made.
    Derived,
}

/// The state of a unit (`walk::UnitState`), and what is left of it beside
/// the written unit.
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    form: Form,
    /// The directives and aliases written as a marker, by ordinal.
    own: Vec<DeclId>,
    /// The other declarations met: written in place, or in a closure the
    /// stream names and cannot write.
    met: Vec<DeclId>,
}

impl State {
    pub(crate) fn clear_for_pool(&mut self) {
        let State { form, own, met } = self;
        *form = Form::InPlace;
        *own = Vec::new();
        *met = Vec::new();
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.own.is_empty() && self.met.is_empty()
    }
}

/// The block-scope declarations of the image that only make names visible,
/// but for those an instantiation made, whose text another unit holds.
#[derive(Default)]
pub(crate) struct Named {
    /// By the closure types they stand in, at any depth.
    in_closure: HashMap<DeclId, Vec<DeclId>>,
    /// By the entity whose unit holds them. For one in a closure that is a
    /// derived unit, which has none of these units, that is the entity whose
    /// unit declares the closure.
    by_holder: HashMap<DeclId, Vec<DeclId>>,
    /// Those entities, by where the declaration is written.
    holder_at: HashMap<Loc, DeclId>,
}

/// Every declaration of [`Named`], made on first need.
fn named(w: &mut Walk<'_>) -> Arc<Named> {
    if let Some(n) = &w.block_names {
        return Arc::clone(n);
    }
    let ast = w.ast;
    let mut out = Named::default();
    for d in ast.decls.ids() {
        if !matches!(
            ast.decls.get(d).kind(),
            DeclKind::Using
                | DeclKind::UnresolvedUsingValue
                | DeclKind::UnresolvedUsingTypename
                | DeclKind::NamespaceAlias
                | DeclKind::UsingDirective
                | DeclKind::UsingEnum
        ) || !w.is_local(d)
            || crate::local::has_shadow_units(w, d)
            || crate::templ::made_by_instantiation(w, d)
        {
            continue;
        }
        let mut c = ast.decls.get(d).ctx();
        while let Some(x) = c {
            if crate::local::is_closure(w, x) {
                out.in_closure.entry(ast.first(x)).or_default().push(d);
            }
            c = ast.decls.get(x).ctx();
        }
        // One in a `static_assert` at namespace scope has the namespace for
        // its holder, and the assertion meets it.
        if let Some(e) = crate::local::declaring_unit(w, d)
            && ast.decls.get(e).kind() != DeclKind::Namespace
        {
            out.by_holder.entry(e).or_default().push(d);
            out.holder_at.insert(ast.decls.get(d).loc(), e);
        }
    }
    let out = Arc::new(out);
    w.block_names = Some(Arc::clone(&out));
    out
}

/// Begins the own stream of a unit read from `from`, or the stream of its
/// resolved unit `definition` read from `from` (`declared` is then false).
pub(crate) fn begin(w: &mut Walk<'_>, from: DeclId, declared: bool) {
    w.unit.nominees = State { form: Form::Undecided { from, declared }, ..State::default() };
}

/// Notes `d`, which has no marker, for the unit whose own stream it is
/// written into. The only other stream seen to come here numbers an owner,
/// and its unit state is dropped.
pub(crate) fn note(w: &mut Walk<'_>, d: DeclId) {
    if w.in_own_stream() && !w.unit.nominees.met.contains(&d) {
        w.unit.nominees.met.push(d);
    }
}

/// Notes what stands in closure type `t`, which the unit's stream names and
/// cannot write.
pub(crate) fn note_unwritten(w: &mut Walk<'_>, t: DeclId) {
    if w.in_own_stream() {
        let named = named(w);
        for &d in named.in_closure.get(&t).into_iter().flatten() {
            note(w, d);
        }
    }
}

/// Writes the block-scope using-directive or namespace alias `d` in the
/// stream it stands in. A marker has one tag for both kinds: which it is,
/// is in the unit.
pub(crate) fn write(w: &mut Walk<'_>, s: &mut Stream, d: DeclId, kind: DeclKind) {
    // A stream that is not kept as the unit's own (a type's, a key's, a
    // numbering's) is read by every unit that asks for it.
    let form = if w.unit.operands.writing > 0 {
        Form::Derived
    } else if w.in_own_stream() {
        form(w)
    } else {
        Form::InPlace
    };
    let form = match form {
        Form::Derived if has_unit(w, d) => Form::Instance,
        Form::Derived => Form::InPlace,
        form => form,
    };
    #[cfg(debug_assertions)]
    record(w, d, form);
    let written = match form {
        Form::Own | Form::Instance => DeclKind::UsingDirective,
        Form::InPlace | Form::Undecided { .. } | Form::Derived => kind,
    };
    s.tag(crate::tables::decl_kind::row(&written));
    match form {
        Form::Own => {
            // A declaration a stream meets twice has one ordinal.
            let own = &mut w.unit.nominees.own;
            let k = own.iter().position(|&x| x == d).unwrap_or_else(|| {
                own.push(d);
                own.len() - 1
            });
            s.uv(MARK_OWN).uv(k as u64);
        }
        Form::Instance => {
            s.uv(MARK_INSTANCE);
        }
        Form::InPlace | Form::Undecided { .. } | Form::Derived => {
            note(w, d);
            w.write_data_target(s, d, kind);
        }
    }
}

/// Whether the declared unit that holds the text of `d`, which may be an
/// instantiation's copy, has a nominee unit for it, or writes it in its own
/// stream ([`units`]).
fn has_unit(w: &mut Walk<'_>, d: DeclId) -> bool {
    let at = w.ast.decls.get(d).loc();
    named(w).holder_at.get(&at).is_some_and(|&e| {
        crate::units::unit_class(w, e) == Some(crate::units::UnitClass::Declared)
            && crate::units::declared_file(w, e).is_some()
    })
}

/// The form of the stream being written, decided when it first meets such
/// a declaration.
fn form(w: &mut Walk<'_>) -> Form {
    let Form::Undecided { from, declared } = w.unit.nominees.form else {
        return w.unit.nominees.form;
    };
    let form = if crate::templ::made_by_instantiation(w, from) {
        if text_is_held(w, from) { Form::Instance } else { Form::InPlace }
    } else if !declared {
        Form::Derived
    } else if holds_text(w, from) {
        Form::Own
    } else {
        Form::InPlace
    };
    w.unit.nominees.form = form;
    form
}

/// Whether the text the instantiated declaration `x` was made from is in
/// the own stream of a declared unit.
fn text_is_held(w: &mut Walk<'_>, mut x: DeclId) -> bool {
    for _ in 0..PATTERN_LIMIT {
        if !crate::templ::made_by_instantiation(w, x) {
            let Some(e) = crate::units::holding_unit(w, x) else { return false };
            return holds_text(w, e) && meets(w, x, e);
        }
        let pattern = crate::demand::pattern_of(w, x).filter(|&p| p != x);
        // A lambda's call operator is made with the body the lambda is in,
        // and has no pattern of its own: the body's text has it.
        let Some(next) = pattern.or_else(|| around(w, x)) else { return false };
        x = next;
    }
    false
}

/// Whether the stream of the unit `holder` meets the text of `x`, which is
/// in it or in a local type of it.
fn meets(w: &mut Walk<'_>, mut x: DeclId, holder: DeclId) -> bool {
    for _ in 0..PATTERN_LIMIT {
        x = w.entity(x);
        if x == holder {
            return true;
        }
        let Some(next) = around(w, x) else { return false };
        x = next;
    }
    false
}

/// The entity whose stream meets the declaration of `x`: the owner of the
/// local type `x` is a member of, else its context. `None` where no stream
/// meets it, as in a constant array bound, which is written as a value
/// (`spec/digest.md` §2.4): a local type there has no number.
fn around(w: &mut Walk<'_>, x: DeclId) -> Option<DeclId> {
    let c = w.ast.decls.get(x).ctx()?;
    if !crate::local::is_local_type(w, c) {
        return Some(c);
    }
    crate::local::type_number(w, c).ok()?;
    crate::local::owner(w, c)
}

/// Whether the entity of `d` has a declared unit whose own stream holds
/// the body, the initialiser or the constraint of the entity as the source
/// has it.
fn holds_text(w: &Walk<'_>, d: DeclId) -> bool {
    let ast = w.ast;
    let e = w.entity(d);
    if crate::units::unit_class(w, e) != Some(crate::units::UnitClass::Declared)
        || matches!(crate::keys::info(ast.decls.get(e).kind()).role, crate::keys::Role::Content(_))
        || crate::demand::definition_class(w, e)
        || crate::units::declared_file(w, e).is_none()
    {
        return false;
    }
    let read = crate::units::read_decl(w, e);
    let read = ast.template_info(read).and_then(|t| t.pattern).unwrap_or(read);
    ast.decls.function(read).is_some_and(|f| f.body.is_some())
        || ast.decls.var(read).is_some_and(|v| v.init.is_some())
        || ast.decls.field(read).is_some_and(|f| f.init.is_some())
        || ast.template_info(e).is_some_and(|t| t.constraint.is_some())
}

/// The nominee units of `owner`, beside whose stream `state` was left: one
/// for each directive and alias it wrote as a marker, and one for each
/// declaration its digest does not compare. Those are, of every unit, the
/// ones its stream did not meet, as in a closure in a type; and of an
/// indeterminate one, all it wrote in place. A derived unit has none, and
/// `state` alone can hold what an instantiation made.
///
/// The ordinals have no gap, and a marker's does not depend on what follows
/// it: whether the unit is determinate is known only once it is written.
pub(crate) fn units(w: &mut Walk<'_>, owner: &Written, state: &State) -> Vec<Written> {
    if owner.class == GroupClass::Derived {
        return Vec::new();
    }
    let State { own, met, .. } = state;
    let mut decls = own.clone();
    let named = named(w);
    for d in owner.entity.and_then(|e| named.by_holder.get(&e)).into_iter().flatten() {
        if !own.contains(d) && !met.contains(d) {
            decls.push(*d);
        }
    }
    if owner.cause().is_some() {
        decls.extend(met);
    }
    decls.iter().enumerate().map(|(k, &d)| unit(w, owner, k as u64, d)).collect()
}

fn unit(w: &mut Walk<'_>, owner: &Written, k: u64, d: DeclId) -> Written {
    #[cfg(debug_assertions)]
    w.nominee_notes.held.insert(w.ast.decls.get(d).loc());
    let mut s = Stream::new();
    stream(w, &mut s, owner.entity, d, None);
    let (hashed, causes) = s.finish_unit(UNIT_TAG);
    let hashed = w.hashed(hashed);
    let key = w.map_rule(Key::nominee_of(owner.key, k));
    let key = w.key_id(&key);
    Written {
        entity: owner.entity,
        read: owner.read,
        key,
        kind: KeyKind::Nominee,
        digest: hashed.digest,
        class: owner.class,
        file: Arc::clone(&owner.file),
        collided: false,
        view: None,
        stays: false,
        emitted: false,
        templated_stream: owner.templated_stream,
        operands: None,
        part: Some(Box::new(WrittenPart {
            owner: Some(owner.key),
            resolved: None,
            default_argument: None,
            substitution: None,
            nominee: Some((k, d)),
        })),
        cold: Written::make_cold(causes, None),
    }
}

/// The stream of a nominee unit of an entity `e` (digest-kinds §11.12): the
/// kind of `d` and what it names, or the namespace whose key is `instead`.
fn stream(
    w: &mut Walk<'_>,
    s: &mut Stream,
    e: Option<DeclId>,
    d: DeclId,
    instead: Option<slip_model::Digest>,
) {
    let saved = w.take_unit();
    w.unit.local.holder = e;
    let kind = w.ast.decls.get(d).kind();
    match w.ast.using_target(d) {
        Some(t) if matches!(kind, DeclKind::UsingDirective | DeclKind::NamespaceAlias) => {
            s.tag(crate::tables::decl_kind::row(&kind));
            w.write_block_nominee(s, d, t, instead);
        }
        _ => crate::local::write_nominee(w, s, d),
    }
    w.restore_unit(saved);
}

/// The second writing of the nominee unit of `d` (`trace.rs`).
pub(crate) fn again(w: &mut Walk<'_>, u: &Written, d: DeclId) -> crate::stream::Recording {
    let mut s = Stream::traced();
    stream(w, &mut s, u.entity, d, None);
    s.into_recording()
}

/// The digest of the nominee unit of `d` that names the namespace whose key
/// is `id`; `None` if it cannot be written.
pub(crate) fn naming(
    w: &mut Walk<'_>,
    e: Option<DeclId>,
    d: DeclId,
    id: slip_model::Digest,
) -> Option<slip_model::Digest> {
    let (names, bytes) = (w.names_off(), w.bytes);
    w.dropped += 1;
    let mut s = Stream::new();
    stream(w, &mut s, e, d, Some(id));
    let h = s.finish(UNIT_TAG);
    w.dropped -= 1;
    w.names_end(names);
    w.bytes = bytes;
    h.cause.is_none().then_some(h.digest)
}

/// Debug builds: where the text of each declaration is held, and where a
/// body relied on that ([`check`]).
#[cfg(debug_assertions)]
#[derive(Debug, Default)]
pub(crate) struct Notes {
    held: std::collections::HashSet<Loc>,
    relied: Vec<Loc>,
}

#[cfg(debug_assertions)]
fn record(w: &mut Walk<'_>, d: DeclId, form: Form) {
    if w.dropped > 0 || crate::local::numbering_mode(w) {
        return;
    }
    let loc = w.ast.decls.get(d).loc();
    if form == Form::Instance {
        w.nominee_notes.relied.push(loc);
    } else if !crate::templ::made_by_instantiation(w, d) {
        w.nominee_notes.held.insert(loc);
    }
}

/// Debug builds: every body that wrote a marker alone was made from a text
/// another unit holds.
#[cfg(debug_assertions)]
pub(crate) fn check(w: &Walk<'_>) {
    let Notes { held, relied } = &w.nominee_notes;
    assert!(
        relied.iter().all(|at| held.contains(at)),
        "a block-scope directive or alias whose nominee no unit holds"
    );
}
