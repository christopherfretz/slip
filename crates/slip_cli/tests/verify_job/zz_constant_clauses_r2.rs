//! The clauses of the variable sentence of `spec/verify.md` §4.4, on both
//! sides, and each refused permanent row with a text that does not change.
use super::*;

fn show(group: &str, form: &str, want: Option<bool>, text: &str, wrong: &mut Vec<String>) {
    for flags in [&[][..], &[CXX23]] {
        let std = if flags.is_empty() { 20 } else { 23 };
        let source = format!("{PRELUDE}\n{text}");
        let run = std::panic::AssertUnwindSafe(|| verify_case("zz-r2", &source, flags));
        let Ok(v) = std::panic::catch_unwind(run) else {
            eprintln!("ROW PANIC {group} | {form} | {std}");
            wrong.push(format!("{group} {form} {std}: no verdict"));
            continue;
        };
        let got = kind(&v) == VerdictKind::Verified;
        let found: Vec<_> = v
            .verdict
            .as_ref()
            .unwrap()
            .findings
            .iter()
            .map(|f| format!("{:?} {}", f.kind, f.name))
            .collect();
        let notes = v.relaxed.iter().flatten().filter(|n| n.strings > 0).count();
        let listed = counter(&v, UNWITNESSED_STRINGS);
        let mark = match want {
            Some(w) if w != got => "DIFFERS",
            Some(_) => "ok",
            None => "note",
        };
        eprintln!(
            "ROW {mark} {group} | {form} | {std} | accepted={got} notes={notes} listed={listed:?} | {found:?}"
        );
        if mark == "DIFFERS" {
            wrong.push(format!("{group} {form} {std}: {got}"));
        }
    }
}

