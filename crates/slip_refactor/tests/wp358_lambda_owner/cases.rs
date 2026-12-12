//! WP-358: a name written in a lambda that a kept declaration's text holds but whose
//! closure type Kiln places at namespace scope (a default argument, a default template
//! argument, a default member initializer, a requires-clause, a noexcept-specifier).
//! The requalifier takes such a site's side from the declaration whose text holds the
//! lambda (Kiln's `Ast::closure_owner`), as it does for a lambda in a body. Every case
//! is compiled by clang.

use super::{Done, assert_kiln_refused, converge, engine, engine_text, verify_cli, verify_target};

/// The case's stay policy holds `kept`; `Buf` moves; the image compiles under clang and
/// spells `Buf` from the kept text as the moved class; `slip verify` accepts it.
fn assert_requalified(done: &Done, kept: &str) {
    assert_requalified_verify(done, kept, None);
}

/// [`assert_requalified`], where `slip verify` (verify target) instead cannot decide,
/// with exactly the signature `indeterminate`: the digest does not account for a
/// closure in an instantiated function template's default argument
/// (`unaccounted local/numbering`, as in the pitfalls case
/// r24-emitted-instantiation-lost) or in a default template argument, in the pre image
/// as in the post one. Only indeterminate findings: verify neither confirms nor refutes
/// the image, which clang accepts.
fn assert_requalified_verify(done: &Done, kept: &str, indeterminate: Option<&[&str]>) {
    assert!(done.stays(kept), "{kept} must stay\n{}", done.summary());
    assert!(!done.stays("legacy::Buf"), "Buf must move\n{}", done.summary());
    let e = engine(done);
    assert_eq!(e.pin_none, 0, "pin_none\n{}", done.summary());
    assert!(e.edited, "the plan must edit\n{}", done.summary());
    assert!(
        e.clang_ok,
        "edited image does not compile\n{}\n{}",
        done.summary(),
        engine_text(done, "t.cpp")
    );
    match indeterminate {
        Some(lines) if verify_target() => {
            let outcome = e.shared.as_ref().and_then(|s| s.outcome.as_ref());
            let Some((verify_cli::Outcome::Rejected(rejection), _)) = outcome else {
                panic!(
                    "verify must stay undecided here (take the signature out once it accepts): {outcome:?}"
                );
            };
            assert_eq!(rejection.lines, lines, "{}", rejection.text);
        }
        _ => assert_ne!(
            e.verified,
            Some(false),
            "verify rejects the edited image\n{}",
            done.summary()
        ),
    }
    let text = engine_text(done, "t.cpp");
    assert!(text.contains("acme::Buf *b"), "Buf is not requalified in the lambda:\n{text}");
}

/// Either the moved class is requalified correctly in the kept text, or the plan holds
/// or refuses: never an image clang rejects.
fn assert_sound(done: &Done) {
    let e = engine(done);
    assert_eq!(e.pin_none, 0, "pin_none\n{}", done.summary());
    if e.edited {
        assert!(
            e.clang_ok,
            "edited image does not compile\n{}\n{}",
            done.summary(),
            engine_text(done, "t.cpp")
        );
        assert_ne!(e.verified, Some(false), "verify rejects the edited image\n{}", done.summary());
    }
}

fn run(tag: &str, src: &str, policy: &str) -> Done {
    converge(tag, &[("t.cpp", src)], &[("t.cpp", &[])], policy)
}

/// The repro: a lambda in a kept function's default argument names a moving class.
/// Its closure type belongs to namespace scope ([expr.prim.lambda.closure]/2), but its
/// text is the function's: the site is requalified as one in the body is.
#[test]
fn wp358_lambda_in_default_argument_is_requalified() {
    let src = "namespace legacy {
class Buf;
inline int f(int a, int k = [](Buf *b) { return 1; }(nullptr)) { return a + k; }
class Buf { public: int v; };
int unrelated() { return 42; }
}
";
    let done = run("wp358_defarg", src, "stay legacy::f");
    // WP-405: Kiln answers no spelling in the closure it places at namespace scope
    // (`kiln_no_evidence`, a Kiln request): the round refuses and writes nothing.
    assert_kiln_refused("wp358_defarg", &done, "kiln_no_evidence");
}

