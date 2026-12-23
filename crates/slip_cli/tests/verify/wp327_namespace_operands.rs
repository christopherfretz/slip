//! WP-327 prototype text owners and namespace operand keys.

use super::{
    Fixture, Value, assert_verdict, declare, groups, image, oracle, outcome, proc, states, u64_at,
};

fn verify_pair(name: &str, dep: &str, pre: &str, post: &str) -> (super::Out, Value) {
    verify_files(name, dep, &[("main.cpp", pre, post)])
}

/// [`verify_pair`] with more owned files than `main.cpp` (the first),
/// each `(name, pre, post)`.
pub(super) fn verify_files(
    name: &str,
    dep: &str,
    files: &[(&str, &str, &str)],
) -> (super::Out, Value) {
    let fixture = Fixture::new(name);
    fixture.both("dep.h", dep);
    for (file, pre, post) in files {
        fixture.write(&format!("s/{file}"), pre);
        fixture.write(&format!("post/{file}"), post);
    }
    fixture.db(&["main.cpp"]);
    for dir in ["s", "post"] {
        let binary = fixture.path(dir).join("program");
        let mut clang = oracle::oracle().link();
        clang.current_dir(fixture.path(dir)).args(["-std=c++17", "main.cpp", "-o"]).arg(&binary);
        let built = outcome(clang.output());
        assert_eq!(built.code(), Some(0), "{dir}: {built:?}");
        let ran = outcome(proc::built(&binary).output());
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

pub(super) fn assert_verified(out: &super::Out, report: &Value) {
    assert_verdict(out, report, "verified");
    assert_eq!(states(report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(report).is_empty(), "{out:?}");
}

// Kiln WP-4702 gives the prototype ParmVars their alias declarations as text owners.
#[test]
fn wp327_split_namespace_prototype_aliases_verify() {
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
    assert_verified(&out, &report);
}

// Kiln WP-4702: the LLVM collision includes a retained comparator prototype and
// a moved default template argument containing a parameter prototype.
#[test]
fn wp327_split_namespace_callback_parameter_and_default_prototypes_verify() {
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
    assert_verified(&out, &report);
}

// Both namespace openings contribute a prototype ParmVar. Without WP-4702
// their namespace operand parts collide after the split.
#[test]
fn wp327_split_namespace_partial_specialization_prototypes_verify() {
    let dep = "namespace legacy {
        using Left = int;
        using Read = int (*)(Left);
    }";
    let pre = r#"#include "dep.h"
namespace legacy {
    using Right = int;
    template<class> struct Traits;
    template<class R> struct Traits<R (*)(Right)> { static constexpr int value = 7; };
}
int seven(int) { return 7; }
int main() {
    legacy::Read f = seven;
    return f(0) != legacy::Traits<int (*)(int)>::value;
}
"#;
    let post = pre
        .replacen("namespace legacy", "namespace acme", 1)
        .replace("legacy::Traits", "acme::Traits");
    let (out, report) = verify_pair("wp327-field-partial", dep, pre, &post);
    assert_verified(&out, &report);
}

// Explicit function instantiations with no prototype ParmVar. Until Kiln
// WP-5011 their names were the namespace's (T1), so the split namespace's
// streams collided. Since WP-5011 each directive's written declaration
// holds them, so they are its specialisation's operand unit's (WP-383 T6)
// and the split namespace verifies (clang 19 builds and runs both sides).
#[test]
fn wp327_split_namespace_explicit_function_instantiations_verify() {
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
    assert_verified(&out, &report);
}

// WP-4702 left the prototype ParmVars of explicit instantiations without
// a WrittenRefs::prototype_param_owner, so split namespace streams
// collided. Since Kiln WP-5011 the directive's written declaration holds
// the prototype's names (§18.3.2), its specialisation's operand unit
// writes them (WP-383 T6), and the split namespace verifies.
#[test]
fn wp327_split_namespace_explicit_instantiation_prototypes_verify() {
    let dep = "namespace legacy {
        using Left = int;
        template<class F> void kept(F) {}
        template void kept<void (*)(Left)>(void (*)(Left));
    }";
    let pre = "#include \"dep.h\"
        namespace legacy {
            using Right = int;
            template<class F> void moved(F) {}
            template void moved<void (*)(Right)>(void (*)(Right));
        }
        int main() {}";
    let post = pre.replace("legacy", "acme");
    let (out, report) = verify_pair("wp327-instantiation-prototype", dep, pre, &post);
    assert_verified(&out, &report);
}

#[test]
fn wp327_retained_explicit_instantiation_prototypes_verify() {
    let dep = "namespace library {
        using Tag = int;
        template<class T> T& keep(T& x) { return x; }
        extern template Tag& keep(Tag&);
    }";
    let pre = "#include \"dep.h\"
        namespace legacy { struct Move {}; }
        int main() { legacy::Move x; (void)x; }";
    let post = pre.replace("legacy", "acme");
    let (out, report) = verify_pair("wp327-retained-instantiation", dep, pre, &post);
    assert_verified(&out, &report);
}

