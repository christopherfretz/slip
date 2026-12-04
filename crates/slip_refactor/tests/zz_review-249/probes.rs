//! Review-249 probes: each case converges, the engine plans it, and the probe prints
//! what clang, verify and the run say. A case that verify accepts but clang rejects, or
//! that verify accepts with an exit differing from the pre image, is a WA.

use super::*;

type Case = (&'static str, &'static [(&'static str, &'static str)], &'static str);

fn probe(cases: &[Case]) -> Vec<String> {
    probe_rule(None, cases)
}

fn probe_rule(rule_: Option<(&str, &str)>, cases: &[Case]) -> Vec<String> {
    let mut out = Vec::new();
    for &(tag, files, policy) in cases {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let done = match rule_ {
                None => converge(tag, files, &one("m.cpp"), policy),
                Some((f, t)) => {
                    let r = MigrateRule::parse(f, t).unwrap();
                    converge_fx(tag, Fixture::build_rule(tag, &r, files, &one("m.cpp")), policy)
                }
            };
            let root = done.fx.tree.root().to_path_buf();
            let pre = exit_of(&root.join("zz_epre"), &["m.cpp"]);
            let Some(e) = done.engine.as_ref() else {
                return format!("{tag}: NO ENGINE (plan error), pre={pre:?}");
            };
            let post = if e.accepted { exit_of(&e.dir, &["m.cpp"]) } else { None };
            let mut img = String::new();
            for (rel, src, _) in &done.fx.sources {
                let t = std::fs::read_to_string(e.dir.join(rel)).unwrap_or_default();
                if t != *src {
                    let _ = write!(img, "\n  --- {rel}\n{t}");
                }
            }
            let wa = e.accepted && e.verified == Some(true) && (!e.clang_ok || post != pre);
            format!(
                "{tag}: {}accepted={} clang_ok={} verified={:?} pre={pre:?} post={post:?} rounds={} refusals={:?}{img}",
                if wa { "WA!! " } else { "" },
                e.accepted,
                e.clang_ok,
                e.verified,
                done.rounds.len(),
                e.refusals,
            )
        }));
        let line = match r {
            Ok(s) => s,
            Err(p) => {
                let msg = p
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_default();
                format!("{tag}: PANIC {}", msg.lines().take(6).collect::<Vec<_>>().join(" / "))
            }
        };
        eprintln!("ZZPROBE {line}");
        out.push(line);
    }
    out
}

