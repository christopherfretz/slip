# review-247 shapes. here = files as written; dep = owned files replaced (OWN_X 0, hooks pop M).
p, q = push("M"), pop("M")
POPM = '#define OWN_HOOK _Pragma("pop_macro(\\"M\\")")\n'
HK = ("own/hooks.h", "#define OWN_HOOK\n")
X1 = ("own/hooks.h", "#define OWN_X 1\n")
DX = {"own/hooks.h": "#define OWN_X 0\n"}
D = {"own/hooks.h": POPM}
EV = f'#define M 1\n{p}#undef M\n#define M 0\nOWN_HOOK\n'
OP = '#pragma once\n#if PASS == 2\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n'
IP = '#if PASS == 2\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n'
GP = '#ifndef G_H\n#define G_H\n#if PASS == 2\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#endif\n'
WMAIN = '#include "own/hooks.h"\n#include "own/own.h"\n#include "dep/dep.h"\n#include "own/w.h"\nint u(acme::T* p) { return p->v; }\n'
FMAIN = '#include "own/own.h"\nint u(acme::T* p) { return p->v; }\n'
def head(c, inc):
    return f'#define PASS 1\n#if {c}\n#{inc}\n#endif\n#undef PASS\n#define PASS 2\n'
def once_if(c):
    return f'#if {c}\n#pragma once\n#endif\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n'
OIF = once_if("OWN_X")
# test fixture of vc1 (wp247_once_and_guard_skip_controls), not cases.py's
GC = "#ifndef G_H\n#define G_H\nint dep_f(acme::T*);\n#endif\n"
case("vc1_test_fixture", '#include "g.h"\n#include "g.h"\n', [HK, ("dep/g.h", GC)], HMAIN, {}, argv=["-DG_H"], dep_argv=[], whole=True)
# R1: a once file reached through two spellings
case("r1a_dotdot_once_infl", '#include "o.h"\n#include "../dep/o.h"\n', [X1, ("dep/o.h", OIF)], HMAIN, DX, whole=True)
case("r1b_symlink_once_infl", '#include "o.h"\n#include "l.h"\n', [X1, ("dep/o.h", OIF)], HMAIN, DX, whole=True,
     links=[("dep/l.h", "o.h")])
case("r1c_symlink_entry_infl_owned_skip", EV + head("!M", 'include "l.h"'), [HK, ("dep/o.h", OP), ("own/w.h", '#include "../dep/o.h"\n')], WMAIN, D, whole=True,
     links=[("dep/l.h", "o.h")])
case("r1d_symlink_dir_infl_owned_skip", EV + head("!M", 'include "o.h"'), [HK, ("dep/o.h", OP), ("own/w.h", '#include "../dep/sub/o.h"\n')], WMAIN, D, whole=True,
     links=[("dep/sub", ".")])
case("r1e_owned_symlink_to_ro", EV + head("!M", 'include "o.h"'), [HK, ("dep/o.h", OP), ("own/w.h", '#include "lo.h"\n')], WMAIN, D, whole=True,
     links=[("own/lo.h", "../dep/o.h")])
case("r1f_symlink_guard_infl_owned_skip", EV + head("!M", 'include "lg.h"'), [HK, ("dep/g.h", GP), ("own/w.h", '#include "../dep/g.h"\n')], WMAIN, D, whole=True,
     links=[("dep/lg.h", "g.h")])
# R2: a guard macro an owned header #undefs before the second include
U = '#include "g.h"\n#include "../own/u.h"\n#define PASS 2\n#include "g.h"\n'
G2 = '#ifndef G_H\n#define G_H\n#ifdef PASS\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#endif\n'
case("r2a_owned_undef_here", U, [HK, ("dep/g.h", G2), ("own/u.h", "#undef G_H\n")], HMAIN, {"own/u.h": ""}, whole=True)
case("r2b_owned_undef_there", U, [HK, ("dep/g.h", G2), ("own/u.h", "")], HMAIN, {"own/u.h": "#undef G_H\n"}, whole=True)
case("r2c_owned_undef_then_owned_include", '#include "g.h"\n#define PASS 2\n', [HK, ("dep/g.h", G2), ("own/w.h", '#undef G_H\n#include "../dep/g.h"\n')], WMAIN, {"own/w.h": '#include "../dep/g.h"\n'}, whole=True)
case("r2d_owned_undef_under_owned_if", U, [X1, ("dep/g.h", G2), ("own/u.h", "#if OWN_X\n#undef G_H\n#endif\n")], HMAIN, DX, whole=True)
case("r2e_owned_define_guard_first", '#define PASS 2\n#include "g.h"\n', [("own/hooks.h", "#define G_H\n"), ("dep/g.h", G2)], HMAIN, {"own/hooks.h": ""}, whole=True)
# R3: #import of a guarded file from a forced include
case("r3a_forced_import_guarded_after_infl", EV + head("!M", 'include "g.h"'), [HK, ("dep/g.h", GP), ("own/f.h", '#import "../dep/g.h"\n')], FMAIN, D, whole=True,
     argv=["-include", "own/hooks.h", "-include", "dep/dep.h", "-include", "own/f.h"])
