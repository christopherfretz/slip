#!/usr/bin/env python3
"""Writes cases/<name>/{*.cpp,*.h,dep/dep.h,expect}: dep/ is read-only, the rest owned."""
import pathlib
R = pathlib.Path(__file__).parent / "cases"
DEP = """#pragma once
namespace legacy {
struct B { static constexpr int k() { return 4; } };
struct S : B {};
namespace detail { inline constexpr int inner = 4; }
template <int N> struct DQ { static constexpr int v = N; };
}
#define DEPK() B::k()
#define DEPNS() detail
#define DEPS() S
"""
def put(name, exp=0, **f):
    d = R / name; (d / "dep").mkdir(parents=True, exist_ok=True); (d / "dep/dep.h").write_text(DEP); (d / "expect").write_text(str(exp))
    for k, v in f.items():
        h = k.startswith("h"); (d / (k + (".h" if h else ".cpp"))).write_text(("#pragma once\n" if h else "") + '#include "dep/dep.h"\n' + v)
L = "namespace legacy { %s }\n"
STAY = "int f() { return DEPK(); }"          # stays: its body names B through a read-only macro
EL = L % "int elsewhere() { return 0; }"
M = "int main() { return %s; }\n"
AP = "// apart\n// apart\n"
def two(name, u, ub=None, pre="", preb="", exp=0, main="0"):
    """u beside a stayer in a.cpp, ub (or u) alone in its opening in b.cpp."""
    put(name, exp, a=L % (pre + STAY + " " + u) + M % main, b=L % (preb + (ub or u)) + AP + EL)
def one(name, u, ub=None, pre="", exp=0, main="0"):
    put(name, exp, a=L % (pre + STAY + " " + u) + AP + L % (ub or u) + AP + EL + M % main)
# --- unnamed declarations
two("u01-assert-two-files", "static_assert(true);")
one("u02-assert-one-file", "static_assert(true);")
two("u03-assert-in-unnamed-ns-two-files", "namespace { static_assert(true); }")
one("u04-assert-in-unnamed-ns-one-file", "namespace { static_assert(true); }")
def lone(name, first, u):
    "u beside a stayer in an opening of its own (which stays whole), after an opening with `first`"
    put(name, a=L % first + AP + L % (STAY + " " + u) + M % 0, b=L % first + AP + L % u + AP + EL)
