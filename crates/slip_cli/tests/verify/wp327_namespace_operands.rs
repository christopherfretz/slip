//! WP-327 evidence for namespace operand keys (spec/digest.md §2.4 and §3.4).

use super::{
    Fixture, Value, assert_verdict, declare, get, groups, image, oracle, proc, run_bounded, states,
    str_at, u64_at,
};

fn verify_pair(name: &str, dep: &str, pre: &str, post: &str) -> (super::Out, Value) {
    let fixture = Fixture::new(name);
    fixture.both("dep.h", dep);
    fixture.write("s/main.cpp", pre);
    fixture.write("post/main.cpp", post);
    fixture.db(&["main.cpp"]);
    for dir in ["s", "post"] {
        let binary = fixture.path(dir).join("program");
        let mut clang = oracle::oracle().link();
        clang.current_dir(fixture.path(dir)).args(["-std=c++17", "main.cpp", "-o"]).arg(&binary);
        let built = run_bounded(clang);
        assert_eq!(built.code(), Some(0), "{dir}: {built:?}");
        let ran = run_bounded(proc::built(&binary));
        assert_eq!(ran.code(), Some(0), "{dir}: {ran:?}");
    }

    let plan = fixture.parse();
    fixture.write("relocation.txt", "relocate legacy => :: acme\n");
    let mut paths = Vec::new();
    let mut args = image(&fixture, &mut paths);
    let mut declaration = args.clone();
    declaration.extend(["--owned", "s", "--readonly", "s/dep.h"]);
    let declared = declare(&fixture, &plan, "relocation.txt", &declaration);
    assert_eq!(declared.code(), Some(0), "{declared:?}");
    args.extend(["--declared", "d.decl", "--locate", "16"]);
    fixture.verify_report(&plan, &args)
}

fn assert_namespace_collision(out: &super::Out, report: &Value) {
    assert_verdict(out, report, "not_verified");
    assert_eq!(states(report), [0, 0, 1, 0, 0, 0, 0]);
    assert_eq!(groups(report), [("derived_indeterminate".into(), "legacy::<operands>".into())]);
    assert_eq!(u64_at(report, "findings.total"), 1);
    let finding = &get(report, "findings.groups").as_array().unwrap()[0];
    assert_eq!(str_at(finding, "where.pre.what"), "");
    assert_eq!(str_at(finding, "where.post.what"), "collision");
}

// Kiln WP-4702: these written-name rows are held by prototype ParmVars with the
// namespace as their context. The prototype type has no unit of its own.
#[test]
fn wp327_split_namespace_prototype_parameters_currently_collide() {
    let dep = "namespace legacy {
        using Left = int;
        using Read = int (*)(Left);
        inline int read(Left x) { return x + 6; }
    }";
    let pre = r#"#include "dep.h"
namespace legacy {
    using Right = int;
    using Write = int (*)(Right);
    inline int write(Right x) { return x + 7; }
}
int main() {
    legacy::Read read = legacy::read;
    legacy::Write write = legacy::write;
    return read(1) + write(1) != 15;
}
"#;
    let post = pre
        .replacen("namespace legacy", "namespace acme", 1)
        .replace("legacy::Write", "acme::Write")
        .replace("legacy::write", "acme::write");
    let (out, report) = verify_pair("wp327-prototypes", dep, pre, &post);
    assert_namespace_collision(&out, &report);
}

// Kiln WP-4702: the LLVM collision includes a retained comparator prototype and
// a moved default template argument containing a parameter prototype.
#[test]
fn wp327_split_namespace_callback_and_default_prototypes_currently_collide() {
    let dep = "namespace legacy {
        template<class T> struct Trait { using Type = T; };
        template<class T> bool kept(T v, bool (*pred)(typename Trait<T>::Type)) {
            return pred(v);
        }
    }";
    let pre = r#"#include "dep.h"
namespace legacy {
    using Right = int;
    template<class Pred = bool (*)(Right)> bool moved(Pred pred) {
        return pred(5);
    }
}
bool positive(int i) { return i > 0; }
int main() { return !(legacy::kept(7, positive) && legacy::moved<>(positive)); }
"#;
    let post = pre
        .replacen("namespace legacy", "namespace acme", 1)
        .replace("legacy::moved", "acme::moved");
    let (out, report) = verify_pair("wp327-prototype-default", dep, pre, &post);
    assert_namespace_collision(&out, &report);
}

// WP-327: a second way to contribute rows directly to the namespace.
// A class-template explicit instantiation has a different holder record.
#[test]
fn wp327_split_namespace_explicit_function_instantiations_currently_collide() {
    let dep = "namespace legacy {
        struct Left {};
        template<class> int read() { return 7; }
        template int read<Left>();
    }";
    let pre = r#"#include "dep.h"
namespace legacy {
    struct Right {};
    template<class> int write() { return 8; }
    template int write<Right>();
}
int main() { return legacy::read<legacy::Left>() + legacy::write<legacy::Right>() != 15; }
"#;
    let post = pre
        .replacen("namespace legacy", "namespace acme", 1)
        .replace("legacy::write", "acme::write")
        .replace("legacy::Right", "acme::Right");
    let (out, report) = verify_pair("wp327-instantiations", dep, pre, &post);
    assert_namespace_collision(&out, &report);
}

// WP-327: both aliases desugar to int, so the namespace's operand stream
// is the only finding when the two declarations exchange their bindings.
#[test]
fn wp327_prototypes_that_exchange_bindings_still_differ() {
    let pre = "namespace legacy {
        using X = int;
        using Y = int;
        using F = int (*)(X);
        using G = int (*)(Y);
    }
    int two(int x) { return x * 2; }
    int main() {
        legacy::F f = two;
        legacy::G g = two;
        return f(3) + g(4) != 14;
    }";
    let post = pre
        .replace("legacy", "acme")
        .replace("F = int (*)(X)", "F = int (*)(Y)")
        .replace("G = int (*)(Y)", "G = int (*)(X)");
    let (out, report) = verify_pair("wp327-exchanged-bindings", "", pre, &post);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    assert_eq!(groups(&report), [("derived_changed".into(), "legacy::<operands>".into())]);
    assert_eq!(u64_at(&report, "findings.total"), 1);
}

#[test]
fn wp327_same_namespace_name_under_different_parents_stays_distinct() {
    let dep = "namespace other::sub {
        using X = int;
        using F = int (*)(X);
    }";
    let pre = r#"#include "dep.h"
namespace legacy::sub {
    using Y = int;
    using F = int (*)(Y);
}
int twice(int x) { return x * 2; }
int main() {
    other::sub::F f = twice;
    legacy::sub::F g = twice;
    return f(1) + g(2) != 6;
}
"#;
    let post = pre.replace("legacy", "acme");
    let (out, report) = verify_pair("wp327-different-parents", dep, pre, &post);
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(&report).is_empty(), "{out:?}");
}
