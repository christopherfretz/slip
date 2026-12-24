"""Each case: name -> dict(pre=(s.h, a.cpp, b.cpp), posts={label: same}, stay=[...], std=lowest standard).
The dependency's header dep/dep.h declares `legacy::S`, so S stays."""
C = {}
N = lambda ns, t: f"namespace {ns} {{\n{t}\n}}\n"
def add(name, pre, posts, stay=("legacy::S",), std=17, dep="namespace legacy { class S; }\n", dep1=None):
    C[name] = dict(pre=pre, posts=posts, stay=list(stay), std=std, dep=dep, dep1=dep1)

def form(name, fwd, old, new, defn, use, std=17, first=True, prefwd=True, needs="", tmpl=False, bdef=True, alt=None, dep=None, stay=("legacy::S",), S_body="int v = 7; public: S() {}", glob="", keepold=True):
    """fwd/defn hold {S} (the name of S there) and {G}; `use` holds {N} (the mover's namespace)."""
    dep = dep or ("namespace legacy { template <class T> class S; }\n" if tmpl else "namespace legacy { class S; }\n")
    head = "template <class T> class S {" if tmpl else "class S {"
    cls = lambda fr: f"{head} {fr} {S_body} }};"
    q = lambda t, s: t.replace("{S}", s)
    obj = "legacy::S<int> s;" if tmpl else "legacy::S s;"
    main = lambda ns: f'#include "s.h"\nint main() {{ {obj} return {use.replace("{N}", ns)}; }}\n'
    # The mover is defined in the header when it is a template or class, else in b.cpp.
    def img(before, fr, ns, after):
        h = glob + before + N("legacy", cls(fr))
        d = N(ns, q(defn, "S" if ns == "legacy" else "::legacy::S"))
        dc = N(ns, q(fwd, "S" if ns == "legacy" else "::legacy::S")) if after else ""
        if bdef: return (h + d, main(ns), '#include "s.h"\nint other() { return 0; }\n')
        return (h + dc, main(ns), '#include "s.h"\n' + d)
    lf, af = N("legacy", q(fwd, "S")), N("acme", q(fwd, "::legacy::S"))
    if prefwd:
        posts = {"respelled, its declaration moved": img(af, new, "acme", True)}
        if keepold: posts["friend not respelled"] = img(af, old, "acme", True)
        add(name + " / declared before", img(lf, old, "legacy", True), posts, stay, std, dep)
    if first:
        posts = {"respelled, no declaration ahead": img("", new, "acme", True), "respelled, declaration added ahead": img(af, new, "acme", True)}
        for k, (b, f) in (alt or {}).items(): posts[k] = img(N("acme", q(b, "::legacy::S")) if b else "", f, "acme", True)
        add(name + " / friend is first", img("", old, "legacy", True), posts, stay, std, dep)

M = "class M { public: static int get({S}& s) { return s.v; } };"
form("class", "class M;", "friend class M;", "friend class ::acme::M;", M, "{N}::M::get(s)")
form("class, simple friend", "class M;", "friend M;", "friend ::acme::M;", M, "{N}::M::get(s)", first=False, keepold=False)
F = "int f({S}& s) { return s.v; }"
form("function", "int f({S}& s);", "friend int f(S&);", "friend int (::acme::f)(S&);", F, "{N}::f(s)", bdef=False,
     alt={"respelled without parentheses, declaration ahead": ("int f({S}& s);", "friend int ::acme::f(S&);")})
form("function that returns a class", "R f({S}& s);", "friend R f(S&);", "friend R (::acme::f)(S&);", "R f({S}& s) { return R{s.v}; }", "{N}::f(s).r", bdef=False, glob="struct R { int r; };\n",
     alt={"respelled without parentheses, declaration ahead": ("R f({S}& s);", "friend R ::acme::f(S&);")})
form("class template", "template <class T> class M;", "template <class T> friend class M;", "template <class T> friend class ::acme::M;", "template <class T> class M { public: static int get({S}& s) { return s.v; } };", "{N}::M<int>::get(s)")
form("constrained class template", "template <class T> requires (sizeof(T) > 1) class M;", "template <class T> requires (sizeof(T) > 1) friend class M;", "template <class T> requires (sizeof(T) > 1) friend class ::acme::M;", "template <class T> requires (sizeof(T) > 1) class M { public: static int get({S}& s) { return s.v; } };", "{N}::M<int>::get(s)", std=20)
form("function template", "template <class T> int f({S}& s, T);", "template <class T> friend int f(S&, T);", "template <class T> friend int (::acme::f)(S&, T);", "template <class T> int f({S}& s, T) { return s.v; }", "{N}::f(s, 1)")
form("class specialization", "template <class T> class M;", "friend class M<int>;", "friend class ::acme::M<int>;", "template <class T> class M { public: static int get({S}& s) { return s.v; } };", "{N}::M<int>::get(s)", first=False, keepold=False)
form("function specialization f<>", "template <class T> int f({S}& s, T);", "friend int f<>(S&, int);", "friend int (::acme::f<>)(S&, int);", "template <class T> int f({S}& s, T) { return s.v; }", "{N}::f(s, 1)", first=False, keepold=False)
form("function specialization f<int>, no parentheses", "template <class T> int f({S}& s, T);", "friend int f<int>(S&, int);", "friend int ::acme::f<int>(S&, int);", "template <class T> int f({S}& s, T) { return s.v; }", "{N}::f(s, 1)", first=False, keepold=False)

