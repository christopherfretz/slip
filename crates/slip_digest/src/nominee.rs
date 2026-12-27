//! What a block-scope declaration that only makes names visible names, as
//! a unit beside its function's (`spec/digest-kinds.md` §11.12; WP-602).
//!
//! The stream such a declaration stands in holds what it names
//! (`local::write_decl`), so a change is the function's. An indeterminate
//! function is never `changed`, and a closure in a type is in no stream. So
//! there each declaration has a **nominee unit**, keyed under the function's
//! key by its ordinal: its kind and what it names, with the causes of that
//! alone.

use std::collections::HashMap;
use std::sync::Arc;

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_model::digests::GroupClass;
use slip_model::keys::{Key, KeyKind};

use crate::stream::{Stream, UNIT_TAG};
use crate::units::{Written, WrittenPart};
use crate::walk::Walk;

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
        }
    }
    let out = Arc::new(out);
    w.block_names = Some(Arc::clone(&out));
    out
}

/// Notes `d` for the unit whose own stream it is written into. The only other
/// stream seen to come here numbers an owner, and its unit state is dropped.
pub(crate) fn note(w: &mut Walk<'_>, d: DeclId) {
    if w.in_own_stream() && !w.unit.nominees.contains(&d) {
        w.unit.nominees.push(d);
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

/// The nominee units of `owner`, whose stream met `met`: for each
/// declaration the digest of `owner` does not compare. That is every one of
/// an indeterminate unit, and of a determinate one those in a closure that is
/// in no stream, as one in a type is. A derived unit has none, and `met` alone
/// can hold what an instantiation made.
pub(crate) fn units(w: &mut Walk<'_>, owner: &Written, met: &[DeclId]) -> Vec<Written> {
    if owner.class == GroupClass::Derived {
        return Vec::new();
    }
    let mut decls = if owner.cause().is_some() { met.to_vec() } else { Vec::new() };
    let named = named(w);
    for d in owner.entity.and_then(|e| named.by_holder.get(&e)).into_iter().flatten() {
        if !met.contains(d) {
            decls.push(*d);
        }
    }
    decls.iter().enumerate().map(|(k, &d)| unit(w, owner, k as u64, d)).collect()
}

fn unit(w: &mut Walk<'_>, owner: &Written, k: u64, d: DeclId) -> Written {
    let mut s = Stream::new();
    stream(w, &mut s, owner, d);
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

fn stream(w: &mut Walk<'_>, s: &mut Stream, owner: &Written, d: DeclId) {
    let saved = w.take_unit();
    w.unit.local.holder = owner.entity;
    crate::local::write_nominee(w, s, d);
    w.restore_unit(saved);
}

/// The second writing of the nominee unit of `d` (`trace.rs`).
pub(crate) fn again(w: &mut Walk<'_>, u: &Written, d: DeclId) -> crate::stream::Recording {
    let mut s = Stream::traced();
    stream(w, &mut s, u, d);
    s.into_recording()
}