#[test]
fn zz_review_249_r4() {
    probe(&[
        // R4 keep, the route moves: the directive's opening holds no stayer.
        (
            "zz249_r4_directive_moves",
            &[(
                "m.cpp",
                "namespace legacy { namespace p { inline namespace v1 { inline int f() { return 1; } } } }\ninline int f() { return 2; }\nnamespace legacy { using namespace p; }\nnamespace legacy { inline int g() { return f(); } }\nint main() { return legacy::g() - 1; }\n",
            )],
            "stay legacy::g\nstay legacy::p::v1::f\n",
        ),
        // R4 keep, the alias the name is written through moves.
        (
            "zz249_r4_alias_moves",
            &[(
                "m.cpp",
                "namespace other { inline namespace v1 { inline int f() { return 1; } } }\nnamespace third { inline int f() { return 2; } }\nnamespace AL = ::third;\nnamespace legacy { namespace AL = ::other; }\nnamespace legacy { inline int g() { return AL::f(); } }\nint main() { return legacy::g() - 1; }\n",
            )],
            "stay legacy::g\n",
        ),
        // R4: two inline depths, the name writes the outer one only; everything stays but f.
        (
            "zz249_r4_two_depths",
            &[(
                "m.cpp",
                "namespace legacy { inline namespace v1 { inline namespace v2 { inline int f() { return 1; } } } }\nnamespace legacy { inline int g() { return v1::f() - 1; } }\nint main() { return legacy::g(); }\n",
            )],
            "stay legacy::g\n",
        ),
        // R4: the holder moves, the view stays inside the inline namespace.
        (
            "zz249_r4_holder_moves_view_stays",
            &[(
                "m.cpp",
                "namespace legacy { inline namespace v1 { inline int f() { return 1; } } }\nnamespace legacy { inline int g() { return f() - 1; } }\nint main() { return legacy::g(); }\n",
            )],
            "stay legacy::v1::f\n",
        ),
        // Overload in both the inline namespace and its parent; one stays.
        (
            "zz249_r4_overload_both",
            &[(
                "m.cpp",
                "namespace legacy { inline int f(int) { return 1; } inline namespace v1 { inline int f(long) { return 2; } } }\nnamespace legacy { inline int g() { return f(1) + f(1L); } }\nint main() { return legacy::g() - 3; }\n",
            )],
            "stay legacy::g\nstay legacy::v1::f\n",
        ),
        // A using-directive into the inline namespace, at file scope.
        (
            "zz249_r4_directive_into_inline",
            &[(
                "m.cpp",
                "namespace legacy { namespace a { inline int f(int) { return 1; } inline namespace v1 { inline int f(long) { return 2; } } } }\nusing namespace legacy::a::v1;\nint main() { return f(1) - 2; }\n",
            )],
            "",
        ),
        // ADL through an inline namespace: S moves, f stays, a global template catches.
        (
            "zz249_r4_adl_split",
            &[(
                "m.cpp",
                "namespace legacy { inline namespace v1 { struct S {}; inline int f(S) { return 1; } } }\ntemplate <class T> int f(T) { return 2; }\nint main() { legacy::S s; return f(s) - 1; }\n",
            )],
            "stay legacy::v1::f\n",
        ),
        // A template specialised through the inline namespace at file scope.
        (
            "zz249_r4_spec_through_inline",
            &[(
                "m.cpp",
                "namespace legacy { inline namespace v1 { template <class T> struct X { static constexpr int v = 1; }; } }\ntemplate <> struct legacy::X<int> { static constexpr int v = 2; };\nint main() { return legacy::X<int>::v - 2; }\n",
            )],
            "",
        ),
        // The same, the primary stays and the specialisation's holder (file scope) is out.
        (
            "zz249_r4_spec_inline_view_stays",
            &[(
                "m.cpp",
                "namespace legacy { inline namespace v1 { template <class T> struct X { static constexpr int v = 1; }; } }\nnamespace legacy { inline int g() { return X<char>::v; } }\nint main() { return legacy::g() - 1; }\n",
            )],
            "stay legacy::v1::X\n",
        ),
        // An inline namespace inside a staying namespace outside the root.
        (
            "zz249_r4_inline_out",
            &[(
                "m.cpp",
                "namespace other { inline namespace v1 { inline int f() { return 1; } } }\nnamespace legacy { using namespace ::other; inline int g() { return f() - 1; } }\nint main() { return legacy::g(); }\n",
            )],
            "",
        ),
    ]);
}

#[test]
fn zz_review_249_rung() {
    probe(&[
        // A relative rung 1 whose new leader `acme` is captured by the moved
        // `legacy::acme` (now `acme::acme`).
        (
            "zz249_rung_nested_to_captures",
            &[(
                "m.cpp",
                "namespace legacy { namespace acme { namespace a { inline int f() { return 2; } } } namespace a { inline int f() { return 1; } } inline int h() { return legacy::a::f(); } }\nint main() { return legacy::h() - 1; }\n",
            )],
            "",
        ),
        // The same with nothing to bind in `acme::acme`: clang rejects.
        (
            "zz249_rung_nested_to_rejects",
            &[(
                "m.cpp",
                "namespace legacy { namespace acme { inline int z() { return 0; } } namespace a { inline int f() { return 1; } } inline int h() { return legacy::a::f(); } }\nint main() { return legacy::h() - 1; }\n",
            )],
            "",
        ),
        // A class named like `--to` at the holder's scope captures the new leader.
        (
            "zz249_rung_class_captures",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\nnamespace x { struct acme { static int f() { return 2; } }; inline int g() { return legacy::f(); } }\nint main() { return x::g() - 1; }\n",
            )],
            "",
        ),
        // A namespace `x::acme` captures the new leader.
        (
            "zz249_rung_ns_captures",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\nnamespace x { namespace acme { inline int f() { return 2; } } inline int g() { return legacy::f(); } }\nint main() { return x::g() - 1; }\n",
            )],
            "",
        ),
        // Partially qualified from inside the root: `a::f` with `a` below the root.
        (
            "zz249_rung_partial_below",
            &[(
                "m.cpp",
                "namespace legacy { namespace a { inline int f() { return 1; } } }\nnamespace legacy { namespace b { inline int g() { return a::f() - 1; } } }\nint main() { return legacy::b::g(); }\n",
            )],
            "stay legacy::b::g\n",
        ),
        // Leader above the root: rule outer::legacy is not this fixture's; here a
        // leader `legacy` written in a staying class scope with a member named legacy.
        (
            "zz249_rung_member_named_legacy",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\nstruct W { static int legacy() { return 0; } static int g() { return ::legacy::f(); } };\nint main() { return W::g() - 1; }\n",
            )],
            "",
        ),
        // `--to` already exists with an overload (two views).
        (
            "zz249_rung_to_exists_overload",
            &[(
                "m.cpp",
                "namespace acme { inline int f(long) { return 2; } }\nnamespace legacy { inline int f(int) { return 1; } }\nint main() { return legacy::f(1) - 1; }\n",
            )],
            "",
        ),
    ]);
}

