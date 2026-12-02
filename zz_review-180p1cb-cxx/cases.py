p, q = push("M"), pop("M")
POPM = '#define OWN_HOOK _Pragma("pop_macro(\\"M\\")")\n'
HK = {"own/hooks.h": "#define OWN_HOOK\n"}
OP = '#pragma once\n#if PASS == 2\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n'
IP = '#if PASS == 2\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n'
IPG = '#ifndef I_H\n#define I_H\n#if PASS == 2\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#endif\n'
GP = '#ifndef G_H\n#define G_H\n#if PASS == 2\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#endif\n'
EV = f'#define M 1\n{p}#undef M\n#define M 0\nOWN_HOOK\n'
def two(first, second):
    return EV + f'#define PASS 1\n#if !M\n#{first}\n#endif\n#undef PASS\n#define PASS 2\n#{second}\n'
D = {"own/hooks.h": POPM}
# Q1 variants
case("q1a_computed_infl", EV + '#define PASS 1\n#define HDR "o.h"\n#if !M\n#include HDR\n#endif\n#undef PASS\n#define PASS 2\n#include "o.h"\n',
     [*HK.items(), ("dep/o.h", OP)], HMAIN, D, whole=True)
case("q1b_import_guard", two('import "i.h"', 'import "i.h"'), [*HK.items(), ("dep/i.h", IPG)], HMAIN, D, whole=True)
case("q1d_unord_noonce", '#define A 1\n#define ID(x) x\nID(\n#ifdef A\n_Pragma("push_macro(\\"Q\\")")\n#endif\n)\n#include "p.h"\n#include "p.h"\n#ifdef Q\n#endif\nnamespace dep_ns { void k(); }\n',
     [("dep/p.h", "extern int p_x;\n")], None, {}, whole=True)
ONCE_INFL = '#if !M\n#pragma once\n#endif\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n'
case("q1e_pragma_infl", EV + '#include "o.h"\n#include "o.h"\n', [*HK.items(), ("dep/o.h", ONCE_INFL)], HMAIN, D, whole=True)
ONCE_OWN = '#if OWN_X\n#pragma once\n#endif\n#ifdef SECOND\n#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\n#define SECOND\n'
case("q1f_pragma_own", '#include "o.h"\n#include "o.h"\n', [("own/hooks.h", "#define OWN_X 1\n"), ("dep/o.h", ONCE_OWN)], HMAIN, {"own/hooks.h": "#define OWN_X 0\n"}, whole=True)
WMAIN = '#include "own/hooks.h"\n#include "own/own.h"\n#include "dep/dep.h"\n#include "own/w.h"\nint u(acme::T* p) { return p->v; }\n'
HEADONLY = EV + '#define PASS 1\n#if !M\n#include "o.h"\n#endif\n#undef PASS\n#define PASS 2\n'
case("q1g_owned_ctx_once", HEADONLY, [*HK.items(), ("dep/o.h", OP), ("own/w.h", '#include "../dep/o.h"\n')], WMAIN, D, whole=True)
HEADG = EV + '#define PASS 1\n#if !M\n#include "g.h"\n#endif\n#undef PASS\n#define PASS 2\n'
case("q1g2_owned_ctx_guard", HEADG, [*HK.items(), ("dep/g.h", GP), ("own/w.h", '#include "../dep/g.h"\n')], WMAIN, D, whole=True)
case("q1h_path_alias", two('include "o.h"', 'include "../dep/o.h"'), [*HK.items(), ("dep/o.h", OP)], HMAIN, D, whole=True)
case("q1i_import_then_include", two('import "i.h"', 'include "i.h"'), [*HK.items(), ("dep/i.h", IP)], HMAIN, D, whole=True)
case("q1c_sibling_ctl", '#define PASS 1\n#include "o.h"\n#undef PASS\n#define PASS 2\n#include "o.h"\n', [*HK.items(), ("dep/o.h", OP)], HMAIN, {}, whole=True)
# Q2 variants
OF = [("own/hooks.h", '#define OWN_FILE "nonexist.h"\n'), ("dep/b.h", "")]
case("q2a_owned_line_ro_macro", '#define F __FILE__\n#if __has_include(F)\n',
     [("own/hooks.h", '#line 1 "nonexist.h"\n'), ("dep/b.h", "")], HMAIN, {"own/hooks.h": ""})
BMAIN = '#include "own/hooks.h"\n#line 1 OWN_FILE\n#include "own/own.h"\n#include "dep/dep.h"\nint u(acme::T* p) { return p->v; }\n'
case("q2b_base_file_macro", '#define BF __BASE_FILE__\n#if !__has_include(BF)\n', [("own/hooks.h", '#define OWN_FILE "b.h"\n'), ("dep/b.h", "")], BMAIN, {"main.cpp": HMAIN})
case("q2c_has_embed", '#line 1 OWN_FILE\n#if __has_embed(__FILE__)\n', OF, HMAIN, {"own/hooks.h": '#define OWN_FILE "b.h"\n'})
case("q1k_else_branch", '#define PASS 1\n#if !OWN_X\n#else\n#include "o.h"\n#endif\n#undef PASS\n#define PASS 2\n#include "o.h"\n', [("own/hooks.h", "#define OWN_X 1\n"), ("dep/o.h", OP)], HMAIN, {"own/hooks.h": "#define OWN_X 0\n"}, whole=True)
