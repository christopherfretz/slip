#!/usr/bin/env python3
"""Writes cases/<name>/{a.cpp[,b.cpp][,own.h],dep/dep.h,expect}. dep/ is read-only, the rest owned. Every <name> has a
twin <name>-two with a second TU, b.cpp, that holds one unrelated mover. expect = the program's exit code."""
import pathlib
R = pathlib.Path(__file__).parent / "cases"
DEP = """#pragma once
namespace legacy {
struct B { static constexpr int k() { return 4; } int m() { return 3; } };
struct S : B {};
enum class RE { r1 = 4 };
namespace detail { inline constexpr int inner = 4; }
template <int N> struct DQ { static constexpr int v = N; };
template <int N> int dt() { return N; }
template <int N> int dv = N;
template <class T> struct DG { DG(T, int) {} DG(T *) {} };
}
#define DEPK() B::k()
#define DEPNS() detail
#define DEPE() RE
#define DEPU() detail::inner
#define DEPS() S
"""
MOVER = "// apart\n// apart\nnamespace legacy { int unrelated() { return 0; } }\n"
M0 = "int main() { return 0; }\n"
c = {}
def add(name, body, own=None, main=M0, mover=True):
    a = '#include "dep/dep.h"\n' + ('#include "own.h"\n' if own else "") + body + main + (MOVER if mover else "")
    c[name] = (a, own)
L = "namespace legacy { %s }\n"
SA = "static_assert(DEPK() == 4);"
# declaration kinds that the opening holds alone
add("k01-static-assert", L % SA)
add("k02-using-directive", L % "using namespace DEPNS();")
add("k03-using-enum", L % "using enum DEPE();")
add("k04-namespace-alias", L % "namespace al = DEPNS();")
add("k05-using-declaration", L % "using DEPU();")
add("k06-type-alias", L % "using T = DEPS();")
add("k07-static-assert-in-extern-c", L % ('extern "C" { ' + SA + " }"))
add("k08-static-assert-in-extern-cxx", L % ('extern "C++" { ' + SA + " }"))
add("k09-static-assert-in-nested-namespace", L % ("namespace inner { " + SA + " }"))
add("k10-static-assert-in-inline-namespace", L % ("inline namespace v1 { " + SA + " }"))
add("k11-static-assert-in-anonymous-namespace", L % ("namespace { " + SA + " }"))
add("k12-explicit-inst-class-readonly-template", L % "template struct DQ<DEPK()>;")
add("k13-explicit-inst-function-readonly-template", L % "template int dt<DEPK()>();")
add("k14-explicit-inst-variable-readonly-template", L % "template int dv<DEPK()>;")
add("k15-extern-template-readonly-template", L % "extern template struct DQ<DEPK()>;")
OWNQ = L % "template <int N> struct Q { static constexpr int v = N; }; template <int N> int t() { return N; } template <int N> int vt = N;"
add("k16-explicit-inst-class-owned-template", OWNQ + "// apart\n" + L % "template struct Q<DEPK()>;")
add("k17-explicit-inst-function-owned-template", OWNQ + "// apart\n" + L % "template int t<DEPK()>();")
add("k18-explicit-inst-variable-owned-template", OWNQ + "// apart\n" + L % "template int vt<DEPK()>;")
add("k19-enum-underlying", L % "enum E : decltype(DEPK()) { e };")
add("k20-opaque-enum-underlying", L % "enum E : decltype(DEPK());")
add("k21-unnamed-enum", L % "enum { e = DEPK() };")
add("k22-anonymous-union", L % "static union { int au[DEPK()]; };")
add("k23-alignas-variable", L % "alignas(DEPK()) int v;")
add("k24-deduction-guide-owned-template", L % "template <class T> struct G { G(T *) {} }; template <class T> G(T (&)[DEPK()]) -> G<T>;")
add("k25-deduction-guide-readonly-template", L % "template <class T> DG(T (&)[DEPK()]) -> DG<T>;")
add("k26-concept", L % "template <class T> concept C = DEPK() == 4;")
add("k27-explicit-specialization-readonly-template", L % "template <> struct DQ<DEPK()> { static constexpr int v = 4; };")
add("k28-variable", L % "int v = DEPK();")
add("k29-structured-binding", L % "struct P { int a, b; }; auto [x, y] = P{DEPK(), 1};")
add("k30-static-assert-in-header", "", own="#pragma once\n" + L % SA)
add("k31-static-assert-global-after-directive", "using namespace legacy;\n" + SA + "\n")
add("k32-lambda-in-static-assert", L % "static_assert([](auto *p) { return p->B::k(); }(static_cast<S *>(nullptr)) == 4);")
add("k33-lambda-in-enum-underlying", L % "enum E : decltype([](auto *p) { return p->B::k(); }(static_cast<S *>(nullptr))) { e = 4 };")
add("k34-lambda-in-explicit-inst-readonly-template", L % "template struct DQ<[](auto *p) { return p->B::k(); }(static_cast<S *>(nullptr))>;")
# what else the opening holds
add("m1-static-assert-beside-mover", L % ("int f() { return 0; } " + SA))
add("m2-static-assert-between-movers", L % ("int f() { return 0; }\n" + SA + "\nint g() { return 0; }"))
add("m3-static-assert-beside-stayer", L % ("int f() { return DEPK(); } " + SA))
add("m4-static-assert-beside-stayer-and-mover", L % ("int f() { return DEPK(); }\n" + SA + "\nint g() { return 0; }"))
add("m5-two-static-asserts", L % (SA + "\nstatic_assert(DEPK() != 5);"))
# the refused site shares its opening with a unit; a second opening holds no unit and no refused site
for n, d in dict(w1="static_assert(true);", w2="using namespace detail;", w3=";", w4='asm("");', w5="", w6="namespace al = detail;", w7="using enum RE;").items():
    add(n + "-other-opening-without-unit", L % ("int f() { return 0; } " + SA) + "// apart\n" + L % d)
