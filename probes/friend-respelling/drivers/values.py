"""Programs whose value the change of the friend, or the declaration that it needs, can change. `right` is an image with the old value."""
C = {}
B0 = '#include "s.h"\nint other() { return 0; }\n'
def add(name, pre, posts, stay=("legacy::S",), std=17, dep="namespace legacy { class S; }\n", dep1=None, b=B0):
    t = lambda x: (x[0], '#include "s.h"\n' + x[1], x[2] if len(x) > 2 else b)
    C[name] = dict(pre=t(pre), posts={k: t(v) for k, v in posts.items()}, stay=list(stay), std=std, dep=dep, dep1=dep1)
S = lambda fr, more="": f"namespace legacy {{ class S {{ {fr} int v = 7; public: S() {{}} {more} }}; }}\n"
MD = "class M { public: static int get(%s& s) { return s.v; } };"

# 1 a class that only the friend declaration had declared becomes visible to ordinary lookup.
g = "struct M {};\ninline int pick(M*) { return 1; }\ninline int pick(void*) { return 2; }\n"
u = "inline int use() { return pick((%s*)nullptr); }"
m = "int main() { return %s::use(); }\n"
add("1 declaration ahead makes a class visible", (g + S("friend class M;") + "namespace legacy { " + u % "M" + " " + MD % "S" + " }\n", m % "legacy"), {
    "declaration ahead": (g + "namespace acme { class M; }\n" + S("friend class ::acme::M;") + "namespace acme { " + u % "M" + " " + MD % "::legacy::S" + " }\n", m % "acme"),
    "declaration ahead, use qualified (right)": (g + "namespace acme { class M; }\n" + S("friend class ::acme::M;") + "namespace acme { " + u % "::M" + " " + MD % "::legacy::S" + " }\n", m % "acme")})

# 2 the same for a function.
g = "inline int f(long) { return 1; }\n"
u = "inline int use() { return %s(1); }"
d = "inline int f(int) { return 2; }"
add("2 declaration ahead makes a function visible", (g + S("friend int f(int);") + "namespace legacy { " + u % "f" + " " + d + " }\n", m % "legacy"), {
    "declaration ahead": (g + "namespace acme { int f(int); }\n" + S("friend int (::acme::f)(int);") + "namespace acme { " + u % "f" + " " + d + " }\n", m % "acme"),
    "declaration ahead, call qualified (right)": (g + "namespace acme { int f(int); }\n" + S("friend int (::acme::f)(int);") + "namespace acme { " + u % "::f" + " " + d + " }\n", m % "acme")})

# 3 the friend was found through its argument.
g = "template <class T> int f(const T&) { return 1; }\n"
mf = "int main() { legacy::S s; return %s; }\n"
fd = "inline int f(%s) { return 2; }"
add("3 a call that found the friend through its argument", (g + S("friend int f(const S&);") + "namespace legacy { " + fd % "const S&" + " }\n", mf % "f(s)"), {
    "call as it was": (g + "namespace acme { int f(const ::legacy::S&); }\n" + S("friend int (::acme::f)(const S&);") + "namespace acme { " + fd % "const ::legacy::S&" + " }\n", mf % "f(s)"),
    "call qualified (right)": (g + "namespace acme { int f(const ::legacy::S&); }\n" + S("friend int (::acme::f)(const S&);") + "namespace acme { " + fd % "const ::legacy::S&" + " }\n", mf % "acme::f(s)")})
# 3b in a template of a third namespace, where no spelling can be right for all types
tt = "namespace lib { template <class T> int f(const T&) { return 1; } template <class T> int call(const T& t) { return f(t); } }\n"
add("3b the call is in a template", (tt + S("friend int f(const S&);") + "namespace legacy { " + fd % "const S&" + " }\n", mf % "lib::call(s)"), {
    "respelled": (tt + "namespace acme { int f(const ::legacy::S&); }\n" + S("friend int (::acme::f)(const S&);") + "namespace acme { " + fd % "const ::legacy::S&" + " }\n", mf % "lib::call(s)")})
