//! The cases of `slip_refactor`'s `relocate_render.rs`, with `slip verify` run on every
//! converged image (`docs/wp/WP-220.md`, part 2). A plan the fold converges on that
//! verify does not accept fails its case, unless `relocate_render.p1` pins it with the
//! signature of its rejection: class `I` (verify cannot decide), `P1` (verify rejects
//! the prediction), `H` (the harness or tooling) or `K` (a right image rejected through
//! a Kiln defect). The gate runs this target and not `slip_refactor`'s
//! `relocate_render` (`xtask/src/ci.rs`, `NOT_IN_GATE`): every case is here.
//!
//! The target lives in `slip_cli` (WP-220 fix round 2, design 220r §6) so that the
//! `slip` it runs is `CARGO_BIN_EXE_slip`: Cargo builds it for this package's
//! integration tests under its own fingerprints, so a stale executable cannot be run.
//!
//! Below the cases, the tests of the hook itself (`common/verify_cli.rs`): the findings
//! of review-220 (MF2, SF1, SF4) and of its re-checks (MF1, MF2, m9, Q4) as permanent
//! tests.

#[path = "../../slip_refactor/tests/relocate_render.rs"]
mod cases;
#[path = "../../../tests/common/executable.rs"]
mod executable;

use std::path::Path;

use cases::common::{self, proc, verify_cli};
use slip_model::json;
use verify_cli::{Class, Image, Outcome, Pin, Rejection};

/// A tree `pre/a.cpp`, `post/a.cpp` under the work root.
fn tree(name: &str, pre: &str, post: &str) -> case_scratch::Scratch {
    let root = case_scratch::Scratch::from_root(common::work_root, &format!("verify-hook-{name}"))
        .unwrap();
    for (d, t) in [("pre", pre), ("post", post)] {
        std::fs::create_dir_all(root.join(d)).unwrap();
        std::fs::write(root.join(d).join("a.cpp"), t).unwrap();
    }
    root
}

const PRE: &str = "namespace legacy { constexpr int f() { return 1; } }\n\
                   constexpr int g() { return legacy::f(); }\n";
/// `f` moves and its body changes: a mismatch at `legacy::f()`, nothing indeterminate.
const POST_WRONG: &str = "namespace acme { constexpr int f() { return 2; } }\n\
                          constexpr int g() { return acme::f(); }\n";

/// Writes `files` under `<work root>/verify-hook/<name>/{pre,post}`.
fn trees(name: &str, pre: &[(&str, &str)], post: &[(&str, &str)]) -> case_scratch::Scratch {
    let root = case_scratch::Scratch::from_root(common::work_root, &format!("verify-hook-{name}"))
        .unwrap();
    for (side, files) in [("pre", pre), ("post", post)] {
        for (rel, text) in files {
            let p = root.join(side).join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
    }
    root
}

/// Verifies the trees of [`trees`] under `declared`.
fn verify(root: &Path, obs: &[(&str, &[&str])], declared: &str) -> Outcome {
    let img = Image {
        pre: &root.join("pre"),
        post: &root.join("post"),
        observers: obs,
        declared,
        kept_keys: &[],
        stays: &[],
        std: "c++20",
    };
    verify_cli::verify_image(&root.join("work"), &img)
}

fn rejected(o: Outcome) -> Rejection {
    match o {
        Outcome::Rejected(r) => r,
        o => panic!("not a rejection: {o:?}"),
    }
}

fn image<'a>(root: &'a Path, post: &'a Path, stays: &'a [&'a str]) -> Image<'a> {
    Image {
        pre: root,
        post,
        observers: &[("a.cpp", &[])],
        declared: "relocate legacy => :: acme\n",
        kept_keys: &[],
        stays,
        std: "c++20",
    }
}

fn pin(class: Class, lines: &str) -> Pin {
    Pin {
        tag: "t".to_owned(),
        class,
        why: "a pin of the test",
        lines: Pin::parse_expect(lines).unwrap(),
    }
}

/// Whether `SLIP_P1_LIST=1` (a survey, never the gate): `assert_verifies` then prints
/// instead of panicking, so the tests that assert its panic do not apply (re-check c N1).
fn list_mode() -> bool {
    std::env::var_os("SLIP_P1_LIST").is_some_and(|v| v == "1")
}

/// A rejection of these signature lines.
fn sig(lines: &[&str]) -> Rejection {
    let mut lines: Vec<String> = lines.iter().map(|&l| l.to_owned()).collect();
    lines.sort();
    Rejection { lines, text: String::new() }
}

const WP326_PRE: &str = "namespace legacy {
constexpr bool isPow2(unsigned long long v) { return v && !(v & (v - 1)); }
template<unsigned N> struct Small {
    static_assert(isPow2(N), \"N must be a power of two\");
    int a[N];
};
}
int main() { legacy::Small<4> s{}; return s.a[0]; }
";

const WP326_MOVED: &str = "namespace acme {
constexpr bool isPow2(unsigned long long v) { return v && !(v & (v - 1)); }
}
namespace legacy {
template<unsigned N> struct Small {
    static_assert(::acme::isPow2(N), \"N must be a power of two\");
    int a[N];
};
}
int main() { legacy::Small<4> s{}; return s.a[0]; }
";

fn wp326_verify(name: &str, pre: &str, post: &str) -> Outcome {
    let root = tree(name, pre, post);
    let obs = &[("a.cpp", &[][..])];
    for side in ["pre", "post"] {
        assert_eq!(
            cases::clang_image_exit(&root.join(side), &root.join(format!("objs-{side}")), obs),
            Some(0),
            "{name} {side}"
        );
    }
    verify(&root, obs, "relocate legacy => :: acme\nkept legacy::Small\n")
}

fn wp326_assertion_findings(outcome: Outcome) {
    let rejection = rejected(outcome);
    assert_eq!(
        rejection.lines,
        sig(&[
            "finding added 1 legacy::Small::<static_assert>",
            "finding changed 1 legacy::Small",
            "finding removed 1 legacy::Small::<static_assert>",
            "observers mismatch=1",
            "verdict not_verified",
        ])
        .lines,
        "{rejection:?}"
    );
}

/// The class-template assertion contributes no ABI signature bytes and
/// the unsigned argument cannot contribute ADL candidates (Kiln WP-4703).
#[test]
fn wp326_static_assert_call_without_abi_owner() {
    assert_eq!(wp326_verify("wp326-static-assert", WP326_PRE, WP326_MOVED), Outcome::Verified);
}

/// Spec/digest.md §3.3. Both calls are qualified. Rerooting preserves the
/// binding, while changing to the overload in `alt` changes the assertion.
#[test]
fn wp326_static_assert_keeps_qualified_call_binding() {
    let alternate = "namespace alt { constexpr bool isPow2(unsigned v) { return v == 4; } }\n";
    let pre = format!("{alternate}{}", WP326_PRE.replace("isPow2(N)", "::legacy::isPow2(N)"));
    let correct = format!("{alternate}{WP326_MOVED}");
    let wrong = correct.replace("::acme::isPow2(N)", "::alt::isPow2(N)");
    assert_eq!(wp326_verify("wp326-qualified", &pre, &correct), Outcome::Verified);
    wp326_assertion_findings(wp326_verify("wp326-overload", &pre, &wrong));
}

/// The associated class admits ADL, but this ordinary resolved call has
/// one selected callee and no instantiation-time choice.
#[test]
fn wp326_resolved_class_argument_keeps_its_binding() {
    let pre = "namespace legacy {
        struct Arg {};
        constexpr int f(Arg*) { return 7; }
        struct Small { int go() { Arg x; return f(&x); } };
    }
    int main() { return legacy::Small{}.go() == 7 ? 0 : 1; }\n";
    let post = "namespace acme {
        struct Arg {};
        constexpr int f(Arg*) { return 7; }
    }
    namespace legacy {
        struct Small { int go() { ::acme::Arg x; return ::acme::f(&x); } };
    }
    int main() { return legacy::Small{}.go() == 7 ? 0 : 1; }\n";
    assert_eq!(wp326_verify("wp326-resolved-class-argument", pre, post), Outcome::Verified);
}

/// The `StringRef` shape from the LLVM replay. Kiln WP-4734 records the
/// parameter reference as local remapping. Both argument types are fixed
/// at template definition, so `Ast::call_lookup_deferred_to_instantiation`
/// (Kiln `spec/ast.md` §20.1) reports the call closed although ADL ran at
/// definition, and the qualified spelling preserves the callee.
#[test]
fn wp326_member_template_fixed_argument_verifies() {
    let pre = "namespace legacy {
        struct Small;
        constexpr int f(const Small&, unsigned) { return 7; }
        struct Small {
            template<class T> constexpr int get(unsigned radix) const { return f(*this, radix); }
        };
    }
    int main() { return legacy::Small{}.get<int>(0) == 7 ? 0 : 1; }\n";
    let post = "namespace legacy { struct Small; }
    namespace acme { constexpr int f(const legacy::Small&, unsigned) { return 7; } }
    namespace legacy {
        struct Small {
            template<class T> constexpr int get(unsigned radix) const { return ::acme::f(*this, radix); }
        };
    }
    int main() { return legacy::Small{}.get<int>(0) == 7 ? 0 : 1; }\n";
    assert_eq!(wp326_verify("wp326-member-template-fixed-argument", pre, post), Outcome::Verified);
    let literal_pre = pre.replace("*this, radix", "*this, 0u");
    let literal_post = post.replace("*this, radix", "*this, 0u");
    assert_eq!(
        wp326_verify("wp326-member-template-fixed-literal", &literal_pre, &literal_post),
        Outcome::Verified
    );

    let decoy = "namespace legacy { struct Small; }
        namespace alt { constexpr int f(const legacy::Small&, unsigned) { return 7; } }\n";
    let wrong_pre = format!("{decoy}{pre}");
    let wrong_post = format!("{decoy}{}", post.replace("::acme::f", "::alt::f"));
    let outcome = wp326_verify("wp326-member-template-rebound", &wrong_pre, &wrong_post);
    assert_eq!(
        rejected(outcome).lines,
        sig(&[
            "finding changed 1 template <class> int legacy::Small::get(unsigned int) const",
            "finding derived_changed 1 legacy::Small::get<int>(unsigned int) const::<definition>",
            "observers mismatch=1",
            "verdict not_verified",
        ])
        .lines
    );
}

/// The observer sees an uninstantiated class assertion. Its dependent
/// argument can find a better overload later, as the independent client does.
#[test]
fn wp326_static_assert_keeps_dependent_adl() {
    let common = "namespace assoc {
        struct Arg { constexpr operator int() const { return 4; } };
        constexpr bool check(Arg) { return true; }
    }
    struct Base { static constexpr assoc::Arg arg{}; };
    int main() { return 0; }\n";
    let check = "constexpr bool check(int) { return false; }";
    for (name, base, arg, instantiation) in [
        ("dependent-base", " : Base, T", "Small::arg", "Empty"),
        ("dependent-type", "", "T{}", "assoc::Arg"),
    ] {
        let assertion = |call: &str| {
            format!("template<class T> struct Small{base} {{ static_assert({call}({arg})); }};")
        };
        let pre = format!("{common}namespace legacy {{ {check}\n{} }}\n", assertion("check"));
        let post = format!(
            "{common}namespace acme {{ {check} }}\nnamespace legacy {{ {} }}\n",
            assertion("::acme::check")
        );
        wp326_assertion_findings(wp326_verify(name, &pre, &post));

        let client = format!(
            "#include \"a.cpp\"\nstruct Empty {{}};\nlegacy::Small<{instantiation}> instantiate;\n"
        );
        let root = trees(
            &format!("wp326-{name}-client"),
            &[("a.cpp", &pre), ("client.cpp", &client)],
            &[("a.cpp", &post), ("client.cpp", &client)],
        );
        let (pre_ok, pre_stderr) = cases::clang_main_syntax(&root.join("pre"), "client.cpp");
        assert!(pre_ok, "{name}: {pre_stderr}");
        let (post_ok, post_stderr) = cases::clang_main_syntax(&root.join("post"), "client.cpp");
        assert!(
            !post_ok
                && post_stderr.contains("static assertion failed")
                && post_stderr.contains("::acme::check"),
            "{name}: {post_stderr}"
        );
    }
}

