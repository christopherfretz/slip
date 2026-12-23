//! Probe: every place a body of a local class or of a lambda can stand in,
//! against the moved function of [`super::MEMBER`] and [`super::COPIED`]. Each
//! program is built and run in both images, then verified alone.

use super::*;

/// `MEMBER` whose constructors are `constexpr`.
fn member() -> String {
    MEMBER
        .replace("> M() : v(7)", "> constexpr M() : v(7)")
        .replace("M(A...) : v(50)", "constexpr M(A...) : v(50)")
        .replace("M(const M&) = default;", "constexpr M(const M&) = default; constexpr M(M&&) = default;")
}

/// `M()` is no constructor at all after the move, or one that can throw.
const GONE: &str = "\
namespace target { struct E { }; template<class T> char f(const T&, long); template<class T> char f(const T&, unsigned); }
struct M {
    int v;
    template<class U = target::E, class V = decltype(f(U{}, 0))> M() noexcept : v(7) { }
    template<class... A> M(A...) noexcept(false) : v(50) { }
    M(const M&) = default;
};
inline int u0() { M m; return m.v; }
namespace target { template<class T> char f(const T&, int); }
inline int u4() { M m; return m.v; }
";

fn value(standard: &str, work: &Scratch, side: &str) -> Result<i32, String> {
    let (source, exe) = (work.join(side).join("a.cpp"), work.join(format!("{side}.out")));
    let mut clang = oracle::oracle().link();
    clang.env("TMPDIR", &**work).arg("-w").arg(format!("-std={standard}")).arg("-o").arg(&exe);
    let built = clang.arg(&source).output().unwrap();
    if !built.status.success() {
        let e = String::from_utf8_lossy(&built.stderr);
        return Err(e.lines().find(|l| l.contains("error")).unwrap_or("?").to_owned());
    }
    Ok(proc::built(&exe).status().unwrap().code().unwrap_or(-1))
}

fn one(standard: &str, tag: &str, head: &str, uses: &str) -> String {
    let mut out = String::new();
    for right in [false, true] {
        let moved = if right { "char f(target::E&&, long, int);" } else { "char f(target::E&&, long);" };
        let [pre, post] = ["old", "target"].map(|name| {
            format!("{head}namespace {name} {{ {moved} }}\n{uses}\nint main() {{ return g(); }}\n")
        });
        let t = format!("zz-{tag}-{}-{}", &standard[3..], if right { "right" } else { "wrong" });
        let work = written(&t, &pre, &post);
        let (a, b) = (value(standard, &work, "pre"), value(standard, &work, "post"));
        let (a, b) = match (a, b) {
            (Ok(a), Ok(b)) => (a, b),
            (a, b) => {
                out += &format!("NOBUILD {standard} {tag} right={right}: {a:?} {b:?}\n");
                continue;
            }
        };
        let r = std::panic::catch_unwind(|| compared(standard, &t, &rule(false), &work));
        let Ok(r) = r else {
            out += &format!("PANIC {standard} {tag} right={right} {a}->{b}\n");
            continue;
        };
        let ok = r.accepted() || r.tier.0 != 0;
        let word = match (a == b, ok) {
            (false, true) => "HOLE",
            (false, false) => "refused",
            (true, true) => "accepted",
            (true, false) => if right { "LOSS" } else { "same-refused" },
        };
        out += &format!("{word} {standard} {tag} right={right} {a}->{b} {:?} {:?}\n    {:?} {:?}\n", r.verdict, r.states, r.findings, r.causes);
    }
    out
}