lone("u05-assert-same-text-other-type", "namespace { struct T { int a; }; }", "static_assert(sizeof(T) < 9);")
put("u05c-same-assert-types-of-two-sizes", a=L % "namespace { struct T { int a; }; }" + AP + L % (STAY + " static_assert(sizeof(T) < 9);") + M % 0, b=L % "namespace { struct T { char a; }; }" + AP + L % "static_assert(sizeof(T) < 9);" + AP + EL)
put("u05b-assert-same-key-other-meaning", a=L % "namespace { struct T { int a; }; }" + AP + L % (STAY + " static_assert(sizeof(T) == 4);") + M % 0, b=L % "namespace { struct T { char a; }; }" + AP + L % "static_assert(sizeof(T) == 1 || sizeof(T) == 4);" + AP + EL)
two("u06-assert-other-text-same-meaning", "static_assert(B::k() == 4);", "static_assert(( B :: k ( ) ) == 4);")
two("u07-directive-two-files", "using namespace detail;")
one("u08-directive-one-file", "using namespace detail;")
two("u09-directive-in-unnamed-ns-two-files", "namespace { using namespace detail; }")
one("u10-directive-in-unnamed-ns-one-file", "namespace { using namespace detail; }")
two("u11-asm-two-files", 'asm("");')
one("u12-asm-one-file", 'asm("");')
lone("u13-static-anon-union-two-files", "", "static union { int au; };")
lone("u14-anon-union-in-unnamed-ns-two-files", "", "namespace { union { int au; }; }")
lone("u15-using-enum-two-files", "enum class E { r };", "using enum E;")
lone("u16-assert-names-a-mover", "struct X {};", "static_assert(sizeof(X) == 1);")
lone("u16b-directive-names-a-mover", "namespace in {}", "using namespace in;")
put("u17-assert-three-files-one-stays", a=L % (STAY + " static_assert(true);") + M % 0, b=L % "static_assert(true);" + AP + EL, c=L % "static_assert(true);")
put("u18-assert-three-files-two-stay", a=L % (STAY + " static_assert(true);") + M % 0, b=L % "static_assert(true);" + AP + EL, c=L % "int f2() { return DEPK(); } static_assert(true);")
put("u19-assert-header-and-source", h1=L % "static_assert(true);" + AP + EL.replace("int", "inline int"), a='#include "h1.h"\n' + L % (STAY + " static_assert(true);") + M % 0, b='#include "h1.h"\n')
put("u20-assert-header-stays", h1=L % (STAY.replace("int", "inline int") + " static_assert(true);"), a='#include "h1.h"\n' + M % 0, b='#include "h1.h"\n' + L % "static_assert(true);" + AP + EL)
put("u21-assert-shared-header-only", h1=L % (STAY.replace("int", "inline int") + " static_assert(true);"), a='#include "h1.h"\n' + M % 0, b='#include "h1.h"\n' + EL)
# a directive's side decides what a later block finds: three spellings of the same collision
DV = "namespace n1 { inline int k(long) { return 1; } } inline int k(...) { return 2; }"
put("d1-directive-read-by-third-block", 1, h1=L % DV, a='#include "h1.h"\n' + L % (STAY + " using namespace n1;") + AP + L % "using namespace n1;" + AP + L % "int user() { return k(0); }" + "int main() { return legacy::user(); }\n")
# --- explicit instantiation
Q = "template <int N> struct Q { int v() { return N; } }; template <int N> int t() { return N; }"
put("i1-instantiation-def-and-extern", 4, h1=L % Q, a='#include "h1.h"\n' + L % (STAY + " template struct Q<DEPK()>;") + "int g();\n" + M % "g()", b='#include "h1.h"\n' + L % "extern template struct Q<4>;" + "int g() { return legacy::Q<4>().v(); }\n" + EL)
put("i2-function-instantiation-def-and-extern", 4, h1=L % Q, a='#include "h1.h"\n' + L % (STAY + " template int t<DEPK()>();") + "int g();\n" + M % "g()", b='#include "h1.h"\n' + L % "extern template int t<4>();" + "int g() { return legacy::t<4>(); }\n" + EL)
put("i3-instantiation-of-read-only-template", 4, a=L % (STAY + " template struct DQ<4>;") + "int g();\n" + M % "g()", b=L % "extern template struct DQ<4>;" + "int g() { return legacy::DQ<4>::v; }\n" + EL)
put("i4-instantiation-extern-stays", 4, h1=L % Q, a='#include "h1.h"\n' + L % (STAY + " extern template struct Q<DEPK()>;") + "int g();\n" + M % "legacy::Q<4>().v()", b='#include "h1.h"\n' + L % "template struct Q<4>;" + EL)
# --- named entities: one side is held by its own declaration, the other could move
def ent(name, stay, other, use="", exp=0, hdr="", mb="0"):
    i = '#include "h1.h"\n' if hdr else ""
    kw = dict(a=i + L % stay + M % mb, b=i + L % other + AP + EL + use)
    if hdr: kw["h1"] = hdr
    put(name, exp, **kw)
