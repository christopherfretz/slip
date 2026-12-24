//! The namespaces that declare an entity with C language linkage
//! (`spec/verify.md` §4.6, work package WP-622).
//!
//! Such an entity is a member of every namespace one of its declarations is
//! in ([dcl.link]/7), and its key names none of them. [`collect`] gives, for
//! each one with a unit, its different namespaces (its *homes*) in the order
//! its declarations first name them, each with the namespaces of the
//! pre-image it may stand for under the rules, and whether the definition is
//! in it.

use std::collections::BTreeSet;

use slip_kiln::kiln::ast::ids::DeclId;
use slip_model::Digest;
use slip_model::c_homes::{PlacedEntity, PlacedHome};
use slip_model::keys::{Key, Rule};

use crate::keys::KeyRes;
use crate::rule_use::Counting;
use crate::units::Written;
use crate::walk::Walk;

/// A home as the walk meets it.
struct Home {
    /// `None` for the global namespace.
    namespace: Option<DeclId>,
    /// A declaration in it is one the rules apply to.
    mapped: bool,
    defines: bool,
}

/// Every written entity with C language linkage and its homes, ascending by
/// key. Keys two entities share have the homes of both: their unit is
/// indeterminate (`units::mark_collisions`). `counting` is the walk's use of
/// its rules.
pub(crate) fn collect(
    w: &mut Walk<'_>,
    written: &[Written],
    counting: Option<&Counting>,
) -> Vec<PlacedEntity> {
    let emptied = emptied(w);
    let mut out: Vec<PlacedEntity> = Vec::new();
    for u in written.iter().filter(|u| u.part.is_none() && u.view.is_none()) {
        let Some(e) = u.entity.filter(|&e| w.keyed_c_linkage(e)) else { continue };
        let role = match counting {
            Some(c) => Some(c.kept_or_member(e)),
            None => w.rules.is_empty().then_some((false, false)),
        };
        let homes = homes(w, e).iter().map(|h| placed(w, h, role, &emptied)).collect();
        out.push(PlacedEntity { key: u.key, class: u.class, file: u.file.to_vec(), homes });
    }
    out.sort_by_key(|e| e.key);
    out.dedup_by(|next, kept| {
        let same = next.key == kept.key;
        if same {
            // Which homes are whose decides nothing: the image is refused for
            // the shared key's indeterminate unit.
            kept.homes.append(&mut next.homes);
        }
        same
    });
    out
}

/// The homes of `e`. A declaration at block scope, or a friend, is one of
/// the namespace around the function or class.
fn homes(w: &mut Walk<'_>, e: DeclId) -> Vec<Home> {
    let place = |w: &Walk<'_>, d: DeclId| {
        let ns = w.entity(w.ast.enclosing_namespace_by_ctx(d));
        (ns != w.entity(w.ast.tu)).then_some(ns)
    };
    let definition = crate::units::defining_decl(w, e).map(|d| place(w, d));
    let mut homes: Vec<Home> = Vec::new();
    for &d in w.redecls(e).iter().rev() {
        let namespace = place(w, d);
        // Ownership is not asked under no rule.
        let mapped =
            !w.rules.is_empty() && namespace.is_some_and(|ns| w.c_linkage_ns_view(d, ns).0);
        match homes.iter_mut().find(|h| h.namespace == namespace) {
            // One mapped declaration maps the home. KNOWN WRONG (WP-742) where
            // the rules make one namespace destination and source at once: a
            // read-only declaration in it hides that an owned one went on
            // (`wp622_known_wrong_images_are_accepted`).
            Some(h) => h.mapped |= mapped,
            None => homes.push(Home { namespace, mapped, defines: definition == Some(namespace) }),
        }
    }
    homes
}