/// The same shape on a function template.
#[test]
fn wp358_lambda_in_function_template_default_argument_is_requalified() {
    let src = "namespace legacy {
class Buf;
template<class T> int f(T a, int k = [](Buf *b) { return 1; }(nullptr)) { return a + k; }
class Buf { public: int v; };
int unrelated() { return f(1); }
}
";
    let done = run("wp358_defarg_tmpl", src, "stay legacy::f");
    // WP-405: Kiln answers no spelling in the closure it places at namespace scope
    // (`kiln_no_evidence`, a Kiln request): the round refuses and writes nothing.
    assert_kiln_refused("wp358_defarg_tmpl", &done, "kiln_no_evidence");
}

/// A lambda nested in the default argument's lambda: the inner closure's owner is the
/// outer lambda's call operator, whose closure's owner is the parameter.
#[test]
fn wp358_nested_lambda_in_default_argument_is_requalified() {
    let src = "namespace legacy {
class Buf;
inline int f(int a, int k = [] { return [](Buf *b) { return 1; }(nullptr); }()) { return a + k; }
class Buf { public: int v; };
int unrelated() { return 42; }
}
";
    let done = run("wp358_defarg_nested", src, "stay legacy::f");
    // WP-405: Kiln answers no spelling in the closure it places at namespace scope
    // (`kiln_no_evidence`, a Kiln request): the round refuses and writes nothing.
    assert_kiln_refused("wp358_defarg_nested", &done, "kiln_no_evidence");
}

/// Control: the same lambda in the function's body.
#[test]
fn wp358_lambda_in_body_is_requalified() {
    let src = "namespace legacy {
class Buf;
inline int f(int a) { return a + [](Buf *b) { return 1; }(nullptr); }
class Buf { public: int v; };
int unrelated() { return 42; }
}
";
    assert_requalified(&run("wp358_body", src, "stay legacy::f"), "legacy::f");
}

/// Probe: a lambda in a default template argument.
#[test]
fn wp358_probe_default_template_argument() {
    let src = "namespace legacy {
class Buf;
template<class T, int K = [](Buf *b) { return 1; }(nullptr)> int f(T a) { return a + K; }
class Buf { public: int v; };
int unrelated() { return f(1); }
}
";
    let done = run("wp358_p_tmplarg", src, "stay legacy::f");
    // WP-405: Kiln answers no spelling in the closure it places at namespace scope
    // (`kiln_no_evidence`, a Kiln request): the round refuses and writes nothing.
    assert_kiln_refused("wp358_p_tmplarg", &done, "kiln_no_evidence");
}

/// Probe: a lambda in a default member initializer of a kept class.
#[test]
fn wp358_probe_default_member_initializer() {
    let src = "namespace legacy {
class Buf;
struct S { int k = [](Buf *b) { return 1; }(nullptr); };
class Buf { public: int v; };
int unrelated() { return S{}.k; }
}
";
    assert_requalified(&run("wp358_p_nsdmi", src, "stay legacy::S"), "legacy::S");
}

/// Probe: a lambda in a default argument of a member function in a kept class.
#[test]
fn wp358_probe_member_function_default_argument() {
    let src = "namespace legacy {
class Buf;
struct S { int f(int k = [](Buf *b) { return 1; }(nullptr)) { return k; } };
class Buf { public: int v; };
int unrelated() { return S{}.f(); }
}
";
    assert_requalified(&run("wp358_p_member", src, "stay legacy::S"), "legacy::S");
}

/// Probe: a lambda in a requires-clause, after the template head and trailing. Such a
/// template has no unit key (`spec/migrate.md` §2.2: its closure's owner is an
/// `unrecognised` barrier), so no policy names it and the plan refuses it
/// (`unkeyed_unit`): every policy must give a sound image.
#[test]
fn wp358_probe_requires_clause() {
    let head = "namespace legacy {
class Buf;
template<class T> requires ([](Buf *b) { return true; }(nullptr)) int f(T a) { return a; }
class Buf { public: int v; };
int unrelated() { return f(1); }
}
";

    let trailing = "namespace legacy {
