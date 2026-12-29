//! The members of class instances whose key is their content (WP-908).
//!
//! A `static_assert` has no name to be keyed by, so its key is its content
//! (`spec/digest.md` §3.3). In an instance the content is resolved: a constructor
//! that another candidate's failed deduction left as the one selected is in it. If
//! the other image selects another one, each image has a unit that the other has
//! not, and one-sided derived keys are no finding (`spec/verify.md` §4 step 3).
//! With the class of each, the comparison sees that they are one member.

use std::collections::HashMap;

use slip_kiln::kiln::ast::DeclId;
use slip_model::digests::GroupClass;
use slip_model::relaxed::MemberContent;

use crate::keys::{Role, info};
use crate::units::Written;
use crate::walk::Walk;

/// One row per derived content-keyed unit of `written` that is a member of a class,
/// sorted.
pub(crate) fn of_instances(w: &Walk<'_>, written: &[Written]) -> Vec<MemberContent> {
    let ast = w.ast;
    let members: Vec<(DeclId, &Written)> = written
        .iter()
        .filter(|u| u.class == GroupClass::Derived && u.part.is_none())
        .filter_map(|u| {
            let kind = ast.decls.get(u.entity?).kind();
            matches!(info(kind).role, Role::Content(_)).then_some(())?;
            let class = w.entity(ast.decls.get(u.entity?).ctx()?);
            ast.decls.record(class).map(|_| (class, u))
        })
        .collect();
    if members.is_empty() {
        return Vec::new();
    }
    let keys: HashMap<DeclId, slip_model::Digest> = written
        .iter()
        .filter(|u| u.part.is_none() && u.view.is_none())
        .filter_map(|u| Some((u.entity?, u.key)))
        .collect();
    let mut out: Vec<MemberContent> = members
        .into_iter()
        .filter_map(|(class, u)| Some(MemberContent { class: *keys.get(&class)?, key: u.key }))
        .collect();
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use crate::bodies::tests::read;

    const HEAD: &str = "struct X { };
struct W { int v;
  template<class U, class = decltype(pick(0, U()))> constexpr W(U, int) : v(2) { }
  template<class U> constexpr W(U, long) : v(1) { } };
template<int> struct I { };
";

    // Another constructor that is selected gives another key in the same class. A
    // member of a template, one of a class without a template and one of no class
    // are declared units and compared as such.
    #[test]
    fn a_member_of_an_instance_is_listed_with_its_class() {
        let of = |pick: &str, std: &str| {
            let text = format!(
                "{pick}{HEAD}template<class T> struct S {{
  static_assert(W(T(), 0).v > 0); friend struct I<sizeof(T)>; static_assert(sizeof(T) > 0);
  int own() {{ static_assert(W(T(), 0).v > 0); return 1; }} }};
struct Plain {{ static_assert(sizeof(X) > 0); }};
static_assert(sizeof(S<X>) > 0);
int n = S<X>().own();"
            );
            read(&text, std, |_| ()).1.contents
        };
        for std in ["c++17", "c++20", "c++23"] {
            let (one, other) = (of("", std), of("struct X; constexpr int pick(int, X);\n", std));
            for rows in [&one, &other] {
                assert_eq!(rows.len(), 3, "{std}: {rows:?}");
                assert!(rows.is_sorted() && rows.iter().all(|m| m.class == rows[0].class));
            }
            assert_eq!(one[0].class, other[0].class, "{std}");
            let same = one.iter().filter(|m| other.contains(m)).count();
            assert_eq!(same, 2, "{std}: {one:?} {other:?}");
        }
    }
}