/// The namespaces of the pre-image that home `h` stands for: itself,
/// and the one the rules map it to. `role` is whether the entity is in
/// `Declared.kept` and whether it is a member the rules move
/// (`Counting::kept_or_member`), `None` when the walk did not count that. The
/// homes of a kept one stand for themselves only, as does one no rule applies
/// to. A home in a namespace the rules move the members out of (`emptied`)
/// stands for no namespace as long as such a member is still in it. None
/// either where a key is not determinate, or without `role`.
fn placed(
    w: &mut Walk<'_>,
    h: &Home,
    role: Option<(bool, bool)>,
    emptied: &BTreeSet<Digest>,
) -> PlacedHome {
    let Some(ns) = h.namespace else {
        return PlacedHome { stands_for: vec![None], defines: h.defines };
    };
    let Some((kept, member)) = role else {
        return PlacedHome { stands_for: Vec::new(), defines: h.defines };
    };
    let own = key(w, ns, false);
    let mapped = if h.mapped { key(w, ns, true) } else { None };
    let mut stands_for = Vec::new();
    // `!h.mapped`: no rule applies to a declaration in an owned header that
    // only a read-only file includes, so it stays in an emptied namespace.
    if kept || !h.mapped || !member || !left(w, ns, emptied) {
        stands_for.extend(own.map(Some));
    }
    if !kept && mapped != own {
        stands_for.extend(mapped.map(Some));
    }
    PlacedHome { stands_for, defines: h.defines }
}

/// The keys the rules produce: those that the namespaces they move, and the
/// other entities they rename, have in the pre-image.
fn emptied(w: &Walk<'_>) -> BTreeSet<Digest> {
    let produced =
        |r: &Rule| Key { parent: r.to_parent, kind: r.kind, name: r.to_name.clone(), disc: r.disc };
    w.rules.rules().iter().map(|r| produced(r).id()).collect()
}

/// Whether `ns` or a namespace around it is one of `emptied`, or has no
/// determinate key.
fn left(w: &mut Walk<'_>, ns: DeclId, emptied: &BTreeSet<Digest>) -> bool {
    let mut level = Some(ns);
    while let Some(at) = level {
        // No key: `ns`'s own has the cause too, so `placed` has no `own` to
        // add and the answer decides nothing.
        if key(w, at, false).is_none_or(|k| emptied.contains(&k)) {
            return true;
        }
        level = w.enclosing_namespace(at);
    }
    false
}

/// Namespace `ns`'s determinate key, mapped by the rules or not.
fn key(w: &mut Walk<'_>, ns: DeclId, mapped: bool) -> Option<Digest> {
    match w.key_in(ns, Some(mapped)) {
        // A key with a cause names no home: the namespace's own unit is
        // indeterminate for that cause, so no image is accepted by it.
        KeyRes::Key { id, cause: None, .. } => Some(id),
        KeyRes::Key { .. } | KeyRes::None(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::ast::decl::DeclKind;

    use crate::decl_func::tests::{named, with_walk};

    /// verify.md §4.6: a friend declaration, and one at block scope, is one of
    /// the namespace around it, in whichever order the declarations come.
    #[test]
    fn a_home_is_the_namespace_around_the_declaration() {
        let first = "namespace a { extern \"C\" int f(int); }\n";
        let definition = "extern \"C\" int f(int v) { return v; }\n";
        for (inner, defines) in [
            ("extern \"C\" int f(int);", false),
            ("extern \"C\" { struct S { friend int f(int); }; }", false),
            ("extern \"C\" { struct S { friend int f(int v) { return v; } }; }", true),
            ("extern \"C\" { inline void g() { int f(int); } }", false),
        ] {
            let last = if defines { "" } else { definition };
            let src = format!("{first}namespace b {{ {inner} }}\n{last}");
            with_walk(&src, |w| {
                let f = named(w, "f", DeclKind::Function)[0];
                let ns = |w: &crate::walk::Walk<'_>, name| {
                    Some(w.entity(named(w, name, DeclKind::Namespace)[0]))
                };
                let mut want = vec![(ns(w, "a"), false), (ns(w, "b"), defines)];
                if !defines {
                    want.push((None, true));
                }
                let entity = w.entity(f);
                let homes: Vec<_> =
                    super::homes(w, entity).iter().map(|h| (h.namespace, h.defines)).collect();
                assert_eq!(homes, want, "{src}");
            });
        }
    }
}
