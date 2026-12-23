//! Each clause of the constant-expression sentences of `spec/verify.md`, both
//! sides, printed with the findings that decide.
use super::*;

fn show(group: &str, form: &str, want: Option<bool>, text: &str, wrong: &mut Vec<String>) {
    for flags in [&[][..], &[CXX23]] {
        let v = verify_case("zz-clause", &format!("{PRELUDE}\n{text}"), flags);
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
        let std = if flags.is_empty() { 20 } else { 23 };
        let mark = if want.is_some_and(|w| w != got) { "DIFFERS" } else { "ok" };
        eprintln!("ROW {mark} {group} | {form} | {std} | accepted={got} notes={notes} listed={listed:?} | {found:?}");
        if mark == "DIFFERS" {
            wrong.push(format!("{group} {form} {std}: {got}"));
        }
    }
}

/// The rows of the permanent tests, with the finding of each.
#[test]
fn zz_clause_findings_of_the_permanent_rows() {
    let mut wrong = Vec::new();
    for (group, rows) in [("same", SAME), ("changes", CHANGES)] {
        for (form, body, _) in rows {
            show(group, &format!("{form} plain"), None, &format!("int check() {{ {body} }}"), &mut wrong);
            show(group, &format!("{form} template"), None, &function("", body, INSTANTIATE), &mut wrong);
            show(group, &format!("{form} unused"), None, &function("", body, ""), &mut wrong);
        }
    }
    for (form, accepted, text) in declaration_and_dependent_rows() {
        show("decl", form, Some(accepted), &text, &mut wrong);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Other programs of each clause.
#[test]
fn zz_clause_more_programs() {
    let mut wrong = Vec::new();
    let f = |b: &str| format!("int check() {{ {b} }}");
    let s = "struct S { int n; };\n";
    let rows: Vec<(&str, &str, Option<bool>, String)> = vec![
        // Evaluated at run time.
        ("run-time", "return", Some(true), f("return L(legacy::v);")),
        ("run-time", "argument", Some(true), "int g(int); int check() { return g(L(legacy::v)); }".into()),
        ("run-time", "assign", Some(true), f("int n; n = L(legacy::v); return n;")),
        ("run-time", "condition", Some(true), f("if (L(legacy::v) > 8) return 1; return 0;")),
        ("run-time", "switch condition", Some(true), f("switch (L(legacy::v)) { case 9: return 2; } return 0;")),
        ("run-time", "default argument", Some(true), "int g(int n = L(legacy::v)) { return n; } int check() { return g(); }".into()),
        ("run-time", "member initializer", Some(true), "struct M { int n = L(legacy::v); }; int check() { return M().n; }".into()),
        ("run-time", "constexpr function body", Some(true), "constexpr int g() { return L(legacy::v); } int check() { return g(); }".into()),
        ("run-time", "constexpr function used in constexpr", Some(false), "constexpr int g() { return L(legacy::v); } int check() { constexpr int n = g(); return n; }".into()),
        // A local const that is not static.
        ("local const", "long", Some(true), f("const long n = L(legacy::v); return n;")),
        ("local const", "bool", Some(true), f("const bool n = L(legacy::v) > 8; return n;")),
        ("local const", "double", Some(true), f("const double n = L(legacy::v); return n;")),
        ("local const", "auto", Some(true), f("const auto n = L(legacy::v); return n;")),
        ("local const", "braces", Some(true), f("const int n{L(legacy::v)}; return n;")),
        ("local const", "volatile", Some(true), f("const volatile int n = L(legacy::v); return n;")),
        ("local const", "struct", Some(true), format!("{s}{}", f("const S n{L(legacy::v)}; return n.n;"))),
        ("local const", "reference", Some(true), f("const int &n = L(legacy::v); return n;")),
        ("local const", "array", Some(true), f("const int n[1] = {L(legacy::v)}; return n[0];")),
        ("local const", "thread_local", None, f("thread_local const int n = L(legacy::v); return n;")),
        ("local const", "lambda", Some(true), f("auto l = [] { const int n = L(legacy::v); return n; }; return l();")),
        ("local const", "then case", Some(false), f("const int n = L(legacy::v); switch (9) { case n: return 2; } return 0;")),
        ("local const", "then enumerator", Some(false), f("const int n = L(legacy::v); enum { E = n }; return E;")),
        ("local const", "then constexpr", Some(false), f("const int n = L(legacy::v); constexpr int m = n; return m;")),
        ("local const", "then static_assert", Some(true), f("const int n = L(legacy::v); static_assert(n > 3); return 0;")),
        ("local const", "then template argument", Some(false), f("const int n = L(legacy::v); return fun<n>();")),
        ("local const", "then static const", Some(false), f("const int n = L(legacy::v); static const int m = n; return m;")),
        // constinit that is not const.
        ("constinit", "static local double", Some(true), f("static constinit double n = L(legacy::v); return n;")),
        ("constinit", "thread_local local", Some(true), f("thread_local constinit int n = L(legacy::v); return n;")),
        ("constinit", "namespace static", Some(true), "static constinit int g = L(legacy::v); int check() { return g; }".into()),
        ("constinit", "namespace thread_local", Some(true), "thread_local constinit int g = L(legacy::v);".into()),
        ("constinit", "inline", Some(true), "inline constinit int g = L(legacy::v);".into()),
        ("constinit", "class member", Some(true), "struct M { static inline constinit int g = L(legacy::v); };".into()),
        ("constinit", "struct", Some(true), format!("{s}constinit S g{{L(legacy::v)}};")),
        ("constinit", "array", Some(true), "constinit int g[1] = {L(legacy::v)};".into()),
        ("constinit", "template static member used", Some(true), "template<class T> struct M { static constinit int g; }; template<class T> constinit int M<T>::g = L(legacy::v); int check() { return M<int>::g; }".into()),
        ("constinit const", "namespace", Some(false), "extern const int g; constinit const int g = L(legacy::v);".into()),
        ("constinit const", "namespace double", Some(false), "extern const double g; constinit const double g = L(legacy::v);".into()),
        ("constinit const", "namespace struct", Some(false), format!("{s}extern const S g; constinit const S g{{L(legacy::v)}};")),
        ("constinit const", "local double", Some(false), f("static constinit const double n = L(legacy::v); return n;")),
        ("constinit const", "local struct", Some(false), format!("{s}{}", f("static constinit const S n{L(legacy::v)}; return n.n;"))),
        ("constinit const", "local thread_local", Some(false), f("thread_local constinit const int n = L(legacy::v); return n;")),
        // static const locals.
        ("static const", "bool", Some(false), f("static const bool n = L(legacy::v) > 8; return n;")),
        ("static const", "double", None, f("static const double n = L(legacy::v); return n;")),
        ("static const", "struct", None, format!("{s}{}", f("static const S n{L(legacy::v)}; return n.n;"))),
        ("static const", "namespace double", None, "extern const double g; const double g = L(legacy::v);".into()),
        ("static const", "namespace struct", None, format!("{s}extern const S g; const S g{{L(legacy::v)}};")),
        ("static const", "volatile", None, f("static const volatile int n = L(legacy::v); return n;")),
        // Enumerator.
        ("enumerator", "scoped", Some(false), f("enum class X { E = L(legacy::v) }; return int(X::E);")),
        ("enumerator", "fixed type", Some(false), f("enum X : long { E = L(legacy::v) }; return E;")),
        ("enumerator", "part", Some(false), f("enum { E = L(legacy::v) + 1 }; return E;")),
        ("enumerator", "conditional", Some(false), f("enum { E = L(legacy::v) > 8 }; return E;")),
        ("enumerator", "class", Some(false), "struct M { enum { E = L(legacy::v) }; };".into()),
        // Case label.
        ("case", "part", Some(false), f("switch (9) { case L(legacy::v) + 1: return 2; } return 0;")),
        ("case", "conditional", Some(false), f("switch (1) { case L(legacy::v) > 8: return 2; } return 0;")),
        ("case", "range", Some(false), f("switch (9) { case L(legacy::v) ... 20: return 2; } return 0;")),
        // Array bound.
        ("bound", "member", Some(false), "struct M { char a[L(legacy::v)]; };".into()),
        ("bound", "namespace", Some(false), "char g[L(legacy::v)];".into()),
        ("bound", "alias", Some(false), f("using A = char[L(legacy::v)]; return sizeof(A);")),
        ("bound", "parameter reference", Some(false), "int check(char (&a)[L(legacy::v)]) { return sizeof(a); }".into()),
        ("bound", "parameter", None, "int check(char a[L(legacy::v)]) { return sizeof(a); }".into()),
        ("bound", "inner new", Some(false), f("char (*p)[L(legacy::v)] = new char[2][L(legacy::v)]; return sizeof(*p);")),
        ("bound", "inner new alone", Some(false), "auto check() { return new char[2][L(legacy::v)]; }".into()),
        ("bound", "sizeof type", Some(false), f("return sizeof(char[L(legacy::v)]);")),
        // A constexpr variable.
        ("constexpr", "bool", Some(false), f("constexpr bool n = L(legacy::v) > 8; return n;")),
        ("constexpr", "double", Some(false), f("constexpr double n = L(legacy::v); return n;")),
        ("constexpr", "struct", Some(false), format!("{s}{}", f("constexpr S n{L(legacy::v)}; return n.n;"))),
        ("constexpr", "array", Some(false), f("constexpr int n[1] = {L(legacy::v)}; return n[0];")),
        ("constexpr", "inline", Some(false), "inline constexpr int g = L(legacy::v);".into()),
        ("constexpr", "member", Some(false), "struct M { static constexpr int g = L(legacy::v); };".into()),
        ("constexpr", "member struct", Some(false), format!("{s}struct M {{ static constexpr S g{{L(legacy::v)}}; }};")),
        ("constexpr", "thread_local", Some(false), f("thread_local constexpr int n = L(legacy::v); return n;")),
        ("constexpr", "in a lambda", Some(false), f("auto l = [] { constexpr int n = L(legacy::v); return n; }; return l();")),
        // Templates.
        ("template", "variable used", Some(false), "template<class T> constexpr int g = L(legacy::v); int check() { return g<int>; }".into()),
        ("template", "variable unused", None, "template<class T> constexpr int g = L(legacy::v);".into()),
        ("template", "variable dependent used", Some(false), "template<class T> constexpr int g = L(pick<T>(legacy::v)); int check() { return g<int>; }".into()),
        ("template", "variable dependent unused", None, "template<class T> constexpr int g = L(pick<T>(legacy::v));".into()),
        ("template", "two instantiations, one value changes", Some(false),
            "template<class T> int check() { enum { E = sizeof(T) > 1 ? L(legacy::v) : 0 }; return E; } int use() { return check<char>() + check<int>(); }".into()),
        ("template", "one instantiation, value the same", None,
            "template<class T> int check() { enum { E = sizeof(T) > 1 ? L(legacy::v) : 0 }; return E; } int use() { return check<char>(); }".into()),
        ("template", "class instantiated, member body not", None,
            "template<class T> struct C { int f() { enum { E = L(legacy::v) }; return E; } }; C<int> c;".into()),
        ("template", "class instantiated, member body too", Some(false),
            "template<class T> struct C { int f() { enum { E = L(legacy::v) }; return E; } }; int use() { return C<int>().f(); }".into()),
        ("template", "generic lambda called", Some(false), f("auto l = [](auto x) { enum { E = L(legacy::v) }; return E + x; }; return l(1);")),
        ("template", "generic lambda not called", None, f("auto l = [](auto x) { enum { E = L(legacy::v) }; return E + x; }; (void)l; return 1;")),
        ("template", "discarded in the instantiation", None,
            "template<class T> int check() { if constexpr (sizeof(T) > 99) { enum { E = L(legacy::v) }; return E; } return 0; } int use() { return check<int>(); }".into()),
        ("template", "dependent static const used", Some(false), function("", "static const int n = L(pick<T>(legacy::v)); return n;", INSTANTIATE)),
        ("template", "dependent static const unused", None, function("", "static const int n = L(pick<T>(legacy::v)); return n;", "")),
        ("template", "dependent local const used", Some(true), function("", "const int n = L(pick<T>(legacy::v)); return n;", INSTANTIATE)),
        ("template", "dependent constinit used", Some(true), function("", "static constinit int n = L(pick<T>(legacy::v)); return n;", INSTANTIATE)),
        ("template", "scoped enumerator unused", None, function("", "enum class X { E = L(legacy::v) }; return int(X::E);", "")),
        ("template", "explicit specialization", Some(false), "template<class T> int check(); template<> int check<int>() { enum { E = L(legacy::v) }; return E; }".into()),
    ];
    for (group, form, want, text) in rows {
        show(group, form, want, &text, &mut wrong);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Each row again with a text that does not change: the edit is elsewhere in
/// the unit. A row refused here is refused for another reason than its value.
#[test]
fn zz_clause_each_row_with_an_unchanged_text() {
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
    for (form, _, text) in declaration_and_dependent_rows() {
        let text = format!("{keep}\n{}", text.replace("legacy::v", "other"));
        show("decl", &format!("{form} control"), Some(true), &text, &mut wrong);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