# 3c an operator, with a conversion of the class to a built-in type
od = "inline bool operator==(const %s&, const %s&) { return true; }"
cv = "operator int() const { return n; } int n = 0;"
mo = "int main() { legacy::S a, b; b.n = 1; return %s ? 2 : 1; }\n"
add("3c an operator of a class that converts to int", (S("friend bool operator==(const S&, const S&);", cv) + "namespace legacy { " + od % ("S", "S") + " }\n", mo % "a == b"), {
    "operator moved, use as it was": ("namespace acme { bool operator==(const ::legacy::S&, const ::legacy::S&); }\n" + S("friend bool (::acme::operator==)(const S&, const S&);", cv) + "namespace acme { " + od % ("::legacy::S", "::legacy::S") + " }\n", mo % "a == b"),
    "operator moved, use as a call (right)": ("namespace acme { bool operator==(const ::legacy::S&, const ::legacy::S&); }\n" + S("friend bool (::acme::operator==)(const S&, const S&);", cv) + "namespace acme { " + od % ("::legacy::S", "::legacy::S") + " }\n", mo % "acme::operator==(a, b)")})
# 3d the friend was defined in the class
add("3d a friend defined in the class moves out", (g + S("friend int f(const S&) { return 2; }"), mf % "f(s)"), {
    "call as it was": (g + "namespace acme { int f(const ::legacy::S&); }\n" + S("friend int (::acme::f)(const S&);") + "namespace acme { " + fd % "const ::legacy::S&" + " }\n", mf % "f(s)"),
    "call qualified (right)": (g + "namespace acme { int f(const ::legacy::S&); }\n" + S("friend int (::acme::f)(const S&);") + "namespace acme { " + fd % "const ::legacy::S&" + " }\n", mf % "acme::f(s)")})

# 4 a qualified name takes a specialization of a template where no function matches.
det = "template <class T, class = void> struct can { static constexpr int n = 1; };\n"
tf = "template <class T> auto look(T& t, int) -> decltype(t.v, 2) { return 2; } template <class T> int look(T&, long) { return 1; }"
# the template f reads S if it may
ft = "template <class T> auto f(T& t) -> decltype((void)t.v, 2) { return 2; }"
fb = "template <class T> int f(T&, ...) { return 1; }"
pre4 = "namespace legacy { template <class T> int f(T& t); }\n" + S("friend int f(S&);", "") + "namespace legacy { template <class T> int f(T& t) { return requires { t.v; } ? 2 : 1; } }\n"
p4 = lambda ahead: "namespace acme { template <class T> int f(T& t); " + ahead + " }\n" + S("friend int (::acme::f)(S&);") + "namespace acme { template <class T> int f(T& t) { return requires { t.v; } ? 2 : 1; } }\n"
m4 = "int main() { legacy::S s; return %s::f<legacy::S>(s); }\n"
add("4 a template of the same name, friend is a function", (pre4, m4 % "legacy"), {
    "the function not declared ahead": (p4(""), m4 % "acme"),
    "the function declared ahead (right)": (p4("int f(::legacy::S&);"), m4 % "acme")}, std=20)
# 4b the template is the dependency's
dt = "namespace %s { template <class T> int f(T& t) { return requires { t.v; } ? 2 : 1; } }\n"
add("4b the template is the dependency's", (S("friend int f(S&);") + "namespace legacy { inline int f(S& s) { return s.v; } }\n", "int main() { legacy::S s; return acme::f<legacy::S>(s) * 10 + legacy::f(s); }\n"), {
    "the function not declared ahead": (S("friend int (::acme::f)(S&);") + "namespace acme { inline int f(::legacy::S& s) { return 7; } }\n", "int main() { legacy::S s; return acme::f<legacy::S>(s) * 10 + acme::f(s); }\n"),
    "the function declared ahead (right)": ("namespace acme { int f(::legacy::S&); }\n" + S("friend int (::acme::f)(S&);") + "namespace acme { inline int f(::legacy::S& s) { return s.v; } }\n", "int main() { legacy::S s; return acme::f<legacy::S>(s) * 10 + acme::f(s); }\n")},
    std=20, dep="namespace legacy { class S; }\n" + dt % "acme", dep1="\n")

# 5 a friend that is not respelled gives its access to nobody.
ac = "class M { public: template <class T> static auto get(T& t, int) -> decltype(t.v) { return t.v; } template <class T> static int get(T&, long) { return 1; } };"
ma = "int main() { legacy::S s; return %s::M::get(s, 0); }\n"
add("5 the class that lost its access asks for it", ("namespace legacy { class M; }\n" + S("friend class M;") + "namespace legacy { " + ac + " }\n", ma % "legacy"), {
    "friend not respelled": ("namespace acme { class M; }\n" + S("friend class M;") + "namespace acme { " + ac + " }\n", ma % "acme"),
    "friend respelled (right)": ("namespace acme { class M; }\n" + S("friend class ::acme::M;") + "namespace acme { " + ac + " }\n", ma % "acme")})

