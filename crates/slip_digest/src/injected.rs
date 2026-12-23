//! Friend definitions an instantiation writes onto an entity that is
//! declared elsewhere too.
//!
//! Instantiating a class specialisation, or a member class of one, declares
//! its friends. A friend function or function template defined there
//! defines its entity from that moment on. When the entity has another
//! declaration, one that is not in the same specialisation, a program can
//! name it without asking for the class, and so read whether the class has
//! been instantiated yet. A friend declared in its specialisation only is
//! found through that class alone and is not one of these.

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, Defaulted};
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::keys::{Key, Parent};

use crate::Cause;
use crate::keys::KeyRes;
use crate::stream::{Recording, Stream};
use crate::units::Written;
use crate::walk::Walk;

/// Kiln's tables say in which top-level declaration a class was completed,
/// but not where inside it, nor its order against the initialization of
/// variables, nor whether a compiler may instantiate it later. Images that
/// agree there can still differ in value, so the friend's presence refuses.
const DEFINED_BY_INSTANTIATION: Cause = Cause::Unaccounted("effects/injected-friend");

/// The unit of each friend an instantiation defines (`spec/digest.md`
/// §2.1a), one for each friend. Most translation units have none.
pub(crate) fn units(w: &mut Walk<'_>, written: &[Written]) -> Vec<Written> {
    let mut out: Vec<Written> = Vec::new();
    for i in injected(w) {
        let friend = w.entity(i.decl);
        let key = key_of(w, i.decl).unwrap_or_else(|| {
            // The fallback key the friend's own unit was written under.
            let own = written.iter().find(|u| u.entity == Some(friend) && u.owner().is_none());
            own.map_or_else(
                || Key { parent: Parent::Root, ..Key::injected_friend(Digest([0; 32])) },
                |u| Key::injected_friend(u.key),
            )
        });
        if out.iter().any(|u| u.key == key.id()) {
            continue;
        }
        let mut s = Stream::new();
        write(&mut s);
        let mut unit = crate::units::unit_wide(w, key, GroupClass::Tu, s);
        unit.read = Some(i.decl);
        out.push(unit);
    }
    out
}

/// The key of the unit for the friend `d`, under the friend's own; `None`
/// if that has none and its unit was written under a fallback key.
pub(crate) fn key_of(w: &mut Walk<'_>, d: DeclId) -> Option<Key> {
    match w.key(w.entity(d)) {
        KeyRes::Key { id, .. } => Some(Key::injected_friend(id)),
        KeyRes::None(_) => None,
    }
}

/// The unit's stream: a single 0, and its cause. The key names the friend.
fn write(s: &mut Stream) {
    s.count(0).indeterminate(DEFINED_BY_INSTANTIATION);
}

/// The second writing of a unit (`trace.rs`).
pub(crate) fn again() -> Recording {
    let mut s = Stream::traced();
    write(&mut s);
    s.into_recording()
}

/// A friend definition an instantiation made for an entity with a
/// declaration elsewhere.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Injected {
    /// The friend's declaration, the function template's for a template.
    pub(crate) decl: DeclId,
    /// The specialisation, or the member class of one, that declares it.
    pub(crate) class: DeclId,
}

/// Every [`Injected`] of the unit, in the order Kiln made the declarations.
///
/// The class counts however it was instantiated: an explicit instantiation
/// that follows an implicit one takes over the kind Kiln records, and says
/// nothing of when the class was instantiated.
pub(crate) fn injected(w: &Walk<'_>) -> Vec<Injected> {
    let ast = w.ast;
    ast.decls
        .ids()
        .filter_map(|d| {
            let n = ast.decls.get(d);
            let template = n.kind() == DeclKind::FunctionTemplate;
            // What a template holds is no instantiation: a member template of
            // an instantiated class, or the function a friend template
            // describes.
            if (!template && ast.decls.function(d).is_none()) || n.has(DeclFlags::DEPENDENT_CTX) {
                return None;
            }
            let class = ast.decls.lexical_ctx(d)?;
            if Some(class) == n.ctx() || ast.decls.record(class).is_none() {
                return None;
            }
            let instantiated = matches!(
                crate::templ::governing_kind(w, class),
                Some(
                    SpecKind::ImplicitInstantiation
                        | SpecKind::ExplicitInstantiationDeclaration
                        | SpecKind::ExplicitInstantiationDefinition
                )
            );
            let elsewhere = || ast.redecls_of(d).any(|x| ast.decls.lexical_ctx(x) != Some(class));
            (instantiated && defined(w, d) && elsewhere()).then_some(Injected { decl: d, class })
        })
        .collect()
}