#[test]
fn wp327_retained_explicit_instantiation_binding_change_is_seen() {
    let pre = "namespace legacy { struct Move {}; }
        namespace library {
            using First = int;
            using Second = int;
            template<class T> T& keep(T& x) { return x; }
            extern template First& keep(First&);
        }
        int main() { legacy::Move x; (void)x; }";
    let post = pre
        .replace("legacy", "acme")
        .replace("extern template First& keep(First&)", "extern template Second& keep(Second&)");
    let (out, report) = verify_pair("wp327-retained-instantiation-binding", "", pre, &post);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    // Since Kiln WP-5011 the directive's names are `keep<int>`'s (WP-383
    // T6), no longer the namespace's.
    assert_eq!(
        groups(&report),
        [("derived_changed".into(), "library::keep<int>(int &)::<operands>".into())]
    );
    assert_eq!(u64_at(&report, "findings.total"), 1);
}

// Both aliases desugar to int. The verifier must still compare each
// prototype's written name under its own declaration.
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
    assert_eq!(
        groups(&report),
        [
            ("derived_changed".into(), "legacy::F::<operands>".into()),
            ("derived_changed".into(), "legacy::G::<operands>".into())
        ]
    );
    assert_eq!(u64_at(&report, "findings.total"), 2);
}

#[test]
fn wp327_changed_prototype_operand_still_differs() {
    let pre = "namespace legacy {
        using X = int;
        using Y = int;
        using F = int (*)(X);
    }
    int identity(int x) { return x; }
    int main() { legacy::F f = identity; return f(0); }";
    let post = pre.replace("legacy", "acme").replace("F = int (*)(X)", "F = int (*)(Y)");
    let (out, report) = verify_pair("wp327-changed-binding", "", pre, &post);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    assert_eq!(groups(&report), [("derived_changed".into(), "legacy::F::<operands>".into())]);
    assert_eq!(u64_at(&report, "findings.total"), 1);
}

fn changed_prototype_binding(
    name: &str,
    pre: &str,
    previous: &str,
    replacement: &str,
    operand: &str,
) {
    assert_eq!(pre.matches(previous).count(), 1);
    let moved = pre.replace("legacy", "acme");
    let (out, report) = verify_pair(name, "", pre, &moved);
    assert_verified(&out, &report);
    let changed = pre.replace(previous, replacement).replace("legacy", "acme");
    let (out, report) = verify_pair(name, "", pre, &changed);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    assert_eq!(groups(&report), [("derived_changed".into(), operand.into())]);
    assert_eq!(u64_at(&report, "findings.total"), 1);
}

// Digest §2.4 T5: the class context still triggers a prototype row whose
// text owner is a field or method instead of the class.
#[test]
fn wp327_befriending_class_field_keeps_t5() {
    let pre = "namespace legacy {
        using L = int;
        using R = int;
        template<class T> void ftn(T) {}
        struct FN { friend void ftn<>(int); int (*cb)(L); };
    }
    int one(int) { return 1; }
    int main() { legacy::FN f{one}; return f.cb(0) != 1; }";
    changed_prototype_binding(
        "wp327-t5-field",
        pre,
        "(*cb)(L)",
        "(*cb)(R)",
        "legacy::FN::cb::<operands>",
    );
}

