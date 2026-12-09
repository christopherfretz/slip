// Review probes (WP-365 round 1): a stringised copy that IS decayed
// (condition 1 holds) but whose bytes are read at compile time. Each
// probe has a code copy (`sizeof(x)`), so the claim holds; only the
// compile-time read of the literal's bytes differs between the images.
// Expected: never `verified` (G-str admits only literals whose bytes
// are not read at compile time). The control is a plain runtime use.

const ZZ_HEAD: &str = "\
namespace legacy { namespace fs { int cur(); } }
#define FIRSTC(x) (sizeof(x) ? #x[0] : 'z')
#define PLAIN(x) (sizeof(x) ? #x : \"\")
";

fn zz_edits() -> [(&'static str, usize, &'static str, Option<&'static str>); 2] {
    [
        ("legacy", 0, "acme", None),
        ("legacy::fs::cur", 0, "acme::fs::cur", Some("legacy::fs::cur()")),
    ]
}

/// The observer's verdict kind, or `None` when the post image is diagnosed
/// (Kiln rejects it, as clang does: no verdict, never `verified`).
fn zz_run(case: &str, body: &str) -> (Option<VerdictKind>, String) {
    let src = format!("{ZZ_HEAD}{body}");
    let run = run_v1_one(&format!("zz-{case}"), &src, &zz_edits());
    let s = run.shard("a.cpp");
    let Some(v) = s.verdict.as_ref() else {
        assert_eq!(s.outcome.status, Status::Diagnosed, "{case}: {:?}", s.outcome);
        assert_ne!(run.rep.verdict(), RunVerdict::Verified, "{case}: run verdict");
        eprintln!("ZZ {case}: diagnosed: {:?}", s.outcome.message);
        return (None, format!("{case}: diagnosed"));
    };
    let desc = format!(
        "{case}: kind={:?} run={:?} strings_changed={} findings={:?}",
        v.kind,
        run.rep.verdict(),
        run.rep.strings_changed(),
        v.findings.iter().map(|f| (f.kind, f.name.clone())).collect::<Vec<_>>()
    );
    eprintln!("ZZ {desc}");
    (Some(v.kind), desc)
}

#[test]
fn zz_review_control_runtime_use_verified() {
    let (k, d) = zz_run("control", "const char *g() { return PLAIN(legacy::fs::cur()); }\n");
    assert_eq!(k, Some(VerdictKind::Verified), "{d}");
}

#[test]
fn zz_review_subscript_enum_value_strict() {
    let (k, d) = zz_run("enum", "enum E { V = FIRSTC(legacy::fs::cur()) };\nint g() { return V; }\n");
    assert_ne!(k, Some(VerdictKind::Verified), "{d}");
}

#[test]
fn zz_review_subscript_array_bound_strict() {
    let (k, d) = zz_run(
        "bound",
        "unsigned long g() { char b[FIRSTC(legacy::fs::cur())]; return sizeof(b); }\n",
    );
    assert_ne!(k, Some(VerdictKind::Verified), "{d}");
}

#[test]
fn zz_review_subscript_template_arg_strict() {
    let (k, d) = zz_run(
        "template-arg",
        "template <char C> struct Pick { using T = int; };\n\
         template <> struct Pick<'l'> { using T = long; };\n\
         unsigned long g() { Pick<FIRSTC(legacy::fs::cur())>::T v = 0; return sizeof(v); }\n",
    );
    assert_ne!(k, Some(VerdictKind::Verified), "{d}");
}

#[test]
fn zz_review_subscript_static_assert_strict() {
    // Post image: 'a' == 'l' is false, clang rejects it.
    let (k, d) = zz_run(
        "static-assert",
        "void g() { static_assert(FIRSTC(legacy::fs::cur()) == 'l', \"\"); }\n",
    );
    assert_ne!(k, Some(VerdictKind::Verified), "{d}");
}

#[test]
fn zz_review_strlen_static_assert_strict() {
    // "legacy::fs::cur()" is 17 bytes, "acme::fs::cur()" 15: clang rejects the post image.
    let (k, d) = zz_run(
        "strlen",
        "#define LEN17(x) static_assert(sizeof(x) && __builtin_strlen(#x) == 17, \"\")\n\
         void g() { LEN17(legacy::fs::cur()); }\n",
    );
    assert_ne!(k, Some(VerdictKind::Verified), "{d}");
}

#[test]
fn zz_review_constexpr_char_strict() {
    let (k, d) = zz_run(
        "constexpr-char",
        "constexpr char c = FIRSTC(legacy::fs::cur());\nint g() { int a[c]; return sizeof(a); }\n",
    );
    assert_ne!(k, Some(VerdictKind::Verified), "{d}");
}

#[test]
fn zz_review_if_constexpr_discard_strict() {
    // Post image instantiates t.bar(), which A lacks: clang rejects it.
    let (k, d) = zz_run(
        "if-constexpr",
        "struct A { int foo(); };\n\
         template <class T> int h(T t) { if constexpr (FIRSTC(legacy::fs::cur()) == 'l') return t.foo(); else return t.bar(); }\n\
         int g() { return h(A{}); }\n",
    );
    assert_ne!(k, Some(VerdictKind::Verified), "{d}");
}

// Value-dependent reads in a template: the `ConstantExpr` has no stored
// value, so only `by_value` (condition 1's second half) keeps the literal
// strict. Pre image calls `foo` / `Pick<'l'>::v`, post `bar` / `Pick<'a'>::v`.

#[test]
fn zz_review_dependent_if_constexpr_strict() {
    let (k, d) = zz_run(
        "dep-if-constexpr",
        "struct A { int foo(); int bar(); };\n\
         template <class T> int h(T t) { if constexpr (sizeof(T) > 0 && FIRSTC(legacy::fs::cur()) == 'l') return t.foo(); else return t.bar(); }\n\
         int g() { return h(A{}); }\n",
    );
    assert_ne!(k, Some(VerdictKind::Verified), "{d}");
}

#[test]
fn zz_review_dependent_template_arg_strict() {
    let (k, d) = zz_run(
        "dep-template-arg",
        "template <char C> struct Pick { static int v(); };\n\
         template <class T> int k() { return Pick<(sizeof(T) > 0 ? FIRSTC(legacy::fs::cur()) : 'z')>::v(); }\n\
         int g() { return k<int>(); }\n",
    );
    assert_ne!(k, Some(VerdictKind::Verified), "{d}");
}

#[test]
fn zz_review_dependent_array_bound_strict() {
    let (k, d) = zz_run(
        "dep-bound",
        "template <class T> unsigned long n() { char b[sizeof(T) + FIRSTC(legacy::fs::cur())]; return sizeof(b); }\n\
         unsigned long g() { return n<int>(); }\n",
    );
    assert_ne!(k, Some(VerdictKind::Verified), "{d}");
}
