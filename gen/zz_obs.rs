
// ---- review D (zz, untracked; removed after the review) ----
fn zz_d_x1(
    observers: &'static [(&'static str, &'static [&'static str])],
    u2: &'static str,
) -> Shape<'static> {
    let pre_types =
        "#ifndef Y_H\n#define Y_H\nnamespace old { struct UserData { int v; }; }\n#endif\n";
    let post_types =
        "#ifndef Y_H\n#define Y_H\nnamespace fresh { struct UserData { int v; }; }\n#endif\n";
    let dep = "#ifndef DEP_NO_Y\n#include \"../own/user_types.h\"\n#endif\nnamespace depns { void consume(int); }\n";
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
    Shape { name: "zz_d_x1", pre, post, declared: None, readonly: RO, observers }
}

const ZZ_U0_U2: &[(&str, &[&str])] = &[("u0.cpp", &[]), ("u2.cpp", &[])];
const ZZ_U2_U0: &[(&str, &[&str])] = &[("u2.cpp", &[]), ("u0.cpp", &[])];

#[test]
fn zz_d_x1_deferral_drops_the_only_witness() {
    // u2: an owned feature macro makes read-only dep.h skip its include of
    // the owned user_types.h; the dependency's own build includes it and
    // bakes in old::UserData. u0 moves UserData. u2 has no key a rule matches.
    let u2 = "#define DEP_NO_Y 1\n#include \"dep/dep.h\"\nint user2() { return 2; }\n";
    for (n, obs) in [("u0u2", ZZ_U0_U2), ("u2u0", ZZ_U2_U0)] {
        let r = run(zz_d_x1(obs, u2));
        eprintln!("ZZROW x1 {n}\n{}", r.summary);
    }
    // Control: u2 with an `old` entity of its own (a rule matches a key).
    let u2b = "#define DEP_NO_Y 1\n#include \"dep/dep.h\"\nnamespace old { int user2(); }\n";
    let r = run(zz_d_x1(ZZ_U0_U2, u2b));
    eprintln!("ZZROW x1b u0u2\n{}", r.summary);
}

fn zz_d_e05(observers: &'static [(&'static str, &'static [&'static str])]) -> Shape<'static> {
    let pre_types =
        "#ifndef Y_H\n#define Y_H\nnamespace old { struct UserData { int v; }; }\n#endif\n";
    let post_types =
        "#ifndef Y_H\n#define Y_H\nnamespace fresh { struct UserData { int v; }; }\n#endif\n";
    let dep = "#ifdef DEP_WANT_Y\nnamespace depns { int want(); }\n#endif\nnamespace depns { void consume(int); }\n";
    let u1pre = "#include \"own/user_types.h\"\n#include \"dep/dep_cfg.h\"\n#undef DEP_WANT_Y\n#include \"dep/dep.h\"\nint user1(old::UserData* p) { return p->v; }\n";
    let u1post = "#include \"own/user_types.h\"\n#include \"dep/dep_cfg.h\"\n#undef DEP_WANT_Y\n#include \"dep/dep.h\"\nint user1(fresh::UserData* p) { return p->v; }\n";
    let u2pre = "#include \"own/user_types.h\"\n#include \"dep/dep_cfg.h\"\n#include \"dep/dep.h\"\nint user2(old::UserData* p) { return p->v; }\n";
    let u2post = "#include \"own/user_types.h\"\n#include \"dep/dep_cfg.h\"\n#include \"dep/dep.h\"\nint user2(fresh::UserData* p) { return p->v; }\n";
    let pre: &'static [(&str, &str)] = Box::leak(Box::new([
        ("own/user_types.h", pre_types),
        ("dep/dep.h", dep),
        ("dep/dep_cfg.h", "#define DEP_WANT_Y 1\n"),
        ("u1.cpp", u1pre),
        ("u2.cpp", u2pre),
    ]));
    let post: &'static [(&str, &str)] = Box::leak(Box::new([
        ("own/user_types.h", post_types),
        ("u1.cpp", u1post),
        ("u2.cpp", u2post),
    ]));
    Shape { name: "zz_d_e05", pre, post, declared: None, readonly: RO, observers }
}

#[test]
fn zz_d_e05_cleared_in_one_tu() {
    const A: &[(&str, &[&str])] = &[("u1.cpp", &[]), ("u2.cpp", &[])];
    const B: &[(&str, &[&str])] = &[("u2.cpp", &[]), ("u1.cpp", &[])];
    for (n, obs) in [("u1u2", A), ("u2u1", B)] {
        let r = run(zz_d_e05(obs));
        eprintln!("ZZROW e05 {n}\n{}", r.summary);
    }
}