#[test]
fn zz_r2_other_programs() {
    let mut wrong = Vec::new();
    let f = |b: &str| format!("int check() {{ {b} }}");
    let s = "struct S { int n; };\n";
    let k = "struct K { int n; constexpr K(int v) : n(v) {} constexpr operator int() const { return n; } };\n";
    let b = "struct B { int n : 8; };\n";
    let y = Some(true);
    let n = Some(false);
    let rows: Vec<(&str, &str, Option<bool>, String)> = vec![
        // static or namespace-scope const, integral or enumeration.
        ("const integral", "static char", n, f("static const char n = L(legacy::v); return n;")),
        ("const integral", "static unsigned long long", n, f("static const unsigned long long n = L(legacy::v); return n;")),
        ("const integral", "static wchar_t", n, f("static const wchar_t n = L(legacy::v); return n;")),
        ("const integral", "static char8_t", n, f("static const char8_t n = L(legacy::v); return n;")),
        ("const integral", "static __int128", n, f("static const __int128 n = L(legacy::v); return n;")),
        ("const integral", "static _BitInt", n, f("static const _BitInt(32) n = L(legacy::v); return n;")),
        ("const integral", "static braces", n, f("static const int n{L(legacy::v)}; return n;")),
        ("const integral", "static parentheses", n, f("static const int n(L(legacy::v)); return n;")),
        ("const integral", "static auto", n, f("static const auto n = L(legacy::v); return n;")),
        ("const integral", "static decltype(auto)", None, f("static const decltype(0 + 0) n = L(legacy::v); return n;")),
        ("const integral", "static alias const", n, f("using CI = const int; static CI n = L(legacy::v); return n;")),
        ("const integral", "static typedef const", n, f("typedef const int CI; static CI n = L(legacy::v); return n;")),
        ("const integral", "static through constexpr function", n, "constexpr int g() { return L(legacy::v); } int check() { static const int n = g(); return n; }".into()),
        ("const integral", "static through class", n, format!("{k}{}", f("static const int n = K(L(legacy::v)); return n;"))),
        ("const integral", "static two declarators", n, f("static const int m = 3, n = L(legacy::v); return m + n;")),
        ("const integral", "static then used", n, f("static const int n = L(legacy::v); char a[n]; return sizeof(a);")),
        ("const integral", "static in a lambda", n, f("auto l = [] { static const int n = L(legacy::v); return n; }; return l();")),
        ("const integral", "static partly run time", y, "int r(); int check() { static const int n = L(legacy::v) + r(); return n; }".into()),
        ("const integral", "namespace partly run time", y, "int r(); extern const int g; const int g = L(legacy::v) + r();".into()),
        ("const integral", "namespace reads an int", y, "int r; extern const int g; const int g = L(legacy::v) + r;".into()),
        ("const integral", "static from a parameter", y, "int check(int p) { static const int n = L(legacy::v) + p; return n; }".into()),
        ("const integral", "namespace alone", n, "const int g = L(legacy::v);".into()),
        ("const integral", "namespace static", n, "static const int g = L(legacy::v); int check() { return g; }".into()),
        ("const integral", "namespace extern init", n, "extern const int g = L(legacy::v);".into()),
        ("const integral", "namespace inline", n, "inline const int g = L(legacy::v);".into()),
        ("const integral", "namespace unnamed", n, "namespace { const int g = L(legacy::v); } int check() { return g; }".into()),
        ("const integral", "namespace alias const", n, "using CI = const int; extern CI g; CI g = L(legacy::v);".into()),
        ("const integral", "namespace auto", n, "const auto g = L(legacy::v); int check() { return g; }".into()),
        ("const integral", "namespace char", n, "extern const char g; const char g = L(legacy::v);".into()),
        ("const integral", "namespace constinit enum", n, "enum E { A = 0, B = 15 }; extern const E g; constinit const E g = E(L(legacy::v));".into()),
        ("const integral", "namespace constinit scoped enum", n, "enum class E { A }; extern const E g; constinit const E g = E(L(legacy::v));".into()),
        ("const integral", "static fixed enum", n, "enum E : unsigned char { A }; int check() { static const E n = E(L(legacy::v)); return n; }".into()),
        ("const integral", "namespace volatile enum", y, "enum E { A = 0, B = 15 }; extern const volatile E g; const volatile E g = E(L(legacy::v));".into()),
        ("const integral", "namespace volatile constinit", y, "extern const volatile int g; constinit const volatile int g = L(legacy::v);".into()),
        ("const integral", "namespace thread_local enum", y, "enum E { A = 0, B = 15 }; extern thread_local const E g; thread_local const E g = E(L(legacy::v));".into()),
        ("const integral", "static thread_local", y, f("static thread_local const int n = L(legacy::v); return n;")),
        ("const integral", "extern C", n, "extern \"C\" { extern const int g; const int g = L(legacy::v); }".into()),
        // Class members.
        ("member", "static inline const int", n, "struct M { static inline const int g = L(legacy::v); };".into()),
        ("member", "static inline const double", y, "struct M { static inline const double g = L(legacy::v); };".into()),
        ("member", "static inline const struct", y, format!("{s}struct M {{ static inline const S g{{L(legacy::v)}}; }};")),
        ("member", "static const enum", n, "enum E { A = 0, B = 15 }; struct M { static const E g = E(L(legacy::v)); };".into()),
        ("member", "static const scoped enum", n, "enum class E { A }; struct M { static const E g = E(L(legacy::v)); };".into()),
        ("member", "static const bool", n, "struct M { static const bool g = L(legacy::v) > 8; };".into()),
        ("member", "static const defined outside", n, "struct M { static const int g; }; const int M::g = L(legacy::v);".into()),
        ("member", "static const double outside", y, "struct M { static const double g; }; const double M::g = L(legacy::v);".into()),
        ("member", "static inline int", y, "struct M { static inline int g = L(legacy::v); };".into()),
        ("member", "static inline constinit const int", n, "struct M { static inline constinit const int g = L(legacy::v); };".into()),
        ("member", "static inline const volatile", y, "struct M { static inline const volatile int g = L(legacy::v); };".into()),
        ("member", "static inline thread_local const", y, "struct M { static inline thread_local const int g = L(legacy::v); };".into()),
        ("member", "const data member", y, "struct M { const int g = L(legacy::v); }; int check() { return M().g; }".into()),
        ("member", "const data member, constexpr object", n, "struct M { const int g = L(legacy::v); }; int check() { constexpr M m; return m.g; }".into()),
        ("member", "const data member, static const object", None, "struct M { const int g = L(legacy::v); }; int check() { static const M m; return m.g; }".into()),
        ("member", "constructor initializer", y, "struct M { int g; M() : g(L(legacy::v)) {} }; int check() { return M().g; }".into()),
        ("member", "bit-field initializer", y, "struct M { int g : 8 = L(legacy::v); }; int check() { return M().g; }".into()),
        ("member", "bit-field width", n, "struct M { int g : L(legacy::v); };".into()),
        // Other types.
        ("const other", "static reference", y, f("static const int &n = L(legacy::v); return n;")),
        ("const other", "namespace reference", y, "extern const int &g; const int &g = L(legacy::v);".into()),
        ("const other", "namespace constinit reference", y, "extern const int &g; constinit const int &g = L(legacy::v);".into()),
        ("const other", "static rvalue reference", y, f("static const int &&n = L(legacy::v); return n;")),
        ("const other", "static array", y, f("static const int n[1] = {L(legacy::v)}; return n[0];")),
        ("const other", "namespace array", y, "extern const int g[1]; const int g[1] = {L(legacy::v)};".into()),
        ("const other", "namespace constinit array", y, "extern const int g[1]; constinit const int g[1] = {L(legacy::v)};".into()),
        ("const other", "static pointer", y, "char buf[20]; char *check() { static char *const n = buf + L(legacy::v); return n; }".into()),
        ("const other", "namespace pointer", y, "char buf[20]; extern char *const g; char *const g = buf + L(legacy::v);".into()),
        ("const other", "constexpr pointer", n, "char buf[20]; extern char *const g; constexpr char *const g = buf + L(legacy::v);".into()),
        ("const other", "constexpr reference", n, "int buf[20]; extern int &g; constexpr int &g = buf[L(legacy::v)];".into()),
        ("const other", "static float", y, f("static const float n = L(legacy::v); return n;")),
        ("const other", "static long double", y, f("static const long double n = L(legacy::v); return n;")),
        ("const other", "static class with constructor", y, format!("{k}{}", f("static const K n(L(legacy::v)); return n;"))),
        ("const other", "namespace class with constructor", y, format!("{k}extern const K g; const K g(L(legacy::v));")),
        ("const other", "constinit const class with constructor", y, format!("{k}extern const K g; constinit const K g(L(legacy::v));")),
        ("const other", "constexpr class with constructor", n, format!("{k}extern const K g; constexpr K g(L(legacy::v));")),
        ("const other", "static bit-field class", y, format!("{b}{}", f("static const B n{L(legacy::v)}; return n.n;"))),
        ("const other", "constexpr bit-field class", n, format!("{b}{}", f("constexpr B n{L(legacy::v)}; return n.n;"))),
        ("const other", "static _Atomic", y, f("static const _Atomic(int) n = L(legacy::v); return n;")),
        ("const other", "static structured binding", y, format!("{s}{}", f("static const auto [n] = S{L(legacy::v)}; return n;"))),
        ("const other", "static const union", y, format!("union U {{ int n; }}; {}", f("static const U n{L(legacy::v)}; return n.n;"))),
        ("const other", "static const bool of class", y, format!("{s}{}", f("static const S n[2] = {{1}, {L(legacy::v)}}; return n[1].n;"))),
        // Variables that are not const.
        ("plain", "local thread_local", y, f("thread_local int n = L(legacy::v); return n;")),
        ("plain", "local volatile", y, f("volatile int n = L(legacy::v); return n;")),
        ("plain", "local reference", y, f("int &&n = L(legacy::v); return n;")),
        ("plain", "namespace enum", y, "enum E { A = 0, B = 15 }; E g = E(L(legacy::v));".into()),
        ("plain", "namespace double", y, "double g = L(legacy::v);".into()),
        ("plain", "static bool", y, f("static bool n = L(legacy::v) > 8; return n;")),
        ("plain", "constinit reference", y, "constinit const int &g = L(legacy::v);".into()),
        ("plain", "for init", y, f("for (int i = L(legacy::v); i;) return i; return 0;")),
        ("plain", "if init const", y, f("if (const int i = L(legacy::v); i) return i; return 0;")),
        ("plain", "condition variable", y, f("if (const int i = L(legacy::v)) return i; return 0;")),
        ("plain", "init capture", y, f("auto l = [n = L(legacy::v)] { return n; }; return l();")),
        ("plain", "static local const in uninstantiated", None, function("", "static const int n = L(legacy::v); return n;", "")),
        // Variable templates and static members of templates.
        ("template", "const variable used", n, "template<class T> const int g = L(legacy::v); int check() { return g<int>; }".into()),
        ("template", "const variable unused", None, "template<class T> const int g = L(legacy::v);".into()),
        ("template", "const double variable used", y, "template<class T> const double g = L(legacy::v); int check() { return g<int>; }".into()),
        ("template", "variable used", y, "template<class T> int g = L(legacy::v); int check() { return g<int>; }".into()),
        ("template", "variable explicit instantiation", n, "template<class T> const int g = L(legacy::v); template const int g<int>;".into()),
        ("template", "dependent type int", n, "template<class T> const T g = L(legacy::v); int check() { return g<int>; }".into()),
        ("template", "dependent type double", y, "template<class T> const T g = L(legacy::v); int check() { return g<double>; }".into()),
        ("template", "member const used", n, "template<class T> struct M { static const int g = L(legacy::v); }; int check() { return M<int>::g; }".into()),
        ("template", "member const, class instantiated", None, "template<class T> struct M { static const int g = L(legacy::v); }; M<int> m;".into()),
        ("template", "member const unused", None, "template<class T> struct M { static const int g = L(legacy::v); };".into()),
        ("template", "member const outside used", n, "template<class T> struct M { static const int g; }; template<class T> const int M<T>::g = L(legacy::v); int check() { return M<int>::g; }".into()),
        ("template", "member inline const used", n, "template<class T> struct M { static inline const int g = L(legacy::v); }; int check() { return M<int>::g; }".into()),
        ("template", "member inline double used", y, "template<class T> struct M { static inline const double g = L(legacy::v); }; int check() { return M<int>::g; }".into()),
        ("template", "member constexpr used", n, "template<class T> struct M { static constexpr int g = L(legacy::v); }; int check() { return M<int>::g; }".into()),
        ("template", "static const local, explicit instantiation", n, function("", "static const int n = L(legacy::v); return n;", "template int check<int>();")),
        ("template", "static const double used", y, function("", "static const double n = L(legacy::v); return n;", INSTANTIATE)),
        ("template", "case instantiated twice", n, "template<class T> int check() { switch (9) { case L(legacy::v): return sizeof(T); } return 0; } int use() { return check<char>() + check<int>(); }".into()),
        // Constant evaluated, but neither a variable nor one of the named places.
        ("other constant", "consteval argument", None, "consteval int g(int n) { return n; } int check() { return g(L(legacy::v)); }".into()),
        ("other constant", "consteval body", None, "consteval int g() { return L(legacy::v); } int check() { return g(); }".into()),
        ("other constant", "consteval initializes int", None, "consteval int g(int n) { return n; } int check() { int n = g(L(legacy::v)); return n; }".into()),
        ("other constant", "consteval constructor", None, "struct Q { int n; consteval Q(int v) : n(v) {} }; int check() { return Q(L(legacy::v)).n; }".into()),
        ("other constant", "consteval of a constexpr", None, "constexpr int h() { return L(legacy::v); } consteval int g() { return h(); } int check() { return g(); }".into()),
        ("other constant", "consteval default argument", None, "consteval int g(int n = L(legacy::v)) { return n; } int check() { return g(); }".into()),
        ("other constant", "template argument", None, f("return fun<L(legacy::v)>();")),
        ("other constant", "template default argument", None, "template<int N = L(legacy::v)> int g() { return N; } int check() { return g(); }".into()),
        ("other constant", "noexcept specifier", None, "int check() noexcept(L(legacy::v) > 8) { return 1; }".into()),
        ("other constant", "alignas", None, "struct alignas(L(legacy::v) > 8 ? 16 : 8) M { int n; };".into()),
        ("other constant", "aligned attribute", None, "struct __attribute__((aligned(L(legacy::v) > 8 ? 16 : 8))) M { int n; };".into()),
        ("other constant", "aligned attribute on a variable", None, "__attribute__((aligned(L(legacy::v) > 8 ? 16 : 8))) int g;".into()),
        ("other constant", "alignas on a variable", None, "alignas(L(legacy::v) > 8 ? 16 : 8) int g;".into()),
        ("other constant", "explicit specifier", None, "struct M { explicit(L(legacy::v) > 8) M(int); };".into()),
        ("other constant", "requires clause", None, "template<class T> requires (L(legacy::v) > 8) int g(T) { return 1; } template<class T> int g(T) { return 2; } int check() { return g(1); }".into()),
        ("other constant", "concept", None, "template<class T> concept Q = L(legacy::v) > 8; int check() { return Q<int>; }".into()),
        ("other constant", "if constexpr", None, f("if constexpr (L(legacy::v) > 8) return 1; return 0;")),
        ("other constant", "vector_size", None, "typedef int V __attribute__((vector_size(L(legacy::v) > 8 ? 32 : 16)));".into()),
        ("other constant", "constructor priority", None, "__attribute__((constructor(L(legacy::v) + 200))) void g() {}".into()),
        ("other constant", "constant_p", None, f("return __builtin_constant_p(L(legacy::v));")),
        ("other constant", "choose shuffle", None, f("return __builtin_choose_expr(L(legacy::v) > 8, 1, 2);")),
        ("other constant", "designated index", None, f("int a[20] = {[L(legacy::v)] = 1}; return a[7];")),
        ("other constant", "const designated index", None, "extern const int g[20]; const int g[20] = {[L(legacy::v)] = 1};".into()),
        ("other constant", "asm immediate", None, f("asm(\"\" : : \"i\"(L(legacy::v))); return 0;")),
        ("other constant", "new inner braces", None, f("int *p = new int[]{L(legacy::v)}; return *p;")),
        ("other constant", "enumerator dependent on enumerator", n, f("enum { A = L(legacy::v), B }; return B;")),
        ("other constant", "enumerator from local const auto", n, f("const auto n = L(legacy::v); enum { E = n }; return E;")),
        ("other constant", "array bound deduced", None, f("int a[] = {[L(legacy::v)] = 1}; return sizeof(a);")),
        ("other constant", "case after static const", n, f("static const int n = L(legacy::v); switch (9) { case n: return 2; } return 0;")),
        ("other constant", "constinit from const", y, f("const int n = L(legacy::v); static constinit int m = n; return m;")),
        ("other constant", "double narrowing", y, f("const int n = L(legacy::v); char c{n}; return c;")),
        ("other constant", "local const captured by lambda", y, f("const int n = L(legacy::v); auto l = [] { return n; }; return l();")),
        ("other constant", "local const then static double", None, f("const int n = L(legacy::v); static const double m = n; return m;")),
    ];
    for (group, form, want, text) in rows {
        show(group, form, want, &text, &mut wrong);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Every permanent row with a text that does not change.
#[test]
fn zz_r2_each_row_with_an_unchanged_text() {
    let mut wrong = Vec::new();
    let keep = "int other; int keep() { return legacy::v; }";
    for (group, rows) in [("same", SAME), ("changes", CHANGES)] {
        for (form, body, _) in rows {
            let body = body.replace("legacy::v", "other");
            for (what, text) in [
                ("plain", format!("{keep}\nint check() {{ {body} }}")),
                ("template", function(keep, &body, INSTANTIATE)),
                ("unused", function(keep, &body, "")),
            ] {
                show(group, &format!("{form} {what} control"), Some(true), &text, &mut wrong);
            }
        }
    }
    let programs = [
        ("decl", declaration_and_dependent_rows()),
        ("variable", runtime_and_variable_clause_rows()),
        ("context", constant_context_and_template_clause_rows()),
    ];
    for (group, rows) in programs {
        for (form, _, text) in rows {
            let text = format!("{keep}\n{}", text.replace("legacy::v", "other"));
            show(group, &format!("{form} control"), Some(true), &text, &mut wrong);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The changed twin of each permanent row, with what decides it.
#[test]
fn zz_r2_findings_of_the_permanent_rows() {
    let mut wrong = Vec::new();
    for (group, rows) in [("same", SAME), ("changes", CHANGES)] {
        for (form, body, _) in rows {
            show(
                group,
                &format!("{form} plain"),
                None,
                &format!("int check() {{ {body} }}"),
                &mut wrong,
            );
            show(
                group,
                &format!("{form} template"),
                None,
                &function("", body, INSTANTIATE),
                &mut wrong,
            );
            show(group, &format!("{form} unused"), None, &function("", body, ""), &mut wrong);
        }
    }
    let programs = [
        ("decl", declaration_and_dependent_rows()),
        ("variable", runtime_and_variable_clause_rows()),
        ("context", constant_context_and_template_clause_rows()),
    ];
    for (group, rows) in programs {
        for (form, accepted, text) in rows {
            show(group, form, Some(accepted), &text, &mut wrong);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn fails(what: &str, run: impl FnOnce()) -> Option<String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(()) => {
            eprintln!("STILL PASSES {what}");
            None
        }
        Err(e) => Some(e.downcast_ref::<String>().cloned().unwrap_or_default()),
    }
}

/// Each refused row, run by the permanent runner with a text that does not
/// change, must fail its own test. So must a row that is refused as
/// indeterminate, and each row with its verdict turned.
#[test]
fn zz_r2_the_permanent_runners_can_fail() {
    let keep = "int other; int keep() { return legacy::v; }";
    let mut passes = Vec::new();
    let mut runs = 0;
    let programs = [
        declaration_and_dependent_rows(),
        runtime_and_variable_clause_rows(),
        constant_context_and_template_clause_rows(),
    ];
    for (form, accepted, text) in programs.into_iter().flatten() {
        if !accepted {
            let row =
                vec![(form, false, format!("{keep}\n{}", text.replace("legacy::v", "other")))];
            runs += 1;
            if fails(&format!("unchanged {form}"), || run_program_rows("zz-u", row)).is_none() {
                passes.push(format!("unchanged {form}"));
            }
        }
        runs += 1;
        if fails(&format!("turned {form}"), || {
            run_program_rows("zz-t", vec![(form, !accepted, text)])
        })
        .is_none()
        {
            passes.push(format!("turned {form}"));
        }
    }
    for (group, rows) in [("same", SAME), ("changes", CHANGES)] {
        for (form, body, accepted) in rows {
            runs += 1;
            let m = fails(&format!("turned {form}"), || {
                run_constant_rows(group, &[(form, body, !accepted)])
            });
            match m {
                Some(m) => eprintln!("TURNED {group} {form}: {} lines", m.lines().count()),
                None => passes.push(format!("turned {form}")),
            }
            if !accepted {
                let body: &'static str = Box::leak(
                    format!("int other = legacy::v; {}", body.replace("legacy::v", "other"))
                        .into_boxed_str(),
                );
                runs += 1;
                match fails(&format!("unchanged {form}"), || {
                    run_constant_rows(group, &[(form, body, false)])
                }) {
                    Some(m) => eprintln!("UNCHANGED {group} {form}: {m}"),
                    None => passes.push(format!("unchanged {form}")),
                }
            }
        }
    }
    let old: &[Row] = &[("object-bound", "char a[O(legacy::v)]; return sizeof(a);", false)];
    match fails("old row", || run_constant_rows("changes", old)) {
        Some(m) => eprintln!("OLD ROW {m}"),
        None => passes.push("old row".into()),
    }
    let old = vec![(
        "object bound",
        false,
        "int check() { char a[O(legacy::v)]; return sizeof(a); }".to_string(),
    )];
    match fails("old program", || run_program_rows("zz-o", old)) {
        Some(m) => eprintln!("OLD PROGRAM {m}"),
        None => passes.push("old program".into()),
    }
    eprintln!("RUNS {runs}");
    assert!(passes.is_empty(), "{passes:#?}");
}

/// More places: a call that is not a constant expression, and what reads a
/// local `const`.
#[test]
fn zz_r2_more_places() {
    let mut wrong = Vec::new();
    let f = |b: &str| format!("int check() {{ {b} }}");
    let y = Some(true);
    let n = Some(false);
    let local = |b: &str| format!("int check() {{ const int n = L(legacy::v); {b} }}");
    let rows: Vec<(&str, &str, Option<bool>, String)> = vec![
        // Not a constant expression: `constexpr`, `constinit`, an enumerator, a
        // case label and an in-class `static const int` are errors with it.
        ("object size", "static const int", y, f("static const int n = O(legacy::v); return n;")),
        ("object size", "static const double", y, f("static const double n = O(legacy::v); return n;")),
        ("object size", "static int", y, f("static int n = O(legacy::v); return n;")),
        ("object size", "namespace const int", y, "extern const int g; const int g = O(legacy::v);".into()),
        ("object size", "namespace const double", y, "extern const double g; const double g = O(legacy::v);".into()),
        ("object size", "namespace int", y, "int g = O(legacy::v);".into()),
        ("object size", "member const int", y, "struct M { static const int g; }; const int M::g = O(legacy::v);".into()),
        ("object size", "static const enum", y, "enum E { A = 0, B = 15 }; int check() { static const E n = E(O(legacy::v)); return n; }".into()),
        ("object size", "template static const used", y, function("", "static const int n = O(legacy::v); return n;", INSTANTIATE)),
        ("object size", "template static const unused", y, function("", "static const int n = O(legacy::v); return n;", "")),
        ("object size", "dependent static const used", y, function("", "static const int n = O(pick<T>(legacy::v)); return n;", INSTANTIATE)),
        ("object size", "new bound", y, "char *check() { return new char[O(legacy::v)]; }".into()),
        ("object size", "raw static const", y, "#define R(x) (__builtin_object_size(#x, 0) + 0 * sizeof(x))\nint check() { static const unsigned long n = R(legacy::v); return n; }".into()),
        ("object size", "raw namespace const", y, "#define R(x) (__builtin_object_size(#x, 0) + 0 * sizeof(x))\nextern const unsigned long g; const unsigned long g = R(legacy::v);".into()),
        ("strcmp", "static const int", n, "#define Q(x) (int(__builtin_strcmp(#x, \"d\") > 0) + 0 * int(sizeof(x)))\nint check() { static const int n = Q(legacy::v); return n; }".into()),
        ("strcmp", "static const double", y, "#define Q(x) (int(__builtin_strcmp(#x, \"d\") > 0) + 0 * int(sizeof(x)))\nint check() { static const double n = Q(legacy::v); return n; }".into()),
        ("strcmp", "constexpr", n, "#define Q(x) (int(__builtin_strcmp(#x, \"d\") > 0) + 0 * int(sizeof(x)))\nint check() { constexpr int n = Q(legacy::v); return n; }".into()),
        ("local const then", "if constexpr", n, local("if constexpr (n > 8) return 1; return 0;")),
        ("local const then", "alignas", n, local("alignas(n > 8 ? 16 : 8) int m = 1; return m;")),
        ("local const then", "bit-field width", n, local("struct M { int g : n; }; return sizeof(M);")),
        ("local const then", "class template argument", n, local("return Box<n>::value;")),
        ("local const then", "noexcept lambda", n, local("auto l = []() noexcept(n > 8) { return 1; }; return noexcept(l());")),
        ("local const then", "constexpr double", n, local("constexpr double m = n; return m;")),
        ("local const then", "bound in a lambda", n, local("auto l = [] { char a[n]; return sizeof(a); }; return l();")),
        ("local const then", "enumerator in a local class", n, local("struct M { enum { E = n }; }; return M::E;")),
        ("local const then", "decltype of an array", n, local("using A = char[n]; return sizeof(A);")),
        ("local const then", "generic lambda bound called", n, local("auto l = [](auto x) { char a[n]; return sizeof(a) + x; }; return l(1);")),
        ("local const then", "consteval argument", n, format!("consteval int g(int n) {{ return n; }}\n{}", local("return g(n);"))),
        ("local const then", "initializer list size", n, local("int a[] = {[n] = 1}; return sizeof(a);")),
        ("local const then", "static_assert of the exact value in both", y, local("static_assert(n == 9 || n == 7); return 0;")),
        ("static const", "in a constexpr function", None, "int check() { auto l = [] { static const int n = L(legacy::v); return &n; }; return *l(); }".into()),
        ("static const", "in an inline function", n, "inline int check() { static const int n = L(legacy::v); return n; }".into()),
        ("static const", "in a member function", n, "struct M { int f() { static const int n = L(legacy::v); return n; } };".into()),
        ("static const", "conditional run time arm", y, "int r(); int check() { static const int n = r() ? L(legacy::v) : 1; return n; }".into()),
        ("static const", "comma", y, "int r(); int check() { static const int n = (r(), L(legacy::v)); return n; }".into()),
        ("static const", "const cast", n, f("static const int n = static_cast<const long>(L(legacy::v)); return n;")),
        ("static const", "value the same", y, f("static const bool n = L(legacy::v) > 3; return n;")),
        ("constexpr", "value the same", y, f("constexpr bool n = L(legacy::v) > 3; return n;")),
        ("static const", "enum with class alias", n, "enum class E { A }; using CE = const E; CE g = E(L(legacy::v)); int check() { return int(g); }".into()),
    ];
    for (group, form, want, text) in rows {
        show(group, form, want, &text, &mut wrong);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn accepted_program_rows() -> Vec<ProgramRow> {
    [
        declaration_and_dependent_rows(),
        runtime_and_variable_clause_rows(),
        constant_context_and_template_clause_rows(),
    ]
    .into_iter()
    .flatten()
    .filter(|r| r.1)
    .collect()
}

/// The accepted program rows of the permanent tests in one unit, each in a
/// namespace of its own.
#[test]
fn zz_r2_accepted_rows_side_by_side() {
    let rows = accepted_program_rows();
    let text: String = rows
        .iter()
        .enumerate()
        .map(|(i, r)| format!("namespace form_{i}_x {{\n{}\n}}\n", r.2))
        .collect();
    for flags in [&[][..], &[CXX23]] {
        let v = verify_case("zz-side", &format!("{PRELUDE}\n{text}"), flags);
        assert_eq!(kind(&v), VerdictKind::Verified, "{:?}", v.verdict);
        assert_eq!(counter(&v, UNWITNESSED_STRINGS), None);
        let notes = v.relaxed.iter().flatten().filter(|n| n.strings > 0).count();
        assert!(notes >= rows.len(), "{notes} of {}", rows.len());
    }
}

/// The same rows, a unit for each: for the cost alone.
#[test]
fn zz_r2_accepted_rows_one_by_one() {
    run_program_rows("zz-one", accepted_program_rows());
}