# A member of the mover: the class must be complete before S.
for nm, mem, old, new, dfn, use in (
    ("member function", "static int get({S}& s);", "friend int M::get(S&);", "friend int ::acme::M::get(S&);", "int M::get({S}& s) { return s.v; }", "{N}::M::get(s)"),
    ("constructor", "int r; M({S}& s);", "friend M::M(S&);", "friend ::acme::M::M(S&);", "M::M({S}& s) : r(s.v) {}", "{N}::M(s).r"),
    ("nested class", "class In { public: static int get({S}& s); };", "friend class M::In;", "friend class ::acme::M::In;", "int M::In::get({S}& s) { return s.v; }", "{N}::M::In::get(s)")):
    def im(ns, fr, full=True, S="S", late=False):
        k = N(ns, "class M { public: " + mem.replace("{S}", S) + " };")
        s = N("legacy", f"class S {{ {fr} int v = 7; public: S() {{}} }};")
        h = (N(ns, "class M;") + s + k) if late else k + s
        return (h, f'#include "s.h"\nint main() {{ legacy::S s; return {use.replace("{N}", ns)}; }}\n', '#include "s.h"\n' + N(ns, dfn.replace("{S}", S)))
    add(nm, im("legacy", old), {"respelled, the class ahead": im("acme", new, S="::legacy::S"), "respelled, only `class M;` ahead": im("acme", new, S="::legacy::S", late=True)})

# S is a class template.
T = dict(tmpl=True)
form("S<T>: class", "class M;", "friend class M;", "friend class ::acme::M;", "class M { public: static int get({S}<int>& s) { return s.v; } };", "{N}::M::get(s)", **T)
form("S<T>: class template", "template <class T> class M;", "template <class U> friend class M;", "template <class U> friend class ::acme::M;", "template <class T> class M { public: static int get({S}<T>& s) { return s.v; } };", "{N}::M<int>::get(s)", **T)
form("S<T>: class specialization M<T>", "template <class T> class M;", "friend class M<T>;", "friend class ::acme::M<T>;", "template <class T> class M { public: static int get({S}<T>& s) { return s.v; } };", "{N}::M<int>::get(s)", first=False, keepold=False, **T)
form("S<T>: function template", "template <class U> int f({S}<U>& s);", "template <class U> friend int f(S<U>&);", "template <class U> friend int (::acme::f)(S<U>&);", "template <class U> int f({S}<U>& s) { return s.v; }", "{N}::f(s)", **T)
form("S<T>: function specialization f<>", "template <class U> int f({S}<U>& s);", "friend int f<>(S<T>&);", "friend int (::acme::f<>)(S<T>&);", "template <class U> int f({S}<U>& s) { return s.v; }", "{N}::f(s)", first=False, keepold=False, **T)
form("S<T>: function of S<T>", "int f({S}<int>& s);", "friend int f(S<T>&);", "friend int (::acme::f)(S<T>&);", "int f({S}<int>& s) { return s.v; }", "{N}::f(s)", bdef=False, **T)
form("S<T>: function that does not depend on T", "int f({S}<int>& s);", "friend int f(S<int>&);", "friend int (::acme::f)(S<int>&);", "int f({S}<int>& s) { return s.v; }", "{N}::f(s)", bdef=False, **T)
def smem(ns, fr, S):
    return (N(ns, f"class M {{ public: template <class U> static int get({S}<U>& s); }};") + N("legacy", f"template <class T> class S {{ {fr} int v = 7; public: S() {{}} }};") + N(ns, f"template <class U> int M::get({S}<U>& s) {{ return s.v; }}"),
            f'#include "s.h"\nint main() {{ legacy::S<int> s; return {ns}::M::get(s); }}\n', '#include "s.h"\nint other() { return 0; }\n')
add("S<T>: member function template", smem("legacy", "template <class U> friend int M::get(S<U>&);", "S"), {"respelled, the class ahead": smem("acme", "template <class U> friend int ::acme::M::get(S<U>&);", "::legacy::S")}, dep="namespace legacy { template <class T> class S; }\n")

# Signatures and specifiers.
def spec(name, fwd, fr, defn, alts, use="{N}::f(s)", glob=""):
    def im(ns, before, friend, S):
        return (glob + (N(ns, before.replace("{S}", S)) if before else "") + N("legacy", f"class S {{ {friend} int v = 7; public: S() {{}} }};") + N(ns, defn.replace("{S}", S)),
                f'#include "s.h"\nint main() {{ legacy::S s; return {use.replace("{N}", ns)}; }}\n', '#include "s.h"\nint other() { return 0; }\n')
    add(name, im("legacy", fwd, fr, "S"), {k: im("acme", b, f, "::legacy::S") for k, (b, f) in alts.items()})
