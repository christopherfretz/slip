//! Pending default arguments under a rule for an unrelated function.
use super::{
    KeyKind, Parent, Rule, Shard, Status, Tree, VerdictKind, declared_of, kind, rename_ns, write,
};

pub(super) fn rename(name: &str, pre: &str, post: &str) -> Shard {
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

pub(super) fn waived(name: &str, source: &str) {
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
fn wp486_split_specialisation_reads_the_first_declarations_default() {
    let split = "template<class T> int f(T, bool b = false) { return b; }
                 template<> int f<int>(int, bool);
                 template<> int f<int>(int, bool b) { return b ? 2 : 3; }";
    let used = format!("{split}\nint use() {{ return f(1); }}");
    let passed = format!("{split}\nint use() {{ return f(1, false); }}");
    strict("split-used", &used);
    waived("split-passed", &passed);
    for (name, pre, post) in [("split-pre", &used, &passed), ("split-post", &passed, &used)] {
        let v = rename(name, pre, post);
        assert_eq!(v.outcome.status, Status::Ok);
        assert_eq!(kind(&v), VerdictKind::Mismatch);
        assert!(v.by_outcome.is_none());
        // A change in use() would suffice to reject the image. Require
        // the specialisation itself to see the first declaration's slot.
        let findings = &v.verdict.as_ref().unwrap().findings;
        assert!(findings.iter().any(|f| f.name == "f<int>(int, bool)" && f.pre != f.post));
    }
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

#[test]
fn wp486_default_in_a_friend_definition() {
    strict(
        "friend-definition",
        "template<class T> struct A {
        friend int run(A, int b = sizeof(T)) { return b; }
    };
    int use() { return run(A<int>{}, 1); }",
    );
}

#[test]
fn wp486_changed_body_beside_the_unused_default() {
    let post = DEFAULT.replace("2 : 3", "3 : 2");
    refused("changed-body", DEFAULT, &post);
}

#[test]
fn wp486_default_only_on_one_declaration() {
    let post = DEFAULT.replace(" = false", "");
    refused("lost-default", DEFAULT, &post);
    refused("gained-default", &post, DEFAULT);
}

#[test]
fn wp486_one_used_and_one_pending_default() {
    waived(
        "two-slots",
        "template<class T> int f(T, int a = 1, int b = 2) { return a + b; }
        template<> int f<int>(int, int a, int b) { return a + b; }
        int use() { return f(1, 3); }",
    );
}

#[test]
fn wp486_changed_lookup_in_a_default_lambda() {
    let s = "int fresh(long);
        template<class T> int f(T t, int x = [] { return fresh(1); }()) { return x; }
        template<> int f<int>(int, int x) { return x; }";
    refused("lambda-lookup", s, s);
}

#[test]
fn wp486_changed_lookup_in_a_friend_default() {
    let s = "int fresh(long);
        template<class T> struct A {
            friend int run(A, int b = fresh(1)) { return b; }
        };
        int use() { return run(A<int>{}, 3); }";
    refused("friend-lookup", s, s);
}

#[test]
fn wp486_changed_lookup_in_a_template_default() {
    let s = "long fresh(long);
        template<class T = decltype(fresh(1))> struct A {};
        A<> x;";
    refused("template-lookup", s, s);
}

const CTAD: &str = include_str!("../../../../tests/common/wp486_ctad.cpp");
const MEMBER: &str = include_str!("../../../../tests/common/wp486_member.cpp");
const LOCAL: &str = include_str!("../../../../tests/common/wp486_local.cpp");

fn changed_default(name: &str, source: &str, owner: &str) {
    let v = rename(name, source, source);
    assert_eq!(v.outcome.status, Status::Ok);
    assert_eq!(kind(&v), VerdictKind::Mismatch);
    assert!(v.by_outcome.is_none());
    let findings = v.verdict.unwrap().findings;
    let part = format!("{owner}::<default_argument 1>");
    assert!(
        findings.iter().any(|f| {
            f.kind == super::FindingKind::DerivedChanged && f.name == part && f.pre != f.post
        }),
        "{findings:?}"
    );
}

#[test]
fn wp486_ctad_keeps_the_guide_pending_but_compares_the_constructor() {
    changed_default("ctad", CTAD, "S<int>::S(int, int)");
}

#[test]
fn wp486_member_pattern_stays_pending_but_the_concrete_default_is_compared() {
    changed_default("member-concrete", MEMBER, "S<int>::m<long>(long, int)");
}

#[test]
fn wp486_local_class_in_a_template_has_an_eager_default_without_a_call() {
    strict("local", LOCAL);
}

/// Kiln can instantiate a call operator's default eagerly or lazily.
/// Neither choice may reject an unmodified lambda. A changed default
/// must still be visible at a call that uses it.
#[test]
fn wp486_generic_lambda_default_at_block_and_namespace_scope() {
    for (place, prefix, body) in [("block", "int use() { ", ""), ("namespace", "", "int use() { ")]
    {
        let source = format!(
            "{prefix}auto f = [](auto x, bool b = false) {{ return x + b; }}; {body}return f(1, false); }}"
        );
        let v = rename(place, &source, &source);
        assert_eq!(v.outcome.status, Status::Ok);
        assert!(
            kind(&v) == VerdictKind::Verified || v.by_outcome.is_some(),
            "{place}: {:?}",
            v.causes
        );
        let used = source.replace("f(1, false)", "f(1)");
        refused(place, &used, &used.replace("b = false", "b = true"));
    }
}