fn places() -> Vec<(String, String, &'static str)> {
    let mut out = Vec::new();
    let bodies = [
        ("dflt", "struct L { M m; constexpr L() = default; }; L l; return l.m.v;"),
        ("impl", "struct L { M m; }; L l; return l.m.v;"),
        ("nsdmi", "struct L { int x = M().v; }; L l; return l.x;"),
    ];
    let places = [
        ("default-arg", "int h(int x = #) { return x; }\nint g() { return h(); }"),
        ("default-arg-local", "int g() { struct Q { int h(int x = #) { return x; } }; return Q().h(); }"),
        ("default-arg-template", "template<class T> int h(T, int x = #) { return x; }\nint g() { return h(1); }"),
        ("default-arg-member-template", "template<class T> struct S { template<class U> int h(U, int x = #) { return x; } };\nint g() { return S<int>().h(1); }"),
        ("default-arg-friend", "struct S { friend int h(S, int x = #) { return x; } };\nint g() { return h(S()); }"),
        ("default-arg-friend-t", "template<class T> struct S { friend int h(S, int x = #) { return x; } };\nint g() { return h(S<int>()); }"),
        ("nsdmi", "struct S { int x = #; };\nint g() { return S{}.x; }"),
        ("nsdmi-t", "template<class T> struct S { int x = #; };\nint g() { return S<int>{}.x; }"),
        ("nsdmi-local-t", "template<class T> int h() { struct S { int x = #; }; return S().x; }\nint g() { return h<int>(); }"),
        ("ctor-init", "struct S { int x; S() : x(#) { } };\nint g() { return S{}.x; }"),
        ("ctor-init-t", "template<class T> struct S { int x; S() : x(#) { } };\nint g() { return S<int>{}.x; }"),
        ("ctor-deleg", "struct S { int x; S(int i) : x(i) { } S() : S(#) { } };\nint g() { return S{}.x; }"),
        ("enumerator", "enum X { a = # };\nint g() { return a; }"),
        ("enumerator-local", "int g() { enum X { a = # }; return a; }"),
        ("enumerator-t", "template<class T> struct S { enum X { a = # }; };\nint g() { return S<int>::a; }"),
        ("enum-scoped", "enum class X : int; enum class X : int { a = # };\nint g() { return (int)X::a; }"),
        ("var-t", "template<class T> int n = #;\nint g() { return n<int>; }"),
        ("var-t-constexpr", "template<class T> constexpr int n = #;\nint g() { return n<int>; }"),
        ("var-t-partial", "template<class T> int n = 1; template<class T> int n<T*> = #;\nint g() { return n<int*>; }"),
        ("var-t-full", "template<class T> int n = 1; template<> int n<int> = #;\nint g() { return n<int>; }"),
        ("static-member", "struct S { static inline int n = #; };\nint g() { return S::n; }"),
        ("static-member-const", "struct S { static constexpr int n = #; };\nint g() { return S::n; }"),
        ("static-member-t", "template<class T> struct S { static inline int n = #; };\nint g() { return S<int>::n; }"),
        ("static-member-out-t", "template<class T> struct S { static int n; }; template<class T> int S<T>::n = #;\nint g() { return S<int>::n; }"),
        ("static-member-full", "template<class T> struct S { static int n; }; template<> int S<int>::n = #;\nint g() { return S<int>::n; }"),
        ("static-local", "int g() { static int n = #; return n; }"),
        ("thread-local", "thread_local int n = #;\nint g() { return n; }"),
        ("noexcept", "void e() noexcept(# == 7) { }\nint g() { return noexcept(e()) ? 7 : 50; }"),
        ("noexcept-t", "template<class T> void e(T) noexcept(# == 7) { }\nint g() { return noexcept(e(1)) ? 7 : 50; }"),
        ("noexcept-member", "struct S { void e() noexcept(# == 7) { } };\nint g() { return noexcept(S().e()) ? 7 : 50; }"),
        ("if-constexpr", "int g() { if constexpr (# == 7) return 7; else return 50; }"),
        ("if-init", "int g() { if (int k = #; k) return k; return 1; }"),
        ("switch-case", "int g() { switch (7) { case #: return 7; default: return 50; } }"),
        ("while-cond", "int g() { while (int k = #) return k; return 1; }"),
        ("range-for", "int g() { for (int k : {#}) return k; return 1; }"),
        ("binding", "struct P { int a, b; };\nint g() { auto [a, b] = P{#, 1}; return a; }"),
        ("capture", "int g() { return [v = #] { return v; }(); }"),
        ("capture-nested", "int g() { return [v = [w = #] { return w; }()] { return v; }(); }"),
        ("array-bound", "int g() { char b[(#)]; return sizeof(b); }"),
        ("array-bound-field", "struct S { char b[(#)]; };\nint g() { return sizeof(S); }"),
        ("array-bound-t", "template<class T> int h() { T b[(#)]; return sizeof(b); }\nint g() { return h<char>(); }"),
        ("array-bound-field-t", "template<class T> struct S { T b[(#)]; };\nint g() { return sizeof(S<char>); }"),
        ("array-bound-var-t", "template<class T> T b[(#)];\nint g() { return sizeof(b<char>); }"),
        ("array-bound-param", "int h(char (*p)[(#)]) { return sizeof(*p); }\nint g() { return h(nullptr); }"),
        ("array-bound-new", "int g() { auto p = new char[1][(#)]; return sizeof(*p); }"),
        ("array-bound-if", "int g() { using A = char[(#) == 7 ? 7 : 50]; return sizeof(A); }"),
        ("array-bound-arg", "template<class T> struct Z { static int go() { return sizeof(T); } };\nint g() { return Z<char[(#)]>::go(); }"),
        ("array-bound-spec", "template<class T> struct Z { static int go() { return 50; } }; template<> struct Z<char[7]> { static int go() { return 7; } };\nint g() { return Z<char[(#)]>::go(); }"),
        ("array-bound-call", "int k(char (&)[7]) { return 7; } int k(char (&)[50]) { return 50; }\nint g() { char b[(#)]; return k(b); }"),
        ("array-bound-lambda", "int g() { return [] { char b[(#)]; return (int)sizeof(b); }(); }"),
        ("bitfield", "struct S { int a : (# == 7 ? 7 : 3); };\nint g() { S s{}; s.a = 5; return s.a == 5 ? 7 : 50; }"),
        ("alignas", "int g() { alignas(# == 7 ? 8 : 64) char k[1]; return alignof(k) == 8 ? 7 : 50; }"),
        ("alignas-class", "struct alignas(# == 7 ? 8 : 64) K { };\nint g() { return alignof(K) == 8 ? 7 : 50; }"),
        ("alignas-class-t", "template<class T> struct alignas(# == 7 ? 8 : 64) K { };\nint g() { return alignof(K<int>) == 8 ? 7 : 50; }"),
        ("aligned-attr", "struct __attribute__((aligned(# == 7 ? 8 : 64))) K { };\nint g() { return alignof(K) == 8 ? 7 : 50; }"),
        ("aligned-attr-typedef", "typedef int K __attribute__((aligned(# == 7 ? 8 : 64)));\nint g() { return alignof(K) == 8 ? 7 : 50; }"),
        ("vector-attr", "typedef char K __attribute__((vector_size(# == 7 ? 8 : 64)));\nint g() { return sizeof(K) == 8 ? 7 : 50; }"),
        ("enable-if", "int q(int) __attribute__((enable_if(# == 7, \"\"))) { return 7; } int q(long) { return 50; }\nint g() { return q(1); }"),
        ("enable-if-t", "template<class T> int q(T) __attribute__((enable_if(# == 7, \"\"))) { return 7; } template<class T> int q(T, int = 0) { return 50; }\nint g() { return q(1); }"),
        ("diagnose", "int q(int) __attribute__((assume_aligned(# == 7 ? 8 : 16)));\nint g() { return #; }"),
        ("ctor-priority", "int out = 1;\n__attribute__((constructor(# + 200))) void a() { out = out == 1 ? 7 : out; }\n__attribute__((constructor(220))) void b() { out = out == 1 ? 50 : out; }\nint g() { return out; }"),
        ("offsetof", "struct Z { char c[64]; };\nint g() { return __builtin_offsetof(Z, c[#]); }"),
        ("choose", "int g() { return __builtin_choose_expr(1, #, 3); }"),
        ("generic-sel", "int g() { return _Generic(1, int: #, default: 3); }"),
        ("stmt-expr", "int g() { return ({ int k = #; k; }); }"),
        ("stmt-expr-file", "int g() { return ({ struct Q { M m; Q() = default; }; Q q; q.m.v; }); }"),
        ("cond", "int g() { return true ? # : 3; }"),
        ("throw", "int g() { try { throw #; } catch (int i) { return i; } }"),
        ("block-extern", "int later(int);\nint g() { int later(int = #); return later(); }\nint later(int x) { return x; }"),
        ("func-try", "int out;\nstruct S { S() try { throw 1; } catch (int) { out = #; } };\nint g() { try { S s; } catch (int) { } return out; }"),
        ("dtor", "int out;\nstruct S { ~S() { out = #; } };\nint g() { { S s; } return out; }"),
        ("conv", "struct S { operator int() { return #; } };\nint g() { return S(); }"),
        ("friend", "struct S { friend int h(S) { return #; } };\nint g() { return h(S()); }"),
        ("friend-t", "template<class T> struct S { friend int h(S) { return #; } };\nint g() { return h(S<int>()); }"),
        ("extern-c", "extern \"C\" int h() { return #; }\nint g() { return h(); }"),
        ("unnamed-ns", "namespace { int h() { return #; } }\nint g() { return h(); }"),
        ("explicit-inst", "template<class T> int h() { return #; }\ntemplate int h<int>();\nint g() { return h<int>(); }"),
        ("explicit-spec", "template<class T> int h() { return 1; }\ntemplate<> int h<int>() { return #; }\nint g() { return h<int>(); }"),
        ("generic-lambda", "int g() { return [](auto x) { return #; }(1); }"),
        ("generic-lambda-2", "int g() { return [](auto x) { return [](auto y) { return #; }(x); }(1); }"),
        ("lambda-default", "int g() { return [](int x = #) { return x; }(); }"),
        ("generic-lambda-default", "int g() { return [](auto y, int x = #) { return x; }(1); }"),
        ("local-in-lambda-nsdmi", "int g() { struct Q { int x = #; }; return Q().x; }"),
        ("ctad", "template<class T> struct Q { T v; Q(T t, int x = #) : v(x) { } };\nint g() { Q q(1); return q.v; }"),
        ("asm-operand", "int g() { int r = #; asm(\"\" : \"+r\"(r)); return r; }"),
        ("template-arg", "template<int N> int c() { return N; }\nint g() { return c<#>(); }"),
        ("template-arg-default", "template<int N = #> int c() { return N; }\nint g() { return c<>(); }"),
        ("template-arg-default-class", "template<int N = #> struct Q { static int c() { return N; } };\nint g() { return Q<>::c(); }"),
        ("explicit", "struct S { int v; explicit(# == 7) S(int) : v(50) { } S(long) : v(7) { } };\nint g() { S s = 0; return s.v; }"),
        ("requires", "int g() { return requires { requires # == 7; } ? 7 : 50; }"),
        ("concept", "template<class T> concept C = # == 7;\nint g() { return C<int> ? 7 : 50; }"),
        ("concept-overload", "template<class T> concept C = # == 7;\ntemplate<C T> int q(T) { return 7; } template<class T> int q(T) { return 50; }\nint g() { return q(1); }"),
        ("requires-member", "template<class T> struct S { int q() requires (# == 7) { return 7; } int q() { return 50; } };\nint g() { return S<int>().q(); }"),
        ("static-assert", "int g() { static_assert(# < 60); return #; }"),
        ("operand", "int g() { return sizeof(#) * 0 + #; }"),
        ("alias-lambda", "using A = decltype([] { return #; });\nint g() { return A{}(); }"),
        ("union-nsdmi", "union S { int x = #; long y; };\nint g() { return S().x; }"),
        ("union-local", "int g() { union S { int x = #; long y; S() = default; }; return S().x; }"),
        ("anon-union", "int g() { struct S { union { int x = #; long y; }; S() = default; }; return S().x; }"),
        ("designated", "struct P { int a, b; };\nint g() { return P{.a = #}.a; }"),
        ("array-filler", "int g() { struct Q { int x = #; }; Q q[4] = {}; return q[3].x; }"),
        ("new-init", "int g() { return *new int(#); }"),
        ("typeid", "int g() { using A = int[2][(#)]; return sizeof(A) / 8; }"),
    ];
    for (place, uses) in places {
        for (form, body) in bodies {
            let lambda = format!("[] {{ {body} }}()");
            let std = if place.contains("template-arg") || uses.contains("requires") || uses.contains("concept") || uses.contains("explicit(") || uses.contains("decltype([]") || place == "operand" || place == "static-assert" || place == "designated" { "c++20" } else { "c++17" };
            out.push((format!("{place}-{form}"), uses.replace('#', &lambda), std));
        }
    }
    out
}

