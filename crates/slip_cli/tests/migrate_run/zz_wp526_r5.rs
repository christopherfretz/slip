//! Probes: which programs with a changed string the three modes publish.
use super::wp571_split::migrate_values;
use super::*;

const MODES: [(&str, &[&str]); 3] =
    [("engine", &["--judged-control"]), ("ladders", &["--site-ladders"]), ("ordinary", &[])];
const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

fn program(prelude: &str, body: &str, main: &str) -> String {
    format!(
        "namespace legacy {{ struct S {{ const char *p; S(const char *q) : p(q) {{}} }}; }}
template <class HE> int hw(legacy::S s) {{ return s.p[0]; }}
constexpr int len(const char *s) {{ int n = 0; while (*s++) ++n; return n; }}
{prelude}
template <class T> struct P {{ int k = 0; {body} }};
int main() {{ {main} }}
"
    )
}

/// `mode standard: stop, string changed, alias, value before and after`.
fn row(name: &str, source: &str, standard: &str, mode: (&str, &[&str])) -> String {
    let tag = format!("zz526r5-{name}-{}-{standard}", mode.0);
    let (run, [before, after]) = migrate_values(standard, &tag, source, &[], "", mode.1, None);
    let stop = get_str(&run.summary, "stop_reason").unwrap().to_owned();
    let changed = run.patch.contains("acme::S(\"123\")");
    let alias = run.patch.contains("using ::acme::S;");
    let empty = run.patch.is_empty();
    let line = format!(
        "{} stop={stop} published={} changed={changed} alias={alias} {}->{}",
        mode.0, !empty, before.0, after.0
    );
    println!("ROW {name} {standard} {line}");
    line
}

const E: &str = "hw<T>(legacy::S(\"123\"))";

fn right_forms() -> Vec<(&'static str, String, String)> {
    let one = "#define ONE(x) rep(#x, x)\n";
    let plain = "int rep(const char *, int x) { return x; }\n";
    let run = format!("int run() {{ return ONE({E}); }}");
    let f = |prelude: &str| format!("{prelude}{one}");
    vec![
        ("this", String::new() + "#define ONE(x) this->rep(#x, x)\n", format!("int rep(const char *, int x) {{ return x; }} {run}")),
        ("object", "struct F { int rep(const char *, int x) { return x; } };\ntemplate <class T> struct G { using type = F; };\n#define ONE(x) typename G<T>::type().rep(#x, x)\n".into(), run.clone()),
        ("lambda", f(plain), format!("int run() {{ return [&] {{ return ONE({E}); }}(); }}")),
        ("range-for", f(plain), format!("int run() {{ int a[1] = {{}}; int r = 0; for (int i : a) r = i + ONE({E}); return r; }}")),
        ("static-local", f(plain), format!("int run() {{ static int r = ONE({E}); return r; }}")),
        ("default-argument", f(plain), format!("int in(int v = ONE({E})) {{ return v; }} int run() {{ return in(); }}")),
        ("pack", f("template <class... A> int rep(const char *, A... a) { return (a + ...); }\n"), run.clone()),
        ("constexpr-callee", f("constexpr int rep(const char *, int x) { return x; }\n"), run.clone()),
        ("specialized", f("template <class V> int rep(const char *, V x);\ntemplate <> int rep<int>(const char *, int x) { return x; }\n"), run.clone()),
        ("friend", f("int rep(const char *, int x);\nstruct W { friend int rep(const char *, int); };\nint rep(const char *, int x) { return x; }\n"), run.clone()),
    ]
}

#[test]
fn zz_wp526_r5_right_forms() {
    for (name, prelude, body) in right_forms() {
        let source = program(&prelude, &body, "return P<int>().run();");
        for standard in STANDARDS {
            for mode in MODES {
                let line = row(name, &source, standard, mode);
                assert!(line.ends_with("49->49"), "{name}: {line}");
            }
        }
    }
}

/// The text of the limit says "a use in a lambda": a pattern alone.
#[test]
fn zz_wp526_r5_alone() {
    let prelude = "int rep(const char *, int x) { return x; }\n#define ONE(x) rep(#x, x)\n";
    for (name, body) in [
        ("alone-lambda", format!("int run() {{ return [&] {{ return ONE({E}); }}(); }}")),
        ("alone-plain", format!("int run() {{ return ONE({E}); }}")),
    ] {
        let source = program(prelude, &body, "return 5;");
        for mode in MODES {
            row(name, &source, "c++20", mode);
        }
    }
}

/// The value of a constant follows the string.
#[test]
fn zz_wp526_r5_constants() {
    let x = E;
    for (name, prelude, body) in [
        ("constexpr-variable", "#define ONE(x) constexpr int e = len(#x); return e + 0 * (x)", ""),
        ("array-bound", "#define ONE(x) char a[len(#x)]; return int(sizeof(a)) + 0 * (x)", ""),
        ("template-argument", "template <int N> struct B { enum { v = N }; };\n#define ONE(x) return B<len(#x)>::v + 0 * (x)", ""),
        ("case-label", "#define ONE(x) switch (23) { case len(#x): return 23 + 0 * (x); } return 21", ""),
        ("if-constexpr", "#define ONE(x) if constexpr (len(#x) == 23) return 23 + 0 * (x); return 21", ""),
        ("enumerator-class", "#define ONE(x) enum class M { E = len(#x) }; return int(M::E) + 0 * (x)", ""),
        ("noexcept", "template <int N> void g() noexcept(N == 23) {}\n#define ONE(x) return (noexcept(g<len(#x)>()) ? 23 : 21) + 0 * (x)", ""),
        ("static-constexpr", "#define ONE(x) static constexpr int e = len(#x); return e + 0 * (x)", ""),
    ] {
        let _ = body;
        let source = program(prelude, &format!("int run() {{ ONE({x}); }}"), "return P<int>().run();");
        for standard in STANDARDS {
            for mode in MODES {
                let line = row(name, &source, standard, mode);
                if mode.0 != "ordinary" {
                    assert!(line.contains("changed=false"), "WRONG {name} {standard}: {line}");
                }
            }
        }
    }
}

/// "befriended callee": which friends cost the move.
#[test]
fn zz_wp526_r5_friends() {
    let run = format!("int run() {{ return ONE({E}); }}");
    for (name, prelude) in [
        ("fr-plain", "int rep(const char *, int x);\nstruct W { friend int rep(const char *, int); };\nint rep(const char *, int x) { return x; }\n#define ONE(x) rep(#x, x)"),
        ("fr-defined", "struct W { friend int rep(const char *, int x) { return x; } };\nint rep(const char *, int);\n#define ONE(x) rep(#x, x)"),
        ("fr-static-member", "struct Q { static int rep(const char *, int x) { return x; } };\nstruct W { friend int Q::rep(const char *, int); };\n#define ONE(x) Q::rep(#x, x)"),
        ("fr-static-template", "struct Q { template <class V> static int rep(const char *, V x) { return x; } };\nstruct W { template <class V> friend int Q::rep(const char *, V); };\n#define ONE(x) Q::rep(#x, x)"),
        ("fr-static-specialization", "struct Q { template <class V> static int rep(const char *, V x) { return x; } };\nstruct W { friend int Q::rep<int>(const char *, int); };\n#define ONE(x) Q::rep(#x, x)"),
        ("fr-static-none", "struct Q { template <class V> static int rep(const char *, V x) { return x; } };\n#define ONE(x) Q::rep(#x, x)"),
    ] {
        let source = program(prelude, &run, "return P<int>().run();");
        for mode in MODES {
            row(name, &source, "c++23", mode);
        }
    }
}