#[test]
fn zz_review_249_decl() {
    probe(&[
        // A chain of using-declarations.
        (
            "zz249_decl_chain",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\nnamespace a { using legacy::f; }\nnamespace b { using a::f; }\nint main() { return b::f() - 1; }\n",
            )],
            "",
        ),
        // A chain whose first declarator is in a macro body (refused).
        (
            "zz249_decl_chain_macro",
            &[(
                "m.cpp",
                "#define USE_F using legacy::f;\nnamespace legacy { inline int f() { return 1; } }\nnamespace a { USE_F }\nnamespace b { using a::f; }\nint main() { return b::f() - 1; }\n",
            )],
            "",
        ),
        // A cycle of using-declarations inside the root.
        (
            "zz249_decl_cycle",
            &[(
                "m.cpp",
                "namespace legacy { namespace a { inline int f(int) { return 1; } } namespace b { inline int f(long) { return 2; } } namespace a { using b::f; } namespace b { using a::f; } }\nint main() { return legacy::a::f(1) + legacy::b::f(1L) - 3; }\n",
            )],
            "",
        ),
        // The cycle with one side staying.
        (
            "zz249_decl_cycle_split",
            &[(
                "m.cpp",
                "namespace legacy { namespace a { inline int f(int) { return 1; } } namespace b { inline int f(long) { return 2; } } namespace a { using b::f; } namespace b { using a::f; } }\nint main() { return legacy::a::f(1L) + legacy::b::f(1) - 3; }\n",
            )],
            "stay legacy::b::f\n",
        ),
        // A directive through an alias of the root.
        (
            "zz249_decl_directive_alias",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\nnamespace AL = legacy;\nusing namespace AL;\nint main() { return f() - 1; }\n",
            )],
            "",
        ),
        // A friend function declarator (K2b cut).
        (
            "zz249_decl_friend_fn",
            &[(
                "m.cpp",
                "namespace legacy { int peek(); }\nclass C { int v = 1; friend int legacy::peek(); };\nnamespace legacy { int peek() { C c; return c.v; } }\nint main() { return legacy::peek() - 1; }\n",
            )],
            "",
        ),
        // A friend function declarator unqualified, from staying code inside the root.
        (
            "zz249_decl_friend_unqualified",
            &[(
                "m.cpp",
                "namespace legacy { int peek(); }\nnamespace legacy { class C { int v = 1; friend int peek(); }; }\nnamespace legacy { int peek() { C c; return c.v; } }\nint main() { return legacy::peek() - 1; }\n",
            )],
            "stay legacy::C\n",
        ),
        // A using-declaration's declarator written through an inline component it skips.
        (
            "zz249_decl_using_inline",
            &[(
                "m.cpp",
                "namespace legacy { inline namespace v1 { inline int f() { return 1; } } }\ninline int f(long) { return 2; }\nnamespace x { using legacy::f; inline int g() { return f(); } }\nint main() { return x::g() - 1; }\n",
            )],
            "",
        ),
    ]);
}