ent("n01-function-def-stays-decl-moves", "int e() { return DEPK(); }", "int e();", "int g() { return legacy::e(); }\n", 4, "int g();\n", "g()")
ent("n02-function-decl-stays-def-moves", "int e(int = DEPK());", "int e(int x) { return x; }", "", 4, "", "legacy::e()")
ent("n03-variable-def-stays", "int e = DEPK();", "extern int e;", "int g() { return legacy::e; }\n", 4, "int g();\n", "g()")
ent("n04-variable-decl-stays", "extern int e[DEPK()];", "int e[4] = {4};", "", 4, "", "legacy::e[0]")
ent("n05-class-def-stays", "struct C { int m(); int a[DEPK()]; }; int C::m() { return 4; }", "struct C; int g(C *);", "", 4, "", "legacy::C().m()")
ent("n06-class-member-def-stays", "int C::m() { return DEPK(); }", "int g() { return C().m(); }", "", 4, L % "struct C { int m(); }; int g();", "legacy::g()")
ent("n07-function-template", "template <class T> int e(T) { return DEPK(); } template int e(int);", "template <class T> int e(T); extern template int e(int); int g() { return e(0); }", "", 4, L % "int g();", "legacy::g()")
ent("n08-c-function", 'extern "C" int e() { return DEPK(); }', 'extern "C" int e();', "int g() { return legacy::e(); }\n", 4, "int g();\n", "g()")
ent("n09-inline-variable", "inline int e = DEPK();", "inline int e = B::k();", "", 4, "", "legacy::e")
ent("n10-static-function", "static int e() { return DEPK(); }", "static int e() { return B::k(); } int g() { return e(); }", "", 4, "", "legacy::e()")
ent("n11-unnamed-ns-function", "namespace { int e() { return DEPK(); } }", "namespace { int e() { return B::k(); } } int g() { return e(); }", "", 4, "", "legacy::e()")
ent("n12-unnamed-ns-class", "namespace { struct C { int a[DEPK()]; }; }", "namespace { struct C { int a[4]; }; }")
ent("n13-alias", "using T = DEPS();", "using T = S;")
ent("n14-namespace-alias", "namespace al = DEPNS();", "namespace al = detail;")
ent("n15-unnamed-enum", "enum { e1 = DEPK() };", "enum { e1 = 4 };", "", 4, "", "legacy::e1")
ent("n16-static-fn-header", "int f() { return DEPK() + e() - 4; }", "int g() { return e(); }", "", 4, L % "static int e() { return 4; }", "legacy::f()")
ent("n17-instantiation-fwd", "template <> int t<4>() { return DEPK(); }", "template <> int t<4>(); int g() { return t<4>(); }", "", 4, L % "template <int N> int t() { return 0; } int g();", "legacy::g()")
ent("n18-block-extern-decl", "int e() { return DEPK(); }", "int g() { extern int e(); return e(); }", "", 4, L % "int g();", "legacy::g()")
ent("n19-friend-first-decl", "int e(int) { return DEPK(); }", "struct F { friend int e(int); }; int e(int); int g() { return e(0); }", "", 4, L % "int g();", "legacy::g()")
# --- the same collisions when the stay is known at the first fold (a function no owned file defines stays), so that a
# judge-driven run reads the collision too
STAY = "int f() { return 0; }"
two("p01-assert-two-files", "static_assert(true);")
one("p02-assert-one-file", "static_assert(true);")
lone("p05-assert-same-text-other-type", "namespace { struct T { int a; }; }", "static_assert(sizeof(T) < 9);")
two("p07-directive-two-files", "using namespace detail;")
one("p08-directive-one-file", "using namespace detail;")
two("p11-asm-two-files", 'asm("");')
one("p10-directive-in-unnamed-ns-one-file", "namespace { using namespace detail; }")
one("p04-assert-in-unnamed-ns-one-file", "namespace { static_assert(true); }")
lone("p16-assert-names-a-mover", "struct X {};", "static_assert(sizeof(X) == 1);")
lone("p16b-directive-names-a-mover", "namespace in {}", "using namespace in;")
put("p17-assert-three-files-one-stays", a=L % (STAY + " static_assert(true);") + M % 0, b=L % "static_assert(true);" + AP + EL, c=L % "static_assert(true);")
put("p20-assert-header-stays", h1=L % ("inline " + STAY + " static_assert(true);"), a='#include "h1.h"\n' + M % 0, b='#include "h1.h"\n' + L % "static_assert(true);" + AP + EL)
put("d2-directive-read-by-third-block", 1, h1=L % DV, a='#include "h1.h"\n' + L % (STAY + " using namespace n1;") + AP + L % "using namespace n1;" + AP + L % "int user() { return k(0); }" + "int main() { return legacy::user(); }\n")
# --- one written place, read under two openings: the location is the same and the sides are not
def inc(name, body, exp=0):
    put(name, exp, a="namespace legacy {\n" + STAY + "\n#include \"x.inc\"\n}\n" + AP + "namespace legacy {\n#include \"x.inc\"\n}\n" + AP + EL + M % 0)
    (R / name / "x.inc").write_text(body + "\n")