class Buf;
template<class T> int f(T a) requires ([](Buf *b) { return true; }(nullptr)) { return a; }
class Buf { public: int v; };
int unrelated() { return f(1); }
}
";
    for (tag, src) in [("wp358_p_requires", head), ("wp358_p_requires_trailing", trailing)] {
        for policy in ["", "stay legacy::unrelated", "stay legacy::Buf"] {
            assert_sound(&run(tag, src, policy));
        }
    }
}

/// Probe: a lambda in a noexcept-specifier.
#[test]
fn wp358_probe_noexcept_specifier() {
    let src = "namespace legacy {
class Buf;
inline int f(int a) noexcept([](Buf *b) { return true; }(nullptr)) { return a; }
class Buf { public: int v; };
int unrelated() { return f(1); }
}
";
    let done = run("wp358_p_noexcept", src, "stay legacy::f");
    // WP-405: Kiln answers no spelling in the closure it places at namespace scope
    // (`kiln_no_evidence`, a Kiln request): the round refuses and writes nothing.
    assert_kiln_refused("wp358_p_noexcept", &done, "kiln_no_evidence");
}

/// Probe: a lambda in a kept variable's initializer.
#[test]
fn wp358_probe_variable_initializer() {
    let src = "namespace legacy {
class Buf;
inline int v = [](Buf *b) { return 1; }(nullptr);
class Buf { public: int v; };
int unrelated() { return v; }
}
";
    let done = run("wp358_p_var", src, "stay legacy::v");
    // WP-405: Kiln answers no spelling in the closure it places at namespace scope
    // (`kiln_no_evidence`, a Kiln request): the round refuses and writes nothing.
    assert_kiln_refused("wp358_p_var", &done, "kiln_no_evidence");
}

/// Probe: the mirror: the function moves, the class stays.
#[test]
fn wp358_probe_default_argument_mover_names_stayer() {
    let src = "namespace legacy {
class Buf;
inline int f(int a, int k = [](Buf *b) { return 1; }(nullptr)) { return a + k; }
class Buf { public: int v; };
int unrelated() { return 42; }
}
";
    let done = run("wp358_p_mirror", src, "stay legacy::Buf");
    // WP-405: Kiln answers no spelling in the closure it places at namespace scope
    // (`kiln_no_evidence`, a Kiln request): the round refuses and writes nothing.
    assert_kiln_refused("wp358_p_mirror", &done, "kiln_no_evidence");
}

/// A default argument added by an out-of-line definition of a member function at file
/// scope: the definition is outside every opening, and lookup in its text continues in
/// the class's scope, so the walk starts on the class's side (§11.3, WP-305), through
/// the lambda's owner as through the body.
#[test]
fn wp358_lambda_in_out_of_line_default_argument_is_requalified() {
    let src = "namespace legacy {
class Buf;
struct S { int g(int a, int k); };
class Buf { public: int v; };
int unrelated() { return 42; }
}
int legacy::S::g(int a, int k = [](Buf *b) { return 1; }(nullptr)) { return a + k; }
";
    assert_requalified(&run("wp358_defarg_ool", src, "stay legacy::S"), "legacy::S");
}

/// The mirror of the out-of-line case: the class moves, `Buf` stays. The definition's
/// default argument is looked up in the class's scope, now under `acme`, so the staying
/// `Buf` is spelled from there.
#[test]
fn wp358_lambda_in_out_of_line_default_argument_mover_names_stayer() {
    let src = "namespace legacy {
class Buf;
struct S { int g(int a, int k); };
class Buf { public: int v; };
int unrelated() { return 42; }
}
int legacy::S::g(int a, int k = [](Buf *b) { return 1; }(nullptr)) { return a + k; }
";
    let done = run("wp358_defarg_ool_mirror", src, "stay legacy::Buf");
    // WP-405: Kiln refuses the out-of-line definition's class qualifier
    // (`kiln_qualifier_unstable`, a Kiln request): the round refuses and writes nothing.
    assert_kiln_refused("wp358_defarg_ool_mirror", &done, "kiln_qualifier_unstable");
}