#[test]
fn zz_review_249_macro_partial_tag() {
    probe(&[
        // The anchor in a macro, the qualifier in the file.
        (
            "zz249_x_anchor_macro",
            &[(
                "m.cpp",
                "#define FN f\nnamespace legacy { inline int f() { return 1; } }\nint main() { return legacy::FN() - 1; }\n",
            )],
            "",
        ),
        // A function-like macro whose body names the root and is invoked inside and outside.
        (
            "zz249_x_body_both",
            &[(
                "m.cpp",
                "#define CALL() legacy::f()\nnamespace legacy { inline int f() { return 1; } inline int g() { return CALL(); } }\nint main() { return CALL() + legacy::g() - 2; }\n",
            )],
            "",
        ),
        // Destructor named through the root.
        (
            "zz249_p_destructor",
            &[(
                "m.cpp",
                "namespace legacy { struct S { int v = 1; ~S() {} }; }\nint main() { legacy::S s; int r = s.v; s.legacy::S::~S(); new (&s) legacy::S; return r - 1; }\n",
            )],
            "",
        ),
        // A qualified operator name, a staying template overload catches it.
        (
            "zz249_p_operator_staying_template",
            &[(
                "m.cpp",
                "namespace legacy { struct S {}; inline int operator+(S, S) { return 1; } template <class T> int operator+(T, T) { return 2; } }\nint main() { legacy::S a, b; return legacy::operator+(a, b) - 1; }\n",
            )],
            "stay legacy::operator+<T>\n",
        ),
        // A qualified operator name, everything moves.
        (
            "zz249_p_operator_moves",
            &[(
                "m.cpp",
                "namespace legacy { struct S {}; inline int operator+(S, S) { return 1; } }\nint main() { legacy::S a, b; return legacy::operator+(a, b) - 1; }\n",
            )],
            "",
        ),
        // A conversion function id naming a root type.
        (
            "zz249_p_conversion",
            &[(
                "m.cpp",
                "namespace legacy { using T = int; }\nstruct C { operator legacy::T() const { return 1; } };\nint main() { C c; return c.operator legacy::T() - 1; }\n",
            )],
            "",
        ),
        // The `template` keyword and `typename`.
        (
            "zz249_p_template_kw",
            &[(
                "m.cpp",
                "namespace legacy { template <class T> struct X { using type = int; static constexpr int v = 1; }; }\ntemplate <class T> int h() { typename legacy::template X<T>::type r = legacy::template X<T>::v; return r; }\nint main() { return h<int>() - 1; }\n",
            )],
            "",
        ),
        // A declaring elaborated tag in staying code; the type moves.
        (
            "zz249_t_elaborated_in_stayer",
            &[(
                "m.cpp",
                "namespace legacy { struct S { int v = 1; }; }\nnamespace legacy { inline int g() { S s; struct S* p = &s; return p->v; } }\nint main() { return legacy::g() - 1; }\n",
            )],
            "stay legacy::g\n",
        ),
        // A friend class in a staying class; the befriended class moves.
        (
            "zz249_t_friend_class",
            &[(
                "m.cpp",
                "namespace legacy { class S; }\nnamespace legacy { class C { int v = 1; friend class S; }; }\nnamespace legacy { class S { public: static int peek() { C c; return c.v; } }; }\nint main() { return legacy::S::peek() - 1; }\n",
            )],
            "stay legacy::C\n",
        ),
    ]);
}

#[test]
fn zz_review_249_r4_controls() {
    probe(&[
        // Control of zz249_r4_alias_moves: no inline namespace.
        (
            "zz249_r4c_alias_moves_noinline",
            &[(
                "m.cpp",
                "namespace other { inline int f() { return 1; } }\nnamespace third { inline int f() { return 2; } }\nnamespace AL = ::third;\nnamespace legacy { namespace AL = ::other; }\nnamespace legacy { inline int g() { return AL::f(); } }\nint main() { return legacy::g() - 1; }\n",
            )],
            "stay legacy::g\n",
        ),
        // The directive written absolutely (it stays valid where it moves).
        (
            "zz249_r4_directive_abs_moves",
            &[(
                "m.cpp",
                "namespace legacy { namespace p { inline namespace v1 { inline int f() { return 1; } } } }\ninline int f() { return 2; }\nnamespace legacy { using namespace ::legacy::p; }\nnamespace legacy { inline int g() { return f(); } }\nint main() { return legacy::g() - 1; }\n",
            )],
            "stay legacy::g\nstay legacy::p::v1::f\n",
        ),
        (
            "zz249_r4c_directive_abs_moves_noinline",
            &[(
                "m.cpp",
                "namespace legacy { namespace p { inline int f() { return 1; } } }\ninline int f() { return 2; }\nnamespace legacy { using namespace ::legacy::p; }\nnamespace legacy { inline int g() { return f(); } }\nint main() { return legacy::g() - 1; }\n",
            )],
            "stay legacy::g\nstay legacy::p::f\n",
        ),
        // A using-declaration that moves away from a staying holder; the target is in
        // an inline namespace outside the root.
        (
            "zz249_r4_usingdecl_moves",
            &[(
                "m.cpp",
                "namespace other { inline namespace v1 { inline int f(int) { return 1; } } }\ninline int f(long) { return 2; }\nnamespace legacy { using ::other::f; }\nnamespace legacy { inline int g() { return f(1); } }\nint main() { return legacy::g() - 1; }\n",
            )],
            "stay legacy::g\n",
        ),
    ]);
}