/// Whole programs of their own.
const MORE: &[(&str, &str, &str)] = &[
    ("inherit-local", "c++17", "int g() { struct B { B(int) { } }; struct L : B { using B::B; M m; }; L l(1); return l.m.v; }"),
    ("inherit-local-ns", "c++17", "struct B { B(int) { } };\nint g() { struct L : B { using B::B; M m; }; L l(1); return l.m.v; }"),
    ("inherit-ns", "c++17", "struct B { B(int) { } }; struct L : B { using B::B; M m; };\nint g() { L l(1); return l.m.v; }"),
    ("inherit-t", "c++17", "struct B { B(int) { } };\ntemplate<class T> int h() { struct L : B { using B::B; T m; }; L l(1); return l.m.v; }\nint g() { return h<M>(); }"),
    ("inherit-lambda", "c++17", "struct B { B(int) { } };\nint g() { return [] { struct L : B { using B::B; M m; }; L l(1); return l.m.v; }(); }"),
    ("inherit-nested", "c++17", "struct B { B(int) { } };\nint g() { struct O { struct L : B { using B::B; M m; }; }; O::L l(1); return l.m.v; }"),
    ("array-member", "c++17", "int g() { struct L { M m[2]; L() = default; }; L l; return l.m[1].v; }"),
    ("vbase", "c++17", "int g() { struct L : virtual M { L() = default; }; L l; return l.v; }"),
    ("vbase-implicit", "c++17", "int g() { struct L : virtual M { }; L l; return l.v; }"),
    ("chain", "c++17", "int g() { struct A { M m; A() = default; }; struct L : A { L() = default; }; L l; return l.m.v; }"),
    ("anon-struct", "c++17", "int g() { struct L { struct { M m; }; L() = default; }; L l; return l.m.v; }"),
    ("anon-union-m", "c++17", "int g() { struct L { union { M m = M(); long i; }; L() = default; }; L l; return l.m.v; }"),
    ("anon-union-m2", "c++17", "int g() { struct L { union { M m = {}; long i; }; L() = default; }; L l; return l.m.v; }"),
    ("union-dflt", "c++17", "int g() { union L { M m = M(); long i; L() = default; }; L l; return l.m.v; }"),
    ("union-written", "c++17", "int g() { union L { M m; long i; L() : m() { } }; L l; return l.m.v; }"),
    ("outside-first", "c++17", "struct S { M m; S(); }; S::S() = default;\nint g() { S s; return s.m.v; }"),
    ("outside-first-inline", "c++17", "struct S { M m; S(); }; inline S::S() = default;\nint g() { S s; return s.m.v; }"),
    ("outside-first-t", "c++17", "template<class T> struct S { T m; S(); }; template<class T> S<T>::S() = default;\nint g() { S<M> s; return s.m.v; }"),
    ("outside-first-nested", "c++17", "template<class T> struct O { struct S { T m; S(); }; }; template<class T> O<T>::S::S() = default;\nint g() { O<M>::S s; return s.m.v; }"),
    ("outside-first-spec", "c++17", "template<class T> struct S { M m; S(); }; template<> S<int>::S() = default;\nint g() { S<int> s; return s.m.v; }"),
    ("outside-unused", "c++17", "struct S { M m; S(); }; S::S() = default;\nint g() { M m; return m.v; }"),
    ("value-init", "c++17", "int g() { struct L { M m; L() = default; }; return L().m.v; }"),
    ("new", "c++17", "int g() { struct L { M m; L() = default; }; return (new L)->m.v; }"),
    ("new-array", "c++17", "int g() { struct L { M m; L() = default; }; return (new L[2])[1].m.v; }"),
    ("static-l", "c++17", "int g() { struct L { M m; L() = default; }; static L l; return l.m.v; }"),
    ("array-l", "c++17", "int g() { struct L { M m; L() = default; }; L l[2]; return l[1].m.v; }"),
    ("outer-aggregate", "c++17", "int g() { struct L { M m; L() = default; }; struct O { int i; L l; }; O o{}; return o.l.m.v; }"),
    ("outer-aggregate-nsdmi", "c++17", "int g() { struct L { M m; L() = default; }; struct O { int i; L l = {}; }; O o{1}; return o.l.m.v; }"),
    ("nested-method-local", "c++17", "int g() { struct O { struct P { int h() { struct L { M m; L() = default; }; return L().m.v; } }; }; return O::P().h(); }"),
    ("in-ctor", "c++17", "int out;\nstruct S { S() { struct L { M m; L() = default; }; out = L().m.v; } };\nint g() { S s; return out; }"),
    ("in-friend", "c++17", "struct S { friend int h(S) { struct L { M m; L() = default; }; return L().m.v; } };\nint g() { return h(S()); }"),
    ("in-member-t", "c++17", "template<class T> struct S { template<class U> int h(U) { struct L { M m; L() = default; }; return L().m.v; } };\nint g() { return S<int>().h(1); }"),
    ("dflt-nsdmi-dep", "c++17", "template<class T> int h() { struct L { int x = T().v; L() = default; }; return L().x; }\nint g() { return h<M>(); }"),
    ("dflt-nsdmi-dep-lambda", "c++17", "int g() { return [](auto t) { struct L { int x = decltype(t)().v; L() = default; }; return L().x; }(M(1)); }"),
    ("dflt-explicit-ns", "c++17", "struct L { M m; L() = default; };\nint g() { return L().m.v; }"),
    ("dflt-explicit-ns-t", "c++17", "template<class T> struct L { T m; L() = default; };\nint g() { return L<M>().m.v; }"),
    ("dflt-noexcept", "c++17", "int g() { struct L { M m; L() noexcept(false) = default; }; return L().m.v; }"),
    ("dflt-explicit-kw", "c++17", "int g() { struct L { M m; explicit L() = default; }; return L().m.v; }"),
    ("dflt-in-base-lambda", "c++17", "int v = [] { struct A { M m; A() = default; }; struct L : A { }; return L().m.v; }();\nint g() { return v; }"),
    ("stmt-expr-global", "c++17", "int g() { int a = ({ struct L { M m; L() = default; }; L l; l.m.v; }); return a; }"),
    ("stmt-expr-default", "c++17", "int g() { struct Q { int v = ({ struct L { M m; L() = default; }; L l; l.m.v; }); }; return Q().v; }"),
    ("sizeof-stmt", "c++17", "int g() { return sizeof(({ struct L { M m; L() = default; }; L l; 1; })) * 0 + 7; }"),
    ("typeof-stmt", "c++17", "int g() { typeof(({ struct L { M m; L() = default; }; L l; l.m.v; })) x = 7; return x; }"),
    ("typeof-stmt-use", "c++17", "int g() { typeof(({ struct L { M m; L() = default; }; L(); })) x; return x.m.v; }"),
    ("auto-return", "c++17", "auto h() { struct L { M m; L() = default; }; return L(); }\nint g() { return h().m.v; }"),
    ("auto-return-2", "c++17", "auto h() { struct L { M m; L() = default; }; return (L*)nullptr; }\nint g() { using P = decltype(h()); return (new __remove_pointer(P))->m.v; }"),
    ("auto-return-t", "c++17", "template<class T> auto h() { struct L { T m; L() = default; }; return (L*)nullptr; }\ntemplate<class T> T mk(T*) { return T(); }\nint g() { return mk(h<M>()).m.v; }"),
    ("lambda-return-type", "c++20", "auto h() { return [] { struct L { M m; L() = default; }; return (L*)nullptr; }; }\ntemplate<class T> int mk(T*) { return T().m.v; }\nint g() { return mk(decltype(h()){}()); }"),
    ("exception-throw", "c++17", "int g() { struct L { M m; L() = default; }; try { throw L(); } catch (L &l) { return l.m.v; } }"),
    ("two-defaulted-unused", "c++17", "int g() { struct L { M m; L() = default; L(const L&) = default; ~L() = default; }; return sizeof(L) ? M().v : 1; }"),
    ("unused-body-only", "c++17", "int g() { struct L { M m; L() = default; }; if (sizeof(L) == 1) { L l; } return 7; }"),
    ("coro", "c++20", "#include <coroutine>\nint out;\nstruct R { struct promise_type { M m; promise_type() = default; R get_return_object() { out = m.v; return {}; } std::suspend_never initial_suspend() noexcept { return {}; } std::suspend_never final_suspend() noexcept { return {}; } void return_void() { } void unhandled_exception() { } }; };\nR co() { co_return; }\nint g() { co(); return out; }"),
    ("coro-lambda", "c++20", "#include <coroutine>\nint out;\nint g() { struct R; struct P; struct R { using promise_type = P; }; struct P { M m; P() = default; R get_return_object() { out = m.v; return {}; } std::suspend_never initial_suspend() noexcept { return {}; } std::suspend_never final_suspend() noexcept { return {}; } void return_void() { } void unhandled_exception() { } }; [](int) -> R { co_return; }(1); return out; }"),
    ("goto-var", "c++17", "int g() { struct L { M m; constexpr L() = default; }; constexpr int k = L().m.v; char a[k]; return sizeof(a); }"),
    ("consteval", "c++20", "consteval int h() { struct L { M m; constexpr L() = default; }; return L().m.v; }\nint g() { return h(); }"),
    ("consteval-bound", "c++20", "consteval int h() { struct L { M m; constexpr L() = default; }; return L().m.v; }\nchar b[h()];\nint g() { return sizeof(b); }"),
    ("constexpr-t-bound", "c++17", "template<class T> constexpr int h() { struct L { T m; constexpr L() = default; }; return L().m.v; }\nchar b[h<M>()];\nint g() { return sizeof(b); }"),
    ("constinit", "c++20", "constinit int v = [] { struct L { M m; constexpr L() = default; }; return L().m.v; }();\nint g() { return v; }"),
    ("nttp-class", "c++20", "struct K { int v; };\ntemplate<K k> int c() { return k.v; }\nint g() { return c<[] { struct L { M m; constexpr L() = default; }; return K{L().m.v}; }()>(); }"),
    ("nttp-class-default", "c++20", "struct K { int v = [] { struct L { M m; constexpr L() = default; }; return L().m.v; }(); };\ntemplate<K k = {}> int c() { return k.v; }\nint g() { return c<>(); }"),
];

