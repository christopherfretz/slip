//! Review of WP-295 (zz probes, not for landing as is): the unsound direction of D-B.
use super::*;

fn stays(tag: &str, h: &str, u: &str, key: &str) -> Option<Vec<StayReason>> {
    let lib = "#include \"../h.h\"\n";
    let files = [("h.h", h), ("u.cpp", u), ("dep/lib.cpp", lib)];
    stay_of(tag, &files, &[("u.cpp", &[])], key).1
}

#[test]
fn zz_review295_unsound_probes() {
    let cases: Vec<(&str, &str, &str, &str)> = vec![
        (
            "p1_member_extern_after_use",
            "namespace legacy { template <class T> struct V { T get() const { return T(); } int k() const { return 2; } }; }\n",
            "#include \"h.h\"\nint f() { legacy::V<int> v; return v.get() + v.k(); }\nnamespace legacy { extern template int V<int>::get() const; }\n",
            "legacy::V",
        ),
        (
            "p1b_class_extern_after_use",
            "namespace legacy { template <class T> struct V { T get() const { return T(); } int k() const { return 2; } }; }\n",
            "#include \"h.h\"\nint f() { legacy::V<int> v; return v.get() + v.k(); }\nnamespace legacy { extern template struct V<int>; }\n",
            "legacy::V",
        ),
        (
            "p2_nested_class_member",
            "namespace legacy { template <class T> struct O { struct I { int f() { return 1; } }; int g() { return 2; } }; extern template struct O<int>; }\n",
            "#include \"h.h\"\nint f() { legacy::O<int>::I i; return i.f(); }\n",
            "legacy::O",
        ),
        (
            "p3_static_data_member",
            "namespace legacy { template <class T> struct S { static int x; }; template <class T> int S<T>::x = 1; extern template struct S<int>; }\n",
            "#include \"h.h\"\nint f() { return legacy::S<int>::x; }\n",
            "legacy::S",
        ),
        (
            "p4_nested_static_data_member",
            "namespace legacy { template <class T> struct O { struct I { static int x; }; }; template <class T> int O<T>::I::x = 1; extern template struct O<int>; }\n",
            "#include \"h.h\"\nint f() { return legacy::O<int>::I::x; }\n",
            "legacy::O",
        ),
        (
            "p6_member_template_extern",
            "namespace legacy { template <class T> struct V { template <class U> int g(U) { return 1; } }; extern template int V<int>::g<long>(long); }\n",
            "#include \"h.h\"\nint f() { legacy::V<int> v; return v.g(1L); }\n",
            "legacy::V",
        ),
        (
            "p7_function_template_extern",
            "namespace legacy { template <class T> int ft(T) { return 1; } extern template int ft<int>(int); }\n",
            "#include \"h.h\"\nint f() { return legacy::ft(1); }\n",
            "legacy::ft",
        ),
    ];
    let mut report = Vec::new();
    // P13: the pattern's body in a read-only file (dep/), the class in an owned header.
    {
        let h = "namespace legacy { template <class T> struct V { int get(); int k() { return 2; } }; }\n#include \"dep/impl.h\"\n";
        let imp = "namespace legacy { template <class T> int V<T>::get() { return 1; } }\n";
        let u = "#include \"h.h\"\nint f() { legacy::V<int> v; return v.get() + v.k(); }\n";
        let files = [("h.h", h), ("u.cpp", u), ("dep/impl.h", imp)];
        let s = stay_of("zz295_p13_ro_body", &files, &[("u.cpp", &[])], "legacy::V").1;
        report.push(format!("p13_ro_body: {s:?}"));
    }
    for (tag, h, u, key) in cases {
        let s = stays(&format!("zz295_{tag}"), h, u, key);
        report.push(format!("{tag}: {s:?}"));
    }
    eprintln!("ZZ295 REPORT\n{}", report.join("\n"));
    assert!(report.iter().all(|l| !l.ends_with(": None")), "{report:#?}");
}
