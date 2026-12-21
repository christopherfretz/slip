//! Review probes: enable_if candidates whose omitted deferred default is
//! instantiated by the check at an initialization (constructors) and on a
//! class template member. Clang 19 returns 1 before the C-linkage rename
//! old -> fresh and 2 after it; the rename must not verify.
use super::{KeyKind, Parent, Rule, Status, Tree, VerdictKind, kind, declared_of, rename_ns, write};

fn probe(name: &str, source: &str) {
    let [pre, post] = ["old", "fresh"]
        .map(|n| format!("extern \"C\" int {n}(int x) {{ return x; }}\n{source}\n"));
    let tree = Tree::new(name, &[("a.cpp", &pre)]);
    write(&tree.post.join("a.cpp"), &post);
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
        let findings: Vec<_> = v
            .verdict
            .as_ref()
            .map(|v| v.findings.iter().map(|f| (f.kind, f.name.clone(), f.pre == f.post)).collect())
            .unwrap_or_default();
        eprintln!("ZZ {name} {args:?}: status {:?} kind {:?} by_outcome {:?} findings {findings:?}",
            v.outcome.status, v.verdict.as_ref().map(|v| v.kind), v.by_outcome);
        assert!(v.verdict.is_none() || kind(&v) != VerdictKind::Verified, "{name} {args:?}: verified");
        assert!(v.by_outcome.is_none(), "{name} {args:?}: accepted by outcome");
    }
}

#[test]
fn zz_wp487_enable_if_ctor() {
    probe("zz-ctor", r#"struct PM { operator int() const; };
namespace M {
  char fresh(long);
  template<class T> struct W {
    int v;
    W(T, int x = sizeof(fresh(T{}))) __attribute__((enable_if(x == 1, ""))) : v(1) {}
    W(...) : v(2) {}
  };
}
int use() { return M::W<PM>(PM{}).v; }"#);
}

#[test]
fn zz_wp487_enable_if_copyinit() {
    probe("zz-copyinit", r#"struct PM { operator int() const; };
namespace M {
  char fresh(long);
  template<class T> struct W {
    int v;
    W(T, int x = sizeof(fresh(T{}))) __attribute__((enable_if(x == 1, ""))) : v(1) {}
    W(PM, long = 0) : v(2) {}
  };
}
int use() { M::W<PM> w = PM{}; return w.v; }"#);
}

#[test]
fn zz_wp487_enable_if_tmplctor() {
    probe("zz-tmplctor", r#"struct PM { operator int() const; };
namespace M {
  char fresh(long);
  struct W {
    int v;
    template<class U> W(U, int x = sizeof(fresh(U{}))) __attribute__((enable_if(x == 1, ""))) : v(1) {}
    W(...) : v(2) {}
  };
}
int use() { return M::W(PM{}).v; }"#);
}

#[test]
fn zz_wp487_enable_if_member() {
    probe("zz-member", r#"struct PM { operator int() const; };
namespace M {
  char fresh(long);
  template<class T> struct S {
    int f(T, int x = sizeof(fresh(T{}))) __attribute__((enable_if(x == 1, ""))) { return 1; }
    int f(...) { return 2; }
  };
}
int use() { return M::S<PM>{}.f(PM{}); }"#);
}