spec("default argument on the later definition", "", "friend int f(S&, int);", "inline int f({S}& s, int n = 2) { return s.v + n; }", {
    "declaration ahead without the default": ("int f({S}& s, int);", "friend int (::acme::f)(S&, int);"),
    "declaration ahead with the default": ("int f({S}& s, int n = 2);", "friend int (::acme::f)(S&, int);")})
spec("constexpr function", "", "friend constexpr int f(S&);", "constexpr int f({S}& s) { return s.v; }", {
    "declaration ahead with constexpr": ("constexpr int f({S}& s);", "friend constexpr int (::acme::f)(S&);"),
    "declaration ahead without constexpr": ("int f({S}& s);", "friend constexpr int (::acme::f)(S&);")})
spec("noexcept function", "", "friend int f(S&) noexcept;", "inline int f({S}& s) noexcept { return s.v; }", {
    "declaration ahead with noexcept": ("int f({S}& s) noexcept;", "friend int (::acme::f)(S&) noexcept;"),
    "declaration ahead without noexcept": ("int f({S}& s);", "friend int (::acme::f)(S&) noexcept;")})
spec("static function", "static int f({S}& s);", "friend int f(S&);", "static int f({S}& s) { return s.v; }", {
    "declaration moved with static": ("static int f({S}& s);", "friend int (::acme::f)(S&);"),
    "declaration ahead without static": ("int f({S}& s);", "friend int (::acme::f)(S&);")})
spec("C language linkage", 'extern "C" int f({S}& s);', "friend int f(S&);", 'extern "C" inline int f({S}& s) { return s.v; }', {
    'declaration moved with extern "C"': ('extern "C" int f({S}& s);', "friend int (::acme::f)(S&);"),
    'declaration ahead without extern "C"': ("int f({S}& s);", "friend int (::acme::f)(S&);")})
spec("function with a moving class in its signature", "class M;", "friend int f(S&, M*);", "class M {}; inline int f({S}& s, M*) { return s.v; }", {
    "both declared ahead": ("class M; int f({S}& s, M*);", "friend int (::acme::f)(S&, ::acme::M*);"),
    "only the class declared ahead": ("class M;", "friend int (::acme::f)(S&, ::acme::M*);")}, use="{N}::f(s, nullptr)")

# The friend declaration is the only declaration of the class.
gh = lambda before, fr: (before + N("legacy", f"class S {{ {fr} int v = 7; public: S() {{}} int get() {{ return v; }} }};"), '#include "s.h"\nint main() { legacy::S s; return s.get(); }\n', '#include "s.h"\nint other() { return 0; }\n')
add("class that only the friend declaration names", gh("", "friend class M;"), {"respelled, declaration added ahead": gh(N("acme", "class M;"), "friend class ::acme::M;"), "friend not respelled": gh("", "friend class M;"), "respelled, no declaration ahead": gh("", "friend class ::acme::M;")})

# A friend defined in the class.
dk = lambda h, call: (h, f'#include "s.h"\nint main() {{ legacy::S s; return {call}; }}\n', '#include "s.h"\nint other() { return 0; }\n')
cl = lambda fr: N("legacy", f"class S {{ {fr} int v = 7; public: S() {{}} }};")
af = N("acme", "int f(::legacy::S&);")
add("friend defined in the class", dk(cl("friend int f(S& s) { return s.v; }"), "f(s)"), {
    "respelled in place, declaration ahead": dk(af + cl("friend int (::acme::f)(S& s) { return s.v; }"), "acme::f(s)"),
    "definition moved out, call qualified": dk(af + cl("friend int (::acme::f)(S&);") + N("acme", "inline int f(::legacy::S& s) { return s.v; }"), "acme::f(s)"),
    "definition moved out, call not qualified": dk(af + cl("friend int (::acme::f)(S&);") + N("acme", "inline int f(::legacy::S& s) { return s.v; }"), "f(s)"),
    "definition stays, call as it was": dk(cl("friend int f(S& s) { return s.v; }"), "f(s)")}, )

# The stayer's namespace has a namespace of the destination's name.
def nest(ns, before, fr, S="S"):
    return (N("legacy", "namespace acme { struct X {}; }") + before + cl(fr) + N(ns, f"class M {{ public: static int get({S}& s) {{ return s.v; }} }};"), f'#include "s.h"\nint main() {{ legacy::S s; return {ns}::M::get(s); }}\n', '#include "s.h"\nint other() { return 0; }\n')
add("legacy::acme exists", nest("legacy", N("legacy", "class M;"), "friend class M;"), {
    "friend class acme::M": nest("acme", N("acme", "class M;"), "friend class acme::M;", "::legacy::S"),
    "friend class ::acme::M": nest("acme", N("acme", "class M;"), "friend class ::acme::M;", "::legacy::S")}, stay=("legacy::S",))
