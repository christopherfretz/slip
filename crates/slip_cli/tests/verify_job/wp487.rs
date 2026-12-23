//! Kiln AST §16.10 and sema-templates §6.4, Slip verify §5.2.
//! The C-linkage rename adds a better match through ADL only when the
//! default is instantiated. The dependent pattern itself is unchanged.
use super::{
    FindingKind, KeyKind, Parent, Rule, Status, Tree, VerdictKind, declared_of, kind, rename_ns,
    write,
};
#[path = "../../../../tests/common/wp487.rs"]
mod inputs;
use inputs::Case;

use super::oracle::image::clang_only;
use super::{oracle, proc};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Expected {
    SelectionChanges,
    OnlyDefaultChanges,
    StillPending,
}

fn clang_selection(tree: &Tree, source: &str, expected: i32) {
    let input = tree.base.join("oracle.cpp");
    let exe = tree.base.join("oracle");
    write(&input, &format!("{source}\nint main() {{ return use(); }}\n"));
    let built =
        oracle::oracle().link().arg("-std=c++20").arg(&input).arg("-o").arg(&exe).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    assert_eq!(proc::built(&exe).status().unwrap().code(), Some(expected));
}

fn check(name: &str, case: Case, expected: Expected) {
    let (owner, position) = case.slot();
    let [pre, post] = case.images();
    let tree = Tree::new(name, &[("a.cpp", &pre)]);
    write(&tree.post.join("a.cpp"), &post);
    if expected == Expected::SelectionChanges {
        clang_selection(&tree, &pre, 1);
        clang_selection(&tree, &post, 2);
    }
    let rule = Rule {
        kind: KeyKind::Function,
        parent: Parent::CLinkage,
        to_parent: Parent::CLinkage,
        ..rename_ns("fresh", "old")
    };
    let params = tree.params(declared_of(&tree, rule, &[]));
    for args in [["-fclang-compat=19"], ["-fclang-compat=22"]] {
        let o = tree.observer_of("a.cpp", &args);
        let m = tree.map(&o);
        assert_eq!(m.outcome.status, Status::Ok, "{name}: {:?}", m.outcome);
        let v = tree.verify_with(&o, &params).unwrap();
        assert_eq!(v.outcome.status, Status::Ok, "{name}: {:?}", v.outcome);
        assert!(v.by_outcome.is_none(), "{name} {args:?}: {:?}", v.by_outcome);
        let findings = &v.verdict.as_ref().unwrap().findings;
        if expected == Expected::StillPending {
            assert_eq!(kind(&v), VerdictKind::Verified, "{name} {args:?}: {findings:?}");
            assert!(findings.is_empty());
        } else {
            assert_eq!(kind(&v), VerdictKind::Mismatch, "{name} {args:?}");
            let default = format!("{owner}::<default_argument {position}>");
            assert!(
                findings.iter().any(|f| f.kind == FindingKind::DerivedChanged
                    && f.name == default
                    && f.pre != f.post),
                "{findings:?}"
            );
            let changed = expected == Expected::SelectionChanges;
            assert_eq!(findings.len(), 1 + usize::from(changed), "{findings:?}");
            assert_eq!(
                findings.iter().any(|f| f.kind == FindingKind::Changed
                    && f.name == "use()"
                    && f.pre != f.post),
                changed,
                "{findings:?}"
            );
        }
    }
}

#[test]
fn wp487_enable_if_read_default_changes_selection() {
    let _attribute = clang_only("`enable_if`");
    check("read", Case::Read, Expected::SelectionChanges);
}

#[test]
fn wp487_enable_if_read_default_without_dependent_return() {
    let _attribute = clang_only("`enable_if`");
    check("plain", Case::Plain, Expected::SelectionChanges);
}

#[test]
fn wp487_enable_if_unread_default() {
    check("unread", Case::Unread, Expected::OnlyDefaultChanges);
}

#[test]
fn wp487_enable_if_false_condition() {
    check("false", Case::False, Expected::OnlyDefaultChanges);
}

#[test]
fn wp487_enable_if_losing_candidate() {
    check("loses", Case::Loses, Expected::OnlyDefaultChanges);
}

#[test]
fn wp487_enable_if_c_variadic_skips_default() {
    check("variadic", Case::Variadic, Expected::StillPending);
}

#[test]
fn wp487_enable_if_dropped_before_check() {
    check("dropped", Case::Dropped, Expected::StillPending);
}
