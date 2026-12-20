//! Pending default arguments under a rule for an unrelated function.
use super::{
    KeyKind, Parent, Rule, Shard, Status, Tree, VerdictKind, declared_of, kind, rename_ns, write,
};

fn rename(name: &str, pre: &str, post: &str) -> Shard {
    let pre = format!("extern \"C\" int old(int x) {{ return x; }}\n{pre}\n");
    let post = format!("extern \"C\" int fresh(int x) {{ return x; }}\n{post}\n");
    let tree = Tree::new(name, &[("a.cpp", &pre)]);
    let o = tree.observer();
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{name}: {:?}", m.outcome);
    write(&tree.post.join("a.cpp"), &post);
    let rule = Rule {
        kind: KeyKind::Function,
        parent: Parent::CLinkage,
        to_parent: Parent::CLinkage,
        ..rename_ns("fresh", "old")
    };
    let params = tree.params(declared_of(&tree, rule, &[]));
    tree.verify_with(&o, &params).unwrap()
}

fn waived(name: &str, source: &str) {
    let v = rename(name, source, source);
    assert_eq!(v.outcome.status, Status::Ok, "{name}: {:?}", v.outcome);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{name}: {:?}", v.causes);
    let b = v.by_outcome.unwrap_or_else(|| {
        let findings = v
            .verdict
            .unwrap()
            .findings
            .into_iter()
            .map(|f| (f.kind, f.name, f.pre == f.post))
            .collect::<Vec<_>>();
        panic!("{name}: {:?}, {findings:?}", v.causes);
    });
    assert!(b.waived.iter().any(|x| x.cause == "ParamData/flags-default-arg-pending"), "{b:?}");
}

fn strict(name: &str, source: &str) {
    let v = rename(name, source, source);
    assert_eq!(v.outcome.status, Status::Ok, "{name}: {:?}", v.outcome);
    assert_eq!(kind(&v), VerdictKind::Verified, "{name}: {:?}", v.causes);
    assert!(v.by_outcome.is_none());
}

#[test]
fn wp486_unused_function_default() {
    strict(
        "unused",
        "template<class T> int f(T, bool b = false) { return b; }
         int use() { return f(1, true); }",
    );
}

#[test]
fn wp486_explicit_specialisation_inherits_pending() {
    waived(
        "specialised",
        "template<class T> int f(T, bool b = false) { return b ? 1 : 0; }
         template<> int f<int>(int, bool b) { return b ? 2 : 3; }",
    );
}

#[test]
fn wp486_unused_member_default() {
    strict(
        "member",
        "template<class T> struct A { int f(T, bool b = false) { return b; } };
         int use() { return A<int>{}.f(1, true); }",
    );
}

#[test]
fn wp486_ordinary_member_specialisation_stays_strict() {
    strict(
        "member-specialised",
        "template<class T> struct A { int f(T, bool b = false); };
         template<> int A<int>::f(int, bool b) { return b; }
         int use() { return A<int>{}.f(1, true); }",
    );
}

#[test]
fn wp486_loop_pass_adaptor() {
    waived(
        "adaptor",
        "struct Loop {};
         template<class T> struct PassManager {};
         template<class T> int createFunctionToLoopPassAdaptor(T pass, bool UseMemorySSA = false,
             bool UseBlockFrequencyInfo = false, bool UseBranchProbabilityInfo = false) {
           return UseMemorySSA;
         }
         template<> int createFunctionToLoopPassAdaptor<PassManager<Loop>>(PassManager<Loop>,
             bool UseMemorySSA, bool UseBlockFrequencyInfo, bool UseBranchProbabilityInfo) {
           return UseBlockFrequencyInfo;
         }",
    );
}

#[test]
fn wp486_write_graph() {
    waived(
        "graph",
        "struct EdgeBundles {};
         template<class Graph> int WriteGraph(Graph const&, bool ShortNames = false,
                                              const char *Title = \"\") { return ShortNames; }
         template<> int WriteGraph<EdgeBundles>(EdgeBundles const&, bool ShortNames,
                                                const char *Title) { return Title[0]; }",
    );
}

#[test]
fn wp486_member_template_specialisation_inherits_pending() {
    waived(
        "member-template",
        "template<class T> struct A { template<class U> int f(U, bool b = false); };
         template<> template<> int A<int>::f<int>(int, bool b) { return b; }
         int use() { return A<int>{}.f(1, true); }",
    );
}

const DEFAULT: &str = "template <class T> int f(T t, bool b = false) { return b ? 1 : 0; }
                       template <> int f<int>(int t, bool b) { return b ? 2 : 3; }";

#[test]
fn wp486_default_used_on_both_sides_remains_strict() {
    strict("both-used", &format!("{DEFAULT}\nint use() {{ return f(1); }}"));
}

fn refused(name: &str, pre: &str, post: &str) {
    let v = rename(name, pre, post);
    assert_eq!(v.outcome.status, Status::Ok, "{name}: {:?}", v.outcome);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{name}");
    assert!(v.by_outcome.is_none(), "{name}");
}

#[test]
fn wp486_default_used_on_one_side() {
    let used = format!("{DEFAULT}\nint use() {{ return f(1); }}");
    let passed = format!("{DEFAULT}\nint use() {{ return f(1, false); }}");
    refused("only-pre", &used, &passed);
    refused("only-post", &passed, &used);
}

#[test]
fn wp486_overload_change_in_the_written_default() {
    // The rename makes fresh(int) a better match than fresh(long).
    // Neither call site instantiates the default. The pattern still changes.
    let s = "int fresh(long);
             template <class T> int f(T t, int b = fresh(1)) { return b; }
             template <> int f<int>(int t, int b) { return b; }";
    refused("pattern", s, s);
    let used = format!("{s}\nint use() {{ return f(1); }}");
    refused("used-overload", &used, &used);
}

#[test]
fn wp486_a_failed_instantiation_is_not_an_unused_default() {
    let pre = "template<class T> int f(T t, int b = T::value) { return b; }
               template<> int f<int>(int t, int b) { return b; }";
    let post = format!("{pre}\nint use() {{ return f(1); }}");
    let v = rename("failed", pre, &post);
    assert_eq!(v.outcome.status, Status::Diagnosed);
    assert!(v.outcome.errors > 0);
    assert!(v.by_outcome.is_none());
}

#[test]
fn wp486_incomplete_class_is_not_an_unused_default() {
    let post = format!("{DEFAULT}\nstruct X {{ void f(int i = 1);");
    let v = rename("incomplete", DEFAULT, &post);
    assert_eq!(v.outcome.status, Status::Diagnosed);
    assert!(v.by_outcome.is_none());
}

#[test]
fn wp486_default_mentions_a_friend() {
    waived(
        "friend",
        "struct A { friend int h(A) { return 1; } };
        template<class T> int f(T t, int n = h(T{})) { return n; }
        template<> int f<A>(A, int n) { return n; }",
    );
}

#[test]
fn wp486_default_is_a_lambda() {
    waived(
        "lambda",
        "template<class T> int f(T, int n = [] { return 1; }()) { return n; }
        template<> int f<int>(int, int n) { return n; }",
    );
}

#[test]
fn wp486_default_template_argument_is_not_a_default_argument() {
    strict(
        "template",
        "template<class T = int> int f() { return sizeof(T); }
        template<> int f<long>() { return 3; }
        int use() { return f<>(); }",
    );
}