#[test]
fn zz_review_249_capture() {
    probe(&[
        // A template parameter named like `--to` captures a rung-1 relative leader.
        (
            "zz249_cap_template_param",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\nstruct S { static int f() { return 2; } };\ntemplate <class acme> int g() { return legacy::f(); }\nint main() { return g<S>() - 1; }\n",
            )],
            "",
        ),
        // A block-scope alias named like `--to`.
        (
            "zz249_cap_block_alias",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\nstruct S { static int f() { return 2; } };\ninline int g() { using acme = S; return legacy::f(); }\nint main() { return g() - 1; }\n",
            )],
            "",
        ),
        // A member alias named like `--to`.
        (
            "zz249_cap_member_alias",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\nstruct S { static int f() { return 2; } };\nstruct W { using acme = S; static int g() { return legacy::f(); } };\nint main() { return W::g() - 1; }\n",
            )],
            "",
        ),
        // A base class's member class named like `--to`.
        (
            "zz249_cap_base_member",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\nstruct B { struct acme { static int f() { return 2; } }; };\nstruct D : B { static int g() { return legacy::f(); } };\nint main() { return D::g() - 1; }\n",
            )],
            "",
        ),
        // A namespace `acme` nominated into the holder's scope by a directive.
        (
            "zz249_cap_directive_nested",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\nnamespace x { namespace z { namespace acme { inline int f() { return 2; } } } using namespace z; inline int g() { return legacy::f(); } }\nint main() { return x::g() - 1; }\n",
            )],
            "",
        ),
        // Inside the moved code: a template parameter named like `--to`.
        (
            "zz249_cap_template_param_inside",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } namespace a { inline int f() { return 3; } } }\nstruct S { struct a { static int f() { return 2; } }; };\nnamespace legacy { template <class acme> int g() { return legacy::a::f(); } }\nint main() { return legacy::g<S>() - 3; }\n",
            )],
            "",
        ),
        // A function parameter pack / variable named acme does not capture (control).
        (
            "zz249_cap_variable_control",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\ninline int g() { int acme = 0; return legacy::f() + acme; }\nint main() { return g() - 1; }\n",
            )],
            "",
        ),
    ]);
}

#[test]
fn zz_review_249_above_root() {
    probe_rule(
        Some(("outer::legacy", "outer::acme")),
        &[
            (
                "zz249_ab_member_class_captures",
                &[(
                    "m.cpp",
                    "namespace outer { namespace legacy { inline int f() { return 1; } } struct W { struct acme { static int f() { return 2; } }; static int g() { return legacy::f(); } }; }\nint main() { return outer::W::g() - 1; }\n",
                )],
                "",
            ),
            (
                "zz249_ab_leader_above",
                &[(
                    "m.cpp",
                    "namespace outer { namespace legacy { inline int f() { return 1; } } }\nnamespace z { inline int g() { return outer::legacy::f(); } }\nint main() { return z::g() - 1; }\n",
                )],
                "",
            ),
            (
                "zz249_ab_template_param",
                &[(
                    "m.cpp",
                    "namespace outer { namespace legacy { inline int f() { return 1; } } template <class acme> int g() { return legacy::f(); } }\nstruct S { static int f() { return 2; } };\nint main() { return outer::g<S>() - 1; }\n",
                )],
                "",
            ),
        ],
    );
    probe_rule(
        Some(("outer::legacy", "acme")),
        &[(
            "zz249_ab_leader_above_to_top",
            &[(
                "m.cpp",
                "namespace outer { namespace legacy { inline int f() { return 1; } } }\nstruct S { static int f() { return 2; } };\ntemplate <class acme> int g() { return outer::legacy::f(); }\nint main() { return g<S>() - 1; }\n",
            )],
            "",
        )],
    );
}