# controls: move today
add("c1-static-assert-direct-site", L % "static_assert(B::k() == 4);")
add("c2-static-assert-no-site", L % "static_assert(true);")
add("c3-static-assert-stringized-site", "#define STR(x) (#x[0] ? (x) : 0)\n" + L % "static_assert(STR(B::k()) == 4);")
add("c4-using-directive-direct", L % "using namespace detail;")
add("c5-using-enum-direct", L % "using enum RE;")
for n, (a, own) in c.items():
    for two in (False, True):
        d = R / (n + "-two" * two); (d / "dep").mkdir(parents=True, exist_ok=True)
        (d / "a.cpp").write_text(a); (d / "dep/dep.h").write_text(DEP); (d / "expect").write_text("0")
        if own: (d / "own.h").write_text(own)
        if two: (d / "b.cpp").write_text('#include "dep/dep.h"\n' + ('#include "own.h"\n' if own else "") + "namespace legacy { int elsewhere() { return 0; } }\n")
# question (2): the destination already has another B, so the re-opened static_assert would resolve silently to it
s = R / "s1-silent-rebind"
for two in (False, True):
    d = R / ("s1-silent-rebind" + "-two" * two); (d / "dep").mkdir(parents=True, exist_ok=True)
    (d / "dep/dep.h").write_text(DEP + "namespace acme { struct B { static constexpr int k() { return 4; } }; }\n")
    (d / "a.cpp").write_text('#include "dep/dep.h"\n' + L % SA + M0 + MOVER); (d / "expect").write_text("0")
    if two: (d / "b.cpp").write_text('#include "dep/dep.h"\nnamespace legacy { int elsewhere() { return 0; } }\n')
# the next refusal: one content key, one copy staying and one moving (spec 2.2 Collision)
def put(name, a, b=None):
    d = R / name; (d / "dep").mkdir(parents=True, exist_ok=True); (d / "dep/dep.h").write_text(DEP); (d / "expect").write_text("0")
    (d / "a.cpp").write_text('#include "dep/dep.h"\n' + a + M0 + MOVER)
    if b: (d / "b.cpp").write_text('#include "dep/dep.h"\n' + b)
EL = "namespace legacy { int elsewhere() { return 0; } }\n"
put("x1-same-assert-two-openings", L % SA + "// apart\n" + L % SA)
put("x2-same-assert-macro-and-direct", L % SA + "// apart\n" + L % "static_assert(B::k() == 4);")
put("x3-same-assert-macro-and-direct-two", L % SA, L % "static_assert(B::k() == 4);" + EL)
put("x4-same-plain-assert-other-tu-two", L % (SA + " static_assert(true);"), L % "static_assert(true);" + EL)
put("x5-control-function-stayer-same-assert-two", L % "int f() { return DEPK(); } static_assert(true);", L % "static_assert(true);" + EL)
put("x6-same-using-directive-two", L % ("int f() { return 0; } " + SA + " using namespace detail;"), L % "using namespace detail;" + EL)
put("x7-plain-assert-beside-refused-two", L % (SA + "\nstatic_assert(true);\nint g() { return 0; }"), EL)
put("c6-control-function-between-movers-two", L % "int f() { return 0; }\nint h() { return DEPK(); }\nint g() { return 0; }", EL)
put("m6-static-assert-between-movers-own-lines-two", "namespace legacy {\nint f() { return 0; }\n" + SA + "\nint g() { return 0; }\n}\n", EL)
put("c7-control-function-between-movers-own-lines-two", "namespace legacy {\nint f() { return 0; }\nint h() { return DEPK(); }\nint g() { return 0; }\n}\n", EL)
put("m8-held-assert-names-a-mover-two", L % "struct X {};\nstatic_assert(DEPK() == 4 && sizeof(X) == 1);\nint g() { return 0; }", EL)
put("m9-held-assert-in-own-opening-names-a-mover-two", L % "struct X {};" + L % "static_assert(DEPK() == 4 && sizeof(X) == 1);", EL)
put("m10-held-lambda-assert-between-movers-two", L % "int f() { return 0; }\nstatic_assert([](auto *p) { return p->B::k(); }(static_cast<S *>(nullptr)) == 4);\nint g() { return 0; }", EL)
