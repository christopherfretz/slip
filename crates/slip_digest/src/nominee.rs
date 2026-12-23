//! What a block-scope using-directive or namespace alias names, as a unit
//! of its own beside its function's (`spec/digest.md` §3.4 "At block
//! scope", §11; `spec/digest-kinds.md` §2.4, §11.12; WP-613).
//!
//! In an image where a dependency also opens a namespace that
//! declarations moved into, that namespace has two view keys, and the
//! image before the move, digested with no rules, wrote one of them. The
//! function cannot write either and be the same in both images, so:
//!
//! - the **holder**, a declared unit whose own stream writes a body as the
//!   source has it, writes at the declaration's place which kind it is and
//!   its ordinal ([`write`]), never what it names;
//! - the **nominee unit** of that ordinal, keyed under the holder's key,
//!   holds what it names ([`units`]), and offers the namespace's other view
//!   keys as alternates ([`alternates`]), as a declaration at namespace
//!   scope does (WP-143);
//! - a body an **instantiation** made writes the kind alone, when a
//!   declared unit holds the text it was made from: what the declaration
//!   names does not depend on a template argument, and that text's unit
//!   holds it;
//! - every other stream (a content-keyed unit's, a type's, an instantiated
//!   default argument's) writes what is named in place, with no alternate.
//!
//! Which of the four applies is read from the declarations alone, never
//! from the rules or from which files are read-only, so it is the same for
//! one entity in both images.

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_model::digests::GroupClass;
use slip_model::keys::{Key, KeyKind};

use crate::Cause;
use crate::keys::KeyRes;
use crate::stream::{Stream, UNIT_TAG};
use crate::units::{Written, WrittenPart};
use crate::walk::Walk;

/// The first number of the row [`write`] writes, after the forms of `ref`
/// (`refs.rs`, `ns_refs.rs`): in a holder's own stream, then the kind and
/// the ordinal.
const MARK_OWN: u64 = 8;
/// In an instantiated body: then the kind.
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
    Undecided {
        from: DeclId,
        declared: bool,
    },
    /// The kind and the ordinal: the unit holds the text.
    Own,
    /// The kind: another unit holds the text.
    Instance,
}

/// The state of a unit (`walk::UnitState`).
#[derive(Debug, Default)]
pub(crate) struct State {
    form: Form,
    /// The declarations met, by ordinal.
    decls: Vec<DeclId>,
}

impl State {
    pub(crate) fn clear_for_pool(&mut self) {
        let State { form, decls } = self;
        *form = Form::InPlace;
        *decls = Vec::new();
    }
}

/// Begins the own stream of a unit read from `from`, or the stream of its
/// resolved unit `definition` read from `from` (`declared` is then false).
pub(crate) fn begin(w: &mut Walk<'_>, from: DeclId, declared: bool) {
    w.unit.nominees = State { form: Form::Undecided { from, declared }, decls: Vec::new() };
}

/// The declarations whose nominee units the stream asks for, by ordinal.
pub(crate) fn finish(w: &mut Walk<'_>) -> Vec<DeclId> {
    std::mem::take(&mut w.unit.nominees.decls)
}

/// Writes the block-scope using-directive or namespace alias `d` into the
/// stream it stands in.
pub(crate) fn write(w: &mut Walk<'_>, s: &mut Stream, d: DeclId, kind: DeclKind) {
    // A stream that is not kept as the unit's own (a type's, a key's, a
    // numbering's) is read by every unit that asks for it.
    let form = if w.in_own_stream() { form(w) } else { Form::InPlace };
    #[cfg(debug_assertions)]
    note(w, d, form);
    match form {
        Form::Own => {
            // A declaration a stream meets twice has one ordinal.
            let decls = &mut w.unit.nominees.decls;
            let k = decls.iter().position(|&x| x == d).unwrap_or_else(|| {
                decls.push(d);
                decls.len() - 1
            });
            s.uv(MARK_OWN).uv(kind_code(kind)).uv(k as u64);
        }
        Form::Instance => {
            s.uv(MARK_INSTANCE).uv(kind_code(kind));
        }
        Form::InPlace | Form::Undecided { .. } => w.decl_data(s, d, kind),
    }
}

fn kind_code(kind: DeclKind) -> u64 {
    match kind {
        DeclKind::UsingDirective => KeyKind::UsingDirective.code(),
        _ => KeyKind::NamespaceAlias.code(),
    }
}

/// The form of the stream being written, decided when it first meets such
/// a declaration.
fn form(w: &mut Walk<'_>) -> Form {
    let Form::Undecided { from, declared } = w.unit.nominees.form else {
        return w.unit.nominees.form;
    };
    let form = if crate::templ::made_by_instantiation(w, from) {
        if text_is_held(w, from) { Form::Instance } else { Form::InPlace }
    } else if declared && holds_text(w, from) {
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
        || matches!(
            crate::keys::info(ast.decls.get(e).kind()).role,
            crate::keys::Role::Content(_)
        )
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

/// The nominee units of `owner`, one for each of `decls`, in order.
pub(crate) fn units(w: &mut Walk<'_>, owner: &Written, decls: &[DeclId]) -> Vec<Written> {
    decls.iter().enumerate().map(|(k, &d)| unit(w, owner, k as u64, d)).collect()
}

/// The nominee unit `k` of `owner`: declared, in its group, with the causes
/// of its own row and of the owner's key.
fn unit(w: &mut Walk<'_>, owner: &Written, k: u64, d: DeclId) -> Written {
    let mut s = Stream::new();
    stream(w, &mut s, owner.entity, d, None);
    let (h, mut causes) = s.finish_unit(UNIT_TAG);
    let h = w.hashed(h);
    if let Some(e) = owner.entity {
        match w.key(e) {
            KeyRes::Key { cause: None, .. } => {}
            KeyRes::Key { cause: Some(c), .. } => causes.add(c),
            KeyRes::None(c) => causes.add(c.unwrap_or(Cause::Unaccounted("key/none"))),
        }
    }
    let key = w.map_rule(Key::nominee_of(owner.key, k));
    let key = w.key_id(&key);
    Written {
        entity: owner.entity,
        read: owner.read,
        key,
        kind: KeyKind::Nominee,
        digest: h.digest,
        class: GroupClass::Declared,
        file: std::sync::Arc::clone(&owner.file),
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
    s.uv(kind_code(w.ast.decls.get(d).kind()));
    match w.ast.using_target(d) {
        Some(t) => w.write_block_nominee(s, d, t, instead),
        None => {
            s.uv(crate::refs::REF_NONE).indeterminate(Cause::Unaccounted("DeclNode/data-target"));
        }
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
    held: std::collections::HashSet<slip_kiln::kiln::source::Loc>,
    relied: Vec<slip_kiln::kiln::source::Loc>,
}

#[cfg(debug_assertions)]
fn note(w: &mut Walk<'_>, d: DeclId, form: Form) {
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

/// Debug builds: every body that wrote the kind alone was made from a text
/// another unit holds.
#[cfg(debug_assertions)]
pub(crate) fn check(w: &Walk<'_>) {
    let Notes { held, relied } = &w.nominee_notes;
    assert!(
        relied.iter().all(|at| held.contains(at)),
        "a block-scope directive or alias whose nominee no unit holds"
    );
}