case("r3b_forced_import_unguarded_after_infl", EV + head("!M", 'include "i.h"'), [HK, ("dep/i.h", IP), ("own/f.h", '#import "../dep/i.h"\n')], FMAIN, D, whole=True,
     argv=["-include", "own/hooks.h", "-include", "dep/dep.h", "-include", "own/f.h"])
case("r3c_forced_import_first_then_infl_include", '#define PASS 2\n#if !M\n#include "i.h"\n#endif\n', [HK, ("dep/i.h", IP), ("own/f.h", '#define PASS 1\n#import "../dep/i.h"\n#undef PASS\n')], FMAIN, D, whole=True,
     argv=["-include", "own/hooks.h", "-include", "own/f.h", "-include", "dep/dep.h"])
case("r3d_forced_ro_import_owned_ifdef", '#define PASS 1\n#if OWN_X\n#import "i.h"\n#endif\n#undef PASS\n#define PASS 2\n#include "i.h"\n', [X1, ("dep/i.h", IP)], FMAIN, DX, whole=True,
     argv=["-include", "own/hooks.h", "-include", "dep/dep.h"])
case("r3e_imacros_once", '#define PASS 2\n#include "o.h"\n', [HK, ("dep/o.h", OP)], HMAIN, {}, whole=True,
     argv=["-imacros", "dep/o.h"])
# R4: a once under #if __has_include(...)
case("r4a_has_include_owned_literal", '#include "o.h"\n#include "o.h"\n', [HK, ("dep/o.h", once_if('__has_include("../own/flag.h")')), ("own/flag.h", "")], HMAIN, {"own/flag.h": None}, whole=True)
case("r4b_has_include_owned_macro", '#include "o.h"\n#include "o.h"\n', [("own/hooks.h", '#define OWN_HDR "o.h"\n'), ("dep/o.h", once_if('__has_include(OWN_HDR)'))], HMAIN, {"own/hooks.h": '#define OWN_HDR "nonexist.h"\n'}, whole=True)
case("r4c_has_include_ro_ctl", '#include "o.h"\n#include "o.h"\n', [HK, ("dep/o.h", once_if('__has_include("o.h")'))], HMAIN, {}, whole=True)
case("r4d_has_include_next_owned", '#include "o.h"\n#include "o.h"\n', [HK, ("dep/o.h", once_if('__has_include(<own_flag.h>)')), ("own/own_flag.h", "")], HMAIN, {"own/own_flag.h": None}, whole=True,
     argv=["-Iown"])
# Q4 over-refusal: owned include of a read-only guarded header, clean, after an entry in an owned group
case("o1_owned_group_then_owned_include", '#define PASS 2\n', [X1, ("dep/g.h", GP), ("own/w.h", '#if OWN_X\n#include "../dep/g.h"\n#endif\n#include "../dep/g.h"\n')], WMAIN, DX, whole=True)
case("o2_ro_header_twice_from_owned", '#define PASS 2\n', [HK, ("dep/g.h", GP), ("own/w.h", '#include "../dep/g.h"\n#include "../dep/g.h"\n')], WMAIN, {}, whole=True)
case("o3_guard_def_in_ro_group_reading_owned_ifdef_ctl", '#define PASS 2\n#ifdef OWN_X\n#include "g.h"\n#endif\n', [X1, ("dep/g.h", GP), ("own/w.h", '#include "../dep/g.h"\n')], WMAIN, {"own/hooks.h": "#define OWN_X 1\n"}, whole=True)
# second batch
GCMD = '#ifndef G_H\n#ifdef CMD_G\n#define G_H\n#endif\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n#endif\n'
case("vc5_cmdline_guard_define", '#include "g.h"\n#include "g.h"\n', [HK, ("dep/g.h", GCMD)], HMAIN, {}, argv=["-DCMD_G"], dep_argv=[], whole=True)
case("r5_once_in_else_branch", '#include "o.h"\n#include "o.h"\n', [X1, ("dep/o.h", '#if !OWN_X\n#else\n#pragma once\n#endif\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n')], HMAIN, {"own/hooks.h": ""}, whole=True)
case("r2f_taken_ro_group_reads_owned", '#ifdef OWN_X\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n', [X1], HMAIN, {"own/hooks.h": ""}, whole=True)
case("o3b_ro_ifdef_owned_then_owned_include", '#define PASS 2\n#ifdef OWN_X\n#include "g.h"\n#endif\n', [X1, ("dep/g.h", GP), ("own/w.h", '#include "../dep/g.h"\n')], WMAIN, {"own/hooks.h": ""}, whole=True)
FMT = '#ifndef FMT_H\n#define FMT_H\nint fmt_f(acme::T*);\n#endif\n'
case("o4_feature_macro_then_owned_include", '#include "../own/own.h"\n#ifdef OWN_FEATURE\n#include "fmt.h"\n#endif\nint dep_f(acme::T*);\n', [("own/hooks.h", "#define OWN_FEATURE\n"), ("dep/fmt.h", FMT), ("own/w.h", '#include "../dep/fmt.h"\n')], WMAIN, {"own/hooks.h": ""}, whole=True)
