import os, sys
B = "/Volumes/AgentWork/slip-helper/.build/review-180/c/probes/rules-owned"
RULE = "relocate legacy => :: acme\n"
OWNED = "# Every file owned.\nuse 1 via 1 direct 0\nmade acme::CondY\n"
def case(name, files, expect, owned=OWNED, ro="dep.h\n"):
    d = os.path.join(B, name); os.makedirs(d, exist_ok=True)
    files = dict(files)
    files.setdefault("rules.txt", RULE)
    files["readonly.txt"] = ro
    files["expect.txt"] = expect
    files["expect-owned.txt"] = owned
    for k, v in files.items():
        open(os.path.join(d, k), "w").write(v)
YG = "#ifndef Y_H\n#define Y_H 1\nnamespace NS { struct CondY { int v; }; }\n#endif\n"
def ab(pre):
    a = "#define NS legacy\n" + pre + "int u(legacy::CondY* p) { return p->v; }\n"
    b = "#define NS acme\n" + pre + "int u(acme::CondY* p) { return p->v; }\n"
    return {"a.cpp": a, "b.cpp": b}
IND = "# review-180c: want indeterminate <order> (owned-macro rule)\nindeterminate <order>\nuse 1 via 1 direct 0\nmade acme::CondY\n"
DET = "# review-180c: want determinate made\nuse 1 via 1 direct 0\nmade acme::CondY\n"
YD = '#include "y.h"\n#include "dep.h"\n'
TAIL = "namespace dep_ns { void take(int); }\n"
def dep(body): return {"y.h": YG, "dep.h": body + TAIL}
# --- Q1: attacks on the owned-macro rule
case("zz_r01-through-macro", {**ab(YD), **dep('#define DEP_HAVE_Y Y_H\n#if !DEP_HAVE_Y\n#include "y.h"\n#endif\n')}, IND)
case("zz_r01b-expansion-to-defined", {**ab(YD), **dep('#define DEP_WANT_Y !defined(Y_H)\n#if DEP_WANT_Y\n#include "y.h"\n#endif\n')}, IND)
case("zz_r01c-ifndef-alias", {**ab(YD), **dep('#define DEP_Y_GUARD Y_H\n#ifndef DEP_Y_GUARD\n#include "y.h"\n#endif\n')}, DET)
case("zz_r02-has-include-and-guard", {**ab(YD), **dep('#if __has_include("y.h") && !defined(Y_H)\n#include "y.h"\n#endif\n')}, IND)
case("zz_r02b-has-include-only", {**ab(YD), **dep('#if !__has_include("y.h")\n#include "y.h"\n#endif\n')}, DET)
# owned macro defined by an owned file reached only through a read-only file
case("zz_r03-owned-def-via-ro", {**ab('#include "dep0.h"\n#include "y.h"\n#include "dep.h"\n'), **dep('#ifdef OWN_CFG_NO_Y\n#else\n#include "y.h"\n#endif\n'),
  "dep0.h": '#include "own_cfg.h"\n', "own_cfg.h": "#define OWN_CFG_NO_Y 1\n"}, IND, ro="dep.h\ndep0.h\n")
# redefined in a read-only file before the condition (same / different value)
case("zz_r04-ro-redef-same", {**ab(YD), **dep('#define Y_H 1\n#ifndef Y_H\n#include "y.h"\n#endif\n')}, DET)
case("zz_r04b-ro-redef-diff", {**ab(YD), **dep('#undef Y_H\n#define Y_H 2\n#ifndef Y_H\n#include "y.h"\n#endif\n')}, DET)
case("zz_r04c-ro-cond-redef", {**ab(YD), **dep('#ifndef Y_H\n#define Y_H 2\n#endif\n#ifndef Y_H\n#include "y.h"\n#endif\n')}, IND)
# #elif / #else arms, nesting
case("zz_r06-elif-reads-owned", {**ab(YD), **dep('#if defined(DEP_NEVER)\n#elif !defined(Y_H)\n#include "y.h"\n#endif\n')}, IND)
case("zz_r06b-else-after-elif", {**ab(YD), **dep('#if 0\n#elif defined(Y_H)\n#else\n#include "y.h"\n#endif\n')}, IND)
case("zz_r06c-nested-inner", {**ab(YD), **dep('#define DEP_OUTER 1\n#ifdef DEP_OUTER\n#ifndef Y_H\n#include "y.h"\n#endif\n#endif\n')}, IND)
case("zz_r06d-nested-outer", {**ab(YD), **dep('#ifndef Y_H\n#ifdef DEP_ANY\n#endif\n#include "y.h"\n#endif\n')}, IND)
# laundering an owned macro through a read-only definition
case("zz_r07-launder-cond-define", {**ab(YD), **dep('#ifdef Y_H\n#define DEP_SKIP_Y 1\n#endif\n#ifndef DEP_SKIP_Y\n#include "y.h"\n#endif\n')}, IND)
case("zz_r07b-launder-cond-include", {**ab(YD), **dep('#ifdef Y_H\n#include "dep_skip.h"\n#endif\n#ifndef DEP_SKIP_Y\n#include "y.h"\n#endif\n'),
  "dep_skip.h": "#define DEP_SKIP_Y 1\n"}, IND, ro="dep.h\ndep_skip.h\n")
