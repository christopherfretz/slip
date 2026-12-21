//! Kiln AST §16.10 and sema-templates §6.4, Slip verify §5.2.
//! The C-linkage rename adds a better match through ADL only when the
//! default is instantiated. The dependent pattern itself is unchanged.
use super::{
    FindingKind, KeyKind, Parent, Rule, Status, Tree, VerdictKind, declared_of, kind, rename_ns,
    write,
};
use slip_kiln::kiln::ast::{DeclId, decl::ParamData};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

#[path = "../../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../../tests/common/proc.rs"]
mod proc;

const READ: &str = r#"struct PM { operator int() const; };
namespace M {
  char fresh(long);
  template<class T> struct id { using type = int; };
  template<class T> typename id<T>::type f(T, int x = sizeof(fresh(T{})))
      __attribute__((enable_if(x == 1, ""))) { return 1; }
  inline int f(...) { return 2; }
}
int use() { return M::f(PM{}); }"#;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Expected {
    SelectionChanges,
    OnlyDefaultChanges,
    StillPending,
}

// Read the pair from the first declaration independently of the verdict.
// The pattern also has a parameter named x, so require the instantiated owner.
fn check_pair(source: &str, args: &[&str], owner: &str, materialized: bool) {
    let files = [("a.cpp", source)];
    let snippet = Snippet { files: &files, main: "a.cpp", include: &[""], std: "c++20" };
    let extra = Extra { args, ..Extra::default() };
    parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let ast = p.ast;
        let pairs: Vec<_> = ast
            .decls
            .ids()
            .filter_map(|d| {
                let f = ast.decls.function(d)?;
                if ast.first(d) != d || slip_digest::display_name(ast, d) != owner {
                    return None;
                }
                let x = ast.lists.iter::<DeclId>(f.params).last()?;
                let param = ast.decls.param(x)?;
                Some((
                    param.default_arg.is_some(),
                    param.flags & ParamData::DEFAULT_ARG_PENDING != 0,
                ))
            })
            .collect();
        assert_eq!(pairs, [(materialized, true)], "{owner} {args:?}: {source}");
    })
    .unwrap();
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

fn check(name: &str, source: &str, owner: &str, position: u16, expected: Expected) {
    let pre = format!("extern \"C\" int old(int x) {{ return x; }}\n{source}\n");
    let post = format!("extern \"C\" int fresh(int x) {{ return x; }}\n{source}\n");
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
        for text in [&pre, &post] {
            check_pair(text, &args, owner, expected != Expected::StillPending);
        }
    }
}

const F: &str = "M::f<PM>(PM, int)";

#[test]
fn wp487_enable_if_read_default_changes_selection() {
    check("read", READ, F, 1, Expected::SelectionChanges);
}

#[test]
fn wp487_enable_if_read_default_without_dependent_return() {
    let source = READ.replace("typename id<T>::type f", "int f");
    check("plain", &source, F, 1, Expected::SelectionChanges);
}

#[test]
fn wp487_enable_if_unread_default() {
    check("unread", &READ.replace("x == 1", "true"), F, 1, Expected::OnlyDefaultChanges);
}

#[test]
fn wp487_enable_if_false_condition() {
    check("false", &READ.replace("x == 1", "false"), F, 1, Expected::OnlyDefaultChanges);
}

#[test]
fn wp487_enable_if_losing_candidate() {
    // Neither overload is a perfect match. The short promotes to int
    // and converts to long, so the template is checked and loses.
    let source = READ
        .replace("x == 1", "true")
        .replace("inline int f(...)", "inline int f(PM, int)")
        .replace("f(T, int x", "f(T, long, int x")
        .replace("M::f(PM{})", "M::f(PM{}, (short)1)");
    check("loses", &source, "M::f<PM>(PM, long, int)", 2, Expected::OnlyDefaultChanges);
}

#[test]
fn wp487_enable_if_c_variadic_skips_default() {
    let source = READ.replace("T{})))", "T{})), ...)");
    check("variadic", &source, "M::f<PM>(PM, int, ...)", 1, Expected::StillPending);
}

#[test]
fn wp487_enable_if_dropped_before_check() {
    let source = r#"struct PM { operator int() const; };
namespace M {
  char fresh(long);
  template<class T> struct S {
    int f(int a, int x = sizeof(fresh(T{}))) requires (sizeof(T) != 1)
      __attribute__((enable_if(true, ""))) { return 1; }
    int f(long) { return 2; }
  };
}
int use() { return M::S<PM>{}.f(0); }"#;
    check(
        "dropped",
        source,
        "M::S<PM>::f(int, int) requires (sizeof(T) != 1)",
        1,
        Expected::StillPending,
    );
}