/// Q4: main's d04 pipeline image (h2's definition renamed to `acme` away from its
/// staying declaration in the rebuilt `gen/x.h`): compiles, does not link. Does verify
/// accept it?
#[test]
fn zz_review_249_q4_d04_link_verify() {
    if !verify_target() {
        return;
    }
    let tag = "zz249_q4_d04";
    let files: &[(&str, &str)] = &[
        ("n.h", "#pragma once\n#define LNAME legacy\n"),
        ("gen/x.h", "#pragma once\n#include \"n.h\"\nnamespace LNAME { int h2(); }\n"),
        (
            "a.cpp",
            "#include \"gen/x.h\"\nnamespace legacy { int h2() { return 1; } int mv() { return 2; } }\nint main() { return legacy::h2() + legacy::mv(); }\n",
        ),
    ];
    let post_a = "#include \"gen/x.h\"\nnamespace acme { int h2() { return 1; } int mv() { return 2; } }\nint main() { return legacy::h2() + acme::mv(); }\n";
    let done = converge(tag, files, &one("a.cpp"), "");
    let root = done.fx.tree.root().to_path_buf();
    let (pre, post) = (root.join("zz_q4pre"), root.join("zz_q4post"));
    for (rel, text) in files {
        for (d, t) in [(&pre, *text), (&post, if *rel == "a.cpp" { post_a } else { *text })] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), t).unwrap();
        }
    }
    let kept = stayer_unit_ids(&done.out.stay_set, &root, &pre);
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..])];
    let img = verify_cli::Image {
        pre: &pre,
        post: &post,
        observers: &obs,
        declared: "relocate legacy => :: acme\n",
        kept_keys: &kept,
        stays: &[],
        std: "c++20",
    };
    let got = verify_cli::try_verify(&verify_cli::slip_bin(), &root.join("zz_q4verify"), &img);
    let link = exit_of(&post, &["a.cpp"]);
    eprintln!("ZZPROBE {tag}: verify={got:?} post_link_exit={link:?} kept={}", kept.len());
}

#[test]
fn zz_review_249_middle_macro() {
    probe(&[
        // A middle qualifier component written by an object-like macro.
        (
            "zz249_x_middle_macro",
            &[(
                "m.cpp",
                "#define NS a\nnamespace legacy { namespace a { inline int f() { return 1; } } }\nint main() { return legacy::NS::f() - 1; }\n",
            )],
            "",
        ),
        // The same, config-dependent: another configuration names `b`.
        (
            "zz249_x_middle_macro_config",
            &[(
                "m.cpp",
                "#ifdef ALT\n#define NS b\n#else\n#define NS a\n#endif\nnamespace legacy { namespace a { inline int f() { return 1; } } namespace b { inline int f() { return 2; } } }\nint main() { return legacy::NS::f() - 1; }\n",
            )],
            "",
        ),
        // A middle component from a staying holder: unqualified-leader rung 1 written
        // through a macro component (Spell, not Reroot).
        (
            "zz249_x_middle_macro_spell",
            &[(
                "m.cpp",
                "#define NS a\nnamespace legacy { namespace a { inline int f() { return 1; } } }\nnamespace legacy { inline int g() { return NS::f() - 1; } }\nint main() { return legacy::g(); }\n",
            )],
            "stay legacy::g\n",
        ),
        // A comment and line break inside the written name.
        (
            "zz249_p_comment_inside",
            &[(
                "m.cpp",
                "namespace legacy { namespace a { inline int f() { return 1; } } }\nint main() { return legacy:: /* keep */ a\n  ::f() - 1; }\n",
            )],
            "",
        ),
        // A digraph-free alternative: the qualifier spelled with a UCN-free alias
        // component in the middle.
        (
            "zz249_p_alias_middle",
            &[(
                "m.cpp",
                "namespace legacy { namespace a { inline int f() { return 1; } } namespace AA = a; }\nint main() { return legacy::AA::f() - 1; }\n",
            )],
            "",
        ),
    ]);
}