/// Whether the friend `d` is a definition: it has a body, or the
/// declaration it was instantiated from has one (Kiln instantiates a body
/// only when it is needed), or it is deleted or defaulted there.
fn defined(w: &Walk<'_>, d: DeclId) -> bool {
    let ast = w.ast;
    let function = |x: DeclId| {
        if ast.decls.get(x).kind() == DeclKind::FunctionTemplate {
            ast.template_info(x).and_then(|t| t.pattern)
        } else {
            Some(x)
        }
    };
    let defines = |x: DeclId| {
        function(x).and_then(|f| ast.decls.function(f)).is_some_and(|f| {
            f.body.is_some() || f.spec.is_deleted() || f.spec.defaulted() != Defaulted::No
        })
    };
    let mut x = d;
    for _ in 0..PATTERN_LIMIT {
        if defines(x) {
            return true;
        }
        match ast.instantiated_from(x) {
            Some(p) if p != x => x = p,
            _ => return false,
        }
    }
    false
}

/// Patterns [`defined`] follows at most: a member class of a nested
/// template has one per level.
const PATTERN_LIMIT: usize = 64;

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::ast::decl::FriendKind;

    use super::injected;
    use crate::decl_func::tests::with_walk;

    const TAG: &str = "struct Tag { friend constexpr int flag(Tag); };\n";

    /// `name in class` of every friend definition found in `src`.
    fn found(src: &str) -> Vec<String> {
        with_walk(src, |w| {
            injected(w)
                .into_iter()
                .map(|i| {
                    assert_ne!(w.ast.decls.get(i.decl).misc().friend(), FriendKind::None);
                    let name = |d| crate::names::display_name(w.ast, d);
                    format!("{} in {}", name(i.decl), name(i.class))
                })
                .collect()
        })
    }

    fn one(src: &str) {
        let f = found(src);
        assert_eq!(f.len(), 1, "{src}\n{f:?}");
    }

    fn none(src: &str) {
        assert_eq!(found(src), Vec::<String>::new(), "{src}");
    }

    #[test]
    fn a_friend_declared_elsewhere_and_defined_by_an_instantiation() {
        let inj =
            "template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\n";
        one(&format!("{TAG}{inj}int z = sizeof(Inj<int>);\n"));
        // Named, and so called, or not: the definition is there.
        one(&format!("{TAG}{inj}int z = sizeof(Inj<int>);\nint c = flag(Tag{{}});\n"));
        // An explicit instantiation, before or after an implicit one.
        one(&format!("{TAG}{inj}template struct Inj<int>;\n"));
        one(&format!("{TAG}{inj}int z = sizeof(Inj<int>);\ntemplate struct Inj<int>;\n"));
        one(&format!("{TAG}{inj}extern template struct Inj<int>;\nint z = sizeof(Inj<int>);\n"));
        // The other declaration written last.
        one(
            "struct Tag {};\ntemplate <class T> struct Inj { friend int flag(Tag) { return 1; } };\n\
             int z = sizeof(Inj<int>);\nint flag(Tag);\n",
        );
        // In a block.
        one(
            "struct Tag {};\ntemplate <class T> struct Inj { friend int flag(Tag) { return 1; } };\n\
             int z = sizeof(Inj<int>);\nint g() { int flag(Tag); return flag(Tag{}); }\n",
        );
        // The other declaration in another specialisation.
        one("template <int N> struct Rd { friend constexpr int flag(Rd); };\n\
             template <int N> struct Inj { friend constexpr int flag(Rd<N>) { return 1; } };\n\
             int y = sizeof(Rd<1>), z = sizeof(Inj<1>);\n");
        // Deleted, which only an entity's first declaration can be.
        one("struct Tag {};\ntemplate <class T> struct Inj { friend int flag(Tag) = delete; };\n\
             int z = sizeof(Inj<int>);\nint flag(Tag);\n");
        // Defaulted there: a definition before anything needs its body.
        one("template <class T> struct Inj {\n\
             friend constexpr bool operator==(const Inj &, const Inj &) noexcept = default; };\n\
             int z = sizeof(Inj<int>);\n\
             constexpr bool operator==(const Inj<int> &, const Inj<int> &) noexcept;\n");
    }

    #[test]
    fn a_member_class_a_partial_specialisation_and_a_base() {
        let def = "friend constexpr int flag(Tag) { return 1; }";
        one(&format!(
            "{TAG}template <class T> struct Inj {{ struct In {{ {def} }}; }};\n\
             int z = sizeof(Inj<int>::In);\n"
        ));
        one(&format!(
            "{TAG}template <class T> struct Inj {{ struct M {{ struct In {{ {def} }}; }}; }};\n\
             int z = sizeof(Inj<int>::M::In);\n"
        ));
        one(&format!(
            "{TAG}template <class T> struct Inj {{ template <class U> struct In {{ {def} }}; }};\n\
             int z = sizeof(Inj<int>::In<char>);\n"
        ));
        one(&format!(
            "{TAG}template <class T> struct Inj {{}};\ntemplate <class T> struct Inj<T *> {{ {def} }};\n\
             int z = sizeof(Inj<int *>);\n"
        ));
        one(&format!(
            "{TAG}template <class T> struct Inj {{ {def} }};\n\
             template <class T> struct D : Inj<T> {{}};\nint z = sizeof(D<int>);\n"
        ));
    }

    #[test]
    fn a_friend_function_template() {
        let def = "template <class T> struct Inj { template <class U> friend int flag(Tag, U) { return 1; } };\n";
        one(&format!(
            "struct Tag {{ template <class U> friend int flag(Tag, U); }};\n{def}int z = sizeof(Inj<int>);\n"
        ));
        one(&format!(
            "struct Tag {{}};\ntemplate <class U> int flag(Tag, U);\n{def}int z = sizeof(Inj<int>);\n"
        ));
        none(&format!("struct Tag {{}};\n{def}int z = sizeof(Inj<int>);\n"));
        one("struct Tag {};\ntemplate <class U> int flag(Tag);\n\
             template <class T> struct Inj { template <class U> friend int flag(Tag) { return 1; } };\n\
             int z = sizeof(Inj<int>);\n");
    }

    #[test]
    fn what_is_not_one() {
        // Not instantiated, or a member class that is not.
        none(&format!(
            "{TAG}template <class T> struct Inj {{ friend constexpr int flag(Tag) {{ return 1; }} }};\n\
             Inj<int> *p;\n"
        ));
        none(&format!(
            "{TAG}template <class T> struct Inj {{ struct In {{ friend constexpr int flag(Tag) {{ return 1; }} }}; }};\n\
             int z = sizeof(Inj<int>);\n"
        ));
        none(&format!(
            "{TAG}template <class T> struct Inj {{ template <class U> struct In {{\n\
             friend constexpr int flag(Tag) {{ return 1; }} }}; }};\nint z = sizeof(Inj<int>);\n"
        ));
        // Hidden: declared in its specialisation only.
        none(
            "template <class T> struct Inj { friend int flag(Inj) { return 1; } };\n\
              int z = sizeof(Inj<int>), y = sizeof(Inj<char>);\n",
        );
        none(
            "template <class T> struct Inj { friend int flag(Inj); friend int flag(Inj) { return 1; } };\n\
              int z = sizeof(Inj<int>);\n",
        );
        // Declared only, and defined at namespace scope.
        none(
            "struct Tag {};\ntemplate <class T> struct Inj { friend int flag(Tag); };\n\
              int flag(Tag) { return 1; }\nint z = sizeof(Inj<int>);\n",
        );
        // Written in source: no instantiation makes it.
        none(
            "struct Tag { friend int flag(Tag); };\nstruct S { friend int flag(Tag) { return 1; } };\n",
        );
        none(
            "struct Tag { friend int flag(Tag); };\ntemplate <class T> struct Inj {};\n\
              template <> struct Inj<int> { friend int flag(Tag) { return 1; } };\nint z = sizeof(Inj<int>);\n",
        );
    }
}
