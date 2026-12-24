//! A stringized literal with an array-to-pointer conversion in its own stream:
//! where it is accepted and where it stays strict (`spec/verify.md` §4.4).
use super::*;

const PRELUDE: &str = "constexpr int zero(const char *) { return 3; }
#define Z(x) (zero(#x) + 0 * int(sizeof(x)))
#define L(x) (int(__builtin_strlen(#x)) + 0 * int(sizeof(x)))
#define O(x) (int(__builtin_object_size(#x, 0)) + 0 * int(sizeof(x)))
#define O1(x) (int(__builtin_object_size(#x, 1)) + 0 * int(sizeof(x)))
template<int N> struct Box { enum { value = N }; };
template<int N> int fun() { return N; }";

/// Name, body, and whether the edit is accepted.
///
/// KNOWN LIMIT: in a template that no unit of the run instantiates, an
/// enumerator (`ONLY_PATTERN`) has no evaluated value to compare and is
/// accepted although a later instantiation's value changes.
type Row = (&'static str, &'static str, bool);

/// Named whole-program row: (label, expected accepted, C++ text after PRELUDE).
type ProgramRow = (&'static str, bool, String);

const ONLY_PATTERN: &str = "enumerator";

/// No value changes. The literal stays strict in the first group alone
/// (`static-assert`, `template-argument`, `function-template-argument`,
/// `decltype`).
const SAME: &[Row] = &[
    ("static-assert", "static_assert(Z(legacy::v) == 3); return 1;", false),
    ("template-argument", "return Box<Z(legacy::v)>::value;", false),
    ("function-template-argument", "return fun<Z(legacy::v)>();", false),
    ("decltype", "decltype(L(legacy::v)) q = 5; return q;", false),
    ("run-time", "int n = Z(legacy::v); return n;", true),
    ("enumerator", "enum { n = Z(legacy::v) }; return n;", true),
    ("case", "switch (3) { case Z(legacy::v): return 8; } return 1;", true),
    ("constexpr", "constexpr int n = Z(legacy::v); return n;", true),
    ("bound", "char a[Z(legacy::v)]; return sizeof(a);", true),
];

/// The value is 9 before and 7 after (`O`: 10 and 8).
///
/// Accepted rows (`run-time`, `const`, `new-bound`, `constinit`,
/// `object-run-time`, `object-const`) are accepted although the value changes
/// (`spec/verify.md` §4.4). KNOWN LIMIT: `enumerator` in an uninstantiated
/// template is also accepted although a later instantiation's value changes.
const CHANGES: &[Row] = &[
    ("enumerator", "enum { E = L(legacy::v) }; return E;", false),
    ("bound", "char a[L(legacy::v)]; return sizeof(a);", false),
    ("case", "int k = 0; switch (9) { case L(legacy::v): k = 2; } return k;", false),
    ("constexpr", "constexpr int n = L(legacy::v); return n;", false),
    ("static-constexpr", "static constexpr int n = L(legacy::v); return n;", false),
    ("template-argument", "return Box<L(legacy::v)>::value;", false),
    ("if-constexpr", "if constexpr (L(legacy::v) > 8) return 1; return 0;", false),
    ("const-then-bound", "const int n = L(legacy::v); char a[n]; return sizeof(a);", false),
    ("run-time", "int n = L(legacy::v); return n;", true),
    ("const", "const int n = L(legacy::v); return n;", true),
    ("static-const", "static const int n = L(legacy::v); return n;", false),
    ("static-const-constinit", "static constinit const int n = L(legacy::v); return n;", false),
    ("new-bound", "char *p = new char[L(legacy::v)]; delete[] p; return 0;", true),
    ("constinit", "static constinit int n = L(legacy::v); return n;", true),
    ("object-run-time", "return O(legacy::v);", true),
    ("object-const", "const int n = O(legacy::v); return n;", true),
];

/// Check that `findings` (already filtered to one row's namespace or one
/// standalone unit) contain only `Changed`/`DerivedChanged` (or `Removed [9]`
/// + `Added [7]` for a reference-to-array parameter whose signature changes).
fn check_refused_findings(
    findings: &[&slip_model::verdict::Finding],
    label: &str,
    wrong: &mut Vec<String>,
) {
    if label.starts_with("bound parameter reference ") {
        let removed_9 =
            findings.iter().any(|f| f.kind == FindingKind::Removed && f.name.contains("[9]"));
        let added_7 =
            findings.iter().any(|f| f.kind == FindingKind::Added && f.name.contains("[7]"));
        let all_sig =
            findings.iter().all(|f| matches!(f.kind, FindingKind::Removed | FindingKind::Added));
        if !(removed_9 && added_7 && all_sig) {
            let kinds: Vec<_> =
                findings.iter().map(|f| format!("{:?} {}", f.kind, f.name)).collect();
            wrong.push(format!("{label}: expected Removed [9] + Added [7], got {kinds:?}"));
        }
        return;
    }
    let all_changed = !findings.is_empty()
        && findings
            .iter()
            .all(|f| matches!(f.kind, FindingKind::Changed | FindingKind::DerivedChanged));
    if !all_changed {
        let kinds: Vec<_> = findings.iter().map(|f| format!("{:?} {}", f.kind, f.name)).collect();
        wrong.push(format!("{label}: expected Changed/DerivedChanged, got {kinds:?}"));
    }
}

/// Run refused rows side by side in small chunks (below the per-unit finding
/// cap) at C++20 and C++23, each in its own namespace `form_<i>_x`, asserting
/// that EVERY row produces its own `Changed`/`DerivedChanged` (or `[9]`/`[7]`
/// signature) finding under `form_<i>_x::` with no truncated findings.
fn run_refused_side_by_side(tag: &str, rows: &[(String, String)], wrong: &mut Vec<String>) {
    for chunk in rows.chunks(5) {
        let mut text = String::new();
        for (i, (_, body)) in chunk.iter().enumerate() {
            use std::fmt::Write as _;
            let _ = writeln!(text, "namespace form_{i}_x {{\n{body}\n}}");
        }
        for flags in [&[][..], &[CXX23]] {
            let v = verify_case(tag, &format!("{PRELUDE}\n{text}"), flags);
            let verdict = v.verdict.as_ref().unwrap();
            assert_eq!(verdict.kind, VerdictKind::Mismatch, "{tag} {flags:?}: {verdict:?}");
            assert_eq!(counter(&v, UNWITNESSED_STRINGS), None, "{tag} {flags:?}");
            assert_eq!(
                verdict.total as usize,
                verdict.findings.len(),
                "{tag} {flags:?}: findings truncated ({} vs {})",
                verdict.findings.len(),
                verdict.total
            );
            for (i, (label, _)) in chunk.iter().enumerate() {
                let ns = format!("form_{i}_x::");
                let own: Vec<_> =
                    verdict.findings.iter().filter(|f| f.name.contains(&ns)).collect();
                check_refused_findings(&own, &format!("{label} {flags:?}"), wrong);
            }
        }
    }
}

/// Run accepted rows side by side in one unit per standard (each in its own
/// namespace) to keep CI cost low while requiring every edit to be accepted
/// without unwitnessed strings and every row (except `bound`, whose array
/// bound holds its value alone) to carry its own relaxed string note under
/// `form_{i}_x::`.
fn run_accepted_side_by_side(tag: &str, rows: &[(String, String, bool)]) {
    if rows.is_empty() {
        return;
    }
    let mut text = String::new();
    for (i, (_, body, _)) in rows.iter().enumerate() {
        use std::fmt::Write as _;
        let _ = writeln!(text, "namespace form_{i}_x {{\n{body}\n}}");
    }
    for flags in [&[][..], &[CXX23]] {
        let v = verify_case(tag, &format!("{PRELUDE}\n{text}"), flags);
        assert_eq!(kind(&v), VerdictKind::Verified, "{tag} {flags:?}: {:?}", v.verdict);
        assert_eq!(counter(&v, UNWITNESSED_STRINGS), None, "{tag} {flags:?}");
        let notes: Vec<_> = v.relaxed.iter().flatten().filter(|n| n.strings > 0).collect();
        let mut missing = Vec::new();
        for (i, (label, _, expect_note)) in rows.iter().enumerate() {
            if !expect_note {
                continue;
            }
            let ns = format!("form_{i}_x::");
            if !notes.iter().any(|n| n.name.contains(&ns)) {
                missing.push(format!("{label} {flags:?}: missing relaxed string note under {ns}"));
            }
        }
        assert!(missing.is_empty(), "{tag} {flags:?}:\n{missing:#?}");
    }
}

fn run_constant_rows(group: &str, rows: &[Row]) {
    let mut accepted_cases = Vec::new();
    let mut refused_cases = Vec::new();
    let mut wrong = Vec::new();
    for (form, body, accepted) in rows {
        for (kind_of, body_src) in [
            ("plain", format!("int check() {{ {body} }}")),
            ("template", function("", body, INSTANTIATE)),
            ("unused", function("", body, "")),
        ] {
            let is_accepted = *accepted || *form == ONLY_PATTERN && kind_of == "unused";
            let label = format!("{group} {form} {kind_of}");
            if is_accepted {
                // An array bound holds its value alone, so it has no note.
                accepted_cases.push((label, body_src, *form != "bound"));
            } else {
                refused_cases.push((label, body_src));
            }
        }
    }
    run_accepted_side_by_side(&format!("const-{group}-accepted"), &accepted_cases);
    run_refused_side_by_side(&format!("const-{group}-refused"), &refused_cases, &mut wrong);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn run_program_rows(tag: &str, rows: Vec<ProgramRow>) {
    let mut accepted_cases = Vec::new();
    let mut refused_cases = Vec::new();
    let mut wrong = Vec::new();
    for (form, accepted, text) in rows {
        if accepted {
            accepted_cases.push((form.to_owned(), text, true));
        } else {
            refused_cases.push((form.to_owned(), text));
        }
    }
    run_accepted_side_by_side(&format!("{tag}-accepted"), &accepted_cases);
    run_refused_side_by_side(&format!("{tag}-refused"), &refused_cases, &mut wrong);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn decayed_literal_where_no_value_changes() {
    run_constant_rows("same", SAME);
}

#[test]
fn builtin_reading_stringized_literal_value_changes() {
    run_constant_rows("changes", CHANGES);
}

/// `__builtin_object_size(#x, 0)` is not an integral constant expression:
/// `char a[O(...)]` is a variable length array (extension), refused as
/// `Indeterminate` / `DerivedIndeterminate` both when the stringized text
/// changes and when it does not change.
#[test]
fn object_size_array_bound_is_indeterminate_vla() {
    let body = "char a[O(legacy::v)]; return sizeof(a);";
    let unchanged_body = "char a[O(other)]; return sizeof(a);";
    let keep = "int other; int keep() { return legacy::v; }";
    let cases = [
        ("plain-changed", format!("{PRELUDE}\nint check() {{ {body} }}")),
        ("plain-unchanged", format!("{PRELUDE}\n{keep}\nint check() {{ {unchanged_body} }}")),
        ("template-changed", function(PRELUDE, body, INSTANTIATE)),
        (
            "template-unchanged",
            format!("{PRELUDE}\n{}", function(keep, unchanged_body, INSTANTIATE)),
        ),
        ("unused-changed", function(PRELUDE, body, "")),
        ("unused-unchanged", format!("{PRELUDE}\n{}", function(keep, unchanged_body, ""))),
    ];
    for (label, source) in cases {
        for flags in [&[][..], &[CXX23]] {
            let v = verify_case("const-vla", &source, flags);
            assert_eq!(kind(&v), VerdictKind::Mismatch, "{label} {flags:?}: {:?}", v.verdict);
            let findings = &v.verdict.as_ref().unwrap().findings;
            assert!(!findings.is_empty(), "{label} {flags:?}");
            assert!(
                findings.iter().all(|f| {
                    matches!(f.kind, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate)
                }),
                "{label} {flags:?}: expected Indeterminate/DerivedIndeterminate, got {findings:?}"
            );
        }
    }
}

/// Whole declarations: a class member, a namespace scope and a value-dependent
/// operand.
///
/// KNOWN LIMIT: the edits accepted in a template that nothing instantiates
/// (`class-enumerator unused`, `dep-enumerator unused`, `dep-constexpr unused`,
/// `dep-case unused`) are accepted although a later instantiation's value
/// changes, and are not listed as unwitnessed because the literal decays in its
/// own stream.
fn declaration_and_dependent_rows() -> Vec<ProgramRow> {
    let c = "template<class T> struct C { MEMBER };";
    let class = |member: &str, uses: &str| format!("{}\n{uses}", c.replace("MEMBER", member));
    let f = |body: &str, uses: &str| format!("template<class T> int check() {{ {body} }}\n{uses}");
    let (e, k) = ("enum { E = L(legacy::v) };", "static constexpr int E = L(legacy::v);");
    let use_c = "int use() { return C<int>::E; }";
    vec![
        // KNOWN LIMIT: uninstantiated template enumerator accepted; later instantiation changes.
        ("class-enumerator unused", true, class(e, "")),
        ("class-enumerator used", false, class(e, use_c)),
        ("class-constexpr unused", false, class(k, "")),
        ("class-constexpr used", false, class(k, use_c)),
        // KNOWN LIMIT: uninstantiated value-dependent enumerator/constexpr/case accepted.
        ("dep-enumerator unused", true, f("enum { E = L(pick<T>(legacy::v)) }; return E;", "")),
        (
            "dep-enumerator used",
            false,
            f("enum { E = L(pick<T>(legacy::v)) }; return E;", INSTANTIATE),
        ),
        ("dep-constexpr unused", true, f("constexpr int E = L(pick<T>(legacy::v)); return E;", "")),
        (
            "dep-constexpr used",
            false,
            f("constexpr int E = L(pick<T>(legacy::v)); return E;", INSTANTIATE),
        ),
        ("dep-bound unused", false, f("char a[L(pick<T>(legacy::v))]; return sizeof(a);", "")),
        (
            "dep-bound used",
            false,
            f("char a[L(pick<T>(legacy::v))]; return sizeof(a);", INSTANTIATE),
        ),
        (
            "dep-case unused",
            true,
            f("switch (9) { case L(pick<T>(legacy::v)): return 2; } return 0;", ""),
        ),
        (
            "dep-case used",
            false,
            f("switch (9) { case L(pick<T>(legacy::v)): return 2; } return 0;", INSTANTIATE),
        ),
        (
            "dep-static-assert unused",
            false,
            f("static_assert(Z(pick<T>(legacy::v)) == 3); return 0;", ""),
        ),
        ("dep-template-argument unused", false, f("return Box<Z(pick<T>(legacy::v))>::value;", "")),
        ("dep-decltype unused", false, f("decltype(L(pick<T>(legacy::v))) q = 5; return q;", "")),
        (
            "dep-static-assert used",
            false,
            f("static_assert(Z(pick<T>(legacy::v)) == 3); return 0;", INSTANTIATE),
        ),
        (
            "dep-template-argument used",
            false,
            f("return Box<Z(pick<T>(legacy::v))>::value;", INSTANTIATE),
        ),
        (
            "dep-decltype used",
            false,
            f("decltype(L(pick<T>(legacy::v))) q = 5; return q;", INSTANTIATE),
        ),
        ("namespace constinit", true, "constinit int g = L(legacy::v);".into()),
        ("namespace const", false, "extern const int g; const int g = L(legacy::v);".into()),
        ("namespace constexpr", false, "constexpr int g = L(legacy::v);".into()),
        ("namespace int", true, "int g = L(legacy::v);".into()),
        ("namespace enum", false, "enum { E = L(legacy::v) };".into()),
        ("static int", true, "int check() { static int n = L(legacy::v); return n; }".into()),
        (
            "static const",
            false,
            "int check() { static const int n = L(legacy::v); return n; }".into(),
        ),
        (
            "static const constinit",
            false,
            "int check() { static constinit const int n = L(legacy::v); return n; }".into(),
        ),
        ("local const", true, "int check() { const int n = L(legacy::v); return n; }".into()),
        ("new bound", true, "char *check() { return new char[L(legacy::v)]; }".into()),
        ("noexcept", true, "int check() { return noexcept(L(legacy::v)); }".into()),
        ("sizeof", true, "int check() { return sizeof(L(legacy::v)); }".into()),
        (
            "static-assert L",
            false,
            "int check() { static_assert(L(legacy::v) > 3); return 1; }".into(),
        ),
    ]
}

#[test]
fn stringized_literal_declarations_and_dependent_operands() {
    run_program_rows("const-declarations", declaration_and_dependent_rows());
}

/// Clauses for run-time calls and variable initializers (`spec/verify.md` §4.4):
/// accepted when evaluated at run time, or initializing a variable that is not
/// a constant (`constexpr`, or a `static` or namespace-scope `const` variable
/// of integral or enumeration type that is neither `volatile` nor `thread_local`
/// and whose initializer is a constant expression — `__builtin_object_size`
/// with type 0 or 2 on the literal is not); refused as a changed value otherwise.
fn runtime_and_variable_clause_rows() -> Vec<ProgramRow> {
    let f = |b: &str| format!("int check() {{ {b} }}");
    let s = "struct S { int n; };\n";
    let e = "enum E { A = 0, B = 15 };\n";
    let se = "enum class SE { A = 0 };\n";
    vec![
        // Evaluated at run time.
        ("run-time return", true, f("return L(legacy::v);")),
        ("run-time argument", true, "int g(int); int check() { return g(L(legacy::v)); }".into()),
        ("run-time assign", true, f("int n; n = L(legacy::v); return n;")),
        ("run-time condition", true, f("if (L(legacy::v) > 8) return 1; return 0;")),
        ("run-time switch condition", true, f("switch (L(legacy::v)) { case 9: return 2; } return 0;")),
        ("run-time default argument", true, "int g(int n = L(legacy::v)) { return n; } int check() { return g(); }".into()),
        ("run-time member initializer", true, "struct M { int n = L(legacy::v); }; int check() { return M().n; }".into()),
        ("run-time constexpr function body", true, "constexpr int g() { return L(legacy::v); } int check() { return g(); }".into()),
        ("run-time constexpr function used in constexpr", false, "constexpr int g() { return L(legacy::v); } int check() { constexpr int n = g(); return n; }".into()),
        // Local non-static const variables (accepted unless later used as a constant expression).
        ("local const long", true, f("const long n = L(legacy::v); return n;")),
        ("local const bool", true, f("const bool n = L(legacy::v) > 8; return n;")),
        ("local const double", true, f("const double n = L(legacy::v); return n;")),
        ("local const auto", true, f("const auto n = L(legacy::v); return n;")),
        ("local const braces", true, f("const int n{L(legacy::v)}; return n;")),
        ("local const volatile", true, f("const volatile int n = L(legacy::v); return n;")),
        ("local const struct", true, format!("{s}{}", f("const S n{L(legacy::v)}; return n.n;"))),
        ("local const reference", true, f("const int &n = L(legacy::v); return n;")),
        ("local const array", true, f("const int n[1] = {L(legacy::v)}; return n[0];")),
        ("local const thread_local", true, f("thread_local const int n = L(legacy::v); return n;")),
        ("local const lambda", true, f("auto l = [] { const int n = L(legacy::v); return n; }; return l();")),
        ("local const enum", true, format!("{e}{}", f("const E n = E(L(legacy::v)); return int(n);"))),
        ("local const then case", false, f("const int n = L(legacy::v); switch (9) { case n: return 2; } return 0;")),
        ("local const then enumerator", false, f("const int n = L(legacy::v); enum { E = n }; return E;")),
        ("local const then constexpr", false, f("const int n = L(legacy::v); constexpr int m = n; return m;")),
        ("local const then static_assert unchanged", true, f("const int n = L(legacy::v); static_assert(n > 3); return 0;")),
        ("local const then template argument", false, f("const int n = L(legacy::v); return fun<n>();")),
        ("local const then static const", false, f("const int n = L(legacy::v); static const int m = n; return m;")),
        // Non-const constinit variables (accepted).
        ("constinit static local double", true, f("static constinit double n = L(legacy::v); return n;")),
        ("constinit thread_local local", true, f("thread_local constinit int n = L(legacy::v); return n;")),
        ("constinit namespace static", true, "static constinit int g = L(legacy::v); int check() { return g; }".into()),
        ("constinit namespace thread_local", true, "thread_local constinit int g = L(legacy::v);".into()),
        ("constinit inline", true, "inline constinit int g = L(legacy::v);".into()),
        ("constinit class member", true, "struct M { static inline constinit int g = L(legacy::v); };".into()),
        ("constinit struct", true, format!("{s}constinit S g{{L(legacy::v)}};")),
        ("constinit array", true, "constinit int g[1] = {L(legacy::v)};".into()),
        ("constinit template static member used", true, "template<class T> struct M { static constinit int g; }; template<class T> constinit int M<T>::g = L(legacy::v); int check() { return M<int>::g; }".into()),
        // constinit const: refused for integral/enum non-volatile non-thread_local; accepted otherwise.
        ("constinit const namespace int", false, "extern const int g; constinit const int g = L(legacy::v);".into()),
        ("constinit const namespace double", true, "extern const double g; constinit const double g = L(legacy::v);".into()),
        ("constinit const namespace struct", true, format!("{s}extern const S g; constinit const S g{{L(legacy::v)}};")),
        ("constinit const local double", true, f("static constinit const double n = L(legacy::v); return n;")),
        ("constinit const local struct", true, format!("{s}{}", f("static constinit const S n{L(legacy::v)}; return n.n;"))),
        ("constinit const local thread_local", true, f("thread_local constinit const int n = L(legacy::v); return n;")),
        ("constinit const namespace thread_local", true, "extern thread_local const int g; thread_local constinit const int g = L(legacy::v);".into()),
        // static const / namespace const: integral and enumeration types refused; non-integral, volatile, thread_local accepted.
        ("static const bool", false, f("static const bool n = L(legacy::v) > 8; return n;")),
        ("static const double", true, f("static const double n = L(legacy::v); return n;")),
        ("static const struct", true, format!("{s}{}", f("static const S n{L(legacy::v)}; return n.n;"))),
        ("namespace const double", true, "extern const double g; const double g = L(legacy::v);".into()),
        ("namespace const struct", true, format!("{s}extern const S g; const S g{{L(legacy::v)}};")),
        ("static const volatile int", true, f("static const volatile int n = L(legacy::v); return n;")),
        ("namespace const volatile int", true, "extern const volatile int g; const volatile int g = L(legacy::v);".into()),
        ("namespace thread_local const int", true, "extern thread_local const int g; thread_local const int g = L(legacy::v);".into()),
        ("member static const int", false, "struct M { static const int g = L(legacy::v); };".into()),
        ("static const unscoped enum", false, format!("{e}{}", f("static const E n = E(L(legacy::v)); return int(n);"))),
        ("namespace const unscoped enum", false, format!("{e}extern const E g; const E g = E(L(legacy::v));")),
        ("static constinit const unscoped enum", false, format!("{e}{}", f("static constinit const E n = E(L(legacy::v)); return int(n);"))),
        ("static const volatile unscoped enum", true, format!("{e}{}", f("static const volatile E n = E(L(legacy::v)); return int(n);"))),
        ("thread_local constinit const unscoped enum", true, format!("{e}{}", f("thread_local constinit const E n = E(L(legacy::v)); return int(n);"))),
        ("static const scoped enum", false, format!("{se}{}", f("static const SE n = SE(L(legacy::v)); return int(n);"))),
        ("namespace const scoped enum", false, format!("{se}extern const SE g; const SE g = SE(L(legacy::v));")),
        // static const / namespace const whose initializer is NOT a constant expression (accepted).
        ("object size static const int", true, f("static const int n = O(legacy::v); return n;")),
        ("object size namespace const int", true, "extern const int g; const int g = O(legacy::v);".into()),
        ("object size member const int", true, "struct M { static const int g; }; const int M::g = O(legacy::v);".into()),
        ("object size static const enum", true, format!("{e}{}", f("static const E n = E(O(legacy::v)); return int(n);"))),
        ("object size template static const used", true, function("", "static const int n = O(legacy::v); return n;", INSTANTIATE)),
        // Type 1 (and 3) of __builtin_object_size on a string literal IS a constant expression (refused).
        ("object size type 1 static const int", false, f("static const int n = O1(legacy::v); return n;")),
        ("static const strlen plus runtime call", true, "int r(); int check() { static const int n = L(legacy::v) + r(); return n; }".into()),
        ("namespace const strlen plus runtime call", true, "int r(); extern const int g; const int g = L(legacy::v) + r();".into()),
        ("static const conditional runtime arm", true, "int r(); int check() { static const int n = r() ? L(legacy::v) : 1; return n; }".into()),
        ("static const comma runtime call", true, "int r(); int check() { static const int n = (r(), L(legacy::v)); return n; }".into()),
        // constexpr variables (all refused).
        ("constexpr bool", false, f("constexpr bool n = L(legacy::v) > 8; return n;")),
        ("constexpr double", false, f("constexpr double n = L(legacy::v); return n;")),
        ("constexpr struct", false, format!("{s}{}", f("constexpr S n{L(legacy::v)}; return n.n;"))),
        ("constexpr enum", false, format!("{e}{}", f("constexpr E n = E(L(legacy::v)); return int(n);"))),
        ("constexpr array", false, f("constexpr int n[1] = {L(legacy::v)}; return n[0];")),
        ("constexpr inline", false, "inline constexpr int g = L(legacy::v);".into()),
        ("constexpr member", false, "struct M { static constexpr int g = L(legacy::v); };".into()),
        ("constexpr member struct", false, format!("{s}struct M {{ static constexpr S g{{L(legacy::v)}}; }};")),
        ("constexpr thread_local", false, f("thread_local constexpr int n = L(legacy::v); return n;")),
        ("constexpr in a lambda", false, f("auto l = [] { constexpr int n = L(legacy::v); return n; }; return l();")),
    ]
}

/// Clauses for enumerators, case labels, array bounds and template
/// instantiations (`spec/verify.md` §4.4).
///
/// KNOWN LIMIT: rows where the template (or member body / generic lambda /
/// discarded `if constexpr` branch) is not instantiated in the run are
/// accepted although a later instantiation's value changes, and are not listed.
fn constant_context_and_template_clause_rows() -> Vec<ProgramRow> {
    let f = |b: &str| format!("int check() {{ {b} }}");
    vec![
        // Enumerator.
        ("enumerator scoped", false, f("enum class X { E = L(legacy::v) }; return int(X::E);")),
        ("enumerator fixed type", false, f("enum X : long { E = L(legacy::v) }; return E;")),
        ("enumerator part", false, f("enum { E = L(legacy::v) + 1 }; return E;")),
        ("enumerator conditional", false, f("enum { E = L(legacy::v) > 8 }; return E;")),
        ("enumerator class", false, "struct M { enum { E = L(legacy::v) }; };".into()),
        // Case label.
        ("case part", false, f("switch (9) { case L(legacy::v) + 1: return 2; } return 0;")),
        ("case conditional", false, f("switch (1) { case L(legacy::v) > 8: return 2; } return 0;")),
        ("case range", false, f("switch (9) { case L(legacy::v) ... 20: return 2; } return 0;")),
        // Array bound.
        ("bound member", false, "struct M { char a[L(legacy::v)]; };".into()),
        ("bound namespace", false, "char g[L(legacy::v)];".into()),
        ("bound alias", false, f("using A = char[L(legacy::v)]; return sizeof(A);")),
        ("bound parameter reference", false, "int check(char (&a)[L(legacy::v)]) { return sizeof(a); }".into()),
        ("bound parameter", false, "int check(char a[L(legacy::v)]) { return sizeof(a); }".into()),
        ("bound inner new", false, f("char (*p)[L(legacy::v)] = new char[2][L(legacy::v)]; return sizeof(*p);")),
        ("bound inner new alone", false, "auto check() { return new char[2][L(legacy::v)]; }".into()),
        ("bound sizeof type", false, f("return sizeof(char[L(legacy::v)]);")),
        // Templates (instantiated refused; uninstantiated accepted as KNOWN LIMIT).
        ("template variable used", false, "template<class T> constexpr int g = L(legacy::v); int check() { return g<int>; }".into()),
        // KNOWN LIMIT: uninstantiated variable template.
        ("template variable unused", true, "template<class T> constexpr int g = L(legacy::v);".into()),
        ("template variable dependent used", false, "template<class T> constexpr int g = L(pick<T>(legacy::v)); int check() { return g<int>; }".into()),
        // KNOWN LIMIT: uninstantiated dependent variable template.
        ("template variable dependent unused", true, "template<class T> constexpr int g = L(pick<T>(legacy::v));".into()),
        ("template two instantiations, one value changes", false, "template<class T> int check() { enum { E = sizeof(T) > 1 ? L(legacy::v) : 0 }; return E; } int use() { return check<char>() + check<int>(); }".into()),
        ("template one instantiation, value the same", true, "template<class T> int check() { enum { E = sizeof(T) > 1 ? L(legacy::v) : 0 }; return E; } int use() { return check<char>(); }".into()),
        // KNOWN LIMIT: class instantiated, member function body not instantiated.
        ("template class instantiated, member body not", true, "template<class T> struct C { int f() { enum { E = L(legacy::v) }; return E; } }; C<int> c;".into()),
        ("template class instantiated, member body too", false, "template<class T> struct C { int f() { enum { E = L(legacy::v) }; return E; } }; int use() { return C<int>().f(); }".into()),
        ("template generic lambda called", false, f("auto l = [](auto x) { enum { E = L(legacy::v) }; return E + x; }; return l(1);")),
        // KNOWN LIMIT: generic lambda not called.
        ("template generic lambda not called", true, f("auto l = [](auto x) { enum { E = L(legacy::v) }; return E + x; }; (void)l; return 1;")),
        // KNOWN LIMIT: discarded branch of if constexpr not instantiated.
        ("template discarded in the instantiation", true, "template<class T> int check() { if constexpr (sizeof(T) > 99) { enum { E = L(legacy::v) }; return E; } return 0; } int use() { return check<int>(); }".into()),
        ("template dependent static const used", false, function("", "static const int n = L(pick<T>(legacy::v)); return n;", INSTANTIATE)),
        // KNOWN LIMIT: uninstantiated template static const.
        ("template dependent static const unused", true, function("", "static const int n = L(pick<T>(legacy::v)); return n;", "")),
        ("template dependent local const used", true, function("", "const int n = L(pick<T>(legacy::v)); return n;", INSTANTIATE)),
        ("template dependent constinit used", true, function("", "static constinit int n = L(pick<T>(legacy::v)); return n;", INSTANTIATE)),
        // KNOWN LIMIT: uninstantiated scoped enumerator in template.
        ("template scoped enumerator unused", true, function("", "enum class X { E = L(legacy::v) }; return int(X::E);", "")),
        ("template explicit specialization", false, "template<class T> int check(); template<> int check<int>() { enum { E = L(legacy::v) }; return E; }".into()),
    ]
}

#[test]
fn stringized_literal_runtime_and_variable_clauses() {
    run_program_rows("const-var-clauses", runtime_and_variable_clause_rows());
}

#[test]
fn stringized_literal_context_and_template_clauses() {
    run_program_rows("const-ctx-clauses", constant_context_and_template_clause_rows());
}