/// With [`COPIED`].
const COPY: &[(&str, &str, &str)] = &[
    ("catch-value", "c++17", "int g() { struct L { M m; L() { } L(L&) = default; L(L&&) = default; }; try { throw L(); } catch (L l) { return l.m.v; } }"),
    ("catch-value-ns", "c++17", "struct L { M m; L() { } L(L&) = default; L(L&&) = default; };\nint g() { try { throw L(); } catch (L l) { return l.m.v; } }"),
    ("catch-value-implicit", "c++17", "struct N { M m; N() { } };\nint g() { struct L { N n; }; L l; try { throw static_cast<L&&>(l); } catch (L &l) { return l.n.m.v; } }"),
    ("throw-lvalue", "c++17", "int g() { struct L { M m; L() { } L(L&) = default; L(L&&) = default; }; static L l; try { throw l; } catch (L& l) { return l.m.v; } }"),
    ("closure-move", "c++17", "int g() { M a; auto l = [a]() mutable { return a.v; }; a.v = 3; auto k = static_cast<decltype(l)&&>(l); return k(); }"),
    ("closure-move-class", "c++17", "int g() { struct L { M m; L() { } L(L&&) = default; }; auto l = [x = L()]() mutable { return x.m.v; }; auto k = static_cast<decltype(l)&&>(l); return k(); }"),
    ("closure-move-t", "c++17", "template<class T> int h() { T a; auto l = [a]() mutable { return a.v; }; auto k = static_cast<decltype(l)&&>(l); return k(); }\nint g() { return h<M>(); }"),
    ("closure-in-type", "c++20", "int g() { using C = decltype([m = M()]() mutable { return m.v; }); extern C &c(); return 7; }"),
    ("init-capture", "c++17", "int g() { struct L { M m; L() { } L(L&) = default; L(L&&) = default; }; L l; return [x = l]() { return x.m.v; }(); }"),
    ("copy-capture", "c++17", "int g() { struct L { M m; L() { } L(L&) = default; L(L&&) = default; }; L l; return [l]() { return l.m.v; }(); }"),
    ("range-for", "c++17", "int g() { struct L { M m; L() { } L(L&) = default; L(L&&) = default; }; L a[1]; for (L x : a) return x.m.v; return 1; }"),
    ("binding", "c++17", "int g() { struct L { M m; L() { } L(L&) = default; L(L&&) = default; }; L a[1]; auto [x] = a; return x.m.v; }"),
    ("binding-class", "c++17", "int g() { struct L { M m; L() { } L(L&) = default; L(L&&) = default; }; L a; auto [x] = a; return x.v; }"),
    ("by-value", "c++17", "int g() { struct L { M m; L() { } L(L&) = default; L(L&&) = default; }; L a; return [](L x) { return x.m.v; }(a); }"),
    ("return-move", "c++17", "int g() { struct L { M m; L() { } L(L&&) = default; }; return [](L&& r) -> L { return static_cast<L&&>(r); }(L()).m.v; }"),
    ("implicit-move", "c++17", "int g() { struct L { M m; L() { } }; L a; L b(static_cast<L&&>(a)); return b.m.v; }"),
    ("implicit-move-assign", "c++17", "int g() { struct L { M m; L() { } }; L a, b; b = static_cast<L&&>(a); return b.m.v; }"),
    ("implicit-move-array", "c++17", "int g() { struct L { M m[2]; L() { } }; L a; L b(static_cast<L&&>(a)); return b.m[1].v; }"),
    ("dflt-move-array", "c++17", "int g() { struct L { M m[2]; L() { } L(L&&) = default; }; L a; L b(static_cast<L&&>(a)); return b.m[1].v; }"),
    ("dflt-assign-base", "c++17", "int g() { struct L : M { L() { } L& operator=(L&&) = default; }; L a, b; b = static_cast<L&&>(a); return b.v; }"),
    ("dflt-assign-array", "c++17", "int g() { struct L { M m[2][2]; L() { } L& operator=(L&&) = default; }; L a, b; b = static_cast<L&&>(a); return b.m[1][1].v; }"),
    ("dflt-virtual-assign", "c++17", "int g() { struct B { virtual B& operator=(B&&) = default; }; struct L : B { M m; L& operator=(L&&) = default; }; L a, b; b = static_cast<L&&>(a); return b.m.v; }"),
    ("dflt-swap", "c++17", "#include <utility>\nint g() { struct L { M m; L() { } L(L&&) = default; L& operator=(L&&) = default; }; L a, b; std::swap(a, b); return b.m.v; }"),
    ("dflt-vector", "c++17", "#include <vector>\nint g() { struct L { M m; L() { } L(L&&) = default; }; std::vector<L> v(1); v.reserve(100); return v[0].m.v; }"),
    ("dflt-pair-ns", "c++17", "#include <utility>\nint g() { struct L { M m; L() { } L(L&&) = default; }; std::pair<int, L> a, b(std::move(a)); return b.second.m.v; }"),
    ("dflt-t-move", "c++17", "template<class T> int h() { struct L { T m; L() { } L(L&&) = default; }; L a, b(static_cast<L&&>(a)); return b.m.v; }\nint g() { return h<M>(); }"),
];

