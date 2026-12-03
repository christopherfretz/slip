# WP-247 variant probes (bug class: a once or guard skip whose effect depends on
# configuration input, accepted without a finding). `here` = files as written;
# `dep` = owned files replaced by the dependency's variants (hooks pop M, OWN_X 0).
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
def head(c, inc):
    return f'#define PASS 1\n#if {c}\n#{inc}\n#endif\n#undef PASS\n#define PASS 2\n'
def once_if(c):
    return f'#if {c}\n#pragma once\n#endif\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n'
TWICE = '#include "o.h"\n#include "o.h"\n'

# (a) nested includes
case("va1_nested_owned_ctx", EV + head("!M", 'include "mid.h"'),
     [HK, ("dep/o.h", OP), ("dep/mid.h", '#include "o.h"\n'), ("own/w.h", '#include "../dep/o.h"\n')], WMAIN, D, whole=True)
case("va2_nested_pragma", '#include "mid.h"\n#include "o.h"\n',
     [X1, ("dep/o.h", once_if("OWN_X")), ("dep/mid.h", '#include "o.h"\n')], HMAIN, DX, whole=True)
VA3 = '#ifdef CLEAN\n#if OWN_X\n#pragma once\n#endif\n#endif\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n'
case("va3_pragma_nested_group", '#define CLEAN\n' + TWICE, [X1, ("dep/o.h", VA3)], HMAIN, DX, whole=True)
case("va4_pragma_in_infl_entered_file", '#if OWN_X\n#include "mid.h"\n#endif\n#include "o.h"\n',
     [X1, ("dep/o.h", once_if("1")), ("dep/mid.h", '#include "o.h"\n')], HMAIN, DX, whole=True)
# (b) #pragma once inside a guarded file
OG = '#ifndef O_H\n#define O_H\n#if OWN_X\n#pragma once\n#endif\n#endif\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n'
case("vb1_once_in_guard_partial", TWICE, [X1, ("dep/o.h", OG)], HMAIN, DX, whole=True)
OGF = '#ifndef O_H\n#define O_H\n#if OWN_X\n#pragma once\n#endif\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n#endif\n'
case("vb2_once_in_full_guard", TWICE, [X1, ("dep/o.h", OGF)], HMAIN, DX, whole=True)
OGC = '#ifndef O_H\n#define O_H\n#pragma once\n#if PASS == 2\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#endif\n'
case("vb3_guarded_once_owned_ctx", EV + head("!M", 'include "o.h"'),
     [HK, ("dep/o.h", OGC), ("own/w.h", '#include "../dep/o.h"\n')], WMAIN, D, whole=True)
# (c) guard macro on the command line
case("vc1_cmdline_guard", '#define PASS 1\n#include "g.h"\n#undef PASS\n#define PASS 2\n#include "g.h"\n',
     [HK, ("dep/g.h", GP)], HMAIN, {}, argv=["-DG_H"], dep_argv=[], whole=True)
case("vc2_cmdline_guard_undef_owned", '#define PASS 1\n#include "g.h"\n#undef PASS\n#define PASS 2\n#include "g.h"\n',
     [("own/hooks.h", "#undef G_H\n"), ("dep/g.h", GP)], HMAIN, {"own/hooks.h": ""}, argv=["-DG_H"], dep_argv=["-DG_H"], whole=True)
case("vc3_cmdline_once", TWICE, [HK, ("dep/o.h", once_if("defined(CMD_ONCE)"))], HMAIN, {}, argv=["-DCMD_ONCE"], dep_argv=[], whole=True)
case("vc4_cmdline_ctl", TWICE, [HK, ("dep/o.h", once_if("defined(CMD_ONCE)"))], HMAIN, {}, argv=["-DCMD_ONCE"], whole=True)
# (d) #import
case("vd1_import_owned_ctx", EV + head("!M", 'import "i.h"'),
     [HK, ("dep/i.h", IP), ("own/w.h", '#import "../dep/i.h"\n')], WMAIN, D, whole=True)
case("vd2_import_then_owned_include", head("OWN_X", 'import "i.h"'),
     [X1, ("dep/i.h", IP), ("own/w.h", '#include "../dep/i.h"\n')], WMAIN, DX, whole=True)
case("vd3_import_ctl", '#define PASS 1\n#import "i.h"\n#undef PASS\n#define PASS 2\n',
     [HK, ("dep/i.h", IP), ("own/w.h", '#import "../dep/i.h"\n')], WMAIN, {}, whole=True)
