
#[test]
fn zz_d_x1c_dependency_signature_in_skipped_group() {
    // As x1, but dep.h's skipped group also declares a function taking the
    // owned type: the dependency's own build mangles old::UserData into it.
    let pre_types =
        "#ifndef Y_H\n#define Y_H\nnamespace old { struct UserData { int v; }; }\n#endif\n";
    let post_types =
        "#ifndef Y_H\n#define Y_H\nnamespace fresh { struct UserData { int v; }; }\n#endif\n";
    let dep = "#ifndef DEP_NO_Y\n#include \"../own/user_types.h\"\nnamespace depns { void consume(old::UserData*); }\n#endif\nnamespace depns { void other(int); }\n";
    let u2 = "#define DEP_NO_Y 1\n#include \"dep/dep.h\"\nint user2() { depns::other(1); return 2; }\n";
    for (n, obs) in [("u0u2", ZZ_U0_U2), ("u2u0", ZZ_U2_U0)] {
        let pre: &'static [(&str, &str)] = Box::leak(Box::new([
            ("own/user_types.h", pre_types),
            ("dep/dep.h", dep),
            ("u0.cpp", "#include \"own/user_types.h\"\nint user0(old::UserData* p) { return p->v; }\n"),
            ("u2.cpp", u2),
        ]));
        let post: &'static [(&str, &str)] = Box::leak(Box::new([
            ("own/user_types.h", post_types),
            ("u0.cpp", "#include \"own/user_types.h\"\nint user0(fresh::UserData* p) { return p->v; }\n"),
            ("u2.cpp", u2),
        ]));
        let r = run(Shape { name: "zz_d_x1c", pre, post, declared: None, readonly: RO, observers: obs });
        eprintln!("ZZROW x1c {n}\n{}", r.summary);
    }
}