/// WP-340: the shapes whose lookup Kiln defers to instantiation
/// (`Ast::call_lookup_deferred_to_instantiation`, Kiln `spec/ast.md` §20.1,
/// `[temp.dep]/2`, `[temp.dep.candidate]`) beyond a type-dependent argument:
/// a pack expansion, a pack of class-type template parameter objects (a
/// pack expansion is type-dependent though each `A` alone is only
/// value-dependent) and a template-id with a dependent template argument.
/// A dependent operator call is outside the accessor; respelling it as a
/// qualified call changes the expression. Qualifying each drops the ADL
/// candidate in `assoc`, and Clang 19 rejects the client's instantiation.
#[test]
fn wp340_qualified_call_loses_deferred_adl() {
    let common = "namespace assoc {
        struct Arg { constexpr operator int() const { return 4; } };
        constexpr bool check(Arg) { return true; }
        template<class U> constexpr bool pick(Arg) { return true; }
        constexpr bool operator==(Arg, int) { return true; }
    }
    struct Wrap { constexpr Wrap(assoc::Arg) {} };
    struct Base { static constexpr assoc::Arg arg{}; };
    int main() { return 0; }\n";
    let decls = "constexpr bool check(int) { return false; }
        template<class U> constexpr bool pick(int) { return false; }
        constexpr bool operator==(Wrap, int) { return false; }";
    for (name, head, call, qualified, instantiation) in [
        ("pack", "template<class... T>", "check(T{}...)", "::acme::check(T{}...)", "assoc::Arg"),
        (
            "class-object-pack",
            "template<assoc::Arg... A>",
            "check(A...)",
            "::acme::check(A...)",
            "assoc::Arg{}",
        ),
        (
            "template-id",
            "template<class T>",
            "pick<T>(Base::arg)",
            "::acme::pick<T>(Base::arg)",
            "int",
        ),
        ("operator", "template<class T>", "T{} == 4", "::acme::operator==(T{}, 4)", "assoc::Arg"),
    ] {
        let assertion = |call: &str| format!("{head} struct Small {{ static_assert({call}); }};");
        let pre = format!("{common}namespace legacy {{ {decls}\n{} }}\n", assertion(call));
        let post = format!(
            "{common}namespace acme {{ {decls} }}\nnamespace legacy {{ {} }}\n",
            assertion(qualified)
        );
        wp326_assertion_findings(wp326_verify(&format!("wp340-{name}"), &pre, &post));

        let client = format!("#include \"a.cpp\"\nlegacy::Small<{instantiation}> instantiate;\n");
        let root = trees(
            &format!("wp340-{name}-client"),
            &[("a.cpp", &pre), ("client.cpp", &client)],
            &[("a.cpp", &post), ("client.cpp", &client)],
        );
        let (pre_ok, pre_stderr) = cases::clang_main_syntax(&root.join("pre"), "client.cpp");
        assert!(pre_ok, "{name}: {pre_stderr}");
        let (post_ok, post_stderr) = cases::clang_main_syntax(&root.join("post"), "client.cpp");
        assert!(
            !post_ok
                && post_stderr.contains("static assertion failed")
                && post_stderr.contains("::acme::"),
            "{name}: {post_stderr}"
        );
    }
}

/// WP-340: an argument naming a class-type template parameter object is
/// value-dependent but not type-dependent, so the call binds at template
/// definition (`[temp.dep]/2`) and Kiln's accessor reports it closed. The
/// image declares a better `assoc::check` after the template and still
/// passes its assertion, as Clang 19 shows, so qualifying the call keeps
/// the binding. Reading instantiation dependence with ADL openness, as
/// WP-326 did, refused this pair.
#[test]
fn wp340_value_dependent_class_argument_verifies() {
    let image = |decls: &str, call: &str| {
        format!(
            "namespace assoc {{ struct Arg {{ constexpr operator int() const {{ return 4; }} }}; }}
            {decls}
            namespace legacy {{ template<assoc::Arg A> struct Small {{ static_assert({call}(A)); }}; }}
            namespace assoc {{ constexpr bool check(Arg) {{ return false; }} }}
            legacy::Small<assoc::Arg{{}}> instantiate;
            int main() {{ return 0; }}\n"
        )
    };
    let check = "constexpr bool check(int) { return true; }";
    let pre = image(&format!("namespace legacy {{ {check} }}"), "check");
    let post = image(&format!("namespace acme {{ {check} }}"), "::acme::check");
    assert_eq!(wp326_verify("wp340-value-dependent-class", &pre, &post), Outcome::Verified);
}

/// WP-340 with Kiln WP-4785. Clang 19 reads `Small::arg`, a member of a
/// class with a dependent base named through the class, as a
/// `DependentScopeDeclRefExpr`. It defers the call and its ADL to
/// instantiation, where `assoc::check`, declared after the template, wins.
/// Kiln makes the inherited member type-dependent and reports the call
/// deferred (`Ast::call_lookup_deferred_to_instantiation`). Qualifying the
/// call loses the instantiation-time candidate: verify rejects the pair.
#[test]
fn wp340_dependent_base_member_keeps_deferred_adl() {
    let image = |decls: &str, call: &str| {
        format!(
            "namespace assoc {{ struct Arg {{ constexpr operator int() const {{ return 4; }} }}; }}
            struct Base {{ static constexpr assoc::Arg arg{{}}; }};
            {decls}
            namespace legacy {{
                template<class T> struct Small : Base, T {{ static_assert({call}(Small::arg)); }};
            }}
            namespace assoc {{ constexpr bool check(Arg) {{ return true; }} }}
            int main() {{ return 0; }}\n"
        )
    };
    let check = "constexpr bool check(int) { return false; }";
    let pre = image(&format!("namespace legacy {{ {check} }}"), "check");
    let post = image(&format!("namespace acme {{ {check} }}"), "::acme::check");
    let client = "#include \"a.cpp\"\nstruct Empty {};\nlegacy::Small<Empty> instantiate;\n";
    let root = trees(
        "wp340-dependent-base-client",
        &[("a.cpp", &pre), ("client.cpp", client)],
        &[("a.cpp", &post), ("client.cpp", client)],
    );
    let (pre_ok, pre_stderr) = cases::clang_main_syntax(&root.join("pre"), "client.cpp");
    assert!(pre_ok, "{pre_stderr}");
    let (post_ok, post_stderr) = cases::clang_main_syntax(&root.join("post"), "client.cpp");
    assert!(!post_ok && post_stderr.contains("static assertion failed"), "{post_stderr}");
    wp326_assertion_findings(wp326_verify("wp340-dependent-base", &pre, &post));
}

/// The hook sees a plain mismatch.
#[test]
fn hook_sees_a_mismatch() {
    let root = tree("mm", PRE, POST_WRONG);
    let o = verify_cli::verify_image(
        &root.join("work"),
        &image(&root.join("pre"), &root.join("post"), &[]),
    );
    assert!(
        matches!(&o, Outcome::Rejected(r) if r.lines.iter().any(|l| l == "finding changed 1 legacy::f()")),
        "{o:?}"
    );
}

/// Keeping the friend definition on the other side of the move changes
/// the result of the access check, even though both images compile.
#[test]
fn wp304_split_friend_changes_instantiated_access() {
    const PRE: &str = "namespace legacy {
        class C { static constexpr int x = 7; template<class T> friend bool f(); };
        template<class T> bool f() { return requires { T::x; }; }
}
        int main() { return legacy::f<legacy::C>() ? 0 : 1; }
";
    const SPLIT: &str = "namespace acme {
        class C { static constexpr int x = 7; template<class T> friend bool f(); };
}
        namespace legacy { template<class T> bool f() { return requires { T::x; }; } }
        int main() { return legacy::f<acme::C>() ? 0 : 1; }
";
    let together = PRE.replace("legacy", "acme");
    let obs = &[("a.cpp", &[][..])];
    let split = tree("wp304-friend-split", PRE, SPLIT);
    let good = tree("wp304-friend-together", PRE, &together);
    for (root, side, expected) in
        [(split.path(), "pre", 0), (good.path(), "post", 0), (split.path(), "post", 1)]
    {
        let exit =
            cases::clang_image_exit(&root.join(side), &root.join(format!("objs-{side}")), obs);
        assert_eq!(exit, Some(expected), "{root:?} {side}");
    }

    let control = verify(
        &good,
        obs,
        "relocate legacy => :: acme
",
    );
    assert!(matches!(control, Outcome::Verified), "{control:?}");

    let (pre, post) = (split.join("pre"), split.join("post"));
    let img = image(&pre, &post, &["legacy::f"]);
    let rejection = rejected(verify_cli::verify_image(&split.join("work"), &img));
    assert_eq!(
        rejection.lines,
        sig(&[
            "finding derived_changed 1 legacy::f<legacy::C>()",
            "finding derived_changed 1 legacy::f<legacy::C>()::<definition>",
            "finding indeterminate 1 template <class> bool legacy::f()",
            "observers mismatch=1",
            "stale 0 a.cpp moved b25b3fce3bf7ea07 acme::f",
            "verdict not_verified",
        ])
        .lines,
        "{rejection:?}"
    );
}

/// The edge-drop migration emitted this qualified friend definition from a
/// previously well-formed definition. Keep the observer's parsing refusal exact.
#[test]
fn wp304_checks_the_edge_drop_image_with_a_qualified_friend_definition() {
    let pre = "namespace legacy { int f(); }\n\
               namespace legacy {\n\
               class C {\n\
                 static constexpr int x = 7;\n\
                 friend int f() { return C::x; }\n\
               };\n\
               }\n\
               namespace legacy { struct Other {}; }\n\
               int main() { return legacy::f() == 7 ? 0 : 1; }\n";
    let post = pre
        .replace("namespace legacy {\nclass C", "namespace acme {\nclass C")
        .replace("friend int f()", "friend int ::legacy::f()")
        .replace("namespace legacy { struct Other", "namespace acme { struct Other");
    let root = tree("wp304-qualified-definition", pre, &post);
    let obs = &[("a.cpp", &[][..])];
    let exit = cases::clang_image_exit(&root.join("pre"), &root.join("objs-pre"), obs);
    assert_eq!(exit, Some(0));
    let (ok, diag) = cases::clang_main_syntax(&root.join("post"), "a.cpp");
    assert!(!ok && diag.contains("friend function definition cannot be qualified"), "{diag}");
    let rejection = rejected(verify(&root, obs, ""));
    assert_eq!(
        rejection.lines,
        sig(&["observers not_parsed=1", "verdict not_verified"]).lines,
        "{rejection:?}"
    );
}

/// The signature of [`POST_WRONG`].
const WRONG: &str = "verdict not_verified | observers mismatch=1 | finding changed 1 legacy::f()";