#[test]
fn wp327_befriending_class_method_keeps_t5() {
    let pre = "namespace legacy {
        using L = int;
        using R = int;
        template<class T> void ftn(T) {}
        struct FN { friend void ftn<>(int); int m(int (*f)(L)) { return f(1); } };
    }
    int one(int) { return 1; }
    int main() { legacy::FN f; return f.m(one) != 1; }";
    changed_prototype_binding(
        "wp327-t5-method",
        pre,
        "(*f)(L)",
        "(*f)(R)",
        "legacy::FN::m(int (*)(int))::<operands>",
    );
}

#[test]
fn wp327_befriending_nested_class_keeps_t5() {
    let pre = "namespace legacy {
        using L = int;
        using R = int;
        template<class T> void ftn(T) {}
        struct Outer { struct FN { friend void ftn<>(int); int (*cb)(L); }; };
    }
    int one(int) { return 1; }
    int main() { legacy::Outer::FN f{one}; return f.cb(0) != 1; }";
    changed_prototype_binding(
        "wp327-t5-nested",
        pre,
        "(*cb)(L)",
        "(*cb)(R)",
        "legacy::Outer::FN::cb::<operands>",
    );
}

#[test]
fn wp327_befriending_class_member_template_keeps_t5() {
    let pre = "namespace legacy {
        using L = int;
        using R = int;
        template<class T> void ftn(T) {}
        struct FN {
            friend void ftn<>(int);
            template<class T> int m(int (*f)(L), T x) { return f(x); }
        };
    }
    int one(int) { return 1; }
    int main() { legacy::FN f; return f.m(one, 1) != 1; }";
    changed_prototype_binding(
        "wp327-t5-member-template",
        pre,
        "(*f)(L)",
        "(*f)(R)",
        "template <class> int legacy::FN::m(int (*)(int), type-parameter-0-0)::<operands>",
    );
}

#[test]
fn wp327_befriending_class_alias_prototype_keeps_t5() {
    let pre = "namespace legacy {
        using L = int;
        using R = int;
        template<class T> void ftn(T) {}
        struct FN { friend void ftn<>(int); using Fn = int (*)(L); };
    }
    int one(int) { return 1; }
    int main() { legacy::FN::Fn f = one; return f(0) != 1; }";
    changed_prototype_binding(
        "wp327-t5-alias",
        pre,
        "(*)(L)",
        "(*)(R)",
        "legacy::FN::Fn::<operands>",
    );
}

// T5 checks the class recorded as the prototype parameter's context.
#[test]
fn wp327_base_friend_does_not_trigger_derived_prototype() {
    let pre = "namespace legacy {
        using L = int;
        using R = int;
        template<class T> void ftn(T) {}
        struct Base { friend void ftn<>(int); };
        struct Derived : Base { int (*cb)(L); };
    }
    int one(int) { return 1; }
    int main() { legacy::Derived d{{}, one}; return d.cb(0) != 1; }";
    let post = pre.replace("legacy", "acme").replace("(*cb)(L)", "(*cb)(R)");
    let (out, report) = verify_pair("wp327-t5-base-only", "", pre, &post);
    assert_verified(&out, &report);
}

// Digest §2.4 T1: the typedef's prototype parameter has TU context.
#[test]
fn wp327_global_typedef_prototype_keeps_t1() {
    let pre = "namespace legacy { using L = int; using R = int; }
    typedef int (*GF)(legacy::L);
    int one(int) { return 1; }
    int main() { GF f = one; return f(0) != 1; }";
    changed_prototype_binding(
        "wp327-t1-global",
        pre,
        "(legacy::L)",
        "(legacy::R)",
        "GF::<operands>",
    );
}

// Control: the namespaces' fully qualified keys differ on both main and WP-327.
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
    assert_verified(&out, &report);
}