/// With [`GONE`]: what a defaulted constructor is, not what it does.
const SPEC: &[(&str, &str, &str)] = &[
    ("noexcept", "c++17", "int g() { struct L { M m; L() = default; }; return noexcept(L()) ? 7 : 50; }"),
    ("noexcept-implicit", "c++17", "int g() { struct L { M m; }; return noexcept(L()) ? 7 : 50; }"),
    ("noexcept-t", "c++17", "template<class T> int h() { struct L { T m; L() = default; }; return noexcept(L()) ? 7 : 50; }\nint g() { return h<M>(); }"),
    ("trait", "c++17", "int g() { struct L { M m; L() = default; }; return __is_nothrow_constructible(L) ? 7 : 50; }"),
    ("trait-bound", "c++17", "int g() { struct L { M m; L() = default; }; char b[__is_nothrow_constructible(L) ? 7 : 50]; return sizeof(b); }"),
    ("trait-lambda-bound", "c++17", "int g() { char b[[] { struct L { M m; L() = default; }; return __is_nothrow_constructible(L) ? 7 : 50; }()]; return sizeof(b); }"),
    ("trait-arg", "c++17", "template<bool B> int k() { return B ? 7 : 50; }\nint g() { struct L { M m; L() = default; }; return k<noexcept(L())>(); }"),
    ("fnptr", "c++17", "int k(void (*)() noexcept) { return 7; } int k(...) { return 50; }\ntemplate<class T> void e() noexcept(noexcept(T())) { }\nint g() { struct L { M m; L() = default; }; return k(e<L>); }"),
    ("terminate", "c++20", "int g() { struct L { M m; L() = default; }; return requires { { L() } noexcept; } ? 7 : 50; }"),
];