/// review-220 MF2 (`zz_r220_class_i_pin_does_not_hide_a_mismatch`): a case pinned as
/// class I whose image has a plain mismatch fails: a pin states its signature, and any
/// rejection no longer satisfies any pin.
#[test]
fn class_i_pin_does_not_hide_a_mismatch() {
    if list_mode() {
        return;
    }
    let root = tree("pin", PRE, POST_WRONG);
    let (pre, post, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let pins = [pin(Class::I, "")];
    let r = std::panic::catch_unwind(|| {
        verify_cli::assert_verifies("t", &work, &image(&pre, &post, &[]), &pins, &String::new);
    });
    assert!(r.is_err(), "a class-I pin passed an image whose rejection is a plain mismatch");
    // The pin of the exact signature takes it.
    let pins = [pin(Class::P1, WRONG)];
    verify_cli::assert_verifies("t", &work, &image(&pre, &post, &[]), &pins, &String::new);
}

/// review-220 MF2 (`zz_r220_pin_does_not_hide_a_failed_run`): a pinned case whose run
/// failed (the post-image tree is missing) fails.
#[test]
fn pin_does_not_hide_a_failed_run() {
    if list_mode() {
        return;
    }
    let root = tree("pinfail", PRE, POST_WRONG);
    let (pre, missing, work) = (root.join("pre"), root.join("no-such-post"), root.join("work"));
    let o = verify_cli::verify_image(&work, &image(&pre, &missing, &[]));
    assert!(matches!(o, Outcome::Failed(_)), "{o:?}");
    for p in [pin(Class::P1, WRONG), pin(Class::I, "")] {
        let r = std::panic::catch_unwind(|| {
            verify_cli::assert_verifies(
                "t",
                &work,
                &image(&pre, &missing, &[]),
                std::slice::from_ref(&p),
                &String::new,
            );
        });
        assert!(r.is_err(), "a pinned case passed although its run failed: {p:?}");
    }
}

/// Re-check b MF1, MF2 and m9 (fix round 2, design-220r §4): a pin matches iff the
/// signatures are equal as sorted line sets, its class fits its lines (class I: only
/// `verdict`, `observers`, indeterminate findings and keyless `stale … left -` lines;
/// P1, H, K: at least one other line), and no observer is in a state that is not a
/// comparison's.
#[test]
fn pin_shapes() {
    let io = "verdict not_verified | observers mismatch=1 indeterminate_only=1";
    let ind = "finding indeterminate 1 legacy::rf()";
    let keyless = "stale 0 m.cpp left - legacy::rf()";
    let i = pin(Class::I, &format!("{io} | {ind} | {keyless}"));
    let base = [
        "verdict not_verified",
        "observers mismatch=1 indeterminate_only=1",
        "finding indeterminate 1 legacy::rf()",
        "stale 0 m.cpp left - legacy::rf()",
    ];
    assert_eq!(i.check_class(), Ok(()));
    assert_eq!(i.matches(&sig(&base)), Ok(()));
    // Equal sets only: a line more, a line fewer, or a line twice is another rejection.
    for extra in [
        "finding indeterminate 1 legacy::other()",
        "stale 0 m.cpp left - legacy::rf()",
        "stale 0 m.cpp left 0123456789abcdef legacy::g()",
        "ownership split legacy::hook(int)",
    ] {
        let mut more = base.to_vec();
        more.push(extra);
        let e = i.matches(&sig(&more)).unwrap_err();
        assert!(e.contains(extra), "{extra}: {e}");
    }
    let e = i.matches(&sig(&base[..3])).unwrap_err();
    assert!(e.contains(base[3]), "{e}");
    // m9: a class I pin holding a definite line is refused, whatever it is matched with.
    for definite in [
        "finding changed 1 legacy::g()",
        "finding derived_changed 1 legacy::g()",
        "stale 0 m.cpp left 0123456789abcdef legacy::g()",
        "stale 0 m.cpp moved 0123456789abcdef acme::g()",
        "kept unheld 0123456789abcdef -",
        "kept unfit 0123456789abcdef legacy::S::m()",
        "ownership split legacy::hook(int)",
        "ownership unkeyable function legacy::hook(int)",
        "ownership pending u0.cpp key",
        "declare refused kept @0123456789abcdef",
        "unbound no_unit legacy::aa",
        "names_changed legacy::n",
        "unmarked_invalid observers=1 declarations=1",
    ] {
        let p = pin(Class::I, &format!("{io} | {definite}"));
        let e = p.check_class().unwrap_err();
        assert!(e.contains(definite), "{definite}: {e}");
        let mut lines = base[..2].to_vec();
        lines.push(definite);
        assert!(p.matches(&sig(&lines)).is_err(), "{definite}");
        // The same lines pinned P1, H or K match.
        for class in [Class::P1, Class::H, Class::K] {
            let p = pin(class, &format!("{io} | {definite}"));
            assert_eq!(p.matches(&sig(&lines)), Ok(()), "{definite}");
        }
    }
    // A P1, H or K pin names a definite line.
    for class in [Class::P1, Class::H, Class::K] {
        let p = pin(class, &format!("{io} | {ind} | {keyless}"));
        assert!(p.check_class().is_err(), "{class:?}");
        assert!(p.matches(&sig(&base)).is_err(), "{class:?}");
    }
    // An observer that was not compared satisfies no pin, even one stating it.
    for state in ["not_parsed", "unverifiable", "never_parsed", "failed"] {
        let lines = [&format!("observers {state}=1") as &str, "finding changed 1 legacy::g()"];
        let p = pin(Class::P1, &lines.join(" | "));
        assert!(p.matches(&sig(&lines)).is_err(), "{state}");
    }
    // The lines of a pin are read sorted; a word no signature has is refused.
    assert_eq!(
        Pin::parse_expect("verdict incomplete | finding changed 1 a b | declare refused kept x"),
        Ok(vec![
            "declare refused kept x".to_owned(),
            "finding changed 1 a b".to_owned(),
            "verdict incomplete".to_owned(),
        ])
    );
    assert!(Pin::parse_expect("stale? legacy::rf()").is_err());
    assert!(Pin::parse_expect("kept_via legacy::g()").is_err());
}

/// The template of re-check b's Q2 shape: `rf` (a requires-clause holding a lambda, no
/// key) stays in `legacy`; `g` moves.
const RF: &str = "template <class T> requires ([] { return true; }()) int rf(T) { return 3; }\n";

/// Re-check b Q2: the right image (`g` moves, `rf` stays, keyless), or the wrong one
/// (`g`, keyed, is left in `legacy` too).
fn kl(name: &str, g_moves: bool) -> (case_scratch::Scratch, Rejection) {
    let x = format!("namespace legacy {{\n{RF}inline int g() {{ return 1; }}\n}}\n");
    let m =
        "#include \"x.h\"\nint main() { return legacy::rf(0) == 3 && legacy::g() == 1 ? 0 : 1; }\n";
    let (xp, mp) = if g_moves {
        (
            format!(
                "namespace legacy {{\n{RF}}}\nnamespace acme {{\ninline int g() {{ return 1; }}\n}}\n"
            ),
            "#include \"x.h\"\nint main() { return legacy::rf(0) == 3 && acme::g() == 1 ? 0 : 1; }\n"
                .to_owned(),
        )
    } else {
        (x.clone(), m.to_owned())
    };
    let root = trees(name, &[("x.h", &x), ("m.cpp", m)], &[("x.h", &xp), ("m.cpp", &mp)]);
    let rejection = rejected(verify(&root, &[("m.cpp", &[])], "relocate legacy => :: acme\n"));
    (root, rejection)
}

/// The class I pin of the right image of [`kl`] (as `fr10_kl_alone`'s).
const KL_PIN: &str = "verdict not_verified | observers mismatch=1 indeterminate_only=1 | \
                      finding derived_indeterminate 1 bindings in the satisfaction of template <class> requires (...()) int legacy::rf(type-parameter-0-0)<int> | \
                      finding derived_indeterminate 1 legacy::rf<int>(int) | \
                      finding derived_indeterminate 1 legacy::rf<int>(int)::<definition> | \
                      finding indeterminate 1 main() | \
                      finding indeterminate 1 template <class> requires (...()) int legacy::rf(type-parameter-0-0) | \
                      stale 0 m.cpp left - legacy::rf";

/// Re-check b Q2 (`zz_r220b_q2_i_pin_takes_its_image`): the class I pin takes the right
/// image it was written for.
#[test]
fn pin_takes_its_image() {
    let (_scratch, r) = kl("q2ir", true);
    let p = pin(Class::I, KL_PIN);
    assert_eq!(p.check_class(), Ok(()));
    assert_eq!(p.matches(&r), Ok(()), "{}", r.text);
}

/// Re-check b MF1 (`zz_r220b_q2_i_pin_hides_a_keyed_unit_left_behind`): the wrong image
/// also leaves the keyed `legacy::g()` in `legacy`. Its signature has the line `stale …
/// left <key> legacy::g()`, which the pin does not hold: no count's slack hides it.
#[test]
fn pin_does_not_hide_a_keyed_unit_left_behind() {
    let (_scratch, r) = kl("q2iw", false);
    let e = pin(Class::I, KL_PIN).matches(&r).unwrap_err();
    let left = r
        .lines
        .iter()
        .find(|l| l.starts_with("stale 0 m.cpp left ") && l.ends_with(" legacy::g()"))
        .unwrap_or_else(|| panic!("no keyed `left legacy::g()` line: {}", r.text));
    assert!(!left.contains(" left - "), "{left}");
    assert!(e.contains(left.as_str()), "{e}");
}

/// Re-check b MF2 (`zz_r220b_q2_pin_hides_an_ownership_conflict`): an ownership split
/// (WP-150: `legacy::hook(int)` declared in a read-only header, defined in an owned
/// file the rule moves) is a line of the signature, which no pin that does not state it
/// takes: neither a class I pin (no definite line) nor a pin of the rest.
#[test]
fn pin_does_not_hide_an_ownership_conflict() {
    let d = "namespace legacy { int hook(int); }\n";
    let u0 = "#include \"dep/d.h\"\nint r = legacy::hook(1);\n";
    let root = trees(
        "q2own",
        &[
            ("dep/d.h", d),
            ("u1.cpp", "namespace legacy { int hook(int x) { return x; } }\n"),
            ("u0.cpp", u0),
        ],
        &[
            ("dep/d.h", d),
            ("u1.cpp", "namespace acme { int hook(int x) { return x; } }\n"),
            ("u0.cpp", u0),
        ],
    );
    let r = rejected(verify(
        &root,
        &[("u0.cpp", &[]), ("u1.cpp", &[])],
        "relocate legacy => :: acme\n",
    ));
    let own = r
        .lines
        .iter()
        .find(|l| l.starts_with("ownership "))
        .unwrap_or_else(|| panic!("no ownership line: {}", r.text));
    let e = pin(Class::I, "").matches(&r).unwrap_err();
    assert!(e.contains(own.as_str()), "{e}");
    let rest: Vec<&str> =
        r.lines.iter().filter(|l| !l.starts_with("ownership ")).map(String::as_str).collect();
    let e = pin(Class::P1, &format!("{} | unbound no_unit x", rest.join(" | ")))
        .matches(&r)
        .unwrap_err();
    assert!(e.contains(own.as_str()), "{e}");
    assert_eq!(pin(Class::P1, &r.lines.join(" | ")).matches(&r), Ok(()));
}

/// A report of these members (`spec/verify.md` §7.1), every other one as a run that is
/// not verified writes it.
fn report(extra_top: &str, findings: &str, agreement: &str) -> json::Value {
    let text = format!(
        r#"{{"report":"slip.verify.v1","plan":"01","round":1,"declared":"02","rules":"03","image":[],"limit":64,"locate":16,"closed_world":true,"world":"closed","verdict":"not_verified","observers":{{"plan":1,"selected":1,"verified":0,"mismatch":1,"indeterminate_only":0}},"findings":{findings},"not_verified":[],"exemptions":[],"agreement":{agreement}{extra_top},"run":"/s/r"}}"#
    );
    json::parse(text.as_bytes()).unwrap()
}

const FINDINGS: &str = r#"{"total":1,"listed":1,"groups":[{"kind":"changed","key":"aa","name":"legacy::f()","observers":1,"first":"/r/a.cpp","file":"/r/a.cpp","pre":null,"post":null,"where":null}]}"#;
const AGREEMENT: &str = r#"{"rules":1,"stale":[{"rule":0,"observer":"0b","main":"/r/a.cpp","direct":1,"kept_via":0,"entities":[{"how":"direct","key":"0123456789abcdef0123","keyed":true,"name":"legacy::g()"}],"entities_more":0}],"unused":[]}"#;

/// Re-check b MF2's class (design-220r §4, "consumed, not sampled"; "exact or
/// nothing"): the signature reads every member of the report. A member it does not
/// read, at the top or inside `agreement`, a stale entry or a finding group, makes the
/// outcome `Failed`, never a match; so does a list with a remainder (findings not all
/// listed, a stale pair's `entities_more`, a stale pair listing fewer entities than its
/// counts).
#[test]
fn signature_refuses_an_unknown_report_member() {
    let ok = verify_cli::signature(&report("", FINDINGS, AGREEMENT), "/r").unwrap();
    assert_eq!(
        ok,
        [
            "finding changed 1 legacy::f()",
            "observers mismatch=1",
            "stale 0 a.cpp left 0123456789abcdef legacy::g()",
            "verdict not_verified",
        ]
    );
    let refused = |r: json::Value, why: &str| {
        let e = verify_cli::signature(&r, "/r").unwrap_err();
        assert!(e.contains(why), "{why}: {e}");
    };
    refused(report(r#","zz_new":{"n":1}"#, FINDINGS, AGREEMENT), "does not read: zz_new");
    refused(
        report("", FINDINGS, &AGREEMENT.replace(r#""unused":[]"#, r#""unused":[],"zz_new":[]"#)),
        "does not read: agreement.zz_new",
    );
    refused(
        report(
            "",
            FINDINGS,
            &AGREEMENT.replace(r#""entities_more":0"#, r#""entities_more":0,"zz":1"#),
        ),
        "does not read: agreement.stale[].zz",
    );
    refused(
        report("", &FINDINGS.replace(r#""where":null"#, r#""where":null,"zz":1"#), AGREEMENT),
        "does not read: findings.groups[].zz",
    );
    refused(report("", &FINDINGS.replace(r#""total":1"#, r#""total":2"#), AGREEMENT), "not exact");
    refused(
        report("", FINDINGS, &AGREEMENT.replace(r#""entities_more":0"#, r#""entities_more":1"#)),
        "not exact",
    );
    refused(
        report("", FINDINGS, &AGREEMENT.replace(r#""direct":1"#, r#""direct":2"#)),
        "lists 1 entities of 2",
    );
    // The world is required: these fixtures run in the closed one.
    let text = json::write_compact(&report("", FINDINGS, AGREEMENT)).unwrap();
    for (said, other) in [
        (r#""closed_world":true,"#, ""),
        (r#""closed_world":true,"#, r#""closed_world":false,"#),
        (r#""world":"closed","#, ""),
        (r#""world":"closed","#, r#""world":"open","#),
    ] {
        assert!(text.contains(said), "{text}");
        let other = json::parse(text.replace(said, other).as_bytes()).unwrap();
        refused(other, "requires the closed world");
    }
}

/// The `agreement.skipped_includes` member (WP-242): a listing alone adds no line, a
/// refused reader does, and an unknown member inside it is refused as elsewhere. An
/// opener that the closed world lets through adds none.
#[test]
fn signature_reads_the_skipped_includes() {
    let with = |refused: u32, extra: &str| {
        let member = format!(
            r#""unused":[],"skipped_includes":{{"named":[{{"file":"/r/d.h","line":2,"column":1,"directive":"include","written":"X","target":null,"found":false,"answer":"macro","observers":1,"first":"/r/a.cpp"{extra}}}],"groups":[{{"file":"/r/d.h","line":4,"column":1,"answer":"closed world","observers":1,"first":"/r/a.cpp"}}],"closed_world_places":1,"refused_observers":{refused},"unread_files":[]}}"#
        );
        report("", FINDINGS, &AGREEMENT.replace(r#""unused":[]"#, &member))
    };
    let plain = verify_cli::signature(&report("", FINDINGS, AGREEMENT), "/r").unwrap();
    assert_eq!(verify_cli::signature(&with(0, ""), "/r").unwrap(), plain);
    let refused = verify_cli::signature(&with(2, ""), "/r").unwrap();
    let new: Vec<&String> = refused.iter().filter(|l| !plain.contains(l)).collect();
    assert_eq!(new, ["skipped includes refused=2"]);
    let e = verify_cli::signature(&with(0, r#","zz":1"#), "/r").unwrap_err();
    assert!(e.contains("does not read: agreement.skipped_includes.named[].zz"), "{e}");
}

/// Re-check b Q4 (`zz_r220b_q4_c1v_friend_spec_right_image_verifies`), the right image
/// of `c1v_friend_spec_stay_a` (`A`, `MB` stay; `fs`, `Other` move). clang 19 and gcc:
/// `struct MB` in `friend int ::acme::fs<>(struct MB *);` inside `legacy::A` is
/// `legacy::MB`. Un-ignored in WP-233: fixed by Kiln WP-3868 (pin 7445c40de).
#[test]
fn c1v_friend_spec_right_image_verifies() {
    let pre_h = "namespace legacy {\ntemplate <class T> int fs(T *) { return 1; }\n\
                 struct A { friend struct MB; friend int fs<>(struct MB *); };\n\
                 struct MB { int v = 5; };\nstruct Other {};\n}\n";
    let pre_c = "#include \"h.h\"\nlegacy::A ga;\nlegacy::Other go;\nlegacy::MB gm;\nint r = legacy::fs(&gm);\n";
    let post_h = "namespace acme {\ntemplate <class T> int fs(T *) { return 1; }\n}\n\
                  namespace legacy {\nstruct A { friend struct MB; friend int ::acme::fs<>(struct MB *); };\n\
                  struct MB { int v = 5; };\n}\nnamespace acme {\nstruct Other {};\n}\n";
    let post_c = "#include \"h.h\"\nlegacy::A ga;\nacme::Other go;\nlegacy::MB gm;\nint r = acme::fs(&gm);\n";
    let root =
        trees("q4", &[("h.h", pre_h), ("c.cpp", pre_c)], &[("h.h", post_h), ("c.cpp", post_c)]);
    let o = verify(
        &root,
        &[("c.cpp", &[])],
        "relocate legacy => :: acme\nkept [class] legacy::A\nkept [class] legacy::MB\n",
    );
    assert_eq!(o, Outcome::Verified);
}

/// review-220 SF4: the stayer lines come from the policy's `stay` lines too, not from
/// the planner's stay set alone. A stayer the policy names that the post-image moved,
/// with no key from the planner, is stale (`slip declare` binds `stayer @<key>` in the
/// pre-images, WP-220 fix rounds 2 and 4), not accepted.
#[test]
fn policy_stay_is_kept_when_the_plan_drops_it() {
    let pre = "namespace legacy { inline int s() { return 0; } inline int m() { return 1; } }\n\
               int u() { return legacy::s() + legacy::m(); }\n";
    let post = "namespace acme { inline int s() { return 0; } inline int m() { return 1; } }\n\
                int u() { return acme::s() + acme::m(); }\n";
    let root = tree("stay", pre, post);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    // Without the policy's line, verify's comparison alone accepts the moved stayer.
    assert_eq!(verify_cli::verify_image(&work, &image(&p, &q, &[])), Outcome::Verified);
    let r = rejected(verify_cli::verify_image(&work, &image(&p, &q, &["legacy::s"])));
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap();
    let kept: Vec<&str> = declared.lines().filter_map(|l| l.strip_prefix("stayer @")).collect();
    assert_eq!(kept.len(), 1, "{declared}");
    // The line names the unit id in full (design 224r §2); verify's lines print its
    // first 16 digits.
    assert_eq!(kept[0].len(), 64, "{declared}");
    let key = &kept[0][..16];
    assert!(r.lines.contains(&format!("stale 0 a.cpp moved {key} acme::s()")), "{}", r.text);
    assert!(r.lines.contains(&format!("kept unheld {key} acme::s()")), "{}", r.text);
    // A stay target no pre-image unit is named by is not written, and is a rejection of
    // its own, with the rest of the image verified: never dropped.
    let r = rejected(verify_cli::verify_image(&work, &image(&p, &q, &["legacy::nothing"])));
    assert_eq!(r.lines, ["observers verified=1", "unbound no_unit legacy::nothing"], "{}", r.text);
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap();
    assert!(!declared.contains("stayer"), "{declared}");
    // Only a pin that names the target takes it.
    assert!(pin(Class::H, "observers verified=1").matches(&r).is_err());
    pin(Class::H, "observers verified=1 | unbound no_unit legacy::nothing").matches(&r).unwrap();
    // A stay target naming a unit a line already names writes no second line.
    let r = rejected(verify_cli::verify_image(&work, &image(&p, &q, &["legacy::s", "legacy::s"])));
    assert!(!r.lines.iter().any(|l| l.starts_with("declare ")), "{}", r.text);
    // A stay target of a post-image unit only (`acme::s`): the pre-image has none; the
    // harness does not read the post-image's units (design-220r §5).
    let r = rejected(verify_cli::verify_image(&work, &image(&p, &q, &["acme::s"])));
    assert!(r.lines.contains(&"unbound no_unit acme::s".to_owned()), "{}", r.text);
    let _ = std::fs::remove_dir_all(&root);
}

// ----- WP-220 fix round 3 -----------------------------------------------------------------

/// Verifies `pre` → `post` (one file `a.cpp`) under `legacy => acme` with the policy
/// `stay` targets `stays`; the outcome and the declared text the harness wrote.
fn stay_image(
    name: &str,
    pre: &str,
    post: &str,
    stays: &[&str],
) -> (case_scratch::Scratch, Outcome, String) {
    let root = tree(name, pre, post);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let o = verify_cli::try_verify(&verify_cli::slip_bin(), &work, &image(&p, &q, stays))
        .unwrap_or_else(|e| Outcome::Failed(format!("the run failed: {e}")));
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default();
    (root, o, declared)
}

/// Whether `r` has a `stale <rule> <observer> moved <key16> <name>` line naming `name`
/// (verify names the entity it finds moved by its post-image name, `spec/verify.md` §9.2).
fn moved(r: &Rejection, name: &str) -> bool {
    r.lines.iter().any(|l| {
        l.starts_with("stale ")
            && l.split_once(" moved ")
                .and_then(|(_, t)| t.split_once(' '))
                .is_some_and(|(_, n)| n == name)
    })
}

/// P-b (design 224r §1.3, §5), the bug class "a policy or declare target bound by matching
/// printed names instead of by the structured designator or unit id". Re-check c MF1
/// (`zz_review220c_stay_target_partly_bound`): `stay legacy::f` over `legacy::f(int)` and
/// the template `legacy::f(T *)` (display name `template <class> int legacy::f(
/// type-parameter-0-0)`). The image moves the template to `acme`; clang 19: a
/// dependency's `legacy::f(&i)` no longer compiles ("cannot initialize a parameter of
/// type 'int' with an rvalue of type 'int *'"). `slip units --name legacy::f` lists every
/// unit the designator `legacy::f` names (the fold's index): `f(int)` and the template,
/// each a `stayer` line; verify finds the template moved. Variants of the class, each a unit whose display name is not the target, each
/// checked with clang 19: an inline namespace's member, a block-scope `extern`, a hidden
/// friend.
#[test]
fn policy_stay_name_target_binds_every_overload() {
    let stayers = |d: &str| d.lines().filter(|l| l.starts_with("stayer @")).count();
    let pre = "namespace legacy { int f(int) { return 0; } template <class T> int f(T *) { return 1; }\n\
               int m() { return 2; } }\n\
               int u() { int i = 0; return legacy::f(1) + legacy::f(&i) + legacy::m(); }\n";
    let post = "namespace legacy { int f(int) { return 0; } }\n\
                namespace acme { template <class T> int f(T *) { return 1; } int m() { return 2; } }\n\
                int u() { int i = 0; return legacy::f(1) + acme::f(&i) + acme::m(); }\n";
    let (_scratch, o, declared) = stay_image("pb-mf1", pre, post, &["legacy::f"]);
    let r = rejected(o);
    assert!(moved(&r, "acme::f"), "{}\n{declared}", r.text);
    assert!(!r.lines.iter().any(|l| l.starts_with("unbound")), "{}\n{declared}", r.text);
    // `f(int)` and the template (designator `legacy::f`); the implicit specialisation
    // `f<int>` is a derived unit, no declaration of the name, as in the fold.
    assert_eq!(stayers(&declared), 2, "{declared}");
    // The image that keeps the whole set is a right image, and is accepted.
    let whole = "namespace legacy { int f(int) { return 0; } template <class T> int f(T *) { return 1; } }\n\
                 namespace acme { int m() { return 2; } }\n\
                 int u() { int i = 0; return legacy::f(1) + legacy::f(&i) + acme::m(); }\n";
    let (_scratch, o, declared) = stay_image("pb-mf1-whole", pre, whole, &["legacy::f"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
    // A target with a parameter list has no designator hit; it binds the display name
    // byte-equal to it, `f(int)` alone: the template, left in `legacy` with nothing to
    // keep it, is stale, not accepted.
    let (_scratch, o, declared) = stay_image("pb-mf1-exact", pre, whole, &["legacy::f(int)"]);
    let r = rejected(o);
    assert!(!r.lines.iter().any(|l| l.starts_with("unbound")), "{}\n{declared}", r.text);
    assert_eq!(stayers(&declared), 1, "{declared}");

    // An inline namespace's member `legacy::v1::f(double)` ([namespace.def]/7: the
    // qualified name `legacy::f` designates it): the image moves it; clang 19: a
    // dependency's `legacy::f(1.5)` then calls `f(int)`.
    let pre = "namespace legacy { int f(int) { return 0; } inline namespace v1 { int f(double) { return 1; } }\n\
               int m() { return 2; } }\n\
               int u() { return legacy::f(1) + legacy::f(1.5) + legacy::m(); }\n";
    let post = "namespace legacy { int f(int) { return 0; } }\n\
                namespace acme { inline namespace v1 { int f(double) { return 1; } } int m() { return 2; } }\n\
                int u() { return legacy::f(1) + acme::f(1.5) + acme::m(); }\n";
    let (_scratch, o, declared) = stay_image("pb-inline-ns", pre, post, &["legacy::f"]);
    let r = rejected(o);
    assert!(moved(&r, "acme::f(double)"), "{}\n{declared}", r.text);
    assert_eq!(stayers(&declared), 2, "{declared}");

    // A function first declared at block scope (`extern int f(double);` in `legacy::g`,
    // display name `f(double)`), defined later in `legacy`: the image moves its
    // definition; clang 19: `legacy::g` no longer links ("undefined reference to
    // `legacy::f(double)'").
    let pre = "namespace legacy { int f(int) { return 0; } inline int g() { extern int f(double); return f(1.5); }\n\
               int f(double) { return 1; } int m() { return 2; } }\n\
               int u() { return legacy::f(1) + legacy::g() + legacy::m(); }\n";
    let post = "namespace legacy { int f(int) { return 0; } inline int g() { extern int f(double); return f(1.5); } }\n\
                namespace acme { int f(double) { return 1; } int m() { return 2; } }\n\
                int u() { return legacy::f(1) + legacy::g() + acme::m(); }\n";
    let (_scratch, o, declared) =
        stay_image("pb-block-first", pre, post, &["legacy::f", "legacy::g"]);
    let r = rejected(o);
    assert!(moved(&r, "acme::f(double)"), "{}\n{declared}", r.text);
    assert_eq!(stayers(&declared), 3, "{declared}");

    // A hidden friend `f(S)` of `legacy::S` beside `legacy::f(int)`: the image takes it
    // out of `S` into `acme`; clang 19: a dependency's `f(legacy::S{})` no longer
    // compiles ("no matching function for call to 'f'").
    let pre = "namespace legacy { struct S { friend int f(S) { return 0; } }; int f(int) { return 1; }\n\
               int m() { return 2; } }\n\
               int u() { return f(legacy::S{}) + legacy::f(1) + legacy::m(); }\n";
    let post = "namespace legacy { struct S { }; int f(int) { return 1; } }\n\
                namespace acme { int f(legacy::S) { return 0; } int m() { return 2; } }\n\
                int u() { return acme::f(legacy::S{}) + legacy::f(1) + acme::m(); }\n";
    let (_scratch, o, declared) = stay_image("pb-hidden-friend", pre, post, &["legacy::f"]);
    let r = rejected(o);
    assert!(moved(&r, "acme::f(legacy::S)"), "{}\n{declared}", r.text);
    assert_eq!(stayers(&declared), 2, "{declared}");
}

/// Fix round 3's variants of MF1's class, each checked with clang 19, under P-b's binder
/// (design 224r §5, ledger row 83: the units `slip units --name` lists): a moved unit of
/// the binding is named `moved`; a right image verifies.
#[test]
fn policy_stay_partial_variants() {
    // A class and a function template of the class's name (`struct T`, `int T(int)`,
    // `template <class X> int T(X *)`): `stay legacy::T` binds all three, the template
    // moves.
    let pre = "namespace legacy { struct T { int v; }; int T(int) { return 0; }\n\
               template <class X> int T(X *) { return 1; } int m() { return 2; } }\n\
               int u() { int i = 0; struct legacy::T t{3}; return legacy::T(1) + legacy::T(&i) + t.v + legacy::m(); }\n";
    let post = "namespace legacy { struct T { int v; }; int T(int) { return 0; } }\n\
                namespace acme { template <class X> int T(X *) { return 1; } int m() { return 2; } }\n\
                int u() { int i = 0; struct legacy::T t{3}; return legacy::T(1) + acme::T(&i) + t.v + acme::m(); }\n";
    let (_scratch, o, declared) = stay_image("fr3-class-fn", pre, post, &["legacy::T"]);
    let r = rejected(o);
    assert!(moved(&r, "acme::T"), "{}\n{declared}", r.text);
    // The class and the function alone, both staying.
    let pre = "namespace legacy { struct T { int v; }; int T(int) { return 0; } int m() { return 2; } }\n\
               int u() { struct legacy::T t{3}; return legacy::T(1) + t.v + legacy::m(); }\n";
    let post = "namespace legacy { struct T { int v; }; int T(int) { return 0; } }\n\
                namespace acme { int m() { return 2; } }\n\
                int u() { struct legacy::T t{3}; return legacy::T(1) + t.v + acme::m(); }\n";
    let (_scratch, o, declared) = stay_image("fr3-class-fn-right", pre, post, &["legacy::T"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
    // An operator's overload set with a template: the template moves.
    let pre = "namespace legacy { struct A {}; int operator+(A, int) { return 0; }\n\
               template <class X> int operator+(A, X *) { return 1; } int m() { return 2; } }\n\
               int u() { int i = 0; legacy::A a; return (a + 1) + (a + &i) + legacy::m(); }\n";
    let post = "namespace legacy { struct A {}; int operator+(A, int) { return 0; } }\n\
                namespace acme { template <class X> int operator+(legacy::A, X *) { return 1; } int m() { return 2; } }\n\
                int u() { int i = 0; legacy::A a; return (a + 1) + acme::operator+(a, &i) + acme::m(); }\n";
    let (_scratch, o, declared) =
        stay_image("fr3-operator", pre, post, &["legacy::operator+", "legacy::A"]);
    let r = rejected(o);
    assert!(moved(&r, "acme::operator+"), "{}\n{declared}", r.text);
    // Two plain overloads of an operator, both staying.
    let pre = "namespace legacy { struct A {}; int operator+(A, int) { return 0; }\n\
               int operator+(A, double) { return 1; } int m() { return 2; } }\n\
               int u() { legacy::A a; return (a + 1) + (a + 1.5) + legacy::m(); }\n";
    let post = "namespace legacy { struct A {}; int operator+(A, int) { return 0; }\n\
                int operator+(A, double) { return 1; } }\n\
                namespace acme { int m() { return 2; } }\n\
                int u() { legacy::A a; return (a + 1) + (a + 1.5) + acme::m(); }\n";
    let (_scratch, o, declared) =
        stay_image("fr3-operator-right", pre, post, &["legacy::operator+", "legacy::A"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
    // A block-scope `extern int f(double);` in `legacy::g`: Kiln keys it under `legacy`
    // (its target scope), name `f`, designator `legacy::f` (block-first). `stay legacy::f`
    // binds it; the image moves nothing
    // of it: a right image, accepted (fix round 3 over-rejected it as `partial`).
    let pre = "namespace legacy { int f(int) { return 0; } inline int g() { extern int f(double); return 0; }\n\
               int m() { return 2; } }\n\
               int u() { return legacy::f(1) + legacy::g() + legacy::m(); }\n";
    let post = "namespace legacy { int f(int) { return 0; } inline int g() { extern int f(double); return 0; } }\n\
                namespace acme { int m() { return 2; } }\n\
                int u() { return legacy::f(1) + legacy::g() + acme::m(); }\n";
    let (_scratch, o, declared) =
        stay_image("fr3-block-extern", pre, post, &["legacy::f", "legacy::g"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
}

/// WP-220 fix round 4 (design 220r2 §3, "claim, not refusal"): a unit of the target's
/// name in a namespace no rule touches (`other::f`) is claimed too, and it stays: held,
/// and the right image is accepted (fix round 3 rejected it as `partial`).
#[test]
fn policy_stay_unrelated_same_name_staying_verifies() {
    let pre = "namespace other { int f(char) { return 3; } }\n\
               namespace legacy { int f(int) { return 0; } int m() { return 2; } }\n\
               int u() { return legacy::f(1) + other::f('c') + legacy::m(); }\n";
    let post = "namespace other { int f(char) { return 3; } }\n\
                namespace legacy { int f(int) { return 0; } }\n\
                namespace acme { int m() { return 2; } }\n\
                int u() { return legacy::f(1) + other::f('c') + acme::m(); }\n";
    let (_scratch, o, declared) = stay_image("fr4-other-ns", pre, post, &["legacy::f"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
    // P-b (design 224r §1.3, §5): the target binds what its designator names,
    // `legacy::f(int)`; `other::f` is not designated by `legacy::f` and has no line.
    assert_eq!(declared.lines().filter(|l| l.starts_with("stayer @")).count(), 1, "{declared}");
}

/// WP-220 fix round 4 (design 220r2 §3, kept-key relief): the policy binds `f(int)` by
/// its parameter list, the planner keeps the template `f(T *)` by its key; the right
/// image keeps both: each has a line, each is held, the image is accepted.
#[test]
fn policy_stay_other_overload_kept_by_planner_verifies() {
    let pre = "namespace legacy {\nint f(int) { return 0; }\ntemplate <class T> int f(T *) { return 1; }\n\
               int m() { return 2; }\n}\n\
               int u() { int i = 0; return legacy::f(1) + legacy::f(&i) + legacy::m(); }\n";
    let (_fixture, kept) = cases::planner_kept(
        "fr4_kept_relief",
        &[("a.cpp", pre)],
        &[("a.cpp", &[])],
        "stay legacy::f\n",
    );
    assert_eq!(kept.len(), 2, "the planner keeps both: {kept:?}");
    let post = "namespace legacy {\nint f(int) { return 0; }\ntemplate <class T> int f(T *) { return 1; }\n}\n\
                namespace acme {\nint m() { return 2; }\n}\n\
                int u() { int i = 0; return legacy::f(1) + legacy::f(&i) + acme::m(); }\n";
    let root = tree("fr4-kept-relief", pre, post);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let stays = ["legacy::f(int)"];
    let img = Image { kept_keys: &kept, ..image(&p, &q, &stays) };
    let o = verify_cli::try_verify(&verify_cli::slip_bin(), &work, &img)
        .unwrap_or_else(Outcome::Failed);
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default();
    assert_eq!(o, Outcome::Verified, "{declared}");
    // The target's line names a unit a planner line already names: not written twice.
    assert_eq!(declared.lines().filter(|l| l.starts_with("stayer @")).count(), 2, "{declared}");
    let _ = std::fs::remove_dir_all(&root);
}

/// WP-220 fix round 4 (design 220r2 §3, owner relief; step 0 (c)): `stay legacy::TM`
/// over an instantiated class template. The right image (TM stays, `m` moves) is
/// accepted (fix round 3: `partial`). P-b (design 224r §5): the target binds `TM`, the
/// unit its designator names; the implicit specialisation `legacy::TM<int>` is a
/// derived unit, which the fold does not bind either.
#[test]
fn policy_stay_instantiated_template_verifies() {
    let pre = "namespace legacy { template <class T> struct TM { T v; }; int m() { return 2; } }\n\
               int u() { legacy::TM<int> t{1}; return t.v + legacy::m(); }\n";
    let post = "namespace legacy { template <class T> struct TM { T v; }; }\n\
                namespace acme { int m() { return 2; } }\n\
                int u() { legacy::TM<int> t{1}; return t.v + acme::m(); }\n";
    let (_scratch, o, declared) = stay_image("fr4-tm", pre, post, &["legacy::TM"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
    assert_eq!(declared.lines().filter(|l| l.starts_with("stayer @")).count(), 1, "{declared}");
}

/// Re-check d MF2 m1 and m2 (WP-220 fix round 4): `stay legacy::g` over a
/// using-declaration of `g` and a `g(int)`; the image moves the using-declaration to
/// `acme`. clang 19 (re-check d `probes/clang.txt`): a dependency's `legacy::g(1.5)`
/// silently becomes 0 (it called `g(double)` through the using-declaration). Fix round
/// 4's binder claimed the using-declaration and its shadow (`Key` name `g`), and verify
/// named them moved. m1: the target is a dependency's (`dep/`, read-only); m2: the
/// target is owned, `legacy::detail::g`, and a second `stay` keeps it.
///
/// P-b's stop, ruled (bug class: a policy target bound by matching printed names instead
/// of by the structured designator): before the ruling a using-declaration had no
/// designator and a display name (`legacy::<using dep::g>`) no target equals, so `stay
/// legacy::g` bound `g(int)` alone and verify accepted both images. A namespace-scope
/// using-declarator is now designated by its namespace and the name it introduces
/// (`using_decl`): `legacy::g` binds it and `g(int)`, and both images are rejected. The
/// image that keeps the whole set (clang 19: the dependency's `legacy::g(1.5)` is 1
/// before and after) is verified under the planner's keys, which hold the
/// using-declaration's shadow.
#[test]
fn policy_stay_using_declaration_moved_is_rejected() {
    let dep = ("dep/d.h", "namespace dep { inline int g(double) { return 1; } }\n");
    let post = "#include \"dep/d.h\"\n\
                namespace legacy { int g(int) { return 0; } }\n\
                namespace acme { using dep::g; int m() { return 2; } }\n\
                int u() { return legacy::g(1) + acme::g(1.5) + acme::m(); }\n";
    let root = trees("fr4-m1", &[dep, ("a.cpp", pre_m1())], &[dep, ("a.cpp", post)]);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let o1 = verify_cli::verify_image(&work, &image(&p, &q, &["legacy::g"]));
    let declared1 = std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&root);
    let pre = "namespace legacy { namespace detail { int g(double) { return 1; } }\n\
               using detail::g; int g(int) { return 0; } int m() { return 2; } }\n\
               int u() { return legacy::g(1) + legacy::g(1.5) + legacy::m(); }\n";
    let post = "namespace legacy { namespace detail { int g(double) { return 1; } } int g(int) { return 0; } }\n\
                namespace acme { using ::legacy::detail::g; int m() { return 2; } }\n\
                int u() { return legacy::g(1) + acme::g(1.5) + acme::m(); }\n";
    let (_scratch, o2, declared2) =
        stay_image("fr4-m2", pre, post, &["legacy::g", "legacy::detail::g"]);
    let (Outcome::Rejected(r1), Outcome::Rejected(r2)) = (&o1, &o2) else {
        panic!("m1: {o1:?}\n{declared1}\nm2: {o2:?}\n{declared2}");
    };
    assert!(moved(r1, "acme::g"), "m1: {}\n{declared1}", r1.text);
    assert!(!moved(r1, "acme::g(int)"), "m1: {}\n{declared1}", r1.text);
    assert!(moved(r2, "acme::g"), "m2: {}\n{declared2}", r2.text);
    // The using-declaration and `g(int)`: two `stayer` lines (m2: and `detail::g`).
    assert_eq!(stayers(&declared1), 2, "{declared1}");
    assert_eq!(stayers(&declared2), 3, "{declared2}");
    let whole = "#include \"dep/d.h\"\n\
                 namespace legacy { using dep::g; int g(int) { return 0; } }\n\
                 namespace acme { int m() { return 2; } }\n\
                 int u() { return legacy::g(1) + legacy::g(1.5) + acme::m(); }\n";
    let (_planner, _scratch, o, declared) =
        dep_stay_image_planned("pb-m1-whole", pre_m1(), whole, &["legacy::g"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
    // Without the planner's keys the shadow of the kept using-declaration is in no line:
    // the right image fails closed on it (stale `left`), never the other way round.
    let (_scratch, o, declared) =
        dep_stay_image("pb-m1-whole-alone", pre_m1(), whole, &["legacy::g"]);
    let r = rejected(o);
    assert!(r.lines.iter().any(|l| l.starts_with("stale 0 a.cpp left ")), "{}\n{declared}", r.text);
}

/// The count of `stayer @` lines of `slip declare`'s output.
fn stayers(declared: &str) -> usize {
    declared.lines().filter(|l| l.starts_with("stayer @")).count()
}

/// The `dep/d.h` of the using-declaration tests: a dependency's header (read-only).
const USING_DEP: &str = "namespace dep { inline int f(double) { return 1; } inline int g(double) { return 1; }\n\
    struct T { int v = 3; }; struct O {}; inline int operator<<(O, int) { return 7; }\n\
    enum class E { Red = 5 }; }\n";

/// Re-check d MF2 m1's pre-image.
fn pre_m1() -> &'static str {
    "#include \"dep/d.h\"\n\
     namespace legacy { using dep::g; int g(int) { return 0; } int m() { return 2; } }\n\
     int u() { return legacy::g(1) + legacy::g(1.5) + legacy::m(); }\n"
}

/// [`stay_image`] over `a.cpp` with [`USING_DEP`] as `dep/d.h` on both sides.
fn dep_stay_image(
    name: &str,
    pre: &str,
    post: &str,
    stays: &[&str],
) -> (case_scratch::Scratch, Outcome, String) {
    dep_stay_image_kept(name, pre, post, stays, &[])
}

/// [`dep_stay_image`] with the planner's stayer keys for `stays`
/// ([`cases::planner_kept`]): a right image keeps a staying using-declaration's shadows
/// too (`spec/migrate.md` Contract E1: they share its disposition), which the planner's
/// `kept` holds and a `stay` target's binding does not (a shadow has no designator).
fn dep_stay_image_planned(
    name: &str,
    pre: &str,
    post: &str,
    stays: &[&str],
) -> (cases::Fixture, case_scratch::Scratch, Outcome, String) {
    let policy: String = stays.iter().flat_map(|t| ["stay ", *t, "\n"]).collect();
    let files = [("dep/d.h", USING_DEP), ("a.cpp", pre)];
    let (fixture, kept) =
        cases::planner_kept(&name.replace('-', "_"), &files, &[("a.cpp", &[])], &policy);
    let (scratch, outcome, declared) = dep_stay_image_kept(name, pre, post, stays, &kept);
    (fixture, scratch, outcome, declared)
}

fn dep_stay_image_kept(
    name: &str,
    pre: &str,
    post: &str,
    stays: &[&str],
    kept: &[slip_model::Digest],
) -> (case_scratch::Scratch, Outcome, String) {
    let dep = ("dep/d.h", USING_DEP);
    let root = trees(name, &[dep, ("a.cpp", pre)], &[dep, ("a.cpp", post)]);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let img = Image { kept_keys: kept, ..image(&p, &q, stays) };
    let o = verify_cli::try_verify(&verify_cli::slip_bin(), &work, &img)
        .unwrap_or_else(|e| Outcome::Failed(format!("the run failed: {e}")));
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap_or_default();
    (root, o, declared)
}

/// Ruling on P-b's stop, R2 (bug class: a policy target bound by matching printed names
/// instead of by the structured designator): every shape of a namespace-scope
/// using-declaration a name target designates, each image checked with clang 19 against a
/// dependency that still names `legacy` (`.build/impl-224-pb/r2`). Each wrong image moves
/// the using-declaration to `acme`; clang 19: the dependency no longer compiles ("no
/// member named ... in namespace 'legacy'"), and verify rejects it.
#[test]
fn policy_stay_name_target_binds_using_declarations() {
    let wrong = |name: &str, pre: &str, post: &str, stays: &[&str], gone: &str, n: usize| {
        let (_scratch, o, declared) = dep_stay_image(name, pre, post, stays);
        let r = rejected(o);
        assert!(moved(&r, gone), "{name}: {}\n{declared}", r.text);
        assert!(!r.lines.iter().any(|l| l.starts_with("unbound")), "{name}: {}", r.text);
        assert_eq!(stayers(&declared), n, "{name}: {declared}");
    };
    // A using-declaration only (no `g` of `legacy`'s own): `stay legacy::g` binds it.
    // clang 19: pre exit 1; post "no member named 'g' in namespace 'legacy'".
    let pre = "#include \"dep/d.h\"\nnamespace legacy { using dep::g; int m() { return 2; } }\n\
               int u() { return legacy::g(1.5) + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace acme { using dep::g; int m() { return 2; } }\n\
                int u() { return acme::g(1.5) + acme::m(); }\n";
    wrong("pb-ud-only", pre, post, &["legacy::g"], "acme::g", 1);
    // A type's: clang 19: pre exit 3; post "no type named 'T' in namespace 'legacy'".
    let pre = "#include \"dep/d.h\"\nnamespace legacy { using dep::T; int m() { return 2; } }\n\
               int u() { legacy::T t; return t.v + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace acme { using dep::T; int m() { return 2; } }\n\
                int u() { acme::T t; return t.v + acme::m(); }\n";
    wrong("pb-ud-type", pre, post, &["legacy::T"], "acme::T", 1);
    // `using dep::f, dep::g;`: Kiln records one using-declaration per declarator, each its
    // own unit with its own designator. `stay legacy::f` binds `f`'s (clang 19: post "no
    // member named 'f'"); `stay legacy::g` binds the second declarator's (clang 19: an
    // image that keeps `f` and moves `g`: post "no member named 'g'"). Keeping `f` keeps
    // `g`, the other declarator of its declaration (the render refuses to split it, and the
    // next round pins `g`: the planner's converged `kept` holds both): under
    // `stay legacy::f` and the planner's keys the image that splits them is rejected, and
    // the one that keeps the declaration whole verified (clang 19: exit 1 and 1).
    let pre = "#include \"dep/d.h\"\nnamespace legacy { using dep::f, dep::g; int m() { return 2; } }\n\
               int u() { return legacy::f(1.5) + legacy::g(1.5) + legacy::m(); }\n";
    let both = "#include \"dep/d.h\"\nnamespace acme { using dep::f, dep::g; int m() { return 2; } }\n\
                int u() { return acme::f(1.5) + acme::g(1.5) + acme::m(); }\n";
    wrong("pb-ud-two-f", pre, both, &["legacy::f"], "acme::f", 1);
    let keep_f = "#include \"dep/d.h\"\nnamespace legacy { using dep::f; }\n\
                  namespace acme { using dep::g; int m() { return 2; } }\n\
                  int u() { return legacy::f(1.5) + acme::g(1.5) + acme::m(); }\n";
    wrong("pb-ud-two-g", pre, keep_f, &["legacy::g"], "acme::g", 1);
    let (_planner, _scratch, o, declared) =
        dep_stay_image_planned("pb-ud-two-split", pre, keep_f, &["legacy::f"]);
    let r = rejected(o);
    assert!(moved(&r, "acme::g"), "{}\n{declared}", r.text);
    // WP-252 H-F (carried over-stay under `Wired`): `f`'s refused span leaves a stayer no
    // run covers, so the root refuses `stay_not_honoured` and the planner keeps it whole,
    // `m` with it (was: `m` moved, the declaration kept whole in its own wrap). The
    // image that keeps the root whole is verified.
    let whole = pre;
    let (_planner, _scratch, o, declared) =
        dep_stay_image_planned("pb-ud-two-ok", pre, whole, &["legacy::f"]);
    assert_eq!(o, Outcome::Verified, "{declared}");
    // In an inline namespace, named with and without its segment. clang 19: pre exit 2;
    // post "no member named 'v1' in namespace 'legacy'".
    let pre = "#include \"dep/d.h\"\nnamespace legacy { inline namespace v1 { using dep::g; } int m() { return 2; } }\n\
               int u() { return legacy::g(1.5) + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace acme { inline namespace v1 { using dep::g; } int m() { return 2; } }\n\
                int u() { return acme::g(1.5) + acme::m(); }\n";
    for t in ["legacy::g", "legacy::v1::g"] {
        wrong(&format!("pb-ud-inline-{}", t.len()), pre, post, &[t], "acme::g", 1);
    }
    // An operator's. clang 19: pre exit 7; post "no member named 'operator<<' in
    // namespace 'legacy'".
    let pre = "#include \"dep/d.h\"\nnamespace legacy { using dep::operator<<; int m() { return 2; } }\n\
               int u() { return legacy::operator<<(dep::O{}, 1) + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace acme { using dep::operator<<; int m() { return 2; } }\n\
                int u() { return acme::operator<<(dep::O{}, 1) + acme::m(); }\n";
    wrong("pb-ud-op", pre, post, &["legacy::operator<<"], "acme::operator<<", 1);
    // A label target naming the using-declaration: still bound (labels are unchanged),
    // one of the units `legacy::g` binds.
    let post = "#include \"dep/d.h\"\n\
                namespace legacy { int g(int) { return 0; } }\n\
                namespace acme { using dep::g; int m() { return 2; } }\n\
                int u() { return legacy::g(1) + acme::g(1.5) + acme::m(); }\n";
    let (_scratch, o, by_label) =
        dep_stay_image("pb-ud-label", pre_m1(), post, &["legacy::<using dep::g>"]);
    let r = rejected(o);
    assert!(moved(&r, "acme::g"), "{}\n{by_label}", r.text);
    assert_eq!(stayers(&by_label), 1, "{by_label}");
    let (_scratch, _, by_name) = dep_stay_image("pb-ud-label-n", pre_m1(), post, &["legacy::g"]);
    let line = by_label.lines().find(|l| l.starts_with("stayer @")).unwrap();
    assert!(by_name.lines().any(|l| l == line), "{by_label}\n{by_name}");
}

/// Ruling on P-b's stop, R1/R2 item 7: `using enum` introduces no designator, so `stay
/// legacy::Red`, where `Red` comes into `legacy` only through `using enum dep::E;`, binds
/// nothing and fails closed (`unbound no_unit`; the fold: `PolicyNamesNothing`). clang 19:
/// the image that moves the `using enum` breaks a dependency's `legacy::Red` (pre exit 5;
/// post "no member named 'Red' in namespace 'legacy'").
#[test]
fn policy_stay_using_enum_names_nothing() {
    let pre = "#include \"dep/d.h\"\nnamespace legacy { using enum dep::E; int m() { return 2; } }\n\
               int u() { return int(legacy::Red) + legacy::m(); }\n";
    let post = "#include \"dep/d.h\"\nnamespace acme { using enum dep::E; int m() { return 2; } }\n\
                int u() { return int(acme::Red) + acme::m(); }\n";
    let (_scratch, o, declared) = dep_stay_image("pb-using-enum", pre, post, &["legacy::Red"]);
    let r = rejected(o);
    assert!(r.lines.contains(&"unbound no_unit legacy::Red".to_owned()), "{}\n{declared}", r.text);
    assert_eq!(stayers(&declared), 0, "{declared}");
}

/// Re-check d Q1 o3 through the policy path: `stay legacy::C::g`, a static member; the
/// image drops `g` from `C` and adds `acme::g`. clang 19: a dependency's
/// `legacy::C::g()` no longer compiles ("no member named 'g'"). Verify reports the
/// removal. P-b (design 224r §1.2, §5): a class member has no designator and its display
/// name `legacy::C::g()` is not the target, so the target binds nothing and is `unbound
/// no_unit` too (the label stand-in, ledger row 83, until KQ2).
#[test]
fn policy_stay_owned_member_removed_is_rejected() {
    let pre = "namespace legacy { struct C { static int g() { return 1; } }; int m() { return 2; } }\n\
               int u() { return legacy::C::g() + legacy::m(); }\n";
    let post = "namespace legacy { struct C { }; }\n\
                namespace acme { int g() { return 1; } int m() { return 2; } }\n\
                int u() { return acme::g() + acme::m(); }\n";
    let (_scratch, o, declared) = stay_image("fr4-o3-policy", pre, post, &["legacy::C::g"]);
    let r = rejected(o);
    assert!(r.lines.contains(&"unbound no_unit legacy::C::g".to_owned()), "{}\n{declared}", r.text);
    assert!(
        r.lines.iter().any(|l| l.starts_with("finding removed") && l.contains("legacy::C::g")),
        "{}\n{declared}",
        r.text
    );
}

/// A unit of `slip units --fields` for [`stayer_lines_are_verbatim`]: unit id and key
/// `[k; 32]`.
fn unit(k: u8, kind: &str, designator: &str, name: &str) -> verify_cli::Unit {
    let key = slip_model::Digest([k; 32]).to_string();
    verify_cli::Unit {
        id: key.clone(),
        key,
        kind: kind.to_owned(),
        flags: "-".to_owned(),
        designator: designator.to_owned(),
        file: "-".to_owned(),
        name: name.to_owned(),
    }
}

/// WP-220 fix round 4 (re-check d V1; design 220r2 §2), the bug class "a stayer for
/// which some writer decides no line is needed": the harness writes one `stayer @<key>`
/// line per planner key, in order and verbatim, whatever the key's unit is (fit, owned,
/// C language linkage, or no unit at all); it decides nothing (`slip declare` covers
/// each key, verify proves it or rejects). Replaces fix round 3's `kept_lines_owner_ruling`,
/// whose C-linkage arm wrote nothing. P-b (design 224r §5): a policy target's lines are
/// the unit ids of its binding, after the planner's and never twice.
#[test]
fn stayer_lines_are_verbatim() {
    use verify_cli::Binding;
    let d = |k: u8| slip_model::Digest([k; 32]);
    let hex = |k: u8| d(k).to_string();
    // A fit key, an owned key, a C-linkage key and a key no unit has: four lines.
    let (lines, unbound) = verify_cli::stayer_lines(&[d(0x22), d(0x33), d(0x44), d(0x99)], &[]);
    let lines: Vec<String> = lines.into_iter().map(|(l, _)| l).collect();
    let want: Vec<String> =
        [0x22, 0x33, 0x44, 0x99].iter().map(|&k| format!("stayer @{}", hex(k))).collect();
    assert_eq!(lines, want);
    assert!(unbound.is_empty(), "{unbound:?}");
    // The policy path: a target's unit ids, each a `stayer @<id>` line, after the
    // planner's and never twice; a label binding is written as a name binding is.
    let stays = [
        ("legacy::w", Binding::Label(vec![hex(0x44)])),
        ("legacy::T", Binding::Name(vec![hex(0x22), hex(0x33)])),
    ];
    let (lines, unbound) = verify_cli::stayer_lines(&[d(0x22)], &stays);
    let lines: Vec<String> = lines.into_iter().map(|(l, _)| l).collect();
    assert_eq!(
        lines,
        [
            format!("stayer @{}", hex(0x22)),
            format!("stayer @{}", hex(0x44)),
            format!("stayer @{}", hex(0x33))
        ]
    );
    assert!(unbound.is_empty(), "{unbound:?}");
    // A target that binds nothing is `unbound no_unit`, once.
    let stays = [("legacy::x", Binding::Unbound), ("legacy::x", Binding::Unbound)];
    let (lines, unbound) = verify_cli::stayer_lines(&[], &stays);
    assert!(lines.is_empty(), "{lines:?}");
    assert_eq!(unbound, ["unbound no_unit legacy::x"]);
    // P-b FR1: a unit-id target `@<hex>` is its own line, for `slip declare`'s resolver
    // (the fold's), unless a planner line's id starts with the hex (found by
    // `pb_review_e2e_tu_local_ids_share_header_text`: the harness bound `@<hex>` as a
    // name, and verify rejected a converged image as `unbound no_unit`).
    let short = hex(0x22)[..16].to_owned();
    let stays = [
        ("@5555", Binding::Id("5555".to_owned())),
        ("@<0x22>", Binding::Id(short)),
        ("@5555", Binding::Id("5555".to_owned())),
    ];
    let (lines, unbound) = verify_cli::stayer_lines(&[d(0x22)], &stays);
    let lines: Vec<String> = lines.into_iter().map(|(l, _)| l).collect();
    assert_eq!(lines, [format!("stayer @{}", hex(0x22)), "stayer @5555".to_owned()]);
    assert!(unbound.is_empty(), "{unbound:?}");
}

/// P-b (design 224r §5, ledger row 83; mutant "the harness binds by the display name
/// before `(`"): a target binds by `slip units --name` (the fold's designator index)
/// when that lists a unit, else by a display name byte-equal to the whole target, else
/// nothing. A display name that only starts with the target, or equals it before its
/// parameter list, binds nothing; a unit with no unit id binds nothing.
#[test]
fn harness_binds_by_name_then_whole_label() {
    use verify_cli::{Binding, bind};
    let hex = |k: u8| slip_model::Digest([k; 32]).to_string();
    let all = [
        unit(0x11, "function", "legacy::f", "legacy::f(int)"),
        unit(0x12, "function_template", "legacy::f", "template <class> int legacy::f(T *)"),
        unit(0x13, "function", "-", "legacy::S::operator int()"),
        unit(0x14, "function", "-", "legacy::g(int)"),
    ];
    // `--name legacy::f` listed two units: they are the binding.
    assert_eq!(bind("legacy::f", &all[..2], &all), Binding::Name(vec![hex(0x11), hex(0x12)]));
    // No name hit: the whole display name, byte for byte.
    assert_eq!(bind("legacy::S::operator int()", &[], &all), Binding::Label(vec![hex(0x13)]));
    assert_eq!(bind("legacy::g(int)", &[], &all), Binding::Label(vec![hex(0x14)]));
    // `legacy::g` is `legacy::g(int)` before `(`: no binding (that was the mutant).
    assert_eq!(bind("legacy::g", &[], &all), Binding::Unbound);
    assert_eq!(bind("legacy::g(", &[], &all), Binding::Unbound);
    // A unit with no unit id (`-`) binds nothing.
    let mut none = unit(0x15, "variable", "-", "legacy::h");
    none.id = "-".to_owned();
    assert_eq!(bind("legacy::h", &[], &[none]), Binding::Unbound);
}

/// P-b (design 224r §5, "one source"; mutants "`--name` skips function templates" and
/// "`--name` reads the post-image"): `slip units --name <t>` over the pre-image lists
/// exactly the unit ids the fold binds `stay <t>` to, for every shape of the bug class
/// "a policy target bound by matching printed names": an overload set with a function
/// template (and its implicit specialisation, a derived unit neither lists), an inline
/// namespace's member, a block-scope
/// `extern`, a hidden friend, an unnamed class named by a typedef, and TU-local units in
/// two files (a `static` variable, a function of an unnamed namespace), a
/// using-declaration (ruling on P-b's stop: `using_decl`). The post-image
/// given to `slip units` has none of them: a `--name` that read it would list nothing.
#[test]
fn units_name_lists_what_the_fold_binds() {
    let h = "namespace dep2 { inline int ud(double) { return 1; } }\n\
             namespace legacy {\n\
             int f(int);\n\
             using dep2::ud;\n\
             template <class T> int f(T *) { return 1; }\n\
             inline namespace v1 { struct In { int v; }; }\n\
             inline int h() { extern int aa; return aa; }\n\
             struct S { friend int hf(S) { return 0; } };\n\
             typedef struct { int x; } TD;\n\
             int m();\n\
             }\n";
    let a = "#include \"h.h\"\n\
             namespace legacy { int f(int) { return 0; } int aa = 1; int m() { return 2; }\n\
             static int counter = 3; namespace { int loc() { return 4; } } }\n\
             int ua() { int i = 0; legacy::TD t{5}; legacy::In n{6};\n\
             return legacy::f(1) + legacy::f(&i) + legacy::h() + hf(legacy::S{}) + t.x + n.v\n\
             + legacy::m() + legacy::counter + legacy::loc() + legacy::ud(1.5); }\n";
    let b = "#include \"h.h\"\n\
             namespace legacy { static int counter = 7; namespace { int loc() { return 8; } } }\n\
             int ub() { return legacy::f(2) + legacy::counter + legacy::loc(); }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: [(&str, &[&str]); 2] = [("a.cpp", &[]), ("b.cpp", &[])];
    let targets = [
        "legacy::f",
        "legacy::In",
        "legacy::aa",
        "legacy::hf",
        "legacy::TD",
        "legacy::counter",
        "legacy::(anonymous namespace)::loc",
        "legacy::ud",
    ];
    let (_pre, (_post, fold)) =
        assert_units_name_parity("pb_units_name_fold", &files, &obs, &targets);
    // The set binds more than one unit where the shape has more than one.
    let count = |t: &str| fold.iter().find(|(f, _)| f == t).map_or(0, |(_, u)| u.len());
    assert_eq!(count("legacy::f"), 2, "f(int) and the template: {fold:?}");
    assert_eq!(count("legacy::counter"), 2, "{fold:?}");
    assert_eq!(count("legacy::(anonymous namespace)::loc"), 2, "{fold:?}");
    assert_eq!(count("legacy::ud"), 1, "the using-declaration: {fold:?}");

    // Review of P-b, findings 1-3 (bug class: a target bound by something other than
    // the one structured unit-id source; `slip_digest::query::unit_id_of`): TU-local
    // units whose declarations span files, each with the unit id of its first
    // declaration's file in its TU, from the one function both sides call:
    // - `sf` and `an` (the review's `zz_review224pb_h_parity_tu_local_header`): declared
    //   in the header, defined in a.cpp and b.cpp: one unit id, the header's (its text is
    //   shared); it was three in `slip units` (header, a.cpp, b.cpp);
    // - `using dep2::ud;` in an unnamed namespace (no linkage of its own, TU-local by
    //   the unnamed namespace: mutant X3, `Record::tu_local` by linkage only, gives
    //   `slip units` its `KeyId`);
    // - `sp`, declared in a.cpp BEFORE the header that redeclares it: a.cpp's id is
    //   a.cpp's, b.cpp's the header's (two ids sharing header text);
    // - `si`, a `static inline` defined only in the header: one id;
    // - `mk`, a TU-local unit a macro writes: the file of each expansion (a.cpp, b.cpp);
    // - part units (F3): `tdf<int>`'s instantiated default argument and `op`'s operand
    //   unit (`decltype` in a parameter type), each a derived unit with no designator, are
    //   listed by no `--name`: `tdf` binds its template, `op` and `dfl` their one unit.
    let h = "#pragma once\n\
             #define MK(n) static int n() { return 1; }\n\
             namespace dep2 { inline int ud(double) { return 1; } }\n\
             namespace legacy {\n\
             static int sf();\n\
             namespace { int an(); using dep2::ud; }\n\
             static int sp();\n\
             static inline int si() { return 9; }\n\
             int dfl(int = 1);\n\
             template <class T> int tdf(T, int d = sizeof(T)) { return d; }\n\
             inline int m() { return 2; }\n\
             inline int op(decltype(m()) x) { return x; }\n\
             }\n";
    let a = "namespace legacy { static int sp(); }\n\
             #include \"h.h\"\n\
             namespace legacy { static int sf() { return 3; } namespace { int an() { return 4; } }\n\
             static int sp() { return 5; } MK(mk) int dfl(int v) { return v; } }\n\
             int ua() { return legacy::sf() + legacy::an() + legacy::ud(1.5) + legacy::sp()\n\
             + legacy::si() + legacy::mk() + legacy::dfl() + legacy::op(1) + legacy::tdf(1); }\n";
    let b = "#include \"h.h\"\n\
             namespace legacy { static int sf() { return 6; } namespace { int an() { return 7; } }\n\
             static int sp() { return 8; } MK(mk) }\n\
             int ub() { return legacy::sf() + legacy::an() + legacy::ud(1.5) + legacy::sp()\n\
             + legacy::si() + legacy::mk(); }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let targets = [
        "legacy::sf",
        "legacy::(anonymous namespace)::an",
        "legacy::(anonymous namespace)::ud",
        "legacy::sp",
        "legacy::si",
        "legacy::mk",
        "legacy::dfl",
        "legacy::op",
        "legacy::tdf",
    ];
    let (_pre, (_post, fold)) =
        assert_units_name_parity("pb_units_name_tu_local_hdr", &files, &obs, &targets);
    let count = |t: &str| fold.iter().find(|(f, _)| f == t).map_or(0, |(_, u)| u.len());
    for (t, n) in [
        ("legacy::sf", 1),
        ("legacy::(anonymous namespace)::an", 1),
        ("legacy::(anonymous namespace)::ud", 1),
        ("legacy::sp", 2),
        ("legacy::si", 1),
        ("legacy::mk", 2),
        ("legacy::dfl", 1),
        ("legacy::op", 1),
        ("legacy::tdf", 1),
    ] {
        assert_eq!(count(t), n, "{t}: {fold:?}");
    }
}

/// PR #83 (WP-233) re-check b, MF-1 (bug class: a target bound by something other than
/// the one structured unit-id source; a parity test that never reads the second source):
/// `slip units --name legacy::f` (the records) lists exactly the unit ids the fold binds
/// `stay legacy::f` to, for an explicit function template specialisation:
/// - TU-local, `legacy::f<X>` with `X` in an unnamed namespace, in a.cpp and in b.cpp:
///   the template and TWO `f<X>` ids, a.cpp's and b.cpp's (Kiln WP-3996, #1072
///   `0225e8e62`, ledger row 74: `ast.first` of the specialisation is its own written
///   declaration; it was 2, both hashed under h.h, before WP-241);
/// - public, `legacy::f<Y>` in a.cpp: the template and `f<Y>`'s `KeyId`.
///
/// Mutant M1 (`slip_digest` `records.rs` `designation`: a TU-local record with
/// `spec_info` gets the local unit key of another file) fails the TU-local case.
#[test]
fn units_name_parity_explicit_fn_spec() {
    let h = "namespace legacy { template <class T> int f(T) { return 0; } inline int m() { return 2; } }\n";
    let count = |fold: &[(String, Vec<slip_model::Digest>)]| {
        fold.iter().find(|(f, _)| f == "legacy::f").map_or(0, |(_, u)| u.len())
    };
    let a = "#include \"h.h\"\nnamespace { struct X {}; }\n\
             template <> int legacy::f<X>(X) { return 10; }\n\
             int ca() { return legacy::f(X{}) + legacy::m(); }\n";
    let b = "#include \"h.h\"\nnamespace { struct X {}; }\n\
             template <> int legacy::f<X>(X) { return 2; }\n\
             int cb() { return legacy::f(X{}); }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: [(&str, &[&str]); 2] = [("a.cpp", &[]), ("b.cpp", &[])];
    let (_pre, (_post, fold)) =
        assert_units_name_parity("wp233_units_tu_local_fn_spec", &files, &obs, &["legacy::f"]);
    assert_eq!(count(&fold), 3, "the template and a.cpp's and b.cpp's f<X> (WP-3996): {fold:?}");

    let a = "#include \"h.h\"\nstruct Y {};\n\
             template <> int legacy::f<Y>(Y) { return 10; }\n\
             int ca() { return legacy::f(Y{}) + legacy::m(); }\n";
    let files = [("h.h", h), ("a.cpp", a)];
    let obs: [(&str, &[&str]); 1] = [("a.cpp", &[])];
    let (_pre, (_post, fold)) =
        assert_units_name_parity("wp233_units_public_fn_spec", &files, &obs, &["legacy::f"]);
    assert_eq!(count(&fold), 2, "the template and f<Y>: {fold:?}");
}

type FoldBindings = Vec<(String, Vec<slip_model::Digest>)>;

/// Asserts that `slip units --name <t>` over the pre-image of `files` lists exactly the
/// unit ids the fold binds `stay <t>` to, for each of `targets` (design 224r §5, "one
/// source"), and gives the fold's bindings. The post-image given to `slip units` has
/// none of them: a `--name` that read it would list nothing.
fn assert_units_name_parity(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    targets: &[&str],
) -> (cases::Fixture, (case_scratch::Scratch, FoldBindings)) {
    let policy: String = targets.iter().flat_map(|t| ["stay ", *t, "\n"]).collect();
    cases::with_planner_bindings(tag, files, obs, &policy, |root, fold| {
        let base = case_scratch::Scratch::from_root(
            common::work_root,
            &format!("verify-hook-{}", tag.replace('_', "-")),
        )
        .unwrap();
        // The post-image: a tree with none of the target's units.
        let post = base.join("post");
        std::fs::create_dir_all(&post).unwrap();
        std::fs::write(post.join("h.h"), "namespace acme {}\n").unwrap();
        for (f, _) in obs {
            std::fs::write(post.join(f), "#include \"h.h\"\nint z() { return 0; }\n").unwrap();
        }
        let img = Image {
            pre: root,
            post: &post,
            observers: obs,
            declared: "",
            kept_keys: &[],
            stays: targets,
            std: "c++20",
        };
        let got = verify_cli::stay_bindings(&base.join("work"), &img).unwrap();
        assert_eq!(got.len(), targets.len(), "{got:?}");
        assert_eq!(fold.len(), targets.len(), "{fold:?}");
        for (t, binding) in &got {
            let units = fold.iter().find(|(f, _)| f == t).map(|(_, u)| u);
            let mut want: Vec<String> =
                units.into_iter().flatten().map(ToString::to_string).collect();
            want.sort();
            let got = match binding {
                verify_cli::Binding::Name(ids) => {
                    let mut ids = ids.clone();
                    ids.sort();
                    ids
                }
                other => panic!("{t}: {other:?}, the fold binds {want:?}"),
            };
            assert_eq!(got, want, "{t}");
        }
        (base, fold.to_vec())
    })
}

/// WP-220 fix round 4, check 2 of design 220r2 §2: a planner key that has neither a
/// `stayer` line in `slip declare`'s output nor an `unbound no_unit @<key16>` line is a
/// harness failure (`Outcome::Failed`), never a verdict. The check reads `slip declare`'s
/// standard output (`spec/exec.md` §8.8), so it holds whatever writer dropped the key.
#[test]
fn a_planner_key_without_a_line_fails() {
    let d = |k: u8| slip_model::Digest([k; 32]);
    let h16 = |k: u8| d(k).to_string()[..16].to_owned();
    let out = format!(
        "relocate legacy => :: acme\nstayer {} [class] legacy::A pre => {} own\n",
        h16(0x22),
        h16(0x22)
    );
    verify_cli::planner_keys_lined(&[d(0x22)], &[], &out, &[]).unwrap();
    // A key with no line: `Err`, naming it.
    let e = verify_cli::planner_keys_lined(&[d(0x22), d(0x33)], &[], &out, &[]).unwrap_err();
    assert_eq!(e, format!("a planner key has no line: {}", h16(0x33)));
    // A key `slip declare` found no unit for, recorded `unbound no_unit @<key16>`: lined.
    let un = [format!("unbound no_unit @{}", h16(0x33))];
    verify_cli::planner_keys_lined(&[d(0x22), d(0x33)], &[], &out, &un).unwrap();
    // A key that is only another line's cover is not lined: covers are not lines.
    let out =
        format!("stayer {} [function] legacy::A::g() pre => {} owner\n", h16(0x44), h16(0x22));
    assert!(verify_cli::planner_keys_lined(&[d(0x22), d(0x44)], &[], &out, &[]).is_err());
    // An `unbound` line of another reason does not line it.
    let un = [format!("unbound uncheckable @{}", h16(0x33))];
    assert!(verify_cli::planner_keys_lined(&[d(0x33)], &[], "", &un).is_err());
    // P-b (design 224r §2): a TU-local unit's unit id (0x55) is lined by its record's
    // `KeyId` (0x66), which `slip declare` prints, through the `--fields` listing's two
    // id fields; a listing that pairs the id with another key does not line it.
    let out = format!("stayer {} [variable] legacy::c pre => {} own\n", h16(0x66), h16(0x66));
    assert!(verify_cli::planner_keys_lined(&[d(0x55)], &[], &out, &[]).is_err());
    let mut local = unit(0x55, "variable", "legacy::c", "legacy::c");
    local.key = d(0x66).to_string();
    verify_cli::planner_keys_lined(&[d(0x55)], std::slice::from_ref(&local), &out, &[]).unwrap();
    local.key = d(0x77).to_string();
    assert!(verify_cli::planner_keys_lined(&[d(0x55)], &[local], &out, &[]).is_err());
}

/// The source of re-check d's V1 c1: `legacy::f(int)` and `extern "C" int f(double)`,
/// both used through `legacy::`.
const C1_PRE: &str = "namespace legacy {\nint f(int) { return 0; }\nextern \"C\" int f(double) { return 1; }\n\
                      int m() { return 2; }\n}\n\
                      int u() { return legacy::f(1) + legacy::f(1.5) + legacy::m(); }\n";

/// WP-220 fix round 4, re-check d V1 c1 (the bug class "a stayer for which some writer
/// decides no line is needed"): the planner keeps `legacy::f(int)` and the C-linkage
/// `f(double)` (policy `stay legacy::f`); a hand-made image moves the C-linkage overload
/// into `acme`. clang 19: a dependency's `legacy::f(1.5)` returns 1 before and 0 after
/// (`probes/clang.txt` of re-check d), nothing diagnosed. Fix round 3 wrote no line for
/// the C-linkage key and verify accepted it. Now the harness writes `stayer @<key>` for
/// it, `slip declare` covers it with itself and verify finds it `unfit`: rejected, with
/// the planner's own keys (no policy line is given to the hook).
#[test]
fn planner_c_linkage_stayer_is_rejected() {
    let (_fixture, kept) = cases::planner_kept(
        "fr4_c1_planner",
        &[("a.cpp", C1_PRE)],
        &[("a.cpp", &[])],
        "stay legacy::f\n",
    );
    assert_eq!(kept.len(), 2, "the planner keeps both overloads: {kept:?}");
    let post = "namespace legacy {\nint f(int) { return 0; }\n}\n\
                namespace acme {\nextern \"C\" int f(double) { return 1; }\nint m() { return 2; }\n}\n\
                int u() { return legacy::f(1) + acme::f(1.5) + acme::m(); }\n";
    let root = tree("fr4-c1", C1_PRE, post);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let img = Image { kept_keys: &kept, ..image(&p, &q, &[]) };
    let r = rejected(verify_cli::verify_image(&work, &img));
    let declared = std::fs::read_to_string(work.join("declared.txt")).unwrap();
    assert_eq!(declared.lines().filter(|l| l.starts_with("stayer @")).count(), 2, "{declared}");
    let unfit: Vec<&String> = r.lines.iter().filter(|l| l.starts_with("kept unfit ")).collect();
    assert_eq!(unfit.len(), 1, "{}\n{declared}", r.text);
    let key = &unfit[0]["kept unfit ".len()..][..16];
    assert_eq!(
        r.lines,
        [
            format!("kept unfit {key} acme::f(double)"),
            format!("kept unheld {key} acme::f(double)"),
            "observers verified=1".to_owned(),
            "verdict not_verified".to_owned(),
        ],
        "{}",
        r.text
    );
    // The right image (both stay, `m` moves) is rejected the same way: a known
    // over-rejection until the C-linkage package (design 220r2 §1, O1), never accepted.
    let right = "namespace legacy {\nint f(int) { return 0; }\nextern \"C\" int f(double) { return 1; }\n}\n\
                 namespace acme {\nint m() { return 2; }\n}\n\
                 int u() { return legacy::f(1) + legacy::f(1.5) + acme::m(); }\n";
    let root2 = tree("fr4-c1-right", C1_PRE, right);
    let (p2, q2, work2) = (root2.join("pre"), root2.join("post"), root2.join("work"));
    let img = Image { kept_keys: &kept, ..image(&p2, &q2, &[]) };
    let r2 = rejected(verify_cli::verify_image(&work2, &img));
    assert_eq!(
        r2.lines,
        [
            format!("kept unfit {key} legacy::f(double)"),
            format!("kept unheld {key} legacy::f(double)"),
            "observers verified=1".to_owned(),
            "verdict not_verified".to_owned(),
        ],
        "{}",
        r2.text
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&root2);
}

/// WP-220 re-check c N2 (fix round 3), the property design 220r §6 (H1) states, tested
/// rather than grepped: the hook runs Cargo's `slip` and nothing it finds on `PATH` or in
/// `$SLIP_BIN`. This test runs its own binary again on `hook_sees_a_mismatch` with a
/// `slip` that records being run first on `PATH` and named by `SLIP_BIN`: the case
/// passes, and the decoy never ran.
#[test]
fn slip_is_never_taken_from_path() {
    let root = case_scratch::Scratch::from_root(common::work_root, "verify-hook-decoy").unwrap();
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let (decoy, marker) = (root.join("slip"), root.join("ran"));
    executable::write_executable(
        &decoy,
        format!("#!/bin/sh\ntouch '{}'\nexit 0\n", marker.display()),
    )
    .unwrap();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs = vec![root.to_path_buf()];
    dirs.extend(std::env::split_paths(&path));
    let out = proc::program(std::env::current_exe().unwrap())
        .args(["--exact", "hook_sees_a_mismatch", "--test-threads", "1"])
        .env("PATH", std::env::join_paths(dirs).unwrap())
        .env("SLIP_BIN", &decoy)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}{}", String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("1 passed"), "the case did not run: {text}");
    assert!(!marker.exists(), "the hook ran the `slip` it found on PATH or in SLIP_BIN");
    let _ = std::fs::remove_dir_all(&root);
}

fn wp232_verify_with_kept(
    name: &str,
    pre: &str,
    post: &str,
    kept: &dyn Fn(&Path) -> Vec<slip_model::Digest>,
    stays: &[&str],
) -> (case_scratch::Scratch, Outcome) {
    let root = tree(name, pre, post);
    let (p, q, work) = (root.join("pre"), root.join("post"), root.join("work"));
    let kept = kept(&p);
    let img = Image { kept_keys: &kept, ..image(&p, &q, stays) };
    let o = verify_cli::try_verify(&verify_cli::slip_bin(), &work, &img)
        .unwrap_or_else(Outcome::Failed);
    (root, o)
}

/// WP-232 FR1 (port of review-232 probe `zz232_anon_union_wrong_images`): hand-made
/// right and wrong images of a staying anonymous union verified under the planner's
/// own kept export (`cases::planner_kept_for`: the union's object is TU-local, so its
/// unit id is of the image's own `a.cpp`). Right verifies; moving the union, changing
/// its field type, naming the union object, or adding an extra anonymous union are all
/// rejected.
#[test]
fn wp232_anon_union_wrong_images() {
    const PRE: &str = "namespace legacy { static union { int au; float af; }; inline int mv() { return 7; } }\n\
                       int u() { return legacy::au + legacy::mv(); }\n";
    let kept = cases::planner_kept_for(
        "wp232_au",
        &[("a.cpp", PRE)],
        &[("a.cpp", &[])],
        "stay legacy::au\n",
    );
    let right = "namespace legacy { static union { int au; float af; }; }\n\
                 namespace acme { inline int mv() { return 7; } }\n\
                 int u() { return legacy::au + acme::mv(); }\n";
    let wrong_moved = "namespace acme { static union { int au; float af; }; inline int mv() { return 7; } }\n\
                       int u() { return acme::au + acme::mv(); }\n";
    let wrong_type = "namespace legacy { static union { int au; double af; }; }\n\
                      namespace acme { inline int mv() { return 7; } }\n\
                      int u() { return legacy::au + acme::mv(); }\n";
    let wrong_named = "namespace legacy { static union { int au; float af; } obj; }\n\
                       namespace acme { inline int mv() { return 7; } }\n\
                       int u() { return legacy::obj.au + acme::mv(); }\n";
    let wrong_extra = "namespace legacy { static union { int au; float af; }; static union { int au2; float af2; }; }\n\
                       namespace acme { inline int mv() { return 7; } }\n\
                       int u() { return legacy::au + acme::mv(); }\n";
    let (_scratch, outcome) =
        wp232_verify_with_kept("wp232-au-right", PRE, right, &kept, &["legacy::au"]);
    assert_eq!(outcome, Outcome::Verified);
    for (n, post) in [
        ("moved", wrong_moved),
        ("type", wrong_type),
        ("named", wrong_named),
        ("extra", wrong_extra),
    ] {
        let (_scratch, o) =
            wp232_verify_with_kept(&format!("wp232-au-{n}"), PRE, post, &kept, &["legacy::au"]);
        assert_ne!(o, Outcome::Verified, "wrong anonymous-union image `{n}` unexpectedly VERIFIED");
    }
}

/// WP-232 FR1 (R6 — port of review-232 probe `zz232_udir_wrong_images`, with verify
/// multiplicity pinned): hand-made right and wrong images of a staying using-directive
/// verified under the planner's own kept export (`cases::planner_kept`).
///
/// Note on multiplicity (`twice`): writing `using namespace ::ext;` twice in `legacy`
/// is accepted (`Outcome::Verified`) by `slip verify`. Content-keyed units are keyed by
/// `(kind, parent, content hash)` as a set, not a multiset, and repeating an identical
/// using-directive in the same namespace is semantically idempotent in C++.
#[test]
fn wp232_udir_wrong_images() {
    const PRE: &str = "namespace ext { struct E { int e; }; }\n\
                       namespace ext2 { struct E { int e; }; }\n\
                       namespace legacy { using namespace ::ext; struct S { E x; }; }\n\
                       namespace legacy { inline int mv() { return 1; } }\n\
                       int u() { return legacy::S{{1}}.x.e + legacy::mv(); }\n";
    let kept = cases::planner_kept_for(
        "wp232_ud",
        &[("a.cpp", PRE)],
        &[("a.cpp", &[])],
        "stay legacy::S\n",
    );
    let head = "namespace ext { struct E { int e; }; }\nnamespace ext2 { struct E { int e; }; }\n";
    let tail = "namespace acme { inline int mv() { return 1; } }\n\
                int u() { return legacy::S{{1}}.x.e + acme::mv(); }\n";
    let right =
        format!("{head}namespace legacy {{ using namespace ::ext; struct S {{ E x; }}; }}\n{tail}");
    let removed = format!("{head}namespace legacy {{ struct S {{ ::ext::E x; }}; }}\n{tail}");
    let moved = format!(
        "{head}namespace acme {{ using namespace ::ext; }}\nnamespace legacy {{ struct S {{ ::ext::E x; }}; }}\n{tail}"
    );
    let retarget = format!(
        "{head}namespace legacy {{ using namespace ::ext2; struct S {{ ::ext::E x; }}; }}\n{tail}"
    );
    let semantic = format!(
        "{head}namespace legacy {{ using namespace ::ext2; struct S {{ E x; }}; }}\n{tail}"
    );
    let dup = format!(
        "{head}namespace legacy {{ using namespace ::ext; struct S {{ E x; }}; }}\n\
         namespace acme {{ using namespace ::ext; }}\n{tail}"
    );
    // Verify multiplicity pin (WP-232 FR1 R6): repeating `using namespace ::ext;` in
    // `legacy` has the exact same content key `(UsingDirective, legacy, ::ext)` and is
    // semantically idempotent in C++, so verify's key-set comparison accepts it.
    let twice = format!(
        "{head}namespace legacy {{ using namespace ::ext; using namespace ::ext; struct S {{ E x; }}; }}\n{tail}"
    );
    let (_scratch, outcome) =
        wp232_verify_with_kept("wp232-ud-right", PRE, &right, &kept, &["legacy::S"]);
    assert_eq!(outcome, Outcome::Verified);
    let (_scratch, outcome) =
        wp232_verify_with_kept("wp232-ud-twice", PRE, &twice, &kept, &["legacy::S"]);
    assert_eq!(
        outcome,
        Outcome::Verified,
        "duplicate identical using-directive in `legacy` is pinned accepted (set-keyed, idempotent)"
    );
    for (n, post) in [
        ("removed", &removed),
        ("moved", &moved),
        ("retarget", &retarget),
        ("semantic", &semantic),
        ("dup", &dup),
    ] {
        let (_scratch, o) =
            wp232_verify_with_kept(&format!("wp232-ud-{n}"), PRE, post, &kept, &["legacy::S"]);
        assert_ne!(o, Outcome::Verified, "wrong using-directive image `{n}` unexpectedly VERIFIED");
    }
}

/// The review of P-b, landed as permanent tests (its fix round).
#[path = "pb224_review/probes.rs"]
mod pb224_review;

use common::case_scratch;