inc("p30-included-assert-two-openings", "static_assert(true);")
inc("p31-included-directive-two-openings", "using namespace detail;")
put("p32-macro-writes-two-asserts", a="#define TWO static_assert(true); static_assert(true);\n" + L % (STAY + " TWO") + AP + L % "TWO" + AP + EL + M % 0)
put("p33-macro-writes-two-openings", a="#define TWO namespace legacy { int f() { return 0; } static_assert(true); } namespace legacy { static_assert(true); }\nTWO\n" + AP + EL + M % 0)
# --- explicit instantiations beside a known stay
put("p40-extern-template-two-files", 4, h1=L % Q, a='#include "h1.h"\n' + L % (STAY + " extern template struct Q<4>;") + M % "legacy::Q<4>().v()", b='#include "h1.h"\n' + L % "template struct Q<4>;" + EL)
put("p41-extern-template-one-file", 4, h1=L % Q, a='#include "h1.h"\n' + L % (STAY + " extern template struct Q<4>;") + AP + L % "extern template struct Q<4>;" + M % "legacy::Q<4>().v()", b='#include "h1.h"\n' + L % "template struct Q<4>;" + EL)
put("p42-instantiation-of-global-template", 4, h1="template <int N> struct G { int v() { return N; } };\n", a='#include "h1.h"\n' + L % (STAY + " extern template struct ::G<4>;") + M % "G<4>().v()", b='#include "h1.h"\n' + "template struct G<4>;\n" + EL)
# --- named entities declared again beside a known stay
put("p50-function-declared-in-both", 4, a=L % (STAY + " int e();") + M % "legacy::e()", b=L % "int e() { return 4; }" + EL)
put("p51-variable-declared-in-both", 4, a=L % (STAY + " extern int e;") + M % "legacy::e", b=L % "int e = 4;" + EL)
put("p52-c-function-declared-in-both", 4, a=L % (STAY + ' extern "C" int e();') + M % "legacy::e()", b=L % 'extern "C" int e() { return 4; }' + EL)
put("p53-class-declared-in-both", 4, a=L % (STAY + " struct C { int m(); };") + M % "legacy::C().m()", b=L % "struct C { int m(); }; int C::m() { return 4; }" + EL)
put("p54-template-declared-in-both", 4, a=L % (STAY + " template <class T> int e(T); extern template int e(int);") + M % "legacy::e(0)", b=L % "template <class T> int e(T) { return 4; } template int e(int);" + EL)
put("p55-using-declaration-in-both", a=L % (STAY + " using detail::inner;") + M % 0, b=L % "using detail::inner;" + EL)
put("p56-alias-in-both", a=L % (STAY + " namespace al = detail; using T = S;") + M % 0, b=L % "namespace al = detail; using T = S;" + EL)
put("p57-static-function-in-both", 4, a=L % (STAY + " static int e() { return 4; }") + M % "legacy::e()", b=L % "static int e() { return 4; } int g() { return e(); }" + EL)
# --- a directive for a namespace outside the rule; ::k(...) returns 2, ext::k(long) 1: the answer is the directive's side
EX = "namespace ext { inline int k(long) { return 1; } } inline int k(...) { return 2; }\n"
UX = "using namespace ext;"; USER = "int user() { return k(0); }"
def ext(name, a, b=None, main="legacy::user()", pol="stay legacy::f\n"):
    kw = dict(b='#include "h1.h"\n' + b) if b else {}
    put(name, 1, h1=EX, a='#include "h1.h"\n' + a + M % main, **kw); (R / name / "policy").write_text(pol)