case("zz_r07c-launder-cond-undef", {**ab('#include "y.h"\n#include "dep_cfg.h"\n#include "dep.h"\n'), **dep('#ifdef Y_H\n#undef DEP_WANT_Y\n#endif\n#ifdef DEP_WANT_Y\n#include "y.h"\n#endif\n'),
  "dep_cfg.h": "#define DEP_WANT_Y 1\n"}, IND, ro="dep.h\ndep_cfg.h\n")
# --- Q2: neighbours of the sweep fixes
CFG = {"dep_cfg.h": "#define DEP_WANT_Y 1\n"}
RO2 = "dep.h\ndep_cfg.h\n"
DW = dep('#ifdef DEP_WANT_Y\n#include "y.h"\n#endif\n')
def own(lines): return ab('#include "y.h"\n#include "dep_cfg.h"\n' + lines + '#include "dep.h"\n')
case("zz_s01-undef-then-redefine", {**own('#undef DEP_WANT_Y\n#define DEP_WANT_Y 0\n'), **dep('#if DEP_WANT_Y\n#include "y.h"\n#endif\n'), **CFG}, IND, ro=RO2)
case("zz_s01b-undef-define-undef", {**own('#undef DEP_WANT_Y\n#define DEP_WANT_Y 2\n#undef DEP_WANT_Y\n'), **DW, **CFG}, IND, ro=RO2)
case("zz_s02-push-undef-pop", {**own('#pragma push_macro("DEP_WANT_Y")\n#undef DEP_WANT_Y\n#pragma pop_macro("DEP_WANT_Y")\n'), **DW, **CFG}, DET, ro=RO2)
case("zz_s02b-undef-push-define-pop", {**own('#undef DEP_WANT_Y\n#pragma push_macro("DEP_WANT_Y")\n#define DEP_WANT_Y 1\n#pragma pop_macro("DEP_WANT_Y")\n'), **DW, **CFG}, IND, ro=RO2)
case("zz_s02c-push-undef-push-pop", {**own('#pragma push_macro("DEP_WANT_Y")\n#undef DEP_WANT_Y\n#pragma push_macro("DEP_WANT_Y")\n#pragma pop_macro("DEP_WANT_Y")\n'), **DW, **CFG}, IND, ro=RO2)
case("zz_s02d-define-push-undef-pop", {**own('#undef DEP_WANT_Y\n#define DEP_WANT_Y 1\n#pragma push_macro("DEP_WANT_Y")\n#undef DEP_WANT_Y\n#define DEP_WANT_Y 1\n#undef DEP_WANT_Y\n'), **DW, **CFG}, IND, ro=RO2)
case("zz_s03-undef-in-skipped-group", {**own('#if 0\n#undef DEP_WANT_Y\n#endif\n'), **dep('#ifndef DEP_WANT_Y\n#include "y.h"\n#endif\n'), **CFG}, DET, ro=RO2)
# compound condition, three files' macros (self = y.h own guard is not on a tainted row here)
case("zz_s04-compound-three", {**ab('#include "y.h"\n#include "dep_cfg.h"\n#define OWN_MAIN_X 1\n#include "dep.h"\n'),
  **dep('#if defined(DEP_WANT_Y) && defined(OWN_MAIN_X) && !defined(DEP_NEVER)\n#else\n#include "y.h"\n#endif\n'), **CFG}, IND, ro=RO2)
print("ok")
# -D on the observer's command line (header lines)
def abargs(args, pre):
    d = ab(pre); return {k: f"// args: {args}\n" + v for k, v in d.items()}
case("zz_r05-cmdline-dep-flag", {**abargs("-DDEP_NO_Y", YD), **dep('#ifndef DEP_NO_Y\n#include "y.h"\n#endif\n')}, IND)
case("zz_r05b-cmdline-ext-guard", {**abargs("-DYP_H", YD), "y.h": "#pragma once\nnamespace NS { struct CondY { int v; }; }\n",
  "dep.h": '#ifndef YP_H\n#include "y.h"\n#endif\n' + TAIL}, IND)
print("ok2")
# --- Q4: realistic over-refusal: an owned X-macro over a read-only .def with default definitions
case("zz_t01-ro-def-owned-xmacro", {**ab('#include "y.h"\n#define HANDLE(n) case n:\nint sw(int k) { switch (k) {\n#include "dep.def"\nreturn 1; } return 0; }\n'),
  "y.h": YG, "dep.def": "#ifndef HANDLE\n#define HANDLE(n)\n#endif\nHANDLE(1)\nHANDLE(2)\n#undef HANDLE\n"}, DET, ro="dep.def\n")
# owned feature-test macro before a read-only system-like header
case("zz_t02-owned-feature-macro", {**ab('#define DEP_LEAN 1\n#include "y.h"\n#include "dep.h"\n'), **dep('#ifndef DEP_LEAN\nnamespace dep_ns { int extra(); }\n#endif\n')}, DET)
print("ok3")
# --- mutant c7: a rebuilt file's macro read by a read-only skip
case("zz_u01-rebuilt-macro-ro-skip", {**ab('#include "y.h"\n#include "gen.h"\n#include "dep.h"\n'), **dep('#ifndef GEN_HAS_Y\n#include "y.h"\n#endif\n'),
  "gen.h": "#define GEN_HAS_Y 1\n", "rebuilt.txt": "gen.h\n",
  "expect-undeclared.txt": DET}, IND)
print("ok4")