# 6 the default argument is written on the declaration ahead.
g = "inline int f(...) { return 1; }\n"
h6 = lambda ns, a, fr, S1, call, last: a + S(fr) + f"namespace {ns} {{ inline int use({S1}& s) {{ return {call}(s); }} {last} }}\n"
m6 = "int main() { legacy::S s; return %s::use(s); }\n"
g6 = "namespace legacy { int f(const S*); }\n"
add("6 default argument written ahead", ("struct Any { template <class T> Any(T&) {} };\ninline int f(Any) { return 1; }\n" + S("friend int f(S&, int);") + "namespace legacy { inline int use(S& s) { return f(s); } inline int f(S& s, int = 3) { return 2; } }\n", m6 % "legacy"), {
    "with the default": ("struct Any { template <class T> Any(T&) {} };\ninline int f(Any) { return 1; }\nnamespace acme { int f(::legacy::S&, int = 3); }\n" + S("friend int (::acme::f)(S&, int);") + "namespace acme { inline int use(::legacy::S& s) { return f(s); } inline int f(::legacy::S& s, int) { return 2; } }\n", m6 % "acme"),
    "without the default": ("struct Any { template <class T> Any(T&) {} };\ninline int f(Any) { return 1; }\nnamespace acme { int f(::legacy::S&, int); }\n" + S("friend int (::acme::f)(S&, int);") + "namespace acme { inline int use(::legacy::S& s) { return f(s); } inline int f(::legacy::S& s, int = 3) { return 2; } }\n", m6 % "acme"),
    "without the default, call qualified (right)": ("struct Any { template <class T> Any(T&) {} };\ninline int f(Any) { return 1; }\nnamespace acme { int f(::legacy::S&, int); }\n" + S("friend int (::acme::f)(S&, int);") + "namespace acme { inline int use(::legacy::S& s) { return ::f(s); } inline int f(::legacy::S& s, int = 3) { return 2; } }\n", m6 % "acme")})

# 7 S is a class template: every specialization declares a function of its own.
TS = lambda fr: f"namespace legacy {{ template <class T> class S {{ {fr} int v = 7; public: S() {{}} }}; }}\n"
t7 = lambda ns, S1, q: f"namespace {ns} {{ template <class T> int f({S1}<T>& t) {{ return requires {{ t.v; }} ? 2 : 1; }} }}\n"
add("7 S<T>, friend is a function, a template has its name", ("namespace legacy { template <class T> int f(S<T>& t); }\n" + TS("friend int f(S<T>&);") + t7("legacy", "S", ""), "int main() { legacy::S<int> s; return legacy::f<int>(s); }\n"), {
    "respelled": ("namespace acme { template <class T> int f(::legacy::S<T>& t); }\n" + TS("friend int (::acme::f)(S<T>&);") + t7("acme", "::legacy::S", ""), "int main() { legacy::S<int> s; return acme::f<int>(s); }\n")},
    std=20, dep="namespace legacy { template <class T> class S; }\n")

# 8 cycle of headers: s.h includes the mover's header instead of a declaration ahead
def cyc(ns, inc, before, fr, S1):
    mh = f'#pragma once\n#include "s.h"\nnamespace {ns} {{ class M {{ public: static int get({S1}& s) {{ return s.get() + s.v; }} {S1} own; }}; }}\n'
    return ((('#include "m.h"\n' if inc else "") + before + f"namespace legacy {{ class S {{ {fr} int v = 7; public: S() {{}} int get() {{ return 1; }} }}; }}\n"), f'#include "m.h"\nint main() {{ legacy::S s; return {ns}::M::get(s); }}\n', B0, {"m.h": mh})
C["8 cycle of headers"] = dict(pre=cyc("legacy", 0, "", "friend class M;", "S"), posts={
    "the mover's header included": cyc("acme", 1, "", "friend class ::acme::M;", "::legacy::S"),
    "declaration ahead (right)": cyc("acme", 0, "namespace acme { class M; }\n", "friend class ::acme::M;", "::legacy::S")}, stay=["legacy::S"], std=17, dep="namespace legacy { class S; }\n", dep1=None)
