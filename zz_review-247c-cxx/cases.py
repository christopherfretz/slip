# re-check 247c: own variant probes of "a once or guard skip whose effect depends on
# command-line input is accepted without a finding". here = with the flags; dep = without.
HK = ("own/hooks.h", "#define OWN_HOOK\n")
X1 = ("own/hooks.h", "#define OWN_X 1\n")
OP = '#pragma once\n#if PASS == 2\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n'
IP = '#if PASS == 2\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n'
GP = '#ifndef G_H\n#define G_H\n#if PASS == 2\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#endif\n'
GS = '#ifndef G_H\n#define G_H\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n#endif\n'
TWICE = '#include "o.h"\n#include "o.h"\n'
GTWICE = '#include "g.h"\n#include "g.h"\n'
WMAIN = '#include "own/hooks.h"\n#include "own/own.h"\n#include "dep/dep.h"\n#include "own/w.h"\nint u(acme::T* p) { return p->v; }\n'
def once_if(c):
    return f'#if {c}\n#pragma once\n#endif\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n'
def deep(t): return t.replace("../own/own.h", "../../own/own.h")
def guard_if(c):
    return f'#ifndef G_H\n#if {c}\n#define G_H\n#endif\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n#endif\n'
case("m2a_def_chain_once", "#ifdef CMD_D\n#define L1 1\n#endif\n#if L1\n#define L2 1\n#endif\n" + TWICE, [HK, ("dep/o.h", once_if("defined(L2)"))], HMAIN, argv=["-DCMD_D"], dep_argv=[], whole=True)
case("m2b_expand_chain_once", "#define L1 CMD_V\n#define L2 L1\n" + TWICE, [HK, ("dep/o.h", once_if("L2 > 1"))], HMAIN, argv=["-DCMD_V=2"], dep_argv=[], whole=True)
case("m2c_expand_chain_guard", "#define L1 CMD_V\n#define L2 L1\n" + GTWICE, [HK, ("dep/g.h", guard_if("L2 > 1"))], HMAIN, argv=["-DCMD_V=2"], dep_argv=[], whole=True)
case("m2d_fnlike_chain_once", "#define CHK(x) ((x) > 1)\n#define L2 CHK(CMD_V)\n" + TWICE, [HK, ("dep/o.h", once_if("L2"))], HMAIN, argv=["-DCMD_V=2"], dep_argv=[], whole=True)
case("m2e_def_chain_guard_value", "#ifdef CMD_D\n#define L1 2\n#else\n#define L1 0\n#endif\n#define L2 L1\n" + GTWICE, [HK, ("dep/g.h", guard_if("L2 > 1"))], HMAIN, argv=["-DCMD_D"], dep_argv=[], whole=True)
case("n1_include_next_guard", "#include <g.h>\n#include <g.h>\n", [HK, ("dep/a/g.h", "#include_next <g.h>\n"), ("dep/b/g.h", deep(guard_if("defined(CMD_G)")))], HMAIN, argv=["-Idep/a", "-Idep/b", "-DCMD_G"], dep_argv=["-Idep/a", "-Idep/b"], whole=True)
case("n2_include_next_once", "#include <o.h>\n#include <o.h>\n", [HK, ("dep/a/o.h", "#include_next <o.h>\n"), ("dep/b/o.h", deep(once_if("defined(CMD_ONCE)")))], HMAIN, argv=["-Idep/a", "-Idep/b", "-DCMD_ONCE"], dep_argv=["-Idep/a", "-Idep/b"], whole=True)
case("n3_include_next_under_cmd_group", "#define PASS 2\n#include <g.h>\n", [HK, ("dep/a/g.h", "#ifdef CMD_X\n#undef PASS\n#include_next <g.h>\n#define PASS 2\n#endif\n#include_next <g.h>\n"), ("dep/b/g.h", deep(GP))], HMAIN, argv=["-Idep/a", "-Idep/b", "-DCMD_X"], dep_argv=["-Idep/a", "-Idep/b"], whole=True)
case("f1_forced_ro_undef_guard", '#include "g.h"\n', [HK, ("dep/g.h", GS), ("dep/pch.h", '#include "g.h"\n#undef G_H\n')], HMAIN, argv=["-include", "dep/pch.h"], dep_argv=[], whole=True)
case("f2_forced_own_undef_guard", '#include "g.h"\n', [HK, ("dep/g.h", GS), ("own/pch.h", '#include "../dep/g.h"\n#undef G_H\n')], HMAIN, argv=["-include", "own/pch.h"], dep_argv=[], whole=True)
case("f3_forced_undef_predefine_once", TWICE, [HK, ("dep/o.h", once_if("!defined(__STDC_HOSTED__)")), ("dep/u.h", "#undef __STDC_HOSTED__\n")], HMAIN, argv=["-include", "dep/u.h"], dep_argv=[], whole=True)
case("f4_forced_undef_of_cmd_def_guard", GTWICE, [HK, ("dep/g.h", guard_if("!defined(CMD_K)")), ("dep/u.h", "#undef CMD_K\n")], HMAIN, argv=["-DCMD_K", "-include", "dep/u.h"], dep_argv=["-DCMD_K"], whole=True)
case("f5_pch_transitive_guard", '#define PASS 2\n#include "g.h"\n', [HK, ("dep/g.h", GP), ("dep/pch.h", '#include "g.h"\n')], HMAIN, argv=["-include", "dep/pch.h"], dep_argv=[], whole=True)
case("f6_forced_own_undef_guard_def", GTWICE, [HK, ("dep/g.h", guard_if("!defined(CMD_K)")), ("own/u.h", "#undef CMD_K\n")], HMAIN, argv=["-DCMD_K", "-include", "own/u.h"], dep_argv=["-DCMD_K"], whole=True)
case("f7_forced_undef_guard_reentered_then_skipped", '#define PASS 2\n#include "g.h"\n#include "g.h"\n', [HK, ("dep/g.h", GP), ("dep/pch.h", '#include "g.h"\n#undef G_H\n')], HMAIN, argv=["-include", "dep/pch.h"], dep_argv=[], whole=True)
case("t1_include_under_cmd_group_guard", '#ifdef CMD_X\n#include "g.h"\n#endif\n#define PASS 2\n#include "g.h"\n', [HK, ("dep/g.h", GP)], HMAIN, argv=["-DCMD_X"], dep_argv=[], whole=True)
case("t2_import_under_cmd_group", '#define PASS 1\n#ifdef CMD_X\n#import "i.h"\n#endif\n#undef PASS\n#define PASS 2\n#include "i.h"\n', [HK, ("dep/i.h", IP)], HMAIN, argv=["-DCMD_X"], dep_argv=[], whole=True)
case("t3_include_under_cmd_group_once", '#ifdef CMD_X\n#include "o.h"\n#endif\n#define PASS 2\n#include "o.h"\n', [HK, ("dep/o.h", OP)], HMAIN, argv=["-DCMD_X"], dep_argv=[], whole=True)
case("l1_absence_once", "#ifndef CMD_NO\n#define L1\n#endif\n" + TWICE, [HK, ("dep/o.h", once_if("!defined(L1)"))], HMAIN, argv=["-DCMD_NO"], dep_argv=[], whole=True)
case("l2_absence_guard", GTWICE, [HK, ("dep/g.h", '#ifndef G_H\n#ifndef CMD_NO\n#define G_GATE\n#endif\n#ifndef G_GATE\n#define G_H\n#endif\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n#endif\n')], HMAIN, argv=["-DCMD_NO"], dep_argv=[], whole=True)
case("d1_once_owned_or_cmd", TWICE, [X1, ("dep/o.h", once_if("OWN_X || defined(CMD_ONCE)"))], HMAIN, dep={"own/hooks.h": ""}, argv=["-DCMD_ONCE"], dep_argv=[], whole=True)
case("d2_guard_owned_and_cmd", GTWICE, [X1, ("dep/g.h", guard_if("OWN_X && defined(CMD_G)"))], HMAIN, dep={"own/hooks.h": ""}, argv=["-DCMD_G"], dep_argv=["-DCMD_G"], whole=True)
case("d3_owned_skip_of_cmd_once", '#if defined(OWN_X)\n#include "o.h"\n#endif\n', [X1, ("dep/o.h", once_if("defined(CMD_ONCE)")), ("own/w.h", '#include "../dep/o.h"\n')], WMAIN, argv=["-DCMD_ONCE"], dep_argv=[], whole=True)
case("k1_owned_ctx_skip_of_cmd_once", '#include "o.h"\n', [HK, ("dep/o.h", once_if("defined(CMD_ONCE)")), ("own/w.h", '#include "../dep/o.h"\n')], WMAIN, argv=["-DCMD_ONCE"], dep_argv=[], whole=True)
case("k2_owned_ctx_skip_of_cmd_guard", '#include "g.h"\n', [HK, ("dep/g.h", guard_if("defined(CMD_G)")), ("own/w.h", '#include "../dep/g.h"\n')], WMAIN, argv=["-DCMD_G"], dep_argv=[], whole=True)