# (e) a skip from a forced include
FMAIN = '#include "own/own.h"\nint u(acme::T* p) { return p->v; }\n'
case("ve1_forced_owned_skip", EV + head("!M", 'include "o.h"'),
     [HK, ("dep/o.h", OP), ("own/w.h", '#include "../dep/o.h"\n')], FMAIN, D, whole=True,
     argv=["-include", "own/hooks.h", "-include", "dep/dep.h", "-include", "own/w.h"])
case("ve2_forced_line_skip", EV + head("!M", 'include "o.h"'),
     [HK, ("dep/o.h", OP)], FMAIN, D, whole=True,
     argv=["-include", "own/hooks.h", "-include", "dep/dep.h", "-include", "dep/o.h"])
case("ve3_forced_guard_skip", EV + head("!M", 'include "g.h"'),
     [HK, ("dep/g.h", GP)], FMAIN, D, whole=True,
     argv=["-include", "own/hooks.h", "-include", "dep/dep.h", "-include", "dep/g.h"])
case("ve4_forced_ctl", head("1", 'include "o.h"'),
     [HK, ("dep/o.h", OP)], FMAIN, {}, whole=True,
     argv=["-include", "own/hooks.h", "-include", "dep/dep.h", "-include", "dep/o.h"])
# (f) __has_include around the include
case("vf1_has_include_owned_skip", EV + head("!M", 'include "o.h"'),
     [HK, ("dep/o.h", OP), ("own/w.h", '#if __has_include("../dep/o.h")\n#include "../dep/o.h"\n#endif\n')], WMAIN, D, whole=True)
case("vf2_has_include_owned_hdr", head("__has_include(OWN_HDR)", 'include "o.h"') + '#include "o.h"\n',
     [("own/hooks.h", '#define OWN_HDR "o.h"\n'), ("dep/o.h", OP)], HMAIN, {"own/hooks.h": '#define OWN_HDR "nonexist.h"\n'}, whole=True)
case("vf3_has_include_ro_ctl", head("__has_include(\"o.h\")", 'include "o.h"') + '#include "o.h"\n',
     [HK, ("dep/o.h", OP)], HMAIN, {}, whole=True)
# own: the once under a skipped influenced group (Kiln records no directive in a skipped group)
case("vg_skipped_pragma", TWICE, [X1, ("dep/o.h", once_if("!OWN_X"))], HMAIN, DX, whole=True)
# own: an owned macro that is _Pragma("once") here and empty there (D reversed)
case("vh_owned_macro_once", TWICE,
     [("own/hooks.h", '#define OWN_ONCE _Pragma("once")\n'), ("dep/o.h", 'OWN_ONCE\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n')],
     HMAIN, {"own/hooks.h": "#define OWN_ONCE\n"}, whole=True)
# own: guard skip from owned code of a file whose guard an influenced group defined
case("vi_owned_ctx_guard_defined_infl", EV + '#if !M\n#define G_H\n#endif\n',
     [HK, ("dep/g.h", GP.replace("PASS == 2", "1")), ("own/w.h", '#include "../dep/g.h"\n')], WMAIN, D, whole=True)
# controls: clean once/guard skips from owned code
case("vk_owned_ctx_clean_once", head("1", 'include "o.h"'),
     [HK, ("dep/o.h", OP), ("own/w.h", '#include "../dep/o.h"\n')], WMAIN, {}, whole=True)
case("vk_owned_ctx_clean_guard", head("1", 'include "g.h"'),
     [HK, ("dep/g.h", GP), ("own/w.h", '#include "../dep/g.h"\n')], WMAIN, {}, whole=True)
case("vk_clean_pragma_twice", TWICE, [HK, ("dep/o.h", once_if("1"))], HMAIN, {}, whole=True)
# own: a literal _Pragma("once") under an owned group
case("va5_literal_pragma_op", TWICE, [X1, ("dep/o.h", once_if("OWN_X").replace('#pragma once', '_Pragma("once")'))], HMAIN, DX, whole=True)
# own: _Pragma("once") in a macro argument under an owned #if (the once is recorded at the invocation)
VJ = '#define ID(x) x\nID(\n#if OWN_X\n_Pragma("once")\n#endif\n)\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n'
case("vj_once_in_macro_arg", TWICE, [X1, ("dep/o.h", VJ)], HMAIN, DX, whole=True)