ext("d3-tied-directive-loses-its-user", L % (STAY + " " + UX) + AP + L % UX + AP + L % USER)
ext("d4-tied-directive-loses-its-user-two", L % (STAY + " " + UX) + "namespace legacy { int user(); }\n", L % UX + AP + L % USER)
ext("d5-stayer-reads-a-moving-directive", L % UX + AP + L % USER + AP + L % (STAY + " " + UX), pol="stay legacy::f\nstay legacy::user\n")
ext("d6-control-no-second-directive", L % UX + AP + L % USER, pol="stay legacy::user\n")
ext("d7-control-directive-stays-user-moves", L % (STAY + " " + UX) + AP + L % USER)
# --- a type found through the directive; an outer ::E of another size is what the name finds without it
GE = "struct E { char c[2]; };\n"; IN = "namespace n1 { struct E { char c[1]; }; }"; US = "int user() { return sizeof(E); }"
def typ(name, dep, two=False, stay=STAY, pol="stay legacy::f\n"):
    put(name, 1, h1=GE + ("" if dep else L % IN), a='#include "h1.h"\n' + L % (stay + " using namespace n1;") + (L % "int user();" if two else AP + L % "using namespace n1;" + AP + L % US) + M % "legacy::user()",
        **(dict(b='#include "h1.h"\n' + L % "using namespace n1;" + AP + L % US) if two else {}))
    if dep: (R / name / "dep/dep.h").write_text(DEP + L % IN)
    (R / name / "policy").write_text(pol)
typ("d8-type-through-directive", False)
typ("d8b-type-through-directive-two", False, True)
typ("d9-type-through-directive-to-a-dependency", True)
typ("d9b-type-through-directive-to-a-dependency-two", True, True)
# --- no policy: a dependency's template finds hook by its argument, so hook stays from the first fold on
put("h1-adl-stay-assert-two-files", 4, a=L % "int hook(const B &) { return 4; } static_assert(true);" + M % "legacy::call(legacy::B())", b=L % "static_assert(true);" + AP + EL)
(R / "h1-adl-stay-assert-two-files/dep/dep.h").write_text(DEP + L % "template <class T> int call(const T &t) { return hook(t); }")
# --- what a tie costs: the tied copy shares a macro invocation, or an opening, with movers
two("p70-tie-inside-a-macro-with-a-mover", "static_assert(true);", "BOTH")
(R / "p70-tie-inside-a-macro-with-a-mover/b.cpp").write_text('#include "dep/dep.h"\n#define BOTH static_assert(true); int g() { return 0; }\n' + L % "BOTH" + AP + EL)
two("p71-tie-between-movers", "static_assert(true);", "int g() { return 0; } static_assert(true); int h() { return 0; }")
# --- a tied directive in the middle of an opening that moves, read after it: own, dependency and outside namespaces
def mid(name, dep, body="int g() { return 0; } using namespace n1; " + US, hdr=None, use="using namespace n1;"):
    put(name, 1, h1=hdr or (GE + ("" if dep else L % IN)), a='#include "h1.h"\n' + L % (STAY + " " + use) + L % "int user();" + M % "legacy::user()", b='#include "h1.h"\n' + body if "\n" in body else '#include "h1.h"\n' + L % body)
    if dep: (R / name / "dep/dep.h").write_text(DEP + L % IN)
mid("p72-tied-directive-between-movers", False)
mid("p72b-tied-directive-between-movers-dependency", True)
mid("p73-tied-directive-in-a-macro-with-a-mover", False, "#define BOTH using namespace n1; int g() { return 0; }\n" + L % ("BOTH " + US))
mid("p74-tied-directive-between-movers-outside", False, "int g() { return 0; } using namespace ext; " + USER, EX, UX)
mid("p76-control-one-directive-between-movers-outside", False, "int g() { return 0; } using namespace ext; " + USER, EX, "")
mid("p77-control-one-directive-first-outside", False, "using namespace ext; " + USER, EX, "")
mid("p75-tied-directive-first-then-nested", False, "using namespace n1; namespace deep { " + US + " } int user() { return deep::user(); }")
# --- consteval blocks (C++26)
two("p80-consteval-block-two-files", "consteval { static_assert(true); }")
one("p81-consteval-block-one-file", "consteval { static_assert(true); }")
for d in R.iterdir():
    if d.name[0] == "p" or d.name[:2] == "d2": (d / "policy").write_text("stay legacy::f\n")