#[test]
fn zz_wp611_sweep() {
    let constant = member();
    let mut all: Vec<(String, String, String, String)> = Vec::new();
    for (tag, uses, std) in places() {
        all.push((std.to_owned(), tag, constant.clone(), uses));
    }
    for &(tag, std, uses) in MORE {
        let inc = uses.lines().filter(|l| l.starts_with("#include")).collect::<Vec<_>>().join("\n");
        let rest = uses.lines().filter(|l| !l.starts_with("#include")).collect::<Vec<_>>().join("\n");
        let rest = rest.replace("__remove_pointer(P)", "__remove_pointer(P)");
        all.push((std.to_owned(), format!("more-{tag}"), format!("{inc}\n{constant}"), rest));
    }
    for (list, head, word) in [(COPY, COPIED, "copy"), (SPEC, GONE, "spec")] {
        for &(tag, std, uses) in list {
            let inc = uses.lines().filter(|l| l.starts_with("#include")).collect::<Vec<_>>().join("\n");
            let rest = uses.lines().filter(|l| !l.starts_with("#include")).collect::<Vec<_>>().join("\n");
            all.push((std.to_owned(), format!("{word}-{tag}"), format!("{inc}\n{head}"), rest));
        }
    }
    if let Ok(only) = std::env::var("ZZ_ONLY") {
        all.retain(|a| a.1.contains(&only));
    }
    if std::env::var("ZZ_STD").is_ok() {
        for a in &mut all { a.0 = "c++23".to_owned(); }
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                while let Some((std, tag, head, uses)) =
                    all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    let r = std::panic::catch_unwind(|| one(std, tag, head, uses));
                    println!("{}", r.unwrap_or_else(|_| format!("CRASH {tag}\n")));
                }
            });
        }
    });
}
